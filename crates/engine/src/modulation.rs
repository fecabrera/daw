use super::continuous_modulation::ProviderControl;
use daw_core::{
    EnvelopeInstance, EnvelopeMode, EnvelopeSettings, Modulation, ModulationSourceId,
    ModulationValue,
};
use daw_envelope::Envelope;
pub(crate) use daw_unit_core::ModulationRoute as Route;
use daw_unit_core::{ModulationOutput, ModulationSourceContext, ProcessingContext};
#[derive(Clone)]
pub(crate) struct Control {
    pub source: ModulationSourceId,
    pub mode: EnvelopeMode,
    pub envelope: Envelope,
    output: ModulationOutput,
    pub routes: Vec<Route>,
}
impl Control {
    pub fn new(
        source: ModulationSourceId,
        settings: &EnvelopeInstance,
        context: ProcessingContext,
    ) -> Self {
        Self::prepare(
            source,
            settings.mode,
            settings.settings,
            &settings.modulations,
            settings.present && settings.enabled,
            context,
        )
    }
    pub fn private_contour(
        layer: daw_core::Id,
        settings: EnvelopeSettings,
        routes: &[Modulation],
        context: ProcessingContext,
    ) -> Self {
        Self::prepare(
            ModulationSourceId {
                layer,
                unit: daw_core::Id::nil(),
            },
            EnvelopeMode::PerNote,
            settings,
            routes,
            true,
            context,
        )
    }
    fn prepare(
        source: ModulationSourceId,
        mode: EnvelopeMode,
        settings: EnvelopeSettings,
        routes: &[Modulation],
        enabled: bool,
        context: ProcessingContext,
    ) -> Self {
        Self {
            source,
            mode,
            routes: routes
                .iter()
                .map(|r| Route::new(*r, context.sample_rate_hz))
                .collect(),
            envelope: Envelope::new(settings, context).with_modulation_scope(mode.into()),
            output: ModulationOutput::new(source, enabled, context),
        }
    }
    pub fn retarget(&mut self, next: &mut Self) {
        self.envelope.set_settings(next.envelope.settings());
        self.output.retarget(&next.output);
        daw_unit_core::retarget_modulation_routes(&mut self.routes, &mut next.routes);
    }
    pub fn matches_contour(&self, other: &Self) -> bool {
        self.envelope.settings() == other.envelope.settings()
            && self
                .routes
                .iter()
                .map(|route| route.settings)
                .eq(other.routes.iter().map(|route| route.settings))
    }
    pub fn transfer_contour_to(&mut self, next: &mut Self) {
        std::mem::swap(&mut self.envelope, &mut next.envelope);
        std::mem::swap(&mut self.routes, &mut next.routes);
    }
    pub fn reset(&mut self) {
        self.envelope.reset();
        self.output.reset();
        for r in &mut self.routes {
            r.reset();
        }
    }
    pub fn note_on(&mut self, duration: Option<u64>) {
        for route in &mut self.routes {
            route.reset();
        }
        if self.routes.is_empty() {
            self.envelope.note_on_with_duration(duration);
        } else {
            self.envelope.note_on_modulated(duration);
        }
    }
    pub fn tick(
        &mut self,
        local: &[ModulationValue],
        shared: &[ModulationValue],
        context: daw_unit_core::ModulationContext,
    ) -> ModulationValue {
        if self.routes.is_empty() && !self.envelope.has_modulation_offsets() {
            return self.output.sample(&mut self.envelope, Default::default());
        }
        super::continuous_modulation::sample_provider(
            &mut self.envelope,
            &mut self.output,
            &mut self.routes,
            (local, shared),
            context,
            ModulationSourceContext {
                frame: context.frame,
                tempo_bpm: context.tempo_bpm,
                musical: context.musical,
                ..Default::default()
            },
        )
    }
}

/// Prepare the common provider dependency graph once, outside sample processing.
pub(crate) fn provider_order<'a>(
    nodes: impl Iterator<Item = (ModulationSourceId, &'a [Route])>,
) -> Vec<usize> {
    let nodes: Vec<_> = nodes
        .map(|(id, routes)| (id, routes.iter().map(|r| r.settings).collect::<Vec<_>>()))
        .collect();
    daw_unit_core::modulation_dependency_order(
        &nodes
            .iter()
            .map(|(id, routes)| (*id, routes.as_slice()))
            .collect::<Vec<_>>(),
    )
    .expect("validated modulation graph")
}
/// Event-prefix metadata. Envelope note-on resets its contour, so exact reconstruction
/// needs only the latest retrigger, the current/last legato group, and its final release.
#[derive(Clone, Copy, Default)]
pub(crate) struct NoteState {
    held: usize,

    durations: [Option<u64>; 2],
    starts: [Option<u64>; 2],
    released: Option<u64>,
}
impl NoteState {
    pub fn held_only(self) -> Self {
        if self.held == 0 {
            Self::default()
        } else {
            self
        }
    }

    pub fn mapped(self, map: impl Fn(u64) -> u64) -> Self {
        Self {
            held: self.held,
            starts: self.starts.map(|s| s.map(&map)),
            released: self.released.map(&map),
            durations: std::array::from_fn(|i| {
                self.durations[i].map(|d| {
                    self.starts[i].map_or(d, |s| map(s.saturating_add(d)).saturating_sub(map(s)))
                })
            }),
        }
    }
    pub fn record(&mut self, on: bool, frame: u64, duration: u64) {
        if on {
            self.starts[0] = Some(frame);
            self.durations[0] = Some(duration);
            if self.held == 0 {
                self.starts[1] = Some(frame);
                self.durations[1] = Some(duration);
            }
            self.held += 1;
        } else {
            self.held = self.held.saturating_sub(1);
            if self.held == 0 {
                self.released = Some(frame);
            }
        }
    }
}

#[derive(Clone)]
pub(crate) struct SharedControls {
    pub controls: Vec<Control>,
    pub values: Vec<ModulationValue>,
    pub index: daw_unit_core::ModulationSourceIndex,
    providers: Vec<ProviderControl>,
    live_held: usize,
    // A final physical note-off owns its tail across arrangement-only resets.
    live_release: bool,
    live_origins: [Option<i128>; 2],
    order: Vec<usize>,
    held: usize,
    note_durations: [Option<u64>; 2],
    note_ages: [u64; 2],
    frame: u64,
    release_frames: u64,
    transport_clock: super::lfo::TransportClock,
}
/// A clip can end while its instrument-wide Envelope is in Release. Keep
/// that state separate from the shared Envelope that receives the next note.
#[derive(Clone)]
pub(crate) struct DetachedRelease {
    controls: Vec<Control>,
    pub values: Vec<ModulationValue>,
    pub age: Option<u64>,
}
impl DetachedRelease {
    pub fn new(shared: &SharedControls) -> Self {
        Self {
            controls: shared.controls.clone(),
            values: shared.values.clone(),
            age: None,
        }
    }
    pub fn heap_bytes(&self) -> u64 {
        use daw_unit_core::memory::vec_bytes;
        vec_bytes(&self.values)
            + vec_bytes(&self.controls)
            + self
                .controls
                .iter()
                .map(|control| vec_bytes(&control.routes))
                .sum::<u64>()
    }
    pub fn compatible(&self, other: &Self) -> bool {
        self.values.len() == other.values.len()
            && self.controls.len() == other.controls.len()
            && self.controls.iter().zip(&other.controls).all(|(a, b)| {
                a.source == b.source && a.mode == b.mode && a.routes.len() == b.routes.len()
            })
    }
    pub fn retarget(&mut self, prepared: &mut Self) {
        for (old, next) in self.controls.iter_mut().zip(&mut prepared.controls) {
            old.retarget(next);
        }
    }
    pub fn capture(&mut self, shared: &SharedControls) {
        self.age = None;
        if shared.held != 0
            || shared.live_release
            || shared.controls.iter().all(|c| c.envelope.is_idle())
        {
            return;
        }
        self.age = Some(shared.release_frames);
        self.values.copy_from_slice(&shared.values);
        for (target, source) in self.controls.iter_mut().zip(&shared.controls) {
            target.envelope = source.envelope.clone();
            target.output = source.output.clone();
            target.routes.clone_from_slice(&source.routes);
        }
    }
    pub fn tick(&mut self, shared: &SharedControls, context: ModulationSourceContext) {
        let Some(age) = &mut self.age else { return };
        *age = age.saturating_add(1);
        self.values[self.controls.len()..].copy_from_slice(&shared.values[self.controls.len()..]);
        for &slot in &shared.order {
            if let Some(control) = self.controls.get_mut(slot) {
                let mut value = control.tick(
                    &[],
                    &self.values,
                    daw_unit_core::ModulationContext {
                        shared_sources: Some(&shared.index),
                        frame: context.frame,
                        tempo_bpm: context.tempo_bpm,
                        musical: context.musical,
                        ..Default::default()
                    },
                );
                value.release_age = Some(*age);
                self.values[slot] = value;
            }
        }
        if self
            .controls
            .iter()
            .all(|control| control.envelope.is_idle())
        {
            self.age = None;
        }
    }
}

impl SharedControls {
    pub fn heap_bytes(&self) -> u64 {
        use daw_unit_core::memory::vec_bytes;
        vec_bytes(&self.controls)
            + self
                .controls
                .iter()
                .map(|c| vec_bytes(&c.routes))
                .sum::<u64>()
            + vec_bytes(&self.providers)
            + self
                .providers
                .iter()
                .map(ProviderControl::heap_bytes)
                .sum::<u64>()
            + vec_bytes(&self.values)
            + vec_bytes(&self.order)
            + self.index.heap_bytes()
    }

    pub fn new(controls: Vec<Control>) -> Self {
        let values: Vec<_> = controls
            .iter()
            .map(|e| ModulationValue {
                range: daw_unit_core::ModulationRange::Unipolar,
                behavior: daw_unit_core::ModulationBehavior::Contour,
                source: e.source,
                value: 0.0,
                weight: 0.0,
                release_age: None,
            })
            .collect();
        let order = provider_order(controls.iter().map(|e| (e.source, e.routes.as_slice())));
        Self {
            controls,
            order,
            index: daw_unit_core::ModulationSourceIndex::from_values(&values),
            values,
            providers: Vec::new(),
            held: 0,
            live_held: 0,
            live_release: false,
            live_origins: [None; 2],
            note_durations: [None; 2],
            note_ages: [0; 2],
            frame: 0,
            release_frames: 0,
            transport_clock: Default::default(),
        }
    }
    pub fn with_providers(mut self, mut providers: Vec<ProviderControl>) -> Self {
        providers.sort_by_key(|l| (l.source.layer, l.source.unit));
        self.order = provider_order(
            self.controls
                .iter()
                .map(|e| (e.source, e.routes.as_slice()))
                .chain(providers.iter().map(|p| (p.source, p.routes.as_slice()))),
        );
        self.values
            .extend(providers.iter().map(|l| ModulationValue {
                source: l.source,
                value: 0.0,
                weight: 0.0,
                range: daw_unit_core::ModulationRange::Unipolar,
                behavior: daw_unit_core::ModulationBehavior::Continuous,
                release_age: None,
            }));
        self.index = daw_unit_core::ModulationSourceIndex::from_values(&self.values);
        self.providers = providers;
        self
    }
    pub fn reset(&mut self) {
        self.transport_clock = Default::default();
        self.live_held = 0;
        self.live_release = false;
        self.live_origins = [None; 2];
        self.reset_notes();
        for provider in &mut self.providers {
            provider.reset();
        }
    }
    pub fn reset_notes(&mut self) {
        if self.live_held > 0 {
            self.held = self.live_held;
            return;
        }
        if self.live_release_active() {
            return;
        }
        self.live_release = false;
        for e in &mut self.controls {
            e.reset();
        }
        for v in self
            .values
            .iter_mut()
            .take(self.controls.len() + self.providers.len())
        {
            v.value = 0.0;
            v.weight = 0.0;
        }
        self.held = 0;
        self.note_durations = [None; 2];
        self.note_ages = [0; 2];
        self.frame = 0;
        self.release_frames = 0;
    }
    /// Returns whether the live release took priority over reconstructed note history.
    pub fn reconstruct(&mut self, state: NoteState, frame: u64) -> bool {
        if self.live_held > 0 {
            self.held = state.held.saturating_add(self.live_held);
            return false;
        }
        if state.held == 0 && self.live_release_active() {
            return true;
        }
        self.live_release = false;
        self.reset_notes();
        self.held = state.held;
        self.note_durations = state.durations;
        let end = if state.held == 0 {
            state.released.unwrap_or(frame)
        } else {
            frame
        };
        self.note_ages = state
            .starts
            .map(|start| start.map_or(0, |start| end.saturating_sub(start)));
        self.release_frames = if state.held == 0 {
            frame.saturating_sub(state.released.unwrap_or(0))
        } else {
            0
        };
        self.frame = frame;
        for control in &mut self.controls {
            let index = usize::from(control.mode == EnvelopeMode::Legato);
            if let Some(start) = state.starts[index] {
                control.note_on(state.durations[index]);
                let frames = end.saturating_sub(start);
                if frames > 0 {
                    control.envelope.advance(frames);
                }
                if state.held == 0 {
                    control.envelope.note_off();
                    control.envelope.advance(frame.saturating_sub(end));
                }
            }
        }
        false
    }
    pub fn end(&mut self) {
        if self.held <= self.live_held {
            return;
        }
        self.held = self.live_held;
        if self.live_held > 0 {
            return;
        }
        self.start_release(false);
    }
    fn start_release(&mut self, live: bool) {
        self.live_release = live;
        self.release_frames = 0;
        for e in &mut self.controls {
            e.envelope.note_off();
        }
    }
    #[cfg(test)]
    pub fn advance_to(&mut self, frame: u64) {
        if self.held > 0 {
            for age in &mut self.note_ages {
                *age = age.saturating_add(frame.saturating_sub(self.frame));
            }
        }
        if self.held == 0 {
            self.release_frames = self
                .release_frames
                .saturating_add(frame.saturating_sub(self.frame));
        }
        for e in &mut self.controls {
            e.envelope.advance(frame.saturating_sub(self.frame));
        }
        self.frame = frame;
    }
    pub fn live_event(&mut self, on: bool) {
        if on {
            let origin = Some(i128::from(self.frame.saturating_add(1)));
            self.live_origins[0] = origin;
            if self.held == 0 {
                self.live_origins[1] = origin;
            }
            self.live_held += 1;
        } else {
            self.live_held = self.live_held.saturating_sub(1);
        }
        self.note_event(on, None, true);
    }
    pub fn event(&mut self, on: bool, duration_frames: Option<u64>) {
        self.note_event(on, duration_frames, false);
    }
    fn note_event(&mut self, on: bool, duration_frames: Option<u64>, live: bool) {
        if on {
            self.live_release = false;
            self.note_durations[0] = duration_frames;
            self.note_ages[0] = 0;
            if self.held == 0 {
                self.note_durations[1] = duration_frames;
                self.note_ages[1] = 0;
            }
            for e in &mut self.controls {
                if self.held == 0 || e.mode == EnvelopeMode::Retrigger {
                    e.note_on(duration_frames);
                }
            }
            self.held += 1;
        } else if self.held > 0 {
            self.held -= 1;
            if self.held == 0 {
                self.start_release(live);
            }
        }
    }
    pub fn live_release_active(&self) -> bool {
        self.live_release && self.controls.iter().any(|e| !e.envelope.is_idle())
    }
    pub fn live_contour_active(&self) -> bool {
        self.live_held > 0 || self.live_release_active()
    }
    pub fn adopt_live(&mut self, old: &Self) {
        self.live_held = old.live_held;
        self.held = self.held.saturating_add(old.live_held);
        self.live_origins = old.live_origins;
        if old.live_held > 0 {
            for control in &mut self.controls {
                control.note_on(None);
            }
        }
    }
    #[cfg(test)]
    pub fn tick(&mut self, context: ModulationSourceContext) {
        self.tick_clock(context, None, None);
    }
    pub fn tick_clock(
        &mut self,
        mut context: ModulationSourceContext,
        clock: Option<&daw_core::MusicalClock>,
        loop_region: Option<(u64, u64)>,
    ) {
        self.frame = context.frame;
        let transport = self.transport_clock.advance(context, clock, loop_region);
        if let Some(origin) = self.live_origins[0] {
            context.note_origin = Some(
                context
                    .note_origin
                    .map_or(origin, |scheduled| scheduled.max(origin)),
            );
        }
        if self.live_held > 0
            && let Some(origin) = self.live_origins[1]
        {
            context.legato_origin = Some(if self.held > self.live_held {
                context
                    .legato_origin
                    .map_or(origin, |scheduled| scheduled.min(origin))
            } else {
                origin
            });
        }
        if let (Some(clock), Some(musical)) = (clock, &mut context.musical) {
            musical.note_origin = context.note_origin.map(|f| clock.signed_quarter_at(f));
            musical.legato_origin = context.legato_origin.map(|f| clock.signed_quarter_at(f));
        }
        if self.held > 0 {
            for age in &mut self.note_ages {
                *age = age.saturating_add(1);
            }
        }
        if self.held == 0 {
            self.release_frames = self.release_frames.saturating_add(1);
        }
        for &slot in &self.order {
            self.values[slot] = if slot < self.controls.len() {
                let mut value = self.controls[slot].tick(
                    &[],
                    &self.values,
                    daw_unit_core::ModulationContext {
                        shared_sources: Some(&self.index),
                        frame: context.frame,
                        tempo_bpm: context.tempo_bpm,
                        musical: context.musical,
                        ..Default::default()
                    },
                );
                if self.held == 0 {
                    value.release_age = Some(self.release_frames);
                }
                value
            } else {
                self.providers[slot - self.controls.len()].tick(
                    &self.values,
                    &self.index,
                    context,
                    transport,
                )
            };
        }
    }
    pub fn envelope(&self, id: ModulationSourceId) -> Option<&daw_envelope::Envelope> {
        self.controls
            .iter()
            .find(|e| e.source == id)
            .map(|e| &e.envelope)
    }
    pub fn provider_values(&self, id: ModulationSourceId) -> Option<[f32; 2]> {
        self.providers
            .iter()
            .find(|l| l.source == id)
            .map(|l| l.values())
    }
    pub fn set_macro_value(
        &mut self,
        source: ModulationSourceId,
        settings: daw_core::MacroSettings,
    ) {
        if let Ok(index) = self
            .providers
            .binary_search_by_key(&(source.layer, source.unit), |p| {
                (p.source.layer, p.source.unit)
            })
        {
            self.providers[index].set_macro_value(settings);
        }
    }
    pub fn retarget(&mut self, next: &mut Self) {
        for n in &mut next.providers {
            if let Some(old) = self.providers.iter_mut().find(|old| old.source == n.source) {
                old.retarget(n);
            }
        }
        std::mem::swap(&mut self.providers, &mut next.providers);

        for n in &mut next.controls {
            if let Some(e) = self.controls.iter_mut().find(|e| e.source == n.source) {
                e.retarget(n);
                std::mem::swap(e, n);
            } else if self.held > 0 {
                let index = usize::from(n.mode == EnvelopeMode::Legato);
                n.envelope.note_on_with_duration(self.note_durations[index]);
                n.envelope.advance(self.note_ages[index]);
            }
        }
        for v in &mut next.values {
            if let Some(old) = self.values.iter().find(|old| old.source == v.source) {
                *v = *old;
            }
        }
        std::mem::swap(&mut self.controls, &mut next.controls);
        std::mem::swap(&mut self.values, &mut next.values);
        std::mem::swap(&mut self.index, &mut next.index);
        std::mem::swap(&mut self.order, &mut next.order);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use daw_unit_core::Modulation;
    use daw_unit_core::{CurveShape, EnvelopeSettings, EnvelopeStageSettings};
    fn shared(mode: EnvelopeMode) -> SharedControls {
        let e = EnvelopeInstance {
            mode,
            settings: EnvelopeSettings {
                attack: EnvelopeStageSettings {
                    time_ms: 100.0,
                    shape: CurveShape::Linear,
                    amount: 0.5,
                },
                decay: EnvelopeStageSettings {
                    time_ms: 0.0,
                    shape: CurveShape::Linear,
                    amount: 0.5,
                },
                sustain: 1.0,
                release: EnvelopeStageSettings {
                    time_ms: 100.0,
                    shape: CurveShape::Linear,
                    amount: 0.5,
                },
                ..Default::default()
            },
            ..Default::default()
        };
        SharedControls::new(vec![Control::new(
            ModulationSourceId {
                layer: daw_core::Id::from_u128(1),
                unit: e.id,
            },
            &e,
            ProcessingContext {
                sample_rate_hz: 1000,
                max_block_frames: 32,
            },
        )])
    }
    #[test]
    fn indexed_shared_restart_matches_complete_event_replay() {
        // Includes simultaneous notes, a long release, retriggers, idle gaps and new legato groups.
        let events = [
            (0, true, 80),
            (30, true, 40),
            (70, false, 0),
            (80, false, 0),
            (100, true, 20),
            (120, false, 0),
            (400, true, 30),
            (430, false, 0),
        ];
        for mode in [EnvelopeMode::Retrigger, EnvelopeMode::Legato] {
            for frame in [
                0, 29, 30, 70, 80, 99, 100, 119, 120, 180, 399, 400, 430, 1000,
            ] {
                let mut reference = shared(mode);
                let mut state = NoteState::default();
                for &(at, on, duration) in events.iter().filter(|e| e.0 <= frame) {
                    reference.advance_to(at);
                    reference.event(on, on.then_some(duration));
                    state.record(on, at, duration);
                }
                reference.advance_to(frame);
                let mut indexed = shared(mode);
                indexed.reconstruct(state, frame);
                for _ in 0..10 {
                    reference.tick(Default::default());
                    indexed.tick(Default::default());
                    for (a, b) in indexed.values.iter().zip(&reference.values) {
                        assert_eq!(
                            (a.value, a.weight, a.release_age),
                            (b.value, b.weight, b.release_age)
                        );
                    }
                }
                assert_eq!(indexed.note_ages, reference.note_ages);
                assert_eq!(indexed.note_durations, reference.note_durations);
            }
        }
    }
    #[test]
    fn shared_retrigger_and_legato_count_held_notes_and_release_after_the_last_off() {
        let mut retrigger = shared(EnvelopeMode::Retrigger);
        let mut legato = shared(EnvelopeMode::Legato);
        for s in [&mut retrigger, &mut legato] {
            s.event(true, None);
            for _ in 0..25 {
                s.tick(Default::default());
            }
            assert!((s.values[0].value - 0.25).abs() < 1e-6);
            s.event(true, None);
            s.tick(Default::default());
        }
        assert!((retrigger.values[0].value - 0.01).abs() < 1e-6);
        assert!((legato.values[0].value - 0.26).abs() < 1e-6);
        for s in [&mut retrigger, &mut legato] {
            s.event(false, None);
            for _ in 0..100 {
                s.tick(Default::default());
            }
            assert_eq!(s.values[0].value, 1.0);
            s.event(false, None);
            for _ in 0..100 {
                s.tick(Default::default());
            }
            assert_eq!(s.values[0].value, 0.0);
            assert!(s.controls[0].envelope.is_idle());
        }
    }
    #[test]
    fn note_relative_shared_modes_keep_the_triggering_length_and_live_addition_age() {
        for mode in [EnvelopeMode::Retrigger, EnvelopeMode::Legato] {
            let mut s = shared(mode);
            let mut settings = s.controls[0].envelope.settings();
            settings.timing = daw_core::EnvelopeTiming::Note;
            settings.attack_note = 1.0;
            s.controls[0].envelope.set_settings(settings);
            s.event(true, Some(100));
            for _ in 0..25 {
                s.tick(Default::default());
            }
            s.event(true, Some(200));
            for _ in 0..25 {
                s.tick(Default::default());
            }
            let expected = if mode == EnvelopeMode::Retrigger {
                0.125
            } else {
                0.5
            };
            assert!((s.values[0].value - expected).abs() < 1e-6);
            let mut next = shared(mode);
            next.controls[0].source.unit = daw_core::Id::from_u128(999);
            next.controls[0].envelope.set_settings(settings);
            s.retarget(&mut next);
            assert!((s.controls[0].envelope.level() - expected).abs() < 1e-6);
            s.event(false, None);
            assert_ne!(s.controls[0].envelope.stage(), daw_envelope::Stage::Release);
            s.event(false, None);
            assert_eq!(s.controls[0].envelope.stage(), daw_envelope::Stage::Release);
        }
    }
    #[test]
    fn shared_seek_reconstruction_and_fanout_do_not_advance_a_source_twice() {
        for mode in [EnvelopeMode::Retrigger, EnvelopeMode::Legato] {
            let mut played = shared(mode);
            let mut sought = shared(mode);
            played.event(true, None);
            for _ in 0..25 {
                played.tick(Default::default());
            }
            sought.event(true, None);
            sought.advance_to(25);
            sought.tick(Default::default());
            played.tick(Default::default());
            assert_eq!(played.values[0].value, sought.values[0].value);
            let mut route = Modulation::new(daw_core::ModulationParameter::Frequency);
            route.source = Some(sought.values[0].source);
            route.amount = 4.0;
            let mut a = Route::new(route, 1000);
            let mut b = Route::new(route, 1000);
            assert_eq!(a.sample(&[], &sought.values), b.sample(&[], &sought.values));
            assert_eq!(sought.values[0].value, sought.controls[0].envelope.level());
        }
    }
}
