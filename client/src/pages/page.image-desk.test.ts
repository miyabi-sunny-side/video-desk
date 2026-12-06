// The finished pictures and the characters of image-desk, in the windows that choose pictures:
// in jsdom, on the stand-in for the desk, which relays image-desk as the samples say.
import {
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import type { DeskAlbumPicture } from "../lib/api";
import { fakeDesk, sample, type Desk } from "../testing/desk";
import {
  cardOf,
  closed,
  detail,
  dialog,
  fill,
  fire,
  media,
  orders,
  ready,
  send,
  shown,
  shown as shownIn,
  slot,
  stockTab,
  toWorkbench,
  unfold,
  words,
} from "../testing/page";

let desk: Desk;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "Date"] });
  desk = fakeDesk();
  desk.info.image_desk = true;
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  expect(desk.strays, "the page asked only what the desk answers").toEqual([]);
});

/** The names of the tabs of a window. */
const tabNames = (window: HTMLElement) =>
  within(window)
    .queryAllByRole("tab")
    .map((one) => one.textContent?.trim());

/** What the page asked image-desk to copy: the bodies of its imports. */
const imports = () =>
  desk.asked
    .filter((one) => one.path === "/api/image-desk/import")
    .map((one) => one.body);

/** The asset the stand-in keeps as the copy of image-desk's picture `n`. */
const copyOf = (n: number) => (0xd0000 + n).toString(16).padStart(16, "0");

/** Opens the window of the empty slot of the reference pictures, or of the first one when none is empty. */
async function openRefs() {
  const empty = screen.queryAllByRole("group", { name: "設定画" }).at(-1);
  await fireEvent.click(
    empty
      ? within(empty).getAllByRole("button")[0]
      : within(slot("設定画 1")).getByRole("button", {
          name: "設定画 1を替える",
        }),
  );
  return dialog("設定画を選ぶ");
}

/** The reference pictures of the form, as their slots show them, in their order. */
const refsShown = () =>
  screen
    .queryAllByRole("group", { name: /^設定画 \d+$/ })
    .map((one) => one.querySelector("img")?.getAttribute("src"));

it("without image-desk in the settings, nothing of it is offered or asked", async () => {
  desk.info.image_desk = false;
  await ready(desk);
  await fireEvent.click(within(slot("開始画")).getAllByRole("button")[0]);
  expect(tabNames(dialog("開始画を選ぶ"))).toEqual([]);
  await fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  await closed("開始画を選ぶ");
  expect(tabNames(await openRefs())).toEqual([
    "同ラベル",
    "別ラベル",
    "すべて",
  ]);
  expect(desk.asked.some((one) => one.path.includes("image-desk"))).toBe(false);
});

it("a finished picture of image-desk is the first frame: copied once into the library and sent as an asset", async () => {
  // more than a page: the rest is read on asking
  const newer = Array.from({ length: 20 }, (_, n) => ({
    ...desk.shelf[0],
    id: 100 + n,
    small: `/api/image-desk/finals/${100 + n}/small`,
  })).reverse();
  desk.shelf.unshift(...newer);
  await ready(desk);
  await fill(words(), "灯台の上を飛ぶ鳥");

  await fireEvent.click(within(slot("開始画")).getAllByRole("button")[0]);
  const first = dialog("開始画を選ぶ");
  expect(tabNames(first)).toEqual(["素材", "完成画像"]);
  expect(stockTab(first, "素材").getAttribute("aria-selected")).toBe("true");
  expect(desk.asked.some((one) => one.path.includes("image-desk"))).toBe(false);
  await fireEvent.click(stockTab(first, "完成画像"));
  const twelve = await within(first).findByRole("button", {
    name: "ガチャ anima-turbo #12",
  });
  expect(twelve.textContent?.trim()).toBe("ガチャ");
  expect(twelve.querySelector("img")?.getAttribute("src")).toBe(
    "/api/image-desk/finals/12/small",
  );
  const finals = () =>
    within(first)
      .getAllByRole("button", { name: /#\d+$/ })
      .map((one) => one.getAttribute("aria-label"));
  expect(finals()).toHaveLength(30);
  expect(finals()[0]).toBe("取込 harbor-14.png #119");
  await fireEvent.click(
    within(first).getByRole("button", { name: "続きを読み込む" }),
  );
  await waitFor(() => expect(finals()).toHaveLength(33));
  expect(finals().at(-1)).toBe("加工 anima-turbo #1");
  expect(
    within(first).queryByRole("button", { name: "続きを読み込む" }),
  ).toBeNull();

  await fireEvent.click(twelve);
  await closed("開始画を選ぶ");
  expect(imports()).toEqual([{ pictures: [12], label: "default" }]);
  expect(shown("開始画")).toBe(`/api/assets/${copyOf(12)}/thumb`);

  // the same picture again is the same asset of the library
  await fireEvent.click(within(slot("開始画")).getAllByRole("button")[0]);
  const again = dialog("開始画を選ぶ");
  await fireEvent.click(stockTab(again, "完成画像"));
  await fireEvent.click(
    await within(again).findByRole("button", {
      name: "ガチャ anima-turbo #12",
    }),
  );
  await closed("開始画を選ぶ");
  expect(shown("開始画")).toBe(`/api/assets/${copyOf(12)}/thumb`);
  expect(desk.assets.filter((one) => one.id === copyOf(12))).toHaveLength(1);

  await send(desk);
  expect(orders(desk)[0].get("first")).toBe(`asset:${copyOf(12)}`);
});

it("finished pictures of image-desk are marked as reference pictures with those of the library", async () => {
  await ready(desk);
  const window = await openRefs();
  await fireEvent.click(stockTab(window, "すべて"));
  await fireEvent.click(
    await within(window).findByRole("button", { name: "office.png" }),
  );
  await fireEvent.click(stockTab(window, "完成画像"));
  const nine = await within(window).findByRole("button", {
    name: "ガチャ anima-turbo #9",
  });
  await fireEvent.click(nine);
  await waitFor(() => expect(nine.getAttribute("aria-pressed")).toBe("true"));
  expect(nine.querySelector(".order")?.textContent).toBe("2");
  // pressed again, it is unmarked without asking image-desk again
  await fireEvent.click(nine);
  expect(nine.getAttribute("aria-pressed")).toBe("false");
  await fireEvent.click(nine);
  await waitFor(() => expect(nine.getAttribute("aria-pressed")).toBe("true"));
  expect(imports()).toHaveLength(1);
  await fireEvent.click(
    within(window).getByRole("button", { name: "2 枚を入れる" }),
  );
  await closed("設定画を選ぶ");
  expect(refsShown()).toEqual([
    `/api/assets/${desk.assets.find((one) => one.name === "office.png")!.id}/thumb`,
    `/api/assets/${copyOf(9)}/thumb`,
  ]);
});

it("a character of image-desk fills the reference slots in its order: after the ones there, or in their place", async () => {
  const most = desk.info.max_refs;
  await ready(desk);
  await fill(words(), "灯台守が振り向く");

  let window = await openRefs();
  expect(tabNames(window)).toEqual([
    "同ラベル",
    "別ラベル",
    "すべて",
    "完成画像",
    "キャラクター",
  ]);
  await fireEvent.click(stockTab(window, "キャラクター"));
  const keeper = () => within(window).getByRole("button", { name: /^灯台守/ });
  const bundle = () =>
    within(window).getByRole("button", { name: /^大きな束/ });
  await waitFor(() => expect(keeper()).toBeTruthy());
  expect(keeper().textContent?.replace(/\s+/g, " ").trim()).toBe(
    "灯台守 3 枚 正面 全身",
  );
  expect(keeper().getAttribute("title")).toBe("とうだいもり");
  expect(bundle().textContent).toContain(`11 枚中 ${most} 枚が入ります`);
  expect(bundle().querySelectorAll(".one.out")).toHaveLength(11 - most);
  // nothing is there yet: there is nothing to choose about how it goes in
  expect(within(window).queryByRole("group", { name: /^今の/ })).toBeNull();
  await fireEvent.click(keeper());
  await closed("設定画を選ぶ");
  expect(imports()).toEqual([{ pictures: [5, 3, 7], label: "default" }]);
  expect(refsShown()).toEqual(
    [5, 3, 7].map((n) => `/api/assets/${copyOf(n)}/thumb`),
  );

  // with pictures there, a character goes after them unless asked otherwise
  window = await openRefs();
  await fireEvent.click(stockTab(window, "キャラクター"));
  await waitFor(() => expect(bundle()).toBeTruthy());
  const how = within(window).getByRole("group", { name: "今の 3 枚に" });
  const add = within(how).getByRole<HTMLInputElement>("radio", {
    name: "続きに足す",
  });
  expect(add.checked).toBe(true);
  expect(bundle().textContent).toContain(`11 枚中 ${most - 3} 枚が入ります`);
  await fireEvent.click(bundle());
  await closed("設定画を選ぶ");
  expect(imports()[1]).toEqual({
    pictures: [1, 2, 3, 4, 5, 6],
    label: "default",
  });
  expect(refsShown()).toEqual(
    [5, 3, 7, 1, 2, 3, 4, 5, 6].map((n) => `/api/assets/${copyOf(n)}/thumb`),
  );
  expect(screen.getByRole("alert").textContent).toBe(
    `設定画は ${most} 枚までです（5 枚は入れませんでした）`,
  );

  // the slots are full: a character can only take their place
  window = await openRefs();
  await fireEvent.click(stockTab(window, "キャラクター"));
  await waitFor(() => expect(keeper()).toBeTruthy());
  const full = within(window).getByRole("group", { name: `今の ${most} 枚に` });
  expect(
    within(full).getByRole<HTMLInputElement>("radio", { name: "続きに足す" })
      .disabled,
  ).toBe(true);
  expect(
    within(full).getByRole<HTMLInputElement>("radio", { name: "置き換える" })
      .checked,
  ).toBe(true);
  await fireEvent.click(keeper());
  await closed("設定画を選ぶ");
  expect(refsShown()).toEqual(
    [5, 3, 7].map((n) => `/api/assets/${copyOf(n)}/thumb`),
  );
  expect(screen.queryByRole("alert")).toBeNull();

  // chosen to take their place while there is room
  window = await openRefs();
  await fireEvent.click(stockTab(window, "キャラクター"));
  await waitFor(() => expect(bundle()).toBeTruthy());
  await fireEvent.click(
    within(window).getByRole("radio", { name: "置き換える" }),
  );
  expect(bundle().textContent).toContain(`11 枚中 ${most} 枚が入ります`);
  await fireEvent.click(bundle());
  await closed("設定画を選ぶ");
  expect(refsShown()).toEqual(
    [1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => `/api/assets/${copyOf(n)}/thumb`),
  );

  await send(desk);
  expect(orders(desk)[0].getAll("ref")).toEqual(
    [1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => `asset:${copyOf(n)}`),
  );
});

it("an image-desk that cannot be reached is told in its tabs, and the rest of the window works", async () => {
  const unreachable = sample("image-desk-finals.unreachable");
  desk.fails("GET /api/image-desk/labels", unreachable);
  desk.fails("GET /api/image-desk/finals", unreachable);
  desk.fails("GET /api/image-desk/characters", unreachable);
  await ready(desk);
  const window = await openRefs();

  await fireEvent.click(stockTab(window, "完成画像"));
  const told = await within(window).findByRole("alert");
  expect(within(told).getByText("image-desk に接続できません")).toBeTruthy();
  expect(
    within(told).getByText((unreachable.body as { message: string }).message),
  ).toBeTruthy();
  await fireEvent.click(stockTab(window, "キャラクター"));
  await waitFor(() =>
    expect(within(window).getByRole("alert").textContent).toContain(
      "image-desk に接続できません",
    ),
  );

  // the library is there as ever
  await fireEvent.click(stockTab(window, "すべて"));
  expect(
    await within(window).findByRole("button", { name: "office.png" }),
  ).toBeTruthy();
  expect(within(window).queryByRole("alert")).toBeNull();

  // image-desk is back: asked again, it answers
  desk.mends("GET /api/image-desk/labels");
  desk.mends("GET /api/image-desk/finals");
  await fireEvent.click(stockTab(window, "完成画像"));
  await fireEvent.click(within(window).getByRole("button", { name: "再試行" }));
  const twelve = await within(window).findByRole("button", {
    name: "ガチャ anima-turbo #12",
  });

  // a copy that fails is told, and the window stays open
  desk.fails("POST /api/image-desk/import", unreachable);
  await fireEvent.click(twelve);
  await waitFor(() =>
    expect(within(window).getByRole("alert").textContent).toContain(
      "image-desk に接続できません",
    ),
  );
  expect(dialog("設定画を選ぶ")).toBe(window);
  expect(twelve.getAttribute("aria-pressed")).toBe("false");
});

it("the album of image-desk is opened first and narrowed by its labels; the shelf stays a press away", async () => {
  desk.album.push(
    ...sample<{ pictures: DeskAlbumPicture[] }>("image-desk-album").body
      .pictures,
  );
  await ready(desk);
  await fireEvent.click(within(slot("開始画")).getAllByRole("button")[0]);
  const window_ = dialog("開始画を選ぶ");
  await fireEvent.click(stockTab(window_, "完成画像"));
  const narrow = await within(window_).findByRole("group", {
    name: "完成画像の絞り込み",
  });
  const chip = (name: RegExp) => within(narrow).getByRole("button", { name });
  expect(chip(/^アルバム/).getAttribute("aria-pressed")).toBe("true");
  expect(
    within(narrow)
      .getAllByRole("button")
      .map((one) => one.textContent?.replace(/\s+/g, " ").trim()),
  ).toEqual(["アルバム 2", "棚のすべて", "海 2", "建物 1"]);
  const shown = () =>
    within(window_)
      .getAllByRole("button", { name: /#\d+$/ })
      .map((one) => one.getAttribute("aria-label"));
  await waitFor(() =>
    expect(shown()).toEqual(["ガチャ anima-turbo #12", "加工 anima-turbo #7"]),
  );

  // a label narrows the album; another narrows it further, every one borne
  await fireEvent.click(chip(/^建物/));
  await waitFor(() => expect(shown()).toEqual(["加工 anima-turbo #7"]));
  expect(chip(/^建物/).getAttribute("aria-pressed")).toBe("true");
  const asked = desk.asked
    .filter((one) => one.path.startsWith("/api/image-desk/album"))
    .map((one) => one.path);
  expect(asked).toEqual([
    "/api/image-desk/album?",
    "/api/image-desk/album?labels=2",
  ]);

  // the whole shelf, as before
  await fireEvent.click(chip(/^棚のすべて/));
  await waitFor(() => expect(shown()).toHaveLength(13));
  expect(within(narrow).queryByRole("button", { name: /^海/ })).toBeNull();

  // back in the album, a picture chosen is taken as one of the shelf is
  await fireEvent.click(chip(/^アルバム/));
  await fireEvent.click(
    await within(window_).findByRole("button", {
      name: "加工 anima-turbo #7",
    }),
  );
  await closed("開始画を選ぶ");
  expect(imports()).toEqual([{ pictures: [7], label: "default" }]);
  expect(shownIn("開始画")).toBe(`/api/assets/${copyOf(7)}/thumb`);
});

it("an image-desk of a version before the album offers its shelf, and says why there is no album", async () => {
  desk.album.push(
    ...sample<{ pictures: DeskAlbumPicture[] }>("image-desk-album").body
      .pictures,
  );
  desk.fails(
    "GET /api/image-desk/labels",
    sample("image-desk-labels.outdated"),
  );
  await ready(desk);
  await fireEvent.click(within(slot("開始画")).getAllByRole("button")[0]);
  const window_ = dialog("開始画を選ぶ");
  await fireEvent.click(stockTab(window_, "完成画像"));
  expect(
    await within(window_).findByText(
      "この image-desk にはアルバムがありません（古い版）",
    ),
  ).toBeTruthy();
  const narrow = within(window_).getByRole("group", {
    name: "完成画像の絞り込み",
  });
  expect(
    within(narrow)
      .getAllByRole("button")
      .map((one) => one.textContent?.trim()),
  ).toEqual(["棚のすべて"]);
  expect(
    await within(window_).findByRole("button", {
      name: "ガチャ anima-turbo #12",
    }),
  ).toBeTruthy();
  expect(
    desk.asked.some((one) => one.path.startsWith("/api/image-desk/album")),
  ).toBe(false);
});

/** What the page handed in to image-desk's inbox: the bodies of its deposits, as plain fields. */
const deposits = () =>
  desk.asked
    .filter((one) => one.path === "/api/image-desk/inbox")
    .map((one) =>
      Object.fromEntries(
        [...(one.body as FormData).entries()].map(([key, value]) => [
          key,
          value instanceof File ? `file:${value.name}` : value,
        ]),
      ),
    );

/** Writes what is asked of the picture in the window that hands it in, and hands it in. */
async function handIn(window_: HTMLElement, note: string) {
  const send_ = within(window_).getByRole<HTMLButtonElement>("button", {
    name: "預ける",
  });
  expect(send_.disabled, "nothing is asked yet").toBe(true);
  await fill(
    within(window_).getByRole("textbox", { name: "してほしい事" }),
    note,
  );
  await fireEvent.click(send_);
}

it("a still is handed in to image-desk's inbox with what is asked of it, and the window says it was kept", async () => {
  const still = desk.has("灯台の夕景", "still");
  await ready(desk);
  await waitFor(() => expect(cardOf("灯台の夕景")).toBeTruthy());
  await unfold(cardOf("灯台の夕景"));
  await fireEvent.click(
    within(detail()).getByRole("button", { name: "image-desk へ預ける" }),
  );
  const window_ = dialog("image-desk へ預ける");
  expect(within(window_).getByRole("img").getAttribute("alt")).toBe(
    "テイク 1 の静止画",
  );
  await handIn(window_, "  背景を消して  ");
  expect((await within(window_).findByRole("status")).textContent).toContain(
    "image-desk の受信箱へ預けました",
  );
  expect(deposits()).toEqual([
    { picture: `still:${still.id}/1`, note: "背景を消して" },
  ]);
  expect(desk.inbox.map((one) => one.note)).toEqual(["背景を消して"]);
  await fireEvent.click(
    within(window_).getAllByRole("button", { name: "閉じる" }).at(-1)!,
  );
  await closed("image-desk へ預ける");
});

it("a frame of a video is drawn and handed in, telling its job, take and time", async () => {
  const video = desk.has("港の朝");
  await ready(desk);
  await waitFor(() => expect(cardOf("港の朝")).toBeTruthy());
  await unfold(cardOf("港の朝"));
  const player = detail().querySelector("video")!;
  media(player, {
    duration: 1,
    currentTime: 0.5,
    readyState: 4,
    seeking: false,
    videoWidth: 160,
    videoHeight: 96,
  });
  fire(player, "durationchange");
  await fireEvent.click(
    within(detail()).getByRole("button", {
      name: "今のコマを image-desk へ預ける",
    }),
  );
  const window_ = await waitFor(() => dialog("image-desk へ預ける"));
  expect(within(window_).getByText("テイク 1・0.50 秒のコマ")).toBeTruthy();
  await handIn(window_, "空を夕焼けにして");
  await within(window_).findByRole("status");
  expect(deposits()).toEqual([
    {
      picture: `file:${video.id}-013.png`,
      source_job: video.id,
      source_take: "1",
      source_time: "0.5",
      note: "空を夕焼けにして",
    },
  ]);
  expect(desk.jobs, "no KF候補 is made of it").toHaveLength(1);
});

it("an asset of the library is handed in from the window that chooses pictures", async () => {
  await ready(desk);
  await fireEvent.click(within(slot("開始画")).getAllByRole("button")[0]);
  const window_ = dialog("開始画を選ぶ");
  await fireEvent.click(
    await within(window_).findByRole("button", {
      name: "office.pngを image-desk へ預ける",
    }),
  );
  const handing = dialog("image-desk へ預ける");
  expect(within(handing).getByText("office.png")).toBeTruthy();
  await handIn(handing, "倍の大きさに");
  await within(handing).findByRole("status");
  const office = desk.assets.find((one) => one.name === "office.png")!;
  expect(deposits()).toEqual([
    { picture: `asset:${office.id}`, note: "倍の大きさに" },
  ]);
  // closing it goes back to the window that chooses
  await fireEvent.click(
    within(handing).getAllByRole("button", { name: "閉じる" }).at(-1)!,
  );
  await closed("image-desk へ預ける");
  expect(dialog("開始画を選ぶ")).toBe(window_);
});

it("what image-desk refuses, and an image-desk without an inbox, are told, and the picture can be handed in again", async () => {
  desk.has("灯台の夕景", "still");
  desk.fails(
    "POST /api/image-desk/inbox",
    sample("image-desk-deposited.refused"),
  );
  await ready(desk);
  await waitFor(() => expect(cardOf("灯台の夕景")).toBeTruthy());
  await unfold(cardOf("灯台の夕景"));
  await fireEvent.click(
    within(detail()).getByRole("button", { name: "image-desk へ預ける" }),
  );
  const window_ = dialog("image-desk へ預ける");
  await handIn(window_, "背景を消して");
  const told = await within(window_).findByRole("alert");
  expect(told.textContent).toContain("image-desk に断られました");
  expect(told.textContent).toContain("the inbox holds 100 pictures");
  expect(within(window_).queryByRole("status")).toBeNull();

  desk.fails(
    "POST /api/image-desk/inbox",
    sample("image-desk-deposited.outdated"),
  );
  await fireEvent.click(
    within(window_).getByRole("button", { name: "預ける" }),
  );
  await waitFor(() =>
    expect(within(window_).getByRole("alert").textContent).toContain(
      "この image-desk には受信箱がありません（古い版）",
    ),
  );

  desk.mends("POST /api/image-desk/inbox");
  await fireEvent.click(
    within(window_).getByRole("button", { name: "預ける" }),
  );
  expect(await within(window_).findByRole("status")).toBeTruthy();
  expect(within(window_).queryByRole("alert")).toBeNull();
});

it("without image-desk, nothing offers to hand a picture in", async () => {
  desk.info.image_desk = false;
  desk.has("灯台の夕景", "still");
  desk.has("港の朝");
  await ready(desk);
  await waitFor(() => expect(cardOf("灯台の夕景")).toBeTruthy());
  await unfold(cardOf("灯台の夕景"));
  expect(
    within(detail()).queryByRole("button", { name: /image-desk へ預ける/ }),
  ).toBeNull();
  await unfold(cardOf("港の朝"));
  expect(
    within(detail()).queryByRole("button", { name: /image-desk へ預ける/ }),
  ).toBeNull();
  await toWorkbench();
  await fireEvent.click(within(slot("開始画")).getAllByRole("button")[0]);
  const window_ = dialog("開始画を選ぶ");
  await within(window_).findByRole("button", { name: "office.png" });
  expect(
    within(window_).queryByRole("button", { name: /image-desk へ預ける/ }),
  ).toBeNull();
});

it("where the still mode was, image-desk is opened and its finished pictures become keyframes; without it nothing is there", async () => {
  desk.info.image_desk_url = "http://127.0.0.1:5020";
  await ready(desk);
  const modes = screen.getByRole("group", { name: "作成モード" });
  expect(
    within(modes)
      .getAllByRole("radio")
      .map((one) => one.closest("label")?.textContent?.trim()),
  ).toEqual(["ラフ動画", "本動画カット"]);
  const stills = screen.getByRole("group", { name: "静止画" });
  const page = within(stills).getByRole("link", { name: "image-desk で作る" });
  expect(page.getAttribute("href")).toBe(
    `http://${window.location.hostname}:5020/`,
  );
  expect(page.getAttribute("target")).toBe("_blank");

  await fireEvent.click(
    within(stills).getByRole("button", { name: "完成画像から KF" }),
  );
  const window_ = dialog("キーフレームにする画像を選ぶ");
  expect(stockTab(window_, "完成画像").getAttribute("aria-selected")).toBe(
    "true",
  );
  await fireEvent.click(
    await within(window_).findByRole("button", {
      name: "ガチャ anima-turbo #12",
    }),
  );
  await closed("キーフレームにする画像を選ぶ");
  expect(imports()).toEqual([{ pictures: [12], label: "default" }]);
  await waitFor(() =>
    expect(
      desk.asked.some(
        (one) => one.method === "POST" && one.path === "/api/jobs/keyframe",
      ),
    ).toBe(true),
  );
  const brought = desk.asked.find(
    (one) => one.method === "POST" && one.path === "/api/jobs/keyframe",
  )!.body as FormData;
  expect(brought.get("picture")).toBe(`asset:${copyOf(12)}`);

  cleanup();
  desk.info.image_desk = false;
  await ready(desk);
  expect(screen.queryByRole("group", { name: "静止画" })).toBeNull();
});
