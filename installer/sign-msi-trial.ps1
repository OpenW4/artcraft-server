param(
    [Parameter(Mandatory)] [string]$Package,
    [Parameter(Mandatory)] [string]$OutputDir
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'La confianza temporal debe limitarse a un runner hospedado desechable.'
}
$name = Split-Path $Package -Leaf
if ($name -notmatch '^ArtCraftServer-(\d+\.\d+\.\d+)-x64\.msi$') { throw 'Nombre MSI inesperado.' }
$version = $Matches[1]
$out = (Resolve-Path -LiteralPath $OutputDir).Path
$signed = Join-Path $out "ArtCraftServer-$version-x64-firma-ensayo.msi"
Copy-Item -LiteralPath $Package -Destination $signed
$sdk = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Windows Kits/10/bin'
$tool = Get-ChildItem -LiteralPath $sdk -Directory | Where-Object Name -Match '^10\.' |
    Sort-Object { [version]$_.Name } -Descending | ForEach-Object { Join-Path $_.FullName 'x64/signtool.exe' } |
    Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if (!$tool) { throw 'Falta SignTool x64.' }

$cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject ('CN=ArtCraft Server ensayo ' + [guid]::NewGuid()) `
    -CertStoreLocation 'Cert:\CurrentUser\My' -KeyExportPolicy NonExportable -HashAlgorithm SHA256 -NotAfter (Get-Date).AddDays(1)
$thumb = $cert.Thumbprint
$public = Join-Path $out 'artcraft-msi-ensayo.cer'
$trust = "Cert:\LocalMachine\Root\$thumb"
$certutil = Join-Path $env:SystemRoot 'System32/certutil.exe'
try {
    [IO.File]::WriteAllBytes($public, $cert.RawData)
    & $certutil -f -addstore Root $public
    if (!(Test-Path -LiteralPath $trust)) { throw 'No se registró la confianza temporal.' }
    & $tool sign /sha1 $thumb /s My /fd SHA256 $signed
    & $tool verify /pa $signed
    $signature = Get-AuthenticodeSignature -LiteralPath $signed
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Thumbprint -ne $thumb) {
        throw 'El MSI no tiene la firma Authenticode de ensayo esperada.'
    }
    $hash = (Get-FileHash -LiteralPath $signed).Hash.ToLowerInvariant()
    Set-Content -LiteralPath (Join-Path $out 'SHA256SUMS') -Encoding ascii -Value "$hash  $(Split-Path $signed -Leaf)"
    $verify = Join-Path (Split-Path -Parent $PSScriptRoot) 'scripts/verify-windows-release.ps1'
    & $verify -Smoke -UpgradeMsi $signed -UpgradeVersion $version -TestDir (Join-Path $env:RUNNER_TEMP 'install-signed-smoke')
} finally {
    try {
        if (Test-Path -LiteralPath $trust) { & $certutil -delstore Root $thumb }
        if (Test-Path -LiteralPath $trust) { throw 'No se retiró la confianza temporal.' }
    } finally {
        Remove-Item -LiteralPath "Cert:\CurrentUser\My\$thumb" -DeleteKey -ErrorAction SilentlyContinue
    }
}
