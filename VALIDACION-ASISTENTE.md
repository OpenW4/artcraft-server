# Validación de la fase 4

Windows x64 con los ejecutables ArtCraft Server 0.4.0, WebView2 y el inventario aislado de WordCraft 0.21.0 y PdfCraft 0.23.2. El proveedor de prueba fue SmolLM2-135M-Instruct Q4_K_M ejecutado por llama.cpp b13043 en loopback. Se comprobaron los SHA-256 publicados del modelo y del binario de inferencia.

- El panel pidió al modelo un borrador a partir de texto, sin adjuntar el archivo. La elección del modelo apareció en OpenUI. El motor preparó otra vista OpenUI con el DOCX seleccionado y los dos artefactos previstos.
- La vista previa no creó un trabajo. Al pulsar **Confirmar y ejecutar**, el motor generó document.pdf y pdf-report.json. El informe confirmó dos páginas.
- El cliente MCP negoció 2025-06-18 sobre stdio. Se verificó que el motor rechaza una entrada fuera de la carpeta permitida, una ejecución sin confirmación, un permiso inicialmente deshabilitado y una vista revocada. El puente rechazó la herramienta administrativa de instalación.
- MCP ejecutó una segunda vista autorizada. Se consultó su estado hasta completarse y se rechazó otro envío con el mismo identificador de vista previa.

El modelo y llama.cpp fueron dependencias de la prueba. El producto se conecta al proveedor configurado. Para repetir el ensayo, consulta scripts/verify-assistant.mjs y las instrucciones del README.

[Pesos fijados de SmolLM2](https://huggingface.co/bartowski/SmolLM2-135M-Instruct-GGUF/blob/c6f2d396a5faa22c9722908d47e8da81a5d8cebc/SmolLM2-135M-Instruct-Q4_K_M.gguf) · [Atestación del binario llama.cpp](https://github.com/ggml-org/llama.cpp/attestations/77309344)
