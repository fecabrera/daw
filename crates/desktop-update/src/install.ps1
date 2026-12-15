$ErrorActionPreference = 'Stop'
$work = $env:SOUNDDESK_UPDATE_WORK
$target = $env:SOUNDDESK_UPDATE_TARGET
$replacement = Join-Path $work 'SoundDesk'
$backup = Join-Path $work 'previous'
$process = Get-Process -Id ([int]$env:SOUNDDESK_UPDATE_PID) -ErrorAction SilentlyContinue
if ($process -and !$process.WaitForExit(120000)) { exit 1 }
$lock = Join-Path $target '.sounddesk-install-lock'
New-Item -ItemType Directory -Path $lock | Out-Null
try {
    if ((Get-Content -Raw -LiteralPath (Join-Path $target 'VERSION.txt')).Trim() -ne $env:SOUNDDESK_UPDATE_CURRENT) {
        throw 'The installed SoundDesk version changed before the update could run.'
    }
    New-Item -ItemType Directory -Path $backup | Out-Null
    $entries = @('SoundDesk.exe', 'licenses', 'LICENSE.txt', 'SOURCE-ACCESS.txt', 'SoundDesk-source.zip', 'source-manifest.json', 'VERSION.txt')
    $published = @()
    $old = @()
    try {
        foreach ($item in $entries) {
            $source = Join-Path $replacement $item
            $destination = Join-Path $target $item
            if (!(Test-Path -LiteralPath $source)) { continue }
            if (Test-Path -LiteralPath $destination) {
                Move-Item -LiteralPath $destination -Destination (Join-Path $backup $item)
                $old += $item
            }
            Move-Item -LiteralPath $source -Destination $destination
            $published += $item
        }
    } catch {
        foreach ($item in $published) {
            Move-Item -LiteralPath (Join-Path $target $item) -Destination (Join-Path $replacement $item)
        }
        foreach ($item in $old) {
            Move-Item -LiteralPath (Join-Path $backup $item) -Destination (Join-Path $target $item)
        }
        throw
    }
} finally {
    Remove-Item -LiteralPath $lock
}
Set-Location -LiteralPath $target
if ($env:SOUNDDESK_UPDATE_RESTART -eq 'yes') {
    Start-Process -FilePath (Join-Path $target $env:SOUNDDESK_UPDATE_LAUNCHER)
}
# The log is still open on Windows. Remove the backup and retain the small log.
Get-ChildItem -LiteralPath $work | Where-Object { $_.Name -ne 'install.log' } |
    Remove-Item -Recurse -Force
