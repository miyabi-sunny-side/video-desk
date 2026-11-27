// The templates a label keeps of its stills: kept from the card of a still that came out well,
// and tidied in a window the header's menu opens. In jsdom, on the stand-in for the desk; what
// the desk takes from a take, and where it keeps it (the R18 zone), is tests/desk.rs's.
import {
  fireEvent,
  cleanup,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import type { Job, Picture } from "../lib/api";
import { fakeDesk, type Desk } from "../testing/desk";
import {
  cardOf,
  cards,
  click,
  closed,
  dialog,
  drop,
  fill,
  focusOn,
  paste,
  pickKind,
  png,
  press,
  ready,
  stockTab,
  tab,
  unfold,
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

const SAVE = "調整テンプレートとして保存";
const TIDY = "調整テンプレートを整理";

const picture = (file: string): Picture => ({ file, width: 64, height: 36 });
/** A still of one step that changes a picture, with two reference pictures, in `state`. */
function changed(words: string, state = "still", fields: Partial<Job> = {}) {
  const one = desk.has(words, state, fields);
  one.pictures = {
    ...one.pictures,
    base: picture("base.png"),
    refs: [picture("ref1.png"), picture("ref2.png")],
  };
  return one;
}
/** The card of job `job`. */
const cardFor = (job: Job) => document.getElementById(`job-${job.id}`)!;
const saveOf = (card: HTMLElement) =>
  within(card).getByRole("button", { name: SAVE });
/** What the page asked of the templates of label `label`, by method, the rest of the path and body. */
const changes = (label: string) =>
  desk.asked
    .filter((one) => one.path.startsWith(`/api/labels/${label}/templates`))
    .filter((one) => one.method !== "GET")
    .map((one) => [
      one.method,
      one.path.split("/").slice(5).join("/"),
      one.body,
    ]);
/** Opens the page, and waits until the list holds its `n` jobs. */
async function listing(n: number) {
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(n));
}
/** Opens the window that tidies the templates from the header's menu. */
async function tidy() {
  await click(screen.getByRole("button", { name: "メニュー" }));
  await click(screen.getByRole("button", { name: "調整テンプレート" }));
  return dialog(TIDY);
}

it("a still's card keeps the take on show as a template where it changed a picture in one step and was made; else the button keeps its place and says why", async () => {
  const made = changed("猫を白くする");
  const words = desk.has("猫を描く", "still");
  const steps = changed("影を消す", "still-steps");
  const failed = changed("猫を黒くする", "still-failed");
  desk.has("猫が歩く");
  await listing(5);
  const button = async (job: Job) => {
    await unfold(cardFor(job));
    return saveOf(cardFor(job));
  };
  expect((await button(made)).hasAttribute("disabled")).toBe(false);
  for (const [job, why] of [
    [words, "元画像のある静止画で使えます"],
    [steps, "段が 1 つの静止画で使えます"],
    [failed, "出来た候補で使えます"],
  ] as const) {
    const one = await button(job);
    expect(one.hasAttribute("disabled"), job.instruction).toBe(true);
    expect(one.title).toBe(`${SAVE}（${why}）`);
  }
  // a video has neither this nor the panel that changed its last frame with phrases
  await unfold(cardOf("猫が歩く"));
  const video = cardOf("猫が歩く");
  expect(within(video).queryByRole("button", { name: SAVE })).toBeNull();
  expect(
    within(video).queryByRole("button", { name: /最後のコマを加工/ }),
  ).toBeNull();
});

it("the window that keeps a take starts with its words, model, prompt and pictures, says why the desk refused, and gives the focus back once it is kept", async () => {
  const job = changed("背景を白にして猫を少し大きくする");
  desk.keeps("default", {
    name: "背景を白にして猫を少し大きくする".slice(0, 24),
  });
  await listing(1);
  const card = cardOf("背景を白にして猫を少し大きくする");
  await unfold(card);
  await click(saveOf(card));
  const window = dialog(SAVE);
  const name = within(window).getByRole<HTMLInputElement>("textbox", {
    name: "名前",
  });
  await focusOn(() => name);
  expect(name.value).toBe("背景を白にして猫を少し大きくする".slice(0, 24));
  const model = within(window).getByRole<HTMLSelectElement>("combobox", {
    name: "モデル",
  });
  expect(model.value).toBe(job.takes[0].image_model!.name);
  const prompt = within(window).getByRole<HTMLTextAreaElement>("textbox", {
    name: "prompt",
  });
  expect(prompt.value).toBe(job.takes[0].prompt);
  expect(
    within(window)
      .getAllByRole("img")
      .map((one) => [one.getAttribute("alt"), one.getAttribute("src")]),
  ).toEqual([
    ["設定画 2", `/api/jobs/${job.id}/pictures/ref1.thumb.jpg`],
    ["設定画 3", `/api/jobs/${job.id}/pictures/ref2.thumb.jpg`],
  ]);

  // a name another template has: the window says so, and stays
  await click(within(window).getByRole("button", { name: "保存" }));
  await waitFor(() =>
    expect(within(window).getByRole("alert").textContent).toBe(
      "同じ名前の調整テンプレートが在ります",
    ),
  );
  await fill(name, "白い背景");
  await click(within(window).getByRole("button", { name: "保存" }));
  await closed(SAVE);
  await focusOn(() => saveOf(cardOf("背景を白にして猫を少し大きくする")));
  // what was not changed is the desk's to take from the take
  expect(changes("default").at(-1)).toEqual([
    "POST",
    "",
    { job: job.id, take: 1, name: "白い背景" },
  ]);

  // a prompt and a model changed in the window are sent
  await click(saveOf(card));
  const again = dialog(SAVE);
  await fill(within(again).getByRole("textbox", { name: "名前" }), "灰色");
  await fill(
    within(again).getByRole("textbox", { name: "prompt" }),
    "Make the background grey.",
  );
  await fireEvent.change(
    within(again).getByRole("combobox", { name: "モデル" }),
    { target: { value: "画像 Q" } },
  );
  await click(within(again).getByRole("button", { name: "保存" }));
  await closed(SAVE);
  expect(changes("default").at(-1)).toEqual([
    "POST",
    "",
    {
      job: job.id,
      take: 1,
      name: "灰色",
      prompt: "Make the background grey.",
      model: "画像 Q",
    },
  ]);
  expect(desk.templates.get("default")!.map((one) => one.name)).toEqual([
    "背景を白にして猫を少し大きくする".slice(0, 24),
    "白い背景",
    "灰色",
  ]);
});

it("the window that tidies the templates changes them, puts them in order, and removes one once it is made sure of", async () => {
  desk.keeps(
    "default",
    { name: "白", prompt: "Make the background white." },
    { name: "線", refs: [picture("ref1.png")] },
    { name: "影", model: "画像 X", offered: false },
  );
  await ready(desk);
  const [white, lines, shadow] = desk.templates.get("default")!;
  const window = await tidy();
  // the picture of a template is its own, and a model no longer offered is told so
  expect(
    within(window)
      .getByRole("button", { name: "設定画 2" })
      .querySelector("img")!
      .getAttribute("src"),
  ).toBe(`/api/labels/default/templates/${lines.id}/pictures/ref1.thumb.jpg`);
  const gone = within(window).getByRole<HTMLSelectElement>("combobox", {
    name: "3 番目のモデル",
  });
  expect(gone.selectedOptions[0].textContent).toBe(
    "画像 X（今は選べないモデル）",
  );

  const name = within(window).getByRole("textbox", { name: "2 番目の名前" });
  await fill(name, "線を太く");
  await fireEvent.change(name);
  const prompt = within(window).getByRole("textbox", {
    name: "1 番目の prompt",
  });
  await fill(prompt, "Make the background grey.");
  await fireEvent.change(prompt);
  await fireEvent.change(gone, { target: { value: "画像 B" } });
  await click(within(window).getByRole("button", { name: "1 番目を下へ" }));
  await waitFor(() =>
    expect(
      within(window).getByRole<HTMLTextAreaElement>("textbox", {
        name: "1 番目の名前",
      }).value,
    ).toBe("線を太く"),
  );
  await focusOn(() =>
    within(window).getByRole("button", { name: "2 番目を下へ" }),
  );

  // removing is made sure of: やめる keeps it
  await click(within(window).getByRole("button", { name: "3 番目を消す" }));
  const sure = dialog("調整テンプレートを消す");
  expect(sure.textContent).toContain("「影」を消します");
  await focusOn(() => within(sure).getByRole("button", { name: "やめる" }));
  await press("Escape");
  await closed("調整テンプレートを消す");
  await focusOn(() =>
    within(window).getByRole("button", { name: "3 番目を消す" }),
  );
  expect(screen.getByRole("dialog", { name: TIDY })).toBe(window);
  await click(within(window).getByRole("button", { name: "3 番目を消す" }));
  await click(
    within(dialog("調整テンプレートを消す")).getByRole("button", {
      name: "消す",
    }),
  );
  await waitFor(() =>
    expect(
      within(window).queryByRole("textbox", { name: "3 番目の名前" }),
    ).toBeNull(),
  );
  await focusOn(() =>
    within(window).getByRole("button", { name: "2 番目を消す" }),
  );
  expect(changes("default")).toEqual([
    ["PATCH", lines.id, { name: "線を太く" }],
    ["PATCH", white.id, { prompt: "Make the background grey." }],
    ["PATCH", shadow.id, { model: "画像 B" }],
    ["PUT", "order", { templates: [lines.id, white.id, shadow.id] }],
    ["DELETE", shadow.id, undefined],
  ]);
  await press("Escape");
  await closed(TIDY);
  await focusOn(() => screen.getByRole("button", { name: "メニュー" }));
});

/** The pictures of the template at `n` (from 1) in the window that tidies them, by the numbers the prompt calls them by. */
const numbers = (window: HTMLElement, n = 1) =>
  within(within(window).getByRole("list", { name: `${n} 番目の設定画` }))
    .queryAllByRole("button", { name: /^設定画 \d+$/ })
    .map((one) => one.getAttribute("aria-label"));
/** The files of the pictures of template `id` of the default label, in their order. */
const filesOf = (id: string) =>
  desk.templates
    .get("default")!
    .find((one) => one.id === id)!
    .refs.map((one) => one.file);
/** What was sent as the pictures of the last request that added some. */
const sentPictures = () =>
  (
    desk.asked.filter((one) => one.path.endsWith("/pictures")).at(-1)!
      .body as FormData
  )
    .getAll("ref")
    .map((one) => (typeof one === "string" ? one : one.name));

it("the window that tidies the templates adds pictures to one from the picture window and from files, puts them in order and takes one out, each shown with the number the prompt calls it by", async () => {
  desk.keeps("default", {
    name: "線",
    refs: [picture("ref1.png"), picture("ref2.png")],
  });
  await ready(desk);
  const [lines] = desk.templates.get("default")!;
  const window = await tidy();
  expect(numbers(window)).toEqual(["設定画 2", "設定画 3"]);
  const add = () =>
    within(window).getByRole<HTMLButtonElement>("button", {
      name: "1 番目に設定画を足す",
    });

  // from the depot, in the picture window
  await click(add());
  const picker = dialog("設定画を足す");
  await click(stockTab(picker, "depot"));
  await click(await within(picker).findByRole("button", { name: "執務室" }));
  await click(within(picker).getByRole("button", { name: "1 枚を入れる" }));
  await closed("設定画を足す");
  await waitFor(() => expect(numbers(window)).toHaveLength(3));
  const office = desk.pictures.find((one) => one.title === "執務室")!;
  expect(sentPictures()).toEqual([`depot:${office.source}/${office.path}`]);
  await focusOn(add);

  // from files, through the picture window
  await click(add());
  await click(
    within(dialog("設定画を足す")).getByRole("button", {
      name: "ファイルから",
    }),
  );
  const input =
    screen.getByLabelText<HTMLInputElement>(
      "調整テンプレートの設定画のファイル",
    );
  Object.defineProperty(input, "files", {
    value: [png("hat.png"), png("scarf.png")],
    configurable: true,
  });
  await fireEvent.change(input);
  await closed("設定画を足す");
  await waitFor(() => expect(numbers(window)).toHaveLength(5));
  expect(sentPictures()).toEqual(["hat.png", "scarf.png"]);
  expect(numbers(window)).toEqual([
    "設定画 2",
    "設定画 3",
    "設定画 4",
    "設定画 5",
    "設定画 6",
  ]);

  // put in order with the arrow keys: the focus goes along
  const [first, second, ...rest] = filesOf(lines.id);
  within(window).getByRole("button", { name: "設定画 2" }).focus();
  await press("ArrowRight");
  await waitFor(() =>
    expect(filesOf(lines.id)).toEqual([second, first, ...rest]),
  );
  await focusOn(() => within(window).getByRole("button", { name: "設定画 3" }));
  expect(
    within(window)
      .getByRole("button", { name: "設定画 3" })
      .querySelector("img")!
      .getAttribute("src"),
  ).toBe(
    `/api/labels/default/templates/${lines.id}/pictures/${first.replace(".png", ".thumb.jpg")}`,
  );

  // taken out: the focus goes to the one that took its place, or to the button that adds
  await click(within(window).getByRole("button", { name: "設定画 3を外す" }));
  await waitFor(() => expect(numbers(window)).toHaveLength(4));
  expect(filesOf(lines.id)).toEqual([second, ...rest]);
  await focusOn(() =>
    within(window).getByRole("button", { name: "設定画 3を外す" }),
  );
  await click(within(window).getByRole("button", { name: "設定画 5を外す" }));
  await waitFor(() => expect(numbers(window)).toHaveLength(3));
  await focusOn(add);
  expect(changes("default").map(([method, path]) => [method, path])).toEqual([
    ["POST", `${lines.id}/pictures`],
    ["POST", `${lines.id}/pictures`],
    ["PUT", `${lines.id}/pictures/order`],
    ["DELETE", `${lines.id}/pictures/${first}`],
    ["DELETE", `${lines.id}/pictures/${rest.at(-1)}`],
  ]);
});

it("a template takes pictures up to the most a still takes, dropped or pasted, and its pictures are added, moved and taken out with the keyboard alone", async () => {
  const six = Array.from({ length: 6 }, (_, n) => `ref${n + 1}.png`);
  desk.keeps("default", { name: "線", refs: six.map(picture) });
  await ready(desk);
  const [lines] = desk.templates.get("default")!;
  const window = await tidy();
  const add = () =>
    within(window).getByRole<HTMLButtonElement>("button", {
      name: "1 番目に設定画を足す",
    });
  expect(add().disabled).toBe(false);
  // two dropped where one more goes in: the first of them
  drop(within(window).getByRole("list", { name: "1 番目の設定画" }), [
    png("hat.png"),
    png("scarf.png"),
  ]);
  await waitFor(() => expect(numbers(window)).toHaveLength(7));
  expect(sentPictures()).toEqual(["hat.png"]);
  expect(add().disabled).toBe(true);
  expect(add().title).toContain("元画像と合わせて 8 枚まで");

  // with the keyboard: a picture moved to the left, one taken out, and one pasted in
  const hat = filesOf(lines.id)[6];
  within(window).getByRole("button", { name: "設定画 8" }).focus();
  await press("ArrowLeft");
  await waitFor(() => expect(filesOf(lines.id)[5]).toBe(hat));
  await focusOn(() => within(window).getByRole("button", { name: "設定画 7" }));
  await press("Tab");
  await focusOn(() =>
    within(window).getByRole("button", { name: "設定画 7を外す" }),
  );
  await press("Enter");
  await waitFor(() => expect(numbers(window)).toHaveLength(6));
  expect(filesOf(lines.id)).not.toContain(hat);
  await focusOn(() =>
    within(window).getByRole("button", { name: "設定画 7を外す" }),
  );
  await press("Tab");
  await focusOn(add);
  expect(paste([png("cap.png")])).toBe(true);
  await waitFor(() => expect(numbers(window)).toHaveLength(7));
  expect(sentPictures()).toEqual(["cap.png"]);
  await focusOn(() => within(window).getByRole("button", { name: "設定画 8" }));
  expect(filesOf(lines.id)).toEqual([
    ...six,
    expect.stringMatching(/^ref-\d+\.png$/),
  ]);
});

it("the window shows the templates of the open tab's label, and how one is kept where there are none", async () => {
  desk.keeps("default", { name: "白" });
  const night = desk.label("別室", true);
  desk.keeps(night.id, { name: "線" });
  const other = desk.label("空", false);
  await ready(desk);
  const names = (window: HTMLElement) =>
    within(window)
      .queryAllByRole<HTMLTextAreaElement>("textbox", { name: /の名前$/ })
      .map((one) => one.value);
  expect(names(await tidy())).toEqual(["白"]);
  await press("Escape");
  await click(tab("別室 R18"));
  await waitFor(async () => {
    expect(names(await tidy())).toEqual(["線"]);
  });
  await press("Escape");
  await click(tab("空"));
  await waitFor(async () => {
    const window = await tidy();
    expect(window.textContent).toContain(
      "出来た静止画の札の「調整テンプレートとして保存」で足せます",
    );
  });
  expect(
    desk.asked
      .filter((one) => one.path.endsWith("/templates"))
      .map((one) => one.path),
  ).toEqual([
    "/api/labels/default/templates",
    `/api/labels/${night.id}/templates`,
    `/api/labels/${other.id}/templates`,
  ]);
});

it("a still's form has the picture it changes first, and rows without phrases; a video's form has its pictures first too, and its words no button of their own", async () => {
  await ready(desk);
  const order = () =>
    [
      ...document.querySelectorAll<HTMLElement>(
        "form.order textarea, form.order [role='group']",
      ),
    ].map(
      (one) => one.getAttribute("aria-label") ?? one.getAttribute("name") ?? "",
    );
  expect(order().slice(0, 5)).toEqual([
    "開始画",
    "終了画",
    "設定画",
    "設定",
    "タイムライン",
  ]);
  expect(screen.queryAllByRole("button", { name: /設定画を足す$/ })).toEqual(
    [],
  );
  await pickKind("静止画");
  expect(order().slice(0, 2)).toEqual(["元画像", "どんな絵にするか"]);
  expect(screen.queryByRole("button", { name: /頻出命令/ })).toBeNull();
});

it("a take is kept and the templates are tidied with the keyboard alone", async () => {
  const job = changed("猫を白くする");
  await listing(1);
  await unfold(cardOf("猫を白くする"));
  saveOf(cardOf("猫を白くする")).focus();
  await press("Enter");
  const window = dialog(SAVE);
  const name = within(window).getByRole("textbox", { name: "名前" });
  await focusOn(() => name);
  await press("Tab");
  await press("Tab");
  await press("Tab");
  await focusOn(() => within(window).getByRole("button", { name: "保存" }));
  await press("Enter");
  await closed(SAVE);
  await focusOn(() => saveOf(cardOf("猫を白くする")));
  expect(changes("default")).toEqual([
    ["POST", "", { job: job.id, take: 1, name: "猫を白くする" }],
  ]);

  screen.getByRole("button", { name: "メニュー" }).focus();
  await press("Enter");
  await focusOn(() => screen.getByRole("button", { name: "メニュー" }));
  await press("Tab");
  await focusOn(() => screen.getByRole("button", { name: "調整テンプレート" }));
  await press("Enter");
  const tidying = dialog(TIDY);
  await focusOn(() => tidying);
  await press("Tab");
  await press("Tab");
  await focusOn(() =>
    within(tidying).getByRole("textbox", { name: "1 番目の名前" }),
  );
});
