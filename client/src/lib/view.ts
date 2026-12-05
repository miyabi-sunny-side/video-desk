import type {
  Background,
  Info,
  Job,
  Kind,
  Picture,
  RefImageSize,
  Shape,
  Stage,
  Take,
} from "./api";

export const BACKGROUND_OPTIONS: {
  value: Background;
  label: string;
  hint: string;
}[] = [
  {
    value: "scene",
    label: "風景一体",
    hint: "背景やカメラ回転も含めて一体生成する（既定）",
  },
  {
    value: "green",
    label: "透過色（緑）",
    hint: "クロマキー緑の単色背景でキャラの動きを優先する",
  },
  {
    value: "white",
    label: "単色（白）",
    hint: "白単色スタジオ背景で色被りなくキャラの動きを優先する",
  },
];

export function backgroundLabel(bg: Background | undefined): string {
  return (
    BACKGROUND_OPTIONS.find((option) => option.value === (bg ?? "scene"))
      ?.label ?? "風景一体"
  );
}
import { validateSpeechDraft } from "./speech";
import { blank, rowsOf, says, sent, sentAt, type DraftStep } from "./steps";
import {
  createModeFromJob,
  defaultQualityFor,
  qualityParams,
  qualityPresetFrom,
  takeQualityOpts,
  type CreateMode,
  type QualityPreset,
} from "./workbench";

/**
 * A picture chosen for a slot: a file the page holds, an asset from the local library, or one
 * that is gone. A picture of an earlier job, or a still it made, is held as a file of its own:
 * the form goes on with it when that job is deleted. A library asset deleted since it was
 * picked is gone.
 */
export type Pick =
  | { kind: "file"; file: File; url: string }
  | { kind: "asset"; id: string; name?: string }
  | { kind: "gone" };

/** A picture that is there to be shown: one that is not gone. */
export type Shown = Exclude<Pick, { kind: "gone" }>;

/** What the slots of a form hold, or of a job: where the order begins, where a video ends, and the reference pictures; of a still of steps, also those of each step after the first. */
export interface Pictures<T> {
  first: T | null;
  last: T | null;
  refs: T[];
  steps?: T[][];
}

/** A picture of a job the form takes a copy of: where it is served and the name the copy has. */
export interface Wanted {
  url: string;
  name: string;
}

/** One 24 fps reference video selected in the video creation form (`<Video 1>`..`<Video 3>`). */
export type RefVideoPick =
  | {
      source: "catalog";
      id: string;
      name: string;
      durationMs?: number;
      hasAudio?: boolean;
      useAudio: boolean;
    }
  | {
      source: "file";
      file: File;
      name: string;
      useAudio: boolean;
    }
  | {
      source: "url";
      url: string;
      name: string;
      useAudio: boolean;
    }
  | {
      source: "job";
      jobId: string;
      file: string;
      name: string;
      durationMs?: number;
      hasAudio?: boolean;
      useAudio: boolean;
    };

/** What the form holds. */
export interface Draft {
  /** What is ordered: a video, or a still. */
  kind: Kind;
  /** Of a video, what stays the whole video: the place, how things look, the camera. A still neither shows nor sends it, and keeps it for the next video. */
  setting: string;
  /** Of a video, its timeline: what happens, in its order. Of a still, its first row. */
  instruction: string;
  /** Of a video, send prompt(s) directly without calling the LLM (`---` lines split per-clip prompts). */
  raw?: boolean;
  seconds: number | "auto";
  shape: Shape;
  /** Background mode (`scene` default, or `green`/`white` solid backdrop). */
  background?: Background;
  /** Empty for a fresh seed. */
  seed: string;
  /** The primary name of the video model (first checked model). */
  model: string;
  /** The checked video models in offered order. Falls back to `[model]` when omitted. */
  models?: string[];
  /** The primary name of the image model a still is made with (first checked model). Empty where none is on offer. */
  imageModel: string;
  /** The checked image models in offered order. Falls back to `[imageModel]` when omitted. */
  imageModels?: string[];
  /** Director's creation mode (`gacha`, `keyframe`, or `cut`). */
  mode?: CreateMode;
  /** Video sampling step preset (defaults to mode's default: `2` for gacha and cut). */
  quality?: QualityPreset;
  /** Reference image resize mode for MiniMax H3 (`max` preserves up to 2048px; absent means default `match`). */
  ref_image_size?: RefImageSize;
  /** Pre-encoded RefMod bundle names attached to a video order (`MiniMaxH3RefModsLoader`). */
  refmods?: string[];
  /** Named video LoRAs attached to a video order (`video.loras`). */
  loras?: string[];
  /** Uploaded ControlNet motion-guide video file (dance mode). */
  controlVideo?: File | null;
  /** Remote URL or `job:<id>/<file>` reference for a ControlNet motion-guide video (dance mode). */
  controlVideoUrl?: string;
  /** Optional ControlNet strength override (`0.0..=2.0`) as entered text. */
  controlStrength?: string;
  /** Native 24 fps reference videos (`<Video 1>`..`<Video 3>`) for `MiniMaxH3ReferenceToVideo`. */
  refVideos?: RefVideoPick[];
  /** Uploaded BGM audio file. */
  bgmFile?: File | null;
  /** Remote HTTP(S)/YouTube URL or `job:<id>/<file>` reference for BGM audio. */
  bgmUrl?: string;
  /** Start offset in seconds for BGM audio as entered text (empty = 0). */
  bgmStart?: string;
  /** Uploaded locked lip-sync speech audio file. */
  speechFile?: File | null;
  /** Voice-studio (`voice_gen:<id>`) or job (`job:<id>/<file>`) speech reference. */
  speechRef?: string;
  /** Display label/filename of the attached speech track. */
  speechLabel?: string;
  /** Preview audio URL (proxied `/api/voice/...`, `/api/jobs/.../speech`, or blob URL). */
  speechAudioUrl?: string;
  /** Blob URL owned by this draft for an uploaded `speechFile` (revoked on replace/clear/destroy). */
  speechObjectUrl?: string;
  /** Known duration of the attached speech audio in seconds. */
  speechDurationSecs?: number;
  /** Optional dialogue transcript forwarded as LLM lip-sync hint and stored on the job. */
  speechText?: string;
  /** Optional speaker/character display name stored on the job. */
  speechCharacter?: string;
  /** Optional `irodori-server` voice id stored on the job. */
  speechVoiceId?: number;
  /** Start offset in seconds for locked speech audio as entered text (empty = 0). */
  speechStart?: string;
  /** How many rounds of the checked model(s) to queue at once (1, 3, or 5). */
  count?: number;
  /** When creating a Storyboard video cut bridging two keyframes: `[start_kf_id, end_kf_id]`. */
  between?: [string, string] | null;
  /** The picture the order begins from: the first frame of a video, and the picture a still changes. Both kinds share it. */
  first: Pick | null;
  /** The last frame of a video. A still leaves it out. */
  last: Pick | null;
  refs: Pick[];
  /** The rows of a still after its first, which is `instruction` and `refs`: a video leaves them out, and they stay for the next still. */
  steps: DraftStep[];
}

/** A place of the form a picture is put in: where the order begins from, where a video ends, or among the reference pictures. */
export type Place = "first" | "last" | "ref";

/** `parts` in the brackets the instruction quotes with: 「a」「b」. */
export function quoted(parts: string[]): string {
  return parts.map((part) => `「${part}」`).join("");
}

/** A place a picture can go: where the order begins from (the first frame of a video, the picture a still changes), the last frame of a video, or reference picture `ref` (from 0), of row `row` of a still (from 0; the first row's are the form's own). */
export type Target = "first" | "last" | { ref: number; row?: number };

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

/** What a job of `kind` makes is called: a video, or a still. */
export function kindName(kind: Kind): string {
  return kind === "still" ? "静止画" : "動画";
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
  const imageModel = info.default_image_model ?? "";
  return {
    mode: "gacha",
    kind: "video",
    setting: "",
    instruction: "",
    seconds: info.default_seconds,
    shape: "wide",
    seed: "",
    model: info.default_model,
    models: [info.default_model],
    imageModel,
    imageModels: imageModel ? [imageModel] : [],
    quality: defaultQualityFor("gacha"),
    count: 1,
    between: null,
    first: null,
    last: null,
    refs: [],
    steps: [],
  };
}

/** Whether a draft holds nothing the user wrote or picked: no words, seed or picture, in no row. */
export function untouched(draft: Draft): boolean {
  const written = [
    draft.setting,
    draft.instruction,
    draft.seed,
    draft.controlVideoUrl ?? "",
    draft.controlStrength ?? "",
    draft.bgmUrl ?? "",
    draft.bgmStart ?? "",
    draft.speechRef ?? "",
    draft.speechStart ?? "",
  ].some((text) => text.trim() !== "");
  const picked =
    draft.first ||
    draft.last ||
    draft.refs.length > 0 ||
    (draft.refmods?.length ?? 0) > 0 ||
    (draft.loras?.length ?? 0) > 0 ||
    (draft.refVideos?.length ?? 0) > 0 ||
    Boolean(draft.controlVideo) ||
    Boolean(draft.bgmFile) ||
    Boolean(draft.speechFile);
  return !written && !picked && draft.steps.every(blank);
}

/** What the form orders for a draft of `kind`: a still only where the desk offers stills. A still can be put back into the form of a desk whose settings name no image model any more. */
export function formKind(kind: Kind, info: Info): Kind {
  return info.image_models.length > 0 ? kind : "video";
}

/** How many reference pictures the order of the draft takes, in its row `row` for a still: a still counts the picture each row changes among its pictures, the one the row before made for a row after the first. */
export function refsRoom(draft: Draft, info: Info, row = 0): number {
  if (draft.kind !== "still") {
    return info.max_refs;
  }
  return info.max_still_pictures - (row > 0 || draft.first ? 1 : 0);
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

/** What a job is made with, for its details: the seed, once the prompt is there, and the model with how it is sampled, and how loud a video model makes the sound where it changes it. Without `seed` for a job whose takes tell their own. */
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
  const volume = model?.volume_db ?? 0;
  const sounded =
    model &&
    [
      `${model.steps} step`,
      model.sampler,
      model.scheduler,
      volume !== 0 && `音量 ${volume > 0 ? "+" : ""}${volume} dB`,
    ]
      .filter((part) => part)
      .join("・");
  return [
    seed && job.prompt !== null && `seed ${job.seed}`,
    model && `${model.name}（${sounded}）`,
    image && `${image.name}（${sampled}）`,
  ]
    .filter((part) => part)
    .join("・");
}

/**
 * A new draft from a job: its words and settings. Its pictures come as copies the page
 * fetches ({@link wanted}). The words are the ones the job was ordered with, whatever
 * prompt it was made with: ordered, they have the LLM write a new one. `model` and
 * `imageModel`: the ones the form shows, for a job whose own is not on offer, or that is of
 * the other kind.
 */
export function draftFrom(
  job: Job,
  info: Info,
  model: string,
  imageModel: string = info.default_image_model ?? "",
): Draft {
  const pickedModel = modelFor(job, info, model);
  const pickedImageModel = imageModelFor(job, info, imageModel);
  const shownTake = job.takes.find((take) => take.n === job.take);
  const draftQuality = shownTake ? takeQualityOpts(job, shownTake) : {};
  const mode = createModeFromJob(job);
  const directClips =
    job.kind === "video" &&
    job.wording === "given" &&
    (job.clip_prompts?.length ?? 0) > 1
      ? job.clip_prompts
      : null;
  return {
    mode,
    kind: job.kind,
    // a video from before the setting has all of its words in its timeline
    setting: directClips ? "" : (job.setting ?? ""),
    instruction: directClips ? directClips.join("\n---\n") : job.instruction,
    ...(directClips ? { raw: true } : {}),
    // a still or unoffered chained length falls back to an offered radio value
    seconds:
      job.kind === "still"
        ? info.default_seconds
        : job.auto_seconds && !directClips
          ? "auto"
          : !info.seconds.includes(job.seconds)
            ? info.default_seconds
            : job.seconds,
    shape: job.shape,
    ...(job.background && job.background !== "scene"
      ? { background: job.background }
      : {}),
    seed: "",
    model: pickedModel,
    models: [pickedModel],
    imageModel: pickedImageModel,
    imageModels: pickedImageModel ? [pickedImageModel] : [],
    quality:
      job.kind === "video"
        ? qualityPresetFrom({
            sample_steps: draftQuality.steps,
          })
        : "full",
    ...(job.kind === "video" && draftQuality.ref_image_size === "max"
      ? { ref_image_size: "max" as const }
      : {}),
    ...(job.kind === "video" && job.refmods && job.refmods.length > 0
      ? { refmods: [...job.refmods] }
      : {}),
    ...(job.kind === "video" && job.loras && job.loras.length > 0
      ? {
          loras: info.video_loras
            ? job.loras.filter((name) =>
                info.video_loras!.some((lora) => lora.name === name),
              )
            : [...job.loras],
        }
      : {}),
    ...(job.kind === "video" && job.control_video
      ? {
          controlVideo: null,
          controlVideoUrl: `job:${job.id}/${job.control_video.file}`,
          controlStrength: String(job.control_video.strength),
        }
      : {}),
    ...(job.kind === "video" && job.ref_videos && job.ref_videos.length > 0
      ? {
          refVideos: job.ref_videos.map((rv) => ({
            source: "job" as const,
            jobId: job.id,
            file: rv.file,
            name: rv.name ?? rv.file,
            durationMs: rv.duration_ms,
            hasAudio: Boolean(rv.has_audio),
            useAudio: Boolean(rv.use_audio),
          })),
        }
      : {}),
    ...(job.kind === "video" && job.bgm
      ? {
          bgmFile: null,
          bgmUrl: `job:${job.id}/${job.bgm.file}`,
          bgmStart:
            job.bgm.start_secs && job.bgm.start_secs > 0
              ? String(job.bgm.start_secs)
              : "",
        }
      : {}),
    ...(job.kind === "video" && job.speech
      ? {
          speechFile: null,
          speechRef: `job:${job.id}/${job.speech.file}`,
          speechLabel: job.speech.name ?? job.speech.file,
          speechAudioUrl: `/api/jobs/${job.id}/speech`,
          speechDurationSecs: job.speech.duration_secs,
          speechText: job.speech.text,
          speechCharacter: job.speech.character,
          speechVoiceId: job.speech.voice_id,
          speechStart:
            job.speech.start_secs && job.speech.start_secs > 0
              ? String(job.speech.start_secs)
              : "",
        }
      : {}),
    count: 1,
    between: job.between ?? null,
    first: null,
    last: null,
    refs: [],
    // the pictures of its steps come as copies, as its own do
    steps: (job.steps ?? []).map((step) => ({
      instruction: step.instruction,
      refs: [],
    })),
  };
}

/**
 * A new draft of a video that goes on from where a job's video ends: its length, its shape,
 * its model, its setting and its reference pictures, read as {@link draftFrom} reads them,
 * with no timeline and a fresh seed. The last frame goes where it begins, and the reference pictures come as
 * copies ({@link wanted}): the page puts them in.
 */
export function followFrom(
  job: Job,
  info: Info,
  model: string,
  imageModel?: string,
): Draft {
  const {
    controlVideo: _controlVideo,
    controlVideoUrl: _controlVideoUrl,
    controlStrength: _controlStrength,
    refVideos: _refVideos,
    bgmFile: _bgmFile,
    bgmUrl: _bgmUrl,
    bgmStart: _bgmStart,
    speechFile: _speechFile,
    speechRef: _speechRef,
    speechLabel: _speechLabel,
    speechAudioUrl: _speechAudioUrl,
    speechObjectUrl: _speechObjectUrl,
    speechDurationSecs: _speechDurationSecs,
    speechText: _speechText,
    speechCharacter: _speechCharacter,
    speechVoiceId: _speechVoiceId,
    speechStart: _speechStart,
    ...rest
  } = draftFrom(job, info, model, imageModel);
  return {
    ...rest,
    mode: "gacha",
    kind: "video",
    quality: defaultQualityFor("gacha"),
    count: 1,
    between: null,
    instruction: "",
    steps: [],
  };
}

/**
 * The pictures of a job the form takes copies of, in the slots they go in: a still began
 * from the picture it changed. Each copy is named as its picture was handed in (a picture
 * of an earlier version, which kept no name, by its file).
 */
export function wanted(job: Job): Pictures<Wanted> {
  const want = (picture: Picture): Wanted => ({
    url: `/api/jobs/${job.id}/pictures/${picture.file}`,
    name: picture.name ?? picture.file,
  });
  const begun = job.pictures.first ?? job.pictures.base;
  return {
    first: begun ? want(begun) : null,
    last: job.pictures.last ? want(job.pictures.last) : null,
    refs: job.pictures.refs.map(want),
    steps: job.steps?.map((step) => step.refs.map(want)),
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

/** Puts the pictures of a character among the reference pictures: after the ones there, or in their place (`dropped`), up to `max`. `left` did not fit. */
export function withCharacter(
  refs: Pick[],
  picks: Pick[],
  max: number,
  replace: boolean,
): { refs: Pick[]; left: Pick[]; dropped: Pick[] } {
  if (!replace) {
    return { ...addRefs(refs, picks, max), dropped: [] };
  }
  return { ...addRefs([], picks, max), dropped: refs };
}

/** The pictures among the files pasted or dropped, in their order: all of them where several go in at once, else the first. */
export function images(
  handed: { files: ArrayLike<File> } | null,
  many: boolean,
): File[] {
  const files = Array.from(handed?.files ?? []).filter((file) =>
    file.type.startsWith("image/"),
  );
  return many ? files : files.slice(0, 1);
}

function canonicalImageKey(raw: string): string {
  try {
    const parsed = new URL(raw);
    const match = parsed.pathname.match(/^\/(?:view|thumbs|files)\/(.+)$/);
    if (match) {
      return `${parsed.origin}/files/${match[1]}`;
    }
    return parsed.href;
  } catch {
    return raw;
  }
}

function unescapeHtmlAttr(text: string): string {
  return text.replace(/&amp;/g, "&");
}

/**
 * HTTP(S) image or depot URLs found in a drag-and-drop or clipboard payload (`text/uri-list`,
 * `text/html` `<a href>`/`<img src>`, or `text/plain` when every non-empty line is a URL).
 * Deduplicates depot viewer/thumbnail pairs that refer to the same file.
 */
export function imageUrls(
  handed: { getData?: (type: string) => string } | null,
  many: boolean,
): string[] {
  if (!handed?.getData) {
    return [];
  }
  const found: string[] = [];
  const pushUrl = (raw: string) => {
    const trimmed = raw.trim();
    if (/^https?:\/\/\S+$/i.test(trimmed)) {
      found.push(trimmed);
    }
  };
  const uriList = handed.getData("text/uri-list");
  if (uriList) {
    for (const line of uriList.split(/\r?\n/)) {
      const trimmed = line.trim();
      if (trimmed && !trimmed.startsWith("#")) {
        pushUrl(trimmed);
      }
    }
  }
  const html = handed.getData("text/html");
  if (html) {
    for (const match of html.matchAll(
      /<a\b[^>]*\bhref\s*=\s*["'](https?:\/\/[^"']+)["']/gi,
    )) {
      pushUrl(unescapeHtmlAttr(match[1]));
    }
    for (const match of html.matchAll(
      /<img\b[^>]*\bsrc\s*=\s*["'](https?:\/\/[^"']+)["']/gi,
    )) {
      pushUrl(unescapeHtmlAttr(match[1]));
    }
  }
  const plain = handed.getData("text/plain").trim();
  if (plain) {
    const lines = plain
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean);
    if (
      lines.length > 0 &&
      lines.every((line) => /^https?:\/\/\S+$/i.test(line))
    ) {
      for (const line of lines) {
        pushUrl(line);
      }
    }
  }
  const deduped: string[] = [];
  const seen = new Set<string>();
  for (const url of found) {
    const key = canonicalImageKey(url);
    if (!seen.has(key)) {
      seen.add(key);
      deduped.push(url);
    }
  }
  return many ? deduped : deduped.slice(0, 1);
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

/** The time a video of `duration` seconds is sent to, to show its last frame: the middle of that frame. `null` while its length is not known. */
export function lastFrameTime(duration: number, fps: number): number | null {
  if (!Number.isFinite(duration) || duration <= 0) {
    return null;
  }
  return frameTime(frameCount(duration, fps), fps);
}

/** The file name of a frame cut out of a job's video. */
export function frameName(jobId: string, frame: number): string {
  return `${jobId}-${String(frame).padStart(3, "0")}.png`;
}

/** The file name of the still take `n` of a job made, as the desk names one that is used next. */
export function stillName(jobId: string, n: number): string {
  return n > 1 ? `${jobId}-${n}.png` : `${jobId}.png`;
}

/** The name of the small copy the server keeps for a job's picture. */
export function thumbName(file: string): string {
  const dot = file.lastIndexOf(".");
  return `${dot < 0 ? file : file.slice(0, dot)}.thumb.jpg`;
}

/** Where the small copy of a chosen picture is. */
export function pickThumb(pick: Shown): string {
  switch (pick.kind) {
    case "file":
      return pick.url;
    case "asset":
      return `/api/assets/${encodeURIComponent(pick.id)}/thumb`;
  }
}

/** What a picture is sent as. A picture that is gone is never sent ({@link unready}): it stands for itself. */
function pickValue(pick: Pick): File | string {
  switch (pick.kind) {
    case "file":
      return pick.file;
    case "asset":
      return `asset:${pick.id}`;
    case "gone":
      return "gone";
  }
}

/** Splits direct-prompt text on standalone `---` separator lines into per-clip prompts when 2+ clips are given. */
function directClipsOf(text: string): string[] {
  const parts = text.split(/^\s*---\s*$/m).map((part) => part.trim());
  return parts.length >= 2 && parts.every((part) => part.length > 0)
    ? parts
    : [];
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
  // a still sends its rows that say something, with their pictures: the first is the order's own
  const [first, ...steps] = still
    ? sent(draft)
    : [{ instruction: draft.instruction, refs: draft.refs }];
  const fields: [string, File | string][] = [];
  if (still) {
    fields.push(["kind", "still"]);
  }
  const direct = !still && Boolean(draft.raw);
  const directClips = direct ? directClipsOf(first.instruction) : [];
  if (directClips.length >= 2) {
    for (const clip of directClips) {
      fields.push(["clip_prompt", clip]);
    }
  } else {
    // a video's setting where one is written: a still or direct prompt keeps it unsent
    if (!still && !direct && draft.setting.trim() !== "") {
      fields.push(["setting", draft.setting]);
    }
    if (direct) {
      fields.push(["raw", "true"]);
    }
    fields.push(["instruction", first.instruction]);
  }
  if (!still && directClips.length < 2) {
    fields.push(["seconds", String(draft.seconds)]);
  }
  if (!still || !draft.first) {
    fields.push(["shape", draft.shape]);
  }
  if (draft.background && draft.background !== "scene") {
    fields.push(["background", draft.background]);
  }
  if (draft.seed.trim() !== "") {
    fields.push(["seed", draft.seed.trim()]);
  }
  const picture = (field: string, pick: Pick) => {
    fields.push([field, value(pick)]);
  };
  for (const place of ["first", "last"] as const) {
    const field = fieldOf(place, draft.kind);
    const pick = draft[place];
    if (field && pick) {
      picture(field, pick);
    }
  }
  for (const pick of first.refs) {
    picture("ref", pick);
  }
  // each step after the first begins with its words, and its pictures follow it
  for (const step of steps) {
    fields.push(["step", step.instruction]);
    for (const pick of step.refs) {
      picture("ref", pick);
    }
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

/** The slot of the first picture of the form that is gone and would be sent, named as the server names slots but with the rows numbered as the form has them. `null` when none is. */
function goneSlot(draft: Draft): string | null {
  for (const place of ["first", "last"] as const) {
    const field = fieldOf(place, draft.kind);
    if (field && draft[place]?.kind === "gone") {
      return field;
    }
  }
  // a still sends the rows that say something; a video, its first alone
  const rows = rowsOf(draft);
  for (const n of draft.kind === "still" ? sentAt(draft) : [0]) {
    const at = rows[n].refs.findIndex((pick) => pick.kind === "gone");
    if (at >= 0) {
      return n === 0 ? `ref${at + 1}` : `step${n + 1}-ref${at + 1}`;
    }
  }
  return null;
}

/** The slot of the form that `slot`, as the server names it of an order of a still, stands for: the order numbers the rows it is sent, `at` (from {@link sentAt}) where they stand in the form. Another slot is as it is. */
export function formSlot(slot: string | null, at: number[]): string | null {
  const stepped = slot?.match(/^step([1-9]\d*)-ref([1-9]\d*)$/);
  const first = slot?.match(/^ref([1-9]\d*)$/);
  const [step, ref] = stepped
    ? [Number(stepped[1]) - 1, stepped[2]]
    : first
      ? [0, first[1]]
      : [-1, ""];
  const row = at[step];
  if (row === undefined) {
    return slot;
  }
  return row === 0 ? `ref${ref}` : `step${row + 1}-ref${ref}`;
}

/** The place of the form that holds the picture of `slot`, as the server names it: a still sends the picture a video begins with as the one it changes. `null` for a slot the form does not have. */
export function goneAt(slot: string | null): Target | null {
  if (slot === "first" || slot === "base") {
    return "first";
  }
  if (slot === "last") {
    return "last";
  }
  const stepped = slot?.match(/^step([1-9]\d*)-ref([1-9]\d*)$/);
  if (stepped) {
    const [step, ref] = [Number(stepped[1]), Number(stepped[2])];
    return step > 1 ? { row: step - 1, ref: ref - 1 } : null;
  }
  const number = Number(slot?.match(/^ref([1-9]\d*)$/)?.[1] ?? 0);
  return number > 0 ? { ref: number - 1 } : null;
}

/** Why the form cannot be ordered as it is, where the page knows before the server is asked. */
export function unready(draft: Draft, info: Info): string | null {
  const gone = goneSlot(draft);
  if (gone !== null) {
    return goneText(gone);
  }
  // the reference pictures stay in the form when what is ordered is changed, and a
  // picture to change takes the place of one: more may be there than this order takes. A
  // still's first row that says nothing is not sent, nor its pictures
  const room = refsRoom(draft, info);
  const held = draft.kind === "still" && !says(draft) ? 0 : draft.refs.length;
  const over = held - room;
  if (over > 0) {
    const based =
      draft.kind === "still" && draft.first
        ? `${placeName("first", "still")}が在る時、`
        : "";
    return `${based}設定画は ${room} 枚までです（${over} 枚を外してください）`;
  }
  if (
    draft.kind === "video" &&
    draft.mode === "dance" &&
    !draft.controlVideo &&
    !draft.controlVideoUrl?.trim()
  ) {
    return "お手本動画（ファイルまたは URL）を指定してください";
  }
  if (draft.kind === "video") {
    const speechProblem = validateSpeechDraft(draft);
    if (speechProblem !== null) {
      return speechProblem;
    }
  }
  return null;
}

/** The checked models of `draft` for its current kind. */
export function draftModels(draft: Draft): string[] {
  if (draft.kind === "still") {
    if (draft.imageModels && draft.imageModels.length > 0) {
      return draft.imageModels;
    }
    return draft.imageModel ? [draft.imageModel] : [];
  }
  if (draft.models && draft.models.length > 0) {
    return draft.models;
  }
  return draft.model ? [draft.model] : [];
}

/** The fields of an order of `draft` under `label`. */
function ordered(
  draft: Draft,
  label: string,
  value?: (pick: Pick) => File | string,
): [string, File | string][] {
  const fields: [string, File | string][] = [
    ...told(draft, value),
    ["label", label],
  ];
  const models = draftModels(draft);
  if (models.length > 1) {
    for (const name of models) {
      fields.push(["models", name]);
    }
  } else {
    fields.push(["model", models[0] ?? ""]);
  }
  if (draft.kind === "video") {
    const q = qualityParams(draft.quality ?? "full", draft.ref_image_size);
    if (q.steps !== undefined) {
      fields.push(["steps", String(q.steps)]);
    }
    if (q.ref_image_size === "max") {
      fields.push(["ref_image_size", "max"]);
    }
    for (const name of draft.refmods ?? []) {
      fields.push(["refmod", name]);
    }
    for (const name of draft.loras ?? []) {
      fields.push(["lora", name]);
    }
    for (const rv of draft.refVideos ?? []) {
      if (rv.source === "file") {
        fields.push(["ref_video", rv.file]);
      } else if (rv.source === "catalog") {
        fields.push(["ref_video", `catalog:${rv.id}`]);
      } else if (rv.source === "job") {
        fields.push(["ref_video", `job:${rv.jobId}/${rv.file}`]);
      } else {
        fields.push(["ref_video_url", rv.url]);
      }
      fields.push(["ref_video_audio", rv.useAudio ? "true" : "false"]);
    }
    if (draft.mode === "dance") {
      if (draft.controlVideo) {
        fields.push(["control_video", draft.controlVideo]);
      } else if (draft.controlVideoUrl?.trim()) {
        fields.push(["control_video_url", draft.controlVideoUrl.trim()]);
      }
      if (draft.controlStrength?.trim()) {
        fields.push(["control_strength", draft.controlStrength.trim()]);
      }
      if (draft.bgmFile) {
        fields.push(["bgm", draft.bgmFile]);
      } else if (draft.bgmUrl?.trim()) {
        fields.push(["bgm_url", draft.bgmUrl.trim()]);
      }
      if (draft.bgmStart?.trim()) {
        fields.push(["bgm_start", draft.bgmStart.trim()]);
      }
    }
    if (draft.speechFile) {
      fields.push(["speech", draft.speechFile]);
    } else if (draft.speechRef?.trim()) {
      fields.push(["speech", draft.speechRef.trim()]);
    }
    if (draft.speechFile || draft.speechRef?.trim()) {
      if (draft.speechStart?.trim()) {
        fields.push(["speech_start", draft.speechStart.trim()]);
      }
      if (draft.speechText?.trim()) {
        fields.push(["speech_text", draft.speechText.trim()]);
      }
      if (draft.speechCharacter?.trim()) {
        fields.push(["speech_character", draft.speechCharacter.trim()]);
      }
      if (draft.speechVoiceId && draft.speechVoiceId > 0) {
        fields.push(["speech_voice_id", String(draft.speechVoiceId)]);
      }
    }
  }
  if ((draft.count ?? 1) > 1) {
    fields.push(["count", String(draft.count)]);
  }
  if (draft.kind === "video" && draft.mode === "cut") {
    fields.push(["cut", "true"]);
  }
  if (draft.kind === "video" && draft.between) {
    fields.push(["between_first", draft.between[0]]);
    fields.push(["between_last", draft.between[1]]);
  }
  return fields;
}

/** The body of `POST /api/jobs`, for a job under `label`. */
export function orderForm(
  draft: Draft,
  label: string,
  _info?: Info | null,
): FormData {
  return formOf(ordered(draft, label));
}

/**
 * What an order of `draft` under `label` makes: two drafts that order the same make the
 * same job, which another order of it gives another take. The seed, the model(s), rounds count
 * and the draft quality overrides are the take's, and no part of it: another model or quality
 * makes a take on the same job. A file is the one that was chosen: chosen again, it is another.
 */
export function sameness(draft: Draft, label: string): string {
  const named = (pick: Pick) =>
    pick.kind === "file" ? `file:${pick.url}` : pickValue(pick);
  return JSON.stringify(
    ordered(draft, label, named)
      .filter(
        ([name]) =>
          name !== "seed" &&
          name !== "model" &&
          name !== "models" &&
          name !== "steps" &&
          name !== "megapixels" &&
          name !== "ref_image_size" &&
          name !== "count",
      )
      .map(([name, val]) => [
        name,
        val instanceof File
          ? `file:${val.name}:${val.size}:${val.lastModified}`
          : val,
      ]),
  );
}

/** The model a take of `draft` is added with, by its name: the video model, or the image model of a still. */
export function draftModel(draft: Draft): string {
  return draftModels(draft)[0] ?? "";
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

/** What a take is made with, as far as it tells how long it takes. */
export interface Timed {
  model: Take["model"];
  image_model: Take["image_model"];
  sample_steps?: Take["sample_steps"];
  megapixels?: Take["megapixels"];
  ref_image_size?: Take["ref_image_size"];
  upscaled_from?: Take["upscaled_from"];
  cutout_from?: Take["cutout_from"];
  upscale?: Take["upscale"];
  upscale_megapixels?: Take["upscale_megapixels"];
  upscale_preset?: Take["upscale_preset"];
}

/** Resolves a `Job` to its shown take because per-take overrides (`upscaled_from`, `upscale`, `sample_steps`, `megapixels`) live on `takes`. */
function timedOf(made: Timed | Job): Timed {
  if ("takes" in made) {
    return made.takes.find((take) => take.n === made.take) ?? made;
  }
  return made;
}

/** Which kind of GPU pass a take runs: cutout, pure upscale, two-stage refine->upscale, or normal generation. */
function passKind(take: Timed): "cutout" | "upscale" | "finish" | "generate" {
  if (take.cutout_from !== undefined) {
    return "cutout";
  }
  if (take.upscaled_from !== undefined) {
    return "upscale";
  }
  if (take.upscale || take.upscale_megapixels !== undefined) {
    return "finish";
  }
  return "generate";
}

/** Effective video sampling step count for a take (explicit draft override, else model default). */
function videoSteps(take: Timed): number | undefined {
  return take.sample_steps ?? take.model?.steps;
}

/** Whether two takes take their time the same way: same pass kind, resolution/upscale target, and (when running a generator) same model file and sampling steps. */
function sameWork(a: Timed, b: Timed): boolean {
  const kind = passKind(a);
  if (kind !== passKind(b)) {
    return false;
  }
  if (kind === "cutout") {
    return true;
  }
  if (kind === "upscale") {
    // Pure upscaling depends on clip length (`job.seconds`), source resolution,
    // target megapixels, and upscale preset (e.g. SeedVR2 vs SPAN) — not the original video model.
    return (
      (a.megapixels ?? null) === (b.megapixels ?? null) &&
      (a.upscale_megapixels ?? null) === (b.upscale_megapixels ?? null) &&
      (a.upscale_preset ?? null) === (b.upscale_preset ?? null)
    );
  }
  if (kind === "finish") {
    // Two-stage refine -> upscale runs both the video generator and the chosen upscaler preset.
    return (
      a.model?.unet === b.model?.unet &&
      videoSteps(a) === videoSteps(b) &&
      (a.megapixels ?? null) === (b.megapixels ?? null) &&
      (a.ref_image_size ?? "match") === (b.ref_image_size ?? "match") &&
      Boolean(a.upscale) === Boolean(b.upscale) &&
      (a.upscale_megapixels ?? null) === (b.upscale_megapixels ?? null) &&
      (a.upscale_preset ?? null) === (b.upscale_preset ?? null)
    );
  }
  return (
    a.model?.unet === b.model?.unet &&
    videoSteps(a) === videoSteps(b) &&
    (a.megapixels ?? null) === (b.megapixels ?? null) &&
    (a.ref_image_size ?? "match") === (b.ref_image_size ?? "match") &&
    a.image_model?.unet === b.image_model?.unet &&
    a.image_model?.megapixels === b.image_model?.megapixels
  );
}

/** How many steps a job is made in: a still of steps has one more than those after its first. */
function stepsOf(job: Job): number {
  return 1 + (job.steps?.length ?? 0);
}

/** How long a take of `like` made with the same work as `made` (the take `like` shows, unless another is named) usually took to generate: the median of matching completed takes of the same kind, length, and still step count. */
export function usual(
  jobs: Job[],
  like: Job,
  made: Timed | Job = like,
): number | null {
  const target = timedOf(made);
  const times = jobs
    .filter(
      (job) =>
        job.kind === like.kind &&
        job.seconds === like.seconds &&
        stepsOf(job) === stepsOf(like),
    )
    .flatMap((job) => job.takes)
    .filter((take) => take.phase === "done" && sameWork(take, target))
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
  /** How often its graph was queued in ComfyUI: more than once, it was sent again. */
  sends?: number;
  /** Whether a two-stage refine -> upscale take is currently in its Stage 2 SeedVR2 pass. */
  upscaling?: boolean;
  /** Source take number when this take is a BEN3 background-removed cutout. */
  cutout_from?: number;
  /** Target megapixels of a SeedVR2 upscale take (e.g. `1.0`). */
  upscale_megapixels?: number;
  /** Number of chained clips when a video runs via `H3-Motion-Context`. */
  chain_clips?: number;
  /** Completed intermediate clips so far while generating a chained video. */
  midway?: string[];
  kind: Kind;
}

/** What a take waits for while ComfyUI, stuck with it, is started anew. */
const RESTART = "ComfyUI restart";

/** What a waiting take says that it waits for: busy jobs or ComfyUI restarting. */
function waitingFor(names: string[]): string {
  if (names.includes(RESTART)) {
    return "ComfyUI を起こし直しています";
  }
  return `${names.join("・")} の仕事が終わるのを待っています`;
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
      const handing =
        job.took.swapping === null
          ? "準備しています"
          : "モデルを入れ替えています";
      return {
        text:
          job.waiting_for.length > 0 ? waitingFor(job.waiting_for) : handing,
        tone: "busy",
      };
    }
    case "generating": {
      const elapsed = clock(nowUnix - job.phase_since_unix);
      if (job.cutout_from !== undefined) {
        return { text: `背景除去中 ${elapsed}`, tone: "busy" };
      }
      if (job.upscaling) {
        const label =
          job.upscale_megapixels !== undefined
            ? `${job.upscale_megapixels}MP 化中`
            : "2 倍化中";
        return { text: `${label} ${elapsed}`, tone: "busy" };
      }
      // after a swap the model is loaded first: the usual time does not tell how long
      const usually =
        job.took.swapping !== null
          ? "（モデルの読み込みを含む）"
          : usualSeconds === null
            ? ""
            : `（およそ ${clock(usualSeconds)}）`;
      const again = (job.sends ?? 0) > 1 ? "送り直して" : "";
      const clips = job.kind === "video" ? (job.chain_clips ?? 1) : 1;
      const clipTag =
        clips > 1
          ? `（${Math.min((job.midway?.length ?? 0) + 1, clips)}/${clips}）`
          : "";
      return {
        text: `${again}生成中${clipTag} ${elapsed}${usually}`,
        tone: "busy",
      };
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
  const stepped = slot?.match(/^step(\d+)-ref(\d+)$/);
  if (stepped) {
    return `${stepped[1]} 行目の設定画 ${stepped[2]} `;
  }
  const anchor = slot?.match(/^anchor_(\d+)$/)?.[1];
  if (anchor) {
    return `アンカー ${anchor} `;
  }
  const number = slot?.match(/^ref(\d+)$/)?.[1];
  return number ? `設定画 ${number} ` : "絵";
}

/** What is said of the picture of `slot` that is gone: the form keeps its place to choose another. */
function goneText(slot: string | null): string {
  return `${slotName(slot)}の絵が無くなっています。選び直すか、外してください`;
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
    case "picture_gone":
      return goneText(slot);
    case "not_refinable":
      return "この候補は清書できません（標準ステップ数より少ない下書きの完成動画で使えます）";
    case "upscale_not_offered":
      return "この受付では 2 倍高解像度化の設定がありません";
    case "no_such_upscale_preset":
      return "その清書設定は選べなくなりました。清書設定を選び直してください";
    case "not_upscalable":
      return "この候補は 2 倍高解像度化できません";
    case "milestone_archived":
      return "絵コンテ採用済みの仕事は保管庫へ送れません";
    case "clip_prompt_empty":
      return "空のクリッププロンプトがあります";
    case "too_many_clips":
      return "クリップ数が多すぎます";
    case "clip_prompts_conflict":
      return "単一プロンプトとクリップ別プロンプトは同時に指定できません";
    case "too_many_refmods":
      return "RefMod は 8 個まで選べます";
    case "invalid_refmod":
      return "RefMod 名は半角英数字・_・- のみ 64 文字以内で入力してください";
    case "refmod_empty":
      return "RefMod を作るには設定画を 1 枚以上入れてください";
    case "refmod_not_allowed":
      return "この RefMod は現在の設定ディレクトリ外のため操作できません";
    case "refmod_not_managed":
      return "この RefMod は組込みサンプルのため名前を変更できません";
    case "refmod_exists":
      return "同じ名前の RefMod がすでにあります";
    case "no_such_lora":
      return "指定した LoRA は設定にありません";
    case "auto_seconds_needs_llm":
      return "長さの「おまかせ」は AI プロンプト作成時のみ使えます（そのまま送るをオフにしてください）";
    case "ripple_not_offered":
      return "この受付ではコマ編集（H3 Ripple）の設定がありません";
    case "not_video":
    case "not_done":
      return "完成した動画テイクに対してのみコマ編集を実行できます";
    case "picture":
      return `${slotName(slot)}を読めません（PNG・JPEG・WebP の絵を選んでください）`;
    case "speech_unusable":
      return message
        ? `セリフ音声を読めません（${message}）`
        : "セリフ音声を読めません（WAV・MP3・FLAC・OGG・M4A を選んでください）";
    case "too_many_ref_videos":
      return "参照動画は最大 3 本までです";
    case "ref_video_unusable":
      return message
        ? `参照動画を読めません（${message}）`
        : "参照動画を読めません（MP4 等の動画ファイルを選んでください）";
    case "speech_start_out_of_range":
      return "セリフ音声の開始秒は 0 以上の数値で入力してください";
    case "voice_studio_not_offered":
      return "この受付では声工房（irodori-server）の連携設定がありません";
    case "voice_studio_error":
      return message
        ? `声工房と通信できませんでした（${message}）`
        : "声工房と通信できませんでした";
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
