//! The form: the words and the pictures, and the page as a whole.
use base64::Engine;
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    Group, Hand, LOOKS, MARK_SHOWS, MODEL_B, Page, Rig, box_of, cards_are, choose_model, click,
    enable_reorder, fill, job, long_words, made, nothing_spills, number, photo_on_its_side, play,
    press, shows, to_list, to_workbench, unfold, until_is, wholly_in_sight, within,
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
    assert_eq!(
        page.js("return desk.words().value;", Value::Null).await,
        words,
        "the words stay in the form"
    );
    unfold(&page, 0).await;
    click(&page, "desk.text('詳しく', desk.detail())", Value::Null).await;
    for said in [
        "A video of: 猫が窓の外を見て、こちらへ振り向く",
        "の動画です。",
    ] {
        page.until(
            &format!("the detail stage says {said}"),
            "return desk.detail().textContent.includes(arguments[0]);",
            json!([said]),
        )
        .await;
    }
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
    fill(page, "desk.words()", &long_words()).await;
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
    // the pictures of a video, the reference pictures among them, stand above its words, as
    // the picture a still changes does; of its words the setting stands above the timeline
    for theme in ["dark", "light"] {
        for width in [1280, 360] {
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
    // two columns on a wide window, the list on the left and the stage on the right;
    // one focused pane at a time on a narrow window via the mobile 3-tab bar
    to_workbench(page).await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        let at = format!("{theme}, {width}px");
        if width >= 800 {
            let form = box_of(page, "document.querySelector('form')", Value::Null).await;
            let videos = box_of(page, "desk.one('list', '作った動画')", Value::Null).await;
            assert!(
                videos[0] + videos[2] <= form[0],
                "{at}: {videos:?} {form:?}"
            );
            nothing_spills(page, &at).await;
        } else {
            to_workbench(page).await;
            let form = box_of(page, "document.querySelector('form')", Value::Null).await;
            assert!(
                form[0] < 16.0 && form[2] > f64::from(width) - 32.0,
                "{at}: {form:?}"
            );
            nothing_spills(page, &format!("{at}, mobile create")).await;
            to_list(page).await;
            let videos = box_of(page, "desk.one('list', '作った動画')", Value::Null).await;
            assert!(
                videos[0] < 16.0 && videos[2] > f64::from(width) - 32.0,
                "{at}: {videos:?}"
            );
            nothing_spills(page, &format!("{at}, mobile list")).await;
        }
    }
    page.look("dark", 1280, 800).await;
    unfold(page, 0).await;
    click(
        page,
        "desk.one('button', 'コマを切り出す', desk.detail())",
        Value::Null,
    )
    .await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        shows(
            page,
            "desk.one('group', 'コマを切り出す', desk.detail())",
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
    if width >= 800 {
        // the workbench stays in sight while the list scrolls
        to_workbench(page).await;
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

    // the tabs and what opens from them
    unfold(page, 1).await;
    click(
        page,
        "desk.one('button', 'ラベルを移す', desk.detail())",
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
    page.look("dark", 1280, 800).await;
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
        to_list(page).await;
        nothing_spills(page, &format!("{theme}, {width}px, a failed export")).await;
        page.shot(&format!("export-failed-{theme}-{width}"), true)
            .await;
    }
    page.look("dark", 1280, 800).await;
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
        to_list(page).await;
        nothing_spills(page, &format!("{theme}, {width}px, an export done")).await;
        page.shot(&format!("export-done-{theme}-{width}"), true)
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

/// A frame cut out of the video in the open detail stage.
const CUT: &str = "desk.one('group', 'コマを切り出す', desk.detail())";

/// Waits until the frame cut out of the video in the detail stage is the `frame`th of 24.
async fn at_frame(page: &Page, frame: u32) {
    page.until(
        &format!("the frame is {frame} / 24"),
        &format!("return desk.one('status', 'コマ', {CUT})?.textContent.trim() === arguments[0];"),
        json!([format!("{frame} / 24")]),
    )
    .await;
}

async fn a_frame_becomes_a_picture_of_the_next_video(page: Arc<Page>, desk: Arc<Rig>) {
    page.look("light", 1280, 900).await;
    page.open(&desk.url("/")).await;
    fill(&page, "desk.words()", "一本目").await;
    click(&page, "desk.text('縦')", Value::Null).await;
    click(&page, "desk.make()", Value::Null).await;
    cards_are(&page, 1, true).await;
    click(&page, "desk.text('横')", Value::Null).await;
    unfold(&page, 0).await;
    click(
        &page,
        "desk.one('button', 'コマを切り出す', desk.detail())",
        Value::Null,
    )
    .await;
    for frame in [2, 3] {
        click(
            &page,
            &format!("desk.one('button', '次のコマ', {CUT})"),
            Value::Null,
        )
        .await;
        at_frame(&page, frame).await;
    }
    click(
        &page,
        &format!("desk.one('button', '開始画', {CUT})"),
        Value::Null,
    )
    .await;
    shows(
        &page,
        "desk.one('button', '開始画を替える', desk.slot('開始画'))",
        Value::Null,
    )
    .await;
    until_is(
        &page,
        "the page is where it was",
        "return window.scrollY;",
        Value::Null,
        json!(0),
    )
    .await;

    // return to the detail stage; scrub to the end; the last frame becomes the last picture
    unfold(&page, 0).await;
    click(
        &page,
        "desk.one('button', 'コマを切り出す', desk.detail())",
        Value::Null,
    )
    .await;
    page.js(
        "const video = desk.detail().querySelector('video'); video.currentTime = video.duration;",
        Value::Null,
    )
    .await;
    at_frame(&page, 24).await;
    click(
        &page,
        &format!("desk.one('button', '終了画', {CUT})"),
        Value::Null,
    )
    .await;
    shows(
        &page,
        "desk.one('button', '終了画を替える', desk.slot('終了画'))",
        Value::Null,
    )
    .await;
    fill(&page, "desk.words()", "二本目").await;
    click(&page, "desk.make()", Value::Null).await;
    cards_are(&page, 2, true).await;

    // the pictures are frames the browser drew of the video, and not the same frame
    let next = job(&desk, "二本目").await;
    let id = next["id"].as_str().unwrap();
    let mut pictures = Vec::new();
    for file in ["first.png", "last.png"] {
        let answer = desk
            .http
            .get(desk.url(&format!("/api/jobs/{id}/pictures/{file}")))
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), 200, "{file}");
        pictures.push(answer.bytes().await.unwrap());
    }
    assert!(pictures[0].len() > 500, "the first picture is a frame");
    assert_ne!(pictures[0], pictures[1], "the frames differ");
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
    page.look("light", 400, 500).await;
    page.open(&desk.url("/")).await;
    to_list(&page).await;
    cards_are(&page, 2, true).await;
    unfold(&page, 1).await;
    let header = box_of(&page, "document.querySelector('header')", Value::Null).await;
    let edit = "desk.one('button', '直して作る', desk.detail())";

    // narrow window: putting a job back switches to the creation workbench with words in sight
    click(&page, edit, Value::Null).await;
    let (top, bottom) = words_at_rest(&page).await;
    assert!(top >= header[3], "the words {top} are not under the header");
    assert!(bottom <= 500.0, "the words end at {bottom}, in the window");

    // two columns on a wide, low window: the right stage scrolls in itself, its words as tall as ever
    let tall = bottom - top;
    page.look("light", 1280, 360).await;
    click(&page, "desk.text('詳しい設定')", Value::Null).await;
    let (top, bottom) = words_at_rest(&page).await;
    assert!(
        (bottom - top - tall).abs() < 0.01,
        "the words are {} tall, as they were ({tall})",
        bottom - top
    );
    page.js(
        "const stage = document.querySelector('.desk > .stage'); stage.scrollTop = stage.scrollHeight;",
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
    click(&page, edit, Value::Null).await;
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
            "a photo turned by its EXIF data is upright in the slot and on the card",
            a_photo_turned_by_its_exif_data_is_upright_in_the_slot_and_on_the_card
        )],
    ),
    (
        set_up!(|desk| {
            five_labels(&desk).await;
        }),
        &[test!("nothing spills sideways", nothing_spills_sideways)],
    ),
];
