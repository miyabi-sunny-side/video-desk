// @vitest-environment node
import { describe, expect, it } from "vitest";

import { phraseName, registered } from "./phrases";

const phrase = (name: string, text: string) => ({ id: "p", name, text });

describe("a phrase", () => {
  it("is called by its name, else by the head of its words on one line", () => {
    expect(phraseName(phrase("白", "背景を白にする"))).toBe("白");
    expect(phraseName(phrase("", "背景を白にする"))).toBe("背景を白にする");
    expect(phraseName(phrase("", "一行目\n二行目"))).toBe("一行目 二行目");
    expect(phraseName(phrase("", "あ".repeat(30)))).toBe(`${"あ".repeat(24)}…`);
  });

  it("is there for words that are its own, without the space around them", () => {
    const phrases = [
      phrase("", "背景を白にする"),
      phrase("線", "線を太くする"),
    ];
    expect(registered(phrases, " 背景を白にする\n")).toBe(true);
    expect(registered(phrases, "背景を白く")).toBe(false);
    expect(registered([], "背景を白にする")).toBe(false);
  });
});
