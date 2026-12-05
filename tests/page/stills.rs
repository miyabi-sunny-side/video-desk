//! Stills: the form that orders them, and their cards.
use base64::Engine;
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    Group, IMAGE_B, IMAGE_Q, IMAGE_Q_FULL, LOOKS, LOOKS_AT_800, Page, Rig, aim, box_of, cards_are,
    choose_model, click, fill, in_sight, made, nothing_spills, number, png, press, shows, to_list,
    to_workbench, unfold, within,
};

/// Chooses the creation mode (`動画` -> `構図ガチャ`, `静止画` -> `キーフレーム`, or `本動画`).
async fn pick_kind(page: &Page, name: &str) {
    let mode = match name {
        "動画" => "ラフ動画",
        "静止画" => "KF候補",
        other => other,
    };
    click(
        page,
        "desk.text(arguments[0], desk.one('group', '作成モード'))",
        json!([mode]),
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
    // 1-tap 最終コマで KF候補作成 drops a lossless PNG straight into 作業場 with provenance link
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    click(
        &page,
        "desk.one('button', '最終コマで KF候補作成', desk.detail())",
        Value::Null,
    )
    .await;
    cards_are(&page, 2, false).await;
    shows(
        &page,
        "desk.one('group', 'この動画から作った KF', desk.detail())",
        Value::Null,
    )
    .await;
    click(
        &page,
        "desk.detail().querySelector('.prov-chip')",
        Value::Null,
    )
    .await;
    shows(
        &page,
        "desk.one('button', /元の動画を開く/, desk.detail())",
        Value::Null,
    )
    .await;
    page.until(
        "the captured still image is painted",
        "const img = desk.detail()?.querySelector('img'); return Boolean(img && img.complete && img.naturalWidth > 0);",
        Value::Null,
    )
    .await;
    page.shot("still-from-frame-dark", true).await;
    // And もう 1 段補正 still brings the captured frame into the keyframe workbench when desired
    click(
        &page,
        "desk.one('button', 'もう 1 段補正', desk.detail())",
        Value::Null,
    )
    .await;
    in_sight(&page, "desk.stillWords()", Value::Null).await;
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
    to_workbench(&page).await;
    desk.set("comfy_error", "");
    fill(&page, "desk.stillWords()", "失敗する静止画").await;
    click(&page, "desk.make()", Value::Null).await;
    newest_is(&page, Some("ComfyUI で静止画を作れませんでした")).await;
    to_workbench(&page).await;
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

    // still and video detail action bars & reroll bars stay within the window in every look
    page.look("light", 1280, 800).await;
    unfold(&page, 0).await;
    for (theme, width) in LOOKS_AT_800 {
        let at = format!("{theme}, {width}px, still-detail");
        page.look(theme, width, 800).await;
        buttons_within(
            &page,
            "desk.one('group', 'このテイクへの操作', desk.detail())",
            width,
            &at,
        )
        .await;
        buttons_within(
            &page,
            "desk.one('group', '追加テイク', desk.detail())",
            width,
            &at,
        )
        .await;
        nothing_spills(&page, &at).await;
        page.shot(&format!("stills-{theme}-{width}"), true).await;
    }
    page.look("light", 1280, 800).await;
    unfold(&page, 2).await;
    for (theme, width) in LOOKS_AT_800 {
        let at = format!("{theme}, {width}px, video-detail");
        page.look(theme, width, 800).await;
        buttons_within(
            &page,
            "desk.one('group', 'このテイクへの操作', desk.detail())",
            width,
            &at,
        )
        .await;
        buttons_within(
            &page,
            "desk.one('group', '追加テイク', desk.detail())",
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
        ("dark", 800),
        ("light", 800),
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
    // two columns: the creation body scrolls in itself while the primary submit stays anchored in the footer
    page.look("dark", 1280, 640).await;
    let scrolls = page
        .js(
            "const body = document.querySelector('.desk > .stage .order-body'); return [body.scrollHeight > body.clientHeight + 1, getComputedStyle(body).overflowY];",
            Value::Null,
        )
        .await;
    assert_eq!(
        scrolls,
        json!([true, "auto"]),
        "the creation body scrolls in itself"
    );
    page.js(
        "document.querySelector('.desk > .stage .order-body').scrollTop = 1e6;",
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

/// Imports a keyframe directly via the API for Storyboard layout and bridging checks.
async fn import_kf(desk: &Rig, title: &str, width: u32, height: u32) -> String {
    let part = reqwest::multipart::Part::bytes(png(width, height))
        .file_name("kf.png")
        .mime_str("image/png")
        .unwrap();
    let form = reqwest::multipart::Form::new()
        .text("label", "default")
        .text("title", title.to_owned())
        .part("picture", part);
    let answer = desk
        .http
        .post(desk.url("/api/jobs/keyframe"))
        .multipart(form)
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 201, "import keyframe {title}");
    let body: Value = answer.json().await.unwrap();
    body["id"].as_str().unwrap().to_owned()
}

/// Director's Storyboard end-to-end: 2 imported keyframes -> 1-tap `KF 1 → KF 2 の本動画カットを撮る`
/// bridges them at 2step -> cut appears between KF 1 and KF 2 -> fits cleanly across dark/light
/// and desktop/mobile viewports without horizontal spill.
async fn storyboard_fits_and_bridges_keyframes(page: Arc<Page>, desk: Arc<Rig>) {
    page.look("dark", 1280, 800).await;
    page.open(&desk.url("/")).await;
    let sb = "desk.one('region', '絵コンテ')";
    shows(&page, sb, Value::Null).await;
    shows(
        &page,
        &format!("desk.one('button', 'KF 1 → KF 2 の本動画カットを撮る', {sb})"),
        Value::Null,
    )
    .await;
    // 1-tap bridge opens 本動画 with 開始画 + 終了画 + Storyboard banner + 2step default
    click(
        &page,
        &format!("desk.one('button', 'KF 1 → KF 2 の本動画カットを撮る', {sb})"),
        Value::Null,
    )
    .await;
    shows(
        &page,
        "desk.one('button', '開始画を替える', desk.slot('開始画'))",
        Value::Null,
    )
    .await;
    shows(
        &page,
        "desk.one('button', '終了画を替える', desk.slot('終了画'))",
        Value::Null,
    )
    .await;
    shows(
        &page,
        "desk.text('絵コンテ：KF 1 → KF 2 の本動画カット')",
        Value::Null,
    )
    .await;
    fill(&page, "desk.words()", "笑顔でこちらを向くカット").await;
    click(&page, "desk.make()", Value::Null).await;
    shows(
        &page,
        &format!("desk.text('カット 1→2', {sb})"),
        Value::Null,
    )
    .await;
    page.until(
        "the bridging cut is finished",
        "return document.querySelector('[data-cut] video') !== null;",
        Value::Null,
    )
    .await;

    // Inspect across dark/light desktop viewports
    for (theme, width) in LOOKS {
        let at = format!("storyboard {theme} {width}px");
        page.look(theme, width, 800).await;
        nothing_spills(&page, &at).await;
        page.shot(&format!("storyboard-{theme}-{width}"), true)
            .await;
    }

    // Open the cut in detail view on desktop and verify clean 1-row header + reroll bar
    page.look("dark", 1280, 800).await;
    click(
        &page,
        "document.querySelector('[data-cut] .cut-main')",
        Value::Null,
    )
    .await;
    shows(&page, "desk.detail()", Value::Null).await;
    shows(
        &page,
        "desk.one('button', '＋3', desk.detail())",
        Value::Null,
    )
    .await;
    nothing_spills(&page, "storyboard cut detail dark 1280px").await;
    page.shot("storyboard-detail-dark-1280", true).await;
    page.look("light", 1280, 800).await;
    nothing_spills(&page, "storyboard cut detail light 1280px").await;
    page.shot("storyboard-detail-light-1280", true).await;

    verify_wide_stage_and_row_menu(&page).await;
    verify_deep_url_reload(&page, &desk).await;
}

/// Verifies wide detail mode fills 100% of the viewport with zero document/stage scrollbars so `< >` controls stay fixed.
async fn assert_wide_fits_viewport(page: &Page, theme: &str, width: u32, height: u32) {
    page.look(theme, width, height).await;
    let media_pane = box_of(
        page,
        "desk.detail().querySelector('.media-pane')",
        Value::Null,
    )
    .await;
    let body_pane = box_of(page, "desk.detail().querySelector('.body')", Value::Null).await;
    assert!(
        body_pane[0] >= media_pane[0] + media_pane[2] - 1.0
            && (body_pane[1] - media_pane[1]).abs() <= 4.0,
        "wide detail splits into media left + takes sidebar right ({theme} {width}x{height}): media={media_pane:?}, body={body_pane:?}"
    );
    let fit = page
        .js(
            "const stage = document.querySelector('.desk > .stage'); \
             const head = desk.detail().querySelector('.detail-head').getBoundingClientRect(); \
             const media = desk.detail().querySelector('.media-pane').getBoundingClientRect(); \
             return { \
               docScroll: document.documentElement.scrollHeight, \
               winH: window.innerHeight, \
               stageScroll: stage.scrollHeight, \
               stageClient: stage.clientHeight, \
               headTop: head.top, \
               headBottom: head.bottom, \
               mediaBottom: media.bottom \
             };",
            Value::Null,
        )
        .await;
    let doc_scroll = number(&fit["docScroll"]);
    let win_h = number(&fit["winH"]);
    let stage_scroll = number(&fit["stageScroll"]);
    let stage_client = number(&fit["stageClient"]);
    assert!(
        doc_scroll <= win_h + 1.0,
        "wide mode must not produce a document scrollbar ({theme} {width}x{height}): {fit}"
    );
    assert!(
        stage_scroll <= stage_client + 1.0,
        "wide mode stage must not scroll outer detail header out of sight ({theme} {width}x{height}): {fit}"
    );
    assert!(
        number(&fit["headTop"]) >= 0.0 && number(&fit["headBottom"]) <= win_h,
        "detail header (< > controls) stays inside viewport ({theme} {width}x{height}): {fit}"
    );
    assert!(
        number(&fit["mediaBottom"]) <= win_h + 1.0,
        "video/media fits wholly inside viewport ({theme} {width}x{height}): {fit}"
    );
    nothing_spills(page, &format!("storyboard wide {theme} {width}x{height}")).await;
    if height == 800 {
        page.shot(&format!("storyboard-wide-{theme}-{width}"), true)
            .await;
    }
}

/// Verifies `<| / |>` wide stage mode (left column collapse & expand) and right-click row menu on `作業場`.
async fn verify_wide_stage_and_row_menu(page: &Page) {
    page.look("dark", 1280, 800).await;
    let stage_before = box_of(
        page,
        "document.querySelector('.desk > .stage')",
        Value::Null,
    )
    .await;
    click(page, "desk.one('button', '左カラムをたたむ')", Value::Null).await;
    shows(page, "desk.one('button', '左カラムを開く')", Value::Null).await;
    let stage_wide = box_of(
        page,
        "document.querySelector('.desk > .stage')",
        Value::Null,
    )
    .await;
    assert!(
        stage_wide[2] > stage_before[2] + 300.0 && stage_wide[2] >= 1200.0,
        "wide stage should expand across the viewport: before={stage_before:?}, wide={stage_wide:?}"
    );
    // In wide mode, media stays on the left and the selection body (reroll + actions + takes) sits beside it on the right,
    // fitting 100% inside the viewport with zero document scrollbar or outer stage scrollbar so < > controls never escape.
    for (theme, width, height) in [
        ("dark", 1280, 800),
        ("dark", 1280, 680),
        ("light", 1280, 800),
    ] {
        assert_wide_fits_viewport(page, theme, width, height).await;
    }

    page.look("dark", 1280, 800).await;
    click(page, "desk.one('button', '左カラムを開く')", Value::Null).await;
    shows(page, "desk.one('button', '左カラムをたたむ')", Value::Null).await;
    let stage_restored = box_of(
        page,
        "document.querySelector('.desk > .stage')",
        Value::Null,
    )
    .await;
    assert!(
        (stage_restored[2] - stage_before[2]).abs() <= 2.0,
        "reopening left column restores original stage width: before={stage_before:?}, restored={stage_restored:?}"
    );

    click(page, "desk.one('button', /^作業場/)", Value::Null).await;
    shows(page, "desk.cards()[0]", Value::Null).await;
    press(
        page,
        "desk.cards()[0].querySelector(':scope > .toggle')",
        Value::Null,
        "right",
    )
    .await;
    let row_menu = "desk.one('menu', '仕事の操作')";
    shows(page, row_menu, Value::Null).await;
    shows(
        page,
        &format!("desk.one('menuitem', 'プロンプトと設定画をコピー', {row_menu})"),
        Value::Null,
    )
    .await;
    shows(
        page,
        &format!("desk.one('menuitem', '削除', {row_menu})"),
        Value::Null,
    )
    .await;
    let menu_box = box_of(page, row_menu, Value::Null).await;
    within(menu_box, 0.0, 1280.0, "row context menu dark 1280px");
    page.shot("row-menu-dark-1280", false).await;
    page.key("Escape").await;
    page.until(
        "row context menu closed",
        "return document.querySelector('[role=\"menu\"][aria-label=\"仕事の操作\"]') === null;",
        Value::Null,
    )
    .await;
}

/// Verifies deep URL reload in real Chromium restores the open job detail and view query from URL alone.
async fn verify_deep_url_reload(page: &Page, desk: &Rig) {
    let current = page
        .js(
            "return { path: window.location.pathname + window.location.search, job: desk.detail().dataset.job };",
            Value::Null,
        )
        .await;
    let path = current["path"].as_str().unwrap();
    let job_id = current["job"].as_str().unwrap();
    assert!(
        path.starts_with(&format!("/labels/default/jobs/{job_id}")),
        "URL tracks open job detail: {path}"
    );
    assert!(
        path.contains("view=all"),
        "URL tracks active shelf view: {path}"
    );
    page.open(&desk.url(path)).await;
    page.until(
        "reloading deep URL reopens the same job detail",
        "return desk.detail()?.dataset.job === arguments[0];",
        json!([job_id]),
    )
    .await;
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
        set_up!(|desk| {
            import_kf(&desk, "0秒 立ち姿", 64, 36).await;
            import_kf(&desk, "5秒 振り向き", 64, 36).await;
        }),
        &[test!(
            "the Director Storyboard bridges two keyframes in 1 tap and fits every viewport",
            storyboard_fits_and_bridges_keyframes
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
