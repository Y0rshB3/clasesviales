//! Sugerencias del profesor (Ayuda → «Sugerencias y problemas»): ideas, cosas que no
//! funcionaron o preguntas. Se guardan en este equipo y el profesor decide cuándo
//! enviarlas (WhatsApp, correo o copiando el texto). Nada se envía solo.

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{AppError, AppResult};
use crate::util::{clean_text, new_id, now_ms};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SuggestionKind {
    /// Una idea para mejorar.
    Idea,
    /// Algo no funciona.
    Problem,
    /// Una pregunta.
    Question,
}

impl SuggestionKind {
    fn as_str(&self) -> &'static str {
        match self {
            SuggestionKind::Idea => "idea",
            SuggestionKind::Problem => "problem",
            SuggestionKind::Question => "question",
        }
    }
    fn parse(s: &str) -> SuggestionKind {
        match s {
            "problem" => SuggestionKind::Problem,
            "question" => SuggestionKind::Question,
            _ => SuggestionKind::Idea,
        }
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Suggestion {
    pub id: String,
    pub kind: SuggestionKind,
    pub text: String,
    /// Versión de Aula Digital con la que se escribió.
    pub app_version: String,
    #[ts(type = "number")]
    pub created_at: i64,
    #[ts(type = "number | null")]
    pub sent_at: Option<i64>,
}

pub fn list(conn: &Connection) -> AppResult<Vec<Suggestion>> {
    let mut stmt = conn.prepare(
        "SELECT id, kind, text, app_version, created_at, sent_at FROM suggestions
         WHERE deleted_at IS NULL ORDER BY created_at DESC, rowid DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Suggestion {
            id: r.get(0)?,
            kind: SuggestionKind::parse(&r.get::<_, String>(1)?),
            text: r.get(2)?,
            app_version: r.get(3)?,
            created_at: r.get(4)?,
            sent_at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn create(conn: &Connection, kind: SuggestionKind, text: &str, app_version: &str) -> AppResult<Suggestion> {
    let text = clean_text(text, 4000);
    if text.is_empty() {
        return Err(AppError::user("Escriba su sugerencia o lo que pasó."));
    }
    let id = new_id();
    conn.execute(
        "INSERT INTO suggestions (id, kind, text, app_version, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, kind.as_str(), text, clean_text(app_version, 40), now_ms()],
    )?;
    list(conn)?.into_iter().find(|s| s.id == id).ok_or(AppError::NotFound("la sugerencia"))
}

/// Marca como enviadas (las que aún no lo estaban).
pub fn mark_sent(conn: &Connection, ids: &[String]) -> AppResult<usize> {
    let now = now_ms();
    let mut n = 0;
    for id in ids {
        n += conn.execute("UPDATE suggestions SET sent_at = ?2 WHERE id = ?1 AND sent_at IS NULL AND deleted_at IS NULL", params![id, now])?;
    }
    Ok(n)
}

pub fn delete(conn: &Connection, id: &str) -> AppResult<()> {
    let n = conn.execute("UPDATE suggestions SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL", params![id, now_ms()])?;
    if n == 0 {
        return Err(AppError::NotFound("la sugerencia"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_send_and_delete() {
        let conn = crate::db::open_in_memory().unwrap();
        assert!(create(&conn, SuggestionKind::Idea, "   ", "1.0.0").is_err());
        let a = create(&conn, SuggestionKind::Idea, "Poder imprimir el examen.", "1.0.0").unwrap();
        let b = create(&conn, SuggestionKind::Problem, "El video no sonó en el proyector.", "1.0.0").unwrap();
        assert_eq!(b.kind, SuggestionKind::Problem);
        assert_eq!(list(&conn).unwrap().len(), 2);
        assert_eq!(mark_sent(&conn, &[a.id.clone(), b.id.clone()]).unwrap(), 2);
        // Ya enviadas: no cambia la fecha.
        assert_eq!(mark_sent(&conn, std::slice::from_ref(&a.id)).unwrap(), 0);
        assert!(list(&conn).unwrap().iter().all(|s| s.sent_at.is_some()));
        delete(&conn, &a.id).unwrap();
        assert_eq!(list(&conn).unwrap().len(), 1);
        assert!(delete(&conn, &a.id).is_err());
    }
}
