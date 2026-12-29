$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root
$lite = Join-Path (Split-Path -Parent $root) 'Akari-Lite'
$shared = Join-Path $lite '.build'
if (Test-Path -LiteralPath "$shared\rustup\toolchains\stable-x86_64-pc-windows-msvc\bin\cargo.exe") {
    $env:CARGO_HOME = "$shared\cargo"
    $env:RUSTUP_HOME = "$shared\rustup"
    $env:Path = "$shared\rustup\toolchains\stable-x86_64-pc-windows-msvc\bin;$shared\cargo\bin;$env:Path"
}
if (-not $env:CARGO_HOME) { $env:CARGO_HOME = "$HOME\.cargo" }
if (-not $env:RUSTUP_HOME) { $env:RUSTUP_HOME = "$HOME\.rustup" }
$env:CARGO_TARGET_DIR="$root\.build\target"
$env:CARGO_ENCODED_RUSTFLAGS=@("--remap-path-prefix=$env:USERPROFILE=/user","--remap-path-prefix=$root=.","--remap-path-prefix=$env:CARGO_HOME=/cargo","--remap-path-prefix=$env:RUSTUP_HOME=/rustup","-Ctarget-feature=+crt-static") -join [char]31
$env:AKARI_RC=(Get-ChildItem -Path "$([Environment]::GetFolderPath('ProgramFilesX86'))\Windows Kits\10\bin\*\x64\rc.exe" -File | Sort-Object FullName | Select-Object -Last 1).FullName
$seven="$lite\node_modules\7zip-bin\win\x64\7za.exe"

function Get-AkariPackageSettings([switch]$Mini) {
    # The portable profile is now standard. Keep -Mini compatible with old commands.
    $version = '0.3.1'
    $trial = Join-Path $root '.build\opt031'
    [pscustomobject]@{
        Base = "Akari-Native-$version-Win-x64"
        Profile = 'portable'
        CargoOptions = @('--profile','portable','--features','small-package')
        Target = Join-Path $trial 'target'
        TestTarget = Join-Path $trial 'tests'
        Docs = Join-Path $root "docs\$version"
        Checksums = Join-Path $root "release\SHA256SUMS-$version.txt"
        Compression = @('-mmt=2','-m0=lzma2:fb=273:mc=512:mf=bt4')
        Verify = Join-Path $trial 'reports'
    }
}
