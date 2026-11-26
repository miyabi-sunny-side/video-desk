// The desk the page tests of desk.spec.ts run against, and the scenes they start it from.
//
// A scene is the whole of ROOT (the desk's state, its output and the stand-ins' files) as a
// helper left it: it is made once in a run, by the first test that asks for it, and every
// test that asks for it again starts a desk on a copy of it. Such a test does not go through
// the emptying of beforeEach: the copy is the state it begins in.
import { type ChildProcess, spawn } from "node:child_process";
import { cpSync, existsSync, readFileSync, rmSync } from "node:fs";
import { connect } from "node:net";
import { join, resolve } from "node:path";

import { expect, test, type Page } from "@playwright/test";

import { PORT, ROOT, RUN, TEMPO } from "../playwright.config";

/** Where the scenes are kept: removed at the beginning of a run. */
export const SCENES = join(RUN, "scenes");
/** The binary the desk of a single model runs: `cargo run` built it before the tests began. */
const BIN = resolve(import.meta.dirname, "../../target/debug/video-desk");
const SERVE = resolve(import.meta.dirname, "serve.sh");
const URL = `http://127.0.0.1:${PORT}`;

let desk: ChildProcess | null = null;

/** Whether something answers on `port` of this machine. */
function taken(port: number): Promise<boolean> {
  return new Promise((done) => {
    const socket = connect(port, "127.0.0.1");
    socket.once("connect", () => {
      socket.destroy();
      done(true);
    });
    socket.once("error", () => done(false));
  });
}

/** Whether process `pid` runs: one that ended and is not yet reaped does not. */
function alive(pid: number): boolean {
  try {
    return !/^\d+ \(.*\) Z/.test(readFileSync(`/proc/${pid}/stat`, "utf8"));
  } catch {
    return false;
  }
}

/** Whether any of the stand-ins' ports still answers. */
async function held(): Promise<boolean> {
  const ports = [1, 2, 3, 4].map((n) => taken(PORT + n));
  return (await Promise.all(ports)).some(Boolean);
}

/** Ends the desk (SIGTERM, and waits until it is gone) and the stand-ins it was started with. */
export async function stop() {
  const ending = desk;
  desk = null;
  if (ending && ending.exitCode === null && ending.signalCode === null) {
    const gone = new Promise((done) => ending.once("exit", done));
    ending.kill("SIGTERM");
    await gone;
  }
  const file = join(ROOT, "fakes.pid");
  if (existsSync(file)) {
    const fakes = Number(readFileSync(file, "utf8"));
    if (fakes > 0 && alive(fakes)) {
      process.kill(fakes, "SIGTERM");
      // its threads let go of the ports a moment after it is a zombie
      await expect
        .poll(async () => alive(fakes) || (await held()), { intervals: [10] })
        .toBe(false);
    }
  }
}

/**
 * Starts the desk anew: empty, or on a copy of the scene `name`. The stand-ins are its own
 * when they say "ready" (one whose port is taken ends instead), and the desk is when its
 * /healthz answers while the process this started still runs on ports nothing held before.
 */
export async function reopen(name: string | null) {
  await stop();
  for (let port = PORT; port <= PORT + 4; port += 1) {
    expect(await taken(port), `port ${port} is free`).toBe(false);
  }
  const started = spawn("sh", [SERVE, ROOT, String(PORT)], {
    env: {
      ...process.env,
      DESK_BIN: BIN,
      DESK_TEMPO: String(TEMPO),
      ...(name === null ? {} : { SCENE: join(SCENES, name) }),
    },
    stdio: ["ignore", "pipe", "inherit"],
  });
  desk = started;
  let said = "";
  started.stdout!.on("data", (chunk: Buffer) => {
    said += chunk.toString();
  });
  await expect
    .poll(
      async () => {
        if (started.exitCode !== null || started.signalCode !== null) {
          throw new Error(
            `the desk ended: ${started.exitCode ?? started.signalCode}`,
          );
        }
        if (!said.includes("ready")) {
          return false;
        }
        try {
          return (await fetch(`${URL}/healthz`)).ok;
        } catch {
          return false;
        }
      },
      { intervals: [10], timeout: 30_000 },
    )
    .toBe(true);
}

/** Ends the desk and keeps ROOT as the scene `name`. */
export async function keep(name: string) {
  await stop();
  cpSync(ROOT, join(SCENES, name), { recursive: true });
}

/** Whether the scene `name` was made in this run. */
export const kept = (name: string) => existsSync(join(SCENES, name));

/** Forgets every scene: none is made by another binary than the one under test. */
export function forget() {
  rmSync(SCENES, { recursive: true, force: true });
}

/**
 * Starts the desk on a copy of the scene `name`, which `build` makes on an empty desk (after
 * `fresh` laid out the stand-ins' files) the first time it is asked for. The page is left on
 * a blank page: the test opens the desk's page itself.
 */
export async function onScene(
  page: Page,
  name: string,
  build: (page: Page) => Promise<void>,
  fresh: () => void,
) {
  if (!kept(name)) {
    await test.step(`prep:build ${name}`, async () => {
      await reopen(null);
      fresh();
      await page.setViewportSize({ width: 1280, height: 800 });
      await page.goto("/");
      await build(page);
      // a page that holds a video keeps its connection open, and the desk waits for it
      await page.goto("about:blank");
      await keep(name);
    });
  }
  await test.step(`prep:reopen ${name}`, () => reopen(name));
}

/**
 * Starts the desk again on a copy of the scene `name`, which the test asked for before: for
 * a step of a test after another step changed what the desk keeps. The page is left on a
 * blank page first (the desk would wait for the videos it holds open).
 */
export async function rewind(page: Page, name: string) {
  await test.step(`prep:reopen ${name}`, async () => {
    await page.goto("about:blank");
    await reopen(name);
  });
}
