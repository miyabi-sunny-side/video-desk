// The form of the page: its pictures (from files, from the depot, cut out of a video), a job
// put back into it, its models and its keys. In jsdom, on the stand-in for the desk. What the
// desk does with what it is sent (the LLM, ComfyUI, the pictures it keeps) is tests/desk.rs's.
import {
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { fakeDesk, type Desk } from "../testing/desk";
import {
  cardOf,
  cards,
  chooseFiles,
  click,
  closed,
  dialog,
  fill,
  fire,
  made,
  make,
  media,
  model,
  order,
  orders,
  pencil,
  pickKind,
  png,
  poll,
  press,
  ready,
  send,
  slot,
  standing,
  stillWords,
  stockTab,
  tab,
  takePill,
  unfold,
  setting,
  words,
} from "../testing/page";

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

/** What `element` says, its white space as it reads. */
const text = (element: Element) =>
  element.textContent?.replace(/\s+/g, " ").trim();

const radio = (name: string) =>
  screen.getByRole<HTMLInputElement>("radio", { name });

/** Chooses the option of `select` that says `name`, as the browser does when it is picked. */
async function pick(select: HTMLSelectElement, name: string) {
  const option = [...select.options].find((one) => text(one) === name);
  if (!option) {
    throw new Error(`${name} is not on offer`);
  }
  option.selected = true;
  await fireEvent.change(select);
}

it("pictures are chosen from files and from the depot, and go with the order", async () => {
  await ready(desk);
  await fill(words(), "彼女が振り向く");

  await fireEvent.click(within(slot("開始画")).getByRole("button"));
  const first = dialog("開始画を選ぶ");
  expect(
    await within(first).findByRole("button", { name: "執務室" }),
  ).toBeTruthy();
  await fireEvent.click(
    within(first).getByRole("button", { name: "ファイルから" }),
  );
  await chooseFiles([png("first.png")]);
  await closed("開始画を選ぶ");
  expect(
    within(slot("開始画")).getByRole("button", { name: "開始画を替える" }),
  ).toBeTruthy();

  await fireEvent.click(within(slot("設定画")).getByRole("button"));
  const refs = dialog("設定画を選ぶ");
  await fireEvent.click(stockTab(refs, "depot"));
  await fill(within(refs).getByRole("searchbox"), "moca");
  await waitFor(() =>
    expect(within(refs).getAllByRole("listitem")).toHaveLength(1),
  );
  await fireEvent.click(within(refs).getByRole("button", { name: "執務室" }));
  await fireEvent.click(
    within(refs).getByRole("button", { name: "1 枚を入れる" }),
  );
  await waitFor(() =>
    expect(
      within(screen.getAllByRole("group", { name: "設定画" })[0]).getByRole(
        "button",
        { name: "設定画を替える" },
      ),
    ).toBeTruthy(),
  );
  // More references can be added: an empty slot follows the filled one.
  expect(screen.getAllByRole("group", { name: "設定画" })).toHaveLength(2);

  await fireEvent.click(screen.getByText("8 秒", { exact: true }));
  await fireEvent.click(screen.getByText("縦", { exact: true }));
  const job = await send(desk);
  // the order carries its pictures, its length and its shape: what the LLM and ComfyUI are
  // given of them is the desk's
  const sent = orders(desk)[0];
  expect((sent.get("first") as File).name).toBe("first.png");
  expect(sent.getAll("ref")).toEqual(["depot:threejs/office.png"]);
  expect([sent.get("seconds"), sent.get("shape")]).toEqual(["8", "tall"]);

  await made(desk, job.id);
  const card = cardOf("彼女が振り向く");
  await unfold(card);
  expect(within(card).getByAltText("開始画")).toBeTruthy();
  expect(within(card).getByAltText("設定画 1")).toBeTruthy();
  expect(card.textContent).toContain("8 秒");

  // A picture is taken off again with its own button.
  await fireEvent.click(
    within(slot("開始画")).getByRole("button", { name: "開始画を外す" }),
  );
  expect(
    within(slot("開始画")).queryByRole("button", { name: "開始画を替える" }),
  ).toBeNull();
});

it("several reference pictures go in at once, from the depot and from files", async () => {
  // as many as the desk takes: one more is left out
  const most = desk.info.max_refs;
  await ready(desk);
  await fill(words(), "彼女が執務室で振り向く");

  // Two from the depot, marked in the order they will be numbered.
  await fireEvent.click(within(slot("設定画")).getByRole("button"));
  const window = () => dialog("設定画を選ぶ");
  await fireEvent.click(stockTab(window(), "depot"));
  const put = () =>
    within(window()).getByRole<HTMLButtonElement>("button", {
      name: /枚を入れる$/,
    });
  const office = () => within(window()).getByRole("button", { name: "執務室" });
  const other = () =>
    within(window()).getByRole("button", { name: "threejs/other.png" });
  expect(put().disabled).toBe(true);
  await waitFor(() => expect(other()).toBeTruthy());
  await fireEvent.click(other());
  await fireEvent.click(office());
  expect(text(other())).toBe("1");
  expect(text(office())).toBe("2");
  await fireEvent.click(office());
  expect(office().getAttribute("aria-pressed")).toBe("false");
  await fireEvent.click(office());
  expect(text(put())).toBe("2 枚を入れる");
  await fireEvent.click(put());
  await closed("設定画を選ぶ");
  expect(slot("設定画 1")).toBeTruthy();
  expect(slot("設定画 2")).toBeTruthy();

  // One is taken off; then files are handed in, one more than fit.
  await fireEvent.click(
    within(slot("設定画 2")).getByRole("button", { name: "設定画 2を外す" }),
  );
  await fireEvent.click(
    within(screen.getAllByRole("group", { name: "設定画" }).at(-1)!).getByRole(
      "button",
    ),
  );
  await fireEvent.click(
    within(window()).getByRole("button", { name: "ファイルから" }),
  );
  // the browser's window lets several files be chosen
  expect(screen.getByLabelText<HTMLInputElement>("絵のファイル").multiple).toBe(
    true,
  );
  await chooseFiles(
    Array.from({ length: most }, (_, n) => png(`file-${n + 1}.png`)),
  );
  await waitFor(() => expect(slot(`設定画 ${most}`)).toBeTruthy());
  expect(screen.getByRole("alert").textContent).toBe(
    `設定画は ${most} 枚までです（1 枚は入れませんでした）`,
  );
  // No place is left, so no empty slot is offered.
  expect(screen.getAllByRole("group", { name: /^設定画/ })).toHaveLength(most);

  // A filled slot is replaced by one picture, not added to.
  await fireEvent.click(
    within(slot("設定画 1")).getByRole("button", { name: "設定画 1を替える" }),
  );
  expect(
    within(window()).queryByRole("button", { name: /枚を入れる$/ }),
  ).toBeNull();
  await fireEvent.click(stockTab(window(), "depot"));
  await fireEvent.click(
    await within(window()).findByRole("button", { name: "執務室" }),
  );
  await closed("設定画を選ぶ");
  expect(screen.getAllByRole("group", { name: /^設定画/ })).toHaveLength(most);

  const job = await send(desk);
  expect(screen.queryByRole("alert")).toBeNull();
  // the pictures go in their order: what the LLM is told of each is the desk's
  const refs = orders(desk)[0].getAll("ref");
  expect(refs[0]).toBe("depot:threejs/office.png");
  expect(refs.slice(1).map((one) => (one as File).name)).toEqual(
    Array.from({ length: most - 1 }, (_, n) => `file-${n + 1}.png`),
  );
  await made(desk, job.id);
  const card = cardOf("彼女が執務室で振り向く");
  await unfold(card);
  for (let n = 1; n <= most; n += 1) {
    expect(within(card).getByAltText(`設定画 ${n}`)).toBeTruthy();
  }
  // the card shows the prompt the desk wrote
  await fireEvent.click(within(card).getByText("詳しく"));
  expect(card.textContent).toContain(desk.jobs[0].prompt);
});

it("a frame of a finished video becomes the first or the last picture of the next one", async () => {
  await ready(desk);
  await fireEvent.click(screen.getByText("縦", { exact: true }));
  const first = await order(desk, "一本目");
  await made(desk, first.id);
  await fireEvent.click(screen.getByText("横", { exact: true }));

  const card = cardOf("一本目");
  await unfold(card);
  // what the browser learns of the video: a second of 24 frames, 160 by 96
  const video = card.querySelector("video")!;
  media(video, {
    duration: 1,
    currentTime: 0,
    readyState: 4,
    seeking: false,
    videoWidth: 160,
    videoHeight: 96,
  });
  fire(video, "durationchange");
  // the size each frame is drawn at, when it is cut out
  const drawn: number[][] = [];
  const toBlob = HTMLCanvasElement.prototype.toBlob;
  vi.spyOn(HTMLCanvasElement.prototype, "toBlob").mockImplementation(function (
    this: HTMLCanvasElement,
    ...given
  ) {
    drawn.push([this.width, this.height]);
    toBlob.apply(this, given);
  });
  /** Presses `name` in the row of frames, and has the video stop where it was sent. */
  const step = async (name: string) => {
    await fireEvent.click(within(cut()).getByRole("button", { name }));
    await fireEvent(video, new Event("timeupdate"));
  };

  await fireEvent.click(
    within(card).getByRole("button", { name: "コマを切り出す" }),
  );
  const cut = () => within(card).getByRole("group", { name: "コマを切り出す" });
  const at = () => within(cut()).getByRole("status", { name: "コマ" });
  await waitFor(() => expect(at().textContent).toBe("1 / 24"));
  expect(
    within(cut()).getByRole<HTMLButtonElement>("button", { name: "前のコマ" })
      .disabled,
  ).toBe(true);
  for (let n = 0; n < 3; n += 1) {
    await step("次のコマ");
  }
  expect(at().textContent).toBe("4 / 24");
  await step("前のコマ");
  expect(at().textContent).toBe("3 / 24");
  await fireEvent.click(within(cut()).getByRole("button", { name: "開始画" }));
  await waitFor(() =>
    expect(
      within(slot("開始画")).getByRole("button", { name: "開始画を替える" }),
    ).toBeTruthy(),
  );
  // The next video takes the shape of the one the frame came from.
  expect(radio("縦").checked).toBe(true);

  // The scrubber is dragged to the end; the last frame becomes the last picture.
  video.currentTime = video.duration;
  await fireEvent(video, new Event("timeupdate"));
  expect(at().textContent).toBe("24 / 24");
  expect(
    within(cut()).getByRole<HTMLButtonElement>("button", { name: "次のコマ" })
      .disabled,
  ).toBe(true);
  await fireEvent.click(within(cut()).getByRole("button", { name: "終了画" }));
  await waitFor(() =>
    expect(
      within(slot("終了画")).getByRole("button", { name: "終了画を替える" }),
    ).toBeTruthy(),
  );

  await fill(words(), "二本目");
  const second = await send(desk);
  await made(desk, second.id);
  expect(cards()).toHaveLength(2);
  // The pictures are frames of the video, at its size, and not the same frame: the size the
  // desk keeps them at is the size of the file (tests/desk.rs)
  expect(drawn).toEqual([
    [160, 96],
    [160, 96],
  ]);
  const sent = orders(desk)[1];
  expect(
    [sent.get("first"), sent.get("last")].map((one) => (one as File).name),
  ).toEqual([`${first.id}-003.png`, `${first.id}-024.png`]);
});

it("続きを作成 makes the form a video that begins with the last frame of the take on show, of the job's length, shape and reference pictures, and no words", async () => {
  // a job with a first and a reference picture; one whose second take failed
  const job = desk.has("絵のある動画", "pictures");
  desk.has("候補のある動画", "takes-made");
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(2));
  // what the form held: a still, with words, a seed and the other shape
  await pickKind("静止画");
  await fill(stillWords(), "書きかけの言葉");
  await fireEvent.click(screen.getByText("縦", { exact: true }));
  await fireEvent.click(screen.getByText("詳しい設定"));
  await fill(screen.getByRole("textbox", { name: "seed" }), "77");

  const card = () => cardOf("絵のある動画");
  await unfold(card());
  // the player knows its length: a second of 24 frames
  const video = card().querySelector<HTMLVideoElement>("video[controls]")!;
  media(video, {
    duration: 1,
    currentTime: 0,
    readyState: 4,
    seeking: false,
    videoWidth: 160,
    videoHeight: 96,
  });
  fire(video, "durationchange");
  await click(within(card()).getByRole("button", { name: "続きを作成" }));
  await waitFor(() =>
    expect(
      within(slot("開始画")).getByRole("button", { name: "開始画を替える" }),
    ).toBeTruthy(),
  );
  // cut from the last frame, where the player now stands
  expect(video.currentTime).toBeCloseTo(23.5 / 24);
  expect(radio("動画").checked).toBe(true);
  expect((words() as HTMLTextAreaElement).value).toBe("");
  await waitFor(() => expect(document.activeElement).toBe(words()));
  expect(
    within(slot("終了画")).queryByRole("button", { name: "終了画を替える" }),
  ).toBeNull();
  await waitFor(() =>
    expect(
      screen
        .getAllByRole("group", { name: "設定画" })[0]
        .querySelector("img")
        ?.getAttribute("src"),
    ).toMatch(/^blob:/),
  );
  expect(radio(`${job.seconds} 秒`).checked).toBe(true);
  expect(radio("横").checked).toBe(true);
  expect(
    (screen.getByRole("textbox", { name: "seed" }) as HTMLInputElement).value,
  ).toBe("");

  // with words, it is a new job: the frame where it begins, and a copy of the reference picture
  await fill(words(), "続きの動画");
  await fireEvent.click(make());
  await waitFor(() => expect(orders(desk)).toHaveLength(1));
  const sent = orders(desk)[0];
  expect((sent.get("first") as File).name).toBe(`${job.id}-024.png`);
  expect((sent.get("ref") as File).name).toBe("ref.png");
  expect(sent.has("last")).toBe(false);
  expect(sent.has("prompt")).toBe(false);
  expect(desk.asked.filter((one) => one.path.endsWith("/takes"))).toEqual([]);

  // a take on show that made nothing has no last frame
  const other = cardOf("候補のある動画");
  await unfold(other);
  await click(takePill(other, 2));
  await waitFor(() =>
    expect(
      within(other).getByRole<HTMLButtonElement>("button", {
        name: "続きを作成",
      }).disabled,
    ).toBe(true),
  );
});

it("a video is ordered with a setting above its timeline, both or either alone, which the form keeps across the kinds and the pencil puts back apart", async () => {
  await ready(desk);
  const value = (box: HTMLElement) => (box as HTMLTextAreaElement).value;
  const scene = "夕方の海辺。カメラは引きで固定。";
  await fill(setting(), scene);
  await fill(words(), "猫が振り向く");
  const both = await send(desk);
  const sent = orders(desk);
  expect([sent[0].get("setting"), sent[0].get("instruction")]).toEqual([
    scene,
    "猫が振り向く",
  ]);
  // the timeline alone, and the setting alone
  await fill(setting(), "");
  await send(desk);
  expect(orders(desk)[1].has("setting")).toBe(false);
  await fill(setting(), scene);
  await fill(words(), "");
  await send(desk);
  expect([
    orders(desk)[2].get("setting"),
    orders(desk)[2].get("instruction"),
  ]).toEqual([scene, ""]);

  // a still neither shows the setting nor loses it
  await fill(words(), "書きかけ");
  await pickKind("静止画");
  expect(screen.queryByRole("textbox", { name: "設定" })).toBeNull();
  await pickKind("動画");
  expect([value(setting()), value(words())]).toEqual([scene, "書きかけ"]);

  // the card shows both; the pencil puts each back in its own box
  await made(desk, both.id);
  const card = () =>
    cards().find((one) => one.textContent?.includes("猫が振り向く"))!;
  await unfold(card());
  expect(within(card()).getByText("設定").parentElement?.textContent).toBe(
    `設定${scene}`,
  );
  expect(
    within(card()).getByText("タイムライン").parentElement?.textContent,
  ).toBe("タイムライン猫が振り向く");
  await fill(setting(), "");
  await fill(words(), "");
  await click(pencil(card()));
  await waitFor(() => expect(value(words())).toBe("猫が振り向く"));
  expect(value(setting())).toBe(scene);

  // a job from before the setting: all of its words go back to the timeline
  desk.has("前の版の動画", "done");
  await poll();
  const earlier = cardOf("前の版の動画");
  await unfold(earlier);
  await click(pencil(earlier));
  await waitFor(() => expect(value(words())).toBe("前の版の動画"));
  expect(value(setting())).toBe("");
});

it("a job is put back into the form by its words, with its pictures", async () => {
  await ready(desk);
  // the words are all there is to write: no prompt beside them
  expect(screen.queryByRole("switch")).toBeNull();
  expect(screen.queryByRole("textbox", { name: /prompt/ })).toBeNull();
  await fill(words(), "猫が振り向く");
  await fireEvent.click(within(slot("終了画")).getByRole("button"));
  await fireEvent.click(await screen.findByRole("button", { name: "執務室" }));
  const job = await send(desk);
  // the desk has the LLM write the prompt: none goes with the order
  expect(orders(desk)[0].has("prompt")).toBe(false);
  await made(desk, job.id);
  const card = () => cards()[0];

  await fill(words(), "");
  await fireEvent.click(
    within(slot("終了画")).getByRole("button", { name: "終了画を外す" }),
  );
  await unfold(card());
  await click(pencil(card()));
  await waitFor(() =>
    expect((words() as HTMLTextAreaElement).value).toBe("猫が振り向く"),
  );
  await waitFor(() => expect(document.activeElement).toBe(words()));
  expect(
    within(slot("終了画")).getByRole("button", { name: "終了画を替える" }),
  ).toBeTruthy();
  // its prompt is in its details, to be read
  await fireEvent.click(within(card()).getByText("詳しく"));
  expect(card().querySelector("pre")?.textContent).toMatch(
    /^A video of: 猫が振り向く/,
  );
  expect(within(card()).queryByRole("button", { name: /prompt/ })).toBeNull();
});

it("a job made with a prompt of its own is put back by its words, which make a new job, and made once more with that prompt", async () => {
  // ordered through the API with a prompt beside its words, and with words that were the prompt
  const prompt = "A cat turns around twice.\nmusic: a slow piano";
  const given = desk.has("猫が二度振り向く", "done", {
    wording: "given",
    prompt,
  });
  const raw = "A cat sleeps on a sofa.";
  desk.has(raw, "done", { raw: true, prompt: raw });
  await ready(desk);
  await waitFor(() => expect(cards()).toHaveLength(2));
  const card = () => cardOf("猫が二度振り向く");
  await unfold(card());
  await fireEvent.click(within(card()).getByText("詳しく"));
  expect(card().querySelector("pre")?.textContent).toBe(prompt);

  // put back, the form holds its words alone; made, they are a new job the LLM writes for
  await click(pencil(card()));
  await waitFor(() =>
    expect((words() as HTMLTextAreaElement).value).toBe("猫が二度振り向く"),
  );
  await fireEvent.click(make());
  await waitFor(() => expect(desk.jobs).toHaveLength(3));
  expect(orders(desk)).toHaveLength(1);
  expect(orders(desk)[0].get("instruction")).toBe("猫が二度振り向く");
  expect(orders(desk)[0].has("prompt")).toBe(false);
  expect(
    desk.asked.filter((one) => one.path === `/api/jobs/${given.id}/takes`),
    "no take of the job that came with its prompt",
  ).toEqual([]);
  // so are the words of a job that were its prompt
  await unfold(cardOf(raw));
  await click(pencil(cardOf(raw)));
  await waitFor(() => expect((words() as HTMLTextAreaElement).value).toBe(raw));
  await fireEvent.click(make());
  await waitFor(() => expect(orders(desk)).toHaveLength(2));
  expect(orders(desk)[1].get("instruction")).toBe(raw);
  expect(orders(desk)[1].has("prompt")).toBe(false);

  // made once more, the job that came with its prompt gets another take: the desk makes it
  // with that prompt
  await fireEvent.click(
    within(card()).getByRole("button", { name: "同じ内容でもう一度作る" }),
  );
  await waitFor(() => expect(given.takes).toHaveLength(2));
  expect(
    desk.asked.filter(
      (one) =>
        one.method === "POST" && one.path === `/api/jobs/${given.id}/takes`,
    ),
  ).toHaveLength(1);
  expect(orders(desk)).toHaveLength(2);
});

it("a video is made with the model chosen in the form, which keeps it, and a page opened anew is on the one the desk offers first", async () => {
  await ready(desk);
  expect([...model().options].map(text)).toEqual(["本体 A", "本体 B"]);
  await pick(model(), "本体 A");
  const first = await order(desk, "一本目");
  // the order names its model: what ComfyUI is asked to load for it is the desk's
  expect(orders(desk)[0].get("model")).toBe("本体 A");
  await made(desk, first.id);

  // another model: ComfyUI lets go of the one it holds first, and the card says so
  await fill(words(), "二本目");
  model().focus();
  await press("ArrowDown");
  expect(model().value).toBe("本体 B");
  words().focus();
  await press("Enter", { ctrlKey: true });
  await waitFor(() => expect(desk.jobs).toHaveLength(2));
  const second = desk.jobs[1];
  expect(orders(desk)[1].get("model")).toBe("本体 B");
  desk.becomes(second.id, "swapping");
  await poll();
  await waitFor(() =>
    expect(standing(cardOf("二本目"))).toBe("モデルを入れ替えています"),
  );
  // a video that waits its turn tells its model too, before it has a prompt; the one between
  // is still having its prompt written
  const between = await order(desk, "間の一本");
  desk.becomes(between.id, "writing");
  await poll();
  await waitFor(() =>
    expect(standing(cardOf("間の一本"))).toBe("prompt を書いています"),
  );
  await order(desk, "三本目");
  const waiting = () => cardOf("三本目");
  await waitFor(() => expect(standing(waiting())).toBe("順番待ち"));
  await unfold(waiting());
  await fireEvent.click(within(waiting()).getByText("詳しく"));
  // 本体 B makes its videos quieter: the card says by how much
  expect(text(waiting().querySelector(".made")!)).toBe(
    "本体 B（20 step・lcm・beta・音量 -6 dB）",
  );
  await fireEvent.click(
    within(waiting()).getByRole("button", { name: "止める" }),
  );
  await waitFor(() => expect(standing(waiting())).toBe("止めました"));
  await unfold(cardOf("間の一本"));
  await fireEvent.click(
    within(cardOf("間の一本")).getByRole("button", { name: "止める" }),
  );
  await waitFor(() => expect(standing(cardOf("間の一本"))).toBe("止めました"));
  desk.becomes(second.id, "generating-swapped");
  await poll();
  await waitFor(() =>
    expect(standing(cardOf("二本目"))).toMatch(
      /生成中 \d+:\d\d（モデルの読み込みを含む）$/,
    ),
  );
  await made(desk, second.id);
  const card = cardOf("二本目");
  expect(card.querySelector("video")).not.toBeNull();
  await unfold(card);
  await fireEvent.click(within(card).getByText("詳しく"));
  expect(text(card.querySelector(".made")!)).toMatch(
    /^seed \d+・本体 B（20 step・lcm・beta・音量 -6 dB）$/,
  );

  // the form keeps what was chosen, and a page that is opened anew is on the model the desk
  // offers first (the first of its settings, tests/desk.rs), whichever that is
  expect(model().value).toBe("本体 B");
  desk.info.default_model = "本体 B";
  cleanup();
  await ready(desk);
  expect(model().value).toBe("本体 B");
  await waitFor(() => expect(cards()).toHaveLength(4));

  // the choice goes along to an R18 tab, whose form is otherwise its own
  await pick(model(), "本体 A");
  await fill(words(), "こちらの文");
  await fireEvent.click(screen.getByRole("button", { name: "ラベルを足す" }));
  const adding = screen.getByRole("dialog", { name: "ラベルを足す" });
  await fill(
    within(adding).getByRole("textbox", { name: "ラベルの名前" }),
    "別室",
  );
  await pick(
    within(adding).getByRole<HTMLSelectElement>("combobox", { name: "種類" }),
    "R18",
  );
  await fireEvent.click(within(adding).getByRole("button", { name: "足す" }));
  await waitFor(() =>
    expect(tab("別室 R18").getAttribute("aria-selected")).toBe("true"),
  );
  await waitFor(() => expect((words() as HTMLTextAreaElement).value).toBe(""));
  expect(model().value).toBe("本体 A");
  await pick(model(), "本体 B");
  await fireEvent.click(tab("未分類"));
  await waitFor(() =>
    expect((words() as HTMLTextAreaElement).value).toBe("こちらの文"),
  );
  expect(model().value).toBe("本体 B");
});

it("a video is made once more with its own model, and put back into the form with it", async () => {
  await ready(desk);
  await pick(model(), "本体 B");
  const first = await order(desk, "一本目");
  await pick(model(), "本体 A");
  const second = await order(desk, "二本目");
  // each order names its model: what ComfyUI loads for it is the desk's
  expect(orders(desk).map((one) => one.get("model"))).toEqual([
    "本体 B",
    "本体 A",
  ]);
  await made(desk, first.id);
  await made(desk, second.id);

  // once more: with the model of the take on show, whatever the form says
  const card = () => cards()[0];
  await unfold(card());
  await fireEvent.click(
    within(card()).getByRole("button", { name: "同じ内容でもう一度作る" }),
  );
  await waitFor(() => expect(desk.jobs[0].takes).toHaveLength(2));
  const taken = desk.asked.filter(
    (one) =>
      one.method === "POST" && one.path === `/api/jobs/${first.id}/takes`,
  );
  expect(taken.map((one) => one.body)).toEqual([{ model: "本体 B" }]);
  desk.becomes(first.id, "done-again");
  await poll();
  await waitFor(() =>
    expect(takePill(card(), 2).getAttribute("aria-label")).toMatch(
      /^候補 2・出来た/,
    ),
  );
  expect(cards()).toHaveLength(2);
  expect(model().value).toBe("本体 A");

  // changed and made: the form takes the model of the video along with its words
  await fill(words(), "");
  await click(pencil(card()));
  await waitFor(() =>
    expect((words() as HTMLTextAreaElement).value).toBe("一本目"),
  );
  expect(model().value).toBe("本体 B");
});

it("the form is worked with the keyboard alone", async () => {
  await ready(desk);
  // from the pictures on to the setting, the timeline, and on to the length
  within(slot("開始画")).getByRole("button").focus();
  await press("Tab");
  await press("Tab");
  await press("Tab");
  expect(document.activeElement).toBe(setting());
  await press("Tab");
  expect(document.activeElement).toBe(words());
  await fill(words(), "猫");
  await press("Tab");
  expect(document.activeElement).toBe(radio("5 秒"));
  await press("ArrowLeft");
  expect(radio("3 秒").checked).toBe(true);
  await press("Tab");
  await press("Tab");
  // the model: the arrows go through the ones on offer
  expect(document.activeElement).toBe(model());
  await press("ArrowUp");
  await press("ArrowDown");
  expect(model().value).toBe("本体 B");
  await press("Tab");
  expect(document.activeElement).toBe(make());
  await press("Enter");
  await waitFor(() => expect(desk.jobs).toHaveLength(1));
  // the order names the model: what ComfyUI loads for it is the desk's
  expect(orders(desk)[0].get("model")).toBe("本体 B");
  await made(desk, desk.jobs[0].id);
  await unfold(cards()[0]);
  expect(cards()[0].textContent).toContain("3 秒");
});
