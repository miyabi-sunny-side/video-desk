// The videos of a label joined and written to the depot, from the player, and the depot's label
// made R18 with a label. In jsdom, on the stand-in for the desk: what the desk sends to the
// depot, and in which order, is the desk's (tests/desk.rs); here, where the export and the
// depot's label stand as the desk says (samples `export.*`, `labels.*`), what the page shows
// and asks for.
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
  within(player()!).getByRole("button", { name: "depot に書き出す" });
/** What the page says about the export of the open tab's label. */
const exportRow = () =>
  screen.queryByRole("group", { name: "depot への書き出し" });
const exportSays = () =>
  within(exportRow()!).getByRole("status").textContent?.trim();
/** What the page says, under the open tab, about making the depot's label R18 with its label. */
const zoningRow = () => screen.queryByRole("group", { name: "depot のラベル" });
/** The requests that began an export of the label `id`. */
const exportsAsked = (id: string) =>
  desk.asked.filter(
    (one) => one.method === "POST" && one.path === `/api/labels/${id}/export`,
  );
it("the menu of a tab joins the label's videos, which the player writes to the depot", async () => {
  await ready(desk);
  await addLabel("解説", false);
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
  // the desk sends it to the depot, which does not answer for a while
  desk.exported(lessons, "sending");
  await poll();
  await waitFor(() => expect(exportSays()).toBe("depot へ送っています"));
  expect(within(exportRow()!).queryAllByRole("button")).toHaveLength(0);
  // asked once more while it is under way: the desk begins no second one
  desk.fails(
    `POST /api/labels/${lessons}/export`,
    sample("refused.export-running"),
  );
  await play("解説");
  await fireEvent.click(exportButton());
  await waitFor(() => expect(exportsAsked(lessons)).toHaveLength(2));
  await waitFor(() => expect(exportSays()).toBe("depot へ送っています"));
  desk.mends(`POST /api/labels/${lessons}/export`);

  desk.exported(lessons, "done");
  await poll();
  await waitFor(() => expect(exportSays()).toBe("書き出しました"));
  const link = within(exportRow()!).getByRole("link", { name: "depot で見る" });
  expect(link.getAttribute("href")).toBe(
    sample<{ export: { page: string } }>("export.done").body.export.page,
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

it("a failed export says where it stopped and is tried again; an R18 label goes into the depot's zone", async () => {
  await ready(desk);
  await addLabel("別室", true);
  const zone = labelOf("別室");
  await ordered("猫が眠る");

  // with the keyboard alone: the menu joins the videos, and the player writes them out
  tab("別室 R18").focus();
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
  await waitFor(() => expect(exportsAsked(zone)).toHaveLength(1));
  // the depot does not make its label R18
  desk.exported(zone, "failed");
  await poll();
  await waitFor(() =>
    expect(exportSays()).toBe("depot のラベルを R18 にできませんでした"),
  );
  await fireEvent.click(within(exportRow()!).getByText("詳しく"));
  expect(exportRow()!.textContent).toContain("HTTP 500");

  await fireEvent.click(
    within(exportRow()!).getByRole("button", { name: "もう一度書き出す" }),
  );
  await waitFor(() => expect(exportsAsked(zone)).toHaveLength(2));
  desk.exported(zone, "done-zone");
  await poll();
  await waitFor(() => expect(exportSays()).toBe("書き出しました"));
  expect(
    within(exportRow()!)
      .getByRole("link", { name: "depot で見る" })
      .getAttribute("href"),
  ).toMatch(/\/view\/video-desk\/r18\//);
});

it("a label made R18 has the depot make its label of the name R18, and says so while it asks", async () => {
  await ready(desk);
  await addLabel("講座", false);
  const lessons = labelOf("講座");
  await ordered("猫が窓の外を見る");
  // the depot is asked to make its label of the name R18 once the label is: it does not
  // answer for a while
  const change = `PATCH /api/labels/${lessons}`;
  desk.hold(change);
  await menuOfTab("講座");
  await fireEvent.click(
    within(menu()!).getByRole("menuitem", { name: "R18 にする" }),
  );
  desk.owes(lessons, "zoning");
  desk.release(change);
  await waitFor(() =>
    expect(within(zoningRow()!).getByRole("status").textContent).toBe(
      "depot のラベルを R18 にしています",
    ),
  );
  expect(drawn(zoningRow()!.querySelector(".spinner")!)).toBe(true);
  expect(drawn(tab("講座 R18"))).toBe(true);
  // the depot answers: the label owes it nothing, which the page reads while it asks
  desk.owes(lessons, null);
  await poll();
  await waitFor(() => expect(zoningRow()).toBeNull());
  expect(drawn(tab("講座 R18"))).toBe(true);
});

it("a depot that does not make the label R18 is told on the tab and under it, and is asked again", async () => {
  await ready(desk);
  await addLabel("講座", false);
  const lessons = labelOf("講座");
  await ordered("猫が窓の外を見る");
  await addLabel("別の棚", false);
  // made R18 from the menu of a tab that is not open; the depot refuses its label
  await menuOfTab("講座");
  await fireEvent.click(
    within(menu()!).getByRole("menuitem", { name: "R18 にする" }),
  );
  await waitFor(() => expect(tab("講座 R18")).toBeTruthy());
  desk.owes(lessons, "zone-refused");
  await waitFor(() => expect(selected("別の棚")).toBe("true"));
  // the labels of the tabs that are not open are read now and then
  await vi.advanceTimersByTimeAsync(4 * 1500);
  const warned = () =>
    screen.getByRole("tab", {
      name: "講座 R18 depot のラベルを R18 にできていません",
    });
  await waitFor(() => expect(drawn(warned())).toBe(true));
  expect(zoningRow()).toBeNull();
  await click(warned());
  await waitFor(() =>
    expect(within(zoningRow()!).getByRole("status").textContent).toBe(
      "depot のラベルを R18 にできていません。やり直しています",
    ),
  );
  await fireEvent.click(within(zoningRow()!).getByText("詳しく"));
  expect(zoningRow()!.textContent).toContain("HTTP 500");
  await waitFor(() => expect(cards()).toHaveLength(1));
  // the depot answers again: the desk makes the label R18 there without a word from the user
  desk.owes(lessons, null);
  await vi.advanceTimersByTimeAsync(4 * 1500);
  await waitFor(() => expect(zoningRow()).toBeNull());
  expect(drawn(tab("講座 R18"))).toBe(true);
});

it("a depot that does not rename its label of the old name is told on the tab and under it, and is asked again", async () => {
  await ready(desk);
  await addLabel("講座", false);
  const lessons = labelOf("講座");
  await addLabel("別の棚", false);
  await waitFor(() => expect(selected("別の棚")).toBe("true"));
  // renamed from 旧講座: the depot refuses to follow
  desk.renameOwed(lessons, "旧講座");
  await vi.advanceTimersByTimeAsync(4 * 1500);
  const warned = () =>
    screen.getByRole("tab", {
      name: "講座 depot のラベル「旧講座」を付け替えられていません",
    });
  await waitFor(() => expect(drawn(warned())).toBe(true));
  expect(zoningRow()).toBeNull();
  await click(warned());
  await waitFor(() =>
    expect(within(zoningRow()!).getByRole("status").textContent).toBe(
      "depot のラベル「旧講座」を付け替えられていません。やり直しています",
    ),
  );
  await fireEvent.click(within(zoningRow()!).getByText("詳しく"));
  expect(zoningRow()!.textContent).toContain("HTTP 500");
  // the depot answers again: the desk renames its label without a word from the user
  desk.renameOwed(lessons, null);
  await vi.advanceTimersByTimeAsync(4 * 1500);
  await waitFor(() => expect(zoningRow()).toBeNull());
  expect(drawn(tab("講座"))).toBe(true);
});

it("without a depot or without ffmpeg the player says why nothing can be written, beside its button", async () => {
  desk.has("猫が窓の外を見る");
  for (const [lacks, why] of [
    ["depot", "depot の設定がありません"],
    ["ffmpeg", "サーバーに ffmpeg がありません"],
  ] as const) {
    desk.info.depot = lacks !== "depot";
    desk.info.ffmpeg = lacks !== "ffmpeg";
    cleanup();
    await ready(desk);
    // the menu joins the videos all the same, and says nothing of the depot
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
  }
});

it("from the player the videos are written to the depot; another tab closes it", async () => {
  await ready(desk);
  await addLabel("解説", false);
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

  // without a depot the videos still play; the way on says why it is closed
  desk.info.depot = false;
  cleanup();
  await ready(desk);
  await waitFor(() => expect(selected("解説")).toBe("true"));
  await play("解説");
  await waitFor(() =>
    expect(player()?.getAttribute("data-state")).toBe("playing"),
  );
  expect(exportButton()).toHaveProperty("disabled", true);
  expect(player()!.textContent).toContain("depot の設定がありません");
});
