//! In-window application menu for desktop hosts.

use crate::{DawUi, icons, menus, timeline_toolbar, transport_controls};

#[cfg(test)]
mod tests;

impl DawUi {
    pub(super) fn application_menu(&mut self, ui: &mut egui::Ui) -> egui::Response {
        let surface = transport_controls::standard_surface(ui);
        let menu = icons::toggle_with_surface(
            ui,
            icons::Lucide::Menu,
            "Application menu",
            false,
            egui::Vec2::splat(timeline_toolbar::BUTTON_SIZE),
            surface.idle,
            surface,
        );
        egui::Popup::menu(&menu)
            .style(menus::popup_style(&menu.ctx))
            .show(|ui| {
                menus::layout(ui, menus::MIN_WIDTH, |ui| {
                    menus::submenu(ui, "File", |ui| self.file_menu(ui));
                    menus::submenu(ui, "Edit", |ui| self.edit_menu(ui));
                    menus::submenu(ui, "Clip", |ui| self.clip_menu(ui));
                    menus::submenu(ui, "Track", |ui| self.track_menu(ui));
                    menus::submenu(ui, "Effects", |ui| self.effects_menu(ui));
                    menus::submenu(ui, "Transport", |ui| self.transport_menu(ui));
                    menus::submenu(ui, "View", |ui| self.view_menu(ui));
                });
            });
        menu
    }
}
