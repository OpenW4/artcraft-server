# Validación del MSI de ArtCraft Server 0.6.0

Prueba ejecutada el 17 de diciembre de 2026 en Windows x64, compilación 26300. Se usó Windows Installer con una cuenta y rutas de prueba. El instalador base 0.5.0 usó los binarios de la fase 5 y un motor instrumentado para pausar WordCraft → PdfCraft tras guardar su primer resultado. El MSI 0.6.0 usó el motor de distribución.

| Comprobación | Resultado |
| --- | --- |
| Instalación y actualización | Windows Installer sustituyó 0.5.0 por 0.6.0 con las rutas previamente registradas. El motor nuevo inició en segundo plano con otro PID. |
| Inicio por usuario | La entrada de registro se conservó y su comando arrancó 0.6.0 después de detener el motor instalado. Se ejecutó el comando registrado sin cerrar la sesión de Windows. |
| Inventario | Las cinco aplicaciones conservaron las versiones activas, las rutas CLI y los SHA-256 de paquete registrados. |
| Configuración | El SHA-256 de automation.json se mantuvo y el motor leyó el mismo permiso de acceso. |
| Trabajo completado | job-abTyvI conservó estado y SHA-256 del resultado. |
| Trabajo en curso | job-Ecedbw retomó WordCraft → PdfCraft con una recuperación y dos intentos. Conservó el primer resultado y la ruta de PdfCraft fijada al encolar. |
| Trabajo en cola | job-7L5Wqa pasó de pendiente a completado en un intento. |
| Desinstalación | Retiró los binarios y el inicio automático. Conservó inventory.sqlite3, jobs.sqlite3 y automation.json. |

El MSI instala por usuario y requiere Microsoft Edge WebView2 Evergreen. El archivo carece de firma Authenticode.

SHA-256 de ArtCraftServer-0.6.0-x64.msi

```text
4A982AC3B4E2424908B3FEF08F21D888015DFF7BCDCC2FF3F6A4517FC694EBD6
```
