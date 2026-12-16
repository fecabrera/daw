# Audio sidechain modulation

Use an Audio or MIDI track, a Beat track or subtrack, a group, or a Return to
control a parameter.
The connection measures the source's audio and converts the level to a value
from 0 to 1. It does not add the source audio to the receiving track.

## Duck a bass from a kick

1. Open the bass unit's modulation controls and add a connection.
2. In Source, open Tracks and select the kick track. For a kick in a Beat track,
   open that Beat track's submenu and select the kick subtrack. Choose **All**
   in the submenu to use the complete Beat mix.
3. Select a gain Destination and turn its Amount knob below zero.
4. Set Lower and Upper in Mapping to the useful level range of the kick.
5. Adjust Attack and Release in Mapping. Watch Input and Value during playback.

Lower maps to 0; Upper maps to 1. Levels outside that range stop at the nearest
endpoint. A negative gain Amount reduces the bass as the kick becomes louder.
Use **I** beside the Mapping footer to toggle Invert. Basic ducking does not need
it. Amount keeps the destination's
usual units and range. Double-click it to reset to zero; hold Shift for fine control.

## Detector

### Choose a signal tap and detector

Pre-fader measures the source after its effects, before its fader, pan, mute and
solo gate. Muting a kick can therefore leave its sidechain active. Post-fader
also follows that source's gain, pan, mute and solo gate. For groups and Returns,
the measured bus already contains the audible child or send mix.
An individual Beat subtrack tap measures that subtrack before it joins the
Beat track mix. Sources that would create feedback are unavailable.

Stereo links both channels. Left and Right use one channel. Mid measures the
common signal; Side measures the difference. Opposite-polarity channels can
cancel in Mid. Use the **Detection mode** knob to select Peak or RMS. Peak follows
instantaneous peaks; RMS follows average energy. Double-click the knob to reset
to Peak.

### Filter the detector signal

The Detector strip stacks Tap, Channel and Detection mode. The separate Filter
strip stacks High-pass and Low-pass, from 20 Hz to 20 kHz. Use its Filter power
button to enable or bypass these detector-only filters. They do not change the
audible source.

## Mapping and response

| Control | Default | Range or choices |
| --- | --- | --- |
| Tap | Pre-fader | Pre-fader, Post-fader |
| Channel | Stereo | Stereo, Left, Right, Mid, Side |
| Detector | Peak | Peak, RMS |
| Filter | Off | High-pass 30 Hz; Low-pass 20 kHz |
| Lower / Upper | −36 / −6 dBFS | −120 to +24 dBFS; Lower must be below Upper |
| Curve | dB | dB, Amplitude |
| Attack / Release | 5 / 120 ms | 0 to 10,000 ms |
| Invert | Off | Reverse the mapped value |

dB distributes the response across the level range in decibels. Amplitude uses
linear signal level. Attack sets how fast the detector rises; Release sets how
fast it falls. Input shows the detected level in dBFS. Value shows the mapped
value from 0 to 1. Peak Input and Peak Value hold the highest readings for
each of those quantities. A dash means that a reading is unavailable.

In the Effects Lane and Instrument view, audio sources open Detector, Filter,
Mapping and Response beside the connection. The same strips are available in
the macOS preview. Envelope, LFO and Macro connections use the Source,
Destination and Amount controls.
The Source menu places None first, modulation sources next, and Tracks, Groups
and Returns last, with a divider between each section.

### Read the response graph

The Response graph uses an inset plot, subtle grid and a gray mapping curve.
Its horizontal scale follows Lower and Upper in dBFS; its vertical scale runs
from 0 to 1. Changing Curve or Invert updates the line. The accent dot shows the
detected input and mapped value during playback, with smooth visual motion.
The numeric readouts update immediately above the plot. The two peaks are
measured separately, so an inverted mapping can reach its highest value at a
quieter input. Starting or resuming playback, seeking, and changing the detector
or mapping settings start a new peak hold. Mapping places
Lower/Upper first, Attack/Release second, and Curve centered on the third row.
The **I** footer button lights when Invert is enabled.

Dragging Lower or Upper previews the scale during playback. Input and Value
continue to show the audio engine's measurements as it applies the new mapping.
When you select a different source, the graph waits for a reading from that
source. The detector keeps reporting levels when you bypass the modulation
connection.

## Sources and transport

Feedback routes are unavailable, including paths through groups or Returns.
Disabling a connection or setting Amount to zero does not make such a path valid.
Self-taps are unavailable. Rename and reorder preserve assignments. Copies retain
the original source track; deleting that source leaves an unavailable assignment
that contributes no modulation, even with Invert enabled. Undo restores it.

Playback and export use the same detector and mapping. Source and destination
effect delays are aligned. Starting or seeking prepares detector history before playback resumes. Loop playback keeps the detector's response continuous
across the boundary. Audio sidechains can drive shared effects and compatible
per-note controls; they cannot keep a released note alive.

## Bounced tracks

[Bounce](../editing/bounce.md) keeps downstream routing live and retains captured
audio for existing sends and sidechains. Keep the original track when its identity
is still used as a sidechain source. Captured routing stages are snapshots.
