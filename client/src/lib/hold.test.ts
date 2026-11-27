// @vitest-environment node
import { describe, expect, it } from "vitest";

import type { Hold, Holding } from "./api";
import { holders, untilText } from "./hold";

const NOW = 1_800_000_000;

const hold = (by: string, until: number | null): Hold => ({
  by,
  reason: `${by} の確認`,
  since_unix: NOW - 60,
  until_unix: until,
});

describe("untilText", () => {
  it("says when a hold runs out, in whole minutes rounded up", () => {
    expect(untilText(NOW + 30 * 60, NOW)).toBe("あと 30 分で再開");
    expect(untilText(NOW + 29 * 60 + 1, NOW)).toBe("あと 30 分で再開");
    expect(untilText(NOW + 1, NOW)).toBe("あと 1 分で再開");
  });

  it("says that one that ran out ends soon, as the desk takes it out", () => {
    expect(untilText(NOW, NOW)).toBe("まもなく再開");
    expect(untilText(NOW - 5, NOW)).toBe("まもなく再開");
  });

  it("says that one without an end lasts until 再開 is pressed", () => {
    expect(untilText(null, NOW)).toBe("再開を押すまで");
  });
});

describe("holders", () => {
  it("names each who holds the queue, what for, and until when, in their order", () => {
    const holding: Holding = {
      held: true,
      holds: [hold("render", NOW + 90), hold("画面", null)],
      making: 1,
      queued: 2,
      idle: false,
    };
    expect(holders(holding, NOW)).toEqual([
      { by: "render", reason: "render の確認", until: "あと 2 分で再開" },
      { by: "画面", reason: "画面 の確認", until: "再開を押すまで" },
    ]);
  });

  it("names nobody while the queue is not held", () => {
    expect(
      holders(
        { held: false, holds: [], making: 0, queued: 0, idle: true },
        NOW,
      ),
    ).toEqual([]);
  });
});
