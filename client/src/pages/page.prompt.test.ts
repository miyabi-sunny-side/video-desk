// The prompt of the form: written by the LLM when asked, changed by hand, and made as it
// stands. In jsdom, on the stand-in for the desk. What the LLM is told and what ComfyUI is
// given of a prompt are tests/desk.rs's.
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
  OUTDATED,
  again,
  cardOf,
  cards,
  chooseModel,
  editing,
  fill,
  japanese,
  made,
  make,
  orders,
  pickKind,
  pictureInto,
  press,
  prompt,
  ready,
  replace,
  retranslate,
  select,
  send,
  stillPrompt,
  stillWords,
  switchEditing,
  toEnglish,
  translations,
  unfold,
  words,
  write,
  writer,
  writings,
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

/** The form of the page. */
const form = () => document.querySelector<HTMLFormElement>("form.order")!;
/** What the form says is under way, and what it says went wrong. */
const formStatus = () => within(form()).queryAllByRole("status");
const formAlerts = () => within(form()).queryAllByRole("alert");
/** Whether the prompt of a video is there to be changed. */
const hasPrompt = () =>
  screen.queryByRole("textbox", { name: "動画の prompt" }) !== null;

/** The `<details>` that holds `element`: what shows it once it is open. */
const fold = (element: Element) => element.closest("details")!;

it("a prompt that arrives while the user writes elsewhere does not take the focus", async () => {
  await ready(desk);
  await fill(words(), "猫が振り向く");
  await switchEditing();
  desk.hold("POST /api/prompts");
  await write();
  await waitFor(() =>
    expect(formStatus().map((one) => one.textContent?.trim())).toEqual([
      "prompt を書いています",
    ]),
  );
  // the user goes on writing the words meanwhile
  words().focus();
  await fill(words(), "猫が振り向く。そして");
  desk.release("POST /api/prompts");
  await waitFor(() => expect(prompt().value).toMatch(/Timeline:/));
  expect(document.activeElement).toBe(words());
  await fill(words(), "猫が振り向く。そして鳴く");
  expect((words() as HTMLTextAreaElement).value).toBe(
    "猫が振り向く。そして鳴く",
  );
  expect(prompt().value).not.toMatch(/鳴く/);

  // asked for with the keyboard and waited for, the prompt takes the focus; a failure leaves
  // it on the button, which is the one that was pressed
  writer().focus();
  await press("Enter");
  await waitFor(() => expect(document.activeElement).toBe(prompt()));
  desk.fails("POST /api/prompts", sample("prompt.unavailable"));
  writer().focus();
  await press("Enter");
  await waitFor(() =>
    expect(formAlerts()[0]?.textContent).toContain("prompt を書けませんでした"),
  );
  expect(document.activeElement).toBe(writer());
});

it("the switch under the words shows the prompt, which is written, changed and made into the video", async () => {
  await ready(desk);
  expect(editing().checked).toBe(false);
  expect(hasPrompt()).toBe(false);
  expect(
    screen.queryByRole("button", { name: "prompt を書かせる" }),
  ).toBeNull();
  // what was a checkbox among the settings is the switch now
  await fireEvent.click(screen.getByText("詳しい設定"));
  expect(
    within(form()).queryAllByRole("checkbox", { hidden: true }),
  ).toHaveLength(0);
  await fireEvent.click(screen.getByText("詳しい設定"));

  await fill(words(), "猫が振り向く");
  await switchEditing();
  expect(editing().checked).toBe(true);
  expect(prompt().value).toBe("");
  expect(again().disabled).toBe(true);

  // written, and not made
  await write();
  await waitFor(() =>
    expect(prompt().value).toMatch(
      /^A video of: 猫が振り向く\n\nTimeline:\n- \[0s-2s\] It begins\. Slowly\./,
    ),
  );
  await waitFor(() => expect(document.activeElement).toBe(prompt()));
  // asked once of the desk, and nothing ordered: what the LLM is told, and that the desk keeps
  // nothing of it, is tests/desk.rs's
  expect(writings(desk)).toHaveLength(1);
  expect(writings(desk)[0].get("instruction")).toBe("猫が振り向く");
  expect(orders(desk)).toHaveLength(0);
  expect(cards()).toHaveLength(0);
  expect(desk.jobs).toHaveLength(0);
  // the steps said back are there to be read, closed
  const said = screen.getByText("「猫が振り向く」の動画です。");
  expect(fold(said).open).toBe(false);
  await fireEvent.click(screen.getByText("書かれた手順を日本語で読む"));
  expect(fold(said).open).toBe(true);

  // changed, and made as it stands
  const written = prompt().value;
  const changed = written.replace(
    "It begins. Slowly.",
    "The cat turns its head slowly.",
  );
  await fill(prompt(), changed);
  const first = await send(desk);
  await made(desk, first.id);
  const card = cardOf("猫が振り向く");
  expect(card.querySelector("video")).not.toBeNull();
  expect(writings(desk), "not asked again").toHaveLength(1);
  expect(orders(desk)[0].get("prompt")).toBe(changed);
  await unfold(card);
  await fireEvent.click(within(card).getByText("詳しく"));
  expect(card.querySelector("pre")?.textContent).toBe(changed);

  // switched off, the prompt is out of sight and kept; the words alone are ordered as ever
  await switchEditing();
  expect(hasPrompt()).toBe(false);
  const second = await send(desk);
  await made(desk, second.id);
  expect(cards()).toHaveLength(2);
  expect(cards()[1].querySelector("video")).not.toBeNull();
  // the desk has the LLM write its prompt
  expect(orders(desk)[1].has("prompt")).toBe(false);
  expect(writings(desk)).toHaveLength(1);
  await switchEditing();
  expect(prompt().value).toBe(changed);

  // without words, the prompt is all there is: made as it is
  await fill(words(), "");
  await fill(prompt(), "A cat sleeps on a sofa.");
  const third = await send(desk);
  expect([
    orders(desk)[2].get("instruction"),
    orders(desk)[2].get("prompt"),
  ]).toEqual(["", "A cat sleeps on a sofa."]);
  await made(desk, third.id);
  expect(cards()).toHaveLength(3);
  expect(cards()[2].querySelector("video")).not.toBeNull();
  expect(cards()[2].querySelector(".words")?.textContent).toBe(
    "A cat sleeps on a sofa.",
  );
  expect(writings(desk)).toHaveLength(1);
  // put back, such words go where the prompt is written
  await unfold(cards()[2]);
  await fireEvent.click(
    within(cards()[2]).getByRole("button", { name: "直して作る" }),
  );
  await waitFor(() => expect(prompt().value).toBe("A cat sleeps on a sofa."));
  expect((words() as HTMLTextAreaElement).value).toBe("");
  await waitFor(() => expect(document.activeElement).toBe(prompt()));
});

it("a prompt the user changed is not written over without a question", async () => {
  await ready(desk);
  await fill(words(), "猫が振り向く");
  await switchEditing();
  await write();
  await waitFor(() => expect(prompt().value).toMatch(/Timeline:/));
  const written = prompt().value;

  // as the LLM wrote it, it is written anew at once
  await write();
  await waitFor(() => expect(writings(desk)).toHaveLength(2));
  expect(screen.queryByRole("dialog")).toBeNull();

  // changed: asked first, and left alone unless the answer is yes
  await fill(prompt(), `${written}\nThe cat blinks.`);
  writer().focus();
  await write();
  const question = () =>
    screen.getByRole("dialog", { name: "prompt を書き直す" });
  expect(question()).toBeTruthy();
  await waitFor(() =>
    expect(document.activeElement).toBe(
      within(question()).getByRole("button", { name: "やめる" }),
    ),
  );
  await press("Enter");
  await waitFor(() =>
    expect(
      screen.queryByRole("dialog", { name: "prompt を書き直す" }),
    ).toBeNull(),
  );
  await waitFor(() => expect(document.activeElement).toBe(writer()));
  expect(prompt().value).toBe(`${written}\nThe cat blinks.`);
  expect(writings(desk)).toHaveLength(2);
  await write();
  await press("Escape");
  await waitFor(() =>
    expect(
      screen.queryByRole("dialog", { name: "prompt を書き直す" }),
    ).toBeNull(),
  );
  expect(prompt().value).toBe(`${written}\nThe cat blinks.`);
  expect(writings(desk)).toHaveLength(2);

  await write();
  await fireEvent.click(
    within(question()).getByRole("button", { name: "書き直す" }),
  );
  await waitFor(() =>
    expect(
      screen.queryByRole("dialog", { name: "prompt を書き直す" }),
    ).toBeNull(),
  );
  await waitFor(() => expect(prompt().value).toBe(written));
  expect(writings(desk)).toHaveLength(3);

  // a change to the order after that is said: the prompt does not follow it by itself
  expect(screen.queryByText(OUTDATED)).toBeNull();
  await fireEvent.click(screen.getByText("8 秒", { exact: true }));
  expect(screen.getByText(OUTDATED)).toBeTruthy();
  await write();
  // written anew for the order as it stands: the prompt the desk answered takes its place
  // (how the LLM's timeline follows the length is tests/desk.rs's)
  await waitFor(() => expect(writings(desk)).toHaveLength(4));
  expect(writings(desk)[3].get("seconds")).toBe("8");
  await waitFor(() => expect(screen.queryByText(OUTDATED)).toBeNull());
  expect(prompt().value).toBe(written);
});

it("writing a prompt shows that it is under way, is broken off, and says why it failed", async () => {
  await ready(desk);
  await switchEditing();

  // nothing to write from: the desk says so
  desk.fails("POST /api/prompts", sample("prompt.refused"));
  await write();
  await waitFor(() =>
    expect(formAlerts().map((one) => one.textContent?.trim())).toEqual([
      "どんな動画にするかを書いてください",
    ]),
  );
  desk.mends("POST /api/prompts");

  // an order with a prompt of its own that has none
  await fill(words(), "猫が振り向く");
  await fireEvent.click(make());
  await waitFor(() =>
    expect(formAlerts().at(-1)?.textContent?.trim()).toBe(
      "prompt が空です。書くか、「prompt を書かせる」で書かせてください",
    ),
  );
  expect(orders(desk)).toHaveLength(0);
  expect(cards()).toHaveLength(0);

  // under way: said, not to be ordered meanwhile, and broken off
  desk.hold("POST /api/prompts");
  await write();
  await waitFor(() =>
    expect(formStatus().map((one) => one.textContent?.trim())).toEqual([
      "prompt を書いています",
    ]),
  );
  expect((make() as HTMLButtonElement).disabled).toBe(true);
  expect(
    screen.queryByRole("button", { name: "prompt を書かせる" }),
  ).toBeNull();
  // switched off meanwhile, the words alone can be ordered: nothing waits for the prompt
  await switchEditing();
  expect((make() as HTMLButtonElement).disabled).toBe(false);
  await switchEditing();
  expect((make() as HTMLButtonElement).disabled).toBe(true);
  expect(formStatus().map((one) => one.textContent?.trim())).toEqual([
    "prompt を書いています",
  ]);
  await fireEvent.click(within(form()).getByRole("button", { name: "やめる" }));
  await waitFor(() => expect(formStatus()).toHaveLength(0));
  expect(writer()).toBeTruthy();
  expect((make() as HTMLButtonElement).disabled).toBe(false);
  desk.release("POST /api/prompts");
  await vi.advanceTimersByTimeAsync(0);
  expect(prompt().value).toBe("");
  expect(within(form()).queryByText(/書けませんでした/)).toBeNull();

  // a failure says what went wrong, and why behind a fold
  desk.fails("POST /api/prompts", sample("prompt.unavailable"));
  await write();
  await waitFor(() =>
    expect(formAlerts()[0]?.textContent).toContain("prompt を書けませんでした"),
  );
  const why = within(formAlerts()[0]).getByText(/HTTP 500/);
  expect(fold(why).open).toBe(false);
  await fireEvent.click(within(formAlerts()[0]).getByText("詳しく"));
  expect(fold(why).open).toBe(true);
  expect(formAlerts()[0].textContent).toContain("HTTP 500");
  desk.mends("POST /api/prompts");
  await write();
  await waitFor(() => expect(prompt().value).toMatch(/Timeline:/));
  expect(formAlerts()).toHaveLength(0);

  // words the LLM handed to no step are told with the prompt
  desk.answers("POST /api/prompts", sample("prompt.left-out"));
  await fill(words(), "猫がゆっくり振り向く");
  await write();
  await waitFor(() =>
    expect(
      screen.getByText("prompt に入らなかった部分: 「ゆっくり」"),
    ).toBeTruthy(),
  );
  expect(cards()).toHaveLength(0);
});

it("the prompt of a still is written, changed, translated anew and used as it is", async () => {
  await ready(desk);
  await pickKind("静止画");
  await fill(stillWords(), "窓辺で眠る猫");
  await switchEditing();
  await write();
  await waitFor(() =>
    expect(stillPrompt().value).toBe(
      "Make it: 窓辺で眠る猫. Keep the light. A plain photograph.",
    ),
  );
  // asked as for a still: how the LLM is asked is tests/desk.rs's
  expect(writings(desk).at(-1)!.get("kind"), "asked as for a still").toBe(
    "still",
  );
  expect(orders(desk), "nothing is made yet").toHaveLength(0);

  // a passage is translated anew
  await select(stillPrompt(), "Keep the light.");
  await fireEvent.click(again());
  await waitFor(() => expect(japanese().value).toBe("訳: Keep the light."));
  await fill(japanese(), "光はそのまま。");
  await fireEvent.click(toEnglish());
  await waitFor(() => expect(document.activeElement).toBe(replace()));
  await fireEvent.click(replace());
  const changed =
    "Make it: 窓辺で眠る猫. EN: 光はそのまま。 A plain photograph.";
  await waitFor(() => expect(stillPrompt().value).toBe(changed));

  // the kind of what is ordered is part of what the prompt was written from
  await pickKind("動画");
  expect(screen.getByText(OUTDATED)).toBeTruthy();
  await pickKind("静止画");
  expect(screen.queryByText(OUTDATED)).toBeNull();

  const job = await send(desk);
  await made(desk, job.id, "still");
  expect(orders(desk)[0].get("prompt"), "as it stood in the form").toBe(
    changed,
  );
  expect(writings(desk)).toHaveLength(1);
});

it("where the prompt of a still differs from the words, it is said under the prompt and on the card", async () => {
  await ready(desk);
  await pickKind("静止画");
  await fill(stillWords(), "猫が振り向く");
  await pictureInto("元画像", "元画像を選ぶ");
  await switchEditing();
  // the reader of the prompt finds the light kept, in the answer and in the answer written
  // again (that it is asked so, twice, is tests/desk.rs's)
  desk.answers("POST /api/prompts", sample("prompt.still-differs"));
  await write();
  await waitFor(() =>
    expect(stillPrompt().value).toMatch(/Make it: 猫が振り向く\./),
  );
  const differs = () =>
    screen
      .queryAllByRole("status")
      .filter((one) =>
        one.textContent?.includes(
          "prompt が指示と食い違う所: 「背景を替えるのに、光を残すと書いています。」",
        ),
      );
  expect(differs()).toHaveLength(1);
  expect(differs()[0].classList.contains("danger")).toBe(true);
  // the order the reader read: a still, with the picture it changes
  expect(writings(desk)[0].get("kind")).toBe("still");
  expect((writings(desk)[0].get("base") as File).name).toBe("picture.png");

  // written anew, with nothing found: the line is gone, and nothing holds its place
  desk.mends("POST /api/prompts");
  await write();
  await waitFor(() => expect(writings(desk)).toHaveLength(2));
  await waitFor(() => expect(differs()).toHaveLength(0));
  expect(document.querySelectorAll(".note.danger")).toHaveLength(0);

  // a job whose prompt the LLM wrote, with a difference left: its card tells it
  await switchEditing();
  const job = await send(desk);
  expect(orders(desk)[0].has("prompt")).toBe(false);
  await made(desk, job.id, "still-differs");
  const card = cardOf("猫が振り向く");
  await unfold(card);
  await fireEvent.click(within(card).getByText("詳しく"));
  expect(card.querySelector(".said")?.textContent).toMatch(
    /^「猫が振り向く」の絵です。\s+（prompt が指示と食い違う所: 「背景を替えるのに、光を残すと書いています。」）$/,
  );
});

it("the prompt of a still of the third family is written, translated anew and made", async () => {
  await ready(desk);
  await pickKind("静止画");
  await fill(stillWords(), "猫が振り向く");
  await pictureInto("元画像", "元画像を選ぶ");
  await pictureInto("設定画", "設定画を選ぶ");
  await chooseModel("画像 Q");
  await switchEditing();
  // the model reads its pictures under tags of its own: the prompt is written in them
  desk.answers("POST /api/prompts", sample("prompt.still-qwen"));
  await write();
  const written =
    "<image1> shows the thing 1. <image2> shows the thing 2. Make it: 猫が振り向く. It looks new. Keep the light. Everything else stays.";
  await waitFor(() => expect(stillPrompt().value).toBe(written));
  expect(writings(desk)[0].get("model")).toBe("画像 Q");
  desk.mends("POST /api/prompts");

  // the sentence that names the picture is translated anew: its tag is kept both ways
  await select(stillPrompt(), "<image1> shows the thing 1.");
  await fireEvent.click(again());
  await waitFor(() =>
    expect(japanese().value).toBe("訳: <image1> shows the thing 1."),
  );
  // an LLM that drops the tag is asked again by the desk, and keeps it then
  // (tests/desk.rs): the page shows what came back, and nothing it lost
  await fill(japanese(), "<image1> は白い猫です。");
  await fireEvent.click(toEnglish());
  await waitFor(() =>
    expect(
      within(retranslate()).getByRole("status", { name: "新しい英文" })
        .textContent,
    ).toContain("EN: <image1> は白い猫です。"),
  );
  expect(translations(desk).at(-1)).toMatchObject({
    text: "<image1> は白い猫です。",
    to: "en",
  });
  expect(within(retranslate()).queryByText(/訳に残らなかった部分/)).toBeNull();
  await fireEvent.click(replace());
  const changed = written.replace(
    "<image1> shows the thing 1.",
    "EN: <image1> は白い猫です。",
  );
  await waitFor(() => expect(stillPrompt().value).toBe(changed));

  const job = await send(desk);
  await made(desk, job.id, "still");
  expect(orders(desk)[0].get("prompt"), "as it stood in the form").toBe(
    changed,
  );
  expect(orders(desk)[0].get("model")).toBe("画像 Q");
});
