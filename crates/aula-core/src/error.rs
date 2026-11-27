//! Errores del núcleo. Todo error que llega a la interfaz se convierte en
//! [`ApiError`], con un mensaje en español comprensible para el profesor.
//! El detalle técnico solo se escribe en el registro (sin datos privados).

use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// Mensaje pensado para mostrarse tal cual al profesor.
    #[error("{0}")]
    User(String),
    #[error("No se encontró {0}.")]
    NotFound(&'static str),
    #[error("base de datos: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("archivo: {0}")]
    Io(#[from] std::io::Error),
    #[error("datos: {0}")]
    Json(#[from] serde_json::Error),
    #[error("comando desconocido: {0}")]
    UnknownCommand(String),
    #[error("permiso denegado")]
    Forbidden,
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn user(msg: impl Into<String>) -> Self {
        AppError::User(msg.into())
    }
}

/// Error tal como lo recibe la interfaz.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ApiError {
    /// Código estable para que la interfaz pueda reaccionar (p. ej. `not_found`).
    pub code: String,
    /// Mensaje en español para el profesor.
    pub message: String,
}

impl From<AppError> for ApiError {
    fn from(err: AppError) -> Self {
        // El detalle técnico va al registro; nunca incluye contenido de clases ni claves.
        match &err {
            AppError::Db(_) | AppError::Io(_) | AppError::Json(_) => {
                eprintln!("[aula-core] {err}");
            }
            _ => {}
        }
        let (code, message) = match err {
            AppError::User(m) => ("user", m),
            AppError::NotFound(_) => ("not_found", err.to_string()),
            AppError::Db(_) => (
                "database",
                "No se pudieron guardar o leer los datos. Cierre y vuelva a abrir Aula Digital; \
                 si el problema continúa, restaure una copia de seguridad."
                    .to_string(),
            ),
            AppError::Io(e) => ("file", io_message(&e)),
            AppError::Json(_) => ("invalid", "Los datos recibidos no son válidos.".to_string()),
            AppError::UnknownCommand(c) => ("unknown_command", format!("Acción no disponible: {c}")),
            AppError::Forbidden => (
                "forbidden",
                "Esta ventana no tiene permiso para realizar esa acción.".to_string(),
            ),
        };
        ApiError { code: code.to_string(), message }
    }
}

fn io_message(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        NotFound => "No se encontró el archivo. Puede que se haya movido o borrado.".into(),
        PermissionDenied => {
            "Windows no permitió usar el archivo. Compruebe que no esté abierto en otro programa."
                .into()
        }
        StorageFull => "No queda espacio en el disco. Libere espacio e inténtelo de nuevo.".into(),
        _ => "Ocurrió un problema al leer o escribir un archivo.".into(),
    }
}
