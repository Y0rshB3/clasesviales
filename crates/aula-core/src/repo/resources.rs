//! Materiales (metadatos). Los archivos se gestionan en `library`.

use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use ts_rs::TS;

use crate::error::{AppError, AppResult};
use crate::models::*;
use crate::util::{clean_text, new_id, now_ms};

const SELECT: &str = "
    SELECT r.id, r.kind, r.title, r.original_name, r.size_bytes, r.page_count, r.duration_s, r.url,
           r.status, r.module_id, r.imported_at,
           (SELECT count(*) FROM block_items i
              JOIN class_blocks b ON b.id = i.block_id
              JOIN classes c ON c.id = b.class_id
             WHERE i.resource_id = r.id AND c.deleted_at IS NULL),
           (SELECT group_concat(tag, char(31)) FROM
              (SELECT tag FROM resource_tags WHERE resource_id = r.id ORDER BY tag_key)),
           r.source_rel_path IS NOT NULL,
           r.link_opts
    FROM resources r";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Resource> {
    let kind = ResourceKind::parse(&r.get::<_, String>(1)?);
    let url: Option<String> = r.get(7)?;
    // Solo los enlaces tienen «Cómo abrirlo». Sin nada guardado (o con algo que no se entiende): automático.
    let link_opts = (kind == ResourceKind::Link).then(|| parse_link_opts(r.get::<_, Option<String>>(14).ok().flatten().as_deref()));
    let link_info = match (&url, link_opts) {
        (Some(url), Some(opts)) => crate::browser::link_info(url, opts, true),
        _ => None,
    };
    Ok(Resource {
        id: r.get(0)?,
        kind,
        title: r.get(2)?,
        original_name: r.get(3)?,
        size_bytes: r.get(4)?,
        page_count: r.get(5)?,
        duration_s: r.get(6)?,
        url,
        status: ResourceStatus::parse(&r.get::<_, String>(8)?),
        module_id: r.get(9)?,
        imported_at: r.get(10)?,
        usage_count: r.get(11)?,
        tags: r
            .get::<_, Option<String>>(12)?
            .map(|t| t.split('\u{1f}').map(String::from).collect())
            .unwrap_or_default(),
        editable_texts: r.get::<_, i64>(13)? != 0,
        link_opts,
        link_info,
    })
}

/// Lee lo guardado en `resources.link_opts`. Lo que falte o no se entienda queda en automático.
fn parse_link_opts(json: Option<&str>) -> LinkOpts {
    json.and_then(|j| serde_json::from_str(j).ok()).unwrap_or_default()
}

fn save_link_opts(conn: &Connection, id: &str, opts: LinkOpts) -> AppResult<()> {
    // «Automático» sin nada que recordar se guarda vacío, como un enlace recién migrado.
    let json = (opts != LinkOpts::default()).then(|| serde_json::to_string(&opts)).transpose()?;
    conn.execute("UPDATE resources SET link_opts = ?2 WHERE id = ?1 AND kind = 'link'", params![id, json])?;
    Ok(())
}

/// Recuerda la forma de abrir un video que funcionó («Probar de otra forma»).
/// No cambia lo que el profesor eligió en «Cómo abrirlo». Devuelve lo guardado.
pub fn remember_link_variant(conn: &Connection, id: &str, variant: u8) -> AppResult<LinkOpts> {
    let stored: Option<String> = conn
        .query_row("SELECT link_opts FROM resources WHERE id = ?1 AND kind = 'link' AND deleted_at IS NULL", [id], |r| r.get(0))
        .optional()?
        .ok_or(AppError::NotFound("el material"))?;
    let opts = LinkOpts { variant, ..parse_link_opts(stored.as_deref()) };
    save_link_opts(conn, id, opts)?;
    Ok(opts)
}

/// «Cómo abrirlo», tal como llega de la interfaz. Lo que no se envía no cambia.
#[derive(Debug, Clone, Copy, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LinkOptsPatch {
    pub mode: Option<LinkMode>,
    /// Forma de abrir el video (0: la primera). Normalmente no se envía: la
    /// recuerda la aplicación cuando «Probar de otra forma» funciona.
    pub variant: Option<u8>,
}

/// Archivos de un PowerPoint con textos editables: (.pptx original, fondo sin textos, cuadros de texto).
pub fn pptx_files(conn: &Connection, id: &str) -> AppResult<(Option<String>, Option<String>, Option<String>)> {
    conn.query_row(
        "SELECT source_rel_path, bg_rel_path, layout_json FROM resources WHERE id = ?1 AND deleted_at IS NULL",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .optional()?
    .ok_or(AppError::NotFound("el material"))
}

pub fn set_pptx_source(conn: &Connection, id: &str, rel: &str) -> AppResult<()> {
    conn.execute("UPDATE resources SET source_rel_path = ?2, bg_rel_path = NULL, layout_json = NULL WHERE id = ?1", params![id, rel])?;
    Ok(())
}

pub fn set_pptx_cache(conn: &Connection, id: &str, bg_rel: &str, layout_json: &str) -> AppResult<()> {
    conn.execute("UPDATE resources SET bg_rel_path = ?2, layout_json = ?3 WHERE id = ?1", params![id, bg_rel, layout_json])?;
    Ok(())
}

pub const MAX_TAGS: usize = 12;

/// Limpia un tema: sin «#», sin espacios de más, máximo 40 letras.
pub fn clean_tag(t: &str) -> String {
    let t = clean_text(t, 60).trim_start_matches('#').split_whitespace().collect::<Vec<_>>().join(" ");
    t.chars().take(40).collect()
}

/// Clave para comparar temas: minúsculas y vocales sin tilde (la ñ se conserva).
pub fn tag_key(t: &str) -> String {
    t.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            c => c,
        })
        .collect()
}

/// Cambia los temas de un material. Si el tema ya existe con otras mayúsculas
/// («señales» y «Señales»), se usa la forma que ya tenía.
pub fn set_tags(conn: &mut Connection, id: &str, tags: &[String]) -> AppResult<Resource> {
    get_resource(conn, id)?;
    let mut clean: Vec<String> = vec![];
    for t in tags {
        let t = clean_tag(t);
        if t.is_empty() || clean.iter().any(|c| tag_key(c) == tag_key(&t)) {
            continue;
        }
        let existing: Option<String> = conn
            .query_row(
                "SELECT tag FROM resource_tags WHERE tag_key = ?1 AND resource_id <> ?2 LIMIT 1",
                params![tag_key(&t), id],
                |r| r.get(0),
            )
            .optional()?;
        clean.push(existing.unwrap_or(t));
    }
    if clean.len() > MAX_TAGS {
        return Err(AppError::user(format!("Un material puede tener como máximo {MAX_TAGS} temas.")));
    }
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM resource_tags WHERE resource_id = ?1", [id])?;
    for t in &clean {
        tx.execute("INSERT INTO resource_tags (resource_id, tag, tag_key) VALUES (?1, ?2, ?3)", params![id, t, tag_key(t)])?;
    }
    tx.commit()?;
    get_resource(conn, id)
}

/// Todos los temas en uso, con cuántos materiales (de los que no están en la papelera) tiene cada uno.
pub fn list_tags(conn: &Connection) -> AppResult<Vec<TagCount>> {
    let mut stmt = conn.prepare(
        "SELECT min(t.tag), count(*) FROM resource_tags t JOIN resources r ON r.id = t.resource_id
         WHERE r.deleted_at IS NULL GROUP BY t.tag_key ORDER BY t.tag_key",
    )?;
    let rows = stmt.query_map([], |r| Ok(TagCount { tag: r.get(0)?, count: r.get(1)? }))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn get_resource(conn: &Connection, id: &str) -> AppResult<Resource> {
    conn.query_row(&format!("{SELECT} WHERE r.id = ?1 AND r.deleted_at IS NULL"), [id], row)
        .optional()?
        .ok_or(AppError::NotFound("el material"))
}

/// Ruta relativa del archivo (solo para uso interno del núcleo).
pub fn rel_path(conn: &Connection, id: &str) -> AppResult<Option<String>> {
    conn.query_row("SELECT rel_path FROM resources WHERE id = ?1 AND deleted_at IS NULL", [id], |r| r.get(0))
        .optional()?
        .ok_or(AppError::NotFound("el material"))
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ResourceFilter {
    pub kind: Option<ResourceKind>,
    pub module_id: Option<String>,
    pub search: Option<String>,
    /// Solo los materiales con este tema.
    pub tag: Option<String>,
    /// Incluir los PowerPoint que solo están dentro de una presentación (el editor los usa).
    #[serde(default)]
    pub include_sources: bool,
}

/// PowerPoint traído desde el editor de diapositivas y que una presentación usa:
/// en Materiales se ve la presentación, no también su original.
const INSIDE_A_PRESENTATION: &str = "r.source_only = 1 AND EXISTS (
    SELECT 1 FROM resources d WHERE d.kind = 'slides' AND d.deleted_at IS NULL
      AND d.content_json LIKE '%\"pdfId\":\"' || r.id || '\"%')";

/// Marca (o desmarca) un material como original de una presentación.
pub fn set_source_only(conn: &Connection, id: &str, value: bool) -> AppResult<()> {
    conn.execute("UPDATE resources SET source_only = ?2 WHERE id = ?1", params![id, value as i64])?;
    Ok(())
}

pub fn list_resources(conn: &Connection, f: &ResourceFilter) -> AppResult<Vec<Resource>> {
    let mut sql = format!("{SELECT} WHERE r.deleted_at IS NULL");
    if !f.include_sources {
        sql.push_str(&format!(" AND NOT ({INSIDE_A_PRESENTATION})"));
    }
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = vec![];
    if let Some(k) = f.kind {
        args.push(Box::new(k.as_str()));
        sql.push_str(&format!(" AND r.kind = ?{}", args.len()));
    }
    if let Some(m) = &f.module_id {
        args.push(Box::new(m.clone()));
        sql.push_str(&format!(" AND r.module_id = ?{}", args.len()));
    }
    if let Some(s) = f.search.as_ref().filter(|s| !s.trim().is_empty()) {
        args.push(Box::new(super::classes::like_pattern(s)));
        let n = args.len();
        sql.push_str(&format!(
            " AND (sin_tildes(r.title) LIKE ?{n} ESCAPE '\\' OR sin_tildes(r.original_name) LIKE ?{n} ESCAPE '\\'
               OR EXISTS (SELECT 1 FROM resource_tags t WHERE t.resource_id = r.id AND sin_tildes(t.tag_key) LIKE ?{} ESCAPE '\\'))",
            n + 1
        ));
        args.push(Box::new(super::classes::like_pattern(&tag_key(s))));
    }
    if let Some(tag) = f.tag.as_ref().filter(|t| !t.trim().is_empty()) {
        args.push(Box::new(tag_key(&clean_tag(tag))));
        sql.push_str(&format!(
            " AND EXISTS (SELECT 1 FROM resource_tags t WHERE t.resource_id = r.id AND t.tag_key = ?{})",
            args.len()
        ));
    }
    sql.push_str(" ORDER BY r.imported_at DESC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub struct NewFileResource<'a> {
    pub kind: ResourceKind,
    pub title: &'a str,
    pub original_name: &'a str,
    pub rel_path: &'a str,
    pub size_bytes: i64,
    pub sha256: &'a str,
    pub module_id: Option<&'a str>,
}

pub fn insert_file_resource(conn: &Connection, r: &NewFileResource) -> AppResult<Resource> {
    let id = new_id();
    conn.execute(
        "INSERT INTO resources (id, kind, title, original_name, rel_path, size_bytes, sha256, module_id, imported_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![id, r.kind.as_str(), r.title, r.original_name, r.rel_path, r.size_bytes, r.sha256, r.module_id, now_ms()],
    )?;
    get_resource(conn, &id)
}

/// Busca un material activo con el mismo contenido (para no duplicar archivos).
pub fn find_by_sha(conn: &Connection, sha: &str) -> AppResult<Option<Resource>> {
    let id: Option<String> = conn
        .query_row(
            "SELECT id FROM resources WHERE sha256 = ?1 AND deleted_at IS NULL LIMIT 1",
            [sha],
            |r| r.get(0),
        )
        .optional()?;
    match id {
        Some(id) => Ok(Some(get_resource(conn, &id)?)),
        None => Ok(None),
    }
}

/// Dirección de un enlace, limpia y comprobada (solo http y https).
fn clean_url(url: &str) -> AppResult<&str> {
    let url = url.trim();
    let lower = url.to_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) || url.len() > 2000 || url.contains(char::is_whitespace) {
        return Err(AppError::user("El enlace debe empezar por https:// (cópielo desde la barra del navegador)."));
    }
    Ok(url)
}

pub fn add_link(conn: &Connection, title: &str, url: &str, module_id: Option<&str>, opts: Option<LinkOptsPatch>) -> AppResult<Resource> {
    let url = clean_url(url)?;
    let title = clean_text(title, 200);
    let title = if title.is_empty() { url.chars().take(80).collect() } else { title };
    let id = new_id();
    conn.execute(
        "INSERT INTO resources (id, kind, title, url, module_id, imported_at) VALUES (?1, 'link', ?2, ?3, ?4, ?5)",
        params![id, title, url, module_id, now_ms()],
    )?;
    if let Some(o) = opts {
        save_link_opts(conn, &id, LinkOpts { mode: o.mode.unwrap_or_default(), variant: o.variant.unwrap_or(0) })?;
    }
    get_resource(conn, &id)
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ResourcePatch {
    pub title: Option<String>,
    /// Nueva dirección (solo para enlaces).
    pub url: Option<String>,
    pub module_id: Option<String>,
    #[serde(default)]
    pub clear_module: bool,
    /// «Cómo abrirlo» (solo para enlaces).
    #[serde(default)]
    pub link_opts: Option<LinkOptsPatch>,
}

pub fn update_resource(conn: &Connection, id: &str, p: &ResourcePatch) -> AppResult<Resource> {
    let current = get_resource(conn, id)?;
    // Se comprueba antes de cambiar nada, para no dejar el cambio a medias.
    let url = match &p.url {
        Some(_) if current.kind != ResourceKind::Link => return Err(AppError::user("Solo se puede cambiar la dirección de un enlace.")),
        Some(u) => Some(clean_url(u)?),
        None => None,
    };
    if p.link_opts.is_some() && current.kind != ResourceKind::Link {
        return Err(AppError::user("Solo un enlace se puede abrir de varias formas."));
    }
    if let Some(t) = &p.title {
        let t = clean_text(t, 200);
        if t.is_empty() {
            return Err(AppError::user("El material necesita un nombre."));
        }
        conn.execute("UPDATE resources SET title = ?2 WHERE id = ?1", params![id, t])?;
    }
    if let Some(u) = url {
        conn.execute("UPDATE resources SET url = ?2 WHERE id = ?1", params![id, u])?;
    }
    if let Some(before) = current.link_opts {
        // La forma de abrir que se recordaba era de la dirección y del modo de antes:
        // si cambia cualquiera de los dos, se empieza otra vez por la primera.
        let asked = p.link_opts.unwrap_or_default();
        let mode = asked.mode.unwrap_or(before.mode);
        let changed = mode != before.mode || url.is_some_and(|u| Some(u) != current.url.as_deref());
        let variant = asked.variant.unwrap_or(if changed { 0 } else { before.variant });
        let after = LinkOpts { mode, variant };
        if after != before {
            save_link_opts(conn, id, after)?;
        }
    }
    if let Some(m) = &p.module_id {
        conn.execute("UPDATE resources SET module_id = ?2 WHERE id = ?1", params![id, m])?;
    } else if p.clear_module {
        conn.execute("UPDATE resources SET module_id = NULL WHERE id = ?1", [id])?;
    }
    get_resource(conn, id)
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ResourceMeta {
    pub page_count: Option<i32>,
    pub duration_s: Option<f64>,
    /// La interfaz comprobó si el video se puede reproducir.
    pub playable: Option<bool>,
}

pub fn set_meta(conn: &Connection, id: &str, m: &ResourceMeta) -> AppResult<Resource> {
    get_resource(conn, id)?;
    if let Some(p) = m.page_count {
        conn.execute("UPDATE resources SET page_count = ?2 WHERE id = ?1", params![id, p.max(0)])?;
    }
    if let Some(d) = m.duration_s.filter(|d| d.is_finite() && *d >= 0.0) {
        conn.execute("UPDATE resources SET duration_s = ?2 WHERE id = ?1", params![id, d])?;
    }
    if let Some(p) = m.playable {
        let status = if p { "ok" } else { "unplayable" };
        conn.execute("UPDATE resources SET status = ?2 WHERE id = ?1 AND status <> 'missing'", params![id, status])?;
    }
    get_resource(conn, id)
}

pub fn set_status(conn: &Connection, id: &str, status: ResourceStatus) -> AppResult<()> {
    conn.execute("UPDATE resources SET status = ?2 WHERE id = ?1", params![id, status.as_str()])?;
    Ok(())
}

pub fn delete_resource(conn: &Connection, id: &str) -> AppResult<()> {
    let n = conn.execute(
        "UPDATE resources SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now_ms()],
    )?;
    if n == 0 {
        return Err(AppError::NotFound("el material"));
    }
    Ok(())
}

/// Todos los materiales con archivo (para verificar si faltan).
pub fn all_file_paths(conn: &Connection) -> AppResult<Vec<(String, String, String)>> {
    let mut stmt = conn.prepare(
        "SELECT id, rel_path, status FROM resources WHERE rel_path IS NOT NULL AND deleted_at IS NULL",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}
