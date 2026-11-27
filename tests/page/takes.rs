//! The takes of a job, shown in one card: turned through, adopted, and the foot of the card.
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    CARD_COLOUR, Group, Instant, LOOKS, LOOKS_AT_800, Page, Rig, add_take, aim, another_take,
    box_of, cards_are, click, click_at, film, gone, job, made, nothing_spills, ordered, pictured,
    png, press, sent, shows, takes_over, unfold, until_is, within,
};

/// The first card.
const FIRST: &str = "desk.cards()[0]";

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
fn numbered(desk: &Rig, name: &str, early: &str, last: &str, pictures: u32) {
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

/// The colours the last frames of the first card show, as the browser decodes them: null for
/// a frame not decoded yet.
const LAST_FRAMES: &str = "return [...desk.cards()[0].querySelectorAll('.frames video')]\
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
        &format!("desk.one('button', '最後のコマを並べる', {FIRST})"),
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
        &format!("desk.one('radio', /^最後のコマ・候補 2・/, {FIRST}).closest('label')"),
        Value::Null,
    )
    .await;
    click(
        &page,
        &format!("desk.one('button', '続きを作成', {FIRST})"),
        Value::Null,
    )
    .await;
    until_is(
        &page,
        "the video that goes on begins with the last picture of the second take, whole",
        "const img = desk.all('group', '開始画')[0]?.querySelector('img[src^=\"blob:\"]'); \
         return img && img.complete && img.naturalWidth > 0 \
           ? [desk.nearest(desk.drawn(img)), img.naturalWidth, img.naturalHeight] : null;",
        Value::Null,
        json!(["cyan", 160, 96]),
    )
    .await;
    page.shot("last-frames-next", true).await;
}

/// The panel of the first card that changes its last frame with phrases.
const PROCESS: &str = "desk.one('group', '最後のコマを加工', desk.cards()[0])";

async fn the_last_frame_is_changed_with_phrases(page: Arc<Page>, desk: Arc<Rig>) {
    // what the panel offers and sends is page.process.test.ts's (jsdom); here, that twenty
    // phrases fit in it in every look, and that the picture the still changes is the last
    // picture of the video as the browser decodes it
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    click(
        &page,
        &format!("desk.one('button', '最後のコマを加工', {FIRST})"),
        Value::Null,
    )
    .await;
    shows(&page, PROCESS, Value::Null).await;
    // three chosen: the list of steps shows under the phrases
    for name in ["線 2", "影 3", "線 6"] {
        click(
            &page,
            &format!("desk.one('button', arguments[0], {PROCESS})"),
            json!([name]),
        )
        .await;
    }
    for (theme, width) in [
        ("dark", 1280),
        ("light", 1280),
        ("dark", 360),
        ("light", 360),
    ] {
        let at = format!("{theme}, {width}px");
        page.look(theme, width, 800).await;
        nothing_spills(&page, &at).await;
        let card = box_of(&page, FIRST, Value::Null).await;
        let parts = page
            .js(
                &format!("return desk.all('button', undefined, {PROCESS}).map(desk.box);"),
                Value::Null,
            )
            .await;
        let parts = parts.as_array().unwrap();
        assert_eq!(parts.len(), 20 + 3 * 3 + 1, "{at}");
        for part in parts {
            let part = [0, 1, 2, 3].map(|n| super::number(&part[n]));
            within(part, card[0], card[0] + card[2], &at);
        }
        page.shot(&format!("process-{theme}-{width}"), true).await;
    }
    page.look("light", 1280, 800).await;
    click(
        &page,
        &format!("desk.one('button', '作る', {PROCESS})"),
        Value::Null,
    )
    .await;
    gone(&page, PROCESS, Value::Null).await;
    // the still is ordered with the last picture of the video: the 24th, which alone is cyan
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    let still = loop {
        let listed = super::jobs(&desk, "default").await;
        if let Some(still) = listed.into_iter().find(|one| one["kind"] == "still") {
            break still;
        }
        assert!(Instant::now() < deadline, "no still was ordered");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    let video = job(&desk, "加工する動画").await;
    let base = &still["pictures"]["base"];
    assert_eq!(
        base["name"],
        json!(format!("{}-024.png", video["id"].as_str().unwrap())),
        "{still}"
    );
    let bytes = desk
        .http
        .get(desk.url(&format!(
            "/api/jobs/{}/pictures/{}",
            still["id"].as_str().unwrap(),
            base["file"].as_str().unwrap()
        )))
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let picture = image::load_from_memory(&bytes).unwrap().to_rgb8();
    assert_eq!(picture.dimensions(), (160, 96), "the size of the video");
    let [r, g, b] = picture.get_pixel(120, 70).0;
    assert!(r < 60 && g > 190 && b > 190, "cyan, not {:?}", [r, g, b]);
    assert_eq!(
        (
            still["instruction"].clone(),
            still["steps"].as_array().map(Vec::len)
        ),
        (json!("輪郭の線を少し太くする 2"), Some(2)),
        "{still}"
    );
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

/// Whether the name of `arguments[0]` is read whole where the page shows the models: over its
/// takes on the first card, in the form's choice of model (with only that name in it, as wide
/// as the form lets it be), and in the menu that makes a take with another model.
const WHOLE: &str = "const name = arguments[0]; const card = desk.cards()[0]; \
    const tag = [...card.querySelectorAll('.lead .model')].find((tag) => tag.textContent === name); \
    const select = desk.one('combobox', 'モデル'); \
    const alone = select.cloneNode(false); alone.append(new Option(name)); \
    alone.style.position = 'absolute'; alone.style.visibility = 'hidden'; alone.style.maxWidth = 'none'; \
    select.after(alone); const needed = alone.getBoundingClientRect().width; alone.remove(); \
    const item = desk.one('menuitem', name, desk.menu()); \
    return { tag: tag.scrollWidth <= tag.clientWidth, title: tag.title === name, \
      select: select.getBoundingClientRect().width >= needed, \
      menu: item.scrollWidth <= item.clientWidth && item.getClientRects().length === 1 \
        && item.getBoundingClientRect().right <= window.innerWidth };";

async fn a_long_name_of_a_model_is_read_whole_where_there_is_room(page: Arc<Page>, desk: Arc<Rig>) {
    // where the names are shown, and which, is page.models.test.ts's and page.form.test.ts's
    // (jsdom); here, whether the browser has room for the whole of a long one
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    for (theme, width) in [("dark", 1280), ("dark", 400)] {
        page.look(theme, width, 800).await;
        click(
            &page,
            &format!("desk.one('button', '別のモデルで作る', {FIRST})"),
            Value::Null,
        )
        .await;
        let whole = page.js(WHOLE, json!([super::MODEL_C])).await;
        // a narrow window may cut it over the takes and in the form, where its title and
        // the menu still give it whole
        let expected = if width < 800 {
            json!({"menu": true, "title": true})
        } else {
            json!({"tag": true, "title": true, "select": true, "menu": true})
        };
        let kept = expected.as_object().unwrap().keys();
        let got: serde_json::Map<String, Value> =
            kept.map(|key| (key.clone(), whole[key].clone())).collect();
        assert_eq!(Value::Object(got), expected, "{width}px: {whole}");
        page.key("Escape").await;
    }
}

async fn the_last_frames_of_twelve_takes_fit(page: Arc<Page>, desk: Arc<Rig>) {
    // the frames, with their numbers and the names of their models, in every look
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    click(
        &page,
        &format!("desk.one('button', '最後のコマを並べる', {FIRST})"),
        Value::Null,
    )
    .await;
    until_is(
        &page,
        "twelve frames, of three models",
        &format!(
            "const tags = [...{FIRST}.querySelectorAll('.frames .tag')]; \
             return [tags.length, new Set(tags.map((tag) => tag.querySelector('.model')?.textContent)).size];"
        ),
        Value::Null,
        json!([12, 3]),
    )
    .await;
    for (theme, width) in LOOKS {
        let at = format!("{theme}, {width}px");
        page.look(theme, width, 800).await;
        page.until(
            "every frame is drawn",
            &format!(
                "return [...{FIRST}.querySelectorAll('.frames video')].every((video) => video.readyState >= 2);"
            ),
            Value::Null,
        )
        .await;
        nothing_spills(&page, &at).await;
        let card = box_of(&page, FIRST, Value::Null).await;
        let parts = page
            .js(
                &format!("return [...{FIRST}.querySelectorAll('.frames .tile, .frames .tag')].map(desk.box);"),
                Value::Null,
            )
            .await;
        for part in parts.as_array().unwrap() {
            let part = [0, 1, 2, 3].map(|n| super::number(&part[n]));
            within(part, card[0], card[0] + card[2], &at);
        }
        page.shot(&format!("last-frames-{theme}-{width}"), true)
            .await;
    }
}

async fn a_card_shows_the_take_it_uses(page: Arc<Page>, desk: Arc<Rig>) {
    // that the card shows the file of the take it uses is page.takes.test.ts's (jsdom); here,
    // what the browser draws of that file, and that the open card fits
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    // the first picture of the take it uses is lime; the others' are red and blue
    page.until(
        "the card shows the lime take",
        &format!(
            "const video = {FIRST}.querySelector('video'); if (video.readyState < 2) return false; \
             const [red, green, blue] = desk.drawn(video); return green > 150 && red < 100 && blue < 100;"
        ),
        Value::Null,
    )
    .await;
    nothing_spills(&page, "the open card").await;
}

/// Waits until the video of the first card shows `colour`.
async fn first_shows(page: &Page, colour: &str) {
    until_is(
        page,
        &format!("the first card shows {colour}"),
        CARD_COLOUR,
        json!([0]),
        json!(colour),
    )
    .await;
}

async fn the_takes_of_a_card_are_turned_through_and_adopted(page: Arc<Page>, desk: Arc<Rig>) {
    // what the takes say and do, with the mouse and the keys, is page.choose.test.ts's (jsdom);
    // here, what the browser shows of the videos it decodes and plays, and the colour of danger
    // it resolves
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    // the adopted take, which is the first that was made before one is adopted, is on show
    first_shows(&page, "red").await;
    // a press turns the card to another take, which plays
    click(&page, &format!("desk.pick({FIRST}, 2)"), Value::Null).await;
    page.until(
        "the take plays",
        &format!("return {FIRST}.querySelector('video').currentTime > 0;"),
        Value::Null,
    )
    .await;
    first_shows(&page, "lime").await;
    // adopted by a double click, it is what the card shows when the page is read anew
    let (x, y) = aim(&page, &format!("desk.pick({FIRST}, 2)"), Value::Null).await;
    page.double(x, y).await;
    shows(
        &page,
        &format!("desk.one('radio', '候補 2・出来た・採用', {FIRST})"),
        Value::Null,
    )
    .await;
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    first_shows(&page, "lime").await;
    // the bin of the card is in the colour of danger
    until_is(
        &page,
        "the bin is in the colour of danger",
        &format!(
            "const card = {FIRST}; const probe = document.createElement('span'); \
             probe.style.color = 'var(--c-danger)'; card.append(probe); \
             const danger = getComputedStyle(probe).color; probe.remove(); \
             return getComputedStyle(desk.one('button', '消す', card)).color === danger;"
        ),
        Value::Null,
        json!(true),
    )
    .await;
}

async fn the_take_of_a_still_turned_to_shows_its_picture(page: Arc<Page>, desk: Arc<Rig>) {
    // what the takes of a still do (turned, adopted, stopped, deleted, saved and used next) is
    // page.takes.test.ts's (jsdom); here, that the take turned to shows its own picture, as
    // the browser decodes it
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, false).await;
    unfold(&page, 0).await;
    pictures_read(&page, FIRST).await;
    click(&page, &format!("desk.pick({FIRST}, 2)"), Value::Null).await;
    until_is(
        &page,
        "the picture of the second take shows",
        &format!(
            "const img = desk.one('img', /^出来た静止画/, {FIRST}); \
             return img && [img.naturalWidth, img.naturalHeight];"
        ),
        Value::Null,
        json!([18, 32]),
    )
    .await;
}

/// The words of a video and of a still, each given three takes, of which the second is adopted.
const ADOPTING: [&str; 2] = ["三本の候補の動画", "三本の候補の静止画"];

/// The colour and the weight of the number of each of the three takes of the card ordered
/// with `arguments[0]`, as a computed style says them.
const NUMBERS: &str = "const card = desk.cardOf(arguments[0]); \
    return [1, 2, 3].map((n) => { \
      const style = getComputedStyle(desk.pick(card, n).querySelector('.n')); \
      return [style.color, style.fontWeight]; });";

/// Waits until the number of take `adopted` of the card ordered with `words` alone is bold
/// and in the accent colour, and the others are in the colour of the words, in the look now.
async fn adopted_is_marked(page: &Page, words: &str, adopted: usize, at: &str) {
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
        json!([words]),
        json!(marked),
    )
    .await;
}

async fn the_adopted_number_is_in_the_accent_colour(page: Arc<Page>, desk: Arc<Rig>) {
    // that the adopted number alone is bold, with no mark beside it, and named so, is
    // JobCard.test.ts's (jsdom); here, the colours the browser resolves
    page.open(&desk.url("/")).await;
    cards_are(&page, 2, false).await;
    for n in 0..2 {
        unfold(&page, n).await;
    }
    let pick = |n: usize| format!("desk.pick(desk.cardOf(arguments[0]), {n})");
    // open, the adopted take is on show (its pill has the accent border); then another is
    for on_show in [2, 3] {
        if on_show != 2 {
            for words in ADOPTING {
                click(&page, &pick(on_show), json!([words])).await;
            }
        }
        for (theme, width) in [
            ("dark", 1280),
            ("dark", 400),
            ("light", 1280),
            ("light", 400),
        ] {
            page.look(theme, width, 800).await;
            for words in ADOPTING {
                let at = format!("{words}, take {on_show} on show, {theme}, {width}px");
                adopted_is_marked(&page, words, 2, &at).await;
            }
            page.shot(&format!("adopted-{on_show}-on-show-{theme}-{width}"), true)
                .await;
        }
    }
    // adopted anew by a double click, the colour and the weight go with it; no pill moves
    // within its card (the window may scroll to the pill pressed)
    let pills = "const card = desk.cardOf(arguments[0]); const [x, y] = desk.box(card); \
        return [1, 2, 3].map((n) => { const [left, top, width, height] = desk.box(desk.pick(card, n)); \
        return [left - x, top - y, width, height]; });";
    for words in ADOPTING {
        let (x, y) = aim(&page, &pick(3), json!([words])).await;
        let before = page.js(pills, json!([words])).await;
        page.double(x, y).await;
        shows(
            &page,
            "desk.one('radio', '候補 3・出来た・採用', desk.cardOf(arguments[0]))",
            json!([words]),
        )
        .await;
        for theme in ["light", "dark"] {
            page.look(theme, 400, 800).await;
            adopted_is_marked(&page, words, 3, &format!("{words}, adopted anew, {theme}")).await;
        }
        assert_eq!(
            page.js(pills, json!([words])).await,
            before,
            "{words}: the pills stay"
        );
    }
}

async fn a_frame_is_cut_out_of_the_take_on_show(page: Arc<Page>, desk: Arc<Rig>) {
    // that the frame is drawn from the video of the take on show is page.takes.test.ts's
    // (jsdom); here, what the browser draws of that video, and of the frame cut out of it
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    click(&page, &format!("desk.pick({FIRST}, 2)"), Value::Null).await;
    first_shows(&page, "lime").await;
    click(
        &page,
        &format!("desk.one('button', 'コマを切り出す', {FIRST})"),
        Value::Null,
    )
    .await;
    click(
        &page,
        &format!("desk.one('button', '開始画', desk.one('group', 'コマを切り出す', {FIRST}))"),
        Value::Null,
    )
    .await;
    // the copy of the frame the slot holds
    until_is(
        &page,
        "the frame cut out is lime",
        "const img = desk.all('group', '開始画')[0]?.querySelector('img[src^=\"blob:\"]'); \
         return img && img.complete && img.naturalWidth > 0 ? desk.nearest(desk.drawn(img)) : null;",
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

/// Every part of every card lies inside it, and the page does not spill sideways.
async fn takes_fit(page: &Page, at: &str) {
    nothing_spills(page, at).await;
    let outside = page
        .js(
            "return desk.cards().flatMap((card, n) => { const box = card.getBoundingClientRect(); \
               return [...card.querySelectorAll(':scope > *, .takes .pick, .foot > *, .actions > *, .count')] \
                 .filter((part) => part.checkVisibility()) \
                 .map((part) => part.getBoundingClientRect()) \
                 .filter((part) => part.x < box.x - 0.5 || part.right > box.right + 0.5) \
                 .map((part) => `card ${n}: ${part.x}..${part.right} beyond ${box.x}..${box.right}`); });",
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
    // what the pills, the tallies, the menu and the window say, and where the focus goes, is
    // page.choose.test.ts's and page.adopt.test.ts's (jsdom); here, that it all fits in every
    // look, where the menu opens, and what lies between its items
    page.open(&desk.url("/")).await;
    cards_are(&page, 3, false).await;
    for (theme, width) in LOOKS_AT_800 {
        let at = format!("{theme}, {width}px, folded");
        page.look(theme, width, 800).await;
        takes_fit(&page, &at).await;
        pictured(&page).await;
        page.shot(&format!("takes-folded-{theme}-{width}"), true)
            .await;
    }
    page.look("light", 1280, 800).await;
    for n in 0..3 {
        unfold(&page, n).await;
    }
    click(&page, "desk.pick(desk.cards()[1], 4)", Value::Null).await;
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
        // the menu of a take: under its pill, within the window, a line between 作り直す and
        // 削除, and none between 採用, 本採用 and 作り直す
        press(page, "desk.pick(desk.cards()[2], 10)", Value::Null, "right").await;
        let menu = box_of(page, "desk.takeMenu()", Value::Null).await;
        let pill = box_of(
            page,
            "desk.pick(desk.cards()[2], 10).querySelector('.pill')",
            Value::Null,
        )
        .await;
        let width = f64::from(width);
        // under the pill from its left edge, or moved into the window where there is no room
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
        // a press between 作り直す and 削除 does nothing
        click_at(page, c[0] + c[2] / 2.0, (b[1] + b[3] + c[1]) / 2.0).await;
        assert_eq!(
            page.js(
                "return [desk.shows(desk.takeMenu()), desk.all('dialog').length, \
                   desk.all('radio', undefined, desk.one('group', '候補', desk.cards()[2])).length];",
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
        press(page, "desk.pick(desk.cards()[1], 3)", Value::Null, "right").await;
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
    // what a double click adopts and what the card shows is page.adopt.test.ts's (jsdom); here,
    // that the room of the video stays: the takes and the operations do not move
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    desk.set("hold", "");
    another_take(&desk, "四本の動画").await;
    shows(
        &page,
        &format!("desk.one('radio', /^候補 5・生成中/, {FIRST})"),
        Value::Null,
    )
    .await;
    let (x, y) = aim(&page, &format!("desk.pick({FIRST}, 5)"), Value::Null).await;
    page.double(x, y).await;
    let foot = format!("{FIRST}.querySelector('.foot')");
    let at_five = box_of(&page, &foot, Value::Null).await[1];
    click(&page, &format!("desk.pick({FIRST}, 1)"), Value::Null).await;
    page.until(
        "the first take plays",
        &format!("return !{FIRST}.querySelector('video').paused;"),
        Value::Null,
    )
    .await;
    let now = box_of(&page, &foot, Value::Null).await[1];
    assert!(
        (now - at_five).abs() <= 0.5,
        "the foot is at {now}, as at {at_five}"
    );
    desk.clear("hold");
    shows(
        &page,
        &format!("desk.one('radio', '候補 5・出来た', {FIRST})"),
        Value::Null,
    )
    .await;
}

async fn the_menu_of_a_take_opens_under_its_pill(page: Arc<Page>, desk: Arc<Rig>) {
    // what the menu holds and does is page.adopt.test.ts's (jsdom); here, where it opens
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    press(
        &page,
        &format!("desk.pick({FIRST}, 3)"),
        Value::Null,
        "right",
    )
    .await;
    let menu = box_of(&page, "desk.takeMenu()", Value::Null).await;
    let pill = box_of(
        &page,
        &format!("desk.pick({FIRST}, 3).querySelector('.pill')"),
        Value::Null,
    )
    .await;
    assert!(
        (menu[1] - (pill[1] + pill[3])).abs() <= 1.0,
        "{menu:?} under {pill:?}"
    );
    assert!((menu[0] - pill[0]).abs() <= 1.0, "{menu:?} from {pill:?}");
}

async fn every_bin_is_red_at_the_right_end_of_its_foot(page: Arc<Page>, desk: Arc<Rig>) {
    // what the bin asks and where the focus goes is page.adopt.test.ts's (jsdom); here, the
    // colour the bin is drawn in, and its place
    page.open(&desk.url("/")).await;
    cards_are(&page, 3, false).await;
    let bin = "desk.one('button', '消す', desk.cards()[arguments[0]])";
    for n in 0..3 {
        unfold(&page, n).await;
        until_is(
            &page,
            &format!("the bin of card {n} is in the colour of danger"),
            &format!("return getComputedStyle({bin}).color === desk.resolved('--c-danger');"),
            json!([n]),
            json!(true),
        )
        .await;
    }
    // folded and opened again: the same place
    let place = async || {
        let card = box_of(&page, FIRST, Value::Null).await;
        let found = box_of(&page, bin, json!([0])).await;
        card[0] + card[2] - found[0]
    };
    let before = place().await;
    click(&page, &format!("desk.opener({FIRST})"), Value::Null).await;
    page.until(
        "the bin is gone",
        &format!("return {bin} === null;"),
        json!([0]),
    )
    .await;
    unfold(&page, 0).await;
    let after = place().await;
    assert!(
        (after - before).abs() < f64::EPSILON,
        "the bin is at {after}, as at {before}"
    );
}

/// Where each operation of the foot of the last card is: from its right edge, and from the
/// top of its foot.
const PLACES: &str = "const card = desk.cards().at(-1); const right = card.getBoundingClientRect().right; \
    const top = card.querySelector('.foot').getBoundingClientRect().top; \
    return [...card.querySelectorAll('.foot .actions > *')].map((action) => { \
      const box = action.getBoundingClientRect(); \
      return `${action.getAttribute('aria-label')} ${(right - box.left).toFixed(1)} ${(box.top - top).toFixed(1)}`; });";
/// The last card.
const LAST: &str = "desk.cards().at(-1)";

/// Asserts that the operations of the foot of the last card stand where they stood (`first`).
async fn stays(page: &Page, first: &Value, what: &str) {
    assert_eq!(
        page.js(PLACES, Value::Null).await,
        *first,
        "the operations stay where they are: {what}"
    );
}

async fn the_operations_of_the_foot_stay_where_they_are(page: Arc<Page>, desk: Arc<Rig>) {
    // what each operation does is page.takes.test.ts's and page.choose.test.ts's (jsdom); here,
    // that the operations keep their places, and that the presses land where they are
    for (kind, width) in [("video", 1280), ("video", 400), ("still", 1280)] {
        let words = format!("{kind}-{width}");
        let mut fields = vec![("instruction", words.as_str())];
        if kind == "still" {
            fields.push(("kind", kind));
        }
        made(&desk, &fields).await;
        page.look("light", width, 800).await;
        page.open(&desk.url("/")).await;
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
        pictures_read(&page, LAST).await;
        let first = page.js(PLACES, Value::Null).await;
        // the desk offers several models of each kind: 別のモデルで作る is there as well; a
        // video has 最後のコマを加工 and 続きを作成 where a still has 次に使う and 保存する
        let operations = if kind == "video" { 9 } else { 8 };
        assert_eq!(
            first.as_array().unwrap().len(),
            operations,
            "{words}: {first}"
        );
        let stopper = format!("{LAST}.querySelector('.actions [aria-label=\"止める\"]')");
        gone(&page, &stopper, Value::Null).await;
        desk.set("hold", "");
        click(
            &page,
            &format!("desk.one('button', '同じ内容でもう一度作る', {LAST})"),
            Value::Null,
        )
        .await;
        page.until(
            "a second take is under way",
            &format!("return {LAST}.querySelector('.count .tally')?.textContent.endsWith('/2');"),
            Value::Null,
        )
        .await;
        stays(&page, &first, &format!("{words}: with a take more")).await;
        shows(&page, &stopper, Value::Null).await;
        shows(
            &page,
            &format!("desk.one('radio', /^候補 2・生成中/, {LAST})"),
            Value::Null,
        )
        .await;
        stays(&page, &first, &format!("{words}: while it is made")).await;
        // turned to the take in the making: what works on what was made cannot be used
        let foot = format!("{LAST}.querySelector('.foot')");
        let before = box_of(&page, &foot, Value::Null).await[1];
        click(&page, &format!("desk.pick({LAST}, 2)"), Value::Null).await;
        stays(&page, &first, &format!("{words}: turned to it")).await;
        let now = box_of(&page, &foot, Value::Null).await[1];
        assert!(
            (now - before).abs() < 0.5,
            "{words}: the foot is at {now}, as at {before}"
        );
        desk.clear("hold");
        shows(
            &page,
            &format!("desk.one('radio', /^候補 2・出来た/, {LAST})"),
            Value::Null,
        )
        .await;
        stays(&page, &first, &format!("{words}: once it is made")).await;
        gone(&page, &stopper, Value::Null).await;
        // nothing to stop: the place is kept, and the keyboard passes it over
        assert_eq!(
            page.js(
                &format!(
                    "const stop = {stopper}; stop.focus(); return document.activeElement === stop;"
                ),
                Value::Null
            )
            .await,
            json!(false),
            "{words}: what stops takes no focus"
        );
        pictures_read(&page, LAST).await;
        press(
            &page,
            &format!("desk.pick({LAST}, 2)"),
            Value::Null,
            "right",
        )
        .await;
        click(&page, &item("削除"), Value::Null).await;
        let pills = format!("return {LAST}.querySelectorAll('.takes .pick').length;");
        until_is(&page, "one take is left", &pills, Value::Null, json!(1)).await;
        stays(&page, &first, &format!("{words}: with one take")).await;

        pressed_again_and_again(&page, &desk, &words, &first).await;
    }
}

/// Where the pill of take 1 of the last card is: from its left edge, and from the top of its
/// foot.
const PILL_ONE: &str = "const card = desk.cards().at(-1); const left = card.getBoundingClientRect().left; \
    const top = card.querySelector('.foot').getBoundingClientRect().top; \
    const box = desk.pick(card, 1).getBoundingClientRect(); \
    return `${(box.left - left).toFixed(1)} ${(box.top - top).toFixed(1)}`;";

/// The words of a job of one take, which is given more.
const ONE_MORE: &str = "一本から増える動画";

async fn takes_added_to_a_card_of_one_move_nothing(page: Arc<Page>, desk: Arc<Rig>) {
    // what the pills say is page.choose.test.ts's (jsdom); here, that a take of its model and
    // then one of a model the form offers after it move neither the operations nor take 1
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
            &format!("return {LAST}.querySelectorAll('.takes .pick').length;"),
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
}

/// The numbers of the pills of the first card, as they stand.
const PILLS: &str = "return [...desk.cards()[0].querySelectorAll('.takes .pick input')].map((pill) => Number(pill.value));";

async fn a_pointer_left_on_take_one_deletes_its_models_takes_in_turn(
    page: Arc<Page>,
    desk: Arc<Rig>,
) {
    // what a middle click deletes is page.choose.test.ts's (jsdom); here, that the takes of a
    // model go on standing where its first stood while they go, before those of the next
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    assert_eq!(
        page.js(PILLS, Value::Null).await,
        json!([1, 4, 5, 2, 3]),
        "本体 A's takes, then 本体 B's"
    );
    let (x, y) = aim(&page, &format!("desk.pick({FIRST}, 1)"), Value::Null).await;
    page.mouse("moved", x, y, "none").await;
    for left in [4, 3, 2] {
        page.mouse("pressed", x, y, "middle").await;
        page.mouse("released", x, y, "middle").await;
        until_is(
            &page,
            &format!("{left} takes"),
            &format!("return {FIRST}.querySelectorAll('.takes .pick').length;"),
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

/// 同じ内容でもう一度作る pressed again and again without moving the pointer: a take each
/// time, and nothing else; the operations stay where they were (`first`).
async fn pressed_again_and_again(page: &Page, desk: &Rig, words: &str, first: &Value) {
    {
        let again = box_of(
            page,
            &format!("desk.one('button', '同じ内容でもう一度作る', {LAST})"),
            Value::Null,
        )
        .await;
        page.js(
            "window.pressed = []; document.addEventListener('click', (event) => \
               window.pressed.push(event.target.closest('a, button')?.getAttribute('aria-label') ?? ''), true);",
            Value::Null,
        )
        .await;
        for n in 2..=4 {
            click_at(page, again[0] + again[2] / 2.0, again[1] + again[3] / 2.0).await;
            until_is(
                page,
                &format!("{n} takes"),
                &format!("return {LAST}.querySelectorAll('.takes .pick').length;"),
                Value::Null,
                json!(n),
            )
            .await;
        }
        stays(page, first, &format!("{words}: pressed again")).await;
        assert_eq!(
            page.js("return window.pressed;", Value::Null).await,
            json!([
                "同じ内容でもう一度作る",
                "同じ内容でもう一度作る",
                "同じ内容でもう一度作る"
            ]),
            "{words}: every press is on 同じ内容でもう一度作る, and nothing else is pressed"
        );
        takes_over(desk, words, 4).await;
    }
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
            numbered(&desk, "last-24.mp4", "lime", "cyan", 24);
            taken(&desk, "加工する動画", "last-24.mp4", &[]).await;
            super::stills::twenty_phrases(&desk).await;
        }),
        &[test!(
            "the last frame is changed with phrases: twenty fit, and the still changes the last picture of the video",
            the_last_frame_is_changed_with_phrases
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
];
