import { afterEach, describe, expect, it } from "vitest";

import {
  loadUpscaleSelection,
  resolveUpscaleSelection,
  saveUpscaleSelection,
  UPSCALE_STORAGE_KEY,
} from "./upscaleSettings";

const INFO_WITH_PRESETS = {
  upscale_presets: [
    { name: "SeedVR2(FP16) 3B", kind: "seedvr2" as const },
    { name: "SeedVR2(FP16) 7B lab", kind: "seedvr2" as const },
    { name: "SPAN 2x", kind: "model" as const },
  ],
  default_rough_upscale: "SeedVR2(FP16) 3B",
  default_cut_upscale: "SeedVR2(FP16) 7B lab",
};

describe("upscaleSettings", () => {
  afterEach(() => {
    window.localStorage.clear();
  });

  it("loads empty defaults when nothing is stored and round-trips saved selections", () => {
    expect(loadUpscaleSelection()).toEqual({ rough: null, cut: null });
    saveUpscaleSelection({
      rough: "SeedVR2(FP16) 3B",
      cut: "SeedVR2(FP16) 7B lab",
    });
    expect(window.localStorage.getItem(UPSCALE_STORAGE_KEY)).toBeTruthy();
    expect(loadUpscaleSelection()).toEqual({
      rough: "SeedVR2(FP16) 3B",
      cut: "SeedVR2(FP16) 7B lab",
    });
  });

  it("ignores corrupt localStorage JSON cleanly", () => {
    window.localStorage.setItem(UPSCALE_STORAGE_KEY, "{not-json");
    expect(loadUpscaleSelection()).toEqual({ rough: null, cut: null });
  });

  it("resolves server defaults, preserves valid user choices, and drops removed presets", () => {
    expect(resolveUpscaleSelection({ rough: null, cut: null }, null)).toEqual({
      rough: null,
      cut: null,
    });
    expect(
      resolveUpscaleSelection(
        { rough: null, cut: null },
        {
          upscale_presets: [],
          default_rough_upscale: null,
          default_cut_upscale: null,
        },
      ),
    ).toEqual({ rough: null, cut: null });

    // Falls back to server defaults when nothing saved
    expect(
      resolveUpscaleSelection({ rough: null, cut: null }, INFO_WITH_PRESETS),
    ).toEqual({
      rough: "SeedVR2(FP16) 3B",
      cut: "SeedVR2(FP16) 7B lab",
    });

    // Preserves valid saved user selection
    expect(
      resolveUpscaleSelection(
        { rough: "SPAN 2x", cut: "SeedVR2(FP16) 3B" },
        INFO_WITH_PRESETS,
      ),
    ).toEqual({
      rough: "SPAN 2x",
      cut: "SeedVR2(FP16) 3B",
    });

    // Falls back cleanly if a saved preset was removed from desk.yaml
    expect(
      resolveUpscaleSelection(
        { rough: "消えたモデル", cut: "SPAN 2x" },
        INFO_WITH_PRESETS,
      ),
    ).toEqual({
      rough: "SeedVR2(FP16) 3B",
      cut: "SPAN 2x",
    });
  });
});
