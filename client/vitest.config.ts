import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";

import { deskVersion } from "./version";

export default defineConfig({
  plugins: [svelte()],
  define: { __DESK_VERSION__: JSON.stringify(deskVersion()) },
  resolve: {
    conditions: ["browser"],
  },
  test: {
    environment: "jsdom",
    include: ["src/**/*.test.ts"],
    // the page's styles are in the document: getComputedStyle tells what they set
    css: true,
    setupFiles: ["src/testing/setup.ts"],
    maxWorkers: 4,
    // the libraries a test file loads (svelte, the testing library) in one bundle each, made
    // once and kept in node_modules/.vite: each file loads a few modules, not hundreds
    deps: { optimizer: { client: { enabled: true } } },
    // a small young generation: the page's tests leave much behind them, and a worker with
    // the default one held about a third more memory, in no less time
    execArgv: ["--max-semi-space-size=4"],
    // a test of the whole page takes one or two seconds, and five times that while bin/verify
    // builds and lints beside it on a busy machine: it is given time to finish rather than cut
    testTimeout: 15_000,
  },
});
