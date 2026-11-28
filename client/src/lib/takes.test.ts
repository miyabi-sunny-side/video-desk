import { describe, expect, it } from "vitest";

import type { Info, Job, Phase, Take } from "./api";
import { emptyDraft, type Draft } from "./view";
import {
  addsTo,
  adopts,
  byModel,
  dropsJob,
  forgets,
  forgetting,
  lastFrames,
  madeAs,
  made,
  neighborTake,
  onOffer,
  playsOnTurn,
  replaced,
  settling,
  stoppable,
  takeFile,
  takeHint,
  takeLine,
  takeMenu,
  takeName,
  tally,
  tookLine,
  twice,
  viewed,
} from "./takes";

function take(n: number, phase: Phase, patch: Partial<Take> = {}): Take {
  return {
    n,
    seed: 100 + n,
    phase,
    phase_since_unix: 1000,
    waiting_for: [],
    failure: null,
    video: phase === "done" ? `video/desk/j1-t${n}_00001_.mp4` : null,
    took: {
      writing: null,
      waiting: 2,
      swapping: null,
      generating: phase === "done" ? 60 + n : null,
    },
    model: null,
    image_model: null,
    ...patch,
  };
}

/** A job of the takes given; the fields of the take it shows lie beside its own, as the server sends them. */
function job(takes: Take[], patch: Partial<Job> = {}): Job {
  const shown = takes[0];
  return {
    id: "j1",
    created_unix: 1000,
    instruction: "猫が振り向く",
    raw: false,
    seconds: 5,
    shape: "wide",
    seed: shown.seed,
    pictures: { first: null, last: null, base: null, refs: [] },
    phase: shown.phase,
    phase_since_unix: shown.phase_since_unix,
    waiting_for: [],
    failure: shown.failure,
    prompt: "A cat turns.",
    wording: "written",
    gist: null,
    video: shown.video,
    took: shown.took,
    label: "default",
    model: null,
    kind: "video",
    image_model: null,
    takes,
    chosen: null,
    using: takes.find((one) => one.phase === "done")?.n ?? null,
    take: shown.n,
    last_take: Math.max(...takes.map((one) => one.n)),
    ...patch,
  };
}

describe("addsTo", () => {
  const listed = [job([take(1, "done")]), job([take(1, "done")], { id: "j2" })];

  it("is the job the form was last ordered as, while the form is the same", () => {
    expect(addsTo({ id: "j2", order: "a" }, "a", listed)).toBe("j2");
  });

  it("is none once the form is another, or before anything was ordered", () => {
    expect(addsTo({ id: "j2", order: "a" }, "b", listed)).toBeNull();
    expect(addsTo(null, "a", listed)).toBeNull();
  });

  it("is none once that job is gone from the list, or the list is not read", () => {
    expect(addsTo({ id: "j3", order: "a" }, "a", listed)).toBeNull();
    expect(addsTo({ id: "j2", order: "a" }, "a", null)).toBeNull();
  });
});

describe("tally", () => {
  it("counts the takes of a job and the ones that were made", () => {
    const three = job([take(1, "done"), take(2, "failed"), take(3, "done")]);
    expect(tally(three)).toEqual({
      text: "2/3",
      name: "テイク 3 件・出来た 2 件",
    });
    expect(tally(job([take(1, "generating"), take(4, "queued")]))).toEqual({
      text: "0/2",
      name: "テイク 2 件・出来た 0 件",
    });
  });

  it("is nothing for a job of one take: its row is as it always was", () => {
    expect(tally(job([take(1, "done")]))).toBeNull();
  });
});

describe("made", () => {
  it("is whether a take has something to show", () => {
    expect(made(take(1, "done"))).toBe(true);
    expect(made(take(1, "done", { video: null }))).toBe(false);
    expect(made(take(1, "failed"))).toBe(false);
  });
});

describe("viewed", () => {
  const three = job([take(1, "done"), take(2, "done"), take(3, "queued")], {
    take: 1,
  });

  it("is the take the card was turned to", () => {
    expect(viewed(three, 2).n).toBe(2);
    expect(viewed(three, 3).n).toBe(3);
  });

  it("is the take the job shows, before the card was turned or once that take is gone", () => {
    expect(viewed(three, null).n).toBe(1);
    expect(viewed(three, 7).n).toBe(1);
    expect(viewed({ ...three, take: 3 }, null).n).toBe(3);
  });
});

describe("replaced", () => {
  const one = job([take(1, "done")]);
  const other = job([take(1, "done")], { id: "j2" });
  const two = job([take(1, "done"), take(2, "queued")]);

  it("puts the job as an answer has it in the place it holds in the list", () => {
    expect(replaced([other, one], two)).toEqual([other, two]);
  });

  it("keeps a job that has more takes than an answer that was on its way meanwhile", () => {
    expect(replaced([other, two], one)).toEqual([other, two]);
  });

  it("leaves a list that does not hold the job as it is", () => {
    expect(replaced([other], two)).toEqual([other]);
  });
});

describe("takeName", () => {
  it("names the take by its number, says where it stands, and whether it is adopted", () => {
    expect(takeName(take(2, "done"), "出来た", false)).toBe("テイク 2・出来た");
    expect(takeName(take(2, "done"), "出来た", true)).toBe(
      "テイク 2・出来た・採用",
    );
    expect(takeName(take(3, "generating"), "生成中 0:31", false)).toBe(
      "テイク 3・生成中 0:31",
    );
  });

  it("says that a take under way that is to go is being stopped", () => {
    expect(
      takeName(
        take(4, "generating", { stopping: true, discard: true }),
        "生成中 0:31",
        false,
      ),
    ).toBe("テイク 4・止めています");
  });

  it("names the model after the number, among takes of several models", () => {
    expect(takeName(take(2, "done"), "出来た", true, "本体 B")).toBe(
      "テイク 2・本体 B・出来た・採用",
    );
    expect(
      takeName(take(4, "generating", { stopping: true }), "", false, "本体 A"),
    ).toBe("テイク 4・本体 A・止めています");
  });

  it("never says 使う候補", () => {
    for (const adopted of [true, false]) {
      expect(takeName(take(1, "done"), "出来た", adopted)).not.toContain(
        "使う候補",
      );
    }
  });
});

/** The menu of a take, as its entries say: the words of an item and why it cannot be chosen, or a line. */
function shown(entries: ReturnType<typeof takeMenu>): string[] {
  return entries.map((entry) =>
    "separator" in entry
      ? "---"
      : entry.disabled
        ? `${entry.text}（${entry.note}）`
        : entry.text,
  );
}

describe("takeMenu", () => {
  const PHASES: Phase[] = [
    "queued",
    "writing",
    "waiting",
    "generating",
    "done",
    "failed",
    "cancelled",
  ];

  it("holds 採用, 本採用, 作り直す, a line and 削除, and nothing else, on every card", () => {
    for (const kind of ["video", "still"] as const) {
      for (const phase of PHASES) {
        const one = take(2, phase);
        const menu = takeMenu(job([take(1, "done"), one], { kind }), one);
        expect(
          menu.map((entry) => ("separator" in entry ? "---" : entry.text)),
          `${kind} ${phase}`,
        ).toEqual(["採用", "本採用", "作り直す", "---", "削除"]);
      }
    }
  });

  it("lets a take that was made be adopted and settled on, and any take be deleted", () => {
    const one = take(2, "done");
    expect(shown(takeMenu(job([take(1, "done"), one]), one))).toEqual([
      "採用",
      "本採用",
      "作り直す（出来ています）",
      "---",
      "削除",
    ]);
    const actions = takeMenu(job([take(1, "done"), one]), one).flatMap(
      (entry) => ("separator" in entry ? [] : [entry.action]),
    );
    expect(actions).toEqual(["adopt", "settle", "retake", "delete"]);
  });

  it("says why a take that was not made can be neither adopted nor settled on, and makes one that ended without a video again", () => {
    for (const phase of [
      "queued",
      "writing",
      "waiting",
      "generating",
    ] as const) {
      const one = take(2, phase);
      expect(shown(takeMenu(job([take(1, "done"), one]), one)), phase).toEqual([
        "採用（まだ出来ていません）",
        "本採用（まだ出来ていません）",
        "作り直す（まだ出来ていません）",
        "---",
        "削除",
      ]);
    }
    for (const phase of ["failed", "cancelled"] as const) {
      const one = take(2, phase);
      expect(shown(takeMenu(job([take(1, "done"), one]), one)), phase).toEqual([
        "採用（出来ていません）",
        "本採用（出来ていません）",
        "作り直す",
        "---",
        "削除",
      ]);
    }
  });

  it("makes a take again whatever becomes of another take of its seed: it is made again itself", () => {
    const failed = take(2, "failed");
    for (const phase of [
      "queued",
      "writing",
      "waiting",
      "generating",
      "done",
    ] as const) {
      const other = take(3, phase, { seed: failed.seed });
      const both = job([take(1, "done"), failed, other]);
      expect(shown(takeMenu(both, failed))[2], phase).toBe("作り直す");
    }
  });

  it("cannot settle on the one take of a job: there is no other to delete", () => {
    const one = take(1, "done");
    expect(shown(takeMenu(job([one]), one))).toEqual([
      "採用",
      "本採用（ほかにテイクがありません）",
      "作り直す（出来ています）",
      "---",
      "削除",
    ]);
    for (const phase of ["failed", "cancelled"] as const) {
      const ended = take(1, phase);
      expect(shown(takeMenu(job([ended]), ended)), phase).toEqual([
        "採用（出来ていません）",
        "本採用（出来ていません）",
        "作り直す",
        "---",
        "削除",
      ]);
    }
  });

  it("does not make a take again whose model the desk no longer offers, and does all else to it", () => {
    for (const phase of ["failed", "cancelled"] as const) {
      const one = take(2, phase);
      expect(
        shown(takeMenu(job([take(1, "done"), one]), one, false)),
        phase,
      ).toEqual([
        "採用（出来ていません）",
        "本採用（出来ていません）",
        "作り直す（このモデルは今は選べません）",
        "---",
        "削除",
      ]);
    }
    const made = take(2, "done");
    expect(shown(takeMenu(job([take(1, "done"), made]), made, false))).toEqual([
      "採用",
      "本採用",
      "作り直す（出来ています）",
      "---",
      "削除",
    ]);
  });

  it("does not adopt the take that is adopted already, and settles on it", () => {
    const one = take(2, "done");
    expect(
      shown(
        takeMenu(job([take(1, "done"), one], { chosen: 2, using: 2 }), one),
      ),
    ).toEqual([
      "採用（採用しています）",
      "本採用",
      "作り直す（出来ています）",
      "---",
      "削除",
    ]);
  });

  it("adopts the take in use before one was chosen: it is not chosen yet", () => {
    const first = take(1, "done");
    expect(
      shown(
        takeMenu(
          job([first, take(2, "done")], { chosen: null, using: 1 }),
          first,
        ),
      ),
    ).toEqual(["採用", "本採用", "作り直す（出来ています）", "---", "削除"]);
  });

  it("does not delete a take twice while it is being stopped", () => {
    const going = take(2, "generating", { stopping: true, discard: true });
    expect(shown(takeMenu(job([take(1, "done"), going]), going))).toEqual([
      "採用（まだ出来ていません）",
      "本採用（まだ出来ていません）",
      "作り直す（止めています）",
      "---",
      "削除（止めています）",
    ]);
  });
});

describe("twice", () => {
  it("adopts a take that was made, makes one that failed or was stopped again, and does nothing to any other", () => {
    const takes = [
      take(1, "done"),
      take(2, "failed"),
      take(3, "cancelled"),
      take(4, "queued"),
      take(5, "writing"),
      take(6, "waiting"),
      take(7, "generating"),
      take(8, "generating", { stopping: true, discard: true }),
    ];
    const all = job(takes, { chosen: null, using: 1 });
    expect(takes.map((one) => twice(all, one))).toEqual([
      "adopt",
      "retake",
      "retake",
      null,
      null,
      null,
      null,
      null,
    ]);
    expect(twice({ ...all, chosen: 1 }, takes[0]), "adopted already").toBe(
      null,
    );
  });

  it("makes a failed take again while another take of its seed is under way, and the one take of a job", () => {
    const failed = take(2, "failed");
    const other = take(3, "queued", { seed: failed.seed });
    expect(twice(job([take(1, "done"), failed, other]), failed)).toBe("retake");
    for (const phase of ["failed", "cancelled"] as const) {
      const one = take(1, phase);
      expect(twice(job([one]), one), phase).toBe("retake");
    }
  });

  it("does not make a take again whose model the desk no longer offers, and adopts one that was made", () => {
    for (const phase of ["failed", "cancelled"] as const) {
      const ended = take(2, phase);
      const both = job([take(1, "done"), ended], { chosen: null, using: null });
      expect(twice(both, ended, false), phase).toBeNull();
      expect(twice(both, both.takes[0], false)).toBe("adopt");
    }
  });
});

describe("forgets", () => {
  it("is whether a take can be deleted now: not while it is being stopped", () => {
    expect(forgets(take(1, "done"))).toBe(true);
    expect(forgets(take(1, "generating"))).toBe(true);
    expect(
      forgets(take(1, "generating", { stopping: true, discard: true })),
    ).toBe(false);
  });
});

describe("takeHint", () => {
  it("tells what the mouse does to a take: by what a double click does", () => {
    expect(takeHint(take(1, "done"))).toBe(
      "ダブルクリックで採用・中クリックで削除・右クリックでメニュー",
    );
    for (const phase of ["failed", "cancelled"] as const) {
      expect(takeHint(take(2, phase)), phase).toBe(
        "ダブルクリックで作り直す・中クリックで削除・右クリックでメニュー",
      );
    }
    for (const phase of [
      "queued",
      "writing",
      "waiting",
      "generating",
    ] as const) {
      expect(takeHint(take(3, phase)), phase).toBe(
        "中クリックで削除・右クリックでメニュー",
      );
    }
  });

  it("does not offer to make a failed take again whose model the desk no longer offers", () => {
    for (const phase of ["failed", "cancelled"] as const) {
      expect(takeHint(take(2, phase), false), phase).toBe(
        "中クリックで削除・右クリックでメニュー",
      );
    }
    expect(takeHint(take(1, "done"), false)).toBe(
      "ダブルクリックで採用・中クリックで削除・右クリックでメニュー",
    );
  });
});

describe("dropsJob", () => {
  it("is true for a job of one take: a middle click on its row deletes it", () => {
    for (const phase of [
      "done",
      "failed",
      "cancelled",
      "queued",
      "generating",
    ] as const) {
      expect(dropsJob(job([take(1, phase)])), phase).toBe(true);
    }
  });

  it("is false for a job of several takes, and while its one take is being stopped to go", () => {
    expect(dropsJob(job([take(1, "done"), take(2, "done")]))).toBe(false);
    const going = take(1, "generating", { stopping: true, discard: true });
    expect(dropsJob(job([going]))).toBe(false);
  });
});

describe("adopts", () => {
  it("is true for a take that was made and is not the chosen one", () => {
    const two = job([take(1, "done"), take(2, "done"), take(3, "generating")]);
    expect(adopts(two, two.takes[1])).toBe(true);
    expect(adopts(two, two.takes[0]), "in use, not chosen yet").toBe(true);
    expect(adopts({ ...two, chosen: 2 }, two.takes[1])).toBe(false);
    expect(adopts(two, two.takes[2])).toBe(false);
    expect(adopts(two, take(4, "failed"))).toBe(false);
  });
});

describe("playsOnTurn", () => {
  it("is true for a take of a video that was made", () => {
    const takes = [take(1, "done"), take(2, "generating"), take(3, "failed")];
    expect(playsOnTurn(job(takes), takes[0])).toBe(true);
    expect(playsOnTurn(job(takes), takes[1])).toBe(false);
    expect(playsOnTurn(job(takes), takes[2])).toBe(false);
    expect(playsOnTurn(job(takes, { kind: "still" }), takes[0])).toBe(false);
  });
});

describe("settling", () => {
  it("asks once before every other take goes", () => {
    const four = job([1, 2, 3, 4].map((n) => take(n, "done")));
    expect(settling(four, 3)).toEqual({
      title: "テイク 3 を本採用",
      text: "ほかのテイク 3 件を消します。",
    });
  });

  it("says that the ones in the making are stopped first", () => {
    for (const phase of [
      "queued",
      "writing",
      "waiting",
      "generating",
    ] as const) {
      const takes = [take(1, "done"), take(2, "done"), take(3, phase)];
      expect(settling(job(takes), 1).text, phase).toBe(
        "ほかのテイク 2 件を消します。作っている途中の物は、止めて消します。",
      );
    }
    const ended = [take(1, "done"), take(2, "failed"), take(3, "cancelled")];
    expect(settling(job(ended), 1).text).toBe("ほかのテイク 2 件を消します。");
  });
});

describe("stoppable", () => {
  it("is true while a take is not over and is not being stopped", () => {
    expect(stoppable(job([take(1, "done"), take(2, "failed")]))).toBe(false);
    for (const phase of [
      "queued",
      "writing",
      "waiting",
      "generating",
    ] as const) {
      expect(stoppable(job([take(1, "done"), take(2, phase)])), phase).toBe(
        true,
      );
    }
    const going = take(2, "generating", { stopping: true });
    expect(stoppable(job([take(1, "done"), going]))).toBe(false);
  });
});

describe("takeLine", () => {
  it("tells the seed of a take and how long it took to make", () => {
    expect(takeLine(take(2, "done"))).toBe("テイク 2・seed 102・生成 1:02");
    expect(takeLine(take(3, "queued"))).toBe("テイク 3・seed 103");
  });

  it("names the model after the number, among takes of several models", () => {
    expect(takeLine(take(2, "done"), "本体 B")).toBe(
      "テイク 2・本体 B・seed 102・生成 1:02",
    );
  });
});

describe("tookLine", () => {
  it("tells how long a take took to make, once it was made", () => {
    expect(tookLine(take(2, "done"))).toBe("生成 1:02");
    expect(tookLine(take(3, "queued"))).toBeNull();
  });
});

describe("takeFile", () => {
  it("is where the video or the still of a take is served", () => {
    expect(takeFile(job([take(2, "done")]), 2)).toBe(
      "/api/jobs/j1/takes/2/video",
    );
    expect(takeFile(job([take(2, "done")], { kind: "still" }), 2)).toBe(
      "/api/jobs/j1/takes/2/still",
    );
  });
});

describe("forgetting", () => {
  it("asks about a job of one take as before", () => {
    expect(forgetting(job([take(3, "done")]))).toEqual({
      title: "動画を消す",
      text: "この動画と、渡した絵を消します。",
    });
    expect(forgetting(job([take(1, "cancelled")]))).toEqual({
      title: "動画を消す",
      text: "この記録を消します。",
    });
    expect(forgetting(job([take(1, "done")], { kind: "still" }))).toEqual({
      title: "静止画を消す",
      text: "この静止画と、渡した絵を消します。",
    });
  });

  it("asks about every take of a job of several", () => {
    const three = job([take(1, "done"), take(2, "failed"), take(3, "done")]);
    expect(forgetting(three)).toEqual({
      title: "動画を消す",
      text: "テイク 3 件を全部と、渡した絵を消します。",
    });
    expect(forgetting({ ...three, kind: "still" })).toEqual({
      title: "静止画を消す",
      text: "テイク 3 件を全部と、渡した絵を消します。",
    });
    expect(
      forgetting(job([take(1, "done")], { kind: "still", milestone: true }), 2),
    ).toEqual({
      title: "静止画を消す",
      text: "この静止画と、渡した絵を消します。この KF に紐付く本動画カットが 2 件あります。削除すると絵コンテの紐付けが外れます（動画自体は残ります）。",
    });
  });

  it("says that what is in the making is stopped first", () => {
    const suffix = "作っている途中の物は、止めて消します。";
    for (const phase of [
      "queued",
      "writing",
      "waiting",
      "generating",
    ] as const) {
      expect(forgetting(job([take(1, phase)])).text, phase).toBe(
        `この記録を消します。${suffix}`,
      );
      expect(forgetting(job([take(1, "done"), take(2, phase)])).text).toBe(
        `テイク 2 件を全部と、渡した絵を消します。${suffix}`,
      );
    }
  });
});

const MODEL_A = {
  name: "本体 A",
  unet: "a.safetensors",
  steps: 8,
  sampler: "euler",
  scheduler: "simple",
};
const MODEL_B = {
  name: "本体 B",
  unet: "b.safetensors",
  steps: 20,
  sampler: "lcm",
  scheduler: "beta",
  volume_db: -6,
};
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
const IMAGE_B = { ...IMAGE_A, name: "画像 B", unet: "image-b.safetensors" };
const INFO: Info = {
  seconds: [3, 5],
  default_seconds: 5,
  max_refs: 3,
  fps: 24,
  depot: false,
  ffmpeg: true,
  models: [MODEL_A, { ...MODEL_B, volume_db: 0 }],
  default_model: "本体 A",
  image_models: [IMAGE_A],
  default_image_model: "画像 A",
  max_still_pictures: 8,
  max_steps: 8,
  max_takes: 8,
  video_megapixels: 0.4,
  upscale: false,
  version: "0.1.21",
};

/** The models offered in the other order: 本体 B first. */
const B_FIRST: Info = { ...INFO, models: [...INFO.models].reverse() };

describe("madeAs", () => {
  const draft: Draft = { ...emptyDraft(INFO), instruction: "猫が振り向く" };
  const video = job([take(1, "done", { model: MODEL_A })], { model: MODEL_A });

  it("is whether a job put back into the form is of the kind the form orders, whatever model the form shows", () => {
    expect(madeAs(video, draft)).toBe(true);
    // another model makes another take of the same job
    expect(madeAs(video, { ...draft, model: "本体 B" })).toBe(true);
    // from before there was a choice of models
    expect(madeAs({ ...video, model: null }, draft)).toBe(true);
    const still = job([take(1, "done", { image_model: IMAGE_A })], {
      kind: "still",
      image_model: IMAGE_A,
    });
    expect(
      madeAs(still, { ...draft, kind: "still", imageModel: "画像 B" }),
    ).toBe(true);
  });

  it("is not so for a job of the other kind", () => {
    expect(madeAs(video, { ...draft, kind: "still" })).toBe(false);
    const still = job([take(1, "done")], { kind: "still" });
    expect(madeAs(still, draft)).toBe(false);
  });

  it("is not so for a job made with a prompt the LLM did not write: the form orders its words, for the LLM to write one", () => {
    expect(madeAs({ ...video, wording: "given" }, draft)).toBe(false);
    expect(madeAs({ ...video, raw: true }, draft)).toBe(false);
  });
});

describe("onOffer", () => {
  it("is whether the desk offers a model of the name and the file a take was made with", () => {
    const one = take(1, "done", { model: MODEL_A });
    expect(onOffer(job([one]), one, INFO)).toBe(true);
    // its volume is not what makes a model
    const louder = take(2, "done", { model: MODEL_B });
    expect(onOffer(job([louder]), louder, INFO)).toBe(true);
  });

  it("is not so for a model whose name now loads another file, nor for one taken out of the settings", () => {
    const moved = take(1, "done", {
      model: { ...MODEL_A, unet: "a-2.safetensors" },
    });
    expect(onOffer(job([moved]), moved, INFO)).toBe(false);
    const gone = take(1, "failed", {
      model: { ...MODEL_A, name: "本体 C", unet: "c.safetensors" },
    });
    expect(onOffer(job([gone]), gone, INFO)).toBe(false);
    // the file of another name is another model
    const renamed = take(1, "done", { model: { ...MODEL_A, name: "本体 Z" } });
    expect(onOffer(job([renamed]), renamed, INFO)).toBe(false);
  });

  it("reads the image models for a still, and offers a take from before there was a choice", () => {
    const still = take(1, "done", { image_model: IMAGE_A });
    expect(onOffer(job([still], { kind: "still" }), still, INFO)).toBe(true);
    const other = take(1, "done", { image_model: IMAGE_B });
    expect(onOffer(job([other], { kind: "still" }), other, INFO)).toBe(false);
    // made as its job is
    const old = take(1, "done");
    expect(onOffer(job([old]), old, INFO)).toBe(true);
  });
});

describe("lastFrames", () => {
  it("are of the takes of a video that were made, in the order of their pills", () => {
    const made = (one: Job, info = INFO) =>
      lastFrames(one, info).map((t) => t.n);
    expect(
      made(
        job([
          take(1, "done"),
          take(2, "failed"),
          take(3, "done"),
          take(4, "generating"),
          take(5, "cancelled"),
          take(6, "queued"),
          take(7, "done"),
        ]),
      ),
    ).toEqual([1, 3, 7]);
    // by model where the takes are of several: as the pills stand
    const a = (n: number) => take(n, "done", { model: MODEL_A });
    const b = (n: number) => take(n, "done", { model: MODEL_B });
    expect(made(job([a(1), b(2), a(3), b(4)]))).toEqual([1, 3, 2, 4]);
    expect(made(job([a(1), b(2), a(3), b(4)]), B_FIRST)).toEqual([2, 4, 1, 3]);
    // a take that was made but holds no video has nothing to show
    expect(
      made(job([take(1, "done"), take(2, "done", { video: null })])),
    ).toEqual([1]);
  });

  it("are none of a still", () => {
    expect(
      lastFrames(
        job([take(1, "done"), take(2, "done")], { kind: "still" }),
        INFO,
      ),
    ).toEqual([]);
  });
});

describe("byModel", () => {
  const a = (n: number, phase: Phase = "done") =>
    take(n, phase, { model: MODEL_A });
  const b = (n: number, phase: Phase = "done") =>
    take(n, phase, { model: MODEL_B });
  /** The groups as the names and the numbers of their takes. */
  const said = (one: Job, info = INFO) =>
    byModel(one, info).map((group) => [
      group.name,
      group.takes.map((t) => t.n),
    ]);

  it("goes by the order the form offers the models in, and by number within a model", () => {
    const all = job([a(1), b(2), b(3), a(4), a(5)]);
    expect(said(all)).toEqual([
      ["本体 A", [1, 4, 5]],
      ["本体 B", [2, 3]],
    ]);
    // take 1 went: the groups stay where they were
    expect(said(job([b(2), b(3), a(4), a(5)]))).toEqual([
      ["本体 A", [4, 5]],
      ["本体 B", [2, 3]],
    ]);
    expect(said(all, B_FIRST)).toEqual([
      ["本体 B", [2, 3]],
      ["本体 A", [1, 4, 5]],
    ]);
  });

  it("puts the models no longer offered after those offered, by name and file, and takes without a record last", () => {
    const gone = (n: number, name: string, unet: string) =>
      take(n, "done", { model: { ...MODEL_A, name, unet } });
    expect(
      said(
        job([
          take(1, "done"),
          gone(2, "本体 Z", "z.safetensors"),
          b(3),
          gone(4, "本体 C", "c.safetensors"),
          gone(5, "本体 C", "c-0.safetensors"),
          a(6),
        ]),
      ),
    ).toEqual([
      ["本体 A", [6]],
      ["本体 B", [3]],
      ["本体 C", [5]],
      ["本体 C", [4]],
      ["本体 Z", [2]],
      ["モデルの記録なし", [1]],
    ]);
  });

  it("is one group for a job of one model, and for one from before there was a choice", () => {
    expect(said(job([a(1)]))).toEqual([["本体 A", [1]]]);
    expect(said(job([a(1), a(2), a(3)]))).toEqual([["本体 A", [1, 2, 3]]]);
    expect(said(job([take(1, "done"), take(2, "done")]))).toEqual([
      ["モデルの記録なし", [1, 2]],
    ]);
    // a model that only sounds louder is the same model
    const quiet = take(2, "done", { model: { ...MODEL_B, volume_db: 0 } });
    expect(said(job([b(1), quiet]))).toEqual([["本体 B", [1, 2]]]);
  });

  it("tells models apart by their name and their file, and the models of a still by its image models", () => {
    const moved = take(2, "done", {
      model: { ...MODEL_A, unet: "a-2.safetensors" },
    });
    expect(byModel(job([a(1), moved]), INFO)).toHaveLength(2);
    const stills = job(
      [
        take(1, "done", { image_model: IMAGE_B }),
        take(2, "done", { image_model: IMAGE_A }),
        take(3, "done", { image_model: IMAGE_B }),
      ],
      { kind: "still" },
    );
    expect(said(stills, { ...INFO, image_models: [IMAGE_A, IMAGE_B] })).toEqual(
      [
        ["画像 A", [2]],
        ["画像 B", [1, 3]],
      ],
    );
  });
});

describe("neighborTake", () => {
  it("picks the next pill in visual order, or the previous one when deleting the last pill", () => {
    const pills = [take(1, "done"), take(3, "done"), take(5, "done")];
    expect(neighborTake(pills, 1)).toBe(3);
    expect(neighborTake(pills, 3)).toBe(5);
    expect(neighborTake(pills, 5)).toBe(3);
  });

  it("returns null when only one take exists or the deleted take is missing", () => {
    expect(neighborTake([take(1, "done")], 1)).toBeNull();
    expect(neighborTake([take(1, "done"), take(2, "done")], 9)).toBeNull();
  });
});
