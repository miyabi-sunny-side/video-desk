// The windows of the page, what they offer and what is in front: in jsdom, on the stand-in for
// the desk. Which window is in front of the videos and the header is told by the rules of the
// DOM and of CSS (testing/stack.ts); where a window lies on the screen is tests/page.rs's.
import {
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { assetItem, fakeDesk, sample, type Desk } from "../testing/desk";
import type { Asset } from "../lib/api";
import {
  cardOf,
  cards,
  chooseFiles,
  click,
  closed,
  detail,
  dialog,
  fill,
  jobMenuAct,
  made,
  make,
  order,
  orders,
  png,
  press,
  ready,
  shown,
  slot,
  stockTab,
  tab,
  takePill,
  toWorkbench,
  unfold,
  words,
} from "../testing/page";
import { inFront, onTop } from "../testing/stack";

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

const header = () => document.querySelector("header")!;
const video = (n: number) => cards()[n].querySelector("video")!;

/**
 * Whether `window` is in front of everything on the page: in the top layer, and in front of
 * the header and of each of `others`, as a browser paints them.
 */
function inFrontOfAll(window: HTMLElement, others: Element[]): boolean {
  const layer = window.closest(".layer");
  return (
    layer !== null &&
    onTop(layer) &&
    inFront(window, header()) &&
    others.every((other) => inFront(window, other))
  );
}

/** The names of the pictures a window to choose them in shows, in their order. */
const pictureNames = (picker: HTMLElement) =>
  [...picker.querySelectorAll<HTMLButtonElement>("li button.card")].map(
    (button) => button.getAttribute("aria-label") ?? "",
  );

/** Opens the window of the empty slot of the reference pictures. */
async function openRefs() {
  const empty = screen.getAllByRole("group", { name: "設定画" }).at(-1)!;
  await click(within(empty).getAllByRole("button")[0]);
  return dialog("設定画を選ぶ");
}

it("every other window opens in front of the videos, and closes on Escape", async () => {
  desk.label("解説");
  desk.has("一本目の動画");
  desk.has("二本目の動画", "done-again");
  desk.has("三本目の動画");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(3));

  const first = () => within(slot("開始画")).getAllByRole("button")[0];
  const add = () => screen.getByRole("button", { name: "ラベルを足す" });
  const menuButton = () => screen.getByRole("button", { name: "メニュー" });

  // Workbench windows
  for (const { name, open, back } of [
    { name: "開始画を選ぶ", open: () => click(first()), back: first },
    { name: "ラベルを足す", open: () => click(add()), back: add },
    {
      name: "テーマ設定",
      open: async () => {
        await click(menuButton());
        await click(screen.getByRole("button", { name: "テーマ設定" }));
      },
      back: menuButton,
    },
  ]) {
    await open();
    const window = await screen.findByRole("dialog", { name });
    expect(inFrontOfAll(window, [video(1)]), name).toBe(true);
    await press("Escape");
    await closed(name);
    await waitFor(() => expect(document.activeElement, name).toBe(back()));
  }

  // Detail stage windows for the second job (move & delete live in the header ⋯ menu)
  await unfold(cards()[1]);
  const moreBtn = () =>
    within(detail()).getByRole("button", { name: "この仕事のメニュー" });
  for (const { name, open, back } of [
    {
      name: "ラベルを移す",
      open: () => jobMenuAct(detail(), "ラベルを移す"),
      back: moreBtn,
    },
    {
      name: "動画を消す",
      open: () => jobMenuAct(detail(), "この仕事を丸ごと消す"),
      back: moreBtn,
    },
    {
      name: "テイク 2 を本採用",
      open: async () => {
        await fireEvent.contextMenu(takePill(detail(), 2).closest("label")!);
        const menu = await screen.findByRole("menu", { name: "テイク 2" });
        await click(within(menu).getByRole("menuitem", { name: /^本採用/ }));
      },
      back: () => takePill(detail(), 2),
    },
  ]) {
    await open();
    const window = await screen.findByRole("dialog", { name });
    expect(inFrontOfAll(window, [video(1)]), name).toBe(true);
    await press("Escape");
    await closed(name);
    await waitFor(() => expect(document.activeElement, name).toBe(back()));
  }
  expect(cards()).toHaveLength(3);
  expect(
    within(
      within(detail()).getByRole("group", { name: "テイク" }),
    ).getAllByRole("radio"),
  ).toHaveLength(2);
  await toWorkbench();
});

it("the window of a reference picture opens on the pictures of the open label, in three tabs", async () => {
  desk.stocks("default", []);
  await ready(desk);
  const picker = await openRefs();
  expect(
    within(picker)
      .getAllByRole("tab")
      .map((one) => one.textContent?.trim()),
  ).toEqual(["同ラベル", "別ラベル", "すべて"]);
  expect(stockTab(picker, "同ラベル").getAttribute("aria-selected")).toBe(
    "true",
  );
  const files = within(picker).getByRole("button", { name: "ファイルから" });
  await waitFor(() => expect(document.activeElement).toBe(files));
  expect(within(picker).getByRole("searchbox")).toBeTruthy();
  // nothing under the label yet: a line says so, and a file can still be chosen
  await waitFor(() =>
    expect(within(picker).getByRole("tabpanel").textContent).toContain(
      "まだありません",
    ),
  );
  expect((files as HTMLButtonElement).disabled).toBe(false);

  // the keyboard: back to the tabs, and the arrows move among them and open them
  await press("Tab", { shiftKey: true });
  expect(document.activeElement).toBe(stockTab(picker, "同ラベル"));
  await press("ArrowRight");
  expect(document.activeElement).toBe(stockTab(picker, "別ラベル"));
  expect(stockTab(picker, "別ラベル").getAttribute("aria-selected")).toBe(
    "true",
  );
  await waitFor(() =>
    expect(within(picker).getByRole("tabpanel").textContent).toContain(
      "ほかのラベルがありません",
    ),
  );
  await press("ArrowRight");
  expect(document.activeElement).toBe(stockTab(picker, "すべて"));
  expect(
    await within(picker).findByRole("button", { name: "office.png" }),
  ).toBeTruthy();
  await press("ArrowRight");
  expect(document.activeElement).toBe(stockTab(picker, "同ラベル"));
  await press("ArrowLeft");
  expect(document.activeElement).toBe(stockTab(picker, "すべて"));
  await press("Escape");
  await closed("設定画を選ぶ");

  // the window of the first frame is as it was: no tabs, all assets in the library
  await click(within(slot("開始画")).getAllByRole("button")[0]);
  const first = dialog("開始画を選ぶ");
  expect(
    await within(first).findByRole("button", { name: "office.png" }),
  ).toBeTruthy();
  expect(within(first).queryByRole("tablist")).toBeNull();
  expect(within(first).queryAllByRole("tab")).toHaveLength(0);
  await waitFor(() =>
    expect(document.activeElement).toBe(
      within(first).getByRole("button", { name: "ファイルから" }),
    ),
  );
});

it("a file that was a reference picture of an order is offered under its label the next time", async () => {
  await ready(desk);
  await fill(words(), "猫が振り向く");
  let picker = await openRefs();
  await fireEvent.click(
    within(picker).getByRole("button", { name: "ファイルから" }),
  );
  await chooseFiles([png("猫.png")]);
  await closed("設定画を選ぶ");
  const job = await order(desk, "猫が振り向く");
  await made(desk, job.id);
  expect(cardOf("猫が振り向く").getAttribute("data-phase")).toBe("done");
  const sent = orders(desk)[0];
  expect(sent.get("label")).toBe("default");
  expect((sent.getAll("ref") as File[]).map((one) => one.name)).toEqual([
    "猫.png",
  ]);
  const refs = sample<{ assets: Asset[] }>("assets.label").body.assets;
  desk.stocks("default", refs);

  // the next window of a reference picture has it under the label
  await toWorkbench();
  picker = await openRefs();
  const cat = await within(picker).findByRole("button", { name: "猫.png" });
  expect(pictureNames(picker)).toEqual(["猫.png"]);
  await fireEvent.click(cat);
  await fireEvent.click(
    within(picker).getByRole("button", { name: "1 枚を入れる" }),
  );
  await closed("設定画を選ぶ");
  expect(shown("設定画 2")).toBe(`/api/assets/${refs[0].id}/thumb`);
  // ordered with it, the picture goes as an asset reference, not re-uploaded as a file
  await fireEvent.click(make());
  await waitFor(() => expect(desk.jobs).toHaveLength(2));
  await waitFor(() => expect(cards()).toHaveLength(2));
  await made(desk, desk.jobs[1].id);
  expect(cards()[1].getAttribute("data-phase")).toBe("done");
  const again = orders(desk)[1];
  const pictures = again.getAll("ref");
  expect(pictures).toHaveLength(2);
  expect((pictures[0] as File).name).toBe("猫.png");
  expect(pictures[1]).toBe(`asset:${refs[0].id}`);
  expect(desk.jobs[1].pictures.refs).toHaveLength(2);
});

it("the all tab lists the assets the single picker lists, in the same order", async () => {
  await ready(desk);
  await click(within(slot("開始画")).getAllByRole("button")[0]);
  const first = dialog("開始画を選ぶ");
  await within(first).findByRole("button", { name: "office.png" });
  const before = pictureNames(first);
  expect(before).toEqual(["office.png", "other.png"]);
  await press("Escape");
  await closed("開始画を選ぶ");

  const refs = await openRefs();
  await fireEvent.click(stockTab(refs, "すべて"));
  await within(refs).findByRole("button", { name: "office.png" });
  expect(pictureNames(refs)).toEqual(before);
});

it("another label's assets are chosen by its name", async () => {
  const apple = desk.label("りんご");
  const night = desk.label("別室");
  desk.label("猫の部屋");
  desk.stocks("default", []);
  desk.stocks(apple.id, [
    assetItem({
      id: "1111111111111111",
      file: "1111111111111111.png",
      name: "りんごの絵.png",
      labels: [apple.id],
    }),
  ]);
  desk.stocks(night.id, [
    assetItem({
      id: "2222222222222222",
      file: "2222222222222222.png",
      name: "夜の絵.png",
      labels: [night.id],
    }),
  ]);
  await ready(desk);
  await fireEvent.click(await screen.findByRole("tab", { name: "猫の部屋" }));
  await waitFor(() =>
    expect(tab("猫の部屋").getAttribute("aria-selected")).toBe("true"),
  );
  const picker = await openRefs();
  await fireEvent.click(stockTab(picker, "別ラベル"));
  const which = within(picker).getByRole<HTMLSelectElement>("combobox", {
    name: "ラベル",
  });
  expect([...which.options].map((one) => one.textContent?.trim())).toEqual([
    "未分類",
    "りんご",
    "別室",
  ]);
  // the first of them has no asset yet
  await waitFor(() =>
    expect(within(picker).getByRole("tabpanel").textContent).toContain(
      "まだありません",
    ),
  );
  await fireEvent.change(which, { target: { value: apple.id } });
  expect(
    await within(picker).findByRole("button", { name: "りんごの絵.png" }),
  ).toBeTruthy();
  expect(pictureNames(picker)).toEqual(["りんごの絵.png"]);
  await press("Escape");
  await closed("設定画を選ぶ");

  await fireEvent.click(tab("別室"));
  await waitFor(() =>
    expect(tab("別室").getAttribute("aria-selected")).toBe("true"),
  );
  const next = await openRefs();
  expect(
    await within(next).findByRole("button", { name: "夜の絵.png" }),
  ).toBeTruthy();
});

it("the filter works on the open tab, and assets marked under two tabs go in together", async () => {
  const cat = assetItem({
    id: "3333333333333333",
    file: "3333333333333333.png",
    name: "猫の絵.png",
    labels: ["default"],
  });
  desk.assets.unshift(cat);
  desk.stocks("default", [cat]);
  await ready(desk);
  const picker = await openRefs();
  const catButton = () =>
    within(picker).getByRole("button", { name: "猫の絵.png" });
  const office = () =>
    within(picker).getByRole("button", { name: "office.png" });
  await within(picker).findByRole("button", { name: "猫の絵.png" });
  expect(pictureNames(picker)).toEqual(["猫の絵.png"]);
  // a word of an asset that is under another tab finds nothing here
  await fill(within(picker).getByRole("searchbox"), "office");
  expect(within(picker).getByRole("tabpanel").textContent).toContain(
    "絵がありません",
  );
  await fireEvent.click(stockTab(picker, "すべて"));
  await within(picker).findByRole("button", { name: "office.png" });
  expect(pictureNames(picker)).toEqual(["office.png"]);
  await fill(within(picker).getByRole("searchbox"), "");

  // one under the all tab, one under the label's: both go in, in the order they were marked
  await fireEvent.click(office());
  await fireEvent.click(stockTab(picker, "同ラベル"));
  await fireEvent.click(
    await within(picker).findByRole("button", { name: "猫の絵.png" }),
  );
  expect(catButton().textContent?.trim()).toBe("2");
  await fireEvent.click(stockTab(picker, "すべて"));
  await waitFor(() =>
    expect(office().getAttribute("aria-pressed")).toBe("true"),
  );
  await fireEvent.click(
    within(picker).getByRole("button", { name: "2 枚を入れる" }),
  );
  await closed("設定画を選ぶ");
  expect(shown("設定画 1")).toBe("/api/assets/06cea122f3543d97/thumb");
  expect(shown("設定画 2")).toBe("/api/assets/3333333333333333/thumb");
});
