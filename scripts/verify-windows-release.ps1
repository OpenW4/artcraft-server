param(
    [Parameter(Mandatory)] [string]$BaselineMsi,
    [Parameter(Mandatory)] [string]$UpgradeMsi,
    [Parameter(Mandatory)] [string]$BaselineRecoveryBin,
    [Parameter(Mandatory)] [string]$Packages,
    [Parameter(Mandatory)] [string]$Fixtures,
    [Parameter(Mandatory)] [string]$TestDir,
    [string]$SeedDir,
    [ValidateSet('0.23.1','0.23.2')] [string]$PdfBaseline = '0.23.1',
    [switch]$IsolatedFamily
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if (![Runtime.InteropServices.RuntimeInformation]::IsOSPlatform([Runtime.InteropServices.OSPlatform]::Windows) -or
    [Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne 'X64') {
    throw 'La prueba requiere Windows x64'
}

$settingsName = if ($IsolatedFamily) { 'ArtCraftServerPhase9Test' } else { 'ArtCraftServer' }
$settingsKey = "HKCU:\Software\$settingsName"
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if ((Test-Path -LiteralPath $settingsKey) -or (Get-ItemProperty -LiteralPath $runKey -Name $settingsName -ErrorAction SilentlyContinue)) {
    throw 'El perfil contiene una instalación de ArtCraft Server'
}

$BaselineMsi = (Resolve-Path -LiteralPath $BaselineMsi).Path
$UpgradeMsi = (Resolve-Path -LiteralPath $UpgradeMsi).Path
$BaselineRecoveryBin = (Resolve-Path -LiteralPath $BaselineRecoveryBin).Path
$Packages = (Resolve-Path -LiteralPath $Packages).Path
$Fixtures = (Resolve-Path -LiteralPath $Fixtures).Path
if ($SeedDir) { $SeedDir = (Resolve-Path -LiteralPath $SeedDir).Path }

if (Test-Path -LiteralPath $TestDir) { throw 'Se requiere un directorio de ensayo nuevo' }
$TestDir = (New-Item -ItemType Directory -Path $TestDir).FullName
$bin = Join-Path $TestDir 'Programa aislado'
$data = Join-Path $TestDir 'Datos aislados'
$ctl = Join-Path $bin 'craftctl.exe'
$launcher = Join-Path $bin 'artcraft-maintenance.exe'
$scope = (New-Item -ItemType Directory -Path (Join-Path $TestDir 'Entrada autorizada')).FullName
$docx = Join-Path $scope 'ensayo.docx'
Copy-Item -LiteralPath (Join-Path $Fixtures 'phase0.docx') -Destination $docx
$pdf = (Resolve-Path -LiteralPath (Join-Path $Fixtures 'fixture.pdf')).Path

$release = [ordered]@{
    wordcraft = @('0.20.1','0.21.0','word-to-pdf',$docx)
    gridcraft = @('0.19.1','0.20.0','grid-csv-to-xlsx', (Join-Path $Fixtures 'fixture.csv'))
    deckcraft = @('0.19.1','0.20.0','deck-inspect', (Join-Path $Fixtures 'fixture.pptx'))
    pdfcraft = @($PdfBaseline,'0.23.2','pdf-inspect',$pdf)
    notecraft = @('0.0.34','0.0.37','note-tree', (Join-Path $Fixtures 'notes-phase0'))
}
function Has-Archive([string]$App, [string]$Version) {
    $path = Join-Path $Packages "$App-$Version-windows-x64-portable.zip"
    if (!(Test-Path -LiteralPath $path)) { return $false }
    $record = $catalog | Where-Object { $_.app -eq $App -and $_.version -eq $Version }
    return (Get-FileHash -LiteralPath $path).Hash -eq $record.sha256
}
$catalog = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot '../paquetes-x64.json') | ConvertFrom-Json
if (!$SeedDir) {
    foreach ($row in $release.GetEnumerator()) {
        foreach ($version in $row.Value[0..1]) {
            if (!(Has-Archive $row.Key $version)) { throw "Falta el paquete verificado $($row.Key) $version" }
        }
    }
}

function Product-Code([string]$Path) {
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $db = $installer.OpenDatabase($Path,0)
    if ($db.SummaryInformation(0).Property(7) -notmatch '^x64;') { throw 'MSI de otra arquitectura' }
    $view = $db.OpenView('SELECT `Property`,`Value` FROM `Property`')
    $view.Execute()
    $properties = @{}
    while ($row = $view.Fetch()) {
        $properties[$row.StringData(1)] = $row.StringData(2)
    }
    $family = if ($IsolatedFamily) { '{58ED7B0D-F626-4241-A190-CBDD8F94C1B0}' } else { '{CD55060A-9336-4FE9-AE16-9C2FCA942A45}' }
    if ($properties.UpgradeCode -ne $family -or !$properties.ProductCode) {
        throw 'No coincide la familia MSI del ensayo'
    }
    return $properties.ProductCode
}

function Invoke-Msi([string]$CommandLine, [string]$Name, [int[]]$Expected = @(0)) {
    $log = Join-Path $TestDir "$Name.log"
    $watch = [Diagnostics.Stopwatch]::StartNew()
    do {
        $p = Start-Process "$env:SystemRoot\System32\msiexec.exe" -ArgumentList "$CommandLine /qn REBOOT=ReallySuppress /L*v `"$log`"" -WindowStyle Hidden -PassThru
        if (!$p.WaitForExit(180000)) { throw "Windows Installer agotó el plazo. $log" }
        if ($p.ExitCode -ne 1618) { break }
        Start-Sleep -Milliseconds 750
    } while ($watch.Elapsed.TotalSeconds -lt 120)
    if ($p.ExitCode -notin $Expected) { throw "Windows Installer devolvió $($p.ExitCode). $log" }
}

function Craft([string[]]$Arguments) {
    $output = & $ctl --data-dir $data @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "craftctl $($Arguments -join ' ') falló. $output" }
    return ($output | Out-String | ConvertFrom-Json)
}

function Expect-Failure([string[]]$Arguments, [string]$Reason) {
    $output = & $ctl --data-dir $data @Arguments 2>&1 | Out-String
    if ($LASTEXITCODE -eq 0 -or $output -notlike "*$Reason*") {
        throw "Se esperaba el rechazo $Reason. $output"
    }
}

function Wait-Motor([string]$Version) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt 150) {
        try {
            $status = Craft @('status')
            if ($status.version -eq $Version) { return $status }
        } catch {}
        Start-Sleep -Milliseconds 250
    }
    throw "No se inició el motor $Version"
}

function Stop-Motor {
    $running = Craft @('status')
    $p = Get-Process -Id $running.pid
    $null = Craft @('stop')
    if (!$p.WaitForExit(20000)) { throw 'No se detuvo el motor' }
}

function Wait-Job([string]$Id, [string]$Expected = 'completed') {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt 240) {
        $job = Craft @('jobs','show',$Id)
        if ($job.state -eq $Expected) { return $job }
        if ($job.state -in @('failed','completed','cancelled')) { throw "Estado inesperado de $Id. $($job.state) $($job.error)" }
        Start-Sleep -Milliseconds 250
    }
    throw "Trabajo $Id agotó el plazo"
}

function Managed([string]$Name) {
    return (Craft @('list') | Where-Object app -eq $Name).managed
}

function Activate-Package([string]$Operation, [string]$App, [string]$Version) {
    $fresh = Has-Archive $App $Version
    $format = if ($fresh) { 'zip' } else {
        (@(Craft @('history',$App)) | Where-Object version -eq $Version | Select-Object -First 1).format
    }
    if (!$format) { throw "No está disponible el formato de $App $Version" }
    $arguments = @($Operation,$App,'--version',$Version,'--format',$format)
    if ($fresh) { $arguments += @('--from-dir',$Packages) }
    $null = Craft $arguments
    $source = if ($fresh) { 'paquete original instalado' } else { 'versión retenida verificada' }
    return $source
}

function With-ModifiedExecutable([string]$Path, [scriptblock]$Check) {
    $path = $Path -replace '^\\\\\?\\',''
    if (!$path.StartsWith($data + '\packages\', [StringComparison]::OrdinalIgnoreCase)) {
        throw 'No se modificará un archivo fuera del almacén de ensayo'
    }
    $file = [IO.File]::Open($path,'Open','ReadWrite','Read')
    try {
        $length = $file.Length
        $file.Position = $length
        $file.WriteByte(0)
    } finally { $file.Dispose() }
    try { & $Check }
    finally {
        $file = [IO.File]::Open($path,'Open','Write','Read')
        try { $file.SetLength($length) } finally { $file.Dispose() }
    }
}

$baselineCode = Product-Code $BaselineMsi
$upgradeCode = Product-Code $UpgradeMsi
$testMotor = $null
$opened = @{}
$clean = $false
try {
    if ($SeedDir) {
        @'
import json
import shutil
import sqlite3
import sys
from pathlib import Path

source, target = (Path(p).resolve() for p in sys.argv[1:])
target.mkdir()

def relocate(path):
    original = Path(str(Path(path).resolve()).removeprefix(chr(92) * 2 + "?" + chr(92)))
    relative = original.relative_to(source)
    output = target / relative
    if original.is_file() and not output.exists():
        output.parent.mkdir(parents=True, exist_ok=True)
        # Applications and integrity checks must be able to modify only the test copy.
        shutil.copy2(original, output)
    return str(output)

with sqlite3.connect((source / "inventory.sqlite3").as_uri() + "?mode=ro", uri=True) as current:
    with sqlite3.connect(target / "inventory.sqlite3") as copied:
        current.backup(copied)
        # Keep previously verified receipts and exercise activation from an empty inventory.
        copied.execute("DELETE FROM active")
        for key, receipt in copied.execute("SELECT id, receipt FROM activations").fetchall():
            value = json.loads(receipt)
            value["cli"], value["gui"] = relocate(value["cli"]), relocate(value["gui"])
            copied.execute("UPDATE activations SET cli=?, receipt=? WHERE id=?", (value["cli"], json.dumps(value), key))
'@ | py - $SeedDir $data
        if ($LASTEXITCODE) { throw 'No se pudo preparar el inventario verificado de ensayo' }
    }
    Invoke-Msi ('/i "'+$BaselineMsi+'" INSTALLFOLDER="'+$bin+'" ARTCRAFTDATADIR="'+$data+'"') '01-instalar-0.8.0'
    $null = Wait-Motor '0.8.0'
    foreach ($app in 'wordcraft','pdfcraft') {
        $method = Activate-Package 'install' $app $release[$app][0]
        Write-Output "Instalación $app $($release[$app][0]): $method."
    }
    $policyFile = Join-Path $data 'automation.json'
    $null = Craft @('automation','allow',$scope)
    $policy = (Get-FileHash -LiteralPath $policyFile).Hash
    $pdfBefore = Managed 'pdfcraft' | ConvertTo-Json -Depth 8 -Compress
    Stop-Motor

    $oldFlag = $env:ARTCRAFT_TEST_PAUSE_AFTER_FIRST
    try {
        $env:ARTCRAFT_TEST_PAUSE_AFTER_FIRST = '1'
        $testMotor = Start-Process (Join-Path $BaselineRecoveryBin 'craft-server.exe') -ArgumentList ('--data-dir "'+$data+'"') -WindowStyle Hidden -PassThru
    } finally { $env:ARTCRAFT_TEST_PAUSE_AFTER_FIRST = $oldFlag }
    $null = Wait-Motor '0.8.0'
    $finishedId = @(Craft @('jobs','submit','pdf-inspect',$pdf))[0].id
    $finished = Wait-Job $finishedId
    $finishedHash = (Get-FileHash -LiteralPath $finished.artifacts[0].path).Hash
    $interruptedId = @(Craft @('jobs','submit','word-pdf-report',$docx))[0].id
    $marker = Join-Path $data 'jobs\recovery-test.ready'
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while (!(Test-Path -LiteralPath $marker) -and $watch.Elapsed.TotalSeconds -lt 180) {
        Start-Sleep -Milliseconds 250
    }
    $interrupted = Craft @('jobs','show',$interruptedId)
    if ($interrupted.state -ne 'running' -or $interrupted.artifacts.Count -ne 1) { throw 'No se alcanzó el primer resultado' }
    $firstHash = (Get-FileHash -LiteralPath $interrupted.artifacts[0].path).Hash
    $queuedId = @(Craft @('jobs','submit','pdf-inspect',$pdf))[0].id
    if ((Craft @('jobs','show',$queuedId)).state -ne 'queued') { throw 'Falta el trabajo pendiente' }
    Stop-Motor

    Invoke-Msi ('/i "'+$UpgradeMsi+'"') '02-actualizar-0.9.0'
    $null = Wait-Motor '0.9.0'
    $resumed = Wait-Job $interruptedId
    $pending = Wait-Job $queuedId
    if ($resumed.recoveries -ne 1 -or $resumed.attempts -ne 2 -or $pending.attempts -ne 1 -or
        $resumed.steps[1].cli -ne $interrupted.steps[1].cli -or
        (Get-FileHash -LiteralPath $resumed.artifacts[0].path).Hash -ne $firstHash -or
        (Get-FileHash -LiteralPath $policyFile).Hash -ne $policy -or
        (Managed 'pdfcraft' | ConvertTo-Json -Depth 8 -Compress) -ne $pdfBefore) {
        throw 'La actualización cambió el inventario, la cola o la configuración'
    }
    Write-Output "MSI 0.8.0 → 0.9.0 conservó el inventario y la configuración. Reanudado $interruptedId. Pendiente $queuedId."

    if (!$SeedDir) {
        Stop-Motor
        $archive = Join-Path $TestDir 'recuperacion.zip'
        $backup = Craft @('backup','create',$archive)
        $null = Craft @('backup','verify',$archive)
        $resolved = (Resolve-Path -LiteralPath $data).Path
        $lost = Join-Path $TestDir 'Estado perdido'
        if ($resolved -ne (Join-Path $TestDir 'Datos aislados') -or (Test-Path -LiteralPath $lost)) { throw 'Ruta imprevista de restauración' }
        Move-Item -LiteralPath $resolved -Destination $lost
        $null = Craft @('backup','restore',$archive,'--confirm')
        $starter = Start-Process $launcher -ArgumentList ('start --data-dir "' + $data + '"') -WindowStyle Hidden -PassThru
        if (!$starter.WaitForExit(30000) -or $starter.ExitCode) { throw 'No se pudo iniciar el almacén restaurado' }
        $null = Wait-Motor '0.9.0'
        $after = Craft @('jobs','show',$finishedId)
        if ((Get-FileHash -LiteralPath $after.artifacts[0].path).Hash -ne $finishedHash -or
            (Get-FileHash -LiteralPath $policyFile).Hash -ne $policy -or
            (Managed 'pdfcraft' | ConvertTo-Json -Depth 8 -Compress) -ne $pdfBefore) { throw 'La copia no recuperó el estado anterior' }
        Write-Output "Restaurados $($backup.files) archivos y el artefacto confirmado de $finishedId."
    }

    $active = Managed 'pdfcraft'
    With-ModifiedExecutable $active.gui { Expect-Failure @('open','pdfcraft') 'SHA-256 del ejecutable incorrecto' }
    With-ModifiedExecutable $active.cli {
        $id = @(Craft @('jobs','submit','pdf-inspect',$pdf))[0].id
        $failed = Wait-Job $id 'failed'
        if ($failed.error -notlike '*SHA-256 del ejecutable incorrecto*') { throw 'No se bloqueó el binario modificado' }
    }
    Write-Output 'Rechazados el ejecutable gráfico y la CLI alterados.'

    foreach ($row in $release.GetEnumerator()) {
        $app = $row.Key
        $from,$to,$workflow,$inputPath = $row.Value
        if ($app -notin @('wordcraft','pdfcraft')) {
            $method = Activate-Package 'install' $app $from
            Write-Output "Instalación $app ${from}: $method."
        }
        $source = Activate-Package 'update' $app $to
        $active = Managed $app
        if ($active.version -ne $to -or !$active.cli_sha256 -or !$active.gui_sha256) { throw "Paquete activo incorrecto de $app" }
        if ((Get-FileHash -LiteralPath $active.cli).Hash -ne $active.cli_sha256) { throw "Huella inesperada de $app" }
        $history = @(Craft @('history',$app))
        if ($from -notin $history.version) { throw "No se conservó $app $from" }
        $id = @(Craft @('jobs','submit',$workflow,$inputPath))[0].id
        $done = Wait-Job $id
        if ($done.artifacts[0].version -ne $to -or $done.artifacts[0].bytes -lt 1) { throw "No se produjo el resultado de $app $to" }
        $transition = if ($from -eq $to) { "$to (revalidada)" } else { "$from → $to" }
        Write-Output "$app $transition, $source. Trabajo $id, $($done.artifacts[0].bytes) bytes."
    }

    foreach ($app in $release.Keys) {
        $launch = Craft @('open',$app)
        $opened[$app] = Get-Process -Id $launch.pid
        $managed = (Managed $app).gui -replace '^\\\\\?\\',''
        if ($opened[$app].Path -ne $managed) { throw "La ventana no corresponde al inventario de $app" }
    }
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $visible = @{}
    while ($visible.Count -lt $opened.Count -and $watch.Elapsed.TotalSeconds -lt 180) {
        foreach ($app in $opened.Keys) {
            if ($visible.ContainsKey($app)) { continue }
            $p = $opened[$app]
            $p.Refresh()
            if (!$p.HasExited -and $p.MainWindowHandle -ne [IntPtr]::Zero -and $p.MainWindowTitle) {
                $visible[$app] = $true
                Write-Output "$app abrió la ventana $($p.MainWindowTitle)"
            }
        }
        Start-Sleep -Milliseconds 350
    }
    if ($visible.Count -ne 5) { throw "Ventanas sin verificar: $(@($release.Keys | Where-Object { !$visible.ContainsKey($_) }) -join ', ')" }
    $null = Craft @('diagnostics','--out',(Join-Path $TestDir 'diagnostico.json'))
    Invoke-Msi "/x $upgradeCode" '03-desinstalar-0.9.0'
    if ((Test-Path -LiteralPath $ctl) -or !(Test-Path -LiteralPath $policyFile)) { throw 'La desinstalación no dejó los datos intactos' }
    $clean = $true
} finally {
    foreach ($p in $opened.Values) {
        if (!$p.HasExited) { $null = $p.CloseMainWindow(); if (!$p.WaitForExit(5000)) { $p.Kill() } }
    }
    if ($testMotor -and !$testMotor.HasExited) { $testMotor.Kill() }
    if (!$clean) {
        Invoke-Msi "/x $upgradeCode" 'limpieza-0.9.0' @(0,1605)
        Invoke-Msi "/x $baselineCode" 'limpieza-0.8.0' @(0,1605)
    }
}
