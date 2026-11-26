import { type ChildProcess, spawn } from "node:child_process";
import { readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

import type { Page } from "@playwright/test";

import {
  RESTART_PORT as PORT,
  RESTART_ROOT as ROOT,
  TEMPO,
} from "../playwright.config";
import { expect, test } from "./fixtures";

// A desk of its own, whose server is ended with SIGKILL and started again while the page
// stays open: the binary the other desks run (`cargo run` built it), on the same state.
const URL = `http://127.0.0.1:${PORT}`;
const BIN = resolve(import.meta.dirname, "../../target/debug/video-desk");

test.use({ baseURL: URL });

let server: ChildProcess | null = null;

async function healthy() {
  await expect
    .poll(
      async () => {
        try {
          return (await fetch(`${URL}/healthz`)).ok;
        } catch {
          return false;
        }
      },
      { timeout: 60_000 },
    )
    .toBe(true);
}

/** Starts the stand-ins and the desk, as the other desks are started. */
async function setUp() {
  server = spawn("sh", ["e2e/serve.sh", ROOT, String(PORT), "one"], {
    env: { ...process.env, DESK_BIN: BIN, DESK_TEMPO: String(TEMPO) },
    stdio: "ignore",
  });
  await healthy();
}

/** Starts the desk again, on the settings and the state it had. */
async function startAgain() {
  server = spawn(
    BIN,
    [join(ROOT, "desk.yaml"), "--state", join(ROOT, "state")],
    {
      env: {
        ...process.env,
        PORT: String(PORT),
        LOG_LEVEL: "warn",
        DESK_TEMPO: String(TEMPO),
      },
      stdio: "ignore",
    },
  );
  await healthy();
}

/** Ends the desk at once, as `kill -9` does. */
async function kill() {
  const ending = server;
  server = null;
  if (ending && ending.exitCode === null) {
    const gone = new Promise((done) => ending.once("exit", done));
    ending.kill("SIGKILL");
    await gone;
  }
}

test.beforeAll(async () => {
  await setUp();
});

test.afterAll(async () => {
  await kill();
  const fakes = Number(readFileSync(join(ROOT, "fakes.pid"), "utf8"));
  try {
    process.kill(fakes, "SIGKILL");
  } catch {
    // gone already
  }
});

test("a job under way goes on when the server is started again, and the page follows it", async ({
  page,
}) => {
  writeFileSync(join(ROOT, "hold"), "");
  await page.goto("/");
  await page
    .getByRole("textbox", { name: "どんな動画にするか" })
    .fill("猫が窓の外を見る");
  await page.getByRole("button", { name: "作る", exact: true }).click();
  const card = page
    .getByRole("list", { name: "作った動画" })
    .getByRole("listitem")
    .last();
  await expect(card).toHaveAttribute("data-phase", "generating");
  // a page that is loaded again forgets this
  await page.evaluate(() => {
    (window as unknown as { kept: boolean }).kept = true;
  });
  // every phase the card shows from here on
  const phases = new Set<string>();
  const watch = setInterval(() => {
    void card
      .getAttribute("data-phase", { timeout: 1000 })
      .then((phase) => phases.add(phase ?? ""))
      .catch(() => undefined);
  }, 100);

  await kill();
  await expect(page.getByText("最新の状態を読み込めていません")).toBeVisible();
  await startAgain();
  await expect(page.getByText("最新の状態を読み込めていません")).toBeHidden();
  await expect(card).toHaveAttribute("data-phase", "generating");

  rmSync(join(ROOT, "hold"), { force: true });
  await expect(card).toHaveAttribute("data-phase", "done");
  await expect(card.locator("video")).toHaveCount(1);
  clearInterval(watch);
  expect([...phases]).not.toContain("failed");
  expect(
    await page.evaluate(() => (window as unknown as { kept?: boolean }).kept),
  ).toBe(true);
  // the same version answers again: nothing is offered
  await expect(page.getByText("新しい版になりました")).toBeHidden();
  const queued = readFileSync(join(ROOT, "calls"), "utf8")
    .split("\n")
    .filter((line) => line.includes('"path": "/prompt"'));
  expect(queued).toHaveLength(1);
});

/** Has every answer of the desk to the page name version `version`, as another version of it would. */
async function claim(page: Page, version: string) {
  await page.route("**/api/**", async (route) => {
    try {
      const response = await route.fetch();
      await route.fulfill({
        response,
        headers: { ...response.headers(), "x-desk-version": version },
      });
    } catch {
      // the desk is down
      await route.abort();
    }
  });
}

/** Counts the times the page is read, from now on. */
function readings(page: Page): { count: number } {
  const read = { count: 0 };
  page.on("framenavigated", (frame) => {
    if (frame === page.mainFrame()) {
      read.count += 1;
    }
  });
  return read;
}

const mark = (page: Page) =>
  page.evaluate(() => {
    (window as unknown as { kept: boolean }).kept = true;
  });
const marked = (page: Page) =>
  page.evaluate(() => (window as unknown as { kept?: boolean }).kept === true);

test("an open page with nothing in its form reads itself anew, once, when another version starts", async ({
  page,
}) => {
  await page.goto("/");
  await expect(
    page.getByRole("textbox", { name: "どんな動画にするか" }),
  ).toBeVisible();
  await mark(page);
  const read = readings(page);
  await kill();
  await claim(page, "99.0.0");
  await startAgain();
  await expect.poll(() => read.count, { timeout: 20_000 }).toBe(1);
  await expect.poll(() => marked(page)).toBe(false);
  // the version it was read for is still another than the page's: it is offered, not read
  // again (a page that read itself again would do so as soon as it was read, and offer nothing)
  await expect(page.getByText("新しい版になりました")).toBeVisible({
    timeout: 15_000,
  });
  expect(read.count).toBe(1);
});

test("an open page that holds words and a picture offers to read itself anew and keeps them", async ({
  page,
}) => {
  await page.goto("/");
  const words = page.getByRole("textbox", { name: "どんな動画にするか" });
  await words.fill("書きかけの指示");
  const first = page.getByRole("group", { name: "開始画" });
  await first.getByRole("button").click();
  const picker = page.getByRole("dialog", { name: "開始画を選ぶ" });
  const chooser = page.waitForEvent("filechooser");
  await picker.getByRole("button", { name: "ファイルから" }).click();
  await (
    await chooser
  ).setFiles({
    name: "cat.png",
    mimeType: "image/png",
    buffer: Buffer.from(
      "iVBORw0KGgoAAAANSUhEUgAAACAAAAASCAIAAAC1qksFAAAAIUlEQVR4nGPUqDjBQEvARFPTRy0YtWDUglELRi0YtQAKABYMAYyh/y6gAAAAAElFTkSuQmCC",
      "base64",
    ),
  });
  await expect(picker).toHaveCount(0);
  const picked = first.getByRole("button", { name: "開始画を替える" });
  await expect(picked).toBeVisible();
  await mark(page);
  const read = readings(page);
  await claim(page, "99.0.0");
  const offer = page.getByRole("button", { name: "読み込み直す" });
  await expect(offer).toBeVisible({ timeout: 15_000 });
  await expect(page.getByText("新しい版になりました")).toBeVisible();
  expect(read.count).toBe(0);
  expect(await marked(page)).toBe(true);
  await expect(words).toHaveValue("書きかけの指示");
  await expect(picked).toBeVisible();

  await offer.click();
  await expect.poll(() => read.count).toBe(1);
  await expect.poll(() => marked(page)).toBe(false);
});
