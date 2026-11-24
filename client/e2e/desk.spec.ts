import {
  existsSync,
  mkdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";

import { expect, test, type Page } from "@playwright/test";

import { ROOT } from "../playwright.config";

test.describe.configure({ mode: "serial" });

const FLAGS = [
  "hold",
  "llm_down",
  "comfy_error",
  "gpu_busy",
  "owner",
  "depot_hold",
  "depot_full",
  "depot_label_refused",
];
// A 32x18 PNG.
const PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAACAAAAASCAIAAAC1qksFAAAAIUlEQVR4nGPUqDjBQEvARFPTRy0YtWDUglELRi0YtQAKABYMAYyh/y6gAAAAAElFTkSuQmCC",
  "base64",
);

const words = (page: Page) =>
  page.getByRole("textbox", { name: "どんな動画にするか" });
const make = (page: Page) =>
  page.getByRole("button", { name: "作る", exact: true });
const cards = (page: Page) =>
  page.getByRole("list", { name: "作った動画" }).getByRole("listitem");
const slot = (page: Page, name: string, options: { exact?: boolean } = {}) =>
  page.getByRole("group", { name, ...options });
/** A tab by its whole name: an R18 label's ends in "R18". */
const tab = (page: Page, name: string) =>
  page.getByRole("tab", { name, exact: true });
const menu = (page: Page) => page.getByRole("menu");
/** The item of a tab's menu that writes the label's videos to the depot. */
const exportItem = (page: Page) =>
  menu(page).getByRole("menuitem", { name: /^動画をつないで/ });
/** What the page says about the export of the open tab's label. */
const exportRow = (page: Page) =>
  page.getByRole("group", { name: "depot への書き出し" });

interface Listed {
  jobs: { id: string; phase: string; instruction: string }[];
}

interface Labels {
  labels: { id: string; name: string; r18: boolean; jobs: number }[];
}

/** Adds a label through the window the "+" opens. */
async function addLabel(page: Page, name: string, kind = "普通") {
  await page.getByRole("button", { name: "ラベルを足す" }).click();
  const dialog = page.getByRole("dialog", { name: "ラベルを足す" });
  await dialog.getByRole("textbox", { name: "ラベルの名前" }).fill(name);
  await dialog.getByRole("combobox", { name: "種類" }).selectOption(kind);
  await dialog.getByRole("button", { name: "足す" }).click();
  await expect(dialog).toBeHidden();
}

/** Orders a video under the open tab and waits until it plays. */
async function order(page: Page, text: string) {
  await words(page).fill(text);
  await make(page).click();
  await expect(cards(page).first()).toContainText(text);
  await expect(cards(page).first().locator("video")).toBeVisible();
}

function set(flag: string) {
  writeFileSync(join(ROOT, flag), "");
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

test.beforeEach(async ({ request }) => {
  FLAGS.forEach(clear);
  clear("calls");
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
  const jobs = await all();
  for (const job of jobs) {
    await request.post(`/api/jobs/${job.id}/cancel`);
  }
  await expect
    .poll(async () =>
      (await all()).every((job) =>
        ["done", "failed", "cancelled"].includes(job.phase),
      ),
    )
    .toBe(true);
  for (const job of jobs) {
    await request.delete(`/api/jobs/${job.id}`);
  }
  for (const label of labels) {
    if (label.id === "default") {
      await request.patch("/api/labels/default", { data: { name: "未分類" } });
      await request.delete("/api/labels/default/export");
    } else {
      await request.delete(`/api/labels/${label.id}`);
    }
  }
});

test("words become a video that plays on the page", async ({ page }) => {
  await page.goto("/");
  await expect(words(page)).toBeVisible();
  await expect(cards(page)).toHaveCount(0);
  await shot(page, "empty-dark");
  await words(page).fill("猫が窓の外を見て、こちらへ振り向く");
  await make(page).click();

  const card = cards(page).first();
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

  await slot(page, "最初の絵").getByRole("button").click();
  const picker = page.getByRole("dialog", { name: "最初の絵を選ぶ" });
  await expect(picker.getByRole("button", { name: "執務室" })).toBeVisible();
  const chooser = page.waitForEvent("filechooser");
  await picker.getByRole("button", { name: "ファイルから" }).click();
  await (
    await chooser
  ).setFiles({ name: "first.png", mimeType: "image/png", buffer: PNG });
  await expect(picker).toHaveCount(0);
  await expect(
    slot(page, "最初の絵").getByRole("button", { name: "最初の絵を替える" }),
  ).toBeVisible();

  await slot(page, "設定画").getByRole("button").click();
  const refs = page.getByRole("dialog", { name: "設定画を選ぶ" });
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

  const card = cards(page).first();
  await expect(card.locator("video")).toBeVisible();
  await expect(card.getByAltText("最初の絵")).toBeVisible();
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
  await slot(page, "最初の絵")
    .getByRole("button", { name: "最初の絵を外す" })
    .click();
  await expect(
    slot(page, "最初の絵").getByRole("button", { name: "最初の絵を替える" }),
  ).toHaveCount(0);
});

test("several reference pictures go in at once, from the depot and from files", async ({
  page,
}) => {
  await page.goto("/");
  await words(page).fill("彼女が執務室で振り向く");

  // Two from the depot, marked in the order they will be numbered.
  await slot(page, "設定画").getByRole("button").click();
  const picker = page.getByRole("dialog", { name: "設定画を選ぶ" });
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
  await office.click();
  await expect(picker).toHaveCount(0);
  await expect(page.getByRole("group", { name: /^設定画/ })).toHaveCount(3);

  await make(page).click();
  await expect(page.getByRole("alert")).toHaveCount(0);
  const card = cards(page).first();
  await expect(card.locator("video")).toBeVisible();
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
  await page.goto("/");
  await words(page).fill("一本目");
  await page.getByText("縦", { exact: true }).click();
  await make(page).click();
  const card = cards(page).first();
  await expect(card.locator("video")).toBeVisible();
  await page.getByText("横", { exact: true }).click();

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
  await cut.getByRole("button", { name: "最初の絵にする" }).click();
  await expect(
    slot(page, "最初の絵").getByRole("button", { name: "最初の絵を替える" }),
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
  await cut.getByRole("button", { name: "最後の絵にする" }).click();
  await expect(
    slot(page, "最後の絵").getByRole("button", { name: "最後の絵を替える" }),
  ).toBeVisible();

  await words(page).fill("二本目");
  await make(page).click();
  await expect(cards(page)).toHaveCount(2);
  await expect(cards(page).first().locator("video")).toBeVisible();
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

  const [second, first] = [cards(page).nth(0), cards(page).nth(1)];
  await expect(first.getByRole("status")).toContainText(/生成中 \d:\d\d/);
  await expect(first).toContainText("「一本目」の動画です。");
  await expect(second.getByRole("status")).toHaveText("順番待ち");
  await shot(page, "generating-dark");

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
  const card = cards(page).first();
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
  const failed = cards(page).first();
  await expect(failed.getByRole("status")).toHaveText(
    "prompt を書けませんでした",
  );
  await failed.getByText("詳しく").click();
  await expect(failed).toContainText("HTTP 500");
  await shot(page, "failed-dark");

  clear("llm_down");
  await failed.getByRole("button", { name: "同じ内容でもう一度作る" }).click();
  await expect(cards(page)).toHaveCount(2);
  await expect(cards(page).first().locator("video")).toBeVisible();
});

test("a job is put back into the form to be changed, with its prompt if wanted", async ({
  page,
}) => {
  await page.goto("/");
  await words(page).fill("猫が振り向く");
  await slot(page, "最後の絵").getByRole("button").click();
  await page.getByRole("button", { name: "執務室" }).click();
  await make(page).click();
  const card = cards(page).first();
  await expect(card.locator("video")).toBeVisible();

  await words(page).fill("");
  await slot(page, "最後の絵")
    .getByRole("button", { name: "最後の絵を外す" })
    .click();
  await card.getByRole("button", { name: "直して作る", exact: true }).click();
  await expect(words(page)).toHaveValue("猫が振り向く");
  await expect(words(page)).toBeFocused();
  await expect(
    slot(page, "最後の絵").getByRole("button", { name: "最後の絵を替える" }),
  ).toBeVisible();

  await card.getByText("詳しく").click();
  await card.getByRole("button", { name: "この prompt を直して作る" }).click();
  await expect(words(page)).toHaveValue(/^A video of: 猫が振り向く/);
  await page.getByText("詳しい設定").click();
  await expect(page.getByRole("checkbox")).toBeChecked();
  await words(page).press("Control+Enter");
  await expect(cards(page)).toHaveCount(2);
  await expect(cards(page).first().locator("video")).toBeVisible();
  expect(calls("llm", "/v1/chat/completions")).toHaveLength(1);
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
  const card = cards(page).first();
  await expect(card.locator("video")).toBeVisible();

  await card.getByRole("button", { name: "消す" }).click();
  const dialog = page.getByRole("dialog", { name: "動画を消す" });
  await dialog.getByRole("button", { name: "やめる" }).click();
  await expect(cards(page)).toHaveCount(1);
  await card.getByRole("button", { name: "消す" }).click();
  await dialog.getByRole("button", { name: "消す" }).click();
  await expect(cards(page)).toHaveCount(0);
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
  await page.keyboard.press("Tab");
  await expect(slot(page, "最初の絵").getByRole("button")).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("radio", { name: "5 秒" })).toBeFocused();
  await page.keyboard.press("ArrowLeft");
  await expect(page.getByRole("radio", { name: "3 秒" })).toBeChecked();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await expect(make(page)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(cards(page).first()).toContainText("3 秒");
});

test("a label is a tab: its videos are listed under it and new ones go into it", async ({
  page,
}) => {
  await page.goto("/");
  await expect(tab(page, "未分類")).toHaveAttribute("aria-selected", "true");
  await order(page, "猫が窓の外を見る");
  // every video has the label icon; with one label it says there is nowhere to move to yet
  await cards(page)
    .first()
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
  await expect(cards(page).first()).toContainText("猫が窓の外を見る");

  // the tab that was open is open again
  await tab(page, "解説").click();
  await expect(cards(page).first()).toContainText("犬が庭を走る");
  await page.reload();
  await expect(tab(page, "解説")).toHaveAttribute("aria-selected", "true");
  await expect(cards(page).first()).toContainText("犬が庭を走る");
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
  await expect(cards(page).first()).toContainText("猫が窓の外を見る");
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
  await slot(page, "最初の絵").getByRole("button").click();
  await page.getByRole("button", { name: "執務室" }).click();
  await expect(slot(page, "最初の絵").locator("img")).toBeVisible();

  // each side keeps what was written for it
  await tab(page, "未分類").click();
  await expect(words(page)).toHaveValue("");
  await expect(slot(page, "最初の絵").locator("img")).toHaveCount(0);
  await words(page).fill("猫が窓の外を見る");
  await tab(page, "別室 R18").click();
  await expect(words(page)).toHaveValue("犬が庭を走る");
  await expect(slot(page, "最初の絵").locator("img")).toBeVisible();
  await tab(page, "未分類").click();
  await expect(words(page)).toHaveValue("猫が窓の外を見る");

  // between two ordinary tabs the form goes along
  await addLabel(page, "解説");
  await expect(tab(page, "解説")).toHaveAttribute("aria-selected", "true");
  await expect(words(page)).toHaveValue("猫が窓の外を見る");
});

test("a video is put under another label from its card", async ({ page }) => {
  await page.goto("/");
  await addLabel(page, "解説");
  await addLabel(page, "別室", "R18");
  await tab(page, "未分類").click();
  await order(page, "猫が窓の外を見る");

  const label = cards(page)
    .first()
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
  await tab(page, "別室 R18").click();
  await expect(cards(page).first()).toContainText("猫が窓の外を見る");
  await expect(cards(page).first().locator("video")).toBeVisible();
  await expect
    .poll(() =>
      cards(page)
        .first()
        .locator("video")
        .evaluate((video: HTMLVideoElement) => video.readyState),
    )
    .toBeGreaterThanOrEqual(1);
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
    /^動画をつないで/,
    "名前を変える",
    "R18 にする",
    /^消す/,
  ]);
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
  await cards(page).first().getByRole("button", { name: "消す" }).click();
  await page
    .getByRole("dialog", { name: "動画を消す" })
    .getByRole("button", { name: "消す" })
    .click();
  await expect(cards(page)).toHaveCount(0);
  await tab(page, "講座").click({ button: "right" });
  await menu(page).getByRole("menuitem", { name: "消す" }).click();
  await expect(tab(page, "講座")).toHaveCount(0);
  await expect(tab(page, "未分類")).toHaveAttribute("aria-selected", "true");

  // the default label is renamed and written out, and nothing else
  await tab(page, "未分類").click({ button: "right" });
  await expect(menu(page).getByRole("menuitem")).toHaveText([
    /^動画をつないで/,
    "名前を変える",
  ]);
});

test("the menu of a tab joins the label's videos and writes them to the depot", async ({
  page,
}) => {
  await page.goto("/");
  await addLabel(page, "解説");
  // nothing to join yet: the item is there and says why it cannot be chosen
  await tab(page, "解説").click({ button: "right" });
  await expect(exportItem(page)).toHaveAttribute("aria-disabled", "true");
  await expect(exportItem(page)).toContainText("出来た動画がありません");
  await page.keyboard.press("Escape");
  await expect(exportRow(page)).toHaveCount(0);

  await order(page, "猫が窓の外を見る");
  // the video is there: so is the item, without waiting for the labels to be read again
  await tab(page, "解説").click({ button: "right" });
  await expect(exportItem(page)).not.toHaveAttribute("aria-disabled", {
    timeout: 1500,
  });
  await page.keyboard.press("Escape");
  await order(page, "猫がこちらを向く");
  // asked from another tab: the label's tab opens and shows its videos and how it goes
  await tab(page, "未分類").click();
  set("depot_hold");
  await tab(page, "解説").click({ button: "right" });
  await exportItem(page).click();
  await expect(tab(page, "解説")).toHaveAttribute("aria-selected", "true");
  await expect(cards(page)).toHaveCount(2, { timeout: 1000 });
  await expect(exportRow(page).getByRole("status")).toHaveText(
    "depot へ送っています",
  );
  await expect(exportRow(page).getByRole("button")).toHaveCount(0);
  await shot(page, "export-sending");
  // asked once more while it is under way: no second one begins
  await tab(page, "解説").click({ button: "right" });
  await exportItem(page).click();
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

  // with the keyboard alone
  set("depot_label_refused");
  await tab(page, "別室 R18").focus();
  await page.keyboard.press("Shift+F10");
  await expect(exportItem(page)).toBeFocused();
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

test("without a depot or without ffmpeg the menu says why nothing can be written", async ({
  page,
}) => {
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
    await tab(page, "未分類").click({ button: "right" });
    await expect(exportItem(page)).toHaveAttribute("aria-disabled", "true");
    await expect(exportItem(page)).toContainText(why);
    await exportItem(page).click({ force: true });
    await expect(menu(page)).toBeVisible();
    await page.keyboard.press("Escape");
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

for (const theme of ["dark", "light"] as const) {
  for (const width of [1280, 400, 320]) {
    test(`nothing spills sideways: ${theme}, ${width}px`, async ({
      page,
      request,
    }) => {
      for (const [name, r18] of [
        ["解説", false],
        ["長い名前のラベルを横に並べて確かめる", false],
        ["別室", true],
        ["下書き", false],
        ["保管", false],
      ] as const) {
        await request.post("/api/labels", { data: { name, r18 } });
      }
      await page.emulateMedia({ colorScheme: theme });
      await page.setViewportSize({ width, height: 800 });
      await page.goto("/");
      await expect(tab(page, "保管")).toBeVisible();
      expect(await overflow(page)).toBeLessThanOrEqual(0);
      await words(page).fill(
        "キーボードを打っていた彼女が、足先で床を軽く蹴って椅子ごと20cmほど下がり、もう一度蹴って椅子を回してこちらへ向き直り、控えめに微笑んで「お疲れ様です」と言う".repeat(
          2,
        ),
      );
      await slot(page, "最初の絵").getByRole("button").click();
      await page.getByRole("button", { name: "執務室" }).click();
      await slot(page, "設定画").getByRole("button").click();
      const refs = page.getByRole("dialog", { name: "設定画を選ぶ" });
      await refs.getByRole("button", { name: "執務室" }).click();
      await refs.getByRole("button", { name: "threejs/other.png" }).click();
      expect(await overflow(page)).toBeLessThanOrEqual(0);
      await shot(page, `picker-many-${theme}-${width}`);
      await refs.getByRole("button", { name: "2 枚を入れる" }).click();
      await make(page).click();
      await expect(cards(page).first().locator("video")).toBeVisible();
      await cards(page)
        .first()
        .getByRole("button", { name: "コマを切り出す" })
        .click();
      await expect(
        cards(page).first().getByRole("group", { name: "コマを切り出す" }),
      ).toBeVisible();
      set("comfy_error");
      await make(page).click();
      await expect(cards(page).first().getByRole("status")).toHaveText(
        "ComfyUI で動画を作れませんでした",
      );
      clear("comfy_error");
      for (const card of await cards(page).all()) {
        await card.getByText("詳しく").click();
      }
      expect(await overflow(page)).toBeLessThanOrEqual(0);
      await shot(page, `all-${theme}-${width}`);
      await slot(page, "最後の絵").getByRole("button").click();
      await expect(page.getByRole("dialog")).toBeVisible();
      expect(await overflow(page)).toBeLessThanOrEqual(0);
      await page.keyboard.press("Escape");

      // the tabs and what opens from them
      await cards(page)
        .first()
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
      await tab(page, "未分類").click({ button: "right" });
      await exportItem(page).click();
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
