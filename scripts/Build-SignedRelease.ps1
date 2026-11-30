# Run on a trusted Windows signing machine with the Windows SDK, NSIS and Minisign.
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidatePattern('^[0-9a-fA-F]{40}$')]
    [string] $CertificateThumbprint,

    [Parameter(Mandatory)]
    [uri] $TimestampUrl,

    [Parameter(Mandatory)]
    [string] $UpdatePublicKey,

    [Parameter(Mandatory)]
    [string] $UpdatePrivateKey
)

$ErrorActionPreference = 'Stop'
if ($TimestampUrl.Scheme -notin 'http', 'https') {
    throw 'Use an HTTP or HTTPS RFC 3161 timestamp server.'
}

$publicKeyPath = (Resolve-Path -LiteralPath $UpdatePublicKey).Path
$privateKeyPath = (Resolve-Path -LiteralPath $UpdatePrivateKey).Path
$key = (Get-Content -LiteralPath $publicKeyPath | Select-Object -Last 1).Trim()
if ($key -notmatch '^RW[A-Za-z0-9+/]+={0,2}$') {
    throw 'The Minisign public key file is invalid.'
}

$signTool = (Get-Command signtool.exe -CommandType Application).Source
$minisign = (Get-Command minisign.exe -CommandType Application).Source
$nsis = (Get-Command makensis.exe -CommandType Application).Source
$cargo = (Get-Command cargo.exe -CommandType Application).Source
$repo = Split-Path -Parent $PSScriptRoot
$previousKey = $env:DESKTILES_UPDATE_PUBLIC_KEY

function Invoke-Checked {
    param([string] $Executable, [string[]] $ArgumentList)
    & $Executable @ArgumentList
    if ($LASTEXITCODE -ne 0) {
        throw "$(Split-Path -Leaf $Executable) failed with exit code $LASTEXITCODE."
    }
}

function Protect-Executable {
    param([string] $Path)
    Invoke-Checked $signTool @('sign', '/sha1', $CertificateThumbprint, '/fd', 'SHA256',
        '/tr', $TimestampUrl.AbsoluteUri, '/td', 'SHA256', $Path)
    Invoke-Checked $signTool @('verify', '/pa', '/tw', $Path)
    $signature = Get-AuthenticodeSignature -LiteralPath $Path
    if ($signature.Status -ne 'Valid' -or
        $signature.SignerCertificate.Thumbprint -ne $CertificateThumbprint -or
        $null -eq $signature.TimeStamperCertificate) {
        throw "Publisher or timestamp verification failed for $Path."
    }
}

Push-Location $repo
try {
    $env:DESKTILES_UPDATE_PUBLIC_KEY = $key
    $metadata = & $cargo metadata --locked --no-deps --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'Could not read the release version.' }
    $package = ($metadata | ConvertFrom-Json).packages | Where-Object name -eq 'desktiles'
    $version = $package.version
    if (!$version) { throw 'Could not find the DeskTiles Cargo version.' }

    $destination = Join-Path $repo "target/signed/v$version"
    if (Test-Path -LiteralPath $destination) {
        throw "Signed output already exists at $destination."
    }

    Invoke-Checked $cargo @('build', '--locked', '--release', '--target-dir', 'target',
        '--target', 'x86_64-pc-windows-msvc')
    $binary = Join-Path $repo 'target/x86_64-pc-windows-msvc/release/desktiles.exe'
    Protect-Executable $binary
    Invoke-Checked $nsis @("/DDESKTILES_BINARY=$binary", 'installer/DeskTiles.nsi')
    $setup = Join-Path $repo 'installer/DeskTiles-Windows-x64-Setup.exe'
    Protect-Executable $setup

    $signaturePath = "$setup.minisig"
    Invoke-Checked $minisign @('-S', '-s', $privateKeyPath, '-m', $setup, '-x', $signaturePath,
        '-t', "DeskTiles $version")
    Invoke-Checked $minisign @('-V', '-p', $publicKeyPath, '-m', $setup, '-x', $signaturePath)

    New-Item -ItemType Directory -Path $destination | Out-Null
    Copy-Item -LiteralPath $setup, $signaturePath -Destination $destination
    Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $destination (Split-Path -Leaf $setup))
}
finally {
    $env:DESKTILES_UPDATE_PUBLIC_KEY = $previousKey
    Pop-Location
}
