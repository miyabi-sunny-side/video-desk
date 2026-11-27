// What every test of the client runs in. A test of the page, or of what it is made of, runs in
// jsdom, with what jsdom.ts gives it; a test of pure functions alone runs in node
// (`// @vitest-environment node` at its head), and pays for no document.
if (typeof document !== "undefined") {
  await import("./jsdom");
}

// a module, which may wait at its top
export {};
