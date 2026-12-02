//! Diapositivas creadas dentro de Aula Digital (no es un editor de PowerPoint:
//! cinco diseños simples, pensados para escribir rápido y proyectar bien).
//!
//! Privacidad: las notas de cada diapositiva son del profesor. La versión que
//! va al proyector ([`PublicSlide`]) no tiene campo de notas.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{AppError, AppResult};
use crate::models::Resource;
use crate::repo::resources::get_resource;
use crate::util::{clean_text, new_id, now_ms};

pub const MAX_SLIDES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SlideLayout {
    /// Portada: título grande y subtítulo.
    Title,
    /// Título y viñetas (una por línea).
    Bullets,
    /// Imagen de la biblioteca con título y viñetas.
    ImageText,
    /// Una frase grande (idea clave) y un texto pequeño.
    BigText,
    /// Dos columnas para comparar.
    Compare,
    /// Una página de un PDF o de un PowerPoint convertido, tal cual (con sus imágenes).
    Page,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SlideTheme {
    Blue,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Slide {
    pub id: String,
    pub layout: SlideLayout,
    #[serde(default)]
    pub title: String,
    /// Texto o viñetas (una por línea).
    #[serde(default)]
    pub body: String,
    /// Imagen de la biblioteca (solo en `image_text`).
    #[serde(default)]
    pub image_id: Option<String>,
    #[serde(default)]
    pub left_title: String,
    #[serde(default)]
    pub left: String,
    #[serde(default)]
    pub right_title: String,
    #[serde(default)]
    pub right: String,
    /// Notas privadas del profesor (nunca se proyectan).
    #[serde(default)]
    pub notes: String,
    /// PDF de la biblioteca (solo en `page`).
    #[serde(default)]
    pub pdf_id: Option<String>,
    /// Página de ese PDF (empieza en 1).
    #[serde(default)]
    pub pdf_page: u32,
    /// Cuadros de texto del PowerPoint sobre esa página (se editan ahí mismo).
    #[serde(default)]
    pub texts: Vec<crate::pptx::SlideTextBox>,
    /// Ancho / alto de la página (0 = sin indicar).
    #[serde(default)]
    pub aspect: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SlideDeck {
    pub theme: SlideTheme,
    pub slides: Vec<Slide>,
}

impl Default for SlideDeck {
    fn default() -> Self {
        SlideDeck { theme: SlideTheme::Blue, slides: vec![] }
    }
}

/// Lo que se proyecta de una diapositiva (sin notas).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PublicSlide {
    pub layout: SlideLayout,
    pub theme: SlideTheme,
    pub title: String,
    pub body: String,
    pub image_id: Option<String>,
    pub left_title: String,
    pub left: String,
    pub right_title: String,
    pub right: String,
    pub pdf_id: Option<String>,
    pub pdf_page: u32,
    /// Fondo sin textos del PowerPoint (para borrar el texto original donde se editó).
    pub bg_id: Option<String>,
    /// Solo los textos que el profesor cambió.
    pub texts: Vec<crate::pptx::SlideTextBox>,
    pub aspect: f64,
}

impl PublicSlide {
    pub fn from(slide: &Slide, theme: SlideTheme) -> PublicSlide {
        if slide.layout == SlideLayout::Page {
            // Solo la página: el proyector no recibe ningún otro texto.
            return PublicSlide {
                layout: SlideLayout::Page,
                theme,
                title: String::new(),
                body: String::new(),
                image_id: None,
                left_title: String::new(),
                left: String::new(),
                right_title: String::new(),
                right: String::new(),
                pdf_id: slide.pdf_id.clone(),
                pdf_page: slide.pdf_page.max(1),
                bg_id: slide.pdf_id.as_ref().filter(|_| !slide.texts.is_empty()).map(|id| format!("{id}~fondo")),
                texts: slide.texts.iter().filter(|t| t.text != t.original).cloned().collect(),
                aspect: slide.aspect,
            };
        }
        PublicSlide {
            layout: slide.layout,
            theme,
            title: slide.title.clone(),
            body: slide.body.clone(),
            image_id: if slide.layout == SlideLayout::ImageText { slide.image_id.clone() } else { None },
            left_title: slide.left_title.clone(),
            left: slide.left.clone(),
            right_title: slide.right_title.clone(),
            right: slide.right.clone(),
            pdf_id: None,
            pdf_page: 0,
            bg_id: None,
            texts: vec![],
            aspect: 0.0,
        }
    }
}

pub fn new_slide(layout: SlideLayout, title: &str) -> Slide {
    Slide {
        id: new_id(),
        layout,
        title: title.to_string(),
        body: String::new(),
        image_id: None,
        left_title: String::new(),
        left: String::new(),
        right_title: String::new(),
        right: String::new(),
        notes: String::new(),
        pdf_id: None,
        pdf_page: 0,
        texts: vec![],
        aspect: 0.0,
    }
}

/// Cuadros de texto limpios: medidas razonables, colores válidos, sin textos enormes.
fn clean_texts(list: &[crate::pptx::SlideTextBox]) -> Vec<crate::pptx::SlideTextBox> {
    let num = |v: f64, lo: f64, hi: f64| if v.is_finite() { v.clamp(lo, hi) } else { lo.max(0.0) };
    list.iter()
        .take(300)
        .map(|t| {
            let color = if t.color.len() == 7 && t.color.starts_with('#') && t.color[1..].chars().all(|c| c.is_ascii_hexdigit()) {
                t.color.to_uppercase()
            } else {
                "#000000".into()
            };
            crate::pptx::SlideTextBox {
                id: clean_text(&t.id, 40),
                x: num(t.x, -50.0, 150.0),
                y: num(t.y, -50.0, 150.0),
                w: num(t.w, 0.0, 200.0),
                h: num(t.h, 0.0, 200.0),
                rot: num(t.rot, -360.0, 360.0),
                text: clean_text(&t.text, 5000),
                original: clean_text(&t.original, 5000),
                size: num(t.size, 0.1, 100.0),
                color,
                font: clean_text(&t.font, 80),
                bold: t.bold,
                italic: t.italic,
                align: if ["left", "center", "right", "justify"].contains(&t.align.as_str()) { t.align.clone() } else { "left".into() },
                valign: if ["top", "middle", "bottom"].contains(&t.valign.as_str()) { t.valign.clone() } else { "top".into() },
                pad: t.pad.map(|p| num(p, 0.0, 50.0)),
            }
        })
        .collect()
}

/// Normaliza y valida (longitudes, cantidad, ids, imágenes existentes).
pub fn validate(conn: &Connection, deck: &SlideDeck) -> AppResult<SlideDeck> {
    if deck.slides.len() > MAX_SLIDES {
        return Err(AppError::user(format!("Una presentación puede tener como máximo {MAX_SLIDES} diapositivas.")));
    }
    let mut out = SlideDeck { theme: deck.theme, slides: Vec::with_capacity(deck.slides.len()) };
    for s in &deck.slides {
        // Si la imagen o el PDF se envió a la papelera, la diapositiva lo conserva (se ve
        // un aviso y vuelve a verse al restaurarlo): así la presentación se sigue guardando.
        let image_id = match (&s.image_id, s.layout) {
            (Some(id), SlideLayout::ImageText) if !id.is_empty() && id.len() <= 64 => {
                if let Ok(r) = get_resource(conn, id) {
                    if r.kind != crate::models::ResourceKind::Image {
                        return Err(AppError::user("Solo se pueden usar imágenes en las diapositivas."));
                    }
                }
                Some(id.clone())
            }
            _ => None,
        };
        let (pdf_id, pdf_page) = if s.layout == SlideLayout::Page {
            let id = s
                .pdf_id
                .as_deref()
                .filter(|id| !id.is_empty() && id.len() <= 64)
                .ok_or_else(|| AppError::user("Falta elegir la página de la presentación."))?;
            let last = match get_resource(conn, id) {
                Ok(r) if r.kind != crate::models::ResourceKind::Pdf => {
                    return Err(AppError::user("Solo se pueden traer páginas de un PDF o de un PowerPoint."));
                }
                Ok(r) => r.page_count.filter(|n| *n > 0).map(|n| n as u32).unwrap_or(u32::MAX),
                Err(_) => u32::MAX,
            };
            (Some(id.to_string()), s.pdf_page.clamp(1, last))
        } else {
            (None, 0)
        };
        out.slides.push(Slide {
            id: if s.id.is_empty() || s.id.len() > 64 { new_id() } else { s.id.clone() },
            layout: s.layout,
            title: clean_text(&s.title, 200),
            body: clean_text(&s.body, 2000),
            image_id,
            left_title: clean_text(&s.left_title, 120),
            left: clean_text(&s.left, 1500),
            right_title: clean_text(&s.right_title, 120),
            right: clean_text(&s.right, 1500),
            notes: clean_text(&s.notes, 4000),
            texts: if pdf_id.is_some() { clean_texts(&s.texts) } else { vec![] },
            aspect: if pdf_id.is_some() && s.aspect.is_finite() { s.aspect.clamp(0.0, 10.0) } else { 0.0 },
            pdf_id,
            pdf_page,
        });
    }
    Ok(out)
}

/// Crea una presentación nueva con una portada.
pub fn create(conn: &Connection, title: &str, module_id: Option<&str>) -> AppResult<Resource> {
    let title = clean_text(title, 200);
    let title = if title.is_empty() { "Nueva presentación".to_string() } else { title };
    let deck = SlideDeck { theme: SlideTheme::Blue, slides: vec![new_slide(SlideLayout::Title, &title)] };
    insert(conn, &title, module_id, &deck)
}

pub fn insert(conn: &Connection, title: &str, module_id: Option<&str>, deck: &SlideDeck) -> AppResult<Resource> {
    let deck = validate(conn, deck)?;
    let id = new_id();
    conn.execute(
        "INSERT INTO resources (id, kind, title, page_count, module_id, imported_at, content_json)
         VALUES (?1, 'slides', ?2, ?3, ?4, ?5, ?6)",
        params![id, clean_text(title, 200), deck.slides.len() as i32, module_id, now_ms(), serde_json::to_string(&deck)?],
    )?;
    get_resource(conn, &id)
}

pub fn get(conn: &Connection, id: &str) -> AppResult<SlideDeck> {
    let json: Option<String> = conn
        .query_row(
            "SELECT content_json FROM resources WHERE id = ?1 AND kind = 'slides' AND deleted_at IS NULL",
            [id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or(AppError::NotFound("la presentación"))?;
    Ok(json.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default())
}

pub fn save(conn: &Connection, id: &str, title: Option<&str>, deck: &SlideDeck) -> AppResult<Resource> {
    get(conn, id)?;
    let deck = validate(conn, deck)?;
    conn.execute(
        "UPDATE resources SET content_json = ?2, page_count = ?3 WHERE id = ?1",
        params![id, serde_json::to_string(&deck)?, deck.slides.len() as i32],
    )?;
    if let Some(t) = title {
        let t = clean_text(t, 200);
        if !t.is_empty() {
            conn.execute("UPDATE resources SET title = ?2 WHERE id = ?1", params![id, t])?;
        }
    }
    get_resource(conn, id)
}

/// Copia una presentación (por ejemplo, para adaptarla a otra clase).
pub fn duplicate(conn: &Connection, id: &str) -> AppResult<Resource> {
    let src = get_resource(conn, id)?;
    let mut deck = get(conn, id)?;
    for s in deck.slides.iter_mut() {
        s.id = new_id();
    }
    insert(conn, &format!("{} (copia)", src.title), src.module_id.as_deref(), &deck)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_save_and_validate() {
        let conn = crate::db::open_in_memory().unwrap();
        let r = create(&conn, "Señales", None).unwrap();
        assert_eq!(r.kind, crate::models::ResourceKind::Slides);
        assert_eq!(r.page_count, Some(1));
        let mut deck = get(&conn, &r.id).unwrap();
        assert_eq!(deck.slides[0].title, "Señales");
        let mut s = new_slide(SlideLayout::Bullets, "Tipos");
        s.body = "Reglamentarias\nPreventivas".into();
        s.notes = "Recordar ejemplo".into();
        deck.slides.push(s);
        let r = save(&conn, &r.id, Some("Señales viales"), &deck).unwrap();
        assert_eq!(r.page_count, Some(2));
        assert_eq!(r.title, "Señales viales");
        assert_eq!(get(&conn, &r.id).unwrap().slides[1].notes, "Recordar ejemplo");
        // Una imagen que ya no está (por ejemplo, en la papelera) no impide guardar.
        let mut gone = deck.clone();
        gone.slides[1].layout = SlideLayout::ImageText;
        gone.slides[1].image_id = Some("en-la-papelera".into());
        save(&conn, &r.id, None, &gone).unwrap();
        assert_eq!(get(&conn, &r.id).unwrap().slides[1].image_id.as_deref(), Some("en-la-papelera"));
        // Pero un material que no es imagen se rechaza con un mensaje claro.
        let pdf = crate::slides::create(&conn, "Otra", None).unwrap();
        let mut bad = deck.clone();
        bad.slides[1].layout = SlideLayout::ImageText;
        bad.slides[1].image_id = Some(pdf.id.clone());
        assert!(save(&conn, &r.id, None, &bad).is_err());
        // Demasiadas diapositivas.
        let many = SlideDeck { theme: SlideTheme::Dark, slides: (0..201).map(|_| new_slide(SlideLayout::Title, "x")).collect() };
        assert!(save(&conn, &r.id, None, &many).is_err());
        // Duplicar.
        let copy = duplicate(&conn, &r.id).unwrap();
        assert_eq!(copy.title, "Señales viales (copia)");
        assert_ne!(get(&conn, &copy.id).unwrap().slides[0].id, deck.slides[0].id);
    }

    #[test]
    fn page_slides_show_a_pdf_page_and_nothing_else() {
        let conn = crate::db::open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO resources (id, kind, title, page_count, imported_at) VALUES ('pdf1', 'pdf', 'Señales', 6, 0), ('img1', 'image', 'Pare', NULL, 0)",
            [],
        )
        .unwrap();
        let r = create(&conn, "Importada", None).unwrap();
        let mut page = new_slide(SlideLayout::Page, "Texto que no se proyecta");
        page.pdf_id = Some("pdf1".into());
        page.pdf_page = 99;
        page.notes = "NOTA_PAGINA".into();
        let deck = SlideDeck { theme: SlideTheme::Blue, slides: vec![page.clone()] };
        save(&conn, &r.id, None, &deck).unwrap();
        let saved = get(&conn, &r.id).unwrap();
        assert_eq!(saved.slides[0].pdf_page, 6, "la página se ajusta a las que tiene el PDF");
        let p = PublicSlide::from(&saved.slides[0], SlideTheme::Blue);
        assert_eq!((p.pdf_id.as_deref(), p.pdf_page), (Some("pdf1"), 6));
        let json = serde_json::to_string(&p).unwrap();
        assert!(!json.contains("NOTA_PAGINA") && !json.contains("Texto que no se proyecta"), "solo la página: {json}");
        // Sin PDF o con una imagen: mensaje claro.
        for bad in [None, Some("img1")] {
            let mut s = page.clone();
            s.pdf_id = bad.map(String::from);
            assert!(save(&conn, &r.id, None, &SlideDeck { theme: SlideTheme::Blue, slides: vec![s] }).is_err(), "{bad:?}");
        }
        // Si el PDF se envió a la papelera, la presentación se sigue guardando con su página.
        conn.execute("UPDATE resources SET deleted_at = 1 WHERE id = 'pdf1'", []).unwrap();
        let mut notes = saved.clone();
        notes.slides[0].notes = "Otra nota".into();
        save(&conn, &r.id, None, &notes).unwrap();
        assert_eq!(get(&conn, &r.id).unwrap().slides[0].pdf_id.as_deref(), Some("pdf1"));
        conn.execute("UPDATE resources SET deleted_at = NULL WHERE id = 'pdf1'", []).unwrap();
        // Textos del PowerPoint: al proyector solo van los cambiados, con el fondo sin textos.
        let mut with_texts = saved.slides[0].clone();
        let tb = |id: &str, text: &str, original: &str| crate::pptx::SlideTextBox {
            id: id.into(), x: 10.0, y: 10.0, w: 50.0, h: 20.0, rot: 0.0, text: text.into(), original: original.into(),
            size: 8.0, color: "#c8102e".into(), font: "Arial".into(), bold: true, italic: false,
            align: "center".into(), valign: "middle".into(), pad: [1.0; 4],
        };
        with_texts.texts = vec![tb("2", "SEÑAL DE PARE", "SEÑAL DE PARE"), tb("3", "Texto cambiado", "Texto original")];
        with_texts.aspect = 1.7778;
        save(&conn, &r.id, None, &SlideDeck { theme: SlideTheme::Blue, slides: vec![with_texts] }).unwrap();
        let p = PublicSlide::from(&get(&conn, &r.id).unwrap().slides[0], SlideTheme::Blue);
        assert_eq!(p.bg_id.as_deref(), Some("pdf1~fondo"));
        assert_eq!(p.texts.len(), 1);
        assert_eq!(p.texts[0].text, "Texto cambiado");
        assert_eq!(p.texts[0].color, "#C8102E");
        assert_eq!(p.aspect, 1.7778);
        // Otro diseño no conserva la página.
        let mut text = page.clone();
        text.layout = SlideLayout::Bullets;
        save(&conn, &r.id, None, &SlideDeck { theme: SlideTheme::Blue, slides: vec![text] }).unwrap();
        assert_eq!(get(&conn, &r.id).unwrap().slides[0].pdf_id, None);
    }

    #[test]
    fn public_slide_has_no_notes() {
        let mut s = new_slide(SlideLayout::Compare, "A vs B");
        s.notes = "NOTA_SECRETA".into();
        s.image_id = Some("img".into());
        let p = PublicSlide::from(&s, SlideTheme::Blue);
        let json = serde_json::to_string(&p).unwrap();
        assert!(!json.contains("NOTA_SECRETA"));
        assert!(!json.contains("notes"));
        assert_eq!(p.image_id, None, "solo el diseño imagen+texto lleva imagen");
    }
}
