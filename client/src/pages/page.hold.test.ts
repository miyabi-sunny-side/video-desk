// The queue is held and let go from the header, and who holds it is told in one line under
// it: in jsdom, on the stand-in for the desk. What the desk does while it is held (the take
// under way, the GPU, the order of the queue) is tests/desk.rs's.
import {
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { fakeDesk, type Desk } from "../testing/desk";
import { click, order, poll, ready, tab } from "../testing/page";

let desk: Desk;

beforeEach(() => {
  // the clock of the page stands still until a test moves it; what a test waits for (setTimeout) runs
  vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "Date"] });
  desk = fakeDesk();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  expect(desk.strays, "the page asked only what the desk answers").toEqual([]);
});

const notice = () => screen.queryByRole("region", { name: "列の待たせ" });
/** The button of the header that holds the queue, or lets it go. */
const toggle = (name: "待たせる" | "再開") =>
  within(screen.getByRole("banner")).getByRole("button", { name });
/** What was asked of `/api/hold` with `method`. */
const asked = (method: string) =>
  desk.asked.filter(
    (one) => one.method === method && one.path.startsWith("/api/hold"),
  );

/** Lets the page read the list again, as it does while nothing is under way: every fourth poll. */
async function readAgain() {
  for (let n = 0; n < 4; n += 1) {
    await poll();
  }
}

it("待たせる holds the queue, and the notice says so until 再開 lets it go", async () => {
  await ready(desk);
  await waitFor(() => expect(toggle("待たせる")).toBeTruthy());
  expect(notice(), "nothing is told while the queue is not held").toBeNull();

  await click(toggle("待たせる"));
  expect(asked("PUT").map((one) => one.body)).toEqual([
    { by: "画面", reason: "画面から", minutes: null },
  ]);
  await waitFor(() => expect(notice()).not.toBeNull());
  expect(notice()!.textContent).toContain("列を待たせています");
  expect(notice()!.textContent).toContain("画面「画面から」再開を押すまで");
  expect(
    document.activeElement,
    "the button of the header turned to 再開, and kept the focus",
  ).toBe(toggle("再開"));

  await click(within(notice()!).getByRole("button", { name: "再開" }));
  expect(asked("DELETE").map((one) => one.path)).toEqual(["/api/hold"]);
  await waitFor(() => expect(notice()).toBeNull());
  await waitFor(() =>
    expect(document.activeElement, "the focus goes to the header").toBe(
      toggle("待たせる"),
    ),
  );
  expect(desk.holds).toEqual([]);
});

it("an agent's hold is told with who holds the queue, what for and until when, under every tab", async () => {
  desk.label("解説");
  await ready(desk);
  const job = await order(desk, "猫が振り向く");
  desk.becomes(job.id, "generating");
  desk.holdBy("render", "描画の確認", 30);
  await poll();
  await waitFor(() => expect(notice()).not.toBeNull());
  expect(notice()!.textContent).toContain(
    "render「描画の確認」あと 30 分で再開",
  );
  expect(notice()!.textContent).toContain("今の 1 本は最後まで作ります");
  expect(toggle("再開")).toBeTruthy();

  // the time left goes down as it goes by; the take is made
  vi.setSystemTime(Date.now() + 10 * 60 * 1000);
  desk.becomes(job.id, "done");
  await poll();
  await waitFor(() =>
    expect(notice()!.textContent).toContain("あと 20 分で再開"),
  );
  expect(notice()!.textContent).not.toContain("今の 1 本");

  // the page holds it too: both are told, in the order they began
  await click(toggle("再開"));
  await waitFor(() => expect(notice()).toBeNull());
  desk.holdBy("render", "描画の確認", 30);
  await readAgain();
  await waitFor(() => expect(notice()).not.toBeNull());
  await click(toggle("再開"));
  await waitFor(() => expect(notice()).toBeNull());

  desk.holdBy("render", "描画の確認", 30);
  desk.holdBy("確認", "画面の確かめ", null);
  await fireEvent.click(tab("解説"));
  await readAgain();
  await waitFor(() => expect(notice()).not.toBeNull());
  const told = [...notice()!.querySelectorAll(".hold-text > span")].map(
    (one) => one.textContent,
  );
  expect(told).toEqual([
    "列を待たせています",
    "render「描画の確認」あと 30 分で再開",
    "確認「画面の確かめ」再開を押すまで",
  ]);
});

it("a hold that is lifted elsewhere leaves the page, and one that cannot be put says why", async () => {
  desk.holdBy("render", "描画の確認", 30);
  await ready(desk);
  await waitFor(() => expect(notice()).not.toBeNull());
  desk.holds.splice(0);
  await readAgain();
  await waitFor(() => expect(notice()).toBeNull());
  expect(toggle("待たせる")).toBeTruthy();

  desk.fails("PUT /api/hold");
  await click(toggle("待たせる"));
  const problem = await screen.findByRole("alert");
  expect(problem.textContent).toContain("待たせられませんでした");
  expect(notice()).toBeNull();
  desk.mends("PUT /api/hold");
  await click(toggle("待たせる"));
  await waitFor(() => expect(notice()).not.toBeNull());
  expect(screen.queryByRole("alert")).toBeNull();
});
