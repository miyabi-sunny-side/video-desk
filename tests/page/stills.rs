//! Stills: the form that orders them, and their cards.
use base64::Engine;
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    Group, IMAGE_B, IMAGE_Q, IMAGE_Q_FULL, LOOKS, LOOKS_AT_800, Page, Rig, aim, box_of, cards_are,
    choose_model, click, fill, gone, in_sight, made, nothing_spills, number, png, sent, shows,
    to_list, to_workbench, unfold, within,
};

/// Chooses between a video and a still with the mouse: its name is what is pressed.
async fn pick_kind(page: &Page, name: &str) {
    click(
        page,
        "desk.text(arguments[0], desk.one('group', '作る物'))",
        json!([name]),
    )
    .await;
}

/// Puts a picture from a file into the first slot called `name`, through the window called
/// `title`: the file is handed to the page as the dialog of files would.
async fn picture_into(page: &Page, name: &str, title: &str) {
    click(
        page,
        "desk.all('button', undefined, desk.all('group', arguments[0])[0])[0]",
        json!([name]),
    )
    .await;
    click(
        page,
        "desk.one('button', 'ファイルから', desk.dialog(arguments[0]))",
        json!([title]),
    )
    .await;
    let data = base64::engine::general_purpose::STANDARD.encode(png(32, 18));
    page.js("desk.handFile(arguments[0], 'picture.png');", json!([data]))
        .await;
    page.until(
        "the window is gone",
        "return desk.dialog(arguments[0]) === null;",
        json!([title]),
    )
    .await;
}

/// Adds a picture from a file to row `n` (from 1) of the form of a still, through the window
/// of reference pictures.
async fn picture_into_row(page: &Page, n: usize) {
    click(
        page,
        "desk.one('button', arguments[0])",
        json!([format!("{n} 行目の設定画を足す")]),
    )
    .await;
    click(
        page,
        "desk.one('button', 'ファイルから', desk.dialog('設定画を選ぶ'))",
        Value::Null,
    )
    .await;
    let data = base64::engine::general_purpose::STANDARD.encode(png(18, 32));
    page.js("desk.handFile(arguments[0], 'sheet.png');", json!([data]))
        .await;
    page.until(
        "the window is gone",
        "return desk.dialog('設定画を選ぶ') === null;",
        Value::Null,
    )
    .await;
}

/// The model checkbox group and the main button of the form fit within `width` without spill.
async fn in_one_row(page: &Page, width: u32, at: &str) {
    let models = box_of(page, "desk.model()", Value::Null).await;
    let button = box_of(page, "desk.make()", Value::Null).await;
    within(models, 0.0, f64::from(width), &format!("{at}: models"));
    within(button, 0.0, f64::from(width), &format!("{at}: button"));
    nothing_spills(page, at).await;
}

/// Waits until the newest card is made, or says that it failed with `said`.
async fn newest_is(page: &Page, said: Option<&str>) {
    match said {
        None => {
            page.until(
                "the newest card is made",
                "return desk.cards().at(-1)?.dataset.phase === 'done';",
                Value::Null,
            )
            .await;
        }
        Some(said) => {
            page.until(
                &format!("the newest card says {said}"),
                "return desk.one('status', undefined, desk.cards().at(-1))?.textContent.trim() === arguments[0];",
                json!([said]),
            )
            .await;
        }
    }
}

async fn a_frame_becomes_the_picture_a_still_changes(page: Arc<Page>, desk: Arc<Rig>) {
    // the rest is page.still.test.ts's (jsdom): here, that the words of the form come into
    // sight with the frame
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    pick_kind(&page, "静止画").await;
    unfold(&page, 0).await;
    click(
        &page,
        "desk.one('button', 'コマを切り出す', desk.detail())",
        Value::Null,
    )
    .await;
    click(
        &page,
        "desk.one('button', '元画像', desk.one('group', 'コマを切り出す', desk.detail()))",
        Value::Null,
    )
    .await;
    in_sight(&page, "desk.stillWords()", Value::Null).await;
    page.shot("still-from-frame-dark", true).await;
}

/// The buttons in what `target` finds lie within the window `width` wide.
async fn buttons_within(page: &Page, target: &str, width: u32, at: &str) {
    let boxes = page
        .until(
            &format!("{target} is there"),
            &format!(
                "const found = {target}; return found && desk.all('button', undefined, found).map(desk.box);"
            ),
            Value::Null,
        )
        .await;
    for found in boxes.as_array().unwrap() {
        let found = [0, 1, 2, 3].map(|n| number(&found[n]));
        within(found, 0.0, f64::from(width), &format!("{at}: {target}"));
    }
}

async fn stills_fit(page: Arc<Page>, desk: Arc<Rig>) {
    let long = "窓辺に座っている猫の毛を真っ白にして、首に赤くて大きいリボンを結び、窓の外を夜の雨の街に変えて、鉢植えの隣に小さな木の札を立てる";
    page.open(&desk.url("/")).await;
    pick_kind(&page, "静止画").await;
    fill(&page, "desk.stillWords()", long).await;
    picture_into(&page, "元画像", "元画像を選ぶ").await;
    picture_into_row(&page, 1).await;
    choose_model(&page, IMAGE_B).await;
    // the model checkboxes and the main button fit cleanly in every look
    for (theme, width) in LOOKS_AT_800 {
        let at = format!("{theme}, {width}px, the form");
        page.look(theme, width, 800).await;
        in_one_row(&page, width, &at).await;
    }

    // a still made, a still that failed, and a video beside them
    page.look("light", 1280, 800).await;
    click(&page, "desk.make()", Value::Null).await;
    newest_is(&page, None).await;
    desk.set("comfy_error", "");
    fill(&page, "desk.stillWords()", "失敗する静止画").await;
    click(&page, "desk.make()", Value::Null).await;
    newest_is(&page, Some("ComfyUI で静止画を作れませんでした")).await;
    desk.clear("comfy_error");
    pick_kind(&page, "動画").await;
    fill(&page, "desk.words()", "一本目").await;
    click(&page, "desk.make()", Value::Null).await;
    newest_is(&page, None).await;
    for (theme, width) in LOOKS_AT_800 {
        page.look(theme, width, 800).await;
        to_list(&page).await;
        nothing_spills(&page, &format!("{theme}, {width}px, made")).await;
    }

    // what a still is used as next, and the frame of a video that becomes one (detail stage)
    page.look("light", 1280, 800).await;
    unfold(&page, 0).await;
    click(
        &page,
        "desk.one('button', '次に使う', desk.detail())",
        Value::Null,
    )
    .await;
    for (theme, width) in LOOKS_AT_800 {
        let at = format!("{theme}, {width}px, still-use");
        page.look(theme, width, 800).await;
        buttons_within(
            &page,
            "desk.one('group', 'この静止画を次に使う', desk.detail())",
            width,
            &at,
        )
        .await;
        nothing_spills(&page, &at).await;
        page.shot(&format!("stills-{theme}-{width}"), true).await;
    }
    page.look("light", 1280, 800).await;
    unfold(&page, 2).await;
    click(
        &page,
        "desk.one('button', 'コマを切り出す', desk.detail())",
        Value::Null,
    )
    .await;
    for (theme, width) in LOOKS_AT_800 {
        let at = format!("{theme}, {width}px, video-cut");
        page.look(theme, width, 800).await;
        buttons_within(
            &page,
            "desk.one('group', 'コマを切り出す', desk.detail())",
            width,
            &at,
        )
        .await;
        nothing_spills(&page, &at).await;
    }
}

async fn stills_of_the_third_family_fit(page: Arc<Page>, desk: Arc<Rig>) {
    // what the detail stage says is page.still.test.ts's (jsdom): here, that each stage fits
    page.open(&desk.url("/")).await;
    pick_kind(&page, "静止画").await;
    fill(
        &page,
        "desk.stillWords()",
        "窓辺に座っている猫の毛を真っ白にして、首に赤くて大きいリボンを結ぶ",
    )
    .await;
    picture_into(&page, "元画像", "元画像を選ぶ").await;
    picture_into_row(&page, 1).await;
    choose_model(&page, IMAGE_Q_FULL).await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        in_one_row(&page, width, &format!("{theme}, {width}px")).await;
    }

    // made, open with what it was made with: the longest such line, and the prompt with its tags
    page.look("light", 1280, 800).await;
    click(&page, "desk.make()", Value::Null).await;
    newest_is(&page, None).await;
    unfold(&page, 0).await;
    shows(
        &page,
        "desk.one('img', /^出来た静止画/, desk.detail())",
        Value::Null,
    )
    .await;
    click(&page, "desk.text('詳しく', desk.detail())", Value::Null).await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        nothing_spills(&page, &format!("{theme}, {width}px, made")).await;
    }

    // a still the pixel head could not make, with what ComfyUI said
    page.look("light", 1280, 800).await;
    to_workbench(&page).await;
    desk.set("comfy_lacks", "QwenImage21Pixel");
    choose_model(&page, IMAGE_Q).await;
    fill(
        &page,
        "desk.stillWords()",
        "窓辺に座っている猫の毛を真っ白にして、首に青くて小さいリボンを結ぶ",
    )
    .await;
    click(&page, "desk.make()", Value::Null).await;
    newest_is(&page, Some("ComfyUI で静止画を作れませんでした")).await;
    unfold(&page, 1).await;
    click(&page, "desk.text('詳しく', desk.detail())", Value::Null).await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        nothing_spills(&page, &format!("{theme}, {width}px, failed")).await;
        page.shot(&format!("stills-third-{theme}-{width}"), true)
            .await;
    }
}

/// A reader of the prompt that finds the light kept where the background is changed.
const LIGHT_KEPT: &str = r#"{"orders": [{"words": "", "by": [1], "back": "", "same": "yes", "note": ""}], "stays": [{"thing": "the light", "fate": "gone with the background", "note": "背景を替えるのに、光を残すと書いています。"}]}"#;

/// Where the prompt of a still that failed differs from the request and the part of the request
/// it left out stand on lines of their own in why it failed: each begins at the left edge,
/// below the one before it.
async fn reasons_stand_on_lines_of_their_own(page: Arc<Page>, desk: Arc<Rig>) {
    // the reader finds the light kept, and the answer written again leaves a piece out
    // however often it is told
    desk.set("llm_check", LIGHT_KEPT);
    desk.set("llm_forgets_read", "赤いリボン");
    desk.set("llm_deaf", "");
    page.open(&desk.url("/")).await;
    pick_kind(&page, "静止画").await;
    fill(
        &page,
        "desk.stillWords()",
        "猫の首に赤いリボンを結んで、背景を浜辺にする",
    )
    .await;
    picture_into(&page, "元画像", "元画像を選ぶ").await;
    page.look("light", 1280, 800).await;
    click(&page, "desk.make()", Value::Null).await;
    newest_is(&page, Some("prompt を書けませんでした")).await;
    let detail = "desk.text('詳しく', desk.detail())";
    let open = format!("return {detail}.closest('details').open;");
    let starts = "const reason = desk.detail().querySelector('details .reason').firstChild; \
         const at = (i) => { const range = document.createRange(); range.setStart(reason, i); \
         range.setEnd(reason, i + 1); const found = range.getBoundingClientRect(); \
         return [found.left, found.top]; }; \
         return [0, ...[...reason.textContent.matchAll(/\\n/g)].map((m) => m.index + 1)].map(at);";
    unfold(&page, 0).await;
    for (theme, width) in LOOKS {
        let at = format!("{theme}, {width}px");
        page.look(theme, width, 800).await;
        if page.js(&open, Value::Null).await != json!(true) {
            click(&page, detail, Value::Null).await;
        }
        page.until("the details are open", &open, Value::Null).await;
        let lines = page.js(starts, Value::Null).await;
        let lines: Vec<[f64; 2]> = lines
            .as_array()
            .unwrap()
            .iter()
            .map(|line| [number(&line[0]), number(&line[1])])
            .collect();
        assert_eq!(lines.len(), 2, "{at}: differs, left out");
        assert!(
            (lines[1][0] - lines[0][0]).abs() < 1.0 && lines[1][1] > lines[0][1],
            "{at}: a reason begins a line of its own: {lines:?}"
        );
        nothing_spills(&page, &at).await;
        page.shot(&format!("reasons-{theme}-{width}"), true).await;
    }
    for flag in ["llm_check", "llm_forgets_read", "llm_deaf"] {
        desk.clear(flag);
    }
}

/// The rows of a still: five of them with pictures stay readable and within the window, and a
/// form taller than the window scrolls in itself beside the list.
async fn rows_of_a_still_fit(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    pick_kind(&page, "静止画").await;
    picture_into(&page, "元画像", "元画像を選ぶ").await;
    let rows = [
        "猫の毛を真っ白にする",
        "首に赤くて大きいリボンを結び、その先に小さな鈴を付ける",
        "設定画の帽子をかぶせる",
        "窓の外を夜の雨の街に変える",
        "鉢植えの隣に小さな木の札を立てる",
    ];
    for (n, words) in rows.iter().enumerate() {
        let box_ = if n == 0 {
            "desk.stillWords()".to_owned()
        } else {
            format!("desk.one('textbox', '{} 行目')", n + 1)
        };
        fill(&page, &box_, words).await;
        if n % 2 == 0 {
            picture_into_row(&page, n + 1).await;
        }
    }
    picture_into_row(&page, 3).await;
    for (theme, width) in [
        ("dark", 1280),
        ("light", 1280),
        ("dark", 360),
        ("light", 360),
    ] {
        let at = format!("{theme}, {width}px");
        page.look(theme, width, 640).await;
        nothing_spills(&page, &at).await;
        // every row's words are as wide as most of the form, and lie within the window
        let form = box_of(&page, "document.querySelector('.rows')", Value::Null).await;
        let boxes = page
            .js(
                "return [...document.querySelectorAll('.rows textarea')].map(desk.box);",
                Value::Null,
            )
            .await;
        let boxes = boxes.as_array().unwrap();
        assert_eq!(boxes.len(), 6, "{at}: five rows and the empty one");
        for found in boxes {
            let found = [0, 1, 2, 3].map(|n| number(&found[n]));
            within(found, 0.0, f64::from(width), &at);
            // beside it the grip and the button that adds pictures
            assert!(
                found[2] >= form[2] - 2.0 * 36.0 - 2.0 * 8.0 - 1.0,
                "{at}: {found:?} {form:?}"
            );
            assert!(found[2] >= 200.0, "{at}: {found:?}");
        }
        buttons_within(&page, "document.querySelector('.rows')", width, &at).await;
        page.shot(&format!("rows-{theme}-{width}"), true).await;
    }
    // two columns: the right stage is taller than the window and scrolls in itself to its button
    page.look("dark", 1280, 640).await;
    let scrolls = page
        .js(
            "const stage = document.querySelector('.desk > .stage'); return [stage.scrollHeight > stage.clientHeight + 1, getComputedStyle(stage).overflowY];",
            Value::Null,
        )
        .await;
    assert_eq!(
        scrolls,
        json!([true, "auto"]),
        "the stage scrolls in itself"
    );
    page.js(
        "document.querySelector('.desk > .stage').scrollTop = 1e6;",
        Value::Null,
    )
    .await;
    in_sight(&page, "desk.make()", Value::Null).await;
    page.shot("rows-dark-1280-scrolled", false).await;

    // the fourth row is taken by its grip and put above the second, with the mouse
    page.js(
        "document.querySelector('.desk > .stage').scrollTop = 0;",
        Value::Null,
    )
    .await;
    let grip = "desk.one('button', '4 行目を動かす')";
    let (x, y) = aim(&page, grip, Value::Null).await;
    let second = box_of(
        &page,
        "document.querySelectorAll('.rows > li')[1]",
        Value::Null,
    )
    .await;
    page.mouse("moved", x, y, "none").await;
    page.mouse("pressed", x, y, "left").await;
    for step in 1..=4 {
        let to = y + (second[1] + 4.0 - y) * f64::from(step) / 4.0;
        page.mouse("moved", x, to, "left").await;
    }
    page.mouse("released", x, second[1] + 4.0, "left").await;
    page.until(
        "the fourth row is the second",
        "return [...document.querySelectorAll('.rows textarea')].map((box) => box.value).slice(0, 3).join('|') === arguments[0];",
        json!([format!("{}|{}|{}", rows[0], rows[3], rows[1])]),
    )
    .await;
}

/// Twenty templates of the default label, kept from a made still that changed a picture with
/// seven reference pictures: some with long names, every one with a long prompt.
pub(super) async fn twenty_templates(desk: &Rig) {
    let part = |name: String, width: u32| {
        reqwest::multipart::Part::bytes(png(width, 36))
            .file_name(name)
            .mime_str("image/png")
            .unwrap()
    };
    let mut form = reqwest::multipart::Form::new()
        .text("kind", "still")
        .text(
            "instruction",
            "窓辺の猫の毛を真っ白にして、背景の壁を淡い青に塗り直す",
        )
        .part("base", part("base.png".into(), 64));
    for n in 1..=7 {
        form = form.part("ref", part(format!("ref{n}.png"), 40 + n * 8));
    }
    let answer = desk
        .http
        .post(desk.url("/api/jobs"))
        .multipart(form)
        .send()
        .await
        .unwrap();
    assert_eq!(
        answer.status(),
        201,
        "the still the templates are kept from"
    );
    let job: Value = answer.json().await.unwrap();
    let id = job["id"].as_str().unwrap().to_owned();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while super::jobs(desk, "default").await[0]["phase"] != "done" {
        assert!(std::time::Instant::now() < deadline, "the still is made");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    for n in 1..=20 {
        let name = match n % 3 {
            0 => format!("背景をすっきりと白一色にまとめる長い名前 {n}"),
            1 => format!("線 {n}"),
            _ => format!("影を消して床の反射も抑える {n}"),
        };
        let prompt = format!(
            "{n}: Change the fur of the cat in <image1> to pure white, and repaint the wall behind it in a pale blue like the cloth in <image2>. Keep the window frame, the light from the left and everything else in the picture unchanged."
        );
        sent(
            desk,
            reqwest::Method::POST,
            "/api/labels/default/templates",
            json!({"job": id, "take": 1, "name": name, "prompt": prompt}),
        )
        .await;
    }
}

/// The box `inner` lies within the window `width` wide and `height` high.
pub(super) fn in_window(inner: [f64; 4], width: u32, height: u32, what: &str) {
    within(inner, 0.0, f64::from(width), what);
    assert!(
        inner[1] >= -0.5 && inner[1] + inner[3] <= f64::from(height) + 0.5,
        "{what}: {inner:?} lies beyond the height {height}"
    );
}

/// The window that tidies twenty templates (long names, long prompts, seven pictures each),
/// the window that keeps a still as one, and the form of a still with its picture first:
/// within the window and readable, broad and narrow, dark and light.
async fn templates_fit(page: Arc<Page>, desk: Arc<Rig>) {
    // what they offer and do is page.templates.test.ts's (jsdom): here, that they fit
    page.open(&desk.url("/")).await;
    let tidy = "desk.dialog('調整テンプレートを整理')";
    let save = "desk.dialog('調整テンプレートとして保存')";
    for (theme, width) in [
        ("dark", 1280),
        ("light", 1280),
        ("dark", 360),
        ("light", 360),
    ] {
        let at = format!("{theme}, {width}px");
        page.look(theme, width, 640).await;
        click(&page, "desk.one('button', 'メニュー')", Value::Null).await;
        click(&page, "desk.one('button', '調整テンプレート')", Value::Null).await;
        shows(&page, tidy, Value::Null).await;
        let window = box_of(&page, tidy, Value::Null).await;
        in_window(window, width, 640, &at);
        nothing_spills(&page, &at).await;
        // every field, button and picture lies within the window, and the prompt is given
        // most of its width
        let parts = page
            .js(
                &format!("return [...{tidy}.querySelectorAll('li textarea, li select, li button, li img')].map(desk.box);"),
                Value::Null,
            )
            .await;
        let parts = parts.as_array().unwrap();
        // the name, the prompt, the model, three buttons; and each of seven pictures with the
        // button that moves it, the one that takes it out, and the one that adds more
        assert_eq!(parts.len(), 20 * (2 + 1 + 3 + 7 * 3 + 1), "{at}");
        for found in parts {
            let found = [0, 1, 2, 3].map(|n| number(&found[n]));
            within(found, window[0], window[0] + window[2], &at);
        }
        let prompt = box_of(
            &page,
            &format!("desk.one('textbox', '1 番目の prompt', {tidy})"),
            Value::Null,
        )
        .await;
        assert!(
            prompt[2] >= window[2] - 2.0 * 16.0 - 2.0,
            "{at}: {prompt:?} {window:?}"
        );
        page.shot(&format!("template-tidy-{theme}-{width}"), false)
            .await;
        page.key("Escape").await;
        gone(&page, tidy, Value::Null).await;

        // the window that keeps the still as a template
        unfold(&page, 0).await;
        click(
            &page,
            "desk.one('button', '調整テンプレートとして保存', desk.detail())",
            Value::Null,
        )
        .await;
        shows(&page, save, Value::Null).await;
        let window = box_of(&page, save, Value::Null).await;
        in_window(window, width, 640, &at);
        nothing_spills(&page, &at).await;
        let parts = page
            .js(
                &format!("return [...{save}.querySelectorAll('input, select, textarea, button, img')].map(desk.box);"),
                Value::Null,
            )
            .await;
        for found in parts.as_array().unwrap() {
            let found = [0, 1, 2, 3].map(|n| number(&found[n]));
            within(found, window[0], window[0] + window[2], &at);
        }
        page.shot(&format!("template-save-{theme}-{width}"), false)
            .await;
        page.key("Escape").await;
        gone(&page, save, Value::Null).await;

        // the form of a still: the picture it changes above the rows
        to_workbench(&page).await;
        pick_kind(&page, "静止画").await;
        let slot = box_of(&page, "desk.one('group', '元画像')", Value::Null).await;
        let words = box_of(&page, "desk.stillWords()", Value::Null).await;
        assert!(slot[1] + slot[3] <= words[1], "{at}: {slot:?} {words:?}");
        nothing_spills(&page, &at).await;
        page.shot(&format!("template-form-{theme}-{width}"), false)
            .await;
        pick_kind(&page, "動画").await;
    }
}

pub(super) const GROUPS: &[Group] = &[
    (
        set_up!(|desk| {
            made(&desk, &[("instruction", "一本目")]).await;
        }),
        &[test!(
            "a frame of a video becomes the picture a still changes",
            a_frame_becomes_the_picture_a_still_changes
        )],
    ),
    (
        set_up!(|_desk| {}),
        &[test!("stills fit, in the form and in the list", stills_fit)],
    ),
    (
        set_up!(|_desk| {}),
        &[test!(
            "five rows of a still with pictures fit, and a tall form scrolls in itself",
            rows_of_a_still_fit
        )],
    ),
    (
        set_up!(|desk| {
            twenty_templates(&desk).await;
        }),
        &[test!(
            "the window that tidies twenty templates, the one that keeps a still and the form of a still fit",
            templates_fit
        )],
    ),
    (
        set_up!(|_desk| {}),
        &[test!(
            "stills of the third family fit, in the form and in the list",
            stills_of_the_third_family_fit
        )],
    ),
    (
        set_up!(|_desk| {}),
        &[test!(
            "where the prompt differs and what it left out stand on lines of their own in why a still failed",
            reasons_stand_on_lines_of_their_own
        )],
    ),
];
