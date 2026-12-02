//! Aplicación de escritorio (Tauri 2). Solo conecta el núcleo con Windows:
//! ventanas, monitores, protocolo de archivos, almacén seguro de claves y
//! versiones nuevas (actualizador firmado de Tauri).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use aula_core::classroom::AudienceView;
use aula_core::platform::{EventSink, MonitorInfo, SecretStore, WindowHost};
use aula_core::update::{AppUpdater, BoxFuture, Progress, UpdateInfo};
use aula_core::{api, ApiError, Core, PrivateView};
use serde_json::Value;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, PhysicalPosition, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_updater::UpdaterExt;

const MAIN: &str = "main";
const AUDIENCE: &str = "audience";
/// Igual que en tauri.conf.json: en Windows todas las ventanas deben compartir estos
/// argumentos de WebView2. Permite que los videos se reproduzcan sin un clic en el proyector.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required";

/// Cada ventana recibe su estado por un canal propio (no por eventos globales):
/// en Tauri, un `listen()` global de cualquier ventana también recibe los eventos
/// dirigidos a otra. Con canales, la pantalla de alumnos no puede recibir el
/// estado privado aunque lo intente.
struct TauriHost {
    app: AppHandle,
    main_channel: Mutex<Option<Channel<Value>>>,
    audience_channel: Mutex<Option<Channel<Value>>>,
}

impl EventSink for TauriHost {
    fn private_state(&self, v: &PrivateView) {
        if let (Some(ch), Ok(json)) = (self.main_channel.lock().unwrap().as_ref(), serde_json::to_value(v)) {
            let _ = ch.send(json);
        }
    }
    fn audience_view(&self, v: &AudienceView) {
        if let (Some(ch), Ok(json)) = (self.audience_channel.lock().unwrap().as_ref(), serde_json::to_value(v)) {
            let _ = ch.send(json);
        }
    }
}

impl WindowHost for TauriHost {
    fn monitors(&self) -> Vec<MonitorInfo> {
        let main_pos = self
            .app
            .get_webview_window(MAIN)
            .and_then(|w| w.current_monitor().ok().flatten())
            .map(|m| *m.position());
        let primary_pos = self.app.primary_monitor().ok().flatten().map(|m| *m.position());
        self.app
            .available_monitors()
            .unwrap_or_default()
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let pos = *m.position();
                let size = *m.size();
                let raw = m.name().cloned().unwrap_or_default();
                let is_main = Some(pos) == main_pos;
                let name = format!("Pantalla {} · {}×{}", i + 1, size.width, size.height);
                MonitorInfo {
                    id: format!("{raw}@{},{}", pos.x, pos.y),
                    name,
                    width: size.width,
                    height: size.height,
                    x: pos.x,
                    y: pos.y,
                    scale: m.scale_factor(),
                    primary: Some(pos) == primary_pos,
                    is_main_window: is_main,
                    nickname: String::new(),
                }
            })
            .collect()
    }

    fn open_audience(&self, m: &MonitorInfo) -> Result<(), String> {
        let win = match self.app.get_webview_window(AUDIENCE) {
            Some(w) => w,
            None => WebviewWindowBuilder::new(&self.app, AUDIENCE, WebviewUrl::App("audience.html".into()))
                .title("Aula Digital · Pantalla de alumnos")
                .inner_size(1280.0, 720.0)
                .visible(false)
                .focused(false)
                .additional_browser_args(BROWSER_ARGS)
                .build()
                .map_err(|e| e.to_string())?,
        };
        let _ = win.set_fullscreen(false);
        win.set_position(PhysicalPosition::new(m.x + 40, m.y + 40)).map_err(|e| e.to_string())?;
        // En la misma pantalla del profesor (modo prueba) se abre como ventana normal.
        if !m.is_main_window {
            win.set_fullscreen(true).map_err(|e| e.to_string())?;
        }
        win.show().map_err(|e| e.to_string())?;
        // El foco vuelve a Mi pantalla para que el teclado y el presentador sigan funcionando.
        if let Some(main) = self.app.get_webview_window(MAIN) {
            let _ = main.set_focus();
        }
        Ok(())
    }

    fn close_audience(&self) {
        if let Some(w) = self.app.get_webview_window(AUDIENCE) {
            let _ = w.destroy();
        }
    }

    fn is_audience_open(&self) -> bool {
        self.app.get_webview_window(AUDIENCE).is_some()
    }
}

/// Clave de Gemini en el Administrador de credenciales de Windows.
struct KeyringSecrets;

impl SecretStore for KeyringSecrets {
    fn get(&self, key: &str) -> Option<String> {
        keyring::Entry::new("Aula Digital", key).ok()?.get_password().ok()
    }
    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        keyring::Entry::new("Aula Digital", key)
            .and_then(|e| e.set_password(value))
            .map_err(|e| e.to_string())
    }
    fn delete(&self, key: &str) {
        if let Ok(e) = keyring::Entry::new("Aula Digital", key) {
            let _ = e.delete_credential();
        }
    }
}

/// Versiones nuevas: el actualizador de Tauri descarga desde la página de versiones
/// (`plugins.updater` en tauri.conf.json) y comprueba la firma antes de instalar.
struct TauriUpdater(AppHandle);

impl AppUpdater for TauriUpdater {
    fn current_version(&self) -> String {
        self.0.package_info().version.to_string()
    }
    fn check(&self) -> BoxFuture<'_, Result<Option<UpdateInfo>, String>> {
        Box::pin(async move {
            let update = self.0.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
            Ok(update.map(|u| UpdateInfo { version: u.version.clone(), notes: u.body.clone().unwrap_or_default(), date: u.date.map(|d| d.date().to_string()) }))
        })
    }
    fn install(&self, progress: Progress) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async move {
            let update = self.0.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
            let Some(update) = update else { return Err("No hay una versión nueva.".into()) };
            let mut downloaded = 0u64;
            // En Windows, el instalador cierra la aplicación y la vuelve a abrir.
            update
                .download_and_install(
                    |chunk, total| {
                        downloaded += chunk as u64;
                        progress(downloaded, total);
                    },
                    || {},
                )
                .await
                .map_err(|e| e.to_string())?;
            self.0.restart();
        })
    }
}

fn forbidden() -> ApiError {
    ApiError { code: "forbidden".into(), message: "Esta ventana no tiene permiso para realizar esa acción.".into() }
}

/// Único comando de Mi pantalla. Solo la ventana `main` puede usarlo
/// (lo exigen los permisos de Tauri y, además, esta comprobación).
#[tauri::command]
async fn api(window: tauri::WebviewWindow, core: tauri::State<'_, Core>, cmd: String, args: Value) -> Result<Value, ApiError> {
    if window.label() != MAIN {
        return Err(forbidden());
    }
    api::dispatch(&core, &cmd, args).await
}

/// Únicas acciones de la pantalla de alumnos.
#[tauri::command]
fn audience(window: tauri::WebviewWindow, core: tauri::State<'_, Core>, cmd: String, args: Value) -> Result<Value, ApiError> {
    if window.label() != AUDIENCE {
        return Err(forbidden());
    }
    api::dispatch_audience(&core, &cmd, args)
}

/// Mi pantalla se suscribe a su estado privado.
#[tauri::command]
fn subscribe(window: tauri::WebviewWindow, host: tauri::State<'_, Arc<TauriHost>>, core: tauri::State<'_, Core>, channel: Channel<Value>) -> Result<(), ApiError> {
    match window.label() {
        MAIN => {
            *host.main_channel.lock().unwrap() = Some(channel);
            core.emit();
        }
        AUDIENCE => {
            *host.audience_channel.lock().unwrap() = Some(channel);
            // Siempre se envía la vista pública actual al conectarse.
            let v = core.audience_view();
            host.audience_view(&v);
        }
        _ => return Err(forbidden()),
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        // Materiales por identificador: aula://localhost/<id> (http://aula.localhost/<id> en Windows).
        .register_asynchronous_uri_scheme_protocol("aula", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            std::thread::spawn(move || {
                let id = request.uri().path().trim_start_matches('/').to_string();
                let range = request.headers().get("range").and_then(|v| v.to_str().ok()).map(String::from);
                let resp = match app.try_state::<Core>() {
                    Some(core) => api::serve_resource(&core, &id, range.as_deref()),
                    None => aula_core::library::FileResponse::error(503),
                };
                let mut b = tauri::http::Response::builder()
                    .status(resp.status)
                    .header("Content-Type", resp.content_type)
                    .header("Access-Control-Allow-Origin", "*")
                    .header("Access-Control-Expose-Headers", "Content-Range, Accept-Ranges, Content-Length");
                for (k, v) in resp.headers {
                    b = b.header(k, v);
                }
                responder.respond(b.body(resp.body).unwrap_or_default());
            });
        })
        .invoke_handler(tauri::generate_handler![api, audience, subscribe])
        .setup(|app| {
            let handle = app.handle().clone();
            let data_dir = app.path().app_local_data_dir()?;
            let host = Arc::new(TauriHost {
                app: handle.clone(),
                main_channel: Mutex::new(None),
                audience_channel: Mutex::new(None),
            });
            app.manage(host.clone());
            let core = Core::open(&data_dir, host.clone(), host.clone(), Arc::new(KeyringSecrets))
                .map_err(|e| Box::<dyn std::error::Error>::from(ApiError::from(e).message))?;
            core.set_updater(Arc::new(TauriUpdater(handle.clone())));
            app.manage(core.clone());
            // Vigila las pantallas: si se desconecta el proyector, la clase sigue; si el
            // profesor arrastra Mi pantalla a otra, Ajustes y el proyector se enteran al momento.
            std::thread::spawn(move || {
                let mut last: Vec<MonitorInfo> = vec![];
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                    let now = host.monitors();
                    let key = |l: &[MonitorInfo]| l.iter().map(|m| (m.id.clone(), m.is_main_window)).collect::<Vec<_>>();
                    if key(&now) != key(&last) {
                        core.on_monitors_changed(&now);
                        last = now;
                    }
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            let app = window.app_handle();
            match (window.label(), event) {
                (AUDIENCE, WindowEvent::Destroyed) => {
                    if let Some(host) = app.try_state::<Arc<TauriHost>>() {
                        *host.audience_channel.lock().unwrap() = None;
                    }
                    if let Some(core) = app.try_state::<Core>() {
                        core.on_audience_closed();
                    }
                }
                // Al cerrar Mi pantalla se cierra también la de alumnos.
                (MAIN, WindowEvent::CloseRequested { .. }) => {
                    if let Some(w) = app.get_webview_window(AUDIENCE) {
                        let _ = w.destroy();
                    }
                }
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("no se pudo iniciar Aula Digital");

    app.run(|app, event| {
        if let RunEvent::Exit = event {
            if let Some(core) = app.try_state::<Core>() {
                // Si se cierra durante la demostración, se borra y la copia automática es la de los datos del profesor.
                if let Err(e) = core.demo_stop() {
                    eprintln!("[aula] no se pudo cerrar la demostración: {e}");
                }
                core.live_stop();
                if let Err(e) = aula_core::backup::auto_backup(&core) {
                    eprintln!("[aula] copia automática fallida: {e}");
                }
            }
        }
    });
}
