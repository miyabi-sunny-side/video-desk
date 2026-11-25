// The takes of a job: what is made once over with a seed of its own. Which take a card
// shows, what it says of them, and to which job an order adds one. Nothing here touches the
// page or the server.
import type { Job, Take } from "./api";
import { clock, type Draft } from "./view";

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

/** What a take is called among the takes of its card: its number, where it stands (`standing`), and whether it is the one in use. */
export function takeName(take: Take, standing: string, using: boolean): string {
  return [`候補 ${take.n}`, standing, using && "使う候補"]
    .filter((part) => part)
    .join("・");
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

/** What is asked before take `n` of a job is deleted: of one take among several, or of the job, which goes with its last take. */
export function forgetting(
  job: Job,
  n: number,
): { title: string; text: string } {
  const kind = job.kind === "still" ? "静止画" : "動画";
  const take = job.takes.find((one) => one.n === n);
  const what = take && made(take) ? `この${kind}` : "この記録";
  if (job.takes.length > 1) {
    return { title: `候補 ${n} を消す`, text: `${what}を消します。` };
  }
  return {
    title: `${kind}を消す`,
    text:
      take && made(take)
        ? `${what}と、渡した絵を消します。`
        : `${what}を消します。`,
  };
}
