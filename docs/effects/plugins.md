# Effect plugins

The registered built-in effects have separate CLAP, VST3 and macOS AUv2 development previews. [Multiband Exciter](exciter.md) is currently available inside SoundDesk only. Each uses its portable SoundDesk processor. Host bypass, automation, and presets work independently for each instance. Plugin editors use the same control bodies as the built-in effects, including strip layout, labels, footers and meters.

## Products and controls

| Product | Unit slug | Controls |
| --- | --- | --- |
| [Drive](drive-plugin.md) | `drive` | Volume, Gain, Tone; Color Shape, Strength, Frequency |
| [Drive v2](drive-v2-plugin.md) | `drive-v2` | Clip mode, Drive Gain, Drive Tone; Color power, Shape, Strength, Frequency; Input Gain, Output Level, Dry/Wet |
| [Saturator](distortion-plugins.md) | `saturator` | Drive, Shape, Clip Mode, Level, Dry/Wet |
| [Bitcrusher](distortion-plugins.md) | `bitcrusher` | Drive, Resolution, Downsampling, Level, Dry/Wet |
| [Transient Shaper](transient-shaper.md) | `transient-shaper` | Attack, Pump, Sustain, Speed, Level, Dry/Wet, Clip Mode |
| [3-band EQ](equalizer.md) | `equalizer` | Low/Mid/High gain and power; Low/High frequency and Q |
| [Multiband EQ](multiband-eq.md) | `multiband-eq` | 64 band slots with power, mode, frequency, gain, Q; output Level |
| [Filter](filter.md) | `filter` | Shape, Frequency, Q, Level, Dry/Wet |
| [Auto-filter](auto-filter.md) | `auto-filter` | Filter controls, LFO power/wave, Hz/Note rate, Strength, Sync/Stereo Phase |
| [Multiband Compressor](multiband-compressor.md) | `multiband-compressor` | 64 adjacent band slots, crossover frequency, compression controls, temporary Solo, Level and Dry/Wet |
| [Compressor](compressor.md) | `compressor` | Threshold, Ratio, Curve, Detection, Attack, Release, Knee, Level, Dry/Wet |
| [Expander](expander.md) | `expander` | Threshold, Ratio, Curve, Detection, Attack, Release, Knee, Level, Dry/Wet |
| [OTT](ott.md) | `ott` | Crossovers; per-band power, Depth, Input, Output, Attack, Release; Detection, Level, Dry/Wet |
| [Limiter](limiter.md) | `limiter` | Input, Release, Lookahead, Ceiling, Peak/True Peak, L/R or M/S |
| [Direction Mixer](direction-mixer.md) | `direction-mixer` | L/R or M/S input, Direction, Spread |
| [Stereo Spread](stereo-spread.md) | `stereo-spread` | Lower/Upper Intensity and Frequency, Order |
| [Harmonic Lift](harmonic-lift.md) | `harmonic-lift` | Wet Input, Normal/HQ 2×; six branch Power/Frequency/Gain controls; Drive, Push, Limit Level, Level, Dry/Wet |
| [Plate Reverb](plate-reverb.md) | `plate-reverb` | Pre-delay, Decay, Tail, Color, Quality; Hi-Pass and Lo-Pass power, Frequency, Slope; Drive power, Mode, Drive, Tone; Level, Width, Dry/Wet |
| [Ambient Reverb](ambient-reverb.md) | `ambient-reverb` | Decay, Bloom, Modulation, Quality; Hi-Pass and Lo-Pass power, Frequency, Slope; Level, Width, Dry/Wet |
| [Shimmer Reverb](shimmer-reverb.md) | `shimmer-reverb` | Size, Time/Sync pre-delay, Vowel, two Pitch/Amount voices, Motion, Damping, Warm, Level, Dry/Wet |
| [Chorus](chorus.md) | `chorus` | Delay, Depth, Feedback, Voices, Hz/Note rate, Stereo Phase, Width, Level, Dry/Wet |
| [Loudness Meter](loudness-meter.md) | `loudness` | Target, TP quality, Clock, History metric, Hold/Resume, Reset; loudness, maxima, range, dynamics and output readings |

## Install or replace a plugin

[Build, package, and download instructions](../development/plugins.md) apply to all products. The packager accepts one slug, a comma-separated list, or `--units all`. Extract the downloaded ZIP and keep the included licenses beside the plugin. Close your host before replacing or removing it.

For AUv2, extract the `.component` bundle and copy it to
`~/Library/Audio/Plug-Ins/Components/` for your account, or
`/Library/Audio/Plug-Ins/Components/` for all accounts. Restart or rescan your host.
These AUv2 previews target Apple Silicon and declare macOS 12 or later.
Debug and release share identities: install one profile at a time. Close the host
before replacing a component. AU host scanning and custom-editor acceptance
remain development checks; these previews are not notarized releases.

## Use the editor and meters

Plugin editors retain their horizontal [output level meters and held peaks](output-meter.md). SoundDesk units use stereo meters in the gaps between units. Limiter shows reduction on its left strip and output level on its right strip. Compressor and Expander show their live Curve with a vertical gain-reduction meter, and OTT shows signed band gain changes. Click a held reading to reset it. Reset does not change audio or saved parameters. Right-click the background to choose Dark, Light, or Silver; Deep Orange is the default accent.

Multiband EQ and Multiband Compressor have temporary S buttons for band audition. Solo is excluded from presets and automation. Offline mode in AUv2/VST3 and the CLAP render extension suppress Solo; a host that records in real time captures the audition output.

Multiband EQ starts with one band. Click Plus to add bands, up to 64. Use the band power control to bypass it; right-click its footer to remove it. Scroll horizontally when needed. Automation IDs stay fixed. Presets restore enabled or changed bands; a bypassed band keeps its settings.

## Host transport and delay

Auto-filter and Chorus use the host's tempo and sample position. Their clock starts locally at 120 BPM. Stopped transport and missing updates keep the last valid tempo and advance a local position; playback resumes phase alignment with the host. Negative host positions start at frame zero. Hz mode keeps its frequency; Note mode follows tempo. The editors show the active rate control. Bar labels use four beats per bar. CLAP tempo changes follow block snapshots and transport events; continuous tempo ramps within a block are not applied.

Limiter reports rate-dependent processing latency, Saturator reports 32 frames, and Harmonic Lift reports 49 frames. Other plugins report zero latency. Leave host delay compensation enabled.

Shimmer Reverb follows host tempo for synced pre-delay and retains its last valid
tempo when updates stop. Its musical delay is capped at eight seconds. It reports
zero alignment latency and a conservative 120-second tail budget.

## Supported hosts and formats

These previews accept stereo planar 32-bit floating-point audio at 44.1, 48, 88.2, 96, 176.4, and 192 kHz. They do not include MIDI, sidechain inputs, SoundDesk modulation routes, or SoundDesk project data. Use the AUv2 export in Logic Pro. AUv2 accepts blocks up to 65536 frames. VST3 meter delivery requires a processor/controller connection.

macOS bundles use ad-hoc signing without notarization. Windows/Linux builds are unsigned. Native editor attachment, external hosts, accessibility, and clean-machine release acceptance still need platform checks.
