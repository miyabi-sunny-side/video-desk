import { describe, expect, it } from "vitest";

import type { Job, Take } from "./api";
import {
  frameForSeconds,
  rippleStillCandidates,
  validateRippleAnchors,
} from "./ripple";

function stillJob(
  id: string,
  instruction: string,
  created_unix: number,
  patch: Partial<Job> = {},
): Job {
  const take: Take = {
    n: 1,
    seed: 1,
    phase: "done",
    phase_since_unix: created_unix,
    waiting_for: [],
    failure: null,
    video: "still.png",
    took: { writing: null, waiting: 0, swapping: null, generating: 10 },
    model: null,
    image_model: null,
  };
  return {
    id,
    created_unix,
    instruction,
    raw: false,
    seconds: 0,
    shape: "wide",
    seed: 1,
    pictures: { first: null, last: null, base: null, refs: [] },
    phase: "done",
    phase_since_unix: created_unix,
    waiting_for: [],
    failure: null,
    prompt: "p",
    wording: "given",
    video: "still.png",
    took: take.took,
    label: "default",
    model: null,
    kind: "still",
    image_model: null,
    takes: [take],
    chosen: null,
    using: 1,
    take: 1,
    last_take: 1,
    ...patch,
  };
}

describe("rippleStillCandidates", () => {
  it("prioritizes finished stills derived from the source video, then newer finished stills", () => {
    const oldDerived = stillJob("s1", "抽出コマ 1", 100, {
      source: { job_id: "v1", take: 1, time_secs: 2.14 },
    });
    const newEdited = stillJob("s2", "赤ジャケット版", 300);
    const newerDerived = stillJob("s3", "抽出コマ 2", 200, {
      source: { job_id: "v1", take: 1, time_secs: 4.0 },
    });
    const unfinished = stillJob("s4", "生成中", 400, {
      phase: "generating",
      using: null,
      video: null,
    });
    const video = { ...stillJob("v1", "元動画", 50), kind: "video" as const };

    const list = rippleStillCandidates(
      [oldDerived, newEdited, newerDerived, unfinished, video],
      "v1",
    );
    expect(list.map((c) => c.job.id)).toEqual(["s3", "s1", "s2"]);
    expect(list[0].fromSource).toBe(true);
    expect(list[0].suggestedTimeSecs).toBe(4.0);
    expect(list[1].suggestedTimeSecs).toBe(2.1);
    expect(list[2].fromSource).toBe(false);
    expect(list[2].suggestedTimeSecs).toBeNull();
    expect(list[2].thumbUrl).toBe("/api/jobs/s2/takes/1/still");
  });
});

describe("frameForSeconds & validateRippleAnchors", () => {
  it("converts timestamps to clamped 24fps frame indices", () => {
    expect(frameForSeconds(2.08, 24, 4.5)).toBe(50);
    expect(frameForSeconds(-1, 24, 4.5)).toBe(0);
    expect(frameForSeconds(9.0, 24, 4.5)).toBe(108);
  });

  it("validates anchor count and 5.8s span constraint", () => {
    expect(
      validateRippleAnchors([{ timeSecs: 1.0, ready: false }], 24),
    ).toContain("1 枚以上");
    expect(
      validateRippleAnchors([{ timeSecs: 2.1, ready: true }], 24),
    ).toBeNull();
    expect(
      validateRippleAnchors(
        [
          { timeSecs: 1.0, ready: true },
          { timeSecs: 5.5, ready: true },
        ],
        24,
      ),
    ).toBeNull();
    expect(
      validateRippleAnchors(
        [
          { timeSecs: 1.0, ready: true },
          { timeSecs: 8.5, ready: true },
        ],
        24,
      ),
    ).toContain("5.8 秒以内");
  });
});
