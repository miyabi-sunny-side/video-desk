//! The post-processing of a video: the frame its player stands on, made a still by templates.
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    Group, Page, Rig, box_of, choose, click, gone, jobs, made, nothing_spills, number, shows,
    to_list, unfold, within,
};

/// The words of the video whose frames are post-processed.
const WORDS: &str = "番号を焼き込んだ動画";
const WINDOW: &str = "desk.dialog('後処理')";
/// The card of the video.
const CARD: &str = "desk.cardOf('番号を焼き込んだ動画')";
/// The open detail stage of the video.
const DETAIL: &str = "desk.detail()";

/// Where the video's card is among the cards, once it is listed.
async fn place(page: &Page) -> usize {
    to_list(page).await;
    let at = page
        .until(
            "the video is listed",
            &format!("const at = desk.cards().indexOf({CARD}); return at >= 0 ? at : null;"),
            Value::Null,
        )
        .await;
    usize::try_from(at.as_u64().unwrap()).unwrap()
}

/// Opens the window of the video's detail stage, chooses the first template of the label in its first
/// row where none is chosen yet, and registers the frame on show. Answers with the name of the
/// picture the still was ordered of, and what the window said of the frame.
async fn registered(page: &Page, desk: &Rig) -> (String, String) {
    let before = jobs(desk, "default").await.len();
    click(
        page,
        &format!("desk.one('button', '後処理', {DETAIL})"),
        Value::Null,
    )
    .await;
    shows(page, WINDOW, Value::Null).await;
    page.until(
        "the window read the flow",
        &format!("return {WINDOW}.querySelectorAll('select').length > 0;"),
        Value::Null,
    )
    .await;
    let first = page
        .js(
            &format!("return {WINDOW}.querySelector('select').options[1].label;"),
            Value::Null,
        )
        .await;
    if page
        .js(
            &format!("return {WINDOW}.querySelector('select').value === '';"),
            Value::Null,
        )
        .await
        == json!(true)
    {
        choose(
            page,
            &format!("{WINDOW}.querySelector('select')"),
            first.as_str().unwrap(),
        )
        .await;
    }
    let at = page
        .js(
            &format!("return {WINDOW}.querySelector('.at').textContent;"),
            Value::Null,
        )
        .await;
    click(
        page,
        &format!("desk.one('button', '見ているコマを登録', {WINDOW})"),
        Value::Null,
    )
    .await;
    gone(page, WINDOW, Value::Null).await;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let listed = jobs(desk, "default").await;
        if listed.len() > before {
            let still = listed.last().unwrap();
            let name = still["pictures"]["base"]["name"].as_str().unwrap();
            return (name.to_owned(), at.as_str().unwrap().to_owned());
        }
        assert!(std::time::Instant::now() < deadline, "the still is ordered");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

async fn the_frame_the_player_stands_on_is_registered(page: Arc<Page>, desk: Arc<Rig>) {
    // what the window does is page.after.test.ts's (jsdom): here, that the frame a real player
    // stands on is the one the still is ordered of
    page.open(&desk.url("/")).await;
    let id = jobs(&desk, "default")
        .await
        .into_iter()
        .find(|job| job["instruction"] == WORDS)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    unfold(&page, place(&page).await).await;
    // the player is moved to the middle of its 13th picture, and waits there
    page.until(
        "the player stands on the 13th picture",
        &format!(
            "const video = {DETAIL}.querySelector('video[controls]'); \
             if (video.readyState < 2) return false; \
             if (Math.abs(video.currentTime - 12.5 / 24) > 0.001) {{ video.pause(); video.currentTime = 12.5 / 24; return false; }} \
             return !video.seeking;"
        ),
        Value::Null,
    )
    .await;
    let (name, at) = registered(&page, &desk).await;
    assert_eq!(
        (name.as_str(), at.as_str()),
        (format!("{id}-013.png").as_str(), "コマ 13 / 24"),
        "the still is ordered of the picture the player stands on, and the window says which"
    );

    // played to its end, it stands on its last picture
    page.js(
        &format!(
            "const video = {DETAIL}.querySelector('video[controls]'); video.muted = true; video.currentTime = 0; video.play();"
        ),
        Value::Null,
    )
    .await;
    page.until(
        "the video was played to its end",
        &format!("return {DETAIL}.querySelector('video[controls]').ended;"),
        Value::Null,
    )
    .await;
    let (name, at) = registered(&page, &desk).await;
    assert_eq!(
        (name.as_str(), at.as_str()),
        (format!("{id}-024.png").as_str(), "コマ 24 / 24"),
        "the still is ordered of the picture the player stands on, and the window says which"
    );
}

/// The window of twenty templates with long names, three of them chosen: within the window
/// and readable, broad and narrow, dark and light.
async fn the_window_fits(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    for (theme, width) in [
        ("dark", 1280),
        ("light", 1280),
        ("dark", 360),
        ("light", 360),
    ] {
        let at = format!("{theme}, {width}px");
        page.look(theme, width, 640).await;
        unfold(&page, place(&page).await).await;
        click(
            &page,
            &format!("desk.one('button', '後処理', {DETAIL})"),
            Value::Null,
        )
        .await;
        shows(&page, WINDOW, Value::Null).await;
        page.until(
            "the window read the flow",
            &format!("return {WINDOW}.querySelectorAll('select').length > 0;"),
            Value::Null,
        )
        .await;
        // three rows chosen, the long names among them: the flow is kept for the next look
        for row in 0..3 {
            let empty = page
                .js(
                    &format!("const rows = {WINDOW}.querySelectorAll('select'); return rows.length <= arguments[0] || rows[arguments[0]].value === '';"),
                    json!([row]),
                )
                .await;
            if empty == json!(true) {
                let label = page
                    .js(
                        &format!("return {WINDOW}.querySelectorAll('select')[arguments[0]].options[arguments[0] * 3 + 3].label;"),
                        json!([row]),
                    )
                    .await;
                choose(
                    &page,
                    &format!("{WINDOW}.querySelectorAll('select')[{row}]"),
                    label.as_str().unwrap(),
                )
                .await;
            }
        }
        let window = box_of(&page, WINDOW, Value::Null).await;
        super::stills::in_window(window, width, 640, &at);
        nothing_spills(&page, &at).await;
        let parts = page
            .js(
                &format!("return [...{WINDOW}.querySelectorAll('select, input, button, img')].map(desk.box);"),
                Value::Null,
            )
            .await;
        let parts = parts.as_array().unwrap();
        assert!(parts.len() >= 4 + 4 + 3, "{at}: {parts:?}");
        for found in parts {
            let found = [0, 1, 2, 3].map(|n| number(&found[n]));
            within(found, window[0], window[0] + window[2], &at);
        }
        // a row is given most of the width of the window, the long name its whole
        let row = box_of(
            &page,
            &format!("{WINDOW}.querySelector('select')"),
            Value::Null,
        )
        .await;
        assert!(row[2] >= window[2] * 0.6, "{at}: {row:?} {window:?}");
        page.shot(&format!("after-{theme}-{width}"), false).await;
        page.key("Escape").await;
        gone(&page, WINDOW, Value::Null).await;
    }
}

pub(super) const GROUPS: &[Group] = &[(
    set_up!(|desk| {
        // the templates are kept from the still made first
        super::stills::twenty_templates(&desk).await;
        super::takes::numbered(&desk, "numbered-24.mp4", "lime", "cyan", 24);
        desk.set("sample", "numbered-24.mp4");
        made(&desk, &[("instruction", WORDS)]).await;
        desk.clear("sample");
    }),
    &[
        test!(
            "the frame a real player stands on, and its last once it was played to its end, are what 後処理 registers",
            the_frame_the_player_stands_on_is_registered
        ),
        test!(
            "the window of 後処理 fits, with twenty templates of long names, broad and narrow, dark and light",
            the_window_fits
        ),
    ],
)];
