# T-Q5 guide set: the 8 user-guide pictures (light theme, Thai) taken from an INVENTED sample folder,
# so no company file names, IPs, share names, drive labels or serial numbers reach the guide.
# ASCII only (rule 7b).
#
# Usage:  powershell -ExecutionPolicy Bypass -File scripts\qa_guide_shots.ps1 [-Exe <GolfDisk.exe>]
# Output: docs\screens\guide\{drives,folders,search,types,sizes,dups,network,about}.png
# Prints: GUIDE: <n>/8
param(
    [string]$Exe = '',
    [string]$Sample = 'D:\GolfDiskDemo'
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
$out = Join-Path $root 'docs\screens\guide'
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
        $a = @('--page', $p, '--theme', 'light', '--lang', 'th', '--shot', $png)
        if ($needScan -contains $p) { $a = @('--scan', $Sample) + $a }
        if ($p -eq 'dups') { $a += '--find-dups' }
        & $Exe @a | Out-Null
        if (-not (Test-Path $png)) { Write-Host "MISSING $p"; continue }
        # real machine data on these two pages: blur it (boxes are for the 1280x800 window)
        if ($p -eq 'drives') {
            python $py $png '346,408,520,430' '346,488,520,510' '346,568,520,590' '346,648,520,670' '346,728,520,750' '1160,616,1248,638'
        }
        if ($p -eq 'network') {
            python $py $png '274,188,796,566'
        }
        $ok++
    }
} finally {
    # remove only the sample we just created
    if ((Test-Path $Sample) -and ($Sample -like '*GolfDiskDemo*')) { Remove-Item $Sample -Recurse -Force }
    Remove-Item Env:\GOLFDISK_GUIDE_DIR -ErrorAction SilentlyContinue
}
Write-Host ("GUIDE: {0}/8" -f $ok)
if ($ok -eq 8) { exit 0 } else { exit 1 }
