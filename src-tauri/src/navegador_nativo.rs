//! Lo que la parte nativa de cada sistema (WebView2 en Windows, WebKitGTK en Linux) le cuenta
//! al actor del navegador de la clase (`navegador.rs`).
//!
//! No depende de nada: lo comparten `navegador.rs`, `navegador_win.rs` y `navegador_linux.rs`,
//! y también la comprobación de tipos para Windows (`tools/tipos-windows`).

use std::sync::Arc;

/// Por qué no cargó la página principal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadFailure {
    /// No hay Internet.
    Offline,
    /// El nombre no existe o el sitio no responde.
    NotFound,
    /// El certificado de seguridad no es válido.
    Certificate,
    Other,
}

/// Tecla del presentador pulsada con el foco dentro de la página. Solo Windows las recoge antes
/// que la página; en los demás sistemas las entrega el guion inyectado.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeKey {
    /// AvPág.
    Next,
    /// RePág.
    Prev,
}

/// Avisos del motor. Llegan desde el hilo de la interfaz: quien los recibe solo debe
/// guardarlos o reenviarlos, nunca esperar.
#[derive(Debug)]
pub enum Native {
    /// La navegación de la página principal falló (sin Internet, nombre que no existe…).
    LoadFailed(LoadFailure),
    #[cfg_attr(not(windows), allow(dead_code))]
    Key(NativeKey),
    /// La página quiso descargar un archivo y se rechazó. En Windows lo avisa Tauri
    /// (`on_download`); en Linux, la parte nativa.
    #[cfg_attr(windows, allow(dead_code))]
    DownloadRefused,
    /// El proceso de la página se cayó.
    Crashed,
    /// Si se puede ir atrás y adelante, según el historial real del motor.
    History { back: bool, forward: bool },
    /// Resultado de pedir el silencio nativo: `muted` es lo pedido y `done`, si el motor lo aceptó.
    Muted { muted: bool, done: bool },
    /// Foto de la página (PNG o JPEG), o `None` si no se pudo tomar.
    Photo(Option<Vec<u8>>),
}

/// A dónde van los avisos.
pub type Sink = Arc<dyn Fn(Native) + Send + Sync + 'static>;
