import { describe, expect, it } from "vitest";
import {
  MAX_REFMOD_PICTURES,
  addRefmodPictures,
  formatRefmodUpdated,
  hasJapaneseText,
  moveRefmodPicture,
  removeRefmodPicture,
  replaceRefmodPicture,
  suggestRefmodCopyName,
  type RefmodPicture,
} from "./refmod";

function assetPic(id: string, name = `${id}.png`): RefmodPicture {
  return {
    key: `asset:${id}`,
    kind: "asset",
    id,
    name,
    url: `/api/assets/${id}`,
    thumb: `/api/assets/${id}/thumb`,
  };
}

function filePic(key: string, name: string): RefmodPicture {
  return {
    key,
    kind: "file",
    file: new File(["png"], name, { type: "image/png" }),
    name,
    preview: `blob:${key}`,
  };
}

describe("refmod pure studio helpers", () => {
  it("adds, deduplicates by asset id, and respects MAX_REFMOD_PICTURES", () => {
    const start = [assetPic("0000000000000001")];
    const added = addRefmodPictures(
      start,
      [
        assetPic("0000000000000001"),
        assetPic("0000000000000002"),
        filePic("f1", "extra.png"),
      ],
      MAX_REFMOD_PICTURES,
    );
    expect(added.pictures.map((p) => p.key)).toEqual([
      "asset:0000000000000001",
      "asset:0000000000000002",
      "f1",
    ]);
    expect(added.dropped).toBe(0);

    const capped = addRefmodPictures(
      [assetPic("0000000000000001"), assetPic("0000000000000002")],
      [assetPic("0000000000000003"), assetPic("0000000000000004")],
      3,
    );
    expect(capped.pictures.map((p) => p.key)).toEqual([
      "asset:0000000000000001",
      "asset:0000000000000002",
      "asset:0000000000000003",
    ]);
    expect(capped.dropped).toBe(1);
  });

  it("replaces, removes, and reorders pictures without mutating the input", () => {
    const base = [
      assetPic("0000000000000001"),
      assetPic("0000000000000002"),
      assetPic("0000000000000003"),
    ];
    const replaced = replaceRefmodPicture(base, 1, filePic("f2", "rep.png"));
    expect(replaced.map((p) => p.key)).toEqual([
      "asset:0000000000000001",
      "f2",
      "asset:0000000000000003",
    ]);
    expect(base[1].key).toBe("asset:0000000000000002");

    const moved = moveRefmodPicture(replaced, 2, 0);
    expect(moved.map((p) => p.key)).toEqual([
      "asset:0000000000000003",
      "asset:0000000000000001",
      "f2",
    ]);
    expect(moveRefmodPicture(moved, 1, 1)).toBe(moved);

    const removed = removeRefmodPicture(moved, 1);
    expect(removed.map((p) => p.key)).toEqual(["asset:0000000000000003", "f2"]);

    const dedupReplaced = replaceRefmodPicture(
      base,
      0,
      assetPic("0000000000000003"),
    );
    expect(dedupReplaced.map((p) => p.key)).toEqual([
      "asset:0000000000000003",
      "asset:0000000000000002",
    ]);
  });

  it("suggests non-colliding copy stems and increments _vN cleanly", () => {
    expect(suggestRefmodCopyName("miyamai_moka", ["miyamai_moka"])).toBe(
      "miyamai_moka_v2",
    );
    expect(
      suggestRefmodCopyName("miyamai_moka", [
        "miyamai_moka",
        "miyamai_moka_v2",
      ]),
    ).toBe("miyamai_moka_v3");
    expect(
      suggestRefmodCopyName("desk-2/hero_v2", [
        "desk-2/hero_v2",
        "desk-2/hero_v3",
      ]),
    ).toBe("hero_v4");
    expect(
      suggestRefmodCopyName("a".repeat(64), ["a".repeat(64)]),
    ).toHaveLength(64);
  });

  it("detects Japanese text and formats updated_unix concisely", () => {
    expect(hasJapaneseText("銀髪ボブ、青い目")).toBe(true);
    expect(hasJapaneseText("2D anime girl with silver bob hair.")).toBe(false);
    expect(formatRefmodUpdated(0)).toBe("");
    expect(formatRefmodUpdated(1800000000)).toMatch(
      /^\d{4}\/\d{2}\/\d{2} \d{2}:\d{2}$/,
    );
  });
});
