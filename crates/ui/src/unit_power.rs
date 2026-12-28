//! Context-menu power actions share one target state and commit through their owning lane.
use daw_core::{InstrumentBusSettings, InstrumentComponent, InstrumentLayerSettings};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const TAG: &str = "unit-power-menu";

/// Transient scope data shares group power actions and the unit's UI selection.
#[derive(Clone)]
pub(super) struct PowerMenu {
    enable: bool,
    requested: Arc<AtomicBool>,
    remove_requested: Arc<AtomicBool>,
}
impl PowerMenu {
    pub fn new(states: impl IntoIterator<Item = bool>) -> Self {
        Self {
            enable: !states.into_iter().all(|enabled| enabled),
            requested: Default::default(),
            remove_requested: Default::default(),
        }
    }
    pub fn scope(&self, id: impl egui::AsIdSalt, selected: bool) -> egui::UiBuilder {
        egui::UiBuilder::new().id_salt(id).ui_stack_info(
            crate::unit_selection::scope_info(selected).with_tag_value(TAG, self.clone()),
        )
    }
    pub fn action(&self) -> Option<bool> {
        self.requested
            .load(Ordering::Relaxed)
            .then_some(self.enable)
    }
    pub fn removing(&self) -> bool {
        self.remove_requested.load(Ordering::Relaxed)
    }
    pub fn show(&self, ui: &mut egui::Ui) {
        if ui
            .add_enabled(
                ui.input(|input| input.focused),
                egui::Button::new(if self.enable { "Enable" } else { "Disable" }),
            )
            .clicked()
        {
            self.requested.store(true, Ordering::Relaxed);
            ui.close();
        }
    }
    pub fn from_ui(ui: &egui::Ui) -> Option<Self> {
        ui.stack()
            .iter()
            .find_map(|s| s.tags().get_downcast::<Self>(TAG).cloned())
    }
}

pub(super) fn show_controls(
    ui: &mut egui::Ui,
    power: Option<&PowerMenu>,
    collapsed: Option<&mut bool>,
) {
    if let Some(power) = power {
        power.show(ui);
    } else {
        ui.add_enabled(false, egui::Button::new("Disable"));
    }
    let is_collapsed = collapsed.as_deref().copied().unwrap_or(false);
    if ui
        .add_enabled(
            collapsed.is_some() && ui.input(|input| input.focused),
            egui::Button::new(if is_collapsed { "Expand" } else { "Collapse" }),
        )
        .clicked()
        && let Some(collapsed) = collapsed
    {
        *collapsed = !is_collapsed;
        ui.close();
    }
}

pub(super) fn remove_component_item(ui: &mut egui::Ui, menu: Option<&PowerMenu>) -> bool {
    if !remove_item(ui, true) {
        return false;
    }
    if let Some(menu) = menu {
        menu.remove_requested.store(true, Ordering::Relaxed);
        return false;
    }
    true
}

pub(super) fn remove_item(ui: &mut egui::Ui, enabled: bool) -> bool {
    crate::menus::separator(ui);
    if ui
        .add_enabled(
            enabled && ui.input(|input| input.focused),
            egui::Button::new("Remove"),
        )
        .clicked()
    {
        ui.close();
        return true;
    }
    false
}

pub(super) fn replace_source_item(ui: &mut egui::Ui, current: &str) -> Option<&'static str> {
    use daw_core::instrument_catalog::{Category, ENTRIES};
    crate::menus::separator(ui);
    let mut replacement = None;
    crate::menus::submenu(ui, "Replace with", |ui| {
        for entry in ENTRIES
            .iter()
            .filter(|entry| entry.category == Category::Sources)
        {
            if ui
                .add_enabled(
                    current != entry.type_id && ui.input(|input| input.focused),
                    egui::Button::new(entry.name),
                )
                .clicked()
            {
                replacement = Some(entry.type_id);
                ui.close();
            }
        }
    });
    if replacement.is_some() {
        ui.close();
    }
    replacement
}

pub(super) fn layer_enabled(
    owner: &mut InstrumentLayerSettings,
    unit: InstrumentComponent,
) -> Option<&mut bool> {
    match unit {
        InstrumentComponent::Oscillators => Some(&mut owner.oscillator_enabled),
        InstrumentComponent::Sampler => owner.sampler.as_mut().map(|s| &mut s.enabled),
        InstrumentComponent::Hosted => owner
            .hosted
            .as_mut()
            .and_then(daw_core::HostedSource::settings_mut)
            .map(|s| &mut s.enabled),
        InstrumentComponent::Noise => owner.noise.as_mut().map(|s| &mut s.enabled),
        InstrumentComponent::Amplitude => Some(&mut owner.amplitude.enabled),
        InstrumentComponent::Envelope(id) => owner
            .envelopes
            .iter_mut()
            .find(|u| u.id == id)
            .map(|u| &mut u.enabled),
        InstrumentComponent::Lfo(id) => owner
            .lfos
            .iter_mut()
            .find(|u| u.id == id)
            .map(|u| &mut u.enabled),
        InstrumentComponent::Macros => Some(&mut owner.macro_module.enabled),
        _ => None,
    }
}

pub(super) fn bus_enabled(
    owner: &mut InstrumentBusSettings,
    unit: InstrumentComponent,
) -> Option<&mut bool> {
    match unit {
        InstrumentComponent::Envelope(id) => owner
            .envelopes
            .iter_mut()
            .find(|u| u.id == id)
            .map(|u| &mut u.enabled),
        InstrumentComponent::Lfo(id) => owner
            .lfos
            .iter_mut()
            .find(|u| u.id == id)
            .map(|u| &mut u.enabled),
        InstrumentComponent::Macros => Some(&mut owner.macro_module.enabled),
        _ => None,
    }
}

/// Popup closure clears focus at the end of its frame. Restore the owning header
/// on the next frame so the lane keeps its selection and keyboard actions.
pub(super) fn schedule_focus(ui: &egui::Ui, header: &egui::Response) {
    schedule_focus_id(ui.ctx(), header.id);
}
pub(super) fn schedule_focus_id(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("unit-menu-refocus"), Some(id)));
    ctx.request_repaint();
}
pub(super) fn restore_focus(ctx: &egui::Context) {
    if let Some(id) = ctx.data_mut(|data| {
        data.remove_temp::<Option<egui::Id>>(egui::Id::new("unit-menu-refocus"))
            .flatten()
    }) {
        ctx.memory_mut(|memory| memory.request_focus(id));
    }
}

fn focus_pending(ctx: &egui::Context) -> bool {
    ctx.data(|data| {
        data.get_temp::<Option<egui::Id>>(egui::Id::new("unit-menu-refocus"))
            .flatten()
            .is_some()
    })
}

pub(super) fn keeps_selection(ui: &egui::Ui) -> bool {
    ui.is_enabled()
        && ui.input(|input| input.focused)
        && (egui::Popup::is_any_open(ui.ctx()) || focus_pending(ui.ctx()))
}
