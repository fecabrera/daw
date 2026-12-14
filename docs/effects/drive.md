# Drive

Add **Drive** from Distortion in the Effects catalog. Choose Soft, Hard, or Tube clipping, shape the tone and color, and blend the processed signal with the dry signal.

## Controls

| Strip | Control | Range or choices | Default |
| --- | --- | --- | --- |
| Drive | Clip mode | Soft, Hard, Tube | Soft |
| Drive | Drive Gain | 0–100% | 20% |
| Drive | Drive Tone | 0–100% | 50% |
| Color | Power | Off/On | Off |
| Color | Shape | Mid scoop, Mid hump, Mid hump + bass cut | Mid scoop |
| Color | Strength | 0–100% | 50% |
| Color | Frequency | 250 Hz–2 kHz | 750 Hz |
| Output | Input Gain | Silence to +12 dB | 0 dB |
| Output | Output Level | Silence to +12 dB | 0 dB |
| Output | Dry/Wet | 0–100% wet | 100% |

Input Gain feeds both dry and processed audio. The processed path runs through Color, Drive Tone, then clipping. Dry/Wet mixes that result with the input-gained dry signal. Output Level controls the complete mix. At 0% wet, Input Gain and Output Level still apply. The header power bypasses the whole effect and returns the original input.

Drive Gain sets the distortion intensity. Zero skips distortion, and 100% gives approximately 36 dB of drive. Soft uses the original Drive curve. Tube rounds positive and negative peaks differently, adding even harmonics. Hard clamps peaks at the clipping stage. All three curves receive the signal after Tone. Raising Tone can make high frequencies distort sooner. Output Level can raise peaks after clipping.

Color retains the original pre-clipping responses and frequency mapping. Its separate power button leaves the selected shape and values saved while disabling its controls. The three-way shape knob uses response diagrams. Drive Tone retains the 2.5 kHz high shelf, spanning −12 to +12 dB with a neutral center.

## Modulation and limits

Input Gain, Drive Gain, Drive Tone, Color Strength, Color Frequency, Output Level, and Dry/Wet accept shared Envelope, LFO, and Macro sources in the same MIDI instrument. Use the header dot to open the [modulation controls](../modulation/README.md). Input Gain and Output Level amounts span ±24 dB. Drive Gain, Drive Tone, Color Strength, and Dry/Wet span ±100 percentage points. Color Frequency spans ±3 octaves. Base silence stays silent. Color power, Shape, and Clip remain manual controls.

Controls, power, and Clip changes ramp smoothly. Connections, settings, and panel presentation save per effect. Playback and export share processing. Drive runs at the project rate without oversampling and adds no latency. Strong distortion can alias, especially with high-frequency input.

## Opening older projects

Projects saved with the original Drive open with the current Drive. Volume and its modulation connections move to Output Level. The upgrade keeps Gain, Tone, Color settings, and the effect’s power state. It sets Input Gain to 0 dB, Dry/Wet to 100%, and Clip mode to Soft to preserve the original sound. Instances saved as Drive v2 keep their settings and now appear as Drive.

The standalone [Drive v2 plugin](drive-v2-plugin.md) uses the same controls and processing.

SoundDesk uses the [standard stereo output meter](output-meter.md) in the gap after the unit. Standalone editors retain their horizontal output rail. Click a meter to reset its held peaks.
