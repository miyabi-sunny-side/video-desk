// What a test in jsdom runs in (setup.ts): the few Web APIs the page calls that jsdom lacks,
// made anew for each test. They do as little as the page needs: what a test looks at, it sets
// itself (page.ts). Nothing heavy is loaded here: a test of a component pays for none of the
// page (its styles and the testing library come with page.ts).
import { afterEach, beforeEach, vi } from "vitest";

import { installTopLayer } from "./stack";

/** A PNG of 32x18: what a canvas gives as its picture. */
const PIXELS = Uint8Array.from(
  atob(
    "iVBORw0KGgoAAAANSUhEUgAAACAAAAASCAIAAAC1qksFAAAAIUlEQVR4nGPUqDjBQEvARFPTRy0YtWDUglELRi0YtQAKABYMAYyh/y6gAAAAAElFTkSuQmCC",
  ),
  (letter) => letter.charCodeAt(0),
);

/** Whether `selectors` is a list of them: a comma outside parentheses, brackets and quotes. */
function isList(selectors: string): boolean {
  let [depth, quote] = [0, ""];
  for (const one of selectors) {
    if (quote !== "") {
      quote = one === quote ? "" : quote;
    } else if (one === '"' || one === "'") {
      quote = one;
    } else if (one === "(" || one === "[") {
      depth += 1;
    } else if (one === ")" || one === "]") {
      depth -= 1;
    } else if (one === "," && depth === 0) {
      return true;
    }
  }
  return false;
}

// jsdom answers querySelectorAll of a list of selectors on an element (`button:enabled,
// textarea:enabled`) selector by selector, where a browser answers in the order of the
// document, as the page (the round of Tab in a window) and the testing library count on: as
// one selector (`:is(…)`) jsdom answers in that order.
for (const kind of [Element, Document]) {
  const all = kind.prototype.querySelectorAll;
  kind.prototype.querySelectorAll = function (
    this: Element | Document,
    selectors: string,
  ) {
    return all.call(this, isList(selectors) ? `:is(${selectors})` : selectors);
  } as typeof all;
}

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
  // a press keeps to what it began on (pointer capture), which jsdom has not: the events a test
  // fires go there all the same
  Element.prototype.setPointerCapture = () => {};
  Element.prototype.releasePointerCapture = () => {};
  Element.prototype.hasPointerCapture = () => false;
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
  // jsdom has no editing commands: as a browser that cannot type into a field for the page,
  // it says so, and the page changes the value itself
  document.execCommand = () => false;
  // a frame is drawn on a canvas, which gives it as a small PNG; the stage of the player
  // blacks out what a picture of another shape leaves of it
  HTMLCanvasElement.prototype.getContext = (() => ({
    drawImage() {},
    fillRect() {},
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
  window.history.replaceState(null, "", "/");
  // a page that was hidden by a test is in sight again
  delete (document as { hidden?: boolean }).hidden;
});
