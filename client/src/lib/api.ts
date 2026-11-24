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

export interface Job {
  id: string;
  created_unix: number;
  instruction: string;
  raw: boolean;
  seconds: number;
  shape: Shape;
  seed: number;
  pictures: { first: Picture | null; last: Picture | null; refs: Picture[] };
  phase: Phase;
  phase_since_unix: number;
  waiting_for: string[];
  failure: { at: Stage; message: string } | null;
  prompt: string | null;
  gist: string | null;
  video: string | null;
  took: {
    writing: number | null;
    waiting: number | null;
    generating: number | null;
  };
  /** The id of the label the job is under. */
  label: string;
}

/** A tab the jobs are sorted under. The jobs of an R18 label are listed only under its name. */
export interface Label {
  id: string;
  name: string;
  r18: boolean;
  /** How many jobs are under it. */
  jobs: number;
}

export interface Info {
  seconds: number[];
  default_seconds: number;
  max_refs: number;
  /** Frames per second of the videos. */
  fps: number;
  depot: boolean;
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

/** The jobs under one label. A list is always asked for by the label's name. */
export async function fetchJobs(label: string): Promise<Job[]> {
  const list = await json<{ jobs: Job[] }>(
    await fetch(`/api/jobs?label=${encodeURIComponent(label)}`),
  );
  return list.jobs;
}

export async function fetchLabels(): Promise<Label[]> {
  return (await json<{ labels: Label[] }>(await fetch("/api/labels"))).labels;
}

/** Sends JSON; an answer that is not a success is thrown as `Refused`. */
async function send<T>(
  method: string,
  url: string,
  body?: unknown,
): Promise<T> {
  const response = await fetch(url, {
    method,
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (response.ok) {
    return (response.status === 204 ? undefined : await response.json()) as T;
  }
  const problem = (await response.json().catch(() => ({}))) as {
    error?: string;
    message?: string;
  };
  throw new Refused(
    problem.error ?? "http",
    problem.message ?? `HTTP ${response.status}`,
    null,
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

/** Puts a job under another label. */
export async function moveJob(id: string, label: string): Promise<Job> {
  return send<Job>("PATCH", `/api/jobs/${id}`, { label });
}

export async function fetchDepot(): Promise<DepotPicture[]> {
  const list = await json<{ pictures: DepotPicture[] }>(
    await fetch("/api/depot/pictures"),
  );
  return list.pictures;
}

export async function postOrder(form: FormData): Promise<Job> {
  const response = await fetch("/api/jobs", { method: "POST", body: form });
  if (response.ok) {
    return (await response.json()) as Job;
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

export async function cancelJob(id: string): Promise<void> {
  await json<Job>(await fetch(`/api/jobs/${id}/cancel`, { method: "POST" }));
}

export async function deleteJob(id: string): Promise<void> {
  const response = await fetch(`/api/jobs/${id}`, { method: "DELETE" });
  if (!response.ok && response.status !== 404) {
    throw new Error(`HTTP ${response.status}`);
  }
}
