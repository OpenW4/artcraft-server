# Motor y CLI de ArtCraft Server en Linux y macOS

Los paquetes de ensayo contienen `craft-server` y `craftctl`. GitHub Actions los compila de forma nativa y comprueba su instalación en Ubuntu 24.04 x64, macOS 15 Intel y macOS 15 Apple Silicon. La instalación se hace por usuario, mediante extracción de un archivo `.tar.gz`. Estos paquetes cubren el motor, la CLI, el IPC local y la gestión del almacén. La instalación y ejecución de las aplicaciones ArtCraft del catálogo y el panel distribuido siguen reservados a Windows.

## Descargar e instalar

Descarga el artefacto correspondiente desde una ejecución exitosa de **Regresión del motor en Linux y macOS** y extrae el ZIP de GitHub Actions. Desde ese directorio, elige el nombre según tu arquitectura. Los sufijos de esta versión son `linux-x64`, `macos-x64` y `macos-arm64`.

```sh
archive=artcraft-server-0.10.0-linux-x64.tar.gz
shasum -a 256 -c "$archive.sha256"
prefix="$HOME/.local/opt"
mkdir -p "$prefix"
tar -xzf "$archive" -C "$prefix"
bin="$prefix/${archive%.tar.gz}/bin"
"$bin/craft-server" --version
"$bin/craftctl" --version
```

Comprueba que la verificación de SHA-256 termine correctamente antes de extraer el paquete. En Linux también puedes usar `sha256sum -c "$archive.sha256"`. La huella permite comprobar la integridad frente al archivo de suma de la ejecución. La firma, la notarización de macOS y la publicación de producción quedan pendientes.

## Arrancar, consultar y detener

Usa el mismo valor de `--data-dir` en ambos binarios. Mantén el almacén fuera de la carpeta extraída. En una terminal, inicia el motor en primer plano:

```sh
data="$HOME/.local/share/artcraft-server"
"$bin/craft-server" --data-dir "$data"
```

En otra terminal, define las mismas variables `bin` y `data` antes de ejecutar:

```sh
"$bin/craftctl" --data-dir "$data" status
"$bin/craftctl" --data-dir "$data" list
"$bin/craftctl" --data-dir "$data" jobs list
"$bin/craftctl" --data-dir "$data" stop
```

Para actualizar el motor, detén la versión en ejecución, verifica y extrae el paquete nuevo y arranca sus binarios apuntando al almacén existente. Para desinstalar, detén el motor y retira la carpeta extraída. Conserva el almacén si quieres conservar la configuración y el estado.

## Construir y repetir el ensayo

Desde un checkout en una de las plataformas admitidas, con Rust estable y las herramientas de compilación nativas:

```sh
cargo +stable build --locked --release --bin craft-server --bin craftctl
bash scripts/package-unix.sh target/release dist-unix
```

El workflow verifica la suma, extrae el paquete en un prefijo nuevo y ejecuta el ensayo contra esos binarios instalados. Comprueba arranque y parada, inventario, cola, configuración, diagnóstico, copia y restauración. Los artefactos de CI contienen el archivo y su suma SHA-256.
