import { describe, expect, it } from "vitest";

import type { VoiceGeneration, VoiceItem } from "./api";
import {
  extractDialogueHint,
  filterVoiceGenerations,
  formatDurationSecs,
  formatSpeechBadge,
  formatSpeechLabel,
  parseSpeechStart,
  validateSpeechDraft,
  voiceDisplayName,
} from "./speech";

const VOICES: VoiceItem[] = [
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
];

const GENERATIONS: VoiceGeneration[] = [
  {
    id: 10,
    created_at: "2026-12-03T10:00:00Z",
    text: "おはよう！今日もいい天気だね。",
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
    text: "少し待ってくれ。",
    character: null,
    voice_id: 2,
    favorite: false,
    saved: true,
    seed: "7",
    speed: 1.0,
    model: "irodori",
  },
  {
    id: 12,
    created_at: "2026-12-03T10:10:00Z",
    text: "ナレーション用のセリフ",
    character: null,
    voice_id: null,
    favorite: true,
    saved: false,
    seed: "99",
    speed: 1.15,
    model: "irodori",
  },
];

describe("extractDialogueHint", () => {
  it("extracts Japanese corner-bracket quotes in order", () => {
    expect(
      extractDialogueHint(
        "カメラが寄り、少女が微笑んで「おはよう！今日も元気？」と手を振る。",
      ),
    ).toBe("おはよう！今日も元気？");
  });

  it("joins multiple quoted phrases with a space", () => {
    expect(
      extractDialogueHint(
        "「ちょっと待って！」と振り返り、「忘れ物だよ」と笑う。",
      ),
    ).toBe("ちょっと待って！ 忘れ物だよ");
  });

  it("supports double quotes and Japanese double brackets", () => {
    expect(extractDialogueHint('She smiles and says "Good morning!"')).toBe(
      "Good morning!",
    );
    expect(extractDialogueHint("『さあ行こう』と頷く")).toBe("さあ行こう");
  });

  it("returns empty string when no quoted speech is present", () => {
    expect(extractDialogueHint("海辺をゆっくり歩いて振り向く")).toBe("");
    expect(extractDialogueHint("")).toBe("");
  });
});

describe("formatDurationSecs", () => {
  it("formats positive durations to one decimal place", () => {
    expect(formatDurationSecs(3.72)).toBe("3.7 秒");
    expect(formatDurationSecs(1)).toBe("1.0 秒");
  });

  it("returns empty string for missing or non-positive values", () => {
    expect(formatDurationSecs(undefined)).toBe("");
    expect(formatDurationSecs(null)).toBe("");
    expect(formatDurationSecs(0)).toBe("");
    expect(formatDurationSecs(-1)).toBe("");
    expect(formatDurationSecs(Number.NaN)).toBe("");
  });
});

describe("formatSpeechLabel", () => {
  it("combines character, clipped dialogue, duration, and non-zero start offset", () => {
    expect(
      formatSpeechLabel({
        character: "あかり",
        text: "おはようございます、今日もよろしくお願いします！",
        duration_secs: 3.72,
        start_secs: 1.2,
      }),
    ).toBe(
      "あかり・「おはようございます、今日もよろしくお…」・3.7 秒・開始 1.2 秒",
    );
  });

  it("falls back to file name for local WAV uploads without metadata", () => {
    expect(
      formatSpeechLabel({
        name: "take01.wav",
        duration_secs: 2.5,
      }),
    ).toBe("take01.wav・2.5 秒");
  });

  it("omits zero start offset", () => {
    expect(
      formatSpeechLabel({
        character: "れん",
        text: "了解。",
        duration_secs: 1.1,
        start_secs: 0,
      }),
    ).toBe("れん・「了解。」・1.1 秒");
  });
});

describe("formatSpeechBadge", () => {
  it("produces a concise summary for the details summary line", () => {
    expect(
      formatSpeechBadge({
        speechCharacter: "あかり",
        speechDurationSecs: 3.72,
      }),
    ).toBe("音声：あかり 3.7秒");
    expect(
      formatSpeechBadge({
        speechLabel: "line.wav",
      }),
    ).toBe("音声：line.wav");
  });
});

describe("parseSpeechStart & validateSpeechDraft", () => {
  it("accepts blank as 0 and finite non-negative numbers", () => {
    expect(parseSpeechStart(undefined)).toBe(0);
    expect(parseSpeechStart("")).toBe(0);
    expect(parseSpeechStart("   ")).toBe(0);
    expect(parseSpeechStart("0")).toBe(0);
    expect(parseSpeechStart("1.25")).toBe(1.25);
  });

  it("rejects negative or non-numeric strings", () => {
    expect(parseSpeechStart("-0.5")).toBeNull();
    expect(parseSpeechStart("abc")).toBeNull();
    expect(parseSpeechStart("Infinity")).toBeNull();
  });

  it("only flags invalid start offset when speech is attached", () => {
    expect(validateSpeechDraft({ speechStart: "abc" })).toBeNull();
    expect(
      validateSpeechDraft({ speechRef: "voice_gen:10", speechStart: "1.5" }),
    ).toBeNull();
    expect(
      validateSpeechDraft({ speechRef: "voice_gen:10", speechStart: "-1" }),
    ).toBe("セリフ音声の開始秒は 0 以上の数値で入力してください");
  });
});

describe("filterVoiceGenerations & voiceDisplayName", () => {
  it("filters by favorite flag and voice_id", () => {
    expect(
      filterVoiceGenerations(GENERATIONS, {
        favoriteOnly: false,
        voiceId: null,
      }).map((g) => g.id),
    ).toEqual([10, 11, 12]);

    expect(
      filterVoiceGenerations(GENERATIONS, {
        favoriteOnly: true,
        voiceId: null,
      }).map((g) => g.id),
    ).toEqual([10, 12]);

    expect(
      filterVoiceGenerations(GENERATIONS, {
        favoriteOnly: false,
        voiceId: 2,
      }).map((g) => g.id),
    ).toEqual([11]);

    expect(
      filterVoiceGenerations(GENERATIONS, {
        favoriteOnly: true,
        voiceId: 2,
      }),
    ).toEqual([]);
  });

  it("resolves speaker display name from character, voice list, or fallback", () => {
    expect(voiceDisplayName(GENERATIONS[0], VOICES)).toBe("あかり");
    expect(voiceDisplayName(GENERATIONS[1], VOICES)).toBe("れん");
    expect(voiceDisplayName(GENERATIONS[2], VOICES)).toBe("話者なし");
    expect(voiceDisplayName({ ...GENERATIONS[1], voice_id: 99 }, VOICES)).toBe(
      "声 #99",
    );
  });
});
