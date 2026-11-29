# LFO

An LFO (low-frequency oscillator) repeats a control pattern. It does not generate audio. Add it from Modulators in the Instrument components catalog to the instrument-wide [LFO lane](modulation-lanes.md), then connect it through a receiving unit's [modulation controls](../modulation/README.md).

## Controls

| Control | Values | Default |
| --- | --- | --- |
| Wave | Sine, Triangle, Saw up, Saw down, Square | Sine |
| Rate mode | Hz, Note | Note |
| Rate | 0.01–20 Hz; 27 straight, dotted, and triplet note durations from 4 bars through 1/64 | 1/4 note; retained Hz value 2 Hz |
| Phase | −180° to +180° | 0° |
| Polarity | Uni (0–1), Bi (−1–1) | Uni |
| Smooth | 0–100 ms | 1 ms |
| Depth | 0–100% of the control output | 100% |
| Restart | Transport, Retrigger, Legato | Transport |

Hz rate is independent of tempo. Note rate follows tempo and offers straight, dotted, and triplet durations. Phase shifts the waveform's starting position. Uni moves from zero to positive values; Bi moves above and below zero. Smooth rounds abrupt changes. Depth controls the contribution without changing a destination's base setting. At Amplitude, a bipolar LFO with +50% Amount can sweep a 50% Level from 0% to 100% at full Depth.

## Note triggers and loop playback

Use **Mode** below Depth to choose when the phase restarts. The unit keeps this setting when collapsed.

| Mode | When a note starts | When playback wraps to the loop start |
| --- | --- | --- |
| **Transport** (default) | The cycle continues. | The cycle continues from its current phase, including with Rate modulation. |
| **Retrigger** | The phase restarts on every note-on, including overlapping notes. | The phase follows the note history at the loop start. A note-on there restarts the cycle. |
| **Legato** | The phase restarts when a note starts with no other note held. Adjacent notes qualify when the first ends as the next starts. | The phase follows the note history at the loop start. A note-on there restarts the cycle if it starts a new phrase. |

All three modes share one signal across destinations. Retrigger and Legato continue cycling after the last note ends. Power disables the contribution while keeping its cycle moving. Adding an LFO alone makes no connection. Removing one retains its settings for later restoration.

## Pause, resume, and seek

In **Transport** mode, Pause freezes the phase during ordinary playback. Resume continues from that phase, including after loop wraps. When the track is processing monitored live MIDI notes or their release tails while paused, the LFO can keep advancing on the live input clock.

Seeking or stopping resets the Transport phase history. Playback then starts from the phase for the current project position. A seek during Rate modulation can sound different from uninterrupted playback because the LFO starts integrating the Rate changes again at the seek position. Export follows the complete history from the project start.

## Modulate Depth and Rate

Open the LFO's secondary-color header dot to add incoming connections. Shared Envelopes, Macros, and other LFOs in the same instrument can control Depth and Rate. Self-connections and feedback loops are not allowed.

Depth Amount spans −100% to +100%. Rate Amount spans −6 to +6 octaves: +1 doubles speed, −1 halves it. Rate stays within its mode's bounds. The selected base note or Hz value remains unchanged.

For a growing filter sweep, set LFO Depth to 0%, connect a shared rising Envelope to Depth at +100%, then connect the LFO to Auto-filter Frequency. Disable Auto-filter's internal LFO if you want only the external sweep.

## Timing limits

Per-note LFOs, cross-track sources, random/custom waveforms, and stereo LFO outputs are not available. Auto-filter has its own internal stereo LFO.
