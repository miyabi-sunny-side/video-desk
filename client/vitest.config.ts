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
    // each test file in a context of its own, inside a worker that stays: jsdom and the
    // runner are loaded once a worker, not once a file as in a process of its own (the
    // environment took about 15 seconds of the workers' time, and takes about 2.5)
    pool: "vmForks",
    // the libraries a test file loads (svelte, the testing library) in one bundle each, made
    // once and kept in node_modules/.vite: each file loads a few modules, not hundreds
    deps: { optimizer: { client: { enabled: true } } },
    // a small young generation: the page's tests leave much behind them, and a worker with
    // the default one held about a third more memory, in no less time. The heap of a worker
    // is capped at 380 MB, so that the contexts of the files it ran are collected rather than
    // left to pile up: uncapped, the workers held about 300 MB more at the peak
    execArgv: ["--max-semi-space-size=4", "--max-old-space-size=380"],
    // a test of the whole page takes one or two seconds, and five times that while bin/verify
    // builds and lints beside it on a busy machine: it is given time to finish rather than cut
    testTimeout: 15_000,
  },
});
