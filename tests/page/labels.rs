//! The labels as tabs, and what the page says of their exports to the depot.
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    Group, LOOKS_AT_800, PAUSE, Page, Rig, box_of, click, in_sight, label, made, nothing_spills,
    number, open_desk, play, press, sent, shows, to_list, within,
};

/// What the page says, under the open tab, about making the depot's label R18 with its label.
const ZONING: &str = "desk.one('group', 'depot のラベル')";

async fn a_depot_that_does_not_make_the_label_r18_is_told(page: Arc<Page>, desk: Arc<Rig>) {
    // what the tab and the row say, and asking again, is page.export.test.ts's (jsdom); here,
    // that the row, with the reason open, stays in the window
    page.open(&desk.url("/")).await;
    click(
        &page,
        "desk.tab('講座 R18 depot のラベルを R18 にできていません')",
        Value::Null,
    )
    .await;
    click(
        &page,
        &format!("desk.text('詳しく', {ZONING})"),
        Value::Null,
    )
    .await;
    page.until(
        "the reason is told",
        &format!("return {ZONING}?.textContent.includes('HTTP 500');"),
        Value::Null,
    )
    .await;
    for (theme, width) in LOOKS_AT_800 {
        let at = format!("{theme}, {width}px");
        page.look(theme, width, 800).await;
        to_list(&page).await;
        nothing_spills(&page, &at).await;
        let row = box_of(&page, ZONING, Value::Null).await;
        within(row, 0.0, f64::from(width), &at);
        page.shot(&format!("zoning-failed-{theme}-{width}"), true)
            .await;
    }
}

async fn a_depot_that_does_not_rename_its_label_is_told(page: Arc<Page>, desk: Arc<Rig>) {
    // what the tab and the row say, and asking again, is page.export.test.ts's (jsdom); here,
    // that the row, with the reason open, stays in the window
    page.open(&desk.url("/")).await;
    click(
        &page,
        "desk.tab('講座 depot のラベル「旧講座」を付け替えられていません')",
        Value::Null,
    )
    .await;
    click(
        &page,
        &format!("desk.text('詳しく', {ZONING})"),
        Value::Null,
    )
    .await;
    page.until(
        "the reason is told",
        &format!("return {ZONING}?.textContent.includes('HTTP 500');"),
        Value::Null,
    )
    .await;
    for (theme, width) in [
        ("light", 1280),
        ("dark", 1280),
        ("light", 800),
        ("dark", 800),
    ] {
        let at = format!("{theme}, {width}px");
        page.look(theme, width, 800).await;
        to_list(&page).await;
        nothing_spills(&page, &at).await;
        let row = box_of(&page, ZONING, Value::Null).await;
        within(row, 0.0, f64::from(width), &at);
        page.shot(&format!("rename-failed-{theme}-{width}"), true)
            .await;
    }
}

async fn without_a_depot_or_ffmpeg_the_reason_is_beside_the_button(
    page: Arc<Page>,
    _desk: Arc<Rig>,
) {
    // what the player says is page.export.test.ts's (jsdom); here, where it says it
    for (depot, ffmpeg, why) in [
        (false, true, "depot の設定がありません"),
        (true, false, "サーバーに ffmpeg がありません"),
    ] {
        let other = open_desk(depot, ffmpeg).await;
        made(&other, &[("instruction", "猫が窓の外を見る")]).await;
        page.open(&other.url("/")).await;
        play(&page, "未分類").await;
        shows(&page, PAUSE, Value::Null).await;
        let reason = format!("desk.text({}, desk.player())", json!(why));
        let said = box_of(&page, &reason, Value::Null).await;
        let button = box_of(
            &page,
            "desk.one('button', 'depot に書き出す', desk.player())",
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
        "desk.one('button', 'depot に書き出す', desk.player())",
        Value::Null,
    )
    .await;
    // ffmpeg joins the videos, and the depot is sent the file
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
        set_up!(|desk| {
            let course = label(&desk, "講座", false).await;
            made(
                &desk,
                &[("instruction", "猫が窓の外を見る"), ("label", &course)],
            )
            .await;
            label(&desk, "別の棚", false).await;
            desk.set(
                "depot_catalog.json",
                &json!({"labels": {"講座": false}, "items": []}).to_string(),
            );
            desk.set("depot_label_refused", "");
            let path = format!("/api/labels/{course}");
            sent(&desk, reqwest::Method::PATCH, &path, json!({"r18": true})).await;
        }),
        &[test!(
            "a depot that does not make the label R18 is told on the tab and under it, and is asked again",
            a_depot_that_does_not_make_the_label_r18_is_told
        )],
    ),
    (
        set_up!(|desk| {
            let course = label(&desk, "旧講座", false).await;
            desk.set(
                "depot_catalog.json",
                &json!({"labels": {"旧講座": false}, "items": []}).to_string(),
            );
            desk.set("depot_label_refused", "");
            let path = format!("/api/labels/{course}");
            sent(
                &desk,
                reqwest::Method::PATCH,
                &path,
                json!({"name": "講座"}),
            )
            .await;
        }),
        &[test!(
            "a depot that does not rename its label of the old name is told on the tab and under it",
            a_depot_that_does_not_rename_its_label_is_told
        )],
    ),
    (
        set_up!(|_desk| {}),
        &[test!(
            "without a depot or without ffmpeg the player says why nothing can be written, beside its button",
            without_a_depot_or_ffmpeg_the_reason_is_beside_the_button
        )],
    ),
    (
        set_up!(|desk| {
            for name in ["解説", "下書き", "保管", "資料", "練習"] {
                label(&desk, name, false).await;
            }
        }),
        &[test!(
            "tabs that were moved by hand stay where they were put",
            tabs_moved_by_hand_stay_where_they_were_put
        )],
    ),
    (
        set_up!(|desk| {
            let explained = label(&desk, "解説", false).await;
            for words in ["一本目の動画", "二本目の動画", "三本目の動画"] {
                made(&desk, &[("instruction", words), ("label", &explained)]).await;
            }
        }),
        &[test!(
            "from the player the videos are written to the depot; another tab closes it",
            what_the_export_says_is_in_sight_once_the_player_is_gone
        )],
    ),
    (
        set_up!(|desk| {
            label(&desk, "解説", false).await;
        }),
        &[test!(
            "the menu of a tab has no line and no room between its items",
            the_menu_of_a_tab_has_no_room_between_its_items
        )],
    ),
    (
        set_up!(|desk| {
            label(&desk, "解説", false).await;
            label(&desk, "本番", false).await;
        }),
        &[test!(
            "label tabs can be reordered via the tab menu and persist across reload",
            label_tabs_can_be_reordered_and_persist_across_reload
        )],
    ),
];
