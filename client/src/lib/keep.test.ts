// @vitest-environment node
import { describe, expect, it } from "vitest";

import { keeper } from "./keep";

/** A server that answers when the test says so: every request waits in `asked`. */
function server<V>() {
  const asked: {
    key: string;
    value: V;
    answer: () => void;
    fail: () => void;
  }[] = [];
  const send = (key: string, value: V) =>
    new Promise<void>((resolve, reject) => {
      asked.push({
        key,
        value,
        answer: resolve,
        fail: () => reject(new Error("down")),
      });
    });
  return { asked, send };
}

/** Lets what waits on an answer go on. */
const turn = () => new Promise((resolve) => setTimeout(resolve));

describe("keeper", () => {
  it("sends one change at a time, in the order they were made", async () => {
    const { asked, send } = server<number>();
    const settled: [string, number, boolean][] = [];
    const kept = keeper(send, (key, value, ok) => {
      settled.push([key, value, ok]);
    });
    expect(kept.waiting("a")).toBeUndefined();
    kept.put("a", 1);
    kept.put("b", 2);
    expect(asked.map((request) => request.key)).toEqual(["a"]);
    expect([kept.waiting("a"), kept.waiting("b")]).toEqual([1, 2]);

    asked[0].answer();
    await turn();
    expect(asked.map((request) => request.key)).toEqual(["a", "b"]);
    expect(kept.waiting("a"), "kept: it waits no more").toBeUndefined();
    expect(kept.waiting("b")).toBe(2);
    expect(settled).toEqual([["a", 1, true]]);

    asked[1].answer();
    await turn();
    expect(settled).toEqual([
      ["a", 1, true],
      ["b", 2, true],
    ]);
    expect(kept.waiting("b")).toBeUndefined();
  });

  it("sends only the newest change of a thing that changed again meanwhile", async () => {
    const { asked, send } = server<number>();
    const settled: [string, number, boolean][] = [];
    const kept = keeper(send, (key, value, ok) => {
      settled.push([key, value, ok]);
    });
    kept.put("a", 1);
    kept.put("a", 2);
    kept.put("a", 3);
    // the first one is on its way already, and fails: that is not what was asked for last
    asked[0].fail();
    await turn();
    expect(settled).toEqual([]);
    expect(asked.map((request) => request.value)).toEqual([1, 3]);
    expect(kept.waiting("a"), "the newest one").toBe(3);
    asked[1].answer();
    await turn();
    expect(settled).toEqual([["a", 3, true]]);
    expect(kept.waiting("a")).toBeUndefined();
  });

  it("does not send again what was taken back and asked for once more", async () => {
    const { asked, send } = server<boolean>();
    const settled: [string, boolean, boolean][] = [];
    const kept = keeper(send, (key, value, ok) => {
      settled.push([key, value, ok]);
    });
    kept.put("a", false);
    kept.put("a", true);
    kept.put("a", false);
    asked[0].answer();
    await turn();
    expect(asked).toHaveLength(1);
    expect(settled).toEqual([["a", false, true]]);
  });

  it("tells when the server did not keep a change, and goes on with the next", async () => {
    const { asked, send } = server<number>();
    const settled: [string, number, boolean][] = [];
    const kept = keeper(send, (key, value, ok) => {
      settled.push([key, value, ok]);
    });
    kept.put("a", 1);
    kept.put("b", 2);
    asked[0].fail();
    await turn();
    expect(settled).toEqual([["a", 1, false]]);
    expect(kept.waiting("a"), "given up: what the server has counts").toBe(
      undefined,
    );
    asked[1].answer();
    await turn();
    expect(settled).toEqual([
      ["a", 1, false],
      ["b", 2, true],
    ]);
  });

  it("waits for what follows a change before it sends the next", async () => {
    const { asked, send } = server<number>();
    let follow = () => {};
    const kept = keeper(
      send,
      () => new Promise<void>((resolve) => (follow = resolve)),
    );
    kept.put("a", 1);
    kept.put("b", 2);
    asked[0].answer();
    await turn();
    expect(asked).toHaveLength(1);
    follow();
    await turn();
    expect(asked).toHaveLength(2);
    // a change made after everything was kept starts the sending again
    asked[1].answer();
    await turn();
    follow();
    await turn();
    expect(kept.waiting("b")).toBeUndefined();
    kept.put("c", 3);
    expect(asked.map((request) => request.key)).toEqual(["a", "b", "c"]);
  });
});
