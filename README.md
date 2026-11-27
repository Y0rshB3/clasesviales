# Aula Digital del Profesor

Aplicación de escritorio para Windows que permite a un profesor de clases teóricas de conducción **preparar y dictar sus clases desde un solo lugar**:

- Clases organizadas por módulos, con un plan de tiempo (60–90 min).
- Presentaciones PDF, videos, imágenes y enlaces.
- **Mi pantalla** (privada) y **Pantalla de alumnos** (proyector): los alumnos solo ven lo que el profesor decide.
- Banco de preguntas y biblioteca de normativa.
- **Preguntas con celular**: los alumnos responden en vivo por el WiFi del aula, sin instalar nada y sin Internet.
- Funciona sin Internet. Asistente de IA opcional (más adelante).

## Estado

**Hito 0 (planificación) completado.** Próximo paso: Hito 1, el esqueleto de la aplicación de escritorio.

## Documentación

| Documento | Contenido |
|---|---|
| [`docs/PLAN_MAESTRO.md`](docs/PLAN_MAESTRO.md) | Producto, flujos, arquitectura, hitos, criterios de aceptación, riesgos y preguntas para el profesor |
| [`docs/DECISIONES_TECNICAS.md`](docs/DECISIONES_TECNICAS.md) | Decisiones de arquitectura (ADR) |
| [`docs/referencia/v1-documento-original.md`](docs/referencia/v1-documento-original.md) | Documento original (v1) |

## Stack

Tauri 2 · Vue 3 · TypeScript · Vite · Pinia · Vue Router · SQLite (rusqlite) · pdf.js · axum (red local)
