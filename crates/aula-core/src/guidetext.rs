//! Guías y manuales organizados por secciones numeradas («1.2.1. La licencia de
//! tránsito»), como el «Manual de referencia para la conducción de vehículos» del
//! Ministerio de Transporte y la ANSV.
//!
//! El índice (la tabla de contenido) dice qué secciones hay y cómo se llaman; luego
//! se busca cada una en el texto, en orden. El texto no se cambia: solo se quitan los
//! números de página y los números sueltos que el PDF deja separados de sus listas.
//! Si el documento no tiene índice, se buscan los títulos numerados en el texto.
//!
//! El texto del PDF llega con un salto de página (`\f`) entre una página y la siguiente
//! (vea `shared/pdf.ts`): así cada sección sabe en qué página empieza.
//!
//! Cada sección queda bajo su grupo del índice («2.1.2. Normas de tránsito»), aunque ese
//! título no tenga texto propio: es como el profesor encuentra los temas del manual.

use crate::lawtext::{join_lines, ArticleDraft, MAX_DRAFTS};

#[derive(Debug, Clone)]
struct Entry {
    /// `[1, 2, 1]` para «1.2.1»; vacío para «Presentación», «Glosario»…
    number: Vec<u32>,
    title: String,
}

impl Entry {
    fn label(&self) -> String {
        self.number.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(".")
    }
}

/// Minúsculas, sin tildes y solo letras y números: para comparar títulos.
fn norm(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter_map(|c| {
            let c = match c {
                'á' | 'à' | 'ä' | 'â' => 'a',
                'é' | 'è' | 'ë' | 'ê' => 'e',
                'í' | 'ì' | 'ï' | 'î' => 'i',
                'ó' | 'ò' | 'ö' | 'ô' => 'o',
                'ú' | 'ù' | 'ü' | 'û' => 'u',
                'ñ' => 'n',
                c => c,
            };
            c.is_alphanumeric().then_some(c)
        })
        .collect()
}

/// «1.2.1.» o «1.2.1» → `[1, 2, 1]`.
fn parse_number(s: &str) -> Option<Vec<u32>> {
    let s = s.strip_suffix('.').unwrap_or(s);
    if s.is_empty() {
        return None;
    }
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() > 6 {
        return None;
    }
    parts.iter().map(|p| if (1..=2).contains(&p.len()) && p.chars().all(|c| c.is_ascii_digit()) { p.parse().ok() } else { None }).collect()
}

/// ¿`next` puede venir después de `prev` en un índice? (1.2 → 1.2.1, 1.3 o 2).
fn is_successor(prev: &[u32], next: &[u32]) -> bool {
    if prev.is_empty() {
        return next.iter().all(|&n| n <= 1);
    }
    if next.len() == prev.len() + 1 && next[..prev.len()] == *prev && next[prev.len()] == 1 {
        return true;
    }
    (0..prev.len()).any(|k| next.len() == k + 1 && next[..k] == prev[..k] && next[k] == prev[k] + 1)
}

fn clean(line: &str) -> &str {
    line.trim_matches(|c: char| c.is_whitespace())
}

/// Quita del final los puntos guía y el número de página («…… 14»).
fn strip_page(title: &str) -> &str {
    let t = title.trim_end();
    let digits = t.chars().rev().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits > 4 || digits == t.chars().count() {
        return t;
    }
    let cut = &t[..t.len() - digits];
    let before = cut.trim_end_matches(|c: char| c == '.' || c == '…' || c == '·' || c == '_' || c.is_whitespace());
    // Solo si había puntos guía o un espacio amplio antes del número.
    let gap = &cut[before.len()..];
    if gap.contains("..") || gap.contains('…') || gap.contains("  ") || gap.contains('\t') {
        before
    } else {
        t
    }
}

fn is_page_number(line: &str) -> bool {
    let t = clean(line);
    !t.is_empty() && t.len() <= 4 && t.chars().all(|c| c.is_ascii_digit())
}

/// Encabezados del propio índice («CONTENIDO», «Tablas»…), que no son secciones.
fn is_index_word(line: &str) -> bool {
    matches!(
        norm(line).as_str(),
        "contenido" | "indice" | "tabladecontenido" | "tabladecontenidos" | "contenidos" | "tablas" | "graficas" | "figuras" | "ilustraciones" | "cuadros"
    )
}

/// Una línea del índice o un título: «1.2.1. La licencia de tránsito …… 11».
fn numbered_title(line: &str) -> Option<(Vec<u32>, String)> {
    let t = clean(line);
    let head: String = t.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let number = parse_number(&head)?;
    // «1.» lleva punto; «1.2.1» puede no llevarlo.
    if !head.ends_with('.') && number.len() < 2 {
        return None;
    }
    let rest = &t[head.len()..];
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let title = strip_page(rest.trim());
    let first = title.chars().next()?;
    if !first.is_alphabetic() || title.chars().count() > 200 || title.ends_with(['.', ';', ',']) {
        return None;
    }
    Some((number, title.split_whitespace().collect::<Vec<_>>().join(" ")))
}

/// Un título sin número en el índice («Presentación», «Glosario»).
fn plain_title(line: &str) -> Option<String> {
    let t = strip_page(clean(line));
    let first = t.chars().next()?;
    if !first.is_alphabetic() || t.chars().count() > 150 || t.ends_with(['.', ';', ',', ':']) || is_index_word(t) {
        return None;
    }
    Some(t.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// El índice: dónde termina y sus secciones.
fn find_index(lines: &[&str]) -> Option<(usize, Vec<Entry>)> {
    let mut i = 0;
    while i < lines.len() {
        let Some((number, title)) = numbered_title(lines[i]) else {
            i += 1;
            continue;
        };
        if !is_successor(&[], &number) {
            i += 1;
            continue;
        }
        // Una serie de títulos numerados seguidos, con números de página o
        // líneas en blanco entre medio.
        let mut run: Vec<(usize, Entry)> = vec![(i, Entry { number, title })];
        let mut j = i + 1;
        let mut text_gap = 0; // líneas de texto seguidas desde el último título
        let mut other_lines = 0; // líneas de texto entre títulos, en total
        let mut pieces = 0; // líneas que continúan el título anterior
        let mut glued = true; // la línea anterior era un título o su continuación
        while j < lines.len() {
            let l = lines[j];
            if let Some((n, t)) = numbered_title(l) {
                if is_successor(&run.last().unwrap().1.number, &n) {
                    run.push((j, Entry { number: n, title: t }));
                    // Solo cuentan las líneas de texto que quedaron entre dos títulos.
                    other_lines += text_gap;
                    text_gap = 0;
                    pieces = 0;
                    glued = true;
                    j += 1;
                    continue;
                }
                break;
            }
            let t = clean(l);
            if t.is_empty() || is_page_number(l) {
                glued = false;
            } else if glued && pieces < 2 && !is_index_word(l) && t.chars().count() <= 150 && !t.ends_with(['.', ';', ',']) && !l.contains('\u{c}') {
                // Título partido en dos líneas: se une al anterior (salvo después del último).
                let piece = strip_page(t).to_string();
                run.last_mut().unwrap().1.title.push_str(&format!(" {piece}"));
                pieces += 1;
            } else {
                glued = false;
                text_gap += 1;
                if text_gap > 3 {
                    break;
                }
            }
            j += 1;
        }
        let multi = run.iter().any(|(_, e)| e.number.len() > 1);
        // Un índice es casi solo títulos (no párrafos entre medio).
        if run.len() >= 4 && multi && other_lines * 2 <= run.len() {
            let first = run[0].0;
            let last = run.last().unwrap().0;
            // Lo que se unió al último título en realidad son títulos sin número
            // («Glosario», «Referencias»): se vuelve a leer.
            let mut entries: Vec<Entry> = run.into_iter().map(|(_, e)| e).collect();
            if let Some(e) = entries.last_mut() {
                if let Some((_, t)) = numbered_title(lines[last]) {
                    e.title = t;
                }
            }
            let mut end = last;
            let mut k = last + 1;
            let mut trailing = vec![];
            while k < lines.len() && trailing.len() < 4 {
                let l = lines[k];
                if clean(l).is_empty() {
                    k += 1;
                    continue;
                }
                if l.contains('\u{c}') || is_page_number(l) || is_index_word(l) {
                    break;
                }
                match plain_title(l) {
                    Some(t) if !t.starts_with(char::is_lowercase) => {
                        trailing.push(Entry { number: vec![], title: t });
                        end = k;
                    }
                    _ => break,
                }
                k += 1;
            }
            // Títulos sin número antes del primero («Presentación»).
            let mut leading = vec![];
            let mut k = first;
            while k > 0 && leading.len() < 4 {
                if lines[k].contains('\u{c}') {
                    break; // comienzo de la página del índice
                }
                k -= 1;
                let l = lines[k];
                if clean(l).is_empty() {
                    continue;
                }
                if is_index_word(l) || is_page_number(l) {
                    break;
                }
                match plain_title(l) {
                    Some(t) => leading.insert(0, Entry { number: vec![], title: t }),
                    None => break,
                }
            }
            leading.extend(entries);
            leading.extend(trailing);
            strip_spaced_pages(&mut leading);
            return Some((end + 1, leading));
        }
        i += 1;
    }
    None
}

/// «La licencia 4»: si casi todos los títulos del índice terminan en un número corto,
/// ese número es la página (sin puntos guía) y se quita. «Ley 769 de 2002» no se toca.
fn strip_spaced_pages(entries: &mut [Entry]) {
    let page_at_end = |t: &str| {
        let (head, last) = t.rsplit_once(' ')?;
        (!head.is_empty() && (1..=3).contains(&last.len()) && last.chars().all(|c| c.is_ascii_digit())).then(|| head.trim_end().len())
    };
    let with = entries.iter().filter(|e| page_at_end(&e.title).is_some()).count();
    if with * 10 >= entries.len() * 6 {
        for e in entries.iter_mut() {
            if let Some(n) = page_at_end(&e.title) {
                e.title.truncate(n);
            }
        }
    }
}

/// Si la línea tiene el número de la sección como título, ¿cómo?
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    /// «1.2.5.» solo en la línea.
    Alone,
    /// «Las placas1.2.3.» (el PDF pone el número después del título).
    After,
    /// «1.2.3. Las placas».
    Before,
}

fn number_mark(line: &str, label: &str) -> Option<Mark> {
    let t = clean(line);
    let dotted = format!("{label}.");
    if t == dotted || (label.contains('.') && t == label) {
        return Some(Mark::Alone);
    }
    if let Some(head) = t.strip_suffix(&dotted) {
        // Que no sea parte de un número más largo («2.1.1.» termina en «1.1.»), pero
        // sí «Equipo de prevención.2.1.4.4.» (con el punto del título).
        let mut back = head.chars().rev();
        let ok = match back.next() {
            Some(c) if c.is_alphabetic() || c == ')' || c == ' ' => true,
            Some('.') => back.next().is_some_and(|c| c.is_alphabetic() || c == ')'),
            _ => false,
        };
        if ok {
            return Some(Mark::After);
        }
    }
    if let Some(rest) = t.strip_prefix(&dotted).or_else(|| if label.contains('.') { t.strip_prefix(label) } else { None }) {
        if rest.starts_with(char::is_whitespace) && rest.trim_start().starts_with(char::is_alphabetic) {
            return Some(Mark::Before);
        }
    }
    None
}

const LOOK: usize = 4;

/// Primera línea del título si el título aparece alrededor de la línea `i`.
fn title_start(lines: &[&str], i: usize, title: &str) -> Option<usize> {
    let want: String = norm(title).chars().take(25).collect();
    if want.len() < 3 {
        return None;
    }
    // El título antes del número (o en la misma línea).
    for j in (i.saturating_sub(LOOK)..=i).rev() {
        let joined: String = lines[j..=i].iter().map(|l| norm(l)).collect();
        if joined.contains(&want) {
            return Some(j);
        }
    }
    // Después del número.
    let joined: String = lines[i..(i + LOOK).min(lines.len())].iter().map(|l| norm(l)).collect();
    joined.contains(&want).then_some(i)
}

struct Found {
    /// Línea con el número (o con el título, si no tiene número).
    at: usize,
    /// Primera línea del encabezado (el texto anterior termina aquí).
    head: usize,
}

fn locate(lines: &[&str], from: usize, to: usize, e: &Entry, confirmed: bool) -> Option<Found> {
    let label = e.label();
    let range: Box<dyn Iterator<Item = usize>> = if confirmed { Box::new(from..to) } else { Box::new((from..to).rev()) };
    for i in range {
        if e.number.is_empty() {
            let n = norm(lines[i]);
            let t = norm(&e.title);
            let short: String = t.chars().take(25).collect();
            // «REFERENCIAS» en el texto para «Referencias bibliográficas» del índice.
            let caps = lines[i].chars().any(char::is_alphabetic) && !lines[i].chars().any(char::is_lowercase);
            if !n.is_empty() && (n == t || (n.starts_with(&short) && n.len() <= t.len() + 10 && short.len() >= 5) || (caps && n.len() >= 6 && t.starts_with(&n))) {
                return Some(Found { at: i, head: i });
            }
            continue;
        }
        let Some(mark) = number_mark(lines[i], &label) else { continue };
        if confirmed {
            if let Some(j) = title_start(lines, i, &e.title) {
                return Some(Found { at: i, head: j.max(from) });
            }
        } else {
            // El título del texto no coincide con el del índice: se toman como título
            // las líneas cortas sin punto final justo antes del número.
            let mut head = i;
            if mark == Mark::Alone {
                while head > from && i - head < 3 {
                    let raw = lines[head - 1];
                    let prev = clean(raw);
                    if prev.is_empty() || is_page_number(raw) || prev.chars().count() > 90 || prev.ends_with(['.', ':', ';']) {
                        break;
                    }
                    head -= 1;
                    if raw.contains('\u{c}') {
                        break; // primera línea de la página
                    }
                }
            }
            return Some(Found { at: i, head });
        }
    }
    None
}

/// Lista de números sola en su línea («3.»): el PDF la separa de los textos de la lista.
fn is_list_marker(line: &str) -> bool {
    let t = clean(line);
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    let letter = t.chars().count() == 2 && t.chars().next().is_some_and(|c| c.is_ascii_lowercase());
    ((1..=2).contains(&digits) && t.len() == digits + 1 || letter) && t.ends_with(['.', ')'])
}

fn page_of(lines: &[&str], i: usize) -> u32 {
    1 + lines[..=i].iter().map(|l| l.matches('\u{c}').count() as u32).sum::<u32>()
}

fn body_text(lines: &[&str]) -> String {
    let mut kept: Vec<String> = vec![];
    for (k, l) in lines.iter().enumerate() {
        let next_breaks = lines.get(k + 1).is_some_and(|n| n.contains('\u{c}'));
        // Número de página arriba o abajo de cada página.
        if is_page_number(l) && (l.contains('\u{c}') || next_breaks) {
            continue;
        }
        if is_list_marker(l) || matches!(clean(l), "•" | "-" | "–" | "·") {
            continue;
        }
        // Página que solo trae su número pegado a una dirección («116https://…»): son los
        // créditos de las imágenes, no texto de la sección.
        if l.contains('\u{c}') && (next_breaks || k + 1 == lines.len()) && is_credit_line(l) {
            continue;
        }
        kept.push(l.replace('\u{c}', ""));
    }
    join_lines(&kept)
}

/// «116https://www.freepik.com»: el número de la página y una dirección, sin nada más.
fn is_credit_line(line: &str) -> bool {
    let t = clean(line);
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    let rest = &t[digits..];
    (1..=4).contains(&digits) && (rest.starts_with("http://") || rest.starts_with("https://") || rest.starts_with("www.")) && !rest.contains(char::is_whitespace)
}

/// «Adelantamiento. Maniobra mediante…» → («Adelantamiento», «Maniobra mediante…»).
fn glossary_term(line: &str) -> Option<(String, String)> {
    let t = clean(line);
    let (term, rest) = t.split_once(". ")?;
    let words = term.split_whitespace().count();
    let first = term.chars().next()?;
    (first.is_uppercase()
        && (1..=6).contains(&words)
        && term.chars().count() <= 60
        && !term.chars().any(|c| c.is_ascii_digit() || matches!(c, ';' | ':'))
        && plain_outside_parens(term)
        && !rest.trim().is_empty())
    .then(|| (term.to_string(), rest.trim().to_string()))
}

/// «Isla (isleta de tránsito)», «Tacha de demarcación (clavo, botón)»: un término puede
/// llevar una aclaración entre paréntesis al final. Fuera de ella no lleva comas.
fn plain_outside_parens(term: &str) -> bool {
    let mut depth = 0i32;
    let mut closed = false;
    for c in term.chars() {
        match c {
            '(' if depth == 0 && !closed => depth = 1,
            ')' if depth == 1 => {
                depth = 0;
                closed = true;
            }
            '(' | ')' => return false,
            ',' if depth == 0 => return false,
            // Después de la aclaración no sigue nada.
            c if closed && !c.is_whitespace() => return false,
            _ => {}
        }
    }
    depth == 0 && !term.starts_with('(')
}

/// El glosario se separa en términos (si se reconocen al menos cinco).
fn split_glossary(intro_title: &str, lines: &[&str], page: Option<u32>, out: &mut Vec<ArticleDraft>) -> bool {
    let mut terms: Vec<(String, Vec<String>, Option<u32>)> = vec![];
    let mut intro: Vec<&str> = vec![];
    let mut prev_end = true;
    let mut at = page;
    for l in lines {
        if let Some(p) = at.as_mut() {
            *p += l.matches('\u{c}').count() as u32;
        }
        let t = clean(l);
        if t.is_empty() || is_page_number(l) && (l.contains('\u{c}')) || is_list_marker(l) {
            continue;
        }
        match glossary_term(t).filter(|_| prev_end) {
            Some((term, rest)) => terms.push((term, vec![rest], at)),
            None => match terms.last_mut() {
                Some((_, body, _)) => body.push(t.to_string()),
                None => intro.push(t),
            },
        }
        prev_end = t.ends_with(['.', ')']);
    }
    if terms.len() < 5 {
        return false;
    }
    let category = intro_title.to_string();
    if !intro.is_empty() {
        out.push(ArticleDraft { number: String::new(), title: intro_title.to_string(), text: body_text(&intro), category: category.clone(), modifications: String::new(), page });
    }
    for (term, body, page) in terms {
        out.push(ArticleDraft { number: String::new(), title: term, text: join_lines(&body), category: category.clone(), modifications: String::new(), page });
    }
    true
}

/// Separa una guía o manual en secciones, siguiendo su índice.
pub fn split_sections(text: &str) -> Vec<ArticleDraft> {
    let text = text.replace('\r', "").replace('\u{a0}', " ");
    let lines: Vec<&str> = text.split('\n').collect();
    let has_pages = text.contains('\u{c}');
    let (start, entries) = match find_index(&lines) {
        Some(x) => x,
        None => return split_by_headings(&lines, has_pages),
    };
    // 1) Cada sección donde aparece su número con su título, en orden.
    let mut found: Vec<Option<Found>> = Vec::with_capacity(entries.len());
    let mut cursor = start;
    for e in &entries {
        let f = locate(&lines, cursor, lines.len(), e, true);
        if let Some(f) = &f {
            cursor = f.at + 1;
        }
        found.push(f);
    }
    // 2) Las que faltan: su número entre la anterior y la siguiente (el título del
    //    texto puede ser distinto del índice).
    for k in 0..entries.len() {
        if found[k].is_some() || entries[k].number.is_empty() {
            continue;
        }
        let from = found[..k].iter().rev().flatten().next().map(|f| f.at + 1).unwrap_or(start);
        let to = found[k + 1..].iter().flatten().next().map(|f| f.head).unwrap_or(lines.len());
        if from < to {
            found[k] = locate(&lines, from, to, &entries[k], false);
        }
    }
    let located: Vec<(&Entry, &Found)> = entries.iter().zip(found.iter()).filter_map(|(e, f)| f.as_ref().map(|f| (e, f))).collect();
    if located.len() < 3 {
        return split_by_headings(&lines, has_pages);
    }
    let numbers: Vec<(Vec<u32>, String)> = entries.iter().filter(|e| !e.number.is_empty()).map(|e| (e.number.clone(), e.title.clone())).collect();
    let mut out = vec![];
    for (n, (e, f)) in located.iter().enumerate() {
        let end = located.get(n + 1).map(|(_, g)| g.head).unwrap_or(lines.len());
        // El texto empieza después del número (y del resto del título, si sigue abajo).
        let mut body = f.at + 1;
        if f.head == f.at {
            let t = norm(&e.title);
            let mut acc = norm(lines[f.at]);
            while body < end && body - f.at <= LOOK && !acc.contains(&t) {
                let n = norm(lines[body]);
                if n.len() < 3 || !t.contains(&n) {
                    break;
                }
                acc.push_str(&n);
                body += 1;
            }
        }
        let page = has_pages.then(|| page_of(&lines, f.head));
        let body_lines = if body < end { &lines[body..end] } else { &[][..] };
        if e.number.is_empty() && norm(&e.title) == "glosario" && split_glossary(&e.title, body_lines, page, &mut out) {
            continue;
        }
        let text = body_text(body_lines);
        if text.trim().is_empty() {
            continue; // capítulo sin texto propio (sus secciones van enseguida)
        }
        out.push(ArticleDraft { number: e.label(), title: e.title.clone(), text, category: group_of(&numbers, &e.number), modifications: String::new(), page });
    }
    out.truncate(MAX_DRAFTS);
    out
}

/// Largo máximo del nombre de un grupo (lo mismo que guarda la base de datos).
pub(crate) const MAX_GROUP: usize = 120;

/// El grupo del índice al que pertenece una sección, con su número y su título:
/// «2.1.2. Normas de tránsito» para 2.1.2.6. Una sección que tiene otras adentro
/// encabeza su propio grupo (1.2 con 1.2.1, 1.2.2…); las demás van con su título de
/// arriba, aunque ese título no tenga texto propio. Sin número: sin grupo.
fn group_of(index: &[(Vec<u32>, String)], number: &[u32]) -> String {
    if number.is_empty() {
        return String::new();
    }
    let has_children = index.iter().any(|(n, _)| n.len() > number.len() && n.starts_with(number));
    let mut key = if has_children || number.len() == 1 { number } else { &number[..number.len() - 1] };
    // Si el índice no trae ese título, el de más arriba que sí esté.
    loop {
        if let Some((n, title)) = index.iter().find(|(n, _)| n.as_slice() == key) {
            let label = n.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(".");
            return format!("{label}. {title}").chars().take(MAX_GROUP).collect();
        }
        if key.len() <= 1 {
            return String::new();
        }
        key = &key[..key.len() - 1];
    }
}

/// Sin índice: los títulos numerados del texto («1.2. Documentos obligatorios»),
/// en orden (1 → 1.1 → 1.2 → 2…). Los renglones de una lista terminan en punto y no cuentan.
fn split_by_headings(lines: &[&str], has_pages: bool) -> Vec<ArticleDraft> {
    let mut heads: Vec<(usize, Vec<u32>, String)> = vec![];
    for (i, l) in lines.iter().enumerate() {
        let Some((number, title)) = numbered_title(l) else { continue };
        if title.chars().count() > 120 || !title.starts_with(char::is_uppercase) {
            continue;
        }
        let prev: &[u32] = heads.last().map(|h| h.1.as_slice()).unwrap_or(&[]);
        if is_successor(prev, &number) {
            heads.push((i, number, title));
        }
    }
    if heads.len() < 2 || !heads.iter().any(|h| h.1.len() > 1) {
        return vec![];
    }
    let numbers: Vec<(Vec<u32>, String)> = heads.iter().map(|h| (h.1.clone(), h.2.clone())).collect();
    let mut out = vec![];
    for (n, (i, number, title)) in heads.iter().enumerate() {
        let end = heads.get(n + 1).map(|h| h.0).unwrap_or(lines.len());
        let label = number.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(".");
        let text = body_text(&lines[i + 1..end]);
        if text.trim().is_empty() {
            continue;
        }
        out.push(ArticleDraft {
            number: label,
            title: title.clone(),
            text,
            category: group_of(&numbers, number),
            modifications: String::new(),
            page: has_pages.then(|| page_of(lines, *i)),
        });
    }
    out.truncate(MAX_DRAFTS);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Como sale de un PDF diseñado: el índice con los títulos y después los números
    /// de página; en el texto, el número de la sección queda después del título o solo.
    const GUIDE: &str = "Manual de prueba
\u{c}Presentación
1. Documentos para conducir
1.1. La licencia
1.2. El seguro obligatorio
1.2.1. Qué cubre el seguro y
cuándo se usa
2. Comportamiento en la vía
2.1. La velocidad
Glosario
CONTENIDO
4
5
5
6
6
7
7
8
\u{c}Tablas
1. Una tabla del manual
2. Otra tabla
5
6
\u{c}4
PRESENTACIÓN
Este manual es un material para aprender.
\u{c}5
Documentos para conducir
1.
La licencia1.1.
Para conducir se necesitan:
Saber leer y escribir.
Aprobar los exámenes teórico y
práctico.
1.
2.
\u{c}6
El seguro obligatorio1.2.
Todo vehículo debe tener el seguro vigente.
Qué cubre el seguro y cuándo
se usa
1.2.1.
Cubre la atención de las víctimas.
\u{c}7
Otro título que puso
el diseñador
2.
Velocidad en la vía2.1.
En zonas escolares se reduce la velocidad.
\u{c}8
GLOSARIO
Algunos términos usados en el manual.
Adelantamiento. Maniobra para pasar a otro vehículo
por el carril contrario.
Berma. Parte de la vía junto a la calzada.
Calzada. Zona de la vía para los vehículos.
Cuneta. Zanja al lado de la vía para el agua.
Glorieta. Intersección con una isla central.
";

    #[test]
    fn follows_the_index_and_keeps_the_page() {
        let d = split_sections(GUIDE);
        let rows: Vec<(&str, &str, &str, Option<u32>)> = d.iter().map(|a| (a.number.as_str(), a.title.as_str(), a.category.as_str(), a.page)).collect();
        assert_eq!(
            rows[..5],
            [
                ("", "Presentación", "", Some(4)),
                ("1.1", "La licencia", "1. Documentos para conducir", Some(5)),
                // Una sección con otras adentro encabeza su propio grupo.
                ("1.2", "El seguro obligatorio", "1.2. El seguro obligatorio", Some(6)),
                // El título partido en el índice se une.
                ("1.2.1", "Qué cubre el seguro y cuándo se usa", "1.2. El seguro obligatorio", Some(6)),
                // El texto dice otro título: vale el del índice.
                ("2.1", "La velocidad", "2. Comportamiento en la vía", Some(7)),
            ]
        );
        assert_eq!(d[0].text, "Este manual es un material para aprender.");
        // La lista sin sus números sueltos y sin el número de página.
        assert_eq!(d[1].text, "Para conducir se necesitan:\nSaber leer y escribir.\nAprobar los exámenes teórico y práctico.");
        // El título de la sección siguiente no queda al final del texto anterior.
        assert_eq!(d[2].text, "Todo vehículo debe tener el seguro vigente.");
        assert_eq!(d[4].text, "En zonas escolares se reduce la velocidad.");
        assert!(!d.iter().any(|a| a.text.contains("diseñador")), "{d:#?}");
    }

    #[test]
    fn glossary_terms_become_entries() {
        let d = split_sections(GUIDE);
        let g: Vec<(&str, &str)> = d.iter().filter(|a| a.category == "Glosario").map(|a| (a.title.as_str(), a.text.as_str())).collect();
        assert_eq!(g[0], ("Glosario", "Algunos términos usados en el manual."));
        assert_eq!(g[1], ("Adelantamiento", "Maniobra para pasar a otro vehículo por el carril contrario."));
        assert_eq!(g.len(), 6);
        assert!(d.iter().filter(|a| a.category == "Glosario").all(|a| a.page == Some(8)));
        // Cada término con su página.
        let mut two = GUIDE.replace("Calzada. Zona", "\u{c}9\nCalzada. Zona");
        two.push_str("Zona escolar. Zona frente a un colegio.\n");
        let d = split_sections(&two);
        let pages: Vec<(&str, Option<u32>)> = d.iter().filter(|a| a.category == "Glosario").map(|a| (a.title.as_str(), a.page)).collect();
        assert_eq!(pages[2..4], [("Berma", Some(8)), ("Calzada", Some(9))]);
    }

    #[test]
    fn index_with_dot_leaders_and_headings_in_the_text() {
        let text = "ÍNDICE
1. Normas ........ 3
1.1. Señales de tránsito ........ 3
1.2. Velocidad    4
2. El vehículo ........ 5
2.1. Revisión ........ 5

1. Normas
Las normas se cumplen siempre.
1.1. Señales de tránsito
Las señales pueden ser:
1. Reglamentarias.
2. Preventivas.
1.2. Velocidad
Se respeta el límite.
2. El vehículo
2.1. Revisión
Antes de salir se revisa el vehículo.
";
        let d = split_sections(text);
        let rows: Vec<(&str, &str)> = d.iter().map(|a| (a.number.as_str(), a.title.as_str())).collect();
        assert_eq!(rows, [("1", "Normas"), ("1.1", "Señales de tránsito"), ("1.2", "Velocidad"), ("2.1", "Revisión")]);
        assert_eq!(d[1].text, "Las señales pueden ser:\n1. Reglamentarias.\n2. Preventivas.");
        assert_eq!(d[0].page, None);
    }

    #[test]
    fn index_page_numbers_after_a_single_space() {
        let text = "Contenido
1. Normas de prueba 3
1.1. Señales 3
1.2. Decreto 1079 de 2015 4
2. El vehículo 5
2.1. Revisión 5

1. Normas de prueba
Texto de normas.
1.1. Señales
Texto de señales.
1.2. Decreto 1079 de 2015
Texto del decreto.
2. El vehículo
2.1. Revisión
Texto de revisión.
";
        let d = split_sections(text);
        let rows: Vec<(&str, &str)> = d.iter().map(|a| (a.number.as_str(), a.title.as_str())).collect();
        assert_eq!(rows, [("1", "Normas de prueba"), ("1.1", "Señales"), ("1.2", "Decreto 1079 de 2015"), ("2.1", "Revisión")]);
    }

    #[test]
    fn without_index_uses_numbered_headings() {
        let text = "1. Autoridades
Son autoridades de tránsito las siguientes.
1. El Ministerio.
2. Los alcaldes.
1.1. Agentes
Los agentes controlan las vías.
2. Documentos
2.1. La licencia
Debe portarla siempre.";
        let d = split_sections(text);
        let rows: Vec<(&str, &str, &str)> = d.iter().map(|a| (a.number.as_str(), a.title.as_str(), a.category.as_str())).collect();
        assert_eq!(rows, [("1", "Autoridades", "1. Autoridades"), ("1.1", "Agentes", "1. Autoridades"), ("2.1", "La licencia", "2. Documentos")]);
        assert_eq!(d[0].text, "Son autoridades de tránsito las siguientes.\n1. El Ministerio.\n2. Los alcaldes.");
    }

    #[test]
    fn a_law_is_not_a_guide() {
        assert!(split_sections("Artículo 1.- Objeto. Esta ley regula el tránsito.\nArtículo 2.- Definiciones.").is_empty());
        assert!(split_sections("Pasos:\n1. Encender.\n2. Arrancar.").is_empty());
    }

    #[test]
    fn helpers() {
        assert!(is_successor(&[1, 2], &[1, 2, 1]));
        assert!(is_successor(&[1, 2, 5], &[2]));
        assert!(is_successor(&[1, 2, 5], &[1, 3]));
        assert!(!is_successor(&[1, 2], &[1, 4]));
        assert!(!is_successor(&[2], &[1]));
        assert_eq!(strip_page("La licencia ........ 11"), "La licencia");
        assert_eq!(strip_page("Ley 769 de 2002"), "Ley 769 de 2002");
        assert!(number_mark("Movilidad segura2.1.1.", "1.1").is_none());
        assert!(number_mark("Movilidad segura2.1.1.", "2.1.1") == Some(Mark::After));
        assert!(number_mark("Equipo de prevención.2.1.4.4.", "2.1.4.4") == Some(Mark::After));
        assert!(number_mark("Equipo de prevención.2.1.4.4.", "1.4.4").is_none());
        assert!(is_list_marker("b)") && is_list_marker("12.") && !is_list_marker("B12."));
        assert_eq!(norm("Técnico - Mecánica"), "tecnicomecanica");
    }

    #[test]
    fn cada_seccion_va_con_su_grupo_del_indice() {
        let index: Vec<(Vec<u32>, String)> = [
            (vec![1], "Documentos"),
            (vec![1, 1], "Autoridades"),
            (vec![1, 2], "Documentos obligatorios"),
            (vec![1, 2, 1], "La licencia"),
            (vec![2], "OTROS FACTORES"),
            (vec![2, 1], "Saberes transversales"),
            (vec![2, 1, 2], "Normas de tránsito"),
            (vec![2, 1, 2, 6], "La velocidad"),
            (vec![3], "Recursos"),
        ]
        .into_iter()
        .map(|(n, t)| (n, t.to_string()))
        .collect();
        // Con su título de arriba, aunque ese título no tenga texto propio.
        assert_eq!(group_of(&index, &[2, 1, 2, 6]), "2.1.2. Normas de tránsito");
        assert_eq!(group_of(&index, &[1, 1]), "1. Documentos");
        // La que tiene otras adentro encabeza su grupo.
        assert_eq!(group_of(&index, &[1, 2]), "1.2. Documentos obligatorios");
        assert_eq!(group_of(&index, &[1, 2, 1]), "1.2. Documentos obligatorios");
        assert_eq!(group_of(&index, &[3]), "3. Recursos");
        // Si falta el título de arriba en el índice, el siguiente que sí esté.
        assert_eq!(group_of(&index, &[2, 3, 1]), "2. OTROS FACTORES");
        assert_eq!(group_of(&index, &[7, 1]), "");
        assert_eq!(group_of(&index, &[]), "");
        // Un título muy largo se corta en lo que guarda la base de datos.
        let long = vec![(vec![9], "x".repeat(300)), (vec![9, 1], "a".into())];
        assert_eq!(group_of(&long, &[9, 1]).chars().count(), MAX_GROUP);
    }

    #[test]
    fn terminos_del_glosario_con_aclaracion_entre_parentesis() {
        for (line, term) in [
            ("Isla (isleta de tránsito). Área restringida, ubicada entre carriles.", "Isla (isleta de tránsito)"),
            ("Línea de pare (línea de detención). Marca de tránsito sobre la calzada.", "Línea de pare (línea de detención)"),
            ("Rural (zona). Zona donde las edificaciones son muy escasas.", "Rural (zona)"),
            ("Tacha de demarcación (clavo, botón). Dispositivos pegados sobre el pavimento.", "Tacha de demarcación (clavo, botón)"),
            ("Berma. Parte de la vía junto a la calzada.", "Berma"),
        ] {
            assert_eq!(glossary_term(line).map(|t| t.0).as_deref(), Some(term), "{line}");
        }
        for line in [
            // Una frase del texto, no un término.
            "Sin embargo, en la vía. Hay que frenar.",
            "Ley 1618 de 2013. Establece las disposiciones.",
            "Vía (calle) principal. Tiene prelación.",
            "(Ley 1618 de 2013). Otra cosa.",
            "Paso (uno) (dos). Algo.",
        ] {
            assert!(glossary_term(line).is_none(), "{line}");
        }
        let text = GUIDE.replace("Berma. Parte", "Isla (isleta de tránsito). Área entre carriles.\nBerma. Parte");
        let d = split_sections(&text);
        let g: Vec<&str> = d.iter().filter(|a| a.category == "Glosario").map(|a| a.title.as_str()).collect();
        assert_eq!(g[1..4], ["Adelantamiento", "Isla (isleta de tránsito)", "Berma"]);
    }

    #[test]
    fn la_pagina_de_creditos_de_imagenes_no_entra_en_el_texto() {
        assert!(is_credit_line("\u{c}116https://www.freepik.com"));
        assert!(is_credit_line("7www.ejemplo.org/fotos"));
        assert!(!is_credit_line("116 https://www.freepik.com y otras"));
        assert!(!is_credit_line("https://www.ansv.gov.co/es/escuela/4821"));
        assert!(!is_credit_line("2026"));
        // Solo cuando la página no trae nada más.
        assert_eq!(body_text(&["Fin del examen.", "\u{c}116https://www.freepik.com", "\u{c}117"]), "Fin del examen.");
        assert_eq!(body_text(&["Fin del examen.", "\u{c}116https://www.freepik.com"]), "Fin del examen.");
        assert_eq!(
            body_text(&["Vea:", "\u{c}12https://www.ansv.gov.co", "Otra línea de esa página."]),
            "Vea:\n12https://www.ansv.gov.co Otra línea de esa página."
        );
    }
}

/// Prueba manual con el texto de un PDF real (no se ejecuta sola):
/// `AULA_GUIDE_TEXT=ruta.txt cargo test -p aula-core guide_from_file -- --ignored --nocapture`
#[cfg(test)]
#[test]
#[ignore]
fn guide_from_file() {
    let path = std::env::var("AULA_GUIDE_TEXT").expect("AULA_GUIDE_TEXT");
    let text = std::fs::read_to_string(path).unwrap();
    let d = split_sections(&text);
    for a in &d {
        let start: String = a.text.chars().take(70).collect();
        let end: String = a.text.chars().rev().take(50).collect::<String>().chars().rev().collect();
        println!("[{:>3?}] {:<9} {:<60} | {} chars | {} … {}", a.page, a.number, a.title.chars().take(60).collect::<String>(), a.text.chars().count(), start.replace('\n', "⏎"), end.replace('\n', "⏎"));
    }
    println!("{} secciones; artículos: {}", d.len(), crate::lawtext::split_articles(&text).len());
    // Cómo quedan en el proyector: en cuántas pantallas se reparte cada una.
    let screens: Vec<(usize, &crate::lawtext::ArticleDraft)> =
        d.iter().map(|a| (crate::screens::split(a.number.chars().count() + a.title.chars().count() + 11, &a.text, &[]).parts.len(), a)).collect();
    let total: usize = screens.iter().map(|s| s.0).sum();
    let one = screens.iter().filter(|s| s.0 == 1).count();
    println!("pantallas en el proyector: {total} en total; {one} de {} en una sola", d.len());
    let mut longest = screens.clone();
    longest.sort_by_key(|s| std::cmp::Reverse(s.0));
    for (n, a) in longest.iter().take(8) {
        println!("  {n:>3} pantallas · {} {} ({} letras)", a.number, a.title.chars().take(50).collect::<String>(), a.text.chars().count());
    }
    if let Ok(which) = std::env::var("AULA_GUIDE_SHOW") {
        for a in d.iter().filter(|a| which.split(',').any(|w| w == a.number || w == a.title)) {
            println!("\n===== {} {} (pág. {:?}) [{}]\n{}", a.number, a.title, a.page, a.category, a.text);
        }
    }
}
