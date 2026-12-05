// Keyboard shortcuts on the page: Del deletes the selected video/still (active take in a
// multi-take job, or the job itself for a 1-take non-milestone item) and `?` opens/toggles
// the keybindings modal from the single central registry.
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
  asking,
  cardOf,
  cards,
  click,
  closed,
  detail,
  dialog,
  fill,
  menuOf,
  pickOf,
  press,
  queryDetail,
  ready,
  takeList,
  takeMenu,
  takePill,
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

const deletedPaths = () =>
  desk.asked
    .filter((asked) => asked.method === "DELETE")
    .map((asked) => asked.path);

const radios = (panel: HTMLElement) =>
  within(takeList(panel)!).getAllByRole("radio");

it("Del deletes the selected take immediately and advances smoothly to the adjacent pill", async () => {
  const job = desk.has("ガチャ候補の動画", "takes-adopted");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));

  await unfold(cardOf("ガチャ候補の動画"));
  expect(radios(detail())).toHaveLength(4);

  // Click take 2 (focus moves to <input type="radio">!) and press Delete
  await click(takePill(detail(), 2));
  await waitFor(() =>
    expect((takePill(detail(), 2) as HTMLInputElement).checked).toBe(true),
  );
  expect(document.activeElement).toBe(takePill(detail(), 2));

  // Auto-repeat must NEVER fire destructive Delete
  await fireEvent.keyDown(document.activeElement!, {
    key: "Delete",
    repeat: true,
    bubbles: true,
    cancelable: true,
  });
  expect(deletedPaths()).toEqual([]);

  // Single Delete removes take 2 immediately (no confirmation modal) and advances to take 3
  await press("Delete");
  await waitFor(() => expect(radios(detail())).toHaveLength(3));
  expect(asking()).toBeNull();
  expect(deletedPaths()).toEqual([`/api/jobs/${job.id}/takes/2`]);
  expect((takePill(detail(), 3) as HTMLInputElement).checked).toBe(true);
  expect(detail().querySelector("video")?.getAttribute("src")).toBe(
    `/api/jobs/${job.id}/takes/3/video`,
  );
  await waitFor(() =>
    expect(document.activeElement).toBe(takePill(detail(), 3)),
  );

  // Another Delete removes take 3 and advances to take 4 (now the last pill)
  await press("Delete");
  await waitFor(() => expect(radios(detail())).toHaveLength(2));
  expect(deletedPaths()).toEqual([
    `/api/jobs/${job.id}/takes/2`,
    `/api/jobs/${job.id}/takes/3`,
  ]);
  expect((takePill(detail(), 4) as HTMLInputElement).checked).toBe(true);

  // Deleting the last pill steps back to take 1
  await press("Delete");
  await waitFor(() => expect(radios(detail())).toHaveLength(1));
  expect((takePill(detail(), 1) as HTMLInputElement).checked).toBe(true);
});

it("Del immediately discards a 1-take video or still, and asks confirmation only for a 1-take milestone", async () => {
  const video = desk.has("一本のラフ動画");
  const still = desk.has("一枚の静止画", "still");
  const kf = desk.has("確定キーフレーム", "still");
  kf.milestone = true;
  await ready(desk);
  await click(await screen.findByRole("button", { name: /^作業場/ }));
  await waitFor(() => expect(cards()).toHaveLength(2));

  // Non-milestone 1-take video -> immediate delete without confirmation
  await unfold(cardOf("一本のラフ動画"));
  await press("Delete");
  await waitFor(() => expect(cards()).toHaveLength(1));
  expect(asking()).toBeNull();
  expect(deletedPaths()).toEqual([`/api/jobs/${video.id}`]);

  // Non-milestone 1-take still -> immediate delete without confirmation
  await unfold(cardOf("一枚の静止画"));
  await press("Delete");
  await waitFor(() => expect(cards()).toHaveLength(0));
  expect(asking()).toBeNull();
  expect(deletedPaths()).toEqual([
    `/api/jobs/${video.id}`,
    `/api/jobs/${still.id}`,
  ]);

  // Confirmed Storyboard milestone (1-take) -> confirmation dialog protects it
  await click(screen.getByRole("button", { name: /^絵コンテ/ }));
  await click(screen.getByRole("button", { name: /確定キーフレーム/ }));
  expect(detail().getAttribute("data-job")).toBe(kf.id);
  await press("Delete");
  const confirm = await screen.findByRole("dialog", { name: "静止画を消す" });
  expect(confirm).toBeTruthy();
  await press("Escape");
  await closed("静止画を消す");
  expect(desk.jobs.some((one) => one.id === kf.id)).toBe(true);
});

it("Del ignores a take that is already stopping, editable inputs, modifiers, create mode, and open overlays", async () => {
  const job = desk.has("止まり中の動画", "takes-adopted-making");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));

  // In create mode (no detail open), Delete does nothing
  expect(queryDetail()).toBeNull();
  await press("Delete");
  expect(deletedPaths()).toEqual([]);

  // While typing in timeline textarea, neither Delete nor ? fires shortcuts
  words().focus();
  await fill(words(), "テスト入力");
  await press("Delete");
  await press("?", { shiftKey: true });
  expect(deletedPaths()).toEqual([]);
  expect(screen.queryByRole("dialog", { name: "キーボード操作" })).toBeNull();

  // Open detail and verify modifier keys / IME composition / open context menu block shortcuts
  await unfold(cardOf("止まり中の動画"));
  await click(takePill(detail(), 2));
  await press("Delete", { ctrlKey: true });
  await press("Delete", { shiftKey: true });
  await fireEvent.keyDown(document.activeElement!, {
    key: "Delete",
    altKey: true,
    bubbles: true,
    cancelable: true,
  });
  await fireEvent.keyDown(document.activeElement!, {
    key: "Delete",
    isComposing: true,
    bubbles: true,
    cancelable: true,
  });
  expect(deletedPaths()).toEqual([]);

  // Context menu open -> Delete and ? stay silent
  await menuOf(detail(), 2);
  expect(takeMenu()).toBeTruthy();
  await press("Delete");
  await press("?", { shiftKey: true });
  expect(deletedPaths()).toEqual([]);
  expect(screen.queryByRole("dialog", { name: "キーボード操作" })).toBeNull();
  await press("Escape");
  await waitFor(() => expect(takeMenu()).toBeNull());

  // Mark take 5 stopping -> Delete on take 5 is ignored
  await click(pickOf(detail(), 5));
  desk.leads("DELETE /api/jobs/{}/takes/{}", "take-stopping");
  await press("Delete");
  await waitFor(() =>
    expect(takePill(detail(), 5).getAttribute("aria-label")).toBe(
      "テイク 5・止めています",
    ),
  );
  expect(deletedPaths()).toEqual([`/api/jobs/${job.id}/takes/5`]);
  await press("Delete");
  expect(deletedPaths()).toEqual([`/api/jobs/${job.id}/takes/5`]);

  // Seed input inside 作成窓口 also blocks ?
  await toWorkbench();
  await click(screen.getByText(/^詳しい設定/));
  const seed = screen.getByRole("textbox", { name: "seed" });
  seed.focus();
  await press("?", { shiftKey: true });
  expect(screen.queryByRole("dialog", { name: "キーボード操作" })).toBeNull();
});

it("? opens and toggles the keybindings modal from any non-editable focus, blocks Del while open, and restores focus", async () => {
  desk.has("確認用の動画", "three-takes");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(1));

  await unfold(cardOf("確認用の動画"));
  const pill2 = () => takePill(detail(), 2);
  await click(pill2());
  expect(document.activeElement).toBe(pill2());

  // `?` opens the keybindings modal showing Del and ?
  await press("?", { shiftKey: true });
  const modal = dialog("キーボード操作");
  expect(modal.textContent).toContain("Del");
  expect(modal.textContent).toContain("選択中の動画・静止画を削除");
  expect(modal.textContent).toContain("?");
  expect(modal.textContent).toContain("キーバインド一覧を開く / 閉じる");

  // Delete while help modal is open must NOT delete any take behind it
  await press("Delete");
  expect(deletedPaths()).toEqual([]);
  expect(radios(detail())).toHaveLength(3);

  // Pressing `?` again closes the modal and restores focus to pill 2
  await press("?", { shiftKey: true });
  await closed("キーボード操作");
  await waitFor(() => expect(document.activeElement).toBe(pill2()));

  // Reopen with `?` and close with Escape -> focus still returns to pill 2
  await press("?", { shiftKey: true });
  expect(dialog("キーボード操作")).toBeTruthy();
  await press("Escape");
  await closed("キーボード操作");
  await waitFor(() => expect(document.activeElement).toBe(pill2()));

  // Left rail -> 設定 opens the unified settings modal (including shortcuts) and restores focus
  const settingsBtn = screen.getByRole("button", { name: "設定" });
  await click(settingsBtn);
  expect(dialog("設定")).toBeTruthy();
  expect(dialog("設定").textContent).toContain("キーボード操作");
  await press("Escape");
  await closed("設定");
  await waitFor(() => expect(document.activeElement).toBe(settingsBtn));

  // When another modal (テーマ設定) is open, `?` does not open the shortcuts modal on top
  const themeBtn = screen.getByRole("button", { name: "テーマ" });
  await click(themeBtn);
  expect(dialog("テーマ設定")).toBeTruthy();
  await press("?", { shiftKey: true });
  expect(screen.queryByRole("dialog", { name: "キーボード操作" })).toBeNull();
  await press("Escape");
  await closed("テーマ設定");
  await waitFor(() => expect(document.activeElement).toBe(themeBtn));
});
