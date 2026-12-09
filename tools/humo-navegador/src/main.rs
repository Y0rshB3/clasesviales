//! Prueba de humo del navegador de la clase: una aplicación Tauri mínima con las tres ventanas
//! (`main`, `audience`, `navegador`) cuyo navegador es el anfitrión REAL de la aplicación
//! (`src-tauri/src/navegador.rs` + `src-tauri/js/aula-nav.js`, incluidos con `#[path]`).
//!
//! `humo.py` la maneja por TCP (una línea JSON por orden) bajo Xvfb + openbox: le pide lo mismo
//! que le pediría el núcleo (`BrowserWant`, `BrowserCommand`) y mira lo que pasa de verdad en
//! las ventanas y en la página.
//!
//! Al final (orden `nucleo`) se conecta el núcleo DE VERDAD (`aula_core::Core`) a ese mismo
//! anfitrión, igual que hace la aplicación, y las órdenes pasan a ser las de Mi pantalla
//! (`api::dispatch`): una clase con enlaces, «Mostrar a los alumnos», tecla B, «Reproducir»…

#[path = "../../../src-tauri/src/navegador.rs"]
mod navegador;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use aula_core::classroom::AudienceView;
use aula_core::platform::{
    BrowserCommand, BrowserEvent, BrowserHost, BrowserPage, BrowserPlace, BrowserWant, EventSink, MemorySecrets, MonitorInfo, VideoCommand, WindowHost,
};
use aula_core::{api, Core, PrivateView};
use navegador::{AulaAccess, TauriBrowser, NAV};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

const MAIN: &str = "main";
const AUDIENCE: &str = "audience";
/// Los mismos argumentos de WebView2 que la aplicación (en Linux no hacen nada).
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required";
/// Clave fija para hablar con el guion desde las pruebas (la aplicación usa una al azar).
const KEY: &str = "humo";

static EVENTS: Mutex<Vec<Value>> = Mutex::new(Vec::new());
/// El núcleo de verdad, desde que `humo.py` lo pide (orden `nucleo`).
static CORE: OnceLock<Core> = OnceLock::new();

/// Lo que la aplicación le da al núcleo además del navegador: a dónde van los estados y las
/// ventanas. Con una sola pantalla de verdad, se le presenta dos veces: como la del profesor
/// y como «proyector» (así el núcleo proyecta a pantalla completa, como en un aula).
struct HumoHost {
    app: AppHandle,
}

impl EventSink for HumoHost {
    fn private_state(&self, _: &PrivateView) {}
    fn audience_view(&self, v: &AudienceView) {
        ev("publico", AUDIENCE, json!(v));
    }
}

impl WindowHost for HumoHost {
    fn monitors(&self) -> Vec<MonitorInfo> {
        let Some(m) = self.app.primary_monitor().ok().flatten().or_else(|| self.app.available_monitors().ok()?.into_iter().next()) else { return vec![] };
        let one = |id: &str, name: &str, main: bool| MonitorInfo {
            id: id.into(),
            name: name.into(),
            width: m.size().width,
            height: m.size().height,
            x: m.position().x,
            y: m.position().y,
            scale: m.scale_factor(),
            primary: main,
            is_main_window: main,
            nickname: String::new(),
        };
        vec![one("portatil", "Pantalla 1 · portátil", true), one("proyector", "Pantalla 2 · proyector", false)]
    }
    fn open_audience(&self, m: &MonitorInfo) -> Result<(), String> {
        open_audience(&self.app, m.x, m.y, !m.is_main_window)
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

/// Conecta el núcleo de verdad al anfitrión, como `src-tauri/src/lib.rs`.
fn start_core(app: &AppHandle, browser: &Arc<TauriBrowser>) -> Result<&'static Core, String> {
    if CORE.get().is_none() {
        let dir = app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("nucleo");
        let host = Arc::new(HumoHost { app: app.clone() });
        let core = Core::open(&dir, host.clone(), host.clone(), Arc::new(MemorySecrets::default())).map_err(|e| format!("{e:?}"))?;
        core.set_browser(browser.clone());
        core.on_monitors_changed(&host.monitors());
        let _ = CORE.set(core);
    }
    CORE.get().ok_or_else(|| "no hay núcleo".to_string())
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn ev(kind: &str, label: &str, data: Value) {
    let v = json!({ "t": now_ms(), "kind": kind, "label": label, "data": data });
    eprintln!("[ev] {v}");
    EVENTS.lock().unwrap().push(v);
}

#[tauri::command]
fn key(webview: tauri::Webview, k: String) {
    ev("key", webview.label(), json!({ "k": k }));
}

/// Algo privado de Mi pantalla: la página externa NO debe poder llamarlo.
#[tauri::command]
fn secreto() -> String {
    "NOTAS-PRIVADAS".into()
}

fn ask(w: &WebviewWindow, js: &str, ms: u64) -> String {
    let (tx, rx) = mpsc::channel();
    let _ = w.eval_with_callback(format!("(function(){{try{{return {js}}}catch(e){{return 'EXC '+e}}}})()"), move |s| {
        let _ = tx.send(s);
    });
    rx.recv_timeout(Duration::from_millis(ms)).unwrap_or_else(|_| "<sin respuesta>".into())
}

fn geom(app: &AppHandle, label: &str) -> Value {
    let Some(w) = app.get_webview_window(label) else { return json!({ "exists": false }) };
    let p = w.outer_position().ok();
    let s = w.outer_size().ok();
    json!({
        "exists": true,
        "visible": w.is_visible().ok(),
        "focused": w.is_focused().ok(),
        "fullscreen": w.is_fullscreen().ok(),
        "x": p.map(|p| p.x), "y": p.map(|p| p.y),
        "w": s.map(|s| s.width), "h": s.map(|s| s.height),
    })
}

/// Copia de `open_audience` de la aplicación (src-tauri/src/lib.rs).
fn open_audience(app: &AppHandle, x: i32, y: i32, fullscreen: bool) -> Result<(), String> {
    let win = match app.get_webview_window(AUDIENCE) {
        Some(w) => w,
        None => WebviewWindowBuilder::new(app, AUDIENCE, WebviewUrl::App("audience.html".into()))
            .title("Aula Digital · Pantalla de alumnos")
            .inner_size(1280.0, 720.0)
            .visible(false)
            .focused(false)
            .additional_browser_args(BROWSER_ARGS)
            .build()
            .map_err(|e| e.to_string())?,
    };
    let _ = win.set_fullscreen(false);
    win.set_position(PhysicalPosition::new(x + 40, y + 40)).map_err(|e| e.to_string())?;
    if fullscreen {
        win.set_fullscreen(true).map_err(|e| e.to_string())?;
    }
    win.show().map_err(|e| e.to_string())?;
    if let Some(main) = app.get_webview_window(MAIN) {
        let _ = main.set_focus();
    }
    Ok(())
}

/// Lo que el núcleo pediría: `{page: {epoch, nav, url} | null, place, monitor: {x, y, main} | null, sound, cinema, zoom}`.
fn want_from(req: &Value) -> BrowserWant {
    let page = req.get("page").filter(|p| p.is_object()).map(|p| BrowserPage {
        epoch: p["epoch"].as_u64().unwrap_or(1),
        nav: p["nav"].as_u64().unwrap_or(1),
        url: p["url"].as_str().unwrap_or("").to_string(),
    });
    let place = match req["place"].as_str() {
        Some("private") => BrowserPlace::Private,
        Some("projected") => BrowserPlace::Projected,
        _ => BrowserPlace::Hidden,
    };
    let monitor = req.get("monitor").filter(|m| m.is_object()).map(|m| MonitorInfo {
        id: format!("humo@{},{}", m["x"].as_i64().unwrap_or(0), m["y"].as_i64().unwrap_or(0)),
        name: "Pantalla de humo".into(),
        width: m["w"].as_u64().unwrap_or(0) as u32,
        height: m["h"].as_u64().unwrap_or(0) as u32,
        x: m["x"].as_i64().unwrap_or(0) as i32,
        y: m["y"].as_i64().unwrap_or(0) as i32,
        scale: 1.0,
        primary: false,
        is_main_window: m["main"].as_bool().unwrap_or(false),
        nickname: String::new(),
    });
    BrowserWant {
        page,
        place,
        monitor,
        sound: req["sound"].as_bool().unwrap_or(false),
        cinema: req["cinema"].as_bool().unwrap_or(false),
        zoom: req["zoom"].as_f64().unwrap_or(1.0),
    }
}

fn command_from(req: &Value) -> Result<BrowserCommand, String> {
    let n = |k: &str| req[k].as_f64().unwrap_or(0.0);
    Ok(match req["type"].as_str().unwrap_or("") {
        "back" => BrowserCommand::Back,
        "forward" => BrowserCommand::Forward,
        "reload" => BrowserCommand::Reload,
        "scroll" => BrowserCommand::ScrollPages(n("pages")),
        "wheel" => BrowserCommand::Wheel { x: n("x"), y: n("y"), dy: n("dy") },
        "click" => BrowserCommand::Click { x: n("x"), y: n("y") },
        "video" => BrowserCommand::Video(match req["action"].as_str().unwrap_or("") {
            "play" => VideoCommand::Play,
            "pause" => VideoCommand::Pause,
            "seek" => VideoCommand::Seek(n("value")),
            "seek_by" => VideoCommand::SeekBy(n("value")),
            "volume" => VideoCommand::Volume(n("value")),
            other => return Err(format!("acción de video desconocida: {other}")),
        }),
        other => return Err(format!("orden desconocida para el navegador: {other}")),
    })
}

fn handle(app: &AppHandle, browser: &Arc<TauriBrowser>, req: &Value) -> Result<Value, String> {
    let s = |k: &str| req.get(k).and_then(|v| v.as_str()).map(String::from);
    let i = |k: &str| req.get(k).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let b = |k: &str| req.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    match s("cmd").as_deref().unwrap_or("") {
        "monitors" => Ok(json!(app
            .available_monitors()
            .map_err(|e| e.to_string())?
            .iter()
            .map(|m| json!({ "name": m.name(), "x": m.position().x, "y": m.position().y, "w": m.size().width, "h": m.size().height, "scale": m.scale_factor() }))
            .collect::<Vec<_>>())),
        "open_audience" => open_audience(app, i("x"), i("y"), b("fullscreen")).map(|_| json!(true)),
        // Lo mismo que hace el núcleo: BrowserHost::apply / command / preview / clear_data / caps.
        "want" => {
            let t0 = Instant::now();
            browser.apply(&want_from(req));
            Ok(json!({ "ms": t0.elapsed().as_secs_f64() * 1000.0 }))
        }
        "command" => {
            browser.command(command_from(req)?);
            Ok(json!(true))
        }
        "preview" => {
            let photo = browser.preview();
            if let (Some(bytes), Some(path)) = (&photo, s("path")) {
                std::fs::write(path, bytes).map_err(|e| e.to_string())?;
            }
            Ok(json!({ "bytes": photo.as_ref().map(|p| p.len()), "png": photo.as_ref().map(|p| p.starts_with(&[0x89, b'P', b'N', b'G'])) }))
        }
        "clear" => browser.clear_data().map(|_| json!(true)),
        "caps" => Ok(json!(browser.caps())),
        // El núcleo de verdad: se conecta al anfitrión y recibe las órdenes de Mi pantalla.
        "nucleo" => start_core(app, browser).map(|core| json!(core.private_view())),
        "api" => {
            let core = CORE.get().ok_or("primero la orden «nucleo»")?;
            let name = s("name").ok_or("falta name")?;
            tauri::async_runtime::block_on(api::dispatch(core, &name, req.get("args").cloned().unwrap_or(json!({})))).map_err(|e| e.message)
        }
        "vista" => Ok(json!(CORE.get().ok_or("primero la orden «nucleo»")?.private_view())),
        // Para mirar por dentro de las ventanas.
        "js" => {
            let w = app.get_webview_window(&s("label").unwrap_or_else(|| NAV.into())).ok_or("no existe la ventana")?;
            Ok(json!(ask(&w, &s("expr").ok_or("falta expr")?, 4000)))
        }
        // Llamada al guion inyectado con la clave de pruebas.
        "nav" => {
            let w = app.get_webview_window(NAV).ok_or("no existe la ventana")?;
            let expr = format!("window.__aulaNav({},{},{})", json!(KEY), json!(s("method").unwrap_or_else(|| "state".into())), req.get("args").cloned().unwrap_or(json!({})));
            Ok(json!(ask(&w, &expr, 4000)))
        }
        "geom" => Ok(geom(app, &s("label").unwrap_or_else(|| NAV.into()))),
        "events" => Ok(json!(std::mem::take(&mut *EVENTS.lock().unwrap()))),
        "focus" => {
            let w = app.get_webview_window(&s("label").unwrap_or_else(|| MAIN.into())).ok_or("no existe")?;
            w.set_focus().map_err(|e| e.to_string())?;
            Ok(json!(true))
        }
        "destroy" => {
            let w = app.get_webview_window(&s("label").ok_or("falta label")?).ok_or("no existe")?;
            w.destroy().map_err(|e| e.to_string())?;
            Ok(json!(true))
        }
        // Como si el profesor cerrara Mi pantalla con la X.
        "close_main" => {
            let w = app.get_webview_window(MAIN).ok_or("no existe")?;
            w.close().map_err(|e| e.to_string())?;
            Ok(json!(true))
        }
        "quit" => {
            app.exit(0);
            Ok(json!(true))
        }
        other => Err(format!("orden desconocida: {other}")),
    }
}

fn main() {
    let port: u16 = std::env::var("HUMO_CTRL").ok().and_then(|p| p.parse().ok()).unwrap_or(18532);
    // Carpeta con los «materiales» que sirve aula:// en esta prueba.
    let materials = PathBuf::from(std::env::var("HUMO_MATERIALES").unwrap_or_else(|_| ".".into()));
    tauri::Builder::default()
        // El MISMO guardián y la MISMA respuesta que la aplicación (navegador::aula_access /
        // aula_response); aquí los materiales salen de una carpeta en vez del núcleo.
        .register_asynchronous_uri_scheme_protocol("aula", move |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let label = ctx.webview_label().to_string();
            let materials = materials.clone();
            std::thread::spawn(move || {
                let id = request.uri().path().trim_start_matches('/').to_string();
                let range = request.headers().get("range").and_then(|v| v.to_str().ok()).map(String::from);
                let origin = request.headers().get("origin").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
                let access = navegador::aula_access(&label, &origin, aula_core::api::is_private_resource(&id), None);
                ev("aula", &label, json!({ "id": id, "origin": origin, "range": range, "method": request.method().as_str(), "served": access != AulaAccess::Denied }));
                if access == AulaAccess::Denied {
                    return responder.respond(navegador::aula_forbidden());
                }
                let resp = if let (Some(core), true) = (CORE.get(), aula_core::api::is_private_resource(&id)) {
                    // Con el núcleo conectado: el mismo camino que la aplicación.
                    let viewer = if access == AulaAccess::Main { api::Viewer::Main } else { api::Viewer::Audience };
                    api::serve_resource_to(core, viewer, &id, range.as_deref())
                } else if aula_core::api::is_private_resource(&id) {
                    // Sin núcleo: lo mismo que haría él (la foto de lo proyectado, solo para Mi pantalla).
                    match app.try_state::<Arc<TauriBrowser>>().and_then(|b| b.preview()) {
                        Some(body) => aula_core::library::FileResponse { status: 200, content_type: "image/png", headers: vec![("Cache-Control", "no-store".to_string())], body },
                        None => aula_core::library::FileResponse::error(404),
                    }
                } else if id.contains('/') || id.contains("..") {
                    aula_core::library::FileResponse::error(403)
                } else {
                    aula_core::library::serve(&materials.join(&id), &id, range.as_deref())
                };
                responder.respond(navegador::aula_response(&origin, resp));
            });
        })
        .invoke_handler(tauri::generate_handler![key, secreto])
        // Igual que la aplicación (src-tauri/src/lib.rs).
        .on_window_event(|window, event| {
            let app = window.app_handle();
            let label = window.label().to_string();
            match event {
                WindowEvent::Destroyed => ev("destroyed", &label, json!({})),
                WindowEvent::CloseRequested { .. } => ev("close-requested", &label, json!({})),
                WindowEvent::Focused(f) => ev("focused", &label, json!({ "f": f })),
                _ => {}
            }
            match (label.as_str(), event) {
                (AUDIENCE, WindowEvent::Destroyed) => {
                    if let Some(core) = CORE.get() {
                        core.on_audience_closed();
                    }
                }
                (NAV, WindowEvent::Destroyed) => {
                    if let Some(browser) = app.try_state::<Arc<TauriBrowser>>() {
                        browser.window_destroyed();
                    }
                }
                (MAIN, WindowEvent::CloseRequested { .. }) => {
                    if let Some(browser) = app.try_state::<Arc<TauriBrowser>>() {
                        browser.shutdown();
                    }
                    for l in [NAV, AUDIENCE] {
                        if let Some(w) = app.get_webview_window(l) {
                            let _ = w.destroy();
                        }
                    }
                }
                _ => {}
            }
        })
        .setup(move |app| {
            let app = app.handle().clone();
            let browser = TauriBrowser::start(
                app.clone(),
                navegador::Options {
                    // El «sitio externo» de la prueba vive en 127.0.0.1; `localhost` sigue prohibido.
                    allowed: aula_core::browser::allowed_url_for_tests,
                    browser_args: BROWSER_ARGS,
                    data_dir: app.path().app_local_data_dir()?.join("navegador-web"),
                    script_key: Some(KEY.into()),
                },
                // Lo que la aplicación entrega al núcleo (`Core::on_browser_event`): se anota y,
                // si el núcleo ya está conectado, se le entrega igual que en la aplicación.
                Arc::new(|epoch: u64, event: BrowserEvent| {
                    ev("host", NAV, json!({ "epoch": epoch, "event": event }));
                    if let Some(core) = CORE.get() {
                        core.on_browser_event(epoch, event);
                    }
                }),
            );
            app.manage(browser.clone());
            std::thread::spawn(move || {
                let listener = TcpListener::bind(("127.0.0.1", port)).expect("puerto de control");
                for stream in listener.incoming().flatten() {
                    let mut out = stream.try_clone().unwrap();
                    for line in BufReader::new(stream).lines().map_while(Result::ok) {
                        let resp = match serde_json::from_str::<Value>(&line) {
                            Ok(req) => match handle(&app, &browser, &req) {
                                Ok(v) => json!({ "ok": true, "result": v }),
                                Err(e) => json!({ "ok": false, "error": e }),
                            },
                            Err(e) => json!({ "ok": false, "error": e.to_string() }),
                        };
                        let _ = writeln!(out, "{resp}");
                    }
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar la prueba de humo");
}
