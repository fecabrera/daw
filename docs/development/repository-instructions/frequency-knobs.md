# Frequency knobs

Use the Multiband EQ frequency knob for controls that edit a value in hertz.
Its logarithmic scale gives each octave the same travel. One arrow-key step
changes the frequency by one twenty-fourth of an octave. Use the existing
parameter reset on double-click and retain fractional values during a drag.

- Use `KnobSpec::frequency` in egui unit bodies. Use
  `parameter_knobs::frequency` for the 20 Hz to 20 kHz range, and
  `KnobSpec::normalized_frequency` when a unit stores a normalized value.
- Use `TimelineEffectKnobSpec.frequency` and `TimelineEffectNumber` in Native
  Preview. The `ambientFrequency` adapter keeps Ambient Reverb's saved 0–1
  value and presents 20–120 Hz.
- Keep narrower limits where the unit requires them. A sidechain or crossover
  can limit the edited value without changing the displayed scale. Note-synced
  rates use musical divisions. Plug-in-owned editors and plug-in parameters
  with vendor-defined domains use their own formatting and range metadata.

## Before and after

The captures render the production knob components from the baseline
`0139d524` and from the standardized version. Each of the 30 rows uses the same
saved setting in both apps. Repeated bands use their shared control, with each
distinct Harmonic Lift range and Exciter shelf shown separately. Automated
tests check the keyboard step size.

### Native knob arc

The shared SwiftUI knob face uses the theme's `input` color for the unfilled
arc, as in egui. The image records an earlier Graphite and Silver comparison
at regular and compact sizes.

![Native knob arcs before and after in Graphite and Silver at minimum, 25%, 65%, and maximum, with bipolar, compact, and choice examples](../../assets/screenshots/frequency-knobs/native-arc.png)

### Filters and equalizers

![Before and after in egui and Native Preview for the sidechain cutoffs, Filter and Auto-filter cutoffs, both 3-band EQ frequencies, and the Multiband EQ band frequency](../../assets/screenshots/frequency-knobs/filters-and-eq.png)

### Crossovers and stereo spread

![Before and after for both Multiband Compressor splits, both OTT crossovers, and the lower and upper Stereo Spread frequency knobs](../../assets/screenshots/frequency-knobs/crossovers-and-spread.png)

### Color and reverb filters

![Before and after for Drive and Drive v2 Color, both Exciter shelf types, and the high-pass and low-pass knobs of Plate and Ambient Reverb](../../assets/screenshots/frequency-knobs/color-and-reverb.png)

### Harmonic Lift and rates

![Before and after for all six Harmonic Lift frequency ranges, Chorus Rate, the instrument LFO Rate, and Auto-filter LFO Rate](../../assets/screenshots/frequency-knobs/harmonics-and-rates.png)

The native Instrument LFO Rate now calls the frequency preset directly.
Its minimum, reset, and maximum render identically to the prior setup.

![Native Instrument LFO Rate before and after, shown at 0.01 Hz, 2 Hz, and 20 Hz](../../assets/screenshots/frequency-knobs/native-lfo-preset.png)
