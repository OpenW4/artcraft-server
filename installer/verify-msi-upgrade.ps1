param(
    [Parameter(Mandatory)] [string]$BaselineMsi,
    [Parameter(Mandatory)] [string]$UpgradeMsi,
    [string]$Inventory,
    [string]$Packages,
    [Parameter(Mandatory)] [string]$Docx,
    [Parameter(Mandatory)] [string]$Pdf,
    [Parameter(Mandatory)] [string]$TestDir,
    [string]$UnsignedMsi,
    [string]$Csv,
    [string]$Deck,
    [string]$Notes
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$BaselineMsi = (Resolve-Path -LiteralPath $BaselineMsi).Path
$UpgradeMsi = (Resolve-Path -LiteralPath $UpgradeMsi).Path
if ([bool]$Inventory -eq [bool]$Packages) { throw 'Indica Inventory o Packages, exclusivamente' }
if ($Inventory) { $Inventory = (Resolve-Path -LiteralPath $Inventory).Path }
if ($Packages) { $Packages = (Resolve-Path -LiteralPath $Packages).Path }
$Docx = (Resolve-Path -LiteralPath $Docx).Path
$Pdf = (Resolve-Path -LiteralPath $Pdf).Path
$settingsKey = 'HKCU:\Software\ArtCraftServer'
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if (Test-Path -LiteralPath $settingsKey) { throw 'El perfil ya tiene una instalación de ArtCraft Server' }
if (Get-ItemProperty -LiteralPath $runKey -Name ArtCraftServer -ErrorAction SilentlyContinue) {
    throw 'El perfil ya tiene un arranque de ArtCraft Server'
}
if (Test-Path -LiteralPath $TestDir) { throw 'Se requiere un directorio de prueba nuevo' }
$TestDir = (New-Item -ItemType Directory -Path $TestDir).FullName
$install = Join-Path $TestDir 'Programa aislado'
$data = (New-Item -ItemType Directory -Path (Join-Path $TestDir 'Datos aislados')).FullName
New-Item -ItemType File -Path (Join-Path $data 'disable-editor-updates') | Out-Null
$allowed = (New-Item -ItemType Directory -Path (Join-Path $TestDir 'Entrada autorizada')).FullName
$ctl = Join-Path $install 'craftctl.exe'
$launcher = Join-Path $install 'artcraft-maintenance.exe'
$engine = Join-Path $install 'craft-server.exe'
$marker = Join-Path $data 'jobs\recovery-test.ready'
function Read-Product([string]$Path) {
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $db = $installer.OpenDatabase($Path, 0)
    $view = $db.OpenView('SELECT `Property`,`Value` FROM `Property`')
    $view.Execute()
    $properties = @{}
    while ($row = $view.Fetch()) { $properties[$row.StringData(1)] = $row.StringData(2) }
    return $properties
}
$baseline = Read-Product $BaselineMsi
$upgrade = Read-Product $UpgradeMsi
$baselineCode = $baseline.ProductCode
$upgradeCode = $upgrade.ProductCode
$baselineVersion = $baseline.ProductVersion
$upgradeVersion = $upgrade.ProductVersion
if ($Inventory) { Copy-Item -LiteralPath $Inventory -Destination (Join-Path $data 'inventory.sqlite3') }
$inputDocx = Join-Path $allowed 'informe.docx'
Copy-Item -LiteralPath $Docx -Destination $inputDocx

function Invoke-Msi([string]$Arguments, [string]$Name, [int[]]$Allowed = @(0)) {
    $log = Join-Path $TestDir "$Name.log"
    $command = "$Arguments /qn REBOOT=ReallySuppress /L*v " + '"' + $log + '"'
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        $process = Start-Process "$env:SystemRoot\System32\msiexec.exe" -ArgumentList $command -WindowStyle Hidden -PassThru
        if (!$process.WaitForExit(120000)) { throw "MSI agotó el plazo. $log" }
        if ($process.ExitCode -ne 1618) { break }
        Start-Sleep -Milliseconds 800
    } while ($clock.Elapsed.TotalSeconds -lt 120)
    if ($process.ExitCode -notin $Allowed) {
        throw "MSI $Name terminó con $($process.ExitCode). Consulta $log"
    }
    return $process.ExitCode
}
function Craft([string[]]$Arguments) {
    $json = & $ctl --data-dir $data @Arguments
    if ($LASTEXITCODE) { throw "craftctl falló: $Arguments" }
    return ($json | Out-String | ConvertFrom-Json)
}
function Wait-Motor([string]$Version) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt 150) {
        if (Test-Path -LiteralPath $ctl) {
            try {
                $raw = & $ctl --data-dir $data status 2>$null
                if (!$LASTEXITCODE) {
                    $status = $raw | Out-String | ConvertFrom-Json
                    if ($status.version -eq $Version) { return $status }
                }
            } catch [Management.Automation.ApplicationFailedException] {
                # Windows Installer may be replacing craftctl.exe during this poll.
            }
        }
        Start-Sleep -Milliseconds 200
    }
    throw "No se inició el motor $Version"
}
function Wait-Completed([string]$Id) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt 180) {
        $job = Craft @('jobs','show',$Id)
        if ($job.state -eq 'completed') { return $job }
        if ($job.state -in @('failed','cancelled')) { throw "Trabajo $Id terminó en $($job.state). $($job.error)" }
        Start-Sleep -Milliseconds 300
    }
    throw "El trabajo $Id agotó el plazo"
}
function Read-Startup {
    $entry = Get-ItemPropertyValue -LiteralPath $runKey -Name ArtCraftServer
    if ($entry -ne ('"' + $launcher + '" start')) { throw "Entrada de arranque inesperada: $entry" }
    return $entry
}
function Managed-Inventory {
    $managed = @(Craft @('list') | ForEach-Object { [ordered]@{ app = $_.app; cli = $_.managed.cli; version = $_.managed.version; sha256 = $_.managed.sha256 } } | Sort-Object { $_.app })
    if ($managed.Count -ne 5 -or @($managed | Where-Object { !($_.cli) }).Count) { throw 'Faltan instalaciones administradas' }
    return ($managed | ConvertTo-Json -Depth 10 -Compress)
}
function Publish-LocalUpdate([string]$Package, [string]$Hash) {
    $name = Split-Path -Leaf $Package
    Copy-Item -LiteralPath $Package -Destination (Join-Path $feedDir $name)
    $manifest = Join-Path $feedDir 'latest-x64.json'
    @{
        version = $upgradeVersion
        url = "http://127.0.0.1:47853/$name"
        size = (Get-Item -LiteralPath $Package).Length
        sha256 = $Hash
    } | ConvertTo-Json | Set-Content -LiteralPath "$manifest.new" -Encoding utf8NoBOM
    [IO.File]::Move("$manifest.new", $manifest, $true)
}
function Wait-Rejection([string]$Pattern) {
    $log = Join-Path $data 'msi-maintenance.log'
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt 75) {
        if ((Test-Path -LiteralPath $log) -and (Select-String -Quiet -LiteralPath $log -Pattern $Pattern)) { return }
        Start-Sleep -Milliseconds 500
    }
    throw "No quedó registrado el rechazo esperado. $Pattern"
}
function Test-ManagedApps {
    $originalAppData = $env:APPDATA
    $originalLocalAppData = $env:LOCALAPPDATA
    $localAppData = (New-Item -ItemType Directory -Path (Join-Path $TestDir 'Aplicaciones local')).FullName
    $roamingAppData = (New-Item -ItemType Directory -Path (Join-Path $TestDir 'Aplicaciones roaming')).FullName
    foreach ($app in 'wordcraft','gridcraft','deckcraft','pdfcraft','notecraft') {
        $registered = @(Craft @('list') | Where-Object app -eq $app)[0].managed.gui
        try {
            $env:APPDATA = $roamingAppData
            $env:LOCALAPPDATA = $localAppData
            $appProcess = Get-Process -Id (Craft @('open',$app)).pid
        } finally {
            $env:APPDATA = $originalAppData
            $env:LOCALAPPDATA = $originalLocalAppData
        }
        try {
            $expected = $registered -replace '^\\\\\?\\',''
            if ($appProcess.Path -ne $expected) {
                throw "El ejecutable abierto no concuerda con $app"
            }
            $clock = [Diagnostics.Stopwatch]::StartNew()
            while ($clock.Elapsed.TotalSeconds -lt 90) {
                $appProcess.Refresh()
                if ($appProcess.MainWindowHandle -ne [IntPtr]::Zero -or $appProcess.HasExited) { break }
                Start-Sleep -Milliseconds 250
            }
            if ($appProcess.HasExited -or $appProcess.MainWindowHandle -eq [IntPtr]::Zero) {
                throw "No apareció la ventana de $app"
            }
            Write-Output "$app abrió su ventana: $($appProcess.MainWindowTitle)"
        } finally {
            if (!$appProcess.HasExited) {
                $null = $appProcess.CloseMainWindow()
                if (!$appProcess.WaitForExit(5000)) { $appProcess.Kill() }
            }
        }
    }
    $flows = [ordered]@{
        'word-to-pdf' = $inputDocx
        'grid-csv-to-xlsx' = $Csv
        'deck-inspect' = $Deck
        'pdf-inspect' = $Pdf
        'note-tree' = $Notes
    }
    foreach ($flow in $flows.GetEnumerator()) {
        $path = (Resolve-Path -LiteralPath $flow.Value).Path
        $job = Wait-Completed @(Craft @('jobs','submit',$flow.Key,$path))[0].id
        if (!$job.artifacts.Count -or !(Test-Path -LiteralPath $job.artifacts[0].path)) {
            throw "Falta el resultado de $($flow.Key)"
        }
        Write-Output "$($flow.Key) completado: $($job.id)"
    }
}

$clean = $false
$feedProcess = $null
try {
    if ($UnsignedMsi) {
        $UnsignedMsi = (Resolve-Path -LiteralPath $UnsignedMsi).Path
        $feedDir = (New-Item -ItemType Directory -Path (Join-Path $TestDir 'feed')).FullName
        $feedScript = Join-Path $PSScriptRoot 'test-update-feed.mjs'
        $feedProcess = Start-Process node.exe -ArgumentList ('"'+$feedScript+'" "'+$feedDir+'"') -WindowStyle Hidden -PassThru
    }
    $installCommand = '/i "'+$BaselineMsi+'" INSTALLFOLDER="'+$install+'" ARTCRAFTDATADIR="'+$data+'"'
    $null = Invoke-Msi $installCommand "01-instalar-$baselineVersion"
    $initial = Wait-Motor $baselineVersion
    $startup = Read-Startup
    $settings = Get-ItemProperty -LiteralPath $settingsKey
    if ($settings.DataDir.TrimEnd('\') -ne $data -or $settings.InstallDir.TrimEnd('\') -ne $install) { throw 'Rutas de instalación incorrectas' }

    $stop = Start-Process $launcher -ArgumentList ('stop --engine "'+$engine+'" --data-dir "'+$data+'"') -WindowStyle Hidden -PassThru -Wait
    if ($stop.ExitCode) { throw 'No se pudo detener el motor base antes de probar la entrada de inicio' }
    $previous = $env:ARTCRAFT_TEST_PAUSE_AFTER_FIRST
    try {
        $env:ARTCRAFT_TEST_PAUSE_AFTER_FIRST = '1'
        $startupProcess = Start-Process $launcher -ArgumentList 'start' -WindowStyle Hidden -PassThru
        if (!$startupProcess.WaitForExit(15000) -or $startupProcess.ExitCode) { throw 'Falló el comando de inicio de sesión' }
    } finally { $env:ARTCRAFT_TEST_PAUSE_AFTER_FIRST = $previous }
    $before = Wait-Motor $baselineVersion
    if ($before.pid -eq $initial.pid) { throw 'La entrada de inicio no lanzó otro proceso' }
    Write-Output "MSI $baselineVersion registrado y motor arrancado con los datos guardados."

    if ($Packages) {
        $versions = [ordered]@{wordcraft='0.21.0';gridcraft='0.20.0';deckcraft='0.20.0';pdfcraft='0.23.2';notecraft='0.0.37'}
        foreach ($release in $versions.GetEnumerator()) {
            $null = Craft @('install',$release.Key,'--version',$release.Value,'--format','zip','--from-dir',$Packages)
        }
    }
    $null = Craft @('automation','allow',$allowed)
    $config = Join-Path $data 'automation.json'
    $configHash = (Get-FileHash -LiteralPath $config).Hash
    $savedInventory = Managed-Inventory

    $completeId = @(Craft @('jobs','submit','pdf-inspect',$Pdf))[0].id
    $completed = Wait-Completed $completeId
    $completePath = $completed.artifacts[0].path
    $completeHash = (Get-FileHash -LiteralPath $completePath).Hash

    $runningId = @(Craft @('jobs','submit','word-pdf-report',$inputDocx))[0].id
    for ($i=0;$i -lt 350;$i++){
        if ((Test-Path -LiteralPath $marker) -and (Get-Content -Raw -LiteralPath $marker) -eq $runningId) { break }
        Start-Sleep -Milliseconds 350
    }
    $running = Craft @('jobs','show',$runningId)
    if ($running.state -ne 'running' -or $running.artifacts.Count -ne 1 -or $running.attempts -ne 1) {
        throw 'No se alcanzó el checkpoint para la actualización'
    }
    $runningPath = $running.artifacts[0].path
    $runningHash = (Get-FileHash -LiteralPath $runningPath).Hash
    $queuedId = @(Craft @('jobs','submit','pdf-inspect',$Pdf))[0].id
    if ((Craft @('jobs','show',$queuedId)).state -ne 'queued') { throw 'Falta el trabajo en cola' }

    # Both original paths are picked up from HKCU, with no location switches on upgrade.
    if ($UnsignedMsi) {
        Publish-LocalUpdate $UpgradeMsi ('0' * 64)
        Wait-Rejection 'SHA-256 de MSI incorrecto'
        Publish-LocalUpdate $UnsignedMsi ((Get-FileHash -LiteralPath $UnsignedMsi).Hash)
        Wait-Rejection 'Authenticode:'
        if ((Wait-Motor $baselineVersion).pid -ne $before.pid) { throw 'Cambió el motor al rechazar las descargas' }
        Write-Output 'Rechazado un MSI con hash incorrecto y un MSI sin firma.'
        Publish-LocalUpdate $UpgradeMsi ((Get-FileHash -LiteralPath $UpgradeMsi).Hash)
    } else {
        $null = Invoke-Msi ('/i "'+$UpgradeMsi+'"') "02-actualizar-$upgradeVersion"
    }
    $after = Wait-Motor $upgradeVersion
    if ($after.pid -eq $before.pid) { throw 'El MSI no sustituyó el proceso del motor' }
    if ((Read-Startup) -ne $startup) { throw 'Cambió la entrada de inicio de sesión' }
    if ((Managed-Inventory) -ne $savedInventory) { throw 'El inventario cambió después de actualizar' }
    if ((Get-FileHash -LiteralPath $config).Hash -ne $configHash -or (Craft @('automation','scope')).read_root -notlike "*Entrada autorizada") {
        throw 'La política de automatización cambió después de actualizar'
    }
    $completedAfter = Craft @('jobs','show',$completeId)
    if ($completedAfter.state -ne 'completed' -or $completedAfter.artifacts[0].path -ne $completePath -or
        (Get-FileHash -LiteralPath $completePath).Hash -ne $completeHash) { throw 'Cambió el trabajo completado' }

    $resumed = Wait-Completed $runningId
    $queuedAfter = Wait-Completed $queuedId
    if ($resumed.recoveries -ne 1 -or $resumed.attempts -ne 2 -or
        $resumed.artifacts[0].path -ne $runningPath -or (Get-FileHash -LiteralPath $runningPath).Hash -ne $runningHash -or
        $resumed.steps[1].cli -ne $running.steps[1].cli -or $queuedAfter.attempts -ne 1) {
        throw 'La actualización no reanudó ambos estados de la cola correctamente'
    }
    Write-Output "MSI actualizado. Inventario y configuración conservados. Completado: $completeId. Reanudado: $runningId. En cola: $queuedId."
    if ($Csv -and $Deck -and $Notes) { Test-ManagedApps }
    $stop = Start-Process $launcher -ArgumentList 'stop' -WindowStyle Hidden -PassThru
    if (!$stop.WaitForExit(30000) -or $stop.ExitCode) { throw 'No se pudo detener el motor actualizado' }
    $null = Read-Startup
    $startupProcess = Start-Process $launcher -ArgumentList 'start' -WindowStyle Hidden -PassThru
    if (!$startupProcess.WaitForExit(15000) -or $startupProcess.ExitCode) { throw "Falló el arranque registrado de $upgradeVersion" }
    if ((Wait-Motor $upgradeVersion).pid -eq $after.pid) { throw "El arranque registrado no inició un nuevo motor $upgradeVersion" }
    Write-Output "El arranque registrado volvió a arrancar el motor $upgradeVersion."
    $null = Invoke-Msi "/x $upgradeCode" "03-desinstalar-$upgradeVersion"
    if ((Test-Path -LiteralPath $engine) -or (Get-ItemProperty -LiteralPath $runKey -Name ArtCraftServer -ErrorAction SilentlyContinue) -or
        !(Test-Path -LiteralPath $config) -or !(Test-Path -LiteralPath (Join-Path $data 'jobs.sqlite3')) -or
        !(Test-Path -LiteralPath (Join-Path $data 'inventory.sqlite3'))) {
        throw 'La desinstalación no retiró los binarios o modificó los datos guardados'
    }
    $clean = $true
    Write-Output 'El MSI retiró el arranque y los binarios al desinstalar. Los datos de prueba siguen disponibles.'
} finally {
    if ($feedProcess -and !$feedProcess.HasExited) { $feedProcess.Kill() }
    if (!$clean) {
        try { $null = Invoke-Msi "/x $upgradeCode" "limpieza-$upgradeVersion" @(0,1605) }
        catch { Write-Warning $_ }
        try { $null = Invoke-Msi "/x $baselineCode" "limpieza-$baselineVersion" @(0,1605) }
        catch { Write-Warning $_ }
    }
}
