# Projects and export

Projects store the arrangement, instruments, effects, and settings. Normal imports reference external audio files. Keep those recordings available when sharing or moving a project. Included recordings, when present, travel inside the project folder. Use source collection to include external recordings.

Go to [Save or Save As](#save-and-open), [Browse sources](#browse-sources), [Collect sources](#collect-project-sources), [Clean up sources](#clean-up-sources),
[Autosave and recovery](recovery.md), or [Export](#export).

## Save and open

### Choose a folder and name

For First Save and Save As, enter a project name and click **Save** to choose a parent folder. Click **Cancel** to dismiss the naming dialog. The Save Project and Unsaved Changes windows use the system title bar. Close either window to cancel the prompt. First Save and Save As create a new named project folder. Regular Save uses the current location. It writes the project state from when you pressed Save in the background. The workspace stays visible and editable, and the status bar shows Saving project. Changes made during the write remain marked as unsaved; save again to include them. File menu actions are unavailable until the write finishes. Save As keeps external recordings as references and copies already-included recordings into the new project. It also copies project-owned sources retained only by Undo/Redo. Generated [stems](../audio/stem-separation.md) are copied into the new project folder, including temporary stems created before the first save.

Use a portable project folder name. Windows device names such as `COM¹` and
`LPT³`, including forms with extensions, are rejected on every platform. This
does not rename imported recordings.

Saving through a project-folder alias retains external source locations. External references use relative paths when safe and absolute paths when needed. Save keeps an external reference absolute if making it relative would require parent-folder traversal. Existing relative references remain readable.

### Reopen a recent project

Choose **File > Open recent**, then select a project. The list holds up to five projects. Opening a project, saving it for the first time, or creating a copy with **Save As** puts that project at the top. Each app remembers its own list across restarts. If a project has moved, use **File > Open…** to choose its new location.

On macOS, Control-click the running app’s Dock icon and select a project from
**Open recent**. On Windows, choose **Open recent** from the SoundDesk taskbar
Jump List to open the project chooser. On Linux, choose the same action from
the SoundDesk launcher menu on desktops that support launcher actions.

### Leave a project with unsaved changes

When leaving a modified project, choose the highlighted **Save** button, **Discard**, or **Cancel**. A cancelled or failed operation retains the current project. Missing recordings remain visible and play as silence. Files that became shorter supply silence for unavailable sections.

### Resolve save failures

If Save As fails because an included recording or generated stem is missing, restore that file and retry the same project name and location. A failed Save As removes its empty new project folders and retains unrelated contents.

Saving fails if a directory occupies the `project.json` destination. The directory and its contents remain intact. Move that directory out of the project folder or choose another save location, then retry.

### Find recovery and recording settings

See [Autosave and recovery](recovery.md) for private checkpoints and interrupted
recording takes. Choose the input and channel under **Settings > MIDI**.
Set recording offset and count-in under **Settings > Recording**. The Numbers
transport button toggles that count-in preference.

### Compare how save commands handle media

| Command | Project location | Media outcome |
| --- | --- | --- |
| **Save** | Writes the captured project state to the current project folder. | Keeps included files and external references. |
| **Save As** | Creates a new named project folder. | Copies included recordings, generated stems and project-owned sources retained by Undo/Redo. Keeps external references. |
| **Collect sources** | Saves the current project in its existing folder. | Copies complete originals for external sources and updates their references after verification. |

## Background audio preparation

### Open a project and monitor preparation

Opening a project shows the editor after its saved data is checked. Audio loads and prepares in the background. Waveforms appear as original audio becomes available. Play stays unavailable until the required audio is ready; opening does not start playback automatically.

The status bar shows preparation progress, Cancel, and Retry. You can browse the project and edit MIDI while preparation runs. Cancel pauses audio preparation and keeps your edits. A preparation error leaves the project visible so you can retry, save, or undo edits. Missing recordings retain their usual warnings and silent playback.

### Edit, save or export during preparation

MIDI edits that need new sample pitches stay visible while existing playback uses the previous prepared version. The updated version takes over when its audio is ready. Ordinary Save includes the visible MIDI edits without waiting for audio. First Save, Save As, importing, project processing settings, and both Project source commands require completed audio preparation. Export prepares the exact state captured when you request it.

### Audio caches and import limits

The app saves disposable audio caches outside project folders. These speed up reopening and repeated pitch edits. They do not replace recordings and are not included by **Collect sources**. Moving or deleting the cache causes recalculation. Keep the original or collected recordings available. A first uncached pitch can still take time, especially with a long Sampler region.

Sample-rate conversion rejects extreme floating-point sample magnitudes above 1e12 (240 dBFS). Ordinary audio headroom is preserved. An import error retains the current project and playback.

## Browse sources

Click the folder icon after Chords or choose **View > Sources** in Timeline,
Instrument, or Mixer. Open the **Audio**, **MIDI**, or **Beats** folder to see
its sources. The list includes unused entries and references to
missing audio files, and updates as sources change.

Click a source to select it. Shift-click to add or remove sources from the
selection. In Timeline, drag a source onto a compatible track to create a
clip that uses the full source. Drag a selected row to place the selection
in order on one track. Audio goes on audio tracks, MIDI on MIDI tracks, and
beat patterns on the beat track that owns them. Hold Shift while dragging
to bypass snapping. Drop audio or MIDI below the last track to create a
matching track. The Timeline shows the clip preview before you release.
Each drop is one undo step.

<a id="collect-project-sources"></a>

## Collect sources

### Start collection

Collect sources before sharing or moving a project:

1. Save the project first if it has no project folder yet.
2. Choose **File > Project > Collect sources**.
3. Watch the status bar for checking, copying and saving progress. Collection starts immediately and also saves current changes, without a confirmation prompt.
4. Wait for **Project sources collected and saved** in the status bar. Any warnings appear there too. A dialog opens only if an error occurs. Restore missing or changed originals before retrying.

### Check what collection copies

Collection copies complete original WAV, MP3, AAC and Opus files without trimming, resampling or re-encoding. It includes unused assets, Sampler/Granulizer inputs and sources retained by the active Undo/Redo history. Original files stay unchanged. Undo/Redo history itself is not stored in the project.

Temporary copies need additional space; free space is not measured. When no new copies are needed, collection still saves the project.

Editing and file actions remain blocked while collection runs. They become available again automatically after completion or cancellation. Playback can continue from prepared audio. Use **Cancel** in the status bar to stop collection before saving. After saving succeeds, cancellation does not undo collection; the status bar shows completion and any warnings. Errors stay in a dialog until you close it.

Use an app version with source-collection support for collected projects. Saving with older versions can lose the information about included media and leave Save As dependent on the old folder.

### Move the folder or recover from failure

Move the whole project folder, including `assets/` and `stems/`, rather than only `project.json`. Later imports stay external until you collect again. Regular Save does not collect them automatically. Save As copies media already included in the project and protects sources retained only by the active Undo/Redo history.

A failure before saving retains the previous project and playback. If the report says sources were saved but active state was retained, close the report and reopen the saved destination. If commit could not be confirmed, keep all destination files and the candidate manifest named in the report. Recovery is not automatic. If cleanup reports retained files, those copies stay in place because the app cannot verify that it created them. Collection does not remove unused media or crash leftovers.

Collection also saves the current Timeline track size, zoom, scroll positions,
and whether arrangement lanes are expanded.

For headless collection, save and close the desktop project, then use the [collect-sources CLI command](../cli/collect-sources.md). It collects saved assets without desktop Undo/Redo history.

Merged audio clips still depend on their original recordings, including the
sections hidden inside the merged clip. Collect sources before sharing a project
that contains [merged audio](../views/timeline.md#merge-audio-clips).

## Clean up sources

If you opened a [recovered project](recovery.md#recover-or-discard-a-project), use **Save As** before running cleanup.

Choose **File > Project > Clean up sources** to remove unused source entries from the open project. The command starts immediately. The status bar shows progress and the result. Use **Cancel** in the status bar while cleanup runs. A dialog opens only if an error occurs.

Cleanup keeps sources used by clips, instruments, and the clip clipboard. It also keeps rendered source families needed for playback and sources with temporary owners. Undo and Redo can still restore an earlier source entry. Audio playback can continue during cleanup.

Use **Save** to write the cleaned source list. All recording files stay in place. To make a smaller project copy, save, close, and reopen the project to end the editing session. Clean up and save again if needed, then use **Save As**. The new folder includes the files required by the remaining project-owned sources. External recordings still use their existing locations.

## Project Settings

Use File > Project > Settings to change the name, processing rate, output bit depth, buffer size, or [time-stretch engine](../audio/time-stretch.md). Apply accepts valid changes; Cancel or Escape discards the draft.

Each project saves its own audio quality. Processing rates are 44.1, 48, 88.2, 96, 176.4, and 192 kHz; the initial default is 48 kHz. Output bit depth selects an integer or float device-stream format; the initial default is 32-bit float. Buffer sizes are powers of two from 32 to 4096 samples; the default is 512. Smaller buffers can reduce response time but need more frequent processing. Displayed buffer duration is not a measured end-to-end output latency.

Audio settings changes prepare the required audio before replacing the session. Success stops playback so you can restart it with the new settings. Failure or cancellation retains the previous project and playback.

## Application Settings

Open Settings from the app-name menu on macOS or File on Windows/Linux. Use Command+, on macOS or Ctrl+, on Windows/Linux.

Settings opens in a separate window with the system titlebar. Use the titlebar
close button or **Close** in the footer. Press Escape to close a dropdown first.
The **Titlebar** preference controls the main SoundDesk window. Main-window editing
stays blocked while Settings is open. If the system window cannot open, Settings
opens inside the main window.

Choose a group in the left sidebar. The right panel shows only that group’s settings. The selected group is remembered during the app session; switching groups does not change preferences or modify the project.

Settings groups controls by task:

- **Appearance**: titlebar style where supported, theme, and accent color.
- **Playback**: input/output devices, audio quality defaults, and seek cache profile.
- **Time stretch**: the default engine for new projects.
- **MIDI**: note splitting, input device, and input channel.
- **Recording**: count-in, recording offset, Panic, and retained-take retry.
- **Stem Separation**: local model selection and validation.
- **Plugins**: default and additional VST3/CLAP folders, scan/rescan, retry/cancel, and scan status.
- **Updates**: check for new versions and choose whether SoundDesk downloads updates automatically.

Changes apply on this computer and are retained across restarts. Close retains your choices. These preferences are separate from Project Settings.

### Update SoundDesk

1. Open **Settings > Updates** and choose **Check for updates**.
2. If a newer release is available, choose **Download and install** to install it as soon as it is ready. Use the normal save prompt if you have unsaved changes.
3. To stage the update and continue working, choose **Download only** instead. Choose **Install and restart** beside **Update ready** when you want to apply it.

Enable **Automatically update SoundDesk** to check at launch, download the matching package, and install it at the next normal quit. The next launch uses the new version. SoundDesk keeps the native and egui editions on their own release packages.

Flatpak finishes installation in the system installer. After **Download only**, choose **Open update package** to continue. This also applies when SoundDesk runs from a read-only location or an unpackaged build.

### Choose a theme and accent

Choose **Dark**, **Light**, **Silver**, **Midnight**, or **Graphite** under **Appearance > Theme**. Light uses near-white backgrounds and white panels, with darker grey for buttons, knobs, unit headers, and separators. Text fields and meter backgrounds use a cool grey. Silver uses pale grey panels, a slightly darker workspace, and neutral grey dividers. Midnight uses charcoal with a subtle cool tint. Graphite pairs charcoal panels with a darker workspace. All themes keep your selected accent and clip colors.

Choose an **Accent color** by clicking its swatch in **Settings > Appearance**.
The ring marks the current choice. Hover over a swatch to see its name.
Lime is first and is the default. Previously saved accents stay active until
you choose a new one.

### Edit a theme file

To edit a theme while the app is running:

1. Open **Settings > Appearance** and click the **Open folder** icon. Use the adjacent square-text icon to copy the folder path.
2. Edit a JSON file in the folder, or save a copy of a [stock theme template](../../crates/theme/assets/) there. Change its `colors` using six-digit hex values such as `"#0D1117"`. Keep the stock `id`, `name`, and `base` to override the existing menu item. Silver starts from Light and applies its own colors on top. An existing file with ID `user.midnight` overrides the built-in Midnight theme.
3. Save the file and click the **Refresh themes** icon beside the Theme dropdown. The running app updates the active theme. If a file has a problem, see **Theme file issues** in Appearance.

Set `button_background` inside `colors` to change the idle button fill. The stock values are `#2B2B2B` for Dark, `#F0F0F0` for Light, `#E5E5E5` for Silver, `#2B2C2E` for Midnight, and `#3B3B3B` for Graphite.

To add a theme, save a copy with its own name and an ID such as `user.blue-room`, then refresh the list and select it. To restore a stock theme, remove its override file and refresh the list. Appearance displays the actual folder, which is normally `~/Library/Application Support/DAW/themes` on macOS, `%LOCALAPPDATA%\DAW\themes` on Windows, and `$XDG_CONFIG_HOME/daw/themes` on Linux (usually `~/.config/daw/themes`).

### Customize piano keys and octave labels

Set any of these entries in the theme file's `colors` object.

- An override for a stock theme keeps that theme's default for each color you
  omit. Silver takes omitted key colors from the current Light theme and keeps
  its own default octave label color. To change Silver's label color, edit the
  Silver file.
- A custom theme takes omitted colors from the built-in version of the stock
  theme you chose as its base.

| What to change | Idle color | Pressed color |
| --- | --- | --- |
| White keys | `piano_white_key` | `piano_white_key_pressed` |
| Black keys | `piano_black_key` | `piano_black_key_pressed` |

Set `piano_key_label` to change the octave label color on each C key. For
example, add `"piano_key_label": "#252525"` inside `colors` for a dark label.
Save the file and click **Refresh themes** to see the change.

Keys outside the active scale use dimmed colors and shade toward mid-gray
when pressed. The octave label color still applies to those keys.

### Main window titlebar

In the cross-platform app, **Appearance > Titlebar > Custom** places the transport toolbar after the project title and a divider. In narrow windows, open **Zoom and fit controls** from the ellipsis. On Windows and Linux, **Native** keeps the system titlebar and puts the application menu and transport controls on one row below it. Native is the default on Windows.

On Linux, **Appearance > Titlebar > Custom** combines the menu and project title with GTK window buttons. The window buttons match the SoundDesk theme and follow your desktop's button order. **Native** uses the regular titlebar above the app toolbar. New preferences select Custom. The app keeps saved choices. Both modes work with the standard launcher. See [Linux setup](../development/linux.md) for prerequisites and remaining platform limits.

## Audio devices

The main **Settings** window exposes **Output device** and **Input device** under **Playback**. Select an output device and, if needed, save an input-device choice. **ALSA default** on Linux uses the ALSA default device when the next stream opens. It can differ from the desktop audio output. Select **pipewire** or **pulse** when available to use the desktop audio service. On macOS and Windows, **System default** uses the operating system's default device. Opening **Playback** refreshes both lists. Use **Refresh devices** to scan again. An unavailable saved device is marked in the list. Output selection tests the replacement before saving it. Failure keeps the previous device and shows an error in Settings; success stops playback and keeps the playhead. Input selection saves immediately without interrupting playback.

Audio tracks record from the selected input when armed. See
[audio recording](../editing/audio-recording.md) for routing and input meters.
[Software input monitoring](../roadmap.md#4-capture-audio) is planned.

The output device must support the project's output bit depth. If playback reports an unsupported format, choose another output bit depth in Project Settings or another device in Settings. Device output uses sample-rate conversion when needed and can adapt the hardware buffer size. These adaptations do not rewrite project quality. The driver may mix or convert the stream to a different physical hardware format. Internal processing remains floating point, and export encoding remains separate.

### Audio quality defaults

In **Settings → Playback**, find **Audio quality defaults** below the divider. Set the sample rate, output bit depth and buffer size for new projects. Initial values are **48 kHz, 32-bit float and 512 samples**. Apply saves the defaults. Cancel, Escape on the Playback page, or closing Settings discards unsaved changes. Escape closes an open dropdown first. Applying defaults leaves the current project and playback unchanged. You can set defaults without a connected audio device.

New blank projects copy these values. Opened projects use their saved **Project Settings**, including output bit depth. To change the current project, use **File > Project > Settings**. Older projects without a saved output format use 32-bit float; older projects without a buffer value use 512 samples. Application defaults do not replace saved project values.

### Default time-stretch engine

Under **Time stretch > Default engine**, choose **Rubber Band** (the
initial default) or **Integrated (experimental)**. The choice is retained across
app restarts and is copied into new blank projects, including the blank project
shown after Close Project. It does not change the current project or playback.
Use **File > Project > Settings > Time stretch engine** to change an existing project.

Advice below these controls uses the same smaller grey text as separation model information.

## Seek mode

Open **Settings → Playback → Seek mode**. **Fast** is the default when you
start Play from a selected position or jump while playback is running. Audio
clips play from the destination offset. Pressing Play also starts MIDI notes
that are already held at that position, including inside a clip repeat.
During a jump while playing, MIDI waits for the next note start. Beat hits
start at their next onset in both cases. Reverb and delay tails from before
the destination clear. Pausing and resuming at the same position continues
the sound in progress.

Choose **Exact** to reconstruct the sound at the destination, including held
notes and effect tails. Seeks can take longer when the destination is far from a
cached position. The setting applies on this computer.

Fast also keeps held notes and remaining effect tails during compatible
effect additions and removals. See [effect changes during
playback](../editing/units.md#effect-changes-during-playback).

## Seek cache profiles

Open application **Settings** and choose **Playback > Seek cache** to control background preparation for exact reconstruction. The choice applies on this computer and is retained across restarts. **Balanced** is the default. It is separate from Project Settings and is not saved in the project.

| Profile | Checkpoint memory limit | Background behavior and tradeoff |
| --- | --- | --- |
| Light | 32 MiB | Builds while stopped or paused, with a longer wait after editing. Lower background load; seeks during playback can need more preparation. |
| Balanced | 128 MiB | Builds in small slices, including during playback. Moderate background load and seek coverage. |
| Responsive | 256 MiB | Starts sooner after editing and spends more time building coverage. Higher CPU and memory use; more checkpoints can remain available. |

All profiles preserve exact processing history. Balanced and Responsive can prepare two tracks at a time. Light prepares tracks in sequence to reduce background load. Small workloads and computers with limited processing or memory capacity use sequential preparation automatically. Playback changes and explicit seeks take priority over optional caching. Cache building waits while a pointer gesture is active and yields briefly when callback timing shows playback pressure. Complex projects can use fewer checkpoints to stay within processing-state limits. Working renderer state uses additional memory beyond the checkpoint limit.

Changing profile keeps valid checkpoints where possible and does not stop playback or add an undo step. A smaller profile can discard checkpoints; a larger profile may need more preparation to build denser coverage. A first or distant seek can still take time, especially just after an edit. Use Light to reduce background load, or Responsive when frequent seeks matter and the computer has spare capacity. Parallel preparation helps most when several tracks have substantial processing. One expensive track or a heavy Master chain can limit the benefit.

The app prepares exact seek history in the background before playback and between requests. A first or distant seek can still take time if that preparation is incomplete. Current playback continues until the requested position is ready; the app does not substitute approximate effect or modulation history.

## Split MIDI notes

Open application Settings and choose **MIDI > Split MIDI notes**. Split into two is the default. A MIDI note that crosses the playhead becomes two notes. Preserve first keeps that note on the clip before the playhead and does not continue it on the new clip. The choice applies on this computer and is kept across restarts. It is not saved in the project. Audio clips are unaffected.

## Memory and large projects

### Inspect audio preparation memory

Audio preparation uses a shared 2 GiB budget for decoded samples and working buffers. Long files, high processing rates, and stretched copies need more space. If preparation exceeds the budget, shorten the source, use a lower processing rate, or close an unused project and try again. A failed import or settings change retains the current project and playback. This budget is not a limit on track count or total application memory.

Choose **Details** beside the processing-rate and buffer-size label in the status bar to inspect memory estimates and budgets. Undo history and seek checkpoints have separate limits. When audio memory is nearly full, starting a background operation can remove older undo/redo steps without a notification. The current project stays intact.

### Handle playback limits and repeated imports

Playback preparation also limits retained processing state to an estimated 512 MiB. If it reports that this limit is exceeded, current playback continues. Reduce instrument voices or effects, or retry after pending work finishes. These estimates exclude some system, graphics and temporary memory.

Repeated imports of the same unchanged file can share audio storage. They remain separate assets and clips. If a file changes while it is being prepared, retry the operation after the file has finished saving.

## Export

### Choose a range and format

#### Set the start and end

In **Export audio**, drag the bar or beat digits in **Start** and **End** to
adjust the range. The dialog starts with the enabled loop, otherwise the active
time selection or the span of the selected clips, otherwise the full project.
The range applies to the mix. Set **Channels** to **Stereo** or **Mono**.
Mono averages the left and right channels into one output channel.
**Sample rate** remembers the last rate you chose and confirmed during this
app session. Without a compatible choice, it uses the project rate or 48 kHz
if the format cannot use the project rate. WAV offers 44.1, 48, 88.2, 96,
176.4, and 192 kHz. MP3 and AAC offer 44.1 and 48 kHz. The export status
reports the file's channel layout and sample rate.

#### Choose a codec and quality

WAV supports PCM16, PCM24, and float32, with PCM24 as the default.
MP3 supports 128, 192, 256, and 320 kbps, with 192 kbps as the default.

AAC exports AAC-LC in an ADTS `.aac` file. Choose a target bitrate of 128,
192, 256, or 320 kbps; the default is 192 kbps. Frame sizes vary with the audio.
AAC export uses the bundled encoder.
It does not require FFmpeg. M4A/MP4 export is unavailable.

ADTS does not store the original sample count or gapless trim information. AAC
exports include codec priming and a padded final frame. Reimported AAC clips can
therefore start with a short delay and last slightly longer than the arrangement.
Use WAV when exact sample alignment is required.

### Include audio tails

**Include audio tail** is on by default. At End, MIDI notes that are still held
enter Release. The export can include existing and new releases and effect tails
for up to ten seconds after End. Clear the checkbox to write only the selected
range, including any release already audible inside it. Bypassed effects add no
tail. The completion report warns about the cutoff if the rendered mix reaches
−60 dBFS in the final 50 ms of a capped tail. Extend the export range for longer
fades.

### Save and check completion

Export follows the same mute, solo, pan, and effect settings as playback.
Missing sources produce warnings and silence. Integer WAV, MP3, and AAC clamp
clipping and report it. Float32 WAV retains levels above 0 dBFS without a
warning. No automatic normalization is applied.

Click **Export** to open the system file picker. Close the Export window to cancel.

Progress and completion appear in the **Export status** window with a system title bar. An existing destination opens the **Replace export?** window. Select **Replace** to continue, or close the confirmation to cancel. The status window can close after the export finishes. Failure leaves the previous destination intact.

Native Preview displays the same range controls in **Export Audio**. The
macOS save panel confirms replacement, and the **Export Status** sheet shows
the destination, output settings, progress, and completion report.

## Command line

Use the [CLI guide](../cli/README.md) to inspect tracks, validate projects and
collect sources. It also covers [restoring a saved project](../cli/README.md#recover-a-saved-project)
and [exporting a mix, bounded range or selected stems](../cli/render.md).

## Stem-separation models

Choose and validate local model files under **Settings > Stem Separation**. Apple Silicon macOS supports CoreML, CPU, or both; Windows and Linux use CPU. These paths apply on this computer and are not saved in projects. See [Stem separation](../audio/stem-separation.md) for supported models and the separation workflow.
