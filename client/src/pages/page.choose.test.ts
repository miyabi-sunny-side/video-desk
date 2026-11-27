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
  checked,
  doubleClick,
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
  // the adopted take: its number in bold, and nothing beside it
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
  // one take left: the card is as one of a single take, and the focus is on its row
  await waitFor(() => expect(takeList(card())).toBeNull());
  expect(within(card()).queryByRole("radio", { name: /^候補 4・/ })).toBeNull();
  expect(tallied(card())).toBeNull();
  await waitFor(() => expect(document.activeElement).toBe(opener(card())));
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
  await waitFor(() => expect(takeList(card())).toBeNull());
  await waitFor(() => expect(document.activeElement).toBe(opener(card())));
  // the page settles on take 2; that the others go is tests/desk.rs's
  expect(
    desk.asked
      .filter((one) => one.path.endsWith("/settle"))
      .map((one) => `${one.method} ${one.path}`),
  ).toEqual([`POST /api/jobs/${job.id}/takes/2/settle`]);
  expect(desk.jobs[0].takes.map((take) => take.n)).toEqual([2]);
});

it("a failed take is made again by a double click or Enter, once while it is made again, and one that was stopped from its menu; a middle click deletes a take at once", async () => {
  // four takes: one made, one ComfyUI could not make, one made, one in the making
  const job = desk.has("作り直す動画", "takes");
  // one that failed, and one made
  const other = desk.has("もう一つの動画", "failed-again");
  // a still of six takes, the last two stopped
  const still = desk.has("止めた静止画", "still-takes-stopped");
  // a seed for each take of its own, as the desk gives them: the samples have one for all
  for (const one of [job, other, still]) {
    for (const take of one.takes) {
      take.seed = 100 + take.n;
    }
  }
  /** What the page asked to make again of job `id`, and what it gave takes with. */
  const added = (id: string) =>
    desk.asked
      .filter(
        (one) => one.method === "POST" && one.path === `/api/jobs/${id}/takes`,
      )
      .map((one) => one.body);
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

  // pressed twice, the failed take is made again with its seed, last; pressed twice more while
  // that is sent, no other is
  desk.hold("POST /api/jobs/{}/takes");
  await doubleClick(card(), 2);
  await doubleClick(card(), 2);
  expect(added(job.id)).toEqual([{ retake: 2 }]);
  desk.release("POST /api/jobs/{}/takes");
  await waitFor(() => expect(pillName(card(), 5)).toBe("候補 5・順番待ち"));
  // the take on show stays, with its failure
  expect(checked(card(), 2)).toBe(true);
  expect(card().textContent).toContain("CUDA out of memory");
  // a take of its seed is under way: pressed twice, and Enter, nothing; its menu says why
  await doubleClick(card(), 2);
  await press("Enter");
  await menuOf(card(), 2);
  expect(takeItem("作り直す").getAttribute("aria-disabled")).toBe("true");
  expect(takeItem("作り直す").textContent).toContain("作り直しています");
  await press("Escape");
  expect(added(job.id)).toHaveLength(1);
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
  await waitFor(() => expect(added(other.id)).toEqual([{ retake: 1 }]));

  // a stopped take: pressed twice, and Enter, nothing; made again from its menu
  const third = () => cardOf("止めた静止画");
  await unfold(third());
  expect(pickOf(third(), 5).getAttribute("title")).toBe(
    "候補 5・止めました（中クリックで削除・右クリックでメニュー）",
  );
  await doubleClick(third(), 5);
  await press("Enter");
  expect(added(still.id)).toEqual([]);
  await menuOf(third(), 5);
  await fireEvent.click(takeItem("作り直す"));
  await waitFor(() => expect(added(still.id)).toEqual([{ retake: 5 }]));
  expect(takeMenu()).toBeNull();
  expect(patches()).toEqual([]);
});
