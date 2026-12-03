//! Temporary unit-strip gesture state. Models change only after a valid release.
use crate::drag;
use egui::Id;
use egui::{Context, Pos2, Rect, Response, Ui};
use std::{any::Any, sync::Arc};

#[derive(Clone)]
struct State {
    host: egui::Id,
    owner: egui::Id,
    unit: Id,
    original: Arc<dyn Any + Send + Sync>,
    origin: Pos2,
    focus: egui::Id,
    active: bool,
    frame: u64,
}
fn key() -> egui::Id {
    egui::Id::new("modulation-strip-drag")
}
fn host_key() -> egui::Id {
    key().with("host")
}
fn state(ctx: &Context) -> Option<State> {
    ctx.data(|d| d.get_temp(key()))
}
fn clear(ctx: &Context) {
    ctx.data_mut(|d| d.remove::<State>(key()));
}
/// True while a strip owns a press, including before movement starts.
pub fn dragging(ctx: &Context) -> bool {
    state(ctx).is_some()
}
/// True once the pointer has moved far enough to start a reorder.
pub fn drag_active(ctx: &Context) -> bool {
    state(ctx).is_some_and(|s| s.active)
}
pub fn begin_frame(ui: &Ui, host: egui::Id, allowed: bool) {
    ui.ctx().data_mut(|d| d.insert_temp(host_key(), host));
    let Some(mut s) = state(ui.ctx()) else { return };
    if !allowed || drag::cancelled(ui) || s.host != host {
        if ui.input(|i| i.focused && i.key_pressed(egui::Key::Escape)) {
            drag::restore_focus(ui.ctx(), s.focus);
        }
        clear(ui.ctx());
    } else if !s.active && drag::crossed_threshold(ui, s.origin) {
        s.active = true;
        ui.ctx().data_mut(|d| d.insert_temp(key(), s));
    }
}
pub fn end_frame(ctx: &Context) {
    if state(ctx).is_some_and(|s| s.frame != ctx.cumulative_frame_nr()) {
        clear(ctx);
    }
}
pub fn owner(ui: &Ui) -> egui::Id {
    ui.make_persistent_id("modulation-strip-order")
}
pub fn active(ui: &Ui, owner: egui::Id) -> bool {
    let Some(mut s) = state(ui.ctx()).filter(|s| s.owner == owner) else {
        return false;
    };
    if drag::cancelled(ui) || crate::drag::skipped_frame(s.frame, ui.ctx().cumulative_frame_nr()) {
        clear(ui.ctx());
        return false;
    }
    s.active |= drag::crossed_threshold(ui, s.origin);
    s.frame = ui.ctx().cumulative_frame_nr();
    let active =
        s.active && ui.input(|i| i.pointer.primary_down() && !i.pointer.primary_released());
    ui.ctx().data_mut(|d| d.insert_temp(key(), s));
    active
}
pub fn arm<T: Clone + Send + Sync + 'static>(
    ui: &Ui,
    owner: egui::Id,
    response: &Response,
    unit: Id,
    original: &[T],
) {
    arm_items(
        ui,
        owner,
        response,
        unit,
        || Arc::new(original.to_vec()),
        "Drag strip space to reorder.",
    );
}
fn arm_items(
    ui: &Ui,
    owner: egui::Id,
    response: &Response,
    unit: Id,
    original: impl FnOnce() -> Arc<dyn Any + Send + Sync>,
    _tooltip: &str,
) {
    response
        .clone()
        .on_hover_cursor(egui::CursorIcon::Grab)
        .on_hover_text("Reorder strips");
    if dragging(ui.ctx()) {
        return;
    }
    let Some(origin) = drag::press_origin(ui, response) else {
        return;
    };
    response.request_focus();
    let host = ui
        .ctx()
        .data(|d| d.get_temp(host_key()))
        .unwrap_or(egui::Id::NULL);
    let frame = ui.ctx().cumulative_frame_nr();
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            key(),
            State {
                host,
                owner,
                unit,
                original: original(),
                origin,
                focus: response.id,
                active: false,
                frame,
            },
        )
    });
}
pub fn finish<T: Clone + PartialEq + Send + Sync + 'static>(
    ui: &Ui,
    owner: egui::Id,
    items: &mut Vec<T>,
    slots: &[(Id, Rect)],
    bounds: Rect,
) {
    finish_with_copy(ui, owner, items, slots, bounds, None);
}

/// A copy operation is supplied only while the host's copy modifier is held.
pub fn finish_with_copy<T: Clone + PartialEq + Send + Sync + 'static>(
    ui: &Ui,
    owner: egui::Id,
    items: &mut Vec<T>,
    slots: &[(Id, Rect)],
    bounds: Rect,
    copy: Option<fn(&T) -> T>,
) {
    let unchanged = state(ui.ctx()).is_some_and(|s| {
        s.original
            .downcast_ref::<Vec<T>>()
            .is_some_and(|original| items == original)
    });
    if let Some((old, index)) = finish_drop(ui, owner, unchanged, slots, bounds, copy.is_some()) {
        let item = match copy {
            Some(duplicate) => duplicate(&items[old]),
            None => items.remove(old),
        };
        items.insert(index, item);
    }
}
fn finish_drop(
    ui: &Ui,
    owner: egui::Id,
    unchanged: bool,
    slots: &[(Id, Rect)],
    bounds: Rect,
    copy: bool,
) -> Option<(usize, usize)> {
    let mut s = state(ui.ctx()).filter(|s| s.owner == owner)?;
    if drag::cancelled(ui) || !unchanged {
        clear(ui.ctx());
        return None;
    }
    s.active |= drag::crossed_threshold(ui, s.origin);
    s.frame = ui.ctx().cumulative_frame_nr();
    let target = if s.active {
        ui.input(|i| i.pointer.latest_pos())
            .filter(|p| bounds.contains(*p))
            .and_then(|p| {
                let old = slots.iter().position(|(id, _)| *id == s.unit)?;
                let slot = drag::insertion_slot(p, slots.iter().map(|(_, r)| *r));
                let index = slot - usize::from(!copy && old < slot);
                (copy || index != old).then_some((slot, index, old))
            })
    } else {
        None
    };
    if s.active {
        if let Some((slot, _, _)) = target {
            drag::insertion_line(
                ui,
                &slots.iter().map(|(_, r)| *r).collect::<Vec<_>>(),
                slot,
                bounds,
            );
        }
        ui.ctx().set_cursor_icon(match (target.is_some(), copy) {
            (true, true) => egui::CursorIcon::Copy,
            (true, false) => egui::CursorIcon::Grabbing,
            (false, _) => egui::CursorIcon::NotAllowed,
        });
        ui.ctx().request_repaint();
    }
    if ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary)) {
        clear(ui.ctx());
        drag::restore_focus(ui.ctx(), s.focus);
        return target.map(|(_, index, old)| (old, index));
    } else if !ui.input(|i| i.pointer.primary_down()) {
        clear(ui.ctx());
    } else {
        ui.ctx().data_mut(|d| d.insert_temp(key(), s));
    }
    None
}
pub fn scroll(ui: &Ui) {
    if state(ui.ctx()).is_some_and(|s| s.active) {
        drag::scroll_near_edges(ui, drag::Axis::Horizontal, 360.0);
    }
}
