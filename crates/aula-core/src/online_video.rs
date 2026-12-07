//! Videos en línea dentro de la aplicación.
//!
//! Si un enlace es un video de YouTube, de Vimeo o un archivo de video (.mp4,
//! .webm…), se proyecta incrustado en la pantalla de alumnos y se controla desde
//! Mi pantalla, igual que un video de la biblioteca. Necesita Internet.
//!
//! Solo se incrustan esos reproductores conocidos, armados aquí a partir del
//! identificador del video (nunca la dirección tal como la pegó el profesor).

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
}
