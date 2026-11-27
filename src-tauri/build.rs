fn main() {
    // Los comandos propios necesitan permiso explícito por ventana (capabilities/).
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(&["api", "audience", "subscribe"])),
    )
    .expect("error en tauri-build");
}
