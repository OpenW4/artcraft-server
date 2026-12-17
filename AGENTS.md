# Contribución a ArtCraft Server

- Lee el catálogo y la evidencia de compatibilidad antes de modificar una integración. El artefacto de prueba debe corresponder a la versión y la arquitectura declaradas.
- Cambia reglas de orquestación en el motor. Mantén SQLite, ZIP, IPC y detección en sus módulos. Haz que una capacidad nueva pase por los contratos estrechos del motor.
- Usa activos de publicación de los proyectos upstream y fija SHA-256 junto a la versión. Nunca actives un paquete que falle la verificación o la prueba de arranque.
- Conserva Cargo.lock y usa cargo build --locked. Ejecuta formato, Clippy y la verificación Windows para cambios de instalador.
- Usa documentos y directorios desechables para las pruebas. Registra las versiones y las comprobaciones realmente ejecutadas.
- Mantén los cambios pequeños y somételos a revisión. Consulta los estándares de Crafting Apps cuando el cambio toca sus contratos.

Referencia: https://github.com/storytold/craft-contrib/blob/main/standards/app-agents.md

- Para operaciones headless, registra la salida esperada y usa archivos de prueba pequeños. Verifica la recuperación con el motor instrumentado y distribuye el binario normal.
