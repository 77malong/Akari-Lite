param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference='Stop'
# Read the PE32+ import table without loading the program.
$data=[IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $Exe).Path)
function Read-WordAt([int]$Offset){[BitConverter]::ToUInt16($data,$Offset)}
function Read-DwordAt([int]$Offset){[BitConverter]::ToUInt32($data,$Offset)}
$pe=Read-DwordAt 60
$optional=$pe+24
if((Read-DwordAt $pe) -ne 0x4550 -or (Read-WordAt ($pe+4)) -ne 0x8664 -or (Read-WordAt $optional) -ne 0x20b){throw 'Expected a Windows x64 PE32+ image'}
$sections=$optional+(Read-WordAt ($pe+20))
$count=Read-WordAt ($pe+6)
function Resolve-FileOffset([uint32]$Rva){
    for($i=0;$i -lt $count;$i++){
        $at=$sections+40*$i
        $start=Read-DwordAt ($at+12)
        $size=Read-DwordAt ($at+16)
        if($Rva -ge $start -and $Rva -lt ($start+$size)){
            return ((Read-DwordAt ($at+20))+$Rva-$start)
        }
    }
    throw "Invalid file offset for RVA $Rva"
}
$import=Resolve-FileOffset (Read-DwordAt ($optional+120))
$dlls=while($name=Read-DwordAt ($import+12)){
    $offset=Resolve-FileOffset $name
    $end=[array]::IndexOf($data,[byte]0,[int]$offset)
    [Text.Encoding]::ASCII.GetString($data,$offset,($end-$offset)).ToLowerInvariant()
    $import+=20
}
$imports=@($dlls|Sort-Object -Unique)
if (-not $imports.Count -or ($imports -match 'webview|electron|msedge|node\.dll|vcruntime|msvcp|msvcr|api-ms-win-crt')){throw ('Unexpected DLL imports: '+($imports -join ', '))}
Write-Output ('PE x64 imports ' + ($imports -join ', '))
