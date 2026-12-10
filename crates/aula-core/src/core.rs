//! `Core`: une la base de datos, la clase en curso, la proyección y las
//! preguntas con celular. Es la fuente de verdad (ADR-03).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, oneshot};
use ts_rs::TS;

use crate::classroom::*;
use crate::error::{AppError, AppResult};
use crate::live::{self, LiveRunning, LiveState};
use crate::models::*;
use crate::browser::{browser_want, link_plan, LinkPlan};
use crate::online_video::VideoSite;
use crate::platform::{
    BrowserBlocked, BrowserCaps, BrowserCommand, BrowserEvent, BrowserFailure, BrowserHost, BrowserKey, BrowserPlace, BrowserVideo,
    BrowserWant, EventSink, MonitorInfo, NoBrowser, SecretStore, VideoCommand, WindowHost,
};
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
    /// Lo que sabe hacer el navegador de la clase. `null`: no hay (o está apagado
    /// en Ajustes) y los enlaces se abren fuera de la aplicación.
    pub browser_caps: Option<BrowserCaps>,
    /// Página abierta en el navegador de la clase.
    pub browser: Option<BrowserView>,
}

/// La página abierta en el navegador de la clase, tal como la ve el profesor.
/// SOLO va a Mi pantalla: trae la dirección completa y el título de la página.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BrowserView {
    /// Dónde está la ventana ahora.
    pub place: BrowserPlace,
    /// El profesor pidió mostrarla a los alumnos (aunque ahora esté oculta, por ejemplo con la tecla B).
    pub shown: bool,
    /// Navegación libre: no es el enlace del punto actual de la clase.
    pub adhoc: bool,
    pub kind: WebKind,
    /// Plataforma del video, si se conoce.
    pub video_site: Option<VideoSite>,
    /// Dirección completa de la página que se ve.
    pub url: String,
    /// Título de la página.
    pub title: String,
    /// Nombre del sitio («www.runt.gov.co»).
    pub site: String,
    pub loading: bool,
    pub can_back: bool,
    pub can_forward: bool,
    /// El profesor está escribiendo en un campo de la página.
    pub editing: bool,
    pub error: Option<BrowserFailure>,
    /// Mensaje del error, listo para mostrarse.
    pub message: Option<String>,
    /// Lo último que la página quiso hacer y no se le permitió, con su mensaje.
    /// `blockedRev` aumenta con cada aviso (para decirlo una sola vez).
    pub blocked: Option<BrowserBlocked>,
    pub blocked_message: Option<String>,
    #[ts(type = "number")]
    pub blocked_rev: u64,
    /// Tamaño de la letra (1.0 = normal).
    pub zoom: f64,
    /// «Solo el video».
    pub cinema: bool,
    /// El video de la página, si tiene alguno que se pueda manejar.
    pub video: Option<BrowserVideo>,
    /// El profesor pulsó «Reproducir» y todavía se espera a que el video arranque.
    pub play_asked: bool,
    /// Pasaron 8 segundos desde «Reproducir» y el video no arrancó.
    pub no_video_yet: bool,
    /// Formas de abrir este enlace («Probar de otra forma» sirve si hay más de una) y cuál se usa.
    pub variants: u32,
    pub variant: u32,
    /// Aumenta con cada foto nueva de lo proyectado.
    #[ts(type = "number")]
    pub preview_rev: u64,
}

/// A quién se le muestra la página.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BrowserShow {
    /// «Ver solo yo» / «Traer a mi pantalla».
    Private,
    /// «Mostrar a los alumnos».
    Students,
}

/// Identificador reservado de la foto de lo proyectado (`aula://localhost/~navegador`).
/// El anfitrión solo debe servirlo a Mi pantalla.
pub const BROWSER_PREVIEW_ID: &str = "~navegador";

/// Tiempo que se espera a que arranque un video antes de avisar al profesor.
pub const VIDEO_START_MS: i64 = 8_000;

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
    /// Navegador de la clase (lo pone el anfitrión; por defecto no hay).
    browser: Mutex<Arc<dyn BrowserHost>>,
    /// Un solo hilo a la vez le dice al navegador qué hacer, y en orden.
    browser_sync: Mutex<()>,
    /// Hay cambios sin aplicar (ver `sync_browser`).
    browser_dirty: AtomicBool,
    /// Lo último que se le pidió al navegador (solo se le avisa cuando cambia).
    browser_applied: Mutex<BrowserWant>,
    browser_epoch: AtomicU64,
    /// Cuánto se espera a que arranque un video (ver `set_video_start_ms`).
    video_start_ms: AtomicI64,
    /// Carpeta con la carga inicial que viene con la aplicación (la pone el anfitrión).
    starter_dir: Mutex<Option<PathBuf>>,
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
            browser: Mutex::new(Arc::new(NoBrowser)),
            browser_sync: Mutex::new(()),
            browser_dirty: AtomicBool::new(false),
            browser_applied: Mutex::new(BrowserWant::none()),
            browser_epoch: AtomicU64::new(0),
            video_start_ms: AtomicI64::new(VIDEO_START_MS),
            starter_dir: Mutex::new(None),
        })))
    }

    /// Dónde está la carga inicial que viene con la aplicación (ver `starter`). Sin esta
    /// llamada no hay carga inicial y el profesor trae el manual desde su propio PDF.
    pub fn set_starter_dir(&self, dir: Option<PathBuf>) {
        *lock(&self.starter_dir) = dir;
    }

    pub fn starter_dir(&self) -> Option<PathBuf> {
        lock(&self.starter_dir).clone()
    }

    pub fn set_updater(&self, updater: Arc<dyn crate::update::AppUpdater>) {
        *lock(&self.updater) = updater;
    }

    pub fn updater(&self) -> Arc<dyn crate::update::AppUpdater> {
        lock(&self.updater).clone()
    }

    /// Instala el navegador de la clase del anfitrión. Sin esta llamada no hay
    /// navegador y los enlaces se abren fuera de la aplicación, como siempre.
    pub fn set_browser(&self, browser: Arc<dyn BrowserHost>) {
        {
            let _turn = lock(&self.browser_sync);
            *lock(&self.browser) = browser;
            // El navegador nuevo empieza sin ninguna página.
            lock(&self.classroom).browser = None;
            *lock(&self.browser_applied) = BrowserWant::none();
        }
        self.refresh_browser_caps();
        self.publish();
    }

    pub fn browser(&self) -> Arc<dyn BrowserHost> {
        lock(&self.browser).clone()
    }

    /// Vuelve a leer si hay navegador de la clase: el anfitrión lo tiene y el
    /// profesor no lo apagó en Ajustes. Devuelve `true` si cambió.
    fn refresh_browser_caps(&self) -> bool {
        let enabled = self.settings().map(|s| s.browser_enabled).unwrap_or(true);
        let caps = if enabled { self.browser().caps() } else { None };
        let mut cs = lock(&self.classroom);
        let changed = cs.browser_caps != caps;
        cs.browser_caps = caps;
        changed
    }

    /// Cuánto se espera a que arranque un video antes de avisar «El video no
    /// arrancó» (8 segundos). Solo lo cambian las pruebas, para no esperar.
    pub fn set_video_start_ms(&self, ms: i64) {
        self.video_start_ms.store(ms.clamp(0, 600_000), Ordering::SeqCst);
    }

    pub fn video_start_ms(&self) -> i64 {
        self.video_start_ms.load(Ordering::SeqCst)
    }

    /// Qué es una dirección y cómo se abriría en clase ahora mismo: la pista del
    /// diálogo de enlaces. `None`: todavía no es una dirección web.
    pub fn inspect_link(&self, url: &str, mode: LinkMode) -> Option<LinkInfo> {
        let url = url.trim();
        if url.len() > 2000 || url.contains(char::is_whitespace) {
            return None;
        }
        let browser = lock(&self.classroom).browser_caps.is_some();
        crate::browser::link_info(url, LinkOpts { mode, variant: 0 }, browser)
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
        let settings = repo::misc::update_settings(&self.db(), patch)?;
        // El interruptor «Mostrar páginas web dentro de la aplicación» vale desde ya.
        if self.refresh_browser_caps() {
            self.publish();
        }
        Ok(settings)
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
        self.refresh_browser_caps();
        self.publish();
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
        self.refresh_browser_caps();
        self.publish();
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
        // Los ajustes restaurados pueden traer apagado el navegador de la clase.
        self.refresh_browser_caps();
        self.publish();
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Vistas y eventos
    // -----------------------------------------------------------------------

    fn build_views(&self) -> (PrivateView, bool) {
        let mut cs = lock(&self.classroom);
        // Una página que ya no corresponde (otro punto, clase terminada…) se cierra aquí.
        settle_browser(&mut cs);
        let lv = lock(&self.live);
        let current_q = cs.session.as_ref().and_then(|s| s.current_question()).map(|q| q.id.clone());
        let live_public = lv.running.as_ref().map(|r| r.public(current_q.as_deref()));
        let stage = build_audience_stage(&cs, live_public.as_ref());
        let changed = cs.last_audience.as_ref() != Some(&stage);
        if changed {
            cs.audience_revision += 1;
            cs.last_audience = Some(stage.clone());
        }
        let now = now_ms();
        let monitors = lock(&self.monitors).clone();
        let browser = cs.browser.as_ref().map(|b| browser_view(b, browser_want(&cs, &monitors).place, now, self.video_start_ms()));
        let view = PrivateView {
            session: build_session_view(&cs),
            audience: AudienceView { revision: cs.audience_revision, stage },
            blank: cs.blank,
            projector: cs.projector.clone(),
            live: lv.running.as_ref().map(live::private_view),
            video_status: cs.video_status.clone(),
            countdown_ends_at_ms: cs.countdown.as_ref().map(|c| c.ends_at_ms),
            now_ms: now,
            monitors,
            browser_caps: cs.browser_caps,
            browser,
        };
        (view, changed)
    }

    /// Publica el estado: lo envía a Mi pantalla y, si cambió, a la pantalla de
    /// alumnos; después le dice al navegador de la clase dónde debe estar.
    ///
    /// Es el ÚNICO lugar que muestra u oculta la ventana del navegador. Todo lo
    /// que cambia la clase (ocultar con B, siguiente, pausa, terminar, proyector
    /// desconectado…) termina aquí, así que ningún camino puede olvidarla.
    pub fn publish(&self) {
        let (view, changed) = self.build_views();
        self.events.private_state(&view);
        if changed {
            self.events.audience_view(&view.audience);
        }
        self.sync_browser();
    }

    /// Calcula lo que debe hacer el navegador y, si cambió, se lo pide al anfitrión.
    ///
    /// Un solo hilo aplica a la vez, y siempre lo último. Nadie espera aquí: si
    /// otro hilo tiene el turno (o esta misma llamada más arriba, si un anfitrión
    /// avisara algo desde dentro de `apply`), se deja la marca de «hay cambios» y
    /// quien tiene el turno vuelve a calcular antes de soltarlo.
    fn sync_browser(&self) {
        self.browser_dirty.store(true, Ordering::SeqCst);
        loop {
            let turn = match self.browser_sync.try_lock() {
                Ok(turn) => turn,
                Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => return,
            };
            while self.browser_dirty.swap(false, Ordering::SeqCst) {
                let want = {
                    let cs = lock(&self.classroom);
                    let monitors = lock(&self.monitors);
                    browser_want(&cs, &monitors)
                };
                // Desde aquí, sin el candado de la clase: el anfitrión puede tardar.
                let changed = {
                    let mut applied = lock(&self.browser_applied);
                    let changed = *applied != want;
                    if changed {
                        *applied = want.clone();
                    }
                    changed
                };
                if changed {
                    self.browser().apply(&want);
                }
            }
            drop(turn);
            // Un cambio que llegó justo al soltar el turno no se pierde.
            if !self.browser_dirty.load(Ordering::SeqCst) {
                return;
            }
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
            cs.browser = None;
        }
        self.publish();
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
        self.publish();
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
        self.publish();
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
        self.publish();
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
        self.publish();
        Ok(())
    }

    pub fn classroom_set_page(&self, page: i32) -> AppResult<()> {
        self.with_session(|cs| {
            let s = cs.session.as_mut().unwrap();
            let (from, to) = s.page_range().ok_or_else(|| AppError::user("El punto actual no es una presentación."))?;
            s.page = page.clamp(from, to);
            Ok(())
        })?;
        self.publish();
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
        self.publish();
        Ok(v)
    }

    /// «Reproducir», «Pausar», ±10 s y volumen del video del punto actual, sea cual sea:
    ///
    /// - un video de la biblioteca o incrustado (YouTube, Vimeo, archivo) se
    ///   maneja en la pantalla de alumnos, como siempre;
    /// - un video de otra plataforma (Facebook, TikTok…) se maneja en el
    ///   navegador de la clase. «Reproducir» con la página cerrada la abre
    ///   proyectada y reproduce: un solo clic, como cualquier otro video.
    ///
    /// Si el punto actual no es un video, no cambia nada y lo dice.
    pub async fn classroom_video(&self, action: &str, value: Option<f64>) -> AppResult<()> {
        if !matches!(action, "play" | "pause" | "toggle" | "seek" | "seek_by" | "volume") {
            return Err(AppError::user("Acción de video no válida."));
        }
        let route = {
            let mut cs = lock(&self.classroom);
            settle_browser(&mut cs);
            video_route(&cs)?
        };
        let (ready, private, playing) = match route {
            VideoRoute::Stage => return self.stage_video(action, value),
            VideoRoute::Page => return self.browser_video(action, value),
            VideoRoute::Browser { ready, private, playing } => (ready, private, playing),
        };
        let play = action == "play" || (action == "toggle" && !playing);
        if !play {
            if !ready {
                return Err(AppError::user("El video todavía no está abierto. Pulse «Reproducir»."));
            }
            return self.browser_video(action, value);
        }
        // «Reproducir» es para los alumnos, salvo que el profesor esté revisando el video solo él.
        if !(ready && private) {
            self.browser_open(BrowserShow::Students, None).await?;
            // Sin Internet no se abrió nada (el aviso ya está en Mi pantalla), o la clase siguió mientras tanto.
            let opened = lock(&self.classroom).browser.as_ref().is_some_and(|b| b.healthy());
            if !opened {
                return Ok(());
            }
        }
        self.browser_video("play", None)
    }

    /// Cambia, desde ya, cómo se abre el enlace del punto actual («Cómo abrirlo»
    /// sin salir de la clase). Sirve para rescatar un video de YouTube que no se
    /// deja incrustar («Abrir como página») o para sacar de la aplicación un
    /// enlace que da problemas. Lo que estuviera abierto de la forma anterior
    /// se cierra. Con `remember`, queda guardado en el enlace para las clases
    /// siguientes.
    pub fn classroom_link_mode(&self, mode: LinkMode, remember: bool) -> AppResult<()> {
        let (resource_id, before) = {
            let cs = lock(&self.classroom);
            let s = cs.session.as_ref().ok_or_else(|| AppError::user("No hay ninguna clase en curso."))?;
            let link = s.current_item().and_then(|i| i.resource.as_ref()).filter(|r| r.kind == ResourceKind::Link && r.url.is_some());
            let r = link.ok_or_else(|| AppError::user("El punto actual no es un enlace."))?;
            (r.id.clone(), r.link_opts.unwrap_or_default())
        };
        // La forma de abrir que se recordaba era del modo anterior.
        let after = LinkOpts { mode, variant: if mode == before.mode { before.variant } else { 0 } };
        if remember {
            let patch = repo::resources::ResourcePatch {
                link_opts: Some(repo::resources::LinkOptsPatch { mode: Some(mode), variant: None }),
                ..Default::default()
            };
            // Sin el candado de la clase. Si el material ya no está (se envió a la papelera
            // durante la clase), el cambio vale igual para esta clase.
            let saved = repo::resources::update_resource(&self.db(), &resource_id, &patch);
            if let Err(e) = saved {
                eprintln!("[aula-core] no se pudo guardar cómo abrir el enlace: {e}");
            }
        }
        {
            let mut guard = lock(&self.classroom);
            let cs = &mut *guard;
            if let Some(s) = cs.session.as_mut() {
                let resources = s.class.blocks.iter_mut().flat_map(|b| b.items.iter_mut()).filter_map(|i| i.resource.as_mut());
                for r in resources.filter(|r| r.id == resource_id) {
                    r.link_opts = Some(after);
                    r.link_info = r.url.as_deref().and_then(|url| crate::browser::link_info(url, after, true));
                }
                // Lo que estaba sonando o abierto era de la forma anterior.
                s.video.position_s = s.video.current(now_ms());
                s.video.playing = false;
                s.video.at_ms = now_ms();
            }
            if matches!(cs.browser.as_ref().map(|b| b.origin), Some(BrowserOrigin::Item { .. })) {
                cs.browser = None;
            }
            cs.video_status = None;
        }
        self.publish();
        Ok(())
    }

    /// Video de la biblioteca o incrustado: lo reproduce la pantalla de alumnos.
    fn stage_video(&self, action: &str, value: Option<f64>) -> AppResult<()> {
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
        self.publish();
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
        self.publish();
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
        self.publish();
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
        self.publish();
        Ok(())
    }

    pub fn classroom_countdown_stop(&self) -> AppResult<()> {
        {
            let mut cs = lock(&self.classroom);
            cs.countdown = None;
            cs.mode = StageMode::Item;
        }
        self.publish();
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
        self.publish();
        Ok(())
    }

    pub fn classroom_set_minutes(&self, block: usize, minutes: i32) -> AppResult<()> {
        self.with_session(|cs| {
            let s = cs.session.as_mut().unwrap();
            let slot = s.minutes_override.get_mut(block).ok_or_else(|| AppError::user("Parte no válida."))?;
            *slot = Some(minutes.clamp(1, 300));
            Ok(())
        })?;
        self.publish();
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
            // La página abierta en el navegador de la clase se cierra con la clase.
            cs.browser = None;
            id
        };
        if let Some(id) = session_id {
            repo::sessions::end_session(&self.db(), &id)?;
        }
        self.publish();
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
            self.publish();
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
        self.publish();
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
        self.publish();
        Ok(())
    }

    pub fn projection_close(&self) {
        self.windows.close_audience();
        {
            let mut cs = lock(&self.classroom);
            cs.projector.open = false;
            // La página deja de mostrarse: no salta a la pantalla del profesor con sonido.
            if let Some(b) = cs.browser.as_mut() {
                b.shown = false;
            }
        }
        self.publish();
    }

    /// El profesor (o Windows) cerró la ventana de alumnos.
    pub fn on_audience_closed(&self) {
        {
            let mut cs = lock(&self.classroom);
            if !cs.projector.open {
                return;
            }
            cs.projector.open = false;
            if let Some(b) = cs.browser.as_mut() {
                b.shown = false;
            }
        }
        self.publish();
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
        self.publish();
    }

    // -----------------------------------------------------------------------
    // Navegador de la clase: páginas web y videos de otras plataformas
    // -----------------------------------------------------------------------
    //
    // Ninguna de estas funciones muestra ni oculta la ventana: cambian el estado
    // y terminan en `publish()`, que es quien decide (`browser_want`).
    // Al anfitrión nunca se le llama con el candado de la clase tomado.

    /// «Ver solo yo» o «Mostrar a los alumnos». Abre el enlace del punto actual
    /// o, en la navegación libre, lo que el profesor escribió (`text`). Si la
    /// página ya está abierta, solo cambia a quién se le muestra.
    ///
    /// Antes de abrir se comprueba que se llega al sitio. Si no se llega, no se
    /// abre ninguna ventana: queda anotado el error y Mi pantalla ofrece «Reintentar».
    pub async fn browser_open(&self, place: BrowserShow, text: Option<&str>) -> AppResult<()> {
        let text = text.map(str::trim).filter(|t| !t.is_empty());
        let (load, already_open) = {
            let mut cs = lock(&self.classroom);
            settle_browser(&mut cs);
            let session = browser_ready(&cs)?;
            let open = cs.browser.as_ref();
            let load = match (cs.mode == StageMode::Browser, text) {
                (true, Some(t)) => {
                    let url = crate::browser::resolve_address(t)?;
                    BrowserLoad { origin: BrowserOrigin::AdHoc, kind: BrowserKind::Page, urls: vec![url.clone()], variant: 0, url, place: Some(place) }
                }
                (true, None) => match open {
                    Some(b) => BrowserLoad::again(b, Some(place)),
                    None => return Err(AppError::user("Escriba una dirección o lo que quiere buscar.")),
                },
                (false, Some(_)) => return Err(AppError::user("Para abrir otra página, pulse primero «Navegador».")),
                (false, None) => match open {
                    Some(b) => BrowserLoad::again(b, Some(place)),
                    None => {
                        let plan = session.current_item().and_then(|i| i.resource.as_ref()).map(|r| link_plan(r, true));
                        let Some(LinkPlan::Browser { kind, urls, variant }) = plan else {
                            return Err(AppError::user("El punto actual no es una página web."));
                        };
                        let variant = variant.min(urls.len().saturating_sub(1) as u8);
                        let url = urls.get(variant as usize).cloned().ok_or_else(|| AppError::user(crate::browser::REFUSED_ADDRESS))?;
                        BrowserLoad { origin: BrowserOrigin::Item { stop: session.stop_index }, kind, urls, variant, url, place: Some(place) }
                    }
                },
            };
            let already_open = open.is_some_and(|b| b.healthy() && b.url == load.url);
            (load, already_open)
        };
        // Sin candados: la comprobación puede tardar varios segundos.
        let reachable = if already_open { Ok(()) } else { self.browser().preflight(&load.url).await };
        self.browser_finish(load, false, reachable)
    }

    /// «Ir»: una dirección o una búsqueda en la página abierta. En la navegación
    /// libre, si todavía no hay página, la abre solo para el profesor.
    pub async fn browser_go(&self, text: &str) -> AppResult<()> {
        let url = crate::browser::resolve_address(text)?;
        let load = {
            let mut cs = lock(&self.classroom);
            settle_browser(&mut cs);
            browser_ready(&cs)?;
            match cs.browser.as_ref() {
                Some(b) => BrowserLoad { url, ..BrowserLoad::again(b, None) },
                None if cs.mode == StageMode::Browser => BrowserLoad {
                    origin: BrowserOrigin::AdHoc,
                    kind: BrowserKind::Page,
                    urls: vec![url.clone()],
                    variant: 0,
                    url,
                    place: Some(BrowserShow::Private),
                },
                None => return Err(AppError::user(NO_PAGE)),
            }
        };
        let reachable = self.browser().preflight(&load.url).await;
        self.browser_finish(load, true, reachable)
    }

    /// «Reintentar» / «Abrir de nuevo»: vuelve a intentar la página que falló.
    /// Si no había fallado, la recarga.
    pub async fn browser_retry(&self) -> AppResult<()> {
        let load = {
            let mut cs = lock(&self.classroom);
            settle_browser(&mut cs);
            browser_ready(&cs)?;
            let b = cs.browser.as_ref().ok_or_else(|| AppError::user(NO_PAGE))?;
            (!b.healthy()).then(|| BrowserLoad::again(b, None))
        };
        let Some(load) = load else {
            self.browser().command(BrowserCommand::Reload);
            return Ok(());
        };
        let reachable = self.browser().preflight(&load.url).await;
        self.browser_finish(load, true, reachable)
    }

    /// «Probar de otra forma»: abre el mismo enlace con su dirección siguiente.
    ///
    /// Si el profesor ya había pulsado «Reproducir», la forma nueva arranca sola
    /// (y la espera del aviso «El video no arrancó» empieza de nuevo). Cuando el
    /// video por fin se reproduce, esa forma queda guardada en el enlace.
    pub async fn browser_variant(&self) -> AppResult<()> {
        let (load, replay) = {
            let mut cs = lock(&self.classroom);
            settle_browser(&mut cs);
            browser_ready(&cs)?;
            let b = cs.browser.as_ref().ok_or_else(|| AppError::user(NO_PAGE))?;
            if b.urls.len() < 2 {
                return Err(AppError::user("Este enlace solo se puede abrir de una forma."));
            }
            let variant = (b.variant as usize + 1) % b.urls.len();
            let replay = b.play_asked_at.is_some() || b.status.video.as_ref().is_some_and(|v| !v.paused && !v.ended);
            (BrowserLoad { variant: variant as u8, url: b.urls[variant].clone(), ..BrowserLoad::again(b, None) }, replay)
        };
        let reachable = self.browser().preflight(&load.url).await;
        let url = load.url.clone();
        self.browser_finish(load, true, reachable)?;
        if replay {
            let loaded = lock(&self.classroom).browser.as_ref().is_some_and(|b| b.healthy() && b.url == url);
            if loaded {
                self.browser_video("play", None)?;
            }
        }
        Ok(())
    }

    /// Anota el resultado de la comprobación de conexión y publica.
    fn browser_finish(&self, load: BrowserLoad, force: bool, reachable: Result<(), BrowserFailure>) -> AppResult<()> {
        // El tamaño de la letra guardado se lee antes de tomar el candado de la clase.
        let zoom = self.settings().map(|s| s.browser_zoom).unwrap_or(BROWSER_ZOOM_DEFAULT);
        let outcome = {
            let mut cs = lock(&self.classroom);
            settle_browser(&mut cs);
            apply_load(&mut cs, load, force, reachable, zoom, || self.browser_epoch.fetch_add(1, Ordering::SeqCst) + 1)
        };
        self.publish();
        outcome
    }

    /// Cambia a quién se le muestra la página abierta: «Mostrar a los alumnos» o
    /// «Traer a mi pantalla».
    pub fn browser_place(&self, place: BrowserShow) -> AppResult<()> {
        {
            let mut cs = lock(&self.classroom);
            settle_browser(&mut cs);
            browser_ready(&cs)?;
            if cs.browser.is_none() {
                return Err(AppError::user(NO_PAGE));
            }
            show_to(&mut cs, place);
        }
        self.publish();
        Ok(())
    }

    /// Atrás, adelante, recargar, subir, bajar, clic y rueda: van directo a la página.
    pub fn browser_command(&self, cmd: BrowserCommand) -> AppResult<()> {
        self.browser_live()?;
        self.browser().command(sane_command(cmd));
        Ok(())
    }

    /// Comprueba que hay una página abierta y sin fallos.
    fn browser_live(&self) -> AppResult<()> {
        let mut cs = lock(&self.classroom);
        settle_browser(&mut cs);
        let b = cs.browser.as_ref().ok_or_else(|| AppError::user(NO_PAGE))?;
        if !b.healthy() {
            return Err(AppError::user("La página no está abierta. Pulse «Reintentar»."));
        }
        Ok(())
    }

    /// «Letra +» y «Letra −». El tamaño queda guardado para todas las páginas.
    pub fn browser_zoom(&self, bigger: bool) -> AppResult<f64> {
        let zoom = {
            let mut cs = lock(&self.classroom);
            settle_browser(&mut cs);
            let b = cs.browser.as_mut().ok_or_else(|| AppError::user(NO_PAGE))?;
            b.zoom = clamp_browser_zoom(if bigger { b.zoom * 1.1 } else { b.zoom / 1.1 });
            b.zoom
        };
        self.publish();
        let db = self.db();
        let mut s = repo::misc::load_settings(&db)?;
        s.browser_zoom = zoom;
        repo::misc::save_settings(&db, &s)?;
        Ok(zoom)
    }

    /// «Solo el video». `None` alterna.
    pub fn browser_cinema(&self, on: Option<bool>) -> AppResult<bool> {
        let cinema = {
            let mut cs = lock(&self.classroom);
            settle_browser(&mut cs);
            let b = cs.browser.as_mut().ok_or_else(|| AppError::user(NO_PAGE))?;
            b.cinema = on.unwrap_or(!b.cinema);
            b.cinema
        };
        self.publish();
        Ok(cinema)
    }

    /// Maneja el video de la página abierta: `play`, `pause`, `toggle`, `seek`,
    /// `seek_by` y `volume` (las mismas acciones que `classroom_video`).
    pub fn browser_video(&self, action: &str, value: Option<f64>) -> AppResult<()> {
        let value = value.filter(|v| v.is_finite());
        let cmd = {
            let mut cs = lock(&self.classroom);
            settle_browser(&mut cs);
            let b = cs.browser.as_mut().ok_or_else(|| AppError::user(NO_PAGE))?;
            if !b.healthy() {
                return Err(AppError::user("La página no está abierta. Pulse «Reintentar»."));
            }
            let playing = b.status.video.as_ref().is_some_and(|v| !v.paused && !v.ended);
            let cmd = match action {
                "play" => VideoCommand::Play,
                "pause" => VideoCommand::Pause,
                "toggle" if playing => VideoCommand::Pause,
                "toggle" => VideoCommand::Play,
                "seek" => VideoCommand::Seek(value.unwrap_or(0.0).max(0.0)),
                "seek_by" => VideoCommand::SeekBy(value.unwrap_or(0.0)),
                "volume" => VideoCommand::Volume(value.unwrap_or(1.0).clamp(0.0, 1.0)),
                _ => return Err(AppError::user("Acción de video no válida.")),
            };
            match cmd {
                // Si en unos segundos el video no avanza, Mi pantalla avisa.
                VideoCommand::Play => {
                    b.play_asked_at = Some(now_ms());
                    b.play_asked_t = b.status.video.as_ref().map(|v| v.t).unwrap_or(0.0);
                    // El profesor quiere verlo (otra vez): ya no se retiene.
                    b.ended_hold = false;
                }
                VideoCommand::Pause => b.play_asked_at = None,
                _ => {}
            }
            cmd
        };
        self.browser().command(BrowserCommand::Video(cmd));
        self.publish();
        if cmd == VideoCommand::Play {
            // El aviso «El video no arrancó» debe aparecer aunque la página no informe nada más.
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                let core = self.clone();
                let wait = self.video_start_ms().max(0) as u64 + 200;
                runtime.spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
                    core.publish();
                });
            }
        }
        Ok(())
    }

    /// «Cerrar la página» / «Volver al contenido».
    pub fn browser_close(&self) -> AppResult<()> {
        {
            let mut cs = lock(&self.classroom);
            cs.browser = None;
            if cs.mode == StageMode::Browser {
                cs.mode = StageMode::Item;
            }
        }
        self.publish();
        Ok(())
    }

    /// «Navegador»: navegación libre. Muestra la caja de la dirección en Mi
    /// pantalla; no abre nada ni cambia lo que ven los alumnos.
    pub fn browser_adhoc(&self) -> AppResult<()> {
        {
            let mut cs = lock(&self.classroom);
            settle_browser(&mut cs);
            browser_ready(&cs)?;
            cs.browser = None;
            cs.mode = StageMode::Browser;
        }
        self.publish();
        Ok(())
    }

    /// «Borrar lo que recuerda el navegador de la clase» (cuentas abiertas, avisos aceptados).
    pub fn browser_clear_data(&self) -> AppResult<()> {
        if self.classroom_active() {
            return Err(AppError::user("Termine la clase antes de borrar lo que recuerda el navegador de la clase."));
        }
        self.browser().clear_data().map_err(|e| {
            eprintln!("[aula-core] no se pudieron borrar los datos del navegador de la clase: {e}");
            AppError::user("No se pudo borrar. Cierre Aula Digital, vuelva a abrirla e inténtelo de nuevo.")
        })
    }

    /// Foto de lo proyectado, para Mi pantalla. Solo existe mientras la página
    /// se está proyectando: nunca muestra algo que los alumnos no vean ya.
    pub fn browser_preview(&self) -> Option<Vec<u8>> {
        if lock(&self.browser_applied).place != BrowserPlace::Projected {
            return None;
        }
        self.browser().preview()
    }

    /// El anfitrión avisa lo que pasa en la página. Los avisos de una página que
    /// ya no es la abierta (otro `epoch`) se ignoran.
    pub fn on_browser_event(&self, epoch: u64, event: BrowserEvent) {
        let mut pause = false;
        let mut remember = None;
        let key = {
            let mut guard = lock(&self.classroom);
            let cs = &mut *guard;
            let Some(b) = cs.browser.as_mut().filter(|b| b.epoch == epoch) else {
                return;
            };
            match event {
                // Pasar de punto con el foco en la página solo vale si es lo que ven los
                // alumnos: en «solo para mí» esas teclas no deben cerrarle la página al profesor.
                BrowserEvent::Key(k) => Some(k).filter(|k| *k == BrowserKey::Blank || b.shown),
                BrowserEvent::Closed => {
                    let adhoc = b.origin == BrowserOrigin::AdHoc;
                    cs.browser = None;
                    if adhoc && cs.mode == StageMode::Browser {
                        cs.mode = StageMode::Item;
                    }
                    None
                }
                other => {
                    let noted = note_browser_event(b, other);
                    pause = noted.pause;
                    // El video se reproduce con una forma de abrirlo distinta de la guardada: se recuerda.
                    if noted.playing && b.variant != b.variant_saved {
                        if let BrowserOrigin::Item { stop } = b.origin {
                            let resource = cs.session.as_ref().filter(|s| s.stop_index == stop).and_then(|s| s.current_item()).and_then(|i| i.resource.as_ref());
                            if let Some(r) = resource {
                                b.variant_saved = b.variant;
                                remember = Some((r.id.clone(), b.variant));
                            }
                        }
                    }
                    None
                }
            }
        };
        // Ya sin el candado de la clase: el anfitrión, la base de datos y las
        // funciones de la clase (que lo vuelven a tomar y publican).
        if pause {
            self.browser().command(BrowserCommand::Video(VideoCommand::Pause));
        }
        if let Some((resource_id, variant)) = remember {
            self.remember_variant(&resource_id, variant);
        }
        match key {
            Some(BrowserKey::Blank) => {
                let _ = self.classroom_blank(None);
            }
            Some(BrowserKey::Next) => {
                let _ = self.classroom_next();
            }
            Some(BrowserKey::Prev) => {
                let _ = self.classroom_prev();
            }
            None => self.publish(),
        }
    }

    /// Guarda en el enlace la forma de abrir el video que funcionó, para que la
    /// próxima vez se use esa primero. También en la copia de la clase en curso.
    fn remember_variant(&self, resource_id: &str, variant: u8) {
        // Primero la base de datos y después la clase: nunca los dos candados a la vez.
        let saved = repo::resources::remember_link_variant(&self.db(), resource_id, variant);
        if let Err(e) = saved {
            eprintln!("[aula-core] no se pudo recordar la forma de abrir el video: {e}");
            return;
        }
        let mut cs = lock(&self.classroom);
        let Some(s) = cs.session.as_mut() else { return };
        let resources = s.class.blocks.iter_mut().flat_map(|b| b.items.iter_mut()).filter_map(|i| i.resource.as_mut());
        for r in resources.filter(|r| r.id == resource_id) {
            r.link_opts = Some(LinkOpts { variant, ..r.link_opts.unwrap_or_default() });
        }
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
            self.publish();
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
        self.publish();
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
        self.publish();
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
        self.publish();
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
        self.publish();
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
        self.publish();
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

// ---------------------------------------------------------------------------
// Navegador de la clase: piezas sin candados
// ---------------------------------------------------------------------------

const NO_PAGE: &str = "No hay ninguna página abierta.";

/// Página que se quiere abrir (o volver a cargar) en el navegador de la clase.
struct BrowserLoad {
    origin: BrowserOrigin,
    kind: BrowserKind,
    urls: Vec<String>,
    variant: u8,
    url: String,
    /// A quién mostrarla al terminar. `None`: se queda como estaba.
    place: Option<BrowserShow>,
}

impl BrowserLoad {
    /// La misma página que ya está abierta.
    fn again(b: &BrowserSession, place: Option<BrowserShow>) -> Self {
        BrowserLoad { origin: b.origin, kind: b.kind, urls: b.urls.clone(), variant: b.variant, url: b.url.clone(), place }
    }
}

/// Hay navegador de la clase y una clase en curso.
fn browser_ready(cs: &ClassroomState) -> AppResult<&ActiveSession> {
    if cs.browser_caps.is_none() {
        return Err(AppError::user("Las páginas web dentro de Aula Digital no están disponibles. Abra el enlace en el navegador."));
    }
    cs.session.as_ref().ok_or_else(|| AppError::user("No hay ninguna clase en curso."))
}

/// Anota en el estado el resultado de pedir una página.
fn apply_load(
    cs: &mut ClassroomState,
    load: BrowserLoad,
    force: bool,
    reachable: Result<(), BrowserFailure>,
    zoom: f64,
    new_epoch: impl FnOnce() -> u64,
) -> AppResult<()> {
    // Mientras se comprobaba la conexión la clase pudo seguir: si ya no toca esta página, no se abre.
    let still_wanted = cs.browser_caps.is_some()
        && match load.origin {
            BrowserOrigin::Item { stop } => cs.mode != StageMode::Browser && cs.session.as_ref().is_some_and(|s| s.stop_index == stop),
            BrowserOrigin::AdHoc => cs.mode == StageMode::Browser && cs.session.is_some(),
        };
    if !still_wanted {
        return Ok(());
    }
    match cs.browser.as_mut() {
        Some(b) => {
            if force || !b.healthy() || b.url != load.url {
                match reachable {
                    Ok(()) => {
                        b.variant = load.variant;
                        b.load(load.url);
                    }
                    // La página que ya estaba abierta se queda como está; el profesor recibe el mensaje.
                    Err(failure) if b.healthy() => return Err(AppError::user(failure.message())),
                    Err(failure) => {
                        b.variant = load.variant;
                        b.url = load.url;
                        b.error = Some(failure);
                    }
                }
            }
        }
        None => {
            // Una página nueva solo se abre si se dijo para quién (el profesor pudo cerrarla mientras tanto).
            if load.place.is_none() {
                return Ok(());
            }
            let mut b = BrowserSession::new(new_epoch(), load.origin, load.kind, load.urls, load.variant, load.url.clone(), clamp_browser_zoom(zoom));
            match reachable {
                Ok(()) => b.load(load.url),
                // No se abre ninguna ventana: queda el error para «Reintentar».
                Err(failure) => b.error = Some(failure),
            }
            cs.browser = Some(b);
        }
    }
    if let Some(place) = load.place {
        show_to(cs, place);
    }
    Ok(())
}

/// «Mostrar a los alumnos» o «solo para mí».
fn show_to(cs: &mut ClassroomState, place: BrowserShow) {
    let Some(b) = cs.browser.as_mut() else { return };
    match place {
        BrowserShow::Private => {
            b.shown = false;
            b.private = true;
        }
        BrowserShow::Students => {
            b.shown = true;
            b.private = false;
            let of_the_class = matches!(b.origin, BrowserOrigin::Item { .. });
            // Como «Reproducir» en un video: mostrar quita «Ocultar pantalla» y, si la
            // página es del punto actual, también la pantalla de espera o la pausa.
            cs.blank = false;
            if of_the_class {
                cs.mode = StageMode::Item;
                if let Some(s) = cs.session.as_mut() {
                    s.showing = true;
                    s.mark_block_started();
                }
            }
        }
    }
}

/// Deja las órdenes dentro de límites razonables (llegan desde la interfaz).
fn sane_command(cmd: BrowserCommand) -> BrowserCommand {
    let unit = |v: f64| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 };
    let bounded = |v: f64, max: f64| if v.is_finite() { v.clamp(-max, max) } else { 0.0 };
    match cmd {
        BrowserCommand::ScrollPages(pages) => BrowserCommand::ScrollPages(bounded(pages, 10.0)),
        BrowserCommand::Wheel { x, y, dy } => BrowserCommand::Wheel { x: unit(x), y: unit(y), dy: bounded(dy, 5000.0) },
        BrowserCommand::Click { x, y } => BrowserCommand::Click { x: unit(x), y: unit(y) },
        other => other,
    }
}

/// Lo que hay que hacer después de anotar un aviso del anfitrión.
#[derive(Default)]
struct Noted {
    /// Algo empezó a reproducirse solo después de que el video terminó: hay que pausarlo.
    pause: bool,
    /// El video se está reproduciendo de verdad (su tiempo avanza).
    playing: bool,
}

/// Anota en la sesión lo que avisó el anfitrión (menos teclas y cierre, que cambian la clase).
fn note_browser_event(b: &mut BrowserSession, event: BrowserEvent) -> Noted {
    let mut noted = Noted::default();
    match event {
        BrowserEvent::Status(mut status) => {
            status.url = status.url.chars().take(4000).collect();
            status.title = crate::util::clean_text(&status.title, 300);
            if let Some(v) = status.video.as_mut() {
                v.t = if v.t.is_finite() { v.t.max(0.0) } else { 0.0 };
                v.d = v.d.filter(|d| d.is_finite() && *d > 0.0);
                v.vol = if v.vol.is_finite() { v.vol.clamp(0.0, 1.0) } else { 1.0 };
                // El video ya se mueve: no hace falta el aviso «El video no arrancó».
                if b.play_asked_at.is_some() && !v.paused && (v.t - b.play_asked_t).abs() > 0.25 {
                    b.play_asked_at = None;
                }
                if v.ended {
                    // Terminó: ya no se espera que arranque, y en modo video nada más empieza solo.
                    b.play_asked_at = None;
                    if b.video_mode() {
                        b.ended_hold = true;
                    }
                } else if b.ended_hold && !v.paused {
                    // La página siguió sola con otra cosa (el video siguiente de una lista, un anuncio).
                    noted.pause = true;
                } else if !v.paused {
                    // Avanza respecto al aviso anterior de esta misma página (al cargar otra se borra).
                    noted.playing = b.status.video.as_ref().is_some_and(|before| !before.ended && v.t > before.t + 0.2);
                }
            }
            b.status = status;
        }
        BrowserEvent::Failed(failure) => b.error = Some(failure),
        BrowserEvent::Blocked(what) => {
            b.blocked = Some(what);
            b.blocked_rev += 1;
        }
        BrowserEvent::Preview => b.preview_rev += 1,
        BrowserEvent::Key(_) | BrowserEvent::Closed => {}
    }
    noted
}

/// A dónde va una orden de video («Reproducir», «Pausar»…).
enum VideoRoute {
    /// Video de la biblioteca o incrustado: lo reproduce la pantalla de alumnos.
    Stage,
    /// Video de otra plataforma, en el navegador de la clase. `ready`: la página
    /// está abierta y sin fallos; `private`: el profesor la mira solo él.
    Browser { ready: bool, private: bool, playing: bool },
    /// Una página web abierta que tiene un video.
    Page,
}

/// Decide quién reproduce el video del punto actual. Si no es un video, lo dice.
fn video_route(cs: &ClassroomState) -> AppResult<VideoRoute> {
    let session = cs.session.as_ref().ok_or_else(|| AppError::user("No hay ninguna clase en curso."))?;
    let open = cs.browser.as_ref().filter(|b| b.healthy());
    let page_video = open.is_some_and(|b| b.status.video.is_some());
    let not_a_video = || AppError::user("El punto actual no es un video.");
    if cs.mode == StageMode::Browser {
        // Navegación libre: el único video que hay es el de la página abierta.
        return match page_video {
            true => Ok(VideoRoute::Page),
            false => Err(AppError::user("Esta página no tiene un video que se pueda manejar desde aquí.")),
        };
    }
    let resource = session.current_item().and_then(|i| i.resource.as_ref()).ok_or_else(not_a_video)?;
    match resource.kind {
        ResourceKind::Video => Ok(VideoRoute::Stage),
        ResourceKind::Link => match link_plan(resource, cs.browser_caps.is_some()) {
            LinkPlan::Embed(_) => Ok(VideoRoute::Stage),
            LinkPlan::Browser { kind: BrowserKind::Video { .. }, .. } => Ok(VideoRoute::Browser {
                ready: open.is_some(),
                private: open.is_some_and(|b| b.private && !b.shown),
                playing: open.and_then(|b| b.status.video.as_ref()).is_some_and(|v| !v.paused && !v.ended),
            }),
            LinkPlan::Browser { kind: BrowserKind::Page, .. } if page_video => Ok(VideoRoute::Page),
            _ => Err(not_a_video()),
        },
        _ => Err(not_a_video()),
    }
}

/// La página abierta, para Mi pantalla.
fn browser_view(b: &BrowserSession, place: BrowserPlace, now: i64, video_start_ms: i64) -> BrowserView {
    let url = if b.status.url.is_empty() { b.url.clone() } else { b.status.url.clone() };
    BrowserView {
        place,
        shown: b.shown,
        adhoc: b.origin == BrowserOrigin::AdHoc,
        kind: b.kind.web_kind(),
        video_site: match b.kind {
            BrowserKind::Video { site } => Some(site),
            BrowserKind::Page => None,
        },
        site: crate::browser::site_of(&url),
        url,
        title: b.status.title.clone(),
        loading: b.error.is_none() && b.status.loading,
        can_back: b.status.can_back,
        can_forward: b.status.can_forward,
        editing: b.status.editing,
        error: b.error,
        message: b.error.map(|e| e.message().to_string()),
        blocked: b.blocked,
        blocked_message: b.blocked.map(|k| k.message().to_string()),
        blocked_rev: b.blocked_rev,
        zoom: b.zoom,
        cinema: b.cinema,
        video: b.status.video.clone(),
        play_asked: b.error.is_none() && b.play_asked_at.is_some(),
        no_video_yet: b.error.is_none() && b.play_asked_at.is_some_and(|at| now - at >= video_start_ms),
        variants: b.urls.len() as u32,
        variant: b.variant as u32,
        preview_rev: b.preview_rev,
    }
}

impl live::server::LiveHost for Core {
    fn with_live<T>(&self, f: impl FnOnce(&mut LiveRunning) -> T) -> Option<T> {
        lock(&self.live).running.as_mut().map(f)
    }
    fn changed(&self) {
        self.publish();
    }
}
