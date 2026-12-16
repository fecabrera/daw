//! GTK owns the top-level window, controls and GLArea. All GTK and GL access stays
//! on its main thread; the DAW's existing audio and background workers stay shared.
use daw_ui::{
    DawUi,
    settings::{AppSettings, TitlebarStyle},
    titlebar::{self, CaptionMetrics},
};
use egui_glow::glow;
use gtk4::{gdk, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

#[path = "gtk_host/caption.rs"]
mod caption;
#[path = "gtk_host/input.rs"]
mod input;
#[path = "gtk_host/preferences.rs"]
mod preferences;
#[path = "gtk_host/repaint.rs"]
mod repaint;
#[path = "gtk_host/settings.rs"]
mod settings;
#[path = "gtk_host/textures.rs"]
mod textures;
#[path = "gtk_host/touch.rs"]
mod touch;

struct State {
    ui: DawUi,
    hosting: crate::hosting::Hosting,
    ctx: egui::Context,
    input: Rc<RefCell<input::Surface>>,
    painter: Option<egui_glow::Painter>,
    textures: textures::Textures,
    renderer_generation: u32,
    // The loader must outlive every GL entry point used by the painter.
    gl_library: Option<libloading::Library>,
    started: Instant,
    close_requested: bool,
    close_approved: bool,
    smoke: bool,
    smoke_settings_presented: bool,
    smoke_close_settings: bool,
    saved: Option<(AppSettings, preferences::WindowState)>,
    last_saved: Instant,
    window: preferences::WindowState,
}

impl Drop for State {
    fn drop(&mut self) {
        self.hosting.shutdown(&mut self.ui);
    }
}

pub fn run() -> glib::ExitCode {
    daw_plugin_host::dispatch_embedded_scan();
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--font-license")
    {
        print!("{}", daw_ui::fonts::LICENSE);
        return glib::ExitCode::SUCCESS;
    }
    daw_ui::configure_preparation_cache(daw_ui::preparation_cache_directory());
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    let smoke = std::env::args_os().skip(1).any(|arg| arg == "--smoke-test");
    let passed = Rc::new(Cell::new(false));
    let open_recent = std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == crate::ui_startup::OPEN_RECENT_ARGUMENT);
    let project = (!smoke)
        .then(|| std::env::args_os().nth(1).map(std::path::PathBuf::from))
        .flatten()
        .filter(|_| !open_recent);
    glib::set_application_name(daw_ui::APP_NAME);
    let app = gtk4::Application::builder()
        .application_id("org.daw.DAW")
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let result = passed.clone();
    app.connect_activate(move |application| {
        build(
            application,
            project.clone(),
            open_recent,
            smoke.then(|| result.clone()),
        )
    });
    // GTK must not parse the optional project path as application command-line options.
    let code = app.run_with_args::<&str>(&[]);
    if smoke && !passed.get() {
        glib::ExitCode::FAILURE
    } else {
        code
    }
}

fn build(
    application: &gtk4::Application,
    project: Option<std::path::PathBuf>,
    open_recent: bool,
    smoke: Option<Rc<Cell<bool>>>,
) {
    let window = gtk4::ApplicationWindow::builder()
        .application(application)
        .title(daw_ui::APP_NAME)
        .default_width(1280)
        .default_height(800)
        .build();
    window.set_size_request(900, 600);
    crate::app_icon::install(&gtk4::prelude::WidgetExt::display(&window));
    window.set_icon_name(Some("org.daw.DAW"));
    let area = gtk4::GLArea::builder()
        .hexpand(true)
        .vexpand(true)
        .focusable(true)
        .auto_render(false)
        .build();
    area.set_required_version(3, 3);
    area.set_use_es(false);
    area.connect_resize(|area, _, _| area.queue_render());
    let overlay = gtk4::Overlay::new();
    overlay.set_child(Some(&area));
    let left = gtk4::WindowControls::new(gtk4::PackType::Start);
    let right = gtk4::WindowControls::new(gtk4::PackType::End);
    for (controls, align) in [(&left, gtk4::Align::Start), (&right, gtk4::Align::End)] {
        controls.add_css_class("daw-caption");
        controls.set_halign(align);
        controls.set_valign(gtk4::Align::Start);
        controls.set_margin_start(4);
        controls.set_margin_end(4);
        overlay.add_overlay(controls);
    }
    // An empty custom titlebar keeps GTK's client-side resize frame in Custom
    // mode. Native mode leaves the titlebar unset and uses GTK's regular chrome.
    let titlebar_box = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    window.set_child(Some(&overlay));

    let ctx = egui::Context::default();
    crate::ui_startup::configure_context(&ctx);
    titlebar::enable_linux_custom(&ctx);
    let loaded = if smoke.is_some() {
        preferences::Loaded::default()
    } else {
        preferences::load()
    };
    let settings = loaded.settings;
    window.set_default_size(loaded.window.width.max(900), loaded.window.height.max(600));
    if loaded.window.maximized {
        window.maximize();
    }
    if loaded.window.fullscreen {
        window.fullscreen();
    }
    let mut ui = crate::ui_startup::create_ui(&ctx, project, settings, smoke.is_none());
    if smoke.is_none()
        && let Some(root) = crate::midi::recovery_root()
    {
        ui.enable_midi(Box::new(crate::midi::NativeMidi::default()), root);
    }
    ui.enable_native_windows();
    if open_recent {
        ui.show_recent_projects();
    }
    let repaint = repaint::Repaint::new(&ctx, &area);
    let hosting = crate::hosting::Hosting::new(&mut ui, &ctx);
    let state = Rc::new(RefCell::new(State {
        hosting,
        ui,
        ctx: ctx.clone(),
        input: Rc::new(RefCell::new(input::Surface::new(ctx.clone()))),
        painter: None,
        textures: textures::Textures::default(),
        renderer_generation: 0,
        gl_library: None,
        started: Instant::now(),
        close_requested: false,
        close_approved: false,
        smoke: smoke.is_some(),
        smoke_settings_presented: false,
        smoke_close_settings: false,
        saved: None,
        last_saved: Instant::now() - Duration::from_secs(1),
        window: loaded.window,
    }));
    let repaint = RefCell::new(Some(repaint));
    let root_input_owner = Rc::downgrade(&state);
    input::connect_input(
        &area,
        &window,
        &state.borrow().input,
        move |point| {
            root_input_owner.upgrade().is_some_and(|state| {
                let state = state.borrow();
                state.ui.settings().titlebar == TitlebarStyle::Custom
                    && state.ui.header_layout(&state.ctx).can_drag(point)
            })
        },
        true,
    );

    let smoke_controls = (left.clone(), right.clone(), titlebar_box.clone());
    let destroyed = Rc::new(Cell::new(false));
    let destroyed_window = destroyed.clone();
    window.connect_destroy(move |_| {
        destroyed_window.set(true);
        repaint.borrow_mut().take();
    });
    let titlebar_pending = Rc::new(Cell::new(false));
    let weak_window = window.downgrade();
    let render_state = state.clone();
    let render_destroyed = destroyed.clone();
    let render_pending = titlebar_pending.clone();
    let settings_state = Rc::downgrade(&state);
    let settings_root = window.downgrade();
    let settings_area = area.downgrade();
    let native_windows = Rc::new(RefCell::new((
        settings::Host::default(),
        caption::Style::new(&window, &state.borrow().ctx),
    )));
    let native_pending = Rc::new(Cell::new(false));
    let native_destroyed = destroyed.clone();
    let update_native = move || {
        if native_pending.replace(true) {
            return;
        }
        let (pending, destroyed, native_windows) = (
            native_pending.clone(),
            native_destroyed.clone(),
            native_windows.clone(),
        );
        let (root, area, state) = (
            settings_root.clone(),
            settings_area.clone(),
            settings_state.clone(),
        );
        // GTK widget changes must run outside the GLArea snapshot.
        glib::idle_add_local_full(glib::Priority::HIGH_IDLE, move || {
            pending.set(false);
            if !destroyed.get()
                && let (Some(window), Some(area), Some(state)) =
                    (root.upgrade(), area.upgrade(), state.upgrade())
                && !state.borrow().close_approved
            {
                let (settings, caption) = &mut *native_windows.borrow_mut();
                settings.update(&window, &area, &state);
                caption.update(&state.borrow().ctx);
                save_settings(&mut state.borrow_mut(), false);
            }
            glib::ControlFlow::Break
        });
    };
    area.connect_render(move |area, _| {
        if render_destroyed.get() {
            return glib::Propagation::Stop;
        }
        let Some(window) = weak_window.upgrade() else {
            return glib::Propagation::Stop;
        };
        if let Some(error) = area.error() {
            tracing::error!(%error, "GTK OpenGL context failed");
            return glib::Propagation::Stop;
        }
        let mut state = render_state.borrow_mut();
        if state.close_approved {
            return glib::Propagation::Stop;
        }
        if state.painter.is_none() {
            match make_painter() {
                Ok((mut painter, library)) => {
                    state.textures.restore(&mut painter);
                    state.renderer_generation += 1;
                    state.painter = Some(painter);
                    state.gl_library = Some(library);
                }
                Err(error) => {
                    tracing::error!(%error, "Cannot initialize GTK renderer");
                    area.set_error(Some(&glib::Error::new(gdk::GLError::NotAvailable, &error)));
                    return glib::Propagation::Stop;
                }
            }
        }
        let custom = state.ui.settings().titlebar == TitlebarStyle::Custom;
        if window.titlebar().is_some() != custom && !render_pending.replace(true) {
            // GTK requires titlebar changes before realization. Recreate only
            // the native surface; the session, workers and egui state stay live.
            let (window, titlebar, left, right, area) = (
                window.clone(),
                titlebar_box.clone(),
                left.clone(),
                right.clone(),
                area.clone(),
            );
            let pending = render_pending.clone();
            let destroyed = render_destroyed.clone();
            let state = Rc::downgrade(&render_state);
            // Run after this snapshot, before GTK's next redraw. Default idle
            // priority can starve while the UI requests continuous repaints.
            glib::idle_add_local_full(glib::Priority::HIGH_IDLE, move || {
                pending.set(false);
                if destroyed.get()
                    || !window.is_visible()
                    || state
                        .upgrade()
                        .is_none_or(|state| state.borrow().close_approved)
                {
                    return glib::ControlFlow::Break;
                }
                let maximized = window.is_maximized();
                let fullscreen = window.is_fullscreen();
                let size = (window.width(), window.height());
                window.set_visible(false);
                gtk4::prelude::WidgetExt::unrealize(&window);
                if custom {
                    window.set_titlebar(Some(&titlebar));
                } else {
                    window.set_titlebar(None::<&gtk4::Widget>);
                }
                left.set_visible(custom);
                right.set_visible(custom);
                if !maximized {
                    window.set_default_size(size.0, size.1);
                }
                window.present();
                if maximized {
                    window.maximize();
                }
                if fullscreen {
                    window.fullscreen();
                }
                area.grab_focus();
                area.queue_render();
                glib::ControlFlow::Break
            });
        }
        if state.smoke {
            // Exercise titlebar switching while redraws remain continuously due.
            ctx.request_repaint();
        }
        let (_, left_width, _, _) = left.measure(gtk4::Orientation::Horizontal, -1);
        let (_, right_width, _, _) = right.measure(gtk4::Orientation::Horizontal, -1);
        let (_, left_height, _, _) = left.measure(gtk4::Orientation::Vertical, -1);
        let (_, right_height, _, _) = right.measure(gtk4::Orientation::Vertical, -1);
        let zoom = ctx.zoom_factor();
        // Empty GTK control groups can still measure CSS padding. Reserve space
        // only for actual buttons, so the menu starts at the shared left margin.
        state.ui.set_caption_metrics(CaptionMetrics {
            leading_width: if left.is_empty() {
                0.0
            } else {
                (left_width + 8) as f32 / zoom
            },
            width: if right.is_empty() {
                0.0
            } else {
                (right_width + 8) as f32 / zoom
            },
            height: left_height.max(right_height) as f32 / zoom,
            top_inset: 0.0,
        });
        let mut input = std::mem::take(&mut state.input.borrow_mut().input);
        input.screen_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(area.width() as f32 / zoom, area.height() as f32 / zoom),
        ));
        input.time = Some(state.started.elapsed().as_secs_f64());
        input.focused = window.is_active();
        let viewport = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        viewport.native_pixels_per_point = Some(area.scale_factor() as f32);
        viewport.maximized = Some(window.is_maximized());
        viewport.fullscreen = Some(window.is_fullscreen());
        viewport.focused = Some(window.is_active());
        if state.close_requested {
            viewport.events.push(egui::ViewportEvent::Close);
            state.close_requested = false;
        }
        let State { hosting, ui, .. } = &mut *state;
        hosting.update(ui, &ctx);
        let mut output = ctx.run_ui(input, |surface| ui.show(surface));
        let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
        state.textures.apply(&output.textures_delta);
        if let Some(painter) = &mut state.painter {
            let size = [
                (area.width() * area.scale_factor()) as u32,
                (area.height() * area.scale_factor()) as u32,
            ];
            let background = egui::Rgba::from(daw_ui::theme::palette(&ctx).background).to_array();
            painter.clear(size, background);
            painter.paint_and_update_textures(
                size,
                output.pixels_per_point,
                &primitives,
                &mut output.textures_delta,
            );
        }
        forward_platform_output(area, output.platform_output.commands);
        let mut close = false;
        if let Some(viewport) = output.viewport_output.get(&egui::ViewportId::ROOT) {
            for command in &viewport.commands {
                match command {
                    egui::ViewportCommand::Title(title) => window.set_title(Some(title)),
                    egui::ViewportCommand::Close => close = true,
                    egui::ViewportCommand::CancelClose => close = false,
                    egui::ViewportCommand::Maximized(value) => {
                        if *value {
                            window.maximize();
                        } else {
                            window.unmaximize();
                        }
                    }
                    egui::ViewportCommand::Minimized(true) => window.minimize(),
                    egui::ViewportCommand::Fullscreen(value) => {
                        if *value {
                            window.fullscreen();
                        } else {
                            window.unfullscreen();
                        }
                    }
                    egui::ViewportCommand::Focus => window.present(),
                    _ => {}
                }
            }
        }
        area.set_cursor_from_name(Some(cursor_name(output.platform_output.cursor_icon)));
        state.window.capture(&window);
        if close {
            save_settings(&mut state, true);
            state.close_approved = true;
            let window = weak_window.clone();
            // Closing unrealizes the GLArea. Wait until GTK finishes its snapshot.
            glib::idle_add_local_full(glib::Priority::HIGH_IDLE, move || {
                if let Some(window) = window.upgrade() {
                    window.close();
                }
                glib::ControlFlow::Break
            });
        } else {
            update_native();
        }
        glib::Propagation::Stop
    });
    let destroy_state = state.clone();
    area.connect_unrealize(move |area| {
        area.make_current();
        let mut state = destroy_state.borrow_mut();
        if let Some(mut painter) = state.painter.take()
            && area.error().is_none()
        {
            painter.destroy();
        }
        state.gl_library = None;
    });
    let close_state = state.clone();
    let weak_area = area.downgrade();
    window.connect_close_request(move |_| {
        let mut state = close_state.borrow_mut();
        // Before the first successful frame there can be no user edits. Let
        // the native close button work even if GL initialization failed.
        if state.close_approved || state.renderer_generation == 0 {
            return glib::Propagation::Proceed;
        }
        state.close_requested = true;
        if let Some(area) = weak_area.upgrade() {
            area.queue_render();
        }
        glib::Propagation::Stop
    });
    let custom = state.borrow().ui.settings().titlebar == TitlebarStyle::Custom;
    if custom {
        window.set_titlebar(Some(&smoke_controls.2));
    }
    smoke_controls.0.set_visible(custom);
    smoke_controls.1.set_visible(custom);
    window.present();
    area.grab_focus();
    if let Some(passed) = smoke {
        let mut step = 0;
        let mut closing_settings = false;
        let mut deadline = Instant::now() + Duration::from_secs(10);
        glib::timeout_add_local(Duration::from_millis(600), move || {
            let (left, right, _) = &smoke_controls;
            let mut state = state.borrow_mut();
            if area.error().is_some() {
                tracing::error!("GTK smoke test: renderer unavailable");
                drop(state);
                window.destroy();
                return glib::ControlFlow::Break;
            }
            let native = state.ui.settings().titlebar == TitlebarStyle::Native;
            let caption_palette_matches =
                native || caption::matches_foreground([left, right], &state.ctx);
            let correct = window.titlebar().is_none() == native
                && left.is_visible() != native
                && right.is_visible() != native
                && caption_palette_matches
                && !titlebar_pending.get()
                && state.painter.is_some()
                && state.renderer_generation > step;
            if !correct {
                if Instant::now() < deadline {
                    return glib::ControlFlow::Continue;
                }
                tracing::error!(
                    step,
                    native,
                    titlebar = window.titlebar().is_some(),
                    left_visible = left.is_visible(),
                    right_visible = right.is_visible(),
                    caption_palette_matches,
                    pending = titlebar_pending.get(),
                    generation = state.renderer_generation,
                    "GTK smoke test: titlebar transition did not complete"
                );
                drop(state);
                window.destroy();
                return glib::ControlFlow::Break;
            }
            if !closing_settings && !state.ui.application_settings_open() && step == 0 {
                state.ui.open_settings();
                state.ctx.request_repaint();
            }
            if !closing_settings && !state.smoke_settings_presented {
                if Instant::now() < deadline {
                    return glib::ControlFlow::Continue;
                }
                tracing::error!("GTK smoke test: Settings did not present");
                drop(state);
                window.destroy();
                return glib::ControlFlow::Break;
            }
            if step == 0 || step == 1 {
                if step == 1
                    && let Err(error) = capture_smoke_window(&window, "native.png")
                {
                    tracing::error!(%error, "GTK smoke test: cannot capture Native window");
                    drop(state);
                    window.destroy();
                    return glib::ControlFlow::Break;
                }
                let mut settings = state.ui.settings();
                settings.titlebar = if step == 0 {
                    TitlebarStyle::Native
                } else {
                    settings.theme = daw_ui::settings::ColorTheme::Light;
                    TitlebarStyle::Custom
                };
                let ctx = state.ctx.clone();
                state.ui.set_settings(&ctx, settings);
                ctx.request_repaint();
                step += 1;
                deadline = Instant::now() + Duration::from_secs(10);
                return glib::ControlFlow::Continue;
            }
            if !closing_settings {
                closing_settings = true;
                state.smoke_close_settings = true;
                return glib::ControlFlow::Continue;
            }
            if state.ui.application_settings_open() || state.smoke_settings_presented {
                if Instant::now() < deadline {
                    return glib::ControlFlow::Continue;
                }
                tracing::error!("GTK smoke test: native Settings close did not retire the window");
                drop(state);
                window.destroy();
                return glib::ControlFlow::Break;
            }
            if let Err(error) = capture_smoke_window(&window, "custom.png") {
                tracing::error!(%error, "GTK smoke test: cannot capture Custom window");
                drop(state);
                window.destroy();
                return glib::ControlFlow::Break;
            }
            // The host's first close handler stops the initial request. This
            // handler runs when the DAW has approved and reissued it.
            let close_passed = passed.clone();
            window.connect_close_request(move |_| {
                close_passed.set(true);
                eprintln!(
                    "GTK smoke test passed: switched Custom → Native → Custom, matched Dark and Light captions, and closed Settings and SoundDesk."
                );
                glib::Propagation::Proceed
            });
            let close_window = window.downgrade();
            let close_passed = passed.clone();
            glib::timeout_add_local_once(Duration::from_secs(10), move || {
                if !close_passed.get()
                    && let Some(window) = close_window.upgrade()
                {
                    tracing::error!("GTK smoke test: main window did not close");
                    window.destroy();
                }
            });
            drop(state);
            window.close();
            glib::ControlFlow::Break
        });
    }
}

fn capture_smoke_window(window: &gtk4::ApplicationWindow, name: &str) -> std::io::Result<()> {
    use std::{io, path::PathBuf, process::Command};

    let Some(directory) = std::env::var_os("DAW_GTK_SMOKE_SCREENSHOTS").map(PathBuf::from) else {
        return Ok(());
    };
    let title = window
        .title()
        .ok_or_else(|| io::Error::other("SoundDesk window has no title"))?;
    gtk4::prelude::WidgetExt::display(window).sync();
    // Capture the rendered X11 window in Xvfb at its framebuffer scale.
    // GTK's widget snapshot can be empty and need not include the GLArea pixels.
    let capture = Command::new("import")
        .args(["-silent", "-window", title.as_str(), "png:-"])
        .output()
        .map_err(|error| io::Error::other(format!("cannot run ImageMagick import: {error}")))?;
    if !capture.status.success() {
        return Err(io::Error::other(format!(
            "ImageMagick import exited with {}: {}",
            capture.status,
            String::from_utf8_lossy(&capture.stderr).trim()
        )));
    }
    gdk::Texture::from_bytes(&glib::Bytes::from(&capture.stdout)).map_err(io::Error::other)?;
    std::fs::create_dir_all(&directory)?;
    std::fs::write(directory.join(name), capture.stdout)?;
    eprintln!("GTK smoke screenshot saved: {name}");
    Ok(())
}

fn make_painter() -> Result<(egui_glow::Painter, libloading::Library), String> {
    // SAFETY: the GLArea has a current desktop OpenGL context on this thread.
    // Keep libGL loaded until after the painter is destroyed during unrealize.
    unsafe {
        let library = libloading::Library::new("libGL.so.1").map_err(|e| e.to_string())?;
        let get_proc: libloading::Symbol<
            '_,
            unsafe extern "C" fn(*const u8) -> *const std::ffi::c_void,
        > = library
            .get(b"glXGetProcAddressARB\0")
            .map_err(|e| e.to_string())?;
        let gl = glow::Context::from_loader_function(|name| {
            let name = std::ffi::CString::new(name).expect("OpenGL symbol has no NUL");
            get_proc(name.as_ptr().cast())
        });
        let painter =
            egui_glow::Painter::new(Arc::new(gl), "", None, false).map_err(|e| e.to_string())?;
        Ok((painter, library))
    }
}

fn save_settings(state: &mut State, force: bool) {
    if state.smoke {
        return;
    }
    let current = (state.ui.settings(), state.window);
    if state.saved.as_ref() == Some(&current) {
        return;
    }
    let delay = Duration::from_secs(1).saturating_sub(state.last_saved.elapsed());
    if !force && !delay.is_zero() {
        state.ctx.request_repaint_after(delay);
        return;
    }
    state.last_saved = Instant::now();
    let json = preferences::encode(current.0.clone(), current.1);
    match preferences::save(&preferences::path(), &json) {
        Ok(()) => state.saved = Some(current),
        Err(error) => tracing::warn!(%error, "Cannot save application preferences"),
    }
}

fn forward_platform_output(area: &gtk4::GLArea, commands: Vec<egui::OutputCommand>) {
    for command in commands {
        match command {
            egui::OutputCommand::CopyText(text) => area.clipboard().set_text(&text),
            egui::OutputCommand::OpenUrl(url) => {
                gtk4::gio::AppInfo::launch_default_for_uri_async(
                    &url.url,
                    None::<&gtk4::gio::AppLaunchContext>,
                    None::<&gtk4::gio::Cancellable>,
                    |result| {
                        if let Err(error) = result {
                            tracing::warn!(%error, "Cannot open URL");
                        }
                    },
                );
            }
            _ => {}
        }
    }
}

fn cursor_name(cursor: egui::CursorIcon) -> &'static str {
    match cursor {
        egui::CursorIcon::Text | egui::CursorIcon::VerticalText => "text",
        egui::CursorIcon::PointingHand => "pointer",
        egui::CursorIcon::Grab => "grab",
        egui::CursorIcon::Grabbing => "grabbing",
        egui::CursorIcon::ResizeHorizontal => "ew-resize",
        egui::CursorIcon::ResizeVertical => "ns-resize",
        egui::CursorIcon::Crosshair => "crosshair",
        egui::CursorIcon::NotAllowed => "not-allowed",
        _ => "default",
    }
}
