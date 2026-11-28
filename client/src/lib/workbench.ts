// Pure state, Storyboard timeline building, director workflow modes, quality presets,
// draft-quality preservation on re-rolls, and multi-model checkbox selection.
// Nothing here touches the DOM or network.
import type { Info, Job, Take, TakeOptions } from "./api";
import { made } from "./takes";

/** Which subset/view the left column shows. */
export type ListView = "storyboard" | "inbox" | "all";

/** Which pane is active on narrow (mobile) viewports. */
export type MobilePane = "create" | "storyboard" | "list";

/** Which view the right-hand studio stage shows (when not previewing the full sequence). */
export type StageMode = "create" | "detail";

/** Director's purpose-driven creation mode in the workbench (replaces low-level TV-remote knobs). */
export type CreateMode = "gacha" | "keyframe" | "cut";

/** Video speed/quality preset, ordered from fastest gacha exploration to full quality. */
export type QualityPreset = "fast01" | "fast02" | "draft2" | "draft4" | "full";

export interface QualityOption {
  value: QualityPreset;
  label: string;
  hint: string;
  /** Sampling steps override; undefined uses the model default. */
  steps?: number;
  /** Resolution megapixels override; undefined uses the desk default. */
  megapixels?: number;
}

/** Video quality presets ordered fastest-first -> full quality last. */
export const QUALITY_PRESETS: readonly QualityOption[] = [
  {
    value: "fast01",
    label: "爆速 0.1MP",
    hint: "4 step・0.1MP で超高速構図ガチャ（約 10 倍速）",
    steps: 4,
    megapixels: 0.1,
  },
  {
    value: "fast02",
    label: "軽量 0.2MP",
    hint: "4 step・0.2MP で高速に動き確認（約 4 倍速）",
    steps: 4,
    megapixels: 0.2,
  },
  {
    value: "draft2",
    label: "2step",
    hint: "2 ステップ下書き（0.4MP・同 seed で清書可能・約 2.6 倍速）",
    steps: 2,
  },
  {
    value: "draft4",
    label: "4step",
    hint: "4 ステップ下書き（0.4MP・同 seed で清書可能・約 2 倍速）",
    steps: 4,
  },
  {
    value: "full",
    label: "本番",
    hint: "モデルの標準ステップ数・標準解像度で生成",
  },
] as const;

/** Gacha rounds presets for queuing multiple variations in one tap. */
export const ROUNDS_OPTIONS = [1, 3, 5] as const;

/** Default video quality preset for each director creation mode. */
export function defaultQualityFor(mode: CreateMode): QualityPreset {
  switch (mode) {
    case "gacha":
      return "fast01";
    case "cut":
      return "draft2";
    case "keyframe":
      return "full";
  }
}

/** Human-readable label for a quality preset. */
export function qualityLabel(preset: QualityPreset): string {
  return QUALITY_PRESETS.find((one) => one.value === preset)?.label ?? "本番";
}

/** Infers the appropriate creation mode when loading an existing job back into the workbench. */
export function createModeFromJob(job: Job): CreateMode {
  if (job.kind === "still") {
    return "keyframe";
  }
  if (job.between || job.pictures.last) {
    return "cut";
  }
  return "gacha";
}

/** Query/form overrides sent to the server for a video quality preset. */
export function qualityParams(
  preset: QualityPreset,
  info?: Pick<Info, "video_megapixels"> | null,
): { steps?: number; megapixels?: number } {
  const option = QUALITY_PRESETS.find((one) => one.value === preset);
  if (!option || option.value === "full") {
    return {};
  }
  const result: { steps?: number; megapixels?: number } = {};
  if (option.steps !== undefined) {
    result.steps = option.steps;
  }
  if (
    option.megapixels !== undefined &&
    (info == null || Math.abs(option.megapixels - info.video_megapixels) > 1e-6)
  ) {
    result.megapixels = option.megapixels;
  }
  return result;
}

/** Infers the closest quality preset from a take's recorded overrides. */
export function qualityPresetFrom(
  take: Pick<Take, "sample_steps" | "megapixels"> | null | undefined,
): QualityPreset {
  if (!take) {
    return "full";
  }
  if (take.megapixels !== undefined) {
    if (take.megapixels <= 0.12) {
      return "fast01";
    }
    if (take.megapixels <= 0.25) {
      return "fast02";
    }
  }
  if (take.sample_steps !== undefined) {
    if (take.sample_steps <= 2) {
      return "draft2";
    }
    if (take.sample_steps <= 4) {
      return "draft4";
    }
  }
  return "full";
}

/**
 * Sampling overrides (`steps`, `megapixels`) to preserve when rolling more gacha takes on `job`.
 * Prevents a draft job (e.g. 爆速 0.1MP or 2step) from ever silently falling back to full
 * production quality — even if the user is currently inspecting a refined or 2x upscaled take.
 */
export function takeQualityOpts(
  job: Job,
  viewed: Take,
  count?: number,
): TakeOptions {
  const opts: TakeOptions = {};
  if (count !== undefined && count > 1) {
    opts.count = count;
  }
  if (job.kind !== "video") {
    return opts;
  }
  const source =
    viewed.upscaled_from === undefined &&
    (viewed.sample_steps !== undefined || viewed.megapixels !== undefined)
      ? viewed
      : job.takes.find(
          (take) =>
            take.upscaled_from === undefined &&
            (take.sample_steps !== undefined || take.megapixels !== undefined),
        );
  if (source?.sample_steps !== undefined) {
    opts.steps = source.sample_steps;
  }
  if (source?.megapixels !== undefined) {
    opts.megapixels = source.megapixels;
  }
  return opts;
}

/** Whether a job is pinned as a confirmed Storyboard asset (keyframe still or confirmed cut). */
export function isMilestone(job: Job): boolean {
  return Boolean(job.milestone);
}

/** Whether a job is a confirmed Storyboard keyframe still. */
export function isKeyframe(job: Job): boolean {
  return job.kind === "still" && isMilestone(job);
}

/** Whether a job is a Storyboard video cut bridging two keyframes. */
export function isBridgingCut(job: Job): boolean {
  return job.kind === "video" && job.between !== undefined;
}

/**
 * Whether a job has finished output waiting for user triage:
 * - at least one take finished (`using !== null`)
 * - not yet confirmed on the Storyboard (`!milestone`)
 * - either no take was explicitly adopted yet (`chosen === null`), or a newer take
 *   (e.g. a refine or 2x upscale) finished after the previously adopted take.
 */
export function needsReview(job: Job): boolean {
  if (job.using === null || isMilestone(job)) {
    return false;
  }
  if (job.chosen === null) {
    return true;
  }
  return job.takes.some((take) => made(take) && take.n > job.chosen!);
}

/** One keyframe slot on the Storyboard and the cut bridging it to the next keyframe. */
export interface StoryboardEntry {
  /** 1-based keyframe number in label order. */
  index: number;
  keyframe: Job;
  nextKeyframe: Job | null;
  /** Primary video cut bridging `keyframe -> nextKeyframe` (prefers confirmed milestone cut, else newest). */
  cut: Job | null;
  /** Every video job bridging `keyframe -> nextKeyframe`. */
  cuts: Job[];
}

/** Structured Director's Storyboard built from a label's ordered jobs. */
export interface StoryboardData {
  entries: StoryboardEntry[];
  /** Confirmed milestone video jobs that are not paired between adjacent keyframes. */
  standaloneCuts: Job[];
  keyframeCount: number;
  cutCount: number;
}

/** Builds the Storyboard timeline (keyframes interleaved with bridging video cuts). */
export function buildStoryboard(jobs: readonly Job[]): StoryboardData {
  const keyframes = jobs.filter(isKeyframe);
  const videoJobs = jobs.filter((job) => job.kind === "video");
  const pairedIds = new Set<string>();
  const entries: StoryboardEntry[] = keyframes.map((keyframe, i) => {
    const nextKeyframe = keyframes[i + 1] ?? null;
    if (!nextKeyframe) {
      return {
        index: i + 1,
        keyframe,
        nextKeyframe: null,
        cut: null,
        cuts: [],
      };
    }
    const cuts = videoJobs.filter(
      (job) =>
        job.between?.[0] === keyframe.id &&
        job.between?.[1] === nextKeyframe.id,
    );
    for (const c of cuts) {
      pairedIds.add(c.id);
    }
    const cut =
      [...cuts].reverse().find((c) => isMilestone(c)) ??
      cuts[cuts.length - 1] ??
      null;
    return { index: i + 1, keyframe, nextKeyframe, cut, cuts };
  });
  const standaloneCuts = videoJobs.filter(
    (job) => isMilestone(job) && !pairedIds.has(job.id),
  );
  const cutCount =
    entries.filter((entry) => entry.cut !== null).length +
    standaloneCuts.length;
  return {
    entries,
    standaloneCuts,
    keyframeCount: keyframes.length,
    cutCount,
  };
}

/** Filters jobs for the selected list view, preserving their label order.
 *  `all` (作業場) hides Storyboard-promoted KFs and confirmed カット OK cuts to prevent accidental deletion. */
export function filterJobs(jobs: readonly Job[], view: ListView): Job[] {
  switch (view) {
    case "all":
      return jobs.filter((job) => !isMilestone(job));
    case "inbox":
      return jobs.filter(needsReview);
    case "storyboard":
      return jobs.filter(isKeyframe);
  }
}

/** Counts of jobs for the list view tabs (`絵コンテ`, `選別待ち`, `作業場`). */
export function viewCounts(jobs: readonly Job[]): Record<ListView, number> {
  const sb = buildStoryboard(jobs);
  let inbox = 0;
  let workbench = 0;
  for (const job of jobs) {
    if (needsReview(job)) {
      inbox += 1;
    }
    if (!isMilestone(job)) {
      workbench += 1;
    }
  }
  return {
    storyboard: sb.keyframeCount + sb.cutCount,
    inbox,
    all: workbench,
  };
}

/** Bridging video cuts linked to keyframe `kfId` via `between`. */
export function linkedCutsOf(jobs: readonly Job[], kfId: string): Job[] {
  return jobs.filter(
    (job) =>
      job.kind === "video" &&
      job.between !== undefined &&
      (job.between[0] === kfId || job.between[1] === kfId),
  );
}

/** Moves `fromId` to the position of `toId` inside an ordered list of keyframe IDs. */
export function reorderKeyframeIds(
  ids: readonly string[],
  fromId: string,
  toId: string,
): string[] {
  const from = ids.indexOf(fromId);
  const to = ids.indexOf(toId);
  if (from < 0 || to < 0 || from === to) {
    return [...ids];
  }
  const next = [...ids];
  const [moved] = next.splice(from, 1);
  next.splice(to, 0, moved);
  return next;
}

/** Film-production role label shown as a compact badge on the detail stage header. */
export function jobRoleLabel(job: Job): string {
  if (isKeyframe(job)) {
    return "絵コンテ KF";
  }
  if (job.kind === "still") {
    return "KF候補";
  }
  if (isBridgingCut(job)) {
    return "本動画カット";
  }
  if (isMilestone(job)) {
    return "本編カット";
  }
  return "ラフ動画";
}

/** Whether a job carries user prompts/settings/reference pictures that can be copied to the workbench. */
export function canCopyStyleFrom(job: Job): boolean {
  return !(job.kind === "still" && job.raw && job.image_model === null);
}

/** Adjacent job id in `jobs` relative to `currentId`, or `null` at the boundary. */
export function adjacentJobId(
  jobs: readonly Job[],
  currentId: string | null,
  delta: -1 | 1,
): string | null {
  if (currentId === null || jobs.length === 0) {
    return null;
  }
  const index = jobs.findIndex((job) => job.id === currentId);
  if (index < 0) {
    return null;
  }
  const next = index + delta;
  return next >= 0 && next < jobs.length ? jobs[next].id : null;
}

/** Next job id waiting for review after `currentId` (wrapping around), or `null` when none remain. */
export function nextReviewId(
  jobs: readonly Job[],
  currentId: string | null,
): string | null {
  const waiting = jobs.filter(needsReview);
  if (waiting.length === 0) {
    return null;
  }
  if (currentId === null) {
    return waiting[0].id;
  }
  const allIds = jobs.map((job) => job.id);
  const currentPos = allIds.indexOf(currentId);
  const after = waiting.find(
    (job) => job.id !== currentId && allIds.indexOf(job.id) > currentPos,
  );
  if (after) {
    return after.id;
  }
  const before = waiting.find((job) => job.id !== currentId);
  return before ? before.id : null;
}

/** Whether a take can be refined with the same seed at the model's full step count. */
export function canRefine(job: Job, take: Take): boolean {
  return (
    job.kind === "video" &&
    made(take) &&
    take.upscaled_from === undefined &&
    take.sample_steps !== undefined &&
    take.model !== null &&
    take.sample_steps < take.model.steps
  );
}

/** Whether a finished video take can be 2x AI-upscaled with SeedVR2. */
export function canUpscale(job: Job, take: Take, info: Info): boolean {
  return (
    info.upscale &&
    job.kind === "video" &&
    made(take) &&
    take.upscaled_from === undefined
  );
}

/** Whether a finished take can be settled (adopting it and removing all other takes in 1 tap). */
export function canSettle(job: Job, take: Take): boolean {
  return made(take) && job.takes.length > 1;
}

/** Context-aware label for sending a video frame to KF候補 creation. */
export function keyframeActionLabel(
  currentTime: number,
  grid: boolean,
): string {
  return !grid && currentTime > 0.05
    ? "このコマで KF候補を作る"
    : "最終コマで KF候補を作る";
}

/** Short human-readable badges describing non-default draft/upscale settings on a take. */
export function takeBadges(take: Take): string[] {
  const badges: string[] = [];
  if (take.upscaled_from !== undefined) {
    badges.push("2倍");
  }
  if (take.sample_steps !== undefined) {
    badges.push(`${take.sample_steps}step`);
  }
  if (take.megapixels !== undefined) {
    badges.push(`${take.megapixels}MP`);
  }
  return badges;
}

/** Normalizes a checked model list against `offered`, keeping `offered` order and at least one model. */
export function normalizeModels(
  selected: readonly string[],
  offered: readonly string[],
  fallback?: string,
): string[] {
  if (offered.length === 0) {
    return [];
  }
  const picked = offered.filter((name) => selected.includes(name));
  if (picked.length > 0) {
    return picked;
  }
  if (fallback && offered.includes(fallback)) {
    return [fallback];
  }
  return [offered[0]];
}

/** Toggles one model checkbox, keeping `offered` order and never leaving 0 models checked. */
export function toggleModel(
  selected: readonly string[],
  name: string,
  offered: readonly string[],
): string[] {
  if (!offered.includes(name)) {
    return normalizeModels(selected, offered);
  }
  const current = normalizeModels(selected, offered);
  if (current.includes(name)) {
    if (current.length <= 1) {
      return current;
    }
    return current.filter((one) => one !== name);
  }
  return offered.filter((one) => one === name || current.includes(one));
}

/** Whether every offered model is currently checked. */
export function allModelsSelected(
  selected: readonly string[],
  offered: readonly string[],
): boolean {
  return offered.length > 0 && offered.every((name) => selected.includes(name));
}

/** Toggles "all models": checks all offered models, or collapses back to the default model if all were checked. */
export function toggleAllModels(
  selected: readonly string[],
  offered: readonly string[],
  defaultModel?: string,
): string[] {
  if (offered.length === 0) {
    return [];
  }
  if (allModelsSelected(selected, offered)) {
    const keep =
      defaultModel && offered.includes(defaultModel)
        ? defaultModel
        : offered[0];
    return [keep];
  }
  return [...offered];
}

/** Primary submit button label reflecting creation mode, model count, and rounds count. */
export function submitLabel(
  selectedCount: number,
  mode: CreateMode = "gacha",
  rounds = 1,
): string {
  const total = Math.max(1, selectedCount) * Math.max(1, rounds);
  if (mode === "keyframe") {
    return total > 1 ? `KF候補を ${total} 枚作る` : "KF候補を作る";
  }
  if (mode === "cut") {
    return total > 1
      ? `本動画カットを ${total} テイク撮る`
      : "本動画カットを撮る";
  }
  return total > 1 ? `ラフ動画を ${total} テイク撮る` : "ラフ動画を撮る";
}
