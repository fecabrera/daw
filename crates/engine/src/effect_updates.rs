//! Worker-compiled effect transactions. No source schedule or unrelated DSP is rebuilt.
use super::{RenderPlan, Renderer, effects::EffectChain};
use daw_core::{
    EffectInstance, EffectSettings, Id, InstrumentComponent, MacroSettings, ModulationSourceId,
    Project, TrackKind,
};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiOutputSaturatorEdit {
    Append(Id),
    Drive(Id),
}

impl RenderPlan {
    /// Latency-neutral built-ins already use the smaller effect transaction.
    pub fn needs_live_effect_move(&self, next: &Self) -> bool {
        let hosted = !self.project.hosted_units().is_empty();
        let rate = self.project.sample_rate_hz;
        self.project
            .effect_chains()
            .zip(next.project.effect_chains())
            .any(|((owner, before), (destination, after))| {
                owner == destination
                    && !before.iter().map(|e| e.id).eq(after.iter().map(|e| e.id))
                    && (hosted
                        || super::latency::chain_frames(before, rate)
                            != super::latency::chain_frames(after, rate))
            })
    }

    /// Match one deletion and return the native unit identity when it was hosted.
    pub fn live_effect_removed(&self, next: &Self) -> Option<Option<Id>> {
        if self.external.offline
            || next.external.offline
            || self.external.publish != next.external.publish
        {
            return None;
        }
        match (&self.external.host, &next.external.host) {
            (Some(a), Some(b)) if std::sync::Arc::ptr_eq(a, b) => {}
            (None, None) => {}
            _ => return None,
        }
        match &next.single_effect_insert(self)?.unit {
            EffectSettings::Hosted(settings) => Some(Some(settings.id)),
            EffectSettings::Missing { .. } => None,
            _ => Some(None),
        }
    }

    pub fn hosted_effect_inserted(&self, next: &Self) -> Option<Id> {
        if self.external.offline
            || next.external.offline
            || self.external.publish != next.external.publish
            || !self
                .external
                .host
                .as_ref()
                .zip(next.external.host.as_ref())
                .is_some_and(|(a, b)| std::sync::Arc::ptr_eq(a, b))
        {
            return None;
        }
        match &self.single_effect_insert(next)?.unit {
            EffectSettings::Hosted(settings) => Some(settings.id),
            _ => None,
        }
    }

    pub fn builtin_effect_inserted(&self, next: &Self) -> Option<Id> {
        if self.external.offline
            || next.external.offline
            || self.external.publish != next.external.publish
            || !self.project.hosted_units().is_empty()
            || !next.project.hosted_units().is_empty()
        {
            return None;
        }
        let effect = self.single_effect_insert(next)?;
        (!matches!(
            effect.unit,
            EffectSettings::Hosted(_) | EffectSettings::Missing { .. }
        ))
        .then_some(effect.id)
    }

    /// Cheap request routing. Zero-latency built-ins use the targeted effect worker.
    pub fn latency_effect_count(&self) -> usize {
        self.project
            .all_effects()
            .filter(|effect| {
                super::latency::chain_frames(
                    std::slice::from_ref(effect),
                    self.project.sample_rate_hz,
                ) != 0
            })
            .count()
    }

    /// Compare the complete plan after removing the inserted effect.
    fn single_effect_insert<'a>(&self, next: &'a Self) -> Option<&'a EffectInstance> {
        let (target, before, after) = self
            .project
            .effect_chains()
            .zip(next.project.effect_chains())
            .find_map(|((owner, before), (target, after))| {
                (owner == target && after.len() == before.len() + 1)
                    .then_some((target, before, after))
            })?;
        let index = before
            .iter()
            .zip(after)
            .position(|(a, b)| a != b)
            .unwrap_or(before.len());
        let effect = &after[index];
        if before[index..] != after[index + 1..] {
            return None;
        }
        let mut normalized = next.clone();
        let (_, compact) = next.project.effect_chain(target)?;
        normalized
            .project
            .edit(target.edit(before.to_vec(), compact))
            .ok()?;
        if let daw_core::EffectChainTarget::Layer { track, layer } = target {
            // An inline drop can materialize the default order when inserting.
            // Restore its original representation only if the remaining order agrees.
            let before = self.project.instrument_snapshot(track)?;
            let after = normalized.project.instrument_snapshot(track)?;
            let order = if layer == before.main.id {
                (before.main.retained_units() == after.main.retained_units())
                    .then_some(before.main.component_order)
            } else {
                let before = before.layers.into_iter().find(|l| l.id == layer)?;
                let after = after.layers.iter().find(|l| l.id == layer)?;
                (before.retained_units() == after.retained_units())
                    .then_some(before.component_order)
            }?;
            if let Some(instrument) = normalized.project.instrument_settings_mut(track) {
                if layer == instrument.main.id {
                    instrument.main.component_order = order;
                } else {
                    instrument
                        .layers
                        .iter_mut()
                        .find(|l| l.id == layer)?
                        .component_order = order;
                }
            } else {
                // Beat Output uses the same Main order model with a separate owner.
                normalized
                    .project
                    .tracks
                    .iter_mut()
                    .filter_map(|t| t.beat.as_mut())
                    .find(|b| b.output.id == layer)?
                    .output
                    .component_order = order;
            }
        }
        self.same_processing_plan(&normalized).then_some(effect)
    }

    /// Match a single Output Saturator edit without ignoring other processing settings.
    pub fn midi_output_saturator_edit(&self, next: &Self) -> Option<MidiOutputSaturatorEdit> {
        if !self.beat_tracks.is_empty() || !next.beat_tracks.is_empty() {
            return None;
        }
        self.midi_output_edit(next)
    }

    pub(super) fn midi_output_edit(&self, next: &Self) -> Option<MidiOutputSaturatorEdit> {
        if self.external.offline != next.external.offline
            || self.external.publish != next.external.publish
            || self.project.tracks.len() != next.project.tracks.len()
        {
            return None;
        }
        let (index, (before, after)) = self
            .project
            .tracks
            .iter()
            .zip(&next.project.tracks)
            .enumerate()
            .find(|(_, (before, after))| before != after)?;
        if before.id != after.id || before.kind != TrackKind::Midi || after.kind != TrackKind::Midi
        {
            return None;
        }
        let before = &before.instrument.as_ref()?.main;
        let after = &after.instrument.as_ref()?.main;
        if before.id != after.id
            || !self.project.hosted_units().is_empty()
            || !next.project.hosted_units().is_empty()
        {
            return None;
        }
        let (edit, slot) = if let [prefix @ .., effect] = after.effects.as_slice()
            && prefix == before.effects
            && matches!(effect.unit, EffectSettings::Saturator(_))
        {
            let mut expected = before.retained_units();
            expected.push(InstrumentComponent::Effect(effect.id));
            if after.retained_units() != expected {
                return None;
            }
            (MidiOutputSaturatorEdit::Append(effect.id), None)
        } else {
            if before.effects.len() != after.effects.len() {
                return None;
            }
            let (slot, (old, new)) = before
                .effects
                .iter()
                .zip(&after.effects)
                .enumerate()
                .find(|(_, (old, new))| old != new)?;
            let (EffectSettings::Saturator(old_settings), EffectSettings::Saturator(new_settings)) =
                (&old.unit, &new.unit)
            else {
                return None;
            };
            if old.id != new.id || old_settings.drive_db == new_settings.drive_db {
                return None;
            }
            (
                MidiOutputSaturatorEdit::Drive(new.id),
                Some((slot, old_settings.drive_db)),
            )
        };
        self.same_processing_plan_with(next, |project| {
            let output = &mut project.tracks[index].instrument.as_mut().unwrap().main;
            if let Some((slot, drive_db)) = slot {
                if let EffectSettings::Saturator(settings) = &mut output.effects[slot].unit {
                    settings.drive_db = drive_db;
                }
            } else {
                output.effects.pop();
                output.component_order.clone_from(&before.component_order);
            }
        })
        .then_some(edit)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Owner {
    Master,
    Track(usize),
    Layer(usize, usize),
}

#[derive(Clone, Copy)]
pub(super) struct EffectMove {
    from: Owner,
    old_slot: usize,
    to: Owner,
    new_slot: usize,
}

fn same_effect_context(old: &RenderPlan, desired: &RenderPlan) -> bool {
    if old.external.offline
        || desired.external.offline
        || old.external.publish != desired.external.publish
    {
        return false;
    }
    match (&old.external.host, &desired.external.host) {
        (Some(a), Some(b)) if std::sync::Arc::ptr_eq(a, b) => {}
        (None, None) => {}
        _ => return false,
    }
    let mut a = old.clone();
    let mut b = desired.clone();
    clear_effects(&mut a.project);
    clear_effects(&mut b.project);
    a.same_processing_plan(&b)
}

/// Verify that every existing effect stays in its original chain and order.
pub(super) fn prepare_additions(old: &RenderPlan, desired: &RenderPlan) -> Option<Vec<Id>> {
    if !same_effect_context(old, desired) {
        return None;
    }
    let mut native = Vec::new();
    let mut added = false;
    for ((from, before), (to, after)) in owners(&old.project)
        .into_iter()
        .zip(owners(&desired.project))
    {
        if from != to {
            return None;
        }
        let mut existing = before.iter().peekable();
        for effect in after {
            if existing.peek() == Some(&effect) {
                existing.next();
            } else {
                added = true;
                if let EffectSettings::Hosted(settings) = &effect.unit {
                    native.push(settings.id);
                }
            }
        }
        if existing.next().is_some() {
            return None;
        }
    }
    added.then_some(native)
}

pub(super) fn prepare_moves(old: &RenderPlan, desired: &RenderPlan) -> Option<Vec<EffectMove>> {
    if !same_effect_context(old, desired) {
        return None;
    }
    let old = owners(&old.project);
    let next = owners(&desired.project);
    if old == next {
        return None;
    }
    let mut slots: HashMap<_, _> = old
        .iter()
        .flat_map(|(owner, effects)| {
            effects
                .iter()
                .enumerate()
                .map(|(slot, unit)| (unit.id, (*owner, slot, unit)))
        })
        .collect();
    let mut moves = Vec::new();
    for (to, effects) in next {
        for (new_slot, effect) in effects.iter().enumerate() {
            let (from, old_slot, before) = slots.remove(&effect.id)?;
            if before != effect {
                return None;
            }
            if from != to
                && !matches!(
                    effect.unit,
                    EffectSettings::Hosted(_) | EffectSettings::Missing { .. }
                )
            {
                moves.push(EffectMove {
                    from,
                    old_slot,
                    to,
                    new_slot,
                });
            }
        }
    }
    (slots.is_empty() && moves.len() <= 4096).then_some(moves)
}

struct ChainUpdate {
    owner: Owner,
    chain: EffectChain,
    settings: Vec<EffectInstance>,
    slots: Vec<Option<(Owner, usize, bool)>>,
    direct_slots: Option<Vec<usize>>,
}

/// Conservative reasons for retaining exact renderer preparation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum EffectUpdateFallback {
    Arrangement = 0,
    Latency = 1,
    Sidechain = 2,
    PublicationBudget = 3,
}

/// An owned transaction: consumed storage also receives retired processors and metadata.
/// Construct on a worker, apply at a processing boundary, destroy off the audio thread.
pub struct EffectUpdate {
    plan: RenderPlan,
    // Hosted controls already reach their processors. Their value-only update has no Macro writes.
    control_values: Option<Vec<MacroValueUpdate>>,
    chains: Vec<ChainUpdate>,
    effect_tracks: HashMap<Id, Option<usize>>,
    gain_targets: Vec<[f32; 4]>,
    send_targets: Option<super::send_routing::SendTargets>,
    live_edit: Option<LiveEdit>,
    end_frame: u64,
    prepared_processors: usize,
    fingerprint: u64,
}

enum LiveEdit {
    Mix(super::live_edits::MixTargets),
    FutureVelocity(super::live_edits::FutureVelocity),
}

struct MacroValueUpdate {
    track: usize,
    source: ModulationSourceId,
    settings: MacroSettings,
}

pub(super) fn fingerprint(plan: &RenderPlan) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    // Layer row order is presentation only; hash each chain under its stable owner.
    let mut effect_groups = Vec::new();
    for track in &plan.project.tracks {
        effect_groups.push(((Some(track.id), None), track.effects.as_slice()));
        if let Some(instrument) = &track.instrument {
            effect_groups.push((
                (Some(track.id), Some(instrument.main.id)),
                instrument.main.effects.as_slice(),
            ));
            let mut layers: Vec<_> = instrument.layers.iter().collect();
            layers.sort_by_key(|l| l.id);
            for layer in layers {
                effect_groups.push(((Some(track.id), Some(layer.id)), layer.effects.as_slice()));
            }
        }
    }
    effect_groups.push(((None, None), plan.project.master.effects.as_slice()));
    for (owner, effects) in effect_groups {
        owner.hash(&mut hash);
        effects.len().hash(&mut hash);
        for effect in effects {
            effect.id.hash(&mut hash);
            match &effect.unit {
                daw_core::EffectSettings::Hosted(s) => {
                    daw_unit_core::HOSTED_TYPE_ID.hash(&mut hash);
                    s.id.hash(&mut hash);
                    s.plugin.identity.hash(&mut hash);
                }
                daw_core::EffectSettings::HarmonicLift(_) => {
                    daw_unit_core::HARMONIC_LIFT_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::MultibandCompressor(_) => {
                    daw_unit_core::MULTIBAND_COMPRESSOR_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::Exciter(_) => {
                    daw_unit_core::EXCITER_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::MultibandEq(_) => {
                    daw_unit_core::MULTIBAND_EQ_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::Loudness(_) => {
                    daw_unit_core::LOUDNESS_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::Eq3(_) => daw_unit_core::EQ_TYPE_ID.hash(&mut hash),
                daw_core::EffectSettings::DriveV2(_) => {
                    daw_unit_core::DRIVE_V2_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::Drive(_) => daw_unit_core::DRIVE_TYPE_ID.hash(&mut hash),
                daw_core::EffectSettings::AutoFilter(_) => {
                    daw_unit_core::AUTO_FILTER_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::Filter(_) => {
                    daw_unit_core::FILTER_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::Compressor(_) => {
                    daw_unit_core::COMPRESSOR_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::Expander(_) => {
                    daw_unit_core::EXPANDER_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::Ott(_) => daw_unit_core::OTT_TYPE_ID.hash(&mut hash),
                daw_core::EffectSettings::Limiter(_) => {
                    daw_unit_core::LIMITER_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::StereoSpread(_) => {
                    daw_unit_core::STEREO_SPREAD_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::Saturator(_) => {
                    daw_unit_core::SATURATOR_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::Bitcrusher(_) => {
                    daw_unit_core::BITCRUSHER_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::TransientShaper(_) => {
                    daw_unit_core::TRANSIENT_SHAPER_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::Chorus(_) => {
                    daw_unit_core::CHORUS_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::AmbientReverb(_) => {
                    daw_unit_core::AMBIENT_REVERB_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::ShimmerReverb(_) => {
                    daw_unit_core::SHIMMER_REVERB_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::PlateReverb(_) => {
                    daw_unit_core::PLATE_REVERB_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::DirectionMixer(_) => {
                    daw_unit_core::DIRECTION_MIXER_TYPE_ID.hash(&mut hash)
                }
                daw_core::EffectSettings::Missing { type_id, .. } => type_id.hash(&mut hash),
            }
        }
    }
    hash.finish()
}

fn owners(project: &Project) -> Vec<(Owner, &[EffectInstance])> {
    let mut out = vec![(Owner::Master, project.master.effects.as_slice())];
    for (t, track) in project.tracks.iter().enumerate() {
        out.push((Owner::Track(t), &track.effects));
        if let Some(instrument) = &track.instrument {
            // MidiTrackRuntime stores buses in canonical ID order, independently of
            // the saved row order. Use that same order for every prepared slot reference.
            let mut layers: Vec<_> = instrument.layers.iter().collect();
            layers.sort_by_key(|layer| layer.id);
            for (l, layer) in layers.into_iter().enumerate() {
                out.push((Owner::Layer(t, l), &layer.effects));
            }
            out.push((
                Owner::Layer(t, instrument.layers.len()),
                &instrument.main.effects,
            ));
        }
    }
    out
}

fn clear_effects(project: &mut Project) {
    project.master.effects.clear();
    project.master.effects_compact = false;
    for track in &mut project.tracks {
        track.effects.clear();
        track.effects_compact = false;
        if let Some(instrument) = &mut track.instrument {
            for layer in &mut instrument.layers {
                layer.effects.clear();
                layer
                    .component_order
                    .retain(|c| !matches!(c, daw_core::InstrumentComponent::Effect(_)));
            }
            instrument.main.effects.clear();
            instrument
                .main
                .component_order
                .retain(|c| !matches!(c, daw_core::InstrumentComponent::Effect(_)));
        }
    }
}

fn clear_mix_gain_pan(project: &mut Project) {
    project.master.gain_db = 0.0;
    for track in &mut project.tracks {
        track.gain_db = 0.0;
        track.pan = 0.0;
    }
}

fn route_topology(a: &EffectSettings, b: &EffectSettings) -> bool {
    a.modulations().len() == b.modulations().len()
        && a.modulations().iter().zip(b.modulations()).all(|(a, b)| {
            let mut a = *a;
            a.amount = b.amount;
            a.enabled = b.enabled;
            a == *b
        })
}

// Presentation flags never retarget DSP. This comparison runs only on workers.
fn controls_changed(a: &EffectSettings, b: &EffectSettings) -> bool {
    macro_rules! compare {
        ($a:expr, $b:expr) => {{
            let mut a = $a.clone();
            a.collapsed = $b.collapsed;
            a.modulation_open = $b.modulation_open;
            a != *$b
        }};
    }
    match (a, b) {
        (EffectSettings::Eq3(a), EffectSettings::Eq3(b)) => compare!(a, b),
        (EffectSettings::Drive(a), EffectSettings::Drive(b)) => compare!(a, b),
        (EffectSettings::DriveV2(a), EffectSettings::DriveV2(b)) => compare!(a, b),
        (EffectSettings::AutoFilter(a), EffectSettings::AutoFilter(b)) => compare!(a, b),
        (EffectSettings::Filter(a), EffectSettings::Filter(b)) => compare!(a, b),
        (EffectSettings::Compressor(a), EffectSettings::Compressor(b))
        | (EffectSettings::Expander(a), EffectSettings::Expander(b)) => compare!(a, b),
        (EffectSettings::Ott(a), EffectSettings::Ott(b)) => compare!(a, b),
        (EffectSettings::Limiter(a), EffectSettings::Limiter(b)) => compare!(a, b),
        (EffectSettings::DirectionMixer(a), EffectSettings::DirectionMixer(b)) => compare!(a, b),
        (EffectSettings::StereoSpread(a), EffectSettings::StereoSpread(b)) => compare!(a, b),
        (EffectSettings::Saturator(a), EffectSettings::Saturator(b)) => compare!(a, b),
        (EffectSettings::Bitcrusher(a), EffectSettings::Bitcrusher(b)) => compare!(a, b),
        (EffectSettings::TransientShaper(a), EffectSettings::TransientShaper(b)) => compare!(a, b),
        (EffectSettings::Chorus(a), EffectSettings::Chorus(b)) => compare!(a, b),
        (EffectSettings::AmbientReverb(a), EffectSettings::AmbientReverb(b)) => compare!(a, b),
        (EffectSettings::ShimmerReverb(a), EffectSettings::ShimmerReverb(b)) => compare!(a, b),
        (EffectSettings::PlateReverb(a), EffectSettings::PlateReverb(b)) => compare!(a, b),
        (EffectSettings::HarmonicLift(a), EffectSettings::HarmonicLift(b)) => compare!(a, b),
        (EffectSettings::MultibandCompressor(a), EffectSettings::MultibandCompressor(b)) => {
            compare!(a, b)
        }
        (EffectSettings::Exciter(a), EffectSettings::Exciter(b)) => compare!(a, b),
        (EffectSettings::MultibandEq(a), EffectSettings::MultibandEq(b)) => compare!(a, b),
        (EffectSettings::Loudness(a), EffectSettings::Loudness(b)) => {
            let mut a = a.clone();
            a.collapsed = b.collapsed;
            a != *b
        }
        (EffectSettings::Missing { .. }, EffectSettings::Missing { .. }) => false,
        _ => true,
    }
}

fn reusable(a: &EffectSettings, b: &EffectSettings) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
        && a.band_ids().eq(b.band_ids())
        && route_topology(a, b)
}

impl EffectUpdate {
    /// The desktop already publishes authored values to the live native processor.
    /// Adopt the new plan for later operations without replacing that processor.
    fn prepare_hosted_values(previous: &RenderPlan, desired: &RenderPlan) -> Option<Self> {
        if previous.external.offline
            || desired.external.offline
            || !previous.external.publish
            || !desired.external.publish
            || !previous
                .external
                .host
                .as_ref()
                .zip(desired.external.host.as_ref())
                .is_some_and(|(a, b)| std::sync::Arc::ptr_eq(a, b))
        {
            return None;
        }
        let old: HashMap<_, _> = previous
            .project
            .hosted_units()
            .into_iter()
            .map(|(_, settings)| (settings.id, settings))
            .collect();
        let mut edits = Vec::new();
        for (_, next) in desired.project.hosted_units() {
            let before = old.get(&next.id)?;
            if *before == next {
                continue;
            }
            if next.edit_revision <= before.edit_revision {
                return None;
            }
            let mut normalized = next.clone();
            normalized.edit_revision = before.edit_revision;
            for (old, new) in before.parameters.iter().zip(&mut normalized.parameters) {
                if old.base_value != new.base_value && new.edit_revision <= old.edit_revision {
                    return None;
                }
                new.base_value = old.base_value;
                new.edit_revision = old.edit_revision;
            }
            if normalized != **before {
                return None;
            }
            edits.push(daw_core::Edit::SetHosted {
                unit_id: next.id,
                settings: Box::new(normalized),
            });
        }
        if edits.is_empty() {
            return None;
        }
        let mut normalized = true;
        let compatible = previous.same_processing_plan_with(desired, |project| {
            normalized = edits.into_iter().all(|edit| project.edit(edit).is_ok());
        });
        if !normalized || !compatible {
            return None;
        }
        Some(Self::control_values(
            desired.clone().prepare_beats(),
            Vec::new(),
        ))
    }

    fn control_values(plan: RenderPlan, values: Vec<MacroValueUpdate>) -> Self {
        Self {
            plan,
            control_values: Some(values),
            chains: Vec::new(),
            effect_tracks: HashMap::new(),
            gain_targets: Vec::new(),
            send_targets: None,
            live_edit: None,
            end_frame: 0,
            prepared_processors: 0,
            fingerprint: 0,
        }
    }

    fn prepare_macro_values(previous: &RenderPlan, desired: &RenderPlan) -> Option<Self> {
        if previous.external.offline != desired.external.offline
            || previous.external.publish != desired.external.publish
            || match (&previous.external.host, &desired.external.host) {
                (None, None) => false,
                (Some(old), Some(next)) => !std::sync::Arc::ptr_eq(old, next),
                _ => true,
            }
        {
            return None;
        }
        if macro_modules(&previous.project).eq(macro_modules(&desired.project)) {
            return None;
        }
        // Lower Beat owners before resolving the callback's MIDI runtime slots.
        let previous = previous.clone().prepare_beats();
        let desired = desired.clone().prepare_beats();
        let mut values = Vec::new();
        let compatible = previous.same_processing_plan_with(&desired, |project| {
            for (track, (old, next)) in previous
                .project
                .tracks
                .iter()
                .zip(&mut project.tracks)
                .enumerate()
            {
                let (Some(old), Some(next)) = (&old.instrument, &mut next.instrument) else {
                    continue;
                };
                for (layer, module) in next
                    .layers
                    .iter_mut()
                    .map(|l| (l.id, &mut l.macro_module))
                    .chain(std::iter::once((next.main.id, &mut next.main.macro_module)))
                {
                    let Some((_, old_module)) = old.macro_modules().find(|(id, _)| *id == layer)
                    else {
                        continue;
                    };
                    for (old, next) in old_module.controls.iter().zip(&mut module.controls) {
                        if old.id == next.id && old.settings.value != next.settings.value {
                            values.push(MacroValueUpdate {
                                track,
                                source: ModulationSourceId {
                                    layer,
                                    unit: next.id,
                                },
                                settings: next.settings,
                            });
                            next.settings.value = old.settings.value;
                        }
                    }
                }
            }
        });
        (compatible && !values.is_empty()).then(|| Self::control_values(desired, values))
    }

    /// Return None before processor construction when non-effect content, timing or
    /// control dependencies require the existing exact renderer reconstruction.
    pub fn prepare(previous: &RenderPlan, desired: RenderPlan) -> Option<Self> {
        Self::prepare_with_reason(previous, desired).ok()
    }
    pub fn prepare_with_reason(
        previous: &RenderPlan,
        desired: RenderPlan,
    ) -> Result<Self, EffectUpdateFallback> {
        if let Some(update) = Self::prepare_hosted_values(previous, &desired)
            .or_else(|| Self::prepare_macro_values(previous, &desired))
        {
            return Ok(update);
        }
        if let Some(edit) = super::live_edits::MixTargets::prepare(previous, &desired)
            .map(LiveEdit::Mix)
            .or_else(|| {
                super::live_edits::FutureVelocity::prepare(previous, &desired)
                    .map(LiveEdit::FutureVelocity)
            })
        {
            let mut update = Self::control_values(desired, Vec::new());
            update.live_edit = Some(edit);
            return Ok(update);
        }
        if !previous.project.hosted_units().is_empty() || !desired.project.hosted_units().is_empty()
        {
            return Err(EffectUpdateFallback::Arrangement);
        }
        let previous = previous.clone().prepare_beats();
        let desired = desired.prepare_beats();
        let captured_sends = !previous.project.rendered_return_routes().is_empty();
        if captured_sends
            && previous
                .project
                .tracks
                .iter()
                .zip(&desired.project.tracks)
                .any(|(old, new)| (old.gain_db, old.pan) != (new.gain_db, new.pan))
        {
            return Err(EffectUpdateFallback::Arrangement);
        }
        let mut a = previous.clone();
        let mut b = desired.clone();
        clear_effects(&mut a.project);
        clear_effects(&mut b.project);
        clear_mix_gain_pan(&mut a.project);
        clear_mix_gain_pan(&mut b.project);
        if !a.same_live_presentation(&b) {
            return Err(EffectUpdateFallback::Arrangement);
        }
        let old = owners(&previous.project);
        let next = owners(&desired.project);
        let rate = desired.project.sample_rate_hz;
        if old.len() != next.len()
            || old.iter().zip(&next).any(|((o, a), (n, b))| {
                o != n
                    || super::latency::chain_frames(a, rate)
                        != super::latency::chain_frames(b, rate)
            })
        {
            return Err(EffectUpdateFallback::Latency);
        }
        // Per-owner delays above preserve layer distribution and every bus/send delay.
        // Sidechain destination stages must also match; graph equality alone is insufficient.
        let mut old_specs = super::audio_sidechain::specs(&previous.project);
        let mut next_specs = super::audio_sidechain::specs(&desired.project);
        old_specs.sort_by_key(|s| s.route.id);
        next_specs.sort_by_key(|s| s.route.id);
        if old_specs.len() != next_specs.len()
            || old_specs.iter().zip(&next_specs).any(|(a, b)| {
                let mut route = a.route;
                route.amount = b.route.amount;
                route.enabled = b.route.enabled;
                a.destination != b.destination || a.stage != b.stage || route != b.route
            })
        {
            return Err(EffectUpdateFallback::Sidechain);
        }
        // Match globally so atomic cross-owner moves retain the same processor.
        let by_id: HashMap<_, _> = old
            .iter()
            .flat_map(|(owner, effects)| {
                effects
                    .iter()
                    .enumerate()
                    .map(move |(slot, e)| (e.id, (*owner, slot, e)))
            })
            .collect();
        let structural_work: usize = old
            .iter()
            .zip(&next)
            .filter(|((_, before), (_, after))| {
                before != after
                    && !(before.len() == after.len()
                        && before
                            .iter()
                            .zip(*after)
                            .all(|(a, b)| a.id == b.id && reusable(&a.unit, &b.unit)))
            })
            .map(|(_, (_, after))| after.len())
            .sum();
        // Bound publication work before constructing any candidate processors.
        if structural_work > 4096 {
            return Err(EffectUpdateFallback::PublicationBudget);
        }
        let mut chains = Vec::new();
        let mut prepared_processors = 0;
        for ((_, before), (owner, after)) in old.iter().zip(&next) {
            if before == after {
                continue;
            }
            let reuse: HashSet<_> = after
                .iter()
                .filter(|e| {
                    by_id
                        .get(&e.id)
                        .is_some_and(|(_, _, old)| reusable(&old.unit, &e.unit))
                })
                .map(|e| e.id)
                .collect();
            prepared_processors += after
                .iter()
                .filter(|e| {
                    !reuse.contains(&e.id) && !matches!(e.unit, EffectSettings::Missing { .. })
                })
                .count();
            let direct_slots = (before.len() == after.len()
                && before
                    .iter()
                    .zip(*after)
                    .all(|(a, b)| a.id == b.id && reuse.contains(&b.id)))
            .then(|| {
                before
                    .iter()
                    .zip(*after)
                    .enumerate()
                    .filter_map(|(i, (a, b))| controls_changed(&a.unit, &b.unit).then_some(i))
                    .collect()
            });
            let slots = after
                .iter()
                .map(|e| {
                    by_id.get(&e.id).map(|(owner, slot, before)| {
                        (*owner, *slot, controls_changed(&before.unit, &e.unit))
                    })
                })
                .collect();
            chains.push(ChainUpdate {
                owner: *owner,
                chain: {
                    let mut chain = if direct_slots.is_some() {
                        EffectChain::chain(None, &[], rate, desired.project.buffer_size_frames)
                    } else {
                        EffectChain::prepared(
                            after,
                            rate,
                            desired.project.buffer_size_frames,
                            &reuse,
                        )
                    };
                    chain.clock = Some(std::sync::Arc::new(
                        desired.project.musical_clock().expect("validated timing"),
                    ));
                    chain
                },
                settings: after.to_vec(),
                slots,
                direct_slots,
            });
        }
        let effect_tracks = next
            .iter()
            .flat_map(|(owner, effects)| {
                let track = match owner {
                    Owner::Master => None,
                    Owner::Track(t) | Owner::Layer(t, _) => Some(*t),
                };
                effects.iter().map(move |e| (e.id, track))
            })
            .collect();
        let gain_targets = super::live_edits::dry_gains(&desired.project);
        let send_targets = (!captured_sends
            && desired.project.tracks.iter().any(|t| !t.sends.is_empty()))
        .then(|| super::send_routing::SendTargets::new(&desired.project));
        let end_frame = desired.project.end().max(
            desired
                .beat_tracks
                .values()
                .map(|b| b.logical_end_frame)
                .max()
                .unwrap_or(0),
        );
        Ok(Self {
            fingerprint: fingerprint(&desired),
            plan: desired,
            control_values: None,
            chains,
            effect_tracks,
            gain_targets,
            send_targets,
            live_edit: None,
            end_frame,
            prepared_processors,
        })
    }

    /// Apply eligible controls to the active topology while a structural candidate is
    /// pending. Bypass deleted units until publication can retire their processors.
    pub fn prepare_controls(previous: &RenderPlan, desired: &RenderPlan) -> Option<Self> {
        if let Some(update) = Self::prepare_hosted_values(previous, desired)
            .or_else(|| Self::prepare_macro_values(previous, desired))
        {
            return Some(update);
        }
        if let Some(edit) = super::live_edits::MixTargets::prepare(previous, desired) {
            let mut update = Self::control_values(desired.clone(), Vec::new());
            update.live_edit = Some(LiveEdit::Mix(edit));
            return Some(update);
        }
        let mut hybrid = previous.clone().prepare_beats();
        let desired = desired.clone().prepare_beats();
        let mut a = hybrid.clone();
        let mut b = desired.clone();
        clear_effects(&mut a.project);
        clear_effects(&mut b.project);
        clear_mix_gain_pan(&mut a.project);
        clear_mix_gain_pan(&mut b.project);
        if !a.same_live_presentation(&b) {
            return None;
        }
        let settings: HashMap<_, _> = desired
            .project
            .all_effects()
            .map(|e| (e.id, &e.unit))
            .collect();
        let mut changed = hybrid.project.master.gain_db != desired.project.master.gain_db;
        hybrid.project.master.gain_db = desired.project.master.gain_db;
        for (track, next) in hybrid
            .project
            .tracks
            .iter_mut()
            .zip(&desired.project.tracks)
        {
            changed |= (track.gain_db, track.pan) != (next.gain_db, next.pan);
            (track.gain_db, track.pan) = (next.gain_db, next.pan);
        }
        let mut update = |effects: &mut Vec<EffectInstance>| {
            for effect in effects {
                match settings.get(&effect.id) {
                    Some(next) if effect.unit != **next && reusable(&effect.unit, next) => {
                        effect.unit = (*next).clone();
                        changed = true;
                    }
                    None => {
                        if let Some(enabled) = effect.unit.enabled_mut() {
                            changed |= std::mem::replace(enabled, false);
                        }
                    }
                    _ => {}
                }
            }
        };
        update(&mut hybrid.project.master.effects);
        for track in &mut hybrid.project.tracks {
            update(&mut track.effects);
            if let Some(instrument) = &mut track.instrument {
                for layer in &mut instrument.layers {
                    update(&mut layer.effects);
                }
                update(&mut instrument.main.effects);
            }
        }
        changed.then(|| Self::prepare(previous, hybrid)).flatten()
    }

    /// Number of new/incompatible DSP processors actually constructed by this transaction.
    pub fn prepared_processors(&self) -> usize {
        self.prepared_processors
    }

    /// New metadata before publication; old metadata afterwards. Borrow only off audio.
    pub fn plan(&self) -> &RenderPlan {
        &self.plan
    }

    /// Bind worker-prepared telemetry. Reused processors keep their existing handles.
    pub fn bind_meters(
        &mut self,
        reductions: &HashMap<Id, std::sync::Arc<daw_unit_core::PeakMeter>>,
        outputs: &HashMap<Id, std::sync::Arc<daw_unit_core::BandMeter<3>>>,
        bands: &HashMap<super::ModulationTarget, std::sync::Arc<daw_unit_core::BandMeter<3>>>,
        loudness: &HashMap<Id, std::sync::Arc<daw_unit_core::LoudnessMeter>>,
        spectra: &HashMap<Id, std::sync::Arc<daw_unit_core::SpectrumMeter>>,
        solos: &HashMap<super::ModulationTarget, std::sync::Arc<std::sync::atomic::AtomicBool>>,
    ) {
        for c in &mut self.chains {
            for (id, meter) in reductions {
                c.chain.set_meter(*id, meter);
            }
            for (id, meter) in outputs {
                c.chain.set_output_meter(*id, meter);
            }
            for (id, meter) in loudness {
                c.chain.set_loudness_meter(*id, meter);
            }
            for (id, meter) in spectra {
                c.chain.set_spectrum_meter(*id, meter);
            }
            for (target, meter) in bands {
                match *target {
                    super::ModulationTarget::Effect(id) => c.chain.set_band_meter(id, meter),
                    super::ModulationTarget::EffectBand { effect, band } => {
                        c.chain.set_band_level_meter(effect, band, meter)
                    }
                    _ => {}
                }
            }
            for (target, flag) in solos {
                if let super::ModulationTarget::EffectBand { effect, band } = *target {
                    c.chain.bind_exciter_solo(effect, band, flag);
                }
            }
        }
    }

    pub fn is_future_schedule(&self) -> bool {
        matches!(self.live_edit, Some(LiveEdit::FutureVelocity(_)))
    }

    pub fn needs_live_admission(&self) -> bool {
        self.live_edit.is_some()
    }

    pub fn heap_bytes(&self) -> u64 {
        self.plan.model_bytes()
            + self
                .send_targets
                .as_ref()
                .map_or(0, super::send_routing::SendTargets::heap_bytes)
            + self.live_edit.as_ref().map_or(0, |edit| match edit {
                LiveEdit::Mix(targets) => targets.heap_bytes(),
                LiveEdit::FutureVelocity(patch) => patch.heap_bytes(),
            })
            + self
                .control_values
                .as_ref()
                .map_or(0, daw_unit_core::memory::vec_bytes)
            + daw_unit_core::memory::vec_bytes(&self.chains)
            + self
                .chains
                .iter()
                .map(|c| {
                    c.chain.heap_bytes()
                        + daw_unit_core::memory::effect_settings_bytes(&c.settings)
                        + daw_unit_core::memory::vec_bytes(&c.slots)
                        + c.direct_slots
                            .as_ref()
                            .map_or(0, daw_unit_core::memory::vec_bytes)
                })
                .sum::<u64>()
            + daw_unit_core::memory::map_bytes(&self.effect_tracks)
            + daw_unit_core::memory::vec_bytes(&self.gain_targets)
    }
}

fn macro_modules(project: &Project) -> impl Iterator<Item = (Id, &daw_core::MacroModuleSettings)> {
    project
        .instruments()
        .flat_map(|instrument| instrument.macro_modules())
        .chain(project.tracks.iter().filter_map(|track| {
            let output = &track.beat.as_ref()?.output;
            Some((output.id, &output.macro_module))
        }))
}

impl Renderer {
    fn effect_chain_mut(&mut self, owner: Owner) -> &mut EffectChain {
        match owner {
            Owner::Master => &mut self.master_effects,
            Owner::Track(t) => &mut self.effects[t],
            Owner::Layer(t, l) => {
                &mut self.midi[t]
                    .as_mut()
                    .expect("prepared instrument")
                    .layer_effects[l]
                    .chain
            }
        }
    }

    pub(super) fn inherit_effect_moves(&mut self, old: &mut Self) {
        let count = self.effect_moves.as_ref().map_or(0, Vec::len);
        for index in 0..count {
            let EffectMove {
                from,
                old_slot,
                to,
                new_slot,
            } = self.effect_moves.as_ref().expect("prepared moves")[index];
            let previous = old.effect_chain_mut(from);
            let next = self.effect_chain_mut(to);
            std::mem::swap(&mut previous.units[old_slot].1, &mut next.units[new_slot].1);
            if let (Some(old), Some(next)) = (
                &mut previous.output_taps[old_slot],
                &mut next.output_taps[new_slot],
            ) {
                old.retarget(next);
                std::mem::swap(old, next);
            }
        }
    }

    /// Apply only after the host verifies the transaction's base processing revision.
    /// All destinations are allocated and all references validated by prepare().
    /// Old owners stay in the transaction until the host retires it off audio.
    pub fn can_apply_effect_update(&self, update: &EffectUpdate) -> bool {
        match &update.live_edit {
            Some(LiveEdit::Mix(targets)) => targets.admissible(self),
            Some(LiveEdit::FutureVelocity(patch)) => patch.admissible(self),
            None => true,
        }
    }

    pub fn apply_effect_update(&mut self, update: &mut EffectUpdate) {
        if let Some(edit) = &update.live_edit {
            match edit {
                LiveEdit::Mix(targets) => {
                    targets.apply(self, &update.plan.project);
                    std::mem::swap(&mut self.plan, &mut update.plan);
                }
                LiveEdit::FutureVelocity(patch) => {
                    std::mem::swap(&mut self.plan, &mut update.plan);
                    patch.apply(self);
                }
            }
            return;
        }
        if let Some(values) = &update.control_values {
            for value in values {
                if let Some(runtime) = &mut self.midi[value.track] {
                    runtime.set_macro_value(value.source, value.settings);
                }
            }
            std::mem::swap(&mut self.plan, &mut update.plan);
            return;
        }
        for chain in &mut update.chains {
            if let Some(slots) = &chain.direct_slots {
                let current = self.effect_chain_mut(chain.owner);
                for &i in slots {
                    if let Some(unit) = &mut current.units[i].1 {
                        unit.retarget(&chain.settings[i].unit);
                    }
                    let enabled = match &chain.settings[i].unit {
                        EffectSettings::Eq3(s) => s.enabled,
                        EffectSettings::DirectionMixer(s) => s.enabled,
                        EffectSettings::StereoSpread(s) => s.enabled,
                        _ => continue,
                    };
                    if let Some(tap) = &mut current.output_taps[i] {
                        tap.set_enabled(enabled);
                    }
                }
                continue;
            }
            for (i, source) in chain.slots.iter().enumerate() {
                let Some((owner, slot, changed)) = source else {
                    continue;
                };
                let previous = self.effect_chain_mut(*owner);
                if chain.chain.units[i].1.is_none() {
                    chain.chain.units[i].1 = previous.units[*slot].1.take();
                    if *changed && let Some(unit) = &mut chain.chain.units[i].1 {
                        unit.retarget(&chain.settings[i].unit);
                    }
                } else if let (Some(next), Some(old)) =
                    (&mut chain.chain.units[i].1, &mut previous.units[*slot].1)
                {
                    EffectChain::inherit_unit(next, old, &chain.settings[i].unit);
                }
                if let (Some(old), Some(next)) = (
                    &mut previous.output_taps[*slot],
                    &mut chain.chain.output_taps[i],
                ) {
                    old.retarget(next);
                    std::mem::swap(old, next);
                }
            }
        }
        for chain in &mut update.chains {
            if chain.direct_slots.is_none() {
                let previous = self.effect_chain_mut(chain.owner);
                chain.chain.mono = previous.mono;
                std::mem::swap(previous, &mut chain.chain);
            }
            if let Owner::Layer(t, l) = chain.owner {
                std::mem::swap(
                    &mut self.midi[t].as_mut().unwrap().layer_effects[l].settings,
                    &mut chain.settings,
                );
            }
        }
        if self.effect_fingerprint != update.fingerprint {
            self.transition_from = self.previous;
            self.transition = (self.plan.project.sample_rate_hz / 200).max(1);
            self.effect_fingerprint = update.fingerprint;
        }
        std::mem::swap(&mut self.plan, &mut update.plan);
        std::mem::swap(&mut self.effect_tracks, &mut update.effect_tracks);
        self.end_frame = update.end_frame;
        for (i, runtime) in self.midi.iter_mut().enumerate() {
            if let Some(runtime) = runtime {
                runtime.refresh_effect_metadata(&self.plan.project.tracks[i]);
            }
        }
        let master = daw_core::linear_gain(self.plan.project.master.gain_db);
        let fade = (self.plan.project.sample_rate_hz / 200).max(1);
        super::live_edits::apply_dry_gains(self, &update.gain_targets, master, fade);
        if let Some(sends) = &update.send_targets {
            self.buses.sends.apply_targets(sends);
        }
    }
}
