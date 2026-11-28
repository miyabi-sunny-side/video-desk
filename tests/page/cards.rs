//! The cards of the jobs: folded into rows and open, the marks of their kinds, and the
//! colours they are drawn in.
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    Group, Instant, LOOKS_AT_800, Page, Rig, another_take, box_of, cards_are, click, click_at,
    enable_reorder, film, gone, job, made, nothing_spills, number, ordered, pictured, play, sent,
    shows, takes_over, to_list, to_workbench, unfold, until_is, wholly_in_sight,
};

/// The colour of the menu item called `name` in the open job menu, as a computed style says it.
const MENU_COLOUR: &str =
    "return getComputedStyle(desk.one('menuitem', arguments[0], desk.menu())).color;";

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
        click(
            &page,
            "desk.one('button', 'この仕事のメニュー', desk.detail())",
            Value::Null,
        )
        .await;
        until_is(
            &page,
            &format!("この仕事を丸ごと消す is in the colour of danger in the {theme}"),
            MENU_COLOUR,
            json!(["この仕事を丸ごと消す"]),
            danger,
        )
        .await;
        for other in ["条件を直して作り直す", "ラベルを移す"] {
            assert_eq!(
                page.js(MENU_COLOUR, json!([other])).await,
                ink,
                "{other} in the {theme}"
            );
        }
        page.shot(&format!("card-open-{theme}"), true).await;
        page.key("Escape").await;
    }
}

/// What the six cards of `six` were ordered with, in their order.
pub(super) const SIX: [&str; 6] = [
    "猫が窓の外を見る",
    "りんごが机の上で転がる",
    "色の板がゆっくり回る",
    "青い空と白い雲",
    "犬が庭を走る",
    "鳥が木の枝にとまる",
];

/// Waits until the job ordered with `words` stands in `phase`.
async fn stands(desk: &Rig, words: &str, phase: &str) {
    let deadline = Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let job = job(desk, words).await;
        if job["phase"] == phase {
            return;
        }
        assert!(Instant::now() < deadline, "{words}: {job}");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// Lists six jobs: three finished videos, a finished still, one that failed and one in the
/// making, which is held there.
pub(super) async fn six(desk: &Rig) {
    for words in &SIX[..3] {
        made(desk, &[("instruction", words)]).await;
    }
    made(desk, &[("instruction", SIX[3]), ("kind", "still")]).await;
    desk.set("llm_down", "");
    made(desk, &[("instruction", SIX[4])]).await;
    desk.clear("llm_down");
    desk.set("hold", "");
    ordered(desk, &[("instruction", SIX[5])]).await;
    stands(desk, SIX[5], "generating").await;
}

/// Opens the page on the six cards at 1280 by 800.
async fn on_six(page: &Page, desk: &Rig) {
    page.look("light", 1280, 800).await;
    page.open(&desk.url("/")).await;
    cards_are(page, 6, false).await;
}

/// Where the list and the form (or the stage) lie.
async fn columns(page: &Page) -> Value {
    page.js("return desk.columns();", Value::Null).await
}

/// Asserts that `a` is `b` give or take half a pixel, as `toBeCloseTo(b, 0)` does.
fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() < 0.5, "{what}: {a} for {b}");
}

/// The list and the form (or the stage) are the two halves of the whole window, inside its
/// padding.
async fn halves(page: &Page, at: &str) {
    let found = columns(page).await;
    let tracks: Vec<f64> = found["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .map(number)
        .collect();
    let window = number(&found["window"]);
    let padding = [number(&found["padding"][0]), number(&found["padding"][1])];
    assert_eq!(tracks.len(), 2, "{at}: two columns {found}");
    assert!((tracks[0] - tracks[1]).abs() <= 1.0, "{at}: halves {found}");
    assert!(
        number(&found["desk"]["x"]).abs() < f64::EPSILON,
        "{at}: {found}"
    );
    assert!(
        (number(&found["desk"]["width"]) - window).abs() < f64::EPSILON,
        "{at}: {found}"
    );
    close(number(&found["shelf"]["x"]), padding[0], at);
    close(number(&found["shelf"]["width"]), tracks[0], at);
    close(
        padding[0] + tracks[0] + number(&found["gap"]) + tracks[1],
        window - padding[1],
        at,
    );
    // the form, or the stage, is the right half
    assert!(
        number(&found["right"]["x"]) + number(&found["right"]["width"]) / 2.0 > window / 2.0,
        "{at}: the right half {found}"
    );
    nothing_spills(page, at).await;
}

async fn from_800px_the_list_and_the_form_are_halves(page: Arc<Page>, desk: Arc<Rig>) {
    on_six(&page, &desk).await;
    for (width, height) in [(1280, 800), (1920, 1080), (800, 700)] {
        page.look("light", width, height).await;
        halves(&page, &format!("{width}px")).await;
    }
    for (width, height) in [(799, 700), (400, 800), (320, 800)] {
        let at = format!("{width}px");
        page.look("light", width, height).await;
        to_workbench(&page).await;
        let found = columns(&page).await;
        assert_eq!(
            found["tracks"].as_array().unwrap().len(),
            1,
            "{at}: {found}"
        );
        // narrow mobile 3-tab view: creation workbench alone on 作成, shelf alone on 一覧
        assert!(
            found["right"].is_object() && found["shelf"].is_null(),
            "{at} create: {found}"
        );
        nothing_spills(&page, &format!("{at} create")).await;
        to_list(&page).await;
        let listed_cols = columns(&page).await;
        assert!(
            listed_cols["shelf"].is_object() && listed_cols["right"].is_null(),
            "{at} list: {listed_cols}"
        );
        nothing_spills(&page, &format!("{at} list")).await;
    }
}

async fn all_six_rows_fit_in_the_window(page: Arc<Page>, desk: Arc<Rig>) {
    // that every card is a compact row and what each row shows is page.cards.test.ts's (jsdom);
    // here, that the six rows fit the window, without a scroll
    on_six(&page, &desk).await;
    for (n, words) in SIX.iter().enumerate() {
        let row = box_of(&page, "desk.cards()[arguments[0]]", json!([n])).await;
        assert!((row[3] - 64.0).abs() <= 4.0, "{words}: {row:?}");
        assert!(
            row[1] >= 0.0 && row[1] + row[3] <= 800.0,
            "{words}: {row:?}"
        );
    }
    assert_eq!(
        page.js("return window.scrollY;", Value::Null).await,
        json!(0),
        "nothing is scrolled"
    );
    page.shot("folded-dark-1280", true).await;
}

/// Whether the second card is selected in the detail stage.
async fn second_open(page: &Page, open: bool) {
    let expected = if open { json!("true") } else { Value::Null };
    until_is(
        page,
        &format!("the second card is selected: {open}"),
        "return desk.opener(desk.cards()[1]).getAttribute('aria-current');",
        Value::Null,
        expected,
    )
    .await;
}

async fn a_press_on_a_row_opens_and_folds_it(page: Arc<Page>, desk: Arc<Rig>) {
    // selecting a row opens it in the right-hand detail stage; pressing the words, chevron, or
    // thumbnail all reach the row button
    on_six(&page, &desk).await;
    let words = box_of(
        &page,
        "desk.cards()[1].querySelector('.words')",
        Value::Null,
    )
    .await;
    click_at(&page, words[0] + 10.0, words[1] + words[3] / 2.0).await;
    second_open(&page, true).await;
    page.shot("opened-dark-1280", true).await;
    click(
        &page,
        "desk.one('button', '作成窓口へ戻る', desk.detail())",
        Value::Null,
    )
    .await;
    second_open(&page, false).await;
    let thumb = box_of(&page, "desk.cards()[1].querySelector('video')", Value::Null).await;
    click_at(&page, thumb[0] + thumb[2] / 2.0, thumb[1] + thumb[3] / 2.0).await;
    second_open(&page, true).await;
}

async fn a_row_focused_from_the_keyboard_shows_its_ring(page: Arc<Page>, desk: Arc<Rig>) {
    // the keys and the name of the row are page.cards.test.ts's (jsdom); here, the ring the
    // browser draws round the row focused from the keyboard
    on_six(&page, &desk).await;
    enable_reorder(&page).await;
    page.js("desk.grip(0).focus();", Value::Null).await;
    page.key("Tab").await;
    until_is(
        &page,
        "the row has a ring of 2px",
        "const row = desk.opener(desk.cards()[0]); const style = getComputedStyle(row); \
         return [row.matches(':focus-visible'), style.outlineStyle, parseFloat(style.outlineWidth)];",
        Value::Null,
        json!([true, "solid", 2]),
    )
    .await;
    page.shot("row-focus-dark-1280", false).await;
}

async fn while_the_videos_play_the_stage_is_the_right_half(page: Arc<Page>, desk: Arc<Rig>) {
    // which rows play from theirs, the mark of the one on the stage and the folded rows are
    // page.player.test.ts's (jsdom); here, the halves, the marks in sight, and the colour of the
    // card on the stage
    on_six(&page, &desk).await;
    play(&page, "未分類").await;
    halves(&page, "playing").await;
    let found = columns(&page).await;
    assert!(
        number(&found["shelf"]["x"]) < number(&found["right"]["x"]),
        "the list is at the left: {found}"
    );
    for n in 0..3 {
        shows(&page, "desk.fromMark(arguments[0])", json!([n])).await;
    }
    click(&page, "desk.fromMark(2)", Value::Null).await;
    page.until(
        "the third card is on the stage",
        "return desk.cards()[2].classList.contains('playing');",
        Value::Null,
    )
    .await;
    until_is(
        &page,
        "the card on the stage is drawn in the accent",
        "return getComputedStyle(desk.cards()[2]).borderTopColor === desk.resolved('--c-accent');",
        Value::Null,
        json!(true),
    )
    .await;
    page.shot("folded-playing-dark-1280", true).await;
}

/// Every part of every row lies inside its card, and the page does not spill sideways.
async fn rows_fit(page: &Page, at: &str) {
    nothing_spills(page, at).await;
    let outside = page
        .js(
            "return desk.cards().flatMap((card, n) => { const box = card.getBoundingClientRect(); \
               return [...card.querySelectorAll(':scope > .rail, :scope > .kind, :scope > .line, :scope > .marks, :scope > .thumb, :scope > video')] \
                 .filter((part) => part.checkVisibility()) \
                 .map((part) => part.getBoundingClientRect()) \
                 .filter((part) => part.x < box.x || part.right > box.right + 0.5) \
                 .map((part) => `card ${n}: ${part.x}..${part.right} beyond ${box.x}..${box.right}`); });",
            Value::Null,
        )
        .await;
    assert_eq!(outside, json!([]), "{at}");
}

async fn folded_and_open_cards_fit(page: Arc<Page>, desk: Arc<Rig>) {
    on_six(&page, &desk).await;
    for (theme, width) in LOOKS_AT_800 {
        let at = format!("{theme}, {width}px, folded");
        page.look(theme, width, 800).await;
        to_list(&page).await;
        page.js("window.scrollTo(0, 0);", Value::Null).await;
        rows_fit(&page, &at).await;
        // the words of a row are cut short within it, not wrapped
        assert_eq!(
            page.js(
                "return getComputedStyle(desk.cards()[0].querySelector('.words')).whiteSpace;",
                Value::Null
            )
            .await,
            "nowrap",
            "{at}"
        );
        page.shot(&format!("folded-{theme}-{width}"), true).await;
    }
    page.look("light", 1280, 800).await;
    unfold(&page, 4).await;
    click(&page, "desk.text('詳しく', desk.detail())", Value::Null).await;
    for (theme, width) in LOOKS_AT_800 {
        page.look(theme, width, 800).await;
        nothing_spills(&page, &format!("{theme}, {width}px, open")).await;
        page.shot(&format!("open-{theme}-{width}"), true).await;
    }
    page.look("light", 1280, 800).await;
    page.js("window.scrollTo(0, 0);", Value::Null).await;
    play(&page, "未分類").await;
    for (theme, width) in LOOKS_AT_800 {
        let at = format!("{theme}, {width}px, playing");
        page.look(theme, width, 800).await;
        page.js("window.scrollTo(0, 0);", Value::Null).await;
        wholly_in_sight(
            &page,
            "desk.one('button', '閉じる', desk.player())",
            Value::Null,
        )
        .await;
        rows_fit(&page, &at).await;
        page.shot(&format!("playing-{theme}-{width}"), true).await;
    }
}

// ---- the mark of what a job makes, in its folded row ----

/// What the jobs of `kinds` were ordered with.
const WIDE: &str = "猫が窓の外を見る";
const TALL: &str = "りんごが机の上で転がる";
const SQUARE: &str = "色の板がゆっくり回る";
const STILL: &str = "青い空と白い雲";
const THREE: &str = "三本の動画";
const LONG: &str = "白い猫が窓辺で外を眺めてから、ゆっくりと振り向いて尻尾を揺らし、日の当たる床の上で丸くなって眠る";
const FAILED_VIDEO: &str = "犬が庭を走る";
const FAILED_STILL: &str = "鳥が木の枝にとまる";
const STOPPED: &str = "雪が静かに降る";
const TWELVE: &str = "十二本の動画";
const MAKING: &str = "波が岩に打ち寄せる";
const WAITING_STILL: &str = "月と星の夜空";
/// The jobs of `kinds` that show a small picture: a take of each was made.
const PICTURED: [&str; 7] = [WIDE, TALL, SQUARE, STILL, THREE, LONG, TWELVE];

/// Lists twelve jobs, videos and stills of every state: made videos of the three shapes (the
/// wide one begins with the colour of the stand-in's still, so that their small pictures look
/// alike), two made stills (one of long words), a video of three takes, a video and a still
/// that failed, a video that was stopped, a video of twelve takes whose last waits, a video
/// that is held in the making and a still that waits behind it.
async fn kinds(desk: &Rig) {
    film(
        desk,
        "kinds-wide.mp4",
        "0xc8781e",
        "0x3c78c8",
        "160x90",
        None,
    );
    film(desk, "kinds-tall.mp4", "lime", "cyan", "90x160", None);
    film(desk, "kinds-square.mp4", "blue", "magenta", "96x96", None);
    for (file, words, shape) in [
        ("kinds-wide.mp4", WIDE, "wide"),
        ("kinds-tall.mp4", TALL, "tall"),
        ("kinds-square.mp4", SQUARE, "square"),
    ] {
        desk.set("sample", file);
        made(desk, &[("instruction", words), ("shape", shape)]).await;
    }
    desk.clear("sample");
    made(desk, &[("instruction", STILL), ("kind", "still")]).await;
    made(desk, &[("instruction", THREE)]).await;
    for _ in 0..2 {
        another_take(desk, THREE).await;
    }
    takes_over(desk, THREE, 3).await;
    made(desk, &[("instruction", LONG), ("kind", "still")]).await;
    desk.set("comfy_error", "");
    made(desk, &[("instruction", FAILED_VIDEO)]).await;
    made(desk, &[("instruction", FAILED_STILL), ("kind", "still")]).await;
    desk.clear("comfy_error");
    desk.set("hold", "");
    let stopped = ordered(desk, &[("instruction", STOPPED)]).await;
    sent(
        desk,
        reqwest::Method::POST,
        &format!("/api/jobs/{stopped}/cancel"),
        Value::Null,
    )
    .await;
    takes_over(desk, STOPPED, 1).await;
    desk.clear("hold");
    made(desk, &[("instruction", TWELVE)]).await;
    for _ in 0..10 {
        another_take(desk, TWELVE).await;
    }
    takes_over(desk, TWELVE, 11).await;
    desk.set("hold", "");
    ordered(desk, &[("instruction", MAKING)]).await;
    stands(desk, MAKING, "generating").await;
    another_take(desk, TWELVE).await;
    ordered(desk, &[("instruction", WAITING_STILL), ("kind", "still")]).await;
}

/// Opens the page on the jobs of `kinds` at `width`, once every card and every small picture
/// is there.
async fn on_kinds(page: &Page, desk: &Rig, theme: &str, width: u32) {
    page.look(theme, width, 800).await;
    page.open(&desk.url("/")).await;
    cards_are(page, 12, false).await;
    pictured(page).await;
}

/// Asserts that `actual` is `expected`, give or take `within`.
fn near(actual: f64, expected: f64, within: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= within,
        "{what}: {actual} for {expected}"
    );
}

/// Every compact row shows its mark right of its small picture (or of the grip / card edge
/// where it has none), in the middle of the row and 18px square, and its words 12px right of it.
async fn marked(page: &Page, at: &str) -> Vec<Value> {
    let rows = page.js("return desk.rows();", Value::Null).await;
    let rows = rows.as_array().unwrap().clone();
    for row in &rows {
        let what = format!("{at}: {}", row["text"].as_str().unwrap());
        let mark = &row["mark"];
        assert!(!mark.is_null(), "{what} has its mark");
        let edge = if !row["thumb"].is_null() {
            number(&row["thumb"]["right"])
        } else if !row["rail"].is_null() {
            number(&row["rail"]["right"])
        } else {
            number(&row["left"]) + 1.0
        };
        near(
            number(&mark["x"]),
            edge + 8.0,
            1.5,
            &format!("{what} mark left"),
        );
        near(
            number(&mark["width"]),
            18.0,
            0.5,
            &format!("{what} mark width"),
        );
        near(
            number(&mark["height"]),
            18.0,
            0.5,
            &format!("{what} mark height"),
        );
        near(
            number(&mark["middle"]),
            number(&row["row"]["middle"]),
            1.0,
            &format!("{what} mark middle"),
        );
        near(
            number(&row["words"]["x"]),
            number(&mark["right"]) + 12.0,
            1.0,
            &format!("{what} words left"),
        );
        near(
            number(&row["height"]),
            64.0,
            0.5,
            &format!("{what} row height"),
        );
        // nothing of the end of the row lies over it
        assert!(
            number(&mark["right"]) <= number(&row["marks"]["x"]),
            "{what}: {row}"
        );
    }
    rows
}

/// The words of the rows that show a small picture.
fn with_pictures(rows: &[Value]) -> Vec<&str> {
    rows.iter()
        .filter(|row| !row["thumb"].is_null())
        .map(|row| row["text"].as_str().unwrap())
        .collect()
}

/// The card of the job ordered with `words`.
fn card_of(words: &str) -> String {
    format!("desk.cardOf({})", json!(words))
}

async fn a_folded_row_tells_a_video_from_a_still_by_its_mark(page: Arc<Page>, desk: Arc<Rig>) {
    on_kinds(&page, &desk, "dark", 1280).await;
    let rows = marked(&page, "1280px").await;
    // a small picture beside the mark in the rows of what was made, of every shape; the grip
    // beside it in the rest, with what they say right of it
    assert_eq!(
        with_pictures(&rows),
        PICTURED,
        "the rows with a small picture"
    );
    let widths: Vec<f64> = rows
        .iter()
        .filter(|row| !row["thumb"].is_null())
        .take(3)
        .map(|row| number(&row["thumb"]["width"]).round())
        .collect();
    assert!(
        widths[0] > widths[2] && widths[2] > widths[1],
        "wide, square, tall: {widths:?}"
    );
    for words in [FAILED_VIDEO, FAILED_STILL, STOPPED, MAKING, WAITING_STILL] {
        let card = card_of(words);
        let mark = box_of(&page, &format!("desk.kindMark({card})"), Value::Null).await;
        let said = box_of(
            &page,
            &format!("desk.one('status', undefined, {card})"),
            Value::Null,
        )
        .await;
        assert!(
            said[0] >= mark[0] + mark[2],
            "{words}: {said:?} right of {mark:?}"
        );
    }
    nothing_spills(&page, "1280px").await;

    // drawn in the colour of the words, the same for a video and a still, light and dark
    for theme in ["dark", "light"] {
        page.look(theme, 1280, 800).await;
        let colours = page
            .js(
                "return desk.cards().map((card) => getComputedStyle(desk.kindMark(card)).color);",
                Value::Null,
            )
            .await;
        let ink = page
            .js("return desk.resolved('--c-on-surface');", Value::Null)
            .await;
        let colours = colours.as_array().unwrap();
        assert_eq!(colours.len(), 12, "{theme}");
        assert!(
            colours.iter().all(|colour| *colour == ink),
            "{theme}: {colours:?} are {ink}"
        );
    }

    // a press on the mark selects its row into the detail stage while keeping the row compact
    let card = card_of(WIDE);
    let mark = box_of(&page, &format!("desk.kindMark({card})"), Value::Null).await;
    click_at(&page, mark[0] + mark[2] / 2.0, mark[1] + mark[3] / 2.0).await;
    page.until(
        "the row is selected and detail stage shows",
        &format!("return desk.opener({card}).getAttribute('aria-current') === 'true' && desk.shows(desk.detail());"),
        Value::Null,
    )
    .await;
    shows(&page, &format!("desk.kindMark({card})"), Value::Null).await;
    // the mark is no stop of the keyboard: 1 stop per row by default, 2 stops in reorder mode
    assert_eq!(
        page.js(
            "return [...desk.one('list', '作った動画').querySelectorAll('a[href], button, input, select, textarea, video[controls], [tabindex]')] \
               .filter((one) => one.tabIndex >= 0 && !one.disabled && one.checkVisibility()).length;",
            Value::Null
        )
        .await,
        json!(12),
        "the stops of the keyboard with reorder off"
    );
    enable_reorder(&page).await;
    assert_eq!(
        page.js(
            "return [...desk.one('list', '作った動画').querySelectorAll('a[href], button, input, select, textarea, video[controls], [tabindex]')] \
               .filter((one) => one.tabIndex >= 0 && !one.disabled && one.checkVisibility()).length;",
            Value::Null
        )
        .await,
        json!(2 * 12),
        "the stops of the keyboard with reorder on"
    );
}

async fn the_marks_of_the_kinds_stay_clear_while_the_videos_play(page: Arc<Page>, desk: Arc<Rig>) {
    on_kinds(&page, &desk, "dark", 1280).await;
    play(&page, "未分類").await;
    for width in [1280, 400, 320] {
        let at = format!("{width}px");
        page.look("dark", width, 800).await;
        // every video that is joined plays from its row
        until_is(
            &page,
            &format!("{at}: five rows play from theirs"),
            "return desk.cards().filter((card) => card.querySelector('.marks .from')).length;",
            Value::Null,
            json!(5),
        )
        .await;
        let rows = page.js("return desk.rows();", Value::Null).await;
        for row in rows.as_array().unwrap() {
            let what = format!("{at} {}", row["text"].as_str().unwrap());
            assert!(!row["mark"].is_null(), "{what}");
            let right = number(&row["mark"]["right"]);
            assert!(right <= number(&row["marks"]["x"]), "{what}: {row}");
            assert!(right <= number(&row["words"]["x"]), "{what}: {row}");
        }
        nothing_spills(&page, &at).await;
        // the narrowest row keeps room for three letters of its words
        let twelve = rows
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["text"] == TWELVE)
            .unwrap();
        assert!(number(&twelve["words"]["width"]) >= 45.0, "{at}: {twelve}");
    }
}

async fn the_marks_of_the_kinds_fit(page: Arc<Page>, desk: Arc<Rig>) {
    on_kinds(&page, &desk, "dark", 1280).await;
    for (theme, width) in LOOKS_AT_800 {
        let at = format!("{theme}, {width}px");
        page.look(theme, width, 800).await;
        to_list(&page).await;
        let rows = marked(&page, &at).await;
        // below 360px the rows keep their room for the words: no small picture, the mark stays
        let shown: Vec<&str> = if width < 360 {
            vec![]
        } else {
            PICTURED.to_vec()
        };
        assert_eq!(with_pictures(&rows), shown, "{at}");
        nothing_spills(&page, &at).await;
        pictured(&page).await;
        page.shot(&format!("kinds-{theme}-{width}"), true).await;
    }
}

/// The words of the job that is stopped in `the_focus_of_a_stop_that_goes_out_of_sight_stays_on_its_card`.
const STOPPING: &str = "猫が毛糸を転がす";

async fn the_focus_of_a_stop_that_goes_out_of_sight_stays_on_its_card(
    page: Arc<Page>,
    desk: Arc<Rig>,
) {
    // jsdom has no styles: that a button out of sight lets go of the focus is the engine's
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, false).await;
    unfold(&page, 0).await;
    let stopper = "desk.one('button', '止める', desk.detail())";
    shows(&page, stopper, Value::Null).await;
    click(&page, stopper, Value::Null).await;
    gone(&page, stopper, Value::Null).await;
    let kept = "const detail = desk.detail(), now = document.activeElement; \
         return now !== document.body && detail.contains(now);";
    page.until("the focus goes on to the detail stage", kept, Value::Null)
        .await;
    // and stays there once the page is drawn again
    let drawn = format!(
        "return new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => \
           done((() => {{ {kept} }})()))));"
    );
    assert_eq!(
        page.js(&drawn, Value::Null).await,
        json!(true),
        "the focus stays on the detail stage"
    );
}

pub(super) const GROUPS: &[Group] = &[
    (
        set_up!(|desk| {
            desk.set("hold", "");
            ordered(&desk, &[("instruction", STOPPING)]).await;
            stands(&desk, STOPPING, "generating").await;
        }),
        &[test!(
            "the focus of a stop that goes out of sight stays on its card",
            the_focus_of_a_stop_that_goes_out_of_sight_stays_on_its_card
        )],
    ),
    (
        set_up!(|desk| {
            made(&desk, &[("instruction", "猫が窓の外を見る")]).await;
        }),
        &[test!(
            "the icon that deletes a job is in the colour of danger, in the dark and in the light",
            the_icon_that_deletes_is_in_the_colour_of_danger
        )],
    ),
    (
        set_up!(|desk| {
            six(&desk).await;
        }),
        &[
            test!(
                "from 800px the list and the form are the two halves of the whole window; below it, one column",
                from_800px_the_list_and_the_form_are_halves
            ),
            test!(
                "every card is folded into one row at first, and all six fit in the window",
                all_six_rows_fit_in_the_window
            ),
            test!(
                "a row opens its card when pressed, and folds it when pressed again",
                a_press_on_a_row_opens_and_folds_it
            ),
            test!(
                "a row is opened and folded with the keyboard, and shows that it is focused",
                a_row_focused_from_the_keyboard_shows_its_ring
            ),
            test!(
                "while the videos play one after the other, the stage is the right half and the folded rows play from theirs",
                while_the_videos_play_the_stage_is_the_right_half
            ),
            test!("folded and open cards fit", folded_and_open_cards_fit),
        ],
    ),
    (
        set_up!(|desk| {
            kinds(&desk).await;
        }),
        &[
            test!(
                "a folded row tells a video from a still by a mark right of its small picture, or of its grip",
                a_folded_row_tells_a_video_from_a_still_by_its_mark
            ),
            test!(
                "the marks of the kinds stay clear of the marks at the end of the rows while the videos play",
                the_marks_of_the_kinds_stay_clear_while_the_videos_play
            ),
            test!(
                "the marks of the kinds fit, light and dark, at every width",
                the_marks_of_the_kinds_fit
            ),
        ],
    ),
];
