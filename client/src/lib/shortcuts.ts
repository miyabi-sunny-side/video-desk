// Central keyboard shortcut registry and Vim-ready sequence dispatcher.
// Both runtime key matching and the `?` keybindings modal read from SHORTCUTS
// so keycaps, descriptions, scopes, and handlers stay in a single source of truth.

/** All dispatchable shortcut action IDs. Add future Vim motions/commands here. */
export type ShortcutAction =
  "delete-selected" | "toggle-help" | "close-overlay";

/** Logical screen context required for a shortcut to fire. */
export type ShortcutScope = "global" | "detail";

/** Section categories in the `?` keybindings modal, ordered for scanning. */
export type ShortcutGroupId = "navigation" | "triage" | "stage" | "help";

/** One keystroke in a single-key binding or multi-key Vim sequence (e.g. `d d`, `g g`). */
export interface KeyStroke {
  /** Matched against `KeyboardEvent.key`. */
  key: string;
  ctrl?: boolean;
  meta?: boolean;
  alt?: boolean;
  /**
   * Explicit Shift requirement. Omit for printable characters like `?` or `G`
   * where the keyboard layout already encodes Shift in `event.key`.
   */
  shift?: boolean;
}

/** Single-source definition of a keyboard binding and its help-modal metadata. */
export interface ShortcutSpec {
  action: ShortcutAction;
  /** One or more key sequences that trigger this action. */
  sequences: readonly (readonly KeyStroke[])[];
  /** Keycap labels rendered in the `?` modal (e.g. `["Del"]`, `["?"]`, `["g", "g"]`). */
  keys: readonly string[];
  /** Concise Japanese label rendered in the `?` modal. */
  description: string;
  group: ShortcutGroupId;
  scope: ShortcutScope;
  /** Ignore auto-repeat (`event.repeat`) to guard destructive or toggle actions. */
  noRepeat?: boolean;
  /** Allow firing while the `?` help modal itself is the sole open dialog. */
  allowInHelp?: boolean;
  /**
   * Documented in the `?` modal while handled natively by overlays/components
   * (e.g. `Esc` stack owned by Modal / Menu / Home).
   */
  passive?: boolean;
}

/** Minimal keyboard event shape for pure, DOM-light unit testing. */
export interface KeyLike {
  key: string;
  altKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
  repeat: boolean;
  isComposing: boolean;
  defaultPrevented: boolean;
  target: EventTarget | null;
  keyCode?: number;
}

/** Runtime state evaluated on each keydown before dispatching. */
export interface ShortcutContext {
  scopes: ReadonlySet<ShortcutScope>;
  /** True when any modal (other than the help modal itself), menu, or drag is active. */
  overlayOpen: boolean;
  /** True when the `?` keybindings modal is open. */
  helpOpen: boolean;
}

export type DispatchResult =
  | { kind: "matched"; spec: ShortcutSpec }
  | { kind: "pending"; buffer: readonly string[] }
  | { kind: "cancelled" }
  | { kind: "ignored" };

export interface ShortcutGroup {
  id: ShortcutGroupId;
  title: string;
  items: readonly ShortcutSpec[];
}

const GROUP_ORDER: readonly { id: ShortcutGroupId; title: string }[] = [
  { id: "navigation", title: "移動" },
  { id: "triage", title: "選別" },
  { id: "stage", title: "画面" },
  { id: "help", title: "全般" },
];

/** Canonical keyboard shortcut table shared by the runtime dispatcher and `?` modal. */
export const SHORTCUTS: readonly ShortcutSpec[] = [
  {
    action: "delete-selected",
    sequences: [[{ key: "Delete" }]],
    keys: ["Del"],
    description: "選択中の動画・静止画を削除",
    group: "triage",
    scope: "detail",
    noRepeat: true,
  },
  {
    action: "toggle-help",
    sequences: [[{ key: "?" }]],
    keys: ["?"],
    description: "キーバインド一覧を開く / 閉じる",
    group: "help",
    scope: "global",
    noRepeat: true,
    allowInHelp: true,
  },
  {
    action: "close-overlay",
    sequences: [[{ key: "Escape" }]],
    keys: ["Esc"],
    description: "窓・メニュー・通し再生を閉じる",
    group: "help",
    scope: "global",
    passive: true,
  },
];

/** Input types that do NOT accept free text (take pills are `<input type="radio">`). */
const NON_TEXT_INPUT_TYPES = new Set([
  "button",
  "checkbox",
  "color",
  "file",
  "hidden",
  "image",
  "radio",
  "range",
  "reset",
  "submit",
]);

/** Modifier/IME sentinel keys that should neither match nor break a pending chord. */
const MODIFIER_KEYS = new Set([
  "Shift",
  "Control",
  "Alt",
  "Meta",
  "CapsLock",
  "AltGraph",
  "Dead",
  "Process",
]);

/**
 * Whether `target` is a text-editing control where global shortcuts must stay out of the way.
 * Radio buttons (e.g. take pills) and checkboxes return `false` so shortcuts still work
 * right after clicking them.
 */
export function isEditableTarget(target: EventTarget | null): boolean {
  if (typeof Element === "undefined" || !(target instanceof Element)) {
    return false;
  }
  const tag = target.tagName;
  if (tag === "TEXTAREA" || tag === "SELECT") {
    return true;
  }
  if (tag === "INPUT") {
    const type = (target.getAttribute("type") ?? "text").toLowerCase();
    return !NON_TEXT_INPUT_TYPES.has(type);
  }
  if (
    (target as HTMLElement).isContentEditable ||
    target.closest(
      '[contenteditable=""], [contenteditable="true"], [contenteditable="plaintext-only"]',
    ) !== null
  ) {
    return true;
  }
  return (
    target.closest(
      '[role="textbox"], [role="searchbox"], [role="combobox"]',
    ) !== null
  );
}

/** Groups `specs` in canonical section order, omitting empty sections. */
export function shortcutGroups(
  specs: readonly ShortcutSpec[] = SHORTCUTS,
): ShortcutGroup[] {
  return GROUP_ORDER.flatMap(({ id, title }) => {
    const items = specs.filter((spec) => spec.group === id);
    return items.length > 0 ? [{ id, title, items }] : [];
  });
}

function strokeMatches(stroke: KeyStroke, event: KeyLike): boolean {
  if (event.key !== stroke.key) {
    return false;
  }
  if (Boolean(stroke.ctrl) !== event.ctrlKey) {
    return false;
  }
  if (Boolean(stroke.meta) !== event.metaKey) {
    return false;
  }
  if (Boolean(stroke.alt) !== event.altKey) {
    return false;
  }
  if (stroke.shift !== undefined) {
    return stroke.shift === event.shiftKey;
  }
  // Named keys (e.g. Delete, ArrowDown) reject Shift unless explicitly requested;
  // printable single characters (e.g. ?, G, j) already encode Shift in event.key.
  return stroke.key.length === 1 || !event.shiftKey;
}

interface BufferedStroke {
  key: string;
  altKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
}

export interface DispatcherOptions {
  /** Milliseconds before an incomplete multi-key sequence resets. */
  sequenceTimeoutMs?: number;
  /** Clock provider for deterministic tests. */
  now?: () => number;
}

export interface ShortcutDispatcher {
  handle(event: KeyLike, ctx: ShortcutContext): DispatchResult;
  reset(): void;
}

/**
 * Creates a stateful key-sequence dispatcher over `specs`.
 * Supports single keys and Vim-style multi-key chords while respecting editable inputs,
 * IME composition, modifier guards, auto-repeat protection, and modal/menu overlays.
 */
export function createShortcutDispatcher(
  specs: readonly ShortcutSpec[] = SHORTCUTS,
  options: DispatcherOptions = {},
): ShortcutDispatcher {
  const timeoutMs = options.sequenceTimeoutMs ?? 800;
  const now = options.now ?? (() => Date.now());
  let buffer: BufferedStroke[] = [];
  let lastAt = 0;

  function reset(): void {
    buffer = [];
    lastAt = 0;
  }

  function evaluate(
    attempt: readonly BufferedStroke[],
    event: KeyLike,
    eligible: readonly ShortcutSpec[],
  ): DispatchResult | null {
    let hasPrefix = false;
    for (const spec of eligible) {
      for (const sequence of spec.sequences) {
        if (attempt.length > sequence.length) {
          continue;
        }
        const ok = attempt.every((item, idx) =>
          strokeMatches(sequence[idx], {
            ...event,
            ...item,
          }),
        );
        if (!ok) {
          continue;
        }
        if (attempt.length === sequence.length) {
          reset();
          if (spec.noRepeat && event.repeat) {
            return { kind: "ignored" };
          }
          return { kind: "matched", spec };
        }
        hasPrefix = true;
      }
    }
    if (hasPrefix) {
      buffer = [...attempt];
      lastAt = now();
      return { kind: "pending", buffer: buffer.map((item) => item.key) };
    }
    return null;
  }

  function handle(event: KeyLike, ctx: ShortcutContext): DispatchResult {
    if (event.defaultPrevented || event.isComposing || event.keyCode === 229) {
      return { kind: "ignored" };
    }
    if (MODIFIER_KEYS.has(event.key)) {
      return { kind: "ignored" };
    }
    if (ctx.overlayOpen || isEditableTarget(event.target)) {
      reset();
      return { kind: "ignored" };
    }

    const currentTime = now();
    if (buffer.length > 0 && currentTime - lastAt > timeoutMs) {
      reset();
    }

    if (
      buffer.length > 0 &&
      event.key === "Escape" &&
      !event.altKey &&
      !event.ctrlKey &&
      !event.metaKey &&
      !event.shiftKey
    ) {
      reset();
      return { kind: "cancelled" };
    }

    const eligible = specs.filter(
      (spec) =>
        !spec.passive &&
        ctx.scopes.has(spec.scope) &&
        (!ctx.helpOpen || spec.allowInHelp === true),
    );

    const stroke: BufferedStroke = {
      key: event.key,
      altKey: event.altKey,
      ctrlKey: event.ctrlKey,
      metaKey: event.metaKey,
      shiftKey: event.shiftKey,
    };

    const withBuffer = evaluate([...buffer, stroke], event, eligible);
    if (withBuffer !== null) {
      return withBuffer;
    }

    if (buffer.length > 0) {
      reset();
      const fresh = evaluate([stroke], event, eligible);
      if (fresh !== null) {
        return fresh;
      }
    }

    reset();
    return { kind: "ignored" };
  }

  return { handle, reset };
}
