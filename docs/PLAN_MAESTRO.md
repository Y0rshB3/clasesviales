# Aula Digital del Profesor — Plan maestro v2

**Versión:** 2.0 (reemplaza a la v1, conservada en [`referencia/v1-documento-original.md`](referencia/v1-documento-original.md))
**Fecha:** 27 de noviembre de 2026
**Plataforma:** Windows 10/11 · aplicación de escritorio · funciona sin Internet
**Usuario:** un profesor de clases teóricas de conducción (no necesariamente experto en tecnología)
**Decisiones técnicas:** ver [`DECISIONES_TECNICAS.md`](DECISIONES_TECNICAS.md)

---

## Estado de implementación (27/11/2026)

**Hitos 1 a 8 implementados**, con pruebas automáticas en verde (ver [`PRUEBAS.md`](PRUEBAS.md)). Queda pendiente la verificación en el PC del profesor con un proyector y celulares reales (ver la lista de verificación en `PRUEBAS.md`).

Diferencias respecto a este plan, decididas durante la implementación:

- El estado se envía a cada ventana por un **canal propio** (no por eventos de Tauri): ADR-03 y ADR-04.
- Se usa **TypeScript 6.0**, porque `vue-tsc` todavía no funciona con TypeScript 7 (ADR-13).
- Hay una **papelera** con `deleted_at` y las notas se guardan en las clases y sus partes (ADR-14).
- Hay un **puente de pruebas** para ejecutar la interfaz real con el núcleo real en Chromium (ADR-12).
- **Nuevo (a pedido):** los PowerPoint se convierten solos a PDF con los programas instalados, y hay **diapositivas propias** con 5 diseños y notas privadas (ADR-15 y ADR-16; migración de datos v2).
- Los textos más usados están en `src/texts/es.ts`. Los textos propios de cada pantalla están en su vista, siempre en español.

---

## 0. Qué cambia respecto a la v1

| # | Cambio | Por qué |
|---|---|---|
| 1 | **Nuevo: preguntas interactivas con celular por red local** (los alumnos responden desde el navegador del celular, sin instalar nada y sin Internet) | Pedido explícito: clases más participativas |
| 2 | **Nuevo: plan de tiempo para clases de 60–90 min** (bloques con minutos, plantillas, reloj privado y avisos) | Las clases duran entre 1 h y 1 h 30 |
| 3 | **Nuevo: "Sesión"**: una clase es un plan reutilizable; cada vez que se dicta se crea una sesión (fecha, grupo, resultados) | El mismo tema se dicta a varios grupos |
| 4 | **Principios de facilidad y velocidad medibles** (armar una clase en menos de 5 min, sin botón "Guardar", vocabulario sin jerga) | El profesor no conoce mucho de tecnología |
| 5 | **Carga rápida de preguntas**: pegar texto desde Word o importar desde Excel | Hoy el profesor ya tiene preguntas escritas |
| 6 | **Hitos reordenados**: la proyección privada sube al Hito 2 (es lo más crítico y riesgoso); la IA pasa a una fase posterior al MVP | Primero lo que más valor y riesgo tiene |
| 7 | **Corrección de arquitectura**: Pinia no se comparte entre ventanas; el núcleo en Rust es la fuente de verdad y cada ventana recibe solo los datos que le corresponden | En Tauri cada ventana es un contexto JavaScript separado |
| 8 | **Privacidad garantizada por el tipo de dato**: la pantalla de alumnos y los celulares reciben estructuras que *no tienen* campos de notas ni respuesta correcta | Es más difícil equivocarse así que con "ocultar" en la interfaz |
| 9 | **Compilación para Windows en GitHub Actions** | El desarrollo se hace en la nube (Linux); el instalador debe probarse en el PC real del profesor |

---

## 1. Visión

Aula Digital reúne en una sola aplicación todo lo que el profesor necesita para **preparar y dictar** una clase teórica de conducción:

- Presentaciones (PDF), videos, imágenes y enlaces.
- Banco de preguntas y biblioteca de normativa.
- Clases organizadas por módulos, con un plan de tiempo.
- Dos pantallas: **Mi pantalla** (privada) y **Pantalla de alumnos** (proyector).
- **Preguntas con celular**: los alumnos responden en vivo por la red WiFi del aula.
- Asistente de IA opcional (fase posterior al MVP).

### Principio central

> **El profesor controla todo desde su pantalla. Los alumnos solo ven lo que el profesor decide mostrar: en el proyector y en sus celulares.**

### Prioridades, en este orden

1. **Confiabilidad**: la clase nunca se cae ni se pierde; la proyección nunca muestra algo privado.
2. **Funciona sin Internet**: todo lo importado está en el PC.
3. **Fácil**: un profesor sin experiencia técnica arma y dicta una clase sin ayuda.
4. **Rápido**: tanto armar la clase como usar la aplicación.
5. La IA es un complemento, nunca una dependencia.

---

## 2. Principios de facilidad y velocidad (reglas de diseño obligatorias)

Estas reglas se aplican en **todas** las pantallas. Si una funcionalidad no puede cumplirlas, se simplifica antes de implementarla.

1. **Todo en español claro, sin jerga.** Ver el vocabulario de la sección 3.
2. **No existe un botón "Guardar".** Todo se guarda solo, al instante.
3. **Deshacer antes que preguntar.** En lugar de "¿Está seguro?", se ejecuta la acción y se ofrece "Deshacer" durante unos segundos. Lo que se borra va a una **papelera** recuperable durante 30 días.
4. **Una acción principal por pantalla**, en un botón grande y azul.
5. **Arrastrar y soltar**: se pueden soltar varios archivos a la vez (PDF, MP4, imágenes) sobre una clase o un bloque, y la aplicación reconoce el tipo de cada uno.
6. **Máximo 3 clics** desde que se abre la aplicación hasta "Iniciar clase".
7. **Mensajes de error útiles**: qué pasó y qué hacer, sin códigos técnicos. Ejemplo: *"No se pudo abrir el video 'Glorietas.mp4'. Puede que se haya movido o borrado. [Buscar archivo] [Quitar de la clase]"*.
8. **Tamaños generosos**: texto mínimo de 16 px; botones de al menos 44 px; en el modo clase, de al menos 56 px.
9. **Atajos conocidos**: se usan las mismas teclas que PowerPoint y que los presentadores inalámbricos (clickers): flechas y AvPág/RePág para avanzar o retroceder, **B** para la pantalla en negro.
10. **Ensayar antes de dictar**: el botón "Ensayar" simula la clase en una sola pantalla, sin proyector.
11. **Ayuda donde se necesita**: pistas cortas en la misma pantalla y guías paso a paso con imágenes ("Cómo conectar el proyector", "Cómo hacer que los alumnos respondan con el celular").
12. **Primer uso guiado**: un asistente de bienvenida de 3 pasos (elegir proyector, crear el primer módulo, crear la primera clase).

### Metas medibles de facilidad

| Meta | Cómo se verifica |
|---|---|
| Armar una clase de 90 min con 1 PDF, 1 video y 5 preguntas en **menos de 5 minutos** | Prueba con el profesor real, sin ayuda |
| Iniciar una clase ya preparada en **menos de 30 segundos** desde que se abre la aplicación | Prueba con el profesor real |
| Activar las preguntas con celular y que el primer alumno se conecte en **menos de 1 minuto** | Prueba en el aula |
| El profesor no necesita leer un manual para lo básico | Observación en la prueba |

---

## 3. Conceptos y vocabulario

Los términos de la izquierda se usan en el código; los de la derecha son **los únicos que ve el profesor**.

| En el código | En pantalla |
|---|---|
| Module | **Módulo** (ej.: "Normas de tránsito") |
| Class | **Clase** (un plan reutilizable: "Señalización vial") |
| ClassBlock | **Bloque** o **parte de la clase** (ej.: "Repaso, 10 min") |
| Resource | **Material** (presentación, video, imagen, enlace) |
| ClassSession | **Clase dictada** (fecha, grupo y resultados) |
| Private window | **Mi pantalla** |
| Audience window | **Pantalla de alumnos** / **Proyector** |
| Blank / standby screen | **Ocultar pantalla** (tecla B) |
| Live activity / LAN server | **Preguntas con celular** |
| Session PIN | **Código de la clase** |
| Backup | **Copia de seguridad** |
| Import | **Agregar archivos** |

### Relación entre conceptos

```text
Módulo ──< Clase ──< Bloque ──< Material / Pregunta (ordenados)
                │
                └──< Clase dictada (fecha, grupo, duración real, resultados)

Pregunta >──< Artículo de normativa >── Fuente normativa
```

- Un **material** vive una sola vez en la biblioteca y se puede usar en varias clases.
- Una **clase** se puede **duplicar** o guardar como **plantilla**.
- Cada vez que se pulsa "Iniciar clase" se crea una **clase dictada**, donde quedan la fecha, el grupo (opcional, ej.: "Grupo mañana"), la duración real y los resultados de las preguntas.

---

## 4. Cómo se usa: el día a día del profesor

### 4.1 Antes de la clase: armarla en 5 minutos

```text
┌─ Nueva clase ─────────────────────────────────────────────────────┐
│ Nombre:  [Señalización vial                         ]             │
│ Módulo:  [Normas de tránsito  v]    Duración: (60) (90) (otra)    │
│ Plantilla: [Clase teórica estándar 90 min  v]                     │
│                                                                   │
│  1. Bienvenida y repaso ........ 10 min   [+ preguntas]           │
│  2. Tema principal, parte 1 .... 25 min   [Suelte aquí su PDF]    │
│  3. Video ...................... 10 min   [Suelte aquí su video]  │
│  4. Pausa ......................  5 min                           │
│  5. Tema principal, parte 2 .... 20 min   [Suelte aquí su PDF]    │
│  6. Preguntas con celular ...... 15 min   [+ preguntas]           │
│  7. Cierre y resumen ...........  5 min                           │
│                                                                   │
│  Total planificado: 90 de 90 min  ████████████████████  Correcto  │
│                                         [Ensayar]  [Iniciar clase]│
└───────────────────────────────────────────────────────────────────┘
```

Pasos:

1. **Nombre, módulo y duración** (60, 90 u otra).
2. **Plantilla**: crea los bloques con minutos sugeridos (se pueden cambiar con botones + / −).
3. **Soltar archivos** en cada bloque, o elegirlos de la biblioteca.
4. **Agregar preguntas** del banco, crearlas en el momento o pegarlas desde Word.
5. Listo: se guarda solo.

Atajos para ir aún más rápido:

- **Duplicar clase**: copia una clase existente para adaptarla.
- **Guardar como plantilla**: cualquier clase puede ser plantilla de las siguientes.
- **Soltar varios archivos de una vez** sobre la clase: la aplicación los reparte en bloques nuevos, en el orden en que se soltaron.

### 4.2 Durante la clase (60–90 min)

**Mi pantalla** (solo la ve el profesor):

```text
┌───────────────────────────────────────────────────────────────────────┐
│ Señalización vial · Grupo mañana      Reloj 00:37 de 1:30   A tiempo  │
├────────────────┬──────────────────────────────────────┬───────────────┤
│ PLAN           │  LO QUE VEN LOS ALUMNOS              │  MIS NOTAS    │
│ ✓ Bienvenida   │  ┌────────────────────────────────┐  │  Contar el    │
│ > Tema 1  25'  │  │    (copia en vivo del          │  │  ejemplo del  │
│   Video   10'  │  │     proyector)                 │  │  semáforo     │
│   Pausa    5'  │  └────────────────────────────────┘  │  intermitente │
│   Tema 2  20'  │  Diapositiva 7 de 24                 │               │
│   Preguntas    │  Siguiente: [miniatura diap. 8]      │               │
│   Cierre       │                                      │               │
│                │  [<  Anterior]      [Siguiente  >]   │               │
├────────────────┴──────────────────────────────────────┴───────────────┤
│ [Ocultar pantalla (B)]    [Preguntas con celular]    [Terminar clase] │
└───────────────────────────────────────────────────────────────────────┘
```

- **Reloj de clase** con tiempo transcurrido y total, y un indicador amable: "A tiempo" / "Vas 4 min atrasado".
- **Avisos privados** (nunca en el proyector): "Quedan 10 minutos de clase y faltan 2 bloques".
- **Pausa con cuenta regresiva**: en el bloque de pausa, el proyector puede mostrar "Volvemos en 05:00".
- **Temporizador por pregunta** (opcional, ej.: 30 s), visible en el proyector y en los celulares.
- El profesor puede **saltar, reordenar o alargar** bloques en vivo sin salir del modo clase.

### 4.3 Después de la clase

- La clase dictada queda registrada: fecha, grupo, duración real y qué bloques se cubrieron.
- **Resultados de las preguntas**: porcentaje de aciertos por pregunta; las preguntas con más fallos aparecen destacadas para repasarlas en la próxima clase.
- Con un clic: **"Repasar las preguntas falladas"** las agrega al bloque de repaso de la siguiente clase.
- Exportar los resultados a Excel (CSV).

---

## 5. Plantillas de tiempo

Las plantillas son solo un punto de partida: el profesor las edita y puede guardar las suyas.

**Clase teórica estándar, 90 min**

| Bloque | Minutos | Contenido típico |
|---|---|---|
| Bienvenida y repaso | 10 | 3 preguntas con celular sobre la clase anterior |
| Tema principal, parte 1 | 25 | Presentación |
| Video | 10 | Video local |
| Pausa | 5 | Cuenta regresiva en el proyector |
| Tema principal, parte 2 | 20 | Presentación |
| Preguntas con celular | 15 | 5–8 preguntas |
| Cierre y resumen | 5 | Diapositiva de resumen |
| **Total** | **90** | |

**Clase corta, 60 min**

| Bloque | Minutos |
|---|---|
| Bienvenida y repaso | 5 |
| Tema principal | 25 |
| Video | 10 |
| Preguntas con celular | 15 |
| Cierre | 5 |
| **Total** | **60** |

**Estimaciones automáticas** (solo orientativas): la duración de los videos se lee del archivo; para las preguntas se sugiere aproximadamente 1,5 min por pregunta. Si el contenido de un bloque parece no caber en sus minutos, se muestra un aviso suave, nunca un bloqueo.

---

## 6. Proyección privada (crítico)

Se mantiene todo lo de la v1 (sección 4) y se agrega lo siguiente.

### 6.1 Privacidad garantizada por el tipo de dato

- La **Pantalla de alumnos** es una página aparte con su propio paquete de código mínimo: **no incluye** el código de notas, IA, configuración ni administración. No es la misma aplicación con partes ocultas.
- Solo recibe un mensaje de tipo `AudienceView`, que **no tiene campos** para notas, respuesta correcta (antes de revelarla), nombres de alumnos, IA ni rutas de archivos.
- El núcleo en Rust construye `AudienceView` a partir del estado de la clase. **Es el único lugar** donde se decide qué sale al proyector, y está cubierto por tests automáticos.
- La ventana de alumnos tiene **permisos de Tauri mínimos**: no puede leer la base de datos, no puede ejecutar comandos y solo puede leer los archivos de la biblioteca necesarios para mostrar (ADR-04).

### 6.2 Comportamiento

- Elegir el proyector por su nombre ("Proyector EPSON") o por "Pantalla 2"; nunca se supone que el segundo monitor es el proyector.
- Al abrir la proyección, **siempre empieza en la pantalla de espera** (logo o fondo neutro).
- **B** o el botón "Ocultar pantalla" cambian al instante a la pantalla de espera. Al volver a pulsar se regresa al contenido.
- Si se desconecta el proyector: la clase sigue en Mi pantalla, se muestra un aviso claro y, al reconectarlo, se ofrece "Volver a proyectar" (empezando en la pantalla de espera).
- Si se cierra la ventana de alumnos, la clase **no** se cierra.
- **Detección de "pantalla duplicada"**: si Windows solo informa un monitor, se avisa: *"Parece que el proyector está en modo Duplicar: los alumnos verían todo. Pulse Windows + P y elija Extender."*
- Al terminar la clase, el proyector vuelve a la pantalla de espera.

### 6.3 Videoconferencias (Teams, Zoom, Meet)

Igual que en la v1: recomendar compartir **solo la ventana "Pantalla de alumnos"**, advertir que compartir el escritorio completo puede mostrar notificaciones y otras ventanas, y no prometer lo que Aula Digital no controla.

---

## 7. Preguntas con celular por red local (nuevo)

### 7.1 Qué es

Los alumnos responden preguntas en vivo desde **el navegador de su celular**: escanean un código QR que aparece en el proyector, escriben su nombre o apodo y responden. **No instalan nada, no crean cuenta y no se necesita Internet**: solo que el PC del profesor y los celulares estén en la **misma red WiFi**.

### 7.2 Flujo

1. En el modo clase, el profesor pulsa **"Preguntas con celular"** → **"Activar"**.
2. El proyector muestra: un **QR grande**, la dirección corta (ej.: `192.168.1.20:47800`), el **código de la clase** (4 dígitos, distinto en cada sesión), el nombre de la red WiFi a la que deben conectarse y un contador de conectados.
3. Cada alumno escanea el QR, escribe su nombre o apodo y queda en "Esperando la pregunta…".
4. El profesor elige una pregunta y pulsa **"Lanzar"**:
   - Proyector: la pregunta, las opciones y "12 de 20 respondieron" (más el temporizador, si se activó).
   - Celulares: la pregunta con botones grandes A/B/C/D (letra y color, accesibles).
   - Mi pantalla: cómo se reparten las respuestas en vivo y quién falta por responder (privado).
5. **"Cerrar respuestas"** → **"Mostrar resultados"**: el proyector muestra barras **sin nombres**.
6. **"Revelar respuesta"**: se resalta la correcta, con la explicación y el artículo de normativa relacionado.
7. Cada celular muestra, **solo a su dueño**, si acertó.
8. Al terminar el bloque o la clase, el servidor se **apaga solo**.

```mermaid
sequenceDiagram
    participant P as Mi pantalla
    participant N as Núcleo (Rust)
    participant A as Proyector
    participant C as Celulares
    P->>N: Activar preguntas con celular
    N->>A: QR + código de la clase
    C->>N: Unirse (código + apodo)
    P->>N: Lanzar pregunta
    N->>A: Pregunta sin respuesta correcta
    N->>C: Pregunta sin respuesta correcta
    C->>N: Respuesta
    N->>P: Reparto en vivo y quién falta
    N->>A: "18 de 22 respondieron"
    P->>N: Cerrar y mostrar resultados
    N->>A: Barras sin nombres
    P->>N: Revelar respuesta
    N->>A: Correcta + explicación + artículo
    N->>C: "¡Correcto!" o "La correcta era C"
```

### 7.3 Tipos de actividad

| Tipo | MVP | Descripción |
|---|---|---|
| Opción múltiple (una correcta) | Sí | Reutiliza el banco de preguntas |
| Verdadero / Falso | Sí | Igual, con 2 opciones |
| Encuesta rápida | Sí | Sin respuesta correcta. Ej.: "¿Quedó claro?" (Sí / Más o menos / No) |
| Modo concurso (puntos por rapidez y podio) | Después del MVP | Desactivado por defecto; solo con apodos |
| Respuesta corta / nube de palabras | Después del MVP | — |

### 7.4 Reglas de privacidad y seguridad

- **La respuesta correcta nunca sale del PC antes de revelarla**: el mensaje que reciben los celulares (`StudentQuestionView`) no tiene ese campo. Se verifica con un test automático que inspecciona todos los mensajes enviados.
- **El proyector nunca muestra quién respondió qué**; solo cifras totales. El ranking con apodos es opcional (modo concurso).
- El servidor **solo funciona mientras la actividad está activa** y se apaga al terminar.
- Para unirse hace falta el **código de la clase**. Cada celular recibe una ficha propia que guarda en su navegador para reconectarse si se recarga la página o se bloquea la pantalla.
- **Solo se aceptan conexiones desde la red local** (direcciones privadas). Hay un límite de conexiones, de tamaño de mensaje y de largo del apodo.
- **Una respuesta por alumno y pregunta.**
- El profesor puede **quitar** a un participante o cambiarle un apodo inapropiado desde Mi pantalla.
- Los celulares **no tienen acceso** a archivos, notas, la base de datos ni nada más que la pregunta en curso.
- **Datos de los alumnos**: por defecto se guardan solo los **resultados por pregunta** (porcentajes). Guardar las respuestas **por alumno** es una opción que viene desactivada, con un botón para borrarlas. Se trata de una decisión de protección de datos personales: consultar la ley aplicable del país.

### 7.5 La red: lo que hay que saber (y cómo lo resuelve la aplicación)

Es la parte que más puede fallar en un aula real. Por eso la aplicación incluye una **prueba previa**: "Probar con mi celular", donde el profesor escanea el QR con su propio teléfono y la aplicación confirma *"Tu celular se conectó correctamente"*.

| Problema | Qué pasa | Solución |
|---|---|---|
| WiFi de la institución con **aislamiento de clientes** (frecuente en redes de invitados) | Los celulares no "ven" el PC | **Recomendado: un router WiFi propio y económico** (no necesita Internet). Alternativa: probar la red de la institución antes con "Probar con mi celular" |
| El celular dice **"WiFi sin Internet"** y usa los datos móviles | La página no carga | El proyector muestra el aviso: *"Si tu celular dice 'sin Internet', toca 'Mantener conexión' o apaga los datos móviles un momento"* |
| **Firewall de Windows** | La primera vez, Windows pregunta si permite el acceso | Guía con imagen: marcar **"Redes privadas"**. Si la red está como "Pública", la guía explica cómo cambiarla. Evaluar en el Hito 6 crear la regla desde el instalador |
| El PC tiene varias redes (WiFi, cable, VPN) | El QR podría apuntar a la red equivocada | Se elige automáticamente la red WiFi, con la opción de cambiarla en "Opciones avanzadas" |
| Cambia la dirección del PC | Un QR impreso dejaría de funcionar | El QR se genera en cada activación; no se imprimen QR fijos |
| Alumnos sin celular o sin batería | — | La actividad es opcional: la pregunta se puede mostrar solo en el proyector y responder a mano alzada |
| Celulares antiguos | — | La página del alumno es muy liviana, sin librerías pesadas, y compatible con navegadores de hace unos 5 años |

**Kit recomendado para el aula:** PC con Windows 10/11 y 8 GB de RAM, proyector HDMI con su cable o adaptador, un router WiFi básico (opcional, pero recomendado para las preguntas con celular) y un presentador inalámbrico (opcional).

### 7.6 Capacidad

Diseñado para **hasta 60 celulares** a la vez (las clases de conducción suelen ser de 10 a 40 alumnos). Meta: una respuesta aparece en Mi pantalla y en el proyector **en menos de 1 segundo**.

---

## 8. Módulos funcionales

Se mantiene lo de la v1 (sección 5) con estos ajustes.

### 8.1 Inicio (dashboard)

- Botón grande **"Continuar"**: abre la próxima clase o la última que se editó.
- **"Nueva clase"**.
- Clases recientes y clases dictadas recientes.
- Estado en lenguaje simple: proyector (conectado o no), preguntas con celular (lista o no), IA (activada o no), Internet (solo informativo).
- Avisos: materiales en línea que no funcionarán sin Internet y archivos que faltan.

### 8.2 Módulos y clases

Lo de la v1, más: **bloques con minutos**, **plantillas**, **duplicar**, **papelera** e **historial de clases dictadas**.

### 8.3 Biblioteca de materiales

- **PDF**: se copia a la biblioteca de la aplicación (el original no se toca), se generan miniaturas en segundo plano y se recuerda la última página.
- **PowerPoint**: en el MVP se guía para exportar a PDF ("Archivo → Exportar → PDF", con imagen). La conversión automática (LibreOffice) se evalúa después.
- **Videos MP4** (H.264/AAC): al agregarlos se comprueba que se pueden reproducir. Si no (MKV, AVI, HEVC), el mensaje es: *"Este video no se puede reproducir. Conviértalo a MP4"*, con una guía.
- **Imágenes** (JPG, PNG): para señales, fotos y diagramas.
- **Enlaces** (YouTube, Facebook u otros): se marcan como "Requiere Internet". Si no se pueden integrar, se abren en el navegador. No se evade ninguna restricción. *Desde la versión 1.1.0, los videos de otras plataformas y las páginas web se ven en la pantalla de alumnos con el navegador de la clase (ADR-27); si el profesor lo apaga en Ajustes, vuelven a abrirse en el navegador del computador.*
- Búsqueda por nombre y filtro por tipo o módulo.
- Ubicación de la biblioteca configurable (por ejemplo, en el disco D:, porque los videos ocupan mucho).

### 8.4 Banco de preguntas

Lo de la v1, más estas formas rápidas de cargar preguntas:

**Pegar desde Word o desde texto** (la forma más rápida para el profesor):

```text
¿Qué indica una señal octagonal de color rojo?
a) Ceda el paso
*b) Pare
c) Prohibido girar
d) Zona escolar
Explicación: (opcional)
```

El asterisco marca la respuesta correcta. Se pueden pegar muchas preguntas a la vez, separadas por una línea en blanco. Antes de guardar se muestra una **vista previa** con los errores señalados (por ejemplo, "Falta marcar la respuesta correcta").

> El ejemplo ilustra solo el **formato**. El contenido real de las preguntas lo carga y valida el profesor.

**Importar desde Excel (CSV)**: se descarga una plantilla con columnas en español (Pregunta, Opción A–D, Correcta, Explicación, Categoría).

**Estados de una pregunta**: Borrador → Aprobada → Inactiva. Solo las **aprobadas** aparecen al armar clases. Las que vengan de la IA entran siempre como borrador.

### 8.5 Biblioteca de normativa

Sin cambios respecto a la v1: carga manual, fuente y fecha de consulta, estado "Pendiente de validación" si no tiene una fuente verificable, sin scraping y sin inventar legislación.

### 8.6 Copias de seguridad

- **Automática**: copia de la base de datos al cerrar la aplicación (se conservan las últimas 7).
- **Manual**: "Crear copia de seguridad" genera un archivo único (.zip) con la base de datos y los materiales, para guardarlo en una memoria USB.
- **Restaurar**: desde ese archivo, con una vista previa ("Contiene 4 módulos, 23 clases y 310 preguntas").

---

## 9. Asistente de IA (fase posterior al MVP)

Se mantiene íntegro el diseño de la v1 (sección 6): Ollama local, Gemini opcional con la clave del propio usuario, salida JSON validada, revisión humana obligatoria, advertencias de privacidad y la aplicación completa funcionando sin IA.

Ajustes:

- Se implementa **después** del MVP (Hito 8).
- Acción adicional útil para clases de 60–90 min: **"Proponer un plan de clase"**, que sugiere bloques y minutos a partir de un tema. Queda como borrador editable.
- Las preguntas generadas entran al banco como **Borrador**, marcadas "Generada por IA · Revisar".

---

## 10. Arquitectura

### 10.1 Stack y versiones verificadas (27/11/2026)

| Capa | Tecnología | Versión vigente | Nota |
|---|---|---|---|
| Escritorio | Tauri | **2.12.x** (crate 2.12.7, CLI 2.12.6) | Ya existe Tauri 3 en alfa: **se fija `^2`** |
| Rust | rustc | 1.97 en el entorno de desarrollo | Tauri 2.12 exige 1.90 o superior |
| Node | Node.js | 22 LTS | — |
| Frontend | Vue | 3.5.x | — |
| Bundler | Vite | 8.x | `@vitejs/plugin-vue` 6.0 lo soporta |
| Estado | Pinia | 4.x | Verificar las notas de migración en el Hito 1 |
| Navegación | Vue Router | 5.x | Verificar las notas de migración en el Hito 1 |
| Tipado | TypeScript | 7.0 (nativo) / 6.0 | **Riesgo**: confirmar que `vue-tsc` funciona con TS 7; si no, fijar 6.0.x |
| Base de datos | SQLite con `rusqlite` (bundled) | 0.43 | ADR-02 |
| PDF | pdfjs-dist | 6.x | — |
| Servidor local | `axum` + WebSocket | 0.8 | ADR-06 |
| QR | crate `qrcode` | 0.15 | Genera SVG sin Internet |
| Tests | Vitest 5 · `cargo test` · Playwright 1.65 | — | — |
| Secretos (fase IA) | crate `keyring` (Administrador de credenciales de Windows) | 4.x | ADR-09 |

> Varias versiones mayores (Vite 8, Pinia 4, Vue Router 5, pdf.js 6, TypeScript 7) son recientes. En el Hito 1 se valida que funcionan juntas; si alguna da problemas, se usa su versión mayor anterior y se documenta.

### 10.2 Diagrama (corregido respecto a la v1)

```mermaid
flowchart LR
    subgraph PC["PC del profesor - Windows"]
        subgraph CORE["Núcleo Tauri / Rust - fuente de verdad"]
            DB[("SQLite")]
            LIB["Biblioteca de archivos"]
            STATE["Estado de la clase y de la proyección"]
            LIVE["Servidor de preguntas con celular<br/>solo durante la actividad"]
        end
        P["Mi pantalla<br/>Vue + Pinia"]
        A["Pantalla de alumnos<br/>paquete mínimo, sin datos privados"]
    end
    CEL["Celulares de los alumnos<br/>navegador, sin instalar nada"]
    P -- "comandos tipados" --> CORE
    CORE -- "eventos: estado privado" --> P
    CORE -- "eventos: solo AudienceView" --> A
    CEL -- "WiFi local + código" --> LIVE
    LIVE -- "solo StudentQuestionView" --> CEL
```

### 10.3 Reglas de arquitectura

Se mantienen las de la v1. Se agregan:

1. **El núcleo en Rust es la fuente de verdad** del estado de la clase y de la proyección. Pinia en cada ventana es solo una copia para mostrar.
2. **Tres "salidas" con tipos propios**: `PrivateView` (Mi pantalla), `AudienceView` (proyector) y `StudentQuestionView` (celulares). Los datos privados **no existen** en los dos últimos tipos.
3. **El frontend nunca ejecuta SQL.** Solo llama a comandos tipados del núcleo (ADR-02).
4. **Un único módulo de servicios** en el frontend llama a `invoke`. Las vistas no llaman a Tauri directamente.
5. **Los tipos de TypeScript se generan desde Rust** (`ts-rs`), para que nunca se desincronicen.
6. **Identificadores de código en inglés; textos de interfaz en español**, centralizados en un único módulo de textos.
7. **Rutas relativas a la biblioteca** en la base de datos, con UUID como nombre de archivo y hash para detectar duplicados.

---

## 11. Modelo de datos (v2)

Migraciones versionadas con `PRAGMA user_version`, aplicadas al iniciar y con una copia de seguridad automática antes de cada migración.

| Tabla | Propósito | Campos clave |
|---|---|---|
| `modules` | Módulos | id, name, description, position |
| `classes` | Clases (planes reutilizables) | id, module_id, title, target_minutes, is_template, last_page_state |
| `class_blocks` | Bloques de la clase | id, class_id, title, kind (intro, content, video, break, quiz, closing, free), planned_minutes, position |
| `block_items` | Contenido ordenado de cada bloque | id, block_id, item_type (resource, question), resource_id, question_id, position, options (ej.: rango de páginas) |
| `resources` | Materiales | id, kind (pdf, video, image, link), title, rel_path, size_bytes, sha256, page_count, duration_s, url, status (ok, missing, unplayable), imported_at |
| `private_notes` | Notas privadas | id, class_id, block_id (opcional), body |
| `questions` | Preguntas | id, kind (single, true_false, poll), text, explanation, category, difficulty, status (draft, approved, inactive), origin (manual, pasted, csv, ai) |
| `question_options` | Opciones | id, question_id, text, is_correct, position |
| `legal_sources` | Fuentes normativas | id, name, issuer, url, consulted_at, validation_status |
| `legal_articles` | Artículos | id, source_id, number, title, text, category, validation_status |
| `question_articles` | Pregunta ↔ artículo | question_id, article_id |
| `class_sessions` | Clases dictadas | id, class_id, group_label, started_at, ended_at |
| `live_activities` | Cada pregunta lanzada a los celulares | id, session_id, question_id, launched_at, closed_at, participants, counts (por opción) |
| `live_responses` | Respuestas por alumno (**solo si el profesor lo activa**) | id, activity_id, alias, option_id, answered_at |
| `settings` | Configuración | key, value |
| `trash` | Papelera (30 días) | id, entity, entity_id, payload, deleted_at |
| `ai_provider_settings`, `ai_generation_history` | Fase IA | sin secretos en texto plano |

Cambios respecto a la v1: `answers` pasa a llamarse `question_options` (para no confundirla con las respuestas de los alumnos); `class_resources` se reemplaza por `class_blocks` + `block_items`; `presentations` y `videos` se unifican en `resources` con un campo `kind`; se agregan `class_sessions`, `live_activities`, `live_responses` y `trash`.

---

## 12. Estructura del proyecto

```text
clasesviales/
├── src/                        # Mi pantalla (Vue 3 + TS)
│   ├── app/                    # router, layout, arranque
│   ├── components/ui/          # botones, tarjetas, diálogos (propios, sin kit pesado)
│   ├── features/
│   │   ├── home/               # Inicio
│   │   ├── modules/            # Módulos y clases, plantillas
│   │   ├── class-editor/       # Armar clase (bloques, tiempo)
│   │   ├── library/            # Materiales
│   │   ├── questions/          # Banco, pegar, CSV
│   │   ├── legislation/        # Normativa
│   │   ├── classroom/          # Modo clase (control, reloj, notas)
│   │   ├── projection/         # Elegir monitor, estado del proyector
│   │   ├── live/               # Preguntas con celular (panel del profesor)
│   │   ├── settings/           # Ajustes, copias de seguridad
│   │   └── ai-assistant/       # Fase 2
│   ├── services/               # Único lugar que llama a invoke/listen
│   ├── stores/                 # Pinia
│   ├── types/generated/        # Tipos generados desde Rust (ts-rs)
│   └── texts/es.ts             # Todos los textos de interfaz
├── audience/                   # Pantalla de alumnos: entrada Vite separada y mínima
├── student-web/                # Página de los celulares: TS sin framework, embebida en el binario
├── src-tauri/
│   ├── capabilities/
│   │   ├── main.json           # permisos de Mi pantalla
│   │   └── audience.json       # permisos mínimos de la Pantalla de alumnos
│   ├── src/
│   │   ├── commands/           # comandos expuestos al frontend
│   │   ├── db/                 # conexión y migraciones
│   │   ├── library/            # importar, validar y servir archivos
│   │   ├── classroom/          # estado de la clase, PrivateView y AudienceView
│   │   ├── projection/         # monitores y ventanas
│   │   ├── live/               # servidor LAN, StudentQuestionView
│   │   ├── backup/
│   │   └── lib.rs, main.rs
│   └── tauri.conf.json
├── tests/e2e/                  # Playwright
├── docs/
└── .github/workflows/          # compilación y tests en Windows
```

Las carpetas se crean **solo cuando el hito correspondiente las necesita**.

---

## 13. Diseño visual

Se mantiene lo de la v1 (tema claro por defecto, oscuro opcional, azul institucional, navegación lateral, interfaz limpia). Además:

- **Navegación lateral con 6 entradas**, como máximo: Inicio, Mis clases, Materiales, Preguntas, Normativa, Ajustes. El Asistente IA aparece solo si está activado.
- **Pantalla de alumnos**: tipografía muy grande (legible desde el fondo del aula), alto contraste y nada de controles visibles.
- **Celulares**: botones de respuesta que ocupan todo el ancho, con letra y color. Se puede usar con una sola mano.
- **Colores accesibles**: nunca se usa el color como única señal (rojo/verde siempre acompañados de texto o icono).

### Metas de rendimiento

| Acción | Meta |
|---|---|
| Abrir la aplicación (PC de 8 GB) | < 3 s |
| Pasar de diapositiva en el proyector | < 150 ms (la siguiente página se prepara por adelantado) |
| Ocultar pantalla (B) | < 100 ms |
| Agregar un PDF de 50 páginas | Usable al instante; miniaturas en segundo plano |
| Página del alumno en el celular | < 100 KB; carga en < 2 s |
| Respuesta del alumno visible para el profesor | < 1 s con 40 celulares |
| Instalador | Pequeño (Tauri no incluye un navegador completo) |

---

## 14. Plan por hitos (reordenado)

Cada hito termina con: compilación correcta, tests en verde, instalador de Windows generado por CI y una **lista de verificación para probar en el PC real**.

| Hito | Contenido | Resultado visible para el profesor |
|---|---|---|
| **0 — Inspección y plan** ✅ | Revisión del repositorio, versiones, este documento, decisiones técnicas | — |
| **1 — Esqueleto** ✅ | Tauri 2 + Vue 3 + TS + Vite + Pinia + Router; layout con navegación lateral en español; Inicio; tema claro y oscuro; **CI de GitHub Actions que compila el instalador de Windows**; guía de instalación para desarrollo | Se instala y abre en Windows |
| **2 — Proyección privada** ✅ | Detectar monitores, elegir proyector, ventana de alumnos con paquete y permisos propios, `AudienceView`, pantalla de espera, tecla B, desconexión del proyector, aviso de "Duplicar" | Proyecta una imagen de prueba en el monitor elegido |
| **3 — Datos y materiales** ✅ | SQLite y migraciones, módulos y clases, bloques con tiempo, plantillas, agregar archivos (arrastrar y soltar), biblioteca, papelera | Arma clases que quedan guardadas |
| **4 — Modo clase** ✅ | Visor PDF (pdf.js), video MP4, imágenes, reloj y avisos de tiempo, notas privadas, atajos y clicker, Ensayar, clases dictadas | Dicta una clase completa proyectando |
| **5 — Preguntas y normativa** ✅ | Banco de preguntas, pegar desde Word, CSV, normativa, relación pregunta-artículo, mostrar y revelar en el proyector | Muestra preguntas y revela la respuesta |
| **6 — Preguntas con celular** ✅ | Servidor LAN, QR, página del alumno, tiempo real, resultados, "Probar con mi celular", guía de red y firewall | Los alumnos responden desde el celular |
| **7 — Robustez y entrega (MVP 1.0)** ✅ (falta la prueba en un Windows limpio) | Copias de seguridad y restauración, prueba sin Internet, instalador final, prueba en un Windows limpio, guía de uso con imágenes | **MVP listo para usar en clase** |
| **8 — Asistente IA** ✅ | Proveedores, Ollama, Gemini opcional, generación estructurada, revisión humana | Genera borradores de preguntas y planes |

**Por qué este orden:** la proyección privada es lo más crítico y lo más difícil de probar (requiere un monitor real), así que se valida primero, cuando todavía hay poco código. Las preguntas con celular van antes que la IA porque aportan más valor en el aula y no dependen de servicios externos.

---

## 15. Criterios de aceptación del MVP

Los de la v1 (sección 12), excepto los de IA, que pasan al Hito 8, más los siguientes:

**Tiempo y facilidad**
- [ ] Se crea una clase de 90 min a partir de una plantilla, con bloques y minutos.
- [ ] El profesor arma una clase con 1 PDF, 1 video y 5 preguntas en menos de 5 minutos, sin ayuda.
- [ ] El reloj y los avisos de tiempo aparecen solo en Mi pantalla.
- [ ] La pausa muestra una cuenta regresiva en el proyector.
- [ ] No hay ningún botón "Guardar" y nada se pierde al cerrar.
- [ ] Un clicker (AvPág/RePág, B) controla la presentación.
- [ ] Se pegan 10 preguntas desde Word y se importan correctamente.

**Preguntas con celular**
- [ ] 30 celulares se conectan y responden; el conteo se actualiza en menos de 1 s.
- [ ] Ningún mensaje enviado a un celular contiene la respuesta correcta antes de revelarla (test automático).
- [ ] El proyector nunca muestra nombres junto a las respuestas.
- [ ] "Probar con mi celular" detecta si la red bloquea la conexión y lo explica.
- [ ] Si la red falla, la clase continúa sin la actividad.
- [ ] El servidor se apaga al terminar la actividad o la clase.
- [ ] Las respuestas por alumno no se guardan salvo que el profesor lo active.

**Entrega**
- [ ] El instalador funciona en un Windows 10/11 limpio y se documenta el aviso de SmartScreen.

---

## 16. Riesgos y mitigaciones

| Riesgo | Impacto | Mitigación |
|---|---|---|
| El desarrollo ocurre en la nube (Linux): no se puede probar Windows ni un proyector físico | Alto | CI con GitHub Actions en `windows-latest` que compila y prueba; **checklist manual en el PC del profesor** al final de cada hito |
| La red del aula aísla a los dispositivos | Alto (para la sección 7) | Router propio recomendado + "Probar con mi celular" + modo a mano alzada |
| Proyector en modo "Duplicar" | Alto | Detección y aviso con Windows + P |
| No hay un evento nativo de "monitor desconectado" | Medio | Consultar los monitores cada 2 s mientras se proyecta |
| Saltos en videos grandes servidos desde el disco | Medio | Probar al inicio del Hito 4 con un MP4 de 1 GB; alternativa: servirlos con el servidor local |
| Videos en formatos no compatibles | Medio | Comprobar al agregarlos + guía de conversión |
| SmartScreen: "Windows protegió su PC" al instalar una app sin firma | Medio | Guía con imagen ("Más información → Ejecutar de todas formas"); evaluar un certificado de firma de código para la versión final |
| WebView2 ausente en algún Windows 10 antiguo | Bajo | Elegir el modo de instalación de WebView2 en el Hito 7 (ADR-08) |
| Versiones mayores recientes (Vite 8, Pinia 4, Router 5, TS 7, pdf.js 6) | Medio | Validar en el Hito 1; volver a la versión mayor anterior si hace falta |
| Tauri 3 (alfa) | Bajo | Fijar `^2`; migrar solo cuando sea estable y esté probado |
| Pérdida de datos | Alto | Autoguardado, copia automática, copia antes de migrar, respaldo .zip |
| Contenido legal incorrecto | Alto | Carga manual con fuente, estados de validación, IA solo como borrador |

---

## 17. Preguntas para validar con el profesor

Conviene resolverlas antes del Hito 3, idealmente en una conversación de 20 minutos con el profesor:

1. ¿De qué **país** es la normativa que enseña? (para la biblioteca de normativa)
2. ¿Cuántos **alumnos** tiene por clase? ¿Casi todos tienen celular?
3. ¿El aula tiene **WiFi**? ¿Es de la institución o propio? ¿Se podría usar un router propio?
4. ¿Cómo prepara hoy sus clases? (¿PowerPoint, PDF, videos de YouTube o Facebook, preguntas en Word o Excel?)
5. ¿Usa un **presentador inalámbrico** (clicker)?
6. ¿Qué **PC** usa? (Windows 10 u 11, memoria RAM) ¿Puede instalar programas (es administrador)?
7. ¿Dicta la misma clase a **varios grupos**?
8. ¿Quiere ver resultados **por alumno** o le basta con los porcentajes por pregunta?
9. ¿Le gustaría un **modo concurso** con puntos y podio?
10. ¿Cuál es la **duración** más común de sus clases: 60, 75 o 90 minutos?

---

## 18. Instrucciones para Claude (actualizadas)

Actúa como arquitecto de software senior y desarrollador full-stack especializado en Vue 3, TypeScript, Tauri 2, Rust y SQLite.

Se mantienen las **20 reglas de trabajo de la v1** (sección 13). Se agregan:

21. **Privacidad por tipos**: toda información que salga hacia el proyector o hacia los celulares pasa por `AudienceView` o `StudentQuestionView`, construidos solo en el núcleo Rust y cubiertos por tests.
22. **La respuesta correcta nunca se envía** al proyector ni a los celulares antes de la acción "Revelar". Debe haber un test que lo verifique.
23. **El servidor de red local solo se inicia a pedido** y se apaga al terminar.
24. **Textos de interfaz solo en `texts/es.ts`**, con el vocabulario de la sección 3. Nunca se muestran términos técnicos al profesor.
25. **Cada pantalla cumple los principios de la sección 2.** Si no los cumple, se simplifica.
26. **Cada hito entrega una checklist de prueba manual en Windows** para el usuario.
27. No crear carpetas ni dependencias antes de que el hito las necesite.

### Próxima tarea

Implementar el **Hito 1 — Esqueleto**:

- Crear el proyecto Tauri 2 + Vue 3 + TypeScript + Vite con Pinia y Vue Router.
- Validar la compatibilidad de las versiones de la sección 10.1 (en especial TypeScript 7 con `vue-tsc`).
- Layout con navegación lateral en español, pantalla de Inicio y tema claro y oscuro.
- Módulo de textos `texts/es.ts`.
- Permisos de Tauri mínimos.
- Workflow de GitHub Actions que compile el instalador NSIS para Windows y ejecute los tests.
- `README` con los requisitos e instrucciones para ejecutarla en Windows.
- Informe final: archivos, dependencias, comandos, resultados, pendientes y checklist de prueba en Windows.

No avanzar a la proyección (Hito 2) hasta que el usuario confirme que el instalador abre en su Windows.

---

## 19. Referencias

Las mismas de la v1 (sección 14), más:

- Seguridad y capacidades de Tauri 2: https://v2.tauri.app/security/capabilities/
- Distribución en Windows (NSIS, WebView2): https://v2.tauri.app/distribute/windows-installer/
- GitHub Actions para Tauri: https://v2.tauri.app/distribute/pipelines/github/
- axum: https://docs.rs/axum
- rusqlite: https://docs.rs/rusqlite
- ts-rs: https://docs.rs/ts-rs

Verificar siempre la documentación vigente al implementar cada hito.
