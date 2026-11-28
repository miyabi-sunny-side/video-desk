// End-to-end jsdom tests for the Director's Storyboard studio:
// purpose-driven 3-mode creation workbench, fastest-first quality presets, batch gacha rounds,
// draft-quality preservation on re-rolls, direct keyframe import, 1-tap KF->KF cut bridging,
// triage inbox, explicit reorder mode, 1-row header + ⋯ job menu, mobile 3-tab navigation,
// and bounded last-frames comparison grid.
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
  chooseFiles,
  detail,
  dialog,
  enableReorder,
  fill,
  grip,
  jobMenuAct,
  listed,
  make,
  model,
  order,
  orders,
  pickMode,
  png,
  poll,
  press,
  queryDetail,
  ready,
  send,
  shown,
  stillWords,
  switchShelf,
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

it("defaults 構図ガチャ to 爆速 0.1MP, rolls multi-model x rounds batches, and preserves draft quality on every reroll", async () => {
  await ready(desk);
  expect(checkedModels()).toEqual(["本体 A"]);
  expect(make().textContent?.trim()).toBe("ガチャを回す");
  expect(screen.getByText("詳しい設定（品質：爆速 0.1MP）")).toBeTruthy();

  // Select all models (2) x 3 rounds = 6 takes in 1 tap
  const allBtn = within(model()).getByRole("button", { name: "すべて" });
  await fireEvent.click(allBtn);
  expect(checkedModels()).toEqual(["本体 A", "本体 B"]);
  const rounds = within(screen.getByRole("group", { name: "回数" }));
  await fireEvent.click(rounds.getByText("3 回"));
  expect(screen.getByRole("button", { name: "6 本ガチャを回す" })).toBeTruthy();

  await fill(words(), "構図ガチャ連打");
  await fireEvent.click(
    screen.getByRole("button", { name: "6 本ガチャを回す" }),
  );
  await waitFor(() => expect(desk.jobs).toHaveLength(1));
  const sent = orders(desk)[0];
  expect(sent.getAll("models")).toEqual(["本体 A", "本体 B"]);
  expect(sent.get("steps")).toBe("4");
  expect(sent.get("megapixels")).toBe("0.1");
  expect(sent.get("count")).toBe("3");
  expect(desk.jobs[0].takes).toHaveLength(6);

  // Open detail and verify re-roll bar preserves 爆速 0.1MP (NEVER runs full production!)
  const job = desk.jobs[0];
  await waitFor(() => expect(cards()).toHaveLength(1));
  const d = await unfold(cardOf("構図ガチャ連打"));
  expect(within(d).getByText("爆速 0.1MP")).toBeTruthy();

  await fireEvent.click(within(d).getByRole("button", { name: "＋1 本" }));
  await waitFor(() => expect(job.takes).toHaveLength(7));
  await fireEvent.click(within(d).getByRole("button", { name: "＋3 本" }));
  await waitFor(() => expect(job.takes).toHaveLength(10));
  await fireEvent.click(
    within(d).getByRole("button", { name: "全モデル ＋1 巡" }),
  );
  await waitFor(() => expect(job.takes).toHaveLength(12));

  const takeRequests = desk.asked
    .filter(
      (one) =>
        one.method === "POST" && one.path === `/api/jobs/${job.id}/takes`,
    )
    .map((one) => one.body);
  expect(takeRequests).toEqual([
    { model: "本体 A", steps: 4, megapixels: 0.1 },
    { model: "本体 A", steps: 4, megapixels: 0.1, count: 3 },
    { models: ["本体 A", "本体 B"], steps: 4, megapixels: 0.1 },
  ]);

  // Toggling すべて off collapses back to default model
  await toWorkbench();
  await fireEvent.click(allBtn);
  expect(checkedModels()).toEqual(["本体 A"]);
});

it("orders 2step draft via 詳しい設定 (fastest-first), refines with same seed, and 2x upscales in 1 tap", async () => {
  await ready(desk);
  await fireEvent.click(screen.getByText(/^詳しい設定/));
  const quality = within(screen.getByRole("group", { name: "品質" }));
  const labels = quality
    .getAllByRole("radio")
    .map((r) => r.closest("label")?.textContent?.trim());
  expect(labels).toEqual([
    "爆速 0.1MP",
    "軽量 0.2MP",
    "2step",
    "4step",
    "本番",
  ]);
  await fireEvent.click(quality.getByText("2step"));
  await fill(words(), "回転回し蹴りの下書き");
  const job = await send(desk);

  const sent = orders(desk)[0];
  expect(sent.get("steps")).toBe("2");
  expect(sent.get("megapixels")).toBeNull();

  desk.becomes(job.id, "done");
  job.takes[0].sample_steps = 2;
  await poll();

  const d = await unfold(cardOf("回転回し蹴りの下書き"));
  expect(d.querySelector(".pill-tag")?.textContent).toBe("2step");

  await fireEvent.click(within(d).getByRole("button", { name: "清書" }));
  await waitFor(() => expect(job.takes).toHaveLength(2));
  expect(
    desk.asked.some(
      (one) =>
        one.method === "POST" &&
        one.path === `/api/jobs/${job.id}/takes/1/refine`,
    ),
  ).toBe(true);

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

it("builds a Storyboard by importing 2 keyframes directly and bridging KF 1 -> KF 2 in 1 tap", async () => {
  await ready(desk);
  // Empty label opens on Storyboard with welcoming import CTA
  const sb = () => screen.getByRole("region", { name: "絵コンテ" });
  expect(
    await screen.findByRole("button", { name: "画像からキーフレーム追加" }),
  ).toBeTruthy();

  // Import KF 1 from file via Picker
  await fireEvent.click(
    within(sb()).getByRole("button", { name: "画像からキーフレーム追加" }),
  );
  let picker = dialog("キーフレームにする画像を選ぶ");
  await fireEvent.click(
    within(picker).getByRole("button", { name: "ファイルから" }),
  );
  await chooseFiles([png("kf1.png")]);
  expect(await within(sb()).findByText("KF 1")).toBeTruthy();
  expect(desk.jobs).toHaveLength(1);

  // Import KF 2 from depot
  await fireEvent.click(
    within(sb()).getByRole("button", { name: "キーフレーム追加" }),
  );
  picker = dialog("キーフレームにする画像を選ぶ");
  await fireEvent.click(
    await within(picker).findByRole("button", { name: "執務室" }),
  );
  expect(await within(sb()).findByText("KF 2")).toBeTruthy();
  expect(desk.jobs).toHaveLength(2);

  // 1-tap bridge button between KF 1 and KF 2
  const bridgeBtn = within(sb()).getByRole("button", {
    name: "KF 1 → KF 2 の本動画を作る",
  });
  await fireEvent.click(bridgeBtn);
  await waitFor(() => expect(shown("開始画")).toMatch(/^blob:/));
  await waitFor(() => expect(shown("終了画")).toMatch(/^blob:/));
  expect(
    screen.getByRole<HTMLInputElement>("radio", { name: "本動画" }).checked,
  ).toBe(true);
  expect(screen.getByText("詳しい設定（品質：2step）")).toBeTruthy();
  expect(screen.getByText("絵コンテ：KF 1 → KF 2 の本動画")).toBeTruthy();

  await fill(words(), "振り向いて笑顔になる");
  const cut = await send(desk);
  const sent = orders(desk)[0];
  expect(sent.get("steps")).toBe("2");
  expect(sent.get("between_first")).toBe(desk.jobs[0].id);
  expect(sent.get("between_last")).toBe(desk.jobs[1].id);
  expect(cut.between).toEqual([desk.jobs[0].id, desk.jobs[1].id]);

  // Cut appears right between KF 1 and KF 2 on the Storyboard!
  await waitFor(() =>
    expect(within(sb()).getByText("カット 1→2")).toBeTruthy(),
  );

  // Open the cut from Storyboard and confirm it
  desk.becomes(cut.id, "done");
  await poll();
  await fireEvent.click(
    sb().querySelector<HTMLElement>(`[data-cut="${cut.id}"] .cut-main`)!,
  );
  const d = detail();
  expect(within(d).getByText("本動画カット")).toBeTruthy();
  await fireEvent.click(
    within(d).getByRole("button", { name: "絵コンテに確定" }),
  );
  await waitFor(() => expect(cut.milestone).toBe(true));
});

it("triages jobs through 選別待ち and pins confirmed cuts to 絵コンテ", async () => {
  const j1 = desk.has("捨てガチャ");
  const j2 = desk.has("奇跡の1カット");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(2));

  await switchShelf("選別待ち");
  expect(listed()).toEqual(["捨てガチャ", "奇跡の1カット"]);

  const d = await unfold(cardOf("奇跡の1カット"));
  await fireEvent.click(
    within(d).getByRole("button", { name: "絵コンテに確定" }),
  );
  await waitFor(() => expect(j2.milestone).toBe(true));

  await switchShelf("絵コンテ");
  const sb = screen.getByRole("region", { name: "絵コンテ" });
  expect(sb.textContent).toContain("奇跡の1カット");

  await switchShelf("選別待ち");
  await waitFor(() => expect(listed()).toEqual(["捨てガチャ"]));
  expect(j1.milestone).toBeFalsy();
});

it("hides drag grips by default and enables reordering only when 並び替え mode is toggled on", async () => {
  desk.has("一本目");
  desk.has("二本目");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(2));

  expect(
    screen.queryAllByRole("button", { name: /順番を入れ替える$/ }),
  ).toHaveLength(0);

  await enableReorder();
  expect(
    screen.getAllByRole("button", { name: /順番を入れ替える$/ }),
  ).toHaveLength(2);
  grip(1).focus();
  await fireEvent.keyDown(grip(1), { key: "ArrowUp" });
  await waitFor(() => expect(listed()).toEqual(["二本目", "一本目"]));

  await fireEvent.click(screen.getByRole("button", { name: "並び替え" }));
  expect(
    screen.queryAllByRole("button", { name: /順番を入れ替える$/ }),
  ).toHaveLength(0);
});

it("sends a finished still to もう 1 段補正 or ここから構図ガチャ, isolates job delete in ⋯ menu, and clears draft", async () => {
  desk.has("補正したモカ", "still");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));

  let d = await unfold(cardOf("補正したモカ"));
  await fireEvent.click(
    within(d).getByRole("button", { name: "もう 1 段補正" }),
  );
  await waitFor(() => expect(queryDetail()).toBeNull());
  await waitFor(() => expect(shown("元画像")).toMatch(/^blob:/));
  expect(stillWords()).toBeTruthy();

  d = await unfold(cardOf("補正したモカ"));
  await fireEvent.click(
    within(d).getByRole("button", { name: "ここから構図ガチャ" }),
  );
  await waitFor(() => expect(queryDetail()).toBeNull());
  await waitFor(() => expect(shown("開始画")).toMatch(/^blob:/));
  expect(words()).toBeTruthy();

  await pickMode("本動画");
  await fill(words(), "テスト");
  await fireEvent.click(screen.getByRole("button", { name: "クリア" }));
  expect((words() as HTMLTextAreaElement).value).toBe("");
  expect(shown("開始画")).toBeNull();

  // Delete isolated in header ⋯ menu
  d = await unfold(cardOf("補正したモカ"));
  await jobMenuAct(d, "この仕事を丸ごと消す");
  expect(screen.getByRole("dialog", { name: "静止画を消す" })).toBeTruthy();
  await press("Escape");
});

it("switches mobile panes via the 3-tab navigation bar (作成 / 絵コンテ / 作業場)", async () => {
  desk.has("確定動画", "done", { milestone: true });
  await ready(desk);
  const panel = document.getElementById("panel")!;
  const nav = within(screen.getByRole("navigation", { name: "画面切り替え" }));
  expect(panel.getAttribute("data-mobile")).toBe("create");

  await fireEvent.click(nav.getByRole("button", { name: /^絵コンテ/ }));
  expect(panel.getAttribute("data-mobile")).toBe("storyboard");

  await fireEvent.click(nav.getByRole("button", { name: /^作業場/ }));
  expect(panel.getAttribute("data-mobile")).toBe("list");
  await waitFor(() => expect(cards()).toHaveLength(1));

  await fireEvent.click(nav.getByRole("button", { name: "作成" }));
  expect(panel.getAttribute("data-mobile")).toBe("create");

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

  expect(d.textContent).toContain("最後のコマ一覧（3 件）");
  await fireEvent.click(within(d).getByRole("button", { name: "動画に戻る" }));
  await waitFor(() => expect(frames()).toBeNull());
  expect(d.querySelector("video[controls]")).not.toBeNull();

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
