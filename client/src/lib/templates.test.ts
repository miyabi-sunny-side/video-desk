// @vitest-environment node
import { describe, expect, it } from "vitest";

import type { Job, Take } from "./api";
import { Refused } from "./api";
import {
  firstName,
  pictureRoom,
  pictureSources,
  templateProblem,
  unsavable,
} from "./templates";

const take = (phase: Take["phase"]) => ({ n: 1, phase }) as Take;
const still = (fields: Partial<Job> = {}) =>
  ({
    kind: "still",
    pictures: { first: null, last: null, base: { file: "base.png" }, refs: [] },
    ...fields,
  }) as unknown as Job;

describe("a template", () => {
  it("is kept of a made take of a still of one step with a picture to change", () => {
    expect(unsavable(still(), take("done"))).toBeNull();
    expect(unsavable(still(), take("generating"))).toBe("出来た候補で使えます");
    expect(unsavable(still(), take("failed"))).toBe("出来た候補で使えます");
    expect(unsavable(still(), undefined)).toBe("出来た候補で使えます");
    expect(
      unsavable(
        still({ pictures: { first: null, last: null, base: null, refs: [] } }),
        take("done"),
      ),
    ).toBe("元画像のある静止画で使えます");
    expect(
      unsavable(
        still({
          steps: [{ instruction: "x", refs: [], prompt: null, gist: null }],
        }),
        take("done"),
      ),
    ).toBe("段が 1 つの静止画で使えます");
  });

  it("is first named by the head of what was asked, on one line", () => {
    expect(firstName(" 背景を\n白にする ")).toBe("背景を 白にする");
    expect(firstName("あ".repeat(30))).toBe("あ".repeat(24));
  });

  it("tells why the desk refused it", () => {
    const refused = (error: string) => new Refused(error, "refused", null);
    expect(templateProblem(refused("template_taken"))).toBe(
      "同じ名前の調整テンプレートが在ります",
    );
    expect(templateProblem(new Error("x"))).toBe(
      "できませんでした。もう一度試してください",
    );
  });
});

describe("the reference pictures of a template", () => {
  it("are as many as a still takes beside the picture it changes", () => {
    const refs = (count: number) =>
      Array.from({ length: count }, (_, n) => ({
        file: `ref${n + 1}.png`,
        width: 1,
        height: 1,
      }));
    expect(pictureRoom(refs(0), 8)).toBe(7);
    expect(pictureRoom(refs(5), 8)).toBe(2);
    expect(pictureRoom(refs(7), 8)).toBe(0);
    expect(pictureRoom(refs(9), 8)).toBe(0);
  });

  it("are sent as files, or named as the depot items they are", () => {
    const file = new File(["png"], "hat.png", { type: "image/png" });
    expect(
      pictureSources([
        { kind: "file", file, url: "blob:1" },
        { kind: "depot", source: "comfyui", path: "video/desk/a b.png" },
        { kind: "gone" },
      ]),
    ).toEqual([file, "depot:comfyui/video/desk/a b.png"]);
  });
});
