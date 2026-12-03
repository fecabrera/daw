---
name: daw-lock-release
description: Move the SoundDesk changelog's Unreleased entries into a release section for a version supplied by the caller. Use when asked to lock or finalize release notes.
---

# Lock a SoundDesk release

1. Read [CHANGELOG.md](../../../CHANGELOG.md). Use the caller's version in the
   app's `major.minor.patch` format. Ask for it if missing. Use the validation
   rules in [app-version.md](../../../specs/architecture/app-version.md).
2. Stop without editing if the version already has a release section, or if
   Unreleased is missing, ambiguous, or empty. Report why.
3. Leave `## [Unreleased]` at the top of the release list. Add
   `## [<version>] - YYYY-MM-DD` below it. Use the caller's release date if
   supplied, or the current local date. Move the entire Unreleased body under the
   new heading. Preserve categories, entries, and their order. Keep previous
   release sections in place.
4. Update the link definitions at the end of the changelog. Link the new version
   to the GitHub comparison from the previous release tag when there is one, or
   to its release page for the first version. Use `v<version>` for tags. Point
   Unreleased to the comparison from the newly locked tag to the default
   branch. Preserve other link definitions. Follow [Keep a Changelog
   1.1.0](https://keepachangelog.com/en/1.1.0/).
5. Compare the result with the original. Check that each entry moved exactly
   once, Unreleased is empty, and the version heading appears once. Run
   `git diff --check`.

Locking applies to the changelog. Treat version-file updates, Git tags, and
publishing as separate requests.
