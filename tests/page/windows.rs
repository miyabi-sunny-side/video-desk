//! The windows that open over the page: in front of everything, and fitting the window.
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    Group, LOOKS_AT_800, Page, Rig, add_take, box_of, cards_are, choose, click, fill, in_sight,
    label, made, nothing_spills, png, press, shows, to_workbench, unfold, within,
};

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

/// Whether any video in the page lies behind the open dialog `target` (or if none is tall
/// enough, we still verify every interactive control inside the dialog is unoccluded).
async fn every_other_window_opens_in_front_of_the_videos(page: Arc<Page>, desk: Arc<Rig>) {
    // that each is in the top layer, in front of the videos and the header, closes on Escape
    // and gives the focus back is page.windows.test.ts's (jsdom); here, that nothing lies over
    // its parts while a video is open in the detail stage
    page.look("light", 1280, 800).await;
    page.open(&desk.url("/")).await;
    cards_are(&page, 4, true).await;
    unfold(&page, 1).await;
    for name in [
        "開始画を選ぶ",
        "ラベルを足す",
        "ラベルを移す",
        "動画を消す",
        "テイク 2 を本採用",
        "テーマ設定",
        "キーボード操作",
    ] {
        match name {
            "開始画を選ぶ" => {
                to_workbench(&page).await;
                click(
                    &page,
                    "desk.one('button', undefined, desk.slot('開始画'))",
                    Value::Null,
                )
                .await;
            }
            "ラベルを足す" => {
                unfold(&page, 1).await;
                click(&page, "desk.one('button', 'ラベルを足す')", Value::Null).await;
            }
            "ラベルを移す" => {
                unfold(&page, 1).await;
                click(
                    &page,
                    "desk.one('button', 'この仕事のメニュー', desk.detail())",
                    Value::Null,
                )
                .await;
                click(
                    &page,
                    "desk.one('menuitem', 'ラベルを移す', desk.menu())",
                    Value::Null,
                )
                .await;
            }
            "動画を消す" => {
                unfold(&page, 1).await;
                click(
                    &page,
                    "desk.one('button', 'この仕事のメニュー', desk.detail())",
                    Value::Null,
                )
                .await;
                click(
                    &page,
                    "desk.one('menuitem', 'この仕事を丸ごと消す', desk.menu())",
                    Value::Null,
                )
                .await;
            }
            "テイク 2 を本採用" => {
                unfold(&page, 1).await;
                press(&page, "desk.pick(desk.detail(), 2)", Value::Null, "right").await;
                click(
                    &page,
                    "desk.one('menuitem', /^本採用/, desk.takeMenu())",
                    Value::Null,
                )
                .await;
            }
            "キーボード操作" => {
                unfold(&page, 1).await;
                click(&page, "desk.one('button', 'メニュー')", Value::Null).await;
                click(&page, "desk.one('button', 'キーボード操作')", Value::Null).await;
            }
            _ => {
                unfold(&page, 1).await;
                click(&page, "desk.one('button', 'メニュー')", Value::Null).await;
                click(&page, "desk.one('button', 'テーマ設定')", Value::Null).await;
            }
        }
        let dialog = format!("desk.dialog('{name}')");
        shows(&page, &dialog, Value::Null).await;
        page.mouse("moved", 4.0, 796.0, "none").await;
        page.wheel(4.0, 796.0, 120.0).await;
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

/// Pressing `?` opens the keybindings modal in both themes without overflow, `?` toggles it
/// closed, and `Delete` deletes the selected take (or 1-take job) right away without a dialog.
async fn keyboard_shortcuts_open_help_and_delete_selected(page: Arc<Page>, desk: Arc<Rig>) {
    page.look("dark", 1280, 800).await;
    page.open(&desk.url("/")).await;
    cards_are(&page, 4, true).await;
    unfold(&page, 1).await;
    click(&page, "desk.pick(desk.detail(), 2)", Value::Null).await;
    page.until(
        "take 2 is selected",
        "return desk.pill(desk.detail(), 2)?.checked === true;",
        Value::Null,
    )
    .await;

    let help = "desk.dialog('キーボード操作')";
    page.key("?").await;
    shows(&page, help, Value::Null).await;
    assert_eq!(
        page.js(UNDER, json!([help])).await,
        json!([]),
        "shortcuts modal must sit in front of everything"
    );
    for (theme, width) in LOOKS_AT_800 {
        let at = format!("{theme}, {width}px, shortcuts");
        page.look(theme, width, 800).await;
        nothing_spills(&page, &at).await;
        in_sight(&page, help, Value::Null).await;
        if width == 1280 {
            page.shot(&format!("shortcuts-{theme}"), false).await;
        }
    }
    page.look("dark", 1280, 800).await;
    page.key("?").await;
    page.until(
        "shortcuts modal closed by ?",
        &format!("return {help} === null;"),
        Value::Null,
    )
    .await;

    // Delete on take 2 removes take 2 immediately (no confirmation modal) and leaves take 1
    page.key("Delete").await;
    page.until(
        "take 2 removed by Delete",
        "return desk.all('radio', undefined, desk.detail()).length === 1;",
        Value::Null,
    )
    .await;
    assert_eq!(
        page.js(
            "return document.querySelector('[role=\"dialog\"]') === null;",
            Value::Null
        )
        .await,
        json!(true),
        "Delete on a take must not open a confirmation dialog"
    );

    // Delete on a 1-take video discards it immediately without confirmation
    unfold(&page, 2).await;
    page.key("Delete").await;
    cards_are(&page, 3, true).await;
    assert_eq!(
        page.js(
            "return document.querySelector('[role=\"dialog\"]') === null;",
            Value::Null
        )
        .await,
        json!(true),
        "Delete on a 1-take non-milestone video must not open a confirmation dialog"
    );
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
    choose(&page, &which, "りんご").await;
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
    fill(&page, "desk.words()", "執務室の猫").await;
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
        for width in [1280, 800] {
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

async fn pick_cut_upscale_preset(page: &Page, preset: &str) {
    click(page, "desk.one('button', 'メニュー')", Value::Null).await;
    click(page, "desk.one('button', '清書設定')", Value::Null).await;
    let settings = "desk.dialog('清書設定')";
    shows(page, settings, Value::Null).await;
    for theme in ["dark", "light"] {
        let at = format!("refine-settings {theme}");
        page.look(theme, 1280, 800).await;
        nothing_spills(page, &at).await;
        assert_eq!(
            page.js(UNDER, json!([settings])).await,
            json!([]),
            "{at}: unoccluded"
        );
        page.shot(&format!("refine-settings-{theme}"), false).await;
    }
    page.js(
        &format!(
            "const sel = {settings}.querySelector('select[aria-label=\"本動画カット（2 倍化）\"]'); \
             sel.value = arguments[0]; sel.dispatchEvent(new Event('change', {{ bubbles: true }}));"
        ),
        json!([preset]),
    )
    .await;
    page.key("Escape").await;
    page.until(
        "refine settings modal closed",
        &format!("return {settings} === null;"),
        Value::Null,
    )
    .await;
}

async fn rough_04mp_uses_rough_1mp_finish_not_cut_modal(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    cards_are(&page, 2, true).await;
    unfold(&page, 1).await;

    // 0.4MP 2step rough video MUST show 清書して 1MP 化 (never cut 清書 modal or 2 倍化!)
    for theme in ["dark", "light"] {
        let at = format!("rough-04mp-detail {theme}");
        page.look(theme, 1280, 800).await;
        nothing_spills(&page, &at).await;
        page.shot(&format!("rough-04mp-detail-{theme}"), false)
            .await;
    }
    assert_eq!(
        page.js(
            "return [desk.all('button', '清書して 1MP 化', desk.detail()).length, \
               desk.all('button', '清書', desk.detail()).length, \
               desk.all('button', '2 倍化', desk.detail()).length];",
            Value::Null
        )
        .await,
        json!([1, 0, 0]),
        "0.4MP rough video offers 清書して 1MP 化 only"
    );
    assert_eq!(
        page.js(
            "const buttons = [...desk.detail().querySelectorAll('.next-bar button')].map((b) => b.textContent.trim()); \
             const reshoot = buttons.indexOf('撮り直し'); \
             const refine = buttons.indexOf('清書して 1MP 化'); \
             return reshoot > 0 && refine === reshoot + 1;",
            Value::Null
        )
        .await,
        json!(true),
        "撮り直し sits immediately before 清書して 1MP 化"
    );
    click(
        &page,
        "desk.one('button', '清書して 1MP 化', desk.detail())",
        Value::Null,
    )
    .await;
    page.until(
        "rough 1MP take finishes with 1MP badge",
        "const pills = desk.all('radio', /^テイク 2・出来た/, desk.detail()); \
         return pills.length === 1 && pills[0].closest('label')?.textContent?.includes('1MP') === true;",
        Value::Null,
    )
    .await;
    // Clicking 撮り直し loads the job back into the creation workbench ready to rewrite prompt
    click(
        &page,
        "desk.one('button', '撮り直し', desk.detail())",
        Value::Null,
    )
    .await;
    page.until(
        "撮り直し opens creation workbench with the original instruction",
        "return desk.detail() === null && desk.words()?.value === '高解像度ラフ動画';",
        Value::Null,
    )
    .await;
}

async fn refine_modal_chains_8step_and_2x_upscale(page: Arc<Page>, desk: Arc<Rig>) {
    page.open(&desk.url("/")).await;
    cards_are(&page, 2, true).await;
    unfold(&page, 0).await;

    // Open top-right menu -> 清書設定, check layout in both themes, and pick SPAN 2x for cuts
    pick_cut_upscale_preset(&page, "SPAN 2x").await;

    // Draft 0.4MP 2step cut shows single 清書 button (no separate 2 倍化 button)
    assert_eq!(
        page.js(
            "return desk.all('button', '2 倍化', desk.detail()).length;",
            Value::Null
        )
        .await,
        json!(0),
        "draft cut hides separate 2 倍化 button"
    );

    click(
        &page,
        "desk.one('button', '清書', desk.detail())",
        Value::Null,
    )
    .await;
    let modal = "desk.dialog('清書')";
    shows(&page, modal, Value::Null).await;
    assert_eq!(
        page.js(
            &format!("return {modal}.textContent.includes('SPAN 2x');"),
            Value::Null
        )
        .await,
        json!(true),
        "active cut preset shown inside 清書 modal"
    );

    // Both checkboxes start checked, every control is unoccluded and fits in both themes
    for theme in ["dark", "light"] {
        let at = format!("refine-modal {theme}");
        page.look(theme, 1280, 800).await;
        nothing_spills(&page, &at).await;
        assert_eq!(
            page.js(UNDER, json!([modal])).await,
            json!([]),
            "{at}: unoccluded"
        );
        let frame = box_of(&page, modal, Value::Null).await;
        let run = box_of(
            &page,
            &format!("desk.one('button', '実行', {modal})"),
            Value::Null,
        )
        .await;
        within(run, frame[0], frame[0] + frame[2], &format!("{at}: 実行"));
        page.shot(&format!("refine-modal-{theme}"), false).await;
    }

    let checked = page
        .js(
            &format!(
                "return [...{modal}.querySelectorAll('input[type=checkbox]')].map((el) => el.checked);"
            ),
            Value::Null,
        )
        .await;
    assert_eq!(
        checked,
        json!([true, true]),
        "both 8step and 2x checkboxes are pre-checked"
    );

    // Submitting queues a chained two-stage take (take 2) that finishes with the 2倍 badge
    click(
        &page,
        &format!("desk.one('button', '実行', {modal})"),
        Value::Null,
    )
    .await;
    page.until(
        "refine modal closed",
        &format!("return {modal} === null;"),
        Value::Null,
    )
    .await;
    page.until(
        "chained take 2 finishes with 2倍 badge",
        "const pills = desk.all('radio', /^テイク 2・出来た/, desk.detail()); \
         return pills.length === 1 && pills[0].closest('label')?.textContent?.includes('2倍') === true;",
        Value::Null,
    )
    .await;
}

pub(super) const GROUPS: &[Group] = &[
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
                "every other window opens in front of the videos, and closes on Escape",
                every_other_window_opens_in_front_of_the_videos
            ),
            test!(
                "the window of a reference picture opens on the pictures of the open label, in three tabs",
                the_window_of_a_reference_picture_opens_in_three_tabs
            ),
            test!(
                "keyboard shortcuts open the help modal and delete the selected video or take",
                keyboard_shortcuts_open_help_and_delete_selected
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
    (
        set_up!(|desk| {
            made(
                &desk,
                &[
                    ("instruction", "清書モーダルの下書き"),
                    ("cut", "true"),
                    ("steps", "2"),
                ],
            )
            .await;
            made(
                &desk,
                &[("instruction", "高解像度ラフ動画"), ("steps", "2")],
            )
            .await;
        }),
        &[
            test!(
                "the refine modal opens with 8step and 2x pre-checked and queues a chained take",
                refine_modal_chains_8step_and_2x_upscale
            ),
            test!(
                "a 0.4MP rough video uses 清書して 1MP 化 instead of the cut refine modal",
                rough_04mp_uses_rough_1mp_finish_not_cut_modal
            ),
        ],
    ),
];
