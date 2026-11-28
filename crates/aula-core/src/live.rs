//! Preguntas con celular por la red local.
//!
//! Un servidor HTTP + WebSocket (axum) que solo funciona mientras la actividad
//! está activa. Los celulares reciben [`StudentMsg`], que NUNCA incluye la
//! respuesta correcta antes de que el profesor pulse "Revelar".

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};

use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, oneshot};
use ts_rs::TS;

use crate::classroom::{AudiencePhase, LiveActivityPublic, LivePublic};
use crate::models::{Question, QuestionKind};
use crate::util::{clean_text, new_id, now_ms, option_label};

pub const MAX_PARTICIPANTS: usize = 100;
pub const MAX_NAME_CHARS: usize = 24;

// ---------------------------------------------------------------------------
// Mensajes con los celulares
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ClientMsg {
    Join { pin: String, name: String, token: Option<String> },
    Answer { activity: String, option: u32 },
    Ping,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StudentOption {
    pub label: String,
    pub text: String,
}

/// Lo único que un celular puede recibir.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "t", rename_all = "snake_case", rename_all_fields = "camelCase")]
#[ts(export)]
pub enum StudentMsg {
    Joined {
        token: String,
        name: String,
    },
    Error {
        code: String,
        message: String,
    },
    Waiting {
        name: String,
    },
    /// Pregunta abierta o cerrada, sin la respuesta correcta.
    Question {
        activity: String,
        text: String,
        kind: QuestionKind,
        options: Vec<StudentOption>,
        answered: Option<u32>,
        closed: bool,
        seconds_left: Option<u32>,
    },
    /// Solo después de "Revelar": resultado personal.
    Result {
        activity: String,
        text: String,
        your_answer: Option<u32>,
        correct: Option<bool>,
        correct_label: Option<String>,
        correct_text: Option<String>,
        explanation: Option<String>,
        is_poll: bool,
    },
    Bye {
        message: String,
    },
    Pong,
}

// ---------------------------------------------------------------------------
// Estado
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Participant {
    pub id: String,
    pub token: String,
    pub name: String,
    pub connections: u32,
    pub removed: bool,
}

#[derive(Debug, Clone)]
pub struct Activity {
    pub id: String,
    pub question: Question,
    pub phase: AudiencePhase,
    /// participante → índice de opción
    pub answers: HashMap<String, u32>,
    pub ends_at_ms: Option<i64>,
    pub launched_at: i64,
    pub session_id: Option<String>,
    /// Ya se guardaron las respuestas por alumno.
    pub responses_saved: bool,
}

impl Activity {
    pub fn counts(&self) -> Vec<u32> {
        let mut c = vec![0u32; self.question.options.len()];
        for &o in self.answers.values() {
            if let Some(x) = c.get_mut(o as usize) {
                *x += 1;
            }
        }
        c
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct IpCandidate {
    pub ip: String,
    pub interface: String,
}

pub struct LiveRunning {
    pub pin: String,
    pub port: u16,
    pub ip: String,
    pub candidates: Vec<IpCandidate>,
    pub test_mode: bool,
    pub wifi_name: Option<String>,
    pub qr_svg: String,
    pub participants: Vec<Participant>,
    pub activity: Option<Activity>,
    /// Notifica a las conexiones que el estado cambió.
    pub tx: broadcast::Sender<()>,
    pub shutdown: Option<oneshot::Sender<()>>,
    pub started_at: i64,
}

impl LiveRunning {
    pub fn url(&self) -> String {
        format!("http://{}:{}", self.ip, self.port)
    }
    pub fn join_url(&self) -> String {
        format!("{}/?pin={}", self.url(), self.pin)
    }
    pub fn active_participants(&self) -> impl Iterator<Item = &Participant> {
        self.participants.iter().filter(|p| !p.removed)
    }
    pub fn connected_count(&self) -> u32 {
        self.active_participants().filter(|p| p.connections > 0).count() as u32
    }

    pub fn public(&self, current_question_id: Option<&str>) -> LivePublic {
        let participants = self.active_participants().count() as u32;
        let activity = self.activity.as_ref().filter(|a| Some(a.question.id.as_str()) == current_question_id).map(|a| {
            LiveActivityPublic {
                question_id: a.question.id.clone(),
                phase: a.phase,
                counts: a.counts(),
                answered: a.answers.len() as u32,
                participants: participants.max(a.answers.len() as u32),
                ends_at_ms: a.ends_at_ms,
            }
        });
        LivePublic {
            url: self.url(),
            pin: self.pin.clone(),
            qr_svg: self.qr_svg.clone(),
            wifi_name: self.wifi_name.clone(),
            connected: self.connected_count(),
            activity,
        }
    }

    /// Mensaje para un participante según el estado actual.
    pub fn message_for(&self, participant_id: &str) -> StudentMsg {
        let Some(p) = self.participants.iter().find(|p| p.id == participant_id) else {
            return StudentMsg::Bye { message: "La actividad terminó.".into() };
        };
        if p.removed {
            return StudentMsg::Bye { message: "El profesor te quitó de la actividad.".into() };
        }
        let Some(a) = &self.activity else {
            return StudentMsg::Waiting { name: p.name.clone() };
        };
        let your = a.answers.get(&p.id).copied();
        let options: Vec<StudentOption> = a
            .question
            .options
            .iter()
            .enumerate()
            .map(|(i, o)| StudentOption { label: option_label(i), text: o.text.clone() })
            .collect();
        match a.phase {
            AudiencePhase::Revealed => {
                let correct_idx = a.question.correct_index();
                let is_poll = a.question.kind == QuestionKind::Poll;
                StudentMsg::Result {
                    activity: a.id.clone(),
                    text: a.question.text.clone(),
                    your_answer: your,
                    correct: match (correct_idx, your) {
                        (Some(c), Some(y)) => Some(c as u32 == y),
                        _ => None,
                    },
                    correct_label: correct_idx.map(option_label),
                    correct_text: correct_idx.and_then(|c| a.question.options.get(c)).map(|o| o.text.clone()),
                    explanation: if a.question.explanation.is_empty() { None } else { Some(a.question.explanation.clone()) },
                    is_poll,
                }
            }
            phase => StudentMsg::Question {
                activity: a.id.clone(),
                text: a.question.text.clone(),
                kind: a.question.kind,
                options,
                answered: your,
                closed: phase != AudiencePhase::Asking,
                seconds_left: a.ends_at_ms.map(|e| ((e - now_ms()).max(0) / 1000) as u32),
            },
        }
    }
}

#[derive(Default)]
pub struct LiveState {
    pub running: Option<LiveRunning>,
}

// ---------------------------------------------------------------------------
// Vista privada
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ParticipantView {
    pub id: String,
    pub name: String,
    pub connected: bool,
    pub answer: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ActivityView {
    pub id: String,
    pub question_id: String,
    pub question_text: String,
    pub options: Vec<String>,
    pub correct_index: Option<u32>,
    pub phase: AudiencePhase,
    pub counts: Vec<u32>,
    pub answered: u32,
    #[ts(type = "number | null")]
    pub ends_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LivePrivateView {
    pub url: String,
    pub join_url: String,
    pub pin: String,
    pub port: u16,
    pub ip: String,
    pub candidates: Vec<IpCandidate>,
    pub test_mode: bool,
    /// El equipo no está conectado a ninguna red local: los celulares no podrán unirse.
    pub no_network: bool,
    pub qr_svg: String,
    pub wifi_name: Option<String>,
    pub participants: Vec<ParticipantView>,
    pub connected: u32,
    pub activity: Option<ActivityView>,
}

pub fn private_view(r: &LiveRunning) -> LivePrivateView {
    LivePrivateView {
        url: r.url(),
        join_url: r.join_url(),
        pin: r.pin.clone(),
        port: r.port,
        ip: r.ip.clone(),
        candidates: r.candidates.clone(),
        test_mode: r.test_mode,
        no_network: r.candidates.is_empty(),
        qr_svg: r.qr_svg.clone(),
        wifi_name: r.wifi_name.clone(),
        participants: r
            .active_participants()
            .map(|p| ParticipantView {
                id: p.id.clone(),
                name: p.name.clone(),
                connected: p.connections > 0,
                answer: r.activity.as_ref().and_then(|a| a.answers.get(&p.id).copied()),
            })
            .collect(),
        connected: r.connected_count(),
        activity: r.activity.as_ref().map(|a| ActivityView {
            id: a.id.clone(),
            question_id: a.question.id.clone(),
            question_text: a.question.text.clone(),
            options: a.question.options.iter().map(|o| o.text.clone()).collect(),
            correct_index: a.question.correct_index().map(|c| c as u32),
            phase: a.phase,
            counts: a.counts(),
            answered: a.answers.len() as u32,
            ends_at_ms: a.ends_at_ms,
        }),
    }
}

// ---------------------------------------------------------------------------
// Red
// ---------------------------------------------------------------------------

/// Solo se aceptan conexiones de la red local (o del propio equipo).
pub fn is_allowed_peer(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_loopback() || v4.is_link_local(),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return v4.is_private() || v4.is_loopback() || v4.is_link_local();
            }
            let first = v6.segments()[0];
            v6.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
        }
    }
}

fn interface_score(name: &str) -> i32 {
    let n = name.to_lowercase();
    const VIRTUAL: &[&str] = &[
        "vethernet", "virtualbox", "vmware", "vbox", "docker", "br-", "veth", "tailscale", "zerotier", "hyper-v",
        "vpn", "tun", "tap", "wsl", "loopback", "npcap",
    ];
    if VIRTUAL.iter().any(|v| n.contains(v)) {
        return -1;
    }
    if n.contains("wi-fi") || n.contains("wifi") || n.contains("wlan") || n.contains("wireless") || n.starts_with("wl") {
        3
    } else if n.contains("ethernet") || n.starts_with("eth") || n.starts_with("en") {
        2
    } else {
        1
    }
}

/// Red WiFi simulada (solo el puente de pruebas, para grabar la demostración en
/// un equipo sin WiFi). La aplicación de escritorio nunca la usa.
static SIMULATED_NETWORK: std::sync::OnceLock<IpCandidate> = std::sync::OnceLock::new();

pub fn simulate_network(ip: &str) {
    let _ = SIMULATED_NETWORK.set(IpCandidate { ip: ip.to_string(), interface: "Wi-Fi (simulado)".into() });
}

/// Direcciones IPv4 privadas del equipo, la más probable (WiFi) primero.
pub fn ip_candidates() -> Vec<IpCandidate> {
    if let Some(sim) = SIMULATED_NETWORK.get() {
        return vec![sim.clone()];
    }
    let mut list: Vec<(i32, IpCandidate)> = local_ip_address::list_afinet_netifas()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(name, ip)| match ip {
            IpAddr::V4(v4) if v4.is_private() && !v4.is_loopback() => {
                let score = interface_score(&name);
                (score >= 0).then(|| (score, IpCandidate { ip: v4.to_string(), interface: name }))
            }
            _ => None,
        })
        .collect();
    list.sort_by(|a, b| b.0.cmp(&a.0));
    list.into_iter().map(|(_, c)| c).collect()
}

/// Código QR en SVG. Se adapta al tamaño del recuadro que lo contiene: el ancho y
/// el alto fijos (más de 300 px) se reemplazan por 100 % y se conserva el `viewBox`.
pub fn qr_svg(text: &str) -> String {
    match qrcode::QrCode::new(text.as_bytes()) {
        Ok(code) => {
            let svg = code
                .render::<qrcode::render::svg::Color>()
                .min_dimensions(320, 320)
                .quiet_zone(true)
                .dark_color(qrcode::render::svg::Color("#000000"))
                .light_color(qrcode::render::svg::Color("#ffffff"))
                .build();
            match (svg.find(" width=\""), svg.find("viewBox=")) {
                (Some(w), Some(v)) if w < v => format!("{} width=\"100%\" height=\"100%\" {}", &svg[..w], &svg[v..]),
                _ => svg,
            }
        }
        Err(_) => String::new(),
    }
}

pub fn new_pin() -> String {
    let n = u128::from_le_bytes(*uuid::Uuid::new_v4().as_bytes());
    format!("{:04}", (n % 9000) + 1000)
}

/// Normaliza el apodo: sin caracteres de control, máximo 24 caracteres.
pub fn clean_name(name: &str) -> Option<String> {
    let n: String = clean_text(name, MAX_NAME_CHARS).replace(['\n', '\t', '<', '>'], " ");
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    if n.is_empty() {
        None
    } else {
        Some(n)
    }
}

/// Une a un participante (nuevo o que se reconecta con su ficha).
pub fn join(r: &mut LiveRunning, pin: &str, name: &str, token: Option<&str>) -> Result<(String, String, String), StudentMsg> {
    let err = |code: &str, message: &str| StudentMsg::Error { code: code.into(), message: message.into() };
    if let Some(t) = token {
        if let Some(p) = r.participants.iter_mut().find(|p| p.token == t) {
            if p.removed {
                return Err(err("removed", "El profesor te quitó de la actividad."));
            }
            p.connections += 1;
            return Ok((p.id.clone(), p.token.clone(), p.name.clone()));
        }
    }
    if pin.trim() != r.pin {
        return Err(err("bad_pin", "El código no es correcto. Mira el número que aparece en el proyector."));
    }
    let Some(mut name) = clean_name(name) else {
        return Err(err("name", "Escribe tu nombre o un apodo."));
    };
    if r.active_participants().count() >= MAX_PARTICIPANTS {
        return Err(err("full", "La actividad está llena."));
    }
    // Nombres repetidos: "Ana", "Ana 2", ...
    let base = name.clone();
    let mut n = 2;
    while r.active_participants().any(|p| p.name.eq_ignore_ascii_case(&name)) {
        name = format!("{base} {n}");
        n += 1;
    }
    let p = Participant {
        id: new_id()[..8].to_string(),
        token: new_id(),
        name: name.clone(),
        connections: 1,
        removed: false,
    };
    let out = (p.id.clone(), p.token.clone(), name);
    r.participants.push(p);
    Ok(out)
}

/// Registra una respuesta. Una por alumno y pregunta.
pub fn answer(r: &mut LiveRunning, participant_id: &str, activity: &str, option: u32) -> bool {
    let Some(a) = r.activity.as_mut() else { return false };
    if a.id != activity || a.phase != AudiencePhase::Asking {
        return false;
    }
    if let Some(end) = a.ends_at_ms {
        if now_ms() > end {
            return false;
        }
    }
    if option as usize >= a.question.options.len() || a.answers.contains_key(participant_id) {
        return false;
    }
    let valid = r.participants.iter().any(|p| p.id == participant_id && !p.removed);
    if !valid {
        return false;
    }
    a.answers.insert(participant_id.to_string(), option);
    true
}

pub fn disconnect(r: &mut LiveRunning, participant_id: &str) {
    if let Some(p) = r.participants.iter_mut().find(|p| p.id == participant_id) {
        p.connections = p.connections.saturating_sub(1);
    }
}

// ---------------------------------------------------------------------------
// Servidor
// ---------------------------------------------------------------------------

pub mod server {
    use super::*;
    use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
    use axum::extract::{ConnectInfo, Request, State};
    use axum::http::{header, StatusCode};
    use axum::middleware::Next;
    use axum::response::{IntoResponse, Response};
    use axum::routing::get;
    use axum::Router;
    use futures_util::{SinkExt, StreamExt};

    const INDEX_HTML: &str = include_str!("../student-web/index.html");
    const APP_JS: &str = include_str!("../student-web/app.js");
    const APP_CSS: &str = include_str!("../student-web/app.css");

    /// Lo que el servidor necesita del núcleo.
    pub trait LiveHost: Clone + Send + Sync + 'static {
        fn with_live<T>(&self, f: impl FnOnce(&mut LiveRunning) -> T) -> Option<T>;
        /// El estado cambió: actualizar Mi pantalla y el proyector.
        fn changed(&self);
    }

    pub async fn bind(port: u16) -> std::io::Result<(tokio::net::TcpListener, u16)> {
        let mut last_err = None;
        for p in port..port.saturating_add(10) {
            match tokio::net::TcpListener::bind(("0.0.0.0", p)).await {
                Ok(l) => return Ok((l, p)),
                Err(e) => last_err = Some(e),
            }
        }
        Err(last_err.unwrap_or_else(|| std::io::Error::other("sin puerto")))
    }

    pub fn router<H: LiveHost>(host: H) -> Router {
        Router::new()
            .route("/", get(index))
            .route("/app.js", get(|| async { asset(APP_JS, "text/javascript; charset=utf-8") }))
            .route("/app.css", get(|| async { asset(APP_CSS, "text/css; charset=utf-8") }))
            .route("/ws", get(ws_handler::<H>))
            .layer(axum::middleware::from_fn(only_local_network))
            .with_state(host)
    }

    pub async fn serve<H: LiveHost>(listener: tokio::net::TcpListener, host: H, shutdown: oneshot::Receiver<()>) {
        let app = router(host);
        let _ = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
            .with_graceful_shutdown(async {
                let _ = shutdown.await;
            })
            .await;
    }

    async fn only_local_network(ConnectInfo(addr): ConnectInfo<SocketAddr>, req: Request, next: Next) -> Response {
        if !is_allowed_peer(addr.ip()) {
            return (StatusCode::FORBIDDEN, "Solo disponible en la red local del aula.").into_response();
        }
        next.run(req).await
    }

    fn asset(body: &'static str, ct: &'static str) -> Response {
        (
            [
                (header::CONTENT_TYPE, ct),
                (header::CACHE_CONTROL, "no-cache"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            body,
        )
            .into_response()
    }

    async fn index() -> Response {
        (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-cache"),
                (
                    header::CONTENT_SECURITY_POLICY,
                    "default-src 'self'; connect-src 'self' ws: wss:; img-src 'self' data:; style-src 'self'; script-src 'self'; frame-ancestors 'none'",
                ),
                (header::REFERRER_POLICY, "no-referrer"),
            ],
            INDEX_HTML,
        )
            .into_response()
    }

    async fn ws_handler<H: LiveHost>(ws: WebSocketUpgrade, State(host): State<H>) -> Response {
        ws.max_message_size(2048).max_frame_size(2048).on_upgrade(move |socket| client(socket, host))
    }

    async fn send(socket: &mut futures_util::stream::SplitSink<WebSocket, Message>, msg: &StudentMsg) -> bool {
        match serde_json::to_string(msg) {
            Ok(s) => socket.send(Message::Text(s.into())).await.is_ok(),
            Err(_) => false,
        }
    }

    async fn client<H: LiveHost>(socket: WebSocket, host: H) {
        let (mut sink, mut stream) = socket.split();
        let Some(mut rx) = host.with_live(|r| r.tx.subscribe()) else {
            let _ = send(&mut sink, &StudentMsg::Bye { message: "La actividad terminó.".into() }).await;
            return;
        };
        let mut participant: Option<String> = None;
        let mut last_sent: Option<String> = None;
        loop {
            tokio::select! {
                incoming = stream.next() => {
                    let Some(Ok(msg)) = incoming else { break };
                    let text = match msg {
                        Message::Text(t) => t.to_string(),
                        Message::Close(_) => break,
                        _ => continue,
                    };
                    let Ok(cmd) = serde_json::from_str::<ClientMsg>(&text) else { continue };
                    match cmd {
                        ClientMsg::Ping => { let _ = send(&mut sink, &StudentMsg::Pong).await; }
                        ClientMsg::Join { pin, name, token } => {
                            if participant.is_some() { continue; }
                            let res = host.with_live(|r| join(r, &pin, &name, token.as_deref()));
                            match res {
                                Some(Ok((id, token, name))) => {
                                    participant = Some(id);
                                    if !send(&mut sink, &StudentMsg::Joined { token, name }).await { break; }
                                    host.changed();
                                }
                                Some(Err(e)) => { let _ = send(&mut sink, &e).await; }
                                None => break,
                            }
                        }
                        ClientMsg::Answer { activity, option } => {
                            let Some(pid) = participant.clone() else { continue };
                            let ok = host.with_live(|r| answer(r, &pid, &activity, option)).unwrap_or(false);
                            if ok { host.changed(); }
                        }
                    }
                    // Tras cada mensaje, enviar el estado actualizado.
                    if let Some(pid) = &participant {
                        let Some(msg) = host.with_live(|r| r.message_for(pid)) else { break };
                        if !push(&mut sink, &msg, &mut last_sent).await { break; }
                        if matches!(msg, StudentMsg::Bye { .. }) { break; }
                    }
                }
                changed = rx.recv() => {
                    match changed {
                        Ok(()) | Err(broadcast::error::RecvError::Lagged(_)) => {
                            if let Some(pid) = &participant {
                                let Some(msg) = host.with_live(|r| r.message_for(pid)) else {
                                    let _ = send(&mut sink, &StudentMsg::Bye { message: "La actividad terminó.".into() }).await;
                                    break;
                                };
                                if !push(&mut sink, &msg, &mut last_sent).await { break; }
                                if matches!(msg, StudentMsg::Bye { .. }) { break; }
                            }
                        }
                        Err(broadcast::error::RecvError::Closed) => {
                            let _ = send(&mut sink, &StudentMsg::Bye { message: "La actividad terminó.".into() }).await;
                            break;
                        }
                    }
                }
            }
        }
        if let Some(pid) = participant {
            host.with_live(|r| disconnect(r, &pid));
            host.changed();
        }
        let _ = sink.close().await;
    }

    /// Envía solo si el mensaje cambió (evita repetir lo mismo a 40 celulares).
    async fn push(
        sink: &mut futures_util::stream::SplitSink<WebSocket, Message>,
        msg: &StudentMsg,
        last: &mut Option<String>,
    ) -> bool {
        let Ok(s) = serde_json::to_string(msg) else { return false };
        // Los segundos restantes cambian siempre; no cuentan como cambio.
        let key = match msg {
            StudentMsg::Question { activity, answered, closed, .. } => format!("q:{activity}:{answered:?}:{closed}"),
            _ => s.clone(),
        };
        if last.as_deref() == Some(key.as_str()) {
            return true;
        }
        *last = Some(key);
        sink.send(Message::Text(s.into())).await.is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::*;

    fn running() -> LiveRunning {
        let (tx, _) = broadcast::channel(16);
        LiveRunning {
            pin: "1234".into(),
            port: 47800,
            ip: "192.168.1.20".into(),
            candidates: vec![],
            test_mode: false,
            wifi_name: None,
            qr_svg: String::new(),
            participants: vec![],
            activity: None,
            tx,
            shutdown: None,
            started_at: 0,
        }
    }

    fn activity() -> Activity {
        Activity {
            id: "act".into(),
            question: Question {
                id: "q".into(),
                kind: QuestionKind::Single,
                text: "¿Pregunta?".into(),
                explanation: "Porque sí".into(),
                category: String::new(),
                difficulty: String::new(),
                source_note: String::new(),
                status: QuestionStatus::Approved,
                origin: "manual".into(),
                options: ["A1", "B1", "C1"]
                    .iter()
                    .enumerate()
                    .map(|(i, t)| QuestionOption { id: format!("o{i}"), text: t.to_string(), is_correct: i == 2 })
                    .collect(),
                article_ids: vec![],
                updated_at: 0,
            },
            phase: AudiencePhase::Asking,
            answers: HashMap::new(),
            ends_at_ms: None,
            launched_at: 0,
            session_id: None,
            responses_saved: false,
        }
    }

    #[test]
    fn peers_outside_local_network_are_rejected() {
        assert!(is_allowed_peer("192.168.0.10".parse().unwrap()));
        assert!(is_allowed_peer("10.1.2.3".parse().unwrap()));
        assert!(is_allowed_peer("127.0.0.1".parse().unwrap()));
        assert!(is_allowed_peer("fe80::1".parse().unwrap()));
        assert!(!is_allowed_peer("8.8.8.8".parse().unwrap()));
        assert!(!is_allowed_peer("2001:4860::8888".parse().unwrap()));
    }

    #[test]
    fn join_requires_pin_and_dedupes_names() {
        let mut r = running();
        assert!(join(&mut r, "0000", "Ana", None).is_err());
        assert!(join(&mut r, "1234", "   ", None).is_err());
        let (_, token, name) = join(&mut r, "1234", "Ana", None).unwrap();
        assert_eq!(name, "Ana");
        let (_, _, name2) = join(&mut r, "1234", "ana", None).unwrap();
        assert_eq!(name2, "ana 2");
        // Reconexión con ficha: no crea otro participante aunque el código cambie.
        let (_, _, again) = join(&mut r, "9999", "", Some(&token)).unwrap();
        assert_eq!(again, "Ana");
        assert_eq!(r.participants.len(), 2);
        let long = "x".repeat(200);
        let (_, _, n) = join(&mut r, "1234", &format!("<b>{long}"), None).unwrap();
        assert!(n.chars().count() <= MAX_NAME_CHARS && !n.contains('<'));
    }

    #[test]
    fn student_never_sees_correct_answer_before_reveal() {
        let mut r = running();
        let (pid, _, _) = join(&mut r, "1234", "Ana", None).unwrap();
        r.activity = Some(activity());
        for phase in [AudiencePhase::Asking, AudiencePhase::Closed, AudiencePhase::Results] {
            r.activity.as_mut().unwrap().phase = phase;
            let s = serde_json::to_string(&r.message_for(&pid)).unwrap();
            assert!(!s.contains("Porque sí"), "{s}");
            assert!(!s.contains("isCorrect") && !s.contains("correct"), "{s}");
        }
        r.activity.as_mut().unwrap().phase = AudiencePhase::Asking;
        assert!(answer(&mut r, &pid, "act", 1));
        assert!(!answer(&mut r, &pid, "act", 2), "una sola respuesta");
        r.activity.as_mut().unwrap().phase = AudiencePhase::Revealed;
        match r.message_for(&pid) {
            StudentMsg::Result { correct, correct_label, your_answer, .. } => {
                assert_eq!(correct, Some(false));
                assert_eq!(correct_label.as_deref(), Some("C"));
                assert_eq!(your_answer, Some(1));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn answers_rejected_when_closed_or_invalid() {
        let mut r = running();
        let (pid, _, _) = join(&mut r, "1234", "Ana", None).unwrap();
        r.activity = Some(activity());
        assert!(!answer(&mut r, &pid, "otra", 0), "otra actividad");
        assert!(!answer(&mut r, &pid, "act", 9), "opción inexistente");
        assert!(!answer(&mut r, "desconocido", "act", 0), "participante desconocido");
        r.activity.as_mut().unwrap().phase = AudiencePhase::Closed;
        assert!(!answer(&mut r, &pid, "act", 0), "cerrada");
        assert_eq!(r.activity.as_ref().unwrap().counts(), vec![0, 0, 0]);
    }

    #[test]
    fn qr_and_pin() {
        let svg = qr_svg("http://192.168.1.20:47800/?pin=1234");
        assert!(svg.starts_with("<?xml") || svg.contains("<svg"));
        // Ocupa el tamaño de su recuadro (nunca se sale ni tapa el texto) y conserva la proporción.
        assert!(svg.contains(r#"width="100%" height="100%""#) && svg.contains("viewBox="), "{svg:.200}");
        let pin = new_pin();
        assert_eq!(pin.len(), 4);
        assert!(pin.chars().all(|c| c.is_ascii_digit()));
    }
}
