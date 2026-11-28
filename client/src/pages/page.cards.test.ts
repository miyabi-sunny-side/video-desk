// Compact rows in the shelf and focused Master-Detail selection stage on the right.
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
  asking,
  cardOf,
  cards,
  detail,
  drawn,
  fill,
  focusOn,
  made,
  open,
  opened,
  opener,
  order,
  poll,
  press,
  queryDetail,
  ready,
  send,
  standing,
  tab,
  toWorkbench,
  unfold,
  wheel,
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

const SIX = [
  "猫が窓の外を見る",
  "りんごが机の上で転がる",
  "色の板がゆっくり回る",
  "青い空と白い雲",
  "犬が庭を走る",
  "鳥が木の枝にとまる",
];

function six() {
  for (const text of SIX.slice(0, 3)) {
    desk.has(text);
  }
  desk.has(SIX[3], "still");
  desk.has(SIX[4], "failed");
  desk.has(SIX[5], "generating");
}

async function sixShown() {
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(6));
}

async function readAnew() {
  cleanup();
  open(desk);
  await waitFor(() => expect(cards()).toHaveLength(6));
}

const NONE_SELECTED = [false, false, false, false, false, false];

const buttons = (name: string) =>
  within(screen.getByRole("list", { name: "作った動画" })).queryAllByRole(
    "button",
    { name },
  );

it("every card is a compact row at first, and no detail stage is open", async () => {
  six();
  await sixShown();
  await readAnew();
  expect(opened()).toEqual(NONE_SELECTED);
  expect(queryDetail()).toBeNull();
  for (const [n, text] of SIX.entries()) {
    const said = cards()[n].querySelector<HTMLElement>(".words")!;
    expect(said.textContent, text).toBe(text);
    expect(drawn(said), text).toBe(true);
  }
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
  for (const n of [0, 1, 2]) {
    const video = cards()[n].querySelector<HTMLElement>("video");
    expect(video && drawn(video), SIX[n]).toBe(true);
  }
  const thumb = cards()[3].querySelector<HTMLElement>("img.thumb");
  expect(thumb && drawn(thumb)).toBe(true);
  for (const n of [4, 5]) {
    expect(cards()[n].querySelectorAll("video, img"), SIX[n]).toHaveLength(0);
  }
  expect(standing(cards()[4])).toBe("prompt を書けませんでした");
  const danger = cards()[4].querySelector<HTMLElement>(".danger svg");
  expect(danger && drawn(danger)).toBe(true);
  expect(standing(cards()[5])).toMatch(/生成中 \d:\d\d/);
  const spinner = cards()[5].querySelector<HTMLElement>(".spinner");
  expect(spinner && drawn(spinner)).toBe(true);
});

it("selecting a row opens it in the focused detail stage without expanding the list", async () => {
  six();
  await sixShown();
  const card = cards()[1];
  for (const over of [".line", ".thumb", ".kind", ".marks"]) {
    const part = card.querySelector<HTMLElement>(`:scope > ${over}`)!;
    expect(getComputedStyle(part).pointerEvents, over).toBe("none");
  }
  await fireEvent.click(opener(card));
  expect(opener(card).getAttribute("aria-current")).toBe("true");
  expect(opened()).toEqual([false, true, false, false, false, false]);
  // The list item stays compact (no inline controls), while detail() holds the player and controls
  expect(card.querySelectorAll("video[controls]")).toHaveLength(0);
  const player = detail().querySelector<HTMLElement>("video[controls]");
  expect(player && drawn(player)).toBe(true);
  expect(
    within(detail()).getByRole("button", { name: "この仕事のメニュー" }),
  ).toBeTruthy();
  expect(
    within(detail()).getByRole("button", {
      name: "今のコマで KF候補作成",
    }),
  ).toBeTruthy();
  expect(
    within(detail()).getByRole("button", {
      name: "最終コマで KF候補作成",
    }),
  ).toBeTruthy();
  expect(within(detail()).getByText("詳しく")).toBeTruthy();

  // Switching to still, failed, and generating updates the single focused detail stage
  await unfold(cards()[3]);
  expect(opened()).toEqual([false, false, false, true, false, false]);
  const still = within(detail()).getByRole("img", { name: /^出来た静止画/ });
  expect(drawn(still)).toBe(true);

  await unfold(cards()[4]);
  await fireEvent.click(within(detail()).getByText("詳しく"));
  expect(detail().textContent).toContain("HTTP 500");

  await unfold(cards()[5]);
  expect(within(detail()).getByRole("button", { name: "止める" })).toBeTruthy();

  // Closing detail returns to the creation workbench
  await fireEvent.click(
    within(detail()).getByRole("button", { name: "作成窓口へ戻る" }),
  );
  expect(queryDetail()).toBeNull();
  expect(opened()).toEqual(NONE_SELECTED);
});

it("a row is opened with the keyboard and focuses cleanly in order", async () => {
  six();
  await sixShown();
  const row = opener(cards()[0]);
  row.focus();
  expect(document.activeElement).toBe(row);
  expect(screen.getByRole("button", { name: `動画 ${SIX[0]}` })).toBe(row);
  expect(
    screen.getByRole("button", {
      name: `動画 prompt を書けませんでした ${SIX[4]}`,
    }),
  ).toBe(opener(cards()[4]));
  await press("Enter");
  expect(row.getAttribute("aria-current")).toBe("true");
  expect(detail().getAttribute("data-job")).toBe(cards()[0].id.slice(4));
  // With reorder mode off, Tab moves straight to the next compact row
  await press("Tab");
  expect(document.activeElement).toBe(opener(cards()[1]));
});

it("selection persists via URL across reload and per label when switching tabs", async () => {
  six();
  await sixShown();
  await addLabel("解説", false);
  await fireEvent.click(tab("未分類"));
  await waitFor(() => expect(cards()).toHaveLength(6));
  await unfold(cards()[0]);
  expect(opened()).toEqual([true, false, false, false, false, false]);
  expect(window.location.pathname).toBe(
    `/labels/default/jobs/${cards()[0].id.slice(4)}`,
  );
  // Reloading keeps the URL-addressed job open in detail
  await readAnew();
  expect(cards()).toHaveLength(6);
  expect(opened()).toEqual([true, false, false, false, false, false]);
  await unfold(cards()[1]);
  await fireEvent.click(tab("解説"));
  await waitFor(() =>
    expect(
      screen.getByRole("tabpanel", { name: "解説" }).getAttribute("data-state"),
    ).toBe("success"),
  );
  // Returning to 未分類 restores the job that was open there
  await fireEvent.click(tab("未分類"));
  await waitFor(() => expect(cards()).toHaveLength(6));
  expect(opened()).toEqual([false, true, false, false, false, false]);
  // Explicit home navigation returns to the creation workbench
  await toWorkbench();
  expect(opened()).toEqual(NONE_SELECTED);
});

it("a new order comes in as a compact row, opens its detail immediately, and updates its status", async () => {
  await ready(desk);
  const first = await order(desk, SIX[0]);
  await made(desk, first.id);
  await toWorkbench();
  await fill(words(), SIX[1]);
  const job = await send(desk);
  const card = () => cards()[1];
  await waitFor(() =>
    expect(card().querySelector(".words")?.textContent).toBe(SIX[1]),
  );
  expect(detail().getAttribute("data-job")).toBe(job.id);
  expect(window.location.pathname).toBe(`/labels/default/jobs/${job.id}`);
  desk.becomes(job.id, "generating");
  await poll();
  await waitFor(() => expect(standing(card())).toMatch(/生成中 0:0\d/));
  const before = standing(card());
  await vi.advanceTimersByTimeAsync(2000);
  await waitFor(() => expect(standing(card())).not.toBe(before));
  await made(desk, job.id);
  expect(card().getAttribute("data-phase")).toBe("done");
  expect(within(card()).queryByRole("status")).toBeNull();
  const video = card().querySelector<HTMLElement>("video");
  expect(video && drawn(video)).toBe(true);
  expect(card().querySelectorAll("video[controls]")).toHaveLength(0);
  expect(opened()).toEqual([false, true]);
  await toWorkbench();
  expect(queryDetail()).toBeNull();
  expect(opened()).toEqual([false, false]);
});

it("a middle click on the row of a job of one take deletes it at once; on a job of several it does nothing", async () => {
  const one = desk.has("一本の動画");
  desk.has("候補の多い動画", "three-takes");
  const making = desk.has("作っている動画", "generating");
  desk.has("最後の動画");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(4));
  const row = (text: string) => opener(cardOf(text));
  const deleted = () =>
    desk.asked
      .filter((asked) => asked.method === "DELETE")
      .map((asked) => asked.path);
  expect(row("一本の動画").getAttribute("title")).toBe(
    "中クリックで削除・右クリックでメニュー",
  );
  expect(row("作っている動画").getAttribute("title")).toBe(
    "中クリックで削除・右クリックでメニュー",
  );
  expect(row("候補の多い動画").getAttribute("title")).toBe(
    "右クリックでメニュー",
  );
  expect(await wheel(row("候補の多い動画"))).toBe(true);
  await wheel(row("一本の動画"), 2);
  expect(deleted()).toEqual([]);

  // Focus elsewhere stays when middle-clicking an unselected row
  await unfold(cardOf("一本の動画"));
  await toWorkbench();
  words().focus();
  expect(await wheel(row("一本の動画"))).toBe(true);
  await waitFor(() => expect(cards()).toHaveLength(3));
  expect(asking()).toBeNull();
  expect(document.activeElement).toBe(words());

  // In the making: stopped first; focus moves on
  desk.leads("DELETE /api/jobs/{}", "deleted.making");
  row("作っている動画").focus();
  await wheel(row("作っている動画"));
  await focusOn(() => row("最後の動画"));
  await waitFor(() =>
    expect(row("作っている動画").getAttribute("title")).toBe(
      "右クリックでメニュー",
    ),
  );
  await wheel(row("作っている動画"));
  expect(deleted()).toEqual([`/api/jobs/${one.id}`, `/api/jobs/${making.id}`]);
  desk.jobs.splice(desk.jobs.indexOf(making), 1);
  await poll();
  await waitFor(() => expect(cards()).toHaveLength(2));
});
