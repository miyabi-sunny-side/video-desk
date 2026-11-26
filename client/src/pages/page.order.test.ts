// The page orders videos and follows them: in jsdom, on the stand-in for the desk. What the desk
// itself does with an order (the LLM, ComfyUI, the GPU) is tests/desk.rs's.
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
  POLL_MS,
  cards,
  chooseFiles,
  fill,
  grip,
  listed,
  make,
  open,
  opener,
  png,
  poll,
  readings,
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

/** Opens the page and waits until it has read the desk: its form is there. */
async function ready() {
  open(desk);
  await waitFor(() => expect(words()).toBeTruthy());
}

/** Orders `text` with the form, and answers with the job the desk made of it. */
async function order(text: string) {
  await fill(words(), text);
  const before = desk.jobs.length;
  await fireEvent.click(make());
  await waitFor(() => expect(desk.jobs).toHaveLength(before + 1));
  return desk.jobs[before];
}

/** The card of the job ordered with `text`. */
function cardOf(text: string): HTMLElement {
  const card = cards().find(
    (one) => one.querySelector(".words")?.textContent === text,
  );
  if (!card) {
    throw new Error(`no card says ${text}`);
  }
  return card;
}

/** What the status line of a card says. */
const standing = (card: HTMLElement) =>
  within(card).getByRole("status").textContent?.trim();

/** The requests that stopped a job, by the job's id. */
const stopped = () =>
  desk.asked
    .filter((one) => one.method === "POST" && one.path.endsWith("/cancel"))
    .map((one) => one.path.split("/")[3]);

it("a video of one second is chosen and ordered", async () => {
  await ready();
  await fill(words(), "猫がゆっくり瞬きする");
  const lengths = within(screen.getByRole("group", { name: "長さ" }));
  expect(lengths.getAllByRole("radio")).toHaveLength(4);
  await fireEvent.click(screen.getByText("1 秒", { exact: true }));
  expect(
    screen.getByRole<HTMLInputElement>("radio", { name: "1 秒" }).checked,
  ).toBe(true);
  const job = await order("猫がゆっくり瞬きする");
  // the order names its length; how the desk asks the LLM and ComfyUI for it is the desk's
  const form = desk.asked.find((one) => one.method === "POST")!
    .body as FormData;
  expect(form.get("seconds")).toBe("1");

  desk.becomes(job.id, "done");
  await poll();
  const card = cardOf("猫がゆっくり瞬きする");
  await waitFor(() => expect(card.querySelector("video")).not.toBeNull());
  await unfold(card);
  expect(card.textContent).toContain("・1 秒");

  // put back into the form, the job brings its length along
  await fireEvent.click(screen.getByText("5 秒", { exact: true }));
  await fireEvent.click(
    within(card).getByRole("button", { name: "直して作る" }),
  );
  await waitFor(() =>
    expect(
      screen.getByRole<HTMLInputElement>("radio", { name: "1 秒" }).checked,
    ).toBe(true),
  );
});

it("a video in the making shows where it stands and can be stopped", async () => {
  await ready();
  const first = await order("一本目");
  const second = await order("二本目");
  desk.becomes(first.id, "generating");
  await poll();
  await waitFor(() =>
    expect(standing(cardOf("一本目"))).toMatch(/生成中 \d:\d\d/),
  );
  await unfold(cardOf("一本目"));
  expect(cardOf("一本目").textContent).toContain("「一本目」の動画です。");
  expect(standing(cardOf("二本目"))).toBe("順番待ち");

  await unfold(cardOf("二本目"));
  await fireEvent.click(
    within(cardOf("二本目")).getByRole("button", { name: "止める" }),
  );
  await waitFor(() => expect(standing(cardOf("二本目"))).toBe("止めました"));
  await fireEvent.click(
    within(cardOf("一本目")).getByRole("button", { name: "止める" }),
  );
  await waitFor(() => expect(standing(cardOf("一本目"))).toBe("止めました"));
  // each was asked to stop once; how ComfyUI is told is the desk's
  expect(stopped()).toEqual([second.id, first.id]);
});

it("waiting for the GPU names who is busy", async () => {
  await ready();
  const job = await order("猫");
  desk.becomes(job.id, "waiting");
  await poll();
  await waitFor(() =>
    expect(standing(cardOf("猫"))).toBe(
      "Render の仕事が終わるのを待っています",
    ),
  );
  desk.becomes(job.id, "done");
  await poll();
  await waitFor(() =>
    expect(cardOf("猫").querySelector("video")).not.toBeNull(),
  );
});

it("a failure says what went wrong, and the order can be made again", async () => {
  await ready();
  const job = await order("猫が振り向く");
  desk.becomes(job.id, "failed");
  await poll();
  const failed = () => cardOf("猫が振り向く");
  await waitFor(() =>
    expect(standing(failed())).toBe("prompt を書けませんでした"),
  );
  await unfold(failed());
  await fireEvent.click(within(failed()).getByText("詳しく"));
  expect(failed().textContent).toContain("HTTP 500");

  // another take of the job: the LLM is asked again for its prompt
  await fireEvent.click(
    within(failed()).getByRole("button", { name: "同じ内容でもう一度作る" }),
  );
  await waitFor(() => expect(desk.jobs[0].takes).toHaveLength(2));
  desk.becomes(job.id, "failed-again");
  await poll();
  await waitFor(() =>
    expect(takePill(failed(), 2).getAttribute("aria-label")).toBe(
      "候補 2・出来た・採用",
    ),
  );
  expect(cards()).toHaveLength(1);
  // the card stays on the take it was turned to, which says why it failed
  expect((takePill(failed(), 1) as HTMLInputElement).checked).toBe(true);
  expect(takePill(failed(), 1).getAttribute("aria-label")).toBe(
    "候補 1・prompt を書けませんでした",
  );
  await fireEvent.click(takePill(failed(), 2));
  await waitFor(() => expect(failed().querySelector("video")).not.toBeNull());
});

it("an order without words is refused, and a job is deleted after a question", async () => {
  await ready();
  desk.fails("POST /api/jobs", sample("refused"));
  await fireEvent.click(make());
  await waitFor(() =>
    expect(screen.getByRole("alert").textContent).toBe(
      "どんな動画にするかを書いてください",
    ),
  );
  // the page sent the order: refusing it is the desk's
  expect(desk.asked.filter((one) => one.method === "POST")).toHaveLength(1);
  desk.mends("POST /api/jobs");
  const job = await order("猫");
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  desk.becomes(job.id, "done");
  await poll();
  await waitFor(() =>
    expect(cardOf("猫").querySelector("video")).not.toBeNull(),
  );

  await unfold(cardOf("猫"));
  const bin = () => within(cardOf("猫")).getByRole("button", { name: "消す" });
  await fireEvent.click(bin());
  const dialog = () => screen.getByRole("dialog", { name: "動画を消す" });
  await fireEvent.click(
    within(dialog()).getByRole("button", { name: "やめる" }),
  );
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(cards()).toHaveLength(1);
  await fireEvent.click(bin());
  await fireEvent.click(within(dialog()).getByRole("button", { name: "消す" }));
  await waitFor(() => expect(cards()).toHaveLength(0));
  expect(
    desk.asked.filter((one) => one.method === "DELETE").map((one) => one.path),
  ).toEqual([`/api/jobs/${job.id}`]);
});

it("a list that cannot be read offers to try again", async () => {
  desk.fails("GET /api/jobs");
  open(desk);
  await waitFor(() =>
    expect(screen.getByText("読み込みに失敗しました")).toBeTruthy(),
  );
  // the form is there all the same: an order can still be written
  expect(words()).toBeTruthy();
  desk.mends("GET /api/jobs");
  await fireEvent.click(screen.getByRole("button", { name: "再試行" }));
  await waitFor(() =>
    expect(screen.queryByText("読み込みに失敗しました")).toBeNull(),
  );
  expect(screen.queryByRole("button", { name: "再試行" })).toBeNull();
});

it("orders made in quick succession reach the server one after the other", async () => {
  desk.label("解説");
  for (const text of ["一本目", "二本目", "三本目"]) {
    desk.has(text);
  }
  await ready();
  await waitFor(() => expect(cards()).toHaveLength(3));
  // the first new order is held on its way; a second one is made meanwhile
  desk.hold("PUT /api/labels/default/order");
  grip(2).focus();
  await fireEvent.keyDown(grip(2), { key: "ArrowUp" });
  await fireEvent.keyDown(document.activeElement!, { key: "ArrowUp" });
  await waitFor(() => expect(listed()).toEqual(["三本目", "一本目", "二本目"]));
  // another tab is read meanwhile: it does not wait for the order
  await fireEvent.click(tab("解説"));
  await waitFor(() =>
    expect(
      screen.getByRole("tabpanel", { name: "解説" }).getAttribute("data-state"),
    ).toBe("success"),
  );
  desk.release("PUT /api/labels/default/order");
  const kept = () =>
    desk.jobs
      .filter((job) => job.label === "default")
      .map((job) => job.instruction);
  await waitFor(() => expect(kept()).toEqual(["三本目", "一本目", "二本目"]));
  const puts = desk.asked.filter((one) => one.method === "PUT");
  expect(puts, "the second order waited for the first").toHaveLength(2);
  await fireEvent.click(tab("未分類"));
  await waitFor(() => expect(listed()).toEqual(["三本目", "一本目", "二本目"]));
});

it("a page that comes back into sight reads the order again at once", async () => {
  const [first, second] = [desk.has("一本目"), desk.has("二本目")];
  await ready();
  await waitFor(() => expect(listed()).toEqual(["一本目", "二本目"]));
  // another page puts the videos in another order; the clock of this one stands still
  await desk.fetch("/api/labels/default/order", {
    method: "PUT",
    body: JSON.stringify({ jobs: [second.id, first.id] }),
  });
  document.dispatchEvent(new Event("visibilitychange"));
  await waitFor(() => expect(listed()).toEqual(["二本目", "一本目"]));
});

it("a video in the making says about how long such a video takes", async () => {
  desk.has("一本目");
  await ready();
  const second = await order("二本目");
  desk.becomes(second.id, "generating");
  await poll();
  await waitFor(() =>
    expect(standing(cardOf("二本目"))).toMatch(
      /生成中 \d+:\d\d（およそ \d+:\d\d）$/,
    ),
  );
  expect(document.body.textContent).not.toContain("いつもは");
});

it("a desk with one model offers no choice, and makes its videos with that one", async () => {
  desk = fakeDesk({ info: "info.one" });
  await ready();
  expect(screen.queryByRole("combobox", { name: "モデル" })).toBeNull();
  expect(document.querySelectorAll("form select")).toHaveLength(0);

  const job = await order("猫が振り向く");
  desk.becomes(job.id, "done");
  await poll();
  const card = () => cardOf("猫が振り向く");
  await waitFor(() => expect(card().querySelector("video")).not.toBeNull());
  await unfold(card());
  await fireEvent.click(within(card()).getByText("詳しく"));
  expect(card().querySelector(".made")?.textContent).toMatch(
    /^seed \d+・unet（8 step・euler・simple）$/,
  );

  // another take of the job, made with that model as well
  const before = cards().length;
  await fireEvent.click(
    within(card()).getByRole("button", { name: "同じ内容でもう一度作る" }),
  );
  await waitFor(() => expect(desk.jobs[0].takes).toHaveLength(2));
  desk.becomes(job.id, "done-again");
  await poll();
  await waitFor(() =>
    expect(
      within(card()).getAllByRole("radio", { name: /^候補 2・出来た/ }),
    ).toHaveLength(1),
  );
  expect(cards()).toHaveLength(before);
  expect(card().querySelector(".made")?.textContent).toMatch(
    /^unet（8 step・euler・simple）$/,
  );
});

it("a desk without image models offers no still", async () => {
  desk = fakeDesk({ info: "info.one" });
  await ready();
  expect(screen.queryByRole("group", { name: "作る物" })).toBeNull();
  expect(screen.queryByRole("radio", { name: "静止画" })).toBeNull();
  expect(screen.getByRole("group", { name: "長さ" })).toBeTruthy();

  const job = await order("猫があくびをする");
  desk.becomes(job.id, "done");
  await poll();
  const card = () => cardOf("猫があくびをする");
  await waitFor(() => expect(card().querySelector("video")).not.toBeNull());
  // a frame becomes a picture of the next video, and nothing else
  await unfold(card());
  await fireEvent.click(
    within(card()).getByRole("button", { name: "コマを切り出す" }),
  );
  const cut = within(card()).getByRole("group", { name: "コマを切り出す" });
  expect(
    [...cut.querySelectorAll(".ends button")].map((one) =>
      one.textContent?.trim(),
    ),
  ).toEqual(["開始画", "終了画", "設定画"]);
});

it("a job under way goes on when the server is started again, and the page follows it", async () => {
  desk = fakeDesk({ info: "info.one" });
  await ready();
  const job = await order("猫が窓の外を見る");
  desk.becomes(job.id, "generating");
  await poll();
  const card = cardOf("猫が窓の外を見る");
  await waitFor(() =>
    expect(card.getAttribute("data-phase")).toBe("generating"),
  );
  const read = readings(desk);
  // every phase the card shows from here on
  const phases = new Set<string>();
  new MutationObserver(() =>
    phases.add(card.getAttribute("data-phase") ?? ""),
  ).observe(card, { attributes: true, attributeFilter: ["data-phase"] });

  // the server is down, and then up again: the job went on meanwhile (tests/desk.rs)
  desk.fails("*");
  await poll();
  await waitFor(() =>
    expect(screen.getByText("最新の状態を読み込めていません")).toBeTruthy(),
  );
  desk.mends("*");
  await poll();
  await waitFor(() =>
    expect(screen.queryByText("最新の状態を読み込めていません")).toBeNull(),
  );
  expect(card.getAttribute("data-phase")).toBe("generating");

  desk.becomes(job.id, "done");
  await poll();
  await waitFor(() => expect(card.getAttribute("data-phase")).toBe("done"));
  expect(card.querySelectorAll("video")).toHaveLength(1);
  expect([...phases]).not.toContain("failed");
  // the page was not read anew
  expect(read.count).toBe(0);
  expect(document.contains(card)).toBe(true);
  // the same version answers again: nothing is offered
  expect(screen.queryByText("新しい版になりました")).toBeNull();
});

/** Lets the time go by in which a page that has nothing under way reads the desk again. */
const idle = () => vi.advanceTimersByTimeAsync(4 * POLL_MS);

it("an open page with nothing in its form reads itself anew, once, when another version starts", async () => {
  await ready();
  const before = words();
  const read = readings(desk);
  // the desk is down, and starts again as another version
  desk.fails("*");
  await idle();
  desk.version = "99.0.0";
  desk.mends("*");
  await idle();
  await waitFor(() => expect(read.count).toBe(1));
  // the page that was read anew is another document
  await waitFor(() => expect(document.contains(before)).toBe(false));
  // the version it was read for is still another than the page's: it is offered, not read
  // again (a page that read itself again would do so as soon as it was read, and offer nothing)
  await waitFor(() =>
    expect(screen.getByText("新しい版になりました")).toBeTruthy(),
  );
  expect(read.count).toBe(1);
});

it("an open page that holds words and a picture offers to read itself anew and keeps them", async () => {
  await ready();
  await fill(words(), "書きかけの指示");
  await fireEvent.click(within(slot("開始画")).getByRole("button"));
  const picker = screen.getByRole("dialog", { name: "開始画を選ぶ" });
  await fireEvent.click(
    within(picker).getByRole("button", { name: "ファイルから" }),
  );
  await chooseFiles([png("cat.png")]);
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "開始画を選ぶ" })).toBeNull(),
  );
  const picked = () =>
    within(slot("開始画")).getByRole("button", { name: "開始画を替える" });
  expect(picked()).toBeTruthy();
  const before = words();
  const read = readings(desk);
  desk.version = "99.0.0";
  await idle();
  const offer = await screen.findByRole("button", { name: "読み込み直す" });
  expect(screen.getByText("新しい版になりました")).toBeTruthy();
  expect(read.count).toBe(0);
  expect(document.contains(before)).toBe(true);
  expect((words() as HTMLTextAreaElement).value).toBe("書きかけの指示");
  expect(picked()).toBeTruthy();

  await fireEvent.click(offer);
  await waitFor(() => expect(read.count).toBe(1));
  await waitFor(() => expect(document.contains(before)).toBe(false));
});
