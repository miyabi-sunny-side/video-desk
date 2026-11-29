// @vitest-environment node
import { describe, expect, it } from "vitest";

import {
  blank,
  refRow,
  reordered,
  sent,
  sentAt,
  shownRows,
  tidied,
} from "./steps";
import type { Pick } from "./view";

const hat: Pick = { kind: "asset", id: "0000000000000001", name: "hat.png" };
const sea: Pick = { kind: "asset", id: "0000000000000002", name: "sea.png" };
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

  it("are sent without the rows that say nothing, and their pictures with them", () => {
    expect(words(sent(form("1", row(""), row("3"), row(""))))).toEqual([
      "1",
      "3",
    ]);
    // a first row of pictures alone: the second is the first sent
    const first = { ...form(" ", row("2", [sea])), refs: [hat] };
    expect(sent(first)).toEqual([row("2", [sea])]);
    expect(sentAt(first)).toEqual([1]);
    // a last row of pictures alone: its pictures go into no other row
    expect(sent(form("1", row("", [hat])))).toEqual([row("1")]);
    // a row of pictures alone between rows that say something
    const between = form("1", row(" ", [hat]), row("3", [sea]), row(""));
    expect(sent(between)).toEqual([row("1"), row("3", [sea])]);
    expect(sentAt(between)).toEqual([0, 2]);
    // none says anything: one row that says nothing and brings no picture, which the desk
    // refuses for its missing words
    const none = { ...form("", row(" ", [sea])), refs: [hat] };
    expect(sent(none)).toEqual([row("")]);
    expect(sentAt(none)).toEqual([]);
  });

  it("take a picture sent to the reference pictures into the last row that says something", () => {
    expect(refRow(form(""))).toBe(0);
    expect(refRow(form("1"))).toBe(0);
    expect(refRow(form("1", row("2"), row("")))).toBe(1);
    expect(refRow(form("1", row(""), row("3", [hat])))).toBe(2);
    expect(refRow(form("", row("", [hat])))).toBe(0);
  });
});
