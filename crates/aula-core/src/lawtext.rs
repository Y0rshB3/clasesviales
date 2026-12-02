//! Traer artículos desde la fuente oficial (Normativa → «Traer artículos»).
//!
//! - [`split_articles`] separa el texto de una ley o reglamento en artículos
//!   («Artículo 12.-», «ART. 12.», «Art. 12 bis.-», «Artículo 3°:», …) y toma los
//!   capítulos y títulos como categoría.
//! - [`html_to_text`] pasa una página web a texto.
//! - [`fetch`] descarga la página o el PDF que el profesor indicó, solo cuando él
//!   lo pide. No se recorren sitios ni se copia de servicios de suscripción
//!   (por ejemplo, Transiteca): el texto viene de la fuente oficial.
//!
//! Lo que se trae así queda siempre «Pendiente de validación».

use std::time::Duration;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::core::Core;
use crate::error::{AppError, AppResult};

pub const MAX_DRAFTS: usize = 3000;
const MAX_DOWNLOAD: usize = 25 * 1024 * 1024;
/// Servicios de suscripción cuyo contenido no se copia (vea el documento original del proyecto).
const BLOCKED_HOSTS: &[&str] = &["transiteca"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ArticleDraft {
    pub number: String,
    pub title: String,
    pub text: String,
    /// Capítulo o título de la ley donde está el artículo.
    pub category: String,
    /// Cómo se actualizó, una nota por línea («Artículo modificado por el artículo 15
    /// de la Ley 1811 de 2016»), tal como lo dice el texto oficial.
    #[serde(default)]
    pub modifications: String,
    /// Página del PDF donde empieza (si se trajo de un PDF).
    #[serde(default)]
    pub page: Option<u32>,
}

/// Una infracción del texto oficial (por ejemplo, «C.11. No portar…»).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct InfractionDraft {
    /// «C11».
    pub code: String,
    /// Primera oración.
    pub title: String,
    pub text: String,
    /// Multa en salarios mínimos diarios (según el encabezado del grupo).
    pub smldv: Option<f64>,
    /// Multa en UVB, si el texto la indica.
    pub uvb: Option<f64>,
    /// El texto menciona la inmovilización del vehículo.
    pub immobilization: bool,
    #[serde(default)]
    pub modifications: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FetchedLaw {
    /// `html` (texto de la página) o `pdf` (agregado a Materiales; el texto se lee en la interfaz).
    pub kind: String,
    pub url: String,
    /// Título de la página o nombre del archivo.
    pub title: String,
    pub text: String,
    pub resource_id: Option<String>,
}

// ---------------------------------------------------------------------------
// Separar artículos
// ---------------------------------------------------------------------------

const ORDINALS: &[(&str, &str)] = &[
    ("primero", "Primero"),
    ("segundo", "Segundo"),
    ("tercero", "Tercero"),
    ("cuarto", "Cuarto"),
    ("quinto", "Quinto"),
    ("sexto", "Sexto"),
    ("séptimo", "Séptimo"),
    ("septimo", "Séptimo"),
    ("octavo", "Octavo"),
    ("noveno", "Noveno"),
    ("décimo", "Décimo"),
    ("decimo", "Décimo"),
    ("único", "Único"),
    ("unico", "Único"),
];
const SUFFIXES: &[&str] = &["bis", "ter", "quáter", "quater", "quinquies", "sexies", "septies", "octies", "nonies", "decies"];
const DASHES: &[char] = &['-', '–', '—'];

/// Si la línea empieza con el encabezado de un artículo, devuelve (número, resto de la línea).
/// Las menciones dentro de una oración («según el artículo 5 de…») no cuentan: el
/// encabezado empieza con mayúscula y, después del número, viene un signo o el fin de la línea.
fn article_header(line: &str) -> Option<(String, String)> {
    let t = line.trim_start();
    if !t.starts_with('A') {
        return None;
    }
    let lower = t.to_lowercase();
    let prefix = ["artículo", "articulo", "art."].into_iter().find(|p| lower.starts_with(p))?;
    let mut rest: Vec<char> = t.chars().skip(prefix.chars().count()).collect();
    let skip_ws = |r: &mut Vec<char>| {
        while r.first().is_some_and(|c| c.is_whitespace()) {
            r.remove(0);
        }
    };
    skip_ws(&mut rest);
    // «N°», «Nº», «No.», «Nro.»
    let lower_rest: String = rest.iter().collect::<String>().to_lowercase();
    for marker in ["nro.", "n°", "nº", "no.", "n."] {
        if lower_rest.starts_with(marker) {
            rest.drain(..marker.chars().count());
            skip_ws(&mut rest);
            break;
        }
    }
    let mut number: String = rest.iter().take_while(|c| c.is_ascii_digit()).collect();
    if number.is_empty() {
        let word: String = rest.iter().take_while(|c| c.is_alphabetic()).collect();
        let (_, nice) = ORDINALS.iter().find(|(w, _)| *w == word.to_lowercase())?;
        rest.drain(..word.chars().count());
        number = nice.to_string();
    } else {
        rest.drain(..number.chars().count());
        // 3°, 3º, 3.º
        if rest.first() == Some(&'.') && matches!(rest.get(1), Some('º' | '°')) {
            rest.drain(..2);
        } else if matches!(rest.first(), Some('º' | '°')) {
            rest.remove(0);
        }
        // 45 bis, 45-A, 45A
        let mut look = rest.clone();
        if look.first().is_some_and(|c| DASHES.contains(c)) {
            look.remove(0);
        }
        skip_ws(&mut look);
        let word: String = look.iter().take_while(|c| c.is_alphabetic()).collect();
        let next = look.get(word.chars().count());
        let ends_word = next.is_none_or(|c| !c.is_alphanumeric());
        if ends_word && SUFFIXES.contains(&word.to_lowercase().as_str()) {
            number = format!("{number} {}", word.to_lowercase());
            rest = look.split_off(word.chars().count());
        } else if ends_word && word.chars().count() == 1 && word.chars().all(|c| c.is_ascii_uppercase()) {
            number = format!("{number}-{word}");
            rest = look.split_off(1);
        }
    }
    skip_ws(&mut rest);
    // Después del número: un signo o el fin de la línea.
    match rest.first() {
        None => {}
        Some(c) if matches!(c, '.' | ':' | ')') || DASHES.contains(c) => {}
        _ => return None,
    }
    let rest: String = rest.into_iter().collect();
    let rest = rest.trim_start_matches(|c: char| matches!(c, '.' | ':' | ')') || DASHES.contains(&c) || c.is_whitespace());
    Some((number, rest.to_string()))
}

/// «Objeto.- La presente ley…» → («Objeto», «La presente ley…»).
fn split_title(rest: &str) -> (String, String) {
    let rest = rest.trim();
    if let Some(pos) = rest.find('.') {
        let head = rest[..pos].trim();
        let after = &rest[pos + 1..];
        let tail = after.trim_start_matches(|c: char| DASHES.contains(&c) || c == ':' || c.is_whitespace());
        let dashed = after.trim_start().starts_with(DASHES);
        let words = head.split_whitespace().count();
        let starts_upper = head.chars().next().is_some_and(|c| c.is_uppercase());
        let short = words >= 1 && head.chars().count() <= 90 && !head.contains(',');
        if starts_upper && short && !tail.is_empty() && (dashed || words <= 6) {
            return (head.to_string(), tail.to_string());
        }
    }
    (String::new(), rest.to_string())
}

/// «CAPÍTULO III», «TÍTULO PRELIMINAR», «SECCIÓN 2ª»: devuelve la línea si es un encabezado.
fn section_heading(line: &str) -> Option<String> {
    let t = line.trim();
    if t.chars().count() > 80 {
        return None;
    }
    let label: String = t.chars().take_while(|c| c.is_alphabetic()).collect();
    let labels = ["TÍTULO", "TITULO", "CAPÍTULO", "CAPITULO", "SECCIÓN", "SECCION", "LIBRO", "PARTE"];
    labels.contains(&label.as_str()).then(|| t.to_string())
}

fn sentence_case(s: &str) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let upper_letters = s.chars().filter(|c| c.is_uppercase()).count();
    let letters = s.chars().filter(|c| c.is_alphabetic()).count().max(1);
    if upper_letters * 2 < letters {
        return s; // ya está en minúsculas normales
    }
    let lower = s.to_lowercase();
    let mut out = String::new();
    let mut first = true;
    for w in lower.split(' ') {
        if !out.is_empty() {
            out.push(' ');
        }
        // Números romanos (III, XIV) se dejan en mayúsculas.
        if w.chars().all(|c| "ivxlc".contains(c)) && !w.is_empty() && w.len() <= 6 {
            out.push_str(&w.to_uppercase());
        } else if first {
            let mut cs = w.chars();
            if let Some(c) = cs.next() {
                out.extend(c.to_uppercase());
                out.push_str(cs.as_str());
            }
        } else {
            out.push_str(w);
        }
        first = false;
    }
    out
}

fn starts_list_item(line: &str) -> bool {
    let t = line.trim_start();
    let mut cs = t.chars();
    match (cs.next(), cs.next()) {
        (Some('-' | '•' | '–' | '·'), _) => true,
        (Some(c), Some(')' | '.')) if c.is_alphanumeric() => true,
        (Some(c), Some(d)) if c.is_ascii_digit() && (d.is_ascii_digit() || d == ')' || d == '.') => {
            t.chars().skip_while(|c| c.is_ascii_digit()).next().is_some_and(|c| c == ')' || c == '.')
        }
        _ => false,
    }
}

/// Une las líneas de un artículo: los cortes de línea del PDF se vuelven espacios,
/// salvo al terminar una oración o al empezar un inciso (a), 1., -).
pub(crate) fn join_lines<S: AsRef<str>>(lines: &[S]) -> String {
    let mut out = String::new();
    for line in lines {
        let l = line.as_ref().trim();
        if l.is_empty() {
            if !out.ends_with('\n') && !out.is_empty() {
                out.push('\n');
            }
            continue;
        }
        if out.is_empty() || out.ends_with('\n') {
            out.push_str(l);
        } else if starts_list_item(l) || out.ends_with(['.', ':', ';']) {
            out.push('\n');
            out.push_str(l);
        } else if out.ends_with('-') && l.chars().next().is_some_and(|c| c.is_lowercase()) {
            out.pop(); // palabra cortada con guion al final de la línea
            out.push_str(l);
        } else {
            out.push(' ');
            out.push_str(l);
        }
    }
    let mut cleaned = String::new();
    for line in out.lines() {
        let l = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if !l.is_empty() {
            if !cleaned.is_empty() {
                cleaned.push('\n');
            }
            cleaned.push_str(&l);
        }
    }
    cleaned
}

// ---------------------------------------------------------------------------
// Notas de vigencia: «<Artículo modificado por el artículo 15 de la Ley 1811 de 2016.
// El nuevo texto es el siguiente:>», «(Modificado por el art. 4 de la Ley 1383 de 2010)».
// ---------------------------------------------------------------------------

const NOTE_VERBS: &[&str] = &["modificad", "adicionad", "derogad", "subrogad", "sustituid", "reformad", "corregid", "aclarad"];
const NOTE_STARTS: &[&str] = &[
    "artículo", "articulo", "artículos", "articulos", "art.", "arts.", "inciso", "incisos", "numeral", "numerales", "literal",
    "literales", "parágrafo", "paragrafo", "parágrafos", "aparte", "apartes", "texto", "título", "titulo", "capítulo", "capitulo",
    "modificado", "modificada", "adicionado", "adicionada", "derogado", "derogada", "subrogado", "sustituido", "reformado", "corregido",
];
const NORM_KINDS: &[&str] = &["ley", "decreto", "decreto ley", "decreto-ley", "resolución", "resolucion", "acto legislativo"];

/// ¿Menciona una norma con su número («Ley 1811», «Decreto 019 de 2012»)?
fn cites_norm(lower: &str) -> bool {
    NORM_KINDS.iter().any(|k| {
        lower.match_indices(k).any(|(i, _)| {
            let before_ok = i == 0 || !lower[..i].chars().last().is_some_and(|c| c.is_alphanumeric());
            let after = lower[i + k.len()..].trim_start();
            let after = after.trim_start_matches(|c: char| matches!(c, 'n' | 'o' | 'º' | '°' | '.' | ' '));
            before_ok && after.starts_with(|c: char| c.is_ascii_digit())
        })
    })
}

/// ¿Es una nota de cómo se actualizó la norma? `wrapped`: venía entre < > o ( ).
fn is_note(s: &str, wrapped: bool) -> bool {
    let t = s.trim().trim_start_matches(['-', '•', '·']).trim();
    let n = t.chars().count();
    if !(15..=700).contains(&n) || (!wrapped && n > 400) {
        return false;
    }
    let lower = t.to_lowercase();
    let first = lower.split_whitespace().next().unwrap_or("");
    let verb = NOTE_VERBS.iter().any(|v| lower.match_indices(v).any(|(i, _)| lower[i..].contains(" por ")));
    verb && NOTE_STARTS.contains(&first) && cites_norm(&lower)
}

/// Deja la nota corta y clara: sin signos < >, sin «El nuevo texto es el siguiente»
/// ni el título entre comillas de la ley que la modificó.
fn clean_note(s: &str) -> String {
    let mut t = s.trim().trim_matches(|c| matches!(c, '<' | '>' | '(' | ')' | '[' | ']')).trim().trim_start_matches(['-', '•', '·']).trim().to_string();
    let lower = t.to_lowercase();
    for cut in ["el nuevo texto es", "cuyo texto es", "el texto es el siguiente", "el texto modificado es", "quedará así", "quedara asi"] {
        if let Some(i) = lower.find(cut) {
            t.truncate(i);
            break;
        }
    }
    // Títulos de leyes entre comillas: ", 'por la cual se …',".
    let mut out = String::new();
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        let close = match c {
            '\'' | '‘' | '’' => Some(['\'', '’']),
            '"' | '“' | '”' => Some(['"', '”']),
            '«' => Some(['»', '»']),
            _ => None,
        };
        if let Some(ends) = close {
            let inner: String = chars.clone().take_while(|x| !ends.contains(x)).collect();
            if inner.chars().count() > 15 && chars.clone().nth(inner.chars().count()).is_some() {
                for _ in 0..=inner.chars().count() {
                    chars.next();
                }
                continue;
            }
        }
        out.push(c);
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ").replace(" ,", ",").replace(",,", ",");
    let out = out.trim().trim_end_matches(|c: char| matches!(c, '.' | ':' | ';' | ',') || c.is_whitespace()).to_string();
    let mut cs = out.chars();
    match cs.next() {
        Some(f) => f.to_uppercase().collect::<String>() + cs.as_str(),
        None => String::new(),
    }
}

/// Saca de una línea las notas entre < > o ( ). Devuelve (texto sin las notas, notas).
fn take_notes(line: &str) -> (String, Vec<String>) {
    let mut notes = vec![];
    let mut rest = String::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let close = match c {
            '<' => Some('>'),
            '(' => Some(')'),
            '[' => Some(']'),
            _ => None,
        };
        if let Some(close) = close {
            if let Some(j) = chars[i + 1..].iter().position(|&x| x == close) {
                let inner: String = chars[i + 1..i + 1 + j].iter().collect();
                if is_note(&inner, true) {
                    notes.push(clean_note(&inner));
                    i += j + 2;
                    continue;
                }
            }
        }
        rest.push(c);
        i += 1;
    }
    let rest = rest.trim();
    if notes.is_empty() && is_note(rest, false) {
        return (String::new(), vec![clean_note(rest)]);
    }
    (rest.to_string(), notes)
}

/// Clave para no repetir la misma nota (la versión con la fecha de publicación gana).
fn note_key(n: &str) -> String {
    let l = n.to_lowercase();
    let l = l.split(", publicad").next().unwrap_or(&l);
    l.split(" publicad").next().unwrap_or(l).trim().to_string()
}

fn add_note(list: &mut Vec<String>, note: String) {
    if note.is_empty() {
        return;
    }
    let key = note_key(&note);
    match list.iter().position(|n| note_key(n) == key) {
        Some(i) if list[i].chars().count() < note.chars().count() => list[i] = note,
        Some(_) => {}
        None => list.push(note),
    }
}

/// Bloques de los textos oficiales consolidados que no son el texto vigente.
#[derive(Clone, Copy, PartialEq)]
enum Editorial {
    /// «Notas de Vigencia»: de aquí se toman las notas con la fecha de publicación.
    Vigencia,
    /// Jurisprudencia, concordancias, legislación anterior (texto viejo): se omite.
    Other,
}

fn editorial_heading(line: &str) -> Option<Editorial> {
    let t = line.trim().trim_end_matches(':').trim().to_lowercase();
    if t.chars().count() > 80 {
        return None;
    }
    if t.starts_with("notas de vigencia") || t.starts_with("nota de vigencia") {
        return Some(Editorial::Vigencia);
    }
    let other = [
        "notas del editor", "nota del editor", "jurisprudencia vigencia", "jurisprudencia concordante", "jurisprudencia",
        "concordancias", "doctrina concordante", "legislación anterior", "legislacion anterior", "texto original de la",
        "texto modificado por", "texto adicionado por", "notas de la corte", "antecedentes",
    ];
    other.iter().any(|o| t.starts_with(o)).then_some(Editorial::Other)
}

/// Separa el texto de una norma en artículos. El texto anterior al primer artículo
/// (considerandos, índice) se descarta. Si un número aparece dos veces (por ejemplo,
/// en el índice), se queda el texto más largo.
pub fn split_articles(text: &str) -> Vec<ArticleDraft> {
    struct Open {
        number: String,
        page: Option<u32>,
        first: String,
        lines: Vec<String>,
        category: String,
        notes: Vec<String>,
        /// Dentro de «Notas de Vigencia», «Legislación anterior»…
        skipping: Option<Editorial>,
    }
    let mut drafts: Vec<ArticleDraft> = vec![];
    let mut current: Option<Open> = None;
    let mut category = String::new();
    let mut pending_heading: Option<String> = None;
    let mut seen: std::collections::HashSet<String> = Default::default();
    let close = |o: Open, drafts: &mut Vec<ArticleDraft>| {
        let mut all = vec![o.first];
        all.extend(o.lines);
        let body = join_lines(&all);
        let (mut title, mut text) = split_title(&body);
        // Solo el título en mayúsculas («DEROGADO.»): no hay texto.
        if title.is_empty() && !text.contains('\n') && text.chars().count() <= 90 && !text.chars().any(|c| c.is_lowercase()) {
            title = text.trim_end_matches('.').trim().to_string();
            text = String::new();
        }
        let modifications = o.notes.join("\n");
        // Artículo derogado: sin texto vigente, queda la nota.
        if text.is_empty() && o.notes.iter().any(|n| n.to_lowercase().contains("derogad")) {
            text = "Este artículo fue derogado.".into();
        }
        if !text.is_empty() || !title.is_empty() {
            drafts.push(ArticleDraft { number: o.number, title, text, category: o.category, modifications, page: o.page });
        }
    };
    // Cada página del PDF empieza con un salto de página (`\f`).
    let has_pages = text.contains('\u{c}');
    let mut page = 1u32;
    for raw in text.replace('\r', "").lines() {
        page += raw.matches('\u{c}').count() as u32;
        let line = raw.replace('\u{a0}', " ").replace('\u{c}', "");
        if let Some(h) = section_heading(&line) {
            pending_heading = Some(h.clone());
            category = sentence_case(&h);
            if let Some(o) = current.as_mut() {
                o.skipping = None;
            }
            continue;
        }
        if let Some(kind) = editorial_heading(&line) {
            if let Some(o) = current.as_mut() {
                o.skipping = Some(kind);
                continue;
            }
        }
        if let Some((number, rest)) = article_header(&line) {
            // El texto anterior de un artículo (en «Legislación anterior») repite su número: se omite.
            let legacy = current.as_ref().is_some_and(|o| o.skipping.is_some() && (o.number.eq_ignore_ascii_case(&number) || seen.contains(&number.to_lowercase())));
            if legacy {
                continue;
            }
            if let Some(o) = current.take() {
                close(o, &mut drafts);
            }
            seen.insert(number.to_lowercase());
            pending_heading = None;
            let (first, notes) = take_notes(&rest);
            let mut list = vec![];
            for n in notes {
                add_note(&mut list, n);
            }
            current = Some(Open { number, page: has_pages.then_some(page), first, lines: vec![], category: category.chars().take(80).collect(), notes: list, skipping: None });
            continue;
        }
        // Nombre del capítulo en la línea siguiente al encabezado («CAPÍTULO III» / «DE LAS SEÑALES»).
        // (Las líneas en blanco entre ambos no cuentan.)
        if pending_heading.is_some() && !line.trim().is_empty() {
            let h = pending_heading.take().unwrap_or_default();
            let name = line.trim();
            if name.chars().count() <= 120 && name.chars().filter(|c| c.is_lowercase()).count() * 3 < name.chars().count() {
                let label_words = h.split_whitespace().count();
                category = if label_words <= 3 { sentence_case(name) } else { sentence_case(&h) };
                continue;
            }
        }
        if let Some(o) = current.as_mut() {
            match o.skipping {
                // De las notas de vigencia se toman las de modificación (traen la fecha).
                Some(Editorial::Vigencia) => {
                    let t = line.trim().trim_start_matches(['-', '•', '·']).trim();
                    if is_note(t, true) {
                        add_note(&mut o.notes, clean_note(t));
                    }
                }
                Some(Editorial::Other) => {}
                None => {
                    let (rest, notes) = take_notes(&line);
                    for n in notes {
                        add_note(&mut o.notes, n);
                    }
                    if !rest.is_empty() || line.trim().is_empty() {
                        o.lines.push(rest);
                    }
                }
            }
        }
    }
    if let Some(o) = current.take() {
        close(o, &mut drafts);
    }
    // Números repetidos (índice): se queda el más largo, en el orden en que aparecen.
    let mut best: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (i, d) in drafts.iter().enumerate() {
        let key = d.number.to_lowercase();
        match best.get(&key) {
            Some(&j) if drafts[j].text.chars().count() >= d.text.chars().count() => {}
            _ => {
                best.insert(key, i);
            }
        }
    }
    let mut keep: Vec<usize> = best.into_values().collect();
    keep.sort_unstable();
    keep.into_iter().take(MAX_DRAFTS).map(|i| drafts[i].clone()).collect()
}

// ---------------------------------------------------------------------------
// Infracciones: «C. Será sancionado con multa equivalente a quince (15) salarios
// mínimos legales diarios vigentes (smldv)…» y luego «C.11. No portar…».
// ---------------------------------------------------------------------------

/// Número escrito con cifras: «(15)», «15», «52,28» o «52.28».
fn number_before(lower: &str, words: &[&str]) -> Option<f64> {
    for w in words {
        let Some(pos) = lower.find(w) else { continue };
        let before = lower[..pos].trim_end().trim_end_matches(')').trim_end();
        let digits: String = before.chars().rev().take_while(|c| c.is_ascii_digit() || *c == ',' || *c == '.').collect::<String>().chars().rev().collect();
        let digits = digits.trim_matches(|c| c == '.' || c == ',');
        if digits.is_empty() {
            continue;
        }
        // «52,28» o «52.28» con decimales; «1.000» como miles.
        let normalized = if let Some((a, b)) = digits.rsplit_once([',', '.']) {
            if b.len() == 3 && !a.is_empty() { digits.replace(['.', ','], "") } else { format!("{}.{}", a.replace(['.', ','], ""), b) }
        } else {
            digits.to_string()
        };
        if let Ok(n) = normalized.parse::<f64>() {
            return Some(n);
        }
    }
    None
}

/// «C. Será sancionado con multa…»: (letra, smldv, uvb).
fn infraction_group(line: &str) -> Option<(char, Option<f64>, Option<f64>)> {
    let t = line.trim();
    let mut cs = t.chars();
    let letter = cs.next().filter(|c| c.is_ascii_uppercase())?;
    if !matches!(cs.next(), Some('.' | ')')) || !matches!(cs.next(), Some(' ')) {
        return None;
    }
    let lower = t.to_lowercase();
    if !(lower.contains("multa") || lower.contains("salario") || lower.contains("smldv") || lower.contains("uvb")) {
        return None;
    }
    let smldv = number_before(&lower, &["salarios mínimos", "salarios minimos", "salario mínimo", "salario minimo", "smldv"]);
    let uvb = number_before(&lower, &["unidades de valor básico", "unidades de valor basico", "uvb"]);
    Some((letter, smldv, uvb))
}

/// «C.11. No portar…», «C11. …», «C.11 …» → («C11», texto).
fn infraction_code(line: &str) -> Option<(String, String)> {
    let t = line.trim();
    let mut cs = t.char_indices().peekable();
    let (_, letter) = cs.next().filter(|(_, c)| c.is_ascii_uppercase())?;
    if cs.peek().is_some_and(|(_, c)| *c == '.') {
        cs.next();
    }
    if cs.peek().is_some_and(|(_, c)| *c == ' ') {
        cs.next();
    }
    let mut digits = String::new();
    while let Some(&(_, c)) = cs.peek() {
        if c.is_ascii_digit() && digits.len() < 2 {
            digits.push(c);
            cs.next();
        } else {
            break;
        }
    }
    if digits.is_empty() {
        return None;
    }
    // Después del número: punto, paréntesis o guion, y un espacio.
    let rest_start = cs.peek().map(|(i, _)| *i).unwrap_or(t.len());
    let rest = &t[rest_start..];
    let rest = rest.strip_prefix(['.', ')', '-', '–']).unwrap_or(rest);
    if !rest.starts_with(' ') {
        return None;
    }
    let text = rest.trim();
    (!text.is_empty()).then(|| (format!("{letter}{}", digits.trim_start_matches('0').to_string().max(if digits.chars().all(|c| c == '0') { "0".into() } else { String::new() })), text.to_string()))
}

fn first_sentence(text: &str) -> String {
    let t = text.lines().next().unwrap_or("").trim();
    let mut end = t.len();
    for (i, c) in t.char_indices() {
        if c == ':' || (c == '.' && t[i + 1..].starts_with(' ') && t[i + 1..].trim_start().starts_with(|x: char| x.is_uppercase())) {
            end = i + c.len_utf8();
            break;
        }
    }
    t[..end].trim().chars().take(300).collect()
}

/// Separa las infracciones del texto oficial (por lo general, el artículo de las multas).
pub fn split_infractions(text: &str) -> Vec<InfractionDraft> {
    struct Open {
        code: String,
        lines: Vec<String>,
        smldv: Option<f64>,
        uvb: Option<f64>,
        notes: Vec<String>,
    }
    let mut out: Vec<InfractionDraft> = vec![];
    let mut group: Option<(char, Option<f64>, Option<f64>)> = None;
    let mut current: Option<Open> = None;
    let mut skipping = false;
    let close = |o: Open, out: &mut Vec<InfractionDraft>| {
        let text = join_lines(&o.lines);
        if text.is_empty() || out.iter().any(|d| d.code == o.code) {
            return; // la primera vez es el texto vigente; después viene el anterior
        }
        let lower = text.to_lowercase();
        out.push(InfractionDraft {
            title: first_sentence(&text),
            immobilization: lower.contains("inmoviliz"),
            code: o.code,
            text,
            smldv: o.smldv,
            uvb: o.uvb,
            modifications: o.notes.join("\n"),
        });
    };
    for raw in text.replace('\r', "").lines() {
        let line = raw.replace('\u{a0}', " ");
        if editorial_heading(&line).is_some() {
            if let Some(o) = current.take() {
                close(o, &mut out);
            }
            skipping = true;
            continue;
        }
        if section_heading(&line).is_some() || article_header(&line).is_some() {
            if let Some(o) = current.take() {
                close(o, &mut out);
            }
            skipping = false;
            group = None;
            continue;
        }
        if skipping {
            continue;
        }
        let (clean, notes) = take_notes(&line);
        if let Some(g) = infraction_group(&clean) {
            if let Some(o) = current.take() {
                close(o, &mut out);
            }
            group = Some(g);
            continue;
        }
        if let Some((code, rest)) = infraction_code(&clean) {
            if let Some(o) = current.take() {
                close(o, &mut out);
            }
            // Solo códigos del grupo en curso («C.11» dentro del grupo C).
            if group.is_some_and(|(l, _, _)| code.starts_with(l)) {
                let (_, smldv, uvb) = group.unwrap();
                let mut list = vec![];
                for n in notes {
                    add_note(&mut list, n);
                }
                current = Some(Open { code, lines: vec![rest], smldv, uvb, notes: list });
            }
            continue;
        }
        if let Some(o) = current.as_mut() {
            for n in notes {
                add_note(&mut o.notes, n);
            }
            o.lines.push(clean);
        }
    }
    if let Some(o) = current.take() {
        close(o, &mut out);
    }
    out.truncate(MAX_DRAFTS);
    out
}

// ---------------------------------------------------------------------------
// Páginas web
// ---------------------------------------------------------------------------

fn decode_entity(name: &str) -> Option<String> {
    let named = match name {
        "nbsp" => " ",
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "aacute" => "á",
        "eacute" => "é",
        "iacute" => "í",
        "oacute" => "ó",
        "uacute" => "ú",
        "Aacute" => "Á",
        "Eacute" => "É",
        "Iacute" => "Í",
        "Oacute" => "Ó",
        "Uacute" => "Ú",
        "ntilde" => "ñ",
        "Ntilde" => "Ñ",
        "uuml" => "ü",
        "Uuml" => "Ü",
        "ordm" => "º",
        "ordf" => "ª",
        "deg" => "°",
        "laquo" => "«",
        "raquo" => "»",
        "ndash" => "–",
        "mdash" => "—",
        "hellip" => "…",
        "iexcl" => "¡",
        "iquest" => "¿",
        "ldquo" => "“",
        "rdquo" => "”",
        "lsquo" => "‘",
        "rsquo" => "’",
        "middot" => "·",
        "sect" => "§",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.to_string());
    }
    let code = if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
        u32::from_str_radix(hex, 16).ok()?
    } else {
        name.strip_prefix('#')?.parse().ok()?
    };
    char::from_u32(code).map(|c| c.to_string())
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find(';').filter(|&j| j <= 10).and_then(|j| decode_entity(&after[..j]).map(|d| (j, d))) {
            Some((j, d)) => {
                out.push_str(&d);
                rest = &after[j + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

const BLOCK_TAGS: &[&str] = &[
    "p", "div", "br", "li", "tr", "td", "th", "h1", "h2", "h3", "h4", "h5", "h6", "section", "article", "table", "ul", "ol",
    "blockquote", "pre", "hr", "dd", "dt", "header", "footer", "main", "center",
];
const SKIP_TAGS: &[&str] = &["script", "style", "head", "noscript", "template", "svg", "nav"];

/// Pasa una página web a texto: devuelve (título, texto).
pub fn html_to_text(html: &str) -> (String, String) {
    let lower = html.to_lowercase();
    let title = lower
        .find("<title")
        .and_then(|i| lower[i..].find('>').map(|j| i + j + 1))
        .and_then(|start| lower[start..].find("</title").map(|end| &html[start..start + end]))
        .map(|t| decode_entities(t).split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default();
    let mut out = String::with_capacity(html.len() / 2);
    let mut i = 0;
    let bytes = html.as_bytes();
    while i < html.len() {
        if bytes[i] == b'<' {
            if lower[i..].starts_with("<!--") {
                i = lower[i..].find("-->").map(|j| i + j + 3).unwrap_or(html.len());
                continue;
            }
            let end = match lower[i..].find('>') {
                Some(j) => i + j + 1,
                None => break,
            };
            let tag = &lower[i + 1..end - 1];
            let closing = tag.starts_with('/');
            let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            if !closing && SKIP_TAGS.contains(&name.as_str()) {
                let close = format!("</{name}");
                i = lower[end..].find(&close).map(|j| end + j).and_then(|k| lower[k..].find('>').map(|m| k + m + 1)).unwrap_or(html.len());
                continue;
            }
            if BLOCK_TAGS.contains(&name.as_str()) {
                out.push('\n');
            }
            i = end;
        } else {
            let next = html[i..].find('<').map(|j| i + j).unwrap_or(html.len());
            out.push_str(&html[i..next]);
            i = next;
        }
    }
    let text = decode_entities(&out);
    let mut lines: Vec<String> = vec![];
    for l in text.lines() {
        let l = l.split_whitespace().collect::<Vec<_>>().join(" ");
        if l.is_empty() && lines.last().is_none_or(|x| x.is_empty()) {
            continue;
        }
        lines.push(l);
    }
    (title, lines.join("\n").trim().to_string())
}

// ---------------------------------------------------------------------------
// Descarga
// ---------------------------------------------------------------------------

fn check_url(url: &str) -> AppResult<reqwest::Url> {
    let u = reqwest::Url::parse(url.trim()).map_err(|_| AppError::user("Pegue la dirección completa de la página (empieza por https://)."))?;
    if !matches!(u.scheme(), "http" | "https") {
        return Err(AppError::user("La dirección debe empezar por https:// o http://."));
    }
    let host = u.host_str().unwrap_or("").to_lowercase();
    if BLOCKED_HOSTS.iter().any(|b| host.contains(b)) {
        return Err(AppError::user(
            "Aula Digital no copia contenido de Transiteca ni de otros servicios de suscripción. \
             Use la fuente oficial: la gaceta o registro oficial, el congreso o el ministerio de transporte.",
        ));
    }
    Ok(u)
}

/// Equipos de la red local (intranet del colegio o este mismo equipo): sin proxy.
fn is_local(u: &reqwest::Url) -> bool {
    let host = u.host_str().unwrap_or("").trim_matches(['[', ']']);
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Ok(std::net::IpAddr::V6(ip)) => ip.is_loopback(),
        Err(_) => host == "localhost",
    }
}

fn file_name_from(u: &reqwest::Url) -> String {
    let last = u.path_segments().and_then(|mut s| s.next_back()).unwrap_or("").to_string();
    // %20 y compañía
    let mut bytes = vec![];
    let raw = last.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' && i + 2 < raw.len() {
            if let Some(b) = std::str::from_utf8(&raw[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                bytes.push(b);
                i += 3;
                continue;
            }
        }
        bytes.push(raw[i]);
        i += 1;
    }
    let name = String::from_utf8_lossy(&bytes).replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], " ");
    let name = name.trim().to_string();
    if name.is_empty() || name == ".pdf" {
        "Documento oficial.pdf".into()
    } else if name.to_lowercase().ends_with(".pdf") {
        name
    } else {
        format!("{name}.pdf")
    }
}

/// Descarga la página o el PDF que indicó el profesor (solo cuando él lo pide).
pub async fn fetch(core: &Core, url: &str) -> AppResult<FetchedLaw> {
    let u = check_url(url)?;
    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(45))
        .connect_timeout(Duration::from_secs(10))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AulaDigital/0.1");
    if is_local(&u) {
        builder = builder.no_proxy();
    }
    let client = builder.build().map_err(|_| AppError::user("No se pudo preparar la conexión."))?;
    let mut resp = client.get(u.clone()).send().await.map_err(|e| {
        if e.is_timeout() {
            AppError::user("La página tardó demasiado en responder. Inténtelo de nuevo.")
        } else {
            AppError::user("No se pudo abrir la página. Revise la conexión a Internet y la dirección.")
        }
    })?;
    if !resp.status().is_success() {
        return Err(AppError::user(format!(
            "La página respondió con un error ({}). Revise que la dirección sea correcta.",
            resp.status().as_u16()
        )));
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();
    if resp.content_length().is_some_and(|n| n as usize > MAX_DOWNLOAD) {
        return Err(AppError::user("El documento es demasiado grande (más de 25 MB)."));
    }
    let mut body: Vec<u8> = vec![];
    while let Some(chunk) = resp.chunk().await.map_err(|_| AppError::user("Se cortó la descarga. Inténtelo de nuevo."))? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_DOWNLOAD {
            return Err(AppError::user("El documento es demasiado grande (más de 25 MB)."));
        }
    }
    let final_url = resp.url().to_string();

    if content_type.contains("pdf") || body.starts_with(b"%PDF") {
        // El PDF se guarda en Materiales (también se puede proyectar) y su texto se lee en la interfaz.
        let work = std::path::absolute(core.paths().data_dir.join("temporal").join(crate::util::new_id()))?;
        std::fs::create_dir_all(&work)?;
        let path = work.join(file_name_from(&u));
        std::fs::write(&path, &body)?;
        let c = core.clone();
        let p = path.to_string_lossy().to_string();
        let results = tokio::task::spawn_blocking(move || crate::api::import_files(&c, &[p], None))
            .await
            .map_err(|_| AppError::user("No se pudo guardar el PDF."))?;
        let _ = std::fs::remove_dir_all(&work);
        let r = results.into_iter().next().ok_or_else(|| AppError::user("No se pudo guardar el PDF."))?;
        let res = r.resource.ok_or_else(|| AppError::user(r.error.unwrap_or_else(|| "No se pudo guardar el PDF.".into())))?;
        return Ok(FetchedLaw { kind: "pdf".into(), url: final_url, title: res.title.clone(), text: String::new(), resource_id: Some(res.id) });
    }

    // Texto: UTF-8 o, si no lo es, Latin-1 (sitios antiguos).
    let text = match String::from_utf8(body) {
        Ok(s) => s,
        Err(e) => e.into_bytes().iter().map(|&b| b as char).collect(),
    };
    let (title, text) = if content_type.contains("html") || text.trim_start().starts_with('<') {
        html_to_text(&text)
    } else {
        (String::new(), text)
    };
    if text.trim().is_empty() {
        return Err(AppError::user("La página no tiene texto que se pueda leer. Pruebe con el PDF oficial."));
    }
    Ok(FetchedLaw { kind: "html".into(), url: final_url, title, text, resource_id: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Textos de prueba inventados: no son normativa real.
    const SAMPLE: &str = "LEY DE PRUEBA\n\
Considerando que…\n\
TÍTULO I\n\
DISPOSICIONES GENERALES\n\
Artículo 1.- Objeto.- La presente ley regula el tránsito\n\
de prueba en la ciudad de ejem-\n\
plo.\n\
Art. 2.- Las señales de prueba se clasifican en:\n\
a) reglamentarias;\n\
b) preventivas.\n\
Según el artículo 1 de esta ley, todo es de ejemplo.\n\
CAPÍTULO II\n\
DE LAS SEÑALES\n\
ARTÍCULO 3. Señales luminosas. El semáforo de prueba tiene tres luces.\n\
Artículo 3 bis.- Texto agregado de prueba.\n\
Artículo 4°: Texto con grado.\n\
Artículo 5 de la presente ley no es un encabezado.\n\
Artículo único. Disposición final de prueba.\n";

    #[test]
    fn splits_articles_with_titles_and_chapters() {
        let a = split_articles(SAMPLE);
        let numbers: Vec<&str> = a.iter().map(|d| d.number.as_str()).collect();
        assert_eq!(numbers, vec!["1", "2", "3", "3 bis", "4", "Único"]);
        assert_eq!(a[0].title, "Objeto");
        assert_eq!(a[0].text, "La presente ley regula el tránsito de prueba en la ciudad de ejemplo.");
        assert_eq!(a[0].category, "Disposiciones generales");
        assert_eq!(a[1].title, "", "una oración no es un título");
        assert!(a[1].text.contains("clasifican en:\na) reglamentarias;\nb) preventivas."), "{:?}", a[1].text);
        assert!(a[1].text.contains("Según el artículo 1"), "las menciones no cortan el artículo");
        assert_eq!(a[2].title, "Señales luminosas");
        assert_eq!(a[2].category, "De las señales");
        assert!(a[4].text.contains("Artículo 5 de la presente ley"), "sin signo después del número no es encabezado");
        assert_eq!(a[5].text, "Disposición final de prueba.");
    }

    #[test]
    fn chapter_name_after_a_blank_line() {
        let a = split_articles("CAPÍTULO IV\n\nDE LOS PEATONES\n\nArt. 9.- Texto de prueba.\n");
        assert_eq!(a[0].category, "De los peatones");
    }

    #[test]
    fn index_entries_are_replaced_by_the_full_article() {
        let text = "ÍNDICE\nArt. 1.- Objeto\nArt. 2.- Ámbito\nArt. 1.- Objeto.- Texto completo del primer artículo de prueba.\nArt. 2.- Ámbito.- Texto completo del segundo.\n";
        let a = split_articles(text);
        assert_eq!(a.len(), 2);
        assert!(a[0].text.starts_with("Texto completo del primer"));
        assert_eq!(a[1].title, "Ámbito");
    }

    // Formato de los textos oficiales consolidados (notas de vigencia, texto anterior).
    // Textos inventados para la prueba: no son normativa real.
    const CONSOLIDATED: &str = "CAPÍTULO VIII\n\
ESTACIONAMIENTO DE PRUEBA\n\
ARTÍCULO 76. LUGARES PROHIBIDOS DE PRUEBA. <Artículo modificado por el artículo 15 de la Ley 9999 de 2016. El nuevo texto es el siguiente:> Está prohibido estacionar en los siguientes lugares de prueba:\n\
1. Sobre andenes de prueba.\n\
2. En vías de prueba, o dentro de un cruce.\n\
<Numeral adicionado por el artículo 4 de la Ley 8888 de 2010>\n\
3. En curvas de prueba.\n\
PARÁGRAFO 1o. Texto del parágrafo de prueba.\n\
Notas de Vigencia\n\
- Artículo modificado por el artículo 15 de la Ley 9999 de 2016, 'por la cual se modifica el código de prueba de ejemplo', publicada en el Diario Oficial No. 12.345 de 21 de octubre de 2016.\n\
Jurisprudencia Vigencia\n\
Corte de prueba: - Artículo declarado EXEQUIBLE por la Corte mediante Sentencia C-000-03.\n\
Legislación Anterior\n\
Texto original de la Ley 7777 de 2002:\n\
ARTÍCULO 76. LUGARES PROHIBIDOS DE PRUEBA. Texto viejo de prueba que ya no rige y que es mucho más largo que el texto vigente para que se note si se cuela en el resultado final.\n\
ARTÍCULO 77. OTRO DE PRUEBA. (Modificado por el art. 2 de la Ley 6666 de 2020) Texto vigente del setenta y siete.\n\
ARTÍCULO 78. DEROGADO DE PRUEBA. <Artículo derogado por el artículo 5 de la Ley 5555 de 2021>\n";

    #[test]
    fn official_consolidated_text_keeps_how_it_was_updated() {
        let a = split_articles(CONSOLIDATED);
        let numbers: Vec<&str> = a.iter().map(|d| d.number.as_str()).collect();
        assert_eq!(numbers, vec!["76", "77", "78"]);
        let a76 = &a[0];
        assert_eq!(a76.title, "LUGARES PROHIBIDOS DE PRUEBA");
        assert_eq!(a76.category, "Estacionamiento de prueba");
        assert!(a76.text.starts_with("Está prohibido estacionar"), "sin la nota: {}", a76.text);
        assert!(a76.text.contains("\n1. Sobre andenes de prueba.\n2. En vías de prueba"), "{}", a76.text);
        assert!(a76.text.contains("\nPARÁGRAFO 1o. Texto del parágrafo de prueba."));
        assert!(!a76.text.contains("Texto viejo") && !a76.text.contains("EXEQUIBLE") && !a76.text.contains("Notas de Vigencia"), "{}", a76.text);
        // La nota se queda con la fecha de publicación y sin el título de la ley entre comillas.
        assert_eq!(
            a76.modifications,
            "Artículo modificado por el artículo 15 de la Ley 9999 de 2016, publicada en el Diario Oficial No. 12.345 de 21 de octubre de 2016\n\
             Numeral adicionado por el artículo 4 de la Ley 8888 de 2010"
        );
        assert_eq!(a[1].modifications, "Modificado por el art. 2 de la Ley 6666 de 2020");
        assert_eq!(a[1].text, "Texto vigente del setenta y siete.");
        assert_eq!(a[2].text, "Este artículo fue derogado.");
        assert_eq!(a[2].modifications, "Artículo derogado por el artículo 5 de la Ley 5555 de 2021");
        // Una oración que menciona una ley no es una nota.
        let b = split_articles("Artículo 1.- Objeto.- Lo modificado por el conductor se rige por la Ley 1 de 2000.\n");
        assert_eq!(b[0].modifications, "");
    }

    #[test]
    fn infractions_with_fines_and_immobilization() {
        let text = "ARTÍCULO 131. MULTAS DE PRUEBA. <Artículo modificado por el artículo 21 de la Ley 4444 de 2010> Los infractores serán sancionados así:\n\
A. Será sancionado con multa equivalente a cuatro (4) salarios mínimos legales diarios vigentes (smldv) el conductor de prueba que incurra en:\n\
A.1. No transitar por la derecha de la vía de prueba.\n\
A.2. Agarrarse de otro vehículo de prueba en circulación.\n\
C. Será sancionado con multa equivalente a quince (15) salarios mínimos legales diarios vigentes (smldv) el conductor de prueba que incurra en:\n\
C.11. No portar el equipo de prevención y seguridad de prueba\n\
establecido en este código.\n\
C.35. No realizar la revisión de prueba. Además el vehículo será inmovilizado.\n\
D. Será sancionado con multa equivalente a 52,28 UVB el conductor de prueba que incurra en:\n\
D.1. Guiar un vehículo de prueba sin licencia.\n\
Legislación Anterior\n\
C.11. Texto viejo de prueba que no rige.\n\
ARTÍCULO 132. OTRO. Texto.\n";
        let inf = split_infractions(text);
        let codes: Vec<&str> = inf.iter().map(|i| i.code.as_str()).collect();
        assert_eq!(codes, vec!["A1", "A2", "C11", "C35", "D1"]);
        assert_eq!(inf[0].smldv, Some(4.0));
        assert_eq!(inf[2].smldv, Some(15.0));
        assert_eq!(inf[2].text, "No portar el equipo de prevención y seguridad de prueba establecido en este código.");
        assert_eq!(inf[2].title, "No portar el equipo de prevención y seguridad de prueba establecido en este código.");
        assert!(!inf[2].immobilization);
        assert!(inf[3].immobilization, "«será inmovilizado»");
        assert_eq!(inf[3].title, "No realizar la revisión de prueba.");
        assert_eq!(inf[4].uvb, Some(52.28));
        assert_eq!(inf[4].smldv, None);
        // Sin encabezado de grupo no hay infracciones (los numerales «1.» de otros artículos no cuentan).
        assert!(split_infractions(CONSOLIDATED).is_empty());
    }

    #[test]
    fn web_pages_become_text() {
        let html = "<html><head><title>Ley de prueba &ndash; Registro</title><style>p{color:red}</style></head>\
            <body><nav>Menú</nav><script>var x = '<p>no</p>';</script><!-- comentario -->\
            <h1>Ley de prueba</h1><p>Art&iacute;culo 1.- Objeto.- El tr&aacute;nsito&nbsp;de prueba.</p>\
            <p>Art. 2.- Se&ntilde;ales &#8220;de ejemplo&#8221; &#x26; m&aacute;s.</p></body></html>";
        let (title, text) = html_to_text(html);
        assert_eq!(title, "Ley de prueba – Registro");
        assert!(!text.contains("color:red") && !text.contains("var x") && !text.contains("Menú") && !text.contains("comentario"));
        let a = split_articles(&text);
        assert_eq!(a.len(), 2, "{text}");
        assert_eq!(a[0].text, "El tránsito de prueba.");
        assert_eq!(a[1].text, "Señales “de ejemplo” & más.");
    }

    #[test]
    fn blocked_and_invalid_urls() {
        assert!(check_url("https://www.transiteca.com/ley").unwrap_err().to_string().contains("Transiteca"));
        assert!(check_url("ftp://ejemplo.org/ley.pdf").is_err());
        assert!(check_url("ley de tránsito").is_err());
        assert!(check_url("https://www.registro-oficial.example/ley.pdf").is_ok());
        assert!(is_local(&reqwest::Url::parse("http://127.0.0.1:8080/x").unwrap()));
        assert!(!is_local(&reqwest::Url::parse("https://ejemplo.org/x").unwrap()));
        assert_eq!(file_name_from(&reqwest::Url::parse("https://e.org/docs/Ley%20de%20tr%C3%A1nsito.pdf").unwrap()), "Ley de tránsito.pdf");
        assert_eq!(file_name_from(&reqwest::Url::parse("https://e.org/").unwrap()), "Documento oficial.pdf");
    }
}
