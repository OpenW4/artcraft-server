# Firma y notarización de ensayo

Ejecuta **Firma y notarización de ensayo** en GitHub Actions en la rama principal. El flujo construye los cuatro instaladores con el flujo de preparación, comprueba SHA-256 y publica su evidencia como artefactos de Actions.

Para repetir el ensayo sobre un conjunto ya publicado, selecciona la etiqueta del prelanzamiento en `preview_tag`. El flujo descarga los instaladores del mismo repositorio y verifica sus sumas antes de firmarlos. Para solicitar notarización utiliza una compilación nueva y deja este campo vacío.

| Plataforma | Comprobación de ensayo |
| --- | --- |
| Windows x64 | Firma Authenticode del MSI con un certificado efímero. SignTool comprueba la firma y el runner instala el MSI y verifica la versión del motor. La confianza temporal se retira al terminar. La regresión de Windows prueba por separado la actualización automática con manifiesto local firmado. |
| Linux x64 | Firma OpenPGP separada del archivo `.deb` completo con una clave efímera. `gpgv` acepta el paquete firmado y rechaza un archivo distinto. El runner instala el paquete verificado y ejecuta ambos binarios. |
| macOS Intel y Apple Silicon | Firma ad hoc de los ejecutables, reconstrucción del `.pkg` e instalación en el runner nativo. La firma ad hoc sirve para el ensayo local. La firma Developer ID del instalador y el ticket de Apple requieren la opción y las credenciales de la sección siguiente. |

## Developer ID y notarización

En el entorno protegido `release`, configura los secretos `MACOS_APPLICATION_P12_BASE64`, `MACOS_INSTALLER_P12_BASE64`, `MACOS_P12_PASSWORD` (contraseña común de los dos P12) y `APPLE_NOTARY_KEY_BASE64` (clave de API P8). Configura también las variables `MACOS_APPLICATION_ID`, `MACOS_INSTALLER_ID`, `APPLE_NOTARY_KEY_ID` y `APPLE_NOTARY_ISSUER_ID` en el entorno o repositorio. Los nombres de identidad deben coincidir con los certificados Developer ID Application y Developer ID Installer.

Desde `main`, ejecuta el flujo con **Usar Developer ID y solicitar notarización a Apple**. En cada arquitectura el runner firma los ejecutables con el runtime reforzado, firma el instalador con `productsign`, espera el resultado de `notarytool`, adjunta y valida el ticket con `stapler` y comprueba Gatekeeper e instalación. Los certificados se importan en un llavero temporal que se retira al terminar. [Documentación de notarización de Apple](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution)

Los artefactos de ensayo permanecen en Actions. La publicación descargable se etiqueta como prelanzamiento y la publicación de producción se gestiona por separado. No importes los certificados efímeros del ensayo al almacén de confianza de un equipo de uso habitual.
