# ArtCraft Server 0.10.0 RC1 para Windows x64

Esta candidata de evaluación usa la versión MSI `0.10.0`. El sufijo `rc.1` identifica el archivo entregado. Usa un perfil de prueba de Windows x64 con Microsoft Edge WebView2 Runtime. Windows Installer instala el servidor y registra el arranque del motor al iniciar sesión para esa cuenta. La candidata distribuida localmente carece de firma y de canal automático configurado. Respeta la política de ejecución del equipo.

## Instalación

1. Compara el resultado de `Get-FileHash -Algorithm SHA256 .\ArtCraftServer-0.10.0-rc.1-x64-local.msi` con el informe de validación.
2. Abre el MSI en el perfil de prueba. También puedes conservar un registro detallado con `msiexec.exe /i "ArtCraftServer-0.10.0-rc.1-x64-local.msi" /L*v "instalacion.log"`.
3. Abre **ArtCraft Server** desde Inicio. En **Aplicaciones**, instala una versión del catálogo y comprueba que puedes abrirla. En **Trabajos**, consulta el estado de una operación enviada.

En PowerShell, con las rutas predeterminadas del instalador:

```powershell
$bin = Join-Path $env:LOCALAPPDATA 'Programs\ArtCraft Server'
$ctl = Join-Path $bin 'craftctl.exe'
& $ctl status
& $ctl list
& $ctl install wordcraft --version 0.21.0
& $ctl open wordcraft
```

El directorio de datos predeterminado es `%LOCALAPPDATA%\ArtCraftServer`. Si seleccionaste otra ubicación o usas un almacén de ensayo, pasa `--data-dir '<ruta>'` antes del subcomando de `craftctl`.

## Actualización manual

1. Haz una copia verificada del almacén como se describe abajo. Conserva la misma cuenta de Windows y el mismo directorio de datos.
2. Ejecuta el MSI 0.10.0 sobre la instalación 0.9.0. Windows Installer sustituye la versión anterior y reinicia el motor. Si se interrumpió un trabajo, abre **Trabajos** para comprobar su estado y los resultados ya confirmados.
3. Comprueba la versión con `craftctl status`, el inventario con `craftctl list` y la cola con `craftctl jobs list`. Si se instaló en otra ruta, usa el ejecutable registrado para esa instalación.

Para actualizar una aplicación administrada usa, por ejemplo, `craftctl update wordcraft --version 0.21.0`. Consulta las versiones retenidas con `craftctl history wordcraft` y activa una anterior con `craftctl rollback wordcraft --version 0.20.1` si aparece en el historial. Los trabajos conservan el ejecutable fijado cuando se encolaron. Si una comprobación de huella falla, verifica o instala la aplicación desde su paquete oficial antes de enviar un trabajo nuevo.

## Copia de seguridad y recuperación

En **Diagnóstico**, pulsa **Detener motor**, crea una copia y verifícala. Guarda el ZIP en una ubicación de confianza fuera del almacén. El ZIP contiene los archivos administrados y los documentos de los trabajos en formato sin cifrar. Los documentos externos y las credenciales configuradas por entorno se llevan por separado.

```powershell
$backup = 'D:\copias\artcraft-server.zip'
& $ctl stop
& $ctl backup create $backup
& $ctl backup verify $backup
```

Para restaurar, usa la cuenta y la ruta originales del almacén. Detén el motor si está activo, verifica el ZIP, confirma la restauración y arranca el motor desde el panel.

```powershell
& $ctl backup verify $backup
& $ctl backup restore $backup --confirm
& (Join-Path $bin 'artcraft-maintenance.exe') start
& $ctl status
& $ctl list
& $ctl jobs list
& $ctl diagnostics --out 'D:\copias\artcraft-diagnostico.json'
```

Revisa el inventario y los estados de los trabajos. Si la restauración reemplaza un almacén existente, informa la ruta donde conservó el anterior. Una restauración recupera datos y configuración. La versión del servidor se identifica por el MSI instalado. Windows Installer puede bloquear una instalación de versión inferior sobre una superior.

## Regresión reproducible

El workflow **Regresión de Windows x64** ejecuta formato, Clippy, pruebas Rust, compilación y una prueba MSI de arranque, copia, restauración y desinstalación. Después comprueba la actualización real desde el commit fijado de 0.9.0, la recuperación de una cola con trabajos y los cinco flujos sin interfaz gráfica. Una ejecución manual admite otro SHA completo de 0.9.0 del mismo repositorio. La regresión descarga y verifica los paquetes oficiales del catálogo. Los identificadores de ensayo aíslan la instalación de la familia normal.

Para probar también las ventanas de las cinco aplicaciones, ejecuta localmente `scripts/verify-windows-release.ps1` con ambos MSI aislados, el motor anterior compilado con `recovery-test`, los paquetes y `scripts/fixtures`. Omite `-HeadlessOnly` en una sesión de escritorio. Consulta `README.md` en las fuentes para los parámetros, incluidos `-Smoke` y el uso de copias verificadas de un ensayo anterior.

La firma, la publicación y la prueba del canal automático de producción quedan pendientes.
