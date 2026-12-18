# Instaladores nativos de ArtCraft Server

La regresión en GitHub Actions genera un `.deb` para Ubuntu 24.04 x64 y dos `.pkg` para macOS 15, uno para Intel y otro para Apple Silicon. Cada instalador contiene `craft-server` y `craftctl`. Los paquetes se instalan en la máquina con permisos de administrador. El motor se ejecuta con la cuenta del usuario y usa el almacén indicado por `--data-dir`.

Descarga el artefacto `instalador-` que corresponda a tu plataforma en una ejecución de **Regresión del motor en Linux y macOS**. El ZIP de GitHub Actions contiene el instalador y su archivo `.sha256`. Descomprímelo y verifica la suma desde ese directorio antes de instalar. La validación de Linux se hace en Ubuntu 24.04 x64. La de macOS se hace en macOS 15 Intel y Apple Silicon.

## Linux x64

```sh
archive=artcraft-server_0.10.0-2_amd64.deb
sha256sum -c "$archive.sha256"
sudo apt install "./$archive"
command -v craft-server
craftctl --version
```

Los binarios quedan en `/usr/bin`. Para desinstalar, detén el motor y ejecuta `sudo apt remove artcraft-server`.

## macOS

```sh
# Cambia arm64 por x86_64 para una Mac Intel.
archive=artcraft-server-0.10.0-2-macos-arm64.pkg
shasum -a 256 -c "$archive.sha256"
sudo installer -allowUntrusted -target / -pkg "$archive"
bin=/usr/local/libexec/artcraft-server/bin
"$bin/craftctl" --version
```

La opción `-allowUntrusted` se usa para el instalador de ensayo sin firma tras comprobar su origen y huella. Respeta la política de instalación de tu Mac. Para desinstalar, detén el motor y ejecuta `sudo /usr/local/libexec/artcraft-server/uninstall`. El desinstalador retira los archivos del paquete y su recibo.

## Ejecutar y actualizar

En Linux usa `bin=/usr/bin`. En macOS usa la ruta anterior. Inicia el motor en primer plano:

```sh
data="$HOME/.local/share/artcraft-server"
"$bin/craft-server" --data-dir "$data"
```

En otra terminal, define los mismos valores de `bin` y `data`. Usa `"$bin/craftctl" --data-dir "$data" status` para consultar el motor y `"$bin/craftctl" --data-dir "$data" stop` para detenerlo. Para actualizar, detén el motor, instala una revisión posterior con el mismo gestor y vuelve a iniciarlo con el almacén existente. El almacén queda fuera del paquete y se conserva al desinstalar. El instalador tampoco registra un servicio de arranque.

La prueba de actualización usa las revisiones **1 → 2** de los instaladores de la misma versión del motor, 0.10.0. Revisa el recibo del gestor antes y después, ejecuta el motor y la CLI instalados, y comprueba los SHA-256 del inventario, la cola y la configuración después de desinstalar.

## Construcción nativa

Con Rust estable y las herramientas del sistema correspondientes, ejecuta:

```sh
cargo +stable build --locked --release --bin craft-server --bin craftctl
bash scripts/package-native-unix.sh target/release dist-native 2
```

En Linux se usa `dpkg-deb`. En macOS se usa `pkgbuild`. Los instaladores distribuyen el motor y la CLI. El panel y la administración de las aplicaciones ArtCraft se validan en Windows. La firma, la notarización y la publicación quedan pendientes.
