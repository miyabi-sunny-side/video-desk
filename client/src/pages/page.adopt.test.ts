// A take adopted, settled on, and the detail stage's bin; the player and the export take the adopted take.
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
  detail,
  doubleClick,
  fill,
  films,
  focusOn,
  jobMenuAct,
  make,
  media,
  menuOf,
  openJobMenu,
  opener,
  pickOf,
  pillName,
  poll,
  POLL_MS,
  press,
  pressPick,
  queryDetail,
  ready,
  settlingAsk,
  takeItem,
  takeList,
  takeMenu,
  takePill,
  toWorkbench,
  unfold,
  words,
} from "../testing/page";
import { play, player } from "../testing/player";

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

const idle = () => vi.advanceTimersByTimeAsync(4 * POLL_MS);
const videoOf = (el: HTMLElement) => el.querySelector("video")!;
const takeFile = (id: string, n: number) => `/api/jobs/${id}/takes/${n}/video`;
const adoptions = () =>
  desk.asked
    .filter((one) => one.method === "PATCH")
    .map((one) => (one.body as { chosen?: number }).chosen);
const kept = (id: string) =>
  desk.jobs.find((one) => one.id === id)?.takes.map((take) => take.n);

async function played(): Promise<string[]> {
  await play();
  const seen: string[] = [];
  const screens = () => [
    ...player()!.querySelectorAll<HTMLVideoElement>("video.front"),
  ];
  for (let turn = 0; turn < 10; turn += 1) {
    await waitFor(() =>
      expect(
        player()!.getAttribute("data-state") === "ended" ||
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
    await vi.advanceTimersByTimeAsync(50);
  }
  expect(player()!.getAttribute("data-state")).toBe("ended");
  return seen;
}

it("made again, compared, adopted and joined: the player and the export take the adopted take of each job", async () => {
  films();
  await ready(desk);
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
    await toWorkbench();
    await fireEvent.click(make());
    await waitFor(() => expect(added()).toHaveLength(n));
  }
  desk.becomes(job.id, "takes-three");
  await poll();
  const card = () => cardOf("見比べる動画");
  await waitFor(() => expect(card().getAttribute("data-phase")).toBe("done"));
  expect(cards()).toHaveLength(1);
  await unfold(card());
  for (const n of [2, 3, 1]) {
    await pressPick(detail(), n);
    expect(videoOf(detail()).getAttribute("src")).toBe(takeFile(job.id, n));
  }
  desk.leads("PATCH /api/jobs/{}", "chosen.three-second");
  await doubleClick(detail(), 2);
  await waitFor(() => expect(pillName(detail(), 2)).toMatch(/・採用$/));

  await toWorkbench();
  await fill(words(), "もう一つの動画");
  await fireEvent.click(make());
  await waitFor(() => expect(desk.jobs).toHaveLength(2));
  const other = desk.jobs[1];
  desk.becomes(other.id, "done");
  await poll();
  await waitFor(() => expect(cards()).toHaveLength(2));

  expect(await played()).toEqual([takeFile(job.id, 2), takeFile(other.id, 1)]);
  await fireEvent.click(
    within(player()!).getByRole("button", { name: "閉じる" }),
  );
  await unfold(card());
  desk.leads("PATCH /api/jobs/{}", "chosen.three-third");
  await doubleClick(detail(), 3);
  await waitFor(() => expect(pillName(detail(), 3)).toMatch(/・採用$/));
  expect(await played()).toEqual([takeFile(job.id, 3), takeFile(other.id, 1)]);

  await fireEvent.click(
    within(player()!).getByRole("button", { name: "depot に書き出す" }),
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
  const job = desk.has("四本の動画", "takes-all-made");
  await ready(desk);
  const card = () => cardOf("四本の動画");
  await waitFor(card);
  await unfold(card());
  expect(pillName(detail(), 1)).toBe("テイク 1・出来た・採用");
  expect(videoOf(detail()).paused).toBe(true);

  desk.becomes(job.id, "takes-fifth-making");
  await idle();
  await waitFor(() =>
    expect(pillName(detail(), 5)).toMatch(/^テイク 5・生成中/),
  );
  await doubleClick(detail(), 5);
  expect(checked(detail(), 5)).toBe(true);
  expect(adoptions()).toEqual([]);
  expect(pillName(detail(), 1)).toMatch(/・採用$/);
  await pressPick(detail(), 1);
  await waitFor(() => expect(videoOf(detail()).paused).toBe(false));

  desk.becomes(job.id, "takes-five");
  await poll();
  await waitFor(() => expect(pillName(detail(), 5)).toBe("テイク 5・出来た"));
  expect(checked(detail(), 1)).toBe(true);
  expect(videoOf(detail()).paused).toBe(false);
  expect(videoOf(detail()).getAttribute("src")).toBe(takeFile(job.id, 1));

  desk.hold("PATCH /api/jobs/{}");
  await doubleClick(detail(), 2);
  await doubleClick(detail(), 3);
  expect(adoptions()).toEqual([2]);
  desk.leads("PATCH /api/jobs/{}", "chosen.five-second", "chosen.five-third");
  desk.release("PATCH /api/jobs/{}");
  await waitFor(() => expect(adoptions()).toEqual([2, 3]));
  await waitFor(() => expect(pillName(detail(), 3)).toMatch(/・採用$/));
  expect(desk.jobs[0].chosen).toBe(3);
  expect(detail().querySelectorAll(".takes .adopted")).toHaveLength(1);
  cleanup();
  await ready(desk);
  await waitFor(card);
  await unfold(card());
  expect(pillName(detail(), 3)).toMatch(/・採用$/);
});

it("a right click opens the menu of a take under its pill and turns nothing; 採用 adopts, and says why when it cannot", async () => {
  const job = desk.has("四本の動画", "takes-all-made");
  await ready(desk);
  const card = () => cardOf("四本の動画");
  await waitFor(card);
  await unfold(card());
  await menuOf(detail(), 3);
  expect(checked(detail(), 1)).toBe(true);
  expect(takeMenu()!.getAttribute("aria-label")).toBe("テイク 3");
  expect(
    within(takeMenu()!)
      .getAllByRole("menuitem")
      .map((item) => item.textContent?.trim()),
  ).toEqual(["採用", "本採用", "作り直す 出来ています", "削除"]);
  expect(
    takeMenu()!.querySelectorAll('[role="menuitem"]:not([aria-disabled])'),
  ).toHaveLength(3);
  await focusOn(() => takeItem("採用"));
  await press("Escape");
  await waitFor(() => expect(takeMenu()).toBeNull());
  await focusOn(() => takePill(detail(), 3));
  expect(checked(detail(), 1)).toBe(true);

  await menuOf(detail(), 3);
  desk.leads("PATCH /api/jobs/{}", "chosen.four-third");
  await fireEvent.click(takeItem("採用"));
  await waitFor(() =>
    expect(pillName(detail(), 3)).toBe("テイク 3・出来た・採用"),
  );
  expect(pillName(detail(), 1)).toBe("テイク 1・出来た");
  expect(checked(detail(), 1)).toBe(true);
  expect(adoptions()).toEqual([3]);
  await menuOf(detail(), 3);
  expect(takeItem("採用").getAttribute("aria-disabled")).toBe("true");
  expect(takeItem("採用").textContent).toContain("採用しています");
  await fireEvent.click(takeItem("採用"));
  expect(takeMenu()).not.toBeNull();
  expect(adoptions()).toEqual([3]);
  await press("Escape");
  // The compact row thumbnail shows the adopted take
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
  await menuOf(detail(), 2);
  await fireEvent.click(takeItem("本採用"));
  expect(settlingAsk()!.getAttribute("aria-label")).toBe("テイク 2 を本採用");
  expect(settlingAsk()!.querySelector(".confirm")?.textContent).toBe(
    "ほかのテイク 3 件を消します。",
  );
  for (const how of ["Escape", "やめる", "scrim"] as const) {
    if (how !== "Escape") {
      await menuOf(detail(), 2);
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
      await fireEvent.click(asked.parentElement!.querySelector(".scrim")!);
    }
    await waitFor(() => expect(settlingAsk(), how).toBeNull());
    await focusOn(() => takePill(detail(), 2));
    expect(within(takeList(detail())!).getAllByRole("radio")).toHaveLength(4);
  }
  expect(settles()).toEqual([]);

  await menuOf(detail(), 2);
  await fireEvent.click(takeItem("本採用"));
  desk.leads("POST /api/jobs/{}/takes/{}/settle", "settled.second");
  await fireEvent.click(
    within(settlingAsk()!).getByRole("button", { name: "本採用" }),
  );
  const pills = () => within(takeList(detail())!).getAllByRole("radio");
  await waitFor(() => expect(pills()).toHaveLength(1));
  await focusOn(() => takePill(detail(), 2));
  expect(settles()).toEqual([`/api/jobs/${job.id}/takes/2/settle`]);
  expect(kept(job.id)).toEqual([2]);
  expect(videoOf(detail()).getAttribute("src")).toBe(takeFile(job.id, 2));

  desk.becomes(job.id, "settled-one-more");
  await idle();
  await waitFor(() => expect(pills().length).toBeGreaterThan(1));
  desk.becomes(job.id, "settled-two-making");
  await idle();
  await waitFor(() =>
    expect(pillName(detail(), 6)).toMatch(/^テイク 6・生成中/),
  );
  expect(pillName(detail(), 7)).toMatch(/^テイク 7・順番待ち/);
  await menuOf(detail(), 2);
  await fireEvent.click(takeItem("本採用"));
  expect(settlingAsk()!.querySelector(".confirm")?.textContent).toBe(
    "ほかのテイク 3 件を消します。作っている途中の物は、止めて消します。",
  );
  desk.leads("POST /api/jobs/{}/takes/{}/settle", "settled.stopping");
  await fireEvent.click(
    within(settlingAsk()!).getByRole("button", { name: "本採用" }),
  );
  await waitFor(() =>
    expect(
      within(detail()).queryByRole("radio", { name: /^テイク 5・/ }),
    ).toBeNull(),
  );
  expect(
    within(detail()).queryByRole("radio", { name: /^テイク 7・/ }),
  ).toBeNull();
  expect(pillName(detail(), 6)).toBe("テイク 6・止めています");
  expect(
    getComputedStyle(pickOf(detail(), 6).querySelector(".pill")!).opacity,
  ).toBe("0.5");
  expect(pillName(detail(), 2)).toBe("テイク 2・出来た・採用");
  expect(document.activeElement).not.toBe(document.body);
  desk.becomes(job.id, "settled-alone");
  await poll();
  await waitFor(() => expect(pills()).toHaveLength(1));
  expect(kept(job.id)).toEqual([2]);
});

it("every job isolates deletion in the header ⋯ menu, asks about the whole job, and moves focus on to the row in its place", async () => {
  desk.has("四本の動画", "takes-all-made");
  desk.has("一本の動画");
  const making = desk.has("作っている動画", "generating");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(3));
  expect(within(cards()[2]).getByRole("status").textContent).toContain(
    "生成中",
  );
  for (const n of [0, 1, 2]) {
    await unfold(cards()[n]);
    expect(binsOf(detail())).toHaveLength(0);
    const menu = await openJobMenu(detail());
    const del = within(menu).getByRole("menuitem", {
      name: "この仕事を丸ごと消す",
    });
    expect(del.classList.contains("danger")).toBe(true);
    await press("Escape");
  }
  const four = () => cardOf("四本の動画");
  await toWorkbench();
  expect(queryDetail()).toBeNull();
  await unfold(four());
  const moreBtn = () =>
    within(detail()).getByRole("button", { name: "この仕事のメニュー" });

  await jobMenuAct(detail(), "この仕事を丸ごと消す");
  const asked = () => screen.getByRole("dialog", { name: "動画を消す" });
  expect(asked().querySelector(".confirm")?.textContent).toBe(
    "テイク 4 件を全部と、渡した絵を消します。",
  );
  await fireEvent.click(
    within(asked()).getByRole("button", { name: "やめる" }),
  );
  await focusOn(moreBtn);
  await jobMenuAct(detail(), "この仕事を丸ごと消す");
  await fireEvent.click(within(asked()).getByRole("button", { name: "消す" }));
  await waitFor(() => expect(cards()).toHaveLength(2));
  await focusOn(() => opener(cards()[0]));

  await unfold(cards()[1]);
  await jobMenuAct(detail(), "この仕事を丸ごと消す");
  expect(asked().querySelector(".confirm")?.textContent).toBe(
    "この記録を消します。作っている途中の物は、止めて消します。",
  );
  desk.leads("DELETE /api/jobs/{}", "deleted.making");
  await fireEvent.click(within(asked()).getByRole("button", { name: "消す" }));
  await waitFor(() => expect(asking()).toBeNull());
  await focusOn(() => opener(cards()[0]));
  expect(opener(cards()[0]).closest("li")).toBe(cardOf("一本の動画"));
  desk.jobs.splice(desk.jobs.indexOf(making), 1);
  await poll();
  await waitFor(() => expect(cards()).toHaveLength(1));

  await unfold(cards()[0]);
  await jobMenuAct(detail(), "この仕事を丸ごと消す");
  expect(asked().querySelector(".confirm")?.textContent).toBe(
    "この動画と、渡した絵を消します。",
  );
  await fireEvent.click(within(asked()).getByRole("button", { name: "消す" }));
  await waitFor(() => expect(cards()).toHaveLength(0));
  await focusOn(words);
  expect(
    desk.asked.filter((one) => one.method === "DELETE").map((one) => one.path),
  ).toHaveLength(3);
});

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

async function tap(target: Element) {
  await finger(target, "pointerdown");
  await finger(target, "pointerup");
  await fireEvent.click(target);
}

it("a tap turns the detail stage to a take; a finger that rests on it opens its menu and turns nothing", async () => {
  desk.has("四本の動画", "takes-all-made");
  await ready(desk);
  const card = () => cardOf("四本の動画");
  await waitFor(card);
  await tap(opener(card()));
  expect(opener(card()).getAttribute("aria-current")).toBe("true");
  await tap(pickOf(detail(), 2));
  expect(checked(detail(), 2)).toBe(true);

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
  await finger(pickOf(detail(), 3), "pointerdown");
  expect(waiting).toHaveLength(1);
  waiting[0]();
  await waitFor(() =>
    expect(takeMenu()?.getAttribute("aria-label")).toBe("テイク 3"),
  );
  await finger(pickOf(detail(), 3), "pointerup");
  await fireEvent.click(pickOf(detail(), 3));
  expect(checked(detail(), 2)).toBe(true);
  expect(takeMenu()).not.toBeNull();
  await press("Escape");
  expect(checked(detail(), 2)).toBe(true);
});
