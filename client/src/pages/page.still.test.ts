// The form orders stills as well as videos, and a still is used as a picture of the next
// order: in jsdom, on the stand-in for the desk. What the desk itself does with a still (the
// LLM, the graph of ComfyUI, the sizes of the pictures it keeps) is tests/desk.rs's.
import {
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import type { Job } from "../lib/api";
import { fakeDesk, type Desk } from "../testing/desk";
import {
  addRef,
  againOf,
  cardOf,
  cards,
  checkedModels,
  chooseFiles,
  chooseModel,
  detail,
  fill,
  fire,
  jobMenuAct,
  make,
  media,
  offeredModels,
  opener,
  orderStill,
  pickKind,
  pickMode,
  pictureInto,
  png,
  poll,
  press,
  ready,
  refsInto,
  rowPictures,
  send,
  shown,
  slot,
  standing,
  stillWords,
  tab,
  takePill,
  toWorkbench,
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

/** The radio of the Director creation mode (`構図ガチャ`, `キーフレーム`, `本動画`). */
const modeRadio = (name: "ラフ動画" | "KF候補" | "本動画カット") =>
  screen.getByRole<HTMLInputElement>("radio", { name });
/** Alias for legacy checks (`動画` -> `構図ガチャ`, `静止画` -> `キーフレーム`). */
const kind = (name: "動画" | "静止画") =>
  modeRadio(name === "静止画" ? "KF候補" : "ラフ動画");
/** What the model checkboxes offer, in order. */
const offered = () => offeredModels();
/** The still an open card shows. */
const picture = (card: HTMLElement) =>
  within(card).getByRole("img", { name: /^出来た静止画/ });
/** Whether the form has a slot of this name. */
const hasSlot = (name: string) =>
  screen.queryAllByRole("group", { name }).length > 0;

/** What the last order sent: the form of `POST /api/jobs`. */
function sent(): FormData {
  const orders = desk.asked.filter(
    (one) => one.method === "POST" && one.path === "/api/jobs",
  );
  return orders.at(-1)!.body as FormData;
}
/** What the page gave job `id` takes with: the body of each `POST /api/jobs/{id}/takes`. */
const takesOf = (id: string) =>
  desk.asked
    .filter(
      (one) => one.method === "POST" && one.path === `/api/jobs/${id}/takes`,
    )
    .map((one) => one.body);
/** The names of the files an order hands in for `field`. */
const files = (form: FormData, field: string) =>
  form.getAll(field).map((one) => (one instanceof File ? one.name : one));

/** The card of `job`. */
const cardFor = (job: Job) => document.getElementById(`job-${job.id}`)!;

/** Has `job` made (a still, or a video), and waits until its card says so. */
async function made(job: Job, state: "still" | "done") {
  desk.becomes(job.id, state);
  await poll();
  await waitFor(() =>
    expect(cardFor(job)?.getAttribute("data-phase")).toBe("done"),
  );
  return cardFor(job);
}

/** Orders a video and has it made. */
async function orderVideo(text: string) {
  await fill(words(), text);
  const job = await send(desk);
  await made(job, "done");
  return job;
}

/** Has the video of an open card read, as the browser reads its file: a second of 24 frames, 160x96. */
function readVideo(card: HTMLElement) {
  const video = card.querySelector("video")!;
  media(video, {
    duration: 1,
    currentTime: 0,
    readyState: 4,
    seeking: false,
    videoWidth: 160,
    videoHeight: 96,
  });
  fire(video, "durationchange");
  fire(video, "loadedmetadata");
}

/** The size of every canvas a frame was drawn on, as it was given as a picture. */
function canvases(): [number, number][] {
  const drawn: [number, number][] = [];
  const toBlob = HTMLCanvasElement.prototype.toBlob;
  HTMLCanvasElement.prototype.toBlob = function (
    this: HTMLCanvasElement,
    ...given: Parameters<HTMLCanvasElement["toBlob"]>
  ) {
    drawn.push([this.width, this.height]);
    return toBlob.apply(this, given);
  };
  return drawn;
}

it("the form orders a video or a still, and keeps their drafts separate", async () => {
  await ready(desk);
  expect(kind("動画").checked).toBe(true);
  await fill(words(), "猫が振り向く");
  await pickKind("静止画");
  expect(kind("静止画").checked).toBe(true);
  expect(stillWords().value, "KF候補 starts its own draft").toBe("");
  await fill(stillWords(), "猫の毛を白くする");
  // a still has no length, and takes a picture to change in place of the two ends
  expect(screen.queryByRole("group", { name: "長さ" })).toBeNull();
  expect(screen.getByRole("group", { name: "向き" })).toBeTruthy();
  expect(hasSlot("元画像")).toBe(true);
  expect(hasSlot("開始画")).toBe(false);
  expect(hasSlot("終了画")).toBe(false);
  // its reference pictures are those of its rows
  expect(hasSlot("設定画")).toBe(false);
  expect(addRef(1)).toBeTruthy();
  expect(offered()).toEqual([
    "画像 A",
    "画像 B",
    "画像 Q",
    "画像 Q 8",
    "画像 Q 35",
    "画像 Q 小",
  ]);

  // with a picture to change, the still has its shape
  await pictureInto("元画像", "元画像を選ぶ");
  expect(
    within(slot("元画像")).getByRole("button", { name: "元画像を替える" }),
  ).toBeTruthy();
  expect(screen.queryByRole("group", { name: "向き" })).toBeNull();

  // back to 本動画カット: video's own words and slots are intact, without leaking 元画像
  await pickMode("本動画カット");
  expect((words() as HTMLTextAreaElement).value).toBe("猫が振り向く");
  expect(screen.getByRole("group", { name: "長さ" })).toBeTruthy();
  expect(hasSlot("開始画")).toBe(true);
  expect(hasSlot("終了画")).toBe(true);
  expect(hasSlot("元画像")).toBe(false);
  expect(shown("開始画")).toBeNull();
  expect(offered()).toEqual(["本体 A", "本体 B"]);
  await pickKind("静止画");
  expect(stillWords().value).toBe("猫の毛を白くする");
  expect(
    within(slot("元画像")).getByRole("button", { name: "元画像を替える" }),
  ).toBeTruthy();
});

it("editing a KF候補 draft never wipes the video draft's start/end frames or words", async () => {
  await ready(desk);
  await pickMode("本動画カット");
  await fill(words(), "猫が振り向く");
  await pictureInto("開始画", "開始画を選ぶ", png("wide.png"));
  await pictureInto("終了画", "終了画を選ぶ", png("tall.png"));
  const start = shown("開始画");

  // KF候補 has its own 元画像 and words
  await pickKind("静止画");
  expect(shown("元画像")).toBeNull();
  expect(hasSlot("終了画")).toBe(false);
  await pictureInto("元画像", "元画像を選ぶ", png("base.png"));
  const base = shown("元画像");
  await fill(stillWords(), "猫の毛を白くする");
  const still = await send(desk);
  await made(still, "still");
  const ordered = sent();
  expect(ordered.get("kind")).toBe("still");
  expect(files(ordered, "base")).toEqual(["base.png"]);
  expect(ordered.has("first")).toBe(false);
  expect(ordered.has("last")).toBe(false);

  // back to 本動画カット: both ends and words are untouched
  await toWorkbench();
  await pickMode("本動画カット");
  expect(shown("開始画")).toBe(start);
  expect(
    within(slot("終了画")).getByRole("button", { name: "終了画を替える" }),
  ).toBeTruthy();
  expect((words() as HTMLTextAreaElement).value).toBe("猫が振り向く");
  await send(desk);
  const video = sent();
  expect(video.has("kind"), "an order that names no kind is a video").toBe(
    false,
  );
  expect(video.has("base")).toBe(false);
  expect(files(video, "first")).toEqual(["wide.png"]);
  expect(files(video, "last")).toEqual(["tall.png"]);

  // removing 開始画 leaves KF候補's 元画像 untouched
  await toWorkbench();
  await fireEvent.click(
    within(slot("開始画")).getByRole("button", { name: "開始画を外す" }),
  );
  await pickKind("静止画");
  expect(shown("元画像")).toBe(base);
  await pickMode("本動画カット");
  expect(shown("開始画")).toBeNull();
  expect(shown("終了画")).not.toBeNull();
});

it("a picture is changed into a still, which its card shows, opens and saves", async () => {
  await ready(desk);
  await pickKind("静止画");
  await fill(stillWords(), "猫の毛を白くする");
  await pictureInto("元画像", "元画像を選ぶ", png("cat.png"));
  await chooseModel("画像 B");
  const job = await send(desk);
  const card = await made(job, "still");
  expect(card.getAttribute("data-phase")).toBe("done");
  const panel = await unfold(card);
  // the still the desk serves for its take (tests/desk.rs reads it as a PNG)
  expect(picture(panel).getAttribute("src")).toBe(
    `/api/jobs/${job.id}/takes/1/still`,
  );
  expect(panel.querySelector("video")).toBeNull();
  expect(card.querySelector(".words")?.textContent).toBe("猫の毛を白くする");
  expect(panel.querySelector(".meta")?.textContent).toMatch(/・静止画$/);
  expect(within(panel).getByRole("img", { name: "元画像" })).toBeTruthy();

  // what the order asks: a still of the image model, changing the picture; the graph and
  // what the LLM is asked are tests/desk.rs's
  const ordered = sent();
  expect(ordered.get("kind")).toBe("still");
  expect(ordered.get("model")).toBe("画像 B");
  expect(ordered.get("instruction")).toBe("猫の毛を白くする");
  expect(files(ordered, "base")).toEqual(["cat.png"]);
  // it is no part of the joined video: no number
  expect(card.querySelector(".number")).toBeNull();

  const id = card.id.replace("job-", "");
  expect(
    within(panel)
      .getByRole("link", { name: /^出来た静止画/ })
      .getAttribute("href"),
  ).toBe(`/api/jobs/${id}/takes/1/still`);
  const save = within(panel).getByRole("link", { name: "保存" });
  expect(save.getAttribute("href")).toBe(`/api/jobs/${id}/still?download`);
  expect(save.getAttribute("download")).toBe(`${id}.png`);

  await fireEvent.click(within(panel).getByText("詳しく"));
  expect(panel.querySelector(".made")?.textContent).toMatch(
    /^seed \d+・画像 B（3 step・euler・2MP）$/,
  );
  expect(panel.querySelector("pre")?.textContent).toContain(
    "Make it: 猫の毛を白くする.",
  );

  // once more: another take of the still via ＋1
  await fireEvent.click(againOf(panel));
  expect(
    desk.asked.filter((one) => one.path === `/api/jobs/${id}/takes`),
  ).toHaveLength(1);
  desk.becomes(id, "still-again");
  await poll();
  await waitFor(() =>
    expect(takePill(detail(), 2).getAttribute("aria-label")).toMatch(
      /^テイク 2・出来た/,
    ),
  );
  expect(cards()).toHaveLength(1);

  // put back to be changed via ⋯ menu: the form becomes キーフレーム with its words and base picture
  await toWorkbench();
  await pickKind("動画");
  await unfold(cardOf("猫の毛を白くする"));
  await jobMenuAct(detail(), "条件を丸ごと読み込む");
  await waitFor(() => expect(kind("静止画").checked).toBe(true));
  expect(stillWords().value).toBe("猫の毛を白くする");
  // a copy of the picture the job changed, which the still form holds as its own
  await waitFor(() => expect(shown("元画像")).toMatch(/^blob:/));
  const changed = shown("元画像");
  expect(checkedModels()).toEqual(["画像 B"]);
  await pickKind("動画");
  expect(shown("開始画")).toBeNull();
  await pickKind("静止画");
  expect(shown("元画像")).toBe(changed);

  // a page that is opened now offers the image model the desk offers first (the first of its
  // settings, tests/desk.rs), whichever that is, and the video model as it was
  desk.info.default_image_model = "画像 B";
  cleanup();
  await ready(desk);
  expect(checkedModels()).not.toEqual(["画像 B"]);
  await pickKind("静止画");
  expect(checkedModels()).toEqual(["画像 B"]);
});

it("drops the current video frame straight into 作業場 as a lossless KF候補 and lets the user optionally run もう 1 段補正", async () => {
  await ready(desk);
  const first = await orderVideo("一本目");
  const card = cardOf("一本目");
  const panel = await unfold(card);
  readVideo(panel);
  const video = panel.querySelector("video")!;
  video.currentTime = 1.5 / 24;
  const drawn = canvases();
  await fireEvent.click(
    within(panel).getByRole("button", { name: "今のコマで KF候補作成" }),
  );

  await waitFor(() => expect(desk.jobs).toHaveLength(2));
  // Stays on the video detail and exposes the created KF chip right below
  expect(detail().dataset.job).toBe(first.id);
  const createdKf = desk.jobs[1];
  expect(createdKf.kind).toBe("still");
  expect(createdKf.milestone).toBeUndefined();
  expect(createdKf.source).toMatchObject({ job_id: first.id, take: 1 });
  expect(drawn).toEqual([[160, 96]]);
  const dropForm = desk.asked.find(
    (one) => one.method === "POST" && one.path === "/api/jobs/keyframe",
  )?.body as FormData;
  expect((dropForm.get("picture") as File).name).toBe(`${first.id}-002.png`);

  // Opening the created KF chip lets the user optionally run もう 1 段補正 with an image model
  await fireEvent.click(
    within(panel).getByRole("button", { name: createdKf.instruction }),
  );
  await waitFor(() => expect(detail().dataset.job).toBe(createdKf.id));
  await fireEvent.click(
    within(detail()).getByRole("button", { name: "もう 1 段補正" }),
  );
  await waitFor(() =>
    expect(
      within(slot("元画像")).getByRole("button", { name: "元画像を替える" }),
    ).toBeTruthy(),
  );
  expect(kind("静止画").checked).toBe(true);
  await fill(stillWords(), "猫を白くする");
  await chooseModel("画像 A");
  const still = await send(desk);
  await waitFor(() => expect(cards()).toHaveLength(3));
  await made(still, "still");

  const ordered = sent();
  expect(ordered.get("kind")).toBe("still");
  expect(ordered.get("model")).toBe("画像 A");
});

it("a still is refined another pass or starts a 構図ガチャ in 1 tap", async () => {
  await ready(desk);
  const still = await orderStill(desk, "窓辺で眠る猫");
  const card = () => document.getElementById(`job-${still.id}`)!;

  // もう 1 段補正 sends still into 元画像 of キーフレーム mode
  const panel0 = await unfold(card());
  await fireEvent.click(
    within(panel0).getByRole("button", { name: "もう 1 段補正" }),
  );
  await waitFor(() => expect(shown("元画像")).toMatch(/^blob:/));
  expect(kind("静止画").checked).toBe(true);
  await fill(stillWords(), "猫に帽子をかぶせる");
  const changed = await send(desk);
  await waitFor(() => expect(cards()).toHaveLength(2));
  await made(changed, "still");
  const ordered = sent();
  expect(ordered.get("kind")).toBe("still");
  expect(files(ordered, "base")).toEqual([`${still.id}.png`]);

  // ここからラフ動画 sends still into 開始画 of ラフ動画 mode (0.2MP 2step)
  const panel1 = await unfold(card());
  await fireEvent.click(
    within(panel1).getByRole("button", { name: "ここからラフ動画" }),
  );
  await waitFor(() => expect(shown("開始画")).toMatch(/^blob:/));
  expect(modeRadio("ラフ動画").checked).toBe(true);
  await orderVideo("猫が起きる");
  const video = sent();
  expect(video.has("kind")).toBe(false);
  expect(files(video, "first")).toEqual([`${still.id}.png`]);
  expect(video.get("megapixels")).toBe("0.2");
  expect(video.get("steps")).toBe("2");
});

it("a still is ordered and refined with the keyboard alone", async () => {
  await ready(desk);
  within(slot("開始画")).getByRole("button").focus();
  await press("Tab", { shiftKey: true });
  expect(document.activeElement).toBe(modeRadio("ラフ動画"));
  await press("ArrowRight");
  expect(modeRadio("KF候補").checked).toBe(true);
  await press("Tab");
  expect(document.activeElement).toBe(
    within(slot("元画像")).getByRole("button"),
  );
  await press("Tab");
  expect(document.activeElement).toBe(stillWords());
  await fill(stillWords(), "窓辺で眠る猫");
  await press("Enter", { ctrlKey: true });
  await waitFor(() => expect(desk.jobs).toHaveLength(1));
  const card = await made(desk.jobs[0], "still");
  opener(card).focus();
  await press("Enter");
  expect(picture(detail())).toBeTruthy();

  within(detail()).getByRole("button", { name: "もう 1 段補正" }).focus();
  await press("Enter");
  await waitFor(() =>
    expect(
      within(slot("元画像")).getByRole("button", { name: "元画像を替える" }),
    ).toBeTruthy(),
  );
  expect(kind("静止画").checked).toBe(true);
  await waitFor(() => expect(document.activeElement).not.toBe(document.body));
});

it("a still under an R18 label shows under its tab alone", async () => {
  await ready(desk);
  await fireEvent.click(
    await screen.findByRole("button", { name: "ラベルを足す" }),
  );
  const dialog = screen.getByRole("dialog", { name: "ラベルを足す" });
  await fill(
    within(dialog).getByRole("textbox", { name: "ラベルの名前" }),
    "別室",
  );
  const r18 = within(dialog).getByRole<HTMLOptionElement>("option", {
    name: "R18",
  });
  r18.selected = true;
  await fireEvent.change(
    within(dialog).getByRole("combobox", { name: "種類" }),
  );
  await fireEvent.click(within(dialog).getByRole("button", { name: "足す" }));
  await waitFor(() =>
    expect(tab("別室 R18").getAttribute("aria-selected")).toBe("true"),
  );
  // the label the page asked for is an R18 one
  expect(
    desk.asked.find(
      (one) => one.method === "POST" && one.path === "/api/labels",
    )?.body,
  ).toEqual({ name: "別室", r18: true });
  const zone = desk.labels.find((one) => one.name === "別室")!;
  await orderStill(desk, "窓辺で眠る猫");
  // ordered under the label: the list that names no label leaves it out (tests/desk.rs)
  expect(sent().get("label")).toBe(zone.id);
  // the form of the other side holds nothing of it
  await fireEvent.click(tab("未分類"));
  await waitFor(() => expect(kind("動画").checked).toBe(true));
  await waitFor(() => expect(cards()).toHaveLength(0));
  expect((words() as HTMLTextAreaElement).value).toBe("");
  await fireEvent.click(tab("別室 R18"));
  await waitFor(() =>
    expect(cards().at(-1)?.getAttribute("data-phase")).toBe("done"),
  );
  // Returning to 別室 R18 restores its open detail stage; switching to 作成窓口 shows its KF候補 draft
  await toWorkbench();
  expect(kind("静止画").checked).toBe(true);
});

it("reference pictures that are too many for what is ordered are said before the order is sent", async () => {
  await ready(desk);
  await pickKind("静止画");
  await fill(stillWords(), "猫に帽子をかぶせる");
  // Add as many reference pictures as a still takes without 元画像 (8), then add 元画像 (which leaves room for 7)
  const room = desk.info.max_still_pictures;
  await refsInto(
    1,
    Array.from({ length: room }, (_, n) => png(`ref${n + 1}.png`)),
  );
  expect(rowPictures(1)).toHaveLength(room);
  await pictureInto("元画像", "元画像を選ぶ", png("base.png"));
  expect(rowPictures(1), "the pictures stay in the form").toHaveLength(room);
  await fireEvent.click(make());
  await waitFor(() =>
    expect(screen.getByRole("alert").textContent).toBe(
      `元画像が在る時、設定画は ${room - 1} 枚までです（1 枚を外してください）`,
    ),
  );
  expect(
    desk.asked.filter((one) => one.method === "POST"),
    "nothing was ordered",
  ).toEqual([]);
  expect(cards()).toHaveLength(0);
  // one less, and the still is made: the pictures are those of its first row
  expect(rowPictures(1)).toHaveLength(room);
  await fireEvent.click(
    screen.getByRole("button", { name: `1 行目の設定画 ${room}を外す` }),
  );
  const job = await send(desk);
  await made(job, "still");
  expect(files(sent(), "ref")).toHaveLength(room - 1);
});

it("a still is made by a model of the third family, which reads its pictures under its own tags", async () => {
  await ready(desk);
  await pickKind("静止画");
  await fill(stillWords(), "猫に帽子をかぶせる");
  await pictureInto("元画像", "元画像を選ぶ", png("cat.png"));
  await refsInto(1, [png("hat.png")]);
  await chooseModel("画像 Q");
  const job = await send(desk);
  const card = await made(job, "still");
  const panel = await unfold(card);
  expect(picture(panel).getAttribute("src")).toBe(
    `/api/jobs/${job.id}/takes/1/still`,
  );

  // the order names the model and its pictures in their places; how the LLM and ComfyUI are
  // told them, by the tags of the model, is tests/desk.rs's
  const ordered = sent();
  expect(ordered.get("model")).toBe("画像 Q");
  expect(files(ordered, "base")).toEqual(["cat.png"]);
  expect(files(ordered, "ref")).toEqual(["hat.png"]);

  await fireEvent.click(within(panel).getByText("詳しく"));
  expect(panel.querySelector(".made")?.textContent).toMatch(
    /^seed \d+・画像 Q（3 step・euler・2MP・PixelHead）$/,
  );
  const kept = desk.jobs[0].prompt!;
  expect(panel.querySelector("pre")?.textContent).toBe(kept);

  // put back by its words, with its model
  await toWorkbench();
  await chooseModel("画像 A");
  await unfold(card);
  await jobMenuAct(detail(), "条件を丸ごと読み込む");
  await waitFor(() => expect(checkedModels()).toEqual(["画像 Q"]));
  expect(stillWords().value).toBe("猫に帽子をかぶせる");
});

it("a ComfyUI that lacks the pixel head says so on the card", async () => {
  await ready(desk);
  await pickKind("静止画");
  await fill(stillWords(), "猫の毛を白くする");
  await chooseModel("画像 Q");
  const job = await send(desk);
  expect(sent().get("model")).toBe("画像 Q");
  // ComfyUI has no node of the pixel head: the desk says what it lacks (tests/desk.rs)
  desk.becomes(job.id, "still-failed");
  await poll();
  const failed = () => cardOf("猫の毛を白くする");
  await waitFor(() =>
    expect(standing(failed())).toBe("ComfyUI で静止画を作れませんでした"),
  );
  const panel = await unfold(failed());
  await fireEvent.click(within(panel).getByText("詳しく"));
  expect(panel.textContent).toContain(
    "Node 'QwenImage21PixelDecode' not found. The custom node may not be installed.",
  );
  // a model that is decoded by the VAE is made all the same: a take of it on the same card
  await toWorkbench();
  await chooseModel("画像 Q 35");
  await fireEvent.click(make());
  await waitFor(() =>
    expect(takesOf(job.id)).toEqual([{ model: "画像 Q 35" }]),
  );
  expect(cards()).toHaveLength(1);
});
