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

/// Anfitrión de prueba: guarda todo lo que se envía a cada ventana.
#[derive(Default)]
struct Recorder {
    audience: Mutex<Vec<String>>,
    private: Mutex<Vec<String>>,
    monitors: Mutex<Vec<MonitorInfo>>,
    open: Mutex<Option<String>>,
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
