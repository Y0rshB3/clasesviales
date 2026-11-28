//! Biblioteca de archivos administrada por Aula Digital.
//!
//! - Los archivos se **copian** (el original nunca se modifica) con un UUID como nombre.
//! - Se valida extensión, firma real del archivo y tamaño. Nunca se ejecutan.
//! - Se sirven por identificador (no por ruta), con soporte de rangos para videos.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{AppError, AppResult};
use crate::models::{ResourceKind, ResourceStatus};

const MB: u64 = 1024 * 1024;

#[derive(Debug)]
pub struct FileType {
    pub kind: ResourceKind,
    pub ext: &'static str,
    pub mime: &'static str,
    pub max_bytes: u64,
    /// Presentación de PowerPoint/Impress: se convierte a PDF antes de guardarla.
    pub convert: bool,
}

/// Clasifica por extensión. Devuelve un mensaje útil para formatos no admitidos.
pub fn classify(path: &Path) -> AppResult<FileType> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();
    let t = |kind, ext, mime, max_mb: u64| Ok(FileType { kind, ext, mime, max_bytes: max_mb * MB, convert: false });
    let pres = |ext| Ok(FileType { kind: ResourceKind::Pdf, ext, mime: "application/pdf", max_bytes: 500 * MB, convert: true });
    match ext.as_str() {
        "pdf" => t(ResourceKind::Pdf, "pdf", "application/pdf", 1024),
        "mp4" | "m4v" => t(ResourceKind::Video, "mp4", "video/mp4", 8 * 1024),
        "webm" => t(ResourceKind::Video, "webm", "video/webm", 8 * 1024),
        "mov" => t(ResourceKind::Video, "mov", "video/mp4", 8 * 1024),
        "jpg" | "jpeg" => t(ResourceKind::Image, "jpg", "image/jpeg", 100),
        "png" => t(ResourceKind::Image, "png", "image/png", 100),
        "gif" => t(ResourceKind::Image, "gif", "image/gif", 100),
        "webp" => t(ResourceKind::Image, "webp", "image/webp", 100),
        "pptx" => pres("pptx"),
        "ppsx" => pres("ppsx"),
        "ppt" => pres("ppt"),
        "pps" => pres("pps"),
        "odp" => pres("odp"),
        "key" => Err(AppError::user(
            "Las presentaciones de Keynote se agregan como PDF: en Keynote use Archivo → Exportar a → PDF.",
        )),
        "doc" | "docx" | "odt" => Err(AppError::user(
            "Los documentos de Word se agregan como PDF: use Archivo → Guardar como → PDF. Si son preguntas, use «Pegar preguntas».",
        )),
        "avi" | "mkv" | "wmv" | "flv" | "mpg" | "mpeg" => Err(AppError::user(
            "Este formato de video no se puede reproducir. Conviértalo a MP4 (por ejemplo, con el programa gratuito HandBrake).",
        )),
        "" => Err(AppError::user("El archivo no tiene extensión; no se reconoce su tipo.")),
        other => Err(AppError::user(format!(
            "Los archivos .{other} no se pueden agregar. Se admiten PDF, videos MP4 e imágenes (JPG, PNG)."
        ))),
    }
}

/// Comprueba la firma del archivo (los primeros bytes) para no confiar solo en la extensión.
pub fn sniff_matches(kind: ResourceKind, ext: &str, head: &[u8]) -> bool {
    match (kind, ext) {
        // PowerPoint moderno y OpenDocument son ZIP; PowerPoint 97-2003 es OLE.
        (_, "pptx" | "ppsx" | "odp") => head.starts_with(b"PK\x03\x04"),
        (_, "ppt" | "pps") => head.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]),
        (ResourceKind::Pdf, _) => head.windows(5).take(1024).any(|w| w == b"%PDF-"),
        (ResourceKind::Video, "webm") => head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]),
        (ResourceKind::Video, _) => head.len() >= 12 && &head[4..8] == b"ftyp",
        (ResourceKind::Image, "jpg") => head.starts_with(&[0xFF, 0xD8, 0xFF]),
        (ResourceKind::Image, "png") => head.starts_with(&[0x89, b'P', b'N', b'G']),
        (ResourceKind::Image, "gif") => head.starts_with(b"GIF8"),
        (ResourceKind::Image, "webp") => head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP",
        _ => false,
    }
}

pub fn mime_for_rel(rel: &str) -> &'static str {
    match rel.rsplit('.').next().unwrap_or("") {
        "pdf" => "application/pdf",
        "mp4" | "mov" => "video/mp4",
        "webm" => "video/webm",
        "jpg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

/// Título legible a partir del nombre de archivo.
pub fn title_from_path(path: &Path) -> String {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Material");
    let t: String = stem.replace(['_', '-'], " ").split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        "Material".into()
    } else {
        t.chars().take(200).collect()
    }
}

pub struct CopiedFile {
    pub rel_path: String,
    pub sha256: String,
    pub size: u64,
}

/// Verifica tamaño y firma del archivo (sin copiarlo).
pub fn check_source(src: &Path, ft: &FileType) -> AppResult<u64> {
    let meta = std::fs::metadata(src)?;
    if !meta.is_file() {
        return Err(AppError::user("Solo se pueden agregar archivos, no carpetas."));
    }
    if meta.len() == 0 {
        return Err(AppError::user("El archivo está vacío."));
    }
    if meta.len() > ft.max_bytes {
        return Err(AppError::user(format!("El archivo es demasiado grande (máximo {} MB para este tipo).", ft.max_bytes / MB)));
    }
    let mut head = vec![0u8; 2048];
    let n = read_up_to(&mut File::open(src)?, &mut head)?;
    head.truncate(n);
    if !sniff_matches(ft.kind, ft.ext, &head) {
        return Err(AppError::user(
            "El contenido del archivo no coincide con su tipo (puede estar dañado o tener la extensión equivocada).",
        ));
    }
    Ok(meta.len())
}

/// SHA-256 de un archivo (lectura por partes).
pub fn sha256_file(path: &Path) -> AppResult<String> {
    let mut f = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; MB as usize];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Copia `src` a la biblioteca calculando el SHA-256 en la misma pasada.
pub fn copy_into_library(src: &Path, library: &Path, ft: &FileType) -> AppResult<CopiedFile> {
    let meta = std::fs::metadata(src)?;
    if !meta.is_file() {
        return Err(AppError::user("Solo se pueden agregar archivos, no carpetas."));
    }
    if meta.len() == 0 {
        return Err(AppError::user("El archivo está vacío."));
    }
    if meta.len() > ft.max_bytes {
        return Err(AppError::user(format!(
            "El archivo es demasiado grande (máximo {} MB para este tipo).",
            ft.max_bytes / MB
        )));
    }
    let mut input = File::open(src)?;
    let mut head = vec![0u8; 2048];
    let n = read_up_to(&mut input, &mut head)?;
    head.truncate(n);
    if !sniff_matches(ft.kind, ft.ext, &head) {
        return Err(AppError::user(
            "El contenido del archivo no coincide con su tipo (puede estar dañado o tener la extensión equivocada).",
        ));
    }
    input.seek(SeekFrom::Start(0))?;
    std::fs::create_dir_all(library)?;
    let name = format!("{}.{}", crate::util::new_id(), ft.ext);
    let tmp = library.join(format!("{name}.part"));
    let result = (|| -> AppResult<(String, u64)> {
        let mut out = File::create(&tmp)?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; MB as usize];
        let mut total = 0u64;
        loop {
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n])?;
            total += n as u64;
        }
        out.sync_all()?;
        Ok((hex::encode(hasher.finalize()), total))
    })();
    match result {
        Ok((sha, size)) => {
            std::fs::rename(&tmp, library.join(&name))?;
            Ok(CopiedFile { rel_path: name, sha256: sha, size })
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

fn read_up_to(f: &mut File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut total = 0;
    while total < buf.len() {
        let n = f.read(&mut buf[total..])?;
        if n == 0 {
            break;
        }
        total += n;
    }
    Ok(total)
}

/// Resuelve una ruta relativa de la biblioteca, impidiendo salir de ella.
pub fn resolve(library: &Path, rel: &str) -> AppResult<PathBuf> {
    let valid = !rel.is_empty()
        && rel.len() < 100
        && rel.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
        && !rel.starts_with('.')
        && !rel.contains("..");
    if !valid {
        return Err(AppError::Forbidden);
    }
    Ok(library.join(rel))
}

pub fn remove_file(library: &Path, rel: &str) {
    if let Ok(p) = resolve(library, rel) {
        let _ = std::fs::remove_file(p);
    }
}

/// Respuesta HTTP genérica para servir archivos (Tauri y el puente la usan igual).
#[derive(Debug)]
pub struct FileResponse {
    pub status: u16,
    pub content_type: &'static str,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl FileResponse {
    pub fn error(status: u16) -> Self {
        FileResponse { status, content_type: "text/plain", headers: vec![], body: vec![] }
    }
}

/// Lee el archivo completo o el rango pedido (`Range: bytes=a-b`).
/// Para no cargar videos completos en memoria, cada respuesta parcial se limita a 4 MB.
pub fn serve(path: &Path, rel: &str, range: Option<&str>) -> FileResponse {
    const CHUNK: u64 = 4 * MB;
    const FULL_LIMIT: u64 = 256 * MB;
    let mime = mime_for_rel(rel);
    let Ok(mut f) = File::open(path) else {
        return FileResponse::error(404);
    };
    let Ok(len) = f.metadata().map(|m| m.len()) else {
        return FileResponse::error(500);
    };
    let base_headers = || {
        vec![
            ("Accept-Ranges", "bytes".to_string()),
            ("Cache-Control", "no-store".to_string()),
            ("X-Content-Type-Options", "nosniff".to_string()),
        ]
    };
    let parsed = range.and_then(|r| parse_range(r, len));
    match (range, parsed) {
        (Some(_), None) => {
            let mut headers = base_headers();
            headers.push(("Content-Range", format!("bytes */{len}")));
            FileResponse { status: 416, content_type: mime, headers, body: vec![] }
        }
        (Some(_), Some((start, end_req))) => {
            let end = end_req.min(start + CHUNK - 1).min(len - 1);
            let mut body = vec![0u8; (end - start + 1) as usize];
            if f.seek(SeekFrom::Start(start)).is_err() || f.read_exact(&mut body).is_err() {
                return FileResponse::error(500);
            }
            let mut headers = base_headers();
            headers.push(("Content-Range", format!("bytes {start}-{end}/{len}")));
            FileResponse { status: 206, content_type: mime, headers, body }
        }
        (None, _) if len > FULL_LIMIT => {
            // Archivo muy grande pedido sin rango: se entrega el primer fragmento.
            let end = (CHUNK - 1).min(len - 1);
            let mut body = vec![0u8; (end + 1) as usize];
            if f.read_exact(&mut body).is_err() {
                return FileResponse::error(500);
            }
            let mut headers = base_headers();
            headers.push(("Content-Range", format!("bytes 0-{end}/{len}")));
            FileResponse { status: 206, content_type: mime, headers, body }
        }
        (None, _) => {
            let mut body = Vec::with_capacity(len as usize);
            if f.read_to_end(&mut body).is_err() {
                return FileResponse::error(500);
            }
            FileResponse { status: 200, content_type: mime, headers: base_headers(), body }
        }
    }
}

/// `bytes=a-b`, `bytes=a-` o `bytes=-n`. Devuelve (inicio, fin) inclusivos.
pub fn parse_range(header: &str, len: u64) -> Option<(u64, u64)> {
    if len == 0 {
        return None;
    }
    let spec = header.trim().strip_prefix("bytes=")?;
    let first = spec.split(',').next()?.trim();
    let (a, b) = first.split_once('-')?;
    let (start, end) = match (a.trim(), b.trim()) {
        ("", n) => {
            let n: u64 = n.parse().ok()?;
            if n == 0 {
                return None;
            }
            (len.saturating_sub(n), len - 1)
        }
        (s, "") => (s.parse().ok()?, len - 1),
        (s, e) => (s.parse().ok()?, e.parse::<u64>().ok()?.min(len - 1)),
    };
    if start > end || start >= len {
        return None;
    }
    Some((start, end))
}

/// Marca como "missing" los materiales cuyo archivo ya no existe (y al revés).
pub fn check_missing(conn: &rusqlite::Connection, library: &Path) -> AppResult<usize> {
    let mut missing = 0;
    for (id, rel, status) in crate::repo::resources::all_file_paths(conn)? {
        let exists = resolve(library, &rel).map(|p| p.is_file()).unwrap_or(false);
        if !exists {
            missing += 1;
            if status != "missing" {
                crate::repo::resources::set_status(conn, &id, ResourceStatus::Missing)?;
            }
        } else if status == "missing" {
            crate::repo::resources::set_status(conn, &id, ResourceStatus::Ok)?;
        }
    }
    Ok(missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_and_friendly_errors() {
        assert_eq!(classify(Path::new("a.PDF")).unwrap().kind, ResourceKind::Pdf);
        assert_eq!(classify(Path::new("b.mp4")).unwrap().kind, ResourceKind::Video);
        let err = classify(Path::new("c.key")).unwrap_err().to_string();
        assert!(err.contains("PDF"));
        let ppt = classify(Path::new("c.PPTX")).unwrap();
        assert!(ppt.convert && ppt.kind == ResourceKind::Pdf);
        assert!(sniff_matches(ResourceKind::Pdf, "pptx", b"PK\x03\x04resto"));
        assert!(!sniff_matches(ResourceKind::Pdf, "pptx", b"MZ ejecutable"));
        assert!(classify(Path::new("d.exe")).is_err());
    }

    #[test]
    fn sniff_rejects_renamed_files() {
        assert!(sniff_matches(ResourceKind::Pdf, "pdf", b"%PDF-1.7\n..."));
        assert!(!sniff_matches(ResourceKind::Pdf, "pdf", b"MZ\x90\x00 this is an exe"));
        let mp4 = [0, 0, 0, 0x18, b'f', b't', b'y', b'p', b'i', b's', b'o', b'm'];
        assert!(sniff_matches(ResourceKind::Video, "mp4", &mp4));
        assert!(sniff_matches(ResourceKind::Image, "png", &[0x89, b'P', b'N', b'G', 0x0D]));
    }

    #[test]
    fn resolve_blocks_traversal() {
        let lib = Path::new("/lib");
        assert!(resolve(lib, "../etc/passwd").is_err());
        assert!(resolve(lib, "..\\windows").is_err());
        assert!(resolve(lib, "/etc/passwd").is_err());
        assert!(resolve(lib, "C:evil").is_err());
        assert!(resolve(lib, "6f1c-aa.pdf").is_ok());
    }

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=900-", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=0-5000", 1000), Some((0, 999)));
        assert_eq!(parse_range("bytes=2000-", 1000), None);
        assert_eq!(parse_range("items=0-1", 1000), None);
    }

    #[test]
    fn copy_dedupe_hash_and_serve_range() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("Clase_1-señales.pdf");
        let mut content = b"%PDF-1.4\n".to_vec();
        content.extend(std::iter::repeat_n(b'x', 10_000));
        std::fs::write(&src, &content).unwrap();
        let lib = dir.path().join("lib");
        let ft = classify(&src).unwrap();
        let a = copy_into_library(&src, &lib, &ft).unwrap();
        let b = copy_into_library(&src, &lib, &ft).unwrap();
        assert_eq!(a.sha256, b.sha256);
        assert_eq!(a.size, content.len() as u64);
        assert_eq!(title_from_path(&src), "Clase 1 señales");
        let p = resolve(&lib, &a.rel_path).unwrap();
        let r = serve(&p, &a.rel_path, Some("bytes=0-3"));
        assert_eq!(r.status, 206);
        assert_eq!(r.body, b"%PDF");
        let full = serve(&p, &a.rel_path, None);
        assert_eq!(full.status, 200);
        assert_eq!(full.body.len(), content.len());
        let bad = serve(&p, &a.rel_path, Some("bytes=999999-"));
        assert_eq!(bad.status, 416);
    }

    #[test]
    fn fake_pdf_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("virus.pdf");
        std::fs::write(&src, b"MZ this is not a pdf").unwrap();
        let ft = classify(&src).unwrap();
        assert!(copy_into_library(&src, &dir.path().join("lib"), &ft).is_err());
    }
}
