# Demostración de Aula Digital

Tres formas de ver cómo funciona: un **video**, la **clase de ejemplo** dentro de la aplicación y una prueba **en el navegador** sin instalar nada en Windows.

## 1. El video (1 min 40 s)

[![Demostración: Mi pantalla, proyector y dos celulares](demo/portada.jpg)](demo/demo-aula-digital.mp4)

**[Ver el video completo (MP4, 3,6 MB)](demo/demo-aula-digital.mp4)**. No tiene sonido; los subtítulos explican cada paso.

Muestra a la vez lo que ve el profesor (**Mi pantalla**), lo que ven los alumnos en el **proyector** y **dos celulares** que responden una pregunta. El recorrido completo:

1. En la bienvenida, el botón «Probar con una clase de ejemplo».
2. La clase de 60 minutos, dividida en partes con sus minutos.
3. «Iniciar clase»: el proyector queda en espera.
4. «Mostrar»: las notas privadas se ven solo en Mi pantalla.
5. Avanzar con las flechas, ocultar con la tecla **B**, PDF por páginas y video.
6. Preguntas con celular: QR y código, los alumnos entran con su nombre, responden y se revela la respuesta.
7. La clase queda guardada en «Clases dictadas» con el porcentaje de aciertos.

## 2. Probar en 10 minutos (en Windows)

Instale la aplicación (vea [Instalar](../README.md#instalar-para-el-profesor)) y siga estos pasos. Si algo no pasa como dice la columna de la derecha, anótelo: es justo lo que hay que revisar.

| # | Qué hacer | Qué debería pasar |
|---|---|---|
| 1 | Abra Aula Digital y pulse **Probar con una clase de ejemplo**. | Se abre «Clase de ejemplo: Señales de tránsito», de 1 hora, con 5 partes. |
| 2 | Conecte el proyector (o un segundo monitor) y pulse **Windows + P → Extender**. | En Inicio dice «2 pantallas detectadas». |
| 3 | Pulse **Iniciar clase** y después **Iniciar clase** otra vez en la ventana que aparece. | El proyector muestra la pantalla de espera con el título de la clase. |
| 4 | Pulse **Mostrar**. | El proyector muestra la portada. En Mi pantalla aparece una nota privada que **no** se ve en el proyector. |
| 5 | Avance con la flecha **→** (o con el presentador inalámbrico). | Las diapositivas cambian; en la cuarta aparece la señal de PARE. |
| 6 | Pulse **B**, espere y pulse **B** otra vez. | El proyector queda en negro al instante y después vuelve. |
| 7 | Siga avanzando hasta el video y pulse **Reproducir**. | Se ve en el proyector un auto que se detiene en un PARE (12 segundos). |
| 8 | En «Preguntas con celular» pulse **Activar**. | El proyector muestra un código QR y un número de 4 dígitos. Si Windows pregunta por el Firewall, elija **Redes privadas**. |
| 9 | Con su celular **en el mismo WiFi**, escanee el QR y escriba un nombre. | El celular dice «¡Listo!» y el proyector cuenta «1 conectado». |
| 10 | En el plan de la izquierda elija la primera pregunta y pulse **Enviar a los celulares**. | La pregunta aparece en el proyector y en el celular. |
| 11 | Responda desde el celular y pulse **Revelar respuesta**. | El celular dice «¡Correcto!» o «Esta vez no», con la explicación. |
| 12 | Pulse **Terminar clase** y confírmelo. | Se abre «Clases dictadas» con el resultado. |

La clase de ejemplo se puede editar o borrar como cualquier otra. Si la borra, el botón la vuelve a armar (sin duplicar materiales ni preguntas). El botón también está en **Inicio** (cuando no hay clases) y en **Ayuda**.

## 3. Probar sin Windows: en el navegador

Para quien tenga el proyecto descargado, con [Node.js 22](https://nodejs.org/) y [Rust](https://rustup.rs/), en Windows, Mac o Linux:

```bash
npm ci
npm run demo            # la primera vez compila el núcleo (unos minutos)
npm run demo -- --nuevo # empieza de cero, con la pantalla de bienvenida
```

Abra en el navegador:

- **Mi pantalla:** http://127.0.0.1:5199/
- **Proyector:** http://127.0.0.1:5199/audience.html (en otra ventana, al lado)

Funciona con el **mismo núcleo** que la aplicación de escritorio: los datos, la clase de ejemplo y el servidor de los celulares son los reales. Los celulares conectados al mismo WiFi que el equipo pueden responder de verdad. Lo único simulado son las dos pantallas: no se abre una ventana en el proyector, por eso se usa la segunda pestaña.

## Qué trae la clase de ejemplo

| Parte | Minutos | Contenido |
|---|---|---|
| Bienvenida | 5 | Diapositivas 1 y 2 (con notas privadas) |
| Señales: forma y color | 25 | Diapositivas 3 a 7 (idea clave, PARE, CEDA EL PASO, comparar, semáforo) y PDF de lectura, páginas 2 y 3 |
| Video: detenerse en el PARE | 10 | Video animado de 12 segundos |
| Preguntas con celular | 15 | 4 preguntas (opción múltiple y verdadero/falso) y 1 encuesta |
| Cierre | 5 | Diapositiva 8 |

También agrega, en **Normativa**, una «Fuente de ejemplo» con un artículo marcado **Pendiente de validación**, para ver cómo funciona esa sección.

> **Sobre el contenido:** es genérico (las formas de PARE, CEDA EL PASO y el semáforo) y está marcado como ejemplo. **No reproduce la normativa de ningún país.** Antes de usarlo con alumnos reales, revíselo con la normativa vigente. El artículo de ejemplo no es un artículo real: su texto lo dice.

Los archivos (imágenes, PDF y video, unos 220 KB en total) vienen dentro del programa, así que la clase de ejemplo funciona **sin Internet**.

## Para desarrolladores: regenerar la demostración

```bash
npm run demo:archivos   # imágenes, PDF y video de la clase de ejemplo (crates/aula-core/demo/)
npm run demo:video      # graba el video y genera docs/demo/ (video, portada y GIF)
```

- `demo:video` usa Playwright (`tests/demo/grabar-demo.spec.ts`): graba Mi pantalla, el proyector y dos celulares Pixel 7, y `scripts/compose-demo-video.mjs` los une con ffmpeg en un video 1920×1080 con subtítulos. Tarda unos 3 minutos.
- El puente se inicia con `--wifi-simulado 192.168.1.20` para que el QR muestre una dirección de red local realista aunque el equipo que graba no tenga WiFi. Esa opción solo existe en el puente de pruebas; la aplicación instalada siempre usa la red real.
- Hace falta `ffmpeg` (con `libx264` y `libvpx-vp9`) y, para los subtítulos, la fuente Inter (o Liberation Sans o DejaVu Sans).
