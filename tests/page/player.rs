//! The videos of a label played one after the other: the stage, and where it lies.
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    Group, LOOKS, LOOKS_AT_800, PAUSE, Page, Rig, arrange, box_of, cards_are, click, film, job,
    jobs, listed, made, nothing_spills, number, play, shows, three, unfold, until_is,
    wholly_in_sight,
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

/// How long the video of each card is, in seconds, as the browser reads it.
async fn lengths(page: &Page) -> Vec<f64> {
    let found = page
        .until(
            "the lengths of the videos are read",
            "const all = desk.cards().map((card) => card.querySelector('video').duration); \
             return all.every((seconds) => seconds > 0) && all;",
            Value::Null,
        )
        .await;
    found.as_array().unwrap().iter().map(number).collect()
}

/// Waits until the stage shows `colour`.
async fn on_stage(page: &Page, colour: &str) {
    until_is(
        page,
        &format!("the stage shows {colour}"),
        "return desk.onStage();",
        Value::Null,
        json!(colour),
    )
    .await;
}

/// Puts the player at `seconds` with its slider.
async fn slide_to(page: &Page, seconds: f64) {
    page.js(
        "desk.slide(desk.position(), String(arguments[0]));",
        json!([seconds]),
    )
    .await;
}

async fn the_videos_to_be_joined_carry_no_mark_between_them(page: Arc<Page>, desk: Arc<Rig>) {
    // the marks of the rows are page.player.test.ts's (jsdom); here, that nothing spills
    // sideways, folded, open and playing
    page.open(&desk.url("/")).await;
    cards_are(&page, 3, true).await;
    for (theme, width) in LOOKS_AT_800 {
        page.look(theme, width, 800).await;
        nothing_spills(&page, &format!("{theme}, {width}px, folded")).await;
        page.shot(&format!("joins-folded-{theme}-{width}"), true)
            .await;
    }
    page.look("light", 1280, 800).await;
    unfold(&page, 0).await;
    for (theme, width) in LOOKS_AT_800 {
        page.look(theme, width, 800).await;
        nothing_spills(&page, &format!("{theme}, {width}px, open")).await;
        page.shot(&format!("joins-opened-{theme}-{width}"), true)
            .await;
    }
    page.look("light", 1280, 800).await;
    play(&page, "未分類").await;
    click(&page, PAUSE, Value::Null).await;
    for (theme, width) in LOOKS_AT_800 {
        page.look(theme, width, 800).await;
        nothing_spills(&page, &format!("{theme}, {width}px, playing")).await;
        page.shot(&format!("joins-player-{theme}-{width}"), true)
            .await;
    }
}

/// Begins to note, every frame of the page, how the player stands, which card it marks as the
/// one on the stage, and the colour the middle of the stage shows: read back from
/// `window.notes`.
const NOTE: &str = "window.notes = []; const tick = () => { const player = desk.player(); \
    if (player) { notes.push({ at: performance.timeOrigin + performance.now(), \
      state: player.dataset.state, \
      card: desk.cards().findIndex((card) => card.querySelector('[aria-current=\"true\"]')), \
      colour: desk.onStage() }); } \
    requestAnimationFrame(tick); }; requestAnimationFrame(tick);";

async fn the_videos_of_a_label_play_one_after_the_other(page: Arc<Page>, desk: Arc<Rig>) {
    // the order, the marks and where the player stands are page.player.test.ts's (jsdom);
    // here, the pictures the browser draws on the stage, and the time they take
    page.open(&desk.url("/")).await;
    cards_are(&page, 3, true).await;
    let total: f64 = lengths(&page).await.iter().sum();
    page.js(NOTE, Value::Null).await;
    play(&page, "未分類").await;
    page.until(
        "the player plays",
        "return desk.player().dataset.state === 'playing';",
        Value::Null,
    )
    .await;
    page.until(
        "the player has played the videos",
        "return window.notes.some((note) => note.state === 'ended');",
        Value::Null,
    )
    .await;
    let notes = page.js("return window.notes;", Value::Null).await;
    let notes = notes.as_array().unwrap();
    let at = |note: &Value| number(&note["at"]);
    let playing: Vec<&Value> = notes
        .iter()
        .filter(|note| note["state"] == "playing")
        .collect();
    let began = at(playing[0]);
    let ended = at(notes.iter().find(|note| note["state"] == "ended").unwrap());

    // it takes as long as it is: nothing was waited for
    let took = (ended - began) / 1000.0;
    assert!(
        took > total - 0.3 && took < total + 0.6,
        "{took} seconds for videos of {total}"
    );

    // on the stage: each video from its first pictures to its last, and no other picture
    // between two videos, black or not
    let from = notes
        .iter()
        .position(|note| note["colour"] == "red")
        .unwrap();
    let shown: Vec<&Value> = notes[from..].iter().collect();
    let mut runs: Vec<&str> = Vec::new();
    for note in &shown {
        let colour = note["colour"].as_str().unwrap_or("hidden");
        if runs.last() != Some(&colour) {
            runs.push(colour);
        }
    }
    assert_eq!(
        runs,
        ["red", "yellow", "lime", "cyan", "blue", "magenta"],
        "the pictures on the stage"
    );
    let lasting = |colour: &str| {
        let first = shown
            .iter()
            .position(|note| note["colour"] == colour)
            .unwrap();
        let last = shown
            .iter()
            .rposition(|note| note["colour"] == colour)
            .unwrap();
        let after = shown.get(last + 1).unwrap_or(&shown[last]);
        (at(after) - at(shown[first])) / 1000.0
    };
    // the last picture of a video does not stand: its last quarter of a second, and the next
    // video at once
    for colour in ["yellow", "cyan"] {
        let seconds = lasting(colour);
        assert!(
            seconds > 0.15 && seconds < 0.45,
            "{colour} stands for {seconds} seconds"
        );
    }
    // the first picture of a video is on the stage within a few frames of the moment the
    // video took the stage: the last picture of the one before did not stand meanwhile
    for (card, colour) in [(1, "lime"), (2, "blue")] {
        let took = at(playing.iter().find(|note| note["card"] == card).unwrap());
        let first = at(shown.iter().find(|note| note["colour"] == colour).unwrap());
        let late = first - took;
        assert!(
            late > -50.0 && late < 100.0,
            "{colour} came {late}ms after card {card} took the stage"
        );
    }
    page.shot("preview-ended", true).await;
}

/// The longest frame of the page, in milliseconds, among those that end from `from` to `to`
/// (milliseconds, as `at` in the notes): the time from the note before to the note.
fn frames(notes: &[Value]) -> impl Fn(f64, f64) -> f64 + '_ {
    move |from, to| {
        notes
            .windows(2)
            .map(|pair| (number(&pair[0]["at"]), number(&pair[1]["at"])))
            .filter(|&(_, end)| end >= from && end <= to)
            .map(|(begin, end)| end - begin)
            .fold(0.0, f64::max)
    }
}

/// Makes a test video of a second at 24 pictures a second, with sound: its first picture is
/// `first`, the others are `rest`.
fn opening(desk: &Rig, name: &str, first: &str, rest: &str) {
    let colour =
        |c: &str, n: u32| format!("color=c={c}:s=160x96:r=24:d={:.6}", f64::from(n) / 24.0);
    let made = std::process::Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-y"])
        .args(["-f", "lavfi", "-i", &colour(first, 1)])
        .args(["-f", "lavfi", "-i", &colour(rest, 23)])
        .args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=44100:duration=1",
        ])
        .args(["-filter_complex", "[0:v][1:v]concat=n=2:v=1:a=0[v]"])
        .args(["-map", "[v]", "-map", "2:a", "-c:a", "aac", "-shortest"])
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
        .arg(desk.path(name))
        .status()
        .unwrap();
    assert!(made.success(), "the test video {name}");
}

async fn videos_with_sound_go_on_from_one_to_the_next_without_a_halt(
    page: Arc<Page>,
    desk: Arc<Rig>,
) {
    page.open(&desk.url("/")).await;
    cards_are(&page, 3, true).await;
    let lengths = lengths(&page).await;
    page.js(NOTE, Value::Null).await;
    play(&page, "未分類").await;
    page.until(
        "the player has played the videos",
        "return window.notes.some((note) => note.state === 'ended');",
        Value::Null,
    )
    .await;
    let notes = page.js("return window.notes;", Value::Null).await;
    let notes = notes.as_array().unwrap();
    let at = |colour: &str| {
        let note = notes.iter().find(|note| note["colour"] == colour);
        number(&note.unwrap_or_else(|| panic!("{colour} was not shown"))["at"])
    };
    // the next video is set moving on a frame, so each seam may be a frame off (README,
    // Limits), and a picture is seen on the frame after it shows. A busy machine draws longer
    // frames; a halt at a seam is longer than the frames around it
    let frame = frames(notes);
    let seams = ["cyan", "yellow"].map(|first| frame(at(first) - 100.0, at(first)));
    // the second picture of the next video follows its first as at a seam of the joined
    // video, a picture of 1/24 second, and at most a frame later for the frame the video was
    // set moving on and one for the frame its second picture is drawn on. A note taken late
    // lengthens the frame it ends as well
    for ((first, second), seam) in [("cyan", "lime"), ("yellow", "blue")]
        .into_iter()
        .zip(seams)
    {
        let stood = at(second) - at(first);
        let standing = frame(at(first), at(second));
        assert!(
            stood < 1000.0 / 24.0 + seam + standing,
            "the first picture, {first}, stood for {stood} ms, with frames of {seam} ms at the \
             seam and {standing} ms while it stood"
        );
    }
    // from the second picture of the first video to that of the third, the first two videos
    // and their seams take as long as the two videos are, give or take a frame at each seam
    // and the frame each end is seen on
    let took = (at("blue") - at("red")) / 1000.0;
    let two = lengths[0] + lengths[1];
    let ends = frame(at("red"), at("red")).max(frame(at("blue"), at("blue")));
    // and a few milliseconds a note is taken late within its frame
    let margin = (seams[0] + seams[1] + ends) / 1000.0 + 0.005;
    assert!(
        (took - two).abs() < margin,
        "{took} seconds for videos of {two}, with frames of {seams:?} ms at the seams and \
         {ends} ms at the ends"
    );
}

async fn the_player_is_stopped_and_moved(page: Arc<Page>, desk: Arc<Rig>) {
    // the buttons, the keys and where the player stands are page.player.test.ts's (jsdom);
    // here, the picture the browser draws on the stage there
    page.open(&desk.url("/")).await;
    cards_are(&page, 3, true).await;
    let first = lengths(&page).await[0];
    play(&page, "未分類").await;
    click(&page, PAUSE, Value::Null).await;
    let start = "desk.one('button', '再生', desk.player())";
    shows(&page, start, Value::Null).await;

    // moved with the slider: near the end of the first video, where its last pictures show
    slide_to(&page, first - 0.1).await;
    on_stage(&page, "yellow").await;
    // to where the first video ends: the second begins there
    slide_to(&page, first).await;
    on_stage(&page, "lime").await;
    // into the second video
    slide_to(&page, first + 0.25).await;
    on_stage(&page, "lime").await;
    page.shot("preview-paused", true).await;

    // with the keyboard, from anywhere in the player
    page.js(&format!("{start}.focus();"), Value::Null).await;
    page.key("Home").await;
    on_stage(&page, "red").await;
    page.key("Shift+ArrowRight").await;
    page.key("Shift+ArrowRight").await;
    on_stage(&page, "blue").await;
    page.key("End").await;
    on_stage(&page, "magenta").await;
}

async fn the_player_follows_the_list_as_it_is_changed(page: Arc<Page>, desk: Arc<Rig>) {
    // what the player does as the list is changed is page.stage.test.ts's (jsdom); here, the
    // picture the browser draws on the stage
    page.open(&desk.url("/")).await;
    cards_are(&page, 3, true).await;
    play(&page, "未分類").await;
    // the video on the stage is put at another place: it stays on the stage
    click(&page, "desk.fromMark(2)", Value::Null).await;
    click(&page, PAUSE, Value::Null).await;
    page.until(
        "the player is paused, and stays where it is",
        "const player = desk.player(); const at = desk.position().value; \
         return new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => \
           done(player.dataset.state === 'paused' && desk.position().value === at))));",
        Value::Null,
    )
    .await;
    page.js("desk.grip(2).focus();", Value::Null).await;
    page.key("ArrowUp").await;
    listed(
        &page,
        "the third is second",
        &["一本目の動画", "三本目の動画", "二本目の動画"],
    )
    .await;
    on_stage(&page, "blue").await;

    // the video on the stage is deleted: the one that stands where it stood shows, from its
    // beginning
    unfold(&page, 1).await;
    click(
        &page,
        "desk.one('button', '消す', desk.cards()[1])",
        Value::Null,
    )
    .await;
    click(
        &page,
        "desk.one('button', '消す', desk.dialog('動画を消す'))",
        Value::Null,
    )
    .await;
    cards_are(&page, 2, false).await;
    on_stage(&page, "lime").await;
}

async fn the_cross_in_the_top_right_corner_closes_the_player(page: Arc<Page>, desk: Arc<Rig>) {
    // what the cross does is page.stage.test.ts's (jsdom); here, its size and its place, in
    // sight as the player opens
    let closer = "desk.one('button', '閉じる', desk.player())";
    for (width, height) in [(1280, 800), (800, 700), (400, 800)] {
        let at = format!("{width}x{height}");
        page.look("light", width, height).await;
        page.open(&desk.url("/")).await;
        cards_are(&page, 2, true).await;
        play(&page, "未分類").await;
        // one cross, in the top right corner, above the picture
        wholly_in_sight(&page, closer, Value::Null).await;
        let whole = box_of(&page, "desk.player()", Value::Null).await;
        let cross = box_of(&page, closer, Value::Null).await;
        let stage = box_of(&page, "desk.player().querySelector('.stage')", Value::Null).await;
        assert!(
            (cross[2] - 36.0).abs() < 0.5 && (cross[3] - 36.0).abs() < 0.5,
            "{at}: {cross:?}"
        );
        assert!(cross[1] - whole[1] <= 48.0, "{at}: {cross:?} in {whole:?}");
        assert!(
            whole[0] + whole[2] - (cross[0] + cross[2]) <= 16.0,
            "{at}: {cross:?} in {whole:?}"
        );
        assert!(
            cross[1] + cross[3] <= stage[1],
            "{at}: {cross:?} above {stage:?}"
        );
        nothing_spills(&page, &at).await;
        page.shot(&format!("preview-cross-{width}x{height}"), false)
            .await;
    }
}

async fn a_video_that_cannot_be_read_leaves_the_player_in_sight(page: Arc<Page>, desk: Arc<Rig>) {
    // what is said, and reading it again, is page.player.test.ts's (jsdom); here, on a low
    // window, that what is said lies over the picture and the player stays in sight
    let second = job(&desk, "二本目の動画").await;
    let id = second["id"].as_str().unwrap();
    page.look("light", 1280, 500).await;
    page.open(&desk.url("/")).await;
    cards_are(&page, 3, true).await;
    // the second video is not answered
    page.block(&[&format!("*/api/jobs/{id}/takes/1/video")])
        .await;
    play(&page, "未分類").await;
    shows(
        &page,
        "desk.one('alert', undefined, desk.player())",
        Value::Null,
    )
    .await;
    wholly_in_sight(&page, "desk.player()", Value::Null).await;
    page.shot("preview-broken", true).await;
    page.block(&[]).await;
}

async fn videos_of_uneven_lengths_are_found_where_they_begin(page: Arc<Page>, desk: Arc<Rig>) {
    // which video is marked, and where the player stands, is page.player.test.ts's (jsdom);
    // here, the picture the browser draws on the stage there
    page.open(&desk.url("/")).await;
    cards_are(&page, 4, true).await;
    play(&page, "未分類").await;
    click(&page, PAUSE, Value::Null).await;
    page.key("Home").await;
    // on to each video in turn: it is that video that shows, at its beginning
    let current = "return desk.fromMark(arguments[0]).getAttribute('aria-current') === 'true';";
    for (n, colour) in [(1, "lime"), (2, "blue"), (3, "cyan")] {
        page.key("Shift+ArrowRight").await;
        page.until(&format!("video {n} is on the stage"), current, json!([n]))
            .await;
        on_stage(&page, colour).await;
    }
    // from the last video on: that video plays, not the one before it once more
    click(&page, "desk.fromMark(0)", Value::Null).await;
    page.until("the first video is on the stage", current, json!([0]))
        .await;
    click(&page, "desk.fromMark(3)", Value::Null).await;
    on_stage(&page, "cyan").await;
}

pub(super) const GROUPS: &[Group] = &[
    (
        set_up!(|desk| {
            three(&desk).await;
        }),
        &[
            test!(
                "the video on the stage is kept in sight where its card is higher than the room below the stage",
                the_video_on_the_stage_is_kept_in_sight
            ),
            test!(
                "the videos of a label play one after the other as they would be joined",
                the_videos_of_a_label_play_one_after_the_other
            ),
            test!(
                "the player is stopped and moved, with the mouse and with the keyboard",
                the_player_is_stopped_and_moved
            ),
            test!(
                "a video that cannot be read is said, and read again",
                a_video_that_cannot_be_read_leaves_the_player_in_sight
            ),
        ],
    ),
    (
        set_up!(|desk| {
            three(&desk).await;
        }),
        &[test!("the player fits", the_player_fits)],
    ),
    (
        set_up!(|desk| {
            three(&desk).await;
        }),
        &[test!(
            "the player follows the list as it is changed",
            the_player_follows_the_list_as_it_is_changed
        )],
    ),
    (
        set_up!(|desk| {
            for words in ["一本目", "二本目", "三本目"] {
                made(&desk, &[("instruction", words)]).await;
            }
        }),
        &[test!(
            "the videos to be joined carry no mark between them, folded, open and playing",
            the_videos_to_be_joined_carry_no_mark_between_them
        )],
    ),
    (
        set_up!(|desk| {
            for words in ["猫が窓の外を見る", "りんごが机の上で転がる"] {
                made(&desk, &[("instruction", words)]).await;
            }
        }),
        &[test!(
            "the cross in the top right corner of the player closes it, and the form is as it was",
            the_cross_in_the_top_right_corner_closes_the_player
        )],
    ),
    (
        set_up!(|desk| {
            // 73 pictures at 24 a second: the sums of such lengths are not exact
            for (name, early, late) in [
                ("odd-red.mp4", "red", "yellow"),
                ("odd-lime.mp4", "lime", "yellow"),
                ("odd-blue.mp4", "blue", "yellow"),
                ("odd-cyan.mp4", "cyan", "magenta"),
            ] {
                film(&desk, name, early, late, "160x96", Some(73));
                desk.set("sample", name);
                made(&desk, &[("instruction", &format!("{early} の動画"))]).await;
            }
            desk.clear("sample");
        }),
        &[test!(
            "videos whose lengths do not add up evenly are found where they begin",
            videos_of_uneven_lengths_are_found_where_they_begin
        )],
    ),
    (
        set_up!(|desk| {
            // a first picture of its own: the second one shows when the video moves
            for (name, first, rest) in [
                ("open-red.mp4", "magenta", "red"),
                ("open-lime.mp4", "cyan", "lime"),
                ("open-blue.mp4", "yellow", "blue"),
            ] {
                opening(&desk, name, first, rest);
                desk.set("sample", name);
                made(&desk, &[("instruction", &format!("{rest} の動画"))]).await;
            }
            desk.clear("sample");
        }),
        &[test!(
            "videos with sound go on from one to the next without a halt",
            videos_with_sound_go_on_from_one_to_the_next_without_a_halt
        )],
    ),
];
