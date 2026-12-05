import { fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import CatalogModal from "./CatalogModal.svelte";
import type { Asset, CatalogVideo, RefmodItem } from "./api";

const VIDEO_REF: CatalogVideo = {
  id: "0123456789abcdef",
  file: "0123456789abcdef.mp4",
  thumb: "0123456789abcdef.thumb.jpg",
  name: "360度ターン",
  role: "reference",
  category: "dance",
  tags: ["ターン", "全身"],
  note: "全身画角推奨",
  width: 864,
  height: 480,
  frame_count: 120,
  duration_ms: 5000,
  has_audio: false,
  created_unix: 100,
};

const VIDEO_DEPTH: CatalogVideo = {
  id: "fedcba9876543210",
  file: "fedcba9876543210.mp4",
  thumb: "fedcba9876543210.thumb.jpg",
  name: "depth_walk",
  role: "depth",
  category: "motion",
  tags: ["歩き"],
  recommended_strength: 0.9,
  avoid_models: ["Singularity V2"],
  width: 864,
  height: 480,
  frame_count: 120,
  duration_ms: 5000,
  has_audio: false,
  created_unix: 200,
};

const ASSET_POSE: Asset = {
  id: "1111222233334444",
  file: "1111222233334444.png",
  name: "standing_pose.png",
  width: 768,
  height: 1024,
  labels: ["default"],
  category: "pose",
  tags: ["立ち姿"],
  created_unix: 100,
};

const REFMOD_CHAR: RefmodItem = {
  name: "miyamai_moka",
  dir: "",
  kind: "bundle",
  tokens: 1024,
  members: 4,
  resolution: 1024,
  description: "short dark hair",
  assets: [],
  category: "composition",
  tags: ["キャラ"],
  can_manage: true,
  can_overwrite: true,
  can_decode: true,
  updated_unix: 100,
};

function stubFetch() {
  const fetchMock = vi.fn(async (input: RequestInfo | URL) => {
    const url = String(input);
    if (url.startsWith("/api/catalog/videos")) {
      return new Response(
        JSON.stringify({ videos: [VIDEO_DEPTH, VIDEO_REF] }),
        { status: 200, headers: { "content-type": "application/json" } },
      );
    }
    if (url.startsWith("/api/assets")) {
      return new Response(JSON.stringify({ assets: [ASSET_POSE] }), {
        status: 200,
        headers: { "content-type": "application/json" },
      });
    }
    return new Response(JSON.stringify({}), {
      status: 200,
      headers: { "content-type": "application/json" },
    });
  });
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("CatalogModal", () => {
  it("lists, filters, and applies reference videos, control videos, assets, and RefMods", async () => {
    stubFetch();
    const onpickrefvideo = vi.fn();
    const onpickcontrolvideo = vi.fn();
    const onpickasset = vi.fn();
    const ontogglerefmod = vi.fn();
    const onclose = vi.fn();

    render(CatalogModal, {
      props: {
        controlnet: true,
        selectedModels: ["Singularity V2"],
        refmods: [REFMOD_CHAR],
        activeRefmods: [],
        onpickrefvideo,
        onpickcontrolvideo,
        onpickasset,
        ontogglerefmod,
        onclose,
      },
    });

    // Videos load and show avoid_models warning for Singularity V2
    expect(await screen.findByText("360度ターン")).toBeTruthy();
    expect(screen.getByText("depth_walk")).toBeTruthy();
    expect(screen.getByText(/Singularity V2 は非推奨/)).toBeTruthy();

    // Filter by tag chip
    await fireEvent.click(screen.getByRole("button", { name: /#ターン/ }));
    expect(screen.queryByText("depth_walk")).toBeNull();
    expect(screen.getByText("360度ターン")).toBeTruthy();

    // One-click apply reference video
    await fireEvent.click(
      screen.getByRole("button", { name: "参照動画にセット" }),
    );
    expect(onpickrefvideo).toHaveBeenCalledWith(VIDEO_REF);
    expect(onclose).toHaveBeenCalled();

    // Switch to assets tab and apply asset
    await fireEvent.click(screen.getByRole("tab", { name: "設定画" }));
    expect(await screen.findByText("standing_pose.png")).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "設定画に追加" }));
    expect(onpickasset).toHaveBeenCalledWith(ASSET_POSE);

    // Switch to RefMod tab and toggle apply
    await fireEvent.click(screen.getByRole("tab", { name: "RefMod" }));
    await waitFor(() => expect(screen.getByText("miyamai_moka")).toBeTruthy());
    await fireEvent.click(screen.getByRole("button", { name: "適用" }));
    expect(ontogglerefmod).toHaveBeenCalledWith("miyamai_moka");
  });
});
