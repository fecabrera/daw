# Built-in Drive

Implementation requirements for [Drive](../../docs/effects/drive.md).

## Identity and ownership

Register one built-in Drive under Distortion in `BUILTIN_EFFECTS`. The catalog uses `EffectInstance::drive_v2`, the `drive` command key, and the existing `daw.drive-v2` type ID. The CLI also accepts its historical `drive-v2` add key. Projects with `daw.drive-v2` retain their settings.

When an effect loads with the old `daw.drive` type ID and version-1 settings, validate those settings and migrate to `DriveV2Settings`. Preserve the effect ID, chain position, presentation, and modulation routes. Move Volume and its route destination to Output Level. Copy Gain, Tone, Color Strength, and Color Frequency. Map Color Off to disabled Color with Mid Scoop selected, and keep each active shape. Set Clip to Soft, Input Gain to 0 dB, and Dry/Wet to 100%. Resaving writes `daw.drive-v2`. Unknown future versions use the opaque missing-effect fallback. The common effect deserializer covers tracks, groups, layers, Output, and Master.

The portable `daw-drive::DriveV2` uses the Drive Color/Tone/clipping kernel and the normalized clipper from `daw-dsp-support`. Backend filter types remain private in `daw-drive`.

## Layout

Three standard 90-point strips share the existing effect shell, panel margins, compact height, row spacing and full-height dividers:

1. Drive: Clip mode dropdown (Soft/Hard/Tube), Drive Gain, Drive Tone.
2. Color: three-way Shape, Strength, Frequency; standard shared Power/Color footer.
3. Output: Input Gain, Output Level, Dry/Wet.

Use shared Knob/KnobSpec and destination amount profiles. Shape uses three response diagrams (Mid scoop, Mid hump, Mid hump + bass cut); Off is a separate saved power state. Disable all Color controls while off, retaining values. Clip uses `unit-ui::menus::Dropdown` with Small popup text, standard menu spacing and Soft/Hard/Tube choices. Keep the selector in the first control row without moving the Gain/Tone rows or strip footers. Shared header power, horizontal collapse, compact layout, selection, drag/drop, history and modulation UI remain applicable.

## Processing

Input Gain → split dry/wet. The wet path runs Color → Drive Tone → selected clipping curve. Mix with the input-gained dry path using Dry/Wet, then apply Output Level. Whole-unit bypass blends back to the original input. Use exact endpoints for dry/wet and bypass; 0% wet retains Input Gain. Soft/Hard/Tube selects the distortion curve. Dry/Wet and Output Level follow that stage.

Retain legacy color filters, 250 Hz–2 kHz logarithmic Frequency, 0–100% Strength, normalized Drive Gain and Tone, and approximately 36 dB maximum drive. Color starts off with Mid scoop selected. Gain starts at 20%, Tone/Strength at 50%, Frequency at 750 Hz, input/output at 0 dB, Dry/Wet at 100%, Clip at Soft. Input/output gain use exact silence through +12 dB.

Soft is the original normalized `tanh(x*a)/tanh(a)`, with `a=10^(1.8*Gain)-1`; at `a<1e-4`, pass the filtered input. Hard uses `clamp(x*a,-1,1)/min(a,1)` with the same clean case. Tube uses `(tanh(x*a+b)-tanh(b))/max(tanh(a+b)-tanh(b), tanh(b)-tanh(b-a))`, with `b=0.3` and the same clean case. A zero filtered sample explicitly returns zero before bias subtraction, so constant-folded and runtime `tanh` rounding cannot introduce a DC residual. It retains exact silence and normalizes against the larger full-scale excursion. For filtered input within −1..1, both sides remain within −1..1 while retaining asymmetry and even harmonics. Blend the three curves with independent five-millisecond weights after Tone. Retain filter history during mode/power/parameter edits. Inactive Color branches continue processing. All base controls and power transitions use five-millisecond ramps; gain ramps in linear amplitude and Frequency logarithmically. Neutral v2 Input Gain and 100% wet with Soft must match the Drive processor sample for sample for matching Color/Gain/Tone settings and matching Output Level/legacy Volume, including non-unity and silent output levels. Preserve the legacy finishing arithmetic at full wet to avoid floating-point differences. No new latency, oversampling or tail behavior is introduced.

## Shared modulation and lifecycle

Declare Shared destinations in `ModulationParameter::DRIVE_V2`: DriveInput, DriveGain, Tone, ColorStrength, ColorFrequency, Level, DryWet. Append DriveInput at stable typed slot 75 (76 additive slots total); reuse all existing parameter IDs and limits. Input/output amounts span ±24 dB; intensity, tone, strength and mix ±1; Frequency ±3 octaves. Gain bounds match the base controls; exact base silence remains silent. Color power, Shape and Clip are discrete.

Use shared saved route validation, source discovery/publication, cached resolution, typed processing, one-millisecond offset smoothing, five-millisecond route/source ramps, compatible route-history matching, marker/amount controls and prepared snapshots. The outer stage smooths input/output/blend offsets; the existing kernel smooths Gain/Tone/Strength/Frequency offsets once. Do not double-smooth offsets. Seven processed telemetry readings follow the declared order, with input/output in dB and Frequency in Hz. Off Color masks corresponding markers while routing/filter histories continue. No provider is evaluated in the UI.

The existing engine prepares every route and processor outside the callback; reset, sampling and compatible retargeting allocate nothing and do not block, log or perform I/O. Composition uses stack-only temporary legacy settings with empty route storage when retargeting. Header bypass preserves the unprocessed input. Standard shared chain handling supplies reset/seek, loop, snapshot cloning, memory accounting, retirement and export parity.

## Separate plugins

[Drive v2 plugin builds](../architecture/drive-v2-plugin-builds.md) define independent CLAP/VST3 identity, host parameters, state, shared editor, packaging and validation limits over this processor. The original Drive product remains separate.

## Standard output monitoring

Use the [standard effect Out-strip meter](../architecture/modular-audio-units.md#standard-effect-out-strip-meter) for final linked-stereo level, shared held-peak capture/reset, bypass masking, and allocation-free prepared meter binding. Retain audio DSP, latency, saved settings and existing modulation behavior.
