# Render the README / GitHub pictures from HTML with headless Edge. ASCII only (rule 7b).
# Usage:  powershell -ExecutionPolicy Bypass -File scripts\make_brand.ps1
# Input:  docs\brand\banner.html, docs\brand\logo.html (they use docs\screens\* and the Sarabun font)
# Output: docs\brand\banner.png (1280x640), docs\brand\logo.png (256x256)
# Prints: BRAND: <n>/2
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$brand = Join-Path $root 'docs\brand'
$edge = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
if (-not (Test-Path $edge)) { $edge = 'C:\Program Files\Microsoft\Edge\Application\msedge.exe' }
if (-not (Test-Path $edge)) { throw 'Microsoft Edge not found' }

# Start-Process does not quote arguments: the URL is %20-encoded and the output path quoted.
# separate, throw-away profile so the user's Edge is never touched
$profileDir = Join-Path $env:TEMP 'golfdisk-brand-edge'
$ok = 0
foreach ($job in @(@('banner', '1280,640'), @('logo', '256,256'))) {
    $name = $job[0]
    $html = ((Join-Path $brand "$name.html") -replace '\\', '/') -replace ' ', '%20'
    $png = Join-Path $brand "$name.png"
    Remove-Item $png -ErrorAction SilentlyContinue
    $edgeArgs = @(
        '--headless=new', '--disable-gpu', '--hide-scrollbars', '--no-first-run',
        "--user-data-dir=$profileDir", '--allow-file-access-from-files',
        '--default-background-color=00000000', '--virtual-time-budget=3000',
        "--window-size=$($job[1])", ('--screenshot="' + $png + '"'), "file:///$html"
    )
    $p = Start-Process -FilePath $edge -ArgumentList $edgeArgs -Wait -PassThru -WindowStyle Hidden
    if ((Test-Path $png) -and $p.ExitCode -eq 0) { $ok++ } else { Write-Host "MISSING $name (exit $($p.ExitCode))" }
}
Remove-Item $profileDir -Recurse -Force -ErrorAction SilentlyContinue
Write-Host ("BRAND: {0}/2" -f $ok)
if ($ok -eq 2) { exit 0 } else { exit 1 }
