//! Ajustes, papelera e Inicio.

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, AppResult};
use crate::models::*;
use crate::util::now_ms;

// ---------- Ajustes ----------

fn get_raw(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    Ok(conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()?)
}

fn set_raw(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn load_settings(conn: &Connection) -> AppResult<Settings> {
    match get_raw(conn, "app")? {
        Some(json) => {
            // Campos nuevos que falten toman su valor por defecto.
            let mut base = serde_json::to_value(Settings::default())?;
            let stored: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
            if let (Some(b), Some(s)) = (base.as_object_mut(), stored.as_object()) {
                for (k, v) in s {
                    b.insert(k.clone(), v.clone());
                }
            }
            Ok(serde_json::from_value(base).unwrap_or_default())
        }
        None => Ok(Settings::default()),
    }
}

/// Aplica un parche parcial (JSON) a los ajustes y los valida.
pub fn update_settings(conn: &Connection, patch: &serde_json::Value) -> AppResult<Settings> {
    let mut current = serde_json::to_value(load_settings(conn)?)?;
    if let (Some(c), Some(p)) = (current.as_object_mut(), patch.as_object()) {
        for (k, v) in p {
            // geminiKeySet lo controla el núcleo, no la interfaz.
            if k == "geminiKeySet" {
                continue;
            }
            c.insert(k.clone(), v.clone());
        }
    }
    let mut s: Settings = serde_json::from_value(current)
        .map_err(|_| AppError::user("Alguno de los valores de configuración no es válido."))?;
    s.browser_zoom = clamp_browser_zoom(s.browser_zoom);
    if !["light", "dark", "system"].contains(&s.theme.as_str()) {
        return Err(AppError::user("Tema no válido."));
    }
    if !(0.0..=100_000_000.0).contains(&s.fine_uvb_value) || !(0.0..=100_000_000.0).contains(&s.fine_smldv_value) {
        return Err(AppError::user("Los valores para calcular las multas deben ser números positivos."));
    }
    if s.live_port < 1024 {
        return Err(AppError::user("El puerto debe ser un número entre 1024 y 65535."));
    }
    if !["none", "ollama", "gemini"].contains(&s.ai_provider.as_str()) {
        return Err(AppError::user("Proveedor de IA no válido."));
    }
    let ollama = s.ollama_url.trim().to_lowercase();
    if !(ollama.starts_with("http://127.0.0.1") || ollama.starts_with("http://localhost") || ollama.starts_with("http://[::1]")) {
        return Err(AppError::user(
            "Por privacidad, Ollama solo se usa en este mismo equipo (http://127.0.0.1:11434).",
        ));
    }
    save_settings(conn, &s)?;
    Ok(s)
}

pub fn save_settings(conn: &Connection, s: &Settings) -> AppResult<()> {
    set_raw(conn, "app", &serde_json::to_string(s)?)
}

// ---------- Papelera ----------

const TRASH_TABLES: &[(&str, &str)] = &[
    ("modules", "name"),
    ("classes", "title"),
    ("resources", "title"),
    ("questions", "text"),
    ("legal_sources", "name"),
    ("legal_articles", "coalesce(nullif(number, ''), title)"),
    ("infractions", "code || ' · ' || title"),
];

fn table_for(entity: &str) -> AppResult<&'static str> {
    TRASH_TABLES
        .iter()
        .find(|(t, _)| *t == entity)
        .map(|(t, _)| *t)
        .ok_or_else(|| AppError::user("Tipo de elemento no válido."))
}

pub fn list_trash(conn: &Connection) -> AppResult<Vec<TrashItem>> {
    let mut out = vec![];
    for (table, title) in TRASH_TABLES {
        let mut stmt = conn.prepare(&format!(
            "SELECT id, {title}, deleted_at FROM {table} WHERE deleted_at IS NOT NULL"
        ))?;
        let rows = stmt.query_map([], |r| {
            Ok(TrashItem { entity: table.to_string(), id: r.get(0)?, title: r.get(1)?, deleted_at: r.get(2)? })
        })?;
        for r in rows {
            out.push(r?);
        }
    }
    out.sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at));
    Ok(out)
}

/// Restaura un elemento (y lo que se borró junto con él: clases de un módulo,
/// artículos de una fuente).
pub fn restore(conn: &Connection, entity: &str, id: &str) -> AppResult<()> {
    let table = table_for(entity)?;
    let deleted_at: Option<i64> = conn
        .query_row(&format!("SELECT deleted_at FROM {table} WHERE id = ?1"), [id], |r| r.get(0))
        .optional()?
        .flatten();
    let Some(ts) = deleted_at else {
        return Err(AppError::NotFound("el elemento en la papelera"));
    };
    conn.execute(&format!("UPDATE {table} SET deleted_at = NULL WHERE id = ?1"), [id])?;
    match table {
        "modules" => {
            conn.execute(
                "UPDATE classes SET deleted_at = NULL WHERE module_id = ?1 AND deleted_at = ?2",
                params![id, ts],
            )?;
        }
        "legal_sources" => {
            conn.execute(
                "UPDATE legal_articles SET deleted_at = NULL WHERE source_id = ?1 AND deleted_at = ?2",
                params![id, ts],
            )?;
            conn.execute("UPDATE infractions SET deleted_at = NULL WHERE source_id = ?1 AND deleted_at = ?2", params![id, ts])?;
        }
        "classes" => {
            // Si su módulo está en la papelera, la clase queda sin módulo.
            conn.execute(
                "UPDATE classes SET module_id = NULL WHERE id = ?1 AND module_id IN (SELECT id FROM modules WHERE deleted_at IS NOT NULL)",
                [id],
            )?;
        }
        _ => {}
    }
    Ok(())
}

/// Elimina definitivamente lo que lleva en la papelera más de `older_than_ms`.
/// Devuelve las rutas relativas de archivos que hay que borrar del disco.
pub fn purge(conn: &mut Connection, older_than_ms: i64) -> AppResult<Vec<String>> {
    let limit = now_ms() - older_than_ms;
    let tx = conn.transaction()?;
    // El archivo, y si es un PowerPoint, el .pptx original y su fondo sin textos.
    let files: Vec<String> = tx
        .prepare(
            "SELECT p FROM (SELECT rel_path AS p, deleted_at FROM resources UNION ALL SELECT source_rel_path, deleted_at FROM resources
                            UNION ALL SELECT bg_rel_path, deleted_at FROM resources)
             WHERE deleted_at IS NOT NULL AND deleted_at <= ?1 AND p IS NOT NULL",
        )?
        .query_map([limit], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let cond = "deleted_at IS NOT NULL AND deleted_at <= ?1";
    tx.execute(&format!("DELETE FROM block_items WHERE resource_id IN (SELECT id FROM resources WHERE {cond})"), [limit])?;
    tx.execute(&format!("DELETE FROM block_items WHERE question_id IN (SELECT id FROM questions WHERE {cond})"), [limit])?;
    tx.execute(
        &format!(
            "DELETE FROM block_items WHERE article_id IN (SELECT id FROM legal_articles WHERE {cond}
               OR source_id IN (SELECT id FROM legal_sources WHERE {cond}))"
        ),
        [limit],
    )?;
    tx.execute(&format!("DELETE FROM resources WHERE {cond}"), [limit])?;
    tx.execute(&format!("DELETE FROM questions WHERE {cond}"), [limit])?;
    tx.execute(
        &format!("DELETE FROM legal_articles WHERE {cond} OR source_id IN (SELECT id FROM legal_sources WHERE {cond})"),
        [limit],
    )?;
    tx.execute(
        &format!("DELETE FROM infractions WHERE {cond} OR source_id IN (SELECT id FROM legal_sources WHERE {cond})"),
        [limit],
    )?;
    tx.execute(&format!("DELETE FROM legal_sources WHERE {cond}"), [limit])?;
    tx.execute(
        &format!("DELETE FROM classes WHERE {cond} OR module_id IN (SELECT id FROM modules WHERE {cond})"),
        [limit],
    )?;
    tx.execute(&format!("DELETE FROM modules WHERE {cond}"), [limit])?;
    tx.commit()?;
    Ok(files)
}

// ---------- Inicio ----------

pub fn home_summary(conn: &Connection) -> AppResult<HomeSummary> {
    let count = |sql: &str| -> AppResult<i32> { Ok(conn.query_row(sql, [], |r| r.get(0))?) };
    let recent = super::classes::recent_classes(conn, 6)?;
    // "Continuar": la clase abierta o editada más recientemente.
    let next_class = recent.first().cloned();
    Ok(HomeSummary {
        module_count: count("SELECT count(*) FROM modules WHERE deleted_at IS NULL")?,
        class_count: count("SELECT count(*) FROM classes WHERE deleted_at IS NULL AND is_template = 0")?,
        question_count: count("SELECT count(*) FROM questions WHERE deleted_at IS NULL AND status = 'approved'")?,
        draft_question_count: count("SELECT count(*) FROM questions WHERE deleted_at IS NULL AND status = 'draft'")?,
        resource_count: count("SELECT count(*) FROM resources WHERE deleted_at IS NULL")?,
        missing_resource_count: count("SELECT count(*) FROM resources WHERE deleted_at IS NULL AND status <> 'ok'")?,
        online_resource_count: count("SELECT count(*) FROM resources WHERE deleted_at IS NULL AND kind = 'link'")?,
        guide_count: count(
            "SELECT count(*) FROM legal_sources s WHERE s.deleted_at IS NULL AND s.kind = 'guide'
             AND EXISTS (SELECT 1 FROM legal_articles a WHERE a.source_id = s.id AND a.deleted_at IS NULL)",
        )?,
        next_class,
        recent_classes: recent,
        recent_sessions: super::sessions::list_sessions(conn, None, 5)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::classes::*;

    #[test]
    fn settings_patch_and_defaults() {
        let conn = crate::db::open_in_memory().unwrap();
        let s = load_settings(&conn).unwrap();
        assert_eq!(s.live_port, 47800);
        assert!(!s.save_student_answers, "por defecto no se guardan respuestas por alumno");
        let s = update_settings(&conn, &serde_json::json!({"theme": "dark", "geminiKeySet": true})).unwrap();
        assert_eq!(s.theme, "dark");
        assert!(!s.gemini_key_set, "la interfaz no puede marcar la clave como guardada");
        assert!(update_settings(&conn, &serde_json::json!({"ollamaUrl": "http://192.168.1.5:11434"})).is_err());
    }

    #[test]
    fn ajustes_del_navegador_de_la_clase() {
        let conn = crate::db::open_in_memory().unwrap();
        let s = load_settings(&conn).unwrap();
        assert!(s.browser_enabled, "las páginas web dentro de la aplicación vienen activadas");
        assert_eq!(s.browser_zoom, 1.25);
        // Unos ajustes guardados por una versión anterior no traen estos campos: toman los de fábrica.
        set_raw(&conn, "app", r#"{"theme":"dark","livePort":47800}"#).unwrap();
        let s = load_settings(&conn).unwrap();
        assert_eq!(s.theme, "dark");
        assert!(s.browser_enabled);
        assert_eq!(s.browser_zoom, 1.25);
        // El tamaño de la letra se queda entre 0.75 y 2.5.
        assert_eq!(update_settings(&conn, &serde_json::json!({"browserZoom": 9})).unwrap().browser_zoom, 2.5);
        assert_eq!(update_settings(&conn, &serde_json::json!({"browserZoom": 0.1})).unwrap().browser_zoom, 0.75);
        assert_eq!(update_settings(&conn, &serde_json::json!({"browserZoom": 1.5})).unwrap().browser_zoom, 1.5);
        // El interruptor de emergencia.
        assert!(!update_settings(&conn, &serde_json::json!({"browserEnabled": false})).unwrap().browser_enabled);
        assert!(!load_settings(&conn).unwrap().browser_enabled);
        assert!(update_settings(&conn, &serde_json::json!({"browserEnabled": "sí"})).is_err());
    }

    #[test]
    fn trash_restore_module_with_classes_and_purge() {
        let mut conn = crate::db::open_in_memory().unwrap();
        let m = create_module(&conn, "Normas", "").unwrap();
        let c = create_class(
            &mut conn,
            &NewClass { module_id: Some(m.id.clone()), title: "Señales".into(), target_minutes: None, template_id: None },
        )
        .unwrap();
        delete_module(&conn, &m.id).unwrap();
        assert!(get_class(&conn, &c.id).is_err());
        assert_eq!(list_trash(&conn).unwrap().len(), 2);
        restore(&conn, "modules", &m.id).unwrap();
        assert!(get_class(&conn, &c.id).is_ok(), "la clase vuelve con su módulo");
        delete_class(&conn, &c.id).unwrap();
        purge(&mut conn, -1).unwrap();
        assert!(list_trash(&conn).unwrap().is_empty());
        assert!(restore(&conn, "users", "x").is_err(), "no se aceptan tablas arbitrarias");
    }
}
