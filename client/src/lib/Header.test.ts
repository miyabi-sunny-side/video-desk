import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";

import Header from "./Header.svelte";
import { forget, shelf } from "./shelf.svelte";
import { THEME_STORAGE_KEY } from "./theme";
import { UPSCALE_STORAGE_KEY } from "./upscaleSettings";

describe("Header menu and theme flow", () => {
  afterEach(() => {
    cleanup();
    forget();
    window.localStorage.clear();
    delete document.documentElement.dataset.theme;
  });

  it("hamburger opens an anchored dropdown, not a dialog", async () => {
    render(Header);
    const hamburger = screen.getByRole("button", { name: "メニュー" });

    await fireEvent.click(hamburger);

    expect(screen.queryByRole("dialog", { name: "メニュー" })).toBeNull();
    expect(hamburger.getAttribute("aria-expanded")).toBe("true");
    const menu = screen.getByRole("navigation");
    expect(screen.getByRole("banner").contains(menu)).toBe(true);
    const first = menu.querySelector(":scope > :first-child");
    expect(first?.textContent?.trim()).toBe("テーマ設定");
    expect(screen.queryByText("トップ")).toBeNull();
  });

  it("the overlay stays out of the tab order", async () => {
    render(Header);
    await fireEvent.click(screen.getByRole("button", { name: "メニュー" }));

    const overlay = screen.getByRole("button", { name: "メニューを閉じる" });
    expect(overlay.getAttribute("tabindex")).toBe("-1");
  });

  it("Escape and outside click close the dropdown and refocus", async () => {
    render(Header);
    const hamburger = screen.getByRole("button", { name: "メニュー" });

    await fireEvent.click(hamburger);
    await fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("navigation")).toBeNull();
    expect(hamburger.getAttribute("aria-expanded")).toBe("false");
    expect(document.activeElement).toBe(hamburger);

    await fireEvent.click(hamburger);
    await fireEvent.click(
      screen.getByRole("button", { name: "メニューを閉じる" }),
    );
    expect(screen.queryByRole("navigation")).toBeNull();
  });

  it("テーマ設定 opens the modal and choices apply without closing", async () => {
    render(Header);
    await fireEvent.click(screen.getByRole("button", { name: "メニュー" }));
    await fireEvent.click(screen.getByRole("button", { name: "テーマ設定" }));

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
    expect(screen.getByRole("radiogroup")).toBeTruthy();

    await fireEvent.click(screen.getByRole("radio", { name: "ダーク" }));
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(window.localStorage.getItem(THEME_STORAGE_KEY)).toBe("dark");
    expect(screen.getByRole("radiogroup")).toBeTruthy();

    await fireEvent.click(screen.getByRole("radio", { name: "自動" }));
    expect(document.documentElement.dataset.theme).toBeUndefined();
    expect(window.localStorage.getItem(THEME_STORAGE_KEY)).toBeNull();
    expect(screen.getByRole("radiogroup")).toBeTruthy();
  });

  it("Escape closes the theme modal and focus returns", async () => {
    render(Header);
    const hamburger = screen.getByRole("button", { name: "メニュー" });
    await fireEvent.click(hamburger);
    await fireEvent.click(screen.getByRole("button", { name: "テーマ設定" }));

    await fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("radiogroup")).toBeNull();
    expect(document.activeElement).toBe(hamburger);
  });

  it("キーボード操作 opens the shortcuts modal and Escape returns focus", async () => {
    render(Header);
    const hamburger = screen.getByRole("button", { name: "メニュー" });
    await fireEvent.click(hamburger);
    await fireEvent.click(
      screen.getByRole("button", { name: "キーボード操作" }),
    );

    const dialog = screen.getByRole("dialog", { name: "キーボード操作" });
    expect(dialog.textContent).toContain("Del");
    expect(dialog.textContent).toContain("?");

    await fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog", { name: "キーボード操作" })).toBeNull();
    expect(document.activeElement).toBe(hamburger);
  });

  it("清書設定 appears when upscale presets are offered and persists rough/cut selections", async () => {
    shelf.info = {
      seconds: [5],
      default_seconds: 5,
      max_refs: 3,
      fps: 24,
      depot: false,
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

    render(Header);
    const hamburger = screen.getByRole("button", { name: "メニュー" });
    await fireEvent.click(hamburger);
    await fireEvent.click(screen.getByRole("button", { name: "清書設定" }));

    const dialog = screen.getByRole("dialog", { name: "清書設定" });
    const roughSelect = dialog.querySelector<HTMLSelectElement>(
      'select[aria-label="ラフ動画（1MP 化）"]',
    )!;
    const cutSelect = dialog.querySelector<HTMLSelectElement>(
      'select[aria-label="本動画カット（2 倍化）"]',
    )!;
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

    await fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog", { name: "清書設定" })).toBeNull();
    expect(document.activeElement).toBe(hamburger);
  });
});
