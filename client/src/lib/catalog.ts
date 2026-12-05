import type {
  Asset,
  CatalogCategory,
  CatalogVideo,
  CatalogVideoRole,
  RefmodItem,
} from "./api";

export type CatalogTab = "videos" | "assets" | "refmods";

export const CATALOG_CATEGORIES: { id: CatalogCategory; label: string }[] = [
  { id: "", label: "すべて" },
  { id: "motion", label: "モーション" },
  { id: "dance", label: "ダンス" },
  { id: "pose", label: "ポーズ" },
  { id: "composition", label: "構図" },
  { id: "camera", label: "カメラ" },
  { id: "other", label: "その他" },
];

export const VIDEO_ROLES: { id: CatalogVideoRole | ""; label: string }[] = [
  { id: "", label: "すべての種別" },
  { id: "reference", label: "参照動画 (<Video>)" },
  { id: "depth", label: "Depth (制御)" },
  { id: "pose", label: "DWPose (制御)" },
];

export function categoryLabel(category?: string): string {
  if (!category) return "";
  return CATALOG_CATEGORIES.find((c) => c.id === category)?.label ?? category;
}

export function roleLabel(role: CatalogVideoRole): string {
  switch (role) {
    case "reference":
      return "参照動画";
    case "depth":
      return "Depth";
    case "pose":
      return "DWPose";
  }
}

export function formatDurationMs(ms?: number | null): string {
  if (!ms || ms <= 0) return "";
  const secs = ms / 1000;
  return `${secs >= 10 ? secs.toFixed(0) : secs.toFixed(1)}s`;
}

export function parseTagsInput(raw: string): string[] {
  const out: string[] = [];
  for (const part of raw.split(/[,、]/)) {
    const trimmed = part.trim();
    if (!trimmed) continue;
    if (
      !out.some((existing) => existing.toLowerCase() === trimmed.toLowerCase())
    ) {
      out.push(trimmed);
    }
  }
  return out;
}

export function formatTagsInput(tags?: string[]): string {
  return (tags ?? []).join(", ");
}

export function collectTags(
  items: { tags?: string[] }[],
): { tag: string; count: number }[] {
  const counts = new Map<string, number>();
  for (const item of items) {
    for (const tag of item.tags ?? []) {
      counts.set(tag, (counts.get(tag) ?? 0) + 1);
    }
  }
  return [...counts.entries()]
    .map(([tag, count]) => ({ tag, count }))
    .sort((a, b) => b.count - a.count || a.tag.localeCompare(b.tag, "ja"));
}

export function matchesCatalogFilter(
  item: { name: string; category?: string; tags?: string[]; note?: string },
  filter: { category: string; tag: string; query: string },
): boolean {
  if (filter.category && (item.category ?? "") !== filter.category) {
    return false;
  }
  if (
    filter.tag &&
    !(item.tags ?? []).some((t) => t.toLowerCase() === filter.tag.toLowerCase())
  ) {
    return false;
  }
  const q = filter.query.trim().toLowerCase();
  if (q) {
    const hit =
      item.name.toLowerCase().includes(q) ||
      (item.category ?? "").toLowerCase().includes(q) ||
      categoryLabel(item.category).toLowerCase().includes(q) ||
      (item.note ?? "").toLowerCase().includes(q) ||
      (item.tags ?? []).some((t) => t.toLowerCase().includes(q));
    if (!hit) return false;
  }
  return true;
}

export function filterVideos(
  videos: CatalogVideo[],
  filter: {
    role: CatalogVideoRole | "";
    category: string;
    tag: string;
    query: string;
  },
): CatalogVideo[] {
  return videos.filter(
    (v) =>
      (!filter.role || v.role === filter.role) &&
      matchesCatalogFilter(v, filter),
  );
}

export function filterAssets(
  assets: Asset[],
  filter: { category: string; tag: string; query: string },
): Asset[] {
  return assets.filter((a) => matchesCatalogFilter(a, filter));
}

export function filterRefmods(
  items: RefmodItem[],
  filter: { category: string; tag: string; query: string },
): RefmodItem[] {
  return items.filter((r) =>
    matchesCatalogFilter(
      {
        name: r.name,
        category: r.category,
        tags: r.tags,
        note: r.description,
      },
      filter,
    ),
  );
}

/** Returns conflicting model names when a video marks any selected model to avoid. */
export function avoidModelHits(
  video: Pick<CatalogVideo, "avoid_models">,
  selectedModels: readonly string[],
): string[] {
  const avoid = video.avoid_models ?? [];
  if (avoid.length === 0 || selectedModels.length === 0) return [];
  return selectedModels.filter((m) =>
    avoid.some((a) => a.toLowerCase() === m.toLowerCase()),
  );
}
