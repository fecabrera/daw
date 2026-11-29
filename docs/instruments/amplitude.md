# Amplitude

Amplitude controls the level of a built-in instrument layer. It acts on each
voice before layer effects and layer gain/pan. The **Level** knob ranges from
0% to 100%. Double-click it to reset to 100%. Use layer Gain for changes above
unity.

## Shape notes with an Envelope

1. Add **Amplitude** from Processors and **Envelope** from Modulators.
2. Set Level to **0%** and the Envelope mode to **Per note**.
3. Open Amplitude's modulation controls with the secondary-color header dot.
4. Add a connection. Select the Envelope as Source and set Amount to **+100%**.
5. Set Attack, Decay, Sustain, and Release for the contour you want.

With matching settings, this gives each note the same shape as
[Amplitude Envelope](amplitude-envelope.md). Retrigger and Legato Envelopes
share their contour across voices.

## Set modulation amounts

Amount ranges from **−100% to +100%** and resets to zero. Amplitude multiplies
each source value by its Amount, adds the results to Level, and limits the
total to 0–100%. For example, at 40% Level, a +50% Amount and a source value of
0.6 give 70%. Negative Amount reverses the contribution. Bipolar LFOs can move
the gain in both directions.

Use the connection's power button to fade its contribution to zero. Turning
Amplitude off fades back to ordinary note gating. An Envelope can carry a
release after note-off. LFO and Macro can change the level during a note or an
existing release. A running One-shot sample can continue after note-off.

Removing Amplitude retains its settings and connections for re-addition.
Amplitude works on built-in sources in regular layers and beat subtracks.
Native plug-in instruments deliver mixed audio to the layer, outside this
per-note stage.

## Open an older project

Older Amplitude settings convert when you open a project. The new 100% limit
caps old boosts. Common Per note Envelope patches keep their contour. Patches
with other types of modulation can sound different because the contributions
now add together. Positive routes can raise a converted 0% Level. Saving writes
the updated instrument format.
