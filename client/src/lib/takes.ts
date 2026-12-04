// The takes of a job: what is made once over with a seed of its own. Which take a card
// shows, what it says of them, and to which job an order adds one. Nothing here touches the
// page or the server.
import type { ImageModel, Info, Job, Kind, Model, Take } from "./api";
import { clock, finished, kindName, type Draft } from "./view";
import { takeBadges } from "./workbench";

/** The job the form was last ordered as, and what the form ordered then ({@link sameness}). */
export interface Last {
  id: string;
  order: string;
}

/**
 * The job another order of the form adds a take to: the one it was last ordered as (or put
 * back from), while the form orders the same (`order`) and the job is still in the list.
 * `null` for a new job.
 */
export function addsTo(
  last: Last | null,
  order: string,
  jobs: readonly Job[] | null,
): string | null {
  if (last === null || last.order !== order) {
    return null;
  }
  return jobs?.some((job) => job.id === last.id) ? last.id : null;
}

/**
 * Whether a job put back into the form is what the form orders: of its kind, with a prompt
 * the LLM wrote. The model is the take's: the form, with another model, gives the job a take
 * of that model. A job made with a prompt it was ordered with, or with its words as the
 * prompt, is not: the form holds its words alone, which the LLM writes a new prompt from.
 * Else the form, ordered as it is, orders another job.
 */
export function madeAs(job: Job, draft: Draft): boolean {
  return job.kind === draft.kind && job.wording !== "given" && !job.raw;
}

/** The model a take of `job` is made with: a video's video model, a still's image model. `null` for a job from before there was a choice. */
export function takeModel(job: Job, take: Take): Model | ImageModel | null {
  return job.kind === "still" ? take.image_model : take.model;
}

/** The names of the models the desk offers for what a job of `kind` makes, in the order of its settings: none for a still, which image-desk makes now. */
export function choices(kind: Kind, info: Info): string[] {
  return kind === "still" ? [] : info.models.map((model) => model.name);
}

/** Whether `a` and `b` are one model: of one name, which loads one file. How loud a video model makes its sound is not what makes it. */
function sameModel(a: Model | ImageModel, b: Model | ImageModel): boolean {
  return a.name === b.name && a.unet === b.unet;
}

/**
 * Whether a take can be added with the model take `take` was made with: the desk offers one
 * of its name and file. A take of a video from before there was a choice is made as its job
 * is, and can. No take of a still is added: image-desk makes stills now.
 */
export function onOffer(job: Job, take: Take, info: Info): boolean {
  if (job.kind === "still") {
    return false;
  }
  const own = takeModel(job, take);
  return own === null || info.models.some((model) => sameModel(model, own));
}

/** The takes of one model, among those of a job: the model's name, and its takes in the order of their numbers. */
export interface ModelTakes {
  /** Tells the model apart from the others: its name and its file. */
  key: string;
  name: string;
  takes: Take[];
}

/**
 * The takes of a job by their models, each with its takes in the order of their numbers: one
 * group for a job of one model. The models go in the order the form offers them in (`info`);
 * after them those it no longer offers, by name and then file; takes without a record of
 * their model last. Nothing of the order hangs on the numbers of the takes: deleting one
 * moves no group past another.
 */
export function byModel(job: Job, info: Info): ModelTakes[] {
  const offered: (Model | ImageModel)[] =
    job.kind === "still" ? [] : info.models;
  const groups: (ModelTakes & { model: Model | ImageModel | null })[] = [];
  for (const take of [...job.takes].sort((a, b) => a.n - b.n)) {
    const model = takeModel(job, take);
    const key = model === null ? "" : `${model.name}\u0000${model.unet}`;
    const group = groups.find((one) => one.key === key);
    if (group) {
      group.takes.push(take);
    } else {
      groups.push({
        key,
        name: model?.name ?? UNRECORDED,
        takes: [take],
        model,
      });
    }
  }
  /** Where a model goes: its place among those offered, else after all of them. */
  const rank = (model: Model | ImageModel | null) => {
    if (model === null) {
      return offered.length + 1;
    }
    const at = offered.findIndex((one) => sameModel(one, model));
    return at < 0 ? offered.length : at;
  };
  const order = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
  return groups
    .sort(
      (a, b) =>
        rank(a.model) - rank(b.model) ||
        order(a.name, b.name) ||
        order(a.model?.unet ?? "", b.model?.unet ?? ""),
    )
    .map(({ key, name, takes }) => ({ key, name, takes }));
}

/** What the model of a take of a job from before there was a choice is called, beside takes of models of their own. */
const UNRECORDED = "モデルの記録なし";

/** Whether a take has something to show: a video, or a still. */
export function made(take: Take): boolean {
  return take.phase === "done" && take.video !== null;
}

/** The takes whose last frames are laid side by side: those of a video that were made, in the order of their pills ({@link byModel}). None of a still. */
export function lastFrames(job: Job, info: Info): Take[] {
  if (job.kind !== "video") {
    return [];
  }
  return byModel(job, info)
    .flatMap((group) => group.takes)
    .filter(made);
}

/** What the row of a job of several takes says of them: how many there are, and how many were made. `null` for a job of one take. */
export function tally(job: Job): { text: string; name: string } | null {
  const all = job.takes.length;
  if (all < 2) {
    return null;
  }
  const done = job.takes.filter(made).length;
  return {
    text: `${done}/${all}`,
    name: `テイク ${all} 件・出来た ${done} 件`,
  };
}

/** The take an open card shows: the one it was turned to (`viewing`), else the one the job shows. */
export function viewed(job: Job, viewing: number | null): Take {
  const find = (n: number | null) => job.takes.find((take) => take.n === n);
  return find(viewing) ?? find(job.take) ?? job.takes[job.takes.length - 1];
}

/**
 * The take to show after deleting `deleted` from visual pill order `takes`: the next pill
 * to its right, or the one before it when `deleted` was last. `null` when none remain.
 */
export function neighborTake(
  takes: readonly Pick<Take, "n">[],
  deleted: number,
): number | null {
  const at = takes.findIndex((take) => take.n === deleted);
  if (at < 0 || takes.length < 2) {
    return null;
  }
  return (takes[at + 1] ?? takes[at - 1])?.n ?? null;
}

/**
 * The list with `fresh` in the place its job holds. An answer that was on its way while a
 * take was added since does not take the place of the job with more takes.
 */
export function replaced(jobs: readonly Job[], fresh: Job): Job[] {
  return jobs.map((job) =>
    job.id === fresh.id && fresh.last_take >= job.last_take ? fresh : job,
  );
}

/** What a take is called among the takes of its card: its number, the name of its model among takes of several models, where it stands (`standing`), or that it is being stopped to go, and whether it is the adopted one. */
export function takeName(
  take: Take,
  standing: string,
  adopted: boolean,
  model: string | null = null,
): string {
  return [
    `テイク ${take.n}`,
    model,
    take.stopping ? "止めています" : standing,
    adopted && "採用",
  ]
    .filter((part) => part)
    .join("・");
}

/** What can be done to a take from its menu. */
export type TakeAction = "adopt" | "settle" | "retake" | "delete";

/** An entry of the menu of a take: an item, which cannot be chosen when it has a `note` that says why, or a line between items. */
export type TakeEntry =
  | { action: TakeAction; text: string; disabled: boolean; note?: string }
  | { separator: true };

/**
 * The menu of a take: 採用, which makes it the job's video for now; 本採用, which makes it so for
 * good and deletes every other take; 作り直す, which makes it again, under its number with its
 * seed; a line; and 削除.
 * The line parts what cannot be undone from its neighbours. An item that cannot be chosen
 * stays, and says why. `offered`: the desk offers the model of the take ({@link onOffer}).
 */
export function takeMenu(job: Job, take: Take, offered = true): TakeEntry[] {
  const unmade = made(take)
    ? null
    : finished(take.phase)
      ? "出来ていません"
      : "まだ出来ていません";
  const item = (action: TakeAction, text: string, note: string | null) =>
    note === null
      ? { action, text, disabled: false }
      : { action, text, disabled: true, note };
  return [
    item(
      "adopt",
      "採用",
      unmade ?? (job.chosen === take.n ? "採用しています" : null),
    ),
    item(
      "settle",
      "本採用",
      unmade ?? (job.takes.length < 2 ? "ほかにテイクがありません" : null),
    ),
    item("retake", "作り直す", unretaken(take, offered)),
    { separator: true },
    item("delete", "削除", forgets(take) ? null : "止めています"),
  ];
}

/** Why a take cannot be added with the model of another, which the desk does not offer now. */
export const UNOFFERED = "このモデルは今は選べません";

/** Why a take cannot be made again now; `null` when it can: it ended without a video (it failed, or was stopped), and the desk offers its model (`offered`). Made again, it is under way itself. */
function unretaken(take: Take, offered: boolean): string | null {
  if (take.stopping) {
    return "止めています";
  }
  if (take.phase === "done") {
    return "出来ています";
  }
  if (!finished(take.phase)) {
    return "まだ出来ていません";
  }
  return offered ? null : UNOFFERED;
}

/** Whether adopting a take changes anything: it was made, and is not the chosen one already. */
export function adopts(job: Job, take: Take): boolean {
  return made(take) && job.chosen !== take.n;
}

/** What a take pressed twice (a double click, or Enter) does: adopts one that was made, makes one that failed or was stopped again while the desk offers its model (`offered`), or nothing. */
export function twice(
  job: Job,
  take: Take,
  offered = true,
): "adopt" | "retake" | null {
  if (adopts(job, take)) {
    return "adopt";
  }
  return unretaken(take, offered) === null ? "retake" : null;
}

/** Whether a take can be deleted now: not while it is being stopped to go. */
export function forgets(take: Take): boolean {
  return !take.stopping;
}

/** What the mouse does to a take, as its pill tells on hover: a double click adopts one that was made, and makes one that failed or was stopped again while the desk offers its model (`offered`). */
export function takeHint(take: Take, offered = true): string {
  const rest = "中クリックで削除・右クリックでメニュー";
  if (made(take)) {
    return `ダブルクリックで採用・${rest}`;
  }
  return unretaken(take, offered) === null
    ? `ダブルクリックで作り直す・${rest}`
    : rest;
}

/** Whether a middle click on the row of a job deletes it at once: a job of one take, which is not being stopped to go already. */
export function dropsJob(job: Job): boolean {
  return job.takes.length === 1 && forgets(job.takes[0]);
}

/** Whether the video begins to play when the card is turned to a take: one that was made, of a video. */
export function playsOnTurn(job: Job, take: Take): boolean {
  return job.kind === "video" && made(take);
}

/** Whether the job has a take to stop: one that is not over, and is not being stopped already. */
export function stoppable(job: Job): boolean {
  return job.takes.some((take) => !finished(take.phase) && !take.stopping);
}

/** What is said of the takes in the making that go with the others. */
const IN_THE_MAKING = "作っている途中の物は、止めて消します。";

/** What is asked before take `n` of a job is settled on, and every other take goes. */
export function settling(job: Job, n: number): { title: string; text: string } {
  const others = job.takes.filter((take) => take.n !== n);
  const making = others.some((take) => !finished(take.phase));
  return {
    title: `テイク ${n} を本採用`,
    text: `ほかのテイク ${others.length} 件を消します。${making ? IN_THE_MAKING : ""}`,
  };
}

/** What the details of a card say of a take: the name of its model among takes of several models, any draft/upscale badges, its seed, and how long it took to make. */
export function takeLine(take: Take, model: string | null = null): string {
  return [
    `テイク ${take.n}`,
    model,
    ...takeBadges(take),
    take.upscale_preset,
    `seed ${take.seed}`,
    tookLine(take),
  ]
    .filter((part) => part)
    .join("・");
}

/** How long a take took to make, once that is known. */
export function tookLine(take: Take): string | null {
  const generating = take.took.generating;
  return generating === null ? null : `生成 ${clock(generating)}`;
}

/** Where the video, or the still, of take `n` of a job is served. */
export function takeFile(job: Job, n: number): string {
  return `/api/jobs/${job.id}/takes/${n}/${job.kind === "still" ? "still" : "video"}`;
}

/** What is asked before a job is deleted, with every take of it and its pictures. */
export function forgetting(
  job: Job,
  linkedCuts = 0,
): { title: string; text: string } {
  const kind = kindName(job.kind);
  const making = job.takes.some((take) => !finished(take.phase));
  const one = job.takes.length === 1 ? job.takes[0] : null;
  const what =
    one === null
      ? `テイク ${job.takes.length} 件を全部と、渡した絵を消します。`
      : made(one)
        ? `この${kind}と、渡した絵を消します。`
        : "この記録を消します。";
  const linked =
    linkedCuts > 0
      ? `この KF に紐付く本動画カットが ${linkedCuts} 件あります。削除すると絵コンテの紐付けが外れます（動画自体は残ります）。`
      : "";
  return {
    title: `${kind}を消す`,
    text: `${what}${making ? IN_THE_MAKING : ""}${linked}`,
  };
}
