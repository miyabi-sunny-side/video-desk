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
  depot: true,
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
  r18: false,
  jobs: videos + 1,
  videos,
  depot_mark: null,
  depot_rename: null,
});

const exported = (patch: Partial<Export> = {}): Export => ({
  phase: "joining",
  videos: 3,
  started_unix: 1000,
  page: null,
  failure: null,
  ...patch,
});

describe("exportBlock", () => {
  it("lets a label with finished videos be written when the server can", () => {
    expect(exportBlock(info(), label(2))).toBeNull();
  });

  it("names what is missing: the depot before ffmpeg, the setup before the videos", () => {
    const noDepot = exportBlock(
      info({ depot: false, ffmpeg: false }),
      label(0),
    );
    const noFfmpeg = exportBlock(info({ ffmpeg: false }), label(0));
    const noVideos = exportBlock(info(), label(0));
    expect(noDepot).toContain("depot");
    expect(noFfmpeg).toContain("ffmpeg");
    expect(noVideos).toContain("動画");
    expect(new Set([noDepot, noFfmpeg, noVideos]).size).toBe(3);
  });

  it("does not guess before the server said what it can do", () => {
    expect(exportBlock(null, label(2))).toBeNull();
  });
});

describe("exportRunning", () => {
  it("holds while the videos are joined and sent", () => {
    expect(exportRunning(exported({ phase: "joining" }))).toBe(true);
    expect(exportRunning(exported({ phase: "sending" }))).toBe(true);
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

  it("tells the sending apart from the joining, and the end from both", () => {
    const joining = exportLine(exported({ phase: "joining" }));
    const sending = exportLine(exported({ phase: "sending" }));
    const done = exportLine(exported({ phase: "done" }));
    expect(sending.tone).toBe("busy");
    expect(done.tone).toBe("done");
    expect(new Set([joining.text, sending.text, done.text]).size).toBe(3);
  });

  it("says at which step a failure happened", () => {
    const stages = ["join", "changed", "label", "upload"] as const;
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
    expect(exportRefusal("no_depot", "")).toBe(
      exportBlock(info({ depot: false }), label(1)),
    );
    expect(exportRefusal("no_ffmpeg", "")).toBe(
      exportBlock(info({ ffmpeg: false }), label(1)),
    );
  });

  it("passes on what it does not know", () => {
    expect(exportRefusal("storage", "disk full")).toBe("disk full");
  });
});
