import { describe, expect, it } from "vitest";

import {
  edgeScroll,
  gapAt,
  gripName,
  landing,
  moved,
  movedText,
  pauseHint,
  pauseName,
  rowShift,
  stepped,
} from "./order";

describe("moved", () => {
  it("puts one item at another place and keeps the others in their order", () => {
    expect(moved(["a", "b", "c", "d"], 0, 2)).toEqual(["b", "c", "a", "d"]);
    expect(moved(["a", "b", "c", "d"], 3, 0)).toEqual(["d", "a", "b", "c"]);
    expect(moved(["a", "b", "c", "d"], 1, 1)).toEqual(["a", "b", "c", "d"]);
  });

  it("leaves the list it was given as it was", () => {
    const list = ["a", "b", "c"];
    moved(list, 0, 2);
    expect(list).toEqual(["a", "b", "c"]);
  });

  it("changes nothing for a place that is not in the list", () => {
    expect(moved(["a", "b"], 2, 0)).toEqual(["a", "b"]);
    expect(moved(["a", "b"], 0, 5)).toEqual(["a", "b"]);
    expect(moved(["a", "b"], -1, 0)).toEqual(["a", "b"]);
  });
});

describe("gapAt", () => {
  // three rows of 60px with 12px between them
  const boxes = [
    { top: 100, bottom: 160 },
    { top: 172, bottom: 232 },
    { top: 244, bottom: 304 },
  ];

  it("is the gap before the first row whose middle the pointer is above", () => {
    expect(gapAt(boxes, 0)).toBe(0);
    expect(gapAt(boxes, 129)).toBe(0);
    expect(gapAt(boxes, 131)).toBe(1);
    expect(gapAt(boxes, 201)).toBe(1);
    expect(gapAt(boxes, 203)).toBe(2);
    expect(gapAt(boxes, 273)).toBe(2);
  });

  it("is the gap after the last row below its middle", () => {
    expect(gapAt(boxes, 275)).toBe(3);
    expect(gapAt(boxes, 9999)).toBe(3);
    expect(gapAt([], 50)).toBe(0);
  });
});

describe("landing", () => {
  it("is where the row ends up once it is taken out and put into the gap", () => {
    expect(landing(2, 0)).toBe(0);
    expect(landing(2, 1)).toBe(1);
    expect(landing(0, 2)).toBe(1);
    expect(landing(0, 4)).toBe(3);
    expect(landing(1, 3)).toBe(2);
  });

  it("is nowhere for the gaps on either side of the row itself", () => {
    expect(landing(2, 2)).toBeNull();
    expect(landing(2, 3)).toBeNull();
    expect(landing(0, 0)).toBeNull();
    expect(landing(0, 1)).toBeNull();
  });
});

describe("stepped", () => {
  it("is one place up or down", () => {
    expect(stepped(1, -1, 3)).toBe(0);
    expect(stepped(1, 1, 3)).toBe(2);
  });

  it("is nowhere beyond the ends", () => {
    expect(stepped(0, -1, 3)).toBeNull();
    expect(stepped(2, 1, 3)).toBeNull();
    expect(stepped(0, 1, 1)).toBeNull();
  });
});

describe("edgeScroll", () => {
  // a window whose list is in sight from 48 (below the header) to 800, and rows that
  // reach far beyond it on both sides
  const view = { top: 48, bottom: 800 };
  const long = { top: -3000, bottom: 4000 };

  it("does not scroll while the pointer is away from the edges", () => {
    expect(edgeScroll(400, view, long)).toBe(0);
    expect(edgeScroll(48 + 72, view, long)).toBe(0);
    expect(edgeScroll(800 - 72, view, long)).toBe(0);
  });

  it("scrolls up near the top and down near the bottom, faster the nearer", () => {
    const slow = edgeScroll(48 + 60, view, long);
    const fast = edgeScroll(48 + 10, view, long);
    expect(slow).toBeLessThan(0);
    expect(fast).toBeLessThan(slow);
    expect(edgeScroll(800 - 60, view, long)).toBe(-slow);
    expect(edgeScroll(800 - 10, view, long)).toBe(-fast);
  });

  it("is no faster beyond the edge than at it", () => {
    expect(edgeScroll(-500, view, long)).toBe(edgeScroll(48, view, long));
    expect(edgeScroll(5000, view, long)).toBe(edgeScroll(800, view, long));
    expect(Math.abs(edgeScroll(800, view, long))).toBeLessThanOrEqual(24);
  });

  it("stops where the rows end: they are not scrolled out of sight", () => {
    // the first row is in sight, with room for the line before it: nothing to scroll up to
    expect(edgeScroll(48, view, { top: 48 + 16, bottom: 4000 })).toBe(0);
    expect(edgeScroll(48, view, { top: 300, bottom: 4000 })).toBe(0);
    // it is 5px short of that: 5px and no more
    expect(edgeScroll(48, view, { top: 48 + 16 - 5, bottom: 4000 })).toBe(-5);
    // and the same at the other end
    expect(edgeScroll(800, view, { top: -3000, bottom: 800 - 16 })).toBe(0);
    expect(edgeScroll(800, view, { top: -3000, bottom: 500 })).toBe(0);
    expect(edgeScroll(800, view, { top: -3000, bottom: 800 - 16 + 5 })).toBe(5);
  });
});

describe("rowShift", () => {
  // the short rows are pushed down inside the list, which keeps the height it had
  it("brings the middle of the held row under the pointer", () => {
    expect(rowShift(500, 132, 2000)).toBe(368);
  });

  it("never pushes the rows up, nor beyond the height the list had", () => {
    expect(rowShift(100, 132, 2000)).toBe(0);
    expect(rowShift(500, 132, 350)).toBe(350);
    expect(rowShift(500, 132, 0)).toBe(0);
    expect(rowShift(500, 132, -40)).toBe(0);
  });
});

describe("what the grip and a move say", () => {
  it("names the grip, with the video's number when it is one of the joined", () => {
    expect(gripName(null)).toBe("順番を入れ替える");
    expect(gripName(3)).toBe("3 本目。順番を入れ替える");
  });

  it("says where a row went", () => {
    expect(movedText(0, 5)).toBe("1 番目へ移しました（全 5 件）");
    expect(movedText(4, 5)).toBe("5 番目へ移しました（全 5 件）");
  });
});

describe("the mark of a pause", () => {
  it("is named by what it switches, with the length of the pause", () => {
    expect(pauseName(1)).toBe("この動画の後で 1 秒止める");
    expect(pauseName(1.5)).toBe("この動画の後で 1.5 秒止める");
  });

  it("says what the joined video does as the mark stands", () => {
    expect(pauseHint(true, 1)).toBe(
      "つないだ動画は、この動画の後で 1 秒止まります",
    );
    expect(pauseHint(false, 1)).toBe(
      "つないだ動画は、この動画の後で止まりません",
    );
  });
});
