//! Contenido de la demostración («Ver la demostración»).
//!
//! La demostración abre la aplicación con una base de datos y una biblioteca
//! aparte (`Core::demo_start`), llena con este contenido de ejemplo: dos clases
//! armadas, diapositivas con notas privadas, un PDF, imágenes, un video,
//! preguntas, un ejemplo de normativa y dos clases ya dictadas con resultados.
//! Al salir (`Core::demo_stop`) se borra todo y los datos del profesor quedan
//! como estaban: nunca se leen ni se modifican durante la demostración.
//!
//! El contenido es genérico (formas universales de las señales, el semáforo y
//! hábitos de conducción segura) y no reproduce normativa de ningún país. Los
//! archivos vienen dentro del programa (funciona sin Internet) y se generan con
//! `scripts/make-demo-assets.mjs`.

use rusqlite::{params, Connection};
use serde::Serialize;
use ts_rs::TS;

use crate::core::Core;
use crate::error::{AppError, AppResult};
use crate::models::*;
use crate::repo::classes::{self, BlockPatch, ClassPatch, NewClass, NewItem};
use crate::repo::legal::{self, ArticleInput, SourceInput};
use crate::repo::sessions::{self, ActivityRecord};
use crate::repo::{questions, resources};
use crate::slides::{self, Slide, SlideDeck, SlideLayout, SlideTheme};
use crate::util::{new_id, now_ms};

pub const MAIN_CLASS: &str = "Señales de tránsito";
pub const REVIEW_CLASS: &str = "Repaso: semáforo y conducción segura";
pub const DECK_TITLE: &str = "Señales de tránsito";
const SOURCE_NAME: &str = "Fuente de ejemplo (reemplácela por la oficial)";
const SOURCE_NOTE: &str = "Pregunta de la demostración. Revísela con la normativa vigente antes de usarla con sus alumnos.";

/// Archivos de la demostración: nombre del archivo, título en Materiales y contenido.
const FILES: [(&str, &str, &[u8]); 4] = [
    ("Señal de PARE.png", "Señal de PARE", include_bytes!("../demo/pare.png")),
    ("Señal de CEDA EL PASO.png", "Señal de CEDA EL PASO", include_bytes!("../demo/ceda.png")),
    ("Lectura señales y semáforo.pdf", "Lectura: señales y semáforo", include_bytes!("../demo/lectura.pdf")),
    ("Video detenerse en el PARE.webm", "Video: detenerse en el PARE", include_bytes!("../demo/video-pare.webm")),
];

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DemoStatus {
    /// La aplicación está mostrando la demostración (no los datos del profesor).
    pub active: bool,
}

/// Llena la base de la demostración (recién creada y vacía).
pub fn populate(core: &Core) -> AppResult<()> {
    let (signs, reviews) = {
        let db = core.db();
        (
            classes::create_module(&db, "Señales de tránsito", "Módulo de la demostración.")?.id,
            classes::create_module(&db, "Repasos", "Módulo de la demostración.")?.id,
        )
    };

    // Los archivos se agregan a Materiales igual que si el profesor los arrastrara.
    let work = std::path::absolute(core.paths().data_dir.join("temporal"))?;
    std::fs::create_dir_all(&work)?;
    let paths = FILES
        .iter()
        .map(|(name, _, bytes)| {
            let p = work.join(name);
            std::fs::write(&p, bytes)?;
            Ok(p.to_string_lossy().to_string())
        })
        .collect::<AppResult<Vec<String>>>();
    let results = paths.map(|p| crate::api::import_files(core, &p, Some(&signs)));
    let _ = std::fs::remove_dir_all(&work);
    let mut ids = vec![];
    for (r, (_, title, _)) in results?.into_iter().zip(FILES) {
        let res = r.resource.ok_or_else(|| {
            AppError::user(format!("No se pudo preparar la demostración: {}", r.error.unwrap_or_default()))
        })?;
        core.db().execute("UPDATE resources SET title = ?2 WHERE id = ?1", params![res.id, title])?;
        ids.push(res.id);
    }
    let [pare, ceda, lectura, video] = <[String; 4]>::try_from(ids).map_err(|_| AppError::user("Faltan archivos de la demostración."))?;

    let mut db = core.db();
    resources::set_meta(&db, &lectura, &resources::ResourceMeta { page_count: Some(3), duration_s: None, playable: None })?;
    resources::set_meta(&db, &video, &resources::ResourceMeta { page_count: None, duration_s: Some(12.0), playable: Some(true) })?;
    let deck = slides::insert(&db, DECK_TITLE, Some(&signs), &deck(&pare, &ceda))?.id;
    // Temas, para encontrar los materiales rápido.
    for (id, tags) in [
        (&pare, &["Señales"][..]),
        (&ceda, &["Señales"][..]),
        (&lectura, &["Señales", "Semáforo", "Lecturas"][..]),
        (&video, &["Señales", "Videos"][..]),
        (&deck, &["Señales", "Semáforo"][..]),
    ] {
        resources::set_tags(&mut db, id, &tags.iter().map(|t| t.to_string()).collect::<Vec<_>>())?;
    }
    let mut q = vec![];
    for input in demo_questions() {
        q.push(questions::create_question(&db, &input)?);
    }
    legal_example(&db)?;

    // Clase de repaso (90 min). Se crea primero para que «Señales de tránsito» quede como la próxima clase.
    let review = build_class(
        &mut db,
        &reviews,
        REVIEW_CLASS,
        90,
        "Clase de repaso para el final del módulo.",
        vec![
            (None, "", vec![(ItemType::Resource, deck.as_str(), Some((7, 7)))]),
            (None, "", vec![(ItemType::Resource, lectura.as_str(), Some((1, 3)))]),
            (None, "", vec![(ItemType::Resource, video.as_str(), None)]),
            (None, "La pausa muestra una cuenta regresiva en el proyector.", vec![]),
            (None, "", vec![(ItemType::Resource, deck.as_str(), Some((3, 6)))]),
            (None, "", [5, 2, 6, 7].iter().map(|&i| (ItemType::Question, q[i].id.as_str(), None)).collect()),
            (None, "", vec![(ItemType::Resource, deck.as_str(), Some((8, 8)))]),
        ],
    )?;
    let main = build_class(
        &mut db,
        &signs,
        MAIN_CLASS,
        60,
        "Clase de la demostración. Pulse «Iniciar clase» y pruebe: avanzar con las flechas, la tecla B para \
         ocultar el proyector y las preguntas con el celular.",
        vec![
            (
                Some("Bienvenida"),
                "Los alumnos todavía ven la pantalla de espera. Pulse «Mostrar» (o la flecha derecha) para empezar.",
                vec![(ItemType::Resource, deck.as_str(), Some((1, 2)))],
            ),
            (
                Some("Señales: forma y color"),
                "Diapositivas 3 a 7 y después el PDF de lectura (páginas 2 y 3). Debajo de cada diapositiva verá sus notas.",
                vec![(ItemType::Resource, deck.as_str(), Some((3, 7))), (ItemType::Resource, lectura.as_str(), Some((2, 3)))],
            ),
            (
                Some("Video: detenerse en el PARE"),
                "El video dura 12 segundos. Puede pausarlo y retrocederlo desde Mi pantalla.",
                vec![(ItemType::Resource, video.as_str(), None)],
            ),
            (
                Some("Preguntas con celular"),
                "En «Preguntas con celular» pulse «Activar»: el proyector muestra un QR y un código. Elija una pregunta y \
                 pulse «Enviar a los celulares». La respuesta correcta solo se ve cuando usted pulse «Revelar respuesta».",
                (0..5).map(|i| (ItemType::Question, q[i].id.as_str(), None)).collect(),
            ),
            (
                Some("Cierre"),
                "Al terminar, la clase queda en «Clases dictadas» con el porcentaje de aciertos.",
                vec![(ItemType::Resource, deck.as_str(), Some((8, 8)))],
            ),
        ],
    )?;

    // Dos clases ya dictadas, para ver «Clases dictadas» con resultados.
    let day = 24 * 3600 * 1000;
    past_session(&db, &main, MAIN_CLASS, "Grupo de la mañana", now_ms() - 6 * day, 12, &[
        (&q[0], &[10, 1, 1, 0]),
        (&q[1], &[8, 2, 1, 1]),
        (&q[2], &[4, 8]),
        (&q[3], &[7, 1, 3, 1]),
        (&q[4], &[6, 3, 2, 1]),
    ])?;
    past_session(&db, &review, REVIEW_CLASS, "Grupo de la tarde", now_ms() - 2 * day, 9, &[
        (&q[5], &[8, 1, 0, 0]),
        (&q[2], &[2, 7]),
        (&q[6], &[5, 2, 1, 1]),
        (&q[7], &[9, 0]),
    ])?;
    // La clase principal queda como «Continuar» en Inicio.
    db.execute("UPDATE classes SET updated_at = ?2 WHERE id = ?1", params![main, now_ms() + 1])?;
    Ok(())
}

type Plan<'a> = Vec<(Option<&'a str>, &'a str, Vec<(ItemType, &'a str, Option<(i32, i32)>)>)>;

/// Crea una clase desde la plantilla de 60 o 90 minutos y llena sus partes en orden.
fn build_class(conn: &mut Connection, module: &str, title: &str, minutes: i32, notes: &str, plan: Plan) -> AppResult<String> {
    let class = classes::create_class(
        conn,
        &NewClass {
            module_id: Some(module.into()),
            title: title.into(),
            target_minutes: Some(minutes),
            template_id: Some(format!("builtin:{minutes}")),
        },
    )?;
    classes::update_class(conn, &class.id, &ClassPatch { notes: Some(notes.into()), ..Default::default() })?;
    if class.blocks.len() != plan.len() {
        return Err(AppError::user("Las plantillas cambiaron; no se pudo armar la demostración."));
    }
    for (block, (block_title, block_notes, items)) in class.blocks.iter().zip(plan) {
        classes::update_block(
            conn,
            &block.id,
            &BlockPatch {
                title: block_title.map(String::from),
                notes: (!block_notes.is_empty()).then(|| block_notes.to_string()),
                kind: None,
                planned_minutes: None,
            },
        )?;
        for (item_type, ref_id, pages) in items {
            let detail = classes::add_item(
                conn,
                &NewItem { block_id: block.id.clone(), item_type, ref_id: ref_id.to_string(), position: None },
            )?;
            if let Some((from, to)) = pages {
                let item = detail
                    .blocks
                    .iter()
                    .find(|b| b.id == block.id)
                    .and_then(|b| b.items.last())
                    .ok_or(AppError::NotFound("la parte"))?;
                classes::set_item_pages(conn, &item.id, Some(from), Some(to))?;
            }
        }
    }
    Ok(class.id)
}

/// Guarda una clase dictada en el pasado, con los totales de cada pregunta.
fn past_session(
    conn: &Connection,
    class_id: &str,
    title: &str,
    group: &str,
    started_at: i64,
    participants: u32,
    activities: &[(&Question, &[u32])],
) -> AppResult<()> {
    let id = sessions::create_session(conn, class_id, title, group)?;
    let minute = 60 * 1000;
    conn.execute(
        "UPDATE class_sessions SET started_at = ?2, ended_at = ?3 WHERE id = ?1",
        params![id, started_at, started_at + 58 * minute],
    )?;
    for (i, (q, counts)) in activities.iter().enumerate() {
        let options: Vec<String> = q.options.iter().map(|o| o.text.clone()).collect();
        let correct = if q.kind == QuestionKind::Poll { None } else { q.options.iter().position(|o| o.is_correct) };
        let activity = new_id();
        sessions::insert_activity(
            conn,
            &ActivityRecord {
                id: &activity,
                session_id: Some(&id),
                question_id: Some(&q.id),
                question_text: &q.text,
                options: &options,
                correct_index: correct,
                launched_at: started_at + (40 + 3 * i as i64) * minute,
            },
        )?;
        sessions::update_activity_result(conn, &activity, counts, participants, true)?;
    }
    Ok(())
}

/// Un ejemplo en Normativa para que se vea cómo funciona «Pendiente de validación».
/// No es un artículo real: el texto lo dice explícitamente.
fn legal_example(conn: &Connection) -> AppResult<()> {
    let source = legal::create_source(
        conn,
        &SourceInput {
            name: SOURCE_NAME.into(),
            issuer: String::new(),
            url: String::new(),
            consulted_at: String::new(),
            notes: "Ejemplo de la demostración para conocer la sección Normativa.".into(),
            validation_status: Some(ValidationStatus::Pending),
            kind: None,
            resource_id: None,
        },
    )?;
    legal::create_article(
        conn,
        &ArticleInput {
            source_id: source.id,
            number: "Ejemplo".into(),
            title: "Así se ve un artículo pendiente de validación".into(),
            text: "Aquí va el texto exacto del artículo, copiado de la ley o el reglamento oficial de su país. \
                   Mientras usted no lo compare con la fuente oficial, Aula Digital lo marca como «Pendiente de validación». \
                   Los numerales se ven como bloques:\n\
                   1. Primer numeral de ejemplo.\n\
                   2. Segundo numeral de ejemplo.\n\
                   PARÁGRAFO. Así se ve un parágrafo de ejemplo."
                .into(),
            category: "Ejemplo".into(),
            modifications: "Ejemplo de nota: aquí se ve cómo se actualizó el artículo (por qué ley y en qué año), tal como lo dice el texto oficial".into(),
            validation_status: Some(ValidationStatus::Pending),
        },
    )?;
    Ok(())
}

fn slide(layout: SlideLayout, title: &str, body: &str, notes: &str) -> Slide {
    let mut s = slides::new_slide(layout, title);
    s.body = body.into();
    s.notes = notes.into();
    s
}

fn deck(pare: &str, ceda: &str) -> SlideDeck {
    use SlideLayout::*;
    let mut img_pare = slide(
        ImageText,
        "PARE",
        "Forma octagonal y color rojo\nDetenerse por completo antes de la línea\nContinuar solo si es seguro",
        "Detenerse «por completo» significa que el vehículo queda quieto, aunque no venga nadie.",
    );
    img_pare.image_id = Some(pare.into());
    let mut img_ceda = slide(
        ImageText,
        "CEDA EL PASO",
        "Triángulo con un vértice hacia abajo\nReducir la velocidad\nDetenerse si viene alguien",
        "Compare con la diapositiva anterior: aquí no siempre hay que detenerse.",
    );
    img_ceda.image_id = Some(ceda.into());
    let mut compare = slide(Compare, "PARE o CEDA EL PASO", "", "Pida a dos alumnos que expliquen la diferencia con sus palabras.");
    compare.left_title = "PARE".into();
    compare.left = "Detenerse siempre\nOctágono rojo".into();
    compare.right_title = "CEDA EL PASO".into();
    compare.right = "Detenerse si viene alguien\nTriángulo invertido".into();
    SlideDeck {
        theme: SlideTheme::Blue,
        slides: vec![
            slide(
                Title,
                "Señales de tránsito",
                "Clase de demostración · Aula Digital",
                "Esta es una nota privada: solo usted la ve en Mi pantalla. Los alumnos nunca la ven en el proyector.",
            ),
            slide(
                Bullets,
                "Hoy vamos a ver",
                "Qué nos dicen la forma y el color de una señal\nLa señal de PARE y la de CEDA EL PASO\nEl semáforo\nPreguntas con el celular",
                "Pruebe la tecla B: deja el proyector en negro al instante. Púlsela otra vez para volver.",
            ),
            slide(
                BigText,
                "La forma de una señal también comunica",
                "Se reconoce de lejos, incluso antes de leerla",
                "Pregunte: ¿qué señales ven todos los días camino a clase?",
            ),
            img_pare,
            img_ceda,
            compare,
            slide(
                Bullets,
                "El semáforo",
                "Rojo: detenerse antes de la línea\nAmarillo: prepararse para detenerse\nVerde: avanzar si la vía está libre",
                "El PDF de lectura que viene a continuación repasa lo mismo.",
            ),
            slide(BigText, "Ante la duda, ceda el paso", "Gracias por su atención", "Fin de la clase."),
        ],
    }
}

fn question(kind: QuestionKind, category: &str, text: &str, explanation: &str, options: &[(&str, bool)]) -> QuestionInput {
    QuestionInput {
        kind,
        text: text.into(),
        explanation: explanation.into(),
        category: category.into(),
        difficulty: String::new(),
        source_note: SOURCE_NOTE.into(),
        status: Some(QuestionStatus::Approved),
        origin: Some("ejemplo".into()),
        options: options.iter().map(|(t, c)| OptionInput { text: (*t).into(), is_correct: *c }).collect(),
        article_ids: vec![],
    }
}

pub fn demo_questions() -> Vec<QuestionInput> {
    use QuestionKind::*;
    vec![
        question(
            Single,
            "Señales",
            "¿Qué forma tiene la señal de PARE?",
            "Es un octágono rojo: su forma única permite reconocerla aunque no se alcance a leer.",
            &[("Octágono", true), ("Triángulo", false), ("Círculo", false), ("Rombo", false)],
        ),
        question(
            Single,
            "Señales",
            "¿Qué debe hacer ante una señal de PARE?",
            "PARE obliga a detenerse por completo, aunque no venga nadie, y a continuar solo cuando sea seguro.",
            &[
                ("Detenerse por completo y continuar solo si es seguro", true),
                ("Reducir la velocidad sin detenerse", false),
                ("Tocar la bocina y seguir", false),
                ("Detenerse solo si viene otro vehículo", false),
            ],
        ),
        question(
            TrueFalse,
            "Semáforo",
            "La luz amarilla del semáforo indica que hay que acelerar para pasar antes del rojo.",
            "Falso. La luz amarilla anuncia el cambio a rojo: hay que prepararse para detenerse si se puede hacer con seguridad.",
            &[("Verdadero", false), ("Falso", true)],
        ),
        question(
            Single,
            "Señales",
            "¿Qué forma tiene la señal de CEDA EL PASO?",
            "Es un triángulo con un vértice hacia abajo. Obliga a ceder el paso y a detenerse si viene alguien.",
            &[("Triángulo con un vértice hacia abajo", true), ("Octágono", false), ("Círculo", false), ("Cuadrado", false)],
        ),
        question(
            Poll,
            "Encuestas",
            "¿Qué tema le gustaría repasar en la próxima clase?",
            "Encuesta: no hay respuesta correcta.",
            &[("Señales", false), ("Semáforo", false), ("Prioridad de paso", false), ("Velocidades", false)],
        ),
        question(
            Single,
            "Semáforo",
            "¿Qué indica la luz roja del semáforo?",
            "La luz roja obliga a detenerse antes de la línea y esperar la luz verde.",
            &[("Detenerse antes de la línea", true), ("Avanzar con precaución", false), ("Acelerar para cruzar", false), ("Tocar la bocina", false)],
        ),
        question(
            Single,
            "Conducción segura",
            "Antes de cambiar de carril, ¿qué conviene hacer primero?",
            "Así se comprueba que el carril está libre y los demás saben lo que usted va a hacer.",
            &[
                ("Mirar los espejos y el punto ciego, y avisar con la direccional", true),
                ("Cambiar rápido para no molestar", false),
                ("Frenar de golpe", false),
                ("Tocar la bocina", false),
            ],
        ),
        question(
            TrueFalse,
            "Conducción segura",
            "Conviene usar el cinturón de seguridad también en trayectos cortos.",
            "Verdadero. Muchos choques ocurren cerca de casa y a baja velocidad: el cinturón protege en cualquier trayecto.",
            &[("Verdadero", true), ("Falso", false)],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_files_are_valid() {
        assert!(FILES[0].2.starts_with(&[0x89, b'P', b'N', b'G']));
        assert!(FILES[1].2.starts_with(&[0x89, b'P', b'N', b'G']));
        assert!(FILES[2].2.starts_with(b"%PDF"));
        assert!(FILES[3].2.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]), "WebM");
        let total: usize = FILES.iter().map(|f| f.2.len()).sum();
        assert!(total < 600 * 1024, "la demostración debe ser liviana: {total} bytes");
    }

    #[test]
    fn demo_questions_are_valid() {
        let conn = crate::db::open_in_memory().unwrap();
        for input in demo_questions() {
            questions::create_question(&conn, &input).unwrap();
        }
    }
}
