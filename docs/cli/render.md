# Export a project

## Export the full mix

```sh
daw-cli --project examples/demo project.export.mix --output mix.wav
daw-cli --project examples/demo project.export.mix --output mix.wav --codec float32 --overwrite
daw-cli --project examples/demo project.export.mix --output mix.mp3 --bitrate 320
daw-cli --project examples/demo project.export.mix --output mix.aac --bitrate 192
```

`--project` and `--output` are required. Choose your own output path. Export uses the saved project mix, including track, group and Master processing. It does not save project changes.

| Option | Values and default |
| --- | --- |
| `--format` | `wav`, `mp3`, `aac`. Inferred from the output extension; otherwise WAV. Known extensions must match the format. |
| `--codec` | WAV only: `pcm16`, `pcm24` (default), `float32`. |
| `--bitrate` | MP3 or AAC only: `128`, `192` (default), `256`, `320` kbps. |
| `--overwrite` | Permit replacement of an existing destination after successful export. Omit to retain an existing file. |

Opus is available for import only; `.opus` and `.ogg` are unsupported output extensions.

All formats export stereo. WAV uses the project rate. MP3 and AAC convert project rates above 48 kHz to 48 kHz. AAC output uses AAC-LC and the `.aac` extension. The `.m4a` and `.mp4` container extensions are available for import only. Use WAV for sample-aligned delivery. Integer WAV, MP3 and AAC clamp and report clipping. Float32 WAV preserves headroom without a clipping warning. Missing or shortened sources can produce separate warnings.

## Export a bounded range

```sh
daw-cli --project MyProject project.export.range \
  --start-frame 0 --end-frame 48000 --output excerpt.wav
```

Use project frames. The start is inclusive and the end is exclusive.
Choose a positive interval within the arrangement and an unused output
path. The command infers the format from the extension, uses its default
encoding options, and writes exactly the requested interval without an added tail.

## Export track and group stems

```sh
daw-cli --project MyProject project.export.stems \
  --track "name:Lead" --track "name:Drum group" --output-dir delivery-stems
```

Use the exact track or group names, or `id:UUID`. Choose a destination
directory that does not exist. SoundDesk uses frame zero and a common end
based on the selected material and calculated tails. The stereo Float32
WAV files use the project sample rate and track IDs for filenames. They
contain isolated post-fader captures. Use the mix command for a combined
delivery with the project mix and Master processing.

This command delivers files. See [Bounce](../editing/bounce.md) to create
rendered tracks in the project or [Stem separation](../audio/stem-separation.md)
to split a recording by instrument with a model.

## Warnings and failures

An empty project, invalid media or processing error returns exit code 1. Incompatible format options return exit code 2. Export protects source files and the project manifest. Failure leaves an existing destination intact. Without `--overwrite`, this also protects a file created by another export while this export is running. If the destination cannot safely publish a new file without replacement, export fails. Warnings do not fail a completed export.

Mix, range and stem exports use strict hosted-plugin rendering by default.
Only `project.export.mix` offers [`--allow-missing-plugins`](plugins.md#render-a-project-with-plugins).

See [Project export](../projects/README.md#export) for desktop export controls.

[CLI commands](README.md)
