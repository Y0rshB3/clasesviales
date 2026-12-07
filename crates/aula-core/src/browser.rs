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
use crate::models::{Resource, ResourceKind};
use crate::online_video::OnlineVideo;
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
    if let Some(v) = crate::online_video::detect(url) {
        return LinkPlan::Embed(v);
    }
    match Url::parse(url.trim()) {
        Ok(u) if browser && allowed_url(&u) => LinkPlan::Browser { kind: BrowserKind::Page, urls: vec![u.to_string()], variant: 0 },
        _ => LinkPlan::External,
    }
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
        return false;
    }
    // Al conectar: un fallo del cifrado llega como un error de datos; uno de red, no.
    let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(e);
    while let Some(err) = cause {
        if let Some(io) = err.downcast_ref::<std::io::Error>() {
            if matches!(io.kind(), std::io::ErrorKind::InvalidData | std::io::ErrorKind::UnexpectedEof) {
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

#[cfg(test)]
mod tmp_probe {
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn tmp_cadena_de_errores() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        async fn server(reply: Option<&'static [u8]>, close: bool) -> u16 {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = l.local_addr().unwrap().port();
            tokio::spawn(async move {
                loop {
                    let Ok((mut s, _)) = l.accept().await else { break };
                    tokio::spawn(async move {
                        if close { return; }
                        let mut buf = vec![0u8; 2048];
                        let _ = s.read(&mut buf).await;
                        if let Some(r) = reply { let _ = s.write_all(r).await; let _ = s.shutdown().await; } else { tokio::time::sleep(std::time::Duration::from_secs(20)).await; }
                    });
                }
            });
            port
        }
        async fn show(name: &str, url: String) {
            let c = reqwest::Client::builder().timeout(std::time::Duration::from_secs(2)).no_proxy().build().unwrap();
            match c.get(&url).send().await {
                Ok(r) => println!("== {name}: OK {}", r.status()),
                Err(e) => {
                    println!("== {name}: connect={} timeout={} request={} body={} decode={}", e.is_connect(), e.is_timeout(), e.is_request(), e.is_body(), e.is_decode());
                    let mut cur: Option<&(dyn std::error::Error + 'static)> = Some(&e);
                    while let Some(err) = cur {
                        let io = err.downcast_ref::<std::io::Error>().map(|i| format!("io:{:?}", i.kind()));
                        println!("     - {err}  [{io:?}]");
                        cur = err.source();
                    }
                }
            }
        }
        let p = server(Some(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n"), false).await;
        show("https contra http", format!("https://127.0.0.1:{p}/")).await;
        let p = server(None, true).await;
        show("https, cierra al conectar", format!("https://127.0.0.1:{p}/")).await;
        let p = server(None, true).await;
        show("http, cierra al conectar", format!("http://127.0.0.1:{p}/")).await;
        let p = server(Some(b"basura que no es http\r\n\r\n"), false).await;
        show("http, responde basura", format!("http://127.0.0.1:{p}/")).await;
        let p = server(None, false).await;
        show("http, no responde", format!("http://127.0.0.1:{p}/")).await;
        let p = server(None, false).await;
        show("https, no responde", format!("https://127.0.0.1:{p}/")).await;
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let p = l.local_addr().unwrap().port();
        drop(l);
        show("puerto cerrado", format!("http://127.0.0.1:{p}/")).await;
        show("https puerto cerrado", format!("https://127.0.0.1:{p}/")).await;
        show("nombre que no existe", "http://no-existe.invalid/".to_string()).await;
    }
}
