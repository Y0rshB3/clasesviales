# Informe de pruebas

**Fecha:** 7 de diciembre de 2026 (versión 1.1.0)
**Entorno:** contenedor Linux (Ubuntu 24.04) con Rust 1.97, Node 22, Chromium (Playwright 1.63) y WebKitGTK 2.52.
**Resultado general:** todas las pruebas automáticas pasan. **Ninguna se ejecutó en Windows ni en WebView2:** el navegador de la clase (páginas web y videos de otras plataformas, versión 1.1.0) queda pendiente de la [lista manual de Windows](#navegador-de-la-clase-páginas-web-y-videos-de-otras-plataformas). La **carga inicial del manual** (versión 1.2.0) se comprobó además en la aplicación de escritorio real en Linux, con el manual de verdad; en Windows también está pendiente.

| Nivel | Herramienta | Pruebas | Resultado |
|---|---|---|---|
| Núcleo (datos, privacidad, red local, respaldo, IA, PowerPoint, diapositivas, demostración, normativa, guías de estudio, actualizador, sugerencias, navegador de la clase, enlaces, carga inicial y manual como diccionario) | `cargo test -p aula-core` | 294 | ✅ 294 de 294 |
| Lógica de la interfaz | Vitest | 80 | ✅ 80 de 80 |
| Tipos de toda la interfaz | `vue-tsc` | — | ✅ sin errores |
| Paquete de la pantalla de alumnos sin código privado | `scripts/check-audience-bundle.mjs` | 6 archivos | ✅ |
| Recorrido completo con celulares simulados, PowerPoint, diapositivas, demostración, duraciones, normativa, el manual como guía de estudio, sugerencias, actualizador, páginas web y videos de otras plataformas (navegador de la clase simulado), y la carga inicial del manual con su uso como diccionario | Playwright + `aula-bridge` | 96 | ✅ 96 de 96 |
| El guion que se inyecta en las páginas (`src-tauri/js/aula-nav.js`), de verdad, en Chromium | Playwright (misma corrida) | 11 | ✅ 11 de 11 |
| Guardián de `aula://` y piezas del navegador de la clase en la app de escritorio | `cargo test -p aula-digital` | 12 | ✅ 12 de 12 |
| Navegador de la clase en una aplicación Tauri real (Linux, WebKitGTK, un monitor) | `tools/humo-navegador/humo.py` (Xvfb + openbox + xdotool) | 117 comprobaciones | ✅ |
| Código de WebView2 del navegador de la clase | `tools/tipos-windows/comprobar.sh` | solo tipos | ✅ compila; **nunca se ejecutó** |
| Video de demostración (profesor, proyector y 2 celulares) | Playwright + ffmpeg (`npm run demo:video`) | 1 recorrido | ✅ |
| Aplicación de escritorio real (Tauri): una clase con celulares ; en la 1.1.0, una clase con una página web y un video en el navegador de la clase; en la 1.2.0, la carga inicial con el manual real | WebDriver (`tauri-driver`) en Xvfb y, para la carga inicial, la aplicación abierta desde cero; a mano (no está en CI) | 3 recorridos | ✅ |

Las pruebas del núcleo, de la interfaz, del paquete de alumnos, de Playwright, de la app de escritorio y la prueba de humo se repiten en cada envío al repositorio (GitHub Actions, `.github/workflows/ci.yml`). Ese mismo workflow ejecuta las pruebas del núcleo **en Windows** y compila el **instalador NSIS**. La prueba de humo es el último paso del trabajo de Linux y **todavía no ha corrido en GitHub** (aquí pasa en la misma distribución).

---

## 1. Núcleo en Rust (294 pruebas)

`cargo test -p aula-core`. Además, genera los tipos TypeScript (`shared/types/generated`).

**Privacidad de la pantalla de alumnos** (`classroom.rs`)
- La clase empieza en espera, sin mostrar contenido.
- La respuesta correcta y la explicación no aparecen en ninguna fase anterior a «Revelar». Se prueba con cada posición posible de la respuesta correcta.
- Las notas privadas y los nombres de archivo (rutas de Windows) nunca llegan al proyector, en ningún punto de la clase.
- El botón de emergencia oculta todo, incluso una respuesta ya revelada.
- Las barras de resultados solo aparecen en la fase «Resultados».

**Preguntas con celular** (`live.rs` y pruebas de integración)
- Solo se aceptan conexiones de la red local: se rechazan, por ejemplo, 8.8.8.8 y 2001:4860::8888.
- El código de clase es obligatorio. Los nombres se limpian (sin `<`, máximo 24 caracteres) y los repetidos se distinguen («Ana», «ana 2»).
- Una respuesta por alumno. Se rechazan las respuestas a una actividad cerrada, a otra actividad o a una opción inexistente.
- **Prueba real con WebSocket**: 3 celulares simulados se conectan al servidor, uno con un código equivocado. Responden, el profesor ve el reparto con nombres, el proyector solo cifras y cada celular recibe su resultado personal. Además se comprueba:
  - Ningún mensaje enviado a un celular antes de revelar contiene la respuesta correcta ni la explicación.
  - Un celular que se desconecta vuelve con su ficha y recupera su resultado.
  - Al terminar la clase, los celulares reciben «La actividad terminó» y el servidor se apaga.
  - Los resultados quedan guardados (50 % de aciertos), y las respuestas por alumno solo si el profesor lo activa.

**Proyección**
- Se elige automáticamente la pantalla que no es la del profesor.
- Si se desconecta el proyector, se cierra la ventana de alumnos (para que no tape Mi pantalla) y la clase sigue.
- Con una sola pantalla, el mensaje explica «Windows + P → Extender».
- **Nombres de las pantallas:**
  - Se limpian y se guardan en los ajustes.
  - Mi pantalla recibe la lista nueva al momento.
  - «Probar aquí» sin clase muestra «Pantalla de alumnos» y el nombre de la pantalla.
  - Un nombre vacío quita el nombre.
- **Si el profesor arrastra Mi pantalla a la pantalla del proyector**, la pantalla de alumnos pasa a la otra con su nombre. Con una sola pantalla, se trata como desconectada.
- La pantalla de alumnos no puede pedir datos: cualquier comando distinto de sus tres acciones se rechaza.

**Biblioteca de archivos**
- Se rechazan los archivos renombrados (por ejemplo, un ejecutable con extensión `.pdf`) y los intentos de salir de la biblioteca (`../`, rutas absolutas, `C:`).
- Hay mensajes útiles para PowerPoint, Word y formatos de video no admitidos.
- Funcionan los rangos de bytes para videos (206/416), la detección de duplicados por SHA-256 y el título a partir del nombre del archivo.

**Datos**
- Las migraciones se aplican una sola vez. Una base creada con una versión más nueva se rechaza.
- Validación de preguntas: exactamente una correcta, de 2 a 6 opciones; las encuestas no tienen respuesta correcta.
- Pegar 2 preguntas con una inválida no guarda ninguna, e indica cuál falló.
- La búsqueda incluye las opciones y escapa `%`.
- Normativa: un artículo se considera «pendiente» si su fuente no está validada, y para validar una fuente hace falta una referencia.
- Papelera: un módulo se restaura con sus clases, la purga es definitiva y no se aceptan tablas arbitrarias.
- Ajustes: valores por defecto, la interfaz no puede marcar la clave de Gemini como guardada, y Ollama solo funciona en `127.0.0.1`.
- CSV: separador `;` con BOM y neutralización de fórmulas de Excel (`=`, `+`, `-`, `@`).

**Copias de seguridad**
- Crear una copia y restaurarla en otra instalación vacía.
- Se rechaza un `.zip` que no sea de Aula Digital, y se ignora una entrada maliciosa `biblioteca/../../fuera.txt` («zip slip»).
- La copia automática conserva solo las últimas 7.

**IA**
- **Ollama simulado** (un servidor HTTP real): la primera respuesta no es JSON y el sistema reintenta una vez. Las referencias normativas inventadas se descartan y las preguntas se guardan como **borrador** con origen «ai».
- Se descartan las preguntas mal formadas: sin respuesta correcta, con opciones repetidas o sin texto.
- Gemini exige aceptar el aviso de privacidad, y la clave nunca aparece en los ajustes.

**PowerPoint** (`convert.rs`, integración)
- **Conversión real con LibreOffice** de una presentación `.pptx` de 4 diapositivas (en CI se instala LibreOffice).
- Si el primer programa falla, se prueba el siguiente; sin programas, el mensaje explica la alternativa «Archivo → Exportar → PDF».
- El original no se modifica, la misma presentación no se convierte dos veces (se identifica por el hash del archivo original), no quedan archivos temporales y un ejecutable renombrado a `.pptx` se rechaza antes de convertir.
- Las rutas con espacios y eñes se codifican bien para LibreOffice.

**Diapositivas propias** (`slides.rs`, `classroom.rs`, integración)
- **Migración v1 → v2** con datos reales: la tabla de materiales se reconstruye sin perder datos ni referencias, se guarda una copia antes y las claves foráneas siguen activas.
- Crear, guardar, duplicar y validar: máximo 200 diapositivas, y en «Imagen y texto» solo imágenes.
- **Las notas de las diapositivas nunca llegan al proyector**; Mi pantalla sí las recibe.
- Se navega por las diapositivas como por las páginas de un PDF y, al terminar, se pasa a la parte siguiente.
- Las diapositivas propuestas por la IA se limpian: se descartan las vacías, y la IA no puede elegir los diseños «imagen» ni «página original» (pasan a «viñetas»).
- **Página original:**
  - Solo acepta un PDF o un PowerPoint convertido, y la página se ajusta a las que tiene.
  - Al proyector llega solo la página, sin ningún otro texto ni las notas.
  - Si el PDF (o la imagen) se envía a la papelera, la presentación se sigue guardando y conserva la referencia.
- **IA con la presentación del profesor (Ollama simulado):**
  - Armar diapositivas con su texto: el pedido dice «Usa SOLO la información del material del profesor».
  - «Mejorar una diapositiva» devuelve una sola versión.
  - Una diapositiva sin texto se explica.

**PowerPoint con textos editables** (`pptx.rs`, integración; con `tests/fixtures/Tarjeta con diseño.pptx`, generado por `scripts/make-pptx-fixture.py`)
- **Lectura de cada cuadro de texto:**
  - Se leen el texto, la posición en % y el giro (−4°).
  - Se leen el tamaño (54 pt = 10 % del alto), el color, la negrita y la fuente.
  - Se respetan la alineación y el anclaje (centrado, abajo, a la derecha), y los cuadros dentro de un **grupo**.
  - En los **marcadores del diseño** (posición y tamaño heredados del patrón), se toma lo que heredan.
  - La diapositiva oculta no cuenta (no sale en el PDF).
- **Copias:**
  - **Sin textos:** quedan las imágenes y las formas, y ningún texto.
  - **Con los textos cambiados:** conserva el color y la negrita, escapa `<` y `&`, y no toca los demás textos.
- **Flujo completo con LibreOffice:**
  - Al importar se guarda el .pptx; el fondo sin textos se convierte y se sirve como `<id>~fondo`, y la segunda vez se usa lo ya preparado.
  - La presentación con un texto cambiado se descarga como .pptx con el cambio y el formato.
  - Un PDF común no tiene textos editables.
  - **Volver a importar el mismo PowerPoint no se traba.** Antes se bloqueaba la base de datos, y la prueba lo detectó.
- **Una sola tarjeta en Materiales:**
  - El PowerPoint traído desde el editor no aparece aparte mientras una presentación lo use, pero el editor sí lo ve.
  - Si la presentación va a la papelera, vuelve a verse; al restaurarla, se oculta de nuevo.
  - Agregado a mano en Materiales, se ve siempre.
  - La migración v7 arregla lo que ya se había traído así: se oculta el PowerPoint que usa una presentación y ninguna clase; un PDF común sigue a la vista.
- **IA que conserva el diseño:** devuelve los mismos `id`, descarta los cuadros inventados y recorta los textos demasiado largos.
- **Al proyector** solo van los textos cambiados, con el fondo y la proporción de la diapositiva.

**Demostración** (`demo.rs`, `core.rs` y pruebas de integración)
- Los archivos incluidos en el programa son válidos (PNG, PDF y WebM reales) y livianos (menos de 600 KB). Las 8 preguntas pasan la misma validación que las del profesor.
- Con datos reales del profesor ya cargados, se abre la demostración: muestra **solo** su contenido (2 clases, 8 preguntas, 5 materiales, 2 clases dictadas con aciertos, normativa «Pendiente de validación») y no pide la bienvenida.
- La clase principal queda completa: 60 minutos en 5 partes con 1, 2, 1, 5 y 1 elementos y rangos de diapositivas. Cada material se puede abrir sin Internet.
- Desde la demostración no se pueden usar las copias de seguridad («Salga de la demostración…»).
- Al dictarla completa se muestran diapositivas, PDF, video y preguntas, y **ninguna nota privada llega al proyector**.
- **Al salir** (incluso con la clase en curso): la carpeta de la demostración desaparece, y las clases, materiales, preguntas, clases dictadas, normativa y ajustes del profesor son **exactamente los de antes**. El material real se sigue abriendo.
- Se puede volver a abrir y empieza de cero (no acumula). Con una clase real en curso no se abre.
- Si la aplicación se cerró en plena demostración, los restos se borran al volver a abrirla.

**Normativa: traer artículos y resumirlos** (`lawtext.rs`, `repo/legal.rs` y pruebas de integración; textos inventados, no normativa real)
- Separa «Artículo 1.-», «Art. 2.-», «ARTÍCULO 3.», «3 bis», «4°:» y «Artículo único». Toma el título corto («Objeto.-») y el capítulo como categoría, aunque haya una línea en blanco entre «CAPÍTULO IV» y su nombre.
- Las menciones dentro de una oración («según el artículo 1…», «Artículo 5 de la presente ley…») no cortan el artículo. Los incisos a), b) quedan en líneas aparte y las palabras cortadas con guion se unen.
- Si el índice repite los números, se queda el texto completo.
- Una página web pasa a texto sin menú, scripts, estilos ni comentarios, con las tildes y comillas bien.
- Con un sitio local de prueba: trae la página y el PDF (que queda en Materiales con su nombre). Los errores son claros (404, dirección inválida) y **Transiteca se rechaza**.
- Guardar los elegidos (con un fragmento recortado) crea la fuente y los artículos **siempre pendientes**, aunque se pida otra cosa. También se pueden agregar a una fuente existente.
- **Resumen con Ollama simulado:** se envía el texto del artículo y queda como borrador sin tocar el texto oficial. En clase, el borrador **no** llega al proyector; el resumen revisado sí. Un resumen vacío se quita.

**Normativa vigente e infracciones** (`lawtext.rs`, `repo/legal.rs`; textos inventados con el formato de los textos oficiales consolidados)
- **Notas de cómo se actualizó:**
  - Se reconocen entre «< >», entre paréntesis o en su propia línea.
  - Se quedan con la fecha de publicación que traen las «Notas de Vigencia», sin el título de la ley entre comillas.
  - No se repiten.
  - Una oración del artículo que menciona una ley no es una nota.
- **Lo que no rige se deja afuera:** la jurisprudencia y la «Legislación anterior» (el texto viejo, aunque repita el número del artículo y sea más largo) no se mezclan con el artículo. Un artículo derogado queda con su nota.
- **Infracciones:**
  - Se separan por grupo («C. … quince (15) salarios mínimos…») y código («C.11.» → C11), con la multa del grupo (en SMLDV o en UVB).
  - Se marca la inmovilización si el texto la menciona.
  - El texto anterior no se cuela, y los numerales «1.» de otros artículos no cuentan.
- **Importar dos veces:** al traer de nuevo una infracción, se actualiza su texto y se conservan su explicación y sus referencias.

**Videos en línea** (`online_video.rs` y pruebas de integración)
- Reconoce YouTube en todas sus formas (`watch?v=`, `youtu.be`, `shorts`, `embed`, `live`, con `?t=90` o `1m30s`), Vimeo y archivos .mp4/.webm/.mov. El reproductor se arma con el identificador del video: YouTube sin cookies (`youtube-nocookie.com`) y Vimeo.
- No reconoce como video: canales, identificadores inválidos, `javascript:`, `file:` ni dominios que solo contienen «youtube.com» en la ruta.
- Un enlace se puede corregir (nombre y dirección) y la clase que lo usa toma la nueva dirección. Una dirección inválida no cambia nada, ni siquiera el nombre, y los materiales que no son enlaces no tienen dirección.
- En clase, el enlace de YouTube se proyecta como `online_video` y empieza en `?t=90`. Se controla con los mismos comandos que un video propio (reproducir, avanzar 10 s). Sin navegador de la clase, un enlace que no es video sigue siendo «Abrir en el navegador».

**Navegador de la clase: páginas web** (`browser.rs`, `classroom.rs`, `core.rs` y pruebas de integración, con un anfitrión que solo anota lo pedido)
- **Direcciones:** lo que el profesor escribe pasa a dirección (`runt.gov.co/consulta` → `https://…`) o a búsqueda con el filtro de contenido para adultos activado. Nunca se abren `javascript:`, `file:`, direcciones con usuario, `localhost`, `*.localhost` ni este equipo (`127.0.0.1`, `[::1]`): en Windows, la propia aplicación es `http://tauri.localhost`.
- **La regla única** (`browser_want`): una prueba por cada regla y por cada camino que oculta o cierra: tecla B dos veces, pausa y vuelta, punto siguiente, terminar la clase, proyector desconectado, proyector cerrado, Mi pantalla movida, navegación libre e interruptor de Ajustes.
- **Clase completa:** «Ver solo yo» → «Mostrar a los alumnos» → B → B → «Siguiente» deja exactamente: privada, proyectada, oculta, proyectada, ninguna ventana.
- **Privacidad:** de una página web solo llegan a la pantalla de alumnos el título del material, el nombre del sitio, el tipo y el estado. Nunca la dirección, el título de la página ni que el profesor la mira «solo él»; un enlace sin nombre no muestra su dirección; con B, la espera neutra exacta. Los comandos `browser.*`, `links.inspect` y `classroom.linkMode` se rechazan desde la pantalla de alumnos.
- **Sin Internet:** no se pide ninguna ventana; el mensaje queda en las dos pantallas y «Reintentar» funciona. La comprobación de conexión de verdad se prueba contra un servidor local, un puerto cerrado, un nombre que no existe y un fallo de cifrado.
- **Avisos del anfitrión:** teclas (B siempre; AvPág y RePág solo si los alumnos ven la página), cierre de la ventana, fallo, descarga bloqueada; los de una página anterior se ignoran.
- **La foto de lo proyectado** solo existe mientras se proyecta y nunca sale por el camino de la pantalla de alumnos.
- **Candados:** el anfitrión de prueba comprueba, en cada llamada, que el núcleo no tiene tomado el candado de la clase, el de la base de datos ni el de la red local. Un anfitrión que avisa algo desde dentro de `apply` no bloquea la clase.

**Enlaces: qué es cada uno y cómo se abre** (`online_video.rs`, `browser.rs`, `repo/resources.rs`, `db.rs`)
- **`classify`:** los 83 casos de la especificación (Facebook, TikTok, Instagram, Google Drive, Twitch, Dailymotion, X y enlaces cortos) y 23 más de sitios parecidos, otros esquemas e identificadores mal formados. `detect` (YouTube, Vimeo, archivos) no cambió.
- **«Cómo abrirlo»** (automático, como video, como página, fuera de la aplicación), con y sin navegador de la clase; migración v9 (`link_opts`) con copia previa.
- **Videos de otras plataformas:** «Reproducir» con la página cerrada la abre proyectada, en «solo el video», y reproduce; «Probar de otra forma» pasa a la dirección siguiente, vuelve a reproducir y la forma que funcionó queda guardada; el aviso «El video no arrancó» sale a los 8 segundos; cuando el video termina, lo que arranque solo se pausa.
- **`classroom.linkMode`:** cambia cómo se abre el enlace del punto actual sin salir de la clase («Abrir como página»), con o sin guardarlo.

**Temas de los materiales** (`repo/resources.rs` y pruebas de integración)
- Los temas se limpian (espacios, `#`, repetidos) y se guardan ordenados; un tema escrito distinto («SEÑALES», «tecnica 1») reusa el que ya existe («Señales», «Técnica 1»). Se comparan sin mayúsculas ni tildes, incluida la Ñ (SQLite solo ignora mayúsculas en letras sin tilde).
- La lista de temas cuenta los materiales de cada uno y no cuenta los que están en la papelera. Se filtra por tema y el buscador encuentra por tema sin tildes.
- Máximo 12 temas por material; quitar todos deja el material sin temas.

**Guías de estudio** (`guidetext.rs`, `repo/legal.rs`)
- Sigue el índice aunque el PDF ponga el número después del título («La licencia1.1.»), solo en otra línea, con el punto del título pegado («personal.2.2.1.») o con un título distinto del índice (vale el del índice). El título de la sección siguiente no queda al final del texto anterior.
- Une los títulos del índice partidos en dos líneas y quita las páginas con puntos guía o con un solo espacio («Decreto 1079 de 2015» se conserva).
- Quita los números de página y los números sueltos de las listas («1.», «b)»); cada sección sabe su página (`\f`). El glosario sale término por término, cada uno con su página.
- Sin índice usa los títulos numerados del texto; una ley o una lista de pasos no se toman por guía.
- Guardadas: en el orden del documento (1.9 antes de 1.10, el glosario al final), «Sección 1.2.1» y «Capítulo 2», pendientes de validación, sin ofrecer un PDF borrado; una sección agregada a mano va al final y una de 50 000 caracteres no se corta.
- Con el texto real del manual oficial (prueba manual `guide_from_file`, que no se ejecuta en CI): 151 entradas, 106 términos del glosario; en el proyector, 115 caben en una pantalla.
- Cada sección va con su grupo del índice (el título de su padre, aunque no tenga texto); la página de créditos de imágenes no entra en el texto; los términos del glosario con aclaración entre paréntesis se reconocen.
- **Traer de nuevo** la misma guía no duplica: actualiza en su sitio, conserva resumen, favorito y preguntas, solo vuelve a «pendiente» lo que cambió de texto, inserta lo nuevo en el orden del documento y cuenta nuevas, actualizadas e iguales. Una ley traída otra vez actualiza sus artículos por número.
- **«Ya revisé todo»** marca la fuente y todo lo suyo; sin referencia (dirección, notas o PDF) no valida.
- **Buscar** no depende de tildes ni de mayúsculas (clases, materiales, preguntas, artículos e infracciones).

**Carga inicial: el manual que viene con la aplicación** (`starter.rs`, `api.rs`)
- La carpeta de la carga inicial se lee de su `carga-inicial.json`. Sin carpeta, sin el PDF, con un archivo que no es PDF, con una ruta que sale de la carpeta o sin nombre, no hay carga inicial (y la aplicación sigue como antes).
- `starter.manual` copia el PDF a Materiales con el nombre oficial (no el del archivo), una sola vez: llamarlo de nuevo no crea otra copia. Con `starterDone` no hace nada; con `force` (el botón de «Traer artículos») sí, aunque ya esté hecha.
- Si el profesor ya trajo ese manual (el mismo PDF, por su huella, o una guía con el mismo nombre sin importar tildes ni mayúsculas), no se toca nada y la carga se da por hecha. Una ley con el mismo nombre no cuenta.
- En la demostración no hay carga inicial.

**El manual como diccionario** (`repo/classes.rs`, `classroom.rs`)
- `items.addMany` agrega un tema completo a una parte de la clase, en el orden del manual, y cada elemento conserva su página. Si una entrada no existe no entra ninguna: la clase no queda a medias.
- En clase, la pantalla de alumnos recibe el nombre del manual, «Sección 1.1» y la **página del PDF** donde empieza.

**Texto por pantallas en el proyector** (`screens.rs`, `classroom.rs`)
- Un texto corto va en una pantalla con letra grande; uno mediano, con letra normal o un poco más chica si así cabe en una.
- Un texto largo se reparte sin perder ni cambiar una palabra; ninguna pantalla se pasa de lo que cabe y todas menos la última quedan aprovechadas.
- Un párrafo más largo que la pantalla se corta entre oraciones; una palabra enorme no detiene el reparto; el renglón que anuncia una lista pasa con ella.
- Los numerales y parágrafos se reconocen igual que al dibujarlos y cuentan su relleno; las notas «modificado por» y un título largo dejan menos sitio.
- En clase: «Siguiente» recorre las pantallas antes de pasar al punto siguiente, «Anterior» vuelve a la última, la nota de actualización va solo en la primera, y con resumen aprobado hay una sola pantalla.

**Actualizador** (`update.rs`)
- Las versiones se comparan por número (1.10.0 > 1.9.2). La misma versión o una anterior no cuentan como nuevas.
- Instalar guarda antes una copia de seguridad y deja las novedades para mostrarlas; no se puede durante una clase; si falla, no cambia nada.

**Sugerencias** (`repo/suggestions.rs`): no se guardan vacías; se marcan como enviadas una sola vez y se pueden borrar.

## 2. Interfaz: Vitest (80 pruebas)

- **Pegar desde Word**:
  - varias preguntas, con o sin línea en blanco entre ellas;
  - correcta marcada con `*` al inicio o al final, o con «Respuesta: c»;
  - Verdadero/Falso;
  - errores explicados en español.
- **CSV de Excel**: plantilla con `;`, correcta indicada por letra, número o texto, comillas escapadas y saltos de línea, aviso si faltan columnas.
- **Reloj de clase**:
  - formatos;
  - «A tiempo», «Vas 6 min atrasado» y «Vas 6 min adelantado»;
  - aviso «Quedan 9 minutos de clase y faltan 2 partes»;
  - sin avisos antes de empezar.
- **Duración de la clase**: horas y minutos ↔ minutos (1 h 45 min = 105), con mínimo de 10 minutos y máximo de 6 h 55 min.
- **«Para empezar»** (`firstSteps`): los cuatro pasos en orden; cada uno queda listo con lo que el profesor ya tiene (un manual con secciones, una clase, una pregunta —también en borrador—, una clase dictada) y no antes.
- **Carga inicial** (`src/lib/starter.ts`): la guía se crea con el nombre, el emisor y la nota del manual, con su PDF y «pendiente de validación»; el avance dice «Leyendo el manual… página 12 de 129»; con menos de 5 secciones no se guarda nada; y cuando la aplicación trae el manual, el paso 1 de «Para empezar» dice «Cargar el manual» en vez de mandar a descargarlo.
- **El manual como diccionario** (`src/lib/dictionary.ts`): agrupa por temas en el orden del documento (el mismo nombre más adelante es otro grupo); «pág. 57» o «págs. 40 a 52», y nada si no hay PDF; el adelanto no corta palabras; al buscar muestra el trozo donde aparece la palabra, sin tildes ni mayúsculas y sin cambiar una letra del texto; «secciones» si todas llevan número, «entradas» si hay términos del glosario y «artículos» en una ley; propone la primera parte de tipo «Tema».
- **Resumen de «traer de nuevo»** (`importSummary`): «3 secciones nuevas, 2 actualizadas y 146 quedaron igual», con el género y el número correctos, y sin lo que no pasó.
- **Textos de los enlaces y del navegador de la clase** (`linkTexts`): la pista del diálogo, las etiquetas de Materiales, las cuatro opciones de «Cómo abrirlo», el estado de la página (cerrada, falló, mostrando, solo para mí) y el botón de reintento según el fallo. Ya no hay un detector de enlaces en TypeScript: lo dice el núcleo.
- **La foto de la página** (`browserMirror`): un clic sobre la foto se convierte en un punto de la página (de 0 a 1) con cualquier proporción; un clic en las franjas no cuenta.
- **CSP** (`csp`): `frame-src` es exactamente los reproductores que el núcleo incrusta, `script-src` es `'self'` y `frame-ancestors` es `'self'`.
- **Páginas a diapositivas**:
  - Se quitan los encabezados y pies que se repiten en la mitad de las páginas o más, y los números de página («2 / 6», «Página 4»).
  - Con menos de 3 páginas no se da nada por repetido.
  - La primera página es la portada y las demás pasan a título y viñetas, uniendo los renglones partidos.
  - Lo que no entra va a las notas privadas.
  - Una página sin texto se trae igual que el original.
  - El texto para la IA marca cada página y respeta el límite.
- **Página original en el proyector**: solo la página, sin ningún texto ni las notas.
- **Multas**:
  - Con la UVB, si la hay; si no, con el salario mínimo diario.
  - Sin los valores del año no se calcula nada.
  - Se muestra «$ 633.111» y «52,28 UVB • 15 SMLDV».
  - Los números se leen como los escribe el profesor («12.110», «52,28»).
- **Artículos en bloques**: el texto inicial, los numerales («1.», «2)», «a)») y los parágrafos por separado.
- **Temas**: se separan por comas, sin `#` ni repetidos (sin importar mayúsculas ni tildes) y se escriben como el tema que ya existe.
- **Etiquetas de normativa**: «Artículo 12» / «Art. 12» en una ley; «Sección 1.2.1», «Capítulo 3» o solo el título (glosario) en una guía.
- **Sugerencias**: un solo mensaje con la versión; WhatsApp con el 57 de Colombia y el texto codificado; correo con asunto.
- **Versión para publicar**: el mismo número en `tauri.conf.json`, `package.json` y `Cargo.toml`, con sus novedades en `docs/NOVEDADES.md`, y el actualizador con su clave pública y su dirección.
- **Modelo de IA recomendado**: en Gemini, el «flash» estable más nuevo (sin experimentales, de vista previa, «lite», imagen ni voz); en Ollama, el primero instalado.

## 3. Extremo a extremo: Playwright (107 pruebas, 97 capturas)

`npx playwright test`. Se usa el **mismo núcleo** que la aplicación (mediante `aula-bridge`), la **interfaz real** en Chromium (el motor de WebView2), una segunda página como **pantalla de alumnos** (1280×720) y **celulares Pixel 7** simulados que se conectan al servidor de red local real.

| # | Recorrido | Qué se comprueba |
|---|---|---|
| 1 | Bienvenida | Detecta 2 pantallas y crea un módulo y una clase de 90 min con 7 partes que suman 90 |
| 2 | Armar la clase | Agrega un PDF (6 páginas, usa 1 a 3), un video, el mismo PDF (páginas 4 a 6) desde la biblioteca, una imagen, 3 preguntas pegadas desde Word y una nota privada |
| 3 | Normativa, materiales, preguntas, inicio | Fuente y artículo «Pendiente de validación»; 3 materiales; 3 preguntas; «Continuar»; «Para empezar» con «2 de 4 listos», «Traer el manual» abre el diálogo en «Desde un PDF», «No mostrar más» se conserva al recargar |
| 4 | Iniciar clase | El proyector abre en la pantalla 2 y muestra la espera con el título y el grupo |
| 5 | Presentación | Páginas 1 a 3 con las flechas; la nota privada se ve en Mi pantalla y **no** en el proyector |
| 6 | Emergencia | La tecla B oculta todo y vuelve a mostrar |
| 7 | Video y pausa | El video se reproduce en el proyector y la pausa muestra la cuenta regresiva |
| 8 | Unirse | QR y código de 4 dígitos; 3 celulares se unen; «3 conectados» |
| 9 | Pregunta | Llega a los celulares; Ana y Beto aciertan y Carla no; **sin nombres ni correcta** en el proyector antes de revelar; barras; revelar; «¡Correcto!» y «Esta vez no» |
| 10 | Desconexión | Se quita el monitor: aviso, la clase sigue; «Volver a proyectar» empieza oculto |
| 11 | Terminar | Resultados con 67 %, celulares con «Gracias por participar», exportación CSV |
| 12 | Respaldo | Se crea el `.zip` (más de 10 KB) y se prueba el tema oscuro |
| 13 | IA | Ollama simulado, conexión probada, **modelo elegido solo**, borradores generados y guardados como «Generada por IA · Revisar» |
| 14 | PowerPoint | Se arrastra un `.pptx` real: LibreOffice lo convierte, aparece como «Desde PowerPoint · 4 págs.» |
| 15 | Diapositivas | Se crean en una parte de la clase: portada, viñetas con nota privada, comparar e idea clave; se cambia el estilo; «Guardado ✓» |
| 16 | Dictar con diapositivas | Se navegan con las flechas; la nota se ve en Mi pantalla y **no** en el proyector |
| 17 | IA de diapositivas | Ollama simulado propone 4 diapositivas, se crea la presentación y se abre el editor con las notas |
| 18 | Abrir la demostración | Desde el menú: diálogo, franja azul, Inicio con «Señales de tránsito», solo las 2 clases de la demostración y clases dictadas con resultados |
| 19 | Dictar la demostración | Portada en el proyector, nota privada solo en Mi pantalla, imagen de la señal de PARE y el video WebM se reproduce |
| 20 | Salir de la demostración | Confirmación, la franja desaparece, «Demostración borrada» y las clases y clases dictadas del profesor son las de antes |
| 21 | Duración en la bienvenida | «Otra duración» 1 h 45 min: la plantilla de 90 se ajusta y sus 7 partes suman 1 h 45 min |
| 22 | Nueva clase de 45 min | Plantilla de 60 ajustada a 45 minutos |
| 23 | Duración en el editor | Cambiar a 2 h y después a 2 h 15 min; queda guardado al recargar |
| 24 | Traer de Internet | «Buscar en Internet» abre el navegador; trae la página oficial, encuentra 4 artículos, busca «peatón», recorta uno y guarda 2 pendientes con su capítulo |
| 25 | Traer el PDF oficial | Por su dirección: lee el PDF, encuentra 2 artículos y los agrega a la fuente; el PDF queda en Materiales |
| 26 | Pegar texto; Transiteca | Transiteca se rechaza con un aviso claro; el texto pegado se separa y se guarda en una fuente nueva, pendiente |
| 27 | Resumir con la IA | Ollama simulado propone el resumen (aviso de borrador); tras «Revisé», el proyector muestra «En palabras simples» y el texto oficial debajo |
| 28–29 | «Probar con mi celular» en portátil | En 1280×720 y 1024×640: el QR queda dentro de su recuadro, no tapa las instrucciones y la ventana no necesita barra de desplazamiento (antes el QR se salía y tapaba el paso 3) |
| 30 | Asistente IA gratis | Al elegir Gemini aparecen los pasos para conseguir la clave y «Abrir Google AI Studio» abre su página de claves; al elegir Ollama, los pasos, el comando del modelo y «Descargar Ollama» |
| 31 | Asistente: clase completa paso a paso | Desde «¿Qué quiere hacer?»: plan de 1 h → «Crear la clase y seguir» → diapositivas agregadas al tema → preguntas agregadas a «Preguntas» → «¡Su clase está armada!»; en el editor, la clase suma 1 h y tiene las diapositivas y las 2 preguntas |
| 32 | Asistente: diapositivas para una clase existente | «Otra de mis clases» toma el título como tema y elige la parte del tema; la presentación queda en esa parte |
| 33 | Asistente: artículos | «Buscar y guardar artículos» abre «Traer artículos» en Normativa con la búsqueda escrita |
| 34 | Agregar un enlace de video | Al pegar un enlace de YouTube avisa «se verá dentro de la aplicación»; en Materiales queda «Video de YouTube · se ve en la app» |
| 35 | Video en línea en clase | Un archivo de video servido por HTTP se reproduce en el proyector y se pausa desde Mi pantalla. YouTube se incrusta con su reproductor sin cookies; Mi pantalla no lo reproduce otra vez (miniatura «se reproduce en el proyector») y tiene Reproducir/Pausar |
| 35 bis | Corregir un enlace | El lápiz abre «Editar enlace» con la dirección actual; se pega una de YouTube y se cambia el nombre: queda «Video de YouTube · se ve en la app». Una dirección sin https:// se explica y no se guarda. Los demás materiales solo muestran «Cambiar nombre» |
| 36 | Poner temas | «Poner tema» en un material: se escriben con Enter o separados por comas (sin `#`), Retroceso quita el último; quedan en la tarjeta y en la lista de temas con su cantidad |
| 37 | Reusar y filtrar | Se ofrece «Técnica 1» al escribir; «TECNICA 1» queda como «Técnica 1» (2 materiales); al tocar un tema se ven solo sus materiales |
| 38 | Agregar con un tema elegido | Un enlace nuevo queda solo en el tema elegido («Quedó en el tema…»); tocar el tema de una tarjeta lo elige |
| 39 | Buscar por tema | «tecnica» encuentra los 2 materiales de «Técnica 1» |
| 40 | Elegir por tema al armar la clase | En «Material» de una parte, el tema muestra solo sus 2 materiales |
| 41 | Quitar temas | Sin temas, la tarjeta ya no los muestra y la cantidad del tema baja |
| 42 | Importar igual que el original | En una presentación nueva, «Importar PowerPoint o PDF» → el PDF de 6 páginas: reemplaza la portada vacía, toma el nombre del archivo y muestra cada página tal cual |
| 43 | Página original en clase | El proyector dibuja la página; la nota privada llega solo a Mi pantalla |
| 44 | Convertir en texto editable | La página 2 pasa a «Tipos de señales» con sus viñetas, sin el encabezado ni el pie que se repiten |
| 45 | Importar como texto | Las páginas 3 y 4 se agregan después de la diapositiva elegida, con título y viñetas |
| 46 | Que la IA las ordene | Ollama simulado: el pedido lleva el texto por página, sin pies repetidos, y la orden de usar solo ese material; se agregan 3 diapositivas y el aviso de borrador |
| 47 | Mejorar con IA | La propuesta se ve en grande con su sugerencia; «Usar en lugar de la actual» cambia el texto y suma la sugerencia a las notas. En una página original, la IA usa el texto de la página y la propuesta se agrega como nueva |
| 48 | PDF en la papelera | La página muestra un aviso y la presentación se sigue guardando; al restaurar el PDF, vuelve a verse |
| 49 | PowerPoint real | Un .pptx se elige desde el editor, LibreOffice lo convierte y se importan sus 4 diapositivas |
| 27b | Texto vigente | Se trae una página con el formato oficial consolidado: «2 artículos y 2 infracciones». El artículo 76 muestra «modificado por… publicada en el Diario Oficial… de 21 de octubre de 2016», sin el texto anterior. Se ve plegado (2 numerales) y con «Ver todo» los 3 numerales y el parágrafo. Va agrupado por capítulo, se marca como favorito y se filtra «Solo favoritos» |
| 27c | Infracciones | Sin los valores del año dice «Indique los valores del año». Con valores inventados para la prueba muestra «$ 600.000» (15 SMLDV). Al escribir 52,28 UVB pasa a «$ 522.800» y «52,28 UVB • 15 SMLDV». También muestran la inmovilización, las referencias, la explicación y el favorito, y «c 11» la encuentra. En el proyector, el artículo muestra la nota y los 3 numerales en bloques |
| 49b | Importar con diseño | El PowerPoint con diseño se elige desde el editor. Las formas dicen «Conserva su diseño» o «Cambia el diseño», y aparece «Que la IA mejore los textos». En Materiales queda una sola «Tarjeta con diseño»: la presentación |
| 49c | Texto ahí mismo | Se toca el título en la diapositiva, se escribe « ¡ALTO!» y se ve sobre el diseño; se borra solo ese texto original. Desde el panel se cambia otro, y «Restaurar» devuelve un tercero al original. Se guarda |
| 49d | Proyector | Se ven el diseño original y los 2 textos nuevos, sin los cuadros para editar |
| 49e | IA, mismo diseño | «Mejorar con IA» en la segunda diapositiva propone textos «(revisado)» en su lugar, y se usan |
| 49f | Descargar como PowerPoint | Se guarda un .pptx con 4 textos cambiados. Dentro del archivo están los textos nuevos y el color original |
| 49g | Importar con la IA | «Que la IA mejore los textos» trae las 3 diapositivas con sus textos mejorados y el mismo diseño |
| 50 | Cada pantalla dice qué es | En Ajustes, «Aquí está Mi pantalla» en el portátil (sin «Probar aquí») y «Aquí se proyectará» en el proyector |
| 51 | Ponerles nombre | «Proyector del aula» (con espacios de más, se limpia) y «Mi portátil» desde las sugerencias |
| 52 | Probar aquí | La pantalla de alumnos dice «Pantalla de alumnos · Proyector del aula» y la fila cambia a «Aquí se ve la pantalla de alumnos» |
| 53 | Arrastrar Mi pantalla | Se simula que Windows ve Mi pantalla en el proyector: sin salir de Ajustes ni recargar, la lista cambia y la pantalla de alumnos pasa sola al portátil. Al volver, se prueba de nuevo en el proyector |
| 54 | Nombres al iniciar la clase | «Proyector del aula (Pantalla 2 · …)» aparece elegido por defecto |
| 55 | Ventanas | Con «Crear pregunta» abierta encima del selector, Esc cierra solo la de encima; la X cierra la otra |
| 56 | Manual como guía de estudio | Un manual inventado con la forma del oficial (portada, índice sin puntos guía, número después del título, glosario) se trae por su dirección: «guía o manual», 11 secciones con su página, el nombre sin guiones bajos; se guarda como guía, en orden, con «Sección 1.1» y los capítulos; «Ver en el PDF» abre la página 5 de 8; en clase el proyector dice «Sección 2.1 · …» |
| 57 | Sugerencias | Desde el menú: vacía no se guarda; «Algo no funciona» y «Una idea» quedan «Sin enviar»; «Copiar el texto» copia un mensaje con la versión; «Ya las envié» las marca; se borran |
| 58 | Buscar actualizaciones | Al día, sin Internet (aviso) y con la 9.1.0: aparece el aviso arriba |
| 59 | Al abrir y en clase | Al recargar avisa solo; con una clase en curso el aviso se esconde y «Actualizar ahora» queda desactivado |
| 60 | Actualizar | Muestra qué trae, avanza «Descargando…» → «Instalando…», se instala la 9.1.0, se guardó una copia automática y quedan las novedades |
| 61 | Novedades | Al abrir con la versión nueva aparecen una sola vez |
| 62 | Sin aviso automático | Desmarcado en Ayuda, al abrir no se busca |

**Páginas web y videos de otras plataformas** (`tests/e2e/navegador.spec.ts`, 18 pruebas). El puente tiene un **navegador de la clase simulado**: no abre ninguna ventana ni usa Internet; anota lo que el núcleo pide (`/test/state`) y la prueba hace de página (`/test/browser`). Prueba la interfaz y el núcleo de verdad, **no** la ventana de verdad.

| # | Recorrido | Qué se comprueba |
|---|---|---|
| 63 | Agregar un enlace | La pista dice «Video de Facebook: se verá en la pantalla de alumnos», «Página web: se verá en la pantalla de alumnos» o «Video de YouTube: se verá dentro de la aplicación» |
| 64 | «Cómo abrirlo» | Sacar un enlace de la aplicación y devolverlo; la etiqueta de Materiales cambia |
| 65 | «Agregar enlace» al armar la clase | El enlace nuevo entra de una vez a la parte |
| 66 | Página web en clase | Los alumnos ven la tarjeta y **nada se pide al navegador** hasta «Mostrar a los alumnos»; después, proyectada y con sonido. La dirección no llega a la pantalla de alumnos |
| 67 | La foto en Mi pantalla | Clic en (0,25; 0,75) y rueda llegan a la página; un clic en la franja no; la pantalla de alumnos recibe 404 al pedir la foto |
| 68 | Botones | Subir, bajar, recargar, letra, otra dirección sin `https://`, «Atrás», y una dirección rechazada |
| 69 | Tecla B | Oculta y sin sonido, espera neutra en la pantalla de alumnos; B otra vez, proyectada |
| 70 | «Ver solo yo» | La pantalla de alumnos queda idéntica y no recibe ningún mensaje nuevo; «Mostrar a los alumnos» está también en la barra de abajo; mostrar y traer de vuelta no recargan la página |
| 71 | Sin Internet | Mensaje en las dos pantallas y «Reintentar»; página que se cerró sola → «Abrir de nuevo»; aviso de descarga bloqueada |
| 72 | Avisos de la página | B pulsada dentro de la página, proyector desconectado y reconectado, ventana cerrada por el profesor |
| 73 | Teclas | ↑ y ↓ mueven la página; escribir, las flechas y AvPág/RePág en la caja de la dirección no disparan atajos; Esc la suelta |
| 74 | «Siguiente» | La ventana se destruye y sigue la clase |
| 75 | Video de Facebook | «Reproducir» → proyectado, «solo el video», orden de reproducir; sin respuesta → «El video no arrancó…»; «Probar de otra forma»; barra y tiempo; pausar, ±10 s, volumen, barra espaciadora; la forma que funcionó queda en el enlace; página sin video manejable |
| 76 | «Navegador» | «glorietas» → búsqueda en Google con `safe=active`, primero solo para el profesor; mostrar; un sitio a un clic; «Volver al contenido» |
| 77 | «Abrir como página» | Un YouTube pasa al navegador de la clase, solo por esa clase |
| 78 | Terminar la clase | No queda ninguna página abierta |
| 79 | Ajustes | Borrar lo que recuerda el navegador; apagar las páginas web deja todo como antes; volver a encender |
| 80 | Sin errores | Ninguna de las dos pantallas tuvo errores de JavaScript en todo el recorrido |
| 81 | Traer de nuevo el manual | Con una sección ya marcada como favorita, se trae otra vez la misma guía: el diálogo avisa «Ya tiene «…»… nada se duplica», al guardar dice «11 secciones quedaron igual», siguen siendo 11, el favorito sigue y hay una sola guía |
| 82 | «Ya revisé todo» | Pregunta antes; al confirmar, la guía y sus secciones quedan «Validada», el botón desaparece y ninguna tarjeta dice «Pendiente de validación» |
| 83 | Temas plegables | Con 17 secciones los temas llegan cerrados («6 entradas · 6 por revisar»); uno se abre solo, «Abrir todos los temas» muestra las 17; buscar «CONDUCCION segura» encuentra «Conducción segura» |
| 84 | Sección larga por pantallas | Una sección de 30 párrafos: el proyector dice «1 de N» (N ≥ 3) y el texto cabe en su sitio; Mi pantalla dice «Texto: pantalla 1 de N»; «Siguiente» y las flechas pasan de pantalla; en la última está el final y la flecha se apaga |

En cada paso se revisa todo lo que recibió la pantalla de alumnos (su página y cada mensaje): nunca aparecen la dirección, la búsqueda ni el título de la página.

**Carga inicial y manual como diccionario** (`tests/e2e/carga-inicial.spec.ts`, 7 pruebas). El puente no trae ningún manual; la prueba le entrega una carpeta con un manual **inventado** (un PDF de 8 páginas con portada, índice, dos capítulos y glosario) con `/test/starter`. El manual de verdad se probó aparte (sección 4).

| # | Recorrido | Qué se comprueba |
|---|---|---|
| 85 | Al abrir la aplicación | Sin elegir ningún archivo aparece el aviso «… ya está en Normativa, separado por temas»; la guía queda con su nombre, su emisor, su nota, su PDF y «pendiente de validación», con 12 secciones; el PDF está en Materiales con el nombre del manual; «Ver» abre Normativa en esa guía, con las secciones bajo los temas del índice |
| 86 | Una sola vez | Al abrir de nuevo no se duplica ni avisa; si el profesor borra la guía, no vuelve sola; en Inicio el paso 1 dice «Aula Digital ya lo trae» y «Cargar el manual» |
| 87 | Volver a cargarla | «Cargar el manual» abre «Traer artículos» en «Desde un PDF»; «Usar el manual que viene con Aula Digital» lo separa sin buscar el archivo; se guardan las 12 secciones con su emisor y su nota, y en Materiales sigue habiendo un solo PDF |
| 88 | Si no se puede separar | Con un PDF sin índice ni secciones: no se guarda ninguna guía a medias, la carga queda pendiente y avisa «No se pudo preparar el manual…»; al abrir de nuevo lo intenta otra vez **sin repetir el aviso** y sin copiar el PDF dos veces |
| 89 | «Usar este tema en una clase» | Desde Normativa, el tema «1. Papeles de la carga»: la ventana dice «2 secciones · págs. 4 a 5 de «Manual…»», propone el nombre de la clase nueva y la crea; un término del glosario («1 entrada · pág. 8») va a la misma clase, que ya sale elegida; repetir el tema avisa «Todo esto ya está en esa parte» y no deja agregar; en la clase cada elemento dice «Manual… · pág. 4», en la parte de tipo «Tema» y en el orden del manual |
| 90 | «Manual o norma» al armar la clase | Empieza en el manual, con los temas cerrados y sus páginas («2 secciones · págs. 6 a 7», «7 entradas · pág. 8»); al abrir un tema, cada sección trae su adelanto y «pág. 6»; «Usar todo el tema» marca las dos; buscar «AL ANOCHECER» muestra el trozo con «al anochecer» resaltado; «desvio» encuentra el término «Desvío» con su definición y «pág. 8»; se agregan las 3 |
| 91 | En clase | La pantalla de alumnos dice arriba «Manual… · pág. 6» con «Sección 2.1»; al pasar a la siguiente, «pág. 7» |

**El guion inyectado, de verdad** (`tests/e2e/agente-navegador.spec.ts`, 11 pruebas). Carga el archivo real `src-tauri/js/aula-nav.js` en Chromium (el motor de WebView2, **no** WebView2) sobre páginas de prueba locales, en la página y en sus marcos, y le habla como lo hace la aplicación. No usa el puente.

- Un video que arranca solo con sonido queda en 0 s, pausado y callado; «solo para mí» es sin sonido aunque la página lo quite; proyectado suena y «solo el video» llena la ventana (también con una CSP estricta y Trusted Types).
- Reproductor que crea el video al pulsar su botón: exactamente un clic de arranque.
- Al terminar en «solo el video» nada más arranca solo; sin «solo el video», una lista sí sigue.
- B, «.», AvPág y RePág con el foco en la página llegan a la aplicación; al escribir en un campo, no. En «solo para mí», AvPág desplaza la página.
- Una sola vista: `target=_blank`, `window.open` y los diálogos no abren nada ni bloquean.
- Subir, bajar, rueda y clic por coordenadas.
- Reproductor de otro sitio dentro de un marco: retener, sonido, órdenes, teclas, clics y el clic de arranque.
- El documento anterior no recibe órdenes mientras carga el nuevo; una página no puede dar órdenes al guion sin la clave ni fingir teclas.

Las pruebas llegan a cada pantalla con `goTo` (`tests/e2e/fixtures.ts`): navega, comprueba que la pantalla se ve y, si el enrutador aún estaba ocupado, lo intenta de nuevo. Antes, cambiar solo el `#` de la dirección y recargar al instante fallaba de vez en cuando en las corridas largas.

Los archivos de prueba se generan solos: una presentación PDF de 6 diapositivas, un video WebM y una imagen PNG. El Chromium de pruebas no incluye H.264, por eso el video de prueba es WebM. **WebView2 en Windows sí reproduce MP4/H.264**.

**Video de demostración.** `npm run demo:video` recorre la demostración completa, hasta salir de ella, grabando cuatro ventanas a la vez y las une en [`docs/demo/demo-aula-digital.mp4`](demo/demo-aula-digital.mp4). Funciona también como prueba: si un paso falla, no se genera el video.

## 4. Aplicación de escritorio real (Tauri)

`npx tauri build --debug --no-bundle` en Linux (WebKitGTK). La app se manejó con WebDriver (`tauri-driver`) sobre una pantalla virtual (Xvfb), con los datos generados por la prueba anterior:

- Abre en Inicio con la clase y empieza la clase desde «Iniciar clase».
- La **ventana de alumnos** se crea como una ventana real aparte (2 ventanas) y recibe la vista pública por su propio canal.
- El PDF se sirve por el protocolo `aula://` y se dibuja en ambas ventanas.
- Se activan las preguntas con celular: **4 celulares** se conectan al servidor real de la app, responden y se revela la respuesta.

Capturas: `docs/capturas/app-escritorio-*.jpg`.

> La pantalla virtual de este entorno no permite simular un segundo monitor físico, así que la ventana de alumnos se abrió en modo ventana. La elección de monitor y la desconexión del proyector se prueban con monitores simulados (secciones 1 y 3).

**Versión 1.1.0: la aplicación completa con el navegador de la clase** (comprobación hecha a mano una vez, con WebDriver; **no está en CI**). La misma compilación (`npx tauri build --debug --no-bundle`), con la interfaz de verdad y el navegador de la clase de verdad, sobre Xvfb + openbox y un sitio de prueba local. 43 comprobaciones, todas pasan:

- La aplicación abre con la CSP nueva (`frame-ancestors`), dice versión 1.1.0 y tiene navegador de la clase.
- Una clase con una página web: los controles dicen «Página web: … Necesita Internet» y no existe ninguna ventana hasta «Ver solo yo». Entonces aparece la ventana, llega el título de la página y desaparece «Cargando…»; los alumnos siguen en la tarjeta. La ventana tapa los controles de Mi pantalla, y «Mostrar a los alumnos» queda a la vista en la barra de abajo.
- «Mostrar a los alumnos»: la tarjeta pasa a «mostrando» y **la foto de la página llega al recuadro de Mi pantalla por `aula://localhost/~navegador`**.
- Una dirección que no carga: la ventana se oculta, mensaje en español en Mi pantalla y tarjeta «no se pudo abrir» para los alumnos. «Cerrar la página», abrir de nuevo, «Ir» a otra dirección y «Atrás».
- La tecla B la oculta (la ventana deja de verse, pero se conserva) y la devuelve. «Siguiente» la destruye.
- Un enlace «como video»: «Reproducir» lo abre en «solo el video», el video avanza, Mi pantalla muestra «Pausar» y el tiempo, y «Pausar» lo pausa.
- Al terminar la clase no queda ninguna ventana.

Con un solo monitor, la pantalla de alumnos y la página «proyectada» son ventanas normales. Es WebKitGTK, no WebView2.

**Versión 1.2.0: la carga inicial con el manual de verdad** (comprobación hecha a mano; **no está en CI**). Dos formas, las dos partiendo de datos vacíos:

- **La aplicación de escritorio real** (`npx tauri build --debug --no-bundle`, WebKitGTK, Xvfb), abierta sin tocar nada durante 40 segundos y revisando después su base de datos. La carpeta `carga-inicial` llegó por el camino de recursos de Tauri (`resource_dir()`), el PDF se leyó por `aula://` con pdf.js dentro de la ventana y quedó: 1 guía «Manual de referencia para la conducción de vehículos» (emisor y nota del manifiesto, «pendiente de validación», con su PDF), **151 secciones en 13 temas** (3 sin tema), todas con su página y ninguna vacía; 1 material (el PDF, 9 055 074 bytes, con la misma huella SHA-256 que el archivo incluido) y `starterDone`. Entre copiar el PDF y guardar la guía pasaron 1,4 segundos. Al abrirla otra vez: lo mismo, sin duplicados.
- **La interfaz en Chromium con el núcleo real** (`aula-bridge --carga-inicial src-tauri/resources/carga-inicial`): el mismo resultado; la bienvenida muestra «Aula Digital ya trae el manual oficial…», Inicio dice «1 de 4 listos» con el paso del manual marcado y Normativa abre la guía por temas.
- **El diccionario con el manual real** (misma forma, a mano): Normativa muestra sus 15 temas, cada uno con «Usar este tema en una clase»; el tema «2.1.» se llevó a una clase nueva en 0,6 segundos; «Manual o norma» muestra los 15 temas con sus páginas («2.1.2. Normas de tránsito · 7 secciones · págs. 33 a 45»); «glorieta» encuentra el término con su definición (pág. 120), «senal de pare» la sección 2.1.3.1 con el trozo «…ante una señal de PARE?…» (pág. 52) y «alcohol» 5 secciones; en clase, la pantalla de alumnos dice «Manual de referencia para la conducción de vehículos · pág. 24».

Esto es Linux: **en Windows no se ha ejecutado**. Allí cambian el lugar donde el instalador deja la carpeta `carga-inicial` (junto al ejecutable) y el motor que lee el PDF (WebView2).

## 5. Navegador de la clase: la ventana de verdad, en Linux

`python3 tools/humo-navegador/humo.py`. Una aplicación Tauri mínima con las tres ventanas (`main`, `audience` y `navegador`) que compila **el anfitrión real** (`src-tauri/src/navegador.rs`, `navegador_linux.rs` y `js/aula-nav.js`) y lo maneja con ratón y teclado de verdad (`xdotool`) sobre una pantalla virtual con gestor de ventanas (Xvfb + openbox). 117 comprobaciones:

- **La ventana:** nace oculta; «solo para mí» arriba a la derecha y encima de Mi pantalla; proyectada a pantalla completa y encima de la de alumnos; es el mismo documento al cambiar de lugar (posición y texto escrito se conservan); después de proyectar, la tecla B llega a Mi pantalla.
- **Ocultar:** la ventana deja de verse en menos de medio segundo (88 ms medidos, con la ida y vuelta de la prueba) y sin sonido; al volver, el video sigue en el mismo segundo. Oculta, no hay foto.
- **Sonido y video:** lo mismo que en Chromium, más el silencio nativo de WebKitGTK; «Reproducir» de un solo clic, también con el reproductor dentro de un marco de otro origen.
- **Seguridad:** la página externa no puede llamar a la aplicación (la rechaza la lista de permisos de Tauri); `aula://` le niega materiales y foto; no puede navegar a `tauri://localhost` ni a `localhost`; las descargas se rechazan y no se guarda nada; la ubicación se niega sin preguntar.
- **`aula://` desde las páginas de la aplicación:** `fetch` (200), con rangos (206), `pdf.js` abre un PDF, imágenes, y la foto del navegador solo para `main`.
- **Lo demás:** fallo de carga avisado una sola vez; el foco vuelve solo a Mi pantalla (y no mientras se escribe); cerrar la ventana avisa al núcleo; «Borrar lo que recuerda» olvida cookies y datos; al cerrar Mi pantalla no queda ninguna ventana y el proceso termina.
- **Con el núcleo de verdad** (16 comprobaciones): `aula_core::Core` conectado a ese anfitrión, con las órdenes de Mi pantalla: «Ver solo yo», «Mostrar a los alumnos», tecla B, el presentador dentro de la página, «Reproducir» de un clic y terminar la clase.

**Lo que esta prueba no es:** no es Windows ni WebView2 (el motor es WebKitGTK y las ventanas las maneja openbox); hay **un solo monitor** (Xvfb no simula dos: «proyectado» es pantalla completa en el único); las páginas son de prueba, ningún sitio real; y la interfaz de verdad no participa (se prueba con Playwright sobre el navegador simulado). La interfaz real con la ventana real solo se probó junta en la comprobación manual de la sección 4, en Linux.

`tools/tipos-windows/comprobar.sh` compila `src-tauri/src/navegador_win.rs` para Windows desde Linux contra las mismas versiones de Tauri, `webview2-com` y `windows`. Dice que cada llamada a WebView2 existe y tiene los tipos correctos. **No ejecuta nada.**

## 6. Límites: lo que no está comprobado

- **Nada se ejecutó en Windows ni en WebView2.** Solo comprobado de tipos: silencio nativo, resultado de la carga, página de error del motor desactivada, teclas del presentador antes que la página, diálogos y autocompletado desactivados, permisos, enlaces que abren otros programas, caída del proceso, historial y la foto (`CapturePreview`).
- **La carga inicial en Windows:** que el instalador NSIS deje la carpeta `carga-inicial` donde la aplicación la busca y que WebView2 lea el PDF al abrir. Si fallara, la aplicación sigue funcionando: avisa una vez y el profesor puede traer el manual desde su propio PDF.
- **Dos monitores:** dos ventanas a pantalla completa sobre el proyector (cuál queda encima, la barra de tareas), el foco después de mostrar y la colocación con distinta escala en cada pantalla.
- **Sitios reales:** ninguna prueba abrió Facebook, TikTok, Instagram, Google Drive ni Google. Las direcciones del reproductor de cada plataforma se arman y se prueban como texto. Que cada una funcione como página, y que el guion alcance su video, es una suposición; por eso existen «Probar de otra forma», «Ver solo yo» y «Abrir en otro navegador».
- **La comprobación de conexión** solo corrió contra este equipo: nunca contra un sitio real, un portal cautivo ni el proxy de un colegio.
- **El video de un material** (`aula://`) después de cerrar el protocolo: WebKitGTK no reproduce video de un protocolo propio, ni antes ni después del cambio. Solo se comprobó que la petición llega y se sirve.
- **La última defensa del silencio** (destruir la ventana si una página oculta sigue sonando y el motor no confirmó el silencio) y **la página que deja de responder** no se pudieron provocar.
- Si algo de esto falla en el equipo del profesor: Ajustes → «Páginas web en clase» → apagar **Mostrar páginas web dentro de la aplicación**. Todo vuelve a ser como en la versión 1.0.

---

## Lista de verificación en Windows

Pendiente de hacer en el PC del profesor (no se puede hacer desde la nube):

- [ ] Descargar el instalador desde GitHub Actions e instalar sin permisos de administrador.
- [ ] Ver y aceptar el aviso de SmartScreen («Más información → Ejecutar de todas formas»).
- [ ] La aplicación abre **sin Internet** (desconectar el WiFi antes).
- [ ] Agregar un PDF real (exportado desde PowerPoint) y un **video MP4** real; el video se reproduce y permite adelantar y retroceder.
- [ ] En Ajustes → Proyector, ponerle nombre a cada pantalla, usar «Probar aquí» y arrastrar la ventana de Aula Digital a la otra pantalla: la lista y la pantalla de alumnos se cambian solas.
- [ ] Conectar el proyector en modo **Extender**: la pantalla de alumnos aparece a pantalla completa en el proyector y Mi pantalla conserva el foco.
- [ ] La tecla **B** y un presentador inalámbrico funcionan.
- [ ] Desconectar el cable HDMI en plena clase: la clase sigue; al reconectar, «Volver a proyectar».
- [ ] En modo **Duplicar**, la app avisa que solo se detecta una pantalla.
- [ ] Ajustes → «Probar con mi celular» en la red del aula; aceptar el aviso del Firewall de Windows (**Redes privadas**).
- [ ] Clase con al menos 5 celulares reales (Android e iPhone).
- [ ] Compartir por Teams o Zoom solo la ventana «Pantalla de alumnos».
- [ ] Crear una copia de seguridad, desinstalar, reinstalar y restaurarla.
- [ ] Cerrar y volver a abrir: todo sigue ahí.
- [ ] Arrastrar un **PowerPoint real** del profesor: se convierte con PowerPoint (o LibreOffice) y se ve bien en el proyector.
- [ ] Crear diapositivas propias en una clase y dictarlas con el presentador inalámbrico.
- [ ] Agregar un enlace de YouTube y reproducirlo en el proyector durante una clase (con Internet): Reproducir, Pausar, ±10 s y volumen desde Mi pantalla.
- [ ] Con un PowerPoint real del profesor (por ejemplo, una plantilla de Canva exportada a .pptx): cambiar textos sobre el diseño, proyectarlo y descargarlo como PowerPoint. Abrir el archivo descargado en PowerPoint y en LibreOffice Impress.
- [ ] En el editor de diapositivas, importar un PowerPoint real del profesor de las tres formas (igual que el original, como texto y con la IA) y proyectarlo.
- [ ] Poner temas a varios materiales reales y encontrarlos por tema, en Materiales y al armar una clase.
- [ ] Traer el texto vigente de la ley de tránsito desde la página oficial (por ejemplo, la Secretaría del Senado o Función Pública): revisar que las notas «modificado por…» y las infracciones con su multa salgan bien. Después, escribir los valores oficiales del año (UVB y salario mínimo diario).
- [ ] Traer artículos desde la página o el PDF oficial de la ley de tránsito vigente y revisar que se separen bien.
- [ ] Seguir la [prueba en 10 minutos](DEMO.md#probarla-en-10-minutos-en-windows) con la demostración; su video (WebM) se reproduce en el proyector y, al salir, no queda nada.
- [ ] Cerrar la aplicación en plena demostración y volver a abrirla: abre con los datos del profesor, sin restos de la demostración.
- [ ] (Opcional) Ollama instalado con un modelo pequeño: generar preguntas y diapositivas.
- [ ] Traer el **manual oficial de conducción** (PDF de la ANSV o del Ministerio de Transporte) con «Desde un PDF»: revisar que salgan sus secciones en orden, agrupadas por los temas del índice (plegados), el glosario y que «Ver en el PDF» abra la página correcta.
- [ ] **Carga inicial (1.2.0).** Instalar en un equipo donde nunca estuvo Aula Digital y abrirla: a los pocos segundos avisa «Manual de referencia para la conducción de vehículos ya está en Normativa, separado por temas». En **Normativa** está la guía con sus secciones por temas y «Ver en el PDF» abre la página; en **Materiales** está el PDF; en **Inicio**, el paso 1 de **Para empezar** dice «Listo». Cerrar y abrir: no se duplica.
- [ ] **Actualizar desde la 1.1.0** con el manual ya traído a mano: no aparece una segunda guía. Sin el manual: aparece solo.
- [ ] Borrar la guía y volver a cargarla con **Traer artículos → Desde un PDF → Usar el manual que viene con Aula Digital**.
- [ ] **El manual como diccionario (1.2.0).** En Normativa, pulsar **Usar este tema en una clase** en «2.1.2. Normas de tránsito», crear la clase y abrirla: están sus 7 secciones, cada una con «pág. N». En esa clase, **Manual o norma** → buscar «glorieta» y «alcohol»: sale el trozo resaltado con su página. Dictar la clase con el proyector: arriba dice el manual y la página, y se lee desde el fondo del salón.
- [ ] Traer **otra vez** el mismo PDF: avisa «Ya tiene…», no duplica y dice cuántas quedaron igual. Pulsar **Ya revisé todo** y comprobar que nada queda «Pendiente de validación».
- [ ] Poner en una clase una **sección larga** del manual y proyectarla: se lee desde el fondo del salón, dice «1 de N», «Siguiente» pasa de pantalla y nada queda cortado ni tapa la nota amarilla. Probarlo en el proyector real (si no es panorámico, la letra puede bajar un poco: debe seguir leyéndose).
- [ ] Instalar desde **Releases** la versión publicada; luego publicar una versión siguiente (por ejemplo 1.0.1) y comprobar que la copia instalada avisa, actualiza sola y muestra las novedades, sin perder clases.
- [ ] Escribir una sugerencia y enviarla por WhatsApp o correo (si el instalador trae el destino) o copiando el texto.

### Navegador de la clase (páginas web y videos de otras plataformas)

Versión 1.1.0. **Nada de esto se ha ejecutado nunca en Windows.** Hace falta el proyector en modo Extender e Internet; son unos 20 minutos. Conviene hacerlo **antes** de usarlo en una clase de verdad.

Primero, lo que cambió para todos los materiales (el protocolo `aula://` ahora solo responde a las páginas de la aplicación):

- [ ] En una clase, mostrar un **PDF**, un **video MP4** de Materiales (adelantarlo casi hasta el final) y una **imagen**: se ven en Mi pantalla y en el proyector como antes.

Los 13 pasos:

- [ ] 1. Clase con un enlace a una página web y el proyector abierto. **Mostrar a los alumnos**: ¿la página queda a pantalla completa en el proyector, encima de la tarjeta, sin la barra de tareas? Pulse **B** enseguida en el portátil: ¿se oculta?
- [ ] 2. Con un video de YouTube sonando en el navegador de la clase, pulse B: ¿desaparece la imagen **y se corta el sonido**? B otra vez: ¿sigue donde iba?
- [ ] 3. Haga clic con el ratón dentro de la página proyectada; después pulse B y después el presentador: ¿funcionan los dos?
- [ ] 4. Espere 5 segundos sin tocar la página y pulse →: ¿avanza la clase?
- [ ] 5. **Traer a mi pantalla**: ¿es la misma página, en el mismo lugar? ¿Los alumnos ven la tarjeta?
- [ ] 6. Un enlace de un video de Facebook (de una página pública): **Reproducir**. ¿Se ve solo el video? ¿Obedecen la pausa, ±10 s y el volumen? Repita con **Probar de otra forma**. Repita con un video de TikTok y con un enlace corto `fb.watch`. Si puede, también con Instagram y con un video de Google Drive.
- [ ] 7. Un enlace que abre otra ventana y un enlace a un PDF: ¿se abre en la misma ventana? ¿No se descarga nada (aparece el aviso «Esta página quiso descargar un archivo…»)?
- [ ] 8. Google Maps → «mi ubicación»: no aparece ninguna pregunta en el proyector.
- [ ] 9. Desconecte la red y abra un enlace: mensaje en español en las dos pantallas, sin una página de error del navegador.
- [ ] 10. Pulse **Navegador** y escriba `http://tauri.localhost` en la caja: «Esa dirección no se puede abrir aquí.»
- [ ] 11. Entre y salga de la pantalla completa propia de un video: ¿el proyector sigue a pantalla completa?
- [ ] 12. Cierre la aplicación con una página abierta y vuelva a abrirla: arranca normal y no queda nada en el proyector.
- [ ] 13. Desconecte el proyector con una página mostrada y vuelva a conectarlo: no aparece nada hasta quitar **Ocultar pantalla**.

Además:

- [ ] Con una página proyectada, haga clic dentro de ella y **no toque nada 6 segundos**: después, la tecla B y el presentador funcionan sin hacer clic en Mi pantalla (el teclado vuelve solo).
- [ ] Con una página proyectada, clic dentro y pulse AvPág en el presentador: pasa de punto **una sola vez**.
- [ ] **Ver solo yo** y AvPág dentro de la página: **desplaza la página**, no pasa de punto.
- [ ] **Ver solo yo** en el portátil (sobre todo si es de 1366×768 o tiene la letra de Windows al 125 % o 150 %): la ventana de la página queda arriba a la derecha y **deja ver la barra de abajo** de Mi pantalla, con **Mostrar a los alumnos**.
- [ ] La foto de la página aparece en el recuadro de Mi pantalla y se renueva; un clic y la rueda sobre la foto llegan al lugar correcto de la página.
- [ ] Ajustes → **Borrar lo que recuerda el navegador de la clase**: no se ve ninguna ventana, y una página con una cuenta abierta la pide de nuevo.
- [ ] Un enlace `mailto:` o de WhatsApp dentro de una página: no aparece «¿Abrir la aplicación…?».
- [ ] Un video de una lista (YouTube **Abrir como página**, con «Solo el video»): al terminar no empieza el siguiente.
- [ ] Cierre la ventana de la página con Alt+F4 estando proyectada: Mi pantalla vuelve a «nada abierto».
- [ ] Ajustes → apague **Mostrar páginas web dentro de la aplicación**: los enlaces vuelven a «Abrir en el navegador», como en la versión 1.0.

Si el paso 1 o el 2 fallan, no use la función en clase: déjela apagada en Ajustes y avise con **Sugerencias**.

## Cómo repetir las pruebas

```bash
cargo test -p aula-core
npm test && npm run typecheck
npx vite build && node scripts/check-audience-bundle.mjs dist
cargo test -p aula-digital
npm run build:bridge && cargo build -p aula-bridge && npx playwright test
python3 tools/humo-navegador/humo.py        # Linux: Xvfb, openbox, xdotool, wmctrl y x11-utils
tools/tipos-windows/comprobar.sh            # solo tipos; una vez: rustup target add x86_64-pc-windows-msvc
```
