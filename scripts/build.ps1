# GolfDisk release build. ASCII only (rule 7b).
# Usage: powershell -ExecutionPolicy Bypass -File scripts\build.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$cargoToml = Get-Content (Join-Path $root 'Cargo.toml') -Raw
$m = [regex]::Match($cargoToml, '(?m)^\s*version\s*=\s*"([0-9][^"]*)"')
if (-not $m.Success) { throw 'version not found in Cargo.toml' }
$version = $m.Groups[1].Value
Write-Host "GolfDisk version $version"

# Release for sharing: hide local paths (user profile, project folder) that library panic
# messages would otherwise embed. Own target dir so normal dev builds keep their cache.
$meta = cargo metadata --format-version 1 --no-deps | ConvertFrom-Json
$distTarget = Join-Path $meta.target_directory 'dist-build'
# CARGO_ENCODED_RUSTFLAGS (0x1f separated) because the project path may contain spaces.
$oldFlags = $env:CARGO_ENCODED_RUSTFLAGS
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~" + [char]0x1f + "--remap-path-prefix=$root=golfdisk"
try {
    cargo build --release --workspace --target-dir $distTarget
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $oldFlags
}
$exe = Join-Path $distTarget 'release\GolfDisk.exe'
$text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe))
foreach ($leak in @($env:USERPROFILE, $root)) {
    if ($text.Contains($leak)) { throw "release exe still contains a local path: $leak" }
}
if (-not (Test-Path $exe)) { throw "missing $exe (binary name must be GolfDisk)" }

$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force $dist | Out-Null
Copy-Item $exe (Join-Path $dist 'GolfDisk.exe') -Force

$out = (& (Join-Path $dist 'GolfDisk.exe') --version | Out-String).Trim()
if (-not $out) { throw 'GolfDisk.exe --version printed nothing' }
Write-Host "dist\GolfDisk.exe -> $out"
$size = [math]::Round((Get-Item (Join-Path $dist 'GolfDisk.exe')).Length / 1MB, 2)
Write-Host "size: $size MB"
Write-Host "BUILD: OK $version"
