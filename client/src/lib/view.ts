import type { Info, Job, Shape, Stage } from "./api";

/** A picture chosen for a slot: a file from this computer, a picture of an earlier job, or one in the depot. */
export type Pick =
  | { kind: "file"; file: File; url: string }
  | { kind: "job"; id: string; file: string }
  | { kind: "depot"; source: string; path: string };

/** What the form holds. */
export interface Draft {
  instruction: string;
  /** The words are the prompt as they are; the LLM is not asked. */
  raw: boolean;
  seconds: number;
  shape: Shape;
  /** Empty for a fresh seed. */
  seed: string;
  /** The name of the video model. */
  model: string;
  first: Pick | null;
  last: Pick | null;
  refs: Pick[];
}

export function emptyDraft(info: Info): Draft {
  return {
    instruction: "",
    raw: false,
    seconds: info.default_seconds,
    shape: "wide",
    seed: "",
    model: info.default_model,
    first: null,
    last: null,
    refs: [],
  };
}

/**
 * The name of the model a job is made with once more: its own, as far as it is still on
 * offer, else `otherwise`. A model is its file: the one of the same name and file, else the
 * one that samples the file in the same way, else the first that loads the file.
 */
export function modelFor(job: Job, info: Info, otherwise: string): string {
  const made = job.model;
  if (!made) {
    return otherwise;
  }
  const sameFile = info.models.filter((model) => model.unet === made.unet);
  const still =
    sameFile.find((model) => model.name === made.name) ??
    sameFile.find(
      (model) =>
        model.steps === made.steps &&
        model.sampler === made.sampler &&
        model.scheduler === made.scheduler,
    ) ??
    sameFile[0];
  return still ? still.name : otherwise;
}

/** What a job is made with, for its details: the seed, once the prompt is there, and the model with how it is sampled. */
export function madeWith(job: Job): string {
  const model = job.model;
  return [
    job.prompt === null ? null : `seed ${job.seed}`,
    model &&
      `${model.name}（${model.steps} step・${model.sampler}・${model.scheduler}）`,
  ]
    .filter((part) => part)
    .join("・");
}

/** A new draft from a job: its words (or the prompt written from them), pictures and settings. `model`: the one the form shows, for a job whose own is not on offer. */
export function draftFrom(
  job: Job,
  words: "instruction" | "prompt",
  info: Info,
  model: string,
): Draft {
  const pick = (file: string): Pick => ({ kind: "job", id: job.id, file });
  const prompt = words === "prompt" ? job.prompt : null;
  return {
    instruction: prompt ?? job.instruction,
    raw: prompt !== null || job.raw,
    seconds: job.seconds,
    shape: job.shape,
    seed: "",
    model: modelFor(job, info, model),
    first: job.pictures.first ? pick(job.pictures.first.file) : null,
    last: job.pictures.last ? pick(job.pictures.last.file) : null,
    refs: job.pictures.refs.map((picture) => pick(picture.file)),
  };
}

/** Adds reference pictures after the ones already chosen, up to `max`. `left` did not fit. */
export function addRefs(
  refs: Pick[],
  picks: Pick[],
  max: number,
): { refs: Pick[]; left: Pick[] } {
  const room = Math.max(0, max - refs.length);
  return { refs: [...refs, ...picks.slice(0, room)], left: picks.slice(room) };
}

/** What to tell the user when more reference pictures were handed in than one video takes. */
export function leftText(left: number, max: number): string {
  return `設定画は ${max} 枚までです（${left} 枚は入れませんでした）`;
}

/** How many frames a video of `duration` seconds has. */
export function frameCount(duration: number, fps: number): number {
  return Math.max(1, Math.round(duration * fps) || 1);
}

/** The frame (from 1) a video of `total` frames shows at `time`. */
export function frameAt(time: number, fps: number, total: number): number {
  // the small amount keeps a time that is a frame's exact start from rounding down
  const frame = Math.floor(time * fps + 1e-6) + 1;
  return Math.min(Math.max(frame, 1), total);
}

/** The time in the middle of `frame` (from 1): a seek there shows that frame, whatever the rounding. */
export function frameTime(frame: number, fps: number): number {
  return (frame - 0.5) / fps;
}

/** The file name of a frame cut out of a job's video. */
export function frameName(jobId: string, frame: number): string {
  return `${jobId}-${String(frame).padStart(3, "0")}.png`;
}

/** The name of the small copy the server keeps for a job's picture. */
export function thumbName(file: string): string {
  const dot = file.lastIndexOf(".");
  return `${dot < 0 ? file : file.slice(0, dot)}.thumb.jpg`;
}

function encodePath(path: string): string {
  return path.split("/").map(encodeURIComponent).join("/");
}

/** Where the small copy of a chosen picture is. */
export function pickThumb(pick: Pick): string {
  switch (pick.kind) {
    case "file":
      return pick.url;
    case "job":
      return `/api/jobs/${pick.id}/pictures/${thumbName(pick.file)}`;
    case "depot":
      return `/api/depot/thumb/${encodeURIComponent(pick.source)}/${encodePath(pick.path)}`;
  }
}

function pickValue(pick: Pick): File | string {
  switch (pick.kind) {
    case "file":
      return pick.file;
    case "job":
      return `job:${pick.id}/${pick.file}`;
    case "depot":
      return `depot:${pick.source}/${pick.path}`;
  }
}

/** The body of `POST /api/jobs`, for a job under `label`. */
export function orderForm(draft: Draft, label: string): FormData {
  const form = new FormData();
  form.set("label", label);
  form.set("instruction", draft.instruction);
  form.set("raw", String(draft.raw));
  form.set("seconds", String(draft.seconds));
  form.set("shape", draft.shape);
  if (draft.seed.trim() !== "") {
    form.set("seed", draft.seed.trim());
  }
  form.set("model", draft.model);
  if (draft.first) {
    form.set("first", pickValue(draft.first));
  }
  if (draft.last) {
    form.set("last", pickValue(draft.last));
  }
  for (const pick of draft.refs) {
    form.append("ref", pickValue(pick));
  }
  return form;
}

/**
 * How far the page has to scroll for a box to be in sight between `top` and `bottom`: the
 * top of a box that is partly or wholly hidden comes to `top`. 0 when all of it is in
 * sight. A box that is taller than the room is shown from its beginning, wherever it lies.
 */
export function scrollToShow(
  box: { top: number; bottom: number },
  top: number,
  bottom: number,
): number {
  const fits = box.bottom - box.top <= bottom - top;
  const hidden = fits ? box.top < top || box.bottom > bottom : box.top !== top;
  return hidden ? box.top - top : 0;
}

/** Seconds as `m:ss`. */
export function clock(seconds: number): string {
  const whole = Math.max(0, Math.floor(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
}

/** Whether two jobs take their time the same way: the same file, sampled in as many steps. */
function sameModel(a: Job, b: Job): boolean {
  return a.model?.unet === b.model?.unet && a.model?.steps === b.model?.steps;
}

/** How long videos like `like` usually took to generate: the median of the finished ones of its length and its model. */
export function usual(jobs: Job[], like: Job): number | null {
  const times = jobs
    .filter(
      (job) =>
        job.phase === "done" &&
        job.seconds === like.seconds &&
        sameModel(job, like),
    )
    .map((job) => job.took.generating)
    .filter((time): time is number => time !== null)
    .sort((a, b) => a - b);
  if (times.length === 0) {
    return null;
  }
  const middle = Math.floor(times.length / 2);
  return times.length % 2 === 1
    ? times[middle]
    : (times[middle - 1] + times[middle]) / 2;
}

const FAILURES: Record<Stage, string> = {
  llm: "prompt を書けませんでした",
  gpu: "GPU を切り替えられませんでした",
  comfyui: "ComfyUI で動画を作れませんでした",
  interrupted: "サーバーが止まったため中断しました",
};

export function failureText(stage: Stage): string {
  return FAILURES[stage];
}

export interface Status {
  /** Empty when the job needs no words: its video says it all. */
  text: string;
  tone: "busy" | "muted" | "danger" | "done";
}

/** Where a job stands, in a few words. `usualSeconds` is how long such a video usually takes. */
export function status(
  job: Job,
  nowUnix: number,
  usualSeconds: number | null,
): Status {
  switch (job.phase) {
    case "queued":
      return { text: "順番待ち", tone: "muted" };
    case "writing":
      return { text: "prompt を書いています", tone: "busy" };
    case "waiting": {
      // a job that swaps says so from the moment ComfyUI is asked to let go
      const handing =
        job.took.swapping === null
          ? "GPU を切り替えています"
          : "モデルを入れ替えています";
      return {
        text:
          job.waiting_for.length > 0
            ? `${job.waiting_for.join("・")} の仕事が終わるのを待っています`
            : handing,
        tone: "busy",
      };
    }
    case "generating": {
      const elapsed = clock(nowUnix - job.phase_since_unix);
      // after a swap the model is loaded first: the usual time does not tell how long
      const usually =
        job.took.swapping !== null
          ? "（モデルの読み込みを含む）"
          : usualSeconds === null
            ? ""
            : `（いつもは約 ${clock(usualSeconds)}）`;
      return { text: `生成中 ${elapsed}${usually}`, tone: "busy" };
    }
    case "done":
      return { text: "", tone: "done" };
    case "cancelled":
      return { text: "止めました", tone: "muted" };
    case "failed":
      return {
        text: failureText(job.failure?.at ?? "interrupted"),
        tone: "danger",
      };
  }
}

export function unfinished(jobs: Job[]): boolean {
  return jobs.some(
    (job) => !["done", "failed", "cancelled"].includes(job.phase),
  );
}

function slotName(slot: string | null): string {
  if (slot === "first") {
    return "最初の絵";
  }
  if (slot === "last") {
    return "最後の絵";
  }
  const number = slot?.match(/^ref(\d+)$/)?.[1];
  return number ? `設定画 ${number} ` : "絵";
}

/** Why an order was refused, as something the user can act on. */
export function refusalText(
  error: string,
  slot: string | null,
  message: string,
): string {
  switch (error) {
    case "instruction_empty":
      return "どんな動画にするかを書いてください";
    case "seconds_not_offered":
      return "その長さは選べません";
    case "too_many_refs":
      return "設定画が多すぎます";
    case "no_such_label":
      return "このラベルはもうありません。ほかのタブを開いてください";
    case "no_such_model":
      return "そのモデルは選べなくなりました。ページを読み込み直してください";
    case "picture_unusable":
      return `${slotName(slot)}を読めません（PNG・JPEG・WebP の絵を選んでください）`;
    default:
      return message;
  }
}

/** When a job was ordered: the time, with the date when it was not today. */
export function when(unix: number, now: Date): string {
  const at = new Date(unix * 1000);
  const time = `${at.getHours()}:${String(at.getMinutes()).padStart(2, "0")}`;
  const sameDay =
    at.getFullYear() === now.getFullYear() &&
    at.getMonth() === now.getMonth() &&
    at.getDate() === now.getDate();
  return sameDay ? time : `${at.getMonth() + 1}/${at.getDate()} ${time}`;
}
