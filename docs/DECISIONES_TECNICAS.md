# Decisiones técnicas (ADR)

Registro breve de decisiones de arquitectura. Cada una puede revisarse; si cambia, se marca como "Reemplazada" y se agrega una nueva.

**Estados:** Aceptada · Propuesta (se confirma en el hito indicado) · Reemplazada

---

## ADR-01 — Tauri 2 + Vue 3 + TypeScript + Vite

- **Estado:** Aceptada
- **Contexto:** Aplicación de escritorio para Windows, liviana, offline y con acceso nativo a monitores, ventanas y red local.
- **Decisión:** Tauri **2.x** (fijar `^2`; hoy 2.12), Vue 3.5, TypeScript, Vite, Pinia y Vue Router. Sin Laravel ni un servidor propio para el funcionamiento principal.
- **Descartado:**
  - **Electron**: instaladores y consumo de memoria mucho mayores.
  - **Tauri 3**: está en alfa (3.0.0-alpha.6 en crates.io a la fecha).
- **Consecuencias:** En Windows se usa WebView2 (motor de Edge). Cada ventana es un contexto JavaScript separado (ver ADR-03).

## ADR-02 — SQLite desde Rust con `rusqlite`, no `tauri-plugin-sql`

- **Estado:** Aceptada
- **Contexto:** `tauri-plugin-sql` permite que el frontend ejecute SQL arbitrario. Eso amplía la superficie de riesgo y deja la lógica de datos repartida.
- **Decisión:** `rusqlite` con la característica `bundled` (SQLite queda compilado dentro de la aplicación, sin dependencias del sistema). El frontend solo llama a **comandos tipados** (`create_class`, `list_questions`…). Las migraciones se versionan con `PRAGMA user_version` y se hace una copia de la base de datos antes de cada migración.
- **Consecuencias:** Más código en Rust, pero una lógica de datos testeable con `cargo test` y una ventana de alumnos que no puede tocar la base de datos.

## ADR-03 — El núcleo en Rust es la fuente de verdad; las ventanas se sincronizan por eventos

- **Estado:** Aceptada
- **Contexto:** El diagrama de la v1 mostraba un Pinia compartido entre ventanas, pero en Tauri cada ventana tiene su propio JavaScript y su propio Pinia.
- **Decisión:** El estado de la clase y de la proyección vive en Rust. Mi pantalla envía comandos. Rust envía el estado por un **canal propio de cada ventana** (`tauri::ipc::Channel`, creado con el comando `subscribe`): `PrivateView` solo a `main` y `AudienceView` solo a `audience`. Pinia es una copia de solo lectura para mostrar.
- **Por qué canales y no eventos** (hallazgo al implementar): en Tauri 2.12, un `listen()` global de JavaScript (destino `Any`) recibe también los eventos enviados con `emit_to` a **otra** ventana (`match_any_or_filter` en `tauri/src/event/listener.rs`). Con eventos, la ventana de alumnos podría escuchar el estado privado. Con canales no hay forma de recibirlo.
- **Consecuencias:** Si una ventana se cierra o recarga, pide el estado actual al abrirse y continúa sin pérdidas.

## ADR-04 — Pantalla de alumnos aislada: entrada separada, permisos propios y `AudienceView`

- **Estado:** Aceptada
- **Contexto:** Es el requisito más crítico. Ocultar elementos con CSS o con `v-if` es frágil.
- **Decisión:**
  1. Una **entrada de Vite separada** (`audience/index.html`) con un paquete mínimo que no importa nada del panel del profesor.
  2. Una **capability de Tauri propia** (`capabilities/audience.json`, con `"windows": ["audience"]`) que solo permite `subscribe` y `audience` (instantánea, avance del video y teclas del presentador). No permite escuchar eventos ni acceder a la base de datos, a archivos o a comandos administrativos. Además, cada comando comprueba la etiqueta de la ventana. Los materiales se sirven por el protocolo propio `aula://<id>` (por identificador, nunca por ruta).
  3. Solo recibe `AudienceView`, una estructura sin campos privados, construida por una única función en Rust (`build_audience_stage`) con tests.
  4. Una comprobación automática (`scripts/check-audience-bundle.mjs`) verifica que el paquete compilado de la ventana de alumnos no incluye código de Mi pantalla.
- **Consecuencias:** Un error en la interfaz del profesor no puede filtrar notas al proyector, porque el código y los datos ni siquiera están en esa ventana.

## ADR-05 — Biblioteca de archivos administrada

- **Estado:** Aceptada
- **Decisión:**
  - Los archivos se **copian** a la biblioteca (por defecto en `AppData\Local\…`, configurable a otro disco) con un **UUID** como nombre y un **SHA-256** para detectar duplicados.
  - La base de datos guarda rutas **relativas** a la biblioteca.
  - Antes de copiar se validan la extensión, el tipo real (firma del archivo) y el tamaño. Nunca se ejecutan los archivos importados. Se previene el path traversal.
  - Los archivos se muestran con el protocolo de recursos de Tauri (`convertFileSrc`), con el `scope` limitado a la biblioteca.
- **Implementado:** protocolo propio asíncrono `aula://<id>` (`http://aula.localhost/<id>` en Windows) con soporte de `Range`. Las respuestas parciales son de 4 MB como máximo, así que un video nunca se carga entero en memoria. La ruta interna nunca llega a la interfaz.
- **A verificar en Windows:** que adelantar y retroceder en videos grandes funcione bien en WebView2.

## ADR-06 — Preguntas con celular: servidor `axum` embebido, bajo demanda

- **Estado:** Aceptada e implementada (`crates/aula-core/src/live.rs`)
- **Contexto:** Los alumnos deben responder desde el navegador del celular, sin instalar nada y sin Internet.
- **Decisión:**
  - Un servidor HTTP + WebSocket con `axum` dentro del propio proceso de la aplicación (sobre el runtime `tokio` que ya usa Tauri). Se inicia **solo** al activar la actividad y se detiene al terminarla.
  - Escucha en un puerto fijo configurable (propuesto: 47800, con alternativa automática si está ocupado). **Rechaza** cualquier origen que no sea una dirección de red privada.
  - La página del alumno (`student-web/`) es TypeScript sin framework, pesa menos de 100 KB y va **embebida en el binario** (`rust-embed`), sin CDN.
  - Acceso con el código de la clase (4 dígitos por sesión) más una ficha por dispositivo. Límites de conexiones, tamaño de mensaje y largo de apodo.
  - Los mensajes hacia los celulares usan `StudentQuestionView` (sin la respuesta correcta). La corrección llega solo en el mensaje `reveal`.
  - El QR se genera en SVG con el crate `qrcode`. La IP local se detecta con `local-ip-address`, con preferencia por la interfaz WiFi.
- **Descartado:**
  - **Servicio en la nube** (Kahoot y similares): requiere Internet y saca datos del aula.
  - **App nativa para los alumnos**: obliga a instalar algo.
  - **mDNS (`aula.local`)**: no es confiable en Android.
- **Consecuencias:** Al primer uso aparece el aviso del firewall de Windows (se documenta). Se depende de que la red permita la comunicación entre dispositivos (de ahí la prueba previa y la recomendación de un router propio).

## ADR-07 — Tipos compartidos generados desde Rust (`ts-rs`)

- **Estado:** Aceptada (`ts-rs` 12; `npm run types`)
- **Decisión:** Los DTO de los comandos y eventos se definen en Rust y se generan como tipos de TypeScript en `src/types/generated/`. Así el frontend nunca usa un campo que Rust no envía.
- **Alternativa:** `tauri-specta`, si su versión estable para Tauri 2 está madura al momento de implementarlo.

## ADR-08 — Instalador NSIS por usuario, compilado en GitHub Actions

- **Estado:** Aceptada. El modo de WebView2 se decide en el Hito 7.
- **Contexto:** El desarrollo se hace en un contenedor Linux en la nube; hay que entregar un instalador para Windows.
- **Decisión:**
  - Un workflow en `windows-latest` que ejecuta los tests y compila el instalador **NSIS** (`-setup.exe`) en modo `currentUser`, sin necesidad de permisos de administrador. El instalador queda como artefacto descargable.
  - Modo de WebView2: Windows 11 y Windows 10 actualizado ya lo traen. Se decidirá entre `embedBootstrapper` (instalador pequeño, pero necesita Internet si falta WebView2) y `offlineInstaller` (unos 130 MB más, sin Internet), según el PC del profesor.
- **Pendiente:** firma de código para evitar el aviso de SmartScreen (tiene costo; se evalúa para la versión final).

## ADR-09 — Secretos de la IA en el almacén seguro de Windows

- **Estado:** Aceptada (crate `keyring` 4, modo `v1`)
- **Decisión:** La clave de Gemini se guarda con el crate `keyring` (Administrador de credenciales de Windows). Nunca va en SQLite, ni en archivos de configuración, ni en logs, ni en el frontend.

## ADR-10 — Interfaz sin kit de componentes pesado

- **Estado:** Aceptada
- **Decisión:** Componentes base propios (botón, tarjeta, diálogo, aviso, lista ordenable) con variables CSS para los temas claro y oscuro. Iconos SVG con una librería que permita importar solo los iconos usados (por ejemplo, `lucide-vue-next`), a confirmar en el Hito 1.
- **Consecuencias:** Menos dependencias, control total del tamaño de los botones y del contraste, y una carga más rápida.

## ADR-11 — Código en inglés, interfaz en español

- **Estado:** Aceptada
- **Decisión:** Identificadores, tablas y archivos en inglés. Todos los textos visibles en `src/texts/es.ts` (y equivalentes en `audience/` y `student-web/`), con el vocabulario del Plan maestro (sección 3). No se agrega `vue-i18n` mientras haya un solo idioma.

## ADR-12 — Núcleo independiente de Tauri y puente de pruebas

- **Estado:** Aceptada
- **Contexto:** El desarrollo se hace en la nube, sin Windows ni proyector, y hay que probar la aplicación completa de forma automática.
- **Decisión:**
  - Toda la lógica vive en `crates/aula-core`, sin dependencias de Tauri. Expone `api::dispatch(comando, argumentos)` y tres interfaces: `EventSink`, `WindowHost` y `SecretStore`.
  - `src-tauri` implementa esas interfaces para Windows.
  - `crates/aula-bridge` las implementa por HTTP/WebSocket para ejecutar la **misma interfaz** (compilada con `--mode bridge`) en Chromium con Playwright. También permite simular la conexión y desconexión de monitores.
- **Consecuencias:** Las pruebas de extremo a extremo ejecutan el código real del núcleo. El puente no forma parte del instalador.

## ADR-13 — TypeScript 6.0 en lugar de 7.0

- **Estado:** Aceptada
- **Contexto:** TypeScript 7.0 (la versión nativa) ya no ofrece la API de JavaScript (`ts.createProgram`) que necesita `vue-tsc` 3.3. Era un riesgo previsto en el plan.
- **Decisión:** Se fija `typescript@6.0.3`. Se revisará cuando `vue-tsc` admita TypeScript 7.

## ADR-14 — Papelera mediante `deleted_at` y notas en cada parte

- **Estado:** Aceptada
- **Decisión:** En lugar de una tabla `trash` con copias, cada entidad tiene una columna `deleted_at`: restaurar es quitar la marca, y lo que lleva más de 30 días se purga al abrir la aplicación. Las notas privadas se guardan en `classes.notes` y en `class_blocks.notes`, en lugar de una tabla `private_notes`.

## ADR-15 — PowerPoint: conversión con los programas instalados

- **Estado:** Aceptada
- **Contexto:** Los profesores ya tienen sus clases en PowerPoint. Pedirles que exporten a PDF es un paso más que pueden olvidar.
- **Decisión:** Al agregar un `.pptx`, `.ppt`, `.ppsx`, `.pps` u `.odp`, Aula Digital lo convierte a PDF con, en este orden:
  1. **Microsoft PowerPoint**, automatizado por COM desde PowerShell, en Windows. Las rutas se pasan por variables de entorno, sin ventana visible. Si el profesor tiene otras presentaciones abiertas, PowerPoint no se cierra.
  2. **LibreOffice**, sin interfaz y con un perfil temporal propio.
  - Se trabaja sobre una copia temporal, con un límite de 3 minutos.
  - El material se identifica por el hash del archivo **original**, así no se convierte dos veces.
- **Descartado:** un convertidor propio o una librería de renderizado de PPTX (fidelidad baja, tamaño grande) y servicios en línea (requieren Internet y sacan el archivo del equipo).
- **Consecuencias:** se pierden animaciones, transiciones y videos incrustados; se avisa al profesor. Si no hay ningún programa, el mensaje explica cómo exportar a PDF.

## ADR-16 — Diapositivas propias con diseños fijos

- **Estado:** Aceptada
- **Contexto:** El profesor quiere crear presentaciones sin salir de la aplicación. Un editor tipo PowerPoint sería lento de usar y de construir, y el plan original lo excluía.
- **Decisión:**
  - Nuevo tipo de material `slides`, con su contenido en JSON (`resources.content_json`, migración v2) y **5 diseños fijos**: portada, título y viñetas, imagen y texto, idea clave y comparar. Hay 3 estilos.
  - La proyección usa la variante `AudienceStage::Slide` con `PublicSlide`, **sin campo de notas**. Las notas viajan solo en `SessionView.slideNotes`.
  - El editor muestra la vista previa con el mismo componente del proyector.
- **Migración v2:** SQLite no permite cambiar un `CHECK`, así que se reconstruye la tabla con el procedimiento oficial: claves foráneas desactivadas durante la migración, `foreign_key_check` al final y copia previa automática.

## ADR-17 — Demostración en una base de datos aparte, que se borra al salir

- **Estado:** Aceptada
- **Contexto:** Hay que poder mostrarle la aplicación al profesor llena de contenido (clases, preguntas, resultados) y, después, dejarla limpia, sin rastros de la demostración y sin riesgo para sus clases. Marcar las filas de ejemplo y borrarlas una por una es frágil (clases dictadas, archivos, papelera, ajustes…).
- **Decisión:**
  - `Core::demo_start` cambia la conexión y las rutas en uso a una **carpeta aparte** (`<datos>/demostracion`, con su base SQLite y su biblioteca). Copia los ajustes del profesor (tema, WiFi, puerto) para que todo se vea igual. `Core::demo_stop` vuelve a la base del profesor y **borra la carpeta entera**.
  - Las rutas pasan a ser `Core::paths()` (antes un campo fijo); las del profesor quedan en `Core::home`.
  - Si se cierra la aplicación durante la demostración, se sale de ella al cerrar (antes de la copia automática, que así es de los datos del profesor) y, por si acaso, `Core::open` borra los restos.
  - Mientras dura, no se permiten las copias de seguridad ni cambiar la clave de Gemini (son del profesor). Con una clase real en curso no se puede abrir.
  - El contenido (`crates/aula-core/src/demo.rs`) se arma con las mismas funciones que usa el profesor. Sus archivos (dos PNG, un PDF y un video **WebM**, unos 220 KB) van dentro del ejecutable con `include_bytes!` y se generan con `scripts/make-demo-assets.mjs`. Es genérico y no reproduce normativa de ningún país.
  - La interfaz vuelve a cargar todas las pantallas al entrar o salir (`ui.dataVersion` como `key` del `RouterView`).
  - El video (`npm run demo:video`) se graba con Playwright y se compone con ffmpeg. Para grabarlo en un equipo sin WiFi, el puente de pruebas acepta `--wifi-simulado`; la aplicación de escritorio no tiene esa opción.
- **Consecuencias:** los datos del profesor nunca se leen ni se modifican durante la demostración, y salir es borrar una carpeta. El instalador crece unos 220 KB.

## ADR-18 — Normativa: traer artículos desde la fuente oficial, sin copiar servicios de suscripción

- **Estado:** Aceptada
- **Contexto:** Copiar artículo por artículo es lento. El profesor quiere buscar la norma, elegir los artículos y tener versiones resumidas, como en Transiteca. El documento original prohíbe dos cosas: copiar de Transiteca u otros servicios protegidos, e inventar legislación.
- **Decisión:**
  - **El texto viene siempre de la fuente oficial que elige el profesor.** Hay tres caminos:
    - La dirección de la página o del PDF oficial: se descarga solo cuando él lo pide, con un límite de 25 MB.
    - Un PDF local: su texto se lee con pdf.js en la interfaz.
    - Texto pegado.
  - «Buscar en Internet» solo abre el navegador con la búsqueda; la aplicación no recorre sitios.
  - Las direcciones de **Transiteca** se rechazan con una explicación.
  - `lawtext::split_articles` separa los artículos sin dependencias nuevas: encabezados con mayúscula seguidos de un signo, capítulos como categoría y, si el índice repite un número, se queda el texto más largo.
  - Todo lo traído se guarda **«Pendiente de validación»**, aunque se pida otra cosa.
  - **Resumen (migración v3):** `legal_articles.summary` y `summary_status` (none/draft/approved).
    - La IA propone un borrador (`summarize_article`, basado solo en el texto del artículo).
    - Solo un resumen que el profesor marcó como revisado viaja al proyector (`AudienceStage::Article.summary`).
    - El texto oficial no se modifica.
- **Consecuencias:** la IA nunca es la fuente del texto legal, solo resume lo que el profesor trajo. La separación depende del formato de la norma. Si no encuentra artículos, se puede pegar el texto o recortarlo a mano.


## ADR-19 — Temas de los materiales en una tabla aparte, comparados sin tildes

- **Estado:** Aceptada
- **Contexto:** con muchos materiales, el profesor necesita agruparlos por tema («Señales», «Técnica 1») para encontrarlos rápido en Materiales y al armar una clase. Escribirá el mismo tema de formas distintas («SEÑALES», «tecnica 1»).
- **Decisión:**
  - **Migración v4:** tabla `resource_tags (resource_id, tag, tag_key)`, con `ON DELETE CASCADE` y un índice por `tag_key`. Un material tiene hasta 12 temas de hasta 40 caracteres.
  - `tag_key` se calcula en Rust: minúsculas y vocales sin tilde, conservando la Ñ. No se usa `COLLATE NOCASE` porque SQLite solo ignora mayúsculas en letras sin tilde («SEÑALES» ≠ «Señales»).
  - Si un tema ya existe con otra escritura, se reusa la que ya tiene (`resources.setTags`). La interfaz aplica la misma regla (`src/lib/tags.ts`) para sugerir y para no repetir.
  - `resources.list` acepta `tag` y su búsqueda también encuentra por tema. `resources.tags` devuelve cada tema con la cantidad de materiales, sin contar los de la papelera.
  - Con un tema elegido en Materiales, lo que se agrega queda en ese tema.
- **Consecuencias:** no hay que crear ni administrar los temas aparte: existen mientras algún material los use. Renombrar un tema en todos los materiales a la vez queda para más adelante.

## ADR-20 — Importar un PowerPoint o PDF al editor de diapositivas, y la IA sobre esas diapositivas

- **Estado:** Aceptada
- **Contexto:** el profesor ya tiene sus clases en PowerPoint. Quiere traerlas al editor de diapositivas, mezclarlas con diapositivas propias y que la IA lo ayude a mejorarlas. Sus diapositivas tienen imágenes (señales) que no deben perderse. La IA no debe agregar datos ni normas.
- **Decisión:**
  - **Diseño «Página original»** (`SlideLayout::Page`, con `pdfId` y `pdfPage`):
    - Muestra una página del PDF (o del PowerPoint convertido) con el mismo visor que la proyección de un PDF.
    - Al proyector solo llegan esos dos datos; nunca el texto ni las notas.
    - Si el PDF o una imagen va a la papelera, la diapositiva conserva la referencia, muestra un aviso y la presentación se sigue guardando. Antes, una imagen borrada impedía guardar.
  - **Importar** (`ImportSlidesDialog`), de tres formas:
    1. Igual que el original: sin leer texto, funciona sin IA ni Internet.
    2. Como texto editable (`src/lib/pageSlides.ts`, sin IA): el texto se lee con pdf.js en la interfaz. Se mira todo el documento para quitar encabezados, pies y números de página repetidos. Las páginas sin texto se traen como página original.
    3. Que la IA las ordene: la acción `slides` recibe el texto por página. El pedido dice «Usa SOLO la información del material del profesor» y no agregar datos, cifras, multas ni normas.
  - **Mejorar con IA** (acción `improve_slide`): devuelve una sola diapositiva, con el mismo contenido y la ortografía corregida. El profesor ve la propuesta y elige: reemplazar la actual (sus notas se conservan), agregarla como nueva o descartarla.
  - **Consentimiento:** con la IA en línea (Gemini) se pide antes de enviar. Al importar, con una casilla que nombra las páginas. Al mejorar una diapositiva, con una ventana de confirmación. La IA local no lo pide. `useAi` reúne la comprobación (y elige el modelo si falta), el consentimiento y la cancelación.
  - Pasar de una presentación o clase a otra con la misma pantalla (por ejemplo, al duplicar) la vuelve a cargar: el `RouterView` usa como clave el identificador de la ruta. Antes, el editor seguía mostrando la anterior.
- **Consecuencias:** las diapositivas importadas tal cual dependen del PDF de Materiales, que se respalda con la copia de seguridad como cualquier material. Lo que hace la IA siempre es un borrador que el profesor revisa.

## ADR-21 — Pantallas al día, con nombre, y ventanas que se cierran

- **Estado:** Aceptada
- **Contexto:** al arrastrar la ventana de Aula Digital a otra pantalla, Ajustes seguía mostrando la pantalla anterior como «Mi pantalla» hasta cambiar de menú. Las pantallas solo se distinguían por «Pantalla 1 · 1920×1080».
- **Decisión:**
  - **Vigilancia de pantallas:** Tauri revisa cada segundo qué pantallas hay y en cuál está Mi pantalla (antes, cada 2 s y solo si se conectaba o desconectaba una).
  - **Lista en vivo:** el núcleo guarda la última lista y la envía en `PrivateView.monitors`. Todas las pantallas de la interfaz (`useMonitors`) la ven al momento.
  - **Si Mi pantalla cae en la pantalla del proyector,** `on_monitors_changed` mueve la pantalla de alumnos a otra: la habitual o la primera libre.
  - **Nombres:** se guardan en `Settings.monitorNames` por identificador, con un máximo de 20 y 40 caracteres cada uno, mediante `projection.rename`. Se muestran como «Proyector del aula (Pantalla 2 · …)».
  - **«Probar aquí» sin clase:** la pantalla de alumnos muestra «Pantalla de alumnos» y ese nombre.
  - **Ventanas (`Modal`):** `closable` no tenía valor por defecto, y Vue toma un booleano ausente como `false`. Por eso ninguna ventana mostraba la X ni se cerraba con Esc. Ahora `closable` es verdadero por defecto, y Esc cierra solo la ventana de encima. Un clic afuera no cierra, para no perder lo escrito.
- **Consecuencias:** el identificador de una pantalla depende de su nombre en Windows y de su posición. Si se reordenan las pantallas en Windows, hay que volver a ponerles nombre.

## ADR-22 — Normativa vigente como un código de consulta, sin copiar servicios de suscripción

- **Estado:** Aceptada
- **Contexto:** el profesor quiere consultar y proyectar la norma como lo hace en Transiteca. Eso incluye ver cómo se actualizó cada artículo («modificado por la Ley … de 2016»), los numerales en bloques, los favoritos y las infracciones con su multa. El documento original prohíbe copiar Transiteca e inventar legislación.
- **Decisión:**
  - **La fuente es el texto vigente consolidado que publica la fuente oficial,** que ya trae las notas de modificación. Lo trae el profesor por su dirección, su PDF o pegándolo (ADR-18).
  - **Notas de modificación:** `lawtext` las reconoce cuando citan una norma con su número y su inicio parece de nota («Artículo…», «Numeral…», «Modificado…»). Pueden venir entre «< >», entre paréntesis o en su propia línea.
    - Las «Notas de Vigencia» aportan la fecha de publicación.
    - Se omiten la jurisprudencia, las concordancias y la «Legislación anterior». Un encabezado con el número de un artículo ya visto es el texto viejo.
  - **Migración v5:**
    - `legal_articles.modifications` (una nota por línea) y `favorite`.
    - Tabla `infractions` con código, texto, `smldv`, `uvb`, inmovilización, referencias, explicación del profesor, notas, favorito y validación.
    - Al traer de nuevo una infracción, se conservan su explicación y sus referencias.
  - **Multa en pesos:** `smldv` o `uvb`, multiplicado por los valores del año que escribe el profesor (`Settings.fineUvbValue`, `fineSmldvValue`, `fineValuesYear`). Si hay UVB, manda la UVB. Sin esos valores no se muestra ningún monto: la app no trae ni inventa valores que cambian cada año.
  - **Cómo se dibuja:** `shared/lawFormat.ts` separa el texto inicial, los numerales y los parágrafos. `ArticleBody.vue` los muestra igual en Normativa y en el proyector (`AudienceStage::Article.modifications`).
- **Consecuencias:** la calidad depende de que el texto oficial marque bien sus notas. Lo traído queda «Pendiente de validación» y se puede corregir a mano (campo «Cómo se actualizó»). Las infracciones todavía no se agregan a una clase como parte proyectable.

## ADR-23 — Textos de un PowerPoint editables sobre su diseño, y de vuelta a .pptx

- **Estado:** Aceptada
- **Contexto:** al importar un PowerPoint «igual que el original», sus páginas eran imágenes y no se podían editar. «Que la IA las ordene» sí permitía editar, pero cambiaba todo al diseño de Aula Digital y se perdía el diseño del profesor. El profesor quiere editar como en PowerPoint o LibreOffice Impress, sin perder el diseño.
- **Decisión:**
  - **Se guarda el .pptx original** junto al PDF (migración v6: `source_rel_path`). Si ya estaba (mismo archivo), se le agrega al volver a importarlo.
  - **`pptx.rs`** lee con quick-xml cada cuadro de texto de las diapositivas visibles (las ocultas no salen en el PDF):
    - posición, giro y rotación de los grupos;
    - tamaño de letra con el ajuste automático;
    - color (tema, `clrMap`, brillo y sombra);
    - fuente (`+mj-lt` y `+mn-lt` del tema), negrita, alineación, anclaje vertical y márgenes.

    Lo que el cuadro no define se toma, en este orden, del diseño, del patrón, de los estilos del patrón y del estilo de la presentación.
  - **Fondo sin textos:** se convierte con PowerPoint o LibreOffice una copia sin los textos de las formas (`strip_text`). Se guarda en caché (`bg_rel_path`, `layout_json`) y se sirve como `<id>~fondo`.
  - **Cómo se dibuja (`SlideView`):**
    - La página original queda debajo, tal cual.
    - Donde un texto cambió, un recorte del fondo sin textos (un `clipPath` con los rectángulos, que contemplan el giro) borra el original y encima va el texto nuevo, con la letra de la diapositiva en `cqh`.
    - Lo que no cambió se ve con la tipografía original.
    - Al proyector solo van los textos cambiados (`PublicSlide.texts`, `bgId`, `aspect`).
  - **Editor:** cada texto se toca y se escribe ahí mismo (`contenteditable`), o en el panel, donde «Restaurar» vuelve al original.
  - **IA que conserva el diseño:** la acción `improve_texts` recibe los textos con su `id` y devuelve los mismos `id`. Se descartan los cuadros inventados y los textos mucho más largos. Al importar, «Que la IA mejore los textos» la usa en cada diapositiva. Las opciones que cambian el diseño lo dicen («Cambia el diseño»).
  - **Descargar como PowerPoint:** `apply_texts` escribe los textos nuevos en una copia del .pptx original. Conserva el formato del primer párrafo y de la primera letra de cada cuadro. Todo lo demás del archivo queda igual (imágenes, animaciones, notas), así que se sigue editando en PowerPoint o Impress.
  - **Una sola tarjeta en Materiales** (migración v7, `source_only`): el PowerPoint traído desde el editor queda dentro de la presentación. No se lista aparte mientras una presentación viva lo use; si se borra la presentación, vuelve a verse. Agregado a mano en Materiales, se ve siempre. El editor lo pide con `includeSources`.
- **Consecuencias:**
  - No es un editor completo de PowerPoint: no se mueven imágenes ni formas, y las tablas, los gráficos y SmartArt quedan como diseño.
  - Si la letra del PowerPoint no está instalada, el texto cambiado usa una parecida.
  - La primera vez hay una conversión más, de unos segundos.

## ADR-24 — Guías de estudio (el manual oficial) separadas por su índice

- **Estado:** Aceptada
- **Contexto:** el profesor propuso cargar el «Manual de referencia para la conducción de vehículos» (Ministerio de Transporte y ANSV, PDF de 129 páginas) como base de Normativa. El manual no está escrito por «Artículo N», sino por secciones numeradas, y en el PDF el número queda pegado después del título («La licencia de tránsito1.2.1.»), solo en otra línea o con un título distinto del índice. El mismo manual dice que no reemplaza la norma y pide no alterarlo; sus recursos educativos no se pueden explotar con fines comerciales ni integrar en obras derivadas.
- **Decisión:**
  - **`guidetext::split_sections`** sigue el **índice**: busca la primera serie de títulos numerados en orden (1 → 1.1 → 1.2.1 → 2…), con poco texto entre medio, y toma los títulos sin número del principio y del final (Presentación, Glosario). Une los títulos partidos en dos líneas y quita los números de página (con puntos guía o solos). Luego busca cada sección en el texto, en orden: primero por su número con su título cerca; las que faltan (título distinto en el texto), por su número entre la anterior y la siguiente. Sin índice, usa los títulos numerados del texto.
  - Se quitan los números de página y los números sueltos de las listas. El texto no se cambia en nada más.
  - El **glosario** se separa en términos («Adelantamiento. Maniobra…»), cada uno con su página.
  - **Página de cada sección:** `extractDocumentText` empieza cada página con `\f`, así que cada sección (y cada artículo traído de un PDF) sabe su página.
  - **Fuente tipo guía** (migración v8: `legal_sources.kind`, `resource_id`; `legal_articles.page`, `position`). Se muestra en el orden del documento, con «Sección 1.2.1» o «Capítulo 3», la nota «no reemplaza la norma» y **Ver en el PDF · pág. N**. En el proyector y en las preguntas se usa la misma etiqueta. El texto de una sección puede ser largo (hasta 120 000 caracteres), y la IA recibe más texto cuando se eligen pocas secciones.
  - **«Traer artículos»** decide solo si el documento es una ley o una guía (gana el que encuentra más), y el profesor puede cambiarlo.
  - **El manual no se incluye en el instalador ni en el repositorio.** El profesor lo carga desde su copia del PDF oficial. La prueba usa un manual inventado con la misma forma. *(Cambió en la versión 1.2.0: ver ADR-30.)*
- **Consecuencias:**
  - Con el manual real salen todas sus secciones (44 con texto) y unos 100 términos del glosario.
  - Las tablas se leen desordenadas en texto: para eso está «Ver en el PDF».

## ADR-25 — Actualizador de versiones firmado, decidido por el profesor

- **Estado:** Aceptada
- **Contexto:** el profesor instala Aula Digital una vez y debe recibir las versiones nuevas sin volver a instalar a mano, sin perder datos y sin interrupciones en clase.
- **Decisión:**
  - **`tauri-plugin-updater`**, llamado solo desde Rust (la ventana no recibe permisos nuevos). Descarga `latest.json` de la página de versiones (`releases/latest/download`) y comprueba la firma (minisign) con la clave pública de `tauri.conf.json` antes de instalar. En Windows instala en modo `passive`, para el usuario actual, sin pedir administrador.
  - **En el núcleo, `update.rs`** con el trait `AppUpdater`: Tauri usa el actualizador real y el puente de pruebas lo simula (`/test/update`). Comandos: `update.version`, `update.check`, `update.install`, `update.progress`.
  - **Instalar** se niega durante una clase. Antes sale de la demostración, detiene la red local y guarda una **copia de seguridad automática**. Guarda las novedades (`whatsNewVersion`, `whatsNew`) para mostrarlas una vez al volver a abrir.
  - **La interfaz** busca al abrir, si `checkUpdates` (activo por defecto) y hay Internet. Sin conexión no molesta. El aviso no aparece en clase ni en la demostración; el profesor ve qué trae y decide.
  - **Publicar** (`.github/workflows/version.yml`): al fusionar en `main` con un número de versión nuevo, `tauri-action` compila el instalador y crea la versión con las novedades de `docs/NOVEDADES.md`. Firma solo si existe el secreto `TAURI_SIGNING_PRIVATE_KEY`; si no, publica el instalador sin `latest.json`. El repositorio de las versiones se puede cambiar (`AULA_REPO_VERSIONES`) porque las copias instaladas deben descargar sin iniciar sesión.
- **Consecuencias:**
  - La clave privada vive solo en los secretos de GitHub (y en la copia de quien publica). Si se pierde, las copias instaladas no aceptan versiones firmadas con otra clave: habría que reinstalar una vez.
  - Las copias instaladas buscan en la dirección con la que se compilaron. Cambiarla exige reinstalar una vez.
  - La prueba `release.test.ts` comprueba que el número de versión coincida en todas partes y que tenga sus novedades.

## ADR-26 — Sugerencias que se guardan en el equipo y se envían cuando el profesor quiere

- **Estado:** Aceptada
- **Contexto:** el profesor necesita una forma sencilla de pedir mejoras o contar problemas a quien le instaló la aplicación, sin cuentas ni servidores, y funcionando sin Internet.
- **Decisión:**
  - **Tabla `suggestions`** (migración v8) con tipo (idea, problema, pregunta), texto, versión de la app y fecha de envío. Se ven en **Ayuda → Sugerencias**, que también está en el menú.
  - **Se envían cuando el profesor quiere,** todas en un solo mensaje con la versión: por WhatsApp (`wa.me`) o correo (`mailto:`) si el instalador trae el destino, o copiando el texto. Quedan marcadas como enviadas.
  - **El destino no va en el código:** se toma al compilar el instalador de las variables de GitHub `AULA_SUGERENCIAS_WHATSAPP` y `AULA_SUGERENCIAS_CORREO` (`VITE_SUGERENCIAS_*`). Sin ellas, solo se copia el texto.
- **Consecuencias:**
  - No hay envío automático ni datos que salgan del equipo sin un clic del profesor.
  - Lo que se escriba durante la demostración se borra con ella.


## ADR-27 — Navegador de la clase: una ventana real, movida entre las dos pantallas

- **Estado:** Aceptada. **Nada de esto se ha ejecutado en Windows ni en WebView2** (ver «Lo que no está comprobado»).
- **Contexto:** el profesor pidió que los videos de Facebook, TikTok y demás plataformas, y cualquier página web (una búsqueda, un mapa, una página oficial), se vean en la pantalla de alumnos sin mostrar otra ventana, manejados desde Mi pantalla. Solo YouTube y Vimeo ofrecen un reproductor para incrustar que se pueda manejar; las demás plataformas no, y una página cualquiera no se deja meter en un marco.
- **Decisión:**
  - **Una sola ventana de verdad, con la etiqueta `navegador`,** creada con la API estable de Tauri (`WebviewWindowBuilder` + `WebviewUrl::External`). Tiene tres lugares: oculta; «solo para mí» (ventana normal en la pantalla del profesor, sin sonido); y proyectada (pantalla completa y siempre encima sobre el proyector, tapando la ventana `audience`, con sonido). Es siempre la misma ventana: al cambiar de lugar la página no se recarga.
  - **Debajo queda siempre la ventana `audience`** con una tarjeta hecha por la aplicación (`AudienceStage::WebPage`: título del material, nombre del sitio, tipo y estado). Pase lo que pase con la ventana del navegador, los alumnos terminan viendo algo que la aplicación controla.
  - **Un único punto decide dónde está la ventana:** la función pura `browser::browser_want(estado de la clase)`, que `Core::publish()` llama al final de cada cambio de estado. Como ocultar con B, la pantalla de espera, la pausa, «Siguiente», terminar la clase y la desconexión del proyector ya terminaban en esa publicación, ningún camino puede dejar una página a la vista o sonando. `settle_browser` cierra además la página que ya no corresponde (otro punto, clase terminada, navegador apagado).
  - **El núcleo habla con un trait, `BrowserHost`** (`platform.rs`), como ya hacía con las ventanas y el actualizador. Por defecto es `NoBrowser` (todo queda como antes). La aplicación instala `TauriBrowser` (`src-tauri/src/navegador.rs`) y el puente de pruebas, un navegador simulado que anota lo pedido (`/test/browser`).
  - **En la aplicación, un actor en su propio hilo es el único que toca la ventana.** `apply` y `command` solo le dejan un mensaje: Tauri advierte que crear una ventana dentro de un comando síncrono o de un manejador de sucesos bloquea la aplicación en Windows. El núcleo nunca llama al anfitrión con el candado de la clase o de la base de datos tomado, y el anfitrión nunca llama al núcleo desde dentro de `apply`.
  - **Un guion inyectado** (`src-tauri/js/aula-nav.js`) en cada documento y en cada marco: un documento nuevo no suena ni reproduce nada hasta que la aplicación lo diga; «solo para mí» es sin sonido; «solo el video» agranda el video principal y oculta lo demás; al terminar el video nada más arranca solo; las teclas B, «.», AvPág y RePág llegan a la aplicación aunque el foco esté en la página; no hay ventanas nuevas ni diálogos que bloqueen. La aplicación le pregunta cada 250 ms (`eval_with_callback`); no existe ningún canal de la página hacia la aplicación. El guion solo obedece a quien conoce la clave de esa ventana y solo cuenta teclas reales (`isTrusted`).
  - **Videos de otras plataformas en la misma ventana,** en «solo el video». `online_video::classify` reconoce Facebook, TikTok, Instagram, Google Drive, Twitch, Dailymotion, X y sus enlaces cortos, y arma las formas de abrir cada uno (primero el reproductor del sitio, después la dirección pegada). YouTube, Vimeo y los archivos de video siguen con el reproductor incrustado de siempre. Hay un solo detector, en el núcleo: el de TypeScript se eliminó.
  - **Nada se abre solo.** El profesor pulsa «Mostrar a los alumnos», «Ver solo yo» o «Reproducir». Antes de abrir, el núcleo comprueba que se llega al sitio (`http_preflight`, 4 segundos, solo `https://sitio/`): sin Internet no aparece ninguna ventana, sino el mensaje en las dos pantallas.
  - **Perfil propio** (`…/navegador-web`): no comparte cookies con las ventanas de la aplicación ni con el Chrome o el Edge del profesor, y se borra desde Ajustes. No entra en las copias de seguridad.
  - **Sin permisos:** ninguna capacidad de Tauri nombra `navegador`, no se agregó `remote` y la ventana `audience` no recibió comandos nuevos. La ventana solo puede ir a la web pública (`browser::allowed_url`: `http`/`https`, sin usuario en la dirección, nunca `localhost` ni este equipo, que en Windows son la propia aplicación). Descargas, cámara, micrófono, ubicación y avisos: siempre no.
  - **Privacidad:** a la pantalla de alumnos solo llegan el título del material, el nombre del sitio, el tipo y el estado. La dirección completa, el título de la página y lo que el profesor escribe viajan solo en `PrivateView`. La foto de lo proyectado existe únicamente mientras se proyecta y solo la recibe `main`.
  - **Interruptor de emergencia:** Ajustes → «Mostrar páginas web dentro de la aplicación» (activo por defecto). Apagado, el núcleo se comporta como con `NoBrowser`: los enlaces se abren en el navegador del computador, como en la versión 1.0.
  - **`link_opts` por enlace** (migración v9): «Cómo abrirlo» (automático, como video, como página, fuera de la aplicación) y la forma de abrir el video que funcionó.
- **Descartado:**
  - **Vista hija dentro de `audience`** (`unstable` de Tauri): cambia cómo se crean las ventanas que ya funcionan en Windows y en Linux no respeta su tamaño, así que no se podía probar aquí.
  - **Una ventana gemela para el profesor:** es otra sesión; el contenido, los avisos y lo escrito no coinciden con lo que ven los alumnos.
  - **Compartir la pantalla con `getDisplayMedia`:** pide permiso cada vez y depende de la captura para la imagen del proyector.
  - **Más reproductores incrustados en la pantalla de alumnos:** exige abrir la CSP a cada plataforma y un guion de terceros junto a la ventana que tiene permisos.
- **Consecuencias:**
  - Los alumnos ven la página de verdad (imagen, video y sonido reales). Lo que puede fallar en un Windows no probado es la comodidad del profesor (la foto, el clic sobre la foto), y cada cosa tiene un piso: los botones, el ratón sobre el proyector y «Traer a mi pantalla».
  - En un ensayo sin proyector, la página se ve en una ventana aparte en la pantalla del profesor, no dentro del recuadro.
  - `tauri` queda fijado en `~2.12`: los extras de cada motor (`navegador_win.rs`, `navegador_linux.rs`) usan tipos de `webview2-com` y `webkit2gtk` que pueden cambiar en una versión menor.
  - No entró en esta versión: entrada real por el protocolo DevTools, «Escribir en la página», prueba de humo en Windows dentro de CI y el reproductor documentado de TikTok.
- **Lo que no está comprobado:** todo lo de Windows. Dos ventanas a pantalla completa sobre el proyector, el foco después de mostrar, el silencio nativo, el resultado de la carga, las teclas del presentador, la foto (`CapturePreview`), el rechazo de descargas y un segundo perfil de WebView2 solo se comprobaron de tipos (`tools/tipos-windows`). El anfitrión y el guion sí se ejecutan en Linux (WebKitGTK, un monitor: `tools/humo-navegador`) y el guion en Chromium. Ningún sitio real (Facebook, TikTok, Google) se abrió desde las pruebas. La lista manual está en `docs/PRUEBAS.md`.

## ADR-28 — `aula://` solo para las páginas de la aplicación, y páginas que no se dejan enmarcar

- **Estado:** Aceptada. Vale con o sin el navegador de la clase. Sin ejecutar en Windows.
- **Contexto:** el protocolo `aula://` entregaba cualquier material a cualquier vista web, con `Access-Control-Allow-Origin: *`. Un reproductor de YouTube o Vimeo incrustado en la pantalla de alumnos (o en Mi pantalla durante un ensayo) es una página de otro sitio dentro de una ventana con permisos: podía pedir materiales si conocía su identificador. Además, ese mismo marco podía a su vez enmarcar una página de la aplicación, que tendría origen local y la etiqueta de una ventana con permisos.
- **Decisión:**
  - **`aula://` exige dos cosas** (`navegador::aula_access`): la **etiqueta** de la ventana (`main` o `audience`; la ventana `navegador`, nunca) **y** el **origen** de la petición: vacío (peticiones sin CORS: `<img>`, `<video>`) o el de la aplicación (`tauri://localhost`, `http://tauri.localhost`, `https://tauri.localhost`; el servidor de desarrollo solo en `tauri dev`). Lo demás recibe 403 sin tocar el núcleo. La etiqueta sola no basta: el reproductor incrustado comparte la etiqueta, pero no el origen.
  - **Nunca `Access-Control-Allow-Origin: *`:** se devuelve el origen exacto de la aplicación (con `Vary: Origin`), y nada cuando la petición no lo trae.
  - **Lo que es solo de Mi pantalla no sale por el camino de los alumnos:** `api::serve_resource` nunca entrega la foto del navegador (`~navegador`); solo `api::serve_resource_to(…, Viewer::Main, …)`. Si un anfitrión olvida decir quién pide, el profesor se queda sin foto; los alumnos nunca la reciben.
  - **`frame-ancestors 'self'`** en la CSP (`tauri.conf.json`): ninguna página de otro sitio puede enmarcar las páginas de la aplicación.
  - **Prueba de coherencia** (`tests/unit/csp.test.ts`): `frame-src` es exactamente los reproductores que el núcleo incrusta, `script-src` es `'self'` y `frame-ancestors` sigue ahí. El navegador de la clase no agregó nada a la CSP.
- **Consecuencias:**
  - Una petición sin CORS no trae origen: un marco de otro sitio dentro de `audience` todavía podría **mostrar** (no leer) un material si adivinara su identificador, que es aleatorio.
  - En Linux se comprobó con la aplicación de humo: `fetch` (con y sin rangos), `pdf.js` e imágenes desde las páginas de la aplicación, y el rechazo a la ventana `navegador` y a un marco de otro origen. **El video de un material no se pudo comprobar en Linux** (WebKitGTK no reproduce video de un protocolo propio, tampoco antes del cambio): es el primer punto de la lista manual de Windows.

## ADR-29 — El manual en el aula: temas del índice, traer de nuevo sin duplicar y texto por pantallas

- **Estado:** Aceptada
- **Contexto:** al revisar la carga del manual oficial con el texto real (151 entradas, 106 términos del glosario) aparecieron cuatro problemas para el uso en clase. (1) En el proyector, una sección larga se achicaba hasta 2 % del alto y aun así se cortaba: no se leía y tapaba la nota de «pendiente». (2) Traer el mismo manual otra vez duplicaba todas las secciones. (3) Las secciones se agrupaban solo por capítulo, y los títulos intermedios del índice que no tienen texto propio («2.1.2. Normas de tránsito») se perdían. (4) Buscar «senal» no encontraba «Señal», y validar 250 entradas una por una no era razonable.
- **Decisión:**
  - **Texto por pantallas** (`screens.rs`). El núcleo reparte el texto de un artículo o sección en pantallas y la clase las recorre con el mismo mecanismo de las páginas de un PDF (`page_range`, «Siguiente», «Anterior», `classroom.setPage`). La cuenta usa las medidas de `stage.css` a 16:9 (alto útil, letras por renglón, relleno de los numerales como en `lawFormat.ts`). Tres tamaños de letra: grande si todo cabe, normal, y un poco más chica solo si así cabe en **una** pantalla; el texto largo va siempre con la normal. Un párrafo más largo que una pantalla se corta al final de una oración; un renglón que anuncia una lista («…:») pasa con ella. **El texto no se cambia:** solo se decide dónde termina cada pantalla (hay prueba de que entre todas está completo). Con resumen aprobado se conserva la pantalla de siempre.
  - **La pantalla se ajusta sola.** Como el proyector puede no ser 16:9 y la letra instalada puede ser más ancha, `AudienceStage.vue` comprueba si el texto cabe en su sitio y, si no, baja la letra de a 5 % (hasta 60 %). Es una red de seguridad: el reparto ya es holgado.
  - **Grupos del índice** (`guidetext::group_of`). Cada sección va bajo el título de su padre en el índice, aunque ese título no tenga texto; una sección con hijas encabeza su propio grupo. En Normativa, una guía de 16 entradas o más muestra los grupos plegados, con cuántas entradas tiene cada uno y cuántas faltan por revisar.
  - **Traer de nuevo actualiza** (`repo/legal.rs::import_articles`). Dentro de una fuente, una entrada con el mismo número (o, sin número, el mismo título sin tildes ni mayúsculas) se actualiza en su sitio: conserva su identificador y con él el resumen, el favorito y los enlaces con preguntas y clases. Solo vuelve a «pendiente» si cambió el texto. Las nuevas se insertan después de la anterior del documento. El resultado dice cuántas eran nuevas, cuántas se actualizaron y cuántas quedaron igual. El diálogo reconoce la fuente por su dirección, por su PDF (los archivos iguales no se duplican) o por su nombre.
  - **«Ya revisé todo»** (`legal.validateAll`): marca la fuente, sus artículos o secciones y sus infracciones como validados, con una confirmación. Exige que la fuente diga de dónde salió (dirección, notas o su PDF). La decisión sigue siendo del profesor: la aplicación no valida nada sola.
  - **Búsqueda sin tildes** (`db::register_functions`): función `sin_tildes()` de SQLite (rusqlite `functions`) usada en clases, materiales, preguntas, artículos e infracciones.
  - **«Para empezar» en Inicio** (`src/lib/firstSteps.ts`): cuatro pasos (traer el manual, crear la clase, preparar preguntas, dictarla) que se marcan solos con lo que ya hay en la base (`HomeSummary.guideCount`, clases, preguntas, clases dictadas). No guarda progreso propio: solo `Settings.firstStepsHidden` para quitarla. «Traer el manual» abre Normativa con el diálogo en «Desde un PDF» (`/normativa?traer=manual`). El manual no viene incluido (su licencia no lo permite): la lista solo lleva al profesor a cargar su copia.
  - De paso: la página de créditos de imágenes («116https://…») ya no entra al final de una sección, y los términos del glosario con aclaración entre paréntesis ya se reconocen.
- **Consecuencias:**
  - Con el manual real: 151 entradas (antes 146), 106 términos del glosario (antes 101); 115 entradas caben en una pantalla y las más largas ocupan decenas (la sección 2.1.4.3 tiene 40 000 letras). Para esas, la guía recomienda proyectar un fragmento o la página del PDF.
  - La cuenta de pantallas depende de medidas que también están en `stage.css`: quien cambie unas debe cambiar las otras (está anotado en los dos archivos).
  - Quedan propuestas mayores sin hacer, para decidir con el profesor: armar el curso desde el índice del manual, simulacro de examen, preguntas con imágenes y proyectar la página del PDF como parte de la clase.


## ADR-30 — El manual oficial viene con la aplicación y se carga solo la primera vez

- **Estado:** Aceptada. Cambia la última decisión de ADR-24 (el manual no se incluía).
- **Contexto:** el dueño del producto pidió desde el principio que el manual fuera la «carga base», y al probar la 1.1.0 lo confirmó: quería que el primer cargado de datos fuera el PDF con sus temas ya puestos, sin que el profesor tenga que buscarlo, descargarlo y traerlo. En la 1.0.0 y la 1.1.0 no se incluyó por una lectura prudente de los derechos del documento. Esa lectura se revisó:
  - El manual lleva «@Agencia Nacional de Seguridad Vial, Bogotá - Colombia 2026» y **no trae una licencia propia**.
  - Las tres condiciones que se citaban (sin fines comerciales, sin alterarlo, sin integrarlo en obras derivadas) están en el capítulo 3 del manual y, leídas al pie de la letra, hablan de los **Recursos Educativos Digitales** de la Escuela Virtual de la ANSV, no del manual. Se toman igual como la postura de la entidad.
  - Distribuir la copia exacta dentro del instalador es redistribuir una obra de la ANSV. Es una decisión del dueño del producto, no técnica; el repositorio y las versiones son privados hoy.
- **Decisión:**
  - **Va la copia exacta del PDF** en `src-tauri/resources/carga-inicial/` (con su huella SHA-256 en `LEEME.md`) y `carga-inicial.json`, que dice cómo se llama, quién lo publica y la nota de la fuente. Tauri lo instala junto a la aplicación (`bundle.resources`). **No va el texto ya separado**: separar por secciones se hace en el equipo del profesor, igual que si él hubiera elegido el archivo.
  - **Carga de la primera vez** (`starter.rs`, `starter.manual`, `src/lib/starter.ts`). Al abrir la aplicación, si la carga inicial no se ha hecho: el núcleo copia el PDF a Materiales con su nombre oficial y la interfaz lee su texto (pdf.js), lo separa (`legal.parseSections`) y lo guarda como guía de estudio con su emisor, su nota y su PDF (`legal.importArticles`). Corre en segundo plano, sin detener la bienvenida; avisa al terminar y el paso 1 de «Para empezar» queda listo. Con el manual real, en la prueba tardó unos 2 segundos y dejó 151 entradas en 13 temas (3 secciones quedan sin tema).
  - **Una sola vez** (`Settings.starterDone`). Si el profesor borra la guía, no vuelve sola. Si ya la tenía (el mismo PDF, por su huella, o una guía con el mismo nombre sin tildes ni mayúsculas), no se toca nada y se da por hecha: quien actualiza desde la 1.1.0 con el manual ya traído no ve duplicados; quien no lo tenía lo recibe.
  - **Sigue «pendiente de validación».** Que venga con la aplicación no lo valida: el texto se extrae del PDF y las tablas salen desordenadas. El profesor lo revisa y pulsa «Ya revisé todo».
  - **Se puede volver a cargar a mano:** «Traer artículos → Desde un PDF → Usar el manual que viene con Aula Digital» (`starter.manual` con `force`). Sirve si lo borró o si una versión nueva trae otra edición; no duplica (ADR-29).
  - **Si falla** (el PDF no se pudo leer o salieron menos de 5 secciones), no se guarda nada a medias y la carga queda pendiente: se intenta de nuevo cada vez que se abre la aplicación. El aviso «No se pudo preparar el manual…» sale **una sola vez** (`Settings.starterWarned`), para no molestar al profesor en cada apertura; el paso 1 de «Para empezar» sigue ofreciendo «Cargar el manual».
  - **Nunca en la demostración**, y sin carpeta de carga inicial todo funciona como antes (el puente de pruebas no la trae; cada prueba la pone con `/test/starter`).
  - **Respeto al documento:** el PDF no se toca, el texto no se cambia (solo números de página y de lista, como en ADR-24), la fuente dice de quién es, aclara que no reemplaza la norma y abre cada sección en su página del PDF.
- **Consecuencias:**
  - El instalador pesa unos 9 MB más (el PDF ocupa 8,6 MB y casi no se comprime).
  - **Pendiente del dueño del producto:** antes de vender la aplicación o de publicar el instalador para descarga libre, pedir a la ANSV autorización por escrito para distribuir el manual. Sin ella, se quita en dos pasos (`LEEME.md` de la carpeta) y la aplicación vuelve a pedirle al profesor su copia.
  - Una edición nueva del manual llega con una versión nueva de la aplicación, pero en los equipos que ya lo tienen no se cambia sola: no se pisa lo que el profesor ya revisó.
  - Se descartó descargarlo de la página oficial con un clic: necesitaría Internet la primera vez y una dirección estable que desde aquí no se pudo comprobar.

## ADR-31 — El manual como diccionario: usar un tema o una sección, y decir de qué página sale

- **Contexto:** con el manual ya cargado (ADR-30), el dueño del producto pidió que funcione «como un diccionario»: que el profesor solo diga «voy a usar este tema» o «voy a usar esta cosa» y que la aplicación diga de qué parte del PDF salió. Lo que había: al armar una clase, «Artículo» abría una lista plana de las 151 entradas con el nombre de la fuente, sin temas, sin texto y sin página; desde Normativa no se podía llevar nada a una clase; en el proyector solo salía el nombre de la fuente.
- **Decisión:**
  - **Desde Normativa, «Usar este tema en una clase»** (en cada tema) **y «Usar en una clase»** (en cada sección o término). Una ventana pregunta en cuál clase y en qué parte; propone la última clase que el profesor tocó y su primera parte de tipo «Tema», y permite crear la clase ahí mismo (plantilla de 90 minutos). Dice qué se lleva y de qué páginas («6 secciones · págs. 11 a 18 de «Manual…»»). Lo que ya está en esa parte no se repite.
  - **Al armar la clase, «Manual o norma»** (antes «Artículo»): empieza en el manual, por los temas de su índice (cerrados si son muchos), cada uno con cuántas entradas tiene y sus páginas, y con «Usar todo el tema». Cada entrada muestra un adelanto del texto y su página. Al buscar, el adelanto es **el trozo donde aparece la palabra**, resaltado, sin importar tildes ni mayúsculas. Si hay varias fuentes, «Buscar en:» elige una o todas.
  - **De dónde sale, siempre a la vista:** «Manual… · pág. 24» en cada elemento de la clase y, en clase, arriba en la pantalla de alumnos (`AudienceStage::Article.page`). El nombre del manual y el número de página son públicos: no es información privada del profesor.
  - **Un tema entra entero o no entra** (`items.addMany`, en una transacción, hasta 300 elementos): si una entrada ya no existe, la clase no queda a medias.
  - **El texto no se toca.** El adelanto y el trozo resaltado se arman en la interfaz con el texto tal cual; lo que se proyecta es la sección completa, por pantallas (ADR-29).
- **Consecuencias:**
  - La página es **donde empieza** la sección en el PDF. Una sección larga sigue en otras páginas y eso no se muestra: el texto guardado no conserva los saltos de página. Para verla exacta está «Ver en el PDF».
  - Los temas son los títulos del índice tal como quedaron al separar: «2.1.» y «2.1.2.» son temas distintos. «Usar este tema» en «2.1.» lleva solo su introducción, no sus subtemas.
  - Sin PDF (texto pegado o una página web) no hay página: no se inventa.
  - **Las leyes no vienen incluidas.** El manual las explica pero no es la ley; desde aquí no se pudo obtener el texto oficial y no se inventa. Si el profesor trae el Código con «Traer artículos», sus artículos entran al mismo buscador.
