//! `Core`: une la base de datos, la clase en curso, la proyección y las
//! preguntas con celular. Es la fuente de verdad (ADR-03).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, oneshot};
use ts_rs::TS;

use crate::classroom::*;
use crate::error::{AppError, AppResult};
use crate::live::{self, LiveRunning, LiveState};
use crate::models::*;
use crate::platform::{EventSink, MonitorInfo, SecretStore, WindowHost};
use crate::repo;
use crate::util::now_ms;

#[derive(Debug, Clone)]
pub struct Paths {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub library_dir: PathBuf,
    pub backups_dir: PathBuf,
}

impl Paths {
    pub fn new(data_dir: &Path) -> Self {
        Paths {
            data_dir: data_dir.to_path_buf(),
            db_path: data_dir.join("aula.sqlite3"),
            library_dir: data_dir.join("biblioteca"),
            backups_dir: data_dir.join("copias-automaticas"),
        }
    }
}

/// Todo lo que ve el profesor en Mi pantalla durante la clase.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrivateView {
    pub session: Option<SessionView>,
    /// Copia exacta de lo que ve la pantalla de alumnos.
    pub audience: AudienceView,
    pub blank: bool,
    pub projector: ProjectorStatus,
    pub live: Option<live::LivePrivateView>,
    pub video_status: Option<VideoStatus>,
    #[ts(type = "number | null")]
    pub countdown_ends_at_ms: Option<i64>,
    #[ts(type = "number")]
    pub now_ms: i64,
    /// Pantallas conectadas (se actualiza al conectar el proyector o mover Mi pantalla).
    pub monitors: Vec<MonitorInfo>,
}

/// Carpeta de la demostración, dentro de la carpeta de datos. Se borra al salir
/// de la demostración y, si quedó algo (por ejemplo, si se cerró la aplicación
/// durante la demostración), al volver a abrir la aplicación.
pub const DEMO_DIR: &str = "demostracion";

pub struct Inner {
    /// Rutas de los datos del profesor.
    pub home: Paths,
    /// Rutas en uso: las del profesor o, durante la demostración, las de la demostración.
    paths: Mutex<Paths>,
    demo: AtomicBool,
    pub db: Mutex<Connection>,
    pub classroom: Mutex<ClassroomState>,
    pub live: Mutex<LiveState>,
    pub events: Arc<dyn EventSink>,
    pub windows: Arc<dyn WindowHost>,
    pub secrets: Arc<dyn SecretStore>,
    pub ai_jobs: Mutex<HashMap<String, Arc<tokio::sync::Notify>>>,
    /// Programas para convertir PowerPoint (se detectan la primera vez que se usan).
    pub converters: Mutex<Option<Arc<Vec<Box<dyn crate::convert::Converter>>>>>,
    /// Últimas pantallas conocidas (con sus apodos), para avisar a la interfaz cuando cambian.
    monitors: Mutex<Vec<MonitorInfo>>,
    /// Versiones nuevas de la aplicación (lo pone el anfitrión).
    updater: Mutex<Arc<dyn crate::update::AppUpdater>>,
    update_progress: Mutex<Option<crate::update::UpdateProgress>>,
}

#[derive(Clone)]
pub struct Core(pub Arc<Inner>);

impl std::ops::Deref for Core {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // Si un hilo falló con el candado tomado, se recupera el estado igualmente.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

const TRASH_DAYS_MS: i64 = 30 * 24 * 3600 * 1000;

impl Core {
    pub fn open(
        data_dir: &Path,
        events: Arc<dyn EventSink>,
        windows: Arc<dyn WindowHost>,
        secrets: Arc<dyn SecretStore>,
    ) -> AppResult<Core> {
        // Rutas absolutas: los programas externos (LibreOffice) no dependen del directorio actual.
        let data_dir = std::path::absolute(data_dir)?;
        let paths = Paths::new(&data_dir);
        // Restos de una demostración que no se cerró (la aplicación se cerró antes).
        let _ = std::fs::remove_dir_all(data_dir.join(DEMO_DIR));
        std::fs::create_dir_all(&paths.library_dir)?;
        std::fs::create_dir_all(&paths.backups_dir)?;
        let mut conn = crate::db::open(&paths.db_path, &paths.backups_dir)?;
        // Papelera: lo que lleva más de 30 días se elimina definitivamente.
        for rel in repo::misc::purge(&mut conn, TRASH_DAYS_MS)? {
            crate::library::remove_file(&paths.library_dir, &rel);
        }
        crate::library::check_missing(&conn, &paths.library_dir)?;
        let mut settings = repo::misc::load_settings(&conn)?;
        settings.gemini_key_set = secrets.get(crate::ai::GEMINI_SECRET).is_some();
        repo::misc::save_settings(&conn, &settings)?;
        Ok(Core(Arc::new(Inner {
            home: paths.clone(),
            paths: Mutex::new(paths),
            demo: AtomicBool::new(false),
            db: Mutex::new(conn),
            classroom: Mutex::new(ClassroomState::default()),
            live: Mutex::new(LiveState::default()),
            events,
            windows,
            secrets,
            ai_jobs: Mutex::new(HashMap::new()),
            converters: Mutex::new(None),
            monitors: Mutex::new(vec![]),
            updater: Mutex::new(Arc::new(crate::update::NoUpdater)),
            update_progress: Mutex::new(None),
        })))
    }

    pub fn set_updater(&self, updater: Arc<dyn crate::update::AppUpdater>) {
        *lock(&self.updater) = updater;
    }

    pub fn updater(&self) -> Arc<dyn crate::update::AppUpdater> {
        lock(&self.updater).clone()
    }

    pub fn update_progress(&self) -> Option<crate::update::UpdateProgress> {
        lock(&self.update_progress).clone()
    }

    pub fn set_update_progress(&self, p: Option<crate::update::UpdateProgress>) {
        *lock(&self.update_progress) = p;
    }

    /// Hay una clase (o un ensayo) en curso.
    pub fn classroom_active(&self) -> bool {
        lock(&self.classroom).session.is_some()
    }

    pub fn update_settings(&self, patch: &serde_json::Value) -> AppResult<Settings> {
        repo::misc::update_settings(&self.db(), patch)
    }

    /// Convertidores disponibles. `refresh` vuelve a buscarlos (p. ej. tras instalar LibreOffice).
    pub fn converters(&self, refresh: bool) -> Arc<Vec<Box<dyn crate::convert::Converter>>> {
        let mut g = lock(&self.converters);
        if refresh || g.is_none() {
            *g = Some(Arc::new(crate::convert::detect()));
        }
        g.as_ref().cloned().unwrap_or_default()
    }

    /// Reemplaza los convertidores (pruebas).
    pub fn set_converters(&self, list: Vec<Box<dyn crate::convert::Converter>>) {
        *lock(&self.converters) = Some(Arc::new(list));
    }

    pub fn db(&self) -> MutexGuard<'_, Connection> {
        lock(&self.db)
    }

    /// Rutas en uso (las de la demostración mientras está abierta).
    pub fn paths(&self) -> Paths {
        lock(&self.paths).clone()
    }

    // -----------------------------------------------------------------------
    // Demostración: una base de datos y una biblioteca aparte, que se borran al salir.
    // Los datos del profesor no se leen ni se modifican mientras dura.
    // -----------------------------------------------------------------------

    pub fn demo_active(&self) -> bool {
        self.demo.load(Ordering::SeqCst)
    }

    /// Abre la demostración con contenido de ejemplo. Si ya está abierta, no hace nada.
    pub fn demo_start(&self) -> AppResult<()> {
        if self.demo_active() {
            return Ok(());
        }
        if lock(&self.classroom).session.is_some() {
            return Err(AppError::user("Termine la clase en curso antes de abrir la demostración."));
        }
        self.live_stop();
        let demo = Paths::new(&self.home.data_dir.join(DEMO_DIR));
        let _ = std::fs::remove_dir_all(&demo.data_dir);
        std::fs::create_dir_all(&demo.library_dir)?;
        std::fs::create_dir_all(&demo.backups_dir)?;
        let conn = crate::db::open(&demo.db_path, &demo.backups_dir)?;
        // Los ajustes del profesor (tema, WiFi, puerto…) se copian para que todo se vea igual.
        let mut settings = repo::misc::load_settings(&self.db())?;
        settings.first_run_done = true;
        repo::misc::save_settings(&conn, &settings)?;
        {
            let mut db = self.db();
            *db = conn;
            *lock(&self.paths) = demo;
            self.demo.store(true, Ordering::SeqCst);
        }
        if let Err(e) = crate::demo::populate(self) {
            let _ = self.demo_stop();
            return Err(e);
        }
        self.emit();
        Ok(())
    }

    /// Sale de la demostración: vuelve a los datos del profesor y borra todo lo de la demostración.
    pub fn demo_stop(&self) -> AppResult<()> {
        if !self.demo_active() {
            return Ok(());
        }
        if lock(&self.classroom).session.is_some() {
            let _ = self.classroom_end();
        }
        self.live_stop();
        let demo_dir = self.paths().data_dir;
        let conn = crate::db::open(&self.home.db_path, &self.home.backups_dir)?;
        {
            let mut db = self.db();
            *db = conn; // cierra la base de la demostración
            *lock(&self.paths) = self.home.clone();
            self.demo.store(false, Ordering::SeqCst);
        }
        crate::library::check_missing(&self.db(), &self.home.library_dir)?;
        // Si Windows todavía tiene un archivo abierto, se termina de borrar al volver a abrir la aplicación.
        let _ = std::fs::remove_dir_all(&demo_dir);
        self.emit();
        Ok(())
    }

    pub fn settings(&self) -> AppResult<Settings> {
        repo::misc::load_settings(&self.db())
    }

    /// Reemplaza la conexión (tras restaurar una copia de seguridad).
    pub fn reopen_db(&self) -> AppResult<()> {
        let paths = self.paths();
        let conn = crate::db::open(&paths.db_path, &paths.backups_dir)?;
        *self.db() = conn;
        crate::library::check_missing(&self.db(), &paths.library_dir)?;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Vistas y eventos
    // -----------------------------------------------------------------------

    fn build_views(&self) -> (PrivateView, bool) {
        let mut cs = lock(&self.classroom);
        let lv = lock(&self.live);
        let current_q = cs.session.as_ref().and_then(|s| s.current_question()).map(|q| q.id.clone());
        let live_public = lv.running.as_ref().map(|r| r.public(current_q.as_deref()));
        let stage = build_audience_stage(&cs, live_public.as_ref());
        let changed = cs.last_audience.as_ref() != Some(&stage);
        if changed {
            cs.audience_revision += 1;
            cs.last_audience = Some(stage.clone());
        }
        let view = PrivateView {
            session: build_session_view(&cs),
            audience: AudienceView { revision: cs.audience_revision, stage },
            blank: cs.blank,
            projector: cs.projector.clone(),
            live: lv.running.as_ref().map(live::private_view),
            video_status: cs.video_status.clone(),
            countdown_ends_at_ms: cs.countdown.as_ref().map(|c| c.ends_at_ms),
            now_ms: now_ms(),
            monitors: lock(&self.monitors).clone(),
        };
        (view, changed)
    }

    /// Envía el estado a Mi pantalla y, si cambió, a la pantalla de alumnos.
    pub fn emit(&self) {
        let (view, changed) = self.build_views();
        self.events.private_state(&view);
        if changed {
            self.events.audience_view(&view.audience);
        }
    }

    pub fn private_view(&self) -> PrivateView {
        self.build_views().0
    }

    pub fn audience_view(&self) -> AudienceView {
        self.build_views().0.audience
    }

    fn notify_students(&self) {
        if let Some(r) = lock(&self.live).running.as_ref() {
            let _ = r.tx.send(());
        }
    }

    // -----------------------------------------------------------------------
    // Clase en curso
    // -----------------------------------------------------------------------

    pub fn classroom_start(&self, class_id: &str, group_label: &str, rehearsal: bool) -> AppResult<PrivateView> {
        if lock(&self.classroom).session.is_some() {
            return Err(AppError::user("Ya hay una clase en curso. Termínela antes de empezar otra."));
        }
        let (class, articles, decks, session_id) = {
            let db = self.db();
            let class = repo::classes::get_class(&db, class_id)?;
            if class.blocks.is_empty() {
                return Err(AppError::user("La clase no tiene partes. Agregue al menos una antes de empezar."));
            }
            let mut ids: Vec<String> = class
                .blocks
                .iter()
                .flat_map(|b| b.items.iter())
                .filter_map(|i| i.question.as_ref())
                .flat_map(|q| q.article_ids.clone())
                .collect();
            ids.sort();
            ids.dedup();
            let articles = ids.iter().filter_map(|id| repo::legal::get_article(&db, id).ok()).collect::<Vec<_>>();
            let decks: HashMap<String, crate::slides::SlideDeck> = class
                .blocks
                .iter()
                .flat_map(|b| b.items.iter())
                .filter_map(|i| i.resource.as_ref())
                .filter(|r| r.kind == ResourceKind::Slides)
                .filter_map(|r| crate::slides::get(&db, &r.id).ok().map(|d| (r.id.clone(), d)))
                .collect();
            repo::classes::touch_class_opened(&db, class_id)?;
            let session_id = if rehearsal {
                None
            } else {
                Some(repo::sessions::create_session(&db, class_id, &class.title, group_label)?)
            };
            (class, articles, decks, session_id)
        };
        {
            let mut cs = lock(&self.classroom);
            let mut s = ActiveSession::new(session_id, class, crate::util::clean_text(group_label, 80), rehearsal);
            s.articles = articles;
            s.decks = decks;
            cs.session = Some(s);
            cs.mode = StageMode::Item;
            cs.countdown = None;
            cs.blank = false;
            cs.video_status = None;
        }
        self.emit();
        Ok(self.private_view())
    }

    fn with_session<T>(&self, f: impl FnOnce(&mut ClassroomState) -> AppResult<T>) -> AppResult<T> {
        let mut cs = lock(&self.classroom);
        if cs.session.is_none() {
            return Err(AppError::user("No hay ninguna clase en curso."));
        }
        f(&mut cs)
    }

    /// Ajustes al entrar en un punto nuevo: cierra la pregunta con celular
    /// anterior y, en una pausa sin contenido, inicia la cuenta regresiva.
    fn after_stop_change(&self) {
        let (current_q, break_minutes) = {
            let mut cs = lock(&self.classroom);
            let Some(s) = cs.session.as_mut() else { return };
            s.mark_block_started();
            let q = s.current_question().map(|q| q.id.clone());
            let brk = match (s.current_stop(), s.current_block()) {
                (Some(stop), Some(b)) if stop.item.is_none() && b.kind == BlockKind::Break => {
                    Some(s.planned_minutes(stop.block as usize))
                }
                _ => None,
            };
            (q, brk)
        };
        let stale = lock(&self.live)
            .running
            .as_ref()
            .and_then(|r| r.activity.as_ref())
            .map(|a| Some(a.question.id.clone()) != current_q)
            .unwrap_or(false);
        if stale {
            self.finish_activity();
        }
        let mut cs = lock(&self.classroom);
        cs.video_status = None;
        match break_minutes {
            Some(m) => {
                cs.mode = StageMode::Countdown;
                cs.countdown = Some(CountdownState {
                    ends_at_ms: now_ms() + m as i64 * 60_000,
                    message: "Pausa · Volvemos en".into(),
                });
            }
            None => {
                cs.mode = StageMode::Item;
                cs.countdown = None;
            }
        }
    }

    pub fn classroom_show(&self) -> AppResult<()> {
        self.with_session(|cs| {
            cs.blank = false;
            cs.mode = StageMode::Item;
            let s = cs.session.as_mut().unwrap();
            s.showing = true;
            Ok(())
        })?;
        self.after_stop_change();
        self.emit();
        Ok(())
    }

    pub fn classroom_next(&self) -> AppResult<bool> {
        let moved = self.with_session(|cs| {
            let s = cs.session.as_mut().unwrap();
            if !s.showing || cs.blank {
                s.showing = true;
                cs.blank = false;
                return Ok(None);
            }
            if cs.mode != StageMode::Item {
                cs.mode = StageMode::Item;
                return Ok(None);
            }
            let before = s.stop_index;
            let moved = s.next();
            Ok(Some((moved, before != s.stop_index)))
        })?;
        match moved {
            Some((_, true)) | None => self.after_stop_change(),
            _ => {}
        }
        self.emit();
        Ok(moved.map(|m| m.0).unwrap_or(true))
    }

    pub fn classroom_prev(&self) -> AppResult<bool> {
        let moved = self.with_session(|cs| {
            let s = cs.session.as_mut().unwrap();
            if !s.showing || cs.blank {
                s.showing = true;
                cs.blank = false;
                return Ok(None);
            }
            if cs.mode != StageMode::Item {
                cs.mode = StageMode::Item;
                return Ok(None);
            }
            let before = s.stop_index;
            let moved = s.prev();
            Ok(Some((moved, before != s.stop_index)))
        })?;
        match moved {
            Some((_, true)) | None => self.after_stop_change(),
            _ => {}
        }
        self.emit();
        Ok(moved.map(|m| m.0).unwrap_or(true))
    }

    pub fn classroom_goto(&self, stop_index: usize) -> AppResult<()> {
        self.with_session(|cs| {
            let s = cs.session.as_mut().unwrap();
            if stop_index >= s.stops().len() {
                return Err(AppError::user("Ese punto de la clase no existe."));
            }
            s.showing = true;
            s.enter_stop(stop_index, false);
            cs.blank = false;
            Ok(())
        })?;
        self.after_stop_change();
        self.emit();
        Ok(())
    }

    pub fn classroom_set_page(&self, page: i32) -> AppResult<()> {
        self.with_session(|cs| {
            let s = cs.session.as_mut().unwrap();
            let (from, to) = s.page_range().ok_or_else(|| AppError::user("El punto actual no es una presentación."))?;
            s.page = page.clamp(from, to);
            Ok(())
        })?;
        self.emit();
        Ok(())
    }

    /// Pantalla de espera. `None` alterna.
    pub fn classroom_blank(&self, blank: Option<bool>) -> AppResult<bool> {
        let v = {
            let mut cs = lock(&self.classroom);
            cs.blank = blank.unwrap_or(!cs.blank);
            if !cs.blank {
                if let Some(s) = cs.session.as_mut() {
                    s.showing = true;
                }
            }
            cs.blank
        };
        self.emit();
        Ok(v)
    }

    pub fn classroom_video(&self, action: &str, value: Option<f64>) -> AppResult<()> {
        self.with_session(|cs| {
            let reported = cs.video_status.as_ref().map(|v| v.position_s);
            let duration = cs.video_status.as_ref().and_then(|v| v.duration_s);
            let s = cs.session.as_mut().unwrap();
            let now = now_ms();
            let pos = reported.unwrap_or_else(|| s.video.current(now));
            let clamp = |p: f64| match duration {
                Some(d) if d > 0.0 => p.clamp(0.0, d),
                _ => p.max(0.0),
            };
            match action {
                "play" => {
                    s.video.position_s = pos;
                    s.video.playing = true;
                }
                "pause" => {
                    s.video.position_s = pos;
                    s.video.playing = false;
                }
                "toggle" => {
                    s.video.position_s = pos;
                    s.video.playing = !s.video.playing;
                }
                "seek" => s.video.position_s = clamp(value.unwrap_or(0.0)),
                "seek_by" => s.video.position_s = clamp(pos + value.unwrap_or(0.0)),
                "volume" => s.video.volume = value.unwrap_or(1.0).clamp(0.0, 1.0),
                _ => return Err(AppError::user("Acción de video no válida.")),
            }
            s.video.at_ms = now;
            s.showing = true;
            cs.blank = false;
            cs.mode = StageMode::Item;
            Ok(())
        })?;
        self.emit();
        Ok(())
    }

    /// La pantalla de alumnos informa el avance del video (no cambia lo que se ve).
    pub fn audience_video_status(&self, status: VideoStatus) {
        let mut cs = lock(&self.classroom);
        if status.ended {
            if let Some(s) = cs.session.as_mut() {
                s.video.playing = false;
                s.video.position_s = status.position_s;
                s.video.at_ms = now_ms();
            }
        }
        cs.video_status = Some(status);
        drop(cs);
        let (view, changed) = self.build_views();
        self.events.private_state(&view);
        if changed {
            self.events.audience_view(&view.audience);
        }
    }

    /// Pregunta mostrada sin celulares (o con celulares, si hay actividad).
    pub fn classroom_question(&self, action: &str) -> AppResult<()> {
        let has_activity = {
            let cs = lock(&self.classroom);
            let qid = cs.session.as_ref().and_then(|s| s.current_question()).map(|q| q.id.clone());
            let lv = lock(&self.live);
            qid.is_some()
                && lv.running.as_ref().and_then(|r| r.activity.as_ref()).map(|a| Some(a.question.id.clone()) == qid).unwrap_or(false)
        };
        if has_activity {
            return match action {
                "close" => self.live_set_phase(AudiencePhase::Closed),
                "results" => self.live_set_phase(AudiencePhase::Results),
                "reveal" => self.live_set_phase(AudiencePhase::Revealed),
                "show" => Ok(()),
                _ => Err(AppError::user("Acción no válida.")),
            };
        }
        self.with_session(|cs| {
            let s = cs.session.as_mut().unwrap();
            if s.current_question().is_none() {
                return Err(AppError::user("El punto actual no es una pregunta."));
            }
            s.local_phase = match action {
                "show" => AudiencePhase::Asking,
                "close" => AudiencePhase::Closed,
                "results" => AudiencePhase::Results,
                "reveal" => AudiencePhase::Revealed,
                _ => return Err(AppError::user("Acción no válida.")),
            };
            s.showing = true;
            cs.blank = false;
            cs.mode = StageMode::Item;
            Ok(())
        })?;
        self.emit();
        Ok(())
    }

    pub fn classroom_countdown(&self, minutes: f64, message: &str) -> AppResult<()> {
        {
            let mut cs = lock(&self.classroom);
            let msg = crate::util::clean_text(message, 120);
            cs.countdown = Some(CountdownState {
                ends_at_ms: now_ms() + (minutes.clamp(0.1, 180.0) * 60_000.0) as i64,
                message: if msg.is_empty() { "Volvemos en".into() } else { msg },
            });
            cs.mode = StageMode::Countdown;
            cs.blank = false;
        }
        self.emit();
        Ok(())
    }

    pub fn classroom_countdown_stop(&self) -> AppResult<()> {
        {
            let mut cs = lock(&self.classroom);
            cs.countdown = None;
            cs.mode = StageMode::Item;
        }
        self.emit();
        Ok(())
    }

    pub fn classroom_show_join(&self) -> AppResult<()> {
        if lock(&self.live).running.is_none() {
            return Err(AppError::user("Primero active las preguntas con celular."));
        }
        {
            let mut cs = lock(&self.classroom);
            cs.mode = StageMode::Join;
            cs.blank = false;
        }
        self.emit();
        Ok(())
    }

    pub fn classroom_set_minutes(&self, block: usize, minutes: i32) -> AppResult<()> {
        self.with_session(|cs| {
            let s = cs.session.as_mut().unwrap();
            let slot = s.minutes_override.get_mut(block).ok_or_else(|| AppError::user("Parte no válida."))?;
            *slot = Some(minutes.clamp(1, 300));
            Ok(())
        })?;
        self.emit();
        Ok(())
    }

    pub fn classroom_end(&self) -> AppResult<()> {
        self.live_stop();
        let session_id = {
            let mut cs = lock(&self.classroom);
            let id = cs.session.as_ref().and_then(|s| s.session_id.clone());
            cs.session = None;
            cs.mode = StageMode::Item;
            cs.countdown = None;
            cs.blank = false;
            cs.video_status = None;
            id
        };
        if let Some(id) = session_id {
            repo::sessions::end_session(&self.db(), &id)?;
        }
        self.emit();
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Proyección
    // -----------------------------------------------------------------------

    /// Pantallas conectadas, con los apodos que puso el profesor.
    pub fn monitors(&self) -> Vec<MonitorInfo> {
        let list = self.with_nicknames(self.windows.monitors());
        let changed = {
            let mut cache = lock(&self.monitors);
            let changed = *cache != list;
            *cache = list.clone();
            changed
        };
        // Las pantallas abiertas (Ajustes, Inicio…) reciben la lista nueva.
        if changed {
            self.emit();
        }
        list
    }

    fn with_nicknames(&self, mut list: Vec<MonitorInfo>) -> Vec<MonitorInfo> {
        let names = self.settings().map(|s| s.monitor_names).unwrap_or_default();
        for m in list.iter_mut() {
            m.nickname = names.get(&m.id).cloned().unwrap_or_default();
        }
        list
    }

    /// Ponerle (o quitarle, con un nombre vacío) un apodo a una pantalla.
    pub fn monitor_rename(&self, monitor_id: &str, name: &str) -> AppResult<Vec<MonitorInfo>> {
        let name = crate::util::clean_text(&name.split_whitespace().collect::<Vec<_>>().join(" "), 40);
        {
            let db = self.db();
            let mut s = repo::misc::load_settings(&db)?;
            if name.is_empty() {
                s.monitor_names.remove(monitor_id);
            } else {
                if !s.monitor_names.contains_key(monitor_id) && s.monitor_names.len() >= 20 {
                    return Err(AppError::user("Ya hay demasiadas pantallas con nombre. Quítele el nombre a alguna."));
                }
                s.monitor_names.insert(monitor_id.chars().take(200).collect(), name);
            }
            repo::misc::save_settings(&db, &s)?;
        }
        let list = self.monitors();
        {
            let mut cs = lock(&self.classroom);
            if let Some(m) = cs.projector.monitor_id.as_ref().and_then(|id| list.iter().find(|m| &m.id == id)) {
                cs.projector.monitor_name = Some(m.label());
            }
        }
        self.emit();
        Ok(list)
    }

    pub fn projection_open(&self, monitor_id: Option<&str>) -> AppResult<()> {
        let monitors = self.monitors();
        let preferred = self.settings()?.preferred_monitor;
        let chosen = monitor_id
            .and_then(|id| monitors.iter().find(|m| m.id == id))
            .or_else(|| preferred.as_deref().and_then(|id| monitors.iter().find(|m| m.id == id && !m.is_main_window)))
            .or_else(|| monitors.iter().find(|m| !m.is_main_window))
            .cloned();
        let Some(monitor) = chosen else {
            return Err(AppError::User(
                "No se detecta una segunda pantalla. Conecte el proyector y, en Windows, pulse Windows + P y elija «Extender»."
                    .into(),
            ));
        };
        self.windows.open_audience(&monitor).map_err(|e| {
            eprintln!("[aula-core] no se pudo abrir la ventana de alumnos: {e}");
            AppError::user("No se pudo abrir la pantalla de alumnos. Inténtelo de nuevo.")
        })?;
        {
            let db = self.db();
            let mut s = repo::misc::load_settings(&db)?;
            s.preferred_monitor = Some(monitor.id.clone());
            repo::misc::save_settings(&db, &s)?;
        }
        {
            let mut cs = lock(&self.classroom);
            cs.projector = ProjectorStatus {
                open: true,
                monitor_id: Some(monitor.id.clone()),
                monitor_name: Some(monitor.label()),
                disconnected: false,
            };
            // Al abrir, el proyector empieza en espera: nunca muestra contenido de golpe.
            if cs.session.as_ref().map(|s| s.showing).unwrap_or(false) {
                cs.blank = true;
            }
        }
        self.emit();
        Ok(())
    }

    pub fn projection_close(&self) {
        self.windows.close_audience();
        lock(&self.classroom).projector.open = false;
        self.emit();
    }

    /// El profesor (o Windows) cerró la ventana de alumnos.
    pub fn on_audience_closed(&self) {
        {
            let mut cs = lock(&self.classroom);
            if !cs.projector.open {
                return;
            }
            cs.projector.open = false;
        }
        self.emit();
    }

    /// El anfitrión avisa cuando cambian las pantallas: se conecta o desconecta una,
    /// o el profesor arrastra Mi pantalla a otra.
    pub fn on_monitors_changed(&self, monitors: &[MonitorInfo]) {
        let monitors = self.with_nicknames(monitors.to_vec());
        *lock(&self.monitors) = monitors.clone();
        let (open, on) = {
            let cs = lock(&self.classroom);
            (cs.projector.open, cs.projector.monitor_id.clone())
        };
        let current = on.as_ref().and_then(|id| monitors.iter().find(|m| &m.id == id));
        if open && on.is_some() && current.is_none() {
            // Se desconectó el proyector: la clase sigue y no se muestra nada de golpe al volver.
            self.windows.close_audience();
            let mut cs = lock(&self.classroom);
            cs.projector.open = false;
            cs.projector.disconnected = true;
            cs.blank = true;
        } else if open && current.map(|m| m.is_main_window).unwrap_or(false) {
            // Mi pantalla se movió a la pantalla del proyector: la de alumnos pasa a otra.
            let preferred = self.settings().ok().and_then(|s| s.preferred_monitor);
            let other = preferred
                .as_deref()
                .and_then(|id| monitors.iter().find(|m| m.id == id && !m.is_main_window))
                .or_else(|| monitors.iter().find(|m| !m.is_main_window))
                .cloned();
            if let Some(m) = other {
                if self.windows.open_audience(&m).is_ok() {
                    let mut cs = lock(&self.classroom);
                    cs.projector.monitor_id = Some(m.id.clone());
                    cs.projector.monitor_name = Some(m.label());
                }
            }
        }
        self.emit();
    }

    // -----------------------------------------------------------------------
    // Preguntas con celular
    // -----------------------------------------------------------------------

    pub async fn live_start(&self, test_mode: bool) -> AppResult<()> {
        if lock(&self.live).running.is_some() {
            if !test_mode && lock(&self.classroom).session.is_some() {
                self.classroom_show_join()?;
            }
            return Ok(());
        }
        let settings = self.settings()?;
        let candidates = live::ip_candidates();
        let ip = settings
            .live_ip_override
            .clone()
            .filter(|ip| candidates.iter().any(|c| &c.ip == ip))
            .or_else(|| candidates.first().map(|c| c.ip.clone()))
            .unwrap_or_else(|| "127.0.0.1".into());
        let (listener, port) = live::server::bind(settings.live_port).await.map_err(|e| {
            eprintln!("[aula-core] no se pudo abrir el puerto: {e}");
            AppError::user("No se pudo activar la red local. Cierre otros programas que puedan usar la red e inténtelo de nuevo.")
        })?;
        let (tx, _) = broadcast::channel(64);
        let (stop_tx, stop_rx) = oneshot::channel();
        let pin = live::new_pin();
        let mut running = LiveRunning {
            pin,
            port,
            ip,
            candidates,
            test_mode,
            wifi_name: Some(settings.live_wifi_name.trim().to_string()).filter(|w| !w.is_empty()),
            qr_svg: String::new(),
            participants: vec![],
            activity: None,
            tx,
            shutdown: Some(stop_tx),
            started_at: now_ms(),
        };
        running.qr_svg = live::qr_svg(&running.join_url());
        lock(&self.live).running = Some(running);
        tokio::spawn(live::server::serve(listener, self.clone(), stop_rx));
        if !test_mode && lock(&self.classroom).session.is_some() {
            self.classroom_show_join()?;
        } else {
            self.emit();
        }
        Ok(())
    }

    pub fn live_stop(&self) {
        self.finish_activity();
        let running = lock(&self.live).running.take();
        if let Some(mut r) = running {
            if let Some(stop) = r.shutdown.take() {
                let _ = stop.send(());
            }
            // Al soltar el emisor, cada celular recibe "La actividad terminó".
            drop(r);
        }
        {
            let mut cs = lock(&self.classroom);
            if cs.mode == StageMode::Join {
                cs.mode = StageMode::Item;
            }
        }
        self.emit();
    }

    pub fn live_set_ip(&self, ip: &str) -> AppResult<()> {
        {
            let mut lv = lock(&self.live);
            let r = lv.running.as_mut().ok_or_else(|| AppError::user("Las preguntas con celular no están activas."))?;
            if !r.candidates.iter().any(|c| c.ip == ip) {
                return Err(AppError::user("Esa dirección no pertenece a este equipo."));
            }
            r.ip = ip.to_string();
            r.qr_svg = live::qr_svg(&r.join_url());
        }
        let db = self.db();
        let mut s = repo::misc::load_settings(&db)?;
        s.live_ip_override = Some(ip.to_string());
        repo::misc::save_settings(&db, &s)?;
        drop(db);
        self.emit();
        Ok(())
    }

    /// Lanza a los celulares la pregunta actual de la clase.
    pub fn live_launch(&self, seconds: Option<u32>) -> AppResult<()> {
        let (question, session_id) = {
            let cs = lock(&self.classroom);
            let s = cs.session.as_ref().ok_or_else(|| AppError::user("No hay ninguna clase en curso."))?;
            let q = s.current_question().cloned().ok_or_else(|| AppError::user("El punto actual no es una pregunta."))?;
            (q, s.session_id.clone())
        };
        if lock(&self.live).running.is_none() {
            return Err(AppError::user("Primero active las preguntas con celular."));
        }
        self.finish_activity();
        let activity_id = crate::util::new_id();
        let ends_at = seconds.filter(|s| *s > 0).map(|s| now_ms() + s.min(600) as i64 * 1000);
        {
            let mut lv = lock(&self.live);
            let Some(r) = lv.running.as_mut() else {
                return Err(AppError::user("Las preguntas con celular no están activas."));
            };
            let options: Vec<String> = question.options.iter().map(|o| o.text.clone()).collect();
            if let Some(sid) = &session_id {
                repo::sessions::insert_activity(
                    &self.db(),
                    &repo::sessions::ActivityRecord {
                        id: &activity_id,
                        session_id: Some(sid),
                        question_id: Some(&question.id),
                        question_text: &question.text,
                        options: &options,
                        correct_index: question.correct_index(),
                        launched_at: now_ms(),
                    },
                )?;
            }
            r.activity = Some(live::Activity {
                id: activity_id.clone(),
                question,
                phase: AudiencePhase::Asking,
                answers: HashMap::new(),
                ends_at_ms: ends_at,
                launched_at: now_ms(),
                session_id,
                responses_saved: false,
            });
        }
        {
            let mut cs = lock(&self.classroom);
            cs.mode = StageMode::Item;
            cs.blank = false;
            if let Some(s) = cs.session.as_mut() {
                s.showing = true;
            }
        }
        if let Some(secs) = seconds.filter(|s| *s > 0) {
            let core = self.clone();
            let id = activity_id.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(secs.min(600) as u64)).await;
                let still_open = lock(&core.live)
                    .running
                    .as_ref()
                    .and_then(|r| r.activity.as_ref())
                    .map(|a| a.id == id && a.phase == AudiencePhase::Asking)
                    .unwrap_or(false);
                if still_open {
                    let _ = core.live_set_phase(AudiencePhase::Closed);
                }
            });
        }
        self.notify_students();
        self.emit();
        Ok(())
    }

    pub fn live_set_phase(&self, phase: AudiencePhase) -> AppResult<()> {
        {
            let mut lv = lock(&self.live);
            let a = lv
                .running
                .as_mut()
                .and_then(|r| r.activity.as_mut())
                .ok_or_else(|| AppError::user("No hay una pregunta enviada a los celulares."))?;
            a.phase = phase;
        }
        self.persist_activity(false)?;
        self.notify_students();
        self.emit();
        Ok(())
    }

    pub fn live_remove(&self, participant_id: &str) -> AppResult<()> {
        {
            let mut lv = lock(&self.live);
            let r = lv.running.as_mut().ok_or_else(|| AppError::user("Las preguntas con celular no están activas."))?;
            let p = r
                .participants
                .iter_mut()
                .find(|p| p.id == participant_id)
                .ok_or(AppError::NotFound("el participante"))?;
            p.removed = true;
            if let Some(a) = r.activity.as_mut() {
                a.answers.remove(participant_id);
            }
        }
        self.notify_students();
        self.emit();
        Ok(())
    }

    /// Guarda los resultados de la actividad actual.
    fn persist_activity(&self, finished: bool) -> AppResult<()> {
        let save_answers = self.settings()?.save_student_answers;
        let mut lv = lock(&self.live);
        let Some(r) = lv.running.as_mut() else { return Ok(()) };
        let participants = r.active_participants().count() as u32;
        let names: HashMap<String, String> = r.participants.iter().map(|p| (p.id.clone(), p.name.clone())).collect();
        let Some(a) = r.activity.as_mut() else { return Ok(()) };
        if a.session_id.is_none() {
            return Ok(());
        }
        let db = self.db();
        let closed = finished || a.phase != AudiencePhase::Asking;
        repo::sessions::update_activity_result(&db, &a.id, &a.counts(), participants.max(a.answers.len() as u32), closed)?;
        if save_answers && closed && !a.responses_saved {
            for (pid, opt) in &a.answers {
                let alias = names.get(pid).cloned().unwrap_or_default();
                repo::sessions::insert_response(&db, &a.id, &alias, *opt as usize)?;
            }
            a.responses_saved = true;
        }
        Ok(())
    }

    /// Cierra y guarda la actividad actual; los celulares vuelven a "esperando".
    pub fn finish_activity(&self) {
        if let Err(e) = self.persist_activity(true) {
            eprintln!("[aula-core] no se pudieron guardar los resultados: {e}");
        }
        let had = {
            let mut lv = lock(&self.live);
            lv.running.as_mut().and_then(|r| r.activity.take()).is_some()
        };
        if had {
            self.notify_students();
        }
    }
}

impl live::server::LiveHost for Core {
    fn with_live<T>(&self, f: impl FnOnce(&mut LiveRunning) -> T) -> Option<T> {
        lock(&self.live).running.as_mut().map(f)
    }
    fn changed(&self) {
        self.emit();
    }
}
