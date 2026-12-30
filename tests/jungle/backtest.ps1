#requires -Version 7.0
param([switch]$Collect,[switch]$Coordinates)
$ErrorActionPreference = 'Stop'
$prior = @{}
foreach ($k in 'CARGO_HOME','RUSTUP_HOME','Path','CARGO_TARGET_DIR','CARGO_ENCODED_RUSTFLAGS','AKARI_RC','AKARI_JG_REVIEW'){
    $prior[$k] = [Environment]::GetEnvironmentVariable($k)
}
Push-Location
try {
    . "$PSScriptRoot\..\..\scripts\env.ps1"
    $env:CARGO_TARGET_DIR = (Get-AkariPackageSettings).TestTarget
    $opts = @('--locked','--offline','--target','x86_64-pc-windows-msvc','--features','small-package','-j','7')
    $dir = Join-Path $root '.build\jungle-replay'
    $inputFile = Join-Path $dir 'series.json'
    $labels = Join-Path $dir 'review.json'
    if ($Collect) {
        if (Test-Path -LiteralPath $inputFile) {
            $archive = Join-Path $dir (Get-FileHash -LiteralPath $inputFile).Hash
            [void][IO.Directory]::CreateDirectory($archive)
            Get-ChildItem -LiteralPath $dir -File -Filter '*.json' | Copy-Item -Destination $archive
        }
        cargo test @opts --test history_read -- read_finished --exact --ignored --nocapture
        if ($LASTEXITCODE) { throw 'History unavailable' }
    }
    if (!(Test-Path -LiteralPath $inputFile)) { throw 'No local history. See tests/README.md.' }
    $env:AKARI_JG_REVIEW = $null
    if (!$Coordinates -and (Test-Path -LiteralPath $labels)) {
        $match = (Get-Content -Raw -LiteralPath $labels | ConvertFrom-Json).sig -eq (Get-FileHash -LiteralPath $inputFile).Hash
        if ($match) { $env:AKARI_JG_REVIEW = '1' }
        else { Write-Warning 'Labels refer to another snapshot. Using independent coordinate proxy.' }
    }
    cargo test @opts --bin akari-native checks::replay::historical_comparison -- --ignored --nocapture --exact
    if ($LASTEXITCODE) { throw 'Comparison failed' }
} finally {
    foreach ($k in $prior.Keys) { [Environment]::SetEnvironmentVariable($k,$prior[$k]) }
    Pop-Location
}
