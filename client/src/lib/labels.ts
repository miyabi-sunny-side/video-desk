import type { Label } from "./api";

/** The id of the label that is always there. */
export const DEFAULT_LABEL = "default";
export const LABEL_STORAGE_KEY = "video-desk:label";

/** The tab to show: the one that was chosen, or the default label when that one is gone. */
export function currentLabel(labels: Label[], chosen: string): string {
  return labels.some((label) => label.id === chosen) ? chosen : DEFAULT_LABEL;
}

/** The tab chosen the last time the page was open. */
export function loadLabel(): string {
  try {
    return window.localStorage.getItem(LABEL_STORAGE_KEY) ?? DEFAULT_LABEL;
  } catch {
    // Storage can be unavailable (private mode).
    return DEFAULT_LABEL;
  }
}

export function saveLabel(id: string): void {
  try {
    window.localStorage.setItem(LABEL_STORAGE_KEY, id);
  } catch {
    // Remembering is best-effort.
  }
}

/** The tab a key moves the focus to, from tab `index` of `count`. `null` for other keys. */
export function stepTab(
  index: number,
  count: number,
  key: string,
): number | null {
  if (count === 0) {
    return null;
  }
  switch (key) {
    case "ArrowRight":
      return (index + 1) % count;
    case "ArrowLeft":
      return (index + count - 1) % count;
    case "Home":
      return 0;
    case "End":
      return count - 1;
    default:
      return null;
  }
}

/** On which sides of a row that moves sideways there is more than what shows. */
export function hiddenTabs(
  scrollLeft: number,
  clientWidth: number,
  scrollWidth: number,
): { before: boolean; after: boolean } {
  return {
    before: scrollLeft >= 1,
    after: scrollWidth - clientWidth - scrollLeft >= 1,
  };
}

/** The least room between a menu and the edge of the window. */
const MENU_MARGIN = 8;

/** Where a menu of `size` opens when asked for at `at`: there, moved to stay inside the window. */
export function menuPlace(
  at: { x: number; y: number },
  size: { width: number; height: number },
  view: { width: number; height: number },
): { left: number; top: number } {
  const within = (wanted: number, length: number, room: number) =>
    Math.max(MENU_MARGIN, Math.min(wanted, room - length - MENU_MARGIN));
  return {
    left: within(at.x, size.width, view.width),
    top: within(at.y, size.height, view.height),
  };
}

/** Why a change to the labels was refused, as something the user can act on. */
export function labelProblem(error: string, message: string): string {
  switch (error) {
    case "name_empty":
      return "名前を入れてください";
    case "name_too_long":
      return "名前は 24 文字までにしてください";
    case "name_taken":
      return "同じ名前のラベルがあります";
    case "not_empty":
      return "動画が残っているラベルは消せません";
    case "no_such_label":
      return "そのラベルはもうありません";
    default:
      return message;
  }
}
