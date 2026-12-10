# Aula Digital del Profesor

Aplicación de escritorio para Windows que permite a un profesor de clases teóricas de conducción **preparar y dictar sus clases desde un solo lugar**, sin depender de Internet.

![Mi pantalla y pantalla de alumnos en la aplicación de escritorio](docs/capturas/app-escritorio-04-revelado.jpg)

*La aplicación de escritorio real: a la izquierda, **Mi pantalla** (el profesor ve la respuesta correcta y quién respondió qué); a la derecha, la **Pantalla de alumnos** (solo totales, sin nombres).*

## Demostración

[![Demostración: Mi pantalla, proyector y dos celulares respondiendo](docs/demo/demo-preguntas.gif)](docs/demo/demo-aula-digital.mp4)

- **[Ver el video completo](docs/demo/demo-aula-digital.mp4)** (1 min 50 s, con subtítulos): una clase de principio a fin, con el proyector y dos celulares.
- **Dentro de la aplicación:** la opción **Demostración** del menú abre Aula Digital con clases, preguntas y resultados de ejemplo, para mostrársela al profesor. Usa una base de datos aparte: **al salir se borra todo** y la aplicación queda limpia, sin tocar sus clases.
- **[Probar en 10 minutos](docs/DEMO.md)**: pasos para comprobar todo en Windows con un proyector y un celular. Sin Windows, `npm run demo` la abre en el navegador.

## Qué hace

| | |
|---|---|
| **Clases por módulos** de la duración que quiera (1 h, 1 h 30 min, 2 h u otra), partes con minutos y una barra de tiempo | **Mi pantalla y Pantalla de alumnos**: el proyector solo muestra lo que el profesor decide. Cada pantalla puede tener su nombre («Proyector del aula») |
| **PowerPoint** (.pptx) convertido solo a PDF, además de **PDF** por rangos de páginas, **videos** e **imágenes** arrastrados desde el Explorador, y videos de **YouTube o Vimeo** que se ven dentro de la app. Materiales ordenados **por temas** para encontrarlos rápido | **Botón de emergencia** (tecla **B**) y pantalla de espera |
| **Diapositivas propias**: 5 diseños simples, estilo azul, claro u oscuro, notas privadas por diapositiva. **Importe su PowerPoint**: sus textos se editan ahí mismo, **sobre su diseño**, la IA los mejora sin cambiar el diseño y se descarga como .pptx para seguir en PowerPoint o LibreOffice | Vista previa idéntica a lo que verán los alumnos |
| **Banco de preguntas**: pegar desde Word (correcta con `*`) o importar desde Excel | **Preguntas con celular** por el WiFi del aula: QR, código de 4 dígitos, resultados en vivo |
| **Normativa**: artículos del texto vigente (página o PDF oficial, o pegados) con cómo se actualizó cada uno («modificado por…»), numerales en bloques, favoritos e **infracciones con su multa en pesos**; el **manual oficial de conducción ya viene cargado** como guía de estudio, por los temas de su índice, con «Ver en el PDF» y «Usar este tema en una clase»; resumen en palabras simples; todo «Pendiente de validación» hasta revisarlo | **Reloj de clase** privado, avisos de tiempo y pausa con cuenta regresiva |
| **Clases dictadas**: porcentaje de aciertos, exportar a Excel y repasar las falladas | **Copias de seguridad** (.zip), copia automática al cerrar y papelera de 30 días |
| **Asistente IA guiado, opcional y gratis** (Ollama local o Gemini): pregunta «¿Qué quiere hacer?» y arma una clase completa paso a paso (plan, diapositivas y preguntas); todo es borrador que el profesor revisa | Todo en español, autoguardado y tema claro u oscuro |
| **Demostración** con contenido de ejemplo, que se borra al salir | Funciona **sin Internet**: la red local del aula basta para los celulares |
| **Versiones nuevas**: avisa, muestra qué trae y se actualiza cuando el profesor decide, con copia de seguridad antes | **Sugerencias**: ideas o problemas que se guardan y se envían por WhatsApp, correo o copiando el texto |
| **Videos de Facebook, TikTok, Instagram y otras plataformas** en la pantalla de alumnos, solo el video, manejados desde Mi pantalla como cualquier video (necesita Internet) | **Páginas web y «Navegador»**: una página oficial, un mapa o una búsqueda se ven en la pantalla de alumnos cuando el profesor lo decide («Mostrar a los alumnos» o «Ver solo yo»); la tecla B las oculta y les apaga el sonido |

## Capturas

| Diapositivas propias | Lo que ven los alumnos | PowerPoint convertido |
|---|---|---|
| ![Editor de diapositivas](docs/capturas/32-editor-diapositivas.jpg) | ![Diapositiva en el proyector](docs/capturas/35-alumnos-diapositiva.jpg) | ![PowerPoint en Materiales](docs/capturas/31-powerpoint-convertido.jpg) |

| Página web en clase | Mostrándola a los alumnos | Video de otra plataforma |
|---|---|---|
| ![Página web en clase](docs/capturas/74-pagina-web-en-clase.jpg) | ![Página web mostrándose](docs/capturas/76-pagina-web-mostrando.jpg) | ![Video de Facebook](docs/capturas/81-video-de-facebook.jpg) |

*En estas tres capturas el navegador de la clase es simulado: la «página» es una imagen de prueba, no un sitio real.*

| Preparar | Dictar | Celular |
|---|---|---|
| ![Editor de clase](docs/capturas/03-editor-clase.jpg) | ![Modo clase](docs/capturas/10-modo-clase-presentacion.jpg) | ![Pregunta en el celular](docs/capturas/18-celular-pregunta.jpg) |
| ![Pegar preguntas](docs/capturas/04-pegar-preguntas.jpg) | ![Código QR en el proyector](docs/capturas/15-alumnos-codigo-qr.jpg) | ![Resultado en el celular](docs/capturas/23-celular-correcto.jpg) |

Todas las capturas están en [`docs/capturas/`](docs/capturas). Las genera automáticamente la prueba de extremo a extremo.

## Estado

**MVP completo (Hitos 1 a 8 del [plan](docs/PLAN_MAESTRO.md)) más PowerPoint, diapositivas propias y demostración, con pruebas automáticas en verde.** Falta probarlo en un Windows real con un proyector físico (ver la [lista de verificación](docs/PRUEBAS.md#lista-de-verificación-en-windows)).

**Versión 1.2.0: el manual oficial de conducción viene incluido.** La primera vez que se abre la aplicación, el «Manual de referencia para la conducción de vehículos» (ANSV y Ministerio de Transporte, edición 2026, copia sin cambios) se carga solo en Normativa, por los temas de su índice, y queda «pendiente de validación». Se usa **como un diccionario**: «Usar este tema en una clase» desde Normativa, o «Manual o norma» al armar la clase (por temas o buscando una palabra), y siempre dice de qué página del PDF sale, también en la pantalla de alumnos. Comprobado con el manual real en la aplicación de escritorio en Linux (151 secciones); **no en Windows**. Antes de vender la aplicación o de hacer públicos los instaladores, lea la nota de derechos de [`src-tauri/resources/carga-inicial/LEEME.md`](src-tauri/resources/carga-inicial/LEEME.md).

**Versión 1.1.0: páginas web y videos de otras plataformas en la pantalla de alumnos.** Las pruebas automáticas pasan en Linux, pero **nada de esta función se ha ejecutado en Windows ni en WebView2**: antes de usarla en clase hay que seguir su [lista manual](docs/PRUEBAS.md#navegador-de-la-clase-páginas-web-y-videos-de-otras-plataformas) (dos pantallas, Internet, unos 20 minutos). Si algo falla, se apaga en Ajustes → «Páginas web en clase» y todo queda como en la versión 1.0.

| Pruebas | Resultado |
|---|---|
| Núcleo en Rust (`cargo test -p aula-core`) | 294 de 294 |
| Interfaz, unitarias (`npm test`) | 80 de 80 |
| Tipos (`vue-tsc`) | sin errores |
| Privacidad del paquete de la pantalla de alumnos | sin código de Mi pantalla |
| Extremo a extremo con celulares simulados, PowerPoint, diapositivas, demostración, duraciones, normativa, asistente, videos en línea, temas de materiales e importar un PowerPoint al editor y pantallas con nombre y normativa vigente con infracciones y PowerPoint editable sobre su diseño, el manual como guía de estudio, sugerencias, actualizador, páginas web y videos de otras plataformas con un navegador de la clase simulado, y la carga inicial del manual con su uso como diccionario; más el guion que se inyecta en las páginas, de verdad, en Chromium (`npx playwright test`) | 107 de 107 |
| App de escritorio: guardián de `aula://` y navegador de la clase (`cargo test -p aula-digital`) | 12 de 12 |
| Navegador de la clase en una aplicación Tauri real, en Linux y con un monitor (`tools/humo-navegador`) | 117 comprobaciones |
| Código de WebView2 del navegador de la clase (`tools/tipos-windows`) | solo compila; nunca se ejecutó |
| App de escritorio real (Tauri) recorrida por WebDriver en Linux | correcta |

Detalle completo: [`docs/PRUEBAS.md`](docs/PRUEBAS.md).

## Instalar (para el profesor)

1. En GitHub, abra **Releases** y descargue `Aula Digital_…_x64-setup.exe` de la última versión. (Para probar un PR sin publicar: pestaña **Actions** → ejecución verde de **CI** → **Aula-Digital-instalador-Windows**.)
2. Ejecútelo. No necesita permisos de administrador.
3. Si Windows muestra «Windows protegió su PC», pulse **Más información → Ejecutar de todas formas**. Aparece porque el instalador todavía no tiene firma digital.

Después, Aula Digital avisa sola cuando hay una versión nueva. Cómo se publican: [`docs/PUBLICAR_VERSIONES.md`](docs/PUBLICAR_VERSIONES.md).

La guía de uso está en [`docs/GUIA_DEL_PROFESOR.md`](docs/GUIA_DEL_PROFESOR.md).

## Desarrollo

### Requisitos en Windows 10/11

- [Node.js 22 LTS](https://nodejs.org/)
- [Rust](https://rustup.rs/) estable con la cadena de herramientas MSVC
- *Microsoft C++ Build Tools*, con la carga de trabajo «Desarrollo para el escritorio con C++»
- WebView2: ya viene con Windows 11 y con Windows 10 actualizado

### Comandos

```bash
npm ci                    # dependencias
npm run tauri dev         # abrir la app en modo desarrollo
npx tauri build           # instalador NSIS en target/release/bundle/nsis/

cargo test -p aula-core   # pruebas del núcleo (y regenera los tipos TS)
npm run types             # tipos TS desde Rust + índice
npm run typecheck         # vue-tsc
npm test                  # Vitest
npm run build:bridge && cargo build -p aula-bridge
npx playwright test       # extremo a extremo + capturas en docs/capturas
cargo test -p aula-digital                 # guardián de aula:// y navegador de la clase
python3 tools/humo-navegador/humo.py       # el navegador de la clase en una app Tauri real (Linux, Xvfb)
tools/tipos-windows/comprobar.sh           # compila el código de WebView2 desde Linux (no lo ejecuta)

npm run demo              # probar la app en el navegador (sin Windows)
npm run demo:video        # volver a grabar el video de docs/demo
```

En Linux también hacen falta `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `librsvg2-dev`, `libayatana-appindicator3-dev` y, para los archivos de prueba, `ffmpeg` y `libreoffice-impress` (conversión real de PowerPoint). La prueba de humo del navegador de la clase usa `xvfb`, `openbox`, `xdotool`, `wmctrl` y `x11-utils`.

### Estructura

```text
crates/aula-core/     Núcleo en Rust (sin Tauri): SQLite, biblioteca, clase en curso,
                      vistas privada y pública, servidor de celulares, respaldo, IA, API
crates/aula-core/student-web/   Página de los celulares (HTML/JS sin librerías, embebida)
crates/aula-core/demo/          Archivos de la demostración (incluidos en el programa)
crates/aula-bridge/   Puente de pruebas: el mismo núcleo por HTTP para Playwright
src-tauri/            App de escritorio: ventanas, monitores, protocolo aula://, permisos y el
                      navegador de la clase (src/navegador*.rs y js/aula-nav.js)
tools/humo-navegador/ Prueba de humo del navegador de la clase (app Tauri mínima, Linux)
tools/tipos-windows/  Comprueba de tipos, desde Linux, el código de WebView2
src/                  Mi pantalla (Vue 3 + TypeScript + Pinia)
audience/             Pantalla de alumnos (paquete mínimo, sin código de src/)
shared/               Plataforma, tipos generados, visor PDF y componentes de proyección
tests/                Vitest (unitarias) y Playwright (extremo a extremo)
docs/                 Plan, decisiones, guía, pruebas, capturas y demostración (docs/demo)
```

## Documentación

| Documento | Contenido |
|---|---|
| [`docs/GUIA_DEL_PROFESOR.md`](docs/GUIA_DEL_PROFESOR.md) | Guía de uso en lenguaje sencillo |
| [`docs/DEMO.md`](docs/DEMO.md) | Video, demostración y prueba en 10 minutos |
| [`docs/PRUEBAS.md`](docs/PRUEBAS.md) | Qué se probó, cómo y con qué resultado; lista de verificación en Windows |
| [`docs/PUBLICAR_VERSIONES.md`](docs/PUBLICAR_VERSIONES.md) | Publicar una versión nueva, el actualizador y a dónde llegan las sugerencias |
| [`docs/NOVEDADES.md`](docs/NOVEDADES.md) | Lo que trae cada versión (lo ve el profesor al actualizar) |
| [`docs/PLAN_MAESTRO.md`](docs/PLAN_MAESTRO.md) | Producto, flujos, arquitectura, hitos y riesgos |
| [`docs/DECISIONES_TECNICAS.md`](docs/DECISIONES_TECNICAS.md) | Decisiones de arquitectura (ADR) |
| [`docs/referencia/v1-documento-original.md`](docs/referencia/v1-documento-original.md) | Documento original (v1) |

## Stack

Tauri 2.12 · Vue 3.5 · TypeScript 6.0 · Vite 8 · Pinia 4 · Vue Router 5 · SQLite (rusqlite) · pdf.js 6 · axum 0.8
