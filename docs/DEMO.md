# Demostración de Aula Digital

Tres formas de ver cómo funciona: un **video**, la **demostración** dentro de la aplicación (que se borra sola al salir) y una prueba **en el navegador** sin instalar nada en Windows.

## 1. El video (1 min 50 s)

[![Demostración: Mi pantalla, proyector y dos celulares](demo/portada.jpg)](demo/demo-aula-digital.mp4)

**[Ver el video completo (MP4, 4 MB)](demo/demo-aula-digital.mp4)**. No tiene sonido; los subtítulos explican cada paso.

Muestra a la vez lo que ve el profesor (**Mi pantalla**), lo que ven los alumnos en el **proyector** y **dos celulares** que responden una pregunta. El recorrido completo:

1. En la bienvenida, el botón «Ver la demostración».
2. La clase de 60 minutos, dividida en partes con sus minutos.
3. «Iniciar clase»: el proyector queda en espera.
4. «Mostrar»: las notas privadas se ven solo en Mi pantalla.
5. Avanzar con las flechas, ocultar con la tecla **B**, PDF por páginas y video.
6. Preguntas con celular: QR y código, los alumnos entran con su nombre, responden y se revela la respuesta.
7. La clase queda guardada en «Clases dictadas» con el porcentaje de aciertos.
8. «Salir de la demostración»: todo se borra y la aplicación vuelve a la bienvenida, limpia.

## 2. La demostración dentro de la aplicación

Sirve para mostrarle la aplicación al profesor **sin tocar sus clases** y sin dejar nada de prueba.

**Cómo se abre:** con la opción **Demostración** del menú lateral (abajo, junto a Ayuda), o con el botón **«Ver la demostración»** de la bienvenida, de Inicio (si todavía no hay clases) o de Ayuda.

**Qué trae:**

| | |
|---|---|
| Clases | «Señales de tránsito» (1 h, lista para dictar) y «Repaso: semáforo y conducción segura» (1 h 30 min) |
| Materiales | 8 diapositivas propias con notas privadas, un PDF de lectura, 2 imágenes de señales y un video de 12 segundos, ordenados por temas («Señales», «Semáforo», «Lecturas», «Videos») |
| Preguntas | 8 preguntas (opción múltiple y verdadero/falso) y 1 encuesta |
| Clases dictadas | 2 clases ya dictadas, con porcentaje de aciertos y «Repasar las falladas» |
| Normativa | Una «Fuente de ejemplo» con un artículo **Pendiente de validación** |

Todo funciona de verdad: se puede iniciar la clase, proyectar, usar la tecla B y responder con celulares reales en el WiFi del aula.

**Mientras está abierta** se ve una franja azul arriba: «Está viendo la demostración». Las copias de seguridad y la clave de la IA no se pueden cambiar desde la demostración, porque son del profesor.

**Al salir** (botón **«Salir de la demostración»** de la franja o del menú) se borra todo lo de la demostración: clases, materiales, preguntas y resultados. La aplicación vuelve exactamente a como estaba: con las clases del profesor o, si todavía no tenía, con la bienvenida.

> **Cómo se garantiza que no quede nada:** la demostración usa **otra base de datos y otra carpeta de archivos** (`demostracion`, dentro de la carpeta de datos). Las clases del profesor no se leen ni se modifican mientras dura. Al salir, se borra esa carpeta entera. Si se cierra la aplicación en plena demostración, también se borra (al cerrar o, a más tardar, al volver a abrirla).

### Probarla en 10 minutos (en Windows)

Instale la aplicación (vea [Instalar](../README.md#instalar-para-el-profesor)) y siga estos pasos. Si algo no pasa como dice la columna de la derecha, anótelo: es justo lo que hay que revisar.

| # | Qué hacer | Qué debería pasar |
|---|---|---|
| 1 | Abra Aula Digital y pulse **Ver la demostración**. | Aparece la franja azul y, en Inicio, «Señales de tránsito» lista para continuar, y 2 clases dictadas con sus aciertos. |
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
| 12 | Pulse **Terminar clase** y confírmelo. | Se abre «Clases dictadas»: ahora son 3. |
| 13 | Pulse **Salir de la demostración → Salir y borrar la demostración**. | Desaparece la franja y no queda nada de la demostración: vuelve la bienvenida (o las clases del profesor, si ya tenía). |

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

Pulse **Ver la demostración** y siga los pasos de arriba. Funciona con el **mismo núcleo** que la aplicación de escritorio: los datos, la demostración y el servidor de los celulares son los reales. Los celulares conectados al mismo WiFi que el equipo pueden responder de verdad. Lo único simulado son las dos pantallas: no se abre una ventana en el proyector, por eso se usa la segunda pestaña.

## Sobre el contenido de la demostración

Es genérico (las formas de PARE, CEDA EL PASO, el semáforo y hábitos de conducción segura). **No reproduce la normativa de ningún país.** El artículo de Normativa no es un artículo real: su texto lo dice.

Los archivos (imágenes, PDF y video, unos 220 KB en total) vienen dentro del programa, así que la demostración funciona **sin Internet**.

## Para desarrolladores: regenerar la demostración

```bash
npm run demo:archivos   # imágenes, PDF y video de la demostración (crates/aula-core/demo/)
npm run demo:video      # graba el video y genera docs/demo/ (video, portada y GIF)
```

- El contenido se arma en `crates/aula-core/src/demo.rs` y la base aparte se abre y se borra en `Core::demo_start` y `Core::demo_stop` (`crates/aula-core/src/core.rs`).
- `demo:video` usa Playwright (`tests/demo/grabar-demo.spec.ts`): graba Mi pantalla, el proyector y dos celulares Pixel 7, y `scripts/compose-demo-video.mjs` los une con ffmpeg en un video 1920×1080 con subtítulos. Tarda unos 3 minutos.
- El puente se inicia con `--wifi-simulado 192.168.1.20` para que el QR muestre una dirección de red local realista aunque el equipo que graba no tenga WiFi. Esa opción solo existe en el puente de pruebas; la aplicación instalada siempre usa la red real.
- Hace falta `ffmpeg` (con `libx264` y `libvpx-vp9`) y, para los subtítulos, la fuente Inter (o Liberation Sans o DejaVu Sans).
