// Run once before the tests: builds the binary every desk runs, as `cargo run` would; ends
// what an interrupted run left on the desks of this one, and makes sure nothing else holds
// their ports (serve.sh names a port that is taken); and forgets the scenes of an earlier
// run, which another binary made.
import { execFileSync } from "node:child_process";
import { resolve } from "node:path";

import { WORKERS, desksOf } from "../playwright.config";
import { forget } from "./rig";

export default function setup() {
  execFileSync(
    "cargo",
    [
      "build",
      "-q",
      "--manifest-path",
      resolve(import.meta.dirname, "../../Cargo.toml"),
    ],
    { stdio: "inherit" },
  );
  for (let index = 0; index < WORKERS; index += 1) {
    for (const { root, port } of Object.values(desksOf(index))) {
      execFileSync(
        "sh",
        [resolve(import.meta.dirname, "serve.sh"), root, String(port)],
        { env: { ...process.env, CLEAR: "1" }, stdio: "inherit" },
      );
    }
  }
  forget();
}
