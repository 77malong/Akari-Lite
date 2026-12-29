#requires -Version 7.0
param(
    [Parameter(Mandatory)][string]$Folder,
    [string]$Reference
)
$ErrorActionPreference = 'Stop'
$expected = @('Akari-Native.exe','使用说明.txt','兼容启动.cmd','THIRD-PARTY.txt')
$entries = @(Get-ChildItem -LiteralPath $Folder -Force)
$diff = Compare-Object -ReferenceObject $expected -DifferenceObject @($entries.Name) -CaseSensitive
if ($diff -or ($entries | Where-Object { $_.PSIsContainer -or $_.Length -eq 0 })) {
    throw "Unexpected or missing distribution files in $Folder. $($entries.Name -join ', ')"
}
if ($Reference) {
    foreach ($n in $expected) {
        if ((Get-FileHash -LiteralPath "$Folder\$n").Hash -ne (Get-FileHash -LiteralPath "$Reference\$n").Hash) {
            throw "Mismatched $n in $Folder"
        }
    }
    Write-Output 'PASS four archived files match the staging hashes'
    return
}
$bytes = [IO.File]::ReadAllBytes("$Folder\Akari-Native.exe")
$program = [Text.Encoding]::UTF8.GetString($bytes)
foreach ($marker in @('--self-test','--demo','AKARI_NATIVE_TEST_OUT','AKARI_TEST_SCREENSHOTS','PASS settings=',
                      'demo bench swap','风过河谷#2100','离线演示','已模拟换人','物理 319    魔法 204')) {
    if ($program.Contains($marker)) { throw "Found embedded test code or fixture in release executable ($marker)" }
}
# Binary samples at offset 200 of each ICU4X 2.4.0 dictionary in the previous Mini build.
# Latin-1 preserves every byte. Recheck the fingerprints if the locked ICU data version changes.
$binary = [Text.Encoding]::Latin1.GetString($bytes)
foreach ($hex in @(
    '04009d9f3000715c9f8011180b7d14006b860a006b86f880',
    '1718191a1b1c1d1e262c2d2e2f303132363b3c3d3f000002',
    '02040507090a0b0c0e0f101113141617181a1b1c1f202122',
    '9bb4f0fcff29381880c6303133343a3c070f2d3034062434',
    '2223242628292a2c2f30313233343537383f41464748494a'
)) {
    if ($binary.Contains([Text.Encoding]::Latin1.GetString([Convert]::FromHexString($hex)))) {
        throw 'Bundled segmentation dictionary found in the executable'
    }
}
if (!$program.Contains('ubrk_open') -or !$program.Contains('ubrk_next')) { throw 'Chinese word segmenter is missing' }
Write-Output 'PASS release file list, no test markers or bundled dictionary fingerprints, Chinese adapter present'
