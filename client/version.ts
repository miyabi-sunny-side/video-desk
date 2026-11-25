import { readFileSync } from "node:fs";

/** The version of video-desk the page is built for: the one `Cargo.toml` names, which the server it is embedded in answers with. */
export function deskVersion(): string {
  const cargo = readFileSync(new URL("../Cargo.toml", import.meta.url), "utf8");
  const version = /^version = "([^"]+)"/m.exec(cargo)?.[1];
  if (version === undefined) {
    throw new Error("Cargo.toml names no version");
  }
  return version;
}
