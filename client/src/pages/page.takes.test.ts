// A job given more takes, of videos and of stills: by 作る pressed again on the same form, by
// 同じ内容でもう一度作る, and through the API.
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
  detail,
  dropTake,
  fill,
  jobMenuAct,
  made,
  make,
  media,
  menuOf,
  order,
  orders,
  pickKind,
  pickOf,
  pictureInto,
  poll,
  POLL_MS,
  press,
  ready,
  send,
  shown,
  stillWords,
  stopper,
  tab,
  takeList,
  takeMenu,
  takePill,
  tallied,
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

const takesAsked = (id: string) =>
  desk.asked
    .filter(
      (one) => one.method === "POST" && one.path === `/api/jobs/${id}/takes`,
    )
    .map((one) => one.body);

function kept(text: string) {
  const job = desk.jobs.find((one) => one.instruction === text);
  if (!job) {
    throw new Error(`the desk keeps no job of ${text}`);
  }
  return job;
}

const takesOfEach = () =>
  desk.jobs
    .filter((one) => one.label === "default")
    .map((one) => one.takes.length);

const seedBox = () => screen.getByRole("textbox", { name: "seed" });

const writingSaid = (el: HTMLElement) =>
  within(el).queryAllByText("prompt を書いています", { exact: false });

const still = (panel: HTMLElement) =>
  within(panel).getByRole("img", { name: /^出来た静止画/ });

const radios = (panel: HTMLElement) =>
  within(takeList(panel)!).getAllByRole("radio");

it("a job given three takes through the API shows one row and plays the take it uses in detail", async () => {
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
  expect(detail().querySelector("video")?.getAttribute("src")).toBe(
    `/api/jobs/${job.id}/takes/2/video`,
  );
});

it("作る pressed again on the same form gives its job another take; a change makes another job", async () => {
  await ready(desk);
  await fill(words(), "同じ内容の動画");
  await fireEvent.click(make());
  await fireEvent.click(make());
  await fireEvent.click(make());
  await waitFor(() => expect(desk.jobs[0]?.takes).toHaveLength(3));
  const job = desk.jobs[0];
  desk.becomes(job.id, "three-takes");
  await after(() => expect(tallied(cards()[0])).toBe("3/3"));
  expect(cards()).toHaveLength(1);
  expect(orders(desk)).toHaveLength(1);
  expect(takesAsked(job.id)).toEqual([
    { model: "本体 A", steps: 2, megapixels: 0.2 },
    { model: "本体 A", steps: 2, megapixels: 0.2 },
  ]);

  await toWorkbench();
  await fireEvent.click(screen.getByText(/^詳しい設定/));
  await fill(seedBox(), "424242");
  await fireEvent.click(make());
  await waitFor(() => expect(takesAsked(job.id)).toHaveLength(3));
  await waitFor(() => expect(detail().getAttribute("data-job")).toBe(job.id));
  expect(takesAsked(job.id)[2]).toEqual({
    seed: 424242,
    model: "本体 A",
    steps: 2,
    megapixels: 0.2,
  });
  await toWorkbench();
  await fill(seedBox(), "");
  await chooseModel("本体 B");
  await fireEvent.click(make());
  await waitFor(() => expect(takesAsked(job.id)).toHaveLength(4));
  await waitFor(() => expect(detail().getAttribute("data-job")).toBe(job.id));
  expect(takesAsked(job.id)[3]).toEqual({
    model: "本体 B",
    steps: 2,
    megapixels: 0.2,
  });
  expect(cards()).toHaveLength(1);
  expect(orders(desk)).toHaveLength(1);

  await toWorkbench();
  await fill(words(), "同じ内容の動画。");
  await send(desk);
  await waitFor(() => expect(cards()).toHaveLength(2));
  const changes: [string, () => Promise<unknown>][] = [
    ["長さ", () => fireEvent.click(screen.getByText("3 秒", { exact: true }))],
    ["向き", () => fireEvent.click(screen.getByText("縦", { exact: true }))],
    ["絵", () => pictureInto("開始画", "開始画を選ぶ")],
    [
      "作る物",
      async () => {
        await pickKind("静止画");
        await fill(stillWords(), "同じ内容の静止画。");
      },
    ],
  ];
  for (const [n, [name, change]] of changes.entries()) {
    await toWorkbench();
    await change();
    await send(desk);
    await waitFor(() => expect(cards(), name).toHaveLength(3 + n));
  }
  await toWorkbench();
  await fireEvent.click(make());
  await waitFor(() => expect(takesOfEach()).toEqual([5, 1, 1, 1, 1, 2]));
  expect(cards()).toHaveLength(6);
  expect(orders(desk)).toHaveLength(6);
  expect(orders(desk)[5].get("kind")).toBe("still");
  expect(orders(desk)[5].get("instruction")).toBe("同じ内容の静止画。");
  expect(takesAsked(desk.jobs[5].id)).toEqual([{ model: "画像 A" }]);

  await addLabel("別のラベル", false);
  await fireEvent.click(tab("別のラベル"));
  await waitFor(() => expect(cards()).toHaveLength(0));
  await fill(words(), "同じ内容の動画。");
  await send(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));
  expect(tallied(cards()[0])).toBeNull();
  expect(orders(desk).at(-1)!.get("label")).toBe(desk.labels.at(-1)!.id);
  expect(takesOfEach()).toHaveLength(6);
});

it("同じ内容でもう一度作る adds takes as fast as it is pressed, and the LLM writes the prompt once", async () => {
  await ready(desk);
  const first = await order(desk, "一枚目の動画");
  await made(desk, first.id);
  const second = await order(desk, "二枚目の動画");
  await made(desk, second.id);
  await unfold(cardOf("一枚目の動画"));
  for (let n = 0; n < 4; n += 1) {
    await fireEvent.click(againOf(detail()));
  }
  await waitFor(() => expect(kept("一枚目の動画").takes).toHaveLength(5));
  expect(cards()).toHaveLength(2);
  expect(kept("二枚目の動画").takes).toHaveLength(1);
  expect(takesAsked(first.id)).toHaveLength(4);
  expect(orders(desk)).toHaveLength(2);
  await waitFor(() => expect(radios(detail())).toHaveLength(5));

  await toWorkbench();
  const writing = await order(desk, "書いている間の動画");
  desk.becomes(writing.id, "writing");
  await after(() =>
    expect(writingSaid(cardOf("書いている間の動画"))).toHaveLength(1),
  );
  await unfold(cardOf("書いている間の動画"));
  await fireEvent.click(againOf(detail()));
  await fireEvent.click(againOf(detail()));
  await waitFor(() => expect(kept("書いている間の動画").takes).toHaveLength(3));
  desk.becomes(writing.id, "writing-takes");
  await after(() => expect(radios(detail())).toHaveLength(3));
  await fireEvent.click(takePill(detail(), 2));
  await waitFor(() =>
    expect((takePill(detail(), 2) as HTMLInputElement).checked).toBe(true),
  );
  desk.becomes(writing.id, "three-takes");
  await after(() =>
    expect(cardOf("書いている間の動画").getAttribute("data-phase")).toBe(
      "done",
    ),
  );
  expect(takesAsked(writing.id)).toHaveLength(2);
  expect(orders(desk)).toHaveLength(3);
});

it("a job put back into the form, ordered unchanged, gets another take; a job that is gone does not hold an order up", async () => {
  await ready(desk);
  const job = await order(desk, "直す元の動画");
  await made(desk, job.id);
  await unfold(cardOf("直す元の動画"));
  await jobMenuAct(detail(), "条件を丸ごと読み込む");
  await waitFor(() =>
    expect((words() as HTMLTextAreaElement).value).toBe("直す元の動画"),
  );
  await fireEvent.click(make());
  await waitFor(() => expect(takesAsked(job.id)).toHaveLength(1));
  desk.becomes(job.id, "done-again");
  await after(() => expect(tallied(cardOf("直す元の動画"))).toBe("2/2"));
  expect(cards()).toHaveLength(1);
  expect(orders(desk)).toHaveLength(1);
  await toWorkbench();
  await fill(words(), "直した動画");
  await send(desk);
  await waitFor(() => expect(cards()).toHaveLength(2));
  const changed = kept("直した動画");
  await made(desk, changed.id);

  await unfold(cardOf("直した動画"));
  await jobMenuAct(detail(), "この仕事を丸ごと消す");
  await fireEvent.click(
    within(asking()!).getByRole("button", { name: "消す" }),
  );
  await waitFor(() => expect(cards()).toHaveLength(1));
  await waitFor(() => {
    expect(document.activeElement).not.toBeNull();
    expect(document.activeElement).not.toBe(document.body);
  });
  await fireEvent.click(make());
  await waitFor(() => expect(cards()).toHaveLength(2));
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
  expect(orders(desk)).toHaveLength(1);
  await toWorkbench();
  await fireEvent.click(screen.getByText("詳しい設定"));
  await fill(seedBox(), "77");
  await fireEvent.click(make());
  await waitFor(() => expect(takesAsked(job.id)).toHaveLength(2));
  desk.becomes(job.id, "still-takes");
  await after(() => expect(tallied(cardOf("りんごの静止画"))).toBe("3/3"));
  await toWorkbench();
  await fill(seedBox(), "");
  const card = () => cardOf("りんごの静止画");
  await unfold(card());
  expect(takePill(detail(), 1).getAttribute("aria-label")).toBe(
    "テイク 1・出来た・採用",
  );
  await fireEvent.click(againOf(detail()));
  await waitFor(() => expect(takesAsked(job.id)).toHaveLength(3));
  expect(cards()).toHaveLength(1);
  expect(orders(desk)).toHaveLength(1);
  expect(takesAsked(job.id)).toEqual([
    { model: "画像 A" },
    { seed: 77, model: "画像 A" },
    { model: "画像 A" },
  ]);

  await fireEvent.click(againOf(detail()));
  await fireEvent.click(againOf(detail()));
  await waitFor(() => expect(takesAsked(job.id)).toHaveLength(5));
  desk.becomes(job.id, "still-takes-making");
  await after(() => expect(radios(detail())).toHaveLength(6));
  await fireEvent.click(pickOf(detail(), 2));
  await waitFor(() =>
    expect((takePill(detail(), 2) as HTMLInputElement).checked).toBe(true),
  );
  expect(takePill(detail(), 5).getAttribute("aria-label")).toMatch(
    /^テイク 5・(生成中|GPU)/,
  );
  desk.leads("POST /api/jobs/{}/cancel", "jobs.still-takes-stopped");
  await fireEvent.click(stopper(detail())!);
  await waitFor(() =>
    expect(takePill(detail(), 6).getAttribute("aria-label")).toBe(
      "テイク 6・止めました",
    ),
  );
  expect(takePill(detail(), 5).getAttribute("aria-label")).toBe(
    "テイク 5・止めました",
  );
  expect(stopper(detail())).toBeNull();
  expect(
    desk.asked.filter((one) => one.path === `/api/jobs/${job.id}/cancel`),
  ).toHaveLength(1);
  expect((takePill(detail(), 2) as HTMLInputElement).checked).toBe(true);
  expect(still(detail()).getAttribute("src")).toBe(
    `/api/jobs/${job.id}/takes/2/still`,
  );
  await menuOf(detail(), 5);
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
    await dropTake(detail(), n);
    await waitFor(() =>
      expect(
        within(detail()).queryByRole("radio", {
          name: new RegExp(`^テイク ${n}・`),
        }),
      ).toBeNull(),
    );
  }

  await fireEvent.click(pickOf(detail(), 4));
  await waitFor(() =>
    expect(still(detail()).getAttribute("src")).toBe(
      `/api/jobs/${job.id}/takes/4/still`,
    ),
  );
  desk.leads("PATCH /api/jobs/{}", "chosen.still-fourth");
  await fireEvent.dblClick(pickOf(detail(), 4));
  await waitFor(() =>
    expect(takePill(detail(), 4).getAttribute("aria-label")).toMatch(/・採用$/),
  );
  expect(
    desk.asked.filter((one) => one.method === "PATCH").map((one) => one.body),
  ).toEqual([{ chosen: 4 }]);
  const save = within(detail()).getByRole("link", { name: "保存" });
  expect(save.getAttribute("href")).toBe(
    `/api/jobs/${job.id}/takes/4/still?download`,
  );
  expect(save.getAttribute("download")).toBe(`${job.id}-4.png`);
  await fireEvent.click(pickOf(detail(), 1));
  await fireEvent.click(
    within(detail()).getByRole("button", { name: "もう 1 段補正" }),
  );
  await waitFor(() => expect(shown("元画像")).toMatch(/^blob:/));
  expect(
    desk.asked.filter(
      (one) => one.path === `/api/jobs/${job.id}/takes/1/still`,
    ),
  ).toHaveLength(1);
  await fill(stillWords(), "りんごを二つにする");
  await fireEvent.click(make());
  await waitFor(() => expect(cards()).toHaveLength(2));
  expect(orders(desk)).toHaveLength(2);
  expect(orders(desk)[1].get("base")).toBeInstanceOf(File);
  expect(kept("りんごを二つにする").pictures.base).not.toBeNull();
  await unfold(card());
  await dropTake(detail(), 2);
  expect(asking()).toBeNull();
  await waitFor(() => expect(radios(detail())).toHaveLength(3));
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
  desk.becomes(job.id, "done-again");
  await vi.advanceTimersByTimeAsync(4 * POLL_MS);
  await waitFor(() => expect(tallied(cardOf("コマを切る動画"))).toBe("2/2"));
  const d = await unfold(cardOf("コマを切る動画"));
  await fireEvent.click(takePill(d, 2));
  await waitFor(() =>
    expect(d.querySelector("video")?.getAttribute("src")).toBe(
      `/api/jobs/${job.id}/takes/2/video`,
    ),
  );
  const video = d.querySelector("video")!;
  media(video, {
    duration: 1,
    currentTime: 0,
    readyState: 4,
    seeking: false,
    videoWidth: 160,
    videoHeight: 96,
  });
  await fireEvent(video, new Event("durationchange"));
  const drawnFrom: (string | null)[] = [];
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({
    drawImage: (source: Element) => drawnFrom.push(source.getAttribute("src")),
  } as unknown as RenderingContext);
  await fireEvent.click(
    within(d).getByRole("button", { name: "最終コマで KF候補作成" }),
  );
  await waitFor(() => expect(desk.jobs).toHaveLength(2));
  expect(drawnFrom).toEqual([`/api/jobs/${job.id}/takes/2/video`]);
  expect(desk.jobs[1].source).toMatchObject({ job_id: job.id, take: 2 });
});
