//! Textos editables de un PowerPoint (.pptx) sobre su diseño original.
//!
//! - [`read_layout`] lee dónde está cada cuadro de texto de cada diapositiva visible
//!   (posición, giro, tamaño de letra, color, fuente, alineación), incluso cuando lo
//!   hereda del diseño o del patrón, y lo pasa a porcentajes de la diapositiva.
//! - [`strip_text`] hace una copia sin esos textos: convertida a PDF, es el fondo
//!   (imágenes, formas, colores) sobre el que se escribe el texto editado.
//! - [`apply_texts`] hace una copia con los textos cambiados, para seguir editándola
//!   en PowerPoint o LibreOffice Impress.
//!
//! Las tablas, los gráficos y SmartArt quedan como parte del diseño (no se editan aquí).

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;

use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{AppError, AppResult};

const EMU_PER_PT: f64 = 12700.0;
/// Partes XML que se leen (las imágenes no hacen falta).
const MAX_XML: u64 = 20 * 1024 * 1024;

/// Un cuadro de texto de la diapositiva, en porcentajes de su ancho y alto.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SlideTextBox {
    /// Identificador de la forma en el PowerPoint (para guardar los cambios en el archivo).
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Giro en grados.
    #[serde(default)]
    pub rot: f64,
    /// Texto actual (un párrafo por línea).
    pub text: String,
    /// Texto del PowerPoint, para saber si cambió y poder restaurarlo.
    pub original: String,
    /// Tamaño de letra en % del alto de la diapositiva.
    pub size: f64,
    /// Color «#RRGGBB».
    pub color: String,
    #[serde(default)]
    pub font: String,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    /// left, center, right o justify.
    pub align: String,
    /// top, middle o bottom.
    pub valign: String,
    /// Márgenes internos [izquierda, arriba, derecha, abajo] en % de la diapositiva.
    #[serde(default)]
    pub pad: [f64; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PptxLayout {
    /// Ancho / alto de la diapositiva.
    pub aspect: f64,
    /// Una lista por diapositiva visible (en el orden del PDF).
    pub slides: Vec<Vec<SlideTextBox>>,
}

/// Lo que necesita el editor: los cuadros de texto y el fondo sin textos.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PptxEditable {
    pub aspect: f64,
    pub slides: Vec<Vec<SlideTextBox>>,
    /// Material del fondo sin textos («<id>~fondo»).
    pub bg_id: String,
}

// ---------------------------------------------------------------------------
// XML mínimo
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct El {
    /// Nombre sin prefijo («sp», «t»…).
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<Node>,
}

#[derive(Debug, Clone)]
enum Node {
    El(El),
    Text(String),
}

fn local(name: &str) -> String {
    name.rsplit(':').next().unwrap_or(name).to_string()
}

/// «lt», «amp», «#x30»… → el carácter.
fn entity(name: &str) -> String {
    if let Some(num) = name.strip_prefix('#') {
        let n = if let Some(hex) = num.strip_prefix(['x', 'X']) { u32::from_str_radix(hex, 16).ok() } else { num.parse().ok() };
        return n.and_then(char::from_u32).map(String::from).unwrap_or_default();
    }
    match name {
        "lt" => "<",
        "gt" => ">",
        "amp" => "&",
        "quot" => "\"",
        "apos" => "'",
        _ => "",
    }
    .to_string()
}

fn start_el(e: &BytesStart) -> El {
    let attrs = e
        .attributes()
        .flatten()
        .map(|a| (local(a.key.as_ref()), a.normalized_value(quick_xml::XmlVersion::Implicit1_0).map(|v| v.to_string()).unwrap_or_default()))
        .collect();
    El { name: local(e.name().as_ref()), attrs, children: vec![] }
}

fn parse(xml: &str) -> AppResult<El> {
    let mut reader = Reader::from_str(xml);
    let mut stack: Vec<El> = vec![El { name: "#doc".into(), ..Default::default() }];
    loop {
        match reader.read_event().map_err(|e| AppError::user(format!("El PowerPoint tiene un XML dañado ({e}).")))? {
            Event::Start(e) => stack.push(start_el(&e)),
            Event::Empty(e) => {
                let el = start_el(&e);
                stack.last_mut().unwrap().children.push(Node::El(el));
            }
            Event::End(_) => {
                if stack.len() > 1 {
                    let el = stack.pop().unwrap();
                    stack.last_mut().unwrap().children.push(Node::El(el));
                }
            }
            Event::Text(t) => stack.last_mut().unwrap().children.push(Node::Text(t.xml10_content().to_string())),
            Event::GeneralRef(r) => stack.last_mut().unwrap().children.push(Node::Text(entity(r.as_ref()))),
            Event::CData(c) => stack.last_mut().unwrap().children.push(Node::Text(AsRef::<str>::as_ref(&c).to_string())),
            Event::Eof => break,
            _ => {}
        }
    }
    let doc = stack.into_iter().next().unwrap_or_default();
    doc.children
        .into_iter()
        .find_map(|n| match n {
            Node::El(e) => Some(e),
            _ => None,
        })
        .ok_or_else(|| AppError::user("El PowerPoint está vacío."))
}

impl El {
    fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }
    fn els(&self) -> impl Iterator<Item = &El> {
        self.children.iter().filter_map(|n| match n {
            Node::El(e) => Some(e),
            _ => None,
        })
    }
    fn child(&self, name: &str) -> Option<&El> {
        self.els().find(|e| e.name == name)
    }
    fn path(&self, names: &[&str]) -> Option<&El> {
        names.iter().try_fold(self, |e, n| e.child(n))
    }
    fn text(&self) -> String {
        self.children
            .iter()
            .map(|n| match n {
                Node::Text(t) => t.clone(),
                Node::El(e) => e.text(),
            })
            .collect()
    }
    fn num(&self, k: &str) -> Option<f64> {
        self.attr(k).and_then(|v| v.parse().ok())
    }
}

// ---------------------------------------------------------------------------
// Paquete .pptx
// ---------------------------------------------------------------------------

struct Package {
    zip: zip::ZipArchive<std::fs::File>,
}

impl Package {
    fn open(path: &Path) -> AppResult<Package> {
        let f = std::fs::File::open(path)?;
        let zip = zip::ZipArchive::new(f).map_err(|_| AppError::user("El archivo no es un PowerPoint (.pptx) válido."))?;
        Ok(Package { zip })
    }
    fn read(&mut self, name: &str) -> Option<String> {
        let mut f = self.zip.by_name(name).ok()?;
        if f.size() > MAX_XML {
            return None;
        }
        let mut s = String::new();
        f.read_to_string(&mut s).ok()?;
        Some(s)
    }
    fn xml(&mut self, name: &str) -> Option<El> {
        self.read(name).and_then(|s| parse(&s).ok())
    }
    /// Relaciones de una parte: id → (tipo, ruta absoluta en el paquete).
    fn rels(&mut self, part: &str) -> HashMap<String, (String, String)> {
        let (dir, file) = part.rsplit_once('/').unwrap_or(("", part));
        let Some(r) = self.xml(&format!("{dir}/_rels/{file}.rels")) else { return HashMap::new() };
        r.els()
            .filter(|e| e.name == "Relationship")
            .filter_map(|e| {
                let target = e.attr("Target")?;
                let abs = if let Some(t) = target.strip_prefix('/') { t.to_string() } else { normalize(&format!("{dir}/{target}")) };
                Some((e.attr("Id")?.to_string(), (e.attr("Type").unwrap_or("").to_string(), abs)))
            })
            .collect()
    }
}

fn normalize(p: &str) -> String {
    let mut out: Vec<&str> = vec![];
    for seg in p.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            s => out.push(s),
        }
    }
    out.join("/")
}

/// Diapositivas visibles, en orden: (parte del XML, índice entre todas).
fn visible_slides(pkg: &mut Package) -> AppResult<(Vec<String>, f64, f64)> {
    let pres = pkg.xml("ppt/presentation.xml").ok_or_else(|| AppError::user("El archivo no es un PowerPoint (.pptx) válido."))?;
    let rels = pkg.rels("ppt/presentation.xml");
    let size = pres.child("sldSz");
    let w = size.and_then(|s| s.num("cx")).unwrap_or(12_192_000.0);
    let h = size.and_then(|s| s.num("cy")).unwrap_or(6_858_000.0);
    let mut out = vec![];
    if let Some(list) = pres.child("sldIdLst") {
        for s in list.els().filter(|e| e.name == "sldId") {
            // «id» numérico y «r:id» de la relación llegan los dos como «id» (sin prefijo).
            let Some((_, part)) = s.attrs.iter().filter(|(k, _)| k == "id").find_map(|(_, v)| rels.get(v).cloned()) else {
                continue;
            };
            let Some(xml) = pkg.read(&part) else { continue };
            // Oculta: no sale en el PDF.
            let hidden = parse(&xml).ok().is_some_and(|root| matches!(root.attr("show"), Some("0" | "false")));
            if !hidden {
                out.push(part);
            }
        }
    }
    Ok((out, w, h))
}

// ---------------------------------------------------------------------------
// Tema y herencia
// ---------------------------------------------------------------------------

struct Theme {
    colors: HashMap<String, String>,
    major: String,
    minor: String,
}

fn theme_color(el: &El) -> Option<String> {
    let c = el.els().next()?;
    match c.name.as_str() {
        "srgbClr" => c.attr("val").map(|v| v.to_uppercase()),
        "sysClr" => c.attr("lastClr").map(|v| v.to_uppercase()),
        _ => None,
    }
}

fn read_theme(t: Option<El>) -> Theme {
    let mut colors = HashMap::new();
    let mut major = String::new();
    let mut minor = String::new();
    if let Some(t) = t {
        if let Some(scheme) = t.path(&["themeElements", "clrScheme"]) {
            for c in scheme.els() {
                if let Some(v) = theme_color(c) {
                    colors.insert(c.name.clone(), v);
                }
            }
        }
        if let Some(fs) = t.path(&["themeElements", "fontScheme"]) {
            major = fs.path(&["majorFont", "latin"]).and_then(|e| e.attr("typeface")).unwrap_or("").to_string();
            minor = fs.path(&["minorFont", "latin"]).and_then(|e| e.attr("typeface")).unwrap_or("").to_string();
        }
    }
    Theme { colors, major, minor }
}

/// Diseño (layout) y patrón (master) de una diapositiva, ya leídos.
struct Chain {
    layout: Option<El>,
    master: Option<El>,
    theme: std::rc::Rc<Theme>,
    clr_map: HashMap<String, String>,
    default_style: Option<El>,
}

fn rgb_to_hsl(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if (max - min).abs() < 1e-9 {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (f64, f64, f64) {
    if s == 0.0 {
        return (l, l, l);
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let f = |mut t: f64| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    (f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0))
}

impl Chain {
    /// Color de un `solidFill` (o de un elemento de color), con brillo y sombra aplicados.
    fn color(&self, fill: &El) -> Option<String> {
        let c = fill.els().next()?;
        let base = match c.name.as_str() {
            "srgbClr" => c.attr("val")?.to_uppercase(),
            "sysClr" => c.attr("lastClr")?.to_uppercase(),
            "schemeClr" => {
                let v = c.attr("val")?;
                let mapped = self.clr_map.get(v).map(String::as_str).unwrap_or(match v {
                    "tx1" => "dk1",
                    "tx2" => "dk2",
                    "bg1" => "lt1",
                    "bg2" => "lt2",
                    other => other,
                });
                self.theme.colors.get(mapped)?.clone()
            }
            "prstClr" => match c.attr("val")? {
                "black" => "000000".into(),
                "white" => "FFFFFF".into(),
                "red" => "FF0000".into(),
                "green" => "008000".into(),
                "blue" => "0000FF".into(),
                "yellow" => "FFFF00".into(),
                _ => return None,
            },
            _ => return None,
        };
        let n = u32::from_str_radix(&base, 16).ok()?;
        let (mut r, mut g, mut b) = (((n >> 16) & 255) as f64 / 255.0, ((n >> 8) & 255) as f64 / 255.0, (n & 255) as f64 / 255.0);
        for m in c.els() {
            let v = m.num("val").unwrap_or(100_000.0) / 100_000.0;
            match m.name.as_str() {
                "lumMod" | "lumOff" => {
                    let (h, s, mut l) = rgb_to_hsl(r, g, b);
                    l = if m.name == "lumMod" { l * v } else { l + v };
                    (r, g, b) = hsl_to_rgb(h, s, l.clamp(0.0, 1.0));
                }
                "shade" => (r, g, b) = (r * v, g * v, b * v),
                "tint" => (r, g, b) = (r + (1.0 - r) * (1.0 - v), g + (1.0 - g) * (1.0 - v), b + (1.0 - b) * (1.0 - v)),
                _ => {}
            }
        }
        let to = |x: f64| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
        Some(format!("#{:02X}{:02X}{:02X}", to(r), to(g), to(b)))
    }

    fn font(&self, typeface: &str) -> String {
        match typeface {
            "+mj-lt" => self.theme.major.clone(),
            "+mn-lt" => self.theme.minor.clone(),
            t => t.to_string(),
        }
    }
}

/// Marcador de posición de una forma: (tipo, idx).
fn placeholder(sp: &El) -> Option<(String, Option<String>)> {
    let ph = sp.path(&["nvSpPr", "nvPr", "ph"])?;
    Some((ph.attr("type").unwrap_or("body").to_string(), ph.attr("idx").map(String::from)))
}

/// Busca en un diseño o patrón el marcador que corresponde: por idx y, si no, por tipo.
fn find_ph<'a>(tree: &'a El, kind: &str, idx: Option<&str>) -> Option<&'a El> {
    let sps: Vec<&El> = all_shapes(tree);
    let norm = |k: &str| match k {
        "ctrTitle" => "title".to_string(),
        "subTitle" | "obj" => "body".to_string(),
        other => other.to_string(),
    };
    if let Some(i) = idx {
        if let Some(sp) = sps.iter().find(|sp| placeholder(sp).is_some_and(|(_, j)| j.as_deref() == Some(i))) {
            return Some(sp);
        }
    }
    sps.into_iter().find(|sp| placeholder(sp).is_some_and(|(k, _)| norm(&k) == norm(kind)))
}

fn all_shapes(tree: &El) -> Vec<&El> {
    fn walk<'a>(e: &'a El, out: &mut Vec<&'a El>) {
        for c in e.els() {
            if c.name == "sp" {
                out.push(c);
            } else if c.name == "grpSp" || c.name == "spTree" || c.name == "cSld" {
                walk(c, out);
            }
        }
    }
    let mut out = vec![];
    walk(tree, &mut out);
    out
}

/// Estilos de texto heredados, del más cercano al más lejano.
fn style_chain<'a>(sp: &'a El, chain: &'a Chain) -> (Vec<&'a El>, Vec<&'a El>) {
    // (lvl1pPr de cada nivel, bodyPr de cada nivel)
    let mut lvls: Vec<&El> = vec![];
    let mut bodies: Vec<&El> = vec![];
    let push = |sp: &'a El, lvls: &mut Vec<&'a El>, bodies: &mut Vec<&'a El>| {
        if let Some(l) = sp.path(&["txBody", "lstStyle", "lvl1pPr"]) {
            lvls.push(l);
        }
        if let Some(b) = sp.path(&["txBody", "bodyPr"]) {
            bodies.push(b);
        }
    };
    push(sp, &mut lvls, &mut bodies);
    let ph = placeholder(sp);
    if let Some((kind, idx)) = &ph {
        if let Some(l) = chain.layout.as_ref().and_then(|t| find_ph(t, kind, idx.as_deref())) {
            push(l, &mut lvls, &mut bodies);
            let (lk, _) = placeholder(l).unwrap_or((kind.clone(), None));
            if let Some(m) = chain.master.as_ref().and_then(|t| find_ph(t, &lk, None)) {
                push(m, &mut lvls, &mut bodies);
            }
        } else if let Some(m) = chain.master.as_ref().and_then(|t| find_ph(t, kind, idx.as_deref())) {
            push(m, &mut lvls, &mut bodies);
        }
    }
    let style = match ph.as_ref().map(|(k, _)| k.as_str()) {
        Some("title" | "ctrTitle") => "titleStyle",
        Some(_) => "bodyStyle",
        None => "otherStyle",
    };
    if let Some(l) = chain.master.as_ref().and_then(|m| m.path(&["txStyles", style, "lvl1pPr"])) {
        lvls.push(l);
    }
    if let Some(l) = chain.default_style.as_ref().and_then(|d| d.child("lvl1pPr")) {
        lvls.push(l);
    }
    (lvls, bodies)
}

/// Posición de la forma (o la de su marcador en el diseño o el patrón).
fn xfrm_of<'a>(sp: &'a El, chain: &'a Chain) -> Option<&'a El> {
    if let Some(x) = sp.path(&["spPr", "xfrm"]).filter(|x| x.child("off").is_some()) {
        return Some(x);
    }
    let (kind, idx) = placeholder(sp)?;
    let layout_sp = chain.layout.as_ref().and_then(|t| find_ph(t, &kind, idx.as_deref()));
    if let Some(x) = layout_sp.and_then(|l| l.path(&["spPr", "xfrm"])).filter(|x| x.child("off").is_some()) {
        return Some(x);
    }
    let mk = layout_sp.and_then(placeholder).map(|(k, _)| k).unwrap_or(kind);
    chain.master.as_ref().and_then(|t| find_ph(t, &mk, None)).and_then(|m| m.path(&["spPr", "xfrm"])).filter(|x| x.child("off").is_some())
}

/// Transformación de un grupo: punto del hijo → punto de la diapositiva.
#[derive(Clone, Copy)]
struct Affine {
    sx: f64,
    sy: f64,
    tx: f64,
    ty: f64,
}

impl Affine {
    const ID: Affine = Affine { sx: 1.0, sy: 1.0, tx: 0.0, ty: 0.0 };
    fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (x * self.sx + self.tx, y * self.sy + self.ty)
    }
    fn then_group(&self, grp: &El) -> Affine {
        let Some(x) = grp.path(&["grpSpPr", "xfrm"]) else { return *self };
        let g = |p: &str, a: &str| x.child(p).and_then(|e| e.num(a));
        let (ox, oy, ex, ey) = (g("off", "x").unwrap_or(0.0), g("off", "y").unwrap_or(0.0), g("ext", "cx").unwrap_or(1.0), g("ext", "cy").unwrap_or(1.0));
        let (cx, cy, cex, cey) = (g("chOff", "x").unwrap_or(ox), g("chOff", "y").unwrap_or(oy), g("chExt", "cx").unwrap_or(ex), g("chExt", "cy").unwrap_or(ey));
        let sx = if cex.abs() > 0.0 { ex / cex } else { 1.0 };
        let sy = if cey.abs() > 0.0 { ey / cey } else { 1.0 };
        // hijo → espacio del grupo → espacio del padre
        let inner = Affine { sx, sy, tx: ox - cx * sx, ty: oy - cy * sy };
        Affine { sx: self.sx * inner.sx, sy: self.sy * inner.sy, tx: self.sx * inner.tx + self.tx, ty: self.sy * inner.ty + self.ty }
    }
}

/// Texto de un `txBody`: un párrafo por línea (los saltos de línea también).
fn body_text(tx: &El) -> String {
    let mut paras = vec![];
    for p in tx.els().filter(|e| e.name == "p") {
        let mut s = String::new();
        for c in p.els() {
            match c.name.as_str() {
                "r" | "fld" => s.push_str(&c.child("t").map(El::text).unwrap_or_default()),
                "br" => s.push('\n'),
                _ => {}
            }
        }
        paras.push(s);
    }
    while paras.last().is_some_and(|p| p.trim().is_empty()) {
        paras.pop();
    }
    paras.join("\n")
}

fn first_run_props(tx: &El) -> Option<&El> {
    tx.els().filter(|e| e.name == "p").flat_map(|p| p.els()).find(|e| (e.name == "r" || e.name == "fld") && !e.child("t").map(El::text).unwrap_or_default().trim().is_empty())?.child("rPr")
}

fn text_box(sp: &El, chain: &Chain, at: Affine, slide_w: f64, slide_h: f64) -> Option<SlideTextBox> {
    let tx = sp.child("txBody")?;
    let text = body_text(tx);
    if text.trim().is_empty() {
        return None;
    }
    let xfrm = xfrm_of(sp, chain)?;
    let off = xfrm.child("off")?;
    let ext = xfrm.child("ext")?;
    let (x0, y0) = at.apply(off.num("x")?, off.num("y")?);
    let (x1, y1) = at.apply(off.num("x")? + ext.num("cx")?, off.num("y")? + ext.num("cy")?);
    // PowerPoint guarda 0..360 (356 = −4°).
    let rot = xfrm.num("rot").unwrap_or(0.0) / 60_000.0;
    let rot = if rot > 180.0 { rot - 360.0 } else { rot };
    let (lvls, bodies) = style_chain(sp, chain);
    let rpr = first_run_props(tx);
    let ppr = tx.els().find(|e| e.name == "p").and_then(|p| p.child("pPr"));
    // Primer valor que aparezca: la letra misma, luego lo heredado.
    let pick = |f: &dyn Fn(&El) -> Option<String>| -> Option<String> {
        rpr.and_then(f).or_else(|| lvls.iter().find_map(|l| l.child("defRPr").and_then(f)))
    };
    let sz = pick(&|r: &El| r.attr("sz").map(String::from)).and_then(|v| v.parse::<f64>().ok()).unwrap_or(1800.0) / 100.0;
    let scale = bodies
        .iter()
        .find_map(|b| b.child("normAutofit"))
        .and_then(|a| a.num("fontScale"))
        .map(|v| v / 100_000.0)
        .unwrap_or(1.0);
    let size = sz * scale * EMU_PER_PT / slide_h * 100.0;
    let color = rpr
        .and_then(|r| r.child("solidFill"))
        .and_then(|f| chain.color(f))
        .or_else(|| lvls.iter().find_map(|l| l.path(&["defRPr", "solidFill"]).and_then(|f| chain.color(f))))
        .or_else(|| chain.theme.colors.get(chain.clr_map.get("tx1").map(String::as_str).unwrap_or("dk1")).map(|c| format!("#{c}")))
        .unwrap_or_else(|| "#000000".into());
    let font = pick(&|r: &El| r.child("latin").and_then(|l| l.attr("typeface")).map(String::from))
        .map(|f| chain.font(&f))
        .unwrap_or_else(|| {
            let title = matches!(placeholder(sp).map(|(k, _)| k), Some(k) if k == "title" || k == "ctrTitle");
            if title { chain.theme.major.clone() } else { chain.theme.minor.clone() }
        });
    let flag = |k: &'static str| pick(&move |r: &El| r.attr(k).map(String::from)).is_some_and(|v| v == "1" || v == "true");
    let algn = ppr.and_then(|p| p.attr("algn")).or_else(|| lvls.iter().find_map(|l| l.attr("algn"))).unwrap_or("l");
    let anchor = bodies.iter().find_map(|b| b.attr("anchor")).unwrap_or("t");
    let inset = |k: &str, def: f64| bodies.iter().find_map(|b| b.num(k)).unwrap_or(def);
    let (sw, sh) = (slide_w / 100.0, slide_h / 100.0);
    let r2 = |v: f64| (v * 100.0).round() / 100.0;
    Some(SlideTextBox {
        id: sp.path(&["nvSpPr", "cNvPr"]).and_then(|c| c.attr("id")).unwrap_or("").to_string(),
        x: r2(x0.min(x1) / sw),
        y: r2(y0.min(y1) / sh),
        w: r2((x1 - x0).abs() / sw),
        h: r2((y1 - y0).abs() / sh),
        rot: r2(rot),
        original: text.clone(),
        text,
        size: r2(size),
        color,
        font,
        bold: flag("b"),
        italic: flag("i"),
        align: match algn {
            "ctr" => "center",
            "r" => "right",
            "just" | "dist" => "justify",
            _ => "left",
        }
        .into(),
        valign: match anchor {
            "ctr" => "middle",
            "b" => "bottom",
            _ => "top",
        }
        .into(),
        pad: [
            r2(inset("lIns", 91_440.0) / sw),
            r2(inset("tIns", 45_720.0) / sh),
            r2(inset("rIns", 91_440.0) / sw),
            r2(inset("bIns", 45_720.0) / sh),
        ],
    })
}

fn collect(tree: &El, chain: &Chain, at: Affine, w: f64, h: f64, out: &mut Vec<SlideTextBox>) {
    for c in tree.els() {
        match c.name.as_str() {
            "sp" => out.extend(text_box(c, chain, at, w, h)),
            "grpSp" => collect(c, chain, at.then_group(c), w, h, out),
            _ => {}
        }
    }
}

/// Lee los cuadros de texto de cada diapositiva visible.
pub fn read_layout(path: &Path) -> AppResult<PptxLayout> {
    let mut pkg = Package::open(path)?;
    let (slides, w, h) = visible_slides(&mut pkg)?;
    let default_style = pkg.xml("ppt/presentation.xml").and_then(|p| p.child("defaultTextStyle").cloned());
    let mut themes: HashMap<String, std::rc::Rc<Theme>> = HashMap::new();
    let mut out = vec![];
    for part in slides {
        let Some(slide) = pkg.xml(&part) else {
            out.push(vec![]);
            continue;
        };
        let layout_part = pkg.rels(&part).into_values().find(|(t, _)| t.ends_with("/slideLayout")).map(|(_, p)| p);
        let master_part = layout_part.as_ref().and_then(|l| pkg.rels(l).into_values().find(|(t, _)| t.ends_with("/slideMaster")).map(|(_, p)| p));
        let theme_part = master_part.as_ref().and_then(|m| pkg.rels(m).into_values().find(|(t, _)| t.ends_with("/theme")).map(|(_, p)| p));
        let theme = match &theme_part {
            Some(t) => themes.entry(t.clone()).or_insert_with(|| std::rc::Rc::new(read_theme(pkg.xml(t)))).clone(),
            None => std::rc::Rc::new(read_theme(None)),
        };
        let master = master_part.as_ref().and_then(|m| pkg.xml(m));
        let clr_map = master
            .as_ref()
            .and_then(|m| m.child("clrMap"))
            .map(|c| c.attrs.iter().cloned().collect())
            .unwrap_or_default();
        let chain = Chain { layout: layout_part.as_ref().and_then(|l| pkg.xml(l)), master, theme, clr_map, default_style: default_style.clone() };
        let mut boxes = vec![];
        if let Some(tree) = slide.path(&["cSld", "spTree"]) {
            collect(tree, &chain, Affine::ID, w, h, &mut boxes);
        }
        out.push(boxes);
    }
    Ok(PptxLayout { aspect: (w / h * 10_000.0).round() / 10_000.0, slides: out })
}

// ---------------------------------------------------------------------------
// Copias: sin textos (fondo) o con los textos cambiados
// ---------------------------------------------------------------------------

/// Cambios de una diapositiva: id de la forma → texto nuevo.
pub type SlideEdits = HashMap<String, String>;

/// Reescribe el XML de una diapositiva. Con `edits = None` vacía todos los textos
/// de las formas; con `Some`, cambia el texto de esas formas conservando el formato
/// del primer párrafo y de la primera letra.
fn rewrite_slide(xml: &str, edits: Option<&SlideEdits>) -> AppResult<Vec<u8>> {
    let mut reader = Reader::from_str(xml);
    let mut writer = Writer::new(Vec::new());
    let mut stack: Vec<String> = vec![];
    let mut shape_id: Option<String> = None;
    // Para cambiar un texto: se juntan los eventos del cuerpo y se arma de nuevo.
    let mut capture: Option<Vec<Event<'static>>> = None;
    let err = |e: quick_xml::Error| AppError::user(format!("No se pudo leer la diapositiva ({e})."));
    let werr = |e: std::io::Error| AppError::Io(e);
    loop {
        let ev = reader.read_event().map_err(err)?;
        if matches!(ev, Event::Eof) {
            break;
        }
        let ev = ev.into_owned();
        match &ev {
            Event::Start(e) => {
                let name = local(e.name().as_ref());
                if name == "sp" {
                    shape_id = None;
                }
                if name == "cNvPr" && stack.last().map(String::as_str) == Some("nvSpPr") {
                    shape_id = start_el(e).attr("id").map(String::from);
                }
                stack.push(name.clone());
                if name == "txBody" && stack.iter().any(|n| n == "sp") {
                    if let (Some(map), Some(id)) = (edits, &shape_id) {
                        if map.contains_key(id) {
                            capture = Some(vec![]);
                            writer.write_event(ev.clone()).map_err(werr)?;
                            continue;
                        }
                    }
                }
            }
            Event::Empty(e) => {
                let name = local(e.name().as_ref());
                if name == "cNvPr" && stack.last().map(String::as_str) == Some("nvSpPr") {
                    shape_id = start_el(e).attr("id").map(String::from);
                }
            }
            Event::End(e) => {
                let name = local(e.name().as_ref());
                stack.pop();
                if name == "txBody" {
                    if let Some(events) = capture.take() {
                        let text = edits.and_then(|m| shape_id.as_ref().and_then(|id| m.get(id))).cloned().unwrap_or_default();
                        write_body(&mut writer, &events, &text)?;
                        writer.write_event(ev.clone()).map_err(werr)?;
                        continue;
                    }
                }
            }
            _ => {}
        }
        if let Some(buf) = capture.as_mut() {
            buf.push(ev);
            continue;
        }
        // Sin textos: el contenido de <a:t> de las formas queda vacío.
        let in_shape_text = stack.last().map(String::as_str) == Some("t") && stack.iter().any(|n| n == "txBody") && stack.iter().any(|n| n == "sp");
        if edits.is_none() && in_shape_text && matches!(ev, Event::Text(_) | Event::GeneralRef(_) | Event::CData(_)) {
            continue;
        }
        writer.write_event(ev).map_err(werr)?;
    }
    Ok(writer.into_inner())
}

/// Escribe el cuerpo de un cuadro de texto con el texto nuevo (un párrafo por línea),
/// con las propiedades del cuerpo, el formato del primer párrafo y de la primera letra.
fn write_body(writer: &mut Writer<Vec<u8>>, events: &[Event<'static>], text: &str) -> AppResult<()> {
    let werr = |e: std::io::Error| AppError::Io(e);
    let name_of = |e: &Event| match e {
        Event::Start(s) | Event::Empty(s) => Some(local(s.name().as_ref())),
        Event::End(s) => Some(local(s.name().as_ref())),
        _ => None,
    };
    // Subárbol que empieza en `i` (un Start con su End, o un Empty).
    let subtree = |i: usize| -> usize {
        match &events[i] {
            Event::Empty(_) => i + 1,
            Event::Start(_) => {
                let mut depth = 0;
                for (j, e) in events.iter().enumerate().skip(i) {
                    match e {
                        Event::Start(_) => depth += 1,
                        Event::End(_) => {
                            depth -= 1;
                            if depth == 0 {
                                return j + 1;
                            }
                        }
                        _ => {}
                    }
                }
                events.len()
            }
            _ => i + 1,
        }
    };
    let first_p = events.iter().position(|e| matches!(e, Event::Start(_) | Event::Empty(_)) && name_of(e).as_deref() == Some("p"));
    // bodyPr y lstStyle (todo lo anterior al primer párrafo) se conservan.
    for e in &events[..first_p.unwrap_or(events.len())] {
        writer.write_event(e.clone()).map_err(werr)?;
    }
    let mut ppr: Vec<Event<'static>> = vec![];
    let mut rpr: Vec<Event<'static>> = vec![];
    let mut p_start: Option<Event<'static>> = None;
    if let Some(p) = first_p {
        p_start = Some(events[p].clone());
        let end = subtree(p);
        let mut i = p + 1;
        while i < end.saturating_sub(1) {
            let n = name_of(&events[i]);
            let j = subtree(i);
            match n.as_deref() {
                Some("pPr") if ppr.is_empty() => ppr = events[i..j].to_vec(),
                Some("r") if rpr.is_empty() => {
                    if let Some(k) = (i + 1..j).find(|&k| name_of(&events[k]).as_deref() == Some("rPr") && matches!(events[k], Event::Start(_) | Event::Empty(_))) {
                        rpr = events[k..subtree(k)].to_vec();
                    }
                }
                _ => {}
            }
            i = j.max(i + 1);
        }
    }
    let p_tag = match p_start {
        Some(Event::Start(s)) | Some(Event::Empty(s)) => AsRef::<str>::as_ref(&s.name()).to_string(),
        _ => "a:p".to_string(),
    };
    let prefix = p_tag.rsplit_once(':').map(|(a, _)| format!("{a}:")).unwrap_or_default();
    for line in text.split('\n') {
        writer.write_event(Event::Start(BytesStart::new(format!("{prefix}p")))).map_err(werr)?;
        for e in &ppr {
            writer.write_event(e.clone()).map_err(werr)?;
        }
        writer.write_event(Event::Start(BytesStart::new(format!("{prefix}r")))).map_err(werr)?;
        for e in &rpr {
            writer.write_event(e.clone()).map_err(werr)?;
        }
        writer.write_event(Event::Start(BytesStart::new(format!("{prefix}t")))).map_err(werr)?;
        writer.write_event(Event::Text(BytesText::new(line))).map_err(werr)?;
        writer.write_event(Event::End(BytesEnd::new(format!("{prefix}t")))).map_err(werr)?;
        writer.write_event(Event::End(BytesEnd::new(format!("{prefix}r")))).map_err(werr)?;
        writer.write_event(Event::End(BytesEnd::new(format!("{prefix}p")))).map_err(werr)?;
    }
    Ok(())
}

/// Copia el paquete reescribiendo las diapositivas visibles indicadas.
fn copy_with(src: &Path, dst: &Path, mut change: impl FnMut(usize, &str) -> AppResult<Option<Vec<u8>>>) -> AppResult<()> {
    let mut pkg = Package::open(src)?;
    let (slides, _, _) = visible_slides(&mut pkg)?;
    let index: HashMap<String, usize> = slides.into_iter().enumerate().map(|(i, p)| (p, i)).collect();
    let mut zip = pkg.zip;
    let out = std::fs::File::create(dst)?;
    let mut w = zip::ZipWriter::new(out);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|_| AppError::user("El PowerPoint está dañado."))?;
        let name = f.name().map_err(|_| AppError::user("El PowerPoint está dañado."))?.to_string();
        let mut data = vec![];
        f.read_to_end(&mut data)?;
        let data = match index.get(&name) {
            Some(&slide) => match change(slide, &String::from_utf8_lossy(&data))? {
                Some(new) => new,
                None => data,
            },
            None => data,
        };
        w.start_file(name, opts).map_err(|e| AppError::user(format!("No se pudo escribir el PowerPoint ({e}).")))?;
        w.write_all(&data)?;
    }
    w.finish().map_err(|e| AppError::user(format!("No se pudo escribir el PowerPoint ({e}).")))?;
    Ok(())
}

/// Copia sin los textos de las formas (para convertirla en el fondo).
pub fn strip_text(src: &Path, dst: &Path) -> AppResult<()> {
    copy_with(src, dst, |_, xml| rewrite_slide(xml, None).map(Some))
}

/// Copia con los textos cambiados: `edits[i]` son los cambios de la diapositiva visible `i`.
pub fn apply_texts(src: &Path, dst: &Path, edits: &HashMap<usize, SlideEdits>) -> AppResult<()> {
    copy_with(src, dst, |i, xml| match edits.get(&i).filter(|e| !e.is_empty()) {
        Some(e) => rewrite_slide(xml, Some(e)).map(Some),
        None => Ok(None),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures").join(name)
    }

    #[test]
    fn reads_text_boxes_over_the_design() {
        let l = read_layout(&fixture("Tarjeta con diseño.pptx")).unwrap();
        assert!((l.aspect - 1.7778).abs() < 0.001);
        assert_eq!(l.slides.len(), 3, "la diapositiva oculta no cuenta");
        let s1 = &l.slides[0];
        let texts: Vec<&str> = s1.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(texts, vec!["SEÑAL DE PARE", "Deténgase por completo\nantes de la línea", "Clase 3 · Señales"]);
        let title = &s1[0];
        assert_eq!(title.color, "#C8102E");
        assert!(title.bold);
        assert_eq!(title.rot, -4.0);
        assert_eq!(title.font, "DejaVu Sans");
        // 54 pt en una diapositiva de 540 pt de alto = 10 %.
        assert!((title.size - 10.0).abs() < 0.01, "{}", title.size);
        assert!((title.x - 5600000.0 / 12192000.0 * 100.0).abs() < 0.01);
        // Dentro de un grupo: centrado, al medio y en blanco.
        let tag = &s1[2];
        assert_eq!((tag.align.as_str(), tag.valign.as_str(), tag.color.as_str()), ("center", "middle", "#FFFFFF"));
        assert!((tag.y - 4700000.0 / 6858000.0 * 100.0).abs() < 0.05, "{}", tag.y);
        // Marcadores del diseño: la posición y el tamaño vienen del patrón.
        let s2 = &l.slides[1];
        assert_eq!(s2[0].text, "Qué hacer en un PARE");
        assert!(s2[0].w > 50.0 && s2[0].size > 5.0, "{:?}", s2[0]);
        assert_eq!(s2[1].text, "Detenerse por completo\nMirar a ambos lados\nContinuar solo si es seguro");
        // Abajo y a la derecha.
        let s3 = &l.slides[2];
        assert_eq!(s3[0].valign, "bottom");
        assert_eq!(s3[1].align, "right");
        assert_eq!(s3[1].color, "#FCD34D");
    }

    #[test]
    fn copies_without_text_and_with_changed_text() {
        let src = fixture("Tarjeta con diseño.pptx");
        let dir = tempfile::tempdir().unwrap();
        let bg = dir.path().join("fondo.pptx");
        strip_text(&src, &bg).unwrap();
        let l = read_layout(&bg).unwrap();
        assert_eq!(l.slides.len(), 3);
        assert!(l.slides.iter().all(|s| s.is_empty()), "sin textos: {:?}", l.slides);
        // La imagen y las formas siguen ahí.
        let mut z = zip::ZipArchive::new(std::fs::File::open(&bg).unwrap()).unwrap();
        assert!((0..z.len()).any(|i| z.by_index(i).unwrap().name().unwrap().starts_with("ppt/media/")));

        let orig = read_layout(&src).unwrap();
        let mut edits = HashMap::new();
        edits.insert(0, SlideEdits::from([(orig.slides[0][0].id.clone(), "SEÑAL DE <PARE> & más".to_string())]));
        edits.insert(1, SlideEdits::from([(orig.slides[1][1].id.clone(), "Uno\nDos".to_string())]));
        let out = dir.path().join("editado.pptx");
        apply_texts(&src, &out, &edits).unwrap();
        let l = read_layout(&out).unwrap();
        assert_eq!(l.slides[0][0].text, "SEÑAL DE <PARE> & más");
        assert_eq!(l.slides[0][0].color, "#C8102E", "conserva el formato");
        assert!(l.slides[0][0].bold);
        assert_eq!(l.slides[0][1].text, orig.slides[0][1].text, "los demás no cambian");
        assert_eq!(l.slides[1][1].text, "Uno\nDos");
        assert_eq!(l.slides[2], orig.slides[2]);
    }

    #[test]
    fn simple_presentation_with_inherited_placeholders() {
        let l = read_layout(&fixture("Prioridad de paso.pptx")).unwrap();
        assert_eq!(l.slides.len(), 4);
        assert!(l.slides.iter().all(|s| !s.is_empty()));
        let b = &l.slides[1][1];
        assert_eq!(b.text.lines().count(), 3);
        assert!((b.size - 28.0 * 12700.0 / 6858000.0 * 100.0).abs() < 0.01);
        assert_eq!(l.slides[1][0].color, "#1D4ED8");
    }

    #[test]
    fn not_a_pptx() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.pptx");
        std::fs::write(&p, b"no es un zip").unwrap();
        assert!(read_layout(&p).is_err());
    }
}
