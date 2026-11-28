//! The order of the videos of a label, changed with the mouse, the finger and the keys.
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    Group, Hand, Instant, MARK_SHOWS, Page, Rig, box_of, cards_are, enable_reorder, in_sight, kept,
    listed, made, number, ordered, shows, to_list, unfold, wholly_in_sight,
};

async fn the_videos_are_put_in_another_order_with_the_mouse(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    listed(&page, "the three cards", &["一本目", "二本目", "三本目"]).await;
    page.until(
        "the last card is in sight",
        "return desk.inView(desk.cards().at(-1)).then((seen) => seen > 0);",
        Value::Null,
    )
    .await;
    // grips are hidden by default to prevent accidental drag grabs
    assert_eq!(
        page.js("return desk.grip(0);", Value::Null).await,
        Value::Null,
        "grips hidden before enabling reorder mode"
    );
    enable_reorder(&page).await;
    // which is joined first can be read off the grips once reorder mode is on
    let grips =
        "return [0, 1, 2].map((n) => [desk.name(desk.grip(n)), desk.grip(n).textContent.trim()]);";
    let said = [1, 2, 3].map(|n| json!([format!("{n} 本目。順番を入れ替える"), n.to_string()]));
    assert_eq!(page.js(grips, Value::Null).await, json!(said), "the grips");

    // select the first card in the right-hand detail stage, then drag the third before it;
    // list rows remain compact 64px rows throughout
    unfold(&page, 0).await;
    page.until(
        "the detail stage video has its controls",
        "return desk.detail().querySelector('video').hasAttribute('controls');",
        Value::Null,
    )
    .await;
    let mut hand = Hand::new(&page);
    hand.take(2, 400.0, 12.0).await;
    let tallest = page
        .js(
            "return Math.max(...desk.cards().map((row) => row.getBoundingClientRect().height));",
            Value::Null,
        )
        .await;
    assert_eq!(tallest, json!(64), "the rows are short while one is held");
    assert_eq!(
        page.js(MARK_SHOWS, Value::Null).await,
        json!(false),
        "no line shows before the card is over another"
    );
    hand.over(0, true).await;
    page.until("the line shows where it goes", MARK_SHOWS, Value::Null)
        .await;
    let line = box_of(&page, "document.querySelector('.mark')", Value::Null).await;
    let first = box_of(&page, "desk.cards()[0]", Value::Null).await;
    assert!(
        line[1] < first[1],
        "the line {line:?} is before the first row {first:?}"
    );
    page.shot("sorting", false).await;
    page.js("performance.clearResourceTimings();", Value::Null)
        .await;
    hand.drop().await;
    page.until(
        "the new order is saved",
        "return performance.getEntriesByType('resource').some((one) => \
            one.name.endsWith('/api/labels/default/order') && one.responseStatus === 200);",
        Value::Null,
    )
    .await;

    listed(&page, "the third is first", &["三本目", "一本目", "二本目"]).await;
    assert_eq!(
        page.js("return desk.grip(0).textContent.trim();", Value::Null)
            .await,
        "1",
        "the first grip says 1"
    );
    assert_eq!(
        page.js(
            "return desk.cards()[0].textContent.includes('三本目');",
            Value::Null
        )
        .await,
        true,
        "the third is the first card"
    );
    page.until(
        "the card dropped is in sight",
        "return desk.inView(desk.cards()[0]).then((seen) => seen > 0);",
        Value::Null,
    )
    .await;
    assert_eq!(
        page.js(
            "return desk.opener(desk.cards()[1]).getAttribute('aria-current');",
            Value::Null
        )
        .await,
        json!("true"),
        "the selected card stays selected"
    );
    assert_eq!(
        kept(&desk).await,
        ["三本目", "一本目", "二本目"],
        "the desk keeps the new order"
    );
    page.shot("sorted", true).await;
    more_drags_and_a_new_video(&page, &desk).await;
}

/// A row dropped below the middle of another, a drag given up, the page read again and a
/// new video.
async fn more_drags_and_a_new_video(page: &Page, desk: &Rig) {
    let mut hand = Hand::new(page);
    // a row dropped below the middle of another goes after it
    hand.take(0, 400.0, 12.0).await;
    hand.over(1, false).await;
    hand.drop().await;
    listed(page, "the first is second", &["一本目", "三本目", "二本目"]).await;

    // the page is as tall with a card in hand as without, wherever the grip is taken
    let height = "return document.documentElement.scrollHeight;";
    let tall = page.js(height, Value::Null).await;
    hand.take(2, 100.0, -12.0).await;
    assert_eq!(
        page.js(height, Value::Null).await,
        tall,
        "the page is as tall with a card in hand"
    );
    page.key("Escape").await;
    hand.drop().await;
    listed(
        page,
        "a drag given up leaves the order",
        &["一本目", "三本目", "二本目"],
    )
    .await;

    page.open(&desk.url("/")).await;
    listed(page, "the order stays", &["一本目", "三本目", "二本目"]).await;
    enable_reorder(page).await;
    // a new video goes last
    made(desk, &[("instruction", "四本目")]).await;
    listed(
        page,
        "a new video goes last",
        &["一本目", "三本目", "二本目", "四本目"],
    )
    .await;
    assert_eq!(
        page.js("return desk.grip(3).textContent.trim();", Value::Null)
            .await,
        "4",
        "the new video is the fourth"
    );
}

/// Waits until the desk keeps the jobs of the default label in this order.
async fn keeps(desk: &Rig, words: &[&str]) {
    let deadline = Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let now = kept(desk).await;
        if now == words {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the desk keeps {now:?}, not {words:?}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// The alert of the page.
const ALERT: &str = "desk.one('alert')";

async fn a_drag_given_up_or_not_kept_leaves_the_order(page: Arc<Page>, desk: Arc<Rig>) {
    // what the alert says, and the order put back with the keys, is page.rows.test.ts's
    // (jsdom); here, the drags of the mouse, and that the alert comes into sight
    page.open(&desk.url("/")).await;
    cards_are(&page, 2, true).await;
    enable_reorder(&page).await;
    let mut hand = Hand::new(&page);
    // Escape gives the drag up
    hand.take(1, 400.0, 12.0).await;
    hand.over(0, true).await;
    page.until("the line shows where it goes", MARK_SHOWS, Value::Null)
        .await;
    page.key("Escape").await;
    page.until(
        "the line is gone, and the card is let go",
        "return !desk.shows(document.querySelector('.mark')) \
           && !desk.cards()[1].classList.contains('held');",
        Value::Null,
    )
    .await;
    hand.drop().await;
    listed(
        &page,
        "a drag given up leaves the order",
        &["一本目", "二本目"],
    )
    .await;
    // so does a drop where the row already is
    hand.take(1, 400.0, 12.0).await;
    hand.drop().await;
    listed(
        &page,
        "a drop where the row is leaves the order",
        &["一本目", "二本目"],
    )
    .await;
    keeps(&desk, &["一本目", "二本目"]).await;

    // the desk does not take the new order: the page says so and shows the order that is kept
    page.block(&["*/api/labels/default/order"]).await;
    hand.take(1, 400.0, 12.0).await;
    hand.over(0, true).await;
    hand.drop().await;
    shows(&page, ALERT, Value::Null).await;
    listed(&page, "the order that is kept", &["一本目", "二本目"]).await;
    // with the keyboard, far down the list: the word of it is in sight
    page.js("desk.grip(1).focus();", Value::Null).await;
    page.key("ArrowUp").await;
    in_sight(&page, ALERT, Value::Null).await;
    listed(&page, "the order that is kept", &["一本目", "二本目"]).await;
    page.block(&[]).await;
    hand.take(1, 400.0, 12.0).await;
    hand.over(0, true).await;
    hand.drop().await;
    listed(&page, "the new order", &["二本目", "一本目"]).await;
    page.until(
        "the alert is gone",
        &format!("return {ALERT} === null;"),
        Value::Null,
    )
    .await;
}

/// Waits until the page has stopped scrolling: it stands where it stood half a second before.
async fn scrolled_to_rest(page: &Page) {
    page.until(
        "the page comes to rest",
        "const before = window.scrollY; return new Promise((done) => { let frames = 30; \
           const look = () => { if (--frames > 0) { requestAnimationFrame(look); return; } \
             done(window.scrollY === before); }; requestAnimationFrame(look); });",
        Value::Null,
    )
    .await;
}

async fn a_card_held_at_the_edge_scrolls_the_list_as_far_as_it_reaches(
    page: Arc<Page>,
    desk: Arc<Rig>,
) {
    page.open(&desk.url("/")).await;
    cards_are(&page, 14, false).await;
    let header = box_of(&page, "document.querySelector('header')", Value::Null).await;
    // Left column subheader (.shelf-bar) stays pinned right below header while scrolling down
    page.js("window.scrollTo(0, 600);", Value::Null).await;
    page.until(
        "window scrolled down",
        "return window.scrollY >= 300;",
        Value::Null,
    )
    .await;
    let bar = box_of(&page, "document.querySelector('.shelf-bar')", Value::Null).await;
    assert!(
        (bar[1] - header[3]).abs() <= 2.0,
        "sticky subheader {bar:?} stays pinned right below header {header:?}"
    );
    page.shot("sticky-subheader-1280", false).await;
    page.js("window.scrollTo(0, 0);", Value::Null).await;
    enable_reorder(&page).await;
    let made: Vec<String> = (1..=14).map(|n| format!("{n} 本目")).collect();
    let made: Vec<&str> = made.iter().map(String::as_str).collect();

    // held at the lower edge: the list scrolls to its end, and stays in sight there
    let mut hand = Hand::new(&page);
    hand.take(0, 200.0, 12.0).await;
    page.until(
        "the last card is out of sight",
        "return desk.inView(desk.cards().at(-1)).then((seen) => seen === 0);",
        Value::Null,
    )
    .await;
    hand.drag(30.0, 720.0 - 10.0, 3).await;
    in_sight(&page, "desk.cards().at(-1)", Value::Null).await;
    scrolled_to_rest(&page).await;
    wholly_in_sight(&page, "desk.cards().at(-1)", Value::Null).await;
    in_sight(&page, "document.querySelector('.mark')", Value::Null).await;
    hand.drop().await;
    let mut moved = made[1..].to_vec();
    moved.push(made[0]);
    listed(&page, "the first is last", &moved).await;

    // and at the upper edge: the line before the first row is not under the header
    hand.take(13, 400.0, 12.0).await;
    hand.drag(30.0, header[3] + 10.0, 3).await;
    in_sight(&page, "desk.cards()[0]", Value::Null).await;
    scrolled_to_rest(&page).await;
    wholly_in_sight(&page, "desk.cards()[0]", Value::Null).await;
    let line = box_of(&page, "document.querySelector('.mark')", Value::Null).await;
    assert!(
        line[1] >= header[3],
        "the line {line:?} is below the header {header:?}"
    );
    hand.drop().await;
    listed(&page, "the first is first again", &made).await;
}

async fn a_card_is_taken_by_its_grip_with_a_finger(page: Arc<Page>, desk: Arc<Rig>) {
    page.look("light", 1280, 800).await;
    page.touches(true).await;
    page.open(&desk.url("/")).await;
    to_list(&page).await;
    cards_are(&page, 2, true).await;
    assert_eq!(
        page.js("return desk.grip(1);", Value::Null).await,
        Value::Null,
        "mobile list hides drag grips by default so scrolling never grabs a row"
    );
    enable_reorder(&page).await;
    page.js(
        "window.scrollBy(0, desk.grip(1).getBoundingClientRect().top - 400);",
        Value::Null,
    )
    .await;
    let grip = box_of(&page, "desk.grip(1)", Value::Null).await;
    let x = grip[0] + grip[2] / 2.0;
    let before = page.js("return window.scrollY;", Value::Null).await;
    page.touch("touchStart", x, grip[1] + 12.0).await;
    page.touch("touchMove", x, grip[1] + 20.0).await;
    page.touch("touchMove", x, grip[1] + 28.0).await;
    page.until(
        "the second card is held",
        "return desk.cards()[1].classList.contains('held');",
        Value::Null,
    )
    .await;
    assert_eq!(
        page.js("return window.scrollY;", Value::Null).await,
        before,
        "the finger on the grip does not scroll the page"
    );
    let first = box_of(&page, "desk.cards()[0]", Value::Null).await;
    page.touch("touchMove", x, first[1] + 30.0).await;
    page.touch("touchMove", x, first[1] + 10.0).await;
    page.until("the line shows where it goes", MARK_SHOWS, Value::Null)
        .await;
    page.touch("touchEnd", 0.0, 0.0).await;
    listed(&page, "the second is first", &["二本目", "一本目"]).await;
    keeps(&desk, &["二本目", "一本目"]).await;
    page.touches(false).await;
}

async fn folded_rows_are_put_in_another_order_with_the_mouse(page: Arc<Page>, desk: Arc<Rig>) {
    // what the keys, the hold and an open card do is page.rows.test.ts's (jsdom); here, where
    // the mouse drops a row, read off where the rows lie
    use super::cards::SIX;
    page.look("light", 1280, 800).await;
    page.open(&desk.url("/")).await;
    cards_are(&page, 6, false).await;
    enable_reorder(&page).await;
    let mut hand = Hand::new(&page);
    hand.take(0, 400.0, 12.0).await;
    hand.over(2, false).await;
    page.until("the line shows where it goes", MARK_SHOWS, Value::Null)
        .await;
    hand.drop().await;
    let moved = [SIX[1], SIX[2], SIX[0], SIX[3], SIX[4], SIX[5]];
    listed(&page, "the first is third", &moved).await;
    keeps(&desk, &moved).await;
    // and back with the keys
    page.js("desk.grip(2).focus();", Value::Null).await;
    page.key("ArrowUp").await;
    page.key("ArrowUp").await;
    listed(&page, "the first is first again", &SIX).await;

    // with the second open, the first is held: every card is one row
    unfold(&page, 1).await;
    hand.take(0, 400.0, 12.0).await;
    page.shot("folded-held-dark-1280", true).await;
    let heights = page
        .js(
            "return desk.cards().map((card) => card.getBoundingClientRect().height);",
            Value::Null,
        )
        .await;
    for height in heights.as_array().unwrap() {
        assert!(
            (number(height) - 64.0).abs() <= 4.0,
            "every card is one row: {heights}"
        );
    }
    hand.over(3, false).await;
    hand.drop().await;
    listed(
        &page,
        "the first is fourth",
        &[SIX[1], SIX[2], SIX[3], SIX[0], SIX[4], SIX[5]],
    )
    .await;
}

pub(super) const GROUPS: &[Group] = &[
    (
        set_up!(|desk| {
            for words in ["一本目", "二本目", "三本目"] {
                made(&desk, &[("instruction", words)]).await;
            }
        }),
        &[test!(
            "the videos of a label are put in another order with the mouse, and stay so",
            the_videos_are_put_in_another_order_with_the_mouse
        )],
    ),
    (
        set_up!(|desk| {
            for words in ["一本目", "二本目"] {
                made(&desk, &[("instruction", words)]).await;
            }
        }),
        &[test!(
            "a drag that is given up, or not kept, leaves the order as it was",
            a_drag_given_up_or_not_kept_leaves_the_order
        )],
    ),
    (
        set_up!(|desk| {
            desk.set("hold", "");
            for n in 1..=14 {
                ordered(&desk, &[("instruction", &format!("{n} 本目"))]).await;
            }
        }),
        &[test!(
            "a card held at the edge of the window scrolls the list, and no further than it reaches",
            a_card_held_at_the_edge_scrolls_the_list_as_far_as_it_reaches
        )],
    ),
    (
        set_up!(|desk| {
            for words in ["一本目", "二本目"] {
                made(&desk, &[("instruction", words)]).await;
            }
        }),
        &[test!(
            "a card is taken by its grip and dropped at another place",
            a_card_is_taken_by_its_grip_with_a_finger
        )],
    ),
    (
        set_up!(|desk| {
            super::cards::six(&desk).await;
        }),
        &[test!(
            "folded rows are put in another order with the mouse and the keys; an open card is open again after a drag",
            folded_rows_are_put_in_another_order_with_the_mouse
        )],
    ),
];
