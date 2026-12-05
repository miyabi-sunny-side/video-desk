import type { Job, Phase } from "./api";

export const SHELF_COLLAPSED_KEY = "video-desk:shelf-collapsed";

const ACTIVE_PHASES = new Set<Phase>([
  "queued",
  "writing",
  "waiting",
  "generating",
]);

function defaultStorage(): Storage | null {
  try {
    return typeof window !== "undefined" ? window.localStorage : null;
  } catch {
    return null;
  }
}

/** Loads whether the left shelf column is collapsed from localStorage. */
export function loadShelfCollapsed(storage?: Storage): boolean {
  try {
    const store = storage ?? defaultStorage();
    const raw = store?.getItem(SHELF_COLLAPSED_KEY);
    return raw === "1" || raw === "true";
  } catch {
    return false;
  }
}

/** Persists whether the left shelf column is collapsed in localStorage. */
export function saveShelfCollapsed(
  collapsed: boolean,
  storage?: Storage,
): void {
  try {
    const store = storage ?? defaultStorage();
    if (!store) {
      return;
    }
    if (collapsed) {
      store.setItem(SHELF_COLLAPSED_KEY, "1");
    } else {
      store.removeItem(SHELF_COLLAPSED_KEY);
    }
  } catch {
    // Ignore storage write failures (private browsing / disabled storage).
  }
}

/** Counts jobs currently generating or queued across the visible list and server hold state. */
export function activeMakingCount(
  jobs: readonly Job[] | null,
  holdMaking = 0,
): number {
  let inList = 0;
  if (jobs) {
    for (const job of jobs) {
      const active =
        ACTIVE_PHASES.has(job.phase) ||
        job.takes.some((take) => ACTIVE_PHASES.has(take.phase));
      if (active) {
        inList += 1;
      }
    }
  }
  return Math.max(inList, Math.max(0, holdMaking));
}
