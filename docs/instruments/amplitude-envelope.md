# Amplitude Envelope

Amplitude Envelope shapes the level of each note on a MIDI instrument layer.
New MIDI tracks include an enabled Amplitude Envelope in Layer 1. To add
it to another layer, select its numbered tab and open **Instrument components → Processors** and add
**Amplitude Envelope**. It starts shaping notes as soon as you add it. Each
layer has one Amplitude slot. Add **Amplitude Envelope** to replace plain
Amplitude, or add **Amplitude** to switch back. The replacement starts
with its default settings. Use Undo to restore the previous processor and
its connections. Standalone Envelopes stay in the instrument. Installing a
hosted instrument removes the Amplitude Envelope card and keeps its settings
for reinstallation after you remove the hosted instrument.

## Shape notes and releases

Use **Shape** or the Attack, Decay, Sustain, and Release controls to edit the
contour. **Time** sets Attack and Decay in milliseconds. **Note** sets them as
fractions of the triggering note's duration. Live notes with unknown duration
use the saved Time values. Release always uses milliseconds and starts from
the current level at note-off. In the arrangement, the clip edge releases any note still held. The release
can continue through a gap, beneath the next clip, or beyond the last clip.
A sample can run out before the release finishes.

The defaults are a 5 ms attack, 100 ms decay, 80% sustain, and 200 ms release.
Use the layer Gain to adjust overall loudness. The contour shapes audio
before layer effects. The output meter shows the level after the contour.

## Modulate or bypass the envelope

Open the modulation dot to connect existing modulation sources to the
envelope controls. Use the standalone [Envelope](envelope.md) to send a
contour to other units or use Retrigger or Legato mode. Turning Amplitude
Envelope off restores normal note gating. Removing it retains its settings
until you add it again or install plain Amplitude in the same slot.

Amplitude Envelope works with built-in sources on regular MIDI instrument
layers. To match this contour with [Amplitude](amplitude.md), set Level to
0% and connect a matching Per note Envelope at +100% Amount.

## Split Amplitude and Envelope

Right-click the **Amplitude Envelope** header and choose **Split into
Amplitude and Envelope**. The new Per note Envelope appears in the
instrument’s Envelope lane with the same contour and incoming modulation
connections. The layer’s Amplitude stays in its slot at 0% Level, with a
+100% connection from the new Envelope. The original power setting stays
on Amplitude.

Held and releasing notes continue through the split. Use Undo once to
restore the combined unit.
