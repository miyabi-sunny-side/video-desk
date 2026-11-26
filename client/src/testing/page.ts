// The page in jsdom: opened on the stand-in for the desk (desk.ts), found by roles and names as
// a person finds what is on it, and worked with events fired at it. The helpers are named as
// those of client/e2e/desk.spec.ts are. A test file of the page ends each test with `cleanup`.
import {
  cleanup,
  configure,
  fireEvent,
  getConfig,
  render,
  screen,
  within,
} from "@testing-library/svelte";
import { vi } from "vitest";

import App from "../App.svelte";
// the colours and the shared classes, as main.ts loads them for the page
import "../global.sass";
import { browser } from "../lib/browser";
import { forget } from "../lib/shelf.svelte";
import type { Desk } from "./desk";

// waitFor (and findBy…) looks again on each change of the document, and on a timer it starts
// with setInterval: a page test fakes that with the page's clock (vi.useFakeTimers), and the
// timer stands still. A change made to the document now and then, on the real clock, stands
// in for it: what changes without a mark in the document (the focus, a value, `checked`) is
// seen as well.
const { asyncWrapper } = getConfig();
configure({
  asyncWrapper: (run) =>
    asyncWrapper(async () => {
      let waiting = true;
      const beat = () => {
        if (waiting) {
          document.documentElement.toggleAttribute("data-waiting");
          setTimeout(beat, 10);
        }
      };
      setTimeout(beat, 10);
      try {
        return await run();
      } finally {
        waiting = false;
        document.documentElement.removeAttribute("data-waiting");
      }
    }),
});

/** How often the page reads the list while something is under way (Home.svelte). */
export const POLL_MS = 1500;

/** Opens the page on `desk`, as a browser does that has read nothing of it yet. */
export function open(desk: Desk) {
  forget();
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
}

/** Lets the time of one reading of the list go by: the page reads it again. */
export const poll = () => vi.advanceTimersByTimeAsync(POLL_MS);

/**
 * Counts the times the page reads itself anew from now on. Each is done as the browser does
 * it, a moment later: the page is opened again on `desk`, with what the browser keeps for it
 * (sessionStorage, localStorage); all else is gone.
 */
export function readings(desk: Desk): { count: number } {
  const read = { count: 0 };
  vi.spyOn(browser, "reload").mockImplementation(() => {
    read.count += 1;
    setTimeout(() => {
      cleanup();
      open(desk);
    });
  });
  return read;
}

/** Has the page go out of sight (`hidden`) or come back into it, as the browser tells it. */
export function hide(hidden: boolean) {
  Object.defineProperty(document, "hidden", {
    value: hidden,
    configurable: true,
  });
  document.dispatchEvent(new Event("visibilitychange"));
}

export const words = () =>
  screen.getByRole("textbox", { name: "どんな動画にするか" });
export const make = () => screen.getByRole("button", { name: "作る" });
/** Writes `text` in `box`, as typing it does. */
export const fill = (box: HTMLElement, text: string) =>
  fireEvent.input(box, { target: { value: text } });

/** The cards of the list, in their order: none while it is not there. */
export function cards(): HTMLElement[] {
  const list = screen.queryByRole("list", { name: "作った動画" });
  return list ? within(list).queryAllByRole("listitem") : [];
}
/** What the cards say, in their order: the words each was ordered with. */
export const listed = () =>
  cards().map((card) => card.querySelector(".words")?.textContent ?? "");
/** The row of a card: pressed, it opens the card or folds it. */
export const opener = (card: HTMLElement) =>
  card.querySelector<HTMLElement>(":scope > .toggle")!;
/** Opens a card with its row, unless it is open: every card begins folded. */
export async function unfold(card: HTMLElement) {
  if (opener(card).getAttribute("aria-expanded") !== "true") {
    await fireEvent.click(opener(card));
  }
  if (opener(card).getAttribute("aria-expanded") !== "true") {
    throw new Error("the card did not open");
  }
}
/** The grip of the `n`th card (from 0): what its job is taken by to be put at another place. */
export const grip = (n: number) =>
  within(cards()[n]).getByRole("button", { name: /順番を入れ替える$/ });
/** The pill of take `n` of an open card: what turns the card to it. */
export const takePill = (card: HTMLElement, n: number) =>
  within(card).getByRole("radio", { name: new RegExp(`^候補 ${n}・`) });

export const slot = (name: string) => screen.getByRole("group", { name });
/** A tab by its whole name: an R18 label's ends in "R18". */
export const tab = (name: string) => screen.getByRole("tab", { name });

/** A PNG file of 32x18, named `name`. */
export function png(name = "picture.png"): File {
  const bytes = Uint8Array.from(
    atob(
      "iVBORw0KGgoAAAANSUhEUgAAACAAAAASCAIAAAC1qksFAAAAIUlEQVR4nGPUqDjBQEvARFPTRy0YtWDUglELRi0YtQAKABYMAYyh/y6gAAAAAElFTkSuQmCC",
    ),
    (letter) => letter.charCodeAt(0),
  );
  return new File([bytes], name, { type: "image/png" });
}

/** Hands `files` to the page's file input, as the browser does once they are chosen in its window. */
export async function chooseFiles(files: File[]) {
  const input = screen.getByLabelText<HTMLInputElement>("絵のファイル");
  Object.defineProperty(input, "files", { value: files, configurable: true });
  await fireEvent.change(input);
}

/** What the browser hands with a paste or a drop: the page reads its files. */
function handed(files: File[]) {
  return {
    files,
    items: files.map((file) => ({
      kind: "file",
      type: file.type,
      getAsFile: () => file,
    })),
    types: ["Files"],
    getData: () => "",
  };
}

/** Pastes `files` onto what has the focus. Answers whether the page took them: whether it kept the browser from doing with them what it would. */
export function paste(
  files: File[],
  target: Element = document.activeElement ?? document.body,
): boolean {
  const event = new Event("paste", { bubbles: true, cancelable: true });
  Object.defineProperty(event, "clipboardData", { value: handed(files) });
  return !target.dispatchEvent(event);
}

/** Drops `files` onto `target`, as the mouse does. Answers whether the page took them. */
export function drop(target: Element, files: File[]): boolean {
  const event = new Event("drop", { bubbles: true, cancelable: true });
  Object.defineProperty(event, "dataTransfer", { value: handed(files) });
  return !target.dispatchEvent(event);
}

/** Says what a video or an audio holds, and where it stands: what a browser learns from the file it reads. */
export function media(
  element: HTMLMediaElement,
  state: Partial<{
    paused: boolean;
    duration: number;
    currentTime: number;
    readyState: number;
    seeking: boolean;
    videoWidth: number;
    videoHeight: number;
  }>,
) {
  for (const [name, value] of Object.entries(state)) {
    Object.defineProperty(element, name, {
      value,
      configurable: true,
      writable: true,
    });
  }
}

/** Fires what a video tells of itself: `loadedmetadata`, `timeupdate`, `ended`, `error`… */
export const fire = (element: EventTarget, type: string) =>
  element.dispatchEvent(new Event(type));
