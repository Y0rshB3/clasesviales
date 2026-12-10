//! Módulos, clases, bloques y su contenido.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{AppError, AppResult};
use crate::models::*;
use crate::util::{clean_text, new_id, now_ms};

// ---------- Módulos ----------

pub fn list_modules(conn: &Connection) -> AppResult<Vec<Module>> {
    let mut stmt = conn.prepare(
        "SELECT m.id, m.name, m.description, m.position, m.updated_at,
                (SELECT count(*) FROM classes c WHERE c.module_id = m.id AND c.deleted_at IS NULL AND c.is_template = 0)
         FROM modules m WHERE m.deleted_at IS NULL ORDER BY m.position, m.name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Module {
            id: r.get(0)?,
            name: r.get(1)?,
            description: r.get(2)?,
            position: r.get(3)?,
            updated_at: r.get(4)?,
            class_count: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn create_module(conn: &Connection, name: &str, description: &str) -> AppResult<Module> {
    let name = clean_text(name, 120);
    if name.is_empty() {
        return Err(AppError::user("Escriba un nombre para el módulo."));
    }
    let id = new_id();
    let now = now_ms();
    let position: i32 =
        conn.query_row("SELECT coalesce(max(position), -1) + 1 FROM modules", [], |r| r.get(0))?;
    conn.execute(
        "INSERT INTO modules (id, name, description, position, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![id, name, clean_text(description, 2000), position, now],
    )?;
    get_module(conn, &id)
}

pub fn get_module(conn: &Connection, id: &str) -> AppResult<Module> {
    list_modules(conn)?
        .into_iter()
        .find(|m| m.id == id)
        .ok_or(AppError::NotFound("el módulo"))
}

pub fn update_module(conn: &Connection, id: &str, name: &str, description: &str) -> AppResult<Module> {
    let name = clean_text(name, 120);
    if name.is_empty() {
        return Err(AppError::user("El módulo necesita un nombre."));
    }
    let n = conn.execute(
        "UPDATE modules SET name = ?2, description = ?3, updated_at = ?4 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, name, clean_text(description, 2000), now_ms()],
    )?;
    if n == 0 {
        return Err(AppError::NotFound("el módulo"));
    }
    get_module(conn, id)
}

/// Envía el módulo y sus clases a la papelera (con la misma marca de tiempo,
/// para poder restaurarlos juntos).
pub fn delete_module(conn: &Connection, id: &str) -> AppResult<()> {
    let now = now_ms();
    let n = conn.execute(
        "UPDATE modules SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now],
    )?;
    if n == 0 {
        return Err(AppError::NotFound("el módulo"));
    }
    conn.execute(
        "UPDATE classes SET deleted_at = ?2 WHERE module_id = ?1 AND deleted_at IS NULL",
        params![id, now],
    )?;
    Ok(())
}

// ---------- Clases ----------

const CLASS_SUMMARY_SQL: &str = "
    SELECT c.id, c.module_id, m.name, c.title, c.target_minutes, c.is_template, c.updated_at, c.last_opened_at,
           (SELECT count(*) FROM class_blocks b WHERE b.class_id = c.id),
           (SELECT coalesce(sum(b.planned_minutes), 0) FROM class_blocks b WHERE b.class_id = c.id),
           (SELECT count(*) FROM block_items i JOIN class_blocks b ON b.id = i.block_id WHERE b.class_id = c.id)
    FROM classes c LEFT JOIN modules m ON m.id = c.module_id
    WHERE c.deleted_at IS NULL";

fn class_summary_row(r: &rusqlite::Row) -> rusqlite::Result<ClassSummary> {
    Ok(ClassSummary {
        id: r.get(0)?,
        module_id: r.get(1)?,
        module_name: r.get(2)?,
        title: r.get(3)?,
        target_minutes: r.get(4)?,
        is_template: r.get::<_, i32>(5)? != 0,
        updated_at: r.get(6)?,
        last_opened_at: r.get(7)?,
        block_count: r.get(8)?,
        planned_minutes: r.get(9)?,
        item_count: r.get(10)?,
    })
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ClassFilter {
    pub module_id: Option<String>,
    #[serde(default)]
    pub templates: bool,
    pub search: Option<String>,
}

pub fn list_classes(conn: &Connection, filter: &ClassFilter) -> AppResult<Vec<ClassSummary>> {
    let mut sql = format!("{CLASS_SUMMARY_SQL} AND c.is_template = ?1");
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(filter.templates as i32)];
    if let Some(m) = &filter.module_id {
        sql.push_str(" AND c.module_id = ?2");
        args.push(Box::new(m.clone()));
    }
    if let Some(s) = filter.search.as_ref().filter(|s| !s.trim().is_empty()) {
        sql.push_str(&format!(" AND sin_tildes(c.title) LIKE ?{} ESCAPE '\\'", args.len() + 1));
        args.push(Box::new(like_pattern(s)));
    }
    sql.push_str(" AND (c.module_id IS NULL OR m.deleted_at IS NULL) ORDER BY c.title COLLATE NOCASE");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), class_summary_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn recent_classes(conn: &Connection, limit: usize) -> AppResult<Vec<ClassSummary>> {
    let sql = format!(
        "{CLASS_SUMMARY_SQL} AND c.is_template = 0 AND (c.module_id IS NULL OR m.deleted_at IS NULL)
         ORDER BY max(coalesce(c.last_opened_at, 0), c.updated_at) DESC LIMIT {limit}"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], class_summary_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Patrón de búsqueda «contiene», sin importar mayúsculas ni tildes («senales» encuentra
/// «Señales»). Se compara con `sin_tildes(columna) LIKE ? ESCAPE '\\'`.
pub fn like_pattern(s: &str) -> String {
    let escaped = crate::util::fold(s.trim()).replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    format!("%{escaped}%")
}

pub fn builtin_templates() -> Vec<ClassTemplate> {
    use BlockKind::*;
    let b = |title: &str, kind, m| TemplateBlock { title: title.into(), kind, planned_minutes: m };
    vec![
        ClassTemplate {
            id: "builtin:90".into(),
            name: "Clase teórica estándar (90 min)".into(),
            target_minutes: 90,
            builtin: true,
            blocks: vec![
                b("Bienvenida y repaso", Intro, 10),
                b("Tema principal, parte 1", Content, 25),
                b("Video", Video, 10),
                b("Pausa", Break, 5),
                b("Tema principal, parte 2", Content, 20),
                b("Preguntas con celular", Quiz, 15),
                b("Cierre y resumen", Closing, 5),
            ],
        },
        ClassTemplate {
            id: "builtin:60".into(),
            name: "Clase corta (60 min)".into(),
            target_minutes: 60,
            builtin: true,
            blocks: vec![
                b("Bienvenida y repaso", Intro, 5),
                b("Tema principal", Content, 25),
                b("Video", Video, 10),
                b("Preguntas con celular", Quiz, 15),
                b("Cierre", Closing, 5),
            ],
        },
        ClassTemplate {
            id: "builtin:empty".into(),
            name: "Clase en blanco".into(),
            target_minutes: 90,
            builtin: true,
            blocks: vec![b("Parte 1", Content, 30)],
        },
    ]
}

pub fn list_templates(conn: &Connection) -> AppResult<Vec<ClassTemplate>> {
    let mut out = builtin_templates();
    let user = list_classes(conn, &ClassFilter { templates: true, ..Default::default() })?;
    for t in user {
        let detail = get_class(conn, &t.id)?;
        out.push(ClassTemplate {
            id: t.id,
            name: t.title,
            target_minutes: t.target_minutes,
            builtin: false,
            blocks: detail
                .blocks
                .iter()
                .map(|b| TemplateBlock { title: b.title.clone(), kind: b.kind, planned_minutes: b.planned_minutes })
                .collect(),
        });
    }
    Ok(out)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NewClass {
    pub module_id: Option<String>,
    pub title: String,
    pub target_minutes: Option<i32>,
    /// Id de plantilla (`builtin:90`, … o una clase plantilla). Las plantillas del
    /// profesor se copian con su contenido.
    pub template_id: Option<String>,
}

pub fn create_class(conn: &mut Connection, input: &NewClass) -> AppResult<ClassDetail> {
    let title = clean_text(&input.title, 160);
    if title.is_empty() {
        return Err(AppError::user("Escriba un nombre para la clase."));
    }
    if let Some(m) = &input.module_id {
        get_module(conn, m)?;
    }
    let template_id = input.template_id.clone().unwrap_or_else(|| "builtin:90".into());
    // Plantilla del profesor: se duplica completa (con materiales y preguntas).
    if !template_id.starts_with("builtin:") {
        let copy = duplicate_class(conn, &template_id, false, Some(&title))?;
        conn.execute(
            "UPDATE classes SET module_id = ?2 WHERE id = ?1",
            params![copy.id, input.module_id],
        )?;
        if let Some(t) = input.target_minutes {
            conn.execute("UPDATE classes SET target_minutes = ?2 WHERE id = ?1", params![copy.id, t])?;
        }
        return get_class(conn, &copy.id);
    }
    let template = builtin_templates()
        .into_iter()
        .find(|t| t.id == template_id)
        .ok_or(AppError::NotFound("la plantilla"))?;
    let target = input.target_minutes.unwrap_or(template.target_minutes).clamp(10, 600);
    let id = new_id();
    let now = now_ms();
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO classes (id, module_id, title, target_minutes, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![id, input.module_id, title, target, now],
    )?;
    // Si la duración elegida difiere de la plantilla, los minutos se escalan.
    let scale = target as f64 / template.target_minutes as f64;
    let mut blocks = template.blocks.clone();
    if (scale - 1.0).abs() > f64::EPSILON {
        for b in blocks.iter_mut() {
            b.planned_minutes = ((b.planned_minutes as f64 * scale).round() as i32).max(1);
        }
        let diff = target - blocks.iter().map(|b| b.planned_minutes).sum::<i32>();
        if let Some(biggest) = blocks.iter_mut().max_by_key(|b| b.planned_minutes) {
            biggest.planned_minutes = (biggest.planned_minutes + diff).max(1);
        }
    }
    for (pos, b) in blocks.iter().enumerate() {
        tx.execute(
            "INSERT INTO class_blocks (id, class_id, title, kind, planned_minutes, position) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![new_id(), id, b.title, b.kind.as_str(), b.planned_minutes, pos as i32],
        )?;
    }
    tx.commit()?;
    get_class(conn, &id)
}

pub fn get_class(conn: &Connection, id: &str) -> AppResult<ClassDetail> {
    let row = conn
        .query_row(
            "SELECT c.id, c.module_id, m.name, c.title, c.target_minutes, c.is_template, c.notes, c.updated_at
             FROM classes c LEFT JOIN modules m ON m.id = c.module_id WHERE c.id = ?1 AND c.deleted_at IS NULL",
            [id],
            |r| {
                Ok(ClassDetail {
                    id: r.get(0)?,
                    module_id: r.get(1)?,
                    module_name: r.get(2)?,
                    title: r.get(3)?,
                    target_minutes: r.get(4)?,
                    is_template: r.get::<_, i32>(5)? != 0,
                    notes: r.get(6)?,
                    updated_at: r.get(7)?,
                    blocks: vec![],
                })
            },
        )
        .optional()?;
    let mut detail = row.ok_or(AppError::NotFound("la clase"))?;
    let mut stmt = conn.prepare(
        "SELECT id, title, kind, planned_minutes, notes, position FROM class_blocks WHERE class_id = ?1 ORDER BY position",
    )?;
    let blocks: Vec<Block> = stmt
        .query_map([id], |r| {
            Ok(Block {
                id: r.get(0)?,
                title: r.get(1)?,
                kind: BlockKind::parse(&r.get::<_, String>(2)?),
                planned_minutes: r.get(3)?,
                notes: r.get(4)?,
                position: r.get(5)?,
                items: vec![],
            })
        })?
        .collect::<Result<_, _>>()?;
    detail.blocks = blocks;
    for block in detail.blocks.iter_mut() {
        block.items = list_items(conn, &block.id)?;
    }
    Ok(detail)
}

fn list_items(conn: &Connection, block_id: &str) -> AppResult<Vec<BlockItem>> {
    let mut stmt = conn.prepare(
        "SELECT id, item_type, resource_id, question_id, article_id, page_from, page_to, position
         FROM block_items WHERE block_id = ?1 ORDER BY position",
    )?;
    let raw: Vec<(String, String, Option<String>, Option<String>, Option<String>, Option<i32>, Option<i32>, i32)> = stmt
        .query_map([block_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut items = Vec::with_capacity(raw.len());
    for (id, item_type, rid, qid, aid, page_from, page_to, position) in raw {
        let item_type = match item_type.as_str() {
            "question" => ItemType::Question,
            "article" => ItemType::Article,
            _ => ItemType::Resource,
        };
        // Un elemento cuyo material o pregunta está en la papelera no se muestra.
        let resource = match &rid {
            Some(r) => super::resources::get_resource(conn, r).ok(),
            None => None,
        };
        let question = match &qid {
            Some(q) => super::questions::get_question(conn, q).ok(),
            None => None,
        };
        let article = match &aid {
            Some(a) => super::legal::get_article(conn, a).ok(),
            None => None,
        };
        if resource.is_none() && question.is_none() && article.is_none() {
            continue;
        }
        items.push(BlockItem { id, item_type, position, page_from, page_to, resource, question, article });
    }
    Ok(items)
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ClassPatch {
    pub title: Option<String>,
    /// `Some(None)` no se distingue en JSON: use `clearModule` para quitar el módulo.
    pub module_id: Option<String>,
    #[serde(default)]
    pub clear_module: bool,
    pub target_minutes: Option<i32>,
    pub notes: Option<String>,
}

pub fn update_class(conn: &Connection, id: &str, patch: &ClassPatch) -> AppResult<ClassDetail> {
    get_class(conn, id)?;
    let now = now_ms();
    if let Some(t) = &patch.title {
        let t = clean_text(t, 160);
        if t.is_empty() {
            return Err(AppError::user("La clase necesita un nombre."));
        }
        conn.execute("UPDATE classes SET title = ?2, updated_at = ?3 WHERE id = ?1", params![id, t, now])?;
    }
    if let Some(m) = &patch.module_id {
        get_module(conn, m)?;
        conn.execute("UPDATE classes SET module_id = ?2, updated_at = ?3 WHERE id = ?1", params![id, m, now])?;
    } else if patch.clear_module {
        conn.execute("UPDATE classes SET module_id = NULL, updated_at = ?2 WHERE id = ?1", params![id, now])?;
    }
    if let Some(t) = patch.target_minutes {
        conn.execute(
            "UPDATE classes SET target_minutes = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, t.clamp(10, 600), now],
        )?;
    }
    if let Some(n) = &patch.notes {
        conn.execute(
            "UPDATE classes SET notes = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, clean_text(n, 20_000), now],
        )?;
    }
    get_class(conn, id)
}

pub fn touch_class_opened(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute("UPDATE classes SET last_opened_at = ?2 WHERE id = ?1", params![id, now_ms()])?;
    Ok(())
}

pub fn delete_class(conn: &Connection, id: &str) -> AppResult<()> {
    let n = conn.execute(
        "UPDATE classes SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now_ms()],
    )?;
    if n == 0 {
        return Err(AppError::NotFound("la clase"));
    }
    Ok(())
}

/// Duplica una clase completa. Con `as_template` la copia queda como plantilla.
pub fn duplicate_class(
    conn: &mut Connection,
    id: &str,
    as_template: bool,
    new_title: Option<&str>,
) -> AppResult<ClassDetail> {
    let src = get_class(conn, id)?;
    let new_class_id = new_id();
    let now = now_ms();
    let title = match new_title {
        Some(t) => clean_text(t, 160),
        None if as_template => src.title.clone(),
        None => format!("{} (copia)", src.title),
    };
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO classes (id, module_id, title, target_minutes, is_template, notes, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![
            new_class_id,
            if as_template { None } else { src.module_id.clone() },
            title,
            src.target_minutes,
            as_template as i32,
            src.notes,
            now
        ],
    )?;
    for b in &src.blocks {
        let bid = new_id();
        tx.execute(
            "INSERT INTO class_blocks (id, class_id, title, kind, planned_minutes, notes, position) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![bid, new_class_id, b.title, b.kind.as_str(), b.planned_minutes, b.notes, b.position],
        )?;
        for it in &b.items {
            insert_item_row(&tx, &bid, it, it.position)?;
        }
    }
    tx.commit()?;
    get_class(conn, &new_class_id)
}

fn insert_item_row(conn: &Connection, block_id: &str, it: &BlockItem, position: i32) -> AppResult<()> {
    conn.execute(
        "INSERT INTO block_items (id, block_id, item_type, resource_id, question_id, article_id, page_from, page_to, position)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            new_id(),
            block_id,
            match it.item_type {
                ItemType::Resource => "resource",
                ItemType::Question => "question",
                ItemType::Article => "article",
            },
            it.resource.as_ref().map(|r| r.id.clone()),
            it.question.as_ref().map(|q| q.id.clone()),
            it.article.as_ref().map(|a| a.id.clone()),
            it.page_from,
            it.page_to,
            position
        ],
    )?;
    Ok(())
}

// ---------- Bloques ----------

fn class_of_block(conn: &Connection, block_id: &str) -> AppResult<String> {
    conn.query_row("SELECT class_id FROM class_blocks WHERE id = ?1", [block_id], |r| r.get(0))
        .optional()?
        .ok_or(AppError::NotFound("la parte de la clase"))
}

fn touch(conn: &Connection, class_id: &str) -> AppResult<()> {
    conn.execute("UPDATE classes SET updated_at = ?2 WHERE id = ?1", params![class_id, now_ms()])?;
    Ok(())
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NewBlock {
    pub class_id: String,
    pub title: String,
    pub kind: BlockKind,
    pub planned_minutes: i32,
    /// Posición donde insertar; si falta, al final.
    pub position: Option<i32>,
}

pub fn add_block(conn: &Connection, input: &NewBlock) -> AppResult<ClassDetail> {
    let detail = get_class(conn, &input.class_id)?;
    let title = clean_text(&input.title, 120);
    let title = if title.is_empty() { "Nueva parte".to_string() } else { title };
    let pos = input.position.unwrap_or(detail.blocks.len() as i32).clamp(0, detail.blocks.len() as i32);
    conn.execute(
        "UPDATE class_blocks SET position = position + 1 WHERE class_id = ?1 AND position >= ?2",
        params![input.class_id, pos],
    )?;
    conn.execute(
        "INSERT INTO class_blocks (id, class_id, title, kind, planned_minutes, position) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![new_id(), input.class_id, title, input.kind.as_str(), input.planned_minutes.clamp(1, 300), pos],
    )?;
    touch(conn, &input.class_id)?;
    get_class(conn, &input.class_id)
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BlockPatch {
    pub title: Option<String>,
    pub kind: Option<BlockKind>,
    pub planned_minutes: Option<i32>,
    pub notes: Option<String>,
}

pub fn update_block(conn: &Connection, id: &str, patch: &BlockPatch) -> AppResult<ClassDetail> {
    let class_id = class_of_block(conn, id)?;
    if let Some(t) = &patch.title {
        conn.execute("UPDATE class_blocks SET title = ?2 WHERE id = ?1", params![id, clean_text(t, 120)])?;
    }
    if let Some(k) = patch.kind {
        conn.execute("UPDATE class_blocks SET kind = ?2 WHERE id = ?1", params![id, k.as_str()])?;
    }
    if let Some(m) = patch.planned_minutes {
        conn.execute("UPDATE class_blocks SET planned_minutes = ?2 WHERE id = ?1", params![id, m.clamp(1, 300)])?;
    }
    if let Some(n) = &patch.notes {
        conn.execute("UPDATE class_blocks SET notes = ?2 WHERE id = ?1", params![id, clean_text(n, 20_000)])?;
    }
    touch(conn, &class_id)?;
    get_class(conn, &class_id)
}

pub fn delete_block(conn: &Connection, id: &str) -> AppResult<ClassDetail> {
    let class_id = class_of_block(conn, id)?;
    conn.execute("DELETE FROM class_blocks WHERE id = ?1", [id])?;
    renumber_blocks(conn, &class_id)?;
    touch(conn, &class_id)?;
    get_class(conn, &class_id)
}

pub fn move_block(conn: &Connection, id: &str, new_position: i32) -> AppResult<ClassDetail> {
    let class_id = class_of_block(conn, id)?;
    let mut ids: Vec<String> = conn
        .prepare("SELECT id FROM class_blocks WHERE class_id = ?1 ORDER BY position")?
        .query_map([&class_id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let from = ids.iter().position(|x| x == id).ok_or(AppError::NotFound("la parte de la clase"))?;
    let moved = ids.remove(from);
    let to = (new_position.max(0) as usize).min(ids.len());
    ids.insert(to, moved);
    for (pos, bid) in ids.iter().enumerate() {
        conn.execute("UPDATE class_blocks SET position = ?2 WHERE id = ?1", params![bid, pos as i32])?;
    }
    touch(conn, &class_id)?;
    get_class(conn, &class_id)
}

fn renumber_blocks(conn: &Connection, class_id: &str) -> AppResult<()> {
    let ids: Vec<String> = conn
        .prepare("SELECT id FROM class_blocks WHERE class_id = ?1 ORDER BY position")?
        .query_map([class_id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for (pos, bid) in ids.iter().enumerate() {
        conn.execute("UPDATE class_blocks SET position = ?2 WHERE id = ?1", params![bid, pos as i32])?;
    }
    Ok(())
}

// ---------- Contenido de los bloques ----------

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NewItem {
    pub block_id: String,
    pub item_type: ItemType,
    /// Id del material, pregunta o artículo.
    pub ref_id: String,
    pub position: Option<i32>,
}

pub fn add_item(conn: &Connection, input: &NewItem) -> AppResult<ClassDetail> {
    let class_id = insert_item(conn, input)?;
    touch(conn, &class_id)?;
    get_class(conn, &class_id)
}

/// Pone el elemento en su parte. Devuelve la clase.
fn insert_item(conn: &Connection, input: &NewItem) -> AppResult<String> {
    let class_id = class_of_block(conn, &input.block_id)?;
    let (rid, qid, aid, kind) = match input.item_type {
        ItemType::Resource => {
            super::resources::get_resource(conn, &input.ref_id)?;
            (Some(input.ref_id.clone()), None, None, "resource")
        }
        ItemType::Question => {
            super::questions::get_question(conn, &input.ref_id)?;
            (None, Some(input.ref_id.clone()), None, "question")
        }
        ItemType::Article => {
            super::legal::get_article(conn, &input.ref_id)?;
            (None, None, Some(input.ref_id.clone()), "article")
        }
    };
    let count: i32 =
        conn.query_row("SELECT count(*) FROM block_items WHERE block_id = ?1", [&input.block_id], |r| r.get(0))?;
    let pos = input.position.unwrap_or(count).clamp(0, count);
    conn.execute(
        "UPDATE block_items SET position = position + 1 WHERE block_id = ?1 AND position >= ?2",
        params![input.block_id, pos],
    )?;
    conn.execute(
        "INSERT INTO block_items (id, block_id, item_type, resource_id, question_id, article_id, position)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![new_id(), input.block_id, kind, rid, qid, aid, pos],
    )?;
    Ok(class_id)
}

/// Cuántos elementos se pueden agregar de una vez (un tema completo del manual).
pub const ADD_MANY_MAX: usize = 300;

/// Agrega varios elementos al final de una parte, en el orden recibido y de una sola vez:
/// o entran todos o no entra ninguno. Es lo que hace «Usar este tema en una clase».
pub fn add_items(conn: &mut Connection, block_id: &str, item_type: ItemType, ref_ids: &[String]) -> AppResult<ClassDetail> {
    let class_id = class_of_block(conn, block_id)?;
    if ref_ids.len() > ADD_MANY_MAX {
        return Err(AppError::user(format!("Son demasiados elementos de una vez (máximo {ADD_MANY_MAX}). Elija menos.")));
    }
    let tx = conn.transaction()?;
    for ref_id in ref_ids {
        insert_item(&tx, &NewItem { block_id: block_id.to_string(), item_type, ref_id: ref_id.clone(), position: None })?;
    }
    touch(&tx, &class_id)?;
    tx.commit()?;
    get_class(conn, &class_id)
}

fn item_location(conn: &Connection, item_id: &str) -> AppResult<(String, String)> {
    conn.query_row(
        "SELECT i.block_id, b.class_id FROM block_items i JOIN class_blocks b ON b.id = i.block_id WHERE i.id = ?1",
        [item_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()?
    .ok_or(AppError::NotFound("el elemento"))
}

pub fn set_item_pages(conn: &Connection, id: &str, page_from: Option<i32>, page_to: Option<i32>) -> AppResult<ClassDetail> {
    let (_, class_id) = item_location(conn, id)?;
    let (from, to) = match (page_from, page_to) {
        (Some(a), Some(b)) if b < a => (Some(b.max(1)), Some(a.max(1))),
        (a, b) => (a.map(|x| x.max(1)), b.map(|x| x.max(1))),
    };
    conn.execute("UPDATE block_items SET page_from = ?2, page_to = ?3 WHERE id = ?1", params![id, from, to])?;
    touch(conn, &class_id)?;
    get_class(conn, &class_id)
}

pub fn delete_item(conn: &Connection, id: &str) -> AppResult<ClassDetail> {
    let (block_id, class_id) = item_location(conn, id)?;
    conn.execute("DELETE FROM block_items WHERE id = ?1", [id])?;
    renumber_items(conn, &block_id)?;
    touch(conn, &class_id)?;
    get_class(conn, &class_id)
}

pub fn move_item(conn: &Connection, id: &str, target_block_id: &str, new_position: i32) -> AppResult<ClassDetail> {
    let (from_block, class_id) = item_location(conn, id)?;
    let target_class = class_of_block(conn, target_block_id)?;
    if target_class != class_id {
        return Err(AppError::user("Solo se puede mover dentro de la misma clase."));
    }
    let mut ids: Vec<String> = conn
        .prepare("SELECT id FROM block_items WHERE block_id = ?1 AND id <> ?2 ORDER BY position")?
        .query_map(params![target_block_id, id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let to = (new_position.max(0) as usize).min(ids.len());
    ids.insert(to, id.to_string());
    conn.execute("UPDATE block_items SET block_id = ?2 WHERE id = ?1", params![id, target_block_id])?;
    for (pos, iid) in ids.iter().enumerate() {
        conn.execute("UPDATE block_items SET position = ?2 WHERE id = ?1", params![iid, pos as i32])?;
    }
    if from_block != target_block_id {
        renumber_items(conn, &from_block)?;
    }
    touch(conn, &class_id)?;
    get_class(conn, &class_id)
}

fn renumber_items(conn: &Connection, block_id: &str) -> AppResult<()> {
    let ids: Vec<String> = conn
        .prepare("SELECT id FROM block_items WHERE block_id = ?1 ORDER BY position")?
        .query_map([block_id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for (pos, iid) in ids.iter().enumerate() {
        conn.execute("UPDATE block_items SET position = ?2 WHERE id = ?1", params![iid, pos as i32])?;
    }
    Ok(())
}

/// Reemplaza toda la estructura de una clase (usado por "Deshacer").
pub fn restore_structure(conn: &mut Connection, snapshot: &ClassDetail) -> AppResult<ClassDetail> {
    get_class(conn, &snapshot.id)?;
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM class_blocks WHERE class_id = ?1", [&snapshot.id])?;
    for (pos, b) in snapshot.blocks.iter().enumerate() {
        tx.execute(
            "INSERT INTO class_blocks (id, class_id, title, kind, planned_minutes, notes, position) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![b.id, snapshot.id, b.title, b.kind.as_str(), b.planned_minutes, b.notes, pos as i32],
        )?;
        for (ipos, it) in b.items.iter().enumerate() {
            insert_item_row(&tx, &b.id, it, ipos as i32)?;
        }
    }
    tx.execute(
        "UPDATE classes SET title = ?2, target_minutes = ?3, notes = ?4, updated_at = ?5 WHERE id = ?1",
        params![snapshot.id, snapshot.title, snapshot.target_minutes, snapshot.notes, now_ms()],
    )?;
    tx.commit()?;
    get_class(conn, &snapshot.id)
}

/// Agrega preguntas al primer bloque de repaso (o al primero) de una clase.
pub fn add_questions_to_review(conn: &Connection, class_id: &str, question_ids: &[String]) -> AppResult<ClassDetail> {
    let detail = get_class(conn, class_id)?;
    let block = detail
        .blocks
        .iter()
        .find(|b| b.kind == BlockKind::Intro)
        .or_else(|| detail.blocks.first())
        .ok_or_else(|| AppError::user("La clase no tiene partes donde agregar el repaso."))?;
    let existing: Vec<String> = block.items.iter().filter_map(|i| i.question.as_ref().map(|q| q.id.clone())).collect();
    for q in question_ids.iter().filter(|q| !existing.contains(q)) {
        add_item(conn, &NewItem { block_id: block.id.clone(), item_type: ItemType::Question, ref_id: q.clone(), position: None })?;
    }
    get_class(conn, class_id)
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ModuleWithClasses {
    pub module: Option<Module>,
    pub classes: Vec<ClassSummary>,
}

/// Vista "Mis clases": cada módulo con sus clases, más las clases sin módulo.
pub fn classes_overview(conn: &Connection) -> AppResult<Vec<ModuleWithClasses>> {
    let modules = list_modules(conn)?;
    let all = list_classes(conn, &ClassFilter::default())?;
    let mut out: Vec<ModuleWithClasses> = modules
        .into_iter()
        .map(|m| {
            let classes = all.iter().filter(|c| c.module_id.as_deref() == Some(&m.id)).cloned().collect();
            ModuleWithClasses { module: Some(m), classes }
        })
        .collect();
    let loose: Vec<ClassSummary> = all.into_iter().filter(|c| c.module_id.is_none()).collect();
    if !loose.is_empty() {
        out.push(ModuleWithClasses { module: None, classes: loose });
    }
    Ok(out)
}
