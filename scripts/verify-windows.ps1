param(
    [Parameter(Mandatory)] [string]$BinDir,
    [Parameter(Mandatory)] [string]$PackagesDir,
    [Parameter(Mandatory)] [string]$TestDir,
    [switch]$Resume
)

$ErrorActionPreference = 'Stop'
$BinDir = (Resolve-Path -LiteralPath $BinDir).Path
$PackagesDir = (Resolve-Path -LiteralPath $PackagesDir).Path
if ((Test-Path -LiteralPath $TestDir) -and !$Resume) { throw 'TestDir debe ser nuevo o usar -Resume' }
$TestDir = [IO.Path]::GetFullPath($TestDir)
New-Item -ItemType Directory -Path $TestDir -Force | Out-Null
$state = Join-Path $TestDir state

function Start-Engine {
    $script:process = Start-Process (Join-Path $BinDir 'craft-server.exe') -ArgumentList "--data-dir `"$state`"" -WindowStyle Hidden -PassThru -RedirectStandardError (Join-Path $TestDir 'server.log')
    for ($attempt = 0; $attempt -lt 100; $attempt++) {
        if ($script:process.HasExited) { throw (Get-Content (Join-Path $TestDir 'server.log') -Raw) }
        if (Test-Path (Join-Path $state 'ipc.token')) {
            & $ctl --data-dir $state status 2>$null | Out-Null
            if ($LASTEXITCODE -eq 0) { return }
        }
        Start-Sleep -Milliseconds 100
    }
    throw 'El motor no arrancó'
}

function Invoke-Craft([string[]]$Arguments) {
    $json = & $ctl --data-dir $state @Arguments
    if ($LASTEXITCODE -ne 0) { throw "craftctl falló: $Arguments" }
    return ($json | Out-String | ConvertFrom-Json)
}

$ctl = Join-Path $BinDir 'craftctl.exe'
$apps = @('wordcraft', 'gridcraft', 'deckcraft', 'pdfcraft', 'notecraft')
$active = @{}
$phase1Versions = @{
    wordcraft = '0.21.0'; gridcraft = '0.20.0'; deckcraft = '0.20.0';
    pdfcraft = '0.23.2'; notecraft = '0.0.34'
}
try {
    Start-Engine
    $inventory = Invoke-Craft @('list')
    if ($inventory.Count -ne 5 -or (!$Resume -and @($inventory | Where-Object managed).Count -ne 0)) {
        throw 'Inventario inicial incorrecto'
    }
    foreach ($app in $apps) {
        $install = Invoke-Craft @('install', $app, '--version', $phase1Versions[$app], '--format', 'zip', '--from-dir', $PackagesDir)
        if (!(Test-Path -LiteralPath $install.cli) -or !(Test-Path -LiteralPath $install.gui)) {
            throw "Faltan ejecutables de $app"
        }
        $active[$app] = $install.cli
        Write-Output "$app $($install.version) instalado"
    }
    $again = Invoke-Craft @('install', 'wordcraft', '--from-dir', $PackagesDir)
    if ($again.cli -ne $active.wordcraft) { throw 'La instalación repetida cambió la ruta activa' }

    $bad = New-Item -ItemType Directory -Path (Join-Path $TestDir 'corrupt') -Force
    $badZip = Join-Path $bad.FullName "wordcraft-$($again.version)-windows-x64-portable.zip"
    Set-Content -LiteralPath $badZip -Value 'ZIP manipulado'
    $failure = & $ctl --data-dir $state install wordcraft --from-dir $bad.FullName --force 2>&1
    if ($LASTEXITCODE -eq 0 -or ($failure -join ' ') -notmatch 'SHA-256 incorrecto') {
        throw 'La prueba del hash negativo falló'
    }

    $process.Kill()
    $process.WaitForExit()
    Start-Engine
    $inventory = Invoke-Craft @('list')
    foreach ($app in $apps) {
        $entry = $inventory | Where-Object app -eq $app
        if (!$entry.managed_files_present -or $entry.managed.cli -ne $active[$app]) {
            throw "Se perdió la instalación activa de $app"
        }
    }
    Write-Output 'Verificados: rechazo de SHA-256 incorrecto, idempotencia y persistencia al reiniciar.'
} finally {
    if ($process -and !$process.HasExited) {
        $process.Kill()
        $process.WaitForExit()
    }
}


