param(
    [Parameter(Mandatory)] [string]$BinDir,
    [Parameter(Mandatory)] [string]$RecoveryBinDir,
    [Parameter(Mandatory)] [string]$DataDir,
    [Parameter(Mandatory)] [string]$Docx,
    [Parameter(Mandatory)] [string]$Csv,
    [Parameter(Mandatory)] [string]$Pptx,
    [Parameter(Mandatory)] [string]$Pdf,
    [Parameter(Mandatory)] [string]$Notebooks
)

$ErrorActionPreference = 'Stop'
$BinDir = (Resolve-Path -LiteralPath $BinDir).Path
$RecoveryBinDir = (Resolve-Path -LiteralPath $RecoveryBinDir).Path
$DataDir = (Resolve-Path -LiteralPath $DataDir).Path
$marker = Join-Path $DataDir 'jobs\recovery-test.ready'
if (Test-Path -LiteralPath $marker) { throw 'Se requiere un estado de pruebas sin marcador anterior' }
$ctl = Join-Path $BinDir 'craftctl.exe'
$process = $null

function Invoke-Craft([string[]]$Arguments) {
    $json = & $ctl --data-dir $DataDir @Arguments
    if ($LASTEXITCODE -ne 0) { throw "craftctl falló: $Arguments" }
    return ($json | Out-String | ConvertFrom-Json)
}

function Start-Engine([string]$Directory, [bool]$Pause) {
    $parameters = @{
        FilePath = (Join-Path $Directory 'craft-server.exe')
        ArgumentList = ('--data-dir "' + $DataDir + '"')
        WindowStyle = 'Hidden'
        PassThru = $true
        RedirectStandardError = (Join-Path $DataDir "verify-recovery-$Pause.log")
    }
    $oldPause = $env:ARTCRAFT_TEST_PAUSE_AFTER_FIRST
    try {
        if ($Pause) { $env:ARTCRAFT_TEST_PAUSE_AFTER_FIRST = '1' }
        else { Remove-Item Env:ARTCRAFT_TEST_PAUSE_AFTER_FIRST -ErrorAction SilentlyContinue }
        $script:process = Start-Process @parameters
    } finally {
        $env:ARTCRAFT_TEST_PAUSE_AFTER_FIRST = $oldPause
    }
    for ($attempt=0; $attempt -lt 150; $attempt++) {
        if ($script:process.HasExited) { throw (Get-Content $parameters.RedirectStandardError -Raw) }
        if (Test-Path (Join-Path $DataDir 'ipc.token')) {
            & $ctl --data-dir $DataDir status 2>$null | Out-Null
            if ($LASTEXITCODE -eq 0) { return }
        }
        Start-Sleep -Milliseconds 100
    }
    throw 'El motor no arrancó'
}

function Wait-Job([string]$Id, [string]$ExpectedState = 'completed') {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt 420) {
        $job = Invoke-Craft @('jobs', 'show', $Id)
        if ($job.state -eq $ExpectedState) { return $job }
        if ($job.state -in @('completed','failed','cancelled')) {
            throw "Resultado inesperado $($job.state) en $Id. $($job.error)"
        }
        Start-Sleep -Milliseconds 400
    }
    throw "El trabajo $Id agotó el plazo de la prueba"
}

function Stop-Engine {
    if ($script:process -and !$script:process.HasExited) {
        $script:process.Kill()
        if (!$script:process.WaitForExit(10000)) { throw 'El proceso no se detuvo' }
    }
}

function Check-Report($Job) {
    if ($Job.artifacts.Count -ne 2 -or $Job.artifacts[0].app -ne 'wordcraft' -or $Job.artifacts[1].app -ne 'pdfcraft') {
        throw 'El trabajo no confirmó los dos pasos esperados'
    }
    $report = Get-Content -LiteralPath $Job.artifacts[1].path -Raw | ConvertFrom-Json
    if ($report.pages -lt 1) { throw 'El PDF generado no contiene páginas' }
    return $report.pages
}

try {
    Start-Engine $BinDir $false
    $jobs = @(Invoke-Craft @('jobs', 'submit', 'word-pdf-report', $Docx))
    $normal = Wait-Job $jobs[0].id
    $pages = Check-Report $normal
    Write-Output "Flujo normal $($normal.id): $pages páginas, $($normal.attempts) intentos"
    foreach ($case in @(
        @{ Flow = 'grid-csv-to-xlsx'; Input = $Csv; App = 'gridcraft' },
        @{ Flow = 'deck-inspect'; Input = $Pptx; App = 'deckcraft' },
        @{ Flow = 'note-tree'; Input = $Notebooks; App = 'notecraft' }
    )) {
        $result = @(Invoke-Craft @('jobs', 'submit', $case.Flow, $case.Input))
        $done = Wait-Job $result[0].id
        if ($done.artifacts.Count -ne 1 -or $done.artifacts[0].app -ne $case.App -or $done.artifacts[0].bytes -lt 1) {
            throw "Artefacto inválido de $($case.App)"
        }
        Write-Output "$($case.App) $($done.artifacts[0].version): $($done.artifacts[0].bytes) bytes"
    }
    $batch = @(Invoke-Craft @('jobs', 'submit', 'pdf-inspect', $Pdf, $normal.artifacts[0].path))
    if ($batch.Count -ne 2) { throw 'No se registraron los dos elementos del lote' }
    foreach ($job in $batch) {
        $done = Wait-Job $job.id
        if ($done.artifacts[0].app -ne 'pdfcraft') { throw 'No se ejecutó PdfCraft' }
    }
    Write-Output 'Lote PdfCraft: dos trabajos completados.'
    Stop-Engine

    Start-Engine $RecoveryBinDir $true
    $toRecover = @(Invoke-Craft @('jobs', 'submit', 'word-pdf-report', $Docx))[0]
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while (!(Test-Path -LiteralPath $marker) -and $watch.Elapsed.TotalSeconds -lt 420) {
        $current = Invoke-Craft @('jobs', 'show', $toRecover.id)
        if ($current.state -eq 'failed') { throw $current.error }
        Start-Sleep -Milliseconds 400
    }
    if (!(Test-Path -LiteralPath $marker)) { throw 'No se alcanzó el punto de interrupción' }
    $before = Invoke-Craft @('jobs', 'show', $toRecover.id)
    if ($before.state -ne 'running' -or $before.artifacts.Count -ne 1 -or $before.attempts -ne 1) {
        throw 'El estado antes de terminar el proceso es incorrecto'
    }
    $first = $before.artifacts[0]
    $firstHash = (Get-FileHash -LiteralPath $first.path).Hash
    $interrupt = @(Invoke-Craft @('jobs', 'submit', 'pdf-inspect', $Pdf))[0]
    $cancelled = Invoke-Craft @('jobs', 'cancel', $interrupt.id)
    if ($cancelled.state -ne 'cancelled' -or $cancelled.attempts -ne 0) {
        throw 'No se canceló el trabajo antes de empezar'
    }
    Stop-Engine

    Start-Engine $BinDir $false
    $after = Wait-Job $before.id
    $pages = Check-Report $after
    if ($after.recoveries -ne 1 -or $after.attempts -ne 2 -or $after.artifacts[0].path -ne $first.path -or
        (Get-FileHash -LiteralPath $first.path).Hash -ne $firstHash -or
        $after.artifacts[0].attempt -ne 1 -or $after.artifacts[1].attempt -ne 2) {
        throw 'El reinicio repitió o modificó el paso confirmado'
    }
    Write-Output "Recuperación $($after.id): $pages páginas, $($after.recoveries) recuperación, $($after.attempts) intentos, PDF original conservado."
    $cancelled = Invoke-Craft @('jobs', 'show', $interrupt.id)
    if ($cancelled.state -ne 'cancelled' -or $cancelled.attempts -ne 0) {
        throw 'La cancelación no persistió tras reiniciar'
    }
    $null = Invoke-Craft @('jobs', 'retry', $interrupt.id)
    $retried = Wait-Job $interrupt.id
    if ($retried.attempts -ne 1 -or $retried.artifacts.Count -ne 1) {
        throw 'El trabajo cancelado no se pudo reintentar'
    }
    Write-Output 'Cancelación en cola, persistencia y reintento verificados.'
} finally {
    Stop-Engine
}

