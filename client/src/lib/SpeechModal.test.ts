import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

import SpeechModal, { type SpeechPick } from "./SpeechModal.svelte";

const VOICES_BODY = {
  available: true,
  voices: [
    {
      id: 1,
      name: "あかり",
      model: "irodori",
      caption: "明るく透明感のある声",
      created_at: "2026-12-01T10:00:00Z",
    },
    {
      id: 2,
      name: "れん",
      model: "irodori",
      caption: "落ち着いた低音",
      created_at: "2026-12-01T11:00:00Z",
    },
  ],
};

const GENERATIONS_BODY = {
  available: true,
  generations: [
    {
      id: 10,
      created_at: "2026-12-03T10:00:00Z",
      text: "おはよう！",
      character: "あかり",
      voice_id: 1,
      favorite: true,
      saved: true,
      seed: "42",
      speed: 1.0,
      model: "irodori",
    },
    {
      id: 11,
      created_at: "2026-12-03T10:05:00Z",
      text: "了解した。",
      character: "れん",
      voice_id: 2,
      favorite: false,
      saved: true,
      seed: "7",
      speed: 1.15,
      model: "irodori",
    },
  ],
};

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

describe("SpeechModal", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("synthesizes a line with a chosen speaker and returns the generated pick", async () => {
    const fetchMock = vi
      .spyOn(globalThis, "fetch")
      .mockImplementation(async (input, init) => {
        const url = String(input);
        if (url === "/api/voice/voices") {
          return jsonResponse(VOICES_BODY);
        }
        if (url === "/api/voice/generations") {
          return jsonResponse(GENERATIONS_BODY);
        }
        if (url === "/api/voice/speech" && init?.method === "POST") {
          const sent = JSON.parse(String(init.body)) as {
            voice_id: number;
            text: string;
            speed: number;
          };
          expect(sent).toEqual({
            voice_id: 2,
            text: "こんにちは！",
            speed: 1.15,
          });
          return jsonResponse({
            generation_id: 77,
            seed: "999",
            audio_url: "/api/voice/generations/77/audio",
            duration_secs: 2.4,
            voice_id: 2,
            text: "こんにちは！",
          });
        }
        throw new Error(`unexpected fetch: ${url}`);
      });

    const picked: SpeechPick[] = [];
    render(SpeechModal, {
      props: {
        initialText: "こんにちは！",
        onpick: (pick) => picked.push(pick),
        onclose: () => undefined,
      },
    });

    const speakerBtn = await screen.findByRole("radio", { name: "れん" });
    await fireEvent.click(speakerBtn);
    await fireEvent.click(screen.getByRole("button", { name: "1.15x" }));
    await fireEvent.click(screen.getByRole("button", { name: "声を生成" }));

    const adoptBtn = await screen.findByRole("button", {
      name: "この音声を使う",
    });
    expect(screen.getByText(/生成結果 #77/)).toBeTruthy();
    await fireEvent.click(adoptBtn);

    expect(picked).toEqual([
      {
        ref: "voice_gen:77",
        audioUrl: "/api/voice/generations/77/audio",
        label: "れん（#77）",
        durationSecs: 2.4,
        text: "こんにちは！",
        character: "れん",
        voiceId: 2,
      },
    ]);
    expect(fetchMock).toHaveBeenCalled();
  });

  it("filters generation history by favorite and adopts a saved line", async () => {
    vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = String(input);
      if (url === "/api/voice/voices") {
        return jsonResponse(VOICES_BODY);
      }
      if (url === "/api/voice/generations") {
        return jsonResponse(GENERATIONS_BODY);
      }
      throw new Error(`unexpected fetch: ${url}`);
    });

    const picked: SpeechPick[] = [];
    render(SpeechModal, {
      props: {
        onpick: (pick) => picked.push(pick),
        onclose: () => undefined,
      },
    });

    await screen.findByRole("radio", { name: "あかり" });
    await fireEvent.click(screen.getByRole("tab", { name: /履歴から選ぶ/ }));

    expect(screen.getByText("おはよう！")).toBeTruthy();
    expect(screen.getByText("了解した。")).toBeTruthy();

    await fireEvent.click(screen.getByRole("button", { name: "お気に入り" }));
    expect(screen.getByText("おはよう！")).toBeTruthy();
    expect(screen.queryByText("了解した。")).toBeNull();

    await fireEvent.click(screen.getByRole("button", { name: "使う" }));
    expect(picked).toEqual([
      {
        ref: "voice_gen:10",
        audioUrl: "/api/voice/generations/10/audio",
        label: "あかり（#10）",
        text: "おはよう！",
        character: "あかり",
        voiceId: 1,
      },
    ]);
  });

  it("falls back to the history tab when no voices are registered and surfaces unreachable errors", async () => {
    vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = String(input);
      if (url === "/api/voice/voices") {
        return jsonResponse({
          available: false,
          voices: [],
          error: "connection refused",
        });
      }
      if (url === "/api/voice/generations") {
        return jsonResponse({
          available: false,
          generations: [],
          error: "connection refused",
        });
      }
      throw new Error(`unexpected fetch: ${url}`);
    });

    render(SpeechModal, {
      props: {
        onpick: () => undefined,
        onclose: () => undefined,
      },
    });

    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("connection refused");
    expect(screen.getByRole("button", { name: "再試行" })).toBeTruthy();
  });
});
