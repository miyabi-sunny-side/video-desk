import { join, resolve } from "node:path";

import { defineConfig } from "@playwright/test";

// The real server, with stand-ins for ComfyUI, gpu-switch, the LLM and the depot
// (../tests/support/fakes.py). Run `npm run build` first: the binary embeds dist/.
//
// Every port of a run follows from one, E2E_PORT (5290 when it is unset): the desk the most
// tests use listens on it, the desk of a single model on it + 10, the desk that is ended and
// started again on it + 20, and the stand-ins of each desk on the four ports after the desk's.
// What a run writes lies under target/e2e-<that port>/. Two runs whose ports are 100 apart do
// not meet.
const BASE = Number(process.env.E2E_PORT ?? 5290);
export const RUN = resolve(import.meta.dirname, `../target/e2e-${BASE}`);
export const PORT = BASE;
export const ROOT = join(RUN, "desk");
// A second desk, whose settings name a single video model.
const ONE_PORT = BASE + 10;
export const ONE_URL = `http://127.0.0.1:${ONE_PORT}`;
const ONE_ROOT = join(RUN, "one");
export const RESTART_PORT = BASE + 20;
export const RESTART_ROOT = join(RUN, "restart");
// How many times as often the desks, the stand-ins and the page look again at what they
// wait for (e2e/fixtures.ts), so that a test waits less for what it is shown.
export const TEMPO = 10;

export default defineConfig({
  testDir: "./e2e",
  workers: 1,
  globalSetup: "./e2e/forget-scenes.ts",
  use: { baseURL: `http://127.0.0.1:${PORT}`, browserName: "chromium" },
  // The desk the most tests use is started by the tests (e2e/rig.ts), on a copy of a scene
  // or empty. This one is started first: `cargo run` builds the binary they all run.
  webServer: [
    {
      command: `sh e2e/serve.sh ${ONE_ROOT} ${ONE_PORT} one`,
      env: { DESK_TEMPO: String(TEMPO) },
      url: `${ONE_URL}/healthz`,
      timeout: 300_000,
    },
  ],
});
