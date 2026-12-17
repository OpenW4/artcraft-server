# ArtCraft Server 0.10.0 RC1 · Fase 10

La candidata local usa `0.10.0` como versión de los binarios y del MSI. El nombre del archivo incluye `rc.1`. El MSI público de producción, su firma y la publicación en GitHub quedan pendientes.

- MSI local `ArtCraftServer-0.10.0-rc.1-x64-local.msi`, 11 624 448 bytes, plataforma `x64;3082`.
- SHA-256 `A1527A9908005BF9801FC71101D70B0796634642DCADF4543A81CC7C114DC638`.
- Identidad de actualización habitual `{CD55060A-9336-4FE9-AE16-9C2FCA942A45}`. El instalador local figura sin firma.
- Una instalación limpia de dependencias mediante `npm ci` y la compilación de Vite reprodujeron los tres archivos del panel empacados en el MSI.

## Regresión Windows x64

El workflow `regression-windows.yml` usa Windows x64, Rust MSVC, Node 22 y WiX con huella fijada. En cada pull request y cambio a `main` ejecuta formato, Clippy, pruebas Rust y una prueba con Windows Installer. Comprueba el arranque del motor, la política del almacén, la copia, el rechazo de un ZIP inválido, la restauración, el diagnóstico y la desinstalación.

El modo ampliado usa el SHA fijado de 0.9.0. Compila dos MSI aislados, activa las cinco aplicaciones desde el catálogo, comprueba el inventario y la configuración tras actualizar, reanuda un flujo interrumpido y ejecuta un trabajo pendiente. Comprueba el rechazo de binarios alterados, procesa un archivo con cada aplicación y restaura un respaldo con las cinco instalaciones. El ejecutor de CI prueba las CLI. La comprobación de ventanas está disponible en el mismo guion para una sesión local de escritorio.

La fase 11 incorporó el workflow a OpenW4/artcraft-server y fijó una referencia de 0.9.0. La primera regresión completa del repositorio pasó en Windows x64. [Ejecución y registros de GitHub Actions](https://github.com/OpenW4/artcraft-server/actions/runs/50118965941)

## Ejecución local en Windows x64

- Pasaron `cargo fmt` para el motor y Tauri, Clippy del motor con todos los destinos y características, y las tres pruebas Rust de huellas y bloqueo de ejecutables, entorno de procesos hijos y canal de actualizaciones.
- La prueba rápida instaló el MSI 0.9.0, actualizó a 0.10.0 y verificó el arranque, IPC, el inventario del catálogo, la cola vacía y la política de lectura. Creó una copia, rechazó un ZIP inválido, restauró el almacén, exportó el diagnóstico y desinstaló la candidata conservando los datos.
- Windows Installer ejecutó las pruebas en una familia aislada. El MSI entregado conserva la identidad de actualización normal.
- El panel Tauri 0.10.0 mostró y exportó el diagnóstico, detuvo el motor, creó y verificó una copia, restauró el almacén de ensayo y se reconectó al motor.
- Dos intentos con un motor instrumentado de desarrollo de 0.9.0 perdieron la respuesta IPC al enviar un trabajo que SQLite confirmó como completado. El registro identificó un plazo de transporte de esa compilación intermedia. Los ensayos se detuvieron sin reenviar el trabajo. Para la regresión se reconstruyó el motor instrumentado a partir de las fuentes definitivas de 0.9.0.
- Con esa base corregida, la actualización a 0.10.0 conservó las cinco instalaciones activas y la configuración. El trabajo `job-XkaJAm` reanudó el flujo WordCraft → PdfCraft desde su primer artefacto confirmado, cuya huella se mantuvo. El trabajo en espera `job-mVHIk8` terminó al primer intento. La candidata rechazó por SHA-256 una copia modificada de la CLI y otra del ejecutable gráfico de PdfCraft.

GridCraft usó los dos ZIP oficiales con huellas verificadas. Las demás aplicaciones usaron copias retenidas cuyos ejecutables se verificaron frente a los recibos. En la regresión local se usó PdfCraft 0.23.2 como base sana y se revalidó esa misma versión. La transición desde 0.23.1 se había comprobado por separado en la fase 9.

| Aplicación | Versiones del ensayo | Flujo sin interfaz gráfica |
| --- | --- | --- |
| WordCraft | 0.20.1 → 0.21.0 | DOCX a PDF, 9 775 bytes |
| GridCraft | 0.19.1 → 0.20.0 | CSV a XLSX, 4 040 bytes |
| DeckCraft | 0.19.1 → 0.20.0 | Inspección de PPTX, 1 686 bytes |
| PdfCraft | 0.23.2 revalidada | Inspección de PDF, 748 bytes |
| NoteCraft | 0.0.34 → 0.0.37 | Árbol de notas, 43 bytes |

Se verificó y restauró un ZIP de 2 995 058 531 bytes con 98 archivos. Tras recuperar el almacén se compararon las cinco instalaciones, el SHA-256 de la configuración, los estados de los trabajos de recuperación y la huella del artefacto confirmado de `job-Am6PIa`.

Después de restaurar, WordCraft, GridCraft, DeckCraft, PdfCraft y NoteCraft abrieron una ventana desde las rutas activas del inventario. El ensayo exportó el diagnóstico y desinstaló la familia de prueba conservando los datos. La regresión completa terminó con código 0.
