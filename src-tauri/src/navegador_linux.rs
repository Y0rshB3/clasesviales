//! Parte de Linux (WebKitGTK) del navegador de la clase. Linux no es el sistema de los
//! profesores: sirve para desarrollar y para la prueba de humo (`tools/humo-navegador`), que
//! ejecuta de verdad este código. Cada función hace lo mismo que su gemela de `navegador_win.rs`.
//!
//! Todas se piden con `with_webview`: el trabajo corre en el hilo de la interfaz, sin esperar
//! nada. Si algo no se puede, se avisa (o no pasa nada): nunca un pánico.

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use tauri::WebviewWindow;
use webkit2gtk::glib::prelude::Cast;
use webkit2gtk::{
    gio, glib, LoadEvent, NetworkError, PolicyDecisionExt, PolicyDecisionType, PolicyError, ResponsePolicyDecision, ResponsePolicyDecisionExt, SnapshotOptions,
    SnapshotRegion, URIResponseExt, WebViewExt,
};

use super::nativo::{LoadFailure, Native, Sink};

/// Hay foto de lo proyectado (`snapshot` de WebKitGTK → PNG).
pub const HAS_PREVIEW: bool = true;

/// Ancho máximo de la foto para Mi pantalla.
const PHOTO_WIDTH: f64 = 960.0;

/// Una vez, al crear la ventana: avisos que Tauri no expone (carga fallida, caída, historial).
/// Las teclas del presentador las recoge el guion inyectado: aquí no hay un gancho anterior a la página.
pub fn harden(w: &WebviewWindow, sink: Sink, _clicker: Arc<AtomicBool>) -> bool {
    w.with_webview(move |pw| {
        let view = pw.inner();

        let s = sink.clone();
        view.connect_load_failed(move |_, _, uri, error| match classify(error) {
            Some(failure) => {
                eprintln!("[aula] la página no cargó ({failure:?}): {uri}: {error}");
                s(Native::LoadFailed(failure));
                true // sin la página de error del motor
            }
            None => false,
        });

        // Aula Digital no descarga archivos de Internet. Lo que la página principal recibe y no
        // se puede mostrar (o viene «para guardar») se descarta y se avisa. wry solo atiende las
        // descargas que el motor ya empezó; en WebKitGTK esta respuesta ni siquiera llega a eso.
        let s = sink.clone();
        view.connect_decide_policy(move |_, decision, kind| {
            if kind != PolicyDecisionType::Response {
                return false;
            }
            let Some(response) = decision.downcast_ref::<ResponsePolicyDecision>() else { return false };
            if !response.is_main_frame_main_resource() {
                return false;
            }
            let attachment = response.response().is_some_and(|r| r.suggested_filename().is_some() && r.mime_type().is_none_or(|m| m != "text/html"));
            if response.is_mime_type_supported() && !attachment {
                return false;
            }
            decision.ignore();
            s(Native::DownloadRefused);
            true
        });

        let s = sink.clone();
        view.connect_load_failed_with_tls_errors(move |_, _, _, _| {
            s(Native::LoadFailed(LoadFailure::Certificate));
            true
        });

        let s = sink.clone();
        view.connect_web_process_terminated(move |_, _| s(Native::Crashed));

        // Atrás / adelante: al cargar y cada vez que cambia la dirección (también sin recargar).
        let s = sink.clone();
        view.connect_load_changed(move |v, event| {
            if matches!(event, LoadEvent::Committed | LoadEvent::Finished) {
                s(Native::History { back: v.can_go_back(), forward: v.can_go_forward() });
            }
        });
        let s = sink.clone();
        view.connect_uri_notify(move |v| s(Native::History { back: v.can_go_back(), forward: v.can_go_forward() }));
    })
    .is_ok()
}

/// ¿Es un fallo de verdad de la página principal? `None`: no (se canceló, era una descarga…).
fn classify(error: &glib::Error) -> Option<LoadFailure> {
    if error.matches(NetworkError::Cancelled) || error.matches(PolicyError::FrameLoadInterruptedByPolicyChange) {
        return None;
    }
    // Una dirección que la aplicación no deja abrir ya se avisa por otro lado.
    if error.matches(PolicyError::CannotShowUri) || error.matches(PolicyError::Failed) {
        return None;
    }
    if error.kind::<gio::ResolverError>().is_some() {
        return Some(LoadFailure::NotFound);
    }
    if error.kind::<gio::TlsError>().is_some() {
        return Some(LoadFailure::Certificate);
    }
    Some(match error.kind::<gio::IOErrorEnum>() {
        Some(gio::IOErrorEnum::NetworkUnreachable) => LoadFailure::Offline,
        Some(gio::IOErrorEnum::HostNotFound | gio::IOErrorEnum::HostUnreachable | gio::IOErrorEnum::ConnectionRefused | gio::IOErrorEnum::TimedOut) => LoadFailure::NotFound,
        _ => LoadFailure::Other,
    })
}

/// Silencio nativo e inmediato de toda la vista (no depende de la página).
pub fn set_muted(w: &WebviewWindow, muted: bool, sink: Sink) -> bool {
    w.with_webview(move |pw| {
        let view = pw.inner();
        view.set_is_muted(muted);
        sink(Native::Muted { muted, done: view.is_muted() == muted });
    })
    .is_ok()
}

/// Atrás / adelante con el historial real del motor.
pub fn history(w: &WebviewWindow, back: bool) -> bool {
    w.with_webview(move |pw| {
        let view = pw.inner();
        if back {
            if view.can_go_back() {
                view.go_back();
            }
        } else if view.can_go_forward() {
            view.go_forward();
        }
    })
    .is_ok()
}

/// Pide una foto de lo que muestra la página. Llega como `Native::Photo`.
pub fn capture(w: &WebviewWindow, sink: Sink) -> bool {
    w.with_webview(move |pw| {
        let view = pw.inner();
        view.snapshot(SnapshotRegion::Visible, SnapshotOptions::NONE, None::<&gio::Cancellable>, move |result| {
            sink(Native::Photo(result.ok().and_then(png)));
        });
    })
    .is_ok()
}

/// La foto en PNG, reducida: Mi pantalla la muestra en un recuadro pequeño.
fn png(surface: cairo::Surface) -> Option<Vec<u8>> {
    let image = cairo::ImageSurface::try_from(surface).ok()?;
    let (width, height) = (image.width(), image.height());
    if width <= 0 || height <= 0 {
        return None;
    }
    let scale = (PHOTO_WIDTH / f64::from(width)).min(1.0);
    let small = cairo::ImageSurface::create(cairo::Format::Rgb24, ((f64::from(width) * scale).round() as i32).max(1), ((f64::from(height) * scale).round() as i32).max(1)).ok()?;
    {
        let cr = cairo::Context::new(&small).ok()?;
        cr.scale(scale, scale);
        cr.set_source_surface(&image, 0.0, 0.0).ok()?;
        cr.paint().ok()?;
    }
    let mut bytes = Vec::new();
    small.write_to_png(&mut bytes).ok()?;
    Some(bytes)
}
