# Publicar versiones de Aula Digital

Esta guía es para quien instala y mantiene Aula Digital, no para el profesor. Explica
cómo sale una versión nueva y cómo les llega sola a los equipos donde ya está instalada.

## Cómo funciona

1. Usted cambia el número de versión y escribe sus novedades.
2. Fusiona el PR en `main`.
3. El flujo **Publicar versión** (`.github/workflows/version.yml`) compila el instalador para Windows y crea la versión en **Releases** (`v1.0.0`, `v1.0.1`…), con las novedades y el archivo del actualizador.
4. Las copias instaladas lo ven al abrir (si hay Internet): «Hay una versión nueva». El profesor ve qué trae y pulsa **Actualizar ahora**. Antes se guarda una copia de seguridad.

Si el número de versión no cambió, el flujo no hace nada.

## Una sola vez: preparar GitHub

Todo se hace en el repositorio: **Settings → Secrets and variables → Actions**.

### 1. La clave que firma las versiones (obligatoria para el actualizador)

Las copias instaladas solo aceptan versiones firmadas con la clave del proyecto. La clave pública ya está en `src-tauri/tauri.conf.json`. La privada **no va en el repositorio**:

1. En la pestaña **Secrets**, pulse **New repository secret**.
2. **Name:** `TAURI_SIGNING_PRIVATE_KEY`.
3. **Secret:** pegue el contenido completo del archivo `aula-digital-actualizaciones.key`.
4. Guarde ese archivo en un lugar seguro (por ejemplo, un gestor de contraseñas). Si se pierde, las copias instaladas no aceptarán versiones firmadas con otra clave y habrá que reinstalar una vez.

Sin este secreto se publica igual el instalador, pero las copias instaladas no se actualizan solas.

### 2. Dónde se publican las versiones (decídalo antes de instalar en el equipo del profesor)

El actualizador descarga sin iniciar sesión en GitHub. Si este repositorio es **privado**, no puede descargar. Hay dos opciones:

- **A. Hacer público este repositorio** (Settings → General → Danger Zone → Change visibility). No hay que configurar nada más. El código queda visible.
- **B. Un repositorio público solo para las versiones** (por ejemplo, `aula-digital-versiones`, con un README para que tenga la rama `main`). El código sigue privado:
  1. Cree un token en **Settings (de su cuenta) → Developer settings → Fine-grained tokens** con acceso solo a ese repositorio y permiso **Contents: Read and write**.
  2. En este repositorio agregue el secreto `AULA_TOKEN_VERSIONES` (el token) y la **variable** `AULA_REPO_VERSIONES` (por ejemplo, `Y0rshb3/aula-digital-versiones`).

Cada copia de Aula Digital busca las versiones en la dirección con la que se compiló. Si cambia de opción después de instalar, el profesor debe reinstalar una vez con el instalador nuevo.

> **Antes de hacer públicas las versiones:** desde la 1.2.0 el instalador incluye la copia exacta del manual oficial de conducción (Ministerio de Transporte y ANSV), que se carga solo la primera vez. Mientras las versiones son privadas, el manual solo llega a quien usted le entrega el instalador. Si las publica para que cualquiera las descargue, o si vende la aplicación, pida primero a la ANSV autorización por escrito para distribuirlo. Si no la tiene, quítelo: los dos pasos están en `src-tauri/resources/carga-inicial/LEEME.md` y la aplicación sigue funcionando (el profesor trae su copia del PDF).

### 3. A dónde llegan las sugerencias (opcional)

En **Ayuda → Sugerencias**, el profesor puede enviar sus ideas por WhatsApp o por correo si el instalador trae el destino. Agréguelo como **variables** (no van en el código):

- `AULA_SUGERENCIAS_WHATSAPP`: su número, por ejemplo `300 123 4567`. Si es de Colombia, se le agrega el 57.
- `AULA_SUGERENCIAS_CORREO`: su correo.

Sin ellas, el profesor puede copiar el texto y enviarlo como quiera.

## Cada versión nueva

1. Cambie el número de versión, el mismo en los cuatro archivos: `src-tauri/tauri.conf.json`, `package.json`, `package-lock.json` (las dos primeras apariciones) y `Cargo.toml` (`[workspace.package]`).
   - Use `1.0.1` para arreglos, `1.1.0` para novedades y `2.0.0` para cambios grandes.
2. En `docs/NOVEDADES.md` agregue arriba una sección `## 1.0.1` con lo que trae, en palabras sencillas: es lo que verá el profesor.
3. Abra el PR y fusiónelo cuando la CI esté en verde. La prueba `tests/unit/release.test.ts` avisa si un número no coincide o faltan las novedades.
4. En **Actions → Publicar versión**, espere a que termine (unos 15 minutos). La versión aparece en **Releases**.

## Instalar en el equipo del profesor

1. En **Releases**, abra la última versión y descargue `Aula Digital_1.0.0_x64-setup.exe`.
2. Ejecútelo en el equipo del profesor. No pide permisos de administrador.
3. Si Windows muestra «Windows protegió su PC», pulse **Más información → Ejecutar de todas formas**. Aparece porque el instalador no tiene firma de código de Windows (es distinta de la firma del actualizador).

Para actualizar a mano, sin Internet en el aula, basta con ejecutar el instalador nuevo encima. Los datos del profesor se conservan.
