// @vitest-environment node
import { describe, expect, it } from "vitest";

import type { Info, Job } from "./api";
import { sample } from "../testing/desk";
import {
  cutMenuEntries,
  kfMenuEntries,
  type CutMenuAction,
  type KfMenuAction,
} from "./storyboardMenu";

const INFO: Info = {
  ...sample<Info>("info").body,
  upscale: true,
};

function jobFrom(name: string, overrides: Partial<Job> = {}): Job {
  const body = sample<Job | { jobs: Job[] }>(name).body;
  const base = "jobs" in body ? body.jobs[0] : body;
  return { ...structuredClone(base), ...overrides };
}

function actionsOf<T extends string>(
  entries: (
    { action: T; text: string; disabled?: boolean } | { separator: true }
  )[],
): (T | "---")[] {
  return entries.map((e) => ("separator" in e ? "---" : e.action));
}

describe("kfMenuEntries", () => {
  it("builds a complete director menu for a middle generated KF", () => {
    const kf = jobFrom("jobs.still", { id: "kf2", milestone: true });
    const nextKf = jobFrom("jobs.still", { id: "kf3", milestone: true });
    const entries = kfMenuEntries({
      kf,
      index: 2,
      total: 3,
      nextKf,
      stillsOffered: true,
    });
    expect(actionsOf<KfMenuAction>(entries)).toEqual([
      "gacha",
      "refine-still",
      "bridge",
      "copy-style",
      "save",
      "---",
      "move-up",
      "move-down",
      "unpin",
      "move-label",
      "---",
      "delete",
    ]);
    for (const entry of entries) {
      if (!("separator" in entry)) {
        expect(entry.disabled ?? false, entry.action).toBe(false);
      }
    }
    const bridge = entries.find(
      (e) => !("separator" in e) && e.action === "bridge",
    );
    expect(bridge && !("separator" in bridge) && bridge.text).toBe(
      "KF 2 → KF 3 の本動画カットを撮る",
    );
  });

  it("disables top/bottom move at boundaries, disables style copy on imported KFs, and omits move items for single KF", () => {
    const imported = jobFrom("jobs.still", {
      id: "kf1",
      milestone: true,
      raw: true,
      image_model: null,
    });
    const single = kfMenuEntries({
      kf: imported,
      index: 1,
      total: 1,
      nextKf: null,
      stillsOffered: false,
    });
    expect(actionsOf<KfMenuAction>(single)).toEqual([
      "gacha",
      "copy-style",
      "save",
      "---",
      "unpin",
      "move-label",
      "---",
      "delete",
    ]);
    const copy = single.find(
      (e) => !("separator" in e) && e.action === "copy-style",
    );
    expect(copy && !("separator" in copy) && copy.disabled).toBe(true);

    const firstOfTwo = kfMenuEntries({
      kf: imported,
      index: 1,
      total: 2,
      nextKf: jobFrom("jobs.still", { id: "kf2", milestone: true }),
      stillsOffered: true,
    });
    const up = firstOfTwo.find(
      (e) => !("separator" in e) && e.action === "move-up",
    );
    const down = firstOfTwo.find(
      (e) => !("separator" in e) && e.action === "move-down",
    );
    expect(up && !("separator" in up) && up.disabled).toBe(true);
    expect(down && !("separator" in down) && down.disabled).toBe(false);
  });
});

describe("cutMenuEntries", () => {
  it("offers refine modal on a finished 2step bridging cut, plus play/retake/alt-cut/confirm/archive/delete", () => {
    const base = jobFrom("jobs.done", {
      id: "cut1",
      cut: true,
      between: ["kf1", "kf2"],
      milestone: false,
    });
    base.takes[0].sample_steps = 2;
    const entries = cutMenuEntries({
      cut: base,
      hasBridgePair: true,
      playable: true,
      info: INFO,
    });
    expect(actionsOf<CutMenuAction>(entries)).toEqual([
      "play-from",
      "refine",
      "retake",
      "alt-cut",
      "copy-style",
      "---",
      "toggle-milestone",
      "archive",
      "move-label",
      "---",
      "delete",
    ]);
    const toggle = entries.find(
      (e) => !("separator" in e) && e.action === "toggle-milestone",
    );
    expect(toggle && !("separator" in toggle) && toggle.text).toBe(
      "カット OK にする",
    );
  });

  it("offers direct 2x upscale on a full-step confirmed standalone cut and hides archive", () => {
    const base = jobFrom("jobs.done", {
      id: "cut2",
      cut: true,
      milestone: true,
    });
    base.takes[0].sample_steps = undefined;
    const entries = cutMenuEntries({
      cut: base,
      hasBridgePair: false,
      playable: true,
      info: INFO,
    });
    expect(actionsOf<CutMenuAction>(entries)).toEqual([
      "play-from",
      "upscale",
      "retake",
      "copy-style",
      "---",
      "toggle-milestone",
      "move-label",
      "---",
      "delete",
    ]);
    const toggle = entries.find(
      (e) => !("separator" in e) && e.action === "toggle-milestone",
    );
    expect(toggle && !("separator" in toggle) && toggle.text).toBe(
      "カット OK を解除",
    );
  });

  it("disables カット OK and omits play/refine/upscale while a cut is still queued", () => {
    const queued = jobFrom("jobs.done", {
      id: "cut3",
      cut: true,
      between: ["kf1", "kf2"],
      milestone: false,
      phase: "queued",
      using: null,
    });
    queued.takes[0].phase = "queued";
    queued.takes[0].video = null;
    const entries = cutMenuEntries({
      cut: queued,
      hasBridgePair: true,
      playable: false,
      info: INFO,
    });
    expect(actionsOf<CutMenuAction>(entries)).toEqual([
      "retake",
      "alt-cut",
      "copy-style",
      "---",
      "toggle-milestone",
      "archive",
      "move-label",
      "---",
      "delete",
    ]);
    const toggle = entries.find(
      (e) => !("separator" in e) && e.action === "toggle-milestone",
    );
    expect(toggle && !("separator" in toggle) && toggle.disabled).toBe(true);
  });
});
