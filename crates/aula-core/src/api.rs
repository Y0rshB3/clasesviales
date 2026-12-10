//! Punto de entrada único para la interfaz: `dispatch(comando, argumentos)`.
//!
//! - Mi pantalla usa [`dispatch`].
//! - La pantalla de alumnos SOLO puede usar [`dispatch_audience`] (tres acciones
//!   inofensivas). Así lo exigen también los permisos de Tauri (ADR-04).

use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use ts_rs::TS;

use crate::classroom::{AudiencePhase, VideoStatus};
use crate::core::{BrowserShow, Core, BROWSER_PREVIEW_ID};
use crate::error::{ApiError, AppError, AppResult};
use crate::models::*;
use crate::platform::BrowserCommand;
use crate::repo::{classes, legal, misc, questions, resources, sessions};

fn args<T: DeserializeOwned>(v: Value) -> AppResult<T> {
    serde_json::from_value(v).map_err(|e| {
        eprintln!("[aula-core] argumentos no válidos: {e}");
        AppError::user("Los datos enviados no son válidos.")
    })
}

fn ok<T: Serialize>(v: T) -> AppResult<Value> {
    Ok(serde_json::to_value(v)?)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Id {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PathArg {
    path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SlidesDoc {
    pub resource: Resource,
    pub deck: crate::slides::SlideDeck,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AppInfo {
    pub version: String,
    pub data_dir: String,
    pub library_dir: String,
    pub backups_dir: String,
    pub schema_version: i32,
}

/// Lo que pertenece al profesor (copias de seguridad, la clave de la IA) no se
/// toca desde la demostración.
fn not_in_demo(core: &Core, what: &str) -> AppResult<()> {
    if core.demo_active() {
        return Err(AppError::user(format!("Salga de la demostración para usar {what}.")));
    }
    Ok(())
}

pub async fn dispatch(core: &Core, cmd: &str, a: Value) -> Result<Value, ApiError> {
    run(core, cmd, a).await.map_err(ApiError::from)
}

async fn run(core: &Core, cmd: &str, a: Value) -> AppResult<Value> {
    match cmd {
        // ---------- General ----------
        "app.info" => ok(AppInfo {
            version: env!("CARGO_PKG_VERSION").into(),
            data_dir: core.paths().data_dir.display().to_string(),
            library_dir: core.paths().library_dir.display().to_string(),
            backups_dir: core.paths().backups_dir.display().to_string(),
            schema_version: crate::db::schema_version(),
        }),
        "home.summary" => ok(misc::home_summary(&core.db())?),

        // ---------- Demostración (base de datos aparte, se borra al salir) ----------
        "demo.status" => ok(crate::demo::DemoStatus { active: core.demo_active() }),
        "demo.start" => {
            let c = core.clone();
            tokio::task::spawn_blocking(move || c.demo_start())
                .await
                .map_err(|_| AppError::user("No se pudo abrir la demostración."))??;
            ok(crate::demo::DemoStatus { active: true })
        }
        "demo.stop" => {
            let c = core.clone();
            tokio::task::spawn_blocking(move || c.demo_stop())
                .await
                .map_err(|_| AppError::user("No se pudo cerrar la demostración."))??;
            ok(crate::demo::DemoStatus { active: false })
        }

        // ---------- Módulos ----------
        "modules.list" => ok(classes::list_modules(&core.db())?),
        "modules.create" => {
            #[derive(Deserialize)]
            struct A {
                name: String,
                #[serde(default)]
                description: String,
            }
            let x: A = args(a)?;
            ok(classes::create_module(&core.db(), &x.name, &x.description)?)
        }
        "modules.update" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
                name: String,
                #[serde(default)]
                description: String,
            }
            let x: A = args(a)?;
            ok(classes::update_module(&core.db(), &x.id, &x.name, &x.description)?)
        }
        "modules.delete" => {
            let x: Id = args(a)?;
            ok(classes::delete_module(&core.db(), &x.id)?)
        }

        // ---------- Clases ----------
        "classes.overview" => ok(classes::classes_overview(&core.db())?),
        "classes.list" => {
            let f: classes::ClassFilter = args(a)?;
            ok(classes::list_classes(&core.db(), &f)?)
        }
        "classes.get" => {
            let x: Id = args(a)?;
            ok(classes::get_class(&core.db(), &x.id)?)
        }
        "classes.templates" => ok(classes::list_templates(&core.db())?),
        "classes.create" => {
            let x: classes::NewClass = args(a)?;
            ok(classes::create_class(&mut core.db(), &x)?)
        }
        "classes.update" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
                patch: classes::ClassPatch,
            }
            let x: A = args(a)?;
            ok(classes::update_class(&core.db(), &x.id, &x.patch)?)
        }
        "classes.duplicate" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                id: String,
                #[serde(default)]
                as_template: bool,
                title: Option<String>,
            }
            let x: A = args(a)?;
            ok(classes::duplicate_class(&mut core.db(), &x.id, x.as_template, x.title.as_deref())?)
        }
        "classes.delete" => {
            let x: Id = args(a)?;
            ok(classes::delete_class(&core.db(), &x.id)?)
        }
        "classes.restoreStructure" => {
            #[derive(Deserialize)]
            struct A {
                snapshot: ClassDetail,
            }
            let x: A = args(a)?;
            ok(classes::restore_structure(&mut core.db(), &x.snapshot)?)
        }
        "classes.addReview" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                class_id: String,
                question_ids: Vec<String>,
            }
            let x: A = args(a)?;
            ok(classes::add_questions_to_review(&core.db(), &x.class_id, &x.question_ids)?)
        }
        "blocks.add" => {
            let x: classes::NewBlock = args(a)?;
            ok(classes::add_block(&core.db(), &x)?)
        }
        "blocks.update" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
                patch: classes::BlockPatch,
            }
            let x: A = args(a)?;
            ok(classes::update_block(&core.db(), &x.id, &x.patch)?)
        }
        "blocks.delete" => {
            let x: Id = args(a)?;
            ok(classes::delete_block(&core.db(), &x.id)?)
        }
        "blocks.move" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
                position: i32,
            }
            let x: A = args(a)?;
            ok(classes::move_block(&core.db(), &x.id, x.position)?)
        }
        "items.add" => {
            let x: classes::NewItem = args(a)?;
            ok(classes::add_item(&core.db(), &x)?)
        }
        "items.addMany" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                block_id: String,
                item_type: ItemType,
                ref_ids: Vec<String>,
            }
            let x: A = args(a)?;
            ok(classes::add_items(&mut core.db(), &x.block_id, x.item_type, &x.ref_ids)?)
        }
        "items.setPages" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                id: String,
                page_from: Option<i32>,
                page_to: Option<i32>,
            }
            let x: A = args(a)?;
            ok(classes::set_item_pages(&core.db(), &x.id, x.page_from, x.page_to)?)
        }
        "items.delete" => {
            let x: Id = args(a)?;
            ok(classes::delete_item(&core.db(), &x.id)?)
        }
        "items.move" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                id: String,
                block_id: String,
                position: i32,
            }
            let x: A = args(a)?;
            ok(classes::move_item(&core.db(), &x.id, &x.block_id, x.position)?)
        }

        // ---------- Materiales ----------
        "resources.list" => {
            let f: resources::ResourceFilter = args(a)?;
            ok(resources::list_resources(&core.db(), &f)?)
        }
        "resources.get" => {
            let x: Id = args(a)?;
            ok(resources::get_resource(&core.db(), &x.id)?)
        }
        "resources.import" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                paths: Vec<String>,
                module_id: Option<String>,
                /// Desde el editor de diapositivas: el archivo queda dentro de la presentación.
                #[serde(default)]
                for_slides: bool,
            }
            let x: A = args(a)?;
            let c = core.clone();
            let results = tokio::task::spawn_blocking(move || import_files(&c, &x.paths, x.module_id.as_deref()))
                .await
                .map_err(|_| AppError::user("La importación se interrumpió."))?;
            {
                let db = core.db();
                for r in &results {
                    let Some(res) = &r.resource else { continue };
                    if x.for_slides && !r.already_existed {
                        resources::set_source_only(&db, &res.id, true)?;
                    } else if !x.for_slides {
                        // Agregado a mano en Materiales: se ve aunque una presentación lo use.
                        resources::set_source_only(&db, &res.id, false)?;
                    }
                }
            }
            ok(results)
        }
        "resources.addLink" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                #[serde(default)]
                title: String,
                url: String,
                module_id: Option<String>,
                /// «Cómo abrirlo»; sin él, automático.
                link_opts: Option<resources::LinkOptsPatch>,
            }
            let x: A = args(a)?;
            ok(resources::add_link(&core.db(), &x.title, &x.url, x.module_id.as_deref(), x.link_opts)?)
        }
        // Pista del diálogo de enlaces: qué es esa dirección y cómo se abrirá en clase.
        // `null` si todavía no es una dirección web.
        "links.inspect" => {
            #[derive(Deserialize)]
            struct A {
                url: String,
                #[serde(default)]
                mode: LinkMode,
            }
            let x: A = args(a)?;
            ok(core.inspect_link(&x.url, x.mode))
        }
        "resources.update" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
                patch: resources::ResourcePatch,
            }
            let x: A = args(a)?;
            ok(resources::update_resource(&core.db(), &x.id, &x.patch)?)
        }
        "resources.setMeta" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
                meta: resources::ResourceMeta,
            }
            let x: A = args(a)?;
            ok(resources::set_meta(&core.db(), &x.id, &x.meta)?)
        }
        "resources.delete" => {
            let x: Id = args(a)?;
            ok(resources::delete_resource(&core.db(), &x.id)?)
        }
        "converters.status" => {
            #[derive(Deserialize)]
            struct A {
                #[serde(default)]
                refresh: bool,
            }
            let x: A = args(a)?;
            let c = core.clone();
            let list = tokio::task::spawn_blocking(move || c.converters(x.refresh)).await.map_err(|_| AppError::user("No se pudo comprobar."))?;
            ok(crate::convert::status(&list))
        }

        // ---------- Diapositivas propias ----------
        "slides.create" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                #[serde(default)]
                title: String,
                module_id: Option<String>,
            }
            let x: A = args(a)?;
            ok(crate::slides::create(&core.db(), &x.title, x.module_id.as_deref())?)
        }
        "slides.get" => {
            let x: Id = args(a)?;
            let db = core.db();
            ok(SlidesDoc { resource: resources::get_resource(&db, &x.id)?, deck: crate::slides::get(&db, &x.id)? })
        }
        "slides.save" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
                title: Option<String>,
                deck: crate::slides::SlideDeck,
            }
            let x: A = args(a)?;
            ok(crate::slides::save(&core.db(), &x.id, x.title.as_deref(), &x.deck)?)
        }
        "slides.pptxLayout" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                resource_id: String,
            }
            let x: A = args(a)?;
            let c = core.clone();
            let r = tokio::task::spawn_blocking(move || pptx_layout(&c, &x.resource_id))
                .await
                .map_err(|_| AppError::user("No se pudieron preparar los textos del PowerPoint."))??;
            ok(r)
        }
        "slides.exportPptx" => {
            not_in_demo(core, "la descarga del PowerPoint")?;
            #[derive(Deserialize)]
            struct A {
                id: String,
                path: String,
            }
            let x: A = args(a)?;
            let c = core.clone();
            let r = tokio::task::spawn_blocking(move || export_pptx(&c, &x.id, &x.path))
                .await
                .map_err(|_| AppError::user("No se pudo guardar el PowerPoint."))??;
            ok(r)
        }
        "slides.duplicate" => {
            let x: Id = args(a)?;
            ok(crate::slides::duplicate(&core.db(), &x.id)?)
        }
        "slides.createFromDraft" => {
            #[derive(Deserialize)]
            struct A {
                title: String,
                deck: crate::slides::SlideDeck,
            }
            let x: A = args(a)?;
            ok(crate::slides::insert(&core.db(), &x.title, None, &x.deck)?)
        }
        "resources.tags" => ok(resources::list_tags(&core.db())?),
        "resources.setTags" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
                tags: Vec<String>,
            }
            let x: A = args(a)?;
            ok(resources::set_tags(&mut core.db(), &x.id, &x.tags)?)
        }
        "resources.checkMissing" => ok(crate::library::check_missing(&core.db(), &core.paths().library_dir)?),

        // ---------- Preguntas ----------
        "questions.list" => {
            let f: questions::QuestionFilter = args(a)?;
            ok(questions::list_questions(&core.db(), &f)?)
        }
        "questions.get" => {
            let x: Id = args(a)?;
            ok(questions::get_question(&core.db(), &x.id)?)
        }
        "questions.categories" => ok(questions::categories(&core.db())?),
        "questions.create" => {
            #[derive(Deserialize)]
            struct A {
                input: QuestionInput,
            }
            let x: A = args(a)?;
            ok(questions::create_question(&core.db(), &x.input)?)
        }
        "questions.createMany" => {
            #[derive(Deserialize)]
            struct A {
                inputs: Vec<QuestionInput>,
            }
            let x: A = args(a)?;
            ok(questions::create_many(&mut core.db(), &x.inputs)?)
        }
        "questions.update" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
                input: QuestionInput,
            }
            let x: A = args(a)?;
            ok(questions::update_question(&mut core.db(), &x.id, &x.input)?)
        }
        "questions.setStatus" => {
            #[derive(Deserialize)]
            struct A {
                ids: Vec<String>,
                status: QuestionStatus,
            }
            let x: A = args(a)?;
            ok(questions::set_status(&core.db(), &x.ids, x.status)?)
        }
        "questions.delete" => {
            let x: Id = args(a)?;
            ok(questions::delete_question(&core.db(), &x.id)?)
        }

        // ---------- Normativa ----------
        "legal.sources" => ok(legal::list_sources(&core.db())?),
        "legal.createSource" => {
            #[derive(Deserialize)]
            struct A {
                input: legal::SourceInput,
            }
            let x: A = args(a)?;
            ok(legal::create_source(&core.db(), &x.input)?)
        }
        "legal.updateSource" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
                input: legal::SourceInput,
            }
            let x: A = args(a)?;
            ok(legal::update_source(&core.db(), &x.id, &x.input)?)
        }
        "legal.deleteSource" => {
            let x: Id = args(a)?;
            ok(legal::delete_source(&core.db(), &x.id)?)
        }
        "legal.articles" => {
            let f: legal::ArticleFilter = args(a)?;
            ok(legal::list_articles(&core.db(), &f)?)
        }
        "legal.createArticle" => {
            #[derive(Deserialize)]
            struct A {
                input: legal::ArticleInput,
            }
            let x: A = args(a)?;
            ok(legal::create_article(&core.db(), &x.input)?)
        }
        "legal.updateArticle" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
                input: legal::ArticleInput,
            }
            let x: A = args(a)?;
            ok(legal::update_article(&core.db(), &x.id, &x.input)?)
        }
        "legal.parse" => {
            #[derive(Deserialize)]
            struct A {
                text: String,
            }
            let x: A = args(a)?;
            if x.text.len() > 30 * 1024 * 1024 {
                return Err(AppError::user("El texto es demasiado largo."));
            }
            ok(crate::lawtext::split_articles(&x.text))
        }
        "legal.parseSections" => {
            #[derive(Deserialize)]
            struct A {
                text: String,
            }
            let x: A = args(a)?;
            if x.text.len() > 30 * 1024 * 1024 {
                return Err(AppError::user("El texto es demasiado largo."));
            }
            ok(crate::guidetext::split_sections(&x.text))
        }
        "legal.fetchUrl" => {
            #[derive(Deserialize)]
            struct A {
                url: String,
            }
            let x: A = args(a)?;
            ok(crate::lawtext::fetch(core, &x.url).await?)
        }
        // Carga inicial: el manual que viene con la aplicación (ADR-30).
        // Cómo se llama ese manual, si la aplicación trae alguno.
        "starter.available" => {
            let name = if core.demo_active() { None } else { core.starter_dir().and_then(|d| crate::starter::manual_in(&d)).map(|(_, m)| m.name) };
            ok(name)
        }
        "starter.manual" => {
            #[derive(Deserialize)]
            struct A {
                /// El profesor lo pidió en «Traer artículos»: vale aunque la carga inicial ya se haya hecho.
                #[serde(default)]
                force: bool,
            }
            let x: A = args(a)?;
            ok(starter_manual(core, x.force).await?)
        }
        "legal.importArticles" => {
            #[derive(Deserialize)]
            struct A {
                target: legal::ImportTarget,
                articles: Vec<crate::lawtext::ArticleDraft>,
            }
            let x: A = args(a)?;
            ok(legal::import_articles(&mut core.db(), &x.target, &x.articles)?)
        }
        "legal.validateAll" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                source_id: String,
            }
            let x: A = args(a)?;
            let count = legal::validate_all(&mut core.db(), &x.source_id)?;
            ok(json!({ "count": count }))
        }
        "legal.setFavorite" => {
            #[derive(Deserialize)]
            struct A {
                entity: String,
                id: String,
                favorite: bool,
            }
            let x: A = args(a)?;
            ok(legal::set_favorite(&core.db(), &x.entity, &x.id, x.favorite)?)
        }
        "legal.parseInfractions" => {
            #[derive(Deserialize)]
            struct A {
                text: String,
            }
            let x: A = args(a)?;
            ok(crate::lawtext::split_infractions(&x.text))
        }
        "legal.importInfractions" => {
            #[derive(Deserialize)]
            struct A {
                target: legal::ImportTarget,
                infractions: Vec<crate::lawtext::InfractionDraft>,
            }
            let x: A = args(a)?;
            let (source_id, count) = legal::import_infractions(&mut core.db(), &x.target, &x.infractions)?;
            ok(json!({ "sourceId": source_id, "count": count }))
        }
        "legal.infractions" => {
            let f: legal::InfractionFilter = args(a)?;
            ok(legal::list_infractions(&core.db(), &f)?)
        }
        "legal.createInfraction" => {
            #[derive(Deserialize)]
            struct A {
                input: legal::InfractionInput,
            }
            let x: A = args(a)?;
            ok(legal::create_infraction(&core.db(), &x.input)?)
        }
        "legal.updateInfraction" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
                input: legal::InfractionInput,
            }
            let x: A = args(a)?;
            ok(legal::update_infraction(&core.db(), &x.id, &x.input)?)
        }
        "legal.deleteInfraction" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
            }
            let x: A = args(a)?;
            ok(legal::delete_infraction(&core.db(), &x.id)?)
        }
        "legal.setSummary" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
                summary: String,
                status: SummaryStatus,
            }
            let x: A = args(a)?;
            ok(legal::set_summary(&core.db(), &x.id, &x.summary, x.status)?)
        }
        "legal.deleteArticle" => {
            let x: Id = args(a)?;
            ok(legal::delete_article(&core.db(), &x.id)?)
        }

        // ---------- Clases dictadas ----------
        "sessions.list" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                class_id: Option<String>,
            }
            let x: A = args(a)?;
            ok(sessions::list_sessions(&core.db(), x.class_id.as_deref(), 200)?)
        }
        "sessions.get" => {
            let x: Id = args(a)?;
            ok(sessions::get_session(&core.db(), &x.id)?)
        }
        "sessions.delete" => {
            let x: Id = args(a)?;
            ok(sessions::delete_session(&core.db(), &x.id)?)
        }
        "sessions.deleteStudentAnswers" => ok(sessions::delete_all_student_answers(&core.db())?),
        "sessions.exportCsv" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
                path: String,
            }
            let x: A = args(a)?;
            let path = PathBuf::from(&x.path);
            if path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()) != Some("csv".into()) {
                return Err(AppError::user("Guarde el archivo con extensión .csv"));
            }
            let csv = sessions::results_csv(&core.db(), &x.id)?;
            std::fs::write(&path, csv)?;
            ok(x.path)
        }

        // ---------- Archivos de texto (importar CSV, exportar sugerencias) ----------
        "files.readText" => {
            let x: PathArg = args(a)?;
            let path = PathBuf::from(&x.path);
            let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).unwrap_or_default();
            if !["csv", "txt"].contains(&ext.as_str()) {
                return Err(AppError::user("Elija un archivo .csv o .txt"));
            }
            if std::fs::metadata(&path)?.len() > 2 * 1024 * 1024 {
                return Err(AppError::user("El archivo es demasiado grande (máximo 2 MB)."));
            }
            let bytes = std::fs::read(&path)?;
            // Excel guarda en UTF-8 (con BOM) o en Windows-1252.
            let text = match String::from_utf8(bytes.clone()) {
                Ok(t) => t.trim_start_matches('\u{feff}').to_string(),
                Err(_) => bytes.iter().map(|&b| b as char).collect(),
            };
            ok(text)
        }
        "files.writeText" => {
            #[derive(Deserialize)]
            struct A {
                path: String,
                text: String,
            }
            let x: A = args(a)?;
            let path = PathBuf::from(&x.path);
            let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).unwrap_or_default();
            if !["csv", "txt"].contains(&ext.as_str()) {
                return Err(AppError::user("Guarde el archivo como .txt o .csv"));
            }
            std::fs::write(&path, x.text.as_bytes())?;
            ok(x.path)
        }

        // ---------- Ajustes ----------
        "settings.get" => ok(core.settings()?),
        "suggestions.list" => ok(crate::repo::suggestions::list(&core.db())?),
        "suggestions.create" => {
            #[derive(Deserialize)]
            struct A {
                kind: crate::repo::suggestions::SuggestionKind,
                text: String,
            }
            let x: A = args(a)?;
            let version = core.updater().current_version();
            ok(crate::repo::suggestions::create(&core.db(), x.kind, &x.text, &version)?)
        }
        "suggestions.markSent" => {
            #[derive(Deserialize)]
            struct A {
                ids: Vec<String>,
            }
            let x: A = args(a)?;
            ok(crate::repo::suggestions::mark_sent(&core.db(), &x.ids)?)
        }
        "suggestions.delete" => {
            #[derive(Deserialize)]
            struct A {
                id: String,
            }
            let x: A = args(a)?;
            crate::repo::suggestions::delete(&core.db(), &x.id)?;
            ok(())
        }
        "update.version" => ok(crate::update::version(core)),
        "update.check" => ok(crate::update::check(core).await?),
        "update.install" => {
            crate::update::install(core).await?;
            ok(())
        }
        "update.progress" => ok(core.update_progress()),
        "settings.update" => {
            #[derive(Deserialize)]
            struct A {
                patch: Value,
            }
            let x: A = args(a)?;
            ok(core.update_settings(&x.patch)?)
        }
        "settings.setGeminiKey" => {
            not_in_demo(core, "la clave de Gemini")?;
            #[derive(Deserialize)]
            struct A {
                key: String,
            }
            let x: A = args(a)?;
            let key = x.key.trim();
            if key.len() < 20 || key.len() > 200 || key.contains(char::is_whitespace) {
                return Err(AppError::user("La clave no parece válida. Cópiela completa desde Google AI Studio."));
            }
            core.secrets.set(crate::ai::GEMINI_SECRET, key).map_err(|_| {
                AppError::user("Windows no permitió guardar la clave de forma segura.")
            })?;
            let db = core.db();
            let mut s = misc::load_settings(&db)?;
            s.gemini_key_set = true;
            misc::save_settings(&db, &s)?;
            ok(s)
        }
        "settings.clearGeminiKey" => {
            not_in_demo(core, "la clave de Gemini")?;
            core.secrets.delete(crate::ai::GEMINI_SECRET);
            let db = core.db();
            let mut s = misc::load_settings(&db)?;
            s.gemini_key_set = false;
            misc::save_settings(&db, &s)?;
            ok(s)
        }

        // ---------- Papelera ----------
        "trash.list" => ok(misc::list_trash(&core.db())?),
        "trash.restore" => {
            #[derive(Deserialize)]
            struct A {
                entity: String,
                id: String,
            }
            let x: A = args(a)?;
            ok(misc::restore(&core.db(), &x.entity, &x.id)?)
        }
        "trash.empty" => {
            let files = misc::purge(&mut core.db(), -1)?;
            for rel in &files {
                crate::library::remove_file(&core.paths().library_dir, rel);
            }
            ok(files.len())
        }

        // ---------- Copias de seguridad ----------
        "backup.create" => {
            not_in_demo(core, "las copias de seguridad")?;
            let x: PathArg = args(a)?;
            let path = PathBuf::from(&x.path);
            if path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()) != Some("zip".into()) {
                return Err(AppError::user("Guarde la copia con extensión .zip"));
            }
            let c = core.clone();
            let m = tokio::task::spawn_blocking(move || crate::backup::create(&c, &path))
                .await
                .map_err(|_| AppError::user("La copia se interrumpió."))??;
            ok(m)
        }
        "backup.inspect" => {
            not_in_demo(core, "las copias de seguridad")?;
            let x: PathArg = args(a)?;
            ok(crate::backup::inspect(&PathBuf::from(x.path))?)
        }
        "backup.restore" => {
            not_in_demo(core, "las copias de seguridad")?;
            let x: PathArg = args(a)?;
            let c = core.clone();
            let m = tokio::task::spawn_blocking(move || crate::backup::restore(&c, &PathBuf::from(x.path)))
                .await
                .map_err(|_| AppError::user("La restauración se interrumpió."))??;
            ok(m)
        }

        // ---------- Clase en curso ----------
        "classroom.state" => ok(core.private_view()),
        "classroom.start" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                class_id: String,
                #[serde(default)]
                group_label: String,
                #[serde(default)]
                rehearsal: bool,
            }
            let x: A = args(a)?;
            ok(core.classroom_start(&x.class_id, &x.group_label, x.rehearsal)?)
        }
        "classroom.show" => ok(core.classroom_show()?),
        "classroom.next" => ok(core.classroom_next()?),
        "classroom.prev" => ok(core.classroom_prev()?),
        "classroom.goto" => {
            #[derive(Deserialize)]
            struct A {
                index: usize,
            }
            let x: A = args(a)?;
            ok(core.classroom_goto(x.index)?)
        }
        "classroom.setPage" => {
            #[derive(Deserialize)]
            struct A {
                page: i32,
            }
            let x: A = args(a)?;
            ok(core.classroom_set_page(x.page)?)
        }
        "classroom.blank" => {
            #[derive(Deserialize)]
            struct A {
                blank: Option<bool>,
            }
            let x: A = args(a)?;
            ok(core.classroom_blank(x.blank)?)
        }
        "classroom.video" => {
            #[derive(Deserialize)]
            struct A {
                action: String,
                value: Option<f64>,
            }
            let x: A = args(a)?;
            ok(core.classroom_video(&x.action, x.value).await?)
        }
        // «Cómo abrirlo» para el enlace del punto actual, sin salir de la clase.
        "classroom.linkMode" => {
            #[derive(Deserialize)]
            struct A {
                mode: LinkMode,
                /// Guardarlo en el enlace para las clases siguientes (sí, si no se dice).
                remember: Option<bool>,
                /// Reproducir enseguida de la forma nueva («Abrir como página»).
                play: Option<bool>,
            }
            let x: A = args(a)?;
            core.classroom_link_mode(x.mode, x.remember.unwrap_or(true))?;
            if x.play == Some(true) {
                core.classroom_video("play", None).await?;
            }
            ok(())
        }
        "classroom.question" => {
            #[derive(Deserialize)]
            struct A {
                action: String,
            }
            let x: A = args(a)?;
            ok(core.classroom_question(&x.action)?)
        }
        "classroom.countdown" => {
            #[derive(Deserialize)]
            struct A {
                minutes: f64,
                #[serde(default)]
                message: String,
            }
            let x: A = args(a)?;
            ok(core.classroom_countdown(x.minutes, &x.message)?)
        }
        "classroom.countdownStop" => ok(core.classroom_countdown_stop()?),
        // En un ensayo sin proyector, la copia de Mi pantalla informa el avance del video.
        "classroom.videoStatus" => {
            let st: VideoStatus = args(a)?;
            core.audience_video_status(st);
            ok(())
        }
        "classroom.showJoin" => ok(core.classroom_show_join()?),
        "classroom.setMinutes" => {
            #[derive(Deserialize)]
            struct A {
                block: usize,
                minutes: i32,
            }
            let x: A = args(a)?;
            ok(core.classroom_set_minutes(x.block, x.minutes)?)
        }
        "classroom.end" => ok(core.classroom_end()?),

        // ---------- Navegador de la clase (páginas web y videos de otras plataformas) ----------
        // Solo Mi pantalla: `dispatch_audience` no conoce ninguno de estos comandos.
        "browser.open" => {
            #[derive(Deserialize)]
            struct A {
                place: BrowserShow,
                text: Option<String>,
            }
            let x: A = args(a)?;
            core.browser_open(x.place, x.text.as_deref()).await?;
            ok(core.private_view())
        }
        "browser.go" => {
            #[derive(Deserialize)]
            struct A {
                text: String,
            }
            let x: A = args(a)?;
            core.browser_go(&x.text).await?;
            ok(core.private_view())
        }
        "browser.place" => {
            #[derive(Deserialize)]
            struct A {
                place: BrowserShow,
            }
            let x: A = args(a)?;
            ok(core.browser_place(x.place)?)
        }
        "browser.command" => {
            #[derive(Deserialize)]
            struct A {
                action: String,
                value: Option<f64>,
                x: Option<f64>,
                y: Option<f64>,
                on: Option<bool>,
                video: Option<String>,
            }
            let x: A = args(a)?;
            let invalid = || AppError::user("Acción no válida.");
            match x.action.as_str() {
                "back" => ok(core.browser_command(BrowserCommand::Back)?),
                "forward" => ok(core.browser_command(BrowserCommand::Forward)?),
                "reload" => ok(core.browser_command(BrowserCommand::Reload)?),
                // `value`: fracción de pantalla (0.85 baja casi una pantalla; -0.85 sube).
                "scroll" => ok(core.browser_command(BrowserCommand::ScrollPages(x.value.ok_or_else(invalid)?))?),
                // Sobre la foto de Mi pantalla: `x`, `y` de 0 a 1.
                "click" => ok(core.browser_command(BrowserCommand::Click { x: x.x.ok_or_else(invalid)?, y: x.y.ok_or_else(invalid)? })?),
                "wheel" => ok(core.browser_command(BrowserCommand::Wheel {
                    x: x.x.unwrap_or(0.5),
                    y: x.y.unwrap_or(0.5),
                    dy: x.value.ok_or_else(invalid)?,
                })?),
                // `value` positivo: letra más grande; negativo: más pequeña.
                "zoom" => ok(core.browser_zoom(x.value.ok_or_else(invalid)? > 0.0)?),
                // `on`: «solo el video» sí o no; sin él, alterna.
                "cinema" => ok(core.browser_cinema(x.on)?),
                "variant" => ok(core.browser_variant().await?),
                "retry" => ok(core.browser_retry().await?),
                // `video`: play, pause, toggle, seek, seek_by o volume (como `classroom.video`).
                "video" => ok(core.browser_video(x.video.as_deref().ok_or_else(invalid)?, x.value)?),
                _ => Err(invalid()),
            }
        }
        "browser.close" => ok(core.browser_close()?),
        "browser.adhoc" => ok(core.browser_adhoc()?),
        "browser.clearData" => {
            let c = core.clone();
            tokio::task::spawn_blocking(move || c.browser_clear_data())
                .await
                .map_err(|_| AppError::user("No se pudo borrar. Inténtelo de nuevo."))??;
            ok(())
        }

        // ---------- Proyección ----------
        "projection.monitors" => ok(core.monitors()),
        "projection.open" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                monitor_id: Option<String>,
            }
            let x: A = args(a)?;
            ok(core.projection_open(x.monitor_id.as_deref())?)
        }
        "projection.close" => ok(core.projection_close()),
        "projection.rename" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                monitor_id: String,
                #[serde(default)]
                name: String,
            }
            let x: A = args(a)?;
            ok(core.monitor_rename(&x.monitor_id, &x.name)?)
        }

        // ---------- Preguntas con celular ----------
        "live.start" => {
            #[derive(Deserialize)]
            struct A {
                #[serde(default)]
                test: bool,
            }
            let x: A = args(a)?;
            core.live_start(x.test).await?;
            ok(core.private_view())
        }
        "live.stop" => ok(core.live_stop()),
        "live.launch" => {
            #[derive(Deserialize)]
            struct A {
                seconds: Option<u32>,
            }
            let x: A = args(a)?;
            ok(core.live_launch(x.seconds)?)
        }
        "live.phase" => {
            #[derive(Deserialize)]
            struct A {
                phase: AudiencePhase,
            }
            let x: A = args(a)?;
            ok(core.live_set_phase(x.phase)?)
        }
        "live.setIp" => {
            #[derive(Deserialize)]
            struct A {
                ip: String,
            }
            let x: A = args(a)?;
            ok(core.live_set_ip(&x.ip)?)
        }
        "live.remove" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                participant_id: String,
            }
            let x: A = args(a)?;
            ok(core.live_remove(&x.participant_id)?)
        }

        // ---------- Asistente IA ----------
        "ai.status" => ok(crate::ai::status(core).await),
        "ai.ollamaModels" => {
            let url = core.settings()?.ollama_url;
            ok(crate::ai::ollama_models(&url).await?)
        }
        "ai.run" => {
            #[derive(Deserialize)]
            struct A {
                request: crate::ai::AiRequest,
            }
            let x: A = args(a)?;
            ok(crate::ai::run(core, x.request).await?)
        }
        "ai.cancel" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                job_id: String,
            }
            let x: A = args(a)?;
            crate::ai::cancel(core, &x.job_id);
            ok(())
        }
        "ai.saveDrafts" => {
            #[derive(Deserialize)]
            struct A {
                drafts: Vec<crate::ai::DraftQuestion>,
                #[serde(default)]
                category: String,
            }
            let x: A = args(a)?;
            let inputs: Vec<QuestionInput> = x
                .drafts
                .iter()
                .map(|d| QuestionInput {
                    kind: QuestionKind::Single,
                    text: d.question.clone(),
                    explanation: d.explanation.clone(),
                    category: x.category.clone(),
                    difficulty: String::new(),
                    source_note: "Generada por IA · Revisar antes de usar".into(),
                    // Siempre como borrador: el profesor debe aprobarla.
                    status: Some(QuestionStatus::Draft),
                    origin: Some("ai".into()),
                    options: d
                        .options
                        .iter()
                        .enumerate()
                        .map(|(i, t)| OptionInput { text: t.clone(), is_correct: i as u32 == d.correct_option_index })
                        .collect(),
                    article_ids: d.article_ids.clone(),
                })
                .collect();
            ok(questions::create_many(&mut core.db(), &inputs)?)
        }
        "ai.clearHistory" => ok(core.db().execute("DELETE FROM ai_history", [])?),

        other => Err(AppError::UnknownCommand(other.to_string())),
    }
}

/// Acciones permitidas a la pantalla de alumnos. No dan acceso a ningún dato privado.
pub fn dispatch_audience(core: &Core, cmd: &str, a: Value) -> Result<Value, ApiError> {
    let r: AppResult<Value> = (|| match cmd {
        "audience.snapshot" => ok(core.audience_view()),
        "audience.videoStatus" => {
            let s: VideoStatus = args(a)?;
            core.audience_video_status(s);
            ok(())
        }
        // Teclas de un presentador (clicker) si la ventana de alumnos tiene el foco.
        "audience.key" => {
            #[derive(Deserialize)]
            struct A {
                action: String,
            }
            let x: A = args(a)?;
            match x.action.as_str() {
                "next" => {
                    core.classroom_next().ok();
                }
                "prev" => {
                    core.classroom_prev().ok();
                }
                "blank" => {
                    core.classroom_blank(None).ok();
                }
                _ => return Err(AppError::Forbidden),
            }
            ok(())
        }
        _ => Err(AppError::Forbidden),
    })();
    r.map_err(ApiError::from)
}

/// Copia archivos a la biblioteca. Cada archivo informa su propio resultado.
/// Deja en Materiales el manual que viene con la aplicación y dice cuál es, para que la
/// interfaz lo separe por secciones.
///
/// Sin `force` es la carga de la primera vez: devuelve `None` si ya se hizo, si la
/// aplicación no trae manual o si el profesor ya lo tiene (y en ese caso lo anota, para
/// no volver a mirar). Nunca en la demostración.
async fn starter_manual(core: &Core, force: bool) -> AppResult<Option<crate::starter::StarterManual>> {
    if core.demo_active() || (!force && misc::load_settings(&core.db())?.starter_done) {
        return Ok(None);
    }
    let Some((path, entry)) = core.starter_dir().and_then(|d| crate::starter::manual_in(&d)) else {
        return Ok(None);
    };
    let done = |core: &Core| core.update_settings(&json!({ "starterDone": true })).map(|_| None);
    // Una guía con ese nombre (por ejemplo, otra edición que trajo a mano): no se toca nada.
    if !force && crate::starter::already_has(&legal::list_sources(&core.db())?, None, &entry.name) {
        return done(core);
    }
    let failed = || AppError::user("No se pudo abrir el manual que viene con la aplicación. Puede traerlo desde su propio PDF.");
    let c = core.clone();
    let p = path.display().to_string();
    let result = tokio::task::spawn_blocking(move || import_files(&c, &[p], None)).await.map_err(|_| failed())?.pop().ok_or_else(failed)?;
    let Some(res) = result.resource else {
        return Err(result.error.map(AppError::user).unwrap_or_else(failed));
    };
    {
        let db = core.db();
        resources::set_source_only(&db, &res.id, false)?;
        // Recién copiado: en Materiales lleva el nombre oficial, no el del archivo.
        if !result.already_existed {
            resources::update_resource(&db, &res.id, &resources::ResourcePatch { title: Some(entry.name.clone()), ..Default::default() })?;
        }
    }
    // El mismo PDF ya es la base de una fuente: el profesor lo trajo por su cuenta.
    if !force && crate::starter::already_has(&legal::list_sources(&core.db())?, Some(&res.id), &entry.name) {
        return done(core);
    }
    Ok(Some(crate::starter::StarterManual { resource_id: res.id, name: entry.name, issuer: entry.issuer, url: entry.url, notes: entry.notes }))
}

pub fn import_files(core: &Core, paths: &[String], module_id: Option<&str>) -> Vec<ImportResult> {
    paths
        .iter()
        .take(200)
        .map(|p| {
            let path = PathBuf::from(p);
            let path_name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| p.clone());
            let mut converted_with = None;
            let res = (|| -> AppResult<(Resource, bool)> {
                let ft = crate::library::classify(&path)?;
                if ft.convert {
                    let (r, existed, used) = import_presentation(core, &path, &path_name, &ft, module_id)?;
                    converted_with = used.map(String::from);
                    return Ok((r, existed));
                }
                let copied = crate::library::copy_into_library(&path, &core.paths().library_dir, &ft)?;
                let db = core.db();
                if let Some(existing) = resources::find_by_sha(&db, &copied.sha256)? {
                    crate::library::remove_file(&core.paths().library_dir, &copied.rel_path);
                    return Ok((existing, true));
                }
                let r = resources::insert_file_resource(
                    &db,
                    &resources::NewFileResource {
                        kind: ft.kind,
                        title: &crate::library::title_from_path(&path),
                        original_name: &path_name,
                        rel_path: &copied.rel_path,
                        size_bytes: copied.size as i64,
                        sha256: &copied.sha256,
                        module_id,
                    },
                )?;
                Ok((r, false))
            })();
            match res {
                Ok((r, existed)) => {
                    ImportResult { path_name, resource: Some(r), already_existed: existed, error: None, converted_with }
                }
                Err(e) => ImportResult {
                    path_name,
                    resource: None,
                    already_existed: false,
                    error: Some(ApiError::from(e).message),
                    converted_with: None,
                },
            }
        })
        .collect()
}

/// Guarda el .pptx original junto al PDF (si aún no estaba), para editar sus textos
/// sobre el diseño y descargarlo con los cambios.
fn keep_pptx_source(core: &Core, id: &str, path: &std::path::Path, ft: &crate::library::FileType) -> AppResult<()> {
    if !matches!(ft.ext, "pptx" | "ppsx") || resources::pptx_files(&core.db(), id)?.0.is_some() {
        return Ok(());
    }
    let copied = crate::library::copy_into_library(path, &core.paths().library_dir, ft)?;
    resources::set_pptx_source(&core.db(), id, &copied.rel_path)
}

/// Cuadros de texto de un PowerPoint y su fondo sin textos (se prepara una vez:
/// se convierte una copia sin textos con PowerPoint o LibreOffice).
fn pptx_layout(core: &Core, id: &str) -> AppResult<crate::pptx::PptxEditable> {
    let (src, bg, cached) = resources::pptx_files(&core.db(), id)?;
    let Some(src) = src else {
        return Err(AppError::user(
            "Este material no tiene el PowerPoint original (.pptx). Agréguelo de nuevo desde el archivo .pptx para poder editar sus textos.",
        ));
    };
    let lib = core.paths().library_dir.clone();
    let bg_id = format!("{id}~fondo");
    if let (Some(bg), Some(json)) = (&bg, &cached) {
        let exists = crate::library::resolve(&lib, bg).map(|p| p.is_file()).unwrap_or(false);
        if let (true, Ok(l)) = (exists, serde_json::from_str::<crate::pptx::PptxLayout>(json)) {
            return Ok(crate::pptx::PptxEditable { aspect: l.aspect, slides: l.slides, bg_id });
        }
    }
    let src_path = crate::library::resolve(&lib, &src)?;
    let layout = crate::pptx::read_layout(&src_path)?;
    let work = std::path::absolute(core.paths().data_dir.join("convirtiendo").join(crate::util::new_id()))?;
    std::fs::create_dir_all(&work)?;
    let result = (|| -> AppResult<crate::pptx::PptxEditable> {
        let stripped = work.join("presentacion.pptx");
        crate::pptx::strip_text(&src_path, &stripped)?;
        let converters = core.converters(false);
        let (pdf, _) = crate::convert::convert_to_pdf(&converters, &stripped, &work)?;
        let ft = crate::library::classify(&pdf)?;
        let copied = crate::library::copy_into_library(&pdf, &lib, &ft)?;
        resources::set_pptx_cache(&core.db(), id, &copied.rel_path, &serde_json::to_string(&layout)?)?;
        Ok(crate::pptx::PptxEditable { aspect: layout.aspect, slides: layout.slides, bg_id })
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// Guarda una copia del PowerPoint original con los textos que el profesor cambió.
fn export_pptx(core: &Core, deck_id: &str, path: &str) -> AppResult<Value> {
    use crate::slides::SlideLayout;
    let deck = crate::slides::get(&core.db(), deck_id)?;
    let pdf_id = deck
        .slides
        .iter()
        .find(|s| s.layout == SlideLayout::Page && !s.texts.is_empty())
        .and_then(|s| s.pdf_id.clone())
        .ok_or_else(|| AppError::user("Esta presentación no tiene páginas de un PowerPoint con textos para descargar."))?;
    let (src, _, _) = resources::pptx_files(&core.db(), &pdf_id)?;
    let src = src.ok_or_else(|| AppError::user("No se encuentra el PowerPoint original de estas páginas."))?;
    let src_path = crate::library::resolve(&core.paths().library_dir, &src)?;
    let mut edits: std::collections::HashMap<usize, crate::pptx::SlideEdits> = Default::default();
    let (mut edited, mut others) = (0, 0);
    for s in &deck.slides {
        if s.layout == SlideLayout::Page && s.pdf_id.as_deref() == Some(pdf_id.as_str()) {
            let idx = s.pdf_page.max(1) as usize - 1;
            for t in s.texts.iter().filter(|t| t.text != t.original) {
                edits.entry(idx).or_default().insert(t.id.clone(), t.text.clone());
                edited += 1;
            }
        } else {
            others += 1;
        }
    }
    let mut out = std::path::PathBuf::from(path.trim());
    if out.as_os_str().is_empty() {
        return Err(AppError::user("Elija dónde guardar el PowerPoint."));
    }
    if !out.extension().is_some_and(|e| e.eq_ignore_ascii_case("pptx")) {
        out.set_extension("pptx");
    }
    crate::pptx::apply_texts(&src_path, &out, &edits)?;
    Ok(json!({ "path": out.to_string_lossy(), "edited": edited, "others": others }))
}

/// PowerPoint → PDF. El hash del archivo ORIGINAL identifica el material, así
/// volver a agregar la misma presentación no la convierte otra vez.
fn import_presentation(
    core: &Core,
    path: &std::path::Path,
    path_name: &str,
    ft: &crate::library::FileType,
    module_id: Option<&str>,
) -> AppResult<(Resource, bool, Option<&'static str>)> {
    crate::library::check_source(path, ft)?;
    let sha = crate::library::sha256_file(path)?;
    // (El candado de la base se suelta antes de seguir: `keep_pptx_source` lo vuelve a tomar.)
    let existing = resources::find_by_sha(&core.db(), &sha)?;
    if let Some(existing) = existing {
        // Agregado antes de guardar los .pptx: ahora se guarda para poder editar sus textos.
        keep_pptx_source(core, &existing.id, path, ft)?;
        return Ok((resources::get_resource(&core.db(), &existing.id)?, true, None));
    }
    let work = std::path::absolute(core.paths().data_dir.join("convirtiendo").join(crate::util::new_id()))?;
    std::fs::create_dir_all(&work)?;
    let result = (|| -> AppResult<(Resource, bool, Option<&'static str>)> {
        // Se trabaja sobre una copia con nombre simple: el original nunca se toca.
        let input = work.join(format!("presentacion.{}", ft.ext));
        std::fs::copy(path, &input)?;
        let converters = core.converters(false);
        let (pdf, used) = crate::convert::convert_to_pdf(&converters, &input, &work)?;
        let pdf_type = crate::library::classify(&pdf)?;
        let copied = crate::library::copy_into_library(&pdf, &core.paths().library_dir, &pdf_type)?;
        let r = resources::insert_file_resource(
            &core.db(),
            &resources::NewFileResource {
                kind: crate::models::ResourceKind::Pdf,
                title: &crate::library::title_from_path(path),
                original_name: path_name,
                rel_path: &copied.rel_path,
                size_bytes: copied.size as i64,
                sha256: &sha,
                module_id,
            },
        )?;
        keep_pptx_source(core, &r.id, path, ft)?;
        let r = resources::get_resource(&core.db(), &r.id)?;
        Ok((r, false, Some(used)))
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// Quién pide un material: Mi pantalla o la pantalla de alumnos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Viewer {
    /// Mi pantalla (ventana `main`).
    Main,
    /// La pantalla de alumnos (ventana `audience`).
    Audience,
}

/// ¿Este identificador es solo para Mi pantalla? Hoy, la foto de lo que
/// proyecta el navegador de la clase (`~navegador`). El anfitrión lo usa para
/// rechazar la petición si no viene de la ventana `main`.
pub fn is_private_resource(id: &str) -> bool {
    id == BROWSER_PREVIEW_ID
}

/// Sirve un material por su id (protocolo `aula://` en Tauri, `/resource/` en el puente),
/// tal como lo puede recibir la pantalla de alumnos: lo que es solo para Mi
/// pantalla (la foto del navegador) NO sale por aquí. Para Mi pantalla,
/// [`serve_resource_to`] con [`Viewer::Main`].
pub fn serve_resource(core: &Core, id: &str, range: Option<&str>) -> crate::library::FileResponse {
    serve_resource_to(core, Viewer::Audience, id, range)
}

/// Sirve un material a quien lo pide. El anfitrión dice quién es (por la
/// etiqueta de la ventana); ante la duda, [`Viewer::Audience`].
pub fn serve_resource_to(core: &Core, viewer: Viewer, id: &str, range: Option<&str>) -> crate::library::FileResponse {
    // «~navegador»: la foto de lo que proyecta el navegador de la clase. Solo para
    // Mi pantalla, y existe únicamente mientras la página se proyecta.
    if is_private_resource(id) {
        if viewer != Viewer::Main {
            return crate::library::FileResponse::error(404);
        }
        return match core.browser_preview() {
            Some(body) => crate::library::FileResponse {
                status: 200,
                content_type: if body.starts_with(&[0xFF, 0xD8]) { "image/jpeg" } else { "image/png" },
                headers: vec![("Cache-Control", "no-store".to_string()), ("X-Content-Type-Options", "nosniff".to_string())],
                body,
            },
            None => crate::library::FileResponse::error(404),
        };
    }
    let rel = {
        let db = core.db();
        // «<id>~fondo»: el fondo sin textos de un PowerPoint.
        let found = match id.strip_suffix("~fondo") {
            Some(base) => resources::pptx_files(&db, base).map(|f| f.1),
            None => resources::rel_path(&db, id),
        };
        match found {
            Ok(Some(rel)) => rel,
            _ => return crate::library::FileResponse::error(404),
        }
    };
    match crate::library::resolve(&core.paths().library_dir, &rel) {
        Ok(p) => crate::library::serve(&p, &rel, range),
        Err(_) => crate::library::FileResponse::error(403),
    }
}

pub fn json_null() -> Value {
    json!(null)
}
