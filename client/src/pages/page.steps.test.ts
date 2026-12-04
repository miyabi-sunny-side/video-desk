// A still ordered in steps: the rows of the form, one thing to do in each with its own
// reference pictures, and the card of such a still. In jsdom, on the stand-in for the desk;
// what the desk makes of the steps (the LLM, one graph, the pictures on the way) is
// tests/desk.rs's.
import {
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { fakeDesk, sample, type Desk } from "../testing/desk";
import {
  addRef,
  chooseFiles,
  fill,
  jobMenuAct,
  make,
  made,
  orders,
  pickKind,
  png,
  press,
  ready,
  refsInto,
  rowPictures,
  rowTexts,
  rowWords,
  send,
  toWorkbench,
  unfold,
  words,
} from "../testing/page";

let desk: Desk;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "Date"] });
  desk = fakeDesk();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  expect(desk.strays, "the page asked only what the desk answers").toEqual([]);
});

/** The fields of an order that tell its rows, in their order: the words and the pictures by the names of their files. */
const rowsOf = (form: FormData) =>
  [...form.entries()]
    .filter(([name]) => ["instruction", "step", "ref"].includes(name))
    .map(([name, value]) => [
      name,
      value instanceof File ? value.name : String(value),
    ]);
/** The grip of row `n` (from 1). */
const gripOf = (n: number) =>
  screen.getByRole("button", { name: `${n} 行目を動かす` });

/** Writes three rows, the second with a reference picture of its own. */
async function threeRows() {
  await ready(desk);
  await pickKind("静止画");
  await fill(rowWords(1), "猫の毛を白くする");
  await fill(rowWords(2), "帽子をかぶせる");
  await refsInto(2, [png("hat.png")]);
  await fill(rowWords(3), "背景を夜にする");
}

it("the card of a still of steps shows every step, and the pictures its take made on the way", async () => {
  const job = desk.has("猫の毛を白くする", "still-steps");
  await ready(desk);
  await waitFor(() =>
    expect(document.getElementById(`job-${job.id}`)).toBeTruthy(),
  );
  const card = document.getElementById(`job-${job.id}`)!;
  const words = () => card.querySelector(".words")!;
  expect(words().textContent).toMatch(/^猫の毛を白くする\s*（ほか 2 段）$/);
  const panel = await unfold(card);
  expect(
    [...panel.querySelectorAll(".steps li")].map((one) => one.textContent),
  ).toEqual(["猫の毛を白くする", "帽子をかぶせる", "背景を夜にする"]);
  await fireEvent.click(within(panel).getByText("詳しく"));
  const pictures = within(panel).getAllByRole("img", {
    name: /行目で出来た絵$/,
  });
  expect(pictures.map((one) => one.getAttribute("alt"))).toEqual([
    "1 行目で出来た絵",
    "2 行目で出来た絵",
  ]);
  expect(pictures[1].closest("a")?.getAttribute("href")).toBe(
    `/api/jobs/${job.id}/takes/1/midway/2`,
  );
  expect(pictures[1].closest("a")?.getAttribute("target")).toBe("_blank");
  expect(panel.querySelectorAll("pre")).toHaveLength(3);
});
