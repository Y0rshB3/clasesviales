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
fn join_lines(lines: &[String]) -> String {
    let mut out = String::new();
    for line in lines {
        let l = line.trim();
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

/// Separa el texto de una norma en artículos. El texto anterior al primer artículo
/// (considerandos, índice) se descarta. Si un número aparece dos veces (por ejemplo,
/// en el índice), se queda el texto más largo.
pub fn split_articles(text: &str) -> Vec<ArticleDraft> {
    struct Open {
        number: String,
        first: String,
        lines: Vec<String>,
        category: String,
    }
    let mut drafts: Vec<ArticleDraft> = vec![];
    let mut current: Option<Open> = None;
    let mut category = String::new();
    let mut pending_heading: Option<String> = None;
    let close = |o: Open, drafts: &mut Vec<ArticleDraft>| {
        let mut all = vec![o.first];
        all.extend(o.lines);
        let body = join_lines(&all);
        let (title, text) = split_title(&body);
        if !text.is_empty() || !title.is_empty() {
            drafts.push(ArticleDraft { number: o.number, title, text, category: o.category });
        }
    };
    for raw in text.replace('\r', "").lines() {
        let line = raw.replace('\u{a0}', " ");
        if let Some(h) = section_heading(&line) {
            pending_heading = Some(h.clone());
            category = sentence_case(&h);
            continue;
        }
        if let Some((number, rest)) = article_header(&line) {
            if let Some(o) = current.take() {
                close(o, &mut drafts);
            }
            pending_heading = None;
            current = Some(Open { number, first: rest, lines: vec![], category: category.chars().take(80).collect() });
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
            o.lines.push(line.to_string());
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
