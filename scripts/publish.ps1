#requires -Version 7.0
# Called only after package.ps1 checked both portable archives.
param(
    [Parameter(Mandatory)][string]$Archive,
    [Parameter(Mandatory)][string]$Checksums,
    [Parameter(Mandatory)][string]$Config
)
$ErrorActionPreference = 'Stop'
$target = Get-Content -LiteralPath $Config -Raw | ConvertFrom-Json
$remote = [string]$target.sshAlias
$url = [string]$target.downloadUrl
if ($remote -cnotmatch '^[A-Za-z0-9][A-Za-z0-9_.-]*$' -or
    $url -cnotmatch '^https://[a-zA-Z0-9][a-zA-Z0-9.-]*/akari$') {
    throw 'Expected an SSH config alias and an HTTPS /akari URL.'
}
$package = Get-Item -LiteralPath $Archive
$name = $package.Name
if ($name -cnotmatch '^Akari-Native-[0-9]+\.[0-9]+\.[0-9]+-Win-x64\.7z$') {
    throw 'Only the versioned portable 7z may be published.'
}
$hash = (Get-FileHash -LiteralPath $package.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
if ((Get-Content -LiteralPath $Checksums) -cnotcontains "$hash  $name") {
    throw 'Package hash mismatch. Nothing uploaded.'
}
$opts = @('-o','BatchMode=yes','-o','StrictHostKeyChecking=yes','-o','ConnectTimeout=10',
          '-o','ServerAliveInterval=15','-o','ServerAliveCountMax=3')
$staged = '.upload-' + [guid]::NewGuid().ToString('N')
$installer = Get-Content -LiteralPath "$PSScriptRoot\publish.py" -Raw
Write-Output "Uploading $name ..."
& scp @opts -q $package.FullName "$($remote):/srv/akari-downloads/$staged"
if ($LASTEXITCODE) { throw 'SCP failed. The local build is still available.' }
$installer.Replace([string][char]13, '') | & ssh @opts $remote "python3 - $staged $name $hash $url"
if ($LASTEXITCODE) { throw 'Remote activation failed. Check the server result before retrying.' }

# Check the public route, not just the file written by SCP.
$client = [Net.Http.HttpClient]::new()
$client.Timeout = [TimeSpan]::FromSeconds(60)
try {
    $response = $client.GetAsync($url).GetAwaiter().GetResult()
    $response.EnsureSuccessStatusCode() | Out-Null
    $fileName = $response.Content.Headers.ContentDisposition.FileName
    $data = $response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult()
    if (!$fileName -or $fileName.Trim('"') -cne $name -or
        [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($data)) -ne $hash) {
        throw "Public verification failed for $url. Check the server and retry."
    }
    Write-Output "PASS public download $url  $name  SHA256=$hash"
} finally {
    if ($response) { $response.Dispose() }
    $client.Dispose()
}
