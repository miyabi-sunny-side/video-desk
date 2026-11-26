// The takes of a job: what is made once over with a seed of its own. Which take a card
// shows, what it says of them, and to which job an order adds one. Nothing here touches the
// page or the server.
import type { Job, Take } from "./api";
import { clock, finished, kindName, type Draft } from "./view";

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
 * Whether a job put back into the form is made with what the form shows: of its kind, and
 * with its own model. Else the form, ordered as it is, orders another job: a take of this
 * one would be made with a model the form does not show.
 */
export function madeAs(job: Job, draft: Draft): boolean {
  if (job.kind !== draft.kind) {
    return false;
  }
  return job.kind === "still"
    ? (job.image_model?.name ?? draft.imageModel) === draft.imageModel
    : (job.model?.name ?? draft.model) === draft.model;
}

/** Whether a take has something to show: a video, or a still. */
export function made(take: Take): boolean {
  return take.phase === "done" && take.video !== null;
}

/** What the row of a job of several takes says of them: how many there are, and how many were made. `null` for a job of one take. */
export function tally(job: Job): { text: string; name: string } | null {
  const all = job.takes.length;
  if (all < 2) {
    return null;
  }
  const done = job.takes.filter(made).length;
  return { text: `${done}/${all}`, name: `候補 ${all} 本・出来た ${done} 本` };
}

/** The take an open card shows: the one it was turned to (`viewing`), else the one the job shows. */
export function viewed(job: Job, viewing: number | null): Take {
  const find = (n: number | null) => job.takes.find((take) => take.n === n);
  return find(viewing) ?? find(job.take) ?? job.takes[job.takes.length - 1];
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

/** What a take is called among the takes of its card: its number, where it stands (`standing`), or that it is being stopped to go, and whether it is the adopted one. */
export function takeName(
  take: Take,
  standing: string,
  adopted: boolean,
): string {
  return [
    `候補 ${take.n}`,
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
 * good and deletes every other take; 作り直す, which adds a take of its seed; a line; and 削除.
 * The line parts what cannot be undone from its neighbours. An item that cannot be chosen
 * stays, and says why.
 */
export function takeMenu(job: Job, take: Take): TakeEntry[] {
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
    item("settle", "本採用", unmade),
    item("retake", "作り直す", unretaken(job, take)),
    { separator: true },
    item("delete", "削除", forgets(take) ? null : "止めています"),
  ];
}

/** Why a take cannot be made again now; `null` when it can: it ended without a video (it failed, or was stopped), and no take of its seed is under way. */
function unretaken(job: Job, take: Take): string | null {
  if (take.stopping) {
    return "止めています";
  }
  if (take.phase === "done") {
    return "出来ています";
  }
  if (!finished(take.phase)) {
    return "まだ出来ていません";
  }
  const again = job.takes.some(
    (other) => other.seed === take.seed && !finished(other.phase),
  );
  return again ? "作り直しています" : null;
}

/** Whether adopting a take changes anything: it was made, and is not the chosen one already. */
export function adopts(job: Job, take: Take): boolean {
  return made(take) && job.chosen !== take.n;
}

/** What a take pressed twice (a double click, or Enter) does: adopts one that was made, makes one that failed again, or nothing. */
export function twice(job: Job, take: Take): "adopt" | "retake" | null {
  if (adopts(job, take)) {
    return "adopt";
  }
  return take.phase === "failed" && unretaken(job, take) === null
    ? "retake"
    : null;
}

/** Whether a take can be deleted now: not while it is being stopped to go. */
export function forgets(take: Take): boolean {
  return !take.stopping;
}

/** What the mouse does to a take, as its pill tells on hover: a double click adopts one that was made, and makes one that failed again. */
export function takeHint(take: Take): string {
  const rest = "中クリックで削除・右クリックでメニュー";
  if (made(take)) {
    return `ダブルクリックで採用・${rest}`;
  }
  return take.phase === "failed" ? `ダブルクリックで作り直す・${rest}` : rest;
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
    title: `候補 ${n} を本採用`,
    text: `ほかの候補 ${others.length} 本を消します。${making ? IN_THE_MAKING : ""}`,
  };
}

/** What the details of a card say of a take: its seed, and how long it took to make. */
export function takeLine(take: Take): string {
  return [`候補 ${take.n}`, `seed ${take.seed}`, tookLine(take)]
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
export function forgetting(job: Job): { title: string; text: string } {
  const kind = kindName(job.kind);
  const making = job.takes.some((take) => !finished(take.phase));
  const one = job.takes.length === 1 ? job.takes[0] : null;
  const what =
    one === null
      ? `候補 ${job.takes.length} 本を全部と、渡した絵を消します。`
      : made(one)
        ? `この${kind}と、渡した絵を消します。`
        : "この記録を消します。";
  return {
    title: `${kind}を消す`,
    text: `${what}${making ? IN_THE_MAKING : ""}`,
  };
}
