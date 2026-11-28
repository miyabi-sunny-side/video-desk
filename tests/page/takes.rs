//! The takes of a job, shown in one card: turned through, adopted, and the foot of the card.
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    CARD_COLOUR, Group, Instant, LOOKS, LOOKS_AT_800, Page, Rig, add_take, aim, another_take,
    box_of, cards_are, click, click_at, film, gone, job, made, nothing_spills, number, ordered,
    pictured, png, press, sent, shows, takes_over, to_list, to_workbench, unfold, until_is, within,
};

/// The focused detail stage.
const DETAIL: &str = "desk.detail()";

/// Waits until the pictures of what `target` finds are read: a still's moves what lies below
/// it once it is.
async fn pictures_read(page: &Page, target: &str) {
    page.until(
        "the pictures are read",
        &format!("return [...{target}.querySelectorAll('img')].every((img) => img.complete);"),
        Value::Null,
    )
    .await;
}

/// Makes red, lime and blue test videos of takes in the desk's directory.
fn take_films(desk: &Rig) {
    for (name, early, late) in [
        ("take-red.mp4", "red", "yellow"),
        ("take-lime.mp4", "lime", "cyan"),
        ("take-blue.mp4", "blue", "magenta"),
    ] {
        film(desk, name, early, late, "160x96", None);
    }
}

/// Orders `words`, made from the test video `first`, and gives it a take of each of `more`.
async fn taken(desk: &Rig, words: &str, first: &str, more: &[&str]) {
    desk.set("sample", first);
    made(desk, &[("instruction", words)]).await;
    for sample in more {
        add_take(desk, words, Some(sample)).await;
    }
    desk.clear("sample");
}

/// Makes a test video of `pictures` pictures (24 a second) in the desk's directory: `early`
/// up to its last picture, which alone is `last`, with the number of each picture (from 1)
/// burnt into its top left corner, for the eye.
pub(super) fn numbered(desk: &Rig, name: &str, early: &str, last: &str, pictures: u32) {
    let colour =
        |c: &str, n: u32| format!("color=c={c}:s=160x96:r=24:d={:.6}", f64::from(n) / 24.0);
    let made = std::process::Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-y"])
        .args(["-f", "lavfi", "-i", &colour(early, pictures - 1)])
        .args(["-f", "lavfi", "-i", &colour(last, 1)])
        .args([
            "-filter_complex",
            "[0:v][1:v]concat=n=2:v=1:a=0,drawtext=font='DejaVu Sans':text='%{frame_num}':\
             start_number=1:fontsize=32:fontcolor=white:box=1:boxcolor=black:x=4:y=4[v]",
            "-map",
            "[v]",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(desk.path(name))
        .status()
        .unwrap();
    assert!(made.success(), "the test video {name}");
}

/// The colours the last frames in the detail stage show, as the browser decodes them: null for
/// a frame not decoded yet.
const LAST_FRAMES: &str = "return [...desk.detail().querySelectorAll('.frames video')]\
    .map((video) => video.readyState >= 2 ? desk.nearest(desk.drawn(video)) : null);";

async fn the_last_frames_are_their_videos_last_pictures(page: Arc<Page>, desk: Arc<Rig>) {
    // what is laid side by side, and how it is pressed, is page.choose.test.ts's (jsdom); here,
    // that each shows the last picture of its video as the browser decodes it, and that the
    // video that goes on from one begins with that picture
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    click(
        &page,
        &format!("desk.one('button', '最後のコマを並べる', {DETAIL})"),
        Value::Null,
    )
    .await;
    // videos of 22, 24 and 30 pictures, whose last pictures alone are yellow, cyan and magenta
    until_is(
        &page,
        "each shows the last picture of its video",
        LAST_FRAMES,
        Value::Null,
        json!(["yellow", "cyan", "magenta"]),
    )
    .await;
    page.shot("last-frames", true).await;
    click(
        &page,
        &format!("desk.one('radio', /^最後のコマ・テイク 2・/, {DETAIL}).closest('label')"),
        Value::Null,
    )
    .await;
    click(
        &page,
        &format!("desk.one('button', '最終コマで KF候補作成', {DETAIL})"),
        Value::Null,
    )
    .await;
    cards_are(&page, 2, false).await;
    click(
        &page,
        &format!("{DETAIL}.querySelector('.prov-chip')"),
        Value::Null,
    )
    .await;
    until_is(
        &page,
        "the dropped KF候補 holds the last picture of the second take, whole",
        &format!(
            "const img = {DETAIL}.querySelector('.still img'); \
             return img && img.complete && img.naturalWidth > 0 \
               ? [desk.nearest(desk.drawn(img)), img.naturalWidth, img.naturalHeight] : null;"
        ),
        Value::Null,
        json!(["cyan", 160, 96]),
    )
    .await;
    page.shot("last-frames-next", true).await;
}

/// The three video models of the desk.
const THREE_MODELS: [&str; 3] = ["本体 A", super::MODEL_B, super::MODEL_C];

/// A job of twelve takes, four of each video model.
async fn twelve_of_three_models(desk: &Rig) {
    let mut fields = vec![("instruction", "三つのモデルの動画")];
    fields.extend(THREE_MODELS.map(|model| ("models", model)));
    made(desk, &fields).await;
    let id = job(desk, "三つのモデルの動画").await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for _ in 0..3 {
        sent(
            desk,
            reqwest::Method::POST,
            &format!("/api/jobs/{id}/takes"),
            json!({"models": THREE_MODELS}),
        )
        .await;
    }
    takes_over(desk, "三つのモデルの動画", 12).await;
}

/// Whether the name of `arguments[0]` is read whole where the detail stage shows the models:
/// over its takes and in the menu that makes a take with another model.
const WHOLE: &str = "const name = arguments[0]; const panel = desk.detail(); \
    const tag = [...panel.querySelectorAll('.lead .model')].find((tag) => tag.textContent === name); \
    const item = desk.one('menuitem', name, desk.menu()); \
    return { tag: tag.scrollWidth <= tag.clientWidth, title: tag.title === name, \
      menu: item.scrollWidth <= item.clientWidth && item.getClientRects().length === 1 \
        && item.getBoundingClientRect().right <= window.innerWidth };";

async fn a_long_name_of_a_model_is_read_whole_where_there_is_room(page: Arc<Page>, desk: Arc<Rig>) {
    // where the names are shown, and which, is page.models.test.ts's and page.form.test.ts's
    // (jsdom); here, whether the browser has room for the whole of a long one
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    for (theme, width) in [("dark", 1280), ("dark", 800)] {
        page.look(theme, width, 800).await;
        click(
            &page,
            &format!("desk.one('button', '別モデル', {DETAIL})"),
            Value::Null,
        )
        .await;
        let whole = page.js(WHOLE, json!([super::MODEL_C])).await;
        let expected = if width < 800 {
            json!({"menu": true, "title": true})
        } else {
            json!({"tag": true, "title": true, "menu": true})
        };
        let kept = expected.as_object().unwrap().keys();
        let got: serde_json::Map<String, Value> =
            kept.map(|key| (key.clone(), whole[key].clone())).collect();
        assert_eq!(Value::Object(got), expected, "{width}px: {whole}");
        page.key("Escape").await;
    }
    // Also check the long model name chip on the creation workbench fits cleanly
    page.look("dark", 1280, 800).await;
    to_workbench(&page).await;
    assert_eq!(
        page.js(
            "const chip = [...desk.model().querySelectorAll('label span')].find((s) => s.textContent === arguments[0]); \
             return chip && chip.scrollWidth <= chip.clientWidth;",
            json!([super::MODEL_C])
        )
        .await,
        json!(true),
        "27-letter model name chip fits whole on desktop workbench"
    );
}

/// How each video of the last frames in the detail stage stands.
const FRAMES_STAND: &str = "[...desk.detail().querySelectorAll('.frames video')].map((video) => \
    [video.src.split('/').at(-2), video.readyState, video.networkState, video.error?.code ?? null, \
    video.seeking, video.currentTime, video.duration])";

/// The requests for the files of the takes that the page has seen end.
const FRAME_REQUESTS: &str = "performance.getEntriesByType('resource') \
    .filter((entry) => entry.name.includes('/takes/')) \
    .map((entry) => [entry.name.split('/').at(-2), Math.round(entry.startTime), \
    Math.round(entry.responseEnd), entry.encodedBodySize])";

async fn the_last_frames_of_twelve_takes_fit(page: Arc<Page>, desk: Arc<Rig>) {
    // the frames, with their numbers and the names of their models, in every look
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    click(
        &page,
        &format!("desk.one('button', '最後のコマを並べる', {DETAIL})"),
        Value::Null,
    )
    .await;
    until_is(
        &page,
        "twelve frames, of three models",
        &format!(
            "const tags = [...{DETAIL}.querySelectorAll('.frames .tag')]; \
             return [tags.length, new Set(tags.map((tag) => tag.querySelector('.model')?.textContent)).size];"
        ),
        Value::Null,
        json!([12, 3]),
    )
    .await;
    for (theme, width) in LOOKS {
        let at = format!("{theme}, {width}px");
        page.look(theme, width, 800).await;
        page.until_telling(
            "every frame is drawn",
            &format!(
                "return [...{DETAIL}.querySelectorAll('.frames video')].every((video) => video.readyState >= 2);"
            ),
            &format!("return {{videos: {FRAMES_STAND}, requests: {FRAME_REQUESTS}}};"),
            Value::Null,
        )
        .await;
        nothing_spills(&page, &at).await;
        let panel = box_of(&page, DETAIL, Value::Null).await;
        let parts = page
            .js(
                &format!("return [...{DETAIL}.querySelectorAll('.frames .tile, .frames .tag')].map(desk.box);"),
                Value::Null,
            )
            .await;
        for part in parts.as_array().unwrap() {
            let part = [0, 1, 2, 3].map(|n| super::number(&part[n]));
            within(part, panel[0], panel[0] + panel[2], &at);
        }
        page.shot(&format!("last-frames-{theme}-{width}"), true)
            .await;
    }
    last_frames_return_and_stage_scrolls(&page).await;
}

/// Verifies 1) bounded grid keeps 動画に戻る immediately visible, 2) clicking 動画に戻る and
/// pressing Escape both restore the single video player, and 3) right column (.stage) scrolls
/// cleanly when detail content exceeds a short viewport.
async fn last_frames_return_and_stage_scrolls(page: &Page) {
    page.look("dark", 1280, 640).await;
    shows(
        page,
        &format!("desk.one('button', '動画に戻る', {DETAIL})"),
        Value::Null,
    )
    .await;
    let back_box = box_of(
        page,
        &format!("desk.one('button', '動画に戻る', {DETAIL})"),
        Value::Null,
    )
    .await;
    assert!(
        back_box[1] >= 0.0 && back_box[1] + back_box[3] <= 640.0,
        "動画に戻る button {back_box:?} stays immediately visible"
    );
    click(
        page,
        &format!("desk.one('button', '動画に戻る', {DETAIL})"),
        Value::Null,
    )
    .await;
    page.until(
        "動画に戻る restores single video player",
        &format!("return {DETAIL}.querySelector('.frames') === null && {DETAIL}.querySelector('video[controls]') !== null;"),
        Value::Null,
    )
    .await;

    // Re-open grid and verify Escape returns to video player too
    click(
        page,
        &format!("desk.one('button', '最後のコマを並べる', {DETAIL})"),
        Value::Null,
    )
    .await;
    shows(
        page,
        &format!("{DETAIL}.querySelector('.frames')"),
        Value::Null,
    )
    .await;
    page.key("Escape").await;
    page.until(
        "Escape restores single video player",
        &format!("return {DETAIL}.querySelector('.frames') === null && {DETAIL}.querySelector('video[controls]') !== null;"),
        Value::Null,
    )
    .await;

    // Open 詳しく (with 12 takes metadata lines) on a short 640px desktop window:
    // .stage MUST overflow-scroll so bottom content is completely reachable (never flex-clipped)
    click(page, &format!("desk.text('詳しく', {DETAIL})"), Value::Null).await;
    let scrollable = page
        .js(
            "const stage = document.querySelector('.stage'); \
             const can = stage.scrollHeight > stage.clientHeight + 20; \
             stage.scrollTop = stage.scrollHeight; \
             return { can, scrolled: stage.scrollTop, h: stage.clientHeight, sh: stage.scrollHeight };",
            Value::Null,
        )
        .await;
    assert_eq!(
        scrollable["can"],
        json!(true),
        "right column .stage is scrollable when detail exceeds viewport: {scrollable}"
    );
    assert!(
        super::number(&scrollable["scrolled"]) > 20.0,
        "right column .stage actually scrolled down: {scrollable}"
    );
    page.shot("stage-scrolled-dark-1280", false).await;
}

async fn a_card_shows_the_take_it_uses(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    // the first picture of the take it uses is lime; the others' are red and blue
    page.until(
        "the detail stage shows the lime take",
        &format!(
            "const video = {DETAIL}.querySelector('video[controls]'); if (video.readyState < 2) return false; \
             const [red, green, blue] = desk.drawn(video); return green > 150 && red < 100 && blue < 100;"
        ),
        Value::Null,
    )
    .await;
    nothing_spills(&page, "the detail stage").await;
}

/// Waits until the video in the detail stage shows `colour`.
async fn first_shows(page: &Page, colour: &str) {
    until_is(
        page,
        &format!("the detail stage shows {colour}"),
        CARD_COLOUR,
        Value::Null,
        json!(colour),
    )
    .await;
}

async fn the_takes_of_a_card_are_turned_through_and_adopted(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    first_shows(&page, "red").await;
    // a press turns the detail stage to another take, which plays
    click(&page, &format!("desk.pick({DETAIL}, 2)"), Value::Null).await;
    page.until(
        "the take plays",
        &format!("return {DETAIL}.querySelector('video[controls]').currentTime > 0;"),
        Value::Null,
    )
    .await;
    first_shows(&page, "lime").await;
    // adopted by a double click, it is what the detail stage shows when the page is read anew
    let (x, y) = aim(&page, &format!("desk.pick({DETAIL}, 2)"), Value::Null).await;
    page.double(x, y).await;
    shows(
        &page,
        &format!("desk.one('radio', 'テイク 2・出来た・採用', {DETAIL})"),
        Value::Null,
    )
    .await;
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    first_shows(&page, "lime").await;
    // the delete action inside the header ⋯ menu is in the colour of danger
    click(
        &page,
        &format!("desk.one('button', 'この仕事のメニュー', {DETAIL})"),
        Value::Null,
    )
    .await;
    until_is(
        &page,
        "delete item in job menu is in the colour of danger",
        "return getComputedStyle(desk.one('menuitem', 'この仕事を丸ごと消す', desk.menu())).color === desk.resolved('--c-danger');",
        Value::Null,
        json!(true),
    )
    .await;
    page.key("Escape").await;
}

async fn the_take_of_a_still_turned_to_shows_its_picture(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, false).await;
    unfold(&page, 0).await;
    pictures_read(&page, DETAIL).await;
    click(&page, &format!("desk.pick({DETAIL}, 2)"), Value::Null).await;
    until_is(
        &page,
        "the picture of the second take shows",
        &format!(
            "const img = desk.one('img', /^出来た静止画/, {DETAIL}); \
             return img && [img.naturalWidth, img.naturalHeight];"
        ),
        Value::Null,
        json!([18, 32]),
    )
    .await;
}

/// The words of a video and of a still, each given three takes, of which the second is adopted.
const ADOPTING: [&str; 2] = ["三本の候補の動画", "三本の候補の静止画"];

/// The colour and the weight of the number of each of the three takes in the open detail stage.
const NUMBERS: &str = "const panel = desk.detail(); \
    return [1, 2, 3].map((n) => { \
      const style = getComputedStyle(desk.pick(panel, n).querySelector('.n')); \
      return [style.color, style.fontWeight]; });";

/// Waits until the number of take `adopted` in the detail stage alone is bold and in accent.
async fn adopted_is_marked(page: &Page, adopted: usize, at: &str) {
    let accent = page
        .js("return desk.resolved('--c-accent');", Value::Null)
        .await;
    let ink = page
        .js("return desk.resolved('--c-on-surface');", Value::Null)
        .await;
    assert_ne!(accent, ink, "accent and ink differ: {at}");
    let marked: Vec<Value> = (1..=3)
        .map(|n| {
            if n == adopted {
                json!([accent, "700"])
            } else {
                json!([ink, "400"])
            }
        })
        .collect();
    until_is(
        page,
        &format!("the number of take {adopted} alone is bold and in the accent colour: {at}"),
        NUMBERS,
        Value::Null,
        json!(marked),
    )
    .await;
}

async fn the_adopted_number_is_in_the_accent_colour(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    cards_are(&page, 2, false).await;
    for (idx, words) in ADOPTING.iter().enumerate() {
        page.look("dark", 1280, 800).await;
        unfold(&page, idx).await;
        for on_show in [2, 3] {
            if on_show != 2 {
                click(
                    &page,
                    &format!("desk.pick({DETAIL}, {on_show})"),
                    Value::Null,
                )
                .await;
            }
            for (theme, width) in [
                ("dark", 1280),
                ("dark", 800),
                ("light", 1280),
                ("light", 800),
            ] {
                page.look(theme, width, 800).await;
                let at = format!("{words}, take {on_show} on show, {theme}, {width}px");
                adopted_is_marked(&page, 2, &at).await;
                if idx == 0 {
                    page.shot(&format!("adopted-{on_show}-on-show-{theme}-{width}"), true)
                        .await;
                }
            }
        }
        // adopted anew by a double click, the colour and the weight go with it; no pill moves
        page.look("dark", 1280, 800).await;
        let pills = "const panel = desk.detail(); const [x, y] = desk.box(panel); \
            return [1, 2, 3].map((n) => { const [left, top, width, height] = desk.box(desk.pick(panel, n)); \
            return [left - x, top - y, width, height]; });";
        let (x, y) = aim(&page, &format!("desk.pick({DETAIL}, 3)"), Value::Null).await;
        let before = page.js(pills, Value::Null).await;
        page.double(x, y).await;
        shows(
            &page,
            &format!("desk.one('radio', 'テイク 3・出来た・採用', {DETAIL})"),
            Value::Null,
        )
        .await;
        for theme in ["light", "dark"] {
            page.look(theme, 1280, 800).await;
            adopted_is_marked(&page, 3, &format!("{words}, adopted anew, {theme}")).await;
        }
        assert_eq!(
            page.js(pills, Value::Null).await,
            before,
            "{words}: the pills stay"
        );
    }
}

async fn a_frame_is_cut_out_of_the_take_on_show(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    click(&page, &format!("desk.pick({DETAIL}, 2)"), Value::Null).await;
    first_shows(&page, "lime").await;
    page.js(
        &format!(
            "const v = {DETAIL}.querySelector('video[controls]'); v.pause(); v.currentTime = 0.2;"
        ),
        Value::Null,
    )
    .await;
    shows(
        &page,
        &format!("desk.one('button', '今のコマで KF候補作成', {DETAIL})"),
        Value::Null,
    )
    .await;
    click(
        &page,
        &format!("desk.one('button', '今のコマで KF候補作成', {DETAIL})"),
        Value::Null,
    )
    .await;
    cards_are(&page, 2, false).await;
    click(
        &page,
        &format!("{DETAIL}.querySelector('.prov-chip')"),
        Value::Null,
    )
    .await;
    until_is(
        &page,
        "the dropped KF候補 holds the lime frame",
        &format!(
            "const img = {DETAIL}.querySelector('.still img'); \
             return img && img.complete && img.naturalWidth > 0 ? desk.nearest(desk.drawn(img)) : null;"
        ),
        Value::Null,
        json!("lime"),
    )
    .await;
}

/// Three jobs of 1, 3 and 12 takes: of the three, one failed and one was deleted; of the
/// twelve, the seventh is chosen, the twelfth was deleted and another is held in the making.
async fn many_takes(desk: &Rig) {
    for words in ["一本の動画", "三本の動画", "十二本の動画"] {
        made(desk, &[("instruction", words)]).await;
    }
    let id = |job: Value| job["id"].as_str().unwrap().to_owned();
    let three = id(job(desk, "三本の動画").await);
    let twelve = id(job(desk, "十二本の動画").await);
    for _ in 0..2 {
        another_take(desk, "三本の動画").await;
    }
    takes_over(desk, "三本の動画", 3).await;
    desk.set("comfy_error", "");
    another_take(desk, "三本の動画").await;
    takes_over(desk, "三本の動画", 4).await;
    desk.clear("comfy_error");
    let delete = reqwest::Method::DELETE;
    sent(
        desk,
        delete.clone(),
        &format!("/api/jobs/{three}/takes/2"),
        Value::Null,
    )
    .await;
    for _ in 0..11 {
        another_take(desk, "十二本の動画").await;
    }
    takes_over(desk, "十二本の動画", 12).await;
    sent(
        desk,
        reqwest::Method::PATCH,
        &format!("/api/jobs/{twelve}"),
        json!({"chosen": 7}),
    )
    .await;
    // one in the making that is being stopped to go, and one that waits behind it
    desk.set("hold", "");
    another_take(desk, "十二本の動画").await;
    let deadline = Instant::now() + std::time::Duration::from_secs(30);
    while job(desk, "十二本の動画").await["takes"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()["phase"]
        != "generating"
    {
        assert!(Instant::now() < deadline, "the thirteenth take is made");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    desk.set("comfy_stop_hold", "");
    sent(
        desk,
        delete.clone(),
        &format!("/api/jobs/{twelve}/takes/13"),
        Value::Null,
    )
    .await;
    another_take(desk, "十二本の動画").await;
    for n in [11, 12] {
        sent(
            desk,
            delete.clone(),
            &format!("/api/jobs/{twelve}/takes/{n}"),
            Value::Null,
        )
        .await;
    }
}

/// Every part of every compact row and of the open detail stage (if visible) lies inside its
/// container, and the page does not spill sideways.
async fn takes_fit(page: &Page, at: &str) {
    nothing_spills(page, at).await;
    let outside = page
        .js(
            "const out = []; \
             for (const [n, card] of desk.cards().entries()) { \
               const box = card.getBoundingClientRect(); \
               for (const part of card.querySelectorAll(':scope > *, .count')) { \
                 if (!part.checkVisibility()) continue; \
                 const r = part.getBoundingClientRect(); \
                 if (r.x < box.x - 0.5 || r.right > box.right + 0.5) \
                   out.push(`card ${n}: ${r.x}..${r.right} beyond ${box.x}..${box.right}`); \
               } \
             } \
             const panel = desk.detail(); \
             if (panel && panel.checkVisibility()) { \
               const box = panel.getBoundingClientRect(); \
               for (const part of panel.querySelectorAll('.takes .pick, .next-bar > *, .reroll-bar > *')) { \
                 if (!part.checkVisibility()) continue; \
                 const r = part.getBoundingClientRect(); \
                 if (r.x < box.x - 0.5 || r.right > box.right + 0.5) \
                   out.push(`detail: ${r.x}..${r.right} beyond ${box.x}..${box.right}`); \
               } \
             } \
             return out;",
            Value::Null,
        )
        .await;
    assert_eq!(outside, json!([]), "{at}");
}

/// An item of the menu of a take, by the word it begins with.
fn item(word: &str) -> String {
    format!("desk.one('menuitem', /^{word}/, desk.takeMenu())")
}

async fn cards_of_many_takes_fit(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    cards_are(&page, 3, false).await;
    for (theme, width) in LOOKS_AT_800 {
        let at = format!("{theme}, {width}px, folded");
        page.look(theme, width, 800).await;
        to_list(&page).await;
        takes_fit(&page, &at).await;
        pictured(&page).await;
        page.shot(&format!("takes-folded-{theme}-{width}"), true)
            .await;
    }
    page.look("light", 1280, 800).await;
    unfold(&page, 2).await;
    for (theme, width) in LOOKS_AT_800 {
        let at = format!("{theme}, {width}px, open");
        page.look(theme, width, 800).await;
        takes_fit(&page, &at).await;
        pictured(&page).await;
        page.shot(&format!("takes-open-{theme}-{width}"), true)
            .await;
    }

    for (theme, width) in LOOKS_AT_800 {
        page.look(theme, width, 800).await;
        the_menu_and_the_window_of_a_take_fit(&page, theme, width).await;
    }
}

/// The menu of a take and the window of 本採用, in one look.
async fn the_menu_and_the_window_of_a_take_fit(page: &Page, theme: &str, width: u32) {
    let at = format!("{theme}, {width}px");
    {
        unfold(page, 2).await;
        press(
            page,
            &format!("desk.pick({DETAIL}, 10)"),
            Value::Null,
            "right",
        )
        .await;
        let menu = box_of(page, "desk.takeMenu()", Value::Null).await;
        let pill = box_of(
            page,
            &format!("desk.pick({DETAIL}, 10).querySelector('.pill')"),
            Value::Null,
        )
        .await;
        let width = f64::from(width);
        let under = (menu[1] - (pill[1] + pill[3])).abs() <= 1.0;
        let lifted = (menu[1] + menu[3] - (800.0 - 8.0)).abs() <= 1.0;
        assert!(under || lifted, "{at}: the menu {menu:?} under {pill:?}");
        let left = (menu[0] - pill[0]).abs() <= 1.0;
        let moved = (menu[0] + menu[2] - (width - 8.0)).abs() <= 1.0;
        assert!(left || moved, "{at}: the menu {menu:?} from {pill:?}");
        within(menu, 0.0, width, &at);
        let a = box_of(page, &item("採用"), Value::Null).await;
        let r = box_of(page, &item("本採用"), Value::Null).await;
        let b = box_of(page, &item("作り直す"), Value::Null).await;
        let c = box_of(page, &item("削除"), Value::Null).await;
        assert!((r[1] - (a[1] + a[3])).abs() <= 0.5, "{at}: {a:?} {r:?}");
        assert!((b[1] - (r[1] + r[3])).abs() <= 0.5, "{at}: {r:?} {b:?}");
        let room = c[1] - (b[1] + b[3]);
        assert!(
            (16.0..=18.0).contains(&room),
            "{at}: {room} between {b:?} {c:?}"
        );
        until_is(
            page,
            &format!("{at}: one line of the colour of borders, 1px"),
            "const menu = desk.takeMenu(); const lines = desk.all('separator', undefined, menu); \
             const probe = document.createElement('span'); probe.style.color = 'var(--c-border)'; \
             menu.append(probe); const border = getComputedStyle(probe).color; probe.remove(); \
             return lines.map((line) => [getComputedStyle(line).borderTopColor === border, getComputedStyle(line).borderTopWidth]);",
            Value::Null,
            json!([[true, "1px"]]),
        )
        .await;
        click_at(page, c[0] + c[2] / 2.0, (b[1] + b[3] + c[1]) / 2.0).await;
        assert_eq!(
            page.js(
                &format!(
                    "return [desk.shows(desk.takeMenu()), desk.all('dialog').length, \
                       desk.all('radio', undefined, desk.one('group', 'テイク', {DETAIL})).length];"
                ),
                Value::Null
            )
            .await,
            json!([true, 0, 12]),
            "{at}: the press between the items does nothing"
        );
        page.shot(&format!("takes-menu-{theme}-{width}"), false)
            .await;
        page.key("Escape").await;
        page.until(
            "the menu is gone",
            "return desk.takeMenu() === null;",
            Value::Null,
        )
        .await;

        // the window of 本採用, given up
        unfold(page, 1).await;
        press(
            page,
            &format!("desk.pick({DETAIL}, 3)"),
            Value::Null,
            "right",
        )
        .await;
        click(page, &item("本採用"), Value::Null).await;
        let ask = "desk.one('dialog', /を本採用$/)";
        shows(page, ask, Value::Null).await;
        page.shot(&format!("takes-settle-{theme}-{width}"), false)
            .await;
        click(
            page,
            &format!("desk.one('button', 'やめる', {ask})"),
            Value::Null,
        )
        .await;
        page.until(
            "the window is gone",
            &format!("return {ask} === null;"),
            Value::Null,
        )
        .await;
        nothing_spills(page, &at).await;
    }
}

/// A job of four takes that were made, each in a colour of its own: red, lime, blue, yellow.
async fn four_takes(desk: &Rig) {
    let colours = ["red", "lime", "blue", "yellow"];
    for colour in colours {
        film(
            desk,
            &format!("four-{colour}.mp4"),
            colour,
            "black",
            "160x96",
            None,
        );
    }
    let more: Vec<String> = colours[1..]
        .iter()
        .map(|colour| format!("four-{colour}.mp4"))
        .collect();
    let more: Vec<&str> = more.iter().map(String::as_str).collect();
    taken(desk, "四本の動画", "four-red.mp4", &more).await;
}

async fn a_take_made_meanwhile_moves_nothing(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    desk.set("hold", "");
    another_take(&desk, "四本の動画").await;
    shows(
        &page,
        &format!("desk.one('radio', /^テイク 5・生成中/, {DETAIL})"),
        Value::Null,
    )
    .await;
    let (x, y) = aim(&page, &format!("desk.pick({DETAIL}, 5)"), Value::Null).await;
    page.double(x, y).await;
    let bar = format!("{DETAIL}.querySelector('.reroll-bar')");
    let at_five = box_of(&page, &bar, Value::Null).await[1];
    click(&page, &format!("desk.pick({DETAIL}, 1)"), Value::Null).await;
    page.until(
        "the first take plays",
        &format!("return !{DETAIL}.querySelector('video[controls]').paused;"),
        Value::Null,
    )
    .await;
    let now = box_of(&page, &bar, Value::Null).await[1];
    assert!(
        (now - at_five).abs() <= 0.5,
        "the reroll bar is at {now}, as at {at_five}"
    );
    desk.clear("hold");
    shows(
        &page,
        &format!("desk.one('radio', 'テイク 5・出来た', {DETAIL})"),
        Value::Null,
    )
    .await;
}

async fn the_menu_of_a_take_opens_under_its_pill(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    press(
        &page,
        &format!("desk.pick({DETAIL}, 3)"),
        Value::Null,
        "right",
    )
    .await;
    let menu = box_of(&page, "desk.takeMenu()", Value::Null).await;
    let pill = box_of(
        &page,
        &format!("desk.pick({DETAIL}, 3).querySelector('.pill')"),
        Value::Null,
    )
    .await;
    let height = super::number(&page.js("return window.innerHeight;", Value::Null).await);
    let under = (menu[1] - (pill[1] + pill[3])).abs() <= 1.0;
    let lifted = (menu[1] + menu[3] - (height - 8.0)).abs() <= 1.0;
    assert!(under || lifted, "{menu:?} under {pill:?} (h={height})");
    assert!((menu[0] - pill[0]).abs() <= 1.0, "{menu:?} from {pill:?}");
}

async fn every_bin_is_red_at_the_right_end_of_its_foot(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    cards_are(&page, 3, false).await;
    let more = format!("desk.one('button', 'この仕事のメニュー', {DETAIL})");
    for n in 0..3 {
        unfold(&page, n).await;
        click(&page, &more, Value::Null).await;
        until_is(
            &page,
            &format!("delete item of card {n} is in the colour of danger"),
            "return getComputedStyle(desk.one('menuitem', 'この仕事を丸ごと消す', desk.menu())).color === desk.resolved('--c-danger');",
            Value::Null,
            json!(true),
        )
        .await;
        page.key("Escape").await;
    }
    unfold(&page, 0).await;
    let place = async || {
        let panel = box_of(&page, DETAIL, Value::Null).await;
        let found = box_of(&page, &more, Value::Null).await;
        panel[0] + panel[2] - found[0]
    };
    let before = place().await;
    click(
        &page,
        &format!("desk.one('button', '作成窓口へ戻る', {DETAIL})"),
        Value::Null,
    )
    .await;
    page.until(
        "the detail stage is closed",
        "return desk.detail() === null;",
        Value::Null,
    )
    .await;
    unfold(&page, 0).await;
    let after = place().await;
    assert!(
        (after - before).abs() < f64::EPSILON,
        "the job menu button is at {after}, as at {before}"
    );
}

/// Where each button of the reroll bar of the detail stage is: from its left edge, and from the
/// top of its bar.
const PLACES: &str = "const panel = desk.detail(); const bar = panel.querySelector('.reroll-bar'); \
    const rect = bar.getBoundingClientRect(); \
    return [...bar.querySelectorAll('button')].map((action) => { \
      const box = action.getBoundingClientRect(); \
      return `${action.textContent.trim()} ${(box.left - rect.left).toFixed(1)} ${(box.top - rect.top).toFixed(1)}`; });";
/// The last card in the list.
const LAST: &str = "desk.cards().at(-1)";

/// Asserts that the operations of the reroll bar stand where they stood (`first`).
async fn stays(page: &Page, first: &Value, what: &str) {
    assert_eq!(
        page.js(PLACES, Value::Null).await,
        *first,
        "the reroll operations stay where they are: {what}"
    );
}

async fn the_operations_of_the_foot_stay_where_they_are(page: Arc<Page>, desk: Arc<Rig>) {
    for (kind, width) in [("video", 1280), ("video", 800), ("still", 1280)] {
        let words = format!("{kind}-{width}");
        let mut fields = vec![("instruction", words.as_str())];
        if kind == "still" {
            fields.push(("kind", kind));
        }
        made(&desk, &fields).await;
        page.look("light", width, 800).await;
        page.open(&desk.url("/")).await;
        to_list(&page).await;
        page.until(
            "the card is there",
            &format!("return {LAST}?.querySelector('.words')?.textContent === arguments[0];"),
            json!([words]),
        )
        .await;
        let last = page
            .js("return desk.cards().length - 1;", Value::Null)
            .await;
        unfold(&page, usize::try_from(last.as_u64().unwrap()).unwrap()).await;
        pictures_read(&page, DETAIL).await;
        let first = page.js(PLACES, Value::Null).await;
        assert_eq!(
            first.as_array().unwrap().len(),
            4,
            "{words}: +1, +3, 全モデル +1 巡, 別モデル: {first}"
        );
        let stopper = format!("desk.one('button', '止める', {DETAIL})");
        gone(&page, &stopper, Value::Null).await;
        let plus_one = "＋1";
        desk.set("hold", "");
        click(
            &page,
            &format!("desk.one('button', '{plus_one}', {DETAIL})"),
            Value::Null,
        )
        .await;
        shows(&page, &stopper, Value::Null).await;
        shows(
            &page,
            &format!("desk.one('radio', /^テイク 2・生成中/, {DETAIL})"),
            Value::Null,
        )
        .await;
        stays(&page, &first, &format!("{words}: while it is made")).await;
        click(&page, &format!("desk.pick({DETAIL}, 2)"), Value::Null).await;
        stays(&page, &first, &format!("{words}: turned to it")).await;
        desk.clear("hold");
        shows(
            &page,
            &format!("desk.one('radio', /^テイク 2・出来た/, {DETAIL})"),
            Value::Null,
        )
        .await;
        stays(&page, &first, &format!("{words}: once it is made")).await;
        gone(&page, &stopper, Value::Null).await;
        pictures_read(&page, DETAIL).await;
        press(
            &page,
            &format!("desk.pick({DETAIL}, 2)"),
            Value::Null,
            "right",
        )
        .await;
        click(&page, &item("削除"), Value::Null).await;
        let pills = format!("return {DETAIL}.querySelectorAll('.takes .pick').length;");
        until_is(&page, "one take is left", &pills, Value::Null, json!(1)).await;
        stays(&page, &first, &format!("{words}: with one take")).await;

        pressed_again_and_again(&page, &desk, &words, plus_one, &first).await;
    }
}

/// Where the pill of take 1 of the detail stage is: from its left edge, and from the top of its
/// takes row.
const PILL_ONE: &str = "const panel = desk.detail(); const left = panel.getBoundingClientRect().left; \
    const top = panel.querySelector('.takes-row').getBoundingClientRect().top; \
    const box = desk.pick(panel, 1).getBoundingClientRect(); \
    return `${(box.left - left).toFixed(1)} ${(box.top - top).toFixed(1)}`;";

/// The words of a job of one take, which is given more.
const ONE_MORE: &str = "一本から増える動画";

async fn takes_added_to_a_card_of_one_move_nothing(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    let places = page.js(PLACES, Value::Null).await;
    let pill = page.js(PILL_ONE, Value::Null).await;
    let id = job(&desk, ONE_MORE).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let path = format!("/api/jobs/{id}/takes");
    for (n, model) in [(2, "本体 A"), (3, super::MODEL_B)] {
        sent(&desk, reqwest::Method::POST, &path, json!({"model": model})).await;
        takes_over(&desk, ONE_MORE, n).await;
        until_is(
            &page,
            &format!("{n} takes"),
            &format!("return {DETAIL}.querySelectorAll('.takes .pick').length;"),
            Value::Null,
            json!(n),
        )
        .await;
        stays(&page, &places, &format!("{n} takes")).await;
        assert_eq!(
            page.js(PILL_ONE, Value::Null).await,
            pill,
            "take 1 stays where it is with {n} takes"
        );
    }
    // Each model occupies its own row (model B sits strictly below model A, never side-by-side)
    let groups = page
        .js(
            &format!("return [...{DETAIL}.querySelectorAll('.takes .group')].map(desk.box);"),
            Value::Null,
        )
        .await;
    let groups = groups.as_array().unwrap();
    assert_eq!(groups.len(), 2, "two model rows: {groups:?}");
    assert!(
        number(&groups[1][1]) >= number(&groups[0][1]) + number(&groups[0][3]) - 0.5,
        "model B sits strictly below model A (1 model per row): {groups:?}"
    );
}

/// The numbers of the pills in the detail stage, as they stand.
const PILLS: &str = "return [...desk.detail().querySelectorAll('.takes .pick input')].map((pill) => Number(pill.value));";

async fn a_pointer_left_on_take_one_deletes_its_models_takes_in_turn(
    page: Arc<Page>,
    desk: Arc<Rig>,
) {
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    assert_eq!(
        page.js(PILLS, Value::Null).await,
        json!([1, 4, 5, 2, 3]),
        "本体 A's takes, then 本体 B's"
    );
    let (x, y) = aim(&page, &format!("desk.pick({DETAIL}, 1)"), Value::Null).await;
    page.mouse("moved", x, y, "none").await;
    for left in [4, 3, 2] {
        page.mouse("pressed", x, y, "middle").await;
        page.mouse("released", x, y, "middle").await;
        until_is(
            &page,
            &format!("{left} takes"),
            &format!("return {DETAIL}.querySelectorAll('.takes .pick').length;"),
            Value::Null,
            json!(left),
        )
        .await;
    }
    assert_eq!(
        page.js(PILLS, Value::Null).await,
        json!([2, 3]),
        "本体 B's takes are left"
    );
}

/// `＋1` / `＋1` pressed again and again without moving the pointer: a take each
/// time, and nothing else; the reroll bar stays where it was (`first`).
async fn pressed_again_and_again(
    page: &Page,
    desk: &Rig,
    words: &str,
    plus_one: &str,
    first: &Value,
) {
    {
        let again = box_of(
            page,
            &format!("desk.one('button', '{plus_one}', {DETAIL})"),
            Value::Null,
        )
        .await;
        page.js(
            "window.pressed = []; document.addEventListener('click', (event) => \
               window.pressed.push(event.target.closest('a, button')?.textContent?.trim() ?? ''), true);",
            Value::Null,
        )
        .await;
        for n in 2..=4 {
            click_at(page, again[0] + again[2] / 2.0, again[1] + again[3] / 2.0).await;
            until_is(
                page,
                &format!("{n} takes"),
                &format!("return {DETAIL}.querySelectorAll('.takes .pick').length;"),
                Value::Null,
                json!(n),
            )
            .await;
        }
        stays(page, first, &format!("{words}: pressed again")).await;
        assert_eq!(
            page.js("return window.pressed;", Value::Null).await,
            json!([plus_one, plus_one, plus_one]),
            "{words}: every press is on {plus_one}, and nothing else is pressed"
        );
        takes_over(desk, words, 4).await;
    }
}

/// A tall (9:16) job of twelve takes for verifying portrait layout and click-scroll behavior.
async fn twelve_tall_takes(desk: &Rig) {
    film(desk, "tall-sample.mp4", "blue", "cyan", "96x160", None);
    desk.set("sample", "tall-sample.mp4");
    made(
        desk,
        &[("instruction", "縦長の十二本動画"), ("shape", "tall")],
    )
    .await;
    let id = job(desk, "縦長の十二本動画").await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for _ in 0..11 {
        sent(
            desk,
            reqwest::Method::POST,
            &format!("/api/jobs/{id}/takes"),
            json!({}),
        )
        .await;
    }
    takes_over(desk, "縦長の十二本動画", 12).await;
    desk.clear("sample");
}

/// Verifies tall (9:16) videos in 最後のコマ一覧: tiles fit cleanly without towering over the
/// scroll viewport, and clicking a partially-clipped row-2 tile never leaves it half off-screen.
async fn tall_last_frames_keep_clicked_tile_in_view(page: Arc<Page>, desk: Arc<Rig>) {
    page.look("dark", 1280, 800).await;
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    click(
        &page,
        &format!("desk.one('button', '最後のコマを並べる', {DETAIL})"),
        Value::Null,
    )
    .await;
    page.until(
        "all 12 tall frames decoded",
        &format!(
            "const vs = [...{DETAIL}.querySelectorAll('.frames video')]; \
             return vs.length === 12 && vs.every((v) => v.readyState >= 2);"
        ),
        Value::Null,
    )
    .await;

    for (mode, width, height) in [
        ("normal", 1280_u32, 800_u32),
        ("normal", 1920, 1080),
        ("wide", 1280, 800),
        ("wide", 1920, 1080),
    ] {
        verify_tall_frames_viewport(&page, mode, width, height).await;
    }
}

/// Checks tall grid metrics, bottom-clipped click, already-visible click, and top-clipped click
/// for one `(mode, width, height)` layout.
async fn verify_tall_frames_viewport(page: &Page, mode: &str, width: u32, height: u32) {
    page.look("dark", width, height).await;
    if mode == "wide"
        && page
            .js(
                "return document.querySelector('.desk')?.classList.contains('collapsed') === true;",
                Value::Null,
            )
            .await
            != json!(true)
    {
        click(page, "desk.one('button', '左カラムをたたむ')", Value::Null).await;
    }
    let at = format!("{mode} {width}x{height}");
    nothing_spills(page, &at).await;
    page.js(
        &format!(
            "const f = {DETAIL}.querySelector('.frames'); f.scrollTop = 0; \
             const st = document.querySelector('.stage'); if (st) st.scrollTop = 0;"
        ),
        Value::Null,
    )
    .await;
    let metrics = page
        .js(
            &format!(
                "const f = {DETAIL}.querySelector('.frames'); \
                 const fr = f.getBoundingClientRect(); \
                 const tiles = [...f.querySelectorAll('.tile')].map((t) => t.getBoundingClientRect()); \
                 const row1 = tiles.filter((r) => Math.abs(r.top - tiles[0].top) < 4).length; \
                 const gap = Math.round(tiles[0].height - f.querySelector('.tile video').getBoundingClientRect().height); \
                 return {{ framesH: Math.round(fr.height), tileH: Math.round(tiles[0].height), cols: row1, gap }};"
            ),
            Value::Null,
        )
        .await;
    let cols = metrics["cols"].as_u64().unwrap();
    assert!(
        cols >= 4,
        "{at}: portrait grid should pack >= 4 columns on desktop: {metrics}"
    );
    assert!(
        number(&metrics["gap"]) <= 6.0,
        "{at}: tile must hug its video without stretched gap: {metrics}"
    );
    assert!(
        number(&metrics["tileH"]) < number(&metrics["framesH"]),
        "{at}: tall tile must be shorter than .frames viewport: {metrics}"
    );

    let target_n = (cols + (cols / 2).max(1)).min(12);
    verify_tall_tile_clicks(page, target_n, mode, width, &at).await;
}

/// Verifies bottom-clipped click, already-visible neighbor click, and top-clipped click on `target_n`.
async fn verify_tall_tile_clicks(page: &Page, target_n: u64, mode: &str, width: u32, at: &str) {
    let tile =
        format!("desk.one('radio', /^最後のコマ・テイク {target_n}・/, {DETAIL}).closest('label')");
    page.js(
        &format!(
            "const f = {DETAIL}.querySelector('.frames'); \
             const t = {tile}; const fr = f.getBoundingClientRect(); const tr = t.getBoundingClientRect(); \
             if (f.scrollHeight > f.clientHeight + 20 && tr.bottom > fr.bottom) \
               f.scrollTop += (tr.top - (fr.bottom - Math.min(100, tr.height * 0.5)));"
        ),
        Value::Null,
    )
    .await;
    let pt = page
        .js(
            &format!(
                "const f = {DETAIL}.querySelector('.frames'); \
                 const t = {tile}; const fr = f.getBoundingClientRect(); const tr = t.getBoundingClientRect(); \
                 return [tr.left + tr.width / 2, (Math.max(fr.top + 4, tr.top + 4) + Math.min(fr.bottom - 4, tr.bottom - 4)) / 2];"
            ),
            Value::Null,
        )
        .await;
    click_at(page, number(&pt[0]), number(&pt[1])).await;
    let vis = tile_visibility_after_settle(page, &tile, target_n).await;
    page.shot(&format!("tall-frames-{mode}-{width}"), false)
        .await;
    assert!(
        number(&vis["visRatio"]) >= 0.99,
        "{at}: clicked take {target_n} must stay fully visible: {vis}"
    );
    assert_eq!(
        vis["winScrollY"],
        json!(0),
        "{at}: clicking a tile must not scroll the window: {vis}"
    );

    let scroll_before = number(&vis["scrollTop"]);
    let neighbor_n = target_n - 1;
    let nb = box_of(
        page,
        &format!(
            "desk.one('radio', /^最後のコマ・テイク {neighbor_n}・/, {DETAIL}).closest('label')"
        ),
        Value::Null,
    )
    .await;
    click_at(page, nb[0] + nb[2] / 2.0, nb[1] + nb[3] / 2.0).await;
    let nb_vis = tile_visibility_after_settle(page, &tile, neighbor_n).await;
    assert!(
        (number(&nb_vis["scrollTop"]) - scroll_before).abs() <= 1.0,
        "{at}: clicking already-visible neighbor must not jump scroll: {scroll_before} -> {nb_vis}"
    );

    let top_pt = page
        .js(
            &format!(
                "const f = {DETAIL}.querySelector('.frames'); const t = {tile}; \
                 if (f.scrollHeight <= f.clientHeight + 20) return null; \
                 const fr = f.getBoundingClientRect(); const tr = t.getBoundingClientRect(); \
                 f.scrollTop = Math.min(f.scrollTop + (tr.top - fr.top) + tr.height * 0.4, f.scrollHeight - f.clientHeight); \
                 const fr2 = f.getBoundingClientRect(); const tr2 = t.getBoundingClientRect(); \
                 if (tr2.top >= fr2.top - 4) return null; \
                 return [tr2.left + tr2.width / 2, (Math.max(fr2.top + 4, tr2.top + 4) + Math.min(fr2.bottom - 4, tr2.bottom - 4)) / 2];"
            ),
            Value::Null,
        )
        .await;
    if let Some(pt) = top_pt.as_array() {
        click_at(page, number(&pt[0]), number(&pt[1])).await;
        let top_vis = tile_visibility_after_settle(page, &tile, target_n).await;
        assert!(
            number(&top_vis["visRatio"]) >= 0.99,
            "{at}: clicking top-clipped take {target_n} must show whole tile: {top_vis}"
        );
    }
}

/// Waits until `checked_n` is selected and animation frames settle, then returns `tile`'s visibility ratio and scroll state.
async fn tile_visibility_after_settle(page: &Page, tile: &str, checked_n: u64) -> Value {
    page.until(
        "tile selected",
        &format!(
            "return desk.one('radio', /^最後のコマ・テイク {checked_n}・/, {DETAIL}).checked === true;"
        ),
        Value::Null,
    )
    .await;
    page.js(
        "return new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));",
        Value::Null,
    )
    .await;
    page.js(
        &format!(
            "const f = {DETAIL}.querySelector('.frames'); const t = {tile}; \
             const fr = f.getBoundingClientRect(); const tr = t.getBoundingClientRect(); \
             const visRatio = Math.max(0, Math.min(fr.bottom, tr.bottom) - Math.max(fr.top, tr.top)) / tr.height; \
             return {{ visRatio: Math.round(visRatio * 100) / 100, scrollTop: Math.round(f.scrollTop), winScrollY: Math.round(window.scrollY) }};"
        ),
        Value::Null,
    )
    .await
}

pub(super) const GROUPS: &[Group] = &[
    (
        set_up!(|desk| {
            take_films(&desk);
            taken(
                &desk,
                "三本の候補を持つ動画",
                "take-red.mp4",
                &["take-lime.mp4", "take-blue.mp4"],
            )
            .await;
            let id = job(&desk, "三本の候補を持つ動画").await["id"].clone();
            let path = format!("/api/jobs/{}", id.as_str().unwrap());
            sent(&desk, reqwest::Method::PATCH, &path, json!({"chosen": 2})).await;
        }),
        &[test!(
            "a job given three takes through the API shows one card with the take it uses",
            a_card_shows_the_take_it_uses
        )],
    ),
    (
        set_up!(|desk| {
            take_films(&desk);
            taken(
                &desk,
                "候補を比べる動画",
                "take-red.mp4",
                &["take-lime.mp4"],
            )
            .await;
        }),
        &[test!(
            "the takes of a card are turned through and played, adopted by a double click, and deleted from their menu without a question",
            the_takes_of_a_card_are_turned_through_and_adopted
        )],
    ),
    (
        set_up!(|desk| {
            std::fs::write(desk.path("wide.png"), png(32, 18)).unwrap();
            std::fs::write(desk.path("tall.png"), png(18, 32)).unwrap();
            desk.set("sample_still", "wide.png");
            made(
                &desk,
                &[("instruction", "りんごの静止画"), ("kind", "still")],
            )
            .await;
            desk.set("sample_still", "tall.png");
            add_take(&desk, "りんごの静止画", None).await;
        }),
        &[test!(
            "stills have takes as videos do: a press turns, a double click adopts; what is used next and what is saved is the take on show",
            the_take_of_a_still_turned_to_shows_its_picture
        )],
    ),
    (
        set_up!(|desk| {
            let [video, still] = ADOPTING;
            made(&desk, &[("instruction", video)]).await;
            std::fs::write(desk.path("wide.png"), png(32, 18)).unwrap();
            desk.set("sample_still", "wide.png");
            made(&desk, &[("instruction", still), ("kind", "still")]).await;
            for words in ADOPTING {
                add_take(&desk, words, None).await;
                add_take(&desk, words, None).await;
                let id = job(&desk, words).await["id"].clone();
                let path = format!("/api/jobs/{}", id.as_str().unwrap());
                sent(&desk, reqwest::Method::PATCH, &path, json!({"chosen": 2})).await;
            }
        }),
        &[test!(
            "the number of the adopted take is bold and in the accent colour, on the cards of a video and of a still, whichever take is on show; adopted anew by a double click, the mark goes with it and no pill moves",
            the_adopted_number_is_in_the_accent_colour
        )],
    ),
    (
        set_up!(|desk| {
            take_films(&desk);
            taken(&desk, "コマを切る動画", "take-red.mp4", &["take-lime.mp4"]).await;
        }),
        &[test!(
            "a frame is cut out of the take on show",
            a_frame_is_cut_out_of_the_take_on_show
        )],
    ),
    (
        set_up!(|desk| {
            many_takes(&desk).await;
        }),
        &[test!(
            "cards of 1, 3 and 12 takes fit, folded and open, with the menu of a take and the window of 本採用",
            cards_of_many_takes_fit
        )],
    ),
    (
        set_up!(|desk| {
            four_takes(&desk).await;
        }),
        &[test!(
            "a right click opens the menu of a take under its pill and turns nothing; 採用 adopts, and says why when it cannot",
            the_menu_of_a_take_opens_under_its_pill
        )],
    ),
    (
        set_up!(|desk| {
            four_takes(&desk).await;
        }),
        &[test!(
            "a double click adopts a take that was made and no other; the last of two in a row is adopted; a take made meanwhile changes nothing on show",
            a_take_made_meanwhile_moves_nothing
        )],
    ),
    (
        set_up!(|desk| {
            four_takes(&desk).await;
            made(&desk, &[("instruction", "一本の動画")]).await;
            desk.set("hold", "");
            ordered(&desk, &[("instruction", "作っている動画")]).await;
        }),
        &[test!(
            "every card has one red bin at the right end of its foot, which asks about the whole card; the focus goes on to the card in its place",
            every_bin_is_red_at_the_right_end_of_its_foot
        )],
    ),
    (
        set_up!(|_desk| {}),
        &[test!(
            "the operations of the foot stay where they are, whatever the takes are; a press on 同じ内容でもう一度作る again and again adds a take each time",
            the_operations_of_the_foot_stay_where_they_are
        )],
    ),
    (
        set_up!(|desk| {
            for (name, early, last, pictures) in [
                ("last-22.mp4", "red", "yellow", 22),
                ("last-24.mp4", "lime", "cyan", 24),
                ("last-30.mp4", "blue", "magenta", 30),
            ] {
                numbered(&desk, name, early, last, pictures);
            }
            taken(
                &desk,
                "最後のコマの動画",
                "last-22.mp4",
                &["last-24.mp4", "last-30.mp4"],
            )
            .await;
        }),
        &[test!(
            "the last frames laid side by side are the last pictures of their videos; 続きを作成 begins the next video with the one on show",
            the_last_frames_are_their_videos_last_pictures
        )],
    ),
    (
        set_up!(|desk| {
            made(&desk, &[("instruction", ONE_MORE)]).await;
        }),
        &[test!(
            "a take of its model and one of a model after it, added to a card of one take, move neither the operations of its foot nor take 1",
            takes_added_to_a_card_of_one_move_nothing
        )],
    ),
    (
        set_up!(|desk| {
            let words = "二つのモデルの五本";
            let mut fields = vec![("instruction", words)];
            let models = ["本体 A", super::MODEL_B, super::MODEL_B, "本体 A", "本体 A"];
            fields.extend(models.map(|model| ("models", model)));
            made(&desk, &fields).await;
            takes_over(&desk, words, 5).await;
        }),
        &[test!(
            "a middle click three times with the pointer left on take 1 of 本体 A's takes 1, 4 and 5 and 本体 B's 2 and 3 leaves 2 and 3",
            a_pointer_left_on_take_one_deletes_its_models_takes_in_turn
        )],
    ),
    (
        set_up!(|desk| {
            twelve_of_three_models(&desk).await;
        }),
        &[
            test!(
                "the last frames of twelve takes of three models fit, with their numbers and models",
                the_last_frames_of_twelve_takes_fit
            ),
            test!(
                "a model's name of 27 letters is read whole over its takes, in the form and in the menu of another model where there is room",
                a_long_name_of_a_model_is_read_whole_where_there_is_room
            ),
        ],
    ),
    (
        set_up!(|desk| {
            twelve_tall_takes(&desk).await;
        }),
        &[test!(
            "tall last frames fit comfortably and clicking take 5 keeps it fully visible",
            tall_last_frames_keep_clicked_tile_in_view
        )],
    ),
];
