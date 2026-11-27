// The last frame of a video changed with the phrases of its label: the panel under the video
// of a card, which takes phrases alone, and the still it orders. In jsdom, on the stand-in for
// the desk; the frame a browser draws is tests/page/takes.rs's.
import { cleanup, screen, waitFor, within } from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { fakeDesk, sample, type Desk } from "../testing/desk";
import {
  cardOf,
  click,
  fill,
  fire,
  focusOn,
  media,
  orders,
  press,
  ready,
  slot,
  takePill,
  unfold,
  words,
} from "../testing/page";

let desk: Desk;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "Date"] });
  desk = fakeDesk();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  expect(desk.strays, "the page asked only what the desk answers").toEqual([]);
});

/** The button of a card that opens the panel. */
const toggle = (card: HTMLElement) =>
  within(card).getByRole<HTMLButtonElement>("button", {
    name: "最後のコマを加工",
  });
/** The panel of a card, open. */
const panel = (card: HTMLElement) =>
  within(card).getByRole("group", { name: "最後のコマを加工" });
/** The phrases chosen in the panel, by their names, in their order. */
const chosen = (card: HTMLElement) =>
  [
    ...panel(card).querySelectorAll<HTMLElement>(
      '[aria-label="加工の段"] .name',
    ),
  ].map((one) => one.textContent?.trim());
/** The fields of an order that say what it does, files by their names. */
const fieldsOf = (form: FormData) =>
  [...form.entries()]
    .filter(([name]) =>
      [
        "kind",
        "instruction",
        "step",
        "base",
        "first",
        "label",
        "model",
      ].includes(name),
    )
    .map(([name, value]) => [
      name,
      value instanceof File ? value.name : String(value),
    ]);

/** Opens the card of a video made of one second, 24 frames, whose length the player knows. */
async function opened(words: string): Promise<HTMLElement> {
  await waitFor(() => expect(cardOf(words)).toBeTruthy());
  const card = cardOf(words);
  await unfold(card);
  const video = card.querySelector<HTMLVideoElement>("video[controls]")!;
  media(video, {
    duration: 1,
    currentTime: 0,
    readyState: 4,
    seeking: false,
    videoWidth: 160,
    videoHeight: 96,
  });
  fire(video, "durationchange");
  return card;
}

it("the panel takes the phrases of the job's label in the order chosen, and 作る orders a still of the last frame under the job's label, the form left as it was", async () => {
  desk.keeps(
    "default",
    ["白", "背景を白にする"],
    ["", "線を太くする"],
    ["影", "影を消す"],
  );
  const job = desk.has("加工する動画", "done");
  await ready(desk);
  await fill(words(), "書きかけの言葉");
  const card = await opened("加工する動画");
  await click(toggle(card));
  expect(toggle(card).getAttribute("aria-expanded")).toBe("true");
  // the phrases, and nothing to write in
  const offered = within(panel(card));
  await focusOn(() => offered.getByRole("button", { name: "白" }));
  expect(offered.queryAllByRole("textbox")).toEqual([]);
  const make = offered.getByRole<HTMLButtonElement>("button", { name: "作る" });
  expect(make.disabled, "nothing chosen yet").toBe(true);
  for (const name of ["影", "白", "線を太くする"]) {
    await click(offered.getByRole("button", { name }));
  }
  expect(chosen(card)).toEqual(["影", "白", "線を太くする"]);
  // taken off, and put in another order
  await click(offered.getByRole("button", { name: "3 段目を外す" }));
  await click(offered.getByRole("button", { name: "2 段目を上へ" }));
  expect(chosen(card)).toEqual(["白", "影"]);

  await click(make);
  await waitFor(() => expect(orders(desk)).toHaveLength(1));
  expect(fieldsOf(orders(desk)[0])).toEqual([
    ["kind", "still"],
    ["instruction", "背景を白にする"],
    ["base", `${job.id}-024.png`],
    ["step", "影を消す"],
    ["label", "default"],
    ["model", desk.info.default_image_model!],
  ]);
  // sent: the panel closes, the focus is back on its button, and the form is as it was
  await waitFor(() =>
    expect(
      within(card).queryByRole("group", { name: "最後のコマを加工" }),
    ).toBeNull(),
  );
  await focusOn(() => toggle(card));
  expect((words() as HTMLTextAreaElement).value).toBe("書きかけの言葉");
  expect(
    screen.getByRole<HTMLInputElement>("radio", { name: "動画" }).checked,
  ).toBe(true);
  expect(
    slot("開始画").querySelector("img"),
    "the frame does not go into the form",
  ).toBeNull();
  // the still is a new job, last
  await waitFor(() => expect(desk.jobs).toHaveLength(2));
  expect(desk.jobs[1].kind).toBe("still");
});

it("a take that made nothing cannot be changed, and a still has no such panel", async () => {
  desk.keeps("default", ["白", "背景を白にする"]);
  desk.has("候補のある動画", "takes-made");
  desk.has("静止画", "still");
  await ready(desk);
  await waitFor(() => expect(cardOf("候補のある動画")).toBeTruthy());
  const card = cardOf("候補のある動画");
  await unfold(card);
  expect(toggle(card).disabled).toBe(false);
  await click(takePill(card, 2));
  await waitFor(() => expect(toggle(card).disabled).toBe(true));
  const still = cardOf("静止画");
  await unfold(still);
  expect(
    within(still).queryByRole("button", { name: "最後のコマを加工" }),
  ).toBeNull();
});

it("a label without phrases says so in the panel and how to keep one, and 作る cannot be pressed", async () => {
  desk.has("加工する動画", "done");
  await ready(desk);
  const card = await opened("加工する動画");
  await click(toggle(card));
  const shown = panel(card);
  expect(shown.textContent).toContain("頻出命令がありません");
  expect(shown.textContent).toContain("行のメニュー");
  expect(
    within(shown).getByRole<HTMLButtonElement>("button", { name: "作る" })
      .disabled,
  ).toBe(true);
});

it("an order the desk does not take says why in the panel, which stays open", async () => {
  desk.keeps("default", ["白", "背景を白にする"]);
  desk.has("加工する動画", "done");
  await ready(desk);
  const card = await opened("加工する動画");
  await click(toggle(card));
  desk.fails("POST /api/jobs", sample("refused"));
  await click(within(panel(card)).getByRole("button", { name: "白" }));
  await click(within(panel(card)).getByRole("button", { name: "作る" }));
  await waitFor(() =>
    expect(within(panel(card)).getByRole("alert").textContent).not.toBe(""),
  );
  expect(chosen(card)).toEqual(["白"]);
});

it("the panel is opened, chosen in and ordered with the keyboard alone, and closed by its button", async () => {
  desk.keeps("default", ["白", "背景を白にする"], ["線", "線を太くする"]);
  desk.has("加工する動画", "done");
  await ready(desk);
  const card = await opened("加工する動画");
  toggle(card).focus();
  await press("Enter");
  await focusOn(() => within(panel(card)).getByRole("button", { name: "白" }));
  await press("Tab");
  await press("Enter");
  expect(chosen(card)).toEqual(["線"]);
  // on to 作る
  for (let stop = 0; stop < 6; stop += 1) {
    if (document.activeElement?.textContent?.trim() === "作る") {
      break;
    }
    await press("Tab");
  }
  expect(document.activeElement?.textContent?.trim()).toBe("作る");
  await press("Enter");
  await waitFor(() => expect(orders(desk)).toHaveLength(1));
  await focusOn(() => toggle(card));
  // opened again, and closed by the same button: the focus stays on it
  await press("Enter");
  await focusOn(() => within(panel(card)).getByRole("button", { name: "白" }));
  expect(chosen(card), "chosen anew each time").toEqual([]);
  toggle(card).focus();
  await press("Enter");
  expect(
    within(card).queryByRole("group", { name: "最後のコマを加工" }),
  ).toBeNull();
  expect(document.activeElement).toBe(toggle(card));
});
