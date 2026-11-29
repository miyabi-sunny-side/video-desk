// The page in jsdom: opened on the stand-in for the desk (desk.ts), found by roles and names as
// a person finds what is on it, and worked with events fired at it. The helpers are named as
// those of tests/support/page.js are. A test file of the page ends each test with `cleanup`.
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

/** Opens the page on `desk` with the videos `texts`, made, and waits until the list holds them. */
export async function holding(desk: Desk, ...texts: string[]) {
  for (const text of texts) {
    desk.has(text);
  }
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(texts.length));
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

/** The timeline of a video: the words of the form. */
export const words = () =>
  screen.getByRole("textbox", { name: "タイムライン" });
/** The setting of a video, above its timeline. */
export const setting = () => screen.getByRole("textbox", { name: "設定" });
export const make = () =>
  within(document.querySelector("form") as HTMLElement).getByRole("button", {
    name: /(?:ラフ動画を撮る|テイク撮る|KF候補を作る|枚作る|本動画カットを撮る)$/,
  });
/** Writes `text` in `box`, as typing it does. */
export const fill = (box: HTMLElement, text: string) =>
  fireEvent.input(box, { target: { value: text } });

/** Orders `text` with the form, and answers with the job the desk made of it. */
export async function order(desk: Desk, text: string) {
  await toWorkbench();
  await fill(words(), text);
  return send(desk);
}

/** Sends the form, waits for the new job to open in detail, and answers with the job the desk made of it. */
export async function send(desk: Desk) {
  const before = desk.jobs.length;
  await fireEvent.click(make());
  await waitFor(() => expect(desk.jobs).toHaveLength(before + 1));
  const created = desk.jobs[before];
  await waitFor(() =>
    expect(queryDetail()?.getAttribute("data-job")).toBe(created.id),
  );
  return created;
}

/** Has job `id` made (`state`: a sample `jobs.<state>`), and waits until its card shows it. */
export async function made(desk: Desk, id: string, state = "done") {
  desk.becomes(id, state);
  await poll();
  await waitFor(() =>
    expect(
      document.querySelector(`[id="job-${id}"]`)?.getAttribute("data-phase"),
    ).toBe("done"),
  );
}

/** The orders the page sent to the desk, each the form it was. */
export const orders = (desk: Desk) =>
  desk.asked
    .filter((one) => one.method === "POST" && one.path === "/api/jobs")
    .map((one) => one.body as FormData);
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
/** The row of a card: pressed, it selects the job and opens its detail stage. */
export const opener = (card: HTMLElement) =>
  card.querySelector<HTMLElement>(":scope > .toggle")!;
/** The focused detail stage on the right pane; throws if closed. */
export const detail = () => screen.getByRole("region", { name: "仕事の詳細" });
/** The focused detail stage on the right pane, or `null` while showing the creation workbench. */
export const queryDetail = () =>
  screen.queryByRole("region", { name: "仕事の詳細" });
/** Selects a job card to open it in the focused detail stage, and returns the detail element. */
export async function unfold(card: HTMLElement): Promise<HTMLElement> {
  if (opener(card).getAttribute("aria-current") !== "true") {
    await fireEvent.click(opener(card));
  }
  const stage = detail();
  if (stage.getAttribute("data-job") !== card.id.slice("job-".length)) {
    throw new Error("the detail stage did not open for the card");
  }
  return stage;
}
/** Switches the right stage back to the creation workbench when detail is open. */
export async function toWorkbench() {
  if (queryDetail() !== null) {
    await fireEvent.click(screen.getByRole("button", { name: "作成窓口" }));
  }
}
/** Enables explicit reorder mode so left-edge drag grips appear. */
export async function enableReorder() {
  const btn = screen.getByRole("button", { name: "並び替え" });
  if (btn.getAttribute("aria-pressed") !== "true") {
    await fireEvent.click(btn);
  }
}
/** The grip of the `n`th card (from 0): what its job is taken by to be put at another place. */
export const grip = (n: number) =>
  within(cards()[n]).getByRole("button", { name: /順番を入れ替える$/ });
/** The pill of take `n` of the open detail stage: what turns it to take `n`. */
export const takePill = (panel: HTMLElement, n: number) =>
  within(panel).getByRole("radio", { name: new RegExp(`^テイク ${n}・`) });

export const slot = (name: string) => screen.getByRole("group", { name });
/** A tab by its whole name: an R18 label's ends in "R18". */
export const tab = (name: string) => screen.getByRole("tab", { name });

/** Adds a label through the window the "+" opens: an R18 one with `r18`. Its tab is opened. */
export async function addLabel(name: string, r18: boolean) {
  await fireEvent.click(
    await screen.findByRole("button", { name: "ラベルを足す" }),
  );
  const dialog = screen.getByRole("dialog", { name: "ラベルを足す" });
  await fill(
    within(dialog).getByRole("textbox", { name: "ラベルの名前" }),
    name,
  );
  await fireEvent.change(
    within(dialog).getByRole("combobox", { name: "種類" }),
    { target: { value: String(r18) } },
  );
  await fireEvent.click(within(dialog).getByRole("button", { name: "足す" }));
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "ラベルを足す" })).toBeNull(),
  );
}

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

/**
 * Has every video the page is given from now on read its file as a browser does: a moment
 * after its address is set, it knows how long it is (`seconds` of its address) and how large
 * (160x96), and stands at its first picture, ready to play (`loadedmetadata`, `loadeddata`,
 * `canplay`). Where it plays a test says (`media`): at its end, it is over (`ended`). The file comes once
 * `read` of its address resolves; where it rejects, the file cannot be read (`error`).
 * Answers with the addresses the videos were given, in their order: what the browser asked
 * the desk for.
 */
export function films(
  seconds: (url: string) => number = () => 1,
  read: (url: string) => Promise<void> = () => Promise.resolve(),
): { asked: string[] } {
  const asked: string[] = [];
  const own = Object.getOwnPropertyDescriptor(
    HTMLMediaElement.prototype,
    "src",
  )!;
  vi.spyOn(HTMLMediaElement.prototype, "src", "set").mockImplementation(
    function (this: HTMLMediaElement, url: string) {
      own.set!.call(this, url);
      asked.push(url);
      // another file: what was known of the one before is gone, and it stands still
      media(this, {
        readyState: 0,
        duration: Number.NaN,
        currentTime: 0,
        seeking: false,
        paused: true,
      });
      const there = () => this.getAttribute("src") === url;
      read(url).then(
        () => setTimeout(() => there() && loaded(this, url)),
        () => there() && fire(this, "error"),
      );
    },
  );
  /** The video `video` has read the file at `url`. */
  function loaded(video: HTMLMediaElement, url: string) {
    media(video, {
      duration: seconds(url),
      videoWidth: 160,
      videoHeight: 96,
      readyState: 4,
      seeking: false,
      currentTime: 0,
    });
    // over once it stands at its end, played or moved there
    Object.defineProperty(video, "ended", {
      get: () => video.currentTime >= video.duration,
      configurable: true,
    });
    for (const type of ["loadedmetadata", "loadeddata", "canplay"]) {
      fire(video, type);
    }
  }
  return { asked };
}

/** Clicks `element` as the mouse does: pressed, what it is (a button, a field) takes the focus, and then it is clicked. A disabled control is given no click by the browser. */
export async function click(element: HTMLElement) {
  element.focus();
  if (element.matches(":disabled")) {
    return;
  }
  await fireEvent.click(element);
}

/** Whether `one` is drawn: neither it nor what holds it is hidden, and no closed `<details>` holds it outside its summary. */
export function drawn(one: Element): boolean {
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
  modifiers: {
    shiftKey?: boolean;
    ctrlKey?: boolean;
    metaKey?: boolean;
    altKey?: boolean;
  } = {},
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
    // past either end the focus leaves the page; from there Tab begins again at the first,
    // and Shift+Tab at the last
    const outside = active === document.body;
    const next = modifiers.shiftKey
      ? stops
          .filter((one) => one !== active && (outside || !follows(one)))
          .at(-1)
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

/** Chooses the Director creation mode (`ラフ動画`, `KF候補`, `本動画カット`). */
export const pickMode = (name: "ラフ動画" | "KF候補" | "本動画カット") =>
  fireEvent.click(
    within(screen.getByRole("group", { name: "作成モード" })).getByText(name, {
      exact: true,
    }),
  );
/** Chooses what the form makes with the mouse (`動画` -> `ラフ動画`, `静止画` -> `KF候補`). */
export const pickKind = (name: "動画" | "静止画") =>
  pickMode(name === "静止画" ? "KF候補" : "ラフ動画");
/** The words of the form, while it orders a still. */
export const stillWords = () =>
  screen.getByRole<HTMLTextAreaElement>("textbox", {
    name: "どんな絵にするか",
  });
/** The words of row `n` (from 1) of the form of a still. */
export const rowWords = (n: number) =>
  n === 1
    ? stillWords()
    : screen.getByRole<HTMLTextAreaElement>("textbox", { name: `${n} 行目` });
/** The rows of the form of a still, as many as it shows: the words of each. */
export const rowTexts = () =>
  [...document.querySelectorAll<HTMLTextAreaElement>(".rows textarea")].map(
    (box) => box.value,
  );
/** The button of row `n` of the form of a still that adds reference pictures to it. */
export const addRef = (n = 1) =>
  screen.getByRole<HTMLButtonElement>("button", {
    name: `${n} 行目の設定画を足す`,
  });
/** Where the reference pictures of row `n` of the form of a still are shown from, in their order. */
export const rowPictures = (n = 1) =>
  screen
    .queryAllByRole("img", { name: new RegExp(`^${n} 行目の設定画 \\d+$`) })
    .map((img) => img.getAttribute("src"));
/** Adds `files` to row `n` of the form of a still, from the files of the picture window. */
export async function refsInto(n: number, files: File[]) {
  await fireEvent.click(addRef(n));
  const picker = screen.getByRole("dialog", { name: "設定画を選ぶ" });
  await fireEvent.click(
    within(picker).getByRole("button", { name: "ファイルから" }),
  );
  await chooseFiles(files);
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "設定画を選ぶ" })).toBeNull(),
  );
}
/** The checkbox group of the form that names the models. */
export const model = () => screen.getByRole("group", { name: "モデル" });
/** All model names offered by the checkbox group, in order. */
export const offeredModels = () =>
  within(model())
    .getAllByRole<HTMLInputElement>("checkbox")
    .map((box) => box.closest("label")?.textContent?.trim() ?? "");
/** The currently checked model names in the checkbox group, in order. */
export const checkedModels = () =>
  within(model())
    .getAllByRole<HTMLInputElement>("checkbox")
    .filter((box) => box.checked)
    .map((box) => box.closest("label")?.textContent?.trim() ?? "");
/** Selects only the model called `name` among the model checkboxes. */
export async function chooseModel(name: string) {
  const box = model();
  const target = within(box).getByRole<HTMLInputElement>("checkbox", { name });
  if (!target.checked) {
    await fireEvent.click(target);
  }
  for (const other of within(box).getAllByRole<HTMLInputElement>("checkbox")) {
    if (other !== target && other.checked) {
      await fireEvent.click(other);
    }
  }
}

/** Puts `file` into the (first) slot called `name`, through the window called `title`. */
export async function pictureInto(name: string, title: string, file = png()) {
  const holder = screen.getAllByRole("group", { name })[0];
  await fireEvent.click(within(holder).getAllByRole("button")[0]);
  const picker = screen.getByRole("dialog", { name: title });
  await fireEvent.click(
    within(picker).getByRole("button", { name: "ファイルから" }),
  );
  await chooseFiles([file]);
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: title })).toBeNull(),
  );
}

/** Orders a still from words alone and has the desk make it. */
export async function orderStill(desk: Desk, text: string) {
  await toWorkbench();
  await pickKind("静止画");
  await fill(stillWords(), text);
  const job = await send(desk);
  await made(desk, job.id, "still");
  return job;
}

/** Opens the header `⋯` job menu on an open detail stage. */
export async function openJobMenu(card: HTMLElement) {
  await fireEvent.click(
    within(card).getByRole("button", { name: "この仕事のメニュー" }),
  );
  return screen.getByRole("menu", { name: "この仕事のメニュー" });
}
/** Clicks one job-level item inside the header `⋯` job menu. */
export async function jobMenuAct(
  card: HTMLElement,
  name:
    | "プロンプトと設定画をコピー"
    | "条件を丸ごと読み込む"
    | "本編カットとして絵コンテに載せる"
    | "本編カット指定を外す"
    | "保管庫へ送る"
    | "作業場へ戻す"
    | "ラベルを移す"
    | "この仕事を丸ごと消す",
) {
  const menu = await openJobMenu(card);
  await fireEvent.click(
    within(menu).getByRole("menuitem", { name: new RegExp(`^${name}`) }),
  );
}
/** Opens the right-click context menu on a shelf row (`JobRow`) and returns the menu element. */
export async function openRowMenu(card: HTMLElement) {
  await fireEvent.contextMenu(opener(card));
  return screen.getByRole("menu", { name: "仕事の操作" });
}
/** Switches the left shelf view (`絵コンテ`, `選別待ち`, `作業場`, `保管庫`). */
export async function switchShelf(
  name: "絵コンテ" | "選別待ち" | "作業場" | "保管庫",
) {
  const filters = within(screen.getByRole("group", { name: "絞り込み" }));
  await fireEvent.click(
    filters.getByRole("button", { name: new RegExp(`^${name}`) }),
  );
}
/** Where the picture in the (first) slot called `name` is shown from; `null` while it holds none. */
export const shown = (name: string) =>
  screen
    .getAllByRole("group", { name })[0]
    .querySelector("img")
    ?.getAttribute("src") ?? null;

/** The window called `name`. */
export const dialog = (name: string) => screen.getByRole("dialog", { name });
/** Waits until the window called `name` is gone. */
export const closed = (name: string) =>
  waitFor(() => expect(screen.queryByRole("dialog", { name })).toBeNull());
/** A tab of the window a reference picture is chosen in: 同ラベル, 別ラベル or depot. */
export const stockTab = (picker: HTMLElement, name: string) =>
  within(picker).getByRole("tab", { name });

/** The takes of an open card; `null` where it lists none. */
export const takeList = (card: HTMLElement) =>
  within(card).queryByRole("group", { name: "テイク" });
/** The pill of take `n` as it is pressed: the label that holds its radio. */
export const pickOf = (card: HTMLElement, n: number) =>
  takePill(card, n).closest("label")!;
/** What gives the job of an open card another take (+1 in the extra-take bar). */
export const againOf = (card: HTMLElement) =>
  within(card).getByRole("button", { name: "＋1" });
/** What opens the menu of the models a take of the job of an open card can be added with; `null` where the desk offers one. */
export const anotherOf = (card: HTMLElement) =>
  within(card).queryByRole("button", { name: "別モデル" });
/** The menu of the models a take can be added with. */
export const modelMenu = () =>
  screen.queryByRole("menu", { name: "別のモデルで作る" });
/** What stops every take of an open card that is not over; `null` while there is none. */
export const stopper = (card: HTMLElement) =>
  within(card).queryByRole("button", { name: "止める" });
/** What a folded row says of the takes of its job; `null` where it says nothing. */
export const tallied = (card: HTMLElement) =>
  card.querySelector(".count .tally")?.textContent ?? null;
/** The menu of a take. */
export const takeMenu = () =>
  screen.queryByRole("menu", { name: /^テイク \d+$/ });
/** An item of the menu of a take: 採用, 本採用, 作り直す or 削除, with why it cannot be chosen after its words. */
export const takeItem = (text: "採用" | "本採用" | "作り直す" | "削除") =>
  within(takeMenu()!).getByRole("menuitem", { name: new RegExp(`^${text}`) });
/** Opens the menu of take `n` of an open card with a right click. */
export async function menuOf(card: HTMLElement, n: number) {
  await fireEvent.contextMenu(pickOf(card, n));
  await waitFor(() => expect(takeMenu()).not.toBeNull());
}
/** Deletes take `n` of an open card from its menu: no question is asked. */
export async function dropTake(card: HTMLElement, n: number) {
  await menuOf(card, n);
  await fireEvent.click(takeItem("削除"));
}
/** The window that asks before something is deleted; `null` while there is none. */
export const asking = () => screen.queryByRole("dialog", { name: /を消す$/ });
/** The window that asks before a take is settled on, and the others deleted; `null` while there is none. */
export const settlingAsk = () =>
  screen.queryByRole("dialog", { name: /を本採用$/ });
/** What deletes the job of an open card with every take of it: none while the card is folded. */
export const binsOf = (card: HTMLElement) =>
  within(card).queryAllByRole("button", { name: "消す" });
/** Presses the pill of take `n` with the mouse: its radio takes the focus, as the browser gives it to what a label is for. */
export async function pressPick(card: HTMLElement, n: number) {
  takePill(card, n).focus();
  await fireEvent.click(pickOf(card, n));
}
/** Presses the pill of take `n` twice in a row, as a double click does. */
export async function doubleClick(card: HTMLElement, n: number) {
  await pressPick(card, n);
  await pressPick(card, n);
  await fireEvent.dblClick(pickOf(card, n));
}
/**
 * Presses the middle button of the mouse (the wheel) on `target`, or the button `button`: it
 * comes down and goes up, and the browser tells of a click of a button other than the first.
 * Answers whether the page kept the browser from what it does as the button comes down (the
 * middle one scrolls the page by itself).
 */
export async function wheel(target: Element, button = 1): Promise<boolean> {
  const went = await fireEvent.mouseDown(target, { button });
  await fireEvent.mouseUp(target, { button });
  await fireEvent(
    target,
    new MouseEvent("auxclick", { button, bubbles: true, cancelable: true }),
  );
  return !went;
}
/** What the radio of take `n` of an open card is called. */
export const pillName = (card: HTMLElement, n: number) =>
  takePill(card, n).getAttribute("aria-label");
/** Whether the open card is turned to take `n`: its radio is checked. */
export const checked = (card: HTMLElement, n: number) =>
  (takePill(card, n) as HTMLInputElement).checked;
/** Whether each card is selected in the detail stage, in their order. */
export const opened = () =>
  cards().map((card) => opener(card).getAttribute("aria-current") === "true");
/** Waits until what `element` finds has the focus. */
export const focusOn = (element: () => Element) =>
  waitFor(() => expect(document.activeElement).toBe(element()));
/** Lets the time of the reading of the list go by, and waits for what the page then shows. */
export async function after(check: () => void) {
  await poll();
  await waitFor(check);
}
