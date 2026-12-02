//! Interfaces que implementa cada "anfitrión" del núcleo: la aplicación Tauri
//! (Windows) o el puente de pruebas (navegador).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::classroom::AudienceView;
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
