// @vitest-environment node
import { describe, expect, it } from "vitest";

import { Refused, type DeskFinal, type Label } from "./api";
import {
  assetsQuery,
  characterFit,
  deskPage,
  deskTrouble,
  finalName,
  madeName,
  moreFinals,
  otherLabels,
  stockTabs,
} from "./picker";

const label = (id: string): Label => ({
  id,
  name: `ラベル ${id}`,
  jobs: 0,
  videos: 0,
});

describe("otherLabels", () => {
  const labels = [label("a"), label("b"), label("c")];

  it("offers every other label in order", () => {
    expect(otherLabels(labels, "a").map((other) => other.id)).toEqual([
      "b",
      "c",
    ]);
    expect(otherLabels(labels, "b").map((other) => other.id)).toEqual([
      "a",
      "c",
    ]);
  });

  it("returns all labels when the current one is unknown", () => {
    expect(otherLabels(labels, "gone").map((other) => other.id)).toEqual([
      "a",
      "b",
      "c",
    ]);
  });

  it("offers nothing when there is no other label", () => {
    expect(otherLabels([label("a")], "a")).toEqual([]);
    expect(otherLabels([], "a")).toEqual([]);
  });
});

describe("assetsQuery", () => {
  it("lists all assets for the all tab", () => {
    expect(assetsQuery("all", "a", null)).toBe("");
    expect(assetsQuery("all", "a", "b")).toBe("");
  });

  it("lists assets tagged with the open label", () => {
    expect(assetsQuery("same", "a b", null)).toBe("?label=a+b");
  });

  it("lists assets tagged with another chosen label", () => {
    expect(assetsQuery("other", "a", "b")).toBe("?label=b");
  });

  it("lists nothing for another label while none is chosen", () => {
    expect(assetsQuery("other", "a", null)).toBeNull();
  });

  it("lists nothing from the library under the tabs of image-desk", () => {
    expect(assetsQuery("finals", "a", "b")).toBeNull();
    expect(assetsQuery("characters", "a", "b")).toBeNull();
  });
});

describe("stockTabs", () => {
  const names = (refs: boolean, imageDesk: boolean) =>
    stockTabs(refs, imageDesk).map((tab) => `${tab.id}:${tab.name}`);

  it("are the three of the library for reference pictures, and none for one picture", () => {
    expect(names(true, false)).toEqual([
      "same:同ラベル",
      "other:別ラベル",
      "all:すべて",
    ]);
    expect(names(false, false)).toEqual([]);
  });

  it("add image-desk's finished pictures, and its characters where references go", () => {
    expect(names(true, true)).toEqual([
      "same:同ラベル",
      "other:別ラベル",
      "all:すべて",
      "finals:完成画像",
      "characters:キャラクター",
    ]);
    expect(names(false, true)).toEqual(["all:素材", "finals:完成画像"]);
  });
});

const final = (fields: Partial<DeskFinal>): DeskFinal => ({
  id: 1,
  kind: "gacha",
  width: 64,
  height: 64,
  model: null,
  name: null,
  created_unix: 0,
  small: "/api/image-desk/finals/1/small",
  ...fields,
});

describe("the finished pictures of image-desk", () => {
  it("are told by what made them, in the page's words", () => {
    expect(["gacha", "edit", "import", "upscale"].map(madeName)).toEqual([
      "ガチャ",
      "加工",
      "取込",
      "upscale",
    ]);
  });

  it("are named by what made them, their name or model, and their id", () => {
    expect(finalName(final({ id: 12, model: "anima-turbo" }))).toBe(
      "ガチャ anima-turbo #12",
    );
    expect(
      finalName(final({ id: 3, kind: "import", name: "harbor.png" })),
    ).toBe("取込 harbor.png #3");
    expect(finalName(final({ id: 4, kind: "edit" }))).toBe("加工 #4");
  });

  it("go on after the ones shown, each once", () => {
    const shown = [final({ id: 9 }), final({ id: 7 })];
    expect(
      moreFinals(shown, [final({ id: 7 }), final({ id: 5 })]).map((f) => f.id),
    ).toEqual([9, 7, 5]);
  });
});

describe("characterFit", () => {
  it("puts a character after the pictures there, as many as there is room for", () => {
    expect(characterFit(3, 0, 9, false)).toBe(3);
    expect(characterFit(11, 0, 9, false)).toBe(9);
    expect(characterFit(3, 7, 9, false)).toBe(2);
    expect(characterFit(3, 9, 9, false)).toBe(0);
  });

  it("puts a character in the place of the pictures there, up to the most", () => {
    expect(characterFit(3, 7, 9, true)).toBe(3);
    expect(characterFit(11, 9, 9, true)).toBe(9);
  });
});

describe("deskTrouble", () => {
  it("tells why image-desk gave nothing, by the desk's reason", () => {
    const refused = (error: string, message = "") =>
      deskTrouble(new Refused(error, message, null));
    expect(refused("image_desk_unreachable", "connection refused")).toEqual({
      text: "image-desk に接続できません",
      detail: "connection refused",
    });
    expect(refused("image_desk_odd", "no list")).toEqual({
      text: "image-desk の応答の形が違います",
      detail: "no list",
    });
    expect(refused("image_desk_failed", "unavailable")).toEqual({
      text: "image-desk がエラーを返しました",
      detail: "unavailable",
    });
    expect(refused("image_desk_outdated", "no such route")).toEqual({
      text: "image-desk が古い版で、この機能がありません",
      detail: "no such route",
    });
    expect(refused("image_desk_not_found", "no finished picture 3")).toEqual({
      text: "image-desk にその絵がありません",
      detail: "no finished picture 3",
    });
    expect(refused("image_desk_not_offered")).toEqual({
      text: "image-desk は設定されていません",
      detail: "",
    });
    expect(deskTrouble(new TypeError("Failed to fetch"))).toEqual({
      text: "video-desk に接続できません",
      detail: "Failed to fetch",
    });
  });
});

describe("deskPage", () => {
  const here = { protocol: "http:", hostname: "agent-hub.example" };

  it("opens image-desk where the settings say, from another machine as well", () => {
    expect(deskPage("http://127.0.0.1:5020", here)).toBe(
      "http://agent-hub.example:5020/",
    );
    expect(deskPage("http://localhost:5020/", here)).toBe(
      "http://agent-hub.example:5020/",
    );
    expect(deskPage("http://images.example:8080", here)).toBe(
      "http://images.example:8080/",
    );
  });

  it("is nowhere without an address, or with one that is none", () => {
    expect(deskPage(null, here)).toBeNull();
    expect(deskPage(undefined, here)).toBeNull();
    expect(deskPage("not a url", here)).toBeNull();
  });
});
