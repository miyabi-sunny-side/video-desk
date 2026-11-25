export type Phase =
  | "queued"
  | "writing"
  | "waiting"
  | "generating"
  | "done"
  | "failed"
  | "cancelled";
export type Shape = "wide" | "tall" | "square";
export type Stage = "llm" | "gpu" | "comfyui" | "interrupted";

export interface Picture {
  file: string;
  width: number;
  height: number;
}

/** A video model on offer, and how it is sampled. */
export interface Model {
  /** What the page calls it. */
  name: string;
  unet: string;
  steps: number;
  sampler: string;
  scheduler: string;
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

export interface Job {
  id: string;
  created_unix: number;
  instruction: string;
  raw: boolean;
  seconds: number;
  shape: Shape;
  seed: number;
  pictures: {
    first: Picture | null;
    last: Picture | null;
    /** The picture a still changes. */
    base: Picture | null;
    refs: Picture[];
  };
  phase: Phase;
  phase_since_unix: number;
  waiting_for: string[];
  failure: { at: Stage; message: string } | null;
  prompt: string | null;
  /** How it comes by its prompt: `given` when the prompt came with the order, beside the instruction. */
  wording: "written" | "given";
  gist: string | null;
  video: string | null;
  took: {
    writing: number | null;
    waiting: number | null;
    /** How long ComfyUI took to let go of another model, set from the moment it is asked; `null` when it held none. */
    swapping: number | null;
    generating: number | null;
  };
  /** The id of the label the job is under. */
  label: string;
  /** The video joined from the label pauses after this job's video. */
  pause: boolean;
  /** The video model it is made with; `null` for a job from before there was a choice, and for a still. */
  model: Model | null;
  /** What it makes. A still has no length (`seconds` is 0), and `video` names its picture. */
  kind: Kind;
  /** The image model a still is made with. */
  image_model: ImageModel | null;
}

/** A tab the jobs are sorted under. The jobs of an R18 label are listed only under its name. */
export interface Label {
  id: string;
  name: string;
  r18: boolean;
  /** How many jobs are under it. */
  jobs: number;
  /** How many of them are finished videos: the ones an export joins. */
  videos: number;
}

/** Where the writing of a label's videos to the depot stands. */
export type ExportPhase = "joining" | "sending" | "done" | "failed";
/** Where it stopped. */
export type ExportStage = "join" | "changed" | "label" | "upload";

/** The last export of a label: its videos, joined into one and written to the depot. */
export interface Export {
  phase: ExportPhase;
  /** How many videos are joined. */
  videos: number;
  started_unix: number;
  /** The page of the item in the depot, once it is there. */
  page: string | null;
  failure: { at: ExportStage; message: string } | null;
}

export interface Info {
  seconds: number[];
  default_seconds: number;
  max_refs: number;
  /** Frames per second of the videos. */
  fps: number;
  depot: boolean;
  /** Whether the server can join videos: it found ffmpeg. */
  ffmpeg: boolean;
  /** How long a joined video pauses after a video that asks for it, in seconds. */
  pause_seconds: number;
  /** The video models on offer. */
  models: Model[];
  /** The name of the one offered first: the one ComfyUI was sent last. */
  default_model: string;
  /** The image models on offer. None: the desk makes videos only. */
  image_models: ImageModel[];
  /** The name of the one offered first for a still. */
  default_image_model: string | null;
  /** How many pictures one still takes, the one to change among them. */
  max_still_pictures: number;
}

export interface DepotPicture {
  source: string;
  path: string;
  title: string | null;
  labels: string[];
  width: number | null;
  height: number | null;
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

async function json<T>(response: Response): Promise<T> {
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
  /** The ids of the videos among those the joined video pauses after. */
  pauses: string[];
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
  signal?: AbortSignal,
): Promise<T> {
  return taken<T>(
    await fetch(url, {
      method,
      headers: body === undefined ? {} : { "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
      signal,
    }),
  );
}

export async function addLabel(name: string, r18: boolean): Promise<Label> {
  return send<Label>("POST", "/api/labels", { name, r18 });
}

export async function changeLabel(
  id: string,
  change: { name?: string; r18?: boolean },
): Promise<Label> {
  return send<Label>("PATCH", `/api/labels/${id}`, change);
}

export async function removeLabel(id: string): Promise<void> {
  await send<void>("DELETE", `/api/labels/${id}`);
}

/** The last export of a label, if there was one. */
export async function fetchExport(label: string): Promise<Export | null> {
  const answer = await json<{ export: Export | null }>(
    await fetch(`/api/labels/${label}/export`),
  );
  return answer.export;
}

/** Begins to join a label's finished videos and to write them to the depot. */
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

/** Has the video joined from a job's label pause after the job's video, or not. */
export async function pauseJob(id: string, pause: boolean): Promise<Job> {
  return send<Job>("PATCH", `/api/jobs/${id}`, { pause });
}

export async function fetchDepot(): Promise<DepotPicture[]> {
  const list = await json<{ pictures: DepotPicture[] }>(
    await fetch("/api/depot/pictures"),
  );
  return list.pictures;
}

export async function postOrder(form: FormData): Promise<Job> {
  return taken<Job>(await fetch("/api/jobs", { method: "POST", body: form }));
}

/** A prompt the LLM wrote for an order, without a video being made. */
export interface Written {
  prompt: string;
  /** The steps of the instruction, said back in the user's language. */
  gist: string;
  /** The parts of the instruction that reached no step. */
  left_out: string[];
}

/** Has the LLM write the prompt of an order. `form` is the order (`promptForm`). */
export async function writePrompt(
  form: FormData,
  signal: AbortSignal,
): Promise<Written> {
  return taken<Written>(
    await fetch("/api/prompts", { method: "POST", body: form, signal }),
  );
}

/** A passage in the other language. */
export interface Translation {
  text: string;
  /** The spoken words and picture tags of the passage that the translation did not keep. */
  lost: string[];
}

/** Has the LLM translate a passage of a prompt, into Japanese or into English. */
export async function translate(
  asked: {
    text: string;
    to: "ja" | "en";
    /** The prompt the passage stands in. */
    context: string;
    /** The English passage a translation into English takes the place of. */
    replaces?: string;
  },
  signal: AbortSignal,
): Promise<Translation> {
  return send<Translation>("POST", "/api/translate", asked, signal);
}

export async function cancelJob(id: string): Promise<void> {
  await json<Job>(await fetch(`/api/jobs/${id}/cancel`, { method: "POST" }));
}

export async function deleteJob(id: string): Promise<void> {
  const response = await fetch(`/api/jobs/${id}`, { method: "DELETE" });
  if (!response.ok && response.status !== 404) {
    throw new Error(`HTTP ${response.status}`);
  }
}
