// The player of the page in jsdom: where the videos of a label are played one after the other.
// It reads its screens once a frame (requestAnimationFrame): a test of it fakes the frames with
// the page's clock (PLAYER_CLOCK) and lets them go by (`frames`). The videos read their files as
// `films` (page.ts) has them; where one stands, and that it ended, a test says.
import { fireEvent, screen, waitFor, within } from "@testing-library/svelte";
import { expect, vi } from "vitest";

import type { Desk } from "./desk";
import { cards, media, tab } from "./page";

/** What a test of the player fakes of the page's clock: its readings of the list, and its frames. What it waits for (setTimeout) runs. */
export const PLAYER_CLOCK: Parameters<typeof vi.useFakeTimers>[0] = {
  toFake: [
    "setInterval",
    "clearInterval",
    "Date",
    "requestAnimationFrame",
    "cancelAnimationFrame",
  ],
};

/** How long a frame of the page lasts, in milliseconds, on the page's clock. */
const FRAME_MS = 16;
/** Lets `count` frames of the page go by: the player reads its screens every frame. */
export const framesPass = (count = 2) =>
  vi.advanceTimersByTimeAsync(count * FRAME_MS);
/** Waits until `check` holds, frame by frame: what the player reads off its screens, it reads once a frame. */
export async function seen(check: () => void) {
  for (let frame = 0; frame < 30; frame += 1) {
    try {
      check();
      return;
    } catch {
      await framesPass(1);
    }
  }
  check();
}

/** The menu that is open; `null` while none is. */
export const menu = () => screen.queryByRole("menu");
/** Opens the menu of the tab `name`. */
export async function menuOfTab(name: string) {
  await fireEvent.contextMenu(tab(name));
  await waitFor(() => expect(menu()).not.toBeNull());
}
/** The item of a tab's menu that plays the label's videos one after the other. */
export const previewItem = () =>
  within(menu()!).getByRole("menuitem", { name: /^動画をつなぐ/ });
/** Where the videos of the open tab are played one after the other; `null` while it is closed. */
export const player = () =>
  screen.queryByRole("group", { name: "つないだ動画の再生" });
/** How the player stands: loading, playing, paused, ended or error. */
export const state = () => player()?.getAttribute("data-state");
/** Opens the menu of the tab `name` and has its videos played one after the other. */
export async function play(name = "未分類") {
  await menuOfTab(name);
  await fireEvent.click(previewItem());
  await waitFor(() => expect(player()).not.toBeNull());
}
/** The button of the player that plays and stops it, by what it says now. */
export const button = (name: "再生" | "一時停止") =>
  within(player()!).getByRole("button", { name });
/** Where the whole stands, and what moves it. */
export const position = () =>
  within(player()!).getByRole<HTMLInputElement>("slider", {
    name: "再生位置",
  });
/** Where the whole stands, in seconds. */
export const stands = () => position().valueAsNumber;
/** How long the whole is, in seconds. */
export const whole = () => Number(position().max);
/** Moves the whole to `seconds` with the slider, as a hand does. */
export const moveTo = (seconds: number) =>
  fireEvent.input(position(), { target: { value: String(seconds) } });
/** The two screens of the stage: the one in front plays, the other holds what plays next. */
export const front = () =>
  player()!.querySelector<HTMLVideoElement>("video.front")!;
export const back = () =>
  player()!.querySelector<HTMLVideoElement>("video:not(.front)")!;
/** The mark on the `n`th card (from 0) that plays from its video on; it tells the video that is on the stage. */
export const fromMark = (n: number) =>
  within(cards()[n]).getByRole("button", { name: "この動画から再生する" });
/** Whether the `n`th card is the one on the stage: "true", or `null`. */
export const current = (n: number) => fromMark(n).getAttribute("aria-current");
/** What is on the stage: the file the screen in front holds, and where it stands in it. */
export const onStage = () => ({
  file: front().getAttribute("src"),
  at: front().currentTime,
});

/** Where the file of the video ordered with `text` is served: the take its job uses. */
export function fileOf(desk: Desk, text: string): string {
  const job = desk.jobs.find((one) => one.instruction === text)!;
  return `/api/jobs/${job.id}/takes/${job.using}/video`;
}
/** The video on the stage plays on to `seconds` into it, and the page sees it. */
export async function playsTo(seconds: number) {
  media(front(), { currentTime: seconds });
  await framesPass();
}
/** The video on the stage plays to its end: it is over, and stands still there. */
export async function ends() {
  const screen = front();
  media(screen, { currentTime: screen.duration, paused: true });
  await framesPass();
}
/** Waits until the moment asked for is on the stage: the player brings nothing to it any more (its spinner is gone). */
export const brought = () =>
  waitFor(() => expect(player()!.querySelector(".busy")).toBeNull());
/** Waits until the video ordered with `text` plays on the stage. */
export const onAir = (desk: Desk, text: string) =>
  waitFor(() => {
    expect(onStage().file).toBe(fileOf(desk, text));
    expect(front().paused).toBe(false);
  });
