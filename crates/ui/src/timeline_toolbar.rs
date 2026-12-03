use crate::{icons, theme, toolbars};
use egui::{Rect, Stroke, Ui, Vec2};

pub(super) const WIDTH: f32 = toolbars::HEIGHT;
pub(super) const BUTTON_SIZE: f32 = icons::TOOLBAR_BUTTON_SIZE;

pub(super) fn right_bounds(workspace: Rect) -> Rect {
    Rect::from_min_max(
        egui::pos2(
            (workspace.right() - WIDTH).max(workspace.left()),
            workspace.top(),
        ),
        workspace.max,
    )
}

pub(super) fn paint_right_rail(ui: &Ui, bounds: Rect) {
    let palette = theme::palette(ui.ctx());
    ui.painter().rect_filled(bounds, 0.0, palette.panel);
    ui.painter().vline(
        bounds.left() + 0.5,
        bounds.y_range(),
        Stroke::new(1.0, palette.border),
    );
}

pub(super) struct Buttons {
    #[cfg(test)]
    pub tracks: Option<egui::Response>,
    pub library: egui::Response,
    pub components: Option<egui::Response>,
    pub lane: egui::Response,
    pub editor: Option<egui::Response>,
    pub chords: Option<egui::Response>,
}

pub(super) struct Catalogs {
    #[cfg(test)]
    pub tracks: Option<bool>,
    pub effects: bool,
    pub components: Option<bool>,
    pub chords: Option<bool>,
}

pub(super) fn show(
    ui: &mut Ui,
    bounds: Rect,
    catalogs: Catalogs,
    lane_visible: bool,
    editor_visible: Option<bool>,
    guard: (bool, bool),
) -> Buttons {
    let palette = theme::palette(ui.ctx());
    ui.painter().rect_filled(bounds, 0.0, palette.panel);
    ui.painter().vline(
        bounds.right() - 0.5,
        bounds.y_range(),
        Stroke::new(1.0, palette.border),
    );
    let padding = (WIDTH - BUTTON_SIZE) * 0.5;
    let top = bounds.min + Vec2::splat(padding);
    let step = BUTTON_SIZE + padding;
    #[cfg(not(test))]
    let catalog_top = top;
    #[cfg(test)]
    let catalog_top = top + Vec2::new(0., if catalogs.tracks.is_some() { step } else { 0. });
    let effects_at = catalog_top
        + Vec2::new(
            0.0,
            if catalogs.components.is_some() {
                step
            } else {
                0.0
            },
        );
    let bottom = egui::pos2(top.x, bounds.bottom() - padding - BUTTON_SIZE);
    let mut rail = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("timeline-toolbar")
            .max_rect(bounds),
    );
    rail.set_clip_rect(bounds.intersect(ui.clip_rect()));
    Buttons {
        #[cfg(test)]
        tracks: catalogs.tracks.map(|selected| {
            toggle_at(
                &mut rail,
                top,
                "project-tracks",
                icons::Lucide::ListTree,
                "Show project tracks",
                selected,
                guard,
            )
        }),
        components: catalogs.components.map(|selected| {
            toggle_at(
                &mut rail,
                catalog_top,
                "instrument-components",
                icons::Lucide::KeyboardMusic,
                "Show instrument components catalog",
                selected,
                guard,
            )
        }),
        library: toggle_at(
            &mut rail,
            effects_at,
            "library",
            icons::Lucide::Library,
            "Show effects catalog",
            catalogs.effects,
            guard,
        ),
        chords: catalogs.chords.map(|selected| {
            toggle_at(
                &mut rail,
                catalog_top
                    + Vec2::new(
                        0.0,
                        if catalogs.components.is_some() {
                            2.0 * step
                        } else {
                            step
                        },
                    ),
                "chords",
                icons::Lucide::Piano,
                "Show chords catalog",
                selected,
                guard,
            )
        }),
        lane: toggle_at(
            &mut rail,
            bottom,
            "effects-lane",
            icons::Lucide::GalleryHorizontal,
            "Show effects lane",
            lane_visible,
            guard,
        ),
        editor: editor_visible.map(|selected| {
            toggle_at(
                &mut rail,
                bottom - Vec2::new(0.0, step),
                "timeline-editor",
                icons::Lucide::PanelBottom,
                "Show Timeline editor",
                selected,
                guard,
            )
        }),
    }
}

/// Timeline-local rail. Its caller reserves this width outside canvas interactions.
pub(super) fn right_panels(
    ui: &mut Ui,
    bounds: Rect,
    selected: bool,
    mixer_selected: bool,
    guard: (bool, bool),
) -> (egui::Response, egui::Response) {
    paint_right_rail(ui, bounds);
    let inset = (WIDTH - BUTTON_SIZE) * 0.5;
    let mut rail = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("timeline-right-toolbar")
            .max_rect(bounds),
    );
    rail.set_clip_rect(bounds.intersect(ui.clip_rect()));
    let clip = toggle_at(
        &mut rail,
        bounds.min + Vec2::splat(inset),
        "clip-settings",
        icons::Lucide::FileHeadphone,
        "Show clip settings",
        selected,
        guard,
    );
    let mixer = toggle_at(
        &mut rail,
        bounds.min + Vec2::new(inset, inset + BUTTON_SIZE + inset),
        "track-mixer",
        icons::Lucide::SlidersVertical,
        "Show track mixer",
        mixer_selected,
        guard,
    );
    (clip, mixer)
}

pub(super) fn toggle_at(
    ui: &mut Ui,
    position: egui::Pos2,
    id: &str,
    icon: icons::Lucide,
    name: &str,
    selected: bool,
    guard: (bool, bool),
) -> egui::Response {
    let mut button = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("timeline-toolbar", id))
            .max_rect(Rect::from_min_size(position, Vec2::splat(BUTTON_SIZE)))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    button.set_clip_rect(ui.clip_rect());
    crate::drag::guarded(&mut button, guard.0, guard.1, |ui| {
        icons::borderless_toggle(ui, icon, name, selected, Vec2::splat(BUTTON_SIZE))
    })
    .inner
}
