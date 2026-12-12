# T-Q5 guide set: the 8 user-guide pictures (light theme, Thai) taken from an INVENTED sample folder,
# so no company file names, IPs, share names, drive labels or serial numbers reach the guide.
# ASCII only (rule 7b).
#
# Usage:  powershell -ExecutionPolicy Bypass -File scripts\qa_guide_shots.ps1 [-Exe <GolfDisk.exe>] [-Theme light|dark]
# Output: docs\screens\guide\{drives,folders,search,types,sizes,dups,network,about}.png
# Prints: GUIDE: <n>/8
param(
    [string]$Exe = '',
    [string]$Sample = 'D:\GolfDiskDemo',
    [ValidateSet('light', 'dark')] [string]$Theme = 'light'
)

$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
if (-not $Exe) {
    $meta = cargo metadata --format-version 1 --no-deps | ConvertFrom-Json
    $Exe = Join-Path $meta.target_directory 'release\GolfDisk.exe'
}
if (-not (Test-Path $Exe)) { throw "GolfDisk.exe not found: $Exe" }
$py = Join-Path $root 'crates\core\tests\py\blur_regions.py'
# light = the guide set; dark = extra pictures for the README gallery
$out = if ($Theme -eq 'light') { Join-Path $root 'docs\screens\guide' } else { Join-Path $root 'docs\screens\dark' }
New-Item -ItemType Directory -Force $out | Out-Null

# 1. build the sample folder (only ever created fresh, only removed when it is the one we made)
if (Test-Path $Sample) { throw "$Sample already exists; remove it or pass -Sample" }
$env:GOLFDISK_GUIDE_DIR = $Sample
cargo test -p golfdisk-core --test guide_sample -- --ignored 2>&1 | Out-Null
if (-not (Test-Path $Sample)) { throw 'sample folder was not created' }

$ok = 0
try {
    $needScan = 'folders', 'search', 'types', 'sizes', 'dups'
    foreach ($p in 'drives', 'folders', 'search', 'types', 'sizes', 'dups', 'network', 'about') {
        $png = Join-Path $out "$p.png"
        Remove-Item $png -ErrorAction SilentlyContinue
        $a = @('--page', $p, '--theme', $Theme, '--lang', 'th', '--shot', $png)
        if ($needScan -contains $p) { $a = @('--scan', $Sample) + $a }
        if ($p -eq 'dups') { $a += '--find-dups' }
        & $Exe @a | Out-Null
        if (-not (Test-Path $png)) { Write-Host "MISSING $p"; continue }
        # Blur real machine data (drives, network) and every file/folder name and path
        # (CEO asked 12 Dec 2026). Boxes are for the 1280 px wide window, top-anchored.
        $pathBar = '365,16,661,42'
        $boxes = switch ($p) {
            'drives'  { @('332,408,520,430', '332,488,520,510', '332,568,520,590', '332,648,520,670', '332,728,520,750', '1160,616,1248,638') }
            'network' { @('274,188,796,566') }
            'folders' { @($pathBar, '240,214,352,234', '250,284,466,524', '968,562,1140,698') }
            'search'  { @($pathBar, '280,242,540,712', '544,242,800,712') }
            'types'   { @($pathBar) }
            'sizes'   { @($pathBar) }
            'dups'    { @($pathBar, '278,350,412,374', '278,384,640,474', '278,493,408,517', '278,526,640,586') }
            default   { @() }
        }
        if ($boxes.Count) { python $py $png @boxes }
        $ok++
    }
} finally {
    # remove only the sample we just created
    if ((Test-Path $Sample) -and ($Sample -like '*GolfDiskDemo*')) { Remove-Item $Sample -Recurse -Force }
    Remove-Item Env:\GOLFDISK_GUIDE_DIR -ErrorAction SilentlyContinue
}
Write-Host ("GUIDE: {0}/8" -f $ok)
if ($ok -eq 8) { exit 0 } else { exit 1 }
