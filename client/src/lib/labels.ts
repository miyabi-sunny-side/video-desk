import type { Label } from "./api";

/** The id of the label that is always there. */
export const DEFAULT_LABEL = "default";

/** The tab to show: the one that was chosen, or the default label when that one is gone. */
export function currentLabel(labels: Label[], chosen: string): string {
  return labels.some((label) => label.id === chosen) ? chosen : DEFAULT_LABEL;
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

/** What a tab says of the depot's label its label, made R18, still owes it to make R18 too. */
export interface ZoneLine {
  text: string;
  tone: "busy" | "danger";
}

/** The depot's label a label owes, as the page names it: by its name only when the label has another one by now. */
function depotLabel(label: Label): string {
  const name = label.depot_mark?.name;
  return name === undefined || name === label.name
    ? "depot のラベル"
    : `depot のラベル「${name}」`;
}

/** What a tab says of the rename of the depot's label it still owes, once the depot failed it; `null` otherwise. */
function renameFailed(label: Label): string | null {
  return label.depot_rename?.failure != null
    ? `depot のラベル「${label.depot_rename.name}」を付け替えられていません`
    : null;
}

/** Where making the depot's label R18 stands for a label that was made R18, or else a rename of the depot's label that failed; `null` once it owes the depot nothing. */
export function zoneLine(label: Label): ZoneLine | null {
  if (!label.depot_mark) {
    const renaming = renameFailed(label);
    return renaming
      ? { text: `${renaming}。やり直しています`, tone: "danger" }
      : null;
  }
  return label.depot_mark.failure === null
    ? { text: `${depotLabel(label)}を R18 にしています`, tone: "busy" }
    : {
        text: `${depotLabel(label)}を R18 にできていません。やり直しています`,
        tone: "danger",
      };
}

/** What the tab of a label says while the depot failed to make its label R18 too, or to rename it; `null` otherwise. */
export function zoneWarning(label: Label): string | null {
  return label.depot_mark?.failure != null
    ? `${depotLabel(label)}を R18 にできていません`
    : renameFailed(label);
}

/** Moves `fromId` to the `before` or `after` side of `targetId`; returns `null` when unchanged or invalid. */
export function dropLabelIds(
  ids: readonly string[],
  fromId: string,
  targetId: string,
  edge: "before" | "after",
): string[] | null {
  if (fromId === targetId) {
    return null;
  }
  const from = ids.indexOf(fromId);
  if (from < 0 || !ids.includes(targetId)) {
    return null;
  }
  const without = ids.filter((id) => id !== fromId);
  const target = without.indexOf(targetId);
  const insertAt = edge === "before" ? target : target + 1;
  const next = [...without];
  next.splice(insertAt, 0, fromId);
  return next.every((id, idx) => id === ids[idx]) ? null : next;
}

/** Moves `id` one slot left (`-1`) or right (`1`); returns `null` at boundaries or when unknown. */
export function stepLabelIds(
  ids: readonly string[],
  id: string,
  delta: -1 | 1,
): string[] | null {
  const from = ids.indexOf(id);
  const to = from + delta;
  if (from < 0 || to < 0 || to >= ids.length) {
    return null;
  }
  const next = [...ids];
  [next[from], next[to]] = [next[to], next[from]];
  return next;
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
