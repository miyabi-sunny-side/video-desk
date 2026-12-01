//! `H3 Ripple` frame-edit propagation graph built purely from core ComfyUI `MiniMax` H3 nodes
//! (`LoadVideo`, `GetVideoComponents`, `MiniMaxH3ImageToVideo`, `MiniMaxH3AddGuide`,
//! `LoraLoaderModelOnly`, `SamplerCustomAdvanced`, `VAEDecode`, `CreateVideo`, `SaveVideo`).
//! Nothing here touches files or talks to ComfyUI.
use crate::config::{Choice, Ripple};
use serde_json::{Map, Value, json};

/// Official propagation prompt used by `WepeNerd/H3_Ripple`.
pub const DEFAULT_PROMPT: &str = "Edit propagation: each edited frame shows exactly how that moment of the video should look after the edit. Apply the same changes to every frame of the clip, before, between and after the edited frames, so the edit stays consistent through the whole video. Keep the guide video's motion, timing, camera movement, composition and all unedited content unchanged.";

/// Maximum `MiniMax` H3 window frames processed in one Ripple pass (`17 * 8 + 5 = 141`, ~5.88s).
pub const MAX_RIPPLE_FRAMES: u32 = 141;
/// Preferred window length when windowing a longer (> 5.88s) video (`17 * 7 + 5 = 124`, ~5.17s).
pub const PREFERRED_WINDOW_FRAMES: u32 = 124;
/// Minimum `MiniMax` H3 frame count (`17 * 0 + 5 = 5`).
pub const MIN_RIPPLE_FRAMES: u32 = 5;
/// Maximum edited anchor frames accepted per Ripple retake.
pub const MAX_ANCHORS: usize = 2;

const SAVE: &str = "92";

/// One anchor frame passed to [`graph`] (already uploaded to ComfyUI's `input/`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphAnchor<'a> {
    /// 0-based frame index relative to the Ripple window passed to ComfyUI.
    pub frame_idx: u32,
    /// Uploaded image filename in ComfyUI's `input/`.
    pub image: &'a str,
}

/// Planned window on the source video for a Ripple pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowPlan {
    /// 0-based start frame in the full source video.
    pub start_frame: u32,
    /// Number of frames sent to `MiniMax` H3 (always on the `17k + 5` grid, `5..=141`).
    pub length: u32,
    /// Relative anchor frame indices (`0..length`), in the same order as the input anchors.
    pub relative_anchors: Vec<u32>,
    /// True when the source video must be trimmed before ComfyUI and spliced back afterwards.
    pub needs_splice: bool,
}

/// Largest valid `MiniMax` H3 length (`17k + 5`) `<= frames`, capped at [`MAX_RIPPLE_FRAMES`].
#[must_use]
pub const fn snap_h3_frames_down(frames: u32) -> Option<u32> {
    if frames < MIN_RIPPLE_FRAMES {
        return None;
    }
    let capped = if frames > MAX_RIPPLE_FRAMES {
        MAX_RIPPLE_FRAMES
    } else {
        frames
    };
    Some(MIN_RIPPLE_FRAMES + 17 * ((capped - MIN_RIPPLE_FRAMES) / 17))
}

/// Plans the `MiniMax` H3 window (`start_frame`, `length`) and relative anchor indices for a
/// source video of `total_frames` with 1..=2 edited `anchor_frames`.
pub fn plan_window(total_frames: u32, anchor_frames: &[u32]) -> Result<WindowPlan, String> {
    if anchor_frames.is_empty() || anchor_frames.len() > MAX_ANCHORS {
        return Err(format!("give 1 to {MAX_ANCHORS} edited anchor frames"));
    }
    let Some(max_len) = snap_h3_frames_down(total_frames) else {
        return Err(format!(
            "source video has only {total_frames} frames (H3 Ripple needs at least {MIN_RIPPLE_FRAMES})"
        ));
    };
    let clamped: Vec<u32> = anchor_frames
        .iter()
        .map(|&f| f.min(total_frames.saturating_sub(1)))
        .collect();
    let min_a = *clamped.iter().min().unwrap_or(&0);
    let max_a = *clamped.iter().max().unwrap_or(&0);
    let span = max_a - min_a + 1;
    if span > max_len {
        return Err(format!(
            "anchor frames are {} frames apart; keep them within {} frames (~{:.1}s)",
            max_a - min_a,
            max_len - 1,
            f64::from(max_len - 1) / f64::from(crate::shot::FPS)
        ));
    }

    if total_frames <= MAX_RIPPLE_FRAMES {
        let start_frame = if max_a < max_len {
            0
        } else {
            (max_a + 1 - max_len).min(total_frames - max_len)
        };
        let relative = clamped.iter().map(|&f| f - start_frame).collect();
        return Ok(WindowPlan {
            start_frame,
            length: max_len,
            relative_anchors: relative,
            needs_splice: start_frame > 0 || max_len < total_frames,
        });
    }

    // Long (> 5.88s) video: prefer 124f (~5.17s) centered on the anchors, expanding to 141f if
    // the two anchors span more than 124 frames.
    let length = if span <= PREFERRED_WINDOW_FRAMES {
        PREFERRED_WINDOW_FRAMES
    } else {
        MAX_RIPPLE_FRAMES
    };
    let mid = u32::midpoint(min_a, max_a);
    let ideal_start = mid.saturating_sub(length / 2);
    let lo = (max_a + 1).saturating_sub(length);
    let hi = min_a.min(total_frames - length);
    let start_frame = ideal_start.clamp(lo, hi);
    let relative = clamped.iter().map(|&f| f - start_frame).collect();
    Ok(WindowPlan {
        start_frame,
        length,
        relative_anchors: relative,
        needs_splice: true,
    })
}

/// ComfyUI `input/` upload filename for the source video of Ripple take `n` of job `id`.
#[must_use]
pub fn video_upload_name(id: &str, n: u32) -> String {
    format!("vd-rip-{}.mp4", crate::job::stem(id, n))
}

/// Effective UNET filename used for a Ripple run (dedicated `ripple.unet` if configured, else
/// the fallback model's UNET).
#[must_use]
pub fn effective_unet<'a>(ripple: &'a Ripple, fallback: &'a Choice) -> &'a str {
    ripple.unet.as_deref().unwrap_or(&fallback.unet)
}

/// Parameters for building one ComfyUI H3 Ripple workflow graph.
pub struct GraphParams<'a> {
    pub ripple: &'a Ripple,
    pub fallback_model: &'a Choice,
    pub text_encoder: &'a str,
    pub video_vae: &'a str,
    pub source_video: &'a str,
    pub anchors: &'a [GraphAnchor<'a>],
    pub width: u32,
    pub height: u32,
    pub length_frames: u32,
    pub seed: u64,
    pub prefix: &'a str,
}

fn link(node: &str, slot: u32) -> Value {
    json!([node, slot])
}

fn node(graph: &mut Map<String, Value>, id: &str, class: &str, inputs: Value) {
    let mut entry = Map::new();
    entry.insert("class_type".into(), class.into());
    entry.insert("inputs".into(), inputs);
    graph.insert(id.into(), Value::Object(entry));
}

fn add_loaders(g: &mut Map<String, Value>, params: &GraphParams<'_>) -> Value {
    let unet_name = effective_unet(params.ripple, params.fallback_model);
    let is_gguf = std::path::Path::new(unet_name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("gguf"));
    if is_gguf {
        node(g, "1", "UnetLoaderGGUF", json!({"unet_name": unet_name}));
    } else {
        node(
            g,
            "1",
            "UNETLoader",
            json!({"unet_name": unet_name, "weight_dtype": "default"}),
        );
    }

    let mut model = link("1", 0);
    if let Some(pika) = &params.ripple.pika_lora {
        node(
            g,
            "2",
            "LoraLoaderModelOnly",
            json!({
                "model": model,
                "lora_name": pika,
                "strength_model": params.ripple.pika_strength,
            }),
        );
        model = link("2", 0);
    }
    node(
        g,
        "3",
        "LoraLoaderModelOnly",
        json!({
            "model": model,
            "lora_name": params.ripple.lora,
            "strength_model": params.ripple.strength,
        }),
    );
    node(
        g,
        "4",
        "CLIPLoader",
        json!({
            "clip_name": params.text_encoder,
            "type": "minimax",
            "device": "default",
        }),
    );
    node(g, "5", "VAELoader", json!({"vae_name": params.video_vae}));
    node(g, "6", "LoadVideo", json!({"file": params.source_video}));
    node(g, "7", "GetVideoComponents", json!({"video": link("6", 0)}));
    link("3", 0)
}

fn add_guides(g: &mut Map<String, Value>, params: &GraphParams<'_>) -> Value {
    let width = crate::upscale::snap_32(f64::from(params.width));
    let height = crate::upscale::snap_32(f64::from(params.height));
    node(
        g,
        "8",
        "MiniMaxH3ImageToVideo",
        json!({
            "clip": link("4", 0),
            "vae": link("5", 0),
            "prompt": DEFAULT_PROMPT,
            "width": width,
            "height": height,
            "length": params.length_frames,
        }),
    );
    // Anchor 0: entire source video clip at frame 0 (H3 Ripple guide video contract v2).
    node(
        g,
        "9",
        "MiniMaxH3AddGuide",
        json!({
            "positive": link("8", 0),
            "latent": link("8", 1),
            "frame_idx": 0,
            "vae": link("5", 0),
            "image": link("7", 0),
        }),
    );
    let mut cond = link("9", 0);
    for (idx, anchor) in params.anchors.iter().enumerate() {
        let load_id = format!("anchor_img_{}", idx + 1);
        let guide_id = format!("anchor_guide_{}", idx + 1);
        node(g, &load_id, "LoadImage", json!({"image": anchor.image}));
        node(
            g,
            &guide_id,
            "MiniMaxH3AddGuide",
            json!({
                "positive": cond,
                "latent": link("8", 1),
                "frame_idx": anchor.frame_idx,
                "vae": link("5", 0),
                "image": link(&load_id, 0),
            }),
        );
        cond = link(&guide_id, 0);
    }
    cond
}

fn add_sampler_and_save(
    g: &mut Map<String, Value>,
    params: &GraphParams<'_>,
    model: &Value,
    cond: &Value,
) {
    let has_pika = params.ripple.pika_lora.is_some();
    let steps = params.ripple.steps.unwrap_or(if has_pika {
        6
    } else {
        params.fallback_model.steps
    });
    let sampler = params.ripple.sampler.as_deref().unwrap_or(if has_pika {
        "lcm"
    } else {
        &params.fallback_model.sampler
    });
    let scheduler = params.ripple.scheduler.as_deref().unwrap_or(if has_pika {
        "simple"
    } else {
        &params.fallback_model.scheduler
    });
    node(g, "10", "RandomNoise", json!({"noise_seed": params.seed}));
    node(g, "11", "KSamplerSelect", json!({"sampler_name": sampler}));
    node(
        g,
        "12",
        "BasicScheduler",
        json!({
            "model": model,
            "scheduler": scheduler,
            "steps": steps,
            "denoise": 1.0,
        }),
    );
    node(
        g,
        "13",
        "BasicGuider",
        json!({"model": model, "conditioning": cond}),
    );
    node(
        g,
        "14",
        "SamplerCustomAdvanced",
        json!({
            "noise": link("10", 0),
            "guider": link("13", 0),
            "sampler": link("11", 0),
            "sigmas": link("12", 0),
            "latent_image": link("8", 1),
        }),
    );
    node(
        g,
        "15",
        "VAEDecode",
        json!({"samples": link("14", 0), "vae": link("5", 0)}),
    );
    node(
        g,
        "16",
        "CreateVideo",
        json!({
            "images": link("15", 0),
            "audio": link("7", 1),
            "fps": link("7", 2),
            "bit_depth": link("7", 3),
            "color_space": link("7", 4),
        }),
    );
    node(
        g,
        SAVE,
        "SaveVideo",
        json!({
            "video": link("16", 0),
            "filename_prefix": params.prefix,
            "format": "auto",
            "format.codec": "auto",
        }),
    );
}

/// Builds the ComfyUI `/prompt` graph for one H3 Ripple pass using only core ComfyUI nodes.
#[must_use]
pub fn graph(params: &GraphParams<'_>) -> Value {
    let mut g = Map::new();
    let model = add_loaders(&mut g, params);
    let cond = add_guides(&mut g, params);
    add_sampler_and_save(&mut g, params, &model, &cond);
    Value::Object(g)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_choice() -> Choice {
        Choice {
            name: "Tri-PRISM".into(),
            unet: "triprism.safetensors".into(),
            steps: 8,
            sampler: "euler".into(),
            scheduler: "simple".into(),
            volume_db: -6,
        }
    }

    #[test]
    fn snap_h3_frames_down_follows_17k_plus_5_grid() {
        assert_eq!(snap_h3_frames_down(4), None);
        assert_eq!(snap_h3_frames_down(5), Some(5));
        assert_eq!(snap_h3_frames_down(22), Some(22));
        assert_eq!(snap_h3_frames_down(73), Some(73));
        assert_eq!(snap_h3_frames_down(107), Some(107));
        assert_eq!(snap_h3_frames_down(124), Some(124));
        assert_eq!(snap_h3_frames_down(120), Some(107));
        assert_eq!(snap_h3_frames_down(141), Some(141));
        assert_eq!(snap_h3_frames_down(300), Some(141));
    }

    #[test]
    fn plan_window_keeps_short_h3_clips_whole_and_centers_long_videos() {
        // Standard 5s (124f) clip: whole video, no splice needed
        let whole = plan_window(124, &[50]).expect("short whole");
        assert_eq!(
            whole,
            WindowPlan {
                start_frame: 0,
                length: 124,
                relative_anchors: vec![50],
                needs_splice: false,
            }
        );

        // Long 15s (328f) video with anchor at 200f: centered 124f window
        let long = plan_window(328, &[200]).expect("long single");
        assert_eq!(long.length, 124);
        assert_eq!(long.start_frame, 138);
        assert_eq!(long.relative_anchors, vec![62]);
        assert!(long.needs_splice);

        // Two anchors spanning 130f (> 124f, <= 141f) expand window to 141f
        let wide = plan_window(328, &[100, 229]).expect("long wide");
        assert_eq!(wide.length, 141);
        assert!(wide.relative_anchors[0] < 141 && wide.relative_anchors[1] < 141);
        assert_eq!(wide.relative_anchors[1] - wide.relative_anchors[0], 129);
        assert!(wide.needs_splice);

        // Anchors > 140f apart are rejected clearly
        assert!(plan_window(328, &[10, 200]).is_err());
        assert!(plan_window(124, &[]).is_err());
        assert!(plan_window(124, &[1, 2, 3]).is_err());
    }

    #[test]
    fn graph_wires_gguf_pika_flex_and_core_add_guide_nodes() {
        let cfg = Ripple {
            lora: "H3/minimax_H3_Ripple-v1.safetensors".into(),
            unet: Some("minimax_h3_fl2va_pruned_fp8_Q4_0.gguf".into()),
            pika_lora: Some("H3/pika_h3_flex_fl2va_v1_bf16.safetensors".into()),
            strength: 1.0,
            pika_strength: 1.0,
            steps: Some(6),
            sampler: Some("lcm".into()),
            scheduler: Some("simple".into()),
        };
        let g = graph(&GraphParams {
            ripple: &cfg,
            fallback_model: &sample_choice(),
            text_encoder: "qwen3vl.safetensors",
            video_vae: "video_vae.safetensors",
            source_video: "vd-rip-j1.mp4",
            anchors: &[
                GraphAnchor {
                    frame_idx: 20,
                    image: "a1.png",
                },
                GraphAnchor {
                    frame_idx: 80,
                    image: "a2.png",
                },
            ],
            width: 832,
            height: 480,
            length_frames: 107,
            seed: 42,
            prefix: "tmp/j1",
        });

        assert_eq!(g["1"]["class_type"], "UnetLoaderGGUF");
        assert_eq!(g["2"]["class_type"], "LoraLoaderModelOnly");
        assert_eq!(
            g["2"]["inputs"]["lora_name"],
            "H3/pika_h3_flex_fl2va_v1_bf16.safetensors"
        );
        assert_eq!(g["3"]["class_type"], "LoraLoaderModelOnly");
        assert_eq!(
            g["3"]["inputs"]["lora_name"],
            "H3/minimax_H3_Ripple-v1.safetensors"
        );
        assert_eq!(g["9"]["class_type"], "MiniMaxH3AddGuide");
        assert_eq!(g["9"]["inputs"]["frame_idx"], 0);
        assert_eq!(g["anchor_guide_1"]["inputs"]["frame_idx"], 20);
        assert_eq!(g["anchor_guide_2"]["inputs"]["frame_idx"], 80);
        assert_eq!(g["11"]["inputs"]["sampler_name"], "lcm");
        assert_eq!(g["12"]["inputs"]["steps"], 6);
        assert_eq!(g["92"]["class_type"], "SaveVideo");
    }

    #[test]
    fn graph_falls_back_to_source_model_without_pika_lora() {
        let cfg = Ripple {
            lora: "H3/minimax_H3_Ripple-v1.safetensors".into(),
            unet: None,
            pika_lora: None,
            strength: 1.0,
            pika_strength: 1.0,
            steps: None,
            sampler: None,
            scheduler: None,
        };
        let g = graph(&GraphParams {
            ripple: &cfg,
            fallback_model: &sample_choice(),
            text_encoder: "qwen3vl.safetensors",
            video_vae: "video_vae.safetensors",
            source_video: "vd-rip-j1.mp4",
            anchors: &[GraphAnchor {
                frame_idx: 50,
                image: "a1.png",
            }],
            width: 864,
            height: 480,
            length_frames: 124,
            seed: 99,
            prefix: "tmp/j2",
        });

        assert_eq!(g["1"]["class_type"], "UNETLoader");
        assert_eq!(g["1"]["inputs"]["unet_name"], "triprism.safetensors");
        assert!(g.get("2").is_none());
        assert_eq!(g["3"]["inputs"]["model"], json!(["1", 0]));
        assert_eq!(g["11"]["inputs"]["sampler_name"], "euler");
        assert_eq!(g["12"]["inputs"]["steps"], 8);
    }
}
