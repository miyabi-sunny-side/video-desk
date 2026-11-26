import { join, resolve } from "node:path";

import { defineConfig } from "@playwright/test";

// The real server, with stand-ins for ComfyUI, gpu-switch, the LLM and the depot
// (../tests/support/fakes.py). Run `npm run build` first: the binary embeds dist/.
//
// The tests run side by side in E2E_WORKERS browsers (1 when it is unset). Each worker starts
// desks and stand-ins of its own, on ports that follow from E2E_PORT (5290 when it is unset):
// worker n begins at E2E_PORT + 20 n. The desk the most tests use listens there, the desk that
// is ended and started again on it + 5, the desk of a single model on it + 10, and the
// stand-ins of each desk on the four ports after the desk's. What a worker writes lies under
// target/e2e-<its first port>/. Two runs whose ports are 20 times their workers apart do not
// meet.
const BASE = Number(process.env.E2E_PORT ?? 5290);
export const WORKERS = Number(process.env.E2E_WORKERS ?? 1);
/** Where worker `index` (from 0) writes. */
export const runOf = (index: number) =>
  resolve(import.meta.dirname, `../target/e2e-${BASE + 20 * index}`);
/** The desks of worker `index`: the directory and the port of each. */
export const desksOf = (index: number) => {
  const run = runOf(index);
  const port = BASE + 20 * index;
  return {
    desk: { root: join(run, "desk"), port },
    restart: { root: join(run, "restart"), port: port + 5 },
    // its settings name a single video model
    one: { root: join(run, "one"), port: port + 10 },
  };
};
// Playwright tells each worker its index; the runner, which has none, counts as worker 0.
const INDEX = Number(process.env.TEST_PARALLEL_INDEX ?? 0);
const OWN = desksOf(INDEX);
export const RUN = runOf(INDEX);
export const { root: ROOT, port: PORT } = OWN.desk;
export const { root: RESTART_ROOT, port: RESTART_PORT } = OWN.restart;
export const { root: ONE_ROOT, port: ONE_PORT } = OWN.one;
/** The binary every desk runs: the global setup builds it. */
export const BIN = resolve(import.meta.dirname, "../target/debug/video-desk");
// How many times as often the desks, the stand-ins and the page look again at what they
// wait for (e2e/fixtures.ts), so that a test waits less for what it is shown.
export const TEMPO = 10;

export default defineConfig({
  testDir: "./e2e",
  workers: WORKERS,
  fullyParallel: true,
  globalSetup: "./e2e/setup.ts",
  use: { browserName: "chromium" },
});
