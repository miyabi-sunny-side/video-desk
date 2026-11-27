// @vitest-environment node
import { describe, expect, it } from "vitest";

import {
  blank,
  called,
  refRow,
  reordered,
  sent,
  shownRows,
  tidied,
} from "./steps";
import type { Pick } from "./view";

const hat: Pick = { kind: "depot", source: "comfyui", path: "hat.png" };
const sea: Pick = { kind: "depot", source: "comfyui", path: "sea.png" };
const row = (instruction: string, refs: Pick[] = []) => ({
  instruction,
  refs,
});
/** A form of a still: its first row, and the steps after it. */
const form = (first: string, ...steps: ReturnType<typeof row>[]) => ({
  instruction: first,
  refs: [] as Pick[],
  steps,
});
const words = (rows: { instruction: string }[]) =>
  rows.map((one) => one.instruction);

describe("the rows of a still", () => {
  it("end in one empty row once the last says something", () => {
    expect(words(shownRows(form(""), 8))).toEqual([""]);
    expect(words(shownRows(form("白くする"), 8))).toEqual(["白くする", ""]);
    expect(
      words(shownRows(form("白くする", row("帽子をかぶせる")), 8)),
    ).toEqual(["白くする", "帽子をかぶせる", ""]);
    // an empty last row is the one: no other grows after it
    expect(words(shownRows(form("白くする", row("")), 8))).toEqual([
      "白くする",
      "",
    ]);
    // pictures alone grow no row
    expect(words(shownRows(form("白くする", row("", [hat])), 8))).toEqual([
      "白くする",
      "",
    ]);
  });

  it("grow no more once as many as a still takes are there", () => {
    const full = form("1", row("2"), row("3"));
    expect(shownRows(full, 3)).toHaveLength(3);
    expect(shownRows(full, 4)).toHaveLength(4);
  });

  it("keep a row that says nothing only at the end", () => {
    expect(words(tidied([row("2"), row(""), row("4")]))).toEqual(["2", "4"]);
    expect(words(tidied([row("2"), row(""), row("")]))).toEqual(["2", ""]);
    // a row of pictures alone is no empty row
    expect(tidied([row("", [hat]), row("3")])).toEqual([
      row("", [hat]),
      row("3"),
    ]);
    expect(blank(row(" "))).toBe(true);
    expect(blank(row("", [hat]))).toBe(false);
  });

  it("change places with their reference pictures", () => {
    const three = { ...form("1", row("2", [sea]), row("3")), refs: [hat] };
    expect(reordered(three, 1, 0)).toEqual({
      instruction: "2",
      refs: [sea],
      steps: [row("1", [hat]), row("3")],
    });
    expect(reordered(three, 0, 2)).toEqual({
      instruction: "2",
      refs: [sea],
      steps: [row("3"), row("1", [hat])],
    });
    // beyond the rows nothing moves
    expect(reordered(three, 2, 3)).toEqual({
      instruction: "1",
      refs: [hat],
      steps: [row("2", [sea]), row("3")],
    });
  });

  it("are sent without those that say nothing and bring no picture", () => {
    expect(words(sent(form("1", row(""), row("3"), row(""))))).toEqual([
      "1",
      "3",
    ]);
    expect(sent(form("", row("2", [hat])))).toEqual([row("2", [hat])]);
    expect(sent(form("1", row("", [hat])))).toEqual([row("1"), row("", [hat])]);
    // nothing at all: the first row, which the desk refuses for its missing words
    expect(sent(form("", row("")))).toEqual([row("")]);
  });

  it("take a picture sent to the reference pictures into the last row that says something", () => {
    expect(refRow(form(""))).toBe(0);
    expect(refRow(form("1"))).toBe(0);
    expect(refRow(form("1", row("2"), row("")))).toBe(1);
    expect(refRow(form("1", row(""), row("3", [hat])))).toBe(2);
    expect(refRow(form("", row("", [hat])))).toBe(0);
  });
});

describe("the words of a phrase called up on a row", () => {
  it("go into the row while it says nothing, and keep its pictures", () => {
    const into = called(form("白くする", row("", [hat])), 1, "影を消す", 8);
    expect(into?.at).toBe(1);
    expect(words(into!.rows.steps)).toEqual(["影を消す"]);
    expect(into!.rows.steps[0].refs).toEqual([hat]);
    expect(called(form(""), 0, "影を消す", 8)?.rows.instruction).toBe(
      "影を消す",
    );
    // the empty row at the end, which the form only shows, becomes one of its steps
    const last = called(form("白くする"), 1, "影を消す", 8);
    expect(last?.at).toBe(1);
    expect(words(last!.rows.steps)).toEqual(["影を消す"]);
  });

  it("go into a new row just below one that says something, which keeps what it said", () => {
    const below = called(
      form("白くする", row("帽子をかぶせる", [hat]), row("背景を夜にする")),
      1,
      "影を消す",
      8,
    );
    expect(below?.at).toBe(2);
    expect(below?.rows.instruction).toBe("白くする");
    expect(words(below!.rows.steps)).toEqual([
      "帽子をかぶせる",
      "影を消す",
      "背景を夜にする",
    ]);
    expect(below!.rows.steps.map((one) => one.refs)).toEqual([[hat], [], []]);
    expect(called(form("白くする"), 0, "影を消す", 8)?.at).toBe(1);
  });

  it("find no room below a row once as many rows as a still takes are there", () => {
    const full = form("一", row("二"), row("三"));
    expect(called(full, 1, "影を消す", 3)).toBeNull();
    // a row that says nothing still takes them
    expect(called(form("一", row(""), row("三")), 1, "影を消す", 3)?.at).toBe(
      1,
    );
  });
});
