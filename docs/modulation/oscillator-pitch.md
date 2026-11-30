# Oscillator modulation

Use Envelope, LFO, or Macro to change an oscillator's pitch, cents, width, or gain while retaining its base knob settings.

## Connect pitch modulation

1. Add Oscillator and a modulation source to a MIDI instrument.
2. Click the secondary-color dot in the Oscillator header.
3. Add a connection with Plus.
4. Select its Source. In Destination, open **Osc N** and select **Pitch**.
5. Set Amount in semitones. Each connection spans −48 to +48 semitones; zero is neutral.

Positive values raise pitch and negative values lower it. Twelve semitones equal one octave. The amount control steps in semitones; existing fractional values remain supported. Shift slows dragging while retaining those steps.

A Per note Envelope gives each voice its own pitch contour. Retrigger/Legato Envelopes, LFOs, and Macros provide shared movement. Output sources are also available within the same instrument.

Add more connections for other oscillators or combine sources on one Pitch control. Power disables a connection; right-click removes it. Removing an oscillator removes its connections. Reordering oscillators keeps their connections attached.

## Read pitch movement

The range arc shows possible movement. Two live dots show the lowest and highest active voice transpose; they coincide when all voices have the same value. The ordinary pointer keeps the base Pitch.

Pitch modulation does not set note length or amplitude. Use [Amplitude and Envelope](../instruments/amplitude.md) for those controls. See [modulation](README.md) for connection editing.

## Connect gain modulation

In the Oscillator modulation controls, open **Osc N** in Destination and select **Gain**. Set Amount from −24 to +24 dB. Positive amounts raise gain; negative amounts lower it. Zero is neutral. The amount knob uses the Gain knob’s steps and drag behavior.

A Per note Envelope shapes each note independently. LFO and Macro sources, including Output sources, can move several oscillator gains together. Add separate connections for each oscillator or combine several sources on one Gain target.

Gain modulation retains the base Gain setting. The processed gain is limited to +12 dB. A Gain setting of −∞ and a muted oscillator remain silent. Disabling a connection returns smoothly to the base gain. Gain modulation does not change note length; use Amplitude to control note release.

Assigned Gain knobs show the shared marker and possible-range arc. Click the marker to open connections. Live dots show the lowest and highest active voice gain, including gain/mute smoothing, before velocity, Amplitude, and layer mixing. Connections and their open state are saved with the project and follow oscillators when reordered, moved, or duplicated.

## Connect unit Level modulation

Select **Level** as Destination to change the sum of all oscillator sources. Set Amount from −24 to +24 dB. Per note and shared sources are supported. Level runs after the individual oscillator gains and before velocity, Amplitude, and layer mixing. It retains the base setting, smooths movement, limits processed gain to +12 dB, and preserves exact silence at −∞.

Its marker opens the same connections. Live dots show the lowest and highest active note Level in dB. Connections save with the layer. Moving or copying a complete Oscillator unit into an empty destination carries its Level connections. Merging into an existing unit retains the destination's Level connections; transferring an individual source leaves the unit Level connections in place.

## Connect output Pitch modulation

Select **Pitch** as Destination to transpose all Basic waveforms together. Open **Osc N** and select **Pitch** for one source. Output Pitch adds to tonal tuning and modulation, preserving intervals. Set Amount from −48 to +48 semitones. Per note and shared sources are supported, including sources in Output. The knob's live dots show the common transpose, excluding the MIDI note and individual source Pitch.

Output Pitch and its connections save with the layer. Moving or copying the complete Oscillator unit into an empty destination carries the connections. A merge retains the destination's output controls and connections; an individual source transfer leaves the output connections in place.

## Modulate Cents and Width

Open **Osc N** and select **Cents** for fine tuning on one source, or **Cents** for all Basic waveforms through Out. Amount spans −100 to +100 cents. There are 100 cents in one semitone. Cents adds to coarse Pitch without changing the saved knobs. Noise waveforms respond to Gain and Width modulation.

Open **Osc N** and select **Width** to vary a source’s unison spread. Amount spans −100 to +100 percentage points. For example, a base Width of 50% and a full source value with Amount +25% produces 75%. Width affects unison counts from 2 to 8. At one voice, the connection stays saved and the voice stays centered.

These destinations accept per-note Envelopes and shared Envelope, LFO, and Macro sources, including sources in Output. Multiple connections add. Processed Cents stays within −100..+100; Width stays within 0..100%. The knobs show the shared assignment marker, possible-range arc, and lowest/highest processed voice values. Click a marker to open its connections. Changes are smoothed and retain oscillator phase.
