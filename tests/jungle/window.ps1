#requires -Version 7.0
[CmdletBinding()]
param([switch]$Probe, [switch]$Collect, [switch]$CheckClient)
$ErrorActionPreference='Stop'
$prior=@{}
foreach ($k in 'CARGO_HOME','RUSTUP_HOME','Path','CARGO_TARGET_DIR','CARGO_ENCODED_RUSTFLAGS','AKARI_RC','AKARI_MATCH_REVIEW','AKARI_WINDOW_SUBJECT'){
    $prior[$k]=[Environment]::GetEnvironmentVariable($k)
}
Push-Location
try {
    . "$PSScriptRoot\..\..\scripts\env.ps1"
    $env:CARGO_TARGET_DIR=(Get-AkariPackageSettings).TestTarget
    $opts=@('--locked','--offline','--target','x86_64-pc-windows-msvc','--features','small-package','-j','7')
    $dir=Join-Path $root '.build\jungle-200'
    $file=Join-Path $dir 'sample.json'
    if($Probe){
        foreach($case in 'probe_pages','extended_pages'){
            cargo test @opts --test history_read -- "expanded::$case" --exact --ignored --nocapture
            if ($LASTEXITCODE) {throw "Probe failed for $case"}
        }
    }
    if($CheckClient){
        cargo test @opts --bin akari-native -- checks::replay::depth::check_live_archive --exact --ignored --nocapture
        if($LASTEXITCODE){throw 'Live history check failed'}
    }
    if(($Probe -or $CheckClient) -and !$Collect){return}
    if($Collect){
        if(Test-Path -LiteralPath $file){
            $backup=Join-Path $dir (Get-FileHash -LiteralPath $file).Hash
            [void][IO.Directory]::CreateDirectory($backup)
            Get-ChildItem -LiteralPath $dir -File -Filter '*.json' | Copy-Item -Destination $backup
        }
        $env:AKARI_WINDOW_SUBJECT=$null
        cargo test @opts --test history_read -- expanded::collect --exact --ignored --nocapture
        if($LASTEXITCODE){throw 'Incomplete import, see the last successful sample backup.'}
    }
    if(!(Test-Path -LiteralPath $file)){throw 'Local sample missing. See tests/README.md.'}
    $old=Join-Path $root '.build\jungle-replay\series.json'
    $labels=Join-Path $root '.build\jungle-replay\review.json'
    $env:AKARI_MATCH_REVIEW=$null
    if((Test-Path -LiteralPath $old) -and (Test-Path -LiteralPath $labels)){
        if((Get-Content -LiteralPath $labels -Raw|ConvertFrom-Json).sig -eq (Get-FileHash -LiteralPath $old).Hash){
            $env:AKARI_MATCH_REVIEW='1'
        }
    }
    cargo test @opts --bin akari-native -- checks::replay::window::compare --exact --ignored --nocapture
    if($LASTEXITCODE){throw 'Window comparison failed'}
    cargo test @opts --bin akari-native -- checks::replay::window::forecast::evaluate --exact --ignored --nocapture
    if($LASTEXITCODE){throw 'Timed forecast comparison failed'}
    cargo test @opts --bin akari-native -- checks::replay::window::clock_replay::evaluate --exact --ignored --nocapture
    if($LASTEXITCODE){throw 'Automatic clock comparison failed'}
    cargo test @opts --bin akari-native -- checks::replay::window::clock_replay::context_replay::evaluate --exact --ignored --nocapture
    if($LASTEXITCODE){throw 'Public event comparison failed'}
    Get-FileHash -LiteralPath $file | Select-Object -ExpandProperty Hash
} finally {
    foreach ($k in $prior.Keys) { [Environment]::SetEnvironmentVariable($k,$prior[$k]) }
    Pop-Location
}
