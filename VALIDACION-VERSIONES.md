# Validación de actualizaciones y reversión · ArtCraft Server 0.5.0

Windows x64. Se verificó SHA-256 de cada archivo y la respuesta de versión de cada CLI antes de activar su instalación. Las pruebas usaron un directorio de datos aislado. Tras reiniciar, el inventario conservó la versión anterior de las cinco aplicaciones y sus copias nuevas siguieron presentes.

| Aplicación | Versión inicial y formato | Actualización | Reversión |
| --- | --- | --- | --- |
| WordCraft | 0.20.1 MSI | 0.21.0 ZIP | 0.20.1 |
| GridCraft | 0.19.1 MSI | 0.20.0 ZIP | 0.19.1 |
| DeckCraft | 0.19.1 MSI | 0.20.0 ZIP | 0.19.1 |
| PdfCraft | 0.23.1 MSI | 0.23.2 ZIP | 0.23.1 |
| NoteCraft | 0.0.34 ZIP | 0.0.37 MSI | 0.0.34 |

Un MSI modificado fue rechazado por SHA-256 y dejó activa la versión anterior. También se migró una copia del inventario 0.4.0 con las cinco instalaciones intactas y se verificó la actualización disponible de NoteCraft. En el panel Tauri se comprobó el selector ZIP/MSI y se actualizó y revirtió GridCraft sobre una copia del inventario.

## Trabajos en curso

- job-x0nNyA se inició con WordCraft 0.20.1 y PdfCraft 0.23.1. Se activaron WordCraft 0.21.0 y PdfCraft 0.23.2 entre pasos. El trabajo terminó con los ejecutables anteriores y un informe de dos páginas.
- job-xMfw3u se inició con WordCraft 0.21.0 y PdfCraft 0.23.2. Se revirtieron las dos aplicaciones entre pasos. El trabajo terminó con los ejecutables nuevos y un informe de dos páginas.

Cada trabajo registró dos intentos, cero recuperaciones y la misma ruta del primer artefacto. Los dos ensayos usaron una pausa de prueba tras el primer paso confirmado. Los instaladores, las CLI y el cambio de versión fueron reales. El ZIP distribuido contiene el motor normal. El guion scripts/verify-updates.ps1 reproduce el ensayo.

[Windows Installer en modo administrativo](https://learn.microsoft.com/en-us/windows/win32/msi/administrative-installation) · [WordCraft](https://github.com/storytold/wordcraft/releases) · [GridCraft](https://github.com/storytold/gridcraft/releases) · [DeckCraft](https://github.com/storytold/deckcraft/releases) · [PdfCraft](https://github.com/storytold/pdfcraft/releases) · [NoteCraft](https://github.com/AlienTechSoftware/notecraft/releases)
