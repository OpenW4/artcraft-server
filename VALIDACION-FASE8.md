# Validación de ArtCraft Server 0.8.0

Pruebas realizadas el 17 de diciembre de 2026 en Windows x64, compilación 26300. Se usaron directorios aislados, documentos de prueba y ejecutables de aplicaciones verificados en la fase anterior. El motor instrumentado se usó solo para detener el flujo tras el primer paso confirmado. El MSI local incorpora el motor normal.

## Recuperación

| Comprobación | Resultado |
| --- | --- |
| Inventario | Se recuperaron las cinco aplicaciones activas con las mismas rutas, versiones y huellas de paquete. El ensayo principal restauró físicamente los ejecutables administrados de las cinco aplicaciones y sus versiones retenidas. |
| Configuración | El archivo de permisos de automatización conservó su SHA-256 y la carpeta autorizada. |
| Trabajo completado | job-l1igYe conservó el estado y el SHA-256 de su resultado. |
| Trabajo interrumpido | job-qobWWL retomó WordCraft → PdfCraft desde el PDF confirmado. Conservó su SHA-256 y terminó con una recuperación y dos intentos. |
| Trabajo pendiente | job-ZP05ia completó en un intento. |
| Guardas | Se rechazaron la copia y la restauración con el motor activo, la restauración sin confirmación y el archivo con contenido alterado. El almacén de sustitución se conservó hasta activar una copia válida. |

Se verificó y restauró una copia de 32 archivos y 2 491 328 886 bytes de contenido después de retirar el directorio de datos original. Un segundo ensayo completó las mismas comprobaciones con una copia de 14 archivos y 365 094 446 bytes.

## Panel y diagnóstico

El panel Tauri mostró el diagnóstico, exportó su JSON, detuvo el motor y completó la secuencia de copia, verificación, restauración y reconexión. El ensayo conservó un directorio vacío. El informe de la prueba de reanudación confirmó cinco aplicaciones disponibles y los estados de la cola restaurada antes de iniciar el motor. El JSON omitió rutas e identificadores de trabajos.

Clippy se ejecutó en Windows con todas las características y advertencias tratadas como errores. Windows Installer confirmó la versión 0.8.0 y la plataforma x64 del MSI local. Su SHA-256 es `37F49CEFDBC5BA34993E40E438D42DBD16145A25162BABCD9E8A78B9521E79F7`.

La firma y la publicación de producción quedan pendientes.
