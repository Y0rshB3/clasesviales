//! Clase de ejemplo («Probar con una clase de ejemplo»).
//!
//! Con un botón, el profesor ve la aplicación funcionando con una clase completa
//! de 60 minutos: diapositivas propias con notas privadas, un PDF de lectura,
//! imágenes, un video y preguntas para responder con el celular.
//!
//! El contenido es genérico (formas universales de las señales y el semáforo),
//! está marcado como ejemplo y no reproduce normativa de ningún país. Los archivos
//! vienen dentro del programa (funciona sin Internet) y se generan con
//! `scripts/make-demo-assets.mjs`.

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use ts_rs::TS;

use crate::core::Core;
use crate::error::{AppError, AppResult};
use crate::models::*;
use crate::repo::classes::{self, BlockPatch, ClassPatch, NewClass, NewItem};
use crate::repo::legal::{self, ArticleInput, SourceInput};
use crate::repo::{questions, resources};
use crate::slides::{self, Slide, SlideDeck, SlideLayout, SlideTheme};
use crate::util::new_id;

pub const MODULE_NAME: &str = "Ejemplo";
pub const CLASS_TITLE: &str = "Clase de ejemplo: Señales de tránsito";
pub const DECK_TITLE: &str = "Señales de tránsito (ejemplo)";
/// Origen de las preguntas de ejemplo (para no duplicarlas).
pub const ORIGIN: &str = "ejemplo";
const SOURCE_NAME: &str = "Fuente de ejemplo (reemplácela por la oficial)";
const SOURCE_NOTE: &str = "Pregunta de ejemplo. Revísela con la normativa vigente antes de usarla con sus alumnos.";

/// Archivos de la clase de ejemplo: nombre del archivo, título en Materiales y contenido.
const FILES: [(&str, &str, &[u8]); 4] = [
    ("Señal de PARE.png", "Señal de PARE", include_bytes!("../demo/pare.png")),
    ("Señal de CEDA EL PASO.png", "Señal de CEDA EL PASO", include_bytes!("../demo/ceda.png")),
    ("Lectura señales y semáforo.pdf", "Lectura: señales y semáforo", include_bytes!("../demo/lectura.pdf")),
    ("Video detenerse en el PARE.webm", "Video: detenerse en el PARE", include_bytes!("../demo/video-pare.webm")),
];

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DemoResult {
    pub class_id: String,
    /// `false`: la clase de ejemplo ya existía y no se creó otra.
    pub created: bool,
}

/// Crea la clase de ejemplo. Si ya existe, devuelve la que hay (no duplica).
pub fn load(core: &Core) -> AppResult<DemoResult> {
    if let Some(class_id) = existing_class(&core.db())? {
        return Ok(DemoResult { class_id, created: false });
    }
    let module_id = {
        let db = core.db();
        match find_module(&db)? {
            Some(id) => id,
            None => {
                classes::create_module(
                    &db,
                    MODULE_NAME,
                    "Contenido de demostración para conocer la aplicación. Puede borrarlo cuando quiera.",
                )?
                .id
            }
        }
    };

    // Los archivos se agregan a Materiales igual que si el profesor los arrastrara
    // (si ya estaban, se reutilizan).
    let work = std::path::absolute(core.paths.data_dir.join("temporal").join(new_id()))?;
    std::fs::create_dir_all(&work)?;
    let paths = FILES
        .iter()
        .map(|(name, _, bytes)| {
            let p = work.join(name);
            std::fs::write(&p, bytes)?;
            Ok(p.to_string_lossy().to_string())
        })
        .collect::<AppResult<Vec<String>>>();
    let results = paths.map(|p| crate::api::import_files(core, &p, Some(&module_id)));
    let _ = std::fs::remove_dir_all(&work);
    let mut ids = vec![];
    for (r, (_, title, _)) in results?.into_iter().zip(FILES) {
        match r.resource {
            Some(res) => {
                // Título legible solo si se acaba de agregar (si ya estaba, se respeta el del profesor).
                if !r.already_existed {
                    core.db().execute("UPDATE resources SET title = ?2 WHERE id = ?1", params![res.id, title])?;
                }
                ids.push(res.id)
            }
            None => {
                return Err(AppError::user(format!(
                    "No se pudo preparar la clase de ejemplo: {}",
                    r.error.unwrap_or_default()
                )))
            }
        }
    }
    let [pare, ceda, lectura, video] = <[String; 4]>::try_from(ids).map_err(|_| AppError::user("Faltan archivos del ejemplo."))?;

    let mut db = core.db();
    resources::set_meta(&db, &lectura, &resources::ResourceMeta { page_count: Some(3), duration_s: None, playable: None })?;
    resources::set_meta(&db, &video, &resources::ResourceMeta { page_count: None, duration_s: Some(12.0), playable: None })?;

    let deck_id = match find_resource(&db, "slides", DECK_TITLE)? {
        Some(id) => id,
        None => slides::insert(&db, DECK_TITLE, Some(&module_id), &deck(&pare, &ceda))?.id,
    };
    let mut question_ids = vec![];
    for q in demo_questions() {
        let id = match find_question(&db, &q.text)? {
            Some(id) => id,
            None => questions::create_question(&db, &q)?.id,
        };
        question_ids.push(id);
    }
    ensure_legal_example(&db)?;

    let class = classes::create_class(
        &mut db,
        &NewClass {
            module_id: Some(module_id),
            title: CLASS_TITLE.into(),
            target_minutes: Some(60),
            template_id: Some("builtin:60".into()),
        },
    )?;
    classes::update_class(
        &db,
        &class.id,
        &ClassPatch {
            notes: Some(
                "Clase de ejemplo para conocer Aula Digital. Pulse «Iniciar clase» y pruebe: avanzar con las flechas, \
                 la tecla B para ocultar el proyector y las preguntas con el celular. Puede editarla o borrarla cuando quiera."
                    .into(),
            ),
            ..Default::default()
        },
    )?;
    let blocks: Vec<String> = class.blocks.iter().map(|b| b.id.clone()).collect();
    if blocks.len() != 5 {
        return Err(AppError::user("La plantilla de 60 minutos cambió; no se pudo armar el ejemplo."));
    }
    let plan: [(&str, &str, Vec<(ItemType, &str, Option<(i32, i32)>)>); 5] = [
        (
            "Bienvenida",
            "Los alumnos todavía ven la pantalla de espera. Pulse «Mostrar» (o la flecha derecha) para empezar.",
            vec![(ItemType::Resource, deck_id.as_str(), Some((1, 2)))],
        ),
        (
            "Señales: forma y color",
            "Diapositivas 3 a 7 y después el PDF de lectura (páginas 2 y 3). Debajo de cada diapositiva verá sus notas.",
            vec![(ItemType::Resource, deck_id.as_str(), Some((3, 7))), (ItemType::Resource, lectura.as_str(), Some((2, 3)))],
        ),
        (
            "Video: detenerse en el PARE",
            "El video dura 12 segundos. Puede pausarlo y retrocederlo desde Mi pantalla.",
            vec![(ItemType::Resource, video.as_str(), None)],
        ),
        (
            "Preguntas con celular",
            "En «Preguntas con celular» pulse «Activar»: el proyector muestra un QR y un código. Elija una pregunta y pulse «Enviar a los celulares». La respuesta correcta solo se ve cuando usted pulse «Revelar respuesta».",
            question_ids.iter().map(|q| (ItemType::Question, q.as_str(), None)).collect(),
        ),
        ("Cierre", "Al terminar, la clase queda en «Clases dictadas» con el porcentaje de aciertos.", vec![(ItemType::Resource, deck_id.as_str(), Some((8, 8)))]),
    ];
    for (block_id, (title, notes, items)) in blocks.iter().zip(plan) {
        classes::update_block(
            &db,
            block_id,
            &BlockPatch { title: Some(title.into()), notes: Some(notes.into()), kind: None, planned_minutes: None },
        )?;
        for (item_type, ref_id, pages) in items {
            let detail = classes::add_item(
                &db,
                &NewItem { block_id: block_id.clone(), item_type, ref_id: ref_id.to_string(), position: None },
            )?;
            if let Some((from, to)) = pages {
                let item = detail
                    .blocks
                    .iter()
                    .find(|b| &b.id == block_id)
                    .and_then(|b| b.items.last())
                    .ok_or(AppError::NotFound("la parte"))?;
                classes::set_item_pages(&db, &item.id, Some(from), Some(to))?;
            }
        }
    }
    Ok(DemoResult { class_id: class.id, created: true })
}

fn existing_class(conn: &Connection) -> AppResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT id FROM classes WHERE title = ?1 AND deleted_at IS NULL AND is_template = 0 ORDER BY created_at LIMIT 1",
            [CLASS_TITLE],
            |r| r.get(0),
        )
        .optional()?)
}

fn find_module(conn: &Connection) -> AppResult<Option<String>> {
    Ok(conn
        .query_row("SELECT id FROM modules WHERE name = ?1 AND deleted_at IS NULL LIMIT 1", [MODULE_NAME], |r| r.get(0))
        .optional()?)
}

fn find_resource(conn: &Connection, kind: &str, title: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT id FROM resources WHERE kind = ?1 AND title = ?2 AND deleted_at IS NULL LIMIT 1",
            params![kind, title],
            |r| r.get(0),
        )
        .optional()?)
}

fn find_question(conn: &Connection, text: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT id FROM questions WHERE text = ?1 AND origin = ?2 AND deleted_at IS NULL LIMIT 1",
            params![text, ORIGIN],
            |r| r.get(0),
        )
        .optional()?)
}

/// Un ejemplo en Normativa para que se vea cómo funciona «Pendiente de validación».
/// No es un artículo real: el texto lo dice explícitamente.
fn ensure_legal_example(conn: &Connection) -> AppResult<()> {
    let exists: Option<String> = conn
        .query_row("SELECT id FROM legal_sources WHERE name = ?1 AND deleted_at IS NULL LIMIT 1", [SOURCE_NAME], |r| r.get(0))
        .optional()?;
    if exists.is_some() {
        return Ok(());
    }
    let source = legal::create_source(
        conn,
        &SourceInput {
            name: SOURCE_NAME.into(),
            issuer: String::new(),
            url: String::new(),
            consulted_at: String::new(),
            notes: "Ejemplo para conocer la sección Normativa. Bórrelo cuando cargue sus fuentes oficiales.".into(),
            validation_status: Some(ValidationStatus::Pending),
        },
    )?;
    legal::create_article(
        conn,
        &ArticleInput {
            source_id: source.id,
            number: "Ejemplo".into(),
            title: "Así se ve un artículo pendiente de validación".into(),
            text: "Aquí va el texto exacto del artículo, copiado de la ley o el reglamento oficial de su país. \
                   Mientras usted no lo compare con la fuente oficial, Aula Digital lo marca como «Pendiente de validación»."
                .into(),
            category: "Ejemplo".into(),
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
                "Clase de ejemplo · Aula Digital",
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
            slide(BigText, "Ante la duda, ceda el paso", "Gracias por su atención", "Fin de la clase de ejemplo."),
        ],
    }
}

fn q(kind: QuestionKind, text: &str, explanation: &str, options: &[(&str, bool)]) -> QuestionInput {
    QuestionInput {
        kind,
        text: text.into(),
        explanation: explanation.into(),
        category: "Señales (ejemplo)".into(),
        difficulty: String::new(),
        source_note: SOURCE_NOTE.into(),
        status: Some(QuestionStatus::Approved),
        origin: Some(ORIGIN.into()),
        options: options.iter().map(|(t, c)| OptionInput { text: (*t).into(), is_correct: *c }).collect(),
        article_ids: vec![],
    }
}

pub fn demo_questions() -> Vec<QuestionInput> {
    use QuestionKind::*;
    vec![
        q(
            Single,
            "¿Qué forma tiene la señal de PARE?",
            "Es un octágono rojo: su forma única permite reconocerla aunque no se alcance a leer.",
            &[("Octágono", true), ("Triángulo", false), ("Círculo", false), ("Rombo", false)],
        ),
        q(
            Single,
            "¿Qué debe hacer ante una señal de PARE?",
            "PARE obliga a detenerse por completo, aunque no venga nadie, y a continuar solo cuando sea seguro.",
            &[
                ("Detenerse por completo y continuar solo si es seguro", true),
                ("Reducir la velocidad sin detenerse", false),
                ("Tocar la bocina y seguir", false),
                ("Detenerse solo si viene otro vehículo", false),
            ],
        ),
        q(
            TrueFalse,
            "La luz amarilla del semáforo indica que hay que acelerar para pasar antes del rojo.",
            "Falso. La luz amarilla anuncia el cambio a rojo: hay que prepararse para detenerse si se puede hacer con seguridad.",
            &[("Verdadero", false), ("Falso", true)],
        ),
        q(
            Single,
            "¿Qué forma tiene la señal de CEDA EL PASO?",
            "Es un triángulo con un vértice hacia abajo. Obliga a ceder el paso y a detenerse si viene alguien.",
            &[("Triángulo con un vértice hacia abajo", true), ("Octágono", false), ("Círculo", false), ("Cuadrado", false)],
        ),
        q(
            Poll,
            "¿Qué tema le gustaría repasar en la próxima clase?",
            "Encuesta: no hay respuesta correcta.",
            &[("Señales", false), ("Semáforo", false), ("Prioridad de paso", false), ("Velocidades", false)],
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
        assert!(total < 600 * 1024, "el ejemplo debe ser liviano: {total} bytes");
    }

    #[test]
    fn demo_questions_are_valid() {
        let conn = crate::db::open_in_memory().unwrap();
        for input in demo_questions() {
            let q = questions::create_question(&conn, &input).unwrap();
            assert_eq!(q.origin, ORIGIN);
        }
    }
}
