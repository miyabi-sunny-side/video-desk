//! Stills: the form that orders them, and their cards.
use base64::Engine;
use serde_json::{Value, json};
use std::sync::Arc;

use super::{
    Group, IMAGE_B, IMAGE_Q, IMAGE_Q_FULL, LOOKS, LOOKS_AT_800, Page, Rig, box_of, cards_are,
    click, in_sight, made, nothing_spills, number, png, shows, unfold, until_is, within,
};

/// Chooses between a video and a still with the mouse: its name is what is pressed.
async fn pick_kind(page: &Page, name: &str) {
    click(
        page,
        "desk.text(arguments[0], desk.one('group', '作る物'))",
        json!([name]),
    )
    .await;
}

/// Puts a picture from a file into the first slot called `name`, through the window called
/// `title`: the file is handed to the page as the dialog of files would.
async fn picture_into(page: &Page, name: &str, title: &str) {
    click(
        page,
        "desk.all('button', undefined, desk.all('group', arguments[0])[0])[0]",
        json!([name]),
    )
    .await;
    click(
        page,
        "desk.one('button', 'ファイルから', desk.dialog(arguments[0]))",
        json!([title]),
    )
    .await;
    let data = base64::engine::general_purpose::STANDARD.encode(png(32, 18));
    page.js("desk.handFile(arguments[0], 'picture.png');", json!([data]))
        .await;
    page.until(
        "the window is gone",
        "return desk.dialog(arguments[0]) === null;",
        json!([title]),
    )
    .await;
}

/// Has the LLM write the prompt of the form, with the switch on.
async fn write_prompt(page: &Page) {
    click(page, "desk.text('prompt を直してから作る')", Value::Null).await;
    click(page, "desk.one('button', 'prompt を書かせる')", Value::Null).await;
}

/// Where the model and the main button of the form stand: in one row within the window
/// `width` wide, the model at the left.
async fn in_one_row(page: &Page, width: u32, at: &str) {
    let select = box_of(page, "desk.one('combobox', 'モデル')", Value::Null).await;
    let button = box_of(page, "desk.make()", Value::Null).await;
    assert!(select[0] >= 0.0, "{at}: the model {select:?}");
    assert!(
        select[0] + select[2] <= button[0],
        "{at}: {select:?} {button:?}"
    );
    assert!(
        button[0] + button[2] <= f64::from(width),
        "{at}: {button:?}"
    );
}

/// Waits until the newest card is made, or says that it failed with `said`.
async fn newest_is(page: &Page, said: Option<&str>) {
    match said {
        None => {
            page.until(
                "the newest card is made",
                "return desk.cards().at(-1)?.dataset.phase === 'done';",
                Value::Null,
            )
            .await;
        }
        Some(said) => {
            page.until(
                &format!("the newest card says {said}"),
                "return desk.one('status', undefined, desk.cards().at(-1))?.textContent.trim() === arguments[0];",
                json!([said]),
            )
            .await;
        }
    }
}

async fn a_frame_becomes_the_picture_a_still_changes(page: Arc<Page>, desk: Arc<Rig>) {
    // the rest is page.still.test.ts's (jsdom): here, that the words of the form come into
    // sight with the frame
    page.open(&desk.url("/")).await;
    cards_are(&page, 1, true).await;
    unfold(&page, 0).await;
    click(
        &page,
        "desk.one('button', 'コマを切り出す', desk.cards()[0])",
        Value::Null,
    )
    .await;
    pick_kind(&page, "静止画").await;
    click(
        &page,
        "desk.one('button', '元画像', desk.one('group', 'コマを切り出す', desk.cards()[0]))",
        Value::Null,
    )
    .await;
    in_sight(&page, "desk.stillWords()", Value::Null).await;
    page.shot("still-from-frame-dark", true).await;
}

/// A reply of the reader of a prompt: the light is kept where the words replace the background.
const LIGHT_KEPT: &str = r#"{"orders":[{"words":"","by":[1],"back":"","same":"yes","note":""},{"words":"","by":[3],"back":"","same":"yes","note":""}],"stays":[{"thing":"the light","fate":"gone with the background","note":"背景を替えるのに、光を残すと書いています。"}]}"#;

async fn where_the_prompt_of_a_still_differs_it_wraps(page: Arc<Page>, desk: Arc<Rig>) {
    // what it says, and what the card says, is page.prompt.test.ts's (jsdom): here, that it
    // wraps where the window is narrow, in either theme
    page.open(&desk.url("/")).await;
    pick_kind(&page, "静止画").await;
    page.js(
        "desk.fill(desk.stillWords(), '背景を浜辺にする');",
        Value::Null,
    )
    .await;
    picture_into(&page, "元画像", "元画像を選ぶ").await;
    desk.set("llm_check", &format!("{LIGHT_KEPT}\n{LIGHT_KEPT}\n"));
    write_prompt(&page).await;
    let differs = "desk.all('status').find((one) => one.textContent.includes('prompt が指示と食い違う所')) ?? null";
    shows(&page, differs, Value::Null).await;
    for theme in ["dark", "light"] {
        for width in [400, 320] {
            page.look(theme, width, 800).await;
            shows(&page, differs, Value::Null).await;
            until_is(
                &page,
                &format!("nothing spills sideways ({theme}, {width}px)"),
                "return desk.spill();",
                Value::Null,
                json!(0),
            )
            .await;
            page.shot(&format!("still-differs-{theme}-{width}"), true)
                .await;
        }
    }
}

/// The buttons in what `target` finds lie within the window `width` wide.
async fn buttons_within(page: &Page, target: &str, width: u32, at: &str) {
    let boxes = page
        .until(
            &format!("{target} is there"),
            &format!(
                "const found = {target}; return found && desk.all('button', undefined, found).map(desk.box);"
            ),
            Value::Null,
        )
        .await;
    for found in boxes.as_array().unwrap() {
        let found = [0, 1, 2, 3].map(|n| number(&found[n]));
        within(found, 0.0, f64::from(width), &format!("{at}: {target}"));
    }
}

async fn stills_fit(page: Arc<Page>, desk: Arc<Rig>) {
    let long = "窓辺に座っている猫の毛を真っ白にして、首に赤くて大きいリボンを結び、窓の外を夜の雨の街に変えて、鉢植えの隣に小さな木の札を立てる";
    page.open(&desk.url("/")).await;
    pick_kind(&page, "静止画").await;
    page.js("desk.fill(desk.stillWords(), arguments[0]);", json!([long]))
        .await;
    picture_into(&page, "元画像", "元画像を選ぶ").await;
    picture_into(&page, "設定画", "設定画を選ぶ").await;
    page.js(
        "desk.choose(desk.one('combobox', 'モデル'), arguments[0]);",
        json!([IMAGE_B]),
    )
    .await;
    // the model and the main button stand in one row, within the page
    for (theme, width) in LOOKS_AT_800 {
        let at = format!("{theme}, {width}px, the form");
        page.look(theme, width, 800).await;
        in_one_row(&page, width, &at).await;
        nothing_spills(&page, &at).await;
    }

    // a still made, a still that failed, and a video beside them
    page.look("light", 1280, 800).await;
    click(&page, "desk.make()", Value::Null).await;
    newest_is(&page, None).await;
    desk.set("comfy_error", "");
    page.js(
        "desk.fill(desk.stillWords(), '失敗する静止画');",
        Value::Null,
    )
    .await;
    click(&page, "desk.make()", Value::Null).await;
    newest_is(&page, Some("ComfyUI で静止画を作れませんでした")).await;
    desk.clear("comfy_error");
    pick_kind(&page, "動画").await;
    page.js("desk.fill(desk.words(), '一本目');", Value::Null)
        .await;
    click(&page, "desk.make()", Value::Null).await;
    newest_is(&page, None).await;
    for (theme, width) in LOOKS_AT_800 {
        page.look(theme, width, 800).await;
        nothing_spills(&page, &format!("{theme}, {width}px, made")).await;
    }

    // what a still is used as next, and the frame of a video that becomes one
    page.look("light", 1280, 800).await;
    unfold(&page, 0).await;
    unfold(&page, 2).await;
    click(
        &page,
        "desk.one('button', '次に使う', desk.cards()[0])",
        Value::Null,
    )
    .await;
    click(
        &page,
        "desk.one('button', 'コマを切り出す', desk.cards()[2])",
        Value::Null,
    )
    .await;
    for (theme, width) in LOOKS_AT_800 {
        let at = format!("{theme}, {width}px");
        page.look(theme, width, 800).await;
        for row in [
            "desk.one('group', 'この静止画を次に使う', desk.cards()[0])",
            "desk.one('group', 'コマを切り出す', desk.cards()[2])",
        ] {
            buttons_within(&page, row, width, &at).await;
        }
        nothing_spills(&page, &at).await;
        page.shot(&format!("stills-{theme}-{width}"), true).await;
    }

    // the prompt of a still, written into the form: one column, or two
    page.look("light", 1280, 800).await;
    pick_kind(&page, "静止画").await;
    write_prompt(&page).await;
    page.until(
        "the prompt of the still is written",
        "return desk.stillPrompt()?.value.startsWith('<Picture 1> shows');",
        Value::Null,
    )
    .await;
    for (theme, width) in LOOKS_AT_800 {
        let at = format!("{theme}, {width}px, the prompt");
        page.look(theme, width, 800).await;
        nothing_spills(&page, &at).await;
        page.shot(&format!("still-prompt-{theme}-{width}"), true)
            .await;
        let form = box_of(&page, "document.querySelector('form.order')", Value::Null).await;
        let list = box_of(&page, "document.querySelector('.shelf')", Value::Null).await;
        if width >= 800 {
            assert!(form[0] > list[0] + list[2] - 1.0, "{at}: {form:?} {list:?}");
        } else {
            assert!(
                form[1] + form[3] <= list[1] + 1.0,
                "{at}: {form:?} {list:?}"
            );
        }
    }
}

async fn stills_of_the_third_family_fit(page: Arc<Page>, desk: Arc<Rig>) {
    // what the card and the prompt say is page.still.test.ts's and page.prompt.test.ts's
    // (jsdom): here, that each stage fits in every look
    page.open(&desk.url("/")).await;
    pick_kind(&page, "静止画").await;
    page.js(
        "desk.fill(desk.stillWords(), '窓辺に座っている猫の毛を真っ白にして、首に赤くて大きいリボンを結ぶ');",
        Value::Null,
    )
    .await;
    picture_into(&page, "元画像", "元画像を選ぶ").await;
    picture_into(&page, "設定画", "設定画を選ぶ").await;
    page.js(
        "desk.choose(desk.one('combobox', 'モデル'), arguments[0]);",
        json!([IMAGE_Q_FULL]),
    )
    .await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        in_one_row(&page, width, &format!("{theme}, {width}px")).await;
    }

    // made, open with what it was made with: the longest such line, and the prompt with its tags
    page.look("light", 1280, 800).await;
    click(&page, "desk.make()", Value::Null).await;
    newest_is(&page, None).await;
    unfold(&page, 0).await;
    shows(
        &page,
        "desk.one('img', /^出来た静止画/, desk.cards()[0])",
        Value::Null,
    )
    .await;
    click(&page, "desk.text('詳しく', desk.cards()[0])", Value::Null).await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        nothing_spills(&page, &format!("{theme}, {width}px, made")).await;
    }

    // a still the pixel head could not make, with what ComfyUI said
    page.look("light", 1280, 800).await;
    desk.set("comfy_lacks", "QwenImage21Pixel");
    page.js(
        "desk.choose(desk.one('combobox', 'モデル'), arguments[0]);",
        json!([IMAGE_Q]),
    )
    .await;
    page.js(
        "desk.fill(desk.stillWords(), '窓辺に座っている猫の毛を真っ白にして、首に青くて小さいリボンを結ぶ');",
        Value::Null,
    )
    .await;
    click(&page, "desk.make()", Value::Null).await;
    newest_is(&page, Some("ComfyUI で静止画を作れませんでした")).await;
    unfold(&page, 1).await;
    click(&page, "desk.text('詳しく', desk.cards()[1])", Value::Null).await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        nothing_spills(&page, &format!("{theme}, {width}px, failed")).await;
        page.shot(&format!("stills-third-{theme}-{width}"), true)
            .await;
    }

    // the prompt of a still of the family, written into the form
    page.look("light", 1280, 800).await;
    write_prompt(&page).await;
    page.until(
        "the prompt of the still is written",
        "return desk.stillPrompt()?.value.startsWith('<image1> shows');",
        Value::Null,
    )
    .await;
    for (theme, width) in LOOKS {
        page.look(theme, width, 800).await;
        nothing_spills(&page, &format!("{theme}, {width}px, the prompt")).await;
        page.shot(&format!("still-third-prompt-{theme}-{width}"), true)
            .await;
    }
}

pub(super) const GROUPS: &[Group] = &[
    (
        set_up!(|desk| {
            made(&desk, &[("instruction", "一本目")]).await;
        }),
        &[
            test!(
                "a frame of a video becomes the picture a still changes",
                a_frame_becomes_the_picture_a_still_changes
            ),
            test!(
                "where the prompt of a still differs from the words, it is said under the prompt and on the card",
                where_the_prompt_of_a_still_differs_it_wraps
            ),
        ],
    ),
    (
        set_up!(|_desk| {}),
        &[test!("stills fit, in the form and in the list", stills_fit)],
    ),
    (
        set_up!(|_desk| {}),
        &[test!(
            "stills of the third family fit, in the form and in the list",
            stills_of_the_third_family_fit
        )],
    ),
];
