//! Parallel harmonic residuals over independently shaped bands.
use daw_dsp_support::{
    delay::FixedDelay,
    exciter::{ExciterFocus, ExciterResidual},
    oversampling::LATENCY,
};
use daw_unit_core::{
    EffectUnit, ExciterBand, ExciterMode, ExciterSettings, ExciterShape, LevelMonitor,
    ModulationContext, ModulationDestination, ModulationInputs, ModulationParameter as P,
    ModulationRamp as Ramp, ModulationScope, ModulationSmoother, ModulationTargetId,
    ModulationValue, PortKind, ProcessingContext, RoutedDestination, UnitDescriptor,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
fn gain(db: f32) -> f32 {
    if db <= daw_unit_core::SILENT_GAIN_DB {
        0.0
    } else {
        10_f32.powf(db / 20.0)
    }
}
fn db(v: f32) -> f32 {
    if v == 0.0 {
        daw_unit_core::SILENT_GAIN_DB
    } else {
        20.0 * v.log10()
    }
}
fn finite(v: f64) -> f32 {
    if v.is_finite() {
        v.clamp(-f64::from(f32::MAX), f64::from(f32::MAX)) as f32
    } else {
        0.0
    }
}
fn clean(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}
fn weights(s: &ExciterBand) -> [f32; 4] {
    ExciterMode::ALL.map(|mode| f32::from(mode == s.mode))
}
struct Band {
    id: ModulationTargetId,
    base: [Ramp; 3],
    mode: [Ramp; 4],
    shape: [Ramp; 4],
    log_frequency: Ramp,
    frequency: f32,
    focus: ExciterFocus,
    power: Ramp,
    external: ModulationSmoother<3>,
    effective: [f32; 3],
    residual: ExciterResidual,
    dry: FixedDelay<[f32; 2], LATENCY>,
    solo: Option<Arc<AtomicBool>>,
    audible: Ramp,
    monitor: LevelMonitor<3>,
}
impl Clone for Band {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            base: self.base,
            mode: self.mode,
            shape: self.shape,
            log_frequency: self.log_frequency,
            frequency: self.frequency,
            focus: self.focus.clone(),
            power: self.power,
            external: self.external.clone(),
            effective: self.effective,
            residual: self.residual.clone(),
            dry: self.dry,
            solo: None,
            audible: Ramp::new(1.0),
            monitor: self.monitor.clone(),
        }
    }
}
impl Band {
    fn new(c: ProcessingContext, s: &ExciterBand, unit_enabled: bool) -> Self {
        Self {
            id: s.id,
            base: [s.gain, gain(s.level_db), s.mix].map(Ramp::new),
            mode: weights(s).map(Ramp::new),
            shape: ExciterShape::ALL.map(|shape| Ramp::new(f32::from(shape == s.shape))),
            log_frequency: Ramp::new(s.frequency_hz.ln()),
            frequency: s.frequency_hz,
            focus: ExciterFocus::new(c.sample_rate_hz, s.frequency_hz),
            power: Ramp::new(f32::from(s.enabled)),
            external: ModulationSmoother::new(c),
            effective: [s.gain, s.level_db, s.mix],
            residual: ExciterResidual::new(c.sample_rate_hz),
            dry: FixedDelay::default(),
            solo: None,
            audible: Ramp::new(1.0),
            monitor: LevelMonitor::new(c.sample_rate_hz, unit_enabled),
        }
    }
    fn retarget(&mut self, s: &ExciterBand, frames: u32) {
        for (r, v) in self.base.iter_mut().zip([s.gain, gain(s.level_db), s.mix]) {
            r.set(v, frames);
        }
        for (r, v) in self.mode.iter_mut().zip(weights(s)) {
            r.set(v, frames);
        }
        for (ramp, shape) in self.shape.iter_mut().zip(ExciterShape::ALL) {
            ramp.set(f32::from(shape == s.shape), frames);
        }
        self.log_frequency.set(s.frequency_hz.ln(), frames);
        self.power.set(f32::from(s.enabled), frames);
    }
    fn reset(&mut self) {
        for r in self
            .base
            .iter_mut()
            .chain(&mut self.mode)
            .chain(&mut self.shape)
        {
            r.reset();
        }
        self.power.reset();
        self.audible.reset();
        self.external.reset();
        self.log_frequency.reset();
        self.focus.reset();
        self.residual.reset();
        self.dry.reset();
        self.monitor.reset();
    }
    fn audio(&mut self, input: [f32; 2], mid_edges: [f32; 2]) -> ([f32; 2], [f64; 2]) {
        let mut shape = self.shape.each_mut().map(Ramp::next_value);
        let total = shape.iter().sum::<f32>().max(1e-12);
        for weight in &mut shape {
            *weight /= total;
        }
        let input = self.focus.sample(input, self.frequency, mid_edges, shape);
        let dry = self.dry.sample(input);
        let mut w = self.mode.each_mut().map(Ramp::next_value).map(f64::from);
        let total = w.iter().sum::<f64>();
        for v in &mut w {
            *v /= total.max(1e-12);
        }
        let drive = f64::from(gain(self.effective[0] * 36.0));
        let residual = self.residual.sample(input, drive, w);
        let enabled = f64::from(self.power.next_value());
        let level = f64::from(gain(self.effective[1]));
        let mix = f64::from(self.effective[2]);
        let delta = std::array::from_fn(|ch| {
            enabled * ((level - 1.0) * f64::from(dry[ch]) + level * mix * residual[ch])
        });
        self.monitor.sample_output(std::array::from_fn(|ch| {
            finite(f64::from(dry[ch]) + delta[ch])
        }));
        (dry, delta)
    }
}
impl ModulationDestination for Band {
    type Audio = [f32; 2];
    const MODULATION_PARAMETERS: &'static [P] = &P::EXCITER;
    const MODULATION_SCOPE: ModulationScope = ModulationScope::Shared;
    fn modulation_target(&self) -> Option<ModulationTargetId> {
        Some(self.id)
    }
    fn process_with_modulation(
        &mut self,
        input: [f32; 2],
        m: &ModulationInputs,
        _: ModulationContext,
    ) -> [f32; 2] {
        self.frequency = self.log_frequency.next_value().exp();
        let b = self.base.each_mut().map(Ramp::next_value);
        let o = self
            .external
            .process(m.offsets(P::EXCITER))
            .map(|v| v as f32);
        self.effective = [
            (b[0] + o[0]).clamp(-1.0, 1.0),
            if b[1] == 0.0 {
                daw_unit_core::SILENT_GAIN_DB
            } else {
                (db(b[1]) + o[1]).clamp(daw_unit_core::SILENT_GAIN_DB, 12.0)
            },
            (b[2] + o[2]).clamp(0.0, 1.0),
        ];
        input
    }
}
pub struct Exciter {
    bands: Vec<RoutedDestination<Band>>,
    output: RoutedDestination<daw_unit_core::WetOutput>,
    audition: Ramp,
    dry: FixedDelay<[f32; 2], LATENCY>,
    bypass: Ramp,
    fade_frames: u32,
    monitor: LevelMonitor<3>,
}
impl Clone for Exciter {
    fn clone(&self) -> Self {
        Self {
            bands: self.bands.clone(),
            output: self.output.clone(),
            audition: Ramp::new(0.0),
            dry: self.dry,
            bypass: self.bypass,
            fade_frames: self.fade_frames,
            monitor: self.monitor.clone(),
        }
    }
}
impl Exciter {
    pub const LATENCY_FRAMES: u32 = LATENCY as u32;
    pub fn new(c: ProcessingContext, s: &ExciterSettings) -> Self {
        Self {
            bands: s
                .bands
                .iter()
                .map(|b| {
                    RoutedDestination::new(
                        Band::new(c, b, s.enabled),
                        &s.modulations,
                        c.sample_rate_hz,
                    )
                })
                .collect(),
            output: RoutedDestination::new(
                daw_unit_core::WetOutput::new(c, s.level_db, s.dry_wet),
                &s.modulations,
                c.sample_rate_hz,
            ),
            audition: Ramp::new(0.0),
            dry: FixedDelay::default(),
            bypass: Ramp::new(f32::from(s.enabled)),
            fade_frames: (c.sample_rate_hz / 200).max(1),
            monitor: LevelMonitor::new(c.sample_rate_hz, s.enabled),
        }
    }
    pub fn set_output_peak_meter(&mut self, meter: Arc<daw_unit_core::BandMeter<3>>) {
        self.monitor.attach_peak_prepared(meter);
    }
    pub fn set_band_level_meter(
        &mut self,
        id: ModulationTargetId,
        meter: Arc<daw_unit_core::BandMeter<3>>,
    ) {
        if let Some(band) = self.bands.iter_mut().find(|band| band.destination.id == id) {
            band.destination.monitor.attach_peak_prepared(meter);
        }
    }
    /// Live monitoring only. Offline processors never receive these handles.
    pub fn set_band_solo(&mut self, id: ModulationTargetId, solo: Arc<AtomicBool>) {
        if let Some(b) = self.bands.iter_mut().find(|b| b.destination.id == id) {
            b.destination.solo = Some(solo);
        }
    }
    pub fn retarget(&mut self, s: &ExciterSettings) -> bool {
        if self.bands.len() != s.bands.len()
            || !self
                .bands
                .iter()
                .zip(&s.bands)
                .all(|(a, b)| a.destination.id == b.id)
        {
            return false;
        }
        for band in &mut self.bands {
            band.retarget_controls(&s.modulations);
        }
        self.output.retarget_controls(&s.modulations);
        for (b, band) in self.bands.iter_mut().zip(&s.bands) {
            b.destination.retarget(band, self.fade_frames);
            b.destination.monitor.set_enabled(s.enabled);
        }
        self.output
            .destination
            .retarget(s.level_db, s.dry_wet, self.fade_frames);
        self.bypass.set(f32::from(s.enabled), self.fade_frames);
        self.monitor.set_enabled(s.enabled);
        true
    }
    pub fn inherit(&mut self, previous: &mut Self) {
        for next in &mut self.bands {
            if let Some(old) = previous
                .bands
                .iter_mut()
                .find(|b| b.destination.id == next.destination.id)
            {
                next.inherit_routes(old);
                let targets = next.destination.base.map(|r| r.target());
                let mode = next.destination.mode.map(|r| r.target());
                let shape = next.destination.shape.map(|r| r.target());
                let log_frequency = next.destination.log_frequency.target();
                let power = next.destination.power.target();
                // Keep the prepared live handle; retire its old owner on the worker.
                std::mem::swap(&mut next.destination.solo, &mut old.destination.solo);
                std::mem::swap(&mut next.destination, &mut old.destination);
                next.destination
                    .monitor
                    .retarget(&mut old.destination.monitor);
                for (r, v) in next.destination.base.iter_mut().zip(targets) {
                    r.set(v, self.fade_frames);
                }
                for (r, v) in next.destination.mode.iter_mut().zip(mode) {
                    r.set(v, self.fade_frames);
                }
                for (r, v) in next.destination.shape.iter_mut().zip(shape) {
                    r.set(v, self.fade_frames);
                }
                next.destination
                    .log_frequency
                    .set(log_frequency, self.fade_frames);
                next.destination.power.set(power, self.fade_frames);
            }
        }
        self.output.inherit_routes(&mut previous.output);
        self.output
            .destination
            .inherit(&mut previous.output.destination, self.fade_frames);
        self.dry = previous.dry;
        let target = self.bypass.target();
        self.bypass = previous.bypass;
        self.bypass.set(target, self.fade_frames);
        self.audition = previous.audition;
        let enabled = self.monitor.is_enabled();
        std::mem::swap(&mut self.monitor, &mut previous.monitor);
        self.monitor.set_enabled(enabled);
    }
    pub fn process_at(
        &mut self,
        input: [f32; 2],
        shared: &[ModulationValue],
        context: ModulationContext,
    ) -> [f32; 2] {
        let input = input.map(clean);
        let dry = self.dry.sample(input);
        let solo_count = self
            .bands
            .iter()
            .filter(|b| {
                b.destination
                    .solo
                    .as_ref()
                    .is_some_and(|s| s.load(Ordering::Relaxed))
            })
            .count();
        let isolating = solo_count > 0 && solo_count < self.bands.len();
        self.audition.set(f32::from(isolating), self.fade_frames);
        let audition = f64::from(self.audition.next_value());
        let input = input.map(|v| v.clamp(-1e12, 1e12));
        let mut delta = [0.0_f64; 2];
        let mut solo_dry = [0.0_f64; 2];
        for band in &mut self.bands {
            band.process([0.0; 2], shared, context);
        }
        for i in 0..self.bands.len() {
            let left = i
                .checked_sub(1)
                .map_or(20.0, |index| self.bands[index].destination.frequency);
            let right = self
                .bands
                .get(i + 1)
                .map_or(20_000.0, |band| band.destination.frequency);
            let b = &mut self.bands[i].destination;
            let solo = b.solo.as_ref().is_some_and(|s| s.load(Ordering::Relaxed));
            b.audible
                .set(f32::from(!isolating || solo), self.fade_frames);
            let mask = f64::from(b.audible.next_value());
            let (original, residual) = b.audio(input, [left, right]);
            for ch in 0..2 {
                delta[ch] += mask * residual[ch];
                solo_dry[ch] += mask * f64::from(original[ch]);
            }
        }
        self.output.process([0.0; 2], shared, context);
        let [level, mix] = self.output.destination.effective();
        let enabled = f64::from(self.bypass.next_value());
        let out = std::array::from_fn(|ch| {
            let base = f64::from(dry[ch]) * (1.0 - audition) + solo_dry[ch] * audition;
            let wet = (base + f64::from(mix) * delta[ch]) * f64::from(gain(level));
            if enabled == 0.0 {
                dry[ch]
            } else if enabled == 1.0 {
                finite(wet)
            } else {
                finite(f64::from(dry[ch]) * (1.0 - enabled) + wet * enabled)
            }
        });
        self.monitor.sample_output(out);
        out
    }
    pub fn band_parameters(&self, id: ModulationTargetId) -> Option<[f32; 3]> {
        self.bands
            .iter()
            .find(|b| b.destination.id == id)
            .map(|b| b.destination.effective)
    }
    pub fn effective_parameters(&self) -> [f32; 2] {
        self.output.destination.effective()
    }
}
impl EffectUnit for Exciter {
    fn descriptor(&self) -> UnitDescriptor {
        UnitDescriptor {
            type_id: daw_unit_core::EXCITER_TYPE_ID,
            name: "Multiband Exciter",
            is_source: false,
            inputs: &[PortKind::StereoAudio, PortKind::Modulation],
            outputs: &[PortKind::StereoAudio],
        }
    }
    fn process_sample(&mut self, input: [f32; 2]) -> [f32; 2] {
        self.process_at(input, &[], Default::default())
    }
    fn latency_frames(&self) -> u32 {
        Self::LATENCY_FRAMES
    }
    fn reset(&mut self) {
        self.monitor.reset();
        self.dry.reset();
        self.bypass.reset();
        for b in &mut self.bands {
            b.reset_routes();
            b.destination.reset();
        }
        self.output.reset_routes();
        self.output.destination.reset();
        self.audition.reset();
    }
    fn heap_bytes(&self) -> u64 {
        daw_unit_core::memory::vec_bytes(&self.bands)
            + self
                .bands
                .iter()
                .map(RoutedDestination::heap_bytes)
                .sum::<u64>()
            + self.output.heap_bytes()
    }
}

#[cfg(test)]
mod tests;
