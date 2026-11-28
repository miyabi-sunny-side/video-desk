import { describe, expect, it } from "vitest";

import {
  createShortcutDispatcher,
  isEditableTarget,
  SHORTCUTS,
  shortcutGroups,
  type KeyLike,
  type ShortcutContext,
  type ShortcutSpec,
} from "./shortcuts";

function key(k: string, extra: Partial<KeyLike> = {}): KeyLike {
  return {
    key: k,
    altKey: false,
    ctrlKey: false,
    metaKey: false,
    shiftKey: k === "?",
    repeat: false,
    isComposing: false,
    defaultPrevented: false,
    target: null,
    ...extra,
  };
}

function ctx(extra: Partial<ShortcutContext> = {}): ShortcutContext {
  return {
    scopes: new Set(["global", "detail"]),
    overlayOpen: false,
    helpOpen: false,
    ...extra,
  };
}

describe("isEditableTarget", () => {
  it("treats text inputs, textareas, selects, contenteditable, and textbox roles as editable", () => {
    const textarea = document.createElement("textarea");
    const select = document.createElement("select");
    const textInput = document.createElement("input");
    textInput.type = "text";
    const searchInput = document.createElement("input");
    searchInput.type = "search";
    const numberInput = document.createElement("input");
    numberInput.type = "number";
    const defaultInput = document.createElement("input");
    const editable = document.createElement("div");
    editable.setAttribute("contenteditable", "true");
    const childInsideEditable = document.createElement("span");
    editable.appendChild(childInsideEditable);
    const roleTextbox = document.createElement("div");
    roleTextbox.setAttribute("role", "textbox");

    for (const el of [
      textarea,
      select,
      textInput,
      searchInput,
      numberInput,
      defaultInput,
      editable,
      childInsideEditable,
      roleTextbox,
    ]) {
      expect(isEditableTarget(el), el.tagName).toBe(true);
    }
  });

  it("allows non-text controls including take radio pills, checkboxes, buttons, videos, and body", () => {
    const radio = document.createElement("input");
    radio.type = "radio";
    const checkbox = document.createElement("input");
    checkbox.type = "checkbox";
    const button = document.createElement("button");
    const video = document.createElement("video");
    const link = document.createElement("a");

    for (const el of [
      null,
      document.body,
      radio,
      checkbox,
      button,
      video,
      link,
    ]) {
      expect(isEditableTarget(el)).toBe(false);
    }
  });
});

describe("SHORTCUTS registry and grouping", () => {
  it("groups shortcuts from the single registry in display order without empty groups", () => {
    const groups = shortcutGroups(SHORTCUTS);
    expect(groups.length).toBeGreaterThanOrEqual(2);
    const allActions = groups.flatMap((g) =>
      g.items.map((item) => item.action),
    );
    expect(allActions).toContain("delete-selected");
    expect(allActions).toContain("toggle-help");
    for (const group of groups) {
      expect(group.items.length).toBeGreaterThan(0);
      expect(group.title.length).toBeGreaterThan(0);
    }
  });

  it("assigns Del to delete-selected in detail scope and ? to toggle-help globally", () => {
    const del = SHORTCUTS.find((s) => s.action === "delete-selected");
    const help = SHORTCUTS.find((s) => s.action === "toggle-help");
    expect(del).toMatchObject({
      keys: ["Del"],
      scope: "detail",
      noRepeat: true,
    });
    expect(help).toMatchObject({
      keys: ["?"],
      scope: "global",
      allowInHelp: true,
      noRepeat: true,
    });
  });
});

describe("createShortcutDispatcher", () => {
  it("matches Delete only when detail scope is active and no overlay/repeat/modifiers", () => {
    const dispatcher = createShortcutDispatcher(SHORTCUTS);

    expect(dispatcher.handle(key("Delete"), ctx())).toEqual({
      kind: "matched",
      spec: expect.objectContaining({ action: "delete-selected" }),
    });

    // Not active outside detail scope (e.g. creation workbench or preview)
    expect(
      dispatcher.handle(key("Delete"), ctx({ scopes: new Set(["global"]) })),
    ).toEqual({ kind: "ignored" });

    // Never fire destructive delete on key repeat
    expect(dispatcher.handle(key("Delete", { repeat: true }), ctx())).toEqual({
      kind: "ignored",
    });

    // Never fire with modifier keys
    for (const mod of [
      { ctrlKey: true },
      { metaKey: true },
      { altKey: true },
      { shiftKey: true },
    ]) {
      expect(dispatcher.handle(key("Delete", mod), ctx())).toEqual({
        kind: "ignored",
      });
    }

    // Never fire when another modal/menu or help modal is open
    expect(
      dispatcher.handle(key("Delete"), ctx({ overlayOpen: true })),
    ).toEqual({ kind: "ignored" });
    expect(dispatcher.handle(key("Delete"), ctx({ helpOpen: true }))).toEqual({
      kind: "ignored",
    });
  });

  it("matches ? globally, toggles while help is open, and stays silent over other overlays or editable fields", () => {
    const dispatcher = createShortcutDispatcher(SHORTCUTS);

    expect(
      dispatcher.handle(key("?"), ctx({ scopes: new Set(["global"]) })),
    ).toEqual({
      kind: "matched",
      spec: expect.objectContaining({ action: "toggle-help" }),
    });

    // Works when help itself is open (so ? toggles it closed)
    expect(dispatcher.handle(key("?"), ctx({ helpOpen: true }))).toEqual({
      kind: "matched",
      spec: expect.objectContaining({ action: "toggle-help" }),
    });

    // Ignored when another overlay (modal/menu) is stacked on top
    expect(
      dispatcher.handle(key("?"), ctx({ overlayOpen: true, helpOpen: false })),
    ).toEqual({ kind: "ignored" });
    expect(
      dispatcher.handle(key("?"), ctx({ overlayOpen: true, helpOpen: true })),
    ).toEqual({ kind: "ignored" });

    // Ignored while typing in a textarea or text input, allowed on a take radio pill
    const textarea = document.createElement("textarea");
    expect(dispatcher.handle(key("?", { target: textarea }), ctx())).toEqual({
      kind: "ignored",
    });

    const radio = document.createElement("input");
    radio.type = "radio";
    expect(dispatcher.handle(key("?", { target: radio }), ctx())).toEqual({
      kind: "matched",
      spec: expect.objectContaining({ action: "toggle-help" }),
    });
    expect(dispatcher.handle(key("Delete", { target: radio }), ctx())).toEqual({
      kind: "matched",
      spec: expect.objectContaining({ action: "delete-selected" }),
    });
  });

  it("ignores IME composition, defaultPrevented events, and passive documentation entries", () => {
    const dispatcher = createShortcutDispatcher(SHORTCUTS);

    expect(
      dispatcher.handle(key("Delete", { isComposing: true }), ctx()),
    ).toEqual({ kind: "ignored" });
    expect(
      dispatcher.handle(key("?", { defaultPrevented: true }), ctx()),
    ).toEqual({ kind: "ignored" });
    // Esc is passive (handled by Modal / Menu / Home directly)
    expect(dispatcher.handle(key("Escape"), ctx())).toEqual({
      kind: "ignored",
    });
  });

  it("supports Vim-style multi-key sequences, timeout expiry, modifier-only keys, and Escape cancellation", () => {
    let now = 1000;
    const vimSpecs: ShortcutSpec[] = [
      {
        action: "delete-selected",
        sequences: [[{ key: "d" }, { key: "d" }]],
        keys: ["d", "d"],
        description: "選択中の項目を削除",
        group: "triage",
        scope: "detail",
        noRepeat: true,
      },
      {
        action: "toggle-help",
        sequences: [[{ key: "g" }, { key: "G" }]],
        keys: ["g", "G"],
        description: "テスト用コード",
        group: "help",
        scope: "global",
      },
    ];
    const dispatcher = createShortcutDispatcher(vimSpecs, {
      sequenceTimeoutMs: 700,
      now: () => now,
    });

    // First 'd' buffers as pending
    expect(dispatcher.handle(key("d"), ctx())).toEqual({
      kind: "pending",
      buffer: ["d"],
    });
    // Second 'd' within timeout completes 'dd'
    now += 200;
    expect(dispatcher.handle(key("d"), ctx())).toEqual({
      kind: "matched",
      spec: expect.objectContaining({ action: "delete-selected" }),
    });

    // Pending buffer expires after timeout
    expect(dispatcher.handle(key("d"), ctx())).toEqual({
      kind: "pending",
      buffer: ["d"],
    });
    now += 800;
    expect(dispatcher.handle(key("d"), ctx())).toEqual({
      kind: "pending",
      buffer: ["d"],
    });

    // Pressing Escape cancels pending sequence and consumes it
    expect(dispatcher.handle(key("Escape"), ctx())).toEqual({
      kind: "cancelled",
    });
    // Pressing Shift alone does not break a pending sequence ('g' -> Shift -> 'G')
    expect(dispatcher.handle(key("g"), ctx())).toEqual({
      kind: "pending",
      buffer: ["g"],
    });
    expect(dispatcher.handle(key("Shift", { shiftKey: true }), ctx())).toEqual({
      kind: "ignored",
    });
    expect(dispatcher.handle(key("G", { shiftKey: true }), ctx())).toEqual({
      kind: "matched",
      spec: expect.objectContaining({ action: "toggle-help" }),
    });
  });
});
