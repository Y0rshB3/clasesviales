//! Reparto del texto de un artículo (o de una sección de una guía) en pantallas
//! para el proyector. Un texto largo ya no se corta ni se achica hasta no
//! leerse: se pasa con «Siguiente» («2 de 4»).
//!
//! El texto no se cambia; solo se decide dónde termina cada pantalla. Las
//! medidas son las de `shared/styles/stage.css` con el proyector a 16:9. Si la
//! pantalla es más angosta o la letra instalada es más ancha, la propia
//! pantalla achica un poco la letra (ver `AudienceStage.vue`), así que aquí
//! basta con una cuenta razonable y algo holgada.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::models::{LegalArticle, SummaryStatus};

/// Tamaño de la letra del texto en el proyector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ArticleSize {
    /// Texto corto: letra grande.
    Large,
    Normal,
    /// Un poco más chica, cuando así todo cabe en una sola pantalla.
    Compact,
}

impl ArticleSize {
    /// Alto de la letra, en centésimas del alto de la pantalla (igual que en `stage.css`).
    fn font(self) -> f32 {
        match self {
            ArticleSize::Large => 3.6,
            ArticleSize::Normal => 2.9,
            ArticleSize::Compact => 2.5,
        }
    }
}

/// El texto de un artículo repartido en pantallas.
#[derive(Debug, Clone, PartialEq)]
pub struct ArticleScreens {
    pub size: ArticleSize,
    /// Texto de cada pantalla (al menos una).
    pub parts: Vec<String>,
}

// Medidas de la pantalla a 16:9, en centésimas de su alto.
/// Ancho útil del texto (el 84 % del ancho).
const BODY_W: f32 = 149.3;
/// Alto útil (el 86 %) menos el renglón con el nombre de la norma.
const AREA_H: f32 = 81.0;
/// Renglón del título y el espacio que deja debajo.
const TITLE_LINE: f32 = 7.3;
const TITLE_GAP: f32 = 3.0;
/// Letras que caben en un renglón del título.
const TITLE_CPL: usize = 46;

// Medidas del texto, en alturas de letra (em).
/// Ancho medio de una letra.
const CHAR_W: f32 = 0.5;
/// Lo que se pierde al final de cada renglón por no cortar palabras.
const WRAP_SLACK: f32 = 3.0;
const LINE: f32 = 1.5;
/// Relleno de cada bloque (arriba y abajo) y separación entre bloques.
const BLOCK_PAD: f32 = 1.1;
const GAP: f32 = 0.55;
/// Notas «modificado por…»: letra un poco más chica y su propio relleno.
const NOTE_FONT: f32 = 0.92;
const NOTE_PAD: f32 = 0.9;
/// No se deja el comienzo de un párrafo largo con menos renglones que estos.
const MIN_SPLIT_LINES: f32 = 4.0;

struct Layout {
    /// Alto disponible para el texto, en em.
    budget: f32,
    /// Letras por renglón.
    cpl: f32,
}

impl Layout {
    fn new(size: ArticleSize, heading_chars: usize) -> Self {
        let font = size.font();
        let title_lines = heading_chars.div_ceil(TITLE_CPL).max(1) as f32;
        let height = AREA_H - TITLE_GAP - TITLE_LINE * title_lines;
        Layout {
            budget: (height / font * 0.96).max(8.0),
            cpl: ((BODY_W - 1.8 * font) / (font * CHAR_W) - WRAP_SLACK).max(20.0),
        }
    }

    fn lines(&self, chars: usize) -> f32 {
        (chars as f32 / self.cpl).ceil().max(1.0)
    }

    /// Alto de un párrafo. `padded`: va como bloque con relleno (un numeral, un
    /// parágrafo o lo que viene después de ellos en la misma pantalla).
    fn paragraph(&self, text: &str, padded: bool) -> f32 {
        self.lines(text.chars().count()) * LINE + if padded { BLOCK_PAD } else { 0.0 }
    }

    /// Alto de las notas de «modificado por…» (solo van en la primera pantalla).
    fn notes(&self, notes: &[&str]) -> f32 {
        let total: f32 = notes
            .iter()
            .map(|n| (n.chars().count() as f32 / (self.cpl / NOTE_FONT)).ceil().max(1.0) * LINE * NOTE_FONT + NOTE_PAD + GAP)
            .sum();
        // Aunque sean muchas, que quede sitio para empezar el texto.
        total.min(self.budget / 2.0)
    }

    /// Alto de todo el texto en una sola pantalla.
    fn total(&self, paragraphs: &[&str], notes: &[&str]) -> f32 {
        let mut padded = false;
        let mut height = self.notes(notes);
        for (i, p) in paragraphs.iter().enumerate() {
            padded = padded || starts_block(p);
            height += self.paragraph(p, padded) + if i > 0 { GAP } else { 0.0 };
        }
        height
    }
}

/// ¿El renglón empieza un bloque? Un numeral («1.», «a)», «iv.», «-») o un parágrafo:
/// lo mismo que decide `shared/lawFormat.ts` al dibujar el texto. Desde el primero,
/// todos los renglones de esa pantalla van como bloques con relleno.
fn starts_block(line: &str) -> bool {
    let lower = line.trim_start().to_lowercase();
    for word in ["parágrafo", "paragrafo"] {
        if let Some(rest) = lower.strip_prefix(word) {
            if !rest.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                return true;
            }
        }
    }
    let Some((marker, rest)) = lower.split_once(char::is_whitespace) else { return false };
    if rest.trim().is_empty() {
        return false;
    }
    if matches!(marker, "-" | "•" | "·" | "–") {
        return true;
    }
    let (body, closed) = match marker.strip_suffix(['.', ')']) {
        Some(body) => (body, true),
        None => (marker.strip_suffix(['º', '°']).unwrap_or(marker), false),
    };
    // «12», «1.2.1», «3)»: hasta tres cifras y luego grupos de una o dos.
    let numbered = {
        let mut groups = body.split('.');
        groups.next().is_some_and(|g| (1..=3).contains(&g.len()) && g.bytes().all(|b| b.is_ascii_digit()))
            && groups.all(|g| (1..=2).contains(&g.len()) && g.bytes().all(|b| b.is_ascii_digit()))
    };
    let count = body.chars().count();
    let lettered = closed && count == 1 && body.chars().all(|c| c.is_ascii_lowercase() || c == 'ñ');
    let roman = closed && (1..=6).contains(&count) && body.chars().all(|c| "ivxlc".contains(c));
    numbered || lettered || roman
}

/// Pantallas de un artículo. Con un resumen aprobado se muestra como siempre:
/// el resumen en grande y el texto oficial debajo, en una sola pantalla.
pub fn of_article(a: &LegalArticle) -> ArticleScreens {
    if a.summary_status == SummaryStatus::Approved && !a.summary.trim().is_empty() {
        return ArticleScreens { size: ArticleSize::Normal, parts: vec![a.text.clone()] };
    }
    let label = a.label();
    let heading = label.chars().count() + a.title.chars().count() + if label.is_empty() || a.title.is_empty() { 0 } else { 3 };
    let notes: Vec<&str> = a.modifications.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    split(heading, &a.text, &notes)
}

/// Reparte `text` en pantallas. `heading_chars`: largo del título que va arriba;
/// `notes`: notas que acompañan al texto en la primera pantalla.
pub fn split(heading_chars: usize, text: &str, notes: &[&str]) -> ArticleScreens {
    let paragraphs: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let whole = || paragraphs.join("\n");
    // Si todo cabe en una pantalla, con la letra más grande que lo permita.
    for size in [ArticleSize::Large, ArticleSize::Normal, ArticleSize::Compact] {
        let layout = Layout::new(size, heading_chars);
        if layout.total(&paragraphs, notes) <= layout.budget {
            return ArticleScreens { size, parts: vec![whole()] };
        }
    }
    let layout = Layout::new(ArticleSize::Normal, heading_chars);
    let mut parts: Vec<String> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut used = layout.notes(notes);
    // En cada pantalla, desde el primer numeral los renglones llevan relleno.
    let mut padded = false;

    for paragraph in paragraphs {
        let mut rest = paragraph.to_string();
        loop {
            let gap = if current.is_empty() { 0.0 } else { GAP };
            let block = starts_block(&rest);
            let pad = padded || block;
            let cost = layout.paragraph(&rest, pad);
            if used + gap + cost <= layout.budget {
                used += gap + cost;
                padded = pad;
                current.push(rest);
                break;
            }
            let lines_left = ((layout.budget - used - gap - if pad { BLOCK_PAD } else { 0.0 }) / LINE).floor();
            let fits_alone = layout.paragraph(&rest, block) <= layout.budget;
            if !current.is_empty() && (fits_alone || lines_left < MIN_SPLIT_LINES) {
                // Pasa a la pantalla siguiente. Un renglón que anuncia lo que sigue
                // («Se debe tener en cuenta:») no se queda solo al final.
                let carry = match current.last() {
                    Some(last) if current.len() > 1 && last.ends_with(':') => current.pop(),
                    _ => None,
                };
                parts.push(current.join("\n"));
                current = Vec::new();
                used = 0.0;
                padded = false;
                if let Some(c) = carry {
                    padded = starts_block(&c);
                    used = layout.paragraph(&c, padded);
                    current.push(c);
                }
                continue;
            }
            // Un párrafo más largo que una pantalla: se llena lo que queda y sigue.
            let (head, tail) = take_head(&rest, (lines_left.max(1.0) * layout.cpl) as usize);
            current.push(head);
            parts.push(current.join("\n"));
            current = Vec::new();
            used = 0.0;
            padded = false;
            if tail.is_empty() {
                break;
            }
            rest = tail;
        }
    }
    if !current.is_empty() || parts.is_empty() {
        parts.push(current.join("\n"));
    }
    ArticleScreens { size: ArticleSize::Normal, parts }
}

/// Parte un párrafo en un comienzo de hasta `max_chars` letras y el resto.
/// Corta al final de una oración si la hay en la segunda mitad; si no, entre palabras.
fn take_head(text: &str, max_chars: usize) -> (String, String) {
    let chars: Vec<char> = text.chars().collect();
    let max = max_chars.max(1);
    if chars.len() <= max {
        return (text.to_string(), String::new());
    }
    let ends_sentence = |i: usize| matches!(chars[i], '.' | ';' | '?' | '!') && chars.get(i + 1).is_some_and(|c| c.is_whitespace());
    let cut = (max / 2..max)
        .rev()
        .find(|&i| ends_sentence(i))
        .map(|i| i + 1)
        .or_else(|| (1..=max).rev().find(|&i| chars[i].is_whitespace()))
        .unwrap_or(max);
    let head: String = chars[..cut].iter().collect();
    let tail: String = chars[cut..].iter().collect();
    (head.trim_end().to_string(), tail.trim_start().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<&str> {
        text.split_whitespace().collect()
    }

    fn sentence(n: usize) -> String {
        format!("La oración número {n} explica con calma una idea sobre la seguridad en la vía y el respeto por los demás.")
    }

    #[test]
    fn un_texto_corto_va_en_una_pantalla_con_letra_grande() {
        let s = split(20, "Todo conductor debe detenerse ante la luz roja del semáforo.", &[]);
        assert_eq!(s.size, ArticleSize::Large);
        assert_eq!(s.parts, vec!["Todo conductor debe detenerse ante la luz roja del semáforo.".to_string()]);
        // Sin texto también hay una pantalla (solo el título).
        assert_eq!(split(20, "  \n ", &[]).parts, vec![String::new()]);
    }

    #[test]
    fn un_texto_mediano_cabe_en_una_pantalla_con_letra_mas_chica() {
        let normal = (1..=6).map(sentence).collect::<Vec<_>>().join("\n");
        let s = split(20, &normal, &[]);
        assert_eq!((s.size, s.parts.len()), (ArticleSize::Normal, 1));
        let compact = (1..=10).map(sentence).collect::<Vec<_>>().join("\n");
        let s = split(20, &compact, &[]);
        assert_eq!((s.size, s.parts.len()), (ArticleSize::Compact, 1));
    }

    #[test]
    fn un_texto_largo_se_reparte_sin_perder_ni_cambiar_nada() {
        let text = (1..=60).map(sentence).collect::<Vec<_>>().join("\n");
        let s = split(20, &text, &[]);
        assert_eq!(s.size, ArticleSize::Normal);
        assert!(s.parts.len() >= 3, "pantallas: {}", s.parts.len());
        assert!(s.parts.iter().all(|p| !p.trim().is_empty()));
        assert_eq!(words(&s.parts.join("\n")), words(&text));
        // Ninguna pantalla se pasa de lo que cabe.
        let layout = Layout::new(ArticleSize::Normal, 20);
        for p in &s.parts {
            let lines: Vec<&str> = p.lines().collect();
            assert!(layout.total(&lines, &[]) <= layout.budget + 0.01);
        }
        // Y todas menos la última quedan bien aprovechadas.
        for p in &s.parts[..s.parts.len() - 1] {
            let lines: Vec<&str> = p.lines().collect();
            assert!(layout.total(&lines, &[]) > layout.budget * 0.75);
        }
    }

    #[test]
    fn un_parrafo_mas_largo_que_la_pantalla_se_corta_entre_oraciones() {
        let text = (1..=45).map(sentence).collect::<Vec<_>>().join(" ");
        let s = split(20, &text, &[]);
        assert!(s.parts.len() >= 2);
        assert_eq!(words(&s.parts.join(" ")), words(&text));
        for p in &s.parts {
            assert!(p.ends_with('.'), "termina a media oración: …{}", &p[p.len().saturating_sub(40)..]);
            assert!(p.starts_with("La oración"));
        }
    }

    #[test]
    fn una_palabra_enorme_no_detiene_el_reparto() {
        let text = "x".repeat(9000);
        let s = split(20, &text, &[]);
        assert!(s.parts.len() >= 2);
        assert_eq!(s.parts.concat(), text);
    }

    #[test]
    fn el_renglon_que_anuncia_una_lista_pasa_con_ella() {
        // Seis párrafos llenan casi toda la pantalla: el renglón del anuncio cabría, la lista no.
        let mut lines: Vec<String> = (1..=6).map(sentence).collect();
        lines.push("Al conducir de noche se debe tener en cuenta:".into());
        lines.extend((7..=16).map(sentence));
        let s = split(20, &lines.join("\n"), &[]);
        assert!(s.parts.len() >= 2);
        assert!(s.parts[1].starts_with("Al conducir de noche"), "segunda pantalla: {}", s.parts[1]);
        for p in &s.parts[..s.parts.len() - 1] {
            assert!(!p.ends_with(':'), "quedó sola al final: {p}");
        }
        assert_eq!(words(&s.parts.join("\n")), words(&lines.join("\n")));
    }

    #[test]
    fn los_numerales_ocupan_mas_y_caben_menos_por_pantalla() {
        for (line, block) in [
            ("1. Sobre andenes.", true),
            ("12) En curvas.", true),
            ("1.2.1 Normas de tránsito", true),
            ("3º En puentes.", true),
            ("a) En túneles.", true),
            ("iv. En cruces.", true),
            ("- En bahías.", true),
            ("• En ciclorrutas.", true),
            ("PARÁGRAFO. Texto del parágrafo.", true),
            ("Parágrafo 2º. Otro texto.", true),
            ("Paragrafos de ejemplo no cuentan.", false),
            ("Está prohibido estacionar en los siguientes lugares:", false),
            ("2016 fue el año de la ley.", false),
            ("El conductor reduce la velocidad.", false),
            ("a", false),
            ("1.", false),
        ] {
            assert_eq!(starts_block(line), block, "{line}");
        }
        // Los mismos textos, como párrafos y como numerales: los numerales llevan relleno.
        let plain = (1..=30).map(sentence).collect::<Vec<_>>().join("\n");
        let items = (1..=30).map(|n| format!("{n}. {}", sentence(n))).collect::<Vec<_>>().join("\n");
        let (plain, items) = (split(20, &plain, &[]), split(20, &items, &[]));
        assert!(items.parts.len() > plain.parts.len(), "{} y {}", items.parts.len(), plain.parts.len());
        let layout = Layout::new(ArticleSize::Normal, 20);
        for p in items.parts.iter().chain(&plain.parts) {
            let lines: Vec<&str> = p.lines().collect();
            assert!(layout.total(&lines, &[]) <= layout.budget + 0.01);
        }
    }

    #[test]
    fn las_notas_y_un_titulo_largo_dejan_menos_sitio() {
        let text = (1..=6).map(sentence).collect::<Vec<_>>().join("\n");
        assert_eq!(split(20, &text, &[]).size, ArticleSize::Normal);
        let notes = ["Artículo modificado por el artículo 15 de la Ley 1811 de 2016.", "Parágrafo adicionado por la Ley 2251 de 2022."];
        assert_ne!(split(20, &text, &notes).size, ArticleSize::Normal);
        assert_ne!(split(120, &text, &[]).size, ArticleSize::Normal);
    }
}
