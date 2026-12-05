import {
  fetchHold,
  fetchLabels,
  fetchRefmods,
  holdQueue,
  resumeQueue,
  type Holding,
  type Info,
  type Label,
  type RefmodItem,
} from "./api";
import { currentLabel, DEFAULT_LABEL } from "./labels";
import { navigate, router, syncRoute } from "./router.svelte";
import { routePath, type AppRoute } from "./routes";
import { loadShelfCollapsed, saveShelfCollapsed } from "./shell";
import {
  loadUpscaleSelection,
  resolveUpscaleSelection,
  saveUpscaleSelection,
  type UpscaleSelection,
} from "./upscaleSettings";
import type { ListView, StageMode } from "./workbench";

export interface NavCounts {
  storyboard: number;
  inbox: number;
  all: number;
  archive: number;
}

export interface NavSnapshot {
  view: ListView;
  counts: NavCounts;
  stageMode: StageMode;
  canPreview: boolean;
  makingCount: number;
}

interface ShelfState {
  labels: Label[] | null;
  /** What the server offers, once it said so. */
  info: Info | null;
  /** Where the queue stands, once it was read: whether anyone holds it. */
  hold: Holding | null;
  /** An open card of a video shows the last frames of its takes side by side in the place of its player, where two or more were made. The page keeps it until it is read anew. */
  lastFrames: boolean;
  /** Whether the left shelf column is collapsed (persisted in localStorage). */
  shelfCollapsed: boolean;
  /** Navigation state reported by Home for the persistent icon rail and top context bar. */
  nav: NavSnapshot;
  /** User-selected upscaling preset names for rough (1MP) and cut (2x) refinement. */
  upscale: UpscaleSelection;
  /** Whether ComfyUI has `ComfyUI-MiniMaxH3Mod` (`MiniMaxH3RefModsLoader`) installed. */
  refmodsAvailable: boolean;
  /** Available RefMod bundle names in ComfyUI's `models/refmods/`. */
  refmods: string[];
  /** Enriched metadata for each visible RefMod bundle. */
  refmodItems: RefmodItem[];
}

/** What the page knows before it has read anything. */
function unread(): ShelfState {
  return {
    labels: null,
    info: null,
    hold: null,
    lastFrames: false,
    shelfCollapsed: loadShelfCollapsed(),
    nav: {
      view: "storyboard",
      counts: { storyboard: 0, inbox: 0, all: 0, archive: 0 },
      stageMode: "create",
      canPreview: false,
      makingCount: 0,
    },
    upscale: loadUpscaleSelection(),
    refmodsAvailable: false,
    refmods: [],
    refmodItems: [],
  };
}

const state = $state<ShelfState>(unread());

/** Last visited non-preview route for each label during this session so switching tabs returns to where the user left off. */
const rememberedRoutes = new Map<string, AppRoute>();

/** The labels and the active URL-backed tab state, shared by the header and the page. */
export const shelf = {
  get labels(): Label[] | null {
    return state.labels;
  },
  set labels(value: Label[] | null) {
    state.labels = value;
  },
  get current(): string {
    return router.route.label;
  },
  get info(): Info | null {
    return state.info;
  },
  set info(value: Info | null) {
    state.info = value;
  },
  get preview(): string | null {
    return router.route.kind === "preview" ? router.route.label : null;
  },
  get hold(): Holding | null {
    return state.hold;
  },
  set hold(value: Holding | null) {
    state.hold = value;
  },
  get lastFrames(): boolean {
    return state.lastFrames;
  },
  set lastFrames(value: boolean) {
    state.lastFrames = value;
  },
  get shelfCollapsed(): boolean {
    return state.shelfCollapsed;
  },
  set shelfCollapsed(value: boolean) {
    state.shelfCollapsed = value;
    saveShelfCollapsed(value);
  },
  get nav(): NavSnapshot {
    return state.nav;
  },
  set nav(value: NavSnapshot) {
    state.nav = value;
  },
  /** Active upscaling preset name for rough videos (`1MP 化`), resolved against `info`. */
  get roughUpscale(): string | null {
    return resolveUpscaleSelection(state.upscale, state.info).rough;
  },
  /** Active upscaling preset name for main cuts (`2 倍化`), resolved against `info`. */
  get cutUpscale(): string | null {
    return resolveUpscaleSelection(state.upscale, state.info).cut;
  },
  get refmodsAvailable(): boolean {
    return state.refmodsAvailable;
  },
  get refmods(): string[] {
    return state.refmods;
  },
  set refmods(value: string[]) {
    state.refmods = value;
  },
  get refmodItems(): RefmodItem[] {
    return state.refmodItems;
  },
  set refmodItems(value: RefmodItem[]) {
    state.refmodItems = value;
  },
};

/** Applies a `/api/refmods` response (list, create, update, or delete) to shared state. */
export function applyRefmods(res: {
  available?: boolean;
  refmods: string[];
  items?: RefmodItem[];
}): void {
  if (res.available !== undefined) {
    state.refmodsAvailable = res.available;
  }
  state.refmods = res.refmods;
  if (res.items) {
    state.refmodItems = res.items;
  } else {
    const keep = new Set(res.refmods);
    state.refmodItems = state.refmodItems.filter((item) => keep.has(item.name));
  }
}

/** Finds enriched metadata for a named RefMod bundle when available. */
export function findRefmodItem(name: string): RefmodItem | undefined {
  return state.refmodItems.find((item) => item.name === name);
}

/** Fetches available RefMod bundles from ComfyUI; silently keeps defaults when unsupported. */
export async function refreshRefmods(): Promise<void> {
  try {
    const res = await fetchRefmods();
    applyRefmods(res);
  } catch {
    // Graceful no-op when RefMod nodes are absent or ComfyUI is temporarily unreachable.
  }
}

/** Updates the user's selected upscaling preset(s) and persists them to localStorage. */
export function setUpscaleSelection(patch: Partial<UpscaleSelection>): void {
  const current = resolveUpscaleSelection(state.upscale, state.info);
  const next: UpscaleSelection = {
    rough: patch.rough !== undefined ? patch.rough : current.rough,
    cut: patch.cut !== undefined ? patch.cut : current.cut,
  };
  state.upscale = next;
  saveUpscaleSelection(next);
}

/** Records the latest non-preview route for `label` so returning to its tab reopens that page. */
export function rememberRoute(label: string, route: AppRoute): void {
  if (route.kind !== "preview") {
    rememberedRoutes.set(label, route);
  }
}

/** Clears remembered route state for a deleted label. */
export function forgetLabelRoute(label: string): void {
  rememberedRoutes.delete(label);
}

/** Forgets what was read, as a page that is read anew does: for a test, which reads the page anew in one document. */
export function forget(): void {
  Object.assign(state, unread());
  rememberedRoutes.clear();
  syncRoute();
}

/** Opens a label tab via the History API router, restoring its remembered page if visited earlier. */
export function select(id: string): void {
  if (id === router.route.label) {
    if (router.route.kind === "preview") {
      exitPreview();
    }
    return;
  }
  const target: AppRoute = rememberedRoutes.get(id) ?? {
    kind: "label",
    label: id,
    view: null,
  };
  navigate(routePath(target));
}

/** Reads the labels again. A tab whose label is gone gives way to the default label. */
export async function refreshLabels(): Promise<void> {
  const labels = await fetchLabels();
  state.labels = labels;
  const known = new Set(labels.map((label) => label.id));
  for (const id of rememberedRoutes.keys()) {
    if (!known.has(id)) {
      rememberedRoutes.delete(id);
    }
  }
  const current = currentLabel(labels, shelf.current);
  if (current !== shelf.current) {
    navigate(routePath({ kind: "label", label: DEFAULT_LABEL, view: null }), {
      replace: true,
    });
  }
}

/** Has a label's videos played one after the other, as an export would join them. Its tab opens. */
export function askPreview(id: string): void {
  const view = id === router.route.label ? router.route.view : null;
  navigate(routePath({ kind: "preview", label: id, view }));
}

/** Leaves preview mode back to the label's remembered page (or its creation workbench). */
export function exitPreview(opts?: { replace?: boolean }): void {
  if (router.route.kind !== "preview") {
    return;
  }
  const label = router.route.label;
  const target: AppRoute = rememberedRoutes.get(label) ?? {
    kind: "label",
    label,
    view: router.route.view,
  };
  navigate(routePath(target), opts);
}

/** Counts the changes the page made to the holds, begun and answered: a reading begun before one was answered shows what came before it, and is not shown. */
let holdChanges = 0;

/** Reads where the queue stands. */
export async function refreshHold(): Promise<void> {
  const at = holdChanges;
  const holding = await fetchHold();
  if (at === holdChanges) {
    state.hold = holding;
  }
}

/** Holds the queue, or while it is held, lifts every hold. */
export async function toggleHold(): Promise<void> {
  holdChanges += 1;
  try {
    state.hold = state.hold?.held ? await resumeQueue() : await holdQueue();
  } finally {
    holdChanges += 1;
  }
}
