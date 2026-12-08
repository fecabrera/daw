//! Shared menu styling and icon submenus.
use crate::icons;
pub use daw_unit_ui::menus::*;

pub(super) fn submenu(ui: &mut egui::Ui, label: &str, content: impl FnOnce(&mut egui::Ui)) {
    submenu_with_close_behavior(ui, label, egui::PopupCloseBehavior::default(), content);
}

pub(super) fn submenu_with_close_behavior(
    ui: &mut egui::Ui,
    label: &str,
    close_behavior: egui::PopupCloseBehavior,
    content: impl FnOnce(&mut egui::Ui),
) {
    styled_submenu(ui, label, popup_style(ui.ctx()), close_behavior, content);
}

pub(super) fn small_submenu(ui: &mut egui::Ui, label: &str, content: impl FnOnce(&mut egui::Ui)) {
    styled_submenu(
        ui,
        label,
        small_popup_style(ui.ctx()),
        egui::PopupCloseBehavior::default(),
        content,
    );
}

fn styled_submenu(
    ui: &mut egui::Ui,
    label: &str,
    style: egui::style::StyleModifier,
    close_behavior: egui::PopupCloseBehavior,
    content: impl FnOnce(&mut egui::Ui),
) {
    egui::containers::menu::SubMenuButton::from_button(
        egui::Button::new(label)
            .right_text(
                icons::Lucide::ChevronRight
                    .size(icons::TOOLBAR_ICON_SIZE)
                    .image(),
            )
            .image_tint_follows_text_color(true),
    )
    .config(
        egui::containers::menu::MenuConfig::new()
            .style(style)
            .close_behavior(close_behavior),
    )
    .ui(ui, |ui| layout(ui, MIN_WIDTH, content));
}
