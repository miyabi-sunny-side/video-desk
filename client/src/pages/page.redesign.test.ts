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
  addLabel,
  asking,
  cardOf,
  cards,
  checkedModels,
  chooseFiles,
  chooseModel,
  detail,
  dialog,
  enableReorder,
  fill,
  grip,
  jobMenuAct,
  listed,
  make,
  model,
  open,
  opener,
  order,
  orders,
  pickMode,
  pictureInto,
  png,
  poll,
  press,
  queryDetail,
  ready,
  send,
  setting,
  shown,
  stillWords,
  switchShelf,
  tab,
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

it("defaults ラフ動画 to 2step with match ref_image_size, rolls multi-model x rounds batches, and preserves draft quality on every reroll", async () => {
  await ready(desk);
  expect(checkedModels()).toEqual(["本体 A"]);
  expect(make().textContent?.trim()).toBe("ラフ動画を撮る");
  expect(screen.getByText("詳しい設定（品質：2step）")).toBeTruthy();

  // Select all models (2) x 3 rounds = 6 takes in 1 tap
  const allBtn = within(model()).getByRole("button", { name: "すべて" });
  await fireEvent.click(allBtn);
  expect(checkedModels()).toEqual(["本体 A", "本体 B"]);
  const rounds = within(screen.getByRole("group", { name: "回数" }));
  await fireEvent.click(rounds.getByText("3 回"));
  expect(
    screen.getByRole("button", { name: "ラフ動画を 6 テイク撮る" }),
  ).toBeTruthy();

  await fill(words(), "構図ガチャ連打");
  await fireEvent.click(
    screen.getByRole("button", { name: "ラフ動画を 6 テイク撮る" }),
  );
  await waitFor(() => expect(desk.jobs).toHaveLength(1));
  const sent = orders(desk)[0];
  expect(sent.getAll("models")).toEqual(["本体 A", "本体 B"]);
  expect(sent.get("steps")).toBe("2");
  expect(sent.get("megapixels")).toBeNull();
  expect(sent.get("ref_image_size")).toBeNull();
  expect(sent.get("count")).toBe("3");
  expect(desk.jobs[0].takes).toHaveLength(6);

  // Open detail and verify re-roll bar preserves 2step (NEVER runs full production!)
  const job = desk.jobs[0];
  await waitFor(() => expect(cards()).toHaveLength(1));
  const d = await unfold(cardOf("構図ガチャ連打"));
  expect(d.querySelector(".reroll-quality")?.textContent).toBe("2step");
  expect(within(d).queryByRole("button", { name: "次の選別へ" })).toBeNull();

  await fireEvent.click(within(d).getByRole("button", { name: "＋1" }));
  await waitFor(() => expect(job.takes).toHaveLength(7));
  await fireEvent.click(within(d).getByRole("button", { name: "＋3" }));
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
    { model: "本体 A", steps: 2 },
    { model: "本体 A", steps: 2, count: 3 },
    { models: ["本体 A", "本体 B"], steps: 2 },
  ]);

  // Toggling すべて off collapses back to default model
  await toWorkbench();
  await fireEvent.click(allBtn);
  expect(checkedModels()).toEqual(["本体 A"]);
});

it("selects match/max ref_image_size x 2/4/標準 via 詳しい設定 (without 0.1MP/0.2MP), refines cut with same seed, and 2x upscales in 1 tap", async () => {
  await ready(desk);
  await pickMode("本動画カット");
  await fireEvent.click(screen.getByText(/^詳しい設定/));
  expect(screen.queryByRole("group", { name: "解像度" })).toBeNull();
  const refSize = within(screen.getByRole("group", { name: "設定画サイズ" }));
  const steps = within(screen.getByRole("group", { name: "ステップ" }));
  expect(
    refSize
      .getAllByRole("radio")
      .map((r) => r.closest("label")?.textContent?.trim()),
  ).toEqual(["match", "max"]);
  expect(
    steps
      .getAllByRole("radio")
      .map((r) => r.closest("label")?.textContent?.trim()),
  ).toEqual(["2step", "4step", "標準"]);
  // Default is match; switching to max updates summary and sends ref_image_size=max
  expect(
    refSize.getByRole<HTMLInputElement>("radio", { name: "match" }).checked,
  ).toBe(true);
  await fireEvent.click(refSize.getByText("max"));
  expect(
    screen.getByText("詳しい設定（品質：2step・設定画 max）"),
  ).toBeTruthy();
  await fill(words(), "回転回し蹴りの下書き");
  const job = await send(desk);

  const sent = orders(desk)[0];
  expect(sent.get("cut")).toBe("true");
  expect(sent.get("steps")).toBe("2");
  expect(sent.get("megapixels")).toBeNull();
  expect(sent.get("ref_image_size")).toBe("max");

  desk.becomes(job.id, "done");
  job.takes[0].sample_steps = 2;
  job.takes[0].ref_image_size = "max";
  await poll();

  const d = await unfold(cardOf("回転回し蹴りの下書き"));
  expect(
    [...d.querySelectorAll(".pill-tag")].map((el) => el.textContent),
  ).toEqual(["2step", "設定画 max"]);
  expect(within(d).getByText("2step・設定画 max")).toBeTruthy();
  // On a 2step draft cut, 清書 opens the chained modal instead of showing a separate 2 倍化 button.
  expect(within(d).queryByRole("button", { name: "2 倍化" })).toBeNull();

  await fireEvent.click(within(d).getByRole("button", { name: "清書" }));
  let modal = dialog("清書");
  expect(
    within(modal).getByRole<HTMLInputElement>("checkbox", {
      name: /標準ステップ清書（8step）/,
    }).checked,
  ).toBe(true);
  expect(
    within(modal).getByRole<HTMLInputElement>("checkbox", {
      name: /解像度 2 倍化/,
    }).checked,
  ).toBe(true);
  await fireEvent.click(within(modal).getByRole("button", { name: "実行" }));
  await waitFor(() => expect(job.takes).toHaveLength(2));
  expect(
    desk.asked.find(
      (one) =>
        one.method === "POST" &&
        one.path === `/api/jobs/${job.id}/takes/1/refine`,
    )?.body,
  ).toEqual({ upscale: true });
  expect(job.takes[1].upscale).toBe(true);

  // Unchecking 2 倍化 queues 8step-only refine; once done, that full-step take offers direct 2 倍化.
  await fireEvent.click(within(d).getByRole("button", { name: "清書" }));
  modal = dialog("清書");
  await fireEvent.click(
    within(modal).getByRole("checkbox", { name: /解像度 2 倍化/ }),
  );
  await fireEvent.click(within(modal).getByRole("button", { name: "実行" }));
  await waitFor(() => expect(job.takes).toHaveLength(3));
  const refineCalls = desk.asked.filter(
    (one) =>
      one.method === "POST" &&
      one.path === `/api/jobs/${job.id}/takes/1/refine`,
  );
  expect(refineCalls).toHaveLength(2);
  expect(refineCalls[1].body).toBeUndefined();

  job.takes[2].phase = "done";
  job.takes[2].video = "tmp/refined-take3.mp4";
  await poll();
  await fireEvent.click(within(d).getByRole("radio", { name: /テイク 3/ }));
  await fireEvent.click(within(d).getByRole("button", { name: "2 倍化" }));
  await waitFor(() => expect(job.takes).toHaveLength(4));
  expect(
    desk.asked.some(
      (one) =>
        one.method === "POST" &&
        one.path === `/api/jobs/${job.id}/takes/3/upscale`,
    ),
  ).toBe(true);
});

it("builds a Storyboard by importing 2 keyframes directly and bridging KF 1 -> KF 2 in 1 tap", async () => {
  await ready(desk);
  // Empty label opens on Storyboard with welcoming import CTA
  const sb = () => screen.getByRole("region", { name: "絵コンテ" });
  expect(
    await screen.findByRole("button", { name: "画像から KF を追加" }),
  ).toBeTruthy();

  // Import KF 1 from file via Picker
  await fireEvent.click(
    within(sb()).getByRole("button", { name: "画像から KF を追加" }),
  );
  let picker = dialog("キーフレームにする画像を選ぶ");
  await fireEvent.click(
    within(picker).getByRole("button", { name: "ファイルから" }),
  );
  await chooseFiles([png("kf1.png")]);
  expect(await within(sb()).findByText("KF 1")).toBeTruthy();
  expect(desk.jobs).toHaveLength(1);

  // Import KF 2 from asset library
  await fireEvent.click(
    within(sb()).getByRole("button", { name: "KF を追加" }),
  );
  picker = dialog("キーフレームにする画像を選ぶ");
  await fireEvent.click(
    await within(picker).findByRole("button", { name: "office.png" }),
  );
  expect(await within(sb()).findByText("KF 2")).toBeTruthy();
  expect(desk.jobs).toHaveLength(2);

  // 1-tap bridge button between KF 1 and KF 2
  const bridgeBtn = within(sb()).getByRole("button", {
    name: "KF 1 → KF 2 の本動画カットを撮る",
  });
  await fireEvent.click(bridgeBtn);
  await waitFor(() => expect(shown("開始画")).toMatch(/^blob:/));
  await waitFor(() => expect(shown("終了画")).toMatch(/^blob:/));
  expect(
    screen.getByRole<HTMLInputElement>("radio", { name: "本動画カット" })
      .checked,
  ).toBe(true);
  expect(screen.getByText("詳しい設定（品質：2step）")).toBeTruthy();
  expect(screen.getByText("絵コンテ：KF 1 → KF 2 の本動画カット")).toBeTruthy();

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
  await fireEvent.click(within(d).getByRole("button", { name: "カット OK" }));
  await waitFor(() => expect(cut.milestone).toBe(true));
});

it("triages jobs through 選別待ち, hides カット OK on ラフ動画 main bar, and hides promoted items from 作業場", async () => {
  const j1 = desk.has("捨てガチャ");
  const j2 = desk.has("奇跡の1カット");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(2));

  await switchShelf("選別待ち");
  expect(listed()).toEqual(["捨てガチャ", "奇跡の1カット"]);

  // ラフ動画 hides カット OK from the main action bar to avoid confusion, keeping promotion in ⋯ menu
  const d = await unfold(cardOf("奇跡の1カット"));
  expect(within(d).getByText("ラフ動画")).toBeTruthy();
  expect(within(d).queryByRole("button", { name: "カット OK" })).toBeNull();
  await jobMenuAct(d, "本編カットとして絵コンテに載せる");
  await waitFor(() => expect(j2.milestone).toBe(true));

  await switchShelf("絵コンテ");
  const sb = screen.getByRole("region", { name: "絵コンテ" });
  expect(sb.textContent).toContain("奇跡の1カット");

  // Promoted item disappears from both 選別待ち and 作業場 (accident prevention)
  await switchShelf("選別待ち");
  await waitFor(() => expect(listed()).toEqual(["捨てガチャ"]));
  await switchShelf("作業場");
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

it("sends a finished still to もう 1 段補正 or ここからラフ動画, isolates job delete in ⋯ menu, and clears draft", async () => {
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
    within(d).getByRole("button", { name: "ここからラフ動画" }),
  );
  await waitFor(() => expect(queryDetail()).toBeNull());
  await waitFor(() => expect(shown("開始画")).toMatch(/^blob:/));
  expect(words()).toBeTruthy();

  await pickMode("本動画カット");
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

it("renders desktop-only 2-column workspace without mobile 3-tab navigation bar", async () => {
  desk.has("確定動画", "done", { milestone: true });
  desk.has("作業中の動画");
  await ready(desk);
  expect(screen.queryByRole("navigation", { name: "画面切り替え" })).toBeNull();
  const sb = await screen.findByRole("region", { name: "絵コンテ" });
  expect(sb.textContent).toContain("確定動画");

  await switchShelf("作業場");
  await waitFor(() => expect(listed()).toEqual(["作業中の動画"]));

  await order(desk, "新しい動画");
  await waitFor(() => expect(cardOf("新しい動画")).toBeTruthy());
  await unfold(cardOf("新しい動画"));
  expect(detail()).toBeTruthy();
  expect(
    within(detail()).queryByRole("button", { name: "次の選別へ" }),
  ).toBeNull();
  await toWorkbench();
  expect(queryDetail()).toBeNull();
});

it("promotes KF候補 via KF に採用 (hiding from 作業場) and warns about linked cuts when deleting a KF", async () => {
  const kf1 = desk.has("開始 KF候補", "still");
  const kf2 = desk.has("終了 KF", "still", { milestone: true });
  await ready(desk);
  // Label with an existing KF opens on 絵コンテ; switching to 作業場 hides promoted kf2
  await screen.findByRole("region", { name: "絵コンテ" });
  await switchShelf("作業場");
  await waitFor(() => expect(listed()).toEqual(["開始 KF候補"]));

  const d = await unfold(cardOf("開始 KF候補"));
  expect(within(d).getByText("KF候補")).toBeTruthy();
  await fireEvent.click(within(d).getByRole("button", { name: "KF に採用" }));
  await waitFor(() => expect(kf1.milestone).toBe(true));

  // Both KFs are now in 絵コンテ and hidden from 作業場
  await waitFor(() => expect(cards()).toHaveLength(0));
  await switchShelf("絵コンテ");
  const sb = screen.getByRole("region", { name: "絵コンテ" });
  expect(within(sb).getByText("KF 1")).toBeTruthy();
  expect(within(sb).getByText("KF 2")).toBeTruthy();

  // Add a bridging cut linked to kf1 -> kf2, then try deleting kf1
  desk.has("つなぎ本動画", "done", { between: [kf1.id, kf2.id] });
  await poll();
  await fireEvent.click(
    sb.querySelector<HTMLElement>(`[data-keyframe="${kf1.id}"] .kf-main`)!,
  );
  await jobMenuAct(detail(), "この仕事を丸ごと消す");
  const modal = screen.getByRole("dialog", { name: "静止画を消す" });
  expect(modal.querySelector(".confirm")?.textContent).toContain(
    "この KF に紐付く本動画カットが 1 件あります。削除すると絵コンテの紐付けが外れます（動画自体は残ります）。",
  );
  await press("Escape");
});

it("supports right-click context menu on 作業場 rows (プロンプトと設定画をコピー without clearing frames, and 削除)", async () => {
  desk.has("KF1", "still", { milestone: true });
  desk.has("KF2", "still", { milestone: true });
  const refJob = desk.has("参考ラフ", "done", {
    setting: "夕暮れの屋上、制服姿のモカ",
  });
  const multi = desk.has("複数テイクのラフ", "takes-all-made");
  await ready(desk);

  // Set up a bridging 本動画カット (KF 1 -> KF 2) first
  const sb = await screen.findByRole("region", { name: "絵コンテ" });
  await fireEvent.click(
    within(sb).getByRole("button", {
      name: "KF 1 → KF 2 の本動画カットを撮る",
    }),
  );
  await waitFor(() => expect(shown("開始画")).toMatch(/^blob:/));
  await waitFor(() => expect(shown("終了画")).toMatch(/^blob:/));
  const startBefore = shown("開始画");
  const endBefore = shown("終了画");

  // Right-click 参考ラフ in 作業場 -> プロンプトと設定画をコピー keeps 開始画/終了画 & bridge banner!
  await switchShelf("作業場");
  await fireEvent.contextMenu(opener(cardOf("参考ラフ")));
  const menu = await screen.findByRole("menu", { name: "仕事の操作" });
  await fireEvent.click(
    within(menu).getByRole("menuitem", { name: "プロンプトと設定画をコピー" }),
  );
  await waitFor(() =>
    expect((words() as HTMLTextAreaElement).value).toBe("参考ラフ"),
  );
  expect((setting() as HTMLTextAreaElement).value).toBe(
    "夕暮れの屋上、制服姿のモカ",
  );
  expect(shown("開始画")).toBe(startBefore);
  expect(shown("終了画")).toBe(endBefore);
  expect(screen.getByText("絵コンテ：KF 1 → KF 2 の本動画カット")).toBeTruthy();

  // Right-click 1-take row -> 削除 deletes immediately without modal
  await fireEvent.contextMenu(opener(cardOf("参考ラフ")));
  const menu2 = await screen.findByRole("menu", { name: "仕事の操作" });
  await fireEvent.click(within(menu2).getByRole("menuitem", { name: "削除" }));
  await waitFor(() => expect(listed()).toEqual(["複数テイクのラフ"]));
  expect(asking()).toBeNull();
  expect(
    desk.asked.some(
      (one) => one.method === "DELETE" && one.path === `/api/jobs/${refJob.id}`,
    ),
  ).toBe(true);

  // Right-click multi-take row -> 削除 opens confirmation modal
  await fireEvent.contextMenu(opener(cardOf("複数テイクのラフ")));
  const menu3 = await screen.findByRole("menu", { name: "仕事の操作" });
  await fireEvent.click(within(menu3).getByRole("menuitem", { name: "削除" }));
  const modal = await screen.findByRole("dialog", { name: "動画を消す" });
  expect(modal.querySelector(".confirm")?.textContent).toContain("テイク 4 件");
  await fireEvent.click(within(modal).getByRole("button", { name: "消す" }));
  await waitFor(() => expect(cards()).toHaveLength(0));
  expect(
    desk.asked.some(
      (one) => one.method === "DELETE" && one.path === `/api/jobs/${multi.id}`,
    ),
  ).toBe(true);
});

it("collapses and reopens the left column for wide video playback (<| / |>)", async () => {
  desk.has("大きく見たい動画");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));
  await unfold(cardOf("大きく見たい動画"));

  const deskEl = document.querySelector(".desk")!;
  expect(deskEl.classList.contains("collapsed")).toBe(false);
  expect(detail().classList.contains("wide")).toBe(false);

  await fireEvent.click(
    screen.getByRole("button", { name: "左カラムをたたむ" }),
  );
  expect(deskEl.classList.contains("collapsed")).toBe(true);
  expect(detail().classList.contains("wide")).toBe(true);

  await fireEvent.click(screen.getByRole("button", { name: "左カラムを開く" }));
  expect(deskEl.classList.contains("collapsed")).toBe(false);
  expect(detail().classList.contains("wide")).toBe(false);
});

it("reorders Storyboard keyframes (moving a later KF to the top as KF 1)", async () => {
  const kf1 = desk.has("元の先頭", "still", { milestone: true });
  const kf2 = desk.has("あとから追加した先頭候補", "still", {
    milestone: true,
  });
  await ready(desk);
  const sb = await screen.findByRole("region", { name: "絵コンテ" });
  expect(
    [...sb.querySelectorAll<HTMLElement>("[data-keyframe]")].map(
      (el) => el.dataset.keyframe,
    ),
  ).toEqual([kf1.id, kf2.id]);

  // Enable Storyboard reorder mode (↕) and move KF 2 up to become KF 1
  await fireEvent.click(screen.getByRole("button", { name: "並び替え" }));
  expect(sb.querySelectorAll(".kf-grip")).toHaveLength(2);
  await fireEvent.click(
    within(sb).getByRole("button", { name: "KF 2 を上へ" }),
  );
  await waitFor(() =>
    expect(
      [...sb.querySelectorAll<HTMLElement>("[data-keyframe]")].map(
        (el) => el.dataset.keyframe,
      ),
    ).toEqual([kf2.id, kf1.id]),
  );
  expect(
    desk.asked.some(
      (one) => one.method === "PUT" && one.path === "/api/labels/default/order",
    ),
  ).toBe(true);
});

it("preserves video draft setting, prompt, and pictures when switching to KF候補", async () => {
  await ready(desk);
  await fill(setting(), "白いワンピースを着た黒髪の少女");
  await fill(words(), "ゆっくり振り返る");
  await pictureInto("開始画", "開始画を選ぶ", png("start.png"));
  const startUrl = shown("開始画");

  await pickMode("KF候補");
  await fill(stillWords(), "背景を海辺に変える");
  await pickMode("ラフ動画");
  expect((setting() as HTMLTextAreaElement).value).toBe(
    "白いワンピースを着た黒髪の少女",
  );
  expect((words() as HTMLTextAreaElement).value).toBe("ゆっくり振り返る");
  expect(shown("開始画")).toBe(startUrl);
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

it("offers one-shot 清書して 1MP 化 on rough 0.2MP videos, manual archive to 保管庫, and provenance links across 保管庫", async () => {
  await ready(desk);
  // Order a rough 0.2MP 2step video (default)
  await fill(words(), "霧の森のラフ動画");
  const rough = await send(desk);
  desk.becomes(rough.id, "done");
  rough.takes[0].sample_steps = 2;
  rough.takes[0].megapixels = 0.2;
  await poll();

  const d = await unfold(cardOf("霧の森のラフ動画"));
  // Rough 0.2MP video offers single 清書して 1MP 化 instead of separate 清書 / 2 倍化
  expect(within(d).queryByRole("button", { name: "清書" })).toBeNull();
  expect(within(d).queryByRole("button", { name: "2 倍化" })).toBeNull();
  await fireEvent.click(
    within(d).getByRole("button", { name: "清書して 1MP 化" }),
  );
  await waitFor(() => expect(rough.takes).toHaveLength(2));
  expect(
    desk.asked.find(
      (one) =>
        one.method === "POST" &&
        one.path === `/api/jobs/${rough.id}/takes/1/refine`,
    )?.body,
  ).toEqual({ upscale_megapixels: 1.0 });

  // Add a KF candidate directly derived from this rough video
  const video = d.querySelector("video")!;
  Object.defineProperties(video, {
    duration: { value: 2, configurable: true },
    currentTime: { value: 1.0, writable: true, configurable: true },
    readyState: { value: 4, configurable: true },
    seeking: { value: false, configurable: true },
    videoWidth: { value: 160, configurable: true },
    videoHeight: { value: 96, configurable: true },
  });
  await fireEvent.click(
    within(d).getByRole("button", { name: "今のコマで KF候補作成" }),
  );
  await waitFor(() => expect(desk.jobs).toHaveLength(2));
  const kf = desk.jobs[1];
  expect(kf.source).toMatchObject({ job_id: rough.id, take: 1, time_secs: 1 });

  // Promoting KF does NOT auto-archive the source rough video
  await fireEvent.click(
    within(d).getByRole("button", { name: kf.instruction }),
  );
  await waitFor(() => expect(detail().dataset.job).toBe(kf.id));
  await fireEvent.click(
    within(detail()).getByRole("button", { name: "KF に採用" }),
  );
  await waitFor(() => expect(kf.milestone).toBe(true));
  expect(rough.archived).toBeUndefined();

  // Manually move rough video into 保管庫 via row context menu
  await switchShelf("作業場");
  await fireEvent.contextMenu(opener(cardOf("霧の森のラフ動画")));
  const menu = await screen.findByRole("menu", { name: "仕事の操作" });
  await fireEvent.click(
    within(menu).getByRole("menuitem", { name: "保管庫へ送る" }),
  );
  await waitFor(() => expect(rough.archived).toBe(true));
  await waitFor(() => expect(listed()).toEqual([]));

  // Rough video appears under 保管庫 tab
  await switchShelf("保管庫");
  await waitFor(() => expect(listed()).toEqual(["霧の森のラフ動画"]));

  // From the Storyboard KF, clicking 元の動画を開く jumps directly to the archived rough video
  await switchShelf("絵コンテ");
  await fireEvent.click(
    screen
      .getByRole("region", { name: "絵コンテ" })
      .querySelector<HTMLElement>(`[data-keyframe="${kf.id}"] .kf-main`)!,
  );
  await waitFor(() => expect(detail().dataset.job).toBe(kf.id));
  const provBtn = within(detail()).getByRole("button", {
    name: /元の動画を開く/,
  });
  expect(provBtn.textContent).toContain("保管庫");
  await fireEvent.click(provBtn);
  await waitFor(() => expect(detail().dataset.job).toBe(rough.id));
  expect(within(detail()).getByText("保管庫")).toBeTruthy();

  // Restore from 保管庫 via detail ⋯ menu
  await jobMenuAct(detail(), "作業場へ戻す");
  await waitFor(() => expect(rough.archived).toBeUndefined());
  await switchShelf("作業場");
  await waitFor(() => expect(listed()).toEqual(["霧の森のラフ動画"]));
});

it("auto-opens detail on submit even with left shelf collapsed, isolates per-label workspaces, and syncs URL via History API", async () => {
  const kf = desk.has("立ち絵KF", "still");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));

  // 1. Open KF detail, collapse left column (<|), click ここからラフ動画, submit -> lands straight in wide detail without reopening left column
  await unfold(cardOf("立ち絵KF"));
  await fireEvent.click(
    screen.getByRole("button", { name: "左カラムをたたむ" }),
  );
  expect(document.querySelector(".desk")?.classList.contains("collapsed")).toBe(
    true,
  );
  await fireEvent.click(
    within(detail()).getByRole("button", { name: "ここからラフ動画" }),
  );
  await waitFor(() => expect(shown("開始画")).toMatch(/^blob:/));
  expect(queryDetail()).toBeNull();
  await fill(words(), "振り向いて微笑む");
  await fireEvent.click(make());
  await waitFor(() => expect(desk.jobs).toHaveLength(2));
  const created = desk.jobs[1];
  await waitFor(() => expect(detail().dataset.job).toBe(created.id));
  expect(window.location.pathname).toBe(`/labels/default/jobs/${created.id}`);
  expect(document.querySelector(".desk")?.classList.contains("collapsed")).toBe(
    true,
  );

  // Reopen left column for multi-label & router checks
  await fireEvent.click(screen.getByRole("button", { name: "左カラムを開く" }));
  await toWorkbench();
  await chooseModel("本体 A");
  await fill(setting(), "夕方の教室");
  await fill(words(), "未分類の下書き");
  await unfold(cardOf("振り向いて微笑む"));
  expect(window.location.pathname).toBe(`/labels/default/jobs/${created.id}`);

  // 2. Add and switch to another label: workbench draft & selected page stay completely isolated
  await addLabel("企画B");
  const labelB = desk.labels.find((l) => l.name === "企画B")!.id;
  await waitFor(() =>
    expect(tab("企画B").getAttribute("aria-selected")).toBe("true"),
  );
  expect(window.location.pathname).toBe(`/labels/${labelB}`);
  expect(queryDetail()).toBeNull();
  expect((setting() as HTMLTextAreaElement).value).toBe("");
  expect((words() as HTMLTextAreaElement).value).toBe("");
  expect(shown("開始画")).toBeNull();

  await chooseModel("本体 B");
  await fill(setting(), "夜の路地裏");
  await fill(words(), "企画Bの下書き");
  await pictureInto("開始画", "開始画を選ぶ", png("alley.png"));

  // Switch back to 未分類 -> restores its open job detail AND its own workbench draft
  await fireEvent.click(tab("未分類"));
  await waitFor(() => expect(detail().dataset.job).toBe(created.id));
  expect(window.location.pathname).toBe(`/labels/default/jobs/${created.id}`);
  await toWorkbench();
  expect((setting() as HTMLTextAreaElement).value).toBe("夕方の教室");
  expect((words() as HTMLTextAreaElement).value).toBe("未分類の下書き");
  expect(checkedModels()).toEqual(["本体 A"]);

  // Switch back to 企画B -> restores its own draft & picture intact
  await fireEvent.click(tab("企画B"));
  await waitFor(() =>
    expect((words() as HTMLTextAreaElement).value).toBe("企画Bの下書き"),
  );
  expect((setting() as HTMLTextAreaElement).value).toBe("夜の路地裏");
  expect(checkedModels()).toEqual(["本体 B"]);
  expect(shown("開始画")).toMatch(/^blob:/);

  // 3. Browser Back navigates via popstate; F5 reload restores exact label & open job purely from URL (no localStorage hack)
  const bJob = await send(desk);
  await waitFor(() =>
    expect(window.location.pathname).toBe(`/labels/${labelB}/jobs/${bJob.id}`),
  );
  expect(window.localStorage.getItem("video-desk:label")).toBeNull();

  // Simulate F5 reload on /labels/:labelB/jobs/:bJob
  cleanup();
  open(desk);
  await waitFor(() => expect(detail().dataset.job).toBe(bJob.id));
  expect(tab("企画B").getAttribute("aria-selected")).toBe("true");
  expect(window.location.pathname).toBe(`/labels/${labelB}/jobs/${bJob.id}`);

  // Browser Back goes back from bJob detail to 企画B workbench
  window.history.back();
  await waitFor(() => expect(queryDetail()).toBeNull());
  expect(window.location.pathname).toBe(`/labels/${labelB}`);

  // Header app title link navigates cleanly to / (default label workbench) via History API router
  await fireEvent.click(screen.getByRole("link", { name: "video-desk" }));
  await waitFor(() =>
    expect(tab("未分類").getAttribute("aria-selected")).toBe("true"),
  );
  expect(window.location.pathname).toBe("/");
  expect(queryDetail()).toBeNull();
});

it("selects separate rough and cut upscale presets from the top-right 清書設定 modal and sends them on refine/upscale", async () => {
  desk.info.upscale_presets = [
    { name: "SeedVR2(FP16) 3B", kind: "seedvr2" },
    { name: "SeedVR2(FP16) 7B lab", kind: "seedvr2" },
    { name: "SPAN 2x", kind: "model" },
  ];
  desk.info.default_rough_upscale = "SeedVR2(FP16) 3B";
  desk.info.default_cut_upscale = "SeedVR2(FP16) 3B";

  await ready(desk);

  // Open top-right menu -> 清書設定 and pick distinct presets for rough & cut
  await fireEvent.click(screen.getByRole("button", { name: "メニュー" }));
  await fireEvent.click(screen.getByRole("button", { name: "清書設定" }));
  const settings = dialog("清書設定");
  await fireEvent.change(
    within(settings).getByLabelText("ラフ動画（1MP 化）"),
    { target: { value: "SPAN 2x" } },
  );
  await fireEvent.change(
    within(settings).getByLabelText("本動画カット（2 倍化）"),
    { target: { value: "SeedVR2(FP16) 7B lab" } },
  );
  await fireEvent.click(
    within(settings).getByRole("button", { name: "閉じる" }),
  );
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "清書設定" })).toBeNull(),
  );

  // 1. Rough 2step video uses the chosen rough preset ("SPAN 2x") and 1MP finish (never cut preset!)
  await fill(words(), "ラフ動画プリセット検証");
  const rough = await send(desk);
  expect(orders(desk)[0].get("cut")).toBeNull();
  desk.becomes(rough.id, "done");
  rough.takes[0].sample_steps = 2;
  await poll();

  let d = await unfold(cardOf("ラフ動画プリセット検証"));
  expect(within(d).getByText("ラフ動画")).toBeTruthy();
  expect(within(d).queryByRole("button", { name: "清書" })).toBeNull();
  await fireEvent.click(
    within(d).getByRole("button", { name: "清書して 1MP 化" }),
  );
  await waitFor(() => expect(rough.takes).toHaveLength(2));
  expect(
    desk.asked.find(
      (one) =>
        one.method === "POST" &&
        one.path === `/api/jobs/${rough.id}/takes/1/refine`,
    )?.body,
  ).toEqual({ upscale_megapixels: 1.0, upscale_preset: "SPAN 2x" });

  // 2. Main cut shows the active cut preset in the 清書 modal and sends it
  await toWorkbench();
  await fireEvent.click(screen.getByRole("radio", { name: "本動画カット" }));
  await fill(words(), "本動画カットプリセット検証");
  const cut = await send(desk);
  expect(orders(desk)[1].get("cut")).toBe("true");
  desk.becomes(cut.id, "done");
  cut.takes[0].sample_steps = 2;
  await poll();

  d = await unfold(cardOf("本動画カットプリセット検証"));
  expect(within(d).getByText("本動画カット")).toBeTruthy();
  expect(
    within(d).queryByRole("button", { name: "清書して 1MP 化" }),
  ).toBeNull();
  await fireEvent.click(within(d).getByRole("button", { name: "清書" }));
  const refineModal = dialog("清書");
  expect(refineModal.textContent).toContain("SeedVR2(FP16) 7B lab");
  await fireEvent.click(
    within(refineModal).getByRole("button", { name: "実行" }),
  );
  await waitFor(() => expect(cut.takes).toHaveLength(2));
  expect(
    desk.asked.find(
      (one) =>
        one.method === "POST" &&
        one.path === `/api/jobs/${cut.id}/takes/1/refine`,
    )?.body,
  ).toEqual({ upscale: true, upscale_preset: "SeedVR2(FP16) 7B lab" });
  expect(cut.takes[1].upscale_preset).toBe("SeedVR2(FP16) 7B lab");
});

it("loads prompt, setting, quality, ref_image_size, and mode back into the workbench on リテイク for fast prompt iteration", async () => {
  await ready(desk);
  await fill(setting(), "灰色の背景、スタジオ照明");
  await fill(words(), "右手を胸の高さで振る");
  const rough = await send(desk);
  desk.becomes(rough.id, "done");
  rough.takes[0].sample_steps = 4;
  rough.takes[0].ref_image_size = "max";
  await poll();

  const d = await unfold(cardOf("右手を胸の高さで振る"));
  await fireEvent.click(within(d).getByRole("button", { name: "リテイク" }));
  await waitFor(() => expect(queryDetail()).toBeNull());
  expect((setting() as HTMLTextAreaElement).value).toBe(
    "灰色の背景、スタジオ照明",
  );
  expect((words() as HTMLTextAreaElement).value).toBe("右手を胸の高さで振る");
  expect(
    screen.getByText("詳しい設定（品質：4step・設定画 max）"),
  ).toBeTruthy();

  // Rewrite prompt and submit -> creates a fresh job preserving 4step & ref_image_size=max
  await fill(words(), "右手をゆっくり大きく振る");
  const reshoot = await send(desk);
  expect(reshoot.id).not.toBe(rough.id);
  expect(reshoot.instruction).toBe("右手をゆっくり大きく振る");
  expect(orders(desk).at(-1)?.get("steps")).toBe("4");
  expect(orders(desk).at(-1)?.get("ref_image_size")).toBe("max");
});

it("shows clock for queued rows, spinner only while rendering on GPU, and blue dot when done", async () => {
  const queuedSingle = desk.has("キュー待機1本", "queued");
  const renderingSingle = desk.has("レンダリング中1本", "generating");
  const doneSingle = desk.has("完了1本", "done");
  const queuedMulti = desk.has("1本完了と待機テイク", "done");
  queuedMulti.takes.push({
    ...queuedMulti.takes[0],
    n: 2,
    phase: "queued",
    video: null,
  });
  queuedMulti.last_take = 2;
  const renderingMulti = desk.has("1本完了と生成中テイク", "done");
  renderingMulti.takes.push({
    ...renderingMulti.takes[0],
    n: 2,
    phase: "generating",
    video: null,
  });
  renderingMulti.last_take = 2;

  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(5));

  // 1-take queued -> clock icon, NO spinner, NO blue dot
  const q1 = cardOf(queuedSingle.instruction);
  expect(q1.querySelector(".state-line .clock-mark")).not.toBeNull();
  expect(q1.querySelector(".spinner")).toBeNull();
  expect(q1.querySelector(".review-dot")).toBeNull();

  // 1-take rendering -> spinner, NO clock, NO blue dot
  const r1 = cardOf(renderingSingle.instruction);
  expect(r1.querySelector(".state-line .spinner")).not.toBeNull();
  expect(r1.querySelector(".clock-mark")).toBeNull();
  expect(r1.querySelector(".review-dot")).toBeNull();

  // 1-take done -> blue dot, NO spinner, NO clock
  const d1 = cardOf(doneSingle.instruction);
  expect(d1.querySelector(".review-dot")).not.toBeNull();
  expect(d1.querySelector(".spinner")).toBeNull();
  expect(d1.querySelector(".clock-mark")).toBeNull();

  // Multi-take (1 done + 1 queued) -> clock inside .count, NO fake spinner, NO blue dot
  const qm = cardOf(queuedMulti.instruction);
  expect(qm.querySelector(".count .clock-mark")).not.toBeNull();
  expect(qm.querySelector(".spinner")).toBeNull();
  expect(qm.querySelector(".review-dot")).toBeNull();

  // Multi-take (1 done + 1 generating) -> spinner inside .count, NO clock, NO blue dot
  const rm = cardOf(renderingMulti.instruction);
  expect(rm.querySelector(".count .spinner")).not.toBeNull();
  expect(rm.querySelector(".clock-mark")).toBeNull();
  expect(rm.querySelector(".review-dot")).toBeNull();
});

it("opens a thoughtful right-click context menu on Storyboard KF and cut items", async () => {
  const kf1 = desk.has("KF1の立ち姿", "still");
  kf1.milestone = true;
  const kf2 = desk.has("KF2の笑顔", "still");
  kf2.milestone = true;
  const cut = desk.has("振り向きカット", "done");
  cut.cut = true;
  cut.between = [kf1.id, kf2.id];
  cut.takes[0].sample_steps = 2;
  desk.info = { ...desk.info, upscale: true };

  await ready(desk);
  const sb = () => screen.getByRole("region", { name: "絵コンテ" });
  expect(await screen.findByRole("region", { name: "絵コンテ" })).toBeTruthy();
  expect(await within(sb()).findByText("KF 1")).toBeTruthy();

  // 1. Right-click KF 1 -> open context menu, move KF 1 down (without entering reorder mode!)
  const kf1Btn = () =>
    sb().querySelector<HTMLElement>(`[data-keyframe="${kf1.id}"] .kf-main`)!;
  await fireEvent.contextMenu(kf1Btn(), { clientX: 80, clientY: 120 });
  let menu = screen.getByRole("menu", { name: "キーフレームの操作" });
  expect(
    within(menu).getByRole("menuitem", { name: "ここからラフ動画を撮る" }),
  ).toBeTruthy();
  expect(
    within(menu).getByRole("menuitem", { name: "もう 1 段補正する" }),
  ).toBeTruthy();
  expect(
    within(menu)
      .getByRole("menuitem", { name: "上へ移動" })
      .getAttribute("aria-disabled"),
  ).toBe("true");
  await fireEvent.click(
    within(menu).getByRole("menuitem", { name: "下へ移動" }),
  );
  await waitFor(() =>
    expect(
      desk.asked.some(
        (one) =>
          one.method === "PUT" && one.path === "/api/labels/default/order",
      ),
    ).toBe(true),
  );

  // Move KF 1 back up so the KF1 -> KF2 cut reappears
  await fireEvent.contextMenu(kf1Btn(), { clientX: 80, clientY: 200 });
  menu = screen.getByRole("menu", { name: "キーフレームの操作" });
  await fireEvent.click(
    within(menu).getByRole("menuitem", { name: "上へ移動" }),
  );
  await waitFor(() =>
    expect(
      sb().querySelector<HTMLElement>(`[data-cut="${cut.id}"] .cut-main`),
    ).not.toBeNull(),
  );

  // 2. Right-click Cut -> toggle カット OK and open 清書 modal right from Storyboard!
  const cutBtn = () =>
    sb().querySelector<HTMLElement>(`[data-cut="${cut.id}"] .cut-main`)!;
  await fireEvent.contextMenu(cutBtn(), { clientX: 90, clientY: 160 });
  menu = screen.getByRole("menu", { name: "本動画カットの操作" });
  await fireEvent.click(
    within(menu).getByRole("menuitem", { name: "カット OK にする" }),
  );
  await waitFor(() => expect(cut.milestone).toBe(true));

  await fireEvent.contextMenu(cutBtn(), { clientX: 90, clientY: 160 });
  menu = screen.getByRole("menu", { name: "本動画カットの操作" });
  expect(
    within(menu).getByRole("menuitem", { name: "カット OK を解除" }),
  ).toBeTruthy();
  await fireEvent.click(
    within(menu).getByRole("menuitem", { name: "清書する…" }),
  );
  const modal = dialog("清書");
  await fireEvent.click(within(modal).getByRole("button", { name: "実行" }));
  await waitFor(() => expect(cut.takes).toHaveLength(2));
  expect(
    desk.asked.some(
      (one) =>
        one.method === "POST" &&
        one.path === `/api/jobs/${cut.id}/takes/1/refine`,
    ),
  ).toBe(true);

  // 3. Right-click KF 2 -> 削除 opens confirmation modal (with linked-cut warning)
  const kf2Btn = sb().querySelector<HTMLElement>(
    `[data-keyframe="${kf2.id}"] .kf-main`,
  )!;
  await fireEvent.contextMenu(kf2Btn, { clientX: 80, clientY: 220 });
  menu = screen.getByRole("menu", { name: "キーフレームの操作" });
  await fireEvent.click(within(menu).getByRole("menuitem", { name: "削除" }));
  expect(dialog("静止画を消す")).toBeTruthy();
  await press("Escape");
});

it("opens RefMod 管理 from header menu, drafts & refines with Gemma 4 before creating, and attaches to video orders", async () => {
  desk.refmodsAvailable = true;
  desk.refmods.push("existing_char");
  desk.refmodItems.set("existing_char", {
    name: "existing_char",
    dir: "",
    kind: "image",
    tokens: 1024,
    members: 1,
    resolution: 1024,
    description: "Existing char.",
    assets: [],
    can_manage: true,
    can_overwrite: true,
    can_decode: true,
    updated_unix: 1800000000,
  });
  desk.assets.push({
    id: "0000000000000009",
    file: "0000000000000009.png",
    name: "moka_sheet.png",
    width: 1024,
    height: 1024,
    labels: ["default"],
    created_unix: 1800000000,
  });
  await ready(desk);

  // 1. Open RefMod 管理 from top-right menu -> clone existing_char instantly -> open 新規作成 directly without filling 設定画 first.
  await fireEvent.click(screen.getByRole("button", { name: "メニュー" }));
  await fireEvent.click(
    await screen.findByRole("button", { name: "RefMod 管理" }),
  );
  const libModal = dialog("RefMod 管理");
  expect(libModal.textContent).toContain("existing_char");
  await fireEvent.click(within(libModal).getByRole("button", { name: "複製" }));
  await waitFor(() =>
    expect(libModal.textContent).toContain("existing_char_v2"),
  );
  await fireEvent.click(
    within(libModal).getByRole("button", { name: "新規作成" }),
  );

  // 2. Inside unified studio create mode: pick asset, draft via Gemma 4, revise in Japanese, undo, then bake.
  const modal = dialog("新しい RefMod を作成");
  await fireEvent.click(
    within(modal).getByRole("button", { name: "ライブラリ" }),
  );
  const picker = dialog("RefMod の元画像を追加");
  await fireEvent.click(
    await within(picker).findByRole("button", { name: "moka_sheet.png" }),
  );
  await fireEvent.click(
    within(picker).getByRole("button", { name: "1 枚を入れる" }),
  );
  await waitFor(() => expect(modal.textContent).toContain("元画像（1/16）"));

  await fireEvent.click(
    within(modal).getByRole("button", { name: "画像から下書き" }),
  );
  const descArea = within(modal).getByLabelText(
    "外見要約（英語・直接編集可）",
  ) as HTMLTextAreaElement;
  await waitFor(() => {
    expect(descArea.value).toContain("white hair");
    expect(modal.textContent).toContain("確認訳：");
  });
  const firstDraft = descArea.value;

  await fill(
    within(modal).getByLabelText("日本語メモ・修正指示"),
    "髪を銀髪ボブに統一して",
  );
  await fireEvent.click(
    within(modal).getByRole("button", { name: "指示して修正" }),
  );
  await waitFor(() =>
    expect(descArea.value).toContain("Revised: 髪を銀髪ボブに統一して"),
  );
  await fireEvent.click(
    within(modal).getByRole("button", { name: "1 つ戻す" }),
  );
  expect(descArea.value).toBe(firstDraft);

  await fill(
    within(modal).getByPlaceholderText("例: miyamai_moka"),
    "miyamai_moka",
  );
  await fireEvent.click(within(modal).getByRole("radio", { name: "2048px" }));
  await fireEvent.click(
    within(modal).getByRole("button", { name: "RefMod を作成" }),
  );

  // Transitions into edit studio for newly created RefMod with auto_describe=false.
  const createdStudio = await waitFor(() => dialog("RefMod「miyamai_moka」"));
  expect(createdStudio.textContent).toContain("作成しました");
  const createCall = desk.asked.find(
    (one) => one.method === "POST" && one.path === "/api/refmods",
  );
  expect((createCall?.body as FormData).get("auto_describe")).toBe("false");
  expect((createCall?.body as FormData).get("create_only")).toBe("true");
  await fireEvent.click(within(createdStudio).getByText("閉じる"));
  await fireEvent.click(
    within(libModal).getByRole("button", { name: "閉じる" }),
  );

  // Newly created RefMod is auto-selected and reflected in 詳しい設定 summary.
  const more = document.querySelector<HTMLDetailsElement>("details.more")!;
  more.open = true;
  const newCheck = screen.getByRole("checkbox", {
    name: "miyamai_moka",
  }) as HTMLInputElement;
  expect(newCheck.checked).toBe(true);
  expect(more.querySelector("summary")?.textContent).toContain("RefMod 1");

  // Submit video order -> FormData carries refmod=miyamai_moka and JobDetail shows it in 詳しく.
  await fill(words(), "ステージで踊る");
  await fireEvent.click(screen.getByRole("button", { name: "ラフ動画を撮る" }));
  await waitFor(() => expect(desk.jobs).toHaveLength(1));
  expect(desk.jobs[0].refmods).toEqual(["miyamai_moka"]);
  const postOrder = desk.asked.find(
    (one) => one.method === "POST" && one.path === "/api/jobs",
  );
  expect((postOrder?.body as FormData).getAll("refmod")).toEqual([
    "miyamai_moka",
  ]);
  await waitFor(() =>
    expect(detail().textContent).toContain("RefMod：miyamai_moka"),
  );
});

it("manages RefMod items via right-click context menu (inspect, expand to refs, rename, delete)", async () => {
  desk.refmodsAvailable = true;
  desk.refmods.push("miyamai_moka", "vanellope_example");
  desk.refmodItems.set("miyamai_moka", {
    name: "miyamai_moka",
    dir: "",
    kind: "bundle",
    tokens: 9486,
    members: 2,
    resolution: 1024,
    description: "Anime girl with dark jacket and twin-cat choker.",
    assets: [
      {
        id: "0000000000000001",
        name: "moka_front.png",
        url: "/api/assets/0000000000000001",
        thumb: "/api/assets/0000000000000001/thumb",
      },
      {
        id: "0000000000000002",
        name: "moka_side.png",
        url: "/api/assets/0000000000000002",
        thumb: "/api/assets/0000000000000002/thumb",
      },
    ],
    can_manage: true,
    can_overwrite: true,
    can_decode: true,
    updated_unix: 1800000000,
  });
  desk.refmodItems.set("vanellope_example", {
    name: "vanellope_example",
    dir: "",
    kind: "single",
    tokens: 512,
    members: 1,
    resolution: 0,
    description: "",
    assets: [],
    can_manage: false,
    can_overwrite: false,
    can_decode: true,
    updated_unix: 1799999000,
  });
  await ready(desk);

  const more = document.querySelector<HTMLDetailsElement>("details.more")!;
  more.open = true;
  await waitFor(() =>
    expect(screen.getByRole("checkbox", { name: "miyamai_moka" })).toBeTruthy(),
  );

  // 1. Right-click managed RefMod -> 編集・作り込み -> edit and save description.
  const mokaLabel = screen
    .getByRole("checkbox", { name: "miyamai_moka" })
    .closest("label")!;
  await fireEvent.contextMenu(mokaLabel);
  const menu = screen.getByRole("menu", {
    name: "RefMod「miyamai_moka」の操作",
  });
  await fireEvent.click(
    within(menu).getByRole("menuitem", { name: "編集・作り込み" }),
  );
  const inspectModal = dialog("RefMod「miyamai_moka」");
  expect(inspectModal.textContent).toContain("9,486 tok");
  expect(inspectModal.textContent).toContain("2 枚");
  const descArea =
    within(inspectModal).getByLabelText("外見要約（英語・直接編集可）");
  expect((descArea as HTMLTextAreaElement).value).toContain("twin-cat choker");
  await fill(descArea, "Updated white hair and choker summary.");
  await fireEvent.click(
    within(inspectModal).getByRole("button", { name: "要約を保存" }),
  );
  await waitFor(() =>
    expect(
      screen.queryByRole("dialog", { name: "RefMod「miyamai_moka」" }),
    ).toBeNull(),
  );
  expect(desk.refmodItems.get("miyamai_moka")?.description).toBe(
    "Updated white hair and choker summary.",
  );

  // 2. Right-click -> 設定画に展開 loads the 2 stored assets into reference slots.
  await fireEvent.contextMenu(mokaLabel);
  await fireEvent.click(
    within(
      screen.getByRole("menu", { name: "RefMod「miyamai_moka」の操作" }),
    ).getByRole("menuitem", { name: "設定画に展開" }),
  );
  await waitFor(() => {
    const imgs = document.querySelectorAll(
      '.slot img[src="/api/assets/0000000000000001/thumb"], .slot img[src="/api/assets/0000000000000002/thumb"]',
    );
    expect(imgs).toHaveLength(2);
  });

  // 3. Select RefMod, then right-click -> リネーム renames chip and preserves selection.
  await fireEvent.click(screen.getByRole("checkbox", { name: "miyamai_moka" }));
  await fireEvent.contextMenu(mokaLabel);
  await fireEvent.click(
    within(
      screen.getByRole("menu", { name: "RefMod「miyamai_moka」の操作" }),
    ).getByRole("menuitem", { name: "リネーム" }),
  );
  const renameModal = dialog("RefMod の名前を変更");
  await fill(within(renameModal).getByRole("textbox"), "moka_v2");
  await fireEvent.click(
    within(renameModal).getByRole("button", { name: "変更" }),
  );
  await waitFor(() =>
    expect(screen.getByRole("checkbox", { name: "moka_v2" })).toBeTruthy(),
  );
  expect(
    (screen.getByRole("checkbox", { name: "moka_v2" }) as HTMLInputElement)
      .checked,
  ).toBe(true);

  // 4. Built-in sample disables リネーム and 設定画に展開, and 削除 hides it cleanly.
  const vanLabel = screen
    .getByRole("checkbox", { name: "vanellope_example" })
    .closest("label")!;
  await fireEvent.contextMenu(vanLabel);
  const vanMenu = screen.getByRole("menu", {
    name: "RefMod「vanellope_example」の操作",
  });
  expect(
    within(vanMenu)
      .getByRole("menuitem", { name: /設定画に展開/ })
      .getAttribute("aria-disabled"),
  ).toBe("true");
  expect(
    within(vanMenu)
      .getByRole("menuitem", { name: /リネーム/ })
      .getAttribute("aria-disabled"),
  ).toBe("true");
  await fireEvent.click(
    within(vanMenu).getByRole("menuitem", { name: "削除" }),
  );
  const delModal = dialog("RefMod を削除");
  await fireEvent.click(
    within(delModal).getByRole("button", { name: "非表示にする" }),
  );
  await waitFor(() =>
    expect(
      screen.queryByRole("checkbox", { name: "vanellope_example" }),
    ).toBeNull(),
  );
});

it("offers 1-tap 360° 回転 preset from a finished still and sends the video LoRA", async () => {
  desk.info.video_loras = [{ name: "360° ターンテーブル", orbit: true }];
  const kf = desk.has("立ち絵キーフレーム", "still", { shape: "square" });
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));

  const d = await unfold(cardOf(kf.instruction));
  await fireEvent.click(within(d).getByRole("button", { name: "360° 回転" }));

  // Switches to 本動画カット with both 開始画 & 終了画 populated, 3s, raw prompt, orbit LoRA checked.
  await waitFor(() => expect(shown("開始画")).toMatch(/^blob:/));
  await waitFor(() => expect(shown("終了画")).toMatch(/^blob:/));
  expect((words() as HTMLTextAreaElement).value).toContain(
    "One frozen instant. Only the camera moves. In a continuous 360 orbit.",
  );
  const more = document.querySelector<HTMLDetailsElement>("details.more")!;
  expect(more.querySelector("summary")?.textContent).toContain("LoRA 1");
  more.open = true;
  const loraCheck = screen.getByRole("checkbox", {
    name: "360° ターンテーブル",
  }) as HTMLInputElement;
  expect(loraCheck.checked).toBe(true);

  await fireEvent.click(
    screen.getByRole("button", { name: "本動画カットを撮る" }),
  );
  await waitFor(() => expect(desk.jobs).toHaveLength(2));
  const created = desk.jobs[1];
  expect(created.seconds).toBe(3);
  expect(created.shape).toBe("square");
  expect(created.loras).toEqual(["360° ターンテーブル"]);
  const postOrder = desk.asked.find(
    (one) => one.method === "POST" && one.path === "/api/jobs",
  );
  expect((postOrder?.body as FormData).getAll("lora")).toEqual([
    "360° ターンテーブル",
  ]);
  await waitFor(() =>
    expect(detail().textContent).toContain("LoRA：360° ターンテーブル"),
  );
});

it("offers 1-tap 2 倍化 button on finished stills when still_upscale is configured", async () => {
  desk.info.still_upscale = true;
  const kf = desk.has("立ち絵ベース", "still");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));

  const d = await unfold(cardOf(kf.instruction));
  await fireEvent.click(within(d).getByRole("button", { name: "2 倍化" }));
  await waitFor(() => expect(kf.takes).toHaveLength(2));
  expect(kf.takes[1].upscaled_from).toBe(1);
  expect(
    desk.asked.some(
      (one) =>
        one.method === "POST" &&
        one.path === `/api/jobs/${kf.id}/takes/1/upscale`,
    ),
  ).toBe(true);
});

it("offers 1-tap 背景除去 button on finished stills when still_background_removal is configured", async () => {
  desk.info.still_background_removal = true;
  desk.info.still_upscale = true;
  const kf = desk.has("立ち絵切り抜き", "still");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));

  const d = await unfold(cardOf(kf.instruction));
  await fireEvent.click(within(d).getByRole("button", { name: "背景除去" }));
  await waitFor(() => expect(kf.takes).toHaveLength(2));
  expect(kf.takes[1].cutout_from).toBe(1);
  expect(
    desk.asked.some(
      (one) =>
        one.method === "POST" &&
        one.path === `/api/jobs/${kf.id}/takes/1/remove-background`,
    ),
  ).toBe(true);

  // Switch to the finished cutout take: checkerboard preview is active and duplicate cutout/upscale buttons are hidden.
  kf.takes[1].phase = "done";
  kf.takes[1].video = "cutout.png";
  await poll();
  await fireEvent.click(within(d).getByRole("radio", { name: /テイク 2/ }));
  await waitFor(() => expect(d.querySelector("a.still.cutout")).not.toBeNull());
  expect(within(d).queryByRole("button", { name: "背景除去" })).toBeNull();
  expect(within(d).queryByRole("button", { name: "2 倍化" })).toBeNull();
});

it("supports おまかせ (auto) video duration, disables it on raw prompt, and inherits source RefMod on 360° 回転", async () => {
  desk.info.video_loras = [{ name: "360° ターンテーブル", orbit: true }];
  desk.refmodsAvailable = true;
  desk.refmods.push("miyamai_moka");
  const srcVideo = desk.has("元動画ダンス", "done", {
    refmods: ["miyamai_moka"],
  });
  const kf = desk.has("切り出しKF", "still", {
    source: { job_id: srcVideo.id, take: 1, time_secs: 4.0 },
  });
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(2));

  // 1. Select おまかせ duration -> submits seconds=auto and displays おまかせ in detail.
  const autoRadio = screen.getByRole("radio", {
    name: "おまかせ",
  }) as HTMLInputElement;
  await fireEvent.click(autoRadio);
  expect(autoRadio.checked).toBe(true);

  await fill(words(), "ゆっくり歩いて振り返る");
  await fireEvent.click(screen.getByRole("button", { name: "ラフ動画を撮る" }));
  await waitFor(() => expect(desk.jobs).toHaveLength(3));
  const autoJob = desk.jobs[2];
  expect(autoJob.auto_seconds).toBe(true);
  const postOrder = desk.asked.find(
    (one) => one.method === "POST" && one.path === "/api/jobs",
  );
  expect((postOrder?.body as FormData).get("seconds")).toBe("auto");
  await waitFor(() => expect(detail().textContent).toContain("おまかせ"));

  // 2. Enabling raw prompt switches away from おまかせ and disables the auto radio.
  await toWorkbench();
  const autoAgain = screen.getByRole("radio", {
    name: "おまかせ",
  }) as HTMLInputElement;
  await fireEvent.click(autoAgain);
  const more = document.querySelector<HTMLDetailsElement>("details.more")!;
  more.open = true;
  const rawCheck = screen.getByRole("checkbox", {
    name: /LLM を使わずプロンプトをそのまま送る/,
  }) as HTMLInputElement;
  await fireEvent.click(rawCheck);
  expect(autoAgain.disabled).toBe(true);
  expect(autoAgain.checked).toBe(false);
  await fireEvent.click(rawCheck);

  // 3. Clicking 360° 回転 on the extracted keyframe inherits RefMod from its source video.
  const d = await unfold(cardOf(kf.instruction));
  await fireEvent.click(within(d).getByRole("button", { name: "360° 回転" }));
  await waitFor(() => {
    const moreNow = document.querySelector<HTMLDetailsElement>("details.more")!;
    expect(moreNow.querySelector("summary")?.textContent).toContain("RefMod 1");
  });
  const moreNow = document.querySelector<HTMLDetailsElement>("details.more")!;
  moreNow.open = true;
  const refmodCheck = screen.getByRole("checkbox", {
    name: "miyamai_moka",
  }) as HTMLInputElement;
  expect(refmodCheck.checked).toBe(true);
});

it("offers ダンス mode when controlnet is enabled and submits control video, BGM, and RefMod with seconds=auto", async () => {
  desk.info.controlnet = true;
  desk.info.default_control_strength = 1.2;
  desk.refmodsAvailable = true;
  desk.refmods.push("miyamai_moka");
  await ready(desk);

  const danceRadio = screen.getByRole("radio", {
    name: "ダンス",
  }) as HTMLInputElement;
  await fireEvent.click(danceRadio);
  expect(danceRadio.checked).toBe(true);

  const autoRadio = screen.getByRole("radio", {
    name: "おまかせ",
  }) as HTMLInputElement;
  expect(autoRadio.checked).toBe(true);

  // RefMod chips are surfaced inline in dance mode
  const mokaCheck = (await screen.findByRole("checkbox", {
    name: "miyamai_moka",
  })) as HTMLInputElement;
  await fireEvent.click(mokaCheck);
  expect(mokaCheck.checked).toBe(true);

  await fill(
    screen.getByLabelText("お手本動画 URL"),
    "http://agent-hub:5015/files/threejs/arona_41s.mp4",
  );
  await fill(screen.getByLabelText("BGM URL"), "https://youtu.be/7AijXsmX9i4");
  await fill(screen.getByLabelText("BGM 開始秒"), "0.47");
  await fill(words(), "明るい教室で元気に踊るモカ");

  await fireEvent.click(
    screen.getByRole("button", { name: "ダンス動画を作る" }),
  );
  await waitFor(() => expect(desk.jobs).toHaveLength(1));

  const postOrder = desk.asked.find(
    (one) => one.method === "POST" && one.path === "/api/jobs",
  );
  const body = postOrder?.body as FormData;
  expect(body.get("control_video_url")).toBe(
    "http://agent-hub:5015/files/threejs/arona_41s.mp4",
  );
  expect(body.get("bgm_url")).toBe("https://youtu.be/7AijXsmX9i4");
  expect(body.get("bgm_start")).toBe("0.47");
  expect(body.get("seconds")).toBe("auto");
  expect(body.getAll("refmod")).toEqual(["miyamai_moka"]);
});

it("imports depot image URLs dropped onto slots or submitted inside the asset picker modal", async () => {
  await ready(desk);

  // 1. Drop a depot card URL straight onto the 開始画 slot -> POST /api/assets with url & populate slot
  const firstSlot = document.getElementById("slot-first")!;
  const dropEvent = new Event("drop", { bubbles: true, cancelable: true });
  Object.defineProperty(dropEvent, "dataTransfer", {
    value: {
      files: [],
      getData: (type: string) =>
        type === "text/uri-list"
          ? "http://agent-hub:5015/view/comfyui/moca_start.png"
          : "",
    },
  });
  firstSlot.dispatchEvent(dropEvent);

  await waitFor(() => {
    const call = desk.asked.find(
      (one) => one.method === "POST" && one.path === "/api/assets",
    );
    expect((call?.body as FormData).get("url")).toBe(
      "http://agent-hub:5015/view/comfyui/moca_start.png",
    );
  });
  await waitFor(() => {
    expect(firstSlot.querySelector("img")?.getAttribute("src")).toContain(
      "/api/assets/",
    );
  });

  // 2. Open the 設定画 picker modal and import a depot URL via the URL bar
  const refBtn = document
    .getElementById("slot-more")!
    .querySelector<HTMLButtonElement>("button.choose")!;
  await fireEvent.click(refBtn);
  const urlInput = (await screen.findByLabelText(
    "画像 URL",
  )) as HTMLInputElement;
  await fill(urlInput, "http://agent-hub:5015/files/comfyui/moca_ref.png");
  await fireEvent.click(screen.getByRole("button", { name: "URL 追加" }));

  await waitFor(() => {
    const calls = desk.asked.filter(
      (one) => one.method === "POST" && one.path === "/api/assets",
    );
    expect(calls).toHaveLength(2);
    expect((calls[1].body as FormData).get("url")).toBe(
      "http://agent-hub:5015/files/comfyui/moca_ref.png",
    );
  });
  // Marked automatically so 1 click puts it into 設定画
  await fireEvent.click(
    await screen.findByRole("button", { name: "1 枚を入れる" }),
  );
  await waitFor(() => {
    expect(
      document.getElementById("slot-ref-0")?.querySelector("img"),
    ).not.toBeNull();
  });
});

it("edits RefMod sources, translates JP memo, rebakes overwrite & copy, and decodes external RefMod via VAE", async () => {
  desk.refmodsAvailable = true;
  desk.refmods.push("miyamai_moka", "shared_hero");
  desk.assets.push({
    id: "0000000000000003",
    file: "0000000000000003.png",
    name: "moka_back.png",
    width: 1024,
    height: 1024,
    labels: ["default"],
    created_unix: 1800000000,
  });
  desk.refmodItems.set("miyamai_moka", {
    name: "miyamai_moka",
    dir: "",
    kind: "bundle",
    tokens: 9486,
    members: 2,
    resolution: 1024,
    description: "Initial anime girl summary.",
    assets: [
      {
        id: "0000000000000001",
        name: "moka_front.png",
        url: "/api/assets/0000000000000001",
        thumb: "/api/assets/0000000000000001/thumb",
      },
      {
        id: "0000000000000002",
        name: "moka_side.png",
        url: "/api/assets/0000000000000002",
        thumb: "/api/assets/0000000000000002/thumb",
      },
    ],
    can_manage: true,
    can_overwrite: true,
    can_decode: true,
    updated_unix: 1800000000,
  });
  desk.refmodItems.set("shared_hero", {
    name: "shared_hero",
    dir: "",
    kind: "single",
    tokens: 4743,
    members: 1,
    resolution: 1024,
    description: "",
    assets: [],
    can_manage: false,
    can_overwrite: false,
    can_decode: true,
    updated_unix: 1799999000,
  });
  await ready(desk);

  const more = document.querySelector<HTMLDetailsElement>("details.more")!;
  more.open = true;
  await waitFor(() =>
    expect(screen.getByRole("checkbox", { name: "miyamai_moka" })).toBeTruthy(),
  );

  // 1. Open RefMod Studio for miyamai_moka
  const mokaLabel = screen
    .getByRole("checkbox", { name: "miyamai_moka" })
    .closest("label")!;
  await fireEvent.contextMenu(mokaLabel);
  await fireEvent.click(
    within(
      screen.getByRole("menu", { name: "RefMod「miyamai_moka」の操作" }),
    ).getByRole("menuitem", { name: "編集・作り込み" }),
  );
  const studio = dialog("RefMod「miyamai_moka」");
  expect(studio.textContent).toContain("更新 ");
  expect(studio.textContent).toContain("元画像（2/16）");

  // 2. Reorder #1 -> #2, replace #2 via Picker, import a 3rd via URL bar, then delete #3
  await fireEvent.click(
    within(studio).getByRole("button", { name: "1 番目を次へ移動" }),
  );
  await fireEvent.click(
    within(studio).getByRole("button", { name: "2 番目を差し替える" }),
  );
  const picker = dialog("元画像 #2 を差し替える");
  await fireEvent.click(
    await within(picker).findByRole("button", { name: "moka_back.png" }),
  );
  await waitFor(() =>
    expect(
      screen.queryByRole("dialog", { name: "元画像 #2 を差し替える" }),
    ).toBeNull(),
  );

  await fireEvent.click(within(studio).getByRole("button", { name: "URL" }));
  await fill(
    within(studio).getByLabelText("取り込む画像 URL"),
    "http://agent-hub:5015/files/comfyui/moka_extra.png",
  );
  await fireEvent.click(within(studio).getByRole("button", { name: "取込" }));
  await waitFor(() => expect(studio.textContent).toContain("元画像（3/16）"));
  await fireEvent.click(
    within(studio).getByRole("button", { name: "3 番目を削除" }),
  );
  expect(studio.textContent).toContain("元画像（2/16）");

  // 3. Revise existing English description with Japanese instruction -> refine manually -> switch to 2048px -> instant clone backup -> overwrite rebake
  const overwriteBtnMoka = within(studio).getByRole("button", {
    name: "上書き再生成",
  });
  const copyBtnMoka = within(studio).getByRole("button", {
    name: "別名コピーして再生成",
  });
  expect(copyBtnMoka.classList.contains("primary")).toBe(true);
  expect(overwriteBtnMoka.classList.contains("primary")).toBe(false);

  await fill(
    within(studio).getByLabelText("日本語メモ・修正指示"),
    "銀髪ショート・青い目・黒いジャケット",
  );
  await fireEvent.click(
    within(studio).getByRole("button", { name: "指示して修正" }),
  );
  const descArea = within(studio).getByLabelText(
    "外見要約（英語・直接編集可）",
  ) as HTMLTextAreaElement;
  await waitFor(() => {
    expect(descArea.value).toContain(
      "Revised: 銀髪ショート・青い目・黒いジャケット",
    );
    expect(studio.textContent).toContain("確認訳：");
  });
  await fill(descArea, `${descArea.value} Studio lighting.`);
  await fireEvent.click(within(studio).getByRole("radio", { name: "2048px" }));

  // Instant clone backup (no rebake) -> creates miyamai_moka_v2 and advances copyName to miyamai_moka_v3
  await fireEvent.click(
    within(studio).getByRole("button", { name: "今すぐ複製" }),
  );
  await waitFor(() => {
    expect(studio.textContent).toContain("即時複製しました");
    expect(
      desk.asked.some(
        (one) => one.method === "POST" && one.path === "/api/refmod-clone",
      ),
    ).toBe(true);
  });

  await fireEvent.click(overwriteBtnMoka);
  await waitFor(() => {
    expect(studio.textContent).toContain("上書き再生成しました");
    const put = desk.asked.find(
      (one) => one.method === "PUT" && one.path === "/api/refmods/miyamai_moka",
    );
    expect(put).toBeTruthy();
    const form = put!.body as FormData;
    expect(form.get("resolution")).toBe("2048");
    expect(form.get("auto_describe")).toBe("false");
    expect(form.get("description")).toContain("Studio lighting.");
    expect(form.getAll("ref")).toEqual([
      "asset:0000000000000002",
      "asset:0000000000000003",
    ]);
  });

  // 4. Save-as-copy with next suggested name (miyamai_moka_v3)
  const copyInput = within(studio).getByLabelText(
    "別名コピー名",
  ) as HTMLInputElement;
  expect(copyInput.value).toBe("miyamai_moka_v3");
  await fireEvent.click(copyBtnMoka);
  await waitFor(() => {
    expect(studio.textContent).toContain("別名作成しました");
    const post = desk.asked.find(
      (one) => one.method === "POST" && one.path === "/api/refmods",
    );
    expect(post).toBeTruthy();
    const form = post!.body as FormData;
    expect(form.get("name")).toBe("miyamai_moka_v3");
    expect(form.get("create_only")).toBe("true");
    expect(form.get("auto_describe")).toBe("false");
  });
  await fireEvent.click(within(studio).getByText("閉じる"));

  // 5. Open external / non-overwritable RefMod -> overwrite stays visible & disabled, VAE decode populates sources
  const sharedLabel = screen
    .getByRole("checkbox", { name: "shared_hero" })
    .closest("label")!;
  await fireEvent.contextMenu(sharedLabel);
  await fireEvent.click(
    within(
      screen.getByRole("menu", { name: "RefMod「shared_hero」の操作" }),
    ).getByRole("menuitem", { name: "編集・作り込み" }),
  );
  const sharedStudio = dialog("RefMod「shared_hero」");
  const overwriteBtn = within(sharedStudio).getByRole("button", {
    name: "上書き再生成",
  }) as HTMLButtonElement;
  expect(overwriteBtn.disabled).toBe(true);
  const copyBtn = within(sharedStudio).getByRole("button", {
    name: "別名コピーして再生成",
  }) as HTMLButtonElement;
  expect(copyBtn.disabled).toBe(true);

  await fireEvent.click(
    within(sharedStudio).getByRole("button", { name: "VAE 復元" }),
  );
  await waitFor(() => {
    const decodeReq = desk.asked.find(
      (one) => one.method === "POST" && one.path === "/api/refmod-decode",
    );
    expect(decodeReq).toBeTruthy();
    expect(sharedStudio.textContent).toContain("元画像（1/16）");
    expect(copyBtn.disabled).toBe(false);
    expect(overwriteBtn.disabled).toBe(true);
  });
});
