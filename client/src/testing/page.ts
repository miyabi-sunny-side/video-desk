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
  waitFor,
  within,
} from "@testing-library/svelte";
import { expect, vi } from "vitest";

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

// jsdom's getComputedStyle goes through every rule of every style sheet anew, and a query by
// role asks it of each element it looks at and of what holds each, again and again. Nothing
// can change the answer before the next microtask (the page and the test run no code in
// between): until then, the answer for an element is kept.
const computed = window.getComputedStyle.bind(window);
let kept: Map<Element, CSSStyleDeclaration> | null = null;
window.getComputedStyle = (element: Element, pseudo?: string | null) => {
  if (pseudo) {
    return computed(element, pseudo);
  }
  if (kept === null) {
    kept = new Map();
    queueMicrotask(() => {
      kept = null;
    });
  }
  let style = kept.get(element);
  if (style === undefined) {
    style = computed(element);
    kept.set(element, style);
  }
  return style;
};

/** How often the page reads the list while something is under way (Home.svelte). */
export const POLL_MS = 1500;

/** Opens the page on `desk`, as a browser does that has read nothing of it yet. */
export function open(desk: Desk) {
  forget();
  vi.stubGlobal("fetch", desk.fetch);
  render(App);
}

/** Opens the page on `desk` and waits until it has read the desk: its form is there. */
export async function ready(desk: Desk) {
  open(desk);
  await waitFor(() => expect(words()).toBeTruthy());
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

/** Orders `text` with the form, and answers with the job the desk made of it. */
export async function order(desk: Desk, text: string) {
  await fill(words(), text);
  const before = desk.jobs.length;
  await fireEvent.click(make());
  await waitFor(() => expect(desk.jobs).toHaveLength(before + 1));
  return desk.jobs[before];
}

/** The cards of the list, in their order: none while it is not there. */
export function cards(): HTMLElement[] {
  const list = screen.queryByRole("list", { name: "作った動画" });
  return list ? within(list).queryAllByRole("listitem") : [];
}
/** What the cards say, in their order: the words each was ordered with. */
export const listed = () =>
  cards().map((card) => card.querySelector(".words")?.textContent ?? "");
/** The card of the job ordered with `text`. */
export function cardOf(text: string): HTMLElement {
  const card = cards().find(
    (one) => one.querySelector(".words")?.textContent === text,
  );
  if (!card) {
    throw new Error(`no card says ${text}`);
  }
  return card;
}
/** What the status line of a card says. */
export const standing = (card: HTMLElement) =>
  within(card).getByRole("status").textContent?.trim();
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

/** Clicks `element` as the mouse does: pressed, what it is (a button, a field) takes the focus, and then it is clicked. */
export async function click(element: HTMLElement) {
  element.focus();
  await fireEvent.click(element);
}

/** Whether `one` is drawn: neither it nor what holds it is hidden, and no closed `<details>` holds it outside its summary. */
function drawn(one: HTMLElement): boolean {
  for (let at: Element | null = one; at; at = at.parentElement) {
    if (at.hasAttribute("hidden") || getComputedStyle(at).display === "none") {
      return false;
    }
    if (
      at !== one &&
      at instanceof HTMLDetailsElement &&
      !at.open &&
      !at.querySelector(":scope > summary")?.contains(one)
    ) {
      return false;
    }
  }
  return getComputedStyle(one).visibility !== "hidden";
}

/**
 * What Tab goes through, in its order, as a browser takes it: what can have the focus and is
 * drawn, enabled and not taken out of the round (`tabindex="-1"`), in the order of the
 * document; of a group of radios, the checked one alone (the first while none is).
 */
export function tabStops(): HTMLElement[] {
  const found = [
    ...document.querySelectorAll<HTMLElement>(
      "a[href], button, input, select, textarea, summary, [tabindex]",
    ),
  ].filter(
    (one) =>
      one.tabIndex >= 0 &&
      !(one as HTMLButtonElement).disabled &&
      !(one instanceof HTMLInputElement && one.type === "hidden") &&
      !one.closest("[inert]") &&
      drawn(one),
  );
  return found.filter((one) => {
    if (!(one instanceof HTMLInputElement) || one.type !== "radio") {
      return true;
    }
    const group = found.filter(
      (other): other is HTMLInputElement =>
        other instanceof HTMLInputElement &&
        other.type === "radio" &&
        other.name === one.name &&
        other.form === one.form,
    );
    return one === (group.find((other) => other.checked) ?? group[0]);
  });
}

/** Steps along the options of a select, or the radios of a group, as the arrow keys do: answers the one stepped to. */
function stepped<T>(items: T[], at: number, by: number, round: boolean): T {
  const to = at + by;
  if (round) {
    return items[(to + items.length) % items.length];
  }
  return items[Math.min(Math.max(to, 0), items.length - 1)];
}

/**
 * Presses `key` on what has the focus, as a browser does: the page hears it first (keydown),
 * and what it does not keep from the browser (`preventDefault`) the browser then does. Tab
 * (with `shiftKey`, back) moves the focus on along `tabStops`; Enter presses a button or a
 * link, and Space a button, a checkbox or a radio; the arrows go through the radios of a
 * group, checking the one they come to, and through the options of a select.
 */
export async function press(
  key: string,
  modifiers: { shiftKey?: boolean; ctrlKey?: boolean; metaKey?: boolean } = {},
) {
  const active = (document.activeElement ?? document.body) as HTMLElement;
  if (!(await fireEvent.keyDown(active, { key, ...modifiers }))) {
    return;
  }
  const back = key === "ArrowUp" || key === "ArrowLeft" ? -1 : 1;
  if (key === "Tab") {
    const stops = tabStops();
    const follows = (one: HTMLElement) =>
      Boolean(
        active.compareDocumentPosition(one) & Node.DOCUMENT_POSITION_FOLLOWING,
      );
    const next = modifiers.shiftKey
      ? stops.filter((one) => one !== active && !follows(one)).at(-1)
      : stops.find((one) => one !== active && follows(one));
    if (next) {
      next.focus();
    } else {
      active.blur();
    }
  } else if (
    (key === "Enter" &&
      (active instanceof HTMLButtonElement ||
        active instanceof HTMLAnchorElement)) ||
    (key === " " &&
      (active instanceof HTMLButtonElement ||
        (active instanceof HTMLInputElement &&
          ["checkbox", "radio"].includes(active.type))))
  ) {
    await fireEvent.click(active);
  } else if (
    key.startsWith("Arrow") &&
    active instanceof HTMLInputElement &&
    active.type === "radio"
  ) {
    const group = [
      ...document.querySelectorAll<HTMLInputElement>(
        `input[type="radio"][name="${active.name}"]`,
      ),
    ].filter((one) => one.form === active.form && !one.disabled);
    const next = stepped(group, group.indexOf(active), back, true);
    next.focus();
    await fireEvent.click(next);
  } else if (
    (key === "ArrowUp" || key === "ArrowDown") &&
    active instanceof HTMLSelectElement
  ) {
    const options = [...active.options].filter((one) => !one.disabled);
    const next = stepped(
      options,
      options.indexOf(active.selectedOptions[0]),
      back,
      false,
    );
    if (!next.selected) {
      next.selected = true;
      await fireEvent.input(active);
      await fireEvent.change(active);
    }
  }
}
