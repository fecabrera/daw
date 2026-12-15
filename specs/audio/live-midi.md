# Live MIDI input

## Device ownership and callback input

The desktop adapter owns `midir` device discovery and connections. Engine,
project and CLI remain independent of MIDI devices. Preferences store one device
identity, an optional channel filter and a recording offset bounded to ±200 ms.
Ambiguous identities are rejected. If a connection attempt confirms that the
currently selected identity is absent, show the existing error dialog and
persist the MIDI input as Off. Ambiguous identities and other backend errors
retain the selection. Ignore absence reports for a superseded selection.
Reconnection requires an explicit selection.

Entering the MIDI settings page, including reopening Settings on that page,
requests enumeration on the broker. **Refresh devices** requests the same scan.
The broker continues periodic discovery and handles disconnections as usual.

The native callback validates supported three-byte channel messages and pushes
fixed packets into an 8192-entry ring. It performs no allocation, file I/O or
locking. Monotonic arrival timestamps and one sequence counter order input and
control changes. A broker processes physical key ownership, FIFO repeated pitches,
sustain and panic independently of painting. Physical releases after panic cannot
release a newer press. CC120/123 release sounding notes.

## Event timing and track routing

Attach the input broker only after the current complete project renderer is
published. The startup renderer has no tracks. Wait for its replacement so
initial route commands reach the full project. Retain the unique MIDI producer
and retry if the broker queue is full. Discard a pending producer when its output
is replaced.

The broker retains its 1 ms poll while a device is connected or a take is
active. With neither active, commands, emergency requests and writer status
wake it before the next device enumeration or output health deadline. The
writer waits between takes when there are no capture receipts or terminal
requests to process. It retains its capture cadence during a take. Send audio
actions before notifying the UI. An idle relay wakes the root after MIDI
results are queued, so GUI locking stays outside the live input broker.

The output sender maps arrival time to the project-rate output clock through a
bounded atomic snapshot read. Future scheduling is capped at 20 ms. Capture uses
mapped project frames, the configured offset and monotonic clamping; monitoring
uses the immediate scheduled boundary. The receiver clamps capture to the take
origin. Hardware latency is not inferred. The audio callback consumes bounded
Copy commands and publishes fixed receipts through a 32768-entry ring. Overflow
sets an independent atomic panic epoch; release does not depend on queue space. Route changes survive panic epochs in queue order; stale note and capture commands do not. A focus change must release voices without clearing selected/armed input targets.

Resolve valid R-enabled MIDI tracks in project order. If none exist, use the
primary selected MIDI track. Selection of other track kinds yields no target.
Each MIDI track prepares 64 live voice slots on a worker. Live and scheduled
voices share the saved instrument processing root, layer/Main effects and buses.
Stopped monitoring advances a separate clock without moving the playhead. After a stopped or paused seek, clear reconstructed arrangement voices, effect tails and alignment buffers on the worker before live monitoring. Preserve the cache snapshots. Play after such a seek reconstructs exact playback history; an ordinary pause/resume retains its active history.
Transport-cache snapshots omit live reserves. The output worker must recreate these reserves after replacing its renderer with a restored snapshot, then reconcile memory admission before publication. Offline export does not allocate live reserves. Voice stealing is bounded and
old token releases cannot release a replacement. Panic forces a 5 ms release.

## Voice and Sampler preparation

An idle live route on a paused track keeps its scheduled provider history
frozen. Process the buses and effects with silent instrument input and the
last published provider values. When retargeting a prepared voice, keep an idle
voice asleep if the new controls have no release to process. This prevents an
edit from briefly enabling monitoring and passing buffered arrangement audio
to Master. Live input on another track does not thaw the scheduled provider
history. A live-owned shared Release survives an arrangement clip
edge that introduces no scheduled gate.

Sampler preparation unions requested live pitches with saved pitches on workers.
A target without every required exact enabled-layer pitch suppresses that attack;
no pitch transform runs in the callback and held attacks are not replayed late.
Compatible renderer updates preserve held voices and stable target identities.

## Native verification

Physical keyboard timing, audible latency, device loss and native Windows/Linux
behavior require platform checks. Synthetic checks do not establish these results.

The SwiftUI macOS preview and egui use the same device adapter, MIDI broker,
and recording storage worker in `daw-recording`. The native playback worker
attaches the sender after the complete plan is published. The native settings
adapter returns each input change to its requester and resets a missing
selection to Off. Device and channel preferences affect monitoring and capture.
The recording offset changes capture timestamps.

The native controls edit each MIDI track's saved input channel and monitor mode.
Use the shared MIDI options edit and project history. The device channel filter
applies before the track filter. Auto follows the armed or selected target.
On can open stopped monitoring without a recording target. Off suppresses
monitoring and keeps the track eligible for a take. Disabling monitoring or
changing the channel releases the affected track's held live notes on
renderer publication. Other tracks and scheduled notes retain their state.
