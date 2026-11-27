// The phrases a label keeps for its stills: called up on a row of the form from the row's
// menu, registered from it, and tidied in a window. In jsdom, on the stand-in for the desk;
// where the desk keeps them (the R18 zone) is tests/desk.rs's.
import {
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { fakeDesk, type Desk } from "../testing/desk";
import {
  click,
  dialog,
  fill,
  focusOn,
  pickKind,
  press,
  ready,
  rowTexts,
  rowWords,
  tab,
} from "../testing/page";

let desk: Desk;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "Date"] });
  desk = fakeDesk();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  expect(desk.strays, "the page asked only what the desk answers").toEqual([]);
});

/** The button of row `n` (from 1) that opens its menu of phrases. */
const phrasesOf = (n: number) =>
  screen.getByRole("button", { name: `${n} 行目の頻出命令` });
/** The menu of phrases of row `n`, open. */
const menuOf = (n: number) =>
  screen.getByRole("menu", { name: `${n} 行目の頻出命令` });
/** What the open menu of row `n` offers, by the names of its items. */
const offered = (n: number) =>
  within(menuOf(n))
    .getAllByRole("menuitem")
    .map((item) =>
      [...item.childNodes]
        .filter((one) => one.nodeType === Node.TEXT_NODE)
        .map((one) => one.textContent)
        .join("")
        .trim(),
    );
/** Opens the menu of row `n` and chooses the item called `name`. */
async function choose(n: number, name: string) {
  await click(phrasesOf(n));
  await fireEvent.click(within(menuOf(n)).getByRole("menuitem", { name }));
}
/** What the page asked of the phrases of label `label`, by method and body. */
const changes = (label: string) =>
  desk.asked
    .filter((one) => one.path.startsWith(`/api/labels/${label}/phrases`))
    .filter((one) => one.method !== "GET")
    .map((one) => [
      one.method,
      one.path.split("/").slice(5).join("/"),
      one.body,
    ]);

/** A still's form, with the phrases of the default label read. */
async function stillForm() {
  await ready(desk);
  await pickKind("静止画");
  await waitFor(() =>
    expect(
      desk.asked.some((one) => one.path === "/api/labels/default/phrases"),
    ).toBe(true),
  );
}

it("a phrase chosen from a row's menu goes into the row while it says nothing, else into a new row just below it", async () => {
  desk.keeps("default", ["白", "背景を白にする"], ["", "線を太くする"]);
  await stillForm();
  await choose(1, "白");
  expect(rowTexts()).toEqual(["背景を白にする", ""]);
  await focusOn(() => rowWords(1));
  // a row that says something keeps it: the phrase goes into a new row below
  await choose(1, "線を太くする");
  expect(rowTexts()).toEqual(["背景を白にする", "線を太くする", ""]);
  await focusOn(() => rowWords(2));
  await choose(1, "白");
  expect(rowTexts()).toEqual([
    "背景を白にする",
    "背景を白にする",
    "線を太くする",
    "",
  ]);
  // the empty row at the end takes it as it is
  await choose(4, "白");
  expect(rowTexts()).toHaveLength(5);
  // words called up are written as any other
  await fill(rowWords(2), "背景を薄い灰色にする");
  expect(rowTexts()[1]).toBe("背景を薄い灰色にする");
  expect(desk.phrases.get("default")?.map((one) => one.text)).toEqual([
    "背景を白にする",
    "線を太くする",
  ]);
});

it("頻出命令に登録 registers the words of a row under the open tab's label, and the menu offers it", async () => {
  await stillForm();
  // a label without phrases: to tidy them, and to register the words of a row that has some
  await click(phrasesOf(1));
  expect(offered(1)).toEqual(["頻出命令を整理"]);
  await press("Escape");
  await focusOn(() => phrasesOf(1));
  await fill(rowWords(1), "  背景を白にする ");
  await click(phrasesOf(1));
  expect(offered(1)).toEqual(["頻出命令に登録", "頻出命令を整理"]);
  await fireEvent.click(
    within(menuOf(1)).getByRole("menuitem", { name: "頻出命令に登録" }),
  );
  const asking = dialog("頻出命令に登録");
  expect(asking.textContent).toContain("背景を白にする");
  const name = within(asking).getByRole("textbox", { name: "呼び名" });
  await focusOn(() => name);
  await fill(name, "白");
  await click(within(asking).getByRole("button", { name: "登録" }));
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "頻出命令に登録" })).toBeNull(),
  );
  expect(changes("default")).toEqual([
    ["POST", "", { name: "白", text: "背景を白にする" }],
  ]);
  await focusOn(() => phrasesOf(1));
  await click(phrasesOf(1));
  // registered once: the same words cannot be registered again
  expect(offered(1)).toEqual(["白", "頻出命令に登録", "頻出命令を整理"]);
  const again = within(menuOf(1)).getByRole("menuitem", {
    name: /頻出命令に登録/,
  });
  expect(again.getAttribute("aria-disabled")).toBe("true");
  expect(again.textContent).toContain("登録してあります");
});

it("the window that tidies the phrases changes, removes and puts them in order", async () => {
  desk.keeps(
    "default",
    ["白", "背景を白にする"],
    ["", "線を太くする"],
    ["影", "影を消す"],
  );
  await stillForm();
  const [white, lines, shadow] = desk.phrases.get("default")!;
  await choose(1, "頻出命令を整理");
  const window = dialog("頻出命令を整理");
  const name = within(window).getByRole("textbox", { name: "2 番目の呼び名" });
  await fill(name, "線");
  await fireEvent.change(name);
  const words = within(window).getByRole("textbox", { name: "1 番目の文" });
  await fill(words, "背景を薄い灰色にする");
  await fireEvent.change(words);
  await click(within(window).getByRole("button", { name: "1 番目を下へ" }));
  await waitFor(() =>
    expect(
      within(window).getByRole<HTMLInputElement>("textbox", {
        name: "1 番目の呼び名",
      }).value,
    ).toBe("線"),
  );
  // the focus goes along with the phrase it moved
  await focusOn(() =>
    within(window).getByRole("button", { name: "2 番目を下へ" }),
  );
  await click(within(window).getByRole("button", { name: "3 番目を消す" }));
  await waitFor(() =>
    expect(within(window).queryByRole("textbox", { name: "3 番目の文" })).toBe(
      null,
    ),
  );
  await focusOn(() =>
    within(window).getByRole("button", { name: "2 番目を消す" }),
  );
  expect(changes("default")).toEqual([
    ["PATCH", lines.id, { name: "線" }],
    ["PATCH", white.id, { text: "背景を薄い灰色にする" }],
    ["PUT", "order", { phrases: [lines.id, white.id, shadow.id] }],
    ["DELETE", shadow.id, undefined],
  ]);
  await press("Escape");
  await focusOn(() => phrasesOf(1));
  await click(phrasesOf(1));
  expect(offered(1)).toEqual(["線", "白", "頻出命令を整理"]);
});

it("the menu offers the phrases of the open tab's label, and of no other", async () => {
  desk.keeps("default", ["白", "背景を白にする"]);
  const night = desk.label("別室", true);
  desk.keeps(night.id, ["線", "線を太くする"]);
  await stillForm();
  await click(phrasesOf(1));
  expect(offered(1)).toEqual(["白", "頻出命令を整理"]);
  await press("Escape");
  await click(tab("別室 R18"));
  // the R18 tab keeps a form of its own
  await pickKind("静止画");
  await waitFor(async () => {
    await click(phrasesOf(1));
    expect(offered(1)).toEqual(["線", "頻出命令を整理"]);
  });
  await press("Escape");
  await click(tab("未分類"));
  await click(phrasesOf(1));
  expect(offered(1)).toEqual(["白", "頻出命令を整理"]);
  expect(
    desk.asked
      .filter((one) => one.path.endsWith("/phrases"))
      .map((one) => one.path),
  ).toEqual([
    "/api/labels/default/phrases",
    `/api/labels/${night.id}/phrases`,
    "/api/labels/default/phrases",
  ]);
});

it("phrases are called up and registered with the keyboard alone", async () => {
  desk.keeps("default", ["白", "背景を白にする"], ["", "線を太くする"]);
  await stillForm();
  phrasesOf(1).focus();
  await press("Enter");
  await focusOn(() => within(menuOf(1)).getAllByRole("menuitem")[0]);
  await press("ArrowDown");
  await press("Enter");
  expect(rowTexts()).toEqual(["線を太くする", ""]);
  await focusOn(() => rowWords(1));

  await fill(rowWords(2), "影を消す");
  phrasesOf(2).focus();
  await press("Enter");
  await press("End");
  await press("ArrowUp");
  await press("Enter");
  const asking = dialog("頻出命令に登録");
  await focusOn(() => within(asking).getByRole("textbox", { name: "呼び名" }));
  await press("Tab");
  await focusOn(() => within(asking).getByRole("button", { name: "登録" }));
  await press("Enter");
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "頻出命令に登録" })).toBeNull(),
  );
  await focusOn(() => phrasesOf(2));
  expect(changes("default")).toEqual([
    ["POST", "", { name: "", text: "影を消す" }],
  ]);
});
