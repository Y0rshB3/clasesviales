# Aula Digital del Profesor
## Documento maestro de producto, arquitectura y prompt de implementación para Claude

**Versión:** 1.0  
**Fecha:** 27 de noviembre de 2026  
**Plataforma inicial:** Windows 10/11  
**Tipo:** Aplicación de escritorio local, offline-first  
**Usuario inicial:** Un profesor  
**Objetivo:** Preparar e impartir clases desde una sola aplicación, con privacidad al proyectar y asistencia de IA opcional.

---

# 1. Visión del producto

Aula Digital del Profesor es una aplicación de escritorio para organizar e impartir clases teóricas de conducción. Debe reunir en un solo lugar:

- Presentaciones y documentos.
- Videos locales y enlaces online, incluidos enlaces de Facebook cuando su reproducción esté permitida.
- Banco de preguntas y evaluaciones.
- Biblioteca de normativa y artículos relacionados.
- Organización de clases por módulos y temas.
- Una pantalla privada para el profesor y otra pantalla limpia para proyectar.
- Un asistente de IA opcional para preparar clases, generar preguntas y sugerir mejoras.

La aplicación debe funcionar sin conexión para todos los recursos que se hayan importado y almacenado localmente. La conexión a Internet será complementaria, no un requisito para iniciar o impartir una clase preparada.

## Principio central

**El profesor controla todo desde su pantalla privada; los estudiantes solo ven el contenido que el profesor decide enviar a la pantalla de audiencia.**

No se debe confundir proyectar una ventana con duplicar todo el escritorio de Windows. La aplicación debe favorecer el modo de pantalla extendida y permitir elegir explícitamente el monitor de audiencia.

---

# 2. Objetivos del MVP

El MVP debe demostrar este flujo de principio a fin:

1. Instalar Aula Digital en Windows.
2. Abrir la aplicación sin Internet.
3. Crear un módulo y una clase.
4. Importar una presentación PDF.
5. Importar un video MP4.
6. Crear o importar preguntas.
7. Asociar una pregunta con un artículo de normativa.
8. Conectar un segundo monitor o proyector.
9. Abrir una ventana de audiencia independiente.
10. Mostrar en el proyector una diapositiva, video o pregunta.
11. Seguir controlando la clase desde el monitor privado.
12. Comprobar que notas, respuestas correctas, archivos, controles y asistente IA nunca aparecen accidentalmente en la pantalla de audiencia.

## Fuera del MVP inicial

- Aplicación móvil.
- Portal de estudiantes.
- Multiusuario y roles institucionales.
- Sincronización cloud obligatoria.
- Analítica avanzada de estudiantes.
- Descarga automatizada de videos protegidos o restringidos.
- Editor completo de PowerPoint.
- Integración no autorizada con Transiteca o Facebook.

---

# 3. Arquitectura tecnológica propuesta

## Stack

| Capa | Tecnología | Uso |
|---|---|---|
| Escritorio | Tauri 2 | Empaquetado y capacidades nativas |
| Frontend | Vue 3 | Interfaz |
| Lenguaje | TypeScript | Tipado |
| Bundler | Vite | Desarrollo y build |
| Estado | Pinia | Estado compartido |
| Navegación | Vue Router | Vistas |
| Base de datos | SQLite | Datos locales |
| Backend nativo | Rust | Comandos y servicios Tauri |
| PDF | PDF.js | Visualización de documentos |
| Video | HTML5 Video | Reproducción de archivos locales |
| IA local | Ollama | Modelos locales opcionales |
| IA online | Gemini API, opcional | Proveedor remoto con cuota gratuita disponible según modelo y condiciones |
| Pruebas | Vitest + Playwright, si procede | Tests |

No incorporar Laravel en el MVP. No hace falta un servidor HTTP propio para el funcionamiento principal. Mantener la arquitectura preparada para añadir en el futuro un backend remoto sin acoplar el frontend a él.

## Diagrama lógico

```mermaid
flowchart TB
    A["Aula Digital - Windows"] --> B["Vue 3 + TypeScript"]
    B --> C["Panel privado del profesor"]
    B --> D["Ventana de audiencia"]
    B --> E["Pinia: estado de clase"]
    C --> E
    D --> E
    E --> F["Tauri 2 / Rust"]
    F --> G["SQLite"]
    F --> H["Almacenamiento local"]
    H --> I["PDF y documentos"]
    H --> J["Videos e imágenes"]
    F --> K["Servicio IA"]
    K --> L["Ollama local"]
    K --> M["Gemini remoto opcional"]
```

## Reglas de arquitectura

- Separar dominio, interfaz, persistencia y adaptadores externos.
- La lógica de negocio no debe depender directamente de Ollama o Gemini.
- Usar interfaces/adaptadores para los proveedores de IA.
- La aplicación debe seguir funcionando si un proveedor de IA no está instalado, no tiene conexión o supera su cuota.
- La base de datos almacena metadatos y relaciones; los archivos grandes se guardan en el filesystem.
- No cargar videos completos en memoria.
- No guardar claves API en el repositorio ni en el frontend compilado.
- Mantener los permisos de Tauri lo más restrictivos posible.
- No exponer el servidor local de Ollama a la red: utilizar localhost.
- Manejar errores con mensajes comprensibles para un profesor no técnico.

---

# 4. Modo de privacidad y proyección

Esta funcionalidad es crítica y debe diseñarse antes de completar el resto del producto.

## Dos ventanas independientes

### A. Ventana privada del profesor

Contiene:

- Navegación por módulos y clases.
- Lista de recursos.
- Controles de presentación y video.
- Notas privadas.
- Asistente IA y sus conversaciones.
- Respuestas correctas.
- Herramientas para preparar preguntas.
- Configuración de proyección.
- Vista previa de lo que se está proyectando.
- Botón de pantalla de espera/emergencia.

### B. Ventana de audiencia

Contiene exclusivamente:

- Diapositivas.
- Videos.
- Preguntas.
- Imágenes.
- Artículos o extractos seleccionados por el profesor.
- Pantalla de espera.

Nunca debe renderizar:

- Notas privadas.
- Respuestas correctas antes de revelarlas.
- Conversaciones o resultados internos de IA.
- Archivos recientes.
- Menús administrativos.
- Notificaciones internas.
- Claves, tokens o información de configuración.

## Comportamiento esperado

- Detectar los monitores disponibles mediante las capacidades nativas de Tauri/Rust.
- Permitir seleccionar monitor de audiencia.
- Crear, mover, redimensionar y cerrar la ventana de audiencia.
- Permitir pantalla completa.
- Mantener la ventana privada en el monitor del profesor.
- Sincronizar ambas ventanas mediante eventos tipados y estado de clase.
- No asumir que el segundo monitor siempre es el proyector.
- Si se desconecta el proyector, conservar la sesión y mostrar un estado claro en el panel privado.
- Si la ventana de audiencia se cierra, no cerrar ni perder la clase.
- Al iniciar la proyección, mostrar primero una pantalla neutra; no revelar automáticamente el último contenido privado.
- Incluir un botón de emergencia que cambie la audiencia a una pantalla neutra.
- Al terminar la clase, limpiar el contenido de audiencia y regresar a la pantalla de espera.

## Compartir por videoconferencia

Si el profesor usa Teams, Zoom u otra aplicación:

- Recomendar compartir únicamente la ventana de audiencia.
- No afirmar que Aula Digital puede controlar lo que otra aplicación comparte.
- Mostrar una advertencia si la configuración de Windows está en duplicar pantallas.
- Explicar que compartir el escritorio completo puede exponer otras ventanas o notificaciones.
- Probar el comportamiento con herramientas de captura de pantalla y grabación.

**Importante:** la privacidad de la aplicación no puede garantizar que Windows, un driver, una aplicación externa o una configuración de duplicación no exponga información. Debe existir una guía visible de configuración segura.

---

# 5. Módulos funcionales

## 5.1 Dashboard

- Resumen de módulos.
- Clases recientes.
- Acceso rápido a crear clase.
- Estado de conexión.
- Estado de IA local/remota.
- Estado del monitor de audiencia.
- Avisos sobre recursos online no disponibles offline.

## 5.2 Módulos y clases

Un módulo agrupa temas. Una clase pertenece a un módulo y tiene una secuencia ordenada de recursos.

Ejemplo:

- Módulo: Normas de tránsito.
  - Clase: Señalización vial.
  - Clase: Prioridades de paso.
  - Clase: Velocidades permitidas.

Una clase puede incluir presentaciones, videos, preguntas, artículos y notas privadas.

## 5.3 Biblioteca de presentaciones y documentos

MVP:

- Importar PDF desde el explorador de Windows.
- Copiar el archivo al almacenamiento administrado por Aula Digital.
- Mostrar nombre, tamaño, fecha de importación y módulo asociado.
- Visualizar PDF con PDF.js.
- Navegar páginas.
- Enviar una página a la ventana de audiencia.
- Recordar la última página por clase, si el profesor lo permite.
- No modificar el archivo original.
- Manejar archivos faltantes o dañados.

PPTX:

- No implementar un editor propio.
- Dejar preparado un flujo futuro de conversión mediante LibreOffice instalado, si se valida su disponibilidad y licencia.
- En MVP, explicar que se recomienda exportar PowerPoint a PDF.

## 5.4 Videoteca

- Importar MP4 locales inicialmente.
- Guardar archivos en almacenamiento administrado.
- Reproducir, pausar, avanzar y retroceder.
- Controlar volumen y pantalla completa.
- Asociar video a módulo y clase.
- Guardar enlaces web como recursos online.
- Mostrar estado online/offline.
- No intentar evadir restricciones, autenticación, DRM o controles de descarga de Facebook.
- Si un video de Facebook no se puede reproducir integrado, ofrecer abrir el enlace en navegador.
- Permitir importar una copia local únicamente cuando el usuario tenga derecho o autorización para almacenarla.

## 5.5 Banco de preguntas

- Pregunta de selección única.
- Varias opciones.
- Respuesta correcta.
- Explicación.
- Dificultad o categoría opcional.
- Fuente o referencia.
- Asociación con uno o varios artículos de normativa.
- Activar/desactivar pregunta.
- Buscar y filtrar.
- Mostrar pregunta en audiencia sin revelar solución.
- Revelar solución solo por acción explícita del profesor.

No utilizar contenido generado por IA como pregunta oficial sin revisión y aprobación humana.

## 5.6 Biblioteca de normativa

- Artículos, normas y documentos fuente.
- Nombre de la fuente.
- Número de artículo.
- Texto o extracto.
- Fecha de vigencia/consulta, cuando se conozca.
- URL o referencia de origen.
- Categoría.
- Relación con preguntas y clases.

La aplicación no debe inventar legislación. Si el contenido no tiene fuente verificable, marcarlo como material pendiente de validación.

No hacer scraping de Transiteca ni de servicios protegidos. La carga inicial debe ser manual o mediante fuentes y mecanismos autorizados.

## 5.7 Modo clase

- Iniciar clase preparada.
- Mostrar lista ordenada de recursos en el panel privado.
- Enviar recurso seleccionado a audiencia.
- Navegar anterior/siguiente.
- Cambiar entre PDF, video, pregunta e imagen sin salir del modo clase.
- Pantalla de espera.
- Atajos de teclado configurables.
- Indicador claro de qué contenido está viendo el público.

Atajos sugeridos:
- Flecha izquierda/derecha: página o recurso anterior/siguiente.
- Espacio: reproducir/pausar video.
- Escape: salir de pantalla completa, no cerrar inesperadamente toda la clase.
- Tecla configurable: pantalla neutra de emergencia.

---

# 6. Asistente de IA

## Objetivo

Un asistente que ayude al profesor a preparar contenido educativo. No es un sustituto del docente ni una fuente legal oficial.

## Proveedores

### Proveedor local: Ollama

- Comprobar si Ollama está instalado y disponible.
- Consultar los modelos locales disponibles.
- Permitir seleccionar un modelo instalado.
- No descargar modelos automáticamente sin confirmación.
- Mostrar requisitos de espacio y advertir que el rendimiento depende de RAM, CPU y GPU.
- Permitir probar conexión.
- Ejecutar solicitudes a localhost.
- Soportar cancelación, timeout y errores.
- No enviar documentos a Internet cuando el proveedor elegido sea local.

La versión de Windows de Ollama ofrece una API local, normalmente en `http://localhost:11434`. Verificar la documentación vigente antes de implementar el cliente.

### Proveedor online: Gemini API

- Opcional.
- El usuario debe configurar su propia API key.
- Consultar el modelo y los límites disponibles en la documentación oficial vigente.
- No prometer cuota gratuita permanente ni límites fijos.
- Explicar que la cuota gratuita puede cambiar y que Google indica que los datos del nivel gratuito pueden utilizarse para mejorar sus productos.
- Mostrar una advertencia antes de enviar documentos o datos al proveedor remoto.
- No enviar información privada por defecto.
- No incrustar la API key en el frontend ni en el repositorio.
- Guardar secretos mediante almacenamiento seguro del sistema operativo o un mecanismo seguro equivalente.
- Nunca registrar claves o prompts sensibles en logs.

### Sin proveedor

Toda la aplicación debe funcionar. Desactivar solo las funciones de IA y mostrar una explicación.

## Interfaz del asistente

Sección privada del profesor con acciones rápidas:

1. Generar preguntas.
2. Crear simulacro.
3. Explicar un artículo.
4. Resumir un documento.
5. Mejorar una presentación.
6. Proponer ejemplos prácticos.
7. Crear objetivos de aprendizaje.
8. Preparar una secuencia de clase.

## Flujo de generación de preguntas

El profesor selecciona:
- Tema.
- Documento o artículos de referencia opcionales.
- Cantidad de preguntas.
- Dificultad.
- Número de opciones.

La IA devuelve una estructura validada:

```json
{
  "questions": [
    {
      "question": "Texto de la pregunta",
      "options": [
        "Opción A",
        "Opción B",
        "Opción C",
        "Opción D"
      ],
      "correctOptionIndex": 1,
      "explanation": "Explicación de la respuesta",
      "sourceReferences": [
        {
          "sourceId": "source-id",
          "article": "Artículo relacionado"
        }
      ],
      "needsLegalReview": true
    }
  ]
}
```

- Validar el JSON con un esquema.
- Si no es válido, permitir reintento controlado.
- Mostrar resultados en borrador.
- Permitir editar, aprobar o descartar.
- No insertar automáticamente preguntas en el banco.
- No afirmar que una referencia legal es correcta si no se ha cotejado con la fuente almacenada.

## Flujo de mejora de presentaciones

Para el MVP:
- Extraer texto de PDF cuando sea posible.
- Enviar solo el texto seleccionado o el documento después de consentimiento explícito.
- Proponer mejoras de claridad, estructura, ortografía y ejemplos.
- Identificar temas que parecen carecer de explicación.
- No alterar automáticamente el archivo original.
- Mostrar sugerencias como una lista editable.
- Permitir exportar un resumen de cambios.

No prometer análisis visual completo de diapositivas en la primera versión.

---

# 7. Privacidad y seguridad

- Datos de clase almacenados localmente.
- No telemetría invasiva.
- No enviar documentos o notas a IA remota sin confirmación.
- Separar explícitamente IA local y remota en la interfaz.
- Mostrar proveedor activo en el panel privado.
- Proteger API keys.
- Usar permisos mínimos de Tauri.
- Validar rutas y tipos de archivo.
- Evitar path traversal.
- No ejecutar archivos importados.
- Limitar tamaño de archivos y manejar errores de disco.
- Realizar copias de seguridad de SQLite y metadatos.
- No mostrar datos privados en logs.
- Incluir exportación y restauración de backup.

---

# 8. Modelo de datos inicial

Diseñar migraciones SQLite versionadas. Propuesta de entidades:

- `modules`
- `classes`
- `resources`
- `presentations`
- `videos`
- `questions`
- `answers`
- `legal_sources`
- `legal_articles`
- `question_articles`
- `class_resources`
- `private_notes`
- `settings`
- `ai_provider_settings` (sin guardar secretos en texto plano)
- `ai_generation_history` (con controles de privacidad y borrado)

Relaciones principales:

- Un módulo tiene muchas clases.
- Una clase tiene muchos recursos ordenados.
- Un recurso puede pertenecer a varias clases si se decide reutilizarlo.
- Una pregunta tiene varias respuestas.
- Una pregunta puede asociarse con varios artículos.
- Un artículo pertenece a una fuente normativa.
- Las notas privadas pertenecen a una clase y nunca a la ventana de audiencia.

Guardar rutas relativas administradas por la aplicación cuando sea viable. Incluir identificadores estables y manejo de archivos faltantes.

---

# 9. Organización del proyecto

```text
aula-digital/
├── src/
│   ├── assets/
│   ├── components/
│   │   ├── layout/
│   │   ├── presentation/
│   │   ├── video/
│   │   ├── quiz/
│   │   └── classroom/
│   ├── features/
│   │   ├── modules/
│   │   ├── classes/
│   │   ├── resources/
│   │   ├── presentations/
│   │   ├── videos/
│   │   ├── evaluations/
│   │   ├── legislation/
│   │   ├── projection/
│   │   └── ai-assistant/
│   ├── stores/
│   ├── services/
│   │   ├── database/
│   │   ├── filesystem/
│   │   └── ai/
│   ├── router/
│   ├── types/
│   └── views/
├── src-tauri/
│   ├── capabilities/
│   ├── src/
│   │   ├── commands/
│   │   ├── database/
│   │   ├── filesystem/
│   │   ├── windows/
│   │   └── main.rs
│   └── tauri.conf.json
├── tests/
├── docs/
└── README.md
```

Ajustar esta estructura según las convenciones reales de Tauri 2 y Vue 3. No crear carpetas vacías sin propósito.

---

# 10. Diseño visual

Dirección recomendada: profesional, moderno y accesible.

- Tema claro como predeterminado.
- Tema oscuro opcional.
- Azul institucional como color de acento.
- Tipografía legible.
- Navegación lateral.
- Controles grandes y claros durante la clase.
- Evitar interfaces recargadas.
- Diseñar pensando en un profesor que no necesariamente es experto en tecnología.
- La ventana de audiencia debe tener una estética limpia, sin navegación administrativa.

Vistas principales:
1. Dashboard.
2. Módulos.
3. Editor de clase.
4. Biblioteca de recursos.
5. Banco de preguntas.
6. Biblioteca normativa.
7. Asistente IA.
8. Configuración.
9. Ventana de audiencia.
10. Panel de control de clase.

---

# 11. Plan de trabajo por hitos

No implementar todo de golpe. Trabajar por hitos, compilar y probar cada uno.

## Hito 0 — Inspección y planificación

- Revisar el repositorio existente.
- Identificar versiones de Node, Rust, Tauri y dependencias.
- Confirmar compatibilidad con Windows.
- Proponer estructura.
- Crear decisiones técnicas documentadas.
- No sobrescribir archivos existentes sin inspeccionarlos.

## Hito 1 — Esqueleto de escritorio

- Crear o adaptar Tauri 2 + Vue 3 + TypeScript.
- Configurar Vite.
- Configurar Pinia y Vue Router.
- Crear layout y navegación.
- Crear dashboard.
- Ejecutar en Windows.
- Documentar instalación de desarrollo.

## Hito 2 — Persistencia y biblioteca

- Integrar SQLite.
- Crear migraciones.
- Crear módulos y clases.
- Importar PDF y MP4.
- Gestionar almacenamiento local.
- Probar reinicio y persistencia.

## Hito 3 — Presentaciones y videos

- Visor PDF.
- Reproductor MP4.
- Controles.
- Asociación con clases.
- Errores y recursos ausentes.

## Hito 4 — Banco de preguntas y normativa

- CRUD de preguntas.
- Opciones y respuesta correcta.
- Fuentes normativas.
- Relación pregunta-artículo.
- Modo de pregunta para audiencia.

## Hito 5 — Proyección privada

- Detección de monitores.
- Ventana secundaria de audiencia.
- Comunicación segura entre ventanas.
- Pantalla de espera.
- Controles privados.
- Revelación manual de respuestas.
- Pruebas con monitor físico y captura de pantalla.

## Hito 6 — IA

- Abstracción de proveedor.
- Integración Ollama local.
- Integración Gemini opcional.
- Generación estructurada.
- Revisión humana.
- Advertencias de privacidad.
- Fallback sin IA.

## Hito 7 — Offline, backups y empaquetado

- Verificar funcionamiento sin red.
- Identificar recursos que requieren Internet.
- Backup y restauración.
- Build e instalador Windows.
- Pruebas en una instalación limpia.

---

# 12. Criterios de aceptación del MVP

El MVP no se considera terminado hasta verificar:

- [ ] La aplicación abre sin Internet.
- [ ] Se pueden crear módulos y clases.
- [ ] Se importa y visualiza un PDF local.
- [ ] Se importa y reproduce un MP4 local.
- [ ] Se pueden crear preguntas y opciones.
- [ ] Se puede asociar una pregunta a una referencia normativa.
- [ ] La ventana de audiencia aparece en el monitor elegido.
- [ ] La ventana privada permanece separada.
- [ ] Las notas privadas no aparecen en audiencia.
- [ ] Las respuestas correctas permanecen ocultas hasta revelarlas.
- [ ] La conversación de IA nunca aparece en audiencia.
- [ ] La pantalla de emergencia funciona.
- [ ] Desconectar el monitor no destruye la sesión.
- [ ] Si Ollama no está instalado, la aplicación sigue funcionando.
- [ ] Si Gemini no tiene conexión o cuota, la aplicación sigue funcionando.
- [ ] Los archivos y datos persisten después de cerrar y abrir.
- [ ] El backup puede restaurarse.
- [ ] La aplicación se puede instalar en un Windows limpio.

---

# 13. Instrucciones para Claude: cómo trabajar en este proyecto

Actúa como arquitecto de software senior y desarrollador full-stack especializado en Vue 3, TypeScript, Tauri 2, Rust y SQLite.

Tu responsabilidad es construir Aula Digital del Profesor siguiendo este documento.

## Reglas de trabajo

1. Primero inspecciona el repositorio y los archivos existentes.
2. No asumas que el proyecto está vacío.
3. Antes de escribir código, presenta un plan técnico breve y los riesgos detectados.
4. Implementa por hitos; no generes toda la aplicación en una sola respuesta.
5. No simules funcionalidades con botones que no hagan nada.
6. No uses datos ficticios como si fueran contenido legal real.
7. No inventes artículos, leyes o respuestas oficiales.
8. No expongas datos privados en la ventana de audiencia.
9. No envíes documentos a servicios externos sin consentimiento explícito.
10. Mantén tipado estricto y evita `any` salvo justificación.
11. Usa migraciones para cambios de base de datos.
12. Añade tests a la lógica crítica.
13. Ejecuta los comandos de build y pruebas disponibles después de cada hito.
14. Corrige los errores antes de continuar.
15. Documenta decisiones, dependencias y configuración.
16. Prioriza accesibilidad, rendimiento y simplicidad.
17. No agregues dependencias innecesarias.
18. No descargues modelos de IA automáticamente.
19. No guardes API keys en código fuente.
20. Si una capacidad de Tauri requiere permisos, declara los permisos mínimos y explica su razón.

## Primera tarea de Claude

Comienza exclusivamente con el Hito 0 y Hito 1.

Necesito que:
- Inspecciones el entorno.
- Propongas la estructura definitiva.
- Verifiques las versiones compatibles.
- Inicialices el proyecto si todavía no existe.
- Implementes la estructura visual básica y navegación.
- Consigas que la aplicación abra correctamente en Windows.
- Entregues instrucciones reproducibles para ejecutarla.

No avances a SQLite, IA ni proyección hasta que la base de escritorio esté funcionando y revisada.

Al terminar cada hito, informa:
- Archivos creados o modificados.
- Dependencias añadidas.
- Comandos ejecutados.
- Resultado de build y tests.
- Problemas pendientes.
- Próximo hito recomendado.

**La prioridad absoluta del producto es la confiabilidad de la proyección privada y el funcionamiento offline. La IA es un complemento, no una dependencia.**

---

# 14. Referencias oficiales

Consultar siempre la documentación vigente antes de implementar:

- Tauri 2: https://v2.tauri.app/
- Tauri plugins: https://v2.tauri.app/plugin/
- Vue 3: https://vuejs.org/
- Pinia: https://pinia.vuejs.org/
- SQLite: https://www.sqlite.org/docs.html
- Ollama Windows: https://docs.ollama.com/windows
- Ollama API: https://docs.ollama.com/api
- Ollama FAQ y privacidad: https://docs.ollama.com/faq
- Gemini API pricing: https://ai.google.dev/gemini-api/docs/pricing
- PDF.js: https://mozilla.github.io/pdf.js/

Los límites gratuitos, modelos disponibles, requisitos de hardware y permisos pueden cambiar. Verificarlos al momento de implementar.
