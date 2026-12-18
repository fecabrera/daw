# SoundDesk app version and release identity

[APP_VERSION](../../APP_VERSION) supplies the desktop, iPadOS, and CLI app version.
The file contains an ASCII `major.minor.patch` triplet with an optional LF
or CRLF ending. Each component is in the range 0 through 65535. Use no
leading zeros except for zero itself. The parser rejects prefixes and
suffixes. The upper bound fits the Windows version resource fields.
Native checks should verify the configured range in packaged metadata.

## Bump and build

Use the [version command](../../docs/development/README.md#change-the-app-version)
to generate the app manifests, the shared [Xcode version config](../../apps/SoundDeskVersion.xcconfig),
and the tracked lockfile. The macOS and iPadOS targets use the shared
`MARKETING_VERSION` for `CFBundleShortVersionString` in Debug and Release.
Each target manages its build number separately. A pure bump
changes only the two app records in the lockfile. Preserve dependency
versions, sources and checksums. The generator serializes updates, checks for
input changes before replacing files, and restores its writes on a handled
failure. If the process stops partway through, run the check and synchronize
again from the version file.

Desktop and CLI build scripts reject a mismatch between the canonical file
and the compiled Cargo package version. The CLI version flags and macOS
About panel keep their Cargo readers. Windows embeds the same version in
its fixed and string resource fields. The CLAP host advertises this version
as a static C string. The wire protocol, CLAP ABI, standalone scanner and
plugin products, workspace package version, and persisted schemas each
retain their existing owners.

## Package and draft

All desktop packages include `VERSION.txt`.
The macOS app places it in `Contents/Resources` and writes
`CFBundleShortVersionString` before signing. Packagers verify the version
again before publishing. Preserve app identities, source receipts and tracked-source inputs.

The [manual draft workflow](../../.github/workflows/draft-release.yml)
verifies the selected run and reads `APP_VERSION` from its commit as data.
A successful build with all five available, verified artifacts can create
a draft with tag `v<version>`. Include the tag in each desktop asset name.
Require a Windows x86-64 ZIP, a macOS arm64 DMG, and a Linux x86-64 tarball,
AppImage, and Flatpak. Upload all five packages. GitHub generates the source
ZIP and tarball from the release tag, which must identify the selected build's
commit.
A conflicting tag, an existing release or a
missing or invalid version stops the operation. The workflow leaves
publication to the maintainer. Preview builds at the same version remain
distinct through their run ID and commit. Earlier artifacts remain
downloadable during their retention period.
