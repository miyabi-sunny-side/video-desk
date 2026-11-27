// Pure state and filtering logic for the redesigned creation workbench, triage inbox,
// milestone shelf, video quality presets, multi-model checkbox selection, and 1-tap
// refine / 2x upscale eligibility. Nothing here touches the DOM or network.
import type { Info, Job, Take } from "./api";
import { made } from "./takes";

/** Which subset of jobs the left list shows. */
export type ListView = "all" | "inbox" | "milestones";

/** Which pane is active on narrow (mobile) viewports. */
export type MobilePane = "create" | "list" | "milestones";

/** Which view the right-hand studio stage shows (when not previewing the full sequence). */
export type StageMode = "create" | "detail";

/** Video speed/quality preset chosen in the creation workbench. */
export type QualityPreset = "full" | "draft4" | "draft2" | "fast02" | "fast01";

export interface QualityOption {
  value: QualityPreset;
  label: string;
  hint: string;
  /** Sampling steps override; undefined uses the model default. */
  steps?: number;
  /** Resolution megapixels override; undefined uses the desk default. */
  megapixels?: number;
}

/** Video quality presets in order from full quality to ultra-fast motion exploration. */
export const QUALITY_PRESETS: readonly QualityOption[] = [
  {
    value: "full",
    label: "本番",
    hint: "モデルの標準ステップ数・標準解像度で生成",
  },
  {
    value: "draft4",
    label: "4step",
    hint: "4 ステップ下書き（同 seed で清書可能・約 2 倍速）",
    steps: 4,
  },
  {
    value: "draft2",
    label: "2step",
    hint: "2 ステップ下書き（同 seed で清書可能・約 2.6 倍速）",
    steps: 2,
  },
  {
    value: "fast02",
    label: "軽量 0.2MP",
    hint: "4 step・0.2MP で高速に動き確認（約 4 倍速）",
    steps: 4,
    megapixels: 0.2,
  },
  {
    value: "fast01",
    label: "爆速 0.1MP",
    hint: "4 step・0.1MP で超高速ガチャ（約 10 倍速）",
    steps: 4,
    megapixels: 0.1,
  },
] as const;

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

/** Whether a job is pinned to the label's Milestone shelf. */
export function isMilestone(job: Job): boolean {
  return Boolean(job.milestone);
}

/**
 * Whether a job has finished output waiting for user triage:
 * - at least one take finished (`using !== null`)
 * - not yet promoted to Milestone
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

/** Filters jobs for the selected list view, preserving their label order. */
export function filterJobs(jobs: readonly Job[], view: ListView): Job[] {
  switch (view) {
    case "all":
      return [...jobs];
    case "inbox":
      return jobs.filter(needsReview);
    case "milestones":
      return jobs.filter(isMilestone);
  }
}

/** Counts of jobs for the list filter tabs. */
export function viewCounts(jobs: readonly Job[]): Record<ListView, number> {
  let inbox = 0;
  let milestones = 0;
  for (const job of jobs) {
    if (isMilestone(job)) {
      milestones += 1;
    } else if (needsReview(job)) {
      inbox += 1;
    }
  }
  return { all: jobs.length, inbox, milestones };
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

/** Label for the primary submit button based on how many models are checked. */
export function submitLabel(selectedCount: number): string {
  return selectedCount > 1 ? `${selectedCount} モデルで作る` : "作る";
}
