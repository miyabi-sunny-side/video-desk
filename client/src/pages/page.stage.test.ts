// The player as the list changes under it, and what closes it: another tab, the cross, Escape
// and the end of the videos.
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
  click,
  detail,
  dialog,
  drawn,
  enableReorder,
  fill,
  films,
  focusOn,
  grip,
  holding,
  listed,
  made,
  opener,
  order,
  POLL_MS,
  press,
  ready,
  slot,
  tab,
  unfold,
  wheel,
  words,
} from "../testing/page";
import {
  brought,
  button,
  current,
  ends,
  fileOf,
  framesPass,
  fromMark,
  menu,
  moveTo,
  onAir,
  onStage,
  play,
  player,
  PLAYER_CLOCK,
  playsTo,
  previewItem,
  seen,
  stands,
  state,
  whole,
} from "../testing/player";

let desk: Desk;

beforeEach(() => {
  vi.useFakeTimers(PLAYER_CLOCK);
  desk = fakeDesk();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  expect(desk.strays, "the page asked only what the desk answers").toEqual([]);
});

const THREE = ["一本目の動画", "二本目の動画", "三本目の動画"];
const idle = () => vi.advanceTimersByTimeAsync(4 * POLL_MS);

it("the player follows the list as it is changed", async () => {
  films();
  await ready(desk);
  await fireEvent.contextMenu(
    await screen.findByRole("tab", { name: "未分類" }),
  );
  await waitFor(() => expect(menu()).not.toBeNull());
  expect(previewItem().getAttribute("aria-disabled")).toBe("true");
  expect(previewItem().textContent).toContain("出来た動画がありません");
  await fireEvent.click(previewItem());
  expect(menu()).not.toBeNull();
  await press("Escape");
  expect(player()).toBeNull();

  cleanup();
  await holding(desk, ...THREE);
  const [first, second, third] = [1, 1, 1];
  await play();
  await waitFor(() => expect(state()).toBe("playing"));
  await click(button("一時停止"));
  await waitFor(() => expect(whole()).toBeCloseTo(first + second + third, 2));

  await click(fromMark(2));
  await onAir(desk, THREE[2]);
  await playsTo(0.3);
  await click(button("一時停止"));
  await waitFor(() => expect(state()).toBe("paused"));
  const into = stands() - (first + second);
  expect(into).toBeCloseTo(0.3, 2);
  await enableReorder();
  grip(2).focus();
  await press("ArrowUp");
  await waitFor(() =>
    expect(listed()).toEqual(["一本目の動画", "三本目の動画", "二本目の動画"]),
  );
  await waitFor(() => expect(current(1)).toBe("true"));
  await seen(() => expect(stands()).toBeCloseTo(first + into, 2));
  expect(onStage().file).toBe(fileOf(desk, THREE[2]));

  // deleting the video on the stage via middle click keeps preview open and advances to the next
  await wheel(opener(cards()[1]));
  await waitFor(() => expect(cards()).toHaveLength(2));
  await waitFor(() => expect(current(1)).toBe("true"));
  await waitFor(() =>
    expect(onStage()).toEqual({ file: fileOf(desk, THREE[1]), at: 0 }),
  );
  await waitFor(() => expect(whole()).toBeCloseTo(first + second, 2));
  await waitFor(() => expect(stands()).toBeCloseTo(first, 2));

  // selecting a row leaves preview and opens detail, where 直して作る loads the workbench
  await unfold(cards()[0]);
  await waitFor(() => expect(player()).toBeNull());
  await fireEvent.click(
    within(detail()).getByRole("button", { name: "直して作る" }),
  );
  await focusOn(words);
  expect(words()).toHaveProperty("value", "一本目の動画");

  await play();
  await waitFor(() => expect(state()).toBe("playing"));
  await click(button("一時停止"));
  await moveTo(0.5);
  desk.has("三本目の動画");
  await idle();
  await waitFor(() => expect(cards()).toHaveLength(3));
  expect(drawn(fromMark(2))).toBe(true);
  const added = 1;
  await waitFor(() => expect(whole()).toBeCloseTo(first + second + added, 2));
  expect(stands()).toBeCloseTo(0.5, 2);
  expect(current(0)).toBe("true");

  // deleting all videos closes the stage
  for (const left of [2, 1, 0]) {
    await wheel(opener(cards()[0]));
    await waitFor(() => expect(cards()).toHaveLength(left));
  }
  expect(cards()).toHaveLength(0);
  await waitFor(() => expect(player()).toBeNull());
  expect(drawn(words())).toBe(true);
});

it("played again after the list was changed at its end, the player begins anew", async () => {
  films();
  await holding(desk, ...THREE);
  await play();
  await waitFor(() => expect(state()).toBe("playing"));
  await click(button("一時停止"));
  await press("End");
  await waitFor(() => expect(state()).toBe("ended"));
  await brought();
  const before = whole();
  await enableReorder();
  grip(1).focus();
  await press("ArrowUp");
  await waitFor(() =>
    expect(listed()).toEqual(["二本目の動画", "一本目の動画", "三本目の動画"]),
  );
  expect(whole()).toBeCloseTo(before, 6);
  expect(state()).toBe("ended");
  await click(button("再生"));
  await waitFor(() => expect(state()).toBe("playing"));
  await waitFor(() => expect(current(0)).toBe("true"));
  expect(stands()).toBeLessThan(1);
  await click(button("一時停止"));

  await press("End");
  await waitFor(() => expect(state()).toBe("ended"));
  await brought();
  desk.has("四本目の動画");
  await idle();
  await waitFor(() => expect(drawn(fromMark(3))).toBe(true));
  await waitFor(() => expect(state()).toBe("paused"));
  await click(button("再生"));
  await seen(() => expect(current(3)).toBe("true"));
  await onAir(desk, "四本目の動画");
  await ends();
  await waitFor(() => expect(state()).toBe("ended"));
});

it("the videos of an R18 label play under its tab, and are gone with it", async () => {
  let held: Promise<void> | null = null;
  const { asked } = films(
    () => 1,
    () => held ?? Promise.resolve(),
  );
  await ready(desk);
  await addLabel("別室", true);
  for (const text of ["猫が窓の外を見る", "猫がこちらを向く"]) {
    const job = await order(desk, text);
    await made(desk, job.id);
  }
  await play("別室 R18");
  await waitFor(() => expect(state()).toBe("playing"));
  await waitFor(() => expect(current(0)).toBe("true"));
  await click(tab("未分類"));
  await waitFor(() => expect(player()).toBeNull());
  expect(document.querySelectorAll("video")).toHaveLength(0);
  expect(drawn(words())).toBe(true);

  await click(tab("別室 R18"));
  await waitFor(() => expect(cards()).toHaveLength(2));
  let letGo = () => {};
  held = new Promise<void>((go) => (letGo = go));
  const files = () => asked.filter((url) => url.includes("/takes/"));
  const before = files().length;
  await play("別室 R18");
  await waitFor(() => expect(files().length).toBeGreaterThan(before));
  await click(tab("未分類"));
  await waitFor(() => expect(player()).toBeNull());
  const asking = files().length;
  letGo();
  await framesPass(4);
  await vi.advanceTimersByTimeAsync(500);
  expect(files()).toHaveLength(asking);
});

it("the cross in the top right corner of the player closes it, and the form is as it was", async () => {
  films();
  await holding(desk, "猫が窓の外を見る", "りんごが机の上で転がる");
  expect(document.querySelectorAll("ul video")).toHaveLength(2);
  await fill(words(), "色の板がゆっくり回る");
  await fireEvent.click(within(slot("開始画")).getByRole("button"));
  await fireEvent.click(
    await within(dialog("開始画を選ぶ")).findByRole("button", {
      name: "執務室",
    }),
  );
  const picture = () => slot("開始画").querySelector("img");
  await waitFor(() => expect(picture()).not.toBeNull());
  expect(drawn(picture()!)).toBe(true);

  await play();
  const crosses = within(player()!).getAllByRole("button", { name: "閉じる" });
  expect(crosses).toHaveLength(1);
  expect(crosses[0].getAttribute("title")).toBe("閉じる");

  await click(crosses[0]);
  await waitFor(() => expect(player()).toBeNull());
  expect(drawn(words())).toBe(true);
  expect(words()).toHaveProperty("value", "色の板がゆっくり回る");
  expect(picture() && drawn(picture()!)).toBe(true);
  await focusOn(() => tab("未分類"));
});

it("Escape closes the player wherever the focus is; a window, a menu or a drag over the page gives way first", async () => {
  films();
  await holding(desk, "猫が窓の外を見る", "りんごが机の上で転がる");
  expect(document.querySelectorAll("ul video")).toHaveLength(2);
  await fill(words(), "色の板がゆっくり回る");

  await play();
  opener(cards()[0]).focus();
  await press("Escape");
  await waitFor(() => expect(player()).toBeNull());
  expect(drawn(words())).toBe(true);
  expect(words()).toHaveProperty("value", "色の板がゆっくり回る");

  // a modal opened over the player closes first on Escape, then the player
  await play();
  const add = () => screen.getByRole("button", { name: "ラベルを足す" });
  await click(add());
  const adding = () => screen.queryByRole("dialog", { name: "ラベルを足す" });
  expect(adding()).not.toBeNull();
  await press("Escape");
  await waitFor(() => expect(adding()).toBeNull());
  expect(player()).not.toBeNull();
  await focusOn(add);
  await press("Escape");
  await waitFor(() => expect(player()).toBeNull());
  expect(drawn(words())).toBe(true);

  // the menu of a tab, and a row in hand during reorder mode
  await play();
  await fireEvent.contextMenu(tab("未分類"));
  await waitFor(() => expect(menu()).not.toBeNull());
  await press("Escape");
  await waitFor(() => expect(menu()).toBeNull());
  expect(player()).not.toBeNull();
  await enableReorder();
  const held = grip(1);
  await fireEvent.pointerDown(held, { pointerId: 1, button: 0, clientY: 300 });
  await fireEvent.pointerMove(held, { pointerId: 1, clientY: 308 });
  await waitFor(() => expect(cards()[1].classList.contains("held")).toBe(true));
  await press("Escape");
  await waitFor(() =>
    expect(cards()[1].classList.contains("held")).toBe(false),
  );
  await fireEvent.pointerUp(held, { pointerId: 1, button: 0, clientY: 308 });
  expect(player()).not.toBeNull();
  await press("Escape");
  await waitFor(() => expect(player()).toBeNull());
});
