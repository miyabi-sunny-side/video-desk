// The form keeps copies of the pictures it was handed: a job put back into it with the pencil,
// or a still used next, leaves it files of its own, which stay when that job or that take is
// deleted. In jsdom, on the stand-in for the desk. What the desk keeps of them (their sizes,
// the R18 zone, the depot) is tests/desk.rs's.
import {
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import type { DepotPicture } from "../lib/api";
import { fakeDesk, sample, type Desk } from "../testing/desk";
import {
  cardOf,
  cards,
  chooseFiles,
  fill,
  make,
  open,
  order,
  png,
  poll,
  ready,
  slot,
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

/** Where the picture in the slot `name` of the form is shown from; `null` when no slot of the name shows one. */
function shown(name: string): string | null {
  const pictures = screen
    .queryAllByRole("group", { name })
    .flatMap((one) => [...one.querySelectorAll("img")]);
  if (pictures.length > 1) {
    throw new Error(`${pictures.length} pictures are shown in ${name}`);
  }
  return pictures[0]?.getAttribute("src") ?? null;
}

/** Puts a picture from a file into the first slot called `name`, in place of the one there, through its window `title`. */
async function pictureInto(name: string, title: string) {
  await fireEvent.click(
    within(screen.getAllByRole("group", { name })[0]).getAllByRole("button")[0],
  );
  const picker = screen.getByRole("dialog", { name: title });
  await fireEvent.click(
    within(picker).getByRole("button", { name: "ファイルから" }),
  );
  await chooseFiles([png("picture.png")]);
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: title })).toBeNull(),
  );
}

/** Puts the depot's picture `name` into the slot of the reference pictures, through its window. */
async function fromDepot(name: string) {
  await fireEvent.click(within(slot("設定画")).getAllByRole("button")[0]);
  const picker = screen.getByRole("dialog", { name: "設定画を選ぶ" });
  await fireEvent.click(within(picker).getByRole("tab", { name: "depot" }));
  await fireEvent.click(await within(picker).findByRole("button", { name }));
  await fireEvent.click(
    within(picker).getByRole("button", { name: "1 枚を入れる" }),
  );
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "設定画を選ぶ" })).toBeNull(),
  );
}

/** The job the desk made of the order `text` is made: its card holds it. */
async function made(text: string, state = "done") {
  const job = desk.jobs.find((one) => one.instruction === text)!;
  desk.becomes(job.id, state);
  await poll();
  await waitFor(() =>
    expect(cardOf(text).getAttribute("data-phase")).toBe("done"),
  );
  return job;
}

/** The orders the page sent to the desk, as the forms they were sent as. */
const orders = () =>
  desk.asked
    .filter((one) => one.method === "POST" && one.path === "/api/jobs")
    .map((one) => one.body as FormData);

/** The asking for a prompt the page sent to the desk, as the forms they were sent as. */
const askings = () =>
  desk.asked
    .filter((one) => one.method === "POST" && one.path === "/api/prompts")
    .map((one) => one.body as FormData);

/** What the order `form` names as the picture of `field`: a file by its name, or what it says. */
function named(form: FormData, field: string): string[] {
  return form
    .getAll(field)
    .map((one) => (one instanceof File ? `file ${one.name}` : one));
}

/** No alert is on the page. */
const quiet = () => expect(screen.queryByRole("alert")).toBeNull();

/** Adds a label through the window the "+" opens, of the kind `r18` says. */
async function addLabel(name: string, r18: boolean) {
  await fireEvent.click(
    await screen.findByRole("button", { name: "ラベルを足す" }),
  );
  const dialog = screen.getByRole("dialog", { name: "ラベルを足す" });
  await fill(
    within(dialog).getByRole("textbox", { name: "ラベルの名前" }),
    name,
  );
  await fireEvent.change(
    within(dialog).getByRole("combobox", { name: "種類" }),
    {
      target: { value: String(r18) },
    },
  );
  await fireEvent.click(within(dialog).getByRole("button", { name: "足す" }));
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "ラベルを足す" })).toBeNull(),
  );
}

/** Deletes the job of a card of one take, after the question: `left` cards stay. */
async function deleteJob(card: HTMLElement, left: number) {
  await unfold(card);
  await fireEvent.click(within(card).getByRole("button", { name: "消す" }));
  const asking = screen.getByRole("dialog", { name: /を消す$/ });
  await fireEvent.click(within(asking).getByRole("button", { name: "消す" }));
  await waitFor(() => expect(cards()).toHaveLength(left));
}

/** The pencil of a card: it puts the card's job back into the form. */
const pencil = (card: HTMLElement) =>
  within(card).getByRole("button", { name: "直して作る" });

/** The switch under the words: on, the prompt of the form shows. */
const switchEditing = () =>
  fireEvent.click(
    screen.getByRole("switch", { name: "prompt を直してから作る" }),
  );
const prompt = () =>
  screen.getByRole<HTMLTextAreaElement>("textbox", { name: "動画の prompt" });
const write = () => screen.getByRole("button", { name: "prompt を書かせる" });

/** Orders a still from words alone and has the desk make it. */
async function orderStill(text: string) {
  await fireEvent.click(screen.getByRole("radio", { name: "静止画" }));
  await fill(screen.getByRole("textbox", { name: "どんな絵にするか" }), text);
  const before = desk.jobs.length;
  await fireEvent.click(make());
  await waitFor(() => expect(desk.jobs).toHaveLength(before + 1));
  return made(text, "still");
}

/** Lets the answers to `route` go, and waits until the page has a copy of what came: a file given a URL of its own. */
async function letGo(route: string) {
  const copied = vi.spyOn(URL, "createObjectURL");
  desk.release(route);
  await waitFor(() => expect(copied).toHaveBeenCalled());
}

/** A video made from three pictures: the first and the last from files, the reference picture from the depot. Then the page is opened anew, and the job put back into the form with the pencil. */
async function putBackThree() {
  await ready(desk);
  await fill(words(), "三枚の絵の動画");
  await pictureInto("開始画", "開始画を選ぶ");
  await pictureInto("終了画", "終了画を選ぶ");
  await fromDepot("執務室");
  await order(desk, "三枚の絵の動画");
  await made("三枚の絵の動画");
  cleanup();
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));
  const card = cards()[0];
  await unfold(card);
  await fireEvent.click(pencil(card));
  await waitFor(() =>
    expect((words() as HTMLTextAreaElement).value).toBe("三枚の絵の動画"),
  );
  for (const name of ["開始画", "終了画", "設定画"]) {
    await waitFor(() => expect(shown(name)).toMatch(/^blob:/));
  }
  return card;
}

it("a job put back into the form, ordered with other words and deleted, leaves the form its pictures to order again", async () => {
  const first = await putBackThree();
  await order(desk, "言葉を替えた二本目");
  await waitFor(() => expect(cards()).toHaveLength(2));
  await made("言葉を替えた二本目");

  // the video that was not liked is deleted, and the form is ordered once more
  await deleteJob(first, 1);
  await order(desk, "言葉を替えた三本目");
  await waitFor(() => expect(cards()).toHaveLength(2));
  await made("言葉を替えた三本目");
  const third = cardOf("言葉を替えた三本目");
  quiet();
  // the copies go with the order: files under the names they were handed in as; the depot's
  // picture with the item it came from, which is given the label: nothing is copied to the depot
  const sent = orders().at(-1)!;
  expect(named(sent, "first")).toEqual(["file picture.png"]);
  expect(named(sent, "last")).toEqual(["file picture.png"]);
  expect(named(sent, "ref")).toEqual(["file office.png"]);
  expect(sent.get("ref_depot")).toBe("threejs/office.png");
  await unfold(third);
  for (const name of ["開始画", "終了画", "設定画 1"]) {
    expect(within(third).getByAltText(name)).toBeTruthy();
  }

  // the prompt is written from them as well
  await switchEditing();
  await fireEvent.click(write());
  await waitFor(() =>
    expect(prompt().value).toMatch(/A video of: 言葉を替えた三本目/),
  );
  const asked = askings().at(-1)!;
  expect(named(asked, "first")).toEqual(["file picture.png"]);
  expect(named(asked, "last")).toEqual(["file picture.png"]);
  expect(named(asked, "ref")).toEqual(["file office.png"]);
  quiet();
});

it("a job put back into the form and deleted before anything is ordered leaves the form its pictures", async () => {
  const card = await putBackThree();
  await deleteJob(card, 0);
  await fireEvent.click(make());
  await waitFor(() => expect(cards()).toHaveLength(1));
  await made("三枚の絵の動画");
  quiet();
  // a new job, from the copies the form holds
  const sent = orders().at(-1)!;
  expect(desk.asked.filter((one) => one.path.endsWith("/takes"))).toEqual([]);
  expect(named(sent, "first")).toEqual(["file picture.png"]);
  expect(named(sent, "last")).toEqual(["file picture.png"]);
  expect(named(sent, "ref")).toEqual(["file office.png"]);
});

it("a job put back into the form with its pictures and ordered unchanged gets another take", async () => {
  const card = await putBackThree();
  await fireEvent.click(make());
  const job = desk.jobs[0];
  await waitFor(() => expect(job.takes).toHaveLength(2));
  desk.becomes(job.id, "done-again");
  await poll();
  await waitFor(() =>
    expect(
      takePill(cardOf("三枚の絵の動画"), 2).getAttribute("aria-label"),
    ).toMatch(/^候補 2・出来た/),
  );
  expect(cards()).toHaveLength(1);
  expect(card.isConnected).toBe(true);
  // another take of the job: neither another order nor a prompt is asked for
  expect(
    desk.asked.filter((one) => one.method === "POST").map((one) => one.path),
  ).toEqual([...orders().map(() => "/api/jobs"), `/api/jobs/${job.id}/takes`]);
  expect(askings()).toHaveLength(0);
});

it("a still used next stays in the form when its take is deleted", async () => {
  await ready(desk);
  await orderStill("窓辺で眠る猫");
  const card = cardOf("窓辺で眠る猫");
  const id = card.getAttribute("id")!.replace("job-", "");
  await unfold(card);
  await fireEvent.click(
    within(card).getByRole("button", { name: "同じ内容でもう一度作る" }),
  );
  await waitFor(() => expect(desk.jobs[0].takes).toHaveLength(2));
  desk.becomes(id, "still-again");
  await poll();
  await waitFor(() =>
    expect(
      takePill(cardOf("窓辺で眠る猫"), 2).getAttribute("aria-label"),
    ).toMatch(/^候補 2・出来た/),
  );
  await fireEvent.click(takePill(cardOf("窓辺で眠る猫"), 2));
  await fireEvent.click(
    within(cardOf("窓辺で眠る猫")).getByRole("button", { name: "次に使う" }),
  );
  const uses = within(cardOf("窓辺で眠る猫")).getByRole("group", {
    name: "この静止画を次に使う",
  });
  await fireEvent.click(within(uses).getByRole("button", { name: "元画像" }));
  await waitFor(() => expect(shown("元画像")).toMatch(/^blob:/));

  // take 2 is deleted from its menu
  await fireEvent.contextMenu(
    takePill(cardOf("窓辺で眠る猫"), 2).closest(".pick")!,
  );
  const menu = screen.getByRole("menu", { name: "候補 2" });
  await fireEvent.click(within(menu).getByRole("menuitem", { name: /^削除/ }));
  await waitFor(() =>
    expect(
      within(cardOf("窓辺で眠る猫")).queryAllByRole("radio", {
        name: /^候補 2・/,
      }),
    ).toHaveLength(0),
  );
  await fill(
    screen.getByRole("textbox", { name: "どんな絵にするか" }),
    "猫に帽子をかぶせる",
  );
  await fireEvent.click(make());
  await waitFor(() => expect(cards()).toHaveLength(2));
  await made("猫に帽子をかぶせる", "still");
  quiet();
  // its copy goes with the order, named as the desk names the still of a take from the second on
  expect(named(orders().at(-1)!, "base")).toEqual([`file ${id}-2.png`]);
});

it("a picture the depot no longer has says so in its slot, stops the order, and is chosen again", async () => {
  await ready(desk);
  await fill(words(), "執務室の猫");
  await fromDepot("執務室");
  // the depot loses it before the order is made
  desk.fails("POST /api/jobs", sample("refused.gone"));
  await fireEvent.click(make());

  const said = "設定画 1 の絵が無くなっています。選び直すか、外してください";
  const gone = () => screen.getAllByRole("group", { name: "設定画" })[0];
  const again = await within(gone()).findByRole("button", {
    name: "設定画を選び直す",
  });
  expect(again.textContent).toContain("無くなりました");
  expect(
    within(gone()).getByRole("button", { name: "設定画を外す" }),
  ).toBeTruthy();
  const problem = () => document.querySelector(".problem");
  expect(problem()?.textContent).toBe(said);
  expect(cards()).toHaveLength(0);

  // nothing is sent while it is there: neither the order nor the asking for a prompt
  await fireEvent.click(make());
  expect(problem()?.textContent).toBe(said);
  await switchEditing();
  await fireEvent.click(write());
  await waitFor(() =>
    expect(
      screen.getAllByRole("alert").map((one) => one.textContent?.trim()),
    ).toEqual([said]),
  );
  expect(orders(), "the order went once").toHaveLength(1);
  expect(askings(), "the LLM is not asked").toHaveLength(0);
  await switchEditing();

  // chosen again, from a file: the order is made
  desk.mends("POST /api/jobs");
  await pictureInto("設定画", "設定画を選ぶ");
  expect(
    within(screen.getAllByRole("group", { name: "設定画" })[0]).getByRole(
      "button",
      {
        name: "設定画を替える",
      },
    ),
  ).toBeTruthy();
  await fireEvent.click(make());
  await waitFor(() => expect(cards()).toHaveLength(1));
  expect(named(orders().at(-1)!, "ref")).toEqual(["file picture.png"]);
  await made("執務室の猫");
  expect(document.querySelector(".problem")).toBeNull();
});

it("under an R18 label a job put back into the form and deleted leaves the form its pictures, and they stay in the zone", async () => {
  await ready(desk);
  await addLabel("別室", true);
  await waitFor(() =>
    expect(tab("別室 R18").getAttribute("aria-selected")).toBe("true"),
  );
  const zone = desk.labels.find((label) => label.name === "別室")!.id;
  await fill(words(), "別室の一本目");
  await pictureInto("開始画", "開始画を選ぶ");
  await pictureInto("終了画", "終了画を選ぶ");
  await pictureInto("設定画", "設定画を選ぶ");
  await order(desk, "別室の一本目");
  await made("別室の一本目");
  const first = cardOf("別室の一本目");
  // the form still holds the files it was ordered with: the copies take their place
  const ordered = shown("設定画");
  await unfold(first);
  await fireEvent.click(pencil(first));
  await waitFor(() => expect(shown("設定画")).not.toBe(ordered));
  expect(shown("設定画")).toMatch(/^blob:/);
  await order(desk, "別室の二本目");
  await waitFor(() => expect(cards()).toHaveLength(2));
  await made("別室の二本目");

  await deleteJob(first, 1);
  await order(desk, "別室の三本目");
  await waitFor(() => expect(cards()).toHaveLength(2));
  await made("別室の三本目");
  const third = cardOf("別室の三本目");
  quiet();
  await unfold(third);
  for (const name of ["開始画", "終了画", "設定画 1"]) {
    expect(within(third).getByAltText(name)).toBeTruthy();
  }
  // the new job is ordered under the R18 label, with the copies; where the desk keeps it is its own
  const sent = orders().at(-1)!;
  expect(sent.get("label")).toBe(zone);
  expect(named(sent, "first")).toEqual(["file picture.png"]);
  expect(named(sent, "last")).toEqual(["file picture.png"]);
  expect(named(sent, "ref")).toEqual(["file picture.png"]);
});

it("under an R18 tab a picture of the label in the depot's zone is ordered, put back with the pencil and written a prompt for", async () => {
  await ready(desk);
  await addLabel("別室", true);
  await waitFor(() =>
    expect(tab("別室 R18").getAttribute("aria-selected")).toBe("true"),
  );
  const zone = desk.labels.find((label) => label.name === "別室")!.id;
  await fill(words(), "別室の一本目");
  await pictureInto("設定画", "設定画を選ぶ");
  await order(desk, "別室の一本目");
  await made("別室の一本目");
  // its reference picture went into the depot's zone, under the depot's label of the name
  const zoned = sample<{ pictures: DepotPicture[] }>("depot.zone").body
    .pictures;
  desk.pictures.splice(0, desk.pictures.length, ...zoned);

  // chosen from the label's pictures in the depot
  await fireEvent.click(
    within(screen.getAllByRole("group", { name: "設定画" })[0]).getByRole(
      "button",
      {
        name: "設定画を外す",
      },
    ),
  );
  await fireEvent.click(within(slot("設定画")).getAllByRole("button")[0]);
  const picker = screen.getByRole("dialog", { name: "設定画を選ぶ" });
  await fireEvent.click(
    await within(picker).findByRole("button", { name: "picture.png" }),
  );
  await fireEvent.click(
    within(picker).getByRole("button", { name: "1 枚を入れる" }),
  );
  await order(desk, "別室の二本目");
  await waitFor(() => expect(cards()).toHaveLength(2));
  await made("別室の二本目");
  const sent = orders().at(-1)!;
  expect(sent.get("label")).toBe(zone);
  expect(named(sent, "ref")).toEqual([
    expect.stringMatching(/^depot:video-desk\/r18\/refs\//),
  ]);

  // put back with the pencil, and a prompt written from it
  const second = cardOf("別室の二本目");
  await unfold(second);
  await fireEvent.click(pencil(second));
  await waitFor(() => expect(shown("設定画")).toMatch(/^blob:/));
  await switchEditing();
  await fireEvent.click(write());
  await waitFor(() =>
    expect(prompt().value).toMatch(/A video of: 別室の二本目/),
  );
  const asked = askings().at(-1)!;
  expect(asked.get("label")).toBe(zone);
  // the copy is named after the depot's item, as the desk named its picture
  expect(named(asked, "ref")).toEqual([
    `file ${zoned[0].path.split("/").at(-1)}`,
  ]);
  expect(asked.get("ref_depot")).toMatch(/^video-desk\/r18\/refs\//);
  quiet();
});

it("a job or a still sent on under an R18 tab goes into the R18 form when another tab is opened before its copies come", async () => {
  await ready(desk);
  await addLabel("別室", true);
  await waitFor(() =>
    expect(tab("別室 R18").getAttribute("aria-selected")).toBe("true"),
  );
  await fill(words(), "別室の一本目");
  await pictureInto("設定画", "設定画を選ぶ");
  await order(desk, "別室の一本目");
  await made("別室の一本目");
  const card = cardOf("別室の一本目");
  await fill(words(), "書きかけ");

  // the pencil
  await unfold(card);
  desk.hold("GET /api/jobs/{}/pictures/{}");
  await fireEvent.click(pencil(card));
  await fireEvent.click(tab("未分類"));
  await waitFor(() =>
    expect(tab("未分類").getAttribute("aria-selected")).toBe("true"),
  );
  await letGo("GET /api/jobs/{}/pictures/{}");
  expect((words() as HTMLTextAreaElement).value).toBe("");
  expect(shown("設定画")).toBeNull();
  await fireEvent.click(tab("別室 R18"));
  await waitFor(() =>
    expect((words() as HTMLTextAreaElement).value).toBe("別室の一本目"),
  );
  expect(shown("設定画")).toMatch(/^blob:/);

  // 次に使う
  await orderStill("窓辺で眠る猫");
  const still = cardOf("窓辺で眠る猫");
  await unfold(still);
  await fireEvent.click(
    within(still).getByRole("button", { name: "次に使う" }),
  );
  desk.hold("GET /api/jobs/{}/takes/{}/still");
  const uses = within(still).getByRole("group", {
    name: "この静止画を次に使う",
  });
  await fireEvent.click(within(uses).getByRole("button", { name: "元画像" }));
  await fireEvent.click(tab("未分類"));
  await waitFor(() =>
    expect(tab("未分類").getAttribute("aria-selected")).toBe("true"),
  );
  await letGo("GET /api/jobs/{}/takes/{}/still");
  expect(
    screen.getByRole<HTMLInputElement>("radio", { name: "動画" }).checked,
  ).toBe(true);
  expect(shown("開始画")).toBeNull();
  await fireEvent.click(tab("別室 R18"));
  await waitFor(() => expect(shown("元画像")).toMatch(/^blob:/));
});
