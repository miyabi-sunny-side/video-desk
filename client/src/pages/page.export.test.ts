// The videos of a label joined and downloaded as an MP4, from the player. In jsdom, on the
// stand-in for the desk: what the desk joins, and in which order, is the desk's (tests/desk.rs);
// here, where the export stands as the desk says (samples `export.*`), what the page shows and
// asks for.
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
  cards,
  click,
  drawn,
  films,
  focusOn,
  made,
  open,
  order,
  poll,
  press,
  ready,
  tab,
  words,
} from "../testing/page";
import {
  fromMark,
  menu,
  menuOfTab,
  play,
  player,
  previewItem,
} from "../testing/player";

let desk: Desk;

beforeEach(() => {
  // the clock of the page stands still until a test moves it; what a test waits for (setTimeout) runs
  vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "Date"] });
  desk = fakeDesk();
  films();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  expect(desk.strays, "the page asked only what the desk answers").toEqual([]);
});

/** Orders `text` under the open tab, and has the desk make it. */
async function ordered(text: string) {
  const job = await order(desk, text);
  await made(desk, job.id);
  return job;
}

/** The id of the label the desk keeps by the name `name`. */
const labelOf = (name: string) =>
  desk.labels.find((label) => label.name === name)!.id;

/** The page is read anew, as the browser does it: what it keeps for the page stays. */
async function readAnew() {
  cleanup();
  open(desk);
  await waitFor(() => expect(words()).toBeTruthy());
}

const selected = (name: string) => tab(name).getAttribute("aria-selected");
const exportButton = () =>
  within(player()!).getByRole("button", { name: "MP4 を書き出す" });
/** What the page says about the export of the open tab's label. */
const exportRow = () => screen.queryByRole("group", { name: "動画の書き出し" });
const exportSays = () =>
  within(exportRow()!).getByRole("status").textContent?.trim();
/** The requests that began an export of the label `id`. */
const exportsAsked = (id: string) =>
  desk.asked.filter(
    (one) => one.method === "POST" && one.path === `/api/labels/${id}/export`,
  );

it("the menu of a tab joins the label's videos, which the player exports for download", async () => {
  await ready(desk);
  await addLabel("解説");
  const lessons = labelOf("解説");
  // nothing to join yet: the item is there and says why it cannot be chosen
  await menuOfTab("解説");
  expect(previewItem().getAttribute("aria-disabled")).toBe("true");
  expect(previewItem().textContent).toContain("出来た動画がありません");
  await press("Escape");
  expect(exportRow()).toBeNull();

  await ordered("猫が窓の外を見る");
  // the video is there: so is the item, without waiting for the labels to be read again
  await menuOfTab("解説");
  await waitFor(() =>
    expect(previewItem().hasAttribute("aria-disabled")).toBe(false),
  );
  await press("Escape");
  await ordered("猫がこちらを向く");
  // joined from another tab: the label's tab opens, and the player writes its videos out
  // and shows how it goes
  await click(tab("未分類"));
  await play("解説");
  await waitFor(() => expect(selected("解説")).toBe("true"));
  await waitFor(() => expect(cards()).toHaveLength(2));
  await fireEvent.click(exportButton());
  await waitFor(() => expect(player()).toBeNull());
  await waitFor(() => expect(exportSays()).toContain("つないでいます"));
  expect(within(exportRow()!).queryAllByRole("button")).toHaveLength(0);
  // asked once more while it is under way: the desk begins no second one
  desk.fails(
    `POST /api/labels/${lessons}/export`,
    sample("refused.export-running"),
  );
  await play("解説");
  await fireEvent.click(exportButton());
  await waitFor(() => expect(exportsAsked(lessons)).toHaveLength(2));
  await waitFor(() => expect(exportSays()).toContain("つないでいます"));
  desk.mends(`POST /api/labels/${lessons}/export`);

  desk.exported(lessons, "done");
  await poll();
  await waitFor(() => expect(exportSays()).toBe("書き出しました"));
  const link = within(exportRow()!).getByRole("link", {
    name: "MP4 をダウンロード",
  });
  expect(link.getAttribute("href")).toBe(
    sample<{ export: { download: string } }>("export.done").body.export
      .download,
  );
  expect(link.getAttribute("download")).toBe(
    sample<{ export: { filename: string } }>("export.done").body.export
      .filename,
  );

  // the result stays until it is put away
  await readAnew();
  await waitFor(() => expect(exportRow()).not.toBeNull());
  expect(exportSays()).toBe("書き出しました");
  await click(tab("未分類"));
  await waitFor(() => expect(cards()).toHaveLength(0));
  expect(exportRow()).toBeNull();
  await click(tab("解説"));
  await waitFor(() => expect(exportRow()).not.toBeNull());
  await fireEvent.click(
    within(exportRow()!).getByRole("button", { name: "閉じる" }),
  );
  await waitFor(() => expect(exportRow()).toBeNull());
  expect(
    desk.asked.some(
      (one) =>
        one.method === "DELETE" && one.path === `/api/labels/${lessons}/export`,
    ),
  ).toBe(true);
  await readAnew();
  await waitFor(() => expect(cards()).toHaveLength(2));
  expect(exportRow()).toBeNull();
});

it("a failed export says where it stopped and can be retried", async () => {
  await ready(desk);
  await addLabel("書き出し");
  const target = labelOf("書き出し");
  await ordered("猫が眠る");

  // with the keyboard alone: the menu joins the videos, and the player writes them out
  tab("書き出し").focus();
  await press("F10", { shiftKey: true });
  await waitFor(() => expect(menu()).not.toBeNull());
  await focusOn(previewItem);
  await press("Enter");
  await focusOn(() =>
    within(player()!).getByRole("button", { name: "一時停止" }),
  );
  await press("Tab");
  await press("Tab");
  expect(document.activeElement).toBe(exportButton());
  await press("Enter");
  await waitFor(() => expect(exportsAsked(target)).toHaveLength(1));
  desk.exported(target, "failed");
  await poll();
  await waitFor(() =>
    expect(exportSays()).toBe(
      "動画かラベルが変わったので、書き出しを止めました",
    ),
  );
  await fireEvent.click(within(exportRow()!).getByText("詳しく"));
  expect(exportRow()!.textContent).toContain("changed");

  await fireEvent.click(
    within(exportRow()!).getByRole("button", { name: "もう一度書き出す" }),
  );
  await waitFor(() => expect(exportsAsked(target)).toHaveLength(2));
  desk.exported(target, "done");
  await poll();
  await waitFor(() => expect(exportSays()).toBe("書き出しました"));
  expect(
    within(exportRow()!)
      .getByRole("link", { name: "MP4 をダウンロード" })
      .getAttribute("href"),
  ).toBe("/api/labels/default/export/video");
});

it("without ffmpeg the player says why nothing can be written, beside its button", async () => {
  desk.has("猫が窓の外を見る");
  const why = "サーバーに ffmpeg がありません";
  desk.info.ffmpeg = false;
  await ready(desk);
  // the menu joins the videos all the same
  await waitFor(() => expect(cards()).toHaveLength(1));
  await menuOfTab("未分類");
  await waitFor(() =>
    expect(previewItem().hasAttribute("aria-disabled")).toBe(false),
  );
  expect(menu()!.textContent).not.toContain(why);
  await fireEvent.click(previewItem());
  await waitFor(() =>
    expect(player()?.getAttribute("data-state")).toBe("playing"),
  );
  expect(exportButton()).toHaveProperty("disabled", true);
  const reason = within(player()!).getByText(why, { exact: true });
  expect(drawn(reason)).toBe(true);
  // pressed all the same, it does nothing
  await click(exportButton());
  expect(player()).not.toBeNull();
  // the page is as usual otherwise: this is no failure
  expect(screen.queryByRole("alert")).toBeNull();
  expect(exportRow()).toBeNull();
  expect(exportsAsked("default")).toHaveLength(0);
});

it("from the player the videos are exported; another tab closes it", async () => {
  await ready(desk);
  await addLabel("解説");
  const lessons = labelOf("解説");
  for (const text of ["一本目の動画", "二本目の動画", "三本目の動画"]) {
    await ordered(text);
  }
  // opened from another tab: the label's tab opens, and its videos play
  await click(tab("未分類"));
  await play("解説");
  await waitFor(() => expect(selected("解説")).toBe("true"));
  await waitFor(() => expect(cards()).toHaveLength(3));
  await waitFor(() =>
    expect(fromMark(0).getAttribute("aria-current")).toBe("true"),
  );
  // another tab: the stage is gone at once, and is not there when the tab is opened again
  await click(tab("未分類"));
  expect(player()).toBeNull();
  expect(drawn(words())).toBe(true);
  await click(tab("解説"));
  await waitFor(() => expect(cards()).toHaveLength(3));
  expect(player()).toBeNull();

  await play("解説");
  await fireEvent.click(exportButton());
  await waitFor(() => expect(player()).toBeNull());
  expect(drawn(words())).toBe(true);
  desk.exported(lessons, "done");
  await poll();
  await waitFor(() => expect(exportSays()).toBe("書き出しました"));
  expect(exportsAsked(lessons)).toHaveLength(1);
});
