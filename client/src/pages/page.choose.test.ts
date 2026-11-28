// The takes of a job: turned through and played, adopted, and deleted from their menu in detail.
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
  after,
  againOf,
  asking,
  binsOf,
  cardOf,
  cards,
  checked,
  detail,
  doubleClick,
  dropTake,
  fill,
  fire,
  jobMenuAct,
  make,
  media,
  menuOf,
  openJobMenu,
  opener,
  orders,
  stillWords,
  pickOf,
  pillName,
  poll,
  press,
  pressPick,
  ready,
  settlingAsk,
  takeItem,
  takeList,
  takeMenu,
  takePill,
  tallied,
  unfold,
  wheel,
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

const focusKept = () => expect(document.activeElement).not.toBe(document.body);
const patches = () =>
  desk.asked.filter((one) => one.method === "PATCH").map((one) => one.body);
const dropped = () =>
  desk.asked
    .filter((one) => one.method === "DELETE" && one.path.includes("/takes/"))
    .map((one) => one.path);

it("the takes of a job are turned through and played, adopted by a double click, and deleted from their menu without a question", async () => {
  desk.has("一本だけの動画");
  const job = desk.has("候補を比べる動画", "takes");
  await ready(desk);
  const card = () => cardOf("候補を比べる動画");
  const rowVideo = () => card().querySelector("video");
  const video = () => detail().querySelector("video");
  const source = (n: number) => `/api/jobs/${job.id}/takes/${n}/video`;

  await waitFor(() => expect(tallied(card())).toBe("2/4"));
  expect(
    within(card()).getByRole("button", { name: /テイク 4 件・出来た 2 件$/ }),
  ).toBe(opener(card()));
  expect(tallied(cardOf("一本だけの動画"))).toBeNull();
  expect(card().querySelectorAll("video.thumb")).toHaveLength(1);
  expect(rowVideo()!.getAttribute("src")).toBe(source(1));

  await unfold(card());
  expect(checked(detail(), 1)).toBe(true);
  expect(pillName(detail(), 1)).toBe("テイク 1・出来た・採用");
  expect(pillName(detail(), 2)).toBe(
    "テイク 2・ComfyUI で動画を作れませんでした",
  );
  expect(pillName(detail(), 3)).toBe("テイク 3・出来た");
  expect(pillName(detail(), 4)).toMatch(/^テイク 4・生成中 \d:\d\d/);
  expect(pickOf(detail(), 1).querySelector(".n.adopted")?.textContent).toBe(
    "1",
  );
  expect(detail().querySelectorAll(".takes .adopted")).toHaveLength(1);
  expect(video()!.getAttribute("src")).toBe(source(1));
  expect(detail().textContent).not.toContain("これを使う");
  expect(card().querySelectorAll(".count .spinner")).toHaveLength(1);

  await pressPick(detail(), 3);
  await waitFor(() => expect(video()!.getAttribute("src")).toBe(source(3)));
  await waitFor(() => expect(video()!.paused).toBe(false));
  expect(pillName(detail(), 1)).toMatch(/・採用$/);
  media(video()!, { currentTime: 0.4 });
  await pressPick(detail(), 3);
  expect(video()!.currentTime).toBeGreaterThanOrEqual(0.4);
  video()!.pause();
  media(video()!, { currentTime: 0.6 });
  await pressPick(detail(), 3);
  await waitFor(() => expect(video()!.paused).toBe(false));
  expect(video()!.currentTime).toBeLessThan(0.6);
  await press("ArrowLeft");
  await waitFor(() => expect(checked(detail(), 2)).toBe(true));
  await waitFor(() => expect(video()).toBeNull());
  await fireEvent.click(within(detail()).getByText("理由"));
  expect(
    detail().querySelector<HTMLDetailsElement>(".aside details")!.open,
  ).toBe(true);
  expect(detail().textContent).toContain("CUDA out of memory");
  takePill(detail(), 2).focus();
  await press("ArrowRight");
  await waitFor(() => expect(checked(detail(), 3)).toBe(true));

  desk.becomes(job.id, "takes-made");
  await after(() => expect(pillName(detail(), 4)).toBe("テイク 4・出来た"));
  expect(checked(detail(), 3)).toBe(true);
  expect(video()!.getAttribute("src")).toBe(source(3));

  expect(patches()).toHaveLength(0);
  await waitFor(() => expect(video()!.paused).toBe(false));
  media(video()!, { currentTime: 0.5 });
  desk.leads("PATCH /api/jobs/{}", "chosen.third");
  await doubleClick(detail(), 3);
  await waitFor(() =>
    expect(pillName(detail(), 3)).toBe("テイク 3・出来た・採用"),
  );
  expect(pillName(detail(), 1)).toBe("テイク 1・出来た");
  expect(patches()).toEqual([{ chosen: 3 }]);
  expect(video()!.paused).toBe(false);
  expect(video()!.currentTime).toBeGreaterThanOrEqual(0.5);
  expect(document.activeElement).toBe(takePill(detail(), 3));
  await doubleClick(detail(), 3);
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(patches()).toHaveLength(1);

  cleanup();
  await ready(desk);
  await waitFor(() => expect(rowVideo()!.getAttribute("src")).toBe(source(3)));
  await unfold(card());
  expect(checked(detail(), 3)).toBe(true);
  expect(pillName(detail(), 3)).toMatch(/・採用$/);

  await fireEvent.click(againOf(detail()));
  await waitFor(() => expect(desk.jobs[1].takes).toHaveLength(5));
  desk.becomes(job.id, "takes-adopted-making");
  await after(() => expect(pillName(detail(), 5)).toMatch(/^テイク 5・生成中/));
  desk.leads("DELETE /api/jobs/{}/takes/{}", "take-stopping");
  await dropTake(detail(), 5);
  await waitFor(() =>
    expect(pillName(detail(), 5)).toBe("テイク 5・止めています"),
  );
  expect(asking()).toBeNull();
  expect(
    getComputedStyle(pickOf(detail(), 5).querySelector(".pill")!).opacity,
  ).toBe("0.5");
  await menuOf(detail(), 5);
  expect(takeItem("削除").textContent).toContain("止めています");
  expect(takeItem("削除").getAttribute("aria-disabled")).toBe("true");
  await press("Escape");
  await waitFor(() =>
    expect(document.activeElement).toBe(takePill(detail(), 5)),
  );
  desk.becomes(job.id, "takes-adopted");
  await after(() =>
    expect(
      within(detail()).queryByRole("radio", { name: /^テイク 5・/ }),
    ).toBeNull(),
  );
  expect(within(takeList(detail())!).getAllByRole("radio")).toHaveLength(4);
  expect(dropped()).toEqual([`/api/jobs/${job.id}/takes/5`]);

  expect(binsOf(detail())).toHaveLength(0);
  const jobMenu = await openJobMenu(detail());
  expect(
    within(jobMenu)
      .getByRole("menuitem", { name: "この仕事を丸ごと消す" })
      .classList.contains("danger"),
  ).toBe(true);
  await press("Escape");
  expect(within(takeList(detail())!).queryAllByRole("button")).toHaveLength(0);

  await dropTake(detail(), 2);
  await waitFor(() =>
    expect(
      within(detail()).queryByRole("radio", { name: /^テイク 2・/ }),
    ).toBeNull(),
  );
  expect(asking()).toBeNull();
  expect(within(takeList(detail())!).getAllByRole("radio")).toHaveLength(3);
  await waitFor(() =>
    expect(document.activeElement).toBe(takePill(detail(), 3)),
  );
  desk.leads("DELETE /api/jobs/{}/takes/{}", "jobs.takes-unadopted");
  await dropTake(detail(), 3);
  await waitFor(() => expect(pillName(detail(), 1)).toMatch(/・採用$/));
  await waitFor(focusKept);
  desk.leads("DELETE /api/jobs/{}/takes/{}", "jobs.takes-one-left");
  await dropTake(detail(), 4);
  await waitFor(() =>
    expect(within(takeList(detail())!).getAllByRole("radio")).toHaveLength(1),
  );
  expect(
    within(detail()).queryByRole("radio", { name: /^テイク 4・/ }),
  ).toBeNull();
  expect(tallied(card())).toBeNull();
  await waitFor(() =>
    expect(document.activeElement).toBe(
      detail().querySelector(".takes input:checked"),
    ),
  );
  await jobMenuAct(detail(), "この仕事を丸ごと消す");
  expect(screen.getByRole("dialog", { name: "動画を消す" })).toBe(asking());
  await fireEvent.click(
    within(asking()!).getByRole("button", { name: "消す" }),
  );
  await waitFor(() => expect(desk.jobs).toHaveLength(1));
  await waitFor(() =>
    expect(screen.queryByText("候補を比べる動画")).toBeNull(),
  );
  await waitFor(focusKept);
  expect(document.querySelectorAll(".problem")).toHaveLength(0);
});

it("detail stage is worked with the keyboard alone: given takes, turned and played, adopted, deleted from and settled on", async () => {
  const job = desk.has("キーボードの動画", "done-again");
  await ready(desk);
  const card = () => cardOf("キーボードの動画");
  await waitFor(card);
  opener(card()).focus();
  await press("Enter");
  expect(opener(card()).getAttribute("aria-current")).toBe("true");
  againOf(detail()).focus();
  await press("Enter");
  await press("Enter");
  await waitFor(() =>
    expect(
      desk.asked.filter(
        (one) => one.method === "POST" && one.path.endsWith("/takes"),
      ),
    ).toHaveLength(2),
  );
  desk.becomes(job.id, "takes-all-made");
  await after(() =>
    expect(within(takeList(detail())!).getAllByRole("radio")).toHaveLength(4),
  );
  takePill(detail(), 1).focus();
  await press("ArrowRight");
  await waitFor(() => expect(checked(detail(), 2)).toBe(true));
  expect(document.activeElement).toBe(takePill(detail(), 2));
  await waitFor(() =>
    expect(detail().querySelector("video")!.paused).toBe(false),
  );
  desk.leads("PATCH /api/jobs/{}", "chosen.second");
  await press("Enter");
  await waitFor(() => expect(pillName(detail(), 2)).toMatch(/・採用$/));
  expect(patches()).toEqual([{ chosen: 2 }]);
  expect(document.activeElement).toBe(takePill(detail(), 2));
  await press("ContextMenu");
  await waitFor(() => expect(takeMenu()).not.toBeNull());
  expect(takeMenu()!.getAttribute("aria-label")).toBe("テイク 2");
  await waitFor(() => expect(document.activeElement).toBe(takeItem("採用")));
  await press("ArrowDown");
  expect(document.activeElement).toBe(takeItem("本採用"));
  await press("ArrowDown");
  expect(document.activeElement).toBe(takeItem("作り直す"));
  await press("ArrowDown");
  expect(document.activeElement).toBe(takeItem("削除"));
  await press("ArrowUp");
  expect(document.activeElement).toBe(takeItem("作り直す"));
  await press("Escape");
  await waitFor(() => expect(takeMenu()).toBeNull());
  await waitFor(() =>
    expect(document.activeElement).toBe(takePill(detail(), 2)),
  );
  await press("ArrowRight");
  await waitFor(() => expect(checked(detail(), 3)).toBe(true));
  await press("F10", { shiftKey: true });
  await waitFor(() => expect(takeMenu()).not.toBeNull());
  expect(takeMenu()!.getAttribute("aria-label")).toBe("テイク 3");
  await press("End");
  expect(document.activeElement).toBe(takeItem("削除"));
  await press("Enter");
  await waitFor(() =>
    expect(
      within(detail()).queryByRole("radio", { name: /^テイク 3・/ }),
    ).toBeNull(),
  );
  expect(dropped()).toEqual([`/api/jobs/${job.id}/takes/3`]);
  expect(asking()).toBeNull();
  await waitFor(focusKept);
  await waitFor(() =>
    expect(document.activeElement).toBe(takePill(detail(), 2)),
  );
  await press("ContextMenu");
  await waitFor(() => expect(takeMenu()).not.toBeNull());
  await press("ArrowDown");
  await press("Enter");
  await waitFor(() => expect(settlingAsk()).not.toBeNull());
  expect(screen.getByRole("dialog", { name: "テイク 2 を本採用" })).toBe(
    settlingAsk(),
  );
  await waitFor(() =>
    expect(document.activeElement).toBe(
      within(settlingAsk()!).getByRole("button", { name: "やめる" }),
    ),
  );
  await press("Escape");
  await waitFor(() => expect(settlingAsk()).toBeNull());
  await waitFor(() =>
    expect(document.activeElement).toBe(takePill(detail(), 2)),
  );
  expect(within(takeList(detail())!).getAllByRole("radio")).toHaveLength(3);
  await press("ContextMenu");
  await waitFor(() => expect(takeMenu()).not.toBeNull());
  await press("ArrowDown");
  await press("Enter");
  await waitFor(() => expect(settlingAsk()).not.toBeNull());
  await waitFor(() =>
    expect(document.activeElement).toBe(
      within(settlingAsk()!).getByRole("button", { name: "やめる" }),
    ),
  );
  await press("Tab");
  expect(document.activeElement).toBe(
    within(settlingAsk()!).getByRole("button", { name: "本採用" }),
  );
  await press("Enter");
  await waitFor(() =>
    expect(within(takeList(detail())!).getAllByRole("radio")).toHaveLength(1),
  );
  await waitFor(() =>
    expect(document.activeElement).toBe(takePill(detail(), 2)),
  );
  expect(
    desk.asked
      .filter((one) => one.path.endsWith("/settle"))
      .map((one) => `${one.method} ${one.path}`),
  ).toEqual([`POST /api/jobs/${job.id}/takes/2/settle`]);
  expect(desk.jobs[0].takes.map((take) => take.n)).toEqual([2]);
});

it("a job of one take lists its take under its model, and its pill deletes the job at once", async () => {
  const states: [string, string, boolean][] = [
    ["一本の動画", "done", true],
    ["作っている一本", "generating", true],
    ["失敗した一本", "failed-comfyui", true],
    ["止めた一本", "cancelled", true],
    ["一枚の静止画", "still", false],
    ["失敗した一枚", "still-failed", false],
  ];
  const jobs = states.map(([words, state]) => desk.has(words, state));
  const gone = () =>
    desk.asked
      .filter((one) => one.method === "DELETE" && !one.path.includes("/takes/"))
      .map((one) => one.path);
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(states.length));
  for (const [words, , video] of states) {
    const panel = await unfold(cardOf(words));
    expect(within(takeList(panel)!).getAllByRole("radio"), words).toHaveLength(
      1,
    );
    const models = [...panel.querySelectorAll(".takes .model")];
    expect(models, words).toHaveLength(1);
    expect(models[0].textContent, words).not.toBe("");
    const lays = within(panel).queryByRole("button", {
      name: "最後のコマを並べる",
    }) as HTMLButtonElement | null;
    if (video) {
      expect(lays?.disabled, words).toBe(true);
      expect(lays?.getAttribute("title"), words).toBe(
        "最後のコマを並べる（出来たテイクが 2 件で使えます）",
      );
    } else {
      expect(lays, words).toBeNull();
    }
  }
  await unfold(cardOf("一本の動画"));
  await menuOf(detail(), 1);
  expect(takeItem("本採用").getAttribute("aria-disabled")).toBe("true");
  expect(takeItem("本採用").textContent).toContain("ほかにテイクがありません");
  await press("Escape");

  expect(await wheel(pickOf(detail(), 1))).toBe(true);
  await waitFor(() => expect(cards()).toHaveLength(states.length - 1));
  await unfold(cardOf("一枚の静止画"));
  await menuOf(detail(), 1);
  await fireEvent.click(takeItem("削除"));
  await waitFor(() => expect(cards()).toHaveLength(states.length - 2));
  expect(asking()).toBeNull();
  expect(gone()).toEqual([
    `/api/jobs/${jobs[0].id}`,
    `/api/jobs/${jobs[4].id}`,
  ]);
  expect(dropped()).toEqual([]);
  await waitFor(focusKept);
});

it("a take that failed or was stopped is made again under its number by a double click, Enter or its menu, once while it is sent; a middle click deletes a take at once", async () => {
  const job = desk.has("作り直す動画", "takes");
  job.takes.push({ ...job.takes[3], n: 5, phase: "queued" });
  job.last_take = 5;
  const other = desk.has("もう一つの動画", "failed-again");
  const still = desk.has("止めた静止画", "still-takes-stopped");
  const failed = desk.has("一本の失敗", "failed");
  const stopped = desk.has("一本の停止", "cancelled");
  const retaken = (id: string) =>
    desk.asked
      .filter(
        (one) =>
          one.method === "POST" &&
          one.path.startsWith(`/api/jobs/${id}/takes/`) &&
          one.path.endsWith("/retake"),
      )
      .map((one) => Number(one.path.split("/")[5]));
  const added = () =>
    desk.asked.filter(
      (one) => one.method === "POST" && one.path.endsWith("/takes"),
    );
  const numbers = (one: HTMLElement) =>
    within(takeList(one)!)
      .getAllByRole("radio")
      .map((pill) => Number((pill as HTMLInputElement).value));
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(5));
  await unfold(cardOf("作り直す動画"));
  expect(pickOf(detail(), 1).getAttribute("title")).toBe(
    "テイク 1・出来た・採用（ダブルクリックで採用・中クリックで削除・右クリックでメニュー）",
  );
  expect(pickOf(detail(), 2).getAttribute("title")).toBe(
    "テイク 2・ComfyUI で動画を作れませんでした（ダブルクリックで作り直す・中クリックで削除・右クリックでメニュー）",
  );
  expect(pickOf(detail(), 4).getAttribute("title")).toMatch(
    /^テイク 4・生成中 .*（中クリックで削除・右クリックでメニュー）$/,
  );

  desk.hold("POST /api/jobs/{}/takes/{}/retake");
  await doubleClick(detail(), 2);
  await doubleClick(detail(), 2);
  expect(retaken(job.id)).toEqual([2]);
  desk.release("POST /api/jobs/{}/takes/{}/retake");
  await waitFor(() => expect(pillName(detail(), 2)).toBe("テイク 2・順番待ち"));
  expect(numbers(detail())).toEqual([1, 2, 3, 4, 5]);
  expect(checked(detail(), 2)).toBe(true);
  await doubleClick(detail(), 2);
  await press("Enter");
  await menuOf(detail(), 2);
  expect(takeItem("作り直す").getAttribute("aria-disabled")).toBe("true");
  expect(takeItem("作り直す").textContent).toContain("まだ出来ていません");
  await press("Escape");
  expect(retaken(job.id)).toEqual([2]);
  expect(added()).toEqual([]);
  expect(patches()).toEqual([]);

  expect(await wheel(pickOf(detail(), 3), 2)).toBe(false);
  expect(dropped()).toEqual([]);
  desk.leads("DELETE /api/jobs/{}/takes/{}", "take-stopping");
  expect(await wheel(pickOf(detail(), 5))).toBe(true);
  await waitFor(() =>
    expect(pillName(detail(), 5)).toBe("テイク 5・止めています"),
  );
  expect(asking()).toBeNull();
  await wheel(pickOf(detail(), 5));
  await wheel(pickOf(detail(), 3));
  await waitFor(() =>
    expect(
      within(detail()).queryByRole("radio", { name: /^テイク 3・/ }),
    ).toBeNull(),
  );
  expect(dropped()).toEqual([
    `/api/jobs/${job.id}/takes/5`,
    `/api/jobs/${job.id}/takes/3`,
  ]);
  await waitFor(focusKept);

  await unfold(cardOf("もう一つの動画"));
  takePill(detail(), 1).focus();
  await press("Enter");
  await waitFor(() => expect(retaken(other.id)).toEqual([1]));
  await waitFor(() => expect(pillName(detail(), 1)).toBe("テイク 1・順番待ち"));
  expect(numbers(detail())).toEqual([1, 2]);

  await unfold(cardOf("止めた静止画"));
  expect(pickOf(detail(), 5).getAttribute("title")).toBe(
    "テイク 5・止めました（ダブルクリックで作り直す・中クリックで削除・右クリックでメニュー）",
  );
  await doubleClick(detail(), 5);
  await waitFor(() => expect(retaken(still.id)).toEqual([5]));
  await menuOf(detail(), 6);
  await fireEvent.click(takeItem("作り直す"));
  await waitFor(() => expect(retaken(still.id)).toEqual([5, 6]));
  expect(takeMenu()).toBeNull();
  await waitFor(() => expect(pillName(detail(), 6)).toBe("テイク 6・順番待ち"));
  expect(numbers(detail())).toEqual([1, 2, 3, 4, 5, 6]);

  await unfold(cardOf("一本の失敗"));
  await doubleClick(detail(), 1);
  await doubleClick(detail(), 1);
  await waitFor(() => expect(pillName(detail(), 1)).toBe("テイク 1・順番待ち"));
  expect(retaken(failed.id)).toEqual([1]);
  expect(numbers(detail())).toEqual([1]);

  await unfold(cardOf("一本の停止"));
  takePill(detail(), 1).focus();
  await press("Enter");
  await waitFor(() => expect(retaken(stopped.id)).toEqual([1]));
  expect(added()).toEqual([]);
  expect(patches()).toEqual([]);
});

it("the last frames of the takes that were made are laid side by side in the place of the player, and are pressed as the pills are", async () => {
  const lonely = desk.has("一本だけ出来た動画", "failed-again");
  const job = desk.has("最後のコマを比べる動画", "takes-made");
  desk.has("二つのモデルの動画", "takes-models");
  await ready(desk);
  const lays = () =>
    within(detail()).queryByRole("button", { name: "最後のコマを並べる" });
  const frames = () =>
    within(detail()).queryByRole("group", { name: "最後のコマ" });
  const tiles = () => within(frames()!).getAllByRole("radio");
  const tile = (n: number) =>
    within(frames()!).getByRole("radio", {
      name: new RegExp(`^最後のコマ・テイク ${n}・`),
    });
  const player = () => detail().querySelector("video[controls]");
  await waitFor(() => expect(cards()).toHaveLength(3));

  await unfold(cardOf("一本だけ出来た動画"));
  expect((lays() as HTMLButtonElement).disabled).toBe(true);
  expect(lays()!.getAttribute("title")).toBe(
    "最後のコマを並べる（出来たテイクが 2 件で使えます）",
  );
  expect(lays()!.getAttribute("aria-pressed")).toBe("false");

  await unfold(cardOf("最後のコマを比べる動画"));
  expect(lays()!.getAttribute("aria-pressed")).toBe("false");
  expect(frames()).toBeNull();

  await fireEvent.click(lays()!);
  await waitFor(() => expect(frames()).not.toBeNull());
  expect(lays()!.getAttribute("aria-pressed")).toBe("true");
  expect(player()).toBeNull();
  const videos = () => [...frames()!.querySelectorAll("video")];
  expect(videos().map((one) => one.getAttribute("src"))).toEqual(
    [1, 3, 4].map((n) => `/api/jobs/${job.id}/takes/${n}/video`),
  );
  expect(videos().map((one) => [one.muted, one.preload, one.controls])).toEqual(
    Array(3).fill([true, "metadata", false]),
  );
  expect(tiles().map((one) => one.getAttribute("aria-label"))).toEqual([
    "最後のコマ・テイク 1・出来た・採用",
    "最後のコマ・テイク 3・出来た",
    "最後のコマ・テイク 4・出来た",
  ]);
  expect((tile(1) as HTMLInputElement).checked).toBe(true);
  expect(frames()!.querySelector(".n.adopted")?.textContent).toBe("1");

  const [first] = videos();
  fire(first, "loadedmetadata");
  expect(first.currentTime).toBe(0);
  media(first, { duration: 1 });
  fire(first, "durationchange");
  expect(first.currentTime).toBeCloseTo(23.5 / 24);

  await fireEvent.click(tile(3));
  await waitFor(() => expect(checked(detail(), 3)).toBe(true));
  expect((tile(3) as HTMLInputElement).checked).toBe(true);
  expect(frames()).not.toBeNull();
  tile(3).focus();
  await press("ArrowRight");
  await waitFor(() => expect(checked(detail(), 4)).toBe(true));
  await fireEvent.dblClick(tile(4).closest("label")!);
  await waitFor(() => expect(patches()).toEqual([{ chosen: 4 }]));
  await fireEvent.contextMenu(tile(3).closest("label")!);
  await waitFor(() =>
    expect(takeMenu()?.getAttribute("aria-label")).toBe("テイク 3"),
  );
  await press("Escape");
  await waitFor(() => expect(takeMenu()).toBeNull());

  const fourth = videos()[2];
  media(fourth, {
    duration: 2,
    readyState: 4,
    seeking: false,
    videoWidth: 160,
    videoHeight: 96,
  });
  await fireEvent.click(
    within(detail()).getByRole("button", {
      name: "最終コマで KF候補作成",
    }),
  );
  await waitFor(() =>
    expect(
      desk.asked.some(
        (one) => one.method === "POST" && one.path === "/api/jobs/keyframe",
      ),
    ).toBe(true),
  );
  const dropForm = desk.asked.find(
    (one) => one.method === "POST" && one.path === "/api/jobs/keyframe",
  )?.body as FormData;
  expect((dropForm.get("picture") as File).name).toBe(`${job.id}-048.png`);
  expect(dropForm.get("source_take")).toBe("4");

  await unfold(cardOf("二つのモデルの動画"));
  await waitFor(() => expect(frames()).not.toBeNull());
  expect(
    [...frames()!.querySelectorAll(".tag")].map((one) => one.textContent),
  ).toEqual(["1 本体 A", "3 本体 A", "2 本体 B"]);

  await fireEvent.click(lays()!);
  await waitFor(() => expect(frames()).toBeNull());
  expect(player()).not.toBeNull();

  await unfold(cardOf("一本だけ出来た動画"));
  desk.becomes(lonely.id, "done-again");
  // All jobs on the desk are finished (direct KF drop completes immediately), so polling runs on the idle cadence (IDLE_EVERY = 4).
  for (let i = 0; i < 4; i++) {
    await poll();
  }
  await waitFor(() =>
    expect((lays() as HTMLButtonElement).disabled).toBe(false),
  );
  expect(lays()!.getAttribute("title")).toBe("最後のコマを並べる");
});
