# Oscillator

Oscillator generates tones and noise for MIDI notes. Add it from Sources in the Instrument components catalog to a regular layer.

## Controls

| Control | Range or choices | Default |
| --- | --- | --- |
| Waveform dropdown | **Basic** (Sine, Saw, Square, Triangle), **Noise** (White noise, Pink noise, Brown noise) | Sine |
| Pitch | −48 to +48 semitones | 0 |
| Cents (each source and Out) | −100 to +100 cents | 0 |
| Unison | 1–8 voices in whole steps | 1 voice |
| Detune | 0–100 cents | 10 cents |
| Width | 0–100% | 100% |
| Gain (each source) | Silence through +12 dB | −12 dB |
| Level (whole unit) | Silence through +12 dB | 0 dB |
| Output Pitch (whole unit) | −48 to +48 semitones | 0 |

### Add and adjust sources

Use Plus inside the unit, before Out, to add another oscillator. Each source has independent controls and power. Drag unused strip space to reorder sources. To move a source to the first position, drop it on the left half of the first strip. The insertion line stays within the oscillator unit’s height. Right-click a source strip or one of its knobs and choose **Remove oscillator** to remove that source. Right-click the Oscillator header and choose **Remove oscillator** to remove the whole unit. Removing the last source leaves the layer silent.

Open **Basic** for Sine, Saw, Square, or Triangle. Open **Noise** for White, Pink, or Brown noise. You can mix tones and noise in the same Oscillator unit by choosing a waveform on each strip. The graph above the dropdown shows one cycle for a Basic waveform or a fixed illustration for noise. A powered-off source shows the graph in grey.

MIDI notes trigger noise, and Gain and Width shape it. Width ranges from mono at 0% to independent stereo at 100%. Pitch, Cents, Unison, and Detune apply to Basic waveforms. A strip retains those settings when you switch to noise. Use the separate [Noise](noise.md) source for a Color control.

Unison and Detune share one input group. Drag or type the voice count on the left and Detune on the right. You can hear changes while you drag during playback or by playing notes through live MIDI monitoring. Play a new note to hear a voice-count change if you were already holding a note. Release to save the change as one Undo step, or press Escape to restore the previous setting. One voice plays a single oscillator per note, as Off did in older projects. Detune spreads the voices below and above the source pitch by the selected cents amount. Width spreads them between the stereo channels. Zero centers all voices. For Basic waveforms, Detune and Width are disabled at one voice. Unison voices share the source Gain and are averaged before other sources are summed.

Cents adds fine tuning to Pitch. There are 100 cents in one semitone. Out Cents tunes all oscillator sources together.

Drag Pitch, Cents, Width, and Gain knobs to adjust them, hold Shift for finer movement, or use arrow keys. Double-click restores a default.

### Glide between notes

Find **Glide** beside **Out**. Drag the knob or use the arrow keys to set the time from 0 to 1,000 ms. Every pitch interval takes the same time. Glide defaults to Off (0 ms). Double-click the knob to turn Glide off. The setting applies to all tonal sources in the unit. Noise ignores it.

Older projects use their saved Glide time. If the project saved only a Rate setting, Glide opens off.

Notes glide from the preceding note or chord, even across a rest within a clip. When two MIDI clips touch on the same track, the first note or chord in the second clip can glide from the last one in the first clip. A timeline gap breaks the connection during linear playback.

When a clip repeats or the transport loops, the first note or chord after the wrap can glide from the last one before it. In an arrangement, equal-sized chords pair notes from low to high. Notes without a match start at their own pitch.

Live MIDI groups attacks within 25 ms and matches each note to the closest unused pitch from the previous group. Live notes start as soon as they arrive. A note can keep gliding through its release. Changes to Glide take effect on the next note.

### Output controls and meter

The **Out** column contains Level, Pitch, and Cents. Level controls the combined output of all oscillator sources before Amplitude and layer effects. Sources still sum independently without automatic normalization; adjust Level to balance their combined volume. Each layer saves its own Level.

The gap after the unit holds its [stereo output meter and held-peak indicators](../effects/output-meter.md). It measures the sum across notes after source gains, unit Level and note velocity, before Amplitude and layer processing. Click the rail to reset only the held peak. The meter stays visible in compact/collapsed views; unit power-off clears it.

## Modulation

Use [pitch, Cents, Width, gain, and Level modulation](../modulation/oscillator-pitch.md) for vibrato, pitch contours, or independent oscillator level movement. Use Amplitude with an [Envelope](envelope.md) for level shaping. Turning the Oscillator header off silences all its sources while retaining individual settings.

Select **Level** in the Oscillator connections to modulate the combined output. Amount spans −24 to +24 dB. Envelope, LFO, and Macro sources can control it, including sources in Output. Each note has its own processed Level, limited to +12 dB; a base Level of −∞ stays silent. The knob shows the standard assignment marker, range arc, and live voice extrema. Level modulation does not extend a note; use Amplitude for note release.

Output Pitch transposes all Basic waveforms together and preserves their tuning intervals. Each source's Pitch remains independent. The output knob sits below Level and saves with the layer. Select **Pitch** in the Oscillator modulation destinations to control all sources; open **Osc N** and select **Pitch** to control one source. Amount spans −48 to +48 semitones. Envelope, LFO, and Macro sources can control output Pitch, including shared sources in Output. The standard marker, range arc, and live dots show its modulation. Pitch changes are smoothed and retain oscillator phase.
