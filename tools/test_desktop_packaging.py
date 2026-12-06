"""Exercise native shell packaging with generated artifacts and build shims."""
import os
import hashlib
import io
import json
import platform as host_platform
import plistlib
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import unittest
import zipfile

from desktop_packaging_fixtures import stage_notice_sources

ROOT = Path(__file__).resolve().parent.parent


def tar_member(archive, member):
    with archive.extractfile(member) as data:
        return data.read()


@unittest.skipUnless(os.name == "posix" and shutil.which("tar"), "POSIX shell and tar required")
class DesktopPackagingTests(unittest.TestCase):
    def test_shell_packagers_reject_invalid_arguments_before_building(self):
        for platform in ('macos', 'linux'):
            for arguments in (['--unknown'], ['release', 'debug'], ['--local', 'fast']):
                with self.subTest(platform=platform, arguments=arguments):
                    result = subprocess.run(['sh', str(ROOT / 'tools' / f'package_{platform}.sh'), *arguments],
                                            capture_output=True, text=True)
                    self.assertEqual(result.returncode, 2)
                    self.assertIn('Usage:', result.stderr)

    def test_target_directory_overrides_cannot_select_stale_executables(self):
        os_release = host_platform.freedesktop_os_release() if Path('/etc/os-release').is_file() else {}
        for platform in ('macos', 'linux'):
            ubuntu_bundle = (
                platform == 'linux' and os_release.get('ID') == 'ubuntu'
                and os_release.get('VERSION_ID') == '24.04'
            )
            linux_binary = 'libexec/sounddesk' if ubuntu_bundle else 'sounddesk'
            for profile in ('debug', 'release'):
                for override in ('environment', 'config', 'target_environment', 'target_config'):
                    with self.subTest(platform=platform, profile=profile, override=override), tempfile.TemporaryDirectory() as tmp:
                        root = Path(tmp)
                        (root / 'tools').mkdir()
                        (root / 'docs/development').mkdir(parents=True)
                        shutil.copy(ROOT / 'docs/development/linux-runtime.txt', root / 'docs/development/linux-runtime.txt')
                        script = ROOT / 'tools' / f'package_{platform}.sh'
                        shutil.copy(script, root / 'tools' / script.name)
                        shutil.copy(ROOT / 'tools/package_sources.py', root / 'tools/package_sources.py')
                        shutil.copy(ROOT / 'tools/build_desktop.py', root / 'tools/build_desktop.py')
                        for name in ('runtime_notices.json', 'copy_desktop_notices.sh', 'desktop_notices.txt', 'package_desktop_posix.sh', 'app_version.py'):
                            shutil.copy(ROOT / 'tools' / name, root / 'tools' / name)
                        if platform == 'linux':
                            shutil.copy(ROOT / 'tools/launch_ubuntu_sounddesk.sh', root / 'tools')
                            # The Cargo shim writes text in place of an ELF. Exercise the bundler
                            # handoff without editing that file with patchelf or fetching sources.
                            (root / 'tools/bundle_ubuntu_runtime.py').write_text('''import argparse
from pathlib import Path
import shutil

parser = argparse.ArgumentParser()
parser.add_argument('package', type=Path)
parser.add_argument('architecture', choices=['amd64'])
parser.add_argument('--local', action='store_true')
args = parser.parse_args()
launcher = args.package / 'sounddesk'
executable = args.package / 'libexec/sounddesk'
executable.parent.mkdir()
launcher.rename(executable)
shutil.copyfile(Path(__file__).with_name('launch_ubuntu_sounddesk.sh'), launcher)
launcher.chmod(0o755)
(args.package / 'licenses/fixture-bundle-mode.txt').write_text('local' if args.local else 'distribution')
''')
                        shutil.copy(ROOT / 'LICENSE', root / 'LICENSE')
                        (root / 'APP_VERSION').write_text('2.15.37\n')
                        stage_notice_sources(ROOT, root, app_icons=True)
                        default = root / 'target' / profile
                        default.mkdir(parents=True)
                        (default / 'daw-desktop').write_text('stale')
                        (root / '.cargo').mkdir()
                        (root / '.cargo/config.toml').write_text('[build]\ntarget-dir = "elsewhere"\n' + ('target = "aarch64-unknown-linux-gnu"\n' if override == 'target_config' else ''))
                        shim = root / 'bin'
                        shim.mkdir()
                        cargo = shim / 'cargo'
                        cargo.write_text('''#!/usr/bin/env python3
import json, os, pathlib, sys, tomllib
args=sys.argv[1:]
if args[0] == 'vendor':
    if os.environ.get('FAIL_SOURCE_VENDOR'): sys.exit(7)
    vendor=pathlib.Path(args[-1]); (vendor/'fixture-1.0').mkdir(parents=True)
    (vendor/'fixture-1.0/LICENSE').write_text('fixture grant')
    print('[source.crates-io]'); print('replace-with = "vendored-sources"')
    print('[source.vendored-sources]'); print('directory = "'+str(vendor)+'"')
    sys.exit(0)
base=pathlib.Path(os.environ.get('CARGO_TARGET_DIR', 'elsewhere'))
if '--target-dir' in args: base=pathlib.Path(args[args.index('--target-dir')+1])
config=tomllib.loads(pathlib.Path('.cargo/config.toml').read_text())
target=os.environ.get('CARGO_BUILD_TARGET', config.get('build', {}).get('target'))
if '--target' in args: target=args[args.index('--target')+1]
if target: base=base/target
p=base/('release' if '--release' in args else 'debug')
p.mkdir(parents=True, exist_ok=True)
(p/'daw-desktop').write_text('unpublished' if os.environ.get('FAIL_SOURCE_VENDOR') else 'current')
if os.environ.get('CHANGE_APP_VERSION'):
    pathlib.Path('APP_VERSION').write_text('3.0.0')
if os.environ.get('FAIL_CARGO_BUILD'): sys.exit(8)
if not os.environ.get('OMIT_CARGO_ARTIFACT'):
    print(json.dumps({'reason':'compiler-artifact','target':{'name':'daw-desktop','kind':['bin']},'executable':str(p/'daw-desktop')}))
''')
                        cargo.chmod(0o755)
                        codesign = shim / 'codesign'
                        codesign.write_text('''#!/usr/bin/env python3
import os, sys
if ('--sign' in sys.argv and os.environ.get('FAIL_APP_SIGN')) or ('--verify' in sys.argv and os.environ.get('FAIL_APP_VERIFY')):
    sys.exit(9)
''')
                        codesign.chmod(0o755)
                        rustc = shim / 'rustc'
                        native_target = 'x86_64-apple-darwin' if platform == 'macos' else 'x86_64-unknown-linux-gnu'
                        rustc.write_text('#!/bin/sh\necho "host: ' + native_target + '"\n')
                        rustc.chmod(0o755)
                        uname = shim / 'uname'
                        # A translated toolchain can differ from the machine architecture.
                        uname.write_text('#!/bin/sh\nif [ "$1" = -s ]; then echo Linux; else echo aarch64; fi\n')
                        uname.chmod(0o755)
                        env = dict(os.environ, PATH=str(shim) + os.pathsep + os.environ['PATH'])
                        env.pop('CARGO_TARGET_DIR', None)
                        env.pop('CARGO_BUILD_TARGET', None)
                        env.pop('SOUNDDESK_APPIMAGE_TOOLS', None)
                        env.pop('SOUNDDESK_BUILD_FLATPAK', None)
                        if override == 'target_environment':
                            env['CARGO_BUILD_TARGET'] = 'aarch64-unknown-linux-gnu'
                        if override == 'environment':
                            env['CARGO_TARGET_DIR'] = str(root / 'custom build')
                        subprocess.run(['git', 'init', '-q', str(root)], check=True)
                        subprocess.run(['git', '-C', str(root), '-c', 'core.autocrlf=false', 'add', 'tools', 'crates', 'LICENSE', 'APP_VERSION', '.cargo'], check=True)
                        subprocess.run(['git', '-C', str(root), '-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.invalid', 'commit', '-qm', 'fixture'], check=True)
                        def package(*args):
                            result = subprocess.run(['sh', str(root / 'tools' / script.name), *args],
                                                    cwd=root, env=env, capture_output=True, text=True)
                            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

                        package(profile)
                        if platform == 'macos':
                            data = (default / 'SoundDesk.app/Contents/MacOS/SoundDesk').read_bytes()
                            source = default / 'SoundDesk.app/Contents/Resources'
                            self.assertEqual((source / 'SoundDesk.icns').read_bytes(),
                                             (ROOT / 'crates/ui/assets/app-icon/SoundDesk.icns').read_bytes())
                            metadata = plistlib.loads((default / 'SoundDesk.app/Contents/Info.plist').read_bytes())
                            self.assertEqual(metadata['CFBundleShortVersionString'], '2.15.37')
                            self.assertEqual((source / 'VERSION.txt').read_bytes(), b'2.15.37\n')
                            self.assertEqual(metadata['CFBundleName'], 'SoundDesk')
                            self.assertEqual(metadata['CFBundleDisplayName'], 'SoundDesk')
                            self.assertEqual(metadata['CFBundleExecutable'], 'SoundDesk')
                            self.assertEqual(metadata['CFBundleIdentifier'], 'dev.daw.prototype')
                            self.assertIn('SoundDesk', metadata['NSMicrophoneUsageDescription'])
                            self.assertEqual(metadata['CFBundleIconFile'], 'SoundDesk.icns')
                            self.assertEqual(metadata['CFBundleIconName'], 'SoundDesk')
                            self.assertEqual((source / 'Assets.car').read_bytes(),
                                             (ROOT / 'crates/ui/assets/app-icon/Assets.car').read_bytes())
                            with zipfile.ZipFile(source / 'SoundDesk-source.zip') as source_archive:
                                self.assertEqual(source_archive.read('SoundDesk/APP_VERSION'), b'2.15.37\n')
                            self.assertFalse((source / 'LOCAL-BUILD.txt').exists())
                            receipts = default/'SoundDesk-source-metadata'
                            self.assertFalse((source/'source-manifest.json').exists())
                            manifest=json.loads((receipts/'source-manifest.json').read_text())
                            self.assertEqual(manifest['binary_sha256'],hashlib.sha256(data).hexdigest())
                            self.assertEqual(manifest['binary_path'], '../SoundDesk.app/Contents/MacOS/SoundDesk')
                            self.assertEqual(manifest['source_sha256'],hashlib.sha256((source/'SoundDesk-source.zip').read_bytes()).hexdigest())
                            notices = default / 'SoundDesk.app/Contents/Resources/licenses'
                            for entry in json.loads((ROOT / 'tools/runtime_notices.json').read_text())['notices']:
                                if 'desktop' in entry['deliverables']:
                                    payload = (notices / Path(entry['notice']).name).read_bytes()
                                    self.assertEqual(hashlib.sha256(payload).hexdigest(), entry['sha256'])
                        else:
                            with tarfile.open(default / 'SoundDesk-linux-x64.tar.gz') as archive:
                                self.assertEqual(tar_member(archive, 'SoundDesk/VERSION.txt'), b'2.15.37\n')
                                self.assertEqual(tar_member(archive, 'SoundDesk/LICENSE.txt'), (root/'LICENSE').read_bytes())
                                self.assertEqual(tar_member(archive, 'SoundDesk/licenses/SoundDesk-NOTICE.txt'), (root/'NOTICE').read_bytes())
                                self.assertEqual(tar_member(archive, 'SoundDesk/licenses/SoundDesk-BSD-2-Clause.txt'),
                                                 (root/'crates/audio-analysis/LICENSE').read_bytes())
                                launcher = tar_member(archive, 'SoundDesk/share/applications/org.daw.DAW.desktop').decode()
                                self.assertIn('Name=SoundDesk\n', launcher)
                                self.assertIn('Exec=sounddesk\n', launcher)
                                self.assertIn('Icon=org.daw.DAW\n', launcher)
                                self.assertEqual(
                                    tar_member(archive, 'SoundDesk/share/icons/hicolor/scalable/apps/org.daw.DAW.svg'),
                                    (ROOT / 'crates/ui/assets/app-icon/hicolor/scalable/apps/org.daw.DAW.svg').read_bytes())
                                for size in (16, 24, 32, 48, 64, 128, 256, 512):
                                    icon_path = f'hicolor/{size}x{size}/apps/org.daw.DAW.png'
                                    self.assertEqual(tar_member(archive, 'SoundDesk/share/icons/' + icon_path),
                                                     (ROOT / 'crates/ui/assets/app-icon' / icon_path).read_bytes())
                                self.assertEqual(tar_member(archive, 'SoundDesk/LINUX-REQUIREMENTS.txt'),
                                                 (ROOT / 'docs/development/linux-runtime.txt').read_bytes())
                                executable = archive.getmember('SoundDesk/' + linux_binary)
                                self.assertTrue(executable.isfile())
                                self.assertEqual(executable.mode & 0o111, 0o111)
                                data = tar_member(archive, executable.name)
                                manifest=json.loads(tar_member(archive, 'SoundDesk/source-manifest.json'))
                                self.assertEqual(manifest.get('binary_path', 'sounddesk'), linux_binary)
                                self.assertEqual(manifest['binary_sha256'],hashlib.sha256(data).hexdigest())
                                if ubuntu_bundle:
                                    self.assertEqual(tar_member(archive, 'SoundDesk/sounddesk'),
                                                     (ROOT / 'tools/launch_ubuntu_sounddesk.sh').read_bytes())
                                    self.assertEqual(tar_member(archive, 'SoundDesk/licenses/fixture-bundle-mode.txt'),
                                                     b'distribution')
                                source=tar_member(archive, 'SoundDesk/SoundDesk-source.zip')
                                with zipfile.ZipFile(io.BytesIO(source)) as source_archive:
                                    self.assertEqual(source_archive.read('SoundDesk/APP_VERSION'), b'2.15.37\n')
                                self.assertEqual(manifest['source_sha256'],hashlib.sha256(source).hexdigest())
                                self.assertIn(manifest['revision'],tar_member(archive, 'SoundDesk/SOURCE-ACCESS.txt').decode())
                                for entry in json.loads((ROOT / 'tools/runtime_notices.json').read_text())['notices']:
                                    if 'desktop' in entry['deliverables']:
                                        payload = tar_member(archive, 'SoundDesk/licenses/' + Path(entry['notice']).name)
                                        self.assertEqual(hashlib.sha256(payload).hexdigest(), entry['sha256'])
                        self.assertEqual(data, b'current')
                        old_archive=(default/'SoundDesk-linux-x64.tar.gz').read_bytes() if platform=='linux' else None
                        failures = ['FAIL_SOURCE_VENDOR', 'FAIL_CARGO_BUILD', 'OMIT_CARGO_ARTIFACT']
                        if platform == 'macos':
                            failures += ['FAIL_APP_SIGN', 'FAIL_APP_VERIFY']
                            previous_receipt = (default/'SoundDesk-source-metadata/source-manifest.json').read_bytes()
                        for failure in failures:
                            env[failure] = '1'
                            failed=subprocess.run(['sh', str(root/'tools'/script.name),profile],cwd=root,env=env,capture_output=True)
                            self.assertNotEqual(failed.returncode,0, failed.stdout.decode())
                            if platform=='macos':
                                self.assertEqual((default/'SoundDesk.app/Contents/MacOS/SoundDesk').read_bytes(),data)
                                self.assertTrue((default/'SoundDesk.app/Contents/Resources/SoundDesk-source.zip').is_file())
                                self.assertEqual((default/'SoundDesk-source-metadata/source-manifest.json').read_bytes(),previous_receipt)
                            else:
                                self.assertEqual((default/'SoundDesk-linux-x64.tar.gz').read_bytes(),old_archive)
                            del env[failure]
                        # Local mode bypasses Git state and source vendoring.
                        (root / 'LICENSE').write_text('local uncommitted license fixture')
                        env['FAIL_SOURCE_VENDOR'] = '1'
                        rejected = subprocess.run(['sh', str(root / 'tools' / script.name), profile],
                                                  cwd=root, env=env, capture_output=True)
                        self.assertNotEqual(rejected.returncode, 0)
                        self.assertIn(b'Commit tracked changes', rejected.stderr)
                        shutil.rmtree(root / '.git')
                        local_arguments = ['--local'] if profile == 'debug' else ['release', '--local']
                        package(*local_arguments)

                        def local_contents():
                            if platform == 'macos':
                                resources = default / 'SoundDesk.app/Contents/Resources'
                                contents = {p.relative_to(resources).as_posix(): p.read_bytes()
                                            for p in resources.rglob('*') if p.is_file()}
                                binary = (default / 'SoundDesk.app/Contents/MacOS/SoundDesk').read_bytes()
                                return binary, contents
                            with tarfile.open(default / 'SoundDesk-linux-x64.tar.gz') as archive:
                                contents = {member.name.removeprefix('SoundDesk/'): tar_member(archive, member)
                                            for member in archive if member.isfile()}
                                return contents[linux_binary], contents

                        binary, contents = local_contents()
                        self.assertEqual(binary, b'unpublished')
                        if platform == 'macos':
                            self.assertFalse((default/'SoundDesk-source-metadata').exists())
                        self.assertIn(b'Local development build', contents['LOCAL-BUILD.txt'])
                        self.assertEqual(contents['LICENSE.txt'], b'local uncommitted license fixture')
                        for name in ('SoundDesk-source.zip', 'source-manifest.json', 'SOURCE-ACCESS.txt'):
                            self.assertNotIn(name, contents)
                        for entry in json.loads((ROOT / 'tools/runtime_notices.json').read_text())['notices']:
                            if 'desktop' in entry['deliverables']:
                                self.assertEqual(hashlib.sha256(contents['licenses/' + Path(entry['notice']).name]).hexdigest(),
                                                 entry['sha256'])
                        if platform == 'linux':
                            self.assertIn('share/icons/hicolor/scalable/apps/org.daw.DAW.svg', contents)
                            self.assertIn('LINUX-REQUIREMENTS.txt', contents)
                        if ubuntu_bundle:
                            self.assertEqual(contents['licenses/fixture-bundle-mode.txt'], b'local')
                        package('--local', profile)
                        previous = local_contents()
                        previous_archive = (default / 'SoundDesk-linux-x64.tar.gz').read_bytes() if platform == 'linux' else None
                        for failure in ('FAIL_CARGO_BUILD', 'OMIT_CARGO_ARTIFACT', 'CHANGE_APP_VERSION', 'FAIL_ICON_COPY'):
                            if failure == 'FAIL_ICON_COPY':
                                missing = 'SoundDesk.icns' if platform == 'macos' else 'org.daw.DAW.desktop'
                                (root / 'crates/ui/assets/app-icon' / missing).unlink()
                            else:
                                env[failure] = '1'
                            failed = subprocess.run(['sh', str(root / 'tools' / script.name), profile, '--local'],
                                                    cwd=root, env=env, capture_output=True)
                            self.assertNotEqual(failed.returncode, 0)
                            if failure == 'CHANGE_APP_VERSION':
                                self.assertIn(b'APP_VERSION changed while packaging', failed.stderr)
                                (root / 'APP_VERSION').write_text('2.15.37\n')
                            self.assertEqual(local_contents(), previous)
                            if platform == 'linux':
                                self.assertEqual((default / 'SoundDesk-linux-x64.tar.gz').read_bytes(), previous_archive)
                            env.pop(failure, None)




if __name__ == '__main__':
    unittest.main()
