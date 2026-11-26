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
  cardOf,
  cards,
  chooseFiles,
  fill,
  fire,
  make,
  media,
  open,
  opener,
  png,
  poll,
  press,
  ready,
  slot,
  standing,
  tab,
  takePill,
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
/** Chooses what the form makes with the mouse: its name is what is pressed. */
const pickKind = (name: "動画" | "静止画") =>
  fireEvent.click(
    within(screen.getByRole("group", { name: "作る物" })).getByText(name, {
      exact: true,
    }),
  );
const stillWords = () =>
  screen.getByRole<HTMLTextAreaElement>("textbox", {
    name: "どんな絵にするか",
  });
const stillPrompt = () =>
  screen.getByRole<HTMLTextAreaElement>("textbox", { name: "静止画の prompt" });
/** The select of the form that names the model. */
const model = () =>
  screen.getByRole<HTMLSelectElement>("combobox", { name: "モデル" });
/** What the select offers, in its order. */
const offered = () => [...model().options].map((one) => one.textContent);
const chooseModel = (name: string) =>
  fireEvent.change(model(), { target: { value: name } });
/** The still an open card shows. */
const picture = (card: HTMLElement) =>
  within(card).getByRole("img", { name: /^出来た静止画/ });
/** Whether the form has a slot of this name. */
const hasSlot = (name: string) =>
  screen.queryAllByRole("group", { name }).length > 0;
/** Where the picture in the (first) slot called `name` is shown from; `null` while it holds none. */
const shown = (name: string) =>
  screen
    .getAllByRole("group", { name })[0]
    .querySelector("img")
    ?.getAttribute("src") ?? null;
/** The buttons of a card's row of choices: where a picture can be sent. */
const sentTo = (choices: HTMLElement) =>
  [...choices.querySelectorAll(".ends button")].map((one) =>
    one.textContent?.trim(),
  );
const sendTo = (choices: HTMLElement, name: string) =>
  within(choices).getByRole("button", { name });
/** The words that say the prompt was written from another order. */
const OUTDATED = "指示や絵を変えた分は、書かせ直すと prompt に入ります";
/** The switch that has the form made with its prompt as it is. */
const switchEditing = () =>
  fireEvent.click(screen.getByText("prompt を直してから作る"));
const write = () =>
  fireEvent.click(screen.getByRole("button", { name: "prompt を書かせる" }));

/** Puts `file` into the (first) slot called `name`, through the window called `title`. */
async function pictureInto(name: string, title: string, file = png()) {
  const holder = screen.getAllByRole("group", { name })[0];
  await fireEvent.click(within(holder).getAllByRole("button")[0]);
  const picker = screen.getByRole("dialog", { name: title });
  await fireEvent.click(
    within(picker).getByRole("button", { name: "ファイルから" }),
  );
  await chooseFiles([file]);
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: title })).toBeNull(),
  );
}

/** Chooses the depot's picture 執務室 as the next reference picture. */
async function officeAsRef() {
  const empty = screen.getAllByRole("group", { name: "設定画" }).at(-1)!;
  await fireEvent.click(within(empty).getByRole("button"));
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
/** The names of the files an order hands in for `field`. */
const files = (form: FormData, field: string) =>
  form.getAll(field).map((one) => (one instanceof File ? one.name : one));

/** Presses 作る, and answers with the job the desk made of it. */
async function placed(): Promise<Job> {
  const before = desk.jobs.length;
  await fireEvent.click(make());
  await waitFor(() => expect(desk.jobs).toHaveLength(before + 1));
  return desk.jobs[before];
}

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

/** Orders a still from words alone and has it made. */
async function orderStill(text: string) {
  await pickKind("静止画");
  await fill(stillWords(), text);
  const job = await placed();
  await made(job, "still");
  return job;
}

/** Orders a video and has it made: its card holds the video. */
async function orderVideo(text: string) {
  await fill(words(), text);
  const job = await placed();
  const card = await made(job, "done");
  expect(card.querySelector("video")).not.toBeNull();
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
  expect(hasSlot("設定画")).toBe(true);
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
  const still = await placed();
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
  const job = await placed();
  const card = await made(job, "still");
  expect(card.getAttribute("data-phase")).toBe("done");
  await unfold(card);
  // the still the desk serves for its take (tests/desk.rs reads it as a PNG)
  expect(picture(card).getAttribute("src")).toBe(
    `/api/jobs/${job.id}/takes/1/still`,
  );
  expect(card.querySelector("video")).toBeNull();
  expect(card.querySelector(".words")?.textContent).toBe("猫の毛を白くする");
  expect(card.querySelector(".meta")?.textContent).toMatch(/・静止画$/);
  expect(within(card).getByRole("img", { name: "元画像" })).toBeTruthy();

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
    within(card)
      .getByRole("link", { name: /^出来た静止画/ })
      .getAttribute("href"),
  ).toBe(`/api/jobs/${id}/takes/1/still`);
  const save = within(card).getByRole("link", { name: "保存する" });
  expect(save.getAttribute("href")).toBe(`/api/jobs/${id}/still?download`);
  expect(save.getAttribute("download")).toBe(`${id}.png`);

  await fireEvent.click(within(card).getByText("詳しく"));
  expect(card.querySelector(".made")?.textContent).toMatch(
    /^seed \d+・画像 B（3 step・euler・2MP）$/,
  );
  expect(card.querySelector("pre")?.textContent).toContain(
    "Make it: 猫の毛を白くする.",
  );

  // once more: another take of the still; the desk makes it with the same picture and the
  // same model (tests/desk.rs)
  await fireEvent.click(
    within(card).getByRole("button", { name: "同じ内容でもう一度作る" }),
  );
  expect(
    desk.asked.filter((one) => one.path === `/api/jobs/${id}/takes`),
  ).toHaveLength(1);
  desk.becomes(id, "still-again");
  await poll();
  await waitFor(() =>
    expect(
      takePill(cardOf("猫の毛を白くする"), 2).getAttribute("aria-label"),
    ).toMatch(/^候補 2・出来た/),
  );
  expect(cards()).toHaveLength(1);

  // put back to be changed: the form is that of a still, with its words and its picture,
  // which is the picture a video begins with
  await pickKind("動画");
  await unfold(cardOf("猫の毛を白くする"));
  await fireEvent.click(
    within(cardOf("猫の毛を白くする")).getByRole("button", {
      name: "直して作る",
    }),
  );
  await waitFor(() => expect(kind("静止画").checked).toBe(true));
  expect(stillWords().value).toBe("猫の毛を白くする");
  // a copy of the picture the job changed, which the form holds as its own
  await waitFor(() => expect(shown("元画像")).toMatch(/^blob:/));
  const changed = shown("元画像");
  expect(model().value).toBe("画像 B");
  await pickKind("動画");
  expect(shown("開始画")).toBe(changed);
  await pickKind("静止画");

  // a page that is opened now offers the image model that was sent last (the desk names it,
  // tests/desk.rs), and the video model as it was
  desk.info.default_image_model = "画像 B";
  cleanup();
  await ready(desk);
  expect(model().value).not.toBe("画像 B");
  await pickKind("静止画");
  expect(model().value).toBe("画像 B");
});

it("a frame of a video becomes the picture a still changes", async () => {
  await ready(desk);
  const first = await orderVideo("一本目");
  const card = cardOf("一本目");
  await unfold(card);
  const cut = await openFrames(card);
  // the form orders a video: the frame goes to one of its pictures
  expect(sentTo(cut)).toEqual(["開始画", "終了画", "設定画"]);
  // turned to a still with the choices open, they follow at once, and back again
  await pickKind("静止画");
  expect(sentTo(cut)).toEqual(["元画像", "設定画"]);
  await pickKind("動画");
  expect(sentTo(cut)).toEqual(["開始画", "終了画", "設定画"]);
  await pickKind("静止画");
  expect(sentTo(cut)).toEqual(["元画像", "設定画"]);
  await nextFrame(cut, card);
  expect(frameAt(cut)).toBe("2 / 24");
  const drawn = canvases();
  await fireEvent.click(sendTo(cut, "元画像"));

  // the form goes on ordering a still, and holds the frame as the picture to change
  await waitFor(() =>
    expect(
      within(slot("元画像")).getByRole("button", { name: "元画像を替える" }),
    ).toBeTruthy(),
  );
  expect(kind("静止画").checked).toBe(true);
  await fill(stillWords(), "猫を白くする");
  await chooseModel("画像 A");
  const still = await placed();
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
  await unfold(card);
  const cut = await openFrames(card);
  const drawn = canvases();
  await nextFrame(cut, card);
  await fireEvent.click(sendTo(cut, "設定画"));
  await waitFor(() => expect(shown("設定画 2")).toMatch(/^blob:/));
  const second = shown("設定画 2");
  for (let step = 0; step < 3; step += 1) {
    await nextFrame(cut, card);
  }
  expect(frameAt(cut)).toBe("5 / 24");
  await fireEvent.click(sendTo(cut, "設定画"));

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
  await nextFrame(cut, card);
  await fireEvent.click(sendTo(cut, "設定画"));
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
  const still = await orderStill("窓辺で眠る猫");
  // the card of the still, whatever is ordered after it
  const card = () => document.getElementById(`job-${still.id}`)!;
  await unfold(card());
  const use = () => within(card()).getByRole("button", { name: "次に使う" });
  expect(use().getAttribute("aria-expanded")).toBe("false");
  await fireEvent.click(use());
  expect(use().getAttribute("aria-expanded")).toBe("true");
  const next = () =>
    within(card()).getByRole("group", { name: "この静止画を次に使う" });
  // the form orders a still: the still is changed once more, or is one of its references
  expect(sentTo(next())).toEqual(["元画像", "設定画"]);

  // a reference picture goes after the one there; the picture to change stays as it was
  await pictureInto("元画像", "元画像を選ぶ");
  const base = shown("元画像");
  await officeAsRef();
  await fireEvent.click(sendTo(next(), "設定画"));
  await waitFor(() => expect(shown("設定画 2")).toMatch(/^blob:/));
  expect(kind("静止画").checked).toBe(true);
  expect(shown("設定画 1")).toMatch(/^\/api\/depot\/thumb\//);
  // a copy of the still of the take on show, which the form holds as its own
  expect(shown("元画像")).toBe(base);

  // the picture to change: the still once more
  await fireEvent.click(sendTo(next(), "元画像"));
  await waitFor(() => expect(shown("元画像")).not.toBe(base));
  expect(kind("静止画").checked).toBe(true);
  expect(shown("元画像")).toMatch(/^blob:/);
  await fill(stillWords(), "猫に帽子をかぶせる");
  const changed = await placed();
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
  expect(sentTo(next())).toEqual(["開始画", "終了画", "設定画"]);
  await fireEvent.click(sendTo(next(), "終了画"));
  await waitFor(() => expect(shown("終了画")).toMatch(/^blob:/));
  expect(kind("動画").checked).toBe(true);
  await pictureInto("開始画", "開始画を選ぶ");
  const chosen = shown("開始画");
  await fireEvent.click(sendTo(next(), "開始画"));
  await waitFor(() => expect(shown("開始画")).not.toBe(chosen));
  expect(kind("動画").checked).toBe(true);
  expect(shown("開始画")).toMatch(/^blob:/);
  await orderVideo("猫が起きる");
  const video = sent();
  expect(video.has("kind")).toBe(false);
  expect(files(video, "first")).toEqual([`${still.id}.png`]);
  expect(files(video, "ref")).toHaveLength(2);
  await fireEvent.click(use());
  expect(
    within(card()).queryByRole("group", { name: "この静止画を次に使う" }),
  ).toBeNull();
});

it("a still is ordered and used next with the keyboard alone", async () => {
  await ready(desk);
  words().focus();
  await press("Tab", { shiftKey: true });
  expect(document.activeElement).toBe(kind("動画"));
  await press("ArrowRight");
  expect(kind("静止画").checked).toBe(true);
  await press("Tab");
  expect(document.activeElement).toBe(stillWords());
  await fill(stillWords(), "窓辺で眠る猫");
  await press("Enter", { ctrlKey: true });
  await waitFor(() => expect(desk.jobs).toHaveLength(1));
  const card = await made(desk.jobs[0], "still");
  // the card is opened from the keyboard as well
  opener(card).focus();
  await press("Enter");
  expect(picture(card)).toBeTruthy();

  // what the still is used as next: opened, chosen and closed from the keyboard
  within(card).getByRole("button", { name: "次に使う" }).focus();
  await press("Enter");
  const next = within(card).getByRole("group", {
    name: "この静止画を次に使う",
  });
  await waitFor(() =>
    expect(document.activeElement).toBe(sendTo(next, "元画像")),
  );
  await press("Tab");
  expect(document.activeElement).toBe(sendTo(next, "設定画"));
  await press("Enter");
  await waitFor(() =>
    expect(
      screen.getAllByRole("button", { name: "設定画を替える" }),
    ).toHaveLength(1),
  );
  expect(kind("静止画").checked).toBe(true);
  expect(document.activeElement, "the focus stays where it was pressed").toBe(
    sendTo(next, "設定画"),
  );
  await press("Tab", { shiftKey: true });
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
  await orderStill("窓辺で眠る猫");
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
  expect(changers(), "the pictures stay in the form").toHaveLength(room);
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
  // one less, and the still is made
  await fireEvent.click(
    within(slot(`設定画 ${room}`)).getByRole("button", { name: /外す/ }),
  );
  const job = await placed();
  await made(job, "still");
  expect(files(sent(), "ref")).toHaveLength(room - 1);
});

it("a still is made by a model of the third family, which reads its pictures under its own tags", async () => {
  await ready(desk);
  await pickKind("静止画");
  await fill(stillWords(), "猫に帽子をかぶせる");
  await pictureInto("元画像", "元画像を選ぶ", png("cat.png"));
  await pictureInto("設定画", "設定画を選ぶ", png("hat.png"));
  await chooseModel("画像 Q");
  const job = await placed();
  const card = await made(job, "still");
  await unfold(card);
  expect(picture(card).getAttribute("src")).toBe(
    `/api/jobs/${job.id}/takes/1/still`,
  );

  // the order names the model and its pictures in their places; how the LLM and ComfyUI are
  // told them, by the tags of the model, is tests/desk.rs's
  const ordered = sent();
  expect(ordered.get("model")).toBe("画像 Q");
  expect(files(ordered, "base")).toEqual(["cat.png"]);
  expect(files(ordered, "ref")).toEqual(["hat.png"]);

  await fireEvent.click(within(card).getByText("詳しく"));
  expect(card.querySelector(".made")?.textContent).toMatch(
    /^seed \d+・画像 Q（3 step・euler・2MP・PixelHead）$/,
  );
  const kept = desk.jobs[0].prompt!;
  expect(card.querySelector("pre")?.textContent).toBe(kept);

  // put back with its prompt to be changed: the model, and the prompt the desk wrote
  await chooseModel("画像 A");
  await fireEvent.click(
    within(card).getByRole("button", { name: "この prompt を直して作る" }),
  );
  await waitFor(() => expect(model().value).toBe("画像 Q"));
  expect(stillWords().value).toBe("猫に帽子をかぶせる");
  expect(stillPrompt().value).toBe(kept);
});

it("a prompt written for one image model is made by another: its tags are rewritten for it", async () => {
  await ready(desk);
  await pickKind("静止画");
  await fill(stillWords(), "猫の毛を白くする");
  await pictureInto("元画像", "元画像を選ぶ");
  await chooseModel("画像 A");
  await switchEditing();
  await write();
  await waitFor(() =>
    expect(stillPrompt().value).toMatch(/^Make it: 猫の毛を白くする\./),
  );
  const written = stillPrompt().value;
  const asked = () => desk.asked.filter((one) => one.path === "/api/prompts");
  expect((asked()[0].body as FormData).get("model")).toBe("画像 A");

  // another model is chosen: the prompt stays as the user sees it, and nothing asks to
  // write it anew
  await chooseModel("画像 Q");
  expect(stillPrompt().value).toBe(written);
  expect(screen.queryByText(OUTDATED)).toBeNull();
  const job = await placed();
  const card = await made(job, "still");
  await unfold(card);
  expect(picture(card)).toBeTruthy();
  // the prompt goes as it stands, for the model chosen; the desk sends ComfyUI the tags the
  // model reads (tests/desk.rs), and the card shows the prompt the desk kept
  expect(sent().get("prompt")).toBe(written);
  expect(sent().get("model")).toBe("画像 Q");
  await fireEvent.click(within(card).getByText("詳しく"));
  expect(card.querySelector("pre")?.textContent).toBe(desk.jobs[0].prompt);
  expect(asked(), "the LLM wrote once").toHaveLength(1);

  // written for the model of the third family: the page asks for it by its name
  await write();
  await waitFor(() => expect(asked()).toHaveLength(2));
  expect((asked()[1].body as FormData).get("model")).toBe("画像 Q");
  await waitFor(() =>
    expect(stillPrompt().value).toMatch(/^Make it: 猫の毛を白くする\./),
  );
  const plain = stillPrompt().value;
  // and is made by a model of the other form as it stands
  await chooseModel("画像 B");
  const other = await placed();
  await waitFor(() => expect(cards()).toHaveLength(2));
  await made(other, "still");
  expect(sent().get("prompt")).toBe(plain);
  expect(sent().get("model")).toBe("画像 B");
});

it("a ComfyUI that lacks the pixel head says so on the card", async () => {
  await ready(desk);
  await pickKind("静止画");
  await fill(stillWords(), "猫の毛を白くする");
  await chooseModel("画像 Q");
  const job = await placed();
  expect(sent().get("model")).toBe("画像 Q");
  // ComfyUI has no node of the pixel head: the desk says what it lacks (tests/desk.rs)
  desk.becomes(job.id, "still-failed");
  await poll();
  const failed = () => cardOf("猫の毛を白くする");
  await waitFor(() =>
    expect(standing(failed())).toBe("ComfyUI で静止画を作れませんでした"),
  );
  await unfold(failed());
  await fireEvent.click(within(failed()).getByText("詳しく"));
  expect(failed().textContent).toContain(
    "Node 'QwenImage21PixelDecode' not found. The custom node may not be installed.",
  );
  // a model that is decoded by the VAE is made all the same
  await chooseModel("画像 Q 35");
  const other = await placed();
  expect(sent().get("model")).toBe("画像 Q 35");
  await waitFor(() => expect(cards()).toHaveLength(2));
  await made(other, "still");
});
