// The post-processing of a video: the window its detail stage opens, where the templates of the label
// are put in an order that the label keeps, and the frame on show is registered, which orders
// a still of it made by them.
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
  detail,
  dialog,
  fill,
  focusOn,
  media,
  orders,
  press,
  ready,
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

const AFTER = "後処理";
const REGISTER = "見ているコマを登録";
const afterOf = (panel: HTMLElement) =>
  within(panel).queryByRole<HTMLButtonElement>("button", { name: AFTER });
const rowsOf = (window: HTMLElement) =>
  within(window).queryAllByRole<HTMLSelectElement>("combobox");
const takesOf = (window: HTMLElement) =>
  within(window).getByRole<HTMLInputElement>("spinbutton", { name: "提示数" });
const registerOf = (window: HTMLElement) =>
  within(window).getByRole<HTMLButtonElement>("button", { name: REGISTER });
const kept = () =>
  desk.asked
    .filter((one) => one.method === "PUT" && one.path.endsWith("/flow"))
    .map((one) => one.body);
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
async function standing(text: string, time: number, seconds = 1) {
  const panel = await unfold(cardOf(text));
  const video = panel.querySelector<HTMLVideoElement>("video[controls]")!;
  media(video, {
    duration: seconds,
    currentTime: time,
    readyState: 4,
    seeking: false,
    paused: true,
    videoWidth: 160,
    videoHeight: 96,
  });
  return panel;
}
async function opened(panel: HTMLElement) {
  await click(afterOf(panel)!);
  const window = await screen.findByRole("dialog", { name: AFTER });
  await waitFor(() =>
    expect(within(window).queryByText("読み込んでいます")).toBeNull(),
  );
  return window;
}
const choose = (window: HTMLElement, n: number, id: string) =>
  fireEvent.change(rowsOf(window)[n - 1], { target: { value: id } });

it("後処理 is on a video whose take on show was made; it keeps its place otherwise, and a still has none", async () => {
  desk.has("出来た動画");
  desk.has("失敗した動画", "failed");
  desk.has("出来た静止画", "still");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(3));
  const madePanel = await unfold(cardOf("出来た動画"));
  expect(afterOf(madePanel)!.disabled).toBe(false);
  expect(afterOf(madePanel)!.getAttribute("title")).toBe(AFTER);
  const names = [...madePanel.querySelectorAll(".foot .actions > *")].map(
    (one) => one.getAttribute("aria-label"),
  );
  expect(names.slice(2, 4)).toEqual(["コマを切り出す", AFTER]);
  const failedPanel = await unfold(cardOf("失敗した動画"));
  expect(afterOf(failedPanel)!.disabled).toBe(true);
  expect(afterOf(failedPanel)!.getAttribute("title")).toBe(
    "後処理（出来た候補で使えます）",
  );
  const stillPanel = await unfold(cardOf("出来た静止画"));
  expect(afterOf(stillPanel)).toBeNull();
});

it("the window puts the templates in an order the label keeps, and how many takes, with a select and a button to a row", async () => {
  const id = three();
  desk.has("出来た動画");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));
  const panel = await standing("出来た動画", 0);
  let window = await opened(panel);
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
  expect(within(window).queryAllByRole("textbox")).toEqual([]);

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

  await press("Escape");
  await closed(AFTER);
  window = await opened(panel);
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
  let panel = await standing("出来た動画", 12.5 / 24);
  let window = await opened(panel);
  await choose(window, 1, id["白"]);
  await choose(window, 2, id["線"]);
  expect(within(window).getByText("コマ 13 / 24")).toBeTruthy();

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
  await focusOn(() => afterOf(detail())!);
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
  await waitFor(() => expect(cards()).toHaveLength(3));
  await toWorkbench();
  expect((words() as HTMLTextAreaElement).value).toBe("書きかけの言葉");

  panel = await standing("出来た動画", 1);
  window = await opened(panel);
  expect(within(window).getByText("コマ 24 / 24")).toBeTruthy();
  await click(registerOf(window));
  await closed(AFTER);
  expect((orders(desk).at(-1)!.get("base") as File).name).toBe(
    `${job.id}-024.png`,
  );

  const otherPanel = await unfold(cardOf("候補のある動画"));
  await fireEvent.click(
    within(otherPanel).getByRole("button", { name: "最後のコマを並べる" }),
  );
  const frames = await waitFor(() =>
    within(otherPanel).getByRole("group", { name: "最後のコマ" }),
  );
  const tile = frames.querySelector("video")!;
  media(tile, {
    duration: 2,
    readyState: 4,
    seeking: false,
    videoWidth: 160,
    videoHeight: 96,
  });
  window = await opened(otherPanel);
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
  const panel = await standing("出来た動画", 0);
  let window = await opened(panel);
  expect(
    within(window).getByText(/調整テンプレートはまだありません。/).textContent,
  ).toContain("出来た静止画の札の「調整テンプレートとして保存」で足せます");
  expect(rowsOf(window)).toEqual([]);
  await press("Escape");
  await closed(AFTER);

  desk.keeps("default", { name: "白", model: "画像 A" });
  window = await opened(panel);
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
  const panel = await standing("出来た動画", 0);
  afterOf(panel)!.focus();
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
  await focusOn(() => afterOf(detail())!);
  const sent = orders(desk).at(-1)!;
  expect(sent.getAll("templates")).toEqual([id["白"]]);
  expect(sent.get("takes")).toBe("2");
  expect((sent.get("base") as File).name).toBe(`${job.id}-001.png`);
});

it("the detail of a still of templates names the model of each step, and is made again only as it was ordered", async () => {
  const job = desk.has("", "still-templates");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));
  const [card] = cards();
  const panel = await unfold(card);
  expect(
    [...panel.querySelectorAll(".steps li")].map((one) => one.textContent),
  ).toEqual(["白い猫", "線を細く"]);
  await fireEvent.click(within(panel).getByText("詳しく"));
  expect(
    [...panel.querySelectorAll("details .said")].map((one) =>
      one.textContent?.trim(),
    ),
  ).toEqual(["1 行目（画像 A）", "2 行目（画像 B）"]);
  const fixed = "調整テンプレートの段はモデルと prompt が決まっています";
  for (const name of ["別のモデルで作る", "直して作る"]) {
    const button = within(panel).getByRole<HTMLButtonElement>("button", {
      name,
    });
    expect(button.disabled).toBe(true);
    expect(button.getAttribute("title")).toBe(`${name}（${fixed}）`);
  }
  await click(
    within(panel).getByRole("button", { name: "同じ内容でもう一度作る" }),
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
