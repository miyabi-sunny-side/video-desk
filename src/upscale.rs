//! Upscaling a video with `SeedVR2` in ComfyUI: the graph of nodes, wired as verified on
//! ComfyUI's native `SeedVR2` nodes. Nothing here touches a file or talks to ComfyUI.
//!
//! Long high-resolution clips are split in pixel space (`ImageFromBatch` + `BatchImagesNode`)
//! instead of latent space (`SeedVR2TemporalChunk`): slicing a causally encoded 3D VAE latent
//! mid-stream introduces heavy motion ghosting across chunk boundaries, whereas pixel-space
//! segments each start from a clean frame 0 and stay within 16 GB VRAM.
use crate::config::{ResolvedUpscale, Upscale};
use serde_json::{Map, Value, json};

/// The node ids of the graph, matching `SaveVideo` `"92"` of [`crate::shot`].
const LOAD: &str = "1";
const COMPONENTS: &str = "2";
const RESIZE: &str = "3";
const PREPROCESS: &str = "4";
const VAE: &str = "5";
const ENCODE: &str = "6";
const UNET: &str = "8";
const COND: &str = "9";
const SAMPLE: &str = "10";
const DECODE: &str = "12";
const POST: &str = "13";
const CREATE: &str = "14";
const BATCH: &str = "batch";
const MODEL_LOADER: &str = "3";
const MODEL_UPSCALE: &str = "4";
const MODEL_RESIZE: &str = "5";
const RELAY_COND: &str = "9";
const RELAY_SAMPLE: &str = "10";
const RELAY_DECODE: &str = "12";
const RELAY_RESIZE: &str = "13";
const H3_LATENT_LOADER: &str = "3";
const H3_LATENT_UPSCALE: &str = "4";
const SAVE: &str = "92";

/// Geometry of the video being upscaled, used for VRAM segment sizing (`SeedVR2`) and
/// 32-pixel-aligned target dimensions (`MiniMaxH3LatentUpscaleWithModel`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoSpec {
    pub width: u32,
    pub height: u32,
    pub total_frames: u32,
    pub target_mp: f64,
}

/// Snaps a pixel dimension to the nearest even integer within `2..=16384` so `SaveVideo`
/// (`libx264` `yuv420p`) never receives odd frame dimensions after fractional rescaling.
#[must_use]
pub fn snap_even(px: f64) -> u32 {
    if !px.is_finite() || px <= 0.0 {
        return 2;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let snapped = ((px / 2.0).round() * 2.0).clamp(2.0, 16384.0) as u32;
    snapped
}

/// Snaps a pixel dimension to the nearest multiple of 32 within `MiniMaxH3LatentUpscaleWithModel`'s
/// valid `32..=16384` range.
#[must_use]
pub fn snap_32(px: f64) -> u32 {
    if !px.is_finite() || px <= 0.0 {
        return 32;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let snapped = ((px / 32.0).round() * 32.0).clamp(32.0, 16384.0) as u32;
    snapped
}

/// Fallback `(width, height)` derived from a job's declared shape and megapixels when `ffprobe`
/// dimensions are unavailable.
#[must_use]
pub fn fallback_size(shape: crate::shot::Shape, megapixels: f64) -> (u32, u32) {
    let area = (megapixels.max(0.05)) * 1_000_000.0;
    match shape {
        crate::shot::Shape::Wide => {
            let h = (area * 9.0 / 16.0).sqrt();
            (snap_32(h * 16.0 / 9.0), snap_32(h))
        }
        crate::shot::Shape::Tall => {
            let w = (area * 9.0 / 16.0).sqrt();
            (snap_32(w), snap_32(w * 16.0 / 9.0))
        }
        crate::shot::Shape::Square => {
            let side = snap_32(area.sqrt());
            (side, side)
        }
    }
}

/// Maximum `target_megapixels * segment_frames` processed in a single unsplit `SeedVR2` pass,
/// sized from live RTX 5060 Ti 16 GB measurements with `SeedVR2 7B Int8` (97 frames at 1.66 MP
/// peaked at 15.7 GiB; 73 frames keeps ~2 GiB headroom).
const MAX_SEGMENT_MP_FRAMES: f64 = 125.0;
/// Shortest allowed pixel segment on the `4n + 1` grid (17 frames = 5 latent frames).
const MIN_SEGMENT_FRAMES: u32 = 17;

fn link(node: &str, slot: u32) -> Value {
    json!([node, slot])
}

fn node(graph: &mut Map<String, Value>, id: &str, class: &str, inputs: Value) {
    let mut entry = Map::new();
    entry.insert("class_type".into(), class.into());
    entry.insert("inputs".into(), inputs);
    graph.insert(id.into(), Value::Object(entry));
}

/// The name a source video of take `n` of job `id` is uploaded to ComfyUI under.
#[must_use]
pub fn upload_name(id: &str, n: u32) -> String {
    format!("vd-up-{}.mp4", crate::job::stem(id, n))
}

/// Scale multiplier that brings a video of `source_mp` megapixels to `target_mp` megapixels,
/// clamped to `[1.0, 4.0]` and rounded to 3 decimal places for reproducible graphs.
#[must_use]
pub fn multiplier_for(source_mp: f64, target_mp: f64) -> f64 {
    if !source_mp.is_finite() || source_mp <= 0.0 || !target_mp.is_finite() || target_mp <= 0.0 {
        return 1.0;
    }
    let raw = (target_mp / source_mp).sqrt().clamp(1.0, 4.0);
    (raw * 1000.0).round() / 1000.0
}

/// Largest `4n + 1` pixel-frame segment that stays within the `SeedVR2` VRAM budget for an
/// output frame of `target_mp` megapixels.
#[must_use]
pub fn segment_frames_for(target_mp: f64) -> u32 {
    if !target_mp.is_finite() || target_mp <= 0.0 {
        return 97;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let raw = (MAX_SEGMENT_MP_FRAMES / target_mp).floor().max(0.0) as u32;
    if raw <= MIN_SEGMENT_FRAMES {
        return MIN_SEGMENT_FRAMES;
    }
    ((raw - 1) / 4) * 4 + 1
}

/// Splits `total_frames` into balanced contiguous `(start, length)` pixel-space segments, each at
/// most [`segment_frames_for`]`(target_mp)` frames long and snapped onto the `4n + 1` grid to
/// avoid runt tail segments. Returns a single `(0, total_frames)` entry when the whole video fits
/// in one unsplit pass.
#[must_use]
pub fn pixel_segments(total_frames: u32, target_mp: f64) -> Vec<(u32, u32)> {
    let limit = segment_frames_for(target_mp);
    if total_frames == 0 || total_frames <= limit {
        return vec![(0, total_frames)];
    }
    let count = total_frames.div_ceil(limit);
    let ideal = total_frames.div_ceil(count);
    let step = ((ideal.saturating_sub(1).div_ceil(4)) * 4 + 1).min(limit);
    let mut out = Vec::with_capacity(usize::try_from(count).unwrap_or(4));
    let mut start = 0;
    while start < total_frames {
        let len = (total_frames - start).min(step);
        out.push((start, len));
        start += len;
    }
    out
}

/// Node ids for one pixel-space `SeedVR2` pass (either the unsplit pipeline or segment `i`).
struct PassIds {
    resize: String,
    preprocess: String,
    encode: String,
    cond: String,
    sample: String,
    decode: String,
    post: String,
}

impl PassIds {
    fn single() -> Self {
        Self {
            resize: RESIZE.into(),
            preprocess: PREPROCESS.into(),
            encode: ENCODE.into(),
            cond: COND.into(),
            sample: SAMPLE.into(),
            decode: DECODE.into(),
            post: POST.into(),
        }
    }

    fn segment(index: usize) -> Self {
        Self {
            resize: format!("s{index}_resize"),
            preprocess: format!("s{index}_preprocess"),
            encode: format!("s{index}_encode"),
            cond: format!("s{index}_cond"),
            sample: format!("s{index}_sample"),
            decode: format!("s{index}_decode"),
            post: format!("s{index}_post"),
        }
    }
}

fn add_video_input(g: &mut Map<String, Value>, video: &str) {
    node(g, LOAD, "LoadVideo", json!({"file": video}));
    node(
        g,
        COMPONENTS,
        "GetVideoComponents",
        json!({"video": link(LOAD, 0)}),
    );
}

fn add_seedvr2_loaders(g: &mut Map<String, Value>, unet: &str, vae: &str, video: &str) {
    add_video_input(g, video);
    node(g, VAE, "VAELoader", json!({"vae_name": vae}));
    node(
        g,
        UNET,
        "UNETLoader",
        json!({"unet_name": unet, "weight_dtype": "default"}),
    );
}

#[allow(clippy::too_many_arguments)]
fn add_pass(
    g: &mut Map<String, Value>,
    color_correction: &str,
    scale_method: &str,
    ids: &PassIds,
    images_in: &Value,
    multiplier: f64,
    seed: u64,
) -> Value {
    node(
        g,
        &ids.resize,
        "ResizeImageMaskNode",
        json!({
            "input": images_in,
            "resize_type": "scale by multiplier",
            "resize_type.multiplier": multiplier,
            "scale_method": scale_method,
        }),
    );
    node(
        g,
        &ids.preprocess,
        "SeedVR2Preprocess",
        json!({"resized_images": link(&ids.resize, 0)}),
    );
    node(
        g,
        &ids.encode,
        "VAEEncode",
        json!({"pixels": link(&ids.preprocess, 0), "vae": link(VAE, 0)}),
    );
    node(
        g,
        &ids.cond,
        "SeedVR2Conditioning",
        json!({"model": link(UNET, 0), "vae_conditioning": link(&ids.encode, 0)}),
    );
    node(
        g,
        &ids.sample,
        "KSampler",
        json!({
            "model": link(UNET, 0),
            "positive": link(&ids.cond, 0),
            "negative": link(&ids.cond, 1),
            "latent_image": link(&ids.encode, 0),
            "seed": seed,
            "steps": 1,
            "cfg": 1.0,
            "sampler_name": "euler",
            "scheduler": "simple",
            "denoise": 1.0,
        }),
    );
    node(
        g,
        &ids.decode,
        "VAEDecode",
        json!({"samples": link(&ids.sample, 0), "vae": link(VAE, 0)}),
    );
    node(
        g,
        &ids.post,
        "SeedVR2PostProcessing",
        json!({
            "images": link(&ids.decode, 0),
            "original_resized_images": link(&ids.resize, 0),
            "color_correction_method": color_correction,
        }),
    );
    link(&ids.post, 0)
}

fn add_output(g: &mut Map<String, Value>, images: &Value, prefix: &str) {
    node(
        g,
        CREATE,
        "CreateVideo",
        json!({
            "images": images,
            "audio": link(COMPONENTS, 1),
            "fps": link(COMPONENTS, 2),
            "bit_depth": link(COMPONENTS, 3),
            "color_space": link(COMPONENTS, 4),
        }),
    );
    node(
        g,
        SAVE,
        "SaveVideo",
        json!({
            "video": link(CREATE, 0),
            "filename_prefix": prefix,
            "format": "auto",
            "format.codec": "auto",
        }),
    );
}

/// The graph for `POST /prompt`: upscales `video` (already uploaded to ComfyUI's input
/// directory) with `upscale` using `upscale.multiplier` and `seed`, saving under `prefix`.
#[must_use]
pub fn graph(upscale: &Upscale, video: &str, seed: u64, prefix: &str) -> Value {
    graph_with_multiplier(upscale, video, upscale.multiplier, seed, prefix)
}

/// The unsplit graph for `POST /prompt` with an explicit scale `multiplier`.
#[must_use]
pub fn graph_with_multiplier(
    upscale: &Upscale,
    video: &str,
    multiplier: f64,
    seed: u64,
    prefix: &str,
) -> Value {
    let mut g = Map::new();
    add_seedvr2_loaders(&mut g, &upscale.unet, &upscale.vae, video);
    let images = add_pass(
        &mut g,
        &upscale.color_correction,
        "lanczos",
        &PassIds::single(),
        &link(COMPONENTS, 0),
        multiplier,
        seed,
    );
    add_output(&mut g, &images, prefix);
    Value::Object(g)
}

/// The graph for `POST /prompt`, splitting long high-resolution videos into clean pixel-space
/// segments when `total_frames` exceeds the VRAM budget for `target_mp`.
#[must_use]
pub fn graph_for_video(
    upscale: &Upscale,
    video: &str,
    multiplier: f64,
    total_frames: u32,
    target_mp: f64,
    seed: u64,
    prefix: &str,
) -> Value {
    let resolved = ResolvedUpscale::Seedvr2 {
        unet: upscale.unet.clone(),
        vae: upscale.vae.clone(),
        multiplier: upscale.multiplier,
        color_correction: upscale.color_correction.clone(),
        scale_method: "lanczos".to_owned(),
    };
    graph_for_resolved(
        &resolved,
        video,
        multiplier,
        VideoSpec {
            width: 864,
            height: 480,
            total_frames,
            target_mp,
        },
        seed,
        prefix,
    )
}

fn maybe_rescale(
    g: &mut Map<String, Value>,
    resize_id: &str,
    images: Value,
    spec: VideoSpec,
    multiplier: f64,
    model_scale: f64,
) -> Value {
    if (multiplier - model_scale).abs() > 0.01 && model_scale > 0.0 {
        let width = snap_even(f64::from(spec.width) * multiplier);
        let height = snap_even(f64::from(spec.height) * multiplier);
        node(
            g,
            resize_id,
            "ResizeImageMaskNode",
            json!({
                "input": images,
                "resize_type": "scale dimensions",
                "resize_type.width": width,
                "resize_type.height": height,
                "resize_type.crop": "disabled",
                "scale_method": "lanczos",
            }),
        );
        link(resize_id, 0)
    } else {
        images
    }
}

fn graph_model(
    model: &str,
    model_scale: f64,
    video: &str,
    spec: VideoSpec,
    multiplier: f64,
    prefix: &str,
) -> Value {
    let mut g = Map::new();
    add_video_input(&mut g, video);
    node(
        &mut g,
        MODEL_LOADER,
        "UpscaleModelLoader",
        json!({"model_name": model}),
    );
    node(
        &mut g,
        MODEL_UPSCALE,
        "ImageUpscaleWithModel",
        json!({
            "upscale_model": link(MODEL_LOADER, 0),
            "image": link(COMPONENTS, 0),
        }),
    );
    let out_images = maybe_rescale(
        &mut g,
        MODEL_RESIZE,
        link(MODEL_UPSCALE, 0),
        spec,
        multiplier,
        model_scale,
    );
    add_output(&mut g, &out_images, prefix);
    Value::Object(g)
}

fn graph_relay_vsr(
    unet: &str,
    vae: &str,
    (model_scale, detail): (f64, f64),
    video: &str,
    (spec, multiplier): (VideoSpec, f64),
    seed: u64,
    prefix: &str,
) -> Value {
    let mut g = Map::new();
    add_seedvr2_loaders(&mut g, unet, vae, video);
    node(
        &mut g,
        RELAY_COND,
        "RelayVSRConditioning",
        json!({
            "model": link(UNET, 0),
            "images": link(COMPONENTS, 0),
        }),
    );
    node(
        &mut g,
        RELAY_SAMPLE,
        "KSampler",
        json!({
            "model": link(UNET, 0),
            "positive": link(RELAY_COND, 0),
            "negative": link(RELAY_COND, 0),
            "latent_image": link(RELAY_COND, 1),
            "seed": seed,
            "steps": 1,
            "cfg": 1.0,
            "sampler_name": "euler",
            "scheduler": "simple",
            "denoise": 1.0,
        }),
    );
    node(
        &mut g,
        RELAY_DECODE,
        "VSRDecode",
        json!({
            "vae": link(VAE, 0),
            "samples": link(RELAY_SAMPLE, 0),
            "images": link(COMPONENTS, 0),
            "detail": detail,
        }),
    );
    let out_images = maybe_rescale(
        &mut g,
        RELAY_RESIZE,
        link(RELAY_DECODE, 0),
        spec,
        multiplier,
        model_scale,
    );
    add_output(&mut g, &out_images, prefix);
    Value::Object(g)
}

fn graph_h3_latent(
    model: &str,
    vae: &str,
    video: &str,
    target_size: (u32, u32),
    prefix: &str,
) -> Value {
    let mut g = Map::new();
    add_video_input(&mut g, video);
    node(&mut g, VAE, "VAELoader", json!({"vae_name": vae}));
    node(
        &mut g,
        ENCODE,
        "VAEEncode",
        json!({"pixels": link(COMPONENTS, 0), "vae": link(VAE, 0)}),
    );
    node(
        &mut g,
        H3_LATENT_LOADER,
        "LatentUpscaleModelLoader",
        json!({"model_name": model}),
    );
    node(
        &mut g,
        H3_LATENT_UPSCALE,
        "MiniMaxH3LatentUpscaleWithModel",
        json!({
            "model": link(H3_LATENT_LOADER, 0),
            "samples": link(ENCODE, 0),
            "width": target_size.0,
            "height": target_size.1,
        }),
    );
    node(
        &mut g,
        DECODE,
        "VAEDecode",
        json!({"samples": link(H3_LATENT_UPSCALE, 0), "vae": link(VAE, 0)}),
    );
    add_output(&mut g, &link(DECODE, 0), prefix);
    Value::Object(g)
}

/// Builds the ComfyUI prompt graph for a resolved upscaler (`SeedVR2`, `RelayVSR`, Spandrel
/// `Model`, or `MiniMaxH3LatentUpscaleWithModel`).
#[must_use]
pub fn graph_for_resolved(
    resolved: &ResolvedUpscale,
    video: &str,
    multiplier: f64,
    spec: VideoSpec,
    seed: u64,
    prefix: &str,
) -> Value {
    match resolved {
        ResolvedUpscale::Seedvr2 {
            unet,
            vae,
            color_correction,
            scale_method,
            ..
        } => {
            let segments = pixel_segments(spec.total_frames, spec.target_mp);
            let mut g = Map::new();
            add_seedvr2_loaders(&mut g, unet, vae, video);
            if segments.len() <= 1 {
                let images = add_pass(
                    &mut g,
                    color_correction,
                    scale_method,
                    &PassIds::single(),
                    &link(COMPONENTS, 0),
                    multiplier,
                    seed,
                );
                add_output(&mut g, &images, prefix);
                return Value::Object(g);
            }
            let mut batch_inputs = Map::new();
            for (index, (start, length)) in segments.into_iter().enumerate() {
                let slice_id = format!("s{index}_slice");
                node(
                    &mut g,
                    &slice_id,
                    "ImageFromBatch",
                    json!({
                        "image": link(COMPONENTS, 0),
                        "batch_index": start,
                        "length": length,
                    }),
                );
                let seg_out = add_pass(
                    &mut g,
                    color_correction,
                    scale_method,
                    &PassIds::segment(index),
                    &link(&slice_id, 0),
                    multiplier,
                    seed,
                );
                batch_inputs.insert(format!("images.image{index}"), seg_out);
            }
            node(
                &mut g,
                BATCH,
                "BatchImagesNode",
                Value::Object(batch_inputs),
            );
            add_output(&mut g, &link(BATCH, 0), prefix);
            Value::Object(g)
        }
        ResolvedUpscale::Model {
            model, model_scale, ..
        } => graph_model(model, *model_scale, video, spec, multiplier, prefix),
        ResolvedUpscale::RelayVsr {
            unet,
            vae,
            model_scale,
            detail,
            ..
        } => graph_relay_vsr(
            unet,
            vae,
            (*model_scale, *detail),
            video,
            (spec, multiplier),
            seed,
            prefix,
        ),
        ResolvedUpscale::H3Latent { model, vae, .. } => {
            let target_w = snap_32(f64::from(spec.width) * multiplier);
            let target_h = snap_32(f64::from(spec.height) * multiplier);
            graph_h3_latent(model, vae, video, (target_w, target_h), prefix)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Upscale {
        Upscale {
            unet: "seedvr2_7b_int8_convrot.safetensors".into(),
            draft_unet: Some("seedvr2_3b_int8_convrot.safetensors".into()),
            vae: "seedvr2_ema_vae_fp16.safetensors".into(),
            multiplier: 2.0,
            color_correction: "wavelet".into(),
            temporal_overlap: 0,
            choices: Vec::new(),
            default_rough: None,
            default_cut: None,
        }
    }

    fn assert_all_links_valid(g: &Value) {
        for (id, entry) in g.as_object().expect("graph") {
            for (input, value) in entry["inputs"].as_object().expect("inputs") {
                if let Some([to, _slot]) = value.as_array().map(Vec::as_slice) {
                    let to = to.as_str().expect("node id");
                    assert!(
                        g.get(to).is_some(),
                        "{id}.{input} links to missing node {to}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_seedvr2_graph_wires_every_node_without_latent_chunking_and_carries_audio_fps_color_space()
     {
        let g = graph(&settings(), "vd-up-j1-t2.mp4", 42, "tmp/j1-t2");
        assert_eq!(g[LOAD]["class_type"], "LoadVideo");
        assert_eq!(g[LOAD]["inputs"]["file"], "vd-up-j1-t2.mp4");
        assert_eq!(g[RESIZE]["inputs"]["resize_type.multiplier"], 2.0);
        assert_eq!(g[ENCODE]["class_type"], "VAEEncode");
        assert_eq!(g[ENCODE]["inputs"]["pixels"], json!([PREPROCESS, 0]));
        assert_eq!(g[ENCODE]["inputs"]["vae"], json!([VAE, 0]));
        assert_eq!(
            g[UNET]["inputs"]["unet_name"],
            "seedvr2_7b_int8_convrot.safetensors"
        );
        assert_eq!(
            g[VAE]["inputs"]["vae_name"],
            "seedvr2_ema_vae_fp16.safetensors"
        );
        assert_eq!(g[COND]["inputs"]["model"], json!([UNET, 0]));
        assert_eq!(g[COND]["inputs"]["vae_conditioning"], json!([ENCODE, 0]));
        assert_eq!(g[SAMPLE]["inputs"]["model"], json!([UNET, 0]));
        assert_eq!(g[SAMPLE]["inputs"]["positive"], json!([COND, 0]));
        assert_eq!(g[SAMPLE]["inputs"]["negative"], json!([COND, 1]));
        assert_eq!(g[SAMPLE]["inputs"]["latent_image"], json!([ENCODE, 0]));
        assert_eq!(g[SAMPLE]["inputs"]["seed"], 42);
        assert_eq!(g[SAMPLE]["inputs"]["steps"], 1);
        assert_eq!(g[DECODE]["class_type"], "VAEDecode");
        assert_eq!(g[DECODE]["inputs"]["samples"], json!([SAMPLE, 0]));
        assert_eq!(g[DECODE]["inputs"]["vae"], json!([VAE, 0]));
        assert_eq!(g[POST]["inputs"]["color_correction_method"], "wavelet");
        assert_eq!(g[CREATE]["inputs"]["audio"], json!([COMPONENTS, 1]));
        assert_eq!(g[CREATE]["inputs"]["fps"], json!([COMPONENTS, 2]));
        assert_eq!(g[CREATE]["inputs"]["bit_depth"], json!([COMPONENTS, 3]));
        assert_eq!(g[CREATE]["inputs"]["color_space"], json!([COMPONENTS, 4]));
        assert_eq!(g[SAVE]["class_type"], "SaveVideo");
        assert_eq!(g[SAVE]["inputs"]["filename_prefix"], "tmp/j1-t2");
        assert!(
            g.as_object().expect("graph").values().all(|n| {
                !matches!(
                    n["class_type"].as_str(),
                    Some(
                        "SeedVR2TemporalChunk"
                            | "SeedVR2TemporalMerge"
                            | "VAEEncodeTiled"
                            | "VAEDecodeTiled"
                    )
                )
            }),
            "must never emit latent-chunking or tiled-VAE nodes: {g}"
        );
        assert_all_links_valid(&g);
    }

    #[test]
    fn pixel_segments_split_long_high_res_videos_evenly_on_the_4n_plus_1_grid() {
        assert_eq!(segment_frames_for(1.66), 73);
        assert_eq!(segment_frames_for(1.0), 125);
        assert_eq!(segment_frames_for(4.0), 29);
        assert_eq!(segment_frames_for(20.0), 17);
        // Short videos stay unsplit
        assert_eq!(pixel_segments(22, 1.66), vec![(0, 22)]);
        assert_eq!(pixel_segments(73, 1.66), vec![(0, 73)]);
        assert_eq!(pixel_segments(124, 1.0), vec![(0, 124)]);
        // 5s & 8s at 1.66MP split evenly into balanced segments <= 73 frames
        assert_eq!(pixel_segments(124, 1.66), vec![(0, 65), (65, 59)]);
        assert_eq!(
            pixel_segments(192, 1.66),
            vec![(0, 65), (65, 65), (130, 62)]
        );
        // Edge case just above limit avoids a 1-frame runt tail
        assert_eq!(pixel_segments(74, 1.66), vec![(0, 37), (37, 37)]);
        // 8s at 1.0MP splits into 2 clean segments
        assert_eq!(pixel_segments(192, 1.0), vec![(0, 97), (97, 95)]);
    }

    #[test]
    fn long_videos_build_a_pixel_segmented_graph_joined_with_batch_images() {
        let g = graph_for_video(
            &settings(),
            "vd-up-j1-t2.mp4",
            2.0,
            192,
            1.66,
            77,
            "tmp/j1-t2",
        );
        assert_eq!(g[LOAD]["class_type"], "LoadVideo");
        assert_eq!(
            g[UNET]["inputs"]["unet_name"],
            "seedvr2_7b_int8_convrot.safetensors"
        );
        // Three balanced segments: [0..65), [65..130), [130..192)
        for (i, (start, len)) in [(0, 65), (65, 65), (130, 62)].into_iter().enumerate() {
            let slice = &g[format!("s{i}_slice")];
            assert_eq!(slice["class_type"], "ImageFromBatch");
            assert_eq!(slice["inputs"]["image"], json!([COMPONENTS, 0]));
            assert_eq!(slice["inputs"]["batch_index"], start);
            assert_eq!(slice["inputs"]["length"], len);
            let samp = &g[format!("s{i}_sample")];
            assert_eq!(samp["class_type"], "KSampler");
            assert_eq!(samp["inputs"]["seed"], 77);
            assert_eq!(
                samp["inputs"]["latent_image"],
                json!([format!("s{i}_encode"), 0])
            );
            let post = &g[format!("s{i}_post")];
            assert_eq!(post["inputs"]["color_correction_method"], "wavelet");
        }
        assert_eq!(g["batch"]["class_type"], "BatchImagesNode");
        assert_eq!(g["batch"]["inputs"]["images.image0"], json!(["s0_post", 0]));
        assert_eq!(g["batch"]["inputs"]["images.image1"], json!(["s1_post", 0]));
        assert_eq!(g["batch"]["inputs"]["images.image2"], json!(["s2_post", 0]));
        assert_eq!(g[CREATE]["inputs"]["images"], json!(["batch", 0]));
        assert_eq!(g[CREATE]["inputs"]["audio"], json!([COMPONENTS, 1]));
        assert_eq!(g[CREATE]["inputs"]["color_space"], json!([COMPONENTS, 4]));
        assert_all_links_valid(&g);
    }

    #[test]
    fn uploaded_video_names_come_from_the_take_stem() {
        assert_eq!(
            upload_name("20261128-010000-abcd", 2),
            "vd-up-20261128-010000-abcd-t2.mp4"
        );
        assert_eq!(
            upload_name("20261128-010000-abcd", 1),
            "vd-up-20261128-010000-abcd.mp4"
        );
    }

    #[test]
    fn multiplier_for_scales_megapixels_by_square_root_and_clamps() {
        let close = |got: f64, want: f64| assert!((got - want).abs() < 1e-9, "{got} != {want}");
        close(multiplier_for(0.2, 1.0), 2.236);
        close(multiplier_for(0.1, 1.0), 3.162);
        close(multiplier_for(0.4, 1.0), 1.581);
        close(multiplier_for(1.0, 1.0), 1.0);
        close(multiplier_for(1.2, 1.0), 1.0);
        close(multiplier_for(0.01, 1.0), 4.0);
        close(multiplier_for(0.0, 1.0), 1.0);
        let g = graph_with_multiplier(&settings(), "vd-up-j1-t2.mp4", 2.236, 99, "tmp/j1-t2");
        assert_eq!(g[RESIZE]["inputs"]["resize_type.multiplier"], 2.236);
        assert_eq!(g[SAMPLE]["inputs"]["seed"], 99);
    }

    #[test]
    fn lightweight_model_upscaler_builds_spandrel_graph_and_only_resizes_when_multiplier_differs() {
        let resolved = ResolvedUpscale::Model {
            model: "2xNomosUni_span_multijpg_ldl.safetensors".into(),
            multiplier: 2.0,
            model_scale: 2.0,
        };
        // Exact 2.0x skips extra ResizeImageMaskNode
        let exact = graph_for_resolved(
            &resolved,
            "vd-up-j1-t2.mp4",
            2.0,
            VideoSpec {
                width: 864,
                height: 480,
                total_frames: 192,
                target_mp: 1.66,
            },
            42,
            "tmp/j1-t2",
        );
        assert_eq!(exact[LOAD]["class_type"], "LoadVideo");
        assert_eq!(exact[MODEL_LOADER]["class_type"], "UpscaleModelLoader");
        assert_eq!(
            exact[MODEL_LOADER]["inputs"]["model_name"],
            "2xNomosUni_span_multijpg_ldl.safetensors"
        );
        assert_eq!(exact[MODEL_UPSCALE]["class_type"], "ImageUpscaleWithModel");
        assert_eq!(exact[CREATE]["inputs"]["images"], json!([MODEL_UPSCALE, 0]));
        assert!(exact.get(MODEL_RESIZE).is_none());
        assert_all_links_valid(&exact);

        // Non-2x target (e.g. rough 0.2MP 608x352 -> 1.0MP = 2.236x) appends ResizeImageMaskNode
        // snapped to even dimensions (1360x788, never odd 1359x787) so libx264 yuv420p succeeds.
        assert_eq!(snap_even(608.0 * 2.236), 1360);
        assert_eq!(snap_even(352.0 * 2.236), 788);
        assert_eq!(snap_even(864.0 * 1.581), 1366);
        assert_eq!(snap_even(480.0 * 1.581), 758);
        assert_eq!(snap_even(0.0), 2);
        let scaled = graph_for_resolved(
            &resolved,
            "vd-up-j1-t2.mp4",
            2.236,
            VideoSpec {
                width: 608,
                height: 352,
                total_frames: 124,
                target_mp: 1.0,
            },
            42,
            "tmp/j1-t2",
        );
        assert_eq!(scaled[MODEL_RESIZE]["class_type"], "ResizeImageMaskNode");
        assert_eq!(
            scaled[MODEL_RESIZE]["inputs"]["resize_type"],
            "scale dimensions"
        );
        assert_eq!(scaled[MODEL_RESIZE]["inputs"]["resize_type.width"], 1360);
        assert_eq!(scaled[MODEL_RESIZE]["inputs"]["resize_type.height"], 788);
        assert_eq!(
            scaled[MODEL_RESIZE]["inputs"]["resize_type.crop"],
            "disabled"
        );
        assert_eq!(scaled[CREATE]["inputs"]["images"], json!([MODEL_RESIZE, 0]));
        assert_all_links_valid(&scaled);
    }

    #[test]
    fn relay_vsr_builds_native_wan_vsr_graph_and_only_resizes_when_multiplier_differs() {
        let resolved = ResolvedUpscale::RelayVsr {
            unet: "relayvsr_x2_lightx2v_int8_convrot.safetensors".into(),
            vae: "relayvsr_flash_vae_x2_fp32.safetensors".into(),
            multiplier: 2.0,
            model_scale: 2.0,
            detail: 0.8,
        };
        let exact = graph_for_resolved(
            &resolved,
            "vd-up-j1-t2.mp4",
            2.0,
            VideoSpec {
                width: 864,
                height: 480,
                total_frames: 192,
                target_mp: 1.66,
            },
            77,
            "tmp/j1-t2",
        );
        assert_eq!(
            exact[UNET]["inputs"]["unet_name"],
            "relayvsr_x2_lightx2v_int8_convrot.safetensors"
        );
        assert_eq!(
            exact[VAE]["inputs"]["vae_name"],
            "relayvsr_flash_vae_x2_fp32.safetensors"
        );
        assert_eq!(exact[RELAY_COND]["class_type"], "RelayVSRConditioning");
        assert_eq!(exact[RELAY_SAMPLE]["class_type"], "KSampler");
        assert_eq!(exact[RELAY_SAMPLE]["inputs"]["steps"], 1);
        assert_eq!(exact[RELAY_SAMPLE]["inputs"]["cfg"], 1.0);
        assert_eq!(exact[RELAY_SAMPLE]["inputs"]["seed"], 77);
        assert_eq!(exact[RELAY_DECODE]["class_type"], "VSRDecode");
        assert_eq!(exact[RELAY_DECODE]["inputs"]["detail"], 0.8);
        assert_eq!(exact[CREATE]["inputs"]["images"], json!([RELAY_DECODE, 0]));
        assert!(exact.get(RELAY_RESIZE).is_none());
        assert_all_links_valid(&exact);

        let scaled = graph_for_resolved(
            &resolved,
            "vd-up-j1-t2.mp4",
            2.236,
            VideoSpec {
                width: 608,
                height: 352,
                total_frames: 124,
                target_mp: 1.0,
            },
            77,
            "tmp/j1-t2",
        );
        assert_eq!(scaled[RELAY_RESIZE]["class_type"], "ResizeImageMaskNode");
        assert_eq!(
            scaled[RELAY_RESIZE]["inputs"]["resize_type"],
            "scale dimensions"
        );
        assert_eq!(scaled[RELAY_RESIZE]["inputs"]["resize_type.width"], 1360);
        assert_eq!(scaled[RELAY_RESIZE]["inputs"]["resize_type.height"], 788);
        assert_eq!(
            scaled[RELAY_RESIZE]["inputs"]["resize_type.crop"],
            "disabled"
        );
        assert_eq!(scaled[CREATE]["inputs"]["images"], json!([RELAY_RESIZE, 0]));
        assert_all_links_valid(&scaled);
    }

    #[test]
    fn h3_latent_builds_native_3d_latent_upscaler_graph_snapped_to_32px_grid() {
        assert_eq!(snap_32(1728.0), 1728);
        assert_eq!(snap_32(608.0 * 2.236), 1344);
        assert_eq!(snap_32(352.0 * 2.236), 800);
        assert_eq!(snap_32(0.0), 32);
        assert_eq!(snap_32(20000.0), 16384);
        assert_eq!(fallback_size(crate::shot::Shape::Wide, 0.4), (832, 480));
        assert_eq!(fallback_size(crate::shot::Shape::Tall, 0.4), (480, 832));
        assert_eq!(fallback_size(crate::shot::Shape::Square, 0.4), (640, 640));

        let resolved = ResolvedUpscale::H3Latent {
            model: "minimax_h3_latent_upscaler_3d_conv_v1_bf16.safetensors".into(),
            vae: "minimax_h3_video_vae_fp16.safetensors".into(),
            multiplier: 2.0,
        };
        let cut = graph_for_resolved(
            &resolved,
            "vd-up-j1-t2.mp4",
            2.0,
            VideoSpec {
                width: 864,
                height: 480,
                total_frames: 192,
                target_mp: 1.66,
            },
            42,
            "tmp/j1-t2",
        );
        assert_eq!(cut[LOAD]["class_type"], "LoadVideo");
        assert_eq!(cut[VAE]["class_type"], "VAELoader");
        assert_eq!(
            cut[VAE]["inputs"]["vae_name"],
            "minimax_h3_video_vae_fp16.safetensors"
        );
        assert_eq!(cut[ENCODE]["class_type"], "VAEEncode");
        assert_eq!(cut[ENCODE]["inputs"]["pixels"], json!([COMPONENTS, 0]));
        assert_eq!(cut[ENCODE]["inputs"]["vae"], json!([VAE, 0]));
        assert_eq!(
            cut[H3_LATENT_LOADER]["class_type"],
            "LatentUpscaleModelLoader"
        );
        assert_eq!(
            cut[H3_LATENT_LOADER]["inputs"]["model_name"],
            "minimax_h3_latent_upscaler_3d_conv_v1_bf16.safetensors"
        );
        assert_eq!(
            cut[H3_LATENT_UPSCALE]["class_type"],
            "MiniMaxH3LatentUpscaleWithModel"
        );
        assert_eq!(
            cut[H3_LATENT_UPSCALE]["inputs"]["model"],
            json!([H3_LATENT_LOADER, 0])
        );
        assert_eq!(
            cut[H3_LATENT_UPSCALE]["inputs"]["samples"],
            json!([ENCODE, 0])
        );
        assert_eq!(cut[H3_LATENT_UPSCALE]["inputs"]["width"], 1728);
        assert_eq!(cut[H3_LATENT_UPSCALE]["inputs"]["height"], 960);
        assert_eq!(cut[DECODE]["class_type"], "VAEDecode");
        assert_eq!(
            cut[DECODE]["inputs"]["samples"],
            json!([H3_LATENT_UPSCALE, 0])
        );
        assert_eq!(cut[DECODE]["inputs"]["vae"], json!([VAE, 0]));
        assert_eq!(cut[CREATE]["inputs"]["images"], json!([DECODE, 0]));
        assert_eq!(cut[CREATE]["inputs"]["audio"], json!([COMPONENTS, 1]));
        assert_eq!(cut[CREATE]["inputs"]["fps"], json!([COMPONENTS, 2]));
        assert_eq!(cut[CREATE]["inputs"]["bit_depth"], json!([COMPONENTS, 3]));
        assert_eq!(cut[CREATE]["inputs"]["color_space"], json!([COMPONENTS, 4]));
        assert_eq!(cut[SAVE]["class_type"], "SaveVideo");
        assert_eq!(cut[SAVE]["inputs"]["filename_prefix"], "tmp/j1-t2");
        assert_all_links_valid(&cut);

        let rough = graph_for_resolved(
            &resolved,
            "vd-up-j1-t2.mp4",
            2.236,
            VideoSpec {
                width: 608,
                height: 352,
                total_frames: 124,
                target_mp: 1.0,
            },
            42,
            "tmp/j1-t2",
        );
        assert_eq!(rough[H3_LATENT_UPSCALE]["inputs"]["width"], 1344);
        assert_eq!(rough[H3_LATENT_UPSCALE]["inputs"]["height"], 800);
        assert_all_links_valid(&rough);
    }
}
