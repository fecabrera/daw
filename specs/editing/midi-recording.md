# MIDI recording

## Track routing

R is transient UI routing state, outside project history. Multiple arms are
allowed. The fallback uses one primary selected MIDI track only when no valid
arm exists. Headers place R in a separate group after M/S on the same row. The
implicit fallback uses active text color and ordinary background. Explicit arming
uses the normal active button background.

## Transport and count-in

Record uses the shared transport surface and Lucide Circle icon. Count-in uses
the bundled Lucide Numbers SVG after metronome. Its toggle changes the persistent
app preference; Settings stores enabled state, duration (1/2/4 bars), input,
channel and recording offset. Record and Panic share app/native menu actions.

## Capture

A worker creates a durable base and journal before the output accepts Record.
Count-in uses saved tempo and signature and holds the recording origin. Starting
while playing skips count-in. Pre-start held keys do not enter capture. The output
acknowledges the actual start and authoritative stop/pause/seal/panic boundaries.
No route at the start boundary seals the empty take. Capture may extend beyond
the existing arrangement. Loop recording is rejected.

The callback publishes complete clock readings to the input broker without
waiting. The broker can use the last complete reading during publication.
It treats a full event queue as a fault and retains the accepted take prefix.

Timeline previews use the accepted take origin and the displayed playhead
for active destinations. Build the preview from the journal's routed notes.
Extend held notes to the current position and retain closed-note lengths. Bound the
display sample for dense takes. Preview updates leave project and history
state untouched.

Route removals close notes on that target; additions accept only later attacks.
Repeated pitches use physical tokens and FIFO releases. Sustain resolves to note
durations. All tracks use one origin. Convert integer project frames to 960-PPQ
notes with checked arithmetic and minimum one-tick duration. Bound a take to
60 minutes and one million canonical events/notes. Close held notes at the final
accepted frame. No synthetic note-on occurs when a target changes.

## Take placement

`Project::recorded_midi_take` constructs all assets and placements on a clone and
uses `Edit::OverwriteClips` once. Invalid targets, overflow or invalid patterns
reject the whole candidate. Each target has distinct note identities. Covered
clips follow the shared trim/split/remove placement rules. Empty takes are no-ops.

## Journal and publication

The storage worker writes a durable whole-take checkpoint before UI publication.
The UI verifies the base digest and records one history transition. Background
preparation follows the logical-first MIDI history contract. Failure retains
captured data for retry. No storage work runs on the input broker or audio thread.
Any journal error stops accepting later receipts, interrupts audio and retains
the accepted prefix. See [recovery](../projects/autosave-recovery.md).

## Native macOS presentation

Use the same shared MIDI and capture workers as egui. Keep native Settings
and transport controls bound to one count-in preference. Render the
shared note preview on the Timeline. Expose retry and recovery in Settings
and publish a whole take as one project edit. During an audio or mixed take,
losing window focus releases MIDI without ending the take.

## Deferred features

Loop overdub, punch, controller editing, MPE, MIDI files and clock sync remain
outside this slice. Native keyboard/latency acceptance remains a separate gate.
