import type { Info } from "./api";

export const UPSCALE_STORAGE_KEY = "video-desk:upscale-settings";

export interface UpscaleSelection {
  rough: string | null;
  cut: string | null;
}

export function loadUpscaleSelection(): UpscaleSelection {
  try {
    const raw = window.localStorage.getItem(UPSCALE_STORAGE_KEY);
    if (!raw) {
      return { rough: null, cut: null };
    }
    const parsed = JSON.parse(raw) as Partial<UpscaleSelection>;
    return {
      rough: typeof parsed.rough === "string" ? parsed.rough : null,
      cut: typeof parsed.cut === "string" ? parsed.cut : null,
    };
  } catch {
    return { rough: null, cut: null };
  }
}

export function saveUpscaleSelection(selection: UpscaleSelection): void {
  try {
    if (selection.rough === null && selection.cut === null) {
      window.localStorage.removeItem(UPSCALE_STORAGE_KEY);
    } else {
      window.localStorage.setItem(
        UPSCALE_STORAGE_KEY,
        JSON.stringify(selection),
      );
    }
  } catch {
    // Best-effort persistence (private mode may reject storage writes).
  }
}

export function resolveUpscaleSelection(
  stored: UpscaleSelection,
  info:
    | Pick<
        Info,
        "upscale_presets" | "default_rough_upscale" | "default_cut_upscale"
      >
    | null
    | undefined,
): UpscaleSelection {
  const presets = info?.upscale_presets ?? [];
  if (presets.length === 0) {
    return { rough: null, cut: null };
  }
  const valid = new Set(presets.map((preset) => preset.name));
  const first = presets[0].name;
  const pick = (saved: string | null, fallback: string | null | undefined) => {
    if (saved !== null && valid.has(saved)) {
      return saved;
    }
    if (fallback && valid.has(fallback)) {
      return fallback;
    }
    return first;
  };
  return {
    rough: pick(stored.rough, info?.default_rough_upscale),
    cut: pick(stored.cut, info?.default_cut_upscale),
  };
}
