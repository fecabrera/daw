# Changelog

This file tracks changes to SoundDesk and follows [Keep a Changelog 1.1.0].
SoundDesk uses `MAJOR.MINOR.PATCH` version numbers.

## [Unreleased]

### Added

- Added a release skill that moves Unreleased entries under a supplied version.

### Changed

- Require changelog entries for repository changes. Omit app version bumps.

### Fixed

- Restored Timeline drag gestures for trimming, looping, and stretching beat
  clips after editing a step in the Beat Editor.
- Enabled horizontal pinch zoom and the zoom slider in the piano roll without
  selecting a MIDI clip. Deselecting a clip now keeps the current zoom and scroll.

[Keep a Changelog 1.1.0]: https://keepachangelog.com/en/1.1.0/
[Unreleased]: https://github.com/fecabrera/daw/commits/main/
