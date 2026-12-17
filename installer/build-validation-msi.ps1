param(
    [Parameter(Mandatory)] [string]$WixDir,
    [Parameter(Mandatory)] [string]$BaselineBin,
    [Parameter(Mandatory)] [string]$UpgradeBin,
    [Parameter(Mandatory)] [string]$OutputDir,
    [version]$BaselineVersion = '0.8.0',
    [version]$UpgradeVersion = '0.9.0'
)

$ErrorActionPreference = 'Stop'
if ($UpgradeVersion -le $BaselineVersion) { throw 'La candidata debe superar a la versión base' }
$WixDir = (Resolve-Path -LiteralPath $WixDir).Path
$BaselineBin = (Resolve-Path -LiteralPath $BaselineBin).Path
$UpgradeBin = (Resolve-Path -LiteralPath $UpgradeBin).Path
$OutputDir = (New-Item -ItemType Directory -Path $OutputDir).FullName
$icon = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../desktop/src-tauri/icons/icon.ico')).Path
$authoring = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'ArtCraftServer.wxs') -Raw
$authoring = $authoring.Replace('CD55060A-9336-4FE9-AE16-9C2FCA942A45', '58ED7B0D-F626-4241-A190-CBDD8F94C1B0')
$authoring = $authoring.Replace('Name="ArtCraft Server"', 'Name="ArtCraft Server Prueba Fase 9"')
$authoring = $authoring.Replace('Software\ArtCraftServer', 'Software\ArtCraftServerPhase9Test')
$authoring = $authoring.Replace('[LocalAppDataFolder]ArtCraftServer"', '[LocalAppDataFolder]ArtCraftServerPhase9Test"')
$authoring = $authoring.Replace('Name="ArtCraftServer" Type="string" Value="&quot;[#Launcher]&quot; start"',
    'Name="ArtCraftServerPhase9Test" Type="string" Value="&quot;[#Launcher]&quot; start --data-dir &quot;[ARTCRAFTDATADIR]\.&quot;"')
$authoring = $authoring.Replace('WorkingDirectory="INSTALLFOLDER" Icon="ArtCraftIcon"',
    'WorkingDirectory="INSTALLFOLDER" Icon="ArtCraftIcon" Arguments="--data-dir &quot;[ARTCRAFTDATADIR]\.&quot;"')

# Isolate component registrations too. Sharing them would interfere with an installed production MSI.
$authoring = [regex]::Replace($authoring, '(<Component\b[^>]*?\bGuid=")[^"]+(")', {
    param($m)
    $m.Groups[1].Value + [Guid]::NewGuid().ToString().ToUpperInvariant() + $m.Groups[2].Value
})
if ($authoring.Contains('Name="ArtCraftServer" Type="string"') -or
    !$authoring.Contains('Name="ArtCraftServerPhase9Test" Type="string"')) {
    throw 'La entrada de inicio no quedó aislada'
}
$source = Join-Path $OutputDir 'ArtCraftServer-Prueba.wxs'
Set-Content -LiteralPath $source -Value $authoring -Encoding utf8NoBOM
$versions = [ordered]@{"$BaselineVersion"=$BaselineBin;"$UpgradeVersion"=$UpgradeBin}
foreach($entry in $versions.GetEnumerator()) {
    $version = $entry.Key
    $product = [Guid]::NewGuid()
    $obj = Join-Path $OutputDir "ArtCraftServer-Prueba-$version.wixobj"
    $msi = Join-Path $OutputDir "ArtCraftServer-Prueba-$version-x64.msi"
    & (Join-Path $WixDir 'candle.exe') -nologo -arch x64 "-dProductCode=$product" "-dVersion=$version" "-dBinDir=$($entry.Value)" "-dIconFile=$icon" -out $obj $source
    if ($LASTEXITCODE) { throw 'Falló candle.exe' }
    & (Join-Path $WixDir 'light.exe') -nologo -cultures:es-es -out $msi $obj
    if ($LASTEXITCODE) { throw 'Falló light.exe' }
    Get-Item -LiteralPath $msi
}
