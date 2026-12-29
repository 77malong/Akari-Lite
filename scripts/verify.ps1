#requires -version 7.0
param([switch]$RefreshReference, [switch]$Mini, [switch]$Screenshots)
$ErrorActionPreference = 'Stop'
& "$PSScriptRoot\..\tests\run.ps1" -AllScales -RefreshReference:$RefreshReference -Screenshots:$Screenshots
& "$PSScriptRoot\package.ps1" -Mini:$Mini
