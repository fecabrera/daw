# Multiband Exciter

Multiband Exciter adds harmonics to selected parts of the spectrum. Add it from **Distortion → Multiband Exciter** to a track, group, Master, instrument layer, or Output.

## Bands

A new Exciter has three bands. Low Shelf starts at 250 Hz, Mid Shelf spans the middle, and High Shelf starts at 2.5 kHz. Low and High each have a Frequency knob. Mid Shelf uses the frequencies of the strips immediately to its left and right, like Mid in [3-band EQ](equalizer.md). Its Frequency readout shows the center between those edges. If the two frequencies cross, Mid uses the lower and higher values as its edges. Equal edges leave no middle range.

Change a band's **Shape** to select Low Shelf, Mid Shelf, High Shelf, or Full Range. A Mid Shelf with a missing neighbor uses 20 Hz on the left or 20 kHz on the right. Use **Plus** to add a neutral band. Right-click a knob or the Power button to remove a band. At least one band remains. Removing a band removes its modulation connections.

## Band controls

A meter above each band shows its output level in dBFS before the Out controls. In the expanded view, look for the **Shape** and **Clip mode** labels above the dropdowns.

| Row | Left | Right |
| --- | --- | --- |
| 1 | **Shape** selects the frequencies that feed the exciter. | **Clip mode** selects Soft, Tube, Tape, or Hard. |
| 2 | **Frequency** sets the edge for Low Shelf or High Shelf and shows the center for Mid Shelf. | **Mix** blends the original band with its excited signal from 0% to 100%. |
| 3 | **Gain** sets the drive from −100% to +100%. | **Level** adjusts the band from −∞ to +12 dB. |

At 0% Gain, the clipper receives unity input gain. Negative values reduce the drive, and positive values increase it. Band Mix defaults to 0% and Level defaults to 0 dB. Use the footer Power button to bypass the band's excitation and level change. Click **S** in a band footer to audition it in live playback. Click **S** again to clear Solo, or enable it on several bands to hear them together. You can also right-click a band control and choose **Solo band**.

Soft gives gentle saturation. Tube also adds even harmonics. Tape softens peaks and smooths the added upper harmonics. Hard gives sharper clipping. New harmonics can extend beyond the selected band.

## Output and editing

The **Out** strip has **Level** and **Dry/Wet** knobs. Level adjusts the complete output, including at 0% Dry/Wet. At 0% Dry/Wet, the effect passes the delayed dry signal. Click the [output meter](output-meter.md) to reset its held peak. Header Power bypasses the effect. A fixed processing delay keeps the effect aligned through power and mix changes.

Band Gain, Mix, and Level and the two Out controls accept [modulation](../modulation/README.md). Drag a band label or unused strip space to reorder it. Shape, frequency, and modulation connections move with the band. Mid Shelf then follows its new neighbors. Solo applies to live playback and clears when you open another project or remove the band.
