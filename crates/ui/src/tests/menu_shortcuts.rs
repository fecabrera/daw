use super::*;

#[test]
fn all_menus_show_native_shortcut_hints_on_mac_and_ctrl_on_windows_and_linux() {
    use egui::os::OperatingSystem;
    for os in [
        OperatingSystem::Mac,
        OperatingSystem::Windows,
        OperatingSystem::Nix,
    ] {
        for color_theme in settings::ColorTheme::ALL {
            for selected in [false, true] {
                let (mut app, track) = fixture();
                let ctx = context();
                ctx.set_os(os);
                app.set_settings(
                    &ctx,
                    settings::AppSettings {
                        theme: color_theme,
                        ..Default::default()
                    },
                );
                if selected {
                    app.select_clip(app.session.project.tracks[0].clips[0].id, track, false);
                }
                for menu in [
                    "File",
                    "Edit",
                    "Clip",
                    "Track",
                    "Context",
                    "Transport",
                    "View",
                ] {
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(
                                Pos2::ZERO,
                                Vec2::new(600.0, 600.0),
                            )),
                            ..Default::default()
                        },
                        |ui| match menu {
                            "File" => app.file_menu(ui),
                            "Edit" => app.edit_menu(ui),
                            "Clip" => app.clip_menu(ui),
                            "Track" => app.track_menu(ui),
                            "View" => app.view_menu(ui),
                            "Transport" => app.transport_menu(ui),
                            _ => {
                                app.track_context_menu(ui, None);
                            }
                        },
                    );
                    let labels: Vec<_> = output
                        .shapes
                        .iter()
                        .filter_map(|shape| match &shape.shape {
                            egui::Shape::Text(text) => Some(text.galley.text()),
                            _ => None,
                        })
                        .collect();
                    for shape in &output.shapes {
                        if let egui::Shape::Text(text) = &shape.shape {
                            let label = text.galley.text();
                            if label.contains('⌘') || label.starts_with("Ctrl+") {
                                let family = if os == OperatingSystem::Mac {
                                    fonts::menu_shortcut_family()
                                } else {
                                    egui::FontFamily::Proportional
                                };
                                assert!(
                                    text.galley
                                        .job
                                        .sections
                                        .iter()
                                        .all(|section| { section.format.font_id.family == family }),
                                    "{menu} shortcut {label} uses the wrong font"
                                );
                                let palette = theme::palette(&ctx);
                                let expected = if os == OperatingSystem::Mac {
                                    theme::blend(palette.panel, palette.secondary, 88)
                                } else {
                                    palette.secondary
                                };
                                assert!(
                                    text.galley
                                        .job
                                        .sections
                                        .iter()
                                        .all(|section| { section.format.color == expected }),
                                    "{menu} shortcut {label} uses the wrong color"
                                );
                            }
                        }
                    }
                    if os == OperatingSystem::Mac {
                        let expected: &[&str] = match menu {
                            "File" => &["⌘N", "⌘O", "⌘S", "⇧⌘S", "⇧⌘E", "⌘W", "⌘,"],
                            "Edit" => &["⌘Z", "⇧⌘Z", "⌘C", "⌘V"],
                            "Clip" => &["⇧⌘I", "⌘T"],
                            "Transport" => &["⌘L"],
                            "View" => &["⌘1", "⌘2", "⌘3"],
                            _ => &["⌘R", "⌘⌫"],
                        };
                        for label in expected {
                            assert!(labels.contains(label), "{menu} missing {label}: {labels:?}");
                        }
                        assert!(labels.iter().all(|label| !label.contains("Cmd")));
                    } else {
                        let expected: &[&str] = match menu {
                            "File" => &["Ctrl+N", "Ctrl+Shift+S"],
                            "Edit" => &["Ctrl+Z", "Ctrl+Shift+Z", "Ctrl+C", "Ctrl+V"],
                            "Clip" => &["Ctrl+Shift+I", "Ctrl+T"],
                            "Transport" => &["Ctrl+L"],
                            "View" => &["Ctrl+1", "Ctrl+2", "Ctrl+3"],
                            _ => &["Ctrl+R"],
                        };
                        for label in expected {
                            assert!(labels.contains(label), "{menu} missing {label}: {labels:?}");
                        }
                        assert!(labels.iter().all(|label| !label.contains('⌘')));
                    }
                    output.textures_delta.clear();
                }
                assert!(!app.dirty);
            }
        }
    }
}

#[test]
fn macos_shortcuts_join_native_symbols_without_separators() {
    use egui::{Key, KeyboardShortcut, Modifiers};

    let ctx = context();
    ctx.set_os(egui::os::OperatingSystem::Mac);
    for (modifiers, key, expected) in [
        (
            Modifiers::CTRL | Modifiers::ALT | Modifiers::SHIFT | Modifiers::COMMAND,
            Key::B,
            "⌃⌥⇧⌘B",
        ),
        (Modifiers::COMMAND, Key::Delete, "⌘⌫"),
        (Modifiers::NONE, Key::Backspace, "⌫"),
        (Modifiers::SHIFT, Key::Tab, "⇧⇥"),
        (Modifiers::ALT, Key::Enter, "⌥⏎"),
        (Modifiers::CTRL, Key::ArrowUp, "⌃↑"),
        (Modifiers::NONE, Key::Escape, "⎋"),
        (Modifiers::NONE, Key::Home, "↖"),
        (Modifiers::COMMAND, Key::Plus, "⌘+"),
    ] {
        assert_eq!(
            toolbars::format_menu_shortcut(&ctx, &KeyboardShortcut::new(modifiers, key)),
            expected
        );
    }
}

#[test]
fn timeline_button_tooltip_reuses_the_macos_menu_hint_style() {
    let (mut app, _) = fixture();
    let ctx = context();
    ctx.set_os(egui::os::OperatingSystem::Mac);
    ctx.all_styles_mut(|style| {
        style.interaction.tooltip_delay = 0.0;
        style.interaction.tooltip_grace_time = 0.0;
    });
    let mut frame = |events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0))),
                events,
                ..Default::default()
            },
            |ui| app.view_controls(ui),
        );
        output.textures_delta.clear();
        output.shapes
    };
    let point = frame(vec![])
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "Timeline" => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        })
        .expect("Timeline view button");
    for _ in 0..3 {
        frame(vec![egui::Event::PointerMoved(point)]);
    }
    let shapes = frame(vec![]);
    let job = shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "Show Timeline ⌘1" => {
                Some(&text.galley.job)
            }
            _ => None,
        })
        .expect("Timeline shortcut tooltip");
    let [label, shortcut] = job.sections.as_slice() else {
        panic!("expected action label and shortcut");
    };
    assert_eq!(label.format.font_id.family, egui::FontFamily::Proportional);
    let range = &shortcut.byte_range;
    assert_eq!(&job.text[range.start.0..range.end.0], "⌘1");
    assert_eq!(
        shortcut.format.font_id.family,
        fonts::menu_shortcut_family()
    );
    let colors = theme::palette(&ctx);
    assert_eq!(
        shortcut.format.color,
        theme::blend(colors.panel, colors.secondary, 88)
    );
}
