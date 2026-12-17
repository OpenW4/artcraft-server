param(
    [Parameter(Mandatory)] [string]$BinDir,
    [Parameter(Mandatory)] [string]$RecoveryBinDir,
    [string]$Packages,
    [string]$SeedDir,
    [Parameter(Mandatory)] [string]$Docx,
    [Parameter(Mandatory)] [string]$Pdf,
    [Parameter(Mandatory)] [string]$TestDir
)

$ErrorActionPreference = 'Stop'
if (![Runtime.InteropServices.RuntimeInformation]::IsOSPlatform([Runtime.InteropServices.OSPlatform]::Windows) -or
    [Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne 'X64') {
    throw 'La prueba requiere Windows x64'
}
$BinDir = (Resolve-Path -LiteralPath $BinDir).Path
$RecoveryBinDir = (Resolve-Path -LiteralPath $RecoveryBinDir).Path
if ([bool]$Packages -eq [bool]$SeedDir) { throw 'Indica Packages o SeedDir, exclusivamente' }
if ($Packages) { $Packages = (Resolve-Path -LiteralPath $Packages).Path }
if ($SeedDir) { $SeedDir = (Resolve-Path -LiteralPath $SeedDir).Path }
$Docx = (Resolve-Path -LiteralPath $Docx).Path
$Pdf = (Resolve-Path -LiteralPath $Pdf).Path
if (Test-Path -LiteralPath $TestDir) { throw 'Se requiere un directorio de ensayo nuevo' }
$TestDir = (New-Item -ItemType Directory -Path $TestDir).FullName
$data = Join-Path $TestDir 'Datos del motor'
$scope = (New-Item -ItemType Directory -Path (Join-Path $TestDir 'Lectura autorizada')).FullName
$sourceDocx = Join-Path $scope 'prueba.docx'
Copy-Item -LiteralPath $Docx -Destination $sourceDocx
$ctl = Join-Path $BinDir 'craftctl.exe'
$archive = Join-Path $TestDir 'copia.zip'
$bad = Join-Path $TestDir 'dañada.zip'
$script:engine = $null

function Craft([string[]]$Arguments) {
    $result = & $ctl --data-dir $data @Arguments
    if ($LASTEXITCODE) { throw "Falló craftctl $($Arguments -join ' ')" }
    return ($result | Out-String | ConvertFrom-Json)
}

function Expect-Failure([string[]]$Arguments) {
    $PSNativeCommandUseErrorActionPreference = $false
    $output = & $ctl --data-dir $data @Arguments 2>&1
    if (!$LASTEXITCODE) { throw "Se esperaba un rechazo en $($Arguments -join ' ')" }
    return ($output | Out-String).Trim()
}

function Start-Motor([string]$Directory, [bool]$Pause) {
    $old = $env:ARTCRAFT_TEST_PAUSE_AFTER_FIRST
    try {
        $env:ARTCRAFT_TEST_PAUSE_AFTER_FIRST = if ($Pause) { '1' } else { $null }
        $script:engine = Start-Process (Join-Path $Directory 'craft-server.exe') -ArgumentList ('--data-dir "'+$data+'"') -WindowStyle Hidden -PassThru
    } finally { $env:ARTCRAFT_TEST_PAUSE_AFTER_FIRST = $old }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (!$script:engine.HasExited -and $clock.Elapsed.TotalSeconds -lt 90) {
        $raw = & $ctl --data-dir $data status 2>$null
        if (!$LASTEXITCODE) {
            $status = $raw | Out-String | ConvertFrom-Json
            if ($status.pid -eq $script:engine.Id) { return }
        }
        Start-Sleep -Milliseconds 300
    }
    throw 'El motor de ensayo no quedó disponible'
}

function Stop-Motor {
    $null = Craft @('stop')
    if (!$script:engine.WaitForExit(15000)) { throw 'El motor no se detuvo' }
}

function Wait-Job([string]$Id) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt 240) {
        $job = Craft @('jobs','show',$Id)
        if ($job.state -eq 'completed') { return $job }
        if ($job.state -in @('failed','cancelled')) { throw "Falló $Id. $($job.error)" }
        Start-Sleep -Milliseconds 300
    }
    throw "El trabajo $Id agotó el plazo"
}

function Read-Inventory {
    @(Craft @('list') | Where-Object { $_.managed_files_present } | Sort-Object app | ForEach-Object {
        [ordered]@{app=$_.app; version=$_.managed.version; cli=$_.managed.cli; gui=$_.managed.gui; package=$_.managed.sha256}
    }) | ConvertTo-Json -Depth 5 -Compress
}

try {
    if ($SeedDir) {
        @'
import json
import os
import shutil
import sqlite3
import sys
from pathlib import Path

source, target = (Path(p).resolve() for p in sys.argv[1:])
target.mkdir()

def relocate(path):
    resolved = Path(str(Path(path).resolve()).removeprefix("\\\\?\\"))
    output = target / resolved.relative_to(source)
    if resolved.is_file() and not output.exists():
        output.parent.mkdir(parents=True, exist_ok=True)
        # The seed uses real executables. Restoring the ZIP materializes independent files.
        try:
            os.link(resolved, output)
        except OSError:
            shutil.copy2(resolved, output)
    return str(output)

with sqlite3.connect((source / "inventory.sqlite3").as_uri() + "?mode=ro", uri=True) as current:
    with sqlite3.connect(target / "inventory.sqlite3") as copied:
        current.backup(copied)
        for app, cli, gui in copied.execute("SELECT app, cli, gui FROM active").fetchall():
            copied.execute("UPDATE active SET cli=?, gui=? WHERE app=?", (relocate(cli), relocate(gui), app))
        for key, receipt in copied.execute("SELECT id, receipt FROM activations").fetchall():
            value = json.loads(receipt)
            value["cli"], value["gui"] = relocate(value["cli"]), relocate(value["gui"])
            copied.execute("UPDATE activations SET cli=?, receipt=? WHERE id=?", (value["cli"], json.dumps(value), key))
'@ | py - $SeedDir $data
        if ($LASTEXITCODE) { throw 'No se pudo preparar la copia del inventario de ensayo' }
    }
    Start-Motor $RecoveryBinDir $true
    if ($Packages) {
        foreach ($release in @(
            @('wordcraft','0.21.0'), @('gridcraft','0.20.0'), @('deckcraft','0.20.0'),
            @('pdfcraft','0.23.2'), @('notecraft','0.0.34')
        )) {
            $null = Craft @('install',$release[0],'--version',$release[1],'--format','zip','--from-dir',$Packages)
        }
    }
    $inventory = Read-Inventory
    if (@($inventory | ConvertFrom-Json).Count -ne 5) { throw 'Faltan aplicaciones administradas' }
    $null = Craft @('automation','allow',$scope)
    $policy = Join-Path $data 'automation.json'
    $policyHash = (Get-FileHash -LiteralPath $policy).Hash
    $completeId = @(Craft @('jobs','submit','pdf-inspect',$Pdf))[0].id
    $completed = Wait-Job $completeId
    $completeHash = (Get-FileHash -LiteralPath $completed.artifacts[0].path).Hash
    $interruptedId = @(Craft @('jobs','submit','word-pdf-report',$sourceDocx))[0].id
    $marker = Join-Path $data 'jobs\recovery-test.ready'
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (!(Test-Path -LiteralPath $marker) -and $clock.Elapsed.TotalSeconds -lt 180) {
        Start-Sleep -Milliseconds 300
    }
    $interrupted = Craft @('jobs','show',$interruptedId)
    if ($interrupted.state -ne 'running' -or $interrupted.artifacts.Count -ne 1) { throw 'No se alcanzó el punto de control' }
    $firstHash = (Get-FileHash -LiteralPath $interrupted.artifacts[0].path).Hash
    $queuedId = @(Craft @('jobs','submit','pdf-inspect',$Pdf))[0].id
    if ((Craft @('jobs','show',$queuedId)).state -ne 'queued') { throw 'El trabajo pendiente ya se inició' }
    $live = Craft @('diagnostics')
    if (!$live.engine.connected -or $live.inventory.data.active -ne 5 -or $live.queue.data.running -ne 1 -or $live.queue.data.queued -ne 1) {
        throw 'El diagnóstico en vivo no refleja el estado esperado'
    }
    $null = Expect-Failure @('backup','create',$archive)
    if (Test-Path -LiteralPath $archive) { throw 'Se creó una copia con el motor activo' }
    Stop-Motor

    $created = Craft @('backup','create',$archive)
    $verified = Craft @('backup','verify',$archive)
    if ($verified.files -ne $created.files -or $verified.bytes -ne $created.bytes) { throw 'El manifiesto verificado no coincide' }
    Write-Output "ZIP verificado: $($verified.files) archivos, $($verified.bytes) bytes"
    $zip = [IO.Compression.ZipFile]::OpenRead($archive)
    try {
        foreach ($name in 'ipc.token','server.lock','desktop-engine.log') {
            if ($zip.GetEntry($name)) { throw "La copia contiene $name" }
        }
        if (!($zip.Entries | Where-Object FullName -Like 'packages/*')) { throw 'Faltan los paquetes administrados' }
    } finally { $zip.Dispose() }

    $source = (Resolve-Path -LiteralPath $data).Path
    $lost = Join-Path $TestDir 'Almacén retirado para simular pérdida'
    if ($source -ne (Join-Path $TestDir 'Datos del motor') -or (Test-Path -LiteralPath $lost)) { throw 'Ruta inesperada de prueba' }
    Move-Item -LiteralPath $source -Destination $lost
    Start-Motor $BinDir $false
    $null = Expect-Failure @('backup','restore',$archive,'--confirm')
    if (@(Craft @('list') | Where-Object managed_files_present).Count) { throw 'El almacén nuevo ya contiene aplicaciones' }
    Stop-Motor
    $emptyHash = (Get-FileHash -LiteralPath (Join-Path $data 'jobs.sqlite3')).Hash
    $null = Expect-Failure @('backup','restore',$archive)
    if ((Get-FileHash -LiteralPath (Join-Path $data 'jobs.sqlite3')).Hash -ne $emptyHash) { throw 'La restauración se ejecutó sin confirmación' }

    Copy-Item -LiteralPath $archive -Destination $bad
    # Make the first stored ZIP entry fail its checksum, leaving the good backup intact.
    $stream = [IO.File]::Open($bad,'Open','ReadWrite','None')
    try {
        $stream.Position = 26
        $reader = [IO.BinaryReader]::new($stream,[Text.Encoding]::UTF8,$true)
        try { $nameLength = $reader.ReadUInt16(); $extraLength = $reader.ReadUInt16() }
        finally { $reader.Dispose() }
        $offset = 30 + $nameLength + $extraLength
        $stream.Position = $offset
        $byte = $stream.ReadByte()
        $stream.Position = $offset
        $stream.WriteByte($byte -bxor 1)
    } finally { $stream.Dispose() }
    $null = Expect-Failure @('backup','verify',$bad)
    $null = Expect-Failure @('backup','restore',$bad,'--confirm')
    if ((Get-FileHash -LiteralPath (Join-Path $data 'jobs.sqlite3')).Hash -ne $emptyHash) { throw 'La copia dañada cambió el almacén' }

    $restore = Craft @('backup','restore',$archive,'--confirm')
    if (!(Test-Path -LiteralPath (Join-Path $restore.previous 'jobs.sqlite3'))) { throw 'Falta el respaldo del estado reemplazado' }
    if ((Get-FileHash -LiteralPath $policy).Hash -ne $policyHash) { throw 'Cambió la configuración restaurada' }
    $diagnosticFile = Join-Path $TestDir 'diagnostico.json'
    $offline = Craft @('diagnostics','--out',$diagnosticFile)
    if ($offline.engine.connected -or $offline.inventory.data.active -ne 5 -or $offline.inventory.data.missing_executables -ne 0 -or
        $offline.queue.data.running -ne 1 -or $offline.queue.data.queued -ne 1 -or !$offline.automation.read_permission_configured) {
        throw 'El diagnóstico del almacén restaurado no concuerda'
    }
    $json = Get-Content -LiteralPath $diagnosticFile -Raw
    if ($json -match '(?i)ipc\.token|prueba\.docx|artifacts' -or $json.Contains($TestDir.Replace('\','\\'))) {
        throw 'El informe contiene datos sensibles'
    }

    Start-Motor $BinDir $false
    if ((Read-Inventory) -ne $inventory -or (Craft @('automation','scope')).read_root -notlike '*Lectura autorizada') {
        throw 'Cambió el inventario o la política de automatización'
    }
    $after = Wait-Job $interruptedId
    $pending = Wait-Job $queuedId
    $done = Craft @('jobs','show',$completeId)
    if ($after.recoveries -ne 1 -or $after.attempts -ne 2 -or $after.artifacts.Count -ne 2 -or
        $after.steps[1].cli -ne $interrupted.steps[1].cli -or (Get-FileHash -LiteralPath $after.artifacts[0].path).Hash -ne $firstHash -or
        $pending.attempts -ne 1 -or $done.state -ne 'completed' -or (Get-FileHash -LiteralPath $done.artifacts[0].path).Hash -ne $completeHash) {
        throw 'La cola no se recuperó desde los puntos esperados'
    }
    Stop-Motor
    Write-Output "Inventario, paquetes y configuración recuperados."
    Write-Output "Completado $completeId. Reanudado $interruptedId. Pendiente $queuedId."
    Write-Output "Copia inválida rechazada. Diagnóstico exportado sin rutas ni identificadores de trabajos."
} finally {
    if ($script:engine -and !$script:engine.HasExited) { $script:engine.Kill() }
}
