// @vitest-environment node
import { describe, expect, it } from "vitest";

import type { Info, Job, Take } from "./api";
import { sample } from "../testing/desk";
import {
  adjacentJobId,
  allModelsSelected,
  canRefine,
  canUpscale,
  filterJobs,
  isMilestone,
  needsReview,
  nextReviewId,
  normalizeModels,
  qualityParams,
  qualityPresetFrom,
  submitLabel,
  takeBadges,
  toggleAllModels,
  toggleModel,
  viewCounts,
} from "./workbench";

const INFO = sample<Info>("info").body;

function jobFrom(name: string, overrides: Partial<Job> = {}): Job {
  const body = sample<Job | { jobs: Job[] }>(name).body;
  const base = "jobs" in body ? body.jobs[0] : body;
  return { ...structuredClone(base), ...overrides };
}

describe("quality presets", () => {
  it("maps presets to server step/megapixel overrides without sending defaults", () => {
    expect(qualityParams("full", INFO)).toEqual({});
    expect(qualityParams("draft4", INFO)).toEqual({ steps: 4 });
    expect(qualityParams("draft2", INFO)).toEqual({ steps: 2 });
    expect(qualityParams("fast02", INFO)).toEqual({
      steps: 4,
      megapixels: 0.2,
    });
    expect(qualityParams("fast01", INFO)).toEqual({
      steps: 4,
      megapixels: 0.1,
    });
    // omits megapixels if the desk already defaults to 0.2MP
    expect(qualityParams("fast02", { video_megapixels: 0.2 })).toEqual({
      steps: 4,
    });
  });

  it("infers the preset back from a take's recorded overrides", () => {
    expect(qualityPresetFrom({})).toBe("full");
    expect(qualityPresetFrom({ sample_steps: 2 })).toBe("draft2");
    expect(qualityPresetFrom({ sample_steps: 4 })).toBe("draft4");
    expect(qualityPresetFrom({ sample_steps: 4, megapixels: 0.2 })).toBe(
      "fast02",
    );
    expect(qualityPresetFrom({ sample_steps: 4, megapixels: 0.1 })).toBe(
      "fast01",
    );
  });
});

describe("triage inbox and milestone shelf", () => {
  it("flags finished unadopted non-milestone jobs as waiting for review", () => {
    const doneUnadopted = jobFrom("jobs.done", {
      id: "j1",
      chosen: null,
      milestone: false,
    });
    const adopted = jobFrom("jobs.done", {
      id: "j2",
      chosen: 1,
      milestone: false,
    });
    const milestone = jobFrom("jobs.done", {
      id: "j3",
      chosen: null,
      milestone: true,
    });
    const queued = jobFrom("jobs.queued", { id: "j4" });

    expect(needsReview(doneUnadopted)).toBe(true);
    expect(needsReview(adopted)).toBe(false);
    expect(needsReview(milestone)).toBe(false);
    expect(needsReview(queued)).toBe(false);
    expect(isMilestone(milestone)).toBe(true);
    expect(isMilestone(doneUnadopted)).toBe(false);

    const all = [doneUnadopted, adopted, milestone, queued];
    expect(viewCounts(all)).toEqual({ all: 4, inbox: 1, milestones: 1 });
    expect(filterJobs(all, "all").map((j) => j.id)).toEqual([
      "j1",
      "j2",
      "j3",
      "j4",
    ]);
    expect(filterJobs(all, "inbox").map((j) => j.id)).toEqual(["j1"]);
    expect(filterJobs(all, "milestones").map((j) => j.id)).toEqual(["j3"]);
  });

  it("re-enters inbox when a newer take finishes after an earlier chosen take", () => {
    const base = jobFrom("jobs.done-again", {
      id: "j1",
      chosen: 1,
      milestone: false,
    });
    expect(needsReview(base)).toBe(true);
    expect(needsReview({ ...base, chosen: 2 })).toBe(false);
    expect(needsReview({ ...base, milestone: true })).toBe(false);
  });

  it("navigates adjacent jobs and next unreviewed jobs", () => {
    const j1 = jobFrom("jobs.done", { id: "j1", chosen: null });
    const j2 = jobFrom("jobs.done", { id: "j2", chosen: 1 });
    const j3 = jobFrom("jobs.done", { id: "j3", chosen: null });
    const list = [j1, j2, j3];

    expect(adjacentJobId(list, "j1", -1)).toBeNull();
    expect(adjacentJobId(list, "j1", 1)).toBe("j2");
    expect(adjacentJobId(list, "j3", 1)).toBeNull();

    expect(nextReviewId(list, "j1")).toBe("j3");
    expect(nextReviewId(list, "j3")).toBe("j1");
    expect(nextReviewId([j2], "j2")).toBeNull();
  });
});

describe("refine and upscale eligibility + badges", () => {
  it("allows refine only on finished low-step non-upscaled video takes", () => {
    const video = jobFrom("jobs.done");
    const draftTake: Take = { ...video.takes[0], sample_steps: 2 };
    const fullTake: Take = { ...video.takes[0] };
    const upscaledTake: Take = {
      ...video.takes[0],
      sample_steps: 2,
      upscaled_from: 1,
    };
    const still = jobFrom("jobs.still");

    expect(canRefine(video, draftTake)).toBe(true);
    expect(canRefine(video, fullTake)).toBe(false);
    expect(canRefine(video, upscaledTake)).toBe(false);
    expect(canRefine(still, { ...still.takes[0], sample_steps: 2 })).toBe(
      false,
    );
  });

  it("allows upscale only on finished non-upscaled video takes when info.upscale is true", () => {
    const video = jobFrom("jobs.done");
    const still = jobFrom("jobs.still");
    const take = video.takes[0];

    expect(canUpscale(video, take, { ...INFO, upscale: true })).toBe(true);
    expect(canUpscale(video, take, { ...INFO, upscale: false })).toBe(false);
    expect(
      canUpscale(
        video,
        { ...take, upscaled_from: 1 },
        { ...INFO, upscale: true },
      ),
    ).toBe(false);
    expect(canUpscale(still, still.takes[0], { ...INFO, upscale: true })).toBe(
      false,
    );
  });

  it("formats compact badges for draft and upscaled takes", () => {
    const base = jobFrom("jobs.done").takes[0];
    expect(takeBadges(base)).toEqual([]);
    expect(takeBadges({ ...base, sample_steps: 2 })).toEqual(["2step"]);
    expect(takeBadges({ ...base, sample_steps: 4, megapixels: 0.2 })).toEqual([
      "4step",
      "0.2MP",
    ]);
    expect(takeBadges({ ...base, upscaled_from: 2 })).toEqual(["2倍"]);
  });
});

describe("multi-model checkbox selection", () => {
  const OFFERED = ["本体 A", "本体 B", "本体 C"];

  it("preserves offered order and never allows zero selected models", () => {
    expect(normalizeModels([], OFFERED, "本体 B")).toEqual(["本体 B"]);
    expect(toggleModel(["本体 A"], "本体 A", OFFERED)).toEqual(["本体 A"]);
    expect(toggleModel(["本体 B"], "本体 A", OFFERED)).toEqual([
      "本体 A",
      "本体 B",
    ]);
    expect(toggleModel(["本体 A", "本体 B"], "本体 A", OFFERED)).toEqual([
      "本体 B",
    ]);
  });

  it("toggles all models on and collapses back to the default model", () => {
    expect(allModelsSelected(["本体 A"], OFFERED)).toBe(false);
    const all = toggleAllModels(["本体 A"], OFFERED, "本体 A");
    expect(all).toEqual(OFFERED);
    expect(allModelsSelected(all, OFFERED)).toBe(true);
    expect(toggleAllModels(all, OFFERED, "本体 A")).toEqual(["本体 A"]);
  });

  it("formats submit button label for single vs multi-model orders", () => {
    expect(submitLabel(1)).toBe("作る");
    expect(submitLabel(3)).toBe("3 モデルで作る");
  });
});
