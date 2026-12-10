//! Puente de pruebas de Aula Digital.
//!
//! Ejecuta el MISMO núcleo que la aplicación de escritorio y lo expone por HTTP
//! para que la interfaz (compilada con `VITE_PLATFORM=bridge`) funcione en un
//! navegador. Se usa en las pruebas de extremo a extremo (Playwright) y para
//! sacar capturas. No forma parte del instalador.
//!
//! Uso: aula-bridge --port 5199 --data ./tmp-datos --dist ./dist-bridge
//!      [--wifi-simulado 192.168.1.20]   (para grabar la demostración sin WiFi)
//!      [--navegador si|no]              (navegador de la clase simulado; ver `TestBrowser`)
//!
//!      [--carga-inicial CARPETA]        (el manual que «viene con la aplicación»; ver `starter`)
//!
//! Rutas solo para las pruebas: `/test/state`, `/test/monitors`, `/test/update`,
//! `/test/browser` (navegador de la clase simulado) y `/test/starter` (carga inicial).

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use aula_core::classroom::AudienceView;
use aula_core::platform::{
    BrowserCaps, BrowserCommand, BrowserEvent, BrowserFailure, BrowserHost, BrowserWant, EventSink, MemorySecrets, MonitorInfo, VideoCommand,
    WindowHost,
};
use aula_core::update::{AppUpdater, BoxFuture, Progress, UpdateInfo};
use aula_core::{api, Core, PrivateView};
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::broadcast;

#[derive(Clone, Debug)]
struct Event {
    role: &'static str,
    name: &'static str,
    payload: String,
}

struct BridgeHost {
    tx: broadcast::Sender<Event>,
    monitors: Mutex<Vec<MonitorInfo>>,
    audience: Mutex<Option<String>>,
}

impl EventSink for BridgeHost {
    fn private_state(&self, v: &PrivateView) {
        let _ = self.tx.send(Event { role: "main", name: "private-state", payload: serde_json::to_string(v).unwrap() });
    }
    fn audience_view(&self, v: &AudienceView) {
        let _ = self.tx.send(Event { role: "audience", name: "audience-view", payload: serde_json::to_string(v).unwrap() });
    }
}

impl WindowHost for BridgeHost {
    fn monitors(&self) -> Vec<MonitorInfo> {
        self.monitors.lock().unwrap().clone()
    }
    fn open_audience(&self, m: &MonitorInfo) -> Result<(), String> {
        *self.audience.lock().unwrap() = Some(m.id.clone());
        Ok(())
    }
    fn close_audience(&self) {
        *self.audience.lock().unwrap() = None;
    }
    fn is_audience_open(&self) -> bool {
        self.audience.lock().unwrap().is_some()
    }
}

fn monitor(id: &str, name: &str, x: i32, main: bool) -> MonitorInfo {
    MonitorInfo {
        id: id.into(),
        name: name.into(),
        width: 1920,
        height: 1080,
        x,
        y: 0,
        scale: 1.0,
        primary: main,
        is_main_window: main,
        nickname: String::new(),
    }
}

/// Versiones nuevas simuladas: la prueba dice cuál hay (`/test/update`) y la
/// «instalación» solo avanza la descarga y lo anota (`/test/state`).
#[derive(Default)]
struct TestUpdater {
    available: Mutex<Option<UpdateInfo>>,
    installed: Mutex<Option<String>>,
}

impl AppUpdater for TestUpdater {
    fn current_version(&self) -> String {
        env!("CARGO_PKG_VERSION").into()
    }
    fn check(&self) -> BoxFuture<'_, Result<Option<UpdateInfo>, String>> {
        Box::pin(async move {
            let a = self.available.lock().unwrap().clone();
            // «sin-internet»: simula que no hay conexión.
            match a {
                Some(u) if u.version == "sin-internet" => Err("sin conexión".into()),
                other => Ok(other),
            }
        })
    }
    fn install(&self, progress: Progress) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async move {
            let total = 40_000_000u64;
            for step in 1..=8u64 {
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                progress(total * step / 10, Some(total));
            }
            let v = self.available.lock().unwrap().as_ref().map(|u| u.version.clone());
            *self.installed.lock().unwrap() = v;
            progress(total, Some(total));
            Ok(())
        })
    }
}

/// Navegador de la clase simulado: no abre ninguna ventana ni usa Internet.
///
/// Anota lo último que el núcleo quiso (`BrowserWant`), la lista de lugares por
/// los que pasó la ventana y las órdenes que recibió; todo se lee en
/// `/test/state` (campo `browser`). La «foto de lo proyectado» es una imagen
/// fija. Con `/test/browser` la prueba hace de página: avisa lo que pasa en ella
/// (`BrowserEvent`), dice si hay Internet y enciende o apaga el navegador
/// (apagado = un anfitrión sin navegador, como antes de que existiera).
struct TestBrowser {
    on: AtomicBool,
    want: Mutex<Option<BrowserWant>>,
    places: Mutex<Vec<String>>,
    commands: Mutex<Vec<Value>>,
    preflights: Mutex<Vec<String>>,
    /// Lo que responde «¿se llega a esa dirección?» (`None`: sí).
    unreachable: Mutex<Option<BrowserFailure>>,
    cleared: AtomicU32,
    previews: AtomicU32,
}

/// Foto fija de «lo proyectado» (640×360).
const PREVIEW_PNG: &[u8] = include_bytes!("vista-previa.png");
/// Lo anotado no crece sin límite en una sesión larga de pruebas.
const HISTORY: usize = 500;

fn push_capped<T>(list: &Mutex<Vec<T>>, item: T) {
    let mut list = list.lock().unwrap();
    if list.len() >= HISTORY {
        list.remove(0);
    }
    list.push(item);
}

/// Lo pedido, en pocas palabras: «private», «projected@proyector+sonido», «hidden», «ninguna».
fn place_name(want: &BrowserWant) -> String {
    if want.page.is_none() {
        return "ninguna".into();
    }
    let place = serde_json::to_value(want.place).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
    let monitor = want.monitor.as_ref().map(|m| format!("@{}", m.id)).unwrap_or_default();
    format!("{place}{monitor}{}", if want.sound { "+sonido" } else { "" })
}

fn want_json(want: &BrowserWant) -> Value {
    json!({
        "page": want.page.as_ref().map(|p| json!({ "epoch": p.epoch, "nav": p.nav, "url": p.url })),
        "place": want.place,
        "monitor": want.monitor.as_ref().map(|m| m.id.clone()),
        "sound": want.sound,
        "cinema": want.cinema,
        "zoom": want.zoom,
    })
}

fn command_json(cmd: &BrowserCommand) -> Value {
    match cmd {
        BrowserCommand::Back => json!({ "type": "back" }),
        BrowserCommand::Forward => json!({ "type": "forward" }),
        BrowserCommand::Reload => json!({ "type": "reload" }),
        BrowserCommand::ScrollPages(pages) => json!({ "type": "scroll", "pages": pages }),
        BrowserCommand::Wheel { x, y, dy } => json!({ "type": "wheel", "x": x, "y": y, "dy": dy }),
        BrowserCommand::Click { x, y } => json!({ "type": "click", "x": x, "y": y }),
        BrowserCommand::Video(VideoCommand::Play) => json!({ "type": "video", "action": "play" }),
        BrowserCommand::Video(VideoCommand::Pause) => json!({ "type": "video", "action": "pause" }),
        BrowserCommand::Video(VideoCommand::Seek(v)) => json!({ "type": "video", "action": "seek", "value": v }),
        BrowserCommand::Video(VideoCommand::SeekBy(v)) => json!({ "type": "video", "action": "seek_by", "value": v }),
        BrowserCommand::Video(VideoCommand::Volume(v)) => json!({ "type": "video", "action": "volume", "value": v }),
    }
}

impl TestBrowser {
    fn new(on: bool) -> Self {
        TestBrowser {
            on: AtomicBool::new(on),
            want: Mutex::new(None),
            places: Mutex::new(vec![]),
            commands: Mutex::new(vec![]),
            preflights: Mutex::new(vec![]),
            unreachable: Mutex::new(None),
            cleared: AtomicU32::new(0),
            previews: AtomicU32::new(0),
        }
    }

    /// `epoch` de la página abierta, para los avisos que inyecta la prueba.
    fn epoch(&self) -> Option<u64> {
        self.want.lock().unwrap().as_ref().and_then(|w| w.page.as_ref()).map(|p| p.epoch)
    }

    fn state(&self, core: &Core) -> Value {
        json!({
            "on": self.on.load(Ordering::SeqCst),
            "want": self.want.lock().unwrap().as_ref().map(want_json),
            "places": *self.places.lock().unwrap(),
            "commands": *self.commands.lock().unwrap(),
            "preflights": *self.preflights.lock().unwrap(),
            "preflight": *self.unreachable.lock().unwrap(),
            "cleared": self.cleared.load(Ordering::SeqCst),
            "previews": self.previews.load(Ordering::SeqCst),
            "videoStartMs": core.video_start_ms(),
        })
    }

    fn forget(&self) {
        self.places.lock().unwrap().clear();
        self.commands.lock().unwrap().clear();
        self.preflights.lock().unwrap().clear();
        self.cleared.store(0, Ordering::SeqCst);
        self.previews.store(0, Ordering::SeqCst);
    }
}

// Ninguna de estas funciones llama al núcleo: solo anotan (regla de `BrowserHost`).
impl BrowserHost for TestBrowser {
    fn caps(&self) -> Option<BrowserCaps> {
        self.on.load(Ordering::SeqCst).then_some(BrowserCaps { preview: true, real_input: false })
    }
    fn preflight(&self, url: &str) -> BoxFuture<'_, Result<(), BrowserFailure>> {
        push_capped(&self.preflights, url.to_string());
        // Lo que dijo la prueba (`/test/browser`) o, como «sin-internet» en las
        // actualizaciones, lo que dice la propia dirección.
        let answer = match *self.unreachable.lock().unwrap() {
            Some(failure) => Err(failure),
            None if url.contains("sin-internet") => Err(BrowserFailure::Offline),
            None if url.contains("no-existe") => Err(BrowserFailure::NotFound),
            None => Ok(()),
        };
        Box::pin(async move { answer })
    }
    fn apply(&self, want: &BrowserWant) {
        push_capped(&self.places, place_name(want));
        *self.want.lock().unwrap() = Some(want.clone());
    }
    fn command(&self, cmd: BrowserCommand) {
        push_capped(&self.commands, command_json(&cmd));
    }
    fn preview(&self) -> Option<Vec<u8>> {
        self.previews.fetch_add(1, Ordering::SeqCst);
        Some(PREVIEW_PNG.to_vec())
    }
    fn clear_data(&self) -> Result<(), String> {
        self.cleared.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

#[derive(Clone)]
struct AppState {
    core: Core,
    host: Arc<BridgeHost>,
    updater: Arc<TestUpdater>,
    browser: Arc<TestBrowser>,
}

#[derive(Deserialize)]
struct Invoke {
    cmd: String,
    #[serde(default)]
    args: Value,
}

async fn invoke(State(st): State<AppState>, Json(req): Json<Invoke>) -> Response {
    let args = if req.args.is_null() { json!({}) } else { req.args };
    match api::dispatch(&st.core, &req.cmd, args).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(e)).into_response(),
    }
}

async fn invoke_audience(State(st): State<AppState>, Json(req): Json<Invoke>) -> Response {
    let args = if req.args.is_null() { json!({}) } else { req.args };
    match api::dispatch_audience(&st.core, &req.cmd, args) {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::FORBIDDEN, Json(e)).into_response(),
    }
}

#[derive(Deserialize)]
struct RoleQuery {
    role: String,
}

async fn events(ws: WebSocketUpgrade, State(st): State<AppState>, Query(q): Query<RoleQuery>) -> Response {
    let role: &'static str = if q.role == "audience" { "audience" } else { "main" };
    ws.on_upgrade(move |socket| pump(socket, st, role))
}

async fn pump(socket: WebSocket, st: AppState, role: &'static str) {
    let (mut sink, mut stream) = socket.split();
    let mut rx = st.host.tx.subscribe();
    loop {
        tokio::select! {
            ev = rx.recv() => match ev {
                // Igual que en Tauri: cada ventana recibe solo sus eventos.
                Ok(e) if e.role == role => {
                    let msg = format!("{{\"event\":\"{}\",\"payload\":{}}}", e.name, e.payload);
                    if sink.send(Message::Text(msg.into())).await.is_err() { break; }
                }
                Ok(_) => {}
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => break,
            },
            incoming = stream.next() => {
                if !matches!(incoming, Some(Ok(_))) { break; }
            }
        }
    }
}

/// Quién pide un material. En la aplicación lo dice la etiqueta de la ventana;
/// aquí las dos páginas son del mismo sitio y se distinguen por la página desde
/// la que se pide (cabecera `Referer`): la de alumnos es `/audience.html`. Sin
/// esa cabecera, o si viene de otro sitio, se trata como la pantalla de alumnos
/// (nunca recibe lo que es solo para Mi pantalla).
fn viewer(headers: &HeaderMap) -> api::Viewer {
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("");
    let own = format!("http://{}/", header("host"));
    match header("referer").strip_prefix(&own) {
        Some(path) if !path.split(['?', '#']).next().unwrap_or("").starts_with("audience") => api::Viewer::Main,
        _ => api::Viewer::Audience,
    }
}

async fn resource(State(st): State<AppState>, Path(id): Path<String>, headers: HeaderMap) -> Response {
    let range = headers.get("range").and_then(|v| v.to_str().ok()).map(String::from);
    let core = st.core.clone();
    let who = viewer(&headers);
    let r = tokio::task::spawn_blocking(move || api::serve_resource_to(&core, who, &id, range.as_deref())).await.unwrap();
    let mut b = Response::builder().status(r.status).header("Content-Type", r.content_type);
    for (k, v) in r.headers {
        b = b.header(k, v);
    }
    b.body(Body::from(r.body)).unwrap()
}

/// Simula conectar/desconectar monitores (pruebas del proyector).
async fn set_monitors(State(st): State<AppState>, Json(list): Json<Vec<MonitorInfo>>) -> impl IntoResponse {
    *st.host.monitors.lock().unwrap() = list.clone();
    st.core.on_monitors_changed(&list);
    Json(json!({"ok": true}))
}

async fn bridge_state(State(st): State<AppState>) -> impl IntoResponse {
    Json(json!({
        "audienceOpenOn": *st.host.audience.lock().unwrap(),
        "updateInstalled": *st.updater.installed.lock().unwrap(),
        "browser": st.browser.state(&st.core),
    }))
}

/// Maneja el navegador de la clase simulado. Cuerpo JSON, todo opcional y en este orden:
///
/// - `"reset": true`: olvida lo anotado (lugares, órdenes, comprobaciones).
/// - `"on": true|false`: enciende o apaga el navegador (apagado: como un
///   anfitrión sin navegador; la página abierta se cierra).
/// - `"preflight": "offline"|"not_found"|"certificate"|"crashed"|"other"`: desde
///   ahora no se llega a ninguna dirección; `"ok"` o `null`: se llega a todas.
/// - `"videoStartMs": 300`: espera del aviso «El video no arrancó» (8000 de verdad).
/// - `"event": {…}` o `"events": [{…}, …]`: avisos de la página (`BrowserEvent`),
///   por ejemplo `{"type":"status","value":{"title":"…","video":{"t":3,"d":60}}}`,
///   `{"type":"failed","value":"offline"}`, `{"type":"blocked","value":"download"}`,
///   `{"type":"key","value":"blank"}`, `{"type":"preview"}`, `{"type":"closed"}`.
///   Van a la página abierta; con `"epoch": n`, a la que se diga.
///
/// Responde `{"ok": true, "delivered": n, "browser": {…}}` (lo mismo que `/test/state`).
async fn set_browser(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let bad = |message: String| (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": message }))).into_response();
    let Some(fields) = body.as_object() else {
        return bad("se esperaba un objeto JSON".into());
    };
    // Todo se comprueba antes de cambiar nada.
    const KNOWN: [&str; 7] = ["reset", "on", "preflight", "videoStartMs", "event", "events", "epoch"];
    if let Some(unknown) = fields.keys().find(|k| !KNOWN.contains(&k.as_str())) {
        return bad(format!("campo desconocido: {unknown}"));
    }
    let preflight = match fields.get("preflight") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(s)) if s == "ok" => Some(None),
        Some(v) => match serde_json::from_value::<BrowserFailure>(v.clone()) {
            Ok(failure) => Some(Some(failure)),
            Err(_) => return bad(format!("preflight no válido: {v}")),
        },
    };
    let mut events = vec![];
    let listed = match fields.get("events") {
        None => vec![],
        Some(Value::Array(list)) => list.clone(),
        Some(other) => return bad(format!("events debe ser una lista: {other}")),
    };
    for raw in fields.get("event").into_iter().chain(listed.iter()) {
        match serde_json::from_value::<BrowserEvent>(raw.clone()) {
            Ok(event) => events.push(event),
            Err(e) => return bad(format!("aviso no válido ({e}): {raw}")),
        }
    }
    let (on, video_start_ms, epoch) = (fields.get("on"), fields.get("videoStartMs"), fields.get("epoch"));
    if on.is_some_and(|v| !v.is_boolean()) || video_start_ms.is_some_and(|v| !v.is_i64()) || epoch.is_some_and(|v| !v.is_u64()) {
        return bad("on debe ser true o false; videoStartMs y epoch, números enteros".into());
    }

    if fields.get("reset").is_some_and(|v| !v.is_boolean()) {
        return bad("reset debe ser true o false".into());
    }
    if fields.get("reset").and_then(Value::as_bool) == Some(true) {
        st.browser.forget();
    }
    if let Some(on) = on.and_then(Value::as_bool) {
        if st.browser.on.swap(on, Ordering::SeqCst) != on {
            // El núcleo vuelve a preguntar qué sabe hacer el navegador y cierra la página abierta.
            let had_page = st.browser.want.lock().unwrap().take().is_some_and(|w| w.page.is_some());
            if had_page {
                push_capped(&st.browser.places, "ninguna".to_string());
            }
            st.core.set_browser(st.browser.clone());
        }
    }
    if let Some(answer) = preflight {
        *st.browser.unreachable.lock().unwrap() = answer;
    }
    if let Some(ms) = video_start_ms.and_then(Value::as_i64) {
        st.core.set_video_start_ms(ms);
        // Lo que ya estaba esperando se vuelve a calcular con la espera nueva.
        st.core.publish();
    }
    let mut delivered = 0;
    if !events.is_empty() {
        let Some(epoch) = epoch.and_then(Value::as_u64).or_else(|| st.browser.epoch()) else {
            return (StatusCode::CONFLICT, Json(json!({ "ok": false, "error": "no hay ninguna página abierta en el navegador simulado" }))).into_response();
        };
        for event in events {
            st.core.on_browser_event(epoch, event);
            delivered += 1;
        }
    }
    Json(json!({ "ok": true, "delivered": delivered, "browser": st.browser.state(&st.core) })).into_response()
}

/// Simula que hay (o no) una versión nueva publicada.
async fn set_update(State(st): State<AppState>, Json(info): Json<Option<UpdateInfoInput>>) -> impl IntoResponse {
    *st.updater.available.lock().unwrap() = info.map(|i| UpdateInfo { version: i.version, notes: i.notes, date: None });
    *st.updater.installed.lock().unwrap() = None;
    st.core.set_update_progress(None);
    Json(json!({"ok": true}))
}

/// La carpeta de la carga inicial (el manual que «viene con la aplicación»), o `null` para quitarla.
async fn set_starter(State(st): State<AppState>, Json(dir): Json<Option<String>>) -> impl IntoResponse {
    st.core.set_starter_dir(dir.map(PathBuf::from));
    Json(json!({"ok": true}))
}

#[derive(Deserialize)]
struct UpdateInfoInput {
    version: String,
    #[serde(default)]
    notes: String,
}

/// Sin `--navegador`, el navegador de la clase simulado empieza así.
const BROWSER_ON_BY_DEFAULT: bool = true;

fn arg(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

#[tokio::main]
async fn main() {
    let port: u16 = arg("--port").and_then(|p| p.parse().ok()).unwrap_or(5199);
    let data = PathBuf::from(arg("--data").unwrap_or_else(|| "tmp-bridge-data".into()));
    let dist = PathBuf::from(arg("--dist").unwrap_or_else(|| "dist-bridge".into()));
    if let Some(ip) = arg("--wifi-simulado") {
        aula_core::live::simulate_network(&ip);
    }
    let (tx, _) = broadcast::channel(256);
    let host = Arc::new(BridgeHost {
        tx,
        monitors: Mutex::new(vec![
            monitor("portatil", "Pantalla 1 · 1920×1080 (portátil)", 0, true),
            monitor("proyector", "Pantalla 2 · 1920×1080 (proyector)", 1920, false),
        ]),
        audience: Mutex::new(None),
    });
    let core = Core::open(&data, host.clone(), host.clone(), Arc::new(MemorySecrets::default()))
        .unwrap_or_else(|e| panic!("no se pudo abrir el núcleo: {e}"));
    let updater = Arc::new(TestUpdater::default());
    core.set_updater(updater.clone());
    // Sin `--carga-inicial` el puente no trae manual: cada prueba que lo necesita lo pone con `/test/starter`.
    core.set_starter_dir(arg("--carga-inicial").map(PathBuf::from));
    // Navegador de la clase simulado. Empieza encendido o apagado según `--navegador`;
    // cada prueba puede cambiarlo con `/test/browser`.
    let browser_on = arg("--navegador").map(|v| matches!(v.as_str(), "si" | "sí" | "on" | "1" | "true")).unwrap_or(BROWSER_ON_BY_DEFAULT);
    let browser = Arc::new(TestBrowser::new(browser_on));
    core.set_browser(browser.clone());
    let state = AppState { core, host, updater, browser };
    let index = dist.join("index.html");
    let app = Router::new()
        .route("/api/invoke", post(invoke))
        .route("/api/audience", post(invoke_audience))
        .route("/api/events", get(events))
        .route("/resource/{id}", get(resource))
        .route("/test/monitors", post(set_monitors))
        .route("/test/state", get(bridge_state))
        .route("/test/update", post(set_update))
        .route("/test/browser", post(set_browser))
        .route("/test/starter", post(set_starter))
        .fallback_service(tower_http::services::ServeDir::new(&dist).fallback(tower_http::services::ServeFile::new(index)))
        .with_state(state);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr).await.expect("puerto ocupado");
    println!("aula-bridge escuchando en http://{addr} (datos: {})", data.display());
    axum::serve(listener, app).await.unwrap();
}
