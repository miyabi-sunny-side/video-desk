/**
 * Pure helpers for locked lip-sync speech audio and decoupled voice-studio
 * (`irodori-server`) selection.
 */
import type { VoiceGeneration, VoiceItem } from "./api";

export const SPEED_PRESETS = [0.85, 1.0, 1.15, 1.3] as const;

const QUOTE_RE = /「([^」]+)」|『([^』]+)』|"([^"]+)"|“([^”]+)”/g;

/** Extracts quoted dialogue phrases from a video timeline to prefill the voice studio line input. */
export function extractDialogueHint(instruction: string): string {
  const parts: string[] = [];
  for (const match of instruction.matchAll(QUOTE_RE)) {
    const raw = (match[1] ?? match[2] ?? match[3] ?? match[4] ?? "").trim();
    if (raw) {
      parts.push(raw);
    }
  }
  return parts.join(" ");
}

/** Formats a positive audio duration in seconds to one decimal place (`3.7 秒`), or empty if unavailable. */
export function formatDurationSecs(secs: number | undefined | null): string {
  if (typeof secs !== "number" || !Number.isFinite(secs) || secs <= 0) {
    return "";
  }
  return `${secs.toFixed(1)} 秒`;
}

function clipText(text: string, maxChars = 18): string {
  const clean = text.trim().replace(/\s+/g, " ");
  if (!clean) {
    return "";
  }
  const chars = Array.from(clean);
  return chars.length > maxChars
    ? `${chars.slice(0, maxChars).join("")}…`
    : clean;
}

/** Formats a concise 1-line label describing an attached or stored speech track. */
export function formatSpeechLabel(speech: {
  character?: string | null;
  text?: string | null;
  name?: string | null;
  file?: string | null;
  duration_secs?: number | null;
  start_secs?: number | null;
}): string {
  const head =
    speech.character?.trim() ||
    speech.name?.trim() ||
    speech.file?.trim() ||
    "音声";
  const snippet = speech.text ? clipText(speech.text) : "";
  const duration = formatDurationSecs(speech.duration_secs);
  const start =
    typeof speech.start_secs === "number" &&
    Number.isFinite(speech.start_secs) &&
    speech.start_secs > 0
      ? `開始 ${Number(speech.start_secs.toFixed(2))} 秒`
      : "";
  return [head, snippet && `「${snippet}」`, duration, start]
    .filter((part): part is string => Boolean(part))
    .join("・");
}

/** Formats a short summary token for the collapsed `<details class="more">` summary line. */
export function formatSpeechBadge(draft: {
  speechCharacter?: string;
  speechLabel?: string;
  speechFile?: File | null;
  speechDurationSecs?: number;
  speechRef?: string;
}): string {
  const who =
    draft.speechCharacter?.trim() ||
    draft.speechLabel?.trim() ||
    draft.speechFile?.name ||
    "音声";
  const dur =
    typeof draft.speechDurationSecs === "number" &&
    Number.isFinite(draft.speechDurationSecs) &&
    draft.speechDurationSecs > 0
      ? ` ${draft.speechDurationSecs.toFixed(1)}秒`
      : "";
  return `音声：${who}${dur}`;
}

/** Parses user-entered speech start offset in seconds. Empty string is `0`; invalid/negative is `null`. */
export function parseSpeechStart(raw: string | undefined): number | null {
  const trimmed = raw?.trim() ?? "";
  if (trimmed === "") {
    return 0;
  }
  if (!/^-?\d+(?:\.\d+)?$/.test(trimmed)) {
    return null;
  }
  const value = Number.parseFloat(trimmed);
  if (!Number.isFinite(value) || value < 0) {
    return null;
  }
  return value;
}

/** Validates speech draft fields before submission. Returns a Japanese error message or `null`. */
export function validateSpeechDraft(draft: {
  speechFile?: File | null;
  speechRef?: string;
  speechStart?: string;
}): string | null {
  const attached =
    Boolean(draft.speechFile) || Boolean(draft.speechRef?.trim());
  if (!attached) {
    return null;
  }
  if (parseSpeechStart(draft.speechStart) === null) {
    return "セリフ音声の開始秒は 0 以上の数値で入力してください";
  }
  return null;
}

/** Filters voice-studio generation history by favorite status and/or registered speaker id. */
export function filterVoiceGenerations(
  generations: VoiceGeneration[],
  opts: { favoriteOnly: boolean; voiceId: number | null },
): VoiceGeneration[] {
  return generations.filter((gen) => {
    if (opts.favoriteOnly && !gen.favorite) {
      return false;
    }
    if (opts.voiceId !== null && gen.voice_id !== opts.voiceId) {
      return false;
    }
    return true;
  });
}

/** Resolves a speaker's display name for a generation history row. */
export function voiceDisplayName(
  gen: VoiceGeneration,
  voices: VoiceItem[],
): string {
  const character = gen.character?.trim();
  if (character) {
    return character;
  }
  if (gen.voice_id !== null) {
    const matched = voices.find((voice) => voice.id === gen.voice_id);
    return matched ? matched.name : `声 #${gen.voice_id}`;
  }
  return "話者なし";
}
