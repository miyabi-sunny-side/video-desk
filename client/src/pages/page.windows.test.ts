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

import { depotPicture, fakeDesk, sample, type Desk } from "../testing/desk";
import type { DepotPicture } from "../lib/api";
import {
  cardOf,
  cards,
  chooseFiles,
  click,
  closed,
  dialog,
  fill,
  japanese,
  made,
  make,
  order,
  orders,
  png,
  press,
  prompt,
  ready,
  shown,
  slot,
  stockTab,
  tab,
  takePill,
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
  within(picker)
    .queryAllByRole("listitem")
    .flatMap((item) => within(item).queryAllByRole("button"))
    .map((button) => button.getAttribute("aria-label") ?? "");

/** Opens the window of the empty slot of the reference pictures. */
async function openRefs() {
  const empty = screen.getAllByRole("group", { name: "設定画" }).at(-1)!;
  await click(within(empty).getAllByRole("button")[0]);
  return dialog("設定画を選ぶ");
}

/** Selects `part` of the prompt as a mouse would: the page learns of it as of a selection made by hand. */
async function select(part: string) {
  const box = prompt();
  const at = box.value.indexOf(part);
  box.focus();
  box.setSelectionRange(at, at + part.length);
  await fireEvent.select(box);
}

/**
 * Opens the window that translates `passage` anew, in front of the video of card `n`, and
 * works it: closed once, then the passage is replaced by the English of `said`. Returns what
 * took the place of the passage.
 */
async function translateOver(
  passage: string,
  n: number,
  said: string,
): Promise<string> {
  for (const end of ["閉じる", "置き換える"]) {
    await select(passage);
    await click(screen.getByRole("button", { name: "訳し直す" }));
    await waitFor(() => expect(japanese().value).toBe(`訳: ${passage}`));
    // in front of the videos and the header, whatever lies behind it
    expect(inFrontOfAll(dialog("訳し直す"), [video(n)])).toBe(true);
    await click(japanese());
    await fill(japanese(), said);
    expect(japanese().value).toBe(said);
    await click(
      within(dialog("訳し直す")).getByRole("button", { name: "英語にする" }),
    );
    await waitFor(() =>
      expect(
        within(dialog("訳し直す")).getByRole("status", { name: "新しい英文" })
          .textContent,
      ).toBe(`EN: ${said}`),
    );
    // closed by its cross, or replaced
    await click(within(dialog("訳し直す")).getByRole("button", { name: end }));
    await closed("訳し直す");
  }
  const replaced = `EN: ${said}`;
  expect(prompt().value).toContain(replaced);
  expect(prompt().value).not.toContain(passage);
  return replaced;
}

it("the window that translates anew opens in front of the videos; what lies around it is not pressed", async () => {
  for (const text of ["一本目の動画", "二本目の動画", "三本目の動画"]) {
    desk.has(text);
  }
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(3));
  for (const card of cards()) {
    await unfold(card);
  }
  await fill(words(), "猫が振り向く");
  await fireEvent.click(screen.getByText("prompt を直してから作る"));
  await click(screen.getByRole("button", { name: "prompt を書かせる" }));
  await waitFor(() => expect(prompt().value).toMatch(/It begins\. Slowly\./));

  // one video behind it, then another one
  const passage = await translateOver(
    "It begins. Slowly.",
    0,
    "猫がゆっくり振り向く。",
  );
  const after = await translateOver(passage, 1, "猫が二度振り向く。");

  // around it the scrim takes the press: the header, the list and the form behind it do not move
  const around = [
    screen.getByRole("button", { name: "ラベルを足す" }),
    video(1),
    make(),
  ];
  for (const target of around) {
    await select(after);
    await click(screen.getByRole("button", { name: "訳し直す" }));
    await waitFor(() => expect(japanese().value).toBe(`訳: ${after}`));
    const scrim = dialog("訳し直す")
      .closest(".layer")!
      .querySelector<HTMLElement>(":scope > .scrim")!;
    expect(inFront(scrim, target)).toBe(true);
    await fireEvent.click(scrim);
    await closed("訳し直す");
    expect(screen.queryByRole("dialog")).toBeNull();
  }
  expect(video(1).paused).toBe(true);
  expect(cards()).toHaveLength(3);
  // nothing was ordered
  expect(orders(desk)).toHaveLength(0);
});

it("every other window opens in front of the videos, and closes on Escape", async () => {
  desk.label("解説");
  desk.has("一本目の動画");
  desk.has("二本目の動画", "done-again");
  desk.has("三本目の動画");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(3));
  for (const card of cards()) {
    await unfold(card);
  }

  const second = () => cards()[1];
  const first = () => within(slot("開始画")).getAllByRole("button")[0];
  const add = () => screen.getByRole("button", { name: "ラベルを足す" });
  const move = () =>
    within(second()).getByRole("button", { name: "ラベルを移す" });
  const remove = () => within(second()).getByRole("button", { name: "消す" });
  const menuButton = () => screen.getByRole("button", { name: "メニュー" });
  // `back` is where the focus goes when the window is closed: what opened it
  const windows: {
    name: string;
    open: () => Promise<void>;
    back: () => HTMLElement;
  }[] = [
    { name: "開始画を選ぶ", open: () => click(first()), back: first },
    { name: "ラベルを足す", open: () => click(add()), back: add },
    { name: "ラベルを移す", open: () => click(move()), back: move },
    { name: "動画を消す", open: () => click(remove()), back: remove },
    {
      name: "候補 2 を本採用",
      open: async () => {
        await fireEvent.contextMenu(takePill(second(), 2).closest("label")!);
        const menu = await screen.findByRole("menu", { name: "候補 2" });
        await click(within(menu).getByRole("menuitem", { name: /^本採用/ }));
      },
      back: () => takePill(second(), 2),
    },
    {
      name: "テーマ設定",
      open: async () => {
        await click(menuButton());
        await click(screen.getByRole("button", { name: "テーマ設定" }));
      },
      back: menuButton,
    },
  ];
  for (const { name, open, back } of windows) {
    await open();
    const window = await screen.findByRole("dialog", { name });
    expect(inFrontOfAll(window, [video(1)]), name).toBe(true);
    await press("Escape");
    await closed(name);
    await waitFor(() => expect(document.activeElement, name).toBe(back()));
  }
  expect(cards()).toHaveLength(3);
  expect(
    within(within(second()).getByRole("group", { name: "候補" })).getAllByRole(
      "radio",
    ),
  ).toHaveLength(2);
});

it("the window of a reference picture opens on the pictures of the open label, in three tabs", async () => {
  await ready(desk);
  const picker = await openRefs();
  expect(
    within(picker)
      .getAllByRole("tab")
      .map((one) => one.textContent?.trim()),
  ).toEqual(["同ラベル", "別ラベル", "depot"]);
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
  expect(document.activeElement).toBe(stockTab(picker, "depot"));
  expect(
    await within(picker).findByRole("button", { name: "執務室" }),
  ).toBeTruthy();
  await press("ArrowRight");
  expect(document.activeElement).toBe(stockTab(picker, "同ラベル"));
  await press("ArrowLeft");
  expect(document.activeElement).toBe(stockTab(picker, "depot"));
  await press("Escape");
  await closed("設定画を選ぶ");

  // the window of the first frame is as it was: no tabs, the depot's pictures
  await click(within(slot("開始画")).getAllByRole("button")[0]);
  const first = dialog("開始画を選ぶ");
  expect(
    await within(first).findByRole("button", { name: "執務室" }),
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
  // the file went with the order, under the open label: the desk leaves it in the depot under
  // the label's name, titled after the file (tests/desk.rs)
  const sent = orders(desk)[0];
  expect(sent.get("label")).toBe("default");
  expect((sent.getAll("ref") as File[]).map((one) => one.name)).toEqual([
    "猫.png",
  ]);
  const refs = sample<{ pictures: DepotPicture[] }>("depot.refs").body.pictures;
  desk.stocks("default", refs);

  // the next window of a reference picture has it under the label
  picker = await openRefs();
  const cat = await within(picker).findByRole("button", { name: "猫.png" });
  expect(pictureNames(picker)).toEqual(["猫.png"]);
  await fireEvent.click(cat);
  await fireEvent.click(
    within(picker).getByRole("button", { name: "1 枚を入れる" }),
  );
  await closed("設定画を選ぶ");
  expect(shown("設定画 2")).toMatch(
    /^\/api\/depot\/thumb\/video-desk\/refs\/%E7%8C%AB-[0-9a-f]{8}\.png$/,
  );
  // ordered with it, the picture goes as the item of the depot it is, not as a file
  await fireEvent.click(make());
  await waitFor(() => expect(desk.jobs).toHaveLength(2));
  await waitFor(() => expect(cards()).toHaveLength(2));
  await made(desk, desk.jobs[1].id);
  expect(cards()[1].getAttribute("data-phase")).toBe("done");
  const again = orders(desk)[1];
  const pictures = again.getAll("ref");
  expect(pictures).toHaveLength(2);
  expect((pictures[0] as File).name).toBe("猫.png");
  expect(pictures[1]).toBe(`depot:video-desk/${refs[0].path}`);
  expect(desk.jobs[1].pictures.refs).toHaveLength(2);
});

it("the depot tab lists the pictures the window listed before, in the same order", async () => {
  await ready(desk);
  await click(within(slot("開始画")).getAllByRole("button")[0]);
  const first = dialog("開始画を選ぶ");
  await within(first).findByRole("button", { name: "執務室" });
  const before = pictureNames(first);
  expect(before).toEqual(["執務室", "threejs/other.png"]);
  await press("Escape");
  await closed("開始画を選ぶ");

  const refs = await openRefs();
  await fireEvent.click(stockTab(refs, "depot"));
  await within(refs).findByRole("button", { name: "執務室" });
  expect(pictureNames(refs)).toEqual(before);
});

it("another label's pictures are chosen by its name, and an ordinary label offers no R18 one", async () => {
  const apple = desk.label("りんご");
  const night = desk.label("別室", true);
  desk.label("猫の部屋");
  desk.stocks(apple.id, [
    depotPicture({
      path: "apple.png",
      title: "りんごの絵",
      labels: ["りんご"],
    }),
  ]);
  desk.stocks(night.id, [
    depotPicture({ path: "night.png", title: "夜の絵", labels: ["別室"] }),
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
  // the labels besides the open one, without the R18 one
  expect([...which.options].map((one) => one.textContent?.trim())).toEqual([
    "未分類",
    "りんご",
  ]);
  // the first of them has no picture in the depot
  await waitFor(() =>
    expect(within(picker).getByRole("tabpanel").textContent).toContain(
      "まだありません",
    ),
  );
  await fireEvent.change(which, { target: { value: apple.id } });
  expect(
    await within(picker).findByRole("button", { name: "りんごの絵" }),
  ).toBeTruthy();
  expect(pictureNames(picker)).toEqual(["りんごの絵"]);
  await press("Escape");
  await closed("設定画を選ぶ");

  // under the R18 label: its own pictures, and every other label to choose from
  await fireEvent.click(tab("別室 R18"));
  await waitFor(() =>
    expect(tab("別室 R18").getAttribute("aria-selected")).toBe("true"),
  );
  const zoned = await openRefs();
  expect(
    await within(zoned).findByRole("button", { name: "夜の絵" }),
  ).toBeTruthy();
  await fireEvent.click(stockTab(zoned, "別ラベル"));
  expect(
    [
      ...within(zoned).getByRole<HTMLSelectElement>("combobox", {
        name: "ラベル",
      }).options,
    ].map((one) => one.textContent?.trim()),
  ).toEqual(["未分類", "りんご", "猫の部屋"]);
});

it("the filter works on the open tab, and pictures marked under two tabs go in together", async () => {
  const cat = depotPicture({
    path: "cat.png",
    title: "猫の絵",
    labels: ["未分類"],
  });
  desk.pictures.unshift(cat);
  desk.stocks("default", [cat]);
  await ready(desk);
  const picker = await openRefs();
  const catButton = () =>
    within(picker).getByRole("button", { name: "猫の絵" });
  const office = () => within(picker).getByRole("button", { name: "執務室" });
  await within(picker).findByRole("button", { name: "猫の絵" });
  expect(pictureNames(picker)).toEqual(["猫の絵"]);
  // a word of a picture that is under another tab finds nothing here
  await fill(within(picker).getByRole("searchbox"), "執務");
  expect(within(picker).getByRole("tabpanel").textContent).toContain(
    "絵がありません",
  );
  await fireEvent.click(stockTab(picker, "depot"));
  await within(picker).findByRole("button", { name: "執務室" });
  expect(pictureNames(picker)).toEqual(["執務室"]);
  await fill(within(picker).getByRole("searchbox"), "");

  // one under the depot tab, one under the label's: both go in, in the order they were marked
  await fireEvent.click(office());
  await fireEvent.click(stockTab(picker, "同ラベル"));
  await fireEvent.click(
    await within(picker).findByRole("button", { name: "猫の絵" }),
  );
  expect(catButton().textContent?.trim()).toBe("2");
  await fireEvent.click(stockTab(picker, "depot"));
  await waitFor(() =>
    expect(office().getAttribute("aria-pressed")).toBe("true"),
  );
  await fireEvent.click(
    within(picker).getByRole("button", { name: "2 枚を入れる" }),
  );
  await closed("設定画を選ぶ");
  expect(shown("設定画 1")).toBe("/api/depot/thumb/threejs/office.png");
  expect(shown("設定画 2")).toBe("/api/depot/thumb/threejs/cat.png");
});
