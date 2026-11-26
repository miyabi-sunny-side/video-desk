// The cards of the list, folded into rows and opened: in jsdom, on the stand-in for the desk.
// Where the rows lie and how tall they are (whether all six fit the window, what a press at a
// point of a row reaches) is the Playwright tests'.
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
  cards,
  drawn,
  fill,
  grip,
  made,
  open,
  opened,
  opener,
  order,
  poll,
  press,
  ready,
  send,
  standing,
  tab,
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

/** What the six cards were ordered with, in their order. */
const SIX = [
  "猫が窓の外を見る",
  "りんごが机の上で転がる",
  "色の板がゆっくり回る",
  "青い空と白い雲",
  "犬が庭を走る",
  "鳥が木の枝にとまる",
];

/**
 * The desk lists six jobs under the default label: three finished videos, a finished still,
 * one that failed and one in the making.
 */
function six() {
  for (const text of SIX.slice(0, 3)) {
    desk.has(text);
  }
  desk.has(SIX[3], "still");
  desk.has(SIX[4], "failed");
  desk.has(SIX[5], "generating");
}

/** Opens the page and waits until the list holds its six cards. */
async function sixShown() {
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(6));
}

/** Reads the page anew, as the browser does: what it keeps for the page (sessionStorage) stays. */
async function readAnew() {
  cleanup();
  open(desk);
  await waitFor(() => expect(cards()).toHaveLength(6));
}

const FOLDED = [false, false, false, false, false, false];

/** The buttons of the list called `name`. */
const buttons = (name: string) =>
  within(screen.getByRole("list", { name: "作った動画" })).queryAllByRole(
    "button",
    { name },
  );

it("every card is folded into one row at first, and all six fit in the window", async () => {
  six();
  await sixShown();
  await readAnew();
  expect(opened()).toEqual(FOLDED);
  for (const [n, text] of SIX.entries()) {
    const said = cards()[n].querySelector<HTMLElement>(".words")!;
    expect(said.textContent, text).toBe(text);
    expect(drawn(said), text).toBe(true);
  }
  // no player and none of the buttons of a card
  expect(document.querySelectorAll("video[controls]")).toHaveLength(0);
  for (const name of [
    "消す",
    "直して作る",
    "同じ内容でもう一度作る",
    "止める",
  ]) {
    expect(buttons(name), name).toHaveLength(0);
  }
  expect(screen.queryAllByText("詳しく")).toHaveLength(0);
  // the videos and the still show a small picture; the rest none
  for (const n of [0, 1, 2]) {
    const video = cards()[n].querySelector<HTMLElement>("video");
    expect(video && drawn(video), SIX[n]).toBe(true);
  }
  const thumb = cards()[3].querySelector<HTMLElement>("img.thumb");
  expect(thumb && drawn(thumb)).toBe(true);
  for (const n of [4, 5]) {
    expect(cards()[n].querySelectorAll("video, img"), SIX[n]).toHaveLength(0);
  }
  // where the failed one and the one in the making stand
  expect(standing(cards()[4])).toBe("prompt を書けませんでした");
  const danger = cards()[4].querySelector<HTMLElement>(".danger svg");
  expect(danger && drawn(danger)).toBe(true);
  expect(standing(cards()[5])).toMatch(/生成中 \d:\d\d/);
  const spinner = cards()[5].querySelector<HTMLElement>(".spinner");
  expect(spinner && drawn(spinner)).toBe(true);
});

it("a row opens its card when pressed, and folds it when pressed again", async () => {
  six();
  await sixShown();
  const card = cards()[1];
  // what lies over the row lets a press through to it (where a press at a point lands is the
  // Playwright test's): its words, its small picture, the mark of its kind and the chevron
  for (const over of [".line", ".thumb", ".kind", ".marks"]) {
    const part = card.querySelector<HTMLElement>(`:scope > ${over}`)!;
    expect(getComputedStyle(part).pointerEvents, over).toBe("none");
  }
  await fireEvent.click(opener(card));
  expect(opener(card).getAttribute("aria-expanded")).toBe("true");
  expect(opened()).toEqual([false, true, false, false, false, false]);
  const player = card.querySelector<HTMLElement>("video[controls]");
  expect(player && drawn(player)).toBe(true);
  expect(within(card).getByRole("button", { name: "消す" })).toBeTruthy();
  expect(
    within(card).getByRole("button", { name: "コマを切り出す" }),
  ).toBeTruthy();
  expect(within(card).getByText("詳しく")).toBeTruthy();
  // the words show once: in the row, all of them
  expect(within(card).getAllByText(SIX[1], { exact: true })).toHaveLength(1);
  // pressed again
  await fireEvent.click(opener(card));
  expect(opener(card).getAttribute("aria-expanded")).toBe("false");
  expect(card.querySelectorAll("video[controls]")).toHaveLength(0);
  // the small picture is the video the open card plays: pressed through it, the row opens it
  await fireEvent.click(opener(card));
  expect(opener(card).getAttribute("aria-expanded")).toBe("true");
  // the still opens to its picture, the failed job to why it failed
  await unfold(cards()[3]);
  const still = within(cards()[3]).getByRole("img", { name: /^出来た静止画/ });
  expect(drawn(still)).toBe(true);
  await unfold(cards()[4]);
  await fireEvent.click(within(cards()[4]).getByText("詳しく"));
  expect(cards()[4].textContent).toContain("HTTP 500");
  // the one in the making is stopped from inside
  await unfold(cards()[5]);
  expect(
    within(cards()[5]).getByRole("button", { name: "止める" }),
  ).toBeTruthy();
  // each opened on its own: two and more stay open together
  expect(opened()).toEqual([false, true, false, true, true, true]);
});

it("a row is opened and folded with the keyboard, and shows that it is focused", async () => {
  six();
  await sixShown();
  grip(0).focus();
  await press("Tab");
  const row = opener(cards()[0]);
  expect(document.activeElement).toBe(row);
  // the row is called by what its job makes and by what it says
  expect(
    screen.getByRole("button", { name: `動画 ${SIX[0]}`, expanded: false }),
  ).toBe(row);
  expect(
    screen.getByRole("button", {
      name: `動画 prompt を書けませんでした ${SIX[4]}`,
    }),
  ).toBe(opener(cards()[4]));
  // focused from the keyboard, it is what the ring of global.sass is drawn on (the ring itself,
  // which jsdom does not compute for :focus-visible, is the Playwright test's)
  expect(row.matches(":focus-visible")).toBe(true);
  await press("Enter");
  expect(row.getAttribute("aria-expanded")).toBe("true");
  expect(document.activeElement).toBe(row);
  await press(" ");
  expect(row.getAttribute("aria-expanded")).toBe("false");
  expect(document.activeElement).toBe(row);
  // the grip of the next row comes next
  await press("Tab");
  expect(document.activeElement).toBe(grip(1));
});

it("cards are folded again after the page is read anew, and after another tab", async () => {
  six();
  await sixShown();
  await addLabel("解説", false);
  await fireEvent.click(tab("未分類"));
  await waitFor(() => expect(cards()).toHaveLength(6));
  await unfold(cards()[0]);
  await unfold(cards()[2]);
  expect(opened()).toEqual([true, false, true, false, false, false]);
  await readAnew();
  expect(cards()).toHaveLength(6);
  expect(opened()).toEqual(FOLDED);
  await unfold(cards()[1]);
  await fireEvent.click(tab("解説"));
  await waitFor(() =>
    expect(
      screen.getByRole("tabpanel", { name: "解説" }).getAttribute("data-state"),
    ).toBe("success"),
  );
  await fireEvent.click(tab("未分類"));
  await waitFor(() => expect(cards()).toHaveLength(6));
  expect(opened()).toEqual(FOLDED);
});

it("a new order comes in as a folded row, says how it goes, and stays folded when it is made", async () => {
  await ready(desk);
  const first = await order(desk, SIX[0]);
  await made(desk, first.id);
  await fill(words(), SIX[1]);
  const job = await send(desk);
  const card = () => cards()[1];
  await waitFor(() =>
    expect(card().querySelector(".words")?.textContent).toBe(SIX[1]),
  );
  expect(opener(card()).getAttribute("aria-expanded")).toBe("false");
  desk.becomes(job.id, "generating");
  await poll();
  await waitFor(() => expect(standing(card())).toMatch(/生成中 0:0\d/));
  const before = standing(card());
  // the time it has taken goes on
  await vi.advanceTimersByTimeAsync(2000);
  await waitFor(() => expect(standing(card())).not.toBe(before));
  await made(desk, job.id);
  expect(card().getAttribute("data-phase")).toBe("done");
  expect(within(card()).queryByRole("status")).toBeNull();
  const video = card().querySelector<HTMLElement>("video");
  expect(video && drawn(video)).toBe(true);
  expect(card().querySelectorAll("video[controls]")).toHaveLength(0);
  expect(opened()).toEqual([false, false]);
});
