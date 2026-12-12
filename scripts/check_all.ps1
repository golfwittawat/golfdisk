# GolfDisk full check: fmt + clippy + tests + release build + exe size + healthcheck.
# ASCII only (rule 7b). Prints one PASS/FAIL line per step and a final line:  SUMMARY: x/y
# Usage:  powershell -ExecutionPolicy Bypass -File scripts\check_all.ps1
#         add -Full to also run the slow ignored tests (C: scan, 100k files, release CLI no-delete build)
# Exit code: 0 when every step passed, 1 otherwise.
param(
    [switch]$Full,
    [int]$MaxExeMB = 25
)

$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$logDir = Join-Path $env:TEMP 'golfdisk-check'
New-Item -ItemType Directory -Force $logDir | Out-Null

$script:total = 0
$script:passed = 0

function Step([string]$name, [scriptblock]$body) {
    $script:total++
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $ok = $false
    $note = ''
    try {
        $r = & $body
        if ($r -is [string] -and $r.Length -gt 0) { $note = $r; $ok = $true }
        elseif ($r -eq $true) { $ok = $true }
    } catch {
        $note = $_.Exception.Message
    }
    $sw.Stop()
    $secs = [math]::Round($sw.Elapsed.TotalSeconds, 1)
    if ($ok) {
        $script:passed++
        Write-Host ("PASS  {0}  ({1}s) {2}" -f $name, $secs, $note)
    } else {
        Write-Host ("FAIL  {0}  ({1}s) {2}" -f $name, $secs, $note)
    }
}

# Run a command line through cmd so stderr never turns into PowerShell errors; keep the log.
function Run([string]$log, [string]$cmdline) {
    $path = Join-Path $logDir $log
    cmd /c "$cmdline > `"$path`" 2>&1"
    $code = $LASTEXITCODE
    if ($code -ne 0) {
        Write-Host "---- last lines of $log ----"
        Get-Content $path -Tail 25 | ForEach-Object { Write-Host $_ }
        Write-Host '----'
    }
    return $code
}

function LastMatch([string]$log, [string]$pattern) {
    $path = Join-Path $logDir $log
    $m = Select-String -Path $path -Pattern $pattern -AllMatches | ForEach-Object { $_.Line.Trim() }
    return ($m -join ' | ')
}

Step 'cargo fmt --check' {
    (Run 'fmt.log' 'cargo fmt --check') -eq 0
}

Step 'cargo clippy --all-targets -D warnings' {
    (Run 'clippy.log' 'cargo clippy --workspace --all-targets -- -D warnings') -eq 0
}

Step 'cargo clippy (test-hooks feature)' {
    (Run 'clippy2.log' 'cargo clippy -p golfdisk --all-targets --features test-hooks -- -D warnings') -eq 0
}

Step 'cargo test --workspace' {
    $code = Run 'test.log' 'cargo test --workspace'
    $res = Select-String -Path (Join-Path $logDir 'test.log') -Pattern '^test result:'
    $pass = 0; $fail = 0
    foreach ($l in $res) {
        if ($l.Line -match '(\d+) passed; (\d+) failed') { $pass += [int]$Matches[1]; $fail += [int]$Matches[2] }
    }
    if ($code -eq 0 -and $fail -eq 0) { return "passed=$pass failed=$fail" }
    return $false
}

if ($Full) {
    Step 'ignored tests (C: scan, 100k files, perf)' {
        $code = Run 'ignored.log' 'cargo test -p golfdisk-core --test t_c2_scan -- --ignored --nocapture'
        if ($code -eq 0) { return (LastMatch 'ignored.log' 'C: scan|SCAN100K') }
        return $false
    }
    Step 'release build has no delete switch' {
        $code = Run 'nodelete.log' 'cargo test -p golfdisk --test cli_no_delete -- --ignored'
        $code -eq 0
    }
}

Step 'cargo build --release' {
    (Run 'release.log' 'cargo build --release --workspace') -eq 0
}

$meta = $null
try { $meta = (cargo metadata --format-version 1 --no-deps 2>$null | ConvertFrom-Json) } catch { }
$exe = $null
if ($meta) { $exe = Join-Path $meta.target_directory 'release\GolfDisk.exe' }

Step "release exe size <= $MaxExeMB MB" {
    if (-not $exe -or -not (Test-Path $exe)) { return $false }
    $mb = [math]::Round((Get-Item $exe).Length / 1MB, 2)
    if ($mb -le $MaxExeMB) { return "$mb MB" }
    return $false
}

Step 'healthcheck: GolfDisk.exe --version' {
    if (-not $exe) { return $false }
    $out = (& $exe --version | Out-String).Trim()
    if ($out -match '^GolfDisk \d+\.\d+\.\d+') { return $out }
    return $false
}

Step 'healthcheck: --page drives --export txt' {
    if (-not $exe) { return $false }
    $tmp = Join-Path $env:TEMP 'golfdisk-check\drives.txt'
    Remove-Item $tmp -ErrorAction SilentlyContinue
    & $exe --page drives --export txt --out $tmp | Out-Null
    if ($LASTEXITCODE -ne 0) { return $false }
    if (-not (Test-Path $tmp)) { return $false }
    return ((Get-Content $tmp -Raw) -match 'C:')
}

Step 'release exe rejects --delete-dups (exit 2)' {
    if (-not $exe) { return $false }
    & $exe --delete-dups 2>$null | Out-Null
    $c1 = $LASTEXITCODE
    & $exe --yes 2>$null | Out-Null
    $c2 = $LASTEXITCODE
    return (($c1 -eq 2) -and ($c2 -eq 2))
}

Step 'scripts/*.ps1 are ASCII only (rule 7b)' {
    $bad = @()
    Get-ChildItem (Join-Path $root 'scripts') -Filter *.ps1 | ForEach-Object {
        $bytes = [IO.File]::ReadAllBytes($_.FullName)
        foreach ($b in $bytes) { if ($b -gt 127) { $bad += $_.Name; break } }
    }
    if ($bad.Count -eq 0) { return $true }
    return ('non-ASCII: ' + ($bad -join ', '))
}

Write-Host ''
Write-Host ("SUMMARY: {0}/{1}" -f $script:passed, $script:total)
if ($script:passed -eq $script:total) { exit 0 } else { exit 1 }
