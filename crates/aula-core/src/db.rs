//! Conexión SQLite y migraciones versionadas (`PRAGMA user_version`).

use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

use crate::error::{AppError, AppResult};

/// Cada elemento es una migración; su número de versión es índice + 1.
/// Nunca se modifica una migración publicada: se agrega una nueva.
const MIGRATIONS: &[&str] = &[
    // v1 — esquema inicial
    r#"
    CREATE TABLE modules (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        description TEXT NOT NULL DEFAULT '',
        position INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        deleted_at INTEGER
    );

    CREATE TABLE classes (
        id TEXT PRIMARY KEY,
        module_id TEXT REFERENCES modules(id),
        title TEXT NOT NULL,
        target_minutes INTEGER NOT NULL DEFAULT 90,
        is_template INTEGER NOT NULL DEFAULT 0,
        notes TEXT NOT NULL DEFAULT '',
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        last_opened_at INTEGER,
        deleted_at INTEGER
    );
    CREATE INDEX idx_classes_module ON classes(module_id);

    CREATE TABLE class_blocks (
        id TEXT PRIMARY KEY,
        class_id TEXT NOT NULL REFERENCES classes(id) ON DELETE CASCADE,
        title TEXT NOT NULL,
        kind TEXT NOT NULL CHECK (kind IN ('intro','content','video','break','quiz','closing','free')),
        planned_minutes INTEGER NOT NULL DEFAULT 10,
        notes TEXT NOT NULL DEFAULT '',
        position INTEGER NOT NULL
    );
    CREATE INDEX idx_blocks_class ON class_blocks(class_id);

    CREATE TABLE resources (
        id TEXT PRIMARY KEY,
        kind TEXT NOT NULL CHECK (kind IN ('pdf','video','image','link')),
        title TEXT NOT NULL,
        original_name TEXT,
        rel_path TEXT,
        size_bytes INTEGER,
        sha256 TEXT,
        page_count INTEGER,
        duration_s REAL,
        url TEXT,
        status TEXT NOT NULL DEFAULT 'ok' CHECK (status IN ('ok','missing','unplayable')),
        module_id TEXT REFERENCES modules(id),
        imported_at INTEGER NOT NULL,
        deleted_at INTEGER
    );
    CREATE INDEX idx_resources_sha ON resources(sha256);

    CREATE TABLE questions (
        id TEXT PRIMARY KEY,
        kind TEXT NOT NULL CHECK (kind IN ('single','true_false','poll')),
        text TEXT NOT NULL,
        explanation TEXT NOT NULL DEFAULT '',
        category TEXT NOT NULL DEFAULT '',
        difficulty TEXT NOT NULL DEFAULT '',
        source_note TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT 'approved' CHECK (status IN ('draft','approved','inactive')),
        origin TEXT NOT NULL DEFAULT 'manual',
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        deleted_at INTEGER
    );

    CREATE TABLE question_options (
        id TEXT PRIMARY KEY,
        question_id TEXT NOT NULL REFERENCES questions(id) ON DELETE CASCADE,
        text TEXT NOT NULL,
        is_correct INTEGER NOT NULL DEFAULT 0,
        position INTEGER NOT NULL
    );
    CREATE INDEX idx_options_question ON question_options(question_id);

    CREATE TABLE legal_sources (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        issuer TEXT NOT NULL DEFAULT '',
        url TEXT NOT NULL DEFAULT '',
        consulted_at TEXT NOT NULL DEFAULT '',
        notes TEXT NOT NULL DEFAULT '',
        validation_status TEXT NOT NULL DEFAULT 'pending' CHECK (validation_status IN ('pending','validated')),
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        deleted_at INTEGER
    );

    CREATE TABLE legal_articles (
        id TEXT PRIMARY KEY,
        source_id TEXT NOT NULL REFERENCES legal_sources(id),
        number TEXT NOT NULL DEFAULT '',
        title TEXT NOT NULL DEFAULT '',
        text TEXT NOT NULL DEFAULT '',
        category TEXT NOT NULL DEFAULT '',
        validation_status TEXT NOT NULL DEFAULT 'pending' CHECK (validation_status IN ('pending','validated')),
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        deleted_at INTEGER
    );
    CREATE INDEX idx_articles_source ON legal_articles(source_id);

    CREATE TABLE question_articles (
        question_id TEXT NOT NULL REFERENCES questions(id) ON DELETE CASCADE,
        article_id TEXT NOT NULL REFERENCES legal_articles(id) ON DELETE CASCADE,
        PRIMARY KEY (question_id, article_id)
    );

    CREATE TABLE block_items (
        id TEXT PRIMARY KEY,
        block_id TEXT NOT NULL REFERENCES class_blocks(id) ON DELETE CASCADE,
        item_type TEXT NOT NULL CHECK (item_type IN ('resource','question','article')),
        resource_id TEXT REFERENCES resources(id),
        question_id TEXT REFERENCES questions(id),
        article_id TEXT REFERENCES legal_articles(id),
        page_from INTEGER,
        page_to INTEGER,
        position INTEGER NOT NULL
    );
    CREATE INDEX idx_items_block ON block_items(block_id);

    CREATE TABLE class_sessions (
        id TEXT PRIMARY KEY,
        -- Sin clave foránea: el historial se conserva aunque la clase se elimine.
        class_id TEXT,
        class_title TEXT NOT NULL,
        group_label TEXT NOT NULL DEFAULT '',
        started_at INTEGER NOT NULL,
        ended_at INTEGER
    );

    CREATE TABLE live_activities (
        id TEXT PRIMARY KEY,
        session_id TEXT REFERENCES class_sessions(id) ON DELETE CASCADE,
        question_id TEXT,
        question_text TEXT NOT NULL,
        options_json TEXT NOT NULL,
        correct_index INTEGER,
        launched_at INTEGER NOT NULL,
        closed_at INTEGER,
        participants INTEGER NOT NULL DEFAULT 0,
        counts_json TEXT NOT NULL DEFAULT '[]'
    );
    CREATE INDEX idx_activities_session ON live_activities(session_id);

    CREATE TABLE live_responses (
        id TEXT PRIMARY KEY,
        activity_id TEXT NOT NULL REFERENCES live_activities(id) ON DELETE CASCADE,
        alias TEXT NOT NULL,
        option_index INTEGER NOT NULL,
        answered_at INTEGER NOT NULL
    );

    CREATE TABLE settings (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );

    CREATE TABLE ai_history (
        id TEXT PRIMARY KEY,
        action TEXT NOT NULL,
        provider TEXT NOT NULL,
        model TEXT NOT NULL,
        item_count INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL
    );
    "#,
    // v2 — diapositivas propias: tipo 'slides' y su contenido (JSON).
    // SQLite no permite cambiar un CHECK: se reconstruye la tabla (procedimiento oficial).
    r#"
    CREATE TABLE resources_new (
        id TEXT PRIMARY KEY,
        kind TEXT NOT NULL CHECK (kind IN ('pdf','video','image','link','slides')),
        title TEXT NOT NULL,
        original_name TEXT,
        rel_path TEXT,
        size_bytes INTEGER,
        sha256 TEXT,
        page_count INTEGER,
        duration_s REAL,
        url TEXT,
        status TEXT NOT NULL DEFAULT 'ok' CHECK (status IN ('ok','missing','unplayable')),
        module_id TEXT REFERENCES modules(id),
        imported_at INTEGER NOT NULL,
        deleted_at INTEGER,
        content_json TEXT
    );
    INSERT INTO resources_new (id, kind, title, original_name, rel_path, size_bytes, sha256, page_count, duration_s, url, status, module_id, imported_at, deleted_at)
        SELECT id, kind, title, original_name, rel_path, size_bytes, sha256, page_count, duration_s, url, status, module_id, imported_at, deleted_at FROM resources;
    DROP TABLE resources;
    ALTER TABLE resources_new RENAME TO resources;
    CREATE INDEX idx_resources_sha ON resources(sha256);
    "#,
    // v3 — resumen de cada artículo, escrito por el profesor o borrador de la IA.
    // Solo un resumen revisado («approved») se muestra en el proyector.
    r#"
    ALTER TABLE legal_articles ADD COLUMN summary TEXT NOT NULL DEFAULT '';
    ALTER TABLE legal_articles ADD COLUMN summary_status TEXT NOT NULL DEFAULT 'none'
        CHECK (summary_status IN ('none','draft','approved'));
    "#,
    // v4 — temas (etiquetas) de los materiales, para encontrarlos rápido.
    r#"
    -- tag_key: el tema en minúsculas y sin tildes (para que «SEÑALES», «Señales» y
    -- «señales», o «Técnica» y «tecnica», sean el mismo tema).
    CREATE TABLE resource_tags (
        resource_id TEXT NOT NULL REFERENCES resources(id) ON DELETE CASCADE,
        tag TEXT NOT NULL,
        tag_key TEXT NOT NULL,
        PRIMARY KEY (resource_id, tag_key)
    );
    CREATE INDEX idx_resource_tags_key ON resource_tags(tag_key);
    "#,
    // v5 — normativa como se consulta en clase: cómo se actualizó cada artículo
    // («Artículo modificado por el artículo 15 de la Ley … de 2016»), favoritos e
    // infracciones con su multa (en salarios mínimos diarios o UVB).
    r#"
    ALTER TABLE legal_articles ADD COLUMN modifications TEXT NOT NULL DEFAULT '';
    ALTER TABLE legal_articles ADD COLUMN favorite INTEGER NOT NULL DEFAULT 0;
    CREATE TABLE infractions (
        id TEXT PRIMARY KEY,
        source_id TEXT NOT NULL REFERENCES legal_sources(id),
        code TEXT NOT NULL DEFAULT '',
        title TEXT NOT NULL DEFAULT '',
        text TEXT NOT NULL DEFAULT '',
        smldv REAL,
        uvb REAL,
        immobilization INTEGER NOT NULL DEFAULT 0,
        legal_refs TEXT NOT NULL DEFAULT '',
        explanation TEXT NOT NULL DEFAULT '',
        modifications TEXT NOT NULL DEFAULT '',
        favorite INTEGER NOT NULL DEFAULT 0,
        validation_status TEXT NOT NULL DEFAULT 'pending' CHECK (validation_status IN ('pending','validated')),
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        deleted_at INTEGER
    );
    CREATE INDEX idx_infractions_source ON infractions(source_id);
    "#,
    // v6 — PowerPoint con textos editables: se guarda el .pptx original, el fondo sin
    // textos (PDF) y dónde está cada cuadro de texto.
    r#"
    ALTER TABLE resources ADD COLUMN source_rel_path TEXT;
    ALTER TABLE resources ADD COLUMN bg_rel_path TEXT;
    ALTER TABLE resources ADD COLUMN layout_json TEXT;
    "#,
    // v7 — el PowerPoint que se trae desde el editor de diapositivas queda dentro de
    // la presentación: no aparece aparte en Materiales mientras una la use.
    // Los que ya se habían traído así (usados por una presentación y en ninguna clase)
    // se marcan igual.
    r#"
    ALTER TABLE resources ADD COLUMN source_only INTEGER NOT NULL DEFAULT 0;
    UPDATE resources SET source_only = 1
     WHERE kind = 'pdf' AND deleted_at IS NULL
       AND EXISTS (SELECT 1 FROM resources d WHERE d.kind = 'slides' AND d.deleted_at IS NULL
                     AND d.content_json LIKE '%"pdfId":"' || resources.id || '"%')
       AND NOT EXISTS (SELECT 1 FROM block_items i WHERE i.resource_id = resources.id);
    "#,
    // v8 — guías de estudio (por ejemplo, el manual oficial de conducción): se separan
    // por secciones, en el orden del documento, y cada una recuerda su página del PDF.
    r#"
    ALTER TABLE legal_sources ADD COLUMN kind TEXT NOT NULL DEFAULT 'law';
    ALTER TABLE legal_sources ADD COLUMN resource_id TEXT;
    ALTER TABLE legal_articles ADD COLUMN page INTEGER;
    ALTER TABLE legal_articles ADD COLUMN position INTEGER;
    -- Sugerencias del profesor (Ayuda): se guardan aquí y él decide cuándo enviarlas.
    CREATE TABLE suggestions (
        id TEXT PRIMARY KEY,
        kind TEXT NOT NULL,
        text TEXT NOT NULL,
        app_version TEXT NOT NULL DEFAULT '',
        created_at INTEGER NOT NULL,
        sent_at INTEGER,
        deleted_at INTEGER
    );
    "#,
    // v9 — cómo abrir cada enlace en clase («Cómo abrirlo») y la forma de abrir un
    // video de otra plataforma que funcionó la última vez. JSON:
    // {"mode":"auto|video|page|external","variant":0}. Vacío: automático.
    r#"
    ALTER TABLE resources ADD COLUMN link_opts TEXT;
    "#,
];

pub fn schema_version() -> i32 {
    MIGRATIONS.len() as i32
}

/// Abre (o crea) la base de datos y aplica las migraciones pendientes.
/// Si hay que migrar una base existente, antes se guarda una copia en `backups_dir`.
pub fn open(path: &Path, backups_dir: &Path) -> AppResult<Connection> {
    let existed = path.exists();
    let conn = Connection::open(path)?;
    configure(&conn)?;
    let current: i32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let target = schema_version();
    if current > target {
        return Err(AppError::user(
            "Estos datos fueron creados con una versión más nueva de Aula Digital. \
             Actualice la aplicación para abrirlos.",
        ));
    }
    if existed && current > 0 && current < target {
        std::fs::create_dir_all(backups_dir)?;
        let dest = backups_dir.join(format!(
            "antes-de-actualizar-v{current}-{}.sqlite3",
            crate::util::now_ms()
        ));
        conn.execute("VACUUM INTO ?1", [dest.to_string_lossy().to_string()])?;
    }
    migrate(&conn, current)?;
    Ok(conn)
}

/// Base de datos en memoria (tests).
pub fn open_in_memory() -> AppResult<Connection> {
    let conn = Connection::open_in_memory()?;
    configure(&conn)?;
    migrate(&conn, 0)?;
    Ok(conn)
}

fn configure(conn: &Connection) -> AppResult<()> {
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.busy_timeout(Duration::from_secs(5))?;
    register_functions(conn)?;
    Ok(())
}

/// Funciones propias para las consultas. `sin_tildes(texto)`: minúsculas y sin
/// tildes, para que «senales» encuentre «Señales» (el `LIKE` de SQLite solo ignora
/// mayúsculas en las letras sin tilde). Hay que registrarla en cada conexión.
pub fn register_functions(conn: &Connection) -> AppResult<()> {
    use rusqlite::functions::FunctionFlags;
    conn.create_scalar_function("sin_tildes", 1, FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC, |ctx| {
        Ok(match ctx.get_raw(0) {
            rusqlite::types::ValueRef::Text(t) => Some(crate::util::fold(&String::from_utf8_lossy(t))),
            rusqlite::types::ValueRef::Null => None,
            other => Some(crate::util::fold(&match other {
                rusqlite::types::ValueRef::Integer(i) => i.to_string(),
                rusqlite::types::ValueRef::Real(f) => f.to_string(),
                _ => String::new(),
            })),
        })
    })?;
    Ok(())
}

/// Aplica las migraciones pendientes. Las claves foráneas se desactivan durante
/// la migración (necesario para reconstruir tablas) y se verifican al final.
fn migrate(conn: &Connection, from: i32) -> AppResult<()> {
    conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
    let result = (|| -> AppResult<()> {
        for (i, sql) in MIGRATIONS.iter().enumerate() {
            let version = i as i32 + 1;
            if from < version {
                if let Err(e) = conn.execute_batch(&format!(
                    "BEGIN;\n{sql}\nPRAGMA user_version = {version};\nCOMMIT;"
                )) {
                    let _ = conn.execute_batch("ROLLBACK;");
                    return Err(e.into());
                }
            }
        }
        let broken: i32 = conn.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0))?;
        if broken > 0 {
            return Err(AppError::user("Los datos tienen referencias inconsistentes. Restaure una copia de seguridad."));
        }
        Ok(())
    })();
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_apply_and_are_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("aula.sqlite3");
        let backups = dir.path().join("backups");
        {
            let conn = open(&path, &backups).unwrap();
            let v: i32 = conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
            assert_eq!(v, schema_version());
        }
        // Reabrir no vuelve a migrar ni falla.
        let conn = open(&path, &backups).unwrap();
        let n: i32 = conn
            .query_row("SELECT count(*) FROM sqlite_master WHERE type='table'", [], |r| r.get(0))
            .unwrap();
        assert!(n >= 15);
    }

    #[test]
    fn v1_data_survives_migration_to_v2() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("aula.sqlite3");
        {
            // Base de datos de la versión 1 con un material usado en una clase.
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "foreign_keys", "ON").unwrap();
            conn.execute_batch(&format!("BEGIN;\n{}\nPRAGMA user_version = 1;\nCOMMIT;", MIGRATIONS[0])).unwrap();
            conn.execute_batch(
                "INSERT INTO classes (id, title, created_at, updated_at) VALUES ('c', 'Clase', 1, 1);
                 INSERT INTO class_blocks (id, class_id, title, kind, position) VALUES ('b', 'c', 'Parte', 'content', 0);
                 INSERT INTO resources (id, kind, title, rel_path, sha256, imported_at) VALUES ('r', 'pdf', 'Diapos', 'x.pdf', 'abc', 1);
                 INSERT INTO block_items (id, block_id, item_type, resource_id, position) VALUES ('i', 'b', 'resource', 'r', 0);",
            )
            .unwrap();
        }
        let backups = dir.path().join("backups");
        let conn = open(&path, &backups).unwrap();
        let v: i32 = conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(v, schema_version());
        let title: String = conn.query_row("SELECT title FROM resources WHERE id = 'r'", [], |r| r.get(0)).unwrap();
        assert_eq!(title, "Diapos");
        // La referencia del contenido de la clase sigue funcionando.
        let n: i32 = conn
            .query_row("SELECT count(*) FROM block_items i JOIN resources r ON r.id = i.resource_id", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        // Ahora se aceptan diapositivas y las claves foráneas siguen activas.
        conn.execute("INSERT INTO resources (id, kind, title, imported_at, content_json) VALUES ('s', 'slides', 'Mis diapositivas', 1, '{}')", [])
            .unwrap();
        assert!(conn.execute("INSERT INTO block_items (id, block_id, item_type, resource_id, position) VALUES ('x', 'b', 'resource', 'nada', 1)", []).is_err());
        // Se guardó una copia antes de actualizar.
        assert!(std::fs::read_dir(&backups).unwrap().count() >= 1);
    }

    #[test]
    fn powerpoints_already_brought_into_a_presentation_stop_showing_twice() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("aula.sqlite3");
        {
            // Versión 6: el PowerPoint convertido y la presentación que lo usa.
            let conn = Connection::open(&path).unwrap();
            let mut batch = String::from("BEGIN;\n");
            for m in &MIGRATIONS[..6] {
                batch.push_str(m);
            }
            batch.push_str("PRAGMA user_version = 6;\nCOMMIT;");
            conn.execute_batch(&batch).unwrap();
            conn.execute_batch(
                r#"INSERT INTO resources (id, kind, title, rel_path, sha256, imported_at) VALUES ('ppt', 'pdf', 'Tarjetas', 'a.pdf', 'a', 1);
                   INSERT INTO resources (id, kind, title, rel_path, sha256, imported_at) VALUES ('pdf', 'pdf', 'Lectura', 'b.pdf', 'b', 1);
                   INSERT INTO resources (id, kind, title, imported_at, content_json)
                     VALUES ('deck', 'slides', 'Tarjetas', 1, '{"theme":"blue","slides":[{"id":"s","layout":"page","pdfId":"ppt","pdfPage":1}]}');"#,
            )
            .unwrap();
        }
        let conn = open(&path, &dir.path().join("backups")).unwrap();
        let only: Vec<(String, i64)> = conn
            .prepare("SELECT id, source_only FROM resources ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(only, vec![("deck".into(), 0), ("pdf".into(), 0), ("ppt".into(), 1)]);
    }

    #[test]
    fn los_enlaces_de_la_version_8_siguen_iguales_y_ganan_como_abrirlo() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("aula.sqlite3");
        {
            // Versión 8: un enlace a una página, un video de Facebook y un PDF, usados en una clase.
            let conn = Connection::open(&path).unwrap();
            let mut batch = String::from("BEGIN;\n");
            for m in &MIGRATIONS[..8] {
                batch.push_str(m);
            }
            batch.push_str("PRAGMA user_version = 8;\nCOMMIT;");
            conn.execute_batch(&batch).unwrap();
            conn.execute_batch(
                r#"INSERT INTO classes (id, title, created_at, updated_at) VALUES ('c', 'Clase', 1, 1);
                   INSERT INTO class_blocks (id, class_id, title, kind, position) VALUES ('b', 'c', 'Parte', 'content', 0);
                   INSERT INTO resources (id, kind, title, url, imported_at) VALUES ('pagina', 'link', 'Consulta', 'https://www.runt.gov.co/consulta', 1);
                   INSERT INTO resources (id, kind, title, url, imported_at) VALUES ('video', 'link', 'Glorietas', 'https://www.facebook.com/reel/1195289147628387', 2);
                   INSERT INTO resources (id, kind, title, rel_path, sha256, imported_at) VALUES ('pdf', 'pdf', 'Lectura', 'a.pdf', 'a', 3);
                   INSERT INTO block_items (id, block_id, item_type, resource_id, position) VALUES ('i', 'b', 'resource', 'video', 0);"#,
            )
            .unwrap();
        }
        let backups = dir.path().join("backups");
        let conn = open(&path, &backups).unwrap();
        let v: i32 = conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(v, schema_version());
        assert!(schema_version() >= 9);
        // La columna nueva existe y está vacía: todos los enlaces quedan en «Automático».
        let empty: i32 = conn.query_row("SELECT count(*) FROM resources WHERE link_opts IS NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(empty, 3);
        // Los materiales se leen como antes, y los enlaces dicen qué son.
        use crate::models::{LinkMode, LinkTargetKind};
        use crate::repo::resources::get_resource;
        let page = get_resource(&conn, "pagina").unwrap();
        assert_eq!(page.url.as_deref(), Some("https://www.runt.gov.co/consulta"));
        assert_eq!(page.link_opts.map(|o| (o.mode, o.variant)), Some((LinkMode::Auto, 0)));
        assert_eq!(page.link_info.as_ref().map(|i| (i.target, i.label.as_str())), Some((LinkTargetKind::Page, "Página web")));
        let video = get_resource(&conn, "video").unwrap();
        assert_eq!(video.usage_count, 1, "la clase sigue usando el enlace");
        assert_eq!(video.link_info.as_ref().map(|i| (i.target, i.label.as_str())), Some((LinkTargetKind::BrowserVideo, "Video de Facebook")));
        let pdf = get_resource(&conn, "pdf").unwrap();
        assert!(pdf.link_opts.is_none() && pdf.link_info.is_none(), "solo los enlaces tienen «Cómo abrirlo»");
        // Se guardó una copia antes de actualizar.
        assert!(std::fs::read_dir(&backups).unwrap().count() >= 1);
        // Y lo que se guarde ahora se vuelve a leer.
        conn.execute(r#"UPDATE resources SET link_opts = '{"mode":"external","variant":0}' WHERE id = 'video'"#, []).unwrap();
        let video = get_resource(&conn, "video").unwrap();
        assert_eq!(video.link_opts.map(|o| o.mode), Some(LinkMode::External));
        assert_eq!(video.link_info.map(|i| i.target), Some(LinkTargetKind::External));
    }

    #[test]
    fn newer_database_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("aula.sqlite3");
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "user_version", 999).unwrap();
        }
        let err = open(&path, &dir.path().join("b")).unwrap_err();
        assert!(matches!(err, AppError::User(_)));
    }
}
