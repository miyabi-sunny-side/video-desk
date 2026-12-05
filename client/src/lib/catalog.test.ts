import { describe, expect, it } from "vitest";
import {
  avoidModelHits,
  categoryLabel,
  collectTags,
  filterAssets,
  filterRefmods,
  filterVideos,
  formatDurationMs,
  parseTagsInput,
  roleLabel,
} from "./catalog";
import type { Asset, CatalogVideo, RefmodItem } from "./api";

describe("catalog helpers", () => {
  it("parses and deduplicates tags with comma or Japanese comma", () => {
    expect(parseTagsInput("ターン, 全身、ターン,  360度 ")).toEqual([
      "ターン",
      "全身",
      "360度",
    ]);
    expect(parseTagsInput("  ")).toEqual([]);
  });

  it("formats duration and labels", () => {
    expect(formatDurationMs(5167)).toBe("5.2s");
    expect(formatDurationMs(12400)).toBe("12s");
    expect(formatDurationMs(0)).toBe("");
    expect(categoryLabel("dance")).toBe("ダンス");
    expect(roleLabel("reference")).toBe("参照動画");
    expect(roleLabel("depth")).toBe("Depth");
    expect(roleLabel("pose")).toBe("DWPose");
  });

  it("filters videos by role, category, tag, and query and detects avoid_models", () => {
    const v1: CatalogVideo = {
      id: "0123456789abcdef",
      file: "0123456789abcdef.mp4",
      thumb: "0123456789abcdef.thumb.jpg",
      name: "spin_turn",
      role: "reference",
      category: "dance",
      tags: ["ターン", "全身"],
      note: "全身画角推奨",
      width: 864,
      height: 480,
      frame_count: 124,
      duration_ms: 5167,
      created_unix: 100,
    };
    const v2: CatalogVideo = {
      id: "fedcba9876543210",
      file: "fedcba9876543210.mp4",
      thumb: "fedcba9876543210.thumb.jpg",
      name: "depth_walk",
      role: "depth",
      category: "motion",
      tags: ["歩き"],
      recommended_strength: 0.9,
      avoid_models: ["Singularity V2"],
      width: 864,
      height: 480,
      frame_count: 120,
      duration_ms: 5000,
      created_unix: 200,
    };
    expect(
      filterVideos([v1, v2], {
        role: "depth",
        category: "",
        tag: "",
        query: "",
      }),
    ).toEqual([v2]);
    expect(
      filterVideos([v1, v2], {
        role: "",
        category: "dance",
        tag: "ターン",
        query: "",
      }),
    ).toEqual([v1]);
    expect(
      filterVideos([v1, v2], {
        role: "",
        category: "",
        tag: "",
        query: "全身画角",
      }),
    ).toEqual([v1]);
    expect(collectTags([v1, v2]).map((t) => t.tag)).toContain("ターン");
    expect(avoidModelHits(v2, ["Tri-PRISM", "Singularity V2"])).toEqual([
      "Singularity V2",
    ]);
  });

  it("filters assets and refmods by category, tag, and query", () => {
    const a: Asset = {
      id: "0123456789abcdef",
      file: "0123456789abcdef.png",
      name: "hero.png",
      width: 512,
      height: 512,
      labels: ["default"],
      category: "pose",
      tags: ["立ち姿"],
      note: "正面",
      created_unix: 10,
    };
    expect(
      filterAssets([a], { category: "pose", tag: "立ち姿", query: "正面" }),
    ).toEqual([a]);
    const r: RefmodItem = {
      name: "moca",
      dir: "",
      kind: "bundle",
      tokens: 1200,
      members: 4,
      resolution: 1024,
      description: "short hair",
      assets: [],
      category: "composition",
      tags: ["キャラ"],
      can_manage: true,
      can_overwrite: true,
      can_decode: true,
      updated_unix: 10,
    };
    expect(
      filterRefmods([r], {
        category: "composition",
        tag: "キャラ",
        query: "short",
      }),
    ).toEqual([r]);
  });
});
