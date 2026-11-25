import { describe, expect, it } from "vitest";

import { passageAt, replaceSpan } from "./passage";

const PROMPT = [
  "A boy stands at a gate. He wears a red cap.  The sky is 2.5 times brighter than usual!",
  "",
  "Timeline:",
  "- [0s-2.5s] The boy runs five steps toward the gate. His right arm is stretched up.",
  '- [2.5s-5s] He says "また明日！ じゃあね。" in a loud voice.',
  "",
  "Style & Constraints:",
  "- Camera: One continuous shot. The camera does not move.",
  "non_diegetic_music: N/A",
].join("\n");

/** The passage a caret before `before` stands in, as text. */
function at(before: string, offset = 0): string | null {
  const caret = PROMPT.indexOf(before) + offset;
  const span = passageAt(PROMPT, caret, caret);
  return span && PROMPT.slice(span.start, span.end);
}

describe("passageAt", () => {
  it("is the selection, without the space around it", () => {
    const start = PROMPT.indexOf(" He wears");
    const end = PROMPT.indexOf("  The sky");
    expect(passageAt(PROMPT, start, end)).toEqual({
      start: start + 1,
      end: PROMPT.indexOf(".  The sky") + 1,
    });
    // dragged from its end to its beginning
    expect(passageAt(PROMPT, end, start)).toEqual(
      passageAt(PROMPT, start, end),
    );
    // across lines, with what stands at their beginnings
    const lines = passageAt(
      PROMPT,
      PROMPT.indexOf("- [0s"),
      PROMPT.indexOf("\n\nStyle"),
    )!;
    expect(PROMPT.slice(lines.start, lines.end)).toBe(
      PROMPT.slice(PROMPT.indexOf("- [0s"), PROMPT.indexOf("\n\nStyle")),
    );
  });

  it("is nothing for a selection of space alone", () => {
    const gap = PROMPT.indexOf("\n\nTimeline");
    expect(passageAt(PROMPT, gap, gap + 2)).toBeNull();
  });

  it("is the sentence the caret stands in", () => {
    expect(at("wears")).toBe("He wears a red cap.");
    expect(at("A boy")).toBe("A boy stands at a gate.");
    // right after its full stop, and in the space before the next one
    expect(at(" He wears")).toBe("A boy stands at a gate.");
    expect(at("He wears")).toBe("He wears a red cap.");
    expect(at(" The sky")).toBe("The sky is 2.5 times brighter than usual!");
  });

  it("does not end a sentence at a point inside a number", () => {
    expect(at("2.5 times", 2)).toBe(
      "The sky is 2.5 times brighter than usual!",
    );
    // the end of the line
    expect(at("\n\nTimeline")).toBe(
      "The sky is 2.5 times brighter than usual!",
    );
  });

  it("is the whole step of a line of the timeline, without its time", () => {
    const step =
      "The boy runs five steps toward the gate. His right arm is stretched up.";
    expect(at("runs five")).toBe(step);
    expect(at("His right arm")).toBe(step);
    // on the time, and before the mark of the line
    expect(at("0s-2.5s")).toBe(step);
    expect(at("- [0s")).toBe(step);
    expect(at("\n- [2.5s")).toBe(step);
  });

  it("keeps spoken words whole, whatever marks they hold", () => {
    expect(at("じゃあね")).toBe(
      'He says "また明日！ じゃあね。" in a loud voice.',
    );
  });

  it("leaves the name of a line of a list out, and is nothing on a heading", () => {
    expect(at("One continuous")).toBe("One continuous shot.");
    expect(at("Camera:")).toBe("One continuous shot.");
    expect(at("does not move")).toBe("The camera does not move.");
    expect(at("Timeline:")).toBeNull();
    expect(at("Constraints:")).toBeNull();
    // a sentence that opens with a colon is no name: a name is one word
    const said = '- The boy says: "See you." and leaves. He waves.';
    expect(passageAt(said, 8, 8)).toEqual({ start: 2, end: 38 });
    // a colon in a sentence names nothing
    expect(at("N/A")).toBe("non_diegetic_music: N/A");
    const scene = "Anime style: a girl stands in an office.\n- Audio:";
    expect(passageAt(scene, 3, 3)).toEqual({ start: 0, end: 40 });
    expect(passageAt(scene, scene.length, scene.length)).toBeNull();
  });

  it("is nothing on an empty line and in an empty text", () => {
    expect(at("\nTimeline:")).toBeNull();
    expect(passageAt("", 0, 0)).toBeNull();
    expect(passageAt("  \n  ", 1, 1)).toBeNull();
  });

  it("reads the sentences of the user's language as well", () => {
    const text = "少年が門へ走る。「待って！」と大きな声で言う。手を振る";
    const sentence = (caret: number) => {
      const span = passageAt(text, caret, caret)!;
      return text.slice(span.start, span.end);
    };
    expect(sentence(2)).toBe("少年が門へ走る。");
    expect(sentence(text.indexOf("待って"))).toBe(
      "「待って！」と大きな声で言う。",
    );
    expect(sentence(text.length)).toBe("手を振る");
  });

  it("stays within the text for a caret that is not", () => {
    expect(passageAt("He waves.", 99, 99)).toEqual({ start: 0, end: 9 });
    expect(passageAt("He waves.", -3, -3)).toEqual({ start: 0, end: 9 });
  });
});

describe("replaceSpan", () => {
  it("puts other words in the place of a passage, and tells where they are", () => {
    const start = PROMPT.indexOf("He wears");
    const span = { start, end: start + "He wears a red cap.".length };
    const replaced = replaceSpan(
      PROMPT,
      span,
      "He wears a blue cap, pulled low.",
    );
    expect(replaced.text).toBe(
      PROMPT.replace("He wears a red cap.", "He wears a blue cap, pulled low."),
    );
    expect(replaced.text.slice(replaced.span.start, replaced.span.end)).toBe(
      "He wears a blue cap, pulled low.",
    );
  });

  it("leaves what stands around the passage as it was", () => {
    const step =
      "The boy runs five steps toward the gate. His right arm is stretched up.";
    const start = PROMPT.indexOf(step);
    const replaced = replaceSpan(
      PROMPT,
      { start, end: start + step.length },
      "The boy walks.",
    );
    expect(replaced.text).toContain(
      "\n- [0s-2.5s] The boy walks.\n- [2.5s-5s] He says",
    );
  });
});
