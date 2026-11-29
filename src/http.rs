//! The JSON API and the compiled page.
use crate::{
    depot,
    desk::{
        self, Desk, Export, Missing, NewSeed, NewTakes, Order, OrderStep, RefineUpscale, Refusal,
        Source, Taking, Templated, Told, Unchanged, Unheld, Unlisted, Unstarted,
    },
    hold,
    job::{self, Job, Kind},
    label::{self, Label},
    shot::Shape,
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
use std::{sync::Arc, time::Duration};
use tower::ServiceExt;
use tower_http::{services::ServeFile, trace::TraceLayer};

static UI: include_dir::Dir<'_> = include_dir::include_dir!("$CARGO_MANIFEST_DIR/client/dist");

/// The most one order may carry: a handful of pictures.
const BODY_LIMIT: usize = 128 * 1024 * 1024;
/// The most pictures of the depot the picker lists.
const DEPOT_LIST: usize = 300;
/// The version of video-desk that answers, and whose page it serves.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The header every answer names [`VERSION`] in: a page that is open while another version
/// starts in its place finds out from its next request.
pub const VERSION_HEADER: &str = "x-desk-version";

pub fn app(desk: Arc<Desk>) -> Router {
    let api = Router::new()
        .route("/health", get(api_health))
        .route("/info", get(info))
        .route("/labels", get(labels).post(add_label))
        .route("/labels/order", put(rearrange_labels))
        .route("/labels/{id}", patch(change_label).delete(remove_label))
        .route(
            "/labels/{id}/export",
            get(exported).post(export).delete(forget_export),
        )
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
        .route("/jobs/{id}/takes", post(add_take))
        .route("/jobs/{id}/takes/{n}", axum::routing::delete(delete_take))
        .route("/jobs/{id}/takes/{n}/cancel", post(cancel_take))
        .route("/jobs/{id}/takes/{n}/settle", post(settle))
        .route("/jobs/{id}/takes/{n}/retake", post(retake))
        .route("/jobs/{id}/takes/{n}/refine", post(refine_take))
        .route("/jobs/{id}/takes/{n}/upscale", post(upscale_take))
        .route("/jobs/{id}/takes/{n}/video", get(take_video))
        .route("/jobs/{id}/takes/{n}/still", get(take_still))
        .route("/jobs/{id}/takes/{n}/midway/{k}", get(take_midway))
        .route("/jobs/{id}/pictures/{file}", get(picture))
        .route("/depot/pictures", get(depot_pictures))
        .route("/depot/thumb/{source}/{*path}", get(depot_thumb))
        .route("/hold", get(standing).put(hold_queue).delete(resume_queue))
        .fallback(api_not_found);

    Router::new()
        .route("/healthz", get(healthz))
        .route("/api", axum::routing::any(api_not_found))
        .route("/api/", axum::routing::any(api_not_found))
        .nest("/api", api)
        .merge(crate::mcp::endpoint(&desk))
        .fallback_service(get(ui))
        .layer(axum::middleware::map_response(versioned))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(TraceLayer::new_for_http())
        .with_state(desk)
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
        "fps": crate::shot::FPS,
        "depot": desk.config.depot.is_some(),
        "ffmpeg": desk.joins(),
        "upscale": desk.config.upscale.is_some(),
        "upscale_presets": upscale_presets,
        "default_rough_upscale": default_rough_upscale,
        "default_cut_upscale": default_cut_upscale,
        "version": VERSION,
    }))
}

fn no_such_label() -> Response {
    problem(StatusCode::NOT_FOUND, "no_such_label", "no such label")
}

/// A label as the API shows it, with the number of jobs under it and the number of
/// finished videos among them, and the depot's label it still owes it to make R18 or to rename.
fn shown(desk: &Desk, label: &Label, jobs: usize, videos: usize) -> Value {
    json!({
        "id": label.id, "name": label.name, "r18": label.r18, "jobs": jobs, "videos": videos,
        "depot_mark": desk.depot_mark(label),
        "depot_rename": desk.depot_rename(label),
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
            "the default label is never R18 and is never removed",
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
/// named as an order names it, and after a file the depot item it came from (`ref_depot`).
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
        if !matches!(name.as_str(), "ref" | "ref_depot") {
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
        .map(|(label, jobs, videos)| shown(&desk, label, *jobs, *videos))
        .collect();
    Json(json!({"labels": labels}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewLabel {
    name: String,
    #[serde(default)]
    r18: bool,
}

async fn add_label(State(desk): State<Arc<Desk>>, Json(new): Json<NewLabel>) -> Response {
    match desk.add_label(&new.name, new.r18) {
        Ok(label) => (StatusCode::CREATED, Json(shown(&desk, &label, 0, 0))).into_response(),
        Err(refused) => unchanged(refused, false),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LabelChange {
    name: Option<String>,
    r18: Option<bool>,
}

async fn change_label(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    Json(change): Json<LabelChange>,
) -> Response {
    match desk.change_label(&id, change.name.as_deref(), change.r18) {
        Ok(label) => {
            let (jobs, videos) = desk
                .labels()
                .into_iter()
                .find(|(other, ..)| other.id == label.id)
                .map_or((0, 0), |(_, jobs, videos)| (jobs, videos));
            Json(shown(&desk, &label, jobs, videos)).into_response()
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
                .map(|(label, jobs, videos)| shown(&desk, label, *jobs, *videos))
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
        Unstarted::NoDepot => ("no_depot", "no depot is set"),
        Unstarted::NoFfmpeg => (
            "no_ffmpeg",
            "ffmpeg and ffprobe were not found when the desk started",
        ),
        Unstarted::NoVideos => ("no_videos", "no video under the label is finished"),
        Unstarted::Running => (
            "export_running",
            "the videos of the label are being written already",
        ),
    };
    problem(StatusCode::CONFLICT, error, message)
}

/// An export as the API shows it: the page of the item is one the browser that asks can open.
fn shown_export(export: Option<Export>, headers: &HeaderMap) -> Value {
    let asked = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok());
    let export = export.map(|mut export| {
        export.page = export.page.map(|page| depot::reachable(&page, asked));
        export
    });
    json!({"export": export})
}

async fn exported(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    match desk.exported(&id) {
        Some(export) => Json(shown_export(export, &headers)).into_response(),
        None => no_such_label(),
    }
}

async fn export(
    State(desk): State<Arc<Desk>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    match desk.export(&id) {
        Ok(export) => (
            StatusCode::ACCEPTED,
            Json(shown_export(Some(export), &headers)),
        )
            .into_response(),
        Err(refused) => unstarted(refused),
    }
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

/// What a multipart form has been read into so far.
#[derive(Default)]
struct Form {
    kind: Kind,
    instruction: String,
    setting: String,
    raw: bool,
    seconds: Option<u32>,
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
    count: Option<u32>,
    cut: bool,
    between_first: Option<String>,
    between_last: Option<String>,
    /// The slot of the file that was the part read just before: the depot item it came from
    /// may follow it.
    just_filed: Option<&'static str>,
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
    let upload = Source::Upload {
        bytes,
        name: Some(handed),
        depot: None,
    };
    let slot = match name {
        "first" => {
            form.first = Some(upload);
            "first"
        }
        "last" => {
            form.last = Some(upload);
            "last"
        }
        "base" => {
            form.base = Some(upload);
            "base"
        }
        "ref" => {
            form.refs().push(upload);
            "ref"
        }
        _ => return Err(format!("unknown file field {name:?}")),
    };
    form.just_filed = Some(slot);
    Ok(())
}

/// Gives the file of `slot` that was read just before (`filed`) the depot item `value` it
/// came from (`<source>/<path>`); a `ref` the last reference picture.
fn came_from(form: &mut Form, filed: Option<&str>, slot: &str, value: &str) -> Result<(), String> {
    let name = format!("{slot}_depot");
    let item = match Source::parse(&format!("depot:{value}")) {
        Some(Source::Depot { source, path }) => format!("{source}/{path}"),
        _ => return Err(format!("{name}: {value:?} is not understood")),
    };
    if filed != Some(slot) {
        return Err(format!("{name}: no {slot} file just before it"));
    }
    let file = match slot {
        "first" => form.first.as_mut(),
        "last" => form.last.as_mut(),
        "base" => form.base.as_mut(),
        _ => form.refs().last_mut(),
    };
    if let Some(Source::Upload { depot, .. }) = file {
        *depot = Some(item);
    }
    Ok(())
}

/// Places one text field of the order form.
fn field(form: &mut Form, name: &str, value: &str) -> Result<(), String> {
    let bad = || format!("{name}: {value:?} is not understood");
    // a browser sends the line breaks of a form as CR LF: the user typed LF
    let typed = || value.replace("\r\n", "\n");
    // the file just before is followed by this field only
    let filed = form.just_filed.take();
    match name {
        "kind" => form.kind = Kind::parse(value).ok_or_else(bad)?,
        "instruction" => form.instruction = typed(),
        "setting" => form.setting = typed(),
        "raw" => form.raw = matches!(value, "true" | "1" | "on"),
        "seconds" => form.seconds = Some(value.parse().map_err(|_| bad())?),
        "shape" => form.shape = Shape::parse(value).ok_or_else(bad)?,
        "background" => {
            form.background = crate::job::Background::parse(value).ok_or_else(bad)?;
        }
        "seed" | "steps" | "megapixels" | "count" if value.trim().is_empty() => {}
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
        "first_depot" | "last_depot" | "base_depot" | "ref_depot" => {
            let slot = name.trim_end_matches("_depot");
            came_from(form, filed, slot, value)?;
        }
        _ => return Err(format!("unknown field {name:?}")),
    }
    Ok(())
}

fn refusal(refusal: Refusal) -> Response {
    let mut status = StatusCode::BAD_REQUEST;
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
        Refusal::DepotUnavailable { slot, message } => {
            status = StatusCode::BAD_GATEWAY;
            ("depot_unavailable", message, Some(slot))
        }
        Refusal::LabelZoned { slot } => (
            "label_zoned",
            "the pictures of an R18 label are not used under an ordinary one".to_owned(),
            Some(slot),
        ),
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
        count: form.count.unwrap_or(1),
        cut: form.cut,
        between,
    })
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

/// Imports an existing picture (uploaded file or `depot:<source>/<path>`) straight into the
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
                depot: None,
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

/// The pictures of the depot's list, newest first, with what the picker shows.
#[must_use]
pub fn pictures_of(items: &Value) -> Vec<Value> {
    let mut pictures: Vec<&Value> = items["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["kind"] == "image" && item["trashed_ms"].is_null())
        .collect();
    pictures.sort_by_key(|item| std::cmp::Reverse(item["modified_ms"].as_u64().unwrap_or(0)));
    pictures
        .into_iter()
        .take(DEPOT_LIST)
        .map(|item| {
            json!({
                "source": item["source"],
                "path": item["path"],
                "title": item["title"],
                "labels": item["labels"],
                "width": item["width"],
                "height": item["height"],
            })
        })
        .collect()
}

fn depot_unavailable(message: String) -> Response {
    problem(StatusCode::BAD_GATEWAY, "depot_unavailable", message)
}

/// The answer when the settings name no depot.
fn no_depot() -> Response {
    problem(StatusCode::NOT_FOUND, "no_depot", "no depot is set")
}

/// Asks the depot; any answer it gives.
async fn ask_depot(url: reqwest::Url) -> Result<reqwest::Response, Response> {
    reqwest::Client::new()
        .get(url)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| depot_unavailable(e.to_string()))
}

async fn depot(desk: &Desk, segments: &[&str]) -> Result<reqwest::Response, Response> {
    let mut url = reqwest::Url::parse(desk.config.depot.as_deref().ok_or_else(no_depot)?)
        .map_err(|e| depot_unavailable(e.to_string()))?;
    url.path_segments_mut()
        .map_err(|()| depot_unavailable("the depot URL cannot hold a path".into()))?
        .extend(segments);
    let response = ask_depot(url).await?;
    if response.status().is_success() {
        Ok(response)
    } else {
        Err(depot_unavailable(format!("HTTP {}", response.status())))
    }
}

/// What a list of the depot's pictures is asked for: those under the depot's label that has
/// the name of label `label`, when it is given, by a page that is under label `from`.
#[derive(Deserialize)]
struct Labelled {
    label: Option<String>,
    from: Option<String>,
}

/// The pictures of the depot's label `name`; none when the depot has no such label, or when
/// it is R18 there and `r18`, which says whether the label it is listed for is, is not.
async fn labelled_pictures(desk: &Desk, name: &str, r18: bool) -> Result<Value, Response> {
    let base = desk.config.depot.as_deref().ok_or_else(no_depot)?;
    let none = json!({"items": []});
    if !r18 {
        // an ordinary label lists no picture of the depot's zone
        let labels = depot(desk, &["api", "labels"]).await?;
        let labels: Value = labels
            .json()
            .await
            .map_err(|e| depot_unavailable(e.to_string()))?;
        if depot::zoned(&labels, name) != Some(false) {
            return Ok(none);
        }
    }
    let response = ask_depot(depot::items_url(base, name).map_err(depot_unavailable)?).await?;
    match response.status() {
        reqwest::StatusCode::NOT_FOUND => Ok(none),
        status if status.is_success() => response
            .json()
            .await
            .map_err(|e| depot_unavailable(e.to_string())),
        status => Err(depot_unavailable(format!("HTTP {status}"))),
    }
}

async fn depot_pictures(State(desk): State<Arc<Desk>>, Query(asked): Query<Labelled>) -> Response {
    let items = match asked.label {
        None => match depot(&desk, &["api", "items"]).await {
            Ok(response) => response
                .json::<Value>()
                .await
                .map_err(|e| depot_unavailable(e.to_string())),
            Err(problem) => Err(problem),
        },
        Some(label) => match desk.depot_label(&label, asked.from.as_deref()) {
            Ok((name, r18)) => labelled_pictures(&desk, &depot::label_name(&name), r18).await,
            Err(Unlisted::NoSuchLabel) => Err(no_such_label()),
            Err(Unlisted::Zoned) => Err(problem(
                StatusCode::BAD_REQUEST,
                "label_zoned",
                "the pictures of an R18 label are not listed under an ordinary one",
            )),
        },
    };
    match items {
        Ok(items) => Json(json!({"pictures": pictures_of(&items)})).into_response(),
        Err(problem) => problem,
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

async fn depot_thumb(
    State(desk): State<Arc<Desk>>,
    Path((source, path)): Path<(String, String)>,
) -> Response {
    let mut segments = vec!["thumbs", source.as_str()];
    segments.extend(path.split('/'));
    if segments.iter().any(|part| matches!(*part, "" | "." | "..")) {
        return not_found();
    }
    let response = match depot(&desk, &segments).await {
        Ok(response) => response,
        Err(problem) => return problem,
    };
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("image/jpeg")
        .to_owned();
    match response.bytes().await {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, content_type),
                (header::CACHE_CONTROL, "private, max-age=3600".to_owned()),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => problem(StatusCode::BAD_GATEWAY, "depot_unavailable", e.to_string()),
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
            ("ref", "depot:comfyui/a.png"),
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
            ("ref", "depot:comfyui/hat.png"),
        ] {
            field(&mut form, name, value).expect(name);
        }
        file_field(&mut form, "ref", png(), "b.png".into()).expect("ref");
        field(&mut form, "ref_depot", "video-desk/refs/b-0123abcd.png").expect("ref_depot");
        field(&mut form, "step", "背景を夜にする").expect("step");
        assert_eq!(form.instruction, "猫を白くする");
        assert_eq!(form.refs.len(), 1, "the first step's");
        assert_eq!(form.steps.len(), 2);
        assert_eq!(
            form.steps[0].instruction, "帽子を\nかぶせる",
            "as the user typed it"
        );
        assert_eq!(form.steps[0].refs.len(), 2);
        assert_eq!(
            came_from(form.steps[0].refs.last()),
            Some("video-desk/refs/b-0123abcd.png"),
            "the reference picture just before it, of its step"
        );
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

    /// The depot item the picture of `source` names, where it is a file that was handed in.
    fn came_from(source: Option<&Source>) -> Option<&str> {
        match source {
            Some(Source::Upload { depot, .. }) => depot.as_deref(),
            _ => None,
        }
    }

    #[test]
    fn a_file_names_the_depot_item_it_came_from_right_after_it() {
        let mut form = Form::default();
        let png = || b"a picture".to_vec();
        file_field(&mut form, "first", png(), "始め.png".into()).expect("first");
        field(&mut form, "first_depot", "threejs/office.png").expect("first_depot");
        file_field(&mut form, "last", png(), "終わり.png".into()).expect("last");
        file_field(&mut form, "ref", png(), "a.png".into()).expect("ref");
        file_field(&mut form, "ref", png(), "b.png".into()).expect("ref");
        field(&mut form, "ref_depot", "video-desk/refs/b-0123abcd.png").expect("ref_depot");
        file_field(&mut form, "ref", png(), "c.png".into()).expect("ref");
        assert_eq!(came_from(form.first.as_ref()), Some("threejs/office.png"));
        assert_eq!(came_from(form.last.as_ref()), None, "a file of its own");
        let refs: Vec<Option<&str>> = form.refs.iter().map(|r| came_from(Some(r))).collect();
        assert_eq!(
            refs,
            [None, Some("video-desk/refs/b-0123abcd.png"), None],
            "the reference picture just before it"
        );
        assert!(
            matches!(&form.first, Some(Source::Upload { name, .. }) if name.as_deref() == Some("始め.png")),
            "the name it was handed in as"
        );
        let mut still = Form::default();
        file_field(&mut still, "base", png(), "元.png".into()).expect("base");
        field(&mut still, "base_depot", "comfyui/a.png").expect("base_depot");
        assert_eq!(came_from(still.base.as_ref()), Some("comfyui/a.png"));
    }

    #[test]
    fn a_depot_item_that_follows_no_file_of_its_slot_or_cannot_be_read_is_refused() {
        let png = || b"a picture".to_vec();
        let refused = |steps: &[(&str, &str)], name: &str, value: &str| {
            let mut form = Form::default();
            for (step, value) in steps {
                if value.is_empty() {
                    file_field(&mut form, step, png(), "a.png".into()).expect(step);
                } else {
                    field(&mut form, step, value).expect(step);
                }
            }
            let error = field(&mut form, name, value).expect_err(name);
            assert!(error.contains(name), "{error}");
        };
        let item = "threejs/office.png";
        refused(&[], "first_depot", item);
        refused(&[("first", "depot:threejs/a.png")], "first_depot", item);
        refused(&[("first", ""), ("instruction", "猫")], "first_depot", item);
        refused(&[("first", "")], "ref_depot", item);
        refused(&[("ref", "")], "first_depot", item);
        refused(&[("ref", ""), ("ref_depot", item)], "ref_depot", item);
        for bad in [
            "office.png",
            "threejs/",
            "/office.png",
            "threejs/../x.png",
            "a//b.png",
        ] {
            refused(&[("ref", "")], "ref_depot", bad);
        }
    }

    #[tokio::test]
    async fn a_picture_that_is_gone_or_out_of_reach_is_told_with_its_slot() {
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
            answer(Refusal::DepotUnavailable {
                slot: "first".into(),
                message: "the depot did not answer".into()
            })
            .await,
            (
                StatusCode::BAD_GATEWAY,
                json!("depot_unavailable"),
                json!("first")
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
                    count: 1,
                }),
                "{body}"
            );
        }
        assert_eq!(
            asked(json!({"steps": 2, "megapixels": 0.2, "count": 3})),
            Ok(NewTakes {
                seed: NewSeed::Fresh,
                models: Vec::new(),
                sample_steps: Some(2),
                megapixels: Some(0.2),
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
            ("ref", "depot:x/../y.png"),
            ("colour", "red"),
        ] {
            let error = field(&mut form, name, value).expect_err(name);
            assert!(error.contains(name), "{error}");
        }
    }

    #[test]
    fn the_picker_lists_the_depots_pictures_newest_first() {
        let items = json!({"items": [
            {"kind": "video", "source": "comfyui", "path": "a.mp4", "modified_ms": 9, "trashed_ms": null},
            {"kind": "image", "source": "comfyui", "path": "old.png", "modified_ms": 1, "trashed_ms": null, "title": null, "labels": [], "width": 4, "height": 2},
            {"kind": "image", "source": "threejs", "path": "new.png", "modified_ms": 5, "trashed_ms": null, "title": "場面", "labels": ["moca"], "width": 8, "height": 6},
            {"kind": "image", "source": "threejs", "path": "gone.png", "modified_ms": 7, "trashed_ms": 8},
        ]});
        let pictures = pictures_of(&items);
        assert_eq!(pictures.len(), 2, "{pictures:?}");
        assert_eq!(
            pictures[0],
            json!({"source": "threejs", "path": "new.png", "title": "場面", "labels": ["moca"], "width": 8, "height": 6})
        );
        assert_eq!(pictures[1]["path"], "old.png");
        assert!(pictures_of(&json!({})).is_empty(), "an empty answer");
    }
}
