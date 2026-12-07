# Prueba de humo del navegador de la clase

Aula Digital muestra las páginas web y los videos de otras plataformas en una ventana propia, la
ventana `navegador`. Esta carpeta es una aplicación Tauri mínima con las tres ventanas de la
aplicación (`main`, `audience` y `navegador`) que sirve para probar esa ventana **de verdad**, sin
el resto de la aplicación.

No es una copia: compila el anfitrión real con `#[path]`.

| Lo que se prueba | Dónde vive |
|---|---|
| El actor que crea, coloca, oculta y destruye la ventana | `src-tauri/src/navegador.rs` |
| Lo que Tauri no expone de WebKitGTK (silencio, carga fallida, historial, foto) | `src-tauri/src/navegador_linux.rs` |
| El guion que se inyecta en cada página | `src-tauri/js/aula-nav.js` |
| El guardián de `aula://` (etiqueta y origen) y sus cabeceras | `navegador::aula_access`, `navegador::aula_response` |

## Cómo se ejecuta

En Linux, con `Xvfb`, `openbox`, `xdotool`, `wmctrl` y `xprop` (paquete `x11-utils`) instalados,
y después de `npm ci` en la raíz (la prueba usa el `pdf.js` del proyecto):

```sh
python3 tools/humo-navegador/humo.py
```

Compila la aplicación de prueba, arranca una pantalla virtual, un sitio «externo» local
(`sitio/`) y la aplicación, y le pide por un puerto local lo mismo que le pediría el núcleo
(`BrowserWant`, `BrowserCommand`). Usa ratón y teclado de verdad. Sale con 0 si todo pasa y deja
`informe.txt`, `app.log` y fotos en `salida/` (o en la carpeta de `--salida`).

Tiene dos partes:

1. **El anfitrión solo** (secciones 1 a 16): `humo.py` hace de núcleo y pide cada cosa por
   separado. Aquí el sitio de prueba es `127.0.0.1` (se usa `allowed_url_for_tests`).
2. **Con el núcleo de verdad** (sección 16b): se conecta `aula_core::Core` al mismo anfitrión,
   igual que hace `src-tauri/src/lib.rs`, y las órdenes son las de Mi pantalla (`api::dispatch`):
   una clase con un enlace de página y otro «como video», «Ver solo yo», «Mostrar a los
   alumnos», tecla B, el presentador dentro de la página, «Reproducir» de un solo clic, terminar.
   El núcleo no deja abrir este mismo equipo, así que el sitio se abre por la dirección de la red
   local del equipo (si no tiene ninguna, esta parte se salta y lo dice).

- `--sin-compilar`: usa el ejecutable que ya exista.
- `-- <argumentos>`: se pasan a `cargo build` (por ejemplo `-- --offline`).
- `CARGO_TARGET_DIR`: dónde compila. En CI se usa el `target/` de la raíz para aprovechar lo ya compilado.

## Qué NO prueba

- **Windows ni WebView2.** Aquí el motor es WebKitGTK y las ventanas las maneja openbox.
  `src-tauri/src/navegador_win.rs` solo se comprueba de tipos (`tools/tipos-windows`).
- **Dos monitores.** Xvfb tiene una sola pantalla: «proyectado» es pantalla completa en esa.
- **Sitios de verdad** (Facebook, TikTok, Google…): las páginas son de prueba.
- **La interfaz.** Mi pantalla y la pantalla de alumnos son páginas de prueba; la interfaz de
  verdad se prueba con Playwright sobre el puente (con un navegador de la clase simulado).
- **Video de un material (`aula://`) en Mi pantalla.** WebKitGTK no reproduce video de un
  protocolo propio (tampoco antes de este cambio); solo se comprueba que la petición llega y se sirve.

Para todo eso está la lista manual de `docs/PRUEBAS.md`.

## Archivos

- `humo.py`: las comprobaciones.
- `src/main.rs`: la aplicación de prueba (puerto de control, ventanas, registro de sucesos).
- `web/`: «Mi pantalla» y «Pantalla de alumnos» de prueba. `web/pdfjs/` lo copia `build.rs` desde `node_modules`.
- `sitio/`: el sitio «externo» (`servidor.py` lo sirve en dos puertos, que son dos orígenes).
  También lo usa `tests/e2e/agente-navegador.spec.ts` para probar el guion en Chromium.
- `Cargo.lock`: sale del de la raíz, con las mismas versiones.
