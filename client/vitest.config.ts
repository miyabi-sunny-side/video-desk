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
  },
});
