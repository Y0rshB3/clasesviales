//! Banco de preguntas.

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use ts_rs::TS;

use crate::error::{AppError, AppResult};
use crate::models::*;
use crate::util::{clean_text, new_id, now_ms};

const SELECT: &str = "SELECT id, kind, text, explanation, category, difficulty, source_note, status, origin, updated_at FROM questions";

fn base_row(r: &rusqlite::Row) -> rusqlite::Result<Question> {
    Ok(Question {
        id: r.get(0)?,
        kind: QuestionKind::parse(&r.get::<_, String>(1)?),
        text: r.get(2)?,
        explanation: r.get(3)?,
        category: r.get(4)?,
        difficulty: r.get(5)?,
        source_note: r.get(6)?,
        status: QuestionStatus::parse(&r.get::<_, String>(7)?),
        origin: r.get(8)?,
        updated_at: r.get(9)?,
        options: vec![],
        article_ids: vec![],
    })
}

fn fill(conn: &Connection, qs: &mut [Question]) -> AppResult<()> {
    if qs.is_empty() {
        return Ok(());
    }
    let ids: HashMap<&str, usize> = qs.iter().enumerate().map(|(i, q)| (q.id.as_str(), i)).collect();
    let mut opts: Vec<Vec<QuestionOption>> = vec![vec![]; qs.len()];
    let mut arts: Vec<Vec<String>> = vec![vec![]; qs.len()];
    // Para listas grandes se leen todas las opciones de una vez.
    let mut stmt = conn.prepare(
        "SELECT question_id, id, text, is_correct FROM question_options ORDER BY question_id, position",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let qid: String = r.get(0)?;
        if let Some(&i) = ids.get(qid.as_str()) {
            opts[i].push(QuestionOption { id: r.get(1)?, text: r.get(2)?, is_correct: r.get::<_, i32>(3)? != 0 });
        }
    }
    let mut stmt = conn.prepare(
        "SELECT qa.question_id, qa.article_id FROM question_articles qa
         JOIN legal_articles a ON a.id = qa.article_id WHERE a.deleted_at IS NULL",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let qid: String = r.get(0)?;
        if let Some(&i) = ids.get(qid.as_str()) {
            arts[i].push(r.get(1)?);
        }
    }
    for (i, q) in qs.iter_mut().enumerate() {
        q.options = std::mem::take(&mut opts[i]);
        q.article_ids = std::mem::take(&mut arts[i]);
    }
    Ok(())
}

pub fn get_question(conn: &Connection, id: &str) -> AppResult<Question> {
    let mut q = conn
        .query_row(&format!("{SELECT} WHERE id = ?1 AND deleted_at IS NULL"), [id], base_row)
        .optional()?
        .ok_or(AppError::NotFound("la pregunta"))?;
    let mut stmt = conn.prepare(
        "SELECT id, text, is_correct FROM question_options WHERE question_id = ?1 ORDER BY position",
    )?;
    q.options = stmt
        .query_map([id], |r| Ok(QuestionOption { id: r.get(0)?, text: r.get(1)?, is_correct: r.get::<_, i32>(2)? != 0 }))?
        .collect::<Result<_, _>>()?;
    let mut stmt = conn.prepare(
        "SELECT qa.article_id FROM question_articles qa JOIN legal_articles a ON a.id = qa.article_id
         WHERE qa.question_id = ?1 AND a.deleted_at IS NULL",
    )?;
    q.article_ids = stmt.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(q)
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QuestionFilter {
    pub search: Option<String>,
    pub status: Option<QuestionStatus>,
    pub category: Option<String>,
    pub article_id: Option<String>,
}

pub fn list_questions(conn: &Connection, f: &QuestionFilter) -> AppResult<Vec<Question>> {
    let mut sql = format!("{SELECT} WHERE deleted_at IS NULL");
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = vec![];
    if let Some(s) = f.status {
        args.push(Box::new(s.as_str()));
        sql.push_str(&format!(" AND status = ?{}", args.len()));
    }
    if let Some(c) = f.category.as_ref().filter(|c| !c.is_empty()) {
        args.push(Box::new(c.clone()));
        sql.push_str(&format!(" AND category = ?{}", args.len()));
    }
    if let Some(a) = &f.article_id {
        args.push(Box::new(a.clone()));
        sql.push_str(&format!(" AND id IN (SELECT question_id FROM question_articles WHERE article_id = ?{})", args.len()));
    }
    if let Some(s) = f.search.as_ref().filter(|s| !s.trim().is_empty()) {
        args.push(Box::new(super::classes::like_pattern(s)));
        let n = args.len();
        sql.push_str(&format!(
            " AND (sin_tildes(text) LIKE ?{n} ESCAPE '\\' OR sin_tildes(category) LIKE ?{n} ESCAPE '\\' OR id IN
               (SELECT question_id FROM question_options WHERE sin_tildes(text) LIKE ?{n} ESCAPE '\\'))"
        ));
    }
    sql.push_str(" ORDER BY updated_at DESC");
    let mut stmt = conn.prepare(&sql)?;
    let mut qs: Vec<Question> = stmt
        .query_map(rusqlite::params_from_iter(args.iter()), base_row)?
        .collect::<Result<_, _>>()?;
    fill(conn, &mut qs)?;
    Ok(qs)
}

pub fn categories(conn: &Connection) -> AppResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT category FROM questions WHERE deleted_at IS NULL AND category <> '' ORDER BY category COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Valida y normaliza una pregunta. Devuelve un mensaje claro si algo falta.
pub fn validate(input: &QuestionInput) -> AppResult<QuestionInput> {
    let mut q = input.clone();
    q.text = clean_text(&q.text, 1000);
    q.explanation = clean_text(&q.explanation, 4000);
    q.category = clean_text(&q.category, 80);
    q.difficulty = clean_text(&q.difficulty, 20);
    q.source_note = clean_text(&q.source_note, 500);
    if q.text.is_empty() {
        return Err(AppError::user("Escriba el texto de la pregunta."));
    }
    if q.kind == QuestionKind::TrueFalse && q.options.is_empty() {
        q.options = vec![
            OptionInput { text: "Verdadero".into(), is_correct: false },
            OptionInput { text: "Falso".into(), is_correct: false },
        ];
    }
    q.options = q
        .options
        .iter()
        .map(|o| OptionInput { text: clean_text(&o.text, 400), is_correct: o.is_correct })
        .filter(|o| !o.text.is_empty())
        .collect();
    let correct = q.options.iter().filter(|o| o.is_correct).count();
    match q.kind {
        QuestionKind::TrueFalse if q.options.len() != 2 => {
            return Err(AppError::user("Verdadero/Falso debe tener exactamente 2 opciones."))
        }
        _ if q.options.len() < 2 => return Err(AppError::user("La pregunta necesita al menos 2 opciones.")),
        _ if q.options.len() > 6 => return Err(AppError::user("La pregunta puede tener como máximo 6 opciones.")),
        _ => {}
    }
    match q.kind {
        QuestionKind::Poll => {
            for o in q.options.iter_mut() {
                o.is_correct = false;
            }
        }
        _ if correct == 0 => return Err(AppError::user("Marque cuál es la respuesta correcta.")),
        _ if correct > 1 => return Err(AppError::user("Marque solo una respuesta correcta.")),
        _ => {}
    }
    Ok(q)
}

fn write_options(conn: &Connection, id: &str, q: &QuestionInput) -> AppResult<()> {
    conn.execute("DELETE FROM question_options WHERE question_id = ?1", [id])?;
    for (i, o) in q.options.iter().enumerate() {
        conn.execute(
            "INSERT INTO question_options (id, question_id, text, is_correct, position) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![new_id(), id, o.text, o.is_correct as i32, i as i32],
        )?;
    }
    conn.execute("DELETE FROM question_articles WHERE question_id = ?1", [id])?;
    for a in &q.article_ids {
        conn.execute(
            "INSERT OR IGNORE INTO question_articles (question_id, article_id)
             SELECT ?1, id FROM legal_articles WHERE id = ?2 AND deleted_at IS NULL",
            params![id, a],
        )?;
    }
    Ok(())
}

fn insert(conn: &Connection, input: &QuestionInput) -> AppResult<String> {
    let q = validate(input)?;
    let id = new_id();
    let now = now_ms();
    conn.execute(
        "INSERT INTO questions (id, kind, text, explanation, category, difficulty, source_note, status, origin, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
        params![
            id,
            q.kind.as_str(),
            q.text,
            q.explanation,
            q.category,
            q.difficulty,
            q.source_note,
            q.status.unwrap_or(QuestionStatus::Approved).as_str(),
            q.origin.clone().unwrap_or_else(|| "manual".into()),
            now
        ],
    )?;
    write_options(conn, &id, &q)?;
    Ok(id)
}

pub fn create_question(conn: &Connection, input: &QuestionInput) -> AppResult<Question> {
    let id = insert(conn, input)?;
    get_question(conn, &id)
}

/// Crea varias preguntas en una sola transacción (pegar desde Word, CSV, IA).
/// Si una no es válida, no se guarda ninguna y se indica cuál falló.
pub fn create_many(conn: &mut Connection, inputs: &[QuestionInput]) -> AppResult<Vec<Question>> {
    if inputs.len() > 500 {
        return Err(AppError::user("Se pueden agregar como máximo 500 preguntas a la vez."));
    }
    let tx = conn.transaction()?;
    let mut ids = vec![];
    for (i, q) in inputs.iter().enumerate() {
        match insert(&tx, q) {
            Ok(id) => ids.push(id),
            Err(AppError::User(m)) => return Err(AppError::user(format!("Pregunta {}: {m}", i + 1))),
            Err(e) => return Err(e),
        }
    }
    tx.commit()?;
    ids.iter().map(|id| get_question(conn, id)).collect()
}

pub fn update_question(conn: &mut Connection, id: &str, input: &QuestionInput) -> AppResult<Question> {
    let current = get_question(conn, id)?;
    let q = validate(input)?;
    let tx = conn.transaction()?;
    tx.execute(
        "UPDATE questions SET kind = ?2, text = ?3, explanation = ?4, category = ?5, difficulty = ?6, source_note = ?7,
                status = ?8, updated_at = ?9 WHERE id = ?1",
        params![
            id,
            q.kind.as_str(),
            q.text,
            q.explanation,
            q.category,
            q.difficulty,
            q.source_note,
            q.status.unwrap_or(current.status).as_str(),
            now_ms()
        ],
    )?;
    write_options(&tx, id, &q)?;
    tx.commit()?;
    get_question(conn, id)
}

pub fn set_status(conn: &Connection, ids: &[String], status: QuestionStatus) -> AppResult<usize> {
    let mut n = 0;
    for id in ids {
        n += conn.execute(
            "UPDATE questions SET status = ?2, updated_at = ?3 WHERE id = ?1 AND deleted_at IS NULL",
            params![id, status.as_str(), now_ms()],
        )?;
    }
    Ok(n)
}

pub fn delete_question(conn: &Connection, id: &str) -> AppResult<()> {
    let n = conn.execute(
        "UPDATE questions SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now_ms()],
    )?;
    if n == 0 {
        return Err(AppError::NotFound("la pregunta"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn single(text: &str, opts: &[(&str, bool)]) -> QuestionInput {
        QuestionInput {
            kind: QuestionKind::Single,
            text: text.into(),
            explanation: String::new(),
            category: String::new(),
            difficulty: String::new(),
            source_note: String::new(),
            status: None,
            origin: None,
            options: opts.iter().map(|(t, c)| OptionInput { text: (*t).into(), is_correct: *c }).collect(),
            article_ids: vec![],
        }
    }

    #[test]
    fn validation_requires_exactly_one_correct() {
        assert!(validate(&single("¿?", &[("a", false), ("b", false)])).is_err());
        assert!(validate(&single("¿?", &[("a", true), ("b", true)])).is_err());
        assert!(validate(&single("¿?", &[("a", true)])).is_err());
        assert!(validate(&single("", &[("a", true), ("b", false)])).is_err());
        assert!(validate(&single("¿?", &[("a", true), ("b", false)])).is_ok());
    }

    #[test]
    fn true_false_gets_default_options_and_poll_has_no_correct() {
        let mut tf = single("El cielo es azul", &[]);
        tf.kind = QuestionKind::TrueFalse;
        assert!(validate(&tf).is_err(), "sin respuesta marcada");
        let mut poll = single("¿Quedó claro?", &[("Sí", true), ("No", false)]);
        poll.kind = QuestionKind::Poll;
        let v = validate(&poll).unwrap();
        assert!(v.options.iter().all(|o| !o.is_correct));
    }

    #[test]
    fn create_many_is_atomic() {
        let mut conn = crate::db::open_in_memory().unwrap();
        let good = single("Uno", &[("a", true), ("b", false)]);
        let bad = single("Dos", &[("a", false), ("b", false)]);
        let err = create_many(&mut conn, &[good.clone(), bad]).unwrap_err();
        assert!(err.to_string().contains("Pregunta 2"));
        assert_eq!(list_questions(&conn, &QuestionFilter::default()).unwrap().len(), 0);
        let created = create_many(&mut conn, &[good.clone(), good]).unwrap();
        assert_eq!(created.len(), 2);
        assert_eq!(created[0].correct_index(), Some(0));
    }

    #[test]
    fn search_matches_options_and_text() {
        let mut conn = crate::db::open_in_memory().unwrap();
        create_many(&mut conn, &[single("Señal de pare", &[("Octágono", true), ("Círculo", false)])]).unwrap();
        let f = |s: &str| QuestionFilter { search: Some(s.into()), ..Default::default() };
        assert_eq!(list_questions(&conn, &f("pare")).unwrap().len(), 1);
        assert_eq!(list_questions(&conn, &f("Octágono")).unwrap().len(), 1);
        assert_eq!(list_questions(&conn, &f("50%")).unwrap().len(), 0);
    }
}
