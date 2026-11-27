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
- **Decisión:** El estado de la clase y de la proyección vive en Rust. Mi pantalla envía comandos; Rust emite eventos tipados: `private-state` solo a la ventana `main` y `audience-view` solo a la ventana `audience`, usando la emisión dirigida a una ventana. Pinia es una copia de solo lectura para mostrar.
- **Consecuencias:** Si una ventana se cierra o recarga, pide el estado actual al abrirse y continúa sin pérdidas.

## ADR-04 — Pantalla de alumnos aislada: entrada separada, permisos propios y `AudienceView`

- **Estado:** Aceptada
- **Contexto:** Es el requisito más crítico. Ocultar elementos con CSS o con `v-if` es frágil.
- **Decisión:**
  1. Una **entrada de Vite separada** (`audience/index.html`) con un paquete mínimo que no importa nada del panel del profesor.
  2. Una **capability de Tauri propia** (`capabilities/audience.json`, con `"windows": ["audience"]`) que solo permite escuchar eventos. No hay acceso a la base de datos, al sistema de archivos ni a comandos administrativos. Los archivos se leen mediante el protocolo de recursos, limitado a la carpeta de la biblioteca.
  3. Solo recibe `AudienceView`, una estructura sin campos privados, construida por una única función en Rust con tests.
- **Consecuencias:** Un error en la interfaz del profesor no puede filtrar notas al proyector, porque el código y los datos ni siquiera están en esa ventana.

## ADR-05 — Biblioteca de archivos administrada

- **Estado:** Aceptada
- **Decisión:**
  - Los archivos se **copian** a la biblioteca (por defecto en `AppData\Local\…`, configurable a otro disco) con un **UUID** como nombre y un **SHA-256** para detectar duplicados.
  - La base de datos guarda rutas **relativas** a la biblioteca.
  - Antes de copiar se validan la extensión, el tipo real (firma del archivo) y el tamaño. Nunca se ejecutan los archivos importados. Se previene el path traversal.
  - Los archivos se muestran con el protocolo de recursos de Tauri (`convertFileSrc`), con el `scope` limitado a la biblioteca.
- **A verificar (Hito 4):** que los saltos dentro de videos grandes funcionen bien con el protocolo de recursos en Windows. Si no, servir los videos desde un servidor local en `127.0.0.1`.

## ADR-06 — Preguntas con celular: servidor `axum` embebido, bajo demanda

- **Estado:** Propuesta (se confirma en el Hito 6)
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

- **Estado:** Propuesta (se confirma en el Hito 2)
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

- **Estado:** Propuesta (Hito 8)
- **Decisión:** La clave de Gemini se guarda con el crate `keyring` (Administrador de credenciales de Windows). Nunca va en SQLite, ni en archivos de configuración, ni en logs, ni en el frontend.

## ADR-10 — Interfaz sin kit de componentes pesado

- **Estado:** Aceptada
- **Decisión:** Componentes base propios (botón, tarjeta, diálogo, aviso, lista ordenable) con variables CSS para los temas claro y oscuro. Iconos SVG con una librería que permita importar solo los iconos usados (por ejemplo, `lucide-vue-next`), a confirmar en el Hito 1.
- **Consecuencias:** Menos dependencias, control total del tamaño de los botones y del contraste, y una carga más rápida.

## ADR-11 — Código en inglés, interfaz en español

- **Estado:** Aceptada
- **Decisión:** Identificadores, tablas y archivos en inglés. Todos los textos visibles en `src/texts/es.ts` (y equivalentes en `audience/` y `student-web/`), con el vocabulario del Plan maestro (sección 3). No se agrega `vue-i18n` mientras haya un solo idioma.
