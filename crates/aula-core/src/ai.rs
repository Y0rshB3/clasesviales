//! Asistente de IA opcional.
//!
//! - Proveedores intercambiables: Ollama (local) y Gemini (en línea, opcional).
//! - La aplicación funciona igual sin proveedor.
//! - Las salidas se validan; las preguntas quedan como BORRADOR para revisión humana.
//! - Nunca se registran prompts ni claves. El historial guarda solo acción, proveedor y cantidad.

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use ts_rs::TS;

use crate::core::Core;
use crate::error::{AppError, AppResult};
use crate::models::{LegalArticle, Settings, SourceKind};

pub const GEMINI_SECRET: &str = "gemini_api_key";
const GEMINI_BASE: &str = "https://generativelanguage.googleapis.com/v1beta";

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AiStatus {
    /// none, ollama o gemini
    pub provider: String,
    pub available: bool,
    /// Explicación para el profesor.
    pub message: String,
    pub models: Vec<String>,
    pub model: String,
    /// Los datos salen del equipo (Gemini).
    pub remote: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AiRequest {
    /// questions, class_plan, slides, improve_slide, explain_article, summarize_article, improve_text, examples, objectives
    pub action: String,
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub count: Option<u32>,
    #[serde(default)]
    pub difficulty: String,
    #[serde(default)]
    pub option_count: Option<u32>,
    #[serde(default)]
    pub minutes: Option<u32>,
    /// Artículos de la biblioteca que se envían como referencia.
    #[serde(default)]
    pub article_ids: Vec<String>,
    /// Texto elegido por el profesor (p. ej., extraído de un PDF).
    #[serde(default)]
    pub text: String,
    /// Identificador para poder cancelar.
    pub job_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DraftQuestion {
    pub question: String,
    pub options: Vec<String>,
    pub correct_option_index: u32,
    pub explanation: String,
    /// Solo ids de artículos que el profesor envió (los inventados se descartan).
    pub article_ids: Vec<String>,
    pub needs_legal_review: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlanBlock {
    pub title: String,
    pub kind: crate::models::BlockKind,
    pub minutes: u32,
    pub ideas: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AiResult {
    pub action: String,
    pub provider: String,
    pub model: String,
    pub questions: Vec<DraftQuestion>,
    pub plan: Vec<PlanBlock>,
    pub items: Vec<String>,
    pub text: String,
    /// Borrador de diapositivas (acción `slides`).
    pub slides: Vec<crate::slides::Slide>,
    /// Textos mejorados de un PowerPoint, por cuadro (acción `improve_texts`).
    pub texts: Vec<AiText>,
    /// Avisos para el profesor (p. ej., "se descartaron 2 preguntas mal formadas").
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AiText {
    pub id: String,
    pub text: String,
}

/// Textos de la IA para los mismos cuadros que se enviaron, sin cuadros inventados
/// ni textos mucho más largos (deben caber en el diseño).
pub fn validate_texts(v: &Value, sent: &[AiText]) -> Vec<AiText> {
    v["texts"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|t| {
            let id = t["id"].as_str()?.to_string();
            let original = sent.iter().find(|s| s.id == id)?;
            let max = (original.text.chars().count() * 2).max(original.text.chars().count() + 60);
            let text = crate::util::clean_text(t["text"].as_str()?, max);
            (!text.is_empty()).then_some(AiText { id, text })
        })
        .collect()
}

const SYSTEM: &str = "Eres un asistente para un profesor de clases teóricas de conducción. \
Respondes siempre en español claro y SOLO con JSON válido en el formato pedido. \
No inventes leyes, normas, artículos ni números de artículo. Si no se te entrega el texto de un artículo, \
no cites ninguno. Tus propuestas son borradores que el profesor revisará.";

// ---------------------------------------------------------------------------
// Estado del proveedor
// ---------------------------------------------------------------------------

fn client(timeout: Duration) -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(timeout)
        .connect_timeout(Duration::from_secs(5))
        .build()
        .map_err(|_| AppError::user("No se pudo preparar la conexión con la IA."))
}

/// Ollama siempre está en este mismo equipo: se ignora cualquier proxy del sistema
/// (en un colegio con proxy, la IA local seguiría funcionando).
fn local_client(timeout: Duration) -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(timeout)
        .connect_timeout(Duration::from_secs(5))
        .no_proxy()
        .build()
        .map_err(|_| AppError::user("No se pudo preparar la conexión con la IA local."))
}

pub async fn status(core: &Core) -> AiStatus {
    let s = match core.settings() {
        Ok(s) => s,
        Err(_) => Settings::default(),
    };
    let mut st = AiStatus {
        provider: s.ai_provider.clone(),
        available: false,
        message: String::new(),
        models: vec![],
        model: String::new(),
        remote: s.ai_provider == "gemini",
    };
    match s.ai_provider.as_str() {
        "ollama" => {
            st.model = s.ollama_model.clone();
            match ollama_models(&s.ollama_url).await {
                Ok(models) if models.is_empty() => {
                    st.message = "Ollama está funcionando, pero no tiene modelos instalados. Instale uno desde Ollama (Aula Digital no descarga modelos por su cuenta).".into();
                }
                Ok(models) => {
                    st.available = !s.ollama_model.is_empty() && models.contains(&s.ollama_model);
                    st.message = if st.available {
                        format!("IA local lista (modelo {}). Los datos no salen de este equipo.", s.ollama_model)
                    } else {
                        "Elija uno de los modelos instalados.".into()
                    };
                    st.models = models;
                }
                Err(_) => {
                    st.message = "No se encontró Ollama en este equipo. Instálelo desde ollama.com o elija «Sin IA». El resto de la aplicación funciona igual.".into();
                }
            }
        }
        "gemini" => {
            st.model = s.gemini_model.clone();
            let Some(key) = core.secrets.get(GEMINI_SECRET) else {
                st.message = "Falta la clave de Gemini. Siga los pasos de «Cómo conseguir su clave gratis», aquí arriba.".into();
                return st;
            };
            match gemini_models(&key).await {
                Ok(models) => {
                    st.available = !s.gemini_model.is_empty() && models.contains(&s.gemini_model) && s.remote_ai_consent;
                    st.message = if !s.remote_ai_consent {
                        "Lea y acepte el aviso de privacidad para usar la IA en línea.".into()
                    } else if st.available {
                        format!("IA en línea lista (modelo {}). Los textos que envíe salen de este equipo.", s.gemini_model)
                    } else {
                        "Elija un modelo de la lista.".into()
                    };
                    st.models = models;
                }
                Err(e) => st.message = e.to_string(),
            }
        }
        _ => {
            st.message = "Sin IA. Toda la aplicación funciona igual; solo el asistente está desactivado.".into();
        }
    }
    st
}

pub async fn ollama_models(base: &str) -> AppResult<Vec<String>> {
    let url = format!("{}/api/tags", base.trim_end_matches('/'));
    let v: Value = local_client(Duration::from_secs(5))?
        .get(url)
        .send()
        .await
        .map_err(|e| {
            eprintln!("[aula-core] Ollama no responde: {e}");
            AppError::user("No se pudo conectar con Ollama.")
        })?
        .json()
        .await
        .map_err(|_| AppError::user("Ollama respondió algo inesperado."))?;
    Ok(v["models"]
        .as_array()
        .map(|a| a.iter().filter_map(|m| m["name"].as_str().map(String::from)).collect())
        .unwrap_or_default())
}

async fn gemini_models(key: &str) -> AppResult<Vec<String>> {
    let resp = client(Duration::from_secs(10))?
        .get(format!("{GEMINI_BASE}/models?pageSize=200"))
        .header("x-goog-api-key", key)
        .send()
        .await
        .map_err(|_| AppError::user("No hay conexión con Gemini. Compruebe Internet; el resto de la aplicación funciona sin conexión."))?;
    let status = resp.status();
    if status.as_u16() == 400 || status.as_u16() == 401 || status.as_u16() == 403 {
        return Err(AppError::user("Gemini rechazó la clave. Revise que esté bien copiada."));
    }
    if !status.is_success() {
        return Err(AppError::user("Gemini no está disponible ahora mismo. Inténtelo más tarde."));
    }
    let v: Value = resp.json().await.map_err(|_| AppError::user("Gemini respondió algo inesperado."))?;
    Ok(v["models"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|m| {
                    m["supportedGenerationMethods"]
                        .as_array()
                        .map(|g| g.iter().any(|x| x == "generateContent"))
                        .unwrap_or(false)
                })
                .filter_map(|m| m["name"].as_str().map(|n| n.trim_start_matches("models/").to_string()))
                .collect()
        })
        .unwrap_or_default())
}

// ---------------------------------------------------------------------------
// Generación
// ---------------------------------------------------------------------------

async fn complete_json(core: &Core, s: &Settings, user: &str, schema: &Value) -> AppResult<(Value, String)> {
    match s.ai_provider.as_str() {
        "ollama" => {
            if s.ollama_model.is_empty() {
                return Err(AppError::user("Elija un modelo de Ollama en Ajustes → Asistente IA."));
            }
            let body = json!({
                "model": s.ollama_model,
                "stream": false,
                "format": schema,
                "options": { "temperature": 0.4 },
                "messages": [
                    { "role": "system", "content": SYSTEM },
                    { "role": "user", "content": user }
                ]
            });
            let resp = local_client(Duration::from_secs(300))?
                .post(format!("{}/api/chat", s.ollama_url.trim_end_matches('/')))
                .json(&body)
                .send()
                .await
                .map_err(|e| {
                    if e.is_timeout() {
                        AppError::user("La IA local tardó demasiado. Pruebe con menos preguntas o con un modelo más pequeño.")
                    } else {
                        AppError::user("No se pudo conectar con Ollama. Compruebe que está abierto.")
                    }
                })?;
            if !resp.status().is_success() {
                return Err(AppError::user("Ollama no pudo responder. Compruebe que el modelo elegido está instalado."));
            }
            let v: Value = resp.json().await.map_err(|_| AppError::user("Ollama respondió algo inesperado."))?;
            let content = v["message"]["content"].as_str().unwrap_or_default();
            Ok((parse_json_loose(content)?, s.ollama_model.clone()))
        }
        "gemini" => {
            if !s.remote_ai_consent {
                return Err(AppError::user("Para usar la IA en línea, acepte primero el aviso de privacidad en Ajustes."));
            }
            if s.gemini_model.is_empty() {
                return Err(AppError::user("Elija un modelo de Gemini en Ajustes → Asistente IA."));
            }
            let key = core
                .secrets
                .get(GEMINI_SECRET)
                .ok_or_else(|| AppError::user("Falta la clave de Gemini. En Ajustes → Asistente IA están los pasos para conseguirla gratis."))?;
            let body = json!({
                "systemInstruction": { "parts": [{ "text": SYSTEM }] },
                "contents": [{ "role": "user", "parts": [{ "text": user }] }],
                "generationConfig": { "responseMimeType": "application/json", "temperature": 0.4 }
            });
            let resp = client(Duration::from_secs(90))?
                .post(format!("{GEMINI_BASE}/models/{}:generateContent", s.gemini_model))
                .header("x-goog-api-key", key)
                .json(&body)
                .send()
                .await
                .map_err(|_| AppError::user("No hay conexión con Gemini. El resto de la aplicación funciona sin conexión."))?;
            match resp.status().as_u16() {
                200 => {}
                429 => return Err(AppError::user("Se agotó la cuota de Gemini por ahora. Inténtelo más tarde o use la IA local.")),
                400 | 401 | 403 => return Err(AppError::user("Gemini rechazó la solicitud. Revise la clave y el modelo.")),
                _ => return Err(AppError::user("Gemini no está disponible ahora mismo.")),
            }
            let v: Value = resp.json().await.map_err(|_| AppError::user("Gemini respondió algo inesperado."))?;
            let text = v["candidates"][0]["content"]["parts"][0]["text"].as_str().unwrap_or_default();
            Ok((parse_json_loose(text)?, s.gemini_model.clone()))
        }
        _ => Err(AppError::user("El asistente de IA está desactivado. Puede activarlo en Ajustes.")),
    }
}

/// Acepta JSON rodeado de texto o de ```json ... ```.
pub fn parse_json_loose(s: &str) -> AppResult<Value> {
    let t = s.trim();
    if let Ok(v) = serde_json::from_str(t) {
        return Ok(v);
    }
    let start = t.find('{');
    let end = t.rfind('}');
    if let (Some(a), Some(b)) = (start, end) {
        if let Ok(v) = serde_json::from_str(&t[a..=b]) {
            return Ok(v);
        }
    }
    Err(AppError::user("La IA no devolvió un resultado válido."))
}

fn articles_context(articles: &[LegalArticle]) -> String {
    if articles.is_empty() {
        return "No se entregan artículos de referencia: no cites ningún artículo ni ley (sourceReferences vacío).".into();
    }
    let mut out = String::from("Artículos de referencia (usa SOLO estos y cita su id exacto en sourceReferences):\n");
    // Una sección de una guía puede ser larga: con pocos artículos se envía más texto de cada uno.
    let per_article = (9000 / articles.len()).max(3000);
    for a in articles {
        let label = match a.source_kind {
            SourceKind::Law if !a.number.is_empty() => format!("Art. {}", a.number),
            _ => a.label(),
        };
        let kind = if a.source_kind == SourceKind::Guide { " (guía de estudio, no es la ley)" } else { "" };
        out.push_str(&format!(
            "- id: {} | {}{kind} {} | {}\n  Texto: {}\n",
            a.id,
            a.source_name,
            label,
            a.title,
            a.text.chars().take(per_article).collect::<String>()
        ));
    }
    out
}

/// Valida las preguntas devueltas. Descarta las mal formadas.
pub fn validate_questions(v: &Value, allowed_articles: &[String], option_count: usize) -> (Vec<DraftQuestion>, usize) {
    let mut out = vec![];
    let mut discarded = 0;
    for q in v["questions"].as_array().cloned().unwrap_or_default() {
        let text = q["question"].as_str().unwrap_or("").trim().to_string();
        let options: Vec<String> = q["options"]
            .as_array()
            .map(|a| a.iter().filter_map(|o| o.as_str()).map(|o| o.trim().to_string()).filter(|o| !o.is_empty()).collect())
            .unwrap_or_default();
        let idx = q["correctOptionIndex"].as_u64().map(|i| i as usize);
        let distinct = {
            let mut d = options.iter().map(|o| o.to_lowercase()).collect::<Vec<_>>();
            d.sort();
            d.dedup();
            d.len() == options.len()
        };
        let ok = !text.is_empty()
            && (2..=6).contains(&options.len())
            && (option_count == 0 || options.len() == option_count)
            && distinct
            && idx.map(|i| i < options.len()).unwrap_or(false);
        if !ok {
            discarded += 1;
            continue;
        }
        let article_ids: Vec<String> = q["sourceReferences"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|r| r["sourceId"].as_str())
                    .filter(|id| allowed_articles.iter().any(|x| x == id))
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default();
        out.push(DraftQuestion {
            question: text.chars().take(1000).collect(),
            options: options.into_iter().map(|o| o.chars().take(400).collect()).collect(),
            correct_option_index: idx.unwrap() as u32,
            explanation: q["explanation"].as_str().unwrap_or("").trim().chars().take(4000).collect(),
            article_ids,
            // Toda pregunta generada requiere revisión del profesor.
            needs_legal_review: true,
        });
    }
    (out, discarded)
}

/// Convierte la respuesta de la IA en diapositivas válidas (descarta las vacías).
pub fn validate_slides(v: &Value) -> Vec<crate::slides::Slide> {
    use crate::slides::{new_slide, SlideLayout};
    let txt = |x: &Value, max: usize| -> String {
        let s = match x {
            Value::String(s) => s.clone(),
            Value::Array(a) => a.iter().filter_map(|i| i.as_str()).collect::<Vec<_>>().join("\n"),
            _ => String::new(),
        };
        crate::util::clean_text(&s, max)
    };
    v["slides"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .take(crate::slides::MAX_SLIDES)
        .filter_map(|s| {
            let layout = match s["layout"].as_str().unwrap_or("bullets") {
                "title" => SlideLayout::Title,
                "big_text" => SlideLayout::BigText,
                "compare" => SlideLayout::Compare,
                // La IA no elige imágenes: imagen+texto se convierte en viñetas.
                _ => SlideLayout::Bullets,
            };
            let mut slide = new_slide(layout, &txt(&s["title"], 200));
            slide.body = txt(&s["body"], 2000);
            slide.left_title = txt(&s["leftTitle"], 120);
            slide.left = txt(&s["left"], 1500);
            slide.right_title = txt(&s["rightTitle"], 120);
            slide.right = txt(&s["right"], 1500);
            slide.notes = txt(&s["notes"], 4000);
            (!slide.title.is_empty() || !slide.body.is_empty()).then_some(slide)
        })
        .collect()
}

fn questions_schema(option_count: usize) -> Value {
    json!({
        "type": "object",
        "properties": {
            "questions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "question": { "type": "string" },
                        "options": { "type": "array", "items": { "type": "string" }, "minItems": option_count, "maxItems": option_count },
                        "correctOptionIndex": { "type": "integer" },
                        "explanation": { "type": "string" },
                        "sourceReferences": { "type": "array", "items": { "type": "object", "properties": { "sourceId": { "type": "string" }, "article": { "type": "string" } } } },
                        "needsLegalReview": { "type": "boolean" }
                    },
                    "required": ["question", "options", "correctOptionIndex", "explanation"]
                }
            }
        },
        "required": ["questions"]
    })
}

fn kind_from_str(s: &str) -> crate::models::BlockKind {
    use crate::models::BlockKind::*;
    match s {
        "intro" | "repaso" | "bienvenida" => Intro,
        "video" => Video,
        "break" | "pausa" => Break,
        "quiz" | "preguntas" => Quiz,
        "closing" | "cierre" => Closing,
        "content" | "tema" => Content,
        _ => Free,
    }
}

/// Ejecuta una acción del asistente. Reintenta una vez si la respuesta no es válida.
pub async fn run(core: &Core, req: AiRequest) -> AppResult<AiResult> {
    let s = core.settings()?;
    let topic = crate::util::clean_text(&req.topic, 300);
    let text = crate::util::clean_text(&req.text, 12_000);
    let articles: Vec<LegalArticle> = {
        let db = core.db();
        req.article_ids.iter().take(10).filter_map(|id| crate::repo::legal::get_article(&db, id).ok()).collect()
    };
    let allowed: Vec<String> = articles.iter().map(|a| a.id.clone()).collect();
    let mut result = AiResult {
        action: req.action.clone(),
        provider: s.ai_provider.clone(),
        model: String::new(),
        questions: vec![],
        plan: vec![],
        items: vec![],
        text: String::new(),
        slides: vec![],
        texts: vec![],
        warnings: vec![],
    };
    // Cuadros de texto de un PowerPoint (acción `improve_texts`), tal como los envió la interfaz.
    let sent_texts: Vec<AiText> = if req.action == "improve_texts" { serde_json::from_str(&req.text).unwrap_or_default() } else { vec![] };
    let list_schema = json!({ "type": "object", "properties": { "items": { "type": "array", "items": { "type": "string" } } }, "required": ["items"] });
    let slides_schema = json!({ "type": "object", "properties": { "slides": { "type": "array", "items": { "type": "object", "properties": {
        "layout": { "type": "string" }, "title": { "type": "string" }, "body": { "type": "string" },
        "leftTitle": { "type": "string" }, "left": { "type": "string" }, "rightTitle": { "type": "string" },
        "right": { "type": "string" }, "notes": { "type": "string" } }, "required": ["layout", "title"] } } },
        "required": ["slides"] });
    const SLIDE_FORMAT: &str = "Formato: {\"slides\":[{\"layout\":\"bullets\",\"title\":\"…\",\"body\":\"…\",\"leftTitle\":\"\",\"left\":\"\",\"rightTitle\":\"\",\"right\":\"\",\"notes\":\"…\"}]}";
    let (prompt, schema) = match req.action.as_str() {
        "questions" => {
            if topic.is_empty() && articles.is_empty() && text.is_empty() {
                return Err(AppError::user("Escriba un tema o elija artículos de referencia."));
            }
            let count = req.count.unwrap_or(5).clamp(1, 15);
            let opts = req.option_count.unwrap_or(4).clamp(2, 6) as usize;
            let diff = if req.difficulty.is_empty() { "media".to_string() } else { crate::util::clean_text(&req.difficulty, 20) };
            (
                format!(
                    "Genera {count} preguntas de selección única sobre: «{topic}». Dificultad: {diff}. \
                     Cada pregunta con exactamente {opts} opciones, una sola correcta (correctOptionIndex empieza en 0) \
                     y una explicación breve.\n{}\n{}\
                     Formato: {{\"questions\":[{{\"question\":\"…\",\"options\":[…],\"correctOptionIndex\":0,\"explanation\":\"…\",\"sourceReferences\":[{{\"sourceId\":\"…\",\"article\":\"…\"}}],\"needsLegalReview\":true}}]}}",
                    articles_context(&articles),
                    if text.is_empty() { String::new() } else { format!("Material del profesor:\n{text}\n") }
                ),
                questions_schema(opts),
            )
        }
        "class_plan" => {
            let minutes = req.minutes.unwrap_or(90).clamp(30, 240);
            (
                format!(
                    "Propón un plan de clase de {minutes} minutos sobre «{topic}». Divide la clase en partes; \
                     la suma de minutos debe ser {minutes}. Tipos posibles (kind): intro, content, video, break, quiz, closing. \
                     Incluye una pausa si dura más de 60 minutos y un bloque de preguntas. En ideas, 1-2 frases concretas.\n\
                     Formato: {{\"blocks\":[{{\"title\":\"…\",\"kind\":\"content\",\"minutes\":20,\"ideas\":\"…\"}}]}}"
                ),
                json!({ "type": "object", "properties": { "blocks": { "type": "array", "items": { "type": "object", "properties": {
                    "title": { "type": "string" }, "kind": { "type": "string" }, "minutes": { "type": "integer" }, "ideas": { "type": "string" } },
                    "required": ["title", "kind", "minutes"] } } }, "required": ["blocks"] }),
            )
        }
        "slides" => {
            if topic.is_empty() && text.is_empty() {
                return Err(AppError::user("Escriba el tema de la presentación."));
            }
            let count = req.count.unwrap_or(6).clamp(3, 15);
            let about = if topic.is_empty() { "el material del profesor".to_string() } else { format!("«{topic}»") };
            // Con material del profesor (por ejemplo, su PowerPoint), la IA solo ordena lo que ya dice.
            let material = if text.is_empty() {
                String::new()
            } else {
                format!(
                    "Usa SOLO la información del material del profesor: no agregues datos, cifras, multas ni normas que no \
                     estén en él. Conserva su orden. Ignora números de página y encabezados repetidos.\nMaterial del profesor:\n{text}\n"
                )
            };
            (
                format!(
                    "Propón una presentación de {count} diapositivas para una clase teórica de conducción sobre {about}. \
                     Diseños posibles (layout): title (portada: title y body como subtítulo), bullets (title y body con 3 a 5 \
                     viñetas, una por línea, frases cortas), big_text (title: una idea clave muy breve; body: aclaración), \
                     compare (title; leftTitle/left y rightTitle/right con viñetas). Empieza con una portada y termina con un \
                     resumen. En notes escribe una sugerencia breve para el profesor. No cites leyes ni artículos.\n{}{material}{SLIDE_FORMAT}",
                    articles_context(&articles),
                ),
                slides_schema.clone(),
            )
        }
        "improve_texts" => {
            if sent_texts.is_empty() {
                return Err(AppError::user("Esta diapositiva no tiene textos para mejorar."));
            }
            let list = serde_json::to_string(&sent_texts)?;
            (
                format!(
                    "Mejora la redacción de los textos de esta diapositiva de una clase teórica de conducción. Cada texto está en \
                     un lugar fijo del diseño: conserva su sentido y más o menos la misma cantidad de palabras y de líneas, para \
                     que quepa. Corrige la ortografía. No agregues datos, cifras, multas ni normas, y no cites artículos. Si un \
                     texto ya está bien (un nombre, un número, una fecha), déjalo igual. Responde con los mismos id.\n\
                     Textos: {list}\n\
                     Formato: {{\"texts\":[{{\"id\":\"…\",\"text\":\"…\"}}]}}"
                ),
                json!({ "type": "object", "properties": { "texts": { "type": "array", "items": { "type": "object", "properties": {
                    "id": { "type": "string" }, "text": { "type": "string" } }, "required": ["id", "text"] } } }, "required": ["texts"] }),
            )
        }
        "improve_slide" => {
            if text.is_empty() {
                return Err(AppError::user("Esta diapositiva no tiene texto para mejorar."));
            }
            (
                format!(
                    "Mejora esta diapositiva de una clase teórica de conducción para proyectarla: un título corto y claro y \
                     entre 3 y 5 viñetas breves (una por línea, en body). Conserva su contenido: no agregues datos, cifras, \
                     multas ni normas que no estén en el texto, y no cites artículos. Corrige la ortografía. Si compara dos \
                     cosas, usa layout compare; si es una sola idea, big_text. En notes, una sugerencia breve para el profesor. \
                     Devuelve UNA sola diapositiva.\nTexto de la diapositiva:\n{text}\n{SLIDE_FORMAT}"
                ),
                slides_schema.clone(),
            )
        }
        "explain_article" => {
            if articles.is_empty() {
                return Err(AppError::user("Elija el artículo que quiere explicar."));
            }
            (
                format!(
                    "Explica con palabras sencillas, para alumnos de un curso de conducción, el siguiente artículo. \
                     Básate SOLO en su texto. Da la explicación y 2 ejemplos prácticos.\n{}\nFormato: {{\"text\":\"…\",\"items\":[\"ejemplo 1\",\"ejemplo 2\"]}}",
                    articles_context(&articles)
                ),
                json!({ "type": "object", "properties": { "text": { "type": "string" }, "items": { "type": "array", "items": { "type": "string" } } }, "required": ["text"] }),
            )
        }
        "summarize_article" => {
            if articles.is_empty() {
                return Err(AppError::user("Elija el artículo que quiere resumir."));
            }
            (
                format!(
                    "Resume en palabras simples, para alumnos de un curso de conducción, el siguiente artículo. \
                     Usa entre 2 y 4 frases cortas. Básate SOLO en su texto: no agregues obligaciones, multas, cifras, \
                     plazos ni excepciones que no estén en él, y no cites otros artículos.\n{}\nFormato: {{\"text\":\"…\"}}",
                    articles_context(&articles)
                ),
                json!({ "type": "object", "properties": { "text": { "type": "string" } }, "required": ["text"] }),
            )
        }
        "improve_text" => {
            if text.is_empty() {
                return Err(AppError::user("Pegue o elija el texto de la presentación que quiere mejorar."));
            }
            (
                format!(
                    "Revisa este texto de una presentación de clase y propone mejoras concretas de claridad, estructura, \
                     ortografía y ejemplos. Señala temas a los que les falte explicación. No reescribas todo: lista sugerencias.\n\
                     Texto:\n{text}\nFormato: {{\"items\":[\"sugerencia 1\", …]}}"
                ),
                list_schema.clone(),
            )
        }
        "examples" => (
            format!("Propón 5 ejemplos prácticos y cotidianos para explicar en clase: «{topic}». {}\nFormato: {{\"items\":[…]}}", articles_context(&articles)),
            list_schema.clone(),
        ),
        "objectives" => (
            format!("Escribe entre 3 y 5 objetivos de aprendizaje medibles para una clase sobre «{topic}».\nFormato: {{\"items\":[…]}}"),
            list_schema.clone(),
        ),
        _ => return Err(AppError::user("Acción del asistente no válida.")),
    };

    let cancel = Arc::new(tokio::sync::Notify::new());
    core.ai_jobs.lock().unwrap_or_else(|e| e.into_inner()).insert(req.job_id.clone(), cancel.clone());
    let outcome = async {
        let mut last_err = None;
        for attempt in 0..2 {
            let p = if attempt == 0 {
                prompt.clone()
            } else {
                format!("{prompt}\n\nIMPORTANTE: tu respuesta anterior no tenía el formato correcto. Devuelve SOLO el JSON pedido.")
            };
            let (v, model) = match complete_json(core, &s, &p, &schema).await {
                Ok(x) => x,
                Err(e @ AppError::User(_)) if attempt == 0 && e.to_string().contains("válido") => {
                    last_err = Some(e);
                    continue;
                }
                Err(e) => return Err(e),
            };
            result.model = model;
            let valid = match req.action.as_str() {
                "questions" => {
                    let opts = req.option_count.unwrap_or(4).clamp(2, 6) as usize;
                    let (qs, discarded) = validate_questions(&v, &allowed, opts);
                    if discarded > 0 {
                        result.warnings.push(format!("Se descartaron {discarded} preguntas mal formadas."));
                    }
                    result.questions = qs;
                    !result.questions.is_empty()
                }
                "slides" => {
                    result.slides = validate_slides(&v);
                    !result.slides.is_empty()
                }
                "improve_slide" => {
                    result.slides = validate_slides(&v).into_iter().take(1).collect();
                    !result.slides.is_empty()
                }
                "improve_texts" => {
                    result.texts = validate_texts(&v, &sent_texts);
                    !result.texts.is_empty()
                }
                "class_plan" => {
                    result.plan = v["blocks"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                        .iter()
                        .filter_map(|b| {
                            let title = b["title"].as_str()?.trim().chars().take(120).collect::<String>();
                            let minutes = b["minutes"].as_u64()? as u32;
                            (!title.is_empty() && (1..=240).contains(&minutes)).then(|| PlanBlock {
                                title,
                                kind: kind_from_str(b["kind"].as_str().unwrap_or("")),
                                minutes,
                                ideas: b["ideas"].as_str().unwrap_or("").chars().take(500).collect(),
                            })
                        })
                        .collect();
                    !result.plan.is_empty()
                }
                _ => {
                    result.text = v["text"].as_str().unwrap_or("").trim().to_string();
                    result.items = v["items"]
                        .as_array()
                        .map(|a| a.iter().filter_map(|x| x.as_str()).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
                        .unwrap_or_default();
                    !result.text.is_empty() || !result.items.is_empty()
                }
            };
            if valid {
                return Ok(());
            }
            last_err = Some(AppError::user("La IA no devolvió un resultado válido. Inténtelo de nuevo o reformule el pedido."));
        }
        Err(last_err.unwrap_or_else(|| AppError::user("La IA no devolvió un resultado válido.")))
    };
    let res = tokio::select! {
        r = outcome => r,
        _ = cancel.notified() => Err(AppError::user("Solicitud cancelada.")),
    };
    core.ai_jobs.lock().unwrap_or_else(|e| e.into_inner()).remove(&req.job_id);
    res?;
    let count =
        result.questions.len() + result.plan.len() + result.items.len() + result.slides.len() + (!result.text.is_empty()) as usize;
    let _ = core.db().execute(
        "INSERT INTO ai_history (id, action, provider, model, item_count, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![crate::util::new_id(), result.action, result.provider, result.model, count as i32, crate::util::now_ms()],
    );
    Ok(result)
}

pub fn cancel(core: &Core, job_id: &str) {
    if let Some(n) = core.ai_jobs.lock().unwrap_or_else(|e| e.into_inner()).get(job_id) {
        n.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invented_articles_are_dropped_and_bad_questions_discarded() {
        let v = json!({"questions": [
            {"question": "¿Qué indica X?", "options": ["A", "B", "C", "D"], "correctOptionIndex": 1, "explanation": "Porque",
             "sourceReferences": [{"sourceId": "real"}, {"sourceId": "inventado"}]},
            {"question": "Sin correcta", "options": ["A", "B", "C", "D"], "correctOptionIndex": 7},
            {"question": "Repetidas", "options": ["A", "a", "C", "D"], "correctOptionIndex": 0},
            {"question": "", "options": ["A", "B", "C", "D"], "correctOptionIndex": 0}
        ]});
        let (qs, discarded) = validate_questions(&v, &["real".to_string()], 4);
        assert_eq!(qs.len(), 1);
        assert_eq!(discarded, 3);
        assert_eq!(qs[0].article_ids, vec!["real".to_string()]);
        assert!(qs[0].needs_legal_review);
    }

    #[test]
    fn slides_from_ai_are_cleaned() {
        let v = json!({"slides": [
            {"layout": "title", "title": "Glorietas", "body": "Clase 4"},
            {"layout": "image_text", "title": "Sin imagen", "body": ["Uno", "Dos"]},
            {"layout": "bullets", "title": "", "body": ""},
            {"layout": "compare", "title": "A y B", "leftTitle": "A", "left": "x", "rightTitle": "B", "right": "y", "notes": "Pregunte"}
        ]});
        let s = validate_slides(&v);
        assert_eq!(s.len(), 3, "se descarta la vacía");
        assert_eq!(s[1].layout, crate::slides::SlideLayout::Bullets);
        assert_eq!(s[1].body, "Uno\nDos");
        assert_eq!(s[2].notes, "Pregunte");
    }

    #[test]
    fn loose_json_parsing() {
        assert!(parse_json_loose("```json\n{\"items\":[\"a\"]}\n```").is_ok());
        assert!(parse_json_loose("no es json").is_err());
    }

    #[test]
    fn http_client_can_be_built() {
        assert!(client(Duration::from_secs(1)).is_ok());
    }
}
