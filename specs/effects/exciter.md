# Multiband Exciter

User controls are in the [guide](../../docs/effects/exciter.md).

## Saved settings

`daw.exciter` is a built-in Distortion effect. State version 2 saves a stable UUID, shape, frequency, clip mode, power, signed Gain, Mix and Level for each band. Default shapes are Low Shelf at 250 Hz, Mid Shelf, and High Shelf at 2.5 kHz. The default mode is Soft. Gain and Mix default to zero and Level defaults to 0 dB. Out defaults to 100% Dry/Wet and 0 dB. Validate unique band IDs, finite values, frequency from 20 Hz to 20 kHz, Gain from −1 to +1, Mix from 0 to 1, Level from the silence sentinel to +12 dB, and valid modulation targets.

Each band owns its settings independently. Plus adds a neutral band. Removal keeps at least one band and removes the deleted band's modulation routes. A reorder moves all saved band values, keeps its UUID, and commits through the shared release-only strip gesture and project history.

On load, migrate version 1 ranges to Low Shelf, Mid Shelf, and High Shelf by their position in the old bank. Keep band identities and translate drive dB and Drive modulation amounts to signed Gain by dividing by 36. Map a single legacy band to Full Range. The new shelf responses can change the sound of saved Exciters.

## Layout

Each band uses the shared two-column strip width and has a four-point level
meter in both expanded and compact views. Row 1 has Shape and Clip mode
dropdowns that fill their columns, with a label above each dropdown. Row 2 has
Frequency and Mix. Row 3 has Gain and Level. Use the shared selector row,
knob columns, and row spacing.
Gain uses the shared signed-percent control. Level
uses the shared gain scale with exact silence and +12 dB limits. Mid Shelf shows
the geometric center of its adjacent frequencies in a read-only knob. Full
Range leaves Frequency inactive. The footer has the shared Power and band label
pair and the shared Solo button in both views. The Solo button and context menu
toggle the same live audition flag. The band context menu also offers removal.
Use the shared Plus and Out strips and preserve the Out meter and held peak.

Bind each band meter by effect and band UUID through the shared renderer
traversal. Publish the linked stereo peak of that band's signal after its
local power, Mix, and Level and before Solo and the Out controls. Use the
shared meter release and unit bypass lifecycle. Keep the rail read-only.

## Processing

The Exciter feeds each band an independent frequency selection from the dry input. Low and High use the contribution of the corresponding shelf with its unity term removed. Mid Shelf uses the [3-band EQ](equalizer.md) opposing-shelf filter with the previous strip's saved frequency as the left edge and the next strip's saved frequency as the right edge. Use 20 Hz or 20 kHz at a missing edge. Sort crossed edges and produce no middle contribution at equal edges. Full Range feeds the dry input directly. The DSP support crate owns the filter bank and reuses the EQ shelf implementations.

Each band's signed Gain maps to ±36 dB of input drive. Keep shared 4× oversampling, the Soft, Tube, Tape and Hard residual transfers, and DC rejection. Use the latency-aligned selected input for band Level and the band Solo signal. Add each band's Level change and harmonic residual to the delayed dry input. The unprocessed path retains its original samples at neutral settings. Out Dry/Wet scales the summed band changes, followed by Out Level. Report the existing 32-frame latency. Smooth base parameters, logarithmic frequency, shape, clip mode, power and Solo changes over 5 ms.

Use the typed shared modulation resolver for band Gain, Level and Mix and Out Level and Dry/Wet. The band telemetry order is Gain, Level, Mix. Retain band filter histories and routes by UUID when publishing compatible settings. Keep filter state and buffers on the prepared processor. Processing, retargeting, inheritance, and reset must remain allocation-free.

Solo flags remain live-only. If some bands are soloed, the selected bands and their processing replace the full dry path. Soloing every band plays the normal full mix. Snapshots and offline renders detach live flags. As with all built-in meters, header bypass masks and clears output readings.
