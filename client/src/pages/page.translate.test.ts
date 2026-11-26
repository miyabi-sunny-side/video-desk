// The window that translates a passage of the prompt anew: the passage read into Japanese,
// written into English from what the user makes of it, and put in its place; with the mouse
// and with the keyboard alone. In jsdom, on the stand-in for the desk. What the desk asks the
// LLM, and what it makes of an answer, is tests/desk.rs's.
import {
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { fakeDesk, sample, type Desk } from "../testing/desk";
import {
  addLabel,
  again,
  cards,
  editing,
  fill,
  japanese,
  make,
  poll,
  press,
  prompt,
  ready,
  replace,
  retranslate,
  select,
  tab,
  toEnglish,
  translations,
  words,
  writer,
} from "../testing/page";

let desk: Desk;

beforeEach(() => {
  // the clock of the page stands still until a test moves it; what a test waits for (setTimeout) runs
  vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "Date"] });
  desk = fakeDesk();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  expect(desk.strays, "the page asked only what the desk answers").toEqual([]);
});

const shut = () =>
  waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "訳し直す" })).toBeNull(),
  );
/** The cross of the window. */
const closer = () =>
  within(retranslate()).getByRole("button", { name: "閉じる" });
/** What the window says went wrong. */
const said = () => within(retranslate()).getByRole("alert").textContent;
/** The passage as it is, and as it would be. */
const passageNow = () =>
  within(retranslate()).getByRole("note", { name: "今の英文" }).textContent;
const english = () =>
  within(retranslate()).queryByRole("status", { name: "新しい英文" });

const focused = () => document.activeElement;

/** Puts the caret of the prompt on line `n` (from 0), `along` letters in, as the keys do. */
async function caretOn(n: number, along = 0) {
  const box = prompt();
  box.focus();
  const at =
    box.value
      .split("\n")
      .slice(0, n)
      .reduce((sum, line) => sum + line.length + 1, 0) + along;
  box.setSelectionRange(at, at);
  await fireEvent.keyUp(box, { key: "ArrowRight" });
}

/** What is selected in the prompt, or where its caret is. */
function selected(): string | number {
  const box = prompt();
  return box.selectionStart === box.selectionEnd
    ? box.selectionStart
    : box.value.slice(box.selectionStart, box.selectionEnd);
}

/** The prompts the orders brought, each as it was sent. */
const ordered = () =>
  desk.asked
    .filter((one) => one.method === "POST" && one.path === "/api/jobs")
    .map((one) => (one.body as FormData).get("prompt"));

/** Has the LLM write the prompt of `text`, and answers with it. */
async function written(text: string): Promise<string> {
  await fill(words(), text);
  await fireEvent.click(editing());
  await fireEvent.click(writer());
  await waitFor(() => expect(prompt().value).toMatch(/Timeline:/));
  return prompt().value;
}

/** Has the job the last order made be made, and waits until its card holds the video. */
async function made() {
  await waitFor(() => expect(cards()).toHaveLength(1));
  desk.becomes(desk.jobs[0].id, "done");
  await poll();
  await waitFor(() =>
    expect(cards().at(-1)!.querySelector("video")).not.toBeNull(),
  );
}

it("the focus stays in the window that translates, whatever is pressed in it", async () => {
  await ready(desk);
  await fireEvent.click(editing());
  await fill(prompt(), "The cat turns. It purrs.");
  await caretOn(0, 2);
  await press("Tab");
  expect(focused()).toBe(again());
  await press("Enter");
  await waitFor(() => expect(focused()).toBe(japanese()));
  await waitFor(() => expect(japanese().value).toBe("訳: The cat turns."));

  // by its button, which cannot be pressed while the LLM writes
  await press("Tab");
  expect(focused()).toBe(toEnglish());
  await press("Enter");
  await waitFor(() => expect(focused()).toBe(replace()));

  // a failure leaves the focus in the window, on what is to be corrected
  desk.fails("POST /api/translate", sample("translation.failed"));
  await press("Tab", { shiftKey: true });
  expect(focused()).toBe(toEnglish());
  await press(" ");
  await waitFor(() => expect(said()).toContain("英語にできませんでした"));
  expect(focused()).toBe(japanese());
  await press("Tab");
  expect(focused()).toBe(toEnglish());
  await press("Tab");
  expect(focused()).toBe(closer());
  await press("Escape");
  await waitFor(() => expect(focused()).toBe(prompt()));

  // read again by its button, which goes when it is pressed
  await press("Tab");
  await press("Enter");
  await waitFor(() => expect(said()).toContain("訳せませんでした"));
  await press("Tab");
  const retry = within(retranslate()).getByRole("button", {
    name: "もう一度訳す",
  });
  expect(focused()).toBe(retry);
  desk.mends("POST /api/translate");
  await press("Enter");
  await waitFor(() => expect(japanese().value).toBe("訳: The cat turns."));
  expect(focused()).toBe(japanese());
  await press("Tab", { shiftKey: true });
  expect(focused()).toBe(closer());
});

it("a passage too long to be translated is said to be", async () => {
  await ready(desk);
  await fireEvent.click(editing());
  const long = "The cat turns its head and looks out of the window ".repeat(45);
  await fill(prompt(), long);
  await caretOn(0, 2);
  desk.fails("POST /api/translate", sample("translation.too-long"));
  await fireEvent.click(again());
  await waitFor(() =>
    expect(said()).toContain("長すぎて訳せません。短い範囲を選んでください"),
  );
  expect(
    within(retranslate()).queryByRole("button", { name: "もう一度訳す" }),
  ).toBeNull();
  // the page asks for the whole passage, once: refusing what is too long, without asking the
  // LLM, is the desk's
  expect(translations(desk).map((one) => one.text.trim().length)).toEqual([
    long.trim().length,
  ]);
  expect(long.trim().length).toBeGreaterThan(2000);
  await press("Escape");
  await shut();
  expect(prompt().value).toBe(long);
});

it("a selected passage of the prompt is translated, written anew from its Japanese, and replaced", async () => {
  await ready(desk);
  const text = await written("猫が振り向く");

  await select(prompt(), "It begins. Slowly.");
  expect(again().disabled).toBe(false);
  await fireEvent.click(again());
  expect(retranslate()).toBeTruthy();
  expect(passageNow()).toBe("It begins. Slowly.");
  await waitFor(() => expect(japanese().value).toBe("訳: It begins. Slowly."));
  expect(focused()).toBe(japanese());
  expect(replace().disabled).toBe(true);
  // what the LLM is then told of it is the desk's
  expect(translations(desk).at(-1)).toEqual({
    text: "It begins. Slowly.",
    to: "ja",
    context: text,
  });

  await fill(japanese(), "猫がゆっくり振り向く。");
  await fireEvent.click(toEnglish());
  await waitFor(() =>
    expect(english()?.textContent?.trim()).toBe("EN: 猫がゆっくり振り向く。"),
  );
  await waitFor(() => expect(focused()).toBe(replace()));
  expect(translations(desk).at(-1)).toEqual({
    text: "猫がゆっくり振り向く。",
    to: "en",
    context: text,
    replaces: "It begins. Slowly.",
  });
  // the Japanese changed after that: what was written from it is no longer on offer
  await fill(japanese(), "猫がゆっくり振り向く。二度。");
  expect(english()).toBeNull();
  expect(replace().disabled).toBe(true);
  await fireEvent.click(toEnglish());
  await waitFor(() =>
    expect(english()?.textContent?.trim()).toBe(
      "EN: 猫がゆっくり振り向く。二度。",
    ),
  );

  await fireEvent.click(replace());
  await shut();
  const replaced = text.replace(
    "It begins. Slowly.",
    "EN: 猫がゆっくり振り向く。二度。",
  );
  await waitFor(() => expect(prompt().value).toBe(replaced));
  expect(focused()).toBe(prompt());
  expect(selected()).toBe("EN: 猫がゆっくり振り向く。二度。");

  // the video is made from the prompt as it stands then
  await fireEvent.click(make());
  await made();
  expect(ordered()).toEqual([replaced]);
});

it("with the caret alone the passage is its sentence, or the step of its line; closing the window changes nothing", async () => {
  await ready(desk);
  const text = await written("猫が振り向く");

  // in a line of the timeline: its whole step, without its time
  await caretOn(3, 4);
  expect(again().disabled).toBe(false);
  await fireEvent.click(again());
  expect(passageNow()).toBe("It begins. Slowly.");
  await waitFor(() => expect(japanese().value).toBe("訳: It begins. Slowly."));
  // closed: nothing is changed, and the passage is shown where it is
  await press("Escape");
  await shut();
  expect(prompt().value).toBe(text);
  await waitFor(() => expect(focused()).toBe(prompt()));
  expect(selected()).toBe("It begins. Slowly.");
  await fireEvent.click(again());
  await fireEvent.click(
    within(retranslate()).getAllByRole("button", { name: "閉じる" }).at(-1)!,
  );
  await shut();
  expect(prompt().value).toBe(text);

  // the caret put into the first paragraph, as a click there does: the sentence it is in
  prompt().setSelectionRange(5, 5);
  await fireEvent.pointerUp(prompt());
  expect(again().disabled).toBe(false);
  await fireEvent.click(again());
  expect(passageNow()).toBe("A video of: 猫が振り向く");
  await press("Escape");
  await shut();

  // on a heading, and outside the prompt, there is nothing to translate
  await caretOn(2);
  expect(again().disabled).toBe(true);
  await caretOn(3);
  expect(again().disabled).toBe(false);
  words().focus();
  await waitFor(() => expect(again().disabled).toBe(true));
});

it("a translation that fails is said and asked for again; what it did not keep is told", async () => {
  await ready(desk);
  await fireEvent.click(editing());
  const line = 'The boy says "また明日！" to the girl of <Picture 1>.';
  await fill(prompt(), line);
  await caretOn(0, 3);

  desk.fails("POST /api/translate", sample("translation.failed"));
  await fireEvent.click(again());
  await waitFor(() => expect(said()).toContain("訳せませんでした"));
  expect(japanese().value).toBe("");
  desk.mends("POST /api/translate");
  await fireEvent.click(
    within(retranslate()).getByRole("button", { name: "もう一度訳す" }),
  );
  await waitFor(() => expect(japanese().value).toBe(`訳: ${line}`));
  expect(within(retranslate()).queryByRole("alert")).toBeNull();

  // an LLM that drops the spoken line, and does not listen when it is told: the desk hands
  // the English out with what it lost (the passage is the one the sample was written from)
  const spoken = "少年が<Picture 1>の少女に「また明日！」と言う。";
  await fill(japanese(), spoken);
  desk.answers("POST /api/translate", sample("translation.lost"));
  await fireEvent.click(toEnglish());
  await waitFor(() =>
    expect(english()?.textContent?.trim()).toBe(
      "EN: 少年が<Picture 1>の少女にと言う。",
    ),
  );
  expect(translations(desk).at(-1)).toMatchObject({ text: spoken, to: "en" });
  expect(
    within(retranslate()).getByText("訳に残らなかった部分: また明日！"),
  ).toBeTruthy();

  // writing English fails: said, and the passage stays as it is
  desk.fails("POST /api/translate", sample("translation.failed"));
  await fireEvent.click(toEnglish());
  await waitFor(() => expect(said()).toContain("英語にできませんでした"));
  expect(replace().disabled).toBe(true);
  await press("Escape");
  await shut();
  expect(prompt().value).toBe(line);
});

it("the prompt is written, translated anew and ordered with the keyboard alone", async () => {
  await ready(desk);
  words().focus();
  await fill(words(), "猫が振り向く");
  await press("Tab");
  expect(focused()).toBe(editing());
  await press(" ");
  await waitFor(() => expect(editing().checked).toBe(true));
  await press("Tab");
  expect(focused()).toBe(writer());
  await press("Enter");
  await waitFor(() => expect(prompt().value).toMatch(/Timeline:/));
  await waitFor(() => expect(focused()).toBe(prompt()));
  const text = prompt().value;

  // to the second step, and on to the button that follows the prompt
  await caretOn(4);
  await press("Tab");
  expect(focused()).toBe(again());
  await press("Enter");
  await waitFor(() => expect(focused()).toBe(japanese()));
  await waitFor(() => expect(japanese().value).toBe("訳: It happens."));
  await fill(japanese(), "猫が一度だけ鳴く。");
  await press("Enter", { ctrlKey: true });
  await waitFor(() => expect(focused()).toBe(replace()));
  await press("Enter");
  await shut();
  await waitFor(() => expect(focused()).toBe(prompt()));
  const replaced = text.replace("It happens.", "EN: 猫が一度だけ鳴く。");
  expect(prompt().value).toBe(replaced);

  // the window keeps the focus within itself, and gives it back when it is left
  await press("Tab");
  await press("Enter");
  await waitFor(() => expect(focused()).toBe(japanese()));
  await waitFor(() =>
    expect(japanese().value).toBe("訳: EN: 猫が一度だけ鳴く。"),
  );
  await press("Tab", { shiftKey: true });
  expect(focused()).toBe(closer());
  // what cannot be pressed yet is no part of the round
  await press("Tab", { shiftKey: true });
  expect(focused()).toBe(toEnglish());
  await press("Tab");
  expect(focused()).toBe(closer());
  await press("Escape");
  await waitFor(() => expect(focused()).toBe(prompt()));

  await press("Enter", { ctrlKey: true });
  await made();
  expect(ordered()).toEqual([replaced]);
});

it("the window over the prompt is gone when its form gives way to the other side's", async () => {
  await ready(desk);
  await fireEvent.click(editing());
  await fill(prompt(), "Plain prompt sentence. Another plain one.");
  await addLabel("別室", true);
  await waitFor(() =>
    expect(tab("別室 R18").getAttribute("aria-selected")).toBe("true"),
  );
  await fireEvent.click(editing());
  await fill(prompt(), "A dog runs in a garden. It barks twice.");
  await caretOn(0, 3);
  await fireEvent.click(again());
  await waitFor(() =>
    expect(japanese().value).toBe("訳: A dog runs in a garden."),
  );

  // the label is deleted from another page: its tab is gone, and what was open under it
  const zone = desk.labels.find((label) => label.name === "別室")!;
  await desk.fetch(`/api/labels/${zone.id}`, { method: "DELETE" });
  document.dispatchEvent(new Event("visibilitychange"));
  await waitFor(() =>
    expect(tab("未分類").getAttribute("aria-selected")).toBe("true"),
  );
  expect(screen.queryByRole("dialog", { name: "訳し直す" })).toBeNull();
  expect(prompt().value).toBe("Plain prompt sentence. Another plain one.");
  expect(screen.queryAllByText(/A dog runs/)).toHaveLength(0);
  expect(again().disabled).toBe(true);
});
