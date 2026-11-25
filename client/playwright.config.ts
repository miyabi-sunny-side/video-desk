import { resolve } from "node:path";

import { defineConfig } from "@playwright/test";

// The real server, with stand-ins for ComfyUI, gpu-switch, the LLM and the depot
// (../tests/support/fakes.py). Run `npm run build` first: the binary embeds dist/.
const PORT = 5290;
export const ROOT = resolve(import.meta.dirname, "../target/e2e");
// A second desk, whose settings name a single video model.
const ONE_PORT = 5300;
export const ONE_URL = `http://127.0.0.1:${ONE_PORT}`;
const ONE_ROOT = resolve(import.meta.dirname, "../target/e2e-one");

export default defineConfig({
  testDir: "./e2e",
  workers: 1,
  use: { baseURL: `http://127.0.0.1:${PORT}`, browserName: "chromium" },
  webServer: [
    {
      command: `sh e2e/serve.sh ${ROOT} ${PORT}`,
      url: `http://127.0.0.1:${PORT}/healthz`,
      timeout: 300_000,
    },
    {
      command: `sh e2e/serve.sh ${ONE_ROOT} ${ONE_PORT} one`,
      url: `${ONE_URL}/healthz`,
      timeout: 300_000,
    },
  ],
});
