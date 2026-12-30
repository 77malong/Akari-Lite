$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root
$toolRoot = Join-Path $root '.build'
$toolchainBin = Join-Path $toolRoot 'rustup\toolchains\stable-x86_64-pc-windows-msvc\bin'
if (Test-Path -LiteralPath "$toolchainBin\cargo.exe" -PathType Leaf) {
    $env:CARGO_HOME = Join-Path $toolRoot 'cargo'
    $env:RUSTUP_HOME = Join-Path $toolRoot 'rustup'
    $env:Path = "$toolchainBin;$env:CARGO_HOME\bin;$toolRoot;$env:Path"
}
if (-not $env:CARGO_HOME) { $env:CARGO_HOME = "$HOME\.cargo" }
if (-not $env:RUSTUP_HOME) { $env:RUSTUP_HOME = "$HOME\.rustup" }
$env:CARGO_TARGET_DIR="$root\.build\target"
$env:CARGO_ENCODED_RUSTFLAGS=@("--remap-path-prefix=$env:USERPROFILE=/user","--remap-path-prefix=$root=.","--remap-path-prefix=$env:CARGO_HOME=/cargo","--remap-path-prefix=$env:RUSTUP_HOME=/rustup","-Ctarget-feature=+crt-static") -join [char]31
$env:AKARI_RC=(Get-ChildItem -Path "$([Environment]::GetFolderPath('ProgramFilesX86'))\Windows Kits\10\bin\*\x64\rc.exe" -File | Sort-Object FullName | Select-Object -Last 1).FullName
$seven = Join-Path $toolRoot 'node_modules\7zip-bin\win\x64\7za.exe'

function Get-AkariPackageSettings([switch]$Mini) {
    # The portable profile is now standard. Keep -Mini compatible with old commands.
    $manifest = Get-Content -Raw -LiteralPath "$root\Cargo.toml"
    if ($manifest -notmatch '(?ms)^\[package\]\s*\r?\n(?:(?!^\[).)*?^version\s*=\s*"(\d+\.\d+\.\d+)"') {
        throw 'Missing package version in Cargo.toml'
    }
    $version = $Matches[1]
    $trial = Join-Path $root '.build\opt031'
    [pscustomobject]@{
        Version = $version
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
