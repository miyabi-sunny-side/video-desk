//! The form: the words and the pictures, and the page as a whole.
use base64::Engine;
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    Group, Hand, LOOKS, MARK_SHOWS, MODEL_B, Page, Rig, box_of, cards_are, choose_model, click,
    enable_reorder, fill, job, jobs, long_words, made, nothing_spills, number, photo_on_its_side,
    play, png, press, shows, to_list, to_workbench, unfold, until_is, wholly_in_sight, within,
};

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
    fill(&page, "desk.words()", words).await;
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
    shows(&page, "desk.detail()", Value::Null).await;
    to_workbench(&page).await;
    assert_eq!(
        page.js("return desk.words().value;", Value::Null).await,
        words,
        "the words stay in the form"
    );
    unfold(&page, 0).await;
    click(&page, "desk.text('詳しく', desk.detail())", Value::Null).await;
    page.until(
        "the detail stage shows the written prompt",
        "return desk.detail().textContent.includes(arguments[0]);",
        json!(["A video of: 猫が窓の外を見て、こちらへ振り向く"]),
    )
    .await;
    assert_eq!(
        page.js(
            "return desk.detail().querySelector('.gist') === null;",
            Value::Null
        )
        .await,
        Value::Bool(true),
        "no redundant gist line is rendered under the timeline"
    );
    page.shot("done-dark", true).await;
}

/// The newest card.
const NEWEST: &str = "desk.cards().at(-1)";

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
    let mode = "desk.text('本動画カット', desk.one('group', '作成モード'))";
    click(page, mode, Value::Null).await;
    fill(page, "desk.words()", &long_words()).await;
    let first = "desk.one('button', undefined, desk.slot('開始画'))";
    click(page, first, Value::Null).await;
    let pick_first = "desk.one('button', 'office.png', desk.dialog('開始画を選ぶ'))";
    click(page, pick_first, Value::Null).await;
    let add_ref = "desk.one('button', undefined, desk.slot('設定画'))";
    click(page, add_ref, Value::Null).await;
    let refs = "desk.dialog('設定画を選ぶ')";
    click(
        page,
        &format!("desk.one('tab', 'すべて', {refs})"),
        Value::Null,
    )
    .await;
    click(
        page,
        &format!("desk.one('button', 'office.png', {refs})"),
        Value::Null,
    )
    .await;
    click(
        page,
        &format!("desk.one('button', 'other.png', {refs})"),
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
    // the pictures of a video, the reference pictures among them, stand above its words, as
    // the picture a still changes does; of its words the setting stands above the timeline
    for theme in ["dark", "light"] {
        for width in [1280, 800] {
            let at = format!("{theme}, {width}px, the pictures of a video");
            page.look(theme, width, 800).await;
            let setting = box_of(page, "desk.setting()", Value::Null).await;
            let words = box_of(page, "desk.words()", Value::Null).await;
            assert!(
                setting[1] + setting[3] <= words[1],
                "{at}: the setting {setting:?} above the timeline {words:?}"
            );
            for found in [setting, words] {
                within(found, 0.0, f64::from(width), &at);
            }
            let slots = page
                .js(
                    "return [...document.querySelectorAll('form .slots > .slot')].map(desk.box);",
                    Value::Null,
                )
                .await;
            let slots = slots.as_array().unwrap();
            assert_eq!(slots.len(), 5, "{at}: 開始画, 終了画 and three 設定画");
            for slot in slots {
                let slot = [0, 1, 2, 3].map(|n| number(&slot[n]));
                assert!(
                    slot[1] + slot[3] <= setting[1],
                    "{at}: {slot:?} {setting:?}"
                );
            }
            nothing_spills(page, &at).await;
        }
    }
    // the shortest length, so that its card is among those measured, and the model with the
    // long name, in the form and on the detail stage
    click(page, "desk.text('1 秒')", Value::Null).await;
    choose_model(page, MODEL_B).await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        let models = box_of(page, "desk.model()", Value::Null).await;
        assert!(
            models[0] >= 0.0 && models[0] + models[2] <= f64::from(width) + 0.5,
            "{theme}, {width}px: the models {models:?}"
        );
        nothing_spills(page, &format!("{theme}, {width}px, model checkboxes")).await;
    }
}

/// A video made of the form, one that failed, and detail stage checks.
async fn the_cards_spill_nothing(page: &Page, desk: &Rig) {
    page.look("dark", 1280, 800).await;
    click(page, "desk.make()", Value::Null).await;
    page.until(
        "the video is made",
        &format!("return {NEWEST}?.dataset.phase === 'done';"),
        Value::Null,
    )
    .await;
    unfold(page, 0).await;
    page.until(
        "its detail stage says it is of one second",
        "return desk.detail().textContent.includes('・1 秒');",
        Value::Null,
    )
    .await;
    // two columns on desktop: the list on the left and the stage on the right
    to_workbench(page).await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        let at = format!("{theme}, {width}px");
        let form = box_of(page, "document.querySelector('form')", Value::Null).await;
        let videos = box_of(page, "desk.one('list', '作った動画')", Value::Null).await;
        assert!(
            videos[0] + videos[2] <= form[0],
            "{at}: {videos:?} {form:?}"
        );
        nothing_spills(page, &at).await;
    }
    page.look("dark", 1280, 800).await;
    unfold(page, 0).await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        shows(
            page,
            "desk.one('button', '最終コマで KF候補作成', desk.detail())",
            Value::Null,
        )
        .await;
    }
    // another job: the same words once more would be another take of the first
    page.look("dark", 1280, 800).await;
    to_workbench(page).await;
    desk.set("comfy_error", "");
    fill(page, "desk.words()", &format!("{}。", long_words())).await;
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

/// Detail stage open, a card in hand in reorder mode, and each window and menu that opens over
/// the page, in one look.
async fn what_opens_spills_nothing(page: &Page, theme: &str, width: u32) {
    let at = format!("{theme}, {width}px");
    page.look(theme, width, 800).await;
    page.js("window.scrollTo(0, 0);", Value::Null).await;
    // inspect both jobs in the focused detail stage with details open
    for n in 0..2 {
        unfold(page, n).await;
        let detail = "desk.text('詳しく', desk.detail())";
        let open = format!("return {detail}.closest('details').open;");
        if page.js(&open, Value::Null).await != json!(true) {
            click(page, detail, Value::Null).await;
        }
        nothing_spills(page, &format!("{at}, detail {n}")).await;
    }
    page.shot(&format!("all-{theme}-{width}"), true).await;
    // a card in hand in explicit reorder mode: the rows stay compact and nothing spills
    enable_reorder(page).await;
    let mut hand = Hand::new(page);
    hand.take(1, 300.0, 12.0).await;
    hand.over(0, true).await;
    page.until("the line shows where it goes", MARK_SHOWS, Value::Null)
        .await;
    nothing_spills(page, &format!("{at}, a card in hand")).await;
    page.shot(&format!("sorting-{theme}-{width}"), false).await;
    page.key("Escape").await;
    hand.drop().await;
    // the workbench stays in sight while the list scrolls
    to_workbench(page).await;
    page.js(
        "window.scrollTo(0, document.body.scrollHeight);",
        Value::Null,
    )
    .await;
    let check_target = if width >= 1280 {
        "desk.make()"
    } else {
        "desk.words()"
    };
    page.until(
        "the workbench stays in sight",
        &format!("return desk.inView({check_target}).then((seen) => seen > 0);"),
        Value::Null,
    )
    .await;
    page.js("window.scrollTo(0, 0);", Value::Null).await;
    to_workbench(page).await;
    click(
        page,
        "desk.one('button', undefined, desk.slot('終了画'))",
        Value::Null,
    )
    .await;
    shows(page, "desk.one('dialog')", Value::Null).await;
    nothing_spills(page, &format!("{at}, the pictures to choose from")).await;
    page.key("Escape").await;

    // the tabs and what opens from them (ラベルを移す lives in the header ⋯ menu)
    unfold(page, 1).await;
    click(
        page,
        "desk.one('button', 'この仕事のメニュー', desk.detail())",
        Value::Null,
    )
    .await;
    click(
        page,
        "desk.one('menuitem', 'ラベルを移す', desk.menu())",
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

/// Joining a label's videos into a downloadable MP4: a failure with its reason, then the result.
async fn the_export_spills_nothing(page: &Page, desk: &Rig) {
    page.look("dark", 1280, 800).await;
    play(page, "未分類").await;
    let done = jobs(desk, "default")
        .await
        .into_iter()
        .find(|j| j["phase"] == "done")
        .unwrap();
    let video_path = desk.path(&format!(
        "state/jobs/{}/video.mp4",
        done["id"].as_str().unwrap()
    ));
    let original = std::fs::read(&video_path).unwrap();
    std::fs::write(&video_path, b"not a valid video").unwrap();
    click(
        page,
        "desk.one('button', 'MP4 を書き出す', desk.player())",
        Value::Null,
    )
    .await;
    until_is(
        page,
        "the export fails",
        "return desk.one('status', undefined, desk.exportRow())?.textContent.trim();",
        Value::Null,
        json!("動画をつなげませんでした"),
    )
    .await;
    click(page, "desk.text('詳しく', desk.exportRow())", Value::Null).await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        to_list(page).await;
        nothing_spills(page, &format!("{theme}, {width}px, a failed export")).await;
        page.shot(&format!("export-failed-{theme}-{width}"), true)
            .await;
    }
    page.look("dark", 1280, 800).await;
    std::fs::write(&video_path, &original).unwrap();
    click(
        page,
        "desk.one('button', 'もう一度書き出す', desk.exportRow())",
        Value::Null,
    )
    .await;
    shows(
        page,
        "desk.one('link', 'MP4 をダウンロード', desk.exportRow())",
        Value::Null,
    )
    .await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        to_list(page).await;
        nothing_spills(page, &format!("{theme}, {width}px, an export done")).await;
        page.shot(&format!("export-done-{theme}-{width}"), true)
            .await;
    }
}

/// Five labels, including one with a long name.
async fn five_labels(desk: &Rig) {
    for name in [
        "解説",
        "長い名前のラベルを横に並べて確かめる",
        "別室",
        "下書き",
        "保管",
    ] {
        let answer = desk
            .http
            .post(desk.url("/api/labels"))
            .json(&json!({"name": name}))
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), 201, "the label {name}");
    }
}

async fn a_frame_becomes_a_picture_of_the_next_video(page: Arc<Page>, desk: Arc<Rig>) {
    page.look("light", 1280, 900).await;
    page.open(&desk.url("/")).await;
    fill(&page, "desk.words()", "一本目").await;
    click(&page, "desk.text('縦 9:16')", Value::Null).await;
    click(&page, "desk.make()", Value::Null).await;
    cards_are(&page, 1, true).await;
    shows(&page, "desk.detail()", Value::Null).await;
    // 1-tap 最終コマで KF候補作成 drops the last frame directly into 作業場 without leaving detail
    click(
        &page,
        "desk.one('button', '最終コマで KF候補作成', desk.detail())",
        Value::Null,
    )
    .await;
    cards_are(&page, 2, false).await;
    until_is(
        &page,
        "the page is where it was",
        "return window.scrollY;",
        Value::Null,
        json!(0),
    )
    .await;

    // Scrub to 0.2s and click 今のコマで KF候補作成 -> drops a second distinct KF候補 directly
    page.js(
        "const video = desk.detail().querySelector('video'); video.currentTime = 0.2;",
        Value::Null,
    )
    .await;
    click(
        &page,
        "desk.one('button', '今のコマで KF候補作成', desk.detail())",
        Value::Null,
    )
    .await;
    cards_are(&page, 3, false).await;

    // The two captured KF候補 stills are real decoded video frames (and differ)
    let mut pictures = Vec::new();
    for words in ["一本目（最終コマ）", "一本目（0.2秒）"] {
        let next = job(&desk, words).await;
        let id = next["id"].as_str().unwrap();
        let answer = desk
            .http
            .get(desk.url(&format!("/api/jobs/{id}/still")))
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), 200, "{words}");
        pictures.push(answer.bytes().await.unwrap());
    }
    assert!(pictures[0].len() > 500, "the captured frame is real");
    assert_ne!(pictures[0], pictures[1], "the two frames differ");
}

/// The size of `img` as the browser decodes it, and the colour at the top of its middle.
const UPRIGHT: &str = "if (!img || !img.complete || img.naturalWidth === 0) { return null; } \
    const canvas = document.createElement('canvas'); \
    canvas.width = img.naturalWidth; canvas.height = img.naturalHeight; \
    const context = canvas.getContext('2d'); context.drawImage(img, 0, 0); \
    const [r, g, b] = context.getImageData(Math.floor(img.naturalWidth / 2), 2, 1, 1).data; \
    return [img.naturalWidth, img.naturalHeight, desk.nearest([r, g, b])];";

async fn a_photo_turned_by_its_exif_data_is_upright_in_the_slot_and_on_the_card(
    page: Arc<Page>,
    desk: Arc<Rig>,
) {
    // which pictures the detail stage shows is page.cards.test.ts's (jsdom); here, the pictures the
    // browser decodes
    page.open(&desk.url("/")).await;
    fill(&page, "desk.words()", "猫が振り向く").await;
    click(
        &page,
        "desk.all('button', undefined, desk.slot('開始画'))[0]",
        Value::Null,
    )
    .await;
    click(
        &page,
        "desk.one('button', 'ファイルから', desk.dialog('開始画を選ぶ'))",
        Value::Null,
    )
    .await;
    let data = base64::engine::general_purpose::STANDARD.encode(photo_on_its_side());
    page.js("desk.handFile(arguments[0], 'photo.jpg');", json!([data]))
        .await;
    // the slot shows the file itself, which the browser turns
    until_is(
        &page,
        "the slot shows the photo upright",
        &format!("const img = desk.slot('開始画').querySelector('img'); {UPRIGHT}"),
        Value::Null,
        json!([20, 40, "red"]),
    )
    .await;
    click(&page, "desk.make()", Value::Null).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    click(&page, "desk.text('詳しく', desk.detail())", Value::Null).await;
    until_is(
        &page,
        "the detail stage shows the photo upright",
        &format!("const img = desk.detail().querySelector('img.used'); {UPRIGHT}"),
        Value::Null,
        json!([20, 40, "red"]),
    )
    .await;
}

/// Where the words of the form begin and end once the page has come to rest: top and bottom.
async fn words_at_rest(page: &Page) -> (f64, f64) {
    let found = page
        .until(
            "the words come to rest",
            "const box = () => desk.box(desk.words()).join(); const before = box(); \
             return new Promise((done) => { let frames = 6; const look = () => { \
               if (--frames > 0) { requestAnimationFrame(look); return; } \
               done(box() === before ? desk.box(desk.words()) : null); }; \
             requestAnimationFrame(look); });",
            Value::Null,
        )
        .await;
    let (y, height) = (number(&found[1]), number(&found[3]));
    (y, y + height)
}

async fn on_a_low_window_the_words_come_into_sight(page: Arc<Page>, desk: Arc<Rig>) {
    // that the words get the focus is page.form.test.ts's (jsdom); here, where they come to
    page.look("light", 1280, 500).await;
    page.open(&desk.url("/")).await;
    to_list(&page).await;
    cards_are(&page, 2, true).await;
    unfold(&page, 1).await;
    let header = box_of(&page, "document.querySelector('header')", Value::Null).await;
    let more = "desk.one('button', 'この仕事のメニュー', desk.detail())";
    let edit_item = "desk.one('menuitem', '条件を丸ごと読み込む', desk.menu())";

    // low desktop window: putting a job back switches to the creation workbench with words in sight
    click(&page, more, Value::Null).await;
    click(&page, edit_item, Value::Null).await;
    let (top, bottom) = words_at_rest(&page).await;
    assert!(top >= header[3], "the words {top} are not under the header");
    assert!(bottom <= 500.0, "the words end at {bottom}, in the window");

    // two columns on a wide, low window: the right stage scrolls in itself, its words as tall as ever
    let tall = bottom - top;
    page.look("light", 1280, 360).await;
    click(
        &page,
        "document.querySelector('form .more summary')",
        Value::Null,
    )
    .await;
    let (top, bottom) = words_at_rest(&page).await;
    assert!(
        (bottom - top - tall).abs() < 0.01,
        "the words are {} tall, as they were ({tall})",
        bottom - top
    );
    page.js(
        "const body = document.querySelector('.desk > .stage .order-body'); body.scrollTop = body.scrollHeight;",
        Value::Null,
    )
    .await;
    page.until(
        "the words are out of sight in part",
        "return desk.inView(desk.words()).then((seen) => seen < 1);",
        Value::Null,
    )
    .await;
    page.js("window.scrollTo(0, 0);", Value::Null).await;
    unfold(&page, 0).await;
    click(&page, more, Value::Null).await;
    click(&page, edit_item, Value::Null).await;
    let (top, bottom) = words_at_rest(&page).await;
    assert!(top >= header[3], "the words {top} are not under the header");
    assert!(bottom <= 360.0, "the words end at {bottom}, in the window");
    page.js(
        "desk.make().scrollIntoView({ block: 'center' });",
        Value::Null,
    )
    .await;
    wholly_in_sight(&page, "desk.make()", Value::Null).await;
}

/// The model checkbox row and the main button of the form lie cleanly within `width` without spill.
async fn form_controls_fit(page: &Page, width: u32, at: &str) {
    let models = box_of(page, "desk.model()", Value::Null).await;
    let button = box_of(page, "desk.make()", Value::Null).await;
    within(models, 0.0, f64::from(width), &format!("{at}: models"));
    within(button, 0.0, f64::from(width), &format!("{at}: button"));
    nothing_spills(page, at).await;
}

async fn the_form_fits(page: Arc<Page>, desk: Arc<Rig>) {
    // the model checkboxes and the main button fit cleanly in every look
    page.open(&desk.url("/")).await;
    choose_model(&page, MODEL_B).await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        form_controls_fit(&page, width, &format!("{theme}, {width}px")).await;
        page.shot(&format!("form-{theme}-{width}"), true).await;
    }
}

async fn direct_box_fits(page: &Page) {
    for (theme, width, height) in [
        ("dark", 1280, 800),
        ("light", 1280, 800),
        ("dark", 800, 800),
    ] {
        page.look(theme, width, height).await;
        page.js(
            "desk.detail().querySelector('.direct-box')?.scrollIntoView({ block: 'nearest' });",
            Value::Null,
        )
        .await;
        nothing_spills(page, &format!("direct-box {theme} {width}px")).await;
        page.shot(&format!("direct-cue-{theme}-{width}"), true)
            .await;
    }
    page.look("dark", 1280, 800).await;
}

async fn a_paused_video_accepts_a_directing_cue_and_retakes_cleanly(
    page: Arc<Page>,
    desk: Arc<Rig>,
) {
    let base_prompt = "Anime girl standing on a bright stage.\n\nTimeline:\n- [0s-5s] She dances energetically across the stage.\n\nStyle & Constraints:\n- Audio: Crisp footsteps. No speech.\n\nnon_diegetic_music: N/A";
    let first_id = made(
        &desk,
        &[
            ("instruction", "ステージで踊る少女"),
            ("prompt", base_prompt),
            ("seconds", "5"),
        ],
    )
    .await;
    let first = job(&desk, "ステージで踊る少女").await;
    let first_seed = first["takes"][0]["seed"].as_u64().unwrap();

    page.look("dark", 1280, 800).await;
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;

    page.until(
        "the video is ready",
        "const v = desk.detail().querySelector('video'); return v && v.readyState >= 1;",
        Value::Null,
    )
    .await;
    page.js(
        "const v = desk.detail().querySelector('video'); v.currentTime = 1.0;",
        Value::Null,
    )
    .await;
    page.until(
        "video moved to 1.0s",
        "const v = desk.detail().querySelector('video'); return Math.abs(v.currentTime - 1.0) < 0.25;",
        Value::Null,
    )
    .await;

    click(
        &page,
        "desk.one('button', '演技指導', desk.detail())",
        Value::Null,
    )
    .await;
    shows(
        &page,
        "desk.detail().querySelector('.direct-box')",
        Value::Null,
    )
    .await;
    wholly_in_sight(
        &page,
        "desk.detail().querySelector('.direct-box')",
        Value::Null,
    )
    .await;
    direct_box_fits(&page).await;

    fill(
        &page,
        "desk.detail().querySelector('.direct-input')",
        "カメラを見てニコッと微笑む",
    )
    .await;
    click(
        &page,
        "desk.one('button', '翻訳してリテイク', desk.detail())",
        Value::Null,
    )
    .await;

    cards_are(&page, 2, true).await;
    let all = jobs(&desk, "default").await;
    let retake = all
        .iter()
        .find(|j| j["id"].as_str() != Some(first_id.as_str()))
        .expect("retake job created");
    assert_eq!(
        retake["wording"], "given",
        "directed retake uses spliced prompt directly"
    );
    assert_eq!(
        retake["takes"][0]["seed"].as_u64(),
        Some(first_seed),
        "directed retake preserves viewed take seed"
    );
    let prompt = retake["prompt"].as_str().unwrap_or("");
    assert!(
        prompt.contains("Directing cue: カメラを見てニコッと微笑む."),
        "spliced cue missing from retake prompt: {prompt}"
    );
    assert!(
        prompt.contains("- [0s-1s]"),
        "timeline split missing from retake prompt: {prompt}"
    );
}

async fn ripple_box_fits(page: &Page) {
    for (theme, width, height) in [
        ("dark", 1280, 800),
        ("light", 1280, 800),
        ("dark", 800, 800),
    ] {
        page.look(theme, width, height).await;
        page.js(
            "desk.detail().querySelector('.ripple-box')?.scrollIntoView({ block: 'nearest' });",
            Value::Null,
        )
        .await;
        nothing_spills(page, &format!("ripple-box {theme} {width}px")).await;
        page.shot(&format!("ripple-{theme}-{width}"), true).await;
    }
    page.look("dark", 1280, 800).await;
}

async fn a_paused_video_runs_ripple_frame_edit_retake_cleanly(page: Arc<Page>, desk: Arc<Rig>) {
    let source_id = made(&desk, &[("instruction", "橋を歩く少女"), ("seconds", "5")]).await;

    // Import an edited frame still with provenance pointing at source_id @ 1.5s
    let form = reqwest::multipart::Form::new()
        .text("label", "default")
        .text("title", "赤ジャケット補正")
        .text("milestone", "false")
        .text("source_job", source_id.clone())
        .text("source_take", "1")
        .text("source_time", "1.5")
        .part(
            "picture",
            reqwest::multipart::Part::bytes(png(64, 36))
                .file_name("anchor.png")
                .mime_str("image/png")
                .unwrap(),
        );
    let imported = desk
        .http
        .post(desk.url("/api/jobs/keyframe"))
        .multipart(form)
        .send()
        .await
        .unwrap();
    assert_eq!(imported.status(), 201, "still anchor imported");

    page.look("dark", 1280, 800).await;
    page.open(&desk.url("/")).await;
    cards_are(&page, 2, false).await;
    unfold(&page, 0).await;

    click(
        &page,
        "desk.one('button', 'コマ編集', desk.detail())",
        Value::Null,
    )
    .await;
    shows(
        &page,
        "desk.detail().querySelector('.ripple-box')",
        Value::Null,
    )
    .await;
    wholly_in_sight(
        &page,
        "desk.detail().querySelector('.ripple-box')",
        Value::Null,
    )
    .await;
    ripple_box_fits(&page).await;

    // Select the derived still chip and verify auto-filled timestamp
    click(
        &page,
        "desk.detail().querySelector('.ripple-chip')",
        Value::Null,
    )
    .await;
    page.until(
        "anchor timestamp auto-filled to 1.5s",
        "return desk.detail().querySelector('.ripple-slot .direct-secs')?.value === '1.5';",
        Value::Null,
    )
    .await;

    fill(
        &page,
        "desk.detail().querySelector('.ripple-note')",
        "赤ジャケット",
    )
    .await;
    click(
        &page,
        "desk.one('button', '動画へ反映', desk.detail())",
        Value::Null,
    )
    .await;

    cards_are(&page, 3, false).await;
    cards_are(&page, 2, true).await;
    let all = jobs(&desk, "default").await;
    let rippled = all
        .iter()
        .find(|j| j.get("ripple").is_some_and(|v| !v.is_null()))
        .expect("rippled video job created");
    assert_eq!(
        rippled["source"]["job_id"].as_str(),
        Some(source_id.as_str()),
        "rippled job links back to source video"
    );
    assert_eq!(
        rippled["ripple"]["anchors"].as_array().map(Vec::len),
        Some(1),
        "rippled job records 1 anchor"
    );
    assert!(
        rippled["instruction"]
            .as_str()
            .unwrap_or("")
            .contains("赤ジャケット"),
        "rippled job keeps user note"
    );
}

async fn pick_synthesized_speech(page: &Page) {
    click(
        page,
        "document.querySelector('details.more summary')",
        Value::Null,
    )
    .await;
    click(
        page,
        "desk.one('button', '声工房から選ぶ', document.querySelector('form.order'))",
        Value::Null,
    )
    .await;
    shows(page, "desk.dialog('声工房から選ぶ')", Value::Null).await;
    page.until(
        "voice modal prefills quoted dialogue",
        "return desk.dialog('声工房から選ぶ')?.querySelector('textarea')?.value === 'こんにちは！';",
        Value::Null,
    )
    .await;
    for theme in ["dark", "light"] {
        page.look(theme, 1280, 800).await;
        nothing_spills(page, &format!("speech modal ({theme}, 1280px)")).await;
        page.shot(&format!("speech-modal-{theme}-1280"), false)
            .await;
    }
    page.look("dark", 1280, 800).await;
    click(
        page,
        "desk.one('tab', /履歴から選ぶ/, desk.dialog('声工房から選ぶ'))",
        Value::Null,
    )
    .await;
    page.until(
        "history row shows existing generation",
        "return desk.dialog('声工房から選ぶ')?.textContent.includes('おはよう！') ?? false;",
        Value::Null,
    )
    .await;
    click(
        page,
        "desk.one('tab', '声を作る', desk.dialog('声工房から選ぶ'))",
        Value::Null,
    )
    .await;
    click(
        page,
        "desk.one('radio', 'れん', desk.dialog('声工房から選ぶ'))",
        Value::Null,
    )
    .await;
    click(
        page,
        "desk.one('button', '声を生成', desk.dialog('声工房から選ぶ'))",
        Value::Null,
    )
    .await;
    shows(
        page,
        "desk.one('button', 'この音声を使う', desk.dialog('声工房から選ぶ'))",
        Value::Null,
    )
    .await;
    click(
        page,
        "desk.one('button', 'この音声を使う', desk.dialog('声工房から選ぶ'))",
        Value::Null,
    )
    .await;
}

/// Picking/synthesizing a character voice in the voice studio modal, attaching it as locked
/// lip-sync speech, submitting a video job, and verifying its detail audio player across themes.
async fn speech_studio_modal_and_locked_lipsync_video(page: Arc<Page>, desk: Arc<Rig>) {
    page.look("dark", 1280, 800).await;
    page.open(&desk.url("/")).await;
    shows(&page, "desk.words()", Value::Null).await;
    let initial_bar = page
        .js(
            "return document.querySelector('.speech-bar') !== null;",
            Value::Null,
        )
        .await;
    assert_eq!(initial_bar, json!(false), "speech bar hidden initially");

    fill(
        &page,
        "desk.words()",
        "カメラ目線で「こんにちは！」と微笑む",
    )
    .await;
    pick_synthesized_speech(&page).await;

    shows(&page, "document.querySelector('.speech-bar')", Value::Null).await;
    fill(&page, "document.querySelector('.speech-bar input')", "0.5").await;
    for (theme, width) in [("dark", 1280), ("light", 390)] {
        page.look(theme, width, 800).await;
        to_workbench(&page).await;
        nothing_spills(&page, &format!("attached speech bar ({theme}, {width}px)")).await;
        page.shot(&format!("speech-bar-{theme}-{width}"), false)
            .await;
    }
    page.look("dark", 1280, 800).await;

    click(&page, "desk.make()", Value::Null).await;
    cards_are(&page, 1, true).await;
    shows(&page, "desk.detail()", Value::Null).await;
    click(&page, "desk.text('詳しく', desk.detail())", Value::Null).await;
    shows(
        &page,
        "desk.detail().querySelector('audio.speech-audio')",
        Value::Null,
    )
    .await;
    let detail_ok = page
        .js(
            "const d = desk.detail(); \
             const audio = d?.querySelector('audio.speech-audio'); \
             return Boolean(audio && audio.getAttribute('src')?.endsWith('/speech') && d.textContent.includes('セリフ音声：') && d.textContent.includes('れん'));",
            Value::Null,
        )
        .await;
    assert_eq!(detail_ok, json!(true), "detail view shows speech player");
    page.js(
        "desk.detail()?.querySelector('audio.speech-audio')?.scrollIntoView({ block: 'center' });",
        Value::Null,
    )
    .await;
    for theme in ["dark", "light"] {
        page.look(theme, 1280, 800).await;
        nothing_spills(&page, &format!("speech detail ({theme}, 1280px)")).await;
        page.shot(&format!("speech-detail-{theme}-1280"), false)
            .await;
    }
}

pub(super) const GROUPS: &[Group] = &[
    (
        set_up!(|_desk| {}),
        &[test!(
            "words become a video that plays on the page",
            words_become_a_video
        )],
    ),
    (
        set_up!(|_desk| {}),
        &[test!(
            "a frame of a finished video becomes the first or the last picture of the next one",
            a_frame_becomes_a_picture_of_the_next_video
        )],
    ),
    (
        set_up!(|desk| {
            for words in ["一本目", "二本目"] {
                made(&desk, &[("instruction", words)]).await;
            }
        }),
        &[test!(
            "on a low window the words of the form come into sight and keep their height",
            on_a_low_window_the_words_come_into_sight
        )],
    ),
    (
        set_up!(|_desk| {}),
        &[test!(
            "the model and the main button of the form stand in one row",
            the_form_fits
        )],
    ),
    (
        set_up!(|_desk| {}),
        &[test!(
            "a paused video accepts a directing cue and retakes cleanly",
            a_paused_video_accepts_a_directing_cue_and_retakes_cleanly
        )],
    ),
    (
        set_up!(|_desk| {}),
        &[test!(
            "a paused video runs ripple frame-edit retake cleanly",
            a_paused_video_runs_ripple_frame_edit_retake_cleanly
        )],
    ),
    (
        set_up!(|_desk| {}),
        &[test!(
            "a photo turned by its EXIF data is upright in the slot and on the card",
            a_photo_turned_by_its_exif_data_is_upright_in_the_slot_and_on_the_card
        )],
    ),
    (
        set_up!(|_desk| {}),
        &[test!(
            "speech studio modal and locked lip-sync video render cleanly",
            speech_studio_modal_and_locked_lipsync_video
        )],
    ),
    (
        set_up!(|desk| {
            five_labels(&desk).await;
        }),
        &[test!("nothing spills sideways", nothing_spills_sideways)],
    ),
];
