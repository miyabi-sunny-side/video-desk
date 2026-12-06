//! Stills on the storyboard: keyframes brought in, and the cut between two of them. Stills are
//! made in image-desk now.
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    Group, LOOKS, Page, Rig, box_of, click, fill, nothing_spills, number, png, press, shows, within,
};

/// Imports a keyframe directly via the API for Storyboard layout and bridging checks.
async fn import_kf(desk: &Rig, title: &str, width: u32, height: u32) -> String {
    let part = reqwest::multipart::Part::bytes(png(width, height))
        .file_name("kf.png")
        .mime_str("image/png")
        .unwrap();
    let form = reqwest::multipart::Form::new()
        .text("label", "default")
        .text("title", title.to_owned())
        .part("picture", part);
    let answer = desk
        .http
        .post(desk.url("/api/jobs/keyframe"))
        .multipart(form)
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 201, "import keyframe {title}");
    let body: Value = answer.json().await.unwrap();
    body["id"].as_str().unwrap().to_owned()
}

/// Director's Storyboard end-to-end: 2 imported keyframes -> 1-tap `KF 1 → KF 2 の本動画カットを撮る`
/// bridges them at 2step -> cut appears between KF 1 and KF 2 -> fits cleanly across dark/light
/// and desktop/mobile viewports without horizontal spill.
async fn storyboard_fits_and_bridges_keyframes(page: Arc<Page>, desk: Arc<Rig>) {
    page.look("dark", 1280, 800).await;
    page.open(&desk.url("/")).await;
    let sb = "desk.one('region', '絵コンテ')";
    shows(&page, sb, Value::Null).await;
    shows(
        &page,
        &format!("desk.one('button', 'KF 1 → KF 2 の本動画カットを撮る', {sb})"),
        Value::Null,
    )
    .await;
    // 1-tap bridge opens 本動画 with 開始画 + 終了画 + Storyboard banner + 2step default
    click(
        &page,
        &format!("desk.one('button', 'KF 1 → KF 2 の本動画カットを撮る', {sb})"),
        Value::Null,
    )
    .await;
    shows(
        &page,
        "desk.one('button', '開始画を替える', desk.slot('開始画'))",
        Value::Null,
    )
    .await;
    shows(
        &page,
        "desk.one('button', '終了画を替える', desk.slot('終了画'))",
        Value::Null,
    )
    .await;
    shows(
        &page,
        "desk.text('絵コンテ：KF 1 → KF 2 の本動画カット')",
        Value::Null,
    )
    .await;
    fill(&page, "desk.words()", "笑顔でこちらを向くカット").await;
    click(&page, "desk.make()", Value::Null).await;
    shows(
        &page,
        &format!("desk.text('カット 1→2', {sb})"),
        Value::Null,
    )
    .await;
    page.until(
        "the bridging cut is finished",
        "return document.querySelector('[data-cut] video') !== null;",
        Value::Null,
    )
    .await;

    // Inspect across dark/light desktop viewports
    for (theme, width) in LOOKS {
        let at = format!("storyboard {theme} {width}px");
        page.look(theme, width, 800).await;
        nothing_spills(&page, &at).await;
        page.shot(&format!("storyboard-{theme}-{width}"), true)
            .await;
    }

    // Open the cut in detail view on desktop and verify clean 1-row header + reroll bar
    page.look("dark", 1280, 800).await;
    click(
        &page,
        "document.querySelector('[data-cut] .cut-main')",
        Value::Null,
    )
    .await;
    shows(&page, "desk.detail()", Value::Null).await;
    shows(
        &page,
        "desk.one('button', '＋3', desk.detail())",
        Value::Null,
    )
    .await;
    nothing_spills(&page, "storyboard cut detail dark 1280px").await;
    page.shot("storyboard-detail-dark-1280", true).await;
    page.look("light", 1280, 800).await;
    nothing_spills(&page, "storyboard cut detail light 1280px").await;
    page.shot("storyboard-detail-light-1280", true).await;

    verify_wide_stage_and_row_menu(&page).await;
    verify_deep_url_reload(&page, &desk).await;
}

/// Verifies wide detail mode fills 100% of the viewport with zero document/stage scrollbars so `< >` controls stay fixed.
async fn assert_wide_fits_viewport(page: &Page, theme: &str, width: u32, height: u32) {
    page.look(theme, width, height).await;
    let media_pane = box_of(
        page,
        "desk.detail().querySelector('.media-pane')",
        Value::Null,
    )
    .await;
    let body_pane = box_of(page, "desk.detail().querySelector('.body')", Value::Null).await;
    assert!(
        body_pane[0] >= media_pane[0] + media_pane[2] - 1.0
            && (body_pane[1] - media_pane[1]).abs() <= 4.0,
        "wide detail splits into media left + takes sidebar right ({theme} {width}x{height}): media={media_pane:?}, body={body_pane:?}"
    );
    let fit = page
        .js(
            "const stage = document.querySelector('.desk > .stage'); \
             const head = desk.detail().querySelector('.detail-head').getBoundingClientRect(); \
             const media = desk.detail().querySelector('.media-pane').getBoundingClientRect(); \
             return { \
               docScroll: document.documentElement.scrollHeight, \
               winH: window.innerHeight, \
               stageScroll: stage.scrollHeight, \
               stageClient: stage.clientHeight, \
               headTop: head.top, \
               headBottom: head.bottom, \
               mediaBottom: media.bottom \
             };",
            Value::Null,
        )
        .await;
    let doc_scroll = number(&fit["docScroll"]);
    let win_h = number(&fit["winH"]);
    let stage_scroll = number(&fit["stageScroll"]);
    let stage_client = number(&fit["stageClient"]);
    assert!(
        doc_scroll <= win_h + 1.0,
        "wide mode must not produce a document scrollbar ({theme} {width}x{height}): {fit}"
    );
    assert!(
        stage_scroll <= stage_client + 1.0,
        "wide mode stage must not scroll outer detail header out of sight ({theme} {width}x{height}): {fit}"
    );
    assert!(
        number(&fit["headTop"]) >= 0.0 && number(&fit["headBottom"]) <= win_h,
        "detail header (< > controls) stays inside viewport ({theme} {width}x{height}): {fit}"
    );
    assert!(
        number(&fit["mediaBottom"]) <= win_h + 1.0,
        "video/media fits wholly inside viewport ({theme} {width}x{height}): {fit}"
    );
    nothing_spills(page, &format!("storyboard wide {theme} {width}x{height}")).await;
    if height == 800 {
        page.shot(&format!("storyboard-wide-{theme}-{width}"), true)
            .await;
    }
}

/// Verifies `<| / |>` wide stage mode (left column collapse & expand) and right-click row menu on `作業場`.
async fn verify_wide_stage_and_row_menu(page: &Page) {
    page.look("dark", 1280, 800).await;
    let stage_before = box_of(
        page,
        "document.querySelector('.desk > .stage')",
        Value::Null,
    )
    .await;
    click(page, "desk.one('button', '左カラムをたたむ')", Value::Null).await;
    shows(page, "desk.one('button', '左カラムを開く')", Value::Null).await;
    let stage_wide = box_of(
        page,
        "document.querySelector('.desk > .stage')",
        Value::Null,
    )
    .await;
    assert!(
        stage_wide[2] > stage_before[2] + 300.0 && stage_wide[2] >= 1200.0,
        "wide stage should expand across the viewport: before={stage_before:?}, wide={stage_wide:?}"
    );
    // In wide mode, media stays on the left and the selection body (reroll + actions + takes) sits beside it on the right,
    // fitting 100% inside the viewport with zero document scrollbar or outer stage scrollbar so < > controls never escape.
    for (theme, width, height) in [
        ("dark", 1280, 800),
        ("dark", 1280, 680),
        ("light", 1280, 800),
    ] {
        assert_wide_fits_viewport(page, theme, width, height).await;
    }

    page.look("dark", 1280, 800).await;
    click(page, "desk.one('button', '左カラムを開く')", Value::Null).await;
    shows(page, "desk.one('button', '左カラムをたたむ')", Value::Null).await;
    let stage_restored = box_of(
        page,
        "document.querySelector('.desk > .stage')",
        Value::Null,
    )
    .await;
    assert!(
        (stage_restored[2] - stage_before[2]).abs() <= 2.0,
        "reopening left column restores original stage width: before={stage_before:?}, restored={stage_restored:?}"
    );

    click(page, "desk.one('button', /^作業場/)", Value::Null).await;
    shows(page, "desk.cards()[0]", Value::Null).await;
    press(
        page,
        "desk.cards()[0].querySelector(':scope > .toggle')",
        Value::Null,
        "right",
    )
    .await;
    let row_menu = "desk.one('menu', '仕事の操作')";
    shows(page, row_menu, Value::Null).await;
    shows(
        page,
        &format!("desk.one('menuitem', 'プロンプトと設定画をコピー', {row_menu})"),
        Value::Null,
    )
    .await;
    shows(
        page,
        &format!("desk.one('menuitem', '削除', {row_menu})"),
        Value::Null,
    )
    .await;
    let menu_box = box_of(page, row_menu, Value::Null).await;
    within(menu_box, 0.0, 1280.0, "row context menu dark 1280px");
    page.shot("row-menu-dark-1280", false).await;
    page.key("Escape").await;
    page.until(
        "row context menu closed",
        "return document.querySelector('[role=\"menu\"][aria-label=\"仕事の操作\"]') === null;",
        Value::Null,
    )
    .await;
}

/// Verifies deep URL reload in real Chromium restores the open job detail and view query from URL alone.
async fn verify_deep_url_reload(page: &Page, desk: &Rig) {
    let current = page
        .js(
            "return { path: window.location.pathname + window.location.search, job: desk.detail().dataset.job };",
            Value::Null,
        )
        .await;
    let path = current["path"].as_str().unwrap();
    let job_id = current["job"].as_str().unwrap();
    assert!(
        path.starts_with(&format!("/labels/default/jobs/{job_id}")),
        "URL tracks open job detail: {path}"
    );
    assert!(
        path.contains("view=all"),
        "URL tracks active shelf view: {path}"
    );
    page.open(&desk.url(path)).await;
    page.until(
        "reloading deep URL reopens the same job detail",
        "return desk.detail()?.dataset.job === arguments[0];",
        json!([job_id]),
    )
    .await;
}

pub(super) const GROUPS: &[Group] = &[(
    set_up!(|desk| {
        import_kf(&desk, "0秒 立ち姿", 64, 36).await;
        import_kf(&desk, "5秒 振り向き", 64, 36).await;
    }),
    &[test!(
        "the Director Storyboard bridges two keyframes in 1 tap and fits every viewport",
        storyboard_fits_and_bridges_keyframes
    )],
)];
