# Comprobación de tipos de la parte de Windows del navegador de la clase

`src-tauri/src/navegador_win.rs` usa WebView2 directamente (silencio nativo, resultado de la carga,
teclas del presentador, ajustes, permisos, historial y foto). Solo compila en Windows, y en este
proyecto se desarrolla y se prueba en Linux. Esta carpeta permite al menos saber, desde Linux, si
ese archivo **compila** contra las mismas versiones de Tauri, `webview2-com` y `windows` que usa
la aplicación.

```sh
rustup target add x86_64-pc-windows-msvc   # una sola vez
tools/tipos-windows/comprobar.sh
```

Termina con `Finished` si los tipos son correctos.

## Qué dice y qué no

- Dice que cada llamada a WebView2 existe y recibe y devuelve los tipos correctos, y que las cuatro
  funciones que usa `navegador.rs` tienen la firma que este espera.
- **No ejecuta nada.** No dice si WebView2 se comporta como se espera: eso solo se sabe en Windows
  (lista manual en `docs/PRUEBAS.md`).
- No compila la aplicación entera para Windows: el núcleo incluye SQLite en C y para eso hace falta
  el compilador de Microsoft. Por eso aquí solo entran `navegador_nativo.rs` y `navegador_win.rs`,
  que no dependen del núcleo. La aplicación entera se compila en el trabajo «Instalador para
  Windows» de CI.

`Cargo.lock` sale del de la raíz: si allí cambia la versión de Tauri, hay que copiarlo de nuevo.
