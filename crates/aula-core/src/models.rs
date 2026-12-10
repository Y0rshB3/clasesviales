//! Tipos de datos compartidos con la interfaz. `cargo test` genera sus
//! equivalentes TypeScript en `shared/types/generated` (ts-rs).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

// ---------- Módulos y clases ----------

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Module {
    pub id: String,
    pub name: String,
    pub description: String,
    pub position: i32,
    pub class_count: i32,
    #[ts(type = "number")]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ClassSummary {
    pub id: String,
    pub module_id: Option<String>,
    pub module_name: Option<String>,
    pub title: String,
    pub target_minutes: i32,
    pub is_template: bool,
    pub block_count: i32,
    pub planned_minutes: i32,
    pub item_count: i32,
    #[ts(type = "number")]
    pub updated_at: i64,
    #[ts(type = "number | null")]
    pub last_opened_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BlockKind {
    Intro,
    Content,
    Video,
    Break,
    Quiz,
    Closing,
    Free,
}

impl BlockKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            BlockKind::Intro => "intro",
            BlockKind::Content => "content",
            BlockKind::Video => "video",
            BlockKind::Break => "break",
            BlockKind::Quiz => "quiz",
            BlockKind::Closing => "closing",
            BlockKind::Free => "free",
        }
    }
    pub fn parse(s: &str) -> BlockKind {
        match s {
            "intro" => BlockKind::Intro,
            "content" => BlockKind::Content,
            "video" => BlockKind::Video,
            "break" => BlockKind::Break,
            "quiz" => BlockKind::Quiz,
            "closing" => BlockKind::Closing,
            _ => BlockKind::Free,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ItemType {
    Resource,
    Question,
    Article,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BlockItem {
    pub id: String,
    pub item_type: ItemType,
    pub position: i32,
    pub page_from: Option<i32>,
    pub page_to: Option<i32>,
    pub resource: Option<Resource>,
    pub question: Option<Question>,
    pub article: Option<LegalArticle>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Block {
    pub id: String,
    pub title: String,
    pub kind: BlockKind,
    pub planned_minutes: i32,
    pub notes: String,
    pub position: i32,
    pub items: Vec<BlockItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ClassDetail {
    pub id: String,
    pub module_id: Option<String>,
    pub module_name: Option<String>,
    pub title: String,
    pub target_minutes: i32,
    pub is_template: bool,
    pub notes: String,
    pub blocks: Vec<Block>,
    #[ts(type = "number")]
    pub updated_at: i64,
}

/// Plantilla de clase (incorporada o creada por el profesor).
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ClassTemplate {
    /// `builtin:90`, `builtin:60`, `builtin:empty` o el id de una clase plantilla.
    pub id: String,
    pub name: String,
    pub target_minutes: i32,
    pub blocks: Vec<TemplateBlock>,
    pub builtin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TemplateBlock {
    pub title: String,
    pub kind: BlockKind,
    pub planned_minutes: i32,
}

// ---------- Materiales ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ResourceKind {
    Pdf,
    Video,
    Image,
    Link,
    /// Diapositivas creadas dentro de Aula Digital.
    Slides,
}

impl ResourceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ResourceKind::Pdf => "pdf",
            ResourceKind::Video => "video",
            ResourceKind::Image => "image",
            ResourceKind::Link => "link",
            ResourceKind::Slides => "slides",
        }
    }
    pub fn parse(s: &str) -> ResourceKind {
        match s {
            "pdf" => ResourceKind::Pdf,
            "video" => ResourceKind::Video,
            "image" => ResourceKind::Image,
            "slides" => ResourceKind::Slides,
            _ => ResourceKind::Link,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ResourceStatus {
    Ok,
    Missing,
    Unplayable,
}

impl ResourceStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            ResourceStatus::Ok => "ok",
            ResourceStatus::Missing => "missing",
            ResourceStatus::Unplayable => "unplayable",
        }
    }
    pub fn parse(s: &str) -> ResourceStatus {
        match s {
            "missing" => ResourceStatus::Missing,
            "unplayable" => ResourceStatus::Unplayable,
            _ => ResourceStatus::Ok,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Resource {
    pub id: String,
    pub kind: ResourceKind,
    pub title: String,
    pub original_name: Option<String>,
    #[ts(type = "number | null")]
    pub size_bytes: Option<i64>,
    pub page_count: Option<i32>,
    pub duration_s: Option<f64>,
    pub url: Option<String>,
    pub status: ResourceStatus,
    pub module_id: Option<String>,
    #[ts(type = "number")]
    pub imported_at: i64,
    pub usage_count: i32,
    /// Temas del material (por ejemplo, «Señales», «Técnica 1»).
    pub tags: Vec<String>,
    /// PowerPoint (.pptx) guardado: sus textos se pueden editar sobre el diseño.
    pub editable_texts: bool,
    /// Solo enlaces: cómo eligió el profesor abrirlo («Cómo abrirlo»).
    #[serde(default)]
    pub link_opts: Option<LinkOpts>,
    /// Solo enlaces: qué es y cómo se abre (calculado; no se guarda). Supone
    /// que el navegador de la clase está disponible; durante la clase vale
    /// `SessionView.currentLink`, que sí lo sabe.
    #[serde(default)]
    pub link_info: Option<LinkInfo>,
}

/// «Cómo abrirlo»: lo que el profesor elige para un enlace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LinkMode {
    /// «Automático»: lo decide la dirección.
    #[default]
    Auto,
    /// «Como video (solo el video)»: en el navegador de la clase, aunque la
    /// dirección no se reconozca como un video.
    Video,
    /// «Como página web»: en el navegador de la clase, la página entera.
    Page,
    /// «Fuera de la aplicación (otro navegador)»: como antes de que existiera
    /// el navegador de la clase.
    External,
}

/// Opciones guardadas de un enlace (`resources.link_opts`, en JSON).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct LinkOpts {
    pub mode: LinkMode,
    /// Forma de abrir un video de otra plataforma que funcionó la última vez
    /// («Probar de otra forma»). 0: la primera.
    pub variant: u8,
}

/// Dónde se ve un enlace en clase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LinkTargetKind {
    /// Reproductor incrustado en la pantalla de alumnos (YouTube, Vimeo, archivo de video).
    Embed,
    /// Video de otra plataforma: navegador de la clase, «solo el video».
    BrowserVideo,
    /// Página web: navegador de la clase.
    Page,
    /// Fuera de la aplicación («Abrir en el navegador»): el profesor lo eligió
    /// así, la dirección no se puede abrir dentro o no hay navegador de la clase.
    External,
}

/// Qué es un enlace y cómo se abre, para decírselo al profesor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LinkInfo {
    pub target: LinkTargetKind,
    /// «Video de Facebook», «Video de YouTube», «Página web»…
    pub label: String,
    /// Nombre del sitio («www.facebook.com»).
    pub site: String,
    /// Reproductor incrustado que le corresponde por su dirección, si lo tiene.
    pub provider: Option<crate::online_video::VideoProvider>,
    /// Plataforma del video, si se reconoce por su dirección.
    pub video_site: Option<crate::online_video::VideoSite>,
    /// Formas de abrirlo en el navegador de la clase («Probar de otra forma»
    /// sirve si hay más de una).
    pub variants: u32,
}

/// Un tema y cuántos materiales lo tienen.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TagCount {
    pub tag: String,
    pub count: i32,
}

/// Resultado de agregar un archivo a la biblioteca.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportResult {
    pub path_name: String,
    pub resource: Option<Resource>,
    /// El mismo archivo ya estaba en la biblioteca (no se copió de nuevo).
    pub already_existed: bool,
    pub error: Option<String>,
    /// Programa con el que se convirtió una presentación de PowerPoint.
    pub converted_with: Option<String>,
}

// ---------- Preguntas ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum QuestionKind {
    Single,
    TrueFalse,
    Poll,
}

impl QuestionKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            QuestionKind::Single => "single",
            QuestionKind::TrueFalse => "true_false",
            QuestionKind::Poll => "poll",
        }
    }
    pub fn parse(s: &str) -> QuestionKind {
        match s {
            "true_false" => QuestionKind::TrueFalse,
            "poll" => QuestionKind::Poll,
            _ => QuestionKind::Single,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum QuestionStatus {
    Draft,
    Approved,
    Inactive,
}

impl QuestionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            QuestionStatus::Draft => "draft",
            QuestionStatus::Approved => "approved",
            QuestionStatus::Inactive => "inactive",
        }
    }
    pub fn parse(s: &str) -> QuestionStatus {
        match s {
            "draft" => QuestionStatus::Draft,
            "inactive" => QuestionStatus::Inactive,
            _ => QuestionStatus::Approved,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QuestionOption {
    pub id: String,
    pub text: String,
    pub is_correct: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Question {
    pub id: String,
    pub kind: QuestionKind,
    pub text: String,
    pub explanation: String,
    pub category: String,
    pub difficulty: String,
    pub source_note: String,
    pub status: QuestionStatus,
    /// manual, pasted, csv, ai
    pub origin: String,
    pub options: Vec<QuestionOption>,
    pub article_ids: Vec<String>,
    #[ts(type = "number")]
    pub updated_at: i64,
}

impl Question {
    pub fn correct_index(&self) -> Option<usize> {
        if self.kind == QuestionKind::Poll {
            return None;
        }
        self.options.iter().position(|o| o.is_correct)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct OptionInput {
    pub text: String,
    pub is_correct: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QuestionInput {
    pub kind: QuestionKind,
    pub text: String,
    #[serde(default)]
    pub explanation: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub difficulty: String,
    #[serde(default)]
    pub source_note: String,
    #[serde(default)]
    pub status: Option<QuestionStatus>,
    #[serde(default)]
    pub origin: Option<String>,
    pub options: Vec<OptionInput>,
    #[serde(default)]
    pub article_ids: Vec<String>,
}

// ---------- Normativa ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ValidationStatus {
    Pending,
    Validated,
}

impl ValidationStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            ValidationStatus::Pending => "pending",
            ValidationStatus::Validated => "validated",
        }
    }
    pub fn parse(s: &str) -> ValidationStatus {
        if s == "validated" {
            ValidationStatus::Validated
        } else {
            ValidationStatus::Pending
        }
    }
}

/// Qué tipo de fuente es: una norma (ley, decreto, resolución) o una guía de estudio
/// (por ejemplo, el «Manual de referencia para la conducción de vehículos»), que enseña
/// pero no reemplaza la norma.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SourceKind {
    #[default]
    Law,
    Guide,
}

impl SourceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            SourceKind::Law => "law",
            SourceKind::Guide => "guide",
        }
    }
    pub fn parse(s: &str) -> SourceKind {
        if s == "guide" {
            SourceKind::Guide
        } else {
            SourceKind::Law
        }
    }
}

/// Estado del resumen de un artículo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SummaryStatus {
    /// Sin resumen.
    None,
    /// Borrador (por ejemplo, de la IA) que el profesor aún no revisó: no se proyecta.
    Draft,
    /// Revisado por el profesor: se puede proyectar.
    Approved,
}

impl SummaryStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            SummaryStatus::None => "none",
            SummaryStatus::Draft => "draft",
            SummaryStatus::Approved => "approved",
        }
    }
    pub fn parse(s: &str) -> SummaryStatus {
        match s {
            "draft" => SummaryStatus::Draft,
            "approved" => SummaryStatus::Approved,
            _ => SummaryStatus::None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LegalSource {
    pub id: String,
    pub name: String,
    pub issuer: String,
    pub url: String,
    /// Fecha de consulta (AAAA-MM-DD), si se conoce.
    pub consulted_at: String,
    pub notes: String,
    pub validation_status: ValidationStatus,
    pub article_count: i32,
    pub infraction_count: i32,
    pub kind: SourceKind,
    /// El PDF de la fuente en Materiales (para «Ver en el PDF»), si sigue ahí.
    pub resource_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LegalArticle {
    pub id: String,
    pub source_id: String,
    pub source_name: String,
    pub number: String,
    pub title: String,
    pub text: String,
    pub category: String,
    /// Pendiente si el artículo o su fuente no están validados.
    pub validation_status: ValidationStatus,
    pub question_count: i32,
    /// Resumen en palabras simples (el texto oficial no se modifica).
    pub summary: String,
    pub summary_status: SummaryStatus,
    /// Cómo se actualizó, una nota por línea («Artículo modificado por el artículo 15 de la Ley … de 2016»).
    pub modifications: String,
    pub favorite: bool,
    pub source_kind: SourceKind,
    /// Página del PDF de la fuente donde empieza.
    pub page: Option<i32>,
    /// El PDF de la fuente en Materiales, si sigue ahí.
    pub pdf_id: Option<String>,
}

impl LegalArticle {
    /// «Artículo 12», «Sección 1.2.1», «Capítulo 3» o nada (término del glosario).
    pub fn label(&self) -> String {
        match (self.source_kind, self.number.is_empty()) {
            (_, true) => String::new(),
            (SourceKind::Law, false) => format!("Artículo {}", self.number),
            (SourceKind::Guide, false) if !self.number.contains('.') => format!("Capítulo {}", self.number),
            (SourceKind::Guide, false) => format!("Sección {}", self.number),
        }
    }
}

/// Una infracción de tránsito con su multa (por ejemplo, «C11»).
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Infraction {
    pub id: String,
    pub source_id: String,
    pub source_name: String,
    pub code: String,
    /// Descripción corta (primera oración del texto oficial).
    pub title: String,
    pub text: String,
    /// Multa en salarios mínimos legales diarios vigentes.
    pub smldv: Option<f64>,
    /// Multa en unidades de valor básico.
    pub uvb: Option<f64>,
    pub immobilization: bool,
    /// Artículos de la ley que la respaldan («Ley 769/2002: Arts. 30-55-131»).
    pub legal_refs: String,
    /// Explicación del profesor para los alumnos.
    pub explanation: String,
    pub modifications: String,
    pub favorite: bool,
    pub validation_status: ValidationStatus,
}

// ---------- Clases dictadas y resultados ----------

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SessionSummary {
    pub id: String,
    pub class_id: Option<String>,
    pub class_title: String,
    pub group_label: String,
    #[ts(type = "number")]
    pub started_at: i64,
    #[ts(type = "number | null")]
    pub ended_at: Option<i64>,
    pub activity_count: i32,
    /// Promedio de aciertos (0–100) de las preguntas con respuesta correcta.
    pub avg_correct_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ActivityResult {
    pub id: String,
    pub question_id: Option<String>,
    pub question_text: String,
    pub options: Vec<String>,
    pub correct_index: Option<i32>,
    pub counts: Vec<i32>,
    pub participants: i32,
    pub answered: i32,
    pub correct_pct: Option<f64>,
    #[ts(type = "number")]
    pub launched_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SessionDetail {
    pub summary: SessionSummary,
    pub activities: Vec<ActivityResult>,
    /// Respuestas por alumno (solo si el profesor activó guardarlas).
    pub student_answers: Vec<StudentAnswer>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StudentAnswer {
    pub activity_id: String,
    pub alias: String,
    pub option_index: i32,
}

// ---------- Inicio ----------

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HomeSummary {
    pub module_count: i32,
    pub class_count: i32,
    pub question_count: i32,
    pub draft_question_count: i32,
    pub resource_count: i32,
    pub missing_resource_count: i32,
    pub online_resource_count: i32,
    /// Guías de estudio con secciones guardadas (por ejemplo, el manual de conducción).
    pub guide_count: i32,
    pub next_class: Option<ClassSummary>,
    pub recent_classes: Vec<ClassSummary>,
    pub recent_sessions: Vec<SessionSummary>,
}

// ---------- Papelera ----------

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TrashItem {
    /// modules, classes, resources, questions, legal_sources, legal_articles
    pub entity: String,
    pub id: String,
    pub title: String,
    #[ts(type = "number")]
    pub deleted_at: i64,
}

// ---------- Ajustes ----------

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Settings {
    /// light, dark o system
    pub theme: String,
    pub preferred_monitor: Option<String>,
    /// Apodos de las pantallas, por identificador («Proyector del aula»).
    pub monitor_names: std::collections::BTreeMap<String, String>,
    /// Valores del año para calcular las multas en pesos (0 = sin indicar).
    pub fine_uvb_value: f64,
    pub fine_smldv_value: f64,
    pub fine_values_year: String,
    pub live_port: u16,
    /// Nombre del WiFi que se muestra a los alumnos (opcional).
    pub live_wifi_name: String,
    /// IP elegida a mano en "Opciones avanzadas" (si no, automática).
    pub live_ip_override: Option<String>,
    /// Guardar las respuestas por alumno (desactivado por defecto).
    pub save_student_answers: bool,
    pub first_run_done: bool,
    /// none, ollama o gemini
    pub ai_provider: String,
    pub ollama_url: String,
    pub ollama_model: String,
    pub gemini_model: String,
    /// Solo informa si hay una clave guardada; la clave nunca sale del almacén seguro.
    pub gemini_key_set: bool,
    /// El profesor aceptó el aviso de privacidad de la IA en línea.
    pub remote_ai_consent: bool,
    /// Buscar versiones nuevas al abrir la aplicación (si hay Internet).
    pub check_updates: bool,
    /// Versión que se acaba de instalar y sus novedades (se muestran una vez).
    pub whats_new_version: String,
    pub whats_new: String,
    /// Mostrar páginas web dentro de la aplicación (navegador de la clase). Si se
    /// apaga, los enlaces se abren fuera, como antes de que existiera.
    pub browser_enabled: bool,
    /// Tamaño de la letra de las páginas web (1.0 = normal; de 0.75 a 2.5).
    pub browser_zoom: f64,
    /// El profesor quitó de Inicio la lista «Para empezar».
    pub first_steps_hidden: bool,
    /// La carga inicial (el manual que viene con la aplicación) ya se hizo, o el profesor
    /// ya tenía ese manual. No se repite: si después lo borra, no vuelve solo.
    pub starter_done: bool,
    /// Ya se avisó que la carga inicial no se pudo hacer. Se sigue intentando al abrir la
    /// aplicación, pero sin repetir el aviso cada vez.
    pub starter_warned: bool,
}

/// Límites del tamaño de la letra de las páginas web.
pub const BROWSER_ZOOM_MIN: f64 = 0.75;
pub const BROWSER_ZOOM_MAX: f64 = 2.5;
/// Desde el fondo de un aula la letra normal de una página se ve pequeña.
pub const BROWSER_ZOOM_DEFAULT: f64 = 1.25;

/// Deja el tamaño de la letra dentro de sus límites (y con dos decimales).
pub fn clamp_browser_zoom(zoom: f64) -> f64 {
    if !zoom.is_finite() {
        return BROWSER_ZOOM_DEFAULT;
    }
    (zoom.clamp(BROWSER_ZOOM_MIN, BROWSER_ZOOM_MAX) * 100.0).round() / 100.0
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "light".into(),
            preferred_monitor: None,
            monitor_names: Default::default(),
            fine_uvb_value: 0.0,
            fine_smldv_value: 0.0,
            fine_values_year: String::new(),
            live_port: 47800,
            live_wifi_name: String::new(),
            live_ip_override: None,
            save_student_answers: false,
            first_run_done: false,
            ai_provider: "none".into(),
            ollama_url: "http://127.0.0.1:11434".into(),
            ollama_model: String::new(),
            gemini_model: String::new(),
            gemini_key_set: false,
            remote_ai_consent: false,
            check_updates: true,
            whats_new_version: String::new(),
            whats_new: String::new(),
            browser_enabled: true,
            browser_zoom: BROWSER_ZOOM_DEFAULT,
            first_steps_hidden: false,
            starter_done: false,
            starter_warned: false,
        }
    }
}
