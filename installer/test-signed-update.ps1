param(
    [Parameter(Mandatory)] [string]$BaselineSource,
    [Parameter(Mandatory)] [string]$BaselineBin,
    [Parameter(Mandatory)] [string]$CandidateBin,
    [Parameter(Mandatory)] [string]$WixDir,
    [Parameter(Mandatory)] [string]$Packages,
    [Parameter(Mandatory)] [string]$Fixtures,
    [Parameter(Mandatory)] [string]$OutputDir
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if (![OperatingSystem]::IsWindows() -or [Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne 'X64') {
    throw 'Se requiere Windows x64'
}
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Ejecuta este ensayo en un runner hospedado de GitHub'
}
if (Test-Path -LiteralPath 'HKCU:\Software\ArtCraftServer') { throw 'El ensayo requiere un perfil sin ArtCraft Server instalado' }
$candidate = & (Join-Path $CandidateBin 'craft-server.exe') --version
if ($candidate -notmatch '^craft-server (\d+\.\d+\.\d+)$') { throw 'Versión de candidata inválida' }
$version = $Matches[1]
$output = (New-Item -ItemType Directory -Path $OutputDir).FullName
$fixtures = (Resolve-Path -LiteralPath $Fixtures).Path
$source = (Resolve-Path -LiteralPath $BaselineSource).Path
$baseline = (New-Item -ItemType Directory -Path (Join-Path $output 'baseline-bin')).FullName
Copy-Item -Path (Join-Path $BaselineBin '*.exe') -Destination $baseline
$sdk = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Windows Kits/10/bin'
$signtool = Get-ChildItem -LiteralPath $sdk -Directory | Where-Object Name -Match '^10\.' |
    Sort-Object { [version]$_.Name } -Descending | ForEach-Object { Join-Path $_.FullName 'x64/signtool.exe' } |
    Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if (!$signtool) { throw 'Falta SignTool x64 del Windows SDK' }

$certificate = New-SelfSignedCertificate -Type CodeSigningCert -Subject ('CN=ArtCraft Server CI Test ' + [guid]::NewGuid()) `
    -CertStoreLocation 'Cert:\CurrentUser\My' -KeyExportPolicy NonExportable -HashAlgorithm SHA256 -NotAfter (Get-Date).AddDays(1)
$thumbprint = $certificate.Thumbprint
$rootStore = "Cert:\LocalMachine\Root\$thumbprint"
$myStore = "Cert:\CurrentUser\My\$thumbprint"
$pin = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($certificate.RawData))
$oldFeed = $env:ARTCRAFT_UPDATE_FEED
$oldPins = $env:ARTCRAFT_UPDATE_SIGNERS
$oldTarget = $env:CARGO_TARGET_DIR
try {
    $env:ARTCRAFT_UPDATE_FEED = 'http://127.0.0.1:47853/latest-x64.json'
    $env:ARTCRAFT_UPDATE_SIGNERS = $pin
    $env:CARGO_TARGET_DIR = Join-Path $source 'target'
    cargo build --locked --release --manifest-path (Join-Path $source 'Cargo.toml') --features recovery-test,update-test --bin craft-server --bin artcraft-maintenance
    foreach ($name in 'craft-server','artcraft-maintenance') {
        Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR "release/$name.exe") -Destination $baseline -Force
    }
    $old = Join-Path $output 'ArtCraftServer-0.9.0-test.msi'
    $signed = Join-Path $output "ArtCraftServer-$version-signed-test.msi"
    $unsigned = Join-Path $output "ArtCraftServer-$version-unsigned-test.msi"
    $null = & "$PSScriptRoot/build-msi.ps1" -WixDir $WixDir -BinDir $baseline -Output $old -Version 0.9.0
    $null = & "$PSScriptRoot/build-msi.ps1" -WixDir $WixDir -BinDir $CandidateBin -Output $signed -Version $version
    Copy-Item -LiteralPath $signed -Destination $unsigned
    & $signtool sign /sha1 $thumbprint /s My /fd SHA256 $signed
    $cer = Join-Path $output 'test-signer.cer'
    [IO.File]::WriteAllBytes($cer, $certificate.RawData)
    Write-Output 'Registrar el certificado temporal en el runner desechable'
    & "$env:SystemRoot/System32/certutil.exe" -f -addstore Root $cer
    if (!(Test-Path -LiteralPath $rootStore)) { throw 'No se registró el certificado temporal' }
    & $signtool verify /pa $signed
    $auth = Get-AuthenticodeSignature -LiteralPath $signed
    if ($auth.Status -ne 'Valid' -or $auth.SignerCertificate.Thumbprint -ne $thumbprint) { throw 'Authenticode no reconoce al firmante de prueba' }
    [ordered]@{ authenticode = "$($auth.Status)"; certificate_sha256 = $pin; msi_sha256 = (Get-FileHash -LiteralPath $signed).Hash } |
        ConvertTo-Json | Set-Content -LiteralPath (Join-Path $output 'signature.json')
    & "$PSScriptRoot/verify-msi-upgrade.ps1" -BaselineMsi $old -UpgradeMsi $signed -UnsignedMsi $unsigned `
        -Packages $Packages -Docx (Join-Path $fixtures 'phase0.docx') -Pdf (Join-Path $fixtures 'fixture.pdf') -TestDir (Join-Path $output 'run')
} finally {
    $env:ARTCRAFT_UPDATE_FEED = $oldFeed
    $env:ARTCRAFT_UPDATE_SIGNERS = $oldPins
    $env:CARGO_TARGET_DIR = $oldTarget
    try {
        if (Test-Path -LiteralPath $rootStore) {
            & "$env:SystemRoot/System32/certutil.exe" -delstore Root $thumbprint
            if (Test-Path -LiteralPath $rootStore) { throw 'No se retiró la confianza temporal' }
        }
    } finally {
        if (Test-Path -LiteralPath $myStore) { Remove-Item -LiteralPath $myStore -DeleteKey }
    }
}
