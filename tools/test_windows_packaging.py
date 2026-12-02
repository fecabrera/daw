"""Exercise Windows packaging in PowerShell with a fake Cargo executable.

Set DAW_TEST_PWSH to a portable PowerShell path when it is not on PATH.
These are packaging fixtures, not native MSVC build checks.
"""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import sys
import unittest
import zipfile

ROOT = Path(__file__).resolve().parent.parent
POWERSHELL = os.environ.get('DAW_TEST_PWSH') or shutil.which('pwsh') or shutil.which('powershell.exe')
from desktop_packaging_fixtures import stage_notice_sources


@unittest.skipUnless(POWERSHELL, 'PowerShell required')
class WindowsPackagingTests(unittest.TestCase):
    def test_local_flags_contents_and_failure_preservation(self):
        with tempfile.TemporaryDirectory(prefix='windows packaging 音 % # ') as temporary:
            root = Path(temporary)
            (root / 'tools').mkdir()
            for name in ('package_windows.ps1', 'desktop_notices.txt', 'app_version.py'):
                shutil.copy(ROOT / 'tools' / name, root / 'tools' / name)
            shutil.copy(ROOT / 'LICENSE', root / 'LICENSE')
            (root / 'APP_VERSION').write_text('2.15.37\n')
            stage_notice_sources(ROOT, root)
            extra_notice = 'archive test 音 % #.txt'
            (root / 'crates/ui/assets/licenses' / extra_notice).write_bytes(b'exact fixture notice')
            wrapper = root / 'run.ps1'
            wrapper.write_text(r'''
$ErrorActionPreference = 'Stop'
$env:OS = 'Windows_NT'
function global:python {
    if ($args[0] -eq 'tools/package_sources.py') { throw 'SOURCE_PACKAGING_CALLED' }
    & $env:DAW_TEST_PYTHON @args
}
function global:cargo {
    $buildProfile = if ($args -contains '--release') { 'release' } else { 'debug' }
    $outputDirectory = Join-Path $env:DAW_TEST_ROOT "outputs/$buildProfile"
    [void][System.IO.Directory]::CreateDirectory($outputDirectory)
    $binary = Join-Path $outputDirectory 'daw-desktop.exe'
    [System.IO.File]::WriteAllText($binary, "current-$buildProfile-$env:DAW_TEST_SCENARIO")
    [System.IO.File]::WriteAllText((Join-Path $env:DAW_TEST_ROOT 'cargo-called'), 'yes')
    $global:LASTEXITCODE = 0
    if ($env:DAW_TEST_FAILURE -eq 'build') { $global:LASTEXITCODE = 8; return }
    if ($env:DAW_TEST_FAILURE -eq 'artifact') { return }
    if ($env:DAW_TEST_SCENARIO -eq 'drive') {
        New-PSDrive -Name FixtureOutput -PSProvider FileSystem -Root (Join-Path $env:DAW_TEST_ROOT 'outputs') -Scope Global | Out-Null
        $binary = Join-Path "FixtureOutput:/$buildProfile" 'daw-desktop.exe'
    }
    @{reason='compiler-artifact'; target=@{name='daw-desktop'}; executable=$binary} | ConvertTo-Json -Compress
}
$packager = Join-Path $env:DAW_TEST_ROOT 'tools/package_windows.ps1'
switch ($env:DAW_TEST_SCENARIO) {
    'before' { & $packager --local release }
    'after' { & $packager release --local }
    'default' { & $packager --local }
    'native' { & $packager -Profile release -Local }
    'drive' { & $packager release --local }
    'distribution' { & $packager release }
    'invalid' { & $packager fast --local }
}
''')
            env = dict(os.environ, DAW_TEST_ROOT=str(root), DAW_TEST_PYTHON=sys.executable, POWERSHELL_TELEMETRY_OPTOUT='1')

            def run(scenario, failure=''):
                return subprocess.run([POWERSHELL, '-NoLogo', '-NoProfile', '-File', str(wrapper)],
                                      env=dict(env, DAW_TEST_SCENARIO=scenario, DAW_TEST_FAILURE=failure),
                                      capture_output=True, text=True)

            for scenario in ('distribution', 'invalid'):
                result = run(scenario)
                self.assertNotEqual(result.returncode, 0)
                self.assertFalse((root / 'cargo-called').exists())
                if scenario == 'distribution':
                    self.assertIn('SOURCE_PACKAGING_CALLED', result.stderr)

            notices = json.loads((ROOT / 'tools/runtime_notices.json').read_text())['notices']
            for scenario in ('before', 'after', 'default', 'native', 'drive'):
                with self.subTest(scenario=scenario):
                    result = run(scenario)
                    self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                    profile = 'debug' if scenario == 'default' else 'release'
                    archive_path = root / f'outputs/{profile}/SoundDesk.zip'
                    with zipfile.ZipFile(archive_path) as archive:
                        names = archive.namelist()
                        self.assertIn('SoundDesk/SoundDesk.exe', names)
                        self.assertEqual(archive.read('SoundDesk/VERSION.txt'), b'2.15.37\n')
                        for name in names:
                            self.assertTrue(name.startswith('SoundDesk/'), name)
                            self.assertNotIn('\\', name)
                            self.assertFalse(any(part in ('', '.', '..') for part in name.split('/')), name)
                        self.assertEqual(archive.read('SoundDesk/licenses/' + extra_notice), b'exact fixture notice')
                        self.assertEqual(archive.read('SoundDesk/SoundDesk.exe'), f'current-{profile}-{scenario}'.encode())
                        self.assertIn(b'Local development build', archive.read('SoundDesk/LOCAL-BUILD.txt'))
                        self.assertEqual(archive.read('SoundDesk/LICENSE.txt'), (root / 'LICENSE').read_bytes())
                        self.assertEqual(archive.read('SoundDesk/licenses/SoundDesk-NOTICE.txt'), (root / 'NOTICE').read_bytes())
                        self.assertEqual(archive.read('SoundDesk/licenses/SoundDesk-BSD-2-Clause.txt'),
                                         (root / 'crates/audio-analysis/LICENSE').read_bytes())
                        for name in ('SoundDesk-source.zip', 'source-manifest.json', 'SOURCE-ACCESS.txt'):
                            self.assertNotIn('SoundDesk/' + name, archive.namelist())
                        for entry in notices:
                            if 'desktop' in entry['deliverables']:
                                payload = archive.read('SoundDesk/licenses/' + Path(entry['notice']).name)
                                self.assertEqual(hashlib.sha256(payload).hexdigest(), entry['sha256'])
            previous = (root / 'outputs/release/SoundDesk.zip').read_bytes()
            for failure in ('build', 'artifact', 'assembly'):
                if failure == 'assembly':
                    (root / 'LICENSE').unlink()
                result = run('after', failure)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual((root / 'outputs/release/SoundDesk.zip').read_bytes(), previous)
                self.assertFalse(list((root / 'outputs/release').glob('.daw-package-*')))


if __name__ == '__main__':
    unittest.main()
