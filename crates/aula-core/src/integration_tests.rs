//! Pruebas de extremo a extremo del núcleo: comandos, clase en curso, red local
//! con celulares simulados (WebSocket real) e IA con un Ollama simulado.

use std::sync::{Arc, Mutex};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use crate::api::dispatch;
use crate::classroom::AudienceView;
use crate::platform::*;
use crate::{Core, PrivateView};

/// Anfitrión de prueba: guarda todo lo que se envía a cada ventana y todo lo
/// que se le pide al navegador de la clase.
#[derive(Default)]
struct Recorder {
    audience: Mutex<Vec<String>>,
    private: Mutex<Vec<String>>,
    monitors: Mutex<Vec<MonitorInfo>>,
    open: Mutex<Option<String>>,
    /// Navegador de la clase: lo que el núcleo quiso, en orden.
    wants: Mutex<Vec<BrowserWant>>,
    commands: Mutex<Vec<BrowserCommand>>,
    /// Direcciones por las que se preguntó «¿se llega?» y qué se responde (`None`: sí).
    preflights: Mutex<Vec<String>>,
    unreachable: Mutex<Option<BrowserFailure>>,
    cleared: Mutex<u32>,
    /// Para comprobar que al navegador nunca se le llama con un candado del núcleo tomado.
    core: Mutex<Option<std::sync::Weak<crate::core::Inner>>>,
}

impl Recorder {
    fn assert_no_core_locks(&self, what: &str) {
        let core = self.core.lock().unwrap().as_ref().and_then(|w| w.upgrade());
        if let Some(core) = core {
            assert!(core.classroom.try_lock().is_ok(), "{what}: se llamó al navegador con el candado de la clase tomado");
            assert!(core.db.try_lock().is_ok(), "{what}: se llamó al navegador con el candado de la base de datos tomado");
            assert!(core.live.try_lock().is_ok(), "{what}: se llamó al navegador con el candado de los celulares tomado");
        }
    }

    /// Lo pedido al navegador, en pocas palabras: «private», «projected@Proyector+sonido», «hidden», «ninguna»…
    fn places(&self) -> Vec<String> {
        self.wants
            .lock()
            .unwrap()
            .iter()
            .map(|w| {
                if w.page.is_none() {
                    return "ninguna".to_string();
                }
                let place = serde_json::to_value(w.place).unwrap().as_str().unwrap().to_string();
                let monitor = w.monitor.as_ref().map(|m| format!("@{}", m.id)).unwrap_or_default();
                format!("{place}{monitor}{}", if w.sound { "+sonido" } else { "" })
            })
            .collect()
    }

    fn last_want(&self) -> BrowserWant {
        self.wants.lock().unwrap().last().cloned().expect("todavía no se le pidió nada al navegador")
    }

    /// `epoch` de la página abierta (para simular avisos del anfitrión).
    fn epoch(&self) -> u64 {
        self.last_want().page.expect("no hay página").epoch
    }
}

impl BrowserHost for Recorder {
    fn caps(&self) -> Option<BrowserCaps> {
        Some(BrowserCaps { preview: true, real_input: false })
    }
    fn preflight(&self, url: &str) -> crate::update::BoxFuture<'_, Result<(), BrowserFailure>> {
        self.assert_no_core_locks("preflight");
        self.preflights.lock().unwrap().push(url.to_string());
        let answer = match *self.unreachable.lock().unwrap() {
            Some(failure) => Err(failure),
            None => Ok(()),
        };
        Box::pin(async move { answer })
    }
    fn apply(&self, want: &BrowserWant) {
        self.assert_no_core_locks("apply");
        self.wants.lock().unwrap().push(want.clone());
    }
    fn command(&self, cmd: BrowserCommand) {
        self.assert_no_core_locks("command");
        self.commands.lock().unwrap().push(cmd);
    }
    fn preview(&self) -> Option<Vec<u8>> {
        Some(b"\x89PNG foto de prueba".to_vec())
    }
    fn clear_data(&self) -> Result<(), String> {
        *self.cleared.lock().unwrap() += 1;
        Ok(())
    }
}

impl EventSink for Recorder {
    fn private_state(&self, v: &PrivateView) {
        self.private.lock().unwrap().push(serde_json::to_string(v).unwrap());
    }
    fn audience_view(&self, v: &AudienceView) {
        self.audience.lock().unwrap().push(serde_json::to_string(v).unwrap());
    }
}

impl WindowHost for Recorder {
    fn monitors(&self) -> Vec<MonitorInfo> {
        self.monitors.lock().unwrap().clone()
    }
    fn open_audience(&self, m: &MonitorInfo) -> Result<(), String> {
        *self.open.lock().unwrap() = Some(m.id.clone());
        Ok(())
    }
    fn close_audience(&self) {
        *self.open.lock().unwrap() = None;
    }
    fn is_audience_open(&self) -> bool {
        self.open.lock().unwrap().is_some()
    }
}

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

fn setup() -> (tempfile::TempDir, Core, Arc<Recorder>) {
    let dir = tempfile::tempdir().unwrap();
    let rec = Arc::new(Recorder::default());
    *rec.monitors.lock().unwrap() = vec![monitor("Pantalla del portátil", true), monitor("Proyector", false)];
    let core = Core::open(dir.path(), rec.clone(), rec.clone(), Arc::new(MemorySecrets::default())).unwrap();
    (dir, core, rec)
}

async fn call(core: &Core, cmd: &str, a: Value) -> Value {
    match dispatch(core, cmd, a).await {
        Ok(v) => v,
        Err(e) => panic!("{cmd} falló: {}", e.message),
    }
}

/// Crea una clase con: PDF (falso pero válido), pregunta con nota privada, pausa.
async fn build_class(core: &Core, dir: &std::path::Path) -> (String, String) {
    let module = call(core, "modules.create", json!({"name": "Normas de tránsito"})).await;
    let class = call(
        core,
        "classes.create",
        json!({"moduleId": module["id"], "title": "Señalización vial", "templateId": "builtin:60"}),
    )
    .await;
    let blocks = class["blocks"].as_array().unwrap().clone();
    assert_eq!(blocks.len(), 5);
    let total: i64 = blocks.iter().map(|b| b["plannedMinutes"].as_i64().unwrap()).sum();
    assert_eq!(total, 60, "la plantilla de 60 suma 60 minutos");
    let pdf = dir.join("Presentación señales.pdf");
    std::fs::write(&pdf, b"%PDF-1.4\n% prueba").unwrap();
    let imported = call(core, "resources.import", json!({"paths": [pdf.to_string_lossy()]})).await;
    let rid = imported[0]["resource"]["id"].as_str().unwrap().to_string();
    call(core, "resources.setMeta", json!({"id": rid, "meta": {"pageCount": 3}})).await;
    let q = call(
        core,
        "questions.create",
        json!({"input": {"kind": "single", "text": "¿Pregunta de prueba?", "explanation": "EXPLICACION_PRIVADA_HASTA_REVELAR",
            "options": [{"text": "Uno", "isCorrect": false}, {"text": "Dos", "isCorrect": true}, {"text": "Tres", "isCorrect": false}]}}),
    )
    .await;
    let qid = q["id"].as_str().unwrap().to_string();
    let content_block = blocks[1]["id"].clone();
    call(core, "items.add", json!({"blockId": content_block, "itemType": "resource", "refId": rid})).await;
    call(core, "items.add", json!({"blockId": blocks[3]["id"], "itemType": "question", "refId": qid})).await;
    call(core, "blocks.update", json!({"id": content_block, "patch": {"notes": "NOTA_PRIVADA_DEL_PROFESOR"}})).await;
    (class["id"].as_str().unwrap().to_string(), qid)
}

fn assert_audience_clean(rec: &Recorder, allow_reveal: bool) {
    for s in rec.audience.lock().unwrap().iter() {
        assert!(!s.contains("NOTA_PRIVADA"), "nota privada en el proyector: {s}");
        assert!(!s.contains(".pdf"), "nombre de archivo en el proyector: {s}");
        if !allow_reveal {
            assert!(!s.contains("EXPLICACION_PRIVADA"), "explicación antes de revelar: {s}");
        }
        // Una página web: a los alumnos solo les llega el título del material, el nombre
        // del sitio, el tipo y el estado. Nunca una dirección.
        if s.contains("\"web_page\"") {
            assert!(!s.contains("http") && !s.contains("://"), "dirección de una página en el proyector: {s}");
            assert!(!s.contains("TITULO_DE_LA_PAGINA"), "título de la página en el proyector: {s}");
            assert!(!s.contains("private") && !s.contains("privad"), "el proyector no sabe si el profesor mira la página solo él: {s}");
        }
    }
}

#[tokio::test]
async fn full_class_flow_keeps_audience_private() {
    let (dir, core, rec) = setup();
    let (class_id, _) = build_class(&core, dir.path()).await;

    call(&core, "projection.open", json!({})).await;
    assert_eq!(rec.open.lock().unwrap().as_deref(), Some("Proyector"), "elige el monitor que no es el principal");

    let v = call(&core, "classroom.start", json!({"classId": class_id, "groupLabel": "Grupo mañana"})).await;
    assert_eq!(v["audience"]["stage"]["type"], "standby", "empieza en espera");
    call(&core, "classroom.next", json!({})).await; // muestra el primer punto (sin avanzar)
    let v = call(&core, "classroom.state", json!({})).await;
    assert_eq!(v["session"]["stopIndex"], 0);

    // Recorrer toda la clase.
    let mut seen = vec![];
    for _ in 0..12 {
        let v = call(&core, "classroom.state", json!({})).await;
        seen.push(v["audience"]["stage"]["type"].as_str().unwrap().to_string());
        if v["audience"]["stage"]["type"] == "question" {
            assert!(v["audience"]["stage"]["correctIndex"].is_null());
            // Mi pantalla sí ve la respuesta correcta.
            let item = &v["session"]["class"]["blocks"][3]["items"][0]["question"]["options"][1];
            assert_eq!(item["isCorrect"], true);
            assert_audience_clean(&rec, false);
            call(&core, "classroom.question", json!({"action": "reveal"})).await;
            let v = call(&core, "classroom.state", json!({})).await;
            assert_eq!(v["audience"]["stage"]["correctIndex"], 1);
        }
        call(&core, "classroom.next", json!({})).await;
    }
    assert!(seen.contains(&"pdf".to_string()));
    assert!(seen.contains(&"question".to_string()));
    assert!(seen.contains(&"countdown".to_string()) || seen.contains(&"standby".to_string()));

    // Botón de emergencia.
    assert_eq!(call(&core, "classroom.blank", json!({"blank": true})).await, true);
    let v = call(&core, "classroom.state", json!({})).await;
    assert_eq!(v["audience"]["stage"], json!({"type": "standby", "title": null, "subtitle": null}));

    call(&core, "classroom.end", json!({})).await;
    let v = call(&core, "classroom.state", json!({})).await;
    assert!(v["session"].is_null());
    let sessions = call(&core, "sessions.list", json!({})).await;
    assert_eq!(sessions.as_array().unwrap().len(), 1);
    assert!(sessions[0]["endedAt"].is_number());
    assert_audience_clean(&rec, true);
}

#[tokio::test]
async fn projector_disconnect_keeps_session() {
    let (dir, core, rec) = setup();
    let (class_id, _) = build_class(&core, dir.path()).await;
    call(&core, "classroom.start", json!({"classId": class_id})).await;
    call(&core, "projection.open", json!({})).await;
    *rec.monitors.lock().unwrap() = vec![monitor("Pantalla del portátil", true)];
    core.on_monitors_changed(&rec.monitors());
    let v = call(&core, "classroom.state", json!({})).await;
    assert_eq!(v["projector"]["open"], false);
    assert_eq!(v["projector"]["disconnected"], true);
    assert!(v["session"].is_object(), "la clase sigue en curso");
    assert!(rec.open.lock().unwrap().is_none(), "se cerró la ventana para que no tape Mi pantalla");
    // Sin segunda pantalla: mensaje claro.
    let err = dispatch(&core, "projection.open", json!({})).await.unwrap_err();
    assert!(err.message.contains("Extender"));
}

#[tokio::test]
async fn unknown_and_forbidden_commands() {
    let (_dir, core, _) = setup();
    assert_eq!(dispatch(&core, "rm -rf", json!({})).await.unwrap_err().code, "unknown_command");
    let e = crate::api::dispatch_audience(&core, "settings.get", json!({})).unwrap_err();
    assert_eq!(e.code, "forbidden", "la pantalla de alumnos no puede pedir datos");
    assert!(crate::api::dispatch_audience(&core, "audience.snapshot", json!({})).is_ok());
}

// ---------------------------------------------------------------------------
// Celulares simulados
// ---------------------------------------------------------------------------

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn phone(port: u16) -> Ws {
    let (ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws")).await.unwrap();
    ws
}

async fn send(ws: &mut Ws, v: Value) {
    ws.send(Message::Text(v.to_string().into())).await.unwrap();
}

/// Lee mensajes hasta que uno cumpla la condición. Devuelve todos los leídos.
async fn until(ws: &mut Ws, pred: impl Fn(&Value) -> bool) -> Vec<Value> {
    let mut all = vec![];
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let msg = tokio::time::timeout_at(deadline, ws.next()).await.expect("tiempo agotado esperando mensaje");
        let Some(Ok(Message::Text(t))) = msg else { panic!("conexión cerrada: {all:?}") };
        let v: Value = serde_json::from_str(&t).unwrap();
        let done = pred(&v);
        all.push(v);
        if done {
            return all;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn phones_answer_over_local_network() {
    let (dir, core, rec) = setup();
    // Un puerto no válido se rechaza con un mensaje claro.
    assert!(dispatch(&core, "settings.update", json!({"patch": {"livePort": 80}})).await.is_err());
    let s = call(&core, "settings.get", json!({})).await;
    assert_eq!(s["livePort"], 47800);
    call(&core, "settings.update", json!({"patch": {"livePort": 48100, "saveStudentAnswers": true}})).await;

    let (class_id, qid) = build_class(&core, dir.path()).await;
    call(&core, "classroom.start", json!({"classId": class_id})).await;
    let v = call(&core, "live.start", json!({})).await;
    let port = v["live"]["port"].as_u64().unwrap() as u16;
    let pin = v["live"]["pin"].as_str().unwrap().to_string();
    assert_eq!(v["audience"]["stage"]["type"], "join", "el proyector muestra el QR");
    assert!(v["audience"]["stage"]["qrSvg"].as_str().unwrap().contains("<svg"));

    // La página del alumno se sirve con CSP.
    let page = reqwest::get(format!("http://127.0.0.1:{port}/")).await.unwrap();
    assert!(page.headers().get("content-security-policy").is_some());
    assert!(page.text().await.unwrap().contains("Únete a la clase"));

    let mut a = phone(port).await;
    let mut b = phone(port).await;
    let mut c = phone(port).await;
    send(&mut c, json!({"t": "join", "pin": "0000", "name": "Intruso"})).await;
    until(&mut c, |m| m["t"] == "error" && m["code"] == "bad_pin").await;
    send(&mut a, json!({"t": "join", "pin": pin, "name": "Ana"})).await;
    let token_a = until(&mut a, |m| m["t"] == "joined").await.last().unwrap()["token"].as_str().unwrap().to_string();
    until(&mut a, |m| m["t"] == "waiting").await;
    send(&mut b, json!({"t": "join", "pin": pin, "name": "Beto"})).await;
    until(&mut b, |m| m["t"] == "waiting").await;

    // Ir a la pregunta y lanzarla.
    let state = call(&core, "classroom.state", json!({})).await;
    let qstop = state["session"]["stops"]
        .as_array()
        .unwrap()
        .iter()
        .position(|s| s["block"] == 3 && s["item"] == 0)
        .unwrap();
    call(&core, "classroom.goto", json!({"index": qstop})).await;
    call(&core, "live.launch", json!({})).await;
    let qa = until(&mut a, |m| m["t"] == "question").await;
    let q = qa.last().unwrap().clone();
    assert_eq!(q["options"].as_array().unwrap().len(), 3);
    let activity = q["activity"].as_str().unwrap().to_string();

    send(&mut a, json!({"t": "answer", "activity": activity, "option": 1})).await; // correcta
    until(&mut a, |m| m["t"] == "question" && m["answered"] == 1).await;
    send(&mut a, json!({"t": "answer", "activity": activity, "option": 0})).await; // segundo intento: ignorado
    send(&mut b, json!({"t": "answer", "activity": activity, "option": 2})).await;
    until(&mut b, |m| m["t"] == "question" && m["answered"] == 2).await;

    let v = call(&core, "classroom.state", json!({})).await;
    assert_eq!(v["live"]["activity"]["counts"], json!([0, 1, 1]));
    assert_eq!(v["audience"]["stage"]["answered"], 2);
    assert!(v["audience"]["stage"]["counts"].is_null(), "sin barras mientras responden");
    // Mi pantalla ve quién respondió qué; el proyector no.
    let names: Vec<&str> = v["live"]["participants"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"Ana") && names.contains(&"Beto"));
    for s in rec.audience.lock().unwrap().iter() {
        assert!(!s.contains("Ana") && !s.contains("Beto"), "nombres en el proyector: {s}");
    }

    call(&core, "classroom.question", json!({"action": "close"})).await;
    call(&core, "classroom.question", json!({"action": "results"})).await;
    let v = call(&core, "classroom.state", json!({})).await;
    assert_eq!(v["audience"]["stage"]["counts"], json!([0, 1, 1]));
    assert!(v["audience"]["stage"]["correctIndex"].is_null());
    call(&core, "classroom.question", json!({"action": "reveal"})).await;
    let ra = until(&mut a, |m| m["t"] == "result").await;
    let rb = until(&mut b, |m| m["t"] == "result").await;
    assert_eq!(ra.last().unwrap()["correct"], true);
    assert_eq!(rb.last().unwrap()["correct"], false);
    assert_eq!(rb.last().unwrap()["correctLabel"], "B");

    // Antes de revelar, ningún mensaje a celulares tenía la respuesta ni la explicación.
    for m in qa.iter().chain(ra.iter().take(ra.len() - 1)) {
        let s = m.to_string();
        assert!(!s.contains("EXPLICACION_PRIVADA") && !s.contains("isCorrect"), "{s}");
    }

    // Reconexión con la ficha (p. ej., se bloqueó la pantalla del celular).
    drop(a);
    let mut a2 = phone(port).await;
    send(&mut a2, json!({"t": "join", "pin": "", "name": "", "token": token_a})).await;
    until(&mut a2, |m| m["t"] == "result" && m["correct"] == true).await;

    // Terminar: los celulares reciben "bye" y se guardan los resultados.
    call(&core, "classroom.end", json!({})).await;
    until(&mut b, |m| m["t"] == "bye").await;
    let sessions = call(&core, "sessions.list", json!({})).await;
    let detail = call(&core, "sessions.get", json!({"id": sessions[0]["id"]})).await;
    assert_eq!(detail["activities"][0]["counts"], json!([0, 1, 1]));
    assert_eq!(detail["activities"][0]["correctPct"], 50.0);
    assert_eq!(detail["activities"][0]["questionId"], json!(qid));
    assert_eq!(detail["studentAnswers"].as_array().unwrap().len(), 2, "guardadas porque se activó la opción");
    assert!(tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_err() || {
        // El servidor puede tardar unos milisegundos en cerrar.
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_err()
    });
}

// ---------------------------------------------------------------------------
// IA con Ollama simulado
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ai_generates_draft_questions_with_mock_ollama() {
    use axum::routing::{get, post};
    let calls = Arc::new(Mutex::new(0));
    let calls2 = calls.clone();
    let app = axum::Router::new()
        .route("/api/tags", get(|| async { axum::Json(json!({"models": [{"name": "llama-prueba"}]})) }))
        .route(
            "/api/chat",
            post(move |axum::Json(body): axum::Json<Value>| {
                let calls = calls2.clone();
                async move {
                    let n = {
                        let mut c = calls.lock().unwrap();
                        *c += 1;
                        *c
                    };
                    assert_eq!(body["model"], "llama-prueba");
                    assert!(body["format"].is_object(), "se pide salida estructurada");
                    // Primera respuesta inválida: debe reintentar una vez.
                    let content = if n == 1 {
                        "esto no es json".to_string()
                    } else {
                        json!({"questions": [
                            {"question": "¿Qué hacer ante luz roja?", "options": ["Detenerse", "Acelerar", "Girar", "Pitar"],
                             "correctOptionIndex": 0, "explanation": "Se debe detener.", "sourceReferences": [{"sourceId": "inventado"}]}
                        ]})
                        .to_string()
                    };
                    axum::Json(json!({"message": {"role": "assistant", "content": content}}))
                }
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let (_dir, core, _) = setup();
    let st = call(&core, "ai.status", json!({})).await;
    assert_eq!(st["available"], false, "sin proveedor, la IA está desactivada");
    let err = dispatch(&core, "ai.run", json!({"request": {"action": "questions", "topic": "Semáforos", "jobId": "j0"}})).await;
    assert!(err.is_err());

    call(
        &core,
        "settings.update",
        json!({"patch": {"aiProvider": "ollama", "ollamaUrl": format!("http://127.0.0.1:{}", addr.port()), "ollamaModel": "llama-prueba"}}),
    )
    .await;
    let st = call(&core, "ai.status", json!({})).await;
    assert_eq!(st["available"], true, "{st}");
    let r = call(&core, "ai.run", json!({"request": {"action": "questions", "topic": "Semáforos", "count": 1, "jobId": "j1"}})).await;
    assert_eq!(*calls.lock().unwrap(), 2, "reintentó una vez");
    assert_eq!(r["questions"].as_array().unwrap().len(), 1);
    assert_eq!(r["questions"][0]["articleIds"], json!([]), "referencias inventadas descartadas");
    let saved = call(&core, "ai.saveDrafts", json!({"drafts": r["questions"], "category": "Semáforos"})).await;
    assert_eq!(saved[0]["status"], "draft", "lo generado por IA entra como borrador");
    assert_eq!(saved[0]["origin"], "ai");
}

#[tokio::test]
async fn gemini_requires_consent_and_key_never_exposed() {
    let (_dir, core, _) = setup();
    call(&core, "settings.update", json!({"patch": {"aiProvider": "gemini", "geminiModel": "modelo"}})).await;
    let err = dispatch(&core, "ai.run", json!({"request": {"action": "objectives", "topic": "x", "jobId": "j"}})).await.unwrap_err();
    assert!(err.message.contains("privacidad"), "{}", err.message);
    let s = call(&core, "settings.setGeminiKey", json!({"key": "AIzaSy-clave-de-prueba-123456"})).await;
    assert_eq!(s["geminiKeySet"], true);
    let all = call(&core, "settings.get", json!({})).await.to_string();
    assert!(!all.contains("clave-de-prueba"), "la clave no sale del almacén seguro");
}

// ---------------------------------------------------------------------------
// PowerPoint y diapositivas propias
// ---------------------------------------------------------------------------

struct CountingConverter(Arc<Mutex<u32>>);

impl crate::convert::Converter for CountingConverter {
    fn name(&self) -> &'static str {
        "Convertidor de prueba"
    }
    fn convert(&self, input: &std::path::Path, out_dir: &std::path::Path) -> Result<std::path::PathBuf, String> {
        *self.0.lock().unwrap() += 1;
        assert!(input.starts_with(out_dir), "se trabaja sobre una copia temporal");
        let out = out_dir.join("salida.pdf");
        std::fs::write(&out, b"%PDF-1.4\n% convertido").map_err(|e| e.to_string())?;
        Ok(out)
    }
}

#[tokio::test]
async fn powerpoint_is_converted_once_and_original_untouched() {
    let (dir, core, _) = setup();
    let count = Arc::new(Mutex::new(0));
    core.set_converters(vec![Box::new(CountingConverter(count.clone()))]);
    let pptx = dir.path().join("Prioridad_de-paso.pptx");
    let original = b"PK\x03\x04 presentacion de prueba".to_vec();
    std::fs::write(&pptx, &original).unwrap();

    let r = call(&core, "resources.import", json!({"paths": [pptx.to_string_lossy()]})).await;
    assert_eq!(r[0]["resource"]["kind"], "pdf");
    assert_eq!(r[0]["resource"]["title"], "Prioridad de paso");
    assert_eq!(r[0]["resource"]["originalName"], "Prioridad_de-paso.pptx");
    assert_eq!(r[0]["convertedWith"], "Convertidor de prueba");
    assert_eq!(std::fs::read(&pptx).unwrap(), original, "el original no se modifica");

    // La misma presentación no se vuelve a convertir.
    let again = call(&core, "resources.import", json!({"paths": [pptx.to_string_lossy()]})).await;
    assert_eq!(again[0]["alreadyExisted"], true);
    assert_eq!(*count.lock().unwrap(), 1);
    // No quedan archivos temporales.
    let leftovers = std::fs::read_dir(core.paths().data_dir.join("convirtiendo")).map(|d| d.count()).unwrap_or(0);
    assert_eq!(leftovers, 0);

    // Un ejecutable renombrado se rechaza antes de convertir.
    let fake = dir.path().join("virus.pptx");
    std::fs::write(&fake, b"MZ ejecutable").unwrap();
    let r = call(&core, "resources.import", json!({"paths": [fake.to_string_lossy()]})).await;
    assert!(r[0]["error"].as_str().unwrap().contains("no coincide"));
    assert_eq!(*count.lock().unwrap(), 1);

    // Sin PowerPoint ni LibreOffice: mensaje claro con la alternativa.
    core.set_converters(vec![]);
    let other = dir.path().join("Otra.pptx");
    std::fs::write(&other, b"PK\x03\x04 otra").unwrap();
    let r = call(&core, "resources.import", json!({"paths": [other.to_string_lossy()]})).await;
    let err = r[0]["error"].as_str().unwrap();
    assert!(err.contains("LibreOffice") && err.contains("Exportar"), "{err}");
    let st = call(&core, "converters.status", json!({})).await;
    assert_eq!(st["available"], json!([]));
}

#[tokio::test]
async fn own_slides_in_a_class_keep_notes_private() {
    let (_dir, core, rec) = setup();
    let module = call(&core, "modules.create", json!({"name": "Normas"})).await;
    let class = call(&core, "classes.create", json!({"moduleId": module["id"], "title": "Glorietas", "templateId": "builtin:empty"})).await;
    let deck_res = call(&core, "slides.create", json!({"title": "Glorietas"})).await;
    let id = deck_res["id"].as_str().unwrap().to_string();
    let mut doc = call(&core, "slides.get", json!({"id": id})).await;
    let slide = json!({"id": "", "layout": "bullets", "title": "Cómo entrar", "body": "Ceda el paso\nUse la direccional",
                       "notes": "NOTA_DIAPOSITIVA_PRIVADA"});
    doc["deck"]["slides"].as_array_mut().unwrap().push(slide);
    let saved = call(&core, "slides.save", json!({"id": id, "title": "Glorietas", "deck": doc["deck"]})).await;
    assert_eq!(saved["pageCount"], 2);
    let block = class["blocks"][0]["id"].clone();
    call(&core, "items.add", json!({"blockId": block, "itemType": "resource", "refId": id})).await;

    call(&core, "classroom.start", json!({"classId": class["id"]})).await;
    call(&core, "classroom.show", json!({})).await;
    let v = call(&core, "classroom.state", json!({})).await;
    assert_eq!(v["audience"]["stage"]["type"], "slide");
    assert_eq!(v["audience"]["stage"]["slide"]["layout"], "title");
    call(&core, "classroom.next", json!({})).await;
    let v = call(&core, "classroom.state", json!({})).await;
    assert_eq!(v["audience"]["stage"]["index"], 2);
    assert_eq!(v["audience"]["stage"]["slide"]["title"], "Cómo entrar");
    assert_eq!(v["session"]["slideNotes"], "NOTA_DIAPOSITIVA_PRIVADA", "Mi pantalla sí ve las notas");
    for s in rec.audience.lock().unwrap().iter() {
        assert!(!s.contains("NOTA_DIAPOSITIVA_PRIVADA"), "nota de diapositiva en el proyector: {s}");
    }
    call(&core, "classroom.end", json!({})).await;
}

#[tokio::test]
async fn demo_mode_is_isolated_and_leaves_no_trace() {
    let (dir, core, rec) = setup();
    // Datos reales del profesor antes de la demostración.
    let (real_class, _) = build_class(&core, dir.path()).await;
    let real_resources = call(&core, "resources.list", json!({})).await;
    assert_eq!(call(&core, "demo.status", json!({})).await["active"], false);

    // ---- Abrir la demostración ----
    assert_eq!(call(&core, "demo.start", json!({})).await["active"], true);
    assert!(core.demo_active());
    let demo_dir = core.paths().data_dir;
    assert!(demo_dir.ends_with(crate::core::DEMO_DIR));
    assert_eq!(call(&core, "settings.get", json!({})).await["firstRunDone"], true, "la demostración no pide la bienvenida");
    let classes = call(&core, "classes.list", json!({})).await;
    let titles: Vec<&str> = classes.as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap()).collect();
    assert_eq!(titles.len(), 2, "{titles:?}");
    assert!(titles.contains(&crate::demo::MAIN_CLASS) && titles.contains(&crate::demo::REVIEW_CLASS));
    assert!(!titles.contains(&"Señalización vial"), "la demostración no muestra las clases del profesor");
    let home = call(&core, "home.summary", json!({})).await;
    assert_eq!(home["nextClass"]["title"], crate::demo::MAIN_CLASS);
    assert_eq!(call(&core, "questions.list", json!({})).await.as_array().unwrap().len(), 8);
    let sessions = call(&core, "sessions.list", json!({})).await;
    assert_eq!(sessions.as_array().unwrap().len(), 2, "dos clases dictadas con resultados");
    assert!(sessions[0]["avgCorrectPct"].as_f64().unwrap() > 0.0);
    assert_eq!(call(&core, "legal.sources", json!({})).await[0]["validationStatus"], "pending");
    let res = call(&core, "resources.list", json!({})).await;
    assert_eq!(res.as_array().unwrap().len(), 5, "4 archivos y las diapositivas");
    for r in res.as_array().unwrap().iter().filter(|r| r["kind"] != "slides") {
        let f = crate::api::serve_resource(&core, r["id"].as_str().unwrap(), None);
        assert_eq!(f.status, 200, "{} se puede abrir sin Internet", r["title"]);
    }
    let main_id = classes.as_array().unwrap().iter().find(|c| c["title"] == crate::demo::MAIN_CLASS).unwrap()["id"].clone();
    let class = call(&core, "classes.get", json!({"id": main_id})).await;
    let blocks = class["blocks"].as_array().unwrap();
    let counts: Vec<usize> = blocks.iter().map(|b| b["items"].as_array().unwrap().len()).collect();
    assert_eq!(counts, vec![1, 2, 1, 5, 1]);
    assert_eq!(blocks[1]["items"][0]["pageFrom"], 3);
    assert_eq!(blocks[1]["items"][0]["pageTo"], 7);
    assert_eq!(blocks[2]["items"][0]["resource"]["title"], "Video: detenerse en el PARE");
    // Lo que es del profesor no se toca desde la demostración.
    let err = dispatch(&core, "backup.create", json!({"path": dir.path().join("x.zip")})).await.unwrap_err();
    assert!(err.message.contains("Salga de la demostración"), "{}", err.message);

    // Dictarla: las notas privadas nunca llegan al proyector.
    call(&core, "classroom.start", json!({"classId": main_id})).await;
    call(&core, "classroom.show", json!({})).await;
    let v = call(&core, "classroom.state", json!({})).await;
    assert!(v["session"]["slideNotes"].as_str().unwrap().contains("nota privada"));
    let mut types = vec![];
    for _ in 0..40 {
        let v = call(&core, "classroom.state", json!({})).await;
        types.push(v["audience"]["stage"]["type"].as_str().unwrap().to_string());
        call(&core, "classroom.next", json!({})).await;
    }
    for t in ["slide", "pdf", "video", "question"] {
        assert!(types.iter().any(|x| x == t), "la demostración muestra {t}: {types:?}");
    }
    for s in rec.audience.lock().unwrap().iter() {
        assert!(!s.contains("nota privada") && !s.contains("Mi pantalla"), "nota privada en el proyector: {s}");
    }

    // ---- Salir (con la clase todavía en curso): todo se borra ----
    assert_eq!(call(&core, "demo.stop", json!({})).await["active"], false);
    assert!(!core.demo_active());
    assert!(!demo_dir.exists(), "la carpeta de la demostración se borró");
    assert!(call(&core, "classroom.state", json!({})).await["session"].is_null());
    let classes = call(&core, "classes.list", json!({})).await;
    assert_eq!(classes.as_array().unwrap().len(), 1);
    assert_eq!(classes[0]["id"], real_class.as_str(), "la clase del profesor sigue intacta");
    assert_eq!(call(&core, "resources.list", json!({})).await, real_resources);
    let rid = real_resources[0]["id"].as_str().unwrap();
    assert_eq!(crate::api::serve_resource(&core, rid, None).status, 200);
    assert_eq!(call(&core, "questions.list", json!({})).await.as_array().unwrap().len(), 1);
    assert_eq!(call(&core, "sessions.list", json!({})).await.as_array().unwrap().len(), 0);
    assert!(call(&core, "legal.sources", json!({})).await.as_array().unwrap().is_empty());
    assert_eq!(call(&core, "settings.get", json!({})).await["firstRunDone"], false);

    // Se puede volver a abrir: empieza de cero (no acumula).
    call(&core, "demo.start", json!({})).await;
    assert_eq!(call(&core, "sessions.list", json!({})).await.as_array().unwrap().len(), 2);
    call(&core, "demo.stop", json!({})).await;

    // Con una clase real en curso no se abre la demostración.
    call(&core, "classroom.start", json!({"classId": real_class})).await;
    let err = dispatch(&core, "demo.start", json!({})).await.unwrap_err();
    assert!(err.message.contains("Termine la clase"), "{}", err.message);
    call(&core, "classroom.end", json!({})).await;
    assert_eq!(call(&core, "sessions.list", json!({})).await.as_array().unwrap().len(), 1, "la clase real sí se guarda");
}

#[test]
fn leftover_demo_is_removed_when_the_app_opens() {
    let dir = tempfile::tempdir().unwrap();
    let leftover = dir.path().join(crate::core::DEMO_DIR).join("biblioteca");
    std::fs::create_dir_all(&leftover).unwrap();
    std::fs::write(leftover.join("x.pdf"), b"%PDF").unwrap();
    let rec = Arc::new(Recorder::default());
    let core = Core::open(dir.path(), rec.clone(), rec, Arc::new(MemorySecrets::default())).unwrap();
    assert!(!dir.path().join(crate::core::DEMO_DIR).exists(), "si se cerró durante la demostración, se borra al abrir");
    assert!(!core.demo_active());
}

#[tokio::test]
async fn law_articles_from_official_page_pdf_and_ai_summary() {
    use axum::http::header::CONTENT_TYPE;
    use axum::routing::{get, post};
    // Sitio «oficial» de prueba (texto inventado, no es normativa real) y un Ollama simulado.
    const HTML: &str = "<html><head><title>Ley de prueba</title></head><body><nav>Inicio</nav>\
        <h2>CAPÍTULO I</h2><h3>DE LAS SEÑALES</h3>\
        <p>Artículo 1.- Objeto.- Esta ley de prueba regula el tránsito de ejemplo.</p>\
        <p>Artículo 2.- Las señales de prueba se respetan siempre.</p>\
        <p>Artículo 3.- Texto largo de prueba. Segunda oración que el profesor no quiere.</p></body></html>";
    let app = axum::Router::new()
        .route("/ley.html", get(|| async { ([(CONTENT_TYPE, "text/html; charset=utf-8")], HTML) }))
        .route("/documentos/Ley%20de%20prueba.pdf", get(|| async { ([(CONTENT_TYPE, "application/pdf")], include_bytes!("../demo/lectura.pdf").to_vec()) }))
        .route("/api/tags", get(|| async { axum::Json(json!({"models": [{"name": "llama-prueba"}]})) }))
        .route(
            "/api/chat",
            post(|axum::Json(body): axum::Json<Value>| async move {
                let prompt = body.to_string();
                assert!(prompt.contains("Las señales de prueba se respetan siempre"), "se envía el texto del artículo");
                axum::Json(json!({"message": {"role": "assistant", "content": json!({"text": "Hay que respetar siempre las señales."}).to_string()}}))
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let (_dir, core, rec) = setup();

    // Página web oficial → texto → artículos.
    let page = call(&core, "legal.fetchUrl", json!({"url": format!("{base}/ley.html")})).await;
    assert_eq!(page["kind"], "html");
    assert_eq!(page["title"], "Ley de prueba");
    assert!(!page["text"].as_str().unwrap().contains("Inicio"), "sin el menú del sitio");
    let drafts = call(&core, "legal.parse", json!({"text": page["text"]})).await;
    let drafts = drafts.as_array().unwrap();
    assert_eq!(drafts.len(), 3);
    assert_eq!(drafts[0]["title"], "Objeto");
    assert_eq!(drafts[0]["category"], "De las señales");
    // El profesor elige el 2 y un fragmento del 3.
    let mut third = drafts[2].clone();
    third["text"] = json!("Texto largo de prueba.");
    let r = call(
        &core,
        "legal.importArticles",
        json!({"target": {"newSource": {"name": "Ley de prueba", "url": page["url"], "validationStatus": "validated"}},
               "articles": [drafts[1], third]}),
    )
    .await;
    assert_eq!(r["count"], 2);
    let source = call(&core, "legal.sources", json!({})).await[0].clone();
    assert_eq!(source["validationStatus"], "pending", "lo traído de Internet queda pendiente aunque se pida otra cosa");
    let arts = call(&core, "legal.articles", json!({"sourceId": r["sourceId"]})).await;
    assert_eq!(arts.as_array().unwrap().len(), 2);
    assert_eq!(arts[1]["text"], "Texto largo de prueba.");
    assert!(arts.as_array().unwrap().iter().all(|a| a["validationStatus"] == "pending"));
    let art_id = arts[0]["id"].as_str().unwrap().to_string();
    // Se pueden agregar más artículos a la misma fuente.
    call(&core, "legal.importArticles", json!({"target": {"sourceId": r["sourceId"]}, "articles": [drafts[0]]})).await;
    assert_eq!(call(&core, "legal.articles", json!({"sourceId": r["sourceId"]})).await.as_array().unwrap().len(), 3);

    // PDF oficial: se guarda en Materiales para leer su texto.
    let pdf = call(&core, "legal.fetchUrl", json!({"url": format!("{base}/documentos/Ley%20de%20prueba.pdf")})).await;
    assert_eq!(pdf["kind"], "pdf");
    let res = call(&core, "resources.get", json!({"id": pdf["resourceId"]})).await;
    assert_eq!(res["kind"], "pdf");
    assert_eq!(res["title"], "Ley de prueba");

    // Errores claros; Transiteca no se copia.
    for (url, msg) in [
        (format!("{base}/no-existe"), "404"),
        ("https://www.transiteca.com/ley".to_string(), "Transiteca"),
        ("no es una dirección".to_string(), "https://"),
    ] {
        let e = dispatch(&core, "legal.fetchUrl", json!({"url": url})).await.unwrap_err();
        assert!(e.message.contains(msg), "{url}: {}", e.message);
    }

    // Resumen con la IA (Ollama simulado): es un borrador hasta que el profesor lo revisa.
    call(&core, "settings.update", json!({"patch": {"aiProvider": "ollama", "ollamaUrl": base, "ollamaModel": "llama-prueba"}})).await;
    let ai = call(&core, "ai.run", json!({"request": {"action": "summarize_article", "articleIds": [art_id], "jobId": "s1"}})).await;
    assert_eq!(ai["text"], "Hay que respetar siempre las señales.");
    let a = call(&core, "legal.setSummary", json!({"id": art_id, "summary": ai["text"], "status": "draft"})).await;
    assert_eq!(a["summaryStatus"], "draft");
    assert_eq!(a["text"], "Las señales de prueba se respetan siempre.", "el texto oficial no cambia");

    // En clase: el borrador no se proyecta; el resumen revisado, sí.
    let class = call(&core, "classes.create", json!({"title": "Normas", "templateId": "builtin:empty"})).await;
    call(&core, "items.add", json!({"blockId": class["blocks"][0]["id"], "itemType": "article", "refId": art_id})).await;
    call(&core, "classroom.start", json!({"classId": class["id"]})).await;
    call(&core, "classroom.show", json!({})).await;
    let v = call(&core, "classroom.state", json!({})).await;
    assert_eq!(v["audience"]["stage"]["type"], "article");
    assert!(v["audience"]["stage"]["summary"].is_null(), "un borrador de la IA no se proyecta");
    call(&core, "classroom.end", json!({})).await;
    call(&core, "legal.setSummary", json!({"id": art_id, "summary": "Respete siempre las señales.", "status": "approved"})).await;
    call(&core, "classroom.start", json!({"classId": class["id"]})).await;
    call(&core, "classroom.show", json!({})).await;
    let v = call(&core, "classroom.state", json!({})).await;
    assert_eq!(v["audience"]["stage"]["summary"], "Respete siempre las señales.");
    assert!(rec.audience.lock().unwrap().iter().all(|s| !s.contains("Hay que respetar siempre")), "el borrador nunca llegó al proyector");
    call(&core, "classroom.end", json!({})).await;
    // Un resumen vacío lo quita.
    let a = call(&core, "legal.setSummary", json!({"id": art_id, "summary": "  ", "status": "approved"})).await;
    assert_eq!(a["summaryStatus"], "none");
}

#[tokio::test]
async fn video_links_play_inside_the_app() {
    let (_dir, core, rec) = setup();
    let yt = call(&core, "resources.addLink", json!({"title": "Video de YouTube", "url": "https://youtu.be/dQw4w9WgXcQ?t=90"})).await;
    let page = call(&core, "resources.addLink", json!({"title": "Página", "url": "https://ejemplo.org/normas"})).await;
    let class = call(&core, "classes.create", json!({"title": "Videos", "templateId": "builtin:empty"})).await;
    let block = class["blocks"][0]["id"].clone();
    call(&core, "items.add", json!({"blockId": block, "itemType": "resource", "refId": yt["id"]})).await;
    call(&core, "items.add", json!({"blockId": block, "itemType": "resource", "refId": page["id"]})).await;

    call(&core, "classroom.start", json!({"classId": class["id"]})).await;
    call(&core, "classroom.show", json!({})).await;
    let v = call(&core, "classroom.state", json!({})).await;
    let st = &v["audience"]["stage"];
    assert_eq!(st["type"], "online_video", "un enlace de YouTube se proyecta dentro de la app: {st}");
    assert_eq!(st["provider"], "youtube");
    assert!(st["embedUrl"].as_str().unwrap().starts_with("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ"));
    assert_eq!(st["positionS"], 90.0, "empieza en ?t=90");
    assert_eq!(st["playing"], false, "espera a que el profesor pulse Reproducir");
    // Se controla desde Mi pantalla como un video de la biblioteca.
    call(&core, "classroom.video", json!({"action": "toggle"})).await;
    let v = call(&core, "classroom.state", json!({})).await;
    assert_eq!(v["audience"]["stage"]["playing"], true);
    call(&core, "classroom.video", json!({"action": "seek_by", "value": 10})).await;
    let v = call(&core, "classroom.state", json!({})).await;
    assert!(v["audience"]["stage"]["positionS"].as_f64().unwrap() >= 100.0);
    // Un enlace que no es un video sigue abriéndose en el navegador.
    call(&core, "classroom.next", json!({})).await;
    let v = call(&core, "classroom.state", json!({})).await;
    assert_eq!(v["audience"]["stage"]["type"], "link");
    assert!(rec.audience.lock().unwrap().iter().any(|s| s.contains("online_video")));
    call(&core, "classroom.end", json!({})).await;
}

#[tokio::test]
async fn screens_have_nicknames_and_follow_my_screen() {
    let (_dir, core, rec) = setup();
    let last_private = |rec: &Recorder| -> Value { serde_json::from_str(rec.private.lock().unwrap().last().unwrap()).unwrap() };

    // Apodo: se ve en la lista, se limpia y se quita con un nombre vacío.
    let list = call(&core, "projection.rename", json!({"monitorId": "Proyector", "name": "  Proyector   del aula "})).await;
    assert_eq!(list[1]["nickname"], "Proyector del aula");
    assert_eq!(last_private(&rec)["monitors"][1]["nickname"], "Proyector del aula", "Mi pantalla recibe la lista al momento");
    call(&core, "projection.rename", json!({"monitorId": "Pantalla del portátil", "name": "Mi portátil"})).await;
    assert_eq!(call(&core, "settings.get", json!({})).await["monitorNames"]["Pantalla del portátil"], "Mi portátil");

    // «Probar aquí» sin clase: la pantalla de alumnos dice cuál es.
    call(&core, "projection.open", json!({"monitorId": "Proyector"})).await;
    let v = call(&core, "classroom.state", json!({})).await;
    assert_eq!(v["projector"]["monitorName"], "Proyector del aula (Proyector)");
    assert_eq!(v["audience"]["stage"]["title"], "Pantalla de alumnos");
    assert_eq!(v["audience"]["stage"]["subtitle"], "Proyector del aula (Proyector)");

    // El profesor arrastra Mi pantalla a la pantalla del proyector: la de alumnos pasa a la otra.
    let moved = vec![monitor("Pantalla del portátil", false), monitor("Proyector", true)];
    *rec.monitors.lock().unwrap() = moved.clone();
    core.on_monitors_changed(&moved);
    assert_eq!(rec.open.lock().unwrap().as_deref(), Some("Pantalla del portátil"));
    let v = call(&core, "classroom.state", json!({})).await;
    assert_eq!(v["projector"]["open"], true);
    assert_eq!(v["projector"]["monitorId"], "Pantalla del portátil");
    assert_eq!(v["projector"]["monitorName"], "Mi portátil (Pantalla del portátil)");
    assert_eq!(v["monitors"][1]["isMainWindow"], true, "la lista ya sabe dónde está Mi pantalla");
    assert_eq!(v["monitors"][1]["nickname"], "Proyector del aula");

    // Con una sola pantalla no hay a dónde moverla: queda donde está.
    let single = vec![monitor("Proyector", true)];
    *rec.monitors.lock().unwrap() = single.clone();
    core.on_monitors_changed(&single);
    assert_eq!(call(&core, "classroom.state", json!({})).await["projector"]["disconnected"], true);

    // Quitar el apodo.
    let list = call(&core, "projection.rename", json!({"monitorId": "Proyector", "name": ""})).await;
    assert_eq!(list[0]["nickname"], "");
}

#[tokio::test]
async fn powerpoint_texts_are_edited_over_the_design_and_saved_back() {
    if crate::convert::find_soffice().is_none() {
        eprintln!("LibreOffice no está instalado: se omite");
        return;
    }
    let (dir, core, _) = setup();
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/Tarjeta con diseño.pptx");
    let r = call(&core, "resources.import", json!({"paths": [fixture.to_string_lossy()]})).await;
    let res = r[0]["resource"].clone();
    assert_eq!(res["kind"], "pdf");
    assert_eq!(res["editableTexts"], true, "se guardó el .pptx original");
    let id = res["id"].as_str().unwrap().to_string();

    // Textos de cada diapositiva visible y el fondo sin textos.
    let started = std::time::Instant::now();
    let l = call(&core, "slides.pptxLayout", json!({"resourceId": id})).await;
    assert_eq!(l["slides"].as_array().unwrap().len(), 3);
    assert_eq!(l["slides"][0][0]["text"], "SEÑAL DE PARE");
    assert_eq!(l["bgId"], format!("{id}~fondo"));
    let bg = crate::api::serve_resource(&core, l["bgId"].as_str().unwrap(), None);
    assert_eq!(bg.status, 200);
    assert!(bg.body.starts_with(b"%PDF"));
    let first = started.elapsed();
    // La segunda vez ya está preparado.
    let again = std::time::Instant::now();
    assert_eq!(call(&core, "slides.pptxLayout", json!({"resourceId": id})).await, l);
    assert!(again.elapsed() < first, "usa lo ya preparado");

    // Una presentación con la portada y el título cambiado.
    let deck = call(&core, "slides.create", json!({"title": "Con diseño"})).await;
    let mut texts = l["slides"][0].clone();
    texts[0]["text"] = json!("SEÑAL DE PARE: ¡ALTO!");
    let slide = json!({"id": "a", "layout": "page", "pdfId": id, "pdfPage": 1, "texts": texts, "aspect": l["aspect"], "notes": "Nota"});
    call(&core, "slides.save", json!({"id": deck["id"], "deck": {"theme": "blue", "slides": [slide]}})).await;

    let out = dir.path().join("descarga");
    let e = call(&core, "slides.exportPptx", json!({"id": deck["id"], "path": out.to_string_lossy()})).await;
    assert_eq!(e["edited"], 1);
    let saved = std::path::PathBuf::from(e["path"].as_str().unwrap());
    assert_eq!(saved.extension().unwrap(), "pptx");
    let back = crate::pptx::read_layout(&saved).unwrap();
    assert_eq!(back.slides[0][0].text, "SEÑAL DE PARE: ¡ALTO!");
    assert_eq!(back.slides[0][0].color, "#C8102E");
    assert_eq!(back.slides[0][1].text, "Deténgase por completo\nantes de la línea");

    // Un PDF común no tiene textos editables.
    let pdf = dir.path().join("Lectura.pdf");
    std::fs::write(&pdf, include_bytes!("../demo/lectura.pdf")).unwrap();
    let p = call(&core, "resources.import", json!({"paths": [pdf.to_string_lossy()]})).await;
    assert_eq!(p[0]["resource"]["editableTexts"], false);
    let err = dispatch(&core, "slides.pptxLayout", json!({"resourceId": p[0]["resource"]["id"]})).await.unwrap_err();
    assert!(err.message.contains("PowerPoint original"), "{}", err.message);
}

#[tokio::test]
async fn a_powerpoint_brought_into_a_presentation_shows_once_in_materials() {
    let (dir, core, _) = setup();
    let file = dir.path().join("Tarjetas.pdf");
    std::fs::write(&file, include_bytes!("../demo/lectura.pdf")).unwrap();
    // Desde el editor de diapositivas.
    let r = call(&core, "resources.import", json!({"paths": [file.to_string_lossy()], "forSlides": true})).await;
    let pdf_id = r[0]["resource"]["id"].as_str().unwrap().to_string();
    let deck = call(&core, "slides.create", json!({"title": "Tarjetas"})).await;
    let slide = json!({"id": "a", "layout": "page", "pdfId": pdf_id, "pdfPage": 1});
    call(&core, "slides.save", json!({"id": deck["id"], "deck": {"theme": "blue", "slides": [slide]}})).await;

    let titles = |v: &Value| v.as_array().unwrap().iter().map(|r| format!("{}:{}", r["kind"].as_str().unwrap(), r["title"].as_str().unwrap())).collect::<Vec<_>>();
    // En Materiales, una sola tarjeta: la presentación.
    assert_eq!(titles(&call(&core, "resources.list", json!({})).await), vec!["slides:Tarjetas"]);
    // El editor sí ve el original.
    assert_eq!(call(&core, "resources.list", json!({"kind": "pdf", "includeSources": true})).await.as_array().unwrap().len(), 1);
    // Si la presentación va a la papelera, el PowerPoint vuelve a verse (no se pierde).
    call(&core, "resources.delete", json!({"id": deck["id"]})).await;
    assert_eq!(titles(&call(&core, "resources.list", json!({})).await), vec!["pdf:Tarjetas"]);
    call(&core, "trash.restore", json!({"entity": "resources", "id": deck["id"]})).await;
    assert_eq!(titles(&call(&core, "resources.list", json!({})).await), vec!["slides:Tarjetas"]);
    // Agregado a mano en Materiales: se ve aunque una presentación lo use.
    let again = call(&core, "resources.import", json!({"paths": [file.to_string_lossy()]})).await;
    assert_eq!(again[0]["alreadyExisted"], true);
    assert_eq!(call(&core, "resources.list", json!({})).await.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn ai_improves_powerpoint_texts_keeping_their_places() {
    use axum::routing::{get, post};
    let app = axum::Router::new().route("/api/tags", get(|| async { axum::Json(json!({"models": [{"name": "llama-prueba"}]})) })).route(
        "/api/chat",
        post(|axum::Json(body): axum::Json<Value>| async move {
            assert!(body["messages"].to_string().contains("misma cantidad de palabras"));
            let content = json!({"texts": [
                {"id": "2", "text": "Señal de PARE"},
                {"id": "99", "text": "Cuadro inventado"},
                {"id": "3", "text": "x".repeat(500)}
            ]});
            axum::Json(json!({"message": {"role": "assistant", "content": content.to_string()}}))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let (_dir, core, _) = setup();
    call(&core, "settings.update", json!({"patch": {"aiProvider": "ollama", "ollamaUrl": base, "ollamaModel": "llama-prueba"}})).await;
    let sent = json!([{"id": "2", "text": "SENAL DE PARE"}, {"id": "3", "text": "Detengase"}]).to_string();
    let r = call(&core, "ai.run", json!({"request": {"action": "improve_texts", "text": sent, "jobId": "t1"}})).await;
    let texts = r["texts"].as_array().unwrap();
    assert_eq!(texts[0], json!({"id": "2", "text": "Señal de PARE"}));
    assert!(texts.iter().all(|t| t["id"] != "99"), "sin cuadros inventados");
    assert!(texts[1]["text"].as_str().unwrap().chars().count() <= 69, "no mucho más largo que el original");
    let err = dispatch(&core, "ai.run", json!({"request": {"action": "improve_texts", "text": "[]", "jobId": "t2"}})).await.unwrap_err();
    assert!(err.message.contains("no tiene textos"));
}

#[tokio::test]
async fn ai_turns_the_teachers_presentation_into_slides() {
    use axum::routing::{get, post};
    // Ollama simulado: responde según la acción y comprueba lo que se le envía.
    let app = axum::Router::new().route("/api/tags", get(|| async { axum::Json(json!({"models": [{"name": "llama-prueba"}]})) })).route(
        "/api/chat",
        post(|axum::Json(body): axum::Json<Value>| async move {
            let prompt = body["messages"].to_string();
            assert!(prompt.contains("PALABRA_DEL_PROFESOR"), "se envía el texto del profesor");
            let content = if prompt.contains("UNA sola diapositiva") {
                json!({"slides": [
                    {"layout": "bullets", "title": "Señal de PARE", "body": "Detenerse por completo\nMirar a ambos lados", "notes": "Pregunte por qué"},
                    {"layout": "bullets", "title": "Sobra", "body": "Esta no se usa"}
                ]})
            } else {
                assert!(prompt.contains("Usa SOLO la información del material del profesor"), "no inventa datos");
                json!({"slides": [
                    {"layout": "title", "title": "Señales", "body": "Clase 3"},
                    {"layout": "page", "title": "Tipos", "body": "Reglamentarias\nPreventivas"}
                ]})
            };
            axum::Json(json!({"message": {"role": "assistant", "content": content.to_string()}}))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let (_dir, core, _) = setup();
    call(&core, "settings.update", json!({"patch": {"aiProvider": "ollama", "ollamaUrl": base, "ollamaModel": "llama-prueba"}})).await;

    // Toda la presentación del profesor → diapositivas ordenadas (sin tema escrito).
    let text = "[Página 1] Señales PALABRA_DEL_PROFESOR\n[Página 2] Tipos: reglamentarias y preventivas";
    let r = call(&core, "ai.run", json!({"request": {"action": "slides", "text": text, "count": 4, "jobId": "d1"}})).await;
    let slides = r["slides"].as_array().unwrap();
    assert_eq!(slides.len(), 2);
    assert_eq!(slides[1]["layout"], "bullets", "la IA no puede elegir «página original»");
    assert!(slides[1]["pdfId"].is_null());

    // Una diapositiva → una sola versión mejorada.
    let r = call(&core, "ai.run", json!({"request": {"action": "improve_slide", "text": "pare PALABRA_DEL_PROFESOR detenerse", "jobId": "d2"}})).await;
    assert_eq!(r["slides"].as_array().unwrap().len(), 1);
    assert_eq!(r["slides"][0]["title"], "Señal de PARE");
    assert_eq!(r["slides"][0]["notes"], "Pregunte por qué");
    let e = dispatch(&core, "ai.run", json!({"request": {"action": "improve_slide", "text": "  ", "jobId": "d3"}})).await.unwrap_err();
    assert!(e.message.contains("no tiene texto"), "{}", e.message);
}

#[tokio::test]
async fn a_link_can_be_corrected_without_rebuilding_the_class() {
    let (dir, core, _) = setup();
    let link = call(&core, "resources.addLink", json!({"title": "Video", "url": "https://ejemplo.org/equivocado"})).await;
    let class = call(&core, "classes.create", json!({"title": "Enlaces", "templateId": "builtin:empty"})).await;
    call(&core, "items.add", json!({"blockId": class["blocks"][0]["id"], "itemType": "resource", "refId": link["id"]})).await;

    let r = call(
        &core,
        "resources.update",
        json!({"id": link["id"], "patch": {"title": "Video de glorietas", "url": "  https://youtu.be/dQw4w9WgXcQ  "}}),
    )
    .await;
    assert_eq!(r["title"], "Video de glorietas");
    assert_eq!(r["url"], "https://youtu.be/dQw4w9WgXcQ");
    // La clase usa el enlace corregido: ahora se proyecta como video.
    call(&core, "classroom.start", json!({"classId": class["id"]})).await;
    call(&core, "classroom.show", json!({})).await;
    let v = call(&core, "classroom.state", json!({})).await;
    assert_eq!(v["audience"]["stage"]["type"], "online_video");
    call(&core, "classroom.end", json!({})).await;

    // Una dirección inválida no cambia nada, ni siquiera el nombre.
    let err = dispatch(&core, "resources.update", json!({"id": link["id"], "patch": {"title": "Otro", "url": "javascript:alert(1)"}}))
        .await
        .unwrap_err();
    assert!(err.message.contains("https://"), "{}", err.message);
    let all = call(&core, "resources.list", json!({})).await;
    assert_eq!(all[0]["title"], "Video de glorietas");
    // Solo los enlaces tienen dirección.
    let p = dir.path().join("Lectura.pdf");
    std::fs::write(&p, "%PDF-1.4\n% lectura").unwrap();
    let pdf = call(&core, "resources.import", json!({"paths": [p.to_string_lossy()]})).await;
    let err = dispatch(&core, "resources.update", json!({"id": pdf[0]["resource"]["id"], "patch": {"url": "https://ejemplo.org"}}))
        .await
        .unwrap_err();
    assert!(err.message.contains("Solo se puede cambiar la dirección de un enlace"));
}

#[tokio::test]
async fn materials_can_be_grouped_by_topic() {
    let (dir, core, _) = setup();
    let mut ids = vec![];
    for name in ["Señales.pdf", "Semáforo.pdf", "Glorietas.pdf"] {
        let p = dir.path().join(name);
        std::fs::write(&p, format!("%PDF-1.4\n% {name}")).unwrap();
        let r = call(&core, "resources.import", json!({"paths": [p.to_string_lossy()]})).await;
        ids.push(r[0]["resource"]["id"].as_str().unwrap().to_string());
    }
    let r = call(&core, "resources.setTags", json!({"id": ids[0], "tags": ["Señales", " Técnica  1 ", "#Repaso", "señales"]})).await;
    assert_eq!(r["tags"], json!(["Repaso", "Señales", "Técnica 1"]), "limpios, sin repetir y en orden");
    // La misma palabra con otras mayúsculas usa la forma que ya existe.
    let r = call(&core, "resources.setTags", json!({"id": ids[1], "tags": ["SEÑALES", "semáforo"]})).await;
    assert_eq!(r["tags"], json!(["semáforo", "Señales"]));
    call(&core, "resources.setTags", json!({"id": ids[2], "tags": ["técnica 1"]})).await;

    let tags = call(&core, "resources.tags", json!({})).await;
    let pairs: Vec<(String, i64)> = tags.as_array().unwrap().iter().map(|t| (t["tag"].as_str().unwrap().into(), t["count"].as_i64().unwrap())).collect();
    assert_eq!(pairs, vec![("Repaso".into(), 1), ("semáforo".into(), 1), ("Señales".into(), 2), ("Técnica 1".into(), 2)]);

    // Filtrar por tema y buscar por tema.
    let f = call(&core, "resources.list", json!({"tag": "señales"})).await;
    assert_eq!(f.as_array().unwrap().len(), 2);
    let f = call(&core, "resources.list", json!({"search": "tecnica"})).await;
    assert_eq!(f.as_array().unwrap().len(), 2, "la búsqueda también mira los temas, aunque se escriba sin tilde");
    let f = call(&core, "resources.list", json!({"tag": "TÉCNICA 1"})).await;
    assert_eq!(f.as_array().unwrap().len(), 2);
    // Lo que está en la papelera no cuenta.
    call(&core, "resources.delete", json!({"id": ids[0]})).await;
    let tags = call(&core, "resources.tags", json!({})).await;
    assert!(tags.as_array().unwrap().iter().all(|t| t["tag"] != "Repaso"));
    // Quitar todos los temas.
    let r = call(&core, "resources.setTags", json!({"id": ids[1], "tags": []})).await;
    assert_eq!(r["tags"], json!([]));
    // Máximo 12.
    let many: Vec<String> = (0..13).map(|i| format!("Tema {i}")).collect();
    assert!(dispatch(&core, "resources.setTags", json!({"id": ids[2], "tags": many})).await.is_err());
}

// ---------------------------------------------------------------------------
// Navegador de la clase: páginas web en la pantalla de alumnos
// ---------------------------------------------------------------------------

const PAGE_URL: &str = "https://www.runt.gov.co/consulta/placa?numero=ABC123&clave=SECRETO";

/// Núcleo con navegador de la clase (el de prueba, que anota todo lo que se le pide).
fn setup_browser() -> (tempfile::TempDir, Core, Arc<Recorder>) {
    let (dir, core, rec) = setup();
    *rec.core.lock().unwrap() = Some(Arc::downgrade(&core.0));
    core.set_browser(rec.clone());
    (dir, core, rec)
}

/// Clase con: una página web, una ley en PDF publicada en la web (otro enlace) y un video de YouTube.
async fn build_web_class(core: &Core) -> String {
    let page = call(core, "resources.addLink", json!({"title": "Consulta del RUNT", "url": PAGE_URL})).await;
    let law = call(core, "resources.addLink", json!({"title": "Ley de tránsito", "url": "https://leyes.ejemplo.org/docs/ley-769.pdf?version=2"})).await;
    let yt = call(core, "resources.addLink", json!({"title": "Video de YouTube", "url": "https://youtu.be/dQw4w9WgXcQ"})).await;
    let class = call(core, "classes.create", json!({"title": "Trámites", "templateId": "builtin:empty"})).await;
    let block = class["blocks"][0]["id"].clone();
    for r in [&page, &law, &yt] {
        call(core, "items.add", json!({"blockId": block, "itemType": "resource", "refId": r["id"]})).await;
    }
    class["id"].as_str().unwrap().to_string()
}

/// Empieza la clase con el proyector abierto y el primer punto (la página web) en pantalla.
async fn start_web_class(core: &Core) -> Value {
    let class_id = build_web_class(core).await;
    call(core, "projection.open", json!({})).await;
    call(core, "classroom.start", json!({"classId": class_id})).await;
    call(core, "classroom.show", json!({})).await;
    call(core, "classroom.state", json!({})).await
}

async fn state(core: &Core) -> Value {
    call(core, "classroom.state", json!({})).await
}

#[tokio::test]
async fn una_clase_con_una_pagina_web_de_principio_a_fin() {
    let (_dir, core, rec) = setup_browser();
    let v = start_web_class(&core).await;
    assert_eq!(v["browserCaps"], json!({"preview": true, "realInput": false}));
    assert!(v["browser"].is_null(), "al entrar al punto no se abre nada");
    assert_eq!(
        v["audience"]["stage"],
        json!({"type": "web_page", "title": "Consulta del RUNT", "site": "www.runt.gov.co", "kind": "page", "state": "waiting"})
    );
    assert!(rec.places().is_empty(), "nada se le pidió todavía al navegador");

    // «Ver solo yo»: ventana en la pantalla del profesor, sin sonido. Los alumnos no reciben nada nuevo.
    let sent_to_students = rec.audience.lock().unwrap().len();
    let v = call(&core, "browser.open", json!({"place": "private"})).await;
    assert_eq!(rec.places(), ["private"]);
    assert_eq!(rec.preflights.lock().unwrap().as_slice(), [PAGE_URL], "antes de abrir se comprueba que se llega al sitio");
    assert_eq!(rec.last_want().page.unwrap().url, PAGE_URL);
    assert_eq!(rec.last_want().zoom, 1.25, "la letra empieza más grande que en un navegador normal");
    assert!(!rec.last_want().cinema);
    assert_eq!(v["browser"]["place"], "private");
    assert_eq!(v["browser"]["shown"], false);
    assert_eq!(v["browser"]["url"], PAGE_URL, "Mi pantalla sí ve la dirección completa");
    assert_eq!(v["browser"]["site"], "www.runt.gov.co");
    assert_eq!(v["browser"]["kind"], "page");
    assert_eq!(v["browser"]["adhoc"], false);
    assert_eq!(v["audience"]["stage"]["state"], "waiting");
    assert_eq!(rec.audience.lock().unwrap().len(), sent_to_students, "la pantalla de alumnos no cambió");

    // «Mostrar a los alumnos»: la MISMA página pasa al proyector, con sonido; no se vuelve a comprobar ni a cargar.
    let v = call(&core, "browser.open", json!({"place": "students"})).await;
    assert_eq!(rec.places(), ["private", "projected@Proyector+sonido"]);
    assert_eq!(rec.preflights.lock().unwrap().len(), 1);
    let (first, second) = {
        let wants = rec.wants.lock().unwrap();
        (wants[0].page.clone(), wants[1].page.clone())
    };
    assert_eq!(first, second, "misma página, misma navegación: solo cambia de lugar");
    assert_eq!(v["browser"]["place"], "projected");
    assert_eq!(v["browser"]["shown"], true);
    assert_eq!(v["audience"]["stage"]["state"], "showing");

    // Tecla B: se oculta (la página se conserva) y la pantalla de alumnos queda en la espera neutra.
    assert_eq!(call(&core, "classroom.blank", json!({})).await, true);
    assert_eq!(rec.places().last().unwrap(), "hidden");
    assert_eq!(rec.last_want().page, first);
    let v = state(&core).await;
    assert_eq!(v["audience"]["stage"], json!({"type": "standby", "title": null, "subtitle": null}));
    assert_eq!(v["browser"]["place"], "hidden");
    assert_eq!(v["browser"]["shown"], true, "sigue pedida para los alumnos: vuelve al quitar B");
    // B otra vez: vuelve al proyector.
    assert_eq!(call(&core, "classroom.blank", json!({})).await, false);
    assert_eq!(rec.places().last().unwrap(), "projected@Proyector+sonido");

    // Siguiente: la página se cierra (la ventana se destruye) y se ve el punto siguiente.
    call(&core, "classroom.next", json!({})).await;
    assert_eq!(rec.places(), ["private", "projected@Proyector+sonido", "hidden", "projected@Proyector+sonido", "ninguna"]);
    let v = state(&core).await;
    assert!(v["browser"].is_null());
    assert_eq!(v["session"]["stopIndex"], 1);
    assert_eq!(v["audience"]["stage"]["title"], "Ley de tránsito");
    assert_eq!(v["audience"]["stage"]["site"], "leyes.ejemplo.org");

    // Terminar la clase: no queda nada abierto ni nada más que pedir.
    call(&core, "classroom.end", json!({})).await;
    assert_eq!(rec.places().len(), 5);
    assert_eq!(rec.last_want(), BrowserWant::none());
    assert_audience_clean(&rec, true);
    // Mi pantalla sí recibió la dirección; la de alumnos, nunca.
    assert!(rec.private.lock().unwrap().iter().any(|s| s.contains(PAGE_URL)));
    assert!(rec.audience.lock().unwrap().iter().all(|s| !s.contains("ABC123") && !s.contains("SECRETO") && !s.contains("consulta/placa")));
}

#[tokio::test]
async fn terminar_la_clase_con_una_pagina_proyectada_la_cierra() {
    let (_dir, core, rec) = setup_browser();
    start_web_class(&core).await;
    call(&core, "browser.open", json!({"place": "students"})).await;
    assert_eq!(rec.places(), ["projected@Proyector+sonido"]);
    call(&core, "classroom.end", json!({})).await;
    assert_eq!(rec.places(), ["projected@Proyector+sonido", "ninguna"]);
    assert!(state(&core).await["browser"].is_null());
    // Fuera de una clase no se abre nada.
    let e = dispatch(&core, "browser.open", json!({"place": "private"})).await.unwrap_err();
    assert!(e.message.contains("No hay ninguna clase"), "{}", e.message);
    assert_audience_clean(&rec, true);
}

#[tokio::test]
async fn sin_internet_no_se_abre_nada_y_se_puede_reintentar() {
    let (_dir, core, rec) = setup_browser();
    start_web_class(&core).await;
    *rec.unreachable.lock().unwrap() = Some(BrowserFailure::Offline);

    // «Ver solo yo» sin Internet: el profesor ve el mensaje; los alumnos no se enteran.
    let v = call(&core, "browser.open", json!({"place": "private"})).await;
    assert!(rec.places().is_empty(), "no se abre ninguna ventana");
    assert_eq!(v["browser"]["error"], "offline");
    assert_eq!(v["browser"]["message"], "No hay Internet. Esta página no se puede mostrar ahora.");
    assert_eq!(v["browser"]["place"], "hidden");
    assert_eq!(v["browser"]["loading"], false);
    assert_eq!(v["audience"]["stage"]["state"], "waiting");

    // «Mostrar a los alumnos» sin Internet: mensaje en las dos pantallas.
    let v = call(&core, "browser.open", json!({"place": "students"})).await;
    assert!(rec.places().is_empty());
    assert_eq!(v["browser"]["error"], "offline");
    assert_eq!(v["browser"]["shown"], true);
    assert_eq!(v["audience"]["stage"], json!({"type": "web_page", "title": "Consulta del RUNT", "site": "www.runt.gov.co", "kind": "page", "state": "offline"}));
    // Las órdenes a la página no llegan a ninguna parte.
    let e = dispatch(&core, "browser.command", json!({"action": "back"})).await.unwrap_err();
    assert!(e.message.contains("Reintentar"), "{}", e.message);
    assert!(rec.commands.lock().unwrap().is_empty());

    // «Reintentar» todavía sin Internet, y con otro tipo de fallo.
    call(&core, "browser.command", json!({"action": "retry"})).await;
    assert!(rec.places().is_empty());
    *rec.unreachable.lock().unwrap() = Some(BrowserFailure::NotFound);
    call(&core, "browser.command", json!({"action": "retry"})).await;
    let v = state(&core).await;
    assert_eq!(v["browser"]["error"], "not_found");
    assert_eq!(v["browser"]["message"], "La página no abrió. Revise la dirección o inténtelo de nuevo.");
    assert_eq!(v["audience"]["stage"]["state"], "failed");
    assert!(rec.places().is_empty());

    // Vuelve Internet: «Reintentar» la abre donde se había pedido (en el proyector).
    *rec.unreachable.lock().unwrap() = None;
    call(&core, "browser.command", json!({"action": "retry"})).await;
    assert_eq!(rec.places(), ["projected@Proyector+sonido"]);
    let v = state(&core).await;
    assert!(v["browser"]["error"].is_null() && v["browser"]["message"].is_null());
    assert_eq!(v["browser"]["loading"], true);
    assert_eq!(v["audience"]["stage"]["state"], "showing");
    assert_eq!(rec.preflights.lock().unwrap().len(), 5);

    // Con una página ya abierta, una dirección a la que no se llega no la quita: solo avisa.
    *rec.unreachable.lock().unwrap() = Some(BrowserFailure::Offline);
    let e = dispatch(&core, "browser.go", json!({"text": "mintransporte.gov.co"})).await.unwrap_err();
    assert_eq!(e.message, "No hay Internet. Esta página no se puede mostrar ahora.");
    let v = state(&core).await;
    assert!(v["browser"]["error"].is_null());
    assert_eq!(v["browser"]["url"], PAGE_URL);
    assert_eq!(rec.places(), ["projected@Proyector+sonido"]);
    assert_audience_clean(&rec, true);
}

#[tokio::test]
async fn lo_que_avisa_el_navegador_llega_a_la_clase() {
    let (_dir, core, rec) = setup_browser();
    start_web_class(&core).await;
    call(&core, "browser.open", json!({"place": "students"})).await;
    let epoch = rec.epoch();

    // Estado de la página: va a Mi pantalla, nunca a la de alumnos.
    let status = BrowserStatus {
        url: "https://www.runt.gov.co/consulta/resultado?id=77".into(),
        title: "TITULO_DE_LA_PAGINA".into(),
        loading: false,
        can_back: true,
        can_forward: false,
        editing: false,
        video: Some(BrowserVideo { t: 12.5, d: Some(90.0), paused: false, muted: false, vol: 0.8, ended: false }),
    };
    core.on_browser_event(epoch, BrowserEvent::Status(status.clone()));
    let v = state(&core).await;
    assert_eq!(v["browser"]["title"], "TITULO_DE_LA_PAGINA");
    assert_eq!(v["browser"]["url"], "https://www.runt.gov.co/consulta/resultado?id=77");
    assert_eq!(v["browser"]["canBack"], true);
    assert_eq!(v["browser"]["video"], json!({"t": 12.5, "d": 90.0, "paused": false, "muted": false, "vol": 0.8, "ended": false}));
    assert_eq!(rec.places(), ["projected@Proyector+sonido"], "un aviso de estado no mueve la ventana");

    // Un aviso de una página anterior (otro epoch) se ignora.
    core.on_browser_event(epoch + 1, BrowserEvent::Failed(BrowserFailure::Crashed));
    core.on_browser_event(epoch.wrapping_sub(1), BrowserEvent::Closed);
    core.on_browser_event(epoch + 1, BrowserEvent::Key(BrowserKey::Blank));
    let v = state(&core).await;
    assert!(v["browser"]["error"].is_null());
    assert_eq!(v["blank"], false);
    assert_eq!(rec.places().len(), 1);

    // Tecla B con el foco dentro de la página: oculta; otra vez, vuelve.
    core.on_browser_event(epoch, BrowserEvent::Key(BrowserKey::Blank));
    assert_eq!(state(&core).await["blank"], true);
    assert_eq!(rec.places().last().unwrap(), "hidden");
    core.on_browser_event(epoch, BrowserEvent::Key(BrowserKey::Blank));
    assert_eq!(state(&core).await["blank"], false);
    assert_eq!(rec.places().last().unwrap(), "projected@Proyector+sonido");

    // La página quiso descargar un archivo: aviso para el profesor, una vez por intento.
    core.on_browser_event(epoch, BrowserEvent::Blocked(BrowserBlocked::Download));
    let v = state(&core).await;
    assert_eq!(v["browser"]["blocked"], "download");
    assert!(v["browser"]["blockedMessage"].as_str().unwrap().contains("no descarga archivos"));
    assert_eq!(v["browser"]["blockedRev"], 1);
    core.on_browser_event(epoch, BrowserEvent::Blocked(BrowserBlocked::Address));
    let v = state(&core).await;
    assert_eq!(v["browser"]["blockedMessage"], "Esa dirección no se puede abrir aquí.");
    assert_eq!(v["browser"]["blockedRev"], 2);

    // Foto nueva de lo proyectado.
    core.on_browser_event(epoch, BrowserEvent::Preview);
    assert_eq!(state(&core).await["browser"]["previewRev"], 1);

    // La página falla: se oculta y las dos pantallas lo dicen con sus palabras.
    core.on_browser_event(epoch, BrowserEvent::Failed(BrowserFailure::Certificate));
    assert_eq!(rec.places().last().unwrap(), "hidden");
    let v = state(&core).await;
    assert_eq!(v["browser"]["message"], "Esta página no es segura y no se muestra.");
    assert_eq!(v["audience"]["stage"]["state"], "failed");
    call(&core, "browser.command", json!({"action": "retry"})).await;
    assert_eq!(rec.places().last().unwrap(), "projected@Proyector+sonido");
    assert_eq!(rec.last_want().page.unwrap().nav, 2, "reintentar es una navegación nueva en la misma ventana");
    assert_eq!(rec.epoch(), epoch);

    // Tecla «siguiente» (presentador) con el foco en la página proyectada: pasa de punto y la cierra.
    core.on_browser_event(epoch, BrowserEvent::Key(BrowserKey::Next));
    let v = state(&core).await;
    assert_eq!(v["session"]["stopIndex"], 1);
    assert!(v["browser"].is_null());
    assert_eq!(rec.places().last().unwrap(), "ninguna");
    // «Anterior»: vuelve al punto, pero la página no se abre sola.
    core.on_browser_event(epoch, BrowserEvent::Key(BrowserKey::Prev));
    assert_eq!(state(&core).await["session"]["stopIndex"], 1, "un aviso de la página ya cerrada no hace nada");
    call(&core, "classroom.prev", json!({})).await;
    let v = state(&core).await;
    assert_eq!(v["session"]["stopIndex"], 0);
    assert!(v["browser"].is_null());
    assert_eq!(v["audience"]["stage"]["state"], "waiting");

    // En «solo para mí», las teclas de pasar de punto no le cierran la página al profesor; B sí funciona.
    call(&core, "browser.open", json!({"place": "private"})).await;
    let epoch2 = rec.epoch();
    assert_ne!(epoch2, epoch, "cada página que se abre de nuevo tiene su propio epoch");
    core.on_browser_event(epoch2, BrowserEvent::Key(BrowserKey::Next));
    let v = state(&core).await;
    assert_eq!(v["session"]["stopIndex"], 0);
    assert_eq!(v["browser"]["place"], "private");
    core.on_browser_event(epoch2, BrowserEvent::Key(BrowserKey::Blank));
    let v = state(&core).await;
    assert_eq!(v["blank"], true);
    assert_eq!(v["browser"]["place"], "private", "ocultar la pantalla de alumnos no le quita la página al profesor");
    core.on_browser_event(epoch2, BrowserEvent::Key(BrowserKey::Blank));

    // El profesor cierra la ventana con la X: queda como si no se hubiera abierto, sin mensajes.
    core.on_browser_event(epoch2, BrowserEvent::Closed);
    let v = state(&core).await;
    assert!(v["browser"].is_null());
    assert_eq!(v["audience"]["stage"]["state"], "waiting");
    assert_eq!(rec.places().last().unwrap(), "ninguna");
    assert_audience_clean(&rec, true);
}

#[tokio::test]
async fn la_pantalla_de_alumnos_no_puede_manejar_el_navegador() {
    let (_dir, core, rec) = setup_browser();
    start_web_class(&core).await;
    call(&core, "browser.open", json!({"place": "students"})).await;
    for (cmd, a) in [
        ("browser.open", json!({"place": "students", "text": "https://ejemplo.org"})),
        ("browser.go", json!({"text": "https://ejemplo.org"})),
        ("browser.place", json!({"place": "private"})),
        ("browser.command", json!({"action": "back"})),
        ("browser.command", json!({"action": "click", "x": 0.5, "y": 0.5})),
        ("browser.close", json!({})),
        ("browser.adhoc", json!({})),
        ("browser.clearData", json!({})),
        ("classroom.state", json!({})),
    ] {
        let e = crate::api::dispatch_audience(&core, cmd, a).unwrap_err();
        assert_eq!(e.code, "forbidden", "{cmd}");
    }
    assert_eq!(rec.places(), ["projected@Proyector+sonido"], "nada cambió");
    assert!(rec.commands.lock().unwrap().is_empty());
    assert_eq!(state(&core).await["browser"]["url"], PAGE_URL);
    // Lo único que la pantalla de alumnos recibe de una página: la tarjeta.
    let snapshot = crate::api::dispatch_audience(&core, "audience.snapshot", json!({})).unwrap();
    assert_eq!(snapshot["stage"], json!({"type": "web_page", "title": "Consulta del RUNT", "site": "www.runt.gov.co", "kind": "page", "state": "showing"}));
    assert!(snapshot.get("browser").is_none() && snapshot.get("browserCaps").is_none());
    // Las teclas del presentador siguen funcionando desde la ventana de alumnos.
    crate::api::dispatch_audience(&core, "audience.key", json!({"action": "blank"})).unwrap();
    assert_eq!(rec.places().last().unwrap(), "hidden");
}

#[tokio::test]
async fn botones_de_la_pagina_y_tamano_de_la_letra() {
    let (_dir, core, rec) = setup_browser();
    start_web_class(&core).await;
    // Sin página abierta, los botones avisan en vez de fallar en silencio.
    for action in ["back", "reload", "retry", "variant", "cinema"] {
        let e = dispatch(&core, "browser.command", json!({"action": action})).await.unwrap_err();
        assert_eq!(e.message, "No hay ninguna página abierta.", "{action}");
    }
    assert!(dispatch(&core, "browser.place", json!({"place": "students"})).await.is_err());
    assert!(dispatch(&core, "browser.go", json!({"text": "ejemplo.org"})).await.is_err());

    call(&core, "browser.open", json!({"place": "students"})).await;
    for a in [
        json!({"action": "back"}),
        json!({"action": "forward"}),
        json!({"action": "reload"}),
        json!({"action": "scroll", "value": 0.85}),
        json!({"action": "scroll", "value": -400}),
        json!({"action": "click", "x": 0.25, "y": 7}),
        json!({"action": "wheel", "x": 0.5, "y": 0.5, "value": -120}),
        json!({"action": "retry"}),
    ] {
        call(&core, "browser.command", a).await;
    }
    assert_eq!(
        rec.commands.lock().unwrap().as_slice(),
        [
            BrowserCommand::Back,
            BrowserCommand::Forward,
            BrowserCommand::Reload,
            BrowserCommand::ScrollPages(0.85),
            BrowserCommand::ScrollPages(-10.0),
            BrowserCommand::Click { x: 0.25, y: 1.0 },
            BrowserCommand::Wheel { x: 0.5, y: 0.5, dy: -120.0 },
            // «Reintentar» sobre una página sana solo la recarga.
            BrowserCommand::Reload,
        ]
    );
    for bad in [json!({"action": "scroll"}), json!({"action": "click", "x": 0.5}), json!({"action": "borrar"}), json!({"action": "video"})] {
        assert!(dispatch(&core, "browser.command", bad).await.is_err());
    }

    // «Letra +» y «Letra −»: cambia la página abierta y queda guardado para las siguientes.
    assert_eq!(call(&core, "browser.command", json!({"action": "zoom", "value": 1})).await, 1.38);
    assert_eq!(rec.last_want().zoom, 1.38);
    assert_eq!(call(&core, "settings.get", json!({})).await["browserZoom"], 1.38);
    for _ in 0..12 {
        call(&core, "browser.command", json!({"action": "zoom", "value": 1})).await;
    }
    assert_eq!(state(&core).await["browser"]["zoom"], 2.5, "tope por arriba");
    for _ in 0..30 {
        call(&core, "browser.command", json!({"action": "zoom", "value": -1})).await;
    }
    assert_eq!(rec.last_want().zoom, 0.75, "tope por abajo");
    assert_eq!(call(&core, "settings.get", json!({})).await["browserZoom"], 0.75);
    // La página siguiente se abre con ese tamaño.
    call(&core, "classroom.next", json!({})).await;
    call(&core, "browser.open", json!({"place": "private"})).await;
    assert_eq!(rec.last_want().zoom, 0.75);

    // «Solo el video».
    assert_eq!(call(&core, "browser.command", json!({"action": "cinema"})).await, true);
    assert!(rec.last_want().cinema);
    assert_eq!(call(&core, "browser.command", json!({"action": "cinema", "on": false})).await, false);
    assert!(!rec.last_want().cinema);

    // «Ir»: otra dirección en la misma ventana (misma sesión, navegación nueva).
    let before = rec.last_want().page.unwrap();
    let v = call(&core, "browser.go", json!({"text": "mintransporte.gov.co/normas"})).await;
    let after = rec.last_want().page.unwrap();
    assert_eq!((after.epoch, after.nav), (before.epoch, before.nav + 1));
    assert_eq!(after.url, "https://mintransporte.gov.co/normas");
    assert_eq!(v["browser"]["place"], "private", "«Ir» no cambia a quién se le muestra");
    // Una dirección de la propia aplicación o de este equipo no se abre.
    for text in ["http://tauri.localhost/index.html", "aula.localhost/abc", "javascript:alert(1)", "http://127.0.0.1:11434"] {
        let e = dispatch(&core, "browser.go", json!({"text": text})).await.unwrap_err();
        assert_eq!(e.message, "Esa dirección no se puede abrir aquí.", "{text}");
    }
    assert_eq!(rec.last_want().page.unwrap(), after);

    // «Cerrar la página».
    call(&core, "browser.close", json!({})).await;
    assert_eq!(rec.places().last().unwrap(), "ninguna");
    assert!(state(&core).await["browser"].is_null());
    assert_audience_clean(&rec, true);
}

#[tokio::test]
async fn navegacion_libre_abre_primero_solo_para_el_profesor() {
    let (dir, core, rec) = setup_browser();
    let (class_id, _) = build_class(&core, dir.path()).await;
    call(&core, "projection.open", json!({})).await;
    call(&core, "classroom.start", json!({"classId": class_id})).await;
    // Fuera de la navegación libre no se abre una dirección cualquiera.
    let e = dispatch(&core, "browser.open", json!({"place": "private", "text": "glorietas"})).await.unwrap_err();
    assert!(e.message.contains("Navegador"), "{}", e.message);
    let e = dispatch(&core, "browser.open", json!({"place": "private"})).await.unwrap_err();
    assert_eq!(e.message, "El punto actual no es una página web.");

    // Ir hasta el PDF y dejarlo en pantalla.
    call(&core, "classroom.goto", json!({"index": 1})).await;
    let before = state(&core).await["audience"]["stage"].clone();
    assert_eq!(before["type"], "pdf");
    let sent = rec.audience.lock().unwrap().len();

    // «Navegador»: aparece la caja de la dirección; no se abre nada ni cambia el proyector.
    call(&core, "browser.adhoc", json!({})).await;
    let v = state(&core).await;
    assert_eq!(v["session"]["mode"], "browser");
    assert!(v["browser"].is_null());
    assert_eq!(v["audience"]["stage"], before);
    let e = dispatch(&core, "browser.open", json!({"place": "private"})).await.unwrap_err();
    assert!(e.message.contains("Escriba"), "{}", e.message);

    // El profesor escribe «glorietas» y pulsa «Ir»: búsqueda segura, solo para él.
    let v = call(&core, "browser.go", json!({"text": "glorietas en Colombia"})).await;
    assert_eq!(rec.places(), ["private"]);
    let search = "https://www.google.com/search?q=glorietas+en+Colombia&hl=es&safe=active";
    assert_eq!(rec.last_want().page.unwrap().url, search);
    assert_eq!(v["browser"]["adhoc"], true);
    assert_eq!(v["browser"]["url"], search);
    assert_eq!(v["audience"]["stage"], before, "los alumnos siguen viendo el PDF");
    assert_eq!(rec.audience.lock().unwrap().len(), sent, "y no recibieron nada");

    // «Mostrar a los alumnos».
    let v = call(&core, "browser.place", json!({"place": "students"})).await;
    assert!(v.is_null());
    assert_eq!(rec.places().last().unwrap(), "projected@Proyector+sonido");
    let v = state(&core).await;
    assert_eq!(v["audience"]["stage"], json!({"type": "web_page", "title": "Página web", "site": "www.google.com", "kind": "page", "state": "showing"}));
    // Otra búsqueda con la página proyectada: misma ventana.
    call(&core, "browser.open", json!({"place": "students", "text": "www.runt.gov.co"})).await;
    assert_eq!(rec.last_want().page.unwrap().url, "https://www.runt.gov.co/");
    assert_eq!(rec.last_want().page.unwrap().nav, 2);
    assert_eq!(state(&core).await["audience"]["stage"]["site"], "www.runt.gov.co");

    // «Traer a mi pantalla»: los alumnos vuelven a ver el PDF.
    call(&core, "browser.place", json!({"place": "private"})).await;
    assert_eq!(rec.places().last().unwrap(), "private");
    assert_eq!(state(&core).await["audience"]["stage"], before);

    // «Siguiente» sale de la navegación libre (sin avanzar) y cierra la página.
    call(&core, "browser.place", json!({"place": "students"})).await;
    call(&core, "classroom.next", json!({})).await;
    let v = state(&core).await;
    assert_eq!(v["session"]["mode"], "item");
    assert_eq!(v["session"]["stopIndex"], 1);
    assert!(v["browser"].is_null());
    assert_eq!(v["audience"]["stage"], before);
    assert_eq!(rec.places().last().unwrap(), "ninguna");

    // «Volver al contenido» con una página abierta, y cerrar la ventana con la X.
    call(&core, "browser.adhoc", json!({})).await;
    call(&core, "browser.open", json!({"place": "private", "text": "maps.google.com"})).await;
    call(&core, "browser.close", json!({})).await;
    assert_eq!(state(&core).await["session"]["mode"], "item");
    assert_eq!(rec.places().last().unwrap(), "ninguna");
    call(&core, "browser.adhoc", json!({})).await;
    call(&core, "browser.open", json!({"place": "students", "text": "maps.google.com"})).await;
    core.on_browser_event(rec.epoch(), BrowserEvent::Closed);
    let v = state(&core).await;
    assert_eq!(v["session"]["mode"], "item");
    assert!(v["browser"].is_null());

    // Sin Internet en la navegación libre: mensaje y «Reintentar», nada abierto.
    call(&core, "browser.adhoc", json!({})).await;
    *rec.unreachable.lock().unwrap() = Some(BrowserFailure::Offline);
    let opened = rec.places().len();
    let v = call(&core, "browser.go", json!({"text": "simit.org.co"})).await;
    assert_eq!(v["browser"]["error"], "offline");
    assert_eq!(v["browser"]["url"], "https://simit.org.co/");
    assert_eq!(rec.places().len(), opened);
    assert_eq!(v["audience"]["stage"], before, "el profesor la abría solo para él: los alumnos no ven ningún aviso");
    // Terminar la clase desde la navegación libre.
    call(&core, "classroom.end", json!({})).await;
    assert!(state(&core).await["browser"].is_null());
    assert_audience_clean(&rec, true);
}

#[tokio::test]
async fn el_proyector_y_la_pagina_web() {
    let (_dir, core, rec) = setup_browser();
    let class_id = build_web_class(&core).await;
    // Ensayo sin proyector: «Mostrar a los alumnos» la deja en la pantalla del profesor, con sonido.
    call(&core, "classroom.start", json!({"classId": class_id, "rehearsal": true})).await;
    call(&core, "classroom.show", json!({})).await;
    let v = call(&core, "browser.open", json!({"place": "students"})).await;
    assert_eq!(rec.places(), ["private+sonido"]);
    assert_eq!(v["browser"]["place"], "private");
    assert_eq!(v["browser"]["shown"], true);
    assert_eq!(v["audience"]["stage"]["state"], "showing");

    // Se abre el proyector a media clase: nada aparece de golpe.
    call(&core, "projection.open", json!({})).await;
    assert_eq!(rec.places().last().unwrap(), "hidden");
    assert_eq!(state(&core).await["blank"], true);
    call(&core, "classroom.blank", json!({"blank": false})).await;
    assert_eq!(rec.places().last().unwrap(), "projected@Proyector+sonido");

    // El profesor arrastra Mi pantalla a la pantalla del proyector: la de alumnos se muda, y la página con ella.
    let moved = vec![monitor("Pantalla del portátil", false), monitor("Proyector", true)];
    *rec.monitors.lock().unwrap() = moved.clone();
    core.on_monitors_changed(&moved);
    assert_eq!(rec.places().last().unwrap(), "projected@Pantalla del portátil+sonido");
    let back = vec![monitor("Pantalla del portátil", true), monitor("Proyector", false)];
    *rec.monitors.lock().unwrap() = back.clone();
    core.on_monitors_changed(&back);

    // Se desconecta el proyector: la página se oculta y la clase sigue.
    let single = vec![monitor("Pantalla del portátil", true)];
    *rec.monitors.lock().unwrap() = single.clone();
    core.on_monitors_changed(&single);
    assert_eq!(rec.places().last().unwrap(), "hidden");
    let v = state(&core).await;
    assert_eq!(v["projector"]["disconnected"], true);
    assert_eq!(v["browser"]["place"], "hidden");
    assert!(rec.last_want().page.is_some(), "la página se conserva");
    // Vuelve el proyector: sigue oculta hasta que el profesor quita «Ocultar pantalla».
    *rec.monitors.lock().unwrap() = back.clone();
    core.on_monitors_changed(&back);
    call(&core, "projection.open", json!({})).await;
    assert_eq!(rec.places().last().unwrap(), "hidden");
    call(&core, "classroom.blank", json!({"blank": false})).await;
    assert_eq!(rec.places().last().unwrap(), "projected@Proyector+sonido");

    // El profesor cierra la pantalla de alumnos: la página NO salta a su pantalla con sonido.
    call(&core, "projection.close", json!({})).await;
    assert_eq!(rec.places().last().unwrap(), "hidden");
    let v = state(&core).await;
    assert_eq!(v["browser"]["shown"], false);
    assert_eq!(v["audience"]["stage"]["state"], "waiting");
    // Igual si la ventana de alumnos se cierra sola (Alt+F4).
    call(&core, "projection.open", json!({})).await;
    call(&core, "classroom.blank", json!({"blank": false})).await;
    call(&core, "browser.place", json!({"place": "students"})).await;
    assert_eq!(rec.places().last().unwrap(), "projected@Proyector+sonido");
    core.on_audience_closed();
    assert_eq!(rec.places().last().unwrap(), "hidden");
    assert_eq!(state(&core).await["browser"]["shown"], false);

    // Una pausa con cuenta regresiva oculta la página proyectada y al terminar vuelve.
    call(&core, "projection.open", json!({})).await;
    call(&core, "classroom.blank", json!({"blank": false})).await;
    call(&core, "browser.place", json!({"place": "students"})).await;
    call(&core, "classroom.countdown", json!({"minutes": 5})).await;
    assert_eq!(rec.places().last().unwrap(), "hidden");
    assert_eq!(state(&core).await["audience"]["stage"]["type"], "countdown");
    call(&core, "classroom.countdownStop", json!({})).await;
    assert_eq!(rec.places().last().unwrap(), "projected@Proyector+sonido");
    call(&core, "classroom.end", json!({})).await;
    assert_eq!(rec.places().last().unwrap(), "ninguna");
    assert_audience_clean(&rec, true);
}

#[tokio::test]
async fn el_interruptor_de_ajustes_deja_todo_como_antes() {
    let (_dir, core, rec) = setup_browser();
    let v = start_web_class(&core).await;
    assert_eq!(v["audience"]["stage"]["type"], "web_page");
    call(&core, "browser.open", json!({"place": "students"})).await;
    assert_eq!(rec.places(), ["projected@Proyector+sonido"]);

    // Apagar «Mostrar páginas web dentro de la aplicación» a media clase: la página se cierra ya.
    let s = call(&core, "settings.update", json!({"patch": {"browserEnabled": false}})).await;
    assert_eq!(s["browserEnabled"], false);
    assert_eq!(rec.places(), ["projected@Proyector+sonido", "ninguna"]);
    let v = state(&core).await;
    assert!(v["browserCaps"].is_null() && v["browser"].is_null());
    assert_eq!(v["audience"]["stage"], json!({"type": "link", "title": "Consulta del RUNT"}), "igual que antes de que existiera el navegador");
    for (cmd, a) in [
        ("browser.open", json!({"place": "students"})),
        ("browser.adhoc", json!({})),
        ("browser.go", json!({"text": "ejemplo.org"})),
        ("browser.place", json!({"place": "students"})),
    ] {
        let e = dispatch(&core, cmd, a).await.unwrap_err();
        assert!(e.message.contains("no están disponibles"), "{cmd}: {}", e.message);
    }
    assert_eq!(rec.places().len(), 2);
    assert_eq!(rec.preflights.lock().unwrap().len(), 1);

    // Encenderlo de nuevo.
    call(&core, "settings.update", json!({"patch": {"browserEnabled": true}})).await;
    let v = state(&core).await;
    assert_eq!(v["browserCaps"]["preview"], true);
    assert_eq!(v["audience"]["stage"]["type"], "web_page");
    call(&core, "classroom.end", json!({})).await;

    // Un anfitrión sin navegador (el de siempre) nunca recibe nada y rechaza los comandos.
    let (_dir2, plain, rec2) = setup();
    let class_id = build_web_class(&plain).await;
    call(&plain, "classroom.start", json!({"classId": class_id})).await;
    call(&plain, "classroom.show", json!({})).await;
    let v = state(&plain).await;
    assert!(v["browserCaps"].is_null());
    assert_eq!(v["audience"]["stage"]["type"], "link");
    assert!(dispatch(&plain, "browser.open", json!({"place": "students"})).await.is_err());
    assert!(dispatch(&plain, "browser.adhoc", json!({})).await.is_err());
    assert!(rec2.places().is_empty() && rec2.preflights.lock().unwrap().is_empty());
}

#[tokio::test]
async fn borrar_lo_que_recuerda_el_navegador_solo_fuera_de_clase() {
    let (_dir, core, rec) = setup_browser();
    call(&core, "browser.clearData", json!({})).await;
    assert_eq!(*rec.cleared.lock().unwrap(), 1);
    start_web_class(&core).await;
    let e = dispatch(&core, "browser.clearData", json!({})).await.unwrap_err();
    assert!(e.message.contains("Termine la clase"), "{}", e.message);
    assert_eq!(*rec.cleared.lock().unwrap(), 1);
    call(&core, "classroom.end", json!({})).await;
    call(&core, "browser.clearData", json!({})).await;
    assert_eq!(*rec.cleared.lock().unwrap(), 2);
}

#[tokio::test]
async fn la_foto_de_lo_proyectado_solo_existe_mientras_se_proyecta() {
    use crate::api::{is_private_resource, serve_resource, serve_resource_to, Viewer};
    let (_dir, core, rec) = setup_browser();
    let main = |core: &Core| serve_resource_to(core, Viewer::Main, "~navegador", None);
    start_web_class(&core).await;
    assert_eq!(main(&core).status, 404, "sin página no hay foto");
    call(&core, "browser.open", json!({"place": "private"})).await;
    assert_eq!(main(&core).status, 404, "«solo para mí» no tiene foto");
    call(&core, "browser.place", json!({"place": "students"})).await;
    let photo = main(&core);
    assert_eq!((photo.status, photo.content_type), (200, "image/png"));
    assert!(photo.body.starts_with(b"\x89PNG"));
    assert!(photo.headers.iter().any(|(k, v)| *k == "Cache-Control" && v == "no-store"));

    // La pantalla de alumnos NUNCA la recibe, ni siquiera mientras se proyecta: ni por
    // el camino de siempre (`serve_resource`) ni diciendo quién es.
    assert!(is_private_resource("~navegador") && !is_private_resource("abc") && !is_private_resource("abc~fondo"));
    for photo in [serve_resource(&core, "~navegador", None), serve_resource_to(&core, Viewer::Audience, "~navegador", None)] {
        assert_eq!(photo.status, 404);
        assert!(photo.body.is_empty());
    }
    // Tampoco con otras formas de escribir el identificador.
    for id in ["~navegador/", "/~navegador", "%7Enavegador", "~NAVEGADOR", "~navegador~fondo", "x/../~navegador"] {
        assert_ne!(serve_resource(&core, id, None).status, 200, "{id}");
        assert_ne!(serve_resource_to(&core, Viewer::Audience, id, None).status, 200, "{id}");
    }
    // Ni pidiéndola como si fuera un comando.
    assert_eq!(crate::api::dispatch_audience(&core, "resources.get", json!({"id": "~navegador"})).unwrap_err().code, "forbidden");

    call(&core, "classroom.blank", json!({"blank": true})).await;
    assert_eq!(main(&core).status, 404, "oculta con B: tampoco");
    call(&core, "classroom.end", json!({})).await;
    assert_eq!(main(&core).status, 404);
    assert_eq!(rec.places().last().unwrap(), "ninguna");
}

#[tokio::test]
async fn salir_de_la_demostracion_cierra_la_pagina_abierta() {
    let (_dir, core, rec) = setup_browser();
    call(&core, "demo.start", json!({})).await;
    assert_eq!(state(&core).await["browserCaps"]["preview"], true, "la demostración usa los mismos ajustes");
    start_web_class(&core).await;
    call(&core, "browser.open", json!({"place": "students"})).await;
    assert_eq!(rec.places(), ["projected@Proyector+sonido"]);
    // Salir con la clase todavía en curso.
    call(&core, "demo.stop", json!({})).await;
    assert_eq!(rec.places(), ["projected@Proyector+sonido", "ninguna"]);
    let v = state(&core).await;
    assert!(v["session"].is_null() && v["browser"].is_null());
    assert_audience_clean(&rec, true);
}

#[tokio::test]
async fn restaurar_una_copia_respeta_el_interruptor_guardado_en_ella() {
    let (dir, core, rec) = setup_browser();
    // Copia hecha con las páginas web apagadas.
    call(&core, "settings.update", json!({"patch": {"browserEnabled": false}})).await;
    let zip = dir.path().join("copia.zip");
    call(&core, "backup.create", json!({"path": zip.to_string_lossy()})).await;
    call(&core, "settings.update", json!({"patch": {"browserEnabled": true}})).await;
    assert!(state(&core).await["browserCaps"].is_object());
    // Con una clase en curso no se restaura (y por eso nunca hay una página abierta al restaurar).
    start_web_class(&core).await;
    call(&core, "browser.open", json!({"place": "students"})).await;
    assert!(dispatch(&core, "backup.restore", json!({"path": zip.to_string_lossy()})).await.is_err());
    call(&core, "classroom.end", json!({})).await;
    assert_eq!(rec.places().last().unwrap(), "ninguna");
    call(&core, "backup.restore", json!({"path": zip.to_string_lossy()})).await;
    let v = state(&core).await;
    assert!(v["browserCaps"].is_null(), "los ajustes restaurados valen desde ya");
    assert_eq!(rec.last_want(), BrowserWant::none());
}

#[tokio::test]
async fn video_de_la_pagina_otra_forma_de_abrir_y_aviso_si_no_arranca() {
    let (_dir, core, rec) = setup_browser();
    start_web_class(&core).await;
    call(&core, "browser.open", json!({"place": "students"})).await;
    let epoch = rec.epoch();
    let video = |t: f64, paused: bool| {
        BrowserEvent::Status(BrowserStatus { video: Some(BrowserVideo { t, d: Some(60.0), paused, muted: false, vol: 1.0, ended: false }), ..Default::default() })
    };

    // Los botones del video van a la página.
    core.on_browser_event(epoch, video(3.0, true));
    for (action, value) in [("toggle", None), ("seek_by", Some(-10.0)), ("seek", Some(42.0)), ("volume", Some(7.0)), ("pause", None)] {
        call(&core, "browser.command", json!({"action": "video", "video": action, "value": value})).await;
    }
    assert_eq!(
        rec.commands.lock().unwrap().as_slice(),
        [
            BrowserCommand::Video(VideoCommand::Play),
            BrowserCommand::Video(VideoCommand::SeekBy(-10.0)),
            BrowserCommand::Video(VideoCommand::Seek(42.0)),
            BrowserCommand::Video(VideoCommand::Volume(1.0)),
            BrowserCommand::Video(VideoCommand::Pause),
        ]
    );
    core.on_browser_event(epoch, video(5.0, false));
    call(&core, "browser.command", json!({"action": "video", "video": "toggle"})).await;
    assert_eq!(rec.commands.lock().unwrap().last(), Some(&BrowserCommand::Video(VideoCommand::Pause)), "si está sonando, alterna a pausa");
    assert!(dispatch(&core, "browser.command", json!({"action": "video", "video": "bailar"})).await.is_err());

    // «Reproducir» y el video no arranca: a los 8 segundos Mi pantalla avisa.
    core.on_browser_event(epoch, video(5.0, true));
    call(&core, "browser.command", json!({"action": "video", "video": "play"})).await;
    assert_eq!(state(&core).await["browser"]["noVideoYet"], false, "todavía es pronto");
    assert_eq!(state(&core).await["browser"]["playAsked"], true, "Mi pantalla sabe que se espera el video");
    let rewind = |ms: i64| {
        let mut cs = core.classroom.lock().unwrap();
        let b = cs.browser.as_mut().unwrap();
        b.play_asked_at = b.play_asked_at.map(|at| at - ms);
    };
    rewind(9_000);
    assert_eq!(state(&core).await["browser"]["noVideoYet"], true);
    // El video por fin avanza: el aviso desaparece.
    core.on_browser_event(epoch, video(6.5, false));
    assert_eq!(state(&core).await["browser"]["noVideoYet"], false);
    assert_eq!(state(&core).await["browser"]["playAsked"], false, "ya arrancó: no se espera nada");
    // Tampoco avisa si el profesor lo pausó.
    call(&core, "browser.command", json!({"action": "video", "video": "play"})).await;
    call(&core, "browser.command", json!({"action": "video", "video": "pause"})).await;
    assert!(core.classroom.lock().unwrap().browser.as_ref().unwrap().play_asked_at.is_none());
    assert_eq!(state(&core).await["browser"]["playAsked"], false);

    // «Probar de otra forma»: una página normal solo tiene una.
    let v = state(&core).await;
    assert_eq!((v["browser"]["variants"].as_u64(), v["browser"]["variant"].as_u64()), (Some(1), Some(0)));
    let e = dispatch(&core, "browser.command", json!({"action": "variant"})).await.unwrap_err();
    assert!(e.message.contains("una forma"), "{}", e.message);
    // Un enlace con dos direcciones (como los videos de otras plataformas) pasa de una a otra.
    {
        let mut cs = core.classroom.lock().unwrap();
        let b = cs.browser.as_mut().unwrap();
        b.kind = crate::classroom::BrowserKind::Video { site: crate::online_video::VideoSite::Facebook };
        b.urls = vec![PAGE_URL.into(), "https://www.runt.gov.co/otra-forma".into()];
    }
    call(&core, "browser.command", json!({"action": "variant"})).await;
    let page = rec.last_want().page.unwrap();
    assert_eq!((page.epoch, page.nav, page.url.as_str()), (epoch, 2, "https://www.runt.gov.co/otra-forma"));
    let v = state(&core).await;
    assert_eq!((v["browser"]["variants"].as_u64(), v["browser"]["variant"].as_u64()), (Some(2), Some(1)));
    assert_eq!(v["browser"]["kind"], "video");
    assert_eq!(v["browser"]["videoSite"], "facebook");
    call(&core, "browser.command", json!({"action": "variant"})).await;
    assert_eq!(rec.last_want().page.unwrap().url, PAGE_URL, "después de la última vuelve a la primera");
    assert_audience_clean(&rec, true);
}

#[tokio::test]
async fn si_la_clase_sigue_mientras_se_comprueba_la_conexion_la_pagina_no_se_abre() {
    // Un navegador de prueba que tarda en responder «¿se llega?»: espera a que la prueba le dé paso.
    struct Slow {
        rec: Arc<Recorder>,
        asked: Arc<tokio::sync::Notify>,
        answer: Arc<tokio::sync::Notify>,
    }
    impl BrowserHost for Slow {
        fn caps(&self) -> Option<BrowserCaps> {
            self.rec.caps()
        }
        fn preflight(&self, _: &str) -> crate::update::BoxFuture<'_, Result<(), BrowserFailure>> {
            Box::pin(async {
                self.asked.notify_one();
                self.answer.notified().await;
                Ok(())
            })
        }
        fn apply(&self, want: &BrowserWant) {
            self.rec.apply(want)
        }
        fn command(&self, cmd: BrowserCommand) {
            self.rec.command(cmd)
        }
    }
    let (_dir, core, rec) = setup();
    let (asked, answer) = (Arc::new(tokio::sync::Notify::new()), Arc::new(tokio::sync::Notify::new()));
    core.set_browser(Arc::new(Slow { rec: rec.clone(), asked: asked.clone(), answer: answer.clone() }));
    start_web_class(&core).await;
    // El profesor pulsa «Mostrar a los alumnos» y, mientras se comprueba la conexión, «Siguiente».
    let opening = {
        let core = core.clone();
        tokio::spawn(async move { dispatch(&core, "browser.open", json!({"place": "students"})).await })
    };
    asked.notified().await;
    call(&core, "classroom.next", json!({})).await;
    answer.notify_one();
    assert!(opening.await.unwrap().is_ok());
    let v = state(&core).await;
    assert_eq!(v["session"]["stopIndex"], 1);
    assert!(v["browser"].is_null(), "la página del punto anterior no aparece sobre el punto nuevo");
    assert!(rec.places().is_empty());

    // Lo mismo si mientras tanto termina la clase.
    call(&core, "classroom.prev", json!({})).await;
    let opening = {
        let core = core.clone();
        tokio::spawn(async move { dispatch(&core, "browser.open", json!({"place": "private"})).await })
    };
    asked.notified().await;
    call(&core, "classroom.end", json!({})).await;
    answer.notify_one();
    assert!(opening.await.unwrap().is_ok());
    assert!(state(&core).await["browser"].is_null());
    assert!(rec.places().is_empty());
}

#[test]
fn un_navegador_que_avisa_desde_dentro_no_deja_bloqueada_la_clase() {
    // Un anfitrión que rompe la regla y le avisa al núcleo desde dentro de `apply`.
    // El de verdad no lo hace, pero un descuido así no puede congelar una clase.
    struct Reentrant {
        rec: Arc<Recorder>,
        core: Mutex<Option<Core>>,
    }
    impl BrowserHost for Reentrant {
        fn caps(&self) -> Option<BrowserCaps> {
            self.rec.caps()
        }
        fn preflight(&self, _: &str) -> crate::update::BoxFuture<'_, Result<(), BrowserFailure>> {
            Box::pin(async { Ok(()) })
        }
        fn apply(&self, want: &BrowserWant) {
            self.rec.apply(want);
            let core = self.core.lock().unwrap().clone();
            let (Some(core), Some(page)) = (core, want.page.as_ref()) else { return };
            core.on_browser_event(page.epoch, BrowserEvent::Status(BrowserStatus { title: "Cargando".into(), loading: true, ..Default::default() }));
            // Y, nada más proyectarse, la tecla B desde la página.
            if want.place == BrowserPlace::Projected && core.private_view().blank == false {
                core.on_browser_event(page.epoch, BrowserEvent::Key(BrowserKey::Blank));
            }
        }
        fn command(&self, cmd: BrowserCommand) {
            self.rec.command(cmd)
        }
    }

    let (done, result) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let outcome = runtime.block_on(async {
            let (_dir, core, rec) = setup();
            let host = Arc::new(Reentrant { rec: rec.clone(), core: Mutex::new(Some(core.clone())) });
            core.set_browser(host);
            start_web_class(&core).await;
            call(&core, "browser.open", json!({"place": "students"})).await;
            let v = state(&core).await;
            (rec.places(), v["blank"].clone(), v["browser"]["title"].clone())
        });
        let _ = done.send(outcome);
    });
    let (places, blank, title) = match result.recv_timeout(std::time::Duration::from_secs(30)) {
        Ok(outcome) => outcome,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!("el núcleo se quedó bloqueado"),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => panic!("la prueba falló dentro de su hilo"),
    };
    // Se proyectó, la «tecla B» la ocultó, y lo último pedido es lo que vale.
    assert_eq!(places, ["projected@Proyector+sonido", "hidden"]);
    assert_eq!(blank, true);
    assert_eq!(title, "Cargando");
}

// ---------------------------------------------------------------------------
// Videos de otras plataformas (Facebook, TikTok…) y «Cómo abrirlo»
// ---------------------------------------------------------------------------

const FB_URL: &str = "https://www.facebook.com/ansvcol/videos/1234567890123456?mibextid=SECRETO";
const FB_PLAYER: &str = "https://www.facebook.com/plugins/video.php?href=https%3A%2F%2Fwww.facebook.com%2Fwatch%2F%3Fv%3D1234567890123456&show_text=false";
const YT_URL: &str = "https://youtu.be/dQw4w9WgXcQ";

async fn add_link(core: &Core, title: &str, url: &str) -> String {
    call(core, "resources.addLink", json!({"title": title, "url": url})).await["id"].as_str().unwrap().to_string()
}

/// Crea una clase con esos materiales (uno por punto), la empieza con el proyector abierto
/// y deja el primer punto en pantalla.
async fn start_class_with(core: &Core, resources: &[&str]) -> Value {
    let class = call(core, "classes.create", json!({"title": "Videos", "templateId": "builtin:empty"})).await;
    for id in resources {
        call(core, "items.add", json!({"blockId": class["blocks"][0]["id"], "itemType": "resource", "refId": id})).await;
    }
    call(core, "projection.open", json!({})).await;
    call(core, "classroom.start", json!({"classId": class["id"]})).await;
    call(core, "classroom.show", json!({})).await;
    state(core).await
}

/// Aviso del anfitrión: la página tiene un video en ese segundo.
fn video_status(t: f64, paused: bool, ended: bool) -> BrowserEvent {
    BrowserEvent::Status(BrowserStatus { video: Some(BrowserVideo { t, d: Some(60.0), paused, muted: false, vol: 1.0, ended }), ..Default::default() })
}

fn video_commands(rec: &Recorder) -> Vec<BrowserCommand> {
    rec.commands.lock().unwrap().clone()
}

const PLAY: BrowserCommand = BrowserCommand::Video(VideoCommand::Play);
const PAUSE: BrowserCommand = BrowserCommand::Video(VideoCommand::Pause);

#[tokio::test]
async fn un_video_de_facebook_se_reproduce_en_el_proyector_con_un_clic() {
    let (_dir, core, rec) = setup_browser();
    let fb = add_link(&core, "Glorietas en Facebook", FB_URL).await;
    let page = add_link(&core, "Consulta del RUNT", PAGE_URL).await;
    let v = start_class_with(&core, &[&fb, &page]).await;

    // Al entrar al punto no se abre nada: la tarjeta, en espera, y Mi pantalla sabe qué es.
    assert_eq!(
        v["audience"]["stage"],
        json!({"type": "web_page", "title": "Glorietas en Facebook", "site": "www.facebook.com", "kind": "video", "state": "waiting"})
    );
    assert_eq!(
        v["session"]["currentLink"],
        json!({"target": "browser_video", "label": "Video de Facebook", "site": "www.facebook.com", "provider": null, "videoSite": "facebook", "variants": 2})
    );
    assert!(v["browser"].is_null());
    assert!(rec.places().is_empty() && rec.preflights.lock().unwrap().is_empty());

    // «Reproducir»: un solo clic lo abre en el proyector, en «solo el video», con sonido, y lo reproduce.
    call(&core, "classroom.video", json!({"action": "play"})).await;
    assert_eq!(rec.places(), ["projected@Proyector+sonido"]);
    let want = rec.last_want();
    assert!(want.cinema, "un video se abre en «solo el video»");
    assert_eq!(want.page.as_ref().unwrap().url, FB_PLAYER, "primero el reproductor del sitio, armado con el identificador");
    assert_eq!(rec.preflights.lock().unwrap().as_slice(), [FB_PLAYER]);
    assert_eq!(video_commands(&rec), [PLAY]);
    let v = state(&core).await;
    assert_eq!(v["browser"]["place"], "projected");
    assert_eq!(v["browser"]["shown"], true);
    assert_eq!(v["browser"]["kind"], "video");
    assert_eq!(v["browser"]["videoSite"], "facebook");
    assert_eq!(v["browser"]["cinema"], true);
    assert_eq!((v["browser"]["variants"].as_u64(), v["browser"]["variant"].as_u64()), (Some(2), Some(0)));
    assert_eq!(v["browser"]["noVideoYet"], false);
    assert_eq!(v["audience"]["stage"]["state"], "showing");
    assert_eq!(v["audience"]["stage"]["kind"], "video");

    // El video avanza: Mi pantalla ve el tiempo. Los demás botones van a la página.
    let epoch = rec.epoch();
    core.on_browser_event(epoch, video_status(3.0, false, false));
    assert_eq!(state(&core).await["browser"]["video"]["t"], 3.0);
    call(&core, "classroom.video", json!({"action": "toggle"})).await;
    call(&core, "classroom.video", json!({"action": "seek_by", "value": -10})).await;
    call(&core, "classroom.video", json!({"action": "seek", "value": 42})).await;
    call(&core, "classroom.video", json!({"action": "volume", "value": 0.5})).await;
    assert_eq!(
        video_commands(&rec)[1..],
        [
            PAUSE,
            BrowserCommand::Video(VideoCommand::SeekBy(-10.0)),
            BrowserCommand::Video(VideoCommand::Seek(42.0)),
            BrowserCommand::Video(VideoCommand::Volume(0.5)),
        ]
    );
    core.on_browser_event(epoch, video_status(42.0, true, false));
    call(&core, "classroom.video", json!({"action": "toggle"})).await;
    assert_eq!(video_commands(&rec).last(), Some(&PLAY), "en pausa, alterna a reproducir");
    assert_eq!(rec.places(), ["projected@Proyector+sonido"], "nada de esto movió la ventana");
    assert!(dispatch(&core, "classroom.video", json!({"action": "bailar"})).await.is_err());

    // Con la pantalla oculta (tecla B), «Reproducir» la vuelve a mostrar, como en cualquier video.
    call(&core, "classroom.blank", json!({"blank": true})).await;
    assert_eq!(rec.places().last().unwrap(), "hidden");
    call(&core, "classroom.video", json!({"action": "pause"})).await;
    assert_eq!(rec.places().last().unwrap(), "hidden", "pausar no la muestra");
    call(&core, "classroom.video", json!({"action": "play"})).await;
    assert_eq!(rec.places().last().unwrap(), "projected@Proyector+sonido");
    assert_eq!(state(&core).await["blank"], false);
    // Lo mismo durante una pausa con cuenta regresiva: se oculta, y «Reproducir» vuelve al video.
    call(&core, "classroom.countdown", json!({"minutes": 5})).await;
    assert_eq!(rec.places().last().unwrap(), "hidden");
    assert_eq!(state(&core).await["audience"]["stage"]["type"], "countdown");
    call(&core, "classroom.video", json!({"action": "play"})).await;
    assert_eq!(rec.places().last().unwrap(), "projected@Proyector+sonido");
    assert_eq!(state(&core).await["session"]["mode"], "item");
    assert_eq!(rec.preflights.lock().unwrap().len(), 1, "la página ya estaba abierta: no se comprueba ni se carga otra vez");
    assert_eq!(rec.epoch(), epoch);

    // Siguiente: el video se cierra y el punto siguiente es una página normal.
    call(&core, "classroom.next", json!({})).await;
    assert_eq!(rec.places().last().unwrap(), "ninguna");
    let v = state(&core).await;
    assert!(v["browser"].is_null());
    assert_eq!(v["session"]["currentLink"]["target"], "page");
    assert_eq!(v["session"]["currentLink"]["label"], "Página web");
    call(&core, "classroom.end", json!({})).await;

    // A la pantalla de alumnos nunca le llegó ninguna dirección: ni la que pegó el profesor ni la del reproductor.
    assert_audience_clean(&rec, true);
    for s in rec.audience.lock().unwrap().iter() {
        for forbidden in ["1234567890123456", "SECRETO", "mibextid", "plugins", "video.php", "facebook.com/", "ansvcol"] {
            assert!(!s.contains(forbidden), "«{forbidden}» llegó a la pantalla de alumnos: {s}");
        }
    }
    // Mi pantalla sí la vio.
    assert!(rec.private.lock().unwrap().iter().any(|s| s.contains(FB_PLAYER)));
}

#[tokio::test]
async fn si_el_video_no_arranca_se_avisa_y_se_prueba_de_otra_forma() {
    let (_dir, core, rec) = setup_browser();
    let fb = add_link(&core, "Glorietas en Facebook", FB_URL).await;
    let pasted = "https://www.facebook.com/ansvcol/videos/1234567890123456?mibextid=SECRETO";
    start_class_with(&core, &[&fb]).await;
    let no_video_yet = |rec: &Recorder| -> bool {
        let last: Value = serde_json::from_str(rec.private.lock().unwrap().last().unwrap()).unwrap();
        last["browser"]["noVideoYet"] == true
    };

    // «Reproducir» y la página no avisa nada (no hay video, pide iniciar sesión…).
    // La espera es de 8 segundos; en la prueba se acorta para no esperar.
    assert_eq!(core.video_start_ms(), 8_000);
    core.set_video_start_ms(300);
    call(&core, "classroom.video", json!({"action": "play"})).await;
    assert_eq!(state(&core).await["browser"]["noVideoYet"], false, "todavía es pronto");
    // Pasado el tiempo, Mi pantalla recibe el aviso sin que nadie pregunte.
    for _ in 0..100 {
        if no_video_yet(&rec) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(no_video_yet(&rec), "«El video no arrancó» debe aparecer solo");
    assert_eq!(rec.places(), ["projected@Proyector+sonido"], "el aviso no hace nada por su cuenta");
    // Un video que está en la página pero no avanza tampoco cuenta como arrancado.
    let epoch = rec.epoch();
    core.on_browser_event(epoch, video_status(0.0, true, false));
    assert_eq!(state(&core).await["browser"]["noVideoYet"], true);
    core.set_video_start_ms(8_000);
    assert_eq!(state(&core).await["browser"]["noVideoYet"], false, "con la espera normal todavía no habría aviso");
    core.set_video_start_ms(0);
    assert_eq!(state(&core).await["browser"]["noVideoYet"], true);
    core.set_video_start_ms(8_000);

    // «Probar de otra forma»: la misma ventana carga la dirección siguiente y vuelve a intentar reproducir.
    let v = call(&core, "resources.get", json!({"id": fb})).await;
    assert_eq!(v["linkOpts"], json!({"mode": "auto", "variant": 0}));
    call(&core, "browser.command", json!({"action": "variant"})).await;
    let page = rec.last_want().page.unwrap();
    assert_eq!((page.epoch, page.nav, page.url.as_str()), (epoch, 2, pasted), "la dirección tal como la pegó el profesor");
    assert_eq!(rec.preflights.lock().unwrap().as_slice(), [FB_PLAYER, pasted]);
    assert_eq!(video_commands(&rec), [PLAY, PLAY], "el profesor ya había pedido reproducir: la forma nueva arranca sola");
    let v = state(&core).await;
    assert_eq!((v["browser"]["variants"].as_u64(), v["browser"]["variant"].as_u64()), (Some(2), Some(1)));
    assert_eq!(v["browser"]["noVideoYet"], false, "la espera empieza de nuevo");
    assert_eq!(v["browser"]["place"], "projected");
    assert_eq!(v["browser"]["cinema"], true);

    // Todavía no se recuerda: hay que ver que el video se reproduce de verdad (su tiempo avanza).
    core.on_browser_event(epoch, video_status(1.0, false, false));
    assert_eq!(call(&core, "resources.get", json!({"id": fb})).await["linkOpts"]["variant"], 0);
    core.on_browser_event(epoch, video_status(2.2, false, false));
    assert_eq!(call(&core, "resources.get", json!({"id": fb})).await["linkOpts"], json!({"mode": "auto", "variant": 1}), "la forma que funcionó queda guardada en el enlace");
    let v = state(&core).await;
    assert_eq!(v["browser"]["noVideoYet"], false);
    assert_eq!(v["session"]["class"]["blocks"][0]["items"][0]["resource"]["linkOpts"]["variant"], 1, "también en la clase en curso");

    // Si se cierra y se vuelve a reproducir, empieza por la forma que funcionó.
    call(&core, "browser.close", json!({})).await;
    call(&core, "classroom.video", json!({"action": "play"})).await;
    assert_eq!(rec.last_want().page.unwrap().url, pasted);
    assert_eq!(state(&core).await["browser"]["variant"], 1);
    // Y en la clase siguiente también.
    call(&core, "classroom.end", json!({})).await;
    start_class_with(&core, &[&fb]).await;
    call(&core, "classroom.video", json!({"action": "play"})).await;
    assert_eq!(rec.last_want().page.unwrap().url, pasted);
    let epoch = rec.epoch();

    // «Probar de otra forma» otra vez: después de la última vuelve a la primera, y si esa
    // se reproduce, es la que se recuerda.
    call(&core, "browser.command", json!({"action": "variant"})).await;
    assert_eq!(rec.last_want().page.unwrap().url, FB_PLAYER);
    core.on_browser_event(epoch, video_status(4.0, false, false));
    core.on_browser_event(epoch, video_status(5.0, false, false));
    assert_eq!(call(&core, "resources.get", json!({"id": fb})).await["linkOpts"], json!({"mode": "auto", "variant": 0}));

    // Un aviso atrasado de la página anterior (un solo aviso con el video andando) no guarda nada.
    call(&core, "browser.command", json!({"action": "variant"})).await;
    core.on_browser_event(epoch, video_status(30.0, false, false));
    assert_eq!(call(&core, "resources.get", json!({"id": fb})).await["linkOpts"]["variant"], 0);
    // Sin Internet, «Probar de otra forma» avisa y deja la página como está.
    *rec.unreachable.lock().unwrap() = Some(BrowserFailure::Offline);
    let before = rec.last_want();
    let e = dispatch(&core, "browser.command", json!({"action": "variant"})).await.unwrap_err();
    assert_eq!(e.message, "No hay Internet. Esta página no se puede mostrar ahora.");
    assert_eq!(rec.last_want(), before);
    assert_audience_clean(&rec, true);
}

#[tokio::test]
async fn ver_solo_yo_un_video_no_lo_proyecta_y_sin_internet_no_se_abre() {
    let (_dir, core, rec) = setup_browser();
    let fb = add_link(&core, "Glorietas en Facebook", FB_URL).await;
    start_class_with(&core, &[&fb]).await;

    // Con el video cerrado, lo único que tiene sentido es «Reproducir».
    for (action, value) in [("pause", None), ("seek_by", Some(10.0)), ("seek", Some(5.0)), ("volume", Some(0.5))] {
        let e = dispatch(&core, "classroom.video", json!({"action": action, "value": value})).await.unwrap_err();
        assert_eq!(e.message, "El video todavía no está abierto. Pulse «Reproducir».", "{action}");
    }
    assert!(rec.places().is_empty() && video_commands(&rec).is_empty());

    // «Ver solo yo»: en la pantalla del profesor, sin sonido, en «solo el video».
    let sent_to_students = rec.audience.lock().unwrap().len();
    call(&core, "browser.open", json!({"place": "private"})).await;
    assert_eq!(rec.places(), ["private"]);
    assert!(rec.last_want().cinema && !rec.last_want().sound);
    // «Reproducir» mientras lo revisa solo él: se reproduce ahí mismo, no salta al proyector.
    call(&core, "classroom.video", json!({"action": "play"})).await;
    call(&core, "classroom.video", json!({"action": "toggle"})).await;
    assert_eq!(video_commands(&rec), [PLAY, PLAY], "sin aviso de la página, alternar es reproducir");
    assert_eq!(rec.places(), ["private"]);
    let v = state(&core).await;
    assert_eq!(v["browser"]["place"], "private");
    assert_eq!(v["audience"]["stage"]["state"], "waiting");
    assert_eq!(rec.audience.lock().unwrap().len(), sent_to_students, "la pantalla de alumnos no cambió");
    // «Mostrar a los alumnos»: la misma página pasa al proyector, con sonido.
    call(&core, "browser.place", json!({"place": "students"})).await;
    assert_eq!(rec.places(), ["private", "projected@Proyector+sonido"]);

    // Se cierra la pantalla de alumnos: el video deja de mostrarse. «Reproducir» en un
    // ensayo sin proyector lo deja en la pantalla del profesor, con sonido.
    call(&core, "projection.close", json!({})).await;
    assert_eq!(rec.places().last().unwrap(), "hidden");
    call(&core, "classroom.video", json!({"action": "play"})).await;
    assert_eq!(rec.places().last().unwrap(), "private+sonido");
    call(&core, "browser.close", json!({})).await;
    call(&core, "projection.open", json!({})).await;
    call(&core, "classroom.blank", json!({"blank": false})).await;

    // Sin Internet: «Reproducir» no abre nada ni manda nada a ninguna página; las dos pantallas lo dicen.
    *rec.unreachable.lock().unwrap() = Some(BrowserFailure::Offline);
    let asked = (rec.places().len(), video_commands(&rec).len());
    call(&core, "classroom.video", json!({"action": "play"})).await;
    assert_eq!((rec.places().len(), video_commands(&rec).len()), asked);
    let v = state(&core).await;
    assert_eq!(v["browser"]["error"], "offline");
    assert_eq!(v["browser"]["message"], "No hay Internet. Esta página no se puede mostrar ahora.");
    assert_eq!(v["browser"]["noVideoYet"], false);
    assert_eq!(v["audience"]["stage"], json!({"type": "web_page", "title": "Glorietas en Facebook", "site": "www.facebook.com", "kind": "video", "state": "offline"}));
    let e = dispatch(&core, "classroom.video", json!({"action": "pause"})).await.unwrap_err();
    assert!(e.message.contains("todavía no está abierto"), "{}", e.message);
    // Vuelve Internet: «Reproducir» otra vez lo abre y lo reproduce.
    *rec.unreachable.lock().unwrap() = None;
    call(&core, "classroom.video", json!({"action": "play"})).await;
    assert_eq!(rec.places().last().unwrap(), "projected@Proyector+sonido");
    assert_eq!(video_commands(&rec).len(), asked.1 + 1);
    assert!(state(&core).await["browser"]["error"].is_null());
    assert_audience_clean(&rec, true);
}

#[tokio::test]
async fn cuando_el_video_termina_no_empieza_nada_mas() {
    let (_dir, core, rec) = setup_browser();
    let fb = add_link(&core, "Glorietas en Facebook", FB_URL).await;
    let page = add_link(&core, "Consulta del RUNT", PAGE_URL).await;
    start_class_with(&core, &[&fb, &page]).await;
    call(&core, "classroom.video", json!({"action": "play"})).await;
    let epoch = rec.epoch();
    core.on_browser_event(epoch, video_status(58.0, false, false));
    core.on_browser_event(epoch, video_status(59.0, false, false));
    // El video llega al final.
    core.on_browser_event(epoch, video_status(60.0, true, true));
    let v = state(&core).await;
    assert_eq!(v["browser"]["video"]["ended"], true);
    assert_eq!(v["browser"]["noVideoYet"], false);
    assert_eq!(video_commands(&rec), [PLAY], "al terminar no hace falta mandar nada");
    assert_eq!(rec.places(), ["projected@Proyector+sonido"], "el último cuadro se queda en el proyector");
    // La página sigue sola con el video siguiente de la lista: se pausa, las veces que haga falta.
    core.on_browser_event(epoch, video_status(0.4, false, false));
    assert_eq!(video_commands(&rec), [PLAY, PAUSE]);
    core.on_browser_event(epoch, video_status(1.4, false, false));
    assert_eq!(video_commands(&rec), [PLAY, PAUSE, PAUSE]);
    // En pausa no hay nada que detener.
    core.on_browser_event(epoch, video_status(1.4, true, false));
    assert_eq!(video_commands(&rec).len(), 3);
    // Lo que arrancó solo tampoco cuenta como «el video funciona» ni quita ningún aviso.
    assert_eq!(state(&core).await["browser"]["noVideoYet"], false);
    // El profesor pulsa «Reproducir» otra vez: ahora sí puede sonar.
    call(&core, "classroom.video", json!({"action": "play"})).await;
    core.on_browser_event(epoch, video_status(2.0, false, false));
    core.on_browser_event(epoch, video_status(3.0, false, false));
    assert_eq!(video_commands(&rec), [PLAY, PAUSE, PAUSE, PLAY]);

    // En una página normal (sin «solo el video») no se retiene nada: es la página la que manda.
    call(&core, "classroom.next", json!({})).await;
    call(&core, "browser.open", json!({"place": "students"})).await;
    let epoch = rec.epoch();
    let before = video_commands(&rec).len();
    core.on_browser_event(epoch, video_status(60.0, true, true));
    core.on_browser_event(epoch, video_status(0.5, false, false));
    assert_eq!(video_commands(&rec).len(), before);
    // …salvo que el profesor ponga «solo el video» en esa página.
    call(&core, "browser.command", json!({"action": "cinema", "on": true})).await;
    core.on_browser_event(epoch, video_status(60.0, true, true));
    core.on_browser_event(epoch, video_status(0.5, false, false));
    assert_eq!(video_commands(&rec).last(), Some(&PAUSE));
    assert_audience_clean(&rec, true);
}

#[tokio::test]
async fn como_abrirlo_fuera_de_la_aplicacion_como_video_o_como_pagina() {
    let (dir, core, rec) = setup_browser();

    // Al agregar el enlace se puede decir cómo abrirlo. «Fuera de la aplicación» = como antes.
    let fb = call(&core, "resources.addLink", json!({"title": "Glorietas en Facebook", "url": FB_URL, "linkOpts": {"mode": "external"}})).await;
    assert_eq!(fb["linkOpts"], json!({"mode": "external", "variant": 0}));
    assert_eq!(fb["linkInfo"]["target"], "external");
    assert_eq!(fb["linkInfo"]["label"], "Video de Facebook", "sigue diciendo qué es");
    let fb = fb["id"].as_str().unwrap().to_string();
    let v = start_class_with(&core, &[&fb]).await;
    assert_eq!(v["audience"]["stage"], json!({"type": "link", "title": "Glorietas en Facebook"}), "la tarjeta de siempre, aunque haya navegador de la clase");
    assert_eq!(v["session"]["currentLink"]["target"], "external");
    let e = dispatch(&core, "classroom.video", json!({"action": "play"})).await.unwrap_err();
    assert_eq!(e.message, "El punto actual no es un video.");
    let e = dispatch(&core, "browser.open", json!({"place": "students"})).await.unwrap_err();
    assert_eq!(e.message, "El punto actual no es una página web.");
    assert!(rec.places().is_empty() && rec.preflights.lock().unwrap().is_empty(), "el navegador de la clase no se entera");
    call(&core, "classroom.end", json!({})).await;

    // «Como página web»: la página entera de Facebook, sin «solo el video».
    let r = call(&core, "resources.update", json!({"id": fb, "patch": {"linkOpts": {"mode": "page"}}})).await;
    assert_eq!(r["linkOpts"]["mode"], "page");
    assert_eq!((r["linkInfo"]["target"].as_str(), r["linkInfo"]["label"].as_str()), (Some("page"), Some("Página web")));
    let v = start_class_with(&core, &[&fb]).await;
    assert_eq!(v["audience"]["stage"]["type"], "web_page");
    assert_eq!(v["audience"]["stage"]["kind"], "page");
    assert_eq!(dispatch(&core, "classroom.video", json!({"action": "play"})).await.unwrap_err().message, "El punto actual no es un video.");
    call(&core, "browser.open", json!({"place": "students"})).await;
    assert!(!rec.last_want().cinema);
    assert_eq!(rec.last_want().page.unwrap().url, FB_URL, "la dirección que pegó el profesor, no el reproductor");
    assert_eq!(state(&core).await["browser"]["variants"], 1);
    // Si la página abierta tiene un video, los botones de video (y la barra espaciadora) lo manejan.
    core.on_browser_event(rec.epoch(), video_status(7.0, false, false));
    call(&core, "classroom.video", json!({"action": "toggle"})).await;
    assert_eq!(video_commands(&rec), [PAUSE]);
    call(&core, "classroom.end", json!({})).await;

    // «Como video» en una página cualquiera: «solo el video», un clic para reproducir.
    let page = add_link(&core, "Noticia con video", "https://noticias.ejemplo.org/glorietas?id=77").await;
    let r = call(&core, "resources.update", json!({"id": page, "patch": {"linkOpts": {"mode": "video"}}})).await;
    assert_eq!((r["linkInfo"]["target"].as_str(), r["linkInfo"]["label"].as_str()), (Some("browser_video"), Some("Video en línea")));
    let v = start_class_with(&core, &[&page, &fb]).await;
    assert_eq!(v["audience"]["stage"], json!({"type": "web_page", "title": "Noticia con video", "site": "noticias.ejemplo.org", "kind": "video", "state": "waiting"}));
    call(&core, "classroom.video", json!({"action": "play"})).await;
    let want = rec.last_want();
    assert!(want.cinema && want.sound);
    assert_eq!(want.place, BrowserPlace::Projected);
    assert_eq!(want.page.unwrap().url, "https://noticias.ejemplo.org/glorietas?id=77");
    let v = state(&core).await;
    assert_eq!(v["browser"]["kind"], "video");
    assert_eq!(v["browser"]["videoSite"], "other");
    assert_eq!(v["browser"]["variants"], 1);
    let e = dispatch(&core, "browser.command", json!({"action": "variant"})).await.unwrap_err();
    assert!(e.message.contains("una forma"), "{}", e.message);
    call(&core, "classroom.end", json!({})).await;

    // YouTube: automático sigue incrustado; «como video» y «como página» lo llevan al navegador de la clase.
    let yt = add_link(&core, "Video de YouTube", YT_URL).await;
    let v = start_class_with(&core, &[&yt]).await;
    assert_eq!(v["audience"]["stage"]["type"], "online_video");
    assert_eq!(v["session"]["currentLink"]["target"], "embed");
    let asked = rec.places().len();
    call(&core, "classroom.video", json!({"action": "play"})).await;
    assert_eq!(state(&core).await["audience"]["stage"]["playing"], true, "el reproductor incrustado de siempre");
    assert_eq!(rec.places().len(), asked, "sin tocar el navegador de la clase");
    call(&core, "classroom.end", json!({})).await;
    let r = call(&core, "resources.update", json!({"id": yt, "patch": {"linkOpts": {"mode": "video"}}})).await;
    assert_eq!((r["linkInfo"]["target"].as_str(), r["linkInfo"]["label"].as_str()), (Some("browser_video"), Some("Video de YouTube")));
    let v = start_class_with(&core, &[&yt]).await;
    assert_eq!(v["audience"]["stage"]["type"], "web_page");
    assert_eq!(v["audience"]["stage"]["kind"], "video");
    call(&core, "classroom.video", json!({"action": "play"})).await;
    assert_eq!(rec.last_want().page.unwrap().url, YT_URL);
    assert!(rec.last_want().cinema);
    call(&core, "classroom.end", json!({})).await;
    // «Fuera de la aplicación» también vale para YouTube: la tarjeta, sin reproductor.
    call(&core, "resources.update", json!({"id": yt, "patch": {"linkOpts": {"mode": "external"}}})).await;
    let v = start_class_with(&core, &[&yt]).await;
    assert_eq!(v["audience"]["stage"], json!({"type": "link", "title": "Video de YouTube"}));
    assert!(dispatch(&core, "classroom.video", json!({"action": "play"})).await.is_err());
    call(&core, "classroom.end", json!({})).await;

    // Lo que se guarda y lo que no.
    // Cambiar solo el nombre no toca «Cómo abrirlo» ni la forma recordada.
    call(&core, "resources.update", json!({"id": fb, "patch": {"linkOpts": {"mode": "auto", "variant": 1}}})).await;
    let r = call(&core, "resources.update", json!({"id": fb, "patch": {"title": "Glorietas", "linkOpts": {"mode": "auto"}}})).await;
    assert_eq!(r["linkOpts"], json!({"mode": "auto", "variant": 1}));
    let r = call(&core, "resources.update", json!({"id": fb, "patch": {"title": "Glorietas (video)"}})).await;
    assert_eq!(r["linkOpts"], json!({"mode": "auto", "variant": 1}));
    // Cambiar el modo o la dirección sí: la forma recordada era de lo de antes.
    let r = call(&core, "resources.update", json!({"id": fb, "patch": {"linkOpts": {"mode": "video"}}})).await;
    assert_eq!(r["linkOpts"], json!({"mode": "video", "variant": 0}));
    call(&core, "resources.update", json!({"id": fb, "patch": {"linkOpts": {"variant": 1}}})).await;
    let r = call(&core, "resources.update", json!({"id": fb, "patch": {"url": "https://www.facebook.com/reel/1195289147628387"}})).await;
    assert_eq!(r["linkOpts"], json!({"mode": "video", "variant": 0}));
    assert_eq!(r["linkInfo"]["variants"], 2);
    // Volver a «Automático» deja el enlace como recién agregado.
    let r = call(&core, "resources.update", json!({"id": fb, "patch": {"linkOpts": {"mode": "auto"}}})).await;
    assert_eq!(r["linkOpts"], json!({"mode": "auto", "variant": 0}));
    let stored: Option<String> = core.db().query_row("SELECT link_opts FROM resources WHERE id = ?1", [&fb], |r| r.get(0)).unwrap();
    assert_eq!(stored, None);
    // Un modo que no existe no cambia nada.
    let e = dispatch(&core, "resources.update", json!({"id": fb, "patch": {"title": "Otro", "linkOpts": {"mode": "magia"}}})).await.unwrap_err();
    assert_eq!(e.message, "Los datos enviados no son válidos.");
    assert_eq!(call(&core, "resources.get", json!({"id": fb})).await["title"], "Glorietas (video)");
    assert!(dispatch(&core, "resources.addLink", json!({"url": FB_URL, "linkOpts": {"mode": "magia"}})).await.is_err());
    // Solo los enlaces tienen «Cómo abrirlo».
    let p = dir.path().join("Lectura.pdf");
    std::fs::write(&p, "%PDF-1.4\n% lectura").unwrap();
    let pdf = call(&core, "resources.import", json!({"paths": [p.to_string_lossy()]})).await;
    assert!(pdf[0]["resource"]["linkOpts"].is_null() && pdf[0]["resource"]["linkInfo"].is_null());
    let e = dispatch(&core, "resources.update", json!({"id": pdf[0]["resource"]["id"], "patch": {"linkOpts": {"mode": "video"}}})).await.unwrap_err();
    assert_eq!(e.message, "Solo un enlace se puede abrir de varias formas.");
    // En la lista de materiales cada enlace dice qué es.
    let all = call(&core, "resources.list", json!({"kind": "link"})).await;
    let labels: Vec<(&str, &str)> = all.as_array().unwrap().iter().map(|r| (r["title"].as_str().unwrap(), r["linkInfo"]["label"].as_str().unwrap())).collect();
    assert!(labels.contains(&("Glorietas (video)", "Video de Facebook")), "{labels:?}");
    assert!(labels.contains(&("Noticia con video", "Video en línea")), "{labels:?}");
    assert!(labels.contains(&("Video de YouTube", "Video de YouTube")), "{labels:?}");
    assert_audience_clean(&rec, true);
}

#[tokio::test]
async fn cambiar_como_abrir_el_enlace_sin_salir_de_la_clase() {
    let (dir, core, rec) = setup_browser();
    let yt = add_link(&core, "Video de YouTube", YT_URL).await;
    let v = start_class_with(&core, &[&yt]).await;
    assert_eq!(v["audience"]["stage"]["type"], "online_video");
    call(&core, "classroom.video", json!({"action": "play"})).await;
    assert_eq!(state(&core).await["audience"]["stage"]["playing"], true);

    // El video no se deja incrustar: «Abrir como página» lo lleva al navegador de la clase, en «solo el video».
    call(&core, "classroom.linkMode", json!({"mode": "video"})).await;
    let v = state(&core).await;
    assert_eq!(v["audience"]["stage"], json!({"type": "web_page", "title": "Video de YouTube", "site": "youtu.be", "kind": "video", "state": "waiting"}));
    assert_eq!((v["session"]["currentLink"]["target"].as_str(), v["session"]["currentLink"]["label"].as_str()), (Some("browser_video"), Some("Video de YouTube")));
    assert_eq!(v["session"]["video"]["playing"], false, "el reproductor incrustado ya no cuenta");
    assert_eq!(v["session"]["class"]["blocks"][0]["items"][0]["resource"]["linkOpts"], json!({"mode": "video", "variant": 0}));
    assert_eq!(v["session"]["class"]["blocks"][0]["items"][0]["resource"]["linkInfo"]["target"], "browser_video");
    assert!(rec.places().is_empty(), "cambiar el modo no abre nada por sí solo");
    call(&core, "classroom.video", json!({"action": "play"})).await;
    assert_eq!(rec.places(), ["projected@Proyector+sonido"]);
    assert_eq!(rec.last_want().page.unwrap().url, YT_URL);
    assert!(rec.last_want().cinema);
    assert_eq!(video_commands(&rec), [PLAY]);
    // Queda guardado en el enlace para la próxima clase.
    assert_eq!(call(&core, "resources.get", json!({"id": yt})).await["linkOpts"]["mode"], "video");

    // Volver a «Automático»: lo abierto de la otra forma se cierra y vuelve el reproductor de siempre, en pausa.
    call(&core, "classroom.linkMode", json!({"mode": "auto"})).await;
    assert_eq!(rec.places().last().unwrap(), "ninguna");
    let v = state(&core).await;
    assert!(v["browser"].is_null());
    assert_eq!(v["audience"]["stage"]["type"], "online_video");
    assert_eq!(v["audience"]["stage"]["playing"], false);
    assert_eq!(call(&core, "resources.get", json!({"id": yt})).await["linkOpts"]["mode"], "auto");

    // Solo por esta clase (sin guardar): «fuera de la aplicación».
    call(&core, "classroom.linkMode", json!({"mode": "external", "remember": false})).await;
    let v = state(&core).await;
    assert_eq!(v["audience"]["stage"], json!({"type": "link", "title": "Video de YouTube"}));
    assert_eq!(v["session"]["currentLink"]["target"], "external");
    assert_eq!(call(&core, "resources.get", json!({"id": yt})).await["linkOpts"]["mode"], "auto", "el enlace guardado no cambió");
    assert!(dispatch(&core, "classroom.linkMode", json!({"mode": "magia"})).await.is_err());

    // El botón «Abrir como página» de Mi pantalla: una sola orden cambia el modo (solo por esta clase) y reproduce.
    let before = video_commands(&rec).len();
    call(&core, "classroom.linkMode", json!({"mode": "video", "remember": false, "play": true})).await;
    assert_eq!(rec.places().last().unwrap(), "projected@Proyector+sonido");
    assert_eq!(video_commands(&rec)[before..], [PLAY]);
    let v = state(&core).await;
    assert_eq!(v["audience"]["stage"]["state"], "showing");
    assert_eq!(v["browser"]["playAsked"], true);
    assert_eq!(call(&core, "resources.get", json!({"id": yt})).await["linkOpts"]["mode"], "auto", "el enlace guardado no cambió");
    // Con un modo que no es del navegador de la clase no hay nada que reproducir allí: lo dice y el modo queda cambiado.
    let e = dispatch(&core, "classroom.linkMode", json!({"mode": "external", "remember": false, "play": true})).await.unwrap_err();
    assert_eq!(e.message, "El punto actual no es un video.");
    assert_eq!(state(&core).await["session"]["currentLink"]["target"], "external");
    call(&core, "classroom.end", json!({})).await;

    // Solo vale para un enlace, y con una clase en curso.
    let e = dispatch(&core, "classroom.linkMode", json!({"mode": "video"})).await.unwrap_err();
    assert_eq!(e.message, "No hay ninguna clase en curso.");
    let (class_id, _) = build_class(&core, dir.path()).await;
    call(&core, "classroom.start", json!({"classId": class_id})).await;
    call(&core, "classroom.goto", json!({"index": 1})).await;
    let e = dispatch(&core, "classroom.linkMode", json!({"mode": "video"})).await.unwrap_err();
    assert_eq!(e.message, "El punto actual no es un enlace.");
    assert_eq!(crate::api::dispatch_audience(&core, "classroom.linkMode", json!({"mode": "video"})).unwrap_err().code, "forbidden");
    assert_audience_clean(&rec, true);
}

#[tokio::test]
async fn sin_navegador_de_la_clase_los_videos_de_otras_plataformas_quedan_como_siempre() {
    // El anfitrión de siempre (sin navegador) y el interruptor de Ajustes apagado se comportan igual.
    let (_d1, plain, rec1) = setup();
    let (_d2, off, rec2) = setup_browser();
    call(&off, "settings.update", json!({"patch": {"browserEnabled": false}})).await;
    for (core, rec) in [(&plain, &rec1), (&off, &rec2)] {
        let fb = add_link(core, "Glorietas en Facebook", FB_URL).await;
        let yt = add_link(core, "Video de YouTube", YT_URL).await;
        // «Como video» en YouTube no tiene efecto sin navegador de la clase: sigue incrustado.
        call(core, "resources.update", json!({"id": yt, "patch": {"linkOpts": {"mode": "video"}}})).await;
        let v = start_class_with(core, &[&fb, &yt]).await;
        assert!(v["browserCaps"].is_null());
        assert_eq!(v["audience"]["stage"], json!({"type": "link", "title": "Glorietas en Facebook"}), "como antes de esta versión");
        assert_eq!(v["session"]["currentLink"]["target"], "external");
        assert_eq!(v["session"]["currentLink"]["label"], "Video de Facebook");
        let e = dispatch(core, "classroom.video", json!({"action": "play"})).await.unwrap_err();
        assert_eq!(e.message, "El punto actual no es un video.");
        // La pista del diálogo dice la verdad: se abrirá fuera.
        let hint = call(core, "links.inspect", json!({"url": FB_URL})).await;
        assert_eq!((hint["target"].as_str(), hint["label"].as_str()), (Some("external"), Some("Video de Facebook")));
        call(core, "classroom.next", json!({})).await;
        let v = state(core).await;
        assert_eq!(v["audience"]["stage"]["type"], "online_video");
        assert_eq!(v["session"]["currentLink"]["target"], "embed");
        call(core, "classroom.video", json!({"action": "play"})).await;
        assert_eq!(state(core).await["audience"]["stage"]["playing"], true);
        call(core, "classroom.end", json!({})).await;
        assert!(rec.places().iter().all(|p| p == "ninguna"), "{:?}", rec.places());
        assert!(rec.preflights.lock().unwrap().is_empty() && rec.commands.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn la_pista_del_dialogo_de_enlaces() {
    let (_dir, core, _rec) = setup_browser();
    let hint = |v: &Value| (v["target"].as_str().unwrap().to_string(), v["label"].as_str().unwrap().to_string());
    for (url, target, label) in [
        (FB_URL, "browser_video", "Video de Facebook"),
        ("https://fb.watch/abC12dEfGh/", "browser_video", "Video de Facebook"),
        ("https://www.tiktok.com/@scout2015/video/6718335390845095173", "browser_video", "Video de TikTok"),
        ("https://www.instagram.com/reel/Chunk8-jurw/", "browser_video", "Video de Instagram"),
        ("https://drive.google.com/file/d/1RAGWRgzn85TXCaCk4gxnwF6TGUaZatzE/view", "browser_video", "Video de Google Drive"),
        ("https://x.com/ansvcol/status/1790000000000000000", "browser_video", "Video de X"),
        ("https://clips.twitch.tv/FaintLightGullWholeWheat", "browser_video", "Video de Twitch"),
        ("https://dai.ly/x94cnnk", "browser_video", "Video de Dailymotion"),
        (YT_URL, "embed", "Video de YouTube"),
        ("https://vimeo.com/76979871", "embed", "Video de Vimeo"),
        ("https://ejemplo.org/clase.mp4", "embed", "Video en línea"),
        ("https://www.runt.gov.co/consulta", "page", "Página web"),
        ("https://www.google.com/maps/place/Bogot%C3%A1", "page", "Página web"),
        ("  https://www.facebook.com/ansvcol  ", "page", "Página web"),
        ("http://localhost:3000/", "external", "Página web"),
    ] {
        let v = call(&core, "links.inspect", json!({"url": url})).await;
        assert_eq!(hint(&v), (target.to_string(), label.to_string()), "{url}");
    }
    // Con lo que el profesor elige en «Cómo abrirlo».
    let v = call(&core, "links.inspect", json!({"url": "https://www.runt.gov.co/consulta", "mode": "video"})).await;
    assert_eq!(hint(&v), ("browser_video".into(), "Video en línea".into()));
    let v = call(&core, "links.inspect", json!({"url": FB_URL, "mode": "external"})).await;
    assert_eq!(hint(&v), ("external".into(), "Video de Facebook".into()));
    let v = call(&core, "links.inspect", json!({"url": FB_URL})).await;
    assert_eq!(v, json!({"target": "browser_video", "label": "Video de Facebook", "site": "www.facebook.com", "provider": null, "videoSite": "facebook", "variants": 2}));
    // Mientras el profesor escribe, lo que todavía no es una dirección no tiene pista.
    for text in ["", "   ", "glorietas", "www.runt.gov.co", "https://", "https://www.runt.gov.co/con sulta", "javascript:alert(1)", "file:///C:/video.mp4"] {
        assert!(call(&core, "links.inspect", json!({"url": text})).await.is_null(), "{text}");
    }
    assert!(call(&core, "links.inspect", json!({"url": format!("https://ejemplo.org/{}", "a".repeat(2100))})).await.is_null());
    assert!(dispatch(&core, "links.inspect", json!({})).await.is_err());
    // No es un comando de la pantalla de alumnos.
    assert_eq!(crate::api::dispatch_audience(&core, "links.inspect", json!({"url": FB_URL})).unwrap_err().code, "forbidden");
}

#[tokio::test]
async fn los_botones_de_video_solo_valen_si_lo_que_hay_es_un_video() {
    let (dir, core, rec) = setup_browser();
    // Un PDF, una pregunta, una pausa: nada de eso es un video.
    let (class_id, _) = build_class(&core, dir.path()).await;
    call(&core, "projection.open", json!({})).await;
    call(&core, "classroom.start", json!({"classId": class_id})).await;
    call(&core, "classroom.show", json!({})).await;
    for index in 0..5 {
        call(&core, "classroom.goto", json!({"index": index})).await;
        let before = state(&core).await;
        let e = dispatch(&core, "classroom.video", json!({"action": "toggle"})).await.unwrap_err();
        assert_eq!(e.message, "El punto actual no es un video.", "punto {index}");
        let after = state(&core).await;
        assert_eq!(after["session"]["mode"], before["session"]["mode"], "no cambia nada (ni saca de una pausa)");
        assert_eq!(after["session"]["video"]["playing"], false);
        assert_eq!(after["audience"], before["audience"]);
    }
    // Navegación libre: solo se maneja el video de la página abierta, si lo tiene.
    call(&core, "classroom.goto", json!({"index": 1})).await;
    call(&core, "browser.adhoc", json!({})).await;
    let e = dispatch(&core, "classroom.video", json!({"action": "toggle"})).await.unwrap_err();
    assert_eq!(e.message, "Esta página no tiene un video que se pueda manejar desde aquí.");
    call(&core, "browser.go", json!({"text": "glorietas"})).await;
    assert!(dispatch(&core, "classroom.video", json!({"action": "toggle"})).await.is_err());
    core.on_browser_event(rec.epoch(), video_status(3.0, true, false));
    call(&core, "classroom.video", json!({"action": "toggle"})).await;
    assert_eq!(video_commands(&rec), [PLAY]);
    assert_eq!(state(&core).await["session"]["mode"], "browser", "manejar el video no saca de la navegación libre");
    assert_eq!(rec.places(), ["private"], "ni la muestra a los alumnos");
    // Sin clase no hay nada que reproducir.
    call(&core, "classroom.end", json!({})).await;
    let e = dispatch(&core, "classroom.video", json!({"action": "play"})).await.unwrap_err();
    assert_eq!(e.message, "No hay ninguna clase en curso.");
    assert_audience_clean(&rec, true);
}

#[tokio::test]
async fn un_enlace_corto_y_un_video_sin_nombre() {
    let (_dir, core, rec) = setup_browser();
    // Enlace corto de TikTok, agregado sin nombre: el material se llama como su dirección.
    let short = add_link(&core, "", "https://vm.tiktok.com/ZTR45GpSF/").await;
    let v = start_class_with(&core, &[&short]).await;
    assert_eq!(
        v["audience"]["stage"],
        json!({"type": "web_page", "title": "Video en línea", "site": "vm.tiktok.com", "kind": "video", "state": "waiting"}),
        "la dirección no se muestra ni como título"
    );
    assert_eq!(v["session"]["currentLink"]["label"], "Video de TikTok");
    assert_eq!(v["session"]["currentLink"]["variants"], 1);
    call(&core, "classroom.video", json!({"action": "play"})).await;
    assert_eq!(rec.last_want().page.unwrap().url, "https://vm.tiktok.com/ZTR45GpSF/", "el navegador sigue la redirección por sí mismo");
    assert_eq!(state(&core).await["browser"]["videoSite"], "tiktok");
    // La página llega a otra dirección (la del video de verdad): solo la ve el profesor.
    core.on_browser_event(
        rec.epoch(),
        BrowserEvent::Status(BrowserStatus { url: "https://www.tiktok.com/@scout2015/video/6718335390845095173".into(), title: "TITULO_DE_LA_PAGINA".into(), ..Default::default() }),
    );
    let v = state(&core).await;
    assert_eq!(v["browser"]["site"], "www.tiktok.com");
    assert_eq!(v["audience"]["stage"]["site"], "vm.tiktok.com", "la tarjeta dice el sitio del material");
    assert_audience_clean(&rec, true);
    assert!(rec.audience.lock().unwrap().iter().all(|s| !s.contains("ZTR45GpSF") && !s.contains("6718335390845095173")));
}

#[test]
fn los_avisos_del_navegador_se_leen_de_json() {
    // Las formas que usan el puente de pruebas (`/test/browser`) y cualquier anfitrión.
    let read = |v: Value| serde_json::from_value::<BrowserEvent>(v.clone()).unwrap_or_else(|e| panic!("{v}: {e}"));
    let full = read(json!({"type": "status", "value": {
        "url": "https://ejemplo.org/a", "title": "Página", "loading": false, "canBack": true, "canForward": false, "editing": true,
        "video": {"t": 12.5, "d": 90, "paused": true, "muted": true, "vol": 0.8, "ended": false}}}));
    assert_eq!(
        full,
        BrowserEvent::Status(BrowserStatus {
            url: "https://ejemplo.org/a".into(),
            title: "Página".into(),
            loading: false,
            can_back: true,
            can_forward: false,
            editing: true,
            video: Some(BrowserVideo { t: 12.5, d: Some(90.0), paused: true, muted: true, vol: 0.8, ended: false }),
        })
    );
    // Lo que no se envía: sin video; y de un video, andando y con todo el volumen.
    assert_eq!(read(json!({"type": "status", "value": {}})), BrowserEvent::Status(BrowserStatus::default()));
    assert_eq!(
        read(json!({"type": "status", "value": {"video": {"t": 3}}})),
        BrowserEvent::Status(BrowserStatus { video: Some(BrowserVideo { t: 3.0, d: None, paused: false, muted: false, vol: 1.0, ended: false }), ..Default::default() })
    );
    assert_eq!(read(json!({"type": "failed", "value": "offline"})), BrowserEvent::Failed(BrowserFailure::Offline));
    assert_eq!(read(json!({"type": "failed", "value": "not_found"})), BrowserEvent::Failed(BrowserFailure::NotFound));
    assert_eq!(read(json!({"type": "failed", "value": "certificate"})), BrowserEvent::Failed(BrowserFailure::Certificate));
    assert_eq!(read(json!({"type": "failed", "value": "crashed"})), BrowserEvent::Failed(BrowserFailure::Crashed));
    assert_eq!(read(json!({"type": "blocked", "value": "download"})), BrowserEvent::Blocked(BrowserBlocked::Download));
    assert_eq!(read(json!({"type": "blocked", "value": "address"})), BrowserEvent::Blocked(BrowserBlocked::Address));
    assert_eq!(read(json!({"type": "key", "value": "blank"})), BrowserEvent::Key(BrowserKey::Blank));
    assert_eq!(read(json!({"type": "key", "value": "next"})), BrowserEvent::Key(BrowserKey::Next));
    assert_eq!(read(json!({"type": "key", "value": "prev"})), BrowserEvent::Key(BrowserKey::Prev));
    assert_eq!(read(json!({"type": "preview"})), BrowserEvent::Preview);
    assert_eq!(read(json!({"type": "closed"})), BrowserEvent::Closed);
    for bad in [json!({"type": "failed", "value": "nada"}), json!({"type": "tecla", "value": "blank"}), json!({"value": "offline"}), json!("closed")] {
        assert!(serde_json::from_value::<BrowserEvent>(bad.clone()).is_err(), "{bad}");
    }
}

// ---------- Comprobación de conexión de verdad (contra este mismo equipo) ----------

/// Servidor mínimo: acepta conexiones y responde lo que se le diga (o nada).
async fn tiny_server(reply: Option<&'static [u8]>) -> (u16, Arc<Mutex<Vec<String>>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { break };
            let log = log.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 2048];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                log.lock().unwrap().push(String::from_utf8_lossy(&buf[..n]).lines().next().unwrap_or("").to_string());
                match reply {
                    Some(bytes) => {
                        let _ = socket.write_all(bytes).await;
                        let _ = socket.shutdown().await;
                    }
                    // Nunca responde.
                    None => tokio::time::sleep(std::time::Duration::from_secs(30)).await,
                }
            });
        }
    });
    (port, seen)
}

/// Un puerto de este equipo donde no escucha nadie.
async fn closed_port() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    listener.local_addr().unwrap().port()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn comprobacion_de_conexion_de_verdad() {
    use crate::browser::{http_preflight, preflight_with};
    use std::time::Duration;
    let never = || async { panic!("si se llega al sitio no hace falta preguntar si hay Internet") };
    let t = Duration::from_secs(4);

    // Cualquier respuesta del sitio cuenta: 200, 404, 500 o una redirección.
    for reply in [
        &b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"[..],
        &b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"[..],
        &b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"[..],
        &b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/otra\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"[..],
    ] {
        let (port, seen) = tiny_server(Some(reply)).await;
        let url = format!("http://127.0.0.1:{port}/consulta/placa?numero=ABC123#resultado");
        assert_eq!(preflight_with(&url, t, never).await, Ok(()), "{}", String::from_utf8_lossy(reply));
        // Solo se pregunta por el sitio: el resto de la dirección no se envía, ni se sigue la redirección.
        assert_eq!(seen.lock().unwrap().as_slice(), ["GET / HTTP/1.1"]);
    }
    // La función de verdad, la que usa la aplicación.
    let (port, _) = tiny_server(Some(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")).await;
    assert_eq!(http_preflight(format!("http://127.0.0.1:{port}/pagina")).await, Ok(()));

    // Se llega al sitio pero falla el cifrado (la comprobación no entiende lo que responde):
    // el sitio está ahí; lo que pase después lo decide el navegador de verdad.
    let (port, _) = tiny_server(Some(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n")).await;
    assert_eq!(preflight_with(&format!("https://127.0.0.1:{port}/"), t, never).await, Ok(()));

    // Puerto cerrado: no se llega. El mensaje depende de si hay Internet.
    let port = closed_port().await;
    let url = format!("http://127.0.0.1:{port}/pagina");
    assert_eq!(preflight_with(&url, t, || async { true }).await, Err(BrowserFailure::NotFound), "con Internet: «revise la dirección»");
    assert_eq!(preflight_with(&url, t, || async { false }).await, Err(BrowserFailure::Offline), "sin Internet");
    let real = http_preflight(url).await;
    assert!(matches!(real, Err(BrowserFailure::NotFound | BrowserFailure::Offline)), "{real:?}");

    // Un sitio que no responde a tiempo.
    let (port, _) = tiny_server(None).await;
    let started = std::time::Instant::now();
    let slow = preflight_with(&format!("http://127.0.0.1:{port}/"), Duration::from_millis(400), || async { false }).await;
    assert_eq!(slow, Err(BrowserFailure::Offline));
    assert!(started.elapsed() < Duration::from_secs(3), "no espera más de lo indicado");

    // Lo que no es una dirección web ni siquiera se intenta.
    for bad in ["no es una dirección", "file:///C:/x.txt", "javascript:alert(1)"] {
        assert_eq!(preflight_with(bad, t, never).await, Err(BrowserFailure::NotFound), "{bad}");
    }
}

/// Carpeta de carga inicial de prueba: un PDF (falso pero válido) y su descripción.
fn starter_dir(name: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Manual_de_prueba.pdf"), format!("%PDF-1.4\n% {name}\n")).unwrap();
    std::fs::write(
        dir.path().join(crate::starter::MANIFEST),
        json!({"manual": {"file": "Manual_de_prueba.pdf", "name": name, "issuer": "Entidad de prueba", "notes": "Copia sin cambios."}}).to_string(),
    )
    .unwrap();
    dir
}

fn guide_target(name: &str, resource_id: Option<&str>) -> Value {
    json!({"sourceId": null, "newSource": {"name": name, "issuer": "", "url": "", "consultedAt": "", "notes": "", "validationStatus": "pending", "kind": "guide", "resourceId": resource_id}})
}

fn one_section() -> Value {
    json!([{"number": "1.1", "title": "La vía", "text": "Texto de la sección.", "category": "1. Las normas", "modifications": "", "page": 3}])
}

#[tokio::test]
async fn la_carga_inicial_deja_el_manual_en_materiales_una_sola_vez() {
    let (_dir, core, _rec) = setup();
    let name = "Manual de prueba de la carga inicial";

    // La aplicación no trae manual: no hay nada que cargar y nada cambia.
    assert_eq!(call(&core, "starter.available", json!({})).await, Value::Null);
    assert_eq!(call(&core, "starter.manual", json!({})).await, Value::Null);
    assert_eq!(call(&core, "settings.get", json!({})).await["starterDone"], json!(false));

    // Con el manual: queda en Materiales con su nombre oficial y la interfaz recibe de quién es.
    let starter = starter_dir(name);
    core.set_starter_dir(Some(starter.path().to_path_buf()));
    assert_eq!(call(&core, "starter.available", json!({})).await, json!(name));
    let manual = call(&core, "starter.manual", json!({})).await;
    let id = manual["resourceId"].as_str().unwrap().to_string();
    assert_eq!(manual["name"], json!(name));
    assert_eq!(manual["issuer"], json!("Entidad de prueba"));
    assert_eq!(manual["notes"], json!("Copia sin cambios."));
    let listed = call(&core, "resources.list", json!({})).await;
    assert_eq!(listed.as_array().unwrap().len(), 1, "se ve en Materiales");
    assert_eq!(listed[0]["title"], json!(name));
    assert_eq!(listed[0]["kind"], json!("pdf"));

    // Si se cerró a medias, la siguiente vez sigue con el mismo PDF: no se duplica.
    assert_eq!(call(&core, "starter.manual", json!({})).await["resourceId"], json!(id));
    assert_eq!(call(&core, "resources.list", json!({})).await.as_array().unwrap().len(), 1);

    // La interfaz guarda las secciones. Desde ahí la carga inicial ya está hecha.
    call(&core, "legal.importArticles", json!({"target": guide_target(name, Some(&id)), "articles": one_section()})).await;
    assert_eq!(call(&core, "home.summary", json!({})).await["guideCount"], json!(1));
    assert_eq!(call(&core, "starter.manual", json!({})).await, Value::Null);
    assert_eq!(call(&core, "settings.get", json!({})).await["starterDone"], json!(true));

    // El profesor borra la guía: no vuelve sola…
    let source = call(&core, "legal.sources", json!({})).await[0]["id"].as_str().unwrap().to_string();
    call(&core, "legal.deleteSource", json!({"id": source})).await;
    assert_eq!(call(&core, "starter.manual", json!({})).await, Value::Null);
    // …pero la puede pedir en «Traer artículos».
    assert_eq!(call(&core, "starter.manual", json!({"force": true})).await["resourceId"], json!(id));

    // En la demostración no hay carga inicial.
    call(&core, "demo.start", json!({})).await;
    assert_eq!(call(&core, "starter.available", json!({})).await, Value::Null);
    assert_eq!(call(&core, "starter.manual", json!({"force": true})).await, Value::Null);
    call(&core, "demo.stop", json!({})).await;
}

#[tokio::test]
async fn la_carga_inicial_no_duplica_el_manual_que_el_profesor_ya_trajo() {
    let name = "Manual de prueba de la carga inicial";

    // Ya tiene una guía con ese nombre (otra edición, traída a mano): no se copia nada.
    let (_dir, core, _rec) = setup();
    let starter = starter_dir(name);
    core.set_starter_dir(Some(starter.path().to_path_buf()));
    call(&core, "legal.importArticles", json!({"target": guide_target("MANUAL DE PRUEBA de la carga inicial", None), "articles": one_section()})).await;
    assert_eq!(call(&core, "starter.manual", json!({})).await, Value::Null);
    assert_eq!(call(&core, "settings.get", json!({})).await["starterDone"], json!(true));
    assert_eq!(call(&core, "resources.list", json!({})).await.as_array().unwrap().len(), 0);
    assert_eq!(call(&core, "legal.sources", json!({})).await.as_array().unwrap().len(), 1);

    // Ya trajo ese mismo PDF y le puso otro nombre: se reconoce por el archivo.
    let (_dir, core, _rec) = setup();
    core.set_starter_dir(Some(starter.path().to_path_buf()));
    let pdf = starter.path().join("Manual_de_prueba.pdf").display().to_string();
    let imported = call(&core, "resources.import", json!({"paths": [pdf]})).await;
    let id = imported[0]["resource"]["id"].as_str().unwrap().to_string();
    call(&core, "legal.importArticles", json!({"target": guide_target("Mi manual", Some(&id)), "articles": one_section()})).await;
    assert_eq!(call(&core, "starter.manual", json!({})).await, Value::Null);
    assert_eq!(call(&core, "settings.get", json!({})).await["starterDone"], json!(true));
    let listed = call(&core, "resources.list", json!({})).await;
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_ne!(listed[0]["title"], json!(name), "no le cambia el nombre que ya tenía");
}

/// Secciones de un manual de prueba: dos de un tema, una de otro y un término del glosario.
fn dictionary_sections() -> Value {
    json!([
        {"number": "1.1", "title": "La vía", "text": "Texto de la vía.", "category": "1. Las normas", "modifications": "", "page": 3},
        {"number": "1.2", "title": "El carril", "text": "Texto del carril.", "category": "1. Las normas", "modifications": "", "page": 4},
        {"number": "2.1", "title": "La distancia", "text": "Texto de la distancia.", "category": "2. Conducir", "modifications": "", "page": 9},
        {"number": "", "title": "Acera", "text": "Parte de la vía para caminar.", "category": "Glosario", "modifications": "", "page": 12},
    ])
}

#[tokio::test]
async fn usar_un_tema_del_manual_lo_agrega_completo_y_dice_de_que_pagina_sale() {
    let (_dir, core, _rec) = setup();
    let report = call(&core, "legal.importArticles", json!({"target": guide_target("Manual de prueba", None), "articles": dictionary_sections()})).await;
    let source_id = report["sourceId"].as_str().unwrap().to_string();
    let articles = call(&core, "legal.articles", json!({"sourceId": source_id})).await;
    let topic: Vec<String> =
        articles.as_array().unwrap().iter().filter(|a| a["category"] == "1. Las normas").map(|a| a["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(topic.len(), 2);

    let class = call(&core, "classes.create", json!({"moduleId": null, "title": "Clase con el manual", "targetMinutes": 60, "templateId": "builtin:60"})).await;
    let block = class["blocks"][0]["id"].as_str().unwrap().to_string();

    // Todo el tema, de una vez y en el orden del manual. Cada elemento sabe su página.
    let class = call(&core, "items.addMany", json!({"blockId": block, "itemType": "article", "refIds": topic})).await;
    let items = class["blocks"][0]["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["article"]["number"], "1.1");
    assert_eq!(items[0]["article"]["page"], 3);
    assert_eq!(items[1]["article"]["number"], "1.2");
    assert_eq!(items[1]["article"]["page"], 4);

    // Si uno no existe no entra ninguno: la clase no queda a medias.
    let glossary = articles.as_array().unwrap().iter().find(|a| a["title"] == "Acera").unwrap()["id"].as_str().unwrap().to_string();
    let bad = dispatch(&core, "items.addMany", json!({"blockId": block, "itemType": "article", "refIds": [glossary, "no-existe"]})).await;
    assert!(bad.is_err());
    let class = call(&core, "classes.get", json!({"id": class["id"]})).await;
    assert_eq!(class["blocks"][0]["items"].as_array().unwrap().len(), 2, "no quedó nada a medias");

    // En clase, la pantalla de alumnos dice de qué manual y de qué página sale.
    call(&core, "classroom.start", json!({"classId": class["id"]})).await;
    call(&core, "classroom.next", json!({})).await;
    let stage = &call(&core, "classroom.state", json!({})).await["audience"]["stage"];
    assert_eq!(stage["type"], "article");
    assert_eq!(stage["sourceName"], "Manual de prueba");
    assert_eq!(stage["label"], "Sección 1.1");
    assert_eq!(stage["page"], 3);
}
