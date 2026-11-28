// The jobs put at another place of the list in explicit reorder mode, and under another label from detail.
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
  detail,
  dialog,
  enableReorder,
  focusOn,
  grip,
  jobMenuAct,
  listed,
  made,
  opened,
  opener,
  order,
  press,
  ready,
  standing,
  tab,
  tallied,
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

const kept = (label = "default") =>
  desk.jobs.filter((job) => job.label === label).map((job) => job.instruction);

const puts = (label = "default") =>
  desk.asked
    .filter(
      (one) =>
        one.method === "PUT" && one.path === `/api/labels/${label}/order`,
    )
    .map((one) => (one.body as { jobs: string[] }).jobs);

const moves = () =>
  desk.asked
    .filter(
      (one) => one.method === "PATCH" && one.path.startsWith("/api/jobs/"),
    )
    .map((one) => [
      one.path.split("/")[3],
      (one.body as { label: string }).label,
    ]);

const kindMark = (card: HTMLElement) =>
  card.querySelector(":scope > .kind svg");

it("a video is put under another label from its detail stage", async () => {
  await ready(desk);
  await addLabel("解説", false);
  await addLabel("別室", true);
  await fireEvent.click(tab("未分類"));
  const job = await order(desk, "猫が窓の外を見る");
  await made(desk, job.id);

  const card = cardOf("猫が窓の外を見る");
  await unfold(card);
  const moreBtn = () =>
    within(detail()).getByRole("button", { name: "この仕事のメニュー" });
  await jobMenuAct(detail(), "ラベルを移す");
  expect(
    within(dialog("ラベルを移す"))
      .getAllByRole("button")
      .map((one) => one.textContent?.replace(/\s+/g, " ").trim()),
  ).toEqual(["", "解説", "別室 R18"]);
  await press("Escape");
  await closed("ラベルを移す");
  await focusOn(moreBtn);
  expect(moves(), "given up, nothing is moved").toEqual([]);

  await jobMenuAct(detail(), "ラベルを移す");
  await click(
    within(dialog("ラベルを移す")).getByRole("button", { name: "別室 R18" }),
  );
  await closed("ラベルを移す");
  await waitFor(() => expect(cards()).toHaveLength(0));
  await focusOn(words);
  const zone = desk.labels.find((one) => one.name === "別室")!;
  expect(moves()).toEqual([[job.id, zone.id]]);

  await fireEvent.click(tab("別室 R18"));
  await waitFor(() => expect(listed()).toEqual(["猫が窓の外を見る"]));
  const video = cards()[0].querySelector("video");
  expect(video).not.toBeNull();
  expect(video!.getAttribute("src")).toContain(`/api/jobs/${job.id}/`);
});

it("the order is changed with the keyboard once reorder mode is enabled", async () => {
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
  await enableReorder();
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

  // Tab moves from grip to row button, and Enter opens the detail stage
  await press("Tab");
  await focusOn(() => opener(cards()[2]));
  await press("Enter");
  await waitFor(() =>
    expect(opener(cards()[2]).getAttribute("aria-current")).toBe("true"),
  );
  expect(detail().querySelector("video")?.hasAttribute("controls")).toBe(true);
});

const SIX = [
  "猫が窓の外を見る",
  "りんごが机の上で転がる",
  "色の板がゆっくり回る",
  "青い空と白い雲",
  "犬が庭を走る",
  "鳥が木の枝にとまる",
];

function six(order: number[]) {
  const states = ["done", "done", "done", "still", "failed", "generating"];
  for (const n of order) {
    desk.has(SIX[n], states[n]);
  }
}

it("compact rows are put in another order with the mouse and keys while detail selection stays", async () => {
  six([1, 2, 0, 3, 4, 5]);
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(6));
  await enableReorder();
  grip(2).focus();
  await press("ArrowUp");
  await press("ArrowUp");
  await waitFor(() => expect(listed()).toEqual(SIX));
  await waitFor(() => expect(kept()).toEqual(SIX));

  await unfold(cards()[1]);
  const held = grip(0);
  await fireEvent.pointerDown(held, { pointerId: 1, button: 0, clientY: 200 });
  await fireEvent.pointerMove(held, { pointerId: 1, clientY: 220 });
  await waitFor(() => expect(cards()[0].classList.contains("held")).toBe(true));
  for (const card of cards()) {
    expect(kindMark(card), listed()[cards().indexOf(card)]).not.toBeNull();
  }
  await press("Escape");
  await waitFor(() =>
    expect(cards()[0].classList.contains("held")).toBe(false),
  );
  expect(opened()).toEqual([false, true, false, false, false, false]);
  expect(detail().querySelector("video[controls]")).not.toBeNull();
  expect(listed()).toEqual(SIX);

  grip(0).focus();
  for (let step = 0; step < 3; step += 1) {
    await press("ArrowDown");
  }
  const after = [SIX[1], SIX[2], SIX[3], SIX[0], SIX[4], SIX[5]];
  await waitFor(() => expect(listed()).toEqual(after));
  await waitFor(() => expect(kept()).toEqual(after));
  expect(opened()).toEqual([true, false, false, false, false, false]);
  expect(detail().querySelector("video[controls]")).not.toBeNull();
});

it("a job of several takes moves to another place and another label whole", async () => {
  desk.has("上の動画");
  const job = desk.has("候補のある動画", "done-again");
  const to = desk.label("移す先");
  await ready(desk);
  await waitFor(() => expect(listed()).toEqual(["上の動画", "候補のある動画"]));
  await enableReorder();
  grip(1).focus();
  await press("ArrowUp");
  await waitFor(() => expect(kept()).toEqual(["候補のある動画", "上の動画"]));
  expect(tallied(cards()[0])).toBe("2/2");
  const card = cards()[0];
  await unfold(card);
  await jobMenuAct(detail(), "ラベルを移す");
  await click(
    within(dialog("ラベルを移す")).getByRole("button", { name: "移す先" }),
  );
  await waitFor(() => expect(cards()).toHaveLength(1));
  expect(moves()).toEqual([[job.id, to.id]]);
  expect(desk.asked.filter((one) => one.method === "DELETE")).toEqual([]);
  await fireEvent.click(tab("移す先"));
  await waitFor(() => expect(listed()).toEqual(["候補のある動画"]));
  expect(tallied(cards()[0])).toBe("2/2");
});
