# GolfDisk packaging: portable zip + Inno Setup installer. ASCII only (rule 7b).
# Usage: powershell -ExecutionPolicy Bypass -File scripts\package.ps1 [-SkipBuild]
param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if (-not $SkipBuild) {
    & (Join-Path $PSScriptRoot 'build.ps1')
    if ($LASTEXITCODE -ne 0) { throw 'build failed' }
}

$cargoToml = Get-Content (Join-Path $root 'Cargo.toml') -Raw
$version = [regex]::Match($cargoToml, '(?m)^\s*version\s*=\s*"([0-9][^"]*)"').Groups[1].Value
$dist = Join-Path $root 'dist'
$exe = Join-Path $dist 'GolfDisk.exe'
if (-not (Test-Path $exe)) { throw 'dist\GolfDisk.exe missing - run build.ps1' }

# Stage folder: exe + README + license texts (used by zip and installer)
$stage = Join-Path $dist 'stage'
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force (Join-Path $stage 'licenses') | Out-Null
Copy-Item $exe $stage
Copy-Item (Join-Path $root 'README.md') $stage
Copy-Item (Join-Path $root 'docs\user-guide.md') $stage
Copy-Item (Join-Path $root 'docs\third-party-licenses.md') (Join-Path $stage 'licenses')
$guideImg = Join-Path $root 'docs\screens\guide'
if (Test-Path $guideImg) {
    New-Item -ItemType Directory -Force (Join-Path $stage 'screens\guide') | Out-Null
    Copy-Item (Join-Path $guideImg '*.png') (Join-Path $stage 'screens\guide') -Force
}
foreach ($f in @('crates\app\assets\fonts\OFL.txt', 'LICENSE')) {
    $p = Join-Path $root $f
    if (Test-Path $p) { Copy-Item $p (Join-Path $stage 'licenses') -Force }
}
if (-not (Test-Path (Join-Path $stage 'licenses\OFL.txt'))) { throw 'OFL.txt not found (Sarabun font license)' }
if (-not (Test-Path (Join-Path $stage 'licenses\LICENSE'))) {
    throw 'LICENSE not found (MIT license file at the repo root)'
}

# Portable zip
$zip = Join-Path $dist "GolfDisk-$version-portable.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip
Write-Host "zip: $zip"

# Installer
$iscc = Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'
if (-not (Test-Path $iscc)) { $iscc = 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe' }
if (-not (Test-Path $iscc)) { throw 'ISCC.exe not found (install Inno Setup 6)' }
& $iscc "/DAppVersion=$version" (Join-Path $root 'installer\golfdisk.iss')
if ($LASTEXITCODE -ne 0) { throw 'ISCC failed' }
$setup = Join-Path $dist "GolfDisk-Setup-$version.exe"
if (-not (Test-Path $setup)) { throw "missing $setup" }
Write-Host "setup: $setup"
Write-Host "PACKAGE: OK $version"
