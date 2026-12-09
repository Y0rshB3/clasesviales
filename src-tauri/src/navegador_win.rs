//! Parte de Windows (WebView2) del navegador de la clase: lo que Tauri y wry no exponen.
//!
//! OJO: este archivo solo se ha comprobado de tipos (`cargo check --target
//! x86_64-pc-windows-msvc`, ver `tools/tipos-windows`). Nunca se ha ejecutado en Windows.
//! Por eso cada cosa es opcional: si una interfaz no existe en el WebView2 instalado o una
//! llamada falla, se sigue sin ella (el guion inyectado y el actor tienen un camino de reserva
//! para todo). Nunca un pánico, y nunca se espera una respuesta: las funciones se piden con
//! `with_webview`, corren en el hilo de la interfaz y contestan por el `Sink`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    AcceleratorKeyPressedEventHandler, CapturePreviewCompletedHandler, HistoryChangedEventHandler, LaunchingExternalUriSchemeEventHandler,
    NavigationCompletedEventHandler, PermissionRequestedEventHandler, ProcessFailedEventHandler, ScriptDialogOpeningEventHandler,
};
use windows::core::{Interface, BOOL};
use windows::Win32::System::Com::{STREAM_SEEK_END, STREAM_SEEK_SET};
use windows::Win32::UI::Shell::SHCreateMemStream;

use super::nativo::{LoadFailure, Native, NativeKey, Sink};

/// Hay foto de lo proyectado (`CapturePreview`).
pub const HAS_PREVIEW: bool = true;

/// Tamaño máximo razonable de una foto (una página 4K en JPEG pesa mucho menos).
const MAX_PHOTO: u64 = 20_000_000;

const VK_PRIOR: u32 = 0x21; // RePág
const VK_NEXT: u32 = 0x22; // AvPág

/// Una vez, al crear la ventana: ajustes seguros y avisos del motor.
/// `clicker`: si AvPág / RePág deben pasar de punto ahora (solo cuando los alumnos ven la página).
pub fn harden(w: &WebviewWindow, sink: Sink, clicker: Arc<AtomicBool>) -> bool {
    w.with_webview(move |pw| unsafe {
        let controller = pw.controller();
        let Ok(core) = controller.CoreWebView2() else { return };
        // Los identificadores de cada suscripción no se guardan: duran lo que dura la ventana.
        let mut token = 0i64;

        if let Ok(s) = core.Settings() {
            let _ = s.SetAreDefaultScriptDialogsEnabled(false); // alert / confirm / prompt: sin ventanas modales
            let _ = s.SetAreHostObjectsAllowed(false);
            let _ = s.SetIsStatusBarEnabled(false);
            let _ = s.SetAreDevToolsEnabled(false);
            let _ = s.SetIsBuiltInErrorPageEnabled(false); // la aplicación muestra su propio «No hay Internet»
            if let Ok(s3) = s.cast::<ICoreWebView2Settings3>() {
                let _ = s3.SetAreBrowserAcceleratorKeysEnabled(false); // F5, Ctrl+P, Ctrl+F, F12…
            }
            if let Ok(s4) = s.cast::<ICoreWebView2Settings4>() {
                let _ = s4.SetIsPasswordAutosaveEnabled(false);
                let _ = s4.SetIsGeneralAutofillEnabled(false);
            }
        }

        // Con los diálogos apagados, el motor pregunta aquí: se contesta «sí» sin mostrar nada
        // (igual que el guion inyectado). Así un «¿salir de la página?» no frena un cambio de página.
        let _ = core.add_ScriptDialogOpening(
            &ScriptDialogOpeningEventHandler::create(Box::new(|_, args| {
                if let Some(a) = args {
                    let _ = a.Accept();
                }
                Ok(())
            })),
            &mut token,
        );

        // Permisos (cámara, micrófono, ubicación, avisos…): siempre NO, sin preguntar en el proyector.
        let _ = core.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(|_, args| {
                if let Some(a) = args {
                    let _ = a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                }
                Ok(())
            })),
            &mut token,
        );

        // Enlaces que abren otro programa (correo, llamadas, tiendas): no, y sin preguntar.
        if let Ok(c18) = core.cast::<ICoreWebView2_18>() {
            let _ = c18.add_LaunchingExternalUriScheme(
                &LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, args| {
                    if let Some(a) = args {
                        let _ = a.SetCancel(true);
                    }
                    Ok(())
                })),
                &mut token,
            );
        }

        // ¿Cargó de verdad la página principal? (wry solo dice «terminó»).
        let s = sink.clone();
        let _ = core.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                let Some(a) = args else { return Ok(()) };
                let mut ok = BOOL::default();
                if a.IsSuccess(&mut ok).is_err() || ok.as_bool() {
                    return Ok(());
                }
                let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                if a.WebErrorStatus(&mut status).is_ok() {
                    if let Some(failure) = classify(status) {
                        s(Native::LoadFailed(failure));
                    }
                }
                Ok(())
            })),
            &mut token,
        );

        let s = sink.clone();
        let _ = core.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED;
                if let Some(a) = args {
                    let _ = a.ProcessFailedKind(&mut kind);
                }
                // Solo cuenta la caída de la página o del motor entero. Una página lenta, un
                // marco o un proceso auxiliar que el motor repone solo no son «se cerró sola».
                if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                    s(Native::Crashed);
                }
                Ok(())
            })),
            &mut token,
        );

        // Atrás / adelante según el historial real.
        let s = sink.clone();
        let _ = core.add_HistoryChanged(
            &HistoryChangedEventHandler::create(Box::new(move |core, _| {
                if let Some(core) = core {
                    let (mut back, mut forward) = (BOOL::default(), BOOL::default());
                    let _ = core.CanGoBack(&mut back);
                    let _ = core.CanGoForward(&mut forward);
                    s(Native::History { back: back.as_bool(), forward: forward.as_bool() });
                }
                Ok(())
            })),
            &mut token,
        );

        // Teclas que no escriben un carácter llegan aquí ANTES que a la página. Las del
        // presentador (AvPág / RePág) se consumen y van al núcleo, pero solo mientras los
        // alumnos ven la página: en «solo para mí» desplazan la página como siempre.
        let s = sink.clone();
        let _ = controller.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(a) = args else { return Ok(()) };
                if !clicker.load(Ordering::Relaxed) {
                    return Ok(());
                }
                let mut vk = 0u32;
                if a.VirtualKey(&mut vk).is_err() {
                    return Ok(());
                }
                let key = match vk {
                    VK_NEXT => NativeKey::Next,
                    VK_PRIOR => NativeKey::Prev,
                    _ => return Ok(()),
                };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                let _ = a.KeyEventKind(&mut kind);
                // Tecla sostenida: se consume, pero cuenta una sola vez (no se pasan varios puntos).
                let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                let repeated = a.PhysicalKeyStatus(&mut status).is_ok() && status.WasKeyDown.as_bool();
                // Si no se pudo consumir, la página la recibe y la recoge el guion: no se avisa dos veces.
                if a.SetHandled(true).is_ok() && kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && !repeated {
                    s(Native::Key(key));
                }
                Ok(())
            })),
            &mut token,
        );
    })
    .is_ok()
}

/// ¿Es un fallo de verdad de la página principal? `None`: no se avisa (se canceló, o el
/// servidor contestó con su propia página de error, que es contenido y se muestra).
fn classify(status: COREWEBVIEW2_WEB_ERROR_STATUS) -> Option<LoadFailure> {
    const CERTIFICATE: [COREWEBVIEW2_WEB_ERROR_STATUS; 5] = [
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID,
    ];
    const NOT_FOUND: [COREWEBVIEW2_WEB_ERROR_STATUS; 4] = [
        COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE,
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT,
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT,
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED,
    ];
    const OTHER: [COREWEBVIEW2_WEB_ERROR_STATUS; 2] = [COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET, COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED];
    if CERTIFICATE.contains(&status) {
        Some(LoadFailure::Certificate)
    } else if status == COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED {
        Some(LoadFailure::Offline)
    } else if NOT_FOUND.contains(&status) {
        Some(LoadFailure::NotFound)
    } else if OTHER.contains(&status) {
        Some(LoadFailure::Other)
    } else {
        // OPERATION_CANCELED (otra navegación la reemplazó, o la aplicación la rechazó),
        // CONNECTION_ABORTED, ERROR_HTTP_INVALID_SERVER_RESPONSE, credenciales, UNKNOWN…
        None
    }
}

/// Silencio nativo e inmediato de toda la vista (tecla B, oculto, «solo para mí»).
/// No depende de la página. Avisa si el motor lo aceptó.
pub fn set_muted(w: &WebviewWindow, muted: bool, sink: Sink) -> bool {
    w.with_webview(move |pw| unsafe {
        let done = pw.controller().CoreWebView2().ok().and_then(|core| core.cast::<ICoreWebView2_8>().ok()).is_some_and(|c8| c8.SetIsMuted(muted).is_ok());
        sink(Native::Muted { muted, done });
    })
    .is_ok()
}

/// Atrás / adelante con el historial real del motor.
pub fn history(w: &WebviewWindow, back: bool) -> bool {
    w.with_webview(move |pw| unsafe {
        let Ok(core) = pw.controller().CoreWebView2() else { return };
        let mut can = BOOL::default();
        let _ = if back { core.CanGoBack(&mut can) } else { core.CanGoForward(&mut can) };
        if can.as_bool() {
            let _ = if back { core.GoBack() } else { core.GoForward() };
        }
    })
    .is_ok()
}

/// Pide una foto JPEG de lo que muestra la página. Llega como `Native::Photo`.
pub fn capture(w: &WebviewWindow, sink: Sink) -> bool {
    w.with_webview(move |pw| unsafe {
        let Ok(core) = pw.controller().CoreWebView2() else { return sink(Native::Photo(None)) };
        let Some(stream) = SHCreateMemStream(None) else { return sink(Native::Photo(None)) };
        let filled = stream.clone();
        // El aviso se da una sola vez, termine como termine.
        let once = Arc::new(Mutex::new(Some(sink)));
        let answer = once.clone();
        let asked = core.CapturePreview(
            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG,
            &stream,
            &CapturePreviewCompletedHandler::create(Box::new(move |result| {
                let mut photo: Option<Vec<u8>> = None;
                if result.is_ok() {
                    let mut size = 0u64;
                    if filled.Seek(0, STREAM_SEEK_END, Some(&mut size)).is_ok() && filled.Seek(0, STREAM_SEEK_SET, None).is_ok() && size > 0 && size < MAX_PHOTO {
                        let mut bytes = vec![0u8; size as usize];
                        let mut read = 0u32;
                        if filled.Read(bytes.as_mut_ptr() as *mut _, bytes.len() as u32, Some(&mut read)).is_ok() && read > 0 {
                            bytes.truncate(read as usize);
                            photo = Some(bytes);
                        }
                    }
                }
                if let Some(sink) = answer.lock().ok().and_then(|mut s| s.take()) {
                    sink(Native::Photo(photo));
                }
                Ok(())
            })),
        );
        if asked.is_err() {
            if let Some(sink) = once.lock().ok().and_then(|mut s| s.take()) {
                sink(Native::Photo(None));
            }
        }
    })
    .is_ok()
}
