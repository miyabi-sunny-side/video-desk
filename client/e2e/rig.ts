// The desks the page tests run against, and the scenes the tests of desk.spec.ts start theirs
// from. Each worker has desks of its own (playwright.config.ts).
//
// A scene is the whole of ROOT (the desk's state, its output and the stand-ins' files) as a
// helper left it: it is made once in a run, by the first test that asks for it (or by one
// test in each worker that asks for it before it is kept), and every test that asks for it
// again starts a desk on a copy of it. Such a test does not go through the emptying of
// beforeEach: the copy is the state it begins in.
import { type ChildProcess, spawn } from "node:child_process";
import { cpSync, existsSync, readFileSync, renameSync, rmSync } from "node:fs";
import { connect } from "node:net";
import { join, resolve } from "node:path";

import { expect, test, type Page } from "@playwright/test";

import { BIN, PORT, ROOT, TEMPO, runOf } from "../playwright.config";

/**
 * Where the scenes are kept, for every worker of the run: removed at its beginning. A scene
 * holds neither a port nor a path of the worker that made it (serve.sh writes desk.yaml anew),
 * so any worker starts its desk on a copy.
 */
export const SCENES = join(runOf(0), "scenes");
const SERVE = resolve(import.meta.dirname, "serve.sh");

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

/** Whether any of the ports of the stand-ins of the desk on `port` still answers. */
async function held(port: number): Promise<boolean> {
  const ports = [1, 2, 3, 4].map((n) => taken(port + n));
  return (await Promise.all(ports)).some(Boolean);
}

/**
 * Waits until the desk on `port` answers while `child`, the process that serves it, still
 * runs: a process that ends is told with what it `said`.
 */
export async function answering(
  child: ChildProcess,
  port: number,
  said = () => "",
) {
  await expect
    .poll(
      async () => {
        if (child.exitCode !== null || child.signalCode !== null) {
          throw new Error(
            `the desk on port ${port} ended (${child.exitCode ?? child.signalCode}): ${said().trim()}`,
          );
        }
        try {
          return (await fetch(`http://127.0.0.1:${port}/healthz`)).ok;
        } catch {
          return false;
        }
      },
      { intervals: [10], timeout: 30_000 },
    )
    .toBe(true);
}

/**
 * Starts a desk on `port` with its stand-ins (serve.sh), in `root`: empty, or a copy of
 * `scene`. serve.sh starts the desk once its own stand-ins said "ready", on ports nothing held
 * before, and ends instead, naming the port, when one is taken.
 */
export async function serve(
  root: string,
  port: number,
  { one = false, scene }: { one?: boolean; scene?: string } = {},
): Promise<ChildProcess> {
  const started = spawn(
    "sh",
    [SERVE, root, String(port), ...(one ? ["one"] : [])],
    {
      env: {
        ...process.env,
        DESK_BIN: BIN,
        DESK_TEMPO: String(TEMPO),
        ...(scene === undefined ? {} : { SCENE: scene }),
      },
      stdio: ["ignore", "ignore", "pipe"],
    },
  );
  let said = "";
  started.stderr!.on("data", (chunk: Buffer) => {
    said += chunk.toString();
    process.stderr.write(chunk);
  });
  try {
    await answering(started, port, () => said);
  } catch (error) {
    started.kill("SIGKILL");
    throw error;
  }
  return started;
}

/**
 * Ends a desk that serve.sh started (by `signal`, and waits until it is gone) and the
 * stand-ins it was started with, and waits until their ports are free.
 */
export async function halt(
  child: ChildProcess | null,
  root: string,
  port: number,
  signal: NodeJS.Signals = "SIGTERM",
) {
  if (child && child.exitCode === null && child.signalCode === null) {
    const gone = new Promise((done) => child.once("exit", done));
    child.kill(signal);
    await gone;
  }
  const file = join(root, "fakes.pid");
  if (existsSync(file)) {
    const fakes = Number(readFileSync(file, "utf8"));
    if (fakes > 0 && alive(fakes)) {
      process.kill(fakes, "SIGTERM");
      // its threads let go of the ports a moment after it is a zombie
      await expect
        .poll(async () => alive(fakes) || (await held(port)), {
          intervals: [10],
        })
        .toBe(false);
    }
  }
}

/** Ends the desk of this worker and its stand-ins. */
export async function stop() {
  const ending = desk;
  desk = null;
  await halt(ending, ROOT, PORT);
}

/** Starts the desk of this worker anew: empty, or on a copy of the scene `name`. */
export async function reopen(name: string | null) {
  await stop();
  desk = await serve(ROOT, PORT, {
    scene: name === null ? undefined : join(SCENES, name),
  });
}

/**
 * Ends the desk and keeps ROOT as the scene `name`. Two workers may make the same scene at
 * once, each in its own ROOT: the one that keeps it first is kept, whole, and the other's is
 * left.
 */
export async function keep(name: string) {
  await stop();
  const mine = join(SCENES, `${name}~${PORT}`);
  // what a worker that ended in the middle of this left
  rmSync(mine, { recursive: true, force: true });
  cpSync(ROOT, mine, { recursive: true });
  try {
    renameSync(mine, join(SCENES, name));
  } catch (error) {
    if (
      !["ENOTEMPTY", "EEXIST"].includes(
        (error as NodeJS.ErrnoException).code ?? "",
      )
    ) {
      throw error;
    }
    rmSync(mine, { recursive: true, force: true });
  }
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
