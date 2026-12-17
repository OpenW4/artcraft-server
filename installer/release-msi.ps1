param(
    [Parameter(Mandatory)] [ValidatePattern('^[0-9]+\.[0-9]+\.[0-9]+$')] [string]$Version,
    [Parameter(Mandatory)] [ValidatePattern('^https://github\.com/[^/]+/[^/]+$')] [string]$RepositoryUrl,
    [ValidatePattern('^[a-fA-F0-9]{40}$')] [string]$CertificateThumbprint,
    [ValidatePattern('^[a-fA-F0-9]{64}$')] [string]$SignerPin,
    [ValidateSet('All','Build','Sign')] [string]$Stage = 'All',
    [string]$WixDir,
    [Parameter(Mandatory)] [string]$OutputDir,
    [string]$TimestampUrl = 'http://timestamp.digicert.com',
    [string[]]$AdditionalSignerPins = @()
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$actualVersion = (Select-String -LiteralPath (Join-Path $root 'Cargo.toml') -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if ($actualVersion -ne $Version) { throw 'La etiqueta debe coincidir con la versión del motor' }
if ($Stage -ne 'Build') {
    if (!$CertificateThumbprint -or !$WixDir) { throw 'Faltan el certificado de firma o WiX' }
    $cert = Get-Item -LiteralPath "Cert:\CurrentUser\My\$CertificateThumbprint"
    if (!$cert.HasPrivateKey) { throw 'El certificado del almacén carece de clave de firma' }
    $sha = [Security.Cryptography.SHA256]::Create()
    try { $pin = [BitConverter]::ToString($sha.ComputeHash($cert.RawData)).Replace('-', '') }
    finally { $sha.Dispose() }
    if ($SignerPin -and $pin -ne $SignerPin) { throw 'El certificado de firma difiere del incorporado en el motor' }
    $SignerPin = $pin
}
if (!$SignerPin) { throw 'Falta la huella SHA-256 del certificado autorizado' }
foreach ($extra in $AdditionalSignerPins) {
    if ($extra -notmatch '^[a-fA-F0-9]{64}$') { throw 'Identificador SHA-256 de firmante inválido' }
}
$env:ARTCRAFT_UPDATE_FEED = "$RepositoryUrl/releases/latest/download/latest-x64.json"
$env:ARTCRAFT_UPDATE_SIGNERS = (@($SignerPin) + $AdditionalSignerPins) -join ','
$null = New-Item -ItemType Directory -Force -Path $OutputDir
$OutputDir = (Resolve-Path -LiteralPath $OutputDir).Path
$bin = Join-Path $OutputDir 'bin'
$null = New-Item -ItemType Directory -Force -Path $bin
$env:CARGO_TARGET_DIR = Join-Path $OutputDir 'target'

function Assert-Native([string]$Step) {
    if ($LASTEXITCODE -ne 0) { throw "$Step terminó con código $LASTEXITCODE" }
}
function Sign-File([string]$Path) {
    & $signTool sign /sha1 $CertificateThumbprint /s My /fd SHA256 /tr $TimestampUrl /td SHA256 $Path
    Assert-Native 'Firma'
    & $signTool verify /pa /tw $Path
    Assert-Native 'Verificación de firma y sello de tiempo'
}

$executables = @('artcraft-desktop.exe','craftctl.exe','craft-server.exe','artcraft-maintenance.exe')
if ($Stage -ne 'Sign') {
    Push-Location (Join-Path $root 'desktop')
    try {
        npm.cmd ci
        Assert-Native 'npm ci'
        npm.cmd run build
        Assert-Native 'Vite'
    } finally { Pop-Location }
    cargo build --locked --release --target x86_64-pc-windows-msvc --bins --manifest-path (Join-Path $root 'Cargo.toml')
    Assert-Native 'Compilación del motor'
    cargo build --locked --release --target x86_64-pc-windows-msvc --manifest-path (Join-Path $root 'desktop/src-tauri/Cargo.toml')
    Assert-Native 'Compilación de Tauri'
    foreach ($name in $executables) {
        Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR "x86_64-pc-windows-msvc/release/$name") -Destination $bin
    }
}
if ($Stage -eq 'Build') { return }
$tools = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
$signTool = @(Get-ChildItem $tools -Directory | Where-Object Name -Match '^10\.' |
    Sort-Object { [version]$_.Name } -Descending | ForEach-Object { Join-Path $_.FullName 'x64\signtool.exe' } |
    Where-Object { Test-Path -LiteralPath $_ })[0]
if (!$signTool) { throw 'Falta SignTool x64 del Windows SDK' }
foreach ($name in $executables) { Sign-File (Join-Path $bin $name) }
$name = "ArtCraftServer-$Version-x64.msi"
$msi = Join-Path $OutputDir $name
& (Join-Path $PSScriptRoot 'build-msi.ps1') -WixDir $WixDir -BinDir $bin -Output $msi -Version $Version
Sign-File $msi
$hash = (Get-FileHash -LiteralPath $msi -Algorithm SHA256).Hash.ToLowerInvariant()
[ordered]@{
    version = $Version
    url = "$RepositoryUrl/releases/download/v$Version/$name"
    sha256 = $hash
    size = (Get-Item -LiteralPath $msi).Length
} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $OutputDir 'latest-x64.json') -Encoding utf8NoBOM
"$hash *$name" | Set-Content -LiteralPath (Join-Path $OutputDir "$name.sha256") -Encoding ascii

