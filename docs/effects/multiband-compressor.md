# Multiband Compressor

Add **Multiband Compressor** from Dynamics. It divides stereo audio into adjacent
frequency ranges and compresses each range independently. It starts with three
bands, split at 200 Hz and 2 kHz.

Use **Multiband Compressor** to control dynamics in separate frequency ranges, with independent compression settings and band audition.

## Response graph and crossovers

### Adjust crossover frequencies

**Split** sets the boundaries between ranges. The lowest range extends to DC;
the highest extends to Nyquist. Boundaries cannot cross in SoundDesk. Scroll the
Split strip vertically when it contains more controls than fit.

The **Response** graph shows the live stereo output spectrum after Level and
Dry/Wet, including any band Solo audition. Vertical markers show the crossover
frequencies. Lines are gray until selected; the selected line uses the accent
color. Selecting a threshold line or handle clears the crossover highlight, and
selecting a crossover clears the threshold highlight. Drag a line left or right to change its crossover frequency; the
matching **Split** value follows the line. Boundaries retain at least a 1 Hz gap.
Hold Shift for fine adjustment. Release to apply the change; Escape or loss of
focus cancels it. In SoundDesk, one Undo restores the drag. The sound previews while
dragging through background audio preparation and can follow with a delay in
large projects. Standalone plugins use normal host parameter gestures. You can
also change the boundaries with **Split**.

### Adjust band thresholds

Each band has a horizontal **Threshold** line across its frequency range. Drag
it up to raise the threshold or down to lower it, within −60 to 0 dBFS. The
matching Threshold knob follows the draft value. Each line has an unnumbered
round handle. Select a handle or line to highlight that band in the accent color;
the other threshold lines stay gray. Shift, cancellation and Undo
work as for crossover lines. A threshold line shows the configured compression
threshold; the spectrum shows processed output.

### Read the live output spectrum

The graph uses the same resolution and smooth motion as Multiband EQ. It appears
after about 0.1 seconds of processed audio and updates about every 22 ms. At
48 kHz, analysis bins are about 11.72 Hz apart, so close bass tones can merge.
Unit power off clears the spectrum. Compact and collapsed units hide the graph.
Monitoring does not change the sound or add playback latency.

## Band curves and history

Use the small buttons to the left of the graph to choose a view. **A** shows the
general spectrum, crossover and threshold view. The numbered buttons form a
vertical group. Select a number to show that band's compressor curve, live input
history and gain-reduction meter. Click **A** or the selected number to return
to the general view. Changing views does not change the sound or Undo history.

The band curve works like the regular [Compressor](compressor.md): drag its round
handle left or right for Threshold and up or down for Ratio. Command/Ctrl locks
the drag to Ratio; Option/Alt locks it to Threshold. Shift makes fine adjustments.
Release to apply both values together; Escape or loss of focus cancels the drag.
SoundDesk previews changes through background preparation and records one Undo for
the drag. Plugins send the selected band's normal host parameter gestures.

The background shows four seconds of that band's input level and gain reduction,
with the newest point at the right edge. Capture continues in other views. Band
power off clears its graph readings; removing the selected band returns to **A**.
View selection is temporary and is not saved in the project or preset.

## Band controls

Each band has these controls:

| Control | Range | Default |
| --- | --- | --- |
| Threshold | −60–0 dBFS | −18 dBFS |
| Ratio | 1:1–20:1 | 4:1 |
| Attack | 0.1–200 ms | 10 ms |
| Release | 10–2000 ms | 100 ms |
| Knee | 0–24 dB | 6 dB |
| Makeup | Silence…+12 dB | 0 dB |
| Detection | Peak, RMS | Peak |

These controls follow [Compressor](compressor.md). Channels share gain reduction
to preserve stereo balance. Each band rail shows output level with the shared held
sample-peak marker. The level rises immediately and falls with the shared 300 ms
release, so waveform troughs do not make the rail flash. Click a rail to reset
only that band's held level peak. Holds
remain through pause and stop; unit power off clears them. The reduction
readout shows compression before Makeup. Click the reduction readout to reset
its held peak. Band power bypasses compression and Makeup, keeping the frequency
range audible.

## Solo

Click **S** to hear only that band's processed range. Multiple S buttons combine
their ranges. S also works when band power is off. Solo excludes the full-range
dry signal, including at 0% Dry/Wet. Solo is temporary: it does not change the
project, presets or undo history. Unit power off clears Solo. SoundDesk export ignores
it. Standalone hosts must declare offline rendering for export to ignore Solo;
real-time recording captures what you hear.

## Manage bands

Plus splits the widest range. Right-click anywhere in a band for **Enable band**
or **Disable band**, checked **Solo**, and **Remove band**. Removal merges its
range with a neighbor. At least one band remains in SoundDesk.
In SoundDesk (Native Preview), select a threshold or crossover in Response or
the point in a band's Curve and press Delete to remove its band. A crossover
belongs to the band on its left.
Drag a footer or unused band space to change its visual position. Its frequency
range, settings and connections stay with it. Escape cancels a drag.
In the macOS preview, you can also drag a numbered band view button. The
buttons and strips slide into the same order during either drag. Release to
apply the new order.

## Output and monitoring

**Out** has Level and Dry/Wet. The dry blend follows the crossover phase, which
avoids cancellation against the compressed ranges. Header power passes the
original input without output gain. Crossovers use a fixed 24 dB/oct slope.
There is no lookahead, automatic makeup or external sidechain.

## Modulation

The six continuous band controls and Out controls accept shared modulation from
the same instrument. Open the header's connection dot to add routes. Split and
Peak/RMS remain manual choices. In Destination, open a **Band N** submenu to
choose a band control. Out controls stay at the top level. Band submenus follow
the displayed strip order and retain their frequency-range numbers.

## Standalone plugin

This effect also has [standalone plugin previews](plugins.md), with up to 64 band
slots and horizontal scrolling. More bands use more CPU and memory.
