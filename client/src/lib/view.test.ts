import { describe, expect, it } from "vitest";

import type { Job } from "./api";
import {
  addRefs,
  withCharacter,
  clock,
  destinations,
  draftFrom,
  emptyDraft,
  failureText,
  formKind,
  formSlot,
  goneAt,
  imageModelFor,
  imageUrls,
  images,
  stillName,
  wanted,
  refsRoom,
  frameAt,
  frameCount,
  frameName,
  frameTime,
  followFrom,
  lastFrameTime,
  leftText,
  madeWith,
  modelFor,
  orderForm,
  unready,
  pickThumb,
  pictureName,
  placeName,
  quoted,
  refusalText,
  sameness,
  scrollToShow,
  slotId,
  status,
  unfinished,
  untouched,
  usual,
  when,
  type Draft,
  type Pick,
} from "./view";

/** A job of one take, unless `patch` gives it its takes: the take has the fields of the job that are the take's. */
function job(patch: Partial<Job> = {}): Job {
  const made = flat(patch);
  const { take: n, seed, phase, phase_since_unix, waiting_for } = made;
  const { failure, video, took, model, image_model } = made;
  return {
    ...made,
    takes: patch.takes ?? [
      {
        n,
        seed,
        phase,
        phase_since_unix,
        waiting_for,
        failure,
        video,
        took,
        model,
        image_model,
      },
    ],
  };
}

function flat(patch: Partial<Job>): Job {
  return {
    id: "20261124-153012-2abc",
    created_unix: 1000,
    instruction: "猫が振り向く",
    raw: false,
    seconds: 5,
    shape: "wide",
    seed: 42,
    pictures: { first: null, last: null, base: null, refs: [] },
    phase: "done",
    phase_since_unix: 1000,
    waiting_for: [],
    failure: null,
    prompt: "A cat turns.",
    wording: "written",
    video: "video/desk/20261124-153012-2abc_00001_.mp4",
    took: { writing: 8, waiting: 6, swapping: null, generating: 160 },
    label: "default",
    model: MODEL_A,
    kind: "video",
    image_model: null,
    takes: [],
    chosen: null,
    using: 1,
    take: 1,
    last_take: 1,
    ...patch,
  };
}

/** A finished still, made by changing a picture. */
function still(patch: Partial<Job> = {}): Job {
  return job({
    kind: "still",
    seconds: 0,
    model: null,
    image_model: IMAGE_B,
    instruction: "猫の毛を白くする",
    prompt: "Change the fur of the cat to white.",
    pictures: {
      first: null,
      last: null,
      base: { file: "base.png", width: 864, height: 480 },
      refs: [{ file: "ref1.jpg", width: 80, height: 40 }],
    },
    video: "video/desk/20261124-153012-2abc_00001_.png",
    took: { writing: 8, waiting: 1, swapping: null, generating: 22 },
    ...patch,
  });
}

const IMAGE_A = {
  name: "画像 A",
  family: "minimax-h3-image" as const,
  unet: "image-a.safetensors",
  text_encoder: "te.safetensors",
  vae: "image-a-vae.safetensors",
  sampler: "euler",
  steps: 6,
  scheduler: "simple",
  sigmas: null,
  megapixels: 2,
};
const IMAGE_B = {
  name: "画像 B",
  family: "p-h3-image" as const,
  unet: "image-b.safetensors",
  text_encoder: "image-b-te.safetensors",
  vae: "image-b-vae.safetensors",
  sampler: "euler",
  steps: null,
  scheduler: null,
  sigmas: [1, 0.9, 0.5, 0],
  megapixels: 4,
};
const IMAGE_Q = {
  name: "画像 Q",
  family: "qwen-image-2.1" as const,
  unet: "image-q.safetensors",
  text_encoder: "image-q-te.safetensors",
  vae: "image-q-vae.safetensors",
  sampler: "euler",
  steps: null,
  scheduler: null,
  sigmas: [1, 0.9, 0.5, 0],
  megapixels: 2,
  pixel_head: "head.safetensors",
};
const IMAGE_Q_FULL = {
  ...IMAGE_Q,
  name: "画像 Q 35",
  unet: "image-q-full.safetensors",
  steps: 35,
  scheduler: "simple",
  sigmas: null,
  megapixels: 1,
  cfg: 5,
  pixel_head: undefined,
  loras: [
    { file: "fast.safetensors", strength: 0.8 },
    { file: "look.safetensors", strength: 1 },
  ],
};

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
  ffmpeg: true,
  models: [MODEL_A, MODEL_B],
  default_model: "本体 B",
  image_models: [IMAGE_A, IMAGE_B],
  default_image_model: "画像 B",
  max_still_pictures: 8,
  max_steps: 8,
  max_takes: 8,
  video_megapixels: 0.4,
  upscale: false,
  version: "0.1.20",
};
/** A desk whose settings name no image model. */
const VIDEOS_ONLY = {
  ...INFO,
  image_models: [],
  default_image_model: null,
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

  it("counts only the stills made in as many steps", () => {
    const took = (generating: number) => ({
      writing: 1,
      waiting: 1,
      swapping: null,
      generating,
    });
    const step = {
      instruction: "帽子をかぶせる",
      refs: [],
      prompt: null,
    };
    const still = (generating: number, steps: number) =>
      job({
        kind: "still",
        seconds: 0,
        took: took(generating),
        ...(steps > 0 ? { steps: Array(steps).fill(step) } : {}),
      });
    const jobs = [still(30, 0), still(90, 2), still(100, 2), still(60, 1)];
    expect(usual(jobs, still(0, 0))).toBe(30);
    expect(usual(jobs, still(0, 2))).toBe(95);
    expect(usual(jobs, still(0, 1))).toBe(60);
    expect(usual(jobs, still(0, 3))).toBeNull();
  });

  it("is unknown before a video of that length was made", () => {
    expect(usual([], job())).toBeNull();
    expect(usual([job()], job({ seconds: 3 }))).toBeNull();
    expect(usual([job({ phase: "generating" })], job())).toBeNull();
  });

  it("counts every take that was made, whichever take a job shows", () => {
    const take = job().takes[0];
    const made = (n: number, generating: number) => ({
      ...take,
      n,
      took: { ...take.took, generating },
    });
    const jobs = [
      job({
        takes: [
          made(1, 100),
          made(2, 200),
          { ...made(3, 5), phase: "failed" },
          {
            ...made(4, 0),
            phase: "queued",
            took: { ...take.took, generating: null },
          },
        ],
        // the take it shows is the first that was made
        took: { ...take.took, generating: 100 },
      }),
      job({ took: { ...take.took, generating: 150 } }),
    ];
    expect(usual(jobs, job())).toBe(150);
  });

  it("counts the takes made with the model of the take it is asked for, whatever model their jobs have", () => {
    const take = job().takes[0];
    const made = (n: number, model: typeof MODEL_A, generating: number) => ({
      ...take,
      n,
      model,
      took: { ...take.took, generating },
    });
    // a job of 本体 A, and takes of 本体 B added to it
    const both = job({
      takes: [
        made(1, MODEL_A, 40),
        made(2, MODEL_B, 100),
        made(3, MODEL_B, 120),
      ],
    });
    const jobs = [
      both,
      job({ model: MODEL_B, takes: [made(1, MODEL_B, 140)] }),
    ];
    expect(usual(jobs, both, both.takes[0])).toBe(40);
    expect(usual(jobs, both, both.takes[1])).toBe(120);
    // the take the job shows, when no take is named
    expect(usual(jobs, both)).toBe(40);
    expect(usual(jobs, job({ model: MODEL_B }))).toBe(120);
  });

  it("separates SeedVR2 upscales, two-stage 1MP finishes, and draft quality tiers from normal generation", () => {
    const baseTake = job().takes[0];
    const took = (generating: number) => ({
      writing: 1,
      waiting: 1,
      swapping: null,
      generating,
    });
    const makeTake = (
      n: number,
      generating: number,
      extra: Partial<typeof baseTake> = {},
    ) => ({
      ...baseTake,
      n,
      took: took(generating),
      ...extra,
    });

    const normalFull = makeTake(1, 120);
    const draft2step = makeTake(2, 22, { sample_steps: 2, megapixels: 0.2 });
    const draft04 = makeTake(3, 45, { sample_steps: 2 });
    const draftMax = makeTake(11, 140, {
      sample_steps: 2,
      ref_image_size: "max",
    });
    const upscale2xA = makeTake(4, 480, { upscaled_from: 1 });
    const upscale2xB = makeTake(5, 470, {
      model: MODEL_B,
      upscaled_from: 1,
    });
    const upscale1mp = makeTake(6, 180, {
      megapixels: 0.2,
      upscaled_from: 2,
      upscale_megapixels: 1.0,
    });
    const finish1mp = makeTake(7, 250, {
      megapixels: 0.2,
      upscale_megapixels: 1.0,
    });
    const finish2x = makeTake(9, 600, {
      upscale: true,
    });
    const span2x = makeTake(10, 12, {
      upscaled_from: 1,
      upscale_preset: "SPAN 2x",
    });

    const history = [
      job({
        seconds: 8,
        takes: [
          normalFull,
          draft2step,
          draft04,
          draftMax,
          upscale2xA,
          upscale2xB,
          upscale1mp,
          finish1mp,
          finish2x,
          span2x,
        ],
      }),
    ];

    const active = job({
      seconds: 8,
      take: 8,
      takes: [
        normalFull,
        makeTake(8, 0, { phase: "generating", upscaled_from: 1 }),
      ],
    });

    // Normal full generation never mixes with drafts or SeedVR2 upscales
    expect(usual(history, active, normalFull)).toBe(120);
    // Draft 0.2MP 2step, 0.4MP 2step, and ref_image_size=max keep their own medians
    expect(usual(history, active, draft2step)).toBe(22);
    expect(usual(history, active, draft04)).toBe(45);
    expect(usual(history, active, draftMax)).toBe(140);
    // Pure 2x SeedVR2 upscales share history across video models (480 & 470 -> median 475),
    // and passing the Job itself resolves its shown take (`take: 8`, upscaled_from: 1)
    expect(usual(history, active, active.takes[1])).toBe(475);
    expect(usual(history, active)).toBe(475);
    // Direct 1MP upscale, two-stage refine->1MP, and two-stage refine->2x stay separate from each other and from 2x upscale
    expect(usual(history, active, upscale1mp)).toBe(180);
    expect(usual(history, active, finish1mp)).toBe(250);
    expect(usual(history, active, finish2x)).toBe(600);
    // Different upscale presets (e.g. fast SPAN 2x vs SeedVR2 2x) never pollute each other's ETA
    expect(usual(history, active, span2x)).toBe(12);
    // Before any matching upscale exists, returns null instead of falling back to the 2-minute normal video ETA
    const onlyNormal = [job({ seconds: 8, takes: [normalFull] })];
    expect(usual(onlyNormal, active)).toBeNull();
    expect(usual(onlyNormal, active, active.takes[1])).toBeNull();
    expect(usual(onlyNormal, active, finish2x)).toBeNull();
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
      "準備しています",
    );
    expect(
      status(
        job({ phase: "waiting", waiting_for: ["ComfyUI", "画像"] }),
        1010,
        null,
      ).text,
    ).toBe("ComfyUI・画像 の仕事が終わるのを待っています");
    expect(
      status(
        job({ phase: "waiting", waiting_for: ["ComfyUI restart"] }),
        1010,
        null,
      ),
    ).toEqual({ text: "ComfyUI を起こし直しています", tone: "busy" });
  });

  it("says that a take was sent to ComfyUI again", () => {
    const again = job({
      phase: "generating",
      phase_since_unix: 1000,
      sends: 2,
    });
    expect(status(again, 1083, null)).toEqual({
      text: "送り直して生成中 1:23",
      tone: "busy",
    });
    expect(status(again, 1083, 160).text).toBe(
      "送り直して生成中 1:23（およそ 2:40）",
    );
    const once = job({ phase: "generating", phase_since_unix: 1000, sends: 1 });
    expect(status(once, 1083, null).text).toBe("生成中 1:23");
  });

  it("counts the time a video has been in the making, next to the usual time", () => {
    const generating = job({ phase: "generating", phase_since_unix: 1000 });
    expect(status(generating, 1083, null)).toEqual({
      text: "生成中 1:23",
      tone: "busy",
    });
    expect(status(generating, 1083, 160).text).toBe(
      "生成中 1:23（およそ 2:40）",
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

  it("says where a take stands, in the words of its job's kind", () => {
    const failed = {
      ...still().takes[0],
      n: 2,
      phase: "failed" as const,
      failure: { at: "comfyui" as const, message: "x" },
    };
    expect(status({ ...failed, kind: "still" }, 0, null)).toEqual({
      text: "ComfyUI で静止画を作れませんでした",
      tone: "danger",
    });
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

  it("is true while a take is under way that the job does not show", () => {
    const done = job();
    const queued = { ...done.takes[0], n: 2, phase: "queued" as const };
    expect(unfinished([job({ takes: [done.takes[0], queued] })])).toBe(true);
  });
});

describe("refusalText", () => {
  it("tells the user what to change", () => {
    expect(refusalText("instruction_empty", null, "x")).toBe(
      "どんな動画にするかを書いてください",
    );
    expect(refusalText("picture_unusable", "first", "x")).toBe(
      "開始画を読めません（PNG・JPEG・WebP の絵を選んでください）",
    );
    expect(refusalText("picture_unusable", "last", "x")).toBe(
      "終了画を読めません（PNG・JPEG・WebP の絵を選んでください）",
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

  it("tells when a referenced picture is gone", () => {
    expect(refusalText("picture_gone", "ref1", "x")).toBe(
      "設定画 1 の絵が無くなっています。選び直すか、外してください",
    );
    expect(refusalText("picture_gone", "base", "x", "still")).toBe(
      "元画像の絵が無くなっています。選び直すか、外してください",
    );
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
  it("are untouched while they hold no words, seed or picture of the user's", () => {
    const empty = emptyDraft(INFO);
    expect(untouched(empty)).toBe(true);
    expect(
      untouched({
        ...empty,
        kind: "still",
        seconds: 8,
        shape: "tall",
      }),
      "what is chosen from a list is not written",
    ).toBe(true);
    expect(untouched({ ...empty, instruction: "  \n" })).toBe(true);
    const picture: Pick = {
      kind: "asset",
      id: "0000000000000001",
      name: "a.png",
    };
    for (const touched of [
      { instruction: "猫" },
      { setting: "海辺" },
      { seed: "42" },
      { first: picture },
      { last: picture },
      { refs: [picture] },
    ]) {
      expect(untouched({ ...empty, ...touched }), JSON.stringify(touched)).toBe(
        false,
      );
    }
  });

  it("start from the defaults the server offers", () => {
    expect(emptyDraft(INFO)).toEqual({
      mode: "gacha",
      kind: "video",
      setting: "",
      instruction: "",
      seconds: 5,
      shape: "wide",
      seed: "",
      model: "本体 B",
      models: ["本体 B"],
      imageModel: "画像 B",
      imageModels: ["画像 B"],
      quality: 2,
      count: 1,
      between: null,
      first: null,
      last: null,
      refs: [],
      steps: [],
    });
  });

  it("take over the model of a job, as far as it is still on offer", () => {
    expect(draftFrom(job(), INFO, "本体 B").model).toBe("本体 A");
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

  it("take over the words and the settings of a job, with a fresh seed: its pictures come as copies", () => {
    const made = job({
      seconds: 8,
      shape: "tall",
      pictures: {
        first: { file: "first.png", width: 1, height: 1 },
        last: null,
        base: null,
        refs: [{ file: "ref1.jpg", width: 1, height: 1 }],
      },
    });
    expect(draftFrom(made, INFO, "本体 B")).toEqual({
      mode: "gacha",
      kind: "video",
      setting: "",
      instruction: "猫が振り向く",
      seconds: 8,
      shape: "tall",
      seed: "",
      model: "本体 A",
      models: ["本体 A"],
      imageModel: "画像 B",
      imageModels: ["画像 B"],
      quality: "full",
      count: 1,
      between: null,
      // the form holds copies of its own (copiesOf): the job may be deleted meanwhile
      first: null,
      last: null,
      refs: [],
      steps: [],
    });
  });

  it("take over the words alone of a job that came with its prompt, or whose words were its prompt", () => {
    const given = job({ wording: "given", prompt: "A cat turns its head." });
    expect(
      draftFrom(given, INFO, "本体 B"),
      "as a job whose prompt the LLM wrote",
    ).toEqual(draftFrom(job(), INFO, "本体 B"));
    const raw = job({ raw: true, instruction: "A cat turns.", prompt: null });
    expect(draftFrom(raw, INFO, "本体 B")).toEqual({
      ...draftFrom(job(), INFO, "本体 B"),
      instruction: "A cat turns.",
    });
  });

  it("take over the setting and the timeline of a video apart; one from before the setting has its words as its timeline", () => {
    const set = job({ setting: "夕方の海辺。", instruction: "猫が振り向く" });
    expect(draftFrom(set, INFO, "本体 B")).toMatchObject({
      setting: "夕方の海辺。",
      instruction: "猫が振り向く",
    });
    const earlier = job({ instruction: "夕方の海辺で猫が振り向く" });
    delete earlier.setting;
    expect(draftFrom(earlier, INFO, "本体 B")).toMatchObject({
      setting: "",
      instruction: "夕方の海辺で猫が振り向く",
    });
  });

  it("preserves draft quality and ref_image_size when loading a job back for リテイク even if an upscaled take is active", () => {
    const base = job();
    const upscaledJob = job({
      take: 2,
      takes: [
        {
          ...base.takes[0],
          n: 1,
          sample_steps: 2,
          megapixels: 0.2,
          ref_image_size: "max",
        },
        { ...base.takes[0], n: 2, upscale_megapixels: 1.0 },
      ],
    });
    const restored = draftFrom(upscaledJob, INFO, "本体 A");
    expect(restored.quality).toBe(2);
    expect(restored.ref_image_size).toBe("max");
  });
});

describe("unready", () => {
  it("says how many reference pictures are too many for what is ordered", () => {
    const picture: Pick = {
      kind: "asset",
      id: "0000000000000001",
      name: "a.png",
    };
    const refs = (n: number) => Array.from({ length: n }, () => picture);
    const draft: Draft = { ...emptyDraft(INFO), instruction: "猫" };
    // the pictures stay in the form when what is ordered is changed: a video takes 4 here
    expect(unready({ ...draft, refs: refs(4) }, INFO)).toBeNull();
    expect(unready({ ...draft, refs: refs(6) }, INFO)).toBe(
      "設定画は 4 枚までです（2 枚を外してください）",
    );
    const still: Draft = { ...draft, kind: "still", refs: refs(8) };
    expect(unready(still, INFO)).toBeNull();
    expect(unready({ ...still, first: picture }, INFO)).toBe(
      "元画像が在る時、設定画は 7 枚までです（1 枚を外してください）",
    );
    // the picture a video ends with is no picture of a still
    expect(unready({ ...still, last: picture }, INFO)).toBeNull();
  });

  it("names the first slot whose picture is gone, as the server would, and is not sent", () => {
    const gone: Pick = { kind: "gone" };
    const there: Pick = {
      kind: "asset",
      id: "0000000000000001",
      name: "a.png",
    };
    const draft: Draft = { ...emptyDraft(INFO), instruction: "猫" };
    const said = (place: string) =>
      `${place}の絵が無くなっています。選び直すか、外してください`;
    expect(unready({ ...draft, first: gone }, INFO)).toBe(said("開始画"));
    expect(unready({ ...draft, last: gone }, INFO)).toBe(said("終了画"));
    expect(unready({ ...draft, refs: [there, gone] }, INFO)).toBe(
      said("設定画 2 "),
    );
    expect(
      unready({ ...draft, first: there, last: gone, refs: [gone] }, INFO),
      "the first of them",
    ).toBe(said("終了画"));
    const still: Draft = { ...draft, kind: "still" };
    expect(unready({ ...still, first: gone }, INFO)).toBe(said("元画像"));
    expect(
      unready({ ...still, last: gone }, INFO),
      "what a still does not send",
    ).toBeNull();
  });
});

describe("goneAt", () => {
  it("is the place of the form a slot the server names is in", () => {
    expect(goneAt("first")).toBe("first");
    expect(goneAt("base"), "the picture a still changes").toBe("first");
    expect(goneAt("last")).toBe("last");
    expect(goneAt("ref1")).toEqual({ ref: 0 });
    expect(goneAt("ref9")).toEqual({ ref: 8 });
    for (const other of [null, "", "ref", "ref0", "refs1", "other"]) {
      expect(goneAt(other), String(other)).toBeNull();
    }
  });
});

describe("a video that goes on from where a job's video ends", () => {
  it("is ordered as the job was, but for its words, its pictures and its seed", () => {
    const made = job({
      seconds: 8,
      shape: "tall",
      seed: 7,
      model: MODEL_B,
      pictures: {
        first: { file: "first.png", width: 1, height: 1 },
        last: { file: "last.png", width: 1, height: 1 },
        base: null,
        refs: [{ file: "ref1.jpg", width: 1, height: 1 }],
      },
    });
    expect(followFrom(made, INFO, "本体 A", "画像 A")).toEqual({
      mode: "gacha",
      kind: "video",
      setting: "",
      instruction: "",
      seconds: 8,
      shape: "tall",
      seed: "",
      model: "本体 B",
      models: ["本体 B"],
      imageModel: "画像 A",
      imageModels: ["画像 A"],
      quality: 2,
      count: 1,
      between: null,
      // the last frame goes where it begins, and the reference pictures come as copies
      // (wanted), as the pencil brings them
      first: null,
      last: null,
      refs: [],
      steps: [],
    });
  });

  it("is made with the model the form shows where the job's is not on offer", () => {
    const gone = { ...MODEL_A, name: "本体 C", unet: "model-c.safetensors" };
    expect(followFrom(job({ model: gone }), INFO, "本体 A").model).toBe(
      "本体 A",
    );
  });

  it("keeps the setting of the job, with no timeline yet", () => {
    const set = job({ setting: "夕方の海辺。", instruction: "猫が振り向く" });
    expect(followFrom(set, INFO, "本体 A")).toMatchObject({
      setting: "夕方の海辺。",
      instruction: "",
    });
  });
});

describe("copies of a job's pictures", () => {
  it("are fetched from the pictures of the job, named as they were handed in", () => {
    const made = job({
      id: "20261124-153012-2abc",
      pictures: {
        first: {
          file: "first.png",
          width: 1,
          height: 1,
          name: "始め.png",
          asset: "0000000000000001",
        },
        last: { file: "last.webp", width: 1, height: 1, name: "終わり.webp" },
        base: null,
        refs: [
          // a picture of an earlier version, which kept no name
          { file: "ref1.jpg", width: 1, height: 1 },
          {
            file: "ref2.png",
            width: 1,
            height: 1,
            name: "猫.png",
            asset: "0000000000000002",
          },
        ],
      },
    });
    const at = "/api/jobs/20261124-153012-2abc/pictures";
    expect(wanted(made)).toEqual({
      first: {
        url: `${at}/first.png`,
        name: "始め.png",
      },
      last: { url: `${at}/last.webp`, name: "終わり.webp" },
      refs: [
        { url: `${at}/ref1.jpg`, name: "ref1.jpg" },
        {
          url: `${at}/ref2.png`,
          name: "猫.png",
        },
      ],
    });
    expect(wanted(job())).toEqual({ first: null, last: null, refs: [] });
  });

  it("of a still begin from the picture it changed", () => {
    const at = "/api/jobs/20261124-153012-2abc/pictures";
    expect(wanted(still())).toEqual({
      first: { url: `${at}/base.png`, name: "base.png" },
      last: null,
      refs: [{ url: `${at}/ref1.jpg`, name: "ref1.jpg" }],
    });
  });

  it("of a still that is used next are named as the desk names them", () => {
    expect(stillName("20261124-153012-2abc", 1)).toBe(
      "20261124-153012-2abc.png",
    );
    expect(stillName("20261124-153012-2abc", 2)).toBe(
      "20261124-153012-2abc-2.png",
    );
    expect(stillName("20261124-153012-2abc", 12)).toBe(
      "20261124-153012-2abc-12.png",
    );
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

  it("leaves the seed to the takes of a job that has several", () => {
    expect(madeWith(job({ model: MODEL_B }), false)).toBe(
      "本体 B（20 step・lcm・beta）",
    );
  });

  it("names the volume of a model that turns the sound up or down, and of no other", () => {
    expect(madeWith(job({ model: { ...MODEL_B, volume_db: -6 } }))).toBe(
      "seed 42・本体 B（20 step・lcm・beta・音量 -6 dB）",
    );
    expect(madeWith(job({ model: { ...MODEL_B, volume_db: 3 } }), false)).toBe(
      "本体 B（20 step・lcm・beta・音量 +3 dB）",
    );
    expect(madeWith(job({ model: { ...MODEL_B, volume_db: 0 } }))).toBe(
      "seed 42・本体 B（20 step・lcm・beta）",
    );
  });
});

describe("sameness", () => {
  const file = new File(["x"], "a.png", { type: "image/png" });
  const draft: Draft = {
    ...emptyDraft(INFO),
    instruction: "猫が振り向く",
    first: { kind: "file", file, url: "blob:a" },
    refs: [{ kind: "asset", id: "0000000000000001", name: "office.png" }],
  };
  const same = sameness(draft, "default");

  it("is one for drafts that order the same, whatever their seed and their model", () => {
    expect(sameness({ ...draft }, "default")).toBe(same);
    expect(sameness({ ...draft, seed: "7" }, "default")).toBe(same);
    // the model is the take's: another one makes another take of the same job
    expect(draft.model).toBe("本体 B");
    expect(sameness({ ...draft, model: "本体 A" }, "default")).toBe(same);
  });

  it("is another once anything else the order carries is changed, or its label", () => {
    const changes: Partial<Draft>[] = [
      { instruction: "猫が振り向く。" },
      { setting: "夕方の海辺。" },
      { kind: "still" },
      { seconds: 3 },
      { shape: "tall" },
      // the same file, chosen once more
      { first: { kind: "file", file, url: "blob:b" } },
      { first: null },
      { first: { kind: "gone" } },
      { last: { kind: "file", file, url: "blob:c" } },
      { refs: [] },
      {
        refs: [{ kind: "asset", id: "0000000000000002", name: "other.png" }],
      },
    ];
    for (const change of changes) {
      expect(
        sameness({ ...draft, ...change }, "default"),
        JSON.stringify(change),
      ).not.toBe(same);
    }
    expect(sameness(draft, "other")).not.toBe(same);
  });

  it("leaves out what a still is not made with", () => {
    const still: Draft = { ...draft, kind: "still" };
    const one = sameness(still, "default");
    expect(sameness({ ...still, seconds: 3 }, "default")).toBe(one);
    expect(sameness({ ...still, model: "本体 A" }, "default")).toBe(one);
    expect(
      sameness(
        { ...still, last: { kind: "file", file, url: "blob:c" } },
        "default",
      ),
    ).toBe(one);
    // it has the shape of the picture it changes
    expect(sameness({ ...still, shape: "tall" }, "default")).toBe(one);
    // its image model is the take's
    expect(sameness({ ...still, imageModel: "画像 Q" }, "default")).toBe(one);
    expect(sameness({ ...still, instruction: "猫" }, "default")).not.toBe(one);
  });
});

describe("a still of steps", () => {
  const hat: Pick = { kind: "asset", id: "0000000000000001", name: "hat.png" };
  const sea: Pick = { kind: "asset", id: "0000000000000002", name: "sea.png" };
  const draft: Draft = {
    ...emptyDraft(INFO),
    kind: "still",
    imageModel: "画像 B",
    instruction: "猫の毛を白くする",
    refs: [hat],
    steps: [
      { instruction: "帽子をかぶせる", refs: [sea] },
      { instruction: "", refs: [] },
      { instruction: "背景を夜にする", refs: [] },
    ],
  };
  const fields = (form: FormData) =>
    [...form.entries()]
      .filter(([name]) => !["kind", "shape", "label", "model"].includes(name))
      .map(([name, value]) => [name, String(value)]);

  it("is ordered row by row, each with its reference pictures, without the rows that say nothing", () => {
    expect(fields(orderForm(draft, "default"))).toEqual([
      ["instruction", "猫の毛を白くする"],
      ["ref", "asset:0000000000000001"],
      ["step", "帽子をかぶせる"],
      ["ref", "asset:0000000000000002"],
      ["step", "背景を夜にする"],
    ]);
    // one row: as a still always was
    const one: Draft = { ...draft, steps: [{ instruction: " ", refs: [] }] };
    expect(fields(orderForm(one, "default"))).toEqual([
      ["instruction", "猫の毛を白くする"],
      ["ref", "asset:0000000000000001"],
    ]);
    // a first row that says nothing is left out as well, its pictures with it
    const later: Draft = { ...draft, instruction: " " };
    expect(fields(orderForm(later, "default"))).toEqual([
      ["instruction", "帽子をかぶせる"],
      ["ref", "asset:0000000000000002"],
      ["step", "背景を夜にする"],
    ]);
    // so is a row of pictures alone after one that says something: they go into no other
    const after: Draft = {
      ...draft,
      steps: [{ instruction: "", refs: [sea] }, draft.steps[2]],
    };
    expect(fields(orderForm(after, "default"))).toEqual([
      ["instruction", "猫の毛を白くする"],
      ["ref", "asset:0000000000000001"],
      ["step", "背景を夜にする"],
    ]);
    // no row says anything: words that say nothing, and no picture, which the desk refuses
    const none: Draft = {
      ...draft,
      instruction: "",
      steps: [{ instruction: " ", refs: [sea] }],
    };
    expect(fields(orderForm(none, "default"))).toEqual([["instruction", ""]]);
    // a video has no steps: the rows after the first wait for the next still
    const video = orderForm({ ...draft, kind: "video" }, "default");
    expect(video.getAll("step")).toEqual([]);
  });

  it("orders the same once every row is the same, in the same order", () => {
    const same = sameness(draft, "default");
    expect(sameness({ ...draft, steps: [...draft.steps] }, "default")).toBe(
      same,
    );
    const changes: Draft["steps"][] = [
      [draft.steps[2], draft.steps[1], draft.steps[0]],
      [{ instruction: "帽子をかぶせる", refs: [] }, draft.steps[2]],
      [draft.steps[0]],
      [{ instruction: "帽子をかぶる", refs: [sea] }, draft.steps[2]],
    ];
    for (const steps of changes) {
      expect(
        sameness({ ...draft, steps }, "default"),
        JSON.stringify(steps),
      ).not.toBe(same);
    }
    // the rows that say nothing are no part of it
    expect(
      sameness(
        { ...draft, steps: [draft.steps[0], draft.steps[2]] },
        "default",
      ),
    ).toBe(same);
  });

  it("comes back into the form with every row from the pencil", () => {
    const made = still({
      steps: [
        {
          instruction: "帽子をかぶせる",
          refs: [
            { file: "step2-ref1.png", width: 1, height: 1, name: "帽子.png" },
          ],
          prompt: "Put the hat on.",
        },
        { instruction: "背景を夜にする", refs: [], prompt: null },
      ],
    });
    const back = draftFrom(made, INFO, "本体 A");
    expect(back.instruction).toBe("猫の毛を白くする");
    expect(back.steps).toEqual([
      { instruction: "帽子をかぶせる", refs: [] },
      { instruction: "背景を夜にする", refs: [] },
    ]);
    const at = "/api/jobs/20261124-153012-2abc/pictures";
    expect(wanted(made).steps).toEqual([
      [{ url: `${at}/step2-ref1.png`, name: "帽子.png" }],
      [],
    ]);
    expect(draftFrom(still(), INFO, "本体 A").steps).toEqual([]);
    expect(followFrom(made, INFO, "本体 A").steps).toEqual([]);
  });

  it("is touched by what its rows hold", () => {
    const empty = emptyDraft(INFO);
    expect(empty.steps).toEqual([]);
    expect(
      untouched({ ...empty, steps: [{ instruction: "", refs: [] }] }),
    ).toBe(true);
    expect(
      untouched({ ...empty, steps: [{ instruction: "帽子", refs: [] }] }),
    ).toBe(false);
    expect(
      untouched({ ...empty, steps: [{ instruction: "", refs: [sea] }] }),
    ).toBe(false);
  });

  it("names the rows of a picture that is gone, and takes each row's own count of pictures", () => {
    const gone: Draft = {
      ...draft,
      steps: [{ instruction: "帽子", refs: [sea, { kind: "gone" }] }],
    };
    expect(unready(gone, INFO)).toBe(
      "2 行目の設定画 2 の絵が無くなっています。選び直すか、外してください",
    );
    expect(goneAt("step2-ref1")).toEqual({ row: 1, ref: 0 });
    expect(goneAt("step3-ref2")).toEqual({ row: 2, ref: 1 });
    expect(goneAt("step1-ref1")).toBeNull();
    // rows that say nothing are not sent: a picture of theirs that is gone, or one too many,
    // is no matter, and the rows are named as the form has them
    const wordless: Draft = {
      ...draft,
      instruction: "",
      refs: Array<Pick>(9).fill(hat),
      steps: [
        { instruction: "", refs: [{ kind: "gone" }] },
        { instruction: "帽子", refs: [sea, { kind: "gone" }] },
      ],
    };
    expect(unready(wordless, INFO)).toBe(
      "3 行目の設定画 2 の絵が無くなっています。選び直すか、外してください",
    );
    expect(
      unready({ ...wordless, steps: [wordless.steps[0]] }, INFO),
    ).toBeNull();
    // the desk numbers the rows it is sent; the form, every row
    expect(formSlot("ref2", [2, 3])).toBe("step3-ref2");
    expect(formSlot("step2-ref1", [0, 2])).toBe("step3-ref1");
    expect(formSlot("step2-ref1", [1, 2])).toBe("step3-ref1");
    expect(formSlot("ref1", [0, 2])).toBe("ref1");
    expect(formSlot("base", [1])).toBe("base");
    expect(refsRoom(draft, INFO, 1)).toBe(7);
    expect(refsRoom({ ...draft, first: hat }, INFO, 0)).toBe(7);
    expect(refsRoom(draft, INFO, 0)).toBe(8);
  });
});

describe("pickThumb", () => {
  it("points at the small copy of each kind of picture", () => {
    expect(
      pickThumb({
        kind: "asset",
        id: "0123456789abcdef",
        name: "絵 #1.png",
      }),
    ).toBe("/api/assets/0123456789abcdef/thumb");
    const file = new File(["x"], "a.png");
    expect(pickThumb({ kind: "file", file, url: "blob:1" })).toBe("blob:1");
  });
});

describe("orderForm", () => {
  const file = new File(["x"], "a.png", { type: "image/png" });
  const other = new File(["y"], "end.png", { type: "image/png" });
  const sheet = new File(["z"], "b.png", { type: "image/png" });
  const draft: Draft = {
    kind: "video",
    imageModel: "",
    setting: "",
    instruction: "猫が振り向く",
    seconds: 8,
    shape: "square",
    seed: " 7 ",
    model: "本体 A",
    first: { kind: "file", file, url: "blob:1" },
    last: {
      kind: "file",
      file: other,
      url: "blob:2",
    },
    refs: [
      { kind: "asset", id: "0123456789abcdef", name: "b.png" },
      {
        kind: "file",
        file: sheet,
        url: "blob:3",
      },
    ],
    steps: [],
  };
  const fields = (form: FormData) =>
    [...form.entries()].map(([name, value]) => [
      name,
      value instanceof File ? `file:${value.name}` : value,
    ]);

  it("carries the words, the settings and each picture in its slot", () => {
    const form = orderForm(draft, "20261125-101500-2abc");
    expect(form.get("label")).toBe("20261125-101500-2abc");
    expect(form.get("instruction")).toBe("猫が振り向く");
    expect(form.get("seconds")).toBe("8");
    expect(form.get("shape")).toBe("square");
    expect(form.get("seed")).toBe("7");
    expect(form.get("model")).toBe("本体 A");
    expect((form.get("first") as File).name).toBe("a.png");
    expect((form.get("last") as File).name).toBe("end.png");
    expect(form.getAll("ref")).toHaveLength(2);
    expect(form.has("setting"), "none written").toBe(false);
  });

  it("carries the setting of a video beside its timeline, or alone, and none of a still", () => {
    const set = { ...draft, setting: "夕方の海辺。" };
    expect(orderForm(set, "default").get("setting")).toBe("夕方の海辺。");
    const alone = orderForm({ ...set, instruction: "" }, "default");
    expect([alone.get("setting"), alone.get("instruction")]).toEqual([
      "夕方の海辺。",
      "",
    ]);
    const still = { ...set, kind: "still" as const, imageModel: "画像 B" };
    expect(orderForm(still, "default").has("setting")).toBe(false);
  });

  it("sends files and asset references in their slots", () => {
    const pictures = fields(orderForm(draft, "default")).filter(([name]) =>
      /^(first|last|base|ref)/.test(name as string),
    );
    expect(pictures).toEqual([
      ["first", "file:a.png"],
      ["last", "file:end.png"],
      ["ref", "asset:0123456789abcdef"],
      ["ref", "file:b.png"],
    ]);
    // a still sends the picture a video begins with as the one it changes
    const changed = orderForm(
      { ...draft, kind: "still", first: draft.last, imageModel: "画像 B" },
      "default",
    );
    expect(
      fields(changed).filter(([name]) => /^(base|last)/.test(name as string)),
    ).toEqual([["base", "file:end.png"]]);
  });

  it("leaves out what was not given", () => {
    const form = orderForm(emptyDraft(INFO), "default");
    expect(form.has("raw")).toBe(false);
    expect(form.has("prompt")).toBe(false);
    expect(form.has("seed")).toBe(false);
    expect(form.has("first")).toBe(false);
    expect(form.getAll("ref")).toEqual([]);
  });
});

describe("addRefs", () => {
  const asset = (n: string): Pick => ({
    kind: "asset",
    id: n.padStart(16, "0"),
    name: `${n}.png`,
  });

  it("puts new pictures after the ones already there", () => {
    expect(addRefs([asset("1")], [asset("2"), asset("3")], 9)).toEqual({
      refs: [asset("1"), asset("2"), asset("3")],
      left: [],
    });
  });

  it("stops at the most one video takes and hands back the rest", () => {
    expect(
      addRefs([asset("1")], [asset("2"), asset("3"), asset("4")], 2),
    ).toEqual({
      refs: [asset("1"), asset("2")],
      left: [asset("3"), asset("4")],
    });
    expect(addRefs([asset("1"), asset("2")], [asset("3")], 2)).toEqual({
      refs: [asset("1"), asset("2")],
      left: [asset("3")],
    });
  });
});

describe("withCharacter", () => {
  const asset = (n: string): Pick => ({
    kind: "asset",
    id: n.padStart(16, "0"),
    name: `${n}.png`,
  });
  const held = [asset("1"), asset("2")];
  const pictures = [asset("a"), asset("b"), asset("c")];

  it("puts a character's pictures after the ones there, in their order, as far as they fit", () => {
    expect(withCharacter(held, pictures, 9, false)).toEqual({
      refs: [...held, ...pictures],
      left: [],
      dropped: [],
    });
    expect(withCharacter(held, pictures, 4, false)).toEqual({
      refs: [...held, asset("a"), asset("b")],
      left: [asset("c")],
      dropped: [],
    });
  });

  it("puts a character's pictures in the place of the ones there, and hands those back", () => {
    expect(withCharacter(held, pictures, 9, true)).toEqual({
      refs: pictures,
      left: [],
      dropped: held,
    });
    expect(withCharacter(held, pictures, 2, true)).toEqual({
      refs: [asset("a"), asset("b")],
      left: [asset("c")],
      dropped: held,
    });
  });
});

describe("images", () => {
  const file = (name: string, type: string) => new File(["x"], name, { type });
  const one = file("one.png", "image/png");
  const two = file("two.webp", "image/webp");
  const words = file("note.txt", "text/plain");
  const sheet = file("sheet.pdf", "application/pdf");

  it("keeps the pictures alone, in their order", () => {
    expect(images({ files: [words, one, sheet, two] }, true)).toEqual([
      one,
      two,
    ]);
  });

  it("takes the first picture alone where one picture goes in", () => {
    expect(images({ files: [words, one, two] }, false)).toEqual([one]);
  });

  it("finds nothing where nothing handed is a picture, or nothing is handed", () => {
    expect(images({ files: [words, sheet] }, true)).toEqual([]);
    expect(images({ files: [] }, false)).toEqual([]);
    expect(images(null, true)).toEqual([]);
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

  it("end on the middle of the last one, once the length of the video is known", () => {
    expect(lastFrameTime(124 / 24, 24)).toBeCloseTo(123.5 / 24);
    expect(frameAt(lastFrameTime(5.166667, 24)!, 24, 124)).toBe(124);
    // a video of a second made in 22 frames
    expect(lastFrameTime(22 / 24, 24)).toBeCloseTo(21.5 / 24);
    // not known yet: nothing to go to
    for (const unknown of [0, Number.NaN, Number.POSITIVE_INFINITY, -1]) {
      expect(lastFrameTime(unknown, 24), String(unknown)).toBeNull();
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

describe("stills", () => {
  const picture = new File(["x"], "frame.png", { type: "image/png" });
  const base: Pick = { kind: "file", file: picture, url: "blob:frame" };
  const made: Pick = {
    kind: "file",
    file: new File(["y"], "20261124-153012-2abc-2.png", { type: "image/png" }),
    url: "blob:made",
  };
  const fields = (form: FormData) =>
    [...form.entries()].map(([name, value]) => [
      name,
      value instanceof File ? `file:${value.name}` : value,
    ]);

  it("are no part of a draft until they are asked for", () => {
    const draft = emptyDraft(INFO);
    expect(draft.kind).toBe("video");
    expect(draft.first).toBeNull();
    expect(draft.imageModel).toBe("画像 B");
    expect(emptyDraft(VIDEOS_ONLY).imageModel).toBe("");
  });

  it("are ordered with the picture to change and the image model, and without a length", () => {
    const last: Pick = {
      kind: "asset",
      id: "0000000000000003",
      name: "end.png",
    };
    const draft: Draft = {
      ...emptyDraft(INFO),
      kind: "still",
      instruction: "猫の毛を白くする",
      seed: " 7 ",
      shape: "tall",
      first: base,
      refs: [made],
      // the picture a video ends with stays out of a still
      last,
    };
    expect(fields(orderForm(draft, "default"))).toEqual([
      ["kind", "still"],
      ["instruction", "猫の毛を白くする"],
      ["seed", "7"],
      ["base", "file:frame.png"],
      ["ref", "file:20261124-153012-2abc-2.png"],
      ["label", "default"],
      ["model", "画像 B"],
    ]);
    // without a picture to change the shape is the user's to choose
    expect(fields(orderForm({ ...draft, first: null, refs: [] }, "x"))).toEqual(
      [
        ["kind", "still"],
        ["instruction", "猫の毛を白くする"],
        ["shape", "tall"],
        ["seed", "7"],
        ["label", "x"],
        ["model", "画像 B"],
      ],
    );
  });

  it("leave the order of a video as it was", () => {
    const draft: Draft = {
      ...emptyDraft(INFO),
      instruction: "猫が振り向く",
    };
    const form = orderForm(draft, "default");
    expect(form.has("kind"), "an order that names no kind is a video").toBe(
      false,
    );
    expect(form.has("base")).toBe(false);
    expect(form.get("model")).toBe("本体 B");
    expect(form.get("seconds")).toBe("5");
  });

  it("change the picture a video begins with: the form holds one picture for the two", () => {
    const last: Pick = {
      kind: "asset",
      id: "0000000000000003",
      name: "end.png",
    };
    const draft: Draft = {
      ...emptyDraft(INFO),
      instruction: "猫",
      first: base,
      last,
    };
    const video = fields(orderForm(draft, "default"));
    expect(video).toContainEqual(["first", "file:frame.png"]);
    expect(video).toContainEqual(["last", "asset:0000000000000003"]);
    expect(video.map(([name]) => name)).not.toContain("base");
    const still = fields(orderForm({ ...draft, kind: "still" }, "default"));
    expect(still).toContainEqual(["base", "file:frame.png"]);
    expect(still.map(([name]) => name)).not.toContain("first");
    expect(still.map(([name]) => name)).not.toContain("last");
  });

  it("come back into the form as a still, with the picture they changed where a video begins", () => {
    const draft = draftFrom(still(), INFO, "本体 A", "画像 A");
    expect(draft.kind).toBe("still");
    expect(draft.instruction).toBe("猫の毛を白くする");
    // its pictures come as copies (wanted): the picture it changed where a video begins
    expect([draft.first, draft.last, draft.refs]).toEqual([null, null, []]);
    expect(draft.imageModel).toBe("画像 B");
    expect(draft.model, "the video model the form shows").toBe("本体 A");
    expect(draft.seconds, "a length that is on offer").toBe(5);
    // a video keeps the image model the form shows
    const video = draftFrom(job(), INFO, "本体 B", "画像 A");
    expect(video.kind).toBe("video");
    expect(video.imageModel).toBe("画像 A");
    expect(video.first).toBeNull();
  });

  it("are made again with their image model as far as it is still on offer", () => {
    expect(imageModelFor(still(), INFO, "画像 A")).toBe("画像 B");
    const renamed = still({ image_model: { ...IMAGE_B, name: "旧い名前" } });
    expect(imageModelFor(renamed, INFO, "画像 A"), "found by its file").toBe(
      "画像 B",
    );
    const gone = still({
      image_model: { ...IMAGE_B, unet: "image-c.safetensors" },
    });
    expect(imageModelFor(gone, INFO, "画像 A")).toBe("画像 A");
    expect(imageModelFor(job(), INFO, "画像 A"), "a video").toBe("画像 A");
  });

  it("name the image model they were made with, and how it was sampled", () => {
    expect(madeWith(still())).toBe("seed 42・画像 B（3 step・euler・4MP）");
    expect(madeWith(still({ image_model: IMAGE_A }))).toBe(
      "seed 42・画像 A（6 step・euler・simple・2MP）",
    );
  });

  it("name what a model of the third family is led by, loaded with and decoded by", () => {
    expect(madeWith(still({ image_model: IMAGE_Q }))).toBe(
      "seed 42・画像 Q（3 step・euler・2MP・PixelHead）",
    );
    expect(madeWith(still({ image_model: IMAGE_Q_FULL }))).toBe(
      "seed 42・画像 Q 35（35 step・euler・simple・1MP・CFG 5・LoRA 2）",
    );
    // a guidance of 1 leads nowhere: it is what a model without one has
    expect(
      madeWith(still({ image_model: { ...IMAGE_Q, cfg: 1, loras: [] } })),
    ).toBe("seed 42・画像 Q（3 step・euler・2MP・PixelHead）");
  });

  it("take as many reference pictures as their model has room for", () => {
    const draft = emptyDraft(INFO);
    expect(refsRoom(draft, INFO), "a video").toBe(4);
    expect(refsRoom({ ...draft, kind: "still" }, INFO)).toBe(8);
    expect(
      refsRoom({ ...draft, kind: "still", first: base }, INFO),
      "the picture to change is one of them",
    ).toBe(7);
    expect(
      refsRoom({ ...draft, kind: "still", last: base }, INFO),
      "the picture a video ends with is not",
    ).toBe(8);
  });

  it("have a usual time of their own, by image model", () => {
    const jobs = [
      still(),
      still({ took: { ...still().took, generating: 30 } }),
      still({
        image_model: IMAGE_A,
        took: { ...still().took, generating: 90 },
      }),
      job({ seconds: 0, model: null }),
    ];
    expect(usual(jobs, still())).toBe(26);
    expect(usual(jobs, still({ image_model: IMAGE_A }))).toBe(90);
    // a video is told nothing by the stills, and the other way round
    expect(usual([still()], job())).toBeNull();
    expect(usual([job()], still())).toBeNull();
  });

  it("are no kind of order on a desk that offers none", () => {
    // stills were made, and the image models were taken out of the settings since
    expect(formKind("still", INFO)).toBe("still");
    expect(formKind("still", VIDEOS_ONLY)).toBe("video");
    expect(formKind("video", VIDEOS_ONLY)).toBe("video");
  });

  it("say what failed and what to change in their own words", () => {
    expect(failureText("comfyui", "still")).toBe(
      "ComfyUI で静止画を作れませんでした",
    );
    expect(failureText("comfyui", "video")).toBe(
      "ComfyUI で動画を作れませんでした",
    );
    expect(
      status(
        still({ phase: "failed", failure: { at: "comfyui", message: "x" } }),
        0,
        null,
      ).text,
    ).toBe("ComfyUI で静止画を作れませんでした");
    expect(refusalText("instruction_empty", null, "", "still")).toBe(
      "どんな絵にするかを書いてください",
    );
    expect(refusalText("picture_unusable", "base", "", "still")).toBe(
      "元画像を読めません（PNG・JPEG・WebP の絵を選んでください）",
    );
    expect(refusalText("stills_not_offered", null, "", "still")).toBe(
      "この受付では静止画を作れません（設定に画像のモデルがありません）",
    );
    expect(refusalText("milestone_archived", null, "", "video")).toBe(
      "絵コンテ採用済みの仕事は保管庫へ送れません",
    );
    expect(
      status(
        {
          phase: "generating",
          phase_since_unix: 100,
          waiting_for: [],
          failure: null,
          took: {
            writing: null,
            waiting: null,
            swapping: 1.5,
            generating: null,
          },
          kind: "video",
          upscaling: true,
          upscale_megapixels: 1.0,
        },
        112,
        30,
      ),
    ).toEqual({ text: "1MP 化中 0:12", tone: "busy" });
    expect(
      status(
        {
          phase: "generating",
          phase_since_unix: 100,
          waiting_for: [],
          failure: null,
          took: {
            writing: null,
            waiting: null,
            swapping: 1.5,
            generating: null,
          },
          kind: "video",
          upscaling: true,
        },
        112,
        30,
      ),
    ).toEqual({ text: "2 倍化中 0:12", tone: "busy" });
    expect(
      status(
        {
          phase: "generating",
          phase_since_unix: 100,
          waiting_for: [],
          failure: null,
          took: {
            writing: null,
            waiting: null,
            swapping: null,
            generating: null,
          },
          kind: "still",
          cutout_from: 1,
        },
        102,
        15,
      ),
    ).toEqual({ text: "背景除去中 0:02", tone: "busy" });
  });
});

describe("destinations", () => {
  /** What the choices say, in the order they are offered. */
  const offered = (kind: "video" | "still") =>
    destinations(kind).map((place) => placeName(place, kind));

  it("are the places of the form for what it orders, the reference pictures last", () => {
    expect(destinations("still")).toEqual(["first", "ref"]);
    expect(destinations("video")).toEqual(["first", "last", "ref"]);
    expect(offered("still")).toEqual(["元画像", "設定画"]);
    expect(offered("video")).toEqual(["開始画", "終了画", "設定画"]);
  });

  it("are called as the places of the form are, and as the pictures of a job are", () => {
    expect(placeName("first", "still")).toBe(pictureName("base"));
    expect(placeName("first", "video")).toBe(pictureName("first"));
    expect(placeName("last", "video")).toBe(pictureName("last"));
  });
});

describe("chained videos and direct prompts", () => {
  it("shows clip progress while generating a chained video", () => {
    expect(
      status(
        {
          phase: "generating",
          phase_since_unix: 100,
          waiting_for: [],
          failure: null,
          took: {
            writing: null,
            waiting: null,
            swapping: null,
            generating: null,
          },
          kind: "video",
          chain_clips: 5,
          midway: ["chain-t1-c1.mp4", "chain-t1-c2.mp4"],
        },
        175,
        null,
      ),
    ).toEqual({ text: "生成中（3/5） 1:15", tone: "busy" });
  });

  it("sends raw single prompt or multiple clip_prompt fields separated by --- without setting", () => {
    const base = emptyDraft(INFO);
    const single = orderForm(
      {
        ...base,
        raw: true,
        setting: "無視される設定",
        instruction: "A girl dances energetically.",
      },
      "default",
    );
    expect(single.get("raw")).toBe("true");
    expect(single.get("instruction")).toBe("A girl dances energetically.");
    expect(single.get("setting")).toBeNull();
    expect(single.getAll("clip_prompt")).toEqual([]);

    const multi = orderForm(
      {
        ...base,
        raw: true,
        seconds: 5,
        instruction: "Clip 1 move.\n---\nClip 2 spin.\n---\nClip 3 pose.",
      },
      "default",
    );
    expect(multi.get("raw")).toBeNull();
    expect(multi.get("setting")).toBeNull();
    expect(multi.get("seconds")).toBeNull();
    expect(multi.getAll("clip_prompt")).toEqual([
      "Clip 1 move.",
      "Clip 2 spin.",
      "Clip 3 pose.",
    ]);
  });

  it("restores direct clip_prompts into a retake draft separated by ---", () => {
    const restored = draftFrom(
      {
        id: "20261130-030000-1111",
        created_unix: 100,
        instruction: "モカのダンス",
        raw: false,
        seconds: 22,
        shape: "wide",
        seed: 7,
        pictures: { first: null, last: null, base: null, refs: [] },
        phase: "done",
        phase_since_unix: 200,
        waiting_for: [],
        failure: null,
        prompt: "Clip 1.",
        clip_prompts: ["Clip 1.", "Clip 2.", "Clip 3."],
        chain_clips: 3,
        wording: "given",
        video: "video.mp4",
        took: {
          writing: null,
          waiting: null,
          swapping: null,
          generating: 30,
        },
        label: "default",
        model: INFO.models[0],
        kind: "video",
        image_model: null,
        takes: [],
        chosen: null,
        using: 1,
        take: 1,
        last_take: 1,
      },
      INFO,
      INFO.default_model,
    );
    expect(restored.raw).toBe(true);
    expect(restored.setting).toBe("");
    expect(restored.seconds).toBe(INFO.default_seconds);
    expect(restored.instruction).toBe("Clip 1.\n---\nClip 2.\n---\nClip 3.");
  });

  it("sends and restores non-default background mode without changing default scene orders", () => {
    const base = emptyDraft(INFO);
    expect(
      orderForm({ ...base, instruction: "猫が歩く" }, "default").get(
        "background",
      ),
    ).toBeNull();
    expect(
      orderForm(
        { ...base, instruction: "猫が歩く", background: "green" },
        "default",
      ).get("background"),
    ).toBe("green");
    const restored = draftFrom(
      {
        id: "20261130-045000-2222",
        created_unix: 100,
        instruction: "踊る",
        raw: false,
        seconds: 5,
        shape: "wide",
        background: "white",
        seed: 7,
        pictures: { first: null, last: null, base: null, refs: [] },
        phase: "done",
        phase_since_unix: 200,
        waiting_for: [],
        failure: null,
        prompt: "She dances.",
        wording: "written",
        video: "video.mp4",
        took: { writing: null, waiting: null, swapping: null, generating: 10 },
        label: "default",
        model: INFO.models[0],
        kind: "video",
        image_model: null,
        takes: [],
        chosen: null,
        using: 1,
        take: 1,
        last_take: 1,
      },
      INFO,
      INFO.default_model,
    );
    expect(restored.background).toBe("white");
  });

  it("serializes and restores refmods on video drafts and marks them as touched", () => {
    const base = emptyDraft(INFO);
    expect(untouched(base)).toBe(true);
    const withRefmods = {
      ...base,
      instruction: "ステージで踊る",
      refmods: ["miyamai_moka", "stage_light"],
    };
    expect(untouched({ ...base, refmods: ["miyamai_moka"] })).toBe(false);
    expect(orderForm(withRefmods, "default").getAll("refmod")).toEqual([
      "miyamai_moka",
      "stage_light",
    ]);
    expect(
      orderForm({ ...withRefmods, kind: "still" }, "default").getAll("refmod"),
    ).toEqual([]);
    const restored = draftFrom(
      job({ refmods: ["miyamai_moka"] }),
      INFO,
      INFO.default_model,
    );
    expect(restored.refmods).toEqual(["miyamai_moka"]);
  });

  it("serializes and restores video loras on video drafts", () => {
    const infoWithLoras = {
      ...INFO,
      video_loras: [{ name: "360° ターンテーブル", orbit: true }],
    };
    const base = emptyDraft(infoWithLoras);
    expect(untouched({ ...base, loras: ["360° ターンテーブル"] })).toBe(false);
    const withLora = {
      ...base,
      instruction: "orbit",
      loras: ["360° ターンテーブル"],
    };
    expect(orderForm(withLora, "default").getAll("lora")).toEqual([
      "360° ターンテーブル",
    ]);
    expect(
      orderForm({ ...withLora, kind: "still" }, "default").getAll("lora"),
    ).toEqual([]);
    const restored = draftFrom(
      job({ loras: ["360° ターンテーブル", "removed_lora"] }),
      infoWithLoras,
      infoWithLoras.default_model,
    );
    expect(restored.loras).toEqual(["360° ターンテーブル"]);
  });

  it("serializes, validates, and restores dance control video and bgm fields", () => {
    const base = {
      ...emptyDraft(INFO),
      mode: "dance" as const,
      seconds: "auto" as const,
    };
    expect(unready(base, INFO)).toContain("お手本動画");
    expect(
      untouched({
        ...base,
        controlVideoUrl: "http://agent-hub:5015/files/threejs/dance.mp4",
      }),
    ).toBe(false);

    const ready = {
      ...base,
      instruction: "教室で元気に踊る",
      refmods: ["miyamai_moka"],
      controlVideoUrl: "http://agent-hub:5015/files/threejs/dance.mp4",
      controlStrength: "1.2",
      bgmUrl: "https://youtu.be/7AijXsmX9i4",
      bgmStart: "0.47",
    };
    expect(unready(ready, INFO)).toBeNull();
    const form = orderForm(ready, "default");
    expect(form.get("control_video_url")).toBe(
      "http://agent-hub:5015/files/threejs/dance.mp4",
    );
    expect(form.get("control_strength")).toBe("1.2");
    expect(form.get("bgm_url")).toBe("https://youtu.be/7AijXsmX9i4");
    expect(form.get("bgm_start")).toBe("0.47");
    expect(form.get("seconds")).toBe("auto");

    // Non-dance modes never send stray control_video fields.
    const roughForm = orderForm({ ...ready, mode: "gacha" }, "default");
    expect(roughForm.get("control_video_url")).toBeNull();

    const restored = draftFrom(
      job({
        id: "20261130-120000-abcd",
        seconds: 41,
        auto_seconds: true,
        control_video: {
          file: "control.mp4",
          width: 864,
          height: 480,
          frames: 984,
          seconds: 41,
          strength: 1.2,
        },
        bgm: {
          file: "bgm.m4a",
          start_secs: 0.47,
        },
      }),
      INFO,
      INFO.default_model,
    );
    expect(restored.mode).toBe("dance");
    expect(restored.seconds).toBe("auto");
    expect(restored.controlVideoUrl).toBe(
      "job:20261130-120000-abcd/control.mp4",
    );
    expect(restored.controlStrength).toBe("1.2");
    expect(restored.bgmUrl).toBe("job:20261130-120000-abcd/bgm.m4a");
    expect(restored.bgmStart).toBe("0.47");
  });
});

describe("quoted", () => {
  it("puts each part in the brackets the instruction quotes with", () => {
    expect(quoted(["首に", "赤いリボン"])).toBe("「首に」「赤いリボン」");
    expect(quoted(["残すと書いている: the lighting"])).toBe(
      "「残すと書いている: the lighting」",
    );
    expect(quoted([])).toBe("");
  });
});

describe("slotId", () => {
  it("names the slot of either end by its place", () => {
    expect(slotId("first", 0)).toBe("slot-first");
    expect(slotId("last", 2)).toBe("slot-last");
  });

  it("names a reference picture that is there by its number, and one that is not yet the empty slot after them", () => {
    expect(slotId({ ref: 0 }, 2)).toBe("slot-ref-0");
    expect(slotId({ ref: 1 }, 2)).toBe("slot-ref-1");
    expect(slotId({ ref: 2 }, 2)).toBe("slot-more");
    expect(slotId({ ref: 0 }, 0)).toBe("slot-more");
  });

  it("names the first of the pictures that went into the empty slot once they are there", () => {
    const chosenFor = { ref: 1 };
    expect(slotId(chosenFor, 1)).toBe("slot-more");
    expect(slotId(chosenFor, 3)).toBe("slot-ref-1");
  });
});

describe("imageUrls", () => {
  const dataOf = (map: Record<string, string>) => ({
    getData: (type: string) => map[type] ?? "",
  });

  it("deduplicates depot viewer and thumbnail URLs dragged from a single card", () => {
    const dt = dataOf({
      "text/uri-list": "http://agent-hub:5015/view/comfyui/moca.png\r\n",
      "text/html":
        '<a href="http://agent-hub:5015/view/comfyui/moca.png"><img src="http://agent-hub:5015/thumbs/comfyui/moca.png?v=123"></a>',
    });
    expect(imageUrls(dt, true)).toEqual([
      "http://agent-hub:5015/view/comfyui/moca.png",
    ]);
  });

  it("extracts plain-text HTTP(S) URLs and ignores ordinary text", () => {
    expect(
      imageUrls(
        dataOf({
          "text/plain":
            "http://agent-hub:5015/files/threejs/a.png\nhttp://agent-hub:5015/files/threejs/b.png",
        }),
        true,
      ),
    ).toEqual([
      "http://agent-hub:5015/files/threejs/a.png",
      "http://agent-hub:5015/files/threejs/b.png",
    ]);
    expect(
      imageUrls(
        dataOf({
          "text/plain":
            "http://agent-hub:5015/files/threejs/a.png\nhttp://agent-hub:5015/files/threejs/b.png",
        }),
        false,
      ),
    ).toEqual(["http://agent-hub:5015/files/threejs/a.png"]);
    expect(
      imageUrls(dataOf({ "text/plain": "これは検索ワードです" }), true),
    ).toEqual([]);
  });
});

describe("locked speech audio in draft and orderForm", () => {
  it("tracks speech attachment in untouched, unready, orderForm, and sameness", () => {
    const base = emptyDraft(INFO);
    expect(untouched(base)).toBe(true);

    const withVoice: Draft = {
      ...base,
      instruction: "「おはよう！」と微笑む",
      speechRef: "voice_gen:42",
      speechStart: "0.5",
      speechText: "おはよう！",
      speechCharacter: "あかり",
      speechVoiceId: 3,
    };
    expect(untouched(withVoice)).toBe(false);
    expect(unready(withVoice, INFO)).toBeNull();

    const badStart: Draft = { ...withVoice, speechStart: "-1" };
    expect(unready(badStart, INFO)).toContain("0 以上");

    const form = orderForm(withVoice, "default");
    expect(form.get("speech")).toBe("voice_gen:42");
    expect(form.get("speech_start")).toBe("0.5");
    expect(form.get("speech_text")).toBe("おはよう！");
    expect(form.get("speech_character")).toBe("あかり");
    expect(form.get("speech_voice_id")).toBe("3");

    const diffSpeech: Draft = { ...withVoice, speechRef: "voice_gen:43" };
    expect(sameness(withVoice, "default")).not.toBe(
      sameness(diffSpeech, "default"),
    );

    const wav = new File([new Uint8Array([1, 2, 3])], "line.wav", {
      type: "audio/wav",
    });
    const withFile: Draft = {
      ...base,
      instruction: "話す",
      speechFile: wav,
      speechRef: "voice_gen:99",
    };
    expect(orderForm(withFile, "default").get("speech")).toBe(wav);
  });

  it("restores speech on draftFrom and clears it on followFrom", () => {
    const spoke = job({
      id: "20261203-120000-sp01",
      speech: {
        file: "speech.wav",
        name: "あかり_01.wav",
        text: "おはよう！",
        character: "あかり",
        voice_id: 3,
        generation_id: 42,
        duration_secs: 3.4,
        start_secs: 0.5,
      },
    });
    const edited = draftFrom(spoke, INFO, MODEL_A.name);
    expect(edited.speechRef).toBe("job:20261203-120000-sp01/speech.wav");
    expect(edited.speechAudioUrl).toBe("/api/jobs/20261203-120000-sp01/speech");
    expect(edited.speechCharacter).toBe("あかり");
    expect(edited.speechText).toBe("おはよう！");
    expect(edited.speechVoiceId).toBe(3);
    expect(edited.speechDurationSecs).toBe(3.4);
    expect(edited.speechStart).toBe("0.5");

    const followed = followFrom(spoke, INFO, MODEL_A.name);
    expect(followed.speechRef).toBeUndefined();
    expect(followed.speechFile).toBeUndefined();
    expect(followed.speechAudioUrl).toBeUndefined();
    expect(followed.speechStart).toBeUndefined();
  });

  it("maps speech refusal codes to Japanese messages", () => {
    expect(refusalText("speech_unusable", "speech", "bad wav")).toContain(
      "セリフ音声を読めません",
    );
    expect(
      refusalText("speech_start_out_of_range", null, "negative"),
    ).toContain("開始秒");
    expect(
      refusalText("voice_studio_not_offered", "speech", "not configured"),
    ).toContain("声工房");
  });
});

describe("native 24fps ref_videos in draft and orderForm", () => {
  it("tracks refVideos in untouched, orderForm, draftFrom, followFrom, and refusalText", () => {
    const base = emptyDraft(INFO);
    expect(untouched(base)).toBe(true);

    const withRefVid: Draft = {
      ...base,
      instruction: "<Video 1> の動きで踊る",
      refVideos: [
        {
          source: "catalog",
          id: "0123456789abcdef",
          name: "spin.mp4",
          durationMs: 5000,
          hasAudio: true,
          useAudio: true,
        },
      ],
    };
    expect(untouched(withRefVid)).toBe(false);
    const form = orderForm(withRefVid, "default");
    expect(form.getAll("ref_video")).toEqual(["catalog:0123456789abcdef"]);
    expect(form.getAll("ref_video_audio")).toEqual(["true"]);

    const jobWithRefVid = job({
      id: "20261206-120000-rv01",
      ref_videos: [
        {
          file: "ref_video_1.mp4",
          name: "spin.mp4",
          catalog_id: "0123456789abcdef",
          width: 864,
          height: 480,
          frames: 120,
          duration_ms: 5000,
          has_audio: true,
          use_audio: true,
        },
      ],
    });
    const edited = draftFrom(jobWithRefVid, INFO, MODEL_A.name);
    expect(edited.refVideos).toEqual([
      {
        source: "job",
        jobId: "20261206-120000-rv01",
        file: "ref_video_1.mp4",
        name: "spin.mp4",
        durationMs: 5000,
        hasAudio: true,
        useAudio: true,
      },
    ]);
    const followed = followFrom(jobWithRefVid, INFO, MODEL_A.name);
    expect(followed.refVideos).toBeUndefined();

    expect(
      refusalText("too_many_ref_videos", "ref_video", "too many"),
    ).toContain("3 本");
    expect(
      refusalText("ref_video_unusable", "ref_video", "bad clip"),
    ).toContain("参照動画");
  });
});
