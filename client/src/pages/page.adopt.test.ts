// A take adopted, settled on, and the card's bin; the player and the export take the adopted
// take. In jsdom, on the stand-in for the desk: which take a job shows and uses, and which
// takes go, is the desk's rule (tests/desk.rs), and the stand-in moves a job to the state the
// real desk answered (`leads`, `becomes`).
import {
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { LONG_PRESS_MS } from "../lib/press";
import { fakeDesk, type Desk } from "../testing/desk";
import {
  asking,
  binsOf,
  cardOf,
  cards,
  checked,
  click,
  doubleClick,
  fill,
  films,
  focusOn,
  make,
  media,
  menuOf,
  opener,
  pickOf,
  pillName,
  poll,
  POLL_MS,
  press,
  pressPick,
  ready,
  settlingAsk,
  tab,
  takeItem,
  takeList,
  takeMenu,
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

/** Lets the time go by in which a page that has nothing under way reads the desk again. */
const idle = () => vi.advanceTimersByTimeAsync(4 * POLL_MS);

/** The video of a card: the take on show, open or folded. */
const videoOf = (card: HTMLElement) => card.querySelector("video")!;
/** Where the file of take `n` of job `id` is served. */
const takeFile = (id: string, n: number) => `/api/jobs/${id}/takes/${n}/video`;
/** The requests that adopted a take, each the take it asked for. */
const adoptions = () =>
  desk.asked
    .filter((one) => one.method === "PATCH")
    .map((one) => (one.body as { chosen?: number }).chosen);
/** The numbers of the takes job `id` has, as the desk keeps them. */
const kept = (id: string) =>
  desk.jobs.find((one) => one.id === id)?.takes.map((take) => take.n);

/** Where the videos of the open tab are played one after the other. */
const player = () => screen.getByRole("group", { name: "つないだ動画の再生" });

/** Opens the menu of the tab `name` and has its videos played one after the other. */
async function play(name = "未分類") {
  await fireEvent.contextMenu(tab(name));
  await fireEvent.click(
    await screen.findByRole("menuitem", { name: /^動画をつなぐ/ }),
  );
  await waitFor(player);
}

/**
 * Plays the videos of the open tab to their end: answers with what the player played, in
 * turn, each the file of a take (a video tells the player its end once it is over).
 */
async function played(): Promise<string[]> {
  await play();
  const seen: string[] = [];
  const screens = () => [...player().querySelectorAll("video")];
  for (let turn = 0; turn < 10; turn += 1) {
    await waitFor(() =>
      expect(
        player().getAttribute("data-state") === "ended" ||
          screens().some((one) => !one.paused),
      ).toBe(true),
    );
    const on = screens().find((one) => !one.paused);
    if (!on) {
      break;
    }
    seen.push(on.getAttribute("src") ?? "");
    media(on, { currentTime: on.duration, paused: true });
    Object.defineProperty(on, "ended", { value: true, configurable: true });
    // the next frame of the page finds it over
    await vi.advanceTimersByTimeAsync(50);
  }
  expect(player().getAttribute("data-state")).toBe("ended");
  return seen;
}

it("made again, compared, adopted and joined: the player and the export take the adopted take of each job", async () => {
  films();
  await ready(desk);
  // 作る three times, a take each
  await fill(words(), "見比べる動画");
  await fireEvent.click(make());
  await waitFor(() => expect(desk.jobs).toHaveLength(1));
  const job = desk.jobs[0];
  const added = () =>
    desk.asked.filter(
      (one) =>
        one.method === "POST" && one.path === `/api/jobs/${job.id}/takes`,
    );
  for (const n of [1, 2]) {
    await fireEvent.click(make());
    await waitFor(() => expect(added()).toHaveLength(n));
  }
  desk.becomes(job.id, "takes-three");
  await poll();
  const card = () => cardOf("見比べる動画");
  await waitFor(() => expect(card().getAttribute("data-phase")).toBe("done"));
  expect(cards()).toHaveLength(1);
  // compared: each take on show in turn
  await unfold(card());
  for (const n of [2, 3, 1]) {
    await pressPick(card(), n);
    expect(videoOf(card()).getAttribute("src")).toBe(takeFile(job.id, n));
  }
  // take 2 is adopted, by a double click on it
  desk.leads("PATCH /api/jobs/{}", "chosen.three-second");
  await doubleClick(card(), 2);
  await waitFor(() => expect(pillName(card(), 2)).toMatch(/・採用$/));
  // another job
  await fill(words(), "もう一つの動画");
  await fireEvent.click(make());
  await waitFor(() => expect(desk.jobs).toHaveLength(2));
  const other = desk.jobs[1];
  desk.becomes(other.id, "done");
  await poll();
  await waitFor(() => expect(cards()).toHaveLength(2));

  // the player plays the adopted take of the first job, then the second job
  expect(await played()).toEqual([takeFile(job.id, 2), takeFile(other.id, 1)]);
  await fireEvent.click(
    within(player()).getByRole("button", { name: "閉じる" }),
  );
  // adopted anew, the next play is that take
  desk.leads("PATCH /api/jobs/{}", "chosen.three-third");
  await doubleClick(card(), 3);
  await waitFor(() => expect(pillName(card(), 3)).toMatch(/・採用$/));
  expect(await played()).toEqual([takeFile(job.id, 3), takeFile(other.id, 1)]);

  // written to the depot: which take of each job is joined is the desk's (tests/desk.rs)
  await fireEvent.click(
    within(player()).getByRole("button", { name: "depot に書き出す" }),
  );
  await waitFor(() =>
    expect(
      desk.asked.filter(
        (one) =>
          one.method === "POST" && one.path === "/api/labels/default/export",
      ),
    ).toHaveLength(1),
  );
  desk.exported("default", "done");
  await poll();
  const row = () => screen.getByRole("group", { name: "depot への書き出し" });
  await waitFor(() =>
    expect(within(row()).getByRole("status").textContent?.trim()).toBe(
      "書き出しました",
    ),
  );
});

it("a double click adopts a take that was made and no other; the last of two in a row is adopted; a take made meanwhile changes nothing on show", async () => {
  // four takes, each made
  const job = desk.has("四本の動画", "takes-all-made");
  await ready(desk);
  const card = () => cardOf("四本の動画");
  await waitFor(card);
  await unfold(card());
  expect(pillName(card(), 1)).toBe("候補 1・出来た・採用");
  // an open card does not play by itself
  expect(videoOf(card()).paused).toBe(true);

  // a take in the making: a double click turns the card to it, and adopts nothing
  desk.becomes(job.id, "takes-fifth-making");
  await idle();
  await waitFor(() => expect(pillName(card(), 5)).toMatch(/^候補 5・生成中/));
  await doubleClick(card(), 5);
  expect(checked(card(), 5)).toBe(true);
  expect(adoptions()).toEqual([]);
  expect(pillName(card(), 1)).toMatch(/・採用$/);
  // where the foot of the card stays is Playwright's (its place on screen)
  await pressPick(card(), 1);
  await waitFor(() => expect(videoOf(card()).paused).toBe(false));

  // made while take 1 is on show: take 1 stays, and plays on
  desk.becomes(job.id, "takes-five");
  await poll();
  await waitFor(() => expect(pillName(card(), 5)).toBe("候補 5・出来た"));
  expect(checked(card(), 1)).toBe(true);
  expect(videoOf(card()).paused).toBe(false);
  expect(videoOf(card()).getAttribute("src")).toBe(takeFile(job.id, 1));

  // two double clicks in a row: the last is adopted, and stays so. The page sends them one at
  // a time, the second once the first is answered; each is answered as the desk answered it
  desk.hold("PATCH /api/jobs/{}");
  await doubleClick(card(), 2);
  await doubleClick(card(), 3);
  expect(adoptions()).toEqual([2]);
  desk.leads("PATCH /api/jobs/{}", "chosen.five-second", "chosen.five-third");
  desk.release("PATCH /api/jobs/{}");
  await waitFor(() => expect(adoptions()).toEqual([2, 3]));
  await waitFor(() => expect(pillName(card(), 3)).toMatch(/・採用$/));
  expect(desk.jobs[0].chosen).toBe(3);
  expect(card().querySelectorAll(".takes .adopted")).toHaveLength(1);
  // read anew, the page shows it so
  cleanup();
  await ready(desk);
  await waitFor(card);
  await unfold(card());
  expect(pillName(card(), 3)).toMatch(/・採用$/);
});

it("a right click opens the menu of a take under its pill and turns nothing; 採用 adopts, and says why when it cannot", async () => {
  const job = desk.has("四本の動画", "takes-all-made");
  await ready(desk);
  const card = () => cardOf("四本の動画");
  await waitFor(card);
  await unfold(card());
  await menuOf(card(), 3);
  expect(checked(card(), 1)).toBe(true);
  // where the menu lies (under the pill) is Playwright's
  expect(takeMenu()!.getAttribute("aria-label")).toBe("候補 3");
  expect(
    within(takeMenu()!)
      .getAllByRole("menuitem")
      .map((item) => item.textContent?.trim()),
  ).toEqual(["採用", "本採用", "削除"]);
  expect(
    takeMenu()!.querySelectorAll('[role="menuitem"]:not([aria-disabled])'),
  ).toHaveLength(3);
  await focusOn(() => takeItem("採用"));
  await press("Escape");
  await waitFor(() => expect(takeMenu()).toBeNull());
  await focusOn(() => takePill(card(), 3));
  expect(checked(card(), 1)).toBe(true);

  // 採用 from the menu: the star and the word go to take 3; the row shows it
  await menuOf(card(), 3);
  desk.leads("PATCH /api/jobs/{}", "chosen.four-third");
  await fireEvent.click(takeItem("採用"));
  await waitFor(() => expect(pillName(card(), 3)).toBe("候補 3・出来た・採用"));
  expect(pillName(card(), 1)).toBe("候補 1・出来た");
  expect(checked(card(), 1)).toBe(true);
  expect(adoptions()).toEqual([3]);
  await menuOf(card(), 3);
  expect(takeItem("採用").getAttribute("aria-disabled")).toBe("true");
  expect(takeItem("採用").textContent).toContain("採用しています");
  // pressed all the same, it does nothing, and the menu stays
  await fireEvent.click(takeItem("採用"));
  expect(takeMenu()).not.toBeNull();
  expect(adoptions()).toEqual([3]);
  await press("Escape");
  // folded, the row shows the adopted take
  await fireEvent.click(opener(card()));
  expect(opener(card()).getAttribute("aria-expanded")).toBe("false");
  await waitFor(() =>
    expect(videoOf(card()).getAttribute("src")).toBe(takeFile(job.id, 3)),
  );
});

it("本採用 asks once: given up, nothing goes; gone on, the other takes go, and those in the making are stopped first", async () => {
  const job = desk.has("四本の動画", "takes-all-made");
  await ready(desk);
  const card = () => cardOf("四本の動画");
  await waitFor(card);
  await unfold(card());
  const settles = () =>
    desk.asked
      .filter((one) => one.path.endsWith("/settle"))
      .map((one) => one.path);
  await menuOf(card(), 2);
  await fireEvent.click(takeItem("本採用"));
  expect(settlingAsk()!.getAttribute("aria-label")).toBe("候補 2 を本採用");
  expect(settlingAsk()!.querySelector(".confirm")?.textContent).toBe(
    "ほかの候補 3 本を消します。",
  );
  for (const how of ["Escape", "やめる", "scrim"] as const) {
    if (how !== "Escape") {
      await menuOf(card(), 2);
      await fireEvent.click(takeItem("本採用"));
    }
    const asked = settlingAsk()!;
    if (how === "Escape") {
      await press("Escape");
    } else if (how === "やめる") {
      await fireEvent.click(
        within(asked).getByRole("button", { name: "やめる" }),
      );
    } else {
      // the scrim beside the window: where it lies on screen is not looked at
      await fireEvent.click(asked.parentElement!.querySelector(".scrim")!);
    }
    await waitFor(() => expect(settlingAsk(), how).toBeNull());
    await focusOn(() => takePill(card(), 2));
    expect(within(takeList(card())!).getAllByRole("radio")).toHaveLength(4);
  }
  expect(settles()).toEqual([]);

  await menuOf(card(), 2);
  await fireEvent.click(takeItem("本採用"));
  desk.leads("POST /api/jobs/{}/takes/{}/settle", "settled.second");
  await fireEvent.click(
    within(settlingAsk()!).getByRole("button", { name: "本採用" }),
  );
  await waitFor(() => expect(takeList(card())).toBeNull());
  await focusOn(() => opener(card()));
  expect(settles()).toEqual([`/api/jobs/${job.id}/takes/2/settle`]);
  // which takes go, and their files, is the desk's (tests/desk.rs)
  expect(kept(job.id)).toEqual([2]);
  expect(videoOf(card()).getAttribute("src")).toBe(takeFile(job.id, 2));

  // two made, one waiting and one in the making: those go at once, this one once stopped
  desk.becomes(job.id, "settled-one-more");
  await idle();
  await waitFor(() => expect(takeList(card())).not.toBeNull());
  desk.becomes(job.id, "settled-two-making");
  await idle();
  await waitFor(() => expect(pillName(card(), 6)).toMatch(/^候補 6・生成中/));
  expect(pillName(card(), 7)).toMatch(/^候補 7・順番待ち/);
  await menuOf(card(), 2);
  await fireEvent.click(takeItem("本採用"));
  expect(settlingAsk()!.querySelector(".confirm")?.textContent).toBe(
    "ほかの候補 3 本を消します。作っている途中の物は、止めて消します。",
  );
  desk.leads("POST /api/jobs/{}/takes/{}/settle", "settled.stopping");
  await fireEvent.click(
    within(settlingAsk()!).getByRole("button", { name: "本採用" }),
  );
  await waitFor(() =>
    expect(
      within(card()).queryByRole("radio", { name: /^候補 5・/ }),
    ).toBeNull(),
  );
  expect(within(card()).queryByRole("radio", { name: /^候補 7・/ })).toBeNull();
  expect(pillName(card(), 6)).toBe("候補 6・止めています");
  expect(
    getComputedStyle(pickOf(card(), 6).querySelector(".pill")!).opacity,
  ).toBe("0.5");
  expect(pillName(card(), 2)).toBe("候補 2・出来た・採用");
  expect(document.activeElement).not.toBe(document.body);
  // the take in the making has stopped, and gone
  desk.becomes(job.id, "settled-alone");
  await poll();
  await waitFor(() => expect(takeList(card())).toBeNull());
  expect(kept(job.id)).toEqual([2]);
});

it("every card has one red bin at the right end of its foot, which asks about the whole card; the focus goes on to the card in its place", async () => {
  desk.has("四本の動画", "takes-all-made");
  desk.has("一本の動画");
  const making = desk.has("作っている動画", "generating");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(3));
  expect(within(cards()[2]).getByRole("status").textContent).toContain(
    "生成中",
  );
  // its colour, and where it lies, are Playwright's
  for (const n of [0, 1, 2]) {
    await unfold(cards()[n]);
    expect(binsOf(cards()[n])).toHaveLength(1);
    expect(
      cards()
        [n].querySelector(".foot .actions")
        ?.lastElementChild?.getAttribute("aria-label"),
    ).toBe("消す");
  }
  // folded and opened again: the same bin
  const four = () => cardOf("四本の動画");
  await fireEvent.click(opener(four()));
  expect(binsOf(four())).toHaveLength(0);
  await unfold(four());
  expect(binsOf(four())).toHaveLength(1);

  // the card of four takes: asked about all of them; given up, the bin has the focus
  await click(binsOf(four())[0]);
  const asked = () => screen.getByRole("dialog", { name: "動画を消す" });
  expect(asked().querySelector(".confirm")?.textContent).toBe(
    "候補 4 本を全部と、渡した絵を消します。",
  );
  await fireEvent.click(
    within(asked()).getByRole("button", { name: "やめる" }),
  );
  await focusOn(() => binsOf(four())[0]);
  await click(binsOf(four())[0]);
  await fireEvent.click(within(asked()).getByRole("button", { name: "消す" }));
  await waitFor(() => expect(cards()).toHaveLength(2));
  await focusOn(() => opener(cards()[0]));

  // a card in the making: it is stopped first, and the focus goes on at once
  await click(binsOf(cards()[1])[0]);
  expect(asked().querySelector(".confirm")?.textContent).toBe(
    "この記録を消します。作っている途中の物は、止めて消します。",
  );
  desk.leads("DELETE /api/jobs/{}", "deleted.making");
  await fireEvent.click(within(asked()).getByRole("button", { name: "消す" }));
  await waitFor(() => expect(asking()).toBeNull());
  await focusOn(() => opener(cards()[0]));
  expect(opener(cards()[0]).closest("li")).toBe(cardOf("一本の動画"));
  // it has stopped: the desk lets it go
  desk.jobs.splice(desk.jobs.indexOf(making), 1);
  await poll();
  await waitFor(() => expect(cards()).toHaveLength(1));

  // the last card: the words of the form
  await click(binsOf(cards()[0])[0]);
  expect(asked().querySelector(".confirm")?.textContent).toBe(
    "この動画と、渡した絵を消します。",
  );
  await fireEvent.click(within(asked()).getByRole("button", { name: "消す" }));
  await waitFor(() => expect(cards()).toHaveLength(0));
  await focusOn(words);
  // that the files of the jobs are gone is the desk's (tests/desk.rs)
  expect(
    desk.asked.filter((one) => one.method === "DELETE").map((one) => one.path),
  ).toHaveLength(3);
});

/** What a finger tells the page as it touches `target`, or leaves it. */
const finger = (target: Element, type: "pointerdown" | "pointerup") =>
  fireEvent(
    target,
    new PointerEvent(type, {
      pointerType: "touch",
      clientX: 8,
      clientY: 8,
      bubbles: true,
    }),
  );

/** A tap of a finger on `target`: it comes down, goes up, and the browser clicks there. */
async function tap(target: Element) {
  await finger(target, "pointerdown");
  await finger(target, "pointerup");
  await fireEvent.click(target);
}

it("a tap turns the card to a take; a finger that rests on it opens its menu and turns nothing", async () => {
  desk.has("四本の動画", "takes-all-made");
  await ready(desk);
  const card = () => cardOf("四本の動画");
  await waitFor(card);
  await tap(opener(card()));
  expect(opener(card()).getAttribute("aria-expanded")).toBe("true");
  await tap(pickOf(card(), 2));
  expect(checked(card(), 2)).toBe(true);

  // the finger rests on take 3 as long as a long press takes, on the clock of the page
  const waiting: (() => void)[] = [];
  const later = window.setTimeout;
  vi.spyOn(window, "setTimeout").mockImplementation(((
    run: () => void,
    ms?: number,
  ) => {
    if (ms === LONG_PRESS_MS) {
      waiting.push(run);
      return 0;
    }
    return later(run, ms);
  }) as typeof window.setTimeout);
  await finger(pickOf(card(), 3), "pointerdown");
  expect(waiting).toHaveLength(1);
  waiting[0]();
  await waitFor(() =>
    expect(takeMenu()?.getAttribute("aria-label")).toBe("候補 3"),
  );
  await finger(pickOf(card(), 3), "pointerup");
  await fireEvent.click(pickOf(card(), 3));
  expect(checked(card(), 2)).toBe(true);
  expect(takeMenu()).not.toBeNull();
  await press("Escape");
  expect(checked(card(), 2)).toBe(true);
});
