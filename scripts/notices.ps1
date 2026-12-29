param([Parameter(Mandatory)][string]$Destination)
$ErrorActionPreference = 'Stop'
$catalog=[System.Collections.Generic.SortedDictionary[string,string]]::new()
$texts=[ordered]@{}
function Add-NoticeFile([string]$Component,[string]$FileName){
    $body=[IO.File]::ReadAllText($FileName).Replace("`r`n","`n").Trim()
    if (-not $texts.Contains($body)) { $texts[$body]=[Collections.Generic.List[string]]::new() }
    $texts[$body].Add($Component)
}
Add-NoticeFile 'League Akari 1.5.1 / Hanxven' "$pwd\vendor\AKARI-LICENSE"
Add-NoticeFile 'winer/lcu @ 05240c15bfb9d3f2143d2036360b4a46802a4f15' "$pwd\vendor\lcu\LICENSE"
Add-NoticeFile 'Microsoft Fluent UI System Icons / Copyright Microsoft Corporation. Ant Design Icons / Copyright Ant Group Co., Ltd. MIT terms apply as below.' "$pwd\vendor\icons-MIT"
Add-NoticeFile 'parley_engine-0.12.0 (modified)' "$pwd\vendor\parley_engine\LICENSE-MIT"
$registry=Get-ChildItem -Directory -LiteralPath "$env:CARGO_HOME\registry\src"
$deps=cargo tree --locked --offline -e normal --prefix none --format '{p}|{l}'
if($LASTEXITCODE){throw 'Could not enumerate Rust dependencies'}
foreach($line in $deps) {
    if ($line -notmatch '^([\w-]+) v([^ |]+)(?: \([^)]*\))?\|(.+)$') {continue}
    $key=$Matches[1]+'-'+$Matches[2]
    $license=$Matches[3].Replace(' (*)','')
    if($catalog.ContainsKey($key)){continue}
    $catalog[$key]=$license
    foreach($base in $registry){
        $path=Join-Path $base.FullName $key
        if(-not (Test-Path -LiteralPath $path)){continue}
        foreach($notice in (Get-ChildItem -LiteralPath $path -File)){
            if($notice.Name -match '^(license|licence|copying|notice|copyright)([-_.]|$)'){
                Add-NoticeFile $key $notice.FullName
            }
        }
        if ($key -eq 'slint-1.19.1') {
            Add-NoticeFile 'Slint / Royalty-free 2.0' "$path\LICENSES\LicenseRef-Slint-Royalty-free-2.0.md"
        }
        break
    }
}
$builder=[Text.StringBuilder]::new()
[void]$builder.AppendLine(@'
Akari Native 0.3.1 / Third-party notices
League Akari / https://github.com/LeagueAkari/LeagueAkari (MIT)
winer / https://github.com/sunerpy/winer (MIT)
Slint / https://slint.dev
Fluent UI System Icons (Microsoft) and Ant Design Icons (MIT).
Google Material Design Icons and IBM Carbon Icons (Apache-2.0).
SVG icons extracted from the corresponding @vicons wrappers, recolored for the dark theme.
Parley Engine 0.12.0 (Linebender), modified to use Windows ICU for Han word breaks.
Akari Native is not endorsed by Riot Games. League of Legends and all associated game images and marks belong to Riot Games and their respective owners.
'@)
foreach($item in $catalog.GetEnumerator()){ [void]$builder.AppendLine($item.Key+'    '+$item.Value) }
foreach($pair in $texts.GetEnumerator()){
    [void]$builder.AppendLine().AppendLine('---').AppendLine(($pair.Value -join ', ')).AppendLine().AppendLine($pair.Key)
}
[IO.File]::WriteAllText($Destination,$builder.ToString(),[Text.UTF8Encoding]::new($false))
Write-Output "Third-party notices generated for $($catalog.Count) packages."
