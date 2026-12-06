//! Native Harmonic Lift. Independent DSP from the documented transfer equations;
//! no extracted plugin implementation or coefficient arrays are used.
mod oversampling;
use daw_dsp_support::harmonic_lift::{HarmonicLiftGains, HarmonicLiftKernel as Core};
use daw_unit_core::{
    BandMeter, EffectUnit, HarmonicLiftSettings as Settings, HarmonicQuality, LevelMonitor,
    ModulationContext, ModulationDestination, ModulationInputs, ModulationParameter as P,
    ModulationRamp as Ramp, ModulationScope, ModulationSmoother, ModulationTargetId,
    ModulationValue, PeakMeter, PortKind, ProcessingContext, RoutedDestination, UnitDescriptor,
    UnitMeter,
};
use std::sync::Arc;
const LATENCY: usize = 49;
fn finite(v: f64) -> f32 {
    if v.is_finite() {
        v.clamp(-(f32::MAX as f64), f32::MAX as f64) as f32
    } else {
        0.
    }
}
#[derive(Clone)]
struct BandControl {
    id: ModulationTargetId,
    index: usize,
    base: [Ramp; 3],
    external: ModulationSmoother<2>,
    effective: [f32; 3],
    frequency_inputs: Option<(usize, [f32; 2])>,
}
impl BandControl {
    fn new(c: ProcessingContext, s: &daw_unit_core::HarmonicBand, index: usize) -> Self {
        Self {
            id: s.id,
            index,
            base: [s.frequency_hz.ln(), s.gain_db, f32::from(s.enabled)].map(Ramp::new),
            external: ModulationSmoother::new(c),
            effective: [s.frequency_hz, s.gain_db, f32::from(s.enabled)],
            frequency_inputs: None,
        }
    }
    fn retarget(&mut self, s: &daw_unit_core::HarmonicBand, frames: u32) {
        for (r, v) in
            self.base
                .iter_mut()
                .zip([s.frequency_hz.ln(), s.gain_db, f32::from(s.enabled)])
        {
            r.set(v, frames);
        }
    }
}
impl ModulationDestination for BandControl {
    type Audio = [f32; 2];
    const MODULATION_PARAMETERS: &'static [P] = &[P::EqBandFrequency, P::EqBandGain];
    const MODULATION_SCOPE: ModulationScope = ModulationScope::Shared;
    fn modulation_target(&self) -> Option<ModulationTargetId> {
        Some(self.id)
    }
    fn process_with_modulation(
        &mut self,
        input: Self::Audio,
        m: &ModulationInputs,
        _: ModulationContext,
    ) -> Self::Audio {
        let b = self.base.each_mut().map(Ramp::next_value);
        let o = self
            .external
            .process(m.offsets([P::EqBandFrequency, P::EqBandGain]))
            .map(|v| v as f32);
        let frequency_inputs = (self.index, [b[0], o[0]]);
        if self.frequency_inputs != Some(frequency_inputs) {
            let range = daw_unit_core::HARMONIC_FREQUENCY_RANGES[self.index];
            self.effective[0] = (b[0].exp() * 2_f32.powf(o[0])).clamp(range[0], range[1]);
            self.frequency_inputs = Some(frequency_inputs);
        }
        self.effective[1] = (b[1] + o[1]).clamp(0., 24.);
        self.effective[2] = b[2];
        input
    }
}
#[derive(Clone)]
struct Controls {
    base: [Ramp; 6],
    external: ModulationSmoother<6>,
    effective: [f32; 6],
}
fn values(s: &Settings) -> [f32; 6] {
    [
        s.input_db, s.drive, s.push, s.limit_db, s.level_db, s.dry_wet,
    ]
}
impl Controls {
    fn retarget(&mut self, s: &Settings, frames: u32) {
        for (r, v) in self.base.iter_mut().zip(values(s)) {
            r.set(v, frames);
        }
    }
}
impl ModulationDestination for Controls {
    type Audio = [f32; 2];
    const MODULATION_PARAMETERS: &'static [P] = &P::HARMONIC_LIFT;
    const MODULATION_SCOPE: ModulationScope = ModulationScope::Shared;
    fn process_with_modulation(
        &mut self,
        input: Self::Audio,
        m: &ModulationInputs,
        _: ModulationContext,
    ) -> Self::Audio {
        let b = self.base.each_mut().map(Ramp::next_value);
        let o = self
            .external
            .process(m.offsets(P::HARMONIC_LIFT))
            .map(|v| v as f32);
        self.effective = [
            (b[0] + o[0]).clamp(-60., 12.),
            (b[1] + o[1]).clamp(0., 1.),
            (b[2] + o[2]).clamp(0., 1.),
            (b[3] + o[3]).clamp(-24., 0.),
            (b[4] + o[4]).clamp(daw_unit_core::SILENT_GAIN_DB, 12.),
            (b[5] + o[5]).clamp(0., 1.),
        ];
        input
    }
}
#[derive(Clone)]
pub struct HarmonicLift {
    bands: [RoutedDestination<BandControl>; 6],
    controls: RoutedDestination<Controls>,
    core: Core,
    hq_core: Core,
    gains: HarmonicLiftGains,
    quality_blend: Ramp,
    oversampling: oversampling::Oversampling,
    quality: HarmonicQuality,
    dry: [[f32; 2]; LATENCY],
    normal: [[f64; 2]; LATENCY],
    cursor: usize,
    bypass: Ramp,
    fade: u32,
    output: LevelMonitor<3>,
    branch_levels: [LevelMonitor<3>; 6],
    meter: UnitMeter<PeakMeter>,
    reduction: f32,
    attack: f32,
    release: f32,
}
impl HarmonicLift {
    pub const LATENCY_FRAMES: u32 = LATENCY as u32;
    pub fn new(c: ProcessingContext, s: &Settings) -> Self {
        Self {
            bands: std::array::from_fn(|i| {
                RoutedDestination::new(
                    BandControl::new(c, &s.bands[i], i),
                    &s.modulations,
                    c.sample_rate_hz,
                )
            }),
            controls: RoutedDestination::new(
                Controls {
                    base: values(s).map(Ramp::new),
                    external: ModulationSmoother::new(c),
                    effective: values(s),
                },
                &s.modulations,
                c.sample_rate_hz,
            ),
            core: Core::new(c.sample_rate_hz, s.push > 0.0),
            hq_core: Core::new(c.sample_rate_hz * 2, s.push > 0.0),
            gains: HarmonicLiftGains::default(),
            quality_blend: Ramp::new(f32::from(s.quality == HarmonicQuality::Hq)),
            oversampling: oversampling::Oversampling::new(),
            quality: s.quality,
            dry: [[0.; 2]; LATENCY],
            normal: [[0.; 2]; LATENCY],
            cursor: 0,
            bypass: Ramp::new(f32::from(s.enabled)),
            fade: (c.sample_rate_hz / 200).max(1),
            output: LevelMonitor::new(c.sample_rate_hz, s.enabled),
            branch_levels: std::array::from_fn(|_| LevelMonitor::new(c.sample_rate_hz, s.enabled)),
            meter: UnitMeter::new(s.enabled),
            reduction: 0.,
            attack: (-1. / (0.01 * c.sample_rate_hz as f32)).exp(),
            release: (-1. / (0.3 * c.sample_rate_hz as f32)).exp(),
        }
    }
    pub fn retarget(&mut self, s: &Settings) -> bool {
        if self
            .bands
            .iter()
            .zip(&s.bands)
            .any(|(b, s)| b.destination.id != s.id)
        {
            return false;
        }
        self.quality = s.quality;
        self.quality_blend
            .set(f32::from(s.quality == HarmonicQuality::Hq), self.fade);
        for band in &mut self.bands {
            band.retarget_controls(&s.modulations);
        }
        self.controls.retarget_controls(&s.modulations);
        for (b, s) in self.bands.iter_mut().zip(&s.bands) {
            b.destination.retarget(s, self.fade);
        }
        self.controls.destination.retarget(s, self.fade);
        self.bypass.set(f32::from(s.enabled), self.fade);
        self.output.set_enabled(s.enabled);
        for meter in &mut self.branch_levels {
            meter.set_enabled(s.enabled);
        }
        self.meter.set_enabled(s.enabled);
        true
    }
    pub fn inherit(&mut self, old: &mut Self) {
        // Match branch ownership before positional processing. All buffers are prepared;
        // moving a strip must retain its route, filter and output-monitor history.
        for i in 0..6 {
            if let Some(j) = old
                .bands
                .iter()
                .position(|b| b.destination.id == self.bands[i].destination.id)
            {
                old.bands.swap(i, j);
                old.branch_levels.swap(i, j);
                old.core.move_branch(i, j);
                old.hq_core.move_branch(i, j);
                old.bands[i].destination.index = i;
                old.bands[j].destination.index = j;
            }
        }
        for i in 0..6 {
            if self.bands[i].destination.id == old.bands[i].destination.id {
                old.branch_levels[i].retarget(&mut self.branch_levels[i]);
                std::mem::swap(&mut self.branch_levels[i], &mut old.branch_levels[i]);
            }
        }
        for (next, previous) in self.bands.iter_mut().zip(&mut old.bands) {
            if next.destination.id != previous.destination.id {
                continue;
            }
            next.inherit_routes(previous);
            let targets = next.destination.base.map(|v| v.target());
            std::mem::swap(&mut next.destination, &mut previous.destination);
            for (r, v) in next.destination.base.iter_mut().zip(targets) {
                r.set(v, self.fade);
            }
        }
        self.controls.inherit_routes(&mut old.controls);
        let targets = self.controls.destination.base.map(|r| r.target());
        std::mem::swap(
            &mut self.controls.destination,
            &mut old.controls.destination,
        );
        for (r, v) in self.controls.destination.base.iter_mut().zip(targets) {
            r.set(v, self.fade);
        }
        std::mem::swap(&mut self.core, &mut old.core);
        std::mem::swap(&mut self.hq_core, &mut old.hq_core);
        let quality = self.quality_blend.target();
        self.quality_blend = old.quality_blend;
        self.quality_blend.set(quality, self.fade);
        std::mem::swap(&mut self.oversampling, &mut old.oversampling);
        self.dry = old.dry;
        self.normal = old.normal;
        self.cursor = old.cursor;
        self.reduction = old.reduction;
        let target = self.bypass.target();
        self.bypass = old.bypass;
        self.bypass.set(target, self.fade);
    }
    pub fn process_at(
        &mut self,
        input: [f32; 2],
        shared: &[ModulationValue],
        context: ModulationContext,
    ) -> [f32; 2] {
        let input = input.map(|v| if v.is_finite() { v } else { 0. });
        let dry = self.dry[self.cursor];
        self.dry[self.cursor] = input;
        for b in &mut self.bands {
            b.process([0.; 2], shared, context);
        }
        self.controls.process([0.; 2], shared, context);
        let bands = std::array::from_fn(|i| self.bands[i].destination.effective);
        let controls = self.controls.destination.effective;
        let mix = f64::from(controls[5]);
        let gains = self.gains.prepare(bands, controls);
        let driven = input.map(|v| (f64::from(v) * gains.input_gain).clamp(-1e12, 1e12));
        // Both preallocated paths stay warm for sample-timed standalone automation.
        // Fixed alignment lets a quality edit crossfade without reinitializing history.
        let normal = self.normal[self.cursor];
        self.normal[self.cursor] = self.core.sample(driven, &gains);
        let mut hq_peaks = [0.0_f32; 6];
        let frames = self.oversampling.up(driven).map(|frame| {
            let output = self.hq_core.sample(frame, &gains);
            for (peak, value) in hq_peaks.iter_mut().zip(self.hq_core.branch_peaks()) {
                *peak = peak.max(value);
            }
            output
        });
        let hq = self.oversampling.down(frames);
        let quality = f64::from(self.quality_blend.next_value());
        for (i, meter) in self.branch_levels.iter_mut().enumerate() {
            if meter.is_enabled() {
                let normal = self.core.branch_peaks()[i];
                let peak = normal + (hq_peaks[i] - normal) * quality as f32;
                meter.sample([peak, 0., 0.]);
            }
        }
        let wet = std::array::from_fn::<_, 2, _>(|ch| normal[ch] + (hq[ch] - normal[ch]) * quality);
        self.cursor = (self.cursor + 1) % LATENCY;
        let enabled = f64::from(self.bypass.next_value());
        let out = std::array::from_fn(|ch| {
            let d = f64::from(dry[ch]);
            let processed = (d * (1. - mix) + wet[ch] * mix) * gains.level_gain;
            if enabled == 0. {
                dry[ch]
            } else {
                finite(d + (processed - d) * enabled)
            }
        });
        let target = if self.bypass.target() == 0. {
            0.
        } else {
            self.core.reduction()
                + (self.hq_core.reduction() - self.core.reduction()) * self.quality_blend.target()
        };
        let c = if target > self.reduction {
            self.attack
        } else {
            self.release
        };
        self.reduction = target + (self.reduction - target) * c;
        self.meter.publish(self.reduction);
        self.output.sample_output(out);
        out
    }
    pub fn effective_parameters(&self) -> [f32; 6] {
        self.controls.destination.effective
    }
    pub fn band_parameters(&self, id: ModulationTargetId) -> Option<[f32; 2]> {
        self.bands
            .iter()
            .find(|b| b.destination.id == id)
            .map(|b| [b.destination.effective[0], b.destination.effective[1]])
    }
    pub fn set_output_peak_meter(&mut self, m: Arc<BandMeter<3>>) {
        self.output.attach_peak_prepared(m);
    }
    pub fn set_band_level_meter(&mut self, id: ModulationTargetId, meter: Arc<BandMeter<3>>) {
        if let Some(i) = self.bands.iter().position(|b| b.destination.id == id) {
            self.branch_levels[i].attach_peak(meter);
        }
    }
    pub fn set_gain_reduction_peak_meter(&mut self, m: Arc<PeakMeter>) {
        self.meter.attach(m, self.reduction);
    }
}
impl EffectUnit for HarmonicLift {
    fn descriptor(&self) -> UnitDescriptor {
        UnitDescriptor {
            type_id: daw_unit_core::HARMONIC_LIFT_TYPE_ID,
            name: "Harmonic Lift",
            is_source: false,
            inputs: &[PortKind::StereoAudio, PortKind::Modulation],
            outputs: &[PortKind::StereoAudio],
        }
    }
    fn latency_frames(&self) -> u32 {
        Self::LATENCY_FRAMES
    }
    fn heap_bytes(&self) -> u64 {
        self.bands
            .iter()
            .map(RoutedDestination::heap_bytes)
            .sum::<u64>()
            + self.controls.heap_bytes()
    }
    fn reset(&mut self) {
        for b in &mut self.bands {
            for r in &mut b.destination.base {
                r.reset();
            }
            b.destination.external.reset();
            b.reset_routes();
        }
        for r in &mut self.controls.destination.base {
            r.reset();
        }
        self.controls.destination.external.reset();
        self.controls.reset_routes();
        let active = self.controls.destination.base[2].target() > 0.0;
        self.core.reset(active);
        self.hq_core.reset(active);
        self.quality_blend.reset();
        self.oversampling.reset();
        self.dry.fill([0.; 2]);
        self.normal.fill([0.; 2]);
        self.cursor = 0;
        self.bypass.reset();
        self.reduction = 0.;
        self.output.reset();
        for meter in &mut self.branch_levels {
            meter.reset();
        }
        self.meter.publish(0.);
    }
    fn process_sample(&mut self, input: [f32; 2]) -> [f32; 2] {
        self.process_at(input, &[], Default::default())
    }
}
