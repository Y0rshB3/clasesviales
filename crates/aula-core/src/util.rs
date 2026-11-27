use std::time::{SystemTime, UNIX_EPOCH};

/// Milisegundos desde 1970 (UTC).
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Identificador estable (UUID v4).
pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Recorta espacios y limita la longitud (en caracteres, no bytes).
pub fn clean_text(s: &str, max_chars: usize) -> String {
    s.trim()
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .take(max_chars)
        .collect()
}

/// Letra para la opción `i` (0 → A).
pub fn option_label(i: usize) -> String {
    ((b'A' + (i as u8 % 26)) as char).to_string()
}
