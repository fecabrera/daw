# Amplitude Envelope

See the [user guide](../../docs/instruments/amplitude-envelope.md).

## Model and processing

Amplitude Envelope uses the existing Amplitude slot on a regular MIDI layer.
Its optional private `EnvelopeSettings` payload selects the variant. The
payload reuses the existing five-stage lifecycle from Idle through Release
and the current `Envelope` DSP. The level in the shared Amplitude stage is
fixed at unity in this variant. The existing plain Amplitude variant still
accepts additive Level modulation. This variant accepts the nine existing typed
Envelope inputs and has no public modulation source address.

Save all instruments at revision 7, including retained contours. Revision 6
introduced the private contour. Preserve existing constructors and convert
older routed patches through the [instrument reader](midi-patterns.md#envelope-components). Reject an active private contour with
a hosted source, and reject private contours on beat subtracks. Keep routing,
source checks, component order, transfers, copy identities, Undo, and
retained removal on the existing layer transaction.

Prepare one contour per voice and layer. Use the existing note, duration,
release, reset, and analytical reconstruction paths. Evaluate public
providers first and feed the resolved inputs to the private contour once per
sample. Use its unipolar value as the factor in the Amplitude gain stage
before summing voices and running the layer effects. The existing power ramp
blends back to the note gate, or to unity during a running one-shot. A
bypassed contour can continue on a held note. Retire private release after
the bypass fade so a later enable cannot revive that voice. Prepare clock
history for active inputs on the existing worker. Bounce and stem export
include private releases under the same bound as standalone Envelopes. A
plain Amplitude at Level 0 with one enabled +1 Per note Envelope route uses
the same gain samples with matched settings, inputs and note events.

## Controls

Reuse the existing Envelope body and the Amplitude shell. Draw Shape,
Timing, Attack, Decay, Sustain, and Release in that order. The Time / Note
selector sits at the top of Timing. Use the existing Envelope defaults
and preview gesture. There is no Mode control because the contour belongs to
each note. Use the shared modulation drawer, parameter markers, output
meter, and prepared envelope telemetry.

The CLI catalog accepts `amplitude-envelope` through
`instrument.component.add`. The component uses the existing Amplitude
slot ID and exposes the private contour controls through `unit.parameter`.
Adding either Amplitude variant replaces the other in place and uses the
new variant's defaults. The normal instrument edit makes the replacement
one Undo step and preserves the layer's component order.
