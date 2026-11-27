//! The page of the real binary in a real browser, for what only a browser's engine shows:
//! where things lie and how big they are, what is over what, the colours the theme resolves
//! to, decoded videos, scrolling, and the mouse dragged over the page. The rest of the page is
//! tested in jsdom (client/src/pages/*.test.ts).
//!
//! One browser and one desk at a time: the tests run one after another, in the order they
//! are written, in groups. A group starts a desk with stand-ins (tests/support/rig.rs), lays
//! out what its tests begin with through the desk's API, and runs its tests; after a test that
//! failed, the next one gets a desk of its own. `cargo test --test page -- <words>` runs the
//! tests whose titles hold any of the words; `--skip <words>` leaves those out.
#![allow(clippy::unwrap_used)] // helpers outside #[test] fns
use serde_json::{Value, json};
use std::{future::Future, pin::Pin, sync::Arc, time::Instant};

use browser::Page;
use rig::{Rig, png};

#[path = "support/browser.rs"]
mod browser;
#[path = "support/rig.rs"]
mod rig;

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

/// The models the desk of the page tests offers: two video models and four image models of
/// three families, some of them with long names.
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
video:
  max_refs: 3
image:
  megapixels: 2
  choices:
    - name: 画像 A
      family: minimax-h3-image
      unet: image-a.safetensors
      text_encoder: te.safetensors
      vae: image-a-vae.safetensors
      steps: 6
      sampler: euler
      scheduler: simple
    - name: 画像 B（名前の長い、もう 1 つの系統のもの）
      family: p-h3-image
      unet: image-b.safetensors
      text_encoder: image-b-te.safetensors
      vae: image-b-vae.safetensors
      sampler: euler
      sigmas: [1.0, 0.9, 0.5, 0.0]
    - name: 画像 Q
      family: qwen-image-2.1
      unet: image-q.safetensors
      text_encoder: image-q-te.safetensors
      vae: image-q-vae.safetensors
      sampler: euler
      sigmas: [1.0, 0.9, 0.5, 0.0]
      pixel_head: head.safetensors
    - name: 画像 Q 35（多い step で丁寧に作る、名前の長いもの）
      family: qwen-image-2.1
      unet: image-q-full.safetensors
      text_encoder: image-q-te.safetensors
      vae: image-q-vae.safetensors
      sampler: er_sde
      steps: 35
      scheduler: simple
      cfg: 5
      megapixels: 1
      loras:
        - file: look.safetensors
          strength: 0.8
";
/// The second of the two video models: its name is a long one.
const MODEL_B: &str = "本体 B（丁寧に作る・名前の長いもの）";

/// Starts a desk for the page tests, with a depot of two pictures.
async fn start_desk() -> Rig {
    let mut desk = Rig::stand_ins();
    let settings = format!(
        "comfyui: http://127.0.0.1:{comfy}\noutput_dir: {output}\ngpu:\n  switch: http://127.0.0.1:{switch}\n  tenant: video\nllm:\n  url: http://127.0.0.1:{llm}/v1\ndepot: http://127.0.0.1:{depot}\nmodel:\n  text_encoder: te.safetensors\n  video_vae: vae.safetensors\n  audio_vae: audio.safetensors\n{MODELS}",
        comfy = desk.comfy,
        output = desk.path("output").display(),
        switch = desk.switch,
        llm = desk.llm,
        depot = desk.depot,
    );
    std::fs::create_dir_all(desk.path("depot/threejs")).unwrap();
    for name in ["office.png", "other.png"] {
        std::fs::write(desk.path(&format!("depot/threejs/{name}")), png(32, 18)).unwrap();
    }
    let picture = |path: &str, modified: u64, title: Value, labels: Value| {
        json!({"kind": "image", "source": "threejs", "path": path, "modified_ms": modified,
            "trashed_ms": null, "title": title, "labels": labels, "width": 2, "height": 1})
    };
    let catalog = json!({"items": [
        picture("office.png", 2, json!("執務室"), json!(["moca"])),
        picture("other.png", 1, Value::Null, json!([])),
    ]});
    desk.set("depot.json", &catalog.to_string());
    desk.start(&settings).await;
    desk
}

// ---- the desk's API: what a group begins with ----

/// Orders a video under the default label with these fields, and waits until it is made, or
/// has failed. Answers with the job's id.
async fn made(desk: &Rig, fields: &[(&str, &str)]) -> String {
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
    let id = job["id"].as_str().unwrap().to_owned();
    let deadline = Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let phase = jobs(desk, "default")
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

/// Makes a test video in the desk's directory: its pictures are `early` up to its last
/// quarter of a second and `late` from then on, so that its last picture is told from its
/// first and from every other video. It is one second long and has sound.
fn film(desk: &Rig, name: &str, early: &str, late: &str, size: &str) {
    let colour =
        |c: &str, n: u32| format!("color=c={c}:s={size}:r=24:d={:.6}", f64::from(n) / 24.0);
    let made = std::process::Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-y"])
        .args(["-f", "lavfi", "-i", &colour(early, 18)])
        .args(["-f", "lavfi", "-i", &colour(late, 6)])
        .args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=44100:duration=1",
        ])
        .args([
            "-filter_complex",
            "[0:v][1:v]concat=n=2:v=1:a=0[v]",
            "-map",
            "[v]",
        ])
        .args(["-map", "2:a", "-c:a", "aac", "-shortest"])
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
        film(desk, name, early, late, size);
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

/// Presses what `target` (a script's expression, given `args`) finds with `button` of the
/// mouse, once it shows and nothing lies over its middle: there, as a person would.
async fn press(page: &Page, target: &str, args: Value, button: &str) {
    let at = page
        .until(
            &format!("{target} can be pressed"),
            &format!(
                "const element = {target}; return element && desk.shows(element) && desk.aim(element);"
            ),
            args,
        )
        .await;
    let (x, y) = (number(&at[0]), number(&at[1]));
    page.mouse("moved", x, y, "none").await;
    page.mouse("pressed", x, y, button).await;
    page.mouse("released", x, y, button).await;
}

async fn click(page: &Page, target: &str, args: Value) {
    press(page, target, args, "left").await;
}

/// Waits until what `script` returns is `expected`, and fails saying `what` it waited for.
async fn until_is(page: &Page, what: &str, script: &str, args: Value, expected: Value) {
    page.until(
        what,
        &format!("return JSON.stringify((() => {{ {script} }})(...arguments)) === arguments[arguments.length - 1];"),
        match args {
            Value::Array(mut all) => {
                all.push(json!(expected.to_string()));
                Value::Array(all)
            }
            Value::Null => json!([expected.to_string()]),
            one => json!([one, expected.to_string()]),
        },
    )
    .await;
}

/// Opens the `n`th card (from 0) with its row, unless it is open: every card begins folded.
async fn unfold(page: &Page, n: usize) {
    let open =
        "return desk.opener(desk.cards()[arguments[0]])?.getAttribute('aria-expanded') === 'true';";
    if page.js(open, json!([n])).await != json!(true) {
        click(page, "desk.opener(desk.cards()[arguments[0]])", json!([n])).await;
    }
    page.until(&format!("card {n} is open"), open, json!([n]))
        .await;
}

/// Opens the menu of the tab `name` and has its videos played one after the other.
async fn play(page: &Page, name: &str) {
    press(page, "desk.tab(arguments[0])", json!([name]), "right").await;
    click(
        page,
        "desk.one('menuitem', /^動画をつなぐ/, desk.menu())",
        Value::Null,
    )
    .await;
    page.until(
        "the player shows",
        "return desk.shows(desk.player());",
        Value::Null,
    )
    .await;
}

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

// ---- the tests ----

/// The cards of an empty desk become one: the words are ordered with the form.
async fn words_become_a_video(page: Arc<Page>, desk: Arc<Rig>) {
    let words = "猫が窓の外を見て、こちらへ振り向く";
    page.look("dark", 1280, 720).await;
    page.open(&desk.url("/")).await;
    page.until(
        "the words of the form show",
        "return desk.shows(desk.words());",
        Value::Null,
    )
    .await;
    assert_eq!(
        page.js("return desk.cards().length;", Value::Null).await,
        0,
        "an empty desk has no cards"
    );
    page.shot("empty-dark", true).await;
    page.js("desk.fill(desk.words(), arguments[0]);", json!([words]))
        .await;
    click(&page, "desk.make()", Value::Null).await;

    let card = "desk.cards().at(-1)";
    page.until(
        "the card says the words",
        &format!("return {card}?.textContent.includes(arguments[0]);"),
        json!([words]),
    )
    .await;
    page.until(
        "its video shows",
        &format!("return desk.shows({card}.querySelector('video'));"),
        Value::Null,
    )
    .await;
    page.until(
        "its video is read",
        &format!("return {card}.querySelector('video').readyState > 0;"),
        Value::Null,
    )
    .await;
    let length = page
        .js(
            &format!("return {card}.querySelector('video').duration;"),
            Value::Null,
        )
        .await;
    assert!(number(&length) > 0.5, "the video is {length} seconds long");
    page.until(
        "the card says nothing about how it stands",
        &format!("return desk.all('status', undefined, {card}).length === 0;"),
        Value::Null,
    )
    .await;
    // the browser decodes it and plays it on
    page.js(
        &format!("const video = {card}.querySelector('video'); video.muted = true; video.play();"),
        Value::Null,
    )
    .await;
    page.until(
        "its video plays",
        &format!(
            "const video = {card}.querySelector('video'); \
             return video.readyState >= 2 && video.videoWidth > 0 && video.currentTime > 0;"
        ),
        Value::Null,
    )
    .await;

    // the words stay in the form to be adjusted, and the prompt can be read
    assert_eq!(
        page.js("return desk.words().value;", Value::Null).await,
        words,
        "the words stay in the form"
    );
    unfold(&page, 0).await;
    click(&page, &format!("desk.text('詳しく', {card})"), Value::Null).await;
    for said in [
        "A video of: 猫が窓の外を見て、こちらへ振り向く",
        "の動画です。",
    ] {
        page.until(
            &format!("the card says {said}"),
            &format!("return {card}.textContent.includes(arguments[0]);"),
            json!([said]),
        )
        .await;
    }
    page.shot("done-dark", true).await;
}

/// The colour of the button called `name` on the first card, as a computed style says it.
const COLOUR: &str =
    "return getComputedStyle(desk.one('button', arguments[0], desk.cards()[0])).color;";

async fn the_icon_that_deletes_is_in_the_colour_of_danger(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    page.until(
        "the card holds its video",
        "return desk.cards()[0]?.querySelector('video');",
        Value::Null,
    )
    .await;
    unfold(&page, 0).await;
    for theme in ["dark", "light"] {
        page.look(theme, 1280, 720).await;
        let danger = page
            .js("return desk.resolved('--c-danger');", Value::Null)
            .await;
        let ink = page
            .js("return desk.resolved('--c-on-surface');", Value::Null)
            .await;
        assert_ne!(danger, ink, "danger and ink differ in the {theme}");
        until_is(
            &page,
            &format!("消す is in the colour of danger in the {theme}"),
            COLOUR,
            json!(["消す"]),
            danger,
        )
        .await;
        for other in [
            "ラベルを移す",
            "コマを切り出す",
            "同じ内容でもう一度作る",
            "直して作る",
        ] {
            assert_eq!(
                page.js(COLOUR, json!([other])).await,
                ink,
                "{other} in the {theme}"
            );
        }
        page.shot(&format!("card-open-{theme}"), true).await;
    }
}

/// The player's button that pauses it, while it plays.
const PAUSE: &str = "desk.one('button', '一時停止', desk.player())";

async fn the_video_on_the_stage_is_kept_in_sight(page: Arc<Page>, desk: Arc<Rig>) {
    page.look("light", 400, 640).await;
    page.open(&desk.url("/")).await;
    page.until(
        "the cards hold their videos",
        "return desk.cards().filter((card) => card.querySelector('video')).length === 3;",
        Value::Null,
    )
    .await;
    for n in 0..3 {
        unfold(&page, n).await;
    }
    play(&page, "未分類").await;
    click(&page, PAUSE, Value::Null).await;
    page.key("Home").await;
    for n in [1, 2, 0] {
        page.js("desk.fromMark(arguments[0]).click();", json!([n]))
            .await;
        click(&page, PAUSE, Value::Null).await;
        page.until(
            &format!("the video of card {n} is on the stage"),
            "return desk.fromMark(arguments[0]).getAttribute('aria-current') === 'true';",
            json!([n]),
        )
        .await;
        // its beginning lies just below the stage, which stays where it is
        until_is(
            &page,
            &format!("card {n} begins just below the stage"),
            "const [, top] = desk.box(desk.cards()[arguments[0]]); \
             const [, y, , height] = desk.box(desk.player()); \
             return Math.round(top - (y + height));",
            json!([n]),
            json!(12),
        )
        .await;
        wholly_in_sight(&page, "desk.player()", Value::Null).await;
    }
}

async fn the_player_fits(page: Arc<Page>, desk: Arc<Rig>) {
    let ids: Vec<String> = jobs(&desk, "default")
        .await
        .iter()
        .map(|job| job["id"].as_str().unwrap().to_owned())
        .collect();
    for (theme, width) in LOOKS {
        // the look before put the videos in another order
        arrange(&desk, &ids).await;
        page.look(theme, width, 800).await;
        page.open(&desk.url("/")).await;
        the_player_lies_beside_or_above_the_list(&page, theme, width).await;
        a_tall_video_has_its_own_frame(&page, theme, width).await;
    }
}

/// The player of the three videos, paused in the first: beside the list on a wide window,
/// above it on a narrow one, and in sight while the list scrolls.
async fn the_player_lies_beside_or_above_the_list(page: &Page, theme: &str, width: u32) {
    let at = format!("{theme}, {width}px");
    page.until(
        "the cards hold their videos",
        "return desk.cards().filter((card) => card.querySelector('video')).length === 3;",
        Value::Null,
    )
    .await;
    play(page, "未分類").await;
    click(page, PAUSE, Value::Null).await;
    page.js("desk.slide(desk.position(), '0.5');", Value::Null)
        .await;
    until_is(
        page,
        &format!("the stage is red ({at})"),
        "return desk.onStage();",
        Value::Null,
        json!("red"),
    )
    .await;
    nothing_spills(page, &at).await;
    let stage = box_of(page, "desk.player()", Value::Null).await;
    let videos = box_of(page, "desk.one('list', '作った動画')", Value::Null).await;
    if width >= 800 {
        // the list on the left, the stage beside it, as wide as the list
        assert!(
            videos[0] + videos[2] <= stage[0],
            "{at}: {videos:?} {stage:?}"
        );
        assert!(
            (stage[2] - videos[2]).abs() <= 1.0,
            "{at}: {videos:?} {stage:?}"
        );
        // the stage stays in sight while the list scrolls
        page.js(
            "window.scrollTo(0, document.body.scrollHeight);",
            Value::Null,
        )
        .await;
        wholly_in_sight(page, "desk.player()", Value::Null).await;
        page.js("window.scrollTo(0, 0);", Value::Null).await;
    } else {
        // one column: the stage, then the list, and the picture leaves the list in sight
        assert!(
            stage[1] + stage[3] <= videos[1],
            "{at}: {videos:?} {stage:?}"
        );
        assert!(stage[2] > f64::from(width) - 32.0, "{at}: {stage:?}");
        assert!(videos[1] < 800.0, "{at}: {videos:?}");
        // the stage stays in sight while the list scrolls below it, and a card that is
        // brought into sight is not left under it
        page.js("desk.grip(2).focus();", Value::Null).await;
        page.key("ArrowUp").await;
        page.key("ArrowDown").await;
        page.until(
            "the grip of the third card has the focus",
            "return document.activeElement === desk.grip(2);",
            Value::Null,
        )
        .await;
        wholly_in_sight(page, "desk.player()", Value::Null).await;
        let under = box_of(page, "desk.player()", Value::Null).await;
        let moved = box_of(page, "desk.cards()[2]", Value::Null).await;
        assert!(moved[1] >= under[1] + under[3], "{at}: {moved:?} {under:?}");
        assert!(moved[1] < 800.0, "{at}: {moved:?}");
    }
    page.shot(&format!("preview-{theme}-{width}"), false).await;
}

/// The tall video put first: the frame is its frame, and no higher than the window has room
/// for.
async fn a_tall_video_has_its_own_frame(page: &Page, theme: &str, width: u32) {
    let at = format!("{theme}, {width}px");
    page.js("desk.grip(2).focus();", Value::Null).await;
    page.key("ArrowUp").await;
    page.key("ArrowUp").await;
    until_is(
        page,
        &format!("the tall video is first ({at})"),
        "return desk.listed();",
        Value::Null,
        json!(["三本目の動画", "一本目の動画", "二本目の動画"]),
    )
    .await;
    page.js("desk.slide(desk.position(), '0.5');", Value::Null)
        .await;
    until_is(
        page,
        &format!("the stage is blue ({at})"),
        "return desk.onStage();",
        Value::Null,
        json!("blue"),
    )
    .await;
    let frame = box_of(page, "desk.player().querySelector('.stage')", Value::Null).await;
    assert!(
        (frame[3] / frame[2] - 160.0 / 96.0).abs() < 0.05,
        "{at}: the frame {frame:?} is the tall video's"
    );
    wholly_in_sight(page, "desk.player()", Value::Null).await;
    nothing_spills(page, &at).await;
    page.shot(&format!("preview-tall-{theme}-{width}"), false)
        .await;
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

/// Whether the video of the `n`th card has its controls: an open card's has.
async fn controls(page: &Page, n: usize) -> bool {
    page.js(
        "return desk.cards()[arguments[0]].querySelector('video').hasAttribute('controls');",
        json!([n]),
    )
    .await
        == json!(true)
}

async fn the_videos_are_put_in_another_order_with_the_mouse(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    listed(&page, "the three cards", &["一本目", "二本目", "三本目"]).await;
    page.until(
        "the last card is in sight",
        "return desk.inView(desk.cards().at(-1)).then((seen) => seen > 0);",
        Value::Null,
    )
    .await;
    // which is joined first can be read off the grips
    let grips =
        "return [0, 1, 2].map((n) => [desk.name(desk.grip(n)), desk.grip(n).textContent.trim()]);";
    let said = [1, 2, 3].map(|n| json!([format!("{n} 本目。順番を入れ替える"), n.to_string()]));
    assert_eq!(page.js(grips, Value::Null).await, json!(said), "the grips");

    // the third is taken by its grip and dropped before the first; the first, open, is a
    // row while it is held
    unfold(&page, 0).await;
    page.until(
        "the open card's video has its controls",
        "return desk.cards()[0].querySelector('video').hasAttribute('controls');",
        Value::Null,
    )
    .await;
    let mut hand = Hand::new(&page);
    hand.take(2, 400.0, 12.0).await;
    page.until(
        "the open card is a row while one is held",
        "return !desk.cards()[0].querySelector('video').hasAttribute('controls');",
        Value::Null,
    )
    .await;
    let tallest = page
        .js(
            "return Math.max(...desk.cards().map((row) => row.getBoundingClientRect().height));",
            Value::Null,
        )
        .await;
    assert_eq!(tallest, json!(64), "the rows are short while one is held");
    assert_eq!(
        page.js(MARK_SHOWS, Value::Null).await,
        json!(false),
        "no line shows before the card is over another"
    );
    hand.over(0, true).await;
    page.until("the line shows where it goes", MARK_SHOWS, Value::Null)
        .await;
    let line = box_of(&page, "document.querySelector('.mark')", Value::Null).await;
    let first = box_of(&page, "desk.cards()[0]", Value::Null).await;
    assert!(
        line[1] < first[1],
        "the line {line:?} is before the first row {first:?}"
    );
    page.shot("sorting", false).await;
    page.js("performance.clearResourceTimings();", Value::Null)
        .await;
    hand.drop().await;
    page.until(
        "the new order is saved",
        "return performance.getEntriesByType('resource').some((one) => \
            one.name.endsWith('/api/labels/default/order') && one.responseStatus === 200);",
        Value::Null,
    )
    .await;

    listed(&page, "the third is first", &["三本目", "一本目", "二本目"]).await;
    assert_eq!(
        page.js("return desk.grip(0).textContent.trim();", Value::Null)
            .await,
        "1",
        "the first grip says 1"
    );
    assert_eq!(
        page.js(
            "return desk.cards()[0].textContent.includes('三本目');",
            Value::Null
        )
        .await,
        true,
        "the third is the first card"
    );
    page.until(
        "the card dropped is in sight",
        "return desk.inView(desk.cards()[0]).then((seen) => seen > 0);",
        Value::Null,
    )
    .await;
    assert!(controls(&page, 1).await, "the open card is open again");
    assert!(!controls(&page, 0).await, "the card dropped is folded");
    assert_eq!(
        kept(&desk).await,
        ["三本目", "一本目", "二本目"],
        "the desk keeps the new order"
    );
    page.shot("sorted", true).await;
    more_drags_and_a_new_video(&page, &desk).await;
}

/// A row dropped below the middle of another, a drag given up, the page read again and a
/// new video.
async fn more_drags_and_a_new_video(page: &Page, desk: &Rig) {
    let mut hand = Hand::new(page);
    // a row dropped below the middle of another goes after it
    hand.take(0, 400.0, 12.0).await;
    hand.over(1, false).await;
    hand.drop().await;
    listed(page, "the first is second", &["一本目", "三本目", "二本目"]).await;

    // the page is as tall with a card in hand as without, wherever the grip is taken
    let height = "return document.documentElement.scrollHeight;";
    let tall = page.js(height, Value::Null).await;
    hand.take(2, 100.0, -12.0).await;
    assert_eq!(
        page.js(height, Value::Null).await,
        tall,
        "the page is as tall with a card in hand"
    );
    page.key("Escape").await;
    hand.drop().await;
    listed(
        page,
        "a drag given up leaves the order",
        &["一本目", "三本目", "二本目"],
    )
    .await;

    page.open(&desk.url("/")).await;
    listed(page, "the order stays", &["一本目", "三本目", "二本目"]).await;
    // a new video goes last
    made(desk, &[("instruction", "四本目")]).await;
    listed(
        page,
        "a new video goes last",
        &["一本目", "三本目", "二本目", "四本目"],
    )
    .await;
    assert_eq!(
        page.js("return desk.grip(3).textContent.trim();", Value::Null)
            .await,
        "4",
        "the new video is the fourth"
    );
}

/// The window that translates a passage of the prompt anew.
const RETRANSLATE: &str = "desk.dialog('訳し直す')";
/// Its field of the Japanese.
const JAPANESE: &str = "desk.one('textbox', '日本語の訳', desk.dialog('訳し直す'))";

/// What the mouse would press on each field and button of the window `dialog` finds (near
/// its left end, at its middle and near its right end), where that is not the window: none,
/// when the window is in front of everything on the page.
const UNDER: &str = "const dialog = eval(arguments[0]); const found = []; \
    for (const part of dialog.querySelectorAll('button, input, select, textarea')) { \
      if (!desk.shows(part)) continue; \
      const [x, y, width, height] = desk.box(part); \
      for (const along of [0.1, 0.5, 0.9]) { \
        const hit = document.elementFromPoint(x + width * along, y + height / 2); \
        if (hit === null || !dialog.contains(hit)) { \
          found.push(`${part.getAttribute('aria-label') ?? part.textContent.trim()} is under ${hit?.outerHTML.slice(0, 80) ?? 'nothing'}`); \
        } \
      } \
    } \
    return found;";

/// The card (from 0) whose video lies behind the middle line of what `target` finds, across
/// part of its width; -1 for none.
const BEHIND: &str = "const [x, y, width, height] = desk.box(eval(arguments[0])); const middle = y + height / 2; \
    return desk.cards().findIndex((card) => { \
      const video = card.querySelector('video'); if (!video) return false; \
      const [vx, vy, vw, vh] = desk.box(video); \
      return vx < x + width * 0.9 && vx + vw > x + width * 0.1 && middle >= vy && middle <= vy + vh; \
    });";

/// Selects `part` of the prompt as a mouse would: the page learns of it as it does of a
/// selection made by hand.
async fn select(page: &Page, part: &str) {
    page.js(
        "const box = desk.one('textbox', '動画の prompt'); const at = box.value.indexOf(arguments[0]); \
         box.focus(); box.setSelectionRange(at, at + arguments[0].length);",
        json!([part]),
    )
    .await;
    page.key("Shift").await;
}

/// Turns the wheel beside the open window until the video of card `n` lies behind what
/// `target` finds.
async fn video_behind(page: &Page, n: usize, target: &str, height: f64) {
    let to = box_of(page, target, Value::Null).await;
    let video = box_of(
        page,
        "desk.cards()[arguments[0]].querySelector('video')",
        json!([n]),
    )
    .await;
    page.mouse("moved", 4.0, height - 4.0, "none").await;
    page.wheel(
        4.0,
        height - 4.0,
        video[1] + video[3] / 2.0 - (to[1] + to[3] / 2.0),
    )
    .await;
    until_is(
        page,
        &format!("the video of card {n} is behind {target}"),
        BEHIND,
        json!([target]),
        json!(n),
    )
    .await;
}

/// Opens the window that translates `passage` anew, and waits until its field shows.
async fn translate_anew(page: &Page, passage: &str) {
    select(page, passage).await;
    click(page, "desk.one('button', '訳し直す')", Value::Null).await;
    page.until(
        "the field of the Japanese shows",
        &format!("return desk.shows({JAPANESE});"),
        Value::Null,
    )
    .await;
}

async fn the_window_that_translates_anew_opens_in_front_of_the_videos(
    page: Arc<Page>,
    desk: Arc<Rig>,
) {
    page.look("light", 1280, 800).await;
    page.open(&desk.url("/")).await;
    page.until(
        "the cards hold their videos",
        "return desk.cards().filter((card) => card.querySelector('video')).length === 3;",
        Value::Null,
    )
    .await;
    // the videos open, and a prompt written by the LLM to be changed before the next one
    for n in 0..3 {
        unfold(&page, n).await;
    }
    page.js("desk.fill(desk.words(), '猫が振り向く');", Value::Null)
        .await;
    click(&page, "desk.text('prompt を直してから作る')", Value::Null).await;
    click(
        &page,
        "desk.one('button', 'prompt を書かせる')",
        Value::Null,
    )
    .await;
    page.until(
        "the prompt is written",
        "return /It begins\\. Slowly\\./.test(desk.one('textbox', '動画の prompt')?.value);",
        Value::Null,
    )
    .await;

    // what the window does, and that it is in the top layer in front of the videos and the
    // header, is page.windows.test.ts's (jsdom); here, that nothing lies over its parts with a
    // video behind it, then another one the list is scrolled to
    let passage = "It begins. Slowly.";
    for (n, theme) in [(0, "dark"), (1, "light")] {
        page.look(theme, 1280, 800).await;
        translate_anew(&page, passage).await;
        video_behind(&page, n, JAPANESE, 800.0).await;
        assert_eq!(
            page.js(UNDER, json!([RETRANSLATE])).await,
            json!([]),
            "the {theme}"
        );
        nothing_spills(&page, theme).await;
        page.shot(&format!("retranslate-over-videos-{theme}-1280"), false)
            .await;
        click(
            &page,
            &format!("desk.one('button', '閉じる', {RETRANSLATE})"),
            Value::Null,
        )
        .await;
        page.until(
            "the window is gone",
            &format!("return {RETRANSLATE} === null;"),
            Value::Null,
        )
        .await;
    }

    // around it the scrim is what a press lands on: beside the window, not on the header, the
    // list or the form behind it
    for target in [
        "desk.one('button', 'ラベルを足す')",
        "desk.cards()[1].querySelector('video')",
        "desk.make()",
    ] {
        translate_anew(&page, passage).await;
        let at = box_of(&page, target, Value::Null).await;
        let frame = box_of(&page, RETRANSLATE, Value::Null).await;
        // the left end of the video, the middle of the rest: beside the window
        let x = if target.contains("video") {
            at[0] + 16.0
        } else {
            at[0] + at[2] / 2.0
        };
        let y = at[1] + at[3] / 2.0;
        assert!(
            x < frame[0] || x > frame[0] + frame[2],
            "{target} at {x} is beside {frame:?}"
        );
        assert_eq!(
            page.js(
                &format!("return {target}.contains(document.elementFromPoint(arguments[0], arguments[1]));"),
                json!([x, y]),
            )
            .await,
            json!(false),
            "{target} is not what a press at {x}, {y} lands on"
        );
        page.mouse("moved", x, y, "none").await;
        page.mouse("pressed", x, y, "left").await;
        page.mouse("released", x, y, "left").await;
        page.until(
            "the window is gone",
            &format!("return {RETRANSLATE} === null;"),
            Value::Null,
        )
        .await;
    }
}

/// Five labels, one of them R18, and one with a long name.
async fn five_labels(desk: &Rig) {
    for (name, r18) in [
        ("解説", false),
        ("長い名前のラベルを横に並べて確かめる", false),
        ("別室", true),
        ("下書き", false),
        ("保管", false),
    ] {
        let answer = desk
            .http
            .post(desk.url("/api/labels"))
            .json(&json!({"name": name, "r18": r18}))
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), 201, "the label {name}");
    }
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

/// The looks the page is measured in: dark and light, at 1280, 400 and 320 pixels.
const LOOKS: [(&str, u32); 6] = [
    ("dark", 1280),
    ("dark", 400),
    ("dark", 320),
    ("light", 1280),
    ("light", 400),
    ("light", 320),
];

/// The newest card.
const NEWEST: &str = "desk.cards().at(-1)";

/// Words long enough to fill several lines of a narrow window.
fn long_words() -> String {
    "キーボードを打っていた彼女が、足先で床を軽く蹴って椅子ごと20cmほど下がり、もう一度蹴って椅子を回してこちらへ向き直り、控えめに微笑んで「お疲れ様です」と言う".repeat(2)
}

/// What lies on the page is measured in every look once it is there, as it is: the window
/// takes the next size and the page lays itself out again.
async fn nothing_spills_sideways(page: Arc<Page>, desk: Arc<Rig>) {
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        page.open(&desk.url("/")).await;
        shows(&page, "desk.tab('保管')", Value::Null).await;
        nothing_spills(&page, &format!("{theme}, {width}px, the tabs")).await;
    }
    the_form_spills_nothing(&page).await;
    the_cards_spill_nothing(&page, &desk).await;
    for (theme, width) in LOOKS {
        what_opens_spills_nothing(&page, theme, width).await;
    }
    the_export_spills_nothing(&page, &desk).await;
}

/// The form with long words, a picture to begin with and two reference pictures, a length
/// and the model with the long name.
async fn the_form_spills_nothing(page: &Page) {
    page.look("dark", 1280, 800).await;
    page.js(
        "desk.fill(desk.words(), arguments[0]);",
        json!([long_words()]),
    )
    .await;
    click(
        page,
        "desk.one('button', undefined, desk.slot('開始画'))",
        Value::Null,
    )
    .await;
    click(
        page,
        "desk.one('button', '執務室', desk.dialog('開始画を選ぶ'))",
        Value::Null,
    )
    .await;
    click(
        page,
        "desk.one('button', undefined, desk.slot('設定画'))",
        Value::Null,
    )
    .await;
    let refs = "desk.dialog('設定画を選ぶ')";
    click(
        page,
        &format!("desk.one('tab', 'depot', {refs})"),
        Value::Null,
    )
    .await;
    click(
        page,
        &format!("desk.one('button', '執務室', {refs})"),
        Value::Null,
    )
    .await;
    click(
        page,
        &format!("desk.one('button', 'threejs/other.png', {refs})"),
        Value::Null,
    )
    .await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        nothing_spills(page, &format!("{theme}, {width}px, two pictures chosen")).await;
        page.shot(&format!("picker-many-{theme}-{width}"), true)
            .await;
    }
    click(
        page,
        &format!("desk.one('button', '2 枚を入れる', {refs})"),
        Value::Null,
    )
    .await;
    // the shortest length, so that its card is among those measured, and the model with the
    // long name, in the form and on the card
    click(page, "desk.text('1 秒')", Value::Null).await;
    page.js(
        "desk.choose(desk.one('combobox', 'モデル'), arguments[0]);",
        json!([MODEL_B]),
    )
    .await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        let select = box_of(page, "desk.one('combobox', 'モデル')", Value::Null).await;
        assert!(
            select[0] >= 0.0 && select[0] + select[2] <= f64::from(width),
            "{theme}, {width}px: the model {select:?}"
        );
    }
}

/// A video made of the form, one that failed, and both cards open.
async fn the_cards_spill_nothing(page: &Page, desk: &Rig) {
    click(page, "desk.make()", Value::Null).await;
    page.until(
        "the video is made",
        &format!("return {NEWEST}?.dataset.phase === 'done';"),
        Value::Null,
    )
    .await;
    unfold(page, 0).await;
    page.until(
        "its card says it is of one second",
        &format!("return {NEWEST}.textContent.includes('・1 秒');"),
        Value::Null,
    )
    .await;
    // two columns on a wide window, the videos on the left; one column on a narrow one
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        let at = format!("{theme}, {width}px");
        let form = box_of(page, "document.querySelector('form')", Value::Null).await;
        let videos = box_of(page, "desk.one('list', '作った動画')", Value::Null).await;
        if width >= 800 {
            assert!(
                videos[0] + videos[2] <= form[0],
                "{at}: {videos:?} {form:?}"
            );
            assert!(
                (videos[1] - form[1]).abs() < 8.0,
                "{at}: {videos:?} {form:?}"
            );
        } else {
            assert!(form[1] + form[3] <= videos[1], "{at}: {videos:?} {form:?}");
            assert!(videos[0] < 16.0, "{at}: {videos:?}");
            assert!(videos[2] > f64::from(width) - 32.0, "{at}: {videos:?}");
        }
    }
    click(
        page,
        &format!("desk.one('button', 'コマを切り出す', {NEWEST})"),
        Value::Null,
    )
    .await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        shows(
            page,
            &format!("desk.one('group', 'コマを切り出す', {NEWEST})"),
            Value::Null,
        )
        .await;
    }
    // another job: the same words once more would be another take of the first
    desk.set("comfy_error", "");
    page.js(
        "desk.fill(desk.words(), arguments[0]);",
        json!([format!("{}。", long_words())]),
    )
    .await;
    click(page, "desk.make()", Value::Null).await;
    until_is(
        page,
        "the second video fails",
        &format!("return desk.one('status', undefined, {NEWEST})?.textContent.trim();"),
        Value::Null,
        json!("ComfyUI で動画を作れませんでした"),
    )
    .await;
    desk.clear("comfy_error");
}

/// Every card open, a card in hand, and each window and menu that opens over the page, in
/// one look.
async fn what_opens_spills_nothing(page: &Page, theme: &str, width: u32) {
    let at = format!("{theme}, {width}px");
    page.look(theme, width, 800).await;
    page.js("window.scrollTo(0, 0);", Value::Null).await;
    // every card open, with what it tells in detail (a tab opened in the look before folded
    // them)
    for n in 0..2 {
        unfold(page, n).await;
        let detail = "desk.text('詳しく', desk.cards()[arguments[0]])";
        let open = format!("return {detail}.closest('details').open;");
        if page.js(&open, json!([n])).await != json!(true) {
            click(page, detail, json!([n])).await;
        }
    }
    nothing_spills(page, &format!("{at}, every card open")).await;
    page.shot(&format!("all-{theme}-{width}"), true).await;
    // a card in hand: the rows are short and nothing spills
    let mut hand = Hand::new(page);
    hand.take(1, 300.0, 12.0).await;
    hand.over(0, true).await;
    page.until("the line shows where it goes", MARK_SHOWS, Value::Null)
        .await;
    nothing_spills(page, &format!("{at}, a card in hand")).await;
    page.shot(&format!("sorting-{theme}-{width}"), false).await;
    page.key("Escape").await;
    hand.drop().await;
    if width >= 800 {
        // the form stays in sight while the videos scroll
        page.js(
            "window.scrollTo(0, document.body.scrollHeight);",
            Value::Null,
        )
        .await;
        page.until(
            "the button that makes is in sight",
            "return desk.inView(desk.make()).then((seen) => seen > 0);",
            Value::Null,
        )
        .await;
    }
    page.js("window.scrollTo(0, 0);", Value::Null).await;
    click(
        page,
        "desk.one('button', undefined, desk.slot('終了画'))",
        Value::Null,
    )
    .await;
    shows(page, "desk.one('dialog')", Value::Null).await;
    nothing_spills(page, &format!("{at}, the pictures to choose from")).await;
    page.key("Escape").await;

    // the tabs and what opens from them
    click(
        page,
        &format!("desk.one('button', 'ラベルを移す', {NEWEST})"),
        Value::Null,
    )
    .await;
    shows(page, "desk.dialog('ラベルを移す')", Value::Null).await;
    nothing_spills(page, &format!("{at}, moving a video")).await;
    page.shot(&format!("move-{theme}-{width}"), false).await;
    page.key("Escape").await;
    click(page, "desk.one('button', 'ラベルを足す')", Value::Null).await;
    shows(page, "desk.dialog('ラベルを足す')", Value::Null).await;
    nothing_spills(page, &format!("{at}, adding a label")).await;
    page.shot(&format!("add-{theme}-{width}"), false).await;
    page.key("Escape").await;
    // the last tab is brought into view when it is open; its menu stays inside the window
    click(page, "desk.tab('保管')", Value::Null).await;
    press(page, "desk.tab('保管')", Value::Null, "right").await;
    let menu = box_of(page, "desk.menu()", Value::Null).await;
    assert!(
        menu[0] >= 0.0 && menu[0] + menu[2] <= f64::from(width),
        "{at}: the menu {menu:?}"
    );
    nothing_spills(page, &format!("{at}, the menu of a tab")).await;
    page.shot(&format!("tabs-{theme}-{width}"), false).await;
    page.key("Escape").await;
    click(page, "desk.tab('未分類')", Value::Null).await;
}

/// Writing a label's videos to the depot: a failure with its reason, then the result.
async fn the_export_spills_nothing(page: &Page, desk: &Rig) {
    desk.set("depot_full", "");
    play(page, "未分類").await;
    click(
        page,
        "desk.one('button', 'depot に書き出す', desk.player())",
        Value::Null,
    )
    .await;
    until_is(
        page,
        "the export fails",
        "return desk.one('status', undefined, desk.exportRow())?.textContent.trim();",
        Value::Null,
        json!("depot へ送れませんでした"),
    )
    .await;
    click(page, "desk.text('詳しく', desk.exportRow())", Value::Null).await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        nothing_spills(page, &format!("{theme}, {width}px, a failed export")).await;
        page.shot(&format!("export-failed-{theme}-{width}"), true)
            .await;
    }
    desk.clear("depot_full");
    click(
        page,
        "desk.one('button', 'もう一度書き出す', desk.exportRow())",
        Value::Null,
    )
    .await;
    shows(
        page,
        "desk.one('link', undefined, desk.exportRow())",
        Value::Null,
    )
    .await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        nothing_spills(page, &format!("{theme}, {width}px, an export done")).await;
        page.shot(&format!("export-done-{theme}-{width}"), true)
            .await;
    }
}

// ---- running them ----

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

/// The tests, in the order they run.
const GROUPS: &[Group] = &[
    (
        |_| Box::pin(async {}),
        &[test!(
            "words become a video that plays on the page",
            words_become_a_video
        )],
    ),
    (
        |desk| {
            Box::pin(async move {
                made(&desk, &[("instruction", "猫が窓の外を見る")]).await;
            })
        },
        &[test!(
            "the icon that deletes a job is in the colour of danger, in the dark and in the light",
            the_icon_that_deletes_is_in_the_colour_of_danger
        )],
    ),
    (
        |desk| {
            Box::pin(async move {
                three(&desk).await;
            })
        },
        &[test!(
            "the video on the stage is kept in sight where its card is higher than the room below the stage",
            the_video_on_the_stage_is_kept_in_sight
        )],
    ),
    (
        |desk| {
            Box::pin(async move {
                three(&desk).await;
            })
        },
        &[test!("the player fits", the_player_fits)],
    ),
    (
        |desk| {
            Box::pin(async move {
                for words in ["一本目", "二本目", "三本目"] {
                    made(&desk, &[("instruction", words)]).await;
                }
            })
        },
        &[test!(
            "the videos of a label are put in another order with the mouse, and stay so",
            the_videos_are_put_in_another_order_with_the_mouse
        )],
    ),
    (
        |desk| {
            Box::pin(async move {
                for words in ["一本目の動画", "二本目の動画", "三本目の動画"] {
                    made(&desk, &[("instruction", words)]).await;
                }
            })
        },
        &[test!(
            "the window that translates anew opens in front of the videos; what lies around it is not pressed",
            the_window_that_translates_anew_opens_in_front_of_the_videos
        )],
    ),
    (
        |desk| {
            Box::pin(async move {
                five_labels(&desk).await;
            })
        },
        &[test!("nothing spills sideways", nothing_spills_sideways)],
    ),
];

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

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let chosen = chosen(&args);
    let groups: Vec<(SetUp, Vec<&Test>)> = GROUPS
        .iter()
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
    let page = Arc::new(Page::start(&[PAGE_JS, &tempo_js()]).await);
    let mut failed = Vec::new();
    for &(set_up, ref tests) in groups.iter().filter(|(_, tests)| !tests.is_empty()) {
        let mut ready: Option<Arc<Rig>> = None;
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
                        failed.push(*title);
                        continue;
                    }
                }
            };
            // each test begins on a page of no state, in a window of 1280 by 720 in the light
            page.open(&desk.url("/healthz")).await;
            page.js("localStorage.clear(); sessionStorage.clear();", Value::Null)
                .await;
            page.look("light", 1280, 720).await;
            let began = Instant::now();
            let ran = tokio::spawn(test(page.clone(), desk)).await;
            let took = began.elapsed().as_secs_f64();
            match ran {
                Ok(()) => println!("test {title} ... ok ({took:.2}s)"),
                Err(error) => {
                    println!("test {title} ... FAILED: {}", said(&*error.into_panic()));
                    failed.push(*title);
                    ready = None;
                }
            }
        }
    }
    let page = Arc::try_unwrap(page).ok().unwrap();
    page.close().await;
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
