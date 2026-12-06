//! The page of the real binary in a real browser, for what only a browser's engine shows:
//! where things lie and how big they are, what is over what, the colours the theme resolves
//! to, decoded videos and pictures, the time they play for, scrolling, and the mouse and the
//! finger dragged over the page. The rest of the page is tested in happy-dom
//! (client/src/pages/*.test.ts).
//!
//! One browser shared across parallel groups (up to four concurrent `BrowserContext`s): each
//! group starts a desk with stand-ins (tests/support/rig.rs), lays out what its tests begin
//! with through the desk's API, and runs its tests in isolated `BrowserContext`s; after a test
//! that failed, the next one in its group gets a desk of its own. Set `CHROME_CDP_URL=ws://...`
//! to reuse an already running `chrome-headless-shell`. The tests of each part of the page lie
//! in tests/page/<part>.rs, with the groups they run in (`GROUPS`). `cargo test --test page --
//! <words>` runs the tests whose titles hold any of the words; `--skip <words>` leaves those
//! out; `SHOTS=<directory>` saves the pictures the tests take for a person to look at.
#![allow(clippy::unwrap_used)] // helpers outside #[test] fns
use serde_json::{Value, json};
use std::{future::Future, pin::Pin, sync::Arc, time::Instant};
use tokio::sync::Semaphore;

use browser::{Browser, Page};
use rig::{Rig, photo_on_its_side, png};

#[path = "support/browser.rs"]
mod browser;
#[path = "support/cdp.rs"]
mod cdp;
#[path = "support/rig.rs"]
mod rig;

/// Maximum number of concurrent `BrowserContext`s (and test desks) sharing the single browser.
const CONCURRENCY: usize = 4;

type Run = Pin<Box<dyn Future<Output = ()> + Send>>;
/// A test: its title, and what it does on the page and the desk of its group.
type Test = (&'static str, fn(Arc<Page>, Arc<Rig>) -> Run);
/// What the desk of a group begins with, laid out through its API.
type SetUp = fn(Arc<Rig>) -> Run;
/// A group: what its desk begins with, and its tests.
type Group = (SetUp, &'static [Test]);

macro_rules! test {
    ($title:literal, $test:ident) => {
        ($title, |page, desk| Box::pin($test(page, desk)))
    };
}

/// A group's set-up: what it does with the desk, through its API.
macro_rules! set_up {
    (|$desk:ident| $body:block) => {
        |$desk| Box::pin(async move { $body })
    };
}

#[path = "page/cards.rs"]
mod cards;
#[path = "page/form.rs"]
mod form;
#[path = "page/labels.rs"]
mod labels;
#[path = "page/order.rs"]
mod order;
#[path = "page/player.rs"]
mod player;
#[path = "page/stills.rs"]
mod stills;
#[path = "page/takes.rs"]
mod takes;
#[path = "page/windows.rs"]
mod windows;

/// The parts of the page, in the order their tests run.
const PARTS: [&[Group]; 8] = [
    form::GROUPS,
    stills::GROUPS,
    windows::GROUPS,
    cards::GROUPS,
    takes::GROUPS,
    order::GROUPS,
    player::GROUPS,
    labels::GROUPS,
];

/// What every document of the page runs first: the finders and measures of the tests, and
/// the intervals the page sets shortened as many times as the desk's (`DESK_TEMPO`).
const PAGE_JS: &str = include_str!("support/page.js");
fn tempo_js() -> String {
    format!(
        "{{ const set = window.setInterval.bind(window); \
         window.setInterval = (handler, timeout, ...rest) => set(handler, (timeout ?? 0) / {}, ...rest); }}",
        rig::tempo()
    )
}

/// The models the desk of the page tests offers: three video models and four image models of
/// three families, some of them with long names ([`MODEL_B`], [`MODEL_C`]).
const MODELS: &str = "  choices:
    - name: 本体 A
      unet: model-a.safetensors
      steps: 8
      sampler: euler
      scheduler: simple
    - name: 本体 B（丁寧に作る・名前の長いもの）
      unet: model-b.safetensors
      steps: 20
      sampler: lcm
      scheduler: beta
    - name: model-c-2.1-long-name-quant
      unet: model-c.safetensors
      steps: 8
      sampler: euler
      scheduler: simple
video:
  max_refs: 3
  ripple:
    lora: H3/minimax_H3_Ripple-v1.safetensors
    unet: minimax_h3_fl2va_pruned_fp8_Q4_0.gguf
    pika_lora: H3/pika_h3_flex_fl2va_v1_bf16.safetensors
    steps: 6
    sampler: lcm
    scheduler: simple
upscale:
  unet: seedvr2_7b_int8_convrot.safetensors
  draft_unet: seedvr2_3b_int8_convrot.safetensors
  vae: seedvr2_vae_fp16.safetensors
  default_rough: SeedVR2(FP16) 3B
  default_cut: SeedVR2(FP16) 7B lab
  choices:
    - name: SeedVR2(FP16) 3B
      unet: seedvr2_3b_fp16.safetensors
      color_correction: none
    - name: SeedVR2(FP16) 7B lab
      unet: seedvr2_7b_fp16.safetensors
      color_correction: lab
    - name: SPAN 2x
      kind: model
      model: 2xNomosUni_span_multijpg_ldl.safetensors
";
/// The second of the two video models: its name is a long one.
const MODEL_B: &str = "本体 B（丁寧に作る・名前の長いもの）";
/// The third video model: its name is 27 letters, digits, dots and hyphens.
const MODEL_C: &str = "model-c-2.1-long-name-quant";

/// Starts a desk for the page tests, with two local assets and ffmpeg.
async fn start_desk() -> Rig {
    open_desk(true).await
}

/// Starts a desk for the page tests, with two local assets and ffmpeg on its path or none.
async fn open_desk(ffmpeg: bool) -> Rig {
    let mut desk = Rig::stand_ins();
    let refmods_root = desk.path("refmods_root");
    std::fs::create_dir_all(&refmods_root).unwrap();
    desk.set("refmods_dir", &refmods_root.display().to_string());
    let models = MODELS.replacen(
        "video:\n  max_refs: 3\n",
        &format!(
            "video:\n  max_refs: 3\n  refmods_dir: {}\n",
            refmods_root.display()
        ),
        1,
    );
    let settings = format!(
        "comfyui: http://127.0.0.1:{comfy}\nvoice:\n  url: http://127.0.0.1:{voice}\nimage_desk:\n  url: http://127.0.0.1:{image_desk}\nllm:\n  url: http://127.0.0.1:{llm}/v1\nmodel:\n  text_encoder: te.safetensors\n  video_vae: vae.safetensors\n  audio_vae: audio.safetensors\n{models}",
        comfy = desk.comfy,
        voice = desk.voice,
        image_desk = desk.image_desk,
        llm = desk.llm,
    );
    if !ffmpeg {
        let tools = desk.path("tools");
        std::fs::create_dir(&tools).unwrap();
        desk.tools = Some(tools.into_os_string());
    }
    desk.start(&settings).await;
    // Two distinct reusable assets available in the "すべて" tab (not tagged to "default" so
    // the default label's own tab starts empty).
    add_asset(&desk, "other.png", None, png(32, 18)).await;
    add_asset(&desk, "office.png", None, png(34, 18)).await;
    desk
}

/// Uploads one image into the local asset library, optionally tagging `label_id`, and returns its id.
async fn add_asset(desk: &Rig, name: &str, label_id: Option<&str>, bytes: Vec<u8>) -> String {
    let part = reqwest::multipart::Part::bytes(bytes)
        .file_name(name.to_owned())
        .mime_str("image/png")
        .unwrap();
    let mut form = reqwest::multipart::Form::new().part("file", part);
    if let Some(label_id) = label_id {
        form = form.text("label", label_id.to_owned());
    }
    let answer = desk
        .http
        .post(desk.url("/api/assets"))
        .multipart(form)
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 201, "add asset {name}");
    let body: Value = answer.json().await.unwrap();
    body["id"].as_str().unwrap().to_owned()
}

// ---- the desk's API: what a group begins with ----

/// Orders a video with these fields, under the label they name or the default one, and waits
/// until it is made, or has failed. Answers with the job's id.
async fn made(desk: &Rig, fields: &[(&str, &str)]) -> String {
    let id = ordered(desk, fields).await;
    let label = fields
        .iter()
        .find(|(name, _)| *name == "label")
        .map_or("default", |(_, value)| value);
    let deadline = Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let phase = jobs(desk, label)
            .await
            .into_iter()
            .find(|job| job["id"] == id.as_str())
            .map(|job| job["phase"].clone());
        if matches!(
            phase.as_ref().and_then(Value::as_str),
            Some("done" | "failed")
        ) {
            return id;
        }
        assert!(Instant::now() < deadline, "{fields:?}: {phase:?}");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// Brings a picture in as a still under the default label, as a frame of a video comes in: a
/// candidate, not yet a keyframe, called `title`. Stills are made in image-desk now. Answers
/// with its id.
async fn still(desk: &Rig, title: &str) -> String {
    let part = reqwest::multipart::Part::bytes(png(32, 18))
        .file_name("still.png")
        .mime_str("image/png")
        .unwrap();
    let form = reqwest::multipart::Form::new()
        .text("label", "default")
        .text("title", title.to_owned())
        .text("milestone", "false")
        .part("picture", part);
    let answer = desk
        .http
        .post(desk.url("/api/jobs/keyframe"))
        .multipart(form)
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 201, "the still {title}");
    let job: Value = answer.json().await.unwrap();
    job["id"].as_str().unwrap().to_owned()
}

/// Orders with these fields, as another page would, and answers with the job's id at once.
async fn ordered(desk: &Rig, fields: &[(&str, &str)]) -> String {
    let mut form = reqwest::multipart::Form::new();
    for (name, value) in fields {
        form = form.text((*name).to_owned(), (*value).to_owned());
    }
    let answer = desk
        .http
        .post(desk.url("/api/jobs"))
        .multipart(form)
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 201, "the order of {fields:?}");
    let job: Value = answer.json().await.unwrap();
    job["id"].as_str().unwrap().to_owned()
}

/// The jobs of a label, in the order the desk keeps.
async fn jobs(desk: &Rig, label: &str) -> Vec<Value> {
    let list: Value = desk
        .http
        .get(desk.url(&format!("/api/jobs?label={label}")))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    list["jobs"].as_array().unwrap().clone()
}

/// The job of the default label ordered with `words`, as the desk keeps it.
async fn job(desk: &Rig, words: &str) -> Value {
    jobs(desk, "default")
        .await
        .into_iter()
        .find(|job| job["instruction"] == words)
        .unwrap_or_else(|| panic!("no job of {words}"))
}

/// The words of the jobs of the default label, in the order the desk keeps.
async fn kept(desk: &Rig) -> Vec<String> {
    let jobs = jobs(desk, "default").await;
    let words = jobs.iter().map(|job| job["instruction"].as_str().unwrap());
    words.map(str::to_owned).collect()
}

/// Puts the jobs of the default label in this order.
async fn arrange(desk: &Rig, ids: &[String]) {
    let answer = desk
        .http
        .put(desk.url("/api/labels/default/order"))
        .json(&json!({"jobs": ids}))
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 200, "the order {ids:?}");
}

/// Adds a label, and answers with its id.
async fn label(desk: &Rig, name: &str) -> String {
    let answer = desk
        .http
        .post(desk.url("/api/labels"))
        .json(&json!({"name": name}))
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 201, "the label {name}");
    let label: Value = answer.json().await.unwrap();
    label["id"].as_str().unwrap().to_owned()
}

/// Sends `method` to `path` of the desk with `body`, and fails unless it is done.
async fn sent(desk: &Rig, method: reqwest::Method, path: &str, body: Value) {
    let mut request = desk.http.request(method.clone(), desk.url(path));
    if !body.is_null() {
        request = request.json(&body);
    }
    let answer = request.send().await.unwrap();
    assert!(
        answer.status().is_success(),
        "{method} {path}: {}",
        answer.status()
    );
}

/// Waits until the job of the default label ordered with `words` has `n` takes, every one of
/// them over.
async fn takes_over(desk: &Rig, words: &str, n: usize) {
    let deadline = Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let takes = job(desk, words).await["takes"].as_array().unwrap().clone();
        let over = takes.iter().filter(|take| {
            matches!(
                take["phase"].as_str(),
                Some("done" | "failed" | "cancelled")
            )
        });
        if takes.len() == n && over.count() == n {
            return;
        }
        assert!(Instant::now() < deadline, "{words}: {takes:?}");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// Gives the job ordered with `words` another take, and answers with how many it has then.
async fn another_take(desk: &Rig, words: &str) -> usize {
    let job = job(desk, words).await;
    let id = job["id"].as_str().unwrap();
    sent(
        desk,
        reqwest::Method::POST,
        &format!("/api/jobs/{id}/takes"),
        Value::Null,
    )
    .await;
    job["takes"].as_array().unwrap().len() + 1
}

/// Gives the job ordered with `words` another take, made from the stand-in's `sample` (a file
/// of the desk's directory) when one is named, and waits until it is over.
async fn add_take(desk: &Rig, words: &str, sample: Option<&str>) {
    if let Some(sample) = sample {
        desk.set("sample", sample);
    }
    let n = another_take(desk, words).await;
    takes_over(desk, words, n).await;
}

/// Makes a test video in the desk's directory: its pictures are `early` up to its last
/// quarter of a second and `late` from then on, so that its last picture is told from its
/// first and from every other video. It is one second long and has sound, unless `pictures`
/// says how many pictures it has (24 a second): then it has none, and is exactly that long.
fn film(desk: &Rig, name: &str, early: &str, late: &str, size: &str, pictures: Option<u32>) {
    let colour =
        |c: &str, n: u32| format!("color=c={c}:s={size}:r=24:d={:.6}", f64::from(n) / 24.0);
    let mut command = std::process::Command::new("ffmpeg");
    command
        .args(["-nostdin", "-v", "error", "-y"])
        .args([
            "-f",
            "lavfi",
            "-i",
            &colour(early, pictures.unwrap_or(24) - 6),
        ])
        .args(["-f", "lavfi", "-i", &colour(late, 6)]);
    if pictures.is_none() {
        command.args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=44100:duration=1",
        ]);
    }
    command.args([
        "-filter_complex",
        "[0:v][1:v]concat=n=2:v=1:a=0[v]",
        "-map",
        "[v]",
    ]);
    if pictures.is_none() {
        command.args(["-map", "2:a", "-c:a", "aac", "-shortest"]);
    }
    let made = command
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
        .arg(desk.path(name))
        .status()
        .unwrap();
    assert!(made.success(), "the test video {name}");
}

/// Three videos told apart on the screen, two wide ones and a tall one, made in this order.
/// Answers with their ids.
async fn three(desk: &Rig) -> Vec<String> {
    let mut ids = Vec::new();
    for (name, early, late, size, words) in [
        ("red.mp4", "red", "yellow", "160x96", "一本目の動画"),
        ("lime.mp4", "lime", "cyan", "160x96", "二本目の動画"),
        ("blue.mp4", "blue", "magenta", "96x160", "三本目の動画"),
    ] {
        film(desk, name, early, late, size, None);
        desk.set("sample", name);
        ids.push(made(desk, &[("instruction", words)]).await);
    }
    desk.clear("sample");
    ids
}

// ---- the page: what a person does, and what the tests wait for ----

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("{value} is not a number"))
}

/// The box of what `target` (a script's expression, given `args`) finds: x, y, width, height.
async fn box_of(page: &Page, target: &str, args: Value) -> [f64; 4] {
    let found = page
        .until(
            &format!("{target} is there"),
            &format!("const element = {target}; return element && desk.box(element);"),
            args,
        )
        .await;
    [0, 1, 2, 3].map(|n| number(&found[n]))
}

/// Where the mouse presses what `target` (a script's expression, given `args`) finds, once it
/// shows and nothing lies over its middle: there, as a person would.
async fn aim(page: &Page, target: &str, args: Value) -> (f64, f64) {
    let at = page
        .until(
            &format!("{target} can be pressed"),
            &format!(
                "const element = {target}; return element && desk.shows(element) && desk.aim(element);"
            ),
            args,
        )
        .await;
    (number(&at[0]), number(&at[1]))
}

/// Presses what `target` (a script's expression, given `args`) finds with `button` of the
/// mouse, once it shows and nothing lies over its middle: there, as a person would.
async fn press(page: &Page, target: &str, args: Value, button: &str) {
    let (x, y) = aim(page, target, args).await;
    page.mouse("moved", x, y, "none").await;
    page.mouse("pressed", x, y, button).await;
    page.mouse("released", x, y, button).await;
}

async fn click(page: &Page, target: &str, args: Value) {
    press(page, target, args, "left").await;
}

/// Presses the left button at `x`, `y` of the window.
async fn click_at(page: &Page, x: f64, y: f64) {
    page.mouse("moved", x, y, "none").await;
    page.mouse("pressed", x, y, "left").await;
    page.mouse("released", x, y, "left").await;
}

/// Writes `text` in the field `target` (a script's expression) finds, as typing it does, once
/// it is there.
async fn fill(page: &Page, target: &str, text: &str) {
    page.until(
        &format!("{target} can be written in"),
        &format!("const element = {target}; if (!element) return false; desk.fill(element, arguments[0]); return true;"),
        json!([text]),
    )
    .await;
}

/// Chooses the option called `label` of the select `target` (a script's expression) finds,
/// once it is there.
async fn choose(page: &Page, target: &str, label: &str) {
    page.until(
        &format!("{target} can be chosen from"),
        &format!("const element = {target}; if (!element) return false; desk.choose(element, arguments[0]); return true;"),
        json!([label]),
    )
    .await;
}

/// Waits until what `script` returns is `expected`, and fails saying `what` it waited for and
/// what it returned last.
async fn until_is(page: &Page, what: &str, script: &str, args: Value, expected: Value) {
    let deadline = Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let got = page.js(script, args.clone()).await;
        if got == expected {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{what}: {got} after 5s, not {expected}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

/// Waits until there are `n` cards, each holding its video when `videos`.
async fn cards_are(page: &Page, n: usize, videos: bool) {
    let script = if videos {
        "return desk.cards().filter((card) => card.querySelector('video')).length;"
    } else {
        "return desk.cards().length;"
    };
    until_is(
        page,
        &format!("{n} cards are there"),
        script,
        Value::Null,
        json!(n),
    )
    .await;
}

/// Selects only `label` among the model checkboxes in the creation workbench.
async fn choose_model(page: &Page, label: &str) {
    page.until(
        &format!("model {label} can be chosen"),
        "return desk.chooseModel(arguments[0]);",
        json!([label]),
    )
    .await;
}

/// Switches to the creation workbench when detail or mobile list pane is active.
async fn to_workbench(page: &Page) {
    page.js("desk.toWorkbench();", Value::Null).await;
    page.until(
        "the creation workbench shows",
        "return desk.shows(desk.words()) || desk.shows(desk.stillWords());",
        Value::Null,
    )
    .await;
}

/// Ensures the job list shelf is visible (clicks the mobile `一覧` tab on viewports < 800px).
async fn to_list(page: &Page) {
    page.js("desk.toList();", Value::Null).await;
    page.until(
        "the shelf shows",
        "const shelf = document.querySelector('.desk > .shelf'); return desk.shows(shelf);",
        Value::Null,
    )
    .await;
}

/// Enables explicit reorder mode so left-edge drag grips appear.
async fn enable_reorder(page: &Page) {
    to_list(page).await;
    let pressed = "return desk.reorderBtn()?.getAttribute('aria-pressed') === 'true';";
    if page.js(pressed, Value::Null).await != json!(true) {
        click(page, "desk.reorderBtn()", Value::Null).await;
    }
    page.until("reorder mode is enabled", pressed, Value::Null)
        .await;
}

/// Selects the `n`th card (from 0) to open it in the focused detail stage.
async fn unfold(page: &Page, n: usize) {
    to_list(page).await;
    let id = page
        .until(
            &format!("card {n} is listed"),
            "const card = desk.cards()[arguments[0]]; return card ? card.id.slice(4) : null;",
            json!([n]),
        )
        .await;
    let open = "const detail = desk.detail(); \
         return detail && desk.shows(detail) && detail.dataset.job === arguments[0];";
    if page.js(open, json!([id])).await != json!(true) {
        click(page, "desk.opener(desk.cards()[arguments[0]])", json!([n])).await;
    }
    page.until(&format!("card {n} detail stage is open"), open, json!([id]))
        .await;
}

/// Opens the menu of the tab `name` and has its videos played one after the other, once the
/// player has read them: until then the stage has no frame of its own, and once the first
/// video tells it, the stage grows and what lies under it moves (a press aimed before that
/// lands beside its button).
async fn play(page: &Page, name: &str) {
    press(page, "desk.tab(arguments[0])", json!([name]), "right").await;
    click(
        page,
        "desk.one('menuitem', /^動画をつなぐ/, desk.menu())",
        Value::Null,
    )
    .await;
    page.until(
        "the player shows, and has read the videos",
        "const player = desk.player(); \
         return desk.shows(player) && player.dataset.state !== 'loading';",
        Value::Null,
    )
    .await;
}

/// The player's button that pauses it, while it plays.
const PAUSE: &str = "desk.one('button', '一時停止', desk.player())";

/// Waits until the page lies in the window sideways, and fails saying where it was.
async fn nothing_spills(page: &Page, at: &str) {
    page.until(
        &format!("nothing spills sideways ({at})"),
        "return desk.spill() <= 0;",
        Value::Null,
    )
    .await;
}

/// Waits until the whole of what `target` finds lies in the window.
async fn wholly_in_sight(page: &Page, target: &str, args: Value) {
    page.until(
        &format!("{target} is wholly in sight"),
        &format!("return desk.inView({target}).then((seen) => seen >= 1);"),
        args,
    )
    .await;
}

/// Waits until some of what `target` finds lies in the window.
async fn in_sight(page: &Page, target: &str, args: Value) {
    page.until(
        &format!("{target} is in sight"),
        &format!("return desk.inView({target}).then((seen) => seen > 0);"),
        args,
    )
    .await;
}

/// Waits until what `target` finds shows.
async fn shows(page: &Page, target: &str, args: Value) {
    page.until(
        &format!("{target} shows"),
        &format!("return desk.shows({target});"),
        args,
    )
    .await;
}

/// Waits until what `target` finds is gone, or hidden.
async fn gone(page: &Page, target: &str, args: Value) {
    page.until(
        &format!("{target} is gone"),
        &format!("return !desk.shows({target});"),
        args,
    )
    .await;
}

/// Asserts that the box `inner` lies within `x` and `right` sideways.
fn within(inner: [f64; 4], x: f64, right: f64, what: &str) {
    assert!(
        inner[0] >= x - 0.5 && inner[0] + inner[2] <= right + 0.5,
        "{what}: {inner:?} lies beyond {x}..{right}"
    );
}

/// The desktop looks the page is measured in: dark and light, at 1280 and 800 pixels.
const LOOKS: [(&str, u32); 4] = [
    ("dark", 1280),
    ("dark", 800),
    ("light", 1280),
    ("light", 800),
];
/// Alias kept for desktop tests checking both 1280px and 800px.
const LOOKS_AT_800: [(&str, u32); 4] = LOOKS;

/// Words long enough to fill several lines of a narrow window.
fn long_words() -> String {
    "キーボードを打っていた彼女が、足先で床を軽く蹴って椅子ごと20cmほど下がり、もう一度蹴って椅子を回してこちらへ向き直り、控えめに微笑んで「お疲れ様です」と言う".repeat(2)
}

/// Where the mouse is: the drags of a test move it on from there.
struct Hand<'a> {
    page: &'a Page,
    at: (f64, f64),
}

impl<'a> Hand<'a> {
    fn new(page: &'a Page) -> Self {
        Self {
            page,
            at: (0.0, 0.0),
        }
    }

    /// Moves the mouse to `x`, `y` in `steps`, the left button held down.
    async fn drag(&mut self, x: f64, y: f64, steps: u32) {
        let (from_x, from_y) = self.at;
        for step in 1..=steps {
            let along = f64::from(step) / f64::from(steps);
            let (at_x, at_y) = (from_x + (x - from_x) * along, from_y + (y - from_y) * along);
            self.page.mouse("moved", at_x, at_y, "left").await;
        }
        self.at = (x, y);
    }

    /// Takes the `n`th card by its grip and holds it, the button still down, with the top of
    /// the grip at height `y` of the window. The grip is taken `within` it: so far below its
    /// top, or, with a negative number, above its bottom. From here the rows are short.
    async fn take(&mut self, n: usize, y: f64, within: f64) {
        self.page
            .until(
                &format!("the grip of card {n} is there"),
                "const [n, y] = arguments; const grip = desk.grip(n); \
                 if (grip) window.scrollBy(0, grip.getBoundingClientRect().top - y); \
                 return grip !== null;",
                json!([n, y]),
            )
            .await;
        let grip = box_of(self.page, "desk.grip(arguments[0])", json!([n])).await;
        let x = grip[0] + grip[2] / 2.0;
        let y = grip[1]
            + if within < 0.0 {
                grip[3] + within
            } else {
                within
            };
        self.page.mouse("moved", x, y, "none").await;
        self.page.mouse("pressed", x, y, "left").await;
        self.at = (x, y);
        self.drag(x, y + 8.0, 2).await;
        self.page
            .until(
                &format!("card {n} is held"),
                "return desk.cards()[arguments[0]].classList.contains('held');",
                json!([n]),
            )
            .await;
    }

    /// Moves the mouse, a card in hand, over the `n`th card: above its middle, or below it.
    async fn over(&mut self, n: usize, upper: bool) {
        let card = box_of(self.page, "desk.cards()[arguments[0]]", json!([n])).await;
        let y = card[1] + card[3] * if upper { 0.25 } else { 0.75 };
        self.drag(card[0] + 18.0, y, 4).await;
    }

    /// Lets the button go where the mouse is.
    async fn drop(&mut self) {
        let (x, y) = self.at;
        self.page.mouse("released", x, y, "left").await;
    }
}

/// The line that shows where a dragged card would go: whether it shows.
const MARK_SHOWS: &str = "return desk.shows(document.querySelector('.mark'));";

/// Waits until the cards say these words, in this order.
async fn listed(page: &Page, what: &str, words: &[&str]) {
    until_is(
        page,
        what,
        "return desk.listed();",
        Value::Null,
        json!(words),
    )
    .await;
}

/// Waits until every video in sight has a picture: for a picture of the page to be looked at.
async fn pictured(page: &Page) {
    page.until(
        "every video in sight has a picture",
        "return [...document.querySelectorAll('video')].filter((video) => video.checkVisibility()) \
           .every((video) => video.readyState >= 2);",
        Value::Null,
    )
    .await;
}

/// The colour (of the test videos, or black) the middle of the video in the open detail stage
/// shows, as the browser decodes the picture it stands on; null until it has one.
const CARD_COLOUR: &str = "const video = desk.detail()?.querySelector('video[controls]'); \
    return video && video.readyState >= 2 ? desk.nearest(desk.drawn(video)) : null;";

// ---- running them ----

/// Which tests a run takes, as `cargo test` passes its words on: titles that hold any of the
/// words (all, when there are none), and none that hold a word after `--skip`; with
/// `--exact`, a word is a whole title. Other options are left alone.
fn chosen(args: &[String]) -> impl Fn(&str) -> bool {
    let mut words = Vec::new();
    let mut skipped = Vec::new();
    let mut exact = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--skip" => skipped.extend(args.next().cloned()),
            "--exact" => exact = true,
            option if option.starts_with('-') => {}
            word => words.push(word.to_owned()),
        }
    }
    move |title: &str| {
        let holds = |word: &String| {
            if exact {
                title == word
            } else {
                title.contains(word.as_str())
            }
        };
        (words.is_empty() || words.iter().any(holds)) && !skipped.iter().any(holds)
    }
}

/// What a panic said.
fn said(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| panic.downcast_ref::<&str>().map(|&said| said.to_owned()))
        .unwrap_or_default()
}

/// Runs one test group against its own desk, giving each test an isolated `BrowserContext`.
async fn run_group(
    browser: Arc<Browser>,
    tempo: Arc<String>,
    set_up: SetUp,
    tests: Vec<Test>,
) -> Vec<&'static str> {
    let mut ready: Option<Arc<Rig>> = None;
    let mut failed = Vec::new();
    for (title, test) in tests {
        let desk = if let Some(desk) = &ready {
            desk.clone()
        } else {
            // a desk that cannot be set up fails the test it was for
            let started = tokio::spawn(async move {
                let desk = Arc::new(start_desk().await);
                set_up(desk.clone()).await;
                desk
            })
            .await;
            match started {
                Ok(desk) => {
                    ready = Some(desk.clone());
                    desk
                }
                Err(error) => {
                    println!(
                        "test {title} ... FAILED (its desk: {})",
                        said(&*error.into_panic())
                    );
                    failed.push(title);
                    continue;
                }
            }
        };
        let page = Arc::new(browser.new_page(&[PAGE_JS, tempo.as_str()]).await);
        // each test begins in an isolated BrowserContext on the desk's origin,
        // in a window of 1280 by 720 in the light
        page.open(&desk.url("/healthz")).await;
        page.look("light", 1280, 720).await;
        let started = Instant::now();
        let ran = tokio::spawn(test(Arc::clone(&page), desk)).await;
        let took = started.elapsed().as_secs_f64();
        page.close().await;
        match ran {
            Ok(()) => println!("test {title} ... ok ({took:.2}s)"),
            Err(error) => {
                println!("test {title} ... FAILED: {}", said(&*error.into_panic()));
                failed.push(title);
                ready = None;
            }
        }
    }
    failed
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let chosen = chosen(&args);
    let groups: Vec<(SetUp, Vec<&Test>)> = PARTS
        .iter()
        .flat_map(|groups| groups.iter())
        .map(|(set_up, tests)| {
            (
                *set_up,
                tests.iter().filter(|test| chosen(test.0)).collect(),
            )
        })
        .collect();
    if args.iter().any(|arg| arg == "--list") {
        for (_, tests) in &groups {
            for (title, _) in tests {
                println!("{title}: test");
            }
        }
        return std::process::ExitCode::SUCCESS;
    }
    let count: usize = groups.iter().map(|(_, tests)| tests.len()).sum();
    println!("\nrunning {count} tests");
    if count == 0 {
        return std::process::ExitCode::SUCCESS;
    }
    let began = Instant::now();
    let browser = Arc::new(Browser::start().await);
    let tempo = Arc::new(tempo_js());
    let limit = Arc::new(Semaphore::new(CONCURRENCY));

    let mut scheduled: Vec<(SetUp, Vec<Test>)> = groups
        .into_iter()
        .filter(|(_, tests)| !tests.is_empty())
        .map(|(set_up, tests)| (set_up, tests.into_iter().copied().collect()))
        .collect();
    // schedule larger groups first so concurrent workers stay evenly utilized
    scheduled.sort_by_key(|group| std::cmp::Reverse(group.1.len()));

    let mut handles = Vec::with_capacity(scheduled.len());
    for (set_up, tests) in scheduled {
        let browser = Arc::clone(&browser);
        let tempo = Arc::clone(&tempo);
        let limit = Arc::clone(&limit);
        handles.push(tokio::spawn(async move {
            let _permit = limit.acquire_owned().await.unwrap();
            run_group(browser, tempo, set_up, tests).await
        }));
    }

    let mut failed = Vec::new();
    for handle in handles {
        failed.extend(handle.await.unwrap());
    }
    Arc::try_unwrap(browser).ok().unwrap().close().await;
    let seconds = began.elapsed().as_secs_f64();
    if failed.is_empty() {
        println!("\ntest result: ok. {count} passed; 0 failed; finished in {seconds:.2}s\n");
        std::process::ExitCode::SUCCESS
    } else {
        println!("\nfailures:");
        for title in &failed {
            println!("    {title}");
        }
        println!(
            "\ntest result: FAILED. {} passed; {} failed; finished in {seconds:.2}s\n",
            count - failed.len(),
            failed.len()
        );
        std::process::ExitCode::from(101)
    }
}
