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

const FLAGS = ["hold", "llm_down", "comfy_error", "gpu_busy", "owner"];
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

/** Saves a picture for a person to look at when SHOTS names a directory. */
async function shot(page: Page, name: string) {
  if (process.env.SHOTS) {
    await page.screenshot({
      path: join(process.env.SHOTS, `${name}.png`),
      fullPage: true,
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
  const list = (await (await request.get("/api/jobs")).json()) as {
    jobs: { id: string; phase: string }[];
  };
  for (const job of list.jobs) {
    await request.post(`/api/jobs/${job.id}/cancel`);
  }
  await expect
    .poll(async () => {
      const now = (await (await request.get("/api/jobs")).json()) as {
        jobs: { id: string; phase: string }[];
      };
      return now.jobs.every((job) =>
        ["done", "failed", "cancelled"].includes(job.phase),
      );
    })
    .toBe(true);
  for (const job of list.jobs) {
    await request.delete(`/api/jobs/${job.id}`);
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
  await page.route("**/api/jobs", (route) => route.abort());
  await page.goto("/");
  await expect(page.getByText("読み込みに失敗しました")).toBeVisible();
  await page.unroute("**/api/jobs");
  await page.getByRole("button", { name: "再試行" }).click();
  await expect(words(page)).toBeVisible();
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

for (const theme of ["dark", "light"] as const) {
  for (const width of [1280, 400, 320]) {
    test(`nothing spills sideways: ${theme}, ${width}px`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: theme });
      await page.setViewportSize({ width, height: 800 });
      await page.goto("/");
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
    });
  }
}
