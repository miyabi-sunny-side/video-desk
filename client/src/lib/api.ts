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

/** The order was not taken. `error` is the server's code; `slot` the picture it is about. */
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

export async function fetchJobs(): Promise<Job[]> {
  return (await json<{ jobs: Job[] }>(await fetch("/api/jobs"))).jobs;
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
