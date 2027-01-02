# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.4] - 2027-01-02

### Added

- Tempo changes linearly between points in both desktop apps. Place two points with different BPM values at the same position for an instant change. Hold Option (Alt) while dragging a point to create a copy.
- The Swift app gives haptic feedback when a dragged Tempo point reaches the same position and BPM as another point.

### Changed

- Double the height of the Tempo lane in both desktop apps.
- Group Accent color, Theme, and the labeled Themes folder row above Page Frame in cross-platform App Settings. Place Titlebar below the Page Frame controls where available. Align the Stem Separation model buttons at the right edge.

### Fixed

- Double-clicking an audio, MIDI, or beat clip in the Timeline now opens its editor and applies Fit Clip in both desktop apps, even if the editor is already open. In the Swift app, quickly returning to a clip after clicking another target selects the clip without opening the editor.
- Show fine waveform detail in the Swift Audio Editor when zooming in or viewing repeated clips. Short peaks keep their timing and width across repeats.
- Reduce lag when dragging the Swift Timeline selection rectangle across clips and empty space, including in Fit Arrangement, when the Audio Editor first shows a clip, and with Clip Options open in large projects.
- Keep Tempo point edits visible while audio prepares so the Tempo lane does not briefly revert to the previous curve.
- In both desktop apps, hover over the Tempo line to preview a new point or highlight an existing point. Double-click the line to add a point at the current tempo. Double-click any point after the start to remove it. Pan and zoom the Timeline over the Markers, Tempo, and Signature lanes.
- Keep selected clips when clicking their selected track headers.
- Selecting clips across tracks also selects those tracks in both desktop apps.
- Clear selected clips when switching tracks in Timeline, Mixer, or Instrument in either desktop app.
- Keep the Effects Lane empty in the Swift app when no track is selected. Select Master to view or edit its effects.
- Select a Timeline track, beat subtrack, Return, or Master from its lane or header in both desktop apps. Click the space below the track rows on either side to clear track and clip selection. Selected Master headers and lanes use the same colors as other selected tracks.
- Disable Frame width and Page corners while Page Frame is off in both apps. Keep the saved dimensions for when the frame is on again.
- Keep Loudness Meter measurements and history running across repeated passes of a looped selection.

## [0.2.3] - 2026-12-29

### Added

- Use I beside R on MIDI tracks in Timeline, Mixer, and Instrument to enable or disable live MIDI input. Choose Auto in the MIDI Input menu to follow the current recording target.

- Use I beside R on Audio tracks to hear live input through the mix. Enable I on each track you want to monitor. R controls recording independently.

- Right-click a Multiband EQ response handle to enable, disable, or remove its band. Shift-click or drag a selection box from empty plot space to select multiple bands. Hold Shift when starting the box to toggle the enclosed bands. Apply the same commands to the group. Press Delete while the graph has focus to remove the selection.

- Show a stereo input meter before the first effect in the Effects Lane and Layer Effects lane. Click the meter to reset peak holds.

### Changed

- Show plug-in scan errors in the question-mark tooltip beside each failed plug-in.

- Use the native App Settings form style for Project Settings in the Swift app.

- Use the same unit context menus in both desktop apps. The power and panel actions show Enable or Expand when applicable, source units offer a Replace with submenu, and both apps can split Amplitude Envelope from its menu.

- Match the Swift Instrument layout in the cross-platform app. Instrument lanes have titled headers with Add controls, and All shows the Output gain, pan, and meter beside the layer strips.

### Fixed

- Match Timeline track and group gutter colors to their Mixer strips. Align Mixer strip titles and routing controls across grouped tracks, Returns, and Master. Each visible nesting level adds one quarter of the regular Mixer header height. Keep the gutters visible when opening a project or dragging a Group or Beat child in the Swift Mixer.

- Fix Mixer drops into nested groups, including empty folders, and keep gutter borders continuous across nested strips. Start track drags vertically and drop above the Mixer to move a track to the top level.

- Keep the Timeline grid and track-header background visible when tracks scroll vertically in the Swift app.

- Reduce macOS delays when switching views, zooming or scrolling the Timeline, and opening the Timeline Editor in larger projects.

- Select macOS catalog items and open or close folders as soon as a click is released. Both the folder label and chevron toggle it.

- Keep macOS editor playheads and track meters updating independently during playback. Pause Timeline follow while Instrument or Mixer is open.

- Remove all selected units in the Effects, Layer Effects, LFOs, and Envelopes lanes. Choose Remove on a selected unit or press Delete while the lane has focus. Undo restores the group in one step.

- Match the Refresh Themes button size to the Copy and Open Themes Folder buttons in Swift App Settings.

- Enable or disable all selected Timeline clips together from the Clip menu or a selected clip’s context menu. Undo restores their previous states in one step.

- Keep arrow-key track selection working across repeated presses in the macOS Mixer and Instrument views.

- Keep the macOS Mixer’s Effects and Sends scrollbars in overlay mode when macOS reapplies its system scrollbar style. The bars appear while hovering or scrolling a stack.

- Open the new layer after clicking Add Layer in the macOS Instrument tab bar.

- Duplicate modulation connections in the macOS app by holding Option while dragging a modulation strip. A translucent copy follows the pointer while the other strips slide aside to show where it will land.

- Match Swift’s accent styling in the egui Mixer and track panel. Use neutral glyphs on tinted power buttons, tint Mixer headers against the theme surface, and use accent fills on zoom sliders and gain faders. Render the chosen accent with color matching on macOS.

- Keep Mixer channel headers and output controls visible when Effects or Sends run out of room. Scroll each overflowing stack in place using the overlay scrollbar. The Effects viewport ends at the Sends divider.

- Keep playback running through display-only edits, compatible mixer and layer controls, and eligible velocity edits in upcoming MIDI clips. Keep held notes and effect tails during these edits.
- Apply compatible Oscillator and Noise layer edits during playback without replaying audio up to the playhead. Held notes continue through the edit.
- Preview knob values and compatible audio changes while dragging. Apply one edit on release and keep the final value visible and audible as the edit is applied. Keep Swift unit dropdowns, power buttons, and Add buttons steady while the edit is pending.
- Restore live knob changes in standalone plug-in editors. The host receives parameter values as the knob moves.

## [0.2.2] - 2026-12-24

### Added

- Add Page Frame to the cross-platform app. It is enabled by default and separates the catalog, main workspace, and lower pane. Appearance settings let you adjust the spacing and corner radius or turn off the frame.

### Changed

- Use SoundDesk Lime for new Swift app settings, and share the MIDI and Beat editor audition toggle.
- Remember the chosen export sample rate for the session in both apps. Open projects with no track selected, and use the MIDI Editor Velocity control to set the velocity of new notes.
- Use the arrow keys to select adjacent tracks in the Tracks panel and Mixer in both apps.
- Use the arrow keys to select the previous or next effect, instrument layer, LFO, or envelope when its lane has focus in the Swift and cross-platform apps.
- Show the effects-style unit preview when dragging compatible catalog components into a Layer, LFOs, or Envelopes lane in the Swift apps.
- Match the Swift unit selection border in the cross-platform app. Selected effects, sources, and modulators have a rounded accent outline.
- Give the Windows and Linux application menu button the transport button styling and the same width as the side toolbar buttons in both titlebar modes.
- Match the cross-platform titlebar, side toolbars, and status bar to the Effects Lane background with no dividers between the bars. Use the panel color for the transport readouts and zoom capsules in the Timeline and lower editors.
- Use the panel background for both ruler bands in the cross-platform Timeline and lower editors.
- Use the editor zoom capsule style for the cross-platform transport readouts and group the Timeline track height and horizontal zoom sliders in one matching capsule.
- Extend the cross-platform right toolbar to the status bar in Timeline, Instrument, and Mixer. Both inspector buttons stay visible and dim in views where they are unavailable.
- Put the cross-platform transport toolbar on the custom titlebar row, after the project title and a divider. On Windows and Linux, native titlebar mode places the application menu and transport controls on one row, with a divider between them.
- Move the cross-platform Timeline, Instrument, and Mixer switcher into the transport toolbar as one neutral segmented icon control after the time signature and tempo.
- Use the editor slider style for the Timeline zoom controls and the MIDI Options Velocity control.
- Match the cross-platform Timeline editor to the Swift layout with a panel header and full-width Audio, MIDI, and Beat toolbars. Audio shows clip commands and waveform height, MIDI shows Edit and Draw modes, and Beat groups step mode, clip length, and resolution. Fit and zoom stay on the right.
- Match the macOS and iPadOS Audio Editor clips to the cross-platform app with track-colored titles, rounded borders, and stereo peak columns.
- Match the cross-platform lower Effects Lane to the frameless Swift layout. The fixed header shows the effect target and has Add Effect, Close, and compact controls. The chain scrolls across the full width below it.
- Match the cross-platform Timeline to the Swift apps. Clips use tinted bodies and rounded outlines, move and duplication previews use dashed outlines, and Marker, Signature, and loop selection blocks use matching borders and inset handles.

### Fixed

- Reduce unnecessary redraws while stopped. The cross-platform app stops refreshing settled disk waveforms and finished Bounce error dialogs, and skips refreshes for hidden meters. The macOS and iPad apps stop clearing recording displays once they are empty and let the Sidechain marker settle while its peak readouts update.
- Allow selecting a root note in the Swift MIDI Editor when the track has no saved scale options.
- Restore Delete and Backspace for selected notes in the Swift MIDI Editor.
- Reduce the delay between turning a Macro knob and hearing the change during playback.
- Restore native component drops after switching instrument layers. Each lane accepts only compatible components.
- Restore clip dragging in the iPad Timeline. Swipe empty lane space to pan.
- Add newly saved projects to the top of Open recent, including copies created with Save As.
- Keep Audio, MIDI, and Beat editor scroll and zoom when switching clips or editors and when reopening projects. Save carries these views between Swift and egui. Each app also remembers local navigation when a project closes without saving.
- Show a slim horizontal scrollbar in the iPad MIDI and Beat editors. Its thumb shows how much of the editor is visible and hides when idle.
- On iPad, swipe to pan the Timeline and MIDI piano roll, pinch to zoom the time axis, and press and hold before dragging to select clips or notes.
- Show the MIDI Editor horizontal scrollbar along the bottom edge of Velocity without shifting the editor. The scrollbar hides when idle. The cross-platform piano roll also hides its vertical scrollbar until the pointer reaches it or vertical scrolling starts.
- Keep an empty drop row below the last Timeline track. Drag a clip to this row to place it on a new track, even when the tracks fill the window.
- Keep the Audio Editor grid and title band visible through repeated audio. Draw one continuous outline around the original and repeated sections, including when selected. Match the two stereo-channel backgrounds in the cross-platform app.
- Restore clip-title drags in the cross-platform Timeline after selecting an arrangement block. Narrow clips keep a center area for moving at low zoom.

## [0.2.1] - 2026-12-20

### Added

- Save the current project from the iPad toolbar, between App Settings and Project Settings.
- Drag track headers in the cross-platform Mixer to reorder strips and move tracks into or out of groups.
- Reorder effects by dragging their names in the Mixer Effects Stack. The Effects Lane follows the same processing order.

### Changed

- Keep New, Open, and Save in the wide iPad toolbar. The ellipsis holds Export, App Settings, and the remaining File commands. In narrow windows, the ellipsis opens the full File menu.
- Group Root, Scale, Snap to scale, and Velocity in a General card in MIDI Options, using the same layout as Clip Options.
- Set the minimum Timeline track height to 22 points and keep the 42-point snap stop. At 22 points, track headers keep their compact controls and clips show only their titles.
- Match the Marker, Tempo, and Signature lane heights to the loop selection lane on macOS and iPadOS. Marker and Signature blocks match the loop selection block height.
- Animate the vertical group gutter when dragging tracks into or out of groups in the macOS and iPadOS Timeline.
- Give Timeline Marker and Signature blocks rounded borders in the current theme's colors. On macOS and iPadOS, the boxes show inset handles, with a softer tint at fixed edges. Resizable edges use the clip-trim cursor.
- Group Clip Options into General, Fade In, and Fade Out cards. Selected L and R channel buttons use a neutral fill. The native Fade Mode, MIDI Root, and MIDI Scale controls use right-aligned system pickers.

### Fixed

- Keep moved clips at their destination when released, including while the edit is being prepared.
- Start held MIDI notes when pressing Play in Fast seek mode, including when the playhead is inside a clip repeat.
- Fit the iPad Export Audio sheet to its settings so the Channels row is visible.
- Keep the iPad project, Undo, and Redo toolbar icons steady during taps and brief operations.
- Restore drag and drop from the iPad catalog. The item lifts out of the catalog, and chords, effects, and instrument components switch to their placement previews over compatible lanes.
- Keep effect controls fixed within their strips. Multiband Compressor uses more horizontal space as bands are added.
- Keep the Timeline arrangement Add buttons visually active while dragging a Marker, Tempo, or Signature event on macOS and iPadOS.
- Keep audio clip moves in Timeline unless the drag reaches the Instrument button to load a Sampler.
- Preview the playhead while dragging in an editor ruler and seek when the drag ends.
- Keep the Beat subtrack name field open for editing in Timeline and the Beat Editor on macOS and iPadOS.

## [0.2.0] - 2026-12-18

### Added

- Native Preview is a native SwiftUI app for macOS and iPadOS built on top of the existing audio engine. Native Preview for macOS is packaged as a signed app and disk image with corresponding source and relinking instructions, while the iPad version is still experimental.
- Choose the complete Beat mix or an individual Beat subtrack as a modulation source.
- Reopen any of the five most recently opened projects from **File > Open recent** in both desktop apps.
- Check for and install SoundDesk updates in **Settings > Updates** in both desktop apps. Enable automatic updates to download updates at launch and install them when SoundDesk quits. Flatpak hands the verified update to the system installer.
- Drag the divider above Pan to resize the faders and meters across the Mixer.
- Add, bypass, focus, and replace effects directly on Mixer strips in egui, macOS, and iPadOS.
- Drag individual note velocities or draw a curve across notes in the piano roll’s Velocity lane.

### Changed

- The egui Mixer shows the recording input above the output destination. Both rows share the same size and style. MIDI tracks expose channel and monitoring choices, and strips without a recording input show a disabled **None**.
- The modulation Source menu groups Macro providers under Macros and shows one divider between visible sections.
- The egui audio sidechain Response plot shows the held peak input level and mapped value alongside the live readings.
- Hold, Resume, and Reset span the width of the Loudness Meter's Out strip in the egui app.
- The egui app's knobs use wider value arcs, subtle face outlines, and short
  pointers.
- In the egui app, sidechain and built-in unit frequency knobs use the
  Multiband EQ logarithmic scale and keyboard steps. Each unit keeps its own
  cutoff and rate ranges.
- In the egui app, drive controls show the drive as a percentage.
  Unipolar controls fill from the minimum. Bipolar controls fill from zero
  toward the current negative or positive value.
- Start a piano-roll selection rectangle over a loop repeat and drag into the
  first cycle to select its notes.
- Close the stem separation dialog after a clean success. Choosing CPU
  directly completes without a warning.

### Fixed

- Clear the previous source's readings when a sidechain source changes.
- In the egui app, arrow keys now double or halve filter and EQ Q in 24 steps.

## [0.1.5] - 2026-12-14

### Added

- Start drawing a MIDI note in a piano-roll gap to preview a new clip. Release
  to create the clip and its note in one edit.

### Changed

- Built-in Drive now uses the three-strip Drive v2 controls. Projects upgrade
  original Drive effects with equivalent settings and preserve their modulation
  connections. Saved Drive v2 effects keep their settings and appear as Drive.

- Multiband Exciter starts with Low Shelf, Mid Shelf, and High Shelf. Wide band
  strips have a level meter, labeled Shape and Clip mode dropdowns, and knobs
  for Frequency, Mix, Gain, and Level. Mid Shelf follows its neighboring
  frequencies, Gain uses −100% to +100%, and Level spans −∞ to +12 dB. Each band
  has a Solo button for live audition.

### Fixed

- Merge trimmed and looped beat clips across off-grid edges when the visible
  hits and their durations fit one beat grid. Keep the clip range and hit
  timing when rebuilding the pattern.
- The lower Beat Editor hides trimmed-out parts of beat clips and starts loops
  at the saved loop position. Repeated steps appear as dimmed copies, and the
  playhead follows the current pass.

## [0.1.4] - 2026-12-09

### Added

- Open **Sources** from the left toolbar or View menu in Timeline, Instrument,
  and Mixer to browse the current project's sources in Audio, MIDI, and
  Beats folders. Select sources and drag them onto a compatible Timeline
  track to create clips that use those sources. Audio and MIDI sources also
  create a track when you drop them below the last track.
- Add Graphite, a dark theme with charcoal panels, a darker workspace, subtle dividers, and light grey text that brightens on hover.
- Add **File > Project** with **Settings**, **Collect sources**, and **Clean up sources**. Cleanup removes unused source entries immediately and keeps recording files and Undo/Redo available. Regression tests open **File** from the application menu button on Windows and Linux. They also check that cleanup keeps temporary stems and removes unused saved stem entries while preserving their WAV files.

### Changed

- Open the Effects, Instrument components, or Chords catalog from Timeline,
  Instrument, or Mixer. The toolbar and View menu list them in that order.
  Components is interactive in Instrument and Chords is interactive in
  Timeline. Each view remembers its catalog choice.
- The Beat Editor uses a neutral highlight for the selected On/Off or Velocity
  button. Enabled steps use the full accent color, with a tinted tile behind
  the inset level in Velocity mode. The tint follows the lane background.
  Velocity steps show the editor divider's vertical resize cursor on hover
  and during drags.
- Replace the cool grey theme with Silver, a light theme with neutral grey panels, workspace surfaces, and dividers.

### Fixed

- Apply loop range edits when you release the pointer, including during playback. The Timeline ruler, Editor ruler, and Selection readout preview the range while you drag. Moving the loop in a project with built-in effects skips replay of earlier effect history when playback needs to realign.
- Fix audio processing and state capture for VST3 plugins that leave the
  processing notification unimplemented. iZotope Vocal Doubler also accepts
  changes to Separation and other automatable controls from the Effects panel.
- Align native plug-in editors with their windows when they open, including
  Vocal Doubler on macOS. Parameter changes keep the active plug-in running
  during playback. Background state capture waits until playback pauses or stops.
- Keep TDR VOS SlickEQ and other affected VST3 effects active when they repeat
  their existing latency and parameter settings after state recall. Their
  controls now affect playback and export.

## [0.1.3] - 2026-12-07

### Added

- GitHub Actions adds an AppImage alongside the existing tarball for 64-bit
  x86 Linux.
  Both packages include GTK and ALSA for Ubuntu 24.04 Desktop. The AppImage
  includes Zstandard and musl license notices for its runtime. It also
  includes instructions for rebuilding the launcher with a modified libfuse.
- GitHub Actions builds a SoundDesk Flatpak bundle for 64-bit x86 Linux.

### Changed

- The selected Timeline, Instrument, or Mixer button uses the current accent
  color. Controls with Red, Deep Orange, Pink, Green, or Blue Grey fills use
  white text and icons. Lime fills use charcoal text and icons in dark themes
  and black text and icons in light themes.
- Sidebar toolbar buttons use the theme's primary icon color on hover, press,
  and selection. Hovered and pressed buttons use the theme's button background.
  Selected buttons use the theme's border color as their background.
- Active Mute is blue-gray, Solo is gold, and Record Arm is red in Light and
  Dark. Pressing or focusing a button uses a tint of its assigned color.
  A track ready to record shows a red R.
- The MIDI editor reads idle and pressed piano key colors and the octave label
  color from the theme file. Missing colors use their defaults. Light and Dark
  show nearly the same contrast between idle and pressed keys for each key
  type. Light and Mist use darker octave labels to match the contrast in Dark
  and Midnight more closely.

### Fixed

- Mix edits just after Pause or Stop leave playback paused or stopped. During
  a pause, changing Mute, Solo, Pan, or Gain keeps idle MIDI voices silent on
  the Master output. The playhead stays at the paused position when the mix
  update takes effect. The automated test waits for the audio callback to
  apply the update.
- SoundDesk and plugin preview packages include the license notices for
  `serde_json` 1.0.157. The standalone time-stretch tool's notices match its
  workspace build.

### Security

- SoundDesk uses `serde_json` 1.0.157, which fixes JSON validation and stack
  overflow vulnerabilities.

## [0.1.2] - 2026-12-06

### Changed

- Reduce Harmonic Lift playback CPU use while preserving its sound, latency, and live transitions.
- Update the SoundDesk Lime accent to `#C3E157` in all themes.

### Fixed

- Improve label contrast in Settings and the Instrument toolbar. Settings headings use the theme text color. Selected Instrument tabs, catalog rows, and accent-filled dialog buttons use the higher-contrast foreground.

### Fixed

- Give the waveform more vertical space in Sampler and Granulizer. Draw the
  beat grid behind the waveform so the peaks stay visible, and place the
  **Choose sample…** button near the bottom of empty previews.
- Align the plot surfaces and footer spacing in Envelope, Amplitude Envelope,
  both EQs, Compressor, Expander, Multiband Compressor, Transient Shaper, and
  Loudness Meter. Keep the envelope stage labels evenly spaced as the curve
  changes, and give Loudness History its own plot background.

## [0.1.1] - 2026-12-04

### Added

- Add Rename, Duplicate, and Delete to Timeline beat subtrack menus.

### Changed

- Use the same short labels and shortcut hints in the main Clip menu and clip context menus.
- Shorten Rename, Duplicate, Delete, Bounce, Group, and Ungroup in the Track menus.
- Share Rename and Duplicate shortcuts between tracks and Timeline beat subtracks. Reorder the Beat Editor subtrack menu and show its Rename and Delete shortcuts.
- Shorten the Timeline subtrack menu labels and add Duplicate to the Beat Editor subtrack menu.
- Use the accented button colors for selected Settings and catalog rows.
  Use dark text with the Amber accent on these rows and dialog buttons.
- Use the macOS system font and a subtler text color for menu shortcut hints.
  Show shortcuts with native symbols such as `⇧⌘B` and `⌘⌫`, and reuse the
  same styling for shortcuts in tooltips. Show tooltip shortcuts without
  parentheses, as in `Show Timeline ⌘1`.

### Fixed

- Use full-width hover highlights in Beat Stops and Arrangement lanes, and match the checkbox-to-label gap to the popup inset.
- Fill shared popup menus with full-width rows when a long label widens them, including Add Effects and Change Return.
- Keep controls and clips at normal brightness while a drag is pending.
  Start dimming after the pointer crosses the drag threshold and clear it on release or cancellation.
  This applies to chord clicks, clip edges, the editor divider, and other drag controls.
- Restored Timeline drag gestures for trimming, looping, and stretching beat
  clips after editing a step in the Beat Editor.
- Enabled horizontal pinch zoom and the zoom slider in the piano roll without
  selecting a MIDI clip. Deselecting a clip now keeps the current zoom and scroll.

## [v0.1.0]

- Initial release

[Unreleased]: https://github.com/fecabrera/sounddesk/compare/v0.2.4...main
[0.2.4]: https://github.com/fecabrera/sounddesk/compare/v0.2.3...v0.2.4
[0.2.3]: https://github.com/fecabrera/daw/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/fecabrera/daw/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/fecabrera/daw/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/fecabrera/daw/compare/v0.1.5...v0.2.0
[0.1.5]: https://github.com/fecabrera/daw/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/fecabrera/daw/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/fecabrera/daw/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/fecabrera/daw/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/fecabrera/daw/compare/v0.1.0...v0.1.1
[v0.1.0]: https://github.com/fecabrera/daw/releases/tag/v0.1.0
