import { type ChildProcess, spawn } from "node:child_process";
import { readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

import { expect, test } from "@playwright/test";

// A desk of its own, whose server is ended with SIGKILL and started again while the page
// stays open: the binary the other desks run (`cargo run` built it), on the same state.
const PORT = 5310;
const URL = `http://127.0.0.1:${PORT}`;
const ROOT = resolve(import.meta.dirname, "../../target/e2e-restart");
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
    env: { ...process.env, DESK_BIN: BIN },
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
      env: { ...process.env, PORT: String(PORT), LOG_LEVEL: "warn" },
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
  const queued = readFileSync(join(ROOT, "calls"), "utf8")
    .split("\n")
    .filter((line) => line.includes('"path": "/prompt"'));
  expect(queued).toHaveLength(1);
});
