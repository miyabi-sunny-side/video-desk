//! The JSON API and the compiled page.
use crate::{
    desk::{
        self, Desk, Export, MediaSource, Missing, NewCatalogVideo, NewSeed, NewTakes, Order,
        OrderStep, RefVideoOrder, RefineUpscale, RefmodCreateError, RefmodManageError, Refusal,
        Source, Taking, Templated, Told, Unchanged, Unheld, Unstarted,
    },
    hold,
    job::{self, Job, Kind},
    label::{self, Label},
    shot::{RefImageSize, Shape},
    template,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, Path, Query, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::{get, patch, post, put},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;
use tower_http::{services::ServeFile, trace::TraceLayer};

static UI: include_dir::Dir<'_> = include_dir::include_dir!("$CARGO_MANIFEST_DIR/client/dist");

/// The most one order may carry: a handful of pictures.
const BODY_LIMIT: usize = 128 * 1024 * 1024;
/// The version of video-desk that answers, and whose page it serves.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The header every answer names [`VERSION`] in: a page that is open while another version
/// starts in its place finds out from its next request.
pub const VERSION_HEADER: &str = "x-desk-version";

pub fn app(desk: Arc<Desk>) -> Router {
    let guard = crate::guard::Guard::new(crate::guard::Names::here(&desk.config.hosts));
    Router::new()
        .route("/healthz", get(healthz))
        .route("/api", axum::routing::any(api_not_found))
        .route("/api/", axum::routing::any(api_not_found))
        .nest("/api", api_routes())
        .merge(crate::mcp::endpoint(&desk))
        .fallback_service(get(ui))
        .layer(axum::middleware::from_fn_with_state(
            guard,
            crate::guard::guard,
        ))
        .layer(axum::middleware::map_response(versioned))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(TraceLayer::new_for_http())
        .with_state(desk)
}

fn api_routes() -> Router<Arc<Desk>> {
    Router::new()
        .route("/health", get(api_health))
        .route("/info", get(info))
        .route("/labels", get(labels).post(add_label))
        .route("/labels/order", put(rearrange_labels))
        .route("/labels/{id}", patch(change_label).delete(remove_label))
        .route(
            "/labels/{id}/export",
            get(exported).post(export).delete(forget_export),
        )
        .route("/labels/{id}/export/video", get(export_video))
        .route("/labels/{id}/order", get(arranged).put(rearrange))
        .route("/labels/{id}/templates", get(templates).post(add_template))
        .route("/labels/{id}/templates/order", put(arrange_templates))
        .route("/labels/{id}/flow", get(flow).put(set_flow))
        .route(
            "/labels/{id}/templates/{template}",
            patch(change_template).delete(remove_template),
        )
        .route(
            "/labels/{id}/templates/{template}/pictures",
            post(add_template_pictures),
        )
        .route(
            "/labels/{id}/templates/{template}/pictures/order",
            put(arrange_template_pictures),
        )
        .route(
            "/labels/{id}/templates/{template}/pictures/{file}",
            get(template_picture).delete(remove_template_picture),
        )
        .route("/jobs", get(jobs).post(order))
        .route("/jobs/keyframe", post(import_keyframe))
        .route("/jobs/{id}", patch(change_job).delete(delete))
        .route("/jobs/{id}/cancel", post(cancel))
        .route("/jobs/{id}/video", get(video))
        .route("/jobs/{id}/still", get(still))
        .route("/jobs/{id}/control", get(control_video))
        .route("/jobs/{id}/ref-videos/{n}", get(job_ref_video))
        .route("/jobs/{id}/bgm", get(bgm_audio))
        .route("/jobs/{id}/speech", get(speech_audio))
        .route("/voice/voices", get(list_voice_voices))
        .route("/voice/voices/{id}/audio", get(proxy_voice_audio))
        .route("/voice/generations", get(list_voice_generations))
        .route("/voice/generations/{id}/audio", get(proxy_generation_audio))
        .route("/voice/speech", post(synthesize_voice_speech))
        .route("/image-desk/finals", get(image_desk_shelf))
        .route("/image-desk/finals/{id}/small", get(image_desk_small))
        .route("/image-desk/labels", get(image_desk_labels))
        .route("/image-desk/album", get(image_desk_album))
        .route("/image-desk/inbox", post(image_desk_inbox))
        .route("/image-desk/characters", get(image_desk_characters))
        .route("/image-desk/characters/{id}", get(image_desk_character))
        .route("/image-desk/import", post(import_from_image_desk))
        .route("/jobs/{id}/takes", post(add_take))
        .route("/jobs/{id}/takes/{n}", axum::routing::delete(delete_take))
        .route("/jobs/{id}/takes/{n}/cancel", post(cancel_take))
        .route("/jobs/{id}/takes/{n}/settle", post(settle))
        .route("/jobs/{id}/takes/{n}/retake", post(retake))
        .route("/jobs/{id}/takes/{n}/refine", post(refine_take))
        .route("/jobs/{id}/takes/{n}/upscale", post(upscale_take))
        .route(
            "/jobs/{id}/takes/{n}/remove-background",
            post(remove_background_take),
        )
        .route("/jobs/{id}/takes/{n}/ripple", post(ripple_take))
        .route("/jobs/{id}/takes/{n}/video", get(take_video))
        .route("/jobs/{id}/takes/{n}/still", get(take_still))
        .route("/jobs/{id}/takes/{n}/midway/{k}", get(take_midway))
        .route("/jobs/{id}/pictures/{file}", get(picture))
        .route("/assets", get(assets_list).post(upload_asset))
        .route(
            "/assets/{id}",
            get(asset_image).patch(patch_asset).delete(delete_asset),
        )
        .route("/assets/{id}/thumb", get(asset_thumb))
        .merge(catalog_routes())
        .route("/refmods", get(list_refmods).post(create_refmod))
        .route("/refmod-clone", post(clone_refmod))
        .route("/refmod-describe", post(describe_refmod))
        .route("/refmod-translate", post(translate_refmod))
        .route("/refmod-decode", post(decode_refmod))
        .route("/cue-translate", post(translate_cue))
        .route(
            "/refmods/{*name}",
            put(rebake_refmod)
                .patch(update_refmod)
                .delete(delete_refmod),
        )
        .route("/hold", get(standing).put(hold_queue).delete(resume_queue))
        .fallback(api_not_found)
}

fn catalog_routes() -> Router<Arc<Desk>> {
    Router::new()
        .route(
            "/catalog/videos",
            get(catalog_videos_list).post(upload_catalog_video),
        )
        .route(
            "/catalog/videos/{id}",
            get(catalog_video_media)
                .patch(patch_catalog_video)
                .delete(delete_catalog_video),
        )
        .route("/catalog/videos/{id}/thumb", get(catalog_video_thumb))
}

/// Names the version that answers.
async fn versioned(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(VERSION_HEADER, HeaderValue::from_static(VERSION));
    response
}

async fn ui(uri: Uri) -> Response {
    let file = UI
        .get_file(uri.path().trim_start_matches('/'))
        .unwrap_or_else(|| {
            UI.get_file("index.html")
                .expect("build requires index.html")
        });
    let content_type = mime_guess::from_path(file.path()).first_or_octet_stream();
    (
        [(header::CONTENT_TYPE, content_type.as_ref())],
        file.contents(),
    )
        .into_response()
}

async fn healthz() -> &'static str {
    "ok\n"
}

async fn api_health() -> Json<Value> {
    Json(json!({"status": "ok"}))
}

async fn api_not_found() -> impl IntoResponse {
    (StatusCode::NOT_FOUND, "API route not found\n")
}

fn problem(status: StatusCode, error: &str, message: impl Into<String>) -> Response {
    (
        status,
        Json(json!({"error": error, "message": message.into()})),
    )
        .into_response()
}

fn not_found() -> Response {
    problem(StatusCode::NOT_FOUND, "not_found", "no such job")
}

fn no_such_take() -> Response {
    problem(StatusCode::NOT_FOUND, "no_such_take", "no such take")
}

/// A job as the API shows it ([`job::card`]).
fn card(job: &Job) -> Json<Value> {
    Json(job::card(job))
}

/// The answer to a change to a job or a take that was not made. `named`: the request named
/// the take in its path.
fn missing(missing: Missing, named: bool) -> Response {
    match missing {
        Missing::NoSuchJob => not_found(),
        Missing::NoSuchTake if named => no_such_take(),
        Missing::NoSuchTake => problem(StatusCode::BAD_REQUEST, "no_such_take", "no such take"),
        Missing::NotMade => problem(
            StatusCode::BAD_REQUEST,
            "not_made",
            "only a take that was made can be chosen",
        ),
        Missing::NotOver => problem(
            StatusCode::CONFLICT,
            "not_over",
            "only a take that failed or was stopped, and has ended, is made again",
        ),
        Missing::NoSuchModel => problem(
            StatusCode::BAD_REQUEST,
            "no_such_model",
            "no model of that name is on offer",
        ),
        Missing::ModelsOfTemplates => problem(
            StatusCode::CONFLICT,
            "models_of_templates",
            "each step of a still of templates is made with the model of its template",
        ),
        Missing::NotVideo => problem(
            StatusCode::BAD_REQUEST,
            "not_video",
            "only a video supports this option",
        ),
        Missing::NotStill => problem(
            StatusCode::BAD_REQUEST,
            "not_still",
            "only a still supports this option",
        ),
        Missing::NotRefinable => problem(
            StatusCode::CONFLICT,
            "not_refinable",
            "this take cannot be refined or upscaled further",
        ),
        Missing::UpscaleNotOffered => problem(
            StatusCode::BAD_REQUEST,
            "upscale_not_offered",
            "video upscaling is not set in the settings",
        ),
        Missing::BackgroundRemovalNotOffered => problem(
            StatusCode::BAD_REQUEST,
            "background_removal_not_offered",
            "still background removal is not set in the settings",
        ),
        Missing::NoSuchUpscalePreset => problem(
            StatusCode::BAD_REQUEST,
            "no_such_upscale_preset",
            "no upscale preset of that name is on offer",
        ),
        Missing::SampleStepsOutOfRange(most) => problem(
            StatusCode::BAD_REQUEST,
            "steps_out_of_range",
            format!("steps is a whole number from 1 to {most}"),
        ),
        Missing::MegapixelsOutOfRange => problem(
            StatusCode::BAD_REQUEST,
            "megapixels_out_of_range",
            "megapixels is outside 0.1 to 2.0",
        ),
        Missing::CountOutOfRange(most) => problem(
            StatusCode::BAD_REQUEST,
            "count_out_of_range",
            format!("count is a whole number from 1 to {most}"),
        ),
        Missing::TooManyBatchTakes(most) => problem(
            StatusCode::BAD_REQUEST,
            "too_many_takes",
            format!("at most {most} takes can be queued at once"),
        ),
        Missing::MilestoneArchived => problem(
            StatusCode::CONFLICT,
            "milestone_archived",
            "a confirmed Storyboard asset cannot be archived",
        ),
        Missing::Storage(message) => problem(StatusCode::INTERNAL_SERVER_ERROR, "storage", message),
    }
}

async fn info(State(desk): State<Arc<Desk>>) -> Json<Value> {
    let video = &desk.config.video;
    let (models, first) = desk.models();
    // no image model: the desk makes videos only, and the page offers no stills
    let stills = desk.image_models();
    // the volume of every model, 0 as well: what the settings were read as
    let models: Vec<Value> = models
        .iter()
        .map(|choice| {
            let mut model = json!(choice);
            model["volume_db"] = choice.volume_db.into();
            model
        })
        .collect();
    let upscale_presets: Vec<Value> = desk
        .config
        .upscale
        .as_ref()
        .map(|u| {
            u.choices
                .iter()
                .map(|c| json!({ "name": c.name, "kind": c.kind }))
                .collect()
        })
        .unwrap_or_default();
    let default_rough_upscale = desk
        .config
        .upscale
        .as_ref()
        .and_then(|u| u.default_preset(true));
    let default_cut_upscale = desk
        .config
        .upscale
        .as_ref()
        .and_then(|u| u.default_preset(false));
    let video_loras: Vec<Value> = video
        .loras
        .iter()
        .map(|lora| json!({ "name": lora.name, "orbit": lora.orbit }))
        .collect();
    Json(json!({
        "models": models,
        "default_model": first.name,
        "image_models": stills.map_or(&[][..], |(models, _)| models),
        "default_image_model": stills.map(|(_, first)| &first.name),
        "max_still_pictures": crate::config::STILL_PICTURES,
        "max_steps": crate::config::STILL_STEPS,
        "max_takes": template::TAKES,
        "seconds": video.seconds,
        "default_seconds": video.default_seconds,
        "video_megapixels": video.megapixels,
        "max_refs": video.max_refs,
        "max_ref_videos": crate::shot::MAX_REF_VIDEOS,
        "fps": crate::shot::FPS,
        "ffmpeg": desk.joins(),
        "upscale": desk.config.upscale.is_some(),
        "still_upscale": desk
            .config
            .image
            .as_ref()
            .is_some_and(|image| image.upscale.is_some()),
        "still_background_removal": desk
            .config
            .image
            .as_ref()
            .is_some_and(|image| image.background_removal.is_some()),
        "upscale_presets": upscale_presets,
        "default_rough_upscale": default_rough_upscale,
        "default_cut_upscale": default_cut_upscale,
        "video_loras": video_loras,
        "controlnet": video.controlnet.is_some(),
        "default_control_strength": video.controlnet.as_ref().map(|c| c.default_strength),
        "ripple": video.ripple.is_some(),
        "voice_studio": desk.voice_studio(),
        "image_desk": desk.image_desk().is_some(),
        "version": VERSION,
    }))
}

fn no_such_label() -> Response {
    problem(StatusCode::NOT_FOUND, "no_such_label", "no such label")
}

/// A label as the API shows it, with the number of jobs under it and the number of
/// finished videos among them.
fn shown(label: &Label, jobs: usize, videos: usize) -> Value {
    json!({
        "id": label.id, "name": label.name, "jobs": jobs, "videos": videos,
    })
}

/// The answer to a change that was not made. `named`: the request named the label in its path.
fn unchanged(unchanged: Unchanged, named: bool) -> Response {
    use label::Refusal as R;
    let (status, error, message) = match unchanged {
        Unchanged::NoSuchJob => return not_found(),
        Unchanged::Template(refusal) => return untemplated(refusal),
        Unchanged::Picture(refused) => return refusal(refused),
        Unchanged::Flow(untaken) => return unflowed(&untaken),
        Unchanged::NoSuchModel => {
            return problem(
                StatusCode::BAD_REQUEST,
                "no_such_model",
                "no image model of that name is on offer",
            );
        }
        Unchanged::Storage(message) => {
            return problem(StatusCode::INTERNAL_SERVER_ERROR, "storage", message);
        }
        Unchanged::Label(R::NoSuchLabel) if named => return no_such_label(),
        Unchanged::Label(R::NoSuchLabel) => {
            (StatusCode::BAD_REQUEST, "no_such_label", "no such label")
        }
        Unchanged::Label(R::NameEmpty) => (
            StatusCode::BAD_REQUEST,
            "name_empty",
            "give the label a name",
        ),
        Unchanged::Label(R::NameTooLong) => (
            StatusCode::BAD_REQUEST,
            "name_too_long",
            "the name is too long",
        ),
        Unchanged::Label(R::NameTaken) => (
            StatusCode::CONFLICT,
            "name_taken",
            "another label has that name",
        ),
        Unchanged::Label(R::DefaultLabel) => (
            StatusCode::CONFLICT,
            "default_label",
            "the default label is never removed",
        ),
        Unchanged::Label(R::NotEmpty) => (
            StatusCode::CONFLICT,
            "not_empty",
            "jobs are still under the label; move or delete them first",
        ),
    };
    problem(status, error, message)
}

/// The answer to a change to a label's templates that was not made.
fn untemplated(refusal: template::Refusal) -> Response {
    use template::Refusal as R;
    let (status, error, message) = match refusal {
        R::NameEmpty => (
            StatusCode::BAD_REQUEST,
            "name_empty",
            "give the template a name".to_owned(),
        ),
        R::NameTooLong => (
            StatusCode::BAD_REQUEST,
            "name_too_long",
            format!("the name is at most {} characters", template::NAME_MAX),
        ),
        R::NameTaken => (
            StatusCode::CONFLICT,
            "template_taken",
            "another template of the label has that name".to_owned(),
        ),
        R::PromptEmpty => (
            StatusCode::BAD_REQUEST,
            "prompt_empty",
            "give the template its prompt".to_owned(),
        ),
        R::PromptTooLong => (
            StatusCode::BAD_REQUEST,
            "prompt_too_long",
            format!("the prompt is at most {} characters", template::PROMPT_MAX),
        ),
        R::Full => (
            StatusCode::CONFLICT,
            "templates_full",
            format!("a label keeps at most {} templates", template::MOST),
        ),
        R::NoSuchTemplate => (
            StatusCode::NOT_FOUND,
            "no_such_template",
            "no such template".to_owned(),
        ),
        R::NoSuchJob => (
            StatusCode::BAD_REQUEST,
            "no_such_job",
            "no job of that id is under the label".to_owned(),
        ),
        R::NotOneStep => (
            StatusCode::CONFLICT,
            "not_one_step",
            "a template is taken from a still of one step with a picture to change".to_owned(),
        ),
        R::NotMade => (
            StatusCode::CONFLICT,
            "not_made",
            "a template is taken from a take that made its still".to_owned(),
        ),
        R::TooManyRefs(most) => (
            StatusCode::BAD_REQUEST,
            "too_many_refs",
            format!("at most {most} reference pictures"),
        ),
        R::NoSuchPicture => (
            StatusCode::NOT_FOUND,
            "no_such_picture",
            "the template has no such picture".to_owned(),
        ),
    };
    problem(status, error, message)
}

/// The answer to a flow of templates that was not kept.
fn unflowed(untaken: &template::Untaken) -> Response {
    use template::Untaken as U;
    let (error, message) = match untaken {
        U::TooMany(most) => ("too_many_steps", format!("at most {most} steps")),
        U::Takes(most) => ("takes_out_of_range", format!("from 1 to {most} takes")),
        U::None | U::NoSuchTemplate | U::NotOffered(_) => {
            ("no_such_template", "no such template".to_owned())
        }
    };
    problem(StatusCode::BAD_REQUEST, error, message)
}

async fn flow(State(desk): State<Arc<Desk>>, Path(id): Path<String>) -> Response {
    match desk.flow(&id) {
        Ok(flow) => Json(flow).into_response(),
        Err(refused) => unchanged(refused, true),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewFlow {
    templates: Vec<String>,
    takes: u32,
}

async fn set_flow(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    Json(new): Json<NewFlow>,
) -> Response {
    let flow = template::Flow {
        templates: new.templates,
        takes: new.takes,
    };
    match desk.set_flow(&id, flow) {
        Ok(flow) => Json(flow).into_response(),
        Err(refused) => unchanged(refused, true),
    }
}

/// The templates of a label as the API shows them, in their order: each with the name of the
/// image model it is made with, and whether that is on offer now.
fn shown_templates(templates: &[Told]) -> Value {
    let shown: Vec<Value> = templates
        .iter()
        .map(|told| {
            let one = &told.template;
            json!({
                "id": one.id, "name": one.name, "prompt": one.text,
                "model": told.model, "offered": told.offered, "refs": one.refs,
            })
        })
        .collect();
    json!({"templates": shown})
}

async fn templates(State(desk): State<Arc<Desk>>, Path(id): Path<String>) -> Response {
    match desk.templates(&id) {
        Ok(templates) => Json(shown_templates(&templates)).into_response(),
        Err(refused) => unchanged(refused, true),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewTemplate {
    /// The job and its take it is taken from.
    job: String,
    take: u32,
    name: String,
    prompt: Option<String>,
    model: Option<String>,
}

async fn add_template(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    Json(new): Json<NewTemplate>,
) -> Response {
    let taking = Taking {
        job: &new.job,
        take: new.take,
        name: &new.name,
        prompt: new.prompt.as_deref(),
        model: new.model.as_deref(),
    };
    match desk.add_template(&id, &taking) {
        Ok((added, templates)) => {
            let mut shown = shown_templates(&templates);
            shown["template"] = added.into();
            (StatusCode::CREATED, Json(shown)).into_response()
        }
        Err(refused) => unchanged(refused, true),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TemplateChange {
    name: Option<String>,
    prompt: Option<String>,
    model: Option<String>,
}

async fn change_template(
    State(desk): State<Arc<Desk>>,
    Path((id, one)): Path<(String, String)>,
    Json(change): Json<TemplateChange>,
) -> Response {
    let changed = desk.change_template(
        &id,
        &one,
        change.name.as_deref(),
        change.prompt.as_deref(),
        change.model.as_deref(),
    );
    match changed {
        Ok(templates) => Json(shown_templates(&templates)).into_response(),
        Err(refused) => unchanged(refused, true),
    }
}

async fn remove_template(
    State(desk): State<Arc<Desk>>,
    Path((id, one)): Path<(String, String)>,
) -> Response {
    match desk.remove_template(&id, &one) {
        Ok(templates) => Json(shown_templates(&templates)).into_response(),
        Err(refused) => unchanged(refused, true),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TemplateOrder {
    templates: Vec<String>,
}

async fn arrange_templates(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    Json(new): Json<TemplateOrder>,
) -> Response {
    match desk.arrange_templates(&id, &new.templates) {
        Ok(templates) => Json(shown_templates(&templates)).into_response(),
        Err(refused) => unchanged(refused, true),
    }
}

/// Adds reference pictures to a template: the `ref` parts of a form, each a file or a picture
/// named as an order names it.
async fn add_template_pictures(
    State(desk): State<Arc<Desk>>,
    Path((id, one)): Path<(String, String)>,
    mut multipart: Multipart,
) -> Response {
    let invalid = |message: String| problem(StatusCode::BAD_REQUEST, "invalid", message);
    let mut form = Form::default();
    loop {
        let part = match multipart.next_field().await {
            Ok(Some(part)) => part,
            Ok(None) => break,
            Err(e) => return invalid(e.to_string()),
        };
        let name = part.name().unwrap_or("").to_owned();
        if name != "ref" {
            return invalid(format!("unknown field {name:?}: a template is given ref"));
        }
        let read = match part.file_name().map(str::to_owned) {
            Some(handed) => match part.bytes().await {
                Ok(bytes) => file_field(&mut form, &name, bytes.to_vec(), handed),
                Err(e) => Err(e.to_string()),
            },
            None => match part.text().await {
                Ok(value) => field(&mut form, &name, &value),
                Err(e) => Err(e.to_string()),
            },
        };
        if let Err(message) = read {
            return invalid(message);
        }
    }
    if form.refs.is_empty() {
        return invalid("no ref: give the template a picture".to_owned());
    }
    match desk.add_template_pictures(&id, &one, form.refs).await {
        Ok(templates) => (StatusCode::CREATED, Json(shown_templates(&templates))).into_response(),
        Err(refused) => unchanged(refused, true),
    }
}

async fn remove_template_picture(
    State(desk): State<Arc<Desk>>,
    Path((id, one, file)): Path<(String, String, String)>,
) -> Response {
    match desk.remove_template_picture(&id, &one, &file) {
        Ok(templates) => Json(shown_templates(&templates)).into_response(),
        Err(refused) => unchanged(refused, true),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PictureOrder {
    refs: Vec<String>,
}

async fn arrange_template_pictures(
    State(desk): State<Arc<Desk>>,
    Path((id, one)): Path<(String, String)>,
    Json(new): Json<PictureOrder>,
) -> Response {
    match desk.arrange_template_pictures(&id, &one, &new.refs) {
        Ok(templates) => Json(shown_templates(&templates)).into_response(),
        Err(refused) => unchanged(refused, true),
    }
}

async fn template_picture(
    State(desk): State<Arc<Desk>>,
    Path((id, one, file)): Path<(String, String, String)>,
    request: Request,
) -> Response {
    match desk.template_picture(&id, &one, &file) {
        Some(path) => serve(path, request).await,
        None => not_found(),
    }
}

async fn labels(State(desk): State<Arc<Desk>>) -> Json<Value> {
    let labels: Vec<Value> = desk
        .labels()
        .iter()
        .map(|(label, jobs, videos)| shown(label, *jobs, *videos))
        .collect();
    Json(json!({"labels": labels}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewLabel {
    name: String,
}

async fn add_label(State(desk): State<Arc<Desk>>, Json(new): Json<NewLabel>) -> Response {
    match desk.add_label(&new.name) {
        Ok(label) => (StatusCode::CREATED, Json(shown(&label, 0, 0))).into_response(),
        Err(refused) => unchanged(refused, false),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LabelChange {
    name: Option<String>,
}

async fn change_label(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    Json(change): Json<LabelChange>,
) -> Response {
    match desk.change_label(&id, change.name.as_deref()) {
        Ok(label) => {
            let (jobs, videos) = desk
                .labels()
                .into_iter()
                .find(|(other, ..)| other.id == label.id)
                .map_or((0, 0), |(_, jobs, videos)| (jobs, videos));
            Json(shown(&label, jobs, videos)).into_response()
        }
        Err(refused) => unchanged(refused, true),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LabelOrder {
    labels: Vec<String>,
}

async fn rearrange_labels(State(desk): State<Arc<Desk>>, Json(new): Json<LabelOrder>) -> Response {
    match desk.rearrange_labels(&new.labels) {
        Ok(list) => {
            let labels: Vec<Value> = list
                .iter()
                .map(|(label, jobs, videos)| shown(label, *jobs, *videos))
                .collect();
            Json(json!({"labels": labels})).into_response()
        }
        Err(refused) => unchanged(refused, false),
    }
}

async fn remove_label(State(desk): State<Arc<Desk>>, Path(id): Path<String>) -> Response {
    match desk.remove_label(&id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(refused) => unchanged(refused, true),
    }
}

/// The answer to an export that did not begin, or whose result was not put away.
fn unstarted(unstarted: Unstarted) -> Response {
    let (error, message) = match unstarted {
        Unstarted::NoSuchLabel => return no_such_label(),
        Unstarted::NoFfmpeg => (
            "no_ffmpeg",
            "ffmpeg and ffprobe were not found when the desk started",
        ),
        Unstarted::NoVideos => ("no_videos", "no video under the label is finished"),
        Unstarted::Running => (
            "export_running",
            "the videos of the label are being joined already",
        ),
    };
    problem(StatusCode::CONFLICT, error, message)
}

fn shown_export(export: Option<&Export>) -> Value {
    json!({"export": export})
}

async fn exported(State(desk): State<Arc<Desk>>, Path(id): Path<String>) -> Response {
    match desk.exported(&id) {
        Some(export) => Json(shown_export(export.as_ref())).into_response(),
        None => no_such_label(),
    }
}

async fn export(State(desk): State<Arc<Desk>>, Path(id): Path<String>) -> Response {
    match desk.export(&id) {
        Ok(export) => (StatusCode::ACCEPTED, Json(shown_export(Some(&export)))).into_response(),
        Err(refused) => unstarted(refused),
    }
}

async fn export_video(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let Some((path, filename)) = desk.export_video(&id) else {
        return problem(
            StatusCode::NOT_FOUND,
            "no_export",
            "no joined export video is ready for this label",
        );
    };
    let mut response = serve(path, request).await;
    if let Ok(value) = HeaderValue::from_str(&content_disposition(&filename)) {
        response
            .headers_mut()
            .insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

fn content_disposition(filename: &str) -> String {
    use std::fmt::Write as _;
    let fallback: String = filename
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let fallback = fallback.trim();
    let fallback = if fallback.is_empty() || fallback == ".mp4" {
        "video-desk.mp4"
    } else {
        fallback
    };
    let mut encoded = String::with_capacity(filename.len());
    for byte in filename.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(*byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    format!("attachment; filename=\"{fallback}\"; filename*=UTF-8''{encoded}")
}

async fn forget_export(State(desk): State<Arc<Desk>>, Path(id): Path<String>) -> Response {
    match desk.forget_export(&id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(refused) => unstarted(refused),
    }
}

#[derive(Deserialize)]
struct Listing {
    label: Option<String>,
}

/// The list that names no label is newest first. The list of a label is in the label's
/// order, and tells which of its jobs are the videos an export joins.
async fn jobs(State(desk): State<Arc<Desk>>, Query(listing): Query<Listing>) -> Response {
    let cards = |jobs: Vec<Job>| jobs.iter().map(job::card).collect::<Vec<Value>>();
    let Some(label) = listing.label else {
        return Json(json!({"jobs": cards(desk.jobs())})).into_response();
    };
    match desk.under(&label) {
        Some((jobs, order)) => Json(json!({
            "jobs": cards(jobs), "videos": order.videos
        }))
        .into_response(),
        None => no_such_label(),
    }
}

async fn arranged(State(desk): State<Arc<Desk>>, Path(id): Path<String>) -> Response {
    match desk.under(&id) {
        Some((_, order)) => Json(order).into_response(),
        None => no_such_label(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewOrder {
    jobs: Vec<String>,
}

async fn rearrange(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    Json(new): Json<NewOrder>,
) -> Response {
    match desk.rearrange(&id, &new.jobs) {
        Ok(order) => Json(order).into_response(),
        Err(refused) => unchanged(refused, true),
    }
}

/// What is changed about a job: what is left out stays as it is.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JobChange {
    /// The id of the label it is put under.
    label: Option<String>,
    /// The number of the take that is its video, or `null` for none.
    #[serde(default)]
    chosen: Chosen,
    /// Whether the job is pinned as a milestone asset of its label.
    milestone: Option<bool>,
    /// Whether the job is manually placed in the label's archive.
    archived: Option<bool>,
    /// Which Storyboard keyframe pair (`[start_id, end_id]`) a video bridges, or `null` to clear.
    #[serde(default)]
    between: BetweenChange,
}

#[derive(Debug, Default, PartialEq, Eq)]
enum BetweenChange {
    #[default]
    Unsaid,
    Set(Option<[String; 2]>),
}

impl<'de> Deserialize<'de> for BetweenChange {
    fn deserialize<D: serde::Deserializer<'de>>(field: D) -> Result<Self, D::Error> {
        Option::<[String; 2]>::deserialize(field).map(Self::Set)
    }
}

/// What a change says of the take a job uses.
#[derive(Debug, Default, PartialEq, Eq)]
enum Chosen {
    /// Nothing: it stays as it is.
    #[default]
    Unsaid,
    /// This take, or with `None` none.
    Take(Option<u32>),
}

impl<'de> Deserialize<'de> for Chosen {
    fn deserialize<D: serde::Deserializer<'de>>(field: D) -> Result<Self, D::Error> {
        Option::<u32>::deserialize(field).map(Self::Take)
    }
}

async fn change_job(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    Json(change): Json<JobChange>,
) -> Response {
    let Some(job) = desk.job(&id) else {
        return not_found();
    };
    // The take is chosen first, where it is looked for and written down in one go: one that
    // cannot be chosen, also one deleted a moment ago, is refused before the job is moved,
    // and a move that is refused takes earlier changes back.
    let before_chosen = job.chosen;
    let before_milestone = job.milestone;
    let before_archived = job.archived;
    let before_between = job.between.clone();
    let mut changed = job;
    let rollback = |desk: &Desk, changed: &Job| {
        if changed.between != before_between {
            let _ = desk.set_between(&id, before_between.clone());
        }
        if changed.milestone != before_milestone {
            let _ = desk.set_milestone(&id, before_milestone);
        }
        if changed.archived != before_archived {
            let _ = desk.set_archived(&id, before_archived);
        }
        if changed.chosen != before_chosen {
            let _ = desk.choose(&id, before_chosen);
        }
    };
    if let Chosen::Take(chosen) = change.chosen {
        match desk.choose(&id, chosen) {
            Ok(job) => changed = job,
            Err(refused) => return missing(refused, false),
        }
    }
    if let Some(milestone) = change.milestone {
        match desk.set_milestone(&id, milestone) {
            Ok(job) => changed = job,
            Err(refused) => {
                rollback(&desk, &changed);
                return missing(refused, false);
            }
        }
    }
    if let Some(archived) = change.archived {
        match desk.set_archived(&id, archived) {
            Ok(job) => changed = job,
            Err(refused) => {
                rollback(&desk, &changed);
                return missing(refused, false);
            }
        }
    }
    if let BetweenChange::Set(between) = change.between {
        match desk.set_between(&id, between) {
            Ok(job) => changed = job,
            Err(refused) => {
                rollback(&desk, &changed);
                return missing(refused, false);
            }
        }
    }
    if let Some(label) = &change.label {
        match desk.relabel(&id, label) {
            Ok(job) => changed = job,
            Err(refused) => {
                rollback(&desk, &changed);
                return unchanged(refused, false);
            }
        }
    }
    card(&changed).into_response()
}

/// What takes are added with: a seed, or none for fresh seeds; and the model they are made
/// with, or one take for each model of a list, or neither for one take made with the job's
/// models. A take that is made again is not added: it goes back in the queue ([`retake`]).
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct NewTake {
    seed: Option<u64>,
    model: Option<String>,
    models: Option<Vec<String>>,
    steps: Option<u32>,
    megapixels: Option<f64>,
    #[serde(default)]
    ref_image_size: RefImageSize,
    count: Option<u32>,
}

impl NewTake {
    /// The takes it asks for, or why it is not understood: it asks for a model in two ways.
    fn asked(self) -> Result<NewTakes, &'static str> {
        let seed = self.seed.map_or(NewSeed::Fresh, NewSeed::Given);
        let models = named(self.model, self.models)?;
        Ok(NewTakes {
            seed,
            models,
            sample_steps: self.steps,
            megapixels: self.megapixels,
            ref_image_size: self.ref_image_size,
            count: self.count.unwrap_or(1),
        })
    }
}

/// The names of the models `model`, one, or `models`, a list of them, name: a take is made
/// with each, in their order. Neither: none.
fn named(model: Option<String>, models: Option<Vec<String>>) -> Result<Vec<String>, &'static str> {
    match (model, models) {
        (Some(_), Some(_)) => Err("one model is named, or a list of them, not both"),
        (None, Some(models)) if models.is_empty() => Err("a list of models names one at least"),
        (None, Some(models)) => Ok(models),
        (Some(model), None) => Ok(vec![model]),
        (None, None) => Ok(Vec::new()),
    }
}

/// Adds takes to a job: one, or one for each model a list names. The body, JSON, may be left
/// out.
async fn add_take(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    body: axum::body::Bytes,
) -> Response {
    let new = if body.iter().all(u8::is_ascii_whitespace) {
        NewTake::default()
    } else {
        match serde_json::from_slice::<NewTake>(&body) {
            Ok(new) => new,
            Err(e) => return problem(StatusCode::BAD_REQUEST, "invalid", e.to_string()),
        }
    };
    let new = match new.asked() {
        Ok(new) => new,
        Err(message) => return problem(StatusCode::BAD_REQUEST, "invalid", message),
    };
    match desk.add_takes(&id, &new) {
        Ok(job) => (StatusCode::CREATED, card(&job)).into_response(),
        Err(refused) => missing(refused, true),
    }
}

/// The number of a take in a path; `None` for one that cannot be.
fn take_in(n: &str) -> Option<u32> {
    desk::take_number(n)
}

async fn cancel_take(
    State(desk): State<Arc<Desk>>,
    Path((id, n)): Path<(String, String)>,
) -> Response {
    let Some(n) = take_in(&n) else {
        return no_such_take();
    };
    match desk.cancel_take(&id, n) {
        Ok(job) => card(&job).into_response(),
        Err(refused) => missing(refused, true),
    }
}

async fn delete_take(
    State(desk): State<Arc<Desk>>,
    Path((id, n)): Path<(String, String)>,
) -> Response {
    let Some(n) = take_in(&n) else {
        return no_such_take();
    };
    match desk.delete_take(&id, n) {
        Ok(left) => deleted(left),
        Err(refused) => missing(refused, true),
    }
}

/// The answer to a deletion: `204` once what was deleted is gone, and `202` with the job
/// while a take of it, under way, is stopped to go once it ends.
fn deleted(left: Option<Job>) -> Response {
    match left {
        None => StatusCode::NO_CONTENT.into_response(),
        Some(job) => (StatusCode::ACCEPTED, card(&job)).into_response(),
    }
}

/// Puts take `n`, which failed or was stopped, back in the queue under its number, with its
/// seed and its models.
async fn retake(State(desk): State<Arc<Desk>>, Path((id, n)): Path<(String, String)>) -> Response {
    let Some(n) = take_in(&n) else {
        return no_such_take();
    };
    match desk.retake(&id, n) {
        Ok(job) => card(&job).into_response(),
        Err(refused) => missing(refused, true),
    }
}

/// Makes take `n` the job's video for good, and deletes every other take of it.
async fn settle(State(desk): State<Arc<Desk>>, Path((id, n)): Path<(String, String)>) -> Response {
    let Some(n) = take_in(&n) else {
        return no_such_take();
    };
    match desk.settle_on(&id, n) {
        Ok(job) => card(&job).into_response(),
        Err(refused) => missing(refused, true),
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RefineRequest {
    steps: Option<u32>,
    #[serde(default)]
    upscale: bool,
    upscale_megapixels: Option<f64>,
    upscale_preset: Option<String>,
}

/// Adds a refined take with the same seed, model and resolution as finished video take `n`,
/// sampled at the model's full default steps (or `steps` when given). When `upscale` is true or
/// `upscale_megapixels` is given, chains upscaling in the same take using `upscale_preset` (or
/// the configured default).
async fn refine_take(
    State(desk): State<Arc<Desk>>,
    Path((id, n)): Path<(String, String)>,
    body: axum::body::Bytes,
) -> Response {
    let Some(n) = take_in(&n) else {
        return no_such_take();
    };
    let req = if body.iter().all(u8::is_ascii_whitespace) {
        RefineRequest::default()
    } else {
        match serde_json::from_slice::<Option<RefineRequest>>(&body) {
            Ok(req) => req.unwrap_or_default(),
            Err(e) => return problem(StatusCode::BAD_REQUEST, "invalid", e.to_string()),
        }
    };
    let upscale = match (req.upscale, req.upscale_megapixels) {
        (true, Some(_)) => {
            return problem(
                StatusCode::BAD_REQUEST,
                "invalid",
                "upscale and upscale_megapixels cannot both be set",
            );
        }
        (true, None) => Some(RefineUpscale::Factor),
        (false, Some(mp)) => Some(RefineUpscale::Megapixels(mp)),
        (false, None) => None,
    };
    match desk.refine(&id, n, req.steps, upscale, req.upscale_preset.as_deref()) {
        Ok(job) => (StatusCode::CREATED, card(&job)).into_response(),
        Err(refused) => missing(refused, true),
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct UpscaleRequest {
    upscale_preset: Option<String>,
}

/// Adds a 2x upscaled take from finished video take `n`, optionally naming a preset from
/// `upscale.choices`.
async fn upscale_take(
    State(desk): State<Arc<Desk>>,
    Path((id, n)): Path<(String, String)>,
    body: axum::body::Bytes,
) -> Response {
    let Some(n) = take_in(&n) else {
        return no_such_take();
    };
    let req = if body.iter().all(u8::is_ascii_whitespace) {
        UpscaleRequest::default()
    } else {
        match serde_json::from_slice::<Option<UpscaleRequest>>(&body) {
            Ok(req) => req.unwrap_or_default(),
            Err(e) => return problem(StatusCode::BAD_REQUEST, "invalid", e.to_string()),
        }
    };
    match desk.upscale(&id, n, req.upscale_preset.as_deref()) {
        Ok(job) => (StatusCode::CREATED, card(&job)).into_response(),
        Err(refused) => missing(refused, true),
    }
}

/// Adds a background-removed cutout take from finished still take `n` (`PramaLLC/BEN3`).
async fn remove_background_take(
    State(desk): State<Arc<Desk>>,
    Path((id, n)): Path<(String, String)>,
) -> Response {
    let Some(n) = take_in(&n) else {
        return no_such_take();
    };
    match desk.remove_background(&id, n) {
        Ok(job) => (StatusCode::CREATED, card(&job)).into_response(),
        Err(refused) => missing(refused, true),
    }
}

/// What a multipart form has been read into so far.
#[derive(Default)]
struct Form {
    kind: Kind,
    instruction: String,
    setting: String,
    raw: bool,
    seconds: Option<u32>,
    auto_seconds: bool,
    shape: Shape,
    background: crate::job::Background,
    seed: Option<u64>,
    first: Option<Source>,
    last: Option<Source>,
    base: Option<Source>,
    refs: Vec<Source>,
    label: Option<String>,
    model: Option<String>,
    /// The models of the takes it is ordered with, one for each: `models` is repeated.
    models: Option<Vec<String>>,
    prompt: Option<String>,
    /// Per-clip prompts for a chained video: `clip_prompt` is repeated in clip order.
    clip_prompts: Vec<String>,
    /// The steps of a still after the first: each `step` begins one with its words, and the
    /// reference pictures after it are its own.
    steps: Vec<OrderStep>,
    /// The ids of the templates an order of templates is made of, in their order:
    /// `templates` is repeated.
    templates: Vec<String>,
    takes: Option<u32>,
    sample_steps: Option<u32>,
    megapixels: Option<f64>,
    ref_image_size: RefImageSize,
    refmods: Vec<String>,
    loras: Vec<String>,
    control_video: Option<MediaSource>,
    control_strength: Option<f64>,
    ref_videos: Vec<MediaSource>,
    ref_video_audios: Vec<bool>,
    bgm: Option<MediaSource>,
    bgm_start: Option<f64>,
    speech: Option<crate::desk::SpeechSource>,
    speech_start: Option<f64>,
    speech_text: Option<String>,
    speech_character: Option<String>,
    speech_voice_id: Option<u64>,
    count: Option<u32>,
    cut: bool,
    between_first: Option<String>,
    between_last: Option<String>,
}

impl Form {
    /// The reference pictures of the step read last: those of the order before any `step`.
    fn refs(&mut self) -> &mut Vec<Source> {
        match self.steps.last_mut() {
            Some(step) => &mut step.refs,
            None => &mut self.refs,
        }
    }
}

/// Places one file of the order form, handed in as `handed`.
fn file_field(form: &mut Form, name: &str, bytes: Vec<u8>, handed: String) -> Result<(), String> {
    match name {
        "control_video" => {
            form.control_video = Some(MediaSource::Upload {
                bytes,
                name: Some(handed),
            });
            return Ok(());
        }
        "ref_video" => {
            form.ref_videos.push(MediaSource::Upload {
                bytes,
                name: Some(handed),
            });
            return Ok(());
        }
        "bgm" => {
            form.bgm = Some(MediaSource::Upload {
                bytes,
                name: Some(handed),
            });
            return Ok(());
        }
        "speech" => {
            form.speech = Some(crate::desk::SpeechSource::Upload {
                bytes,
                name: Some(handed),
            });
            return Ok(());
        }
        _ => {}
    }
    let upload = Source::Upload {
        bytes,
        name: Some(handed),
    };
    match name {
        "first" => form.first = Some(upload),
        "last" => form.last = Some(upload),
        "base" => form.base = Some(upload),
        "ref" => form.refs().push(upload),
        _ => return Err(format!("unknown file field {name:?}")),
    }
    Ok(())
}

/// Places one text field of the order form.
fn field(form: &mut Form, name: &str, value: &str) -> Result<(), String> {
    let bad = || format!("{name}: {value:?} is not understood");
    // a browser sends the line breaks of a form as CR LF: the user typed LF
    let typed = || value.replace("\r\n", "\n");
    match name {
        "kind" => form.kind = Kind::parse(value).ok_or_else(bad)?,
        "instruction" => form.instruction = typed(),
        "setting" => form.setting = typed(),
        "raw" => form.raw = matches!(value, "true" | "1" | "on"),
        "seconds" if value.trim().eq_ignore_ascii_case("auto") => {
            form.auto_seconds = true;
            form.seconds = None;
        }
        "seconds" => {
            form.auto_seconds = false;
            form.seconds = Some(value.parse().map_err(|_| bad())?);
        }
        "shape" => form.shape = Shape::parse(value).ok_or_else(bad)?,
        "background" => {
            form.background = crate::job::Background::parse(value).ok_or_else(bad)?;
        }
        "seed" | "steps" | "megapixels" | "ref_image_size" | "count" | "control_strength"
        | "bgm_start" | "control_video" | "control_video_url" | "ref_video" | "ref_video_url"
        | "ref_video_audio" | "bgm" | "bgm_url" | "speech" | "speech_start" | "speech_text"
        | "speech_character" | "speech_voice_id"
            if value.trim().is_empty() => {}
        "seed" => form.seed = Some(value.trim().parse().map_err(|_| bad())?),
        "first" => form.first = Some(Source::parse(value).ok_or_else(bad)?),
        "last" => form.last = Some(Source::parse(value).ok_or_else(bad)?),
        "base" => form.base = Some(Source::parse(value).ok_or_else(bad)?),
        "ref" => form.refs().push(Source::parse(value).ok_or_else(bad)?),
        "step" => form.steps.push(OrderStep {
            instruction: typed(),
            refs: Vec::new(),
        }),
        "label" => form.label = Some(value.to_owned()),
        "model" => form.model = Some(value.to_owned()),
        "models" => form.models.get_or_insert_default().push(value.to_owned()),
        "prompt" => form.prompt = Some(typed()),
        "clip_prompt" => form.clip_prompts.push(typed()),
        "templates" => form.templates.push(value.to_owned()),
        "takes" => form.takes = Some(value.trim().parse().map_err(|_| bad())?),
        "steps" => form.sample_steps = Some(value.trim().parse().map_err(|_| bad())?),
        "megapixels" => form.megapixels = Some(value.trim().parse().map_err(|_| bad())?),
        "ref_image_size" => {
            form.ref_image_size = RefImageSize::parse(value.trim()).ok_or_else(bad)?;
        }
        "refmod" => {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                form.refmods.push(trimmed.to_owned());
            }
        }
        "lora" => {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                form.loras.push(trimmed.to_owned());
            }
        }
        "control_video" | "control_video_url" | "control_strength" | "ref_video"
        | "ref_video_url" | "ref_video_audio" | "bgm" | "bgm_url" | "bgm_start" | "speech"
        | "speech_start" | "speech_text" | "speech_character" | "speech_voice_id" => {
            media_field(form, name, value, &typed, &bad)?;
        }
        "count" => form.count = Some(value.trim().parse().map_err(|_| bad())?),
        "cut" => form.cut = matches!(value, "true" | "1" | "on"),
        "between_first" => {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                form.between_first = Some(trimmed.to_owned());
            }
        }
        "between_last" => {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                form.between_last = Some(trimmed.to_owned());
            }
        }
        _ => return Err(format!("unknown field {name:?}")),
    }
    Ok(())
}

fn media_field(
    form: &mut Form,
    name: &str,
    value: &str,
    typed: &dyn Fn() -> String,
    bad: &dyn Fn() -> String,
) -> Result<(), String> {
    match name {
        "control_video" | "control_video_url" => {
            form.control_video = Some(MediaSource::parse(value).ok_or_else(bad)?);
        }
        "control_strength" => {
            form.control_strength = Some(value.trim().parse().map_err(|_| bad())?);
        }
        "ref_video" | "ref_video_url" => {
            form.ref_videos
                .push(MediaSource::parse(value).ok_or_else(bad)?);
        }
        "ref_video_audio" => {
            let v = value.trim().to_ascii_lowercase();
            let flag = match v.as_str() {
                "true" | "1" | "on" => true,
                "false" | "0" | "off" => false,
                _ => return Err(bad()),
            };
            form.ref_video_audios.push(flag);
        }
        "bgm" | "bgm_url" => {
            form.bgm = Some(MediaSource::parse(value).ok_or_else(bad)?);
        }
        "bgm_start" => {
            form.bgm_start = Some(value.trim().parse().map_err(|_| bad())?);
        }
        "speech" => {
            form.speech = Some(crate::desk::SpeechSource::parse(value).ok_or_else(bad)?);
        }
        "speech_start" => {
            form.speech_start = Some(value.trim().parse().map_err(|_| bad())?);
        }
        "speech_text" => form.speech_text = Some(typed()),
        "speech_character" => form.speech_character = Some(value.trim().to_owned()),
        "speech_voice_id" => {
            form.speech_voice_id = Some(value.trim().parse().map_err(|_| bad())?);
        }
        _ => return Err(bad()),
    }
    Ok(())
}

fn refusal(refusal: Refusal) -> Response {
    let status = StatusCode::BAD_REQUEST;
    let (error, message, slot) = match refusal {
        Refusal::InstructionEmpty => (
            "instruction_empty",
            "say what the video should show".to_owned(),
            None,
        ),
        Refusal::SettingNotTaken => (
            "setting_not_taken",
            "a setting goes with a video whose prompt the LLM writes, not with a still or a prompt"
                .to_owned(),
            None,
        ),
        Refusal::SecondsNotOffered(seconds) => (
            "seconds_not_offered",
            format!("{seconds} seconds is not on offer"),
            None,
        ),
        Refusal::TooManyRefs(most) => (
            "too_many_refs",
            format!("at most {most} reference pictures"),
            None,
        ),
        Refusal::Picture { slot, message } => ("picture_unusable", message, Some(slot)),
        Refusal::PictureGone { slot, message } => ("picture_gone", message, Some(slot)),
        Refusal::NoSuchLabel => ("no_such_label", "no such label".to_owned(), None),
        Refusal::NoSuchModel => (
            "no_such_model",
            "no model of that name is on offer".to_owned(),
            None,
        ),
        Refusal::StillsNotOffered => (
            "stills_not_offered",
            "the settings name no image model: this desk makes videos only".to_owned(),
            None,
        ),
        Refusal::Misplaced(slot) => (
            "picture_misplaced",
            format!("what is ordered takes no picture as {slot:?}"),
            Some(slot.to_owned()),
        ),
        Refusal::StepsNotOffered => (
            "steps_not_offered",
            "a video is ordered in one step".to_owned(),
            None,
        ),
        Refusal::StepsWorded => (
            "steps_worded",
            "an order of steps has every step worded: it brings no prompt, nor words used as they are"
                .to_owned(),
            None,
        ),
        Refusal::TooManySteps(most) => ("too_many_steps", format!("at most {most} steps"), None),
        Refusal::StepEmpty(step) => (
            "step_empty",
            format!("step {step} says nothing"),
            None,
        ),
        Refusal::StepTooFull { step, most } => (
            "too_many_refs",
            format!("step {step}: at most {most} reference pictures"),
            None,
        ),
        Refusal::Templates(why) => return untemplated_order(why),
        Refusal::ImageDeskNotOffered => return image_desk_not_offered(),
        Refusal::ImageDesk(trouble) => return image_desk_trouble(trouble),
        Refusal::Storage(message) => {
            return problem(StatusCode::INTERNAL_SERVER_ERROR, "storage", message);
        }
        other => refusal_option(&other),
    };
    (
        status,
        Json(json!({"error": error, "message": message, "slot": slot})),
    )
        .into_response()
}

fn refusal_option(refusal: &Refusal) -> (&'static str, String, Option<String>) {
    match refusal {
        Refusal::SampleStepsOutOfRange(most) => (
            "steps_out_of_range",
            format!("steps is a whole number from 1 to {most}"),
            None,
        ),
        Refusal::MegapixelsOutOfRange => (
            "megapixels_out_of_range",
            "megapixels is outside 0.1 to 2.0".to_owned(),
            None,
        ),
        Refusal::VideoOptionsNotOffered => (
            "video_options_not_offered",
            "steps, megapixels and between are offered for videos only".to_owned(),
            None,
        ),
        Refusal::CountOutOfRange(most) => (
            "count_out_of_range",
            format!("count is a whole number from 1 to {most}"),
            None,
        ),
        Refusal::TooManyBatchTakes(most) => (
            "too_many_takes",
            format!("at most {most} takes can be queued at once"),
            None,
        ),
        Refusal::ClipPromptEmpty(clip) => (
            "clip_prompt_empty",
            format!("clip {clip} prompt is empty"),
            None,
        ),
        Refusal::TooManyClips(most) => (
            "too_many_clips",
            format!("at most {most} clip prompts per video"),
            None,
        ),
        Refusal::ClipPromptsConflict => (
            "clip_prompts_conflict",
            "give either prompt or clip_prompt, not both".to_owned(),
            None,
        ),
        Refusal::TooManyRefmods(most) => (
            "too_many_refmods",
            format!("at most {most} RefMods per video"),
            None,
        ),
        Refusal::InvalidRefmod => ("invalid_refmod", "RefMod name is invalid".to_owned(), None),
        Refusal::NoSuchLora(name) => (
            "no_such_lora",
            format!("no video LoRA named {name:?}"),
            None,
        ),
        Refusal::AutoSecondsNeedsLlm => (
            "auto_seconds_needs_llm",
            "seconds=auto requires LLM prompt writing (not raw or given prompts)".to_owned(),
            None,
        ),
        other => refusal_media(other),
    }
}

fn refusal_media(refusal: &Refusal) -> (&'static str, String, Option<String>) {
    match refusal {
        Refusal::ControlNetNotOffered => (
            "controlnet_not_offered",
            "ControlNet is not configured in settings".to_owned(),
            None,
        ),
        Refusal::ControlStrengthOutOfRange => (
            "control_strength_out_of_range",
            "control_strength must be between 0.0 and 2.0".to_owned(),
            None,
        ),
        Refusal::ControlVideoUnusable(message) => (
            "control_video_unusable",
            message.clone(),
            Some("control_video".to_owned()),
        ),
        Refusal::TooManyRefVideos(most) => (
            "too_many_ref_videos",
            format!("at most {most} reference videos per video"),
            Some("ref_video".to_owned()),
        ),
        Refusal::RefVideoUnusable(message) => (
            "ref_video_unusable",
            message.clone(),
            Some("ref_video".to_owned()),
        ),
        Refusal::BgmUnusable(message) => ("bgm_unusable", message.clone(), Some("bgm".to_owned())),
        Refusal::BgmStartOutOfRange => (
            "bgm_start_out_of_range",
            "bgm_start must be a non-negative number of seconds".to_owned(),
            None,
        ),
        Refusal::SpeechUnusable(message) => (
            "speech_unusable",
            message.clone(),
            Some("speech".to_owned()),
        ),
        Refusal::SpeechStartOutOfRange => (
            "speech_start_out_of_range",
            "speech_start must be a non-negative number of seconds".to_owned(),
            None,
        ),
        Refusal::VoiceStudioNotOffered => (
            "voice_studio_not_offered",
            "voice studio is not configured in settings".to_owned(),
            Some("speech".to_owned()),
        ),
        Refusal::NoFfmpegForMedia => (
            "no_ffmpeg",
            "ffmpeg and ffprobe are required for motion control videos and BGM".to_owned(),
            None,
        ),
        _ => unreachable!("handled in refusal"),
    }
}

/// The answer to an order of templates that was not taken.
fn untemplated_order(why: Templated) -> Response {
    let (status, error, message) = match why {
        Templated::Alone => (
            StatusCode::BAD_REQUEST,
            "templates_alone",
            "an order of templates is a still that brings its picture, its label and how many \
             takes, and nothing else"
                .to_owned(),
        ),
        Templated::TakesAlone => (
            StatusCode::BAD_REQUEST,
            "takes_without_templates",
            "how many takes is told for an order of templates alone".to_owned(),
        ),
        Templated::BaseMissing => (
            StatusCode::BAD_REQUEST,
            "base_missing",
            "an order of templates changes a picture: hand it in as base".to_owned(),
        ),
        Templated::NoSuchTemplate => (
            StatusCode::NOT_FOUND,
            "no_such_template",
            "no template of that id is under the label".to_owned(),
        ),
        Templated::NotOffered(name) => (
            StatusCode::BAD_REQUEST,
            "template_not_offered",
            format!("the model of the template {name:?} is not on offer"),
        ),
        Templated::Takes(most) => (
            StatusCode::BAD_REQUEST,
            "takes_out_of_range",
            format!("from 1 to {most} takes"),
        ),
    };
    problem(status, error, message)
}

/// Reads the form an order comes in.
async fn read_order(desk: &Desk, mut multipart: Multipart) -> Result<Order, Response> {
    let invalid = |message: String| problem(StatusCode::BAD_REQUEST, "invalid", message);
    let mut form = Form::default();
    while let Some(part) = multipart
        .next_field()
        .await
        .map_err(|e| invalid(e.to_string()))?
    {
        let name = part.name().unwrap_or("").to_owned();
        if let Some(file) = part.file_name() {
            let handed = file.to_owned();
            let bytes = part.bytes().await.map_err(|e| invalid(e.to_string()))?;
            file_field(&mut form, &name, bytes.to_vec(), handed).map_err(invalid)?;
            continue;
        }
        let value = part.text().await.map_err(|e| invalid(e.to_string()))?;
        field(&mut form, &name, &value).map_err(invalid)?;
    }
    let models = named(form.model, form.models).map_err(|e| invalid(e.to_owned()))?;
    let between = match (form.between_first, form.between_last) {
        (Some(a), Some(b)) => Some([a, b]),
        (None, None) => None,
        _ => {
            return Err(invalid(
                "between_first and between_last must be given together".to_owned(),
            ));
        }
    };
    let auto_seconds = form.auto_seconds
        || (form.seconds.is_none() && (form.control_video.is_some() || form.speech.is_some()));
    let seconds = match form.seconds {
        Some(seconds) => seconds,
        None if form.clip_prompts.len() >= 2 => {
            crate::shot::chain_seconds(form.clip_prompts.len(), form.last.is_some())
        }
        None => desk.config.video.default_seconds,
    };
    Ok(Order {
        kind: form.kind,
        instruction: form.instruction,
        setting: form.setting,
        raw: form.raw,
        seconds,
        auto_seconds,
        shape: form.shape,
        background: form.background,
        seed: form.seed,
        first: form.first,
        last: form.last,
        base: form.base,
        refs: form.refs,
        label: form.label,
        models,
        prompt: form.prompt,
        clip_prompts: form.clip_prompts,
        steps: form.steps,
        templates: form.templates,
        takes: form.takes,
        sample_steps: form.sample_steps,
        megapixels: form.megapixels,
        ref_image_size: form.ref_image_size,
        refmods: form.refmods,
        loras: form.loras,
        control_video: form.control_video,
        ref_videos: form
            .ref_videos
            .into_iter()
            .enumerate()
            .map(|(i, source)| RefVideoOrder {
                source,
                use_audio: form.ref_video_audios.get(i).copied().unwrap_or(false),
            })
            .collect(),
        control_strength: form.control_strength,
        bgm: form.bgm,
        bgm_start: form.bgm_start.unwrap_or(0.0),
        speech: form.speech,
        speech_start: form.speech_start.unwrap_or(0.0),
        speech_meta: crate::desk::SpeechMeta {
            text: form.speech_text,
            character: form.speech_character,
            voice_id: form.speech_voice_id,
        },
        count: form.count.unwrap_or(1),
        cut: form.cut,
        between,
    })
}

async fn list_refmods(State(desk): State<Arc<Desk>>) -> Json<Value> {
    let (available, items) = desk.refmods().await;
    let refmods: Vec<String> = items.iter().map(|i| i.name.clone()).collect();
    Json(json!({"available": available, "refmods": refmods, "items": items}))
}

struct ParsedRefmodForm {
    name: String,
    resolution: u32,
    description: Option<String>,
    auto_describe: Option<bool>,
    create_only: bool,
    refs: Vec<Source>,
}

fn parse_bool_field(field: &str, value: &str) -> Result<bool, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" => Ok(true),
        "0" | "false" | "no" => Ok(false),
        _ => Err(format!("{field}: {value:?} is not understood")),
    }
}

async fn parse_refmod_multipart(mut multipart: Multipart) -> Result<ParsedRefmodForm, String> {
    let mut form = ParsedRefmodForm {
        name: String::new(),
        resolution: 1024,
        description: None,
        auto_describe: None,
        create_only: false,
        refs: Vec::new(),
    };
    while let Some(part) = multipart.next_field().await.map_err(|e| e.to_string())? {
        let field_name = part.name().unwrap_or("").to_owned();
        if let Some(file) = part.file_name() {
            let handed = file.to_owned();
            let bytes = part.bytes().await.map_err(|e| e.to_string())?;
            if field_name != "ref" {
                return Err(format!("unknown file field {field_name:?}"));
            }
            form.refs.push(Source::Upload {
                bytes: bytes.to_vec(),
                name: Some(handed),
            });
            continue;
        }
        let value = part.text().await.map_err(|e| e.to_string())?;
        match field_name.as_str() {
            "name" => form.name = value,
            "description" => form.description = Some(value),
            "resolution" | "auto_describe" | "create_only" if value.trim().is_empty() => {}
            "resolution" => {
                form.resolution = value
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| format!("resolution: {value:?} is not understood"))?;
            }
            "auto_describe" => {
                form.auto_describe = Some(parse_bool_field("auto_describe", &value)?);
            }
            "create_only" => {
                form.create_only = parse_bool_field("create_only", &value)?;
            }
            "ref" => match Source::parse(&value) {
                Some(src) => form.refs.push(src),
                None => return Err(format!("ref: {value:?} is not understood")),
            },
            _ => return Err(format!("unknown field {field_name:?}")),
        }
    }
    Ok(form)
}

async fn create_refmod(State(desk): State<Arc<Desk>>, multipart: Multipart) -> Response {
    let form = match parse_refmod_multipart(multipart).await {
        Ok(form) => form,
        Err(message) => return problem(StatusCode::BAD_REQUEST, "invalid", message),
    };
    match desk
        .create_refmod(
            &form.name,
            form.refs,
            form.resolution,
            form.description.as_deref(),
            form.auto_describe.unwrap_or(true),
            form.create_only,
        )
        .await
    {
        Ok((created, items)) => {
            let refmods: Vec<String> = items.iter().map(|i| i.name.clone()).collect();
            (
                StatusCode::CREATED,
                Json(json!({"name": created, "refmods": refmods, "items": items})),
            )
                .into_response()
        }
        Err(err) => refmod_error(err),
    }
}

async fn rebake_refmod(
    State(desk): State<Arc<Desk>>,
    Path(name): Path<String>,
    multipart: Multipart,
) -> Response {
    let target = name.trim_start_matches('/');
    let form = match parse_refmod_multipart(multipart).await {
        Ok(form) => form,
        Err(message) => return problem(StatusCode::BAD_REQUEST, "invalid", message),
    };
    match desk
        .rebake_refmod(
            target,
            form.refs,
            form.resolution,
            form.description.as_deref(),
            form.auto_describe.unwrap_or(false),
        )
        .await
    {
        Ok((updated, items)) => {
            let refmods: Vec<String> = items.iter().map(|i| i.name.clone()).collect();
            Json(json!({"name": updated, "refmods": refmods, "items": items})).into_response()
        }
        Err(err) => refmod_error(err),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TranslateRefmodRequest {
    text: String,
    #[serde(default)]
    current: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

async fn translate_refmod(
    State(desk): State<Arc<Desk>>,
    Json(body): Json<TranslateRefmodRequest>,
) -> Response {
    if body.text.trim().is_empty() {
        return problem(
            StatusCode::BAD_REQUEST,
            "invalid",
            "translation text is empty".to_owned(),
        );
    }
    match desk
        .translate_refmod_description(&body.text, body.current.as_deref(), body.name.as_deref())
        .await
    {
        Ok(summary) => Json(json!({
            "description": summary.description,
            "ja": summary.ja,
        }))
        .into_response(),
        Err(message) => problem(StatusCode::BAD_GATEWAY, "llm", message),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TranslateCueRequest {
    text: String,
    #[serde(default)]
    context: Option<String>,
}

async fn translate_cue(
    State(desk): State<Arc<Desk>>,
    Json(body): Json<TranslateCueRequest>,
) -> Response {
    if body.text.trim().is_empty() {
        return problem(
            StatusCode::BAD_REQUEST,
            "invalid",
            "cue text is empty".to_owned(),
        );
    }
    match desk
        .translate_cue(&body.text, body.context.as_deref())
        .await
    {
        Ok(cue) => Json(json!({ "cue": cue })).into_response(),
        Err(message) => problem(StatusCode::BAD_GATEWAY, "llm", message),
    }
}

#[derive(Default)]
struct RippleForm {
    anchors: [Option<Source>; 2],
    frames: [Option<u32>; 2],
    times: [Option<f64>; 2],
    note: Option<String>,
    seed: Option<u64>,
}

async fn parse_ripple_multipart(mut multipart: Multipart) -> Result<RippleForm, String> {
    let mut form = RippleForm::default();
    while let Some(part) = multipart.next_field().await.map_err(|e| e.to_string())? {
        let name = part.name().unwrap_or("").to_owned();
        if let Some(handed) = part.file_name().map(str::to_owned) {
            let idx = match name.as_str() {
                "anchor_1" => 0,
                "anchor_2" => 1,
                _ => return Err(format!("unknown file field {name:?}")),
            };
            let bytes = part.bytes().await.map_err(|e| e.to_string())?;
            form.anchors[idx] = Some(Source::Upload {
                bytes: bytes.to_vec(),
                name: Some(handed),
            });
            continue;
        }
        let value = part.text().await.map_err(|e| e.to_string())?;
        let trimmed = value.trim();
        match name.as_str() {
            "anchor_1" | "anchor_2" => {
                let idx = usize::from(name == "anchor_2");
                if !trimmed.is_empty() {
                    let src = Source::parse(trimmed)
                        .ok_or_else(|| format!("{name}: {trimmed:?} is not understood"))?;
                    form.anchors[idx] = Some(src);
                }
            }
            "frame_1" | "frame_2" => {
                let idx = usize::from(name == "frame_2");
                if !trimmed.is_empty() {
                    let f: u32 = trimmed
                        .parse()
                        .map_err(|_| format!("{name}: {trimmed:?} is not understood"))?;
                    form.frames[idx] = Some(f);
                }
            }
            "time_1" | "time_2" => {
                let idx = usize::from(name == "time_2");
                if !trimmed.is_empty() {
                    let t: f64 = trimmed
                        .parse()
                        .map_err(|_| format!("{name}: {trimmed:?} is not understood"))?;
                    if !t.is_finite() || t < 0.0 {
                        return Err(format!("{name}: {trimmed:?} is not understood"));
                    }
                    form.times[idx] = Some(t);
                }
            }
            "note" | "instruction" => {
                if !trimmed.is_empty() {
                    form.note = Some(trimmed.to_owned());
                }
            }
            "seed" => {
                if !trimmed.is_empty() {
                    let s: u64 = trimmed
                        .parse()
                        .map_err(|_| format!("seed: {trimmed:?} is not understood"))?;
                    form.seed = Some(s);
                }
            }
            _ => return Err(format!("unknown field {name:?}")),
        }
    }
    Ok(form)
}

async fn ripple_take(
    State(desk): State<Arc<Desk>>,
    Path((id, n)): Path<(String, u32)>,
    multipart: Multipart,
) -> Response {
    let form = match parse_ripple_multipart(multipart).await {
        Ok(form) => form,
        Err(message) => return problem(StatusCode::BAD_REQUEST, "invalid", message),
    };
    let mut anchors = Vec::new();
    for idx in 0..2 {
        if let Some(source) = form.anchors[idx].clone() {
            anchors.push(crate::desk::RippleAnchorOrder {
                source,
                frame: form.frames[idx],
                time_secs: form.times[idx],
            });
        }
    }
    if anchors.is_empty() {
        return problem(
            StatusCode::BAD_REQUEST,
            "invalid",
            "give at least one edited anchor frame (anchor_1)".to_owned(),
        );
    }
    match desk
        .order_ripple(&id, n, anchors, form.note.as_deref(), form.seed)
        .await
    {
        Ok(job) => (StatusCode::CREATED, card(&job)).into_response(),
        Err(err) => match err {
            crate::desk::RippleRefusal::NotOffered => problem(
                StatusCode::BAD_REQUEST,
                "ripple_not_offered",
                "H3 Ripple is not configured in settings".to_owned(),
            ),
            crate::desk::RippleRefusal::NoSuchJob => not_found(),
            crate::desk::RippleRefusal::NoSuchTake => no_such_take(),
            crate::desk::RippleRefusal::NotVideo => problem(
                StatusCode::BAD_REQUEST,
                "not_video",
                "only finished video takes can be rippled".to_owned(),
            ),
            crate::desk::RippleRefusal::NotDone => problem(
                StatusCode::CONFLICT,
                "not_done",
                "only a finished video take can be rippled".to_owned(),
            ),
            crate::desk::RippleRefusal::Invalid(msg) => {
                problem(StatusCode::BAD_REQUEST, "invalid", msg)
            }
            crate::desk::RippleRefusal::Picture { slot, message } => (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "picture", "message": message, "slot": slot})),
            )
                .into_response(),
            crate::desk::RippleRefusal::PictureGone { slot, message } => (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "picture_gone", "message": message, "slot": slot})),
            )
                .into_response(),
            crate::desk::RippleRefusal::Storage(msg) => {
                problem(StatusCode::INTERNAL_SERVER_ERROR, "storage", msg)
            }
        },
    }
}

async fn describe_refmod(State(desk): State<Arc<Desk>>, multipart: Multipart) -> Response {
    let form = match parse_refmod_multipart(multipart).await {
        Ok(form) => form,
        Err(message) => return problem(StatusCode::BAD_REQUEST, "invalid", message),
    };
    let name = (!form.name.trim().is_empty()).then_some(form.name.as_str());
    match desk.describe_refmod_preview(form.refs, name).await {
        Ok(summary) => Json(json!({
            "description": summary.description,
            "ja": summary.ja,
        }))
        .into_response(),
        Err(err) => refmod_error(err),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CloneRefmodRequest {
    name: String,
    new_name: String,
}

async fn clone_refmod(
    State(desk): State<Arc<Desk>>,
    Json(body): Json<CloneRefmodRequest>,
) -> Response {
    let source = body.name.trim().trim_start_matches('/');
    match desk.clone_refmod(source, &body.new_name).await {
        Ok((created, items)) => {
            let refmods: Vec<String> = items.iter().map(|i| i.name.clone()).collect();
            (
                StatusCode::CREATED,
                Json(json!({"name": created, "refmods": refmods, "items": items})),
            )
                .into_response()
        }
        Err(err) => refmod_error(err),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DecodeRefmodRequest {
    name: String,
}

async fn decode_refmod(
    State(desk): State<Arc<Desk>>,
    Json(body): Json<DecodeRefmodRequest>,
) -> Response {
    let target = body.name.trim().trim_start_matches('/');
    match desk.decode_refmod(target).await {
        Ok((decoded, items)) => {
            let refmods: Vec<String> = items.iter().map(|i| i.name.clone()).collect();
            Json(json!({"name": decoded, "refmods": refmods, "items": items})).into_response()
        }
        Err(err) => refmod_error(err),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PatchRefmod {
    #[serde(default)]
    new_name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    tags: Option<Vec<String>>,
}

async fn update_refmod(
    State(desk): State<Arc<Desk>>,
    Path(name): Path<String>,
    Json(patch): Json<PatchRefmod>,
) -> Response {
    let target = name.trim_start_matches('/');
    let category = match patch.category {
        Some(raw) => match crate::catalog::clean_category(&raw) {
            Some(clean) => Some(clean),
            None => {
                return problem(
                    StatusCode::BAD_REQUEST,
                    "invalid",
                    format!("unknown category: {raw:?}"),
                );
            }
        },
        None => None,
    };
    match desk
        .update_refmod(
            target,
            patch.new_name.as_deref(),
            patch.description.as_deref(),
            category,
            patch.tags,
        )
        .await
    {
        Ok((updated, items)) => {
            let refmods: Vec<String> = items.iter().map(|i| i.name.clone()).collect();
            Json(json!({"name": updated, "refmods": refmods, "items": items})).into_response()
        }
        Err(err) => refmod_manage_error(err),
    }
}

async fn delete_refmod(State(desk): State<Arc<Desk>>, Path(name): Path<String>) -> Response {
    let target = name.trim_start_matches('/');
    match desk.delete_refmod(target).await {
        Ok(items) => {
            let refmods: Vec<String> = items.iter().map(|i| i.name.clone()).collect();
            Json(json!({"refmods": refmods, "items": items})).into_response()
        }
        Err(err) => refmod_manage_error(err),
    }
}

fn refmod_manage_error(err: RefmodManageError) -> Response {
    let (status, error, message) = match err {
        RefmodManageError::BadName => (
            StatusCode::BAD_REQUEST,
            "invalid_refmod",
            "RefMod name must be 1..=64 ASCII letters, digits, _ or -".to_owned(),
        ),
        RefmodManageError::NotAllowed => (
            StatusCode::FORBIDDEN,
            "refmod_not_allowed",
            "RefMod is outside this instance's configured directories".to_owned(),
        ),
        RefmodManageError::NotManaged => (
            StatusCode::BAD_REQUEST,
            "refmod_not_managed",
            "this RefMod cannot be renamed on disk".to_owned(),
        ),
        RefmodManageError::AlreadyExists => (
            StatusCode::CONFLICT,
            "refmod_exists",
            "a RefMod with that name already exists".to_owned(),
        ),
        RefmodManageError::Storage(message) => {
            (StatusCode::INTERNAL_SERVER_ERROR, "storage", message)
        }
    };
    problem(status, error, message)
}

fn refmod_error(err: RefmodCreateError) -> Response {
    let (status, error, message, slot) = match err {
        RefmodCreateError::BadName => (
            StatusCode::BAD_REQUEST,
            "invalid_refmod",
            "name must be 1..=64 ASCII letters, digits, _ or -".to_owned(),
            None,
        ),
        RefmodCreateError::NotAllowed => (
            StatusCode::FORBIDDEN,
            "refmod_not_allowed",
            "RefMod is outside this instance's configured directories".to_owned(),
            None,
        ),
        RefmodCreateError::NotManaged => (
            StatusCode::BAD_REQUEST,
            "refmod_not_managed",
            "this RefMod cannot be overwritten on disk".to_owned(),
            None,
        ),
        RefmodCreateError::AlreadyExists => (
            StatusCode::CONFLICT,
            "refmod_exists",
            "a RefMod with that name already exists".to_owned(),
            None,
        ),
        RefmodCreateError::EmptyImages => (
            StatusCode::BAD_REQUEST,
            "refmod_empty",
            "at least one reference picture is required".to_owned(),
            None,
        ),
        RefmodCreateError::TooManyImages(most) => (
            StatusCode::BAD_REQUEST,
            "too_many_refs",
            format!("at most {most} reference pictures"),
            None,
        ),
        RefmodCreateError::BadResolution => (
            StatusCode::BAD_REQUEST,
            "invalid",
            "resolution must be a multiple of 64 from 256 to 2048".to_owned(),
            None,
        ),
        RefmodCreateError::Picture { slot, message } => (
            StatusCode::BAD_REQUEST,
            "picture_unusable",
            message,
            Some(slot),
        ),
        RefmodCreateError::PictureGone { slot, message } => {
            (StatusCode::BAD_REQUEST, "picture_gone", message, Some(slot))
        }
        RefmodCreateError::Llm(message) => (StatusCode::BAD_GATEWAY, "llm", message, None),
        RefmodCreateError::Comfyui(message) => (StatusCode::BAD_GATEWAY, "comfyui", message, None),
    };
    (
        status,
        Json(json!({"error": error, "message": message, "slot": slot})),
    )
        .into_response()
}

async fn order(State(desk): State<Arc<Desk>>, multipart: Multipart) -> Response {
    let order = match read_order(&desk, multipart).await {
        Ok(order) => order,
        Err(invalid) => return invalid,
    };
    match desk.order(order).await {
        Ok(job) => (StatusCode::CREATED, card(&job)).into_response(),
        Err(refused) => refusal(refused),
    }
}

/// Imports an existing picture (uploaded file or `asset:<id>`) straight into the
/// label as a finished keyframe still (confirmed Storyboard asset by default, or workbench
/// candidate when `milestone=false`), optionally carrying provenance (`source_job`, `source_take`,
/// `source_time`).
async fn import_keyframe(State(desk): State<Arc<Desk>>, mut multipart: Multipart) -> Response {
    let invalid = |message: String| problem(StatusCode::BAD_REQUEST, "invalid", message);
    let mut label: Option<String> = None;
    let mut title: Option<String> = None;
    let mut picture: Option<Source> = None;
    let mut milestone = true;
    let mut source_job: Option<String> = None;
    let mut source_take: Option<u32> = None;
    let mut source_time: Option<f64> = None;
    while let Some(part) = match multipart.next_field().await {
        Ok(part) => part,
        Err(e) => return invalid(e.to_string()),
    } {
        let name = part.name().unwrap_or("").to_owned();
        if let Some(file) = part.file_name() {
            if name != "picture" {
                return invalid(format!("unknown file field {name:?}"));
            }
            let handed = file.to_owned();
            let bytes = match part.bytes().await {
                Ok(bytes) => bytes,
                Err(e) => return invalid(e.to_string()),
            };
            picture = Some(Source::Upload {
                bytes: bytes.to_vec(),
                name: Some(handed),
            });
            continue;
        }
        let value = match part.text().await {
            Ok(value) => value,
            Err(e) => return invalid(e.to_string()),
        };
        match name.as_str() {
            "label" => label = Some(value),
            "title" => title = Some(value),
            "milestone" => match value.trim() {
                "true" | "1" => milestone = true,
                "false" | "0" => milestone = false,
                _ => return invalid(format!("milestone: {value:?} is not understood")),
            },
            "source_job" => {
                let id = value.trim();
                if !job::is_id(id) {
                    return invalid(format!("source_job: {value:?} is not a job id"));
                }
                source_job = Some(id.to_owned());
            }
            "source_take" => {
                let Some(n) = take_in(value.trim()) else {
                    return invalid(format!("source_take: {value:?} is not a take number"));
                };
                source_take = Some(n);
            }
            "source_time" => {
                let Ok(secs) = value.trim().parse::<f64>() else {
                    return invalid(format!("source_time: {value:?} is not a number"));
                };
                if !secs.is_finite() || secs < 0.0 {
                    return invalid(format!("source_time: {value:?} must be non-negative"));
                }
                source_time = Some(secs);
            }
            "picture" => {
                let Some(parsed) = Source::parse(&value) else {
                    return invalid(format!("picture: {value:?} is not understood"));
                };
                picture = Some(parsed);
            }
            _ => return invalid(format!("unknown field {name:?}")),
        }
    }
    let Some(source) = picture else {
        return invalid("picture is required".to_owned());
    };
    let source_frame = match (source_job, source_take, source_time) {
        (Some(job_id), Some(take), time_secs) => Some(job::FrameSource {
            job_id,
            take,
            time_secs,
        }),
        (None, None, None) => None,
        _ => {
            return invalid("source_job and source_take must be given together".to_owned());
        }
    };
    let import = desk::KeyframeImport {
        label,
        source,
        title,
        milestone,
        source_frame,
    };
    match desk.import_keyframe(import).await {
        Ok(job) => (StatusCode::CREATED, card(&job)).into_response(),
        Err(refused) => refusal(refused),
    }
}

async fn cancel(State(desk): State<Arc<Desk>>, Path(id): Path<String>) -> Response {
    match desk.cancel(&id) {
        Some(job) => card(&job).into_response(),
        None => not_found(),
    }
}

async fn delete(State(desk): State<Arc<Desk>>, Path(id): Path<String>) -> Response {
    match desk.delete(&id) {
        Ok(left) => deleted(left),
        Err(refused) => missing(refused, false),
    }
}

async fn serve(path: std::path::PathBuf, request: Request) -> Response {
    match ServeFile::new(path).oneshot(request).await {
        Ok(response) => response.into_response(),
        Err(e) => problem(StatusCode::INTERNAL_SERVER_ERROR, "storage", e.to_string()),
    }
}

/// Serves the file of the take a job uses now. Another take chosen, or this one deleted, puts
/// another file under the same address: no browser keeps it, and what a client was told of
/// the file it had before is no ground for answering that nothing changed.
async fn serve_current(path: std::path::PathBuf, mut request: Request) -> Response {
    unconditional(request.headers_mut());
    let mut response = serve(path, request).await;
    let headers = response.headers_mut();
    headers.remove(header::LAST_MODIFIED);
    headers.remove(header::ETAG);
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// Takes from a request what a client was told of the file it had: whether it changed since,
/// and the part of it that is asked for when that part was of the file it had.
fn unconditional(headers: &mut HeaderMap) {
    if headers.remove(header::IF_RANGE).is_some() {
        headers.remove(header::RANGE);
    }
    for name in [
        header::IF_MODIFIED_SINCE,
        header::IF_NONE_MATCH,
        header::IF_UNMODIFIED_SINCE,
        header::IF_MATCH,
    ] {
        headers.remove(name);
    }
}

/// The video of the take a job uses.
async fn video(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    match desk.made(&id, None, Kind::Video) {
        Some(path) => serve_current(path, request).await,
        None => not_found(),
    }
}

/// The `ControlNet` motion-guide video kept for a job.
async fn control_video(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    match desk.control_file(&id) {
        Some(path) => serve(path, request).await,
        None => not_found(),
    }
}

/// One 24 fps reference video slot (1-based) kept for a job (`GET /api/jobs/{id}/ref-videos/{n}`).
async fn job_ref_video(
    State(desk): State<Arc<Desk>>,
    Path((id, n)): Path<(String, String)>,
    request: Request,
) -> Response {
    let Some(index) = crate::desk::take_number(&n).and_then(|v| usize::try_from(v).ok()) else {
        return not_found();
    };
    match desk.ref_video_file(&id, index) {
        Some(path) => serve(path, request).await,
        None => not_found(),
    }
}

/// The BGM audio track kept for a job.
async fn bgm_audio(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    match desk.bgm_file(&id) {
        Some(path) => serve(path, request).await,
        None => not_found(),
    }
}

/// The locked lip-sync speech audio kept for a job.
async fn speech_audio(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    match desk.speech_file(&id) {
        Some(path) => serve(path, request).await,
        None => not_found(),
    }
}

async fn list_voice_voices(State(desk): State<Arc<Desk>>) -> Json<Value> {
    if !desk.voice_studio() {
        return Json(json!({"available": false, "voices": []}));
    }
    match desk.voice_voices().await {
        Ok(voices) => Json(json!({"available": true, "voices": voices})),
        Err(error) => Json(json!({"available": false, "voices": [], "error": error})),
    }
}

async fn list_voice_generations(State(desk): State<Arc<Desk>>) -> Json<Value> {
    if !desk.voice_studio() {
        return Json(json!({"available": false, "generations": []}));
    }
    match desk.voice_generations().await {
        Ok(generations) => Json(json!({"available": true, "generations": generations})),
        Err(error) => Json(json!({"available": false, "generations": [], "error": error})),
    }
}

async fn proxy_generation_audio(State(desk): State<Arc<Desk>>, Path(id): Path<u64>) -> Response {
    if !desk.voice_studio() {
        return problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "voice_studio_not_offered",
            "voice studio is not configured",
        );
    }
    match desk.voice_generation_audio(id).await {
        Ok(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "audio/wav"),
                (header::CACHE_CONTROL, "private, max-age=3600"),
            ],
            bytes,
        )
            .into_response(),
        Err(msg) => problem(StatusCode::BAD_GATEWAY, "voice_studio_error", msg),
    }
}

async fn proxy_voice_audio(State(desk): State<Arc<Desk>>, Path(id): Path<u64>) -> Response {
    if !desk.voice_studio() {
        return problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "voice_studio_not_offered",
            "voice studio is not configured",
        );
    }
    match desk.voice_voice_audio(id).await {
        Ok(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "audio/wav"),
                (header::CACHE_CONTROL, "private, max-age=3600"),
            ],
            bytes,
        )
            .into_response(),
        Err(msg) => problem(StatusCode::BAD_GATEWAY, "voice_studio_error", msg),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VoiceSpeechBody {
    voice_id: u64,
    text: String,
    #[serde(default)]
    speed: Option<f64>,
    #[serde(default)]
    seed: Option<String>,
}

async fn synthesize_voice_speech(
    State(desk): State<Arc<Desk>>,
    body: Result<Json<VoiceSpeechBody>, axum::extract::rejection::JsonRejection>,
) -> Response {
    if !desk.voice_studio() {
        return problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "voice_studio_not_offered",
            "voice studio is not configured",
        );
    }
    let Json(req) = match body {
        Ok(body) => body,
        Err(err) => return problem(StatusCode::BAD_REQUEST, "invalid", err.body_text()),
    };
    if req.voice_id == 0 {
        return problem(StatusCode::BAD_REQUEST, "invalid", "voice_id is required");
    }
    let text = req.text.trim().to_owned();
    if text.is_empty() {
        return problem(StatusCode::BAD_REQUEST, "invalid", "text is empty");
    }
    let rate = req.speed.unwrap_or(1.0);
    if !(rate.is_finite() && (0.75..=1.5).contains(&rate)) {
        return problem(
            StatusCode::BAD_REQUEST,
            "invalid",
            "speed must be between 0.75 and 1.5",
        );
    }
    let seed = req.seed.unwrap_or_default().trim().to_owned();
    let voice_req = crate::voice::SpeechRequest {
        voice_id: req.voice_id,
        text: text.clone(),
        speed: rate,
        seed,
    };
    match desk.voice_speech(&voice_req).await {
        Ok(generated) => {
            let Some(gen_id) = generated.generation_id else {
                return problem(
                    StatusCode::BAD_GATEWAY,
                    "voice_studio_error",
                    "voice studio did not return X-Generation-Id",
                );
            };
            Json(json!({
                "generation_id": gen_id,
                "seed": generated.seed,
                "audio_url": format!("/api/voice/generations/{gen_id}/audio"),
                "duration_secs": generated.duration_secs,
                "voice_id": req.voice_id,
                "text": text,
            }))
            .into_response()
        }
        Err(msg) => problem(StatusCode::BAD_GATEWAY, "voice_studio_error", msg),
    }
}

/// The answer while `image_desk.url` is not configured.
fn image_desk_not_offered() -> Response {
    problem(
        StatusCode::SERVICE_UNAVAILABLE,
        "image_desk_not_offered",
        "image_desk.url is not configured",
    )
}

/// The answer when image-desk gave nothing to use, with why: the part of the page that asked
/// says so, and the rest goes on.
fn image_desk_trouble(trouble: crate::image_desk::Trouble) -> Response {
    use crate::image_desk::Trouble;
    let (status, error, message) = match trouble {
        Trouble::Unreachable(message) => {
            (StatusCode::BAD_GATEWAY, "image_desk_unreachable", message)
        }
        Trouble::Failed(message) => (StatusCode::BAD_GATEWAY, "image_desk_failed", message),
        Trouble::NotFound(message) => (StatusCode::NOT_FOUND, "image_desk_not_found", message),
        Trouble::Odd(message) => (StatusCode::BAD_GATEWAY, "image_desk_odd", message),
        Trouble::Outdated(message) => (StatusCode::BAD_GATEWAY, "image_desk_outdated", message),
    };
    problem(status, error, message)
}

#[derive(Deserialize)]
struct ShelfQuery {
    before: Option<u64>,
    limit: Option<u32>,
}

/// One page of image-desk's finished pictures that are drawn, newest first.
async fn image_desk_shelf(
    State(desk): State<Arc<Desk>>,
    Query(asked): Query<ShelfQuery>,
) -> Response {
    use crate::image_desk::{PAGE, PAGE_MOST};
    let Some(client) = desk.image_desk() else {
        return image_desk_not_offered();
    };
    let limit = asked.limit.unwrap_or(PAGE).clamp(1, PAGE_MOST);
    match client.shelf(asked.before, limit).await {
        Ok(shelf) => Json(shelf).into_response(),
        Err(trouble) => image_desk_trouble(trouble),
    }
}

/// A finished picture of image-desk, small.
async fn image_desk_small(State(desk): State<Arc<Desk>>, Path(id): Path<u64>) -> Response {
    let Some(client) = desk.image_desk() else {
        return image_desk_not_offered();
    };
    match client.small(id).await {
        Ok(picture) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, picture.kind),
                (header::CACHE_CONTROL, "private, max-age=3600".to_owned()),
            ],
            picture.bytes,
        )
            .into_response(),
        Err(trouble) => image_desk_trouble(trouble),
    }
}

/// The labels of image-desk's album, with how many pictures bear each.
async fn image_desk_labels(State(desk): State<Arc<Desk>>) -> Response {
    let Some(client) = desk.image_desk() else {
        return image_desk_not_offered();
    };
    match client.labels().await {
        Ok(labels) => Json(labels).into_response(),
        Err(trouble) => image_desk_trouble(trouble),
    }
}

#[derive(Deserialize)]
struct AlbumQuery {
    /// The ids of the labels every picture bears, separated by commas.
    labels: Option<String>,
    kind: Option<String>,
    offset: Option<u64>,
    limit: Option<u32>,
}

/// How many pictures of the album a page holds when it is not told, and at most.
const ALBUM_PAGE: u32 = 50;
const ALBUM_PAGE_MOST: u32 = 200;

/// One page of image-desk's album, the last put in first, by its labels and what made them.
async fn image_desk_album(
    State(desk): State<Arc<Desk>>,
    Query(asked): Query<AlbumQuery>,
) -> Response {
    let invalid = |message: String| problem(StatusCode::BAD_REQUEST, "invalid", message);
    let Some(client) = desk.image_desk() else {
        return image_desk_not_offered();
    };
    let labels: Result<Vec<u64>, _> = asked
        .labels
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|one| !one.is_empty())
        .map(str::parse::<u64>)
        .collect();
    let Ok(labels) = labels else {
        return invalid("labels: ids of labels, separated by commas".to_owned());
    };
    let kind = asked.kind.as_deref().filter(|kind| !kind.is_empty());
    if let Some(kind) = kind
        && !matches!(kind, "gacha" | "edit" | "import")
    {
        return invalid(format!("kind: {kind:?} is not gacha, edit or import"));
    }
    let limit = asked.limit.unwrap_or(ALBUM_PAGE).clamp(1, ALBUM_PAGE_MOST);
    match client
        .album(&labels, kind, asked.offset.unwrap_or(0), limit)
        .await
    {
        Ok(album) => Json(album).into_response(),
        Err(trouble) => image_desk_trouble(trouble),
    }
}

/// Hands a picture in to image-desk's inbox (multipart): `picture`, a file the page drew or
/// `asset:<id>` / `still:<id>[/<take>]`; `note`, what is asked of it; and for a frame the page
/// drew, `source_job`, `source_take` and `source_time`. The sender is told by video-desk.
async fn image_desk_inbox(
    State(desk): State<Arc<Desk>>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    use crate::image_desk::{NOTE_MOST, sender_of};
    let invalid = |message: String| problem(StatusCode::BAD_REQUEST, "invalid", message);
    if desk.image_desk().is_none() {
        return image_desk_not_offered();
    }
    let mut picture: Option<Source> = None;
    let mut note = String::new();
    let mut source_job: Option<String> = None;
    let mut source_take: Option<u32> = None;
    let mut source_time: Option<f64> = None;
    while let Some(part) = match multipart.next_field().await {
        Ok(part) => part,
        Err(e) => return invalid(e.to_string()),
    } {
        let name = part.name().unwrap_or("").to_owned();
        if let Some(file) = part.file_name() {
            if name != "picture" {
                return invalid(format!("unknown file field {name:?}"));
            }
            let handed = file.to_owned();
            let bytes = match part.bytes().await {
                Ok(bytes) => bytes,
                Err(e) => return invalid(e.to_string()),
            };
            picture = Some(Source::Upload {
                bytes: bytes.to_vec(),
                name: Some(handed),
            });
            continue;
        }
        let value = match part.text().await {
            Ok(value) => value,
            Err(e) => return invalid(e.to_string()),
        };
        match name.as_str() {
            "note" => value.trim().clone_into(&mut note),
            "source_job" => {
                let id = value.trim();
                if !job::is_id(id) {
                    return invalid(format!("source_job: {value:?} is not a job id"));
                }
                source_job = Some(id.to_owned());
            }
            "source_take" => {
                let Some(n) = take_in(value.trim()) else {
                    return invalid(format!("source_take: {value:?} is not a take number"));
                };
                source_take = Some(n);
            }
            "source_time" => match value.trim().parse::<f64>() {
                Ok(secs) if secs.is_finite() && secs >= 0.0 => source_time = Some(secs),
                _ => return invalid(format!("source_time: {value:?} is no time in seconds")),
            },
            "picture" => {
                let Some(parsed) = Source::parse(&value) else {
                    return invalid(format!("picture: {value:?} is not understood"));
                };
                picture = Some(parsed);
            }
            _ => return invalid(format!("unknown field {name:?}")),
        }
    }
    let Some(source) = picture else {
        return invalid("picture is required".to_owned());
    };
    if note.is_empty() {
        return invalid("note: say what is asked of the picture".to_owned());
    }
    if note.chars().count() > NOTE_MOST {
        return invalid(format!("note: at most {NOTE_MOST} characters"));
    }
    let frame = match (source_job, source_take) {
        (Some(job_id), Some(take)) => Some(job::FrameSource {
            job_id,
            take,
            time_secs: source_time,
        }),
        (None, None) if source_time.is_none() => None,
        _ => return invalid("source_job and source_take must be given together".to_owned()),
    };
    let host = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok());
    match desk
        .deposit_to_image_desk(source, frame.as_ref(), &note, &sender_of(host))
        .await
    {
        Ok(deposited) => (StatusCode::CREATED, Json(deposited)).into_response(),
        Err(refused) => refusal(refused),
    }
}

/// image-desk's characters, the last changed first, each with its pictures in their order.
async fn image_desk_characters(State(desk): State<Arc<Desk>>) -> Response {
    let Some(client) = desk.image_desk() else {
        return image_desk_not_offered();
    };
    match client.characters().await {
        Ok(characters) => Json(json!({"characters": characters})).into_response(),
        Err(trouble) => image_desk_trouble(trouble),
    }
}

/// One character of image-desk.
async fn image_desk_character(State(desk): State<Arc<Desk>>, Path(id): Path<u64>) -> Response {
    let Some(client) = desk.image_desk() else {
        return image_desk_not_offered();
    };
    match client.character(id).await {
        Ok(character) => Json(character).into_response(),
        Err(trouble) => image_desk_trouble(trouble),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageDeskImport {
    /// The ids of image-desk's finished pictures, in the order they go in.
    pictures: Vec<u64>,
    /// The label the copies are kept under.
    #[serde(default)]
    label: Option<String>,
}

/// Copies finished pictures of image-desk into the local asset library: the assets answer in
/// the order of the pictures asked for.
async fn import_from_image_desk(
    State(desk): State<Arc<Desk>>,
    body: Result<Json<ImageDeskImport>, axum::extract::rejection::JsonRejection>,
) -> Response {
    use crate::image_desk::IMPORT_MOST;
    let invalid = |message: String| problem(StatusCode::BAD_REQUEST, "invalid", message);
    let Json(asked) = match body {
        Ok(body) => body,
        Err(err) => return invalid(err.body_text()),
    };
    if asked.pictures.is_empty() {
        return invalid("pictures is empty".to_owned());
    }
    if asked.pictures.len() > IMPORT_MOST {
        return invalid(format!("at most {IMPORT_MOST} pictures at once"));
    }
    if asked.pictures.contains(&0) {
        return invalid("a picture id is a number from 1".to_owned());
    }
    let label = asked
        .label
        .as_deref()
        .map(str::trim)
        .filter(|l| !l.is_empty());
    match desk.import_from_image_desk(&asked.pictures, label).await {
        Ok(assets) => (StatusCode::CREATED, Json(json!({"assets": assets}))).into_response(),
        Err(refused) => refusal(refused),
    }
}

/// The video of one take of a job.
async fn take_video(
    State(desk): State<Arc<Desk>>,
    Path((id, n)): Path<(String, String)>,
    request: Request,
) -> Response {
    match take_in(&n).and_then(|n| desk.made(&id, Some(n), Kind::Video)) {
        Some(path) => serve(path, request).await,
        None => not_found(),
    }
}

/// The still of the take a job uses. With `download` in the query the browser saves it under
/// a name of its own instead of showing it.
async fn still(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    Query(wanted): Query<Wanted>,
    request: Request,
) -> Response {
    let Some(path) = desk.made(&id, None, Kind::Still) else {
        return not_found();
    };
    saved_as(serve_current(path, request).await, &wanted, &id)
}

/// The still of one take of a job, as [`still`] serves the one it uses; it is saved as
/// `<id>-<take>.png`.
async fn take_still(
    State(desk): State<Arc<Desk>>,
    Path((id, n)): Path<(String, String)>,
    Query(wanted): Query<Wanted>,
    request: Request,
) -> Response {
    let Some((n, path)) =
        take_in(&n).and_then(|n| Some((n, desk.made(&id, Some(n), Kind::Still)?)))
    else {
        return not_found();
    };
    saved_as(serve(path, request).await, &wanted, &format!("{id}-{n}"))
}

/// The picture step `k` (from 1) of a still of steps made on the way to the still of one take.
async fn take_midway(
    State(desk): State<Arc<Desk>>,
    Path((id, n, k)): Path<(String, String, String)>,
    request: Request,
) -> Response {
    let k = take_in(&k).and_then(|k| usize::try_from(k).ok());
    match take_in(&n).zip(k).and_then(|(n, k)| desk.midway(&id, n, k)) {
        Some(path) => serve(path, request).await,
        None => not_found(),
    }
}

/// Has the browser save a still as `<name>.png` when the query asks for a download.
fn saved_as(mut response: Response, wanted: &Wanted, name: &str) -> Response {
    if wanted.download.is_some()
        && let Ok(named) = format!("attachment; filename=\"{name}.png\"").parse()
    {
        response
            .headers_mut()
            .insert(header::CONTENT_DISPOSITION, named);
    }
    response
}

#[derive(Deserialize)]
struct Wanted {
    download: Option<String>,
}

async fn picture(
    State(desk): State<Arc<Desk>>,
    Path((id, file)): Path<(String, String)>,
    request: Request,
) -> Response {
    match desk.picture(&id, &file) {
        Some(path) => serve(path, request).await,
        None => not_found(),
    }
}

#[derive(Deserialize)]
struct AssetsQuery {
    label: Option<String>,
    category: Option<String>,
    tag: Option<String>,
    q: Option<String>,
}

async fn assets_list(State(desk): State<Arc<Desk>>, Query(asked): Query<AssetsQuery>) -> Response {
    if let Some(label_id) = asked.label.as_deref()
        && !desk.labels().iter().any(|(label, ..)| label.id == label_id)
    {
        return no_such_label();
    }
    let assets = desk.assets_filtered(
        asked.label.as_deref(),
        asked.category.as_deref(),
        asked.tag.as_deref(),
        asked.q.as_deref(),
    );
    Json(json!({"assets": assets})).into_response()
}

async fn upload_asset(State(desk): State<Arc<Desk>>, mut multipart: Multipart) -> Response {
    let invalid = |message: String| problem(StatusCode::BAD_REQUEST, "invalid", message);
    let mut label: Option<String> = None;
    let mut file: Option<(Vec<u8>, Option<String>)> = None;
    let mut url: Option<String> = None;
    while let Some(part) = match multipart.next_field().await {
        Ok(part) => part,
        Err(e) => return invalid(e.to_string()),
    } {
        let name = part.name().unwrap_or("").to_owned();
        if let Some(handed) = part.file_name().map(str::to_owned) {
            if !matches!(name.as_str(), "file" | "picture") {
                return invalid(format!("unknown file field {name:?}"));
            }
            let bytes = match part.bytes().await {
                Ok(bytes) => bytes,
                Err(e) => return invalid(e.to_string()),
            };
            file = Some((bytes.to_vec(), Some(handed)));
            continue;
        }
        let value = match part.text().await {
            Ok(value) => value,
            Err(e) => return invalid(e.to_string()),
        };
        match name.as_str() {
            "label" => {
                let trimmed = value.trim();
                if !trimmed.is_empty() {
                    label = Some(trimmed.to_owned());
                }
            }
            "url" => {
                let trimmed = value.trim();
                if !trimmed.is_empty() {
                    url = Some(trimmed.to_owned());
                }
            }
            _ => return invalid(format!("unknown field {name:?}")),
        }
    }
    match (file, url) {
        (Some(_), Some(_)) => invalid("give either file or url, not both".to_owned()),
        (Some((bytes, name)), None) => match desk.add_asset(bytes, name, label.as_deref()).await {
            Ok(asset) => (StatusCode::CREATED, Json(asset)).into_response(),
            Err(refused) => refusal(refused),
        },
        (None, Some(remote)) => match desk.add_asset_from_url(&remote, label.as_deref()).await {
            Ok(asset) => (StatusCode::CREATED, Json(asset)).into_response(),
            Err(refused) => refusal(refused),
        },
        (None, None) => invalid("file or url is required".to_owned()),
    }
}

async fn asset_image(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let Some(path) = desk.asset_file(&id, false) else {
        return problem(StatusCode::NOT_FOUND, "not_found", "no such asset");
    };
    let mut response = serve(path, request).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=31536000, immutable"),
    );
    response
}

async fn asset_thumb(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let Some(path) = desk.asset_file(&id, true) else {
        return problem(StatusCode::NOT_FOUND, "not_found", "no such asset");
    };
    let mut response = serve(path, request).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=31536000, immutable"),
    );
    response
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PatchAssetBody {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    tags: Option<Vec<String>>,
    #[serde(default)]
    note: Option<String>,
}

async fn patch_asset(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    Json(body): Json<PatchAssetBody>,
) -> Response {
    let category = match body.category {
        Some(raw) => match crate::catalog::clean_category(&raw) {
            Some(clean) => Some(clean),
            None => {
                return problem(
                    StatusCode::BAD_REQUEST,
                    "invalid",
                    format!("unknown category: {raw:?}"),
                );
            }
        },
        None => None,
    };
    match desk.patch_asset(&id, body.name, category, body.tags, body.note) {
        Ok(Some(asset)) => Json(asset).into_response(),
        Ok(None) => problem(StatusCode::NOT_FOUND, "not_found", "no such asset"),
        Err(message) => problem(StatusCode::INTERNAL_SERVER_ERROR, "storage", message),
    }
}

async fn delete_asset(State(desk): State<Arc<Desk>>, Path(id): Path<String>) -> Response {
    match desk.delete_asset(&id) {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => problem(StatusCode::NOT_FOUND, "not_found", "no such asset"),
        Err(message) => problem(StatusCode::INTERNAL_SERVER_ERROR, "storage", message),
    }
}

#[derive(Deserialize)]
struct CatalogVideosQuery {
    role: Option<String>,
    category: Option<String>,
    tag: Option<String>,
    q: Option<String>,
}

async fn catalog_videos_list(
    State(desk): State<Arc<Desk>>,
    Query(asked): Query<CatalogVideosQuery>,
) -> Response {
    let role = match asked
        .role
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => match crate::catalog::VideoRole::parse(raw) {
            Some(r) => Some(r),
            None => {
                return problem(
                    StatusCode::BAD_REQUEST,
                    "invalid",
                    format!("unknown role: {raw:?}"),
                );
            }
        },
        None => None,
    };
    let filter = crate::catalog::Filter {
        role,
        category: asked.category.as_deref(),
        tag: asked.tag.as_deref(),
        query: asked.q.as_deref(),
    };
    let videos = desk.catalog_videos(&filter);
    Json(json!({"videos": videos})).into_response()
}

struct CatalogUploadForm {
    file: Option<(Vec<u8>, Option<String>)>,
    url: Option<String>,
    name: Option<String>,
    role: crate::catalog::VideoRole,
    category: String,
    tags: Vec<String>,
    note: String,
    recommended_strength: Option<f64>,
    avoid_models: Vec<String>,
}

async fn parse_catalog_upload(mut multipart: Multipart) -> Result<CatalogUploadForm, String> {
    let mut form = CatalogUploadForm {
        file: None,
        url: None,
        name: None,
        role: crate::catalog::VideoRole::Reference,
        category: String::new(),
        tags: Vec::new(),
        note: String::new(),
        recommended_strength: None,
        avoid_models: Vec::new(),
    };
    while let Some(part) = multipart.next_field().await.map_err(|e| e.to_string())? {
        let field_name = part.name().unwrap_or("").to_owned();
        if let Some(handed) = part.file_name().map(str::to_owned) {
            if !matches!(field_name.as_str(), "file" | "video") {
                return Err(format!("unknown file field {field_name:?}"));
            }
            let bytes = part.bytes().await.map_err(|e| e.to_string())?;
            form.file = Some((bytes.to_vec(), Some(handed)));
            continue;
        }
        let value = part.text().await.map_err(|e| e.to_string())?;
        match field_name.as_str() {
            "url" => {
                let t = value.trim();
                if !t.is_empty() {
                    form.url = Some(t.to_owned());
                }
            }
            "name" => {
                let t = value.trim();
                if !t.is_empty() {
                    form.name = Some(t.to_owned());
                }
            }
            "role" => {
                form.role = crate::catalog::VideoRole::parse(&value)
                    .ok_or_else(|| format!("unknown role: {value:?}"))?;
            }
            "category" => form.category = value,
            "tags" | "tag" => {
                if !value.trim().is_empty() {
                    form.tags.push(value);
                }
            }
            "note" => form.note = value,
            "recommended_strength" => {
                let t = value.trim();
                if !t.is_empty() {
                    let parsed = t
                        .parse::<f64>()
                        .map_err(|_| format!("recommended_strength: {value:?} is not a number"))?;
                    form.recommended_strength = Some(parsed);
                }
            }
            "avoid_model" | "avoid_models" => {
                for item in value.split([',', '、']) {
                    let t = item.trim();
                    if !t.is_empty() {
                        form.avoid_models.push(t.to_owned());
                    }
                }
            }
            _ => return Err(format!("unknown field {field_name:?}")),
        }
    }
    Ok(form)
}

async fn upload_catalog_video(State(desk): State<Arc<Desk>>, multipart: Multipart) -> Response {
    let invalid = |message: String| problem(StatusCode::BAD_REQUEST, "invalid", message);
    let form = match parse_catalog_upload(multipart).await {
        Ok(form) => form,
        Err(message) => return invalid(message),
    };
    let source = match (form.file, form.url) {
        (Some(_), Some(_)) => return invalid("give either file or url, not both".to_owned()),
        (Some((bytes, name)), None) => MediaSource::Upload { bytes, name },
        (None, Some(remote)) => MediaSource::Url(remote),
        (None, None) => return invalid("file or url is required".to_owned()),
    };
    let req = NewCatalogVideo {
        source,
        name: form.name,
        role: form.role,
        category: form.category,
        tags: form.tags,
        note: form.note,
        recommended_strength: form.recommended_strength,
        avoid_models: form.avoid_models,
    };
    match desk.add_catalog_video(req).await {
        Ok(video) => (StatusCode::CREATED, Json(video)).into_response(),
        Err(refused) => refusal(refused),
    }
}

async fn catalog_video_media(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let Some(path) = desk.catalog_video_file(&id, false) else {
        return problem(StatusCode::NOT_FOUND, "not_found", "no such catalog video");
    };
    let mut response = serve(path, request).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=31536000, immutable"),
    );
    response
}

async fn catalog_video_thumb(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let Some(path) = desk.catalog_video_file(&id, true) else {
        return problem(StatusCode::NOT_FOUND, "not_found", "no such catalog video");
    };
    let mut response = serve(path, request).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=31536000, immutable"),
    );
    response
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PatchCatalogVideoBody {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    role: Option<String>,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    tags: Option<Vec<String>>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default, deserialize_with = "deserialize_strength_patch")]
    recommended_strength: crate::catalog::StrengthPatch,
    #[serde(default)]
    avoid_models: Option<Vec<String>>,
}

fn deserialize_strength_patch<'de, D>(
    deserializer: D,
) -> Result<crate::catalog::StrengthPatch, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match Option::<f64>::deserialize(deserializer)? {
        Some(v) => crate::catalog::StrengthPatch::Set(v),
        None => crate::catalog::StrengthPatch::Clear,
    })
}

async fn patch_catalog_video(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    Json(body): Json<PatchCatalogVideoBody>,
) -> Response {
    let role = match body.role {
        Some(raw) => match crate::catalog::VideoRole::parse(&raw) {
            Some(r) => Some(r),
            None => {
                return problem(
                    StatusCode::BAD_REQUEST,
                    "invalid",
                    format!("unknown role: {raw:?}"),
                );
            }
        },
        None => None,
    };
    let category = match body.category {
        Some(raw) => match crate::catalog::clean_category(&raw) {
            Some(c) => Some(c),
            None => {
                return problem(
                    StatusCode::BAD_REQUEST,
                    "invalid",
                    format!("unknown category: {raw:?}"),
                );
            }
        },
        None => None,
    };
    let recommended_strength = match body.recommended_strength {
        crate::catalog::StrengthPatch::Set(v) => {
            if let Err(msg) = crate::catalog::validate_strength(Some(v)) {
                return problem(StatusCode::BAD_REQUEST, "invalid", msg);
            }
            crate::catalog::StrengthPatch::Set(v)
        }
        other => other,
    };
    let patch = crate::catalog::VideoPatch {
        name: body.name,
        role,
        category,
        tags: body.tags,
        note: body.note,
        recommended_strength,
        avoid_models: body.avoid_models,
    };
    match desk.patch_catalog_video(&id, patch) {
        Ok(Some(video)) => Json(video).into_response(),
        Ok(None) => problem(StatusCode::NOT_FOUND, "not_found", "no such catalog video"),
        Err(message) => problem(StatusCode::INTERNAL_SERVER_ERROR, "storage", message),
    }
}

async fn delete_catalog_video(State(desk): State<Arc<Desk>>, Path(id): Path<String>) -> Response {
    match desk.delete_catalog_video(&id) {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => problem(StatusCode::NOT_FOUND, "not_found", "no such catalog video"),
        Err(message) => problem(StatusCode::INTERNAL_SERVER_ERROR, "storage", message),
    }
}

/// The answer to a hold that was not put, or not lifted.
fn unheld(unheld: Unheld) -> Response {
    use hold::Refusal as R;
    let (error, message) = match unheld {
        Unheld::Storage(message) => {
            return problem(StatusCode::INTERNAL_SERVER_ERROR, "storage", message);
        }
        Unheld::Refused(R::ByEmpty) => ("by_empty", "say who holds the queue".to_owned()),
        Unheld::Refused(R::ByTooLong) => (
            "by_too_long",
            format!(
                "who holds the queue is named in at most {} characters",
                hold::BY_MAX
            ),
        ),
        Unheld::Refused(R::ReasonEmpty) => ("reason_empty", "say what for".to_owned()),
        Unheld::Refused(R::ReasonTooLong) => (
            "reason_too_long",
            format!("the reason is at most {} characters", hold::REASON_MAX),
        ),
        Unheld::Refused(R::Minutes) => (
            "minutes_invalid",
            format!(
                "minutes is a whole number from 1 to {}, or null for a hold that lasts until it is lifted",
                hold::MOST_MINUTES
            ),
        ),
    };
    problem(StatusCode::BAD_REQUEST, error, message)
}

#[derive(Deserialize)]
struct Waiting {
    wait: Option<String>,
}

/// Where the queue stands; with `wait`, once the desk is idle or after so many seconds.
async fn standing(State(desk): State<Arc<Desk>>, Query(waiting): Query<Waiting>) -> Response {
    let seconds = match waiting.wait.as_deref().map(str::parse::<u64>) {
        None => 0,
        Some(Ok(seconds)) => seconds,
        Some(Err(_)) => {
            return problem(
                StatusCode::BAD_REQUEST,
                "invalid",
                "wait is a whole number of seconds",
            );
        }
    };
    Json(desk.standing_after(hold::wait(seconds)).await).into_response()
}

/// What the queue is held with.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewHold {
    by: String,
    reason: String,
    #[serde(default)]
    minutes: hold::Minutes,
}

async fn hold_queue(State(desk): State<Arc<Desk>>, body: axum::body::Bytes) -> Response {
    let new = match serde_json::from_slice::<NewHold>(&body) {
        Ok(new) => new,
        Err(e) => return problem(StatusCode::BAD_REQUEST, "invalid", e.to_string()),
    };
    match desk.hold(&new.by, &new.reason, &new.minutes) {
        Ok(standing) => Json(standing).into_response(),
        Err(refused) => unheld(refused),
    }
}

#[derive(Deserialize)]
struct Lifting {
    by: Option<String>,
}

async fn resume_queue(State(desk): State<Arc<Desk>>, Query(lifting): Query<Lifting>) -> Response {
    match desk.resume(lifting.by.as_deref()) {
        Ok(standing) => Json(standing).into_response(),
        Err(refused) => unheld(refused),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ui_fallback_serves_index_html_for_client_routes() {
        for path in [
            "/",
            "/labels/default",
            "/labels/default/jobs/job-1",
            "/labels/course/preview",
        ] {
            let response = ui(path.parse().unwrap()).await;
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            assert_eq!(
                response.headers()[header::CONTENT_TYPE],
                "text/html",
                "{path}"
            );
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            assert!(
                body.starts_with(b"<!doctype html>"),
                "{path} returns SPA shell"
            );
        }
    }

    #[test]
    fn what_a_job_uses_now_is_asked_for_without_what_was_told_of_an_earlier_one() {
        let mut asked = HeaderMap::new();
        for (name, value) in [
            ("if-modified-since", "Thu, 26 Nov 2026 10:00:00 GMT"),
            ("if-none-match", "\"a\""),
            ("if-unmodified-since", "Thu, 26 Nov 2026 10:00:00 GMT"),
            ("range", "bytes=100-"),
            ("accept", "*/*"),
        ] {
            asked.insert(name, HeaderValue::from_static(value));
        }
        let mut plain = asked.clone();
        unconditional(&mut plain);
        let mut left: Vec<&str> = plain.keys().map(header::HeaderName::as_str).collect();
        left.sort_unstable();
        assert_eq!(left, ["accept", "range"], "a part of the file it is now");
        asked.insert(
            "if-range",
            HeaderValue::from_static("Thu, 26 Nov 2026 10:00:00 GMT"),
        );
        unconditional(&mut asked);
        let left: Vec<&str> = asked.keys().map(header::HeaderName::as_str).collect();
        assert_eq!(
            left,
            ["accept"],
            "a part of the file it was is the whole file now"
        );
    }

    #[test]
    fn the_text_fields_of_an_order_are_placed() {
        let mut form = Form::default();
        for (name, value) in [
            ("instruction", "猫が振り向く"),
            ("raw", "true"),
            ("seconds", "8"),
            ("shape", "tall"),
            ("seed", " 42 "),
            ("first", "job:20261124-153012-2abc/first.png"),
            ("ref", "asset:0123456789abcdef"),
            ("ref", "job:20261124-153012-2abc/ref1.png"),
            ("label", "20261125-101500-2abc"),
            ("model", "本体 B"),
            ("prompt", "A cat turns its head.\n"),
        ] {
            field(&mut form, name, value).expect(name);
        }
        assert_eq!(form.label.as_deref(), Some("20261125-101500-2abc"));
        assert_eq!(form.model.as_deref(), Some("本体 B"));
        assert_eq!(
            form.prompt.as_deref(),
            Some("A cat turns its head.\n"),
            "as it was sent"
        );
        assert_eq!(form.instruction, "猫が振り向く");
        assert!(form.raw, "raw");
        assert_eq!(form.seconds, Some(8));
        assert_eq!(form.shape, Shape::Tall);
        assert_eq!(form.seed, Some(42));
        assert!(form.first.is_some() && form.last.is_none(), "slots");
        assert_eq!(form.refs.len(), 2, "in the order given");
    }

    #[test]
    fn the_line_breaks_a_browser_sends_are_the_ones_the_user_typed() {
        // a form sent by a browser carries every line break as CR LF
        let mut form = Form::default();
        field(&mut form, "instruction", "猫が振り向く。\r\n一度だけ鳴く。").expect("instruction");
        field(&mut form, "setting", "夕方の海辺。\r\nカメラは引き。").expect("setting");
        assert_eq!(form.setting, "夕方の海辺。\nカメラは引き。");
        field(
            &mut form,
            "prompt",
            "A cat.\r\n\r\nTimeline:\r\n- It turns.\n",
        )
        .expect("prompt");
        assert_eq!(form.instruction, "猫が振り向く。\n一度だけ鳴く。");
        assert_eq!(
            form.prompt.as_deref(),
            Some("A cat.\n\nTimeline:\n- It turns.\n")
        );
    }

    #[test]
    fn the_steps_of_a_still_are_placed_each_with_the_reference_pictures_after_it() {
        let mut form = Form::default();
        let png = || b"a picture".to_vec();
        for (name, value) in [
            ("kind", "still"),
            ("instruction", "猫を白くする"),
            ("ref", "job:20261124-153012-2abc/ref1.png"),
            ("step", "帽子を\r\nかぶせる"),
            ("ref", "asset:0123456789abcdef"),
        ] {
            field(&mut form, name, value).expect(name);
        }
        file_field(&mut form, "ref", png(), "b.png".into()).expect("ref");
        field(&mut form, "step", "背景を夜にする").expect("step");
        assert_eq!(form.instruction, "猫を白くする");
        assert_eq!(form.refs.len(), 1, "the first step's");
        assert_eq!(form.steps.len(), 2);
        assert_eq!(
            form.steps[0].instruction, "帽子を\nかぶせる",
            "as the user typed it"
        );
        assert_eq!(form.steps[0].refs.len(), 2);
        assert_eq!(form.steps[1].instruction, "背景を夜にする");
        assert!(form.steps[1].refs.is_empty());
    }

    #[test]
    fn the_fields_of_a_still_are_placed() {
        let mut form = Form::default();
        assert_eq!(form.kind, Kind::Video, "an order that names no kind");
        for (name, value) in [
            ("kind", "still"),
            ("base", "still:20261124-153012-2abc"),
            ("ref", "job:20261124-153012-2abc/base.png"),
        ] {
            field(&mut form, name, value).expect(name);
        }
        assert_eq!(form.kind, Kind::Still);
        assert_eq!(
            form.base,
            Some(Source::Still {
                id: "20261124-153012-2abc".into(),
                take: None,
            }),
            "the still of an earlier job"
        );
        assert_eq!(form.refs.len(), 1);
        for (name, value) in [
            ("kind", "picture"),
            ("base", "still:../x"),
            ("base", "still:"),
        ] {
            let error = field(&mut form, name, value).expect_err(name);
            assert!(error.contains(name), "{error}");
        }
    }

    #[tokio::test]
    async fn a_picture_that_is_gone_or_unusable_is_told_with_its_slot() {
        let answer = |refused: Refusal| async move {
            let response = refusal(refused);
            let status = response.status();
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .expect("a body");
            let said: Value = serde_json::from_slice(&body).expect("JSON");
            (status, said["error"].clone(), said["slot"].clone())
        };
        assert_eq!(
            answer(Refusal::PictureGone {
                slot: "ref1".into(),
                message: "that picture is gone".into()
            })
            .await,
            (
                StatusCode::BAD_REQUEST,
                json!("picture_gone"),
                json!("ref1")
            )
        );
        assert_eq!(
            answer(Refusal::Picture {
                slot: "base".into(),
                message: "not a picture".into()
            })
            .await,
            (
                StatusCode::BAD_REQUEST,
                json!("picture_unusable"),
                json!("base")
            )
        );
    }

    #[test]
    fn a_change_to_a_job_tells_a_take_that_is_left_out_from_none() {
        let change = |body: Value| serde_json::from_value::<JobChange>(body).map(|c| c.chosen);
        assert_eq!(change(json!({})).ok(), Some(Chosen::Unsaid));
        assert_eq!(change(json!({"label": "x"})).ok(), Some(Chosen::Unsaid));
        assert_eq!(
            change(json!({"chosen": null})).ok(),
            Some(Chosen::Take(None))
        );
        assert_eq!(
            change(json!({"chosen": 3})).ok(),
            Some(Chosen::Take(Some(3)))
        );
        for bad in [
            json!({"chosen": "3"}),
            json!({"chosen": -1}),
            json!({"take": 3}),
        ] {
            assert!(change(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_takes_a_body_asks_for_are_read_and_bodies_that_ask_two_ways_are_refused() {
        let asked = |body: serde_json::Value| {
            serde_json::from_value::<NewTake>(body)
                .map_err(|e| e.to_string())
                .and_then(|new| new.asked().map_err(str::to_owned))
        };
        let names = |names: &[&str]| names.iter().map(|&name| name.to_owned()).collect();
        for (body, seed, models) in [
            (json!({}), NewSeed::Fresh, names(&[])),
            (json!({"seed": 5}), NewSeed::Given(5), names(&[])),
            (
                json!({"model": "本体 B"}),
                NewSeed::Fresh,
                names(&["本体 B"]),
            ),
            (
                json!({"models": ["本体 A", "本体 B", "本体 A"], "seed": 5}),
                NewSeed::Given(5),
                names(&["本体 A", "本体 B", "本体 A"]),
            ),
            (
                json!({"model": "本体 B", "seed": 5}),
                NewSeed::Given(5),
                names(&["本体 B"]),
            ),
        ] {
            assert_eq!(
                asked(body.clone()),
                Ok(NewTakes {
                    seed,
                    models,
                    sample_steps: None,
                    megapixels: None,
                    ref_image_size: RefImageSize::Match,
                    count: 1,
                }),
                "{body}"
            );
        }
        assert_eq!(
            asked(json!({"steps": 2, "megapixels": 0.2, "ref_image_size": "max", "count": 3})),
            Ok(NewTakes {
                seed: NewSeed::Fresh,
                models: Vec::new(),
                sample_steps: Some(2),
                megapixels: Some(0.2),
                ref_image_size: RefImageSize::Max,
                count: 3,
            })
        );
        for bad in [
            // a take is made again under its own number, not added
            json!({"retake": 2}),
            json!({"seed": 5, "retake": 1}),
            json!({"retake": 1, "model": "本体 B"}),
            json!({"retake": 1, "models": ["本体 B"]}),
            json!({"model": "本体 B", "models": ["本体 A"]}),
            json!({"models": []}),
            json!({"models": "本体 B"}),
            json!({"model": 1}),
            json!({"modle": "本体 B"}),
        ] {
            assert!(asked(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_order_names_one_model_or_one_for_each_of_its_takes() {
        let mut form = Form::default();
        for name in ["本体 A", "本体 B", "本体 A"] {
            field(&mut form, "models", name).expect("models");
        }
        assert_eq!(
            named(form.model.take(), form.models.take()),
            Ok(vec!["本体 A".into(), "本体 B".into(), "本体 A".into()]),
            "in the order given, as often as given"
        );
        field(&mut form, "model", "本体 B").expect("model");
        assert_eq!(
            named(form.model.clone(), form.models.clone()),
            Ok(vec!["本体 B".into()])
        );
        field(&mut form, "models", "本体 A").expect("models");
        assert!(named(form.model, form.models).is_err(), "not both");
        assert_eq!(named(None, None), Ok(Vec::new()), "the one offered first");
    }

    #[test]
    fn an_empty_seed_means_a_fresh_one_and_mistakes_are_named() {
        let mut form = Form::default();
        field(&mut form, "seed", "").expect("empty seed");
        assert_eq!(form.seed, None);
        field(&mut form, "raw", "false").expect("raw");
        assert!(!form.raw, "not raw");
        for (name, value) in [
            ("seconds", "five"),
            ("shape", "round"),
            ("seed", "-1"),
            ("first", "/etc/passwd"),
            ("ref", "asset:invalid"),
            ("colour", "red"),
        ] {
            let error = field(&mut form, name, value).expect_err(name);
            assert!(error.contains(name), "{error}");
        }
    }

    #[test]
    fn export_content_disposition_encodes_utf8_filename() {
        let header = content_disposition("モカダンス-20261130-050000.mp4");
        assert!(header.starts_with("attachment; filename=\""));
        assert!(header.contains("filename*=UTF-8''%E3%83%A2%E3%82%AB"));
        assert!(header.ends_with("-20261130-050000.mp4"));
    }

    #[test]
    fn control_video_and_bgm_fields_are_parsed() {
        let mut form = Form::default();
        field(
            &mut form,
            "control_video_url",
            "http://agent-hub:5015/files/threejs/arona_41s.mp4",
        )
        .expect("control_video_url");
        field(&mut form, "control_strength", "1.25").expect("control_strength");
        field(&mut form, "bgm_url", "https://youtu.be/7AijXsmX9i4").expect("bgm_url");
        field(&mut form, "bgm_start", "0.47").expect("bgm_start");
        assert_eq!(
            form.control_video,
            Some(MediaSource::Url(
                "http://agent-hub:5015/files/threejs/arona_41s.mp4".into()
            ))
        );
        assert_eq!(form.control_strength, Some(1.25));
        assert_eq!(
            form.bgm,
            Some(MediaSource::Url("https://youtu.be/7AijXsmX9i4".into()))
        );
        assert_eq!(form.bgm_start, Some(0.47));

        let mut uploaded = Form::default();
        file_field(
            &mut uploaded,
            "control_video",
            b"mp4".to_vec(),
            "guide.mp4".into(),
        )
        .expect("control_video upload");
        file_field(&mut uploaded, "bgm", b"m4a".to_vec(), "song.m4a".into()).expect("bgm upload");
        assert!(matches!(
            uploaded.control_video,
            Some(MediaSource::Upload { .. })
        ));
        assert!(matches!(uploaded.bgm, Some(MediaSource::Upload { .. })));

        let mut empty = Form::default();
        for name in [
            "control_video_url",
            "control_strength",
            "bgm_url",
            "bgm_start",
        ] {
            field(&mut empty, name, "   ").expect(name);
        }
        assert!(empty.control_video.is_none());
        assert!(empty.control_strength.is_none());
        assert!(empty.bgm.is_none());
        assert!(empty.bgm_start.is_none());

        assert!(field(&mut empty, "control_video_url", "/etc/passwd").is_err());
        assert!(field(&mut empty, "bgm_url", "file:///tmp/x.mp3").is_err());
        assert!(field(&mut empty, "control_strength", "abc").is_err());
        assert!(field(&mut empty, "bgm_start", "xyz").is_err());
    }

    #[test]
    fn ref_video_fields_and_catalog_refs_are_parsed() {
        let mut form = Form::default();
        field(&mut form, "ref_video", "catalog:0123456789abcdef").expect("catalog ref");
        field(&mut form, "ref_video_audio", "true").expect("audio true");
        field(
            &mut form,
            "ref_video_url",
            "http://agent-hub:5015/files/motion/turn.mp4",
        )
        .expect("url ref");
        field(&mut form, "ref_video_audio", "false").expect("audio false");
        file_field(
            &mut form,
            "ref_video",
            b"mp4".to_vec(),
            "pose.mp4".to_owned(),
        )
        .expect("upload ref");
        assert_eq!(form.ref_videos.len(), 3, "three reference videos");
        assert_eq!(
            form.ref_videos[0],
            MediaSource::Catalog("0123456789abcdef".into()),
            "catalog id parsed"
        );
        assert_eq!(
            form.ref_videos[1],
            MediaSource::Url("http://agent-hub:5015/files/motion/turn.mp4".into()),
            "url parsed"
        );
        assert!(
            matches!(form.ref_videos[2], MediaSource::Upload { .. }),
            "upload parsed"
        );
        assert_eq!(form.ref_video_audios, vec![true, false], "audio flags");

        let mut bad = Form::default();
        assert!(
            field(&mut bad, "ref_video", "catalog:not-hex").is_err(),
            "invalid catalog id rejected"
        );
        assert!(
            field(&mut bad, "ref_video_audio", "maybe").is_err(),
            "invalid audio flag rejected"
        );
    }

    #[test]
    fn speech_fields_parse_voice_gen_job_upload_and_metadata() {
        let mut form = Form::default();
        field(&mut form, "speech", "voice_gen:42").expect("voice_gen");
        field(&mut form, "speech_start", "0.5").expect("speech_start");
        field(&mut form, "speech_text", "おはようございます").expect("speech_text");
        field(&mut form, "speech_character", "Aoi").expect("speech_character");
        field(&mut form, "speech_voice_id", "3").expect("speech_voice_id");
        assert_eq!(
            form.speech,
            Some(crate::desk::SpeechSource::VoiceGeneration(42))
        );
        assert_eq!(form.speech_start, Some(0.5));
        assert_eq!(form.speech_text.as_deref(), Some("おはようございます"));
        assert_eq!(form.speech_character.as_deref(), Some("Aoi"));
        assert_eq!(form.speech_voice_id, Some(3));

        let mut reuse = Form::default();
        field(
            &mut reuse,
            "speech",
            "job:20261203-010203-abcdef01/speech.wav",
        )
        .expect("job ref");
        assert_eq!(
            reuse.speech,
            Some(crate::desk::SpeechSource::Job {
                id: "20261203-010203-abcdef01".into(),
                file: "speech.wav".into(),
            })
        );

        let mut uploaded = Form::default();
        file_field(&mut uploaded, "speech", b"RIFF".to_vec(), "line.wav".into())
            .expect("speech upload");
        assert!(matches!(
            uploaded.speech,
            Some(crate::desk::SpeechSource::Upload { .. })
        ));

        let mut empty = Form::default();
        for name in [
            "speech",
            "speech_start",
            "speech_text",
            "speech_character",
            "speech_voice_id",
        ] {
            field(&mut empty, name, "   ").expect(name);
        }
        assert!(empty.speech.is_none());
        assert!(field(&mut empty, "speech", "voice_gen:0").is_err());
        assert!(field(&mut empty, "speech", "../etc/passwd").is_err());
        assert!(field(&mut empty, "speech_start", "nan?").is_err());
    }

    #[tokio::test]
    async fn embedded_ui_serves_svg_and_png_favicons_with_expected_content_types() {
        let svg = ui("/favicon.svg".parse().expect("svg uri")).await;
        assert_eq!(svg.status(), StatusCode::OK);
        assert_eq!(
            svg.headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("image/svg+xml")
        );

        let png = ui("/favicon.png".parse().expect("png uri")).await;
        assert_eq!(png.status(), StatusCode::OK, "png favicon served");
        assert_eq!(
            png.headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("image/png"),
            "png content-type"
        );
    }

    async fn ask_app(
        router: Router,
        method: &str,
        uri: &str,
        headers: &[(&str, &str)],
    ) -> Response {
        let mut req = Request::builder().method(method).uri(uri);
        for (name, value) in headers {
            req = req.header(*name, *value);
        }
        router
            .oneshot(req.body(axum::body::Body::empty()).expect("empty body"))
            .await
            .expect("router answers")
    }

    async fn response_text(response: Response) -> String {
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body bytes");
        String::from_utf8(bytes.to_vec()).expect("utf8 body")
    }

    #[tokio::test]
    async fn app_refuses_unknown_hosts_and_sets_framing_headers() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut cfg = crate::config::parse(crate::config::SAMPLE).expect("sample config");
        cfg.hosts.push("desk.example.ts.net".to_owned());
        let desk = Desk::open(cfg, dir.path()).expect("open desk");

        for host in [
            "127.0.0.1:5018",
            "192.168.1.20:5018",
            "[::1]:5018",
            "localhost:5018",
            "desk.example.ts.net",
        ] {
            let res = ask_app(app(desk.clone()), "GET", "/api/info", &[("host", host)]).await;
            assert_eq!(res.status(), StatusCode::OK, "allowed host {host}");
            assert_eq!(
                res.headers()
                    .get(header::X_FRAME_OPTIONS)
                    .and_then(|v| v.to_str().ok()),
                Some("DENY"),
                "x-frame-options on {host}"
            );
            assert_eq!(
                res.headers()
                    .get(header::CONTENT_SECURITY_POLICY)
                    .and_then(|v| v.to_str().ok()),
                Some("frame-ancestors 'none'"),
                "csp frame-ancestors on {host}"
            );
        }

        for (method, path) in [
            ("GET", "/api/info"),
            ("GET", "/"),
            ("POST", "/mcp"),
            ("POST", "/api/jobs/nonexistent/cancel"),
        ] {
            let res = ask_app(
                app(desk.clone()),
                method,
                path,
                &[("host", "rebind.attacker.example:5018")],
            )
            .await;
            assert_eq!(
                res.status(),
                StatusCode::FORBIDDEN,
                "unknown host refused on {method} {path}"
            );
            let body = response_text(res).await;
            assert!(
                body.contains("rebind.attacker.example") && body.contains("hosts"),
                "error explains hosts setting: {body}"
            );
        }

        assert_eq!(
            ask_app(app(desk.clone()), "GET", "/api/info", &[])
                .await
                .status(),
            StatusCode::BAD_REQUEST,
            "missing host"
        );
        assert_eq!(
            ask_app(app(desk.clone()), "GET", "/api/info", &[("host", "a b")])
                .await
                .status(),
            StatusCode::BAD_REQUEST,
            "malformed host"
        );

        let hz = ask_app(
            app(desk.clone()),
            "GET",
            "/healthz",
            &[("host", "anything.example")],
        )
        .await;
        assert_eq!(hz.status(), StatusCode::OK, "healthz answers any host");
        assert_eq!(
            hz.headers()
                .get(header::X_FRAME_OPTIONS)
                .and_then(|v| v.to_str().ok()),
            Some("DENY"),
            "healthz still sets x-frame-options"
        );
    }

    #[tokio::test]
    async fn app_refuses_cross_site_mutations() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cfg = crate::config::parse(crate::config::SAMPLE).expect("sample config");
        let desk = Desk::open(cfg, dir.path()).expect("open desk");

        for (method, path, extra) in [
            (
                "POST",
                "/api/jobs/nonexistent/cancel",
                vec![("origin", "http://evil.example")],
            ),
            (
                "PUT",
                "/api/hold",
                vec![("origin", "http://127.0.0.1:9999")],
            ),
            (
                "DELETE",
                "/api/hold",
                vec![("sec-fetch-site", "cross-site")],
            ),
            ("POST", "/mcp", vec![("origin", "null")]),
        ] {
            let mut headers = vec![("host", "127.0.0.1:5018")];
            headers.extend(extra);
            let res = ask_app(app(desk.clone()), method, path, &headers).await;
            assert_eq!(
                res.status(),
                StatusCode::FORBIDDEN,
                "cross-site {method} {path} refused"
            );
        }

        for headers in [
            vec![
                ("host", "127.0.0.1:5018"),
                ("origin", "http://127.0.0.1:5018"),
                ("sec-fetch-site", "same-origin"),
            ],
            vec![("host", "127.0.0.1:5018")],
        ] {
            let res = ask_app(app(desk.clone()), "DELETE", "/api/hold", &headers).await;
            assert_eq!(
                res.status(),
                StatusCode::OK,
                "legitimate mutation allowed: {headers:?}"
            );
        }
    }
}
