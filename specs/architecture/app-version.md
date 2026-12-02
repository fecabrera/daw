# SoundDesk app version and release identity

[APP_VERSION](../../APP_VERSION) supplies the desktop and CLI app version.
The file contains an ASCII `major.minor.patch` triplet with an optional LF
or CRLF ending. Each component is in the range 0 through 65535. Use no
leading zeros except for zero itself. The parser rejects prefixes and
suffixes. The upper bound fits the Windows version resource fields.
Native checks should verify the configured range in packaged metadata.

## Bump and build

Use the [version command](../../docs/development/README.md#change-the-app-version)
to generate the app manifests and refresh the tracked lockfile. A pure bump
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

All three desktop packages stage `VERSION.txt` with the executable.
The macOS app places it in `Contents/Resources` and writes
`CFBundleShortVersionString` before signing. Packagers verify the version
again before publishing. Preserve app identities, source receipts and tracked-source inputs.

The [manual draft workflow](../../.github/workflows/draft-release.yml)
verifies the selected run and reads `APP_VERSION` from its commit as data.
A successful build with all three available, verified artifacts can create
a draft with tag `v<version>`. Attach the Linux tarball or the ZIP from an
older run. Attach a tracked-source tarball from the build commit.
A conflicting tag, an existing release or a
missing or invalid version stops the operation. The workflow leaves
publication to the maintainer. Preview builds at the same version remain
distinct through their run ID and commit. Earlier artifacts remain
downloadable during their retention period.
