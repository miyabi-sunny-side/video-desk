import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Info, Job, Kind, Phase, Take } from "./api";
import Icon from "./Icon.svelte";
import JobDetail from "./JobDetail.svelte";
import JobRow from "./JobRow.svelte";

const NOW = 2000;

function take(n: number, phase: Phase, patch: Partial<Take> = {}): Take {
  return {
    n,
    seed: 100 + n,
    phase,
    phase_since_unix: 1000,
    waiting_for: [],
    failure: phase === "failed" ? { at: "comfyui", message: "HTTP 500" } : null,
    video: phase === "done" ? `video/desk/j1-t${n}_00001_.mp4` : null,
    took: {
      writing: null,
      waiting: null,
      swapping: null,
      generating: phase === "done" ? 60 : null,
    },
    model: null,
    image_model: null,
    ...patch,
  };
}

function job(
  kind: Kind,
  instruction: string,
  takes: Take[],
  patch: Partial<Job> = {},
): Job {
  const shown = takes.find((one) => one.phase === "done") ?? takes[0];
  return {
    id: "j1",
    created_unix: 1000,
    instruction,
    raw: false,
    seconds: kind === "still" ? 0 : 5,
    shape: "wide",
    seed: shown.seed,
    pictures: { first: null, last: null, base: null, refs: [] },
    phase: shown.phase,
    phase_since_unix: shown.phase_since_unix,
    waiting_for: shown.waiting_for,
    failure: shown.failure,
    prompt: null,
    wording: "written",
    video: shown.video,
    took: shown.took,
    label: "default",
    model: shown.model,
    kind,
    image_model: shown.image_model,
    takes,
    chosen: null,
    using: takes.find((one) => one.phase === "done")?.n ?? null,
    take: shown.n,
    last_take: Math.max(...takes.map((one) => one.n)),
    ...patch,
  };
}

const MODEL = {
  name: "本体 A",
  unet: "model-a.safetensors",
  steps: 8,
  sampler: "euler",
  scheduler: "simple",
};

const INFO: Info = {
  seconds: [3, 5],
  default_seconds: 5,
  max_refs: 9,
  fps: 24,
  ffmpeg: true,
  models: [MODEL],
  default_model: "本体 A",
  video_megapixels: 0.4,
  upscale: true,
  version: "0.0.0",
};

const TWO: Info = {
  ...INFO,
  models: [MODEL, { ...MODEL, name: "本体 B", unet: "model-b.safetensors" }],
};

function renderRow(
  one: Job,
  props: Partial<Parameters<typeof JobRow>[1]> = {},
) {
  return render(JobRow, {
    props: {
      job: one,
      now: NOW,
      usual: () => null,
      number: null,
      grip: {},
      onselect: () => {},
      ondiscard: () => {},
      ...props,
    },
  });
}

function renderDetail(
  one: Job,
  info: Info = INFO,
  props: Partial<Parameters<typeof JobDetail>[1]> = {},
) {
  return render(JobDetail, {
    props: {
      job: one,
      info,
      now: NOW,
      usual: () => null,
      fps: 24,
      onclose: () => {},
      onagain: () => {},
      onwith: () => {},
      onrefine: () => {},
      onfinish1mp: () => {},
      onupscale: () => {},
      onmilestone: () => {},
      onarchive: () => {},
      oncreatekeyframe: () => {},
      onopenjob: () => {},
      ongachaFromStill: () => {},
      onedit: () => {},
      oncancel: () => {},
      ondelete: () => {},
      ondiscard: () => {},
      onforget: () => {},
      onsettle: () => {},
      onchoose: () => {},
      onretake: () => {},
      onmove: () => {},
      ...props,
    },
  });
}

function drawn(name: string): string {
  const { container, unmount } = render(Icon, { props: { name } });
  const svg = container.querySelector("svg")!.outerHTML;
  unmount();
  return svg;
}

describe("JobRow (compact shelf item)", () => {
  afterEach(cleanup);

  it("shows film or image kind icon across all phases and hides drag grip by default", () => {
    const film = drawn("film");
    const image = drawn("image");
    for (const kind of ["video", "still"] as const) {
      const { container, unmount } = renderRow(
        job(kind, "りんごが転がる", [take(1, "done")]),
      );
      expect(container.querySelector(".rail")).toBeNull();
      const mark = container.querySelector(".kind svg");
      expect(mark?.outerHTML, kind).toBe(kind === "video" ? film : image);
      unmount();
    }
  });

  it("shows the left drag grip only when reordering mode is active", () => {
    const { container } = renderRow(job("video", "一本目", [take(1, "done")]), {
      reordering: true,
      number: 1,
    });
    expect(container.querySelector(".rail .grip")).not.toBeNull();
    expect(
      screen.getByRole("button", { name: "1 本目。順番を入れ替える" }),
    ).toBeTruthy();
  });

  it("names the row with kind, status, words, and tally", () => {
    renderRow(
      job("video", "三本の動画", [
        take(1, "done"),
        take(2, "done"),
        take(3, "failed"),
      ]),
    );
    expect(
      screen.getByRole("button", {
        name: "動画 三本の動画 テイク 3 件・出来た 2 件",
      }),
    ).toBeTruthy();
  });

  it("shows milestone star when pinned", () => {
    const { container } = renderRow(
      job("video", "確定カット", [take(1, "done")], { milestone: true }),
    );
    expect(container.querySelector(".star-mark")).not.toBeNull();
  });
});

describe("JobDetail (Director selection stage)", () => {
  afterEach(cleanup);

  it("shows single 清書して 1MP 化 on rough videos (even 0.4MP), shows 1MP 化 on full-step rough videos, and preserves 清書 + 2 倍化 on 本動画カット", async () => {
    const onrefine = vi.fn();
    const onfinish1mp = vi.fn();
    const onupscale = vi.fn();
    const onmilestone = vi.fn();
    const onopenjob = vi.fn();
    const rough = job(
      "video",
      "ラフ動画テスト",
      [take(1, "done", { model: MODEL, sample_steps: 2, megapixels: 0.2 })],
      { model: MODEL },
    );
    const derivedKf = job(
      "still",
      "ラフ動画テスト（最終コマ）",
      [take(1, "done")],
      {
        source: { job_id: rough.id, take: 1, time_secs: 4.9 },
      },
    );
    const { unmount } = renderDetail(rough, INFO, {
      onrefine,
      onfinish1mp,
      onupscale,
      onmilestone,
      onopenjob,
      derivedJobs: [derivedKf],
    });
    expect(screen.getByText("ラフ動画")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "カット OK" })).toBeNull();
    expect(screen.queryByRole("button", { name: "清書" })).toBeNull();
    expect(screen.queryByRole("button", { name: "2 倍化" })).toBeNull();
    await fireEvent.click(
      screen.getByRole("button", { name: "清書して 1MP 化" }),
    );
    expect(onfinish1mp).toHaveBeenCalledWith(1);
    expect(
      screen.getByRole("button", { name: "今のコマで KF候補作成" }),
    ).toBeTruthy();
    expect(
      screen.getByRole("button", { name: "最終コマで KF候補作成" }),
    ).toBeTruthy();
    await fireEvent.click(
      screen.getByRole("button", { name: "ラフ動画テスト（最終コマ）" }),
    );
    expect(onopenjob).toHaveBeenCalledWith(derivedKf.id);
    unmount();

    // 0.4MP rough video MUST still use 1MP finish (never cut refine modal!)
    const rough04 = job(
      "video",
      "高解像度ラフ動画",
      [take(1, "done", { model: MODEL, sample_steps: 2 })],
      { model: MODEL },
    );
    const { unmount: unmount04 } = renderDetail(rough04, INFO, {
      onrefine,
      onfinish1mp,
      onupscale,
      onmilestone,
    });
    expect(screen.getByText("ラフ動画")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "清書" })).toBeNull();
    await fireEvent.click(
      screen.getByRole("button", { name: "清書して 1MP 化" }),
    );
    expect(onfinish1mp).toHaveBeenCalledTimes(2);
    unmount04();

    // Full-step rough video shows 1MP 化 (direct 1MP upscale without redundant step refine)
    const roughFull = job(
      "video",
      "標準ステップラフ動画",
      [take(1, "done", { model: MODEL })],
      { model: MODEL },
    );
    const { unmount: unmountFull } = renderDetail(roughFull, INFO, {
      onrefine,
      onfinish1mp,
      onupscale,
    });
    expect(screen.queryByRole("button", { name: "2 倍化" })).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: "1MP 化" }));
    expect(onfinish1mp).toHaveBeenCalledTimes(3);
    unmountFull();

    const cut = job(
      "video",
      "下書き本動画カット",
      [take(1, "done", { model: MODEL, sample_steps: 2, megapixels: 0.2 })],
      { model: MODEL, between: ["kf1", "kf2"], cut: true },
    );
    renderDetail(cut, INFO, {
      onrefine,
      onfinish1mp,
      onupscale,
      onmilestone,
    });

    expect(screen.getByText("本動画カット")).toBeTruthy();
    expect(
      screen.queryByRole("button", { name: "清書して 1MP 化" }),
    ).toBeNull();
    expect(screen.queryByRole("button", { name: "2 倍化" })).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: "清書" }));
    const modal = screen.getByRole("dialog", { name: "清書" });
    await fireEvent.click(within(modal).getByRole("button", { name: "実行" }));
    expect(onrefine).toHaveBeenCalledWith(1, { upscale: true });

    await fireEvent.click(screen.getByRole("button", { name: "カット OK" }));
    expect(onmilestone).toHaveBeenCalledWith(true, 1);
  });

  it("preserves draft quality overrides when rolling +1, +3, or all-model extra takes", async () => {
    const onagain = vi.fn();
    const onwith = vi.fn();
    const fastDraft = job(
      "video",
      "爆速ラフ動画",
      [
        take(1, "done", {
          model: MODEL,
          sample_steps: 4,
          megapixels: 0.1,
          ref_image_size: "max",
        }),
      ],
      { model: MODEL },
    );
    renderDetail(fastDraft, TWO, { onagain, onwith });

    expect(screen.getByText("0.1MP・4step・設定画 max")).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "＋1" }));
    expect(onagain).toHaveBeenLastCalledWith("本体 A", {
      steps: 4,
      megapixels: 0.1,
      ref_image_size: "max",
    });

    await fireEvent.click(screen.getByRole("button", { name: "＋3" }));
    expect(onagain).toHaveBeenLastCalledWith("本体 A", {
      steps: 4,
      megapixels: 0.1,
      ref_image_size: "max",
      count: 3,
    });

    await fireEvent.click(
      screen.getByRole("button", { name: "全モデル ＋1 巡" }),
    );
    expect(onwith).toHaveBeenCalledWith(["本体 A", "本体 B"], {
      steps: 4,
      megapixels: 0.1,
      ref_image_size: "max",
    });
  });

  it("isolates job-level copy/edit/move/delete inside the header ⋯ menu and removes legacy TV-remote icons", async () => {
    const oncopystyle = vi.fn();
    const onedit = vi.fn();
    const onmove = vi.fn();
    const ondelete = vi.fn();
    const one = job(
      "video",
      "りんごが転がる",
      [take(1, "done"), take(2, "done"), take(3, "failed")],
      { chosen: 2, using: 2 },
    );
    const { container } = renderDetail(one, TWO, {
      oncopystyle,
      onedit,
      onmove,
      ondelete,
    });

    // Legacy 8-icon toolbar & scissors/after-processing are gone
    expect(container.querySelector(".foot .actions")).toBeNull();
    expect(screen.queryByRole("button", { name: "コマを切り出す" })).toBeNull();
    expect(screen.queryByRole("button", { name: "後処理" })).toBeNull();

    // Adopted take badge is accented in the takes strip
    const numbers = Array.from(
      container.querySelectorAll<HTMLElement>(".takes .pill .n"),
    );
    expect(numbers.map((n) => n.classList.contains("adopted"))).toEqual([
      false,
      true,
      false,
    ]);
    expect(
      screen.getByRole("radio", { name: "テイク 2・出来た・採用" }),
    ).toBeTruthy();

    // Header ⋯ menu opens job-level operations
    await fireEvent.click(
      screen.getByRole("button", { name: "この仕事のメニュー" }),
    );
    await fireEvent.click(
      screen.getByRole("menuitem", { name: "プロンプトと設定画をコピー" }),
    );
    expect(oncopystyle).toHaveBeenCalledOnce();

    await fireEvent.click(
      screen.getByRole("button", { name: "この仕事のメニュー" }),
    );
    await fireEvent.click(
      screen.getByRole("menuitem", { name: "この仕事を丸ごと消す" }),
    );
    expect(ondelete).toHaveBeenCalledOnce();
  });

  it("hides refine on full-step takes and hides 2x upscale when upscaling is disabled", () => {
    const full = job("video", "本番動画", [take(1, "done", { model: MODEL })], {
      model: MODEL,
    });
    renderDetail(full, { ...INFO, upscale: false });
    expect(screen.queryByRole("button", { name: "清書" })).toBeNull();
    expect(screen.queryByRole("button", { name: "2 倍化" })).toBeNull();
  });

  it("opens the refine modal with 8step and 2x both checked by default on draft cuts", async () => {
    const onrefine = vi.fn();
    const onupscale = vi.fn();
    const draft = job(
      "video",
      "本カット下書き",
      [take(1, "done", { model: MODEL, sample_steps: 2 })],
      { model: MODEL, cut: true },
    );
    render(JobDetail, {
      job: draft,
      info: { ...INFO, upscale: true },
      now: 120,
      usual: () => null,
      fps: 24,
      onclose: vi.fn(),
      onagain: vi.fn(),
      onwith: vi.fn(),
      onrefine,
      onupscale,
      onmilestone: vi.fn(),
      oncreatekeyframe: vi.fn(),
      ongachaFromStill: vi.fn(),
      onedit: vi.fn(),
      oncancel: vi.fn(),
      ondelete: vi.fn(),
      ondiscard: vi.fn(),
      onforget: vi.fn(),
      onsettle: vi.fn(),
      onchoose: vi.fn(),
      onretake: vi.fn(),
      onmove: vi.fn(),
    });

    // Draft cut shows single 清書 entry, hiding separate 2 倍化 button
    expect(screen.queryByRole("button", { name: "2 倍化" })).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: "清書" }));
    const modal = screen.getByRole("dialog", { name: "清書" });
    const stepsBox = within(modal).getByRole<HTMLInputElement>("checkbox", {
      name: /標準ステップ清書（8step）/,
    });
    const upscaleBox = within(modal).getByRole<HTMLInputElement>("checkbox", {
      name: /解像度 2 倍化/,
    });
    const runBtn = within(modal).getByRole<HTMLButtonElement>("button", {
      name: "実行",
    });
    expect(stepsBox.checked).toBe(true);
    expect(upscaleBox.checked).toBe(true);
    expect(runBtn.disabled).toBe(false);

    // Unchecking both disables 実行
    await fireEvent.click(stepsBox);
    await fireEvent.click(upscaleBox);
    expect(runBtn.disabled).toBe(true);

    // Cancel closes without calling either handler
    await fireEvent.click(
      within(modal).getByRole("button", { name: "やめる" }),
    );
    expect(screen.queryByRole("dialog", { name: "清書" })).toBeNull();
    expect(onrefine).not.toHaveBeenCalled();
    expect(onupscale).not.toHaveBeenCalled();

    // Default run chains 8step -> 2x
    await fireEvent.click(screen.getByRole("button", { name: "清書" }));
    await fireEvent.click(
      within(screen.getByRole("dialog", { name: "清書" })).getByRole("button", {
        name: "実行",
      }),
    );
    expect(onrefine).toHaveBeenLastCalledWith(1, { upscale: true });
    expect(screen.queryByRole("dialog", { name: "清書" })).toBeNull();

    // Unchecking 2x runs 8step only
    await fireEvent.click(screen.getByRole("button", { name: "清書" }));
    let d = screen.getByRole("dialog", { name: "清書" });
    await fireEvent.click(
      within(d).getByRole("checkbox", { name: /解像度 2 倍化/ }),
    );
    await fireEvent.click(within(d).getByRole("button", { name: "実行" }));
    expect(onrefine).toHaveBeenLastCalledWith(1, undefined);

    // Unchecking 8step runs direct 2x upscale only
    await fireEvent.click(screen.getByRole("button", { name: "清書" }));
    d = screen.getByRole("dialog", { name: "清書" });
    await fireEvent.click(
      within(d).getByRole("checkbox", { name: /標準ステップ清書/ }),
    );
    await fireEvent.click(within(d).getByRole("button", { name: "実行" }));
    expect(onupscale).toHaveBeenLastCalledWith(1);
  });

  it("runs refine directly without modal when upscaling is disabled and shows 2 倍化 directly on full-step takes", async () => {
    const onrefine = vi.fn();
    const onupscale = vi.fn();
    const draft = job(
      "video",
      "下書き",
      [take(1, "done", { model: MODEL, sample_steps: 2 })],
      { model: MODEL },
    );
    const { unmount } = render(JobDetail, {
      job: draft,
      info: { ...INFO, upscale: false },
      now: 120,
      usual: () => null,
      fps: 24,
      onclose: vi.fn(),
      onagain: vi.fn(),
      onwith: vi.fn(),
      onrefine,
      onupscale,
      onmilestone: vi.fn(),
      oncreatekeyframe: vi.fn(),
      ongachaFromStill: vi.fn(),
      onedit: vi.fn(),
      oncancel: vi.fn(),
      ondelete: vi.fn(),
      ondiscard: vi.fn(),
      onforget: vi.fn(),
      onsettle: vi.fn(),
      onchoose: vi.fn(),
      onretake: vi.fn(),
      onmove: vi.fn(),
    });
    await fireEvent.click(screen.getByRole("button", { name: "清書" }));
    expect(screen.queryByRole("dialog", { name: "清書" })).toBeNull();
    expect(onrefine).toHaveBeenCalledWith(1);
    unmount();

    const full = job("video", "標準動画", [take(1, "done", { model: MODEL })], {
      model: MODEL,
      cut: true,
    });
    render(JobDetail, {
      job: full,
      info: { ...INFO, upscale: true },
      now: 120,
      usual: () => null,
      fps: 24,
      onclose: vi.fn(),
      onagain: vi.fn(),
      onwith: vi.fn(),
      onrefine,
      onupscale,
      onmilestone: vi.fn(),
      oncreatekeyframe: vi.fn(),
      ongachaFromStill: vi.fn(),
      onedit: vi.fn(),
      oncancel: vi.fn(),
      ondelete: vi.fn(),
      ondiscard: vi.fn(),
      onforget: vi.fn(),
      onsettle: vi.fn(),
      onchoose: vi.fn(),
      onretake: vi.fn(),
      onmove: vi.fn(),
    });
    expect(screen.queryByRole("button", { name: "清書" })).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: "2 倍化" }));
    expect(onupscale).toHaveBeenCalledWith(1);
  });

  it("hides the extra-take bar on directly imported Storyboard keyframes", () => {
    const imported = job("still", "0秒基準", [take(1, "done")], {
      raw: true,
      prompt: null,
      image_model: null,
      milestone: true,
      chosen: 1,
      using: 1,
    });
    renderDetail(imported, INFO);
    expect(screen.queryByRole("group", { name: "追加テイク" })).toBeNull();
    expect(screen.getByRole("button", { name: "KF 採用済み" })).toBeTruthy();
  });

  it("plays video without loop and restarts from 0 when clicking the active ended take pill", async () => {
    const { container } = renderDetail(
      job("video", "りんごが転がる", [take(1, "done"), take(2, "done")]),
    );
    const video = container.querySelector("video")!;
    expect(video.hasAttribute("controls")).toBe(true);
    expect(video.loop).toBe(false);
    const onShow = screen.getByRole("radio", {
      name: "テイク 1・出来た・採用",
    });
    Object.defineProperty(video, "paused", {
      value: true,
      configurable: true,
      writable: true,
    });
    Object.defineProperty(video, "currentTime", {
      value: 5,
      configurable: true,
      writable: true,
    });
    await fireEvent(video, new Event("ended"));
    await fireEvent.click(onShow);
    expect(video.currentTime).toBe(0);
  });

  it("enforces one Primary CTA, renders static 採用中 chip instead of disabled adopt button, and keeps 本採用（他を消す） in ⋯ menu", async () => {
    const onedit = vi.fn();
    const onchoose = vi.fn();
    const onsettle = vi.fn();
    const roughMulti = job(
      "video",
      "思い通りに動かないラフ",
      [
        take(1, "done", { model: MODEL, sample_steps: 2, megapixels: 0.2 }),
        take(2, "done", { model: MODEL, sample_steps: 2, megapixels: 0.2 }),
      ],
      { model: MODEL, chosen: 1, using: 1 },
    );
    const { container, unmount } = renderDetail(roughMulti, INFO, {
      onedit,
      onchoose,
      onsettle,
    });
    expect(container.querySelectorAll("button.btn.primary")).toHaveLength(1);
    expect(
      container.querySelector("button.btn.primary")?.textContent?.trim(),
    ).toBe("最終コマで KF候補作成");
    // Adopted take renders as static status chip, never as a disabled button.
    const card = screen.getByRole("group", { name: "このテイクへの操作" });
    expect(within(card).queryByRole("button", { name: /採用/ })).toBeNull();
    expect(card.querySelector(".adopted-chip")?.textContent).toContain(
      "採用中",
    );
    expect(
      within(card).queryByRole("button", { name: "本採用（他を消す）" }),
    ).toBeNull();

    // Switching to unadopted take 2 shows an enabled 採用 button.
    await fireEvent.click(screen.getByRole("radio", { name: /^テイク 2/ }));
    const adoptBtn = within(card).getByRole("button", { name: "採用" });
    expect((adoptBtn as HTMLButtonElement).disabled).toBe(false);
    await fireEvent.click(adoptBtn);
    expect(onchoose).toHaveBeenCalledWith(2);

    // Editing actions stay grouped in secondary row and リテイク calls onedit.
    await fireEvent.click(
      within(card).getByRole("button", { name: "リテイク" }),
    );
    expect(onedit).toHaveBeenCalledOnce();

    // Destructive 本採用（他を消す） is tucked inside the ⋯ job menu.
    await fireEvent.click(
      screen.getByRole("button", { name: "この仕事のメニュー" }),
    );
    await fireEvent.click(
      screen.getByRole("menuitem", { name: "本採用（他を消す）" }),
    );
    expect(onsettle).toHaveBeenCalledWith(2);
    unmount();

    const cutMulti = job(
      "video",
      "思い通りに動かないカット",
      [
        take(1, "done", { model: MODEL, sample_steps: 2 }),
        take(2, "done", { model: MODEL, sample_steps: 2 }),
      ],
      { model: MODEL, cut: true },
    );
    const { container: cutContainer } = renderDetail(cutMulti, INFO, {
      onedit,
    });
    expect(cutContainer.querySelectorAll("button.btn.primary")).toHaveLength(1);
    expect(
      cutContainer.querySelector("button.btn.primary")?.textContent?.trim(),
    ).toBe("カット OK");
    const cutCard = screen.getByRole("group", { name: "このテイクへの操作" });
    expect(within(cutCard).getByRole("button", { name: "清書" })).toBeTruthy();
    expect(
      within(cutCard).getByRole("button", { name: "リテイク" }),
    ).toBeTruthy();
  });

  it("renders only setting and timeline without any redundant gist paragraph while generating or in details", () => {
    const generating = job(
      "video",
      "猫がゆっくり振り向く",
      [take(1, "generating", { model: MODEL })],
      {
        setting: "晴れた日の窓辺",
        prompt: "A cat slowly turns around.",
        model: MODEL,
      },
    );
    const { container, unmount } = renderDetail(generating, INFO);
    expect(container.querySelector(".gist")).toBeNull();
    const headWords = Array.from(
      container.querySelectorAll(".prompt-body .words"),
    ).map((el) => el.textContent?.trim());
    expect(headWords).toEqual([
      "設定晴れた日の窓辺",
      "タイムライン猫がゆっくり振り向く",
    ]);
    const details = container.querySelector("details");
    expect(details?.querySelector(".said")).toBeNull();
    expect(details?.querySelector("pre")?.textContent).toBe(
      "A cat slowly turns around.",
    );
    unmount();
  });

  it("opens the 演技指導 drawer from the paused timestamp, queues multiple cues, and invokes ondirect", async () => {
    const ondirect = vi.fn().mockResolvedValue(undefined);
    const single = job(
      "video",
      "ステージで踊る",
      [take(1, "done", { seed: 4242, model: MODEL })],
      {
        seconds: 8,
        prompt: "Scene 0.\n\nTimeline:\n- [0s-8s] She dances.",
        model: MODEL,
      },
    );
    const { container, unmount } = renderDetail(single, INFO, { ondirect });

    const videoEl = container.querySelector("video") as HTMLVideoElement;
    const pauseSpy = vi
      .spyOn(videoEl, "pause")
      .mockImplementation(() => undefined);
    Object.defineProperty(videoEl, "duration", {
      value: 8,
      configurable: true,
    });
    videoEl.currentTime = 5.4;

    const btn = screen.getByRole("button", { name: "演技指導" });
    await fireEvent.click(btn);
    expect(pauseSpy).toHaveBeenCalledTimes(1);

    const box = screen.getByRole("region", { name: "演技指導" });
    const timeInput = within(box).getByLabelText(
      "指導する時刻（秒）",
    ) as HTMLInputElement;
    expect(timeInput.value).toBe("5.4");
    expect(box.textContent).not.toContain("クリップ");

    // Queue first cue, then scrub video to second timestamp and submit both
    const cueInput = within(box).getByLabelText(
      "演技指導の内容",
    ) as HTMLInputElement;
    await fireEvent.input(cueInput, {
      target: { value: "カメラを見て微笑む" },
    });
    await fireEvent.click(
      within(box).getByRole("button", { name: "＋ 別時刻" }),
    );
    expect(box.textContent).toContain("5.4 秒");

    videoEl.currentTime = 2.0;
    await fireEvent.seeked(videoEl);
    expect(timeInput.value).toBe("2.0");

    await fireEvent.input(cueInput, { target: { value: "右手を振る" } });
    await fireEvent.click(
      within(box).getByRole("button", { name: "翻訳してリテイク" }),
    );

    expect(ondirect).toHaveBeenCalledTimes(1);
    expect(ondirect).toHaveBeenCalledWith(
      single.takes[0],
      [
        { timeSecs: 5.4, text: "カメラを見て微笑む" },
        { timeSecs: 2.0, text: "右手を振る" },
      ],
      { keepSeed: true, mode: "submit" },
    );
    // Drawer closes cleanly after successful submission
    expect(screen.queryByRole("region", { name: "演技指導" })).toBeNull();
    unmount();
  });

  it("displays legacy saved multi-clip jobs read-only without 演技指導", () => {
    const ondirect = vi.fn().mockResolvedValue(undefined);
    const legacy = job(
      "video",
      "過去の長尺動画",
      [take(1, "done", { seed: 4242, model: MODEL })],
      {
        seconds: 15,
        prompt: "Legacy clip 1.",
        clip_prompts: ["Legacy clip 1.", "Legacy clip 2."],
        model: MODEL,
      },
    );
    const { container, unmount } = renderDetail(legacy, INFO, { ondirect });
    expect(container.querySelector("video")).not.toBeNull();
    expect(screen.queryByRole("button", { name: "演技指導" })).toBeNull();
    const details = container.querySelector("details.tech-details");
    expect(details?.textContent).toContain("Legacy clip 1.");
    expect(details?.textContent).toContain("Legacy clip 2.");
    unmount();
  });

  it("hides 演技指導 for stills or promptless jobs, and supports 窓口で編集 with keepSeed toggle", async () => {
    const ondirect = vi.fn().mockResolvedValue(undefined);
    const stillJob = job("still", "笑顔の少女", [take(1, "done")], {
      prompt: "A smiling girl.",
    });
    const r1 = renderDetail(stillJob, INFO, { ondirect });
    expect(screen.queryByRole("button", { name: "演技指導" })).toBeNull();
    r1.unmount();

    const single = job(
      "video",
      "猫が歩く",
      [take(1, "done", { seed: 777, model: MODEL })],
      {
        seconds: 5,
        prompt: "A cat.\n\nTimeline:\n- [0s-5s] The cat walks.",
        model: MODEL,
      },
    );
    const r2 = renderDetail(single, INFO, { ondirect });
    await fireEvent.click(screen.getByRole("button", { name: "演技指導" }));
    const box = screen.getByRole("region", { name: "演技指導" });
    await fireEvent.input(within(box).getByLabelText("指導する時刻（秒）"), {
      target: { value: "2.5" },
    });
    await fireEvent.input(within(box).getByLabelText("演技指導の内容"), {
      target: { value: "ゆっくり瞬きする" },
    });
    await fireEvent.click(within(box).getByLabelText("同じ seed"));
    await fireEvent.click(
      within(box).getByRole("button", { name: "窓口で編集" }),
    );
    expect(ondirect).toHaveBeenCalledWith(
      single.takes[0],
      [{ timeSecs: 2.5, text: "ゆっくり瞬きする" }],
      { keepSeed: false, mode: "edit" },
    );
    r2.unmount();
  });

  it("manages コマ編集 drawer visibility, 1-click still chips with auto timestamp, 2-anchor 5.8s span validation, file upload, and onripple submission", async () => {
    const onripple = vi.fn().mockResolvedValue(undefined);
    const ondirect = vi.fn().mockResolvedValue(undefined);
    const vid = job(
      "video",
      "猫が歩く",
      [take(1, "done", { seed: 303, model: MODEL })],
      {
        id: "vid1",
        seconds: 10,
        prompt: "A cat walks.",
        model: MODEL,
      },
    );
    // Hidden when info.ripple is absent/false
    const r0 = renderDetail(vid, { ...INFO, ripple: false }, { onripple });
    expect(screen.queryByRole("button", { name: "コマ編集" })).toBeNull();
    r0.unmount();

    // Hidden on still jobs even when info.ripple is true
    const stillJob = job("still", "笑顔の少女", [take(1, "done")], {
      id: "st1",
    });
    const rStill = renderDetail(
      stillJob,
      { ...INFO, ripple: true },
      { onripple },
    );
    expect(screen.queryByRole("button", { name: "コマ編集" })).toBeNull();
    rStill.unmount();

    // Derived still (extracted from vid1 at 2.1s) + unrelated still
    const derivedStill = job(
      "still",
      "赤ジャケット版（2.1秒）",
      [take(1, "done")],
      {
        id: "st-derived",
        created_unix: 1050,
        source: { job_id: "vid1", take: 1, time_secs: 2.1 },
      },
    );
    const otherStill = job("still", "別カット静止画", [take(1, "done")], {
      id: "st-other",
      created_unix: 1100,
    });

    const createObjectURL = vi
      .spyOn(URL, "createObjectURL")
      .mockReturnValue("blob:anchor2");
    const revokeObjectURL = vi
      .spyOn(URL, "revokeObjectURL")
      .mockImplementation(() => undefined);

    const { container, unmount } = renderDetail(
      vid,
      { ...INFO, ripple: true },
      {
        onripple,
        ondirect,
        stillCandidates: [otherStill, derivedStill],
      },
    );

    // Mutually exclusive with 演技指導
    await fireEvent.click(screen.getByRole("button", { name: "演技指導" }));
    expect(screen.getByRole("region", { name: "演技指導" })).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "コマ編集" }));
    expect(screen.queryByRole("region", { name: "演技指導" })).toBeNull();

    const box = screen.getByRole("region", { name: "コマ編集" });
    const submitBtn = within(box).getByRole("button", {
      name: "動画へ反映",
    }) as HTMLButtonElement;
    expect(submitBtn.disabled).toBe(true);

    // Source-derived still appears first among chips and auto-fills timestamp on click
    const chips = box.querySelectorAll<HTMLButtonElement>(".ripple-chip");
    expect(chips).toHaveLength(2);
    expect(chips[0].textContent).toContain("赤ジャケット版");
    expect(chips[0].textContent).toContain("2.1秒");
    await fireEvent.click(chips[0]);

    const t1 = within(box).getByLabelText(
      "アンカー 1 の時刻（秒）",
    ) as HTMLInputElement;
    expect(t1.value).toBe("2.1");
    expect(box.textContent).toContain("50f");
    expect(submitBtn.disabled).toBe(false);

    // Add Anchor 2, attach external PNG via file input, verify >5.8s span validation
    await fireEvent.click(
      within(box).getByRole("button", { name: "＋ アンカー 2" }),
    );
    const t2 = within(box).getByLabelText(
      "アンカー 2 の時刻（秒）",
    ) as HTMLInputElement;
    await fireEvent.input(t2, { target: { value: "9.0" } });

    const pngButtons = within(box).getAllByRole("button", {
      name: "PNG を選ぶ",
    });
    await fireEvent.click(pngButtons[0]);
    const fileInput =
      box.querySelector<HTMLInputElement>('input[type="file"]')!;
    const uploaded = new File([new Uint8Array([1, 2, 3])], "frame2.png", {
      type: "image/png",
    });
    Object.defineProperty(fileInput, "files", {
      value: [uploaded],
      configurable: true,
    });
    await fireEvent.change(fileInput);

    expect(within(box).getByRole("alert").textContent).toContain("5.8 秒以内");
    expect(submitBtn.disabled).toBe(true);

    // Bring Anchor 2 within 5.8s, add memo, submit
    await fireEvent.input(t2, { target: { value: "4.5" } });
    expect(within(box).queryByRole("alert")).toBeNull();
    expect(submitBtn.disabled).toBe(false);

    await fireEvent.input(within(box).getByLabelText("コマ編集のメモ"), {
      target: { value: "赤いジャケットに修正" },
    });
    await fireEvent.click(submitBtn);

    expect(onripple).toHaveBeenCalledTimes(1);
    const [calledTake, calledAnchors, calledOpts] = onripple.mock.calls[0];
    expect(calledTake).toEqual(vid.takes[0]);
    expect(calledAnchors).toHaveLength(2);
    expect(calledAnchors[0]).toEqual({
      timeSecs: 2.1,
      source: "still:st-derived",
    });
    expect(calledAnchors[1].timeSecs).toBe(4.5);
    expect(calledAnchors[1].source).toBe(uploaded);
    expect(calledOpts).toEqual({ note: "赤いジャケットに修正" });
    expect(screen.queryByRole("region", { name: "コマ編集" })).toBeNull();
    expect(createObjectURL).toHaveBeenCalledTimes(1);
    expect(revokeObjectURL).toHaveBeenCalledWith("blob:anchor2");
    expect(container.querySelector(".ripple-box")).toBeNull();

    createObjectURL.mockRestore();
    revokeObjectURL.mockRestore();
    unmount();
  });

  it("shows ripple anchor thumbnails in the prompt card for a rippled video job", () => {
    const rippled = job(
      "video",
      "元動画 [コマ編集] 赤ジャケット",
      [take(1, "done", { model: MODEL })],
      {
        id: "rip1",
        source: { job_id: "vid1", take: 1, time_secs: 2.1 },
        ripple: {
          video_file: "ripple_source.mp4",
          width: 832,
          height: 480,
          total_frames: 124,
          anchors: [{ frame: 50, time_secs: 2.1, file: "ripple_anchor_1.png" }],
        },
      },
    );
    const { container, unmount } = renderDetail(rippled, {
      ...INFO,
      ripple: true,
    });
    const promptCard = container.querySelector(".prompt-card");
    expect(promptCard).not.toBeNull();
    const img = promptCard!.querySelector<HTMLImageElement>("img.used");
    expect(img?.getAttribute("src")).toBe(
      "/api/jobs/rip1/pictures/ripple_anchor_1.thumb.jpg",
    );
    expect(promptCard!.textContent).toContain("アンカー 1（2.1秒・50f）");
    unmount();
  });

  it("shows locked speech audio metadata and player inside 詳しく", () => {
    const spoke = job(
      "video",
      "「おはよう！」と微笑む",
      [take(1, "done", { model: MODEL })],
      {
        id: "sp1",
        speech: {
          file: "speech.wav",
          name: "あかり_01.wav",
          text: "おはよう！",
          character: "あかり",
          voice_id: 1,
          generation_id: 42,
          duration_secs: 2.8,
          start_secs: 0.5,
        },
      },
    );
    const { container, unmount } = renderDetail(spoke);
    const details = container.querySelector("details");
    expect(details).not.toBeNull();
    expect(details!.textContent).toContain("セリフ音声：");
    expect(details!.textContent).toContain("あかり");
    expect(details!.textContent).toContain("「おはよう！」");
    expect(details!.textContent).toContain("2.8 秒");
    expect(details!.textContent).toContain("開始 0.5 秒");
    const audio =
      details!.querySelector<HTMLAudioElement>("audio.speech-audio");
    expect(audio?.getAttribute("src")).toBe("/api/jobs/sp1/speech");
    unmount();
  });
});
