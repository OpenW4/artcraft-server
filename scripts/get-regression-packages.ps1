param([Parameter(Mandatory)] [string]$OutputDir)

$ErrorActionPreference = 'Stop'
$OutputDir = (New-Item -ItemType Directory -Path $OutputDir -Force).FullName
$catalog = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot '../paquetes-x64.json') | ConvertFrom-Json
foreach ($release in $catalog) {
    # Compatible ZIPs are pinned locally and are not upstream release assets.
    if ($release.version -match '^\d+\.\d+\.\d+\+local\.[1-9]\d*$') { continue }
    if ($release.owner -notmatch '^[A-Za-z0-9-]+$' -or
        $release.app -notmatch '^[a-z]+craft$' -or
        $release.version -notmatch '^\d+\.\d+\.\d+$' -or
        $release.sha256 -notmatch '^[a-f0-9]{64}$') {
        throw 'Entrada de catálogo no válida'
    }
    $name = "$($release.app)-$($release.version)-windows-x64-portable.zip"
    $target = Join-Path $OutputDir $name
    if ((Test-Path -LiteralPath $target) -and (Get-FileHash -LiteralPath $target).Hash -eq $release.sha256) { continue }
    $partial = "$target.part"
    $url = "https://github.com/$($release.owner)/$($release.app)/releases/download/v$($release.version)/$name"
    try {
        & curl.exe --fail --location --silent --show-error --retry 3 --max-time 360 --proto '=https' --proto-redir '=https' --output $partial $url
        if ($LASTEXITCODE -or (Get-FileHash -LiteralPath $partial).Hash -ne $release.sha256) {
            throw "No se pudo obtener el ZIP verificado $name"
        }
        Move-Item -LiteralPath $partial -Destination $target -Force
        Write-Output "Verificado $name"
    } finally {
        if (Test-Path -LiteralPath $partial) { Remove-Item -LiteralPath $partial }
    }
}
