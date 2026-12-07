//! Navegador de la clase: UNA ventana real (`navegador`) para las páginas web y los videos de
//! otras plataformas, con tres lugares (diseño §3):
//!
//! - oculta: en ninguna pantalla, sin sonido y en pausa;
//! - «solo para mí»: ventana normal en la pantalla del profesor, sin sonido;
//! - proyectada: pantalla completa y siempre encima sobre el proyector, tapando la ventana
//!   `audience` (que queda debajo con su tarjeta), con sonido.
//!
//! Es siempre la MISMA ventana: al cambiar de lugar la página no se recarga.
//!
//! Un actor en su propio hilo es el único que toca la ventana. `apply` y `command` solo le dejan
//! un mensaje: Tauri advierte que crear una ventana dentro de un comando síncrono o de un
//! manejador de sucesos bloquea la aplicación en Windows, y el núcleo publica el estado desde
//! ambos. El actor nunca llama al núcleo mientras atiende a la ventana: los avisos salen por
//! `notify`, desde este hilo, y el núcleo contesta con otro mensaje.
//!
//! La ventana no tiene ningún permiso de Tauri (ninguna capacidad nombra `navegador`).
//!
//! Este archivo también lo compila la prueba de humo (`tools/humo-navegador`) con `#[path]`:
//! lo que se prueba allí es este mismo código.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use aula_core::platform::{
    BrowserBlocked, BrowserCaps, BrowserCommand, BrowserEvent, BrowserFailure, BrowserHost, BrowserKey, BrowserPage, BrowserPlace, BrowserStatus, BrowserVideo,
    BrowserWant, VideoCommand,
};
use serde_json::{json, Value};
use tauri::webview::{DownloadEvent, NewWindowResponse, PageLoadEvent, PermissionResponse};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

#[path = "navegador_nativo.rs"]
mod nativo;

#[cfg(windows)]
#[path = "navegador_win.rs"]
mod native;

#[cfg(target_os = "linux")]
#[path = "navegador_linux.rs"]
mod native;

/// Otros sistemas (solo para compilar): sin extras nativos; queda lo que hace el guion.
#[cfg(not(any(windows, target_os = "linux")))]
mod native {
    use super::nativo::Sink;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;
    use tauri::WebviewWindow;

    pub const HAS_PREVIEW: bool = false;
    pub fn harden(_: &WebviewWindow, _: Sink, _: Arc<AtomicBool>) -> bool {
        false
    }
    pub fn set_muted(_: &WebviewWindow, _: bool, _: Sink) -> bool {
        false
    }
    pub fn history(_: &WebviewWindow, _: bool) -> bool {
        false
    }
    pub fn capture(_: &WebviewWindow, _: Sink) -> bool {
        false
    }
}

use nativo::{LoadFailure, Native, NativeKey, Sink};

/// Etiqueta de la ventana del navegador de la clase.
pub const NAV: &str = "navegador";
const MAIN: &str = "main";
const AUDIENCE: &str = "audience";

/// El guion que se inyecta en cada documento de la ventana (y en sus marcos).
pub const SCRIPT: &str = include_str!("../js/aula-nav.js");
/// Lo que se cambia por la clave de cada ventana.
const SCRIPT_KEY: &str = "__AULA_NAV_CLAVE__";

const TITLE: &str = "Aula Digital · Página web";
/// Tamaño de la ventana «solo para mí» (puntos lógicos).
const PRIVATE_SIZE: (f64, f64) = (1100.0, 700.0);

/// Cada cuánto se consulta la página.
const POLL: Duration = Duration::from_millis(250);
/// Una consulta sin respuesta se da por perdida después de esto.
const POLL_LOST: Duration = Duration::from_secs(2);
/// Consultas perdidas seguidas (con la ventana a la vista) para decir «la página se cerró sola».
const POLL_STRIKES: u32 = 5;
/// El tiempo de un video que avanza se informa una vez por segundo.
const VIDEO_TICK: Duration = Duration::from_millis(1000);
/// Cada cuánto se toma la foto de lo proyectado.
const PHOTO_EVERY: Duration = Duration::from_millis(400);
const PHOTO_LOST: Duration = Duration::from_secs(5);
/// Sin actividad del profesor dentro de la página proyectada, el teclado vuelve a Mi pantalla.
const FOCUS_BACK: Duration = Duration::from_secs(5);
/// Mientras carga la dirección nueva, el documento anterior no recibe órdenes. Si en este
/// tiempo no aparece otro documento (la dirección solo cambió de ancla), se sigue con el que hay.
const SKIP_OLD: Duration = Duration::from_secs(10);
/// Después de ocultar, tiempo para que el silencio se cumpla antes de la última medida.
const SILENCE_GRACE: Duration = Duration::from_millis(700);
const SILENCE_BLIND: Duration = Duration::from_secs(3);
/// Avisos de «dirección no permitida»: como mucho uno cada tanto (un marco puede insistir).
const BLOCKED_EVERY: Duration = Duration::from_secs(3);

/// Lo que cambia entre la aplicación y la prueba de humo.
pub struct Options {
    /// ¿Se puede abrir esta dirección? En la aplicación, `aula_core::browser::allowed_url`.
    pub allowed: fn(&Url) -> bool,
    /// Argumentos de WebView2: los mismos de las demás ventanas (videos sin un clic previo).
    pub browser_args: &'static str,
    /// Carpeta del perfil propio (cookies, cuentas abiertas, avisos aceptados).
    pub data_dir: PathBuf,
    /// Clave fija para hablar con el guion. SOLO para pruebas; `None`: una al azar por ventana.
    pub script_key: Option<String>,
}

/// Por dónde salen los avisos hacia el núcleo (`Core::on_browser_event`).
pub type Notify = Arc<dyn Fn(u64, BrowserEvent) + Send + Sync + 'static>;

// ---------------------------------------------------------------------------
// Protocolo `aula://`: quién puede leer los materiales (diseño §3.4)
// ---------------------------------------------------------------------------

/// Quién pide un material por `aula://`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AulaAccess {
    /// Mi pantalla.
    Main,
    /// La pantalla de alumnos.
    Audience,
    /// Nadie de la aplicación: se responde 403 sin tocar el núcleo.
    Denied,
}

/// Decide si una petición a `aula://` es de las páginas de la propia aplicación.
///
/// Hacen falta las DOS cosas:
/// - la etiqueta de la ventana: `main` o `audience` (lo que es solo para Mi pantalla, como la
///   foto del navegador, solo `main`). La ventana `navegador` nunca;
/// - el origen: vacío (peticiones sin CORS: `<img>`, `<video>`) o el de la aplicación. Un
///   reproductor de YouTube o Vimeo incrustado en la pantalla de alumnos comparte su etiqueta,
///   pero no su origen.
///
/// `dev_origin`: el origen del servidor de desarrollo (`tauri dev`), si lo hay.
pub fn aula_access(label: &str, origin: &str, private_resource: bool, dev_origin: Option<&str>) -> AulaAccess {
    let own = matches!(origin, "" | "tauri://localhost" | "http://tauri.localhost" | "https://tauri.localhost") || dev_origin.is_some_and(|d| d == origin);
    if !own {
        return AulaAccess::Denied;
    }
    match label {
        MAIN => AulaAccess::Main,
        AUDIENCE if !private_resource => AulaAccess::Audience,
        _ => AulaAccess::Denied,
    }
}

/// Respuesta a quien no es de la aplicación: 403, sin cuerpo y sin permiso de lectura.
pub fn aula_forbidden() -> tauri::http::Response<Vec<u8>> {
    tauri::http::Response::builder().status(403).body(Vec::new()).unwrap_or_default()
}

/// Respuesta con un material. `origin`: el de la petición (ya comprobado con [`aula_access`]).
/// Nunca `Access-Control-Allow-Origin: *`: solo el origen de la aplicación puede LEER la respuesta.
pub fn aula_response(origin: &str, resp: aula_core::library::FileResponse) -> tauri::http::Response<Vec<u8>> {
    let mut b = tauri::http::Response::builder()
        .status(resp.status)
        .header("Content-Type", resp.content_type)
        .header("Access-Control-Expose-Headers", "Content-Range, Accept-Ranges, Content-Length");
    if !origin.is_empty() {
        b = b.header("Access-Control-Allow-Origin", origin).header("Access-Control-Allow-Headers", "Range").header("Vary", "Origin");
    }
    for (k, v) in resp.headers {
        b = b.header(k, v);
    }
    b.body(resp.body).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// El anfitrión
// ---------------------------------------------------------------------------

enum Msg {
    Want(BrowserWant),
    Command(BrowserCommand),
    /// Respuesta de una consulta al guion (llega desde el hilo de la interfaz).
    Polled { serial: u64, round: u64, text: String },
    /// La página principal tiene documento nuevo (`started`) o terminó de cargar.
    Load { serial: u64, started: bool },
    Native { serial: u64, event: Native },
    /// La página quiso abrir otra ventana: se abre en la misma.
    Open { serial: u64, url: Url },
    Blocked { serial: u64, what: BrowserBlocked },
    /// Puede que la ventana ya no exista (la cerró el profesor).
    Check,
    /// Borrar lo que recuerda el navegador de la clase.
    Clear(Sender<Result<(), String>>),
    /// Mi pantalla se cierra: no debe quedar ninguna ventana.
    Shutdown,
}

/// El navegador de la clase de la aplicación de escritorio.
pub struct TauriBrowser {
    tx: Sender<Msg>,
    photo: Arc<Mutex<Option<Vec<u8>>>>,
}

impl TauriBrowser {
    /// Arranca el actor. No crea ninguna ventana todavía.
    pub fn start(app: AppHandle, options: Options, notify: Notify) -> Arc<Self> {
        let (tx, rx) = mpsc::channel();
        let photo = Arc::new(Mutex::new(None));
        let actor = Actor { app, options, notify, tx: tx.clone(), photo: photo.clone(), live: None, serial: 0 };
        let spawned = std::thread::Builder::new().name("aula-navegador".into()).spawn(move || actor.run(rx));
        if let Err(e) = spawned {
            eprintln!("[aula] no se pudo iniciar el navegador de la clase: {e}");
        }
        Arc::new(TauriBrowser { tx, photo })
    }

    /// La ventana `navegador` se destruyó (la aplicación lo sabe por `WindowEvent::Destroyed`).
    /// Si no fue el actor quien la cerró, fue el profesor: se avisa al núcleo.
    pub fn window_destroyed(&self) {
        let _ = self.tx.send(Msg::Check);
    }

    /// Mi pantalla se cierra: se destruye la ventana (si no, el proceso seguiría vivo).
    pub fn shutdown(&self) {
        let _ = self.tx.send(Msg::Shutdown);
    }
}

impl BrowserHost for TauriBrowser {
    fn caps(&self) -> Option<BrowserCaps> {
        Some(BrowserCaps { preview: native::HAS_PREVIEW, real_input: false })
    }

    fn apply(&self, want: &BrowserWant) {
        let _ = self.tx.send(Msg::Want(want.clone()));
    }

    fn command(&self, cmd: BrowserCommand) {
        let _ = self.tx.send(Msg::Command(cmd));
    }

    fn preview(&self) -> Option<Vec<u8>> {
        self.photo.lock().ok()?.clone()
    }

    fn clear_data(&self) -> Result<(), String> {
        let (tx, rx) = mpsc::channel();
        self.tx.send(Msg::Clear(tx)).map_err(|_| "el navegador de la clase no está en marcha".to_string())?;
        rx.recv_timeout(Duration::from_secs(10)).map_err(|_| "el navegador de la clase no contestó".to_string())?
    }
}

/// La ventana que existe ahora y lo que el actor sabe de ella.
struct Live {
    /// Cambia con cada ventana: los avisos de una ventana anterior se descartan.
    serial: u64,
    epoch: u64,
    nav: u64,
    /// Clave para hablar con el guion de esta ventana.
    key: String,
    /// AvPág / RePág pasan de punto ahora (lo lee el manejador nativo de teclas).
    clicker: Arc<AtomicBool>,
    /// Lo último que se colocó: lugar y monitor.
    placed: Option<(BrowserPlace, Option<String>)>,
    placed_at: Instant,
    fullscreen: bool,
    zoom: f64,
    /// Silencio nativo pedido, y si el motor lo aceptó (`None`: todavía no se sabe).
    muted: Option<bool>,
    native_mute: Option<bool>,
    /// Lo que se le dice al guion en cada consulta.
    hold: bool,
    sound: bool,
    cinema: bool,
    /// Orden «Reproducir»: número de la última y si sigue pendiente de cumplirse.
    play_seq: u64,
    play_pending: bool,
    /// «El video terminó» (valor y momento): se lleva de un documento al siguiente.
    end: (bool, f64),
    /// Documento que contestó la última consulta y su dirección.
    doc: Option<String>,
    doc_url: String,
    /// Documento anterior a la navegación pedida: no recibe órdenes.
    skip: Option<(String, Instant)>,
    /// Las respuestas de consultas anteriores a esta no cuentan (son del documento viejo).
    min_round: u64,
    round: u64,
    loading: bool,
    /// Historial real del motor, si lo informa.
    history: Option<(bool, bool)>,
    /// Ya se avisó un fallo de esta navegación.
    failed: bool,
    sent: Option<BrowserStatus>,
    sent_at: Instant,
    poll_at: Instant,
    /// Consulta en curso: desde cuándo.
    asked: Option<Instant>,
    strikes: u32,
    /// Lo que dijo la última respuesta.
    loud: u32,
    idle_ms: Option<f64>,
    editing: bool,
    drained_at: Option<Instant>,
    photo_at: Instant,
    photo_asked: Option<Instant>,
    photo_hash: u64,
    checked_at: Instant,
    /// Desde cuándo se ve que la ventana proyectada tiene el teclado.
    focus_seen: Option<Instant>,
    blocked_at: Option<Instant>,
}

struct Actor {
    app: AppHandle,
    options: Options,
    notify: Notify,
    tx: Sender<Msg>,
    photo: Arc<Mutex<Option<Vec<u8>>>>,
    live: Option<Live>,
    serial: u64,
}

fn now_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}

/// Clave al azar (sin dependencias nuevas: el azar con que Rust protege sus tablas).
fn random_key() -> String {
    let mut out = String::new();
    for i in 0..2u8 {
        let mut h = RandomState::new().build_hasher();
        (now_ms() as u64, i).hash(&mut h);
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

/// ¿Puede la ventana ir a esta dirección? La web pública (lo decide el núcleo) y, además, lo
/// que usan por dentro las propias páginas: marcos en blanco y contenido generado por la página.
/// En Linux este filtro también ve los marcos; en Windows, solo la página principal.
fn passes(allowed: fn(&Url) -> bool, url: &Url) -> bool {
    match url.scheme() {
        "about" => matches!(url.as_str(), "about:blank" | "about:srcdoc"),
        "blob" | "data" => true,
        _ => allowed(url),
    }
}

fn failure(f: LoadFailure) -> BrowserFailure {
    match f {
        LoadFailure::Offline => BrowserFailure::Offline,
        LoadFailure::NotFound => BrowserFailure::NotFound,
        LoadFailure::Certificate => BrowserFailure::Certificate,
        LoadFailure::Other => BrowserFailure::Other,
    }
}

/// Tamaño y lugar (en píxeles del monitor) de la ventana «solo para mí»: arriba a la derecha.
/// Los márgenes van en puntos lógicos, como el tamaño: con la letra de Windows al 125 % o al
/// 150 % siguen siendo los mismos a la vista. Abajo se deja libre la barra inferior de Mi
/// pantalla («Ocultar pantalla», «Mostrar a los alumnos», «Siguiente») y la barra de tareas.
fn private_geometry(monitor: (u32, u32), origin: (i32, i32), scale: f64) -> (u32, u32, i32, i32) {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let (mw, mh) = (f64::from(monitor.0), f64::from(monitor.1));
    let (side, top, bottom) = (40.0 * scale, 40.0 * scale, 132.0 * scale);
    let width = (PRIVATE_SIZE.0 * scale).min(mw - 2.0 * side).max(320.0);
    let height = (PRIVATE_SIZE.1 * scale).min(mh - top - bottom).max(240.0);
    let x = f64::from(origin.0) + (mw - width - side).max(0.0);
    let y = f64::from(origin.1) + top;
    (width as u32, height as u32, x as i32, y as i32)
}

/// La misma dirección salvo el ancla (`#…`): el motor no crea un documento nuevo.
fn only_fragment_differs(a: &str, b: &str) -> bool {
    let base = |s: &str| s.split('#').next().unwrap_or("").to_string();
    a != b && base(a) == base(b)
}

impl Live {
    /// Llamada al guion: `__aulaNav(clave, método, argumentos, documento que no debe contestar)`.
    fn call(&self, method: &str, args: &Value) -> String {
        let skip = self.skip.as_ref().map(|(doc, _)| doc.as_str());
        format!(
            "(function(){{try{{var n=window.__aulaNav;return typeof n==='function'?n({},{},{},{}):null}}catch(e){{return null}}}})()",
            json!(self.key),
            json!(method),
            args,
            json!(skip)
        )
    }

    /// Estado que el guion debe cumplir (se repite en cada consulta: un documento nuevo
    /// empieza retenido y sin sonido).
    fn state(&self) -> Value {
        json!({
            "hold": self.hold,
            "sound": self.sound,
            "cinema": self.cinema,
            "clicker": self.clicker.load(Ordering::Relaxed),
            "play": if self.play_pending { self.play_seq } else { 0 },
            "end": [self.end.0, self.end.1],
        })
    }

    fn place(&self) -> BrowserPlace {
        self.placed.as_ref().map(|p| p.0).unwrap_or(BrowserPlace::Hidden)
    }
}

impl Actor {
    fn run(mut self, rx: Receiver<Msg>) {
        loop {
            // Con ventana, se despierta para la consulta; sin ventana, solo cuando hay un mensaje.
            let wait = match &self.live {
                Some(l) => l.poll_at.saturating_duration_since(Instant::now()).min(POLL),
                None => Duration::from_secs(3600),
            };
            match rx.recv_timeout(wait) {
                Ok(msg) => self.handle(msg),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.tick();
        }
    }

    fn window(&self) -> Option<WebviewWindow> {
        self.app.get_webview_window(NAV)
    }

    fn emit(&self, epoch: u64, event: BrowserEvent) {
        (self.notify)(epoch, event);
    }

    fn sink(&self, serial: u64) -> Sink {
        let tx = self.tx.clone();
        Arc::new(move |event| {
            let _ = tx.send(Msg::Native { serial, event });
        })
    }

    fn set_photo(&self, bytes: Option<Vec<u8>>) {
        if let Ok(mut p) = self.photo.lock() {
            *p = bytes;
        }
    }

    fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Want(want) => self.reconcile(want),
            Msg::Command(cmd) => self.command(cmd),
            Msg::Polled { serial, round, text } => self.polled(serial, round, &text),
            Msg::Load { serial, started } => self.loaded(serial, started),
            Msg::Native { serial, event } => self.native(serial, event),
            Msg::Open { serial, url } => {
                if !passes(self.options.allowed, &url) {
                    self.blocked(serial, BrowserBlocked::Address);
                } else if self.live.as_ref().is_some_and(|l| l.serial == serial) {
                    if let Some(w) = self.window() {
                        let _ = w.navigate(url);
                    }
                }
            }
            Msg::Blocked { serial, what } => self.blocked(serial, what),
            Msg::Check => {}
            Msg::Clear(reply) => {
                let _ = reply.send(self.clear());
            }
            Msg::Shutdown => {
                // El núcleo debe saber que la página ya no existe.
                if let Some(epoch) = self.destroy() {
                    self.emit(epoch, BrowserEvent::Closed);
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Cumplir lo que el núcleo quiere (idempotente)
    // -----------------------------------------------------------------------

    fn reconcile(&mut self, want: BrowserWant) {
        // 1. Sin página: no debe existir ninguna ventana.
        let Some(page) = want.page.clone() else {
            self.destroy();
            return;
        };
        // Otra página (otro `epoch`): ventana nueva, con el historial y el documento limpios.
        if self.live.as_ref().is_some_and(|l| l.epoch != page.epoch) {
            self.destroy();
        }
        // 2. Crear la ventana (oculta) o ir a la dirección nueva.
        if self.live.is_none() {
            if let Err(e) = self.create(&page) {
                eprintln!("[aula] no se pudo abrir el navegador de la clase: {e}");
                self.emit(page.epoch, BrowserEvent::Failed(BrowserFailure::Other));
                return;
            }
        } else if self.live.as_ref().is_some_and(|l| l.nav != page.nav) {
            self.navigate(&page);
        }
        let Some(w) = self.window() else { return };
        // 3 y 4. Lugar, tamaño de letra, sonido y estado del guion.
        if want.place == BrowserPlace::Hidden || (want.place == BrowserPlace::Projected && want.monitor.is_none()) {
            self.hide(&w, &want);
        } else {
            self.show(&w, &want);
        }
    }

    /// Destruye la ventana. Devuelve el `epoch` de la página que tenía.
    fn destroy(&mut self) -> Option<u64> {
        self.set_photo(None);
        let live = self.live.take()?;
        if let Some(w) = self.window() {
            let _ = w.hide();
            native::set_muted(&w, true, Arc::new(|_| {}));
            let _ = w.destroy();
        }
        Some(live.epoch)
    }

    /// Espera a que Tauri termine de retirar la ventana anterior (la etiqueta debe quedar libre).
    fn wait_gone(&self, limit: Duration) -> bool {
        let until = Instant::now() + limit;
        while self.window().is_some() {
            if Instant::now() >= until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        true
    }

    fn create(&mut self, page: &BrowserPage) -> Result<(), String> {
        let url: Url = page.url.parse().map_err(|e| format!("dirección no válida: {e}"))?;
        if !(self.options.allowed)(&url) {
            return Err("dirección no permitida".into());
        }
        if !self.wait_gone(Duration::from_secs(3)) {
            if let Some(old) = self.window() {
                let _ = old.destroy();
            }
            if !self.wait_gone(Duration::from_secs(2)) {
                return Err("la ventana anterior no se cerró".into());
            }
        }
        self.serial += 1;
        let serial = self.serial;
        let key = self.options.script_key.clone().unwrap_or_else(random_key);
        let allowed = self.options.allowed;
        let (tx_nav, tx_new, tx_load, tx_down) = (self.tx.clone(), self.tx.clone(), self.tx.clone(), self.tx.clone());

        let window = WebviewWindowBuilder::new(&self.app, NAV, WebviewUrl::External(url))
            .title(TITLE)
            .inner_size(PRIVATE_SIZE.0, PRIVATE_SIZE.1)
            // Nace oculta y sin foco: nada se ve hasta que el núcleo diga dónde.
            .visible(false)
            .focused(false)
            // Perfil propio: no comparte cookies ni datos con las ventanas de la aplicación.
            .data_directory(self.options.data_dir.clone())
            .additional_browser_args(self.options.browser_args)
            .zoom_hotkeys_enabled(false)
            .initialization_script_for_all_frames(SCRIPT.replace(SCRIPT_KEY, &key))
            // Solo la web pública: nunca la propia aplicación ni este equipo.
            .on_navigation(move |u| {
                let ok = passes(allowed, u);
                if !ok {
                    let _ = tx_nav.send(Msg::Blocked { serial, what: BrowserBlocked::Address });
                }
                ok
            })
            // Una sola vista: nunca se permite otra ventana; la dirección se abre en esta.
            .on_new_window(move |u, _| {
                let _ = tx_new.send(Msg::Open { serial, url: u });
                NewWindowResponse::Deny
            })
            .on_page_load(move |_, payload| {
                let _ = tx_load.send(Msg::Load { serial, started: matches!(payload.event(), PageLoadEvent::Started) });
            })
            // Aula Digital no descarga archivos de Internet.
            .on_download(move |_, event| {
                if matches!(event, DownloadEvent::Requested { .. }) {
                    let _ = tx_down.send(Msg::Blocked { serial, what: BrowserBlocked::Download });
                    return false;
                }
                true
            })
            // Cámara, micrófono, ubicación, avisos: siempre no, sin preguntar en el proyector.
            .on_permission_request(|_, _| PermissionResponse::Deny)
            .build()
            .map_err(|e| e.to_string())?;

        let clicker = Arc::new(AtomicBool::new(false));
        native::harden(&window, self.sink(serial), clicker.clone());
        let now = Instant::now();
        self.live = Some(Live {
            serial,
            epoch: page.epoch,
            nav: page.nav,
            key,
            clicker,
            placed: Some((BrowserPlace::Hidden, None)),
            placed_at: now,
            fullscreen: false,
            zoom: 1.0,
            muted: None,
            native_mute: None,
            hold: true,
            sound: false,
            cinema: false,
            play_seq: 0,
            play_pending: false,
            end: (false, 0.0),
            doc: None,
            doc_url: String::new(),
            skip: None,
            min_round: 0,
            round: 0,
            loading: true,
            history: None,
            failed: false,
            sent: None,
            sent_at: now,
            poll_at: now + POLL,
            asked: None,
            strikes: 0,
            loud: 0,
            idle_ms: None,
            editing: false,
            drained_at: None,
            photo_at: now,
            photo_asked: None,
            photo_hash: 0,
            checked_at: now,
            focus_seen: None,
            blocked_at: None,
        });
        Ok(())
    }

    /// Dirección nueva en la misma ventana.
    fn navigate(&mut self, page: &BrowserPage) {
        let allowed = self.options.allowed;
        let Some(w) = self.window() else { return };
        let Some(live) = self.live.as_mut() else { return };
        live.nav = page.nav;
        // El documento que hay ahora deja de recibir órdenes: las de video son para el que viene.
        // Las respuestas que estén en camino tampoco cuentan.
        live.min_round = live.round + 1;
        live.asked = None;
        live.skip = match live.doc.take() {
            Some(doc) if !only_fragment_differs(&live.doc_url, &page.url) => Some((doc, Instant::now())),
            _ => None,
        };
        live.play_pending = false;
        live.end = (false, now_ms());
        live.failed = false;
        live.sent = None;
        live.loading = true;
        live.loud = 0;
        match page.url.parse::<Url>() {
            Ok(url) if allowed(&url) => {
                let _ = w.navigate(url);
            }
            _ => {
                live.failed = true;
                let epoch = live.epoch;
                self.emit(epoch, BrowserEvent::Failed(BrowserFailure::Other));
            }
        }
    }

    /// Oculta: primero lo nativo e inmediato (quitarla de la pantalla y callarla); después, pausar.
    fn hide(&mut self, w: &WebviewWindow, want: &BrowserWant) {
        let sink = self.live.as_ref().map(|l| self.sink(l.serial));
        let Some(live) = self.live.as_mut() else { return };
        let was_hidden = live.place() == BrowserPlace::Hidden;
        if !was_hidden {
            let _ = w.hide();
        }
        if live.muted != Some(true) {
            live.muted = Some(true);
            live.native_mute = None;
            if let Some(sink) = sink {
                native::set_muted(w, true, sink);
            }
        }
        live.hold = true;
        live.sound = false;
        live.cinema = want.cinema;
        live.clicker.store(false, Ordering::Relaxed);
        live.photo_hash = 0;
        if !was_hidden {
            let _ = w.set_always_on_top(false);
            live.placed = Some((BrowserPlace::Hidden, None));
            live.placed_at = Instant::now();
            live.fullscreen = false;
        }
        self.set_zoom(w, want.zoom);
        self.set_photo(None);
        self.poll_now(w);
    }

    /// «Solo para mí» o proyectada.
    fn show(&mut self, w: &WebviewWindow, want: &BrowserWant) {
        let target = (want.place, want.monitor.as_ref().map(|m| format!("{}@{},{}:{}", m.id, m.x, m.y, m.is_main_window)));
        if self.live.as_ref().is_some_and(|l| l.placed.as_ref() != Some(&target)) {
            let mut fullscreen = false;
            match (&want.place, &want.monitor) {
                (BrowserPlace::Projected, Some(m)) => {
                    let _ = w.set_fullscreen(false);
                    if m.is_main_window {
                        // Modo prueba (una sola pantalla): ventana normal, justo encima de la de alumnos.
                        match self.app.get_webview_window(AUDIENCE).and_then(|a| Some((a.outer_position().ok()?, a.inner_size().ok()?))) {
                            Some((pos, size)) => {
                                let _ = w.set_size(size);
                                let _ = w.set_position(pos);
                            }
                            None => {
                                let _ = w.set_position(PhysicalPosition::new(m.x + 40, m.y + 40));
                            }
                        }
                    } else {
                        let _ = w.set_position(PhysicalPosition::new(m.x + 40, m.y + 40));
                        let _ = w.set_fullscreen(true);
                        fullscreen = true;
                    }
                    let _ = w.set_always_on_top(true);
                    let _ = w.show();
                    // El foco vuelve a Mi pantalla: el teclado y el presentador siguen funcionando.
                    if let Some(main) = self.app.get_webview_window(MAIN) {
                        let _ = main.set_focus();
                    }
                }
                _ => {
                    // Siempre encima también en la pantalla del profesor: no se pierde detrás de Mi pantalla.
                    let _ = w.set_always_on_top(true);
                    let _ = w.set_fullscreen(false);
                    let (size, pos) = self.private_rect();
                    let _ = w.set_size(size);
                    let _ = w.set_position(pos);
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            if let Some(live) = self.live.as_mut() {
                live.placed = Some(target);
                live.placed_at = Instant::now();
                live.fullscreen = fullscreen;
                live.strikes = 0;
                live.focus_seen = None;
            }
        }
        self.set_zoom(w, want.zoom);
        let sink = self.live.as_ref().map(|l| self.sink(l.serial));
        let Some(live) = self.live.as_mut() else { return };
        let muted = !want.sound;
        if live.muted != Some(muted) {
            live.muted = Some(muted);
            live.native_mute = None;
            if let Some(sink) = sink {
                native::set_muted(w, muted, sink);
            }
        }
        live.hold = false;
        live.sound = want.sound;
        live.cinema = want.cinema;
        // AvPág / RePág pasan de punto solo cuando los alumnos ven la página.
        live.clicker.store(want.sound, Ordering::Relaxed);
        if want.place != BrowserPlace::Projected {
            // Solo hay foto de lo que los alumnos están viendo.
            live.photo_hash = 0;
            self.set_photo(None);
        }
        self.poll_now(w);
    }

    fn set_zoom(&mut self, w: &WebviewWindow, zoom: f64) {
        let Some(live) = self.live.as_mut() else { return };
        if zoom.is_finite() && zoom > 0.0 && (live.zoom - zoom).abs() > 1e-6 {
            live.zoom = zoom;
            let _ = w.set_zoom(zoom);
        }
    }

    /// Arriba a la derecha del monitor donde está Mi pantalla.
    fn private_rect(&self) -> (PhysicalSize<u32>, PhysicalPosition<i32>) {
        let monitor = self.app.get_webview_window(MAIN).and_then(|m| m.current_monitor().ok().flatten()).or_else(|| self.app.primary_monitor().ok().flatten());
        let (width, height, x, y) = match monitor {
            Some(m) => private_geometry((m.size().width, m.size().height), (m.position().x, m.position().y), m.scale_factor()),
            None => (PRIVATE_SIZE.0 as u32, PRIVATE_SIZE.1 as u32, 40, 40),
        };
        (PhysicalSize::new(width, height), PhysicalPosition::new(x, y))
    }

    // -----------------------------------------------------------------------
    // Órdenes del profesor
    // -----------------------------------------------------------------------

    fn command(&mut self, cmd: BrowserCommand) {
        let Some(w) = self.window() else { return };
        let Some(live) = self.live.as_mut() else { return };
        let eval = |live: &Live, method: &str, args: Value| {
            let _ = w.eval(live.call(method, &args));
        };
        match cmd {
            BrowserCommand::Back => {
                if !native::history(&w, true) {
                    eval(live, "back", json!({}));
                }
            }
            BrowserCommand::Forward => {
                if !native::history(&w, false) {
                    eval(live, "forward", json!({}));
                }
            }
            BrowserCommand::Reload => {
                live.loading = true;
                let _ = w.reload();
            }
            BrowserCommand::ScrollPages(pages) => eval(live, "scroll", json!({ "v": pages })),
            BrowserCommand::Wheel { x, y, dy } => eval(live, "wheel", json!({ "x": x, "y": y, "v": dy })),
            BrowserCommand::Click { x, y } => eval(live, "click", json!({ "x": x, "y": y })),
            BrowserCommand::Video(VideoCommand::Play) => {
                // Se guarda la intención: si el documento todavía no existe (la orden puede llegar
                // justo después de pedir la página) o el video aparece más tarde, se cumple entonces.
                live.play_seq += 1;
                live.play_pending = true;
                live.end = (false, now_ms());
            }
            BrowserCommand::Video(VideoCommand::Pause) => {
                live.play_pending = false;
                eval(live, "video", json!({ "a": "pause" }));
            }
            BrowserCommand::Video(VideoCommand::Seek(t)) => eval(live, "video", json!({ "a": "seek", "v": t })),
            BrowserCommand::Video(VideoCommand::SeekBy(dt)) => eval(live, "video", json!({ "a": "seek_by", "v": dt })),
            BrowserCommand::Video(VideoCommand::Volume(v)) => eval(live, "video", json!({ "a": "volume", "v": v })),
        }
        // Para ver pronto el efecto en Mi pantalla.
        self.poll_now(&w);
    }

    // -----------------------------------------------------------------------
    // Consulta a la página
    // -----------------------------------------------------------------------

    /// Manda el estado al guion y lee el de la página. La respuesta llega como `Msg::Polled`.
    fn poll_now(&mut self, w: &WebviewWindow) {
        let tx = self.tx.clone();
        let Some(live) = self.live.as_mut() else { return };
        live.round += 1;
        let (serial, round) = (live.serial, live.round);
        let js = live.call("poll", &live.state());
        live.poll_at = Instant::now() + POLL;
        if live.asked.is_none() {
            live.asked = Some(Instant::now());
        }
        let _ = w.eval_with_callback(js, move |text| {
            let _ = tx.send(Msg::Polled { serial, round, text });
        });
    }

    fn polled(&mut self, serial: u64, round: u64, text: &str) {
        let Some(live) = self.live.as_mut().filter(|l| l.serial == serial) else { return };
        live.asked = None;
        live.strikes = 0;
        if round < live.min_round {
            return;
        }
        // El valor llega como texto JSON dentro de un texto JSON. Sin guion (página interna del
        // motor) llega `null`.
        let Some(st) = serde_json::from_str::<Option<String>>(text).ok().flatten().and_then(|s| serde_json::from_str::<Value>(&s).ok()) else { return };
        if st["old"].as_bool() == Some(true) || st.get("exc").is_some() {
            return;
        }
        let Some(doc) = st["doc"].as_str() else { return };
        let url = st["url"].as_str().unwrap_or("");
        // Páginas internas del motor: el documento en blanco inicial o una página de error.
        if url.starts_with("chrome-error:") {
            let epoch = live.epoch;
            if !live.failed {
                live.failed = true;
                self.emit(epoch, BrowserEvent::Failed(BrowserFailure::Other));
            }
            return;
        }
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return;
        }
        live.skip = None;
        live.doc = Some(doc.to_string());
        live.doc_url = url.to_string();
        live.drained_at = Some(Instant::now());
        live.loud = st["loud"].as_u64().unwrap_or(0) as u32;
        live.idle_ms = st["idle"].as_f64();
        live.editing = st["editing"].as_bool().unwrap_or(false);
        if live.play_pending && st["played"].as_u64().unwrap_or(0) >= live.play_seq {
            live.play_pending = false;
        }
        if let (Some(on), Some(at)) = (st["end"][0].as_bool(), st["end"][1].as_f64()) {
            if at > live.end.1 {
                live.end = (on, at);
            }
        }
        let epoch = live.epoch;
        let mut events: Vec<BrowserEvent> = Vec::new();
        for key in st["keys"].as_array().into_iter().flatten() {
            match key.as_str() {
                Some("blank") => events.push(BrowserEvent::Key(BrowserKey::Blank)),
                Some("next") => events.push(BrowserEvent::Key(BrowserKey::Next)),
                Some("prev") => events.push(BrowserEvent::Key(BrowserKey::Prev)),
                _ => {}
            }
        }
        let v = &st["video"];
        // «Terminó»: lo dice el elemento de video o, si la página ya lo rebobinó para seguir
        // sola, la marca del guion (que es la que impide que arranque nada más).
        let held_at_end = st["end"][0].as_bool() == Some(true);
        let video = v.is_object().then(|| {
            let paused = v["paused"].as_bool().unwrap_or(true);
            BrowserVideo {
                t: v["t"].as_f64().filter(|t| t.is_finite()).unwrap_or(0.0).max(0.0),
                d: v["d"].as_f64().filter(|d| d.is_finite() && *d > 0.0),
                paused,
                muted: v["muted"].as_bool().unwrap_or(false),
                vol: v["vol"].as_f64().filter(|x| x.is_finite()).unwrap_or(1.0).clamp(0.0, 1.0),
                ended: v["ended"].as_bool().unwrap_or(false) || (held_at_end && paused),
            }
        });
        let (back, forward) = live.history.unwrap_or((st["canBack"].as_bool().unwrap_or(false), st["canForward"].as_bool().unwrap_or(false)));
        let status = BrowserStatus {
            url: url.to_string(),
            title: st["title"].as_str().unwrap_or("").to_string(),
            loading: live.loading || st["ready"].as_str() == Some("loading"),
            can_back: back,
            can_forward: forward,
            editing: live.editing,
            video,
        };
        // Los cambios se avisan enseguida; el tiempo de un video que avanza, una vez por segundo.
        let changed = match &live.sent {
            None => true,
            Some(before) => {
                let mut same_time = status.clone();
                if let (Some(a), Some(b)) = (same_time.video.as_mut(), before.video.as_ref()) {
                    if (a.t - b.t).abs() < 1.5 {
                        a.t = b.t;
                    }
                }
                same_time != *before || (status != *before && live.sent_at.elapsed() >= VIDEO_TICK)
            }
        };
        if changed {
            live.sent = Some(status.clone());
            live.sent_at = Instant::now();
            events.push(BrowserEvent::Status(status));
        }
        for event in events {
            self.emit(epoch, event);
        }
    }

    fn loaded(&mut self, serial: u64, started: bool) {
        let Some(w) = self.window() else { return };
        let Some(live) = self.live.as_mut().filter(|l| l.serial == serial) else { return };
        live.loading = started;
        if !started {
            // Al terminar de cargar se repite el tamaño de letra (por si el motor lo olvidó).
            let _ = w.set_zoom(live.zoom);
        }
        self.poll_now(&w);
    }

    fn native(&mut self, serial: u64, event: Native) {
        let Some(live) = self.live.as_mut().filter(|l| l.serial == serial) else { return };
        let epoch = live.epoch;
        match event {
            Native::LoadFailed(f) => {
                if !live.failed {
                    live.failed = true;
                    live.loading = false;
                    self.emit(epoch, BrowserEvent::Failed(failure(f)));
                }
            }
            Native::Key(key) => self.emit(epoch, BrowserEvent::Key(if key == NativeKey::Next { BrowserKey::Next } else { BrowserKey::Prev })),
            Native::DownloadRefused => self.blocked(serial, BrowserBlocked::Download),
            Native::Crashed => {
                if !live.failed {
                    live.failed = true;
                    self.emit(epoch, BrowserEvent::Failed(BrowserFailure::Crashed));
                }
            }
            Native::History { back, forward } => {
                if live.history != Some((back, forward)) {
                    live.history = Some((back, forward));
                    live.poll_at = Instant::now();
                }
            }
            Native::Muted { muted, done } => {
                if live.muted == Some(muted) {
                    live.native_mute = Some(done);
                }
            }
            Native::Photo(bytes) => {
                live.photo_asked = None;
                // Solo existe foto de lo que los alumnos ya están viendo.
                if live.place() != BrowserPlace::Projected {
                    return;
                }
                let Some(bytes) = bytes.filter(|b| !b.is_empty()) else { return };
                let mut h = std::collections::hash_map::DefaultHasher::new();
                bytes.hash(&mut h);
                let hash = h.finish();
                if hash != live.photo_hash {
                    live.photo_hash = hash;
                    self.set_photo(Some(bytes));
                    self.emit(epoch, BrowserEvent::Preview);
                }
            }
        }
    }

    fn blocked(&mut self, serial: u64, what: BrowserBlocked) {
        let Some(live) = self.live.as_mut().filter(|l| l.serial == serial) else { return };
        if what == BrowserBlocked::Address {
            if live.blocked_at.is_some_and(|t| t.elapsed() < BLOCKED_EVERY) {
                return;
            }
            live.blocked_at = Some(Instant::now());
        }
        let epoch = live.epoch;
        self.emit(epoch, BrowserEvent::Blocked(what));
    }

    // -----------------------------------------------------------------------
    // Lo que se revisa en cada vuelta
    // -----------------------------------------------------------------------

    fn tick(&mut self) {
        if self.live.is_none() {
            return;
        }
        // La ventana ya no existe y no la cerró el actor: la cerró el profesor (X, Alt+F4).
        let Some(w) = self.window() else {
            if let Some(live) = self.live.take() {
                self.set_photo(None);
                self.emit(live.epoch, BrowserEvent::Closed);
            }
            return;
        };
        let now = Instant::now();
        let sink = self.live.as_ref().map(|l| self.sink(l.serial));
        let Some(live) = self.live.as_mut() else { return };
        let epoch = live.epoch;
        let place = live.place();

        // La dirección nueva no produjo un documento nuevo: se sigue con el que hay.
        if live.skip.as_ref().is_some_and(|(_, since)| since.elapsed() >= SKIP_OLD) {
            live.skip = None;
        }

        // Última defensa del silencio (riesgo 3 del diseño): la ventana está oculta, el motor no
        // confirmó el silencio nativo y la página sigue sonando, o ni siquiera contesta. Se
        // destruye: se pierde la página, pero se garantiza el silencio.
        if place == BrowserPlace::Hidden && live.native_mute != Some(true) && live.doc.is_some() && !live.failed {
            let hidden_for = live.placed_at.elapsed();
            let fresh = live.drained_at.is_some_and(|t| t > live.placed_at + SILENCE_GRACE / 2);
            let still_loud = hidden_for >= SILENCE_GRACE && fresh && live.loud > 0;
            let blind = hidden_for >= SILENCE_BLIND && live.drained_at.is_some_and(|t| t < live.placed_at) && live.native_mute == Some(false);
            if still_loud || blind {
                eprintln!("[aula] la página oculta seguía sonando: se cierra el navegador de la clase");
                self.destroy();
                self.emit(epoch, BrowserEvent::Failed(BrowserFailure::Crashed));
                return;
            }
        }

        // Consulta periódica. Una sola en curso: si la interfaz está ocupada no se amontonan.
        if now >= live.poll_at {
            match live.asked {
                Some(since) if since.elapsed() < POLL_LOST => live.poll_at = now + POLL,
                Some(_) => {
                    live.asked = None;
                    // Sin respuesta con la ventana a la vista: tras varias seguidas, la página se cayó.
                    // (Oculta no se cuenta: un motor puede dormir las páginas que no se ven.)
                    if place != BrowserPlace::Hidden && !live.failed {
                        live.strikes += 1;
                        if live.strikes >= POLL_STRIKES {
                            live.failed = true;
                            self.emit(epoch, BrowserEvent::Failed(BrowserFailure::Crashed));
                            return;
                        }
                    }
                    self.poll_now(&w);
                }
                None => self.poll_now(&w),
            }
        }
        let Some(live) = self.live.as_mut() else { return };

        if place != BrowserPlace::Projected {
            return;
        }

        // Foto de lo proyectado para Mi pantalla.
        if native::HAS_PREVIEW && now.duration_since(live.photo_at) >= PHOTO_EVERY && live.photo_asked.is_none_or(|t| t.elapsed() >= PHOTO_LOST) {
            live.photo_at = now;
            live.photo_asked = sink.and_then(|sink| native::capture(&w, sink).then_some(now));
        }

        if now.duration_since(live.checked_at) >= Duration::from_secs(1) && live.placed_at.elapsed() >= Duration::from_secs(1) {
            live.checked_at = now;
            // Una página que sale de SU pantalla completa puede sacar la ventana de la suya.
            if live.fullscreen && w.is_fullscreen().ok() == Some(false) {
                let _ = w.set_fullscreen(true);
            }
            // El profesor hizo clic en la página proyectada y la dejó: el teclado vuelve a Mi
            // pantalla, para que el presentador y la tecla B sigan funcionando. Solo cuando la
            // ventana lleva un rato con el teclado Y la página, en una respuesta posterior a eso,
            // dice que nadie la toca ni escribe en ella (un clic recién hecho no cuenta como quietud).
            if w.is_focused().ok() != Some(true) {
                live.focus_seen = None;
            } else {
                let since = *live.focus_seen.get_or_insert(now);
                let fresh = live.drained_at.is_some_and(|t| t > since);
                let idle = live.idle_ms.is_none_or(|ms| ms >= FOCUS_BACK.as_millis() as f64);
                if since.elapsed() >= FOCUS_BACK && fresh && idle && !live.editing {
                    live.focus_seen = None;
                    if let Some(main) = self.app.get_webview_window(MAIN) {
                        let _ = main.set_focus();
                    }
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // «Borrar lo que recuerda el navegador de la clase»
    // -----------------------------------------------------------------------

    fn clear(&mut self) -> Result<(), String> {
        // El núcleo no lo permite durante una clase: no debería haber ventana.
        self.destroy();
        if !self.wait_gone(Duration::from_secs(3)) {
            return Err("la ventana del navegador de la clase sigue abierta".into());
        }
        // El motor guarda datos en la carpeta y también en memoria: se le pide a él que los borre,
        // con una ventana en blanco que nunca se muestra.
        let blank: Url = "about:blank".parse().map_err(|_| "dirección en blanco".to_string())?;
        let window = WebviewWindowBuilder::new(&self.app, NAV, WebviewUrl::External(blank))
            .title(TITLE)
            .visible(false)
            .focused(false)
            .data_directory(self.options.data_dir.clone())
            .additional_browser_args(self.options.browser_args)
            .build()
            .map_err(|e| e.to_string())?;
        let cleared = window.clear_all_browsing_data().map_err(|e| e.to_string());
        // El borrado termina poco después de pedirlo; Tauri no avisa cuándo.
        std::thread::sleep(Duration::from_millis(1200));
        let _ = window.destroy();
        self.wait_gone(Duration::from_secs(3));
        cleared
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: [&str; 3] = ["tauri://localhost", "http://tauri.localhost", "https://tauri.localhost"];

    #[test]
    fn aula_solo_para_las_paginas_de_la_aplicacion() {
        // Mi pantalla y la pantalla de alumnos, desde el origen de la aplicación o sin CORS (<img>, <video>).
        for origin in APP.iter().copied().chain([""]) {
            assert_eq!(aula_access(MAIN, origin, false, None), AulaAccess::Main, "{origin}");
            assert_eq!(aula_access(AUDIENCE, origin, false, None), AulaAccess::Audience, "{origin}");
        }
    }

    #[test]
    fn aula_la_foto_del_navegador_solo_para_mi_pantalla() {
        for origin in APP.iter().copied().chain([""]) {
            assert_eq!(aula_access(MAIN, origin, true, None), AulaAccess::Main, "{origin}");
            assert_eq!(aula_access(AUDIENCE, origin, true, None), AulaAccess::Denied, "{origin}");
            assert_eq!(aula_access(NAV, origin, true, None), AulaAccess::Denied, "{origin}");
        }
    }

    #[test]
    fn aula_nunca_para_la_ventana_del_navegador_ni_para_otras() {
        for label in [NAV, "otra", ""] {
            for origin in APP.iter().copied().chain(["", "https://www.facebook.com"]) {
                assert_eq!(aula_access(label, origin, false, None), AulaAccess::Denied, "{label} {origin}");
            }
        }
    }

    #[test]
    fn aula_un_marco_de_terceros_comparte_etiqueta_pero_no_origen() {
        // Un reproductor incrustado en la pantalla de alumnos (o en Mi pantalla durante un ensayo).
        for origin in ["https://www.youtube-nocookie.com", "https://player.vimeo.com", "http://127.0.0.1:18531", "null", "http://aula.localhost", "tauri://localhost.evil.com", "http://tauri.localhost:8080"] {
            assert_eq!(aula_access(AUDIENCE, origin, false, None), AulaAccess::Denied, "{origin}");
            assert_eq!(aula_access(MAIN, origin, false, None), AulaAccess::Denied, "{origin}");
        }
    }

    #[test]
    fn aula_el_servidor_de_desarrollo_solo_si_se_indica() {
        let dev = "http://localhost:1420";
        assert_eq!(aula_access(MAIN, dev, false, None), AulaAccess::Denied);
        assert_eq!(aula_access(MAIN, dev, false, Some(dev)), AulaAccess::Main);
        assert_eq!(aula_access(AUDIENCE, dev, true, Some(dev)), AulaAccess::Denied);
        assert_eq!(aula_access(NAV, dev, false, Some(dev)), AulaAccess::Denied);
    }

    #[test]
    fn aula_respuesta_con_el_origen_exacto_y_nunca_con_asterisco() {
        let file = || aula_core::library::FileResponse { status: 206, content_type: "application/pdf", headers: vec![("Content-Range", "bytes 0-9/100".to_string())], body: vec![1; 10] };
        let r = aula_response("http://tauri.localhost", file());
        assert_eq!(r.status(), 206);
        assert_eq!(r.headers()["access-control-allow-origin"], "http://tauri.localhost");
        assert_eq!(r.headers()["vary"], "Origin");
        assert_eq!(r.headers()["content-range"], "bytes 0-9/100");
        assert!(r.headers()["access-control-expose-headers"].to_str().unwrap().contains("Content-Range"));
        // Sin CORS (<img>, <video>) no se da permiso de lectura a nadie.
        let r = aula_response("", file());
        assert!(r.headers().get("access-control-allow-origin").is_none());
        assert_eq!(r.body().len(), 10);
        let r = aula_forbidden();
        assert_eq!(r.status(), 403);
        assert!(r.headers().get("access-control-allow-origin").is_none());
        assert!(r.body().is_empty());
    }

    #[test]
    fn la_ventana_solo_va_a_la_web_publica_y_a_lo_que_usan_las_paginas_por_dentro() {
        let allowed = aula_core::browser::allowed_url;
        let ok = |u: &str| passes(allowed, &u.parse::<Url>().unwrap());
        for u in ["https://www.runt.gov.co/consulta", "http://ejemplo.org/", "about:blank", "about:srcdoc", "blob:https://ejemplo.org/1b2c", "data:text/html,hola"] {
            assert!(ok(u), "{u}");
        }
        // La propia aplicación, este equipo y lo que abre otros programas: nunca.
        for u in [
            "tauri://localhost/index.html",
            "http://tauri.localhost/index.html",
            "https://tauri.localhost/",
            "http://aula.localhost/abc",
            "aula://localhost/abc",
            "http://localhost:1420/",
            "http://127.0.0.1:8080/",
            "file:///C:/Users/profe/notas.txt",
            "mailto:alguien@ejemplo.org",
            "tel:+573001234567",
            "about:config",
            "javascript:alert(1)",
            "ms-windows-store://pdp/?productid=X",
        ] {
            assert!(!ok(u), "{u}");
        }
    }

    #[test]
    fn la_ventana_solo_para_mi_cabe_y_deja_libre_la_barra_inferior() {
        // Pantalla grande, letra normal: 1100×700 arriba a la derecha, a 40 del borde.
        assert_eq!(private_geometry((1920, 1080), (0, 0), 1.0), (1100, 700, 780, 40));
        // Portátil de 1366×768: se acorta para no tapar la barra inferior de Mi pantalla.
        assert_eq!(private_geometry((1366, 768), (0, 0), 1.0), (1100, 596, 226, 40));
        // Letra al 150 % (1920×1080 de verdad, 1280×720 a la vista): los márgenes crecen igual que la ventana.
        let (w, h, x, y) = private_geometry((1920, 1080), (0, 0), 1.5);
        assert_eq!((w, h, x, y), (1650, 822, 210, 60));
        assert!(f64::from(y) + f64::from(h) <= 1080.0 - 132.0 * 1.5, "abajo quedan libres 132 puntos a la vista");
        // En el segundo monitor (a la derecha del primero) se coloca dentro de ESE monitor.
        let (w, _, x, y) = private_geometry((1600, 900), (1920, -100), 1.0);
        assert!(x >= 1920 && x + w as i32 <= 1920 + 1600 && y == -60);
        // Pantallas mínimas y datos raros: nunca un tamaño absurdo ni fuera del monitor por la izquierda.
        assert_eq!(private_geometry((300, 200), (0, 0), 1.0), (320, 240, 0, 40));
        assert_eq!(private_geometry((1366, 768), (0, 0), f64::NAN), private_geometry((1366, 768), (0, 0), 1.0));
    }

    #[test]
    fn solo_cambia_el_ancla() {
        assert!(only_fragment_differs("https://a.org/p?x=1#uno", "https://a.org/p?x=1#dos"));
        assert!(only_fragment_differs("https://a.org/p", "https://a.org/p#dos"));
        assert!(!only_fragment_differs("https://a.org/p", "https://a.org/p")); // la misma: el motor recarga
        assert!(!only_fragment_differs("https://a.org/p#uno", "https://a.org/q#uno"));
        assert!(!only_fragment_differs("", "https://a.org/p"));
    }

    #[test]
    fn la_clave_del_guion_cambia_cada_vez_y_el_guion_la_espera() {
        let (a, b) = (random_key(), random_key());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        // El guion trae la marca que se cambia por la clave, una sola vez y fuera de la función que ve la página.
        assert_eq!(SCRIPT.matches(SCRIPT_KEY).count(), 1);
        assert!(SCRIPT.contains(&format!("var KEY = '{SCRIPT_KEY}'")));
    }

    #[test]
    fn la_llamada_al_guion_lleva_la_clave_y_el_documento_que_no_debe_contestar() {
        let mut live = sample();
        let js = live.call("poll", &live.state());
        assert!(js.contains(r#"n("clave","poll",{"#), "{js}");
        assert!(js.ends_with(",null):null}catch(e){return null}})()"), "{js}");
        live.skip = Some(("doc-viejo".into(), Instant::now()));
        assert!(live.call("video", &json!({ "a": "pause" })).contains(r#"{"a":"pause"},"doc-viejo")"#));
        // Una clave rara no rompe la llamada (va como texto JSON).
        live.key = "a\"b\\c</script>".into();
        assert!(live.call("state", &json!({})).contains(r#"n("a\"b\\c</script>","state""#));
    }

    #[test]
    fn el_estado_para_el_guion() {
        let mut live = sample();
        assert_eq!(live.state(), json!({ "hold": true, "sound": false, "cinema": false, "clicker": false, "play": 0, "end": [false, 0.0] }));
        live.hold = false;
        live.sound = true;
        live.cinema = true;
        live.clicker.store(true, Ordering::Relaxed);
        live.play_seq = 3;
        // Una orden ya cumplida no se repite en el documento siguiente.
        assert_eq!(live.state()["play"], 0);
        live.play_pending = true;
        live.end = (true, 1234.0);
        assert_eq!(live.state(), json!({ "hold": false, "sound": true, "cinema": true, "clicker": true, "play": 3, "end": [true, 1234.0] }));
    }

    fn sample() -> Live {
        let now = Instant::now();
        Live {
            serial: 1,
            epoch: 1,
            nav: 1,
            key: "clave".into(),
            clicker: Arc::new(AtomicBool::new(false)),
            placed: None,
            placed_at: now,
            fullscreen: false,
            zoom: 1.0,
            muted: None,
            native_mute: None,
            hold: true,
            sound: false,
            cinema: false,
            play_seq: 0,
            play_pending: false,
            end: (false, 0.0),
            doc: None,
            doc_url: String::new(),
            skip: None,
            min_round: 0,
            round: 0,
            loading: true,
            history: None,
            failed: false,
            sent: None,
            sent_at: now,
            poll_at: now,
            asked: None,
            strikes: 0,
            loud: 0,
            idle_ms: None,
            editing: false,
            drained_at: None,
            photo_at: now,
            photo_asked: None,
            photo_hash: 0,
            checked_at: now,
            focus_seen: None,
            blocked_at: None,
        }
    }
}
