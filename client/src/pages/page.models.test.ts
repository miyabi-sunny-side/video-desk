// Takes of other models on the same card: added from the card's menu of models, one model or
// all of them at once, and listed by model. A take whose model the desk no longer offers is
// seen and chosen as any other, and is not made once more. In jsdom, on the stand-in for the
// desk: the takes a job has are the states the real desk answered (samples); that each take
// is made with its model is tests/desk.rs's. Where the names and the pills lie in a narrow
// card is for the real screen.
import { cleanup, fireEvent, waitFor, within } from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import type { Take } from "../lib/api";
import { fakeDesk, type Desk } from "../testing/desk";
import {
  after,
  againOf,
  anotherOf,
  cardOf,
  checked,
  doubleClick,
  made,
  menuOf,
  modelMenu,
  order,
  pickOf,
  pillName,
  press,
  pressPick,
  ready,
  settlingAsk,
  takeItem,
  takeList,
  takePill,
  unfold,
  wheel,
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

/** What the page asked of the desk for job `id`, by method and path, with what it sent. */
const asked = (id: string) =>
  desk.asked
    .filter((one) => one.path.startsWith(`/api/jobs/${id}`))
    .map((one) => [`${one.method} ${one.path}`, one.body ?? null]);

/** The names of the models an open card lists its takes under, in their order. */
const named = (card: HTMLElement) =>
  [...card.querySelectorAll(".takes .model")].map((one) => one.textContent);

/** The numbers of the takes of an open card, in the order they are shown. */
const shownOrder = (card: HTMLElement) =>
  within(takeList(card)!)
    .getAllByRole("radio")
    .map((one) => Number((one as HTMLInputElement).value));

/** The items of the menu of models, as they say: their words, or a line. */
const items = () =>
  [...modelMenu()!.children].map((one) =>
    one.getAttribute("role") === "separator" ? "---" : one.textContent?.trim(),
  );

it("a take of another model, or of every model at once, goes on the same card, which lists its takes by model", async () => {
  await ready(desk);
  const job = await order(desk, "比べる動画");
  await made(desk, job.id);
  const card = () => cardOf("比べる動画");
  await unfold(card());
  // once more: with the model of the take on show
  await fireEvent.click(againOf(card()));
  await waitFor(() => expect(job.takes).toHaveLength(2));
  desk.becomes(job.id, "done-again");
  await after(() => expect(takeList(card())).not.toBeNull());
  // takes of one model are named once, and their pills are not
  expect(named(card())).toEqual(["本体 A"]);
  expect(pillName(card(), 2)).toBe("候補 2・出来た");

  // the menu of the models the desk offers, and all of them below a line
  await fireEvent.click(anotherOf(card())!);
  await waitFor(() => expect(modelMenu()).not.toBeNull());
  expect(anotherOf(card())!.getAttribute("aria-expanded")).toBe("true");
  expect(items()).toEqual(["本体 A", "本体 B", "---", "全部のモデルで作る"]);
  await fireEvent.click(
    within(modelMenu()!).getByRole("menuitem", { name: "本体 B" }),
  );
  await waitFor(() => expect(job.takes).toHaveLength(3));
  expect(modelMenu()).toBeNull();
  expect(document.activeElement).toBe(anotherOf(card()));
  // every model at once, from the keyboard: one request
  await press("Enter");
  await waitFor(() => expect(modelMenu()).not.toBeNull());
  await fireEvent.click(
    within(modelMenu()!).getByRole("menuitem", { name: "全部のモデルで作る" }),
  );
  await waitFor(() => expect(job.takes).toHaveLength(5));
  expect(asked(job.id)).toEqual([
    [`POST /api/jobs/${job.id}/takes`, { model: "本体 A" }],
    [`POST /api/jobs/${job.id}/takes`, { model: "本体 B" }],
    [`POST /api/jobs/${job.id}/takes`, { models: ["本体 A", "本体 B"] }],
  ]);

  // listed by model, each named once before its first take, in the order of the models
  await waitFor(() => expect(shownOrder(card())).toEqual([1, 2, 4, 3, 5]));
  expect(named(card())).toEqual(["本体 A", "本体 B"]);
  for (const lead of card().querySelectorAll(".takes .lead")) {
    // the name and its first take go together
    expect(lead.children).toHaveLength(2);
    expect(lead.querySelector(".model")?.getAttribute("aria-hidden")).toBe(
      "true",
    );
  }
  expect(pillName(card(), 3)).toBe("候補 3・本体 B・順番待ち");
  expect(pillName(card(), 1)).toBe("候補 1・本体 A・出来た・採用");
  // the arrows go through the takes as they are shown
  await pressPick(card(), 2);
  await press("ArrowRight");
  expect(checked(card(), 4)).toBe(true);
  await press("ArrowRight");
  expect(checked(card(), 3)).toBe(true);
  // the details name the model of each take, and say what the take on show is made with
  await fireEvent.click(within(card()).getByText("詳しく"));
  const lines = [...card().querySelectorAll(".lines .meta")].map(
    (one) => one.textContent,
  );
  expect(lines[2]).toMatch(/^候補 3・本体 B・seed \d+$/);
  expect(card().querySelector(".made")?.textContent).toBe(
    "本体 B（20 step・lcm・beta・音量 -6 dB）",
  );
});

it("the takes go by the order the desk offers the models in, whichever take came first, and the arrows go so", async () => {
  // 本体 A's take 3 and 本体 B's take 2: take 1, of 本体 A, went
  const job = desk.has("順番の動画", "takes-models");
  job.takes = job.takes.filter((take) => take.n !== 1);
  await ready(desk);
  const card = () => cardOf("順番の動画");
  await waitFor(card);
  await unfold(card());
  expect(shownOrder(card())).toEqual([3, 2]);
  expect(named(card())).toEqual(["本体 A", "本体 B"]);
  await pressPick(card(), 3);
  await press("ArrowRight");
  expect(checked(card(), 2)).toBe(true);
});

it("a desk of one model offers no other model to make a take with", async () => {
  desk = fakeDesk({ info: "info.one" });
  await ready(desk);
  const job = await order(desk, "一つのモデル");
  await made(desk, job.id);
  const card = () => cardOf("一つのモデル");
  await unfold(card());
  expect(anotherOf(card())).toBeNull();
  await fireEvent.click(againOf(card()));
  await waitFor(() => expect(job.takes).toHaveLength(2));
  expect(asked(job.id)).toEqual([
    [`POST /api/jobs/${job.id}/takes`, { model: "unet" }],
  ]);
});

it("a take whose model the desk no longer offers is turned to, adopted, settled on and deleted, and is neither made once more nor made again", async () => {
  // takes of two models: 本体 A's first and third, 本体 B's second, and one of 本体 B that
  // failed; then the settings leave 本体 B out
  const job = desk.has("外したモデルの動画", "takes-models");
  const failed: Take = {
    ...job.takes[1],
    n: 4,
    phase: "failed",
    video: null,
    failure: { at: "comfyui", message: "HTTP 500" },
  };
  job.takes.push(failed);
  job.last_take = 4;
  desk.info.models.splice(1, 1);
  await ready(desk);
  const card = () => cardOf("外したモデルの動画");
  await waitFor(card);
  await unfold(card());
  // listed under the name it was made with
  expect(named(card())).toEqual(["本体 A", "本体 B"]);
  expect(anotherOf(card())).toBeNull();
  // turned to a take of 本体 B: once more cannot be pressed, and says why
  await pressPick(card(), 2);
  await waitFor(() => expect(checked(card(), 2)).toBe(true));
  const once = againOf(card()) as HTMLButtonElement;
  expect(once.disabled).toBe(true);
  expect(once.title).toBe(
    "同じ内容でもう一度作る（このモデルは今は選べません）",
  );
  await pressPick(card(), 1);
  await waitFor(() => expect(once.disabled).toBe(false));
  // the failed take of 本体 B is not made again, by its menu or pressed twice
  expect(pickOf(card(), 4).title).toBe(
    "候補 4・本体 B・ComfyUI で動画を作れませんでした（中クリックで削除・右クリックでメニュー）",
  );
  await menuOf(card(), 4);
  expect(takeItem("作り直す").getAttribute("aria-disabled")).toBe("true");
  expect(takeItem("作り直す").textContent).toContain(
    "このモデルは今は選べません",
  );
  await press("Escape");
  await doubleClick(card(), 4);
  await press("Enter");
  // deleted with the middle button, adopted with a double click, and settled on, as any take
  expect(await wheel(pickOf(card(), 4))).toBe(true);
  await waitFor(() =>
    expect(
      within(card()).queryByRole("radio", { name: /^候補 4・/ }),
    ).toBeNull(),
  );
  desk.leads("PATCH /api/jobs/{}", "jobs.takes-models");
  await doubleClick(card(), 2);
  await waitFor(() => expect(asked(job.id)).toHaveLength(2));
  await menuOf(card(), 2);
  await fireEvent.click(takeItem("本採用"));
  await fireEvent.click(
    within(settlingAsk()!).getByRole("button", { name: "本採用" }),
  );
  await waitFor(() =>
    expect(asked(job.id)).toEqual([
      [`DELETE /api/jobs/${job.id}/takes/4`, null],
      [`PATCH /api/jobs/${job.id}`, { chosen: 2 }],
      [`POST /api/jobs/${job.id}/takes/2/settle`, null],
    ]),
  );
});
