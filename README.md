# ArtCraft Server · 0.10.8

La [publicación de ensayo](https://github.com/OpenW4/artcraft-server/releases) ofrece instaladores para probar la instalación. Windows x64 incluye el panel, el motor y la CLI. Los paquetes de Linux y macOS incluyen el motor y la CLI.

En Windows, **Aplicaciones → Actualizar** muestra la transferencia, la verificación y la preparación. Si el editor está abierto, la actualización queda pendiente y se activa cuando termina el proceso de la versión anterior. Los editores compatibles con sufijo `+local` requieren el ZIP verificado de esa revisión. Para ensayar una instalación inicial con una versión oficial concreta, utiliza `craftctl install <app> --version <versión>` con una entrada del archivo `paquetes-x64.json`.

Consulta la [guía de firma y notarización de ensayo](docs/firma-ensayo.md) para reproducir la fase 19.

La regresión de GitHub Actions incluye firma Authenticode con un certificado efímero y actualización por un canal local de ensayo en Windows x64. Comprueba que se conserven el inventario, la cola y la configuración. En Ubuntu 24.04 x64 y macOS 15 Intel verifica la compilación del motor y la CLI, el IPC local, la persistencia y la restauración. En esas plataformas las pruebas usan `--data-dir` para indicar el almacén. El instalador MSI, el panel distribuido y la ejecución de aplicaciones ArtCraft se validan en Windows.

Consulta la [guía de paquetes](docs/paquetes-unix.md) para instalar el motor y la CLI en Linux x64, macOS Intel y macOS Apple Silicon a partir de los artefactos de GitHub Actions.

La [guía de instaladores nativos](docs/instaladores-nativos.md) cubre la construcción y la instalación, actualización y desinstalación de los paquetes `.deb` y `.pkg`.

## Preparación del lanzamiento

El workflow **Preparar instaladores de lanzamiento** compila el MSI de Windows x64, el `.deb` de Linux x64 y los `.pkg` de macOS Intel y Apple Silicon en sus ejecutores nativos. Usa la versión de `Cargo.toml` y, para el `.deb` y los `.pkg`, la revisión de paquete indicada en `package_revision` (por defecto, 2).

En GitHub Actions, selecciona **Preparar instaladores de lanzamiento → Run workflow** y elige la rama. Desde la CLI, puedes indicar una rama o una etiqueta existente con `gh workflow run prepare-release.yml --ref main -f package_revision=2`. Al finalizar, descarga el artefacto **instaladores-de-lanzamiento**, que contiene los cuatro instaladores, sus sumas individuales y `SHA256SUMS`. Desde la carpeta extraída, verifica todos los archivos con `shasum -a 256 -c SHA256SUMS` o `sha256sum -c SHA256SUMS`. Este workflow genera artefactos de ensayo. La firma, la notarización y la publicación quedan pendientes.

Motor y cliente de terminal para Windows x64. Instalación por usuario con paquetes ZIP y MSI administrados de WordCraft, GridCraft, DeckCraft, PdfCraft y NoteCraft. Funciona con cuenta estándar y reserva el directorio de datos para paquetes administrados.

## Uso

En una terminal, inicia el motor:

```powershell
.\craft-server.exe
```

En otra terminal:

```powershell
.\craftctl.exe status
.\craftctl.exe list
.\craftctl.exe install wordcraft
.\craftctl.exe install notecraft --version 0.0.34 --from-dir 'C:\ruta\a\paquetes'
```

Desde el código fuente usa los binarios en target\release tras compilar con el toolchain MSVC y las herramientas de compilación de Visual Studio:

```powershell
cargo +stable-x86_64-pc-windows-msvc build --release --locked
```

Motor y cliente usan %LOCALAPPDATA%\ArtCraftServer. Puedes pasar --data-dir a ambos para usar una carpeta privada de trabajo. El IPC usa una canalización local de Windows restringida al SID de la cuenta y un token de sesión. El motor está diseñado para ejecutarse con la cuenta que administra los paquetes.

## Inventario e instalación

- list devuelve JSON con las cinco versiones de catálogo, versión y rutas administradas, presencia de archivos y ejecutables externos detectados. Busca en PATH y ubicaciones convencionales, sin arrancar ejecutables externos ni inferir sus versiones.
- install descarga el paquete fijado vía HTTPS o acepta el mismo activo desde --from-dir. Comprueba SHA-256 antes de extraer, valida los ejecutables y verifica que la CLI anuncie la versión esperada antes de activar la instalación en SQLite.
- Las versiones viven en directorios independientes. Una segunda instalación sana reutiliza la instalación activa. --force prepara otra copia y cambia el puntero solo si supera la verificación. Las copias antiguas quedan disponibles en disco.
- Se admiten los ZIP y MSI x64 del catálogo, incluido NoteCraft de AlienTechSoftware. Las solicitudes de administración se atienden en serie. El trabajador de la cola sigue siendo independiente.

Los módulos engine, store, packages, discovery e ipc separan casos de uso, persistencia, instalación, detección y transporte. Las fronteras de inventario y paquetes se expresan como traits pequeños. El catálogo integrado es la fuente revisable de las versiones admitidas.

## Verificación

```powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
.\scripts\verify-windows.ps1 -BinDir .\target\release -PackagesDir 'C:\ruta\a\los-zip' -TestDir 'C:\ruta\a\un-directorio-nuevo'
```

El script utiliza los cinco ZIP del catálogo, inicia un motor aislado y comprueba instalaciones, reintento, rechazo de un ZIP manipulado y persistencia tras reiniciar. Conserva las evidencias en TestDir. Puedes retomar una prueba interrumpida con -Resume y el mismo TestDir.

## Cola y ejecución sin interfaz

Instala primero las aplicaciones que emplea tu flujo. Desde la terminal del cliente:

```powershell
.\craftctl.exe jobs submit word-pdf-report 'C:\documentos\informe.docx'
.\craftctl.exe jobs list
.\craftctl.exe jobs show job-ID
.\craftctl.exe jobs cancel job-ID
.\craftctl.exe jobs retry job-ID
```

jobs submit devuelve un arreglo con los identificadores. Acepta hasta 20 entradas por envío. Cada entrada se convierte en un trabajo independiente. El lote se registra cuando todas sus entradas se han copiado. Los archivos originales se abren para lectura y los resultados se consultan en artifacts mediante jobs show.

| Flujo | Entrada | Artefacto |
| --- | --- | --- |
| word-to-pdf | DOCX | PDF de WordCraft con renderizado estricto |
| grid-csv-to-xlsx | CSV | XLSX de GridCraft |
| deck-inspect | PPTX | Informe JSON de DeckCraft |
| pdf-inspect | PDF | Informe JSON de PdfCraft |
| note-tree | Carpeta local de cuadernos | Árbol de NoteCraft en texto |
| word-pdf-report | DOCX | PDF de WordCraft e informe JSON de PdfCraft |

Un trabajador independiente atiende un trabajo a la vez. El motor conserva una copia de las entradas y las rutas exactas de los binarios administrados en jobs.sqlite3. Registra cada artefacto completado en SQLite después de validar y sincronizar el archivo. Tras cerrar el proceso a la fuerza, vuelve a poner los trabajos interrumpidos en cola y empieza en el primer paso pendiente. Los pasos confirmados siguen apuntando al mismo artefacto. El motor admite reintentos de trabajos fallidos o cancelados y los binarios fijados deben seguir disponibles.

Cada intento usa un directorio privado con un nombre distinto. La CLI se ejecuta con un Job Object de Windows y un plazo de 180 segundos. Una cancelación solicitada durante la ejecución conserva los pasos ya confirmados. Un cierre abrupto puede dejar directorios de intento sin confirmar en disco. El inventario de artefactos los excluye. Las entradas se limitan a 1 GiB por lote, con un máximo de 10 000 elementos y 32 niveles al copiar cuadernos.

### Reproducir el reinicio forzado

Usa una copia aislada del inventario de Windows con las cinco CLI instaladas y un directorio de datos sin pruebas de recuperación previas. Compila una versión normal y copia sus dos EXE a una carpeta. Compila el motor instrumentado en otro directorio de compilación con esta orden y conserva su EXE en otra carpeta.

```powershell
cargo +stable-x86_64-pc-windows-msvc build --release --locked --features recovery-test --bin craft-server --target-dir target/recovery
Get-Help .\scripts\verify-recovery.ps1 -Full
```

El script verify-recovery.ps1 recibe las dos carpetas de binarios, el directorio de datos y los documentos de prueba. Ejecuta los cinco adaptadores, termina el proceso tras confirmar el primer paso del flujo y comprueba los intentos y el SHA-256 del PDF después de reiniciar con el motor normal.

## Panel de escritorio en Windows x64

Descomprime los ejecutables en la misma carpeta y abre artcraft-desktop.exe. Si el motor 0.6.0 ya está activo, el panel se conecta automáticamente. Si actualizas desde una versión anterior, ciérrala antes de abrir el panel. Si está detenido, usa **Iniciar motor**. El motor se inicia como otro proceso. El cierre de la ventana lo deja activo con la misma cola. El panel y la CLI usan el directorio de datos de las fases anteriores. Para aislar un entorno, pasa --data-dir con la misma ruta a los tres ejecutables.

**Trabajos** muestra los 50 registros más recientes y consulta el motor aproximadamente cada 750 ms después de cada respuesta. Desde ahí puedes enviar trabajos, consultar pasos, copiar rutas de resultados, cancelar y reintentar. **Aplicaciones** usa el inventario y el instalador del motor. **Flujos** muestra las operaciones disponibles y **Diagnóstico** muestra el estado de la conexión, la versión, el PID y el directorio de datos.

OpenUI renderiza el resumen mediante un componente registrado con valores del motor. El panel usa React y Tauri con WebView2. Los comandos de escritorio llaman al mismo IPC de craftctl. El asistente usa componentes registrados de OpenUI para mostrar el borrador del modelo y la vista previa validada por el motor.

### Compilar el panel

Instala Node.js, npm, el toolchain Rust MSVC y WebView2 Runtime. Desde la carpeta del proyecto:

```powershell
npm.cmd --prefix desktop ci
npm.cmd --prefix desktop run build
cargo +stable-x86_64-pc-windows-msvc build --release --locked
cargo +stable-x86_64-pc-windows-msvc build --release --locked --manifest-path desktop/src-tauri/Cargo.toml
```

Copia artcraft-desktop.exe desde desktop/src-tauri/target/release junto a craft-server.exe y craftctl.exe de target/release. El ejecutable del panel lleva sus recursos web integrados.

La prueba scripts/verify-desktop.mjs usa un directorio aislado con las instalaciones de la fase 1. Junto al panel y craftctl, coloca el motor compilado con recovery-test únicamente para el ensayo. El script activa el puerto de depuración de WebView2 solo para la prueba local. Una vez abierto el panel, envía dos trabajos, confirma cambios en vivo, cierra la ventana mediante una solicitud de cierre normal de Windows y verifica la finalización con el mismo motor.

```powershell
node scripts/verify-desktop.mjs C:\prueba\bin C:\prueba\datos C:\prueba\informe.docx C:\prueba\panel.png
```

## Asistente y MCP

En la pestaña **Asistente**, autoriza una carpeta de lectura. El permiso es opcional y comienza deshabilitado. También puedes administrarlo desde la terminal con craftctl.

```powershell
.\craftctl.exe automation allow 'C:\documentos\autorizados'
.\craftctl.exe automation scope
.\craftctl.exe automation revoke
```

Configura las variables antes de abrir el panel. El proveedor debe implementar Chat Completions y la respuesta estructurada json_schema. Con un servicio local en el puerto indicado:

```powershell
$env:ARTCRAFT_AI_BASE_URL = 'http://127.0.0.1:8080/v1'
$env:ARTCRAFT_AI_MODEL = 'modelo-configurado'
.\artcraft-desktop.exe
```

Para un proveedor externo usa una URL HTTPS y, si requiere autenticación, configura ARTCRAFT_AI_API_KEY en el entorno de la sesión. Solo se envía al proveedor el mensaje escrito. La ruta elegida, el DOCX y los resultados se procesan localmente. El ZIP no incorpora un modelo.

1. Escribe una solicitud de conversión de DOCX a PDF con inspección de páginas y pulsa **Preparar borrador**.
2. Elige el DOCX autorizado y pulsa **Previsualizar**. El motor verifica la ruta real del archivo, copia la entrada y fija las versiones de WordCraft y PdfCraft. La vista muestra los artefactos previstos y el destino.
3. Pulsa **Confirmar y ejecutar**. La vista previa caduca a los diez minutos, se consume una vez y se invalida al cambiar o revocar la carpeta. El motor guarda las salidas en su directorio de trabajos. Los trabajos ya enviados siguen el comportamiento normal de la cola.

Esta fase expone un flujo asistido de un DOCX por vista previa. Los demás flujos siguen disponibles desde Trabajos y craftctl. El modelo produce un borrador tipado. Los permisos, la confirmación y la ejecución los controla el motor.

### Registrar el servidor MCP

Con el motor local activo, configura el cliente MCP para iniciar craft-server.exe con el argumento mcp. Si usas un directorio de datos personalizado, agrega --data-dir y la misma ruta. Ejemplo para clientes que aceptan mcpServers:

```json
{
  "mcpServers": {
    "artcraft": {
      "command": "C:\\ArtCraftServer\\craft-server.exe",
      "args": ["mcp"]
    }
  }
}
```

Las herramientas son automation_scope, preview_word_pdf, execute_preview y automation_job. El cliente MCP debe obtener la confirmación del usuario antes de llamar execute_preview con confirm=true. El puente utiliza el mismo permiso de lectura y el mismo control de uso único del panel. El protocolo se negocia por stdio. Los cambios de permisos y las operaciones administrativas se realizan mediante el panel o la CLI.

La prueba scripts/verify-assistant.mjs valida el proveedor configurado, la vista web real y MCP. Usa un directorio de datos de prueba con una copia del inventario, un DOCX dentro de una carpeta autorizable y otro fuera de ella.

```powershell
node scripts/verify-assistant.mjs C:\prueba\bin C:\prueba\datos C:\prueba\autorizado C:\prueba\autorizado\informe.docx C:\prueba\externo.docx C:\prueba\asistente.png
```

## Actualización y reversión verificadas

El catálogo fija dos versiones de cada aplicación con SHA-256 por formato. Desde **Aplicaciones** puedes elegir ZIP o MSI, actualizar y volver a una versión anterior retenida. La terminal permite además elegir una versión concreta y consultar las activaciones previas.

```powershell
.\craftctl.exe install wordcraft --version 0.20.1 --format msi
.\craftctl.exe update wordcraft --format zip
.\craftctl.exe history wordcraft
.\craftctl.exe rollback wordcraft --version 0.20.1
```

- El motor verifica el SHA-256 del paquete antes de extraer el ZIP o crear una imagen administrativa MSI mediante Windows Installer. El modo MSI prepara un directorio privado del servidor con msiexec /a. La gestión usa ese directorio y evita registrar un producto con msiexec /i. [Instalación administrativa de Windows Installer](https://learn.microsoft.com/en-us/windows/win32/msi/administrative-installation)
- La versión candidata se prepara en una ruta nueva. Se comprueba el arranque de la CLI y se guardan los SHA-256 del ejecutable gráfico y de la CLI antes de cambiar la versión activa en SQLite. La reversión comprueba el recibo, los ejecutables y la versión antes de activar una copia anterior. Las copias migradas desde fases anteriores disponen del SHA-256 de su paquete y pasan la prueba de versión. Los hashes de ambos ejecutables se guardan en las nuevas instalaciones.
- Cada trabajo guarda las rutas exactas de sus ejecutables cuando se encola. Cambiar la versión activa afecta a los trabajos nuevos. El motor conserva las copias antiguas en disco para los trabajos pendientes y las reversiones.
- El catálogo cambia al publicar un conjunto de versiones verificado. update activa la versión más reciente que figura en él. Los paquetes también se pueden suministrar con --from-dir.

Los MSI x64 y los ZIP de las versiones se referencian en paquetes-x64.json. El ensayo scripts/verify-updates.ps1 requiere esos paquetes y un DOCX de prueba. Para la pausa de prueba, compila una copia del motor mediante la característica recovery-test en un directorio aparte. El motor de distribución usa la compilación normal.

```powershell
.\scripts\verify-updates.ps1 -BinDir .\target\release -RecoveryBinDir .\target\recovery\release -PackagesDir 'C:\prueba\paquetes' -Docx 'C:\prueba\informe.docx' -TestDir 'C:\prueba\estado-nuevo'
```

## Instalador MSI de ArtCraft Server

Abre ArtCraftServer-0.6.0-x64.msi para instalar el panel, craft-server, craftctl y el lanzador de mantenimiento para tu cuenta de Windows. Windows agrega el acceso directo al menú Inicio. El motor se inicia en segundo plano al terminar la instalación y se registra para iniciar en las siguientes sesiones de la cuenta.

El MSI instala los ejecutables en %LOCALAPPDATA%\Programs\ArtCraft Server y conserva los datos en %LOCALAPPDATA%\ArtCraftServer de forma predeterminada. La detección de WebView2 Evergreen se realiza al instalar y el MSI no incorpora ese prerrequisito. [Distribución y descarga de WebView2](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution)

Para actualizar, abre el MSI de la versión nueva con la misma cuenta. Windows Installer reutiliza la ubicación anterior. El lanzador cierra el panel instalado, detiene el motor correspondiente y vuelve a iniciarlo con los ejecutables nuevos. La cola retoma los trabajos interrumpidos desde el último resultado confirmado. La desinstalación retira los ejecutables, el acceso directo y la entrada de inicio. Conserva el directorio de datos con el inventario, los trabajos, los permisos y los paquetes administrados.

Para un despliegue silencioso puedes usar las propiedades INSTALLFOLDER y ARTCRAFTDATADIR en la primera instalación. Emplea rutas absolutas. Las siguientes versiones usan las rutas registradas para la misma cuenta. El argumento --data-dir de las herramientas sigue permitiendo seleccionar otro entorno al ejecutarlas manualmente.

Si vienes de una distribución portátil, cierra su panel y detén su motor antes de instalar el MSI. Indica ARTCRAFTDATADIR en la primera instalación si el motor portátil guardaba sus datos en una carpeta personalizada. Conserva las carpetas de los paquetes administrados porque el inventario y los trabajos guardan sus rutas absolutas.

```powershell
msiexec.exe /i 'C:\paquetes\ArtCraftServer-0.6.0-x64.msi' /qn REBOOT=ReallySuppress
```

### Construir y validar el MSI

Compila los ejecutables de Rust y el panel como se indica arriba. Coloca artcraft-desktop.exe, craft-server.exe, craftctl.exe y artcraft-maintenance.exe juntos. El MSI usa la distribución portátil verificada de WiX 3.14.1. [WiX Toolset](https://github.com/wixtoolset/wix3/releases/tag/wix3141rtm)

```powershell
.\installer\build-msi.ps1 -WixDir 'C:\tools\wix' -BinDir 'C:\build\bin' -Output 'C:\build\ArtCraftServer-0.6.0-x64.msi'
```

El guion installer/verify-msi-upgrade.ps1 instala una base de prueba 0.5.0 con el código de producto E1119A46-C44C-44E7-9C49-5800430850F1. Usa el motor de prueba de la fase 5 compilado con recovery-test, los demás binarios de la fase 5 y el lanzador de mantenimiento actual. El guion requiere que la cuenta de Windows esté libre de una instalación MSI de ArtCraft Server. Usa un inventario aislado con las cinco aplicaciones, un DOCX y un PDF de prueba. Instala el MSI 0.6.0 encima de la base y desinstala el producto al terminar. Los datos del ensayo se conservan en el directorio que indiques.

## Firmar, publicar y actualizar el servidor

La fase 7 añade **Abrir** en Aplicaciones y el comando `craftctl open <app>`. El motor resuelve la versión gráfica activa del inventario administrado. El panel o la CLI abren ese ejecutable en la sesión interactiva del usuario. Las versiones activas y los ejecutables ya fijados a trabajos pendientes siguen sujetos a las reglas del inventario.

El flujo **Publicar MSI de Windows x64** se ejecuta al subir una etiqueta de la forma `v0.7.0`. También se puede lanzar manualmente sobre esa etiqueta. El trabajo de firma y publicación usa el entorno GitHub `release`. Configura la variable de repositorio `ARTCRAFT_SIGNER_PIN` con el SHA-256 del certificado y los secretos del entorno `SIGNING_PFX_BASE64` y `SIGNING_PFX_PASSWORD`. La compilación y la firma se ejecutan en trabajos separados. El canal estable necesita descargas públicas sin token. Para una clave no exportable, instala el proveedor y el certificado de firma en un ejecutor autorizado y llama a `installer/release-msi.ps1` con su thumbprint. El guion comprueba los códigos de retorno, firma los cuatro ejecutables y el MSI con SHA-256 y sello de tiempo RFC 3161, verifica las firmas y genera el manifiesto y la suma SHA-256 finales. El flujo sube los tres artefactos a un borrador antes de marcarlo como la publicación estable. [SignTool](https://learn.microsoft.com/en-us/windows/win32/seccrypto/signtool) · [Publicaciones de GitHub](https://docs.github.com/en/repositories/releasing-projects-on-github/managing-releases-in-a-repository)

El MSI generado por ese flujo incorpora la URL HTTPS del canal estable y el SHA-256 del certificado de firma. Para rotar certificados, incluye la huella SHA-256 nueva en `ARTCRAFT_ADDITIONAL_SIGNER_PINS` y distribuye primero una versión firmada con la clave anterior. Habilita ambas huellas durante la transición si van a coexistir firmas antiguas y nuevas.

El motor instalado por MSI consulta el canal un minuto después del inicio y vuelve a intentarlo cada seis horas. Solo aplica versiones posteriores. Valida el tamaño, el SHA-256, la confianza de Windows Authenticode, el certificado autorizado, la versión interna, el UpgradeCode y la arquitectura antes de invocar Windows Installer en modo silencioso. El MSI conserva los datos y los permisos y reinicia el motor. Un error se registra en `msi-maintenance.log`; la sesión de Windows Installer queda en `server-updates\msi-update.log`. El archivo vacío `disable-server-updates` en el directorio de datos pausa las comprobaciones y se puede retirar para reanudarlas.

El MSI 0.6.0 requiere una primera actualización manual a un MSI 0.7.x generado con el canal y el certificado de producción. Una compilación local sin esos valores conserva las funciones de administración y no programa comprobaciones de red.

### Ensayo de actualización automática

Conserva dos versiones crecientes en MSI de la misma familia. Compila la base con las características `recovery-test,update-test`, `ARTCRAFT_UPDATE_FEED=http://127.0.0.1:47853/latest-x64.json` y `ARTCRAFT_UPDATE_SIGNERS` con la huella SHA-256 del certificado temporal. Genera la versión candidata normal, guarda una copia sin firma y firma otra con el certificado de ensayo que Windows debe reconocer en ese perfil de prueba. Ejecuta `installer/verify-msi-upgrade.ps1` con ambas versiones, `-UnsignedMsi`, los documentos de prueba, el inventario y un directorio vacío. Usa `-Csv`, `-Deck` y `-Notes` para verificar que cada aplicación abra una ventana y genere un resultado con un flujo real. El actualizador descarga desde un servidor local de prueba antes de aplicar el MSI candidato. Las compilaciones de distribución omiten ambas características de ensayo.

## Copias de seguridad y diagnóstico

En **Diagnóstico**, detén el motor, elige **Crear copia** y guarda el ZIP fuera del directorio de datos. Para restaurar, elige y verifica el ZIP y pulsa **Confirmar restauración**. Inicia el motor después para que la cola recupere los trabajos desde el último paso confirmado.

```powershell
.\craftctl.exe stop
.\craftctl.exe backup create 'D:\copias\ArtCraft-Server.zip'
.\craftctl.exe backup verify 'D:\copias\ArtCraft-Server.zip'
.\craftctl.exe backup restore 'D:\copias\ArtCraft-Server.zip' --confirm
.\craftctl.exe diagnostics --out 'D:\copias\diagnostico.json'
```

La copia guarda las bases SQLite, las versiones y archivos administrados en el almacén, las entradas y salidas de los trabajos, el permiso de lectura de automatización y la pausa de actualizaciones. Se usa la API de copias de SQLite para conservar su estado confirmado, incluso si la cola usaba WAL. El ZIP transporta documentos y binarios sin cifrado. Conserva las copias en una ubicación de confianza. El permiso de lectura conserva su ruta, y los documentos externos y las credenciales entregadas mediante variables de entorno se respaldan por separado. [API de copia de SQLite](https://www.sqlite.org/backup.html)

La restauración usa el directorio original para que sigan funcionando las rutas absolutas de las versiones fijadas y los artefactos. Antes de activar el estado restaurado, comprueba los SHA-256 de los archivos y la integridad de las bases SQLite. Los hash detectan daños en el ZIP. Restaura archivos de copia de origen conocido. Si existía un almacén, queda conservado junto al directorio original y se informa de su ruta.

El diagnóstico recoge la conexión, arquitectura, integridad de las bases, disponibilidad de ejecutables y recuentos de trabajos. Su JSON omite rutas, tokens, nombres de documentos y logs. El panel exporta el mismo informe que la CLI.

El guion `scripts/verify-backup.ps1` reproduce la validación x64 con paquetes oficiales, un DOCX y un PDF de prueba. Usa una compilación separada con la característica `recovery-test` para detener el flujo WordCraft → PdfCraft después del primer resultado confirmado.

El parámetro `-SeedDir` permite usar el inventario de una instalación de ensayo anterior. El guion prepara los ejecutables de ese inventario dentro de su carpeta de prueba y ajusta allí las rutas. La opción `-Packages` realiza una instalación nueva desde paquetes oficiales.

## Seguridad en Windows

ArtCraft Server comprueba el SHA-256 del paquete al instalarlo y conserva la huella de cada ejecutable. Al abrir una aplicación verifica el ejecutable gráfico activo del inventario y su huella. Para la cola fija la huella de la CLI al encolar y la comprueba justo antes de ejecutarla. Las rutas se limitan al directorio de paquetes de la aplicación y versión correspondiente. Windows mantiene el archivo verificado abierto sin permitir escrituras ni sustituciones durante el arranque. Las aplicaciones y adaptadores no reciben las variables de credenciales del asistente o de GitHub. [Apertura de archivos y modos de uso compartido en Windows](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew)

Los trabajos existentes recuperan la huella del recibo de su binario exacto. Si una instalación antigua carece de huellas, reinstala la versión desde el paquete oficial con `craftctl install <app> --version <versión> --force`. Un trabajo antiguo cuya ruta fijada carece de un recibo verificable debe enviarse de nuevo después de instalar un paquete verificado. Los hashes se apoyan en el catálogo y en el inventario de la cuenta que ejecuta el motor.

El IPC sigue limitado a la cuenta de Windows. El motor da cinco segundos a cada solicitud para completar su trama y comprueba el tamaño del token antes de conectarse. El canal de actualizaciones solo acepta el archivo MSI de la versión declarada en una publicación del repositorio configurado. Mantiene las comprobaciones de SHA-256, Authenticode, certificado autorizado, identidad MSI y versión. [Seguridad de canalizaciones con nombre en Windows](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights)

`scripts/verify-windows-release.ps1` prueba la instalación local y actualización del MSI sin publicar artefactos. Con `-Packages` usa archivos ZIP oficiales. Con `-SeedDir` reutiliza las instalaciones de un ensayo anterior, vuelve a verificar las versiones retenidas y usa una descarga local cuando el ZIP original está disponible. El motor de recuperación 0.8.0 se compila con `recovery-test` para dejar un flujo pendiente durante la actualización a 0.9.0.

Si el perfil ya tiene ArtCraft Server, `installer/build-validation-msi.ps1` crea dos MSI de ensayo con otra familia de actualización, otros GUID de componente, otra entrada de inicio y rutas de registro separadas. Usa `verify-windows-release.ps1 -IsolatedFamily` con esos paquetes. El MSI local de entrega conserva la familia de actualización normal.

El guion usa PdfCraft 0.23.1 como base de la transición de aplicaciones. Para aislar la recuperación del servidor cuando solo está disponible una copia verificada de PdfCraft 0.23.2, indica `-PdfBaseline 0.23.2`. En ese ensayo se revalida PdfCraft durante el recorrido de aplicaciones.

## Candidata y regresión en Windows x64

La [guía de operación](Guia-ArtCraft-Server-0.10.0-rc.1.md) cubre la instalación, la actualización manual y la recuperación. El nombre del MSI local lleva `rc.1`. Windows Installer identifica la versión como `0.10.0`.

El workflow `regression-windows.yml` ejecuta las pruebas Rust, construye la candidata sin firma y prueba un MSI en una instalación nueva. También ejecuta la regresión completa desde el commit fijado de 0.9.0, con las cinco aplicaciones y una cola persistente. En una ejecución manual se puede indicar otro SHA completo que contenga la misma versión de base mediante `baseline_commit`. El workflow guarda registros de prueba durante siete días.

En Windows x64 con MSVC, Node 22 y WiX, compila los binarios normales y crea los MSI aislados con un checkout o una copia de las fuentes 0.9.0. Usa directorios nuevos de ensayo:

```powershell
./scripts/build-regression-bin.ps1 -Source . -BinDir C:\qa\rc-bin
./scripts/build-regression-bin.ps1 -Source C:\qa\fase9 -BinDir C:\qa\base-bin -RecoveryBinDir C:\qa\recovery-bin
./installer/build-validation-msi.ps1 -WixDir C:\qa\wix -BaselineBin C:\qa\base-bin -UpgradeBin C:\qa\rc-bin -OutputDir C:\qa\msi -BaselineVersion 0.9.0 -UpgradeVersion 0.10.0
./scripts/get-regression-packages.ps1 -OutputDir C:\qa\packages
./scripts/verify-windows-release.ps1 -IsolatedFamily -BaselineVersion 0.9.0 -UpgradeVersion 0.10.0 `
  -BaselineMsi C:\qa\msi\ArtCraftServer-Prueba-0.9.0-x64.msi -UpgradeMsi C:\qa\msi\ArtCraftServer-Prueba-0.10.0-x64.msi `
  -BaselineRecoveryBin C:\qa\recovery-bin -Packages C:\qa\packages -Fixtures ./scripts/fixtures -TestDir C:\qa\validacion
```

La prueba completa actualiza el MSI, comprueba la reanudación de la cola, instala y actualiza las cinco aplicaciones, restaura un respaldo con los cinco elementos activos y compara un resultado guardado. `-HeadlessOnly` omite la comprobación de ventanas para el ejecutor CI. `-Smoke` verifica la instalación, el IPC, la restauración de un almacén vacío y el diagnóstico. Con `-BaselineMsi` y `-BaselineVersion`, también comprueba la actualización del servidor en ese recorrido rápido.
