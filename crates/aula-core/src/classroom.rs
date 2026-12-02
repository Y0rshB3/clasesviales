//! Estado de la clase en curso y construcción de las vistas.
//!
//! Regla de privacidad: [`AudienceView`] es lo ÚNICO que recibe la pantalla de
//! alumnos. Se construye solo en [`build_audience_view`] y sus tipos no tienen
//! campos para notas, respuesta correcta (antes de revelar), nombres de alumnos,
//! IA ni rutas de archivos. Los tests de este módulo lo verifican.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use std::collections::HashMap;

use crate::models::*;
use crate::slides::{PublicSlide, SlideDeck};
use crate::util::now_ms;

// ---------------------------------------------------------------------------
// Vista de la pantalla de alumnos (pública)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AudienceView {
    /// Aumenta cada vez que cambia lo que se ve.
    #[ts(type = "number")]
    pub revision: u64,
    pub stage: AudienceStage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AudiencePhase {
    /// Pregunta visible, se puede responder.
    Asking,
    /// Respuestas cerradas.
    Closed,
    /// Se muestran las barras (sin nombres).
    Results,
    /// Se muestra la respuesta correcta.
    Revealed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AudienceQuestion {
    pub text: String,
    pub kind: QuestionKind,
    pub options: Vec<String>,
    pub phase: AudiencePhase,
    /// Solo con preguntas con celular.
    pub live: bool,
    pub answered: Option<u32>,
    pub participants: Option<u32>,
    /// Reparto por opción: solo en `results` o `revealed`.
    pub counts: Option<Vec<u32>>,
    /// Solo en `revealed`.
    pub correct_index: Option<u32>,
    /// Solo en `revealed`.
    pub explanation: Option<String>,
    /// Solo en `revealed`: referencias normativas ("Art. 5 · Nombre de la fuente").
    pub references: Vec<String>,
    #[ts(type = "number | null")]
    pub ends_at_ms: Option<i64>,
    /// Dirección y código para unirse (si la actividad con celular está activa).
    pub join_url: Option<String>,
    pub join_pin: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
#[ts(export)]
pub enum AudienceStage {
    Standby {
        title: Option<String>,
        subtitle: Option<String>,
    },
    Pdf {
        resource_id: String,
        page: i32,
    },
    Image {
        resource_id: String,
    },
    Video {
        resource_id: String,
        playing: bool,
        position_s: f64,
        #[ts(type = "number")]
        at_ms: i64,
        volume: f64,
    },
    Link {
        title: String,
    },
    /// Video en línea (YouTube, Vimeo o un archivo en Internet), incrustado.
    OnlineVideo {
        title: String,
        provider: crate::online_video::VideoProvider,
        embed_url: String,
        thumbnail_url: Option<String>,
        playing: bool,
        position_s: f64,
        #[ts(type = "number")]
        at_ms: i64,
        volume: f64,
    },
    /// Diapositiva creada en Aula Digital (sin notas del profesor).
    Slide {
        index: i32,
        total: i32,
        slide: PublicSlide,
    },
    Question(AudienceQuestion),
    Article {
        source_name: String,
        /// «Artículo 12», «Sección 1.2.1»… (vacío para un término del glosario).
        label: String,
        number: String,
        title: String,
        text: String,
        pending_validation: bool,
        /// Resumen revisado por el profesor (los borradores de la IA no se proyectan).
        summary: Option<String>,
        /// Cómo se actualizó («Artículo modificado por el artículo 15 de la Ley … de 2016»).
        modifications: Vec<String>,
    },
    Countdown {
        #[ts(type = "number")]
        ends_at_ms: i64,
        message: String,
    },
    Join {
        url: String,
        pin: String,
        qr_svg: String,
        wifi_name: Option<String>,
        connected: u32,
    },
}

// ---------------------------------------------------------------------------
// Estado interno (privado)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum StageMode {
    /// Contenido del punto actual de la clase.
    Item,
    Countdown,
    Join,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VideoState {
    pub playing: bool,
    pub position_s: f64,
    #[ts(type = "number")]
    pub at_ms: i64,
    pub volume: f64,
}

impl VideoState {
    fn new() -> Self {
        VideoState { playing: false, position_s: 0.0, at_ms: now_ms(), volume: 1.0 }
    }
    /// Posición estimada ahora.
    pub fn current(&self, now: i64) -> f64 {
        if self.playing {
            self.position_s + ((now - self.at_ms).max(0) as f64) / 1000.0
        } else {
            self.position_s
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VideoStatus {
    pub position_s: f64,
    pub duration_s: Option<f64>,
    pub ended: bool,
    pub error: bool,
}

/// Un "punto" de la clase: un elemento de un bloque, o un bloque vacío (p. ej. la pausa).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Stop {
    pub block: u32,
    pub item: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct ActiveSession {
    pub session_id: Option<String>,
    pub class: ClassDetail,
    pub group_label: String,
    pub rehearsal: bool,
    pub started_at: i64,
    pub stop_index: usize,
    /// El contenido se está mostrando (al empezar, el proyector está en espera).
    pub showing: bool,
    pub page: i32,
    pub video: VideoState,
    /// Fase de la pregunta mostrada sin celulares.
    pub local_phase: AudiencePhase,
    pub block_started_at: Vec<Option<i64>>,
    /// Minutos ajustados en vivo (solo para esta clase dictada).
    pub minutes_override: Vec<Option<i32>>,
    /// Artículos de normativa citados por las preguntas de la clase.
    pub articles: Vec<LegalArticle>,
    /// Presentaciones propias usadas en la clase (por id de material).
    pub decks: HashMap<String, SlideDeck>,
}

#[derive(Debug, Clone)]
pub struct CountdownState {
    pub ends_at_ms: i64,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProjectorStatus {
    pub open: bool,
    pub monitor_id: Option<String>,
    pub monitor_name: Option<String>,
    /// El proyector se desconectó durante la clase.
    pub disconnected: bool,
}

#[derive(Debug)]
pub struct ClassroomState {
    pub session: Option<ActiveSession>,
    pub blank: bool,
    pub mode: StageMode,
    pub countdown: Option<CountdownState>,
    pub projector: ProjectorStatus,
    pub video_status: Option<VideoStatus>,
    pub audience_revision: u64,
    pub last_audience: Option<AudienceStage>,
}

impl Default for ClassroomState {
    fn default() -> Self {
        ClassroomState {
            session: None,
            blank: false,
            mode: StageMode::Item,
            countdown: None,
            projector: ProjectorStatus::default(),
            video_status: None,
            audience_revision: 0,
            last_audience: None,
        }
    }
}

pub fn stops(class: &ClassDetail) -> Vec<Stop> {
    let mut out = vec![];
    for (b, block) in class.blocks.iter().enumerate() {
        if block.items.is_empty() {
            out.push(Stop { block: b as u32, item: None });
        } else {
            for i in 0..block.items.len() {
                out.push(Stop { block: b as u32, item: Some(i as u32) });
            }
        }
    }
    out
}

impl ActiveSession {
    pub fn new(session_id: Option<String>, class: ClassDetail, group_label: String, rehearsal: bool) -> Self {
        let n = class.blocks.len();
        let mut s = ActiveSession {
            session_id,
            class,
            group_label,
            rehearsal,
            started_at: now_ms(),
            stop_index: 0,
            showing: false,
            page: 1,
            video: VideoState::new(),
            local_phase: AudiencePhase::Asking,
            block_started_at: vec![None; n],
            minutes_override: vec![None; n],
            articles: vec![],
            decks: HashMap::new(),
        };
        s.enter_stop(0, false);
        s
    }

    pub fn stops(&self) -> Vec<Stop> {
        stops(&self.class)
    }

    pub fn current_stop(&self) -> Option<Stop> {
        self.stops().get(self.stop_index).copied()
    }

    pub fn current_block(&self) -> Option<&Block> {
        self.current_stop().and_then(|s| self.class.blocks.get(s.block as usize))
    }

    pub fn current_item(&self) -> Option<&BlockItem> {
        let s = self.current_stop()?;
        self.class.blocks.get(s.block as usize)?.items.get(s.item? as usize)
    }

    pub fn current_question(&self) -> Option<&Question> {
        self.current_item().and_then(|i| i.question.as_ref())
    }

    /// Rango de páginas del PDF o de las diapositivas actuales (desde, hasta).
    pub fn page_range(&self) -> Option<(i32, i32)> {
        let item = self.current_item()?;
        let r = item.resource.as_ref().filter(|r| matches!(r.kind, ResourceKind::Pdf | ResourceKind::Slides))?;
        let from = item.page_from.unwrap_or(1).max(1);
        let total = match r.kind {
            ResourceKind::Slides => self.decks.get(&r.id).map(|d| d.slides.len() as i32).or(r.page_count),
            _ => r.page_count,
        };
        let last = total.unwrap_or(i32::MAX).max(1);
        let to = item.page_to.unwrap_or(last).min(last).max(from);
        Some((from, to))
    }

    /// Diapositiva propia que se está mostrando (si la hay).
    pub fn current_slide(&self) -> Option<(&SlideDeck, usize)> {
        let r = self.current_item()?.resource.as_ref().filter(|r| r.kind == ResourceKind::Slides)?;
        let deck = self.decks.get(&r.id)?;
        let i = (self.page.max(1) - 1) as usize;
        deck.slides.get(i).map(|_| (deck, i))
    }

    /// Entra en un punto. `from_end`: al retroceder a un PDF se abre en su última página.
    pub fn enter_stop(&mut self, index: usize, from_end: bool) {
        let count = self.stops().len();
        if count == 0 {
            return;
        }
        self.stop_index = index.min(count - 1);
        self.video = VideoState::new();
        // Un enlace de video con «?t=90» empieza en ese segundo.
        let start = self
            .current_item()
            .and_then(|i| i.resource.as_ref())
            .filter(|r| r.kind == ResourceKind::Link)
            .and_then(|r| r.url.as_deref())
            .and_then(crate::online_video::detect)
            .map(|v| v.start_s)
            .unwrap_or(0.0);
        self.video.position_s = start;
        self.local_phase = AudiencePhase::Asking;
        self.page = match self.page_range() {
            Some((_, to)) if from_end && to != i32::MAX => to,
            Some((from, _)) => from,
            None => 1,
        };
        if self.showing {
            self.mark_block_started();
        }
    }

    pub fn mark_block_started(&mut self) {
        if let Some(s) = self.current_stop() {
            let b = s.block as usize;
            if let Some(slot) = self.block_started_at.get_mut(b) {
                if slot.is_none() {
                    *slot = Some(now_ms());
                }
            }
        }
    }

    /// Avanza una página o un punto. Devuelve `false` si ya estaba al final.
    pub fn next(&mut self) -> bool {
        if let Some((_, to)) = self.page_range() {
            if self.page < to {
                self.page += 1;
                return true;
            }
        }
        if self.stop_index + 1 < self.stops().len() {
            self.enter_stop(self.stop_index + 1, false);
            true
        } else {
            false
        }
    }

    pub fn prev(&mut self) -> bool {
        if let Some((from, _)) = self.page_range() {
            if self.page > from {
                self.page -= 1;
                return true;
            }
        }
        if self.stop_index > 0 {
            self.enter_stop(self.stop_index - 1, true);
            true
        } else {
            false
        }
    }

    pub fn planned_minutes(&self, block: usize) -> i32 {
        self.minutes_override
            .get(block)
            .copied()
            .flatten()
            .unwrap_or_else(|| self.class.blocks.get(block).map(|b| b.planned_minutes).unwrap_or(0))
    }
}

// ---------------------------------------------------------------------------
// Construcción de la vista pública
// ---------------------------------------------------------------------------

/// Datos de la actividad con celular que la vista pública puede usar.
#[derive(Debug, Clone)]
pub struct LivePublic {
    pub url: String,
    pub pin: String,
    pub qr_svg: String,
    pub wifi_name: Option<String>,
    pub connected: u32,
    /// Actividad sobre la pregunta actual (si la hay).
    pub activity: Option<LiveActivityPublic>,
}

#[derive(Debug, Clone)]
pub struct LiveActivityPublic {
    pub question_id: String,
    pub phase: AudiencePhase,
    pub counts: Vec<u32>,
    pub answered: u32,
    pub participants: u32,
    pub ends_at_ms: Option<i64>,
}

pub fn build_audience_stage(state: &ClassroomState, live: Option<&LivePublic>) -> AudienceStage {
    let neutral = AudienceStage::Standby { title: None, subtitle: None };
    if state.blank {
        return neutral;
    }
    match state.mode {
        StageMode::Countdown => {
            if let Some(c) = &state.countdown {
                return AudienceStage::Countdown { ends_at_ms: c.ends_at_ms, message: c.message.clone() };
            }
        }
        StageMode::Join => {
            if let Some(l) = live {
                return AudienceStage::Join {
                    url: l.url.clone(),
                    pin: l.pin.clone(),
                    qr_svg: l.qr_svg.clone(),
                    wifi_name: l.wifi_name.clone(),
                    connected: l.connected,
                };
            }
        }
        StageMode::Item => {}
    }
    let Some(s) = &state.session else {
        // Sin clase (por ejemplo, «Probar aquí» en Ajustes): dice qué pantalla es.
        if state.projector.open {
            return AudienceStage::Standby { title: Some("Pantalla de alumnos".into()), subtitle: state.projector.monitor_name.clone() };
        }
        return neutral;
    };
    if !s.showing {
        let subtitle = if s.group_label.is_empty() { None } else { Some(s.group_label.clone()) };
        return AudienceStage::Standby { title: Some(s.class.title.clone()), subtitle };
    }
    let Some(stop) = s.current_stop() else {
        return neutral;
    };
    let block = &s.class.blocks[stop.block as usize];
    let Some(item) = stop.item.and_then(|i| block.items.get(i as usize)) else {
        // Bloque sin contenido: título del bloque (o cuenta regresiva si es una pausa).
        return AudienceStage::Standby { title: Some(block.title.clone()), subtitle: None };
    };
    if let Some(r) = &item.resource {
        return match r.kind {
            ResourceKind::Pdf => AudienceStage::Pdf { resource_id: r.id.clone(), page: s.page },
            ResourceKind::Image => AudienceStage::Image { resource_id: r.id.clone() },
            ResourceKind::Video => AudienceStage::Video {
                resource_id: r.id.clone(),
                playing: s.video.playing,
                position_s: s.video.position_s,
                at_ms: s.video.at_ms,
                volume: s.video.volume,
            },
            ResourceKind::Link => match r.url.as_deref().and_then(crate::online_video::detect) {
                Some(v) => AudienceStage::OnlineVideo {
                    title: r.title.clone(),
                    provider: v.provider,
                    embed_url: v.embed_url,
                    thumbnail_url: v.thumbnail_url,
                    playing: s.video.playing,
                    position_s: s.video.position_s,
                    at_ms: s.video.at_ms,
                    volume: s.video.volume,
                },
                None => AudienceStage::Link { title: r.title.clone() },
            },
            ResourceKind::Slides => match s.current_slide() {
                Some((deck, i)) => AudienceStage::Slide {
                    index: i as i32 + 1,
                    total: deck.slides.len() as i32,
                    slide: PublicSlide::from(&deck.slides[i], deck.theme),
                },
                None => AudienceStage::Standby { title: Some(r.title.clone()), subtitle: None },
            },
        };
    }
    if let Some(a) = &item.article {
        return AudienceStage::Article {
            source_name: a.source_name.clone(),
            label: a.label(),
            number: a.number.clone(),
            title: a.title.clone(),
            text: a.text.clone(),
            pending_validation: a.validation_status == ValidationStatus::Pending,
            summary: (a.summary_status == SummaryStatus::Approved && !a.summary.is_empty()).then(|| a.summary.clone()),
            modifications: a.modifications.lines().map(String::from).filter(|l| !l.trim().is_empty()).collect(),
        };
    }
    if let Some(q) = &item.question {
        return AudienceStage::Question(public_question(q, s.local_phase, live, &s.articles));
    }
    neutral
}

/// Convierte una pregunta en su versión pública según la fase.
pub fn public_question(
    q: &Question,
    local_phase: AudiencePhase,
    live: Option<&LivePublic>,
    articles: &[LegalArticle],
) -> AudienceQuestion {
    let activity = live.and_then(|l| l.activity.as_ref()).filter(|a| a.question_id == q.id);
    let phase = activity.map(|a| a.phase).unwrap_or(local_phase);
    let revealed = phase == AudiencePhase::Revealed;
    let show_counts = matches!(phase, AudiencePhase::Results | AudiencePhase::Revealed);
    let references = if revealed {
        q.article_ids
            .iter()
            .filter_map(|id| articles.iter().find(|a| &a.id == id))
            .map(|a| {
                let num = match a.source_kind {
                    _ if a.number.is_empty() => a.title.clone(),
                    SourceKind::Law => format!("Art. {}", a.number),
                    SourceKind::Guide => a.label(),
                };
                format!("{num} · {}", a.source_name)
            })
            .collect()
    } else {
        vec![]
    };
    AudienceQuestion {
        text: q.text.clone(),
        kind: q.kind,
        options: q.options.iter().map(|o| o.text.clone()).collect(),
        phase,
        live: activity.is_some(),
        answered: activity.map(|a| a.answered),
        participants: activity.map(|a| a.participants),
        counts: if show_counts { activity.map(|a| a.counts.clone()) } else { None },
        correct_index: if revealed { q.correct_index().map(|c| c as u32) } else { None },
        explanation: if revealed && !q.explanation.is_empty() { Some(q.explanation.clone()) } else { None },
        references,
        ends_at_ms: activity.and_then(|a| a.ends_at_ms),
        join_url: live.filter(|_| activity.is_some()).map(|l| l.url.clone()),
        join_pin: live.filter(|_| activity.is_some()).map(|l| l.pin.clone()),
    }
}

// ---------------------------------------------------------------------------
// Vista privada (Mi pantalla)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SessionView {
    pub session_id: Option<String>,
    pub class: ClassDetail,
    pub group_label: String,
    pub rehearsal: bool,
    #[ts(type = "number")]
    pub started_at: i64,
    pub stops: Vec<Stop>,
    pub stop_index: u32,
    pub showing: bool,
    pub page: i32,
    pub page_from: Option<i32>,
    pub page_to: Option<i32>,
    pub video: VideoState,
    pub local_phase: AudiencePhase,
    #[ts(type = "Array<number | null>")]
    pub block_started_at: Vec<Option<i64>>,
    /// Minutos planificados vigentes (con ajustes en vivo).
    pub planned_minutes: Vec<i32>,
    pub mode: StageMode,
    /// Notas privadas de la diapositiva actual (solo Mi pantalla).
    pub slide_notes: Option<String>,
}

pub fn build_session_view(state: &ClassroomState) -> Option<SessionView> {
    let s = state.session.as_ref()?;
    let range = s.page_range();
    Some(SessionView {
        session_id: s.session_id.clone(),
        class: s.class.clone(),
        group_label: s.group_label.clone(),
        rehearsal: s.rehearsal,
        started_at: s.started_at,
        stops: s.stops(),
        stop_index: s.stop_index as u32,
        showing: s.showing,
        page: s.page,
        page_from: range.map(|r| r.0),
        page_to: range.map(|r| r.1).filter(|t| *t != i32::MAX),
        video: s.video.clone(),
        local_phase: s.local_phase,
        block_started_at: s.block_started_at.clone(),
        planned_minutes: (0..s.class.blocks.len()).map(|b| s.planned_minutes(b)).collect(),
        mode: state.mode,
        slide_notes: s.current_slide().map(|(d, i)| d.slides[i].notes.clone()).filter(|n| !n.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(correct: usize) -> Question {
        Question {
            id: "q1".into(),
            kind: QuestionKind::Single,
            text: "¿Qué forma tiene la señal de pare?".into(),
            explanation: "EXPLICACION_SECRETA".into(),
            category: String::new(),
            difficulty: String::new(),
            source_note: String::new(),
            status: QuestionStatus::Approved,
            origin: "manual".into(),
            options: (0..4)
                .map(|i| QuestionOption { id: format!("o{i}"), text: format!("Opción {i}"), is_correct: i == correct })
                .collect(),
            article_ids: vec![],
            updated_at: 0,
        }
    }

    fn class_with(items: Vec<BlockItem>, notes: &str) -> ClassDetail {
        ClassDetail {
            id: "c".into(),
            module_id: None,
            module_name: None,
            title: "Clase".into(),
            target_minutes: 90,
            is_template: false,
            notes: format!("NOTA_CLASE {notes}"),
            updated_at: 0,
            blocks: vec![
                Block {
                    id: "b1".into(),
                    title: "Parte 1".into(),
                    kind: BlockKind::Content,
                    planned_minutes: 30,
                    notes: format!("NOTA_BLOQUE {notes}"),
                    position: 0,
                    items,
                },
                Block {
                    id: "b2".into(),
                    title: "Pausa".into(),
                    kind: BlockKind::Break,
                    planned_minutes: 5,
                    notes: String::new(),
                    position: 1,
                    items: vec![],
                },
            ],
        }
    }

    fn q_item(q: Question) -> BlockItem {
        BlockItem {
            id: "i1".into(),
            item_type: ItemType::Question,
            position: 0,
            page_from: None,
            page_to: None,
            resource: None,
            question: Some(q),
            article: None,
        }
    }

    fn pdf_item(pages: i32) -> BlockItem {
        BlockItem {
            id: "i0".into(),
            item_type: ItemType::Resource,
            position: 0,
            page_from: Some(2),
            page_to: None,
            resource: Some(Resource {
                id: "r1".into(),
                kind: ResourceKind::Pdf,
                title: "Diapositivas".into(),
                original_name: Some("C:\\Users\\Profe\\Escritorio\\secreto.pdf".into()),
                size_bytes: Some(1),
                page_count: Some(pages),
                duration_s: None,
                url: None,
                status: ResourceStatus::Ok,
                module_id: None,
                imported_at: 0,
                usage_count: 1,
                tags: vec![],
                editable_texts: false,
            }),
            question: None,
            article: None,
        }
    }

    fn state_with(class: ClassDetail) -> ClassroomState {
        ClassroomState { session: Some(ActiveSession::new(None, class, "Grupo A".into(), false)), ..Default::default() }
    }

    fn json(stage: &AudienceStage) -> String {
        serde_json::to_string(stage).unwrap()
    }

    #[test]
    fn starts_in_standby_without_revealing_content() {
        let st = state_with(class_with(vec![q_item(question(2))], "x"));
        match build_audience_stage(&st, None) {
            AudienceStage::Standby { title, .. } => assert_eq!(title.as_deref(), Some("Clase")),
            other => panic!("debe empezar en espera, fue {other:?}"),
        }
    }

    #[test]
    fn correct_answer_never_leaks_before_reveal() {
        for correct in 0..4 {
            let mut st = state_with(class_with(vec![q_item(question(correct))], "x"));
            st.session.as_mut().unwrap().showing = true;
            for phase in [AudiencePhase::Asking, AudiencePhase::Closed, AudiencePhase::Results] {
                st.session.as_mut().unwrap().local_phase = phase;
                let stage = build_audience_stage(&st, None);
                let s = json(&stage);
                assert!(!s.contains("EXPLICACION_SECRETA"), "{s}");
                assert!(s.contains("\"correctIndex\":null"), "{s}");
                assert!(!s.contains("isCorrect"), "{s}");
            }
            st.session.as_mut().unwrap().local_phase = AudiencePhase::Revealed;
            let s = json(&build_audience_stage(&st, None));
            assert!(s.contains(&format!("\"correctIndex\":{correct}")));
            assert!(s.contains("EXPLICACION_SECRETA"));
        }
    }

    #[test]
    fn notes_and_file_paths_never_reach_audience() {
        let mut st = state_with(class_with(vec![pdf_item(10), q_item(question(1))], "PRIVADA"));
        st.session.as_mut().unwrap().showing = true;
        loop {
            for phase in [AudiencePhase::Asking, AudiencePhase::Revealed] {
                st.session.as_mut().unwrap().local_phase = phase;
                let s = json(&build_audience_stage(&st, None));
                assert!(!s.contains("PRIVADA"), "{s}");
                assert!(!s.contains("NOTA_"), "{s}");
                assert!(!s.contains("secreto.pdf"), "{s}");
                assert!(!s.contains("Escritorio"), "{s}");
            }
            if !st.session.as_mut().unwrap().next() {
                break;
            }
        }
    }

    #[test]
    fn slides_project_without_notes_and_navigate() {
        use crate::slides::*;
        let mut deck = SlideDeck { theme: SlideTheme::Blue, slides: vec![] };
        for i in 0..3 {
            let mut s = new_slide(SlideLayout::Bullets, &format!("Diapositiva {i}"));
            s.notes = format!("NOTA_DIAPO_{i}");
            deck.slides.push(s);
        }
        let mut item = pdf_item(0);
        let r = item.resource.as_mut().unwrap();
        r.kind = ResourceKind::Slides;
        r.page_count = Some(3);
        item.page_from = None;
        let mut st = state_with(class_with(vec![item], "x"));
        {
            let s = st.session.as_mut().unwrap();
            s.decks.insert("r1".into(), deck);
            s.showing = true;
        }
        for expected in 1..=3 {
            let stage = build_audience_stage(&st, None);
            let AudienceStage::Slide { index, total, slide } = &stage else { panic!("{stage:?}") };
            assert_eq!((*index, *total), (expected, 3));
            assert_eq!(slide.title, format!("Diapositiva {}", expected - 1));
            assert!(!json(&stage).contains("NOTA_DIAPO"), "las notas no van al proyector");
            let view = build_session_view(&st).unwrap();
            assert_eq!(view.slide_notes.as_deref(), Some(format!("NOTA_DIAPO_{}", expected - 1).as_str()));
            st.session.as_mut().unwrap().next();
        }
        // Tras la última diapositiva pasa al bloque siguiente (pausa).
        assert_eq!(st.session.as_ref().unwrap().current_stop(), Some(Stop { block: 1, item: None }));
    }

    #[test]
    fn blank_hides_everything() {
        let mut st = state_with(class_with(vec![q_item(question(0))], "x"));
        st.session.as_mut().unwrap().showing = true;
        st.session.as_mut().unwrap().local_phase = AudiencePhase::Revealed;
        st.blank = true;
        assert_eq!(build_audience_stage(&st, None), AudienceStage::Standby { title: None, subtitle: None });
    }

    #[test]
    fn live_counts_only_in_results_phase() {
        let q = question(1);
        let mut st = state_with(class_with(vec![q_item(q.clone())], "x"));
        st.session.as_mut().unwrap().showing = true;
        let mut live = LivePublic {
            url: "http://192.168.1.20:47800".into(),
            pin: "1234".into(),
            qr_svg: "<svg/>".into(),
            wifi_name: None,
            connected: 3,
            activity: Some(LiveActivityPublic {
                question_id: q.id.clone(),
                phase: AudiencePhase::Asking,
                counts: vec![1, 2, 0, 0],
                answered: 3,
                participants: 3,
                ends_at_ms: None,
            }),
        };
        let AudienceStage::Question(aq) = build_audience_stage(&st, Some(&live)) else { panic!() };
        assert_eq!(aq.answered, Some(3));
        assert!(aq.counts.is_none(), "mientras se responde no se muestran barras");
        live.activity.as_mut().unwrap().phase = AudiencePhase::Results;
        let AudienceStage::Question(aq) = build_audience_stage(&st, Some(&live)) else { panic!() };
        assert_eq!(aq.counts, Some(vec![1, 2, 0, 0]));
        assert_eq!(aq.correct_index, None);
    }

    #[test]
    fn navigation_respects_page_range_and_empty_blocks() {
        let mut s = ActiveSession::new(None, class_with(vec![pdf_item(4)], "x"), String::new(), false);
        assert_eq!(s.page, 2, "empieza en la página 'desde'");
        assert!(s.next());
        assert_eq!(s.page, 3);
        assert!(s.next());
        assert_eq!(s.page, 4);
        assert!(s.next(), "pasa al bloque de pausa");
        assert_eq!(s.current_stop(), Some(Stop { block: 1, item: None }));
        assert!(!s.next(), "final de la clase");
        assert!(s.prev());
        assert_eq!(s.page, 4, "al volver, abre la última página");
    }
}
