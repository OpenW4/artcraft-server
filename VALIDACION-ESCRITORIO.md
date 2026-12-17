# Validación del escritorio · ArtCraft Server 0.3.0

Prueba local en Windows x64 con el ejecutable Tauri optimizado y WebView2. El estado de prueba reutilizó los binarios de la fase 1 mediante una copia aislada del inventario. El panel inició su motor con el botón Iniciar motor.

- Se abrió Aplicaciones y se comprobó que el inventario administrado llegaba al panel. OpenUI renderizó el resumen de la cola.
- El trabajo job-ufNfiA entró por craftctl. El panel detectó el mismo identificador y mostró el cambio de En ejecución a Completado sin recargar.
- El trabajo job-Qqk12g se envió desde el panel. Se verificó que WordCraft había confirmado el primer artefacto y se cerró la ventana con una solicitud normal de Windows. Craftctl respondió con el mismo PID del motor. Al dejar avanzar el siguiente paso, el motor completó PdfCraft sin ventana, con dos intentos, dos artefactos y cero recuperaciones.
- Se volvió a abrir el panel. Conectó al motor que seguía activo y mostró los resultados persistidos. La captura se tomó en esa ventana.

El motor de pruebas incluía una pausa instrumentada para controlar el momento de cerrar la ventana. Se ejecutaron las CLI reales de WordCraft y PdfCraft. Los ejecutables de distribución se compilaron sin esa pausa. La consulta del panel usa un intervalo de 750 ms entre respuestas.
