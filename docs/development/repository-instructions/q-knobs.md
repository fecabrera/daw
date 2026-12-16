# Q knobs

Use Auto-filter's shared Q knob for the resonance controls in Auto-filter
and Filter, the low and high Q controls in 3-band EQ, and each Multiband EQ
band. Use `KnobSpec::resonance` in egui and
`TimelineEffectKnobSpec.resonance` in Native Preview.

- Use the logarithmic range from 0.1 to 10, with Q 1 at the center.
- Show two decimal places in the value label and mark the reset position
  of Q 1/√2. The accent starts at the minimum and ends at the current value.
- Use 24 arrow-key steps to double or halve Q. Pointer edits retain
  fractional values. Double-click restores the default.
- Q modulation amounts keep signed Q units and a neutral zero. Their
  controls mirror the logarithmic scale around zero and apply the same
  keyboard ratio to the underlying Q.

## Before and after

The captures render the production controls from baseline `dd7ed2f5` and
the updated version. Each row uses the same saved value in both apps.

![Before and after in egui and Native Preview for Auto-filter, Filter, both 3-band EQ Q knobs, Multiband EQ, and signed Q modulation](../../assets/screenshots/q-knobs/comparison.png)
