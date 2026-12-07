//! Comprobación de tipos de `src-tauri/src/navegador_win.rs` desde Linux:
//!
//! ```text
//! tools/tipos-windows/comprobar.sh
//! ```
//!
//! La aplicación completa no se puede comprobar así (el núcleo compila SQLite en C y para eso
//! hace falta el compilador de Microsoft), pero esta parte no depende del núcleo.
//!
//! Solo dice que el código COMPILA contra las interfaces de WebView2. No lo ejecuta.

#![allow(dead_code)]

#[path = "../../../src-tauri/src/navegador_nativo.rs"]
mod nativo;

#[cfg(windows)]
#[path = "../../../src-tauri/src/navegador_win.rs"]
mod native;

/// Las firmas que `src-tauri/src/navegador.rs` espera de la parte nativa. Si alguna cambia en
/// `navegador_win.rs` sin cambiar en las demás, esta comprobación falla aquí, en Linux, y no
/// solo al compilar el instalador.
#[cfg(windows)]
pub fn firmas() {
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;
    use tauri::WebviewWindow;

    let _: bool = native::HAS_PREVIEW;
    let _: fn(&WebviewWindow, nativo::Sink, Arc<AtomicBool>) -> bool = native::harden;
    let _: fn(&WebviewWindow, bool, nativo::Sink) -> bool = native::set_muted;
    let _: fn(&WebviewWindow, bool) -> bool = native::history;
    let _: fn(&WebviewWindow, nativo::Sink) -> bool = native::capture;
}
