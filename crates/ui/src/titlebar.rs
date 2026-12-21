//! Custom header presentation and geometry consumed by the desktop window adapter.

use crate::{DawUi, icons, menus, theme, toolbars, transport_controls};
use egui::{Pos2, Rect, Sense, Vec2};

/// Native caption bounds in egui points. Updated by the desktop adapter for DPI changes.
#[derive(Clone, Copy, Debug)]
pub struct CaptionMetrics {
    /// Reserved width before the application controls, in logical points.
    pub leading_width: f32,
    pub width: f32,
    pub height: f32,
    /// Compensate for the off-screen resize frame of a maximized Windows window.
    pub top_inset: f32,
}

impl Default for CaptionMetrics {
    fn default() -> Self {
        Self {
            leading_width: 0.0,
            width: 138.0,
            height: toolbars::HEIGHT,
            top_inset: 0.0,
        }
    }
}

/// Only the title and unused header space are native window drag targets.
#[derive(Clone, Debug)]
pub struct HeaderLayout {
    pub bounds: Rect,
    pub controls: Vec<Rect>,
    pub blocked: bool,
    pub captions: [Rect; 3],
}

impl Default for HeaderLayout {
    fn default() -> Self {
        Self {
            bounds: Rect::NOTHING,
            controls: Vec::new(),
            blocked: true,
            captions: [Rect::NOTHING; 3],
        }
    }
}

impl HeaderLayout {
    pub fn can_drag(&self, point: Pos2) -> bool {
        !self.blocked
            && self.bounds.contains(point)
            && !self.controls.iter().any(|rect| rect.contains(point))
            && !self.captions.iter().any(|rect| rect.contains(point))
    }
}

/// Enable the custom titlebar selector only for a host that supplies GTK controls.
pub fn enable_linux_custom(ctx: &egui::Context) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("gtk_titlebar_host"), true));
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) fn linux_custom_available(ctx: &egui::Context) -> bool {
    cfg!(target_os = "linux")
        && ctx.data(|data| {
            data.get_temp::<bool>(egui::Id::new("gtk_titlebar_host"))
                .unwrap_or(false)
        })
}

impl DawUi {
    /// Lay out the title and transport in the space between native caption controls.
    pub(super) fn custom_title_and_transport(&mut self, ui: &mut egui::Ui) -> [Rect; 2] {
        let height = icons::TOOLBAR_BUTTON_SIZE;
        let available = ui.available_width();
        let divider = ui
            .style()
            .separator_style(&Default::default(), Default::default())
            .spacing;
        let minimum_rail = toolbars::SLIDER_THUMB_SIZE.x + 1.0;
        let title_budget = |ui: &egui::Ui| {
            let minimum_navigation = self.navigation_width(ui, minimum_rail);
            let gap = ui.spacing().item_spacing.x;
            let title_and_transport = self.transport_buttons_width(ui) + divider + 2.0 * gap;
            let navigation = if minimum_navigation == 0.0 {
                0.0
            } else if available >= title_and_transport + 48.0 + gap + minimum_navigation {
                gap + minimum_navigation
            } else {
                gap + transport_controls::BUTTON_SIZE.x
            };
            available - title_and_transport - navigation
        };
        if title_budget(ui) < 48.0 {
            ui.spacing_mut().item_spacing.x = 4.0;
        }
        let natural_title_width = ui
            .painter()
            .layout_no_wrap(
                self.window_title.clone(),
                egui::TextStyle::Body.resolve(ui.style()),
                theme::palette(ui.ctx()).text,
            )
            .size()
            .x;
        let title_width = title_budget(ui).clamp(0.0, natural_title_width);
        let title = ui
            .add_sized(
                [title_width, height],
                egui::Label::new(&self.window_title).truncate(),
            )
            .on_hover_text(&self.window_title);
        #[cfg(target_os = "macos")]
        Self::drag_window(title.clone().interact(Sense::drag()));
        let divider = ui.separator();
        self.transport_buttons(ui);
        let leading = Rect::from_min_max(
            Pos2::new(divider.rect.left(), title.rect.top()),
            Pos2::new(ui.next_widget_position().x, title.rect.bottom()),
        );

        let preferred = self.navigation_width(ui, toolbars::ZOOM_RAIL_WIDTH);
        let overflow =
            preferred > 0.0 && ui.available_width() < self.navigation_width(ui, minimum_rail);
        let trailing_width = if overflow {
            transport_controls::BUTTON_SIZE.x
        } else {
            preferred.min(ui.available_width())
        };
        let trailing = Rect::from_min_max(
            Pos2::new(ui.max_rect().right() - trailing_width, leading.top()),
            Pos2::new(ui.max_rect().right(), leading.bottom()),
        );
        if cfg!(target_os = "macos") {
            let gap = ui.spacing().item_spacing.x;
            let free = ui.available_width() - trailing_width - gap;
            if free > 0.0 {
                let (_, response) = ui.allocate_exact_size(Vec2::new(free, height), Sense::drag());
                #[cfg(target_os = "macos")]
                Self::drag_window(response);
                #[cfg(not(target_os = "macos"))]
                let _ = response;
            }
        }
        if overflow {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let palette = theme::palette(ui.ctx());
                let button = icons::toggle_with_surface(
                    ui,
                    icons::Lucide::Ellipsis,
                    "Zoom and fit controls",
                    false,
                    transport_controls::BUTTON_SIZE,
                    (palette.border, palette.text),
                    transport_controls::standard_surface(ui),
                );
                #[cfg(test)]
                {
                    self.fit_all_bounds = Rect::NOTHING;
                    self.track_size_bounds = Rect::NOTHING;
                    self.track_rows_bounds = Rect::NOTHING;
                }
                egui::Popup::menu(&button)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .style(menus::popup_style(ui.ctx()))
                    .show(|ui| {
                        let width = self.navigation_width(ui, toolbars::ZOOM_RAIL_WIDTH);
                        ui.allocate_ui_with_layout(
                            Vec2::new(width, height),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| self.transport_navigation(ui),
                        );
                    });
            });
        } else {
            self.transport_navigation(ui);
        }
        [leading, trailing]
    }

    #[cfg(any(target_os = "windows", target_os = "linux", test))]
    pub fn set_caption_metrics(&mut self, metrics: CaptionMetrics) {
        self.caption_metrics = metrics;
    }

    #[cfg(any(target_os = "windows", target_os = "linux", test))]
    pub fn header_layout(&self, ctx: &egui::Context) -> HeaderLayout {
        let mut layout = self.header_layout.clone();
        // Popups and dialogs can cover the header. Their clicks must stay in egui.
        layout.blocked |= egui::Popup::is_any_open(ctx)
            || self.settings_open
            || self.project_settings.is_some()
            || self.pending.is_some()
            || self.error.is_some();
        layout
    }

    #[cfg(any(target_os = "windows", target_os = "linux", test))]
    pub(super) fn windows_header(&mut self, ui: &mut egui::Ui) {
        ui.add_space(self.caption_metrics.top_inset);
        let mut controls = Vec::new();
        let height = toolbars::HEIGHT.max(self.caption_metrics.height);
        let original_clip = ui.clip_rect();
        ui.set_clip_rect(original_clip.intersect(Rect::from_min_max(
            ui.min_rect().min,
            Pos2::new(
                ui.max_rect().right() - self.caption_metrics.width,
                ui.max_rect().bottom(),
            ),
        )));
        let fill = theme::workspace_chrome(ui.ctx());
        let response =
            toolbars::Toolbar::show_with_control_height(ui, toolbars::CONTROL_HEIGHT, fill, |ui| {
                ui.set_min_height(height - 2.0 * f32::from(theme::TOOLBAR_PADDING));
                // Reserve the regions owned by the host window controls.
                let width = (ui.available_width() - self.caption_metrics.width).max(0.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(width, ui.min_rect().height()),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        if self.caption_metrics.leading_width > 0.0 {
                            ui.add_space(self.caption_metrics.leading_width);
                        }
                        let menu = self.application_menu(ui);
                        controls.push(menu.rect);
                        controls.extend(self.custom_title_and_transport(ui));
                    },
                );
            });
        let bounds = response.response.rect;
        controls.push(Rect::from_min_max(
            bounds.min,
            Pos2::new(
                bounds.left() + self.caption_metrics.leading_width,
                bounds.bottom(),
            ),
        ));
        let captions = std::array::from_fn(|index| {
            Rect::from_min_max(
                Pos2::new(
                    bounds.right() - self.caption_metrics.width
                        + index as f32 * self.caption_metrics.width / 3.0,
                    bounds.top(),
                ),
                Pos2::new(
                    bounds.right() - self.caption_metrics.width
                        + (index + 1) as f32 * self.caption_metrics.width / 3.0,
                    bounds.bottom(),
                ),
            )
        });
        ui.set_clip_rect(original_clip);
        self.header_layout = HeaderLayout {
            bounds,
            controls,
            blocked: !ui.is_enabled(),
            captions,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_custom_header_requires_a_host_and_reserves_both_control_groups() {
        let ctx = egui::Context::default();
        crate::theme::configure(&ctx);
        crate::fonts::configure(&ctx);
        crate::icons::configure(&ctx);
        let mut app = DawUi::default();
        app.settings.titlebar = crate::settings::TitlebarStyle::Custom;
        for enabled in [false, true] {
            if enabled {
                enable_linux_custom(&ctx);
            }
            assert_eq!(linux_custom_available(&ctx), enabled);
            app.set_caption_metrics(CaptionMetrics {
                leading_width: 80.0,
                width: 130.0,
                height: 40.0,
                top_inset: 0.0,
            });
            for _ in 0..2 {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            Pos2::ZERO,
                            Vec2::new(1000.0, 800.0),
                        )),
                        ..Default::default()
                    },
                    |ui| app.toolbar(ui),
                );
                output.textures_delta.clear();
            }
            let layout = app.header_layout(&ctx);
            if enabled {
                assert!(layout.bounds.is_positive());
                assert!(layout.controls[0].left() >= layout.bounds.left() + 80.0);
                assert!(
                    layout
                        .controls
                        .iter()
                        .all(|rect| rect.right() <= layout.captions[0].left())
                );
                assert!(!layout.can_drag(Pos2::new(
                    layout.bounds.left() + 10.0,
                    layout.bounds.center().y
                )));
            } else {
                assert!(!layout.bounds.is_positive());
            }
        }
        app.settings.titlebar = crate::settings::TitlebarStyle::Native;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.toolbar(ui));
        output.textures_delta.clear();
        assert!(!app.header_layout(&ctx).bounds.is_positive());
    }

    #[test]
    fn long_titles_keep_menu_controls_outside_native_captions() {
        for theme in [
            crate::settings::ColorTheme::Dark,
            crate::settings::ColorTheme::Light,
        ] {
            for width in [900.0, 1280.0] {
                let ctx = egui::Context::default();
                crate::fonts::configure(&ctx);
                let mut app = DawUi::default();
                app.set_settings(
                    &ctx,
                    crate::settings::AppSettings {
                        theme,
                        ..Default::default()
                    },
                );
                app.window_title = "Long project title ".repeat(30);
                for _ in 0..2 {
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(
                                Pos2::ZERO,
                                Vec2::new(width, 800.0),
                            )),
                            ..Default::default()
                        },
                        |ui| {
                            egui::Panel::top("test_header")
                                .frame(egui::Frame::NONE)
                                .show(ui, |ui| app.windows_header(ui));
                        },
                    );
                    output.textures_delta.clear();
                }
                let layout = app.header_layout(&ctx);
                assert!(
                    layout
                        .controls
                        .iter()
                        .all(|rect| rect.right() <= layout.captions[0].left()),
                    "width={width}, controls={:?}, captions={:?}",
                    layout.controls,
                    layout.captions
                );
                let transport = app.transport_bounds[0].center();
                let mixer = app.view_button_bounds[2].center();
                assert_eq!(transport.y, mixer.y);
                assert!(layout.controls.iter().any(|rect| rect.contains(transport)));
                assert!(layout.controls.iter().any(|rect| rect.contains(mixer)));
                assert!(!layout.can_drag(transport));
                assert!(!layout.can_drag(mixer));
                assert!(app.view_button_bounds[2].right() <= layout.captions[0].left());
            }
        }
    }

    #[test]
    fn compact_custom_titlebar_opens_zoom_and_fit_controls() {
        let ctx = crate::tests::context();
        let mut app = DawUi::default();
        app.set_caption_metrics(CaptionMetrics {
            leading_width: 65.0,
            width: 138.0,
            ..Default::default()
        });
        let mut frame = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 600.0))),
                    events,
                    ..Default::default()
                },
                |ui| app.windows_header(ui),
            );
            output.textures_delta.clear();
            (app.header_layout(&ctx), app.fit_all_bounds)
        };
        frame(vec![]);
        let (layout, fit) = frame(vec![]);
        assert_eq!(fit, Rect::NOTHING);
        let overflow = layout.controls[2].center();
        assert!(!layout.can_drag(overflow));
        frame(vec![
            egui::Event::PointerMoved(overflow),
            crate::tests::button(overflow, true),
        ]);
        frame(vec![crate::tests::button(overflow, false)]);
        let (_, fit) = frame(vec![]);
        assert!(egui::Popup::is_any_open(&ctx));
        assert!(fit.is_positive());
    }

    #[test]
    fn controls_dialogs_and_space_outside_the_header_are_not_drag_targets() {
        let mut layout = HeaderLayout {
            bounds: Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 38.0)),
            controls: vec![Rect::from_min_size(Pos2::ZERO, Vec2::new(32.0, 38.0))],
            blocked: false,
            captions: [Rect::NOTHING; 3],
        };
        assert!(layout.can_drag(Pos2::new(200.0, 20.0)));
        assert!(!layout.can_drag(Pos2::new(15.0, 20.0)));
        assert!(!layout.can_drag(Pos2::new(200.0, 50.0)));
        layout.blocked = true;
        assert!(!layout.can_drag(Pos2::new(200.0, 20.0)));
    }
}
