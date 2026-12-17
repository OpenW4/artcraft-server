# Validación de la fase 2

Windows x64, compilación 26300.10251. Motor y cliente 0.2.0 compilados con Rust y MSVC. La prueba reutilizó las cinco instalaciones verificadas de la fase 1 mediante una copia aislada del inventario.

| Aplicación | Versión | Resultado observado |
| --- | --- | --- |
| WordCraft | 0.21.0 | DOCX convertido a PDF estricto |
| GridCraft | 0.20.0 | CSV convertido a XLSX de 4040 bytes |
| DeckCraft | 0.20.0 | PPTX inspeccionado, informe JSON de 1667 bytes |
| PdfCraft | 0.23.2 | Informe de dos páginas en el PDF generado y lote de dos PDF completado |
| NoteCraft | 0.0.34 | Árbol de cuadernos de 2044 bytes |

El flujo normal job-SogbD0 produjo un PDF y un informe de dos páginas con dos intentos. Para job-x8vdH4, el motor instrumentado se detuvo en un punto de prueba después del checkpoint de WordCraft. El script terminó el proceso a la fuerza y arrancó el motor normal. El estado persistente pasó a completado con una recuperación y dos intentos acumulados. El intento 1 conservó la ruta y el SHA-256 del PDF, y el intento 2 produjo el informe de PdfCraft.

SHA-256 del PDF conservado: 5891626497a33d0fbd145fbc3294b910479301c1b81e243ff0d344863102a499

Un trabajo PdfCraft adicional se canceló en cola con cero intentos. Tras el reinicio se comprobó que seguía cancelado, se reintentó y completó en un intento. La prueba instrumentada se compila por separado. El ZIP ejecutable contiene los binarios normales.
