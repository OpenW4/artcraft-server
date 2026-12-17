param(
    [Parameter(Mandatory)] [string]$WixDir,
    [Parameter(Mandatory)] [string]$BinDir,
    [Parameter(Mandatory)] [string]$Output,
    [ValidatePattern('^\d+\.\d+\.\d+$')] [string]$Version = '0.10.0',
    [Guid]$ProductCode = [Guid]::Empty
)

$ErrorActionPreference = 'Stop'
if ($ProductCode -eq [Guid]::Empty) {
    if ($Version -eq '0.6.0') {
        $ProductCode = '3DC8BD81-E0C5-4CE0-BF37-1F735F559A3B'
    } else {
        $hash = [Security.Cryptography.SHA256]::Create()
        try {
            $bytes = [Text.Encoding]::UTF8.GetBytes("CD55060A-9336-4FE9-AE16-9C2FCA942A45/$Version")
            $ProductCode = [Guid]::new([byte[]]($hash.ComputeHash($bytes)[0..15]))
        } finally { $hash.Dispose() }
    }
}
$WixDir = (Resolve-Path -LiteralPath $WixDir).Path
$BinDir = (Resolve-Path -LiteralPath $BinDir).Path
$Output = [IO.Path]::GetFullPath($Output)
$directory = Split-Path -Parent $Output
New-Item -ItemType Directory -Force -Path $directory | Out-Null
$obj = Join-Path $directory ([IO.Path]::GetFileNameWithoutExtension($Output) + '.wixobj')
$icon = (Resolve-Path (Join-Path $PSScriptRoot '../desktop/src-tauri/icons/icon.ico')).Path
foreach($name in 'artcraft-desktop.exe','craft-server.exe','craftctl.exe','artcraft-maintenance.exe'){
    if(!(Test-Path -LiteralPath (Join-Path $BinDir $name) -PathType Leaf)){throw "Falta $name en BinDir"}
}

& (Join-Path $WixDir 'candle.exe') -nologo -arch x64 "-dProductCode=$ProductCode" "-dVersion=$Version" "-dBinDir=$BinDir" "-dIconFile=$icon" -out $obj (Join-Path $PSScriptRoot 'ArtCraftServer.wxs')
if($LASTEXITCODE){throw 'Falló candle.exe'}
& (Join-Path $WixDir 'light.exe') -nologo -cultures:es-es -out $Output $obj
if($LASTEXITCODE){throw 'Falló light.exe'}
Get-Item -LiteralPath $Output
