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
  cardOf,
  cards,
  checkedModels,
  chooseFiles,
  chooseModel,
  detail,
  fill,
  fire,
  make,
  media,
  offeredModels,
  opener,
  orderStill,
  pencil,
  pickKind,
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

/** The radio of what the form makes. */
const kind = (name: "動画" | "静止画") =>
  screen.getByRole<HTMLInputElement>("radio", { name });
/** What the model checkboxes offer, in order. */
const offered = () => offeredModels();
/** The still an open card shows. */
const picture = (card: HTMLElement) =>
  within(card).getByRole("img", { name: /^出来た静止画/ });
/** Whether the form has a slot of this name. */
const hasSlot = (name: string) =>
  screen.queryAllByRole("group", { name }).length > 0;
/** The buttons of a card's row of choices: where a picture can be sent. */
const sentTo = (choices: HTMLElement) =>
  [...choices.querySelectorAll(".ends button")].map((one) =>
    one.textContent?.trim(),
  );
const sendTo = (choices: HTMLElement, name: string) =>
  within(choices).getByRole("button", { name });

/** Chooses the depot's picture 執務室 as the next reference picture: of a video, or of the first row of a still. */
async function officeAsRef() {
  if (kind("静止画").checked) {
    await fireEvent.click(addRef(1));
  } else {
    const empty = screen.getAllByRole("group", { name: "設定画" }).at(-1)!;
    await fireEvent.click(within(empty).getByRole("button"));
  }
  const picker = screen.getByRole("dialog", { name: "設定画を選ぶ" });
  await fireEvent.click(within(picker).getByRole("tab", { name: "depot" }));
  await fireEvent.click(
    await within(picker).findByRole("button", { name: "執務室" }),
  );
  await fireEvent.click(
    within(picker).getByRole("button", { name: "1 枚を入れる" }),
  );
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "設定画を選ぶ" })).toBeNull(),
  );
}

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

/** Opens the frames of an open card's video. */
async function openFrames(card: HTMLElement) {
  await fireEvent.click(
    within(card).getByRole("button", { name: "コマを切り出す" }),
  );
  readVideo(card);
  return within(card).getByRole("group", { name: "コマを切り出す" });
}

/** Steps to the next frame, as its button and the seek of the video do. */
async function nextFrame(cut: HTMLElement, card: HTMLElement) {
  await fireEvent.click(within(cut).getByRole("button", { name: "次のコマ" }));
  fire(card.querySelector("video")!, "timeupdate");
}

const frameAt = (cut: HTMLElement) =>
  within(cut).getByRole("status", { name: "コマ" }).textContent;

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

it("the form orders a video or a still, and shows what each takes", async () => {
  await ready(desk);
  expect(kind("動画").checked).toBe(true);
  await fill(words(), "猫が振り向く");
  await pickKind("静止画");
  expect(kind("静止画").checked).toBe(true);
  expect(stillWords().value, "the words stay").toBe("猫が振り向く");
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

  // back to a video: what it takes is there again, and the picture to change is the
  // one the video begins with
  await pickKind("動画");
  expect((words() as HTMLTextAreaElement).value).toBe("猫が振り向く");
  expect(screen.getByRole("group", { name: "長さ" })).toBeTruthy();
  expect(hasSlot("開始画")).toBe(true);
  expect(hasSlot("終了画")).toBe(true);
  expect(hasSlot("元画像")).toBe(false);
  expect(
    within(slot("開始画")).getByRole("button", { name: "開始画を替える" }),
  ).toBeTruthy();
  expect(offered()).toEqual(["本体 A", "本体 B"]);
  await pickKind("静止画");
  expect(
    within(slot("元画像")).getByRole("button", { name: "元画像を替える" }),
  ).toBeTruthy();
});

it("the picture a video begins with is the picture a still changes", async () => {
  await ready(desk);
  await pictureInto("開始画", "開始画を選ぶ", png("wide.png"));
  await pictureInto("終了画", "終了画を選ぶ", png("tall.png"));
  const start = shown("開始画");

  // a still changes the picture the video began with, and takes no last picture
  await pickKind("静止画");
  expect(shown("元画像")).toBe(start);
  expect(hasSlot("終了画")).toBe(false);
  await fill(stillWords(), "猫の毛を白くする");
  const still = await send(desk);
  await made(still, "still");
  // the order is a still's, with the picture it changes and no ends; the sizes the desk
  // keeps of them are tests/desk.rs's
  const ordered = sent();
  expect(ordered.get("kind")).toBe("still");
  expect(files(ordered, "base")).toEqual(["wide.png"]);
  expect(ordered.has("first")).toBe(false);
  expect(ordered.has("last")).toBe(false);

  // back to a video: both ends are there as they were left
  await pickKind("動画");
  expect(shown("開始画")).toBe(start);
  expect(
    within(slot("終了画")).getByRole("button", { name: "終了画を替える" }),
  ).toBeTruthy();

  // the other way round: what a still is to change is what the video begins with
  await pickKind("静止画");
  await pictureInto("元画像", "元画像を選ぶ", png("other-tall.png"));
  const other = shown("元画像");
  expect(other).not.toBe(start);
  await pickKind("動画");
  expect(shown("開始画")).toBe(other);
  await orderVideo("猫が振り向く");
  const video = sent();
  expect(video.has("kind"), "an order that names no kind is a video").toBe(
    false,
  );
  expect(video.has("base")).toBe(false);
  expect(files(video, "first")).toEqual(["other-tall.png"]);
  expect(files(video, "last")).toEqual(["tall.png"]);

  // taken off under the one, it is gone under the other
  await fireEvent.click(
    within(slot("開始画")).getByRole("button", { name: "開始画を外す" }),
  );
  await pickKind("静止画");
  expect(shown("元画像")).toBeNull();
  await pickKind("動画");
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
  const save = within(panel).getByRole("link", { name: "保存する" });
  expect(save.getAttribute("href")).toBe(`/api/jobs/${id}/still?download`);
  expect(save.getAttribute("download")).toBe(`${id}.png`);

  await fireEvent.click(within(panel).getByText("詳しく"));
  expect(panel.querySelector(".made")?.textContent).toMatch(
    /^seed \d+・画像 B（3 step・euler・2MP）$/,
  );
  expect(panel.querySelector("pre")?.textContent).toContain(
    "Make it: 猫の毛を白くする.",
  );

  // once more: another take of the still; the desk makes it with the same picture and the
  // same model (tests/desk.rs)
  await fireEvent.click(
    within(panel).getByRole("button", { name: "同じ内容でもう一度作る" }),
  );
  expect(
    desk.asked.filter((one) => one.path === `/api/jobs/${id}/takes`),
  ).toHaveLength(1);
  desk.becomes(id, "still-again");
  await poll();
  await waitFor(() =>
    expect(takePill(detail(), 2).getAttribute("aria-label")).toMatch(
      /^候補 2・出来た/,
    ),
  );
  expect(cards()).toHaveLength(1);

  // put back to be changed: the form is that of a still, with its words and its picture,
  // which is the picture a video begins with
  await toWorkbench();
  await pickKind("動画");
  await unfold(cardOf("猫の毛を白くする"));
  await fireEvent.click(
    within(detail()).getByRole("button", {
      name: "直して作る",
    }),
  );
  await waitFor(() => expect(kind("静止画").checked).toBe(true));
  expect(stillWords().value).toBe("猫の毛を白くする");
  // a copy of the picture the job changed, which the form holds as its own
  await waitFor(() => expect(shown("元画像")).toMatch(/^blob:/));
  const changed = shown("元画像");
  expect(checkedModels()).toEqual(["画像 B"]);
  await pickKind("動画");
  expect(shown("開始画")).toBe(changed);
  await pickKind("静止画");

  // a page that is opened now offers the image model the desk offers first (the first of its
  // settings, tests/desk.rs), whichever that is, and the video model as it was
  desk.info.default_image_model = "画像 B";
  cleanup();
  await ready(desk);
  expect(checkedModels()).not.toEqual(["画像 B"]);
  await pickKind("静止画");
  expect(checkedModels()).toEqual(["画像 B"]);
});

it("a frame of a video becomes the picture a still changes", async () => {
  await ready(desk);
  const first = await orderVideo("一本目");
  const card = cardOf("一本目");
  const panel1 = await unfold(card);
  const cut1 = await openFrames(panel1);
  // the form orders a video: the frame goes to one of its pictures
  expect(sentTo(cut1)).toEqual(["開始画", "終了画", "設定画"]);
  // turned to a still in the workbench, the choices follow on the detail stage
  await toWorkbench();
  await pickKind("静止画");
  const panel2 = await unfold(card);
  const cut2 = await openFrames(panel2);
  expect(sentTo(cut2)).toEqual(["元画像", "設定画"]);
  await nextFrame(cut2, panel2);
  expect(frameAt(cut2)).toBe("2 / 24");
  const drawn = canvases();
  await fireEvent.click(sendTo(cut2, "元画像"));

  // the form goes on ordering a still, and holds the frame as the picture to change
  await waitFor(() =>
    expect(
      within(slot("元画像")).getByRole("button", { name: "元画像を替える" }),
    ).toBeTruthy(),
  );
  expect(kind("静止画").checked).toBe(true);
  await fill(stillWords(), "猫を白くする");
  await chooseModel("画像 A");
  const still = await send(desk);
  await waitFor(() => expect(cards()).toHaveLength(2));
  await made(still, "still");

  const ordered = sent();
  expect(ordered.get("kind")).toBe("still");
  // a frame of the video, drawn at its size; the size the desk keeps is tests/desk.rs's
  expect(files(ordered, "base")).toEqual([`${first.id}-002.png`]);
  expect(drawn).toEqual([[160, 96]]);
  expect(ordered.get("model")).toBe("画像 A");
});

it("frames go after the reference pictures there, as far as the order has room", async () => {
  await ready(desk);
  const first = await orderVideo("一本目");
  await officeAsRef();
  const card = cardOf("一本目");
  const panel1 = await unfold(card);
  const cut1 = await openFrames(panel1);
  const drawn = canvases();
  await nextFrame(cut1, panel1);
  await fireEvent.click(sendTo(cut1, "設定画"));
  await waitFor(() => expect(shown("設定画 2")).toMatch(/^blob:/));
  const second = shown("設定画 2");

  const panel2 = await unfold(card);
  const cut2 = await openFrames(panel2);
  for (let step = 0; step < 4; step += 1) {
    await nextFrame(cut2, panel2);
  }
  expect(frameAt(cut2)).toBe("5 / 24");
  await fireEvent.click(sendTo(cut2, "設定画"));

  // the one that was there stays first, and the frames follow in the order they were sent
  await waitFor(() => expect(shown("設定画 3")).toMatch(/^blob:/));
  expect(shown("設定画 1")).toMatch(/^\/api\/depot\/thumb\//);
  expect(shown("設定画 2")).toBe(second);
  const third = shown("設定画 3");
  expect(third).not.toBe(second);
  expect(kind("動画").checked).toBe(true);
  expect(screen.queryByRole("alert")).toBeNull();

  // a video of this desk takes as many as its info says (9): the rest are files, and one
  // more frame is not put in, which is said
  const room = desk.info.max_refs;
  const empty = screen.getAllByRole("group", { name: "設定画" }).at(-1)!;
  await fireEvent.click(within(empty).getByRole("button"));
  await fireEvent.click(
    within(screen.getByRole("dialog", { name: "設定画を選ぶ" })).getByRole(
      "button",
      { name: "ファイルから" },
    ),
  );
  await chooseFiles(
    Array.from({ length: room - 3 }, (_, n) => png(`more-${n + 1}.png`)),
  );
  await waitFor(() => expect(shown(`設定画 ${room}`)).toMatch(/^blob:/));
  const last = shown(`設定画 ${room}`);
  expect(screen.queryByRole("alert")).toBeNull();
  const panel3 = await unfold(card);
  const cut3 = await openFrames(panel3);
  await nextFrame(cut3, panel3);
  await fireEvent.click(sendTo(cut3, "設定画"));
  await waitFor(() =>
    expect(screen.getByRole("alert").textContent).toBe(
      `設定画は ${room} 枚までです（1 枚は入れませんでした）`,
    ),
  );
  expect(screen.getAllByRole("group", { name: /^設定画/ })).toHaveLength(room);
  expect(shown("設定画 3")).toBe(third);
  expect(shown(`設定画 ${room}`)).toBe(last);

  await orderVideo("二本目");
  await waitFor(() => expect(cards()).toHaveLength(2));
  // the depot's picture, then the two frames, drawn at the size of the video; the sizes the
  // desk keeps are tests/desk.rs's
  const refs = files(sent(), "ref");
  expect(refs.slice(0, 3)).toEqual([
    "depot:threejs/office.png",
    `${first.id}-002.png`,
    `${first.id}-005.png`,
  ]);
  expect(refs).toHaveLength(room);
  expect(drawn.slice(0, 2)).toEqual([
    [160, 96],
    [160, 96],
  ]);
});

it("a still is used next as a picture of what the form orders, which goes on ordering it", async () => {
  await ready(desk);
  const still = await orderStill(desk, "窓辺で眠る猫");
  // the card of the still, whatever is ordered after it
  const card = () => document.getElementById(`job-${still.id}`)!;
  const openUse = async () => {
    const panel = await unfold(card());
    const use = within(panel).getByRole("button", { name: "次に使う" });
    await fireEvent.click(use);
    return within(panel).getByRole("group", { name: "この静止画を次に使う" });
  };
  const panel0 = await unfold(card());
  const use0 = within(panel0).getByRole("button", { name: "次に使う" });
  expect(use0.getAttribute("aria-expanded")).toBe("false");
  await fireEvent.click(use0);
  expect(use0.getAttribute("aria-expanded")).toBe("true");
  const next0 = within(panel0).getByRole("group", {
    name: "この静止画を次に使う",
  });
  // the form orders a still: the still is changed once more, or is one of its references
  expect(sentTo(next0)).toEqual(["元画像", "設定画"]);

  // a reference picture goes after the one there; the picture to change stays as it was
  await toWorkbench();
  await pictureInto("元画像", "元画像を選ぶ");
  const base = shown("元画像");
  await officeAsRef();
  await fireEvent.click(sendTo(await openUse(), "設定画"));
  await waitFor(() => expect(rowPictures(1)[1]).toMatch(/^blob:/));
  expect(kind("静止画").checked).toBe(true);
  expect(rowPictures(1)[0]).toMatch(/^\/api\/depot\/thumb\//);
  // a copy of the still of the take on show, which the form holds as its own
  expect(shown("元画像")).toBe(base);

  // the picture to change: the still once more
  await fireEvent.click(sendTo(await openUse(), "元画像"));
  await waitFor(() => expect(shown("元画像")).not.toBe(base));
  expect(kind("静止画").checked).toBe(true);
  expect(shown("元画像")).toMatch(/^blob:/);
  await fill(stillWords(), "猫に帽子をかぶせる");
  const changed = await send(desk);
  await waitFor(() => expect(cards()).toHaveLength(2));
  await made(changed, "still");
  const ordered = sent();
  expect(ordered.get("kind")).toBe("still");
  // a copy of the still, named as it is saved; the size the desk keeps is tests/desk.rs's
  expect(files(ordered, "base")).toEqual([`${still.id}.png`]);
  expect(files(ordered, "ref")).toEqual([
    "depot:threejs/office.png",
    `${still.id}.png`,
  ]);

  // the form orders a video: the still is one of its ends; the form stays a video
  await pickKind("動画");
  const nextVideo = await openUse();
  expect(sentTo(nextVideo)).toEqual(["開始画", "終了画", "設定画"]);
  await fireEvent.click(sendTo(nextVideo, "終了画"));
  await waitFor(() => expect(shown("終了画")).toMatch(/^blob:/));
  expect(kind("動画").checked).toBe(true);
  await pictureInto("開始画", "開始画を選ぶ");
  const chosen = shown("開始画");
  await fireEvent.click(sendTo(await openUse(), "開始画"));
  await waitFor(() => expect(shown("開始画")).not.toBe(chosen));
  expect(kind("動画").checked).toBe(true);
  expect(shown("開始画")).toMatch(/^blob:/);
  await orderVideo("猫が起きる");
  const video = sent();
  expect(video.has("kind")).toBe(false);
  expect(files(video, "first")).toEqual([`${still.id}.png`]);
  expect(files(video, "ref")).toHaveLength(2);
  const finalPanel = await unfold(card());
  const useBtn = within(finalPanel).getByRole("button", { name: "次に使う" });
  await fireEvent.click(useBtn);
  expect(
    within(finalPanel).getByRole("group", { name: "この静止画を次に使う" }),
  ).toBeTruthy();
  await fireEvent.click(useBtn);
  expect(
    within(finalPanel).queryByRole("group", { name: "この静止画を次に使う" }),
  ).toBeNull();
});

it("a still is ordered and used next with the keyboard alone", async () => {
  await ready(desk);
  within(slot("開始画")).getByRole("button").focus();
  await press("Tab", { shiftKey: true });
  expect(document.activeElement).toBe(kind("動画"));
  await press("ArrowRight");
  expect(kind("静止画").checked).toBe(true);
  // the picture to change comes first, then the rows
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
  // the detail stage is opened from the keyboard as well
  opener(card).focus();
  await press("Enter");
  expect(picture(detail())).toBeTruthy();

  // what the still is used as next: opened and chosen from the keyboard
  within(detail()).getByRole("button", { name: "次に使う" }).focus();
  await press("Enter");
  const next = within(detail()).getByRole("group", {
    name: "この静止画を次に使う",
  });
  await waitFor(() =>
    expect(document.activeElement).toBe(sendTo(next, "元画像")),
  );
  await press("Tab");
  expect(document.activeElement).toBe(sendTo(next, "設定画"));
  await press("Enter");
  await waitFor(() => expect(rowPictures(1)).toHaveLength(1));
  expect(kind("静止画").checked).toBe(true);
  await waitFor(() => expect(document.activeElement).not.toBe(document.body));

  // open again and send as base image
  opener(card).focus();
  await press("Enter");
  within(detail()).getByRole("button", { name: "次に使う" }).focus();
  await press("Enter");
  const next2 = within(detail()).getByRole("group", {
    name: "この静止画を次に使う",
  });
  await waitFor(() =>
    expect(document.activeElement).toBe(sendTo(next2, "元画像")),
  );
  await press("Enter");
  await waitFor(() =>
    expect(
      within(slot("元画像")).getByRole("button", { name: "元画像を替える" }),
    ).toBeTruthy(),
  );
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
  expect(kind("静止画").checked).toBe(true);
});

it("reference pictures that are too many for what is ordered are said before the order is sent", async () => {
  await ready(desk);
  await fill(words(), "猫に帽子をかぶせる");
  // as many reference pictures as a video takes (9), one more than a still takes (8)
  const room = desk.info.max_refs;
  const holder = screen.getByRole("group", { name: "設定画" });
  await fireEvent.click(within(holder).getByRole("button"));
  await fireEvent.click(
    within(screen.getByRole("dialog", { name: "設定画を選ぶ" })).getByRole(
      "button",
      { name: "ファイルから" },
    ),
  );
  await chooseFiles(
    Array.from({ length: room }, (_, n) => png(`ref${n + 1}.png`)),
  );
  const changers = () =>
    screen.queryAllByRole("button", { name: /^設定画 \dを替える$/ });
  await waitFor(() => expect(changers()).toHaveLength(room));
  await pickKind("静止画");
  expect(rowPictures(1), "the pictures stay in the form").toHaveLength(room);
  await fireEvent.click(make());
  await waitFor(() =>
    expect(screen.getByRole("alert").textContent).toBe(
      `設定画は ${desk.info.max_still_pictures} 枚までです（1 枚を外してください）`,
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
  await fireEvent.click(pencil(detail()));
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
