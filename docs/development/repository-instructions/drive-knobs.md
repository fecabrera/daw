# Drive knobs

Use the shared drive preset for a unit control that changes the amount of
drive. Drive is the reference for unipolar controls, and Multiband Exciter's
Gain is the reference for bipolar controls.

The dark arc covers the full range. A unipolar knob fills from the minimum
at 0% to the current value. A bipolar knob fills from the center at 0% toward
the current negative or positive value. The ends represent −100% and +100%.

Use `KnobSpec::drive` in egui and `TimelineEffectKnobSpec.drive` in Native
Preview for a parameter stored in dB. The caller supplies the dB bounds,
reset, and keyboard step. Use `normalized_drive` or `normalizedDrive` for
Drive and Exciter, whose saved values are fractions of their full-scale dB
drive. Harmonic Lift uses the same unipolar presentation with its unitless
intensity and step. Dragging supports fractional values.

| Control | dB range | Keyboard step |
| --- | --- | --- |
| Drive Gain, including original Drive and Drive v2 | 0–36 dB | 0.36 dB |
| Plate Reverb Drive | 0–12 dB | 0.12 dB |
| Bitcrusher Drive | 0–24 dB | 0.1 dB |
| Multiband Exciter Gain | −36 to +36 dB | 0.36 dB |
| Saturator Drive | −36 to +36 dB | 0.1 dB |
| Harmonic Lift Drive | Unitless, 0–100% | 1 percentage point |

Input and output gain retain their own controls. Modulation amount knobs
retain the destination's signed amount units.

## Before and after

The captures use the same saved values in the production knob components
from baseline `9aa85957` and the updated version. The bipolar comparison
shows negative, neutral, and positive values for both consumers.

![Before and after in egui and Native Preview for Drive, original Drive, Plate Reverb, Bitcrusher, and Harmonic Lift](../../assets/screenshots/drive-knobs/unipolar.png)

![Before and after in egui and Native Preview for Multiband Exciter and Saturator at negative, neutral, and positive drive](../../assets/screenshots/drive-knobs/bipolar.png)
