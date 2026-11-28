//! Copias de seguridad: un archivo .zip con la base de datos y los materiales.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::core::Core;
use crate::error::{AppError, AppResult};
use crate::util::now_ms;

const MANIFEST: &str = "manifest.json";
const DB_NAME: &str = "aula.sqlite3";
const LIB_PREFIX: &str = "biblioteca/";
const AUTO_KEEP: usize = 7;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BackupManifest {
    pub app: String,
    pub schema_version: i32,
    #[ts(type = "number")]
    pub created_at: i64,
    pub modules: i32,
    pub classes: i32,
    pub questions: i32,
    pub resources: i32,
    pub articles: i32,
    pub files: i32,
}

fn counts(conn: &Connection) -> AppResult<(i32, i32, i32, i32, i32)> {
    let c = |t: &str| -> AppResult<i32> {
        Ok(conn.query_row(&format!("SELECT count(*) FROM {t} WHERE deleted_at IS NULL"), [], |r| r.get(0))?)
    };
    Ok((c("modules")?, c("classes")?, c("questions")?, c("resources")?, c("legal_articles")?))
}

fn snapshot_db(conn: &Connection, dest: &Path) -> AppResult<()> {
    let _ = std::fs::remove_file(dest);
    conn.execute("VACUUM INTO ?1", [dest.to_string_lossy().to_string()])?;
    Ok(())
}

/// Crea la copia completa en `dest` (.zip).
pub fn create(core: &Core, dest: &Path) -> AppResult<BackupManifest> {
    let tmp_db = core.paths().data_dir.join(format!("copia-{}.tmp", now_ms()));
    let (manifest, files) = {
        let conn = core.db();
        snapshot_db(&conn, &tmp_db)?;
        let (modules, classes, questions, resources, articles) = counts(&conn)?;
        let files: Vec<String> = conn
            .prepare("SELECT rel_path FROM resources WHERE rel_path IS NOT NULL")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        (
            BackupManifest {
                app: "Aula Digital".into(),
                schema_version: crate::db::schema_version(),
                created_at: now_ms(),
                modules,
                classes,
                questions,
                resources,
                articles,
                files: files.len() as i32,
            },
            files,
        )
    };
    let result = (|| -> AppResult<()> {
        let part = dest.with_extension("zip.part");
        let mut zip = ZipWriter::new(File::create(&part)?);
        let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).large_file(true);
        // Videos e imágenes ya están comprimidos: se guardan tal cual (más rápido).
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored).large_file(true);
        zip.start_file(MANIFEST, deflate).map_err(zip_err)?;
        zip.write_all(serde_json::to_string_pretty(&manifest)?.as_bytes())?;
        zip.start_file(DB_NAME, deflate).map_err(zip_err)?;
        std::io::copy(&mut File::open(&tmp_db)?, &mut zip)?;
        for rel in &files {
            let Ok(path) = crate::library::resolve(&core.paths().library_dir, rel) else { continue };
            let Ok(mut f) = File::open(&path) else { continue };
            let opts = if rel.ends_with(".pdf") { deflate } else { stored };
            zip.start_file(format!("{LIB_PREFIX}{rel}"), opts).map_err(zip_err)?;
            std::io::copy(&mut f, &mut zip)?;
        }
        zip.finish().map_err(zip_err)?;
        std::fs::rename(&part, dest)?;
        Ok(())
    })();
    let _ = std::fs::remove_file(&tmp_db);
    result?;
    Ok(manifest)
}

fn zip_err(e: zip::result::ZipError) -> AppError {
    match e {
        zip::result::ZipError::Io(io) => AppError::Io(io),
        _ => AppError::user("El archivo de copia de seguridad está dañado o no es válido."),
    }
}

/// Lee el resumen de una copia sin restaurarla.
pub fn inspect(path: &Path) -> AppResult<BackupManifest> {
    let mut zip = ZipArchive::new(File::open(path)?).map_err(zip_err)?;
    let mut m = zip.by_name(MANIFEST).map_err(|_| {
        AppError::user("Este archivo no es una copia de seguridad de Aula Digital.")
    })?;
    let mut s = String::new();
    m.by_ref().take(64 * 1024).read_to_string(&mut s)?;
    let manifest: BackupManifest =
        serde_json::from_str(&s).map_err(|_| AppError::user("La copia de seguridad está dañada."))?;
    if manifest.app != "Aula Digital" {
        return Err(AppError::user("Este archivo no es una copia de seguridad de Aula Digital."));
    }
    if manifest.schema_version > crate::db::schema_version() {
        return Err(AppError::user("La copia fue creada con una versión más nueva de Aula Digital."));
    }
    Ok(manifest)
}

/// Restaura una copia. Antes guarda una copia automática de los datos actuales.
pub fn restore(core: &Core, path: &Path) -> AppResult<BackupManifest> {
    if core.classroom.lock().map(|c| c.session.is_some()).unwrap_or(true) {
        return Err(AppError::user("Termine la clase en curso antes de restaurar una copia."));
    }
    let manifest = inspect(path)?;
    let mut zip = ZipArchive::new(File::open(path)?).map_err(zip_err)?;
    let tmp_db = core.paths().data_dir.join(format!("restaurar-{}.tmp", now_ms()));
    let cleanup = |p: &PathBuf| {
        let _ = std::fs::remove_file(p);
    };
    // 1) Extraer y comprobar la base de datos.
    {
        let mut entry = zip.by_name(DB_NAME).map_err(|_| AppError::user("La copia no contiene datos."))?;
        let mut out = File::create(&tmp_db)?;
        std::io::copy(&mut entry, &mut out)?;
    }
    let check = (|| -> AppResult<()> {
        let c = Connection::open(&tmp_db)?;
        let v: i32 = c.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let ok: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        if v < 1 || v > crate::db::schema_version() || ok != "ok" {
            return Err(AppError::user("La base de datos de la copia está dañada."));
        }
        Ok(())
    })();
    if let Err(e) = check {
        cleanup(&tmp_db);
        return Err(e);
    }
    // 2) Extraer materiales (solo nombres válidos: impide "zip slip").
    std::fs::create_dir_all(&core.paths().library_dir)?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(zip_err)?;
        let name = entry.name().map_err(zip_err)?.to_string();
        let Some(rel) = name.strip_prefix(LIB_PREFIX) else { continue };
        let Ok(target) = crate::library::resolve(&core.paths().library_dir, rel) else { continue };
        if entry.is_dir() || target.exists() {
            continue;
        }
        let part = target.with_extension("restaurando");
        let res = (|| -> std::io::Result<()> {
            let mut out = File::create(&part)?;
            std::io::copy(&mut entry, &mut out)?;
            out.sync_all()?;
            std::fs::rename(&part, &target)
        })();
        if let Err(e) = res {
            let _ = std::fs::remove_file(&part);
            cleanup(&tmp_db);
            return Err(e.into());
        }
    }
    // 3) Guardar los datos actuales y reemplazar la base de datos.
    {
        let mut conn = core.db();
        std::fs::create_dir_all(&core.paths().backups_dir)?;
        let before = core.paths().backups_dir.join(format!("antes-de-restaurar-{}.sqlite3", now_ms()));
        snapshot_db(&conn, &before)?;
        // Cerrar la conexión actual antes de reemplazar el archivo.
        *conn = Connection::open_in_memory()?;
        std::fs::copy(&tmp_db, &core.paths().db_path)?;
    }
    cleanup(&tmp_db);
    core.reopen_db()?;
    Ok(manifest)
}

/// Copia automática de la base de datos (al cerrar). Conserva las últimas 7.
pub fn auto_backup(core: &Core) -> AppResult<PathBuf> {
    std::fs::create_dir_all(&core.paths().backups_dir)?;
    // Sufijo único: en Windows el reloj puede repetir el mismo milisegundo.
    let dest = core.paths().backups_dir.join(format!("auto-{}-{}.sqlite3", now_ms(), &crate::util::new_id()[..8]));
    snapshot_db(&core.db(), &dest)?;
    let mut autos: Vec<PathBuf> = std::fs::read_dir(&core.paths().backups_dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with("auto-")).unwrap_or(false))
        .collect();
    autos.sort();
    while autos.len() > AUTO_KEEP {
        let _ = std::fs::remove_file(autos.remove(0));
    }
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{MemorySecrets, NullHost};
    use std::sync::Arc;

    fn core(dir: &Path) -> Core {
        Core::open(dir, Arc::new(NullHost), Arc::new(NullHost), Arc::new(MemorySecrets::default())).unwrap()
    }

    #[test]
    fn create_and_restore_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let c = core(&dir.path().join("datos"));
        crate::repo::classes::create_module(&c.db(), "Normas", "").unwrap();
        let pdf = dir.path().join("a.pdf");
        std::fs::write(&pdf, b"%PDF-1.4 contenido").unwrap();
        let ft = crate::library::classify(&pdf).unwrap();
        let copied = crate::library::copy_into_library(&pdf, &c.paths().library_dir, &ft).unwrap();
        crate::repo::resources::insert_file_resource(
            &c.db(),
            &crate::repo::resources::NewFileResource {
                kind: ft.kind,
                title: "A",
                original_name: "a.pdf",
                rel_path: &copied.rel_path,
                size_bytes: copied.size as i64,
                sha256: &copied.sha256,
                module_id: None,
            },
        )
        .unwrap();
        let zip_path = dir.path().join("copia.zip");
        let m = create(&c, &zip_path).unwrap();
        assert_eq!((m.modules, m.resources, m.files), (1, 1, 1));
        assert_eq!(inspect(&zip_path).unwrap().modules, 1);

        // Restaurar en otra instalación vacía.
        let other = core(&dir.path().join("otra"));
        assert_eq!(crate::repo::classes::list_modules(&other.db()).unwrap().len(), 0);
        restore(&other, &zip_path).unwrap();
        assert_eq!(crate::repo::classes::list_modules(&other.db()).unwrap().len(), 1);
        assert!(other.paths().library_dir.join(&copied.rel_path).is_file());
    }

    #[test]
    fn rejects_foreign_zip_and_zip_slip() {
        let dir = tempfile::tempdir().unwrap();
        let c = core(&dir.path().join("datos"));
        let evil = dir.path().join("evil.zip");
        {
            let mut z = ZipWriter::new(File::create(&evil).unwrap());
            z.start_file("hola.txt", SimpleFileOptions::default()).unwrap();
            z.write_all(b"x").unwrap();
            z.finish().unwrap();
        }
        assert!(inspect(&evil).is_err());
        // Copia válida con una entrada maliciosa: se ignora la entrada.
        let good = dir.path().join("good.zip");
        create(&c, &good).unwrap();
        let mixed = dir.path().join("mixed.zip");
        {
            let mut src = ZipArchive::new(File::open(&good).unwrap()).unwrap();
            let mut z = ZipWriter::new(File::create(&mixed).unwrap());
            for i in 0..src.len() {
                let f = src.by_index(i).unwrap();
                let name = f.name().unwrap().to_string();
                drop(f);
                let mut buf = vec![];
                src.by_name(&name).unwrap().read_to_end(&mut buf).unwrap();
                z.start_file(name, SimpleFileOptions::default()).unwrap();
                z.write_all(&buf).unwrap();
            }
            z.start_file("biblioteca/../../fuera.txt", SimpleFileOptions::default()).unwrap();
            z.write_all(b"malicioso").unwrap();
            z.finish().unwrap();
        }
        restore(&c, &mixed).unwrap();
        assert!(!dir.path().join("fuera.txt").exists());
        assert!(!dir.path().join("datos").join("fuera.txt").exists());
    }

    #[test]
    fn auto_backup_keeps_last_seven() {
        let dir = tempfile::tempdir().unwrap();
        let c = core(&dir.path().join("datos"));
        for _ in 0..9 {
            auto_backup(&c).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        let n = std::fs::read_dir(&c.paths().backups_dir)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with("auto-"))
            .count();
        assert_eq!(n, 7);
    }
}
