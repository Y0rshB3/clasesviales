//! Biblioteca de normativa. La carga es manual: la aplicación nunca inventa
//! legislación; lo no verificado queda como "Pendiente de validación".

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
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
    /// Al traer de nuevo una guía desde otro PDF (una edición nueva): el PDF que
    /// desde ahora abre «Ver en el PDF». Si no se indica, queda el que tenía.
    #[serde(default)]
    #[ts(optional)]
    pub resource_id: Option<String>,
}

/// Lo que pasó al guardar los artículos o secciones traídos.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportReport {
    pub source_id: String,
    /// Todos los que se guardaron o ya estaban (nuevos + actualizados + iguales).
    pub count: usize,
    /// No estaban en la fuente.
    pub added: usize,
    /// Ya estaban y su texto, título, grupo o página cambió.
    pub updated: usize,
    /// Ya estaban, idénticos.
    pub unchanged: usize,
}

/// Minúsculas y sin tildes, para reconocer el mismo título («Vía férrea» = «VIA FERREA»).
fn title_key(s: &str) -> String {
    crate::util::fold(&clean_text(s, 300))
}

/// Por dónde se reconoce que un artículo o sección ya está en la fuente: su número
/// («131», «2.1.2.6») o, si no tiene, su título (un término del glosario).
fn entry_key(number: &str, title: &str) -> String {
    let n = clean_text(number, 40);
    if n.is_empty() {
        format!("t:{}", title_key(title))
    } else {
        format!("n:{}", n.to_lowercase())
    }
}

struct Existing {
    id: String,
    title: String,
    text: String,
    category: String,
    modifications: String,
    page: Option<u32>,
    position: i64,
}

/// Guarda los artículos que el profesor eligió. Los nuevos quedan «Pendiente de validación».
///
/// Si un artículo o sección ya está en la fuente (mismo número o, sin número, mismo
/// título), **no se duplica**: se actualiza en su lugar y conserva lo que el profesor
/// le agregó (resumen, favorito, preguntas y clases que lo usan). Solo vuelve a
/// «Pendiente» si su texto cambió. Así se puede traer otra vez el mismo manual, o su
/// edición nueva, sin perder trabajo.
pub fn import_articles(conn: &mut Connection, target: &ImportTarget, drafts: &[crate::lawtext::ArticleDraft]) -> AppResult<ImportReport> {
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
    if let (Some(_), Some(pdf)) = (&target.source_id, target.resource_id.as_deref().filter(|r| !r.is_empty())) {
        tx.execute("UPDATE legal_sources SET resource_id = ?2, updated_at = ?3 WHERE id = ?1", params![source_id, pdf, now_ms()])?;
    }
    // Lo que ya hay en la fuente, por número o por título. Si algo está repetido
    // (de una versión anterior que duplicaba), vale el primero.
    let mut existing: std::collections::HashMap<String, Existing> = std::collections::HashMap::new();
    {
        let mut stmt = tx.prepare(
            "SELECT id, number, title, text, category, modifications, page, position FROM legal_articles
             WHERE source_id = ?1 AND deleted_at IS NULL ORDER BY position, created_at",
        )?;
        let rows = stmt.query_map([&source_id], |r| {
            Ok((
                r.get::<_, String>(1)?,
                Existing {
                    id: r.get(0)?,
                    title: r.get(2)?,
                    text: r.get(3)?,
                    category: r.get(4)?,
                    modifications: r.get(5)?,
                    page: r.get(6)?,
                    position: r.get::<_, Option<i64>>(7)?.unwrap_or(0),
                },
            ))
        })?;
        for row in rows {
            let (number, e) = row?;
            existing.entry(entry_key(&number, &e.title)).or_insert(e);
        }
    }
    let mut report = ImportReport { source_id: source_id.clone(), ..Default::default() };
    // Posición del anterior de la lista: uno nuevo queda justo después (orden del documento).
    let mut prev: Option<i64> = None;
    for (i, d) in drafts.iter().enumerate() {
        let name = || format!("Artículo {} ({})", if d.number.is_empty() { (i + 1).to_string() } else { d.number.clone() }, i + 1);
        let key = entry_key(&d.number, &d.title);
        if let Some(e) = existing.get(&key) {
            let title = clean_text(&d.title, 300);
            let text = clean_text(&d.text, MAX_TEXT);
            let category = clean_text(&d.category, crate::guidetext::MAX_GROUP);
            let modifications = clean_notes(&d.modifications);
            if text.trim().is_empty() {
                return Err(AppError::user(format!("{}: Pegue el texto o un extracto del artículo, copiado de la fuente oficial.", name())));
            }
            let same_text = text == e.text;
            if same_text && title == e.title && category == e.category && modifications == e.modifications && (d.page.is_none() || d.page == e.page) {
                report.unchanged += 1;
            } else {
                // El texto cambió: hay que volver a compararlo con la fuente. Lo demás no lo toca.
                tx.execute(
                    "UPDATE legal_articles SET title = ?2, text = ?3, category = ?4, modifications = ?5, page = COALESCE(?6, page),
                            validation_status = CASE WHEN ?7 THEN validation_status ELSE 'pending' END, updated_at = ?8
                     WHERE id = ?1",
                    params![e.id, title, text, category, modifications, d.page, same_text, now_ms()],
                )?;
                report.updated += 1;
            }
            prev = Some(e.position);
            continue;
        }
        let input = ArticleInput {
            source_id: source_id.clone(),
            number: d.number.clone(),
            title: d.title.clone(),
            text: d.text.clone(),
            category: d.category.clone(),
            modifications: d.modifications.clone(),
            validation_status: Some(ValidationStatus::Pending),
        };
        let at = match prev {
            Some(p) => {
                tx.execute("UPDATE legal_articles SET position = position + 1 WHERE source_id = ?1 AND position > ?2", params![source_id, p])?;
                for e in existing.values_mut().filter(|e| e.position > p) {
                    e.position += 1;
                }
                Some(p + 1)
            }
            None => None,
        };
        let saved = insert_article_at(&tx, &input, d.page, at).map_err(|e| match e {
            AppError::User(m) => AppError::user(format!("{}: {m}", name())),
            other => other,
        })?;
        let position: i64 = tx.query_row("SELECT position FROM legal_articles WHERE id = ?1", [&saved.id], |r| r.get(0))?;
        // Si la lista trae dos veces el mismo, el segundo actualiza al primero.
        existing.insert(
            key,
            Existing { id: saved.id, title: saved.title, text: saved.text, category: saved.category, modifications: saved.modifications, page: d.page, position },
        );
        prev = Some(position);
        report.added += 1;
    }
    report.count = report.added + report.updated + report.unchanged;
    tx.commit()?;
    Ok(report)
}

/// «Revisé todo»: marca como validados todos los artículos o secciones de una fuente,
/// sus infracciones y la fuente misma. Lo decide el profesor después de comparar con el
/// documento oficial; hace falta que la fuente diga de dónde salió (dirección, notas o su PDF).
pub fn validate_all(conn: &mut Connection, source_id: &str) -> AppResult<usize> {
    let s = get_source(conn, source_id)?;
    if s.url.trim().is_empty() && s.notes.trim().is_empty() && s.resource_id.is_none() {
        return Err(AppError::user("Para marcar la fuente como validada, indique su dirección web o una referencia en las notas."));
    }
    let now = now_ms();
    let tx = conn.transaction()?;
    let n = tx.execute(
        "UPDATE legal_articles SET validation_status = 'validated', updated_at = ?2
         WHERE source_id = ?1 AND deleted_at IS NULL AND validation_status <> 'validated'",
        params![source_id, now],
    )?;
    let infractions = tx.execute(
        "UPDATE infractions SET validation_status = 'validated', updated_at = ?2
         WHERE source_id = ?1 AND deleted_at IS NULL AND validation_status <> 'validated'",
        params![source_id, now],
    )?;
    tx.execute("UPDATE legal_sources SET validation_status = 'validated', updated_at = ?2 WHERE id = ?1", params![source_id, now])?;
    tx.commit()?;
    Ok(n + infractions)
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
            " AND (sin_tildes(a.number) LIKE ?{n} ESCAPE '\\' OR sin_tildes(a.title) LIKE ?{n} ESCAPE '\\' OR sin_tildes(a.text) LIKE ?{n} ESCAPE '\\'
                   OR sin_tildes(a.category) LIKE ?{n} ESCAPE '\\' OR sin_tildes(a.modifications) LIKE ?{n} ESCAPE '\\')"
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
    insert_article_at(conn, a, page, None)
}

/// Igual, en una posición dada (quien llama ya hizo el espacio) o al final.
fn insert_article_at(conn: &Connection, a: &ArticleInput, page: Option<u32>, position: Option<i64>) -> AppResult<LegalArticle> {
    check_article(conn, a)?;
    let id = new_id();
    let now = now_ms();
    conn.execute(
        "INSERT INTO legal_articles (id, source_id, number, title, text, category, validation_status, created_at, updated_at, modifications, page, position)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9, ?10,
                 COALESCE(?11, (SELECT COALESCE(MAX(position), 0) + 1 FROM legal_articles WHERE source_id = ?2)))",
        params![
            id,
            a.source_id,
            clean_text(&a.number, 40),
            clean_text(&a.title, 300),
            clean_text(&a.text, MAX_TEXT),
            clean_text(&a.category, crate::guidetext::MAX_GROUP),
            a.validation_status.unwrap_or(ValidationStatus::Pending).as_str(),
            now,
            clean_notes(&a.modifications),
            page,
            position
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
            clean_text(&a.category, crate::guidetext::MAX_GROUP),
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
            " AND (i.code = ?{m} OR sin_tildes(i.title) LIKE ?{n} ESCAPE '\\' OR sin_tildes(i.text) LIKE ?{n} ESCAPE '\\'
                   OR sin_tildes(i.explanation) LIKE ?{n} ESCAPE '\\' OR sin_tildes(i.legal_refs) LIKE ?{n} ESCAPE '\\')"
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
            resource_id: None,
        };
        // «1.10» va después de «1.9» y el glosario al final, como en el documento.
        let drafts = [draft("", "Presentación", 8), draft("1.9", "Nueve", 10), draft("1.10", "Diez", 11), draft("2", "Dos", 12), draft("", "Glosario", 117)];
        let report = import_articles(&mut conn, &target, &drafts).unwrap();
        assert_eq!((report.count, report.added, report.updated, report.unchanged), (5, 5, 0, 0));
        let source_id = report.source_id;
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

    fn guide_target(name: &str) -> ImportTarget {
        ImportTarget {
            source_id: None,
            new_source: Some(SourceInput {
                name: name.into(),
                issuer: String::new(),
                url: String::new(),
                consulted_at: String::new(),
                notes: String::new(),
                validation_status: None,
                kind: Some(SourceKind::Guide),
                resource_id: None,
            }),
            resource_id: None,
        }
    }

    fn section(number: &str, title: &str, text: &str, category: &str, page: u32) -> crate::lawtext::ArticleDraft {
        crate::lawtext::ArticleDraft { number: number.into(), title: title.into(), text: text.into(), category: category.into(), modifications: String::new(), page: Some(page) }
    }

    #[test]
    fn traer_otra_vez_la_misma_guia_no_duplica_y_conserva_el_trabajo_del_profesor() {
        let mut conn = crate::db::open_in_memory().unwrap();
        let first = [
            section("", "Presentación", "Este manual es para aprender.", "", 8),
            section("1.1", "Autoridades", "Son autoridades de tránsito…", "1. Documentos", 10),
            section("1.2", "Documentos", "Para transitar…", "1. Documentos", 11),
            section("", "Berma", "Parte de la vía junto a la calzada.", "Glosario", 118),
            section("", "Vía férrea", "Vía para trenes.", "Glosario", 125),
        ];
        assert_eq!(crate::repo::misc::home_summary(&conn).unwrap().guide_count, 0);
        let r = import_articles(&mut conn, &guide_target("Manual"), &first).unwrap();
        // Inicio ya sabe que hay una guía cargada (la lista «Para empezar»).
        assert_eq!(crate::repo::misc::home_summary(&conn).unwrap().guide_count, 1);
        let source = r.source_id.clone();
        let existing = ImportTarget { source_id: Some(source.clone()), new_source: None, resource_id: None };
        let all = |conn: &Connection| list_articles(conn, &ArticleFilter { source_id: Some(source.clone()), ..Default::default() }).unwrap();
        let ids: Vec<String> = all(&conn).iter().map(|a| a.id.clone()).collect();
        // El profesor trabaja sobre lo guardado: resumen, favorito, validado y una pregunta.
        set_summary(&conn, &ids[1], "Quién manda en la vía.", SummaryStatus::Approved).unwrap();
        set_favorite(&conn, "article", &ids[3], true).unwrap();
        validate_all(&mut conn, &source).unwrap_err(); // sin referencia no se valida
        conn.execute("UPDATE legal_sources SET notes = 'PDF oficial de la ANSV' WHERE id = ?1", [&source]).unwrap();
        assert_eq!(validate_all(&mut conn, &source).unwrap(), 5);
        assert!(all(&conn).iter().all(|a| a.validation_status == ValidationStatus::Validated));
        assert_eq!(get_source(&conn, &source).unwrap().validation_status, ValidationStatus::Validated);
        assert_eq!(validate_all(&mut conn, &source).unwrap(), 0, "la segunda vez no queda nada por marcar");

        // 1) El mismo documento otra vez: nada cambia y nada se duplica.
        let r = import_articles(&mut conn, &existing, &first).unwrap();
        assert_eq!((r.count, r.added, r.updated, r.unchanged), (5, 0, 0, 5));
        assert_eq!(all(&conn).iter().map(|a| a.id.clone()).collect::<Vec<_>>(), ids);

        // 2) Una edición nueva: 1.1 cambia de texto, 1.2 solo de grupo, hay una sección
        //    nueva en medio (1.1.1) y un término escrito con otras mayúsculas y sin tilde.
        let second = [
            section("", "Presentación", "Este manual es para aprender.", "", 8),
            section("1.1", "Autoridades", "Son autoridades de tránsito, en su orden…", "1. Documentos", 10),
            section("1.1.1", "El agente de tránsito", "Regula la circulación.", "1.1. Autoridades", 10),
            section("1.2", "Documentos", "Para transitar…", "1.2. Documentos obligatorios", 12),
            section("", "VIA FERREA", "Vía para trenes.", "Glosario", 126),
            section("", "Zona escolar", "Zona frente a un colegio.", "Glosario", 126),
        ];
        let r = import_articles(&mut conn, &existing, &second).unwrap();
        assert_eq!((r.count, r.added, r.updated, r.unchanged), (6, 2, 3, 1));
        let now = all(&conn);
        // En el orden del documento: la nueva queda después de la que la precede.
        let titles: Vec<&str> = now.iter().map(|a| a.title.as_str()).collect();
        assert_eq!(titles, ["Presentación", "Autoridades", "El agente de tránsito", "Documentos", "Berma", "VIA FERREA", "Zona escolar"]);
        let by = |t: &str| now.iter().find(|a| a.title == t).unwrap();
        // El texto cambió: vuelve a «pendiente», pero conserva el resumen y es el mismo artículo.
        let a = by("Autoridades");
        assert_eq!((a.id.as_str(), a.summary.as_str(), a.summary_status), (ids[1].as_str(), "Quién manda en la vía.", SummaryStatus::Approved));
        assert_eq!(a.validation_status, ValidationStatus::Pending);
        assert!(a.text.contains("en su orden"));
        // Solo cambió el grupo y la página: sigue validado.
        let d = by("Documentos");
        assert_eq!((d.id.as_str(), d.category.as_str(), d.page, d.validation_status), (ids[2].as_str(), "1.2. Documentos obligatorios", Some(12), ValidationStatus::Validated));
        // El que no venía esta vez sigue ahí, con su favorito.
        assert!(by("Berma").favorite);
        assert_eq!(by("VIA FERREA").id, ids[4]);
        // Los nuevos, pendientes.
        assert_eq!(by("Zona escolar").validation_status, ValidationStatus::Pending);
        assert_eq!(by("El agente de tránsito").validation_status, ValidationStatus::Pending);

        // 3) La lista trae dos veces el mismo número: el segundo actualiza al primero.
        let twice = [section("9", "Nueve", "Uno.", "", 1), section("9", "Nueve", "Dos.", "", 1)];
        let r = import_articles(&mut conn, &existing, &twice).unwrap();
        assert_eq!((r.added, r.updated), (1, 1));
        assert_eq!(all(&conn).iter().filter(|a| a.number == "9").map(|a| a.text.as_str()).collect::<Vec<_>>(), ["Dos."]);

        // 4) Un artículo borrado por el profesor no se «revive»: se guarda uno nuevo.
        delete_article(&conn, &ids[3]).unwrap();
        let r = import_articles(&mut conn, &existing, &first[3..4]).unwrap();
        assert_eq!(r.added, 1);

        // 5) Una edición nueva viene de otro PDF: «Ver en el PDF» pasa a usar ese.
        conn.execute("INSERT INTO resources (id, kind, title, rel_path, sha256, imported_at) VALUES ('pdf2', 'pdf', 'Manual 2027', 'm.pdf', 'x', 1)", []).unwrap();
        let with_pdf = ImportTarget { source_id: Some(source.clone()), new_source: None, resource_id: Some("pdf2".into()) };
        import_articles(&mut conn, &with_pdf, &first[..1]).unwrap();
        assert_eq!(get_source(&conn, &source).unwrap().resource_id.as_deref(), Some("pdf2"));
    }

    #[test]
    fn una_ley_traida_de_nuevo_actualiza_sus_articulos() {
        let mut conn = crate::db::open_in_memory().unwrap();
        let law = |text: &str| crate::lawtext::ArticleDraft {
            number: "131".into(),
            title: "Multas".into(),
            text: text.into(),
            category: String::new(),
            modifications: "Modificado por la Ley 1383 de 2010".into(),
            page: None,
        };
        let mut target = guide_target("Ley 769 de 2002");
        target.new_source.as_mut().unwrap().kind = Some(SourceKind::Law);
        let r = import_articles(&mut conn, &target, &[law("Texto de 2002.")]).unwrap();
        let existing = ImportTarget { source_id: Some(r.source_id.clone()), new_source: None, resource_id: None };
        let r2 = import_articles(&mut conn, &existing, &[law("Texto vigente.")]).unwrap();
        assert_eq!((r2.added, r2.updated, r2.unchanged), (0, 1, 0));
        let list = list_articles(&conn, &ArticleFilter { source_id: Some(r.source_id), ..Default::default() }).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].text, "Texto vigente.");
    }

    #[test]
    fn se_busca_sin_importar_tildes_ni_mayusculas() {
        let mut conn = crate::db::open_in_memory().unwrap();
        let drafts = [
            section("2.1.3.1", "Señales de tránsito", "Las SEÑALES reglamentarias indican prohibiciones.", "2.1.3. Señalización vial", 52),
            section("2.1.4.2", "Revisión preoperacional", "Antes de salir revise el vehículo.", "2.1.4. El vehículo", 65),
            section("", "Vía férrea", "Vía diseñada para el tránsito de trenes.", "Glosario", 125),
        ];
        let source = import_articles(&mut conn, &guide_target("Manual"), &drafts).unwrap().source_id;
        let find = |q: &str| -> Vec<String> {
            list_articles(&conn, &ArticleFilter { source_id: Some(source.clone()), search: Some(q.into()), ..Default::default() }).unwrap().into_iter().map(|a| a.title).collect()
        };
        assert_eq!(find("senales de transito"), ["Señales de tránsito"]);
        assert_eq!(find("SEÑALES"), ["Señales de tránsito"]);
        assert_eq!(find("señalizacion"), ["Señales de tránsito"], "también en el nombre del grupo");
        assert_eq!(find("vehiculo"), ["Revisión preoperacional"]);
        assert_eq!(find("via ferrea"), ["Vía férrea"]);
        assert_eq!(find("Revisión"), ["Revisión preoperacional"]);
        assert_eq!(find("2.1.4"), ["Revisión preoperacional"]);
        // Los comodines de SQL siguen siendo texto normal.
        assert!(find("100%").is_empty() && find("_").is_empty());
        assert_eq!(crate::util::fold("ÁRBOL, Ñandú y pingüino"), "arbol, nandu y pinguino");
    }
}
