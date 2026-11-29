import { describe, expect, it } from "vitest";

import type { Label } from "./api";
import {
  DEFAULT_LABEL,
  currentLabel,
  dropLabelIds,
  labelProblem,
  hiddenTabs,
  menuPlace,
  stepLabelIds,
  stepTab,
} from "./labels";

const label = (id: string, patch: Partial<Label> = {}): Label => ({
  id,
  name: id,
  jobs: 0,
  videos: 0,
  ...patch,
});

describe("currentLabel", () => {
  const labels = [label(DEFAULT_LABEL), label("a"), label("b")];

  it("keeps the tab that was chosen while its label is there", () => {
    expect(currentLabel(labels, "b")).toBe("b");
    expect(currentLabel(labels, DEFAULT_LABEL)).toBe(DEFAULT_LABEL);
  });

  it("falls back to the default label when the chosen one is gone", () => {
    expect(currentLabel(labels, "gone")).toBe(DEFAULT_LABEL);
    expect(currentLabel([], "a")).toBe(DEFAULT_LABEL);
  });
});

describe("stepTab", () => {
  it("moves along the tabs and around the ends", () => {
    expect(stepTab(0, 3, "ArrowRight")).toBe(1);
    expect(stepTab(2, 3, "ArrowRight")).toBe(0);
    expect(stepTab(0, 3, "ArrowLeft")).toBe(2);
    expect(stepTab(1, 3, "Home")).toBe(0);
    expect(stepTab(1, 3, "End")).toBe(2);
  });

  it("leaves other keys alone", () => {
    expect(stepTab(1, 3, "Enter")).toBeNull();
    expect(stepTab(1, 3, "a")).toBeNull();
    expect(stepTab(0, 0, "ArrowRight")).toBeNull();
  });
});

describe("menuPlace", () => {
  const view = { width: 320, height: 600 };

  it("opens where it was asked to when there is room", () => {
    expect(
      menuPlace({ x: 40, y: 48 }, { width: 180, height: 120 }, view),
    ).toEqual({ left: 40, top: 48 });
  });

  it("stays inside the window", () => {
    expect(
      menuPlace({ x: 300, y: 48 }, { width: 180, height: 120 }, view),
    ).toEqual({ left: 132, top: 48 });
    expect(
      menuPlace({ x: -20, y: 590 }, { width: 180, height: 120 }, view),
    ).toEqual({ left: 8, top: 472 });
    expect(
      menuPlace({ x: 0, y: 0 }, { width: 400, height: 700 }, view),
    ).toEqual({ left: 8, top: 8 });
  });
});

describe("labelProblem", () => {
  it("says what to do about a refused label", () => {
    expect(labelProblem("name_empty", "")).toBe("名前を入れてください");
    expect(labelProblem("name_too_long", "")).toBe(
      "名前は 24 文字までにしてください",
    );
    expect(labelProblem("name_taken", "")).toBe("同じ名前のラベルがあります");
    expect(labelProblem("not_empty", "")).toBe(
      "動画が残っているラベルは消せません",
    );
    expect(labelProblem("no_such_label", "")).toBe(
      "そのラベルはもうありません",
    );
  });

  it("passes on what it does not know", () => {
    expect(labelProblem("storage", "disk full")).toBe("disk full");
  });
});

describe("hiddenTabs", () => {
  it("says on which sides tabs are out of sight", () => {
    expect(hiddenTabs(0, 200, 200)).toEqual({ before: false, after: false });
    expect(hiddenTabs(0, 200, 500)).toEqual({ before: false, after: true });
    expect(hiddenTabs(120, 200, 500)).toEqual({ before: true, after: true });
    expect(hiddenTabs(300, 200, 500)).toEqual({ before: true, after: false });
  });

  it("does not take a fraction of a pixel for a tab", () => {
    expect(hiddenTabs(0.4, 200, 200.6)).toEqual({
      before: false,
      after: false,
    });
  });
});

describe("label ordering helpers", () => {
  it("moves a label to the before/after edge of another tab and ignores no-ops", () => {
    const ids = ["default", "work", "extra"];
    expect(dropLabelIds(ids, "extra", "default", "before")).toEqual([
      "extra",
      "default",
      "work",
    ]);
    expect(dropLabelIds(ids, "default", "work", "after")).toEqual([
      "work",
      "default",
      "extra",
    ]);
    expect(dropLabelIds(ids, "default", "work", "before")).toBeNull();
    expect(dropLabelIds(ids, "work", "work", "before")).toBeNull();
    expect(dropLabelIds(ids, "missing", "work", "before")).toBeNull();
  });

  it("steps a label one slot left or right and returns null at boundaries", () => {
    const ids = ["default", "work", "extra"];
    expect(stepLabelIds(ids, "work", -1)).toEqual(["work", "default", "extra"]);
    expect(stepLabelIds(ids, "work", 1)).toEqual(["default", "extra", "work"]);
    expect(stepLabelIds(ids, "default", -1)).toBeNull();
    expect(stepLabelIds(ids, "extra", 1)).toBeNull();
    expect(stepLabelIds(ids, "missing", 1)).toBeNull();
  });
});
