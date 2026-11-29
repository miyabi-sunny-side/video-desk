// The labels: each a tab, an R18 one a side of its own, and the menu of a tab. In jsdom, on
// the stand-in for the desk: what the desk keeps of a label, and that the jobs of an R18 one
// are listed under its name alone, is the desk's (tests/desk.rs); here, what the page shows,
// asks for and keeps apart.
import {
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { LONG_PRESS_MS } from "../lib/press";
import { fakeDesk, sample, type Desk } from "../testing/desk";
import {
  addLabel,
  cards,
  click,
  detail,
  dialog,
  drawn,
  enableReorder,
  fill,
  focusOn,
  grip,
  jobMenuAct,
  listed,
  made,
  open,
  order,
  orders,
  press,
  ready,
  slot,
  tab,
  unfold,
  words,
} from "../testing/page";

let desk: Desk;

beforeEach(() => {
  // the clock of the page stands still until a test moves it; what a test waits for (setTimeout) runs
  vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "Date"] });
  desk = fakeDesk();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  expect(desk.strays, "the page asked only what the desk answers").toEqual([]);
});

/** Orders `text` under the open tab, and has the desk make it. */
async function ordered(text: string) {
  const job = await order(desk, text);
  await made(desk, job.id);
  return job;
}

/** The label the desk keeps by the name `name`. */
const labelOf = (name: string) =>
  desk.labels.find((label) => label.name === name)!;

/** The page is read anew, as the browser does it: what it keeps for the page stays. */
async function readAnew() {
  cleanup();
  open(desk);
  await waitFor(() => expect(words()).toBeTruthy());
}

/** Whether a tab is the open one. */
const selected = (name: string) => tab(name).getAttribute("aria-selected");

/** The menu of a tab, and what its items say. */
const menu = () => screen.queryByRole("menu");
const items = () =>
  within(menu()!)
    .getAllByRole("menuitem")
    .map((item) => item.textContent?.trim());
const item = (name: RegExp) => within(menu()!).getByRole("menuitem", { name });

it("a label is a tab: its videos are listed under it and new ones go into it", async () => {
  await ready(desk);
  await waitFor(() => expect(selected("未分類")).toBe("true"));
  await ordered("猫が窓の外を見る");
  // every video has the label move item in its ⋯ menu; with one label it says there is nowhere to move to yet
  await unfold(cards().at(-1)!);
  await jobMenuAct(detail(), "ラベルを移す");
  const nowhere = dialog("ラベルを移す");
  expect(nowhere.textContent).toContain("移す先のラベルがまだありません");
  expect(within(nowhere).getAllByRole("button")).toHaveLength(1);
  await press("Escape");
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "ラベルを移す" })).toBeNull(),
  );

  await addLabel("解説", false);
  await waitFor(() => expect(selected("解説")).toBe("true"));
  expect(drawn(screen.getByRole("tabpanel", { name: "解説" }))).toBe(true);
  await waitFor(() => expect(cards()).toHaveLength(0));
  await ordered("犬が庭を走る");
  expect(cards()).toHaveLength(1);
  expect(orders(desk).at(-1)!.get("label")).toBe(labelOf("解説").id);

  await click(tab("未分類"));
  await waitFor(() => expect(listed()).toEqual(["猫が窓の外を見る"]));
  expect(cards().at(-1)!.textContent).toContain("猫が窓の外を見る");

  // the tab that was open is open again
  await click(tab("解説"));
  await waitFor(() =>
    expect(cards().at(-1)?.textContent).toContain("犬が庭を走る"),
  );
  await readAnew();
  await waitFor(() => expect(selected("解説")).toBe("true"));
  await waitFor(() =>
    expect(cards().at(-1)?.textContent).toContain("犬が庭を走る"),
  );
  expect(cards()).toHaveLength(1);
});

it("the videos of an R18 label show under its tab and nowhere else", async () => {
  await ready(desk);
  await ordered("猫が窓の外を見る");
  await addLabel("別室", true);
  // the mark is said in letters, not by a colour
  await waitFor(() => expect(selected("別室 R18")).toBe("true"));
  await ordered("犬が庭を走る");
  expect(orders(desk).at(-1)!.get("label")).toBe(labelOf("別室").id);

  await click(tab("未分類"));
  await waitFor(() => expect(cards()).toHaveLength(1));
  expect(cards().at(-1)!.textContent).toContain("猫が窓の外を見る");
  // the list of the default label is what the page asked for there
  expect(
    desk.asked.filter((one) => one.path.startsWith("/api/jobs?")).at(-1)?.path,
  ).toBe("/api/jobs?label=default");
  // what was added was asked for as R18: the desk keeps it in its zone
  expect(
    desk.asked.find(
      (one) => one.method === "POST" && one.path === "/api/labels",
    )?.body,
  ).toEqual({ name: "別室", r18: true });
});

it("what is written under an R18 tab does not show under the other tabs", async () => {
  await ready(desk);
  await addLabel("別室", true);
  await fill(words(), "犬が庭を走る");
  await fireEvent.click(within(slot("開始画")).getByRole("button"));
  await fireEvent.click(
    await within(dialog("開始画を選ぶ")).findByRole("button", {
      name: "執務室",
    }),
  );
  const picture = () => slot("開始画").querySelector("img");
  await waitFor(() => expect(picture()).not.toBeNull());
  expect(drawn(picture()!)).toBe(true);

  // each side keeps what was written for it
  await click(tab("未分類"));
  await waitFor(() => expect(words()).toHaveProperty("value", ""));
  expect(picture()).toBeNull();
  await fill(words(), "猫が窓の外を見る");
  await click(tab("別室 R18"));
  await waitFor(() => expect(words()).toHaveProperty("value", "犬が庭を走る"));
  expect(picture() && drawn(picture()!)).toBe(true);
  await click(tab("未分類"));
  await waitFor(() =>
    expect(words()).toHaveProperty("value", "猫が窓の外を見る"),
  );

  // every label keeps its own creation workbench draft (ordinary tabs never bleed into each other either)
  await addLabel("解説", false);
  await waitFor(() => expect(selected("解説")).toBe("true"));
  expect(words()).toHaveProperty("value", "");
  await fill(words(), "解説の下書き");
  await click(tab("未分類"));
  await waitFor(() =>
    expect(words()).toHaveProperty("value", "猫が窓の外を見る"),
  );
  await click(tab("解説"));
  await waitFor(() => expect(words()).toHaveProperty("value", "解説の下書き"));
});

it("a change that fails after its tab was left is still said", async () => {
  desk.label("解説");
  desk.has("一本目");
  desk.has("二本目");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(2));
  // the desk does not answer until the other tab is open, and then it cannot be reached
  const route = "PUT /api/labels/default/order";
  desk.hold(route);
  desk.fails(route);
  await enableReorder();
  grip(1).focus();
  await press("ArrowUp");
  await click(tab("解説"));
  await waitFor(() =>
    expect(
      screen.getByRole("tabpanel", { name: "解説" }).getAttribute("data-state"),
    ).toBe("success"),
  );
  expect(screen.queryByRole("alert")).toBeNull();
  desk.release(route);
  await waitFor(() =>
    expect(screen.queryByRole("alert")?.textContent?.trim()).toBe(
      "順番を保存できませんでした。もう一度入れ替えてください",
    ),
  );
  // back under the first tab the list is as the desk has it
  await click(tab("未分類"));
  await waitFor(() => expect(listed()).toEqual(["一本目", "二本目"]));
});

it("the menu of a tab renames the label, makes it R18 or not, and deletes it", async () => {
  await ready(desk);
  await addLabel("解説", false);
  await waitFor(() => expect(selected("解説")).toBe("true"));
  await ordered("猫が窓の外を見る");
  const lessons = labelOf("解説").id;

  // right click: another name
  await fireEvent.contextMenu(tab("解説"));
  await waitFor(() => expect(menu()).not.toBeNull());
  expect(items()).toEqual([
    expect.stringMatching(/^動画をつなぐ/),
    "名前を変える",
    "左へ移動",
    expect.stringMatching(/^右へ移動/),
    "R18 にする",
    expect.stringMatching(/^消す/),
  ]);
  expect(
    within(menu()!).queryByRole("menuitem", { name: /depot に書き出す/ }),
  ).toBeNull();
  await fireEvent.click(item(/^名前を変える$/));
  const rename = () => screen.queryByRole("dialog", { name: "名前を変える" });
  const field = () => within(rename()!).getByRole("textbox");
  expect(field()).toHaveProperty("value", "解説");
  // the desk refuses the name of another label
  desk.fails(`PATCH /api/labels/${lessons}`, sample("refused.name-taken"));
  await fill(field(), "未分類");
  await fireEvent.click(
    within(rename()!).getByRole("button", { name: "変える" }),
  );
  await waitFor(() =>
    expect(within(rename()!).getByRole("alert").textContent).toBe(
      "同じ名前のラベルがあります",
    ),
  );
  desk.mends(`PATCH /api/labels/${lessons}`);
  await fill(field(), "講座");
  // Enter in the field sends its form, as the browser does
  await fireEvent.submit(field().closest("form")!);
  await waitFor(() => expect(rename()).toBeNull());
  await focusOn(() => tab("講座"));

  // the keyboard: R18, at once
  await press("F10", { shiftKey: true });
  await waitFor(() => expect(menu()).not.toBeNull());
  await focusOn(() => within(menu()!).getAllByRole("menuitem")[0]);
  await press("ArrowDown");
  await press("ArrowDown");
  await press("ArrowDown");
  await press("ArrowDown");
  expect(document.activeElement).toBe(item(/^R18 にする$/));
  await press("Enter");
  await focusOn(() => tab("講座 R18"));
  expect(
    desk.asked.filter((one) => one.method === "PATCH").map((one) => one.body),
  ).toEqual([{ name: "未分類" }, { name: "講座" }, { r18: true }]);

  // a label with videos is not deleted, and the menu says why
  await press("ContextMenu");
  await waitFor(() => expect(menu()).not.toBeNull());
  const remove = item(/^消す/);
  expect(remove.getAttribute("aria-disabled")).toBe("true");
  expect(remove.textContent).toContain("動画が残っています");
  // pressing it all the same does nothing
  await fireEvent.click(remove);
  expect(menu()).not.toBeNull();
  await press("Escape");
  await waitFor(() => expect(menu()).toBeNull());
  await focusOn(() => tab("講座 R18"));
  expect(desk.asked.some((one) => one.method === "DELETE")).toBe(false);

  // back to an ordinary label: asked first, because its videos show everywhere again
  await fireEvent.contextMenu(tab("講座 R18"));
  await waitFor(() => expect(menu()).not.toBeNull());
  await fireEvent.click(item(/^普通のラベルにする$/));
  const asked = () =>
    screen.queryByRole("dialog", { name: "普通のラベルにする" });
  await focusOn(() => within(asked()!).getByRole("button", { name: "やめる" }));
  await fireEvent.click(
    within(asked()!).getByRole("button", { name: "普通にする" }),
  );
  await waitFor(() => expect(asked()).toBeNull());
  expect(drawn(tab("講座"))).toBe(true);
  expect(
    desk.asked.filter((one) => one.method === "PATCH").at(-1)?.body,
  ).toEqual({ r18: false });

  // emptied, it is deleted, and the default label takes its place
  await unfold(cards().at(-1)!);
  await jobMenuAct(detail(), "この仕事を丸ごと消す");
  await fireEvent.click(
    within(dialog("動画を消す")).getByRole("button", { name: "消す" }),
  );
  await waitFor(() => expect(cards()).toHaveLength(0));
  await fireEvent.contextMenu(tab("講座"));
  await waitFor(() => expect(menu()).not.toBeNull());
  await fireEvent.click(item(/^消す$/));
  await waitFor(() =>
    expect(screen.queryByRole("tab", { name: "講座" })).toBeNull(),
  );
  await waitFor(() => expect(selected("未分類")).toBe("true"));
  expect(
    desk.asked.some(
      (one) => one.method === "DELETE" && one.path === `/api/labels/${lessons}`,
    ),
  ).toBe(true);

  // the default label is played and renamed, and nothing else
  await fireEvent.contextMenu(tab("未分類"));
  await waitFor(() => expect(menu()).not.toBeNull());
  expect(items()).toEqual([
    expect.stringMatching(/^動画をつなぐ/),
    "名前を変える",
  ]);
});

/**
 * The finger of a test: what rests on a tab as long as a long press takes, on the clock of
 * the page. `rest` lets that time go by; a press that ended or moved on before is not there.
 */
function fingers() {
  const waiting = new Map<number, () => void>();
  let next = 1000;
  const later = window.setTimeout;
  const stop = window.clearTimeout;
  vi.spyOn(window, "setTimeout").mockImplementation(((
    run: () => void,
    ms?: number,
  ) => {
    if (ms === LONG_PRESS_MS) {
      next += 1;
      waiting.set(next, run);
      return next;
    }
    return later(run, ms);
  }) as typeof window.setTimeout);
  vi.spyOn(window, "clearTimeout").mockImplementation(((id?: number) => {
    if (id !== undefined && waiting.delete(id)) {
      return;
    }
    stop(id);
  }) as typeof window.clearTimeout);
  return {
    waiting,
    rest() {
      const all = [...waiting.values()];
      waiting.clear();
      all.forEach((run) => run());
    },
  };
}

/** A finger on `target`, at `x` along it. */
const finger = (target: Element, type: string, x = 8) =>
  fireEvent(
    target,
    new PointerEvent(type, {
      pointerType: "touch",
      clientX: x,
      clientY: 8,
      bubbles: true,
    }),
  );

it("the tabs are worked with the keyboard and with a long press", async () => {
  await ready(desk);
  await addLabel("解説", false);
  await addLabel("別室", true);
  await click(tab("未分類"));
  await waitFor(() => expect(selected("未分類")).toBe("true"));

  // arrows move along the tabs without opening them; Enter opens
  await press("ArrowRight");
  expect(document.activeElement).toBe(tab("解説"));
  await press("End");
  expect(document.activeElement).toBe(tab("別室 R18"));
  expect(selected("未分類")).toBe("true");
  await press("ArrowRight");
  expect(document.activeElement).toBe(tab("未分類"));
  await press("ArrowLeft");
  await press("Enter");
  await waitFor(() => expect(selected("別室 R18")).toBe("true"));

  // a finger that rests on a tab opens its menu and does not open the tab
  const clock = fingers();
  const rested = () => tab("解説");
  await finger(rested(), "pointerdown");
  expect(clock.waiting.size).toBe(1);
  clock.rest();
  await waitFor(() => expect(menu()).not.toBeNull());
  await finger(rested(), "pointerup");
  await fireEvent.click(rested());
  expect(within(menu()!).getAllByRole("menuitem")[1].textContent?.trim()).toBe(
    "名前を変える",
  );
  await press("Escape");
  await waitFor(() => expect(menu()).toBeNull());
  expect(rested().getAttribute("aria-selected")).toBe("false");

  // one that moves on is scrolling the tabs
  await finger(rested(), "pointerdown");
  await finger(rested(), "pointermove", 60);
  clock.rest();
  await Promise.resolve();
  expect(menu()).toBeNull();
});

it("reorders label tabs via menu, Alt+Arrow keys, and drag-and-drop, and rolls back on failure", async () => {
  await ready(desk);
  await addLabel("解説", false);
  await addLabel("本番", false);
  const tabNames = () =>
    screen.getAllByRole("tab").map((el) => el.textContent?.trim());
  await waitFor(() => expect(tabNames()).toEqual(["未分類", "解説", "本番"]));

  // Context menu: rightmost tab disables 右へ移動 with reason, and 左へ移動 moves it left
  await fireEvent.contextMenu(tab("本番"));
  await waitFor(() => expect(menu()).not.toBeNull());
  const rightItem = item(/^右へ移動/);
  expect(rightItem.getAttribute("aria-disabled")).toBe("true");
  expect(rightItem.textContent).toContain("いちばん右です");
  await fireEvent.click(item(/^左へ移動$/));
  await waitFor(() => expect(tabNames()).toEqual(["未分類", "本番", "解説"]));
  expect(
    desk.asked.filter(
      (one) => one.method === "PUT" && one.path === "/api/labels/order",
    )[0]?.body,
  ).toEqual({ labels: ["default", labelOf("本番").id, labelOf("解説").id] });

  // Alt+ArrowLeft moves focused tab left again and keeps focus on it
  await focusOn(() => tab("本番"));
  await press("ArrowLeft", { altKey: true });
  await waitFor(() => expect(tabNames()).toEqual(["本番", "未分類", "解説"]));
  expect(document.activeElement).toBe(tab("本番"));

  // Drag-and-drop: drag 解説 before 本番 (jsdom lacks DragEvent, so MouseEvent carries clientX)
  const source = tab("解説");
  const target = tab("本番");
  vi.spyOn(target, "getBoundingClientRect").mockReturnValue({
    left: 0,
    right: 100,
    width: 100,
    top: 0,
    bottom: 48,
    height: 48,
    x: 0,
    y: 0,
    toJSON: () => ({}),
  });
  await fireEvent.dragStart(source);
  await fireEvent(
    target,
    new MouseEvent("dragover", {
      bubbles: true,
      cancelable: true,
      clientX: 10,
    }),
  );
  expect(target.classList.contains("drop-before")).toBe(true);
  await fireEvent(
    target,
    new MouseEvent("drop", { bubbles: true, cancelable: true, clientX: 10 }),
  );
  await waitFor(() => expect(tabNames()).toEqual(["解説", "本番", "未分類"]));

  // Persists across reload
  await readAnew();
  await waitFor(() => expect(tabNames()).toEqual(["解説", "本番", "未分類"]));

  // Failure rolls back to server order and alerts the user
  desk.fails("PUT /api/labels/order");
  await fireEvent.contextMenu(tab("未分類"));
  await waitFor(() => expect(menu()).not.toBeNull());
  await fireEvent.click(item(/^左へ移動$/));
  await waitFor(() => expect(dialog("できませんでした")).toBeTruthy());
  await waitFor(() => expect(tabNames()).toEqual(["解説", "本番", "未分類"]));
  desk.mends("PUT /api/labels/order");
});
