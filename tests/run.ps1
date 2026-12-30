#requires -Version 7.0
[CmdletBinding()]
param(
    [switch]$Full,
    [switch]$AllScales,
    [switch]$Optimized,
    [switch]$Screenshots,
    [switch]$RefreshReference,
    [switch]$UiOnly
)
$ErrorActionPreference = 'Stop'
$oldEnv = @{}
foreach ($name in @('SLINT_SCALE_FACTOR','SLINT_BACKEND','AKARI_NATIVE_TEST_OUT','AKARI_TEST_SCREENSHOTS','AKARI_NATIVE_SIZE_MAP',
    'CARGO_TARGET_DIR','CARGO_ENCODED_RUSTFLAGS','CARGO_HOME','RUSTUP_HOME','AKARI_RC','Path')) {
    $oldEnv[$name] = [Environment]::GetEnvironmentVariable($name)
}
Push-Location
try {
    . "$PSScriptRoot\..\scripts\env.ps1"
    $settings = Get-AkariPackageSettings
    $env:CARGO_TARGET_DIR = $settings.TestTarget
    $env:AKARI_NATIVE_SIZE_MAP = $null
    $env:AKARI_NATIVE_TEST_OUT = $null
    $env:SLINT_SCALE_FACTOR = $null
    $env:SLINT_BACKEND = $null
    $out = $settings.Verify
    [void][IO.Directory]::CreateDirectory($out)
    $options = @('--offline','--locked','--features','small-package','--target','x86_64-pc-windows-msvc','-j','8')
    if ($RefreshReference) {
        $tsx = Join-Path $toolRoot 'node_modules\tsx\dist\cli.mjs'
        if (!(Test-Path -LiteralPath $tsx -PathType Leaf)) { throw "Missing tsx for V6 reference export: $tsx" }
        node $tsx --tsconfig tests/v6.config.json tests/export-v6.mts
        if ($LASTEXITCODE) { throw 'Could not refresh the V6 reference' }
    }
    if (-not $UiOnly) {
        cargo test @options --workspace --lib --bins --no-fail-fast -- --test-threads=1 --nocapture *> "$out\unit.log"
        $result = $LASTEXITCODE
        $summary = @(Select-String -LiteralPath "$out\unit.log" -Pattern '^test result:|Windows ICU Chinese|System ICU unavailable' | ForEach-Object { $_.Line })
        if ($result -ne 0 -or !$summary.Count) {
            Get-Content -LiteralPath "$out\unit.log" -Tail 35
            throw "Offline test failure. See $out\unit.log"
        }
        $summary
    }
    if (!($Full -or $AllScales -or $Screenshots -or $UiOnly -or $Optimized)) { return }
    if ($Optimized) {
        $options += @('--profile','portable')
        $out = Join-Path $out 'portable'
        [void][IO.Directory]::CreateDirectory($out)
    }

    # Cargo reports the exact executable for the current sources. Never pick a stale file by date.
    cargo test @options --test ui_offline --no-run --message-format=json-render-diagnostics > "$out\artifacts.jsonl" 2> "$out\ui-build.log"
    if ($LASTEXITCODE) {
        Get-Content -LiteralPath "$out\ui-build.log" -Tail 30
        throw 'Could not compile offline UI tests'
    }
    $runners = @(Get-Content -LiteralPath "$out\artifacts.jsonl" |
        Where-Object { $_.Contains('ui_offline') } | ConvertFrom-Json |
        Where-Object { $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'ui_offline' -and $_.executable } |
        ForEach-Object { $_.executable })
    if ($runners.Count -ne 1 -or !(Test-Path -LiteralPath $runners[0] -PathType Leaf)) { throw 'Missing UI test binary' }
    $env:AKARI_TEST_SCREENSHOTS = if ($Screenshots) { '1' } else { $null }
    $cases = @('default-1','software-1')
    if ($AllScales) { $cases += @('default-1.25','default-1.5') }
    foreach ($case in $cases) {
        $backend, $scale = $case.Split('-')
        $env:SLINT_SCALE_FACTOR = $scale
        $env:AKARI_NATIVE_TEST_OUT = "$out\$case"
        [void][IO.Directory]::CreateDirectory($env:AKARI_NATIVE_TEST_OUT)
        $status = "$env:AKARI_NATIVE_TEST_OUT\status.txt"
        [IO.File]::WriteAllText($status,'')
        $launch = @{
            FilePath=$runners[0]; WorkingDirectory=$env:AKARI_NATIVE_TEST_OUT
            PassThru=$true; Wait=$true; WindowStyle='Hidden'
            RedirectStandardError="$out\$case.err"
        }
        if ($backend -eq 'software') { $launch.ArgumentList = @('--software') }
        $p = Start-Process @launch
        $lines = Get-Content -LiteralPath $status
        if ($p.ExitCode -ne 0 -or !($lines -match '^PASS ')) {
            $lines
            Get-Content -LiteralPath "$out\$case.err" -Tail 8
            throw "Offline window checks failed for $case ($($p.ExitCode)). Reports in $out"
        }
        Write-Output "PASS $case  $status"
    }
} finally {
    foreach ($name in $oldEnv.Keys) { [Environment]::SetEnvironmentVariable($name, $oldEnv[$name]) }
    Pop-Location
}
