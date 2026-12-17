# Validación de la fase 7 de ArtCraft Server

Ensayos realizados el 17 de diciembre de 2026 en Windows x64, compilación 26300. El MSI 0.7.0 de ensayo recibió un manifiesto desde un servidor HTTP de bucle local. Esa compilación instrumentada solo se usó para reproducir el reinicio en un punto de control. La versión candidata 0.7.1 se instaló mediante Windows Installer tras la validación de Authenticode con el certificado temporal del ensayo. Se desinstaló el producto de prueba y se retiró el certificado temporal al terminar.

| Comprobación | Resultado |
| --- | --- |
| Descarga con SHA-256 incorrecto | Rechazada antes de ejecutar Windows Installer |
| MSI sin firma y con SHA-256 correcto | Rechazado por Authenticode |
| Candidato firmado | Actualización automática de 0.7.0 a 0.7.1 con un nuevo proceso del motor |
| Inventario | Se conservaron las cinco versiones activas, rutas CLI y hashes de paquete |
| Política de automatización | Se conservó el SHA-256 del archivo y la ruta autorizada |
| Trabajo completado | job-C1pyDu conservó estado y resultado |
| Trabajo en ejecución | job-HmB5Mi reanudó WordCraft → PdfCraft desde el PDF confirmado y terminó con una recuperación y dos intentos |
| Trabajo pendiente | job-HPV6g9 completó en un intento |
| Panel Tauri | Se mostraron cinco acciones Abrir y se abrió una ventana nueva de PdfCraft con el botón del panel |

## Uso de las aplicaciones administradas

La prueba reutilizó el inventario conservado tras la actualización y los paquetes instalados y verificados por ArtCraft Server. Un ensayo independiente ejecutó un flujo con cada aplicación.

| Aplicación | Operación | Trabajo | Tamaño del archivo generado |
| --- | --- | --- | ---: |
| WordCraft | DOCX → PDF estricto | job-QpzNms | 46 791 bytes |
| GridCraft | CSV → XLSX | job-tkjVPT | 4 067 bytes |
| DeckCraft | Inspección de PPTX | job-lJmOnV | 1 661 bytes |
| PdfCraft | Inspección de PDF | job-fdh6gk | 723 bytes |
| NoteCraft | Árbol de cuadernos | job-kCslu8 | 2 044 bytes |

## Apertura gráfica

La CLI devolvió el PID de los ejecutables que figuran en el inventario. Cada ruta se comparó con la instalación activa y se confirmó una ventana en la sesión de Windows.

| Aplicación | Versión | Título observado |
| --- | --- | --- |
| WordCraft | 0.20.1 | WordCraft |
| GridCraft | 0.19.1 | Book1 |
| DeckCraft | 0.19.1 | DeckCraft |
| PdfCraft | 0.23.1 | PdfCraft |
| NoteCraft | 0.0.34 | NoteCraft |

El lanzador se corrigió para que la aplicación gráfica no herede el canal de salida de craftctl. Después del cambio se obtuvieron los cinco PID antes de cerrar las ventanas.

## Publicación

GitHub reconoce el flujo de compilación, firma con sello de tiempo y publicación por etiqueta. La firma y publicación de producción quedaron pendientes por indicación del usuario. El MSI local es una compilación sin firma y sin canal de actualización configurado. El SHA-256 del MSI local es `80C3209C53F0216ED30C649F9D6D49C9948F134E8195CB7286D5E69334540599`.

[Código y flujo de GitHub Actions](https://github.com/OpenW4/artcraft-server/actions/workflows/release-windows.yml)
