//! Biblioteca de normativa. La carga es manual: la aplicación nunca inventa
//! legislación; lo no verificado queda como "Pendiente de validación".

use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use ts_rs::TS;

use crate::error::{AppError, AppResult};
use crate::models::*;
use crate::util::{clean_text, new_id, now_ms};

pub fn list_sources(conn: &Connection) -> AppResult<Vec<LegalSource>> {
    let mut stmt = conn.prepare(
        "SELECT s.id, s.name, s.issuer, s.url, s.consulted_at, s.notes, s.validation_status,
                (SELECT count(*) FROM legal_articles a WHERE a.source_id = s.id AND a.deleted_at IS NULL)
         FROM legal_sources s WHERE s.deleted_at IS NULL ORDER BY s.name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(LegalSource {
            id: r.get(0)?,
            name: r.get(1)?,
            issuer: r.get(2)?,
            url: r.get(3)?,
            consulted_at: r.get(4)?,
            notes: r.get(5)?,
            validation_status: ValidationStatus::parse(&r.get::<_, String>(6)?),
            article_count: r.get(7)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SourceInput {
    pub name: String,
    #[serde(default)]
    pub issuer: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub consulted_at: String,
    #[serde(default)]
    pub notes: String,
    pub validation_status: Option<ValidationStatus>,
}

fn check_source(s: &SourceInput) -> AppResult<()> {
    if clean_text(&s.name, 200).is_empty() {
        return Err(AppError::user("Escriba el nombre de la norma o fuente (por ejemplo, el nombre oficial de la ley)."));
    }
    let url = s.url.trim().to_lowercase();
    if !url.is_empty() && !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(AppError::user("La dirección web de la fuente debe empezar por https://"));
    }
    if s.validation_status == Some(ValidationStatus::Validated) && s.url.trim().is_empty() && s.notes.trim().is_empty() {
        return Err(AppError::user(
            "Para marcar la fuente como validada, indique su dirección web o una referencia en las notas.",
        ));
    }
    Ok(())
}

pub fn create_source(conn: &Connection, s: &SourceInput) -> AppResult<LegalSource> {
    check_source(s)?;
    let id = new_id();
    let now = now_ms();
    conn.execute(
        "INSERT INTO legal_sources (id, name, issuer, url, consulted_at, notes, validation_status, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
        params![
            id,
            clean_text(&s.name, 200),
            clean_text(&s.issuer, 200),
            s.url.trim(),
            clean_text(&s.consulted_at, 20),
            clean_text(&s.notes, 4000),
            s.validation_status.unwrap_or(ValidationStatus::Pending).as_str(),
            now
        ],
    )?;
    get_source(conn, &id)
}

pub fn get_source(conn: &Connection, id: &str) -> AppResult<LegalSource> {
    list_sources(conn)?.into_iter().find(|s| s.id == id).ok_or(AppError::NotFound("la fuente"))
}

pub fn update_source(conn: &Connection, id: &str, s: &SourceInput) -> AppResult<LegalSource> {
    check_source(s)?;
    get_source(conn, id)?;
    conn.execute(
        "UPDATE legal_sources SET name = ?2, issuer = ?3, url = ?4, consulted_at = ?5, notes = ?6,
                validation_status = ?7, updated_at = ?8 WHERE id = ?1",
        params![
            id,
            clean_text(&s.name, 200),
            clean_text(&s.issuer, 200),
            s.url.trim(),
            clean_text(&s.consulted_at, 20),
            clean_text(&s.notes, 4000),
            s.validation_status.unwrap_or(ValidationStatus::Pending).as_str(),
            now_ms()
        ],
    )?;
    get_source(conn, id)
}

pub fn delete_source(conn: &Connection, id: &str) -> AppResult<()> {
    let now = now_ms();
    let n = conn.execute(
        "UPDATE legal_sources SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now],
    )?;
    if n == 0 {
        return Err(AppError::NotFound("la fuente"));
    }
    conn.execute(
        "UPDATE legal_articles SET deleted_at = ?2 WHERE source_id = ?1 AND deleted_at IS NULL",
        params![id, now],
    )?;
    Ok(())
}

const ARTICLE_SELECT: &str = "
    SELECT a.id, a.source_id, s.name, a.number, a.title, a.text, a.category,
           CASE WHEN a.validation_status = 'validated' AND s.validation_status = 'validated' THEN 'validated' ELSE 'pending' END,
           (SELECT count(*) FROM question_articles qa JOIN questions q ON q.id = qa.question_id
             WHERE qa.article_id = a.id AND q.deleted_at IS NULL),
           a.summary, a.summary_status
    FROM legal_articles a JOIN legal_sources s ON s.id = a.source_id
    WHERE a.deleted_at IS NULL AND s.deleted_at IS NULL";

fn article_row(r: &rusqlite::Row) -> rusqlite::Result<LegalArticle> {
    Ok(LegalArticle {
        id: r.get(0)?,
        source_id: r.get(1)?,
        source_name: r.get(2)?,
        number: r.get(3)?,
        title: r.get(4)?,
        text: r.get(5)?,
        category: r.get(6)?,
        validation_status: ValidationStatus::parse(&r.get::<_, String>(7)?),
        question_count: r.get(8)?,
        summary: r.get(9)?,
        summary_status: SummaryStatus::parse(&r.get::<_, String>(10)?),
    })
}

/// Guarda el resumen de un artículo. Un resumen vacío lo quita.
pub fn set_summary(conn: &Connection, id: &str, summary: &str, status: SummaryStatus) -> AppResult<LegalArticle> {
    get_article(conn, id)?;
    let summary = clean_text(summary, 3000);
    let status = if summary.is_empty() { SummaryStatus::None } else if status == SummaryStatus::None { SummaryStatus::Draft } else { status };
    conn.execute(
        "UPDATE legal_articles SET summary = ?2, summary_status = ?3, updated_at = ?4 WHERE id = ?1",
        params![id, summary, status.as_str(), now_ms()],
    )?;
    get_article(conn, id)
}

/// Fuente para los artículos traídos: una existente o una nueva.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportTarget {
    pub source_id: Option<String>,
    pub new_source: Option<SourceInput>,
}

/// Guarda los artículos que el profesor eligió. Todos quedan «Pendiente de validación».
pub fn import_articles(conn: &mut Connection, target: &ImportTarget, drafts: &[crate::lawtext::ArticleDraft]) -> AppResult<(String, usize)> {
    if drafts.is_empty() {
        return Err(AppError::user("Marque al menos un artículo."));
    }
    if drafts.len() > crate::lawtext::MAX_DRAFTS {
        return Err(AppError::user("Son demasiados artículos de una vez."));
    }
    let tx = conn.transaction()?;
    let source_id = match (&target.source_id, &target.new_source) {
        (Some(id), _) => get_source(&tx, id)?.id,
        (None, Some(s)) => {
            let mut s = s.clone();
            s.validation_status = Some(ValidationStatus::Pending);
            create_source(&tx, &s)?.id
        }
        (None, None) => return Err(AppError::user("Elija la fuente o escriba el nombre de la norma.")),
    };
    let mut n = 0;
    for (i, d) in drafts.iter().enumerate() {
        let input = ArticleInput {
            source_id: source_id.clone(),
            number: d.number.clone(),
            title: d.title.clone(),
            text: d.text.clone(),
            category: d.category.clone(),
            validation_status: Some(ValidationStatus::Pending),
        };
        create_article(&tx, &input).map_err(|e| match e {
            AppError::User(m) => AppError::user(format!("Artículo {} ({}): {m}", if d.number.is_empty() { (i + 1).to_string() } else { d.number.clone() }, i + 1)),
            other => other,
        })?;
        n += 1;
    }
    tx.commit()?;
    Ok((source_id, n))
}

pub fn get_article(conn: &Connection, id: &str) -> AppResult<LegalArticle> {
    conn.query_row(&format!("{ARTICLE_SELECT} AND a.id = ?1"), [id], article_row)
        .optional()?
        .ok_or(AppError::NotFound("el artículo"))
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ArticleFilter {
    pub source_id: Option<String>,
    pub search: Option<String>,
}

pub fn list_articles(conn: &Connection, f: &ArticleFilter) -> AppResult<Vec<LegalArticle>> {
    let mut sql = ARTICLE_SELECT.to_string();
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = vec![];
    if let Some(s) = &f.source_id {
        args.push(Box::new(s.clone()));
        sql.push_str(&format!(" AND a.source_id = ?{}", args.len()));
    }
    if let Some(s) = f.search.as_ref().filter(|s| !s.trim().is_empty()) {
        args.push(Box::new(super::classes::like_pattern(s)));
        let n = args.len();
        sql.push_str(&format!(
            " AND (a.number LIKE ?{n} ESCAPE '\\' OR a.title LIKE ?{n} ESCAPE '\\' OR a.text LIKE ?{n} ESCAPE '\\' OR a.category LIKE ?{n} ESCAPE '\\')"
        ));
    }
    sql.push_str(" ORDER BY s.name COLLATE NOCASE, CAST(a.number AS INTEGER), a.number");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), article_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ArticleInput {
    pub source_id: String,
    #[serde(default)]
    pub number: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub category: String,
    pub validation_status: Option<ValidationStatus>,
}

fn check_article(conn: &Connection, a: &ArticleInput) -> AppResult<()> {
    get_source(conn, &a.source_id)?;
    if a.number.trim().is_empty() && a.title.trim().is_empty() {
        return Err(AppError::user("Indique el número o el título del artículo."));
    }
    if a.text.trim().is_empty() {
        return Err(AppError::user("Pegue el texto o un extracto del artículo, copiado de la fuente oficial."));
    }
    Ok(())
}

pub fn create_article(conn: &Connection, a: &ArticleInput) -> AppResult<LegalArticle> {
    check_article(conn, a)?;
    let id = new_id();
    let now = now_ms();
    conn.execute(
        "INSERT INTO legal_articles (id, source_id, number, title, text, category, validation_status, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
        params![
            id,
            a.source_id,
            clean_text(&a.number, 40),
            clean_text(&a.title, 300),
            clean_text(&a.text, 20_000),
            clean_text(&a.category, 80),
            a.validation_status.unwrap_or(ValidationStatus::Pending).as_str(),
            now
        ],
    )?;
    get_article(conn, &id)
}

pub fn update_article(conn: &Connection, id: &str, a: &ArticleInput) -> AppResult<LegalArticle> {
    check_article(conn, a)?;
    get_article(conn, id)?;
    conn.execute(
        "UPDATE legal_articles SET source_id = ?2, number = ?3, title = ?4, text = ?5, category = ?6,
                validation_status = ?7, updated_at = ?8 WHERE id = ?1",
        params![
            id,
            a.source_id,
            clean_text(&a.number, 40),
            clean_text(&a.title, 300),
            clean_text(&a.text, 20_000),
            clean_text(&a.category, 80),
            a.validation_status.unwrap_or(ValidationStatus::Pending).as_str(),
            now_ms()
        ],
    )?;
    get_article(conn, id)
}

pub fn delete_article(conn: &Connection, id: &str) -> AppResult<()> {
    let n = conn.execute(
        "UPDATE legal_articles SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now_ms()],
    )?;
    if n == 0 {
        return Err(AppError::NotFound("el artículo"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn article_is_pending_unless_source_and_article_validated() {
        let conn = crate::db::open_in_memory().unwrap();
        let src = create_source(
            &conn,
            &SourceInput {
                name: "Fuente de prueba".into(),
                issuer: String::new(),
                url: String::new(),
                consulted_at: String::new(),
                notes: String::new(),
                validation_status: None,
            },
        )
        .unwrap();
        let art = create_article(
            &conn,
            &ArticleInput {
                source_id: src.id.clone(),
                number: "1".into(),
                title: "Prueba".into(),
                text: "Texto de prueba".into(),
                category: String::new(),
                validation_status: Some(ValidationStatus::Validated),
            },
        )
        .unwrap();
        // La fuente no está validada: el artículo se considera pendiente.
        assert_eq!(art.validation_status, ValidationStatus::Pending);
    }

    #[test]
    fn validated_source_needs_reference() {
        let conn = crate::db::open_in_memory().unwrap();
        let err = create_source(
            &conn,
            &SourceInput {
                name: "X".into(),
                issuer: String::new(),
                url: String::new(),
                consulted_at: String::new(),
                notes: String::new(),
                validation_status: Some(ValidationStatus::Validated),
            },
        );
        assert!(err.is_err());
    }
}
