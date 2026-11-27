// The videos of a label played one after the other, as an export joins them: what the player
// plays, in which order, and where it is moved to. In jsdom, on the stand-in for the desk: the
// videos read their files as `films` has them, and where one stands and that it ended a test
// says, as the browser tells the page. The plan of the whole (lib/preview.ts) has tests of its
// own; what the browser puts on the screen (the colours of the pictures, the time it takes to
// play) is for tests/page.rs.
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
  cards,
  click,
  drawn,
  enableReorder,
  films,
  focusOn,
  grip,
  holding,
  press,
  tab,
  unfold,
  words,
} from "../testing/page";
import {
  back,
  button,
  current,
  ends,
  fileOf,
  framesPass,
  fromMark,
  onAir,
  onStage,
  play,
  player,
  PLAYER_CLOCK,
  playsTo,
  position,
  moveTo,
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

/** The marks of the list, as the page is every frame: where the player stands, and what lies behind the stage. */
interface Note {
  frame: number;
  time: number;
  total: number;
  state: string | null | undefined;
  card: number;
  ahead: { src: string | null; ready: number; at: number } | null;
}
/** Notes, every frame of the page from now on, where the player stands; `stop` ends it. */
function noting() {
  const notes: Note[] = [];
  let going = true;
  let frame = 0;
  const tick = () => {
    if (!going) {
      return;
    }
    frame += 1;
    const slider = player()?.querySelector<HTMLInputElement>(
      'input[type="range"]',
    );
    if (slider) {
      const behind = back();
      notes.push({
        frame,
        time: slider.valueAsNumber,
        total: Number(slider.max),
        state: state(),
        card: cards().findIndex((card) =>
          card.querySelector('[aria-current="true"]'),
        ),
        ahead: behind
          ? {
              src: behind.getAttribute("src"),
              ready: behind.readyState,
              at: behind.currentTime,
            }
          : null,
      });
    }
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
  return {
    notes,
    stop: () => {
      going = false;
    },
  };
}

/** The runs of one value among `values`, in their order: each value once for as long as it lasts. */
function runs<T>(values: T[]): T[] {
  return values.filter((value, n) => n === 0 || value !== values[n - 1]);
}

it("the videos to be joined carry no mark between them, folded, open and playing", async () => {
  films();
  await holding(desk, "一本目", "二本目", "三本目");
  expect(document.querySelectorAll("ul video")).toHaveLength(3);
  /** The names of the buttons on the page that say something of stopping. */
  const stopping = () =>
    screen
      .queryAllByRole("button", { name: /停止|止める/ })
      .map(
        (one) =>
          one.getAttribute("aria-label") ?? one.textContent?.trim() ?? "",
      );
  // in reorder mode, grips show sequence numbers; no buttons among the row marks until previewing
  await enableReorder();
  for (const n of [0, 1, 2]) {
    expect(grip(n).getAttribute("aria-label")).toBe(
      `${n + 1} 本目。順番を入れ替える`,
    );
    expect(cards()[n].querySelectorAll(".marks button")).toHaveLength(0);
  }
  expect(stopping()).toEqual([]);
  // open
  await unfold(cards()[0]);
  expect(stopping()).toEqual([]);
  // playing: the button of the player that stops it is the one
  await play();
  await waitFor(() => expect(state()).toBe("playing"));
  expect(stopping()).toEqual(["一時停止"]);
  for (const n of [0, 1, 2]) {
    expect(cards()[n].querySelectorAll(".marks button")).toHaveLength(1);
    expect(drawn(fromMark(n))).toBe(true);
  }
});

it("the videos of a label play one after the other as they would be joined", async () => {
  films();
  await holding(desk, ...THREE);
  const total = 3;
  const noted = noting();
  await play();
  // each video plays to its end, as the browser tells it
  for (const text of THREE) {
    await onAir(desk, text);
    for (const at of [0.25, 0.5, 0.75]) {
      await playsTo(at);
    }
    await ends();
  }
  await waitFor(() => expect(state()).toBe("ended"));
  await framesPass();
  noted.stop();
  const notes = noted.notes;
  const playing = notes.filter((note) => note.state === "playing");
  const began = playing[0];
  const ended = notes.find((note) => note.state === "ended")!;

  // the whole is as long as the joined video: the three videos of a second, one after the
  // other
  expect(began.total).toBeCloseTo(total, 2);
  expect(ended.time).toBeCloseTo(total, 2);
  expect(within(player()!).getByText(/^0:03 \/ 0:03$/)).toBeTruthy();
  // the line of the whole is a block for each video, and nothing else
  expect(player()!.querySelectorAll(".parts > *")).toHaveLength(3);
  expect(player()!.querySelectorAll(".parts > .clip")).toHaveLength(3);
  // it goes forward only
  for (const [n, note] of playing.entries()) {
    expect(note.time).toBeGreaterThanOrEqual(playing[Math.max(n - 1, 0)].time);
  }

  // the list marks the video that is on the stage: each in its turn
  expect(runs(playing.map((note) => note.card))).toEqual([0, 1, 2]);
  // while a video plays, the next one lies behind it, read and at its beginning, and takes
  // the stage the moment the video ends: in the frame the page finds it over
  for (const card of [0, 1]) {
    const before = playing.filter((note) => note.card === card);
    const last = before[before.length - 1];
    expect(last.ahead?.src).toBe(fileOf(desk, THREE[card + 1]));
    expect(last.ahead?.ready).toBeGreaterThanOrEqual(2);
    expect(last.ahead?.at).toBe(0);
    const next = playing.find((note) => note.card === card + 1)!;
    expect(next.frame - last.frame).toBeLessThanOrEqual(2);
  }

  // at its end the stage shows the last picture; played again, it begins anew
  expect(document.activeElement).toBe(button("再生"));
  await fireEvent.click(button("再生"));
  await waitFor(() => expect(state()).toBe("playing"));
  await waitFor(() => expect(current(0)).toBe("true"));
});

it("the player is stopped and moved, with the mouse and with the keyboard", async () => {
  films();
  await holding(desk, ...THREE);
  const [first, second] = [1, 1];
  // a video of the list that plays falls silent when the stage begins
  const listedVideo = cards()[0].querySelector("video")!;
  await listedVideo.play();
  await play();
  await waitFor(() => expect(listedVideo.paused).toBe(true));

  // the keyboard goes on from the button of the player
  await focusOn(() => button("一時停止"));
  expect(state()).toBe("playing");
  await playsTo(0.4);
  await click(button("一時停止"));
  await waitFor(() => expect(state()).toBe("paused"));
  // it stands where it was stopped
  const stood = stands();
  await framesPass(4);
  expect(Math.abs(stands() - stood)).toBeLessThan(0.05);

  // moved with the slider: near the end of the first video, where its last pictures show
  await moveTo(first - 0.1);
  await waitFor(() => expect(current(0)).toBe("true"));
  await waitFor(() =>
    expect(onStage()).toEqual({
      file: fileOf(desk, THREE[0]),
      at: first - 0.1,
    }),
  );
  expect(stands()).toBeCloseTo(first - 0.1, 2);
  expect(position().getAttribute("aria-valuetext")).toMatch(/1 本目$/);
  // to where the first video ends: the second begins there
  await moveTo(first);
  await waitFor(() => expect(current(1)).toBe("true"));
  expect(current(0)).toBeNull();
  await waitFor(() =>
    expect(onStage()).toEqual({ file: fileOf(desk, THREE[1]), at: 0 }),
  );
  expect(position().getAttribute("aria-valuetext")).toMatch(/2 本目$/);
  // into the second video
  await moveTo(first + 0.25);
  await waitFor(() => expect(current(1)).toBe("true"));
  await waitFor(() =>
    expect(onStage()).toEqual({ file: fileOf(desk, THREE[1]), at: 0.25 }),
  );
  // it stays stopped where it was put
  expect(state()).toBe("paused");

  // with the keyboard, from anywhere in the player
  button("再生").focus();
  await press("Home");
  await waitFor(() => expect(stands()).toBe(0));
  await waitFor(() =>
    expect(onStage()).toEqual({ file: fileOf(desk, THREE[0]), at: 0 }),
  );
  await press("ArrowRight");
  await waitFor(() => expect(stands()).toBeCloseTo(1, 2));
  await press("ArrowLeft");
  await waitFor(() => expect(stands()).toBe(0));
  await press("ArrowRight", { shiftKey: true });
  await waitFor(() => expect(stands()).toBeCloseTo(first, 2));
  await waitFor(() => expect(current(1)).toBe("true"));
  await press("ArrowRight", { shiftKey: true });
  await waitFor(() => expect(stands()).toBeCloseTo(first + second, 2));
  await waitFor(() => expect(current(2)).toBe("true"));
  await waitFor(() =>
    expect(onStage()).toEqual({ file: fileOf(desk, THREE[2]), at: 0 }),
  );
  await press("ArrowLeft", { shiftKey: true });
  await waitFor(() => expect(stands()).toBeCloseTo(first, 2));
  await press("End");
  await waitFor(() => expect(state()).toBe("ended"));
  await waitFor(() =>
    expect(onStage()).toEqual({ file: fileOf(desk, THREE[2]), at: 1 }),
  );
  expect(stands()).toBeCloseTo(whole(), 6);
  // Space on its button plays it again from the beginning, and stops it
  await press(" ");
  await waitFor(() => expect(state()).toBe("playing"));
  await waitFor(() => expect(current(0)).toBe("true"));
  await press(" ");
  await waitFor(() => expect(state()).toBe("paused"));
  // so does Space on the slider, and a click on the picture
  position().focus();
  await press(" ");
  await waitFor(() => expect(state()).toBe("playing"));
  await fireEvent.click(player()!.querySelector(".stage")!);
  await waitFor(() => expect(state()).toBe("paused"));

  // from a video of the list on: with the mouse, and with the keyboard
  await click(fromMark(2));
  await waitFor(() => expect(current(2)).toBe("true"));
  await waitFor(() => expect(state()).toBe("playing"));
  expect(stands()).toBeGreaterThanOrEqual(first + second);
  fromMark(1).focus();
  await press("Enter");
  await waitFor(() => expect(current(1)).toBe("true"));

  // Escape closes it: the form is back, and the focus is on the tab it was opened from
  position().focus();
  await press("Escape");
  await waitFor(() => expect(player()).toBeNull());
  expect(drawn(words())).toBe(true);
  await focusOn(() => tab("未分類"));
  expect(
    screen.queryAllByRole("button", { name: "この動画から再生する" }),
  ).toHaveLength(0);
});

it("a video that cannot be read is said, and read again", async () => {
  // the file of the second video is not answered, until it is
  let down = true;
  films(
    () => 1,
    (url) =>
      down && url === fileOf(desk, THREE[1])
        ? Promise.reject(new Error("not answered"))
        : Promise.resolve(),
  );
  await holding(desk, ...THREE);
  expect(cards()).toHaveLength(3);
  await play();
  await waitFor(() =>
    expect(within(player()!).getByRole("alert").textContent?.trim()).toBe(
      "動画を読み込めませんでした",
    ),
  );
  expect(state()).toBe("error");
  down = false;
  await fireEvent.click(
    within(player()!).getByRole("button", { name: "もう一度読み込む" }),
  );
  await waitFor(() =>
    expect(within(player()!).queryByRole("alert")).toBeNull(),
  );
  await waitFor(() => expect(state()).toBe("playing"));
});

it("videos whose lengths do not add up evenly are found where they begin", async () => {
  // 73 pictures at 24 a second: the sums of such lengths are not exact
  const seconds = 73 / 24;
  films(() => seconds);
  const texts = ["red の動画", "lime の動画", "blue の動画", "cyan の動画"];
  await holding(desk, ...texts);
  expect(cards()).toHaveLength(4);
  const all = texts.map(() => seconds);
  const begins = all.map((_, n) =>
    all.slice(0, n).reduce((sum, one) => sum + one, 0),
  );

  await play();
  await waitFor(() => expect(state()).toBe("playing"));
  await click(button("一時停止"));
  await press("Home");
  // on to each video in turn: it is that video that shows, at its beginning
  for (const n of [1, 2, 3]) {
    await press("ArrowRight", { shiftKey: true });
    await waitFor(() => expect(current(n)).toBe("true"));
    await waitFor(() => expect(stands()).toBeCloseTo(begins[n], 3));
    expect(position().getAttribute("aria-valuetext")).toMatch(
      new RegExp(`${n + 1} 本目$`),
    );
    await waitFor(() =>
      expect(onStage()).toEqual({ file: fileOf(desk, texts[n]), at: 0 }),
    );
  }
  // from the last video on: that video plays, not the one before it once more
  await click(fromMark(0));
  await waitFor(() => expect(current(0)).toBe("true"));
  await click(fromMark(3));
  await waitFor(() => expect(current(3)).toBe("true"));
  await waitFor(() => expect(state()).toBe("playing"));
  await onAir(desk, texts[3]);
  await playsTo(0.5);
  expect(current(3)).toBe("true");
  expect(stands()).toBeGreaterThan(begins[3]);
  expect(stands()).toBeLessThan(begins[3] + 2);

  // several presses in one breath count each, back and forth
  await click(button("一時停止"));
  await press("Home");
  await waitFor(() => expect(stands()).toBe(0));
  const presses = (key: string, times: number) => {
    for (let n = 0; n < times; n += 1) {
      position().dispatchEvent(
        new KeyboardEvent("keydown", { key, shiftKey: true, bubbles: true }),
      );
    }
  };
  presses("ArrowRight", 3);
  await waitFor(() => expect(stands()).toBeCloseTo(begins[3], 3));
  await waitFor(() => expect(current(3)).toBe("true"));
  presses("ArrowLeft", 2);
  await waitFor(() => expect(stands()).toBeCloseTo(begins[1], 3));
  await waitFor(() => expect(current(1)).toBe("true"));
});
