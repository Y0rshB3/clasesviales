//! Puente de pruebas de Aula Digital.
//!
//! Ejecuta el MISMO núcleo que la aplicación de escritorio y lo expone por HTTP
//! para que la interfaz (compilada con `VITE_PLATFORM=bridge`) funcione en un
//! navegador. Se usa en las pruebas de extremo a extremo (Playwright) y para
//! sacar capturas. No forma parte del instalador.
//!
//! Uso: aula-bridge --port 5199 --data ./tmp-datos --dist ./dist-bridge
//!      [--wifi-simulado 192.168.1.20]   (para grabar la demostración sin WiFi)

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use aula_core::classroom::AudienceView;
use aula_core::platform::{EventSink, MemorySecrets, MonitorInfo, WindowHost};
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

#[derive(Clone)]
struct AppState {
    core: Core,
    host: Arc<BridgeHost>,
    updater: Arc<TestUpdater>,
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

async fn resource(State(st): State<AppState>, Path(id): Path<String>, headers: HeaderMap) -> Response {
    let range = headers.get("range").and_then(|v| v.to_str().ok()).map(String::from);
    let core = st.core.clone();
    let r = tokio::task::spawn_blocking(move || api::serve_resource(&core, &id, range.as_deref())).await.unwrap();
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
    Json(json!({ "audienceOpenOn": *st.host.audience.lock().unwrap(), "updateInstalled": *st.updater.installed.lock().unwrap() }))
}

/// Simula que hay (o no) una versión nueva publicada.
async fn set_update(State(st): State<AppState>, Json(info): Json<Option<UpdateInfoInput>>) -> impl IntoResponse {
    *st.updater.available.lock().unwrap() = info.map(|i| UpdateInfo { version: i.version, notes: i.notes, date: None });
    *st.updater.installed.lock().unwrap() = None;
    st.core.set_update_progress(None);
    Json(json!({"ok": true}))
}

#[derive(Deserialize)]
struct UpdateInfoInput {
    version: String,
    #[serde(default)]
    notes: String,
}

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
    let state = AppState { core, host, updater };
    let index = dist.join("index.html");
    let app = Router::new()
        .route("/api/invoke", post(invoke))
        .route("/api/audience", post(invoke_audience))
        .route("/api/events", get(events))
        .route("/resource/{id}", get(resource))
        .route("/test/monitors", post(set_monitors))
        .route("/test/state", get(bridge_state))
        .route("/test/update", post(set_update))
        .fallback_service(tower_http::services::ServeDir::new(&dist).fallback(tower_http::services::ServeFile::new(index)))
        .with_state(state);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr).await.expect("puerto ocupado");
    println!("aula-bridge escuchando en http://{addr} (datos: {})", data.display());
    axum::serve(listener, app).await.unwrap();
}
