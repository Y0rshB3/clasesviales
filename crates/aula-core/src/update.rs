//! Versiones nuevas de Aula Digital («Buscar actualizaciones»).
//!
//! La aplicación de escritorio usa el actualizador de Tauri (descarga firmada desde
//! la página de versiones); el puente de pruebas lo simula. Antes de instalar se
//! guarda una copia de seguridad, y nunca se instala con una clase en curso.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde::Serialize;
use ts_rs::TS;

use crate::core::Core;
use crate::error::{AppError, AppResult};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
/// Avance de la descarga: (bytes descargados, total si se conoce).
pub type Progress = Arc<dyn Fn(u64, Option<u64>) + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UpdateInfo {
    pub version: String,
    /// Qué trae la versión nueva (texto de la página de versiones).
    pub notes: String,
    pub date: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UpdateStatus {
    pub current_version: String,
    /// Esta copia de la aplicación puede buscar versiones nuevas.
    pub enabled: bool,
    pub available: Option<UpdateInfo>,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UpdateProgress {
    #[ts(type = "number")]
    pub downloaded: u64,
    #[ts(type = "number | null")]
    pub total: Option<u64>,
    /// Descargada e instalándose (la aplicación se cierra y se vuelve a abrir).
    pub installing: bool,
}

/// Lo implementa cada anfitrión (Tauri o el puente de pruebas).
pub trait AppUpdater: Send + Sync {
    fn current_version(&self) -> String;
    fn enabled(&self) -> bool {
        true
    }
    fn check(&self) -> BoxFuture<'_, Result<Option<UpdateInfo>, String>>;
    /// Descarga e instala. En Windows, el instalador cierra la aplicación y la vuelve a abrir.
    fn install(&self, progress: Progress) -> BoxFuture<'_, Result<(), String>>;
}

/// Sin actualizador (por ejemplo, en las pruebas del núcleo).
pub struct NoUpdater;

impl AppUpdater for NoUpdater {
    fn current_version(&self) -> String {
        env!("CARGO_PKG_VERSION").into()
    }
    fn enabled(&self) -> bool {
        false
    }
    fn check(&self) -> BoxFuture<'_, Result<Option<UpdateInfo>, String>> {
        Box::pin(async { Ok(None) })
    }
    fn install(&self, _: Progress) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async { Err("Esta copia de Aula Digital no se actualiza sola.".into()) })
    }
}

/// ¿`a` es más nueva que `b`? («1.10.0» > «1.9.2»).
pub fn is_newer(a: &str, b: &str) -> bool {
    let parse = |v: &str| v.trim_start_matches('v').split(['.', '-', '+']).take(3).map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    parse(a) > parse(b)
}

pub fn version(core: &Core) -> UpdateStatus {
    let u = core.updater();
    UpdateStatus { current_version: u.current_version(), enabled: u.enabled(), available: None }
}

pub async fn check(core: &Core) -> AppResult<UpdateStatus> {
    let u = core.updater();
    let mut status = UpdateStatus { current_version: u.current_version(), enabled: u.enabled(), available: None };
    if !status.enabled {
        return Ok(status);
    }
    match u.check().await {
        Ok(available) => {
            status.available = available.filter(|a| is_newer(&a.version, &status.current_version));
            Ok(status)
        }
        Err(e) => {
            eprintln!("[aula] no se pudo buscar actualizaciones: {e}");
            Err(AppError::user("No se pudo buscar versiones nuevas. Revise la conexión a Internet e intente de nuevo."))
        }
    }
}

/// Instala la versión nueva: primero una copia de seguridad; nunca durante una clase.
pub async fn install(core: &Core) -> AppResult<()> {
    if core.classroom_active() {
        return Err(AppError::user("Termine la clase antes de actualizar."));
    }
    if core.update_progress().is_some() {
        return Err(AppError::user("La versión nueva ya se está descargando."));
    }
    let status = check(core).await?;
    let Some(info) = status.available else {
        return Err(AppError::user("Ya tiene la versión más reciente."));
    };
    // Si estaba en la demostración, se vuelve a los datos del profesor antes de la copia.
    core.demo_stop()?;
    core.live_stop();
    crate::backup::auto_backup(core)?;
    // Después de actualizar se muestran las novedades una vez.
    core.update_settings(&serde_json::json!({ "whatsNewVersion": info.version, "whatsNew": info.notes }))?;
    core.set_update_progress(Some(UpdateProgress::default()));
    let c = core.clone();
    let progress: Progress = Arc::new(move |downloaded, total| {
        let installing = total.is_some_and(|t| t > 0 && downloaded >= t);
        c.set_update_progress(Some(UpdateProgress { downloaded, total, installing }));
    });
    let result = core.updater().install(progress).await;
    match result {
        Ok(()) => {
            core.set_update_progress(Some(UpdateProgress { installing: true, ..core.update_progress().unwrap_or_default() }));
            Ok(())
        }
        Err(e) => {
            eprintln!("[aula] no se pudo instalar la actualización: {e}");
            core.set_update_progress(None);
            core.update_settings(&serde_json::json!({ "whatsNewVersion": "", "whatsNew": "" }))?;
            Err(AppError::user("No se pudo instalar la versión nueva. Sus datos no cambiaron; intente más tarde."))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Fake {
        available: Option<UpdateInfo>,
        installed: Mutex<bool>,
        fail: bool,
    }

    impl AppUpdater for Fake {
        fn current_version(&self) -> String {
            "1.0.0".into()
        }
        fn check(&self) -> BoxFuture<'_, Result<Option<UpdateInfo>, String>> {
            Box::pin(async move { Ok(self.available.clone()) })
        }
        fn install(&self, progress: Progress) -> BoxFuture<'_, Result<(), String>> {
            Box::pin(async move {
                progress(50, Some(100));
                progress(100, Some(100));
                if self.fail {
                    return Err("sin conexión".into());
                }
                *self.installed.lock().unwrap() = true;
                Ok(())
            })
        }
    }

    fn test_core(dir: &std::path::Path) -> Core {
        let host = Arc::new(crate::platform::NullHost);
        Core::open(dir, host.clone(), host, Arc::new(crate::platform::MemorySecrets::default())).unwrap()
    }

    fn info(v: &str) -> UpdateInfo {
        UpdateInfo { version: v.into(), notes: "Novedades de prueba.".into(), date: None }
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(is_newer("1.10.0", "1.9.2"));
        assert!(is_newer("v2.0.0", "1.99.99"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("0.9.0", "1.0.0"));
    }

    #[tokio::test]
    async fn installs_after_a_backup_and_remembers_the_news() {
        let dir = tempfile::tempdir().unwrap();
        let core = test_core(dir.path());
        let fake = Arc::new(Fake { available: Some(info("1.1.0")), installed: Mutex::new(false), fail: false });
        core.set_updater(fake.clone());
        let status = check(&core).await.unwrap();
        assert_eq!(status.current_version, "1.0.0");
        assert_eq!(status.available.unwrap().version, "1.1.0");
        let backups_before = std::fs::read_dir(&core.paths().backups_dir).unwrap().count();
        install(&core).await.unwrap();
        assert!(*fake.installed.lock().unwrap());
        assert_eq!(std::fs::read_dir(&core.paths().backups_dir).unwrap().count(), backups_before + 1);
        let s = core.settings().unwrap();
        assert_eq!((s.whats_new_version.as_str(), s.whats_new.as_str()), ("1.1.0", "Novedades de prueba."));
        assert!(core.update_progress().unwrap().installing);
    }

    #[tokio::test]
    async fn same_version_older_or_failed_install_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let core = test_core(dir.path());
        core.set_updater(Arc::new(Fake { available: Some(info("1.0.0")), installed: Mutex::new(false), fail: false }));
        assert!(check(&core).await.unwrap().available.is_none());
        assert!(install(&core).await.unwrap_err().to_string().contains("versión más reciente"));
        core.set_updater(Arc::new(Fake { available: Some(info("1.2.0")), installed: Mutex::new(false), fail: true }));
        assert!(install(&core).await.unwrap_err().to_string().contains("Sus datos no cambiaron"));
        assert!(core.update_progress().is_none());
        assert_eq!(core.settings().unwrap().whats_new_version, "");
    }

    #[tokio::test]
    async fn never_during_a_class() {
        let dir = tempfile::tempdir().unwrap();
        let core = test_core(dir.path());
        core.set_updater(Arc::new(Fake { available: Some(info("1.1.0")), installed: Mutex::new(false), fail: false }));
        let input = crate::repo::classes::NewClass { module_id: None, title: "Clase".into(), target_minutes: None, template_id: Some("builtin:empty".into()) };
        let class = crate::repo::classes::create_class(&mut core.db(), &input).unwrap();
        core.classroom_start(&class.id, "", false).unwrap();
        assert!(install(&core).await.unwrap_err().to_string().contains("Termine la clase"));
        core.classroom_end().unwrap();
        install(&core).await.unwrap();
    }
}
