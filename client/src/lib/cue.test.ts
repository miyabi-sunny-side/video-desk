import { describe, expect, it } from "vitest";

import type { Job, Take } from "./api";
import {
  applyCuesToJobPrompts,
  buildCueContext,
  buildDirectedInstruction,
  directedOrderForm,
  formatCueClock,
  formatCueLocation,
  mapTimeToClip,
  spliceCueIntoPrompt,
} from "./cue";

describe("mapTimeToClip", () => {
  it("maps single-clip timestamps within totalSeconds", () => {
    expect(mapTimeToClip(2.36, 5, 1, false)).toEqual({
      clipIndex: 0,
      localSecs: 2.4,
      clipStartSecs: 0,
      clipEndSecs: 5,
      clipCount: 1,
    });
    expect(mapTimeToClip(-1, 5, 1, false).localSecs).toBe(0);
    expect(mapTimeToClip(9.2, 5, 1, false).localSecs).toBe(5);
  });

  it("maps chained H3-Motion-Context timestamps to exact clip index and local window", () => {
    // Clip 0: frames [0..124) = 0..5.17s -> local [0.0..5.9s]
    const c0 = mapTimeToClip(3.0, 15, 4, false);
    expect(c0.clipIndex).toBe(0);
    expect(c0.localSecs).toBe(3.0);
    expect(formatCueLocation(c0, 3.0)).toBe("3.0 秒（クリップ 1 / 3s）");

    // Clip 1: frames [124..226) = 5.17..9.42s -> local [0.9..5.2s]
    const c1 = mapTimeToClip(6.0, 15, 4, false);
    expect(c1.clipIndex).toBe(1);
    // frame 144 - 124 = 20 -> 22 + 20 = 42 frames / 24 = 1.75 -> 1.8s
    expect(c1.localSecs).toBe(1.8);

    // Clip 2: frames [226..328) = 9.42..13.67s -> 12.4s = frame 298 -> offset 72 -> local 94/24 = 3.9s
    const c2 = mapTimeToClip(12.4, 15, 4, false);
    expect(c2.clipIndex).toBe(2);
    expect(c2.localSecs).toBe(3.9);
    expect(formatCueLocation(c2, 12.4)).toBe("12.4 秒（クリップ 3 / 3.9s）");

    // Past end clamps to last clip
    const last = mapTimeToClip(25.0, 15, 4, false);
    expect(last.clipIndex).toBe(3);
    expect(last.localSecs).toBeLessThanOrEqual(5.9);
    expect(last.localSecs).toBeGreaterThanOrEqual(0.9);
  });
});

describe("spliceCueIntoPrompt", () => {
  const standard = [
    "Anime girl standing on a bright stage.",
    "",
    "Timeline:",
    "- [0.9s-5.9s] She dances energetically across the stage.",
    "",
    "Style & Constraints:",
    "- Camera: One continuous shot with a static camera.",
    "- Audio: Crisp footsteps. No speech.",
    "",
    "non_diegetic_music: N/A",
  ].join("\n");

  it("splits a long span at the paused timestamp and appends the cue to the second half", () => {
    const out = spliceCueIntoPrompt(
      standard,
      3.9,
      "She smiles brightly and winks at the camera",
    );
    expect(out).toContain(
      [
        "Timeline:",
        "- [0.9s-3.9s] She dances energetically across the stage.",
        "- [3.9s-5.9s] She dances energetically across the stage. She smiles brightly and winks at the camera.",
      ].join("\n"),
    );
    // Non-speech cue keeps No speech intact
    expect(out).toContain("- Audio: Crisp footsteps. No speech.");
  });

  it("appends directly when cue is near the start of a span without creating a tiny sliver", () => {
    const out = spliceCueIntoPrompt(standard, 1.1, "She raises both hands.");
    expect(out).toContain(
      "- [0.9s-5.9s] She dances energetically across the stage. She raises both hands.",
    );
    expect(out).not.toContain("[0.9s-1.1s]");
  });

  it("gives the cue breathing room when paused right at the end of a long span", () => {
    const out = spliceCueIntoPrompt(standard, 5.8, "She bows politely.");
    expect(out).toContain(
      [
        "- [0.9s-5.1s] She dances energetically across the stage.",
        "- [5.1s-5.9s] She dances energetically across the stage. She bows politely.",
      ].join("\n"),
    );
  });

  it("removes No speech when the cue introduces quoted dialogue", () => {
    const out = spliceCueIntoPrompt(
      standard,
      3.5,
      'She looks at the camera and says "ありがとう！"',
    );
    expect(out).toContain('She looks at the camera and says "ありがとう！"');
    expect(out).toContain(
      "- Audio: Crisp footsteps.\n\nnon_diegetic_music: N/A",
    );
    expect(out).not.toContain("No speech.");
  });

  it("falls back cleanly for freeform raw prompts without a Timeline header", () => {
    const raw =
      "A sunny cafe with an orange tabby cat sitting by the window.\n\nnon_diegetic_music: N/A";
    const out = spliceCueIntoPrompt(raw, 2.5, "The cat blinks slowly.");
    expect(out).toBe(
      [
        "A sunny cafe with an orange tabby cat sitting by the window.",
        "",
        "Timeline:",
        "- [2.5s] The cat blinks slowly.",
        "",
        "non_diegetic_music: N/A",
      ].join("\n"),
    );
  });

  it("splices cues into official MiniMax H3 base-en and ref-en prompts before overall_soundscape", () => {
    const base = [
      "For the target video, at 0.00 seconds into the target video, <Picture 1> (from [Shot 1]) is fully referenced.",
      "",
      "integrated_multimodal_description: [Shot 1] Anime style. A girl stands on a stage. The camera holds a static shot. She dances energetically.",
      "",
      "overall_soundscape: Crisp footsteps. No speech.",
      "",
      "non_diegetic_music: N/A",
    ].join("\n");
    const out = spliceCueIntoPrompt(
      base,
      2.4,
      "She (S1) smiles and says: <d>[Japanese] ありがとう！</d>",
    );
    expect(out).toContain(
      "She dances energetically. At 2.4s, She (S1) smiles and says: <d>[Japanese] ありがとう！</d>\n\noverall_soundscape: Crisp footsteps.\n\nnon_diegetic_music: N/A",
    );
    expect(out).not.toContain("Timeline:");
    expect(out).not.toContain("No speech.");

    const refPrompt = [
      "subject_definitions:",
      "<Subject 1> is the girl in <Picture 1>.",
      "",
      "detailed_description:",
      "Anime style.",
      "[Shot 1] <Subject 1> stands on a stage.",
      "",
      "overall_soundscape: Quiet room tone.",
      "",
      "non_diegetic_music: N/A",
    ].join("\n");
    const refOut = spliceCueIntoPrompt(
      refPrompt,
      3.0,
      "She waves to the camera.",
    );
    expect(refOut).toContain(
      "[Shot 1] <Subject 1> stands on a stage. At 3s, She waves to the camera.\n\noverall_soundscape: Quiet room tone.",
    );
    expect(buildCueContext(base)).toContain(
      "integrated_multimodal_description:",
    );
    expect(buildCueContext(base)).not.toContain("overall_soundscape:");
  });
});

describe("applyCuesToJobPrompts & helpers", () => {
  it("applies multiple cues across clips in chronological order", () => {
    const clip0 =
      "Scene 0.\n\nTimeline:\n- [0s-5.9s] She enters the room.\n\nnon_diegetic_music: N/A";
    const clip1 =
      "Scene 1.\n\nTimeline:\n- [0.9s-5.9s] She walks forward.\n\nnon_diegetic_music: N/A";
    const clip2 =
      "Scene 2.\n\nTimeline:\n- [0.9s-5.9s] She spins around.\n\nnon_diegetic_music: N/A";
    const res = applyCuesToJobPrompts(
      [clip0, clip1, clip2],
      [
        { timeSecs: 12.0, englishCue: "She smiles brightly." },
        { timeSecs: 2.0, englishCue: "She waves her right hand." },
      ],
      15,
      false,
    );
    expect(res.affectedClips).toEqual([0, 2]);
    expect(res.prompts[0]).toContain("[2s-5.9s]");
    expect(res.prompts[0]).toContain("She waves her right hand.");
    expect(res.prompts[1]).toBe(clip1);
    expect(res.prompts[2]).toContain("She smiles brightly.");
  });

  it("extracts scene context before Timeline and builds concise Japanese retake instruction", () => {
    expect(formatCueClock(3.0)).toBe("3s");
    expect(formatCueClock(3.9)).toBe("3.9s");
    expect(
      buildCueContext(
        "Anime girl in white hoodie.\n\nTimeline:\n- [0s-3s] She waves.",
      ),
    ).toBe("Anime girl in white hoodie.");
    expect(
      buildDirectedInstruction("踊る少女", "明るいステージ", [
        { timeSecs: 12.4, text: "カメラを見て微笑む" },
      ]),
    ).toBe("踊る少女\n[12.4秒 演技指導] カメラを見て微笑む");
  });

  it("builds a complete retake FormData preserving seed, prompts, control_video, bgm, refmods, and quality", () => {
    const take: Take = {
      n: 2,
      seed: 123456,
      phase: "done",
      phase_since_unix: 1000,
      waiting_for: [],
      failure: null,
      video: "video.mp4",
      took: { writing: 5, waiting: 0, swapping: null, generating: 40 },
      model: {
        name: "Tri-PRISM",
        unet: "tri.safetensors",
        steps: 8,
        sampler: "euler",
        scheduler: "simple",
      },
      image_model: null,
      sample_steps: 2,
      megapixels: 0.4,
      ref_image_size: "max",
    };
    const job: Job = {
      id: "j-dance",
      created_unix: 1000,
      instruction: "ステージで踊る",
      setting: "明るい照明",
      raw: false,
      seconds: 15,
      shape: "wide",
      background: "green",
      seed: 123456,
      pictures: { first: null, last: null, base: null, refs: [] },
      phase: "done",
      phase_since_unix: 1000,
      waiting_for: [],
      failure: null,
      prompt: "Clip 1",
      clip_prompts: ["Clip 1", "Clip 2", "Clip 3"],
      wording: "written",
      video: "video.mp4",
      took: take.took,
      label: "moca",
      model: take.model,
      kind: "video",
      image_model: null,
      takes: [take],
      chosen: null,
      using: 2,
      take: 2,
      last_take: 2,
      refmods: ["moca_v1"],
      loras: ["360° 回転 LoRA"],
      control_video: {
        file: "control.mp4",
        frames: 328,
        seconds: 15,
        width: 864,
        height: 480,
        strength: 1.2,
      },
      bgm: { file: "bgm.mp3", start_secs: 4.5 },
      speech: {
        file: "speech.wav",
        text: "おはよう！",
        character: "あかり",
        voice_id: 3,
        duration_secs: 3.2,
        start_secs: 0.4,
      },
      cut: true,
      between: ["kf-a", "kf-b"],
    };
    const form = directedOrderForm(
      job,
      take,
      [{ timeSecs: 12.4, text: "微笑む" }],
      ["Clip 1", "Clip 2", "Clip 3 updated"],
      { keepSeed: true, label: "moca" },
    );
    expect(form.get("kind")).toBe("video");
    expect(form.get("label")).toBe("moca");
    expect(form.get("seconds")).toBe("15");
    expect(form.get("seed")).toBe("123456");
    expect(form.get("model")).toBe("Tri-PRISM");
    expect(form.get("steps")).toBe("2");
    expect(form.get("megapixels")).toBe("0.4");
    expect(form.get("ref_image_size")).toBe("max");
    expect(form.get("background")).toBe("green");
    expect(form.get("cut")).toBe("true");
    expect(form.get("between_first")).toBe("kf-a");
    expect(form.get("between_last")).toBe("kf-b");
    expect(form.getAll("clip_prompt")).toEqual([
      "Clip 1",
      "Clip 2",
      "Clip 3 updated",
    ]);
    expect(form.get("prompt")).toBeNull();
    expect(form.getAll("refmod")).toEqual(["moca_v1"]);
    expect(form.getAll("lora")).toEqual(["360° 回転 LoRA"]);
    expect(form.get("control_video_url")).toBe("job:j-dance/control.mp4");
    expect(form.get("control_strength")).toBe("1.2");
    expect(form.get("bgm_url")).toBe("job:j-dance/bgm.mp3");
    expect(form.get("bgm_start")).toBe("4.5");
    expect(form.get("speech")).toBe("job:j-dance/speech.wav");
    expect(form.get("speech_start")).toBe("0.4");
    expect(form.get("speech_text")).toBe("おはよう！");
    expect(form.get("speech_character")).toBe("あかり");
    expect(form.get("speech_voice_id")).toBe("3");
  });
});
