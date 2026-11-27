// The takes of a card: turned through and played, adopted, and deleted from their menu, with
// the mouse and with the keyboard. In jsdom, on the stand-in for the desk: the takes a job has
// after each change are the states the real desk answered (samples), and which take it then
// uses is tests/desk.rs's. What a decoded video shows (its colours) is tests/page.rs's.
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
  after,
  againOf,
  asking,
  binsOf,
  cardOf,
  cards,
  checked,
  doubleClick,
  fire,
  dropTake,
  media,
  menuOf,
  opener,
  pickOf,
  pillName,
  poll,
  press,
  pressPick,
  ready,
  settlingAsk,
  takeItem,
  takeList,
  takeMenu,
  takePill,
  tallied,
  unfold,
  wheel,
  fill,
  make,
  orders,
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

/** Where the focus is: not on the body, where it falls when what had it is gone. */
const focusKept = () => expect(document.activeElement).not.toBe(document.body);
/** The requests that chose the take a job uses. */
const patches = () =>
  desk.asked.filter((one) => one.method === "PATCH").map((one) => one.body);
/** The requests that deleted a take, by their paths. */
const dropped = () =>
  desk.asked
    .filter((one) => one.method === "DELETE" && one.path.includes("/takes/"))
    .map((one) => one.path);

it("the takes of a card are turned through and played, adopted by a double click, and deleted from their menu without a question", async () => {
  desk.has("一本だけの動画");
  // four takes: one made, one ComfyUI could not make, one made, one in the making
  const job = desk.has("候補を比べる動画", "takes");
  await ready(desk);
  const card = () => cardOf("候補を比べる動画");
  const video = () => card().querySelector("video");
  const source = (n: number) => `/api/jobs/${job.id}/takes/${n}/video`;

  // folded: how many takes, and how many of them were made; one take says nothing
  await waitFor(() => expect(tallied(card())).toBe("2/4"));
  expect(
    within(card()).getByRole("button", { name: /候補 4 本・出来た 2 本$/ }),
  ).toBe(opener(card()));
  expect(tallied(cardOf("一本だけの動画"))).toBeNull();
  expect(card().querySelectorAll("video.thumb")).toHaveLength(1);
  // the folded row shows the take the job uses
  expect(video()!.getAttribute("src")).toBe(source(1));

  // open: the adopted take, which is the first that was made before one is adopted
  await unfold(card());
  expect(checked(card(), 1)).toBe(true);
  expect(pillName(card(), 1)).toBe("候補 1・出来た・採用");
  expect(pillName(card(), 2)).toBe("候補 2・ComfyUI で動画を作れませんでした");
  expect(pillName(card(), 3)).toBe("候補 3・出来た");
  expect(pillName(card(), 4)).toMatch(/^候補 4・生成中 \d:\d\d/);
  // the adopted take: its number in bold and in the accent colour, and nothing beside it
  expect(pickOf(card(), 1).querySelector(".n.adopted")?.textContent).toBe("1");
  expect(card().querySelectorAll(".takes .adopted")).toHaveLength(1);
  // the video on show is the adopted take's (what it shows decoded is tests/page.rs's)
  expect(video()!.getAttribute("src")).toBe(source(1));
  expect(card().textContent).not.toContain("これを使う");
  expect(card().querySelectorAll(".count .spinner")).toHaveLength(1);

  // a press turns the card to a take that was made, and plays it from its start
  await pressPick(card(), 3);
  await waitFor(() => expect(video()!.getAttribute("src")).toBe(source(3)));
  await waitFor(() => expect(video()!.paused).toBe(false));
  expect(pillName(card(), 1)).toMatch(/・採用$/);
  // pressed again while it plays, it goes on; stopped, a press plays it from the start
  media(video()!, { currentTime: 0.4 });
  await pressPick(card(), 3);
  expect(video()!.currentTime).toBeGreaterThanOrEqual(0.4);
  video()!.pause();
  media(video()!, { currentTime: 0.6 });
  await pressPick(card(), 3);
  await waitFor(() => expect(video()!.paused).toBe(false));
  expect(video()!.currentTime).toBeLessThan(0.6);
  // the arrows turn it as well
  await press("ArrowLeft");
  await waitFor(() => expect(checked(card(), 2)).toBe(true));
  // a failed take says why, where its video would be, in the room of the video
  await waitFor(() => expect(video()).toBeNull());
  await fireEvent.click(within(card()).getByText("理由"));
  expect(card().querySelector<HTMLDetailsElement>(".aside details")!.open).toBe(
    true,
  );
  expect(card().textContent).toContain("CUDA out of memory");
  takePill(card(), 2).focus();
  await press("ArrowRight");
  await waitFor(() => expect(checked(card(), 3)).toBe(true));

  // the take under way is made while take 3 is on show: take 3 stays on show, and plays on
  desk.becomes(job.id, "takes-made");
  await after(() => expect(pillName(card(), 4)).toBe("候補 4・出来た"));
  expect(checked(card(), 3)).toBe(true);
  expect(video()!.getAttribute("src")).toBe(source(3));

  // a double click adopts it: the mark goes to take 3, and the video plays on
  expect(patches()).toHaveLength(0);
  await waitFor(() => expect(video()!.paused).toBe(false));
  media(video()!, { currentTime: 0.5 });
  desk.leads("PATCH /api/jobs/{}", "chosen.third");
  await doubleClick(card(), 3);
  await waitFor(() => expect(pillName(card(), 3)).toBe("候補 3・出来た・採用"));
  expect(pillName(card(), 1)).toBe("候補 1・出来た");
  // the page asks for take 3; that the desk keeps it is tests/desk.rs's
  expect(patches()).toEqual([{ chosen: 3 }]);
  expect(video()!.paused).toBe(false);
  expect(video()!.currentTime).toBeGreaterThanOrEqual(0.5);
  expect(document.activeElement).toBe(takePill(card(), 3));
  // pressed twice on the adopted take, nothing more is sent
  await doubleClick(card(), 3);
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(patches()).toHaveLength(1);
  // read anew, the page shows the adopted take: in the row, and open
  cleanup();
  await ready(desk);
  await waitFor(() => expect(video()!.getAttribute("src")).toBe(source(3)));
  await unfold(card());
  expect(checked(card(), 3)).toBe(true);
  expect(pillName(card(), 3)).toMatch(/・採用$/);

  // a take under way is deleted from its menu at once: it is stopped first, and goes then
  await fireEvent.click(againOf(card()));
  await waitFor(() => expect(desk.jobs[1].takes).toHaveLength(5));
  desk.becomes(job.id, "takes-adopted-making");
  await after(() => expect(pillName(card(), 5)).toMatch(/^候補 5・生成中/));
  // ComfyUI does not answer while the take is taken out of its queue: it stays meanwhile
  desk.leads("DELETE /api/jobs/{}/takes/{}", "take-stopping");
  await dropTake(card(), 5);
  await waitFor(() => expect(pillName(card(), 5)).toBe("候補 5・止めています"));
  expect(asking()).toBeNull();
  expect(
    getComputedStyle(pickOf(card(), 5).querySelector(".pill")!).opacity,
  ).toBe("0.5");
  await menuOf(card(), 5);
  expect(takeItem("削除").textContent).toContain("止めています");
  expect(takeItem("削除").getAttribute("aria-disabled")).toBe("true");
  await press("Escape");
  await waitFor(() => expect(document.activeElement).toBe(takePill(card(), 5)));
  // ComfyUI answers: the take has ended, and is gone
  desk.becomes(job.id, "takes-adopted");
  await after(() =>
    expect(
      within(card()).queryByRole("radio", { name: /^候補 5・/ }),
    ).toBeNull(),
  );
  expect(within(takeList(card())!).getAllByRole("radio")).toHaveLength(4);
  // the page asked once; that the desk stops it first and lets it go is tests/desk.rs's
  expect(dropped()).toEqual([`/api/jobs/${job.id}/takes/5`]);

  // one red bin, in the foot, for the whole card; no bin beside a take
  expect(binsOf(card())).toHaveLength(1);
  // in the colour of danger (what that colour is, resolved, is tests/page.rs's)
  expect(getComputedStyle(binsOf(card())[0]).color).toBe("var(--c-danger)");
  expect(within(takeList(card())!).queryAllByRole("button")).toHaveLength(0);

  // a take is deleted from its menu without a question; the focus stays on the take on show
  await dropTake(card(), 2);
  await waitFor(() =>
    expect(
      within(card()).queryByRole("radio", { name: /^候補 2・/ }),
    ).toBeNull(),
  );
  expect(asking()).toBeNull();
  expect(within(takeList(card())!).getAllByRole("radio")).toHaveLength(3);
  await waitFor(() => expect(document.activeElement).toBe(takePill(card(), 3)));
  // the adopted take goes: the first that was made is adopted again
  desk.leads("DELETE /api/jobs/{}/takes/{}", "jobs.takes-unadopted");
  await dropTake(card(), 3);
  await waitFor(() => expect(pillName(card(), 1)).toMatch(/・採用$/));
  await waitFor(focusKept);
  desk.leads("DELETE /api/jobs/{}/takes/{}", "jobs.takes-one-left");
  await dropTake(card(), 4);
  // one take left: its pill stays, and has the focus; the folded row counts nothing
  await waitFor(() =>
    expect(within(takeList(card())!).getAllByRole("radio")).toHaveLength(1),
  );
  expect(within(card()).queryByRole("radio", { name: /^候補 4・/ })).toBeNull();
  expect(tallied(card())).toBeNull();
  await waitFor(() =>
    expect(document.activeElement).toBe(
      card().querySelector(".takes input:checked"),
    ),
  );
  await fireEvent.click(binsOf(card())[0]);
  expect(screen.getByRole("dialog", { name: "動画を消す" })).toBe(asking());
  await fireEvent.click(
    within(asking()!).getByRole("button", { name: "消す" }),
  );
  await waitFor(() => expect(desk.jobs).toHaveLength(1));
  await waitFor(() =>
    expect(screen.queryByText("候補を比べる動画")).toBeNull(),
  );
  await waitFor(focusKept);
  expect(document.querySelectorAll(".problem")).toHaveLength(0);
});

it("a card is worked with the keyboard alone: given takes, turned and played, adopted, deleted from and settled on", async () => {
  // two takes made: an order, and a take given through the API
  const job = desk.has("キーボードの動画", "done-again");
  await ready(desk);
  const card = () => cardOf("キーボードの動画");
  await waitFor(card);
  opener(card()).focus();
  await press("Enter");
  expect(opener(card()).getAttribute("aria-expanded")).toBe("true");
  /** Presses Tab until `target` has the focus. */
  const tabTo = async (target: () => HTMLElement) => {
    for (let n = 0; n < 20 && document.activeElement !== target(); n += 1) {
      await press("Tab");
    }
    expect(document.activeElement).toBe(target());
  };
  // another take, twice, from the operations; the takes come after them
  await tabTo(() => againOf(card()));
  await press("Enter");
  await press("Enter");
  await waitFor(() =>
    expect(
      desk.asked.filter(
        (one) => one.method === "POST" && one.path.endsWith("/takes"),
      ),
    ).toHaveLength(2),
  );
  desk.becomes(job.id, "takes-all-made");
  await after(() =>
    expect(within(takeList(card())!).getAllByRole("radio")).toHaveLength(4),
  );
  await tabTo(() => takePill(card(), 1));
  // the arrows turn the card, and the take plays
  await press("ArrowRight");
  await waitFor(() => expect(checked(card(), 2)).toBe(true));
  expect(document.activeElement).toBe(takePill(card(), 2));
  await waitFor(() =>
    expect(card().querySelector("video")!.paused).toBe(false),
  );
  // Enter adopts the take
  desk.leads("PATCH /api/jobs/{}", "chosen.second");
  await press("Enter");
  await waitFor(() => expect(pillName(card(), 2)).toMatch(/・採用$/));
  expect(patches()).toEqual([{ chosen: 2 }]);
  expect(document.activeElement).toBe(takePill(card(), 2));
  // the menu key opens its menu, on 採用; the arrows pass over the line
  await press("ContextMenu");
  await waitFor(() => expect(takeMenu()).not.toBeNull());
  expect(takeMenu()!.getAttribute("aria-label")).toBe("候補 2");
  await waitFor(() => expect(document.activeElement).toBe(takeItem("採用")));
  await press("ArrowDown");
  expect(document.activeElement).toBe(takeItem("本採用"));
  await press("ArrowDown");
  expect(document.activeElement).toBe(takeItem("作り直す"));
  await press("ArrowDown");
  expect(document.activeElement).toBe(takeItem("削除"));
  await press("ArrowUp");
  expect(document.activeElement).toBe(takeItem("作り直す"));
  await press("Escape");
  await waitFor(() => expect(takeMenu()).toBeNull());
  await waitFor(() => expect(document.activeElement).toBe(takePill(card(), 2)));
  // Shift+F10 as well; 削除 goes at once, and the focus goes back to the take on show
  await press("ArrowRight");
  await waitFor(() => expect(checked(card(), 3)).toBe(true));
  await press("F10", { shiftKey: true });
  await waitFor(() => expect(takeMenu()).not.toBeNull());
  expect(takeMenu()!.getAttribute("aria-label")).toBe("候補 3");
  await press("End");
  expect(document.activeElement).toBe(takeItem("削除"));
  await press("Enter");
  await waitFor(() =>
    expect(
      within(card()).queryByRole("radio", { name: /^候補 3・/ }),
    ).toBeNull(),
  );
  expect(dropped()).toEqual([`/api/jobs/${job.id}/takes/3`]);
  expect(asking()).toBeNull();
  await waitFor(focusKept);
  await waitFor(() => expect(document.activeElement).toBe(takePill(card(), 2)));
  // 本採用 asks once: given up with Escape, gone on with Enter
  await press("ContextMenu");
  await waitFor(() => expect(takeMenu()).not.toBeNull());
  await press("ArrowDown");
  await press("Enter");
  await waitFor(() => expect(settlingAsk()).not.toBeNull());
  expect(screen.getByRole("dialog", { name: "候補 2 を本採用" })).toBe(
    settlingAsk(),
  );
  await waitFor(() =>
    expect(document.activeElement).toBe(
      within(settlingAsk()!).getByRole("button", { name: "やめる" }),
    ),
  );
  await press("Escape");
  await waitFor(() => expect(settlingAsk()).toBeNull());
  await waitFor(() => expect(document.activeElement).toBe(takePill(card(), 2)));
  expect(within(takeList(card())!).getAllByRole("radio")).toHaveLength(3);
  await press("ContextMenu");
  await waitFor(() => expect(takeMenu()).not.toBeNull());
  await press("ArrowDown");
  await press("Enter");
  await waitFor(() => expect(settlingAsk()).not.toBeNull());
  await waitFor(() =>
    expect(document.activeElement).toBe(
      within(settlingAsk()!).getByRole("button", { name: "やめる" }),
    ),
  );
  await press("Tab");
  expect(document.activeElement).toBe(
    within(settlingAsk()!).getByRole("button", { name: "本採用" }),
  );
  await press("Enter");
  await waitFor(() =>
    expect(within(takeList(card())!).getAllByRole("radio")).toHaveLength(1),
  );
  await waitFor(() => expect(document.activeElement).toBe(takePill(card(), 2)));
  // the page settles on take 2; that the others go is tests/desk.rs's
  expect(
    desk.asked
      .filter((one) => one.path.endsWith("/settle"))
      .map((one) => `${one.method} ${one.path}`),
  ).toEqual([`POST /api/jobs/${job.id}/takes/2/settle`]);
  expect(desk.jobs[0].takes.map((take) => take.n)).toEqual([2]);
});

it("a card of one take lists its take under its model as a card of several does, and its pill deletes the job at once", async () => {
  // made, in the making, failed and stopped: videos and stills
  const states: [string, string, boolean][] = [
    ["一本の動画", "done", true],
    ["作っている一本", "generating", true],
    ["失敗した一本", "failed-comfyui", true],
    ["止めた一本", "cancelled", true],
    ["一枚の静止画", "still", false],
    ["失敗した一枚", "still-failed", false],
  ];
  const jobs = states.map(([words, state]) => desk.has(words, state));
  /** The requests that deleted a job, by their paths. */
  const gone = () =>
    desk.asked
      .filter((one) => one.method === "DELETE" && !one.path.includes("/takes/"))
      .map((one) => one.path);
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(states.length));
  for (const [words, , video] of states) {
    const card = cardOf(words);
    await unfold(card);
    expect(within(takeList(card)!).getAllByRole("radio"), words).toHaveLength(
      1,
    );
    const models = [...card.querySelectorAll(".takes .model")];
    expect(models, words).toHaveLength(1);
    expect(models[0].textContent, words).not.toBe("");
    const lays = within(card).queryByRole("button", {
      name: "最後のコマを並べる",
    }) as HTMLButtonElement | null;
    if (video) {
      expect(lays?.disabled, words).toBe(true);
      expect(lays?.getAttribute("title"), words).toBe(
        "最後のコマを並べる（出来た候補が 2 本で使えます）",
      );
    } else {
      expect(lays, words).toBeNull();
    }
  }
  // 本採用 has no other take to delete: it stays, and says why
  await menuOf(cardOf("一本の動画"), 1);
  expect(takeItem("本採用").getAttribute("aria-disabled")).toBe("true");
  expect(takeItem("本採用").textContent).toContain("ほかに候補がありません");
  await press("Escape");

  // the middle button on its pill, and 削除 from its menu: the job goes, without a question
  expect(await wheel(pickOf(cardOf("一本の動画"), 1))).toBe(true);
  await waitFor(() => expect(cards()).toHaveLength(states.length - 1));
  await menuOf(cardOf("一枚の静止画"), 1);
  await fireEvent.click(takeItem("削除"));
  await waitFor(() => expect(cards()).toHaveLength(states.length - 2));
  expect(asking()).toBeNull();
  expect(gone()).toEqual([
    `/api/jobs/${jobs[0].id}`,
    `/api/jobs/${jobs[4].id}`,
  ]);
  expect(dropped()).toEqual([]);
  await waitFor(focusKept);
});

it("a take that failed or was stopped is made again under its number by a double click, Enter or its menu, once while it is sent; a middle click deletes a take at once", async () => {
  // four takes: one made, one ComfyUI could not make, one made, one in the making; and one
  // more, waiting
  const job = desk.has("作り直す動画", "takes");
  job.takes.push({ ...job.takes[3], n: 5, phase: "queued" });
  job.last_take = 5;
  // one that failed, and one made
  const other = desk.has("もう一つの動画", "failed-again");
  // a still of six takes, the last two stopped
  const still = desk.has("止めた静止画", "still-takes-stopped");
  // a job of one take that failed, and one of one take that was stopped
  const failed = desk.has("一本の失敗", "failed");
  const stopped = desk.has("一本の停止", "cancelled");
  /** The takes the page asked to make again of job `id`, by their numbers. */
  const retaken = (id: string) =>
    desk.asked
      .filter(
        (one) =>
          one.method === "POST" &&
          one.path.startsWith(`/api/jobs/${id}/takes/`) &&
          one.path.endsWith("/retake"),
      )
      .map((one) => Number(one.path.split("/")[5]));
  /** The requests that added takes, to any job. */
  const added = () =>
    desk.asked.filter(
      (one) => one.method === "POST" && one.path.endsWith("/takes"),
    );
  /** The numbers of the pills of a card. */
  const numbers = (one: HTMLElement) =>
    within(takeList(one)!)
      .getAllByRole("radio")
      .map((pill) => Number((pill as HTMLInputElement).value));
  await ready(desk);
  const card = () => cardOf("作り直す動画");
  await waitFor(card);
  await unfold(card());
  // what the mouse does to a take, on hover
  expect(pickOf(card(), 1).getAttribute("title")).toBe(
    "候補 1・出来た・採用（ダブルクリックで採用・中クリックで削除・右クリックでメニュー）",
  );
  expect(pickOf(card(), 2).getAttribute("title")).toBe(
    "候補 2・ComfyUI で動画を作れませんでした（ダブルクリックで作り直す・中クリックで削除・右クリックでメニュー）",
  );
  expect(pickOf(card(), 4).getAttribute("title")).toMatch(
    /^候補 4・生成中 .*（中クリックで削除・右クリックでメニュー）$/,
  );

  // pressed twice, the failed take goes back in the queue under its number; pressed twice more
  // while that is sent, nothing more is
  desk.hold("POST /api/jobs/{}/takes/{}/retake");
  await doubleClick(card(), 2);
  await doubleClick(card(), 2);
  expect(retaken(job.id)).toEqual([2]);
  desk.release("POST /api/jobs/{}/takes/{}/retake");
  await waitFor(() => expect(pillName(card(), 2)).toBe("候補 2・順番待ち"));
  expect(numbers(card())).toEqual([1, 2, 3, 4, 5]);
  // the take on show stays
  expect(checked(card(), 2)).toBe(true);
  // it waits: pressed twice, and Enter, nothing; its menu says why
  await doubleClick(card(), 2);
  await press("Enter");
  await menuOf(card(), 2);
  expect(takeItem("作り直す").getAttribute("aria-disabled")).toBe("true");
  expect(takeItem("作り直す").textContent).toContain("まだ出来ていません");
  await press("Escape");
  expect(retaken(job.id)).toEqual([2]);
  expect(added()).toEqual([]);
  expect(patches()).toEqual([]);

  // the middle button deletes a take at once, as 削除 does, and the page does not scroll by
  // itself; the right one does nothing
  expect(await wheel(pickOf(card(), 3), 2)).toBe(false);
  expect(dropped()).toEqual([]);
  desk.leads("DELETE /api/jobs/{}/takes/{}", "take-stopping");
  expect(await wheel(pickOf(card(), 5))).toBe(true);
  await waitFor(() => expect(pillName(card(), 5)).toBe("候補 5・止めています"));
  expect(asking()).toBeNull();
  // being stopped, it is not deleted twice
  await wheel(pickOf(card(), 5));
  await wheel(pickOf(card(), 3));
  await waitFor(() =>
    expect(
      within(card()).queryByRole("radio", { name: /^候補 3・/ }),
    ).toBeNull(),
  );
  expect(dropped()).toEqual([
    `/api/jobs/${job.id}/takes/5`,
    `/api/jobs/${job.id}/takes/3`,
  ]);
  await waitFor(focusKept);

  // Enter makes a failed take again as well
  const second = () => cardOf("もう一つの動画");
  await unfold(second());
  takePill(second(), 1).focus();
  await press("Enter");
  await waitFor(() => expect(retaken(other.id)).toEqual([1]));
  await waitFor(() => expect(pillName(second(), 1)).toBe("候補 1・順番待ち"));
  expect(numbers(second())).toEqual([1, 2]);

  // stopped takes: by a double click, and from the menu
  const third = () => cardOf("止めた静止画");
  await unfold(third());
  expect(pickOf(third(), 5).getAttribute("title")).toBe(
    "候補 5・止めました（ダブルクリックで作り直す・中クリックで削除・右クリックでメニュー）",
  );
  await doubleClick(third(), 5);
  await waitFor(() => expect(retaken(still.id)).toEqual([5]));
  await menuOf(third(), 6);
  await fireEvent.click(takeItem("作り直す"));
  await waitFor(() => expect(retaken(still.id)).toEqual([5, 6]));
  expect(takeMenu()).toBeNull();
  await waitFor(() => expect(pillName(third(), 6)).toBe("候補 6・順番待ち"));
  expect(numbers(third())).toEqual([1, 2, 3, 4, 5, 6]);

  // a job of one take: its pill does the same
  const alone = () => cardOf("一本の失敗");
  await unfold(alone());
  await doubleClick(alone(), 1);
  await doubleClick(alone(), 1);
  await waitFor(() => expect(pillName(alone(), 1)).toBe("候補 1・順番待ち"));
  expect(retaken(failed.id)).toEqual([1]);
  expect(numbers(alone())).toEqual([1]);
  const halted = () => cardOf("一本の停止");
  await unfold(halted());
  takePill(halted(), 1).focus();
  await press("Enter");
  await waitFor(() => expect(retaken(stopped.id)).toEqual([1]));
  expect(added()).toEqual([]);
  expect(patches()).toEqual([]);
});

it("the last frames of the takes that were made are laid side by side in the place of the player, and are pressed as the pills are", async () => {
  // one take made of two; three made of four; three made of two models
  const lonely = desk.has("一本だけ出来た動画", "failed-again");
  const job = desk.has("最後のコマを比べる動画", "takes-made");
  desk.has("二つのモデルの動画", "takes-models");
  await ready(desk);
  const card = () => cardOf("最後のコマを比べる動画");
  const lays = (one: HTMLElement) =>
    within(one).queryByRole("button", { name: "最後のコマを並べる" });
  const frames = (one = card()) =>
    within(one).queryByRole("group", { name: "最後のコマ" });
  const tiles = (one = card()) => within(frames(one)!).getAllByRole("radio");
  const tile = (n: number) =>
    within(frames()!).getByRole("radio", {
      name: new RegExp(`^最後のコマ・候補 ${n}・`),
    });
  const player = () => card().querySelector("video[controls]");
  await waitFor(() => expect(cards()).toHaveLength(3));

  // nothing to compare where one take was made: it keeps its place, and says why
  const alone = () => cardOf("一本だけ出来た動画");
  await unfold(alone());
  expect((lays(alone()) as HTMLButtonElement).disabled).toBe(true);
  expect(lays(alone())!.getAttribute("title")).toBe(
    "最後のコマを並べる（出来た候補が 2 本で使えます）",
  );
  expect(lays(alone())!.getAttribute("aria-pressed")).toBe("false");
  await unfold(card());
  expect(lays(card())!.getAttribute("aria-pressed")).toBe("false");
  expect(frames()).toBeNull();

  // laid side by side: the takes that were made, in the order of the pills, in the place of
  // the player; the take on show has its frame marked as its pill
  await fireEvent.click(lays(card())!);
  await waitFor(() => expect(frames()).not.toBeNull());
  expect(lays(card())!.getAttribute("aria-pressed")).toBe("true");
  expect(player()).toBeNull();
  const videos = () => [...frames()!.querySelectorAll("video")];
  expect(videos().map((one) => one.getAttribute("src"))).toEqual(
    [1, 3, 4].map((n) => `/api/jobs/${job.id}/takes/${n}/video`),
  );
  expect(videos().map((one) => [one.muted, one.preload, one.controls])).toEqual(
    Array(3).fill([true, "metadata", false]),
  );
  expect(tiles().map((one) => one.getAttribute("aria-label"))).toEqual([
    "最後のコマ・候補 1・出来た・採用",
    "最後のコマ・候補 3・出来た",
    "最後のコマ・候補 4・出来た",
  ]);
  expect((tile(1) as HTMLInputElement).checked).toBe(true);
  expect(frames()!.querySelector(".n.adopted")?.textContent).toBe("1");

  // each stands on its last frame once its length is known, and not before
  const [first] = videos();
  fire(first, "loadedmetadata");
  expect(first.currentTime).toBe(0);
  media(first, { duration: 1 });
  fire(first, "durationchange");
  expect(first.currentTime).toBeCloseTo(23.5 / 24);

  // a press shows that take, as its pill does; the arrows go on; a double click and Enter adopt
  await fireEvent.click(tile(3));
  await waitFor(() => expect(checked(card(), 3)).toBe(true));
  expect((tile(3) as HTMLInputElement).checked).toBe(true);
  expect(frames()).not.toBeNull();
  tile(3).focus();
  await press("ArrowRight");
  await waitFor(() => expect(checked(card(), 4)).toBe(true));
  await fireEvent.dblClick(tile(4).closest("label")!);
  await waitFor(() => expect(patches()).toEqual([{ chosen: 4 }]));
  // its menu is the pill's
  await fireEvent.contextMenu(tile(3).closest("label")!);
  await waitFor(() =>
    expect(takeMenu()?.getAttribute("aria-label")).toBe("候補 3"),
  );
  await press("Escape");
  await waitFor(() => expect(takeMenu()).toBeNull());

  // the video that goes on from the take on show begins with its last frame, cut from its tile
  const fourth = videos()[2];
  media(fourth, {
    duration: 2,
    readyState: 4,
    seeking: false,
    videoWidth: 160,
    videoHeight: 96,
  });
  await fireEvent.click(
    within(card()).getByRole("button", { name: "続きを作成" }),
  );
  await waitFor(() => expect(document.activeElement).toBe(words()));
  await fill(words(), "四本目の続き");
  await fireEvent.click(make());
  await waitFor(() => expect(orders(desk)).toHaveLength(1));
  expect((orders(desk)[0].get("first") as File).name).toBe(`${job.id}-048.png`);

  // the other cards lay theirs side by side as well: with the names of their models
  const models = cardOf("二つのモデルの動画");
  await unfold(models);
  await waitFor(() => expect(frames(models)).not.toBeNull());
  expect(
    [...frames(models)!.querySelectorAll(".tag")].map((one) => one.textContent),
  ).toEqual(["1 本体 A", "3 本体 A", "2 本体 B"]);

  // pressed again, the players come back
  await fireEvent.click(lays(card())!);
  await waitFor(() => expect(frames()).toBeNull());
  expect(frames(models)).toBeNull();
  expect(player()).not.toBeNull();

  // a second take made: it can be pressed
  desk.becomes(lonely.id, "done-again");
  await poll();
  await waitFor(() =>
    expect((lays(alone()) as HTMLButtonElement).disabled).toBe(false),
  );
  expect(lays(alone())!.getAttribute("title")).toBe("最後のコマを並べる");
});
