// @vitest-environment node
import { describe, expect, it } from "vitest";

import type { Label } from "./api";
import { depotQuery, otherLabels } from "./picker";

const label = (id: string, r18 = false): Label => ({
  id,
  name: `ラベル ${id}`,
  r18,
  jobs: 0,
  videos: 0,
  depot_mark: null,
  depot_rename: null,
});

describe("otherLabels", () => {
  const labels = [label("a"), label("b"), label("z", true), label("y", true)];

  it("offers the other ordinary labels under an ordinary one, and no R18 label", () => {
    expect(otherLabels(labels, "a").map((other) => other.id)).toEqual(["b"]);
  });

  it("offers every other label under an R18 one, in their order", () => {
    expect(otherLabels(labels, "z").map((other) => other.id)).toEqual([
      "a",
      "b",
      "y",
    ]);
  });

  it("takes a label it does not know for an ordinary one", () => {
    expect(otherLabels(labels, "gone").map((other) => other.id)).toEqual([
      "a",
      "b",
    ]);
  });

  it("offers nothing when there is no other label", () => {
    expect(otherLabels([label("a")], "a")).toEqual([]);
    expect(otherLabels([], "a")).toEqual([]);
  });
});

describe("depotQuery", () => {
  it("lists the whole depot as before", () => {
    expect(depotQuery("depot", "a", null)).toBe("");
    expect(depotQuery("depot", "a", "b")).toBe("");
  });

  it("lists the depot's label of the open label's name, said to be asked for under it", () => {
    expect(depotQuery("same", "a b", null)).toBe("?label=a+b&from=a+b");
  });

  it("lists another label's, under the open one", () => {
    expect(depotQuery("other", "a", "b")).toBe("?label=b&from=a");
  });

  it("lists nothing for another label while none is chosen", () => {
    expect(depotQuery("other", "a", null)).toBeNull();
  });
});
