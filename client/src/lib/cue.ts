/**
 * Pure helpers for timestamped directing cues ("演技指導"):
 * maps a paused playback timestamp to the exact clip & local timeline window
 * (matching `src/shot.rs` and `src/rewrite.rs`), splices translated English
 * cues into the existing `Timeline:` prompt text, and constructs the retake
 * multipart order preserving the original job's assets, seed, and quality.
 */
import type { Job, Take } from "./api";
import { takeModel } from "./takes";
import { takeQualityOpts } from "./workbench";

export interface DirectedCue {
  timeSecs: number;
  text: string;
}

export interface TranslatedCue {
  timeSecs: number;
  englishCue: string;
}

export interface ClipTarget {
  /** 0-based clip index in `clip_prompts` (0 for single-clip videos). */
  clipIndex: number;
  /** Local timestamp in seconds within the target clip's prompt window. */
  localSecs: number;
  /** Global start second of this clip's effective portion. */
  clipStartSecs: number;
  /** Global end second of this clip's effective portion. */
  clipEndSecs: number;
  /** Total clips in the video. */
  clipCount: number;
}

const FPS = 24;
const CHAIN_CLIP_FRAMES = 141;
const CHAIN_CONTEXT_FRAMES = 22;
const CHAIN_GEIRU_DROP_FRAMES = 17;
const CHAIN_FIRST_EFFECTIVE = CHAIN_CLIP_FRAMES - CHAIN_GEIRU_DROP_FRAMES; // 124
const CHAIN_STEP_FRAMES =
  CHAIN_CLIP_FRAMES - CHAIN_CONTEXT_FRAMES - CHAIN_GEIRU_DROP_FRAMES; // 102
const CHAIN_HOLD_SECS = 0.9;
const CHAIN_CLIP_SECS = 5.9;

export function roundTenths(secs: number): number {
  if (!Number.isFinite(secs) || secs <= 0) {
    return 0;
  }
  return Math.round(secs * 10) / 10;
}

/** Matches `rewrite.rs::clock`: integer seconds omit `.0`, fractional keep one decimal. */
export function formatCueClock(secs: number): string {
  const rounded = roundTenths(secs);
  return Number.isInteger(rounded) ? `${rounded}s` : `${rounded.toFixed(1)}s`;
}

/**
 * Maps a global playback timestamp `timeSecs` onto the target clip index and
 * clip-local prompt timestamp (in tenths of a second).
 */
export function mapTimeToClip(
  timeSecs: number,
  totalSeconds: number,
  clipCount: number,
  hasLastFrame: boolean,
): ClipTarget {
  const safeTime = Number.isFinite(timeSecs) ? Math.max(0, timeSecs) : 0;
  const safeTotal = Math.max(1, totalSeconds || 1);
  if (clipCount <= 1) {
    return {
      clipIndex: 0,
      localSecs: Math.min(safeTotal, roundTenths(safeTime)),
      clipStartSecs: 0,
      clipEndSecs: safeTotal,
      clipCount: 1,
    };
  }

  const globalFrame = Math.round(safeTime * FPS);
  let startFrame = 0;
  for (let i = 0; i < clipCount; i++) {
    const isLast = i === clipCount - 1;
    const effFrames =
      i === 0
        ? CHAIN_FIRST_EFFECTIVE
        : CHAIN_STEP_FRAMES +
          (isLast && hasLastFrame ? CHAIN_GEIRU_DROP_FRAMES : 0);
    const endFrame = startFrame + effFrames;
    if (globalFrame < endFrame || isLast) {
      const offsetFrames = Math.max(
        0,
        Math.min(effFrames, globalFrame - startFrame),
      );
      const localFrames =
        i === 0 ? offsetFrames : CHAIN_CONTEXT_FRAMES + offsetFrames;
      const minLocal = i === 0 ? 0 : CHAIN_HOLD_SECS;
      const localSecs = Math.max(
        minLocal,
        Math.min(CHAIN_CLIP_SECS, roundTenths(localFrames / FPS)),
      );
      return {
        clipIndex: i,
        localSecs,
        clipStartSecs: roundTenths(startFrame / FPS),
        clipEndSecs: roundTenths(endFrame / FPS),
        clipCount,
      };
    }
    startFrame = endFrame;
  }

  return {
    clipIndex: clipCount - 1,
    localSecs: CHAIN_CLIP_SECS,
    clipStartSecs: 0,
    clipEndSecs: safeTotal,
    clipCount,
  };
}

/** Human-readable Japanese label for the captured timestamp and target clip. */
export function formatCueLocation(
  target: ClipTarget,
  globalSecs: number,
): string {
  const t = roundTenths(globalSecs).toFixed(1);
  if (target.clipCount <= 1) {
    return `${t} 秒`;
  }
  return `${t} 秒（クリップ ${target.clipIndex + 1} / ${formatCueClock(target.localSecs)}）`;
}

function finishSentence(text: string): string {
  const clean = text.trim().replace(/\s+/g, " ");
  if (!clean) {
    return "";
  }
  if (/<\/d>$/.test(clean)) {
    return clean;
  }
  const bare = clean.replace(/["')”’]+$/, "");
  if (/[.!?。！？]$/.test(bare)) {
    return clean;
  }
  return `${clean}.`;
}

function hasQuotedSpeech(text: string): boolean {
  return (
    /"[^"]+"/.test(text) ||
    /「[^」]+」/.test(text) ||
    /<d>[\s\S]*?<\/d>/.test(text)
  );
}

function enableSpeechInAudioLine(prompt: string): string {
  const legacyUpdated = prompt.replace(
    /^(- Audio:[^\n]*?)[ \t]*No speech\.?[ \t]*$/gm,
    (_, head: string) => {
      const trimmed = head.trimEnd();
      return trimmed === "- Audio:" ? "- Audio: Spoken voice." : trimmed;
    },
  );
  return legacyUpdated.replace(
    /^(overall_soundscape:[^\n]*?)[ \t]*No speech\.?[ \t]*$/gm,
    (_, head: string) => {
      const trimmed = head.trimEnd();
      return trimmed === "overall_soundscape:"
        ? "overall_soundscape: N/A"
        : trimmed;
    },
  );
}

const SPAN_RE = /^(\s*-\s*)\[(\d+(?:\.\d+)?)s\s*-\s*(\d+(?:\.\d+)?)s\]\s*(.*)$/;

/**
 * Splices one translated English directing cue into an existing MiniMax H3
 * prompt's `Timeline:` block at `localSecs` without rewriting the rest of the prompt.
 */
export function spliceCueIntoPrompt(
  prompt: string,
  localSecs: number,
  englishCue: string,
): string {
  const cue = finishSentence(englishCue);
  if (!cue) {
    return prompt;
  }
  const t = roundTenths(localSecs);
  const lines = prompt.split("\n");
  const timelineIdx = lines.findIndex((line) =>
    /^Timeline:\s*$/i.test(line.trim()),
  );

  const officialDescIdx = lines.findIndex((line) =>
    /^(integrated_multimodal_description:|detailed_description:)/i.test(
      line.trim(),
    ),
  );

  let updated: string;
  if (timelineIdx === -1 && officialDescIdx !== -1) {
    const soundIdx = lines.findIndex(
      (line, idx) =>
        idx > officialDescIdx &&
        /^(overall_soundscape:|non_diegetic_music:)/i.test(line.trim()),
    );
    const bodyEnd = soundIdx === -1 ? lines.length : soundIdx;
    let lastContent = bodyEnd - 1;
    while (lastContent >= officialDescIdx && lines[lastContent].trim() === "") {
      lastContent -= 1;
    }
    const targetIdx = Math.max(officialDescIdx, lastContent);
    const existing = lines[targetIdx].trimEnd();
    const cueSentence = `At ${formatCueClock(t)}, ${cue}`;
    lines[targetIdx] = existing
      ? `${finishSentence(existing)} ${cueSentence}`
      : cueSentence;
    updated = lines.join("\n");
  } else if (timelineIdx === -1) {
    const insertAt = lines.findIndex((line) =>
      /^(Style & Constraints:|non_diegetic_music:)/i.test(line.trim()),
    );
    const block = ["Timeline:", `- [${formatCueClock(t)}] ${cue}`];
    if (insertAt === -1) {
      const trimmedEnd = prompt.trimEnd();
      updated = trimmedEnd
        ? `${trimmedEnd}\n\n${block.join("\n")}`
        : block.join("\n");
    } else {
      const before = lines.slice(0, insertAt).join("\n").trimEnd();
      const after = lines.slice(insertAt).join("\n");
      updated = before
        ? `${before}\n\n${block.join("\n")}\n\n${after}`
        : `${block.join("\n")}\n\n${after}`;
    }
  } else {
    let blockEnd = lines.length;
    for (let i = timelineIdx + 1; i < lines.length; i++) {
      if (lines[i].trim() === "") {
        blockEnd = i;
        break;
      }
    }

    const spans: Array<{
      lineIdx: number;
      prefix: string;
      start: number;
      end: number;
      body: string;
    }> = [];
    for (let i = timelineIdx + 1; i < blockEnd; i++) {
      const m = SPAN_RE.exec(lines[i]);
      if (m) {
        spans.push({
          lineIdx: i,
          prefix: m[1],
          start: Number(m[2]),
          end: Number(m[3]),
          body: m[4].trim(),
        });
      }
    }

    if (spans.length === 0) {
      lines.splice(blockEnd, 0, `- [${formatCueClock(t)}] ${cue}`);
      updated = lines.join("\n");
    } else {
      let target =
        spans.find((s) => t >= s.start && t <= s.end) ??
        (t < spans[0].start ? spans[0] : spans[spans.length - 1]);
      const spanLen = roundTenths(target.end - target.start);
      const fromStart = roundTenths(t - target.start);
      const toEnd = roundTenths(target.end - t);
      const bodyWithPeriod = target.body ? finishSentence(target.body) : "";
      const combined = bodyWithPeriod ? `${bodyWithPeriod} ${cue}` : cue;

      if (fromStart >= 0.4 && toEnd >= 0.4) {
        const splitAt = t;
        const firstLine = `${target.prefix}[${formatCueClock(target.start)}-${formatCueClock(splitAt)}] ${target.body}`;
        const secondLine = `${target.prefix}[${formatCueClock(splitAt)}-${formatCueClock(target.end)}] ${combined}`;
        lines.splice(target.lineIdx, 1, firstLine, secondLine);
      } else if (toEnd < 0.4 && spanLen >= 1.2) {
        const splitAt = Math.max(target.start, roundTenths(target.end - 0.8));
        if (splitAt > target.start) {
          const firstLine = `${target.prefix}[${formatCueClock(target.start)}-${formatCueClock(splitAt)}] ${target.body}`;
          const secondLine = `${target.prefix}[${formatCueClock(splitAt)}-${formatCueClock(target.end)}] ${combined}`;
          lines.splice(target.lineIdx, 1, firstLine, secondLine);
        } else {
          lines[target.lineIdx] =
            `${target.prefix}[${formatCueClock(target.start)}-${formatCueClock(target.end)}] ${combined}`;
        }
      } else {
        lines[target.lineIdx] =
          `${target.prefix}[${formatCueClock(target.start)}-${formatCueClock(target.end)}] ${combined}`;
      }
      updated = lines.join("\n");
    }
  }

  return hasQuotedSpeech(cue) ? enableSpeechInAudioLine(updated) : updated;
}

/**
 * Applies one or more chronologically sorted cues onto a job's prompt(s),
 * returning the updated prompt array and the 0-based indices of affected clips.
 */
export function applyCuesToJobPrompts(
  basePrompts: string[],
  cues: TranslatedCue[],
  totalSeconds: number,
  hasLastFrame: boolean,
): { prompts: string[]; affectedClips: number[] } {
  const prompts = [...basePrompts];
  const affected = new Set<number>();
  const ordered = [...cues].sort((a, b) => a.timeSecs - b.timeSecs);
  for (const item of ordered) {
    const target = mapTimeToClip(
      item.timeSecs,
      totalSeconds,
      prompts.length,
      hasLastFrame,
    );
    prompts[target.clipIndex] = spliceCueIntoPrompt(
      prompts[target.clipIndex] ?? "",
      target.localSecs,
      item.englishCue,
    );
    affected.add(target.clipIndex);
  }
  return {
    prompts,
    affectedClips: Array.from(affected).sort((a, b) => a - b),
  };
}

/** Extracts the opening scene description as compact LLM translation context. */
export function buildCueContext(prompt: string): string {
  if (/\nTimeline:\s*\n/i.test(prompt)) {
    const before = prompt.split(/\nTimeline:\s*\n/i, 1)[0]?.trim() ?? "";
    return before.length > 400 ? before.slice(0, 400) : before;
  }
  const beforeSound =
    prompt.split(/\n\noverall_soundscape:/i, 1)[0]?.trim() ?? "";
  return beforeSound.length > 400 ? beforeSound.slice(0, 400) : beforeSound;
}

/** Builds a concise, human-readable Japanese `instruction` summary for a directed retake job. */
export function buildDirectedInstruction(
  originalInstruction: string,
  originalSetting: string | undefined,
  cues: DirectedCue[],
): string {
  const base = (
    originalInstruction.trim() ||
    originalSetting?.trim() ||
    ""
  ).trim();
  const cueLines = [...cues]
    .sort((a, b) => a.timeSecs - b.timeSecs)
    .map(
      (c) =>
        `[${roundTenths(c.timeSecs).toFixed(1)}秒 演技指導] ${c.text.trim()}`,
    );
  return base ? `${base}\n${cueLines.join("\n")}` : cueLines.join("\n");
}

/**
 * Builds the `POST /api/jobs` multipart payload for a directed retake,
 * preserving the watched take's seed, model, quality, pictures, RefMods,
 * LoRAs, ControlNet video, BGM, and spliced per-clip prompts without
 * re-invoking full-video LLM rewriting.
 */
export function directedOrderForm(
  job: Job,
  shownTake: Take,
  cues: DirectedCue[],
  splicedPrompts: string[],
  opts: {
    keepSeed: boolean;
    label: string;
    offeredModels?: string[];
    fallbackModel?: string;
    first?: File | null;
    last?: File | null;
    refs?: File[];
  },
): FormData {
  const form = new FormData();
  form.set("kind", "video");
  form.set("label", opts.label);
  form.set("shape", job.shape);
  form.set("seconds", String(Math.max(1, job.seconds)));
  form.set(
    "instruction",
    buildDirectedInstruction(job.instruction, job.setting, cues),
  );
  if (splicedPrompts.length > 1) {
    for (const clip of splicedPrompts) {
      form.append("clip_prompt", clip);
    }
  } else if (splicedPrompts[0]) {
    form.set("prompt", splicedPrompts[0]);
  }
  if (opts.keepSeed) {
    form.set("seed", String(shownTake.seed));
  }
  const model = takeModel(job, shownTake);
  const modelName =
    model && (!opts.offeredModels || opts.offeredModels.includes(model.name))
      ? model.name
      : opts.fallbackModel;
  if (modelName) {
    form.set("model", modelName);
  }
  const quality = takeQualityOpts(job, shownTake);
  if (quality.steps !== undefined) {
    form.set("steps", String(quality.steps));
  }
  if (quality.megapixels !== undefined) {
    form.set("megapixels", String(quality.megapixels));
  }
  if (quality.ref_image_size && quality.ref_image_size !== "match") {
    form.set("ref_image_size", quality.ref_image_size);
  }
  if (job.background && job.background !== "scene") {
    form.set("background", job.background);
  }
  if (job.cut) {
    form.set("cut", "true");
  }
  if (job.between) {
    form.set("between_first", job.between[0]);
    form.set("between_last", job.between[1]);
  }
  for (const name of job.refmods ?? []) {
    form.append("refmod", name);
  }
  for (const name of job.loras ?? []) {
    form.append("lora", name);
  }
  if (job.control_video) {
    form.set("control_video_url", `job:${job.id}/${job.control_video.file}`);
    form.set("control_strength", String(job.control_video.strength));
  }
  if (job.bgm) {
    form.set("bgm_url", `job:${job.id}/${job.bgm.file}`);
    if (job.bgm.start_secs && job.bgm.start_secs > 0) {
      form.set("bgm_start", String(job.bgm.start_secs));
    }
  }
  if (job.speech) {
    form.set("speech", `job:${job.id}/${job.speech.file}`);
    if (job.speech.start_secs && job.speech.start_secs > 0) {
      form.set("speech_start", String(job.speech.start_secs));
    }
    if (job.speech.text) {
      form.set("speech_text", job.speech.text);
    }
    if (job.speech.character) {
      form.set("speech_character", job.speech.character);
    }
    if (job.speech.voice_id && job.speech.voice_id > 0) {
      form.set("speech_voice_id", String(job.speech.voice_id));
    }
  }
  if (opts.first) {
    form.append("first", opts.first, opts.first.name);
  }
  if (opts.last) {
    form.append("last", opts.last, opts.last.name);
  }
  for (const ref of opts.refs ?? []) {
    form.append("ref", ref, ref.name);
  }
  return form;
}
