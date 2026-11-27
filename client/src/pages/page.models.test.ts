// Takes of other models on the same job: added from the detail stage's menu of models, one model or
// all of them at once, and listed by model. A take whose model the desk no longer offers is
// seen and chosen as any other, and is not made once more.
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
  detail,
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
  vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "Date"] });
  desk = fakeDesk();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  expect(desk.strays, "the page asked only what the desk answers").toEqual([]);
});

const asked = (id: string) =>
  desk.asked
    .filter((one) => one.path.startsWith(`/api/jobs/${id}`))
    .map((one) => [`${one.method} ${one.path}`, one.body ?? null]);

const named = (panel: HTMLElement) =>
  [...panel.querySelectorAll(".takes .model")].map((one) => one.textContent);

const shownOrder = (panel: HTMLElement) =>
  within(takeList(panel)!)
    .getAllByRole("radio")
    .map((one) => Number((one as HTMLInputElement).value));

const items = () =>
  [...modelMenu()!.children].map((one) =>
    one.getAttribute("role") === "separator" ? "---" : one.textContent?.trim(),
  );

it("a take of another model, or of every model at once, goes on the same job, which lists its takes by model", async () => {
  await ready(desk);
  const job = await order(desk, "比べる動画");
  await made(desk, job.id);
  const card = () => cardOf("比べる動画");
  await unfold(card());
  await fireEvent.click(againOf(detail()));
  await waitFor(() => expect(job.takes).toHaveLength(2));
  desk.becomes(job.id, "done-again");
  await after(() => expect(takeList(detail())).not.toBeNull());
  expect(named(detail())).toEqual(["本体 A"]);
  expect(pillName(detail(), 2)).toBe("候補 2・出来た");

  await fireEvent.click(anotherOf(detail())!);
  await waitFor(() => expect(modelMenu()).not.toBeNull());
  expect(anotherOf(detail())!.getAttribute("aria-expanded")).toBe("true");
  expect(items()).toEqual(["本体 A", "本体 B", "---", "全部のモデルで作る"]);
  await fireEvent.click(
    within(modelMenu()!).getByRole("menuitem", { name: "本体 B" }),
  );
  await waitFor(() => expect(job.takes).toHaveLength(3));
  expect(modelMenu()).toBeNull();
  expect(document.activeElement).toBe(anotherOf(detail()));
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

  await waitFor(() => expect(shownOrder(detail())).toEqual([1, 2, 4, 3, 5]));
  expect(named(detail())).toEqual(["本体 A", "本体 B"]);
  for (const lead of detail().querySelectorAll(".takes .lead")) {
    expect(lead.children).toHaveLength(2);
    expect(lead.querySelector(".model")?.getAttribute("aria-hidden")).toBe(
      "true",
    );
  }
  expect(pillName(detail(), 3)).toBe("候補 3・本体 B・順番待ち");
  expect(pillName(detail(), 1)).toBe("候補 1・本体 A・出来た・採用");
  await pressPick(detail(), 2);
  await press("ArrowRight");
  expect(checked(detail(), 4)).toBe(true);
  await press("ArrowRight");
  expect(checked(detail(), 3)).toBe(true);
  await fireEvent.click(within(detail()).getByText("詳しく"));
  const lines = [...detail().querySelectorAll(".lines .meta")].map(
    (one) => one.textContent,
  );
  expect(lines[2]).toMatch(/^候補 3・本体 B・seed \d+$/);
  expect(detail().querySelector(".made")?.textContent).toBe(
    "本体 B（20 step・lcm・beta・音量 -6 dB）",
  );
});

it("the takes go by the order the desk offers the models in, whichever take came first, and the arrows go so", async () => {
  const job = desk.has("順番の動画", "takes-models");
  job.takes = job.takes.filter((take) => take.n !== 1);
  await ready(desk);
  const card = () => cardOf("順番の動画");
  await waitFor(card);
  await unfold(card());
  expect(shownOrder(detail())).toEqual([3, 2]);
  expect(named(detail())).toEqual(["本体 A", "本体 B"]);
  await pressPick(detail(), 3);
  await press("ArrowRight");
  expect(checked(detail(), 2)).toBe(true);
});

it("a desk of one model offers no other model to make a take with", async () => {
  desk = fakeDesk({ info: "info.one" });
  await ready(desk);
  const job = await order(desk, "一つのモデル");
  await made(desk, job.id);
  const card = () => cardOf("一つのモデル");
  await unfold(card());
  expect(anotherOf(detail())).toBeNull();
  await fireEvent.click(againOf(detail()));
  await waitFor(() => expect(job.takes).toHaveLength(2));
  expect(asked(job.id)).toEqual([
    [`POST /api/jobs/${job.id}/takes`, { model: "unet" }],
  ]);
});

it("a take whose model the desk no longer offers is turned to, adopted, settled on and deleted, and is neither made once more nor made again", async () => {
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
  expect(named(detail())).toEqual(["本体 A", "本体 B"]);
  expect(anotherOf(detail())).toBeNull();
  await pressPick(detail(), 2);
  await waitFor(() => expect(checked(detail(), 2)).toBe(true));
  const once = againOf(detail()) as HTMLButtonElement;
  expect(once.disabled).toBe(true);
  expect(once.title).toBe(
    "同じ内容でもう一度作る（このモデルは今は選べません）",
  );
  await pressPick(detail(), 1);
  await waitFor(() => expect(once.disabled).toBe(false));
  expect(pickOf(detail(), 4).title).toBe(
    "候補 4・本体 B・ComfyUI で動画を作れませんでした（中クリックで削除・右クリックでメニュー）",
  );
  await menuOf(detail(), 4);
  expect(takeItem("作り直す").getAttribute("aria-disabled")).toBe("true");
  expect(takeItem("作り直す").textContent).toContain(
    "このモデルは今は選べません",
  );
  await press("Escape");
  await doubleClick(detail(), 4);
  await press("Enter");
  expect(await wheel(pickOf(detail(), 4))).toBe(true);
  await waitFor(() =>
    expect(
      within(detail()).queryByRole("radio", { name: /^候補 4・/ }),
    ).toBeNull(),
  );
  desk.leads("PATCH /api/jobs/{}", "jobs.takes-models");
  await doubleClick(detail(), 2);
  await waitFor(() => expect(asked(job.id)).toHaveLength(2));
  await menuOf(detail(), 2);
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
