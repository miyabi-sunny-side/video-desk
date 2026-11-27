//! The videos of a label played one after the other: the stage, and where it lies.
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    Group, LOOKS, PAUSE, Page, Rig, arrange, box_of, click, jobs, nothing_spills, play, three,
    unfold, until_is, wholly_in_sight,
};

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

pub(super) const GROUPS: &[Group] = &[
    (
        set_up!(|desk| {
            three(&desk).await;
        }),
        &[test!(
            "the video on the stage is kept in sight where its card is higher than the room below the stage",
            the_video_on_the_stage_is_kept_in_sight
        )],
    ),
    (
        set_up!(|desk| {
            three(&desk).await;
        }),
        &[test!("the player fits", the_player_fits)],
    ),
];
