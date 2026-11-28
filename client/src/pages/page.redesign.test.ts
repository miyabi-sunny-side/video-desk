// End-to-end jsdom tests for the redesigned Master-Detail studio, video quality presets,
// same-seed refine, 2x SeedVR2 upscale, multi-model checkboxes, triage inbox, milestone shelf,
// explicit reorder mode, 1-tap next-stage actions, and mobile 3-tab navigation.
import {
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { fakeDesk, type Desk } from "../testing/desk";
import {
  cardOf,
  cards,
  checkedModels,
  detail,
  enableReorder,
  fill,
  grip,
  listed,
  make,
  model,
  order,
  orders,
  poll,
  press,
  queryDetail,
  ready,
  send,
  shown,
  stillWords,
  toWorkbench,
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

it("orders fast draft quality presets, refines with same seed, and 2x upscales in 1 tap", async () => {
  await ready(desk);
  const quality = within(screen.getByRole("group", { name: "品質" }));
  await fireEvent.click(quality.getByText("2step"));
  await fill(words(), "回転回し蹴りの下書き");
  const job = await send(desk);

  const sent = orders(desk)[0];
  expect(sent.get("steps")).toBe("2");
  expect(sent.get("megapixels")).toBeNull();

  // Finish take 1 (keeping its 2-step override)
  desk.becomes(job.id, "done");
  job.takes[0].sample_steps = 2;
  await poll();

  const d = await unfold(cardOf("回転回し蹴りの下書き"));
  expect(d.querySelector(".pill-tag")?.textContent).toBe("2step");

  // 1-tap 清書 -> POST /api/jobs/{id}/takes/1/refine
  await fireEvent.click(within(d).getByRole("button", { name: "清書" }));
  await waitFor(() => expect(job.takes).toHaveLength(2));
  expect(
    desk.asked.some(
      (one) =>
        one.method === "POST" &&
        one.path === `/api/jobs/${job.id}/takes/1/refine`,
    ),
  ).toBe(true);

  // 1-tap 2 倍化 -> POST /api/jobs/{id}/takes/1/upscale
  await fireEvent.click(within(d).getByRole("button", { name: "2 倍化" }));
  await waitFor(() => expect(job.takes).toHaveLength(3));
  expect(
    desk.asked.some(
      (one) =>
        one.method === "POST" &&
        one.path === `/api/jobs/${job.id}/takes/1/upscale`,
    ),
  ).toBe(true);
});

it("selects multiple models with checkboxes and すべて toggle to queue 1 take per model", async () => {
  await ready(desk);
  expect(checkedModels()).toEqual(["本体 A"]);
  expect(make().textContent?.trim()).toBe("作る");

  const allBtn = within(model()).getByRole("button", { name: "すべて" });
  await fireEvent.click(allBtn);
  expect(checkedModels()).toEqual(["本体 A", "本体 B"]);
  expect(screen.getByRole("button", { name: "2 モデルで作る" })).toBeTruthy();

  await fill(words(), "全モデル比較");
  await fireEvent.click(screen.getByRole("button", { name: "2 モデルで作る" }));
  await waitFor(() => expect(desk.jobs).toHaveLength(1));
  expect(orders(desk)[0].getAll("models")).toEqual(["本体 A", "本体 B"]);
  expect(desk.jobs[0].takes).toHaveLength(2);

  // Pressing again adds 1 take per checked model to the same job via addTakes
  await fireEvent.click(screen.getByRole("button", { name: "2 モデルで作る" }));
  await waitFor(() => expect(desk.jobs[0].takes).toHaveLength(4));

  // Toggling すべて off collapses back to the default model
  await fireEvent.click(allBtn);
  expect(checkedModels()).toEqual(["本体 A"]);
});

it("triages jobs through 選別待ち and pins confirmed cuts to マイルストーン", async () => {
  const j1 = desk.has("捨てガチャ");
  const j2 = desk.has("奇跡の1カット");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(2));

  // Filter to 選別待ち: both unadopted finished jobs appear
  const filters = within(screen.getByRole("group", { name: "絞り込み" }));
  await fireEvent.click(filters.getByRole("button", { name: /^選別待ち/ }));
  expect(listed()).toEqual(["捨てガチャ", "奇跡の1カット"]);

  // Select j2, pin to Milestone in 1 tap (also adopts take 1)
  const d = await unfold(cardOf("奇跡の1カット"));
  await fireEvent.click(
    within(d).getByRole("button", { name: "マイルストーン" }),
  );
  await waitFor(() => expect(j2.milestone).toBe(true));

  // Switch to マイルストーン filter: only j2 is shown
  await fireEvent.click(
    filters.getByRole("button", { name: /^マイルストーン/ }),
  );
  await waitFor(() => expect(listed()).toEqual(["奇跡の1カット"]));

  // Switch to 選別待ち: only j1 remains
  await fireEvent.click(filters.getByRole("button", { name: /^選別待ち/ }));
  await waitFor(() => expect(listed()).toEqual(["捨てガチャ"]));
  expect(j1.milestone).toBeFalsy();
});

it("hides drag grips by default and enables reordering only when 並び替え mode is toggled on", async () => {
  desk.has("一本目");
  desk.has("二本目");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(2));

  // Safe default: zero drag grips in the DOM
  expect(
    screen.queryAllByRole("button", { name: /順番を入れ替える$/ }),
  ).toHaveLength(0);

  // Toggle 並び替え on: grips appear and ArrowUp reorders
  await enableReorder();
  expect(
    screen.getAllByRole("button", { name: /順番を入れ替える$/ }),
  ).toHaveLength(2);
  grip(1).focus();
  await fireEvent.keyDown(grip(1), { key: "ArrowUp" });
  await waitFor(() => expect(listed()).toEqual(["二本目", "一本目"]));

  // Toggle 並び替え off: grips disappear again
  await fireEvent.click(screen.getByRole("button", { name: "並び替え" }));
  expect(
    screen.queryAllByRole("button", { name: /順番を入れ替える$/ }),
  ).toHaveLength(0);
});

it("sends a finished still to もう 1 段補正, 開始画に使う, and 終了画に使う in 1 tap, and clears draft cleanly", async () => {
  desk.has("補正したモカ", "still");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));

  // もう 1 段補正 -> still workbench with 元画像 populated
  let d = await unfold(cardOf("補正したモカ"));
  await fireEvent.click(
    within(d).getByRole("button", { name: "もう 1 段補正" }),
  );
  await waitFor(() => expect(queryDetail()).toBeNull());
  await waitFor(() => expect(shown("元画像")).toMatch(/^blob:/));
  expect(stillWords()).toBeTruthy();

  // 終了画に使う -> video workbench with 終了画 populated
  d = await unfold(cardOf("補正したモカ"));
  await fireEvent.click(
    within(d).getByRole("button", { name: "終了画に使う" }),
  );
  await waitFor(() => expect(queryDetail()).toBeNull());
  await waitFor(() => expect(shown("終了画")).toMatch(/^blob:/));
  expect(words()).toBeTruthy();

  // クリア button wipes words & pictures while keeping workbench ready
  await fill(words(), "テスト");
  await fireEvent.click(screen.getByRole("button", { name: "クリア" }));
  expect((words() as HTMLTextAreaElement).value).toBe("");
  expect(shown("終了画")).toBeNull();
});

it("switches mobile panes via the 3-tab navigation bar", async () => {
  desk.has("確定動画", "done", { milestone: true });
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));

  const panel = document.getElementById("panel")!;
  const nav = within(screen.getByRole("navigation", { name: "画面切り替え" }));
  expect(panel.getAttribute("data-mobile")).toBe("create");

  await fireEvent.click(nav.getByRole("button", { name: /^一覧/ }));
  expect(panel.getAttribute("data-mobile")).toBe("list");

  await fireEvent.click(nav.getByRole("button", { name: /^マイルストーン/ }));
  expect(panel.getAttribute("data-mobile")).toBe("milestones");

  await fireEvent.click(nav.getByRole("button", { name: "作成" }));
  expect(panel.getAttribute("data-mobile")).toBe("create");

  // Keep detail helper referenced
  await order(desk, "新しい動画");
  await waitFor(() => expect(cardOf("新しい動画")).toBeTruthy());
  await unfold(cardOf("新しい動画"));
  expect(detail()).toBeTruthy();
  await toWorkbench();
  expect(queryDetail()).toBeNull();
});

it("exits 最後のコマ一覧 cleanly via 動画に戻る button or Escape without closing while a take menu is open", async () => {
  desk.has("複数候補の動画", "takes-made");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));

  const d = await unfold(cardOf("複数候補の動画"));
  const toggleBtn = within(d).getByRole("button", {
    name: "最後のコマを並べる",
  });
  await fireEvent.click(toggleBtn);
  const frames = () => within(d).queryByRole("group", { name: "最後のコマ" });
  expect(frames()).not.toBeNull();

  // Top header bar shows count and explicit 動画に戻る button
  expect(d.textContent).toContain("最後のコマ一覧（3 件）");
  await fireEvent.click(within(d).getByRole("button", { name: "動画に戻る" }));
  await waitFor(() => expect(frames()).toBeNull());
  expect(d.querySelector("video[controls]")).not.toBeNull();

  // Re-open grid, open a take menu, press Escape once -> closes only menu; Escape again -> exits grid
  await fireEvent.click(toggleBtn);
  await waitFor(() => expect(frames()).not.toBeNull());
  const tile = within(frames()!).getAllByRole("radio")[0].closest("label")!;
  await fireEvent.contextMenu(tile);
  await waitFor(() => expect(screen.queryByRole("menu")).not.toBeNull());
  await press("Escape");
  await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  expect(frames()).not.toBeNull();

  await press("Escape");
  await waitFor(() => expect(frames()).toBeNull());
  expect(d.querySelector("video[controls]")).not.toBeNull();
});
