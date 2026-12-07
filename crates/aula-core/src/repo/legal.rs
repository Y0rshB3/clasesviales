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
                (SELECT count(*) FROM legal_articles a WHERE a.source_id = s.id AND a.deleted_at IS NULL),
                (SELECT count(*) FROM infractions i WHERE i.source_id = s.id AND i.deleted_at IS NULL),
                s.kind, (SELECT r.id FROM resources r WHERE r.id = s.resource_id AND r.deleted_at IS NULL)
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
            infraction_count: r.get(8)?,
            kind: SourceKind::parse(&r.get::<_, String>(9)?),
            resource_id: r.get(10)?,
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
    /// Norma o guía de estudio. Al editar, si no se indica, queda como estaba.
    #[serde(default)]
    #[ts(optional)]
    pub kind: Option<SourceKind>,
    /// El PDF en Materiales de donde se trajo. Al editar, si no se indica, queda como estaba.
    #[serde(default)]
    #[ts(optional)]
    pub resource_id: Option<String>,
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
        "INSERT INTO legal_sources (id, name, issuer, url, consulted_at, notes, validation_status, created_at, updated_at, kind, resource_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9, ?10)",
        params![
            id,
            clean_text(&s.name, 200),
            clean_text(&s.issuer, 200),
            s.url.trim(),
            clean_text(&s.consulted_at, 20),
            clean_text(&s.notes, 4000),
            s.validation_status.unwrap_or(ValidationStatus::Pending).as_str(),
            now,
            s.kind.unwrap_or_default().as_str(),
            s.resource_id.as_deref().filter(|r| !r.is_empty())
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
                validation_status = ?7, updated_at = ?8, kind = COALESCE(?9, kind), resource_id = COALESCE(?10, resource_id) WHERE id = ?1",
        params![
            id,
            clean_text(&s.name, 200),
            clean_text(&s.issuer, 200),
            s.url.trim(),
            clean_text(&s.consulted_at, 20),
            clean_text(&s.notes, 4000),
            s.validation_status.unwrap_or(ValidationStatus::Pending).as_str(),
            now_ms(),
            s.kind.map(|k| k.as_str()),
            s.resource_id.as_deref().filter(|r| !r.is_empty())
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
    conn.execute("UPDATE infractions SET deleted_at = ?2 WHERE source_id = ?1 AND deleted_at IS NULL", params![id, now])?;
    Ok(())
}

const ARTICLE_SELECT: &str = "
    SELECT a.id, a.source_id, s.name, a.number, a.title, a.text, a.category,
           CASE WHEN a.validation_status = 'validated' AND s.validation_status = 'validated' THEN 'validated' ELSE 'pending' END,
           (SELECT count(*) FROM question_articles qa JOIN questions q ON q.id = qa.question_id
             WHERE qa.article_id = a.id AND q.deleted_at IS NULL),
           a.summary, a.summary_status, a.modifications, a.favorite, s.kind, a.page,
           (SELECT r.id FROM resources r WHERE r.id = s.resource_id AND r.deleted_at IS NULL)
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
        modifications: r.get(11)?,
        favorite: r.get::<_, i64>(12)? != 0,
        source_kind: SourceKind::parse(&r.get::<_, String>(13)?),
        page: r.get(14)?,
        pdf_id: r.get(15)?,
    })
}

/// Notas de modificación: una por línea, sin repetir ni vacías.
fn clean_notes(s: &str) -> String {
    let mut out: Vec<String> = vec![];
    for l in s.lines().map(|l| clean_text(l, 600)).filter(|l| !l.is_empty()) {
        if !out.contains(&l) && out.len() < 30 {
            out.push(l);
        }
    }
    out.join("\n")
}

/// Marca o desmarca un artículo o una infracción como favorito.
pub fn set_favorite(conn: &Connection, entity: &str, id: &str, favorite: bool) -> AppResult<()> {
    let table = match entity {
        "article" => "legal_articles",
        "infraction" => "infractions",
        _ => return Err(AppError::user("Tipo de elemento no válido.")),
    };
    let n = conn.execute(&format!("UPDATE {table} SET favorite = ?2 WHERE id = ?1 AND deleted_at IS NULL"), params![id, favorite as i64])?;
    if n == 0 {
        return Err(AppError::NotFound("el elemento"));
    }
    Ok(())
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
            modifications: d.modifications.clone(),
            validation_status: Some(ValidationStatus::Pending),
        };
        insert_article(&tx, &input, d.page).map_err(|e| match e {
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
    /// Solo los favoritos.
    #[serde(default)]
    pub favorites: bool,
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
            " AND (a.number LIKE ?{n} ESCAPE '\\' OR a.title LIKE ?{n} ESCAPE '\\' OR a.text LIKE ?{n} ESCAPE '\\' OR a.category LIKE ?{n} ESCAPE '\\'
                   OR a.modifications LIKE ?{n} ESCAPE '\\')"
        ));
    }
    if f.favorites {
        sql.push_str(" AND a.favorite = 1");
    }
    // Las guías, en el orden del documento; las normas, por número de artículo.
    sql.push_str(" ORDER BY s.name COLLATE NOCASE, CASE WHEN s.kind = 'guide' THEN a.position END, CAST(a.number AS INTEGER), a.number");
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
    /// Cómo se actualizó, una nota por línea.
    #[serde(default)]
    pub modifications: String,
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

/// Largo máximo del texto de un artículo o una sección (una sección de una guía
/// puede tener varias páginas).
const MAX_TEXT: usize = 120_000;

pub fn create_article(conn: &Connection, a: &ArticleInput) -> AppResult<LegalArticle> {
    insert_article(conn, a, None)
}

/// Guarda un artículo al final de su fuente, con la página del PDF si se conoce.
fn insert_article(conn: &Connection, a: &ArticleInput, page: Option<u32>) -> AppResult<LegalArticle> {
    check_article(conn, a)?;
    let id = new_id();
    let now = now_ms();
    conn.execute(
        "INSERT INTO legal_articles (id, source_id, number, title, text, category, validation_status, created_at, updated_at, modifications, page, position)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9, ?10,
                 (SELECT COALESCE(MAX(position), 0) + 1 FROM legal_articles WHERE source_id = ?2))",
        params![
            id,
            a.source_id,
            clean_text(&a.number, 40),
            clean_text(&a.title, 300),
            clean_text(&a.text, MAX_TEXT),
            clean_text(&a.category, 80),
            a.validation_status.unwrap_or(ValidationStatus::Pending).as_str(),
            now,
            clean_notes(&a.modifications),
            page
        ],
    )?;
    get_article(conn, &id)
}

pub fn update_article(conn: &Connection, id: &str, a: &ArticleInput) -> AppResult<LegalArticle> {
    check_article(conn, a)?;
    get_article(conn, id)?;
    conn.execute(
        "UPDATE legal_articles SET source_id = ?2, number = ?3, title = ?4, text = ?5, category = ?6,
                validation_status = ?7, updated_at = ?8, modifications = ?9 WHERE id = ?1",
        params![
            id,
            a.source_id,
            clean_text(&a.number, 40),
            clean_text(&a.title, 300),
            clean_text(&a.text, MAX_TEXT),
            clean_text(&a.category, 80),
            a.validation_status.unwrap_or(ValidationStatus::Pending).as_str(),
            now_ms(),
            clean_notes(&a.modifications)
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

// ---------------------------------------------------------------------------
// Infracciones
// ---------------------------------------------------------------------------

const INFRACTION_SELECT: &str = "
    SELECT i.id, i.source_id, s.name, i.code, i.title, i.text, i.smldv, i.uvb, i.immobilization, i.legal_refs,
           i.explanation, i.modifications, i.favorite,
           CASE WHEN i.validation_status = 'validated' AND s.validation_status = 'validated' THEN 'validated' ELSE 'pending' END
    FROM infractions i JOIN legal_sources s ON s.id = i.source_id
    WHERE i.deleted_at IS NULL AND s.deleted_at IS NULL";

fn infraction_row(r: &rusqlite::Row) -> rusqlite::Result<Infraction> {
    Ok(Infraction {
        id: r.get(0)?,
        source_id: r.get(1)?,
        source_name: r.get(2)?,
        code: r.get(3)?,
        title: r.get(4)?,
        text: r.get(5)?,
        smldv: r.get(6)?,
        uvb: r.get(7)?,
        immobilization: r.get::<_, i64>(8)? != 0,
        legal_refs: r.get(9)?,
        explanation: r.get(10)?,
        modifications: r.get(11)?,
        favorite: r.get::<_, i64>(12)? != 0,
        validation_status: ValidationStatus::parse(&r.get::<_, String>(13)?),
    })
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct InfractionFilter {
    pub source_id: Option<String>,
    pub search: Option<String>,
    #[serde(default)]
    pub favorites: bool,
}

pub fn list_infractions(conn: &Connection, f: &InfractionFilter) -> AppResult<Vec<Infraction>> {
    let mut sql = INFRACTION_SELECT.to_string();
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = vec![];
    if let Some(s) = &f.source_id {
        args.push(Box::new(s.clone()));
        sql.push_str(&format!(" AND i.source_id = ?{}", args.len()));
    }
    if let Some(s) = f.search.as_ref().filter(|s| !s.trim().is_empty()) {
        // «C11», «c 11» y «C.11» encuentran la misma infracción.
        let compact: String = s.chars().filter(|c| c.is_alphanumeric()).collect();
        args.push(Box::new(super::classes::like_pattern(s)));
        let n = args.len();
        args.push(Box::new(compact.to_uppercase()));
        let m = args.len();
        sql.push_str(&format!(
            " AND (i.code = ?{m} OR i.title LIKE ?{n} ESCAPE '\\' OR i.text LIKE ?{n} ESCAPE '\\' OR i.explanation LIKE ?{n} ESCAPE '\\'
                   OR i.legal_refs LIKE ?{n} ESCAPE '\\')"
        ));
    }
    if f.favorites {
        sql.push_str(" AND i.favorite = 1");
    }
    sql.push_str(" ORDER BY s.name COLLATE NOCASE, substr(i.code, 1, 1), CAST(substr(i.code, 2) AS INTEGER), i.code");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), infraction_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn get_infraction(conn: &Connection, id: &str) -> AppResult<Infraction> {
    conn.query_row(&format!("{INFRACTION_SELECT} AND i.id = ?1"), [id], infraction_row)
        .optional()?
        .ok_or(AppError::NotFound("la infracción"))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct InfractionInput {
    pub source_id: String,
    pub code: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub text: String,
    pub smldv: Option<f64>,
    pub uvb: Option<f64>,
    #[serde(default)]
    pub immobilization: bool,
    #[serde(default)]
    pub legal_refs: String,
    #[serde(default)]
    pub explanation: String,
    #[serde(default)]
    pub modifications: String,
    pub validation_status: Option<ValidationStatus>,
}

/// «c.11», «C 11» → «C11».
fn clean_code(code: &str) -> String {
    code.chars().filter(|c| c.is_alphanumeric()).take(12).collect::<String>().to_uppercase()
}

fn check_infraction(conn: &Connection, i: &InfractionInput) -> AppResult<()> {
    get_source(conn, &i.source_id)?;
    if clean_code(&i.code).is_empty() {
        return Err(AppError::user("Indique el código de la infracción (por ejemplo, C11)."));
    }
    if i.title.trim().is_empty() && i.text.trim().is_empty() {
        return Err(AppError::user("Pegue el texto de la infracción, copiado de la fuente oficial."));
    }
    for v in [i.smldv, i.uvb].into_iter().flatten() {
        if !(0.0..=100_000.0).contains(&v) {
            return Err(AppError::user("La multa debe ser un número positivo."));
        }
    }
    Ok(())
}

fn infraction_params(i: &InfractionInput) -> (String, String, String, String, String, String, String) {
    let text = clean_text(&i.text, 20_000);
    let title = clean_text(&i.title, 400);
    let title = if title.is_empty() { text.lines().next().unwrap_or("").chars().take(300).collect() } else { title };
    (
        clean_code(&i.code),
        title,
        text,
        clean_text(&i.legal_refs, 300),
        clean_text(&i.explanation, 8000),
        clean_notes(&i.modifications),
        i.validation_status.unwrap_or(ValidationStatus::Pending).as_str().to_string(),
    )
}

pub fn create_infraction(conn: &Connection, i: &InfractionInput) -> AppResult<Infraction> {
    check_infraction(conn, i)?;
    let (code, title, text, refs, explanation, mods, status) = infraction_params(i);
    let id = new_id();
    conn.execute(
        "INSERT INTO infractions (id, source_id, code, title, text, smldv, uvb, immobilization, legal_refs, explanation,
                                  modifications, validation_status, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)",
        params![id, i.source_id, code, title, text, i.smldv, i.uvb, i.immobilization as i64, refs, explanation, mods, status, now_ms()],
    )?;
    get_infraction(conn, &id)
}

pub fn update_infraction(conn: &Connection, id: &str, i: &InfractionInput) -> AppResult<Infraction> {
    check_infraction(conn, i)?;
    get_infraction(conn, id)?;
    let (code, title, text, refs, explanation, mods, status) = infraction_params(i);
    conn.execute(
        "UPDATE infractions SET source_id = ?2, code = ?3, title = ?4, text = ?5, smldv = ?6, uvb = ?7, immobilization = ?8,
                legal_refs = ?9, explanation = ?10, modifications = ?11, validation_status = ?12, updated_at = ?13 WHERE id = ?1",
        params![id, i.source_id, code, title, text, i.smldv, i.uvb, i.immobilization as i64, refs, explanation, mods, status, now_ms()],
    )?;
    get_infraction(conn, id)
}

pub fn delete_infraction(conn: &Connection, id: &str) -> AppResult<()> {
    let n = conn.execute("UPDATE infractions SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL", params![id, now_ms()])?;
    if n == 0 {
        return Err(AppError::NotFound("la infracción"));
    }
    Ok(())
}

/// Guarda las infracciones que el profesor eligió. Si el código ya existe en esa
/// fuente, se actualiza su texto y su multa (se conservan su explicación y favorito).
/// Todas quedan «Pendiente de validación».
pub fn import_infractions(conn: &mut Connection, target: &ImportTarget, drafts: &[crate::lawtext::InfractionDraft]) -> AppResult<(String, usize)> {
    if drafts.is_empty() {
        return Err(AppError::user("Marque al menos una infracción."));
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
    for d in drafts.iter().take(crate::lawtext::MAX_DRAFTS) {
        let existing: Option<(String, String, String)> = tx
            .query_row(
                "SELECT id, explanation, legal_refs FROM infractions WHERE source_id = ?1 AND code = ?2 AND deleted_at IS NULL",
                params![source_id, clean_code(&d.code)],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let input = InfractionInput {
            source_id: source_id.clone(),
            code: d.code.clone(),
            title: d.title.clone(),
            text: d.text.clone(),
            smldv: d.smldv,
            uvb: d.uvb,
            immobilization: d.immobilization,
            legal_refs: existing.as_ref().map(|e| e.2.clone()).unwrap_or_default(),
            explanation: existing.as_ref().map(|e| e.1.clone()).unwrap_or_default(),
            modifications: d.modifications.clone(),
            validation_status: Some(ValidationStatus::Pending),
        };
        match existing {
            Some((id, _, _)) => update_infraction(&tx, &id, &input)?,
            None => create_infraction(&tx, &input)?,
        };
        n += 1;
    }
    tx.commit()?;
    Ok((source_id, n))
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
                kind: None,
                resource_id: None,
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
                modifications: String::new(),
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
                kind: None,
                resource_id: None,
            },
        );
        assert!(err.is_err());
    }

    #[test]
    fn guide_sections_keep_document_order_page_and_pdf() {
        use crate::lawtext::ArticleDraft;
        let mut conn = crate::db::open_in_memory().unwrap();
        let draft = |number: &str, title: &str, page: u32| ArticleDraft {
            number: number.into(),
            title: title.into(),
            text: format!("Texto de {title}."),
            category: String::new(),
            modifications: String::new(),
            page: Some(page),
        };
        let target = ImportTarget {
            source_id: None,
            new_source: Some(SourceInput {
                name: "Manual de referencia".into(),
                issuer: String::new(),
                url: String::new(),
                consulted_at: String::new(),
                notes: String::new(),
                validation_status: Some(ValidationStatus::Validated),
                kind: Some(SourceKind::Guide),
                resource_id: Some("pdf-que-no-existe".into()),
            }),
        };
        // «1.10» va después de «1.9» y el glosario al final, como en el documento.
        let drafts = [draft("", "Presentación", 8), draft("1.9", "Nueve", 10), draft("1.10", "Diez", 11), draft("2", "Dos", 12), draft("", "Glosario", 117)];
        let (source_id, n) = import_articles(&mut conn, &target, &drafts).unwrap();
        assert_eq!(n, 5);
        let src = get_source(&conn, &source_id).unwrap();
        assert_eq!(src.kind, SourceKind::Guide);
        // Lo traído queda pendiente; el PDF borrado no se ofrece.
        assert_eq!(src.validation_status, ValidationStatus::Pending);
        assert_eq!(src.resource_id, None);
        let list = list_articles(&conn, &ArticleFilter { source_id: Some(source_id.clone()), ..Default::default() }).unwrap();
        let rows: Vec<(String, String, Option<i32>)> = list.iter().map(|a| (a.label(), a.title.clone(), a.page)).collect();
        assert_eq!(
            rows,
            [
                ("".to_string(), "Presentación".to_string(), Some(8)),
                ("Sección 1.9".into(), "Nueve".into(), Some(10)),
                ("Sección 1.10".into(), "Diez".into(), Some(11)),
                ("Capítulo 2".into(), "Dos".into(), Some(12)),
                ("".into(), "Glosario".into(), Some(117)),
            ]
        );
        // Una sección agregada a mano va al final; editar la fuente no cambia su tipo.
        let extra = create_article(&conn, &ArticleInput { source_id: source_id.clone(), number: "5".into(), title: "Nota del profesor".into(), text: "Algo más.".into(), category: String::new(), modifications: String::new(), validation_status: None }).unwrap();
        assert_eq!(extra.page, None);
        let s = update_source(&conn, &source_id, &SourceInput { name: "Manual".into(), issuer: String::new(), url: String::new(), consulted_at: String::new(), notes: String::new(), validation_status: None, kind: None, resource_id: None }).unwrap();
        assert_eq!(s.kind, SourceKind::Guide);
        let last = list_articles(&conn, &ArticleFilter { source_id: Some(source_id), ..Default::default() }).unwrap().pop().unwrap();
        assert_eq!(last.title, "Nota del profesor");
        // Una sección larga (varias páginas) no se corta.
        let long = "Texto largo. ".repeat(4000);
        let a = create_article(&conn, &ArticleInput { source_id: s.id, number: "6".into(), title: "Larga".into(), text: long.clone(), category: String::new(), modifications: String::new(), validation_status: None }).unwrap();
        assert_eq!(a.text, long.trim());
    }
}
