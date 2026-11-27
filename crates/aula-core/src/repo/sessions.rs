//! Clases dictadas y resultados de las preguntas con celular.

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, AppResult};
use crate::models::*;
use crate::util::{new_id, now_ms};

pub fn create_session(conn: &Connection, class_id: &str, class_title: &str, group_label: &str) -> AppResult<String> {
    let id = new_id();
    conn.execute(
        "INSERT INTO class_sessions (id, class_id, class_title, group_label, started_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, class_id, class_title, crate::util::clean_text(group_label, 80), now_ms()],
    )?;
    Ok(id)
}

pub fn end_session(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE class_sessions SET ended_at = ?2 WHERE id = ?1 AND ended_at IS NULL",
        params![id, now_ms()],
    )?;
    Ok(())
}

pub struct ActivityRecord<'a> {
    pub id: &'a str,
    pub session_id: Option<&'a str>,
    pub question_id: Option<&'a str>,
    pub question_text: &'a str,
    pub options: &'a [String],
    pub correct_index: Option<usize>,
    pub launched_at: i64,
}

pub fn insert_activity(conn: &Connection, a: &ActivityRecord) -> AppResult<()> {
    conn.execute(
        "INSERT INTO live_activities (id, session_id, question_id, question_text, options_json, correct_index, launched_at, counts_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            a.id,
            a.session_id,
            a.question_id,
            a.question_text,
            serde_json::to_string(a.options)?,
            a.correct_index.map(|c| c as i32),
            a.launched_at,
            serde_json::to_string(&vec![0; a.options.len()])?
        ],
    )?;
    Ok(())
}

pub fn update_activity_result(conn: &Connection, id: &str, counts: &[u32], participants: u32, closed: bool) -> AppResult<()> {
    conn.execute(
        "UPDATE live_activities SET counts_json = ?2, participants = ?3, closed_at = CASE WHEN ?4 THEN coalesce(closed_at, ?5) ELSE closed_at END
         WHERE id = ?1",
        params![id, serde_json::to_string(counts)?, participants, closed, now_ms()],
    )?;
    Ok(())
}

pub fn insert_response(conn: &Connection, activity_id: &str, alias: &str, option_index: usize) -> AppResult<()> {
    conn.execute(
        "INSERT INTO live_responses (id, activity_id, alias, option_index, answered_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![new_id(), activity_id, alias, option_index as i32, now_ms()],
    )?;
    Ok(())
}

fn activity_results(conn: &Connection, session_id: &str) -> AppResult<Vec<ActivityResult>> {
    let mut stmt = conn.prepare(
        "SELECT id, question_id, question_text, options_json, correct_index, counts_json, participants, launched_at
         FROM live_activities WHERE session_id = ?1 ORDER BY launched_at",
    )?;
    let rows: Vec<(String, Option<String>, String, String, Option<i32>, String, i32, i64)> = stmt
        .query_map([session_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut out = vec![];
    for (id, question_id, question_text, options_json, correct_index, counts_json, participants, launched_at) in rows {
        let options: Vec<String> = serde_json::from_str(&options_json).unwrap_or_default();
        let counts: Vec<i32> = serde_json::from_str(&counts_json).unwrap_or_default();
        let answered: i32 = counts.iter().sum();
        let correct_pct = match (correct_index, answered) {
            (Some(c), a) if a > 0 => Some(counts.get(c as usize).copied().unwrap_or(0) as f64 * 100.0 / a as f64),
            _ => None,
        };
        out.push(ActivityResult {
            id,
            question_id,
            question_text,
            options,
            correct_index,
            counts,
            participants,
            answered,
            correct_pct,
            launched_at,
        });
    }
    Ok(out)
}

fn summary_from_row(conn: &Connection, r: (String, Option<String>, String, String, i64, Option<i64>)) -> AppResult<SessionSummary> {
    let activities = activity_results(conn, &r.0)?;
    let pcts: Vec<f64> = activities.iter().filter_map(|a| a.correct_pct).collect();
    Ok(SessionSummary {
        id: r.0,
        class_id: r.1,
        class_title: r.2,
        group_label: r.3,
        started_at: r.4,
        ended_at: r.5,
        activity_count: activities.len() as i32,
        avg_correct_pct: if pcts.is_empty() { None } else { Some(pcts.iter().sum::<f64>() / pcts.len() as f64) },
    })
}

pub fn list_sessions(conn: &Connection, class_id: Option<&str>, limit: usize) -> AppResult<Vec<SessionSummary>> {
    let sql = format!(
        "SELECT id, class_id, class_title, group_label, started_at, ended_at FROM class_sessions
         WHERE (?1 IS NULL OR class_id = ?1) ORDER BY started_at DESC LIMIT {limit}"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<_> = stmt
        .query_map([class_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
        .collect::<Result<_, _>>()?;
    rows.into_iter().map(|r| summary_from_row(conn, r)).collect()
}

pub fn get_session(conn: &Connection, id: &str) -> AppResult<SessionDetail> {
    let row = conn
        .query_row(
            "SELECT id, class_id, class_title, group_label, started_at, ended_at FROM class_sessions WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional()?
        .ok_or(AppError::NotFound("la clase dictada"))?;
    let summary = summary_from_row(conn, row)?;
    let activities = activity_results(conn, id)?;
    let mut stmt = conn.prepare(
        "SELECT r.activity_id, r.alias, r.option_index FROM live_responses r
         JOIN live_activities a ON a.id = r.activity_id WHERE a.session_id = ?1 ORDER BY r.alias COLLATE NOCASE",
    )?;
    let student_answers = stmt
        .query_map([id], |r| Ok(StudentAnswer { activity_id: r.get(0)?, alias: r.get(1)?, option_index: r.get(2)? }))?
        .collect::<Result<_, _>>()?;
    Ok(SessionDetail { summary, activities, student_answers })
}

pub fn delete_session(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM class_sessions WHERE id = ?1", [id])?;
    Ok(())
}

/// Borra todas las respuestas guardadas por alumno (los porcentajes se conservan).
pub fn delete_all_student_answers(conn: &Connection) -> AppResult<usize> {
    Ok(conn.execute("DELETE FROM live_responses", [])?)
}

fn csv_cell(s: &str) -> String {
    // Evita que Excel interprete fórmulas (=, +, -, @) y escapa comillas.
    let s = if s.starts_with(['=', '+', '-', '@']) { format!("'{s}") } else { s.to_string() };
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// Resultados en CSV (separador `;` y BOM para que Excel en español lo abra bien).
pub fn results_csv(conn: &Connection, id: &str) -> AppResult<String> {
    let d = get_session(conn, id)?;
    let mut out = String::from("\u{feff}");
    out.push_str("Pregunta;Respondieron;Participantes;Respuesta correcta;% de aciertos;Reparto\n");
    for a in &d.activities {
        let correct = a
            .correct_index
            .and_then(|c| a.options.get(c as usize).map(|t| format!("{}) {t}", crate::util::option_label(c as usize))))
            .unwrap_or_else(|| "(encuesta)".into());
        let reparto = a
            .options
            .iter()
            .enumerate()
            .map(|(i, _)| format!("{}: {}", crate::util::option_label(i), a.counts.get(i).copied().unwrap_or(0)))
            .collect::<Vec<_>>()
            .join(" | ");
        out.push_str(&format!(
            "{};{};{};{};{};{}\n",
            csv_cell(&a.question_text),
            a.answered,
            a.participants,
            csv_cell(&correct),
            a.correct_pct.map(|p| format!("{p:.0}")).unwrap_or_default(),
            csv_cell(&reparto)
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_and_csv() {
        let conn = crate::db::open_in_memory().unwrap();
        let s = create_session(&conn, "c1", "Clase", "Grupo A").unwrap();
        let opts = vec!["=Pare".to_string(), "Siga".to_string()];
        insert_activity(
            &conn,
            &ActivityRecord {
                id: "a1",
                session_id: Some(&s),
                question_id: None,
                question_text: "=HYPERLINK(\"http://x\")",
                options: &opts,
                correct_index: Some(0),
                launched_at: 1,
            },
        )
        .unwrap();
        update_activity_result(&conn, "a1", &[3, 1], 5, true).unwrap();
        let d = get_session(&conn, &s).unwrap();
        assert_eq!(d.activities[0].answered, 4);
        assert_eq!(d.activities[0].correct_pct, Some(75.0));
        assert_eq!(d.summary.avg_correct_pct, Some(75.0));
        let csv = results_csv(&conn, &s).unwrap();
        assert!(csv.contains("\"'=HYPERLINK"), "neutraliza fórmulas de Excel: {csv}");
        assert!(csv.contains(";75;"));
    }
}
