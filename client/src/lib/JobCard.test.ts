import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";

import type { Job, Kind, Phase, Take } from "./api";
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

/** Draws the card of `one` in the list, folded as every card begins. */
function card(one: Job) {
  return render(JobCard, {
    props: {
      job: one,
      now: NOW,
      usual: null,
      fps: 24,
      number: null,
      grip: {},
      ordering: "video",
      onframe: () => {},
      onuse: () => {},
      onagain: () => {},
      onedit: () => {},
      oncancel: () => {},
      ondelete: () => {},
      onchoose: async () => {},
      onmove: () => {},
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
