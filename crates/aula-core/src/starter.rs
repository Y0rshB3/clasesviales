//! Carga inicial: el manual oficial de conducción que viene con la aplicación (ADR-30).
//!
//! En la carpeta de la carga inicial hay dos archivos: el PDF oficial **sin ningún cambio**
//! y `carga-inicial.json`, que dice cómo se llama y quién lo publica. La primera vez que se
//! abre la aplicación, el PDF se copia a Materiales y la interfaz lo separa por las secciones
//! de su índice, igual que si el profesor lo hubiera traído con «Traer artículos → Desde un
//! PDF». Aquí solo se lee la carpeta: no se descarga nada ni se cambia el documento.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::models::{LegalSource, SourceKind};

/// Nombre del archivo que describe la carga inicial.
pub const MANIFEST: &str = "carga-inicial.json";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    manual: Option<ManualEntry>,
}

/// El manual, tal como lo describe `carga-inicial.json`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualEntry {
    /// Nombre del archivo PDF, en la misma carpeta.
    pub file: String,
    /// Nombre oficial del documento.
    pub name: String,
    /// Quién lo publica.
    #[serde(default)]
    pub issuer: String,
    /// Página oficial donde se consigue (puede ir vacía).
    #[serde(default)]
    pub url: String,
    /// Nota que queda en la fuente (edición, «copia sin cambios»…).
    #[serde(default)]
    pub notes: String,
}

/// El manual de la carga inicial, ya copiado a Materiales: lo que la interfaz necesita
/// para separarlo por secciones y guardarlo como guía de estudio.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StarterManual {
    /// El PDF en Materiales.
    pub resource_id: String,
    pub name: String,
    pub issuer: String,
    pub url: String,
    pub notes: String,
}

/// El manual que hay en la carpeta de la carga inicial, con la ruta de su PDF.
/// `None` si no hay carpeta, si falta alguno de los dos archivos o si la descripción no
/// sirve: en ese caso la aplicación funciona igual y el profesor trae su propio PDF.
pub fn manual_in(dir: &Path) -> Option<(PathBuf, ManualEntry)> {
    let text = std::fs::read_to_string(dir.join(MANIFEST)).ok()?;
    let entry = serde_json::from_str::<Manifest>(&text).ok()?.manual?;
    // Solo un archivo PDF de esa misma carpeta: nada de rutas hacia otro sitio.
    let plain = Path::new(&entry.file).file_name().map(|n| n.to_string_lossy() == entry.file.as_str()).unwrap_or(false);
    if !plain || !entry.file.to_lowercase().ends_with(".pdf") || entry.name.trim().is_empty() {
        return None;
    }
    let path = dir.join(&entry.file);
    path.is_file().then_some((path, entry))
}

/// ¿El profesor ya tiene este manual? Vale el mismo PDF o una guía con el mismo nombre
/// (sin fijarse en tildes ni mayúsculas), por ejemplo otra edición que trajo a mano.
pub fn already_has(sources: &[LegalSource], resource_id: Option<&str>, name: &str) -> bool {
    let wanted = crate::util::fold(name.trim());
    sources.iter().any(|s| {
        (resource_id.is_some() && s.resource_id.as_deref() == resource_id)
            || (s.kind == SourceKind::Guide && crate::util::fold(s.name.trim()) == wanted)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ValidationStatus;

    fn write(dir: &Path, manifest: &str, pdf: Option<&str>) {
        std::fs::write(dir.join(MANIFEST), manifest).unwrap();
        if let Some(name) = pdf {
            std::fs::write(dir.join(name), b"%PDF-1.4 de prueba").unwrap();
        }
    }

    #[test]
    fn lee_el_manual_de_la_carpeta() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            r#"{"manual": {"file": "Manual.pdf", "name": "Manual de prueba", "issuer": "Entidad de prueba", "notes": "Edición de prueba."}}"#,
            Some("Manual.pdf"),
        );
        let (path, entry) = manual_in(dir.path()).unwrap();
        assert_eq!(path, dir.path().join("Manual.pdf"));
        assert_eq!(entry.name, "Manual de prueba");
        assert_eq!(entry.issuer, "Entidad de prueba");
        assert_eq!(entry.url, "");
    }

    #[test]
    fn sin_carpeta_sin_archivo_o_con_una_ruta_rara_no_hay_carga_inicial() {
        let dir = tempfile::tempdir().unwrap();
        assert!(manual_in(&dir.path().join("no-existe")).is_none());
        // Falta el PDF.
        write(dir.path(), r#"{"manual": {"file": "Manual.pdf", "name": "Manual de prueba"}}"#, None);
        assert!(manual_in(dir.path()).is_none());
        // La descripción no es JSON, o no trae manual.
        write(dir.path(), "esto no es json", Some("Manual.pdf"));
        assert!(manual_in(dir.path()).is_none());
        write(dir.path(), "{}", None);
        assert!(manual_in(dir.path()).is_none());
        // Un archivo fuera de la carpeta, o que no es PDF, no se acepta.
        let outside = dir.path().parent().unwrap().join("fuera.pdf");
        std::fs::write(&outside, b"%PDF").unwrap();
        write(dir.path(), r#"{"manual": {"file": "../fuera.pdf", "name": "Manual de prueba"}}"#, None);
        assert!(manual_in(dir.path()).is_none());
        let _ = std::fs::remove_file(outside);
        std::fs::write(dir.path().join("Manual.txt"), b"texto").unwrap();
        write(dir.path(), r#"{"manual": {"file": "Manual.txt", "name": "Manual de prueba"}}"#, None);
        assert!(manual_in(dir.path()).is_none());
        // Sin nombre tampoco.
        write(dir.path(), r#"{"manual": {"file": "Manual.pdf", "name": "  "}}"#, Some("Manual.pdf"));
        assert!(manual_in(dir.path()).is_none());
    }

    fn source(name: &str, kind: SourceKind, resource_id: Option<&str>) -> LegalSource {
        LegalSource {
            id: "f1".into(),
            name: name.into(),
            issuer: String::new(),
            url: String::new(),
            consulted_at: String::new(),
            notes: String::new(),
            validation_status: ValidationStatus::Pending,
            article_count: 3,
            infraction_count: 0,
            kind,
            resource_id: resource_id.map(String::from),
        }
    }

    #[test]
    fn reconoce_el_manual_que_el_profesor_ya_trajo() {
        let name = "Manual de referencia para la conducción de vehículos";
        // El mismo PDF, aunque le haya puesto otro nombre.
        assert!(already_has(&[source("Mi manual", SourceKind::Guide, Some("r1"))], Some("r1"), name));
        // Otra edición con el mismo nombre, escrito sin tildes y en mayúsculas.
        assert!(already_has(&[source("MANUAL DE REFERENCIA PARA LA CONDUCCION DE VEHICULOS ", SourceKind::Guide, Some("r9"))], Some("r1"), name));
        // Otra guía, u otra ley con ese nombre, no cuentan.
        assert!(!already_has(&[source("Guía del motociclista", SourceKind::Guide, Some("r9"))], Some("r1"), name));
        assert!(!already_has(&[source(name, SourceKind::Law, None)], Some("r1"), name));
        assert!(!already_has(&[], None, name));
    }
}
