# Informe de pruebas

**Fecha:** 2 de diciembre de 2026
**Entorno:** contenedor Linux (Ubuntu 24.04) con Rust 1.97, Node 22, Chromium (Playwright 1.63) y WebKitGTK 2.52.
**Resultado general:** todas las pruebas automáticas pasan.

| Nivel | Herramienta | Pruebas | Resultado |
|---|---|---|---|
| Núcleo (datos, privacidad, red local, respaldo, IA, PowerPoint, diapositivas, demostración, normativa, guías de estudio, actualizador, sugerencias) | `cargo test -p aula-core` | 190 | ✅ 190 de 190 |
| Lógica de la interfaz | Vitest | 45 | ✅ 45 de 45 |
| Tipos de toda la interfaz | `vue-tsc` | — | ✅ sin errores |
| Paquete de la pantalla de alumnos sin código privado | `scripts/check-audience-bundle.mjs` | 6 archivos | ✅ |
| Recorrido completo con celulares simulados, PowerPoint, diapositivas, demostración, duraciones, normativa, el manual como guía de estudio, sugerencias y actualizador | Playwright + `aula-bridge` | 69 | ✅ 69 de 69 |
| Video de demostración (profesor, proyector y 2 celulares) | Playwright + ffmpeg (`npm run demo:video`) | 1 recorrido | ✅ |
| Aplicación de escritorio real (Tauri) | WebDriver (`tauri-driver`) en Xvfb | 1 recorrido | ✅ |

Las pruebas de 2 a 5 se repiten en cada envío al repositorio (GitHub Actions, `.github/workflows/ci.yml`). Ese mismo workflow ejecuta las pruebas del núcleo **en Windows** y compila el **instalador NSIS**.

---

## 1. Núcleo en Rust (190 pruebas)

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
- En clase, el enlace de YouTube se proyecta como `online_video` y empieza en `?t=90`. Se controla con los mismos comandos que un video propio (reproducir, avanzar 10 s). Un enlace que no es video sigue siendo «Abrir en el navegador».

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
- Con el texto real del manual oficial (prueba manual `guide_from_file`, que no se ejecuta en CI): salen todas sus secciones y unos 100 términos del glosario.

**Actualizador** (`update.rs`)
- Las versiones se comparan por número (1.10.0 > 1.9.2). La misma versión o una anterior no cuentan como nuevas.
- Instalar guarda antes una copia de seguridad y deja las novedades para mostrarlas; no se puede durante una clase; si falla, no cambia nada.

**Sugerencias** (`repo/suggestions.rs`): no se guardan vacías; se marcan como enviadas una sola vez y se pueden borrar.

## 2. Interfaz: Vitest (45 pruebas)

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
- **Enlaces de video**: la interfaz reconoce los mismos que el núcleo (para las etiquetas y los controles).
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

## 3. Extremo a extremo: Playwright (69 pruebas, 76 capturas)

`npx playwright test`. Se usa el **mismo núcleo** que la aplicación (mediante `aula-bridge`), la **interfaz real** en Chromium (el motor de WebView2), una segunda página como **pantalla de alumnos** (1280×720) y **celulares Pixel 7** simulados que se conectan al servidor de red local real.

| # | Recorrido | Qué se comprueba |
|---|---|---|
| 1 | Bienvenida | Detecta 2 pantallas y crea un módulo y una clase de 90 min con 7 partes que suman 90 |
| 2 | Armar la clase | Agrega un PDF (6 páginas, usa 1 a 3), un video, el mismo PDF (páginas 4 a 6) desde la biblioteca, una imagen, 3 preguntas pegadas desde Word y una nota privada |
| 3 | Normativa, materiales, preguntas, inicio | Fuente y artículo «Pendiente de validación»; 3 materiales; 3 preguntas; «Continuar» |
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
- [ ] Traer el **manual oficial de conducción** (PDF de la ANSV o del Ministerio de Transporte) con «Desde un PDF»: revisar que salgan sus secciones en orden, el glosario y que «Ver en el PDF» abra la página correcta.
- [ ] Instalar desde **Releases** la versión publicada; luego publicar una versión siguiente (por ejemplo 1.0.1) y comprobar que la copia instalada avisa, actualiza sola y muestra las novedades, sin perder clases.
- [ ] Escribir una sugerencia y enviarla por WhatsApp o correo (si el instalador trae el destino) o copiando el texto.

## Cómo repetir las pruebas

```bash
cargo test -p aula-core
npm test && npm run typecheck
npx vite build && node scripts/check-audience-bundle.mjs dist
npm run build:bridge && cargo build -p aula-bridge && npx playwright test
```
