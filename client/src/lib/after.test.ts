// @vitest-environment node
import { describe, expect, it } from "vitest";

import type { Template } from "./api";
import {
  choiceName,
  choose,
  present,
  rows,
  stepped,
  templatesOrder,
  unchoose,
  unregistrable,
} from "./after";

const template = (id: string, fields: Partial<Template> = {}): Template => ({
  id,
  name: `名前 ${id}`,
  prompt: "Make it white.",
  model: "画像 A",
  offered: true,
  refs: [],
  ...fields,
});

describe("the flow of templates on the window of post-processing", () => {
  it("has a row for each template chosen, and an empty one under them up to the most", () => {
    expect(rows([], 3)).toEqual([null]);
    expect(rows(["a", "b"], 3)).toEqual(["a", "b", null]);
    expect(rows(["a", "b", "a"], 3)).toEqual(["a", "b", "a"]);
  });

  it("grows a row when the empty one is chosen in, and changes or drops one that was chosen", () => {
    expect(choose([], 0, "a", 3)).toEqual(["a"]);
    expect(choose(["a"], 1, "a", 3)).toEqual(["a", "a"]);
    expect(choose(["a", "b"], 0, "c", 3)).toEqual(["c", "b"]);
    expect(choose(["a", "b", "c"], 3, "d", 3)).toEqual(["a", "b", "c"]);
    expect(unchoose(["a", "b", "c"], 1)).toEqual(["a", "c"]);
    expect(unchoose(["a"], 0)).toEqual([]);
  });

  it("leaves out a template that is no longer kept", () => {
    const kept = [template("a"), template("c")];
    expect(present(["a", "b", "c", "b"], kept)).toEqual(["a", "c"]);
  });

  it("counts the takes up and down within 1 and the most", () => {
    expect(stepped(1, 1, 8)).toBe(2);
    expect(stepped(1, -1, 8)).toBe(1);
    expect(stepped(8, 1, 8)).toBe(8);
    expect(stepped(3, -1, 8)).toBe(2);
  });

  it("names a template by its name and its model, and one whose model is gone says so", () => {
    expect(choiceName(template("a"))).toBe("名前 a — 画像 A");
    expect(choiceName(template("a", { offered: false, model: "古い" }))).toBe(
      "名前 a — 古い（今は選べないモデル）",
    );
    expect(choiceName(template("a", { offered: false, model: null }))).toBe(
      "名前 a（今は選べないモデル）",
    );
  });

  it("is registered once a template is chosen, and not while it is sent", () => {
    expect(unregistrable([], false)).toBe("調整テンプレートを選んでください");
    expect(unregistrable(["a"], true)).toBe("送っています");
    expect(unregistrable(["a"], false)).toBeNull();
  });

  it("orders a still of the frame, the templates in their order, how many takes and the label", () => {
    const frame = new File(["png"], "job-1-012.png", { type: "image/png" });
    const form = templatesOrder(frame, ["b", "a", "b"], 2, "label-3");
    expect([...form.keys()]).toEqual([
      "kind",
      "label",
      "base",
      "templates",
      "templates",
      "templates",
      "takes",
    ]);
    expect(form.get("kind")).toBe("still");
    expect(form.get("label")).toBe("label-3");
    expect((form.get("base") as File).name).toBe("job-1-012.png");
    expect(form.getAll("templates")).toEqual(["b", "a", "b"]);
    expect(form.get("takes")).toBe("2");
  });
});
