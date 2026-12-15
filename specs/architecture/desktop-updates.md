# Desktop updates

Both SoundDesk apps offer **Settings > Updates**. Show the running app version and let users check, download, and install a newer stable release. Present **Download only** and **Download and install** beside the release status. **Download only** stages the update and shows **Update ready.** with **Install and restart** for a later choice. **Download and install** starts installation as soon as verification succeeds. Both manual install paths use the same save and recording guards as a normal quit. Store **Automatically update SoundDesk** in local app settings and default it to off. An automatic check at launch downloads matching updates in the background and installs them at the next normal quit.

Use the official `fecabrera/daw` GitHub Releases API over HTTPS. Select the exact published asset for the current edition, architecture, and package format. Reject drafts, prereleases, same or older versions, oversized packages, and assets that lack a SHA-256 digest. Verify the downloaded size and digest before presenting the package or preparing an installation. The updater trusts GitHub and the SoundDesk release account for the release and its digest. The native and egui DMGs retain their existing bundle identifiers.

| Installation | Apply behavior |
| --- | --- |
| macOS Apple Silicon app | Mount the matching DMG read-only. Stage the bundle after verifying its edition, version, and code signature. Replace the old bundle after the process exits. |
| Windows x64 portable ZIP | Stage the extracted release. Replace the shipped files after the process exits. |
| Linux x64 tarball | Stage the extracted release. Replace its packaged launcher, libraries, assets, and notices after the process exits. |
| Linux x64 AppImage | Check the image signature bytes. Replace the existing executable image after the process exits. |
| Linux x64 Flatpak | Download the verified Flatpak bundle and hand it to the system installer. Keep host execution permissions unchanged. |

Keep the old installation available for rollback while the helper publishes the new files. Preserve unrelated files beside a portable installation. Keep matching source archives and license notices with the updated app. Use the system package handler when the running app has no writable distribution installation. Update checks and preparation run on a worker outside audio processing. A failed check or preparation leaves the current project and installation available.
