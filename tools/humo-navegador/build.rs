use std::path::Path;

fn main() {
    // pdf.js de verdad (el mismo paquete que usa la aplicación) para comprobar que los
    // materiales PDF se siguen leyendo por `aula://` con el origen exacto en la respuesta.
    // Sale de node_modules (`npm ci` en la raíz); sin él, esa comprobación falla y lo dice.
    let from = Path::new("../../node_modules/pdfjs-dist/build");
    let to = Path::new("web/pdfjs");
    println!("cargo:rerun-if-changed={}", from.join("pdf.min.mjs").display());
    let _ = std::fs::create_dir_all(to);
    for name in ["pdf.min.mjs", "pdf.worker.min.mjs"] {
        if std::fs::copy(from.join(name), to.join(name)).is_err() {
            println!("cargo:warning=falta {name}: ejecute `npm ci` en la raíz del proyecto");
        }
    }
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&["key", "secreto"])))
        .expect("error en tauri-build");
}
