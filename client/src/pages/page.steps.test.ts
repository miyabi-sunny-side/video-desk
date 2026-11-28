// A still ordered in steps: the rows of the form, one thing to do in each with its own
// reference pictures, and the card of such a still. In jsdom, on the stand-in for the desk;
// what the desk makes of the steps (the LLM, one graph, the pictures on the way) is
// tests/desk.rs's.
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
  addRef,
  chooseFiles,
  fill,
  jobMenuAct,
  make,
  made,
  orders,
  pickKind,
  png,
  press,
  ready,
  refsInto,
  rowPictures,
  rowTexts,
  rowWords,
  send,
  toWorkbench,
  unfold,
  words,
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

/** The fields of an order that tell its rows, in their order: the words and the pictures by the names of their files. */
const rowsOf = (form: FormData) =>
  [...form.entries()]
    .filter(([name]) => ["instruction", "step", "ref"].includes(name))
    .map(([name, value]) => [
      name,
      value instanceof File ? value.name : String(value),
    ]);
/** The grip of row `n` (from 1). */
const gripOf = (n: number) =>
  screen.getByRole("button", { name: `${n} 行目を動かす` });

/** Writes three rows, the second with a reference picture of its own. */
async function threeRows() {
  await ready(desk);
  await pickKind("静止画");
  await fill(rowWords(1), "猫の毛を白くする");
  await fill(rowWords(2), "帽子をかぶせる");
  await refsInto(2, [png("hat.png")]);
  await fill(rowWords(3), "背景を夜にする");
}

it("a row grows below the last once something is written in it, and an order of three rows sends three steps", async () => {
  await ready(desk);
  await pickKind("静止画");
  expect(rowTexts()).toEqual([""]);
  await fill(rowWords(1), "猫の毛を白くする");
  expect(rowTexts()).toEqual(["猫の毛を白くする", ""]);
  await fill(rowWords(2), "帽子をかぶせる");
  expect(rowTexts()).toEqual(["猫の毛を白くする", "帽子をかぶせる", ""]);
  // the row that grew last is the empty one at the end: an empty row grows none
  await fill(rowWords(2), "");
  expect(rowTexts()).toEqual(["猫の毛を白くする", ""]);
  await fill(rowWords(2), "帽子をかぶせる");
  await refsInto(2, [png("hat.png")]);
  await fill(rowWords(3), "背景を夜にする");
  expect(rowPictures(2)).toHaveLength(1);
  expect(rowPictures(1)).toEqual([]);
  const job = await send(desk);
  expect(rowsOf(orders(desk).at(-1)!)).toEqual([
    ["instruction", "猫の毛を白くする"],
    ["step", "帽子をかぶせる"],
    ["ref", "hat.png"],
    ["step", "背景を夜にする"],
  ]);
  expect(desk.jobs[0].steps?.map((step) => step.instruction)).toEqual([
    "帽子をかぶせる",
    "背景を夜にする",
  ]);

  // one row: as a still was always ordered
  await made(desk, job.id, "still");
  await toWorkbench();
  for (const n of [3, 2]) {
    await fill(rowWords(n), "");
  }
  await fireEvent.click(
    screen.getByRole("button", { name: "2 行目の設定画 1を外す" }),
  );
  // once the focus leaves the rows, the rows that say nothing go but the last
  rowWords(1).focus();
  make().focus();
  await waitFor(() => expect(rowTexts()).toEqual(["猫の毛を白くする", ""]));
  await send(desk);
  expect(rowsOf(orders(desk).at(-1)!)).toEqual([
    ["instruction", "猫の毛を白くする"],
  ]);
});

it("a row of pictures alone stays in the form but is not sent, and an order whose rows all say nothing is refused", async () => {
  await ready(desk);
  await pickKind("静止画");
  await fill(rowWords(1), "猫の毛を白くする");
  // the picture comes before the words: the row stays once the focus has left the rows
  await refsInto(2, [png("hat.png")]);
  rowWords(1).focus();
  make().focus();
  await waitFor(() => expect(rowTexts()).toEqual(["猫の毛を白くする", ""]));
  expect(rowPictures(2)).toHaveLength(1);
  await fill(rowWords(2), "帽子をかぶせる");
  await fill(rowWords(3), "背景を夜にする");
  // its words taken back: the row of pictures alone between two is not sent
  await fill(rowWords(2), " ");
  await send(desk);
  expect(rowsOf(orders(desk).at(-1)!)).toEqual([
    ["instruction", "猫の毛を白くする"],
    ["step", "背景を夜にする"],
  ]);

  // no row says anything: the order goes without a picture, and the desk refuses it
  await toWorkbench();
  for (const n of [1, 3]) {
    await fill(rowWords(n), "");
  }
  desk.fails("POST /api/jobs", sample("refused"));
  await fireEvent.click(make());
  await waitFor(() =>
    expect(screen.getByRole("alert").textContent).toBe(
      "どんな絵にするかを書いてください",
    ),
  );
  expect(rowsOf(orders(desk).at(-1)!)).toEqual([["instruction", ""]]);
  expect(desk.jobs).toHaveLength(1);
  expect(rowPictures(2), "the form keeps the picture").toHaveLength(1);
});

it("rows change places with their pictures, and the order follows", async () => {
  await threeRows();
  // the second row goes up: it is the first now, and its picture goes with it
  gripOf(2).focus();
  await press("ArrowUp");
  expect(rowTexts()).toEqual([
    "帽子をかぶせる",
    "猫の毛を白くする",
    "背景を夜にする",
    "",
  ]);
  expect(rowPictures(1)).toHaveLength(1);
  expect(rowPictures(2)).toEqual([]);
  expect(document.activeElement, "the grip goes with its row").toBe(gripOf(1));
  await press("ArrowUp");
  expect(rowTexts()[0], "nothing is before the first").toBe("帽子をかぶせる");
  // the empty row at the end is no row to move past
  gripOf(3).focus();
  await press("ArrowDown");
  expect(rowTexts()[2]).toBe("背景を夜にする");
  await send(desk);
  expect(rowsOf(orders(desk).at(-1)!)).toEqual([
    ["instruction", "帽子をかぶせる"],
    ["ref", "hat.png"],
    ["step", "猫の毛を白くする"],
    ["step", "背景を夜にする"],
  ]);
});

it("a row takes pictures from the picture window, dropped and pasted, and lets them go one by one", async () => {
  await ready(desk);
  await pickKind("静止画");
  await fill(rowWords(1), "猫の毛を白くする");
  await fireEvent.click(addRef(2));
  const picker = screen.getByRole("dialog", { name: "設定画を選ぶ" });
  await fireEvent.click(
    within(picker).getByRole("button", { name: "ファイルから" }),
  );
  await chooseFiles([png("a.png"), png("b.png")]);
  await waitFor(() => expect(rowPictures(2)).toHaveLength(2));
  // the row of pictures alone is a row: no other grows after it until it says something
  expect(rowTexts()).toEqual(["猫の毛を白くする", ""]);
  await waitFor(() => expect(document.activeElement).toBe(addRef(2)));
  const row = addRef(1).closest("li")!;
  await fireEvent.drop(row, {
    dataTransfer: { files: [png("c.png")], types: ["Files"] },
  });
  expect(rowPictures(1)).toHaveLength(1);
  // taken off: the focus goes to the picture that took its place, else to the row's button
  const off = (name: string) =>
    screen.getByRole("button", { name: `${name}を外す` });
  off("2 行目の設定画 1").focus();
  await fireEvent.click(off("2 行目の設定画 1"));
  expect(rowPictures(2)).toHaveLength(1);
  await waitFor(() =>
    expect(document.activeElement).toBe(off("2 行目の設定画 1")),
  );
  await fireEvent.click(off("2 行目の設定画 1"));
  expect(rowPictures(2)).toEqual([]);
  await waitFor(() => expect(document.activeElement).toBe(addRef(2)));
});

it("the pencil puts every row back, and the rows wait while the form orders a video", async () => {
  await ready(desk);
  await fill(words(), "動画の下書き");
  await pickKind("静止画");
  await fill(rowWords(1), "猫の毛を白くする");
  await fill(rowWords(2), "帽子をかぶせる");
  await refsInto(2, [png("hat.png")]);
  await fill(rowWords(3), "背景を夜にする");
  const job = await send(desk);
  await made(desk, job.id, "still");
  // video and still drafts stay independent: switching to video restores video's own draft
  await toWorkbench();
  await pickKind("動画");
  expect((words() as HTMLTextAreaElement).value).toBe("動画の下書き");
  expect(screen.queryByRole("textbox", { name: "2 行目" })).toBeNull();
  await pickKind("静止画");
  expect(rowTexts()).toEqual([
    "猫の毛を白くする",
    "帽子をかぶせる",
    "背景を夜にする",
    "",
  ]);
  expect(rowPictures(2)).toHaveLength(1);

  // the form is emptied, and the pencil brings the three rows back with copies of the pictures
  for (const n of [3, 2, 1]) {
    await fill(rowWords(n), "");
  }
  const card = document.getElementById(`job-${job.id}`)!;
  const panel = await unfold(card);
  await jobMenuAct(panel, "条件を丸ごと読み込む");
  await waitFor(() =>
    expect(rowTexts()).toEqual([
      "猫の毛を白くする",
      "帽子をかぶせる",
      "背景を夜にする",
      "",
    ]),
  );
  await waitFor(() => expect(rowPictures(2)).toHaveLength(1));
  expect(rowPictures(2)[0]).toMatch(/^blob:/);
});

it("rows are written, moved, given pictures and ordered with the keyboard alone", async () => {
  await ready(desk);
  await pickKind("静止画");
  rowWords(1).focus();
  await fill(rowWords(1), "帽子をかぶせる");
  await press("Tab");
  expect(document.activeElement).toBe(addRef(1));
  await press("Tab");
  expect(document.activeElement, "the next row's words").toBe(rowWords(2));
  await fill(rowWords(2), "猫の毛を白くする");
  await press("Tab", { shiftKey: true });
  expect(document.activeElement).toBe(gripOf(2));
  await press("ArrowUp");
  expect(rowTexts().slice(0, 2)).toEqual([
    "猫の毛を白くする",
    "帽子をかぶせる",
  ]);
  for (let stop = 0; stop < 5; stop += 1) {
    await press("Tab");
  }
  expect(document.activeElement).toBe(addRef(2));
  await press("Enter");
  const picker = screen.getByRole("dialog", { name: "設定画を選ぶ" });
  within(picker).getByRole("button", { name: "ファイルから" }).focus();
  await press("Enter");
  await chooseFiles([png("hat.png")]);
  await waitFor(() => expect(rowPictures(2)).toHaveLength(1));
  rowWords(2).focus();
  await press("Enter", { ctrlKey: true });
  await waitFor(() => expect(desk.jobs).toHaveLength(1));
  expect(rowsOf(orders(desk)[0])).toEqual([
    ["instruction", "猫の毛を白くする"],
    ["step", "帽子をかぶせる"],
    ["ref", "hat.png"],
  ]);
  expect(make()).toBeTruthy();
});

it("the card of a still of steps shows every step, and the pictures its take made on the way", async () => {
  const job = desk.has("猫の毛を白くする", "still-steps");
  await ready(desk);
  await waitFor(() =>
    expect(document.getElementById(`job-${job.id}`)).toBeTruthy(),
  );
  const card = document.getElementById(`job-${job.id}`)!;
  const words = () => card.querySelector(".words")!;
  expect(words().textContent).toMatch(/^猫の毛を白くする\s*（ほか 2 段）$/);
  const panel = await unfold(card);
  expect(
    [...panel.querySelectorAll(".steps li")].map((one) => one.textContent),
  ).toEqual(["猫の毛を白くする", "帽子をかぶせる", "背景を夜にする"]);
  await fireEvent.click(within(panel).getByText("詳しく"));
  const pictures = within(panel).getAllByRole("img", {
    name: /行目で出来た絵$/,
  });
  expect(pictures.map((one) => one.getAttribute("alt"))).toEqual([
    "1 行目で出来た絵",
    "2 行目で出来た絵",
  ]);
  expect(pictures[1].closest("a")?.getAttribute("href")).toBe(
    `/api/jobs/${job.id}/takes/1/midway/2`,
  );
  expect(pictures[1].closest("a")?.getAttribute("target")).toBe("_blank");
  expect(panel.querySelectorAll("pre")).toHaveLength(3);
});
