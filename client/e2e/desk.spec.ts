import { execFileSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";

import type { FileChooser, Locator, Page } from "@playwright/test";

import { ROOT } from "../playwright.config";
import { expect, test as base } from "./fixtures";
import { onScene, reopen, rewind, stop } from "./rig";

// The desk of the worker: started once, before the first of its tests of this file. (A
// beforeAll hook would start it for every test: each test of the file runs on its own.)
const test = base.extend<object, { desk: void }>({
  desk: [
    async ({}, use) => {
      await reopen(null);
      await use();
      await stop();
    },
    { scope: "worker", auto: true },
  ],
});

/** Measures a helper: the time it takes is counted apart from what the test looks at. */
const prep =
  <A extends unknown[], R>(name: string, fn: (...a: A) => Promise<R>) =>
  (...a: A): Promise<R> =>
    test.step(`prep:${name}`, () => fn(...a));

const FLAGS = [
  "hold",
  "comfy_stop_hold",
  "comfy_slow",
  "llm_down",
  "llm_hold",
  "llm_loses",
  "llm_deaf",
  "llm_check",
  "comfy_error",
  "gpu_busy",
  "owner",
  "depot_hold",
  "depot_full",
  "depot_label_refused",
  "depot_ask_hold",
  "depot_labels_hold",
  "sample",
  "sample_still",
  "comfy_lacks",
];
// A 32x18 PNG.
const PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAACAAAAASCAIAAAC1qksFAAAAIUlEQVR4nGPUqDjBQEvARFPTRy0YtWDUglELRi0YtQAKABYMAYyh/y6gAAAAAElFTkSuQmCC",
  "base64",
);
// An 18x32 PNG: told apart from the other by its shape.
const TALL_PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAABIAAAAgCAIAAACQHr+mAAAAHklEQVR42mM4UaFBBmIY1TaqbVTbqLZRbaPaBrM2AHIeKi7HUim1AAAAAElFTkSuQmCC",
  "base64",
);

const words = (page: Page) =>
  page.getByRole("textbox", { name: "どんな動画にするか" });
/** The switch under the words: on, the video is made with the prompt of the form as it is. */
const editing = (page: Page) =>
  page.getByRole("switch", { name: "prompt を直してから作る" });
/** Switches it with the mouse: its label is what is pressed. */
const switchEditing = (page: Page) =>
  page.getByText("prompt を直してから作る").click();
/** Where the prompt is written and changed. */
const prompt = (page: Page) =>
  page.getByRole("textbox", { name: "動画の prompt" });
/** What has the LLM write the prompt. */
const write = (page: Page) =>
  page.getByRole("button", { name: "prompt を書かせる" });
/** What opens the window that translates a passage of the prompt anew. */
const again = (page: Page) =>
  page.getByRole("button", { name: "訳し直す", exact: true });
/** That window, and what it holds. */
const retranslate = (page: Page) =>
  page.getByRole("dialog", { name: "訳し直す" });
const japanese = (page: Page) =>
  retranslate(page).getByRole("textbox", { name: "日本語の訳" });
const toEnglish = (page: Page) =>
  retranslate(page).getByRole("button", { name: "英語にする" });
const replace = (page: Page) =>
  retranslate(page).getByRole("button", { name: "置き換える" });

/** The prompts ComfyUI was asked to make videos from, in the order it was asked. */
function made(): string[] {
  return calls("comfyui", "/prompt").map((call) => {
    const body = call.body as {
      prompt: Record<string, { inputs: { prompt: string } }>;
    };
    return body.prompt["133"].inputs.prompt;
  });
}

/** What the LLM was asked: every request, with the texts it was given. */
function asked(): { texts: string[]; to?: string; asked?: string }[] {
  return calls("llm", "/v1/chat/completions").map(
    (call) => call.body as { texts: string[]; to?: string; asked?: string },
  );
}

/** The requests that had the LLM write a prompt: neither a translation nor a reading of a prompt it wrote. */
function writings(): { texts: string[] }[] {
  return asked().filter((one) => !one.to && one.asked !== "prompt_check");
}

/** What is selected in the prompt, or where its caret is. */
async function selected(page: Page): Promise<string | number> {
  return prompt(page).evaluate((box: HTMLTextAreaElement) =>
    box.selectionStart === box.selectionEnd
      ? box.selectionStart
      : box.value.slice(box.selectionStart, box.selectionEnd),
  );
}

/** Selects `part` of the prompt as a mouse would: pressed at its beginning and let go at its end. */
async function select(page: Page, part: string) {
  await prompt(page).evaluate((box: HTMLTextAreaElement, part) => {
    const at = box.value.indexOf(part);
    box.focus();
    box.setSelectionRange(at, at + part.length);
  }, part);
  // the page learns of it as it does of a selection made by hand
  await page.keyboard.up("Shift");
}

/** Puts the caret of the prompt on line `n` (from 0) with the keyboard, `along` letters in. */
async function caretOn(page: Page, n: number, along = 0) {
  await prompt(page).focus();
  await page.keyboard.press("Control+Home");
  for (let line = 0; line < n; line += 1) {
    await page.keyboard.press("ArrowDown");
  }
  for (let letter = 0; letter < along; letter += 1) {
    await page.keyboard.press("ArrowRight");
  }
}
const make = (page: Page) =>
  page.getByRole("button", { name: "作る", exact: true });
const cards = (page: Page) =>
  page.getByRole("list", { name: "作った動画" }).getByRole("listitem");
const slot = (page: Page, name: string, options: { exact?: boolean } = {}) =>
  page.getByRole("group", { name, ...options });
/** A tab of the window a reference picture is chosen in: 同ラベル, 別ラベル or depot. */
const stockTab = (picker: Locator, name: string) =>
  picker.getByRole("tab", { name, exact: true });
/** A tab by its whole name: an R18 label's ends in "R18". */
const tab = (page: Page, name: string) =>
  page.getByRole("tab", { name, exact: true });
const menu = (page: Page) => page.getByRole("menu");
/** The item of a tab's menu that plays the label's videos one after the other. */
const previewItem = (page: Page) =>
  menu(page).getByRole("menuitem", { name: /^動画をつなぐ/ });
/** Where the videos of the open tab are played one after the other. */
const player = (page: Page) =>
  page.getByRole("group", { name: "つないだ動画の再生" });
/** What closes the player. */
const closer = (page: Page) =>
  player(page).getByRole("button", { name: "閉じる" });
/** What writes the videos of the player to the depot. */
const exportButton = (page: Page) =>
  player(page).getByRole("button", { name: "depot に書き出す" });
/** Where the whole stands, and what moves it. */
const position = (page: Page) =>
  player(page).getByRole("slider", { name: "再生位置" });
/** The mark on the `n`th card (from 0) that plays from its video on; it tells the video that is on the stage. */
const fromMark = (page: Page, n: number) =>
  cards(page).nth(n).getByRole("button", { name: "この動画から再生する" });
/** What the page says about the export of the open tab's label. */
const exportRow = (page: Page) =>
  page.getByRole("group", { name: "depot への書き出し" });

interface Listed {
  jobs: { id: string; phase: string; instruction: string }[];
}

interface Labels {
  labels: { id: string; name: string; r18: boolean; jobs: number }[];
}

/** The select of the form that names the video model. */
const model = (page: Page) => page.getByRole("combobox", { name: "モデル" });
/** The second of the two models the desk under test offers: its name is a long one. */
const MODEL_B = "本体 B（丁寧に作る・名前の長いもの）";

/** The files of the video models ComfyUI was asked to make videos with, in the order it was asked. */
function unets(): string[] {
  return calls("comfyui", "/prompt").map((call) => {
    const body = call.body as {
      prompt: Record<string, { inputs: { unet_name: string } }>;
    };
    return body.prompt["136"].inputs.unet_name;
  });
}

/** The grip of the `n`th card (from 0): what its job is taken by to be put at another place. */
const grip = (page: Page, n: number) =>
  cards(page)
    .nth(n)
    .getByRole("button", { name: /順番を入れ替える$/ });
/** The line that shows where a dragged card would go. */
const mark = (page: Page) => page.locator(".mark");

/** The row of a card: pressed anywhere but on its grip and its marks, it opens the card or folds it. */
const opener = (card: Locator) => card.locator(":scope > .toggle");
/** The mark of what a card's job makes, a video or a still: its folded row shows it. */
const kindMark = (card: Locator) => card.locator(":scope > .kind svg");
/** Opens a card with its row, unless it is open: every card begins folded. */
async function unfold(card: Locator) {
  if ((await opener(card).getAttribute("aria-expanded")) !== "true") {
    await opener(card).click();
  }
  await expect(opener(card)).toHaveAttribute("aria-expanded", "true");
}

/** The button of a card's row of choices that sends a picture of the job to the place of the form called `name`. */
const sendTo = (choices: Locator, name: string) =>
  choices.getByRole("button", { name, exact: true });
/** What the buttons of a card's row of choices say, in their order: where the picture can be sent. */
const sentTo = (choices: Locator) =>
  choices.locator(".ends").getByRole("button");

/** What the cards say, in their order: the words each was ordered with. */
async function listed(page: Page): Promise<string[]> {
  return cards(page).locator(".words").allTextContents();
}

/** The words of the jobs under a label, in the order the server keeps. */
async function kept(page: Page, label = "default"): Promise<string[]> {
  const list = await page.request.get(`/api/jobs?label=${label}`);
  return ((await list.json()) as Listed).jobs.map((job) => job.instruction);
}

/**
 * Takes the `n`th card by its grip and holds it, the mouse still down, with the top of the
 * grip at height `y` of the window. The grip is taken `within` it: so far below its top,
 * or, with a negative number, above its bottom. From here the rows are short.
 */
async function take(page: Page, n: number, y = 400, within = 12) {
  const taken = grip(page, n);
  await taken.evaluate((button, at) => {
    window.scrollBy(0, button.getBoundingClientRect().top - at);
  }, y);
  const box = (await taken.boundingBox())!;
  const at = {
    x: box.x + box.width / 2,
    y: box.y + (within < 0 ? box.height + within : within),
  };
  await page.mouse.move(at.x, at.y);
  await page.mouse.down();
  await page.mouse.move(at.x, at.y + 8, { steps: 2 });
  await expect(cards(page).nth(n)).toHaveClass(/held/);
}

/** Moves the mouse, a card in hand, over the `n`th card: above its middle, or below it. */
async function over(page: Page, n: number, half: "upper" | "lower") {
  const box = (await cards(page).nth(n).boundingBox())!;
  const y = box.y + box.height * (half === "upper" ? 0.25 : 0.75);
  await page.mouse.move(box.x + 18, y, { steps: 4 });
}

/** Adds a label through the window the "+" opens. */
const addLabel = prep(
  "addLabel",
  async (page: Page, name: string, kind: string = "普通") => {
    await page.getByRole("button", { name: "ラベルを足す" }).click();
    const dialog = page.getByRole("dialog", { name: "ラベルを足す" });
    await dialog.getByRole("textbox", { name: "ラベルの名前" }).fill(name);
    await dialog.getByRole("combobox", { name: "種類" }).selectOption(kind);
    await dialog.getByRole("button", { name: "足す" }).click();
    await expect(dialog).toBeHidden();
  },
);

/** Orders a video under the open tab and waits until it is made: its card holds it, folded. */
const order = prep("order", async (page: Page, text: string) => {
  await words(page).fill(text);
  await make(page).click();
  await expect(cards(page).last()).toContainText(text);
  await expect(cards(page).last()).toHaveAttribute("data-phase", "done");
  await expect(cards(page).last().locator("video")).toHaveCount(1);
});

function set(flag: string, content = "") {
  writeFileSync(join(ROOT, flag), content);
}

function clear(flag: string) {
  rmSync(join(ROOT, flag), { force: true });
}

/** Every request the stand-in for `service` got at `path`. */
function calls(service: string, path: string): { body: unknown }[] {
  const file = join(ROOT, "calls");
  if (!existsSync(file)) {
    return [];
  }
  return readFileSync(file, "utf8")
    .split("\n")
    .filter((line) => line !== "")
    .map(
      (line) =>
        JSON.parse(line) as { service: string; path: string; body: unknown },
    )
    .filter((call) => call.service === service && call.path === path);
}

/** What the stand-in for the depot was asked to change, in order: each path, with its query. */
function depotPuts(): string[] {
  const file = join(ROOT, "calls");
  if (!existsSync(file)) {
    return [];
  }
  return readFileSync(file, "utf8")
    .split("\n")
    .filter((line) => line !== "")
    .map(
      (line) =>
        JSON.parse(line) as { service: string; method: string; path: string },
    )
    .filter((call) => call.service === "depot" && call.method === "PUT")
    .map((call) => decodeURIComponent(call.path));
}

/** Saves a picture for a person to look at when SHOTS names a directory: the whole page, or the `window` alone, as it is for what opens over the page. */
async function shot(page: Page, name: string, window = false) {
  if (process.env.SHOTS) {
    await page.screenshot({
      path: join(process.env.SHOTS, `${name}.png`),
      fullPage: !window,
    });
  }
}

async function overflow(page: Page): Promise<number> {
  return page.evaluate(
    () => document.documentElement.scrollWidth - window.innerWidth,
  );
}

/** Closes the window `dialog` without doing what it is for: by Escape, by its cross, by a press on the scrim beside it, or by its button やめる. */
async function closeBy(
  page: Page,
  dialog: Locator,
  how: "Escape" | "×" | "scrim" | "やめる",
) {
  if (how === "Escape") {
    await page.keyboard.press("Escape");
  } else if (how === "×") {
    await dialog.getByRole("button", { name: "閉じる" }).click();
  } else if (how === "scrim") {
    await page.mouse.click(4, page.viewportSize()!.height - 4);
  } else {
    await dialog.getByRole("button", { name: "やめる" }).click();
  }
  await expect(dialog).toHaveCount(0);
}

/**
 * Hands pictures (PNG files: so many of the wide one, or these) to `target` as the browser
 * does: pasted onto it, as when it has the focus, or dropped onto it with the mouse; with
 * `words` beside them, as a picture copied from a page has. Tells whether the page took
 * them: whether it kept the browser from doing with them what it would.
 */
async function handFiles(
  target: Locator,
  how: "paste" | "drop",
  pictures: number | Buffer[] = 1,
  words?: string,
): Promise<boolean> {
  const pngs =
    typeof pictures === "number"
      ? Array.from({ length: pictures }, () => PNG)
      : pictures;
  return target.evaluate(
    (one, [how, pngs, words]) => {
      const data = new DataTransfer();
      pngs.forEach((png, n) => {
        const bytes = Uint8Array.from(atob(png), (letter) =>
          letter.charCodeAt(0),
        );
        data.items.add(
          new File([bytes], `handed-${n}.png`, { type: "image/png" }),
        );
      });
      if (words !== undefined) {
        data.setData("text/plain", words);
      }
      const init = { bubbles: true, cancelable: true };
      return !one.dispatchEvent(
        how === "paste"
          ? new ClipboardEvent("paste", { ...init, clipboardData: data })
          : new DragEvent("drop", { ...init, dataTransfer: data }),
      );
    },
    [how, pngs.map((png) => png.toString("base64")), words] as const,
  );
}

/** Presses `key` (Tab, or Shift+Tab) until `target` has the focus. */
async function pressUntil(page: Page, target: Locator, key = "Tab") {
  for (let n = 0; n < 30; n += 1) {
    if (await target.evaluate((one) => one === document.activeElement)) {
      return;
    }
    await page.keyboard.press(key);
  }
  await expect(target).toBeFocused();
}

/** A scene of the videos ordered with these words, made, under the open tab. */
const ordered =
  (...texts: string[]) =>
  async (page: Page) => {
    for (const text of texts) {
      await order(page, text);
    }
  };
/** The scene of an empty desk: what a test that changes the desk in every step goes back to. */
const nothing = async () => {};

/** Lays out the stand-ins' files as every test begins with them: no flag and no call, and a depot of two pictures that knows of nothing else. */
function fresh() {
  FLAGS.forEach(clear);
  clear("calls");
  // the depot begins anew: what earlier tests sent to it, and its labels, are forgotten
  clear("depot_catalog.json");
  mkdirSync(join(ROOT, "depot/threejs"), { recursive: true });
  writeFileSync(join(ROOT, "depot/threejs/office.png"), PNG);
  writeFileSync(join(ROOT, "depot/threejs/other.png"), PNG);
  writeFileSync(
    join(ROOT, "depot.json"),
    JSON.stringify({
      items: [
        {
          kind: "image",
          source: "threejs",
          path: "office.png",
          modified_ms: 2,
          trashed_ms: null,
          title: "執務室",
          labels: ["moca"],
          width: 2,
          height: 1,
        },
        {
          kind: "image",
          source: "threejs",
          path: "other.png",
          modified_ms: 1,
          trashed_ms: null,
          title: null,
          labels: [],
          width: 2,
          height: 1,
        },
      ],
    }),
  );
}

// A test whose title ends in @scene begins on a copy of a scene (onScene) instead.
test.beforeEach(async ({ request }, testInfo) => {
  if (testInfo.tags.includes("@scene")) {
    return;
  }
  fresh();
  // every label is emptied by its name: the list that names none leaves the R18 ones out
  const { labels } = (await (
    await request.get("/api/labels")
  ).json()) as Labels;
  const all = async () => {
    const jobs: Listed["jobs"] = [];
    for (const label of labels) {
      const list = await request.get(`/api/jobs?label=${label.id}`);
      jobs.push(...((await list.json()) as Listed).jobs);
    }
    return jobs;
  };
  // a job goes at once, or with a take still under way once that take has stopped (202)
  for (const job of await all()) {
    const deleted = await request.delete(`/api/jobs/${job.id}`);
    expect([202, 204], `${job.instruction} is deleted`).toContain(
      deleted.status(),
    );
  }
  await expect
    .poll(async () => (await all()).length, { message: "every job is gone" })
    .toBe(0);
  for (const label of labels) {
    if (label.id === "default") {
      const named = await request.patch("/api/labels/default", {
        data: { name: "未分類" },
      });
      expect(named.ok(), "the default label is named again").toBe(true);
      // an export under way is broken off by the deletions: it ends a moment later (409)
      await expect
        .poll(
          async () => (await request.delete("/api/labels/default/export")).ok(),
          {
            message: "its export is forgotten",
          },
        )
        .toBe(true);
    } else {
      await expect
        .poll(
          async () => (await request.delete(`/api/labels/${label.id}`)).ok(),
          {
            message: `${label.name} is deleted`,
          },
        )
        .toBe(true);
    }
  }
  // nothing is left: a job that stayed would be taken for one of the next test's
  const left = (await (await request.get("/api/labels")).json()) as Labels;
  expect(
    left.labels.map((label) => [label.id, label.name, label.jobs]),
  ).toEqual([["default", "未分類", 0]]);
});

test("words become a video that plays on the page", async ({ page }) => {
  await page.goto("/");
  await expect(words(page)).toBeVisible();
  await expect(cards(page)).toHaveCount(0);
  await shot(page, "empty-dark");
  await words(page).fill("猫が窓の外を見て、こちらへ振り向く");
  await make(page).click();

  const card = cards(page).last();
  await expect(card).toContainText("猫が窓の外を見て、こちらへ振り向く");
  const video = card.locator("video");
  await expect(video).toBeVisible();
  await expect
    .poll(() => video.evaluate((v: HTMLVideoElement) => v.readyState))
    .toBeGreaterThan(0);
  expect(
    await video.evaluate((v: HTMLVideoElement) => v.duration),
  ).toBeGreaterThan(0.5);
  await expect(card.getByRole("status")).toHaveCount(0);

  // The words stay in the form to be adjusted, and the prompt can be read.
  await expect(words(page)).toHaveValue("猫が窓の外を見て、こちらへ振り向く");
  await unfold(card);
  await card.getByText("詳しく").click();
  await expect(card).toContainText(
    "A video of: 猫が窓の外を見て、こちらへ振り向く",
  );
  await expect(card).toContainText("の動画です。");
  await shot(page, "done-dark");
});

test("pictures are chosen from files and from the depot, and go with the order", async ({
  page,
}) => {
  await page.goto("/");
  await words(page).fill("彼女が振り向く");

  await slot(page, "開始画").getByRole("button").click();
  const picker = page.getByRole("dialog", { name: "開始画を選ぶ" });
  await expect(picker.getByRole("button", { name: "執務室" })).toBeVisible();
  const chooser = page.waitForEvent("filechooser");
  await picker.getByRole("button", { name: "ファイルから" }).click();
  await (
    await chooser
  ).setFiles({ name: "first.png", mimeType: "image/png", buffer: PNG });
  await expect(picker).toHaveCount(0);
  await expect(
    slot(page, "開始画").getByRole("button", { name: "開始画を替える" }),
  ).toBeVisible();

  await slot(page, "設定画").getByRole("button").click();
  const refs = page.getByRole("dialog", { name: "設定画を選ぶ" });
  await stockTab(refs, "depot").click();
  await refs.getByRole("searchbox").fill("moca");
  await expect(refs.getByRole("listitem")).toHaveCount(1);
  await shot(page, "picker-dark");
  await refs.getByRole("button", { name: "執務室" }).click();
  await refs.getByRole("button", { name: "1 枚を入れる" }).click();
  await expect(
    slot(page, "設定画")
      .first()
      .getByRole("button", { name: "設定画を替える" }),
  ).toBeVisible();
  // More references can be added: an empty slot follows the filled one.
  await expect(slot(page, "設定画")).toHaveCount(2);

  await page.getByText("8 秒").click();
  await page.getByText("縦", { exact: true }).click();
  await shot(page, "form-filled-dark");
  await make(page).click();

  const card = cards(page).last();
  await expect(card.locator("video")).toBeVisible();
  await unfold(card);
  await expect(card.getByAltText("開始画")).toBeVisible();
  await expect(card.getByAltText("設定画 1")).toBeVisible();
  await expect(card).toContainText("8 秒");
  expect(calls("comfyui", "/upload/image")).toHaveLength(2);
  const asked = calls("llm", "/v1/chat/completions")[0].body as {
    texts: string[];
  };
  expect(asked.texts).toEqual([
    "Length of the video: 8 seconds. Frame: 9:16, portrait.",
    "First frame:",
    "Reference image <Picture 1>:",
    "The request:\n彼女が振り向く",
  ]);

  // A picture is taken off again with its own button.
  await slot(page, "開始画")
    .getByRole("button", { name: "開始画を外す" })
    .click();
  await expect(
    slot(page, "開始画").getByRole("button", { name: "開始画を替える" }),
  ).toHaveCount(0);
});

test("a video of one second is chosen and ordered", async ({ page }) => {
  await page.goto("/");
  await words(page).fill("猫がゆっくり瞬きする");
  const lengths = page.getByRole("group", { name: "長さ" }).getByRole("radio");
  await expect(lengths).toHaveCount(4);
  await page.getByText("1 秒", { exact: true }).click();
  await expect(page.getByRole("radio", { name: "1 秒" })).toBeChecked();
  await make(page).click();

  const card = cards(page).last();
  await expect(card.locator("video")).toBeVisible();
  await unfold(card);
  await expect(card).toContainText("・1 秒");
  const asked = calls("llm", "/v1/chat/completions")[0].body as {
    texts: string[];
  };
  expect(asked.texts[0]).toBe(
    "Length of the video: 1 second. Frame: 16:9, landscape.",
  );
  const sent = calls("comfyui", "/prompt").at(-1)!.body as {
    prompt: Record<string, { inputs: { length?: number } }>;
  };
  expect(sent.prompt["133"].inputs.length).toBe(22);

  // put back into the form, the job brings its length along
  await page.getByText("5 秒", { exact: true }).click();
  await card.getByRole("button", { name: "直して作る", exact: true }).click();
  await expect(page.getByRole("radio", { name: "1 秒" })).toBeChecked();
});

test("several reference pictures go in at once, from the depot and from files", async ({
  page,
}) => {
  await page.goto("/");
  await words(page).fill("彼女が執務室で振り向く");

  // Two from the depot, marked in the order they will be numbered.
  await slot(page, "設定画").getByRole("button").click();
  const picker = page.getByRole("dialog", { name: "設定画を選ぶ" });
  await stockTab(picker, "depot").click();
  const put = picker.getByRole("button", { name: /枚を入れる$/ });
  await expect(put).toBeDisabled();
  const office = picker.getByRole("button", { name: "執務室" });
  const other = picker.getByRole("button", { name: "threejs/other.png" });
  await other.click();
  await office.click();
  await expect(other).toHaveText("1");
  await expect(office).toHaveText("2");
  await office.click();
  await expect(office).toHaveAttribute("aria-pressed", "false");
  await office.click();
  await expect(put).toHaveText("2 枚を入れる");
  await put.click();
  await expect(picker).toHaveCount(0);
  await expect(slot(page, "設定画 1")).toBeVisible();
  await expect(slot(page, "設定画 2")).toBeVisible();

  // One is taken off; then three files are handed in where two fit.
  await slot(page, "設定画 2")
    .getByRole("button", { name: "設定画 2を外す" })
    .click();
  await slot(page, "設定画", { exact: true })
    .last()
    .getByRole("button")
    .click();
  const chooser = page.waitForEvent("filechooser");
  await picker.getByRole("button", { name: "ファイルから" }).click();
  const dialog = await chooser;
  expect(dialog.isMultiple()).toBe(true);
  await dialog.setFiles(
    ["a.png", "b.png", "c.png"].map((name) => ({
      name,
      mimeType: "image/png",
      buffer: PNG,
    })),
  );
  await expect(slot(page, "設定画 3")).toBeVisible();
  await expect(page.getByRole("alert")).toHaveText(
    "設定画は 3 枚までです（1 枚は入れませんでした）",
  );
  // No place is left, so no empty slot is offered.
  await expect(page.getByRole("group", { name: /^設定画/ })).toHaveCount(3);

  // A filled slot is replaced by one picture, not added to.
  await slot(page, "設定画 1")
    .getByRole("button", { name: "設定画 1を替える" })
    .click();
  await expect(put).toHaveCount(0);
  await stockTab(picker, "depot").click();
  await office.click();
  await expect(picker).toHaveCount(0);
  await expect(page.getByRole("group", { name: /^設定画/ })).toHaveCount(3);

  await make(page).click();
  await expect(page.getByRole("alert")).toHaveCount(0);
  const card = cards(page).last();
  await expect(card.locator("video")).toBeVisible();
  await unfold(card);
  for (const name of ["設定画 1", "設定画 2", "設定画 3"]) {
    await expect(card.getByAltText(name)).toBeVisible();
  }
  const asked = calls("llm", "/v1/chat/completions")[0].body as {
    texts: string[];
  };
  expect(asked.texts.slice(1, 4)).toEqual([
    "Reference image <Picture 1>:",
    "Reference image <Picture 2>:",
    "Reference image <Picture 3>:",
  ]);
  // Every picture is named in the prompt, by what the LLM said it shows.
  await card.getByText("詳しく").click();
  await expect(card).toContainText(
    "The thing 1 looks as shown in <Picture 1>. The thing 2 looks as shown in <Picture 2>. The thing 3 looks as shown in <Picture 3>.",
  );
});

test("a frame of a finished video becomes the first or the last picture of the next one", async ({
  page,
  request,
}) => {
  // the open card, its frames and the form are all in sight: nothing is scrolled to press them
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto("/");
  await words(page).fill("一本目");
  await page.getByText("縦", { exact: true }).click();
  await make(page).click();
  const card = cards(page).last();
  await expect(card.locator("video")).toBeVisible();
  await page.getByText("横", { exact: true }).click();

  await unfold(card);
  await card.getByRole("button", { name: "コマを切り出す" }).click();
  const cut = card.getByRole("group", { name: "コマを切り出す" });
  const at = cut.getByRole("status", { name: "コマ" });
  await expect(at).toHaveText("1 / 24");
  await expect(cut.getByRole("button", { name: "前のコマ" })).toBeDisabled();
  for (let step = 0; step < 3; step += 1) {
    await cut.getByRole("button", { name: "次のコマ" }).click();
  }
  await expect(at).toHaveText("4 / 24");
  await cut.getByRole("button", { name: "前のコマ" }).click();
  await expect(at).toHaveText("3 / 24");
  await shot(page, "cut-dark");
  await sendTo(cut, "開始画").click();
  await expect(
    slot(page, "開始画").getByRole("button", { name: "開始画を替える" }),
  ).toBeVisible();
  // The next video takes the shape of the one the frame came from.
  await expect(page.getByRole("radio", { name: "縦" })).toBeChecked();
  await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(0);

  // The scrubber is dragged to the end; the last frame becomes the last picture.
  await card
    .locator("video")
    .evaluate(
      (video: HTMLVideoElement) => (video.currentTime = video.duration),
    );
  await expect(at).toHaveText("24 / 24");
  await expect(cut.getByRole("button", { name: "次のコマ" })).toBeDisabled();
  await sendTo(cut, "終了画").click();
  await expect(
    slot(page, "終了画").getByRole("button", { name: "終了画を替える" }),
  ).toBeVisible();

  await words(page).fill("二本目");
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  await expect(cards(page).last().locator("video")).toBeVisible();
  const list = (await (await request.get("/api/jobs")).json()) as {
    jobs: {
      id: string;
      instruction: string;
      pictures: Record<"first" | "last", { width: number; height: number }>;
    }[];
  };
  const next = list.jobs.find((job) => job.instruction === "二本目");
  // The pictures are frames of the video, at its size, and not the same frame.
  expect(next?.pictures.first).toMatchObject({ width: 160, height: 96 });
  expect(next?.pictures.last).toMatchObject({ width: 160, height: 96 });
  const bytes = async (file: string) =>
    (await request.get(`/api/jobs/${next?.id}/pictures/${file}`)).body();
  const [first, last] = [await bytes("first.png"), await bytes("last.png")];
  expect(first.length).toBeGreaterThan(500);
  expect(first.equals(last)).toBe(false);
});

test("a video in the making shows where it stands and can be stopped", async ({
  page,
}) => {
  set("hold");
  await page.goto("/");
  await words(page).fill("一本目");
  await make(page).click();
  await words(page).fill("二本目");
  await make(page).click();

  const [first, second] = [cards(page).nth(0), cards(page).nth(1)];
  await expect(first.getByRole("status")).toContainText(/生成中 \d:\d\d/);
  await unfold(first);
  await expect(first).toContainText("「一本目」の動画です。");
  await expect(second.getByRole("status")).toHaveText("順番待ち");
  await shot(page, "generating-dark");

  await unfold(second);
  await second.getByRole("button", { name: "止める" }).click();
  await expect(second.getByRole("status")).toHaveText("止めました");
  await first.getByRole("button", { name: "止める" }).click();
  await expect(first.getByRole("status")).toHaveText("止めました");
  expect(calls("comfyui", "/interrupt")).toHaveLength(1);
});

test("waiting for the GPU names who is busy", async ({ page }) => {
  set("gpu_busy");
  await page.goto("/");
  await words(page).fill("猫");
  await make(page).click();
  const card = cards(page).last();
  await expect(card.getByRole("status")).toHaveText(
    "Render の仕事が終わるのを待っています",
  );
  clear("gpu_busy");
  await expect(card.locator("video")).toBeVisible();
});

test("a failure says what went wrong, and the order can be made again", async ({
  page,
}) => {
  set("llm_down");
  await page.goto("/");
  await words(page).fill("猫が振り向く");
  await make(page).click();
  const failed = cards(page).last();
  await expect(failed.getByRole("status")).toHaveText(
    "prompt を書けませんでした",
  );
  await unfold(failed);
  await failed.getByText("詳しく").click();
  await expect(failed).toContainText("HTTP 500");
  await shot(page, "failed-dark");

  clear("llm_down");
  // another take of the job: the LLM is asked again for its prompt
  await failed.getByRole("button", { name: "同じ内容でもう一度作る" }).click();
  await expect(takePill(failed, 2)).toHaveAccessibleName(
    "候補 2・出来た・採用",
  );
  await expect(cards(page)).toHaveCount(1);
  // the card stays on the take it was turned to, which says why it failed
  await expect(takePill(failed, 1)).toBeChecked();
  await expect(takePill(failed, 1)).toHaveAccessibleName(
    "候補 1・prompt を書けませんでした",
  );
  await takePill(failed, 2).click({ force: true });
  await expect(failed.locator("video")).toBeVisible();
});

test("a job is put back into the form to be changed, with its prompt if wanted", async ({
  page,
}) => {
  await page.goto("/");
  await words(page).fill("猫が振り向く");
  await slot(page, "終了画").getByRole("button").click();
  await page.getByRole("button", { name: "執務室" }).click();
  await make(page).click();
  const card = cards(page).last();
  await expect(card.locator("video")).toBeVisible();

  await words(page).fill("");
  await slot(page, "終了画")
    .getByRole("button", { name: "終了画を外す" })
    .click();
  await unfold(card);
  await card.getByRole("button", { name: "直して作る", exact: true }).click();
  await expect(words(page)).toHaveValue("猫が振り向く");
  await expect(words(page)).toBeFocused();
  await expect(
    slot(page, "終了画").getByRole("button", { name: "終了画を替える" }),
  ).toBeVisible();

  // with its prompt: the words stay the words, and the prompt is there to be changed
  await expect(editing(page)).not.toBeChecked();
  await card.getByText("詳しく").click();
  await card.getByRole("button", { name: "この prompt を直して作る" }).click();
  await expect(words(page)).toHaveValue("猫が振り向く");
  await expect(editing(page)).toBeChecked();
  await expect(prompt(page)).toHaveValue(/^A video of: 猫が振り向く/);
  await expect(prompt(page)).toBeFocused();
  const changed = `${await prompt(page).inputValue()}\nmusic: a slow piano`;
  await prompt(page).fill(changed);
  await prompt(page).press("Control+Enter");
  await expect(cards(page)).toHaveCount(2);
  const second = cards(page).nth(1);
  await expect(second.locator("video")).toBeVisible();
  await expect(second.locator(".words")).toHaveText("猫が振り向く");
  expect(
    asked(),
    "the LLM is not asked for a prompt that came along",
  ).toHaveLength(1);
  expect(made()[1]).toBe(changed);

  // made once more, it is made with the prompt it was ordered with
  await unfold(second);
  await second.getByRole("button", { name: "同じ内容でもう一度作る" }).click();
  await expect(takePill(second, 2)).toHaveAccessibleName(/^候補 2・出来た/);
  await expect(cards(page)).toHaveCount(2);
  expect(asked()).toHaveLength(1);
  expect(made()[2]).toBe(changed);

  // put back by its words, a job that was ordered with a prompt brings that along too
  await prompt(page).fill("");
  await second.getByRole("button", { name: "直して作る", exact: true }).click();
  await expect(words(page)).toHaveValue("猫が振り向く");
  await expect(words(page)).toBeFocused();
  await expect(prompt(page)).toHaveValue(changed);
  // and a job the LLM wrote for comes back without one
  await cards(page)
    .first()
    .getByRole("button", { name: "直して作る", exact: true })
    .click();
  await expect(editing(page)).not.toBeChecked();
  await expect(prompt(page)).toHaveCount(0);

  // a prompt the user wrote, which is on no job, is not replaced without a question
  await switchEditing(page);
  await prompt(page).fill("A prompt written by hand.");
  const pencil = second.getByRole("button", {
    name: "直して作る",
    exact: true,
  });
  await pencil.click();
  const question = page.getByRole("dialog", { name: "prompt を置き換える" });
  await expect(question).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(question).toBeHidden();
  await expect(pencil).toBeFocused();
  await expect(prompt(page)).toHaveValue("A prompt written by hand.");
  await pencil.click();
  await question.getByRole("button", { name: "置き換える" }).click();
  await expect(question).toBeHidden();
  await expect(prompt(page)).toHaveValue(changed);
  await expect(words(page)).toBeFocused();
  // put there by the page, it is replaced as it was before: it is still on its job
  await cards(page)
    .first()
    .getByRole("button", { name: "直して作る", exact: true })
    .click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(editing(page)).not.toBeChecked();
});

test("a prompt that arrives while the user writes elsewhere does not take the focus", async ({
  page,
}) => {
  await page.goto("/");
  await words(page).fill("猫が振り向く");
  await switchEditing(page);
  set("llm_hold");
  await write(page).click();
  await expect(page.locator("form").getByRole("status")).toHaveText(
    "prompt を書いています",
  );
  await words(page).focus();
  await page.keyboard.press("Control+End");
  await page.keyboard.type("。そして");
  clear("llm_hold");
  await expect(prompt(page)).toHaveValue(/Timeline:/);
  await expect(words(page)).toBeFocused();
  await page.keyboard.type("鳴く");
  await expect(words(page)).toHaveValue("猫が振り向く。そして鳴く");
  await expect(prompt(page)).not.toHaveValue(/鳴く/);

  // asked for with the keyboard and waited for, the prompt takes the focus; a failure leaves
  // it on the button, which is the one that was pressed
  await write(page).focus();
  await page.keyboard.press("Enter");
  await expect(prompt(page)).toBeFocused();
  set("llm_down");
  await write(page).focus();
  await page.keyboard.press("Enter");
  await expect(page.locator("form").getByRole("alert")).toContainText(
    "prompt を書けませんでした",
  );
  await expect(write(page)).toBeFocused();
});

test("the focus stays in the window that translates, whatever is pressed in it", async ({
  page,
}) => {
  await page.goto("/");
  await switchEditing(page);
  await prompt(page).fill("The cat turns. It purrs.");
  await caretOn(page, 0, 2);
  await page.keyboard.press("Tab");
  await expect(again(page)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(japanese(page)).toBeFocused();
  await expect(japanese(page)).toHaveValue("訳: The cat turns.");

  // by its button, which cannot be pressed while the LLM writes
  await page.keyboard.press("Tab");
  await expect(toEnglish(page)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(replace(page)).toBeFocused();

  // a failure leaves the focus in the window, on what is to be corrected
  set("llm_down");
  await page.keyboard.press("Shift+Tab");
  await expect(toEnglish(page)).toBeFocused();
  await page.keyboard.press("Space");
  await expect(retranslate(page).getByRole("alert")).toContainText(
    "英語にできませんでした",
  );
  await expect(japanese(page)).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(toEnglish(page)).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(
    retranslate(page).getByRole("button", { name: "閉じる" }),
  ).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(prompt(page)).toBeFocused();

  // read again by its button, which goes when it is pressed
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(retranslate(page).getByRole("alert")).toContainText(
    "訳せませんでした",
  );
  await page.keyboard.press("Tab");
  const retry = retranslate(page).getByRole("button", { name: "もう一度訳す" });
  await expect(retry).toBeFocused();
  clear("llm_down");
  await page.keyboard.press("Enter");
  await expect(japanese(page)).toHaveValue("訳: The cat turns.");
  await expect(japanese(page)).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(
    retranslate(page).getByRole("button", { name: "閉じる" }),
  ).toBeFocused();
});

test("a passage too long to be translated is said to be", async ({ page }) => {
  await page.goto("/");
  await switchEditing(page);
  const long = "The cat turns its head and looks out of the window ".repeat(45);
  await prompt(page).fill(long);
  await caretOn(page, 0, 2);
  await again(page).click();
  await expect(retranslate(page).getByRole("alert")).toContainText(
    "長すぎて訳せません。短い範囲を選んでください",
  );
  await expect(
    retranslate(page).getByRole("button", { name: "もう一度訳す" }),
  ).toHaveCount(0);
  expect(asked()).toHaveLength(0);
  await page.keyboard.press("Escape");
  await expect(prompt(page)).toHaveValue(long);
});

test("the switch under the words shows the prompt, which is written, changed and made into the video", async ({
  page,
}) => {
  await page.goto("/");
  await expect(editing(page)).not.toBeChecked();
  await expect(prompt(page)).toHaveCount(0);
  await expect(write(page)).toHaveCount(0);
  // what was a checkbox among the settings is the switch now
  await page.getByText("詳しい設定").click();
  await expect(page.locator("form").getByRole("checkbox")).toHaveCount(0);
  await page.getByText("詳しい設定").click();

  await words(page).fill("猫が振り向く");
  await switchEditing(page);
  await expect(editing(page)).toBeChecked();
  await expect(prompt(page)).toBeVisible();
  await expect(prompt(page)).toHaveValue("");
  await expect(again(page)).toBeDisabled();

  // written, and not made
  await write(page).click();
  await expect(prompt(page)).toHaveValue(
    /^A video of: 猫が振り向く\n\nTimeline:\n- \[0s-2s\] It begins\. Slowly\./,
  );
  await expect(prompt(page)).toBeFocused();
  expect(asked()).toHaveLength(1);
  expect(made()).toHaveLength(0);
  await expect(cards(page)).toHaveCount(0);
  const listed = await page.request.get("/api/jobs?label=default");
  expect(((await listed.json()) as Listed).jobs).toHaveLength(0);
  // the steps said back are there to be read, closed
  const said = page.getByText("「猫が振り向く」の動画です。");
  await expect(said).toBeHidden();
  await page.getByText("書かれた手順を日本語で読む").click();
  await expect(said).toBeVisible();
  await shot(page, "prompt-written-dark");

  // changed, and made as it stands
  const written = await prompt(page).inputValue();
  const changed = written.replace(
    "It begins. Slowly.",
    "The cat turns its head slowly.",
  );
  await prompt(page).fill(changed);
  await make(page).click();
  const card = cards(page).last();
  await expect(card.locator("video")).toBeVisible();
  await expect(card.locator(".words")).toHaveText("猫が振り向く");
  expect(asked(), "not asked again").toHaveLength(1);
  expect(made()).toEqual([changed]);
  await unfold(card);
  await card.getByText("詳しく").click();
  await expect(card.locator("pre")).toHaveText(changed);

  // switched off, the prompt is out of sight and kept; the words alone are ordered as ever
  await switchEditing(page);
  await expect(prompt(page)).toHaveCount(0);
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  await expect(cards(page).last().locator("video")).toBeVisible();
  expect(asked()).toHaveLength(2);
  expect(made()[1]).toBe(written);
  await switchEditing(page);
  await expect(prompt(page)).toHaveValue(changed);

  // without words, the prompt is all there is: made as it is
  await words(page).fill("");
  await prompt(page).fill("A cat sleeps on a sofa.");
  await make(page).click();
  await expect(cards(page)).toHaveCount(3);
  await expect(cards(page).last().locator("video")).toBeVisible();
  await expect(cards(page).last().locator(".words")).toHaveText(
    "A cat sleeps on a sofa.",
  );
  expect(asked()).toHaveLength(2);
  expect(made()[2]).toBe("A cat sleeps on a sofa.");
  // put back, such words go where the prompt is written
  await unfold(cards(page).last());
  await cards(page)
    .last()
    .getByRole("button", { name: "直して作る", exact: true })
    .click();
  await expect(words(page)).toHaveValue("");
  await expect(prompt(page)).toHaveValue("A cat sleeps on a sofa.");
  await expect(prompt(page)).toBeFocused();
});

test("a prompt the user changed is not written over without a question", async ({
  page,
}) => {
  await page.goto("/");
  await words(page).fill("猫が振り向く");
  await switchEditing(page);
  await write(page).click();
  await expect(prompt(page)).toHaveValue(/Timeline:/);
  const written = await prompt(page).inputValue();

  // as the LLM wrote it, it is written anew at once
  await write(page).click();
  await expect.poll(() => asked().length).toBe(2);
  await expect(page.getByRole("dialog")).toHaveCount(0);

  // changed: asked first, and left alone unless the answer is yes
  await prompt(page).fill(`${written}\nThe cat blinks.`);
  await write(page).click();
  const question = page.getByRole("dialog", { name: "prompt を書き直す" });
  await expect(question).toBeVisible();
  await expect(question.getByRole("button", { name: "やめる" })).toBeFocused();
  await shot(page, "prompt-rewrite-question-dark", true);
  await page.keyboard.press("Enter");
  await expect(question).toBeHidden();
  await expect(write(page)).toBeFocused();
  await expect(prompt(page)).toHaveValue(`${written}\nThe cat blinks.`);
  expect(asked()).toHaveLength(2);
  await write(page).click();
  await page.keyboard.press("Escape");
  await expect(question).toBeHidden();
  await expect(prompt(page)).toHaveValue(`${written}\nThe cat blinks.`);
  expect(asked()).toHaveLength(2);

  await write(page).click();
  await question.getByRole("button", { name: "書き直す" }).click();
  await expect(question).toBeHidden();
  await expect(prompt(page)).toHaveValue(written);
  expect(asked()).toHaveLength(3);

  // a change to the order after that is said: the prompt does not follow it by itself
  const note = page.getByText(
    "指示や絵を変えた分は、書かせ直すと prompt に入ります",
  );
  await expect(note).toBeHidden();
  await page.getByText("8 秒", { exact: true }).click();
  await expect(note).toBeVisible();
  await write(page).click();
  await expect(prompt(page)).toHaveValue(/- \[3\.2s-8s\] It happens\./);
  await expect(note).toBeHidden();
});

test("writing a prompt shows that it is under way, is broken off, and says why it failed", async ({
  page,
}) => {
  await page.goto("/");
  await switchEditing(page);

  // nothing to write from
  await write(page).click();
  const problem = page.locator("form").getByRole("alert");
  await expect(problem).toHaveText("どんな動画にするかを書いてください");
  expect(asked()).toHaveLength(0);

  // an order with a prompt of its own that has none
  await words(page).fill("猫が振り向く");
  await make(page).click();
  await expect(problem.last()).toHaveText(
    "prompt が空です。書くか、「prompt を書かせる」で書かせてください",
  );
  await expect(cards(page)).toHaveCount(0);

  // under way: said, not to be ordered meanwhile, and broken off
  set("llm_hold");
  await write(page).click();
  const status = page.locator("form").getByRole("status");
  await expect(status).toHaveText("prompt を書いています");
  await expect(make(page)).toBeDisabled();
  await expect(write(page)).toHaveCount(0);
  await shot(page, "prompt-writing-dark");
  // switched off meanwhile, the words alone can be ordered: nothing waits for the prompt
  await switchEditing(page);
  await expect(make(page)).toBeEnabled();
  await switchEditing(page);
  await expect(make(page)).toBeDisabled();
  await expect(status).toHaveText("prompt を書いています");
  await page.getByRole("button", { name: "やめる" }).click();
  await expect(status).toHaveCount(0);
  await expect(write(page)).toBeVisible();
  await expect(make(page)).toBeEnabled();
  clear("llm_hold");
  await expect(prompt(page)).toHaveValue("");
  await expect(page.locator("form").getByText("書けませんでした")).toHaveCount(
    0,
  );

  // a failure says what went wrong, and why behind a fold
  set("llm_down");
  await write(page).click();
  await expect(problem.first()).toContainText("prompt を書けませんでした");
  await expect(page.getByText("HTTP 500")).toBeHidden();
  await problem.first().getByText("詳しく").click();
  await expect(problem.first()).toContainText("HTTP 500");
  await shot(page, "prompt-failed-dark");
  clear("llm_down");
  await write(page).click();
  await expect(prompt(page)).toHaveValue(/Timeline:/);
  await expect(page.locator("form").getByRole("alert")).toHaveCount(0);

  // words the LLM handed to no step are told with the prompt
  set("llm_forgets", "ゆっくり");
  set("llm_deaf");
  await words(page).fill("猫がゆっくり振り向く");
  await write(page).click();
  await expect(
    page.getByText("prompt に入らなかった部分: 「ゆっくり」"),
  ).toBeVisible();
  await expect(cards(page)).toHaveCount(0);
});

test("a selected passage of the prompt is translated, written anew from its Japanese, and replaced", async ({
  page,
}) => {
  await page.goto("/");
  await words(page).fill("猫が振り向く");
  await switchEditing(page);
  await write(page).click();
  await expect(prompt(page)).toHaveValue(/Timeline:/);
  const written = await prompt(page).inputValue();

  await select(page, "It begins. Slowly.");
  await expect(again(page)).toBeEnabled();
  await again(page).click();
  await expect(retranslate(page)).toBeVisible();
  await expect(retranslate(page).getByLabel("今の英文")).toHaveText(
    "It begins. Slowly.",
  );
  await expect(japanese(page)).toHaveValue("訳: It begins. Slowly.");
  await expect(japanese(page)).toBeFocused();
  await expect(replace(page)).toBeDisabled();
  expect(asked().at(-1)).toMatchObject({
    to: "ja",
    texts: [
      `The prompt the passage belongs to:\n${written}`,
      "The passage:\nIt begins. Slowly.",
    ],
  });
  await shot(page, "retranslate-read-dark", true);

  await japanese(page).fill("猫がゆっくり振り向く。");
  await toEnglish(page).click();
  const english = retranslate(page).getByLabel("新しい英文");
  await expect(english).toHaveText("EN: 猫がゆっくり振り向く。");
  await expect(replace(page)).toBeFocused();
  expect(asked().at(-1)).toMatchObject({
    to: "en",
    texts: [
      `The prompt the passage belongs to:\n${written}`,
      "The English passage it takes the place of:\nIt begins. Slowly.",
      "The passage:\n猫がゆっくり振り向く。",
    ],
  });
  await shot(page, "retranslate-written-dark", true);
  // the Japanese changed after that: what was written from it is no longer on offer
  await japanese(page).press("End");
  await japanese(page).pressSequentially("二度。");
  await expect(english).toHaveCount(0);
  await expect(replace(page)).toBeDisabled();
  await toEnglish(page).click();
  await expect(english).toHaveText("EN: 猫がゆっくり振り向く。二度。");

  await replace(page).click();
  await expect(retranslate(page)).toBeHidden();
  const replaced = written.replace(
    "It begins. Slowly.",
    "EN: 猫がゆっくり振り向く。二度。",
  );
  await expect(prompt(page)).toHaveValue(replaced);
  await expect(prompt(page)).toBeFocused();
  expect(await selected(page)).toBe("EN: 猫がゆっくり振り向く。二度。");
  // undone as typing is
  await page.keyboard.press("Control+z");
  await expect(prompt(page)).toHaveValue(written);
  await page.keyboard.press("Control+Shift+z");
  await expect(prompt(page)).toHaveValue(replaced);

  // the video is made from the prompt as it stands then
  await make(page).click();
  await expect(cards(page).last().locator("video")).toBeVisible();
  expect(made()).toEqual([replaced]);
});

test("with the caret alone the passage is its sentence, or the step of its line; closing the window changes nothing", async ({
  page,
}) => {
  await page.goto("/");
  await words(page).fill("猫が振り向く");
  await switchEditing(page);
  await write(page).click();
  await expect(prompt(page)).toHaveValue(/Timeline:/);
  const written = await prompt(page).inputValue();

  // in a line of the timeline: its whole step, without its time
  await caretOn(page, 3, 4);
  await expect(again(page)).toBeEnabled();
  await again(page).click();
  await expect(retranslate(page).getByLabel("今の英文")).toHaveText(
    "It begins. Slowly.",
  );
  await expect(japanese(page)).toHaveValue("訳: It begins. Slowly.");
  // closed: nothing is changed, and the passage is shown where it is
  await page.keyboard.press("Escape");
  await expect(retranslate(page)).toBeHidden();
  await expect(prompt(page)).toHaveValue(written);
  await expect(prompt(page)).toBeFocused();
  expect(await selected(page)).toBe("It begins. Slowly.");
  await again(page).click();
  await retranslate(page)
    .getByRole("button", { name: "閉じる" })
    .last()
    .click();
  await expect(retranslate(page)).toBeHidden();
  await expect(prompt(page)).toHaveValue(written);

  // a click into the first paragraph: the sentence the caret is in
  await prompt(page).click({ position: { x: 40, y: 22 } });
  await expect(again(page)).toBeEnabled();
  await again(page).click();
  await expect(retranslate(page).getByLabel("今の英文")).toHaveText(
    "A video of: 猫が振り向く",
  );
  await page.keyboard.press("Escape");

  // on a heading, and outside the prompt, there is nothing to translate
  await caretOn(page, 2);
  await expect(again(page)).toBeDisabled();
  await caretOn(page, 3);
  await expect(again(page)).toBeEnabled();
  await words(page).focus();
  await expect(again(page)).toBeDisabled();
});

test("a translation that fails is said and asked for again; what it did not keep is told", async ({
  page,
}) => {
  await page.goto("/");
  await switchEditing(page);
  await prompt(page).fill(
    'The boy says "また明日！" to the girl of <Picture 1>.',
  );
  await caretOn(page, 0, 3);

  set("llm_down");
  await again(page).click();
  const alert = retranslate(page).getByRole("alert");
  await expect(alert).toContainText("訳せませんでした");
  await expect(japanese(page)).toHaveValue("");
  await shot(page, "retranslate-failed-dark", true);
  clear("llm_down");
  await retranslate(page).getByRole("button", { name: "もう一度訳す" }).click();
  await expect(japanese(page)).toHaveValue(
    '訳: The boy says "また明日！" to the girl of <Picture 1>.',
  );
  await expect(alert).toHaveCount(0);

  // an LLM that drops the spoken line, and does not listen when it is told
  set("llm_deaf");
  await japanese(page).fill("少年が<Picture 1>の少女に「また明日！」と言う。");
  set("llm_loses", "「また明日！」");
  await toEnglish(page).click();
  await expect(retranslate(page).getByLabel("新しい英文")).toHaveText(
    "EN: 少年が<Picture 1>の少女にと言う。",
  );
  await expect(
    retranslate(page).getByText("訳に残らなかった部分: また明日！"),
  ).toBeVisible();
  await shot(page, "retranslate-lost-dark", true);

  // writing English fails: said, and the passage stays as it is
  set("llm_down");
  await toEnglish(page).click();
  await expect(alert).toContainText("英語にできませんでした");
  await expect(replace(page)).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(prompt(page)).toHaveValue(
    'The boy says "また明日！" to the girl of <Picture 1>.',
  );
});

test("the prompt is written, translated anew and ordered with the keyboard alone", async ({
  page,
}) => {
  await page.goto("/");
  await words(page).focus();
  await page.keyboard.type("猫が振り向く");
  await page.keyboard.press("Tab");
  await expect(editing(page)).toBeFocused();
  await page.keyboard.press("Space");
  await expect(editing(page)).toBeChecked();
  await page.keyboard.press("Tab");
  await expect(write(page)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(prompt(page)).toHaveValue(/Timeline:/);
  await expect(prompt(page)).toBeFocused();
  const written = await prompt(page).inputValue();

  // to the second step, and on to the button that follows the prompt
  await caretOn(page, 4);
  await page.keyboard.press("Tab");
  await expect(again(page)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(japanese(page)).toBeFocused();
  await expect(japanese(page)).toHaveValue("訳: It happens.");
  await page.keyboard.press("Control+a");
  await page.keyboard.type("猫が一度だけ鳴く。");
  await page.keyboard.press("Control+Enter");
  await expect(replace(page)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(retranslate(page)).toBeHidden();
  await expect(prompt(page)).toBeFocused();
  const replaced = written.replace("It happens.", "EN: 猫が一度だけ鳴く。");
  await expect(prompt(page)).toHaveValue(replaced);

  // the window keeps the focus within itself, and gives it back when it is left
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(japanese(page)).toBeFocused();
  await expect(japanese(page)).toHaveValue("訳: EN: 猫が一度だけ鳴く。");
  await page.keyboard.press("Shift+Tab");
  await expect(
    retranslate(page).getByRole("button", { name: "閉じる" }),
  ).toBeFocused();
  // what cannot be pressed yet is no part of the round
  await page.keyboard.press("Shift+Tab");
  await expect(toEnglish(page)).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(
    retranslate(page).getByRole("button", { name: "閉じる" }),
  ).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(prompt(page)).toBeFocused();

  await page.keyboard.press("Control+Enter");
  await expect(cards(page).last().locator("video")).toBeVisible();
  expect(made()).toEqual([replaced]);
});

test("a video is made with the model chosen in the form, which then offers that one first", async ({
  page,
}) => {
  // the GPU is the tenant's already, so that ComfyUI keeps its model between two videos
  writeFileSync(join(ROOT, "owner"), "video");
  await page.goto("/");
  await expect(model(page).getByRole("option")).toHaveText(["本体 A", MODEL_B]);
  await model(page).selectOption("本体 A");
  await order(page, "一本目");
  expect(unets()).toEqual(["model-a.safetensors"]);

  // another model: ComfyUI lets go of the one it holds first, and the card says so
  set("comfy_slow");
  await words(page).fill("二本目");
  await model(page).focus();
  await page.keyboard.press("ArrowDown");
  await expect(model(page)).toHaveValue(MODEL_B);
  await words(page).press("Control+Enter");
  const card = cards(page).filter({ hasText: "二本目" });
  await expect(card.getByRole("status")).toHaveText("モデルを入れ替えています");
  expect(unets()).toHaveLength(1);
  // a video that waits its turn tells its model too, before it has a prompt: the LLM is held
  // on the prompt of one between, so that the one after it has none
  set("llm_hold");
  await words(page).fill("間の一本");
  await make(page).click();
  const between = cards(page).filter({ hasText: "間の一本" });
  await expect(between.getByRole("status")).toHaveText("prompt を書いています");
  await words(page).fill("三本目");
  await make(page).click();
  const waiting = cards(page).last();
  await expect(waiting.getByRole("status")).toHaveText("順番待ち");
  await unfold(waiting);
  await waiting.getByText("詳しく").click();
  await expect(waiting.locator(".made")).toHaveText(
    "本体 B（丁寧に作る・名前の長いもの）（20 step・lcm・beta）",
  );
  await waiting.getByRole("button", { name: "止める" }).click();
  await expect(waiting.getByRole("status")).toHaveText("止めました");
  await unfold(between);
  await between.getByRole("button", { name: "止める" }).click();
  await expect(between.getByRole("status")).toHaveText("止めました");
  clear("llm_hold");
  set("hold");
  clear("comfy_slow");
  await expect(card.getByRole("status")).toHaveText(
    /生成中 \d+:\d\d（モデルの読み込みを含む）$/,
  );
  clear("hold");
  await expect(card.locator("video")).toBeVisible();
  expect(unets()).toEqual(["model-a.safetensors", "model-b.safetensors"]);
  await unfold(card);
  await card.getByText("詳しく").click();
  await expect(card.locator(".made")).toHaveText(
    /^seed \d+・本体 B（丁寧に作る・名前の長いもの）（20 step・lcm・beta）$/,
  );

  // the form keeps what was chosen, and a page that is opened anew offers it first
  await expect(model(page)).toHaveValue(MODEL_B);
  await page.reload();
  await expect(model(page)).toHaveValue(MODEL_B);
  await expect(cards(page)).toHaveCount(4);

  // the choice goes along to an R18 tab, whose form is otherwise its own
  await model(page).selectOption("本体 A");
  await words(page).fill("こちらの文");
  await addLabel(page, "別室", "R18");
  await expect(tab(page, "別室 R18")).toHaveAttribute("aria-selected", "true");
  await expect(words(page)).toHaveValue("");
  await expect(model(page)).toHaveValue("本体 A");
  await model(page).selectOption(MODEL_B);
  await tab(page, "未分類").click();
  await expect(words(page)).toHaveValue("こちらの文");
  await expect(model(page)).toHaveValue(MODEL_B);
});

test("a video is made once more with its own model, and put back into the form with it", async ({
  page,
}) => {
  await page.goto("/");
  await model(page).selectOption(MODEL_B);
  await order(page, "一本目");
  await model(page).selectOption("本体 A");
  await order(page, "二本目");
  expect(unets()).toEqual(["model-b.safetensors", "model-a.safetensors"]);

  // once more: with the model of the video, whatever the form says
  await unfold(cards(page).first());
  await cards(page)
    .first()
    .getByRole("button", { name: "同じ内容でもう一度作る" })
    .click();
  await expect(takePill(cards(page).first(), 2)).toHaveAccessibleName(
    /^候補 2・出来た/,
  );
  await expect(cards(page)).toHaveCount(2);
  expect(unets()[2]).toBe("model-b.safetensors");
  await expect(model(page)).toHaveValue("本体 A");

  // changed and made: the form takes the model of the video along with its words
  await words(page).fill("");
  await cards(page)
    .first()
    .getByRole("button", { name: "直して作る", exact: true })
    .click();
  await expect(words(page)).toHaveValue("一本目");
  await expect(model(page)).toHaveValue(MODEL_B);
  await model(page).selectOption("本体 A");
  await cards(page).first().getByText("詳しく").click();
  await cards(page)
    .first()
    .getByRole("button", { name: "この prompt を直して作る" })
    .click();
  await expect(model(page)).toHaveValue(MODEL_B);
});

test("an order without words is refused, and a job is deleted after a question", async ({
  page,
}) => {
  await page.goto("/");
  await make(page).click();
  await expect(page.getByRole("alert")).toHaveText(
    "どんな動画にするかを書いてください",
  );
  await words(page).fill("猫");
  await make(page).click();
  await expect(page.getByRole("alert")).toHaveCount(0);
  const card = cards(page).last();
  await expect(card.locator("video")).toBeVisible();

  await unfold(card);
  await card.getByRole("button", { name: "消す" }).click();
  const dialog = page.getByRole("dialog", { name: "動画を消す" });
  await dialog.getByRole("button", { name: "やめる" }).click();
  await expect(cards(page)).toHaveCount(1);
  await card.getByRole("button", { name: "消す" }).click();
  await dialog.getByRole("button", { name: "消す" }).click();
  await expect(cards(page)).toHaveCount(0);
});

test("a job given three takes through the API shows one card with the take it uses", async ({
  page,
  request,
}) => {
  // files of their own: the other tests' videos of these colours have other shapes
  film("take-red.mp4", "red", "yellow");
  film("take-lime.mp4", "lime", "cyan");
  film("take-blue.mp4", "blue", "magenta");
  await page.goto("/");
  writeFileSync(join(ROOT, "sample"), "take-red.mp4");
  await order(page, "三本の候補を持つ動画");
  const listing = await (await request.get("/api/jobs?label=default")).json();
  const job = (listing.jobs as { id: string; instruction: string }[]).find(
    (job) => job.instruction === "三本の候補を持つ動画",
  )!;
  for (const [n, name] of [
    [2, "take-lime.mp4"],
    [3, "take-blue.mp4"],
  ] as const) {
    writeFileSync(join(ROOT, "sample"), name);
    const added = await request.post(`/api/jobs/${job.id}/takes`);
    expect(added.status()).toBe(201);
    await expect
      .poll(async () => {
        const listed = await (
          await request.get("/api/jobs?label=default")
        ).json();
        const found = (
          listed.jobs as { id: string; takes: { n: number; phase: string }[] }[]
        ).find((one) => one.id === job.id)!;
        return found.takes.find((take) => take.n === n)?.phase;
      })
      .toBe("done");
  }
  clear("sample");
  const chosen = await request.patch(`/api/jobs/${job.id}`, {
    data: { chosen: 2 },
  });
  expect(chosen.status()).toBe(200);

  await page.reload();
  const card = cards(page).filter({ hasText: "三本の候補を持つ動画" });
  await expect(card).toHaveCount(1);
  await expect(card).toHaveAttribute("data-phase", "done");
  await unfold(card);
  const video = card.locator("video");
  // the file of the take it uses: another choice is another file, which no cache holds
  await expect(video).toHaveAttribute(
    "src",
    `/api/jobs/${job.id}/takes/2/video`,
  );
  await expect
    .poll(() =>
      video.evaluate((video: HTMLVideoElement) => video.readyState >= 2),
    )
    .toBe(true);
  // the first picture of the take it uses is lime; the others' are red and blue
  const [red, green, blue] = await video.evaluate((video: HTMLVideoElement) => {
    const canvas = document.createElement("canvas");
    canvas.width = video.videoWidth;
    canvas.height = video.videoHeight;
    const drawn = canvas.getContext("2d")!;
    drawn.drawImage(video, 0, 0);
    const middle = drawn.getImageData(
      Math.floor(canvas.width / 2),
      Math.floor(canvas.height / 2),
      1,
      1,
    ).data;
    return [middle[0], middle[1], middle[2]];
  });
  expect(green).toBeGreaterThan(150);
  expect(red).toBeLessThan(100);
  expect(blue).toBeLessThan(100);
  expect(await overflow(page)).toBeLessThanOrEqual(0);
});

test("a list that cannot be read offers to try again", async ({ page }) => {
  await page.route("**/api/jobs?*", (route) => route.abort());
  await page.goto("/");
  await expect(page.getByText("読み込みに失敗しました")).toBeVisible();
  // the form is there all the same: an order can still be written
  await expect(words(page)).toBeVisible();
  await page.unroute("**/api/jobs?*");
  await page.getByRole("button", { name: "再試行" }).click();
  await expect(page.getByText("読み込みに失敗しました")).toBeHidden();
  await expect(page.getByRole("button", { name: "再試行" })).toHaveCount(0);
});

test("the form is worked with the keyboard alone", async ({ page }) => {
  await page.goto("/");
  await words(page).focus();
  await page.keyboard.type("猫");
  // past the switch, which is left off: the words alone are ordered
  await page.keyboard.press("Tab");
  await expect(editing(page)).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(slot(page, "開始画").getByRole("button")).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("radio", { name: "5 秒" })).toBeFocused();
  await page.keyboard.press("ArrowLeft");
  await expect(page.getByRole("radio", { name: "3 秒" })).toBeChecked();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  // the model: the arrows go through the ones on offer
  await expect(model(page)).toBeFocused();
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowDown");
  await expect(model(page)).toHaveValue(MODEL_B);
  await page.keyboard.press("Tab");
  await expect(make(page)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(cards(page).last().locator("video")).toBeVisible();
  await unfold(cards(page).last());
  await expect(cards(page).last()).toContainText("3 秒");
  expect(unets()).toEqual(["model-b.safetensors"]);
});

test("a label is a tab: its videos are listed under it and new ones go into it", async ({
  page,
}) => {
  await page.goto("/");
  await expect(tab(page, "未分類")).toHaveAttribute("aria-selected", "true");
  await order(page, "猫が窓の外を見る");
  // every video has the label icon; with one label it says there is nowhere to move to yet
  await unfold(cards(page).last());
  await cards(page)
    .last()
    .getByRole("button", { name: "ラベルを移す" })
    .click();
  const nowhere = page.getByRole("dialog", { name: "ラベルを移す" });
  await expect(nowhere).toContainText("移す先のラベルがまだありません");
  await expect(nowhere.getByRole("button")).toHaveCount(1);
  await shot(page, "move-nowhere", true);
  await page.keyboard.press("Escape");
  await expect(nowhere).toBeHidden();

  await addLabel(page, "解説");
  await expect(tab(page, "解説")).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("tabpanel", { name: "解説" })).toBeVisible();
  await expect(cards(page)).toHaveCount(0);
  await order(page, "犬が庭を走る");
  await expect(cards(page)).toHaveCount(1);

  await tab(page, "未分類").click();
  await expect(cards(page)).toHaveCount(1);
  await expect(cards(page).last()).toContainText("猫が窓の外を見る");

  // the tab that was open is open again
  await tab(page, "解説").click();
  await expect(cards(page).last()).toContainText("犬が庭を走る");
  await page.reload();
  await expect(tab(page, "解説")).toHaveAttribute("aria-selected", "true");
  await expect(cards(page).last()).toContainText("犬が庭を走る");
  await expect(cards(page)).toHaveCount(1);
});

test("the videos of an R18 label show under its tab and nowhere else", async ({
  page,
  request,
}) => {
  await page.goto("/");
  await order(page, "猫が窓の外を見る");
  await addLabel(page, "別室", "R18");
  // the mark is said in letters, not by a colour
  await expect(tab(page, "別室 R18")).toHaveAttribute("aria-selected", "true");
  await order(page, "犬が庭を走る");
  await shot(page, "r18-tab");

  await tab(page, "未分類").click();
  await expect(cards(page)).toHaveCount(1);
  await expect(cards(page).last()).toContainText("猫が窓の外を見る");
  const unnamed = (await (await request.get("/api/jobs")).json()) as Listed;
  expect(unnamed.jobs.map((job) => job.instruction)).toEqual([
    "猫が窓の外を見る",
  ]);
  const { labels } = (await (
    await request.get("/api/labels")
  ).json()) as Labels;
  expect(labels.map((label) => [label.name, label.r18, label.jobs])).toEqual([
    ["未分類", false, 1],
    ["別室", true, 1],
  ]);
});

test("what is written under an R18 tab does not show under the other tabs", async ({
  page,
}) => {
  await page.goto("/");
  await addLabel(page, "別室", "R18");
  await words(page).fill("犬が庭を走る");
  await slot(page, "開始画").getByRole("button").click();
  await page.getByRole("button", { name: "執務室" }).click();
  await expect(slot(page, "開始画").locator("img")).toBeVisible();

  // each side keeps what was written for it
  await tab(page, "未分類").click();
  await expect(words(page)).toHaveValue("");
  await expect(slot(page, "開始画").locator("img")).toHaveCount(0);
  await words(page).fill("猫が窓の外を見る");
  await tab(page, "別室 R18").click();
  await expect(words(page)).toHaveValue("犬が庭を走る");
  await expect(slot(page, "開始画").locator("img")).toBeVisible();
  await tab(page, "未分類").click();
  await expect(words(page)).toHaveValue("猫が窓の外を見る");

  // between two ordinary tabs the form goes along
  await addLabel(page, "解説");
  await expect(tab(page, "解説")).toHaveAttribute("aria-selected", "true");
  await expect(words(page)).toHaveValue("猫が窓の外を見る");
});

test("a prompt written under an R18 tab does not show under the other tabs", async ({
  page,
}) => {
  await page.goto("/");
  await addLabel(page, "別室", "R18");
  await words(page).fill("犬が庭を走る");
  await switchEditing(page);
  await write(page).click();
  await expect(prompt(page)).toHaveValue(/^A video of: 犬が庭を走る/);
  await page.getByText("書かれた手順を日本語で読む").click();
  await expect(page.getByText("「犬が庭を走る」の動画です。")).toBeVisible();

  // the other side has its own switch, and its own prompt
  await tab(page, "未分類").click();
  await expect(editing(page)).not.toBeChecked();
  await expect(prompt(page)).toHaveCount(0);
  await expect(page.getByText("犬が庭を走る")).toHaveCount(0);
  await switchEditing(page);
  await expect(prompt(page)).toHaveValue("");
  await expect(page.getByText("書かれた手順を日本語で読む")).toHaveCount(0);
  await tab(page, "別室 R18").click();
  await expect(prompt(page)).toHaveValue(/^A video of: 犬が庭を走る/);

  // a prompt that is still being written when the tab is left arrives nowhere
  set("llm_hold");
  await prompt(page).fill("");
  await write(page).click();
  await expect(page.locator("form").getByRole("status")).toHaveText(
    "prompt を書いています",
  );
  await tab(page, "未分類").click();
  await expect(page.locator("form").getByRole("status")).toHaveCount(0);
  await expect(write(page)).toBeVisible();
  clear("llm_hold");
  await words(page).fill("猫が窓の外を見る");
  await write(page).click();
  await expect(prompt(page)).toHaveValue(/^A video of: 猫が窓の外を見る/);
  await tab(page, "別室 R18").click();
  await expect(prompt(page)).toHaveValue("");
  await expect(page.locator("form").getByRole("alert")).toHaveCount(0);
});

test("the window over the prompt is gone when its form gives way to the other side's", async ({
  page,
  request,
}) => {
  await page.goto("/");
  await switchEditing(page);
  await prompt(page).fill("Plain prompt sentence. Another plain one.");
  await addLabel(page, "別室", "R18");
  await switchEditing(page);
  await prompt(page).fill("A dog runs in a garden. It barks twice.");
  await caretOn(page, 0, 3);
  await again(page).click();
  await expect(japanese(page)).toHaveValue("訳: A dog runs in a garden.");

  // the label is deleted from another page: its tab is gone, and what was open under it
  const { labels } = (await (
    await request.get("/api/labels")
  ).json()) as Labels;
  const zone = labels.find((label) => label.name === "別室")!;
  await request.delete(`/api/labels/${zone.id}`);
  await page.evaluate(() =>
    document.dispatchEvent(new Event("visibilitychange")),
  );
  await expect(tab(page, "未分類")).toHaveAttribute("aria-selected", "true");
  await expect(retranslate(page)).toHaveCount(0);
  await expect(prompt(page)).toHaveValue(
    "Plain prompt sentence. Another plain one.",
  );
  await expect(page.getByText("A dog runs")).toHaveCount(0);
  await expect(again(page)).toBeDisabled();
});

/**
 * What the mouse would press on each field and button of `dialog` (near its left end, at its
 * middle and near its right end), where that is not the window: none, when the window is in
 * front of everything on the page.
 */
async function under(dialog: Locator): Promise<string[]> {
  const found: string[] = [];
  const parts = dialog.locator("button, input, select, textarea");
  for (const part of await parts.all()) {
    if (!(await part.isVisible())) {
      continue;
    }
    const box = (await part.boundingBox())!;
    for (const along of [0.1, 0.5, 0.9]) {
      const hit = await dialog.evaluate(
        (inside, [x, y]) => {
          const hit = document.elementFromPoint(x, y);
          return hit !== null && inside.contains(hit)
            ? null
            : (hit?.outerHTML.slice(0, 80) ?? "nothing");
        },
        [box.x + box.width * along, box.y + box.height / 2],
      );
      if (hit !== null) {
        const name = await part.evaluate(
          (node) => node.getAttribute("aria-label") ?? node.textContent?.trim(),
        );
        found.push(`${name} is under ${hit}`);
      }
    }
  }
  return found;
}

/** The card (from 0) whose video lies behind the middle line of `target`, across part of its width; -1 for none. */
async function behind(page: Page, target: Locator): Promise<number> {
  const box = (await target.boundingBox())!;
  const y = box.y + box.height / 2;
  const videos = await cards(page).locator("video").all();
  for (const [n, video] of videos.entries()) {
    const at = (await video.boundingBox())!;
    if (
      at.x < box.x + box.width * 0.9 &&
      at.x + at.width > box.x + box.width * 0.1 &&
      y >= at.y &&
      y <= at.y + at.height
    ) {
      return n;
    }
  }
  return -1;
}

/** Scrolls the page with the wheel, beside the open window, until the video of card `n` lies behind `target`. */
async function videoBehind(page: Page, n: number, target: Locator) {
  const box = (await target.boundingBox())!;
  const video = (await cards(page).nth(n).locator("video").boundingBox())!;
  await page.mouse.move(4, page.viewportSize()!.height - 4);
  await page.mouse.wheel(
    0,
    video.y + video.height / 2 - (box.y + box.height / 2),
  );
  await expect.poll(() => behind(page, target)).toBe(n);
}

/**
 * Opens the window that translates `passage` anew with the video of card `n` behind it, and
 * works it with the mouse and the keyboard: closed once, then the passage is replaced by the
 * English of `said`. Returns what took the place of the passage. With `name`, the page is
 * saved as a picture while the window is open.
 */
async function translateOver(
  page: Page,
  passage: string,
  n: number,
  said: string,
  name?: string,
): Promise<string> {
  for (const end of ["閉じる", "置き換える"]) {
    await select(page, passage);
    await again(page).click();
    await expect(japanese(page)).toHaveValue(`訳: ${passage}`);
    await videoBehind(page, n, japanese(page));
    expect(await under(retranslate(page))).toEqual([]);
    expect(await overflow(page)).toBeLessThanOrEqual(0);
    if (name && end === "閉じる") {
      await shot(page, name, true);
    }
    await japanese(page).click();
    await page.keyboard.press("Control+a");
    await page.keyboard.type(said);
    await expect(japanese(page)).toHaveValue(said);
    await toEnglish(page).click();
    await expect(retranslate(page).getByLabel("新しい英文")).toHaveText(
      `EN: ${said}`,
    );
    await retranslate(page).getByRole("button", { name: end }).click();
    await expect(retranslate(page)).toHaveCount(0);
  }
  const replaced = `EN: ${said}`;
  const now = await prompt(page).inputValue();
  expect(now).toContain(replaced);
  expect(now).not.toContain(passage);
  return replaced;
}

/** Orders `count` videos and opens them, and has the LLM write a prompt to be changed before the next one. */
const VIDEOS = ["一本目の動画", "二本目の動画", "三本目の動画", "四本目の動画"];
/** Starts the desk on a copy of a scene of `count` videos ordered. */
const onVideos = (page: Page, count: number) =>
  onScene(page, `videos ${count}`, ordered(...VIDEOS.slice(0, count)), fresh);
/** What `onVideos` leaves, once the page is open: the cards hold their videos. */
const videosShown = (page: Page, count: number) =>
  expect(cards(page).locator("video")).toHaveCount(count);
/** Opens the `count` videos, and has the LLM write a prompt to be changed before the next one. */
const promptOverVideos = prep(
  "promptOverVideos",
  async (page: Page, count: number) => {
    for (let n = 0; n < count; n += 1) {
      await unfold(cards(page).nth(n));
    }
    await words(page).fill("猫が振り向く");
    await switchEditing(page);
    await write(page).click();
    await expect(prompt(page)).toHaveValue(/It begins\. Slowly\./);
  },
);

test("the window that translates anew opens in front of the videos; what lies around it is not pressed @scene", async ({
  page,
}) => {
  await onVideos(page, 3);
  await page.emulateMedia({ colorScheme: "dark" });
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/");
  await videosShown(page, 3);
  await promptOverVideos(page, 3);

  // one video behind it, then another one the list is scrolled to
  const passage = await translateOver(
    page,
    "It begins. Slowly.",
    0,
    "猫がゆっくり振り向く。",
    "retranslate-over-videos-dark-1280",
  );
  await page.emulateMedia({ colorScheme: "light" });
  const after = await translateOver(
    page,
    passage,
    1,
    "猫が二度振り向く。",
    "retranslate-over-videos-light-1280",
  );

  // around it the scrim takes the press: the header, the list and the form behind it do not move
  const video = cards(page).nth(1).locator("video");
  const around = [
    page.getByRole("button", { name: "ラベルを足す" }),
    video,
    make(page),
  ];
  for (const target of around) {
    await select(page, after);
    await again(page).click();
    await expect(japanese(page)).toHaveValue(`訳: ${after}`);
    const box = (await target.boundingBox())!;
    const frame = (await retranslate(page).boundingBox())!;
    // the left end of the video, the middle of the rest: beside the window
    const x = target === video ? box.x + 16 : box.x + box.width / 2;
    const y = box.y + box.height / 2;
    expect(x < frame.x || x > frame.x + frame.width).toBe(true);
    expect(
      await target.evaluate(
        (node, [x, y]) => node.contains(document.elementFromPoint(x, y)),
        [x, y],
      ),
    ).toBe(false);
    await page.mouse.click(x, y);
    await expect(retranslate(page)).toHaveCount(0);
    await expect(page.getByRole("dialog")).toHaveCount(0);
  }
  expect(await video.evaluate((video: HTMLVideoElement) => video.paused)).toBe(
    true,
  );
  await expect(cards(page)).toHaveCount(3);
  expect(made()).toHaveLength(3);
});

test("the window that translates anew opens in front of the videos at a width @scene", async ({
  page,
}) => {
  // each step has the time a test has
  test.setTimeout(4 * 30_000);
  for (const width of [900, 800, 400, 320]) {
    await test.step(`${width}px`, async () => {
      // on a window split into halves the videos are smaller: the list is made long enough
      // for the second and the third to be scrolled behind the window
      await onVideos(page, 4);
      await page.emulateMedia({ colorScheme: "dark" });
      await page.setViewportSize({ width, height: 800 });
      await page.goto("/");
      await videosShown(page, 4);
      await promptOverVideos(page, 4);
      const passage = await translateOver(
        page,
        "It begins. Slowly.",
        1,
        "猫がゆっくり振り向く。",
        `retranslate-over-videos-dark-${width}`,
      );
      await page.emulateMedia({ colorScheme: "light" });
      await translateOver(
        page,
        passage,
        2,
        "猫が二度振り向く。",
        `retranslate-over-videos-light-${width}`,
      );
    });
  }
});

test("every other window opens in front of the videos, and closes on Escape", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/");
  await addLabel(page, "解説");
  await tab(page, "未分類").click();
  await order(page, "一本目の動画");
  await order(page, "二本目の動画");
  await order(page, "三本目の動画");
  await addTakeOf(page, "二本目の動画");
  for (const n of [0, 1, 2]) {
    await unfold(cards(page).nth(n));
  }

  const first = slot(page, "開始画").getByRole("button");
  const add = page.getByRole("button", { name: "ラベルを足す" });
  const move = cards(page).nth(1).getByRole("button", { name: "ラベルを移す" });
  const remove = cards(page).nth(1).getByRole("button", { name: "消す" });
  const menuButton = page.getByRole("button", { name: "メニュー" });
  // `back` is where the focus goes when the window is closed: what opened it
  const windows: { name: string; open: () => Promise<void>; back: Locator }[] =
    [
      { name: "開始画を選ぶ", open: () => first.click(), back: first },
      { name: "ラベルを足す", open: () => add.click(), back: add },
      { name: "ラベルを移す", open: () => move.click(), back: move },
      { name: "動画を消す", open: () => remove.click(), back: remove },
      {
        name: "候補 2 を本採用",
        open: async () => {
          await menuOf(cards(page).nth(1), 2);
          await takeItem(page, "本採用").click();
        },
        back: takePill(cards(page).nth(1), 2),
      },
      {
        name: "テーマ設定",
        open: async () => {
          await menuButton.click();
          await page.getByRole("button", { name: "テーマ設定" }).click();
        },
        back: menuButton,
      },
    ];
  for (const { name, open, back } of windows) {
    await open();
    const dialog = page.getByRole("dialog", { name });
    await expect(dialog).toBeVisible();
    await videoBehind(page, 1, dialog);
    expect(await under(dialog), name).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(back, name).toBeFocused();
  }
  await expect(cards(page)).toHaveCount(3);
  await expect(takeList(cards(page).nth(1)).getByRole("radio")).toHaveCount(2);
});

test("a video is put under another label from its card", async ({ page }) => {
  await page.goto("/");
  await addLabel(page, "解説");
  await addLabel(page, "別室", "R18");
  await tab(page, "未分類").click();
  await order(page, "猫が窓の外を見る");

  await unfold(cards(page).last());
  const label = cards(page)
    .last()
    .getByRole("button", { name: "ラベルを移す" });
  await label.click();
  const dialog = page.getByRole("dialog", { name: "ラベルを移す" });
  await expect(dialog.getByRole("button")).toHaveText(["", "解説", "別室 R18"]);
  await shot(page, "move", true);
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(label).toBeFocused();

  await label.click();
  await dialog.getByRole("button", { name: "別室 R18" }).click();
  await expect(dialog).toBeHidden();
  await expect(cards(page)).toHaveCount(0);
  // no card is left in its place: the words of the form
  await expect(words(page)).toBeFocused();
  await tab(page, "別室 R18").click();
  await expect(cards(page).last()).toContainText("猫が窓の外を見る");
  await expect(cards(page).last().locator("video")).toBeVisible();
  await expect
    .poll(() =>
      cards(page)
        .last()
        .locator("video")
        .evaluate((video: HTMLVideoElement) => video.readyState),
    )
    .toBeGreaterThanOrEqual(1);
});

test("the videos of a label are put in another order with the mouse, and stay so", async ({
  page,
}) => {
  await page.goto("/");
  await order(page, "一本目");
  await order(page, "二本目");
  await order(page, "三本目");
  expect(await listed(page)).toEqual(["一本目", "二本目", "三本目"]);
  await expect(cards(page).last()).toBeInViewport();
  // which is joined first can be read off the grips
  for (const n of [0, 1, 2]) {
    await expect(grip(page, n)).toHaveAccessibleName(
      `${n + 1} 本目。順番を入れ替える`,
    );
    await expect(grip(page, n)).toHaveText(String(n + 1));
  }

  // the third is taken by its grip and dropped before the first; the first, open, is a
  // row while it is held
  await unfold(cards(page).nth(0));
  await expect(cards(page).nth(0).locator("video")).toHaveAttribute("controls");
  await take(page, 2);
  await expect(cards(page).nth(0).locator("video")).not.toHaveAttribute(
    "controls",
  );
  const heights = await cards(page).evaluateAll((rows) =>
    rows.map((row) => row.getBoundingClientRect().height),
  );
  expect(Math.max(...heights), "the rows are short while one is held").toBe(64);
  await expect(mark(page)).toBeHidden();
  await over(page, 0, "upper");
  await expect(mark(page)).toBeVisible();
  const line = (await mark(page).boundingBox())!;
  const first = (await cards(page).nth(0).boundingBox())!;
  expect(line.y, "the line is before the first row").toBeLessThan(first.y);
  await shot(page, "sorting", true);
  const saved = page.waitForResponse(
    (response) =>
      response.url().endsWith("/api/labels/default/order") &&
      response.request().method() === "PUT",
  );
  await page.mouse.up();
  expect((await saved).status()).toBe(200);

  await expect.poll(() => listed(page)).toEqual(["三本目", "一本目", "二本目"]);
  await expect(grip(page, 0)).toHaveText("1");
  await expect(cards(page).nth(0)).toContainText("三本目");
  await expect(cards(page).nth(0)).toBeInViewport();
  await expect(cards(page).nth(1).locator("video")).toHaveAttribute("controls");
  await expect(cards(page).nth(0).locator("video")).not.toHaveAttribute(
    "controls",
  );
  expect(await kept(page)).toEqual(["三本目", "一本目", "二本目"]);
  await shot(page, "sorted");

  // a row dropped below the middle of another goes after it
  await take(page, 0);
  await over(page, 1, "lower");
  await page.mouse.up();
  await expect.poll(() => listed(page)).toEqual(["一本目", "三本目", "二本目"]);

  // the page is as tall with a card in hand as without, wherever the grip is taken
  const height = () =>
    page.evaluate(() => document.documentElement.scrollHeight);
  const tall = await height();
  await take(page, 2, 100, -12);
  expect(await height()).toBe(tall);
  await page.keyboard.press("Escape");
  await page.mouse.up();
  await expect.poll(() => listed(page)).toEqual(["一本目", "三本目", "二本目"]);

  await page.reload();
  await expect.poll(() => listed(page)).toEqual(["一本目", "三本目", "二本目"]);
  // a new video goes last
  await order(page, "四本目");
  expect(await listed(page)).toEqual(["一本目", "三本目", "二本目", "四本目"]);
  await expect(grip(page, 3)).toHaveText("4");
});

test("a drag that is given up, or not kept, leaves the order as it was", async ({
  page,
}) => {
  await page.goto("/");
  await order(page, "一本目");
  await order(page, "二本目");

  // Escape gives the drag up
  await take(page, 1);
  await over(page, 0, "upper");
  await expect(mark(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(mark(page)).toBeHidden();
  await expect(cards(page).nth(1)).not.toHaveClass(/held/);
  await page.mouse.up();
  expect(await listed(page)).toEqual(["一本目", "二本目"]);
  // so does a drop where the row already is
  await take(page, 1);
  await page.mouse.up();
  expect(await listed(page)).toEqual(["一本目", "二本目"]);
  expect(await kept(page)).toEqual(["一本目", "二本目"]);

  // the server does not take the new order: the page says so and shows the order that is kept
  await page.route("**/api/labels/default/order", (route) => route.abort());
  await take(page, 1);
  await over(page, 0, "upper");
  await page.mouse.up();
  await expect(page.getByRole("alert")).toContainText(
    "順番を保存できませんでした",
  );
  await expect.poll(() => listed(page)).toEqual(["一本目", "二本目"]);
  // with the keyboard, far down the list: the word of it is in sight, and so is the grip
  await grip(page, 1).focus();
  await page.keyboard.press("ArrowUp");
  await expect(page.getByRole("alert")).toBeInViewport();
  await expect.poll(() => listed(page)).toEqual(["一本目", "二本目"]);
  await expect(grip(page, 1)).toBeFocused();
  await page.unroute("**/api/labels/default/order");
  await take(page, 1);
  await over(page, 0, "upper");
  await page.mouse.up();
  await expect.poll(() => listed(page)).toEqual(["二本目", "一本目"]);
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("the order is changed with the keyboard", async ({ page }) => {
  set("comfy_error");
  await page.goto("/");
  await words(page).fill("作れなかった物");
  await make(page).click();
  await expect(cards(page).last().getByRole("status")).toHaveText(
    "ComfyUI で動画を作れませんでした",
  );
  clear("comfy_error");
  await order(page, "一本目");
  await order(page, "二本目");
  // a job without a video has a grip and no number: it is not joined
  await expect(grip(page, 0)).toHaveAccessibleName("順番を入れ替える");
  await expect(grip(page, 1)).toHaveAccessibleName("1 本目。順番を入れ替える");

  await grip(page, 2).focus();
  await page.keyboard.press("ArrowUp");
  await expect
    .poll(() => listed(page))
    .toEqual(["作れなかった物", "二本目", "一本目"]);
  await expect(grip(page, 1)).toBeFocused();
  await expect(grip(page, 1)).toHaveAccessibleName("1 本目。順番を入れ替える");
  await expect(page.getByText("2 番目へ移しました（全 3 件）")).toBeAttached();
  await page.keyboard.press("ArrowUp");
  await expect(grip(page, 0)).toBeFocused();
  await expect
    .poll(() => listed(page))
    .toEqual(["二本目", "作れなかった物", "一本目"]);
  // at the top there is nowhere further to go
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await expect(grip(page, 2)).toBeFocused();
  await expect
    .poll(() => listed(page))
    .toEqual(["作れなかった物", "一本目", "二本目"]);
  await expect
    .poll(() => kept(page))
    .toEqual(["作れなかった物", "一本目", "二本目"]);

  // the other things on a card are still reached by the keyboard, after the grip: its row,
  // and once it is open its video
  await page.keyboard.press("Tab");
  await expect(opener(cards(page).nth(2))).toBeFocused();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Tab");
  await expect(cards(page).nth(2).locator("video")).toBeFocused();
});

test("orders made in quick succession reach the server one after the other", async ({
  page,
  request,
}) => {
  await request.post("/api/labels", { data: { name: "解説" } });
  await page.goto("/");
  await order(page, "一本目");
  await order(page, "二本目");
  await order(page, "三本目");
  // the first new order is held on its way; a second one is made meanwhile
  let puts = 0;
  let free = () => {};
  const held = new Promise<void>((resolve) => (free = resolve));
  await page.route("**/api/labels/default/order", async (route) => {
    puts += 1;
    if (puts === 1) {
      await held;
    }
    await route.continue();
  });
  await grip(page, 2).focus();
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowUp");
  await expect.poll(() => listed(page)).toEqual(["三本目", "一本目", "二本目"]);
  // another tab is read meanwhile: it does not wait for the order
  await tab(page, "解説").click();
  await expect(page.getByRole("tabpanel", { name: "解説" })).toHaveAttribute(
    "data-state",
    "success",
  );
  free();
  await expect.poll(() => kept(page)).toEqual(["三本目", "一本目", "二本目"]);
  expect(puts, "the second order waited for the first").toBe(2);
  await tab(page, "未分類").click();
  await expect.poll(() => listed(page)).toEqual(["三本目", "一本目", "二本目"]);
});

test("a page that comes back into sight reads the order again at once", async ({
  page,
  request,
}) => {
  await page.goto("/");
  await order(page, "一本目");
  await order(page, "二本目");
  // from here the page does not read the list by itself: its clock stands still
  await page.clock.install();
  const list = await request.get("/api/jobs?label=default");
  const ids = ((await list.json()) as Listed).jobs.map((job) => job.id);
  // another page puts the videos in another order
  await request.put("/api/labels/default/order", {
    data: { jobs: [ids[1], ids[0]] },
  });
  await page.evaluate(() =>
    document.dispatchEvent(new Event("visibilitychange")),
  );
  await expect.poll(() => listed(page)).toEqual(["二本目", "一本目"]);
});

test("a card held at the edge of the window scrolls the list, and no further than it reaches", async ({
  page,
  request,
}) => {
  set("hold");
  const made: string[] = [];
  for (let n = 1; n <= 14; n += 1) {
    made.push(`${n} 本目`);
    await request.post("/api/jobs", {
      multipart: { instruction: `${n} 本目` },
    });
  }
  await page.goto("/");
  await expect(cards(page)).toHaveCount(14);
  const header = (await page.locator("header").boundingBox())!;
  const bottom = page.viewportSize()!.height;

  // held at the lower edge: the list scrolls to its end, and stays in sight there
  await take(page, 0, 200);
  await expect(cards(page).last()).not.toBeInViewport();
  await page.mouse.move(30, bottom - 10, { steps: 3 });
  await expect(cards(page).last()).toBeInViewport();
  await page.waitForTimeout(1500);
  await expect(cards(page).last()).toBeInViewport({ ratio: 1 });
  await expect(mark(page)).toBeInViewport();
  await page.mouse.up();
  await expect.poll(() => listed(page)).toEqual([...made.slice(1), made[0]]);

  // and at the upper edge: the line before the first row is not under the header
  await take(page, 13, 400);
  await page.mouse.move(30, header.height + 10, { steps: 3 });
  await expect(cards(page).first()).toBeInViewport();
  await page.waitForTimeout(1500);
  await expect(cards(page).first()).toBeInViewport({ ratio: 1 });
  const line = (await mark(page).boundingBox())!;
  expect(line.y).toBeGreaterThanOrEqual(header.height);
  await page.mouse.up();
  await expect.poll(() => listed(page)).toEqual(made);
});

test("on a low window the words of the form come into sight and keep their height", async ({
  page,
}) => {
  await page.setViewportSize({ width: 400, height: 500 });
  await page.goto("/");
  await order(page, "一本目");
  await order(page, "二本目");
  await unfold(cards(page).nth(0));
  await unfold(cards(page).nth(1));
  const header = (await page.locator("header").boundingBox())!;
  const edit = (n: number) =>
    cards(page).nth(n).getByRole("button", { name: "直して作る" });
  /** Where the words begin and end, once the page has come to rest. */
  const shown = async () => {
    let last = -1;
    await expect
      .poll(async () => {
        const y = (await words(page).boundingBox())!.y;
        const still = y === last;
        last = y;
        return still;
      })
      .toBe(true);
    const box = (await words(page).boundingBox())!;
    return { top: box.y, bottom: box.y + box.height };
  };

  // one narrow column: the form is far up the page when a video down the list is put back
  await edit(1).click();
  await expect(words(page)).toBeFocused();
  let at = await shown();
  expect(at.top, "not under the header").toBeGreaterThanOrEqual(header.height);
  expect(at.bottom).toBeLessThanOrEqual(500);

  // two columns on a wide, low window: the form scrolls in itself, its words as tall as ever
  const tall = at.bottom - at.top;
  await page.setViewportSize({ width: 1280, height: 420 });
  await page.getByText("詳しい設定").click();
  at = await shown();
  expect(at.bottom - at.top).toBe(tall);
  await page
    .locator("form")
    .evaluate((form) => (form.scrollTop = form.scrollHeight));
  await expect(words(page)).not.toBeInViewport({ ratio: 1 });
  await edit(0).click();
  at = await shown();
  expect(at.top).toBeGreaterThanOrEqual(header.height);
  expect(at.bottom).toBeLessThanOrEqual(420);
  await make(page).scrollIntoViewIfNeeded();
  await expect(make(page)).toBeInViewport({ ratio: 1 });
});

test("a change that fails after its tab was left is still said", async ({
  page,
  request,
}) => {
  await request.post("/api/labels", { data: { name: "解説" } });
  await page.goto("/");
  await order(page, "一本目");
  await order(page, "二本目");
  // the server does not answer until the other tab is open, and then fails
  let free = () => {};
  const held = new Promise<void>((resolve) => (free = resolve));
  await page.route("**/api/labels/default/order", async (route) => {
    if (route.request().method() !== "PUT") {
      return route.continue();
    }
    await held;
    return route.abort();
  });
  await grip(page, 1).focus();
  await page.keyboard.press("ArrowUp");
  await tab(page, "解説").click();
  await expect(page.getByRole("tabpanel", { name: "解説" })).toHaveAttribute(
    "data-state",
    "success",
  );
  await expect(page.getByRole("alert")).toHaveCount(0);
  free();
  await expect(page.getByRole("alert")).toHaveText(
    "順番を保存できませんでした。もう一度入れ替えてください",
  );
  // back under the first tab the list is as the server has it
  await tab(page, "未分類").click();
  await expect.poll(() => listed(page)).toEqual(["一本目", "二本目"]);
});

/** Three videos, the first, the second and the third. */
const threeInARow = ordered("一本目", "二本目", "三本目");

test("the videos to be joined carry no mark between them, folded, open and playing @scene", async ({
  page,
}) => {
  // each step has the time a test has
  test.setTimeout(8 * 30_000);
  await onScene(page, "joins", threeInARow, fresh);
  for (const theme of ["dark", "light"] as const) {
    for (const width of [1280, 800, 400, 320]) {
      await test.step(`${theme}, ${width}px`, async () => {
        await page.emulateMedia({ colorScheme: theme });
        await page.setViewportSize({ width, height: 800 });
        await page.goto("/");
        await expect(cards(page).locator("video")).toHaveCount(3);
        /** The names of the buttons on the page that say something of stopping. */
        const stopping = () =>
          page
            .getByRole("button", { name: /止/ })
            .evaluateAll((all) =>
              all.map(
                (button) =>
                  button.getAttribute("aria-label") ??
                  button.textContent?.trim() ??
                  "",
              ),
            );
        // folded: the grip, the row and its chevron, and nothing between the videos
        for (const n of [0, 1, 2]) {
          await expect(grip(page, n)).toHaveAccessibleName(
            `${n + 1} 本目。順番を入れ替える`,
          );
          await expect(cards(page).nth(n).locator(".marks button")).toHaveCount(
            0,
          );
        }
        expect(await stopping()).toEqual([]);
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `joins-folded-${theme}-${width}`);
        // open
        await unfold(cards(page).nth(0));
        expect(await stopping()).toEqual([]);
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `joins-opened-${theme}-${width}`);
        // playing: the button of the player that stops it is the one
        await play(page);
        await expect(player(page)).toHaveAttribute("data-state", "playing");
        expect(await stopping()).toEqual(["一時停止"]);
        for (const n of [0, 1, 2]) {
          await expect(cards(page).nth(n).locator(".marks button")).toHaveCount(
            1,
          );
          await expect(fromMark(page, n)).toBeVisible();
        }
        await player(page).getByRole("button", { name: "一時停止" }).click();
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `joins-player-${theme}-${width}`);
      });
    }
  }
});

test("the prompt and the window that translates it fit @scene", async ({
  page,
}) => {
  // each step has the time a test has
  test.setTimeout(6 * 30_000);
  await onScene(page, "empty", nothing, fresh);
  for (const theme of ["dark", "light"] as const) {
    for (const width of [1280, 400, 320]) {
      await test.step(`${theme}, ${width}px`, async () => {
        // the step before made a video
        await rewind(page, "empty");
        const long =
          "キーボードを打っていた彼女が、足先で床を軽く蹴って椅子ごと20cmほど下がり、もう一度蹴って椅子を回してこちらへ向き直り、控えめに微笑んで「お疲れ様です」と言う";
        await page.emulateMedia({ colorScheme: theme });
        await page.setViewportSize({ width, height: 800 });
        await page.goto("/");
        await model(page).selectOption(MODEL_B);
        /** Where the model and the main button stand, and that they stand in one row, the model at the left. */
        const row = async () => {
          const select = (await model(page).boundingBox())!;
          const button = (await make(page).boundingBox())!;
          expect(select.x).toBeGreaterThanOrEqual(0);
          expect(select.x + select.width).toBeLessThanOrEqual(button.x);
          expect(button.x + button.width).toBeLessThanOrEqual(width);
          expect(
            Math.abs(
              select.y + select.height / 2 - (button.y + button.height / 2),
            ),
          ).toBeLessThan(2);
          return { select, button };
        };
        const before = await row();
        await shot(page, `form-${theme}-${width}`);

        // the switch on, a long prompt written, and what the LLM left out told
        set("llm_forgets", "控えめに微笑んで");
        set("llm_deaf");
        await words(page).fill(long.repeat(2));
        await switchEditing(page);
        await write(page).click();
        await expect(prompt(page)).toHaveValue(/Timeline:/);
        await expect(
          page.getByText(/^prompt に入らなかった部分/),
        ).toBeVisible();
        await page.getByText("書かれた手順を日本語で読む").click();
        await page.getByText("8 秒", { exact: true }).click();
        await expect(
          page.getByText(
            "指示や絵を変えた分は、書かせ直すと prompt に入ります",
          ),
        ).toBeVisible();
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        for (const button of [write(page), again(page)]) {
          const at = (await button.boundingBox())!;
          expect(at.x).toBeGreaterThanOrEqual(0);
          expect(at.x + at.width).toBeLessThanOrEqual(width);
        }
        // the model and the main button are where they were, one row further down
        const after = await row();
        expect(after.select.x).toBe(before.select.x);
        expect(after.select.width).toBe(before.select.width);
        expect(after.button.x).toBe(before.button.x);
        expect(after.button.width).toBe(before.button.width);
        await shot(page, `prompt-${theme}-${width}`);

        // the window over it: a long passage read, and written anew
        await caretOn(page, 0, 3);
        await again(page).click();
        await expect(japanese(page)).toHaveValue(/^訳: A video of: /);
        await japanese(page).fill(long);
        await toEnglish(page).click();
        await expect(replace(page)).toBeFocused();
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        const dialog = (await retranslate(page).boundingBox())!;
        expect(dialog.x).toBeGreaterThanOrEqual(0);
        expect(dialog.x + dialog.width).toBeLessThanOrEqual(width);
        expect(dialog.y).toBeGreaterThanOrEqual(0);
        expect(dialog.y + dialog.height).toBeLessThanOrEqual(800);
        for (const button of [toEnglish(page), replace(page)]) {
          const at = (await button.boundingBox())!;
          expect(at.x).toBeGreaterThanOrEqual(dialog.x);
          expect(at.x + at.width).toBeLessThanOrEqual(dialog.x + dialog.width);
        }
        await shot(page, `retranslate-${theme}-${width}`, true);
        await replace(page).click();
        await expect(retranslate(page)).toBeHidden();
        expect(await overflow(page)).toBeLessThanOrEqual(0);

        // the question before a changed prompt is written over
        await write(page).click();
        await expect(
          page.getByRole("dialog", { name: "prompt を書き直す" }),
        ).toBeVisible();
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `prompt-rewrite-${theme}-${width}`, true);
        await page.keyboard.press("Escape");

        // made: the card of a job that came with its prompt fits as the others do
        await make(page).click();
        await expect(cards(page).last()).toHaveAttribute("data-phase", "done");
        await unfold(cards(page).last());
        await cards(page).last().getByText("詳しく").click();
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `prompt-made-${theme}-${width}`);
      });
    }
  }
});

test.describe("with a finger", () => {
  test.use({ hasTouch: true, viewport: { width: 400, height: 800 } });

  test("a card is taken by its grip and dropped at another place", async ({
    page,
  }) => {
    await page.goto("/");
    await order(page, "一本目");
    await order(page, "二本目");
    const taken = grip(page, 1);
    await taken.evaluate((button) => {
      window.scrollBy(0, button.getBoundingClientRect().top - 400);
    });
    const box = (await taken.boundingBox())!;
    const finger = await page.context().newCDPSession(page);
    const touch = (type: string, x: number, y: number) =>
      finger.send("Input.dispatchTouchEvent", {
        type: type as "touchStart",
        touchPoints: type === "touchEnd" ? [] : [{ x, y }],
      });
    const x = box.x + box.width / 2;
    const before = await page.evaluate(() => window.scrollY);
    await touch("touchStart", x, box.y + 12);
    await touch("touchMove", x, box.y + 20);
    await touch("touchMove", x, box.y + 28);
    await expect(cards(page).nth(1)).toHaveClass(/held/);
    expect(
      await page.evaluate(() => window.scrollY),
      "the finger on the grip does not scroll the page",
    ).toBe(before);
    const first = (await cards(page).nth(0).boundingBox())!;
    await touch("touchMove", x, first.y + 30);
    await touch("touchMove", x, first.y + 10);
    await expect(mark(page)).toBeVisible();
    await touch("touchEnd", 0, 0);
    await expect.poll(() => listed(page)).toEqual(["二本目", "一本目"]);
    expect(await kept(page)).toEqual(["二本目", "一本目"]);
  });
});

test("the menu of a tab renames the label, makes it R18 or not, and deletes it", async ({
  page,
}) => {
  await page.goto("/");
  await addLabel(page, "解説");
  await order(page, "猫が窓の外を見る");

  // right click: another name
  await tab(page, "解説").click({ button: "right" });
  await expect(menu(page).getByRole("menuitem")).toHaveText([
    /^動画をつなぐ/,
    "名前を変える",
    "R18 にする",
    /^消す/,
  ]);
  await expect(
    menu(page).getByRole("menuitem", { name: /depot に書き出す/ }),
  ).toHaveCount(0);
  await shot(page, "menu", true);
  await menu(page).getByRole("menuitem", { name: "名前を変える" }).click();
  const rename = page.getByRole("dialog", { name: "名前を変える" });
  await expect(rename.getByRole("textbox")).toHaveValue("解説");
  await rename.getByRole("textbox").fill("未分類");
  await rename.getByRole("button", { name: "変える" }).click();
  await expect(rename.getByRole("alert")).toHaveText(
    "同じ名前のラベルがあります",
  );
  await rename.getByRole("textbox").fill("講座");
  await page.keyboard.press("Enter");
  await expect(rename).toBeHidden();
  await expect(tab(page, "講座")).toBeFocused();

  // the keyboard: R18, at once
  await page.keyboard.press("Shift+F10");
  await expect(menu(page).getByRole("menuitem").first()).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await expect(
    menu(page).getByRole("menuitem", { name: "R18 にする" }),
  ).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(tab(page, "講座 R18")).toBeFocused();

  // a label with videos is not deleted, and the menu says why
  await page.keyboard.press("ContextMenu");
  const remove = menu(page).getByRole("menuitem", { name: "消す" });
  await expect(remove).toHaveAttribute("aria-disabled", "true");
  await expect(remove).toContainText("動画が残っています");
  // pressing it all the same does nothing
  await remove.click({ force: true });
  await expect(menu(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(menu(page)).toBeHidden();
  await expect(tab(page, "講座 R18")).toBeFocused();

  // back to an ordinary label: asked first, because its videos show everywhere again
  await tab(page, "講座 R18").click({ button: "right" });
  await menu(page)
    .getByRole("menuitem", { name: "普通のラベルにする" })
    .click();
  const open = page.getByRole("dialog", { name: "普通のラベルにする" });
  await expect(open.getByRole("button", { name: "やめる" })).toBeFocused();
  await open.getByRole("button", { name: "普通にする" }).click();
  await expect(open).toBeHidden();
  await expect(tab(page, "講座")).toBeVisible();

  // emptied, it is deleted, and the default label takes its place
  await unfold(cards(page).last());
  await cards(page).last().getByRole("button", { name: "消す" }).click();
  await page
    .getByRole("dialog", { name: "動画を消す" })
    .getByRole("button", { name: "消す" })
    .click();
  await expect(cards(page)).toHaveCount(0);
  await tab(page, "講座").click({ button: "right" });
  await menu(page).getByRole("menuitem", { name: "消す" }).click();
  await expect(tab(page, "講座")).toHaveCount(0);
  await expect(tab(page, "未分類")).toHaveAttribute("aria-selected", "true");

  // the default label is played and renamed, and nothing else
  await tab(page, "未分類").click({ button: "right" });
  await expect(menu(page).getByRole("menuitem")).toHaveText([
    /^動画をつなぐ/,
    "名前を変える",
  ]);
});

test("the menu of a tab joins the label's videos, which the player writes to the depot", async ({
  page,
}) => {
  await page.goto("/");
  await addLabel(page, "解説");
  // nothing to join yet: the item is there and says why it cannot be chosen
  await tab(page, "解説").click({ button: "right" });
  await expect(previewItem(page)).toHaveAttribute("aria-disabled", "true");
  await expect(previewItem(page)).toContainText("出来た動画がありません");
  await page.keyboard.press("Escape");
  await expect(exportRow(page)).toHaveCount(0);

  await order(page, "猫が窓の外を見る");
  // the video is there: so is the item, without waiting for the labels to be read again
  await tab(page, "解説").click({ button: "right" });
  await expect(previewItem(page)).not.toHaveAttribute("aria-disabled", {
    timeout: 1500,
  });
  await page.keyboard.press("Escape");
  await order(page, "猫がこちらを向く");
  // joined from another tab: the label's tab opens, and the player writes its videos out
  // and shows how it goes
  await tab(page, "未分類").click();
  set("depot_hold");
  await play(page, "解説");
  await expect(tab(page, "解説")).toHaveAttribute("aria-selected", "true");
  await expect(cards(page)).toHaveCount(2, { timeout: 1000 });
  await exportButton(page).click();
  await expect(player(page)).toHaveCount(0);
  await expect(exportRow(page).getByRole("status")).toHaveText(
    "depot へ送っています",
  );
  await expect(exportRow(page).getByRole("button")).toHaveCount(0);
  await shot(page, "export-sending");
  // asked once more while it is under way: no second one begins
  await play(page, "解説");
  await exportButton(page).click();
  await expect(exportRow(page).getByRole("status")).toHaveText(
    "depot へ送っています",
  );

  clear("depot_hold");
  await expect(exportRow(page).getByRole("status")).toHaveText(
    "書き出しました",
  );
  const sent = depotPuts();
  expect(sent).toHaveLength(1);
  expect(sent[0]).toMatch(
    /^\/api\/files\/video-desk\/解説-\d{8}-\d{6}\.mp4\?label=解説$/,
  );
  const name = sent[0].split("?")[0].split("/").pop() ?? "";
  const link = exportRow(page).getByRole("link", { name: "depot で見る" });
  expect(decodeURIComponent((await link.getAttribute("href")) ?? "")).toMatch(
    new RegExp(`^http://127\\.0\\.0\\.1:\\d+/view/video-desk/${name}$`),
  );
  await shot(page, "export-done");

  // the result stays until it is put away
  await page.reload();
  await expect(exportRow(page).getByRole("status")).toHaveText(
    "書き出しました",
  );
  await tab(page, "未分類").click();
  await expect(cards(page)).toHaveCount(0);
  await expect(exportRow(page)).toHaveCount(0);
  await tab(page, "解説").click();
  await exportRow(page).getByRole("button", { name: "閉じる" }).click();
  await expect(exportRow(page)).toHaveCount(0);
  await page.reload();
  await expect(cards(page)).toHaveCount(2);
  await expect(exportRow(page)).toHaveCount(0);
});

test("a failed export says where it stopped and is tried again; an R18 label goes into the depot's zone", async ({
  page,
}) => {
  await page.goto("/");
  await addLabel(page, "別室", "R18");
  await order(page, "猫が眠る");

  // with the keyboard alone: the menu joins the videos, and the player writes them out
  set("depot_label_refused");
  await tab(page, "別室 R18").focus();
  await page.keyboard.press("Shift+F10");
  await expect(previewItem(page)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(
    player(page).getByRole("button", { name: "一時停止" }),
  ).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await expect(exportButton(page)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(exportRow(page).getByRole("status")).toHaveText(
    "depot のラベルを R18 にできませんでした",
  );
  await exportRow(page).getByText("詳しく").click();
  await expect(exportRow(page)).toContainText("HTTP 500");
  await shot(page, "export-failed");
  expect(depotPuts()).toEqual(["/api/labels/別室"]);

  clear("depot_label_refused");
  await exportRow(page)
    .getByRole("button", { name: "もう一度書き出す" })
    .click();
  await expect(exportRow(page).getByRole("status")).toHaveText(
    "書き出しました",
  );
  const sent = depotPuts();
  expect(sent.slice(0, 3)).toEqual([
    "/api/labels/別室",
    "/api/labels/別室",
    expect.stringMatching(
      /^\/api\/files\/video-desk\/r18\/別室-\d{8}-\d{6}\.mp4\?label=別室&zone=r18$/,
    ),
  ]);
  expect(sent).toHaveLength(3);
  await expect(
    exportRow(page).getByRole("link", { name: "depot で見る" }),
  ).toHaveAttribute("href", /\/view\/video-desk\/r18\//);
});

/** What the page says, under the open tab, about making the depot's label R18 with its label. */
const zoningRow = (page: Page) =>
  page.getByRole("group", { name: "depot のラベル" });

/** Whether the stand-in for the depot holds its label `name` as an R18 one; `undefined` when it has no such label. */
function depotR18(name: string): boolean | undefined {
  const file = join(ROOT, "depot_catalog.json");
  if (!existsSync(file)) {
    return undefined;
  }
  const known = JSON.parse(readFileSync(file, "utf8")) as {
    labels: Record<string, boolean>;
  };
  return known.labels[name];
}

/** Puts an ordinary label in the stand-in for the depot, as one that videos were written to. */
function inDepot(name: string) {
  writeFileSync(
    join(ROOT, "depot_catalog.json"),
    JSON.stringify({ labels: { [name]: false }, items: [] }),
  );
}

test("a label made R18 has the depot make its label of the name R18, and says so while it asks", async ({
  page,
}) => {
  await page.goto("/");
  await addLabel(page, "講座");
  await order(page, "猫が窓の外を見る");
  inDepot("講座");
  // the depot does not answer for a while
  set("depot_labels_hold");
  await tab(page, "講座").click({ button: "right" });
  await menu(page).getByRole("menuitem", { name: "R18 にする" }).click();
  await expect(zoningRow(page).getByRole("status")).toHaveText(
    "depot のラベルを R18 にしています",
  );
  await expect(zoningRow(page).locator(".spinner")).toBeVisible();
  await expect(tab(page, "講座 R18")).toBeVisible();
  await shot(page, "zoning-asking");
  clear("depot_labels_hold");
  await expect(zoningRow(page)).toHaveCount(0);
  expect(depotR18("講座")).toBe(true);
  expect(depotPuts()).toEqual(["/api/labels/講座"]);
  await expect(tab(page, "講座 R18")).toBeVisible();
});

test("a depot that does not make the label R18 is told on the tab and under it, and is asked again", async ({
  page,
}) => {
  await page.goto("/");
  await addLabel(page, "講座");
  await order(page, "猫が窓の外を見る");
  await addLabel(page, "別の棚");
  inDepot("講座");
  set("depot_label_refused");
  // made R18 from the menu of a tab that is not open
  await tab(page, "講座").click({ button: "right" });
  await menu(page).getByRole("menuitem", { name: "R18 にする" }).click();
  await expect(tab(page, "別の棚")).toHaveAttribute("aria-selected", "true");
  const warned = tab(page, "講座 R18 depot のラベルを R18 にできていません");
  await expect(warned).toBeVisible({ timeout: 10_000 });
  await expect(zoningRow(page)).toHaveCount(0);
  await warned.click();
  await expect(zoningRow(page).getByRole("status")).toHaveText(
    "depot のラベルを R18 にできていません。やり直しています",
  );
  await zoningRow(page).getByText("詳しく").click();
  await expect(zoningRow(page)).toContainText("HTTP 500");
  await expect(cards(page)).toHaveCount(1);
  for (const theme of ["dark", "light"] as const) {
    for (const width of [1280, 800, 400, 320]) {
      await page.emulateMedia({ colorScheme: theme });
      await page.setViewportSize({ width, height: 800 });
      expect(await overflow(page)).toBeLessThanOrEqual(0);
      const row = (await zoningRow(page).boundingBox())!;
      expect(row.x).toBeGreaterThanOrEqual(0);
      expect(row.x + row.width).toBeLessThanOrEqual(width);
      await shot(page, `zoning-failed-${theme}-${width}`);
    }
  }
  // the depot answers again: the label is made R18 there without a word from the user
  clear("depot_label_refused");
  await expect(zoningRow(page)).toHaveCount(0, { timeout: 40_000 });
  await expect(tab(page, "講座 R18")).toBeVisible();
  expect(depotR18("講座")).toBe(true);
});

test("without a depot or without ffmpeg the player says why nothing can be written, beside its button", async ({
  page,
}) => {
  await page.goto("/");
  await order(page, "猫が窓の外を見る");
  for (const [patch, why] of [
    [{ depot: false }, "depot の設定がありません"],
    [{ ffmpeg: false }, "サーバーに ffmpeg がありません"],
  ] as const) {
    await page.route("**/api/info", async (route) => {
      const response = await route.fetch();
      const info = (await response.json()) as Record<string, unknown>;
      await route.fulfill({ response, json: { ...info, ...patch } });
    });
    await page.goto("/");
    // the menu joins the videos all the same, and says nothing of the depot
    await tab(page, "未分類").click({ button: "right" });
    await expect(previewItem(page)).not.toHaveAttribute("aria-disabled");
    await expect(menu(page)).not.toContainText(why);
    await previewItem(page).click();
    await expect(player(page)).toHaveAttribute("data-state", "playing");
    await expect(exportButton(page)).toBeDisabled();
    const reason = player(page).getByText(why, { exact: true });
    await expect(reason).toBeVisible();
    // on the same line, just before the button
    const said = (await reason.boundingBox())!;
    const button = (await exportButton(page).boundingBox())!;
    expect(said.x + said.width).toBeLessThanOrEqual(button.x);
    expect(button.x - (said.x + said.width)).toBeLessThanOrEqual(16);
    expect(
      Math.abs(said.y + said.height / 2 - (button.y + button.height / 2)),
    ).toBeLessThanOrEqual(4);
    await exportButton(page).click({ force: true });
    await expect(player(page)).toBeVisible();
    // the page is as usual otherwise: this is no failure
    await expect(page.getByRole("alert")).toHaveCount(0);
    await expect(exportRow(page)).toHaveCount(0);
    await page.unroute("**/api/info");
  }
});

test("the tabs are worked with the keyboard and with a long press", async ({
  page,
}) => {
  await page.goto("/");
  await addLabel(page, "解説");
  await addLabel(page, "別室", "R18");
  await tab(page, "未分類").click();

  // arrows move along the tabs without opening them; Enter opens
  await page.keyboard.press("ArrowRight");
  await expect(tab(page, "解説")).toBeFocused();
  await page.keyboard.press("End");
  await expect(tab(page, "別室 R18")).toBeFocused();
  await expect(tab(page, "未分類")).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowRight");
  await expect(tab(page, "未分類")).toBeFocused();
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("Enter");
  await expect(tab(page, "別室 R18")).toHaveAttribute("aria-selected", "true");

  // a finger that rests on a tab opens its menu and does not open the tab
  const rested = tab(page, "解説");
  const box = (await rested.boundingBox()) ?? { x: 0, y: 0 };
  const finger = {
    pointerType: "touch",
    clientX: box.x + 8,
    clientY: box.y + 8,
    bubbles: true,
  };
  await rested.dispatchEvent("pointerdown", finger);
  await expect(menu(page)).toBeVisible();
  await rested.dispatchEvent("pointerup", finger);
  await rested.dispatchEvent("click");
  await expect(menu(page).getByRole("menuitem").nth(1)).toHaveText(
    "名前を変える",
  );
  await page.keyboard.press("Escape");
  await expect(rested).toHaveAttribute("aria-selected", "false");

  // one that moves on is scrolling the tabs
  await rested.dispatchEvent("pointerdown", finger);
  await rested.dispatchEvent("pointermove", { ...finger, clientX: box.x + 60 });
  await page.waitForTimeout(700);
  await expect(menu(page)).toBeHidden();
});

test("tabs that were moved by hand stay where they were put", async ({
  page,
  request,
}) => {
  for (const name of ["解説", "下書き", "保管", "資料", "練習"]) {
    await request.post("/api/labels", { data: { name } });
  }
  await page.clock.install();
  await page.setViewportSize({ width: 320, height: 800 });
  await page.goto("/");
  const strip = page.getByRole("tablist", { name: "ラベル" });
  // opening the last tab brings it into sight
  await tab(page, "練習").click();
  await expect
    .poll(() => strip.evaluate((row) => row.scrollLeft))
    .toBeGreaterThan(0);
  // the user looks back at the first tabs; the list is read again and again meanwhile
  await strip.evaluate((row) => (row.scrollLeft = 0));
  const read = page.waitForResponse("**/api/labels");
  await page.clock.runFor(7000);
  await read;
  await expect(cards(page)).toHaveCount(0);
  expect(await strip.evaluate((row) => row.scrollLeft)).toBe(0);
  await expect(tab(page, "練習")).toHaveAttribute("aria-selected", "true");
});

/** Five labels, one of them R18, and one with a long name. */
async function fiveLabels(page: Page) {
  for (const [name, r18] of [
    ["解説", false],
    ["長い名前のラベルを横に並べて確かめる", false],
    ["別室", true],
    ["下書き", false],
    ["保管", false],
  ] as const) {
    await page.request.post("/api/labels", { data: { name, r18 } });
  }
}

test("nothing spills sideways @scene", async ({ page }) => {
  // each step has the time a test has
  test.setTimeout(6 * 30_000);
  await onScene(page, "labels", fiveLabels, fresh);
  for (const theme of ["dark", "light"] as const) {
    for (const width of [1280, 400, 320]) {
      await test.step(`${theme}, ${width}px`, async () => {
        // the step before made videos and wrote them to the depot
        await rewind(page, "labels");
        await page.emulateMedia({ colorScheme: theme });
        await page.setViewportSize({ width, height: 800 });
        await page.goto("/");
        await expect(tab(page, "保管")).toBeVisible();
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        const long =
          "キーボードを打っていた彼女が、足先で床を軽く蹴って椅子ごと20cmほど下がり、もう一度蹴って椅子を回してこちらへ向き直り、控えめに微笑んで「お疲れ様です」と言う".repeat(
            2,
          );
        await words(page).fill(long);
        await slot(page, "開始画").getByRole("button").click();
        await page.getByRole("button", { name: "執務室" }).click();
        await slot(page, "設定画").getByRole("button").click();
        const refs = page.getByRole("dialog", { name: "設定画を選ぶ" });
        await stockTab(refs, "depot").click();
        await refs.getByRole("button", { name: "執務室" }).click();
        await refs.getByRole("button", { name: "threejs/other.png" }).click();
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `picker-many-${theme}-${width}`);
        await refs.getByRole("button", { name: "2 枚を入れる" }).click();
        // the shortest length, so that its card is among those measured, and the model
        // with the long name, in the form and on the card
        await page.getByText("1 秒", { exact: true }).click();
        await model(page).selectOption(MODEL_B);
        const select = (await model(page).boundingBox())!;
        expect(select.x).toBeGreaterThanOrEqual(0);
        expect(select.x + select.width).toBeLessThanOrEqual(width);
        await make(page).click();
        await expect(cards(page).last()).toHaveAttribute("data-phase", "done");
        await unfold(cards(page).last());
        await expect(cards(page).last()).toContainText("・1 秒");
        // two columns on a wide window, the videos on the left; one column on a narrow one
        const form = (await page.locator("form").boundingBox())!;
        const list = (await page
          .getByRole("list", { name: "作った動画" })
          .boundingBox())!;
        if (width >= 800) {
          expect(list.x + list.width).toBeLessThanOrEqual(form.x);
          expect(Math.abs(list.y - form.y)).toBeLessThan(8);
        } else {
          expect(form.y + form.height).toBeLessThanOrEqual(list.y);
          expect(list.x).toBeLessThan(16);
          expect(list.width).toBeGreaterThan(width - 32);
        }
        await cards(page)
          .last()
          .getByRole("button", { name: "コマを切り出す" })
          .click();
        await expect(
          cards(page).last().getByRole("group", { name: "コマを切り出す" }),
        ).toBeVisible();
        // another job: the same words once more would be another take of the first
        set("comfy_error");
        await words(page).fill(`${long}。`);
        await make(page).click();
        await expect(cards(page).last().getByRole("status")).toHaveText(
          "ComfyUI で動画を作れませんでした",
        );
        clear("comfy_error");
        for (const card of await cards(page).all()) {
          await unfold(card);
          await card.getByText("詳しく").click();
        }
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `all-${theme}-${width}`);
        // a card in hand: the rows are short and nothing spills
        await take(page, 1, 300);
        await over(page, 0, "upper");
        await expect(mark(page)).toBeVisible();
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `sorting-${theme}-${width}`, true);
        await page.keyboard.press("Escape");
        await page.mouse.up();
        if (width >= 800) {
          // the form stays in sight while the videos scroll
          await page.evaluate(() =>
            window.scrollTo(0, document.body.scrollHeight),
          );
          await expect(make(page)).toBeInViewport();
        }
        await page.evaluate(() => window.scrollTo(0, 0));
        await slot(page, "終了画").getByRole("button").click();
        await expect(page.getByRole("dialog")).toBeVisible();
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await page.keyboard.press("Escape");

        // the tabs and what opens from them
        await cards(page)
          .last()
          .getByRole("button", { name: "ラベルを移す" })
          .click();
        await expect(
          page.getByRole("dialog", { name: "ラベルを移す" }),
        ).toBeVisible();
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `move-${theme}-${width}`, true);
        await page.keyboard.press("Escape");
        await page.getByRole("button", { name: "ラベルを足す" }).click();
        await expect(
          page.getByRole("dialog", { name: "ラベルを足す" }),
        ).toBeVisible();
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `add-${theme}-${width}`, true);
        await page.keyboard.press("Escape");
        // the last tab is brought into view when it is open; its menu stays inside the window
        await tab(page, "保管").click();
        await tab(page, "保管").click({ button: "right" });
        const box = await menu(page).boundingBox();
        expect(box?.x).toBeGreaterThanOrEqual(0);
        expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(width);
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `tabs-${theme}-${width}`, true);
        await page.keyboard.press("Escape");

        // writing a label's videos to the depot: a failure with its reason, then the result
        await tab(page, "未分類").click();
        set("depot_full");
        await play(page);
        await exportButton(page).click();
        await expect(exportRow(page).getByRole("status")).toHaveText(
          "depot へ送れませんでした",
        );
        await exportRow(page).getByText("詳しく").click();
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `export-failed-${theme}-${width}`);
        clear("depot_full");
        await exportRow(page)
          .getByRole("button", { name: "もう一度書き出す" })
          .click();
        await expect(exportRow(page).getByRole("link")).toBeVisible();
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `export-done-${theme}-${width}`);
      });
    }
  }
});

// ---- playing the videos of a label one after the other ----

/** The colours the test videos are made of, as the screen shows them, and black. */
const COLOURS: Record<string, [number, number, number]> = {
  red: [255, 0, 0],
  yellow: [255, 255, 0],
  lime: [0, 255, 0],
  cyan: [0, 255, 255],
  blue: [0, 0, 255],
  magenta: [255, 0, 255],
  black: [0, 0, 0],
};

/**
 * Makes a test video under ROOT: its pictures are `early` up to its last quarter of a
 * second and `late` from then on, so that its last picture is told from its first and from
 * every other video. It is one second long and has sound, unless `pictures` says how many
 * pictures it has (24 a second): then it has none, and is exactly that long.
 */
function film(
  name: string,
  early: string,
  late: string,
  size = "160x96",
  pictures?: number,
) {
  if (existsSync(join(ROOT, name))) {
    return;
  }
  const colour = (c: string, n: number) =>
    `color=c=${c}:s=${size}:r=24:d=${(n / 24).toFixed(6)}`;
  const sound = pictures === undefined;
  execFileSync("ffmpeg", [
    ...["-nostdin", "-v", "error", "-y"],
    ...["-f", "lavfi", "-i", colour(early, (pictures ?? 24) - 6)],
    ...["-f", "lavfi", "-i", colour(late, 6)],
    ...(sound
      ? ["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=44100:duration=1"]
      : []),
    ...["-filter_complex", "[0:v][1:v]concat=n=2:v=1:a=0[v]", "-map", "[v]"],
    ...(sound ? ["-map", "2:a", "-c:a", "aac", "-shortest"] : []),
    ...["-c:v", "libx264", "-pix_fmt", "yuv420p", join(ROOT, name)],
  ]);
}

/** Orders three videos that are told apart on the screen: two wide ones and a tall one. */
const three = prep("three", async (page: Page) => {
  film("red.mp4", "red", "yellow");
  film("lime.mp4", "lime", "cyan");
  film("blue.mp4", "blue", "magenta", "96x160");
  for (const [name, text] of [
    ["red.mp4", "一本目の動画"],
    ["lime.mp4", "二本目の動画"],
    ["blue.mp4", "三本目の動画"],
  ]) {
    writeFileSync(join(ROOT, "sample"), name);
    await order(page, text);
  }
  clear("sample");
});

/** Opens the page on a copy of the scene of `three`, as three leaves it: its cards hold their videos. */
async function onThree(page: Page) {
  await onScene(page, "three", three, fresh);
}
const threeShown = (page: Page) =>
  expect(cards(page).locator("video")).toHaveCount(3);

/** How long the video of each card is, in seconds, as the browser reads it. */
async function lengths(page: Page): Promise<number[]> {
  await expect
    .poll(() =>
      cards(page)
        .locator("video")
        .evaluateAll((all: HTMLVideoElement[]) =>
          all.every((video) => video.duration > 0),
        ),
    )
    .toBe(true);
  return cards(page)
    .locator("video")
    .evaluateAll((all: HTMLVideoElement[]) =>
      all.map((video) => video.duration),
    );
}

/** Opens the menu of a tab and has its videos played one after the other. */
async function play(page: Page, name = "未分類") {
  await tab(page, name).click({ button: "right" });
  await previewItem(page).click();
  await expect(player(page)).toBeVisible();
}

interface Note {
  /** When it was noted, in milliseconds since the epoch. */
  at: number;
  /** Where the whole stands, and how long it is, in seconds. */
  time: number;
  total: number;
  state: string;
  /** Which card (from 0) is marked as the one on the stage. */
  card: number;
  /** What the screen behind the stage holds, and how much of it is read. */
  ahead: { src: string; ready: number; at: number } | null;
}

/** Begins to note, every frame of the page, where the player stands. Read back with `noted`. */
async function note(page: Page) {
  await page.evaluate(() => {
    const notes: unknown[] = [];
    (window as unknown as { notes: unknown[] }).notes = notes;
    const tick = () => {
      const player = document.querySelector<HTMLElement>(
        '[role="group"][aria-label="つないだ動画の再生"]',
      );
      const slider = player?.querySelector<HTMLInputElement>(
        'input[type="range"]',
      );
      if (player && slider) {
        const back =
          player.querySelector<HTMLVideoElement>("video:not(.front)");
        notes.push({
          at: performance.timeOrigin + performance.now(),
          time: slider.valueAsNumber,
          total: Number(slider.max),
          state: player.dataset.state,
          card: [
            ...document.querySelectorAll('ul[aria-label="作った動画"] > li'),
          ].findIndex((card) => card.querySelector('[aria-current="true"]')),
          ahead: back
            ? {
                src: back.currentSrc,
                ready: back.readyState,
                at: back.currentTime,
              }
            : null,
        });
      }
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
}

async function noted(page: Page): Promise<Note[]> {
  return page.evaluate(() => (window as unknown as { notes: Note[] }).notes);
}

/** The colour of the test videos, or black, that a colour on the screen is nearest to. */
function nearest(rgb: number[]): string {
  const far = (a: number[], b: number[]) =>
    Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
  return Object.keys(COLOURS).reduce((best, name) =>
    far(rgb, COLOURS[name]) < far(rgb, COLOURS[best]) ? name : best,
  );
}

/**
 * What the browser puts on the screen in the middle of the stage while `during` runs:
 * every picture it shows, as the colour it is nearest to, with the time it was shown at
 * in milliseconds since the epoch.
 */
async function watch(
  page: Page,
  during: () => Promise<void>,
): Promise<{ at: number; colour: string }[]> {
  const session = await page.context().newCDPSession(page);
  const frames: { data: string; at: number }[] = [];
  session.on("Page.screencastFrame", (frame) => {
    frames.push({
      data: frame.data,
      at: (frame.metadata.timestamp ?? 0) * 1000,
    });
    void session
      .send("Page.screencastFrameAck", { sessionId: frame.sessionId })
      .catch(() => undefined);
  });
  await session.send("Page.startScreencast", {
    format: "jpeg",
    quality: 80,
    everyNthFrame: 1,
  });
  await during();
  await session.send("Page.stopScreencast");
  await session.detach();
  const box = (await player(page).locator(".stage").boundingBox())!;
  const view = page.viewportSize()!;
  const middle = {
    x: (box.x + box.width / 2) / view.width,
    y: (box.y + box.height / 2) / view.height,
  };
  const seen = await page.evaluate(
    async ({ frames, middle }) => {
      const seen: { at: number; rgb: number[] }[] = [];
      for (const frame of frames) {
        const picture = await fetch(`data:image/jpeg;base64,${frame.data}`);
        const bitmap = await createImageBitmap(await picture.blob());
        const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
        const context = canvas.getContext("2d")!;
        context.drawImage(bitmap, 0, 0);
        const { data } = context.getImageData(
          Math.round(middle.x * bitmap.width),
          Math.round(middle.y * bitmap.height),
          1,
          1,
        );
        seen.push({ at: frame.at, rgb: [data[0], data[1], data[2]] });
      }
      return seen;
    },
    { frames, middle },
  );
  return seen.map(({ at, rgb }) => ({ at, colour: nearest(rgb) }));
}

/** The colour in the middle of the stage, as the screen shows it now. */
async function onStage(page: Page): Promise<string> {
  const box = (await player(page).locator(".stage").boundingBox())!;
  const picture = await page.screenshot({
    clip: {
      x: Math.round(box.x + box.width / 2) - 2,
      y: Math.round(box.y + box.height / 2) - 2,
      width: 4,
      height: 4,
    },
  });
  const rgb = await page.evaluate(async (data) => {
    const picture = await fetch(`data:image/png;base64,${data}`);
    const bitmap = await createImageBitmap(await picture.blob());
    const context = new OffscreenCanvas(4, 4).getContext("2d")!;
    context.drawImage(bitmap, 0, 0);
    return [...context.getImageData(1, 1, 1, 1).data].slice(0, 3);
  }, picture.toString("base64"));
  return nearest(rgb);
}

/** Where the whole stands, in seconds. */
async function stands(page: Page): Promise<number> {
  return position(page).evaluate(
    (slider: HTMLInputElement) => slider.valueAsNumber,
  );
}

/** Where the whole stands once the player is paused and its slider stays where it is: the video can move on a little after the button is pressed. */
async function settled(page: Page): Promise<number> {
  await expect(player(page)).toHaveAttribute("data-state", "paused");
  let last = Number.NaN;
  await expect
    .poll(
      async () => {
        const now = await stands(page);
        const still = now === last;
        last = now;
        return still;
      },
      { intervals: [50] },
    )
    .toBe(true);
  return last;
}

/** How long the whole is, in seconds. */
async function whole(page: Page): Promise<number> {
  return position(page).evaluate((slider: HTMLInputElement) =>
    Number(slider.max),
  );
}

/** The runs of one value among `values`, in their order: each value once for as long as it lasts. */
function runs<T>(values: T[]): T[] {
  return values.filter((value, n) => n === 0 || value !== values[n - 1]);
}

test("the videos of a label play one after the other as they would be joined @scene", async ({
  page,
}) => {
  await onThree(page);
  await page.goto("/");
  await threeShown(page);
  const [first, second, third] = await lengths(page);
  const total = first + second + third;

  await note(page);
  const seen = await watch(page, async () => {
    await play(page);
    await expect(player(page)).toHaveAttribute("data-state", "ended", {
      timeout: 15_000,
    });
  });
  const notes = await noted(page);
  const playing = notes.filter((note) => note.state === "playing");
  const began = playing[0];
  const ended = notes.find((note) => note.state === "ended")!;

  // the whole is as long as the joined video: the three videos of a second, one after the
  // other
  expect(began.total).toBeCloseTo(total, 2);
  expect(ended.time).toBeCloseTo(total, 2);
  await expect(player(page).getByText(/^0:03 \/ 0:03$/)).toBeVisible();
  // the line of the whole is a block for each video, and nothing else
  const parts = player(page).locator(".parts > *");
  await expect(parts).toHaveCount(3);
  await expect(player(page).locator(".parts > .clip")).toHaveCount(3);
  // it goes forward only, and takes as long as it is: nothing was waited for
  for (const [n, note] of playing.entries()) {
    expect(note.time).toBeGreaterThanOrEqual(playing[Math.max(n - 1, 0)].time);
  }
  expect((ended.at - began.at) / 1000).toBeGreaterThan(total - 0.3);
  expect((ended.at - began.at) / 1000).toBeLessThan(total + 0.6);

  // the list marks the video that is on the stage: each in its turn
  expect(runs(playing.map((note) => note.card))).toEqual([0, 1, 2]);
  // while a video plays, the next one lies behind it, read and at its beginning, and takes
  // the stage the moment the video ends
  for (const card of [0, 1]) {
    const before = playing.filter((note) => note.card === card);
    const last = before[before.length - 1];
    expect(last.ahead?.ready).toBeGreaterThanOrEqual(2);
    expect(last.ahead?.at).toBe(0);
    const next = playing.find((note) => note.card === card + 1)!;
    expect(next.at - last.at).toBeLessThan(100);
  }

  // on the screen: each video from its first pictures to its last, and no other picture
  // between two videos, black or not
  const shown = seen.slice(seen.findIndex((frame) => frame.colour === "red"));
  expect(runs(shown.map((frame) => frame.colour))).toEqual([
    "red",
    "yellow",
    "lime",
    "cyan",
    "blue",
    "magenta",
  ]);
  const lasting = (colour: string) => {
    const frames = shown.filter((frame) => frame.colour === colour);
    const after = shown[shown.indexOf(frames[frames.length - 1]) + 1];
    return ((after?.at ?? frames[frames.length - 1].at) - frames[0].at) / 1000;
  };
  // the last picture of a video does not stand: its last quarter of a second, and the next
  // video at once
  for (const colour of ["yellow", "cyan"]) {
    expect(lasting(colour)).toBeGreaterThan(0.15);
    expect(lasting(colour)).toBeLessThan(0.45);
  }
  // the first picture of a video is on the screen within a few frames of the moment the
  // video took the stage: the last picture of the one before did not stand meanwhile
  for (const [card, colour] of [
    [1, "lime"],
    [2, "blue"],
  ] as const) {
    const took = playing.find((note) => note.card === card)!.at;
    const first = shown.find((frame) => frame.colour === colour)!.at;
    expect(first - took).toBeGreaterThan(-50);
    expect(first - took).toBeLessThan(100);
  }

  // at its end the stage shows the last picture; played again, it begins anew
  await expect(
    player(page).getByRole("button", { name: "再生" }),
  ).toBeFocused();
  await shot(page, "preview-ended");
  await player(page).getByRole("button", { name: "再生" }).click();
  await expect(player(page)).toHaveAttribute("data-state", "playing");
  await expect(fromMark(page, 0)).toHaveAttribute("aria-current", "true");
});

test("the player is stopped and moved, with the mouse and with the keyboard @scene", async ({
  page,
}) => {
  await onThree(page);
  await page.goto("/");
  await threeShown(page);
  const [first, second] = await lengths(page);
  // a video of the list that plays falls silent when the stage begins
  const listed = cards(page).first().locator("video");
  await listed.evaluate((video: HTMLVideoElement) => video.play());
  await play(page);
  await expect
    .poll(() => listed.evaluate((video: HTMLVideoElement) => video.paused))
    .toBe(true);

  const stop = player(page).getByRole("button", { name: "一時停止" });
  const start = player(page).getByRole("button", { name: "再生" });
  // the keyboard goes on from the button of the player
  await expect(stop).toBeFocused();
  await expect(player(page)).toHaveAttribute("data-state", "playing");
  await stop.click();
  await expect(player(page)).toHaveAttribute("data-state", "paused");
  // it stands where it was stopped (the browser may still settle the stopped time by a
  // few thousandths of a second)
  const stood = await stands(page);
  await page.waitForTimeout(300);
  expect(Math.abs((await stands(page)) - stood)).toBeLessThan(0.05);

  // moved with the slider: near the end of the first video, where its last pictures show
  await position(page).fill(String(first - 0.1));
  await expect(fromMark(page, 0)).toHaveAttribute("aria-current", "true");
  await expect.poll(() => onStage(page)).toBe("yellow");
  expect(await stands(page)).toBeCloseTo(first - 0.1, 2);
  await expect(position(page)).toHaveAttribute("aria-valuetext", /1 本目$/);
  // to where the first video ends: the second begins there
  await position(page).fill(String(first));
  await expect(fromMark(page, 1)).toHaveAttribute("aria-current", "true");
  await expect(fromMark(page, 0)).not.toHaveAttribute("aria-current");
  await expect.poll(() => onStage(page)).toBe("lime");
  await expect(position(page)).toHaveAttribute("aria-valuetext", /2 本目$/);
  // into the second video
  await position(page).fill(String(first + 0.25));
  await expect(fromMark(page, 1)).toHaveAttribute("aria-current", "true");
  await expect.poll(() => onStage(page)).toBe("lime");
  // it stays stopped where it was put
  await expect(player(page)).toHaveAttribute("data-state", "paused");
  await shot(page, "preview-paused");

  // with the keyboard, from anywhere in the player
  await start.focus();
  await page.keyboard.press("Home");
  await expect.poll(() => stands(page)).toBe(0);
  await expect.poll(() => onStage(page)).toBe("red");
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => stands(page)).toBeCloseTo(1, 2);
  await page.keyboard.press("ArrowLeft");
  await expect.poll(() => stands(page)).toBe(0);
  await page.keyboard.press("Shift+ArrowRight");
  await expect.poll(() => stands(page)).toBeCloseTo(first, 2);
  await expect(fromMark(page, 1)).toHaveAttribute("aria-current", "true");
  await page.keyboard.press("Shift+ArrowRight");
  await expect.poll(() => stands(page)).toBeCloseTo(first + second, 2);
  await expect(fromMark(page, 2)).toHaveAttribute("aria-current", "true");
  await expect.poll(() => onStage(page)).toBe("blue");
  await page.keyboard.press("Shift+ArrowLeft");
  await expect.poll(() => stands(page)).toBeCloseTo(first, 2);
  await page.keyboard.press("End");
  await expect(player(page)).toHaveAttribute("data-state", "ended");
  await expect.poll(() => onStage(page)).toBe("magenta");
  expect(await stands(page)).toBeCloseTo(await whole(page), 6);
  // Space on its button plays it again from the beginning, and stops it
  await page.keyboard.press("Space");
  await expect(player(page)).toHaveAttribute("data-state", "playing");
  await expect(fromMark(page, 0)).toHaveAttribute("aria-current", "true");
  await page.keyboard.press("Space");
  await expect(player(page)).toHaveAttribute("data-state", "paused");
  // so does Space on the slider, and a click on the picture
  await position(page).focus();
  await page.keyboard.press("Space");
  await expect(player(page)).toHaveAttribute("data-state", "playing");
  await player(page).locator(".stage").click();
  await expect(player(page)).toHaveAttribute("data-state", "paused");

  // from a video of the list on: with the mouse, and with the keyboard
  await fromMark(page, 2).click();
  await expect(fromMark(page, 2)).toHaveAttribute("aria-current", "true");
  await expect(player(page)).toHaveAttribute("data-state", "playing");
  expect(await stands(page)).toBeGreaterThanOrEqual(first + second);
  await fromMark(page, 1).focus();
  await page.keyboard.press("Enter");
  await expect(fromMark(page, 1)).toHaveAttribute("aria-current", "true");

  // Escape closes it: the form is back, and the focus is on the tab it was opened from
  await position(page).focus();
  await page.keyboard.press("Escape");
  await expect(player(page)).toHaveCount(0);
  await expect(words(page)).toBeVisible();
  await expect(tab(page, "未分類")).toBeFocused();
  await expect(
    page.getByRole("button", { name: "この動画から再生する" }),
  ).toHaveCount(0);
});

test("the player follows the list as it is changed", async ({ page }) => {
  await page.goto("/");
  // nothing to play yet: the item is there and says why it cannot be chosen
  await tab(page, "未分類").click({ button: "right" });
  await expect(previewItem(page)).toHaveAttribute("aria-disabled", "true");
  await expect(previewItem(page)).toContainText("出来た動画がありません");
  await previewItem(page).click({ force: true });
  await expect(menu(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(player(page)).toHaveCount(0);

  await page.goto("about:blank");
  await onThree(page);
  await page.goto("/");
  await threeShown(page);
  const [first, second, third] = await lengths(page);
  await play(page);
  await player(page).getByRole("button", { name: "一時停止" }).click();
  // the whole is as long as the videos together
  await expect.poll(() => whole(page)).toBeCloseTo(first + second + third, 2);

  // the video on the stage is put at another place: it stays on the stage, and the whole
  // stands where that video now lies
  await fromMark(page, 2).click();
  await player(page).getByRole("button", { name: "一時停止" }).click();
  const into = (await settled(page)) - (first + second);
  await grip(page, 2).focus();
  await page.keyboard.press("ArrowUp");
  await expect
    .poll(() => listed(page))
    .toEqual(["一本目の動画", "三本目の動画", "二本目の動画"]);
  await expect(fromMark(page, 1)).toHaveAttribute("aria-current", "true");
  await expect.poll(() => stands(page)).toBeCloseTo(first + into, 2);
  await expect.poll(() => onStage(page)).toBe("blue");

  // the video on the stage is deleted: the one that stands where it stood shows, from its beginning
  await unfold(cards(page).nth(1));
  await cards(page).nth(1).getByRole("button", { name: "消す" }).click();
  await page
    .getByRole("dialog", { name: "動画を消す" })
    .getByRole("button", { name: "消す" })
    .click();
  await expect(cards(page)).toHaveCount(2);
  await expect(fromMark(page, 1)).toHaveAttribute("aria-current", "true");
  await expect.poll(() => onStage(page)).toBe("lime");
  await expect.poll(() => whole(page)).toBeCloseTo(first + second, 2);
  await expect.poll(() => stands(page)).toBeCloseTo(first, 2);

  // a video is put back into the form to be changed: the form takes the place of the stage
  await unfold(cards(page).first());
  await cards(page).first().getByRole("button", { name: "直して作る" }).click();
  await expect(player(page)).toHaveCount(0);
  await expect(words(page)).toBeFocused();
  await expect(words(page)).toHaveValue("一本目の動画");

  // a video is made while the player is open: it is played after the others, and the
  // whole stands where it stood
  await play(page);
  await player(page).getByRole("button", { name: "一時停止" }).click();
  await position(page).fill("0.5");
  await orderBehind(page, "三本目の動画");
  // a page with nothing under way reads the list at every fourth look: in 6 s
  await expect(cards(page)).toHaveCount(3, { timeout: 10_000 });
  await expect(fromMark(page, 2)).toBeVisible();
  const [, , added] = await lengths(page);
  await expect.poll(() => whole(page)).toBeCloseTo(first + second + added, 2);
  expect(await stands(page)).toBeCloseTo(0.5, 2);
  await expect(fromMark(page, 0)).toHaveAttribute("aria-current", "true");

  // no video is left: the stage closes
  for (const left of [2, 1, 0]) {
    await unfold(cards(page).first());
    await cards(page).first().getByRole("button", { name: "消す" }).click();
    await page
      .getByRole("dialog", { name: "動画を消す" })
      .getByRole("button", { name: "消す" })
      .click();
    await expect(cards(page)).toHaveCount(left);
  }
  await expect(cards(page)).toHaveCount(0);
  await expect(player(page)).toHaveCount(0);
  await expect(words(page)).toBeVisible();
});

test("from the player the videos are written to the depot; another tab closes it", async ({
  page,
}) => {
  await page.goto("/");
  await addLabel(page, "解説");
  await three(page);
  // opened from another tab: the label's tab opens, and its videos play
  await tab(page, "未分類").click();
  await play(page, "解説");
  await expect(tab(page, "解説")).toHaveAttribute("aria-selected", "true");
  await expect(cards(page)).toHaveCount(3);
  await expect(fromMark(page, 0)).toHaveAttribute("aria-current", "true");
  // another tab: the stage is gone at once, and is not there when the tab is opened again
  await tab(page, "未分類").click();
  await expect(player(page)).toHaveCount(0);
  await expect(words(page)).toBeVisible();
  await tab(page, "解説").click();
  await expect(cards(page)).toHaveCount(3);
  await expect(player(page)).toHaveCount(0);

  await play(page, "解説");
  await player(page).getByRole("button", { name: "depot に書き出す" }).click();
  await expect(player(page)).toHaveCount(0);
  await expect(words(page)).toBeVisible();
  await expect(exportRow(page).getByRole("status")).toHaveText(
    "書き出しました",
  );
  await expect(exportRow(page)).toBeInViewport();
  expect(depotPuts()).toHaveLength(1);

  // without a depot the videos still play; the way on says why it is closed
  await page.route("**/api/info", async (route) => {
    const response = await route.fetch();
    const info = (await response.json()) as Record<string, unknown>;
    await route.fulfill({ response, json: { ...info, depot: false } });
  });
  await page.goto("/");
  await play(page, "解説");
  await expect(player(page)).toHaveAttribute("data-state", "playing");
  await expect(
    player(page).getByRole("button", { name: "depot に書き出す" }),
  ).toBeDisabled();
  await expect(player(page)).toContainText("depot の設定がありません");
});

/** Two videos, of a cat and of an apple. */
const catAndApple = ordered("猫が窓の外を見る", "りんごが机の上で転がる");

test("the cross in the top right corner of the player closes it, and the form is as it was @scene", async ({
  page,
}) => {
  // each step has the time a test has
  test.setTimeout(3 * 30_000);
  await onScene(page, "two", catAndApple, fresh);
  for (const [width, height] of [
    [1280, 800],
    [800, 700],
    [400, 800],
  ] as const) {
    await test.step(`${width}x${height}`, async () => {
      await page.setViewportSize({ width, height });
      await page.goto("/");
      await expect(cards(page).locator("video")).toHaveCount(2);
      // what the form holds before the videos are played
      await words(page).fill("色の板がゆっくり回る");
      await slot(page, "開始画").getByRole("button").click();
      await page.getByRole("button", { name: "執務室" }).click();
      await expect(slot(page, "開始画").locator("img")).toBeVisible();

      await play(page);
      // one cross, in the top right corner, above the picture, in sight as the player opens
      await expect(closer(page)).toHaveCount(1);
      await expect(closer(page)).toHaveAttribute("title", "閉じる");
      await expect(closer(page)).toBeInViewport({ ratio: 1 });
      const box = (await player(page).boundingBox())!;
      const cross = (await closer(page).boundingBox())!;
      const stage = (await player(page).locator(".stage").boundingBox())!;
      expect(cross.width).toBeCloseTo(36, 0);
      expect(cross.height).toBeCloseTo(36, 0);
      expect(cross.y - box.y).toBeLessThanOrEqual(48);
      expect(box.x + box.width - (cross.x + cross.width)).toBeLessThanOrEqual(
        16,
      );
      expect(cross.y + cross.height).toBeLessThanOrEqual(stage.y);
      expect(await overflow(page)).toBeLessThanOrEqual(0);
      await shot(page, `preview-cross-${width}x${height}`, true);

      await closer(page).click();
      await expect(player(page)).toHaveCount(0);
      await expect(words(page)).toBeVisible();
      await expect(words(page)).toHaveValue("色の板がゆっくり回る");
      await expect(slot(page, "開始画").locator("img")).toBeVisible();
      await expect(tab(page, "未分類")).toBeFocused();
    });
  }
});

test("Escape closes the player wherever the focus is; a window, a menu or a drag over the page gives way first @scene", async ({
  page,
}) => {
  await onScene(page, "two", catAndApple, fresh);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/");
  await expect(cards(page).locator("video")).toHaveCount(2);
  await words(page).fill("色の板がゆっくり回る");

  // from a row of the list
  await play(page);
  await opener(cards(page).first()).focus();
  await page.keyboard.press("Escape");
  await expect(player(page)).toHaveCount(0);
  await expect(words(page)).toBeVisible();
  await expect(words(page)).toHaveValue("色の板がゆっくり回る");
  await expect(opener(cards(page).first())).toHaveAttribute(
    "aria-expanded",
    "false",
  );

  // a window opened from a card: Escape closes the window alone, then the player
  await play(page);
  await unfold(cards(page).first());
  const move = cards(page)
    .first()
    .getByRole("button", { name: "ラベルを移す" });
  await move.click();
  const dialog = page.getByRole("dialog", { name: "ラベルを移す" });
  await expect(dialog).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(player(page)).toBeVisible();
  await expect(move).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(player(page)).toHaveCount(0);
  await expect(words(page)).toBeVisible();

  // the menu of a tab, and a card in hand
  await play(page);
  await tab(page, "未分類").click({ button: "right" });
  await expect(menu(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(menu(page)).toBeHidden();
  await expect(player(page)).toBeVisible();
  await take(page, 1, 300);
  await page.keyboard.press("Escape");
  await expect(cards(page).nth(1)).not.toHaveClass(/held/);
  await page.mouse.up();
  await expect(player(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(player(page)).toHaveCount(0);
});

test("the icon that deletes a job is in the colour of danger, in the dark and in the light", async ({
  page,
}) => {
  await page.goto("/");
  await order(page, "猫が窓の外を見る");
  const card = cards(page).first();
  await unfold(card);
  /** The colour a variable of the theme stands for, as a computed style says it. */
  const resolved = (variable: string) =>
    page.evaluate((variable) => {
      const probe = document.createElement("i");
      probe.style.color = `var(${variable})`;
      document.body.append(probe);
      const colour = getComputedStyle(probe).color;
      probe.remove();
      return colour;
    }, variable);
  const colour = (name: string) =>
    card
      .getByRole("button", { name, exact: true })
      .evaluate((button) => getComputedStyle(button).color);
  for (const theme of ["dark", "light"] as const) {
    await page.emulateMedia({ colorScheme: theme });
    const danger = await resolved("--c-danger");
    const ink = await resolved("--c-on-surface");
    expect(danger).not.toBe(ink);
    await expect.poll(() => colour("消す")).toBe(danger);
    for (const other of [
      "ラベルを移す",
      "コマを切り出す",
      "同じ内容でもう一度作る",
      "直して作る",
    ]) {
      expect(await colour(other)).toBe(ink);
    }
    await shot(page, `card-open-${theme}`);
  }
});

test("the videos of an R18 label play under its tab, and are gone with it", async ({
  page,
}) => {
  await page.goto("/");
  await addLabel(page, "別室", "R18");
  await order(page, "猫が窓の外を見る");
  await order(page, "猫がこちらを向く");
  await play(page, "別室 R18");
  await expect(player(page)).toHaveAttribute("data-state", "playing");
  await expect(fromMark(page, 0)).toHaveAttribute("aria-current", "true");
  // another tab: nothing of the label is left on the page, on the stage or behind it
  await tab(page, "未分類").click();
  await expect(player(page)).toHaveCount(0);
  await expect(page.locator("video")).toHaveCount(0);
  await expect(words(page)).toBeVisible();

  // left while its videos are still being read: nothing more of the label is asked for
  await tab(page, "別室 R18").click();
  await lengths(page);
  const asked: string[] = [];
  let letGo = () => {};
  const held = new Promise<void>((resolve) => (letGo = resolve));
  await page.route("**/api/jobs/*/takes/*/video", async (route) => {
    asked.push(new URL(route.request().url()).pathname);
    await held;
    await route.continue();
  });
  await play(page, "別室 R18");
  await expect.poll(() => asked.length).toBeGreaterThan(0);
  await tab(page, "未分類").click();
  await expect(player(page)).toHaveCount(0);
  // what was asked for while the tab was open is answered now; nothing new follows it
  const before = asked.length;
  letGo();
  await page.waitForTimeout(500);
  expect(asked).toHaveLength(before);
  await page.unroute("**/api/jobs/*/takes/*/video");
});

test("a video that cannot be read is said, and read again @scene", async ({
  page,
}) => {
  // a low window: what is said lies over the picture, and the player stays in sight
  await onThree(page);
  await page.setViewportSize({ width: 1280, height: 500 });
  await page.goto("/");
  await threeShown(page);
  const { jobs } = (await (
    await page.request.get("/api/jobs?label=default")
  ).json()) as Listed;
  await page.reload();
  await expect(cards(page)).toHaveCount(3);
  // the second video is not answered
  let down = true;
  await page.route(`**/api/jobs/${jobs[1].id}/takes/1/video`, (route) =>
    down ? route.abort() : route.continue(),
  );
  await play(page);
  await expect(player(page).getByRole("alert")).toHaveText(
    "動画を読み込めませんでした",
  );
  await expect(player(page)).toHaveAttribute("data-state", "error");
  await expect(player(page)).toBeInViewport({ ratio: 1 });
  await shot(page, "preview-broken");
  down = false;
  await player(page).getByRole("button", { name: "もう一度読み込む" }).click();
  await expect(player(page).getByRole("alert")).toHaveCount(0);
  await expect(player(page)).toHaveAttribute("data-state", "playing");
});

test("videos whose lengths do not add up evenly are found where they begin", async ({
  page,
}) => {
  // 73 pictures at 24 a second: the sums of such lengths are not exact
  const films = [
    ["odd-red.mp4", "red", "yellow"],
    ["odd-lime.mp4", "lime", "yellow"],
    ["odd-blue.mp4", "blue", "yellow"],
    ["odd-cyan.mp4", "cyan", "magenta"],
  ];
  await page.goto("/");
  for (const [name, early, late] of films) {
    film(name, early, late, "160x96", 73);
    writeFileSync(join(ROOT, "sample"), name);
    await order(page, `${early} の動画`);
  }
  clear("sample");
  await expect(cards(page)).toHaveCount(4);
  const all = await lengths(page);
  const begins = all.map((_, n) =>
    all.slice(0, n).reduce((sum, seconds) => sum + seconds, 0),
  );

  await play(page);
  await player(page).getByRole("button", { name: "一時停止" }).click();
  await page.keyboard.press("Home");
  // on to each video in turn: it is that video that shows, at its beginning
  for (const n of [1, 2, 3]) {
    await page.keyboard.press("Shift+ArrowRight");
    await expect(fromMark(page, n)).toHaveAttribute("aria-current", "true");
    await expect.poll(() => stands(page)).toBeCloseTo(begins[n], 3);
    await expect(position(page)).toHaveAttribute(
      "aria-valuetext",
      new RegExp(`${n + 1} 本目$`),
    );
    await expect.poll(() => onStage(page)).toBe(films[n][1]);
  }
  // from the last video on: that video plays, not the one before it once more
  await fromMark(page, 0).click();
  await expect(fromMark(page, 0)).toHaveAttribute("aria-current", "true");
  await fromMark(page, 3).click();
  await expect(fromMark(page, 3)).toHaveAttribute("aria-current", "true");
  await expect(player(page)).toHaveAttribute("data-state", "playing");
  await expect.poll(() => onStage(page)).toBe("cyan");
  await page.waitForTimeout(500);
  await expect(fromMark(page, 3)).toHaveAttribute("aria-current", "true");
  expect(await stands(page)).toBeGreaterThan(begins[3]);
  expect(await stands(page)).toBeLessThan(begins[3] + 2);

  // several presses in one breath count each, back and forth
  await player(page).getByRole("button", { name: "一時停止" }).click();
  await page.keyboard.press("Home");
  await expect.poll(() => stands(page)).toBe(0);
  const press = (key: string, times: number) =>
    position(page).evaluate(
      (slider, { key, times }) => {
        for (let n = 0; n < times; n++) {
          slider.dispatchEvent(
            new KeyboardEvent("keydown", {
              key,
              shiftKey: true,
              bubbles: true,
            }),
          );
        }
      },
      { key, times },
    );
  await press("ArrowRight", 3);
  await expect.poll(() => stands(page)).toBeCloseTo(begins[3], 3);
  await expect(fromMark(page, 3)).toHaveAttribute("aria-current", "true");
  await press("ArrowLeft", 2);
  await expect.poll(() => stands(page)).toBeCloseTo(begins[1], 3);
  await expect(fromMark(page, 1)).toHaveAttribute("aria-current", "true");
});

test("played again after the list was changed at its end, the player begins anew @scene", async ({
  page,
}) => {
  await onThree(page);
  await page.goto("/");
  await threeShown(page);
  await play(page);
  await player(page).getByRole("button", { name: "一時停止" }).click();
  await page.keyboard.press("End");
  await expect(player(page)).toHaveAttribute("data-state", "ended");
  // the two videos before the last change places: the stage stays at the end
  const before = await whole(page);
  await grip(page, 1).focus();
  await page.keyboard.press("ArrowUp");
  await expect
    .poll(() => listed(page))
    .toEqual(["二本目の動画", "一本目の動画", "三本目の動画"]);
  expect(await whole(page)).toBeCloseTo(before, 6);
  await expect(player(page)).toHaveAttribute("data-state", "ended");
  // one press plays it from the beginning
  await player(page).getByRole("button", { name: "再生" }).click();
  await expect(player(page)).toHaveAttribute("data-state", "playing");
  await expect(fromMark(page, 0)).toHaveAttribute("aria-current", "true");
  expect(await stands(page)).toBeLessThan(1);
  await player(page).getByRole("button", { name: "一時停止" }).click();

  // a video made behind the end is still to be played: it plays on from there, then ends
  await page.keyboard.press("End");
  await expect(player(page)).toHaveAttribute("data-state", "ended");
  await orderBehind(page, "四本目の動画");
  // a page with nothing under way reads the list at every fourth look: in 6 s
  await expect(fromMark(page, 3)).toBeVisible({ timeout: 10_000 });
  await expect(player(page)).toHaveAttribute("data-state", "paused");
  await player(page).getByRole("button", { name: "再生" }).click();
  await expect(fromMark(page, 3)).toHaveAttribute("aria-current", "true");
  await expect(player(page)).toHaveAttribute("data-state", "ended");
});

test("the video on the stage is kept in sight where its card is higher than the room below the stage @scene", async ({
  page,
}) => {
  await onThree(page);
  await page.setViewportSize({ width: 400, height: 640 });
  await page.goto("/");
  await threeShown(page);
  for (const n of [0, 1, 2]) {
    await unfold(cards(page).nth(n));
  }
  await play(page);
  await player(page).getByRole("button", { name: "一時停止" }).click();
  await page.keyboard.press("Home");
  for (const n of [1, 2, 0]) {
    await fromMark(page, n).evaluate((mark: HTMLElement) => mark.click());
    await player(page).getByRole("button", { name: "一時停止" }).click();
    await expect(fromMark(page, n)).toHaveAttribute("aria-current", "true");
    // its beginning lies just below the stage, which stays where it is
    await expect
      .poll(async () => {
        const card = (await cards(page).nth(n).boundingBox())!;
        const stage = (await player(page).boundingBox())!;
        return Math.round(card.y - (stage.y + stage.height));
      })
      .toBe(12);
    await expect(player(page)).toBeInViewport({ ratio: 1 });
  }
});

test("the player fits @scene", async ({ page }) => {
  // each step has the time a test has
  test.setTimeout(6 * 30_000);
  await onThree(page);
  for (const theme of ["dark", "light"] as const) {
    for (const width of [1280, 400, 320]) {
      await test.step(`${theme}, ${width}px`, async () => {
        // the step before put the videos in another order
        await rewind(page, "three");
        await page.emulateMedia({ colorScheme: theme });
        await page.setViewportSize({ width, height: 800 });
        await page.goto("/");
        await threeShown(page);
        await play(page);
        await player(page).getByRole("button", { name: "一時停止" }).click();
        await position(page).fill("0.5");
        await expect.poll(() => onStage(page)).toBe("red");
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        const stage = (await player(page).boundingBox())!;
        const list = (await page
          .getByRole("list", { name: "作った動画" })
          .boundingBox())!;
        if (width >= 800) {
          // the list on the left, the stage beside it, as wide as the list
          expect(list.x + list.width).toBeLessThanOrEqual(stage.x);
          expect(Math.abs(stage.width - list.width)).toBeLessThanOrEqual(1);
          // the stage stays in sight while the list scrolls
          await page.evaluate(() =>
            window.scrollTo(0, document.body.scrollHeight),
          );
          await expect(player(page)).toBeInViewport({ ratio: 1 });
          await page.evaluate(() => window.scrollTo(0, 0));
        } else {
          // one column: the stage, then the list, and the picture leaves the list in sight
          expect(stage.y + stage.height).toBeLessThanOrEqual(list.y);
          expect(stage.width).toBeGreaterThan(width - 32);
          expect(list.y).toBeLessThan(800);
          // the stage stays in sight while the list scrolls below it, and a card that is
          // brought into sight is not left under it
          await grip(page, 2).focus();
          await page.keyboard.press("ArrowUp");
          await page.keyboard.press("ArrowDown");
          await expect(grip(page, 2)).toBeFocused();
          await expect(player(page)).toBeInViewport({ ratio: 1 });
          const under = (await player(page).boundingBox())!;
          const moved = (await cards(page).nth(2).boundingBox())!;
          expect(moved.y).toBeGreaterThanOrEqual(under.y + under.height);
          expect(moved.y).toBeLessThan(800);
        }
        await shot(page, `preview-${theme}-${width}`, true);
        // a tall video first: the frame is its frame, and no higher than the window has room for
        await grip(page, 2).focus();
        await page.keyboard.press("ArrowUp");
        await page.keyboard.press("ArrowUp");
        await expect
          .poll(() => listed(page))
          .toEqual(["三本目の動画", "一本目の動画", "二本目の動画"]);
        await position(page).fill("0.5");
        await expect.poll(() => onStage(page)).toBe("blue");
        const frame = (await player(page).locator(".stage").boundingBox())!;
        expect(frame.height / frame.width).toBeCloseTo(160 / 96, 1);
        await expect(player(page)).toBeInViewport({ ratio: 1 });
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `preview-tall-${theme}-${width}`, true);
      });
    }
  }
});

/** What chooses between a video and a still. */
const kind = (page: Page, name: "動画" | "静止画") =>
  page.getByRole("radio", { name, exact: true });
/** Chooses it with the mouse: its name is what is pressed. */
const pickKind = (page: Page, name: "動画" | "静止画") =>
  page
    .getByRole("group", { name: "作る物" })
    .getByText(name, { exact: true })
    .click();
const stillWords = (page: Page) =>
  page.getByRole("textbox", { name: "どんな絵にするか" });
const stillPrompt = (page: Page) =>
  page.getByRole("textbox", { name: "静止画の prompt" });
/** The still a card shows. */
const picture = (card: ReturnType<typeof cards>) =>
  card.getByRole("img", { name: /^出来た静止画/ });
/** The second of the image models the desk under test offers: its name is a long one. */
const IMAGE_B = "画像 B（名前の長い、もう 1 つの系統のもの）";
/** The models of the third family: the one reads its pictures under `<image1>`, as does the other, whose name is a long one. */
const IMAGE_Q = "画像 Q";
const IMAGE_Q_FULL = "画像 Q 35（多い step で丁寧に作る、名前の長いもの）";

type Graph = Record<
  string,
  { class_type: string; inputs: Record<string, unknown> }
>;

/** The graphs ComfyUI was asked to make, in the order it was asked. */
function graphs(): Graph[] {
  return calls("comfyui", "/prompt").map(
    (call) => (call.body as { prompt: Graph }).prompt,
  );
}

/** Puts a picture from a file into a slot of the form, in place of the one there. */
async function pictureInto(
  page: Page,
  name: string,
  title: string,
  buffer = PNG,
) {
  await slot(page, name, { exact: true })
    .first()
    .getByRole("button")
    .first()
    .click();
  const picker = page.getByRole("dialog", { name: title });
  const chooser = page.waitForEvent("filechooser");
  await picker.getByRole("button", { name: "ファイルから" }).click();
  await (
    await chooser
  ).setFiles({ name: "picture.png", mimeType: "image/png", buffer });
  await expect(picker).toHaveCount(0);
}

/** Where the picture in a slot of the form is shown from. */
const shown = (page: Page, name: string) =>
  slot(page, name, { exact: true }).locator("img");

interface Size {
  width: number;
  height: number;
}

interface Kept {
  id: string;
  kind: string;
  instruction: string;
  pictures: {
    first: Size | null;
    last: Size | null;
    base: Size | null;
    refs: Size[];
  };
}

/** The job with these words, as the server keeps it. */
async function keptJob(page: Page, text: string, label = "default") {
  const list = await page.request.get(`/api/jobs?label=${label}`);
  const { jobs } = (await list.json()) as { jobs: Kept[] };
  return jobs.find((job) => job.instruction === text);
}

/** Orders a still from words alone and waits until it is made: its card holds it, folded. */
const orderStill = prep("orderStill", async (page: Page, text: string) => {
  await pickKind(page, "静止画");
  await stillWords(page).fill(text);
  await make(page).click();
  await expect(cards(page).last()).toContainText(text);
  await expect(cards(page).last()).toHaveAttribute("data-phase", "done");
});

test("the form orders a video or a still, and shows what each takes", async ({
  page,
}) => {
  await page.goto("/");
  await expect(kind(page, "動画")).toBeChecked();
  await words(page).fill("猫が振り向く");
  await pickKind(page, "静止画");
  await expect(kind(page, "静止画")).toBeChecked();
  await expect(stillWords(page), "the words stay").toHaveValue("猫が振り向く");
  // a still has no length, and takes a picture to change in place of the two ends
  await expect(page.getByRole("group", { name: "長さ" })).toHaveCount(0);
  await expect(page.getByRole("group", { name: "向き" })).toBeVisible();
  await expect(slot(page, "元画像")).toBeVisible();
  await expect(slot(page, "開始画")).toHaveCount(0);
  await expect(slot(page, "終了画")).toHaveCount(0);
  await expect(slot(page, "設定画", { exact: true })).toBeVisible();
  await expect(model(page).getByRole("option")).toHaveText([
    "画像 A",
    IMAGE_B,
    IMAGE_Q,
    IMAGE_Q_FULL,
  ]);

  // with a picture to change, the still has its shape
  await pictureInto(page, "元画像", "元画像を選ぶ");
  await expect(
    slot(page, "元画像").getByRole("button", { name: "元画像を替える" }),
  ).toBeVisible();
  await expect(page.getByRole("group", { name: "向き" })).toHaveCount(0);
  await shot(page, "still-form-dark");

  // back to a video: what it takes is there again, and the picture to change is the
  // one the video begins with
  await pickKind(page, "動画");
  await expect(words(page)).toHaveValue("猫が振り向く");
  await expect(page.getByRole("group", { name: "長さ" })).toBeVisible();
  await expect(slot(page, "開始画")).toBeVisible();
  await expect(slot(page, "終了画")).toBeVisible();
  await expect(slot(page, "元画像")).toHaveCount(0);
  await expect(
    slot(page, "開始画").getByRole("button", { name: "開始画を替える" }),
  ).toBeVisible();
  await expect(model(page).getByRole("option")).toHaveText(["本体 A", MODEL_B]);
  await pickKind(page, "静止画");
  await expect(
    slot(page, "元画像").getByRole("button", { name: "元画像を替える" }),
  ).toBeVisible();
});

test("the picture a video begins with is the picture a still changes", async ({
  page,
}) => {
  const WIDE = { width: 32, height: 18 };
  const TALL = { width: 18, height: 32 };
  await page.goto("/");
  await pictureInto(page, "開始画", "開始画を選ぶ");
  await pictureInto(page, "終了画", "終了画を選ぶ", TALL_PNG);
  const start = (await shown(page, "開始画").getAttribute("src"))!;

  // a still changes the picture the video began with, and takes no last picture
  await pickKind(page, "静止画");
  await expect(shown(page, "元画像")).toHaveAttribute("src", start);
  await expect(slot(page, "終了画")).toHaveCount(0);
  await stillWords(page).fill("猫の毛を白くする");
  await make(page).click();
  await expect(cards(page).last()).toHaveAttribute("data-phase", "done");
  const still = await keptJob(page, "猫の毛を白くする");
  expect(still?.kind).toBe("still");
  expect(still?.pictures).toMatchObject({
    base: WIDE,
    first: null,
    last: null,
  });

  // back to a video: both ends are there as they were left
  await pickKind(page, "動画");
  await expect(shown(page, "開始画")).toHaveAttribute("src", start);
  await expect(
    slot(page, "終了画").getByRole("button", { name: "終了画を替える" }),
  ).toBeVisible();

  // the other way round: what a still is to change is what the video begins with
  await pickKind(page, "静止画");
  await pictureInto(page, "元画像", "元画像を選ぶ", TALL_PNG);
  const other = (await shown(page, "元画像").getAttribute("src"))!;
  expect(other).not.toBe(start);
  await pickKind(page, "動画");
  await expect(shown(page, "開始画")).toHaveAttribute("src", other);
  await words(page).fill("猫が振り向く");
  await make(page).click();
  await expect(cards(page).last().locator("video")).toBeVisible();
  const video = await keptJob(page, "猫が振り向く");
  expect(video?.kind).toBe("video");
  expect(video?.pictures).toMatchObject({
    base: null,
    first: TALL,
    last: TALL,
  });

  // taken off under the one, it is gone under the other
  await slot(page, "開始画")
    .getByRole("button", { name: "開始画を外す" })
    .click();
  await pickKind(page, "静止画");
  await expect(shown(page, "元画像")).toHaveCount(0);
  await pickKind(page, "動画");
  await expect(shown(page, "開始画")).toHaveCount(0);
  await expect(shown(page, "終了画")).toBeVisible();
});

test("a picture is changed into a still, which its card shows, opens and saves", async ({
  page,
}) => {
  await page.goto("/");
  await pickKind(page, "静止画");
  await stillWords(page).fill("猫の毛を白くする");
  await pictureInto(page, "元画像", "元画像を選ぶ");
  await model(page).selectOption(IMAGE_B);
  await make(page).click();
  const card = cards(page).last();
  await expect(card).toHaveAttribute("data-phase", "done");
  await unfold(card);
  await expect(picture(card)).toBeVisible();
  await expect
    .poll(() =>
      picture(card).evaluate((img: HTMLImageElement) => img.naturalWidth),
    )
    .toBe(64);
  await expect(card.locator("video")).toHaveCount(0);
  await expect(card.locator(".words")).toHaveText("猫の毛を白くする");
  await expect(card.locator(".meta").first()).toHaveText(/・静止画$/);
  await expect(card.getByRole("img", { name: "元画像" })).toBeVisible();

  // the image model's graph, and the LLM asked as for a still
  const graph = graphs().at(-1)!;
  expect(graph["133"].class_type).toBe("PH3ImageConditioning");
  expect(graph["133"].inputs["images.image_1"]).toBeTruthy();
  expect(graph["136"].inputs.unet_name).toBe("image-b.safetensors");
  expect(writings().at(-1)!.texts).toEqual([
    "The picture to change, <Picture 1> (the user calls it 元画像):",
    "The request:\n猫の毛を白くする",
  ]);
  // it is no part of the joined video: no number
  await expect(card.locator(".number")).toHaveCount(0);

  const id = (await card.getAttribute("id"))!.replace("job-", "");
  await expect(
    card.getByRole("link", { name: /^出来た静止画/ }),
  ).toHaveAttribute("href", `/api/jobs/${id}/takes/1/still`);
  const download = page.waitForEvent("download");
  await card.getByRole("link", { name: "保存する" }).click();
  expect((await download).suggestedFilename()).toBe(`${id}.png`);

  await card.getByText("詳しく").click();
  await expect(card.locator(".made")).toHaveText(
    /^seed \d+・画像 B.+（3 step・euler・2MP）$/,
  );
  await expect(card.locator("pre")).toContainText("Make it: 猫の毛を白くする.");
  await shot(page, "still-card-dark");

  // once more: another take of the still, with the same picture and the same model
  await card.getByRole("button", { name: "同じ内容でもう一度作る" }).click();
  await expect(takePill(card, 2)).toHaveAccessibleName(/^候補 2・出来た/);
  await expect(cards(page)).toHaveCount(1);
  const again = graphs().at(-1)!;
  expect(again["133"].class_type).toBe("PH3ImageConditioning");
  expect(again["133"].inputs["images.image_1"]).toBeTruthy();

  // put back to be changed: the form is that of a still, with its words and its picture,
  // which is the picture a video begins with
  await pickKind(page, "動画");
  await unfold(card);
  await card.getByRole("button", { name: "直して作る", exact: true }).click();
  await expect(kind(page, "静止画")).toBeChecked();
  await expect(stillWords(page)).toHaveValue("猫の毛を白くする");
  // a copy of the picture the job changed, which the form holds as its own
  await expect(shown(page, "元画像")).toHaveAttribute("src", /^blob:/);
  const changed = (await shown(page, "元画像").getAttribute("src"))!;
  await expect(model(page)).toHaveValue(IMAGE_B);
  await pickKind(page, "動画");
  await expect(shown(page, "開始画")).toHaveAttribute("src", changed);
  await pickKind(page, "静止画");

  // a page that is opened now offers the image model that was sent last, and the video
  // model as it was
  await page.reload();
  await expect(model(page)).not.toHaveValue(IMAGE_B);
  await pickKind(page, "静止画");
  await expect(model(page)).toHaveValue(IMAGE_B);
});

test("a frame of a video becomes the picture a still changes", async ({
  page,
}) => {
  await page.goto("/");
  await order(page, "一本目");
  const card = cards(page).last();
  await unfold(card);
  await card.getByRole("button", { name: "コマを切り出す" }).click();
  const cut = card.getByRole("group", { name: "コマを切り出す" });
  // the form orders a video: the frame goes to one of its pictures
  await expect(sentTo(cut)).toHaveText(["開始画", "終了画", "設定画"]);
  // turned to a still with the choices open, they follow at once, and back again
  await pickKind(page, "静止画");
  await expect(sentTo(cut)).toHaveText(["元画像", "設定画"]);
  await pickKind(page, "動画");
  await expect(sentTo(cut)).toHaveText(["開始画", "終了画", "設定画"]);
  await pickKind(page, "静止画");
  await expect(sentTo(cut)).toHaveText(["元画像", "設定画"]);
  await cut.getByRole("button", { name: "次のコマ" }).click();
  await expect(cut.getByRole("status", { name: "コマ" })).toHaveText("2 / 24");
  await sendTo(cut, "元画像").click();

  // the form goes on ordering a still, and holds the frame as the picture to change
  await expect(kind(page, "静止画")).toBeChecked();
  await expect(
    slot(page, "元画像").getByRole("button", { name: "元画像を替える" }),
  ).toBeVisible();
  await expect(stillWords(page)).toBeInViewport();
  await shot(page, "still-from-frame-dark");
  await stillWords(page).fill("猫を白くする");
  await model(page).selectOption("画像 A");
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  await expect(cards(page).last()).toHaveAttribute("data-phase", "done");

  const made = await keptJob(page, "猫を白くする");
  expect(made?.kind).toBe("still");
  expect(
    made?.pictures.base,
    "a frame of the video, at its size",
  ).toMatchObject({ width: 160, height: 96 });
  const graph = graphs().at(-1)!;
  expect(graph["133"].class_type).toBe("MiniMaxH3ImageConditioning");
  expect(graph["scale_1"].inputs["resize_type.megapixels"]).toBe(2);
});

test("frames go after the reference pictures there, as far as the order has room", async ({
  page,
}) => {
  // the open card, its frames and the form are all in sight
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto("/");
  await order(page, "一本目");
  await slot(page, "設定画").getByRole("button").click();
  const picker = page.getByRole("dialog", { name: "設定画を選ぶ" });
  await stockTab(picker, "depot").click();
  await picker.getByRole("button", { name: "執務室" }).click();
  await picker.getByRole("button", { name: "1 枚を入れる" }).click();
  const card = cards(page).last();
  await unfold(card);
  await card.getByRole("button", { name: "コマを切り出す" }).click();
  const cut = card.getByRole("group", { name: "コマを切り出す" });
  await cut.getByRole("button", { name: "次のコマ" }).click();
  await sendTo(cut, "設定画").click();
  await expect(shown(page, "設定画 2")).toHaveAttribute("src", /^blob:/);
  const second = (await shown(page, "設定画 2").getAttribute("src"))!;
  for (let step = 0; step < 3; step += 1) {
    await cut.getByRole("button", { name: "次のコマ" }).click();
  }
  await expect(cut.getByRole("status", { name: "コマ" })).toHaveText("5 / 24");
  await sendTo(cut, "設定画").click();

  // the one that was there stays first, and the frames follow in the order they were sent
  await expect(shown(page, "設定画 3")).toHaveAttribute("src", /^blob:/);
  await expect(shown(page, "設定画 1")).toHaveAttribute(
    "src",
    /^\/api\/depot\/thumb\//,
  );
  await expect(shown(page, "設定画 2")).toHaveAttribute("src", second);
  const third = (await shown(page, "設定画 3").getAttribute("src"))!;
  expect(third).not.toBe(second);
  await expect(kind(page, "動画")).toBeChecked();
  await expect(page.getByRole("alert")).toHaveCount(0);

  // a video of this desk takes three: one more is not put in, and that is said
  await cut.getByRole("button", { name: "次のコマ" }).click();
  await sendTo(cut, "設定画").click();
  await expect(page.getByRole("alert")).toHaveText(
    "設定画は 3 枚までです（1 枚は入れませんでした）",
  );
  await expect(page.getByRole("group", { name: /^設定画/ })).toHaveCount(3);
  await expect(shown(page, "設定画 3")).toHaveAttribute("src", third);

  await words(page).fill("二本目");
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  await expect(cards(page).last().locator("video")).toBeVisible();
  const next = await keptJob(page, "二本目");
  // the depot's picture, then the two frames at the size of the video
  expect(next?.pictures.refs).toMatchObject([
    { width: 32, height: 18 },
    { width: 160, height: 96 },
    { width: 160, height: 96 },
  ]);
});

test("a still is used next as a picture of what the form orders, which goes on ordering it", async ({
  page,
}) => {
  await page.goto("/");
  await orderStill(page, "窓辺で眠る猫");
  const id = (await cards(page).last().getAttribute("id"))!.replace("job-", "");
  // the card of the still, whatever is ordered after it
  const card = page.locator(`#job-${id}`);
  await unfold(card);
  const use = card.getByRole("button", { name: "次に使う" });
  await expect(use).toHaveAttribute("aria-expanded", "false");
  await use.click();
  await expect(use).toHaveAttribute("aria-expanded", "true");
  const next = card.getByRole("group", { name: "この静止画を次に使う" });
  // the form orders a still: the still is changed once more, or is one of its references
  await expect(sentTo(next)).toHaveText(["元画像", "設定画"]);
  await shot(page, "still-use-dark");

  // a reference picture goes after the one there; the picture to change stays as it was
  await pictureInto(page, "元画像", "元画像を選ぶ");
  const base = (await shown(page, "元画像").getAttribute("src"))!;
  await slot(page, "設定画").getByRole("button").click();
  const picker = page.getByRole("dialog", { name: "設定画を選ぶ" });
  await stockTab(picker, "depot").click();
  await picker.getByRole("button", { name: "執務室" }).click();
  await picker.getByRole("button", { name: "1 枚を入れる" }).click();
  await sendTo(next, "設定画").click();
  await expect(kind(page, "静止画")).toBeChecked();
  await expect(shown(page, "設定画 1")).toHaveAttribute(
    "src",
    /^\/api\/depot\/thumb\//,
  );
  // a copy of the still of the take on show, which the form holds as its own
  await expect(shown(page, "設定画 2")).toHaveAttribute("src", /^blob:/);
  await expect(shown(page, "元画像")).toHaveAttribute("src", base);

  // the picture to change: the still once more
  await sendTo(next, "元画像").click();
  await expect(kind(page, "静止画")).toBeChecked();
  await expect(shown(page, "元画像")).not.toHaveAttribute("src", base);
  await expect(shown(page, "元画像")).toHaveAttribute("src", /^blob:/);
  await stillWords(page).fill("猫に帽子をかぶせる");
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  await expect(cards(page).last()).toHaveAttribute("data-phase", "done");
  const changed = await keptJob(page, "猫に帽子をかぶせる");
  expect(changed?.kind).toBe("still");
  expect(changed?.pictures.base).toMatchObject({ width: 64, height: 36 });
  expect(changed?.pictures.refs).toHaveLength(2);

  // the form orders a video: the still is one of its ends; the form stays a video
  await pickKind(page, "動画");
  await expect(sentTo(next)).toHaveText(["開始画", "終了画", "設定画"]);
  await sendTo(next, "終了画").click();
  await expect(kind(page, "動画")).toBeChecked();
  await expect(shown(page, "終了画")).toHaveAttribute("src", /^blob:/);
  await pictureInto(page, "開始画", "開始画を選ぶ");
  const chosen = (await shown(page, "開始画").getAttribute("src"))!;
  await sendTo(next, "開始画").click();
  await expect(kind(page, "動画")).toBeChecked();
  await expect(shown(page, "開始画")).not.toHaveAttribute("src", chosen);
  await expect(shown(page, "開始画")).toHaveAttribute("src", /^blob:/);
  await words(page).fill("猫が起きる");
  await make(page).click();
  await expect(cards(page).last().locator("video")).toBeVisible();
  const video = await keptJob(page, "猫が起きる");
  expect(video?.kind).toBe("video");
  expect(video?.pictures.first, "the still, as the fake made it").toMatchObject(
    { width: 64 },
  );
  expect(video?.pictures.refs).toHaveLength(2);
  await use.click();
  await expect(next).toHaveCount(0);
});

test("the prompt of a still is written, changed, translated anew and used as it is", async ({
  page,
}) => {
  await page.goto("/");
  await pickKind(page, "静止画");
  await stillWords(page).fill("窓辺で眠る猫");
  await switchEditing(page);
  await write(page).click();
  await expect(stillPrompt(page)).toHaveValue(
    "Make it: 窓辺で眠る猫. Keep the light. A plain photograph.",
  );
  expect(
    (asked().at(-1) as { asked?: string }).asked,
    "asked as for a still",
  ).toBe("still_prompt");
  expect(calls("comfyui", "/prompt"), "nothing is made yet").toHaveLength(0);

  // a passage is translated anew
  await stillPrompt(page).evaluate((box: HTMLTextAreaElement) => {
    const at = box.value.indexOf("Keep the light.");
    box.focus();
    box.setSelectionRange(at, at + "Keep the light.".length);
  });
  await page.keyboard.up("Shift");
  await again(page).click();
  await expect(japanese(page)).toHaveValue("訳: Keep the light.");
  await japanese(page).fill("光はそのまま。");
  await toEnglish(page).click();
  await replace(page).click();
  const changed =
    "Make it: 窓辺で眠る猫. EN: 光はそのまま。 A plain photograph.";
  await expect(stillPrompt(page)).toHaveValue(changed);

  // the kind of what is ordered is part of what the prompt was written from
  await pickKind(page, "動画");
  await expect(
    page.getByText("指示や絵を変えた分は、書かせ直すと prompt に入ります"),
  ).toBeVisible();
  await pickKind(page, "静止画");
  await expect(
    page.getByText("指示や絵を変えた分は、書かせ直すと prompt に入ります"),
  ).toHaveCount(0);

  await make(page).click();
  await expect(cards(page).last()).toHaveAttribute("data-phase", "done");
  expect(made(), "as it stood in the form").toEqual([changed]);
  expect(asked().filter((one) => !one.to)).toHaveLength(1);
});

/** A reply of the reader of a prompt: the light is kept where the words replace the background. */
const LIGHT_KEPT = JSON.stringify({
  orders: [1, 3].map((n) => ({
    words: "",
    by: [n],
    back: "",
    same: "yes",
    note: "",
  })),
  stays: [
    {
      thing: "the light",
      fate: "gone with the background",
      note: "背景を替えるのに、光を残すと書いています。",
    },
  ],
});

test("where the prompt of a still differs from the words, it is said under the prompt and on the card", async ({
  page,
}) => {
  await page.goto("/");
  await pickKind(page, "静止画");
  await stillWords(page).fill("背景を浜辺にする");
  await pictureInto(page, "元画像", "元画像を選ぶ");
  await switchEditing(page);
  // the reader finds the light kept, in the answer and in the answer written again
  set("llm_check", `${LIGHT_KEPT}\n${LIGHT_KEPT}\n`);
  await write(page).click();
  await expect(stillPrompt(page)).toHaveValue(/Make it: 背景を浜辺にする\./);
  const differs = page.getByRole("status").filter({
    hasText:
      "prompt が指示と食い違う所: 「背景を替えるのに、光を残すと書いています。」",
  });
  await expect(differs).toBeVisible();
  await expect(differs).toHaveClass(/danger/);
  // it wraps where the window is narrow, in either theme
  for (const theme of ["dark", "light"] as const) {
    for (const width of [400, 320]) {
      await test.step(`${theme}, ${width}px`, async () => {
        await page.emulateMedia({ colorScheme: theme });
        await page.setViewportSize({ width, height: 800 });
        await expect(differs).toBeVisible();
        expect(await overflow(page)).toBe(0);
        await shot(page, `still-differs-${theme}-${width}`);
      });
    }
  }
  await page.setViewportSize({ width: 1280, height: 720 });
  await shot(page, "still-differs");
  expect(
    asked().map((one) => one.asked),
    "written, read, written again, read again",
  ).toEqual(["still_prompt", "prompt_check", "still_prompt", "prompt_check"]);

  // written anew, with nothing found: the line is gone, and nothing holds its place
  await write(page).click();
  await expect(differs).toHaveCount(0);
  await expect(page.locator(".note.danger")).toHaveCount(0);

  // a job whose prompt the LLM wrote, with a difference left: its card tells it
  await switchEditing(page);
  set("llm_check", `${LIGHT_KEPT}\n${LIGHT_KEPT}\n`);
  await make(page).click();
  const card = cards(page).last();
  await expect(card).toHaveAttribute("data-phase", "done");
  await unfold(card);
  await card.getByText("詳しく").click();
  await expect(card.locator(".said")).toHaveText(
    /^「背景を浜辺にする」の絵です。\s+（prompt が指示と食い違う所: 「背景を替えるのに、光を残すと書いています。」）$/,
  );
  await shot(page, "still-differs-card");
});

test("a still is ordered and used next with the keyboard alone", async ({
  page,
}) => {
  await page.goto("/");
  await words(page).focus();
  await page.keyboard.press("Shift+Tab");
  await expect(kind(page, "動画")).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await expect(kind(page, "静止画")).toBeChecked();
  await page.keyboard.press("Tab");
  await expect(stillWords(page)).toBeFocused();
  await page.keyboard.type("窓辺で眠る猫");
  await page.keyboard.press("Control+Enter");
  const card = cards(page).last();
  await expect(card).toHaveAttribute("data-phase", "done");
  // the card is opened from the keyboard as well
  await opener(card).focus();
  await page.keyboard.press("Enter");
  await expect(picture(card)).toBeVisible();

  // what the still is used as next: opened, chosen and closed from the keyboard
  const use = card.getByRole("button", { name: "次に使う" });
  await use.focus();
  await page.keyboard.press("Enter");
  const next = card.getByRole("group", { name: "この静止画を次に使う" });
  await expect(sendTo(next, "元画像")).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(sendTo(next, "設定画")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(kind(page, "静止画")).toBeChecked();
  await expect(
    page.getByRole("button", { name: "設定画を替える" }),
  ).toHaveCount(1);
  await expect(
    sendTo(next, "設定画"),
    "the focus stays where it was pressed",
  ).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Enter");
  await expect(
    slot(page, "元画像").getByRole("button", { name: "元画像を替える" }),
  ).toBeVisible();
  await shot(page, "still-keyboard-dark", true);
});

test("a still under an R18 label shows under its tab alone", async ({
  page,
  request,
}) => {
  await page.goto("/");
  await addLabel(page, "別室", "R18");
  await expect(tab(page, "別室 R18")).toHaveAttribute("aria-selected", "true");
  await orderStill(page, "窓辺で眠る猫");
  const all = (await (await request.get("/api/jobs")).json()) as Listed;
  expect(all.jobs, "the list that names no label").toEqual([]);
  // the form of the other side holds nothing of it
  await tab(page, "未分類").click();
  await expect(cards(page)).toHaveCount(0);
  await expect(kind(page, "動画")).toBeChecked();
  await expect(words(page)).toHaveValue("");
  await tab(page, "別室 R18").click();
  await expect(cards(page).last()).toHaveAttribute("data-phase", "done");
  await expect(kind(page, "静止画")).toBeChecked();
});

test("reference pictures that are too many for what is ordered are said before the order is sent", async ({
  page,
}) => {
  await page.goto("/");
  await pickKind(page, "静止画");
  await stillWords(page).fill("猫に帽子をかぶせる");
  // four reference pictures: a still takes them, a video of this desk takes three
  await slot(page, "設定画", { exact: true }).getByRole("button").click();
  const picker = page.getByRole("dialog", { name: "設定画を選ぶ" });
  const chooser = page.waitForEvent("filechooser");
  await picker.getByRole("button", { name: "ファイルから" }).click();
  await (
    await chooser
  ).setFiles(
    [1, 2, 3, 4].map((n) => ({
      name: `ref${n}.png`,
      mimeType: "image/png",
      buffer: PNG,
    })),
  );
  await expect(
    page.getByRole("button", { name: /^設定画 \dを替える$/ }),
  ).toHaveCount(4);
  await pickKind(page, "動画");
  await expect(
    page.getByRole("button", { name: /^設定画 \dを替える$/ }),
    "the pictures stay in the form",
  ).toHaveCount(4);
  await make(page).click();
  await expect(page.getByRole("alert")).toHaveText(
    "設定画は 3 枚までです（1 枚を外してください）",
  );
  expect(calls("comfyui", "/prompt"), "nothing was ordered").toHaveLength(0);
  await expect(cards(page)).toHaveCount(0);
  // one less, and the video is made
  await slot(page, "設定画 4").getByRole("button", { name: /外す/ }).click();
  await make(page).click();
  await expect(cards(page).last().locator("video")).toBeVisible();
});

test("stills fit, in the form and in the list @scene", async ({ page }) => {
  // each step has the time a test has
  test.setTimeout(8 * 30_000);
  await onScene(page, "empty", nothing, fresh);
  for (const theme of ["dark", "light"] as const) {
    for (const width of [1280, 800, 400, 320]) {
      await test.step(`${theme}, ${width}px`, async () => {
        // the step before made stills and a video
        await rewind(page, "empty");
        const long =
          "窓辺に座っている猫の毛を真っ白にして、首に赤くて大きいリボンを結び、窓の外を夜の雨の街に変えて、鉢植えの隣に小さな木の札を立てる";
        await page.emulateMedia({ colorScheme: theme });
        await page.setViewportSize({ width, height: 800 });
        await page.goto("/");
        await pickKind(page, "静止画");
        await stillWords(page).fill(long);
        await pictureInto(page, "元画像", "元画像を選ぶ");
        await pictureInto(page, "設定画", "設定画を選ぶ");
        await model(page).selectOption(IMAGE_B);
        // the model and the main button stand in one row, within the page
        const select = (await model(page).boundingBox())!;
        const button = (await make(page).boundingBox())!;
        expect(select.x).toBeGreaterThanOrEqual(0);
        expect(select.x + select.width).toBeLessThanOrEqual(button.x);
        expect(button.x + button.width).toBeLessThanOrEqual(width);
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await make(page).click();
        await expect(cards(page).last()).toHaveAttribute("data-phase", "done");
        // a still that failed, and a video beside them
        set("comfy_error");
        await stillWords(page).fill("失敗する静止画");
        await make(page).click();
        await expect(cards(page).last()).toContainText(
          "ComfyUI で静止画を作れませんでした",
        );
        clear("comfy_error");
        await pickKind(page, "動画");
        await order(page, "一本目");
        expect(await overflow(page)).toBeLessThanOrEqual(0);

        // what a still is used as next, and the frame of a video that becomes one
        await unfold(cards(page).first());
        await unfold(cards(page).last());
        await cards(page)
          .first()
          .getByRole("button", { name: "次に使う" })
          .click();
        await cards(page)
          .last()
          .getByRole("button", { name: "コマを切り出す" })
          .click();
        for (const row of [
          cards(page)
            .first()
            .getByRole("group", { name: "この静止画を次に使う" }),
          cards(page).last().getByRole("group", { name: "コマを切り出す" }),
        ]) {
          for (const one of await row.getByRole("button").all()) {
            const at = (await one.boundingBox())!;
            expect(at.x).toBeGreaterThanOrEqual(0);
            expect(at.x + at.width).toBeLessThanOrEqual(width);
          }
        }
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `stills-${theme}-${width}`);

        // the prompt of a still, written into the form
        await pickKind(page, "静止画");
        await switchEditing(page);
        await write(page).click();
        await expect(stillPrompt(page)).toHaveValue(/^<Picture 1> shows/);
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `still-prompt-${theme}-${width}`);
        // one column, or two
        const form = (await page.locator("form.order").boundingBox())!;
        const list = (await page.locator(".shelf").boundingBox())!;
        if (width >= 800) {
          expect(form.x).toBeGreaterThan(list.x + list.width - 1);
        } else {
          expect(form.y + form.height).toBeLessThanOrEqual(list.y + 1);
        }
      });
    }
  }
});

test("a still is made by a model of the third family, which reads its pictures under its own tags", async ({
  page,
}) => {
  await page.goto("/");
  await pickKind(page, "静止画");
  await stillWords(page).fill("猫に帽子をかぶせる");
  await pictureInto(page, "元画像", "元画像を選ぶ");
  await pictureInto(page, "設定画", "設定画を選ぶ");
  await model(page).selectOption(IMAGE_Q);
  await make(page).click();
  const card = cards(page).last();
  await expect(card).toHaveAttribute("data-phase", "done");
  await unfold(card);
  await expect(picture(card)).toBeVisible();
  await expect
    .poll(() =>
      picture(card).evaluate((img: HTMLImageElement) => img.naturalWidth),
    )
    .toBe(64);

  // the LLM is told the pictures by the tags of the model and the names of their places,
  // and ComfyUI by the tags
  expect(writings().at(-1)!.texts).toEqual([
    "The picture to change, <image1> (the user calls it 元画像):",
    "Reference image <image2> (the user calls it 設定画 or 設定画1):",
    "The request:\n猫に帽子をかぶせる",
  ]);
  const graph = graphs().at(-1)!;
  expect(graph["133"].class_type).toBe("TextEncodeQwenImage21");
  expect(graph["133"].inputs["images.image_1"]).toBeTruthy();
  expect(graph["133"].inputs["images.image_2"]).toBeTruthy();
  expect(graph["133"].inputs.prompt).toMatch(
    /^<image1> shows the thing 1\. <image2> shows the thing 2\. /,
  );
  expect(graph["136"].inputs.unet_name).toBe("image-q.safetensors");
  expect(
    Object.values(graph).map((node) => node.class_type),
    "decoded by the pixel head",
  ).toContain("QwenImage21PixelDecode");

  await card.getByText("詳しく").click();
  await expect(card.locator(".made")).toHaveText(
    /^seed \d+・画像 Q（3 step・euler・2MP・PixelHead）$/,
  );
  await expect(card.locator("pre")).toContainText(
    "<image1> shows the thing 1.",
  );

  // put back with its prompt to be changed: the model, and the prompt in the tags it reads
  await model(page).selectOption("画像 A");
  await card.getByRole("button", { name: "この prompt を直して作る" }).click();
  await expect(model(page)).toHaveValue(IMAGE_Q);
  await expect(stillWords(page)).toHaveValue("猫に帽子をかぶせる");
  await expect(stillPrompt(page)).toHaveValue(
    /^<image1> shows the thing 1\. <image2> shows the thing 2\. /,
  );
});

test("a prompt written for one image model is made by another: its tags are rewritten for it", async ({
  page,
}) => {
  await page.goto("/");
  await pickKind(page, "静止画");
  await stillWords(page).fill("猫の毛を白くする");
  await pictureInto(page, "元画像", "元画像を選ぶ");
  await model(page).selectOption("画像 A");
  await switchEditing(page);
  await write(page).click();
  await expect(stillPrompt(page)).toHaveValue(
    /^<Picture 1> shows the thing 1\./,
  );
  const written = await stillPrompt(page).inputValue();

  // another model is chosen: the prompt stays as the user sees it, and nothing asks to
  // write it anew
  await model(page).selectOption(IMAGE_Q);
  await expect(stillPrompt(page)).toHaveValue(written);
  await expect(
    page.getByText("指示や絵を変えた分は、書かせ直すと prompt に入ります"),
  ).toHaveCount(0);
  await make(page).click();
  const card = cards(page).last();
  await expect(card).toHaveAttribute("data-phase", "done");
  await unfold(card);
  await expect(picture(card)).toBeVisible();
  // ComfyUI is sent the tags the model reads, and the card shows what was sent
  const sent = written.replaceAll("<Picture 1>", "<image1>");
  expect(made().at(-1)).toBe(sent);
  expect(graphs().at(-1)!["133"].class_type).toBe("TextEncodeQwenImage21");
  await card.getByText("詳しく").click();
  await expect(card.locator("pre")).toHaveText(sent);
  expect(writings(), "the LLM wrote once").toHaveLength(1);

  // written for the model of the third family, the prompt calls its one picture
  // "the image" and names it by no tag
  await write(page).click();
  const plain =
    "Make it: 猫の毛を白くする. It looks new. Keep the light. Everything else stays.";
  await expect(stillPrompt(page)).toHaveValue(plain);
  // and is made by a model of the other form as it stands: nothing is added to it
  await model(page).selectOption(IMAGE_B);
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  await expect(cards(page).last()).toHaveAttribute("data-phase", "done");
  expect(made().at(-1)).toBe(plain);
  expect(graphs().at(-1)!["133"].class_type).toBe("PH3ImageConditioning");
});

test("the prompt of a still of the third family is written, translated anew and made", async ({
  page,
}) => {
  await page.goto("/");
  await pickKind(page, "静止画");
  await stillWords(page).fill("猫の毛を白くする");
  await pictureInto(page, "元画像", "元画像を選ぶ");
  await pictureInto(page, "設定画", "設定画を選ぶ");
  await model(page).selectOption(IMAGE_Q);
  await switchEditing(page);
  await write(page).click();
  const written =
    "<image1> shows the thing 1. <image2> shows the thing 2. Make it: 猫の毛を白くする. It looks new. Keep the light. Everything else stays.";
  await expect(stillPrompt(page)).toHaveValue(written);

  // the sentence that names the picture is translated anew: its tag is kept both ways
  await stillPrompt(page).evaluate((box: HTMLTextAreaElement) => {
    const passage = "<image1> shows the thing 1.";
    box.focus();
    box.setSelectionRange(0, passage.length);
  });
  await page.keyboard.up("Shift");
  await again(page).click();
  await expect(japanese(page)).toHaveValue("訳: <image1> shows the thing 1.");
  // an LLM that drops the tag is asked again, and keeps it then
  set("llm_loses", "<image1>");
  await japanese(page).fill("<image1> は白い猫です。");
  await toEnglish(page).click();
  await expect(retranslate(page).getByLabel("新しい英文")).toHaveText(
    "EN: <image1> は白い猫です。",
  );
  await expect(retranslate(page).getByText(/訳に残らなかった部分/)).toHaveCount(
    0,
  );
  clear("llm_loses");
  await replace(page).click();
  const changed = written.replace(
    "<image1> shows the thing 1.",
    "EN: <image1> は白い猫です。",
  );
  await expect(stillPrompt(page)).toHaveValue(changed);

  await make(page).click();
  await expect(cards(page).last()).toHaveAttribute("data-phase", "done");
  expect(made(), "as it stood in the form").toEqual([changed]);
  expect(graphs().at(-1)!["133"].class_type).toBe("TextEncodeQwenImage21");
});

test("a ComfyUI that lacks the pixel head says so on the card", async ({
  page,
}) => {
  set("comfy_lacks", "QwenImage21Pixel");
  await page.goto("/");
  await pickKind(page, "静止画");
  await stillWords(page).fill("猫の毛を白くする");
  await model(page).selectOption(IMAGE_Q);
  await make(page).click();
  const failed = cards(page).last();
  await expect(failed.getByRole("status")).toHaveText(
    "ComfyUI で静止画を作れませんでした",
  );
  await unfold(failed);
  await failed.getByText("詳しく").click();
  await expect(failed).toContainText(
    "Node 'QwenImage21PixelDecode' not found. The custom node may not be installed.",
  );
  // a model that is decoded by the VAE is made all the same
  await model(page).selectOption(IMAGE_Q_FULL);
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  await expect(cards(page).last()).toHaveAttribute("data-phase", "done");
});

test("stills of the third family fit, in the form and in the list @scene", async ({
  page,
}) => {
  // each step has the time a test has
  test.setTimeout(6 * 30_000);
  await onScene(page, "empty", nothing, fresh);
  for (const theme of ["dark", "light"] as const) {
    for (const width of [1280, 400, 320]) {
      await test.step(`${theme}, ${width}px`, async () => {
        // the step before made stills
        await rewind(page, "empty");
        await page.emulateMedia({ colorScheme: theme });
        await page.setViewportSize({ width, height: 800 });
        await page.goto("/");
        await pickKind(page, "静止画");
        await stillWords(page).fill(
          "窓辺に座っている猫の毛を真っ白にして、首に赤くて大きいリボンを結ぶ",
        );
        await pictureInto(page, "元画像", "元画像を選ぶ");
        await pictureInto(page, "設定画", "設定画を選ぶ");
        await model(page).selectOption(IMAGE_Q_FULL);
        // the model and the main button stand in one row, within the page
        const select = (await model(page).boundingBox())!;
        const button = (await make(page).boundingBox())!;
        expect(select.x).toBeGreaterThanOrEqual(0);
        expect(select.x + select.width).toBeLessThanOrEqual(button.x);
        expect(button.x + button.width).toBeLessThanOrEqual(width);
        await make(page).click();
        const card = cards(page).last();
        await expect(card).toHaveAttribute("data-phase", "done");
        await unfold(card);
        await expect(picture(card)).toBeVisible();
        // what it was made with: the longest such line, and the prompt with its tags
        await card.getByText("詳しく").click();
        await expect(card.locator(".made")).toHaveText(
          /（35 step・er_sde・simple・1MP・CFG 5・LoRA 1）$/,
        );
        await expect(card.locator("pre")).toContainText("<image1> shows");
        expect(await overflow(page)).toBeLessThanOrEqual(0);

        // a still the pixel head could not make, with what ComfyUI said
        set("comfy_lacks", "QwenImage21Pixel");
        await model(page).selectOption(IMAGE_Q);
        await make(page).click();
        const failed = cards(page).last();
        await expect(failed.getByRole("status")).toHaveText(
          "ComfyUI で静止画を作れませんでした",
        );
        await unfold(failed);
        await failed.getByText("詳しく").click();
        await expect(failed).toContainText(
          "The custom node may not be installed.",
        );
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `stills-third-${theme}-${width}`);

        // the prompt of a still of the family, written into the form
        await switchEditing(page);
        await write(page).click();
        await expect(stillPrompt(page)).toHaveValue(/^<image1> shows/);
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `still-third-prompt-${theme}-${width}`);
      });
    }
  }
});

// ---- the two halves of the window, and the cards folded into rows ----

/** What the six cards of `six` were ordered with, in their order. */
const SIX = [
  "猫が窓の外を見る",
  "りんごが机の上で転がる",
  "色の板がゆっくり回る",
  "青い空と白い雲",
  "犬が庭を走る",
  "鳥が木の枝にとまる",
];

/**
 * Lists six jobs under the open tab: three finished videos, a finished still, one that
 * failed and one in the making, which is held there.
 */
const six = prep("six", async (page: Page) => {
  for (const text of SIX.slice(0, 3)) {
    await order(page, text);
  }
  await orderStill(page, SIX[3]);
  await pickKind(page, "動画");
  set("llm_down");
  await words(page).fill(SIX[4]);
  await make(page).click();
  await expect(cards(page).last().getByRole("status")).toHaveText(
    "prompt を書けませんでした",
  );
  clear("llm_down");
  set("hold");
  await words(page).fill(SIX[5]);
  await make(page).click();
  await expect(cards(page).last().getByRole("status")).toContainText(
    /生成中 \d:\d\d/,
  );
  await expect(cards(page)).toHaveCount(6);
});

/** Where the list and the form (or the stage) lie: the left and the right column, or one above the other. */
async function columns(page: Page) {
  return page.evaluate(() => {
    const desk = document.querySelector<HTMLElement>(".desk")!;
    const style = getComputedStyle(desk);
    const right = document.querySelector<HTMLElement>(
      ".desk > .screen, .desk > .order:not([hidden])",
    )!;
    const box = (element: Element) => {
      const { x, y, width, height } = element.getBoundingClientRect();
      return { x, y, width, height };
    };
    return {
      tracks: style.gridTemplateColumns
        .split(" ")
        .map((track) => parseFloat(track)),
      gap: parseFloat(style.columnGap),
      padding: [parseFloat(style.paddingLeft), parseFloat(style.paddingRight)],
      desk: box(desk),
      shelf: box(document.querySelector(".desk > .shelf")!),
      right: box(right),
      window: innerWidth,
    };
  });
}

/** The list and the form (or the stage) are the two halves of the whole window, inside its padding. */
async function halves(page: Page) {
  const at = await columns(page);
  expect(at.tracks).toHaveLength(2);
  expect(Math.abs(at.tracks[0] - at.tracks[1])).toBeLessThanOrEqual(1);
  expect(at.desk.x).toBe(0);
  expect(at.desk.width).toBe(at.window);
  expect(at.shelf.x).toBeCloseTo(at.padding[0], 0);
  expect(at.shelf.width).toBeCloseTo(at.tracks[0], 0);
  expect(at.padding[0] + at.tracks[0] + at.gap + at.tracks[1]).toBeCloseTo(
    at.window - at.padding[1],
    0,
  );
  // the form, or the stage, is the right half
  expect(at.right.x + at.right.width / 2).toBeGreaterThan(at.window / 2);
  expect(await overflow(page)).toBeLessThanOrEqual(0);
}

/** Whether each card is open, in their order. */
async function opened(page: Page): Promise<boolean[]> {
  return cards(page)
    .locator(":scope > .toggle")
    .evaluateAll((rows) =>
      rows.map((row) => row.getAttribute("aria-expanded") === "true"),
    );
}

test("from 800px the list and the form are the two halves of the whole window; below it, one column @scene", async ({
  page,
}) => {
  await onScene(page, "six", six, fresh);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/");
  await expect(cards(page)).toHaveCount(6);
  for (const [width, height] of [
    [1280, 800],
    [1920, 1080],
    [800, 700],
  ]) {
    await page.setViewportSize({ width, height });
    await halves(page);
  }
  for (const [width, height] of [
    [799, 700],
    [400, 800],
    [320, 800],
  ]) {
    await page.setViewportSize({ width, height });
    const at = await columns(page);
    expect(at.tracks, `${width}px`).toHaveLength(1);
    // the form first, the list under it
    expect(at.right.y + at.right.height).toBeLessThanOrEqual(at.shelf.y);
    expect(at.right.x).toBeCloseTo(at.shelf.x, 0);
    expect(await overflow(page), `${width}px`).toBeLessThanOrEqual(0);
  }
});

test("every card is folded into one row at first, and all six fit in the window @scene", async ({
  page,
}) => {
  await onScene(page, "six", six, fresh);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/");
  await expect(cards(page)).toHaveCount(6);
  await page.reload();
  await expect(cards(page)).toHaveCount(6);
  expect(await opened(page)).toEqual([
    false,
    false,
    false,
    false,
    false,
    false,
  ]);
  for (const [n, text] of SIX.entries()) {
    const card = cards(page).nth(n);
    const box = (await card.boundingBox())!;
    expect(Math.abs(box.height - 64), text).toBeLessThanOrEqual(4);
    // within the window, without a scroll
    expect(box.y).toBeGreaterThanOrEqual(0);
    expect(box.y + box.height).toBeLessThanOrEqual(800);
    await expect(card.locator(".words")).toHaveText(text);
    await expect(card.locator(".words")).toBeVisible();
  }
  expect(await page.evaluate(() => window.scrollY)).toBe(0);
  // no player and none of the buttons of a card
  await expect(cards(page).locator("video[controls]")).toHaveCount(0);
  for (const name of [
    "消す",
    "直して作る",
    "同じ内容でもう一度作る",
    "止める",
  ]) {
    await expect(
      cards(page).getByRole("button", { name, exact: true }),
    ).toHaveCount(0);
  }
  await expect(cards(page).getByText("詳しく")).toHaveCount(0);
  // the videos and the still show a small picture; the rest none
  for (const n of [0, 1, 2]) {
    await expect(cards(page).nth(n).locator("video")).toBeVisible();
  }
  await expect(cards(page).nth(3).locator("img.thumb")).toBeVisible();
  for (const n of [4, 5]) {
    await expect(cards(page).nth(n).locator("video, img")).toHaveCount(0);
  }
  // where the failed one and the one in the making stand
  await expect(cards(page).nth(4).getByRole("status")).toHaveText(
    "prompt を書けませんでした",
  );
  await expect(cards(page).nth(4).locator(".danger svg")).toBeVisible();
  await expect(cards(page).nth(5).getByRole("status")).toContainText(
    /生成中 \d:\d\d/,
  );
  await expect(cards(page).nth(5).locator(".spinner")).toBeVisible();
  await shot(page, "folded-dark-1280");
});

test("a row opens its card when pressed, and folds it when pressed again @scene", async ({
  page,
}) => {
  await onScene(page, "six", six, fresh);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/");
  await expect(cards(page)).toHaveCount(6);
  const card = cards(page).nth(1);
  // pressed on its words
  const words = (await card.locator(".words").boundingBox())!;
  await page.mouse.click(words.x + 10, words.y + words.height / 2);
  await expect(opener(card)).toHaveAttribute("aria-expanded", "true");
  expect(await opened(page)).toEqual([false, true, false, false, false, false]);
  await expect(card.locator("video[controls]")).toBeVisible();
  await expect(card.getByRole("button", { name: "消す" })).toBeVisible();
  await expect(
    card.getByRole("button", { name: "コマを切り出す" }),
  ).toBeVisible();
  await expect(card.getByText("詳しく")).toBeVisible();
  // the words show once: in the row, all of them
  await expect(card.getByText(SIX[1], { exact: true })).toHaveCount(1);
  await shot(page, "opened-dark-1280");
  // pressed again, on its chevron
  const chevron = (await card.locator(".chevron").boundingBox())!;
  await page.mouse.click(
    chevron.x + chevron.width / 2,
    chevron.y + chevron.height / 2,
  );
  await expect(opener(card)).toHaveAttribute("aria-expanded", "false");
  await expect(card.locator("video[controls]")).toHaveCount(0);
  // the small picture opens it as well
  const thumb = (await card.locator("video").boundingBox())!;
  await page.mouse.click(thumb.x + thumb.width / 2, thumb.y + thumb.height / 2);
  await expect(opener(card)).toHaveAttribute("aria-expanded", "true");
  // the still opens to its picture, the failed job to why it failed
  await unfold(cards(page).nth(3));
  await expect(picture(cards(page).nth(3))).toBeVisible();
  await unfold(cards(page).nth(4));
  await cards(page).nth(4).getByText("詳しく").click();
  await expect(cards(page).nth(4)).toContainText("HTTP 500");
  // the one in the making is stopped from inside
  await unfold(cards(page).nth(5));
  await expect(
    cards(page).nth(5).getByRole("button", { name: "止める" }),
  ).toBeVisible();
  // each opened on its own: two and more stay open together
  expect(await opened(page)).toEqual([false, true, false, true, true, true]);
});

test("a row is opened and folded with the keyboard, and shows that it is focused @scene", async ({
  page,
}) => {
  await onScene(page, "six", six, fresh);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/");
  await expect(cards(page)).toHaveCount(6);
  await grip(page, 0).focus();
  await page.keyboard.press("Tab");
  const row = opener(cards(page).nth(0));
  await expect(row).toBeFocused();
  // the row is called by what its job makes and by what it says
  await expect(row).toHaveAccessibleName(`動画 ${SIX[0]}`);
  await expect(opener(cards(page).nth(4))).toHaveAccessibleName(
    `動画 prompt を書けませんでした ${SIX[4]}`,
  );
  const ring = await row.evaluate((element) => {
    const style = getComputedStyle(element);
    return {
      visible: element.matches(":focus-visible"),
      style: style.outlineStyle,
      width: parseFloat(style.outlineWidth),
    };
  });
  expect(ring).toEqual({ visible: true, style: "solid", width: 2 });
  await shot(page, "row-focus-dark-1280", true);
  await page.keyboard.press("Enter");
  await expect(row).toHaveAttribute("aria-expanded", "true");
  await expect(row).toBeFocused();
  await page.keyboard.press("Space");
  await expect(row).toHaveAttribute("aria-expanded", "false");
  await expect(row).toBeFocused();
  // the grip of the next row comes next
  await page.keyboard.press("Tab");
  await expect(grip(page, 1)).toBeFocused();
});

test("cards are folded again after the page is read anew, and after another tab @scene", async ({
  page,
}) => {
  await onScene(page, "six", six, fresh);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/");
  await addLabel(page, "解説");
  await tab(page, "未分類").click();
  await expect(cards(page)).toHaveCount(6);
  await unfold(cards(page).nth(0));
  await unfold(cards(page).nth(2));
  expect(await opened(page)).toEqual([true, false, true, false, false, false]);
  await page.reload();
  await expect(cards(page)).toHaveCount(6);
  expect(await opened(page)).toEqual([
    false,
    false,
    false,
    false,
    false,
    false,
  ]);
  await unfold(cards(page).nth(1));
  await tab(page, "解説").click();
  await expect(page.getByRole("tabpanel", { name: "解説" })).toHaveAttribute(
    "data-state",
    "success",
  );
  await tab(page, "未分類").click();
  await expect(cards(page)).toHaveCount(6);
  expect(await opened(page)).toEqual([
    false,
    false,
    false,
    false,
    false,
    false,
  ]);
});

test("folded rows are put in another order with the mouse and the keys; an open card is open again after a drag @scene", async ({
  page,
}) => {
  await onScene(page, "six", six, fresh);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/");
  await expect(cards(page)).toHaveCount(6);
  // the first is taken below the third
  await take(page, 0);
  await over(page, 2, "lower");
  await expect(mark(page)).toBeVisible();
  await page.mouse.up();
  const moved = [SIX[1], SIX[2], SIX[0], ...SIX.slice(3)];
  await expect.poll(() => listed(page)).toEqual(moved);
  await expect.poll(() => kept(page)).toEqual(moved);
  // and back with the keys
  await grip(page, 2).focus();
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowUp");
  await expect.poll(() => listed(page)).toEqual(SIX);
  await expect.poll(() => kept(page)).toEqual(SIX);

  // the second is open, without the mark of its kind; while the first is held every card
  // is one row, with the mark
  await unfold(cards(page).nth(1));
  await expect(kindMark(cards(page).nth(1))).toHaveCount(0);
  await take(page, 0);
  await shot(page, "folded-held-dark-1280");
  for (const n of [0, 1, 2, 3, 4, 5]) {
    const box = (await cards(page).nth(n).boundingBox())!;
    expect(Math.abs(box.height - 64)).toBeLessThanOrEqual(4);
    await expect(kindMark(cards(page).nth(n))).toBeVisible();
  }
  await expect(cards(page).locator("video[controls]")).toHaveCount(0);
  await over(page, 3, "lower");
  await page.mouse.up();
  const after = [SIX[1], SIX[2], SIX[3], SIX[0], SIX[4], SIX[5]];
  await expect.poll(() => listed(page)).toEqual(after);
  // what was the second is open again, wherever it is now, and has no mark
  expect(await opened(page)).toEqual([true, false, false, false, false, false]);
  await expect(cards(page).nth(0).locator("video[controls]")).toBeVisible();
  await expect(kindMark(cards(page).nth(0))).toHaveCount(0);
  for (const n of [1, 2, 3, 4, 5]) {
    await expect(kindMark(cards(page).nth(n))).toBeVisible();
  }
});

test("while the videos play one after the other, the stage is the right half and the folded rows play from theirs @scene", async ({
  page,
}) => {
  await onScene(page, "six", six, fresh);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/");
  await expect(cards(page)).toHaveCount(6);
  await play(page);
  await halves(page);
  const at = await columns(page);
  expect(at.shelf.x).toBeLessThan(at.right.x);
  expect(await opened(page)).toEqual([
    false,
    false,
    false,
    false,
    false,
    false,
  ]);
  for (const n of [0, 1, 2]) {
    await expect(fromMark(page, n)).toBeVisible();
  }
  for (const n of [3, 4, 5]) {
    await expect(
      cards(page).nth(n).getByRole("button", { name: "この動画から再生する" }),
    ).toHaveCount(0);
  }
  await fromMark(page, 2).click();
  await expect(fromMark(page, 2)).toHaveAttribute("aria-current", "true");
  const card = cards(page).nth(2);
  await expect(card).toHaveClass(/playing/);
  const [border, accent] = await card.evaluate((element) => [
    getComputedStyle(element).borderTopColor,
    getComputedStyle(element).getPropertyValue("--c-accent"),
  ]);
  const probe = await page.evaluate((colour) => {
    const element = document.createElement("i");
    element.style.color = colour;
    document.body.append(element);
    const resolved = getComputedStyle(element).color;
    element.remove();
    return resolved;
  }, accent);
  expect(border).toBe(probe);
  expect(await opened(page)).toEqual([
    false,
    false,
    false,
    false,
    false,
    false,
  ]);
  await shot(page, "folded-playing-dark-1280");
});

test("a new order comes in as a folded row, says how it goes, and stays folded when it is made", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/");
  await order(page, SIX[0]);
  set("hold");
  await words(page).fill(SIX[1]);
  await make(page).click();
  const card = cards(page).nth(1);
  await expect(card.locator(".words")).toHaveText(SIX[1]);
  await expect(opener(card)).toHaveAttribute("aria-expanded", "false");
  await expect(card.getByRole("status")).toContainText(/生成中 0:0\d/);
  const first = await card.getByRole("status").textContent();
  await expect(card.getByRole("status")).not.toHaveText(first!);
  clear("hold");
  await expect(card).toHaveAttribute("data-phase", "done");
  await expect(card.getByRole("status")).toHaveCount(0);
  await expect(card.locator("video")).toBeVisible();
  await expect(card.locator("video[controls]")).toHaveCount(0);
  expect(await opened(page)).toEqual([false, false]);
});

test("folded and open cards fit @scene", async ({ page }) => {
  // each step has the time a test has
  test.setTimeout(8 * 30_000);
  await onScene(page, "six", six, fresh);
  for (const theme of ["dark", "light"] as const) {
    for (const width of [1280, 800, 400, 320]) {
      await test.step(`${theme}, ${width}px`, async () => {
        await page.emulateMedia({ colorScheme: theme });
        await page.setViewportSize({ width, height: 800 });
        await page.goto("/");
        await expect(cards(page)).toHaveCount(6);
        await page.evaluate(() => window.scrollTo(0, 0));
        /** Every part of every row lies inside its card, and the page does not overflow. */
        const fits = async () => {
          expect(await overflow(page)).toBeLessThanOrEqual(0);
          for (const n of [0, 1, 2, 3, 4, 5]) {
            const card = (await cards(page).nth(n).boundingBox())!;
            const parts = await cards(page)
              .nth(n)
              .locator(
                ":scope > .rail, :scope > .kind, :scope > .line, :scope > .marks, :scope > .thumb, :scope > video",
              )
              .evaluateAll((all) =>
                all
                  .filter((part) => part.checkVisibility())
                  .map((part) => {
                    const { x, width } = part.getBoundingClientRect();
                    return { x, right: x + width };
                  }),
              );
            for (const part of parts) {
              expect(part.x).toBeGreaterThanOrEqual(card.x);
              expect(part.right).toBeLessThanOrEqual(card.x + card.width + 0.5);
            }
          }
        };
        await fits();
        // the words of a row are cut short within it, not wrapped
        const line = await cards(page)
          .nth(0)
          .locator(".words")
          .evaluate((words) => getComputedStyle(words).whiteSpace);
        expect(line).toBe("nowrap");
        await shot(page, `folded-${theme}-${width}`);
        await unfold(cards(page).nth(0));
        await unfold(cards(page).nth(4));
        await cards(page).nth(4).getByText("詳しく").click();
        await fits();
        await shot(page, `open-${theme}-${width}`);
        await play(page);
        await expect(closer(page)).toBeInViewport({ ratio: 1 });
        await fits();
        await shot(page, `playing-${theme}-${width}`);
      });
    }
  }
});

// ---- the mark of what a job makes, in its folded row ----

/** What the jobs of `kinds` were ordered with. */
const KINDS = {
  wide: "猫が窓の外を見る",
  tall: "りんごが机の上で転がる",
  square: "色の板がゆっくり回る",
  still: "青い空と白い雲",
  three: "三本の動画",
  long: "白い猫が窓辺で外を眺めてから、ゆっくりと振り向いて尻尾を揺らし、日の当たる床の上で丸くなって眠る",
  failedVideo: "犬が庭を走る",
  failedStill: "鳥が木の枝にとまる",
  stopped: "雪が静かに降る",
  twelve: "十二本の動画",
  making: "波が岩に打ち寄せる",
  waitingStill: "月と星の夜空",
} as const;
/** The jobs of `kinds` that show a small picture: a take of each was made. */
const PICTURED = [
  KINDS.wide,
  KINDS.tall,
  KINDS.square,
  KINDS.still,
  KINDS.three,
  KINDS.long,
  KINDS.twelve,
];

/** Orders through the API under the default label, as another page would: `fields` beside the words. */
async function orderOf(
  page: Page,
  text: string,
  fields: Record<string, string> = {},
) {
  const ordered = await page.request.post("/api/jobs", {
    multipart: { instruction: text, label: "default", ...fields },
  });
  expect(ordered.status(), text).toBe(201);
}

/**
 * Lists twelve jobs under the open tab, videos and stills of every state: made videos of the
 * three shapes (the wide one begins with the colour of the stand-in's still, so that their
 * small pictures look alike), two made stills (one of long words), a video of three takes,
 * a video and a still that failed, a video that was stopped, a video of twelve takes whose
 * last waits, a video that is held in the making and a still that waits behind it.
 */
const kinds = prep("kinds", async (page: Page) => {
  film("kinds-wide.mp4", "0xc8781e", "0x3c78c8", "160x90");
  film("kinds-tall.mp4", "lime", "cyan", "90x160");
  film("kinds-square.mp4", "blue", "magenta", "96x96");
  for (const [file, text, shape] of [
    ["kinds-wide.mp4", KINDS.wide, "wide"],
    ["kinds-tall.mp4", KINDS.tall, "tall"],
    ["kinds-square.mp4", KINDS.square, "square"],
  ]) {
    writeFileSync(join(ROOT, "sample"), file);
    await orderOf(page, text, { shape });
    await takesOver(page, text, 1);
  }
  clear("sample");
  await orderOf(page, KINDS.still, { kind: "still" });
  await takesOver(page, KINDS.still, 1);
  await orderOf(page, KINDS.three);
  await takesOver(page, KINDS.three, 1);
  const three = await heldJob(page, KINDS.three);
  for (let n = 0; n < 2; n += 1) {
    await page.request.post(`/api/jobs/${three.id}/takes`);
  }
  await takesOver(page, KINDS.three, 3);
  await orderOf(page, KINDS.long, { kind: "still" });
  await takesOver(page, KINDS.long, 1);
  set("comfy_error");
  await orderOf(page, KINDS.failedVideo);
  await takesOver(page, KINDS.failedVideo, 1);
  await orderOf(page, KINDS.failedStill, { kind: "still" });
  await takesOver(page, KINDS.failedStill, 1);
  clear("comfy_error");
  set("hold");
  await orderOf(page, KINDS.stopped);
  const stopped = await heldJob(page, KINDS.stopped);
  await page.request.post(`/api/jobs/${stopped.id}/cancel`);
  await takesOver(page, KINDS.stopped, 1);
  clear("hold");
  await orderOf(page, KINDS.twelve);
  await takesOver(page, KINDS.twelve, 1);
  const twelve = await heldJob(page, KINDS.twelve);
  for (let n = 0; n < 10; n += 1) {
    await page.request.post(`/api/jobs/${twelve.id}/takes`);
  }
  await takesOver(page, KINDS.twelve, 11);
  set("hold");
  await orderOf(page, KINDS.making);
  await expect
    .poll(async () => (await heldJob(page, KINDS.making)).takes[0].phase)
    .toBe("generating");
  await page.request.post(`/api/jobs/${twelve.id}/takes`);
  await orderOf(page, KINDS.waitingStill, { kind: "still" });
  await expect(cards(page)).toHaveCount(12);
  await expect(tallied(cardOf(page, KINDS.twelve))).toHaveText("11/12");
});

/** The card of the job ordered with these words. */
const cardOf = (page: Page, text: string) =>
  cards(page).filter({
    has: page.locator(".words", { hasText: new RegExp(`^${text}$`) }),
  });

/** Opens the page on a copy of the scene of `kinds` at `width`, once every card and every small picture is there. */
async function onKinds(
  page: Page,
  width: number,
  theme: "dark" | "light" = "dark",
) {
  await page.emulateMedia({ colorScheme: theme });
  await page.setViewportSize({ width, height: 800 });
  await page.goto("/");
  await expect(cards(page)).toHaveCount(12);
  await pictured(page);
}

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
  right: number;
  middle: number;
}

/** Where the parts of each card's row lie, in their order: the grip, the small picture and the mark of the kind (`null` where they are not shown), the row and the words. */
async function rows(page: Page) {
  return cards(page).evaluateAll((all) =>
    all.map((card) => {
      const box = (selector: string): Box | null => {
        const part = card.querySelector(`:scope > ${selector}`);
        if (!part || !part.checkVisibility()) {
          return null;
        }
        const { x, y, width, height } = part.getBoundingClientRect();
        return {
          x,
          y,
          width,
          height,
          right: x + width,
          middle: y + height / 2,
        };
      };
      return {
        text: card.querySelector(".words")!.textContent!,
        height: card.getBoundingClientRect().height,
        rail: box(".rail")!,
        thumb: box(".thumb"),
        mark: box(".kind svg"),
        row: box(".toggle")!,
        line: box(".line")!,
        marks: box(".marks")!,
        words: (({ x, width }) => ({ x, width }))(
          card.querySelector(".words")!.getBoundingClientRect(),
        ),
      };
    }),
  );
}

/** Expects `actual` to be `expected`, give or take `within`. */
function near(actual: number, expected: number, within: number, what: string) {
  expect(
    Math.abs(actual - expected),
    `${what}: ${actual} for ${expected}`,
  ).toBeLessThanOrEqual(within);
}

/** Keeps what a test measured beside its result, for a person to read: the JSON reporter has it. */
function measured(what: string, value: unknown) {
  test.info().annotations.push({
    type: what,
    description: JSON.stringify(value, (_, one: unknown) =>
      typeof one === "number" ? Math.round(one * 100) / 100 : one,
    ),
  });
}

/**
 * Expects every folded row of the scene to show its mark right of its small picture, or of
 * the grip where it has none, in the middle of the row and 18px square, and its words 12px
 * right of it. Gives back the rows.
 */
async function marked(page: Page) {
  const all = await rows(page);
  for (const one of all) {
    const what = one.text.slice(0, 8);
    expect(one.mark, what).not.toBeNull();
    const mark = one.mark!;
    near(mark.x, (one.thumb ?? one.rail).right + 8, 1, `${what} mark left`);
    near(mark.width, 18, 0.5, `${what} mark width`);
    near(mark.height, 18, 0.5, `${what} mark height`);
    near(mark.middle, one.row.middle, 1, `${what} mark middle`);
    near(one.words.x, mark.right + 12, 1, `${what} words left`);
    near(one.height, 64, 0.5, `${what} row height`);
    // nothing of the end of the row lies over it
    expect(mark.right, what).toBeLessThanOrEqual(one.marks.x);
  }
  return all;
}

/** The colour `variable` stands for on the page, as getComputedStyle gives colours. */
async function resolved(page: Page, variable: string): Promise<string> {
  return page.evaluate((name) => {
    const probe = document.createElement("i");
    probe.style.color = `var(${name})`;
    document.body.append(probe);
    const colour = getComputedStyle(probe).color;
    probe.remove();
    return colour;
  }, variable);
}

test("a folded row tells a video from a still by a mark right of its small picture, or of its grip @scene", async ({
  page,
}) => {
  await onScene(page, "kinds", kinds, fresh);
  await onKinds(page, 1280);
  const all = await marked(page);
  measured("rows at 1280px", all);
  // a small picture beside the mark in the rows of what was made, of every shape; the grip
  // beside it in the rest, with what they say right of it
  const withPicture = all.filter((one) => one.thumb !== null);
  expect(withPicture.map((one) => one.text)).toEqual(PICTURED);
  const widths = withPicture
    .slice(0, 3)
    .map((one) => Math.round(one.thumb!.width));
  expect(widths[0]).toBeGreaterThan(widths[2]);
  expect(widths[2]).toBeGreaterThan(widths[1]);
  for (const text of [
    KINDS.failedVideo,
    KINDS.failedStill,
    KINDS.stopped,
    KINDS.making,
    KINDS.waitingStill,
  ]) {
    const card = cardOf(page, text);
    const mark = (await kindMark(card).boundingBox())!;
    const said = (await card.getByRole("status").boundingBox())!;
    expect(said.x, text).toBeGreaterThanOrEqual(mark.x + mark.width);
  }
  expect(await overflow(page)).toBeLessThanOrEqual(0);

  // drawn in the colour of the words, the same for a video and a still, light and dark
  for (const theme of ["dark", "light"] as const) {
    await page.emulateMedia({ colorScheme: theme });
    const colours = await cards(page)
      .locator(":scope > .kind svg")
      .evaluateAll((marks) => marks.map((one) => getComputedStyle(one).color));
    expect(colours, theme).toHaveLength(12);
    expect(new Set(colours), theme).toEqual(
      new Set([await resolved(page, "--c-on-surface")]),
    );
  }

  // a press on the mark opens its row; open, the card has no mark and its words stand where
  // they stood before there was one
  const card = cardOf(page, KINDS.wide);
  const mark = (await kindMark(card).boundingBox())!;
  await page.mouse.click(mark.x + mark.width / 2, mark.y + mark.height / 2);
  await expect(opener(card)).toHaveAttribute("aria-expanded", "true");
  await expect(kindMark(card)).toHaveCount(0);
  const rail = (await card.locator(":scope > .rail").boundingBox())!;
  const words = (await card.locator(".words").boundingBox())!;
  near(words.x, rail.x + rail.width + 12, 1, "words of the open card");
  measured("open card", { rail: rail.x + rail.width, words: words.x });
  await opener(card).click();
  await expect(kindMark(card)).toBeVisible();
  // the mark is no stop of the keyboard: a row has its grip and itself, as before
  const stops = await page
    .getByRole("list", { name: "作った動画" })
    .evaluate(
      (list) =>
        [
          ...list.querySelectorAll<HTMLElement>(
            "a[href], button, input, select, textarea, video[controls], [tabindex]",
          ),
        ].filter(
          (one) =>
            one.tabIndex >= 0 &&
            !(one as HTMLButtonElement).disabled &&
            one.checkVisibility(),
        ).length,
    );
  expect(stops).toBe(2 * 12);
});

test("the marks of the kinds stay clear of the marks at the end of the rows while the videos play @scene", async ({
  page,
}) => {
  await onScene(page, "kinds", kinds, fresh);
  for (const width of [1280, 400, 320]) {
    await onKinds(page, width);
    await play(page);
    const all = await rows(page);
    const playing = await cards(page)
      .locator(".marks")
      .evaluateAll((ends) =>
        ends.map((end) => end.querySelector(".from") !== null),
      );
    // every video that is joined plays from its row
    expect(
      playing.filter((one) => one),
      `${width}px`,
    ).toHaveLength(5);
    for (const one of all) {
      expect(one.mark, `${width}px ${one.text}`).not.toBeNull();
      expect(one.mark!.right, `${width}px ${one.text}`).toBeLessThanOrEqual(
        one.marks.x,
      );
      expect(one.mark!.right, `${width}px ${one.text}`).toBeLessThanOrEqual(
        one.words.x,
      );
    }
    expect(await overflow(page), `${width}px`).toBeLessThanOrEqual(0);
    // the narrowest row keeps room for three letters of its words
    const twelve = all.find((one) => one.text === KINDS.twelve)!;
    measured(`words of the twelve takes, playing at ${width}px`, twelve.words);
    expect(twelve.words.width, `${width}px`).toBeGreaterThanOrEqual(45);
  }
});

test("the marks of the kinds fit, light and dark, at every width @scene", async ({
  page,
}) => {
  // each step has the time a test has
  test.setTimeout(8 * 30_000);
  await onScene(page, "kinds", kinds, fresh);
  for (const theme of ["dark", "light"] as const) {
    for (const width of [1280, 800, 400, 320]) {
      await test.step(`${theme}, ${width}px`, async () => {
        await onKinds(page, width, theme);
        const all = await marked(page);
        // below 360px the rows keep their room for the words: no small picture, the mark stays
        expect(
          all.filter((one) => one.thumb !== null).map((one) => one.text),
        ).toEqual(width < 360 ? [] : PICTURED);
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await shot(page, `kinds-${theme}-${width}`);
      });
    }
  }
});

// The takes of a job: what is made once over with a seed of its own, shown in one card.

/** The takes of an open card. */
const takeList = (card: Locator) => card.getByRole("group", { name: "候補" });
/** The pill of take `n` of an open card: what turns the card to it. */
const takePill = (card: Locator, n: number) =>
  card.getByRole("radio", { name: new RegExp(`^候補 ${n}・`) });
/** The pill of take `n` of an open card as it is pressed: the radio within it lets presses through. */
const pickOf = (card: Locator, n: number) =>
  card.locator(".takes .pick").filter({
    has: card.page().getByRole("radio", { name: new RegExp(`^候補 ${n}・`) }),
  });
/** The menu of a take. */
const takeMenu = (page: Page) => page.getByRole("menu", { name: /^候補 \d+$/ });
/** An item of the menu of a take: 採用, 本採用 or 削除, with why it cannot be chosen after its words. */
const takeItem = (page: Page, text: "採用" | "本採用" | "削除") =>
  takeMenu(page).getByRole("menuitem", { name: new RegExp(`^${text}`) });
/** Opens the menu of take `n` of an open card with a right click. */
async function menuOf(card: Locator, n: number) {
  await pickOf(card, n).click({ button: "right" });
  await expect(takeMenu(card.page())).toBeVisible();
}
/** Deletes take `n` of an open card from its menu: no question is asked. */
async function dropTake(card: Locator, n: number) {
  await menuOf(card, n);
  await takeItem(card.page(), "削除").click();
}
/** What stops every take of a card that is not over: its place stays when there is none. */
const stopper = (card: Locator) =>
  card.getByRole("button", { name: "止める", exact: true });
/** What deletes a card with every take of it. */
const binOf = (card: Locator) =>
  card.getByRole("button", { name: "消す", exact: true });
/** What gives the job of a card another take. */
const againOf = (card: Locator) =>
  card.getByRole("button", { name: "同じ内容でもう一度作る" });
/** What a folded row says of the takes of its job. */
const tallied = (card: Locator) => card.locator(".count .tally");
/** The window that asks before something is deleted. */
const asking = (page: Page) => page.getByRole("dialog", { name: /を消す$/ });
/** The window that asks before a take is settled on, and the others deleted. */
const settlingAsk = (page: Page) =>
  page.getByRole("dialog", { name: /を本採用$/ });
const seedBox = (page: Page) => page.getByRole("textbox", { name: "seed" });

interface Held {
  id: string;
  instruction: string;
  label: string;
  chosen: number | null;
  using: number | null;
  pictures: { base: Size | null };
  takes: { n: number; seed: number; phase: string; failure: unknown }[];
}

/** The jobs under a label, as the server keeps them. */
async function held(page: Page, label = "default"): Promise<Held[]> {
  const list = await page.request.get(`/api/jobs?label=${label}`);
  return ((await list.json()) as { jobs: Held[] }).jobs;
}

/** The job with these words, as the server keeps it. */
async function heldJob(page: Page, text: string, label = "default") {
  const job = (await held(page, label)).find((one) => one.instruction === text);
  expect(job, text).toBeDefined();
  return job!;
}

/** Waits until the job with these words has `n` takes, every one of them over. */
async function takesOver(page: Page, text: string, n: number) {
  await expect
    .poll(async () => {
      const job = (await held(page)).find((one) => one.instruction === text);
      const over = job?.takes.filter((take) =>
        ["done", "failed", "cancelled"].includes(take.phase),
      );
      return job ? `${over?.length}/${job.takes.length}` : "none";
    })
    .toBe(`${n}/${n}`);
}

/** How often the LLM was asked to write a prompt. */
const prompts = () => writings().length;

/** Gives the job with these words another take through the API, made from `sample`, and waits until it is over. */
const addTakeOf = prep(
  "addTakeOf",
  async (page: Page, text: string, sample?: string) => {
    const job = await heldJob(page, text);
    if (sample) {
      writeFileSync(join(ROOT, "sample"), sample);
    }
    expect(
      (await page.request.post(`/api/jobs/${job.id}/takes`)).status(),
    ).toBe(201);
    await takesOver(page, text, job.takes.length + 1);
  },
);

/** The colour in the middle of a card's video, as the browser draws the picture it stands on. */
async function cardColour(card: Locator): Promise<string> {
  const video = card.locator("video");
  await expect
    .poll(() => video.evaluate((one: HTMLVideoElement) => one.readyState))
    .toBeGreaterThanOrEqual(2);
  const rgb = await video.evaluate((one: HTMLVideoElement) => {
    const canvas = document.createElement("canvas");
    canvas.width = one.videoWidth;
    canvas.height = one.videoHeight;
    const drawn = canvas.getContext("2d")!;
    drawn.drawImage(one, 0, 0);
    const { data } = drawn.getImageData(
      Math.floor(canvas.width / 2),
      Math.floor(canvas.height / 2),
      1,
      1,
    );
    return [data[0], data[1], data[2]];
  });
  return nearest(rgb);
}

/** The colour of the middle of a video file at `at` seconds, as ffmpeg decodes it. */
function fileColour(file: string, at: number): string {
  const rgb = execFileSync("ffmpeg", [
    ...["-nostdin", "-v", "error", "-ss", String(at), "-i", file],
    ...["-frames:v", "1", "-vf", "crop=2:2,scale=1:1"],
    ...["-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
  ]);
  return nearest([rgb[0], rgb[1], rgb[2]]);
}

/** Waits until every video in sight on the page has a picture to show: for a picture of it to be looked at. */
async function pictured(page: Page) {
  await expect
    .poll(() =>
      page
        .locator("video")
        .evaluateAll((all: HTMLVideoElement[]) =>
          all
            .filter((video) => video.checkVisibility())
            .every((video) => video.readyState >= 2),
        ),
    )
    .toBe(true);
}

/** Orders a video under the default label through the API, as another page would while this one shows the player in the place of the form. */
const orderBehind = prep("orderBehind", async (page: Page, text: string) => {
  const ordered = await page.request.post("/api/jobs", {
    multipart: { instruction: text, label: "default" },
  });
  expect(ordered.status()).toBe(201);
});

/** Where the focus is: not on the body, where it falls when what had it is gone. */
async function focusKept(page: Page) {
  expect(
    await page.evaluate(
      () =>
        document.activeElement !== null &&
        document.activeElement !== document.body,
    ),
  ).toBe(true);
}

test("作る pressed again on the same form gives its job another take; a change makes another job", async ({
  page,
}) => {
  await page.goto("/");
  await words(page).fill("同じ内容の動画");
  // three presses in a row, each without waiting for the one before to be answered
  await make(page).click();
  await make(page).click();
  await make(page).click();
  await takesOver(page, "同じ内容の動画", 3);
  await expect(cards(page)).toHaveCount(1);
  expect(prompts(), "the prompt is written once for the job").toBe(1);
  await expect(tallied(cards(page).first())).toHaveText("3/3");

  // the seed is the take's: a take of that seed
  await page.getByText("詳しい設定").click();
  await seedBox(page).fill("424242");
  await make(page).click();
  await takesOver(page, "同じ内容の動画", 4);
  expect(
    (await heldJob(page, "同じ内容の動画")).takes.map((take) => take.seed),
  ).toContain(424242);
  await seedBox(page).fill("");
  await expect(cards(page)).toHaveCount(1);
  expect(prompts()).toBe(1);

  // one letter more: another job
  await words(page).fill("同じ内容の動画。");
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  // each of the settings that go with the order is another job
  const changes: [string, () => Promise<unknown>][] = [
    ["長さ", () => page.getByText("3 秒", { exact: true }).click()],
    ["向き", () => page.getByText("縦", { exact: true }).click()],
    // the other model than the one the form shows: the desk offers the one it used last
    [
      "モデル",
      async () =>
        model(page).selectOption(
          (await model(page).inputValue()) === MODEL_B ? "本体 A" : MODEL_B,
        ),
    ],
    ["絵", () => pictureInto(page, "開始画", "開始画を選ぶ")],
    ["作る物", () => pickKind(page, "静止画")],
  ];
  for (const [n, [name, change]] of changes.entries()) {
    await change();
    await make(page).click();
    await expect(cards(page), name).toHaveCount(3 + n);
  }
  // and again with nothing changed: a take of the last
  await make(page).click();
  await expect
    .poll(async () => (await held(page)).map((job) => job.takes.length))
    .toEqual([4, 1, 1, 1, 1, 1, 2]);
  await expect(cards(page)).toHaveCount(7);

  // under another label the same form is another job, under that label
  await addLabel(page, "別のラベル");
  await tab(page, "別のラベル").click();
  await expect(cards(page)).toHaveCount(0);
  await make(page).click();
  await expect(cards(page)).toHaveCount(1);
  await expect(tallied(cards(page).first())).toHaveCount(0);
  expect((await held(page)).map((job) => job.takes.length)).toHaveLength(7);
});

test("同じ内容でもう一度作る adds takes to its card as fast as it is pressed, and the LLM writes the prompt once", async ({
  page,
}) => {
  await page.goto("/");
  await order(page, "一枚目の動画");
  await order(page, "二枚目の動画");
  const before = prompts();
  const card = cards(page).first();
  await unfold(card);
  // four presses, none waiting for the one before
  for (let n = 0; n < 4; n += 1) {
    await againOf(card).click();
  }
  await takesOver(page, "一枚目の動画", 5);
  await expect(cards(page)).toHaveCount(2);
  expect((await heldJob(page, "二枚目の動画")).takes).toHaveLength(1);
  expect(prompts()).toBe(before);
  await expect(takeList(card).getByRole("radio")).toHaveCount(5);

  // a job whose prompt is being written says so once, whatever its takes
  set("llm_hold");
  await words(page).fill("書いている間の動画");
  await make(page).click();
  const writing = cards(page).last();
  await expect(writing.getByText("prompt を書いています")).toHaveCount(1);
  await unfold(writing);
  await againOf(writing).click();
  await againOf(writing).click();
  await expect
    .poll(async () => (await heldJob(page, "書いている間の動画")).takes.length)
    .toBe(3);
  await expect(takeList(writing).getByRole("radio")).toHaveCount(3);
  await takePill(writing, 2).click({ force: true });
  await expect(writing.getByText("prompt を書いています")).toHaveCount(1);
  await shot(page, "takes-writing");
  clear("llm_hold");
  await takesOver(page, "書いている間の動画", 3);
  expect(prompts() - before, "one prompt for the three takes").toBe(1);
});

test("a job put back into the form, ordered unchanged, gets another take; a job that is gone does not hold an order up", async ({
  page,
}) => {
  await page.goto("/");
  await order(page, "直す元の動画");
  const before = prompts();
  const card = cards(page).first();
  await unfold(card);
  await card.getByRole("button", { name: "直して作る", exact: true }).click();
  await expect(words(page)).toHaveValue("直す元の動画");
  await make(page).click();
  await takesOver(page, "直す元の動画", 2);
  await expect(cards(page)).toHaveCount(1);
  expect(prompts()).toBe(before);
  // changed, it is another job
  await words(page).fill("直した動画");
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  await takesOver(page, "直した動画", 1);

  // the job the form was ordered as is deleted: the same form makes a new one
  const gone = cards(page).nth(1);
  await unfold(gone);
  await gone.getByRole("button", { name: "消す", exact: true }).click();
  await asking(page).getByRole("button", { name: "消す" }).click();
  await expect(cards(page)).toHaveCount(1);
  await focusKept(page);
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  await takesOver(page, "直した動画", 1);
  await expect(page.locator(".problem")).toHaveCount(0);
});

test("the takes of a card are turned through and played, adopted by a double click, and deleted from their menu without a question", async ({
  page,
}) => {
  film("take-red.mp4", "red", "yellow");
  film("take-lime.mp4", "lime", "cyan");
  film("take-blue.mp4", "blue", "magenta");
  await page.goto("/");
  writeFileSync(join(ROOT, "sample"), "take-red.mp4");
  await order(page, "一本だけの動画");
  await order(page, "候補を比べる動画");
  set("comfy_error");
  await addTakeOf(page, "候補を比べる動画");
  clear("comfy_error");
  await addTakeOf(page, "候補を比べる動画", "take-lime.mp4");
  set("hold");
  const job = await heldJob(page, "候補を比べる動画");
  await page.request.post(`/api/jobs/${job.id}/takes`);
  await page.reload();

  // folded: how many takes, and how many of them were made; one take says nothing
  const card = cards(page).nth(1);
  await expect(tallied(card)).toHaveText("2/4");
  await expect(opener(card)).toHaveAccessibleName(/候補 4 本・出来た 2 本$/);
  await expect(tallied(cards(page).first())).toHaveCount(0);
  await expect(card.locator("video.thumb")).toHaveCount(1);

  // open: the adopted take, which is the first that was made before one is adopted
  await unfold(card);
  await expect(takePill(card, 1)).toBeChecked();
  await expect(takePill(card, 1)).toHaveAccessibleName("候補 1・出来た・採用");
  await expect(takePill(card, 2)).toHaveAccessibleName(
    "候補 2・ComfyUI で動画を作れませんでした",
  );
  await expect(takePill(card, 3)).toHaveAccessibleName("候補 3・出来た");
  await expect(takePill(card, 4)).toHaveAccessibleName(
    /^候補 4・生成中 \d:\d\d/,
  );
  await expect(pickOf(card, 1)).toHaveAttribute(
    "title",
    "候補 1・出来た・採用（ダブルクリックで採用・右クリックでメニュー）",
  );
  await expect(pickOf(card, 1).locator(".adopted")).toHaveText("採用");
  await expect(card.locator(".takes .adopted")).toHaveCount(1);
  await expect.poll(() => cardColour(card)).toBe("red");
  await expect(card.getByText("これを使う")).toHaveCount(0);
  await expect(card.locator(".count .spinner")).toHaveCount(1);
  const video = card.locator("video");
  const playing = () =>
    video.evaluate((one: HTMLVideoElement) => ({
      paused: one.paused,
      time: one.currentTime,
    }));

  // a press turns the card to a take that was made, and plays it from its start
  const sent: string[] = [];
  page.on("request", (request) => {
    if (request.method() === "PATCH" && request.url().endsWith(job.id)) {
      sent.push(request.postData() ?? "");
    }
  });
  const patches = () => sent.length;
  await pickOf(card, 3).click();
  await expect(video).toHaveAttribute(
    "src",
    `/api/jobs/${job.id}/takes/3/video`,
  );
  await expect.poll(async () => (await playing()).paused).toBe(false);
  await expect.poll(async () => (await playing()).time).toBeGreaterThan(0);
  await expect.poll(() => cardColour(card)).toBe("lime");
  await expect(takePill(card, 1)).toHaveAccessibleName(/・採用$/);
  // pressed again while it plays, it goes on; stopped, a press plays it from the start
  const before = (await playing()).time;
  await pickOf(card, 3).click();
  expect((await playing()).time).toBeGreaterThanOrEqual(before);
  await video.evaluate((one: HTMLVideoElement) => {
    one.pause();
    one.currentTime = 0.6;
  });
  await pickOf(card, 3).click();
  await expect.poll(async () => (await playing()).paused).toBe(false);
  expect((await playing()).time).toBeLessThan(0.6);
  // the arrows turn it as well
  await page.keyboard.press("ArrowLeft");
  await expect(takePill(card, 2)).toBeChecked();
  // a failed take says why, where its video would be, in the room of the video
  await expect(video).toHaveCount(0);
  await card.getByText("理由").click();
  await expect(card).toContainText("CUDA out of memory");
  await takePill(card, 2).focus();
  await page.keyboard.press("ArrowRight");
  await expect(takePill(card, 3)).toBeChecked();
  await shot(page, "takes-open");

  // the take under way is made while take 3 is on show: take 3 stays on show, and plays on
  clear("hold");
  await expect(takePill(card, 4)).toHaveAccessibleName("候補 4・出来た");
  await expect(takePill(card, 3)).toBeChecked();
  await expect(video).toHaveAttribute(
    "src",
    `/api/jobs/${job.id}/takes/3/video`,
  );

  // a double click adopts it: the star and the word go to take 3, and the video plays on
  expect(patches()).toBe(0);
  await expect.poll(async () => (await playing()).paused).toBe(false);
  const going = (await playing()).time;
  await pickOf(card, 3).dblclick();
  await expect(takePill(card, 3)).toHaveAccessibleName("候補 3・出来た・採用");
  await expect(takePill(card, 1)).toHaveAccessibleName("候補 1・出来た");
  expect(patches()).toBe(1);
  expect((await playing()).paused).toBe(false);
  expect((await playing()).time).toBeGreaterThanOrEqual(going);
  await expect(takePill(card, 3)).toBeFocused();
  expect((await heldJob(page, "候補を比べる動画")).chosen).toBe(3);
  // pressed twice on the adopted take, nothing more is sent
  await pickOf(card, 3).dblclick();
  await page.waitForTimeout(300);
  expect(patches()).toBe(1);
  await page.reload();
  await unfold(cards(page).nth(1));
  await expect(takePill(cards(page).nth(1), 3)).toBeChecked();
  await expect(takePill(cards(page).nth(1), 3)).toHaveAccessibleName(/・採用$/);
  // the row shows the adopted take
  await expect.poll(() => cardColour(cards(page).nth(1))).toBe("lime");

  // a take under way is deleted from its menu at once: it is stopped first, and goes then
  set("hold");
  const again = cards(page).nth(1);
  await againOf(again).click();
  await expect(takePill(again, 5)).toHaveAccessibleName(/^候補 5・生成中/);
  // ComfyUI does not answer while the take is taken out of its queue: it stays meanwhile
  set("comfy_stop_hold");
  await dropTake(again, 5);
  await expect(asking(page)).toHaveCount(0);
  await expect(takePill(again, 5)).toHaveAccessibleName("候補 5・止めています");
  await expect(pickOf(again, 5).locator(".pill")).toHaveCSS("opacity", "0.5");
  await menuOf(again, 5);
  await expect(takeItem(page, "削除")).toHaveAccessibleName(/止めています/);
  await expect(takeItem(page, "削除")).toHaveAttribute("aria-disabled", "true");
  await page.keyboard.press("Escape");
  await expect(takePill(again, 5)).toBeFocused();
  clear("comfy_stop_hold");
  clear("hold");
  await expect(takePill(again, 5)).toHaveCount(0);
  expect(
    (await heldJob(page, "候補を比べる動画")).takes.map((take) => take.n),
  ).toEqual([1, 2, 3, 4]);

  // one red bin, in the foot, for the whole card; no bin beside a take
  await expect(binOf(again)).toHaveCount(1);
  const danger = await again.evaluate((card) => {
    const probe = document.createElement("span");
    probe.style.color = "var(--c-danger)";
    card.append(probe);
    const colour = getComputedStyle(probe).color;
    probe.remove();
    return colour;
  });
  await expect(binOf(again)).toHaveCSS("color", danger);
  await expect(takeList(again).getByRole("button")).toHaveCount(0);

  // a take is deleted from its menu without a question; the focus stays on the take on show
  await dropTake(again, 2);
  await expect(asking(page)).toHaveCount(0);
  await expect(takePill(again, 2)).toHaveCount(0);
  await expect(takeList(again).getByRole("radio")).toHaveCount(3);
  await expect(takePill(again, 3)).toBeFocused();
  // the adopted take goes: the first that was made is adopted again
  await dropTake(again, 3);
  await expect(takePill(again, 1)).toHaveAccessibleName(/・採用$/);
  await focusKept(page);
  await dropTake(again, 4);
  await expect(takePill(again, 4)).toHaveCount(0);
  // one take left: the card is as one of a single take, and the focus is on its row
  await expect(takeList(again)).toHaveCount(0);
  await expect(tallied(again)).toHaveCount(0);
  await expect(opener(again)).toBeFocused();
  await binOf(again).click();
  await expect(asking(page)).toHaveAccessibleName("動画を消す");
  await asking(page).getByRole("button", { name: "消す" }).click();
  await expect(cards(page)).toHaveCount(1);
  await focusKept(page);
  await expect(page.locator(".problem")).toHaveCount(0);
});

test("a card is worked with the keyboard alone: given takes, turned and played, adopted, deleted from and settled on", async ({
  page,
}) => {
  await page.goto("/");
  await order(page, "キーボードの動画");
  await addTakeOf(page, "キーボードの動画");
  await page.reload();
  const card = cards(page).first();
  await opener(card).focus();
  await page.keyboard.press("Enter");
  await expect(opener(card)).toHaveAttribute("aria-expanded", "true");
  /** Presses Tab until `target` has the focus. */
  const tabTo = async (target: Locator) => {
    for (let n = 0; n < 20; n += 1) {
      if (await target.evaluate((one) => one === document.activeElement)) {
        return;
      }
      await page.keyboard.press("Tab");
    }
    await expect(target).toBeFocused();
  };
  // another take, twice, from the operations; the takes come after them
  await tabTo(againOf(card));
  await page.keyboard.press("Enter");
  await page.keyboard.press("Enter");
  await takesOver(page, "キーボードの動画", 4);
  await tabTo(takePill(card, 1));
  // the arrows turn the card, and the take plays
  await page.keyboard.press("ArrowRight");
  await expect(takePill(card, 2)).toBeChecked();
  await expect(takePill(card, 2)).toBeFocused();
  await expect
    .poll(() =>
      card.locator("video").evaluate((one: HTMLVideoElement) => one.paused),
    )
    .toBe(false);
  // Enter adopts the take
  await page.keyboard.press("Enter");
  await expect(takePill(card, 2)).toHaveAccessibleName(/・採用$/);
  await expect(takePill(card, 2)).toBeFocused();
  // the menu key opens its menu, on 採用; the arrows pass over the line
  await page.keyboard.press("ContextMenu");
  await expect(takeMenu(page)).toHaveAccessibleName("候補 2");
  await expect(takeItem(page, "採用")).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(takeItem(page, "本採用")).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(takeItem(page, "削除")).toBeFocused();
  await page.keyboard.press("ArrowUp");
  await expect(takeItem(page, "本採用")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(takeMenu(page)).toHaveCount(0);
  await expect(takePill(card, 2)).toBeFocused();
  // Shift+F10 as well; 削除 goes at once, and the focus goes back to the take on show
  await page.keyboard.press("ArrowRight");
  await expect(takePill(card, 3)).toBeChecked();
  await page.keyboard.press("Shift+F10");
  await expect(takeMenu(page)).toHaveAccessibleName("候補 3");
  await page.keyboard.press("End");
  await expect(takeItem(page, "削除")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(takePill(card, 3)).toHaveCount(0);
  await expect(asking(page)).toHaveCount(0);
  await focusKept(page);
  await expect(takePill(card, 2)).toBeFocused();
  // 本採用 asks once: given up with Escape, gone on with Enter
  await page.keyboard.press("ContextMenu");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(settlingAsk(page)).toHaveAccessibleName("候補 2 を本採用");
  await expect(
    settlingAsk(page).getByRole("button", { name: "やめる" }),
  ).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(settlingAsk(page)).toHaveCount(0);
  await expect(takePill(card, 2)).toBeFocused();
  await expect(takeList(card).getByRole("radio")).toHaveCount(3);
  await page.keyboard.press("ContextMenu");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await page.keyboard.press("Tab");
  await expect(
    settlingAsk(page).getByRole("button", { name: "本採用" }),
  ).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(takeList(card)).toHaveCount(0);
  await expect(opener(card)).toBeFocused();
  expect(
    (await heldJob(page, "キーボードの動画")).takes.map((take) => take.n),
  ).toEqual([2]);
});

test("stills have takes as videos do: a press turns, a double click adopts; what is used next and what is saved is the take on show", async ({
  page,
}) => {
  writeFileSync(join(ROOT, "wide.png"), PNG);
  writeFileSync(join(ROOT, "tall.png"), TALL_PNG);
  await page.goto("/");
  await pickKind(page, "静止画");
  await stillWords(page).fill("りんごの静止画");
  writeFileSync(join(ROOT, "sample_still"), "wide.png");
  await make(page).click();
  await make(page).click();
  await takesOver(page, "りんごの静止画", 2);
  await expect(cards(page)).toHaveCount(1);
  expect(prompts()).toBe(1);
  await page.getByText("詳しい設定").click();
  await seedBox(page).fill("77");
  await make(page).click();
  await takesOver(page, "りんごの静止画", 3);
  await seedBox(page).fill("");
  const card = cards(page).first();
  await unfold(card);
  // before one is adopted, the first that was made is
  await expect(takePill(card, 1)).toHaveAccessibleName("候補 1・出来た・採用");
  writeFileSync(join(ROOT, "sample_still"), "tall.png");
  await againOf(card).click();
  await takesOver(page, "りんごの静止画", 4);
  await expect(cards(page)).toHaveCount(1);
  expect(prompts()).toBe(1);
  const job = await heldJob(page, "りんごの静止画");
  expect(job.takes.map((take) => take.seed)).toContain(77);

  // the takes under way are stopped from the foot, and stay as stopped; the menu holds
  // what it holds on a card of videos
  set("hold");
  await againOf(card).click();
  await againOf(card).click();
  await pickOf(card, 2).click();
  await expect(takePill(card, 2)).toBeChecked();
  await expect(takePill(card, 5)).toHaveAccessibleName(/^候補 5・(生成中|GPU)/);
  await stopper(card).click();
  for (const n of [5, 6]) {
    await expect(takePill(card, n)).toHaveAccessibleName(
      `候補 ${n}・止めました`,
    );
  }
  await expect(stopper(card)).toBeHidden();
  clear("hold");
  await expect(takePill(card, 2)).toBeChecked();
  await expect(picture(card)).toHaveAttribute(
    "src",
    `/api/jobs/${job.id}/takes/2/still`,
  );
  await menuOf(card, 5);
  await expect(takeMenu(page).getByRole("menuitem")).toHaveText([
    /^採用/,
    /^本採用/,
    /^削除/,
  ]);
  await page.keyboard.press("Escape");
  for (const n of [5, 6]) {
    await dropTake(card, n);
    await expect(takePill(card, n)).toHaveCount(0);
  }

  // turned to the tall one, adopted by a double click, saved and used next
  await pickOf(card, 4).click();
  await expect(picture(card)).toHaveAttribute(
    "src",
    `/api/jobs/${job.id}/takes/4/still`,
  );
  await expect
    .poll(() =>
      picture(card).evaluate((img: HTMLImageElement) => [
        img.naturalWidth,
        img.naturalHeight,
      ]),
    )
    .toEqual([18, 32]);
  await pickOf(card, 4).dblclick();
  await expect(takePill(card, 4)).toHaveAccessibleName(/・採用$/);
  const save = card.getByRole("link", { name: "保存する" });
  await expect(save).toHaveAttribute(
    "href",
    `/api/jobs/${job.id}/takes/4/still?download`,
  );
  await expect(save).toHaveAttribute("download", `${job.id}-4.png`);
  await pickOf(card, 1).click();
  await card.getByRole("button", { name: "次に使う" }).click();
  await card
    .getByRole("group", { name: "この静止画を次に使う" })
    .getByRole("button", { name: "元画像" })
    .click();
  // a copy of the still of take 1, which the form holds as its own
  await expect(shown(page, "元画像")).toHaveAttribute("src", /^blob:/);
  // ordered with other words: another still, which changes the picture of take 1, the
  // wide one
  await stillWords(page).fill("りんごを二つにする");
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  await expect
    .poll(async () => (await heldJob(page, "りんごを二つにする")).pictures.base)
    .toMatchObject({ width: 32, height: 18 });
  // a take is deleted on its own, without a question
  await dropTake(card, 2);
  await expect(asking(page)).toHaveCount(0);
  await expect(takeList(card).getByRole("radio")).toHaveCount(3);
  await shot(page, "takes-stills");
});

test("a frame is cut out of the take on show", async ({ page }) => {
  film("take-red.mp4", "red", "yellow");
  film("take-lime.mp4", "lime", "cyan");
  await page.goto("/");
  writeFileSync(join(ROOT, "sample"), "take-red.mp4");
  await order(page, "コマを切る動画");
  await addTakeOf(page, "コマを切る動画", "take-lime.mp4");
  clear("sample");
  const card = cards(page).first();
  await unfold(card);
  await takePill(card, 2).click({ force: true });
  await expect.poll(() => cardColour(card)).toBe("lime");
  await card.getByRole("button", { name: "コマを切り出す" }).click();
  await card
    .getByRole("group", { name: "コマを切り出す" })
    .getByRole("button", { name: "開始画" })
    .click();
  const cut = shown(page, "開始画");
  await expect(cut).toHaveAttribute("src", /^blob:/);
  const rgb = await cut.evaluate(async (img: HTMLImageElement) => {
    await img.decode();
    const canvas = document.createElement("canvas");
    canvas.width = img.naturalWidth;
    canvas.height = img.naturalHeight;
    const drawn = canvas.getContext("2d")!;
    drawn.drawImage(img, 0, 0);
    const { data } = drawn.getImageData(
      Math.floor(canvas.width / 2),
      Math.floor(canvas.height / 2),
      1,
      1,
    );
    return [data[0], data[1], data[2]];
  });
  expect(nearest(rgb)).toBe("lime");
});

test("a card of several takes moves to another place and another label whole", async ({
  page,
}) => {
  await page.goto("/");
  await order(page, "上の動画");
  await order(page, "候補のある動画");
  await addTakeOf(page, "候補のある動画");
  await addLabel(page, "移す先");
  await page.reload();
  await tab(page, "未分類").click();
  // to the top, with the keyboard
  await grip(page, 1).focus();
  await page.keyboard.press("ArrowUp");
  await expect.poll(() => kept(page)).toEqual(["候補のある動画", "上の動画"]);
  await expect(tallied(cards(page).first())).toHaveText("2/2");
  // to another label, with its takes
  const card = cards(page).first();
  await unfold(card);
  await card.getByRole("button", { name: "ラベルを移す" }).click();
  await page
    .getByRole("dialog", { name: "ラベルを移す" })
    .getByRole("button", { name: "移す先" })
    .click();
  await expect(cards(page)).toHaveCount(1);
  const labels = (await (
    await page.request.get("/api/labels")
  ).json()) as Labels;
  const to = labels.labels.find((label) => label.name === "移す先")!;
  expect(
    (await heldJob(page, "候補のある動画", to.id)).takes.map((take) => take.n),
  ).toEqual([1, 2]);
  await tab(page, "移す先").click();
  await expect(tallied(cards(page).first())).toHaveText("2/2");
});

test("made again, compared, adopted and joined: the player and the export take the adopted take of each job", async ({
  page,
}) => {
  film("take-red.mp4", "red", "yellow");
  film("take-lime.mp4", "lime", "cyan");
  film("take-blue.mp4", "blue", "magenta");
  film("take-cyan.mp4", "cyan", "lime");
  await page.goto("/");
  // 作る three times, a take of its own colour each
  await words(page).fill("見比べる動画");
  for (const [n, sample] of [
    "take-red.mp4",
    "take-lime.mp4",
    "take-blue.mp4",
  ].entries()) {
    writeFileSync(join(ROOT, "sample"), sample);
    await make(page).click();
    await takesOver(page, "見比べる動画", n + 1);
  }
  await expect(cards(page)).toHaveCount(1);
  await shot(page, "flow-1-made");
  // compared: each take on show in turn
  const card = cards(page).first();
  await unfold(card);
  await shot(page, "flow-2-open");
  for (const [n, colour] of [
    [2, "lime"],
    [3, "blue"],
    [1, "red"],
  ] as const) {
    await pickOf(card, n).click();
    await expect.poll(() => cardColour(card)).toBe(colour);
    await shot(page, `flow-3-take-${n}`);
  }
  // take 2 is adopted, by a double click on it
  await pickOf(card, 2).dblclick();
  await expect(takePill(card, 2)).toHaveAccessibleName(/・採用$/);
  await shot(page, "flow-4-chosen");
  // another job
  writeFileSync(join(ROOT, "sample"), "take-cyan.mp4");
  await words(page).fill("もう一つの動画");
  await make(page).click();
  await takesOver(page, "もう一つの動画", 1);
  clear("sample");
  await expect(cards(page)).toHaveCount(2);
  await shot(page, "flow-5-another");

  // the player plays the chosen take of the first job, then the second job
  const played = async () => {
    const seen = await watch(page, async () => {
      await play(page);
      await expect(player(page)).toHaveAttribute("data-state", "ended", {
        timeout: 15_000,
      });
    });
    // from the first picture of a take of the first job: what was on the page before the
    // player opened is no part of it
    const colours = runs(seen.map((frame) => frame.colour));
    return colours.slice(
      colours.findIndex((one) => ["red", "lime", "blue"].includes(one)),
    );
  };
  expect(await played()).toEqual(["lime", "cyan", "lime"]);
  await shot(page, "flow-6-played");
  await closer(page).click();
  // adopted anew, the next play is that take
  await pickOf(card, 3).dblclick();
  await expect(takePill(card, 3)).toHaveAccessibleName(/・採用$/);
  expect(await played()).toEqual(["blue", "magenta", "cyan", "lime"]);

  // written to the depot: the chosen take of each job, joined
  await exportButton(page).click();
  await expect(exportRow(page).getByRole("status")).toHaveText(
    "書き出しました",
  );
  const sent = depotPuts();
  expect(sent).toHaveLength(1);
  const name = sent[0].split("?")[0].split("/").pop() ?? "";
  const file = join(ROOT, "depot_store", "video-desk", name);
  expect(fileColour(file, 0.2)).toBe("blue");
  expect(fileColour(file, 1.2)).toBe("cyan");
  await shot(page, "flow-7-exported");
});

/**
 * Three jobs of 1, 3 and 12 takes: of the three, one failed and one was deleted; of the
 * twelve, the seventh is chosen, the twelfth was deleted and another is held in the making.
 */
const manyTakes = prep("manyTakes", async (page: Page) => {
  await order(page, "一本の動画");
  await order(page, "三本の動画");
  await order(page, "十二本の動画");
  const three = await heldJob(page, "三本の動画");
  const twelve = await heldJob(page, "十二本の動画");
  for (let n = 0; n < 2; n += 1) {
    await page.request.post(`/api/jobs/${three.id}/takes`);
  }
  await takesOver(page, "三本の動画", 3);
  set("comfy_error");
  await page.request.post(`/api/jobs/${three.id}/takes`);
  await takesOver(page, "三本の動画", 4);
  clear("comfy_error");
  await page.request.delete(`/api/jobs/${three.id}/takes/2`);
  for (let n = 0; n < 11; n += 1) {
    await page.request.post(`/api/jobs/${twelve.id}/takes`);
  }
  await takesOver(page, "十二本の動画", 12);
  await page.request.patch(`/api/jobs/${twelve.id}`, {
    data: { chosen: 7 },
  });
  // one in the making that is being stopped to go, and one that waits behind it
  set("hold");
  await page.request.post(`/api/jobs/${twelve.id}/takes`);
  await expect
    .poll(async () => (await heldJob(page, "十二本の動画")).takes.at(-1)?.phase)
    .toBe("generating");
  set("comfy_stop_hold");
  await page.request.delete(`/api/jobs/${twelve.id}/takes/13`);
  await page.request.post(`/api/jobs/${twelve.id}/takes`);
  for (const n of [11, 12]) {
    await page.request.delete(`/api/jobs/${twelve.id}/takes/${n}`);
  }
});

test("cards of 1, 3 and 12 takes fit, folded and open, with the menu of a take and the window of 本採用 @scene", async ({
  page,
}) => {
  // each step has the time a test has
  test.setTimeout(8 * 30_000);
  await onScene(page, "takes", manyTakes, fresh);
  for (const theme of ["dark", "light"] as const) {
    for (const width of [1280, 800, 400, 320]) {
      await test.step(`${theme}, ${width}px`, async () => {
        await page.emulateMedia({ colorScheme: theme });
        await page.setViewportSize({ width, height: 800 });
        await page.goto("/");
        await expect(cards(page)).toHaveCount(3);
        const fits = async () => {
          expect(await overflow(page)).toBeLessThanOrEqual(0);
          for (const n of [0, 1, 2]) {
            const card = (await cards(page).nth(n).boundingBox())!;
            const parts = await cards(page)
              .nth(n)
              .locator(
                ":scope > *, .takes .pick, .foot > *, .actions > *, .count",
              )
              .evaluateAll((all) =>
                all
                  .filter((part) => part.checkVisibility())
                  .map((part) => {
                    const { x, width } = part.getBoundingClientRect();
                    return { x, right: x + width };
                  }),
              );
            for (const part of parts) {
              expect(part.x).toBeGreaterThanOrEqual(card.x - 0.5);
              expect(part.right).toBeLessThanOrEqual(card.x + card.width + 0.5);
            }
          }
        };
        await expect(tallied(cards(page).nth(1))).toHaveText("2/3");
        await expect(tallied(cards(page).nth(2))).toHaveText("10/12");
        await fits();
        await pictured(page);
        await shot(page, `takes-folded-${theme}-${width}`);
        const single = cards(page).first();
        await unfold(single);
        await expect(takeList(single)).toHaveCount(0);
        const three = cards(page).nth(1);
        await unfold(three);
        await pickOf(three, 4).click();
        const twelve = cards(page).nth(2);
        await unfold(twelve);
        await expect(takePill(twelve, 7)).toBeChecked();
        await expect(takePill(twelve, 7)).toHaveAccessibleName(/・採用$/);
        await expect(takePill(twelve, 13)).toHaveAccessibleName(
          "候補 13・止めています",
        );
        await expect(takeList(twelve).getByRole("radio")).toHaveCount(12);
        await fits();
        await pictured(page);
        await shot(page, `takes-open-${theme}-${width}`);

        // the menu of a take: under its pill, within the window, a line between 本採用
        // and 削除, and none between 採用 and 本採用
        await menuOf(twelve, 10);
        const menu = takeMenu(page);
        const pill = (await pickOf(twelve, 10).locator(".pill").boundingBox())!;
        const box = (await menu.boundingBox())!;
        // under the pill from its left edge, or moved into the window where there is no room
        const under = Math.abs(box.y - (pill.y + pill.height)) <= 1;
        const lifted = Math.abs(box.y + box.height - (800 - 8)) <= 1;
        expect(under || lifted, `${box.y} ${pill.y + pill.height}`).toBe(true);
        const left = Math.abs(box.x - pill.x) <= 1;
        const moved = Math.abs(box.x + box.width - (width - 8)) <= 1;
        expect(left || moved, `${box.x} ${pill.x}`).toBe(true);
        expect(box.x).toBeGreaterThanOrEqual(0);
        expect(box.x + box.width).toBeLessThanOrEqual(width);
        const [adopt, settle, drop] = [
          takeItem(page, "採用"),
          takeItem(page, "本採用"),
          takeItem(page, "削除"),
        ];
        await expect(menu.getByRole("menuitem")).toHaveCount(3);
        const a = (await adopt.boundingBox())!;
        const b = (await settle.boundingBox())!;
        const c = (await drop.boundingBox())!;
        expect(Math.abs(b.y - (a.y + a.height))).toBeLessThanOrEqual(0.5);
        expect(c.y - (b.y + b.height)).toBeGreaterThanOrEqual(16);
        expect(c.y - (b.y + b.height)).toBeLessThanOrEqual(18);
        const line = menu.getByRole("separator");
        await expect(line).toHaveCount(1);
        const border = await menu.evaluate((one) => {
          const probe = document.createElement("span");
          probe.style.color = "var(--c-border)";
          one.append(probe);
          const colour = getComputedStyle(probe).color;
          probe.remove();
          return colour;
        });
        await expect(line).toHaveCSS("border-top-color", border);
        await expect(line).toHaveCSS("border-top-width", "1px");
        // a press between 本採用 and 削除 does nothing
        await page.mouse.click(c.x + c.width / 2, (b.y + b.height + c.y) / 2);
        await expect(menu).toBeVisible();
        await expect(page.getByRole("dialog")).toHaveCount(0);
        await expect(takeList(twelve).getByRole("radio")).toHaveCount(12);
        await shot(page, `takes-menu-${theme}-${width}`, true);
        await page.keyboard.press("Escape");
        await expect(takePill(twelve, 10)).toBeFocused();

        // the window of 本採用, given up
        await menuOf(three, 3);
        await takeItem(page, "本採用").click();
        await expect(settlingAsk(page)).toHaveAccessibleName("候補 3 を本採用");
        await expect(settlingAsk(page)).toContainText(
          "ほかの候補 2 本を消します。",
        );
        await shot(page, `takes-settle-${theme}-${width}`, true);
        await settlingAsk(page).getByRole("button", { name: "やめる" }).click();
        await expect(takeList(three).getByRole("radio")).toHaveCount(3);
        expect(await overflow(page)).toBeLessThanOrEqual(0);
      });
    }
  }
  // the take in the making ends
  clear("comfy_stop_hold");
  clear("hold");
});

/** A job of four takes that were made, each in a colour of its own: red, lime, blue, yellow. */
const fourTakes = prep("fourTakes", async (page: Page) => {
  const colours = ["red", "lime", "blue", "yellow"] as const;
  for (const colour of colours) {
    film(`four-${colour}.mp4`, colour, "black");
  }
  writeFileSync(join(ROOT, "sample"), "four-red.mp4");
  await order(page, "四本の動画");
  for (const colour of colours.slice(1)) {
    await addTakeOf(page, "四本の動画", `four-${colour}.mp4`);
  }
  clear("sample");
});

/** The PATCH requests the page sends for job `id`: what adopts a take. */
function patchesOf(page: Page, id: string): string[] {
  const sent: string[] = [];
  page.on("request", (request) => {
    if (
      request.method() === "PATCH" &&
      request.url().endsWith(`/api/jobs/${id}`)
    ) {
      sent.push(request.postData() ?? "");
    }
  });
  return sent;
}

/** Whether a card's video plays, and where. */
const playing = (card: Locator) =>
  card.locator("video").evaluate((one: HTMLVideoElement) => ({
    paused: one.paused,
    time: one.currentTime,
    src: one.getAttribute("src"),
  }));

test("a double click adopts a take that was made and no other; the last of two in a row is adopted; a take made meanwhile changes nothing on show @scene", async ({
  page,
}) => {
  await onScene(page, "four takes", fourTakes, fresh);
  await page.goto("/");
  const card = cards(page).first();
  const job = await heldJob(page, "四本の動画");
  const sent = patchesOf(page, job.id);
  await unfold(card);
  await expect(takePill(card, 1)).toHaveAccessibleName("候補 1・出来た・採用");
  // an open card does not play by itself
  await page.waitForTimeout(300);
  expect((await playing(card)).paused).toBe(true);

  // a take in the making: a double click turns the card to it, and adopts nothing
  set("hold");
  await page.request.post(`/api/jobs/${job.id}/takes`);
  await expect(takePill(card, 5)).toHaveAccessibleName(/^候補 5・生成中/);
  await pickOf(card, 5).dblclick();
  await expect(takePill(card, 5)).toBeChecked();
  await page.waitForTimeout(300);
  expect(sent).toEqual([]);
  await expect(takePill(card, 1)).toHaveAccessibleName(/・採用$/);
  // the room of the video stays: the takes and the operations do not move
  const foot = async () => (await card.locator(".foot").boundingBox())!.y;
  const atFive = await foot();
  await pickOf(card, 1).click();
  await expect.poll(async () => (await playing(card)).paused).toBe(false);
  expect(Math.abs((await foot()) - atFive)).toBeLessThanOrEqual(0.5);

  // made while take 1 is on show: take 1 stays, and plays on
  clear("hold");
  await expect(takePill(card, 5)).toHaveAccessibleName("候補 5・出来た");
  await expect(takePill(card, 1)).toBeChecked();
  const now = await playing(card);
  expect(now.paused).toBe(false);
  expect(now.src).toBe(`/api/jobs/${job.id}/takes/1/video`);

  // two double clicks in a row: the last is adopted, and stays so
  await pickOf(card, 2).dblclick();
  await pickOf(card, 3).dblclick();
  await expect(takePill(card, 3)).toHaveAccessibleName(/・採用$/);
  await expect
    .poll(async () => (await heldJob(page, "四本の動画")).chosen)
    .toBe(3);
  await expect(card.locator(".takes .adopted")).toHaveCount(1);
  await page.reload();
  await unfold(cards(page).first());
  await expect(takePill(cards(page).first(), 3)).toHaveAccessibleName(
    /・採用$/,
  );
});

test("a right click opens the menu of a take under its pill and turns nothing; 採用 adopts, and says why when it cannot @scene", async ({
  page,
}) => {
  await onScene(page, "four takes", fourTakes, fresh);
  await page.goto("/");
  const card = cards(page).first();
  await unfold(card);
  await menuOf(card, 3);
  await expect(takePill(card, 1)).toBeChecked();
  const pill = (await pickOf(card, 3).locator(".pill").boundingBox())!;
  const box = (await takeMenu(page).boundingBox())!;
  expect(Math.abs(box.y - (pill.y + pill.height))).toBeLessThanOrEqual(1);
  expect(Math.abs(box.x - pill.x)).toBeLessThanOrEqual(1);
  await expect(takeMenu(page)).toHaveAccessibleName("候補 3");
  await expect(takeMenu(page).getByRole("menuitem")).toHaveText([
    "採用",
    "本採用",
    "削除",
  ]);
  await expect(
    takeMenu(page).locator('[role="menuitem"]:not([aria-disabled])'),
  ).toHaveCount(3);
  await expect(takeItem(page, "採用")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(takeMenu(page)).toHaveCount(0);
  await expect(takePill(card, 3)).toBeFocused();
  await expect(takePill(card, 1)).toBeChecked();

  // 採用 from the menu: the star and the word go to take 3; the row shows it
  await menuOf(card, 3);
  await takeItem(page, "採用").click();
  await expect(takePill(card, 3)).toHaveAccessibleName("候補 3・出来た・採用");
  await expect(takePill(card, 1)).toHaveAccessibleName("候補 1・出来た");
  await expect(takePill(card, 1)).toBeChecked();
  await menuOf(card, 3);
  await expect(takeItem(page, "採用")).toHaveAttribute("aria-disabled", "true");
  await expect(takeItem(page, "採用")).toContainText("採用しています");
  // pressed all the same, it does nothing, and the menu stays
  await takeItem(page, "採用").click({ force: true });
  await expect(takeMenu(page)).toBeVisible();
  await page.keyboard.press("Escape");
  // folded, the row shows the adopted take
  await opener(card).click();
  await expect(opener(card)).toHaveAttribute("aria-expanded", "false");
  await expect.poll(() => cardColour(card)).toBe("blue");
});

test("本採用 asks once: given up, nothing goes; gone on, the other takes go, and those in the making are stopped first @scene", async ({
  page,
}) => {
  await onScene(page, "four takes", fourTakes, fresh);
  await page.goto("/");
  const card = cards(page).first();
  const job = await heldJob(page, "四本の動画");
  await unfold(card);
  await menuOf(card, 2);
  await takeItem(page, "本採用").click();
  await expect(settlingAsk(page)).toHaveAccessibleName("候補 2 を本採用");
  await expect(settlingAsk(page).locator(".confirm")).toHaveText(
    "ほかの候補 3 本を消します。",
  );
  for (const how of ["Escape", "やめる", "scrim"] as const) {
    if (how !== "Escape") {
      await menuOf(card, 2);
      await takeItem(page, "本採用").click();
    }
    await closeBy(page, settlingAsk(page), how);
    await expect(settlingAsk(page)).toHaveCount(0);
    await expect(takePill(card, 2), how).toBeFocused();
    await expect(takeList(card).getByRole("radio")).toHaveCount(4);
  }
  await menuOf(card, 2);
  await takeItem(page, "本採用").click();
  await settlingAsk(page).getByRole("button", { name: "本採用" }).click();
  await expect(takeList(card)).toHaveCount(0);
  await expect(opener(card)).toBeFocused();
  expect(
    (await heldJob(page, "四本の動画")).takes.map((take) => take.n),
  ).toEqual([2]);
  expect(readdirSync(join(ROOT, "output/video/desk"))).toEqual([
    `${job.id}-t2_00001_.mp4`,
  ]);
  await expect.poll(() => cardColour(card)).toBe("lime");

  // two made, one waiting and one in the making: those go at once, this one once stopped
  await addTakeOf(page, "四本の動画");
  set("hold");
  await page.request.post(`/api/jobs/${job.id}/takes`);
  await expect(takePill(card, 6)).toHaveAccessibleName(/^候補 6・生成中/);
  await page.request.post(`/api/jobs/${job.id}/takes`);
  await expect(takePill(card, 7)).toHaveAccessibleName(/^候補 7・順番待ち/);
  set("comfy_stop_hold");
  await menuOf(card, 2);
  await takeItem(page, "本採用").click();
  await expect(settlingAsk(page).locator(".confirm")).toHaveText(
    "ほかの候補 3 本を消します。作っている途中の物は、止めて消します。",
  );
  await settlingAsk(page).getByRole("button", { name: "本採用" }).click();
  await expect(takePill(card, 5)).toHaveCount(0);
  await expect(takePill(card, 7)).toHaveCount(0);
  await expect(takePill(card, 6)).toHaveAccessibleName("候補 6・止めています");
  await expect(pickOf(card, 6).locator(".pill")).toHaveCSS("opacity", "0.5");
  await expect(takePill(card, 2)).toHaveAccessibleName("候補 2・出来た・採用");
  await focusKept(page);
  clear("comfy_stop_hold");
  clear("hold");
  await expect(takeList(card)).toHaveCount(0);
  expect(
    (await heldJob(page, "四本の動画")).takes.map((take) => take.n),
  ).toEqual([2]);
});

test("every card has one red bin at the right end of its foot, which asks about the whole card; the focus goes on to the card in its place @scene", async ({
  page,
}) => {
  await onScene(page, "four takes", fourTakes, fresh);
  await page.goto("/");
  await order(page, "一本の動画");
  set("hold");
  await words(page).fill("作っている動画");
  await make(page).click();
  await expect(cards(page)).toHaveCount(3);
  await expect(cards(page).nth(2).getByRole("status")).toContainText("生成中");
  const danger = await page.evaluate(() => {
    const probe = document.createElement("span");
    probe.style.color = "var(--c-danger)";
    document.body.append(probe);
    const colour = getComputedStyle(probe).color;
    probe.remove();
    return colour;
  });
  const asked = page.getByRole("dialog", { name: "動画を消す" });
  for (const n of [0, 1, 2]) {
    const card = cards(page).nth(n);
    await unfold(card);
    await expect(binOf(card)).toHaveCount(1);
    await expect(binOf(card)).toHaveCSS("color", danger);
    expect(
      await card.evaluate((one) =>
        one
          .querySelector(".foot .actions")
          ?.lastElementChild?.getAttribute("aria-label"),
      ),
    ).toBe("消す");
  }
  // folded and opened again: the same place
  const four = cards(page).first();
  const place = async () => {
    const card = (await four.boundingBox())!;
    const bin = (await binOf(four).boundingBox())!;
    return card.x + card.width - bin.x;
  };
  const before = await place();
  await opener(four).click();
  await expect(binOf(four)).toHaveCount(0);
  await unfold(four);
  expect(await place()).toBe(before);

  // the card of four takes: asked about all of them; given up, the bin has the focus
  await binOf(four).click();
  await expect(asked.locator(".confirm")).toHaveText(
    "候補 4 本を全部と、渡した絵を消します。",
  );
  await asked.getByRole("button", { name: "やめる" }).click();
  await expect(binOf(four)).toBeFocused();
  await binOf(four).click();
  await asked.getByRole("button", { name: "消す" }).click();
  await expect(cards(page)).toHaveCount(2);
  await expect(opener(cards(page).first())).toBeFocused();

  // a card in the making: it is stopped first, and the focus goes on at once
  const making = cards(page).nth(1);
  set("comfy_stop_hold");
  await binOf(making).click();
  await expect(asked.locator(".confirm")).toHaveText(
    "この記録を消します。作っている途中の物は、止めて消します。",
  );
  await asked.getByRole("button", { name: "消す" }).click();
  await expect(opener(cards(page).first())).toBeFocused();
  clear("comfy_stop_hold");
  clear("hold");
  await expect(cards(page)).toHaveCount(1);

  // the last card: the words of the form
  const single = cards(page).first();
  await binOf(single).click();
  await expect(asked.locator(".confirm")).toHaveText(
    "この動画と、渡した絵を消します。",
  );
  await asked.getByRole("button", { name: "消す" }).click();
  await expect(cards(page)).toHaveCount(0);
  await expect(words(page)).toBeFocused();
  expect(readdirSync(join(ROOT, "output/video/desk"))).toEqual([]);
});

test("the operations of the foot stay where they are, whatever the takes are; a press on 同じ内容でもう一度作る again and again adds a take each time", async ({
  page,
}) => {
  test.setTimeout(3 * 30_000);
  /** Where each operation of the foot of `card` is: from the right edge of the card, and from the top of the foot. */
  const places = (card: Locator) =>
    card.evaluate((one) => {
      const right = one.getBoundingClientRect().right;
      const top = one.querySelector(".foot")!.getBoundingClientRect().top;
      return Array.from(
        one.querySelectorAll<HTMLElement>(".foot .actions > *"),
      ).map((action) => {
        const box = action.getBoundingClientRect();
        return `${action.getAttribute("aria-label")} ${(right - box.left).toFixed(1)} ${(box.top - top).toFixed(1)}`;
      });
    });
  for (const [kind, width] of [
    ["video", 1280],
    ["video", 400],
    ["still", 1280],
  ] as const) {
    await test.step(`${kind}, ${width}px`, async () => {
      fresh();
      await page.setViewportSize({ width, height: 800 });
      await page.goto("/");
      const text = `${kind}-${width}`;
      if (kind === "video") {
        await order(page, text);
      } else {
        await orderStill(page, text);
      }
      const card = cards(page).last();
      await unfold(card);
      const first = await places(card);
      expect(first).toHaveLength(kind === "video" ? 6 : 7);
      await expect(stopper(card)).toBeHidden();
      set("hold");
      await againOf(card).click();
      await expect(tallied(card)).toHaveText(/\/2$/);
      expect(await places(card)).toEqual(first);
      await expect(stopper(card)).toBeVisible();
      await expect(takePill(card, 2)).toHaveAccessibleName(/^候補 2・生成中/);
      expect(await places(card)).toEqual(first);
      // turned to the take in the making: what works on what was made cannot be used
      const foot = (await card.locator(".foot").boundingBox())!.y;
      await pickOf(card, 2).click();
      expect(await places(card)).toEqual(first);
      expect((await card.locator(".foot").boundingBox())!.y).toBeCloseTo(
        foot,
        0,
      );
      const made = kind === "video" ? ["コマを切り出す"] : ["次に使う"];
      for (const name of made) {
        await expect(card.getByRole("button", { name })).toBeDisabled();
      }
      if (kind === "still") {
        const save = card.getByRole("link", { name: "保存する" });
        await expect(save).toHaveCount(0);
        await expect(card.locator('a[aria-label="保存する"]')).toHaveAttribute(
          "aria-disabled",
          "true",
        );
      }
      clear("hold");
      await expect(takePill(card, 2)).toHaveAccessibleName(/^候補 2・出来た/);
      expect(await places(card)).toEqual(first);
      await expect(stopper(card)).toBeHidden();
      // nothing to stop: the place is kept, and the keyboard passes it over
      expect(
        await card.locator('.actions [aria-label="止める"]').evaluate((one) => {
          (one as HTMLElement).focus();
          return document.activeElement === one;
        }),
      ).toBe(false);
      await dropTake(card, 2);
      await expect(takeList(card)).toHaveCount(0);
      expect(await places(card)).toEqual(first);

      // pressed again and again without moving the pointer: a take each time, and nothing else
      const again = (await againOf(card).boundingBox())!;
      const downloads: string[] = [];
      page.on("download", (download) => downloads.push(download.url()));
      for (let n = 2; n <= 4; n += 1) {
        await page.mouse.click(
          again.x + again.width / 2,
          again.y + again.height / 2,
        );
        await expect(card.locator(".takes .pick")).toHaveCount(n);
      }
      expect(await places(card)).toEqual(first);
      await expect(
        card.getByRole("group", { name: "コマを切り出す" }),
      ).toHaveCount(0);
      await expect(
        card.getByRole("group", { name: "この静止画を次に使う" }),
      ).toHaveCount(0);
      expect(downloads).toEqual([]);
      await takesOver(page, text, 4);
    });
  }
});

test.describe("on a screen that is touched", () => {
  test.use({ hasTouch: true, viewport: { width: 400, height: 800 } });

  test("a tap turns the card to a take; a finger that rests on it opens its menu and turns nothing @scene", async ({
    page,
  }) => {
    await onScene(page, "four takes", fourTakes, fresh);
    await page.goto("/");
    const card = cards(page).first();
    await opener(card).tap();
    await expect(opener(card)).toHaveAttribute("aria-expanded", "true");
    await pickOf(card, 2).tap();
    await expect(takePill(card, 2)).toBeChecked();
    const box = (await pickOf(card, 3).boundingBox())!;
    const finger = {
      pointerType: "touch",
      clientX: box.x + 8,
      clientY: box.y + 8,
      bubbles: true,
    };
    await pickOf(card, 3).dispatchEvent("pointerdown", finger);
    await expect(takeMenu(page)).toHaveAccessibleName("候補 3");
    await pickOf(card, 3).dispatchEvent("pointerup", finger);
    await pickOf(card, 3).dispatchEvent("click");
    await expect(takePill(card, 2)).toBeChecked();
    await expect(takeMenu(page)).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(takePill(card, 2)).toBeChecked();
  });
});

test("the menu of a tab has no line and no room between its items", async ({
  page,
}) => {
  await page.goto("/");
  await addLabel(page, "解説");
  await tab(page, "解説").click({ button: "right" });
  await expect(menu(page)).toBeVisible();
  await expect(menu(page).getByRole("separator")).toHaveCount(0);
  const boxes = await menu(page)
    .getByRole("menuitem")
    .evaluateAll((all) => all.map((one) => one.getBoundingClientRect()));
  for (let n = 1; n < boxes.length; n += 1) {
    expect(Math.abs(boxes[n].top - boxes[n - 1].bottom)).toBeLessThanOrEqual(
      0.5,
    );
  }
});

/** Puts pictures in the stand-in for the depot under labels, as another program or an earlier order would have: `threejs/<path>`, made at `ms`. `labels` says which labels the depot has, and whether each is R18. */
function depotHas(
  labels: Record<string, boolean>,
  items: {
    path: string;
    title: string;
    labels: string[];
    ms: number;
    buffer?: Buffer;
  }[],
) {
  mkdirSync(join(ROOT, "depot/threejs"), { recursive: true });
  for (const item of items) {
    writeFileSync(join(ROOT, "depot/threejs", item.path), item.buffer ?? PNG);
  }
  writeFileSync(
    join(ROOT, "depot_catalog.json"),
    JSON.stringify({
      labels,
      items: items.map((item) => ({
        kind: "image",
        source: "threejs",
        path: item.path,
        title: item.title,
        labels: item.labels,
        modified_ms: item.ms,
        trashed_ms: null,
        width: 32,
        height: 18,
      })),
    }),
  );
}

/** The names of the pictures a window to choose them in shows, in their order. */
async function pictureNames(picker: Locator): Promise<string[]> {
  return picker
    .getByRole("listitem")
    .getByRole("button")
    .evaluateAll((buttons) =>
      buttons.map((button) => button.getAttribute("aria-label") ?? ""),
    );
}

test("the window of a reference picture opens on the pictures of the open label, in three tabs", async ({
  page,
}) => {
  await page.goto("/");
  await slot(page, "設定画").getByRole("button").click();
  const picker = page.getByRole("dialog", { name: "設定画を選ぶ" });
  await expect(picker.getByRole("tab")).toHaveText([
    "同ラベル",
    "別ラベル",
    "depot",
  ]);
  await expect(stockTab(picker, "同ラベル")).toHaveAttribute(
    "aria-selected",
    "true",
  );
  const files = picker.getByRole("button", { name: "ファイルから" });
  await expect(files).toBeFocused();
  await expect(picker.getByRole("searchbox")).toBeVisible();
  // the tabs, then the row of the file and the filter, then the pictures
  const tabs = (await picker.getByRole("tablist").boundingBox())!;
  const bar = (await files.boundingBox())!;
  expect(tabs.y + tabs.height).toBeLessThanOrEqual(bar.y);
  // nothing under the label yet: a line says so, and a file can still be chosen
  await expect(picker.getByRole("tabpanel")).toContainText("まだありません");
  await expect(files).toBeEnabled();
  await shot(page, "picker-same-empty-dark", true);

  // the keyboard: back to the tabs, and the arrows move among them and open them
  await page.keyboard.press("Shift+Tab");
  await expect(stockTab(picker, "同ラベル")).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await expect(stockTab(picker, "別ラベル")).toBeFocused();
  await expect(stockTab(picker, "別ラベル")).toHaveAttribute(
    "aria-selected",
    "true",
  );
  await expect(picker.getByRole("tabpanel")).toContainText(
    "ほかのラベルがありません",
  );
  await page.keyboard.press("ArrowRight");
  await expect(stockTab(picker, "depot")).toBeFocused();
  await expect(picker.getByRole("button", { name: "執務室" })).toBeVisible();
  await page.keyboard.press("ArrowRight");
  await expect(stockTab(picker, "同ラベル")).toBeFocused();
  await page.keyboard.press("ArrowLeft");
  await expect(stockTab(picker, "depot")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(picker).toHaveCount(0);

  // the window of the first frame is as it was: no tabs, the depot's pictures
  await slot(page, "開始画").getByRole("button").click();
  const first = page.getByRole("dialog", { name: "開始画を選ぶ" });
  await expect(first.getByRole("button", { name: "執務室" })).toBeVisible();
  await expect(first.getByRole("tablist")).toHaveCount(0);
  await expect(first.getByRole("tab")).toHaveCount(0);
  await expect(
    first.getByRole("button", { name: "ファイルから" }),
  ).toBeFocused();
});

test("a file that was a reference picture of an order is offered under its label the next time", async ({
  page,
}) => {
  await page.goto("/");
  await words(page).fill("猫が振り向く");
  await slot(page, "設定画").getByRole("button").click();
  const picker = page.getByRole("dialog", { name: "設定画を選ぶ" });
  const chooser = page.waitForEvent("filechooser");
  await picker.getByRole("button", { name: "ファイルから" }).click();
  await (
    await chooser
  ).setFiles({ name: "猫.png", mimeType: "image/png", buffer: TALL_PNG });
  await make(page).click();
  await expect(cards(page).last()).toHaveAttribute("data-phase", "done");
  // it went to the depot, under the name of the label and titled after the file
  const sent = () =>
    depotPuts().filter((put) => put.startsWith("/api/files/video-desk/refs/"));
  await expect.poll(sent).toHaveLength(1);
  expect(sent()[0]).toMatch(
    /^\/api\/files\/video-desk\/refs\/猫-[0-9a-f]{8}\.png\?label=未分類&title=猫\.png$/,
  );

  // the next window of a reference picture has it under the label
  await slot(page, "設定画", { exact: true })
    .last()
    .getByRole("button")
    .click();
  const again = page.getByRole("dialog", { name: "設定画を選ぶ" });
  const cat = again.getByRole("button", { name: "猫.png" });
  await expect(cat).toBeVisible();
  expect(await pictureNames(again)).toEqual(["猫.png"]);
  await cat.click();
  await again.getByRole("button", { name: "1 枚を入れる" }).click();
  await expect(shown(page, "設定画 2")).toHaveAttribute(
    "src",
    /^\/api\/depot\/thumb\/video-desk\/refs\/%E7%8C%AB-[0-9a-f]{8}\.png$/,
  );
  // ordered with it, the picture is not sent again
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  await expect(cards(page).last()).toHaveAttribute("data-phase", "done");
  const { jobs } = (await (
    await page.request.get("/api/jobs?label=default")
  ).json()) as { jobs: Kept[] };
  expect(jobs.at(-1)?.pictures.refs).toHaveLength(2);
  await expect
    .poll(
      () => depotPuts().filter((put) => put.startsWith("/api/files/")).length,
    )
    .toBe(1);
});

test("the depot tab lists the pictures the window listed before, in the same order", async ({
  page,
}) => {
  await page.goto("/");
  await slot(page, "開始画").getByRole("button").click();
  const first = page.getByRole("dialog", { name: "開始画を選ぶ" });
  await expect(first.getByRole("button", { name: "執務室" })).toBeVisible();
  const before = await pictureNames(first);
  expect(before).toEqual(["執務室", "threejs/other.png"]);
  await page.keyboard.press("Escape");

  await slot(page, "設定画").getByRole("button").click();
  const refs = page.getByRole("dialog", { name: "設定画を選ぶ" });
  await stockTab(refs, "depot").click();
  await expect(refs.getByRole("button", { name: "執務室" })).toBeVisible();
  expect(await pictureNames(refs)).toEqual(before);
});

test("another label's pictures are chosen by its name, and an ordinary label offers no R18 one", async ({
  page,
}) => {
  depotHas({ りんご: false, 別室: true }, [
    { path: "apple.png", title: "りんごの絵", labels: ["りんご"], ms: 5 },
    { path: "night.png", title: "夜の絵", labels: ["別室"], ms: 6 },
  ]);
  await page.goto("/");
  await addLabel(page, "りんご");
  await addLabel(page, "別室", "R18");
  await addLabel(page, "猫の部屋");
  await tab(page, "猫の部屋").click();
  await slot(page, "設定画").getByRole("button").click();
  const picker = page.getByRole("dialog", { name: "設定画を選ぶ" });
  await stockTab(picker, "別ラベル").click();
  const which = picker.getByRole("combobox", { name: "ラベル" });
  // the labels besides the open one, without the R18 one
  await expect(which.locator("option")).toHaveText(["未分類", "りんご"]);
  // the first of them has no picture in the depot
  await expect(picker.getByRole("tabpanel")).toContainText("まだありません");
  await which.selectOption({ label: "りんご" });
  await expect(
    picker.getByRole("button", { name: "りんごの絵" }),
  ).toBeVisible();
  expect(await pictureNames(picker)).toEqual(["りんごの絵"]);
  // the select stands within the window, on its own row above the file and the filter
  const box = (await which.boundingBox())!;
  const files = (await picker
    .getByRole("button", { name: "ファイルから" })
    .boundingBox())!;
  expect(box.y + box.height).toBeLessThanOrEqual(files.y);
  await shot(page, "picker-other-dark", true);
  await page.keyboard.press("Escape");

  // under the R18 label: its own pictures, and every other label to choose from
  await tab(page, "別室 R18").click();
  await slot(page, "設定画").getByRole("button").click();
  const zoned = page.getByRole("dialog", { name: "設定画を選ぶ" });
  await expect(zoned.getByRole("button", { name: "夜の絵" })).toBeVisible();
  await stockTab(zoned, "別ラベル").click();
  await expect(
    zoned.getByRole("combobox", { name: "ラベル" }).locator("option"),
  ).toHaveText(["未分類", "りんご", "猫の部屋"]);
});

test("the filter works on the open tab, and pictures marked under two tabs go in together", async ({
  page,
}) => {
  depotHas({ 未分類: false }, [
    { path: "cat.png", title: "猫の絵", labels: ["未分類"], ms: 9 },
  ]);
  await page.goto("/");
  await slot(page, "設定画").getByRole("button").click();
  const picker = page.getByRole("dialog", { name: "設定画を選ぶ" });
  const cat = picker.getByRole("button", { name: "猫の絵" });
  const office = picker.getByRole("button", { name: "執務室" });
  await expect(cat).toBeVisible();
  expect(await pictureNames(picker)).toEqual(["猫の絵"]);
  // a word of a picture that is under another tab finds nothing here
  await picker.getByRole("searchbox").fill("執務");
  await expect(picker.getByRole("tabpanel")).toContainText("絵がありません");
  await stockTab(picker, "depot").click();
  await expect(office).toBeVisible();
  expect(await pictureNames(picker)).toEqual(["執務室"]);
  await picker.getByRole("searchbox").fill("");

  // one under the depot tab, one under the label's: both go in, in the order they were marked
  await office.click();
  await stockTab(picker, "同ラベル").click();
  await cat.click();
  await expect(cat).toHaveText("2");
  await stockTab(picker, "depot").click();
  await expect(office).toHaveAttribute("aria-pressed", "true");
  await picker.getByRole("button", { name: "2 枚を入れる" }).click();
  await expect(picker).toHaveCount(0);
  await expect(shown(page, "設定画 1")).toHaveAttribute(
    "src",
    "/api/depot/thumb/threejs/office.png",
  );
  await expect(shown(page, "設定画 2")).toHaveAttribute(
    "src",
    "/api/depot/thumb/threejs/cat.png",
  );
});

test("the window of a picture gives the focus back to its slot, however it is closed @scene", async ({
  page,
}) => {
  // other labels, for the tab of the window that shows another label's pictures
  await onScene(page, "labels", fiveLabels, fresh);
  await page.goto("/");
  await expect(tab(page, "保管")).toBeVisible();
  await expect(tab(page, "未分類")).toHaveAttribute("aria-selected", "true");
  const first = slot(page, "開始画").getByRole("button");
  const more = slot(page, "設定画").getByRole("button");
  // the window without tabs, and the one with them
  const windows = [
    { opener: first, name: "開始画を選ぶ" },
    { opener: more, name: "設定画を選ぶ" },
  ];
  for (const { opener, name } of windows) {
    const picker = page.getByRole("dialog", { name });
    for (const how of ["Escape", "×", "scrim"] as const) {
      await opener.click();
      await expect(
        picker.getByRole("button", { name: "ファイルから" }),
      ).toBeFocused();
      await closeBy(page, picker, how);
      await expect(opener, `${name}: ${how}`).toBeFocused();
    }
    // the filter written in first
    await opener.click();
    await picker.getByRole("searchbox").fill("猫");
    await closeBy(page, picker, "Escape");
    await expect(opener, `${name}: filtered`).toBeFocused();
  }

  // the tabs opened first, and another label chosen
  const refs = page.getByRole("dialog", { name: "設定画を選ぶ" });
  await more.click();
  await stockTab(refs, "depot").click();
  await expect(refs.getByRole("button", { name: "執務室" })).toBeVisible();
  await closeBy(page, refs, "Escape");
  await expect(more).toBeFocused();
  await more.click();
  await stockTab(refs, "別ラベル").click();
  await refs
    .getByRole("combobox", { name: "ラベル" })
    .selectOption({ label: "下書き" });
  await closeBy(page, refs, "×");
  await expect(more).toBeFocused();
  await more.click();
  await stockTab(refs, "depot").click();
  await stockTab(refs, "同ラベル").click();
  await closeBy(page, refs, "scrim");
  await expect(more).toBeFocused();
});

test("a picture that goes into a slot, from the window, from a file, pasted or dropped, or is taken off, leaves the focus on the slot", async ({
  page,
}) => {
  await page.goto("/");
  // one picture from the depot: the slot is the one that changes it now
  await slot(page, "開始画").getByRole("button").click();
  const firstPicker = page.getByRole("dialog", { name: "開始画を選ぶ" });
  await firstPicker.getByRole("button", { name: "執務室" }).click();
  await expect(firstPicker).toHaveCount(0);
  await expect(
    slot(page, "開始画").getByRole("button", { name: "開始画を替える" }),
  ).toBeFocused();

  // one from a file: on the slot while the file is chosen, and after
  const last = slot(page, "終了画");
  await last.getByRole("button").click();
  const lastPicker = page.getByRole("dialog", { name: "終了画を選ぶ" });
  const chooser = page.waitForEvent("filechooser");
  await lastPicker.getByRole("button", { name: "ファイルから" }).click();
  const files = await chooser;
  await expect(lastPicker).toHaveCount(0);
  await expect(last.getByRole("button")).toBeFocused();
  await files.setFiles({
    name: "last.png",
    mimeType: "image/png",
    buffer: PNG,
  });
  await expect(
    last.getByRole("button", { name: "終了画を替える" }),
  ).toBeFocused();
  // taken off again: the slot, empty
  await last.getByRole("button", { name: "終了画を外す" }).click();
  await expect(last.getByRole("button")).toHaveCount(1);
  await expect(last.getByRole("button")).toBeFocused();

  // reference pictures put in together: the empty slot after them, where more go in
  const empty = slot(page, "設定画", { exact: true }).last();
  await empty.getByRole("button").click();
  const refs = page.getByRole("dialog", { name: "設定画を選ぶ" });
  await stockTab(refs, "depot").click();
  await refs.getByRole("button", { name: "執務室" }).click();
  await refs.getByRole("button", { name: "1 枚を入れる" }).click();
  await expect(refs).toHaveCount(0);
  await expect(slot(page, "設定画", { exact: true })).toHaveCount(2);
  await expect(empty.getByRole("button", { name: "設定画" })).toBeFocused();
  // the last places filled: the first of the pictures that went in
  await empty.getByRole("button").click();
  await stockTab(refs, "depot").click();
  await refs.getByRole("button", { name: "執務室" }).click();
  await refs.getByRole("button", { name: "threejs/other.png" }).click();
  await refs.getByRole("button", { name: "2 枚を入れる" }).click();
  await expect(refs).toHaveCount(0);
  await expect(page.getByRole("group", { name: /^設定画/ })).toHaveCount(3);
  await expect(
    slot(page, "設定画 2").getByRole("button", { name: "設定画 2を替える" }),
  ).toBeFocused();

  // one taken off: the same place, on the picture that takes it, or the empty slot after them
  const off = slot(page, "設定画 2").getByRole("button", {
    name: "設定画 2を外す",
  });
  await off.click();
  await expect(page.getByRole("group", { name: /^設定画/ })).toHaveCount(3);
  await expect(off).toBeFocused();
  await slot(page, "設定画 2")
    .getByRole("button", { name: "設定画 2を外す" })
    .click();
  await expect(empty.getByRole("button", { name: "設定画" })).toBeFocused();

  // the last place filled from a file: the picture that went in
  await empty.getByRole("button").click();
  await stockTab(refs, "depot").click();
  await refs.getByRole("button", { name: "執務室" }).click();
  const more = page.waitForEvent("filechooser");
  await refs.getByRole("button", { name: "ファイルから" }).click();
  await (
    await more
  ).setFiles({ name: "third.png", mimeType: "image/png", buffer: PNG });
  await expect(page.getByRole("group", { name: /^設定画/ })).toHaveCount(3);
  await expect(
    slot(page, "設定画 2").getByRole("button", { name: "設定画 2を替える" }),
  ).toBeFocused();

  // a filled one changed: the same slot
  await slot(page, "設定画 1")
    .getByRole("button", { name: "設定画 1を替える" })
    .click();
  await stockTab(refs, "depot").click();
  await refs.getByRole("button", { name: "threejs/other.png" }).click();
  await expect(refs).toHaveCount(0);
  await expect(
    slot(page, "設定画 1").getByRole("button", { name: "設定画 1を替える" }),
  ).toBeFocused();

  // a file pasted onto the empty slot that has the focus: the slot, filled
  await last.getByRole("button").focus();
  await handFiles(last.getByRole("button"), "paste");
  await expect(
    last.getByRole("button", { name: "終了画を替える" }),
  ).toBeFocused();
  // one dropped onto it: the same
  const firstSlot = slot(page, "開始画");
  await firstSlot.getByRole("button", { name: "開始画を外す" }).click();
  await expect(firstSlot.getByRole("button")).toBeFocused();
  await handFiles(firstSlot, "drop");
  await expect(
    firstSlot.getByRole("button", { name: "開始画を替える" }),
  ).toBeFocused();
  // reference pictures pasted onto the empty slot after them that fill the last place: the
  // first that went in; what had no place is told
  await slot(page, "設定画 3")
    .getByRole("button", { name: "設定画 3を外す" })
    .click();
  await expect(empty.getByRole("button", { name: "設定画" })).toBeFocused();
  await handFiles(empty.getByRole("button"), "paste", 2);
  await expect(page.getByRole("group", { name: /^設定画/ })).toHaveCount(3);
  await expect(
    slot(page, "設定画 3").getByRole("button", { name: "設定画 3を替える" }),
  ).toBeFocused();
  await expect(page.getByText("1 枚は入れませんでした")).toBeVisible();
  // dropped where another has the focus: it keeps it
  await last.getByRole("button", { name: "終了画を外す" }).click();
  await words(page).focus();
  await handFiles(last, "drop");
  await expect(
    last.getByRole("button", { name: "終了画を替える" }),
  ).toBeVisible();
  await expect(words(page)).toBeFocused();
});

test("pictures pasted while the window of a slot is open go in as files chosen from it do; words go into its filter", async ({
  page,
}) => {
  await page.goto("/");
  /** The width of the picture in the slot `name`: the wide picture is 32, the tall one 18. */
  const width = (name: string) =>
    shown(page, name).evaluate((img: HTMLImageElement) => img.naturalWidth);
  const filesOf = (picker: Locator) =>
    picker.getByRole("button", { name: "ファイルから" });
  const more = slot(page, "設定画", { exact: true }).last();
  const refs = page.getByRole("dialog", { name: "設定画を選ぶ" });

  await test.step("the picture a video begins with, and the one a still changes", async () => {
    const first = slot(page, "開始画");
    await first.getByRole("button").click();
    const picker = page.getByRole("dialog", { name: "開始画を選ぶ" });
    await expect(filesOf(picker)).toBeFocused();
    expect(await handFiles(filesOf(picker), "paste")).toBe(true);
    await expect(picker).toHaveCount(0);
    await expect(shown(page, "開始画")).toHaveAttribute("src", /^blob:/);
    await expect(
      first.getByRole("button", { name: "開始画を替える" }),
    ).toBeFocused();

    await pickKind(page, "静止画");
    const base = slot(page, "元画像");
    await base.getByRole("button", { name: "元画像を替える" }).click();
    const again = page.getByRole("dialog", { name: "元画像を選ぶ" });
    await handFiles(filesOf(again), "paste", [TALL_PNG]);
    await expect(again).toHaveCount(0);
    await expect.poll(() => width("元画像")).toBe(18);
    await expect(
      base.getByRole("button", { name: "元画像を替える" }),
    ).toBeFocused();
    await pickKind(page, "動画");
  });

  await test.step("reference pictures: those marked go in first, then the one pasted", async () => {
    await more.getByRole("button").click();
    await stockTab(refs, "depot").click();
    const office = refs.getByRole("button", { name: "執務室" });
    await office.click();
    await expect(office).toBeFocused();
    expect(await handFiles(office, "paste")).toBe(true);
    await expect(refs).toHaveCount(0);
    await expect(shown(page, "設定画 1")).toHaveAttribute(
      "src",
      "/api/depot/thumb/threejs/office.png",
    );
    await expect(shown(page, "設定画 2")).toHaveAttribute("src", /^blob:/);
    // a place is left: the empty slot after them, where more go in
    await expect(more.getByRole("button", { name: "設定画" })).toBeFocused();
  });

  await test.step("more pictures than there is room for: as many go in as fit, and the rest is told", async () => {
    await slot(page, "設定画 2")
      .getByRole("button", { name: "設定画 2を外す" })
      .click();
    await more.getByRole("button").click();
    await handFiles(filesOf(refs), "paste", 3);
    await expect(refs).toHaveCount(0);
    await expect(page.getByRole("group", { name: /^設定画/ })).toHaveCount(3);
    await expect(page.locator(".problem")).toHaveText(
      "設定画は 3 枚までです（1 枚は入れませんでした）",
    );
    // the last places filled: the first of the pictures that went in
    await expect(
      slot(page, "設定画 2").getByRole("button", { name: "設定画 2を替える" }),
    ).toBeFocused();
  });

  await test.step("where one picture goes in, the first of those pasted", async () => {
    await slot(page, "設定画 1")
      .getByRole("button", { name: "設定画 1を替える" })
      .click();
    await handFiles(filesOf(refs), "paste", [TALL_PNG, PNG]);
    await expect(refs).toHaveCount(0);
    await expect(page.getByRole("group", { name: /^設定画/ })).toHaveCount(3);
    await expect.poll(() => width("設定画 1")).toBe(18);
    await expect(
      slot(page, "設定画 1").getByRole("button", { name: "設定画 1を替える" }),
    ).toBeFocused();
  });

  await test.step("words go into the filter, and the window stays; a picture with words goes in", async () => {
    const last = slot(page, "終了画");
    await last.getByRole("button").click();
    const picker = page.getByRole("dialog", { name: "終了画を選ぶ" });
    const filter = picker.getByRole("searchbox");
    await filter.focus();
    expect(await handFiles(filter, "paste", 0, "執務室")).toBe(false);
    // as the user pastes: from the clipboard, by the keys
    await page
      .context()
      .grantPermissions(["clipboard-read", "clipboard-write"]);
    await page.evaluate(() => navigator.clipboard.writeText("執務室"));
    await page.keyboard.press("Control+V");
    await expect(filter).toHaveValue("執務室");
    await expect(picker.getByRole("button", { name: "執務室" })).toBeVisible();
    await expect(
      picker.getByRole("button", { name: "threejs/other.png" }),
    ).toHaveCount(0);
    await expect(shown(page, "終了画")).toHaveCount(0);

    // a picture copied from a page comes with words: the picture goes in
    expect(await handFiles(filter, "paste", 1, "執務室")).toBe(true);
    await expect(picker).toHaveCount(0);
    await expect(shown(page, "終了画")).toHaveAttribute("src", /^blob:/);
    await expect(
      last.getByRole("button", { name: "終了画を替える" }),
    ).toBeFocused();
  });

  await test.step("a picture that is gone is chosen again by a paste, and the order is made", async () => {
    await words(page).fill("執務室の猫");
    await slot(page, "開始画")
      .getByRole("button", { name: "開始画を替える" })
      .click();
    const picker = page.getByRole("dialog", { name: "開始画を選ぶ" });
    await picker.getByRole("button", { name: "執務室" }).click();
    await expect(picker).toHaveCount(0);
    // the depot loses it before the order is made
    rmSync(join(ROOT, "depot/threejs/office.png"));
    await make(page).click();
    const again = slot(page, "開始画").getByRole("button", {
      name: "開始画を選び直す",
    });
    await expect(again).toContainText("無くなりました");

    await again.click();
    expect(await handFiles(filesOf(picker), "paste")).toBe(true);
    await expect(picker).toHaveCount(0);
    await expect(shown(page, "開始画")).toHaveAttribute("src", /^blob:/);
    await expect(
      slot(page, "開始画").getByRole("button", { name: "開始画を替える" }),
    ).toBeFocused();
    await make(page).click();
    await expect(cards(page)).toHaveCount(1);
    await expect(cards(page).first()).toHaveAttribute("data-phase", "done");
    await expect(page.locator(".problem")).toHaveCount(0);
  });

  await test.step("under an R18 tab the picture goes into the form of that tab", async () => {
    await addLabel(page, "別室", "R18");
    await expect(tab(page, "別室 R18")).toHaveAttribute(
      "aria-selected",
      "true",
    );
    await expect(shown(page, "開始画")).toHaveCount(0);
    await slot(page, "開始画").getByRole("button").click();
    const picker = page.getByRole("dialog", { name: "開始画を選ぶ" });
    await handFiles(filesOf(picker), "paste", [TALL_PNG]);
    await expect(picker).toHaveCount(0);
    await expect.poll(() => width("開始画")).toBe(18);
    await tab(page, "未分類").click();
    await expect.poll(() => width("開始画")).toBe(32);
    await tab(page, "別室 R18").click();
    await expect.poll(() => width("開始画")).toBe(18);
  });
});

test("the question about deleting gives the focus back to its bin; a card that goes hands it on to the card in its place, or to the words @scene", async ({
  page,
}) => {
  await onScene(page, "joins", threeInARow, fresh);
  // a label to put a video under
  await page.request.post("/api/labels", { data: { name: "解説" } });
  await page.goto("/");
  await expect(cards(page).locator("video")).toHaveCount(3);
  await expect(tab(page, "解説")).toBeVisible();
  const asked = page.getByRole("dialog", { name: "動画を消す" });
  const bin = (card: Locator) =>
    card.getByRole("button", { name: "消す", exact: true });

  // given up in every way: the bin that asked
  await unfold(cards(page).first());
  for (const how of ["Escape", "やめる", "scrim"] as const) {
    await bin(cards(page).first()).click();
    await expect(asked.getByRole("button", { name: "やめる" })).toBeFocused();
    await closeBy(page, asked, how);
    await expect(bin(cards(page).first()), how).toBeFocused();
  }
  await expect(cards(page)).toHaveCount(3);

  // deleted: the row of the card that takes its place
  await bin(cards(page).first()).click();
  await asked.getByRole("button", { name: "消す" }).click();
  await expect(cards(page)).toHaveCount(2);
  await expect(cards(page).first()).toContainText("二本目");
  await expect(opener(cards(page).first())).toBeFocused();

  // put under another label: the same
  await unfold(cards(page).first());
  await cards(page)
    .first()
    .getByRole("button", { name: "ラベルを移す" })
    .click();
  await page
    .getByRole("dialog", { name: "ラベルを移す" })
    .getByRole("button", { name: "解説" })
    .click();
  await expect(cards(page)).toHaveCount(1);
  await expect(opener(cards(page).first())).toBeFocused();

  // the last card: the words of the form
  await unfold(cards(page).first());
  await bin(cards(page).first()).click();
  await asked.getByRole("button", { name: "消す" }).click();
  await expect(cards(page)).toHaveCount(0);
  await expect(words(page)).toBeFocused();
});

test("the windows of pictures and of deleting are opened, used and closed with the keyboard alone, and the focus goes on @scene", async ({
  page,
}) => {
  // the file dialogs, listened for from the beginning: Playwright catches them a moment after
  // it is told to, and a key press opens one sooner (the page then hears it as given up)
  const choosers: FileChooser[] = [];
  page.on("filechooser", (chooser) => choosers.push(chooser));
  await onScene(page, "two", catAndApple, fresh);
  await page.goto("/");
  await expect(cards(page).locator("video")).toHaveCount(2);
  await words(page).focus();

  // the window of the first frame: closed after the filter, then a picture chosen
  const first = slot(page, "開始画").getByRole("button");
  await pressUntil(page, first);
  await page.keyboard.press("Enter");
  const firstPicker = page.getByRole("dialog", { name: "開始画を選ぶ" });
  await expect(
    firstPicker.getByRole("button", { name: "ファイルから" }),
  ).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.type("執務");
  await page.keyboard.press("Escape");
  await expect(firstPicker).toHaveCount(0);
  await expect(first).toBeFocused();
  await page.keyboard.press("Enter");
  await pressUntil(page, firstPicker.getByRole("button", { name: "執務室" }));
  await page.keyboard.press("Enter");
  await expect(firstPicker).toHaveCount(0);
  await expect(
    slot(page, "開始画").getByRole("button", { name: "開始画を替える" }),
  ).toBeFocused();

  // the window of the last frame: closed by its cross, then a file chosen
  const last = slot(page, "終了画").getByRole("button");
  await pressUntil(page, last);
  await page.keyboard.press("Enter");
  const lastPicker = page.getByRole("dialog", { name: "終了画を選ぶ" });
  await pressUntil(
    page,
    lastPicker.getByRole("button", { name: "閉じる" }),
    "Shift+Tab",
  );
  await page.keyboard.press("Enter");
  await expect(lastPicker).toHaveCount(0);
  await expect(last).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(
    lastPicker.getByRole("button", { name: "ファイルから" }),
  ).toBeFocused();
  await page.keyboard.press("Enter");
  await expect.poll(() => choosers.length).toBe(1);
  await choosers[0].setFiles({
    name: "last.png",
    mimeType: "image/png",
    buffer: PNG,
  });
  await expect(
    slot(page, "終了画").getByRole("button", { name: "終了画を替える" }),
  ).toBeFocused();

  // the window of reference pictures: closed after the tabs, then pictures put in
  const empty = slot(page, "設定画").getByRole("button");
  await pressUntil(page, empty);
  await page.keyboard.press("Enter");
  const refs = page.getByRole("dialog", { name: "設定画を選ぶ" });
  await page.keyboard.press("Shift+Tab");
  await expect(stockTab(refs, "同ラベル")).toBeFocused();
  await page.keyboard.press("ArrowLeft");
  await expect(stockTab(refs, "depot")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(refs).toHaveCount(0);
  await expect(empty).toBeFocused();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("ArrowLeft");
  await pressUntil(page, refs.getByRole("button", { name: "執務室" }));
  await page.keyboard.press("Space");
  await pressUntil(
    page,
    refs.getByRole("button", { name: "1 枚を入れる" }),
    "Shift+Tab",
  );
  await page.keyboard.press("Enter");
  await expect(refs).toHaveCount(0);
  await expect(slot(page, "設定画", { exact: true })).toHaveCount(2);
  await expect(
    slot(page, "設定画", { exact: true }).last().getByRole("button"),
  ).toBeFocused();

  // the question about deleting: given up, then the card deleted
  const card = cards(page).first();
  await pressUntil(page, opener(card), "Shift+Tab");
  await page.keyboard.press("Enter");
  await expect(opener(card)).toHaveAttribute("aria-expanded", "true");
  const bin = card.getByRole("button", { name: "消す", exact: true });
  await pressUntil(page, bin);
  await page.keyboard.press("Enter");
  const asked = page.getByRole("dialog", { name: "動画を消す" });
  await expect(asked.getByRole("button", { name: "やめる" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(asked).toHaveCount(0);
  await expect(bin).toBeFocused();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Enter");
  await expect(asked).toHaveCount(0);
  await expect(bin).toBeFocused();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Tab");
  await expect(asked.getByRole("button", { name: "消す" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(cards(page)).toHaveCount(1);
  await expect(opener(cards(page).first())).toBeFocused();

  // the last card: the words
  await page.keyboard.press("Enter");
  await pressUntil(page, bin);
  await page.keyboard.press("Enter");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(cards(page)).toHaveCount(0);
  await expect(words(page)).toBeFocused();
});

test("a video in the making says about how long such a video takes", async ({
  page,
}) => {
  await page.goto("/");
  await order(page, "一本目");
  set("hold");
  await words(page).fill("二本目");
  await make(page).click();
  const second = cards(page).last();
  await expect(second.getByRole("status")).toHaveText(
    /生成中 \d+:\d\d（およそ \d+:\d\d）$/,
  );
  await expect(page.locator("body")).not.toContainText("いつもは");
  await shot(page, "generating-about-dark");
});

test("the window of a reference picture fits, with each of its tabs @scene", async ({
  page,
}) => {
  // each step has the time a test has
  test.setTimeout(8 * 30_000);
  await onScene(page, "empty", nothing, fresh);
  for (const theme of ["dark", "light"] as const) {
    for (const width of [1280, 800, 400, 320]) {
      await test.step(`${theme}, ${width}px`, async () => {
        // the step before added a label
        await rewind(page, "empty");
        const long = "背景と小物と人物の見た目をまとめたラベル";
        depotHas({ 未分類: false, [long]: false }, [
          ...[1, 2, 3, 4, 5].map((n) => ({
            path: `same-${n}.png`,
            title: `同じラベルの絵 ${n}`,
            labels: ["未分類"],
            ms: 10 + n,
            buffer: n % 2 === 0 ? TALL_PNG : PNG,
          })),
          ...[1, 2].map((n) => ({
            path: `other-${n}.png`,
            title: `別のラベルの絵 ${n}`,
            labels: [long],
            ms: 20 + n,
          })),
        ]);
        await page.emulateMedia({ colorScheme: theme });
        await page.setViewportSize({ width, height: 800 });
        await page.goto("/");
        await addLabel(page, long);
        await tab(page, "未分類").click();
        await slot(page, "設定画").getByRole("button").click();
        const picker = page.getByRole("dialog", { name: "設定画を選ぶ" });
        for (const [name, file] of [
          ["同ラベル", "same"],
          ["別ラベル", "other"],
          ["depot", "depot"],
        ] as const) {
          await stockTab(picker, name).click();
          await expect(picker.getByRole("listitem").first()).toBeVisible();
          expect(await overflow(page)).toBeLessThanOrEqual(0);
          // the tabs and every control stay inside the window
          const frame = (await picker.boundingBox())!;
          for (const part of [
            picker.getByRole("tablist"),
            picker.getByRole("button", { name: "ファイルから" }),
            picker.getByRole("searchbox"),
            picker.getByRole("button", { name: /枚を入れる$/ }),
            ...(name === "別ラベル"
              ? [picker.getByRole("combobox", { name: "ラベル" })]
              : []),
          ]) {
            const box = (await part.boundingBox())!;
            expect(box.x).toBeGreaterThanOrEqual(frame.x);
            expect(box.x + box.width).toBeLessThanOrEqual(
              frame.x + frame.width + 0.5,
            );
          }
          // the picture shows the tabs at rest, without the hover of the pointer
          await page.mouse.move(1, 799);
          await shot(page, `picker-${file}-${theme}-${width}`, true);
        }
      });
    }
  }
});

// The pictures the form holds are its own: a picture a job put back into the form, or a still
// that is used next, is a copy, which stays when that job or that take is deleted.

/** A video made from three pictures: the first and the last from files, the reference picture from the depot. */
const threePictures = async (page: Page) => {
  await words(page).fill("三枚の絵の動画");
  await pictureInto(page, "開始画", "開始画を選ぶ");
  await pictureInto(page, "終了画", "終了画を選ぶ", TALL_PNG);
  await slot(page, "設定画").getByRole("button").click();
  const picker = page.getByRole("dialog", { name: "設定画を選ぶ" });
  await stockTab(picker, "depot").click();
  await picker.getByRole("button", { name: "執務室" }).click();
  await picker.getByRole("button", { name: "1 枚を入れる" }).click();
  await make(page).click();
  await expect(cards(page).last()).toHaveAttribute("data-phase", "done");
  await expect(cards(page).last().locator("video")).toHaveCount(1);
  // the reference picture is given the depot's label of the open tab
  await expect
    .poll(async () => {
      const job = (await (
        await page.request.get(`/api/jobs?label=default`)
      ).json()) as { jobs: { filing?: string[] }[] };
      return job.jobs[0]?.filing;
    })
    .toBeUndefined();
};

/** Opens the desk of the scene of a video of three pictures, and puts that job back into the form with the pencil. */
const putBackThree = prep("putBackThree", async (page: Page) => {
  await onScene(page, "three pictures", threePictures, fresh);
  await page.goto("/");
  await expect(cards(page)).toHaveCount(1);
  const card = cards(page).first();
  await unfold(card);
  await card.getByRole("button", { name: "直して作る", exact: true }).click();
  await expect(words(page)).toHaveValue("三枚の絵の動画");
  for (const name of ["開始画", "終了画", "設定画"]) {
    await expect(shown(page, name)).toHaveAttribute("src", /^blob:/);
  }
  return card;
});

/** Deletes the job of a card of one take, after the question: `left` cards stay. */
async function deleteJob(page: Page, card: Locator, left: number) {
  await unfold(card);
  await card.getByRole("button", { name: "消す", exact: true }).click();
  await asking(page).getByRole("button", { name: "消す" }).click();
  await expect(cards(page)).toHaveCount(left);
}

/** The pictures of the job with these words, as the server keeps them. */
async function picturesOf(page: Page, text: string, label = "default") {
  const list = await page.request.get(`/api/jobs?label=${label}`);
  const { jobs } = (await list.json()) as {
    jobs: {
      instruction: string;
      pictures: Record<
        "first" | "last" | "base",
        (Size & { name?: string; depot?: string }) | null
      > & { refs: (Size & { name?: string; depot?: string })[] };
    }[];
  };
  return jobs.find((job) => job.instruction === text)?.pictures;
}

test("a job put back into the form, ordered with other words and deleted, leaves the form its pictures to order again @scene", async ({
  page,
}) => {
  const first = await putBackThree(page);
  await words(page).fill("言葉を替えた二本目");
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  await expect(cards(page).last()).toHaveAttribute("data-phase", "done");

  // the video that was not liked is deleted, and the form is ordered once more
  await deleteJob(page, first, 1);
  await words(page).fill("言葉を替えた三本目");
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  const third = cards(page).last();
  await expect(third).toHaveAttribute("data-phase", "done");
  await expect(page.getByRole("alert")).toHaveCount(0);
  expect(await picturesOf(page, "言葉を替えた三本目")).toMatchObject({
    first: { width: 32, height: 18, name: "picture.png" },
    last: { width: 18, height: 32, name: "picture.png" },
    // the depot item it came from, which is given the label: nothing is copied to the depot
    refs: [{ width: 32, height: 18, depot: "threejs/office.png" }],
  });
  await unfold(third);
  for (const name of ["開始画", "終了画", "設定画 1"]) {
    await expect(third.getByAltText(name)).toBeVisible();
  }
  expect(depotPuts(), "no copy of the depot's picture").toEqual([]);

  // the prompt is written from them as well
  await switchEditing(page);
  await write(page).click();
  await expect(prompt(page)).toHaveValue(/A video of: 言葉を替えた三本目/);
  expect(writings().at(-1)!.texts).toEqual(
    expect.arrayContaining([
      "First frame:",
      "Last frame:",
      "Reference image <Picture 1>:",
    ]),
  );
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("a job put back into the form and deleted before anything is ordered leaves the form its pictures @scene", async ({
  page,
}) => {
  const card = await putBackThree(page);
  await deleteJob(page, card, 0);
  await make(page).click();
  await expect(cards(page)).toHaveCount(1);
  await expect(cards(page).first()).toHaveAttribute("data-phase", "done");
  await expect(page.getByRole("alert")).toHaveCount(0);
  expect(await picturesOf(page, "三枚の絵の動画")).toMatchObject({
    first: { width: 32, height: 18 },
    last: { width: 18, height: 32 },
    refs: [{ width: 32, height: 18 }],
  });
});

test("a job put back into the form with its pictures and ordered unchanged gets another take @scene", async ({
  page,
}) => {
  const card = await putBackThree(page);
  const before = prompts();
  await make(page).click();
  await takesOver(page, "三枚の絵の動画", 2);
  await expect(cards(page)).toHaveCount(1);
  await expect(takePill(card, 2)).toHaveAccessibleName(/^候補 2・出来た/);
  expect(prompts(), "made from the prompt it has").toBe(before);
});

test("a still used next stays in the form when its take is deleted", async ({
  page,
}) => {
  await page.goto("/");
  await orderStill(page, "窓辺で眠る猫");
  const card = cards(page).last();
  const id = (await card.getAttribute("id"))!.replace("job-", "");
  await unfold(card);
  await againOf(card).click();
  await expect(takePill(card, 2)).toHaveAccessibleName(/^候補 2・出来た/);
  await pickOf(card, 2).click();
  await card.getByRole("button", { name: "次に使う" }).click();
  await sendTo(
    card.getByRole("group", { name: "この静止画を次に使う" }),
    "元画像",
  ).click();
  await expect(shown(page, "元画像")).toHaveAttribute("src", /^blob:/);

  await dropTake(card, 2);
  await expect(takePill(card, 2)).toHaveCount(0);
  await stillWords(page).fill("猫に帽子をかぶせる");
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  await expect(cards(page).last()).toHaveAttribute("data-phase", "done");
  await expect(page.getByRole("alert")).toHaveCount(0);
  // named as the desk names the still of a take from the second on
  expect((await picturesOf(page, "猫に帽子をかぶせる"))?.base).toMatchObject({
    width: 64,
    height: 36,
    name: `${id}-2.png`,
  });
});

test("a picture the depot no longer has says so in its slot, stops the order, and is chosen again", async ({
  page,
}) => {
  test.setTimeout(5 * 30_000);
  await page.goto("/");
  await words(page).fill("執務室の猫");
  await slot(page, "設定画").getByRole("button").click();
  const picker = page.getByRole("dialog", { name: "設定画を選ぶ" });
  await stockTab(picker, "depot").click();
  await picker.getByRole("button", { name: "執務室" }).click();
  await picker.getByRole("button", { name: "1 枚を入れる" }).click();
  // the depot loses it before the order is made
  rmSync(join(ROOT, "depot/threejs/office.png"));
  await make(page).click();

  const said = "設定画 1 の絵が無くなっています。選び直すか、外してください";
  const gone = slot(page, "設定画", { exact: true }).first();
  const again = gone.getByRole("button", { name: "設定画を選び直す" });
  await expect(again).toBeVisible();
  await expect(again).toContainText("無くなりました");
  await expect(
    gone.getByRole("button", { name: "設定画を外す" }),
  ).toBeVisible();
  await expect(page.locator(".problem")).toHaveText(said);
  await expect(cards(page)).toHaveCount(0);

  // in either theme, at a wide and a narrow window: the words stay whole, beside the name
  // and the cross
  for (const theme of ["dark", "light"] as const) {
    for (const width of [1280, 400]) {
      await test.step(`${theme}, ${width}px`, async () => {
        await page.emulateMedia({ colorScheme: theme });
        await page.setViewportSize({ width, height: 800 });
        await gone.scrollIntoViewIfNeeded();
        await expect(page.locator(".problem")).toBeInViewport();
        const button = (await again.boundingBox())!;
        const name = (await again.locator(".name").boundingBox())!;
        const cross = (await gone
          .getByRole("button", { name: "設定画を外す" })
          .boundingBox())!;
        // the icon and the words, each inside the slot and clear of the name and the cross
        for (const part of [
          again.locator(".lost svg"),
          again.getByText("無くなりました"),
        ]) {
          const box = (await part.boundingBox())!;
          expect(box.x).toBeGreaterThanOrEqual(button.x);
          expect(box.y).toBeGreaterThanOrEqual(button.y);
          expect(box.x + box.width).toBeLessThanOrEqual(
            button.x + button.width + 0.5,
          );
          expect(box.y + box.height).toBeLessThanOrEqual(
            button.y + button.height + 0.5,
          );
          for (const other of [name, cross]) {
            const apart =
              other.x >= box.x + box.width ||
              other.x + other.width <= box.x ||
              other.y >= box.y + box.height ||
              other.y + other.height <= box.y;
            expect(apart, "clear of the name and the cross").toBe(true);
          }
        }
        // the words fit on their lines
        expect(
          await again
            .locator(".lost")
            .evaluate((one) => one.scrollWidth <= one.clientWidth),
        ).toBe(true);
        expect(await overflow(page)).toBeLessThanOrEqual(0);
        await page.mouse.move(1, 799);
        await shot(page, `slot-gone-${theme}-${width}`);
      });
    }
  }

  // nothing is sent while it is there: neither the order nor the asking for a prompt
  await make(page).click();
  await expect(page.locator(".problem")).toHaveText(said);
  await switchEditing(page);
  await write(page).click();
  await expect(page.getByRole("alert")).toHaveText([said]);
  expect(writings(), "the LLM is not asked").toHaveLength(0);
  await switchEditing(page);

  // chosen again, from a file: the order is made
  await pictureInto(page, "設定画", "設定画を選ぶ");
  await expect(
    slot(page, "設定画", { exact: true })
      .first()
      .getByRole("button", { name: "設定画を替える" }),
  ).toBeVisible();
  await make(page).click();
  await expect(cards(page)).toHaveCount(1);
  await expect(cards(page).first()).toHaveAttribute("data-phase", "done");
  await expect(page.locator(".problem")).toHaveCount(0);
});

test("under an R18 label a job put back into the form and deleted leaves the form its pictures, and they stay in the zone", async ({
  page,
  request,
}) => {
  await page.goto("/");
  await addLabel(page, "別室", "R18");
  await expect(tab(page, "別室 R18")).toHaveAttribute("aria-selected", "true");
  await words(page).fill("別室の一本目");
  await pictureInto(page, "開始画", "開始画を選ぶ");
  await pictureInto(page, "終了画", "終了画を選ぶ", TALL_PNG);
  await pictureInto(page, "設定画", "設定画を選ぶ");
  await make(page).click();
  const first = cards(page).first();
  await expect(first).toHaveAttribute("data-phase", "done");
  // the form still holds the files it was ordered with: the copies take their place
  const ordered = (await shown(page, "設定画").getAttribute("src"))!;
  await unfold(first);
  await first.getByRole("button", { name: "直して作る", exact: true }).click();
  await expect(shown(page, "設定画")).not.toHaveAttribute("src", ordered);
  await expect(shown(page, "設定画")).toHaveAttribute("src", /^blob:/);
  await words(page).fill("別室の二本目");
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  await expect(cards(page).last()).toHaveAttribute("data-phase", "done");

  await deleteJob(page, first, 1);
  await words(page).fill("別室の三本目");
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  const third = cards(page).last();
  await expect(third).toHaveAttribute("data-phase", "done");
  await expect(page.getByRole("alert")).toHaveCount(0);
  await unfold(third);
  for (const name of ["開始画", "終了画", "設定画 1"]) {
    await expect(third.getByAltText(name)).toBeVisible();
  }
  // the new job lies in the zone, and no picture of it lies outside
  const id = (await third.getAttribute("id"))!.replace("job-", "");
  expect(existsSync(join(ROOT, "state/r18/jobs", id))).toBe(true);
  expect(readdirSync(join(ROOT, "state/jobs"))).toEqual([]);
  const all = (await (await request.get("/api/jobs")).json()) as Listed;
  expect(all.jobs, "the list that names no label").toEqual([]);
});

test("under an R18 tab a picture of the label in the depot's zone is ordered, put back with the pencil and written a prompt for", async ({
  page,
  request,
}) => {
  await page.goto("/");
  await addLabel(page, "別室", "R18");
  await expect(tab(page, "別室 R18")).toHaveAttribute("aria-selected", "true");
  const labels = (await (await request.get("/api/labels")).json()) as Labels;
  const zone = labels.labels.find((label) => label.name === "別室")!.id;
  await words(page).fill("別室の一本目");
  await pictureInto(page, "設定画", "設定画を選ぶ");
  await make(page).click();
  await expect(cards(page).first()).toHaveAttribute("data-phase", "done");
  // its reference picture goes into the depot's zone, under the depot's label of the name
  await expect
    .poll(async () => {
      const listed = await request.get(`/api/jobs?label=${zone}`);
      const { jobs } = (await listed.json()) as {
        jobs: { filing?: string[] }[];
      };
      return jobs[0]?.filing;
    })
    .toBeUndefined();

  await test.step("chosen from the label's pictures in the depot", async () => {
    await slot(page, "設定画", { exact: true })
      .first()
      .getByRole("button", { name: "設定画を外す" })
      .click();
    await slot(page, "設定画").getByRole("button").click();
    const picker = page.getByRole("dialog", { name: "設定画を選ぶ" });
    await picker.getByRole("button", { name: "picture.png" }).click();
    await picker.getByRole("button", { name: "1 枚を入れる" }).click();
    await words(page).fill("別室の二本目");
    await make(page).click();
    await expect(cards(page)).toHaveCount(2);
    await expect(cards(page).last()).toHaveAttribute("data-phase", "done");
    const refs = (await picturesOf(page, "別室の二本目", zone))?.refs;
    expect(refs?.[0]?.depot).toMatch(/^video-desk\/r18\/refs\//);
  });

  await test.step("put back with the pencil, and a prompt written from it", async () => {
    const second = cards(page).last();
    await unfold(second);
    await second
      .getByRole("button", { name: "直して作る", exact: true })
      .click();
    await expect(shown(page, "設定画")).toHaveAttribute("src", /^blob:/);
    await switchEditing(page);
    await write(page).click();
    await expect(prompt(page)).toHaveValue(/A video of: 別室の二本目/);
    expect(writings().at(-1)!.texts).toContain("Reference image <Picture 1>:");
    await expect(page.getByRole("alert")).toHaveCount(0);
  });
});

/** Holds the page's requests to `pattern` on their way. Answers with what lets them go and waits until one of them has come back, and the page has had two frames to take it in. */
async function holding(page: Page, pattern: string, part: string) {
  let go = () => {};
  const held = new Promise<void>((resolve) => (go = resolve));
  await page.route(pattern, async (route) => {
    await held;
    await route.continue();
  });
  return async () => {
    const came = page.waitForEvent("requestfinished", (one) =>
      one.url().includes(part),
    );
    go();
    await came;
    await page.evaluate(
      () =>
        new Promise((done) =>
          requestAnimationFrame(() => requestAnimationFrame(done)),
        ),
    );
    await page.unroute(pattern);
  };
}

test("a job or a still sent on under an R18 tab goes into the R18 form when another tab is opened before its copies come", async ({
  page,
}) => {
  await page.goto("/");
  await addLabel(page, "別室", "R18");
  await expect(tab(page, "別室 R18")).toHaveAttribute("aria-selected", "true");
  await words(page).fill("別室の一本目");
  await pictureInto(page, "設定画", "設定画を選ぶ");
  await make(page).click();
  const card = cards(page).first();
  await expect(card).toHaveAttribute("data-phase", "done");
  await words(page).fill("書きかけ");

  await test.step("the pencil", async () => {
    await unfold(card);
    const come = await holding(page, "**/api/jobs/*/pictures/**", "/ref1.png");
    await card.getByRole("button", { name: "直して作る", exact: true }).click();
    await tab(page, "未分類").click();
    await come();
    await expect(words(page)).toHaveValue("");
    await expect(shown(page, "設定画")).toHaveCount(0);
    await tab(page, "別室 R18").click();
    await expect(words(page)).toHaveValue("別室の一本目");
    await expect(shown(page, "設定画")).toHaveAttribute("src", /^blob:/);
  });

  await test.step("次に使う", async () => {
    await orderStill(page, "窓辺で眠る猫");
    const made = cards(page).last();
    await unfold(made);
    await made.getByRole("button", { name: "次に使う" }).click();
    const come = await holding(page, "**/api/jobs/*/takes/*/still", "/still");
    await sendTo(
      made.getByRole("group", { name: "この静止画を次に使う" }),
      "元画像",
    ).click();
    await tab(page, "未分類").click();
    await come();
    await expect(kind(page, "動画")).toBeChecked();
    await expect(shown(page, "開始画")).toHaveCount(0);
    await tab(page, "別室 R18").click();
    await expect(shown(page, "元画像")).toHaveAttribute("src", /^blob:/);
  });
});
