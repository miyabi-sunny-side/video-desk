// The jobs put at another place of the list, with the keys, and under another label from their
// cards: in jsdom, on the stand-in for the desk. Where a drag with the mouse or a finger drops a
// row is read off where the rows lie, which Playwright looks at (client/e2e/desk.spec.ts); what
// the desk keeps of an order and of a move is tests/desk.rs's.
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
  cardOf,
  cards,
  click,
  closed,
  dialog,
  focusOn,
  grip,
  listed,
  made,
  opened,
  opener,
  order,
  press,
  ready,
  standing,
  tab,
  tabStops,
  tallied,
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

/** The words of the jobs under a label, in the order the desk keeps. */
const kept = (label = "default") =>
  desk.jobs.filter((job) => job.label === label).map((job) => job.instruction);

/** The orders of a label the page sent, each the ids in it. */
const puts = (label = "default") =>
  desk.asked
    .filter(
      (one) =>
        one.method === "PUT" && one.path === `/api/labels/${label}/order`,
    )
    .map((one) => (one.body as { jobs: string[] }).jobs);

/** The moves of jobs to another label the page asked for: each the job's id and the label. */
const moves = () =>
  desk.asked
    .filter(
      (one) => one.method === "PATCH" && one.path.startsWith("/api/jobs/"),
    )
    .map((one) => [
      one.path.split("/")[3],
      (one.body as { label: string }).label,
    ]);

/** The mark of what a card's job makes, a video or a still: a folded row shows it. */
const kindMark = (card: HTMLElement) =>
  card.querySelector(":scope > .kind svg");

/**
 * What Tab goes on to from `from`, as a browser takes it: the stops of `tabStops`, and a video
 * that shows its controls, which a browser stops at as well (jsdom does not focus one).
 */
function nextStop(from: Element): Element | undefined {
  const follows = (one: Element, other: Element) =>
    Boolean(
      one.compareDocumentPosition(other) & Node.DOCUMENT_POSITION_FOLLOWING,
    );
  const stops = [
    ...tabStops(),
    ...document.querySelectorAll("video[controls]:not([tabindex='-1'])"),
  ].sort((one, other) => (follows(one, other) ? -1 : 1));
  return stops.find((one) => one !== from && follows(from, one));
}

it("a video is put under another label from its card", async () => {
  await ready(desk);
  await addLabel("解説", false);
  await addLabel("別室", true);
  await fireEvent.click(tab("未分類"));
  const job = await order(desk, "猫が窓の外を見る");
  await made(desk, job.id);

  const card = cardOf("猫が窓の外を見る");
  await unfold(card);
  const label = within(card).getByRole("button", { name: "ラベルを移す" });
  await click(label);
  expect(
    within(dialog("ラベルを移す"))
      .getAllByRole("button")
      .map((one) => one.textContent?.replace(/\s+/g, " ").trim()),
  ).toEqual(["", "解説", "別室 R18"]);
  await press("Escape");
  await closed("ラベルを移す");
  await focusOn(() => label);
  expect(moves(), "given up, nothing is moved").toEqual([]);

  await click(label);
  await click(
    within(dialog("ラベルを移す")).getByRole("button", { name: "別室 R18" }),
  );
  await closed("ラベルを移す");
  await waitFor(() => expect(cards()).toHaveLength(0));
  // no card is left in its place: the words of the form
  await focusOn(words);
  const zone = desk.labels.find((one) => one.name === "別室")!;
  expect(moves()).toEqual([[job.id, zone.id]]);

  await fireEvent.click(tab("別室 R18"));
  await waitFor(() => expect(listed()).toEqual(["猫が窓の外を見る"]));
  const video = cards()[0].querySelector("video");
  expect(video).not.toBeNull();
  // the video is read from the desk, under the label it is in now (that the desk still serves
  // it from the zone is tests/desk.rs's)
  expect(video!.getAttribute("src")).toContain(`/api/jobs/${job.id}/`);
});

it("the order is changed with the keyboard", async () => {
  desk.has("作れなかった物", "failed-comfyui");
  desk.has("一本目");
  desk.has("二本目");
  await ready(desk);
  await waitFor(() =>
    expect(listed()).toEqual(["作れなかった物", "一本目", "二本目"]),
  );
  expect(standing(cardOf("作れなかった物"))).toBe(
    "ComfyUI で動画を作れませんでした",
  );
  // a job without a video has a grip and no number: it is not joined
  expect(
    within(cards()[0]).getByRole("button", { name: "順番を入れ替える" }),
  ).toBe(grip(0));
  expect(
    within(cards()[1]).getByRole("button", {
      name: "1 本目。順番を入れ替える",
    }),
  ).toBe(grip(1));

  grip(2).focus();
  await press("ArrowUp");
  await waitFor(() =>
    expect(listed()).toEqual(["作れなかった物", "二本目", "一本目"]),
  );
  await focusOn(() => grip(1));
  expect(
    within(cards()[1]).getByRole("button", {
      name: "1 本目。順番を入れ替える",
    }),
  ).toBe(grip(1));
  expect(screen.getByText("2 番目へ移しました（全 3 件）")).toBeTruthy();
  await press("ArrowUp");
  await focusOn(() => grip(0));
  await waitFor(() =>
    expect(listed()).toEqual(["二本目", "作れなかった物", "一本目"]),
  );
  // at the top there is nowhere further to go: nothing is asked
  await waitFor(() => expect(puts()).toHaveLength(2));
  await press("ArrowUp");
  expect(puts()).toHaveLength(2);
  await press("ArrowDown");
  await press("ArrowDown");
  await focusOn(() => grip(2));
  await waitFor(() =>
    expect(listed()).toEqual(["作れなかった物", "一本目", "二本目"]),
  );
  await waitFor(() =>
    expect(kept()).toEqual(["作れなかった物", "一本目", "二本目"]),
  );
  const ids = (texts: string[]) =>
    texts.map((text) => desk.jobs.find((job) => job.instruction === text)!.id);
  expect(puts()).toEqual([
    ids(["作れなかった物", "二本目", "一本目"]),
    ids(["二本目", "作れなかった物", "一本目"]),
    ids(["作れなかった物", "二本目", "一本目"]),
    ids(["作れなかった物", "一本目", "二本目"]),
  ]);

  // the desk does not keep a new order: the page says so, shows the order that is kept, and
  // the grip keeps the focus (as a drag that is not kept does)
  desk.fails("PUT /api/labels/default/order");
  await press("ArrowUp");
  await waitFor(() =>
    expect(screen.getByRole("alert").textContent).toContain(
      "順番を保存できませんでした",
    ),
  );
  await waitFor(() =>
    expect(listed()).toEqual(["作れなかった物", "一本目", "二本目"]),
  );
  await focusOn(() => grip(2));
  expect(kept()).toEqual(["作れなかった物", "一本目", "二本目"]);
  // kept again, the next order is, and nothing is said any more
  desk.mends("PUT /api/labels/default/order");
  await press("ArrowUp");
  await waitFor(() =>
    expect(listed()).toEqual(["作れなかった物", "二本目", "一本目"]),
  );
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  await waitFor(() =>
    expect(kept()).toEqual(["作れなかった物", "二本目", "一本目"]),
  );
  await press("ArrowDown");
  await focusOn(() => grip(2));
  await waitFor(() =>
    expect(kept()).toEqual(["作れなかった物", "一本目", "二本目"]),
  );

  // the other things on a card are still reached by the keyboard, after the grip: its row,
  // and once it is open its video
  await press("Tab");
  await focusOn(() => opener(cards()[2]));
  await press("Enter");
  await waitFor(() =>
    expect(opener(cards()[2]).getAttribute("aria-expanded")).toBe("true"),
  );
  const video = cards()[2].querySelector("video");
  expect(video?.hasAttribute("controls")).toBe(true);
  expect(nextStop(opener(cards()[2]))).toBe(video);
});

/** What the six cards of the scene of six jobs were ordered with, in their order. */
const SIX = [
  "猫が窓の外を見る",
  "りんごが机の上で転がる",
  "色の板がゆっくり回る",
  "青い空と白い雲",
  "犬が庭を走る",
  "鳥が木の枝にとまる",
];

/** The desk holds six jobs in this order of SIX's: three videos, a still, one that failed, one in the making. */
function six(order: number[]) {
  const states = ["done", "done", "done", "still", "failed", "generating"];
  for (const n of order) {
    desk.has(SIX[n], states[n]);
  }
}

it("folded rows are put in another order with the mouse and the keys; an open card is open again after a drag", async () => {
  // as a drag with the mouse left them (where it drops the first is Playwright's): the first
  // below the third
  six([1, 2, 0, 3, 4, 5]);
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(6));
  // back with the keys
  grip(2).focus();
  await press("ArrowUp");
  await press("ArrowUp");
  await waitFor(() => expect(listed()).toEqual(SIX));
  await waitFor(() => expect(kept()).toEqual(SIX));

  // the second is open, without the mark of its kind; while the first is held every card is
  // one row, with the mark, and no video shows its controls
  await unfold(cards()[1]);
  expect(kindMark(cards()[1])).toBeNull();
  expect(cards()[1].querySelector("video[controls]")).not.toBeNull();
  const held = grip(0);
  await fireEvent.pointerDown(held, { pointerId: 1, button: 0, clientY: 200 });
  await fireEvent.pointerMove(held, { pointerId: 1, clientY: 220 });
  await waitFor(() => expect(cards()[0].classList.contains("held")).toBe(true));
  for (const card of cards()) {
    expect(kindMark(card), listed()[cards().indexOf(card)]).not.toBeNull();
  }
  expect(document.querySelectorAll("video[controls]")).toHaveLength(0);
  // given up, the drag leaves the open card open again, as a drop does
  await press("Escape");
  await waitFor(() =>
    expect(cards()[0].classList.contains("held")).toBe(false),
  );
  expect(opened()).toEqual([false, true, false, false, false, false]);
  expect(cards()[1].querySelector("video[controls]")).not.toBeNull();
  expect(kindMark(cards()[1])).toBeNull();
  expect(listed()).toEqual(SIX);

  // the first put below the fourth (as the mouse drops it, by where the rows lie, is
  // Playwright's): what was the second is open again, wherever it is now, and has no mark
  grip(0).focus();
  for (let step = 0; step < 3; step += 1) {
    await press("ArrowDown");
  }
  const after = [SIX[1], SIX[2], SIX[3], SIX[0], SIX[4], SIX[5]];
  await waitFor(() => expect(listed()).toEqual(after));
  await waitFor(() => expect(kept()).toEqual(after));
  expect(opened()).toEqual([true, false, false, false, false, false]);
  expect(cards()[0].querySelector("video[controls]")).not.toBeNull();
  expect(kindMark(cards()[0])).toBeNull();
  for (const card of cards().slice(1)) {
    expect(kindMark(card), listed()[cards().indexOf(card)]).not.toBeNull();
  }
});

it("a card of several takes moves to another place and another label whole", async () => {
  desk.has("上の動画");
  const job = desk.has("候補のある動画", "done-again");
  const to = desk.label("移す先");
  await ready(desk);
  await waitFor(() => expect(listed()).toEqual(["上の動画", "候補のある動画"]));
  // to the top, with the keyboard
  grip(1).focus();
  await press("ArrowUp");
  await waitFor(() => expect(kept()).toEqual(["候補のある動画", "上の動画"]));
  expect(tallied(cards()[0])).toBe("2/2");
  // to another label, with its takes
  const card = cards()[0];
  await unfold(card);
  await click(within(card).getByRole("button", { name: "ラベルを移す" }));
  await click(
    within(dialog("ラベルを移す")).getByRole("button", { name: "移す先" }),
  );
  await waitFor(() => expect(cards()).toHaveLength(1));
  // the whole job is moved, in one request: no take of it is deleted on the way
  expect(moves()).toEqual([[job.id, to.id]]);
  expect(desk.asked.filter((one) => one.method === "DELETE")).toEqual([]);
  await fireEvent.click(tab("移す先"));
  await waitFor(() => expect(listed()).toEqual(["候補のある動画"]));
  expect(tallied(cards()[0])).toBe("2/2");
});
