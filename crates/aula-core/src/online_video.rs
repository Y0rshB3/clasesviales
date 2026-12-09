//! Videos en línea dentro de la aplicación.
//!
//! Si un enlace es un video de YouTube, de Vimeo o un archivo de video (.mp4,
//! .webm…), se proyecta incrustado en la pantalla de alumnos y se controla desde
//! Mi pantalla, igual que un video de la biblioteca. Necesita Internet.
//!
//! Solo se incrustan esos reproductores conocidos, armados aquí a partir del
//! identificador del video (nunca la dirección tal como la pegó el profesor).
//!
//! Los videos de otras plataformas (Facebook, TikTok, Instagram…) no se
//! incrustan: se ven en el navegador de la clase, en modo «solo el video».
//! [`classify`] dice cuál de los tres casos es cada enlace: reproductor
//! incrustado, video de otra plataforma o página web.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum VideoProvider {
    Youtube,
    Vimeo,
    /// Archivo de video en Internet (se reproduce con el reproductor propio).
    File,
}

/// Plataforma de un video que no tiene reproductor incrustado: se ve en el
/// navegador de la clase, en modo «solo el video».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum VideoSite {
    Facebook,
    Tiktok,
    Instagram,
    Dailymotion,
    Drive,
    X,
    Twitch,
    /// Cualquier otra página que el profesor marcó como video.
    Other,
}

impl VideoSite {
    /// Nombre que se le muestra al profesor («Video de Facebook»). Vacío si no se conoce.
    pub fn label(self) -> &'static str {
        match self {
            VideoSite::Facebook => "Facebook",
            VideoSite::Tiktok => "TikTok",
            VideoSite::Instagram => "Instagram",
            VideoSite::Dailymotion => "Dailymotion",
            VideoSite::Drive => "Google Drive",
            VideoSite::X => "X",
            VideoSite::Twitch => "Twitch",
            VideoSite::Other => "",
        }
    }
}

impl VideoProvider {
    /// Cómo se le dice al profesor: «Video de YouTube».
    pub fn label(self) -> &'static str {
        match self {
            VideoProvider::Youtube => "Video de YouTube",
            VideoProvider::Vimeo => "Video de Vimeo",
            VideoProvider::File => "Video en línea",
        }
    }
}

/// Cómo se le dice al profesor un video de otra plataforma: «Video de Facebook».
pub fn site_video_label(site: VideoSite) -> String {
    match site.label() {
        "" => "Video en línea".to_string(),
        name => format!("Video de {name}"),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct OnlineVideo {
    pub provider: VideoProvider,
    /// Dirección del reproductor (YouTube sin cookies, Vimeo) o del archivo.
    pub embed_url: String,
    pub thumbnail_url: Option<String>,
    /// Segundo en el que empieza (por ejemplo, `?t=90` en YouTube).
    pub start_s: f64,
}

const VIDEO_EXTENSIONS: &[&str] = &["mp4", "m4v", "webm", "ogv", "ogg", "mov"];

fn youtube_id(s: &str) -> Option<String> {
    let id: String = s.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    (id.len() == 11).then_some(id)
}

/// «90», «1m30s», «1h2m3s» → segundos.
fn parse_time(t: &str) -> f64 {
    if let Ok(n) = t.trim_end_matches('s').parse::<f64>() {
        return n.max(0.0);
    }
    let mut total = 0.0;
    let mut num = String::new();
    for c in t.chars() {
        if c.is_ascii_digit() {
            num.push(c);
        } else {
            let n: f64 = num.parse().unwrap_or(0.0);
            total += match c {
                'h' => n * 3600.0,
                'm' => n * 60.0,
                's' => n,
                _ => 0.0,
            };
            num.clear();
        }
    }
    total
}

/// Reconoce un enlace de video. Devuelve `None` si es otra cosa (se abrirá en el navegador).
pub fn detect(url: &str) -> Option<OnlineVideo> {
    let u = reqwest::Url::parse(url.trim()).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    let full_host = u.host_str()?.to_lowercase();
    let host = full_host.trim_start_matches("www.").trim_start_matches("m.");
    let query = |k: &str| u.query_pairs().find(|(key, _)| key == k).map(|(_, v)| v.to_string());
    let segments: Vec<String> = u.path_segments().map(|s| s.filter(|x| !x.is_empty()).map(String::from).collect()).unwrap_or_default();

    let youtube = match host {
        "youtube.com" | "youtube-nocookie.com" | "music.youtube.com" => match segments.first().map(String::as_str) {
            Some("watch") => query("v").and_then(|v| youtube_id(&v)),
            Some("shorts" | "embed" | "live" | "v") => segments.get(1).and_then(|s| youtube_id(s)),
            _ => None,
        },
        "youtu.be" => segments.first().and_then(|s| youtube_id(s)),
        _ => None,
    };
    if let Some(id) = youtube {
        let start = query("t").or_else(|| query("start")).map(|t| parse_time(&t)).unwrap_or(0.0);
        return Some(OnlineVideo {
            provider: VideoProvider::Youtube,
            // youtube-nocookie: sin cookies de seguimiento; enablejsapi: se controla desde Mi pantalla.
            embed_url: format!("https://www.youtube-nocookie.com/embed/{id}?enablejsapi=1&rel=0&playsinline=1&modestbranding=1&iv_load_policy=3"),
            thumbnail_url: Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")),
            start_s: start,
        });
    }

    if host == "vimeo.com" || host == "player.vimeo.com" {
        let id = segments.iter().rev().find(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))?;
        return Some(OnlineVideo {
            provider: VideoProvider::Vimeo,
            embed_url: format!("https://player.vimeo.com/video/{id}?api=1&playsinline=1&title=0&byline=0&portrait=0"),
            thumbnail_url: None,
            start_s: 0.0,
        });
    }

    let ext = segments.last()?.rsplit_once('.')?.1.to_lowercase();
    if VIDEO_EXTENSIONS.contains(&ext.as_str()) {
        let mut clean = u.clone();
        clean.set_fragment(None);
        return Some(OnlineVideo { provider: VideoProvider::File, embed_url: clean.to_string(), thumbnail_url: None, start_s: 0.0 });
    }
    None
}

// ---------------------------------------------------------------------------
// Clasificación de un enlace y videos de otras plataformas
// ---------------------------------------------------------------------------

/// Cómo se ve en clase un enlace, según su dirección.
#[derive(Debug, Clone, PartialEq)]
pub enum LinkTarget {
    /// Reproductor incrustado en la pantalla de alumnos (YouTube, Vimeo o un
    /// archivo de video): como siempre.
    Embed(OnlineVideo),
    /// Video de otra plataforma: se ve en el navegador de la clase, en modo
    /// «solo el video». `urls` son las formas de abrir el mismo video, en el
    /// orden en que se prueban («Probar de otra forma» pasa a la siguiente).
    BrowserVideo { site: VideoSite, urls: Vec<String> },
    /// Página web.
    Page,
}

/// Clasifica un enlace por su dirección. Es pura, no usa Internet y nunca
/// falla: lo que no se reconoce como video es una página.
///
/// [`detect`] se consulta primero y no cambia: YouTube, Vimeo y los archivos
/// de video siguen incrustados.
pub fn classify(url: &str) -> LinkTarget {
    if let Some(v) = detect(url) {
        return LinkTarget::Embed(v);
    }
    match site_video(url) {
        Some(v) => LinkTarget::BrowserVideo { site: v.site, urls: v.urls },
        None => LinkTarget::Page,
    }
}

/// Qué es, dentro de su plataforma, un enlace reconocido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SiteKind {
    Video,
    Reel,
    /// Publicación: puede tener video o no; no se sabe sin abrirla.
    Post,
    /// Archivo de Google Drive.
    File,
    /// Enlace corto («Compartir»): el navegador sigue la redirección por sí mismo.
    Short,
}

/// Un video de otra plataforma, reconocido por su dirección.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SiteVideo {
    pub site: VideoSite,
    pub kind: SiteKind,
    /// Identificador limpio: solo dígitos, o letras, números, «_» y «-». Las
    /// publicaciones de Facebook no tienen.
    pub id: Option<String>,
    /// Página del reproductor del sitio, armada SOLO con el identificador
    /// (nunca con texto libre de la dirección que pegó el profesor).
    pub player: Option<String>,
    /// Formas de abrirlo: primero el reproductor del sitio (si lo hay) y después
    /// la dirección tal como la pegó el profesor.
    pub urls: Vec<String>,
}

/// Reconoce un video de Facebook, Instagram, TikTok, Dailymotion, Google
/// Drive, X o Twitch (clips). `None`: no es un video de esos sitios.
///
/// Se trabaja con el nombre del sitio y los tramos de la ruta ya separados
/// (nunca con un patrón sobre toda la dirección): así un sitio con un nombre
/// parecido («facebook.com.ejemplo.org») no pasa por el de verdad.
pub(crate) fn site_video(url: &str) -> Option<SiteVideo> {
    let u = reqwest::Url::parse(url.trim()).ok()?;
    let found = recognize(&u, true)?;
    let pasted = u.to_string();
    let mut urls: Vec<String> = found.player.iter().cloned().collect();
    if !urls.contains(&pasted) {
        urls.push(pasted);
    }
    Some(SiteVideo { site: found.site, kind: found.kind, id: found.id, player: found.player, urls })
}

struct Found {
    site: VideoSite,
    kind: SiteKind,
    id: Option<String>,
    player: Option<String>,
}

/// Solo dígitos, entre `min` y `max`.
fn digits(s: Option<&str>, min: usize, max: usize) -> Option<String> {
    s.filter(|s| (min..=max).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())).map(String::from)
}

/// Letras, números, «_» y «-», entre `min` y `max`.
fn token(s: Option<&str>, min: usize, max: usize) -> Option<String> {
    s.filter(|s| (min..=max).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
        .map(String::from)
}

/// Quita UNO de los prefijos habituales («www.», «m.», «mobile.»…).
fn strip_host_prefix(host: &str) -> &str {
    ["www.", "m.", "mobile.", "web.", "mbasic.", "touch.", "business."].iter().find_map(|p| host.strip_prefix(p)).unwrap_or(host)
}

/// «es-la.facebook.com», «pt-br.facebook.com»…
fn is_facebook_language_host(host: &str) -> bool {
    host.strip_suffix(".facebook.com").is_some_and(|lang| {
        let b = lang.as_bytes();
        b.len() == 5 && b[2] == b'-' && [b[0], b[1], b[3], b[4]].iter().all(u8::is_ascii_lowercase)
    })
}

/// Reproductor de Facebook como página. `path`: «watch/?v=<id>» o «reel/<id>», ya codificado.
fn facebook_player(encoded_path: &str) -> String {
    format!("https://www.facebook.com/plugins/video.php?href=https%3A%2F%2Fwww.facebook.com%2F{encoded_path}&show_text=false")
}

/// `top_level`: es la dirección que pegó el profesor (y no la que va dentro de
/// un reproductor de Facebook, que solo se mira un nivel).
fn recognize(u: &reqwest::Url, top_level: bool) -> Option<Found> {
    use SiteKind::*;
    use VideoSite::*;
    if !matches!(u.scheme(), "http" | "https") || !u.username().is_empty() || u.password().is_some() {
        return None;
    }
    let full_host = u.host_str()?.to_lowercase();
    let host = strip_host_prefix(&full_host);
    let seg: Vec<&str> = u.path_segments().map(|s| s.filter(|x| !x.is_empty()).collect()).unwrap_or_default();
    let at = |i: usize| seg.get(i).copied();
    let last = seg.last().copied();
    let q = |k: &str| u.query_pairs().find(|(key, _)| key == k).map(|(_, v)| v.into_owned());
    let found = |site, kind, id: Option<String>, player: Option<String>| Some(Found { site, kind, id, player });

    // ---------- Facebook ----------
    if host == "fb.watch" {
        // fb.watch/<código>/ · fb.watch/v/<código>/
        let code = token(if at(0) == Some("v") { at(1) } else { at(0) }, 4, 40)?;
        return found(Facebook, Short, Some(code), None);
    }
    if host == "facebook.com" || is_facebook_language_host(host) {
        let video = |id: String| {
            let player = facebook_player(&format!("watch%2F%3Fv%3D{id}"));
            found(Facebook, Video, Some(id), Some(player))
        };
        let s0 = at(0);
        let in_query = || digits(q("v").as_deref(), 5, 25);
        if s0 == Some("watch") {
            // «/watch» sin «?v=» es la portada de videos.
            return video(in_query()?);
        }
        let video_php = matches!(s0, Some("video.php" | "photo.php")) || (s0 == Some("video") && matches!(at(1), Some("video.php" | "embed")));
        if video_php {
            if let Some(id) = in_query().or_else(|| digits(q("video_id").as_deref(), 5, 25)) {
                return video(id);
            }
        }
        if s0 == Some("reel") {
            let id = digits(at(1), 5, 25)?;
            let player = facebook_player(&format!("reel%2F{id}"));
            return found(Facebook, Reel, Some(id), Some(player));
        }
        if s0 == Some("share") {
            // /share/v/<c>/ (video) · /share/r/<c>/ (reel) · /share/p/<c>/ (publicación) · /share/<c>/
            let typed = matches!(at(1), Some("v" | "r" | "p"));
            let code = token(if typed { at(2) } else { at(1) }, 6, 40)?;
            return found(Facebook, Short, Some(code), None);
        }
        if s0 == Some("plugins") && at(1) == Some("video.php") && top_level {
            // El reproductor de Facebook: vale el video que lleva dentro, si es de Facebook.
            let inner = reqwest::Url::parse(q("href")?.trim()).ok()?;
            return recognize(&inner, false).filter(|f| f.site == Facebook);
        }
        if let Some(vi) = seg.iter().position(|s| *s == "videos") {
            if vi >= 1 && !matches!(s0, Some("groups" | "events" | "share" | "plugins")) {
                // /<página>/videos/<id>/ · /<página>/videos/<título>/<id>/ · /<página>/videos/vb.<n>/<id>/
                return video(digits(last, 5, 25).or_else(|| digits(at(vi + 1), 5, 25))?);
            }
        }
        if seg.contains(&"posts") || seg.contains(&"permalink") || matches!(s0, Some("permalink.php" | "story.php")) {
            return found(Facebook, Post, None, None);
        }
        return None;
    }

    // ---------- Instagram ----------
    if host == "instagram.com" || host == "instagr.am" {
        const KINDS: [&str; 4] = ["p", "reel", "reels", "tv"];
        if at(0) == Some("share") {
            // /share/reel/<c>/ · /share/p/<c>/ · /share/<c>/
            let code = token(if matches!(at(1), Some("reel" | "p")) { at(2) } else { at(1) }, 6, 60)?;
            return found(Instagram, Short, Some(code), None);
        }
        // «/<usuario>/reel/<código>/»: el primer tramo es el usuario.
        let is_kind = |s: Option<&str>| s.is_some_and(|s| KINDS.contains(&s));
        let skip = usize::from(seg.len() >= 3 && !is_kind(at(0)) && is_kind(at(1)));
        let kind = at(skip).filter(|s| KINDS.contains(s))?;
        let code = token(at(skip + 1), 5, 60).filter(|c| c != "audio")?;
        let kind = if kind == "reels" { "reel" } else { kind };
        let player = format!("https://www.instagram.com/{kind}/{code}/embed/");
        return found(Instagram, if kind == "p" { Post } else { Reel }, Some(code), Some(player));
    }

    // ---------- TikTok ----------
    if matches!(host, "tiktok.com" | "vm.tiktok.com" | "vt.tiktok.com") {
        if host != "tiktok.com" || at(0) == Some("t") {
            // vm.tiktok.com/<código>/ · vt.tiktok.com/<código> · tiktok.com/t/<código>
            let code = token(if host != "tiktok.com" { at(0) } else { at(1) }, 5, 20)?;
            return found(Tiktok, Short, Some(code), None);
        }
        let id = match (at(0), at(1)) {
            (Some(user), Some("video" | "photo")) if user.starts_with('@') => digits(at(2), 15, 21),
            (Some("share"), Some("video")) => digits(at(2), 15, 21),
            (Some("embed"), next) => digits(if matches!(next, Some("v2" | "v3")) { at(2) } else { next }, 15, 21),
            (Some("player"), Some("v1")) => digits(at(2), 15, 21),
            (Some("v"), page) => digits(page.map(|p| p.strip_suffix(".html").unwrap_or(p)), 15, 21),
            _ => None,
        }?;
        let player = format!("https://www.tiktok.com/player/v1/{id}?autoplay=1&rel=0");
        return found(Tiktok, Video, Some(id), Some(player));
    }

    // ---------- Dailymotion ----------
    if matches!(host, "dailymotion.com" | "geo.dailymotion.com" | "dai.ly") {
        let geo_player = host == "geo.dailymotion.com"
            && (at(0) == Some("player.html") || (at(0) == Some("player") && at(1).is_some_and(|s| s.ends_with(".html"))));
        let id = if host == "dai.ly" {
            at(0).map(String::from)
        } else if at(0) == Some("video") {
            at(1).and_then(|s| s.split('_').next()).map(String::from)
        } else if at(0) == Some("embed") && at(1) == Some("video") {
            at(2).map(String::from)
        } else if geo_player {
            q("video")
        } else {
            None
        };
        let id = id.filter(|id| (5..=24).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric()))?;
        // Sin reproductor propio fiable: se abre su página.
        return found(Dailymotion, Video, Some(id), None);
    }

    // ---------- Google Drive ----------
    if matches!(host, "drive.google.com" | "docs.google.com" | "drive.usercontent.google.com") {
        let id = match seg.iter().position(|s| *s == "d") {
            Some(di) if at(0) == Some("file") && di >= 1 => at(di + 1).map(String::from),
            _ if matches!(last, Some("open" | "uc" | "download")) => q("id"),
            _ => None,
        };
        let id = token(id.as_deref(), 25, 60)?;
        let key = token(q("resourcekey").as_deref(), 5, 40).map(|k| format!("?resourcekey={k}")).unwrap_or_default();
        let player = format!("https://drive.google.com/file/d/{id}/preview{key}");
        return found(Drive, File, Some(id), Some(player));
    }

    // ---------- X / Twitter ----------
    if matches!(host, "twitter.com" | "x.com") {
        let si = seg.iter().position(|s| matches!(*s, "status" | "statuses")).filter(|si| *si >= 1)?;
        return found(X, Post, Some(digits(at(si + 1), 5, 20)?), None);
    }

    // ---------- Twitch (clips) ----------
    if matches!(host, "clips.twitch.tv" | "twitch.tv" | "go.twitch.tv") {
        let slug = if host == "clips.twitch.tv" {
            if at(0) == Some("embed") {
                q("clip")
            } else {
                last.map(String::from)
            }
        } else {
            seg.iter().position(|s| *s == "clip").and_then(|i| at(i + 1)).map(String::from)
        };
        let slug = token(slug.as_deref(), 4, 100)?;
        let player = format!("https://clips.twitch.tv/embed?clip={slug}&autoplay=true");
        return found(Twitch, Video, Some(slug), Some(player));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn youtube_links_in_every_form() {
        for url in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com/watch?feature=share&v=dQw4w9WgXcQ",
            "https://m.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://www.youtube.com/shorts/dQw4w9WgXcQ",
            "https://www.youtube.com/embed/dQw4w9WgXcQ",
            "https://www.youtube.com/live/dQw4w9WgXcQ?si=abc",
        ] {
            let v = detect(url).unwrap_or_else(|| panic!("{url}"));
            assert_eq!(v.provider, VideoProvider::Youtube, "{url}");
            assert!(v.embed_url.starts_with("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?enablejsapi=1"), "{url}");
            assert_eq!(v.thumbnail_url.as_deref(), Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg"));
        }
        assert_eq!(detect("https://youtu.be/dQw4w9WgXcQ?t=90").unwrap().start_s, 90.0);
        assert_eq!(detect("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=1m30s").unwrap().start_s, 90.0);
    }

    #[test]
    fn vimeo_and_video_files() {
        let v = detect("https://vimeo.com/76979871").unwrap();
        assert_eq!(v.provider, VideoProvider::Vimeo);
        assert_eq!(v.embed_url, "https://player.vimeo.com/video/76979871?api=1&playsinline=1&title=0&byline=0&portrait=0");
        assert_eq!(detect("https://player.vimeo.com/video/76979871").unwrap().provider, VideoProvider::Vimeo);
        let f = detect("https://example.org/videos/Clase%201.MP4#inicio").unwrap();
        assert_eq!(f.provider, VideoProvider::File);
        assert_eq!(f.embed_url, "https://example.org/videos/Clase%201.MP4");
        assert!(detect("http://192.168.1.5/video.webm").is_some());
    }

    #[test]
    fn other_links_are_not_videos() {
        for url in [
            "https://www.youtube.com/@canal",
            "https://www.youtube.com/watch?v=corto",
            "https://youtu.be/",
            "https://ejemplo.org/ley.pdf",
            "https://ejemplo.org/",
            "javascript:alert(1)",
            "file:///C:/video.mp4",
            "no es una dirección",
            "https://evil.example/youtube.com/watch?v=dQw4w9WgXcQ",
        ] {
            assert!(detect(url).is_none(), "{url}");
        }
    }

    // ---------- Videos de otras plataformas ----------

    use SiteKind::{File as DriveFile, Post, Reel, Short, Video};
    use VideoSite::*;

    /// Enlaces que SÍ son un video de otra plataforma: dirección, sitio, tipo e identificador.
    /// (Los identificadores salen de las pruebas de yt-dlp, de iframely y de la
    /// documentación de cada sitio; solo importa su forma.)
    const SITE_VIDEOS: &[(&str, VideoSite, SiteKind, Option<&str>)] = &[
        // Facebook
        ("https://www.facebook.com/watch/?v=647537299265662", Facebook, Video, Some("647537299265662")),
        ("https://www.facebook.com/watch?v=647537299265662&ref=sharing", Facebook, Video, Some("647537299265662")),
        ("https://m.facebook.com/watch/?v=647537299265662&_rdr", Facebook, Video, Some("647537299265662")),
        ("https://www.facebook.com/watch/live/?v=1823658634322275", Facebook, Video, Some("1823658634322275")),
        ("https://www.facebook.com/radiokicksfm/videos/3676516585958356/", Facebook, Video, Some("3676516585958356")),
        (
            "https://www.facebook.com/ScottishDailyExpress/videos/former-scottish-conservative-leader/1281761502607093/",
            Facebook,
            Video,
            Some("1281761502607093"),
        ),
        ("https://www.facebook.com/ChristyClarkForBC/videos/vb.22819070941/10153870694020942/?type=2&theater", Facebook, Video, Some("10153870694020942")),
        ("https://www.facebook.com/100033620354545/videos/106560053808006/", Facebook, Video, Some("106560053808006")),
        ("https://es-la.facebook.com/ansvcol/videos/1234567890123456", Facebook, Video, Some("1234567890123456")),
        ("https://www.facebook.com/video.php?v=274175099429670", Facebook, Video, Some("274175099429670")),
        ("https://www.facebook.com/video/video.php?v=4253262701205&set=vb.1574932468&type=2", Facebook, Video, Some("4253262701205")),
        ("https://www.facebook.com/reel/1195289147628387", Facebook, Reel, Some("1195289147628387")),
        ("https://www.facebook.com/reel/1195289147628387/?s=single_unit", Facebook, Reel, Some("1195289147628387")),
        (
            "https://www.facebook.com/plugins/video.php?href=https%3A%2F%2Fwww.facebook.com%2Fgov.sg%2Fvideos%2F10154383743583686%2F&show_text=0&width=560",
            Facebook,
            Video,
            Some("10154383743583686"),
        ),
        ("https://fb.watch/abC12dEfGh/", Facebook, Short, Some("abC12dEfGh")),
        ("https://fb.watch/v/abC12dEfGh/", Facebook, Short, Some("abC12dEfGh")),
        ("https://www.facebook.com/share/v/1AbCdEfGhI/", Facebook, Short, Some("1AbCdEfGhI")),
        ("https://www.facebook.com/share/r/1AbCdEfGhI/?mibextid=wwXIfr", Facebook, Short, Some("1AbCdEfGhI")),
        ("https://www.facebook.com/share/1AbCdEfGhI/", Facebook, Short, Some("1AbCdEfGhI")),
        ("https://www.facebook.com/barackobama/posts/10153664894881749", Facebook, Post, None),
        ("https://www.facebook.com/groups/1024490957622648/permalink/1396382447100162/", Facebook, Post, None),
        ("https://m.facebook.com/story.php?story_fbid=1035862816472149&id=116132035111903", Facebook, Post, None),
        // Instagram
        ("https://www.instagram.com/reel/Chunk8-jurw/", Instagram, Reel, Some("Chunk8-jurw")),
        ("https://www.instagram.com/reels/Cop84x6u7CP/", Instagram, Reel, Some("Cop84x6u7CP")),
        ("https://www.instagram.com/p/BQ0eAlwhDrw/?igsh=abc", Instagram, Post, Some("BQ0eAlwhDrw")),
        ("https://instagram.com/p/aye83DjauH/?foo=bar#abc", Instagram, Post, Some("aye83DjauH")),
        ("https://www.instagram.com/tv/BkfuX9UB-eK/", Instagram, Reel, Some("BkfuX9UB-eK")),
        ("https://www.instagram.com/marvelskies.fc/reel/CWqAgUZgCku/", Instagram, Reel, Some("CWqAgUZgCku")),
        ("http://instagram.com/p/9o6LshA7zy/embed/", Instagram, Post, Some("9o6LshA7zy")),
        ("https://www.instagram.com/share/reel/BAbCdEfGhI", Instagram, Short, Some("BAbCdEfGhI")),
        // TikTok
        ("https://www.tiktok.com/@scout2015/video/6718335390845095173", Tiktok, Video, Some("6718335390845095173")),
        ("https://www.tiktok.com/@scout2015/video/6718335390845095173?is_from_webapp=1&sender_device=pc", Tiktok, Video, Some("6718335390845095173")),
        ("https://m.tiktok.com/v/6718335390845095173.html", Tiktok, Video, Some("6718335390845095173")),
        ("https://www.tiktok.com/share/video/7668090902816017671/", Tiktok, Video, Some("7668090902816017671")),
        ("https://www.tiktok.com/embed/v2/6718335390845095173", Tiktok, Video, Some("6718335390845095173")),
        ("https://www.tiktok.com/player/v1/6718335390845095173?music_info=1", Tiktok, Video, Some("6718335390845095173")),
        ("https://vm.tiktok.com/ZTR45GpSF/", Tiktok, Short, Some("ZTR45GpSF")),
        ("https://vt.tiktok.com/ZSe4FqkKd", Tiktok, Short, Some("ZSe4FqkKd")),
        ("https://www.tiktok.com/t/ZTRC5xgJp", Tiktok, Short, Some("ZTRC5xgJp")),
        // Dailymotion
        ("https://www.dailymotion.com/video/x8u4owg", Dailymotion, Video, Some("x8u4owg")),
        ("http://www.dailymotion.com/video/x5kesuj_office-christmas-party-review_news", Dailymotion, Video, Some("x5kesuj")),
        ("https://www.dailymotion.com/embed/video/x8u4owg", Dailymotion, Video, Some("x8u4owg")),
        ("https://dai.ly/x94cnnk", Dailymotion, Video, Some("x94cnnk")),
        ("https://geo.dailymotion.com/player.html?video=x89eyek&mute=true", Dailymotion, Video, Some("x89eyek")),
        ("https://geo.dailymotion.com/player/xmyye.html?video=x93blhi", Dailymotion, Video, Some("x93blhi")),
        // Google Drive
        ("https://drive.google.com/file/d/1RAGWRgzn85TXCaCk4gxnwF6TGUaZatzE/view", Drive, DriveFile, Some("1RAGWRgzn85TXCaCk4gxnwF6TGUaZatzE")),
        ("https://drive.google.com/file/d/1RAGWRgzn85TXCaCk4gxnwF6TGUaZatzE/view?usp=sharing", Drive, DriveFile, Some("1RAGWRgzn85TXCaCk4gxnwF6TGUaZatzE")),
        ("https://drive.google.com/file/d/0ByeS4oOUV-49Zzh4R1J6R09zazQ/edit?pli=1", Drive, DriveFile, Some("0ByeS4oOUV-49Zzh4R1J6R09zazQ")),
        ("https://drive.google.com/file/d/0B-vUyvmDLdWDcEt4WjBqcmI2XzQ/preview?resourcekey=0-abcDEF123", Drive, DriveFile, Some("0B-vUyvmDLdWDcEt4WjBqcmI2XzQ")),
        ("https://drive.google.com/open?id=0B2fjwgkl1A_CX083Tkowdmt6d28", Drive, DriveFile, Some("0B2fjwgkl1A_CX083Tkowdmt6d28")),
        ("https://drive.google.com/uc?id=1IP0o8dHcQrIHGgVyp0Ofvx2cGfLzyO1x&export=download", Drive, DriveFile, Some("1IP0o8dHcQrIHGgVyp0Ofvx2cGfLzyO1x")),
        // X / Twitter
        ("https://x.com/ansvcol/status/1790000000000000000", X, Post, Some("1790000000000000000")),
        ("https://twitter.com/i/web/status/1790000000000000000", X, Post, Some("1790000000000000000")),
        ("https://mobile.twitter.com/user/status/1790000000000000000/video/1", X, Post, Some("1790000000000000000")),
        // Twitch (clips)
        ("https://clips.twitch.tv/FaintLightGullWholeWheat", Twitch, Video, Some("FaintLightGullWholeWheat")),
        (
            "https://www.twitch.tv/xqc/clip/CulturedAmazingKuduDatSheffy-TiZ_-ixAGYR3y2Uy",
            Twitch,
            Video,
            Some("CulturedAmazingKuduDatSheffy-TiZ_-ixAGYR3y2Uy"),
        ),
        ("https://clips.twitch.tv/embed?clip=InquisitiveBreakableYogurtJebaited", Twitch, Video, Some("InquisitiveBreakableYogurtJebaited")),
        ("https://m.twitch.tv/clip/FaintLightGullWholeWheat", Twitch, Video, Some("FaintLightGullWholeWheat")),
    ];

    /// Enlaces que NO son un video de esos sitios: se abren como una página cualquiera.
    /// Incluye los sitios con nombre parecido al de verdad.
    const NOT_SITE_VIDEOS: &[&str] = &[
        "https://www.facebook.com/ansvcol",
        "https://www.facebook.com/watch/",
        "https://www.facebook.com/events/1509582499515440",
        "https://www.facebook.com/marketplace/item/123456789012345/",
        "https://www.facebook.com/plugins/video.php?href=https%3A%2F%2Fevil.example%2Fvideos%2F123456",
        "https://www.instagram.com/ansvcol/",
        "https://www.instagram.com/stories/fruits_zipper/3570766765028588805/",
        "https://www.instagram.com/reels/audio/1234567890/",
        "https://www.tiktok.com/@scout2015",
        "https://www.tiktok.com/tag/seguridadvial",
        "https://www.tiktok.com/@scout2015/video/abc",
        "https://www.dailymotion.com/playlist/xv4bw",
        "https://drive.google.com/drive/folders/1dQ4sx0-__Nvg65rxTSgQrl7VyW_FZ9QI",
        "https://docs.google.com/document/d/1AbC/edit",
        "https://x.com/ansvcol",
        "https://www.twitch.tv/xqc",
        "https://www.twitch.tv/videos/1234567890",
        "https://evil.example/facebook.com/watch/?v=647537299265662",
        "https://facebook.com.evil.example/watch/?v=647537299265662",
        "https://www.facebook.com@evil.example/watch/?v=647537299265662",
        "https://notfacebook.com/watch/?v=647537299265662",
        "https://tiktok.com.evil.example/@a/video/6718335390845095173",
        "javascript:alert(1)",
        "file:///C:/video.mp4",
        "no es una dirección",
    ];

    /// El reproductor que corresponde a un identificador, escrito aquí de nuevo
    /// (no con el código que se prueba).
    fn expected_player(site: VideoSite, kind: SiteKind, id: &str, url: &str) -> Option<String> {
        Some(match (site, kind) {
            (Facebook, Video) => format!("https://www.facebook.com/plugins/video.php?href=https%3A%2F%2Fwww.facebook.com%2Fwatch%2F%3Fv%3D{id}&show_text=false"),
            (Facebook, Reel) => format!("https://www.facebook.com/plugins/video.php?href=https%3A%2F%2Fwww.facebook.com%2Freel%2F{id}&show_text=false"),
            (Tiktok, Video) => format!("https://www.tiktok.com/player/v1/{id}?autoplay=1&rel=0"),
            (Instagram, Post) => format!("https://www.instagram.com/p/{id}/embed/"),
            (Instagram, Reel) if url.contains("/tv/") => format!("https://www.instagram.com/tv/{id}/embed/"),
            (Instagram, Reel) => format!("https://www.instagram.com/reel/{id}/embed/"),
            (Drive, DriveFile) if url.contains("resourcekey=0-abcDEF123") => format!("https://drive.google.com/file/d/{id}/preview?resourcekey=0-abcDEF123"),
            (Drive, DriveFile) => format!("https://drive.google.com/file/d/{id}/preview"),
            (Twitch, Video) => format!("https://clips.twitch.tv/embed?clip={id}&autoplay=true"),
            // Enlaces cortos, publicaciones, Dailymotion y X: solo su propia página.
            _ => return None,
        })
    }

    #[test]
    fn se_reconocen_los_videos_de_otras_plataformas() {
        assert_eq!(SITE_VIDEOS.len() + NOT_SITE_VIDEOS.len(), 83, "los 83 casos de la especificación");
        for &(url, site, kind, id) in SITE_VIDEOS {
            let v = site_video(url).unwrap_or_else(|| panic!("no se reconoció: {url}"));
            assert_eq!((v.site, v.kind, v.id.as_deref()), (site, kind, id), "{url}");
            // El identificador nunca trae nada raro.
            if let Some(id) = &v.id {
                assert!(id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'), "{url}: {id}");
            }
            // El reproductor se arma solo con el identificador, nunca con texto libre de la dirección.
            assert_eq!(v.player, id.and_then(|id| expected_player(site, kind, id, url)), "{url}");
            // Formas de abrirlo: el reproductor del sitio (si lo hay) y la dirección que se pegó.
            let pasted = reqwest::Url::parse(url).unwrap().to_string();
            let expected: Vec<String> = match &v.player {
                Some(p) if *p != pasted => vec![p.clone(), pasted],
                _ => vec![pasted],
            };
            assert_eq!(v.urls, expected, "{url}");
            assert!(v.urls.iter().all(|u| u.starts_with("https://") || u.starts_with("http://")), "{url}");
            // Y `classify` dice lo mismo.
            assert_eq!(classify(url), LinkTarget::BrowserVideo { site, urls: v.urls.clone() }, "{url}");
            assert!(detect(url).is_none(), "{url}: no es de los que se incrustan");
        }
    }

    #[test]
    fn lo_que_no_es_un_video_de_esos_sitios_es_una_pagina() {
        for url in NOT_SITE_VIDEOS {
            assert!(site_video(url).is_none(), "{url}");
            assert_eq!(classify(url), LinkTarget::Page, "{url}");
        }
        // Otros sitios con nombre parecido, usuario en la dirección u otro tipo de dirección.
        for url in [
            "https://facebook.com.ejemplo.org/reel/1195289147628387",
            "https://xfacebook.com/reel/1195289147628387",
            "https://ab-cd.facebook.com.ejemplo.org/watch/?v=647537299265662",
            "https://abc-de.facebook.com/watch/?v=647537299265662",
            "https://fb.watch.ejemplo.org/abC12dEfGh/",
            "https://instagram.com.ejemplo.org/reel/Chunk8-jurw/",
            "https://notinstagram.com/reel/Chunk8-jurw/",
            "https://vm.tiktok.com.ejemplo.org/ZTR45GpSF/",
            "https://dai.ly.ejemplo.org/x94cnnk",
            "https://drive.google.com.ejemplo.org/file/d/1RAGWRgzn85TXCaCk4gxnwF6TGUaZatzE/view",
            "https://x.com.ejemplo.org/ansvcol/status/1790000000000000000",
            "https://ejemplo.org/x.com/ansvcol/status/1790000000000000000",
            "https://clips.twitch.tv.ejemplo.org/FaintLightGullWholeWheat",
            "https://usuario:clave@www.tiktok.com/@scout2015/video/6718335390845095173",
            "https://usuario@x.com/ansvcol/status/1790000000000000000",
            "ftp://www.facebook.com/reel/1195289147628387",
            // Identificadores con algo más que su forma.
            "https://www.facebook.com/reel/1195289147628387abc",
            "https://www.facebook.com/watch/?v=12",
            "https://www.tiktok.com/@scout2015/video/671833539084509517300000",
            "https://www.instagram.com/reel/abc%20def/",
            "https://clips.twitch.tv/embed?clip=a%26b%3Dc",
            "https://drive.google.com/file/d/corto/view",
            "",
        ] {
            assert!(site_video(url).is_none(), "{url}");
            assert_eq!(classify(url), LinkTarget::Page, "{url}");
        }
    }

    #[test]
    fn clasificar_un_enlace() {
        // YouTube, Vimeo y los archivos de video siguen incrustados: `detect` manda.
        for url in ["https://youtu.be/dQw4w9WgXcQ", "https://vimeo.com/76979871", "https://ejemplo.org/video.mp4"] {
            assert_eq!(classify(url), LinkTarget::Embed(detect(url).unwrap()), "{url}");
        }
        // Un video de Facebook: primero su reproductor, después la dirección que se pegó.
        assert_eq!(
            classify("  https://www.facebook.com/ansvcol/videos/1234567890123456?mibextid=x  "),
            LinkTarget::BrowserVideo {
                site: Facebook,
                urls: vec![
                    "https://www.facebook.com/plugins/video.php?href=https%3A%2F%2Fwww.facebook.com%2Fwatch%2F%3Fv%3D1234567890123456&show_text=false".into(),
                    "https://www.facebook.com/ansvcol/videos/1234567890123456?mibextid=x".into(),
                ],
            }
        );
        // Un enlace corto solo tiene una forma: la redirección la sigue el navegador.
        assert_eq!(classify("https://fb.watch/abC12dEfGh/"), LinkTarget::BrowserVideo { site: Facebook, urls: vec!["https://fb.watch/abC12dEfGh/".into()] });
        assert_eq!(classify("https://vm.tiktok.com/ZTR45GpSF/"), LinkTarget::BrowserVideo { site: Tiktok, urls: vec!["https://vm.tiktok.com/ZTR45GpSF/".into()] });
        // Si lo que se pegó ya es el reproductor, no se repite.
        assert_eq!(
            classify("https://drive.google.com/file/d/1RAGWRgzn85TXCaCk4gxnwF6TGUaZatzE/preview"),
            LinkTarget::BrowserVideo { site: Drive, urls: vec!["https://drive.google.com/file/d/1RAGWRgzn85TXCaCk4gxnwF6TGUaZatzE/preview".into()] }
        );
        // Todo lo demás es una página.
        for url in ["https://www.runt.gov.co/consulta", "https://www.google.com/search?q=glorietas", "https://www.facebook.com/ansvcol"] {
            assert_eq!(classify(url), LinkTarget::Page, "{url}");
        }
        // Cómo se le dice al profesor.
        assert_eq!(site_video_label(Facebook), "Video de Facebook");
        assert_eq!(site_video_label(Tiktok), "Video de TikTok");
        assert_eq!(site_video_label(Drive), "Video de Google Drive");
        assert_eq!(site_video_label(Other), "Video en línea");
        assert_eq!(VideoProvider::Youtube.label(), "Video de YouTube");
    }
}
