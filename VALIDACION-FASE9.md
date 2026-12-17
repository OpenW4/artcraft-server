# ArtCraft Server 0.9.0 · Validación de la fase 9

Pruebas locales realizadas el 17 de diciembre de 2026 en Windows x64, compilación 26300. Se usaron documentos de prueba y carpetas independientes de la instalación registrada del usuario.

## Seguridad

- El motor verifica la ruta administrada y el SHA-256 del ejecutable gráfico al abrir cada aplicación. La cola verifica la ruta y la huella fijadas para cada paso. Los trabajos anteriores usan el recibo verificado del binario original.
- Windows mantiene un identificador de lectura abierto durante el arranque del proceso para impedir escrituras o sustituciones después de verificar el archivo. Los procesos hijos omiten las variables conocidas de credenciales del asistente y GitHub.
- El IPC valida el tamaño y formato del token y limita a cinco segundos la lectura de solicitudes. La ACL sigue restringida a la cuenta de Windows. El panel usa una política de contenido más restrictiva.
- El actualizador solo admite el activo MSI de la versión declarada en el repositorio configurado, además de las comprobaciones de SHA-256, Authenticode, certificado autorizado e identidad del MSI.
- Clippy pasó con todos los destinos y características del motor. Pasaron tres pruebas unitarias en Windows, que cubren verificación del ejecutable y bloqueo de escritura, filtrado de credenciales y URL del canal de actualización.

## Recuperación

- El motor 0.9.0 restauró una copia de 0.8.0 con 32 archivos y reconoció las cinco aplicaciones, la configuración y los trabajos guardados. El panel permitió consultar y exportar el diagnóstico, detener el motor, crear y verificar un ZIP, restaurarlo y reconectarse.
- El ejecutable almacenado bajo PdfCraft 0.23.1 tenía la misma huella que el de 0.23.2. Se rechazaron los trabajos que fijaban la huella de 0.23.1. Se activó PdfCraft 0.23.2 desde una copia retenida con recibo válido. Un nuevo flujo WordCraft → PdfCraft, `job-ygV2GN`, terminó con dos artefactos de 46 791 y 813 bytes.

## Instalación y actualización del servidor

Windows Installer instaló 0.8.0 y actualizó a 0.9.0 en una familia MSI de ensayo. Los dos MSI tenían GUID de componentes, claves de registro, entrada de arranque y rutas independientes de la instalación del usuario. Tras el arranque automático de 0.9.0, el inventario y el SHA-256 de la configuración coincidieron. El trabajo `job-e3Q4PT` se reanudó una vez desde el primer artefacto, que conservó su SHA-256, y `job-fagy14` salió de la cola y terminó al primer intento.

El ensayo rechazó por SHA-256 el ejecutable gráfico y la CLI de PdfCraft después de modificar las copias de prueba. Los resultados de ese ensayo quedaron separados del flujo nominal.

## Aplicaciones

GridCraft se instaló y actualizó desde dos ZIP oficiales cuyas huellas coincidieron con el catálogo. WordCraft, DeckCraft, PdfCraft y NoteCraft se activaron desde copias retenidas. El motor comprobó los recibos, las huellas de ambos ejecutables y la versión de la CLI. La descarga completa de todos los ZIP se vio limitada por interrupciones de red. El ensayo del MSI partió de PdfCraft 0.23.2 para validar la continuidad de la cola con un ejecutable íntegro. La actualización desde la entrada 0.23.1 se comprobó por separado en el almacén restaurado.

| Aplicación | Transición comprobada | Uso headless tras la actualización |
| --- | --- | --- |
| WordCraft | 0.20.1 → 0.21.0 | DOCX a PDF, 54 513 bytes |
| GridCraft | 0.19.1 → 0.20.0 | CSV a XLSX, 4 040 bytes |
| DeckCraft | 0.19.1 → 0.20.0 | Inspección de PPTX, 1 692 bytes |
| PdfCraft | 0.23.1 → 0.23.2 en el almacén restaurado | Inspección de PDF, 754 bytes en el ensayo MSI |
| NoteCraft | 0.0.34 → 0.0.37 | Listado del árbol de notas, 2 044 bytes |

Las cinco aplicaciones abrieron una ventana desde el ejecutable gráfico activo del inventario. Los títulos detectados fueron WordCraft, Book1, DeckCraft, PdfCraft y NoteCraft, respectivamente. El ensayo exportó el diagnóstico y desinstaló 0.9.0 con Windows Installer. Se retiraron los ejecutables del servidor y se conservaron sus datos.

## Artefacto

- `ArtCraftServer-0.9.0-x64-local.msi` es el MSI local de la familia normal, de 11 628 544 bytes.
- SHA-256 `A4A6B6A2E841EDE9AB7EB3E33AAEA0FCB81FC4E4F6D99E5838D391467C5F84DB`.
- La firma, la publicación y la prueba del canal automático con una publicación de producción quedan pendientes.
