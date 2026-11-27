// The post-processing of a video: the window its card opens, where the templates of the label
// are put in an order that the label keeps, and the frame on show is registered, which orders
// a still of it made by them. In jsdom, on the stand-in for the desk; how the desk makes it is
// tests/desk.rs's, and which frame a real video stands on is tests/page/order.rs's.
import {
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import type { Job } from "../lib/api";
import { fakeDesk, sample, type Desk } from "../testing/desk";
import {
  cardOf,
  cards,
  click,
  closed,
  dialog,
  fill,
  focusOn,
  media,
  orders,
  press,
  ready,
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

const AFTER = "後処理";
const REGISTER = "見ているコマを登録";
const afterOf = (card: HTMLElement) =>
  within(card).queryByRole<HTMLButtonElement>("button", { name: AFTER });
const rowsOf = (window: HTMLElement) =>
  within(window).queryAllByRole<HTMLSelectElement>("combobox");
const takesOf = (window: HTMLElement) =>
  within(window).getByRole<HTMLInputElement>("spinbutton", { name: "提示数" });
const registerOf = (window: HTMLElement) =>
  within(window).getByRole<HTMLButtonElement>("button", { name: REGISTER });
/** The flows of the templates the page kept, in their order. */
const kept = () =>
  desk.asked
    .filter((one) => one.method === "PUT" && one.path.endsWith("/flow"))
    .map((one) => one.body);
/** The templates of the default label, by their names: 白 and 線 of models on offer, 影 of one that is not. */
function three() {
  desk.keeps(
    "default",
    { name: "白", model: "画像 A" },
    { name: "線", model: "画像 B" },
    { name: "影", model: "画像 X", offered: false },
  );
  return Object.fromEntries(
    desk.templates.get("default")!.map((one) => [one.name, one.id]),
  );
}
/** Opens the card of `words`, and has its player stand on `time` of a video of `seconds` (24 frames a second). */
async function standing(text: string, time: number, seconds = 1) {
  const card = cardOf(text);
  await unfold(card);
  const video = card.querySelector<HTMLVideoElement>("video[controls]")!;
  media(video, {
    duration: seconds,
    currentTime: time,
    readyState: 4,
    seeking: false,
    paused: true,
    videoWidth: 160,
    videoHeight: 96,
  });
  return card;
}
/** Opens the window from the card, and waits until it read the flow. */
async function opened(card: HTMLElement) {
  await click(afterOf(card)!);
  const window = await screen.findByRole("dialog", { name: AFTER });
  await waitFor(() =>
    expect(within(window).queryByText("読み込んでいます")).toBeNull(),
  );
  return window;
}
/** Chooses template `id` in row `n` (from 1). */
const choose = (window: HTMLElement, n: number, id: string) =>
  fireEvent.change(rowsOf(window)[n - 1], { target: { value: id } });

it("後処理 is on a video whose take on show was made; it keeps its place otherwise, and a still has none", async () => {
  desk.has("出来た動画");
  desk.has("失敗した動画", "failed");
  desk.has("出来た静止画", "still");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(3));
  const made = cardOf("出来た動画");
  await unfold(made);
  expect(afterOf(made)!.disabled).toBe(false);
  expect(afterOf(made)!.getAttribute("title")).toBe(AFTER);
  // between the scissors and 続きを作成, where the wand was
  const names = [...made.querySelectorAll(".actions > *")].map((one) =>
    one.getAttribute("aria-label"),
  );
  expect(names.slice(2, 5)).toEqual(["コマを切り出す", AFTER, "続きを作成"]);
  const failed = cardOf("失敗した動画");
  await unfold(failed);
  expect(afterOf(failed)!.disabled).toBe(true);
  expect(afterOf(failed)!.getAttribute("title")).toBe(
    "後処理（出来た候補で使えます）",
  );
  const still = cardOf("出来た静止画");
  await unfold(still);
  expect(afterOf(still)).toBeNull();
});

it("the window puts the templates in an order the label keeps, and how many takes, with a select and a button to a row", async () => {
  const id = three();
  desk.has("出来た動画");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));
  const card = await standing("出来た動画", 0);
  let window = await opened(card);
  // nothing chosen yet: the first row has the focus, and the frame cannot be registered
  await focusOn(() => rowsOf(window)[0]);
  expect(rowsOf(window).map((one) => one.getAttribute("aria-label"))).toEqual([
    "1 段目",
  ]);
  expect(
    [...rowsOf(window)[0].options].map((one) => [one.text, one.disabled]),
  ).toEqual([
    ["選んでください", false],
    ["白 — 画像 A", false],
    ["線 — 画像 B", false],
    ["影 — 画像 X（今は選べないモデル）", true],
  ]);
  expect(registerOf(window).disabled).toBe(true);
  expect(registerOf(window).getAttribute("title")).toBe(
    "調整テンプレートを選んでください",
  );
  // no words are written in it
  expect(within(window).queryAllByRole("textbox")).toEqual([]);

  // a row chosen grows an empty one under it; the same template twice; one taken out closes up
  await choose(window, 1, id["線"]);
  await choose(window, 2, id["白"]);
  await choose(window, 3, id["線"]);
  expect(rowsOf(window).map((one) => one.value)).toEqual([
    id["線"],
    id["白"],
    id["線"],
    "",
  ]);
  await click(within(window).getByRole("button", { name: "2 段目を外す" }));
  await focusOn(() => rowsOf(window)[1]);
  expect(rowsOf(window).map((one) => one.value)).toEqual([
    id["線"],
    id["線"],
    "",
  ]);
  expect(
    within(window).getByRole<HTMLButtonElement>("button", {
      name: "3 段目を外す",
    }).disabled,
  ).toBe(true);
  expect(registerOf(window).disabled).toBe(false);

  // how many takes: 1 at first, the arrow keys count it up and down, within 1 and the most
  const takes = takesOf(window);
  expect(takes.value).toBe("1");
  takes.focus();
  await press("ArrowDown");
  expect(takes.value).toBe("1");
  for (let n = 0; n < 9; n += 1) {
    await press("ArrowUp");
  }
  expect(takes.value).toBe(
    String(sample<{ max_takes: number }>("info").body.max_takes),
  );
  for (let n = 0; n < 6; n += 1) {
    await press("ArrowDown");
  }
  expect(takes.value).toBe("2");
  // each change is kept at once
  await waitFor(() =>
    expect(kept().at(-1)).toEqual({
      templates: [id["線"], id["線"]],
      takes: 2,
    }),
  );
  expect(
    kept()
      .slice(0, 4)
      .map((one) => (one as { templates: string[] }).templates),
  ).toEqual([
    [id["線"]],
    [id["線"], id["白"]],
    [id["線"], id["白"], id["線"]],
    [id["線"], id["線"]],
  ]);

  // opened again, it begins where it was left, the focus on what registers the frame
  await press("Escape");
  await closed(AFTER);
  window = await opened(card);
  expect(rowsOf(window).map((one) => one.value)).toEqual([
    id["線"],
    id["線"],
    "",
  ]);
  expect(takesOf(window).value).toBe("2");
  await focusOn(() => registerOf(window));
});

it("registering the frame on show orders a still of it, of the templates in their order, and gives the focus back", async () => {
  const id = three();
  const job = desk.has("出来た動画");
  const many = desk.has("候補のある動画", "takes-made");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(2));
  await fill(words(), "書きかけの言葉");
  // the player stands in the middle of its 13th frame
  let card = await standing("出来た動画", 12.5 / 24);
  let window = await opened(card);
  await choose(window, 1, id["白"]);
  await choose(window, 2, id["線"]);
  expect(within(window).getByText("コマ 13 / 24")).toBeTruthy();

  // refused: the window says why, and stays
  desk.fails("POST /api/jobs", sample("refused.templates"));
  await click(registerOf(window));
  await waitFor(() =>
    expect(within(window).getByRole("alert").textContent?.trim()).toBe(
      "提示数が範囲の外です",
    ),
  );
  desk.mends("POST /api/jobs");
  await click(registerOf(window));
  await closed(AFTER);
  await focusOn(() => afterOf(cardOf("出来た動画"))!);
  const sent = orders(desk).at(-1)!;
  expect([...sent.keys()]).toEqual([
    "kind",
    "label",
    "base",
    "templates",
    "templates",
    "takes",
  ]);
  expect(sent.get("kind")).toBe("still");
  expect(sent.get("label")).toBe("default");
  expect((sent.get("base") as File).name).toBe(`${job.id}-013.png`);
  expect(sent.getAll("templates")).toEqual([id["白"], id["線"]]);
  expect(sent.get("takes")).toBe("1");
  // the still is listed; the form is as it was
  await waitFor(() => expect(cards()).toHaveLength(3));
  expect((words() as HTMLTextAreaElement).value).toBe("書きかけの言葉");

  // played to its end, the frame is its last
  card = await standing("出来た動画", 1);
  window = await opened(card);
  expect(within(window).getByText("コマ 24 / 24")).toBeTruthy();
  await click(registerOf(window));
  await closed(AFTER);
  expect((orders(desk).at(-1)!.get("base") as File).name).toBe(
    `${job.id}-024.png`,
  );

  // the last frames laid side by side: the last of the take on show
  const other = cardOf("候補のある動画");
  await unfold(other);
  await fireEvent.click(
    within(other).getByRole("button", { name: "最後のコマを並べる" }),
  );
  const frames = await waitFor(() =>
    within(other).getByRole("group", { name: "最後のコマ" }),
  );
  const tile = frames.querySelector("video")!;
  media(tile, {
    duration: 2,
    readyState: 4,
    seeking: false,
    videoWidth: 160,
    videoHeight: 96,
  });
  window = await opened(other);
  expect(within(window).getByText("コマ 48 / 48")).toBeTruthy();
  await click(registerOf(window));
  await closed(AFTER);
  expect((orders(desk).at(-1)!.get("base") as File).name).toBe(
    `${many.id}-048.png`,
  );
});

it("a label without templates says how one is kept; the window that tidies them opens from it, and what it changed is chosen from", async () => {
  desk.has("出来た動画");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));
  const card = await standing("出来た動画", 0);
  let window = await opened(card);
  expect(
    within(window).getByText(/調整テンプレートはまだありません。/).textContent,
  ).toContain("出来た静止画の札の「調整テンプレートとして保存」で足せます");
  expect(rowsOf(window)).toEqual([]);
  await press("Escape");
  await closed(AFTER);

  desk.keeps("default", { name: "白", model: "画像 A" });
  window = await opened(card);
  await click(
    within(window).getByRole("button", { name: "調整テンプレートを整理" }),
  );
  const tidying = dialog("調整テンプレートを整理");
  const name = within(tidying).getByRole("textbox", { name: "1 番目の名前" });
  await fill(name, "白い背景");
  await fireEvent.change(name);
  await waitFor(() =>
    expect(desk.templates.get("default")![0].name).toBe("白い背景"),
  );
  await press("Escape");
  await closed("調整テンプレートを整理");
  expect(dialog(AFTER)).toBe(window);
  expect([...rowsOf(window)[0].options].map((one) => one.text)).toEqual([
    "選んでください",
    "白い背景 — 画像 A",
  ]);
});

it("the window is opened, chosen in, counted and registered with the keyboard alone", async () => {
  const id = three();
  const job: Job = desk.has("出来た動画");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));
  const card = await standing("出来た動画", 0);
  afterOf(card)!.focus();
  await press("Enter");
  const window = await screen.findByRole("dialog", { name: AFTER });
  await focusOn(() => rowsOf(window)[0]);
  await press("ArrowDown");
  await waitFor(() => expect(rowsOf(window)).toHaveLength(2));
  expect(rowsOf(window)[0].value).toBe(id["白"]);
  await press("Tab");
  await press("Tab");
  await press("Tab");
  await press("Tab");
  await focusOn(() => takesOf(window));
  await press("ArrowUp");
  await press("Tab");
  await focusOn(() => registerOf(window));
  await press("Enter");
  await closed(AFTER);
  await focusOn(() => afterOf(cardOf("出来た動画"))!);
  const sent = orders(desk).at(-1)!;
  expect(sent.getAll("templates")).toEqual([id["白"]]);
  expect(sent.get("takes")).toBe("2");
  expect((sent.get("base") as File).name).toBe(`${job.id}-001.png`);
});

it("the card of a still of templates names the model of each step, and is made again only as it was ordered", async () => {
  // the names of its steps are those of its templates, whatever it was ordered with
  const job = desk.has("", "still-templates");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));
  const [card] = cards();
  await unfold(card);
  // its steps are the templates, by their names and numbers
  expect(
    [...card.querySelectorAll(".steps li")].map((one) => one.textContent),
  ).toEqual(["白い猫", "線を細く"]);
  await fireEvent.click(within(card).getByText("詳しく"));
  expect(
    [...card.querySelectorAll("details .said")].map((one) =>
      one.textContent?.trim(),
    ),
  ).toEqual(["1 行目（画像 A）", "2 行目（画像 B）"]);
  const fixed = "調整テンプレートの段はモデルと prompt が決まっています";
  for (const name of ["別のモデルで作る", "直して作る"]) {
    const button = within(card).getByRole<HTMLButtonElement>("button", {
      name,
    });
    expect(button.disabled).toBe(true);
    expect(button.getAttribute("title")).toBe(`${name}（${fixed}）`);
  }
  // once more: a take of the same steps, of no model named
  await click(
    within(card).getByRole("button", { name: "同じ内容でもう一度作る" }),
  );
  await waitFor(() =>
    expect(
      desk.asked.filter((one) => one.path === `/api/jobs/${job.id}/takes`),
    ).toHaveLength(1),
  );
  const [added] = desk.asked.filter(
    (one) => one.path === `/api/jobs/${job.id}/takes`,
  );
  expect(added.body ?? {}).toEqual({});
});
