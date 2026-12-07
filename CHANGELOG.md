# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Add a Linux x64 AppImage alongside the existing tarball in GitHub Actions.
  Both packages bundle GTK and ALSA for Ubuntu 24.04 Desktop. The AppImage
  includes the Zstandard and musl license notices for its embedded runtime and
  instructions to rebuild the launcher with a modified libfuse.
- Add a Linux x64 Flatpak bundle for SoundDesk to GitHub Actions builds.

### Changed

- Use the current accent color for the selected Timeline, Instrument, or Mixer
  button. Accent-filled controls use white text and icons with the Red,
  Deep Orange, Pink, Green, and Blue Grey accents. Lime uses charcoal text
  and icons in dark themes and black in light themes.
- Give sidebar toolbar buttons a neutral theme fill and primary icon color
  when hovered, pressed, or selected. The selected fill uses the theme border
  color, and the hover and pressed fill uses the theme button background.
- Use blue-gray for active Mute, gold for active Solo, and red for active
  Record Arm in Light and Dark. Pressing or focusing each button uses its
  own tint, and a track that is ready to record shows a red R.
- Use theme colors for the MIDI editor's piano keys and octave labels. Stock
  Light and Dark give each key type nearly the same idle-to-pressed contrast.
  Theme files can set the idle and pressed key colors and the octave label
  color. Omitted colors inherit their defaults. Light and Mist use darker
  octave labels for nearly the same contrast as Dark and Midnight.

### Fixed

- Prevent unintended playback when you edit the mix just after Pause or Stop.
  While paused, changing Mute, Solo, Pan, or Gain keeps idle MIDI voices from
  causing a click on Master. Keep the playhead at the position where playback
  paused when the mix update takes effect. Make the automated check wait for
  the audio callback to apply the update.
- Include the `serde_json` 1.0.157 license notices in SoundDesk and plugin
  preview packages, and update the standalone time-stretch tool's notice
  inventory to match its workspace build.

### Security

- Update `serde_json` to 1.0.157 to fix JSON validation and stack overflow
  vulnerabilities.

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

[Unreleased]: https://github.com/fecabrera/daw/compare/v0.1.2...main
[0.1.2]: https://github.com/fecabrera/daw/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/fecabrera/daw/compare/v0.1.0...v0.1.1
[v0.1.0]: https://github.com/fecabrera/daw/releases/tag/v0.1.0
