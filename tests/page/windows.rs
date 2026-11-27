//! The windows that open over the page: in front of everything, and fitting the window.
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    Group, LOOKS_AT_800, Page, Rig, add_take, box_of, cards_are, click, in_sight, label, made,
    nothing_spills, png, press, reopen, shows, unfold, until_is, within,
};

/// The window that translates a passage of the prompt anew.
const RETRANSLATE: &str = "desk.dialog('訳し直す')";
/// Its field of the Japanese.
const JAPANESE: &str = "desk.one('textbox', '日本語の訳', desk.dialog('訳し直す'))";

/// What the mouse would press on each field and button of the window `dialog` finds (near
/// its left end, at its middle and near its right end), where that is not the window: none,
/// when the window is in front of everything on the page.
const UNDER: &str = "const dialog = eval(arguments[0]); const found = []; \
    for (const part of dialog.querySelectorAll('button, input, select, textarea')) { \
      if (!desk.shows(part)) continue; \
      const [x, y, width, height] = desk.box(part); \
      for (const along of [0.1, 0.5, 0.9]) { \
        const hit = document.elementFromPoint(x + width * along, y + height / 2); \
        if (hit === null || !dialog.contains(hit)) { \
          found.push(`${part.getAttribute('aria-label') ?? part.textContent.trim()} is under ${hit?.outerHTML.slice(0, 80) ?? 'nothing'}`); \
        } \
      } \
    } \
    return found;";

/// The card (from 0) whose video lies behind the middle line of what `target` finds, across
/// part of its width; -1 for none.
const BEHIND: &str = "const [x, y, width, height] = desk.box(eval(arguments[0])); const middle = y + height / 2; \
    return desk.cards().findIndex((card) => { \
      const video = card.querySelector('video'); if (!video) return false; \
      const [vx, vy, vw, vh] = desk.box(video); \
      return vx < x + width * 0.9 && vx + vw > x + width * 0.1 && middle >= vy && middle <= vy + vh; \
    });";

/// Selects `part` of the prompt as a mouse would: the page learns of it as it does of a
/// selection made by hand.
async fn select(page: &Page, part: &str) {
    page.js(
        "const box = desk.one('textbox', '動画の prompt'); const at = box.value.indexOf(arguments[0]); \
         box.focus(); box.setSelectionRange(at, at + arguments[0].length);",
        json!([part]),
    )
    .await;
    page.key("Shift").await;
}

/// Turns the wheel beside the open window until the video of card `n` lies behind what
/// `target` finds.
async fn video_behind(page: &Page, n: usize, target: &str, height: f64) {
    let to = box_of(page, target, Value::Null).await;
    let video = box_of(
        page,
        "desk.cards()[arguments[0]].querySelector('video')",
        json!([n]),
    )
    .await;
    page.mouse("moved", 4.0, height - 4.0, "none").await;
    page.wheel(
        4.0,
        height - 4.0,
        video[1] + video[3] / 2.0 - (to[1] + to[3] / 2.0),
    )
    .await;
    until_is(
        page,
        &format!("the video of card {n} is behind {target}"),
        BEHIND,
        json!([target]),
        json!(n),
    )
    .await;
}

/// Opens the window that translates `passage` anew, and waits until its field shows.
async fn translate_anew(page: &Page, passage: &str) {
    select(page, passage).await;
    click(page, "desk.one('button', '訳し直す')", Value::Null).await;
    page.until(
        "the field of the Japanese shows",
        &format!("return desk.shows({JAPANESE});"),
        Value::Null,
    )
    .await;
}

async fn the_window_that_translates_anew_opens_in_front_of_the_videos(
    page: Arc<Page>,
    desk: Arc<Rig>,
) {
    page.look("light", 1280, 800).await;
    page.open(&desk.url("/")).await;
    page.until(
        "the cards hold their videos",
        "return desk.cards().filter((card) => card.querySelector('video')).length === 3;",
        Value::Null,
    )
    .await;
    // the videos open, and a prompt written by the LLM to be changed before the next one
    for n in 0..3 {
        unfold(&page, n).await;
    }
    page.js("desk.fill(desk.words(), '猫が振り向く');", Value::Null)
        .await;
    click(&page, "desk.text('prompt を直してから作る')", Value::Null).await;
    click(
        &page,
        "desk.one('button', 'prompt を書かせる')",
        Value::Null,
    )
    .await;
    page.until(
        "the prompt is written",
        "return /It begins\\. Slowly\\./.test(desk.one('textbox', '動画の prompt')?.value);",
        Value::Null,
    )
    .await;

    // what the window does, and that it is in the top layer in front of the videos and the
    // header, is page.windows.test.ts's (jsdom); here, that nothing lies over its parts with a
    // video behind it, then another one the list is scrolled to
    let passage = "It begins. Slowly.";
    for (n, theme) in [(0, "dark"), (1, "light")] {
        page.look(theme, 1280, 800).await;
        translate_anew(&page, passage).await;
        video_behind(&page, n, JAPANESE, 800.0).await;
        assert_eq!(
            page.js(UNDER, json!([RETRANSLATE])).await,
            json!([]),
            "the {theme}"
        );
        nothing_spills(&page, theme).await;
        page.shot(&format!("retranslate-over-videos-{theme}-1280"), false)
            .await;
        click(
            &page,
            &format!("desk.one('button', '閉じる', {RETRANSLATE})"),
            Value::Null,
        )
        .await;
        page.until(
            "the window is gone",
            &format!("return {RETRANSLATE} === null;"),
            Value::Null,
        )
        .await;
    }

    // around it the scrim is what a press lands on: beside the window, not on the header, the
    // list or the form behind it
    for target in [
        "desk.one('button', 'ラベルを足す')",
        "desk.cards()[1].querySelector('video')",
        "desk.make()",
    ] {
        translate_anew(&page, passage).await;
        let at = box_of(&page, target, Value::Null).await;
        let frame = box_of(&page, RETRANSLATE, Value::Null).await;
        // the left end of the video, the middle of the rest: beside the window
        let x = if target.contains("video") {
            at[0] + 16.0
        } else {
            at[0] + at[2] / 2.0
        };
        let y = at[1] + at[3] / 2.0;
        assert!(
            x < frame[0] || x > frame[0] + frame[2],
            "{target} at {x} is beside {frame:?}"
        );
        assert_eq!(
            page.js(
                &format!("return {target}.contains(document.elementFromPoint(arguments[0], arguments[1]));"),
                json!([x, y]),
            )
            .await,
            json!(false),
            "{target} is not what a press at {x}, {y} lands on"
        );
        page.mouse("moved", x, y, "none").await;
        page.mouse("pressed", x, y, "left").await;
        page.mouse("released", x, y, "left").await;
        page.until(
            "the window is gone",
            &format!("return {RETRANSLATE} === null;"),
            Value::Null,
        )
        .await;
    }
}

async fn the_window_that_translates_anew_opens_in_front_of_the_videos_at_a_width(
    page: Arc<Page>,
    desk: Arc<Rig>,
) {
    // on a window split into halves the videos are smaller: the list is long enough for the
    // second and the third to be scrolled behind the window. What the window does with what is
    // written in it is page.translate.test.ts's (jsdom)
    let passage = "It begins. Slowly.";
    for width in [900, 800, 400, 320] {
        page.look("dark", width, 800).await;
        reopen(&page, &desk).await;
        cards_are(&page, 4, true).await;
        for n in 0..4 {
            unfold(&page, n).await;
        }
        page.js("desk.fill(desk.words(), '猫が振り向く');", Value::Null)
            .await;
        click(&page, "desk.text('prompt を直してから作る')", Value::Null).await;
        click(
            &page,
            "desk.one('button', 'prompt を書かせる')",
            Value::Null,
        )
        .await;
        page.until(
            "the prompt is written",
            "return /It begins\\. Slowly\\./.test(desk.prompt()?.value);",
            Value::Null,
        )
        .await;
        for (n, theme) in [(1, "dark"), (2, "light")] {
            let at = format!("{theme}, {width}px");
            page.look(theme, width, 800).await;
            translate_anew(&page, passage).await;
            video_behind(&page, n, JAPANESE, 800.0).await;
            assert_eq!(
                page.js(UNDER, json!([RETRANSLATE])).await,
                json!([]),
                "{at}"
            );
            nothing_spills(&page, &at).await;
            page.shot(&format!("retranslate-over-videos-{theme}-{width}"), false)
                .await;
            click(
                &page,
                &format!("desk.one('button', '閉じる', {RETRANSLATE})"),
                Value::Null,
            )
            .await;
            page.until(
                "the window is gone",
                &format!("return {RETRANSLATE} === null;"),
                Value::Null,
            )
            .await;
        }
    }
}

async fn every_other_window_opens_in_front_of_the_videos(page: Arc<Page>, desk: Arc<Rig>) {
    // that each is in the top layer, in front of the videos and the header, closes on Escape
    // and gives the focus back is page.windows.test.ts's (jsdom); here, that nothing lies over
    // its parts with a video scrolled behind it
    page.look("light", 1280, 800).await;
    page.open(&desk.url("/")).await;
    cards_are(&page, 4, true).await;
    for n in 0..3 {
        unfold(&page, n).await;
    }
    for name in [
        "開始画を選ぶ",
        "ラベルを足す",
        "ラベルを移す",
        "動画を消す",
        "候補 2 を本採用",
        "テーマ設定",
    ] {
        match name {
            "開始画を選ぶ" => {
                click(
                    &page,
                    "desk.one('button', undefined, desk.slot('開始画'))",
                    Value::Null,
                )
                .await;
            }
            "ラベルを足す" => {
                click(&page, "desk.one('button', 'ラベルを足す')", Value::Null).await;
            }
            "ラベルを移す" => {
                click(
                    &page,
                    "desk.one('button', 'ラベルを移す', desk.cards()[1])",
                    Value::Null,
                )
                .await;
            }
            "動画を消す" => {
                click(
                    &page,
                    "desk.one('button', '消す', desk.cards()[1])",
                    Value::Null,
                )
                .await;
            }
            "候補 2 を本採用" => {
                press(&page, "desk.pick(desk.cards()[1], 2)", Value::Null, "right").await;
                click(
                    &page,
                    "desk.one('menuitem', /^本採用/, desk.takeMenu())",
                    Value::Null,
                )
                .await;
            }
            _ => {
                click(&page, "desk.one('button', 'メニュー')", Value::Null).await;
                click(&page, "desk.one('button', 'テーマ設定')", Value::Null).await;
            }
        }
        let dialog = format!("desk.dialog('{name}')");
        shows(&page, &dialog, Value::Null).await;
        video_behind(&page, 1, &dialog, 800.0).await;
        assert_eq!(page.js(UNDER, json!([dialog])).await, json!([]), "{name}");
        page.key("Escape").await;
        page.until(
            &format!("{name} is gone"),
            &format!("return {dialog} === null;"),
            Value::Null,
        )
        .await;
    }
}

/// The window a reference picture is chosen in.
const REFS: &str = "desk.dialog('設定画を選ぶ')";

/// Opens the window a reference picture is chosen in.
async fn open_refs(page: &Page) {
    click(
        page,
        "desk.all('button', undefined, desk.all('group', '設定画')[0])[0]",
        Value::Null,
    )
    .await;
    shows(page, REFS, Value::Null).await;
}

async fn the_window_of_a_reference_picture_opens_in_three_tabs(page: Arc<Page>, desk: Arc<Rig>) {
    // its tabs, its keys and what each lists are page.windows.test.ts's (jsdom); here, where
    // its rows lie: the tabs, then the row of the file and the filter
    page.open(&desk.url("/")).await;
    open_refs(&page).await;
    shows(
        &page,
        &format!("desk.text('まだありません', {REFS})"),
        Value::Null,
    )
    .await;
    let tabs = box_of(
        &page,
        &format!("desk.one('tablist', undefined, {REFS})"),
        Value::Null,
    )
    .await;
    let files = box_of(
        &page,
        &format!("desk.one('button', 'ファイルから', {REFS})"),
        Value::Null,
    )
    .await;
    assert!(
        tabs[1] + tabs[3] <= files[1],
        "the tabs {tabs:?} are above {files:?}"
    );
    page.shot("picker-same-empty-dark", false).await;
}

/// A picture in the depot: its path, its title, its label, when it was made and its size.
type InDepot<'a> = (&'a str, &'a str, &'a str, u64, (u32, u32));

/// Puts pictures in the stand-in for the depot under labels, as another program or an earlier
/// order would have: `threejs/<path>`, made at `ms`, of the size given. `labels` says which
/// labels the depot has, and whether each is R18.
fn depot_has(desk: &Rig, labels: &Value, items: &[InDepot]) {
    std::fs::create_dir_all(desk.path("depot/threejs")).unwrap();
    let mut listed = Vec::new();
    for &(path, title, label, ms, (width, height)) in items {
        std::fs::write(
            desk.path(&format!("depot/threejs/{path}")),
            png(width, height),
        )
        .unwrap();
        listed.push(
            json!({"kind": "image", "source": "threejs", "path": path, "title": title,
            "labels": [label], "modified_ms": ms, "trashed_ms": null, "width": 32, "height": 18}),
        );
    }
    desk.set(
        "depot_catalog.json",
        &json!({"labels": labels, "items": listed}).to_string(),
    );
}

async fn another_labels_pictures_are_chosen_by_its_name(page: Arc<Page>, desk: Arc<Rig>) {
    // which labels it offers and what each lists are page.windows.test.ts's (jsdom); here,
    // that the select stands within the window, on its own row above the file and the filter
    page.open(&desk.url("/")).await;
    click(&page, "desk.tab('猫の部屋')", Value::Null).await;
    open_refs(&page).await;
    click(
        &page,
        &format!("desk.one('tab', '別ラベル', {REFS})"),
        Value::Null,
    )
    .await;
    let which = format!("desk.one('combobox', 'ラベル', {REFS})");
    shows(&page, &which, Value::Null).await;
    page.js(&format!("desk.choose({which}, 'りんご');"), Value::Null)
        .await;
    shows(
        &page,
        &format!("desk.one('button', 'りんごの絵', {REFS})"),
        Value::Null,
    )
    .await;
    let select = box_of(&page, &which, Value::Null).await;
    let files = box_of(
        &page,
        &format!("desk.one('button', 'ファイルから', {REFS})"),
        Value::Null,
    )
    .await;
    assert!(
        select[1] + select[3] <= files[1],
        "the select {select:?} is above {files:?}"
    );
    page.shot("picker-other-dark", false).await;
}

/// A label of a long name.
const LONG_LABEL: &str = "背景と小物と人物の見た目をまとめたラベル";

async fn the_window_of_a_reference_picture_fits(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    open_refs(&page).await;
    for (name, file) in [
        ("同ラベル", "same"),
        ("別ラベル", "other"),
        ("depot", "depot"),
    ] {
        page.look("light", 1280, 800).await;
        click(
            &page,
            &format!("desk.one('tab', arguments[0], {REFS})"),
            json!([name]),
        )
        .await;
        shows(
            &page,
            &format!("desk.all('listitem', undefined, {REFS})[0]"),
            Value::Null,
        )
        .await;
        for (theme, width) in LOOKS_AT_800 {
            let at = format!("{theme}, {width}px, {name}");
            page.look(theme, width, 800).await;
            nothing_spills(&page, &at).await;
            // the tabs and every control stay inside the window
            let frame = box_of(&page, REFS, Value::Null).await;
            let mut parts = vec![
                format!("desk.one('tablist', undefined, {REFS})"),
                format!("desk.one('button', 'ファイルから', {REFS})"),
                format!("desk.one('searchbox', undefined, {REFS})"),
                format!("desk.one('button', /枚を入れる$/, {REFS})"),
            ];
            if name == "別ラベル" {
                parts.push(format!("desk.one('combobox', 'ラベル', {REFS})"));
            }
            for part in parts {
                let found = box_of(&page, &part, Value::Null).await;
                within(
                    found,
                    frame[0],
                    frame[0] + frame[2],
                    &format!("{at}: {part}"),
                );
            }
            // the picture shows the tabs at rest, without the hover of the pointer
            page.mouse("moved", 1.0, 799.0, "none").await;
            page.shot(&format!("picker-{file}-{theme}-{width}"), false)
                .await;
        }
    }
}

async fn a_picture_the_depot_no_longer_has_is_said_in_its_slot(page: Arc<Page>, desk: Arc<Rig>) {
    // what the slot says, and that nothing is sent while it is there, is page.copies.test.ts's
    // (jsdom); here, where it lies
    page.open(&desk.url("/")).await;
    page.js("desk.fill(desk.words(), '執務室の猫');", Value::Null)
        .await;
    open_refs(&page).await;
    click(
        &page,
        &format!("desk.one('tab', 'depot', {REFS})"),
        Value::Null,
    )
    .await;
    click(
        &page,
        &format!("desk.one('button', '執務室', {REFS})"),
        Value::Null,
    )
    .await;
    click(
        &page,
        &format!("desk.one('button', '1 枚を入れる', {REFS})"),
        Value::Null,
    )
    .await;
    // the depot loses it before the order is made
    std::fs::remove_file(desk.path("depot/threejs/office.png")).unwrap();
    click(&page, "desk.make()", Value::Null).await;
    let slot = "desk.all('group', '設定画')[0]";
    let again = format!("desk.one('button', '設定画を選び直す', {slot})");
    shows(&page, &again, Value::Null).await;

    // in either theme, at a wide and a narrow window: the words stay whole, beside the name
    // and the cross
    for theme in ["dark", "light"] {
        for width in [1280, 400] {
            let at = format!("{theme}, {width}px");
            page.look(theme, width, 800).await;
            page.js(&format!("{slot}.scrollIntoViewIfNeeded();"), Value::Null)
                .await;
            in_sight(&page, "document.querySelector('.problem')", Value::Null).await;
            let button = box_of(&page, &again, Value::Null).await;
            let name = box_of(
                &page,
                &format!("{again}.querySelector('.name')"),
                Value::Null,
            )
            .await;
            let cross = box_of(
                &page,
                &format!("desk.one('button', '設定画を外す', {slot})"),
                Value::Null,
            )
            .await;
            // the icon and the words, each inside the slot and clear of the name and the cross
            for part in [
                format!("{again}.querySelector('.lost svg')"),
                format!("desk.text('無くなりました', {again})"),
            ] {
                let found = box_of(&page, &part, Value::Null).await;
                within(
                    found,
                    button[0],
                    button[0] + button[2],
                    &format!("{at}: {part}"),
                );
                assert!(
                    found[1] >= button[1] - 0.5
                        && found[1] + found[3] <= button[1] + button[3] + 0.5,
                    "{at}: {part} {found:?} lies in {button:?}"
                );
                for other in [name, cross] {
                    let apart = other[0] >= found[0] + found[2]
                        || other[0] + other[2] <= found[0]
                        || other[1] >= found[1] + found[3]
                        || other[1] + other[3] <= found[1];
                    assert!(apart, "{at}: {part} {found:?} is clear of {other:?}");
                }
            }
            // the words fit on their lines
            assert_eq!(
                page.js(
                    &format!("const lost = {again}.querySelector('.lost'); return lost.scrollWidth <= lost.clientWidth;"),
                    Value::Null
                )
                .await,
                json!(true),
                "{at}: the words fit"
            );
            nothing_spills(&page, &at).await;
            page.mouse("moved", 1.0, 799.0, "none").await;
            page.shot(&format!("slot-gone-{theme}-{width}"), true).await;
        }
    }
}

pub(super) const GROUPS: &[Group] = &[
    (
        set_up!(|desk| {
            for words in ["一本目の動画", "二本目の動画", "三本目の動画"] {
                made(&desk, &[("instruction", words)]).await;
            }
        }),
        &[test!(
            "the window that translates anew opens in front of the videos; what lies around it is not pressed",
            the_window_that_translates_anew_opens_in_front_of_the_videos
        )],
    ),
    (
        set_up!(|desk| {
            label(&desk, "解説", false).await;
            for words in [
                "一本目の動画",
                "二本目の動画",
                "三本目の動画",
                "四本目の動画",
            ] {
                made(&desk, &[("instruction", words)]).await;
            }
            add_take(&desk, "二本目の動画", None).await;
        }),
        &[
            test!(
                "the window that translates anew opens in front of the videos at a width",
                the_window_that_translates_anew_opens_in_front_of_the_videos_at_a_width
            ),
            test!(
                "every other window opens in front of the videos, and closes on Escape",
                every_other_window_opens_in_front_of_the_videos
            ),
            test!(
                "the window of a reference picture opens on the pictures of the open label, in three tabs",
                the_window_of_a_reference_picture_opens_in_three_tabs
            ),
        ],
    ),
    (
        set_up!(|desk| {
            depot_has(
                &desk,
                &json!({"りんご": false}),
                &[("apple.png", "りんごの絵", "りんご", 5, (32, 18))],
            );
            label(&desk, "りんご", false).await;
            label(&desk, "猫の部屋", false).await;
        }),
        &[test!(
            "another label's pictures are chosen by its name, and an ordinary label offers no R18 one",
            another_labels_pictures_are_chosen_by_its_name
        )],
    ),
    (
        set_up!(|desk| {
            let mut items = Vec::new();
            let titles: Vec<(String, String)> = (1..=5)
                .map(|n| (format!("same-{n}.png"), format!("同じラベルの絵 {n}")))
                .chain((1..=2).map(|n| (format!("other-{n}.png"), format!("別のラベルの絵 {n}"))))
                .collect();
            for (n, (path, title)) in titles.iter().enumerate() {
                let n = u64::try_from(n).unwrap();
                let (label, size) = if path.starts_with("same") {
                    ("未分類", if n % 2 == 1 { (18, 32) } else { (32, 18) })
                } else {
                    (LONG_LABEL, (32, 18))
                };
                items.push((path.as_str(), title.as_str(), label, 10 + n, size));
            }
            depot_has(&desk, &json!({"未分類": false, LONG_LABEL: false}), &items);
            label(&desk, LONG_LABEL, false).await;
        }),
        &[test!(
            "the window of a reference picture fits, with each of its tabs",
            the_window_of_a_reference_picture_fits
        )],
    ),
    (
        set_up!(|_desk| {}),
        &[test!(
            "a picture the depot no longer has says so in its slot, stops the order, and is chosen again",
            a_picture_the_depot_no_longer_has_is_said_in_its_slot
        )],
    ),
];
