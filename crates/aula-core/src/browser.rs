//! Navegador de la clase: qué direcciones se pueden abrir, cómo se abre cada
//! enlace, la comprobación de conexión y la regla ÚNICA que decide dónde está la
//! ventana del navegador ([`browser_want`]).
//!
//! Todo aquí es puro (sin estado ni candados), salvo [`http_preflight`], que
//! hace una petición a Internet.

use std::future::Future;
use std::net::IpAddr;
use std::time::Duration;

pub use reqwest::Url;

use crate::classroom::{BrowserKind, BrowserOrigin, ClassroomState, StageMode};
use crate::error::{AppError, AppResult};
use crate::models::{LinkInfo, LinkMode, LinkOpts, LinkTargetKind, Resource, ResourceKind};
use crate::online_video::{classify, site_video_label, LinkTarget, OnlineVideo, VideoSite};
use crate::platform::{BrowserFailure, BrowserPage, BrowserPlace, BrowserWant, MonitorInfo};

/// Mensaje cuando una dirección no se puede abrir en el navegador de la clase.
pub const REFUSED_ADDRESS: &str = "Esa dirección no se puede abrir aquí.";

/// Buscador para lo que el profesor escribe y no es una dirección.
const SEARCH_URL: &str = "https://www.google.com/search";

// ---------------------------------------------------------------------------
// Direcciones
// ---------------------------------------------------------------------------

/// ¿Se puede abrir esta dirección en el navegador de la clase?
///
/// Solo la web pública: `http` y `https`, sin usuario ni contraseña en la
/// dirección, y nunca este mismo equipo. En Windows la propia aplicación es
/// `http://tauri.localhost` y los materiales están en `http://aula.localhost`:
/// por eso no basta con exigir http o https.
///
/// La usa el núcleo antes de abrir nada y el anfitrión en cada navegación.
pub fn allowed_url(url: &Url) -> bool {
    allowed(url, false)
}

/// Igual que [`allowed_url`], pero deja pasar las direcciones numéricas de este
/// equipo (127.0.0.1). SOLO para las pruebas automáticas, donde el «sitio
/// externo» vive en este equipo. `localhost` y `*.localhost` siguen prohibidos.
pub fn allowed_url_for_tests(url: &Url) -> bool {
    allowed(url, true)
}

fn allowed(url: &Url, loopback_ip: bool) -> bool {
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    match site(url) {
        Some(Site::Name(d)) => {
            let d = d.trim_end_matches('.').to_ascii_lowercase();
            !(d.is_empty() || d == "localhost" || d.ends_with(".localhost"))
        }
        Some(Site::Ip(ip)) => {
            // «::ffff:127.0.0.1» es 127.0.0.1 escrito de otra forma.
            let ip = match ip {
                IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(ip),
                v4 => v4,
            };
            !ip.is_unspecified() && (loopback_ip || !ip.is_loopback())
        }
        None => false,
    }
}

/// El sitio de una dirección: un nombre o una dirección numérica.
enum Site<'a> {
    Name(&'a str),
    Ip(IpAddr),
}

fn site(url: &Url) -> Option<Site<'_>> {
    // Las direcciones numéricas llegan ya normalizadas («127.1» → «127.0.0.1»; IPv6 entre corchetes).
    let host = url.host_str()?;
    Some(match host.trim_start_matches('[').trim_end_matches(']').parse::<IpAddr>() {
        Ok(ip) => Site::Ip(ip),
        Err(_) => Site::Name(host),
    })
}

/// Lo que el profesor escribe en la caja → la dirección que se abre.
///
/// - Una dirección completa (`https://…`) se abre tal cual.
/// - Algo sin espacios que parece un sitio (`runt.gov.co/consulta`) se abre con `https://`.
/// - Cualquier otra cosa se busca (con el filtro de contenido para adultos activado: es un aula).
///
/// Lo que no es la web pública (`javascript:`, `file:`, este mismo equipo) se rechaza.
pub fn resolve_address(text: &str) -> AppResult<String> {
    let refused = || AppError::user(REFUSED_ADDRESS);
    let t = crate::util::clean_text(text, 2001);
    if t.is_empty() {
        return Err(AppError::user("Escriba una dirección o lo que quiere buscar."));
    }
    if t.chars().count() > 2000 {
        return Err(refused());
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return match Url::parse(&t) {
            Ok(u) if allowed_url(&u) => Ok(u.to_string()),
            _ => Err(refused()),
        };
    }
    if !t.contains(char::is_whitespace) {
        // Otro tipo de dirección («javascript:», «file:», «C:\…»): ni se abre ni se busca.
        // «sitio.com:8080» no lo es: después de los dos puntos va un número.
        if let Some((scheme, rest)) = t.split_once(':') {
            let scheme_like = scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-'));
            let port = rest.split(['/', '?', '#']).next().unwrap_or("");
            let port_like = !port.is_empty() && port.chars().all(|c| c.is_ascii_digit());
            if scheme_like && !port_like {
                return Err(refused());
            }
        }
        if t.contains('.') && !t.contains('@') {
            if let Ok(u) = Url::parse(&format!("https://{t}")) {
                if looks_like_a_site(&u, &t) {
                    return if allowed_url(&u) { Ok(u.to_string()) } else { Err(refused()) };
                }
            }
        }
    }
    let search = Url::parse_with_params(SEARCH_URL, [("q", t.as_str()), ("hl", "es"), ("safe", "active")]).map_err(|_| refused())?;
    Ok(search.to_string())
}

/// «runt.gov.co» o «192.168.1.5» son sitios; «art.131» o «3.5» son texto para buscar.
fn looks_like_a_site(u: &Url, typed: &str) -> bool {
    match site(u) {
        Some(Site::Name(d)) => {
            let last = d.trim_end_matches('.').rsplit('.').next().unwrap_or("");
            d.contains('.') && (last.starts_with("xn--") || (last.len() >= 2 && last.chars().all(|c| c.is_ascii_alphabetic())))
        }
        // Una dirección numérica solo si se escribió completa (cuatro números).
        Some(Site::Ip(IpAddr::V4(_))) => {
            let host = typed.split(['/', '?', '#', ':']).next().unwrap_or("");
            host.split('.').count() == 4
        }
        Some(Site::Ip(IpAddr::V6(_))) => true,
        None => false,
    }
}

/// Nombre del sitio de una dirección («www.runt.gov.co»): es lo único de la
/// dirección que puede llegar a la pantalla de alumnos. Vacío si no se entiende.
pub fn site_of(url: &str) -> String {
    Url::parse(url.trim()).ok().and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase())).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Cómo se abre un enlace en clase
// ---------------------------------------------------------------------------

/// Cómo se abre en clase un material de tipo enlace.
#[derive(Debug, Clone, PartialEq)]
pub enum LinkPlan {
    /// Reproductor incrustado en la pantalla de alumnos (YouTube, Vimeo o un
    /// archivo de video): como siempre.
    Embed(OnlineVideo),
    /// En el navegador de la clase. `urls` son las formas de abrir lo mismo y
    /// `variant` la que se usa primero.
    Browser { kind: BrowserKind, urls: Vec<String>, variant: u8 },
    /// Fuera de la aplicación («Abrir en el navegador»): no hay navegador de la
    /// clase o la dirección no se puede abrir en él.
    External,
}

/// Decide cómo se abre un enlace. Es pura y no usa Internet: se llama cada vez
/// que se arma la pantalla de alumnos.
///
/// `browser`: hay navegador de la clase (el anfitrión lo tiene y el profesor no
/// lo apagó en Ajustes). Sin él, todo lo que no es un video incrustado queda
/// como antes de que existiera el navegador.
pub fn link_plan(r: &Resource, browser: bool) -> LinkPlan {
    let Some(url) = r.url.as_deref().filter(|_| r.kind == ResourceKind::Link) else {
        return LinkPlan::External;
    };
    plan_link(url, r.link_opts.unwrap_or_default(), browser)
}

/// Lo mismo que [`link_plan`], a partir de la dirección y de lo que el profesor
/// eligió en «Cómo abrirlo»:
///
/// | Elegido | YouTube, Vimeo, archivo de video | Video de otra plataforma | Otra página |
/// |---|---|---|---|
/// | Automático | incrustado | navegador, «solo el video» | navegador, página |
/// | Como video | navegador, «solo el video» | navegador, «solo el video» | navegador, «solo el video» |
/// | Como página web | navegador, página | navegador, página | navegador, página |
/// | Fuera de la aplicación | fuera | fuera | fuera |
///
/// Sin navegador de la clase (o con una dirección que no se puede abrir en él)
/// no hay «navegador»: lo incrustable sigue incrustado y lo demás se abre fuera.
pub fn plan_link(url: &str, opts: LinkOpts, browser: bool) -> LinkPlan {
    if opts.mode == LinkMode::External {
        return LinkPlan::External;
    }
    let open = |kind: BrowserKind, urls: Vec<String>| {
        // Por si acaso: solo direcciones que el navegador de la clase puede abrir.
        let urls: Vec<String> = urls.into_iter().filter(|u| Url::parse(u).is_ok_and(|u| allowed_url(&u))).collect();
        match urls.len() {
            0 => LinkPlan::External,
            n => LinkPlan::Browser { kind, variant: (opts.variant as usize).min(n - 1) as u8, urls },
        }
    };
    // La dirección que pegó el profesor, si hay navegador de la clase y la puede abrir.
    let pasted = Url::parse(url.trim()).ok().filter(|u| browser && allowed_url(u)).map(|u| u.to_string());
    match (opts.mode, classify(url), pasted) {
        (_, LinkTarget::Embed(v), None) | (LinkMode::Auto, LinkTarget::Embed(v), _) => LinkPlan::Embed(v),
        (_, _, None) | (LinkMode::External, ..) => LinkPlan::External,
        (LinkMode::Auto | LinkMode::Video, LinkTarget::BrowserVideo { site, urls }, Some(_)) => open(BrowserKind::Video { site }, urls),
        (LinkMode::Video, _, Some(pasted)) => open(BrowserKind::Video { site: VideoSite::Other }, vec![pasted]),
        (LinkMode::Auto | LinkMode::Page, _, Some(pasted)) => open(BrowserKind::Page, vec![pasted]),
    }
}

/// Cómo se le dice al profesor una página que no es un video.
pub const PAGE_LABEL: &str = "Página web";

/// Qué es un enlace y cómo se abre, para decírselo al profesor (la pista del
/// diálogo, las etiquetas de Materiales y los botones de la clase).
/// `None`: el texto no es una dirección web.
///
/// `target` es lo que resulta de [`plan_link`]; `label` dice qué es el enlace
/// («Video de Facebook», «Página web»…) y, si se abre fuera de la aplicación,
/// sigue diciendo lo que es por su dirección.
pub fn link_info(url: &str, opts: LinkOpts, browser: bool) -> Option<LinkInfo> {
    let parsed = Url::parse(url.trim()).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
    let site = parsed.host_str()?.to_ascii_lowercase();
    let by_address = classify(url);
    let (provider, video_site) = match &by_address {
        LinkTarget::Embed(v) => (Some(v.provider), None),
        LinkTarget::BrowserVideo { site, .. } => (None, Some(*site)),
        LinkTarget::Page => (None, None),
    };
    let video_label = || match (provider, video_site) {
        (Some(p), _) => p.label().to_string(),
        (None, Some(s)) => site_video_label(s),
        (None, None) => site_video_label(VideoSite::Other),
    };
    let (target, label, variants) = match plan_link(url, opts, browser) {
        LinkPlan::Embed(v) => (LinkTargetKind::Embed, v.provider.label().to_string(), 0),
        LinkPlan::Browser { kind: BrowserKind::Video { .. }, urls, .. } => (LinkTargetKind::BrowserVideo, video_label(), urls.len()),
        LinkPlan::Browser { kind: BrowserKind::Page, urls, .. } => (LinkTargetKind::Page, PAGE_LABEL.to_string(), urls.len()),
        LinkPlan::External if provider.is_some() || video_site.is_some() => (LinkTargetKind::External, video_label(), 0),
        LinkPlan::External => (LinkTargetKind::External, PAGE_LABEL.to_string(), 0),
    };
    Some(LinkInfo { target, label, site, provider, video_site, variants: variants as u32 })
}

// ---------------------------------------------------------------------------
// Comprobación de conexión
// ---------------------------------------------------------------------------

const PREFLIGHT_TIMEOUT: Duration = Duration::from_secs(4);
const PROBE_TIMEOUT: Duration = Duration::from_millis(1500);
/// Responde siempre que haya Internet (es el mismo sitio de las búsquedas). Solo
/// se le pregunta cuando la página pedida no respondió, para saber qué decirle
/// al profesor: «No hay Internet» o «Revise la dirección».
const ONLINE_PROBE: &str = "https://www.google.com/generate_204";
const USER_AGENT: &str = concat!("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AulaDigital/", env!("CARGO_PKG_VERSION"));

/// ¿Se puede llegar al sitio de esa dirección? Se pregunta antes de abrir una
/// página, para no dejar una ventana en blanco (o un error del navegador en
/// inglés) delante de los alumnos.
///
/// Cualquier respuesta del sitio cuenta como «sí» (también un 404 o un 500):
/// lo que la página muestre lo decide después el navegador de verdad. Solo es
/// «no» cuando no se llega al sitio: sin red, el nombre no existe, nadie
/// responde o pasan 4 segundos. Solo se pregunta por el sitio (`https://sitio/`),
/// nunca se envía el resto de la dirección.
pub async fn http_preflight(url: String) -> Result<(), BrowserFailure> {
    preflight_with(&url, PREFLIGHT_TIMEOUT, || async { reach(ONLINE_PROBE, PROBE_TIMEOUT).await }).await
}

/// Como [`http_preflight`], con el tiempo de espera y la forma de saber si hay
/// Internet a elección (pruebas).
pub async fn preflight_with<F, Fut>(url: &str, timeout: Duration, online: F) -> Result<(), BrowserFailure>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = bool>,
{
    let Ok(mut site) = Url::parse(url.trim()) else {
        return Err(BrowserFailure::NotFound);
    };
    if !matches!(site.scheme(), "http" | "https") || site.host_str().is_none() {
        return Err(BrowserFailure::NotFound);
    }
    site.set_path("/");
    site.set_query(None);
    site.set_fragment(None);
    if reach(site.as_str(), timeout).await {
        return Ok(());
    }
    Err(if online().await { BrowserFailure::NotFound } else { BrowserFailure::Offline })
}

/// Pide la dirección y dice si se llegó al sitio.
async fn reach(url: &str, timeout: Duration) -> bool {
    let Ok(u) = Url::parse(url) else { return false };
    let mut builder = reqwest::Client::builder().timeout(timeout).redirect(reqwest::redirect::Policy::none()).user_agent(USER_AGENT);
    if is_local(&u) {
        builder = builder.no_proxy();
    }
    let Ok(client) = builder.build() else { return false };
    match client.get(u).send().await {
        Ok(_) => true,
        Err(e) => !is_network_failure(&e),
    }
}

/// Equipos de la red local (la intranet del colegio): se piden sin proxy.
fn is_local(u: &Url) -> bool {
    match site(u) {
        Some(Site::Ip(IpAddr::V4(ip))) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Some(Site::Ip(IpAddr::V6(ip))) => ip.is_loopback(),
        Some(Site::Name(d)) => d.eq_ignore_ascii_case("localhost"),
        None => false,
    }
}

/// ¿El error significa que no se llegó al sitio? (sin red, nombre que no existe,
/// conexión rechazada, sin respuesta a tiempo).
///
/// Si se llegó al sitio pero falló lo que vino después (el cifrado, el
/// certificado, una respuesta a medias), NO es un fallo de red: el sitio está
/// ahí, y si la página se puede mostrar o no lo decide el navegador de verdad,
/// que acepta cifrados antiguos que esta comprobación no entiende.
fn is_network_failure(e: &reqwest::Error) -> bool {
    if e.is_timeout() {
        return true;
    }
    if !e.is_connect() {
        // Ya había conexión: el sitio respondió algo, aunque no se entendiera.
        return false;
    }
    // Al conectar puede fallar la red (el sistema da su propio tipo de error) o
    // el cifrado, que llega como un error «de otro tipo» fabricado por el programa.
    let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(e);
    while let Some(err) = cause {
        if let Some(io) = err.downcast_ref::<std::io::Error>() {
            use std::io::ErrorKind::{InvalidData, Other, UnexpectedEof};
            if io.raw_os_error().is_none() && matches!(io.kind(), Other | InvalidData | UnexpectedEof) {
                return false;
            }
        }
        cause = err.source();
    }
    true
}

// ---------------------------------------------------------------------------
// La regla única: dónde está la ventana del navegador
// ---------------------------------------------------------------------------

/// Decide qué debe estar haciendo la ventana del navegador de la clase. Es el
/// ÚNICO lugar que la muestra o la oculta: `Core::publish` la llama después de
/// cada cambio de estado y le pasa el resultado al anfitrión.
///
/// Se cumple la primera regla que corresponda:
///
/// | # | Condición | Página | Lugar | Sonido |
/// |---|---|---|---|---|
/// | 1 | no hay navegador, no hay página o todavía no se pudo abrir | ninguna | oculta | no |
/// | 2 | se muestra a los alumnos y la pantalla está oculta (tecla B) | se conserva | oculta | no |
/// | 3 | la página falló | se conserva | oculta | no |
/// | 4 | se muestra a los alumnos, pero lo que toca ver ahora es otra cosa (espera, pausa, código QR) | se conserva | oculta | no |
/// | 5 | se muestra a los alumnos y hay proyector | se conserva | proyectada | sí |
/// | 6 | se muestra a los alumnos y no hay proyector (ensayo) | se conserva | en la pantalla del profesor | sí |
/// | 7 | «solo para mí» | se conserva | en la pantalla del profesor | no |
/// | 8 | cualquier otro caso | se conserva | oculta | no |
///
/// Las reglas 2 y 4 son sobre lo que ven los alumnos: no esconden la ventana
/// que el profesor mira solo él (regla 7), que nunca tiene sonido.
pub fn browser_want(cs: &ClassroomState, monitors: &[MonitorInfo]) -> BrowserWant {
    // 1
    let Some(b) = cs.browser.as_ref().filter(|b| cs.browser_caps.is_some() && b.nav > 0) else {
        return BrowserWant::none();
    };
    let want = |place: BrowserPlace, monitor: Option<MonitorInfo>, sound: bool| BrowserWant {
        page: Some(BrowserPage { epoch: b.epoch, nav: b.nav, url: b.url.clone() }),
        place,
        monitor,
        sound,
        cinema: b.cinema,
        zoom: b.zoom,
    };
    let hidden = || want(BrowserPlace::Hidden, None, false);
    // ¿Lo que toca ver ahora en la pantalla de alumnos es esta página?
    let on_stage = match b.origin {
        BrowserOrigin::Item { stop } => {
            cs.mode == StageMode::Item && cs.session.as_ref().is_some_and(|s| s.showing && s.stop_index == stop)
        }
        BrowserOrigin::AdHoc => cs.mode == StageMode::Browser && cs.session.is_some(),
    };
    // 2
    if b.shown && cs.blank {
        return hidden();
    }
    // 3
    if b.error.is_some() {
        return hidden();
    }
    // 4
    if b.shown && !on_stage {
        return hidden();
    }
    if b.shown {
        if cs.projector.open {
            // 5 (si no se sabe en qué pantalla está el proyector, no se muestra en ninguna)
            let monitor = cs.projector.monitor_id.as_ref().and_then(|id| monitors.iter().find(|m| &m.id == id));
            return match monitor {
                Some(m) => want(BrowserPlace::Projected, Some(m.clone()), true),
                None => hidden(),
            };
        }
        // 6
        return want(BrowserPlace::Private, None, true);
    }
    // 7
    if b.private {
        return want(BrowserPlace::Private, None, false);
    }
    // 8
    hidden()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classroom::*;
    use crate::models::*;
    use crate::platform::BrowserCaps;

    // ---------- Direcciones ----------

    #[test]
    fn lo_que_escribe_el_profesor_se_vuelve_una_direccion() {
        for (typed, expected) in [
            ("https://www.runt.gov.co/consulta?x=1", "https://www.runt.gov.co/consulta?x=1"),
            ("  http://ejemplo.org  ", "http://ejemplo.org/"),
            ("HTTPS://Ejemplo.ORG/Ruta", "https://ejemplo.org/Ruta"),
            ("runt.gov.co", "https://runt.gov.co/"),
            ("www.mintransporte.gov.co/publicaciones", "https://www.mintransporte.gov.co/publicaciones"),
            ("ejemplo.org:8080/ruta", "https://ejemplo.org:8080/ruta"),
            ("192.168.1.5", "https://192.168.1.5/"),
            ("señales.com", "https://xn--seales-xwa.com/"),
            ("glorietas", "https://www.google.com/search?q=glorietas&hl=es&safe=active"),
            ("señales de tránsito", "https://www.google.com/search?q=se%C3%B1ales+de+tr%C3%A1nsito&hl=es&safe=active"),
            ("¿qué es una glorieta?", "https://www.google.com/search?q=%C2%BFqu%C3%A9+es+una+glorieta%3F&hl=es&safe=active"),
            ("art.131", "https://www.google.com/search?q=art.131&hl=es&safe=active"),
            ("3.5", "https://www.google.com/search?q=3.5&hl=es&safe=active"),
            ("juan@correo.com", "https://www.google.com/search?q=juan%40correo.com&hl=es&safe=active"),
            ("localhost", "https://www.google.com/search?q=localhost&hl=es&safe=active"),
        ] {
            assert_eq!(resolve_address(typed).unwrap_or_else(|e| panic!("{typed}: {e}")), expected, "{typed}");
        }
    }

    #[test]
    fn lo_que_no_es_la_web_publica_se_rechaza() {
        for typed in [
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "file:///C:/Users/Profe/notas.txt",
            "C:\\Users\\Profe\\notas.txt",
            "data:text/html,<h1>x</h1>",
            "about:blank",
            "mailto:alguien@ejemplo.org",
            "tauri://localhost/index.html",
            "aula://localhost/abc",
            "http://tauri.localhost",
            "http://aula.localhost/abc",
            "tauri.localhost",
            "aula.localhost/abc",
            "http://localhost:3000",
            "http://127.0.0.1:11434",
            "127.0.0.1:8080",
            "https://usuario:clave@ejemplo.org",
        ] {
            let e = resolve_address(typed).expect_err(typed);
            assert_eq!(e.to_string(), REFUSED_ADDRESS, "{typed}");
        }
        assert!(resolve_address("   ").unwrap_err().to_string().contains("Escriba"));
        assert_eq!(resolve_address(&format!("https://ejemplo.org/{}", "a".repeat(2100))).unwrap_err().to_string(), REFUSED_ADDRESS);
    }

    #[test]
    fn solo_se_abre_la_web_publica() {
        let allowed = |s: &str| allowed_url(&Url::parse(s).unwrap());
        for no in [
            "http://tauri.localhost/",
            "https://tauri.localhost/index.html",
            "http://aula.localhost/x",
            "http://x.localhost",
            "http://LOCALHOST/",
            "http://localhost./",
            "http://sub.tauri.localhost./",
            "http://127.0.0.1",
            "http://127.1/",
            "http://2130706433/",
            "http://0x7f.0.0.1/",
            "http://0.0.0.0:8080/",
            "http://[::1]/",
            "http://[::]/",
            "http://[::ffff:127.0.0.1]/",
            "https://usuario@ejemplo.org/",
            "https://usuario:clave@ejemplo.org/",
            "file:///C:/x.txt",
            "javascript:alert(1)",
            "data:text/html,x",
            "about:blank",
            "tauri://localhost/index.html",
            "aula://localhost/abc",
            "ftp://ejemplo.org/x",
            "mailto:x@ejemplo.org",
        ] {
            assert!(!allowed(no), "{no}");
        }
        for yes in [
            "https://www.runt.gov.co/",
            "http://ejemplo.org/pagina",
            "https://www.google.com/search?q=glorietas",
            "http://192.168.1.5/intranet",
            "https://localhost.ejemplo.org/",
            "https://[2001:db8::1]/",
        ] {
            assert!(allowed(yes), "{yes}");
        }
        // En las pruebas automáticas el «sitio externo» es 127.0.0.1; los nombres de la aplicación siguen cerrados.
        let tests = |s: &str| allowed_url_for_tests(&Url::parse(s).unwrap());
        assert!(tests("http://127.0.0.1:18531/pagina"));
        assert!(!tests("http://tauri.localhost/"));
        assert!(!tests("http://localhost:18531/"));
        assert!(!tests("file:///x"));
    }

    #[test]
    fn del_sitio_solo_sale_el_nombre() {
        assert_eq!(site_of("https://WWW.Runt.gov.co/consulta/placa?numero=ABC123#x"), "www.runt.gov.co");
        assert_eq!(site_of("http://ejemplo.org:8080/a"), "ejemplo.org");
        assert_eq!(site_of("no es una dirección"), "");
        assert_eq!(site_of(""), "");
    }

    // ---------- Comprobación de conexión: qué error es «no se llega» ----------

    /// Servidor de prueba en este equipo. `reply`: lo que contesta; `None`: cierra sin contestar.
    async fn local_server(reply: Option<&'static [u8]>) -> u16 {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else { break };
                tokio::spawn(async move {
                    if let Some(bytes) = reply {
                        let mut buf = vec![0u8; 2048];
                        let _ = socket.read(&mut buf).await;
                        let _ = socket.write_all(bytes).await;
                        let _ = socket.shutdown().await;
                    }
                });
            }
        });
        port
    }

    /// El error de pedir `url` directamente (sin proxy), para clasificarlo.
    async fn request_error(url: &str) -> reqwest::Error {
        let client = reqwest::Client::builder().timeout(Duration::from_secs(4)).no_proxy().build().unwrap();
        client.get(url).send().await.expect_err(url)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn solo_los_fallos_de_red_cuentan_como_no_se_llega() {
        // No se llega: nadie escucha en ese puerto, o el nombre no existe.
        let closed = {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            l.local_addr().unwrap().port()
        };
        assert!(is_network_failure(&request_error(&format!("http://127.0.0.1:{closed}/")).await));
        assert!(is_network_failure(&request_error(&format!("https://127.0.0.1:{closed}/")).await));
        assert!(is_network_failure(&request_error("http://sitio-que-no-existe.invalid/").await), "nombre que no existe");
        assert!(is_network_failure(&request_error("https://sitio-que-no-existe.invalid/").await));

        // Se llega, pero el cifrado falla (aquí: el sitio no habla https, o corta al saludar).
        // Un sitio oficial antiguo puede fallar así en esta comprobación y abrir bien en el navegador.
        let plain = local_server(Some(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n")).await;
        assert!(!is_network_failure(&request_error(&format!("https://127.0.0.1:{plain}/")).await), "fallo del cifrado");
        let hangs_up = local_server(None).await;
        assert!(!is_network_failure(&request_error(&format!("https://127.0.0.1:{hangs_up}/")).await), "corta al saludar");
        // Se llega, pero contesta algo que no se entiende o corta sin contestar.
        let garbage = local_server(Some(b"esto no es una respuesta web\r\n\r\n")).await;
        assert!(!is_network_failure(&request_error(&format!("http://127.0.0.1:{garbage}/")).await));
        let hangs_up = local_server(None).await;
        assert!(!is_network_failure(&request_error(&format!("http://127.0.0.1:{hangs_up}/")).await));
    }

    // ---------- Cómo se abre un enlace ----------

    fn link(url: &str) -> Resource {
        Resource {
            id: "r1".into(),
            kind: ResourceKind::Link,
            title: "Enlace".into(),
            original_name: None,
            size_bytes: None,
            page_count: None,
            duration_s: None,
            url: Some(url.into()),
            status: ResourceStatus::Ok,
            module_id: None,
            imported_at: 0,
            usage_count: 1,
            tags: vec![],
            editable_texts: false,
            link_opts: None,
            link_info: None,
        }
    }

    #[test]
    fn cada_enlace_se_abre_de_la_forma_que_le_toca() {
        // YouTube, Vimeo y los archivos de video siguen incrustados, con o sin navegador.
        for with_browser in [false, true] {
            assert!(matches!(link_plan(&link("https://youtu.be/dQw4w9WgXcQ"), with_browser), LinkPlan::Embed(_)));
            assert!(matches!(link_plan(&link("https://ejemplo.org/video.mp4"), with_browser), LinkPlan::Embed(_)));
        }
        // Una página: en el navegador de la clase si lo hay; si no, fuera, como siempre.
        assert_eq!(
            link_plan(&link("https://www.runt.gov.co/consulta"), true),
            LinkPlan::Browser { kind: BrowserKind::Page, urls: vec!["https://www.runt.gov.co/consulta".into()], variant: 0 }
        );
        assert_eq!(link_plan(&link("https://www.runt.gov.co/consulta"), false), LinkPlan::External);
        // Este mismo equipo nunca se abre en el navegador de la clase.
        assert_eq!(link_plan(&link("http://localhost:3000/"), true), LinkPlan::External);
        assert_eq!(link_plan(&link("https://usuario:clave@ejemplo.org/"), true), LinkPlan::External);
        // Lo que no es un enlace no tiene plan.
        let mut pdf = link("https://ejemplo.org/x");
        pdf.kind = ResourceKind::Pdf;
        assert_eq!(link_plan(&pdf, true), LinkPlan::External);
    }

    const FB: &str = "https://www.facebook.com/ansvcol/videos/1234567890123456";
    const FB_PLAYER: &str = "https://www.facebook.com/plugins/video.php?href=https%3A%2F%2Fwww.facebook.com%2Fwatch%2F%3Fv%3D1234567890123456&show_text=false";
    const YT: &str = "https://youtu.be/dQw4w9WgXcQ";
    const PAGE: &str = "https://www.runt.gov.co/consulta";

    fn opts(mode: LinkMode, variant: u8) -> LinkOpts {
        LinkOpts { mode, variant }
    }

    fn video_plan(site: VideoSite, urls: &[&str], variant: u8) -> LinkPlan {
        LinkPlan::Browser { kind: BrowserKind::Video { site }, urls: urls.iter().map(|u| u.to_string()).collect(), variant }
    }

    fn page_plan(url: &str) -> LinkPlan {
        LinkPlan::Browser { kind: BrowserKind::Page, urls: vec![url.to_string()], variant: 0 }
    }

    #[test]
    fn un_video_de_otra_plataforma_se_abre_en_el_navegador_de_la_clase() {
        // Automático: primero el reproductor del sitio, después la dirección que se pegó.
        assert_eq!(link_plan(&link(FB), true), video_plan(VideoSite::Facebook, &[FB_PLAYER, FB], 0));
        // Sin navegador de la clase queda como siempre: fuera de la aplicación.
        assert_eq!(link_plan(&link(FB), false), LinkPlan::External);
        // La forma que funcionó la última vez se usa primero; una que ya no existe, no rompe nada.
        assert_eq!(plan_link(FB, opts(LinkMode::Auto, 1), true), video_plan(VideoSite::Facebook, &[FB_PLAYER, FB], 1));
        assert_eq!(plan_link(FB, opts(LinkMode::Auto, 9), true), video_plan(VideoSite::Facebook, &[FB_PLAYER, FB], 1));
        // Un enlace corto solo tiene una forma.
        assert_eq!(plan_link("https://fb.watch/abC12dEfGh/", opts(LinkMode::Auto, 3), true), video_plan(VideoSite::Facebook, &["https://fb.watch/abC12dEfGh/"], 0));
        // El material lleva guardado lo que eligió el profesor.
        let mut r = link(FB);
        r.link_opts = Some(opts(LinkMode::Page, 0));
        assert_eq!(link_plan(&r, true), page_plan(FB));
    }

    #[test]
    fn como_abrirlo_manda_sobre_la_direccion() {
        use LinkMode::*;
        // «Como video»: «solo el video» en cualquier página, también en una de YouTube.
        assert_eq!(plan_link(PAGE, opts(Video, 0), true), video_plan(VideoSite::Other, &[PAGE], 0));
        assert_eq!(plan_link(YT, opts(Video, 0), true), video_plan(VideoSite::Other, &[YT], 0));
        assert_eq!(plan_link(FB, opts(Video, 0), true), video_plan(VideoSite::Facebook, &[FB_PLAYER, FB], 0));
        // «Como página web»: la página entera, aunque sea un video.
        assert_eq!(plan_link(FB, opts(Page, 1), true), page_plan(FB));
        assert_eq!(plan_link(YT, opts(Page, 0), true), page_plan(YT));
        assert_eq!(plan_link(PAGE, opts(Page, 0), true), page_plan(PAGE));
        // «Fuera de la aplicación»: como antes de que existiera el navegador, haya o no navegador.
        for with_browser in [true, false] {
            for url in [FB, YT, PAGE, "https://ejemplo.org/video.mp4"] {
                assert_eq!(plan_link(url, opts(External, 0), with_browser), LinkPlan::External, "{url}");
            }
        }
        // Sin navegador de la clase no hay «como video» ni «como página»: lo incrustable sigue
        // incrustado y lo demás se abre fuera, exactamente como antes.
        for mode in [Auto, Video, Page] {
            assert!(matches!(plan_link(YT, opts(mode, 0), false), LinkPlan::Embed(_)), "{mode:?}");
            assert_eq!(plan_link(FB, opts(mode, 0), false), LinkPlan::External, "{mode:?}");
            assert_eq!(plan_link(PAGE, opts(mode, 0), false), LinkPlan::External, "{mode:?}");
        }
        // Este mismo equipo no se abre en el navegador de la clase, se elija lo que se elija.
        for mode in [Auto, Video, Page] {
            assert_eq!(plan_link("http://localhost:3000/", opts(mode, 0), true), LinkPlan::External);
            assert_eq!(plan_link("http://aula.localhost/abc", opts(mode, 0), true), LinkPlan::External);
            assert!(matches!(plan_link("http://127.0.0.1/video.mp4", opts(mode, 0), true), LinkPlan::Embed(_)), "un archivo de video sigue incrustado");
        }
    }

    #[test]
    fn lo_que_se_le_dice_al_profesor_de_cada_enlace() {
        use LinkMode::*;
        let info = |url: &str, mode: LinkMode, browser: bool| {
            let i = link_info(url, opts(mode, 0), browser).unwrap_or_else(|| panic!("{url}"));
            (i.target, i.label, i.variants)
        };
        let is = |t: LinkTargetKind, label: &str, variants: u32| (t, label.to_string(), variants);
        // Automático, con navegador de la clase.
        assert_eq!(info(FB, Auto, true), is(LinkTargetKind::BrowserVideo, "Video de Facebook", 2));
        assert_eq!(info("https://vm.tiktok.com/ZTR45GpSF/", Auto, true), is(LinkTargetKind::BrowserVideo, "Video de TikTok", 1));
        assert_eq!(info("https://www.instagram.com/reel/Chunk8-jurw/", Auto, true), is(LinkTargetKind::BrowserVideo, "Video de Instagram", 2));
        assert_eq!(info(YT, Auto, true), is(LinkTargetKind::Embed, "Video de YouTube", 0));
        assert_eq!(info("https://vimeo.com/76979871", Auto, true), is(LinkTargetKind::Embed, "Video de Vimeo", 0));
        assert_eq!(info("https://ejemplo.org/clase.mp4", Auto, true), is(LinkTargetKind::Embed, "Video en línea", 0));
        assert_eq!(info(PAGE, Auto, true), is(LinkTargetKind::Page, "Página web", 1));
        // Lo que eligió el profesor.
        assert_eq!(info(PAGE, Video, true), is(LinkTargetKind::BrowserVideo, "Video en línea", 1));
        assert_eq!(info(YT, Video, true), is(LinkTargetKind::BrowserVideo, "Video de YouTube", 1));
        assert_eq!(info(FB, Page, true), is(LinkTargetKind::Page, "Página web", 1));
        // Fuera de la aplicación: sigue diciendo qué es.
        assert_eq!(info(FB, External, true), is(LinkTargetKind::External, "Video de Facebook", 0));
        assert_eq!(info(YT, External, true), is(LinkTargetKind::External, "Video de YouTube", 0));
        assert_eq!(info(PAGE, External, true), is(LinkTargetKind::External, "Página web", 0));
        // Sin navegador de la clase.
        assert_eq!(info(FB, Auto, false), is(LinkTargetKind::External, "Video de Facebook", 0));
        assert_eq!(info(PAGE, Auto, false), is(LinkTargetKind::External, "Página web", 0));
        assert_eq!(info(YT, Page, false), is(LinkTargetKind::Embed, "Video de YouTube", 0));
        // El resto de los datos.
        let i = link_info("  https://WWW.Facebook.com/reel/1195289147628387?x=1  ", opts(Auto, 0), true).unwrap();
        assert_eq!((i.site.as_str(), i.video_site, i.provider), ("www.facebook.com", Some(VideoSite::Facebook), None));
        let i = link_info(YT, opts(Auto, 0), true).unwrap();
        assert_eq!((i.site.as_str(), i.video_site, i.provider), ("youtu.be", None, Some(crate::online_video::VideoProvider::Youtube)));
        // Lo que no es una dirección web no tiene pista.
        for bad in ["", "glorietas", "www.runt.gov.co", "javascript:alert(1)", "file:///C:/video.mp4", "mailto:x@ejemplo.org"] {
            assert!(link_info(bad, opts(Auto, 0), true).is_none(), "{bad}");
        }
        // En JSON, como lo recibe la interfaz.
        assert_eq!(
            serde_json::to_value(link_info(FB, opts(Auto, 0), true).unwrap()).unwrap(),
            serde_json::json!({"target": "browser_video", "label": "Video de Facebook", "site": "www.facebook.com", "provider": null, "videoSite": "facebook", "variants": 2})
        );
    }

    // ---------- La regla única ----------

    fn monitor(id: &str, main: bool) -> MonitorInfo {
        MonitorInfo {
            id: id.into(),
            name: id.into(),
            width: 1920,
            height: 1080,
            x: if main { 0 } else { 1920 },
            y: 0,
            scale: 1.0,
            primary: main,
            is_main_window: main,
            nickname: String::new(),
        }
    }

    fn monitors() -> Vec<MonitorInfo> {
        vec![monitor("portatil", true), monitor("proyector", false)]
    }

    fn item(id: &str, url: &str) -> BlockItem {
        let mut r = link(url);
        r.id = id.into();
        BlockItem {
            id: format!("i-{id}"),
            item_type: ItemType::Resource,
            position: 0,
            page_from: None,
            page_to: None,
            resource: Some(r),
            question: None,
            article: None,
        }
    }

    /// Clase con dos páginas web; mostrando la primera, con el proyector abierto.
    fn state() -> ClassroomState {
        let class = ClassDetail {
            id: "c".into(),
            module_id: None,
            module_name: None,
            title: "Clase".into(),
            target_minutes: 60,
            is_template: false,
            notes: String::new(),
            updated_at: 0,
            blocks: vec![Block {
                id: "b1".into(),
                title: "Parte 1".into(),
                kind: BlockKind::Content,
                planned_minutes: 30,
                notes: String::new(),
                position: 0,
                items: vec![item("r1", "https://www.runt.gov.co/consulta"), item("r2", "https://ejemplo.org/otra")],
            }],
        };
        let mut session = ActiveSession::new(None, class, String::new(), false);
        session.showing = true;
        ClassroomState {
            session: Some(session),
            projector: ProjectorStatus { open: true, monitor_id: Some("proyector".into()), monitor_name: Some("proyector".into()), disconnected: false },
            browser_caps: Some(BrowserCaps { preview: false, real_input: false }),
            ..Default::default()
        }
    }

    fn page(origin: BrowserOrigin) -> BrowserSession {
        let url = "https://www.runt.gov.co/consulta".to_string();
        let mut b = BrowserSession::new(7, origin, BrowserKind::Page, vec![url.clone()], 0, url.clone(), 1.25);
        b.load(url);
        b
    }

    fn shown(mut cs: ClassroomState) -> ClassroomState {
        let mut b = page(BrowserOrigin::Item { stop: 0 });
        b.shown = true;
        cs.browser = Some(b);
        cs
    }

    fn private(mut cs: ClassroomState) -> ClassroomState {
        let mut b = page(BrowserOrigin::Item { stop: 0 });
        b.private = true;
        cs.browser = Some(b);
        cs
    }

    fn want(cs: &ClassroomState) -> BrowserWant {
        browser_want(cs, &monitors())
    }

    /// La página se conserva (la ventana no se destruye) pero no se ve ni suena.
    fn assert_kept_hidden(w: &BrowserWant) {
        assert_eq!(w.place, BrowserPlace::Hidden, "{w:?}");
        assert!(!w.sound, "oculta nunca suena");
        assert!(w.monitor.is_none());
        assert_eq!(w.page.as_ref().map(|p| (p.epoch, p.nav)), Some((7, 1)), "la página se conserva");
    }

    fn assert_projected(w: &BrowserWant) {
        assert_eq!(w.place, BrowserPlace::Projected, "{w:?}");
        assert!(w.sound, "proyectada tiene sonido");
        assert_eq!(w.monitor.as_ref().map(|m| m.id.as_str()), Some("proyector"));
        assert_eq!(w.page.as_ref().map(|p| p.url.as_str()), Some("https://www.runt.gov.co/consulta"));
        assert_eq!(w.zoom, 1.25);
    }

    #[test]
    fn regla_1_sin_pagina_no_hay_ventana() {
        assert_eq!(want(&state()), BrowserWant::none());
        // Sin navegador de la clase (anfitrión sin navegador o apagado en Ajustes), tampoco.
        let mut cs = shown(state());
        cs.browser_caps = None;
        assert_eq!(want(&cs), BrowserWant::none());
        // Falló la comprobación de conexión: todavía no se le pidió nada al anfitrión.
        let mut cs = shown(state());
        let b = cs.browser.as_mut().unwrap();
        b.nav = 0;
        b.error = Some(BrowserFailure::Offline);
        assert_eq!(want(&cs), BrowserWant::none());
    }

    #[test]
    fn regla_2_la_tecla_b_oculta_lo_que_ven_los_alumnos() {
        let mut cs = shown(state());
        cs.blank = true;
        assert_kept_hidden(&want(&cs));
        // También en un ensayo sin proyector.
        cs.projector.open = false;
        assert_kept_hidden(&want(&cs));
    }

    #[test]
    fn regla_3_una_pagina_que_fallo_no_se_ve_en_ninguna_pantalla() {
        for failure in [BrowserFailure::Offline, BrowserFailure::NotFound, BrowserFailure::Certificate, BrowserFailure::Crashed, BrowserFailure::Other] {
            let mut cs = shown(state());
            cs.browser.as_mut().unwrap().error = Some(failure);
            assert_kept_hidden(&want(&cs));
            let mut cs = private(state());
            cs.browser.as_mut().unwrap().error = Some(failure);
            assert_kept_hidden(&want(&cs));
        }
    }

    #[test]
    fn regla_4_si_toca_ver_otra_cosa_la_pagina_se_oculta() {
        // Pantalla de espera antes de «Mostrar».
        let mut cs = shown(state());
        cs.session.as_mut().unwrap().showing = false;
        assert_kept_hidden(&want(&cs));
        // Pausa con cuenta regresiva y código QR.
        for mode in [StageMode::Countdown, StageMode::Join, StageMode::Browser] {
            let mut cs = shown(state());
            cs.mode = mode;
            assert_kept_hidden(&want(&cs));
        }
        // La página es de otro punto de la clase.
        let mut cs = shown(state());
        cs.session.as_mut().unwrap().stop_index = 1;
        assert_kept_hidden(&want(&cs));
        // Navegación libre: solo se ve en su modo.
        let mut cs = state();
        let mut b = page(BrowserOrigin::AdHoc);
        b.shown = true;
        cs.browser = Some(b);
        assert_kept_hidden(&want(&cs));
        cs.mode = StageMode::Browser;
        assert_projected(&want(&cs));
        // …aunque la clase todavía esté en la pantalla de espera.
        cs.session.as_mut().unwrap().showing = false;
        assert_projected(&want(&cs));
    }

    #[test]
    fn regla_5_mostrar_a_los_alumnos_la_proyecta_con_sonido() {
        let cs = shown(state());
        assert_projected(&want(&cs));
        // «Solo el video» y el tamaño de la letra viajan con lo pedido.
        let mut cs = shown(state());
        let b = cs.browser.as_mut().unwrap();
        b.cinema = true;
        b.zoom = 1.5;
        let w = want(&cs);
        assert!(w.cinema);
        assert_eq!(w.zoom, 1.5);
        // Si no se sabe cuál es la pantalla del proyector, no se muestra en ninguna.
        let mut cs = shown(state());
        cs.projector.monitor_id = Some("desconocida".into());
        assert_kept_hidden(&want(&cs));
    }

    #[test]
    fn regla_6_en_un_ensayo_sin_proyector_se_ve_en_la_pantalla_del_profesor_con_sonido() {
        let mut cs = shown(state());
        cs.projector = ProjectorStatus::default();
        let w = want(&cs);
        assert_eq!(w.place, BrowserPlace::Private);
        assert!(w.sound);
        assert!(w.monitor.is_none());
    }

    #[test]
    fn regla_7_solo_para_mi_no_suena_y_no_depende_de_lo_que_ven_los_alumnos() {
        let cs = private(state());
        let w = want(&cs);
        assert_eq!(w.place, BrowserPlace::Private);
        assert!(!w.sound, "«solo para mí» nunca suena");
        assert!(w.monitor.is_none());
        // El profesor oculta la pantalla de alumnos para revisar la página con calma: la sigue viendo él.
        let mut cs = private(state());
        cs.blank = true;
        assert_eq!(want(&cs).place, BrowserPlace::Private);
        assert!(!want(&cs).sound);
        // Igual durante una pausa o antes de «Mostrar».
        cs.mode = StageMode::Countdown;
        cs.session.as_mut().unwrap().showing = false;
        assert_eq!(want(&cs).place, BrowserPlace::Private);
        assert!(!want(&cs).sound);
    }

    #[test]
    fn regla_8_abierta_pero_sin_mostrar_queda_oculta() {
        let mut cs = state();
        cs.browser = Some(page(BrowserOrigin::Item { stop: 0 }));
        assert_kept_hidden(&want(&cs));
    }

    // ---------- Secuencias de una clase ----------

    #[test]
    fn secuencia_b_dos_veces_vuelve_a_donde_estaba() {
        let mut cs = shown(state());
        assert_projected(&want(&cs));
        cs.blank = true;
        assert_kept_hidden(&want(&cs));
        cs.blank = false;
        assert_projected(&want(&cs));
    }

    #[test]
    fn secuencia_pausa_y_volver() {
        let mut cs = shown(state());
        cs.mode = StageMode::Countdown;
        settle_browser(&mut cs);
        assert_kept_hidden(&want(&cs));
        cs.mode = StageMode::Item;
        settle_browser(&mut cs);
        assert_projected(&want(&cs));
    }

    #[test]
    fn secuencia_pasar_al_punto_siguiente_cierra_la_pagina() {
        let mut cs = shown(state());
        assert!(cs.session.as_mut().unwrap().next());
        settle_browser(&mut cs);
        assert!(cs.browser.is_none());
        assert_eq!(want(&cs), BrowserWant::none());
        // Y volver al anterior no la abre sola.
        assert!(cs.session.as_mut().unwrap().prev());
        settle_browser(&mut cs);
        assert_eq!(want(&cs), BrowserWant::none());
    }

    #[test]
    fn secuencia_terminar_la_clase_cierra_la_pagina() {
        for mut cs in [shown(state()), private(state())] {
            cs.session = None;
            settle_browser(&mut cs);
            assert!(cs.browser.is_none());
            assert_eq!(want(&cs), BrowserWant::none());
        }
    }

    #[test]
    fn secuencia_se_desconecta_el_proyector() {
        // El núcleo oculta la pantalla y marca el proyector como cerrado.
        let mut cs = shown(state());
        cs.projector.open = false;
        cs.projector.disconnected = true;
        cs.blank = true;
        assert_kept_hidden(&want(&cs));
        // Vuelve a conectarse: nada aparece hasta que el profesor quita «Ocultar pantalla».
        cs.projector.open = true;
        cs.projector.disconnected = false;
        assert_kept_hidden(&want(&cs));
        cs.blank = false;
        assert_projected(&want(&cs));
    }

    #[test]
    fn secuencia_se_cierra_la_pantalla_de_alumnos() {
        // Al cerrarla, el núcleo deja de mostrar la página: no salta a la pantalla del profesor con sonido.
        let mut cs = shown(state());
        cs.projector.open = false;
        cs.browser.as_mut().unwrap().shown = false;
        assert_kept_hidden(&want(&cs));
    }

    #[test]
    fn secuencia_mi_pantalla_pasa_a_la_pantalla_del_proyector() {
        let mut cs = shown(state());
        // La pantalla de alumnos se mudó al portátil.
        cs.projector.monitor_id = Some("portatil".into());
        let w = browser_want(&cs, &[monitor("portatil", false), monitor("proyector", true)]);
        assert_eq!(w.place, BrowserPlace::Projected);
        assert_eq!(w.monitor.unwrap().id, "portatil");
    }

    #[test]
    fn secuencia_navegacion_libre() {
        let mut cs = state();
        cs.mode = StageMode::Browser;
        let mut b = page(BrowserOrigin::AdHoc);
        b.private = true;
        cs.browser = Some(b);
        settle_browser(&mut cs);
        assert_eq!(want(&cs).place, BrowserPlace::Private);
        assert!(!want(&cs).sound);
        // «Mostrar a los alumnos».
        let b = cs.browser.as_mut().unwrap();
        b.shown = true;
        b.private = false;
        assert_projected(&want(&cs));
        // «Traer a mi pantalla».
        let b = cs.browser.as_mut().unwrap();
        b.shown = false;
        b.private = true;
        assert_eq!(want(&cs).place, BrowserPlace::Private);
        // «Volver al contenido» (o «Siguiente»): la página se cierra.
        cs.mode = StageMode::Item;
        settle_browser(&mut cs);
        assert!(cs.browser.is_none());
        assert_eq!(want(&cs), BrowserWant::none());
    }

    #[test]
    fn apagar_el_navegador_en_ajustes_cierra_la_pagina_y_la_navegacion_libre() {
        let mut cs = shown(state());
        cs.browser_caps = None;
        settle_browser(&mut cs);
        assert!(cs.browser.is_none());
        let mut cs = state();
        cs.mode = StageMode::Browser;
        cs.browser_caps = None;
        settle_browser(&mut cs);
        assert_eq!(cs.mode, StageMode::Item);
    }
}
