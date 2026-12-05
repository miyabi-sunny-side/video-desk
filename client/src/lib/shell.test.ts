import { afterEach, describe, expect, it } from "vitest";

import type { Job, Phase } from "./api";
import {
  activeMakingCount,
  loadShelfCollapsed,
  saveShelfCollapsed,
  SHELF_COLLAPSED_KEY,
} from "./shell";

function jobWithPhases(phases: Phase[]): Job {
  const takes = phases.map((phase, idx) => ({
    n: idx + 1,
    seed: 100 + idx,
    phase,
    phase_since_unix: 1000,
    waiting_for: [],
    failure: null,
    video: phase === "done" ? "v.mp4" : null,
    took: { writing: null, waiting: null, swapping: null, generating: null },
    model: null,
    image_model: null,
  }));
  return {
    id: `j-${phases.join("-")}`,
    created_unix: 1000,
    instruction: "test",
    raw: false,
    seconds: 5,
    shape: "wide",
    seed: 100,
    pictures: { first: null, last: null, base: null, refs: [] },
    phase: phases[0],
    phase_since_unix: 1000,
    waiting_for: [],
    failure: null,
    prompt: null,
    wording: "written",
    video: null,
    took: { writing: null, waiting: null, swapping: null, generating: null },
    label: "default",
    model: null,
    kind: "video",
    image_model: null,
    takes,
    chosen: null,
    using: null,
    take: 1,
    last_take: takes.length,
  };
}

describe("shell helpers", () => {
  afterEach(() => {
    window.localStorage.clear();
  });

  it("defaults shelf collapsed to false and persists true/false to localStorage", () => {
    expect(loadShelfCollapsed()).toBe(false);

    saveShelfCollapsed(true);
    expect(window.localStorage.getItem(SHELF_COLLAPSED_KEY)).toBe("1");
    expect(loadShelfCollapsed()).toBe(true);

    saveShelfCollapsed(false);
    expect(window.localStorage.getItem(SHELF_COLLAPSED_KEY)).toBeNull();
    expect(loadShelfCollapsed()).toBe(false);
  });

  it("handles unreadable storage gracefully", () => {
    const broken = {
      getItem() {
        throw new Error("denied");
      },
      setItem() {
        throw new Error("denied");
      },
      removeItem() {
        throw new Error("denied");
      },
    } as unknown as Storage;
    expect(loadShelfCollapsed(broken)).toBe(false);
    expect(() => saveShelfCollapsed(true, broken)).not.toThrow();
    expect(() => saveShelfCollapsed(false, broken)).not.toThrow();
  });

  it("counts active generating or queued jobs across current list and global hold", () => {
    expect(activeMakingCount(null, 0)).toBe(0);
    expect(activeMakingCount([], 0)).toBe(0);
    expect(
      activeMakingCount(
        [
          jobWithPhases(["done"]),
          jobWithPhases(["failed"]),
          jobWithPhases(["cancelled"]),
        ],
        0,
      ),
    ).toBe(0);
    expect(
      activeMakingCount(
        [
          jobWithPhases(["done", "generating"]),
          jobWithPhases(["queued"]),
          jobWithPhases(["done"]),
        ],
        1,
      ),
    ).toBe(2);
    expect(activeMakingCount([jobWithPhases(["done"])], 2)).toBe(2);
  });
});
