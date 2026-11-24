import { resolve } from "node:path";

import { defineConfig } from "@playwright/test";

// The real server, with stand-ins for ComfyUI, gpu-switch, the LLM and the depot
// (../tests/support/fakes.py). Run `npm run build` first: the binary embeds dist/.
const PORT = 5290;
export const ROOT = resolve(import.meta.dirname, "../target/e2e");

export default defineConfig({
  testDir: "./e2e",
  workers: 1,
  use: { baseURL: `http://127.0.0.1:${PORT}`, browserName: "chromium" },
  webServer: {
    command: `sh e2e/serve.sh ${ROOT} ${PORT}`,
    url: `http://127.0.0.1:${PORT}/healthz`,
    timeout: 300_000,
  },
});
