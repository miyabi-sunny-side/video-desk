// @vitest-environment node
import { describe, expect, it } from "vitest";

import type { Info, Job, Take } from "./api";
import { sample } from "../testing/desk";
import {
  REF_IMAGE_SIZE_OPTIONS,
  STEPS_OPTIONS,
  adjacentJobId,
  allModelsSelected,
  buildStoryboard,
  canCopyStyleFrom,
  canFinish1mp,
  canRefine,
  canRemoveBackground,
  canSettle,
  canUpscale,
  createModeFromJob,
  defaultQualityFor,
  derivedJobsOf,
  filterJobs,
  isArchived,
  isCutVideo,
  isMilestone,
  isRoughVideo,
  jobRoleLabel,
  linkedCutsOf,
  needsReview,
  normalizeModels,
  qualityLabel,
  qualityParams,
  qualityPresetFrom,
  reorderKeyframeIds,
  rerollQualityLabel,
  rowActivity,
  submitLabel,
  takeBadges,
  takeQualityOpts,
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

describe("quality presets and director modes", () => {
  it("offers match/max ref_image_size x 2/4/full steps and picks 2step default for both ラフ動画 and 本動画カット", () => {
    expect(REF_IMAGE_SIZE_OPTIONS.map((r) => r.value)).toEqual([
      "match",
      "max",
    ]);
    expect(STEPS_OPTIONS.map((s) => s.value)).toEqual([2, 4, "full"]);
    expect(defaultQualityFor("gacha")).toBe(2);
    expect(defaultQualityFor("cut")).toBe(2);
    expect(defaultQualityFor("keyframe")).toBe("full");
    expect(qualityLabel(2)).toBe("2step");
    expect(qualityLabel(4)).toBe("4step");
    expect(qualityLabel("full")).toBe("標準");
    expect(qualityLabel(2, "match")).toBe("2step");
    expect(qualityLabel(2, "max")).toBe("2step・設定画 max");
    expect(qualityLabel("full", "max")).toBe("標準・設定画 max");
  });

  it("maps step x ref_image_size combinations to server overrides without sending defaults", () => {
    expect(qualityParams("full")).toEqual({});
    expect(qualityParams("full", "match")).toEqual({});
    expect(qualityParams(4)).toEqual({ steps: 4 });
    expect(qualityParams(2)).toEqual({ steps: 2 });
    expect(qualityParams(2, "max")).toEqual({
      steps: 2,
      ref_image_size: "max",
    });
    expect(qualityParams(4, "max")).toEqual({
      steps: 4,
      ref_image_size: "max",
    });
    expect(qualityParams("full", "max")).toEqual({ ref_image_size: "max" });
  });

  it("infers preset and creation mode back from existing jobs and formats reroll quality labels", () => {
    expect(qualityPresetFrom({})).toBe("full");
    expect(qualityPresetFrom({ sample_steps: 2 })).toBe(2);
    expect(qualityPresetFrom({ sample_steps: 4 })).toBe(4);
    expect(rerollQualityLabel({})).toBeNull();
    expect(rerollQualityLabel({ steps: 2 })).toBe("2step");
    expect(rerollQualityLabel({ steps: 2, ref_image_size: "max" })).toBe(
      "2step・設定画 max",
    );
    expect(rerollQualityLabel({ ref_image_size: "max" })).toBe("設定画 max");
    expect(rerollQualityLabel({ steps: 2, megapixels: 0.2 })).toBe(
      "0.2MP・2step",
    );

    const gacha = jobFrom("jobs.done");
    const cut = jobFrom("jobs.done", { between: ["kf1", "kf2"] });
    const still = jobFrom("jobs.still");
    expect(createModeFromJob(gacha)).toBe("gacha");
    expect(createModeFromJob(cut)).toBe("cut");
    expect(createModeFromJob(still)).toBe("keyframe");
  });

  it("preserves draft quality and ref_image_size when re-rolling gacha takes, even while viewing a refined or upscaled take", () => {
    const job = jobFrom("jobs.done");
    const draftTake: Take = {
      ...job.takes[0],
      n: 1,
      sample_steps: 4,
      megapixels: 0.1,
      ref_image_size: "max",
    };
    const refinedTake: Take = {
      ...job.takes[0],
      n: 2,
      refined_from: 1,
      megapixels: 0.1,
      ref_image_size: "max",
    };
    const upscaledTake: Take = {
      ...job.takes[0],
      n: 3,
      megapixels: 0.1,
      ref_image_size: "max",
      upscaled_from: 2,
    };
    const multi: Job = {
      ...job,
      takes: [draftTake, refinedTake, upscaledTake],
    };

    expect(takeQualityOpts(multi, draftTake)).toEqual({
      steps: 4,
      megapixels: 0.1,
      ref_image_size: "max",
    });
    expect(takeQualityOpts(multi, draftTake, 3)).toEqual({
      steps: 4,
      megapixels: 0.1,
      ref_image_size: "max",
      count: 3,
    });
    // Viewing a refined or 2x upscaled take still falls back to the job's draft quality (never silently runs full!)
    expect(takeQualityOpts(multi, refinedTake)).toEqual({
      steps: 4,
      megapixels: 0.1,
      ref_image_size: "max",
    });
    expect(takeQualityOpts(multi, upscaledTake)).toEqual({
      steps: 4,
      megapixels: 0.1,
      ref_image_size: "max",
    });
    // Still jobs never attach video quality options, only count
    const still = jobFrom("jobs.still");
    expect(takeQualityOpts(still, still.takes[0], 3)).toEqual({ count: 3 });
  });
});

describe("Director's Storyboard timeline and triage counts", () => {
  it("interleaves keyframes with bridging cuts and separates standalone confirmed cuts", () => {
    const kf1 = jobFrom("jobs.still", { id: "kf1", milestone: true });
    const kf2 = jobFrom("jobs.still", { id: "kf2", milestone: true });
    const kf3 = jobFrom("jobs.still", { id: "kf3", milestone: true });
    const gacha = jobFrom("jobs.done", { id: "gacha", chosen: null });
    const cut12Draft = jobFrom("jobs.done", {
      id: "cut12-draft",
      between: ["kf1", "kf2"],
    });
    const cut12Confirmed = jobFrom("jobs.done", {
      id: "cut12-final",
      between: ["kf1", "kf2"],
      milestone: true,
    });
    const solo = jobFrom("jobs.done", { id: "solo", milestone: true });

    const all = [kf1, gacha, kf2, cut12Draft, cut12Confirmed, kf3, solo];
    const sb = buildStoryboard(all);

    expect(sb.keyframeCount).toBe(3);
    expect(sb.cutCount).toBe(2); // cut12-final + solo
    expect(sb.entries).toHaveLength(3);
    expect(sb.entries[0]).toMatchObject({
      index: 1,
      keyframe: kf1,
      nextKeyframe: kf2,
      cut: cut12Confirmed,
    });
    expect(sb.entries[0].cuts.map((c) => c.id)).toEqual([
      "cut12-draft",
      "cut12-final",
    ]);
    expect(sb.entries[1]).toMatchObject({
      index: 2,
      keyframe: kf2,
      nextKeyframe: kf3,
      cut: null,
    });
    expect(sb.entries[2]).toMatchObject({
      index: 3,
      keyframe: kf3,
      nextKeyframe: null,
      cut: null,
    });
    expect(sb.standaloneCuts.map((c) => c.id)).toEqual(["solo"]);

    expect(viewCounts(all)).toEqual({
      storyboard: 5, // 3 keyframes + 2 cuts
      inbox: 2, // gacha + cut12-draft
      all: 2, // 作業場 hides promoted KFs and confirmed カット OK cuts
      archive: 0,
    });
    expect(filterJobs(all, "storyboard").map((j) => j.id)).toEqual([
      "kf1",
      "kf2",
      "kf3",
    ]);
    expect(filterJobs(all, "inbox").map((j) => j.id)).toEqual([
      "gacha",
      "cut12-draft",
    ]);
    expect(filterJobs(all, "all").map((j) => j.id)).toEqual([
      "gacha",
      "cut12-draft",
    ]);
    expect(linkedCutsOf(all, "kf1").map((j) => j.id)).toEqual([
      "cut12-draft",
      "cut12-final",
    ]);
    expect(linkedCutsOf(all, "kf3")).toEqual([]);
    expect(reorderKeyframeIds(["kf1", "kf2", "kf3"], "kf3", "kf1")).toEqual([
      "kf3",
      "kf1",
      "kf2",
    ]);
    expect(reorderKeyframeIds(["kf1", "kf2", "kf3"], "kf1", "kf2")).toEqual([
      "kf2",
      "kf1",
      "kf3",
    ]);
    expect(jobRoleLabel(kf1)).toBe("絵コンテ KF");
    expect(jobRoleLabel(jobFrom("jobs.still"))).toBe("KF候補");
    expect(jobRoleLabel(cut12Draft)).toBe("本動画カット");
    expect(jobRoleLabel(solo)).toBe("本編カット");
    expect(jobRoleLabel(gacha)).toBe("ラフ動画");
    expect(canCopyStyleFrom(gacha)).toBe(true);
    expect(
      canCopyStyleFrom(
        jobFrom("jobs.still", {
          raw: true,
          image_model: null,
          milestone: true,
        }),
      ),
    ).toBe(false);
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
    expect(isMilestone({ ...base, milestone: true })).toBe(true);
  });

  it("navigates adjacent jobs", () => {
    const j1 = jobFrom("jobs.done", { id: "j1", chosen: null });
    const j2 = jobFrom("jobs.done", { id: "j2", chosen: 1 });
    const j3 = jobFrom("jobs.done", { id: "j3", chosen: null });
    const list = [j1, j2, j3];

    expect(adjacentJobId(list, "j1", -1)).toBeNull();
    expect(adjacentJobId(list, "j1", 1)).toBe("j2");
    expect(adjacentJobId(list, "j3", 1)).toBeNull();
  });
});

describe("refine, upscale, settle eligibility and labels", () => {
  it("allows refine only on finished low-step non-upscaled video takes", () => {
    const video = jobFrom("jobs.done");
    const draftTake: Take = { ...video.takes[0], sample_steps: 2 };
    const fullTake: Take = { ...video.takes[0] };
    const upscaledTake: Take = {
      ...video.takes[0],
      sample_steps: 2,
      upscaled_from: 1,
    };
    const chainedTake: Take = {
      ...video.takes[0],
      upscale: true,
    };
    const still = jobFrom("jobs.still");

    expect(canRefine(video, draftTake)).toBe(true);
    expect(canRefine(video, fullTake)).toBe(false);
    expect(canRefine(video, upscaledTake)).toBe(false);
    expect(canRefine(video, chainedTake)).toBe(false);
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
    expect(
      canUpscale(video, { ...take, upscale: true }, { ...INFO, upscale: true }),
    ).toBe(false);
    expect(canUpscale(still, still.takes[0], { ...INFO, upscale: true })).toBe(
      false,
    );
    expect(
      canUpscale(still, still.takes[0], {
        ...INFO,
        upscale: false,
        still_upscale: true,
      }),
    ).toBe(true);
    expect(
      canUpscale(
        still,
        { ...still.takes[0], upscaled_from: 1 },
        { ...INFO, still_upscale: true },
      ),
    ).toBe(false);
    expect(
      canUpscale(
        still,
        { ...still.takes[0], cutout_from: 1 },
        { ...INFO, still_upscale: true },
      ),
    ).toBe(false);
    expect(
      canRemoveBackground(still, still.takes[0], {
        still_background_removal: true,
      }),
    ).toBe(true);
    expect(
      canRemoveBackground(
        still,
        { ...still.takes[0], upscaled_from: 1 },
        { still_background_removal: true },
      ),
    ).toBe(true);
    expect(
      canRemoveBackground(
        still,
        { ...still.takes[0], cutout_from: 1 },
        { still_background_removal: true },
      ),
    ).toBe(false);
    expect(
      canRemoveBackground(video, take, { still_background_removal: true }),
    ).toBe(false);
    expect(
      canRemoveBackground(still, still.takes[0], {
        still_background_removal: false,
      }),
    ).toBe(false);
  });

  it("separates manually archived jobs from 作業場 / 選別待ち and links derived KFs by provenance", () => {
    const rough = jobFrom("jobs.done", { id: "rough", chosen: null });
    const archivedRough = jobFrom("jobs.done", {
      id: "arch",
      chosen: null,
      archived: true,
    });
    const derived = jobFrom("jobs.still", {
      id: "kf-cand",
      chosen: 1,
      source: { job_id: "arch", take: 1, time_secs: 4.5 },
    });
    const list = [rough, archivedRough, derived];

    expect(isArchived(archivedRough)).toBe(true);
    expect(isArchived(rough)).toBe(false);
    expect(needsReview(archivedRough)).toBe(false);
    expect(viewCounts(list)).toEqual({
      storyboard: 0,
      inbox: 1,
      all: 2,
      archive: 1,
    });
    expect(filterJobs(list, "all").map((j) => j.id)).toEqual([
      "rough",
      "kf-cand",
    ]);
    expect(filterJobs(list, "inbox").map((j) => j.id)).toEqual(["rough"]);
    expect(filterJobs(list, "archive").map((j) => j.id)).toEqual(["arch"]);
    expect(derivedJobsOf(list, "arch").map((j) => j.id)).toEqual(["kf-cand"]);
    expect(derivedJobsOf(list, "rough")).toEqual([]);
  });

  it("detects rough 1MP finish eligibility, settle eligibility, and badges without double-tagging 1MP", () => {
    const one = jobFrom("jobs.done");
    const two = jobFrom("jobs.done-again");
    expect(canSettle(one, one.takes[0])).toBe(false);
    expect(canSettle(two, two.takes[0])).toBe(true);

    const rough02: Take = {
      ...one.takes[0],
      sample_steps: 2,
      megapixels: 0.2,
    };
    const rough02Full: Take = { ...one.takes[0], megapixels: 0.2 };
    const rough04: Take = { ...one.takes[0], sample_steps: 2 };
    const cutJob: Job = { ...one, cut: true };
    const cutBridging: Job = { ...one, between: ["kf1", "kf2"] };
    const cutMilestone: Job = { ...one, milestone: true };
    const done1mp: Take = {
      ...one.takes[0],
      megapixels: 0.2,
      upscale_megapixels: 1.0,
    };

    // Role classification follows the job's role (ラフ動画 vs 本動画カット), NOT take megapixels!
    expect(isRoughVideo(one)).toBe(true);
    expect(isCutVideo(one)).toBe(false);
    expect(isRoughVideo(cutJob)).toBe(false);
    expect(isCutVideo(cutJob)).toBe(true);
    expect(isCutVideo(cutBridging)).toBe(true);
    expect(isCutVideo(cutMilestone)).toBe(true);
    expect(jobRoleLabel(one)).toBe("ラフ動画");
    expect(jobRoleLabel(cutJob)).toBe("本動画カット");
    expect(jobRoleLabel(cutBridging)).toBe("本動画カット");
    expect(jobRoleLabel(cutMilestone)).toBe("本編カット");

    // Any rough video (even 0.4MP) uses 1MP finish with rough settings; production cuts (even 0.2MP) do NOT
    expect(canFinish1mp(one, rough02, { ...INFO, upscale: true })).toBe(true);
    expect(canFinish1mp(one, rough02Full, { ...INFO, upscale: true })).toBe(
      true,
    );
    expect(canFinish1mp(one, rough04, { ...INFO, upscale: true })).toBe(true);
    expect(canFinish1mp(cutJob, rough04, { ...INFO, upscale: true })).toBe(
      false,
    );
    expect(canFinish1mp(cutJob, rough02, { ...INFO, upscale: true })).toBe(
      false,
    );
    expect(canFinish1mp(cutBridging, rough02, { ...INFO, upscale: true })).toBe(
      false,
    );
    expect(canFinish1mp(one, done1mp, { ...INFO, upscale: true })).toBe(false);
    expect(canFinish1mp(one, rough02, { ...INFO, upscale: false })).toBe(false);
    // Re-rolling while viewing a 1MP or chained 2x take still preserves the job's draft quality
    const done2x: Take = { ...one.takes[0], upscale: true };
    expect(
      takeQualityOpts({ ...one, takes: [rough02, done1mp] }, done1mp),
    ).toEqual({ steps: 2, megapixels: 0.2 });
    expect(
      takeQualityOpts({ ...cutJob, takes: [rough04, done2x] }, done2x),
    ).toEqual({ steps: 2 });

    expect(takeBadges(one.takes[0])).toEqual([]);
    expect(takeBadges({ ...one.takes[0], sample_steps: 2 })).toEqual(["2step"]);
    expect(
      takeBadges({ ...one.takes[0], sample_steps: 2, ref_image_size: "max" }),
    ).toEqual(["2step", "設定画 max"]);
    expect(
      takeBadges({ ...one.takes[0], sample_steps: 4, megapixels: 0.2 }),
    ).toEqual(["4step", "0.2MP"]);
    expect(takeBadges({ ...one.takes[0], upscaled_from: 2 })).toEqual(["2倍"]);
    expect(takeBadges({ ...one.takes[0], cutout_from: 1 })).toEqual(["透過"]);
    expect(takeBadges(done2x)).toEqual(["2倍"]);
    expect(takeBadges(done1mp)).toEqual(["1MP"]);
  });
});

describe("multi-model checkbox selection and submit labels", () => {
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

  it("formats submit button labels for mode, model count, and rounds", () => {
    expect(submitLabel(1, "gacha", 1)).toBe("ラフ動画を撮る");
    expect(submitLabel(3, "gacha", 1)).toBe("ラフ動画を 3 テイク撮る");
    expect(submitLabel(2, "gacha", 3)).toBe("ラフ動画を 6 テイク撮る");
    expect(submitLabel(1, "cut", 1)).toBe("本動画カットを撮る");
    expect(submitLabel(2, "cut", 3)).toBe("本動画カットを 6 テイク撮る");
    expect(submitLabel(1, "keyframe", 1)).toBe("KF候補を作る");
    expect(submitLabel(1, "keyframe", 3)).toBe("KF候補を 3 枚作る");
  });
});

describe("rowActivity", () => {
  it("distinguishes rendering (waiting/generating), queued (queued/writing), done, and idle", () => {
    const base = jobFrom("jobs.done");
    expect(rowActivity(base)).toBe("done");

    // Multi-take with 1 done + 1 queued is "queued" (clock), NOT "rendering" (spinner!)
    const donePlusQueued: Job = {
      ...base,
      takes: [
        base.takes[0],
        { ...base.takes[0], n: 2, phase: "queued", video: null },
      ],
    };
    expect(rowActivity(donePlusQueued)).toBe("queued");

    // Writing LLM prompt is not yet rendering on ComfyUI
    const writingJob: Job = {
      ...base,
      phase: "writing",
      using: null,
      takes: [{ ...base.takes[0], phase: "writing", video: null }],
    };
    expect(rowActivity(writingJob)).toBe("queued");

    // Active GPU waiting or generating takes precedence over queued takes -> "rendering"
    const renderingAndQueued: Job = {
      ...base,
      takes: [
        base.takes[0],
        { ...base.takes[0], n: 2, phase: "generating", video: null },
        { ...base.takes[0], n: 3, phase: "queued", video: null },
      ],
    };
    expect(rowActivity(renderingAndQueued)).toBe("rendering");

    const waitingGpu: Job = {
      ...base,
      phase: "waiting",
      using: null,
      takes: [{ ...base.takes[0], phase: "waiting", video: null }],
    };
    expect(rowActivity(waitingGpu)).toBe("rendering");

    // Failed/cancelled with no output -> "idle"
    const failedJob: Job = {
      ...base,
      phase: "failed",
      using: null,
      takes: [{ ...base.takes[0], phase: "failed", video: null }],
    };
    expect(rowActivity(failedJob)).toBe("idle");
  });

  it("supports dance mode quality default, role label, and submit label", () => {
    expect(defaultQualityFor("dance")).toBe("full");
    expect(submitLabel(1, "dance", 1)).toBe("ダンス動画を作る");
    expect(submitLabel(2, "dance", 1)).toBe("ダンス動画を 2 テイク作る");

    const danceJob = jobFrom("jobs.done", {
      control_video: {
        file: "control.mp4",
        width: 864,
        height: 480,
        frames: 984,
        seconds: 41,
        strength: 1.2,
      },
    });
    expect(createModeFromJob(danceJob)).toBe("dance");
    expect(jobRoleLabel(danceJob)).toBe("ダンス");
  });
});
