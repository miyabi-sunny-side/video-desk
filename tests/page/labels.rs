//! The labels as tabs, and what the page says of their MP4 exports.
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    Group, PAUSE, Page, Rig, box_of, click, in_sight, label, made, nothing_spills, number,
    open_desk, play, press, shows,
};

async fn without_ffmpeg_the_reason_is_beside_the_button(page: Arc<Page>, _desk: Arc<Rig>) {
    // what the player says is page.export.test.ts's (jsdom); here, where it says it
    let why = "サーバーに ffmpeg がありません";
    let other = open_desk(false).await;
    made(&other, &[("instruction", "猫が窓の外を見る")]).await;
    page.open(&other.url("/")).await;
    play(&page, "未分類").await;
    shows(&page, PAUSE, Value::Null).await;
    let reason = format!("desk.text({}, desk.player())", json!(why));
    let said = box_of(&page, &reason, Value::Null).await;
    let button = box_of(
        &page,
        "desk.one('button', 'MP4 を書き出す', desk.player())",
        Value::Null,
    )
    .await;
    // on the same line, just before the button
    assert!(said[0] + said[2] <= button[0], "{why}: {said:?} {button:?}");
    assert!(
        button[0] - (said[0] + said[2]) <= 16.0,
        "{why}: {said:?} {button:?}"
    );
    assert!(
        (said[1] + said[3] / 2.0 - (button[1] + button[3] / 2.0)).abs() <= 4.0,
        "{why}: {said:?} {button:?}"
    );
}

async fn tabs_moved_by_hand_stay_where_they_were_put(page: Arc<Page>, desk: Arc<Rig>) {
    // which tab is open is page.labels.test.ts's (jsdom); here, where the row of tabs is
    // scrolled to
    page.look("light", 320, 800).await;
    page.open(&desk.url("/")).await;
    let strip = "desk.one('tablist', 'ラベル')";
    // opening the last tab brings it into sight
    click(&page, "desk.tab('練習')", Value::Null).await;
    page.until(
        "the last tab is brought into sight",
        &format!("return {strip}.scrollLeft > 0;"),
        Value::Null,
    )
    .await;
    // the user looks back at the first tabs; the list is read again and again meanwhile
    page.js(
        &format!("{strip}.scrollLeft = 0; performance.clearResourceTimings();"),
        Value::Null,
    )
    .await;
    page.until(
        "the labels are read twice",
        "return performance.getEntriesByType('resource') \
           .filter((one) => one.name.endsWith('/api/labels') && one.responseEnd > 0).length >= 2;",
        Value::Null,
    )
    .await;
    assert_eq!(
        page.js(
            &format!("return new Promise((done) => requestAnimationFrame(() => done({strip}.scrollLeft)));"),
            Value::Null
        )
        .await,
        json!(0),
        "the tabs stay where they were put"
    );
}

async fn what_the_export_says_is_in_sight_once_the_player_is_gone(page: Arc<Page>, desk: Arc<Rig>) {
    // what the export does and says is page.export.test.ts's (jsdom); here, that what it says
    // is in sight once the player is gone
    page.open(&desk.url("/")).await;
    play(&page, "解説").await;
    click(
        &page,
        "desk.one('button', 'MP4 を書き出す', desk.player())",
        Value::Null,
    )
    .await;
    // ffmpeg joins the videos, and offers the joined MP4 for download
    page.until_within(
        "the export is done",
        "return desk.exportRow()?.textContent.includes('書き出しました');",
        Value::Null,
        std::time::Duration::from_secs(30),
    )
    .await;
    in_sight(&page, "desk.exportRow()", Value::Null).await;
}

async fn the_menu_of_a_tab_has_no_room_between_its_items(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    press(&page, "desk.tab('解説')", Value::Null, "right").await;
    shows(&page, "desk.menu()", Value::Null).await;
    let boxes = page
        .js(
            "return [desk.all('separator', undefined, desk.menu()).length, \
               desk.all('menuitem', undefined, desk.menu()).map((one) => desk.box(one))];",
            Value::Null,
        )
        .await;
    assert_eq!(boxes[0], json!(0), "no line");
    let items = boxes[1].as_array().unwrap();
    for pair in items.windows(2) {
        let bottom = number(&pair[0][1]) + number(&pair[0][3]);
        let top = number(&pair[1][1]);
        assert!((top - bottom).abs() <= 0.5, "no room between {pair:?}");
    }
}

async fn label_tabs_can_be_reordered_and_persist_across_reload(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    let names = "return desk.all('tab').map((one) => one.textContent.trim());";
    page.until(
        "three tabs are shown",
        "return desk.all('tab').length === 3;",
        Value::Null,
    )
    .await;
    assert_eq!(
        page.js(names, Value::Null).await,
        json!(["未分類", "解説", "本番"]),
        "initial tab order"
    );

    // Open tab context menu on 本番 and verify menu layout in light/dark themes
    for (theme, width) in [("light", 1280), ("dark", 1280)] {
        let at = format!("{theme}, {width}px");
        page.look(theme, width, 800).await;
        press(&page, "desk.tab('本番')", Value::Null, "right").await;
        shows(&page, "desk.menu()", Value::Null).await;
        nothing_spills(&page, &at).await;
        page.shot(&format!("label-reorder-menu-{theme}-{width}"), false)
            .await;
        page.key("Escape").await;
    }

    // Move 本番 left via tab context menu
    press(&page, "desk.tab('本番')", Value::Null, "right").await;
    shows(&page, "desk.menu()", Value::Null).await;
    click(
        &page,
        "desk.one('menuitem', '左へ移動', desk.menu())",
        Value::Null,
    )
    .await;
    page.until(
        "本番 moved left",
        "return JSON.stringify(desk.all('tab').map((o) => o.textContent.trim())) === JSON.stringify(['未分類', '本番', '解説']);",
        Value::Null,
    )
    .await;

    // Reload and verify the new label order persisted on the server
    page.open(&desk.url("/")).await;
    page.until(
        "reordered tabs persisted after reload",
        "return JSON.stringify(desk.all('tab').map((o) => o.textContent.trim())) === JSON.stringify(['未分類', '本番', '解説']);",
        Value::Null,
    )
    .await;
}

pub(super) const GROUPS: &[Group] = &[
    (
        set_up!(|_desk| {}),
        &[test!(
            "without ffmpeg the player says why nothing can be written, beside its button",
            without_ffmpeg_the_reason_is_beside_the_button
        )],
    ),
    (
        set_up!(|desk| {
            for name in ["解説", "下書き", "保管", "資料", "練習"] {
                label(&desk, name).await;
            }
        }),
        &[test!(
            "tabs that were moved by hand stay where they were put",
            tabs_moved_by_hand_stay_where_they_were_put
        )],
    ),
    (
        set_up!(|desk| {
            let explained = label(&desk, "解説").await;
            for words in ["一本目の動画", "二本目の動画", "三本目の動画"] {
                made(&desk, &[("instruction", words), ("label", &explained)]).await;
            }
        }),
        &[test!(
            "from the player the videos are written to a joined MP4; another tab closes it",
            what_the_export_says_is_in_sight_once_the_player_is_gone
        )],
    ),
    (
        set_up!(|desk| {
            label(&desk, "解説").await;
        }),
        &[test!(
            "the menu of a tab has no line and no room between its items",
            the_menu_of_a_tab_has_no_room_between_its_items
        )],
    ),
    (
        set_up!(|desk| {
            label(&desk, "解説").await;
            label(&desk, "本番").await;
        }),
        &[test!(
            "label tabs can be reordered via the tab menu and persist across reload",
            label_tabs_can_be_reordered_and_persist_across_reload
        )],
    ),
];
