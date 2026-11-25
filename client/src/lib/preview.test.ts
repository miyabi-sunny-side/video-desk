import { describe, expect, it } from "vitest";

import type { Job, Label } from "./api";
import {
  closesStage,
  finished,
  fitted,
  lastPicture,
  neighbour,
  previewBlock,
  sequence,
  spotAt,
  spotText,
  taken,
  timeOf,
  timeline,
  type Timeline,
} from "./preview";

const job = (id: string, pause: boolean): Job =>
  ({ id, pause, phase: "done", video: `${id}.mp4` }) as Job;

const label = (videos: number): Label => ({
  id: "study",
  name: "解説",
  r18: false,
  jobs: videos + 1,
  videos,
});

/** Three videos of 2, 3 and 1.5 seconds: the joined video pauses after the first and the last. */
const three = (): Timeline =>
  timeline(
    [
      { id: "a", pause: true },
      { id: "b", pause: false },
      { id: "c", pause: true },
    ],
    { a: 2, b: 3, c: 1.5 },
    1,
  )!;

describe("sequence", () => {
  it("takes the videos in the order they are joined in, each with its pause", () => {
    const jobs = [job("a", true), job("b", false), job("c", true)];
    expect(sequence(jobs, ["c", "a", "b"])).toEqual([
      { id: "c", pause: true },
      { id: "a", pause: true },
      { id: "b", pause: false },
    ]);
  });

  it("leaves out a job that is not joined, and a video the list no longer has", () => {
    const jobs = [job("a", true), job("b", false)];
    expect(sequence(jobs, ["b", "gone"])).toEqual([{ id: "b", pause: false }]);
  });
});

describe("timeline", () => {
  it("puts the videos one after the other, with a pause after those that ask for one", () => {
    expect(three()).toEqual({
      parts: [
        { id: "a", start: 0, seconds: 2, still: 1 },
        { id: "b", start: 3, seconds: 3, still: 0 },
        { id: "c", start: 6, seconds: 1.5, still: 1 },
      ],
      total: 8.5,
    });
  });

  it("pauses as long as the server says a pause is", () => {
    const line = timeline([{ id: "a", pause: true }], { a: 2 }, 0.5)!;
    expect(line.total).toBe(2.5);
  });

  it("is not there until the length of every video is known", () => {
    const clips = [
      { id: "a", pause: true },
      { id: "b", pause: true },
    ];
    expect(timeline(clips, { a: 2 }, 1)).toBeNull();
  });

  it("is not there without a video", () => {
    expect(timeline([], {}, 1)).toBeNull();
  });
});

describe("spotAt", () => {
  it("finds the video a moment of the whole lies in, and how far into it", () => {
    expect(spotAt(three(), 0)).toEqual({ index: 0, at: 0, still: false });
    expect(spotAt(three(), 1.25)).toEqual({ index: 0, at: 1.25, still: false });
    expect(spotAt(three(), 4)).toEqual({ index: 1, at: 1, still: false });
    expect(spotAt(three(), 7)).toEqual({ index: 2, at: 1, still: false });
  });

  it("stands on the end of a video for as long as its pause lasts", () => {
    expect(spotAt(three(), 2)).toEqual({ index: 0, at: 2, still: true });
    expect(spotAt(three(), 2.9)).toEqual({ index: 0, at: 2, still: true });
    expect(spotAt(three(), 8)).toEqual({ index: 2, at: 1.5, still: true });
  });

  it("goes straight on to the next video where there is no pause", () => {
    expect(spotAt(three(), 3)).toEqual({ index: 1, at: 0, still: false });
    expect(spotAt(three(), 6)).toEqual({ index: 2, at: 0, still: false });
  });

  it("keeps a moment outside the whole at its ends", () => {
    expect(spotAt(three(), -1)).toEqual({ index: 0, at: 0, still: false });
    expect(spotAt(three(), 8.5)).toEqual({ index: 2, at: 1.5, still: true });
    expect(spotAt(three(), 99)).toEqual({ index: 2, at: 1.5, still: true });
  });

  it("ends on the last picture of a last video that is not paused after", () => {
    const line = timeline([{ id: "a", pause: false }], { a: 2 }, 1)!;
    expect(spotAt(line, 2)).toEqual({ index: 0, at: 2, still: false });
  });
});

describe("spotAt, where the lengths do not add up evenly", () => {
  // 73 pictures at 24 a second, as a browser tells the length; sums of such lengths are
  // not exact, and where a video begins must still be that video's beginning
  const lengths = [
    ...[3.041667, 3.041667, 3.041667, 3.041667],
    ...[5.041667, 8.041667, 3.041667, 3.041667, 5.041667, 8.041667],
  ];

  for (const pauses of [false, true]) {
    it(`finds every video at the moment it begins (${pauses ? "with" : "without"} pauses)`, () => {
      const clips = lengths.map((_, n) => ({ id: `v${n}`, pause: pauses }));
      const line = timeline(
        clips,
        Object.fromEntries(lengths.map((seconds, n) => [`v${n}`, seconds])),
        1,
      )!;
      for (const [index, part] of line.parts.entries()) {
        expect(spotAt(line, part.start)).toEqual({
          index,
          at: 0,
          still: false,
        });
        expect(spotAt(line, timeOf(line, index, 0))).toEqual({
          index,
          at: 0,
          still: false,
        });
        expect(neighbour(line, index, 1)).toBe(
          line.parts[index + 1]?.start ?? line.total,
        );
      }
    });
  }

  it("takes a moment just before a video begins as the end of the one before", () => {
    const line = timeline(
      [
        { id: "a", pause: false },
        { id: "b", pause: false },
      ],
      { a: 3.041667, b: 3.041667 },
      1,
    )!;
    const spot = spotAt(line, 3.0416);
    expect(spot.index).toBe(0);
    expect(spot.at).toBeCloseTo(3.0416, 6);
  });
});

describe("finished", () => {
  it("is so when the last video has played to its end and is not paused after", () => {
    const line = timeline([{ id: "a", pause: false }], { a: 2 }, 1)!;
    expect(finished(line, 0, true, false, 0)).toBe(true);
    expect(finished(line, 0, false, false, 0)).toBe(false);
  });

  it("is so only once the pause after the last video is over", () => {
    expect(finished(three(), 2, true, false, 0)).toBe(false);
    expect(finished(three(), 2, true, true, 0.4)).toBe(false);
    expect(finished(three(), 2, true, true, 1)).toBe(true);
  });

  it("is so on a last picture that stood for a pause which is switched off since", () => {
    const line = timeline([{ id: "a", pause: false }], { a: 2 }, 1)!;
    expect(finished(line, 0, true, true, 0)).toBe(true);
  });

  it("is not so while a video follows", () => {
    expect(finished(three(), 1, true, false, 0)).toBe(false);
    expect(finished(three(), 0, true, true, 1)).toBe(false);
  });
});

describe("timeOf", () => {
  it("tells the moment of the whole a video shows so far in, its pause counted on", () => {
    expect(timeOf(three(), 0, 0)).toBe(0);
    expect(timeOf(three(), 1, 1)).toBe(4);
    expect(timeOf(three(), 0, 2.5)).toBe(2.5);
    expect(timeOf(three(), 2, 0)).toBe(6);
  });

  it("goes no further than the video and its pause last", () => {
    expect(timeOf(three(), 1, 9)).toBe(6);
    expect(timeOf(three(), 0, 9)).toBe(3);
    expect(timeOf(three(), 0, -1)).toBe(0);
  });

  it("is the way back from where a moment was found", () => {
    for (const time of [0, 0.5, 2, 2.5, 3, 5.99, 6, 7.5, 8.25]) {
      const spot = spotAt(three(), time);
      const part = three().parts[spot.index];
      const into = spot.still ? time - part.start : spot.at;
      expect(timeOf(three(), spot.index, into)).toBeCloseTo(time, 9);
    }
  });
});

describe("neighbour", () => {
  it("is where the video after the one on screen begins, or the one before it", () => {
    expect(neighbour(three(), 1, 1)).toBe(6);
    expect(neighbour(three(), 1, -1)).toBe(0);
  });

  it("is the first video's beginning before it, and the end of the whole after the last", () => {
    expect(neighbour(three(), 0, -1)).toBe(0);
    expect(neighbour(three(), 2, 1)).toBe(8.5);
  });
});

describe("lastPicture", () => {
  it("is a moment inside the last picture of a video", () => {
    // 24 pictures in a second: the last one shows from 23/24 on
    const at = lastPicture(1, 24);
    expect(at).toBeGreaterThan(23 / 24);
    expect(at).toBeLessThan(1);
  });

  it("is never before the video begins", () => {
    expect(lastPicture(0.01, 24)).toBe(0);
  });
});

describe("spotText", () => {
  it("says where the whole stands and which video shows", () => {
    expect(spotText(three(), 4)).toBe("0:04 / 0:08、2 本目");
  });

  it("says that the video stands still in a pause", () => {
    expect(spotText(three(), 2.5)).toBe("0:02 / 0:08、1 本目の後で静止");
  });
});

describe("previewBlock", () => {
  it("lets a label with finished videos be played", () => {
    expect(previewBlock(label(2))).toBeNull();
  });

  it("says why a label without a finished video cannot be", () => {
    expect(previewBlock(label(0))).toBe("出来た動画がありません");
  });
});

describe("taken", () => {
  const list = { left: 12, right: 388 };

  it("is the height of a stage that stays in sight above the list", () => {
    expect(taken({ left: 12, right: 388, height: 300 }, list, true)).toBe(300);
  });

  it("is nothing where the stage lies beside the list", () => {
    const beside = { left: 456, right: 1228, height: 500 };
    expect(taken(beside, { left: 12, right: 432 }, true)).toBe(0);
  });

  it("is nothing where the stage scrolls away with the page", () => {
    expect(taken({ left: 12, right: 388, height: 300 }, list, false)).toBe(0);
  });
});

describe("fitted", () => {
  const frame = { width: 864, height: 480 };

  it("fills the frame with a picture of its own shape", () => {
    expect(fitted(frame, { width: 864, height: 480 })).toEqual({
      x: 0,
      y: 0,
      width: 864,
      height: 480,
    });
    expect(fitted(frame, { width: 432, height: 240 })).toEqual({
      x: 0,
      y: 0,
      width: 864,
      height: 480,
    });
  });

  it("puts a higher picture in the middle, as high as the frame", () => {
    const place = fitted(frame, { width: 480, height: 864 });
    expect(place.height).toBe(480);
    expect(place.width).toBeCloseTo(266.67, 2);
    expect(place.x).toBeCloseTo((864 - 266.67) / 2, 2);
    expect(place.y).toBe(0);
  });

  it("puts a wider picture in the middle, as wide as the frame", () => {
    const place = fitted({ width: 480, height: 864 }, frame);
    expect(place.width).toBe(480);
    expect(place.height).toBeCloseTo(266.67, 2);
    expect(place.x).toBe(0);
    expect(place.y).toBeCloseTo((864 - 266.67) / 2, 2);
  });
});

describe("closesStage", () => {
  const escape = {
    key: "Escape",
    altKey: false,
    ctrlKey: false,
    metaKey: false,
    isComposing: false,
    defaultPrevented: false,
  };

  it("closes the stage on Escape, wherever the focus is", () => {
    expect(closesStage(escape, false)).toBe(true);
  });

  it("leaves it open on another key", () => {
    expect(closesStage({ ...escape, key: " " }, false)).toBe(false);
    expect(closesStage({ ...escape, key: "Enter" }, false)).toBe(false);
  });

  it("leaves it open while a window or a menu is over the page: that one closes first", () => {
    expect(closesStage(escape, true)).toBe(false);
  });

  it("leaves it open when what has the focus took the key already", () => {
    expect(closesStage({ ...escape, defaultPrevented: true }, false)).toBe(
      false,
    );
  });

  it("leaves it open when the key gives up a conversion of the input method", () => {
    expect(closesStage({ ...escape, isComposing: true }, false)).toBe(false);
  });

  it("leaves it open with Alt, Ctrl or Meta held", () => {
    expect(closesStage({ ...escape, altKey: true }, false)).toBe(false);
    expect(closesStage({ ...escape, ctrlKey: true }, false)).toBe(false);
    expect(closesStage({ ...escape, metaKey: true }, false)).toBe(false);
  });
});
