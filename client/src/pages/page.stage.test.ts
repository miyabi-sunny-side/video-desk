// The player as the list changes under it, and what closes it: another tab, the cross, Escape
// and the end of the videos. In jsdom, on the stand-in for the desk: the videos read their
// files as `films` has them, and where one stands and that it ended a test says, as the
// browser tells the page. Where the player and what closes it lie on the screen is for
// tests/page.rs.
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
  dialog,
  drawn,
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

/** The words of three videos, in their order. */
const THREE = ["一本目の動画", "二本目の動画", "三本目の動画"];

/** Lets the time go by in which a page that has nothing under way reads the desk again. */
const idle = () => vi.advanceTimersByTimeAsync(4 * POLL_MS);

it("the player follows the list as it is changed", async () => {
  films();
  await ready(desk);
  // nothing to play yet: the item is there and says why it cannot be chosen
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
  // the whole is as long as the videos together
  await waitFor(() => expect(whole()).toBeCloseTo(first + second + third, 2));

  // the video on the stage is put at another place: it stays on the stage, and the whole
  // stands where that video now lies
  await click(fromMark(2));
  await onAir(desk, THREE[2]);
  await playsTo(0.3);
  await click(button("一時停止"));
  await waitFor(() => expect(state()).toBe("paused"));
  const into = stands() - (first + second);
  expect(into).toBeCloseTo(0.3, 2);
  grip(2).focus();
  await press("ArrowUp");
  await waitFor(() =>
    expect(listed()).toEqual(["一本目の動画", "三本目の動画", "二本目の動画"]),
  );
  await waitFor(() => expect(current(1)).toBe("true"));
  await seen(() => expect(stands()).toBeCloseTo(first + into, 2));
  expect(onStage().file).toBe(fileOf(desk, THREE[2]));

  // the video on the stage is deleted: the one that stands where it stood shows, from its beginning
  await unfold(cards()[1]);
  await fireEvent.click(
    within(cards()[1]).getByRole("button", { name: "消す" }),
  );
  await fireEvent.click(
    within(dialog("動画を消す")).getByRole("button", { name: "消す" }),
  );
  await waitFor(() => expect(cards()).toHaveLength(2));
  await waitFor(() => expect(current(1)).toBe("true"));
  await waitFor(() =>
    expect(onStage()).toEqual({ file: fileOf(desk, THREE[1]), at: 0 }),
  );
  await waitFor(() => expect(whole()).toBeCloseTo(first + second, 2));
  await waitFor(() => expect(stands()).toBeCloseTo(first, 2));

  // a video is put back into the form to be changed: the form takes the place of the stage
  await unfold(cards()[0]);
  await fireEvent.click(
    within(cards()[0]).getByRole("button", { name: "直して作る" }),
  );
  await waitFor(() => expect(player()).toBeNull());
  await focusOn(words);
  expect(words()).toHaveProperty("value", "一本目の動画");

  // a video is made while the player is open: it is played after the others, and the
  // whole stands where it stood
  await play();
  await waitFor(() => expect(state()).toBe("playing"));
  await click(button("一時停止"));
  await moveTo(0.5);
  // ordered by another page: a page with nothing under way reads the list at every fourth look
  desk.has("三本目の動画");
  await idle();
  await waitFor(() => expect(cards()).toHaveLength(3));
  expect(drawn(fromMark(2))).toBe(true);
  const added = 1;
  await waitFor(() => expect(whole()).toBeCloseTo(first + second + added, 2));
  expect(stands()).toBeCloseTo(0.5, 2);
  expect(current(0)).toBe("true");

  // no video is left: the stage closes
  for (const left of [2, 1, 0]) {
    await unfold(cards()[0]);
    await fireEvent.click(
      within(cards()[0]).getByRole("button", { name: "消す" }),
    );
    await fireEvent.click(
      within(dialog("動画を消す")).getByRole("button", { name: "消す" }),
    );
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
  // the two videos before the last change places: the stage stays at the end
  const before = whole();
  grip(1).focus();
  await press("ArrowUp");
  await waitFor(() =>
    expect(listed()).toEqual(["二本目の動画", "一本目の動画", "三本目の動画"]),
  );
  expect(whole()).toBeCloseTo(before, 6);
  expect(state()).toBe("ended");
  // one press plays it from the beginning
  await click(button("再生"));
  await waitFor(() => expect(state()).toBe("playing"));
  await waitFor(() => expect(current(0)).toBe("true"));
  expect(stands()).toBeLessThan(1);
  await click(button("一時停止"));

  // a video made behind the end is still to be played: it plays on from there, then ends
  await press("End");
  await waitFor(() => expect(state()).toBe("ended"));
  await brought();
  // ordered by another page: a page with nothing under way reads the list at every fourth look
  desk.has("四本目の動画");
  await idle();
  await waitFor(() => expect(drawn(fromMark(3))).toBe(true));
  await waitFor(() => expect(state()).toBe("paused"));
  // the video on the stage is over: the next frame of the page finds it so, and goes on
  await click(button("再生"));
  await seen(() => expect(current(3)).toBe("true"));
  await onAir(desk, "四本目の動画");
  await ends();
  await waitFor(() => expect(state()).toBe("ended"));
});
it("the videos of an R18 label play under its tab, and are gone with it", async () => {
  // the files are read at once, until a test holds them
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
  // another tab: nothing of the label is left on the page, on the stage or behind it
  await click(tab("未分類"));
  await waitFor(() => expect(player()).toBeNull());
  expect(document.querySelectorAll("video")).toHaveLength(0);
  expect(drawn(words())).toBe(true);

  // left while its videos are still being read: nothing more of the label is asked for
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
  // what was asked for while the tab was open is answered now; nothing new follows it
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
  // what the form holds before the videos are played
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
  // one cross, above the picture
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

  // from a row of the list
  await play();
  opener(cards()[0]).focus();
  await press("Escape");
  await waitFor(() => expect(player()).toBeNull());
  expect(drawn(words())).toBe(true);
  expect(words()).toHaveProperty("value", "色の板がゆっくり回る");
  expect(opener(cards()[0]).getAttribute("aria-expanded")).toBe("false");

  // a window opened from a card: Escape closes the window alone, then the player
  await play();
  await unfold(cards()[0]);
  const move = () =>
    within(cards()[0]).getByRole("button", { name: "ラベルを移す" });
  await click(move());
  const moving = () => screen.queryByRole("dialog", { name: "ラベルを移す" });
  expect(moving()).not.toBeNull();
  await press("Escape");
  await waitFor(() => expect(moving()).toBeNull());
  expect(player()).not.toBeNull();
  await focusOn(move);
  await press("Escape");
  await waitFor(() => expect(player()).toBeNull());
  expect(drawn(words())).toBe(true);

  // the menu of a tab, and a card in hand
  await play();
  await fireEvent.contextMenu(tab("未分類"));
  await waitFor(() => expect(menu()).not.toBeNull());
  await press("Escape");
  await waitFor(() => expect(menu()).toBeNull());
  expect(player()).not.toBeNull();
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
