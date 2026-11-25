import { describe, expect, it } from "vitest";

import type { Job } from "./api";
import {
  addRefs,
  clock,
  draftFrom,
  emptyDraft,
  failureText,
  frameAt,
  frameCount,
  frameName,
  frameTime,
  leftText,
  madeWith,
  modelFor,
  orderForm,
  overwrites,
  promptForm,
  outdated,
  unready,
  writtenFrom,
  pickThumb,
  refusalText,
  scrollToShow,
  status,
  unfinished,
  usual,
  when,
  type Draft,
  type Pick,
} from "./view";

function job(patch: Partial<Job> = {}): Job {
  return {
    id: "20261124-153012-2abc",
    created_unix: 1000,
    instruction: "猫が振り向く",
    raw: false,
    seconds: 5,
    shape: "wide",
    seed: 42,
    pictures: { first: null, last: null, refs: [] },
    phase: "done",
    phase_since_unix: 1000,
    waiting_for: [],
    failure: null,
    prompt: "A cat turns.",
    wording: "written",
    gist: "猫が振り向きます。",
    video: "video/desk/20261124-153012-2abc_00001_.mp4",
    took: { writing: 8, waiting: 6, swapping: null, generating: 160 },
    label: "default",
    pause: true,
    model: MODEL_A,
    ...patch,
  };
}

const MODEL_A = {
  name: "本体 A",
  unet: "model-a.safetensors",
  steps: 8,
  sampler: "euler",
  scheduler: "simple",
};
const MODEL_B = {
  name: "本体 B",
  unet: "model-b.safetensors",
  steps: 20,
  sampler: "lcm",
  scheduler: "beta",
};

const INFO = {
  seconds: [3, 5, 8],
  default_seconds: 5,
  max_refs: 4,
  fps: 24,
  depot: true,
  ffmpeg: true,
  pause_seconds: 1,
  models: [MODEL_A, MODEL_B],
  default_model: "本体 B",
};

describe("clock", () => {
  it("shows seconds as minutes and seconds", () => {
    expect(clock(0)).toBe("0:00");
    expect(clock(9.6)).toBe("0:09");
    expect(clock(83)).toBe("1:23");
    expect(clock(600)).toBe("10:00");
    expect(clock(-3)).toBe("0:00");
  });
});

describe("usual", () => {
  it("is the median time of the finished videos of the same length", () => {
    const jobs = [
      job({
        took: { writing: 1, waiting: 1, swapping: null, generating: 150 },
      }),
      job({
        took: { writing: 1, waiting: 1, swapping: null, generating: 170 },
      }),
      job({
        took: { writing: 1, waiting: 1, swapping: null, generating: 400 },
      }),
      job({
        seconds: 8,
        took: { writing: 1, waiting: 1, swapping: null, generating: 300 },
      }),
      job({
        phase: "failed",
        took: { writing: 1, waiting: 1, swapping: null, generating: 5 },
      }),
    ];
    expect(usual(jobs, job())).toBe(170);
    expect(usual(jobs, job({ seconds: 8 }))).toBe(300);
    expect(usual(jobs.slice(0, 2), job())).toBe(160);
  });

  it("counts only the videos made with the same model, sampled the same way", () => {
    const took = (generating: number) => ({
      writing: 1,
      waiting: 1,
      swapping: null,
      generating,
    });
    const jobs = [
      job({ took: took(40) }),
      job({ model: MODEL_B, took: took(100) }),
      job({ model: { ...MODEL_A, steps: 20 }, took: took(90) }),
      // from before there was a choice
      job({ model: null, took: took(60) }),
    ];
    expect(usual(jobs, job())).toBe(40);
    expect(usual(jobs, job({ model: MODEL_B }))).toBe(100);
    // the name is not what takes the time
    expect(usual(jobs, job({ model: { ...MODEL_B, name: "別の名前" } }))).toBe(
      100,
    );
    expect(usual(jobs, job({ model: null }))).toBe(60);
    expect(
      usual(jobs, job({ model: { ...MODEL_A, unet: "model-c.safetensors" } })),
    ).toBeNull();
  });

  it("is unknown before a video of that length was made", () => {
    expect(usual([], job())).toBeNull();
    expect(usual([job()], job({ seconds: 3 }))).toBeNull();
    expect(usual([job({ phase: "generating" })], job())).toBeNull();
  });
});

describe("status", () => {
  it("says what a job is waiting for", () => {
    expect(status(job({ phase: "queued" }), 1010, null)).toEqual({
      text: "順番待ち",
      tone: "muted",
    });
    expect(status(job({ phase: "writing" }), 1010, null)).toEqual({
      text: "prompt を書いています",
      tone: "busy",
    });
    expect(status(job({ phase: "waiting" }), 1010, null).text).toBe(
      "GPU を切り替えています",
    );
    expect(
      status(
        job({ phase: "waiting", waiting_for: ["three-live", "画像"] }),
        1010,
        null,
      ).text,
    ).toBe("three-live・画像 の仕事が終わるのを待っています");
  });

  it("counts the time a video has been in the making, next to the usual time", () => {
    const generating = job({ phase: "generating", phase_since_unix: 1000 });
    expect(status(generating, 1083, null)).toEqual({
      text: "生成中 1:23",
      tone: "busy",
    });
    expect(status(generating, 1083, 160).text).toBe(
      "生成中 1:23（いつもは約 2:40）",
    );
    expect(status(generating, 990, null).text).toBe("生成中 0:00");
  });

  it("says that the model is being swapped, and that its loading is part of the time", () => {
    const swapping = job({
      phase: "waiting",
      took: { writing: 8, waiting: 1, swapping: 0, generating: null },
    });
    expect(status(swapping, 1010, null)).toEqual({
      text: "モデルを入れ替えています",
      tone: "busy",
    });
    const loading = job({
      phase: "generating",
      phase_since_unix: 1000,
      took: { writing: 8, waiting: 1, swapping: 2.5, generating: null },
    });
    // the usual time is that of a video whose model was there already
    expect(status(loading, 1083, 160).text).toBe(
      "生成中 1:23（モデルの読み込みを含む）",
    );
    expect(status(loading, 1083, null).text).toBe(
      "生成中 1:23（モデルの読み込みを含む）",
    );
    const made = { ...loading, phase: "done" as const };
    expect(status(made, 1083, 160).text).toBe("");
  });

  it("names the end a job came to", () => {
    expect(status(job(), 2000, null)).toEqual({ text: "", tone: "done" });
    expect(status(job({ phase: "cancelled" }), 2000, null)).toEqual({
      text: "止めました",
      tone: "muted",
    });
    expect(
      status(
        job({ phase: "failed", failure: { at: "comfyui", message: "CUDA" } }),
        2000,
        null,
      ),
    ).toEqual({ text: "ComfyUI で動画を作れませんでした", tone: "danger" });
  });

  it("has words for every place a job can fail", () => {
    expect(failureText("llm")).toBe("prompt を書けませんでした");
    expect(failureText("gpu")).toBe("GPU を切り替えられませんでした");
    expect(failureText("interrupted")).toBe(
      "サーバーが止まったため中断しました",
    );
  });
});

describe("unfinished", () => {
  it("is true while any job is under way", () => {
    expect(unfinished([job(), job({ phase: "failed" })])).toBe(false);
    expect(unfinished([job(), job({ phase: "queued" })])).toBe(true);
    expect(unfinished([])).toBe(false);
  });
});

describe("refusalText", () => {
  it("tells the user what to change", () => {
    expect(refusalText("instruction_empty", null, "x")).toBe(
      "どんな動画にするかを書いてください",
    );
    expect(refusalText("picture_unusable", "first", "x")).toBe(
      "最初の絵を読めません（PNG・JPEG・WebP の絵を選んでください）",
    );
    expect(refusalText("picture_unusable", "ref2", "x")).toBe(
      "設定画 2 を読めません（PNG・JPEG・WebP の絵を選んでください）",
    );
    expect(refusalText("too_many_refs", null, "x")).toBe("設定画が多すぎます");
    expect(refusalText("no_such_label", null, "x")).toBe(
      "このラベルはもうありません。ほかのタブを開いてください",
    );
    expect(refusalText("no_such_model", null, "x")).toBe(
      "そのモデルは選べなくなりました。ページを読み込み直してください",
    );
    expect(refusalText("storage", null, "disk full")).toBe("disk full");
  });
});

describe("when", () => {
  const now = new Date(2026, 10, 24, 15, 30);
  const unix = (date: Date) => date.getTime() / 1000;

  it("shows the time for today and adds the date for other days", () => {
    expect(when(unix(new Date(2026, 10, 24, 9, 5)), now)).toBe("9:05");
    expect(when(unix(new Date(2026, 10, 23, 23, 59)), now)).toBe("11/23 23:59");
  });
});

describe("drafts", () => {
  it("start from the defaults the server offers", () => {
    expect(emptyDraft(INFO)).toEqual({
      instruction: "",
      edit: false,
      prompt: "",
      filled: "",
      wrote: null,
      seconds: 5,
      shape: "wide",
      seed: "",
      model: "本体 B",
      first: null,
      last: null,
      refs: [],
    });
  });

  it("take over the model of a job, as far as it is still on offer", () => {
    expect(draftFrom(job(), "instruction", INFO, "本体 B").model).toBe(
      "本体 A",
    );
    expect(modelFor(job({ model: MODEL_B }), INFO, "本体 A")).toBe("本体 B");
    // renamed since the job was made: a model is its file
    const renamed = { ...MODEL_A, name: "旧い名前" };
    expect(modelFor(job({ model: renamed }), INFO, "本体 B")).toBe("本体 A");
  });

  it("fall back on the model the form shows for a job whose model is not on offer", () => {
    const gone = { ...MODEL_A, name: "本体 C", unet: "model-c.safetensors" };
    expect(modelFor(job({ model: gone }), INFO, "本体 B")).toBe("本体 B");
    expect(modelFor(job({ model: gone }), INFO, "本体 A")).toBe("本体 A");
    // a job from before there was a choice
    expect(modelFor(job({ model: null }), INFO, "本体 A")).toBe("本体 A");
    // a name alone, given to another file since, is another model
    const moved = { ...MODEL_B, unet: "model-c.safetensors" };
    expect(modelFor(job({ model: moved }), INFO, "本体 A")).toBe("本体 A");
  });

  it("tell two models of one file apart by their name, then by how they sample", () => {
    const careful = { ...MODEL_A, name: "丁寧", steps: 20 };
    const twice = { ...INFO, models: [MODEL_A, careful] };
    expect(modelFor(job({ model: careful }), twice, "本体 A")).toBe("丁寧");
    const renamed = { ...careful, name: "旧い名前" };
    expect(modelFor(job({ model: renamed }), twice, "本体 A")).toBe("丁寧");
    const other = { ...careful, name: "旧い名前", steps: 12 };
    expect(modelFor(job({ model: other }), twice, "丁寧")).toBe("本体 A");
  });

  it("take over the words, the pictures and the settings of a job, with a fresh seed", () => {
    const made = job({
      seconds: 8,
      shape: "tall",
      pictures: {
        first: { file: "first.png", width: 1, height: 1 },
        last: null,
        refs: [{ file: "ref1.jpg", width: 1, height: 1 }],
      },
    });
    expect(draftFrom(made, "instruction", INFO, "本体 B")).toEqual({
      instruction: "猫が振り向く",
      edit: false,
      prompt: "",
      filled: "",
      wrote: null,
      seconds: 8,
      shape: "tall",
      seed: "",
      model: "本体 A",
      first: { kind: "job", id: made.id, file: "first.png" },
      last: null,
      refs: [{ kind: "job", id: made.id, file: "ref1.jpg" }],
    });
  });

  it("can take over the written prompt beside the words, to be changed", () => {
    const draft = draftFrom(job(), "prompt", INFO, "本体 B");
    expect(draft.instruction).toBe("猫が振り向く");
    expect(draft.prompt).toBe("A cat turns.");
    expect(draft.filled, "nothing the user wrote").toBe("A cat turns.");
    expect(draft.edit).toBe(true);
    // a job that never got as far as a prompt has only its words
    const unwritten = draftFrom(
      job({ prompt: null }),
      "prompt",
      INFO,
      "本体 B",
    );
    expect(unwritten.instruction).toBe("猫が振り向く");
    expect(unwritten.prompt).toBe("");
    expect(unwritten.edit).toBe(false);
  });

  it("take over the prompt a job came with, whichever way the job is put back", () => {
    const given = job({ wording: "given", prompt: "A cat turns its head." });
    for (const words of ["instruction", "prompt"] as const) {
      const draft = draftFrom(given, words, INFO, "本体 B");
      expect(draft.instruction).toBe("猫が振り向く");
      expect(draft.prompt).toBe("A cat turns its head.");
      expect(draft.edit).toBe(true);
    }
  });

  it("put the words of a job that were its prompt where the prompt is written", () => {
    const raw = job({ raw: true, instruction: "A cat turns.", prompt: null });
    for (const words of ["instruction", "prompt"] as const) {
      const draft = draftFrom(raw, words, INFO, "本体 B");
      expect(draft.instruction).toBe("");
      expect(draft.prompt).toBe("A cat turns.");
      expect(draft.edit).toBe(true);
    }
  });
});

describe("what the LLM wrote for the form", () => {
  const wrote = (draft: Draft) => ({
    gist: "",
    leftOut: [],
    from: writtenFrom(draft),
  });

  it("is outdated once the order it was written from is another", () => {
    const file = new File(["x"], "a.png");
    const draft: Draft = {
      ...emptyDraft(INFO),
      instruction: "猫が振り向く",
      edit: true,
      first: { kind: "file", file, url: "blob:1" },
    };
    expect(outdated(draft), "nothing was written").toBe(false);
    draft.prompt = "A cat turns.";
    draft.wrote = wrote(draft);
    expect(outdated(draft)).toBe(false);
    // what the LLM is not told changes nothing
    expect(
      outdated({ ...draft, prompt: "A cat turns twice.", model: "本体 A" }),
    ).toBe(false);
    expect(outdated({ ...draft, instruction: " 猫が振り向く\n" })).toBe(false);
    for (const change of [
      { instruction: "猫が二度振り向く" },
      { seconds: 8 },
      { shape: "tall" as const },
      { seed: "7" },
      { first: null },
      { first: { kind: "file" as const, file, url: "blob:2" } },
      { last: { kind: "job" as const, id: "j1", file: "last.png" } },
      { refs: [{ kind: "depot" as const, source: "a", path: "b.png" }] },
    ]) {
      expect(outdated({ ...draft, ...change }), JSON.stringify(change)).toBe(
        true,
      );
    }
  });

  it("is replaced without a question unless words the user wrote would go", () => {
    const draft: Draft = { ...emptyDraft(INFO), edit: true };
    expect(overwrites(draft), "an empty prompt").toBe(false);
    expect(overwrites({ ...draft, prompt: "  \n" })).toBe(false);
    expect(overwrites({ ...draft, prompt: "A cat turns." })).toBe(true);
    // as the page put it there: written by the LLM, or taken from a job
    const filled = { ...draft, prompt: "A cat turns.", filled: "A cat turns." };
    expect(overwrites(filled)).toBe(false);
    expect(overwrites({ ...filled, prompt: "A cat turns twice." })).toBe(true);
    expect(
      overwrites(draftFrom(job(), "prompt", INFO, "本体 B")),
      "the prompt of a job is still on the job",
    ).toBe(false);
  });
});

describe("unready", () => {
  it("names what an order with a prompt of its own still lacks", () => {
    const draft: Draft = { ...emptyDraft(INFO), instruction: "猫が振り向く" };
    expect(unready(draft)).toBeNull();
    expect(
      unready({ ...draft, edit: true, prompt: "A cat turns." }),
    ).toBeNull();
    expect(unready({ ...draft, edit: true, prompt: " \n" })).toBe(
      "prompt が空です。書くか、「prompt を書かせる」で書かせてください",
    );
    // without a prompt of its own the server says what is missing
    expect(unready({ ...draft, instruction: "" })).toBeNull();
  });
});

describe("madeWith", () => {
  it("names the seed and the model of a job, and how the model was sampled", () => {
    expect(madeWith(job({ seed: 42, model: MODEL_B }))).toBe(
      "seed 42・本体 B（20 step・lcm・beta）",
    );
  });

  it("leaves out what is not known", () => {
    // a job from before there was a choice
    expect(madeWith(job({ model: null }))).toBe("seed 42");
    // a job that has no prompt yet was not given its seed either
    expect(madeWith(job({ prompt: null }))).toBe(
      "本体 A（8 step・euler・simple）",
    );
    expect(madeWith(job({ prompt: null, model: null }))).toBe("");
  });
});

describe("pickThumb", () => {
  it("points at the small copy of each kind of picture", () => {
    expect(pickThumb({ kind: "job", id: "j1", file: "first.png" })).toBe(
      "/api/jobs/j1/pictures/first.thumb.jpg",
    );
    expect(
      pickThumb({
        kind: "depot",
        source: "comfyui",
        path: "sub dir/絵 #1.png",
      }),
    ).toBe("/api/depot/thumb/comfyui/sub%20dir/%E7%B5%B5%20%231.png");
    const file = new File(["x"], "a.png");
    expect(pickThumb({ kind: "file", file, url: "blob:1" })).toBe("blob:1");
  });
});

describe("orderForm", () => {
  const file = new File(["x"], "a.png", { type: "image/png" });
  const draft: Draft = {
    instruction: "猫が振り向く",
    edit: false,
    prompt: "A cat turns its head.",
    filled: "",
    wrote: null,
    seconds: 8,
    shape: "square",
    seed: " 7 ",
    model: "本体 A",
    first: { kind: "file", file, url: "blob:1" },
    last: { kind: "job", id: "j1", file: "last.png" },
    refs: [
      { kind: "depot", source: "comfyui", path: "a/b.png" },
      { kind: "job", id: "j1", file: "ref1.png" },
    ],
  };

  it("carries the words, the settings and each picture in its slot", () => {
    const form = orderForm(draft, "20261125-101500-2abc");
    expect(form.get("label")).toBe("20261125-101500-2abc");
    expect(form.get("instruction")).toBe("猫が振り向く");
    expect(form.get("seconds")).toBe("8");
    expect(form.get("shape")).toBe("square");
    expect(form.get("seed")).toBe("7");
    expect(form.get("model")).toBe("本体 A");
    expect((form.get("first") as File).name).toBe("a.png");
    expect(form.get("last")).toBe("job:j1/last.png");
    expect(form.getAll("ref")).toEqual([
      "depot:comfyui/a/b.png",
      "job:j1/ref1.png",
    ]);
  });

  it("carries the prompt only when the order is made with a prompt of its own", () => {
    expect(orderForm(draft, "default").has("prompt")).toBe(false);
    const form = orderForm({ ...draft, edit: true }, "default");
    expect(form.get("prompt")).toBe("A cat turns its head.");
    expect(form.get("instruction")).toBe("猫が振り向く");
    // the words may be missing: the server takes the prompt for them
    const alone = orderForm(
      { ...draft, edit: true, instruction: "" },
      "default",
    );
    expect(alone.get("instruction")).toBe("");
    expect(alone.get("prompt")).toBe("A cat turns its head.");
  });

  it("leaves out what was not given", () => {
    const form = orderForm(emptyDraft(INFO), "default");
    expect(form.has("raw")).toBe(false);
    expect(form.has("prompt")).toBe(false);
    expect(form.has("seed")).toBe(false);
    expect(form.has("first")).toBe(false);
    expect(form.getAll("ref")).toEqual([]);
  });

  it("asks for a prompt with what the LLM is told, and no more", () => {
    const form = promptForm({ ...draft, edit: true });
    expect([...form.keys()].sort()).toEqual([
      "first",
      "instruction",
      "last",
      "ref",
      "ref",
      "seconds",
      "seed",
      "shape",
    ]);
    expect(form.get("instruction")).toBe("猫が振り向く");
    expect(form.get("seconds")).toBe("8");
    expect(form.get("seed")).toBe("7");
    expect(form.getAll("ref")).toHaveLength(2);
  });
});

describe("addRefs", () => {
  const depot = (path: string): Pick => ({ kind: "depot", source: "a", path });

  it("puts new pictures after the ones already there", () => {
    expect(addRefs([depot("1")], [depot("2"), depot("3")], 9)).toEqual({
      refs: [depot("1"), depot("2"), depot("3")],
      left: [],
    });
  });

  it("stops at the most one video takes and hands back the rest", () => {
    expect(
      addRefs([depot("1")], [depot("2"), depot("3"), depot("4")], 2),
    ).toEqual({
      refs: [depot("1"), depot("2")],
      left: [depot("3"), depot("4")],
    });
    expect(addRefs([depot("1"), depot("2")], [depot("3")], 2)).toEqual({
      refs: [depot("1"), depot("2")],
      left: [depot("3")],
    });
  });
});

describe("leftText", () => {
  it("says how many pictures fit and how many were left out", () => {
    expect(leftText(2, 9)).toBe(
      "設定画は 9 枚までです（2 枚は入れませんでした）",
    );
  });
});

describe("frames", () => {
  it("are counted from the length of the video", () => {
    expect(frameCount(124 / 24, 24)).toBe(124);
    expect(frameCount(5.166667, 24)).toBe(124);
    expect(frameCount(0, 24)).toBe(1);
    expect(frameCount(Number.NaN, 24)).toBe(1);
  });

  it("are numbered from 1 by the time the video is at", () => {
    expect(frameAt(0, 24, 124)).toBe(1);
    expect(frameAt(1 / 24, 24, 124)).toBe(2);
    expect(frameAt(4 / 24, 24, 124)).toBe(5);
    expect(frameAt(0.99 / 24, 24, 124)).toBe(1);
    expect(frameAt(124 / 24, 24, 124)).toBe(124);
    expect(frameAt(-1, 24, 124)).toBe(1);
  });

  it("are reached at their middle, so that a step never lands between two", () => {
    expect(frameTime(1, 24)).toBeCloseTo(0.5 / 24);
    for (let frame = 1; frame <= 124; frame += 1) {
      expect(frameAt(frameTime(frame, 24), 24, 124)).toBe(frame);
    }
  });

  it("give their picture the name of the job and their number", () => {
    expect(frameName("20261124-153012-2abc", 7)).toBe(
      "20261124-153012-2abc-007.png",
    );
    expect(frameName("20261124-153012-2abc", 124)).toBe(
      "20261124-153012-2abc-124.png",
    );
  });
});

describe("scrollToShow", () => {
  // what is in sight lies between the header (64, with a little room) and the window's end (500)
  it("leaves the page where it is when the box is all in sight", () => {
    expect(scrollToShow({ top: 64, bottom: 190 }, 64, 500)).toBe(0);
    expect(scrollToShow({ top: 300, bottom: 500 }, 64, 500)).toBe(0);
  });

  it("brings the top of a box that is partly or wholly hidden to the top of what is in sight", () => {
    // under the header
    expect(scrollToShow({ top: -6, bottom: 120 }, 64, 500)).toBe(-70);
    // far up the page
    expect(scrollToShow({ top: -2000, bottom: -1874 }, 64, 500)).toBe(-2064);
    // cut off by the end of the window
    expect(scrollToShow({ top: 450, bottom: 576 }, 64, 500)).toBe(386);
    // taller than what is in sight: its beginning is what is shown
    expect(scrollToShow({ top: 64, bottom: 900 }, 64, 500)).toBe(0);
    expect(scrollToShow({ top: 20, bottom: 900 }, 64, 500)).toBe(-44);
    // also when it lies further down, or wholly below the window
    expect(scrollToShow({ top: 300, bottom: 1100 }, 64, 500)).toBe(236);
    expect(scrollToShow({ top: 1682, bottom: 2400 }, 64, 500)).toBe(1618);
  });
});
