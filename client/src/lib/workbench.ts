// Pure state, Storyboard timeline building, director workflow modes, quality presets,
// draft-quality preservation on re-rolls, and multi-model checkbox selection.
// Nothing here touches the DOM or network.
import type { Info, Job, RefImageSize, Take, TakeOptions } from "./api";
import { made } from "./takes";

/** Which subset/view the left column shows. */
export type ListView = "storyboard" | "inbox" | "all" | "archive";

/** Which view the right-hand studio stage shows (when not previewing the full sequence). */
export type StageMode = "create" | "detail";

/** Director's purpose-driven creation mode in the workbench (replaces low-level TV-remote knobs). */
export type CreateMode = "gacha" | "keyframe" | "cut" | "dance";

/** Video sampling step tier (2step / 4step drafts, or model default full steps). */
export type VideoSteps = 2 | 4 | "full";

/** Video quality preset (step tier; resolution is fixed at the desk's 0.4MP default). */
export type QualityPreset = VideoSteps;

export interface RefImageSizeOption {
  value: RefImageSize;
  label: string;
  hint: string;
}

export interface StepsOption {
  value: VideoSteps;
  label: string;
  hint: string;
}

/** Reference image resize mode for MiniMax H3 (`match` default; `max` preserves up to 2048px detail). */
export const REF_IMAGE_SIZE_OPTIONS: readonly RefImageSizeOption[] = [
  {
    value: "match",
    label: "match",
    hint: "動画サイズに合わせる（既定・高速）",
  },
  {
    value: "max",
    label: "max",
    hint: "設定画を最大 2048px で保持（顔・衣装の一貫性重視・低速）",
  },
] as const;

/** Video sampling step options ordered fastest-first -> model standard steps. */
export const STEPS_OPTIONS: readonly StepsOption[] = [
  {
    value: 2,
    label: "2step",
    hint: "2 ステップ下書き（最速・同 seed で清書可能）",
  },
  {
    value: 4,
    label: "4step",
    hint: "4 ステップ下書き（バランス・同 seed で清書可能）",
  },
  {
    value: "full",
    label: "標準",
    hint: "モデルの標準ステップ数（8step / 20step 等）",
  },
] as const;

/** Gacha rounds presets for queuing multiple variations in one tap. */
export const ROUNDS_OPTIONS = [1, 3, 5] as const;

/** Verbatim trigger prompt for `MiniMax-H3-360-Orbit-LoRA` (360° frozen-instant camera orbit). */
export const ORBIT_360_PROMPT =
  "One frozen instant. Only the camera moves. In a continuous 360 orbit. Preserve every person and object in exactly the same world position, orientation, shape and pose throughout the shot. Airborne objects remain suspended at the captured height and angle: no wobbling, shaking, spinning, drifting, falling or continued action. Keep faces, hands, clothing, liquids and the background motionless while retaining their natural appearance. Camera parallax is the only source of apparent movement. No cuts, zoom, morphing or added objects.";

/** Preferred duration (3s / 73 frames) for a 360° orbit turnaround, falling back to the closest offered length. */
export function orbitSeconds(
  offered: readonly number[],
  fallback: number,
): number {
  if (offered.includes(3)) {
    return 3;
  }
  if (offered.length === 0) {
    return fallback;
  }
  return offered.reduce((best, cur) =>
    Math.abs(cur - 3) < Math.abs(best - 3) ? cur : best,
  );
}

/** Default video quality preset for each director creation mode. */
export function defaultQualityFor(mode: CreateMode): QualityPreset {
  switch (mode) {
    case "gacha":
    case "cut":
      return 2;
    case "keyframe":
    case "dance":
      return "full";
  }
}

/** Human-readable label for a quality preset (e.g. `2step`, `2step・設定画 max`, `標準`). */
export function qualityLabel(
  preset: QualityPreset,
  refImageSize?: RefImageSize,
): string {
  const stepText = preset === "full" ? "標準" : `${preset}step`;
  return refImageSize === "max" ? `${stepText}・設定画 max` : stepText;
}

/** Infers the appropriate creation mode when loading an existing job back into the workbench. */
export function createModeFromJob(job: Job): CreateMode {
  if (job.kind === "still") {
    return "keyframe";
  }
  if (job.control_video) {
    return "dance";
  }
  if (isCutVideo(job)) {
    return "cut";
  }
  return "gacha";
}

/** Query/form overrides sent to the server for video quality and reference image size. */
export function qualityParams(
  preset: QualityPreset,
  refImageSize?: RefImageSize,
): { steps?: number; ref_image_size?: RefImageSize } {
  const result: { steps?: number; ref_image_size?: RefImageSize } = {};
  if (preset !== "full") {
    result.steps = preset;
  }
  if (refImageSize === "max") {
    result.ref_image_size = "max";
  }
  return result;
}

/** Infers the closest step preset from a take's recorded overrides. */
export function qualityPresetFrom(
  take: Pick<Take, "sample_steps"> | null | undefined,
): QualityPreset {
  if (!take) {
    return "full";
  }
  return take.sample_steps !== undefined && take.sample_steps <= 2
    ? 2
    : take.sample_steps !== undefined && take.sample_steps <= 4
      ? 4
      : "full";
}

/** Compact label for `.reroll-bar` describing preserved non-default overrides, or `null` when all default. */
export function rerollQualityLabel(opts: TakeOptions): string | null {
  const parts: string[] = [];
  if (opts.megapixels !== undefined) {
    parts.push(`${opts.megapixels}MP`);
  }
  if (opts.steps !== undefined) {
    parts.push(`${opts.steps}step`);
  }
  if (opts.ref_image_size === "max") {
    parts.push("設定画 max");
  }
  return parts.length > 0 ? parts.join("・") : null;
}

function hasDraftOverride(take: Take): boolean {
  return (
    take.sample_steps !== undefined ||
    take.megapixels !== undefined ||
    take.ref_image_size === "max"
  );
}

/**
 * Sampling overrides (`steps`, `ref_image_size`, legacy `megapixels`) to preserve when rolling
 * more gacha takes on `job`. Prevents a draft job (e.g. 2step or `ref_image_size: max`) from
 * silently falling back to full defaults — even while inspecting a refined or upscaled take.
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
  const isBaseTake = (take: Take) =>
    !isUpscaledTake(take) && take.refined_from === undefined;
  const source =
    isBaseTake(viewed) && hasDraftOverride(viewed)
      ? viewed
      : job.takes.find((take) => isBaseTake(take) && hasDraftOverride(take));
  if (source?.sample_steps !== undefined) {
    opts.steps = source.sample_steps;
  }
  if (source?.megapixels !== undefined) {
    opts.megapixels = source.megapixels;
  }
  if (source?.ref_image_size === "max") {
    opts.ref_image_size = "max";
  }
  return opts;
}

/** Whether a job is pinned as a confirmed Storyboard asset (keyframe still or confirmed cut). */
export function isMilestone(job: Job): boolean {
  return Boolean(job.milestone);
}

/** Whether a job has been manually moved into the label's archive (`保管庫`). */
export function isArchived(job: Job): boolean {
  return Boolean(job.archived);
}

/** Whether a job is a confirmed Storyboard keyframe still. */
export function isKeyframe(job: Job): boolean {
  return job.kind === "still" && isMilestone(job);
}

/** Whether a job is a Storyboard video cut bridging two keyframes. */
export function isBridgingCut(job: Job): boolean {
  return job.kind === "video" && job.between !== undefined;
}

/** Whether a video job is a production cut (`本動画カット` / `本編カット`) rather than a rough video (`ラフ動画`). */
export function isCutVideo(job: Job): boolean {
  return (
    job.kind === "video" &&
    (Boolean(job.cut) ||
      job.between !== undefined ||
      isMilestone(job) ||
      job.pictures.last !== null)
  );
}

/** Whether a video job is a rough video (`ラフ動画`). */
export function isRoughVideo(job: Job): boolean {
  return job.kind === "video" && !isCutVideo(job);
}

/**
 * Whether a job has finished output waiting for user triage:
 * - at least one take finished (`using !== null`)
 * - not yet confirmed on the Storyboard (`!milestone`) and not manually archived (`!archived`)
 * - either no take was explicitly adopted yet (`chosen === null`), or a newer take
 *   (e.g. a refine or upscale) finished after the previously adopted take.
 */
export function needsReview(job: Job): boolean {
  if (job.using === null || isMilestone(job) || isArchived(job)) {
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
  const videoJobs = jobs.filter(
    (job) => job.kind === "video" && !isArchived(job),
  );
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
 *  `all` (作業場) hides Storyboard-promoted assets and manually archived jobs. */
export function filterJobs(jobs: readonly Job[], view: ListView): Job[] {
  switch (view) {
    case "all":
      return jobs.filter((job) => !isMilestone(job) && !isArchived(job));
    case "inbox":
      return jobs.filter(needsReview);
    case "storyboard":
      return jobs.filter(isKeyframe);
    case "archive":
      return jobs.filter((job) => isArchived(job) && !isMilestone(job));
  }
}

/** Counts of jobs for the list view tabs (`絵コンテ`, `選別待ち`, `作業場`, `保管庫`). */
export function viewCounts(jobs: readonly Job[]): Record<ListView, number> {
  const sb = buildStoryboard(jobs);
  let inbox = 0;
  let workbench = 0;
  let archive = 0;
  for (const job of jobs) {
    if (needsReview(job)) {
      inbox += 1;
    }
    if (!isMilestone(job)) {
      if (isArchived(job)) {
        archive += 1;
      } else {
        workbench += 1;
      }
    }
  }
  return {
    storyboard: sb.keyframeCount + sb.cutCount,
    inbox,
    all: workbench,
    archive,
  };
}

/** Jobs (KF候補 / 絵コンテ KF) directly extracted from video job `sourceJobId`. */
export function derivedJobsOf(
  jobs: readonly Job[],
  sourceJobId: string,
): Job[] {
  return jobs.filter((job) => job.source?.job_id === sourceJobId);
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
  if (job.control_video) {
    return "ダンス";
  }
  if (isBridgingCut(job) || job.cut || job.pictures.last !== null) {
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

/** Whether `take` is or chains an upscale pass. */
function isUpscaledTake(
  take: Pick<Take, "upscaled_from" | "upscale" | "upscale_megapixels">,
): boolean {
  return (
    take.upscaled_from !== undefined ||
    take.upscale === true ||
    take.upscale_megapixels !== undefined
  );
}

/** Whether a rough video take can run the one-shot 1MP finish pipeline using the rough upscale preset. */
export function canFinish1mp(
  job: Job,
  take: Take,
  info: Pick<Info, "upscale">,
): boolean {
  return (
    info.upscale && isRoughVideo(job) && made(take) && !isUpscaledTake(take)
  );
}

/** Whether a take can be refined with the same seed at the model's full step count. */
export function canRefine(job: Job, take: Take): boolean {
  return (
    job.kind === "video" &&
    made(take) &&
    !isUpscaledTake(take) &&
    take.sample_steps !== undefined &&
    take.model !== null &&
    take.sample_steps < take.model.steps
  );
}

/** Whether a finished video or still take can be AI-upscaled. */
export function canUpscale(job: Job, take: Take, info: Info): boolean {
  if (!made(take) || isUpscaledTake(take)) {
    return false;
  }
  if (job.kind === "still") {
    return Boolean(info.still_upscale) && take.cutout_from === undefined;
  }
  return info.upscale;
}

/** Whether a finished still take can have its background removed with BEN3. */
export function canRemoveBackground(
  job: Job,
  take: Take,
  info: Pick<Info, "still_background_removal">,
): boolean {
  return (
    Boolean(info.still_background_removal) &&
    job.kind === "still" &&
    made(take) &&
    take.cutout_from === undefined
  );
}

/** Whether a finished take can be settled (adopting it and removing all other takes in 1 tap). */
export function canSettle(job: Job, take: Take): boolean {
  return made(take) && job.takes.length > 1;
}

/** Short human-readable badges describing non-default draft/upscale settings on a take. */
export function takeBadges(take: Take): string[] {
  const badges: string[] = [];
  if (take.upscale_megapixels !== undefined) {
    badges.push(`${take.upscale_megapixels}MP`);
  } else if (take.upscaled_from !== undefined || take.upscale) {
    badges.push("2倍");
  }
  if (take.cutout_from !== undefined) {
    badges.push("透過");
  }
  if (take.sample_steps !== undefined) {
    badges.push(`${take.sample_steps}step`);
  }
  if (take.megapixels !== undefined && take.upscale_megapixels === undefined) {
    badges.push(`${take.megapixels}MP`);
  }
  if (take.ref_image_size === "max") {
    badges.push("設定画 max");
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
  if (mode === "dance") {
    return total > 1 ? `ダンス動画を ${total} テイク作る` : "ダンス動画を作る";
  }
  return total > 1 ? `ラフ動画を ${total} テイク撮る` : "ラフ動画を撮る";
}

/**
 * Aggregate live rendering state of a job for compact list rows (`JobRow`, Storyboard cuts):
 * - `"rendering"`: at least one take is actively on the GPU (`waiting` or `generating`)
 * - `"queued"`: no take is actively rendering yet, but at least one waits in queue (`queued` or `writing`)
 * - `"done"`: all takes are finished and at least one produced media
 * - `"idle"`: all takes are finished with no media (failed / cancelled)
 */
export type RowActivity = "rendering" | "queued" | "done" | "idle";

/** Computes the concise activity state shown in left-column rows and Storyboard cut cards. */
export function rowActivity(job: Job): RowActivity {
  if (
    job.takes.some(
      (take) => take.phase === "waiting" || take.phase === "generating",
    )
  ) {
    return "rendering";
  }
  if (
    job.takes.some(
      (take) => take.phase === "queued" || take.phase === "writing",
    )
  ) {
    return "queued";
  }
  return job.using !== null ? "done" : "idle";
}
