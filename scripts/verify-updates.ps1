param(
    [Parameter(Mandatory)] [string]$BinDir,
    [Parameter(Mandatory)] [string]$RecoveryBinDir,
    [Parameter(Mandatory)] [string]$PackagesDir,
    [Parameter(Mandatory)] [string]$Docx,
    [Parameter(Mandatory)] [string]$TestDir
)

$ErrorActionPreference = 'Stop'
$BinDir = (Resolve-Path -LiteralPath $BinDir).Path
$RecoveryBinDir = (Resolve-Path -LiteralPath $RecoveryBinDir).Path
$PackagesDir = (Resolve-Path -LiteralPath $PackagesDir).Path
$Docx = (Resolve-Path -LiteralPath $Docx).Path
if (Test-Path -LiteralPath $TestDir) { throw 'Se requiere un directorio de pruebas nuevo' }
$TestDir = (New-Item -ItemType Directory -Path $TestDir).FullName
$marker = Join-Path $TestDir 'jobs\recovery-test.ready'
$release = Join-Path $TestDir 'jobs\recovery-test.continue'
$ctl = Join-Path $BinDir 'craftctl.exe'
$process = $null
$old = @{}
$new = @{}

function Invoke-Craft([string[]]$Arguments) {
    $json = & $ctl --data-dir $TestDir @Arguments
    if ($LASTEXITCODE) { throw "craftctl falló: $Arguments" }
    return ($json | Out-String | ConvertFrom-Json)
}
function Begin-Engine([string]$Directory,[bool]$Instrumented) {
    $previous = $env:ARTCRAFT_TEST_PAUSE_AFTER_FIRST
    try {
        if($Instrumented) { $env:ARTCRAFT_TEST_PAUSE_AFTER_FIRST = '1' }
        else { Remove-Item Env:ARTCRAFT_TEST_PAUSE_AFTER_FIRST -ErrorAction SilentlyContinue }
        $script:process = Start-Process (Join-Path $Directory 'craft-server.exe') -ArgumentList ('--data-dir "'+$TestDir+'"') -WindowStyle Hidden -PassThru -RedirectStandardError (Join-Path $TestDir "engine-$Instrumented.log")
    } finally { $env:ARTCRAFT_TEST_PAUSE_AFTER_FIRST = $previous }
    for($attempt=0;$attempt -lt 150;$attempt++){
        if($script:process.HasExited){throw 'El motor de prueba terminó prematuramente'}
        if(Test-Path (Join-Path $TestDir 'ipc.token')){
            & $ctl --data-dir $TestDir status 2>$null | Out-Null
            if(!$LASTEXITCODE){return}
        }
        Start-Sleep -Milliseconds 150
    }
    throw 'El motor no arrancó'
}
function Stop-Engine {
    if($script:process -and !$script:process.HasExited){
        $script:process.Kill()
        if(!$script:process.WaitForExit(10000)){throw 'No se detuvo el motor de pruebas'}
    }
}
function Check-Receipt($item,[string]$version,[string]$format){
    if($item.version -ne $version -or $item.format -ne $format -or
        !(Test-Path -LiteralPath $item.cli) -or !(Test-Path -LiteralPath $item.gui) -or
        $item.cli_sha256.Length -ne 64 -or $item.gui_sha256.Length -ne 64){
        throw "Recibo inválido $version ($format)"
    }
}
function Load-Baseline([string]$app,[string]$version,[string]$format){
    $item=Invoke-Craft @('install',$app,'--version',$version,'--format',$format,'--from-dir',$PackagesDir)
    Check-Receipt $item $version $format
    $old[$app]=$item
    Write-Output "$app base $version $format"
}
function Update-App([string]$app,[string]$version,[string]$format){
    $item=Invoke-Craft @('update',$app,'--version',$version,'--format',$format,'--from-dir',$PackagesDir)
    Check-Receipt $item $version $format
    if($old[$app].cli -eq $item.cli -or !(Test-Path -LiteralPath $old[$app].cli)){throw "Actualización reemplazó archivos anteriores de $app"}
    $new[$app]=$item
    Write-Output "$app actualizado a $version $format"
}
function Undo-App([string]$app){
    $item=Invoke-Craft @('rollback',$app)
    if($item.cli -ne $old[$app].cli -or !(Test-Path -LiteralPath $new[$app].cli)){throw "Reversión incorrecta de $app"}
    if(@(Invoke-Craft @('history',$app)).Count -ne 2){throw "Historial incorrecto de $app"}
    Write-Output "$app revertido a $($item.version)"
}
function Start-Paused {
    $submitted=@(Invoke-Craft @('jobs','submit','word-pdf-report',$Docx))[0]
    $watch=[Diagnostics.Stopwatch]::StartNew()
    while($watch.Elapsed.TotalSeconds -lt 300){
        $job=Invoke-Craft @('jobs','show',$submitted.id)
        if($job.state -eq 'failed'){throw $job.error}
        if((Test-Path -LiteralPath $marker) -and (Get-Content -LiteralPath $marker -Raw) -eq $job.id){
            if($job.state -ne 'running' -or $job.artifacts.Count -ne 1 -or $job.attempts -ne 1){throw 'Punto de pausa incorrecto'}
            return $job
        }
        Start-Sleep -Milliseconds 400
    }
    throw 'El trabajo no llegó al primer resultado confirmado'
}
function Complete-Paused($job, $word, $pdf){
    [IO.File]::WriteAllText($release,$job.id)
    $watch=[Diagnostics.Stopwatch]::StartNew()
    while($watch.Elapsed.TotalSeconds -lt 300){
        $after=Invoke-Craft @('jobs','show',$job.id)
        if($after.state -eq 'failed'){throw $after.error}
        if($after.state -eq 'completed'){
            if($after.attempts -ne 2 -or $after.recoveries -ne 0 -or
                $after.artifacts[0].version -ne $word.version -or $after.artifacts[1].version -ne $pdf.version -or
                $after.steps[0].cli -ne $word.cli -or $after.steps[1].cli -ne $pdf.cli -or
                $after.artifacts[0].path -ne $job.artifacts[0].path){
                throw 'El trabajo cambió de ejecutable o repitió el primer paso'
            }
            $report=Get-Content -LiteralPath $after.artifacts[1].path -Raw | ConvertFrom-Json
            if($report.pages -lt 1){throw 'PdfCraft no confirmó páginas'}
            Write-Output "Trabajo $($job.id): $($word.version) → $($pdf.version), $($report.pages) páginas, versiones conservadas"
            return
        }
        Start-Sleep -Milliseconds 400
    }
    throw 'No terminó el trabajo después de liberar la pausa'
}

try {
    Begin-Engine $RecoveryBinDir $true
    Load-Baseline wordcraft '0.20.1' msi
    Load-Baseline pdfcraft '0.23.1' msi

    $duringUpdate=Start-Paused
    $bad=New-Item -ItemType Directory "$TestDir/corrupto"
    'mal' | Set-Content -LiteralPath "$($bad.FullName)/wordcraft-0.21.0-windows-x64.msi"
    $rejected=& $ctl --data-dir $TestDir update wordcraft --format msi --from-dir $bad.FullName 2>&1
    if(!$LASTEXITCODE -or ($rejected -join ' ') -notmatch 'SHA-256 incorrecto'){throw 'No se rechazó el MSI alterado'}
    if((Invoke-Craft @('list') | Where-Object app -eq wordcraft).managed.cli -ne $old.wordcraft.cli){throw 'El fallo cambió la versión activa'}
    Write-Output 'MSI alterado rechazado. La versión activa se conservó.'
    Update-App wordcraft '0.21.0' zip
    Update-App pdfcraft '0.23.2' zip
    Complete-Paused $duringUpdate $old.wordcraft $old.pdfcraft

    $duringRollback=Start-Paused
    Undo-App wordcraft
    Undo-App pdfcraft
    Complete-Paused $duringRollback $new.wordcraft $new.pdfcraft

    Load-Baseline gridcraft '0.19.1' msi
    Update-App gridcraft '0.20.0' zip
    Undo-App gridcraft
    Load-Baseline deckcraft '0.19.1' msi
    Update-App deckcraft '0.20.0' zip
    Undo-App deckcraft
    Load-Baseline notecraft '0.0.34' zip
    Update-App notecraft '0.0.37' msi
    Undo-App notecraft

    Stop-Engine
    Begin-Engine $BinDir $false
    $inventory=Invoke-Craft @('list')
    foreach($entry in $inventory){
        if($entry.managed.cli -ne $old[$entry.app].cli -or !$entry.managed_files_present){
            throw "La activación de $($entry.app) no persistió"
        }
    }
    Write-Output 'Actualización y reversión verificadas para las cinco aplicaciones tras reiniciar.'
} finally { Stop-Engine }
