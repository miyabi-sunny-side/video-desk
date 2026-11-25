import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";

import { deskVersion } from "./version";

export default defineConfig({
  plugins: [svelte()],
  define: { __DESK_VERSION__: JSON.stringify(deskVersion()) },
  server: {
    port: 5173,
    proxy: {
      "/api": "http://127.0.0.1:5018",
    },
  },
});
