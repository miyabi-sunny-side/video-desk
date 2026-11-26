import type { Info, Job, Kind, Shape, Stage, Take } from "./api";

/** A picture chosen for a slot: a file from this computer, a picture of an earlier job, the still a take of an earlier job made, or one in the depot. */
export type Pick =
  | { kind: "file"; file: File; url: string }
  | { kind: "job"; id: string; file: string }
  | { kind: "still"; id: string; take: number }
  | { kind: "depot"; source: string; path: string };

/** What the LLM said about the prompt it wrote for the form. */
export interface Wrote {
  /** The steps of the instruction, said back in the user's language. */
  gist: string;
  /** The parts of the instruction that reached no step. */
  leftOut: string[];
  /** Where the prompt of a still with pictures differs from the instruction, as the LLM found it reading the prompt again. */
  differs: string[];
  /** What it was written from ({@link writtenFrom}). */
  from: string;
}

/** What the form holds. */
export interface Draft {
  /** What is ordered: a video, or a still. */
  kind: Kind;
  instruction: string;
  /** The video is made with the prompt of the form as it is; the LLM is not asked when it is ordered. */
  edit: boolean;
  /** The prompt for the video model, as the form shows it to be changed. */
  prompt: string;
  /** The prompt as the page last put it there, written by the LLM or taken from a job: what differs from it, the user wrote. */
  filled: string;
  /** What the LLM said about the prompt it last wrote for this form. */
  wrote: Wrote | null;
  seconds: number;
  shape: Shape;
  /** Empty for a fresh seed. */
  seed: string;
  /** The name of the video model. */
  model: string;
  /** The name of the image model a still is made with. Empty where none is on offer. */
  imageModel: string;
  /** The picture the order begins from: the first frame of a video, and the picture a still changes. Both kinds share it. */
  first: Pick | null;
  /** The last frame of a video. A still leaves it out. */
  last: Pick | null;
  refs: Pick[];
}

/** A place of the form a picture is put in: where the order begins from, where a video ends, or among the reference pictures. */
export type Place = "first" | "last" | "ref";

/** `parts` in the brackets the instruction quotes with: 「a」「b」. */
export function quoted(parts: string[]): string {
  return parts.map((part) => `「${part}」`).join("");
}

/** A place a picture can go: where the order begins from (the first frame of a video, the picture a still changes), the last frame of a video, or reference picture `ref` (from 0). */
export type Target = "first" | "last" | { ref: number };

/** The id of the slot of the form that holds the picture of `target`, while the form holds `refs` reference pictures: one that is not there yet goes into the empty slot after them. */
export function slotId(target: Target, refs: number): string {
  if (typeof target === "string") {
    return `slot-${target}`;
  }
  return target.ref < refs ? `slot-ref-${target.ref}` : "slot-more";
}

/** What the pictures of an order are called, by the field they are sent in. */
const PICTURES = { base: "元画像", first: "開始画", last: "終了画" } as const;

/** A field of an order that carries one picture. */
export type Field = keyof typeof PICTURES;

/** What the picture sent in `field` is called: in the form, and among the pictures of a job. */
export function pictureName(field: Field): string {
  return PICTURES[field];
}

/** The field the picture in `place` goes in, for an order of `kind`: a still changes the picture a video begins with. `null` where that kind takes none. */
function fieldOf(place: "first" | "last", kind: Kind): Field | null {
  if (kind === "still") {
    return place === "first" ? "base" : null;
  }
  return place;
}

/** What `place` is called in a form that orders `kind`. */
export function placeName(place: Place, kind: Kind): string {
  return place === "ref"
    ? "設定画"
    : pictureName(fieldOf(place, kind) ?? place);
}

/** The places of a form that orders `kind`, in the order they are offered: where a picture of a job can be sent. */
export function destinations(kind: Kind): Place[] {
  const ends = (["first", "last"] as const).filter(
    (place) => fieldOf(place, kind) !== null,
  );
  return [...ends, "ref"];
}

export function emptyDraft(info: Info): Draft {
  return {
    kind: "video",
    instruction: "",
    edit: false,
    prompt: "",
    filled: "",
    wrote: null,
    seconds: info.default_seconds,
    shape: "wide",
    seed: "",
    model: info.default_model,
    imageModel: info.default_image_model ?? "",
    first: null,
    last: null,
    refs: [],
  };
}

/** Whether a draft holds nothing the user wrote or picked: no words, prompt, seed or picture. */
export function untouched(draft: Draft): boolean {
  const written = [draft.instruction, draft.prompt, draft.seed].some(
    (text) => text.trim() !== "",
  );
  const picked = draft.first || draft.last || draft.refs.length > 0;
  return !written && !picked;
}

/** What the form orders for a draft of `kind`: a still only where the desk offers stills. A still can be put back into the form of a desk whose settings name no image model any more. */
export function formKind(kind: Kind, info: Info): Kind {
  return info.image_models.length > 0 ? kind : "video";
}

/** How many reference pictures the order of the draft takes: a still counts the picture it changes among its pictures. */
export function refsRoom(draft: Draft, info: Info): number {
  return draft.kind === "still"
    ? info.max_still_pictures - (draft.first ? 1 : 0)
    : info.max_refs;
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

/**
 * The name of the image model a still is made with once more: its own, as far as it is
 * still on offer, else `otherwise`. As for a video model, a model is its file.
 */
export function imageModelFor(job: Job, info: Info, otherwise: string): string {
  const made = job.image_model;
  if (!made) {
    return otherwise;
  }
  const sameFile = info.image_models.filter(
    (model) => model.unet === made.unet,
  );
  const still =
    sameFile.find((model) => model.name === made.name) ?? sameFile[0];
  return still ? still.name : otherwise;
}

/** What a job is made with, for its details: the seed, once the prompt is there, and the model with how it is sampled. Without `seed` for a job whose takes tell their own. */
export function madeWith(job: Job, seed = true): string {
  const model = job.model;
  const image = job.image_model;
  // the steps of a model that is sampled along its sigmas lie between them
  const steps = image?.steps ?? (image?.sigmas?.length ?? 1) - 1;
  const sampled =
    image &&
    [
      `${steps} step`,
      image.sampler,
      image.scheduler,
      `${image.megapixels}MP`,
      image.cfg !== undefined && image.cfg !== 1 && `CFG ${image.cfg}`,
      image.pixel_head && "PixelHead",
      image.loras?.length && `LoRA ${image.loras.length}`,
    ]
      .filter((part) => part)
      .join("・");
  return [
    seed && job.prompt !== null && `seed ${job.seed}`,
    model &&
      `${model.name}（${model.steps} step・${model.sampler}・${model.scheduler}）`,
    image && `${image.name}（${sampled}）`,
  ]
    .filter((part) => part)
    .join("・");
}

/** The prompt a job was ordered with: the one that came beside its words, or the words themselves. `null` when the LLM wrote it. */
function ownPrompt(job: Job): string | null {
  if (job.raw) {
    return job.instruction;
  }
  return job.wording === "given" ? job.prompt : null;
}

/**
 * A new draft from a job: its words, pictures and settings. With `words` "prompt" the
 * prompt the job was made with comes along to be changed; a prompt the job was ordered
 * with comes along either way. `model` and `imageModel`: the ones the form shows, for a
 * job whose own is not on offer, or that is of the other kind.
 */
export function draftFrom(
  job: Job,
  words: "instruction" | "prompt",
  info: Info,
  model: string,
  imageModel: string = info.default_image_model ?? "",
): Draft {
  const pick = (file: string): Pick => ({ kind: "job", id: job.id, file });
  const begun = job.pictures.first ?? job.pictures.base;
  const prompt = ownPrompt(job) ?? (words === "prompt" ? job.prompt : null);
  return {
    kind: job.kind,
    instruction: job.raw ? "" : job.instruction,
    edit: prompt !== null,
    prompt: prompt ?? "",
    filled: prompt ?? "",
    wrote: null,
    // a still has no length: the form keeps one that is on offer
    seconds: job.kind === "still" ? info.default_seconds : job.seconds,
    shape: job.shape,
    seed: "",
    model: modelFor(job, info, model),
    imageModel: imageModelFor(job, info, imageModel),
    // a still began from the picture it changed
    first: begun ? pick(begun.file) : null,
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
    case "still":
      return `/api/jobs/${pick.id}/takes/${pick.take}/still`;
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
    case "still":
      return `still:${pick.id}/${pick.take}`;
    case "depot":
      return `depot:${pick.source}/${pick.path}`;
  }
}

/**
 * What the LLM is told of an order: the words, the seed and the pictures; of a video its
 * length and its shape as well, of a still its kind, and its shape where it has no picture
 * to change. An order that names no kind is a video.
 */
function told(
  draft: Draft,
  value: (pick: Pick) => File | string = pickValue,
): [string, File | string][] {
  const still = draft.kind === "still";
  const fields: [string, File | string][] = [];
  if (still) {
    fields.push(["kind", "still"]);
  }
  fields.push(["instruction", draft.instruction]);
  if (!still) {
    fields.push(["seconds", String(draft.seconds)]);
  }
  if (!still || !draft.first) {
    fields.push(["shape", draft.shape]);
  }
  if (draft.seed.trim() !== "") {
    fields.push(["seed", draft.seed.trim()]);
  }
  for (const place of ["first", "last"] as const) {
    const field = fieldOf(place, draft.kind);
    const pick = draft[place];
    if (field && pick) {
      fields.push([field, value(pick)]);
    }
  }
  for (const pick of draft.refs) {
    fields.push(["ref", value(pick)]);
  }
  return fields;
}

function formOf(fields: [string, File | string][]): FormData {
  const form = new FormData();
  for (const [name, value] of fields) {
    form.append(name, value);
  }
  return form;
}

/** The body of `POST /api/prompts`: the order as the LLM is told it. A still names its image model: the prompt names the pictures by the tags that model reads. */
export function promptForm(draft: Draft): FormData {
  const form = formOf(told(draft));
  if (draft.kind === "still" && draft.imageModel !== "") {
    form.set("model", draft.imageModel);
  }
  return form;
}

/** What a prompt is written from: the LLM writes another one when this is another. */
export function writtenFrom(draft: Draft): string {
  const still = draft.kind === "still";
  const slots = (["first", "last"] as const)
    .filter((place) => fieldOf(place, draft.kind) !== null)
    .map((place) => draft[place]);
  const pictures = [...slots, ...draft.refs].map((pick) =>
    pick?.kind === "file" ? pick.url : pick,
  );
  return JSON.stringify([
    draft.kind,
    draft.instruction.trim(),
    // a still has no length, and the shape of the picture it changes
    still ? null : draft.seconds,
    still && draft.first ? null : draft.shape,
    draft.seed.trim(),
    pictures,
  ]);
}

/** Whether the order was changed since the LLM wrote its prompt: the prompt does not follow such a change by itself. */
export function outdated(draft: Draft): boolean {
  return draft.wrote !== null && draft.wrote.from !== writtenFrom(draft);
}

/** Whether another prompt in its place would take words the user wrote: the prompt is not as the page put it there. */
export function overwrites(draft: Draft): boolean {
  return draft.prompt.trim() !== "" && draft.prompt !== draft.filled;
}

/** Why the form cannot be ordered as it is, where the page knows before the server is asked. */
export function unready(draft: Draft, info: Info): string | null {
  if (draft.edit && draft.prompt.trim() === "") {
    return "prompt が空です。書くか、「prompt を書かせる」で書かせてください";
  }
  // the reference pictures stay in the form when what is ordered is changed, and a
  // picture to change takes the place of one: more may be there than this order takes
  const room = refsRoom(draft, info);
  const over = draft.refs.length - room;
  if (over > 0) {
    const based =
      draft.kind === "still" && draft.first
        ? `${placeName("first", "still")}が在る時、`
        : "";
    return `${based}設定画は ${room} 枚までです（${over} 枚を外してください）`;
  }
  return null;
}

/** The fields of an order of `draft` under `label`. With a prompt of its own, the prompt goes along as it is. */
function ordered(
  draft: Draft,
  label: string,
  value?: (pick: Pick) => File | string,
): [string, File | string][] {
  return [
    ...told(draft, value),
    ["label", label],
    ["model", draft.kind === "still" ? draft.imageModel : draft.model],
    ...(draft.edit ? [["prompt", draft.prompt] as [string, string]] : []),
  ];
}

/** The body of `POST /api/jobs`, for a job under `label`. */
export function orderForm(draft: Draft, label: string): FormData {
  return formOf(ordered(draft, label));
}

/**
 * What an order of `draft` under `label` makes: two drafts that order the same make the
 * same job, which another order of it gives another take. The seed is the take's, and no
 * part of it. A file is the one that was chosen: chosen again, it is another.
 */
export function sameness(draft: Draft, label: string): string {
  const named = (pick: Pick) =>
    pick.kind === "file" ? `file:${pick.url}` : pickValue(pick);
  return JSON.stringify(
    ordered(draft, label, named).filter(([name]) => name !== "seed"),
  );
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

/** Whether two jobs take their time the same way: of one kind, made with the same file, sampled in as many steps or at the same size. */
function sameModel(a: Job, b: Job): boolean {
  return (
    a.kind === b.kind &&
    a.model?.unet === b.model?.unet &&
    a.model?.steps === b.model?.steps &&
    a.image_model?.unet === b.image_model?.unet &&
    a.image_model?.megapixels === b.image_model?.megapixels
  );
}

/** How long jobs like `like` usually took to generate: the median of the takes that were made of the jobs of its kind, its length and its model. */
export function usual(jobs: Job[], like: Job): number | null {
  const times = jobs
    .filter((job) => job.seconds === like.seconds && sameModel(job, like))
    .flatMap((job) => job.takes)
    .filter((take) => take.phase === "done")
    .map((take) => take.took.generating)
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

export function failureText(stage: Stage, kind: Kind = "video"): string {
  return stage === "comfyui" && kind === "still"
    ? "ComfyUI で静止画を作れませんでした"
    : FAILURES[stage];
}

export interface Status {
  /** Empty when the job needs no words: its video says it all. */
  text: string;
  tone: "busy" | "muted" | "danger" | "done";
}

/** What tells where a take stands: the take, or a job by the take it shows, with the kind of its job. */
export interface Standing {
  phase: Take["phase"];
  phase_since_unix: number;
  waiting_for: string[];
  failure: Take["failure"];
  took: Take["took"];
  kind: Kind;
}

/** Where a job or a take stands, in a few words. `usualSeconds` is how long such a video usually takes. */
export function status(
  job: Standing,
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
            : `（およそ ${clock(usualSeconds)}）`;
      return { text: `生成中 ${elapsed}${usually}`, tone: "busy" };
    }
    case "done":
      return { text: "", tone: "done" };
    case "cancelled":
      return { text: "止めました", tone: "muted" };
    case "failed":
      return {
        text: failureText(job.failure?.at ?? "interrupted", job.kind),
        tone: "danger",
      };
  }
}

/** Whether a take of any of the jobs is under way or waits. */
export function unfinished(jobs: Job[]): boolean {
  return jobs.some((job) => job.takes.some((take) => !finished(take.phase)));
}

/** Whether a take that is at `phase` has come to its end. */
export function finished(phase: Take["phase"]): boolean {
  return ["done", "failed", "cancelled"].includes(phase);
}

function slotName(slot: string | null): string {
  if (slot !== null && slot in PICTURES) {
    return pictureName(slot as Field);
  }
  const number = slot?.match(/^ref(\d+)$/)?.[1];
  return number ? `設定画 ${number} ` : "絵";
}

/** Why an order was refused, as something the user can act on. */
export function refusalText(
  error: string,
  slot: string | null,
  message: string,
  kind: Kind = "video",
): string {
  switch (error) {
    case "instruction_empty":
      return kind === "still"
        ? "どんな絵にするかを書いてください"
        : "どんな動画にするかを書いてください";
    case "stills_not_offered":
      return "この受付では静止画を作れません（設定に画像のモデルがありません）";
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
