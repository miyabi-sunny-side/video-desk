/**
 * Pure helpers for H3 Ripple ("コマ編集") anchor selection, timestamp/frame conversion,
 * and client-side span validation.
 */
import type { Job } from "./api";
import { roundTenths } from "./cue";

/** Maximum frame span between two anchors in one H3 Ripple pass (`141 - 1` at 24 fps = 5.83s). */
export const MAX_RIPPLE_ANCHOR_SPAN_FRAMES = 140;

export interface RippleStillCandidate {
  job: Job;
  /** True when this still was directly extracted from the video being edited. */
  fromSource: boolean;
  /** Captured video timestamp when directly extracted from the source video. */
  suggestedTimeSecs: number | null;
  /** Thumbnail/still URL served by the desk for preview chips. */
  thumbUrl: string;
  /** Short readable label for the chip. */
  label: string;
}

/**
 * Lists finished stills in the same label usable as H3 Ripple anchors, placing stills extracted
 * from `sourceJobId` first (newest first), followed by other recent finished stills (e.g. edited
 * via `もう 1 段補正`).
 */
export function rippleStillCandidates(
  jobs: readonly Job[],
  sourceJobId: string,
): RippleStillCandidate[] {
  const finishedStills = jobs.filter(
    (job) => job.kind === "still" && job.using !== null,
  );
  const candidates: RippleStillCandidate[] = finishedStills.map((job) => {
    const fromSource = job.source?.job_id === sourceJobId;
    const suggestedTimeSecs =
      fromSource &&
      typeof job.source?.time_secs === "number" &&
      Number.isFinite(job.source.time_secs)
        ? roundTenths(job.source.time_secs)
        : null;
    const rawLabel = (job.instruction || job.setting || "静止画").trim();
    return {
      job,
      fromSource,
      suggestedTimeSecs,
      thumbUrl: `/api/jobs/${job.id}/takes/${job.using}/still`,
      label: rawLabel.length > 26 ? `${rawLabel.slice(0, 25)}…` : rawLabel,
    };
  });
  return candidates.sort((a, b) => {
    if (a.fromSource !== b.fromSource) {
      return a.fromSource ? -1 : 1;
    }
    return b.job.created_unix - a.job.created_unix;
  });
}

/** Converts a playback timestamp in seconds into a clamped 0-based frame index at `fps`. */
export function frameForSeconds(
  secs: number,
  fps: number,
  maxSecs: number,
): number {
  const safeFps = fps > 0 ? fps : 24;
  const safeSecs = Number.isFinite(secs) ? Math.max(0, secs) : 0;
  const clamped = Math.min(Math.max(0, maxSecs), safeSecs);
  return Math.max(0, Math.round(clamped * safeFps));
}

/**
 * Validates 1..=2 anchor slots before submitting to `POST /api/jobs/{id}/takes/{n}/ripple`.
 * Returns a Japanese user-facing message on error, or `null` when ready to submit.
 */
export function validateRippleAnchors(
  anchors: ReadonlyArray<{ timeSecs: number; ready: boolean }>,
  fps: number,
): string | null {
  const active = anchors.filter((a) => a.ready);
  if (active.length === 0) {
    return "編集済みの静止画を 1 枚以上選んでください";
  }
  if (active.length > 2) {
    return "アンカーは最大 2 枚までです";
  }
  if (active.length === 2) {
    const safeFps = fps > 0 ? fps : 24;
    const f1 = Math.round(Math.max(0, active[0].timeSecs) * safeFps);
    const f2 = Math.round(Math.max(0, active[1].timeSecs) * safeFps);
    if (Math.abs(f1 - f2) > MAX_RIPPLE_ANCHOR_SPAN_FRAMES) {
      const maxSecs = (MAX_RIPPLE_ANCHOR_SPAN_FRAMES / safeFps).toFixed(1);
      return `2 枚のアンカーは ${maxSecs} 秒以内に収めてください`;
    }
  }
  return null;
}
