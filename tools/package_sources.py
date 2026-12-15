"""Package the exact SoundDesk source and its locked dependencies."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parent.parent


def git(*args, root=None):
    return subprocess.check_output(['git', '-C', str(root if root is not None else ROOT), *args])


def revision(root=None):
    # Untracked recordings and scratch files are never source-package inputs.
    if git('status', '--porcelain', '--untracked-files=no', root=root).strip():
        raise RuntimeError('Commit tracked changes before packaging corresponding source.')
    return git('rev-parse', 'HEAD', root=root).decode().strip()


def source_notices(vendor):
    """Bind supplemental notices to the exact package and any named file."""
    inventory = json.loads((ROOT/'tools/runtime_notices.json').read_text())
    result = []
    for entry in inventory['notices']:
        if 'source' not in entry['deliverables']:
            continue
        package = entry['source_package']
        directory = vendor / (package['name']+'-'+package['version'])
        if not directory.exists():
            continue
        vcs = json.loads((directory/'.cargo_vcs_info.json').read_text())
        checksum = json.loads((directory/'.cargo-checksum.json').read_text())
        if (vcs['git']['sha1'] != package['git_revision']
                or vcs['path_in_vcs'] != package['path_in_vcs']
                or checksum['package'] != package['registry_checksum']):
            raise RuntimeError('Supplemental license does not match shipped source: '+entry['component'])
        if 'file' in package:
            asset = directory/package['file']
            if not asset.is_file() or digest(asset) != package['file_sha256']:
                raise RuntimeError('Supplemental attribution does not match shipped file: '+entry['component'])
        notice = (ROOT/entry['notice']).resolve()
        if not notice.is_relative_to(ROOT.resolve()):
            raise RuntimeError('Supplemental license is outside the source tree.')
        data = notice.read_bytes()
        if hashlib.sha256(data).hexdigest() != entry['sha256']:
            raise RuntimeError('Supplemental license hash mismatch: '+entry['component'])
        result.append(({**package, 'notice':notice.name, 'sha256':entry['sha256']}, data))
    return result


def digest(path):
    value = hashlib.sha256()
    with path.open('rb') as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b''):
            value.update(chunk)
    return value.hexdigest()


def write_receipt(destination, binary, archive, expected_revision, profile, *, native_macos=False):
    destination.mkdir(parents=True, exist_ok=True)
    archive_name = Path(os.path.relpath(archive, destination)).as_posix()
    manifest = {'revision': expected_revision, 'profile': profile,
                'binary': binary.name, 'binary_sha256': digest(binary),
                'source_archive': archive_name, 'source_sha256': digest(archive)}
    binary_path = Path(os.path.relpath(binary, destination)).as_posix()
    if binary_path != binary.name:
        manifest['binary_path'] = binary_path
    library_note = ''
    if native_macos:
        library = binary.parent.parent / 'Frameworks/libdaw_macos_audio.dylib'
        library_path = Path(os.path.relpath(library, destination)).as_posix()
        manifest['library_path'] = library_path
        manifest['library_sha256'] = digest(library)
        library_note = f"Audio library SHA-256: {manifest['library_sha256']} ({library_path})\n"
    (destination / 'source-manifest.json').write_text(json.dumps(manifest, indent=2)+'\n')
    (destination / 'SOURCE-ACCESS.txt').write_text(f'''SoundDesk corresponding source and relinking materials
Build commit: {expected_revision}
Binary SHA-256: {manifest['binary_sha256']}
{library_note}
The exact application source and locked Rust/native media dependency sources are
provided in {archive_name} (SHA-256 {manifest['source_sha256']}).
Unzip it and read SoundDesk/SOURCE-BUILD.txt for build/relink steps and the immutable
source routes for the unchanged ONNX Runtime native components. Local patches,
locked Cargo inputs and native source/notice inventories are included.
Keep these source materials with the binary when redistributing this package.
''')


def refresh_receipt(destination, binary, archive, expected_revision, profile, *, native_macos=False):
    """Finalize an external receipt after signing, without changing sealed resources."""
    if destination.resolve() == archive.parent.resolve():
        raise RuntimeError('Final signing receipts must be outside the sealed source directory.')
    if revision() != expected_revision:
        raise RuntimeError('Source revision changed during application signing.')
    previous = json.loads((destination / 'source-manifest.json').read_text())
    if (previous['revision'] != expected_revision or previous['profile'] != profile
            or previous['source_sha256'] != digest(archive)):
        raise RuntimeError('Corresponding source archive changed during application signing.')
    write_receipt(destination, binary, archive, expected_revision, profile, native_macos=native_macos)


def source_archive(destination, expected_revision, profile, *, native_macos=False):
    if revision() != expected_revision:
        raise RuntimeError('Source revision changed before creating the source archive.')
    destination.mkdir(parents=True, exist_ok=True)
    archive = destination / 'SoundDesk-source.zip'
    with tempfile.TemporaryDirectory(prefix='daw-source-') as temporary:
        vendor = Path(temporary) / 'vendor'
        config = subprocess.check_output(
            ['cargo', 'vendor', '--locked', '--versioned-dirs', str(vendor)], cwd=ROOT
        ).decode()
        # Cargo's generated config must refer to the bundled location, not this machine.
        config = config.replace(str(vendor).replace('\\', '\\\\'), 'cargo-vendor').replace(str(vendor), 'cargo-vendor')
        notices = source_notices(vendor)
        # Registry source archives can retain Unix-epoch timestamps. ZIP starts in 1980.
        with zipfile.ZipFile(archive, 'w', zipfile.ZIP_DEFLATED, strict_timestamps=False) as output:
            original_config = ''
            with tarfile.open(fileobj=io.BytesIO(git('archive', expected_revision)), mode='r:') as source:
                for entry in source:
                    if entry.issym() or entry.islnk():
                        raise RuntimeError('Source packages require regular tracked files, not symlinks.')
                    if entry.isfile():
                        data = source.extractfile(entry).read()
                        if entry.name == '.cargo/config.toml':
                            original_config = data.decode()
                            continue
                        info = zipfile.ZipInfo('SoundDesk/' + entry.name)
                        info.external_attr = (entry.mode | 0o100000) << 16
                        info.compress_type = zipfile.ZIP_DEFLATED
                        output.writestr(info, data)
            for path in sorted(vendor.rglob('*')):
                if path.is_symlink():
                    raise RuntimeError('Vendored source contains a symlink.')
                if path.is_file():
                    output.write(path, 'SoundDesk/cargo-vendor/' + path.relative_to(vendor).as_posix())
            for entry, data in notices:
                output.writestr('SoundDesk/SOURCE-LICENSES/'+entry['notice'], data)
            output.writestr('SoundDesk/SOURCE-LICENSES/index.json', json.dumps([e for e, _ in notices], indent=2)+'\n')
            # Retain the local Charon patch already present in the committed vendor tree.
            output.writestr('SoundDesk/.cargo/config.toml', original_config + '\n' + config)
            rebuild = (f'sh tools/package_macos.sh {profile} --native --local' if native_macos
                       else 'cargo build --locked -p daw-desktop' + (' --release' if profile == 'release' else ''))
            output.writestr('SoundDesk/SOURCE-BUILD.txt', f'''Corresponding application source for SoundDesk commit {expected_revision}.
Build profile: {profile}. See docs/development for native platform prerequisites.
This archive contains the committed application, local vendor patches, Cargo.lock,
and the exact registry/Git Rust dependency sources, including bundled LAME and
Rubber Band sources. The generated .cargo/config.toml selects cargo-vendor, separate from local vendor patches.
Run {rebuild} to rebuild/relink.
Modify the application or LGPL libraries and rebuild with the same command to relink.
For plugins, use the product package, target and profile from the binary ZIP's
build.json. Run cargo build --locked --lib --target <target> -p <package> and add
--release for the release profile. See docs/development/plugins.md for packaging
and platform prerequisites.
Native ONNX Runtime is downloaded by its checksum-pinned build adapter; exact
native component source locations, revisions, archive hashes and license terms are
in crates/separation/assets/licenses/Native-Stem-SOURCE-NOTICE.txt and
specs/audio/stem-native-dependencies.md. These immutable public source locations
are the equivalent source-access route for unchanged native inputs. Model weights
and operating-system libraries are not included. No model is needed to build.
Supplemental upstream grants and attributions are in SOURCE-LICENSES.
Use index.json to find the corresponding package or file. Retain these
notices with the vendored sources.
See NOTICE and LICENSE for SoundDesk's GPL-3.0-or-later grant and the standalone
BSD-2-Clause packages. See crates/media/assets/licenses for the separate
GPL/LGPL dependency grants and notices.
''')
        if revision() != expected_revision:
            raise RuntimeError('Tracked source changed while preparing the source package.')
    return archive


def bundle(destination, binary, expected_revision, profile, *, receipt_destination=None, native_macos=False):
    archive = source_archive(destination, expected_revision, profile, native_macos=native_macos)
    receipts = receipt_destination if receipt_destination is not None else destination
    write_receipt(receipts, binary, archive, expected_revision, profile, native_macos=native_macos)
    if receipts.resolve() != destination.resolve():
        # A binary hash inside its own signed bundle creates a circular seal.
        # This stable note travels with the app; the final binary receipt stays outside.
        receipt_name = 'SoundDesk-Native-source-metadata' if native_macos else 'SoundDesk-source-metadata'
        app_name = 'SoundDesk (Native Preview).app' if native_macos else 'SoundDesk.app'
        checks = 'executable and audio library checksums are' if native_macos else 'executable checksum is'
        (destination / 'SOURCE-ACCESS.txt').write_text(f'''SoundDesk corresponding source and relinking materials
Build commit: {expected_revision}
Corresponding source: SoundDesk-source.zip (SHA-256 {digest(archive)})

Read SoundDesk/SOURCE-BUILD.txt inside the archive for build and relinking instructions.
The final signed {checks} in {receipt_name}/source-manifest.json
beside {app_name} in the distribution package. Keep the source archive and notices
with the app; keep the companion receipts when redistributing the disk image.
''')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--revision-only', action='store_true')
    parser.add_argument('--archive-only', action='store_true')
    parser.add_argument('--revision')
    parser.add_argument('--destination', type=Path)
    parser.add_argument('--receipt-destination', type=Path)
    parser.add_argument('--refresh-receipt', action='store_true')
    parser.add_argument('--native-macos', action='store_true')
    parser.add_argument('--binary', type=Path)
    parser.add_argument('--profile', choices=['debug', 'release'], default='debug')
    args = parser.parse_args()
    if args.revision_only:
        print(revision())
    elif args.archive_only:
        if args.destination is None or args.revision is None:
            parser.error('--archive-only requires --destination and --revision')
        print(source_archive(args.destination, args.revision, args.profile, native_macos=args.native_macos))
    elif args.destination and args.binary and args.revision:
        if args.refresh_receipt:
            if args.receipt_destination is None:
                parser.error('--refresh-receipt requires --receipt-destination')
            refresh_receipt(args.receipt_destination, args.binary,
                            args.destination / 'SoundDesk-source.zip', args.revision, args.profile,
                            native_macos=args.native_macos)
        else:
            bundle(args.destination, args.binary, args.revision, args.profile,
                   receipt_destination=args.receipt_destination, native_macos=args.native_macos)
    else:
        parser.error('bundle requires --destination, --binary and --revision')


if __name__ == '__main__':
    main()
