import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";

import type { Info, Job, Kind, Phase, Take } from "./api";
import Icon from "./Icon.svelte";
import JobCard from "./JobCard.svelte";

const NOW = 2000;

function take(n: number, phase: Phase): Take {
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
  };
}

/** A job of `kind` with these words and takes; the fields of the take it shows lie beside its own, as the server sends them. */
function job(kind: Kind, instruction: string, takes: Take[]): Job {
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
    gist: null,
    video: shown.video,
    took: shown.took,
    label: "default",
    model: null,
    kind,
    image_model: null,
    takes,
    chosen: null,
    using: takes.find((one) => one.phase === "done")?.n ?? null,
    take: shown.n,
    last_take: Math.max(...takes.map((one) => one.n)),
  };
}

const MODEL = {
  name: "本体 A",
  unet: "model-a.safetensors",
  steps: 8,
  sampler: "euler",
  scheduler: "simple",
};
/** A desk that offers one video model, and no image model. */
const INFO: Info = {
  seconds: [3, 5],
  default_seconds: 5,
  max_refs: 9,
  fps: 24,
  depot: true,
  ffmpeg: true,
  models: [MODEL],
  default_model: "本体 A",
  image_models: [],
  default_image_model: null,
  max_still_pictures: 8,
  max_steps: 8,
  max_takes: 8,
  version: "0.0.0",
};
/** A desk that offers two video models. */
const TWO: Info = {
  ...INFO,
  models: [MODEL, { ...MODEL, name: "本体 B", unet: "model-b.safetensors" }],
};

/** Draws the card of `one` in the list, folded as every card begins, on a desk that offers what `info` says. */
function card(one: Job, info: Info = INFO) {
  return render(JobCard, {
    props: {
      job: one,
      info,
      now: NOW,
      usual: () => null,
      fps: 24,
      number: null,
      grip: {},
      ordering: "video",
      onframe: () => {},
      onuse: () => {},
      onagain: () => {},
      onwith: () => {},
      onedit: () => {},
      oncancel: () => {},
      ondelete: () => {},
      ondiscard: () => {},
      onforget: () => {},
      onsettle: () => {},
      onchoose: () => {},
      onretake: () => {},
      onmove: () => {},
      onfollow: () => {},
      onordered: () => {},
    },
  });
}

/** The icons that tell what kind of thing a card's job makes. */
const marks = (container: HTMLElement) =>
  container.querySelectorAll<SVGSVGElement>(".kind svg");

/** The icon of the dictionary called `name`, drawn on its own. */
function drawn(name: string): string {
  const { container, unmount } = render(Icon, { props: { name } });
  const svg = container.querySelector("svg")!.outerHTML;
  unmount();
  return svg;
}

/** What the row of a card is called. */
const row = (container: HTMLElement) =>
  container.querySelector<HTMLButtonElement>(":scope .toggle")!;

describe("the mark of the kind of a folded row", () => {
  afterEach(cleanup);

  it("is the film of the dictionary for a video that was made", () => {
    const film = drawn("film");
    const { container } = card(
      job("video", "猫が窓の外を見る", [take(1, "done")]),
    );
    const shown = marks(container);
    expect(shown).toHaveLength(1);
    expect(shown[0].outerHTML).toBe(film);
  });

  it("is the picture of the dictionary for a still that was made", () => {
    const image = drawn("image");
    const { container } = card(
      job("still", "青い空と白い雲", [take(1, "done")]),
    );
    const shown = marks(container);
    expect(shown).toHaveLength(1);
    expect(shown[0].outerHTML).toBe(image);
  });

  it.each([
    "queued",
    "writing",
    "waiting",
    "generating",
    "failed",
    "cancelled",
  ] as const)(
    "is there for a job that has no picture yet, when its take is %s",
    (phase) => {
      const shapes = { video: drawn("film"), still: drawn("image") };
      for (const kind of ["video", "still"] as const) {
        const { container, unmount } = card(
          job(kind, "りんごが転がる", [take(1, phase)]),
        );
        expect(container.querySelector(".thumb"), kind).toBeNull();
        const shown = marks(container);
        expect(shown, kind).toHaveLength(1);
        expect(shown[0].outerHTML, kind).toBe(shapes[kind]);
        unmount();
      }
    },
  );
});

describe("the name of a row", () => {
  afterEach(cleanup);

  it("begins with the kind, before what the row says", () => {
    card(job("video", "猫が窓の外を見る", [take(1, "done")]));
    expect(
      screen.getByRole("button", { name: "動画 猫が窓の外を見る" }),
    ).toBeTruthy();
    cleanup();
    card(job("still", "青い空と白い雲", [take(1, "queued")]));
    expect(
      screen.getByRole("button", { name: "静止画 順番待ち 青い空と白い雲" }),
    ).toBeTruthy();
    cleanup();
    card(
      job("video", "三本の動画", [
        take(1, "done"),
        take(2, "done"),
        take(3, "failed"),
      ]),
    );
    expect(
      screen.getByRole("button", {
        name: "動画 三本の動画 候補 3 本・出来た 2 本",
      }),
    ).toBeTruthy();
  });
});

describe("the mark of the kind of an open card", () => {
  afterEach(cleanup);

  it("goes as the card opens, and comes back as it folds; the name of the row stays", async () => {
    const { container } = card(
      job("still", "青い空と白い雲", [take(1, "done")]),
    );
    const name = "静止画 青い空と白い雲";
    await fireEvent.click(row(container));
    expect(row(container).getAttribute("aria-expanded")).toBe("true");
    expect(marks(container)).toHaveLength(0);
    expect(screen.getByRole("button", { name })).toBe(row(container));
    await fireEvent.click(row(container));
    expect(row(container).getAttribute("aria-expanded")).toBe("false");
    expect(marks(container)).toHaveLength(1);
    expect(screen.getByRole("button", { name })).toBe(row(container));
  });

  it("is there while a row is dragged, which folds the open card, and goes once it is let go", async () => {
    const { container, rerender } = card(
      job("video", "りんごが転がる", [take(1, "failed")]),
    );
    await fireEvent.click(row(container));
    expect(marks(container)).toHaveLength(0);
    await rerender({ small: true });
    expect(marks(container)).toHaveLength(1);
    await rerender({ small: false });
    expect(row(container).getAttribute("aria-expanded")).toBe("true");
    expect(marks(container)).toHaveLength(0);
  });
});

describe("the takes and the operations of an open card", () => {
  afterEach(cleanup);

  /** The card of `one`, opened. */
  async function opened(one: Job, info: Info = INFO) {
    const drawn = card(one, info);
    await fireEvent.click(row(drawn.container));
    return drawn.container;
  }

  const cases: [string, Job][] = [
    ["one take", job("video", "猫が窓の外を見る", [take(1, "done")])],
    [
      "one take in the making",
      job("video", "猫が窓の外を見る", [take(1, "generating")]),
    ],
    [
      "three takes",
      job("video", "りんごが転がる", [
        take(1, "done"),
        take(2, "done"),
        take(3, "failed"),
      ]),
    ],
    [
      "takes in the making",
      job("still", "青い空と白い雲", [
        take(1, "done"),
        take(2, "generating"),
        take(3, "queued"),
      ]),
    ],
  ];

  it.each(cases)("has one bin, in the foot, with %s", async (_, one) => {
    const container = await opened(one);
    const bins = screen.getAllByRole("button", { name: "消す" });
    expect(bins).toHaveLength(1);
    expect(container.querySelector(".foot .actions")?.lastElementChild).toBe(
      bins[0],
    );
    expect(
      screen.queryByRole("button", { name: /^候補 \d+ を(消す|止める)$/ }),
    ).toBeNull();
    expect(screen.queryByText("これを使う")).toBeNull();
    expect(container.querySelectorAll(".takes button")).toHaveLength(0);
  });

  it("marks the adopted take by its number in bold and in the accent colour, and no other; its name says so", async () => {
    const one = job("video", "りんごが転がる", [
      take(1, "done"),
      take(2, "done"),
      take(3, "failed"),
    ]);
    const container = await opened({ ...one, chosen: 2, using: 2 });
    const pills = Array.from(
      container.querySelectorAll<HTMLElement>(".takes .pill"),
    );
    expect(pills).toHaveLength(3);
    const numbers = pills.map((pill) => pill.querySelector(".n")!);
    expect(numbers.map((n) => n.classList.contains("adopted"))).toEqual([
      false,
      true,
      false,
    ]);
    expect(
      numbers.map((n) => getComputedStyle(n).fontWeight === "700"),
    ).toEqual([false, true, false]);
    // no star, and no word beside the number
    expect(pills[1].textContent?.trim()).toBe("2");
    expect(pills[1].querySelector("svg")).toBeNull();
    expect(container.querySelector(".takes")?.textContent).not.toContain(
      "採用",
    );
    expect(
      screen.getByRole("radio", { name: "候補 2・出来た・採用" }),
    ).toBeTruthy();
    expect(container.textContent).not.toContain("使う候補");
  });

  it("keeps the same operations in the foot, whether a take is in the making or not", async () => {
    const names = async (one: Job, info: Info = INFO) => {
      const container = await opened(one, info);
      const actions = Array.from(
        container.querySelectorAll<HTMLElement>(".foot .actions > *"),
      );
      const said = actions.map((action) => action.getAttribute("aria-label"));
      cleanup();
      return said;
    };
    const video = [
      "止める",
      "ラベルを移す",
      "コマを切り出す",
      "続きを作成",
      "同じ内容でもう一度作る",
      "直して作る",
      "消す",
    ];
    expect(await names(job("video", "a", [take(1, "done")]))).toEqual(video);
    expect(await names(job("video", "a", [take(1, "generating")]))).toEqual(
      video,
    );
    expect(
      await names(job("video", "a", [take(1, "done"), take(2, "queued")])),
    ).toEqual(video);
    const still = [
      "止める",
      "ラベルを移す",
      "次に使う",
      "保存する",
      "調整テンプレートとして保存",
      "同じ内容でもう一度作る",
      "直して作る",
      "消す",
    ];
    expect(await names(job("still", "a", [take(1, "done")]))).toEqual(still);
    expect(await names(job("still", "a", [take(1, "failed")]))).toEqual(still);
    // a desk of two video models: another model, right of the same once more, on every card
    const two = [...video.slice(0, 5), "別のモデルで作る", ...video.slice(5)];
    expect(await names(job("video", "a", [take(1, "done")]), TWO)).toEqual(two);
    expect(
      await names(job("video", "a", [take(1, "done"), take(2, "queued")]), TWO),
    ).toEqual(two);
    // none for a still: the desk offers no image model
    expect(await names(job("still", "a", [take(1, "done")]), TWO)).toEqual(
      still,
    );
  });
});

describe("the video of an open card", () => {
  afterEach(cleanup);

  /** Says where `video` stands, as a browser that read its file does. */
  function stands(
    video: HTMLVideoElement,
    state: { paused: boolean; currentTime: number; duration: number },
  ) {
    for (const [name, value] of Object.entries(state)) {
      Object.defineProperty(video, name, {
        value,
        configurable: true,
        writable: true,
      });
    }
  }

  it("is not looped: played once, it stops at its last frame", async () => {
    const { container } = card(
      job("video", "猫が窓の外を見る", [take(1, "done")]),
    );
    await fireEvent.click(row(container));
    const video = container.querySelector("video")!;
    expect(video.getAttribute("controls")).not.toBeNull();
    expect(video.hasAttribute("loop")).toBe(false);
    expect(video.loop).toBe(false);
  });

  it("plays from its start once more, when it has ended, as the take on show is pressed", async () => {
    const { container } = card(
      job("video", "りんごが転がる", [take(1, "done"), take(2, "done")]),
    );
    await fireEvent.click(row(container));
    const video = container.querySelector("video")!;
    const onShow = screen.getByRole("radio", { name: "候補 1・出来た・採用" });
    expect(onShow).toHaveProperty("checked", true);
    // at its end the browser leaves it paused there
    stands(video, { paused: true, currentTime: 5, duration: 5 });
    await fireEvent(video, new Event("ended"));
    await fireEvent.click(onShow);
    expect(video.currentTime).toBe(0);
    expect(video.paused).toBe(false);
    // while it plays, a press goes on playing where it is
    video.currentTime = 2;
    await fireEvent.click(onShow);
    expect(video.currentTime).toBe(2);
  });
});
