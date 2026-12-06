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

it("drops the current video frame straight into 作業場 as a lossless KF候補", async () => {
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

  // Opening the created KF chip shows it: a still is made in image-desk now, not refined here
  await fireEvent.click(
    within(panel).getByRole("button", { name: createdKf.instruction }),
  );
  await waitFor(() => expect(detail().dataset.job).toBe(createdKf.id));
  expect(
    within(detail()).queryByRole("button", { name: "もう 1 段補正" }),
  ).toBeNull();
});

it("a still of before starts a 構図ガチャ in 1 tap", async () => {
  const still = desk.has("窓辺で眠る猫", "still");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));
  const card = () => document.getElementById(`job-${still.id}`)!;

  // ここからラフ動画 sends still into 開始画 of ラフ動画 mode (0.4MP 2step)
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
  expect(video.get("megapixels")).toBeNull();
  expect(video.get("steps")).toBe("2");
});
