// @vitest-environment node
import { describe, expect, it } from "vitest";

import type { Job, Label } from "./api";
import {
  closesStage,
  finished,
  fitted,
  neighbour,
  previewBlock,
  sequence,
  sources,
  spotAt,
  spotText,
  taken,
  timeOf,
  timeline,
  type Timeline,
} from "./preview";

const job = (id: string): Job =>
  ({ id, phase: "done", video: `${id}.mp4` }) as Job;

const label = (videos: number): Label => ({
  id: "study",
  name: "解説",
  r18: false,
  jobs: videos + 1,
  videos,
  depot_mark: null,
  depot_rename: null,
});

/** Three videos of 2, 3 and 1.5 seconds. */
const three = (): Timeline =>
  timeline(["a", "b", "c"], { a: 2, b: 3, c: 1.5 })!;

describe("sequence", () => {
  it("takes the videos in the order they are joined in", () => {
    const jobs = [job("a"), job("b"), job("c")];
    expect(sequence(jobs, ["c", "a", "b"])).toEqual(["c", "a", "b"]);
  });

  it("leaves out a job that is not joined, and a video the list no longer has", () => {
    expect(sequence([job("a"), job("b")], ["b", "gone"])).toEqual(["b"]);
  });
});

describe("sources", () => {
  it("is where the take each job uses is served: another choice is another file", () => {
    const using = (id: string, n: number | null): Job =>
      ({ ...job(id), using: n }) as Job;
    expect(sources([using("a", 2), using("b", null), using("c", 1)])).toEqual({
      a: "/api/jobs/a/takes/2/video",
      c: "/api/jobs/c/takes/1/video",
    });
  });
});

describe("timeline", () => {
  it("puts each video right after the one before it", () => {
    expect(three()).toEqual({
      parts: [
        { id: "a", start: 0, seconds: 2 },
        { id: "b", start: 2, seconds: 3 },
        { id: "c", start: 5, seconds: 1.5 },
      ],
      total: 6.5,
    });
  });

  it("lasts as long as its videos together: three of a second are three seconds", () => {
    expect(timeline(["a", "b", "c"], { a: 1, b: 1, c: 1 })!.total).toBe(3);
  });

  it("is not there until the length of every video is known", () => {
    expect(timeline(["a", "b"], { a: 2 })).toBeNull();
  });

  it("is not there without a video", () => {
    expect(timeline([], {})).toBeNull();
  });
});

describe("spotAt", () => {
  it("finds the video a moment of the whole lies in, and how far into it", () => {
    expect(spotAt(three(), 0)).toEqual({ index: 0, at: 0 });
    expect(spotAt(three(), 1.25)).toEqual({ index: 0, at: 1.25 });
    expect(spotAt(three(), 4)).toEqual({ index: 1, at: 2 });
    expect(spotAt(three(), 6)).toEqual({ index: 2, at: 1 });
  });

  it("goes straight on to the next video where one ends", () => {
    expect(spotAt(three(), 2)).toEqual({ index: 1, at: 0 });
    expect(spotAt(three(), 5)).toEqual({ index: 2, at: 0 });
  });

  it("keeps a moment outside the whole at its ends", () => {
    expect(spotAt(three(), -1)).toEqual({ index: 0, at: 0 });
    expect(spotAt(three(), 6.5)).toEqual({ index: 2, at: 1.5 });
    expect(spotAt(three(), 99)).toEqual({ index: 2, at: 1.5 });
  });
});

describe("spotAt, where the lengths do not add up evenly", () => {
  // 73 pictures at 24 a second, as a browser tells the length; sums of such lengths are
  // not exact, and where a video begins must still be that video's beginning
  const lengths = [
    ...[3.041667, 3.041667, 3.041667, 3.041667],
    ...[5.041667, 8.041667, 3.041667, 3.041667, 5.041667, 8.041667],
  ];

  it("finds every video at the moment it begins", () => {
    const line = timeline(
      lengths.map((_, n) => `v${n}`),
      Object.fromEntries(lengths.map((seconds, n) => [`v${n}`, seconds])),
    )!;
    for (const [index, part] of line.parts.entries()) {
      expect(spotAt(line, part.start)).toEqual({ index, at: 0 });
      expect(spotAt(line, timeOf(line, index, 0))).toEqual({ index, at: 0 });
      expect(neighbour(line, index, 1)).toBe(
        line.parts[index + 1]?.start ?? line.total,
      );
    }
  });

  it("takes a moment just before a video begins as the end of the one before", () => {
    const line = timeline(["a", "b"], { a: 3.041667, b: 3.041667 })!;
    const spot = spotAt(line, 3.0416);
    expect(spot.index).toBe(0);
    expect(spot.at).toBeCloseTo(3.0416, 6);
  });
});

describe("finished", () => {
  it("is so when the last video has played to its end", () => {
    expect(finished(three(), 2, true)).toBe(true);
    expect(finished(three(), 2, false)).toBe(false);
  });

  it("is not so while a video follows", () => {
    expect(finished(three(), 1, true)).toBe(false);
    expect(finished(three(), 0, true)).toBe(false);
  });
});

describe("timeOf", () => {
  it("tells the moment of the whole a video shows so far in", () => {
    expect(timeOf(three(), 0, 0)).toBe(0);
    expect(timeOf(three(), 1, 1)).toBe(3);
    expect(timeOf(three(), 2, 0)).toBe(5);
  });

  it("goes no further than the video lasts", () => {
    expect(timeOf(three(), 1, 9)).toBe(5);
    expect(timeOf(three(), 0, -1)).toBe(0);
  });

  it("is the way back from where a moment was found", () => {
    for (const time of [0, 0.5, 2, 2.5, 4.99, 5, 6, 6.5]) {
      const spot = spotAt(three(), time);
      expect(timeOf(three(), spot.index, spot.at)).toBeCloseTo(time, 9);
    }
  });
});

describe("neighbour", () => {
  it("is where the video after the one on screen begins, or the one before it", () => {
    expect(neighbour(three(), 1, 1)).toBe(5);
    expect(neighbour(three(), 1, -1)).toBe(0);
  });

  it("is the first video's beginning before it, and the end of the whole after the last", () => {
    expect(neighbour(three(), 0, -1)).toBe(0);
    expect(neighbour(three(), 2, 1)).toBe(6.5);
  });
});

describe("spotText", () => {
  it("says where the whole stands and which video shows", () => {
    expect(spotText(three(), 4)).toBe("0:04 / 0:06、2 本目");
  });

  it("names the next video from the moment the one before ends", () => {
    expect(spotText(three(), 2)).toBe("0:02 / 0:06、2 本目");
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
