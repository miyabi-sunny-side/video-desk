// @vitest-environment node
import { describe, expect, it } from "vitest";

import type { Export, Info, Label } from "./api";
import {
  exportBlock,
  exportLine,
  exportRefusal,
  exportRunning,
} from "./export";

const info = (patch: Partial<Info> = {}): Info => ({
  seconds: [3, 5, 8],
  default_seconds: 5,
  max_refs: 9,
  fps: 24,
  ffmpeg: true,
  models: [],
  default_model: "",
  image_models: [],
  default_image_model: null,
  max_still_pictures: 8,
  max_steps: 8,
  max_takes: 8,
  video_megapixels: 0.4,
  upscale: false,
  version: "0.1.20",
  ...patch,
});

const label = (videos: number): Label => ({
  id: "study",
  name: "解説",
  jobs: videos + 1,
  videos,
});

const exported = (patch: Partial<Export> = {}): Export => ({
  phase: "joining",
  videos: 3,
  started_unix: 1000,
  download: null,
  filename: null,
  failure: null,
  ...patch,
});

describe("exportBlock", () => {
  it("lets a label with finished videos be written when the server can", () => {
    expect(exportBlock(info(), label(2))).toBeNull();
  });

  it("names what is missing: ffmpeg before the videos", () => {
    const noFfmpeg = exportBlock(info({ ffmpeg: false }), label(0));
    const noVideos = exportBlock(info(), label(0));
    expect(noFfmpeg).toContain("ffmpeg");
    expect(noVideos).toContain("動画");
    expect(noFfmpeg).not.toBe(noVideos);
  });

  it("does not guess before the server said what it can do", () => {
    expect(exportBlock(null, label(2))).toBeNull();
  });
});

describe("exportRunning", () => {
  it("holds while the videos are joined", () => {
    expect(exportRunning(exported({ phase: "joining" }))).toBe(true);
    expect(exportRunning(exported({ phase: "done" }))).toBe(false);
    expect(exportRunning(exported({ phase: "failed" }))).toBe(false);
    expect(exportRunning(null)).toBe(false);
  });
});

describe("exportLine", () => {
  it("says how many videos are being joined", () => {
    const line = exportLine(exported({ phase: "joining", videos: 3 }));
    expect(line.tone).toBe("busy");
    expect(line.text).toContain("3 本");
  });

  it("tells the end apart from the joining", () => {
    const joining = exportLine(exported({ phase: "joining" }));
    const done = exportLine(exported({ phase: "done" }));
    expect(done.tone).toBe("done");
    expect(done.text).not.toBe(joining.text);
  });

  it("says at which step a failure happened", () => {
    const stages = ["join", "changed"] as const;
    const lines = stages.map((at) =>
      exportLine(exported({ phase: "failed", failure: { at, message: "x" } })),
    );
    expect(lines.every((line) => line.tone === "danger")).toBe(true);
    expect(new Set(lines.map((line) => line.text)).size).toBe(stages.length);
  });
});

describe("exportRefusal", () => {
  it("says the same as the menu does for what the server refuses", () => {
    expect(exportRefusal("no_videos", "")).toBe(exportBlock(info(), label(0)));
    expect(exportRefusal("no_ffmpeg", "")).toBe(
      exportBlock(info({ ffmpeg: false }), label(1)),
    );
  });

  it("passes on what it does not know", () => {
    expect(exportRefusal("storage", "disk full")).toBe("disk full");
  });
});
