//! The form: the words, the pictures, the prompt and the window that translates it, and the
//! page as a whole.
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    Group, Hand, LOOKS, MARK_SHOWS, MODEL_B, Page, Rig, box_of, cards_are, click, job, long_words,
    made, nothing_spills, number, play, press, shows, unfold, until_is, wholly_in_sight, within,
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

/// A frame cut out of the video of the first card: the `n`th part of the form it is sent to.
const CUT: &str = "desk.one('group', 'コマを切り出す', desk.cards()[0])";

/// Waits until the frame cut out of the first card's video is the `frame`th of 24.
async fn at_frame(page: &Page, frame: u32) {
    page.until(
        &format!("the frame is {frame} / 24"),
        &format!("return desk.one('status', 'コマ', {CUT})?.textContent.trim() === arguments[0];"),
        json!([format!("{frame} / 24")]),
    )
    .await;
}

async fn a_frame_becomes_a_picture_of_the_next_video(page: Arc<Page>, desk: Arc<Rig>) {
    // the open card, its frames and the form are all in sight: nothing is scrolled to press
    // them; what the frames do otherwise is page.form.test.ts's (jsdom)
    page.look("light", 1280, 900).await;
    page.open(&desk.url("/")).await;
    page.js("desk.fill(desk.words(), '一本目');", Value::Null)
        .await;
    click(&page, "desk.text('縦')", Value::Null).await;
    click(&page, "desk.make()", Value::Null).await;
    cards_are(&page, 1, true).await;
    click(&page, "desk.text('横')", Value::Null).await;
    unfold(&page, 0).await;
    click(
        &page,
        "desk.one('button', 'コマを切り出す', desk.cards()[0])",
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

    // the scrubber is dragged to the end; the last frame becomes the last picture
    page.js(
        "const video = desk.cards()[0].querySelector('video'); video.currentTime = video.duration;",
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
    page.js("desk.fill(desk.words(), '二本目');", Value::Null)
        .await;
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

/// Writes the prompt of the words `words` with the switch on: the LLM writes it.
async fn prompt_written(page: &Page, words: &str) {
    page.js("desk.fill(desk.words(), arguments[0]);", json!([words]))
        .await;
    click(page, "desk.text('prompt を直してから作る')", Value::Null).await;
    click(page, "desk.one('button', 'prompt を書かせる')", Value::Null).await;
    page.until(
        "the prompt is written",
        "return desk.prompt()?.value.includes('Timeline:');",
        Value::Null,
    )
    .await;
}

/// The window that translates a passage of the prompt anew, and what it holds.
const RETRANSLATE: &str = "desk.dialog('訳し直す')";
const TO_ENGLISH: &str = "desk.one('button', '英語にする', desk.dialog('訳し直す'))";
const REPLACE: &str = "desk.one('button', '置き換える', desk.dialog('訳し直す'))";

async fn a_replaced_passage_is_undone_and_done_again(page: Arc<Page>, desk: Arc<Rig>) {
    // what the window does is page.translate.test.ts's (jsdom): here, that the replacement is
    // undone and done again as typing is, by the browser's own editing
    page.open(&desk.url("/")).await;
    prompt_written(&page, "猫が振り向く").await;
    let written = page.js("return desk.prompt().value;", Value::Null).await;
    let written = written.as_str().unwrap().to_owned();
    page.js(
        "const box = desk.prompt(); const at = box.value.indexOf('It begins. Slowly.'); \
         box.focus(); box.setSelectionRange(at, at + 'It begins. Slowly.'.length);",
        Value::Null,
    )
    .await;
    page.key("Shift").await;
    click(&page, "desk.one('button', '訳し直す')", Value::Null).await;
    page.until(
        "the passage is read",
        &format!(
            "return desk.one('textbox', '日本語の訳', {RETRANSLATE})?.value.startsWith('訳: ');"
        ),
        Value::Null,
    )
    .await;
    page.js(
        &format!(
            "desk.fill(desk.one('textbox', '日本語の訳', {RETRANSLATE}), '猫がゆっくり振り向く。');"
        ),
        Value::Null,
    )
    .await;
    click(&page, TO_ENGLISH, Value::Null).await;
    page.until(
        "the new English is there",
        &format!("return document.activeElement === {REPLACE};"),
        Value::Null,
    )
    .await;
    click(&page, REPLACE, Value::Null).await;
    let replaced = written.replace("It begins. Slowly.", "EN: 猫がゆっくり振り向く。");
    let value = "return document.activeElement === desk.prompt() && desk.prompt().value;";
    until_is(
        &page,
        "the passage is replaced",
        value,
        Value::Null,
        json!(replaced),
    )
    .await;
    page.key("Control+z").await;
    until_is(
        &page,
        "the replacement is undone",
        value,
        Value::Null,
        json!(written),
    )
    .await;
    page.key("Control+Shift+z").await;
    until_is(
        &page,
        "the replacement is done again",
        value,
        Value::Null,
        json!(replaced),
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
    cards_are(&page, 2, true).await;
    unfold(&page, 0).await;
    unfold(&page, 1).await;
    let header = box_of(&page, "document.querySelector('header')", Value::Null).await;
    let edit = "desk.one('button', '直して作る', desk.cards()[arguments[0]])";

    // one narrow column: the form is far up the page when a video down the list is put back
    click(&page, edit, json!([1])).await;
    let (top, bottom) = words_at_rest(&page).await;
    assert!(top >= header[3], "the words {top} are not under the header");
    assert!(bottom <= 500.0, "the words end at {bottom}, in the window");

    // two columns on a wide, low window: the form scrolls in itself, its words as tall as ever
    let tall = bottom - top;
    page.look("light", 1280, 420).await;
    click(&page, "desk.text('詳しい設定')", Value::Null).await;
    let (top, bottom) = words_at_rest(&page).await;
    assert!(
        (bottom - top - tall).abs() < 0.01,
        "the words are {} tall, as they were ({tall})",
        bottom - top
    );
    page.js(
        "const form = document.querySelector('form'); form.scrollTop = form.scrollHeight;",
        Value::Null,
    )
    .await;
    page.until(
        "the words are out of sight in part",
        "return desk.inView(desk.words()).then((seen) => seen < 1);",
        Value::Null,
    )
    .await;
    click(&page, edit, json!([0])).await;
    let (top, bottom) = words_at_rest(&page).await;
    assert!(top >= header[3], "the words {top} are not under the header");
    assert!(bottom <= 420.0, "the words end at {bottom}, in the window");
    page.js("desk.make().scrollIntoViewIfNeeded();", Value::Null)
        .await;
    wholly_in_sight(&page, "desk.make()", Value::Null).await;
}

/// Where the model and the main button of the form stand: that they stand in one row within
/// the window `width` wide, the model at the left. Answers with their boxes.
async fn one_row(page: &Page, width: u32, at: &str) -> ([f64; 4], [f64; 4]) {
    let select = box_of(page, "desk.one('combobox', 'モデル')", Value::Null).await;
    let button = box_of(page, "desk.make()", Value::Null).await;
    assert!(select[0] >= 0.0, "{at}: the model {select:?}");
    assert!(
        select[0] + select[2] <= button[0],
        "{at}: {select:?} {button:?}"
    );
    assert!(
        button[0] + button[2] <= f64::from(width),
        "{at}: {button:?}"
    );
    assert!(
        (select[1] + select[3] / 2.0 - (button[1] + button[3] / 2.0)).abs() < 2.0,
        "{at}: one row {select:?} {button:?}"
    );
    (select, button)
}

async fn the_prompt_and_its_window_fit(page: Arc<Page>, desk: Arc<Rig>) {
    // what the prompt and the window say is page.prompt.test.ts's and page.translate.test.ts's
    // (jsdom); here, that each stage fits in every look
    let long = "キーボードを打っていた彼女が、足先で床を軽く蹴って椅子ごと20cmほど下がり、もう一度蹴って椅子を回してこちらへ向き直り、控えめに微笑んで「お疲れ様です」と言う";
    page.open(&desk.url("/")).await;
    page.js(
        "desk.choose(desk.one('combobox', 'モデル'), arguments[0]);",
        json!([MODEL_B]),
    )
    .await;
    let mut before = Vec::new();
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        before.push(one_row(&page, width, &format!("{theme}, {width}px")).await);
        page.shot(&format!("form-{theme}-{width}"), true).await;
    }

    // the switch on, a long prompt written, and what the LLM left out told
    desk.set("llm_forgets", "控えめに微笑んで");
    desk.set("llm_deaf", "");
    page.look("light", 1280, 800).await;
    prompt_written(&page, &long.repeat(2)).await;
    click(
        &page,
        "desk.text('書かれた手順を日本語で読む')",
        Value::Null,
    )
    .await;
    click(&page, "desk.text('8 秒')", Value::Null).await;
    for (n, (theme, width)) in LOOKS.into_iter().enumerate() {
        let at = format!("{theme}, {width}px, a prompt written");
        page.look(theme, width, 800).await;
        nothing_spills(&page, &at).await;
        for button in ["prompt を書かせる", "訳し直す"] {
            let found = box_of(&page, "desk.one('button', arguments[0])", json!([button])).await;
            within(found, 0.0, f64::from(width), &format!("{at}: {button}"));
        }
        // the model and the main button are where they were, one row further down
        let (select, button) = one_row(&page, width, &at).await;
        let now = [select[0], select[2], button[0], button[2]];
        let then = [
            before[n].0[0],
            before[n].0[2],
            before[n].1[0],
            before[n].1[2],
        ];
        assert!(
            now.iter().zip(then).all(|(a, b)| (a - b).abs() < 0.01),
            "{at}: the model and the button stand as they stood: {now:?} {then:?}"
        );
        page.shot(&format!("prompt-{theme}-{width}"), true).await;
    }
    the_window_over_the_prompt_fits(&page, long).await;
    the_question_and_the_card_fit(&page).await;
}

/// The window over the prompt: a long passage read, and written anew, then replaced.
async fn the_window_over_the_prompt_fits(page: &Page, long: &str) {
    page.look("light", 1280, 800).await;
    page.js("desk.prompt().focus();", Value::Null).await;
    page.key("Control+Home").await;
    for _ in 0..3 {
        page.key("ArrowRight").await;
    }
    click(page, "desk.one('button', '訳し直す')", Value::Null).await;
    let japanese = format!("desk.one('textbox', '日本語の訳', {RETRANSLATE})");
    page.until(
        "the passage is read",
        &format!("return {japanese}?.value.startsWith('訳: ');"),
        Value::Null,
    )
    .await;
    page.js(
        &format!("desk.fill({japanese}, arguments[0]);"),
        json!([long]),
    )
    .await;
    click(page, TO_ENGLISH, Value::Null).await;
    page.until(
        "the new English is there",
        &format!("return document.activeElement === {REPLACE};"),
        Value::Null,
    )
    .await;
    for (theme, width) in LOOKS {
        let at = format!("{theme}, {width}px, the window");
        page.look(theme, width, 800).await;
        nothing_spills(page, &at).await;
        let frame = box_of(page, RETRANSLATE, Value::Null).await;
        within(frame, 0.0, f64::from(width), &at);
        assert!(
            frame[1] >= 0.0 && frame[1] + frame[3] <= 800.0,
            "{at}: {frame:?} in the window"
        );
        for button in [TO_ENGLISH, REPLACE] {
            let found = box_of(page, button, Value::Null).await;
            within(
                found,
                frame[0],
                frame[0] + frame[2],
                &format!("{at}: {button}"),
            );
        }
        page.shot(&format!("retranslate-{theme}-{width}"), false)
            .await;
    }
    click(page, REPLACE, Value::Null).await;
    page.until(
        "the window is gone",
        &format!("return {RETRANSLATE} === null;"),
        Value::Null,
    )
    .await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        nothing_spills(page, &format!("{theme}, {width}px, replaced")).await;
    }
}

/// The question before a changed prompt is written over, and the card of the job made of it.
async fn the_question_and_the_card_fit(page: &Page) {
    click(page, "desk.one('button', 'prompt を書かせる')", Value::Null).await;
    shows(page, "desk.dialog('prompt を書き直す')", Value::Null).await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        nothing_spills(page, &format!("{theme}, {width}px, the question")).await;
        page.shot(&format!("prompt-rewrite-{theme}-{width}"), false)
            .await;
    }
    page.key("Escape").await;

    // made: the card of a job that came with its prompt fits as the others do
    click(page, "desk.make()", Value::Null).await;
    page.until(
        "the video is made",
        "return desk.cards().at(-1)?.dataset.phase === 'done';",
        Value::Null,
    )
    .await;
    let last = page
        .js("return desk.cards().length - 1;", Value::Null)
        .await;
    let last = usize::try_from(last.as_u64().unwrap()).unwrap();
    unfold(page, last).await;
    click(
        page,
        "desk.text('詳しく', desk.cards().at(-1))",
        Value::Null,
    )
    .await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        nothing_spills(page, &format!("{theme}, {width}px, made")).await;
        page.shot(&format!("prompt-made-{theme}-{width}"), true)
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
        &[
            test!(
                "a selected passage of the prompt is translated, written anew from its Japanese, and replaced",
                a_replaced_passage_is_undone_and_done_again
            ),
            test!(
                "on a low window the words of the form come into sight and keep their height",
                on_a_low_window_the_words_come_into_sight
            ),
        ],
    ),
    (
        set_up!(|_desk| {}),
        &[test!(
            "the prompt and the window that translates it fit",
            the_prompt_and_its_window_fit
        )],
    ),
    (
        set_up!(|desk| {
            five_labels(&desk).await;
        }),
        &[test!("nothing spills sideways", nothing_spills_sideways)],
    ),
];
