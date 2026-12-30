#requires -version 7.0
param([switch]$SkipBuild,[switch]$Mini,[switch]$NoUpload)
. "$PSScriptRoot\env.ps1"
$settings=Get-AkariPackageSettings -Mini:$Mini
$env:CARGO_TARGET_DIR=$settings.Target
$cargoOptions=$settings.CargoOptions
$compression=$settings.Compression
if (!(Test-Path -LiteralPath $seven)) { $seven=(Get-Command 7z.exe).Source }
$env:AKARI_NATIVE_SIZE_MAP = '1'
if (-not $SkipBuild) {
    cargo build @cargoOptions --bin akari-native --offline --locked --target x86_64-pc-windows-msvc -j 8
    if ($LASTEXITCODE){throw 'Release build failed'}
}
$base=$settings.Base
$release=Join-Path $root 'release'
$destination=Join-Path $release $base
$staging=Join-Path $env:CARGO_TARGET_DIR ("pack-" + [guid]::NewGuid().ToString("N"))
$dist=Join-Path $staging 'files'
[void][IO.Directory]::CreateDirectory($dist)
[void][IO.Directory]::CreateDirectory($staging)
$files=@('Akari-Native.exe','使用说明.txt','兼容启动.cmd','THIRD-PARTY.txt')
$sourceExe="$env:CARGO_TARGET_DIR\x86_64-pc-windows-msvc\$($settings.Profile)\akari-native.exe"
if ((Get-Item -LiteralPath $sourceExe).VersionInfo.FileVersion -cne $settings.Version) {
    throw 'EXE version differs from Cargo.toml. Rebuild without -SkipBuild.'
}
& "$PSScriptRoot\inspect.ps1" $sourceExe
Copy-Item -LiteralPath $sourceExe -Destination "$dist\Akari-Native.exe"
$instructions=[IO.File]::ReadAllText("$root\使用说明.txt")
[IO.File]::WriteAllText("$dist\使用说明.txt",$instructions.Replace("`r`n","`n").Replace("`n","`r`n"),[Text.UTF8Encoding]::new($true))
& "$PSScriptRoot\notices.ps1" "$dist\THIRD-PARTY.txt"
[IO.File]::WriteAllLines("$dist\兼容启动.cmd",@('@echo off','start "" "%~dp0Akari-Native.exe" --software'),[Text.Encoding]::ASCII)
& "$root\tests\package.ps1" -Folder $dist
$sz="$staging\$base.7z"
$zip="$staging\$base.zip"
Push-Location -LiteralPath $dist
try {
    & $seven a -sccUTF-8 -t7z -mx=9 @compression -ms=on -mtc=off -mta=off -mtm=off $sz @files
    if($LASTEXITCODE){throw '7z packaging failed'}
    $z=[IO.Compression.ZipFile]::Open($zip,[IO.Compression.ZipArchiveMode]::Create,[Text.Encoding]::UTF8)
    try{
        foreach ($file in $files){
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($z,(Join-Path $dist $file),$file,[IO.Compression.CompressionLevel]::SmallestSize)
        }
    } finally { $z.Dispose() }
} finally { Pop-Location }
function Test-PortableBuild([string]$Kind){
    $extracted="$staging\$Kind"
    if($Kind -eq 'zip'){
        [IO.Compression.ZipFile]::ExtractToDirectory($zip,$extracted)
    } else {
        & $seven x -sccUTF-8 $sz "-o$extracted" -y
        if ($LASTEXITCODE) {throw '7z extraction failed'}
    }
    & "$root\tests\package.ps1" -Folder $extracted -Reference $dist
}
Test-PortableBuild 7z
Test-PortableBuild zip
[void][IO.Directory]::CreateDirectory($destination)
foreach ($name in $files) { Copy-Item -LiteralPath "$dist\$name" -Destination $destination }
Copy-Item -LiteralPath $sz,$zip -Destination $release
$paths=@("$release\$base.7z","$release\$base.zip","$destination\Akari-Native.exe")
Get-FileHash -LiteralPath $paths -Algorithm SHA256 | ForEach-Object { $_.Hash.ToLowerInvariant()+'  '+[IO.Path]::GetFileName($_.Path) } |Set-Content -LiteralPath $settings.Checksums -Encoding ascii
Get-Content -LiteralPath $settings.Checksums
Get-Item -LiteralPath $paths|Select-Object Name,Length
Get-ChildItem -LiteralPath $dist -File|Measure-Object -Sum -Property Length|Select-Object Count,Sum

# Keep credentials and deployment settings off Git and out of the package.
$publishConfig = Join-Path $root 'akari-native.publish.json'
if (!$NoUpload -and (Test-Path -LiteralPath $publishConfig -PathType Leaf)) {
    & "$PSScriptRoot\publish.ps1" -Archive $paths[0] -Checksums $settings.Checksums -Config $publishConfig
} else {
    Write-Output 'Local package only. Automatic upload disabled or not configured.'
}
