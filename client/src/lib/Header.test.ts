import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

import Header from "./Header.svelte";
import NavRail from "./NavRail.svelte";
import SettingsModal from "./SettingsModal.svelte";
import { applyRefmods, forget, shelf } from "./shelf.svelte";
import { SHELF_COLLAPSED_KEY } from "./shell";
import { THEME_STORAGE_KEY } from "./theme";
import ThemeModal from "./ThemeModal.svelte";
import { UPSCALE_STORAGE_KEY } from "./upscaleSettings";

describe("Header context bar and NavRail navigation", () => {
  afterEach(() => {
    cleanup();
    forget();
    window.localStorage.clear();
    delete document.documentElement.dataset.theme;
  });

  it("omits the hamburger menu, toggles left shelf with localStorage persistence, and shows making status only when active", async () => {
    render(Header);
    expect(screen.queryByRole("button", { name: "メニュー" })).toBeNull();
    expect(screen.queryByText(/生成中/)).toBeNull();

    const toggle = screen.getByRole("button", { name: "左カラムをたたむ" });
    expect(toggle.getAttribute("aria-expanded")).toBe("true");

    await fireEvent.click(toggle);
    expect(shelf.shelfCollapsed).toBe(true);
    expect(window.localStorage.getItem(SHELF_COLLAPSED_KEY)).toBe("1");
    expect(
      screen
        .getByRole("button", { name: "左カラムを開く" })
        .getAttribute("aria-expanded"),
    ).toBe("false");

    await fireEvent.click(
      screen.getByRole("button", { name: "左カラムを開く" }),
    );
    expect(shelf.shelfCollapsed).toBe(false);
    expect(window.localStorage.getItem(SHELF_COLLAPSED_KEY)).toBeNull();

    shelf.nav = { ...shelf.nav, makingCount: 2 };
    await Promise.resolve();
    expect(screen.getByText("生成中 2 件")).toBeTruthy();
  });

  it("NavRail reaches all views with inbox badge, stage actions, RefMod, theme, and settings in one click", async () => {
    const onselectview = vi.fn();
    const oncreate = vi.fn();
    const onrefmods = vi.fn();
    const ontheme = vi.fn();
    const onsettings = vi.fn();
    applyRefmods({ available: true, refmods: [] });
    shelf.nav = {
      view: "storyboard",
      counts: { storyboard: 3, inbox: 4, all: 5, archive: 1 },
      stageMode: "create",
      canPreview: true,
      makingCount: 0,
    };

    render(NavRail, {
      props: { onselectview, oncreate, onrefmods, ontheme, onsettings },
    });

    const sb = screen.getByRole("button", { name: "絵コンテ" });
    expect(sb.getAttribute("aria-current")).toBe("page");

    const inbox = screen.getByRole("button", { name: "選別待ち 4 件" });
    await fireEvent.click(inbox);
    expect(onselectview).toHaveBeenCalledWith("inbox");

    await fireEvent.click(screen.getByRole("button", { name: "作成" }));
    expect(oncreate).toHaveBeenCalledOnce();

    expect(screen.getByRole("button", { name: "通し再生" })).toBeTruthy();

    await fireEvent.click(screen.getByRole("button", { name: "RefMod" }));
    expect(onrefmods).toHaveBeenCalledOnce();

    await fireEvent.click(screen.getByRole("button", { name: "テーマ" }));
    expect(ontheme).toHaveBeenCalledOnce();

    await fireEvent.click(screen.getByRole("button", { name: "設定" }));
    expect(onsettings).toHaveBeenCalledOnce();
  });

  it("ThemeModal applies choices immediately without closing", async () => {
    const onclose = vi.fn();
    render(ThemeModal, { props: { onclose } });

    expect(screen.getByRole("dialog", { name: "テーマ設定" })).toBeTruthy();
    expect(screen.getAllByRole("radio")).toHaveLength(3);

    await fireEvent.click(screen.getByRole("radio", { name: "ライト" }));
    expect(document.documentElement.dataset.theme).toBe("light");
    expect(window.localStorage.getItem(THEME_STORAGE_KEY)).toBe("light");
    expect(
      screen
        .getByRole("radio", { name: "ライト" })
        .getAttribute("aria-checked"),
    ).toBe("true");
    expect(onclose).not.toHaveBeenCalled();

    await fireEvent.click(screen.getByRole("radio", { name: "ダーク" }));
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(window.localStorage.getItem(THEME_STORAGE_KEY)).toBe("dark");

    await fireEvent.click(screen.getByRole("radio", { name: "自動" }));
    expect(document.documentElement.dataset.theme).toBeUndefined();
    expect(window.localStorage.getItem(THEME_STORAGE_KEY)).toBeNull();

    await fireEvent.keyDown(window, { key: "Escape" });
    expect(onclose).toHaveBeenCalledOnce();
  });

  it("SettingsModal aggregates upscale presets, queue hold status, and keyboard shortcuts", async () => {
    shelf.info = {
      seconds: [5],
      default_seconds: 5,
      max_refs: 3,
      fps: 24,
      ffmpeg: true,
      models: [],
      default_model: "本体 A",
      image_models: [],
      default_image_model: null,
      max_still_pictures: 8,
      max_steps: 8,
      max_takes: 8,
      video_megapixels: 0.4,
      upscale: true,
      upscale_presets: [
        { name: "SeedVR2(FP16) 3B", kind: "seedvr2" },
        { name: "SeedVR2(FP16) 7B lab", kind: "seedvr2" },
        { name: "SPAN 2x", kind: "model" },
      ],
      default_rough_upscale: "SeedVR2(FP16) 3B",
      default_cut_upscale: "SeedVR2(FP16) 7B lab",
      version: "0.0.0",
    };
    shelf.hold = { held: false, making: 0, queued: 0, idle: true, holds: [] };

    const onclose = vi.fn();
    render(SettingsModal, { props: { onclose } });

    const dialog = screen.getByRole("dialog", { name: "設定" });
    const roughSelect =
      within(dialog).getByLabelText<HTMLSelectElement>("ラフ動画（1MP 化）");
    const cutSelect =
      within(dialog).getByLabelText<HTMLSelectElement>(
        "本動画カット（2 倍化）",
      );
    expect(roughSelect.value).toBe("SeedVR2(FP16) 3B");
    expect(cutSelect.value).toBe("SeedVR2(FP16) 7B lab");

    await fireEvent.change(roughSelect, { target: { value: "SPAN 2x" } });
    await fireEvent.change(cutSelect, {
      target: { value: "SeedVR2(FP16) 3B" },
    });
    expect(shelf.roughUpscale).toBe("SPAN 2x");
    expect(shelf.cutUpscale).toBe("SeedVR2(FP16) 3B");
    expect(
      JSON.parse(window.localStorage.getItem(UPSCALE_STORAGE_KEY)!),
    ).toEqual({
      rough: "SPAN 2x",
      cut: "SeedVR2(FP16) 3B",
    });

    expect(dialog.textContent).toContain("稼働中");
    expect(dialog.textContent).toContain("Del");
    expect(dialog.textContent).toContain("?");

    await fireEvent.keyDown(window, { key: "Escape" });
    expect(onclose).toHaveBeenCalledOnce();
  });
});
