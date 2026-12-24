//! Transient graph plans reuse the coalesced worker, never project/history state.
use daw_core::{
    Edit, EffectChainTarget, EffectSettings, EnvelopeSettings, Id, ModulationSourceId,
    MultibandCompressorBand, MultibandEqBand, OscillatorUnison, Project,
};
#[derive(Clone, PartialEq)]
enum Band {
    FixedEq(Box<daw_core::EqSettings>),
    Eq(MultibandEqBand),
    Compressor(MultibandCompressorBand),
    Curve(Box<daw_core::CompressorSettings>),
}
#[derive(Clone, PartialEq)]
pub(super) struct EffectPreview {
    project: Id,
    target: EffectChainTarget,
    effect: Id,
    before: Band,
    band: Band,
}
#[derive(Clone, PartialEq)]
pub(super) enum EnvelopeOwner {
    Source(ModulationSourceId),
    Amplitude(Id),
}
#[derive(Clone, PartialEq)]
pub(super) struct EnvelopePreview {
    pub project: Id,
    pub track: Id,
    pub owner: EnvelopeOwner,
    pub before: EnvelopeSettings,
    pub settings: EnvelopeSettings,
}
#[derive(Clone, PartialEq)]
pub(super) struct UnisonPreview {
    pub project: Id,
    pub track: Id,
    pub layer: Id,
    pub oscillator: Id,
    pub before: (OscillatorUnison, f32),
    pub settings: (OscillatorUnison, f32),
}
#[derive(Clone, PartialEq)]
pub(super) enum Preview {
    Effect(EffectPreview),
    Envelope(EnvelopePreview),
    Unison(UnisonPreview),
    EffectKnob {
        target: EffectChainTarget,
        previous: Box<daw_core::EffectInstance>,
        draft: Box<daw_core::EffectInstance>,
    },
    InstrumentKnob {
        track: Id,
        previous: Box<daw_core::InstrumentSettings>,
        draft: Box<daw_core::InstrumentSettings>,
    },
    MixKnob {
        owner: MixOwner,
        draft: super::mix_controls::MixValues,
    },
    SendKnob {
        track: Id,
        draft: Vec<daw_core::TrackSend>,
    },
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum MixOwner {
    Master,
    Track(Id),
    Beat { track: Id, row: Id },
}
#[derive(Default)]
pub(super) struct State {
    offered: Option<(u64, Preview)>,
    published: Option<Preview>,
    output_present: bool,
}
impl State {
    pub fn offer_knob(&mut self, frame: u64, preview: Preview) {
        self.offered = Some((frame, preview));
    }

    pub fn offer(
        &mut self,
        frame: u64,
        project: Id,
        target: EffectChainTarget,
        effect: Id,
        before: MultibandEqBand,
        band: MultibandEqBand,
    ) {
        self.offered = Some((
            frame,
            Preview::Effect(EffectPreview {
                project,
                target,
                effect,
                before: Band::Eq(before),
                band: Band::Eq(band),
            }),
        ));
    }
    pub fn offer_equalizer(
        &mut self,
        frame: u64,
        project: Id,
        target: EffectChainTarget,
        effect: Id,
        before: daw_core::EqSettings,
        band: daw_unit_core::MultibandEqBand,
    ) {
        let mut settings = before.clone();
        let index = (band.id.as_u128() - 1) as usize;
        settings.bands[index].gain_db = band.gain_db;
        if index != 1 {
            settings.bands[index].frequency_hz = band.frequency_hz;
            settings.bands[index].q = band.q;
        }
        if settings == before {
            return;
        }
        self.offered = Some((
            frame,
            Preview::Effect(EffectPreview {
                project,
                target,
                effect,
                before: Band::FixedEq(Box::new(before)),
                band: Band::FixedEq(Box::new(settings)),
            }),
        ));
    }
    pub fn offer_compressor(
        &mut self,
        frame: u64,
        project: Id,
        target: EffectChainTarget,
        effect: Id,
        before: MultibandCompressorBand,
        hz: f32,
    ) {
        let mut band = before.clone();
        band.upper_hz = hz;
        self.offered = Some((
            frame,
            Preview::Effect(EffectPreview {
                project,
                target,
                effect,
                before: Band::Compressor(before),
                band: Band::Compressor(band),
            }),
        ));
    }
    pub fn offer_compressor_threshold(
        &mut self,
        frame: u64,
        project: Id,
        target: EffectChainTarget,
        effect: Id,
        before: MultibandCompressorBand,
        db: f32,
    ) {
        let mut band = before.clone();
        band.threshold_db = db;
        self.offered = Some((
            frame,
            Preview::Effect(EffectPreview {
                project,
                target,
                effect,
                before: Band::Compressor(before),
                band: Band::Compressor(band),
            }),
        ));
    }
    pub fn offer_compressor_curve(
        &mut self,
        frame: u64,
        project: Id,
        target: EffectChainTarget,
        effect: Id,
        before: MultibandCompressorBand,
        parameters: [f32; 2],
    ) {
        let mut band = before.clone();
        band.threshold_db = parameters[0];
        band.ratio = parameters[1];
        self.offered = Some((
            frame,
            Preview::Effect(EffectPreview {
                project,
                target,
                effect,
                before: Band::Compressor(before),
                band: Band::Compressor(band),
            }),
        ));
    }
    pub fn offer_curve(
        &mut self,
        frame: u64,
        project: Id,
        target: EffectChainTarget,
        effect: Id,
        before: daw_core::CompressorSettings,
        parameters: [f32; 2],
    ) {
        let mut settings = before.clone();
        settings.threshold_db = parameters[0];
        settings.ratio = parameters[1];
        self.offered = Some((
            frame,
            Preview::Effect(EffectPreview {
                project,
                target,
                effect,
                before: Band::Curve(Box::new(before)),
                band: Band::Curve(Box::new(settings)),
            }),
        ));
    }
    pub fn offer_envelope(&mut self, frame: u64, preview: EnvelopePreview) {
        if preview.before != preview.settings {
            self.offered = Some((frame, Preview::Envelope(preview)));
        }
    }
    pub fn offer_unison(&mut self, frame: u64, preview: UnisonPreview) {
        if preview.before != preview.settings {
            self.offered = Some((frame, Preview::Unison(preview)));
        }
    }
    pub fn desired(&self, project: &Project, frame: u64) -> Option<Preview> {
        let (seen, preview) = self.offered.as_ref()?;
        if *seen != frame {
            return None;
        }
        let p = match preview {
            Preview::MixKnob { .. } | Preview::SendKnob { .. } => return Some(preview.clone()),
            Preview::EffectKnob {
                target, previous, ..
            } => {
                let (chain, _) = project.effect_chain(*target)?;
                return chain.contains(previous.as_ref()).then(|| preview.clone());
            }
            Preview::InstrumentKnob {
                track, previous, ..
            } => {
                let instrument = project.instrument_snapshot(*track)?;
                return (&instrument == previous.as_ref()).then(|| preview.clone());
            }
            Preview::Effect(p) if p.project == project.project_id => p,
            Preview::Envelope(p) if p.project == project.project_id => {
                let instrument = project.instrument_settings(p.track)?;
                let settings = match p.owner {
                    EnvelopeOwner::Source(id) => instrument
                        .envelope_destinations()
                        .find_map(|(source, e)| (source == id && e.present).then_some(e.settings)),
                    EnvelopeOwner::Amplitude(id) => {
                        instrument
                            .layers
                            .iter()
                            .find(|l| l.id == id && l.amplitude.present)?
                            .amplitude
                            .contour
                    }
                }?;
                return (settings == p.before).then(|| preview.clone());
            }
            Preview::Unison(p) if p.project == project.project_id => {
                let layer = project
                    .instrument_settings(p.track)?
                    .layers
                    .iter()
                    .find(|layer| layer.id == p.layer && layer.oscillator_enabled)?;
                let source = layer.oscillators.iter().find(|source| {
                    source.id == p.oscillator
                        && !source.muted
                        && source.waveform.noise_type().is_none()
                })?;
                return ((source.unison, source.detune_cents) == p.before).then(|| preview.clone());
            }
            _ => return None,
        };
        let (chain, _) = project.effect_chain(p.target)?;
        let unit = &chain.iter().find(|e| e.id == p.effect)?.unit;
        let current = match (unit, &p.before) {
            (EffectSettings::Eq3(s), Band::FixedEq(_)) => Band::FixedEq(Box::new(s.clone())),
            (EffectSettings::MultibandEq(s), Band::Eq(before)) => {
                Band::Eq(s.bands.iter().find(|b| b.id == before.id)?.clone())
            }
            (EffectSettings::MultibandCompressor(s), Band::Compressor(before)) => {
                Band::Compressor(s.bands.iter().find(|b| b.id == before.id)?.clone())
            }
            (EffectSettings::Compressor(s) | EffectSettings::Expander(s), Band::Curve(_)) => {
                Band::Curve(Box::new(s.clone()))
            }
            _ => return None,
        };
        (current == p.before).then(|| preview.clone())
    }
    pub fn needs_sync(&self, wanted: &Option<Preview>, output: bool) -> bool {
        self.published != *wanted || (wanted.is_some() && self.output_present != output)
    }
    pub fn auditioning(&self) -> bool {
        self.published.is_some() && self.output_present
    }
    pub fn synced(&mut self, wanted: Option<Preview>, output: bool) {
        self.published = wanted;
        self.output_present = output;
    }
    #[cfg(test)]
    pub fn published_plan(&self, session: &daw_project::Session) -> daw_engine::RenderPlan {
        Self::plan(session, self.published.as_ref()).unwrap()
    }
    pub fn plan(
        session: &daw_project::Session,
        preview: Option<&Preview>,
    ) -> Result<daw_engine::RenderPlan, String> {
        let mut plan = session.plan();
        if let Some(Preview::MixKnob { owner, draft }) = preview {
            match *owner {
                MixOwner::Master => plan.project.master.gain_db = draft.gain,
                MixOwner::Track(id) => {
                    if let Some(track) = plan.project.tracks.iter_mut().find(|track| track.id == id)
                    {
                        draft.apply(track);
                    }
                }
                MixOwner::Beat { track, row } => plan
                    .project
                    .edit(Edit::Beat {
                        track_id: track,
                        edit: draft.beat_edit(row),
                    })
                    .map_err(|error| error.to_string())?,
            }
        }
        if let Some(Preview::SendKnob { track, draft }) = preview {
            plan.project
                .edit(Edit::SetTrackSends {
                    track_id: *track,
                    sends: draft.clone(),
                })
                .map_err(|error| error.to_string())?;
        }
        if let Some(Preview::EffectKnob { target, draft, .. }) = preview {
            let (chain, compact) = plan
                .project
                .effect_chain(*target)
                .ok_or("Effect preview owner is unavailable")?;
            let mut chain = chain.to_vec();
            if let Some(effect) = chain.iter_mut().find(|effect| effect.id == draft.id) {
                *effect = draft.as_ref().clone();
                plan.project
                    .edit(target.edit(chain, compact))
                    .map_err(|error| error.to_string())?;
            }
        }
        if let Some(Preview::InstrumentKnob { track, draft, .. }) = preview {
            plan.project
                .edit(Edit::SetInstrument {
                    track_id: *track,
                    instrument: Some(draft.as_ref().clone()),
                })
                .map_err(|error| error.to_string())?;
            if session.sampler_preparation_needed(&plan.project) {
                return Ok(session.plan());
            }
        }
        if let Some(Preview::Effect(p)) = preview {
            let (chain, compact) = plan
                .project
                .effect_chain(p.target)
                .ok_or("Effect preview owner is unavailable")?;
            let mut chain = chain.to_vec();
            let unit = &mut chain
                .iter_mut()
                .find(|e| e.id == p.effect)
                .ok_or("Effect preview effect is unavailable")?
                .unit;
            match (unit, &p.band) {
                (EffectSettings::Eq3(s), Band::FixedEq(settings)) => *s = settings.as_ref().clone(),
                (EffectSettings::MultibandEq(s), Band::Eq(band)) => {
                    *s.bands
                        .iter_mut()
                        .find(|b| b.id == band.id)
                        .ok_or("Effect preview band is unavailable")? = band.clone()
                }
                (EffectSettings::MultibandCompressor(s), Band::Compressor(band)) => {
                    *s.bands
                        .iter_mut()
                        .find(|b| b.id == band.id)
                        .ok_or("Effect preview band is unavailable")? = band.clone()
                }
                (
                    EffectSettings::Compressor(s) | EffectSettings::Expander(s),
                    Band::Curve(settings),
                ) => *s = settings.as_ref().clone(),
                _ => return Err("Effect preview effect changed".into()),
            }
            plan.project
                .edit(p.target.edit(chain, compact))
                .map_err(|e| e.to_string())?;
        }
        if let Some(Preview::Envelope(p)) = preview {
            let mut instrument = plan
                .project
                .instrument_settings(p.track)
                .ok_or("Envelope preview instrument is unavailable")?
                .clone();
            let settings = match p.owner {
                EnvelopeOwner::Source(source) => {
                    let envelopes = if let Some(bus) = instrument.bus_mut(source.layer) {
                        &mut bus.envelopes
                    } else {
                        &mut instrument
                            .layers
                            .iter_mut()
                            .find(|layer| layer.id == source.layer)
                            .ok_or("Envelope preview layer is unavailable")?
                            .envelopes
                    };
                    envelopes
                        .iter_mut()
                        .find(|e| e.id == source.unit && e.present)
                        .map(|e| &mut e.settings)
                }
                EnvelopeOwner::Amplitude(id) => instrument
                    .layers
                    .iter_mut()
                    .find(|layer| layer.id == id && layer.amplitude.present)
                    .and_then(|layer| layer.amplitude.contour.as_mut()),
            };
            *settings.ok_or("Envelope preview unit is unavailable")? = p.settings;
            plan.project
                .edit(Edit::SetInstrument {
                    track_id: p.track,
                    instrument: Some(instrument),
                })
                .map_err(|error| error.to_string())?;
        }
        if let Some(Preview::Unison(p)) = preview {
            let mut instrument = plan
                .project
                .instrument_snapshot(p.track)
                .ok_or("Unison preview instrument is unavailable")?;
            let source = instrument
                .layers
                .iter_mut()
                .find(|layer| layer.id == p.layer)
                .and_then(|layer| layer.oscillators.iter_mut().find(|s| s.id == p.oscillator))
                .ok_or("Unison preview oscillator is unavailable")?;
            (source.unison, source.detune_cents) = p.settings;
            plan.project
                .edit(Edit::SetInstrument {
                    track_id: p.track,
                    instrument: Some(instrument),
                })
                .map_err(|error| error.to_string())?;
        }
        Ok(plan)
    }
}
