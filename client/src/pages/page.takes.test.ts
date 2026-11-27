// A job given more takes, of videos and of stills: by 作る pressed again on the same form, by
// 同じ内容でもう一度作る, and through the API. In jsdom, on the stand-in for the desk: the takes a
// job has once they are made are the states the real desk answered (samples); that the takes of a
// job share its prompt, and are made with their seeds, is tests/desk.rs's.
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
  addLabel,
  after,
  againOf,
  asking,
  cardOf,
  cards,
  chooseModel,
  dropTake,
  fill,
  made,
  make,
  media,
  menuOf,
  model,
  order,
  orders,
  pencil,
  pickKind,
  pickOf,
  pictureInto,
  poll,
  POLL_MS,
  press,
  ready,
  shown,
  stillWords,
  stopper,
  tab,
  takeList,
  takeMenu,
  takePill,
  tallied,
  unfold,
  words,
  writings,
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

/** The requests that gave job `id` another take, each with what it was sent (a seed, or nothing). */
const takesAsked = (id: string) =>
  desk.asked
    .filter(
      (one) => one.method === "POST" && one.path === `/api/jobs/${id}/takes`,
    )
    .map((one) => one.body);

/** The job the desk keeps under these words. */
function kept(text: string) {
  const job = desk.jobs.find((one) => one.instruction === text);
  if (!job) {
    throw new Error(`the desk keeps no job of ${text}`);
  }
  return job;
}

/** The numbers of the takes the jobs under the default label have, as the desk keeps them. */
const takesOfEach = () =>
  desk.jobs
    .filter((one) => one.label === "default")
    .map((one) => one.takes.length);

/** The seed of the form, under 詳しい設定. */
const seedBox = () => screen.getByRole("textbox", { name: "seed" });

/** What says, within `card`, that the prompt of its job is being written: each place it is said. */
const writingSaid = (card: HTMLElement) =>
  within(card).queryAllByText("prompt を書いています", { exact: false });

/** The still a card shows. */
const still = (card: HTMLElement) =>
  within(card).getByRole("img", { name: /^出来た静止画/ });

/** The radios of the takes of an open card. */
const radios = (card: HTMLElement) =>
  within(takeList(card)!).getAllByRole("radio");

it("a job given three takes through the API shows one card with the take it uses", async () => {
  // three takes, given through the API and made, the second chosen: the job as the desk then
  // keeps it (tests/desk.rs)
  const job = desk.has("三本の候補を持つ動画", "three-takes-chosen");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));
  expect(
    cards().filter(
      (one) =>
        one.querySelector(".words")?.textContent === "三本の候補を持つ動画",
    ),
  ).toHaveLength(1);
  const card = cardOf("三本の候補を持つ動画");
  expect(card.getAttribute("data-phase")).toBe("done");
  await unfold(card);
  // the file of the take it uses: another choice is another file, which no cache holds
  expect(card.querySelector("video")?.getAttribute("src")).toBe(
    `/api/jobs/${job.id}/takes/2/video`,
  );
});

it("作る pressed again on the same form gives its job another take; a change makes another job", async () => {
  await ready(desk);
  await fill(words(), "同じ内容の動画");
  // three presses in a row, each without waiting for the one before to be answered
  await fireEvent.click(make());
  await fireEvent.click(make());
  await fireEvent.click(make());
  await waitFor(() => expect(desk.jobs[0]?.takes).toHaveLength(3));
  const job = desk.jobs[0];
  desk.becomes(job.id, "three-takes");
  await after(() => expect(tallied(cards()[0])).toBe("3/3"));
  expect(cards()).toHaveLength(1);
  // one order, and two takes of its job, of the model the form shows: the desk writes the
  // prompt of a job once
  expect(orders(desk)).toHaveLength(1);
  expect(takesAsked(job.id)).toEqual([
    { model: "本体 A" },
    { model: "本体 A" },
  ]);
  expect(writings(desk)).toHaveLength(0);

  // the seed is the take's: a take of that seed
  await fireEvent.click(screen.getByText("詳しい設定"));
  await fill(seedBox(), "424242");
  await fireEvent.click(make());
  await waitFor(() => expect(takesAsked(job.id)).toHaveLength(3));
  expect(takesAsked(job.id)[2]).toEqual({ seed: 424242, model: "本体 A" });
  await fill(seedBox(), "");
  // so is the model: the other one gives the same job a take of it, and orders no job
  await chooseModel("本体 B");
  await fireEvent.click(make());
  await waitFor(() => expect(takesAsked(job.id)).toHaveLength(4));
  expect(takesAsked(job.id)[3]).toEqual({ model: "本体 B" });
  expect(cards()).toHaveLength(1);
  expect(orders(desk)).toHaveLength(1);
  expect(writings(desk)).toHaveLength(0);

  // one letter more: another job
  await fill(words(), "同じ内容の動画。");
  await fireEvent.click(make());
  await waitFor(() => expect(cards()).toHaveLength(2));
  // each of the other settings that go with the order is another job
  const changes: [string, () => Promise<unknown>][] = [
    ["長さ", () => fireEvent.click(screen.getByText("3 秒", { exact: true }))],
    ["向き", () => fireEvent.click(screen.getByText("縦", { exact: true }))],
    ["絵", () => pictureInto("開始画", "開始画を選ぶ")],
    ["作る物", () => pickKind("静止画")],
  ];
  for (const [n, [name, change]] of changes.entries()) {
    await change();
    await fireEvent.click(make());
    await waitFor(() => expect(cards(), name).toHaveLength(3 + n));
  }
  // and again with nothing changed: a take of the last
  await fireEvent.click(make());
  await waitFor(() => expect(takesOfEach()).toEqual([5, 1, 1, 1, 1, 2]));
  expect(cards()).toHaveLength(6);
  expect(orders(desk)).toHaveLength(6);
  // the last is a still of the same words, and its take is of the image model of the form
  expect(orders(desk)[5].get("kind")).toBe("still");
  expect(orders(desk)[5].get("instruction")).toBe("同じ内容の動画。");
  expect(takesAsked(desk.jobs[5].id)).toEqual([{ model: "画像 A" }]);

  // under another label the same form is another job, under that label
  await addLabel("別のラベル", false);
  await fireEvent.click(tab("別のラベル"));
  await waitFor(() => expect(cards()).toHaveLength(0));
  await fireEvent.click(make());
  await waitFor(() => expect(cards()).toHaveLength(1));
  expect(tallied(cards()[0])).toBeNull();
  expect(orders(desk).at(-1)!.get("label")).toBe(desk.labels.at(-1)!.id);
  expect(takesOfEach()).toHaveLength(6);
});

it("同じ内容でもう一度作る adds takes to its card as fast as it is pressed, and the LLM writes the prompt once", async () => {
  await ready(desk);
  const first = await order(desk, "一枚目の動画");
  await made(desk, first.id);
  const second = await order(desk, "二枚目の動画");
  await made(desk, second.id);
  const card = cardOf("一枚目の動画");
  await unfold(card);
  // four presses, none waiting for the one before
  for (let n = 0; n < 4; n += 1) {
    await fireEvent.click(againOf(card));
  }
  await waitFor(() => expect(kept("一枚目の動画").takes).toHaveLength(5));
  expect(cards()).toHaveLength(2);
  expect(kept("二枚目の動画").takes).toHaveLength(1);
  // takes of the job, and no other order: its prompt is not written again (tests/desk.rs)
  expect(takesAsked(first.id)).toHaveLength(4);
  expect(orders(desk)).toHaveLength(2);
  expect(writings(desk)).toHaveLength(0);
  await waitFor(() => expect(radios(cardOf("一枚目の動画"))).toHaveLength(5));

  // a job whose prompt is being written says so once, whatever its takes
  const writing = await order(desk, "書いている間の動画");
  desk.becomes(writing.id, "writing");
  await after(() =>
    expect(writingSaid(cardOf("書いている間の動画"))).toHaveLength(1),
  );
  await unfold(cardOf("書いている間の動画"));
  await fireEvent.click(againOf(cardOf("書いている間の動画")));
  await fireEvent.click(againOf(cardOf("書いている間の動画")));
  await waitFor(() => expect(kept("書いている間の動画").takes).toHaveLength(3));
  // the takes wait for the prompt with it, as the desk keeps them
  desk.becomes(writing.id, "writing-takes");
  await after(() =>
    expect(radios(cardOf("書いている間の動画"))).toHaveLength(3),
  );
  await fireEvent.click(takePill(cardOf("書いている間の動画"), 2));
  await waitFor(() =>
    expect(
      (takePill(cardOf("書いている間の動画"), 2) as HTMLInputElement).checked,
    ).toBe(true),
  );
  expect(writingSaid(cardOf("書いている間の動画"))).toHaveLength(1);
  // the prompt is written, and the three takes are made from it
  desk.becomes(writing.id, "three-takes");
  await after(() =>
    expect(cardOf("書いている間の動画").getAttribute("data-phase")).toBe(
      "done",
    ),
  );
  expect(takesAsked(writing.id)).toHaveLength(2);
  expect(orders(desk)).toHaveLength(3);
  expect(writings(desk)).toHaveLength(0);
});

it("a job put back into the form, ordered unchanged, gets another take; a job that is gone does not hold an order up", async () => {
  await ready(desk);
  const job = await order(desk, "直す元の動画");
  await made(desk, job.id);
  const card = cardOf("直す元の動画");
  await unfold(card);
  await fireEvent.click(pencil(card));
  expect((words() as HTMLTextAreaElement).value).toBe("直す元の動画");
  await fireEvent.click(make());
  await waitFor(() => expect(takesAsked(job.id)).toHaveLength(1));
  desk.becomes(job.id, "done-again");
  await after(() => expect(tallied(cardOf("直す元の動画"))).toBe("2/2"));
  expect(cards()).toHaveLength(1);
  expect(orders(desk)).toHaveLength(1);
  expect(writings(desk)).toHaveLength(0);
  // changed, it is another job
  await fill(words(), "直した動画");
  await fireEvent.click(make());
  await waitFor(() => expect(cards()).toHaveLength(2));
  const changed = kept("直した動画");
  await made(desk, changed.id);

  // the job the form was ordered as is deleted: the same form makes a new one
  const gone = cardOf("直した動画");
  await unfold(gone);
  await fireEvent.click(within(gone).getByRole("button", { name: "消す" }));
  await fireEvent.click(
    within(asking()!).getByRole("button", { name: "消す" }),
  );
  await waitFor(() => expect(cards()).toHaveLength(1));
  expect(document.activeElement).not.toBeNull();
  expect(document.activeElement).not.toBe(document.body);
  await fireEvent.click(make());
  await waitFor(() => expect(cards()).toHaveLength(2));
  // a new order, not a take of the job that went
  expect(orders(desk)).toHaveLength(3);
  expect(takesAsked(changed.id)).toEqual([]);
  await made(desk, desk.jobs.at(-1)!.id);
  expect(document.querySelectorAll(".problem")).toHaveLength(0);
});

it("stills have takes as videos do: a press turns, a double click adopts; what is used next and what is saved is the take on show", async () => {
  await ready(desk);
  await pickKind("静止画");
  await fill(stillWords(), "りんごの静止画");
  await fireEvent.click(make());
  await fireEvent.click(make());
  await waitFor(() => expect(desk.jobs[0]?.takes).toHaveLength(2));
  const job = desk.jobs[0];
  desk.becomes(job.id, "still-again");
  await after(() => expect(tallied(cardOf("りんごの静止画"))).toBe("2/2"));
  expect(cards()).toHaveLength(1);
  // one order, and a take of its job: the desk writes the prompt of a still once
  expect(orders(desk)).toHaveLength(1);
  expect(writings(desk)).toHaveLength(0);
  await fireEvent.click(screen.getByText("詳しい設定"));
  await fill(seedBox(), "77");
  await fireEvent.click(make());
  await waitFor(() => expect(takesAsked(job.id)).toHaveLength(2));
  desk.becomes(job.id, "still-takes");
  await after(() => expect(tallied(cardOf("りんごの静止画"))).toBe("3/3"));
  await fill(seedBox(), "");
  const card = () => cardOf("りんごの静止画");
  await unfold(card());
  // before one is adopted, the first that was made is
  expect(takePill(card(), 1).getAttribute("aria-label")).toBe(
    "候補 1・出来た・採用",
  );
  await fireEvent.click(againOf(card()));
  await waitFor(() => expect(takesAsked(job.id)).toHaveLength(3));
  expect(cards()).toHaveLength(1);
  expect(orders(desk)).toHaveLength(1);
  expect(writings(desk)).toHaveLength(0);
  // the third take was asked with its seed; the fourth with none; each of the image model of
  // the form, or of the take on show
  expect(takesAsked(job.id)).toEqual([
    { model: "画像 A" },
    { seed: 77, model: "画像 A" },
    { model: "画像 A" },
  ]);

  // the takes under way are stopped from the foot, and stay as stopped; the menu holds
  // what it holds on a card of videos
  await fireEvent.click(againOf(card()));
  await fireEvent.click(againOf(card()));
  await waitFor(() => expect(takesAsked(job.id)).toHaveLength(5));
  desk.becomes(job.id, "still-takes-making");
  await after(() => expect(radios(card())).toHaveLength(6));
  await fireEvent.click(pickOf(card(), 2));
  await waitFor(() =>
    expect((takePill(card(), 2) as HTMLInputElement).checked).toBe(true),
  );
  expect(takePill(card(), 5).getAttribute("aria-label")).toMatch(
    /^候補 5・(生成中|GPU)/,
  );
  desk.leads("POST /api/jobs/{}/cancel", "jobs.still-takes-stopped");
  await fireEvent.click(stopper(card())!);
  await waitFor(() =>
    expect(takePill(card(), 6).getAttribute("aria-label")).toBe(
      "候補 6・止めました",
    ),
  );
  expect(takePill(card(), 5).getAttribute("aria-label")).toBe(
    "候補 5・止めました",
  );
  expect(stopper(card())).toBeNull();
  expect(
    desk.asked.filter((one) => one.path === `/api/jobs/${job.id}/cancel`),
  ).toHaveLength(1);
  expect((takePill(card(), 2) as HTMLInputElement).checked).toBe(true);
  expect(still(card()).getAttribute("src")).toBe(
    `/api/jobs/${job.id}/takes/2/still`,
  );
  await menuOf(card(), 5);
  expect(
    within(takeMenu()!)
      .getAllByRole("menuitem")
      .map((one) => one.textContent?.trim()),
  ).toEqual([
    expect.stringMatching(/^採用/),
    expect.stringMatching(/^本採用/),
    expect.stringMatching(/^作り直す/),
    expect.stringMatching(/^削除/),
  ]);
  await press("Escape");
  await waitFor(() => expect(takeMenu()).toBeNull());
  for (const n of [5, 6]) {
    await dropTake(card(), n);
    await waitFor(() =>
      expect(
        within(card()).queryByRole("radio", {
          name: new RegExp(`^候補 ${n}・`),
        }),
      ).toBeNull(),
    );
  }

  // turned to the fourth, adopted by a double click, saved; the first is used next
  await fireEvent.click(pickOf(card(), 4));
  await waitFor(() =>
    expect(still(card()).getAttribute("src")).toBe(
      `/api/jobs/${job.id}/takes/4/still`,
    ),
  );
  desk.leads("PATCH /api/jobs/{}", "chosen.still-fourth");
  await fireEvent.dblClick(pickOf(card(), 4));
  await waitFor(() =>
    expect(takePill(card(), 4).getAttribute("aria-label")).toMatch(/・採用$/),
  );
  expect(
    desk.asked.filter((one) => one.method === "PATCH").map((one) => one.body),
  ).toEqual([{ chosen: 4 }]);
  const save = within(card()).getByRole("link", { name: "保存する" });
  expect(save.getAttribute("href")).toBe(
    `/api/jobs/${job.id}/takes/4/still?download`,
  );
  expect(save.getAttribute("download")).toBe(`${job.id}-4.png`);
  await fireEvent.click(pickOf(card(), 1));
  await fireEvent.click(
    within(card()).getByRole("button", { name: "次に使う" }),
  );
  await fireEvent.click(
    within(
      within(card()).getByRole("group", { name: "この静止画を次に使う" }),
    ).getByRole("button", { name: "元画像" }),
  );
  // a copy of the still of take 1, which the form holds as its own
  await waitFor(() => expect(shown("元画像")).toMatch(/^blob:/));
  expect(
    desk.asked.filter(
      (one) => one.path === `/api/jobs/${job.id}/takes/1/still`,
    ),
  ).toHaveLength(1);
  // ordered with other words: another still, which changes that copy of the picture of take 1
  await fill(stillWords(), "りんごを二つにする");
  await fireEvent.click(make());
  await waitFor(() => expect(cards()).toHaveLength(2));
  expect(orders(desk)).toHaveLength(2);
  expect(orders(desk)[1].get("base")).toBeInstanceOf(File);
  expect(kept("りんごを二つにする").pictures.base).not.toBeNull();
  // a take is deleted on its own, without a question
  await dropTake(card(), 2);
  expect(asking()).toBeNull();
  await waitFor(() => expect(radios(card())).toHaveLength(3));
  expect(
    desk.asked.filter((one) => one.method === "DELETE").map((one) => one.path),
  ).toEqual([
    `/api/jobs/${job.id}/takes/5`,
    `/api/jobs/${job.id}/takes/6`,
    `/api/jobs/${job.id}/takes/2`,
  ]);
});

it("a frame is cut out of the take on show", async () => {
  await ready(desk);
  const job = await order(desk, "コマを切る動画");
  await made(desk, job.id);
  // another take, given through the API and made: the job as the desk then keeps it, which a
  // page with nothing under way reads within four readings of the list
  desk.becomes(job.id, "done-again");
  await vi.advanceTimersByTimeAsync(4 * POLL_MS);
  await waitFor(() => expect(tallied(cardOf("コマを切る動画"))).toBe("2/2"));
  const card = cardOf("コマを切る動画");
  await unfold(card);
  await fireEvent.click(takePill(card, 2));
  // the video of the take on show: its own file (what that file shows is tests/desk.rs's)
  await waitFor(() =>
    expect(card.querySelector("video")?.getAttribute("src")).toBe(
      `/api/jobs/${job.id}/takes/2/video`,
    ),
  );
  const video = card.querySelector("video")!;
  media(video, {
    duration: 1,
    currentTime: 0,
    readyState: 4,
    seeking: false,
    videoWidth: 160,
    videoHeight: 96,
  });
  await fireEvent(video, new Event("durationchange"));
  // what each frame is drawn from, when it is cut out
  const drawnFrom: (string | null)[] = [];
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({
    drawImage: (source: Element) => drawnFrom.push(source.getAttribute("src")),
  } as unknown as RenderingContext);
  await fireEvent.click(
    within(card).getByRole("button", { name: "コマを切り出す" }),
  );
  await fireEvent.click(
    within(
      within(card).getByRole("group", { name: "コマを切り出す" }),
    ).getByRole("button", { name: "開始画" }),
  );
  await waitFor(() => expect(shown("開始画")).toMatch(/^blob:/));
  expect(drawnFrom).toEqual([`/api/jobs/${job.id}/takes/2/video`]);
});
