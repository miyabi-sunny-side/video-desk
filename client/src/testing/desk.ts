// A desk in memory that answers what the page asks of the real one (src/lib/api.ts). Its
// answers are copies of samples of the real desk (samples/*.json: tests/desk.rs fails when the
// desk answers otherwise, and desk.test.ts when this does), with the fields a test names put
// in. It follows none of the desk's rules: where a job stands is what a test says (`has`,
// `becomes`), and the rules of the desk (the order of a list, the take a job uses) are for
// tests/desk.rs to keep.
import {
  PAGE_VERSION,
  type Asset,
  type CatalogVideo,
  type CatalogVideoRole,
  type DeskAlbumPicture,
  type DeskCharacter,
  type DeskFinal,
  type DeskLabel,
  type Deposited,
  type Export,
  type Flow,
  type Hold,
  type Holding,
  type ImageModel,
  type Info,
  type Job,
  type Label,
  type Model,
  type Picture,
  type RefmodItem,
  type Shape,
  type Take,
  type Template,
} from "../lib/api";

/** An answer of the real desk: what was asked, and what came back (its body when it is JSON). */
export interface Sample<T = unknown> {
  asked: string;
  status: number;
  type: string | null;
  body: T;
}

const files = import.meta.glob<Sample>("./samples/*.json", {
  eager: true,
  import: "default",
});

/** Every sample, by the name of its file. */
export const samples: Record<string, Sample> = Object.fromEntries(
  Object.entries(files).map(([file, kept]) => [
    file.slice("./samples/".length, -".json".length),
    kept,
  ]),
);

/** A copy of sample `name`. */
export function sample<T = unknown>(name: string): Sample<T> {
  const kept = samples[name];
  if (!kept) {
    throw new Error(`there is no sample ${name}`);
  }
  return structuredClone(kept) as Sample<T>;
}

/** Stands for a part of a path that a call fills in, while a path is read. */
const FILLED = "\u0000";

/** The index just after the string or template literal that begins at `at`. */
function after(source: string, at: number): number {
  const quote = source[at];
  let next = at + 1;
  while (next < source.length && source[next] !== quote) {
    if (source[next] === "\\") {
      next += 1;
    } else if (quote === "`" && source.startsWith("${", next)) {
      let depth = 0;
      do {
        depth += source[next] === "{" ? 1 : source[next] === "}" ? -1 : 0;
        next += 1;
      } while (next < source.length && depth > 0);
      continue;
    }
    next += 1;
  }
  return next + 1;
}

/** The arguments of the call whose parenthesis opens just before `from`, as their texts. */
function argumentsAt(source: string, from: number): string[] {
  const found: string[] = [];
  let [depth, start, at] = [0, from, from];
  while (at < source.length) {
    const one = source[at];
    if (one === '"' || one === "'" || one === "`") {
      at = after(source, at);
      continue;
    }
    if ("([{".includes(one)) {
      depth += 1;
    } else if (")]}".includes(one)) {
      if (depth === 0) {
        found.push(source.slice(start, at));
        break;
      }
      depth -= 1;
    } else if (one === "," && depth === 0) {
      found.push(source.slice(start, at));
      start = at + 1;
    }
    at += 1;
  }
  return found.map((text) => text.trim()).filter((text) => text !== "");
}

/** What a string or template literal says, with what it fills in as FILLED; `null` for anything else. */
function literal(text: string | undefined): string | null {
  const found = text?.match(/^(["'`])([\s\S]*)\1$/);
  return found ? found[2].replace(/\$\{[^}]*\}/g, FILLED) : null;
}

/** A path as a route reads it: without its query, and `{}` for a part a call fills in. */
function pathOf(text: string): string {
  const parts = text.split("?")[0].split("/");
  return parts
    .map((part, n) => {
      if (!part.includes(FILLED)) {
        return part;
      }
      // what is filled in at the end of the last part is a query
      const bare = part.replaceAll(FILLED, "");
      return n === parts.length - 1 && bare !== "" && part.startsWith(bare)
        ? bare
        : "{}";
    })
    .join("/");
}

/**
 * The routes `source` (the text of src/lib/api.ts) asks of the desk, in its order: each
 * "METHOD /path" with `{}` for a part of the path the call fills in. They are read from the
 * calls of `fetch` that name their path, and of `send` that name their method and path.
 */
export function routesOf(source: string): string[] {
  const found: string[] = [];
  for (const call of source.matchAll(/\b(fetch|send)\s*(?:<[^>()]*>)?\s*\(/g)) {
    const args = argumentsAt(source, call.index + call[0].length);
    const [method, path] =
      call[1] === "fetch"
        ? [args[1]?.match(/method:\s*"(\w+)"/)?.[1] ?? "GET", literal(args[0])]
        : [literal(args[0]), literal(args[1])];
    if (method && path?.startsWith("/")) {
      found.push(`${method} ${pathOf(path)}`);
    }
  }
  return found;
}

/** Whether `asked` ("METHOD /path?query") is a request of `route`. */
export function matches(route: string, asked: string): boolean {
  const [method, path] = route.split(" ");
  const [askedMethod, askedPath = ""] = asked.split(" ");
  const [want, got] = [path.split("/"), askedPath.split("?")[0].split("/")];
  if (method !== askedMethod) {
    return false;
  }
  if (route.endsWith("/refmods/{}") && got.length >= want.length) {
    return (
      want.slice(0, -1).every((part, n) => part === got[n]) &&
      got.slice(want.length - 1).every((part) => part !== "")
    );
  }
  return (
    want.length === got.length &&
    want.every((part, n) => (part === "{}" ? got[n] !== "" : part === got[n]))
  );
}

/** The keys of `value` and the types of its values, all the way down: an array is the skeletons of its items, each once. */
export function skeleton(value: unknown): unknown {
  if (value === null) {
    return "null";
  }
  if (Array.isArray(value)) {
    const kinds = new Map(
      value.map((one) => {
        const shape = skeleton(one);
        return [JSON.stringify(shape), shape];
      }),
    );
    return [...kinds.keys()].sort().map((key) => kinds.get(key));
  }
  if (typeof value === "object") {
    const fields = value as Record<string, unknown>;
    return Object.fromEntries(
      Object.keys(fields)
        .sort()
        .map((key) => [key, skeleton(fields[key])]),
    );
  }
  return typeof value;
}

/** What the desk was asked: the method, the path with its query, and what came with it (a form as it is, JSON read). */
export interface Asked {
  method: string;
  path: string;
  body: unknown;
}

/** The routes the stand-in answers. */
const ROUTES = [
  "GET /api/info",
  "GET /api/labels",
  "POST /api/labels",
  "PUT /api/labels/order",
  "PATCH /api/labels/{}",
  "DELETE /api/labels/{}",
  "GET /api/labels/{}/export",
  "POST /api/labels/{}/export",
  "DELETE /api/labels/{}/export",
  "PUT /api/labels/{}/order",
  "GET /api/labels/{}/templates",
  "POST /api/labels/{}/templates",
  "PUT /api/labels/{}/templates/order",
  "PATCH /api/labels/{}/templates/{}",
  "DELETE /api/labels/{}/templates/{}",
  "POST /api/labels/{}/templates/{}/pictures",
  "PUT /api/labels/{}/templates/{}/pictures/order",
  "DELETE /api/labels/{}/templates/{}/pictures/{}",
  "GET /api/labels/{}/flow",
  "PUT /api/labels/{}/flow",
  "GET /api/jobs",
  "POST /api/jobs",
  "POST /api/jobs/keyframe",
  "PATCH /api/jobs/{}",
  "DELETE /api/jobs/{}",
  "POST /api/jobs/{}/cancel",
  "POST /api/jobs/{}/takes",
  "DELETE /api/jobs/{}/takes/{}",
  "POST /api/jobs/{}/takes/{}/settle",
  "POST /api/jobs/{}/takes/{}/retake",
  "POST /api/jobs/{}/takes/{}/refine",
  "POST /api/jobs/{}/takes/{}/upscale",
  "POST /api/jobs/{}/takes/{}/remove-background",
  "POST /api/jobs/{}/takes/{}/ripple",
  "GET /api/jobs/{}/pictures/{}",
  "GET /api/jobs/{}/takes/{}/still",
  "GET /api/jobs/{}/takes/{}/midway/{}",
  "GET /api/assets",
  "POST /api/assets",
  "PATCH /api/assets/{}",
  "DELETE /api/assets/{}",
  "GET /api/catalog/videos",
  "POST /api/catalog/videos",
  "PATCH /api/catalog/videos/{}",
  "DELETE /api/catalog/videos/{}",
  "GET /api/refmods",
  "POST /api/refmods",
  "PUT /api/refmods/{}",
  "PATCH /api/refmods/{}",
  "DELETE /api/refmods/{}",
  "POST /api/refmod-clone",
  "POST /api/refmod-describe",
  "POST /api/refmod-translate",
  "POST /api/cue-translate",
  "POST /api/refmod-decode",
  "GET /api/hold",
  "PUT /api/hold",
  "DELETE /api/hold",
  "GET /api/voice/voices",
  "GET /api/voice/generations",
  "POST /api/voice/speech",
  "GET /api/image-desk/finals",
  "GET /api/image-desk/labels",
  "GET /api/image-desk/album",
  "GET /api/image-desk/characters",
  "POST /api/image-desk/import",
  "POST /api/image-desk/inbox",
] as const;
export const routes: readonly string[] = ROUTES;

/** The fields of a job its order gave it: they stay when it goes on to another state. */
const ORDERED = [
  "id",
  "created_unix",
  "created_micros",
  "instruction",
  "setting",
  "raw",
  "seconds",
  "shape",
  "pictures",
  "label",
  "model",
  "kind",
  "image_model",
  "wording",
  "steps",
  "milestone",
  "cut",
  "between",
  "refmods",
  "loras",
  "auto_seconds",
];

/** The words the jobs of the samples were ordered with. */
const WORDS = sample<Job>("ordered").body.instruction;

/** A PNG of 32x18: every picture of the stand-in. */
const PNG = Uint8Array.from(
  atob(
    "iVBORw0KGgoAAAANSUhEUgAAACAAAAASCAIAAAC1qksFAAAAIUlEQVR4nGPUqDjBQEvARFPTRy0YtWDUglELRi0YtQAKABYMAYyh/y6gAAAAAElFTkSuQmCC",
  ),
  (letter) => letter.charCodeAt(0),
);

/** `value`, a copy, with `change` made to each of its strings. */
function strings<T>(value: T, change: (text: string) => string): T {
  const walk = (one: unknown): unknown => {
    if (typeof one === "string") {
      return change(one);
    }
    if (Array.isArray(one)) {
      return one.map(walk);
    }
    if (one !== null && typeof one === "object") {
      return Object.fromEntries(
        Object.entries(one).map(([key, field]) => [key, walk(field)]),
      );
    }
    return one;
  };
  return walk(value) as T;
}

/** `value`, a copy, with the id `from` put as `to` (where it is not part of a longer one), and the words of the samples as `words`. */
function renamed<T>(value: T, from: string, to: string, words: string): T {
  const name = new RegExp(`${from}(?!\\d)`, "g");
  return strings(value, (text) =>
    text.replace(name, to).replaceAll(WORDS, words),
  );
}

/** `value` with its times (the fields named `…_unix` and `…_micros`) put to now, as the desk notes them when a state begins. */
function stamped<T>(value: T): T {
  const now = Date.now();
  const walk = (one: unknown): unknown => {
    if (Array.isArray(one)) {
      return one.map(walk);
    }
    if (one !== null && typeof one === "object") {
      return Object.fromEntries(
        Object.entries(one).map(([key, field]) => [
          key,
          typeof field === "number" && key.endsWith("_unix")
            ? Math.floor(now / 1000)
            : typeof field === "number" && key.endsWith("_micros")
              ? now * 1000
              : walk(field),
        ]),
      );
    }
    return one;
  };
  return walk(value) as T;
}

/** The job of sample `name`: an answer that is a job, or the last job a list of jobs names. */
function kept(name: string): Job {
  const body = sample<Job | { jobs: Job[] }>(name).body;
  return "jobs" in body ? body.jobs[body.jobs.length - 1] : body;
}

/** A picture an order handed in, as the desk keeps it: a picture of a job of the samples. */
const PICTURE: Picture = kept("jobs.pictures").pictures.first!;

/** The fields of an order that hand in a picture, each for its slot. */
const SLOTS = ["first", "last", "base", "ref"];

/** An asset of the local library as the desk lists it: a copy of the first of the samples, with `fields` put in. */
export function assetItem(fields: Partial<Asset>): Asset {
  return {
    ...sample<{ assets: Asset[] }>("assets").body.assets[0],
    ...fields,
  };
}

/**
 * A desk in memory. `info` names the sample of what it offers: "info" (two video models and
 * image models of three families) or "info.one" (one video model, no image model).
 */
export function fakeDesk(options: { info?: string } = {}) {
  const info: Info = {
    ...sample<Info>(options.info ?? "info").body,
    version: PAGE_VERSION,
  };
  const labels: Label[] = sample<{ labels: Label[] }>("labels").body.labels;
  const jobs: Job[] = [];
  const exports: Record<string, Export> = {};
  const assets: Asset[] = sample<{ assets: Asset[] }>("assets").body.assets;
  const catalogVideos: CatalogVideo[] = [];
  let nextCatalogSeq = 1;
  /** Per-label asset overrides when a test explicitly calls `stocks(id, list)`. */
  const stocked = new Map<string, Asset[]>();
  const asked: Asked[] = [];
  const strays: string[] = [];
  /** The templates of each label, by its id. */
  const templates = new Map<string, Template[]>();
  /** The flow of templates each label keeps, by its id. */
  const flows = new Map<string, Flow>();
  let templatesMade = 0;
  /** How many pictures were added to templates: each is named by its number. */
  let picturesAdded = 0;
  let assetsMade = 0;
  /** Those who hold the queue, in the order they began to. */
  const holds: Hold[] = [];
  let refmodsAvailable = false;
  const refmods: string[] = [];
  const refmodItems = new Map<string, RefmodItem>();
  /** image-desk's drawn finished pictures, newest first, and its characters: those of the samples until a test puts others. */
  const shelf: DeskFinal[] = sample<{ finals: DeskFinal[] }>(
    "image-desk-finals",
  ).body.finals;
  const characters: DeskCharacter[] = sample<{ characters: DeskCharacter[] }>(
    "image-desk-characters",
  ).body.characters;
  /** image-desk's labels, and the pictures of its album, the last put in first: none until a test puts some in. */
  const deskLabels: DeskLabel[] = sample<{ labels: DeskLabel[] }>(
    "image-desk-labels",
  ).body.labels;
  const album: DeskAlbumPicture[] = [];
  /** The pictures image-desk's inbox was handed, in the order they came. */
  const inbox: Deposited[] = [];

  function buildRefmodItem(name: string): RefmodItem {
    const existing = refmodItems.get(name);
    if (existing) {
      return {
        category: "",
        tags: [],
        ...structuredClone(existing),
      };
    }
    const slash = name.lastIndexOf("/");
    return {
      name,
      dir: slash === -1 ? "" : name.slice(0, slash),
      kind: "bundle",
      tokens: 1024,
      members: 1,
      resolution: 1024,
      description: "",
      assets: [],
      category: "",
      tags: [],
      can_manage: false,
      can_overwrite: false,
      can_decode: true,
      updated_unix: 1800000000,
    };
  }

  function refmodsList() {
    const sorted = [...refmods].sort();
    return {
      refmods: sorted,
      items: sorted.map(buildRefmodItem),
    };
  }
  const held = new Map<string, (() => void)[]>();
  const failing = new Map<string, Sample | null>();
  const leading = new Map<string, string[]>();
  let [jobsMade, labelsMade] = [0, 0];

  /** A job of the state of `template` (a job of a sample), with `words` and an id of its own. */
  function made(template: Job, words: string): Job {
    jobsMade += 1;
    const job = stamped(
      renamed(template, template.id, `job-${jobsMade}`, words),
    );
    job.label = "default";
    return job;
  }

  /**
   * Gives the takes of `takes` that were made with the models of `template` (a job of a
   * sample, which was ordered with the models the desk offers first) those of `job`, which
   * its order named: a take added with a model of its own keeps it.
   */
  function ownModels(takes: Take[], template: Job, job: Job) {
    const named = (one: { name: string } | null) => one?.name ?? null;
    for (const take of takes) {
      if (named(take.model) === named(template.model)) {
        take.model = structuredClone(job.model);
      }
      if (named(take.image_model) === named(template.image_model)) {
        take.image_model = structuredClone(job.image_model);
      }
    }
  }

  /** Puts `job` in the state of `template`: it keeps what its order gave it. */
  function become(job: Job, template: Job) {
    const next = stamped(
      renamed(template, template.id, job.id, job.instruction),
    ) as unknown as Record<string, unknown>;
    ownModels(next.takes as Take[], template, job);
    const own = job as unknown as Record<string, unknown>;
    for (const key of ORDERED) {
      next[key] = own[key];
    }
    // a prompt that came with the order is the one every take is made from
    if (job.wording === "given") {
      next.prompt = own.prompt;
    }
    for (const key of Object.keys(own)) {
      delete own[key];
    }
    Object.assign(own, next);
  }

  function job(id: string): Job | undefined {
    return jobs.find((one) => one.id === id);
  }

  /**
   * The model named `name` that a take of `one` is added with, as the desk writes it down: a
   * video model of what it offers (with no volume where it changes none), or a still's
   * image model. `undefined` for a name it does not offer.
   */
  function modelNamed(one: Job, name: string): Model | ImageModel | undefined {
    if (one.kind === "still") {
      return structuredClone(
        info.image_models.find((model) => model.name === name),
      );
    }
    const model = structuredClone(
      info.models.find((each) => each.name === name),
    );
    if (model && !model.volume_db) {
      delete model.volume_db;
    }
    return model;
  }

  /**
   * The pictures of the job `form` orders: each file it hands in, or asset of the library it
   * names, in its slot (src/http.rs reads them so), under the name of its file in the job
   * (as the samples name them: first.png, ref1.png…).
   */
  function picturesOf(form: FormData): Job["pictures"] & {
    steps: NonNullable<Job["steps"]>;
  } {
    const pictures: Job["pictures"] = {
      first: null,
      last: null,
      base: null,
      refs: [],
    };
    // a still's steps after the first: each `step` begins one, and the refs after it are its own
    const steps: NonNullable<Job["steps"]> = [];
    for (const [field, value] of form.entries()) {
      if (field === "step") {
        steps.push({
          instruction: String(value),
          refs: [],
          prompt: null,
        });
        continue;
      }
      if (!SLOTS.includes(field)) {
        continue;
      }
      const asset =
        typeof value === "string" && value.startsWith("asset:")
          ? value.slice("asset:".length)
          : null;
      if (typeof value === "string" && asset === null) {
        // a picture the desk cannot read refuses the order: a test says so with `fails`
        strays.push(`a picture the stand-in cannot keep: ${field} ${value}`);
        continue;
      }
      const step = field === "ref" ? steps.at(-1) : undefined;
      const foundAsset =
        asset !== null
          ? (assets.find((a) => a.id === asset) ??
            [...stocked.values()].flat().find((a) => a.id === asset))
          : undefined;
      const one: Picture = {
        ...structuredClone(PICTURE),
        file: step
          ? `step${steps.length + 1}-ref${step.refs.length + 1}.png`
          : field === "ref"
            ? `ref${pictures.refs.length + 1}.png`
            : `${field}.png`,
        name:
          asset === null
            ? (value as File).name
            : (foundAsset?.name ?? `${asset}.png`),
      };
      if (asset !== null) {
        one.asset = asset;
      }
      if (step) {
        step.refs.push(one);
      } else if (field === "ref") {
        pictures.refs.push(one);
      } else {
        pictures[field as "first" | "last" | "base"] = one;
      }
    }
    return { ...pictures, steps };
  }

  /** Adds a label after the others, as the real desk makes one. */
  function label(name: string): Label {
    labelsMade += 1;
    const added = sample<Label>("label-added").body;
    const one = { ...added, id: `label-${labelsMade}`, name };
    labels.push(one);
    return one;
  }

  /** A label as the desk tells it: with how many jobs and videos are under it. */
  function counted(one: Label): Label {
    const under = jobs.filter((job) => job.label === one.id);
    return { ...one, jobs: under.length, videos: listed(under).length };
  }

  /** The ids of the finished videos among `under`: what an export of their label joins (mirrors `src/join.rs`). */
  function listed(under: Job[]): string[] {
    const keyframes = under
      .filter((job) => job.kind === "still" && job.milestone)
      .map((job) => job.id);
    const finishedVideos = under.filter(
      (job) => job.kind === "video" && job.using !== null && !job.archived,
    );
    const storyboard: string[] = [];
    const picked = new Set<string>();
    for (let i = 0; i + 1 < keyframes.length; i += 1) {
      const a = keyframes[i];
      const b = keyframes[i + 1];
      const matching = finishedVideos.filter(
        (job) => job.between?.[0] === a && job.between?.[1] === b,
      );
      const chosen =
        [...matching].reverse().find((job) => job.milestone) ??
        matching[matching.length - 1];
      if (chosen && !picked.has(chosen.id)) {
        picked.add(chosen.id);
        storyboard.push(chosen.id);
      }
    }
    for (const job of finishedVideos) {
      if (job.milestone && !picked.has(job.id)) {
        picked.add(job.id);
        storyboard.push(job.id);
      }
    }
    return storyboard.length > 0
      ? storyboard
      : finishedVideos.map((job) => job.id);
  }

  function answer(status: number, body?: unknown): Response {
    const headers: Record<string, string> = { "x-desk-version": desk.version };
    if (body === undefined || status === 204) {
      return new Response(null, { status, headers });
    }
    headers["content-type"] = "application/json";
    return new Response(JSON.stringify(body), { status, headers });
  }

  function png(status: number): Response {
    return new Response(new Blob([PNG], { type: "image/png" }), {
      status,
      headers: { "x-desk-version": desk.version, "content-type": "image/png" },
    });
  }

  /** The status of sample `name`. */
  const status = (name: string) => samples[name].status;

  /** The answer of a desk whose settings name no image-desk. */
  function deskNotOffered(): Response {
    return answer(503, {
      error: "image_desk_not_offered",
      message: "image_desk.url is not configured",
    });
  }

  /**
   * Puts the hold of `by` (in the place of one of the same name, whose beginning it keeps) as
   * the desk answered one: `template` names the sample it is a copy of, and `minutes` how long
   * it lasts, `null` until it is lifted.
   */
  function put(
    template: string,
    by: string,
    reason: string,
    minutes: number | null,
  ): Hold {
    const now = Math.floor(Date.now() / 1000);
    const one: Hold = {
      ...sample<Holding>(template).body.holds[0],
      by,
      reason,
      since_unix: now,
      until_unix: minutes === null ? null : now + minutes * 60,
    };
    const at = holds.findIndex((each) => each.by === by);
    if (at === -1) {
      holds.push(one);
    } else {
      holds[at] = { ...one, since_unix: holds[at].since_unix };
    }
    return one;
  }

  /** Where the queue stands, as sample `name` answers it. The stand-in borrows no GPU: it is idle once no job is made. */
  function standing(name: string): Response {
    const takes = jobs.flatMap((one) => one.takes);
    const making = takes.filter((take) =>
      ["waiting", "generating"].includes(take.phase),
    ).length;
    return answer(status(name), {
      ...sample<Holding>(name).body,
      held: holds.length > 0,
      holds: structuredClone(holds),
      making,
      queued: takes.filter((take) => ["queued", "writing"].includes(take.phase))
        .length,
      idle: making === 0,
    });
  }

  interface Call {
    /** The parts of the path: `parts[3]` is the id in /api/jobs/{id}. */
    parts: string[];
    query: URLSearchParams;
    body: unknown;
  }
  type Handler = (call: Call) => Response;

  /** Runs `then` with the job the path names, or tells that there is none. */
  const withJob =
    (then: (one: Job, call: Call) => Response): Handler =>
    (call) => {
      const one = job(call.parts[3]);
      if (!one) {
        strays.push(`no job ${call.parts[3]}`);
        return answer(404);
      }
      return then(one, call);
    };
  const labelOf = (call: Call) => decodeURIComponent(call.parts[3]);
  /** The templates of the label the path names. */
  const templatesOf = (call: Call) => {
    const id = labelOf(call);
    if (!templates.has(id)) {
      templates.set(id, []);
    }
    return templates.get(id)!;
  };
  /** The templates of a label as the desk answers them after sample `name`. */
  const templatesAnswer = (name: string, list: Template[]) =>
    answer(status(name), { templates: structuredClone(list) });
  /** Whether a template other than `id` among `list` has the name `name`, as the desk compares them. */
  const takenBy = (list: Template[], name: string | undefined, id = "") =>
    name !== undefined &&
    list.some((one) => one.name === name.trim() && one.id !== id);
  const templateTaken = () =>
    answer(
      status("refused.template-taken"),
      sample("refused.template-taken").body,
    );

  /** A still ordered of a picture by templates of its label (`templates`, in their order), as the desk makes one: its steps are the templates, each with its model. */
  function orderedOfTemplates(form: FormData): Response {
    const label = String(form.get("label") ?? "default");
    const list = templates.get(label) ?? [];
    const chosen = form
      .getAll("templates")
      .map((id) => list.find((one) => one.id === id));
    if (chosen.some((one) => one === undefined)) {
      strays.push(`an order of templates the label does not keep: ${label}`);
      return answer(404);
    }
    const [first, ...rest] = chosen as Template[];
    const modelOf = (one: Template) =>
      structuredClone(
        info.image_models.find((model) => model.name === one.model),
      );
    const one = made(kept("ordered.templates"), first.name);
    one.label = label;
    one.templates = form.getAll("templates").map(String);
    one.prompt = first.prompt;
    one.image_model = modelOf(first) ?? one.image_model;
    // copies of the templates' pictures, under the names of their slots in the job
    const copies = (refs: Picture[], file: (n: number) => string) =>
      refs.map((picture, n) => ({
        ...structuredClone(picture),
        file: file(n + 1),
      }));
    one.steps = rest.map((step, k) => ({
      instruction: step.name,
      refs: copies(step.refs, (n) => `step${k + 2}-ref${n}.png`),
      prompt: step.prompt,
      model: modelOf(step),
    }));
    const { base } = picturesOf(form);
    one.pictures = {
      first: null,
      last: null,
      base,
      refs: copies(first.refs, (n) => `ref${n}.png`),
    };
    jobs.push(one);
    return answer(status("ordered.templates"), one);
  }

  const handlers: Record<(typeof ROUTES)[number], Handler> = {
    "GET /api/info": () => answer(status("info"), info),
    "GET /api/labels": () =>
      answer(status("labels"), {
        ...sample("labels").body!,
        labels: labels.map(counted),
      }),
    "POST /api/labels": ({ body }) => {
      const { name } = body as { name: string };
      return answer(status("label-added"), counted(label(name)));
    },
    "PUT /api/labels/order": ({ body }) => {
      const { labels: ids } = body as { labels: string[] };
      const named = ids
        .map((id) => labels.find((one) => one.id === id))
        .filter((one): one is Label => one !== undefined);
      const order = [...named, ...labels.filter((one) => !named.includes(one))];
      labels.splice(0, labels.length, ...order);
      return answer(status("labels-arranged"), {
        labels: labels.map(counted),
      });
    },
    "PATCH /api/labels/{}": (call) => {
      const one = labels.find((each) => each.id === labelOf(call));
      Object.assign(one ?? {}, call.body);
      return answer(status("label-changed"), one && counted(one));
    },
    "DELETE /api/labels/{}": (call) => {
      labels.splice(
        labels.findIndex((each) => each.id === labelOf(call)),
        1,
      );
      return answer(status("label-removed"));
    },
    "GET /api/labels/{}/export": (call) =>
      answer(status("export.none"), {
        ...sample("export.none").body!,
        export: exports[labelOf(call)] ?? null,
      }),
    "POST /api/labels/{}/export": (call) => {
      const started = stamped(
        sample<{ export: Export }>("export-started").body,
      );
      exports[labelOf(call)] = started.export;
      return answer(status("export-started"), started);
    },
    "DELETE /api/labels/{}/export": (call) => {
      delete exports[labelOf(call)];
      return answer(status("export-forgotten"));
    },
    "PUT /api/labels/{}/order": (call) => {
      const { jobs: ids } = call.body as { jobs: string[] };
      const under = jobs.filter((one) => one.label === labelOf(call));
      const named = ids
        .map((id) => under.find((one) => one.id === id))
        .filter((one) => one !== undefined);
      const order = [...named, ...under.filter((one) => !named.includes(one))];
      let next = 0;
      jobs.forEach((one, n) => {
        if (one.label === labelOf(call)) {
          jobs[n] = order[next];
          next += 1;
        }
      });
      return answer(status("order"), {
        jobs: order.map((one) => one.id),
        videos: listed(order),
      });
    },
    "GET /api/labels/{}/templates": (call) =>
      templatesAnswer("templates", templatesOf(call)),
    "POST /api/labels/{}/templates": (call) => {
      const list = templatesOf(call);
      const asked = call.body as {
        job: string;
        take: number;
        name: string;
        prompt?: string;
        model?: string;
      };
      if (takenBy(list, asked.name)) {
        return templateTaken();
      }
      const from = job(asked.job);
      const take = from?.takes.find((one) => one.n === asked.take);
      templatesMade += 1;
      const one: Template = {
        id: `template-${templatesMade}`,
        name: asked.name.trim(),
        prompt: (asked.prompt ?? take?.prompt ?? "").trim(),
        model: asked.model ?? take?.image_model?.name ?? null,
        offered: true,
        refs: structuredClone(from?.pictures.refs ?? []),
      };
      list.push(one);
      return answer(status("template-added"), {
        template: one.id,
        templates: structuredClone(list),
      });
    },
    "PUT /api/labels/{}/templates/order": (call) => {
      const list = templatesOf(call);
      const { templates: ids } = call.body as { templates: string[] };
      const named = ids
        .map((id) => list.find((one) => one.id === id))
        .filter((one) => one !== undefined);
      const order = [...named, ...list.filter((one) => !named.includes(one))];
      list.splice(0, list.length, ...order);
      return templatesAnswer("templates-arranged", list);
    },
    "PATCH /api/labels/{}/templates/{}": (call) => {
      const list = templatesOf(call);
      const one = list.find((each) => each.id === call.parts[5]);
      const change = call.body as {
        name?: string;
        prompt?: string;
        model?: string;
      };
      if (takenBy(list, change.name, one?.id)) {
        return templateTaken();
      }
      Object.assign(one ?? {}, {
        ...(change.name === undefined ? {} : { name: change.name.trim() }),
        ...(change.prompt === undefined
          ? {}
          : { prompt: change.prompt.trim() }),
        ...(change.model === undefined
          ? {}
          : { model: change.model, offered: true }),
      });
      return templatesAnswer("template-changed", list);
    },
    "DELETE /api/labels/{}/templates/{}": (call) => {
      const list = templatesOf(call);
      list.splice(
        list.findIndex((each) => each.id === call.parts[5]),
        1,
      );
      return templatesAnswer("template-removed", list);
    },
    "POST /api/labels/{}/templates/{}/pictures": (call) => {
      const list = templatesOf(call);
      const one = list.find((each) => each.id === call.parts[5]);
      if (!one) {
        strays.push(`no template ${call.parts[5]}`);
        return answer(404);
      }
      for (const given of (call.body as FormData).getAll("ref")) {
        picturesAdded += 1;
        const tail = typeof given === "string" ? given.split("/").pop() : null;
        one.refs.push({
          file: `ref-${picturesAdded}.png`,
          width: 80,
          height: 40,
          name: typeof given === "string" ? (tail ?? given) : given.name,
        });
      }
      return templatesAnswer("template-pictures-added", list);
    },
    "PUT /api/labels/{}/templates/{}/pictures/order": (call) => {
      const list = templatesOf(call);
      const one = list.find((each) => each.id === call.parts[5]);
      const { refs: files } = call.body as { refs: string[] };
      if (one) {
        const named = files
          .map((file) => one.refs.find((each) => each.file === file))
          .filter((each) => each !== undefined);
        one.refs = [
          ...named,
          ...one.refs.filter((each) => !named.includes(each)),
        ];
      }
      return templatesAnswer("template-pictures-arranged", list);
    },
    "DELETE /api/labels/{}/templates/{}/pictures/{}": (call) => {
      const list = templatesOf(call);
      const one = list.find((each) => each.id === call.parts[5]);
      const file = decodeURIComponent(call.parts[7]);
      if (one) {
        one.refs = one.refs.filter((each) => each.file !== file);
      }
      return templatesAnswer("template-picture-removed", list);
    },
    "GET /api/labels/{}/flow": (call) => {
      const list = templatesOf(call);
      const kept = flows.get(labelOf(call)) ?? sample<Flow>("flow").body;
      const templates = kept.templates.filter((id) =>
        list.some((one) => one.id === id),
      );
      return answer(status("flow"), { ...kept, templates });
    },
    "PUT /api/labels/{}/flow": (call) => {
      const list = templatesOf(call);
      const asked = call.body as Flow;
      const kept = {
        templates: asked.templates.filter((id) =>
          list.some((one) => one.id === id),
        ),
        takes: asked.takes,
      };
      flows.set(labelOf(call), kept);
      return answer(status("flow-kept"), kept);
    },
    "GET /api/jobs": ({ query }) => {
      const under = jobs.filter(
        (one) => one.label === (query.get("label") ?? "default"),
      );
      return answer(status("jobs.done"), {
        ...sample("jobs.done").body!,
        jobs: under,
        videos: listed(under),
      });
    },
    "POST /api/jobs": ({ body }) => {
      const form = body as FormData;
      if (form.has("templates")) {
        return orderedOfTemplates(form);
      }
      const still = form.get("kind") === "still";
      const instruction = String(form.get("instruction") ?? "");
      const prompt = String(form.get("prompt") ?? "");
      // a video ordered with a prompt and no words: its words are the prompt
      const raw = !still && instruction.trim() === "" && prompt.trim() !== "";
      const ordered = still ? "ordered.still" : raw ? "ordered.raw" : "ordered";
      const one = made(kept(ordered), raw ? prompt : instruction);
      one.label = String(form.get("label") ?? "default");
      if (form.has("setting")) {
        one.setting = String(form.get("setting"));
      }
      if (form.has("seconds")) {
        const rawSec = String(form.get("seconds"));
        if (rawSec === "auto") {
          one.auto_seconds = true;
          one.seconds = info.default_seconds;
        } else {
          one.seconds = Number(rawSec);
        }
      }
      if (form.has("shape")) {
        one.shape = form.get("shape") as Shape;
      }
      const template = structuredClone(one);
      const multiModels = form.getAll("models").map(String);
      const firstModelName =
        multiModels[0] ?? (form.get("model") as string | null);
      if (still) {
        one.image_model =
          info.image_models.find((model) => model.name === firstModelName) ??
          one.image_model;
      } else {
        one.model =
          info.models.find((model) => model.name === firstModelName) ??
          one.model;
      }
      ownModels(one.takes, template, one);
      const stepsStr = form.get("steps");
      const mpStr = form.get("megapixels");
      const refSizeStr = form.get("ref_image_size");
      const sampleSteps =
        !still && typeof stepsStr === "string" && stepsStr.trim() !== ""
          ? Number(stepsStr)
          : undefined;
      const megapixels =
        !still && typeof mpStr === "string" && mpStr.trim() !== ""
          ? Number(mpStr)
          : undefined;
      const refImageSize =
        !still && typeof refSizeStr === "string" && refSizeStr.trim() === "max"
          ? ("max" as const)
          : undefined;
      if (sampleSteps !== undefined) {
        one.takes[0].sample_steps = sampleSteps;
        (one as unknown as Record<string, unknown>).sample_steps = sampleSteps;
      }
      if (megapixels !== undefined) {
        one.takes[0].megapixels = megapixels;
        (one as unknown as Record<string, unknown>).megapixels = megapixels;
      }
      if (refImageSize !== undefined) {
        one.takes[0].ref_image_size = refImageSize;
        (one as unknown as Record<string, unknown>).ref_image_size =
          refImageSize;
      }
      const refmodNames = form
        .getAll("refmod")
        .map((v) => String(v).trim())
        .filter((v) => v !== "");
      if (!still && refmodNames.length > 0) {
        one.refmods = [...new Set(refmodNames)];
      }
      const loraNames = form
        .getAll("lora")
        .map((v) => String(v).trim())
        .filter((v) => v !== "");
      if (!still && loraNames.length > 0) {
        one.loras = [...new Set(loraNames)];
      }
      const betweenFirst = form.get("between_first");
      const betweenLast = form.get("between_last");
      if (
        !still &&
        typeof betweenFirst === "string" &&
        betweenFirst.trim() !== "" &&
        typeof betweenLast === "string" &&
        betweenLast.trim() !== ""
      ) {
        one.between = [betweenFirst.trim(), betweenLast.trim()];
      }
      const cutFlag = form.get("cut");
      if (
        !still &&
        (one.between !== undefined ||
          (typeof cutFlag === "string" &&
            ["true", "1", "on"].includes(cutFlag.trim().toLowerCase())))
      ) {
        one.cut = true;
      }
      const countRaw = form.get("count");
      const rounds =
        typeof countRaw === "string" && countRaw.trim() !== ""
          ? Math.max(1, Number(countRaw))
          : 1;
      const baseModels =
        multiModels.length > 0
          ? multiModels
          : [
              firstModelName ??
                (still ? (info.default_image_model ?? "") : info.default_model),
            ];
      const extraModels: string[] = [];
      for (let r = 0; r < rounds; r += 1) {
        for (let m = 0; m < baseModels.length; m += 1) {
          if (r === 0 && m === 0) {
            continue;
          }
          extraModels.push(baseModels[m]);
        }
      }
      if (extraModels.length > 0) {
        const added = kept("take-added").takes.at(-1)!;
        for (const name of extraModels) {
          const model = name ? modelNamed(one, name) : null;
          const take: Take = stamped({
            ...added,
            n: one.last_take + 1,
            model: one.model,
            image_model: one.image_model,
          });
          if (model && still) {
            take.image_model = model as ImageModel;
          } else if (model) {
            take.model = model as Model;
          }
          if (sampleSteps !== undefined) {
            take.sample_steps = sampleSteps;
          }
          if (megapixels !== undefined) {
            take.megapixels = megapixels;
          }
          if (refImageSize !== undefined) {
            take.ref_image_size = refImageSize;
          }
          one.takes.push(take);
          one.last_take = take.n;
        }
      }
      // an empty prompt is none: the LLM writes one
      const clipPrompts = form
        .getAll("clip_prompt")
        .map((v) => String(v).trim())
        .filter((v) => v !== "");
      if (clipPrompts.length > 0 && !still) {
        one.prompt = clipPrompts[0];
        one.clip_prompts = clipPrompts;
        one.wording = "given";
      } else if (prompt.trim() !== "" && !raw) {
        one.prompt = prompt;
        one.wording = "given";
      }
      const seedRaw = form.get("seed");
      if (typeof seedRaw === "string" && seedRaw.trim() !== "") {
        const parsedSeed = Number(seedRaw);
        if (Number.isFinite(parsedSeed)) {
          one.seed = parsedSeed;
          one.takes[0].seed = parsedSeed;
        }
      }
      const { steps, ...pictures } = picturesOf(form);
      one.pictures = pictures;
      if (steps.length > 0) {
        one.steps = steps;
      }
      jobs.push(one);
      return answer(status(ordered), one);
    },
    "POST /api/jobs/keyframe": ({ body }) => {
      const form = body as FormData;
      const pic = form.get("picture");
      const rawTitle = String(form.get("title") ?? "").trim();
      const derivedName =
        typeof pic === "string"
          ? pic
              .split("/")
              .at(-1)
              ?.replace(/\.[^.]+$/, "")
          : pic instanceof File
            ? pic.name.replace(/\.[^.]+$/, "")
            : undefined;
      const title = rawTitle || derivedName || "キーフレーム";
      const one = made(kept("jobs.still"), title);
      one.label = String(form.get("label") ?? "default");
      one.raw = true;
      one.wording = "given";
      one.prompt = null;
      (one as unknown as Record<string, unknown>).prompt_id = null;
      one.image_model = null;
      const milestoneFlag = form.get("milestone");
      const milestone =
        milestoneFlag === null
          ? true
          : !["false", "0"].includes(String(milestoneFlag).trim());
      if (milestone) {
        one.milestone = true;
      } else {
        delete one.milestone;
      }
      const sourceJob = form.get("source_job");
      const sourceTake = form.get("source_take");
      const sourceTime = form.get("source_time");
      if (typeof sourceJob === "string" && typeof sourceTake === "string") {
        one.source = {
          job_id: sourceJob,
          take: Number(sourceTake),
          ...(typeof sourceTime === "string"
            ? { time_secs: Number(sourceTime) }
            : {}),
        };
      }
      one.chosen = 1;
      one.using = 1;
      one.phase = "done";
      one.video = "still.png";
      one.seed = 0;
      one.took = {
        writing: null,
        waiting: null,
        swapping: null,
        generating: null,
      };
      one.takes = [
        {
          ...one.takes[0],
          n: 1,
          seed: 0,
          phase: "done",
          video: "still.png",
          image_model: null,
          ...({ prompt_id: null } as Record<string, unknown>),
          took: {
            writing: null,
            waiting: null,
            swapping: null,
            generating: null,
          },
        },
      ];
      delete one.takes[0].prompt;
      jobs.push(one);
      return answer(201, one);
    },
    "PATCH /api/jobs/{}": withJob((one, { body }) => {
      const {
        label: under,
        chosen,
        milestone,
        archived,
        between,
      } = body as {
        label?: string;
        chosen?: number;
        milestone?: boolean;
        archived?: boolean;
        between?: [string, string] | null;
      };
      if (chosen !== undefined) {
        // which take the job then shows is the desk's rule: the state it answered with
        become(one, kept("chosen"));
      }
      if (under !== undefined) {
        one.label = under;
      }
      if (milestone !== undefined) {
        if (milestone) {
          one.milestone = true;
          delete one.archived;
        } else {
          delete one.milestone;
        }
      }
      if (archived !== undefined) {
        if (archived && one.milestone) {
          return answer(409, {
            error: "milestone_archived",
            message: "a confirmed Storyboard asset cannot be archived",
          });
        }
        if (archived) {
          one.archived = true;
        } else {
          delete one.archived;
        }
      }
      if (between !== undefined) {
        if (between === null) {
          delete one.between;
        } else {
          one.between = between;
        }
      }
      const sampleName =
        chosen !== undefined
          ? "chosen"
          : milestone !== undefined
            ? "milestone"
            : "moved";
      return answer(status(sampleName), one);
    }),
    "DELETE /api/jobs/{}": withJob((one) => {
      jobs.splice(jobs.indexOf(one), 1);
      return answer(status("deleted"));
    }),
    "POST /api/jobs/{}/cancel": withJob((one) => {
      become(one, kept("cancelled"));
      return answer(status("cancelled"), one);
    }),
    "POST /api/jobs/{}/takes": withJob((one, { body }) => {
      // the take the real desk added: the last of its answer, with the seed it was asked for,
      // and the model (a take for each of the models)
      const added = kept("take-added").takes.at(-1)!;
      const asked = (body ?? {}) as {
        seed?: number;
        retake?: number;
        model?: string;
        models?: string[];
        steps?: number;
        megapixels?: number;
        ref_image_size?: "match" | "max";
        count?: number;
      };
      if (asked.retake !== undefined) {
        strays.push("a take is made again under its own number, not added");
        return answer(400);
      }
      const seed = asked.seed;
      const names = asked.models ?? (asked.model ? [asked.model] : [null]);
      const models = names.map((name) => name && modelNamed(one, name));
      if (models.includes(undefined)) {
        strays.push(`a model the desk does not offer: ${names.join(", ")}`);
        return answer(400);
      }
      const rounds = Math.max(1, asked.count ?? 1);
      for (let r = 0; r < rounds; r += 1) {
        for (const model of models) {
          const take: Take = stamped({
            ...added,
            n: one.last_take + 1,
            seed: seed ?? added.seed,
            model: one.model,
            image_model: one.image_model,
          });
          if (model && one.kind === "still") {
            take.image_model = model as ImageModel;
          } else if (model) {
            take.model = model as Model;
          }
          if (asked.steps !== undefined && one.kind === "video") {
            take.sample_steps = asked.steps;
          }
          if (asked.megapixels !== undefined && one.kind === "video") {
            take.megapixels = asked.megapixels;
          }
          if (asked.ref_image_size === "max" && one.kind === "video") {
            take.ref_image_size = "max";
          }
          one.takes.push(take);
          one.last_take = take.n;
        }
      }
      return answer(status("take-added"), one);
    }),
    "DELETE /api/jobs/{}/takes/{}": withJob((one, { parts }) => {
      one.takes = one.takes.filter((take) => take.n !== Number(parts[5]));
      if (one.takes.length === 0) {
        jobs.splice(jobs.indexOf(one), 1);
      }
      return answer(status("take-deleted"));
    }),
    "POST /api/jobs/{}/takes/{}/retake": withJob((one, { parts }) => {
      // the take goes back in the queue as the real desk puts it: its number, seed and models
      // stay, nothing of the making before does
      const at = one.takes.findIndex((take) => take.n === Number(parts[5]));
      const take = one.takes[at];
      if (!take) {
        return answer(404);
      }
      const ended = take.phase === "failed" || take.phase === "cancelled";
      if (!ended || take.stopping) {
        return answer(409);
      }
      const queued = kept("retaken").takes[0];
      one.takes[at] = stamped({
        ...queued,
        n: take.n,
        seed: take.seed,
        model: take.model,
        image_model: take.image_model,
      });
      return answer(status("retaken"), one);
    }),
    "POST /api/jobs/{}/takes/{}/refine": withJob((one, { parts, body }) => {
      const source = one.takes.find((take) => take.n === Number(parts[5]));
      if (!source) {
        return answer(404);
      }
      const req = (body ?? {}) as {
        steps?: number;
        upscale?: boolean;
        upscale_megapixels?: number;
        upscale_preset?: string;
      };
      const added = kept("refined").takes.at(-1)!;
      const directUpscale =
        (req.upscale === true || req.upscale_megapixels !== undefined) &&
        req.steps === undefined &&
        source.sample_steps === undefined;
      const take: Take = stamped({
        ...added,
        n: one.last_take + 1,
        seed: source.seed,
        model: source.model,
        image_model: source.image_model,
      });
      if (req.steps !== undefined) {
        take.sample_steps = req.steps;
      }
      if (source.megapixels !== undefined) {
        take.megapixels = source.megapixels;
      }
      if (source.ref_image_size === "max") {
        take.ref_image_size = "max";
      }
      if (directUpscale) {
        delete take.refined_from;
        take.upscaled_from = source.n;
      } else {
        take.refined_from = source.n;
        if (req.upscale) {
          take.upscale = true;
        }
      }
      if (req.upscale_megapixels !== undefined) {
        take.upscale_megapixels = req.upscale_megapixels;
      }
      if (req.upscale_preset !== undefined) {
        take.upscale_preset = req.upscale_preset;
      }
      one.takes.push(take);
      one.last_take = take.n;
      return answer(status("refined"), one);
    }),
    "POST /api/jobs/{}/takes/{}/upscale": withJob((one, { parts, body }) => {
      const source = one.takes.find((take) => take.n === Number(parts[5]));
      if (!source) {
        return answer(404);
      }
      const req = (body ?? {}) as { upscale_preset?: string };
      const added = kept("upscaled").takes.at(-1)!;
      const take: Take = stamped({
        ...added,
        n: one.last_take + 1,
        seed: source.seed,
        model: source.model,
        image_model: source.image_model,
        upscaled_from: source.n,
      });
      if (req.upscale_preset !== undefined) {
        take.upscale_preset = req.upscale_preset;
      }
      one.takes.push(take);
      one.last_take = take.n;
      return answer(status("upscaled"), one);
    }),
    "POST /api/jobs/{}/takes/{}/remove-background": withJob(
      (one, { parts }) => {
        const source = one.takes.find((take) => take.n === Number(parts[5]));
        if (!source) {
          return answer(404);
        }
        const added = kept("cutout").takes.at(-1)!;
        const take: Take = stamped({
          ...added,
          n: one.last_take + 1,
          seed: source.seed,
          model: source.model,
          image_model: source.image_model,
          cutout_from: source.n,
        });
        one.takes.push(take);
        one.last_take = take.n;
        return answer(status("cutout"), one);
      },
    ),
    "POST /api/jobs/{}/takes/{}/ripple": withJob((one, { parts, body }) => {
      const n = Number(parts[5]);
      const source = one.takes.find((take) => take.n === n);
      if (!source) {
        return answer(404);
      }
      if (!info.ripple) {
        return answer(400, {
          error: "ripple_not_offered",
          message: "H3 Ripple is not configured in settings",
        });
      }
      const form = body as FormData;
      const note = String(
        form.get("note") ?? form.get("instruction") ?? "",
      ).trim();
      const baseTitle = one.instruction.trim();
      const instruction = note
        ? `${baseTitle}（コマ編集: ${note}）`
        : `${baseTitle}（コマ編集）`;
      const anchors: Array<{
        frame: number;
        time_secs: number;
        file: string;
        name: string;
      }> = [];
      for (const idx of [1, 2]) {
        const rawAnchor = form.get(`anchor_${idx}`);
        if (!rawAnchor) {
          continue;
        }
        const frameRaw = form.get(`frame_${idx}`);
        const timeRaw = form.get(`time_${idx}`);
        const frame =
          typeof frameRaw === "string" && frameRaw.trim() !== ""
            ? Math.max(0, Math.round(Number(frameRaw)))
            : Math.max(0, Math.round(Number(timeRaw ?? 0) * info.fps));
        const time_secs = Math.round((frame / info.fps) * 100) / 100;
        const name =
          rawAnchor instanceof File ? rawAnchor.name : String(rawAnchor);
        anchors.push({
          frame,
          time_secs,
          file: `ripple_anchor_${idx}.png`,
          name,
        });
      }
      if (anchors.length === 0) {
        return answer(400, {
          error: "invalid",
          message: "give at least one edited anchor frame (anchor_1)",
        });
      }
      const created = made(kept("rippled"), instruction);
      created.label = one.label;
      created.seconds = one.seconds;
      created.shape = one.shape;
      created.source = {
        job_id: one.id,
        take: n,
        time_secs: anchors[0].time_secs,
      };
      created.ripple = {
        video_file: "ripple_source.mp4",
        width: 160,
        height: 96,
        total_frames: Math.max(24, one.seconds * info.fps),
        anchors,
      };
      jobs.push(created);
      return answer(status("rippled"), created);
    }),
    "POST /api/jobs/{}/takes/{}/settle": withJob((one) => {
      // the takes that go and the one the job then shows are the desk's rule: the state it
      // answered with
      become(one, kept("settled"));
      return answer(status("settled"), one);
    }),
    "GET /api/jobs/{}/pictures/{}": () => png(status("picture")),
    "GET /api/jobs/{}/takes/{}/still": () => png(status("still")),
    "GET /api/jobs/{}/takes/{}/midway/{}": () => png(status("midway")),
    "GET /api/assets": ({ query }) => {
      const label = query.get("label");
      const list =
        label === null
          ? assets
          : stocked.has(label)
            ? stocked.get(label)!
            : assets.filter((a) => a.labels.includes(label));
      return answer(status(label === null ? "assets" : "assets.none"), {
        ...sample("assets").body!,
        assets: structuredClone(list),
      });
    },
    "POST /api/assets": ({ body }) => {
      const form = body as FormData;
      const file = (form.get("file") ?? form.get("picture")) as File | null;
      const url = form.get("url");
      const label = form.get("label");
      assetsMade += 1;
      const id = assetsMade.toString(16).padStart(16, "0");
      const urlName =
        typeof url === "string"
          ? decodeURIComponent(
              url.split(/[?#]/)[0].split("/").filter(Boolean).at(-1) ?? "",
            )
          : "";
      const one: Asset = {
        ...sample<Asset>("asset-added").body,
        id,
        file: `${id}.png`,
        name: file?.name || urlName || `${id}.png`,
        labels: typeof label === "string" && label.trim() !== "" ? [label] : [],
      };
      assets.unshift(one);
      return answer(status("asset-added"), one);
    },
    "PATCH /api/assets/{}": ({ parts, body }) => {
      const id = decodeURIComponent(parts[3]);
      const target = assets.find((a) => a.id === id);
      if (!target) {
        return answer(404, { error: "not_found", message: "no such asset" });
      }
      const patch = (body ?? {}) as {
        name?: string;
        category?: string;
        tags?: string[];
        note?: string;
      };
      if (patch.name !== undefined) target.name = patch.name;
      if (patch.category !== undefined) target.category = patch.category;
      if (patch.tags !== undefined) target.tags = [...patch.tags];
      if (patch.note !== undefined) target.note = patch.note;
      return answer(200, { ...target });
    },
    "DELETE /api/assets/{}": ({ parts }) => {
      const id = decodeURIComponent(parts[3]);
      const at = assets.findIndex((a) => a.id === id);
      if (at !== -1) {
        assets.splice(at, 1);
      }
      for (const [k, list] of stocked) {
        stocked.set(
          k,
          list.filter((a) => a.id !== id),
        );
      }
      return answer(status("asset-removed"));
    },
    "GET /api/catalog/videos": ({ query }) => {
      const role = query.get("role")?.trim() ?? "";
      const category = query.get("category")?.trim() ?? "";
      const tag = query.get("tag")?.trim().toLowerCase() ?? "";
      const q = query.get("q")?.trim().toLowerCase() ?? "";
      const videos = catalogVideos.filter((v) => {
        if (role && v.role !== role) return false;
        if (category && (v.category ?? "") !== category) return false;
        if (tag && !(v.tags ?? []).some((t) => t.toLowerCase() === tag)) {
          return false;
        }
        if (
          q &&
          !v.name.toLowerCase().includes(q) &&
          !(v.note ?? "").toLowerCase().includes(q) &&
          !(v.tags ?? []).some((t) => t.toLowerCase().includes(q))
        ) {
          return false;
        }
        return true;
      });
      return answer(200, { videos });
    },
    "POST /api/catalog/videos": ({ body }) => {
      const form = body as FormData;
      const file = form.get("file") as File | null;
      const url = form.get("url");
      const rawName = String(form.get("name") ?? "").trim();
      const role = (String(form.get("role") ?? "reference").trim() ||
        "reference") as CatalogVideoRole;
      const category = String(form.get("category") ?? "").trim();
      const tagsRaw = String(form.get("tags") ?? "");
      const tags = tagsRaw
        .split(/[,、]/)
        .map((s) => s.trim())
        .filter(Boolean);
      const note = String(form.get("note") ?? "").trim();
      const id = (nextCatalogSeq++).toString(16).padStart(16, "0");
      const one: CatalogVideo = {
        id,
        file: `${id}.mp4`,
        thumb: `${id}.thumb.jpg`,
        name:
          rawName ||
          file?.name ||
          (typeof url === "string" && url.trim() ? url.trim() : `${id}.mp4`),
        role,
        ...(category ? { category } : {}),
        ...(tags.length > 0 ? { tags } : {}),
        ...(note ? { note } : {}),
        width: 320,
        height: 180,
        frame_count: 24,
        duration_ms: 1000,
        has_audio: false,
        created_unix: 1800000000,
      };
      catalogVideos.unshift(one);
      return answer(201, one);
    },
    "PATCH /api/catalog/videos/{}": ({ parts, body }) => {
      const id = decodeURIComponent(parts[4]);
      const target = catalogVideos.find((v) => v.id === id);
      if (!target) {
        return answer(404, {
          error: "not_found",
          message: "no such catalog video",
        });
      }
      const patch = (body ?? {}) as Partial<CatalogVideo>;
      if (patch.name !== undefined) target.name = patch.name;
      if (patch.role !== undefined) target.role = patch.role;
      if (patch.category !== undefined) target.category = patch.category;
      if (patch.tags !== undefined) target.tags = [...patch.tags];
      if (patch.note !== undefined) target.note = patch.note;
      if (patch.recommended_strength !== undefined) {
        target.recommended_strength = patch.recommended_strength;
      }
      if (patch.avoid_models !== undefined) {
        target.avoid_models = [...patch.avoid_models];
      }
      return answer(200, { ...target });
    },
    "DELETE /api/catalog/videos/{}": ({ parts }) => {
      const id = decodeURIComponent(parts[4]);
      const at = catalogVideos.findIndex((v) => v.id === id);
      if (at === -1) {
        return answer(404, {
          error: "not_found",
          message: "no such catalog video",
        });
      }
      catalogVideos.splice(at, 1);
      return answer(204);
    },
    "GET /api/refmods": () => {
      const list = refmodsList();
      return answer(status("refmods"), {
        available: refmodsAvailable,
        ...list,
      });
    },
    "POST /api/refmods": ({ body }) => {
      const form = body as FormData;
      const name = String(form.get("name") ?? "").trim();
      if (!name || !/^[A-Za-z0-9_-]{1,64}$/.test(name)) {
        return answer(400, {
          error: "invalid_refmod",
          message: "name must be 1..=64 ASCII letters, digits, _ or -",
          slot: null,
        });
      }
      const createOnly =
        String(form.get("create_only") ?? "").toLowerCase() === "true";
      if (createOnly && refmods.includes(name)) {
        return answer(409, {
          error: "refmod_exists",
          message: "a RefMod with that name already exists",
          slot: null,
        });
      }
      const formRefs = form.getAll("ref");
      if (formRefs.length === 0) {
        return answer(400, {
          error: "refmod_empty",
          message: "at least one reference picture is required",
          slot: null,
        });
      }
      refmodsAvailable = true;
      if (!refmods.includes(name)) {
        refmods.push(name);
      }
      const resRaw = Number(form.get("resolution") ?? 1024);
      const desc = String(form.get("description") ?? "").trim();
      const autoDescribe =
        String(form.get("auto_describe") ?? "true").toLowerCase() !== "false";
      const createdAssets = formRefs.map((entry, idx) => {
        if (typeof entry === "string" && entry.startsWith("asset:")) {
          const id = entry.slice("asset:".length);
          const known = assets.find((a) => a.id === id);
          return {
            id,
            name: known?.name ?? `ref_${idx + 1}.png`,
            url: `/api/assets/${id}`,
            thumb: `/api/assets/${id}/thumb`,
          };
        }
        const id = (idx + 1).toString(16).padStart(16, "0");
        const label = entry instanceof File ? entry.name : `ref_${idx + 1}.png`;
        return {
          id,
          name: label,
          url: `/api/assets/${id}`,
          thumb: `/api/assets/${id}/thumb`,
        };
      });
      refmodItems.set(name, {
        name,
        dir: "",
        kind: formRefs.length > 1 ? "bundle" : "image",
        tokens: formRefs.length * 1024,
        members: formRefs.length,
        resolution: Number.isFinite(resRaw) && resRaw > 0 ? resRaw : 1024,
        description:
          desc ||
          (autoDescribe
            ? "2D anime girl with white hair and twin-cat choker."
            : ""),
        assets: createdAssets,
        category: "",
        tags: [],
        can_manage: false,
        can_overwrite: false,
        can_decode: true,
        updated_unix: 1800000000,
      });
      const list = refmodsList();
      return answer(status("refmod-created"), {
        name,
        ...list,
      });
    },
    "PUT /api/refmods/{}": ({ parts, body }) => {
      const name = parts.slice(3).map(decodeURIComponent).join("/");
      const current = buildRefmodItem(name);
      if (!current.can_overwrite) {
        return answer(403, {
          error: "refmod_not_allowed",
          message: "RefMod is outside this instance's configured directories",
          slot: null,
        });
      }
      const form = body as FormData;
      const formRefs = form.getAll("ref");
      if (formRefs.length === 0) {
        return answer(400, {
          error: "refmod_empty",
          message: "at least one reference picture is required",
          slot: null,
        });
      }
      const resRaw = Number(form.get("resolution") ?? 1024);
      const desc = String(form.get("description") ?? "").trim();
      const bakedAssets = formRefs.map((entry, idx) => {
        if (typeof entry === "string" && entry.startsWith("asset:")) {
          const id = entry.slice("asset:".length);
          const known =
            current.assets.find((a) => a.id === id) ??
            assets.find((a) => a.id === id);
          return {
            id,
            name: known?.name ?? `ref_${idx + 1}.png`,
            url: `/api/assets/${id}`,
            thumb: `/api/assets/${id}/thumb`,
          };
        }
        const id = (0xa0 + idx + 1).toString(16).padStart(16, "0");
        const label = entry instanceof File ? entry.name : `ref_${idx + 1}.png`;
        return {
          id,
          name: label,
          url: `/api/assets/${id}`,
          thumb: `/api/assets/${id}/thumb`,
        };
      });
      refmodItems.set(name, {
        ...current,
        kind: formRefs.length > 1 ? "bundle" : "image",
        tokens: formRefs.length * (resRaw === 2048 ? 2048 : 1024),
        members: formRefs.length,
        resolution: Number.isFinite(resRaw) && resRaw > 0 ? resRaw : 1024,
        description: desc,
        assets: bakedAssets,
        updated_unix: 1800000100,
      });
      const list = refmodsList();
      return answer(200, {
        name,
        ...list,
      });
    },
    "POST /api/refmod-clone": ({ body }) => {
      const payload = (body ?? {}) as { name?: string; new_name?: string };
      const source = String(payload.name ?? "").trim();
      const stem = String(payload.new_name ?? "").trim();
      if (!stem || !/^[A-Za-z0-9_-]{1,64}$/.test(stem)) {
        return answer(400, {
          error: "invalid_refmod",
          message: "name must be 1..=64 ASCII letters, digits, _ or -",
        });
      }
      const existing = buildRefmodItem(source);
      if (!existing.can_manage) {
        return answer(400, {
          error: "refmod_not_managed",
          message: "this RefMod cannot be cloned on disk",
        });
      }
      const target = existing.dir ? `${existing.dir}/${stem}` : stem;
      if (refmods.includes(target)) {
        return answer(409, {
          error: "refmod_exists",
          message: "a RefMod with that name already exists",
        });
      }
      refmodsAvailable = true;
      refmods.push(target);
      refmodItems.set(target, {
        ...existing,
        name: target,
        assets: existing.assets.map((a) => ({ ...a })),
        can_manage: true,
        can_overwrite: true,
        updated_unix: 1800000300,
      });
      const list = refmodsList();
      return answer(201, {
        name: target,
        ...list,
      });
    },
    "POST /api/refmod-describe": ({ body }) => {
      const form = body as FormData;
      const refs = form.getAll("ref");
      if (refs.length === 0) {
        return answer(400, {
          error: "refmod_empty",
          message: "at least one image is required",
        });
      }
      return answer(200, {
        description: "2D anime girl with white hair and twin-cat choker.",
        ja: "白髪と双子猫のチョーカーを付けた2Dアニメ調の少女。",
      });
    },
    "POST /api/refmod-translate": ({ body }) => {
      const payload = (body ?? {}) as { text?: string; current?: string };
      const raw = String(payload.text ?? "").trim();
      const current = String(payload.current ?? "").trim();
      if (!raw) {
        return answer(400, {
          error: "invalid",
          message: "translation text is empty",
        });
      }
      return answer(200, {
        description: current ? `${current} Revised: ${raw}` : `English: ${raw}`,
        ja: current ? `修正反映: ${raw}` : `確認訳: ${raw}`,
      });
    },
    "POST /api/cue-translate": ({ body }) => {
      const payload = (body ?? {}) as { text?: string; context?: string };
      const raw = String(payload.text ?? "").trim();
      if (!raw) {
        return answer(400, {
          error: "invalid",
          message: "cue text is empty",
        });
      }
      return answer(200, {
        cue: `Directing cue: ${raw}.`,
      });
    },
    "POST /api/refmod-decode": ({ body }) => {
      const payload = (body ?? {}) as { name?: string };
      const name = String(payload.name ?? "").trim();
      const item = buildRefmodItem(name);
      const count = Math.max(1, item.members);
      item.assets = Array.from({ length: count }, (_, idx) => {
        const id = (0xd0 + idx + 1).toString(16).padStart(16, "0");
        return {
          id,
          name: `${name.split("/").pop() ?? name}_ref${idx + 1}.png`,
          url: `/api/assets/${id}`,
          thumb: `/api/assets/${id}/thumb`,
        };
      });
      item.updated_unix = 1800000200;
      refmodItems.set(name, item);
      const list = refmodsList();
      return answer(200, {
        name,
        ...list,
      });
    },
    "PATCH /api/refmods/{}": ({ parts, body }) => {
      const oldName = parts.slice(3).map(decodeURIComponent).join("/");
      const patch = (body ?? {}) as { new_name?: string; description?: string };
      let current = oldName;
      const item = buildRefmodItem(oldName);
      if (patch.new_name !== undefined) {
        const stem = patch.new_name.trim();
        if (!stem || !/^[A-Za-z0-9_-]{1,64}$/.test(stem)) {
          return answer(400, {
            error: "invalid_refmod",
            message: "RefMod name must be 1..=64 ASCII letters, digits, _ or -",
          });
        }
        const target = item.dir ? `${item.dir}/${stem}` : stem;
        if (target !== oldName) {
          if (!item.can_manage) {
            return answer(400, {
              error: "refmod_not_managed",
              message: "this RefMod cannot be renamed on disk",
            });
          }
          if (refmods.includes(target)) {
            return answer(409, {
              error: "refmod_exists",
              message: "a RefMod with that name already exists",
            });
          }
          const idx = refmods.indexOf(oldName);
          if (idx !== -1) {
            refmods[idx] = target;
          }
          refmodItems.delete(oldName);
          item.name = target;
          current = target;
        }
      }
      if (patch.description !== undefined) {
        item.description = patch.description.trim();
      }
      refmodItems.set(current, item);
      const list = refmodsList();
      return answer(status("refmod-updated"), {
        name: current,
        ...list,
      });
    },
    "DELETE /api/refmods/{}": ({ parts }) => {
      const name = parts.slice(3).map(decodeURIComponent).join("/");
      const idx = refmods.indexOf(name);
      if (idx !== -1) {
        refmods.splice(idx, 1);
      }
      refmodItems.delete(name);
      const list = refmodsList();
      return answer(status("refmod-deleted"), list);
    },
    "GET /api/hold": () => standing("hold"),
    "PUT /api/hold": ({ body }) => {
      const { by, reason, minutes } = body as {
        by: string;
        reason: string;
        minutes?: number | null;
      };
      put("hold-placed", by, reason, minutes === undefined ? 30 : minutes);
      return standing("hold-placed");
    },
    "DELETE /api/hold": ({ query }) => {
      const by = query.get("by");
      holds.splice(
        0,
        holds.length,
        ...holds.filter((one) => by !== null && one.by !== by),
      );
      return standing("hold-lifted");
    },
    "GET /api/voice/voices": () =>
      answer(
        status("voice-voices"),
        info.voice_studio
          ? sample("voice-voices").body
          : { available: false, voices: [] },
      ),
    "GET /api/voice/generations": () =>
      answer(
        status("voice-generations"),
        info.voice_studio
          ? sample("voice-generations").body
          : { available: false, generations: [] },
      ),
    "GET /api/image-desk/finals": ({ query }) => {
      if (!info.image_desk) {
        return deskNotOffered();
      }
      // a page as the desk reads it: at most 30, those before `before`
      const before = Number(query.get("before") ?? Infinity);
      const older = shelf.filter((one) => one.id < before);
      const page = older.slice(0, 30);
      return answer(status("image-desk-finals"), {
        finals: structuredClone(page),
        next: older.length > 30 ? page[page.length - 1].id : null,
      });
    },
    "GET /api/image-desk/labels": () => {
      if (!info.image_desk) {
        return deskNotOffered();
      }
      // each label counts the pictures of the album that bear it
      const counted = deskLabels.map((label) => ({
        ...label,
        count: album.filter((one) => one.labels.some((l) => l.id === label.id))
          .length,
      }));
      return answer(status("image-desk-labels"), {
        labels: counted,
        album: album.length,
      });
    },
    "GET /api/image-desk/album": ({ query }) => {
      if (!info.image_desk) {
        return deskNotOffered();
      }
      const wanted = (query.get("labels") ?? "")
        .split(",")
        .filter(Boolean)
        .map(Number);
      const offset = Number(query.get("offset") ?? 0);
      const limit = Number(query.get("limit") ?? 50);
      const chosen = album.filter((one) =>
        wanted.every((id) => one.labels.some((label) => label.id === id)),
      );
      return answer(status("image-desk-album"), {
        pictures: structuredClone(chosen.slice(offset, offset + limit)),
        total: chosen.length,
        offset,
        limit,
      });
    },
    "GET /api/image-desk/characters": () =>
      info.image_desk
        ? answer(status("image-desk-characters"), {
            characters: structuredClone(characters),
          })
        : deskNotOffered(),
    "POST /api/image-desk/import": ({ body }) => {
      if (!info.image_desk) {
        return deskNotOffered();
      }
      const { pictures, label } = body as {
        pictures: number[];
        label?: string;
      };
      // a copy of a picture is one asset however often it is taken, as its content names it
      const copies = pictures.map((n) => {
        const id = (0xd0000 + n).toString(16).padStart(16, "0");
        let one = assets.find((asset) => asset.id === id);
        if (!one) {
          one = {
            ...sample<{ assets: Asset[] }>("image-desk-imported").body
              .assets[0],
            id,
            file: `${id}.png`,
            name: `image-desk-${n}.png`,
            labels: [],
          };
          assets.unshift(one);
        }
        if (label && !one.labels.includes(label)) {
          one.labels.push(label);
        }
        return structuredClone(one);
      });
      return answer(status("image-desk-imported"), { assets: copies });
    },
    "POST /api/image-desk/inbox": ({ body }) => {
      if (!info.image_desk) {
        return deskNotOffered();
      }
      // image-desk keeps what it is told, as the sample tells a frame
      const form = body as FormData;
      const handed = form.get("picture");
      inbox.push({
        ...sample<Deposited>("image-desk-deposited").body,
        id: inbox.length + 1,
        note: String(form.get("note")),
        name: handed instanceof File ? handed.name : null,
      });
      return answer(
        status("image-desk-deposited"),
        structuredClone(inbox[inbox.length - 1]),
      );
    },
    "POST /api/voice/speech": ({ body }) => {
      if (!info.voice_studio) {
        return answer(503, {
          error: "voice_studio_not_offered",
          message: "voice studio is not configured",
          slot: null,
        });
      }
      const req = (body ?? {}) as {
        voice_id?: number;
        text?: string;
        speed?: number;
      };
      return answer(status("voice-speech"), {
        ...(sample("voice-speech").body as Record<string, unknown>),
        voice_id: req.voice_id ?? 1,
        text: req.text ?? "",
      });
    },
  };

  /** Waits while a test holds the answers to `key`; given up as fetch is, when `signal` aborts. */
  async function waited(key: string, signal: AbortSignal | null | undefined) {
    const aborted = () =>
      new DOMException("The operation was aborted.", "AbortError");
    for (const [hold, waiting] of held) {
      if (hold === "*" || matches(hold, key)) {
        await new Promise<void>((go, stop) => {
          waiting.push(go);
          signal?.addEventListener("abort", () => stop(aborted()));
        });
      }
    }
    if (signal?.aborted) {
      throw aborted();
    }
  }

  async function fetcher(
    input: RequestInfo | URL,
    init: RequestInit = {},
  ): Promise<Response> {
    const path =
      input instanceof URL
        ? `${input.pathname}${input.search}`
        : typeof input === "string"
          ? input
          : input.url;
    const method = (init.method ?? "GET").toUpperCase();
    let body: unknown = init.body ?? undefined;
    if (typeof body === "string") {
      try {
        body = JSON.parse(body);
      } catch {
        // as it is
      }
    }
    asked.push({ method, path, body });
    const key = `${method} ${path}`;
    await waited(key, init.signal);
    for (const [fails, instead] of failing) {
      if (fails === "*" || matches(fails, key)) {
        if (instead === null) {
          throw new TypeError("Failed to fetch");
        }
        return instead.type === "image/png"
          ? png(instead.status)
          : answer(instead.status, instead.body ?? undefined);
      }
    }
    const [route] = ROUTES.filter((one) => matches(one, key));
    if (!route) {
      strays.push(key);
      return answer(404);
    }
    const [bare, query = ""] = path.split("?");
    const lead = [...leading].find(([key]) =>
      matches(key, `${method} ${bare}`),
    );
    const one = lead && job(bare.split("/")[3]);
    const place = one ? jobs.indexOf(one) : -1;
    const response = handlers[route]({
      parts: bare.split("/"),
      query: new URLSearchParams(query),
      body,
    });
    if (!lead || !one) {
      return response;
    }
    // a job the desk keeps while it goes (`deleted.making`: stopped first) stays where it was
    if (!jobs.includes(one)) {
      jobs.splice(place, 0, one);
    }
    const [state, ...then] = lead[1];
    if (then.length > 0) {
      leading.set(lead[0], then);
    } else {
      leading.delete(lead[0]);
    }
    const own = samples[state];
    become(one, kept(state));
    // a sample of what this route answered is answered as it is, with the job in its state
    if (matches(route, own.asked)) {
      return answer(own.status, one);
    }
    return response.headers.get("content-type") === "application/json"
      ? answer(response.status, one)
      : response;
  }

  const desk = {
    fetch: fetcher as typeof fetch,
    /** What the desk offers. */
    info,
    labels,
    /** The jobs of every label, in their order. */
    jobs,
    /** The assets of the local library. */
    assets,
    /** Overrides what the local asset library lists for label `id`. */
    stocks(id: string, held: Asset[]) {
      stocked.set(id, held);
    },
    /** Those who hold the queue. */
    holds,
    /** image-desk's drawn finished pictures, newest first, as a test puts them. */
    shelf,
    /** image-desk's characters, as a test puts them. */
    characters,
    /** image-desk's labels, and the pictures of its album, the last put in first, as a test puts them. */
    deskLabels,
    album,
    /** The pictures image-desk's inbox was handed, in the order they came. */
    inbox,
    /** Whether ComfyUI advertises MiniMaxH3RefModsLoader in this test. */
    get refmodsAvailable() {
      return refmodsAvailable;
    },
    set refmodsAvailable(value: boolean) {
      refmodsAvailable = value;
    },
    /** Pre-encoded RefMod bundle names known to the fake ComfyUI. */
    refmods,
    /** Optional enriched metadata overrides keyed by RefMod name. */
    refmodItems,
    /** Every request, in the order it came. */
    asked,
    /** What was asked that the stand-in does not know: a page test ends with none. */
    strays,
    /** The version every answer names (`x-desk-version`): another than the page's is an update. */
    version: PAGE_VERSION,
    /** A job the desk holds, in `state` (a sample `jobs.<state>`: done, queued, failed-again…), ordered with `words` under the default label; `fields` puts in what else it was ordered with. */
    has(words: string, state = "done", fields: Partial<Job> = {}): Job {
      const one = made(kept(`jobs.${state}`), words);
      Object.assign(one, fields);
      jobs.push(one);
      return one;
    },
    /** Moves job `id` on to `state`, as its making would: it keeps what its order gave it. */
    becomes(id: string, state: string) {
      const one = job(id);
      if (!one) {
        throw new Error(`there is no job ${id}`);
      }
      become(one, kept(`jobs.${state}`));
    },
    label,
    /** The templates of each label, by its id: as a test puts them, and as the page changed them. */
    templates,
    /** Has label `id` keep templates, each of a name and what else a test gives it, after those it keeps. */
    keeps(id: string, ...kept: (Partial<Template> & { name: string })[]) {
      const list = templates.get(id) ?? [];
      for (const one of kept) {
        templatesMade += 1;
        list.push({
          id: `template-${templatesMade}`,
          prompt: `Make <image1> look like ${one.name}.`,
          model: info.image_models[0]?.name ?? null,
          offered: true,
          refs: [],
          ...one,
        });
      }
      templates.set(id, list);
    },
    /** Holds the queue for `by`, as an agent does with the desk's API: for `minutes`, or with `null` until it is lifted. */
    holdBy(by: string, reason: string, minutes: number | null = 30): Hold {
      return put("hold.agent", by, reason, minutes);
    },
    /** Has the label `id` an export in `phase` (a sample `export.<phase>`). */
    exported(id: string, phase: string) {
      exports[id] = stamped(
        sample<{ export: Export }>(`export.${phase}`).body,
      ).export;
    },
    /** Holds the answers to `key` ("METHOD /path", a route, or "*" for all) until `release`. */
    hold(key: string) {
      held.set(key, []);
    },
    release(key: string) {
      const waiting = held.get(key) ?? [];
      held.delete(key);
      waiting.forEach((go) => go());
    },
    /** Fails the requests of `key` until `mends`: as a desk that cannot be reached, or with `instead`, a sample of an answer. */
    fails(key: string, instead: Sample | null = null) {
      failing.set(key, instead);
    },
    /** Answers the requests of `key` with `instead`, a sample of what the desk answered where the stand-in does not follow it (an LLM that drops words…), until `mends`. */
    answers(key: string, instead: Sample) {
      failing.set(key, instead);
    },
    mends(key: string) {
      failing.delete(key);
    },
    /**
     * The next request of `key` (a route, or "METHOD /path") moves the job it names to `state`
     * once it is answered: a sample of the job as the real desk had it then (`chosen.third`,
     * `jobs.takes-unadopted`…), for what follows from a rule of the desk (the take a job uses
     * once its adopted take is gone). Where it answers a job, it answers that one; where
     * `state` is an answer of the same route, with its status. States given after it lead the
     * requests that follow, one each.
     */
    leads(key: string, state: string, ...then: string[]) {
      leading.set(key, [state, ...then]);
    },
  };
  return desk;
}

export type Desk = ReturnType<typeof fakeDesk>;
