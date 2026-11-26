// What every test of the client runs in: jsdom, with the few Web APIs the page calls that
// jsdom lacks, made anew for each test. They do as little as the page needs: what a test looks
// at, it sets itself (page.ts). Nothing heavy is loaded here: a test of a pure function pays
// for none of it (the styles of the page and the testing library come with page.ts).
import { afterEach, beforeEach, vi } from "vitest";

import { installTopLayer } from "./stack";

/** A PNG of 32x18: what a canvas gives as its picture. */
const PIXELS = Uint8Array.from(
  atob(
    "iVBORw0KGgoAAAANSUhEUgAAACAAAAASCAIAAAC1qksFAAAAIUlEQVR4nGPUqDjBQEvARFPTRy0YtWDUglELRi0YtQAKABYMAYyh/y6gAAAAAElFTkSuQmCC",
  ),
  (letter) => letter.charCodeAt(0),
);

/** Sets `name` of `element` to `value`, where jsdom keeps it unchangeable. */
function own(element: Element, name: string, value: unknown) {
  Object.defineProperty(element, name, {
    value,
    configurable: true,
    writable: true,
  });
}

beforeEach(() => {
  installTopLayer();
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  Element.prototype.scrollIntoView = () => {};
  Element.prototype.scrollBy = () => {};
  window.scrollBy = () => {};
  window.scrollTo = () => {};
  let urls = 0;
  // every file is given a URL of its own, as a browser does
  URL.createObjectURL = () => `blob:desk/${(urls += 1)}`;
  URL.revokeObjectURL = () => {};
  // a video plays and stops at once; what it holds (its length, where it is) a test sets
  HTMLMediaElement.prototype.play = function (this: HTMLMediaElement) {
    own(this, "paused", false);
    this.dispatchEvent(new Event("play"));
    return Promise.resolve();
  };
  HTMLMediaElement.prototype.pause = function (this: HTMLMediaElement) {
    own(this, "paused", true);
    this.dispatchEvent(new Event("pause"));
  };
  HTMLMediaElement.prototype.load = () => {};
  // a frame is drawn on a canvas, which gives it as a small PNG
  HTMLCanvasElement.prototype.getContext = (() => ({
    drawImage() {},
  })) as unknown as HTMLCanvasElement["getContext"];
  HTMLCanvasElement.prototype.toBlob = function (made: BlobCallback) {
    made(new Blob([PIXELS], { type: "image/png" }));
  };
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  localStorage.clear();
  sessionStorage.clear();
  // a page that was hidden by a test is in sight again
  delete (document as { hidden?: boolean }).hidden;
});
