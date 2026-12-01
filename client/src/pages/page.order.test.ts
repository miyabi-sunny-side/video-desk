// The page orders videos and follows them: in jsdom, on the stand-in for the desk.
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
  POLL_MS,
  againOf,
  cardOf,
  cards,
  chooseFiles,
  detail,
  enableReorder,
  fill,
  grip,
  jobMenuAct,
  listed,
  make,
  open,
  order,
  png,
  poll,
  readings,
  ready,
  slot,
  standing,
  tab,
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

const stopped = () =>
  desk.asked
    .filter((one) => one.method === "POST" && one.path.endsWith("/cancel"))
    .map((one) => one.path.split("/")[3]);

it("a video of one second is chosen and ordered", async () => {
  await ready(desk);
  await fill(words(), "猫がゆっくり瞬きする");
  const lengths = within(screen.getByRole("group", { name: "長さ" }));
  expect(lengths.getAllByRole("radio")).toHaveLength(5);
  await fireEvent.click(screen.getByText("1 秒", { exact: true }));
  expect(
    screen.getByRole<HTMLInputElement>("radio", { name: "1 秒" }).checked,
  ).toBe(true);
  const job = await order(desk, "猫がゆっくり瞬きする");
  const form = desk.asked.find((one) => one.method === "POST")!
    .body as FormData;
  expect(form.get("seconds")).toBe("1");

  desk.becomes(job.id, "done");
  await poll();
  const card = cardOf("猫がゆっくり瞬きする");
  await waitFor(() => expect(card.querySelector("video")).not.toBeNull());
  const d = await unfold(card);
  expect(d.textContent).toContain("・1 秒");

  // put back into the form, the job brings its length along
  await toWorkbench();
  await fireEvent.click(screen.getByText("5 秒", { exact: true }));
  const d2 = await unfold(card);
  await jobMenuAct(d2, "条件を丸ごと読み込む");
  await waitFor(() =>
    expect(
      screen.getByRole<HTMLInputElement>("radio", { name: "1 秒" }).checked,
    ).toBe(true),
  );
});

it("a video in the making shows where it stands and can be stopped", async () => {
  await ready(desk);
  const first = await order(desk, "一本目");
  const second = await order(desk, "二本目");
  desk.becomes(first.id, "generating");
  await poll();
  await waitFor(() =>
    expect(standing(cardOf("一本目"))).toMatch(/生成中 \d:\d\d/),
  );
  const d1 = await unfold(cardOf("一本目"));
  expect(d1.querySelector(".gist")).toBeNull();
  expect(d1.textContent).toContain("一本目");
  expect(standing(cardOf("二本目"))).toBe("順番待ち");

  const d2 = await unfold(cardOf("二本目"));
  await fireEvent.click(within(d2).getByRole("button", { name: "止める" }));
  await waitFor(() => expect(standing(cardOf("二本目"))).toBe("止めました"));
  const d1Again = await unfold(cardOf("一本目"));
  await fireEvent.click(
    within(d1Again).getByRole("button", { name: "止める" }),
  );
  await waitFor(() => expect(standing(cardOf("一本目"))).toBe("止めました"));
  expect(stopped()).toEqual([second.id, first.id]);
});

it("waiting for ComfyUI shows who is busy", async () => {
  await ready(desk);
  const job = await order(desk, "猫");
  desk.becomes(job.id, "waiting");
  await poll();
  await waitFor(() =>
    expect(standing(cardOf("猫"))).toBe(
      "ComfyUI の仕事が終わるのを待っています",
    ),
  );
  desk.becomes(job.id, "done");
  await poll();
  await waitFor(() =>
    expect(cardOf("猫").querySelector("video")).not.toBeNull(),
  );
});

it("a failure says what went wrong, and the order can be made again", async () => {
  await ready(desk);
  const job = await order(desk, "猫が振り向く");
  desk.becomes(job.id, "failed");
  await poll();
  const failed = () => cardOf("猫が振り向く");
  await waitFor(() =>
    expect(standing(failed())).toBe("prompt を書けませんでした"),
  );
  await unfold(failed());
  await fireEvent.click(within(detail()).getByText("詳しく"));
  expect(detail().textContent).toContain("HTTP 500");

  await fireEvent.click(againOf(detail()));
  await waitFor(() => expect(desk.jobs[0].takes).toHaveLength(2));
  desk.becomes(job.id, "failed-again");
  await poll();
  await waitFor(() =>
    expect(takePill(detail(), 2).getAttribute("aria-label")).toBe(
      "テイク 2・出来た・採用",
    ),
  );
  expect(cards()).toHaveLength(1);
  expect((takePill(detail(), 1) as HTMLInputElement).checked).toBe(true);
  expect(takePill(detail(), 1).getAttribute("aria-label")).toBe(
    "テイク 1・prompt を書けませんでした",
  );
  await fireEvent.click(takePill(detail(), 2));
  await waitFor(() => expect(detail().querySelector("video")).not.toBeNull());
});

it("an order without words is refused, and a job is deleted after a question", async () => {
  await ready(desk);
  desk.fails("POST /api/jobs", sample("refused"));
  await fireEvent.click(make());
  await waitFor(() =>
    expect(screen.getByRole("alert").textContent).toBe(
      "どんな動画にするかを書いてください",
    ),
  );
  expect(desk.asked.filter((one) => one.method === "POST")).toHaveLength(1);
  desk.mends("POST /api/jobs");
  const job = await order(desk, "猫");
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  desk.becomes(job.id, "done");
  await poll();
  await waitFor(() =>
    expect(cardOf("猫").querySelector("video")).not.toBeNull(),
  );

  await unfold(cardOf("猫"));
  await jobMenuAct(detail(), "この仕事を丸ごと消す");
  const dialog = () => screen.getByRole("dialog", { name: "動画を消す" });
  await fireEvent.click(
    within(dialog()).getByRole("button", { name: "やめる" }),
  );
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(cards()).toHaveLength(1);
  await jobMenuAct(detail(), "この仕事を丸ごと消す");
  await fireEvent.click(within(dialog()).getByRole("button", { name: "消す" }));
  await waitFor(() => expect(cards()).toHaveLength(0));
  expect(
    desk.asked.filter((one) => one.method === "DELETE").map((one) => one.path),
  ).toEqual([`/api/jobs/${job.id}`]);
});

it("a list that cannot be read offers to try again", async () => {
  desk.fails("GET /api/jobs");
  open(desk);
  await waitFor(() =>
    expect(screen.getByText("読み込みに失敗しました")).toBeTruthy(),
  );
  expect(words()).toBeTruthy();
  desk.mends("GET /api/jobs");
  await fireEvent.click(screen.getByRole("button", { name: "再試行" }));
  await waitFor(() =>
    expect(screen.queryByText("読み込みに失敗しました")).toBeNull(),
  );
  expect(screen.queryByRole("button", { name: "再試行" })).toBeNull();
});

it("orders made in quick succession reach the server one after the other", async () => {
  desk.label("解説");
  for (const text of ["一本目", "二本目", "三本目"]) {
    desk.has(text);
  }
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(3));
  await enableReorder();
  desk.hold("PUT /api/labels/default/order");
  grip(2).focus();
  await fireEvent.keyDown(grip(2), { key: "ArrowUp" });
  await fireEvent.keyDown(document.activeElement!, { key: "ArrowUp" });
  await waitFor(() => expect(listed()).toEqual(["三本目", "一本目", "二本目"]));
  await fireEvent.click(tab("解説"));
  await waitFor(() =>
    expect(
      screen.getByRole("tabpanel", { name: "解説" }).getAttribute("data-state"),
    ).toBe("success"),
  );
  desk.release("PUT /api/labels/default/order");
  const kept = () =>
    desk.jobs
      .filter((job) => job.label === "default")
      .map((job) => job.instruction);
  await waitFor(() => expect(kept()).toEqual(["三本目", "一本目", "二本目"]));
  const puts = desk.asked.filter((one) => one.method === "PUT");
  expect(puts, "the second order waited for the first").toHaveLength(2);
  await fireEvent.click(tab("未分類"));
  await waitFor(() => expect(listed()).toEqual(["三本目", "一本目", "二本目"]));
});

it("a page that comes back into sight reads the order again at once", async () => {
  const [first, second] = [desk.has("一本目"), desk.has("二本目")];
  await ready(desk);
  await waitFor(() => expect(listed()).toEqual(["一本目", "二本目"]));
  await desk.fetch("/api/labels/default/order", {
    method: "PUT",
    body: JSON.stringify({ jobs: [second.id, first.id] }),
  });
  document.dispatchEvent(new Event("visibilitychange"));
  await waitFor(() => expect(listed()).toEqual(["二本目", "一本目"]));
});

it("a video in the making says about how long such a video takes", async () => {
  desk.has("一本目");
  await ready(desk);
  const second = await order(desk, "二本目");
  desk.becomes(second.id, "generating");
  await poll();
  await waitFor(() =>
    expect(standing(cardOf("二本目"))).toMatch(
      /生成中 \d+:\d\d（およそ \d+:\d\d）$/,
    ),
  );
  expect(document.body.textContent).not.toContain("いつもは");
});

it("a desk with one model offers no choice, and makes its videos with that one", async () => {
  desk = fakeDesk({ info: "info.one" });
  await ready(desk);
  expect(screen.queryByRole("group", { name: "モデル" })).toBeNull();
  expect(document.querySelectorAll("form select")).toHaveLength(0);

  const job = await order(desk, "猫が振り向く");
  desk.becomes(job.id, "done");
  await poll();
  const card = () => cardOf("猫が振り向く");
  await waitFor(() => expect(card().querySelector("video")).not.toBeNull());
  await unfold(card());
  await fireEvent.click(within(detail()).getByText("詳しく"));
  expect(detail().querySelector(".made")?.textContent).toMatch(
    /^seed \d+・unet（8 step・euler・simple）$/,
  );

  const before = cards().length;
  await fireEvent.click(againOf(detail()));
  await waitFor(() => expect(desk.jobs[0].takes).toHaveLength(2));
  desk.becomes(job.id, "done-again");
  await poll();
  await waitFor(() =>
    expect(
      within(detail()).getAllByRole("radio", { name: /^テイク 2・出来た/ }),
    ).toHaveLength(1),
  );
  expect(cards()).toHaveLength(before);
  expect(detail().querySelector(".made")?.textContent).toMatch(
    /^unet（8 step・euler・simple）$/,
  );
});

it("a desk without image models offers no keyframe still mode", async () => {
  desk = fakeDesk({ info: "info.one" });
  await ready(desk);
  expect(screen.queryByRole("radio", { name: "KF候補" })).toBeNull();
  expect(screen.getByRole("radio", { name: "ラフ動画" })).toBeTruthy();
  expect(screen.getByRole("radio", { name: "本動画カット" })).toBeTruthy();
  expect(screen.getByRole("group", { name: "長さ" })).toBeTruthy();

  const job = await order(desk, "猫があくびをする");
  desk.becomes(job.id, "done");
  await poll();
  const card = () => cardOf("猫があくびをする");
  await waitFor(() => expect(card().querySelector("video")).not.toBeNull());
  await unfold(card());
  // Direct lossless frame-to-KF候補 works even without an AI image model configured
  expect(
    within(detail()).getByRole("button", {
      name: "最終コマで KF候補作成",
    }),
  ).toBeTruthy();
});

it("a job under way goes on when the server is started again, and the page follows it", async () => {
  desk = fakeDesk({ info: "info.one" });
  await ready(desk);
  const job = await order(desk, "猫が窓の外を見る");
  desk.becomes(job.id, "generating");
  await poll();
  const card = cardOf("猫が窓の外を見る");
  await waitFor(() =>
    expect(card.getAttribute("data-phase")).toBe("generating"),
  );
  const read = readings(desk);
  const phases = new Set<string>();
  new MutationObserver(() =>
    phases.add(card.getAttribute("data-phase") ?? ""),
  ).observe(card, { attributes: true, attributeFilter: ["data-phase"] });

  desk.fails("*");
  await poll();
  await waitFor(() =>
    expect(screen.getByText("最新の状態を読み込めていません")).toBeTruthy(),
  );
  desk.mends("*");
  await poll();
  await waitFor(() =>
    expect(screen.queryByText("最新の状態を読み込めていません")).toBeNull(),
  );
  expect(card.getAttribute("data-phase")).toBe("generating");

  desk.becomes(job.id, "done");
  await poll();
  await waitFor(() => expect(card.getAttribute("data-phase")).toBe("done"));
  expect(card.querySelectorAll("video")).toHaveLength(1);
  expect([...phases]).not.toContain("failed");
  expect(read.count).toBe(0);
  expect(document.contains(card)).toBe(true);
  expect(screen.queryByText("新しい版になりました")).toBeNull();
});

const idle = () => vi.advanceTimersByTimeAsync(4 * POLL_MS);

it("an open page with nothing in its form reads itself anew, once, when another version starts", async () => {
  await ready(desk);
  const before = words();
  const read = readings(desk);
  desk.fails("*");
  await idle();
  desk.version = "99.0.0";
  desk.mends("*");
  await idle();
  await waitFor(() => expect(read.count).toBe(1));
  await waitFor(() => expect(document.contains(before)).toBe(false));
  await waitFor(() =>
    expect(screen.getByText("新しい版になりました")).toBeTruthy(),
  );
  expect(read.count).toBe(1);
});

it("an open page that holds words and a picture offers to read itself anew and keeps them", async () => {
  await ready(desk);
  await fill(words(), "書きかけの指示");
  await fireEvent.click(within(slot("開始画")).getByRole("button"));
  const picker = screen.getByRole("dialog", { name: "開始画を選ぶ" });
  await fireEvent.click(
    within(picker).getByRole("button", { name: "ファイルから" }),
  );
  await chooseFiles([png("cat.png")]);
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "開始画を選ぶ" })).toBeNull(),
  );
  const picked = () =>
    within(slot("開始画")).getByRole("button", { name: "開始画を替える" });
  expect(picked()).toBeTruthy();
  const before = words();
  const read = readings(desk);
  desk.version = "99.0.0";
  await idle();
  const offer = await screen.findByRole("button", { name: "読み込み直す" });
  expect(screen.getByText("新しい版になりました")).toBeTruthy();
  expect(read.count).toBe(0);
  expect(document.contains(before)).toBe(true);
  expect((words() as HTMLTextAreaElement).value).toBe("書きかけの指示");
  expect(picked()).toBeTruthy();

  await fireEvent.click(offer);
  await waitFor(() => expect(read.count).toBe(1));
  await waitFor(() => expect(document.contains(before)).toBe(false));
});

it("directs a paused video at a timestamp via 演技指導, splices only the translated cue, and retakes or loads into workbench", async () => {
  const source = desk.has("ステージで踊る", "done", {
    seconds: 15,
    seed: 987654,
    prompt:
      "Stage scene 0.\n\nTimeline:\n- [0s-5.9s] She enters.\n\nnon_diegetic_music: N/A",
    clip_prompts: [
      "Stage scene 0.\n\nTimeline:\n- [0s-5.9s] She enters.\n\nnon_diegetic_music: N/A",
      "Stage scene 1.\n\nTimeline:\n- [0.9s-5.9s] She spins.\n\nnon_diegetic_music: N/A",
      "Stage scene 2.\n\nTimeline:\n- [0.9s-5.9s] She dances on stage.\n\nnon_diegetic_music: N/A",
    ],
  });
  source.takes[0].seed = 987654;
  await ready(desk);
  await waitFor(() => expect(listed()).toContain("ステージで踊る"));

  const d = await unfold(cardOf("ステージで踊る"));
  await fireEvent.click(within(d).getByRole("button", { name: "演技指導" }));
  const box = within(d).getByRole("region", { name: "演技指導" });
  await fireEvent.input(within(box).getByLabelText("指導する時刻（秒）"), {
    target: { value: "12.4" },
  });
  await fireEvent.input(within(box).getByLabelText("演技指導の内容"), {
    target: { value: "カメラを見て微笑む" },
  });
  await fireEvent.click(
    within(box).getByRole("button", { name: "翻訳してリテイク" }),
  );

  await waitFor(() =>
    expect(
      desk.asked.some(
        (one) => one.method === "POST" && one.path === "/api/jobs",
      ),
    ).toBe(true),
  );

  const translateReq = desk.asked.find(
    (one) => one.method === "POST" && one.path === "/api/cue-translate",
  );
  expect(translateReq?.body).toEqual({
    text: "カメラを見て微笑む",
    context: "Stage scene 2.",
  });

  const jobReq = desk.asked.find(
    (one) => one.method === "POST" && one.path === "/api/jobs",
  );
  const form = jobReq!.body as FormData;
  expect(form.get("seed")).toBe("987654");
  expect(form.get("seconds")).toBe("15");
  expect(form.get("instruction")).toContain(
    "[12.4秒 演技指導] カメラを見て微笑む",
  );
  const clips = form.getAll("clip_prompt").map(String);
  expect(clips).toHaveLength(3);
  expect(clips[0]).toContain("She enters.");
  expect(clips[1]).toContain("She spins.");
  expect(clips[2]).toContain("[3.9s-5.9s]");
  expect(clips[2]).toContain("Directing cue: カメラを見て微笑む.");

  // Secondary path: 窓口で編集 opens creation workbench in direct-prompt mode with spliced text + seed
  await unfold(cardOf("ステージで踊る"));
  const d2 = detail();
  await fireEvent.click(within(d2).getByRole("button", { name: "演技指導" }));
  const box2 = within(d2).getByRole("region", { name: "演技指導" });
  await fireEvent.input(within(box2).getByLabelText("指導する時刻（秒）"), {
    target: { value: "2.0" },
  });
  await fireEvent.input(within(box2).getByLabelText("演技指導の内容"), {
    target: { value: "右手を振る" },
  });
  await fireEvent.click(
    within(box2).getByRole("button", { name: "窓口で編集" }),
  );

  await waitFor(() =>
    expect((words() as HTMLTextAreaElement).value).toContain(
      "Directing cue: 右手を振る.",
    ),
  );
  expect((words() as HTMLTextAreaElement).value).toContain("\n---\n");
});

it("propagates an edited still onto a finished video via コマ編集 and opens the rippled video with provenance", async () => {
  const video = desk.has("歩道橋を歩く", "done", {
    seconds: 5,
    prompt: "Walking across a pedestrian bridge.",
  });
  const editedStill = desk.has("赤ジャケット補正", "done", {
    kind: "still",
    seconds: 0,
    source: { job_id: video.id, take: 1, time_secs: 2.1 },
  });
  await ready(desk);
  await waitFor(() => expect(listed()).toContain("歩道橋を歩く"));

  const d = await unfold(cardOf("歩道橋を歩く"));
  await fireEvent.click(within(d).getByRole("button", { name: "コマ編集" }));
  const box = within(d).getByRole("region", { name: "コマ編集" });

  // Click the derived still chip; timestamp auto-fills to 2.1s
  const chip = box.querySelector<HTMLButtonElement>(".ripple-chip")!;
  expect(chip.textContent).toContain("赤ジャケット補正");
  await fireEvent.click(chip);
  expect(
    (within(box).getByLabelText("アンカー 1 の時刻（秒）") as HTMLInputElement)
      .value,
  ).toBe("2.1");

  await fireEvent.input(within(box).getByLabelText("コマ編集のメモ"), {
    target: { value: "赤ジャケット反映" },
  });
  await fireEvent.click(
    within(box).getByRole("button", { name: "動画へ反映" }),
  );

  await waitFor(() =>
    expect(
      desk.asked.some(
        (one) =>
          one.method === "POST" &&
          one.path === `/api/jobs/${video.id}/takes/1/ripple`,
      ),
    ).toBe(true),
  );

  const req = desk.asked.find(
    (one) =>
      one.method === "POST" &&
      one.path === `/api/jobs/${video.id}/takes/1/ripple`,
  )!;
  const form = req.body as FormData;
  expect(form.get("anchor_1")).toBe(`still:${editedStill.id}`);
  expect(form.get("time_1")).toBe("2.1");
  expect(form.get("note")).toBe("赤ジャケット反映");

  // The newly created Ripple video auto-opens in detail with provenance back to the source video
  await waitFor(() =>
    expect(detail().textContent).toContain("赤ジャケット反映"),
  );
  expect(
    within(detail()).getByRole("button", { name: /元の動画を開く/ }),
  ).toBeTruthy();
});
