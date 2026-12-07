//! Interfaces que implementa cada "anfitrión" del núcleo: la aplicación Tauri
//! (Windows) o el puente de pruebas (navegador).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::classroom::AudienceView;
use crate::update::BoxFuture;
use crate::PrivateView;

/// Envía eventos a las ventanas. La vista pública va SOLO a la ventana de alumnos.
pub trait EventSink: Send + Sync {
    fn private_state(&self, view: &PrivateView);
    fn audience_view(&self, view: &AudienceView);
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MonitorInfo {
    /// Identificador estable dentro de la sesión: nombre + posición.
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub primary: bool,
    /// Monitor donde está Mi pantalla.
    pub is_main_window: bool,
    /// Nombre que le puso el profesor (por ejemplo, «Proyector del aula»).
    #[serde(default)]
    pub nickname: String,
}

impl MonitorInfo {
    /// Cómo se muestra: el apodo, si tiene, y el nombre de Windows.
    pub fn label(&self) -> String {
        if self.nickname.is_empty() {
            self.name.clone()
        } else {
            format!("{} ({})", self.nickname, self.name)
        }
    }
}

pub trait WindowHost: Send + Sync {
    fn monitors(&self) -> Vec<MonitorInfo>;
    fn open_audience(&self, monitor: &MonitorInfo) -> Result<(), String>;
    fn close_audience(&self);
    fn is_audience_open(&self) -> bool;
}

/// Almacén seguro de secretos (Administrador de credenciales de Windows).
pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&self, key: &str, value: &str) -> Result<(), String>;
    fn delete(&self, key: &str);
}

/// Almacén en memoria (pruebas y puente).
#[derive(Default)]
pub struct MemorySecrets(std::sync::Mutex<std::collections::HashMap<String, String>>);

impl SecretStore for MemorySecrets {
    fn get(&self, key: &str) -> Option<String> {
        self.0.lock().ok()?.get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.0.lock().map_err(|e| e.to_string())?.insert(key.into(), value.into());
        Ok(())
    }
    fn delete(&self, key: &str) {
        if let Ok(mut m) = self.0.lock() {
            m.remove(key);
        }
    }
}

/// Anfitrión sin ventanas ni eventos (tests).
pub struct NullHost;

impl EventSink for NullHost {
    fn private_state(&self, _: &PrivateView) {}
    fn audience_view(&self, _: &AudienceView) {}
}

impl WindowHost for NullHost {
    fn monitors(&self) -> Vec<MonitorInfo> {
        vec![]
    }
    fn open_audience(&self, _: &MonitorInfo) -> Result<(), String> {
        Ok(())
    }
    fn close_audience(&self) {}
    fn is_audience_open(&self) -> bool {
        false
    }
}

// ---------------------------------------------------------------------------
// Navegador de la clase: páginas web y videos de otras plataformas
// ---------------------------------------------------------------------------
//
// Una sola ventana real de navegador con tres lugares. El núcleo decide el lugar
// (`browser::browser_want`) y el anfitrión lo cumple. El anfitrión avisa lo que
// pasa en la página con `Core::on_browser_event`.

/// Dónde está la ventana del navegador de la clase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BrowserPlace {
    /// En ninguna pantalla, sin sonido y en pausa.
    Hidden,
    /// «Solo para mí»: ventana normal en la pantalla del profesor.
    Private,
    /// Pantalla completa sobre el proyector, encima de la pantalla de alumnos.
    Projected,
}

/// Página que debe estar cargada. `epoch` cambia con cada página que se abre de
/// nuevo; `nav`, con cada dirección que pide el núcleo dentro de la misma.
#[derive(Debug, Clone, PartialEq)]
pub struct BrowserPage {
    pub epoch: u64,
    pub nav: u64,
    pub url: String,
}

/// Lo que el núcleo QUIERE. El anfitrión lo cumple; es idempotente.
#[derive(Debug, Clone, PartialEq)]
pub struct BrowserWant {
    /// `None`: no hay página → la ventana se destruye.
    pub page: Option<BrowserPage>,
    pub place: BrowserPlace,
    /// Monitor del proyector (solo con `Projected`).
    pub monitor: Option<MonitorInfo>,
    /// Con sonido: solo cuando los alumnos la ven (o en un ensayo sin proyector).
    pub sound: bool,
    /// «Solo el video».
    pub cinema: bool,
    /// Tamaño de la letra (1.0 = normal).
    pub zoom: f64,
}

impl BrowserWant {
    /// Sin página: no debe existir ninguna ventana.
    pub fn none() -> Self {
        BrowserWant { page: None, place: BrowserPlace::Hidden, monitor: None, sound: false, cinema: false, zoom: 1.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VideoCommand {
    Play,
    Pause,
    /// Ir al segundo indicado.
    Seek(f64),
    /// Avanzar (o retroceder, si es negativo) esos segundos.
    SeekBy(f64),
    /// De 0 a 1.
    Volume(f64),
}

/// Órdenes del profesor sobre la página abierta.
#[derive(Debug, Clone, PartialEq)]
pub enum BrowserCommand {
    Back,
    Forward,
    Reload,
    /// Subir o bajar: fracción de pantalla (0.85 baja casi una pantalla; negativo sube).
    ScrollPages(f64),
    /// Rueda del ratón sobre la foto: `x`, `y` de 0 a 1; `dy` en puntos.
    Wheel { x: f64, y: f64, dy: f64 },
    /// Clic sobre la foto: `x`, `y` de 0 a 1.
    Click { x: f64, y: f64 },
    Video(VideoCommand),
}

/// Lo que este anfitrión sabe hacer además de mostrar la página.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BrowserCaps {
    /// Hay foto de lo proyectado para Mi pantalla.
    pub preview: bool,
    /// Los clics y la rueda llegan a la página como si fueran del ratón.
    pub real_input: bool,
}

/// Por qué no se pudo mostrar una página.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BrowserFailure {
    /// No hay Internet.
    Offline,
    /// La dirección no existe o el sitio no responde.
    NotFound,
    /// El certificado de seguridad no es válido.
    Certificate,
    /// La página se cerró sola.
    Crashed,
    Other,
}

impl BrowserFailure {
    /// Mensaje para el profesor.
    pub fn message(self) -> &'static str {
        match self {
            BrowserFailure::Offline => "No hay Internet. Esta página no se puede mostrar ahora.",
            BrowserFailure::NotFound | BrowserFailure::Other => "La página no abrió. Revise la dirección o inténtelo de nuevo.",
            BrowserFailure::Certificate => "Esta página no es segura y no se muestra.",
            BrowserFailure::Crashed => "La página se cerró sola. Puede abrirla de nuevo.",
        }
    }
}

/// Algo que la página quiso hacer y no se le permitió.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BrowserBlocked {
    Download,
    Address,
}

impl BrowserBlocked {
    /// Mensaje para el profesor.
    pub fn message(self) -> &'static str {
        match self {
            BrowserBlocked::Download => "Esta página quiso descargar un archivo. Aula Digital no descarga archivos de Internet.",
            BrowserBlocked::Address => crate::browser::REFUSED_ADDRESS,
        }
    }
}

/// Tecla pulsada con el foco dentro de la página (presentador o teclado).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserKey {
    Blank,
    Next,
    Prev,
}

/// El video más grande de la página, si tiene alguno.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct BrowserVideo {
    /// Segundo actual.
    pub t: f64,
    /// Duración en segundos (si se conoce).
    pub d: Option<f64>,
    pub paused: bool,
    pub muted: bool,
    /// Volumen, de 0 a 1.
    pub vol: f64,
    pub ended: bool,
}

impl Default for BrowserVideo {
    /// Lo que vale un dato que el anfitrión no envía: al principio, andando y con todo el volumen.
    fn default() -> Self {
        BrowserVideo { t: 0.0, d: None, paused: false, muted: false, vol: 1.0, ended: false }
    }
}

/// Estado de la página, tal como lo informa el anfitrión.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BrowserStatus {
    pub url: String,
    pub title: String,
    pub loading: bool,
    pub can_back: bool,
    pub can_forward: bool,
    /// El profesor está escribiendo en un campo de la página.
    pub editing: bool,
    pub video: Option<BrowserVideo>,
}

/// Lo que el anfitrión le cuenta al núcleo (`Core::on_browser_event`).
/// En JSON: `{"type": "status", "value": {…}}`, `{"type": "failed", "value": "offline"}`,
/// `{"type": "key", "value": "blank"}`, `{"type": "preview"}`, `{"type": "closed"}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum BrowserEvent {
    Status(BrowserStatus),
    Failed(BrowserFailure),
    Blocked(BrowserBlocked),
    Key(BrowserKey),
    /// Hay una foto nueva de lo proyectado.
    Preview,
    /// El profesor cerró la ventana (X, Alt+F4).
    Closed,
}

/// El navegador de la clase. Lo implementa cada anfitrión; el núcleo lo recibe
/// con `Core::set_browser`.
///
/// Reglas: `apply` y `command` no bloquean, no crean ventanas en el hilo que
/// llama y NUNCA llaman al núcleo (los avisos van después, por
/// `Core::on_browser_event`, desde otro hilo).
pub trait BrowserHost: Send + Sync {
    /// `None`: este anfitrión no tiene navegador (el núcleo sigue como siempre:
    /// los enlaces se abren fuera de la aplicación).
    fn caps(&self) -> Option<BrowserCaps> {
        None
    }
    /// ¿Se puede llegar a esa dirección? Se pregunta antes de abrir nada.
    fn preflight(&self, url: &str) -> BoxFuture<'_, Result<(), BrowserFailure>> {
        Box::pin(crate::browser::http_preflight(url.to_string()))
    }
    fn apply(&self, want: &BrowserWant);
    fn command(&self, cmd: BrowserCommand);
    /// Última foto de lo proyectado (PNG o JPEG). Solo existe con `Projected`.
    fn preview(&self) -> Option<Vec<u8>> {
        None
    }
    /// Borra cuentas abiertas, cookies y avisos aceptados del navegador de la clase.
    fn clear_data(&self) -> Result<(), String> {
        Ok(())
    }
}

/// Sin navegador: todo queda como antes de que existiera.
pub struct NoBrowser;

impl BrowserHost for NoBrowser {
    fn apply(&self, _: &BrowserWant) {}
    fn command(&self, _: BrowserCommand) {}
}
