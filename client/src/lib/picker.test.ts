// @vitest-environment node
import { describe, expect, it } from "vitest";

import type { Label } from "./api";
import { assetsQuery, otherLabels } from "./picker";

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
});
