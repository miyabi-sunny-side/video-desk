export type Phase =
  | "queued"
  | "writing"
  | "waiting"
  | "generating"
  | "done"
  | "failed"
  | "cancelled";
export type Shape = "wide" | "tall" | "square";
export type Background = "scene" | "green" | "white";
export type RefImageSize = "match" | "max";
export type Stage = "llm" | "gpu" | "comfyui" | "interrupted";

export interface Picture {
  file: string;
  width: number;
  height: number;
  /** The name of the file it was handed in as. Not in the records of older versions. */
  name?: string;
  /** The local asset id it was saved under or chosen from. */
  asset?: string;
}

/** A video model on offer, and how it is sampled. */
export interface Model {
  /** What the page calls it. */
  name: string;
  unet: string;
  steps: number;
  sampler: string;
  scheduler: string;
  /** How far the sound of its videos is turned up or down, in dB. `GET /api/info` gives it for every model; a job's record only where it is not 0. */
  volume_db?: number;
}

/** An image model on offer, for stills, and how it is sampled. */
export interface ImageModel {
  /** What the page calls it. */
  name: string;
  /** Which of ComfyUI's image nodes it is made for. */
  family: "minimax-h3-image" | "p-h3-image" | "qwen-image-2.1";
  unet: string;
  text_encoder: string;
  vae: string;
  sampler: string;
  /** The steps and the scheduler of a model that is sampled in steps, the sigmas of one that is sampled along them. */
  steps: number | null;
  scheduler: string | null;
  sigmas: number[] | null;
  /** How large a still is made, in megapixels. */
  megapixels: number;
  /** How far a `qwen-image-2.1` model is led by the prompt; 1 when there is none. */
  cfg?: number;
  /** The weights that make the picture in the place of the VAE, for a `qwen-image-2.1` model. */
  pixel_head?: string;
  /** The LoRAs a `qwen-image-2.1` model is loaded with. */
  loras?: { file: string; strength: number }[];
}

/** What a job makes. */
export type Kind = "video" | "still";

/** How long each step of a take took, in seconds. */
export interface Took {
  /** How long the LLM took to write the prompt the take waited for; `null` for a take that found it written. */
  writing: number | null;
  waiting: number | null;
  /** How long ComfyUI took to let go of another model, set from the moment it is asked; `null` when it held none. */
  swapping: number | null;
  generating: number | null;
}

/** One making of a job: its words, pictures and prompt, with a seed of its own. */
export interface Take {
  /** Its number in the job, from 1. A deleted take's number is not given again. */
  n: number;
  seed: number;
  phase: Phase;
  phase_since_unix: number;
  waiting_for: string[];
  failure: { at: Stage; message: string } | null;
  /** How often its graph was queued in ComfyUI: more than once when ComfyUI lost it or got stuck with it. */
  sends?: number;
  /** What it made, once it is done. */
  video: string | null;
  took: Took;
  /** It was under way when it was stopped, and ends as cancelled. */
  stopping?: boolean;
  /** It was under way when it was deleted, and goes once it ends. */
  discard?: boolean;
  /** The video model it is made with: the one it was added with, or the job's; `null` as for the job. */
  model: Model | null;
  /** The image model a still's take is made with, in the same way. */
  image_model: ImageModel | null;
  /** For a still of steps, what each step before the last made on its way, in their order: served at `/api/jobs/{id}/takes/{n}/midway/{k}`, from 1. Absent for one step. */
  midway?: string[];
  /** For a still, the prompt of its first step it is sent, in the tags of its image model; absent before it is written. */
  prompt?: string;
  /** Video sampling steps override when different from the model default (e.g. 2 or 4 for fast drafts). */
  sample_steps?: number;
  /** Video megapixels override when different from the desk default (e.g. 0.2 or 0.1 for rapid drafts). */
  megapixels?: number;
  /** Reference image resize mode for MiniMax H3 (`max` keeps up to 2048px detail; absent means default `match`). */
  ref_image_size?: RefImageSize;
  /** Draft take number this take was refined from (`undefined`: generated anew). */
  refined_from?: number;
  /** Source take number when this take is a 2x SeedVR2 upscale of an earlier take. */
  upscaled_from?: number;
  /** Source take number when this take is a BEN3 background-removed cutout of an earlier still take. */
  cutout_from?: number;
  /** Whether this take chains full-step generation into 2x SeedVR2 upscaling in two stages. */
  upscale?: boolean;
  /** Target megapixels for SeedVR2 upscaling (e.g. `1.0`). When `upscaled_from` is absent, runs two-stage refine -> 1MP. */
  upscale_megapixels?: number;
  /** Named upscaling preset used for this take. */
  upscale_preset?: string;
  /** Whether a two-stage refine -> 1MP take is currently running its Stage 2 SeedVR2 pass. */
  upscaling?: boolean;
}

/** Provenance of a keyframe candidate/still extracted directly from a video take. */
export interface FrameSource {
  job_id: string;
  take: number;
  time_secs?: number;
}

/** One edited anchor frame stored on an H3 Ripple video retake job. */
export interface RippleAnchor {
  frame: number;
  time_secs: number;
  file: string;
  name?: string;
}

/** Self-contained H3 Ripple frame-edit propagation specification stored on a video job. */
export interface RippleSpec {
  video_file: string;
  width: number;
  height: number;
  total_frames: number;
  anchors: RippleAnchor[];
}

/** One anchor input passed to `rippleTake` (either an uploaded PNG/JPG or `still:<id>` / `asset:<id>`). */
export interface RippleAnchorInput {
  source: File | string;
  timeSecs: number;
  frame?: number;
}

/** ControlNet motion-guide video attached to a video job. */
export interface ControlVideo {
  file: string;
  name?: string;
  source_url?: string;
  width: number;
  height: number;
  frames: number;
  seconds: number;
  strength: number;
}

/** BGM audio track muxed onto finished takes of a video job. */
export interface Bgm {
  file: string;
  name?: string;
  source_url?: string;
  start_secs?: number;
}

/** Locked lip-sync speech audio attached to a video job. */
export interface Speech {
  file: string;
  name?: string;
  text?: string;
  character?: string;
  voice_id?: number;
  generation_id?: number;
  duration_secs?: number;
  start_secs?: number;
}

/** A step of a still after its first: it changes the picture the step before it made. */
export interface Step {
  instruction: string;
  refs: Picture[];
  /** What the image model is given for it, once it is written. */
  prompt: string | null;
  /** For a still of templates, the image model of its template: its takes are made with it. */
  model?: ImageModel;
}

/** A job: what is made, once over, and its takes. Beside its own fields it has those of the take it shows (`take`), as a page that shows one making of a job reads them. */
export interface Job {
  id: string;
  created_unix: number;
  /** What the user wrote: of a video, its timeline. */
  instruction: string;
  /** Of a video, what stays the whole video, written apart from its timeline: absent when none was, and for the jobs from before. */
  setting?: string;
  raw: boolean;
  seconds: number;
  shape: Shape;
  /** Background mode (`green`/`white` for character-focused solid backdrop; absent for default `scene`). */
  background?: Background;
  /** The seed of the take it shows. */
  seed: number;
  pictures: {
    first: Picture | null;
    last: Picture | null;
    /** The picture a still changes. */
    base: Picture | null;
    refs: Picture[];
  };
  /** Where the take it shows stands. */
  phase: Phase;
  phase_since_unix: number;
  waiting_for: string[];
  failure: { at: Stage; message: string } | null;
  /** How often the graph of the take it shows was queued in ComfyUI. */
  sends?: number;
  /** The prompt every take is made from, once it is written. */
  prompt: string | null;
  /** Per-clip prompts for a chained long video (`H3-Motion-Context`). Absent for single-clip videos and stills. */
  clip_prompts?: string[];
  /** Number of sequential Motion Context clips when this video chains more than one clip. */
  chain_clips?: number;
  /** Completed intermediate clip files while a chained take is generating (or step pictures of a still). */
  midway?: string[];
  /** How it comes by its prompt: `given` when the prompt came with the order, beside the instruction. */
  wording: "written" | "given";
  /** What the take it shows made. */
  video: string | null;
  took: Took;
  /** The id of the label the job is under. */
  label: string;
  /** The video model of the take it shows; `null` for a job from before there was a choice, and for a still. */
  model: Model | null;
  /** What it makes. A still has no length (`seconds` is 0), and `video` names its picture. */
  kind: Kind;
  /** The image model of the take a still shows. */
  image_model: ImageModel | null;
  /** For a still of steps, those after the first, which is the job's own words, pictures and prompt. Absent for one step. */
  steps?: Step[];
  /** For a still made of templates of its label, their ids in the order of its steps: each step has the model of its template, and its takes no other. */
  templates?: string[];
  /** Its takes, by their numbers. */
  takes: Take[];
  /** The take the user chose to be its video; `null` until one is chosen. */
  chosen: number | null;
  /** The take that is its video, which an export joins and `/video` serves: the chosen one, or the first that was made. `null` while none was made. */
  using: number | null;
  /** The take whose fields the job has beside its own: the one it uses, or the one furthest on its way. */
  take: number;
  /** The number the newest take was given. */
  last_take: number;
  /** Pinned to the label's Storyboard (keyframe still or confirmed cut). Absent when false. */
  milestone?: boolean;
  /** Explicitly created as a production video cut (`本動画カット`) rather than a rough video (`ラフ動画`). Absent when false. */
  cut?: boolean;
  /** Manually moved into the label's archive (`保管庫`). Absent when false. */
  archived?: boolean;
  /** For a Storyboard video cut bridging two keyframes: `[start_keyframe_id, end_keyframe_id]`. */
  between?: [string, string];
  /** Provenance video take when extracted directly as a keyframe candidate/still. */
  source?: FrameSource;
  /** Whether the shown take is currently in Stage 2 (SeedVR2) of a two-stage finish. */
  upscaling?: boolean;
  /** Whether the shown take chains full-step generation into 2x SeedVR2 upscaling in two stages. */
  upscale?: boolean;
  /** Target megapixels when the shown take targets a SeedVR2 resolution (e.g. `1.0`). */
  upscale_megapixels?: number;
  /** Named upscaling preset used for the shown take. */
  upscale_preset?: string;
  /** Pre-encoded RefMod names applied to this video job (`MiniMaxH3RefModsLoader`). */
  refmods?: string[];
  /** Named video LoRAs applied to this video job (`LoraLoaderModelOnly`). */
  loras?: string[];
  /** ControlNet motion-guide video attached to this video job. */
  control_video?: ControlVideo;
  /** Native 24 fps reference videos (`<Video 1>`..`<Video 3>`) attached to this video job. */
  ref_videos?: JobRefVideo[];
  /** BGM audio track muxed onto finished takes of this video job. */
  bgm?: Bgm;
  /** Locked lip-sync speech audio attached to this video job. */
  speech?: Speech;
  /** Optional H3 Ripple frame-edit propagation spec (1..=2 edited anchor frames). */
  ripple?: RippleSpec;
  /** Whether the video length was chosen automatically by the LLM (`seconds=auto`). */
  auto_seconds?: boolean;
}

/** A tab the jobs are sorted under. */
export interface Label {
  id: string;
  name: string;
  /** How many jobs are under it. */
  jobs: number;
  /** How many of them are finished videos: the ones an export joins. */
  videos: number;
}

/** What a label keeps of a still that came out well, to make it again from another picture: the prompt its image model was sent, the model, and the reference pictures. */
export interface Template {
  id: string;
  name: string;
  /** What the image model is sent, as it is: no LLM writes it again. */
  prompt: string;
  /** The name of the image model it is made with; `null` while the desk offers none. */
  model: string | null;
  /** Its model is on offer now. */
  offered: boolean;
  /** Its reference pictures, served at `/api/labels/{label}/templates/{id}/pictures/{file}`. */
  refs: Picture[];
}

/** The templates a label orders a still of a frame in, in the order of the steps, and how many takes: what it keeps of them for the next time. */
export interface Flow {
  templates: string[];
  takes: number;
}

/** Where the joining of a label's videos stands. */
export type ExportPhase = "joining" | "done" | "failed";
/** Where it stopped. */
export type ExportStage = "join" | "changed";

/** The last export of a label: its videos joined into one MP4 ready for download. */
export interface Export {
  phase: ExportPhase;
  /** How many videos are joined. */
  videos: number;
  started_unix: number;
  /** Where the joined MP4 is served for download, once it is ready. */
  download?: string | null;
  /** Suggested download filename, once it is ready. */
  filename?: string | null;
  failure: { at: ExportStage; message: string } | null;
}

export interface UpscalePreset {
  name: string;
  kind: "seedvr2" | "model" | "relay_vsr" | "recavsr" | "kandinsky_vsr";
}

export interface VideoLora {
  name: string;
  orbit: boolean;
}

export interface Info {
  seconds: number[];
  default_seconds: number;
  max_refs: number;
  /** Frames per second of the videos. */
  fps: number;
  /** Whether the server can join videos: it found ffmpeg. */
  ffmpeg: boolean;
  /** The video models on offer. */
  models: Model[];
  /** The name of the one offered first: the first of the settings. */
  default_model: string;
  /** The image models on offer. None: the desk makes videos only. */
  image_models: ImageModel[];
  /** The name of the one offered first for a still: the first of the settings. */
  default_image_model: string | null;
  /** How many pictures one still takes, the one to change among them: in each step of it. */
  max_still_pictures: number;
  /** How many steps one still may be ordered in. */
  max_steps: number;
  /** How many takes a still of templates may be ordered in. */
  max_takes: number;
  /** Default resolution of generated videos, in megapixels. */
  video_megapixels: number;
  /** Maximum native 24 fps reference videos per video job (`<Video 1>`..`<Video 3>`). */
  max_ref_videos?: number;
  /** Whether 2x SeedVR2 video upscaling is configured on this desk. */
  upscale: boolean;
  /** Whether Kandinsky ImageSR 2.0 still upscaling (`image.upscale`) is configured on this desk. */
  still_upscale?: boolean;
  /** Whether BEN3 still background removal (`image.background_removal`) is configured on this desk. */
  still_background_removal?: boolean;
  /** Optional video LoRAs configured on this desk (`video.loras`). */
  video_loras?: VideoLora[];
  /** Whether Fun ControlNet 2.0 motion video is configured (`video.controlnet`). */
  controlnet?: boolean;
  /** Default ControlNet strength configured on this desk. */
  default_control_strength?: number | null;
  /** Whether H3 Ripple frame-edit propagation is configured (`video.ripple`). */
  ripple?: boolean;
  /** Named upscaling presets offered in the `清書設定` modal (empty when none configured). */
  upscale_presets?: UpscalePreset[];
  /** Default preset name for rough-video (`1MP 化`) upscaling. */
  default_rough_upscale?: string | null;
  /** Default preset name for main-cut (`2 倍化`) upscaling. */
  default_cut_upscale?: string | null;
  /** Whether a decoupled voice studio (`irodori-server`) is configured (`voice.url`). */
  voice_studio?: boolean;
  /** Whether a decoupled still desk (`image-desk`) is configured (`image_desk.url`): its finished pictures and characters are offered where pictures are chosen. */
  image_desk?: boolean;
  /** The version of video-desk that answers. */
  version: string;
}

/** One native 24 fps reference video stored on a video job (`MiniMaxH3ReferenceToVideo`). */
export interface JobRefVideo {
  file: string;
  name?: string | null;
  catalog_id?: string | null;
  width: number;
  height: number;
  frames: number;
  duration_ms: number;
  has_audio?: boolean;
  use_audio?: boolean;
}

/** Intended use of a cataloged 24 fps video clip. */
export type CatalogVideoRole = "reference" | "depth" | "pose";

/** Standard catalog category shared across reference videos, pictures, and RefMods. */
export type CatalogCategory =
  "" | "motion" | "dance" | "pose" | "composition" | "camera" | "other";

/** One reusable 24 fps clip stored in the pose/motion/composition catalog. */
export interface CatalogVideo {
  id: string;
  file: string;
  thumb: string;
  name: string;
  role: CatalogVideoRole;
  category?: string;
  tags?: string[];
  note?: string;
  recommended_strength?: number | null;
  avoid_models?: string[];
  width: number;
  height: number;
  frame_count: number;
  duration_ms: number;
  has_audio?: boolean;
  created_unix: number;
}

/** A reusable reference picture stored in the local asset library. */
export interface Asset {
  id: string;
  file: string;
  name: string;
  width: number;
  height: number;
  labels: string[];
  category?: string;
  tags?: string[];
  note?: string;
  created_unix: number;
}

/** One who holds the queue: no next take is begun while one does. */
export interface Hold {
  /** Who holds it. */
  by: string;
  /** What for. */
  reason: string;
  since_unix: number;
  /** When it runs out by itself; `null` for one that lasts until it is lifted. */
  until_unix: number | null;
}

/** Where the queue stands. It names no job. */
export interface Holding {
  held: boolean;
  holds: Hold[];
  /** How many takes are being made: the one under way is made to its end. */
  making: number;
  /** How many takes wait for their turn, of every label. */
  queued: number;
  /** Nothing is being made, and the GPU the desk borrowed is given back. */
  idle: boolean;
}

/** The request was not taken. `error` is the server's code; `slot` the picture it is about. */
export class Refused extends Error {
  error: string;
  slot: string | null;

  constructor(error: string, message: string, slot: string | null) {
    super(message);
    this.error = error;
    this.slot = slot;
  }
}

/** The version of video-desk this page was built for. */
export const PAGE_VERSION: string = __DESK_VERSION__;

/** Told the version the server names in each answer. */
let listener: ((version: string) => void) | null = null;

/** Has `listen` told the version of video-desk every answer names, or nobody with `null`. */
export function hearVersion(listen: ((version: string) => void) | null) {
  listener = listen;
}

/** Tells the listener the version the answer names. */
function noted(response: Response): Response {
  const version = response.headers.get("x-desk-version");
  if (version !== null) {
    listener?.(version);
  }
  return response;
}

async function json<T>(response: Response): Promise<T> {
  noted(response);
  if (!response.ok) {
    throw new Error(`HTTP ${response.status}`);
  }
  return (await response.json()) as T;
}

export async function fetchInfo(): Promise<Info> {
  return json<Info>(await fetch("/api/info"));
}

/** The jobs under one label, in the label's order, and which of them an export joins. */
export interface Listing {
  jobs: Job[];
  /** The ids of the finished videos among them, in the order they are joined. */
  videos: string[];
}

/** The jobs under one label. A list is always asked for by the label's name. */
export async function fetchJobs(label: string): Promise<Listing> {
  return json<Listing>(
    await fetch(`/api/jobs?label=${encodeURIComponent(label)}`),
  );
}

/** Puts the jobs under a label in the order of `jobs`, their ids. Answers with the order they have then. */
export async function putOrder(
  label: string,
  jobs: string[],
): Promise<{ jobs: string[]; videos: string[] }> {
  return send("PUT", `/api/labels/${label}/order`, { jobs });
}

export async function fetchLabels(): Promise<Label[]> {
  return (await json<{ labels: Label[] }>(await fetch("/api/labels"))).labels;
}

/** The answer of a request, or `Refused` thrown with the server's reason when it is not a success. */
async function taken<T>(response: Response): Promise<T> {
  noted(response);
  if (response.ok) {
    return (response.status === 204 ? undefined : await response.json()) as T;
  }
  const problem = (await response.json().catch(() => ({}))) as {
    error?: string;
    message?: string;
    slot?: string | null;
  };
  throw new Refused(
    problem.error ?? "http",
    problem.message ?? `HTTP ${response.status}`,
    problem.slot ?? null,
  );
}

/** Sends JSON; an answer that is not a success is thrown as `Refused`. */
async function send<T>(
  method: string,
  url: string,
  body?: unknown,
): Promise<T> {
  return taken<T>(
    await fetch(url, {
      method,
      headers: body === undefined ? {} : { "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    }),
  );
}

export async function addLabel(name: string): Promise<Label> {
  return send<Label>("POST", "/api/labels", { name });
}

export async function changeLabel(
  id: string,
  change: { name?: string },
): Promise<Label> {
  return send<Label>("PATCH", `/api/labels/${id}`, change);
}

export async function removeLabel(id: string): Promise<void> {
  await send<void>("DELETE", `/api/labels/${id}`);
}

/** Puts the label tabs in the order of `labels`, their ids. Answers with all labels in their new order. */
export async function arrangeLabels(labels: string[]): Promise<Label[]> {
  const answer = await send<{ labels: Label[] }>("PUT", "/api/labels/order", {
    labels,
  });
  return answer.labels;
}

/** The templates of a label, in their order. They are always asked for by the label's name. */
export async function fetchTemplates(label: string): Promise<Template[]> {
  const answer = await json<{ templates: Template[] }>(
    await fetch(`/api/labels/${label}/templates`),
  );
  return answer.templates;
}

/** Keeps take `take` of still `job` as a template of its label, by the name `name`: with the prompt it was sent and its model, or with those given. Answers with all the templates of the label. */
export async function addTemplate(
  label: string,
  taken: {
    job: string;
    take: number;
    name: string;
    prompt?: string;
    model?: string;
  },
): Promise<Template[]> {
  const answer = await send<{ templates: Template[] }>(
    "POST",
    `/api/labels/${label}/templates`,
    taken,
  );
  return answer.templates;
}

/** Gives a template another name, prompt or model. Answers with all the templates of its label. */
export async function changeTemplate(
  label: string,
  id: string,
  change: { name?: string; prompt?: string; model?: string },
): Promise<Template[]> {
  const answer = await send<{ templates: Template[] }>(
    "PATCH",
    `/api/labels/${label}/templates/${id}`,
    change,
  );
  return answer.templates;
}

export async function removeTemplate(
  label: string,
  id: string,
): Promise<Template[]> {
  const answer = await send<{ templates: Template[] }>(
    "DELETE",
    `/api/labels/${label}/templates/${id}`,
  );
  return answer.templates;
}

/** Puts the templates of a label in the order of `templates`, their ids. */
export async function arrangeTemplates(
  label: string,
  templates: string[],
): Promise<Template[]> {
  const answer = await send<{ templates: Template[] }>(
    "PUT",
    `/api/labels/${label}/templates/order`,
    { templates },
  );
  return answer.templates;
}

/** Adds `pictures` after the reference pictures of a template: each a file, or a picture as an order names it (`asset:<id>`). Answers with all the templates of its label. */
export async function addTemplatePictures(
  label: string,
  id: string,
  pictures: (File | string)[],
): Promise<Template[]> {
  const form = new FormData();
  for (const picture of pictures) {
    form.append("ref", picture);
  }
  const answer = await taken<{ templates: Template[] }>(
    await fetch(`/api/labels/${label}/templates/${id}/pictures`, {
      method: "POST",
      body: form,
    }),
  );
  return answer.templates;
}

/** Takes the reference picture of `file` out of a template. */
export async function removeTemplatePicture(
  label: string,
  id: string,
  file: string,
): Promise<Template[]> {
  const answer = await send<{ templates: Template[] }>(
    "DELETE",
    `/api/labels/${label}/templates/${id}/pictures/${encodeURIComponent(file)}`,
  );
  return answer.templates;
}

/** Puts the reference pictures of a template in the order of `refs`, their files. */
export async function arrangeTemplatePictures(
  label: string,
  id: string,
  refs: string[],
): Promise<Template[]> {
  const answer = await send<{ templates: Template[] }>(
    "PUT",
    `/api/labels/${label}/templates/${id}/pictures/order`,
    { refs },
  );
  return answer.templates;
}

/** The flow of templates a label keeps, without those removed since. */
export async function fetchFlow(label: string): Promise<Flow> {
  return json<Flow>(await fetch(`/api/labels/${label}/flow`));
}

/** Keeps the flow of templates of a label. Answers with it as it is kept. */
export async function putFlow(label: string, flow: Flow): Promise<Flow> {
  return send<Flow>("PUT", `/api/labels/${label}/flow`, flow);
}

/** The last export of a label, if there was one. */
export async function fetchExport(label: string): Promise<Export | null> {
  const answer = await json<{ export: Export | null }>(
    await fetch(`/api/labels/${label}/export`),
  );
  return answer.export;
}

/** Begins to join a label's finished videos into a downloadable MP4. */
export async function startExport(label: string): Promise<Export> {
  const answer = await send<{ export: Export }>(
    "POST",
    `/api/labels/${label}/export`,
  );
  return answer.export;
}

/** Puts the result of a label's last export away. */
export async function forgetExport(label: string): Promise<void> {
  await send<void>("DELETE", `/api/labels/${label}/export`);
}

/** Puts a job under another label. */
export async function moveJob(id: string, label: string): Promise<Job> {
  return send<Job>("PATCH", `/api/jobs/${id}`, { label });
}

/** The saved assets of the local library, newest first: all of them, or with `query` those of one label (see `assetsQuery`). */
export async function fetchAssets(query = ""): Promise<Asset[]> {
  const list = await json<{ assets: Asset[] }>(
    await fetch(`/api/assets${query}`),
  );
  return list.assets;
}

/** Uploads a picture into the local asset library, optionally associated with `label`. */
export async function uploadAsset(file: File, label?: string): Promise<Asset> {
  const form = new FormData();
  form.append("file", file, file.name);
  if (label) {
    form.append("label", label);
  }
  return taken<Asset>(
    await fetch("/api/assets", { method: "POST", body: form }),
  );
}

/** Imports a picture from an HTTP(S) URL (including depot `/view/`, `/thumbs/`, `/files/` URLs) into the local asset library. */
export async function importAssetUrl(
  url: string,
  label?: string,
): Promise<Asset> {
  const form = new FormData();
  form.append("url", url.trim());
  if (label) {
    form.append("label", label);
  }
  return taken<Asset>(
    await fetch("/api/assets", { method: "POST", body: form }),
  );
}

/** Deletes an asset from the local library. */
export async function deleteAsset(id: string): Promise<void> {
  await send<void>("DELETE", `/api/assets/${encodeURIComponent(id)}`);
}

/** A finished picture of image-desk's shelf, as video-desk relays it. */
export interface DeskFinal {
  /** Its id in image-desk. */
  id: number;
  /** What made it: `gacha`, `edit` or `import`, or whatever a later image-desk names. */
  kind: string;
  width: number;
  height: number;
  /** The model it was drawn with; `null` for a picture brought. */
  model: string | null;
  /** The name of the file it was brought as; `null` for one that was drawn. */
  name: string | null;
  created_unix: number;
  /** Where it is fetched small, through video-desk. */
  small: string;
}

/** One page of image-desk's shelf, newest first, and where the next begins (`null`: no more). */
export interface Shelf {
  finals: DeskFinal[];
  next: number | null;
}

/** A picture a character of image-desk holds, with its role (the front, the whole body…). */
export interface DeskHeld {
  id: number;
  role: string;
  width: number;
  height: number;
  small: string;
}

/** A label of image-desk's album, with how many pictures bear it. */
export interface DeskLabel {
  id: number;
  name: string;
  reading: string | null;
  count: number;
}

/** A picture of image-desk's album: a finished picture with its labels and when it was put in. */
export interface DeskAlbumPicture extends DeskFinal {
  labels: { id: number; name: string }[];
  added_unix: number;
}

/** One page of image-desk's album, the last put in first; `total` pictures are of what was asked for. */
export interface DeskAlbum {
  pictures: DeskAlbumPicture[];
  total: number;
  offset: number;
  limit: number;
}

/** The labels of image-desk's album, and how many pictures it holds. `Refused` says why there are none (`image_desk_outdated`: an image-desk of a version before the album). */
export async function fetchDeskLabels(): Promise<{
  labels: DeskLabel[];
  album: number;
}> {
  return taken(await fetch("/api/image-desk/labels"));
}

/** A page of image-desk's album: the pictures that bear every label of `labels`, from `offset` on. */
export async function fetchAlbum(
  labels: number[],
  offset = 0,
): Promise<DeskAlbum> {
  const asked = new URLSearchParams();
  if (labels.length > 0) {
    asked.set("labels", labels.join(","));
  }
  if (offset > 0) {
    asked.set("offset", String(offset));
  }
  return taken<DeskAlbum>(
    await fetch(`/api/image-desk/album?${asked.toString()}`),
  );
}

/** A picture image-desk's inbox keeps, as it tells it. */
export interface Deposited {
  id: number;
  sender: string;
  note: string;
  source: string | null;
  name: string | null;
  width: number;
  height: number;
}

/** What is handed in to image-desk's inbox: a frame the page drew of a take of a video, the still of a take, or an asset. */
export type Handed =
  | {
      file: File;
      frame: { job_id: string; take: number; time_secs: number };
    }
  | { still: string; take: number }
  | { asset: string };

/** Hands a picture in to image-desk's inbox, with what is asked of it: video-desk tells who sends it and where it came from. */
export async function depositToImageDesk(
  handed: Handed,
  note: string,
): Promise<Deposited> {
  const form = new FormData();
  if ("file" in handed) {
    form.append("picture", handed.file, handed.file.name);
    form.append("source_job", handed.frame.job_id);
    form.append("source_take", String(handed.frame.take));
    form.append("source_time", String(handed.frame.time_secs));
  } else if ("still" in handed) {
    form.append("picture", `still:${handed.still}/${handed.take}`);
  } else {
    form.append("picture", `asset:${handed.asset}`);
  }
  form.append("note", note.trim());
  return taken<Deposited>(
    await fetch("/api/image-desk/inbox", { method: "POST", body: form }),
  );
}

/** A character of image-desk: a name and the pictures that show it, in their order. */
export interface DeskCharacter {
  id: number;
  name: string;
  reading: string | null;
  pictures: DeskHeld[];
  updated_unix: number;
}

/** A page of image-desk's finished pictures that are drawn: the newest, or those before `before`. `Refused` says why there is none. */
export async function fetchShelf(before: number | null = null): Promise<Shelf> {
  const query = before === null ? "" : `?before=${before}`;
  return taken<Shelf>(await fetch(`/api/image-desk/finals${query}`));
}

/** image-desk's characters, the last changed first. `Refused` says why there are none. */
export async function fetchCharacters(): Promise<DeskCharacter[]> {
  const listed = await taken<{ characters: DeskCharacter[] }>(
    await fetch("/api/image-desk/characters"),
  );
  return listed.characters;
}

/** Copies finished pictures of image-desk into the local asset library under `label`: the assets, in the order of `pictures`. */
export async function importFromImageDesk(
  pictures: number[],
  label?: string,
): Promise<Asset[]> {
  const copied = await send<{ assets: Asset[] }>(
    "POST",
    "/api/image-desk/import",
    label ? { pictures, label } : { pictures },
  );
  return copied.assets;
}

/** Thumbnail URL of a saved local asset. */
export function assetThumbUrl(id: string): string {
  return `/api/assets/${encodeURIComponent(id)}/thumb`;
}

/** A copy of the picture at `url`, as a file named `name`. `null` when it is not to be had: gone, or not answered. */
export async function fetchPicture(
  url: string,
  name: string,
): Promise<File | null> {
  try {
    const response = noted(await fetch(url));
    if (!response.ok) {
      return null;
    }
    const blob = await response.blob();
    return new File([blob], name, { type: blob.type });
  } catch {
    return null;
  }
}

export async function postOrder(form: FormData): Promise<Job> {
  return taken<Job>(await fetch("/api/jobs", { method: "POST", body: form }));
}

/** Optional sampling overrides and rounds count for added takes. */
export interface TakeOptions {
  steps?: number;
  megapixels?: number;
  ref_image_size?: RefImageSize;
  count?: number;
}

/** Adds takes to a job: with `seed`, written in digits, or fresh ones; with the model named `model` (one the desk offers for the job's kind), or the job's. Answers with the job. */
export async function addTake(
  id: string,
  seed?: string,
  model?: string,
  options?: TakeOptions,
): Promise<Job> {
  if (seed !== undefined && !/^\d+$/.test(seed)) {
    throw new Refused("invalid", `seed: "${seed}" is not understood`, null);
  }
  // the digits as they are: a seed longer than a double holds keeps every one of them
  const fields = [
    seed !== undefined && `"seed":${seed}`,
    model !== undefined && `"model":${JSON.stringify(model)}`,
    options?.steps !== undefined && `"steps":${options.steps}`,
    options?.megapixels !== undefined && `"megapixels":${options.megapixels}`,
    options?.ref_image_size === "max" && `"ref_image_size":"max"`,
    options?.count !== undefined &&
      options.count > 1 &&
      `"count":${options.count}`,
  ].filter((field) => field);
  return taken<Job>(
    await fetch(`/api/jobs/${id}/takes`, {
      method: "POST",
      headers:
        fields.length === 0 ? {} : { "Content-Type": "application/json" },
      body: fields.length === 0 ? undefined : `{${fields.join(",")}}`,
    }),
  );
}

/** Adds takes to a job for each of the models named, last and in their order, with seeds of their own: all of them, or none. Answers with the job. */
export async function addTakes(
  id: string,
  models: string[],
  options?: TakeOptions,
): Promise<Job> {
  return send<Job>("POST", `/api/jobs/${id}/takes`, {
    models,
    ...(options?.steps !== undefined ? { steps: options.steps } : {}),
    ...(options?.megapixels !== undefined
      ? { megapixels: options.megapixels }
      : {}),
    ...(options?.ref_image_size === "max"
      ? { ref_image_size: "max" as const }
      : {}),
    ...(options?.count !== undefined && options.count > 1
      ? { count: options.count }
      : {}),
  });
}

export interface KeyframeImportOptions {
  title?: string;
  /** `true` (default) pins directly onto Storyboard; `false` drops into `作業場` as a `KF候補`. */
  milestone?: boolean;
  /** Source video provenance when captured directly from a video frame. */
  source?: FrameSource;
}

/** Imports an existing picture (uploaded file or `asset:<id>`) straight into the label as a finished keyframe still or candidate without invoking ComfyUI/LLM. */
export async function importKeyframe(
  label: string,
  source: { file: File } | { asset: string },
  titleOrOpts?: string | KeyframeImportOptions,
): Promise<Job> {
  const opts: KeyframeImportOptions =
    typeof titleOrOpts === "string"
      ? { title: titleOrOpts }
      : (titleOrOpts ?? {});
  const form = new FormData();
  form.append("label", label);
  if (opts.title?.trim()) {
    form.append("title", opts.title.trim());
  }
  if (opts.milestone === false) {
    form.append("milestone", "false");
  }
  if (opts.source) {
    form.append("source_job", opts.source.job_id);
    form.append("source_take", String(opts.source.take));
    if (opts.source.time_secs !== undefined) {
      form.append("source_time", String(opts.source.time_secs));
    }
  }
  if ("file" in source) {
    form.append("picture", source.file, source.file.name);
  } else {
    form.append("picture", `asset:${source.asset}`);
  }
  return taken<Job>(
    await fetch("/api/jobs/keyframe", { method: "POST", body: form }),
  );
}

/** Puts take `n` of a job, which failed or was stopped, back in the queue: it is made again under its number, with its seed and its models. Answers with the job. */
export async function retake(id: string, n: number): Promise<Job> {
  return send<Job>("POST", `/api/jobs/${id}/takes/${n}/retake`);
}

/** Adds a refined take with the exact same seed, model and resolution as finished draft take `n`, optionally chaining 2x upscaling (`upscale: true`) or `upscale_megapixels` (e.g. `1.0`) with an optional `upscale_preset`. */
export async function refineTake(
  id: string,
  n: number,
  options?:
    | number
    | {
        steps?: number;
        upscale?: boolean;
        upscale_megapixels?: number;
        upscale_preset?: string;
      },
): Promise<Job> {
  const body =
    options === undefined
      ? undefined
      : typeof options === "number"
        ? { steps: options }
        : options;
  return send<Job>("POST", `/api/jobs/${id}/takes/${n}/refine`, body);
}

/** Adds a 2x AI-upscaled take from finished video take `n`, optionally naming an `upscale_preset`. */
export async function upscaleTake(
  id: string,
  n: number,
  options?: { upscale_preset?: string },
): Promise<Job> {
  return send<Job>("POST", `/api/jobs/${id}/takes/${n}/upscale`, options);
}

/** Adds a BEN3 background-removed cutout take from finished still take `n`. */
export async function removeBackgroundTake(
  id: string,
  n: number,
): Promise<Job> {
  return send<Job>("POST", `/api/jobs/${id}/takes/${n}/remove-background`);
}

/** Creates a new H3 Ripple frame-edit propagation retake job from finished video take `n` and 1..=2 edited anchors. */
export async function rippleTake(
  id: string,
  n: number,
  anchors: RippleAnchorInput[],
  options?: { note?: string; seed?: string },
): Promise<Job> {
  const form = new FormData();
  anchors.slice(0, 2).forEach((anchor, idx) => {
    const slot = idx + 1;
    if (typeof anchor.source === "string") {
      form.set(`anchor_${slot}`, anchor.source);
    } else {
      form.append(`anchor_${slot}`, anchor.source, anchor.source.name);
    }
    if (anchor.frame !== undefined) {
      form.set(`frame_${slot}`, String(Math.max(0, Math.round(anchor.frame))));
    } else {
      form.set(`time_${slot}`, String(Math.max(0, anchor.timeSecs)));
    }
  });
  if (options?.note && options.note.trim() !== "") {
    form.set("note", options.note.trim());
  }
  if (options?.seed && options.seed.trim() !== "") {
    form.set("seed", options.seed.trim());
  }
  return taken<Job>(
    await fetch(`/api/jobs/${id}/takes/${n}/ripple`, {
      method: "POST",
      body: form,
    }),
  );
}

/** Pins or unpins a job on the label's Milestone shelf, optionally adopting take `chosen` atomically. */
export async function setMilestone(
  id: string,
  milestone: boolean,
  chosen?: number,
): Promise<Job> {
  return send<Job>(
    "PATCH",
    `/api/jobs/${id}`,
    chosen === undefined ? { milestone } : { milestone, chosen },
  );
}

/** Manually moves a non-milestone job into or out of the label's archive (`保管庫`). */
export async function setArchived(id: string, archived: boolean): Promise<Job> {
  return send<Job>("PATCH", `/api/jobs/${id}`, { archived });
}

/** Deletes a take of a job, and the job with its last take. Answers `null` once the take is gone, or the job while the take, under way, is stopped to go once it ends. */
export async function deleteTake(id: string, n: number): Promise<Job | null> {
  return (
    (await send<Job | undefined>("DELETE", `/api/jobs/${id}/takes/${n}`)) ??
    null
  );
}

/** Deletes a job with all its takes. Answers `null` once it is gone, or the job while a take of it, under way, is stopped: the job goes once that take ends. */
export async function deleteJob(id: string): Promise<Job | null> {
  return (await send<Job | undefined>("DELETE", `/api/jobs/${id}`)) ?? null;
}

/** Makes a take the job's video. Answers with the job. */
export async function chooseTake(id: string, n: number): Promise<Job> {
  return send<Job>("PATCH", `/api/jobs/${id}`, { chosen: n });
}

/** Makes take `n`, which was made, the job's video for good: it is chosen, and every other take of the job is deleted (one under way goes once it has stopped). Answers with the job. */
export async function settleOn(id: string, n: number): Promise<Job> {
  return send<Job>("POST", `/api/jobs/${id}/takes/${n}/settle`);
}

export async function cancelJob(id: string): Promise<void> {
  await json<Job>(await fetch(`/api/jobs/${id}/cancel`, { method: "POST" }));
}

/** One source asset picture linked to a RefMod created via video-desk. */
export interface RefmodAsset {
  id: string;
  name: string;
  url: string;
  thumb: string;
}

/** Enriched RefMod metadata returned by `/api/refmods`. */
export interface RefmodItem {
  name: string;
  dir: string;
  kind: string;
  tokens: number;
  members: number;
  resolution: number;
  description: string;
  assets: RefmodAsset[];
  category?: string;
  tags?: string[];
  can_manage: boolean;
  can_overwrite: boolean;
  can_decode: boolean;
  updated_unix: number;
}

/** Available RefMod bundles discovered by ComfyUI. */
export interface RefmodsInfo {
  available: boolean;
  refmods: string[];
  items?: RefmodItem[];
}

export interface RefmodChangeResult {
  name: string;
  refmods: string[];
  items?: RefmodItem[];
}

export interface RefmodDeleteResult {
  refmods: string[];
  items?: RefmodItem[];
}

function encodeRefmodPath(name: string): string {
  return name.split("/").map(encodeURIComponent).join("/");
}

/** Lists available RefMod bundles from ComfyUI. */
export async function fetchRefmods(): Promise<RefmodsInfo> {
  return json<RefmodsInfo>(await fetch("/api/refmods"));
}

/** Encodes 1..16 reference pictures (files or `asset:<id>`) into a reusable `.safetensors` RefMod bundle. */
export async function createRefmod(
  name: string,
  refs: (File | string)[],
  resolution = 1024,
  description?: string,
  options?: { autoDescribe?: boolean; createOnly?: boolean },
): Promise<RefmodChangeResult> {
  const form = new FormData();
  form.append("name", name);
  form.append("resolution", String(resolution));
  if (description !== undefined && description.trim() !== "") {
    form.append("description", description.trim());
  }
  if (options?.autoDescribe !== undefined) {
    form.append("auto_describe", options.autoDescribe ? "true" : "false");
  }
  if (options?.createOnly) {
    form.append("create_only", "true");
  }
  for (const ref of refs) {
    if (typeof ref === "string") {
      form.append("ref", ref);
    } else {
      form.append("ref", ref, ref.name);
    }
  }
  return taken<RefmodChangeResult>(
    await fetch("/api/refmods", { method: "POST", body: form }),
  );
}

/** Overwrites an existing managed RefMod in place with updated source pictures, resolution, and description. */
export async function rebakeRefmod(
  name: string,
  refs: (File | string)[],
  resolution = 1024,
  description = "",
  options?: { autoDescribe?: boolean },
): Promise<RefmodChangeResult> {
  const form = new FormData();
  form.append("resolution", String(resolution));
  form.append("description", description.trim());
  if (options?.autoDescribe !== undefined) {
    form.append("auto_describe", options.autoDescribe ? "true" : "false");
  }
  for (const ref of refs) {
    if (typeof ref === "string") {
      form.append("ref", ref);
    } else {
      form.append("ref", ref, ref.name);
    }
  }
  return taken<RefmodChangeResult>(
    await fetch(`/api/refmods/${encodeRefmodPath(name)}`, {
      method: "PUT",
      body: form,
    }),
  );
}

/** One translated English timeline directing cue returned by `/api/cue-translate`. */
export interface CueTranslationResult {
  cue: string;
}

/** Translates a short Japanese directing cue into one concise English MiniMax H3 timeline sentence. */
export async function translateCue(
  text: string,
  context?: string,
): Promise<CueTranslationResult> {
  return send<CueTranslationResult>("POST", "/api/cue-translate", {
    text,
    ...(context && context.trim() !== "" ? { context: context.trim() } : {}),
  });
}

/** English RefMod visual description paired with a Japanese confirmation translation. */
export interface RefmodSummaryResult {
  description: string;
  ja: string;
}

/** Translates Japanese appearance notes into concise English, or revises an existing English description. */
export async function translateRefmodDescription(
  text: string,
  options?: { current?: string; name?: string },
): Promise<RefmodSummaryResult> {
  return send<RefmodSummaryResult>("POST", "/api/refmod-translate", {
    text,
    ...(options?.current ? { current: options.current } : {}),
    ...(options?.name ? { name: options.name } : {}),
  });
}

/** Asks the local vision LLM to draft an English description + Japanese confirmation from candidate images without baking. */
export async function describeRefmodPreview(
  refs: (File | string)[],
  name?: string,
): Promise<RefmodSummaryResult> {
  const form = new FormData();
  if (name && name.trim() !== "") {
    form.append("name", name.trim());
  }
  for (const ref of refs) {
    if (typeof ref === "string") {
      form.append("ref", ref);
    } else {
      form.append("ref", ref, ref.name);
    }
  }
  return taken<RefmodSummaryResult>(
    await fetch("/api/refmod-describe", { method: "POST", body: form }),
  );
}

/** Instantly duplicates an existing managed RefMod file and its metadata on disk without re-baking. */
export async function cloneRefmod(
  name: string,
  newName: string,
): Promise<RefmodChangeResult> {
  return send<RefmodChangeResult>("POST", "/api/refmod-clone", {
    name,
    new_name: newName,
  });
}

/** Decodes an existing RefMod's stored visual latents via ComfyUI VAE and links them as editable local assets. */
export async function decodeRefmod(name: string): Promise<RefmodChangeResult> {
  return send<RefmodChangeResult>("POST", "/api/refmod-decode", { name });
}

/** Renames a managed RefMod file and/or updates its appearance summary and catalog metadata. */
export async function updateRefmod(
  name: string,
  patch: {
    new_name?: string;
    description?: string;
    category?: string;
    tags?: string[];
  },
): Promise<RefmodChangeResult> {
  return send<RefmodChangeResult>(
    "PATCH",
    `/api/refmods/${encodeRefmodPath(name)}`,
    patch,
  );
}

/** Deletes a managed RefMod file from disk or hides a built-in example. */
export async function deleteRefmod(name: string): Promise<RefmodDeleteResult> {
  return send<RefmodDeleteResult>(
    "DELETE",
    `/api/refmods/${encodeRefmodPath(name)}`,
  );
}

/** Where the queue stands. */
export async function fetchHold(): Promise<Holding> {
  return json<Holding>(await fetch("/api/hold"));
}

/** Holds the queue from the page, until it is lifted. */
export async function holdQueue(): Promise<Holding> {
  return send<Holding>("PUT", "/api/hold", {
    by: "画面",
    reason: "画面から",
    minutes: null,
  });
}

/** Lifts every hold: the queue goes on. */
export async function resumeQueue(): Promise<Holding> {
  return send<Holding>("DELETE", "/api/hold");
}

/** One registered speaker from `irodori-server` proxied by `/api/voice/voices`. */
export interface VoiceItem {
  id: number;
  name: string;
  model: string;
  caption: string;
  created_at: string;
}

/** One saved speech generation from `irodori-server` proxied by `/api/voice/generations`. */
export interface VoiceGeneration {
  id: number;
  created_at: string;
  text: string;
  character: string | null;
  voice_id: number | null;
  favorite: boolean;
  saved: boolean;
  seed: string;
  speed: number;
  model: string;
}

export interface VoiceListResponse {
  available: boolean;
  voices: VoiceItem[];
  error?: string;
}

export interface VoiceGenerationsResponse {
  available: boolean;
  generations: VoiceGeneration[];
  error?: string;
}

export interface VoiceSpeechRequest {
  voice_id: number;
  text: string;
  speed?: number;
  seed?: string;
}

export interface VoiceSpeechResult {
  generation_id: number;
  seed: string | null;
  audio_url: string;
  duration_secs: number | null;
  voice_id: number;
  text: string;
}

/** Lists registered character voices from the configured voice studio. */
export async function fetchVoiceVoices(): Promise<VoiceListResponse> {
  return json<VoiceListResponse>(await fetch("/api/voice/voices"));
}

/** Lists generated speech history from the configured voice studio. */
export async function fetchVoiceGenerations(): Promise<VoiceGenerationsResponse> {
  return json<VoiceGenerationsResponse>(await fetch("/api/voice/generations"));
}

/** Synthesizes a new locked speech line on the voice studio and returns its metadata and preview URL. */
export async function synthesizeVoiceSpeech(
  req: VoiceSpeechRequest,
): Promise<VoiceSpeechResult> {
  return send<VoiceSpeechResult>("POST", "/api/voice/speech", req);
}

/** Proxied WAV URL of a voice-studio generation. */
export function voiceGenerationAudioUrl(id: number): string {
  return `/api/voice/generations/${id}/audio`;
}

/** Proxied sample WAV URL of a registered voice-studio speaker. */
export function voiceSampleAudioUrl(id: number): string {
  return `/api/voice/voices/${id}/audio`;
}

/** Stored speech WAV URL attached to a video job. */
export function jobSpeechUrl(id: string): string {
  return `/api/jobs/${id}/speech`;
}

/** Stored 24 fps reference video URL (1-based index) attached to a video job. */
export function jobRefVideoUrl(id: string, index: number): string {
  return `/api/jobs/${id}/ref-videos/${index}`;
}

/** Catalog video MP4 URL. */
export function catalogVideoUrl(id: string): string {
  return `/api/catalog/videos/${encodeURIComponent(id)}`;
}

/** Catalog video JPEG thumbnail URL. */
export function catalogVideoThumbUrl(id: string): string {
  return `/api/catalog/videos/${encodeURIComponent(id)}/thumb`;
}

/** Lists cataloged 24 fps videos with optional role/category/tag/query filters. */
export async function fetchCatalogVideos(params?: {
  role?: CatalogVideoRole | "";
  category?: string;
  tag?: string;
  q?: string;
}): Promise<CatalogVideo[]> {
  const qs = new URLSearchParams();
  if (params?.role) qs.set("role", params.role);
  if (params?.category) qs.set("category", params.category);
  if (params?.tag) qs.set("tag", params.tag);
  if (params?.q?.trim()) qs.set("q", params.q.trim());
  const suffix = qs.toString() ? `?${qs.toString()}` : "";
  const data = await json<{ videos: CatalogVideo[] }>(
    await fetch(`/api/catalog/videos${suffix}`),
  );
  return data.videos;
}

/** Uploads a file or URL into the 24 fps motion/pose/composition catalog. */
export async function uploadCatalogVideo(input: {
  file?: File;
  url?: string;
  name?: string;
  role?: CatalogVideoRole;
  category?: string;
  tags?: string[];
  note?: string;
  recommendedStrength?: number | null;
  avoidModels?: string[];
}): Promise<CatalogVideo> {
  const form = new FormData();
  if (input.file) form.append("file", input.file, input.file.name);
  if (input.url?.trim()) form.append("url", input.url.trim());
  if (input.name?.trim()) form.append("name", input.name.trim());
  if (input.role) form.append("role", input.role);
  if (input.category !== undefined) form.append("category", input.category);
  if (input.tags && input.tags.length > 0) {
    form.append("tags", input.tags.join(","));
  }
  if (input.note?.trim()) form.append("note", input.note.trim());
  if (
    input.recommendedStrength !== undefined &&
    input.recommendedStrength !== null
  ) {
    form.append("recommended_strength", String(input.recommendedStrength));
  }
  if (input.avoidModels && input.avoidModels.length > 0) {
    form.append("avoid_models", input.avoidModels.join(","));
  }
  return taken<CatalogVideo>(
    await fetch("/api/catalog/videos", { method: "POST", body: form }),
  );
}

/** Updates editable metadata of an existing catalog video. */
export async function patchCatalogVideo(
  id: string,
  patch: {
    name?: string;
    role?: CatalogVideoRole;
    category?: string;
    tags?: string[];
    note?: string;
    recommended_strength?: number | null;
    avoid_models?: string[];
  },
): Promise<CatalogVideo> {
  return send<CatalogVideo>(
    "PATCH",
    `/api/catalog/videos/${encodeURIComponent(id)}`,
    patch,
  );
}

/** Deletes a catalog video from disk and index. */
export async function deleteCatalogVideo(id: string): Promise<void> {
  await send<void>("DELETE", `/api/catalog/videos/${encodeURIComponent(id)}`);
}

/** Updates editable catalog metadata on a local picture asset. */
export async function patchAsset(
  id: string,
  patch: {
    name?: string;
    category?: string;
    tags?: string[];
    note?: string;
  },
): Promise<Asset> {
  return send<Asset>("PATCH", `/api/assets/${encodeURIComponent(id)}`, patch);
}
