// @vitest-environment node
import { describe, expect, it } from "vitest";

import { LONG_PRESS_SLOP, opensMenu, strayed } from "./press";

describe("opensMenu", () => {
  it("is the context menu key, and Shift+F10", () => {
    expect(opensMenu("ContextMenu", false)).toBe(true);
    expect(opensMenu("ContextMenu", true)).toBe(true);
    expect(opensMenu("F10", true)).toBe(true);
  });

  it("is no other key", () => {
    for (const key of ["F10", "Enter", " ", "ArrowDown", "Escape", "m"]) {
      expect(opensMenu(key, false), key).toBe(false);
    }
    expect(opensMenu("Enter", true)).toBe(false);
  });
});

describe("strayed", () => {
  const from = { x: 100, y: 200 };

  it("is a finger that moved further than the slop, whichever way", () => {
    expect(strayed(from, { x: 100 + LONG_PRESS_SLOP + 1, y: 200 })).toBe(true);
    expect(strayed(from, { x: 100, y: 200 - LONG_PRESS_SLOP - 1 })).toBe(true);
    expect(strayed(from, { x: 108, y: 208 })).toBe(true);
  });

  it("is not a finger that rests, or barely moves", () => {
    expect(strayed(from, from)).toBe(false);
    expect(strayed(from, { x: 100 + LONG_PRESS_SLOP, y: 200 })).toBe(false);
    expect(strayed(from, { x: 106, y: 206 })).toBe(false);
  });
});
