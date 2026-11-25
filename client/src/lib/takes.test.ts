import { describe, expect, it } from "vitest";

import type { Job, Phase, Take } from "./api";
import { emptyDraft, type Draft } from "./view";
import {
  addsTo,
  forgetting,
  madeAs,
  made,
  replaced,
  takeFile,
  takeLine,
  takeName,
  tally,
  tookLine,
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
      name: "候補 3 本・出来た 2 本",
    });
    expect(tally(job([take(1, "generating"), take(4, "queued")]))).toEqual({
      text: "0/2",
      name: "候補 2 本・出来た 0 本",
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
  it("names the take by its number and says where it stands", () => {
    expect(takeName(take(2, "done"), "出来た", false)).toBe("候補 2・出来た");
    expect(takeName(take(1, "done"), "出来た", true)).toBe(
      "候補 1・出来た・使う候補",
    );
    expect(takeName(take(3, "generating"), "生成中 0:31", false)).toBe(
      "候補 3・生成中 0:31",
    );
  });
});

describe("takeLine", () => {
  it("tells the seed of a take and how long it took to make", () => {
    expect(takeLine(take(2, "done"))).toBe("候補 2・seed 102・生成 1:02");
    expect(takeLine(take(3, "queued"))).toBe("候補 3・seed 103");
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
  it("asks about one take of several: the job and its pictures stay", () => {
    const two = job([take(1, "done"), take(2, "failed")]);
    expect(forgetting(two, 1)).toEqual({
      title: "候補 1 を消す",
      text: "この動画を消します。",
    });
    expect(forgetting(two, 2)).toEqual({
      title: "候補 2 を消す",
      text: "この記録を消します。",
    });
    expect(forgetting({ ...two, kind: "still" }, 1).text).toBe(
      "この静止画を消します。",
    );
  });

  it("asks about the job, with its pictures, when its last take goes", () => {
    expect(forgetting(job([take(3, "done")]), 3)).toEqual({
      title: "動画を消す",
      text: "この動画と、渡した絵を消します。",
    });
    expect(forgetting(job([take(1, "cancelled")]), 1)).toEqual({
      title: "動画を消す",
      text: "この記録を消します。",
    });
    expect(forgetting(job([take(1, "done")], { kind: "still" }), 1)).toEqual({
      title: "静止画を消す",
      text: "この静止画と、渡した絵を消します。",
    });
  });
});

describe("madeAs", () => {
  const MODEL = {
    name: "本体 A",
    unet: "a.safetensors",
    steps: 8,
    sampler: "euler",
    scheduler: "simple",
  };
  const draft: Draft = {
    ...emptyDraft({
      seconds: [3, 5],
      default_seconds: 5,
      max_refs: 3,
      fps: 24,
      depot: false,
      ffmpeg: true,
      models: [MODEL],
      default_model: "本体 A",
      image_models: [],
      default_image_model: null,
      max_still_pictures: 8,
      version: "0.1.21",
    }),
    instruction: "猫が振り向く",
  };
  const video = job([take(1, "done")], { model: MODEL });

  it("is whether a job put back into the form would be made with what the form shows", () => {
    expect(madeAs(video, draft)).toBe(true);
    // from before there was a choice of models
    expect(madeAs({ ...video, model: null }, draft)).toBe(true);
  });

  it("is not so for a job whose model the form shows another in the place of", () => {
    expect(madeAs(video, { ...draft, model: "本体 B" })).toBe(false);
    expect(madeAs(video, { ...draft, kind: "still" })).toBe(false);
    const still = { ...video, kind: "still" as const, model: null };
    const image = { ...still, image_model: { name: "画像 A" } } as Job;
    expect(
      madeAs(image, { ...draft, kind: "still", imageModel: "画像 A" }),
    ).toBe(true);
    expect(
      madeAs(image, { ...draft, kind: "still", imageModel: "画像 B" }),
    ).toBe(false);
  });
});
