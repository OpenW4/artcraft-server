param(
    [Parameter(Mandatory)] [string]$Source,
    [Parameter(Mandatory)] [string]$BinDir,
    [string]$RecoveryBinDir
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$Source = (Resolve-Path -LiteralPath $Source).Path
$BinDir = (New-Item -ItemType Directory -Path $BinDir -Force).FullName
if ($RecoveryBinDir) {
    $RecoveryBinDir = (New-Item -ItemType Directory -Path $RecoveryBinDir -Force).FullName
    if ($RecoveryBinDir -eq $BinDir) { throw 'Usa carpetas separadas para el motor instrumentado y los binarios normales' }
}
$previousTarget = $env:CARGO_TARGET_DIR
$env:CARGO_TARGET_DIR = Join-Path $Source 'target'
try {
    npm.cmd --prefix (Join-Path $Source 'desktop') ci --no-audit --no-fund
    npm.cmd --prefix (Join-Path $Source 'desktop') run build
    $core = Join-Path $Source 'Cargo.toml'
    cargo build --locked --release --bins --manifest-path $core
    cargo build --locked --release --manifest-path (Join-Path $Source 'desktop/src-tauri/Cargo.toml')
    foreach ($name in 'craft-server','craftctl','artcraft-maintenance','artcraft-desktop') {
        Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR "release/$name.exe") -Destination $BinDir
    }
    if ($RecoveryBinDir) {
        cargo build --locked --release --manifest-path $core --features recovery-test --bin craft-server
        Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR 'release/craft-server.exe') -Destination $RecoveryBinDir
    }
} finally {
    $env:CARGO_TARGET_DIR = $previousTarget
}
