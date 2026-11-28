//! Conversión de presentaciones de PowerPoint a PDF con los programas que ya
//! estén instalados en el equipo (Aula Digital no incluye un convertidor propio):
//!
//! 1. Microsoft PowerPoint (Windows), automatizado por COM con PowerShell.
//! 2. LibreOffice (gratuito), en modo sin ventanas.
//!
//! El archivo original nunca se modifica: se trabaja sobre una copia temporal.
//! Al convertir se pierden animaciones, transiciones y videos incrustados.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{AppError, AppResult};

const TIMEOUT: Duration = Duration::from_secs(180);

pub trait Converter: Send + Sync {
    /// Nombre para mostrar al profesor.
    fn name(&self) -> &'static str;
    /// Convierte `input` y devuelve la ruta del PDF creado dentro de `out_dir`.
    fn convert(&self, input: &Path, out_dir: &Path) -> Result<PathBuf, String>;
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConverterStatus {
    /// Programas disponibles, en orden de preferencia.
    pub available: Vec<String>,
    pub message: String,
}

pub fn status(list: &[Box<dyn Converter>]) -> ConverterStatus {
    let available: Vec<String> = list.iter().map(|c| c.name().to_string()).collect();
    let message = match available.first() {
        Some(n) => format!("Las presentaciones de PowerPoint se convertirán automáticamente con {n}."),
        None => "No se encontró PowerPoint ni LibreOffice en este equipo. Instale LibreOffice (gratuito) o exporte la \
                 presentación desde PowerPoint: Archivo → Exportar → PDF."
            .into(),
    };
    ConverterStatus { available, message }
}

/// Detecta los programas instalados.
pub fn detect() -> Vec<Box<dyn Converter>> {
    let mut out: Vec<Box<dyn Converter>> = vec![];
    #[cfg(windows)]
    if powerpoint_installed() {
        out.push(Box::new(PowerPointCom));
    }
    if let Some(exe) = find_soffice() {
        out.push(Box::new(LibreOffice { exe }));
    }
    out
}

/// Ejecuta un proceso con límite de tiempo.
fn run(mut cmd: Command, timeout: Duration) -> Result<(), String> {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|e| format!("no se pudo iniciar: {e}"))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("terminó con error ({status})")),
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("tardó demasiado".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

// ---------------------------------------------------------------------------
// LibreOffice
// ---------------------------------------------------------------------------

pub struct LibreOffice {
    pub exe: PathBuf,
}

/// `file:///` con caracteres especiales codificados (perfil temporal de LibreOffice).
pub fn file_url(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file://");
    if !s.starts_with('/') {
        out.push('/');
    }
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'.' | b'_' | b'-' | b':' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

impl Converter for LibreOffice {
    fn name(&self) -> &'static str {
        "LibreOffice"
    }
    fn convert(&self, input: &Path, out_dir: &Path) -> Result<PathBuf, String> {
        // Perfil propio: funciona aunque el profesor tenga LibreOffice abierto.
        let profile = std::path::absolute(out_dir.join("perfil-libreoffice")).map_err(|e| e.to_string())?;
        let mut cmd = Command::new(&self.exe);
        cmd.arg(format!("-env:UserInstallation={}", file_url(&profile)))
            .args(["--headless", "--norestore", "--nolockcheck", "--nodefault", "--convert-to", "pdf", "--outdir"])
            .arg(out_dir)
            .arg(input);
        run(cmd, TIMEOUT)?;
        let stem = input.file_stem().ok_or("nombre no válido")?;
        Ok(out_dir.join(stem).with_extension("pdf"))
    }
}

pub fn find_soffice() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
            if let Ok(base) = std::env::var(var) {
                let p = PathBuf::from(base).join("LibreOffice").join("program").join("soffice.exe");
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        let mac = PathBuf::from("/Applications/LibreOffice.app/Contents/MacOS/soffice");
        if mac.is_file() {
            return Some(mac);
        }
        let path = std::env::var_os("PATH")?;
        for dir in std::env::split_paths(&path) {
            for name in ["soffice", "libreoffice"] {
                let p = dir.join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Microsoft PowerPoint (Windows)
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub struct PowerPointCom;

#[cfg(windows)]
fn powerpoint_installed() -> bool {
    let mut cmd = Command::new("reg");
    cmd.args(["query", r"HKEY_CLASSES_ROOT\PowerPoint.Application\CLSID"]);
    run(cmd, Duration::from_secs(10)).is_ok()
}

/// Las rutas se pasan por variables de entorno (nunca dentro del script) para
/// evitar problemas con comillas o caracteres especiales en los nombres.
#[cfg(windows)]
const POWERPOINT_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$app = New-Object -ComObject PowerPoint.Application
$pres = $app.Presentations.Open($env:AULA_IN, -1, 0, 0)
try { $pres.SaveAs($env:AULA_OUT, 32) }
finally {
  $pres.Close()
  # Si el profesor tenía otras presentaciones abiertas, PowerPoint sigue abierto.
  if ($app.Presentations.Count -eq 0) { $app.Quit() }
  [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($app)
}
"#;

#[cfg(windows)]
impl Converter for PowerPointCom {
    fn name(&self) -> &'static str {
        "Microsoft PowerPoint"
    }
    fn convert(&self, input: &Path, out_dir: &Path) -> Result<PathBuf, String> {
        let out = out_dir.join("presentacion-convertida.pdf");
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", POWERPOINT_SCRIPT])
            .env("AULA_IN", input)
            .env("AULA_OUT", &out);
        run(cmd, TIMEOUT)?;
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// Flujo
// ---------------------------------------------------------------------------

fn looks_like_pdf(p: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 5];
    std::fs::File::open(p).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == b"%PDF-"
}

/// Convierte `input` probando los programas en orden. Devuelve el PDF y el programa usado.
pub fn convert_to_pdf(list: &[Box<dyn Converter>], input: &Path, work_dir: &Path) -> AppResult<(PathBuf, &'static str)> {
    let shown = input.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if list.is_empty() {
        return Err(AppError::user(format!(
            "«{shown}» es una presentación de PowerPoint. Para agregarla automáticamente se necesita Microsoft PowerPoint \
             o LibreOffice (gratuito) en este equipo. También puede exportarla usted: en PowerPoint, Archivo → Exportar → PDF."
        )));
    }
    for c in list {
        match c.convert(input, work_dir) {
            Ok(pdf) if pdf.is_file() && looks_like_pdf(&pdf) => return Ok((pdf, c.name())),
            Ok(_) => eprintln!("[aula-core] {} no produjo un PDF válido", c.name()),
            Err(e) => eprintln!("[aula-core] {} no pudo convertir: {e}", c.name()),
        }
    }
    Err(AppError::user(format!(
        "No se pudo convertir «{shown}». Ábrala en PowerPoint y use Archivo → Exportar → PDF; luego agregue ese PDF."
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(&'static str, bool);
    impl Converter for Fake {
        fn name(&self) -> &'static str {
            self.0
        }
        fn convert(&self, _input: &Path, out_dir: &Path) -> Result<PathBuf, String> {
            if !self.1 {
                return Err("falló".into());
            }
            let p = out_dir.join("salida.pdf");
            std::fs::write(&p, b"%PDF-1.4 convertido").map_err(|e| e.to_string())?;
            Ok(p)
        }
    }

    #[test]
    fn falls_back_to_next_converter_and_explains_failures() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("Clase 1.pptx");
        std::fs::write(&input, b"PK\x03\x04").unwrap();
        let list: Vec<Box<dyn Converter>> = vec![Box::new(Fake("Primero", false)), Box::new(Fake("Segundo", true))];
        let (pdf, used) = convert_to_pdf(&list, &input, dir.path()).unwrap();
        assert_eq!(used, "Segundo");
        assert!(looks_like_pdf(&pdf));
        let none: Vec<Box<dyn Converter>> = vec![];
        let err = convert_to_pdf(&none, &input, dir.path()).unwrap_err().to_string();
        assert!(err.contains("LibreOffice") && err.contains("Exportar"), "{err}");
        let failing: Vec<Box<dyn Converter>> = vec![Box::new(Fake("Malo", false))];
        let err = convert_to_pdf(&failing, &input, dir.path()).unwrap_err().to_string();
        assert!(err.contains("Clase 1.pptx"), "{err}");
        assert!(status(&none).message.contains("LibreOffice"));
        assert!(status(&list).message.contains("Primero"));
    }

    #[test]
    fn file_urls_are_encoded() {
        assert_eq!(file_url(Path::new("/tmp/mi perfil")), "file:///tmp/mi%20perfil");
        assert_eq!(file_url(Path::new(r"C:\Users\Profe Ñ\x")), "file:///C:/Users/Profe%20%C3%91/x");
    }

    #[test]
    fn libreoffice_profile_uses_absolute_path() {
        let rel = Path::new("tmp-relativo/perfil");
        let url = file_url(&std::path::absolute(rel).unwrap());
        assert!(url.contains("tmp-relativo") && url.len() > "file:///tmp-relativo/perfil".len(), "{url}");
    }

    /// Conversión real si LibreOffice está instalado (en CI se instala).
    #[test]
    fn real_libreoffice_conversion_when_available() {
        let Some(exe) = find_soffice() else {
            eprintln!("LibreOffice no está instalado: se omite la conversión real");
            return;
        };
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/Prioridad de paso.pptx");
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("presentacion.pptx");
        std::fs::copy(&fixture, &input).unwrap();
        let list: Vec<Box<dyn Converter>> = vec![Box::new(LibreOffice { exe })];
        let (pdf, used) = convert_to_pdf(&list, &input, dir.path()).unwrap();
        assert_eq!(used, "LibreOffice");
        assert!(std::fs::metadata(pdf).unwrap().len() > 1000);
    }
}
