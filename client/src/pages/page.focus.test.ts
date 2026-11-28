// Where the focus goes as the windows of the page are opened, used and closed (the windows of
// a picture and the question about deleting), and as pictures are handed to a slot: chosen,
// pasted, dropped or taken off. In jsdom, on the stand-in for the desk; keys are pressed as the
// browser does (page.ts `press`), and a press of the mouse focuses what it presses (`click`).
import {
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { fakeDesk, sample, type Desk } from "../testing/desk";
import {
  cardOf,
  cards,
  chooseFiles,
  click,
  closed,
  detail,
  dialog,
  drop,
  fill,
  focusOn,
  jobMenuAct,
  make,
  made,
  opener,
  order,
  paste,
  pickKind,
  pickMode,
  png,
  poll,
  press,
  ready,
  shown,
  slot,
  stockTab,
  tab,
  unfold,
  words,
} from "../testing/page";

let desk: Desk;
/** The file each URL the page made stands for. */
let files: Map<string, File>;

beforeEach(() => {
  // the clock of the page stands still until a test moves it; what a test waits for (setTimeout) runs
  vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "Date"] });
  desk = fakeDesk();
  files = new Map();
  const url = URL.createObjectURL;
  URL.createObjectURL = (file: Blob | MediaSource) => {
    const made = url(file);
    files.set(made, file as File);
    return made;
  };
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  expect(desk.strays, "the page asked only what the desk answers").toEqual([]);
});

/** A PNG of 18x32, named `name`: told apart from the wide one of `png` by its shape. */
function tallPng(name = "tall.png"): File {
  const bytes = Uint8Array.from(
    atob(
      "iVBORw0KGgoAAAANSUhEUgAAABIAAAAgCAIAAACQHr+mAAAAHklEQVR42mM4UaFBBmIY1TaqbVTbqLZRbaPaBrM2AHIeKi7HUim1AAAAAElFTkSuQmCC",
    ),
    (letter) => letter.charCodeAt(0),
  );
  return new File([bytes], name, { type: "image/png" });
}

/** `count` wide PNG files. */
const pngs = (count: number) =>
  Array.from({ length: count }, (_, n) => png(`handed-${n}.png`));

const button = (within_: HTMLElement, name?: string | RegExp) =>
  within(within_).getByRole("button", name === undefined ? {} : { name });
const filesOf = (name: string) => button(dialog(name), "ファイルから");

/** The slots called exactly `name`, in their order. */
const slots = (name: string) => screen.getAllByRole("group", { name });
/** The empty slot after the reference pictures, where more go in. */
const empty = () => slots("設定画").at(-1)!;
/** Every slot of reference pictures, filled or not. */
const refSlots = () => screen.queryAllByRole("group", { name: /^設定画/ });

/** The name of the file the slot `name` shows. */
const fileIn = (name: string) => files.get(shown(name) ?? "")?.name;

/** Closes the window `name` without doing what it is for: by Escape, by its cross, by a press on the scrim beside it, or by its button やめる. */
async function closeBy(name: string, how: "Escape" | "×" | "scrim" | "やめる") {
  const window = dialog(name);
  if (how === "Escape") {
    await press("Escape");
  } else if (how === "×") {
    await click(button(window, "閉じる"));
  } else if (how === "scrim") {
    // the scrim lies beside the window, over the rest of the page
    await click(window.parentElement!.querySelector<HTMLElement>(".scrim")!);
  } else {
    await click(button(window, "やめる"));
  }
  await closed(name);
}

/** Presses `key` until what `target` finds has the focus. */
async function pressUntil(
  target: () => Element,
  key = "Tab",
  modifiers: { shiftKey?: boolean } = {},
) {
  for (let n = 0; n < 40; n += 1) {
    if (document.activeElement === target()) {
      return;
    }
    await press(key, modifiers);
  }
  expect(document.activeElement).toBe(target());
}

/** Picks the option of `select` that says `text`, as the browser does. */
async function pick(select: HTMLSelectElement, text: string) {
  select.focus();
  const option = [...select.options].find(
    (one) => one.textContent?.trim() === text,
  )!;
  option.selected = true;
  await fireEvent.change(select);
}

/** Adds a label through the window the "+" opens, of the kind `r18` says. */
async function addLabel(name: string, r18: boolean) {
  await click(await screen.findByRole("button", { name: "ラベルを足す" }));
  const adding = dialog("ラベルを足す");
  await fill(
    within(adding).getByRole("textbox", { name: "ラベルの名前" }),
    name,
  );
  await fireEvent.change(
    within(adding).getByRole("combobox", { name: "種類" }),
    {
      target: { value: String(r18) },
    },
  );
  await click(button(adding, "足す"));
  await closed("ラベルを足す");
}

it("the window of a picture gives the focus back to its slot, however it is closed", async () => {
  // other labels, for the tab of the window that shows another label's pictures
  for (const [name, r18] of [
    ["解説", false],
    ["長い名前のラベルを横に並べて確かめる", false],
    ["別室", true],
    ["下書き", false],
    ["保管", false],
  ] as const) {
    desk.label(name, r18);
  }
  await ready(desk);
  expect(await screen.findByRole("tab", { name: "保管" })).toBeTruthy();
  expect(tab("未分類").getAttribute("aria-selected")).toBe("true");
  const first = () => button(slot("開始画"));
  const more = () => button(slot("設定画"));
  // the window without tabs, and the one with them
  for (const [opener_, name] of [
    [first, "開始画を選ぶ"],
    [more, "設定画を選ぶ"],
  ] as const) {
    for (const how of ["Escape", "×", "scrim"] as const) {
      await click(opener_());
      await focusOn(() => filesOf(name));
      await closeBy(name, how);
      await focusOn(opener_);
    }
    // the filter written in first
    await click(opener_());
    await fill(within(dialog(name)).getByRole("searchbox"), "猫");
    await closeBy(name, "Escape");
    await focusOn(opener_);
  }

  // the tabs opened first, and another label chosen
  const refs = "設定画を選ぶ";
  await click(more());
  await click(stockTab(dialog(refs), "depot"));
  expect(
    await within(dialog(refs)).findByRole("button", { name: "執務室" }),
  ).toBeTruthy();
  await closeBy(refs, "Escape");
  await focusOn(more);
  await click(more());
  await click(stockTab(dialog(refs), "別ラベル"));
  await pick(
    within(dialog(refs)).getByRole("combobox", { name: "ラベル" }),
    "下書き",
  );
  await closeBy(refs, "×");
  await focusOn(more);
  await click(more());
  await click(stockTab(dialog(refs), "depot"));
  await click(stockTab(dialog(refs), "同ラベル"));
  await closeBy(refs, "scrim");
  await focusOn(more);
});

it("a picture that goes into a slot, from the window, from a file, pasted or dropped, or is taken off, leaves the focus on the slot", async () => {
  await ready(desk);
  await pickMode("本動画");
  const room = desk.info.max_refs;
  // one picture from the depot: the slot is the one that changes it now
  await click(button(slot("開始画")));
  await click(
    await within(dialog("開始画を選ぶ")).findByRole("button", {
      name: "執務室",
    }),
  );
  await closed("開始画を選ぶ");
  await focusOn(() => button(slot("開始画"), "開始画を替える"));

  // one from a file: on the slot while the file is chosen, and after
  const last = () => slot("終了画");
  await click(button(last()));
  await click(filesOf("終了画を選ぶ"));
  await closed("終了画を選ぶ");
  await focusOn(() => button(last()));
  await chooseFiles([png("last.png")]);
  await focusOn(() => button(last(), "終了画を替える"));
  // taken off again: the slot, empty
  await click(button(last(), "終了画を外す"));
  await waitFor(() =>
    expect(within(last()).getAllByRole("button")).toHaveLength(1),
  );
  await focusOn(() => button(last()));

  // reference pictures put in together: the empty slot after them, where more go in
  await click(button(empty()));
  await click(stockTab(dialog("設定画を選ぶ"), "depot"));
  await click(
    await within(dialog("設定画を選ぶ")).findByRole("button", {
      name: "執務室",
    }),
  );
  await click(button(dialog("設定画を選ぶ"), "1 枚を入れる"));
  await closed("設定画を選ぶ");
  expect(slots("設定画")).toHaveLength(2);
  await focusOn(() => button(empty(), "設定画"));
  // the last places filled: the first of the pictures that went in (files fill all places but
  // two first: the desk takes `max_refs` reference pictures)
  expect(paste(pngs(room - 3), button(empty()))).toBe(true);
  await waitFor(() => expect(refSlots()).toHaveLength(room - 1));
  await click(button(empty()));
  await click(stockTab(dialog("設定画を選ぶ"), "depot"));
  const refs = dialog("設定画を選ぶ");
  await click(await within(refs).findByRole("button", { name: "執務室" }));
  await click(button(refs, "threejs/other.png"));
  await click(button(refs, "2 枚を入れる"));
  await closed("設定画を選ぶ");
  expect(refSlots()).toHaveLength(room);
  const at = room - 1;
  await focusOn(() => button(slot(`設定画 ${at}`), `設定画 ${at}を替える`));

  // one taken off: the same place, on the picture that takes it, or the empty slot after them
  const off = () => button(slot(`設定画 ${at}`), `設定画 ${at}を外す`);
  await click(off());
  await waitFor(() => expect(refSlots()).toHaveLength(room));
  await focusOn(off);
  await click(off());
  await focusOn(() => button(empty(), "設定画"));

  // the last place filled from a file: the picture that went in
  await click(button(empty()));
  await click(stockTab(dialog("設定画を選ぶ"), "depot"));
  await click(
    await within(dialog("設定画を選ぶ")).findByRole("button", {
      name: "執務室",
    }),
  );
  await click(filesOf("設定画を選ぶ"));
  await chooseFiles([png("third.png")]);
  await waitFor(() => expect(refSlots()).toHaveLength(room));
  await focusOn(() => button(slot(`設定画 ${at}`), `設定画 ${at}を替える`));

  // a filled one changed: the same slot
  await click(button(slot("設定画 1"), "設定画 1を替える"));
  await click(stockTab(dialog("設定画を選ぶ"), "depot"));
  await click(
    await within(dialog("設定画を選ぶ")).findByRole("button", {
      name: "threejs/other.png",
    }),
  );
  await closed("設定画を選ぶ");
  await focusOn(() => button(slot("設定画 1"), "設定画 1を替える"));

  // a file pasted onto the empty slot that has the focus: the slot, filled
  button(last()).focus();
  paste([png()]);
  await focusOn(() => button(last(), "終了画を替える"));
  // one dropped onto it: the same
  const firstSlot = () => slot("開始画");
  await click(button(firstSlot(), "開始画を外す"));
  await focusOn(() => button(firstSlot()));
  drop(firstSlot(), [png()]);
  await focusOn(() => button(firstSlot(), "開始画を替える"));
  // reference pictures pasted onto the empty slot after them that fill the last place: the
  // first that went in; what had no place is told
  await click(button(slot(`設定画 ${room}`), `設定画 ${room}を外す`));
  await focusOn(() => button(empty(), "設定画"));
  paste(pngs(2), button(empty()));
  await waitFor(() => expect(refSlots()).toHaveLength(room));
  await focusOn(() => button(slot(`設定画 ${room}`), `設定画 ${room}を替える`));
  expect(screen.getByText(/1 枚は入れませんでした/)).toBeTruthy();
  // dropped where another has the focus: it keeps it
  await click(button(last(), "終了画を外す"));
  words().focus();
  drop(last(), [png()]);
  await waitFor(() => expect(button(last(), "終了画を替える")).toBeTruthy());
  expect(document.activeElement).toBe(words());
});

it("pictures pasted while the window of a slot is open go in as files chosen from it do; words go into its filter", async () => {
  await ready(desk);
  const room = desk.info.max_refs;

  // the picture a video begins with, and the one a still changes
  await click(button(slot("開始画")));
  await focusOn(() => filesOf("開始画を選ぶ"));
  expect(paste([png("wide.png")], filesOf("開始画を選ぶ"))).toBe(true);
  await closed("開始画を選ぶ");
  expect(shown("開始画")).toMatch(/^blob:/);
  await focusOn(() => button(slot("開始画"), "開始画を替える"));

  await pickKind("静止画");
  await click(button(slot("元画像"), "元画像を替える"));
  paste([tallPng()], filesOf("元画像を選ぶ"));
  await closed("元画像を選ぶ");
  expect(fileIn("元画像")).toBe("tall.png");
  await focusOn(() => button(slot("元画像"), "元画像を替える"));
  await pickMode("本動画");

  // reference pictures: those marked go in first, then the one pasted
  await click(button(empty()));
  await click(stockTab(dialog("設定画を選ぶ"), "depot"));
  const office = await within(dialog("設定画を選ぶ")).findByRole("button", {
    name: "執務室",
  });
  await click(office);
  await focusOn(() => office);
  expect(paste([png()], office)).toBe(true);
  await closed("設定画を選ぶ");
  expect(shown("設定画 1")).toBe("/api/depot/thumb/threejs/office.png");
  expect(shown("設定画 2")).toMatch(/^blob:/);
  // a place is left: the empty slot after them, where more go in
  await focusOn(() => button(empty(), "設定画"));

  // more pictures than there is room for: as many go in as fit, and the rest is told
  await click(button(slot("設定画 2"), "設定画 2を外す"));
  await click(button(empty()));
  paste(pngs(room), filesOf("設定画を選ぶ"));
  await closed("設定画を選ぶ");
  await waitFor(() => expect(refSlots()).toHaveLength(room));
  expect(document.querySelector(".problem")?.textContent?.trim()).toBe(
    `設定画は ${room} 枚までです（1 枚は入れませんでした）`,
  );
  // the last places filled: the first of the pictures that went in
  await focusOn(() => button(slot("設定画 2"), "設定画 2を替える"));

  // where one picture goes in, the first of those pasted
  await click(button(slot("設定画 1"), "設定画 1を替える"));
  paste([tallPng(), png()], filesOf("設定画を選ぶ"));
  await closed("設定画を選ぶ");
  expect(refSlots()).toHaveLength(room);
  expect(fileIn("設定画 1")).toBe("tall.png");
  await focusOn(() => button(slot("設定画 1"), "設定画 1を替える"));

  // words go into the filter, and the window stays; a picture with words goes in
  await click(button(slot("終了画")));
  const filter = within(dialog("終了画を選ぶ")).getByRole("searchbox");
  filter.focus();
  // words alone are not the page's: the browser puts them into the filter, as the keys do
  expect(paste([], filter)).toBe(false);
  await fill(filter, "執務室");
  expect((filter as HTMLInputElement).value).toBe("執務室");
  expect(
    await within(dialog("終了画を選ぶ")).findByRole("button", {
      name: "執務室",
    }),
  ).toBeTruthy();
  expect(
    within(dialog("終了画を選ぶ")).queryByRole("button", {
      name: "threejs/other.png",
    }),
  ).toBeNull();
  expect(shown("終了画")).toBeNull();
  // a picture copied from a page comes with words: the picture goes in
  expect(paste([png()], filter)).toBe(true);
  await closed("終了画を選ぶ");
  expect(shown("終了画")).toMatch(/^blob:/);
  await focusOn(() => button(slot("終了画"), "終了画を替える"));

  // a picture that is gone is chosen again by a paste, and the order is made
  await fill(words(), "執務室の猫");
  await click(button(slot("開始画"), "開始画を替える"));
  await click(
    await within(dialog("開始画を選ぶ")).findByRole("button", {
      name: "執務室",
    }),
  );
  await closed("開始画を選ぶ");
  // the depot loses it before the order is made: the desk refuses the order
  desk.fails("POST /api/jobs", sample("refused.gone-first"));
  await fireEvent.click(make());
  const again = await within(slot("開始画")).findByRole("button", {
    name: "開始画を選び直す",
  });
  expect(again.textContent).toContain("無くなりました");
  desk.mends("POST /api/jobs");

  await click(again);
  expect(paste([png("again.png")], filesOf("開始画を選ぶ"))).toBe(true);
  await closed("開始画を選ぶ");
  expect(shown("開始画")).toMatch(/^blob:/);
  await focusOn(() => button(slot("開始画"), "開始画を替える"));
  const job = await order(desk, "執務室の猫");
  await waitFor(() => expect(cards()).toHaveLength(1));
  desk.becomes(job.id, "done");
  await poll();
  await waitFor(() =>
    expect(cardOf("執務室の猫").getAttribute("data-phase")).toBe("done"),
  );
  expect(document.querySelector(".problem")).toBeNull();

  // under an R18 tab the picture goes into the form of that tab
  await addLabel("別室", true);
  await waitFor(() =>
    expect(tab("別室 R18").getAttribute("aria-selected")).toBe("true"),
  );
  expect(shown("開始画")).toBeNull();
  await click(button(slot("開始画")));
  paste([tallPng()], filesOf("開始画を選ぶ"));
  await closed("開始画を選ぶ");
  expect(fileIn("開始画")).toBe("tall.png");
  await click(tab("未分類"));
  await waitFor(() => expect(fileIn("開始画")).toBe("again.png"));
  await click(tab("別室 R18"));
  await waitFor(() => expect(fileIn("開始画")).toBe("tall.png"));
});

it("the question about deleting gives the focus back to its bin; a card that goes hands it on to the card in its place, or to the words", async () => {
  for (const text of ["一本目", "二本目", "三本目"]) {
    desk.has(text);
  }
  // a label to put a video under
  desk.label("解説");
  await ready(desk);
  await waitFor(() =>
    expect(
      cards().flatMap((card) => [...card.querySelectorAll("video")]),
    ).toHaveLength(3),
  );
  expect(tab("解説")).toBeTruthy();
  const asked = "動画を消す";
  const moreBtn = () => button(detail(), "この仕事のメニュー");

  // given up in every way: the job menu button that opened the modal
  await unfold(cards()[0]);
  for (const how of ["Escape", "やめる", "scrim"] as const) {
    await jobMenuAct(detail(), "この仕事を丸ごと消す");
    await focusOn(() => button(dialog(asked), "やめる"));
    await closeBy(asked, how);
    await focusOn(moreBtn);
  }
  expect(cards()).toHaveLength(3);

  // deleted: the row of the card that takes its place
  await jobMenuAct(detail(), "この仕事を丸ごと消す");
  await click(button(dialog(asked), "消す"));
  await waitFor(() => expect(cards()).toHaveLength(2));
  expect(cards()[0].textContent).toContain("二本目");
  await focusOn(() => opener(cards()[0]));

  // put under another label: the same
  await unfold(cards()[0]);
  await jobMenuAct(detail(), "ラベルを移す");
  await click(button(dialog("ラベルを移す"), "解説"));
  await waitFor(() => expect(cards()).toHaveLength(1));
  await focusOn(() => opener(cards()[0]));

  // the last card: the words of the form
  await unfold(cards()[0]);
  await jobMenuAct(detail(), "この仕事を丸ごと消す");
  await click(button(dialog(asked), "消す"));
  await waitFor(() => expect(cards()).toHaveLength(0));
  await focusOn(words);
});

it("the windows of pictures and of deleting are opened, used and closed with the keyboard alone, and the focus goes on", async () => {
  for (const text of ["猫が窓の外を見る", "りんごが机の上で転がる"]) {
    desk.has(text);
  }
  await ready(desk);
  await pickMode("本動画");
  await waitFor(() =>
    expect(
      cards().flatMap((card) => [...card.querySelectorAll("video")]),
    ).toHaveLength(2),
  );
  // the file dialog the browser opens when the page presses its file input
  const input = screen.getByLabelText<HTMLInputElement>("絵のファイル");
  const fileDialogs = vi.spyOn(input, "click");
  words().focus();

  // the window of the first frame: closed after the filter, then a picture chosen
  const first = () => button(slot("開始画"));
  await pressUntil(first);
  await press("Enter");
  await focusOn(() => filesOf("開始画を選ぶ"));
  await press("Tab");
  await fill(document.activeElement as HTMLElement, "執務");
  await press("Escape");
  await closed("開始画を選ぶ");
  await focusOn(first);
  await press("Enter");
  await within(dialog("開始画を選ぶ")).findByRole("button", { name: "執務室" });
  await pressUntil(() => button(dialog("開始画を選ぶ"), "執務室"));
  await press("Enter");
  await closed("開始画を選ぶ");
  await focusOn(() => button(slot("開始画"), "開始画を替える"));

  // the window of the last frame: closed by its cross, then a file chosen
  const last = () => button(slot("終了画"));
  await pressUntil(last);
  await press("Enter");
  await focusOn(() => filesOf("終了画を選ぶ"));
  await pressUntil(() => button(dialog("終了画を選ぶ"), "閉じる"), "Tab", {
    shiftKey: true,
  });
  await press("Enter");
  await closed("終了画を選ぶ");
  await focusOn(last);
  await press("Enter");
  await focusOn(() => filesOf("終了画を選ぶ"));
  await press("Enter");
  await waitFor(() => expect(fileDialogs).toHaveBeenCalledTimes(1));
  await chooseFiles([png("last.png")]);
  await focusOn(() => button(slot("終了画"), "終了画を替える"));

  // the window of reference pictures: closed after the tabs, then pictures put in
  const refs = "設定画を選ぶ";
  const emptyRef = () => button(slot("設定画"));
  await pressUntil(emptyRef);
  await press("Enter");
  await focusOn(() => filesOf(refs));
  await press("Tab", { shiftKey: true });
  await focusOn(() => stockTab(dialog(refs), "同ラベル"));
  await press("ArrowLeft");
  await focusOn(() => stockTab(dialog(refs), "depot"));
  await press("Escape");
  await closed(refs);
  await focusOn(emptyRef);
  await press("Enter");
  await focusOn(() => filesOf(refs));
  await press("Tab", { shiftKey: true });
  await press("ArrowLeft");
  await within(dialog(refs)).findByRole("button", { name: "執務室" });
  await pressUntil(() => button(dialog(refs), "執務室"));
  await press(" ");
  await pressUntil(() => button(dialog(refs), "1 枚を入れる"), "Tab", {
    shiftKey: true,
  });
  await press("Enter");
  await closed(refs);
  expect(slots("設定画")).toHaveLength(2);
  await focusOn(() => button(slots("設定画").at(-1)!));

  // the question about deleting (via header ⋯ menu): given up, then the job deleted
  const asked = "動画を消す";
  const moreBtn = () => button(detail(), "この仕事のメニュー");
  const openDeleteByKeys = async () => {
    await press("Enter"); // open ⋯ menu
    await press("End"); // jump to この仕事を丸ごと消す
    await press("Enter"); // open confirmation dialog
  };
  await pressUntil(() => opener(cards()[0]));
  await press("Enter");
  expect(opener(cards()[0]).getAttribute("aria-current")).toBe("true");
  await pressUntil(moreBtn, "Tab", { shiftKey: true });
  await openDeleteByKeys();
  await focusOn(() => button(dialog(asked), "やめる"));
  await press("Escape");
  await closed(asked);
  await focusOn(moreBtn);
  await openDeleteByKeys();
  await focusOn(() => button(dialog(asked), "やめる"));
  await press("Enter");
  await closed(asked);
  await focusOn(moreBtn);
  await openDeleteByKeys();
  await focusOn(() => button(dialog(asked), "やめる"));
  await press("Tab");
  await focusOn(() => button(dialog(asked), "消す"));
  await press("Enter");
  await waitFor(() => expect(cards()).toHaveLength(1));
  await focusOn(() => opener(cards()[0]));

  // the last card: the words
  await press("Enter");
  await pressUntil(moreBtn, "Tab", { shiftKey: true });
  await openDeleteByKeys();
  await focusOn(() => button(dialog(asked), "やめる"));
  await press("Tab");
  await press("Enter");
  await waitFor(() => expect(cards()).toHaveLength(0));
  await focusOn(words);
});

it("a label deleted from the menu of its tab, with the mouse or the keys, hands the focus on to the open tab", async () => {
  await ready(desk);
  for (const keys of [false, true]) {
    await addLabel("棚", false);
    await click(tab("未分類"));
    await waitFor(() =>
      expect(tab("未分類").getAttribute("aria-selected")).toBe("true"),
    );
    if (keys) {
      tab("棚").focus();
      await press("ContextMenu");
      await waitFor(() => expect(screen.queryByRole("menu")).not.toBeNull());
      const item = within(screen.getByRole("menu")).getByRole("menuitem", {
        name: "消す",
      });
      item.focus();
      await press("Enter");
    } else {
      await fireEvent.contextMenu(tab("棚"));
      await waitFor(() => expect(screen.queryByRole("menu")).not.toBeNull());
      await click(
        within(screen.getByRole("menu")).getByRole("menuitem", {
          name: "消す",
        }),
      );
    }
    await waitFor(() =>
      expect(screen.queryByRole("tab", { name: "棚" })).toBeNull(),
    );
    await focusOn(() => tab("未分類"));
  }
});

it("an export put away hands the focus on to the first job of the list, or to the words", async () => {
  await ready(desk);
  const job = await order(desk, "猫が窓の外を見る");
  await made(desk, job.id);
  desk.exported("default", "done");
  // read now and then while nothing is under way
  await vi.advanceTimersByTimeAsync(10 * 1500);
  const put = () => screen.getByRole("group", { name: "depot への書き出し" });
  await waitFor(() => expect(put()).toBeTruthy());
  await click(within(put()).getByRole("button", { name: "閉じる" }));
  await waitFor(() =>
    expect(
      screen.queryByRole("group", { name: "depot への書き出し" }),
    ).toBeNull(),
  );
  await focusOn(() => opener(cards()[0]));
});
