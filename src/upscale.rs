//! Upscaling a video with `SeedVR2` in ComfyUI: the graph of nodes, wired as verified on
//! ComfyUI's native `SeedVR2` nodes. Nothing here touches a file or talks to ComfyUI.
use crate::config::Upscale;
use serde_json::{Map, Value, json};

/// The node ids of the graph, matching `SaveVideo` `"92"` of [`crate::shot`].
const LOAD: &str = "1";
const COMPONENTS: &str = "2";
const RESIZE: &str = "3";
const PREPROCESS: &str = "4";
const VAE: &str = "5";
const ENCODE: &str = "6";
const CHUNK: &str = "7";
const UNET: &str = "8";
const COND: &str = "9";
const SAMPLE: &str = "10";
const MERGE: &str = "11";
const DECODE: &str = "12";
const POST: &str = "13";
const CREATE: &str = "14";
const SAVE: &str = "92";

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

fn encode_stage(g: &mut Map<String, Value>, upscale: &Upscale, video: &str, multiplier: f64) {
    node(g, LOAD, "LoadVideo", json!({"file": video}));
    node(
        g,
        COMPONENTS,
        "GetVideoComponents",
        json!({"video": link(LOAD, 0)}),
    );
    node(
        g,
        RESIZE,
        "ResizeImageMaskNode",
        json!({
            "input": link(COMPONENTS, 0),
            "resize_type": "scale by multiplier",
            "resize_type.multiplier": multiplier,
            "scale_method": "lanczos",
        }),
    );
    node(
        g,
        PREPROCESS,
        "SeedVR2Preprocess",
        json!({"resized_images": link(RESIZE, 0)}),
    );
    node(g, VAE, "VAELoader", json!({"vae_name": upscale.vae}));
    node(
        g,
        ENCODE,
        "VAEEncodeTiled",
        json!({
            "pixels": link(PREPROCESS, 0),
            "vae": link(VAE, 0),
            "tile_size": 512,
            "overlap": 128,
            "temporal_size": 64,
            "temporal_overlap": 8,
        }),
    );
    node(
        g,
        CHUNK,
        "SeedVR2TemporalChunk",
        json!({
            "latent": link(ENCODE, 0),
            "temporal_overlap": upscale.temporal_overlap,
            "chunking_mode": "auto",
        }),
    );
}

/// The graph for `POST /prompt`: upscales `video` (already uploaded to ComfyUI's input
/// directory) with `upscale` using `upscale.multiplier` and `seed`, saving under `prefix`.
#[must_use]
pub fn graph(upscale: &Upscale, video: &str, seed: u64, prefix: &str) -> Value {
    graph_with_multiplier(upscale, video, upscale.multiplier, seed, prefix)
}

/// The graph for `POST /prompt` with an explicit scale `multiplier`.
#[must_use]
pub fn graph_with_multiplier(
    upscale: &Upscale,
    video: &str,
    multiplier: f64,
    seed: u64,
    prefix: &str,
) -> Value {
    let mut g = Map::new();
    encode_stage(&mut g, upscale, video, multiplier);
    node(
        &mut g,
        UNET,
        "UNETLoader",
        json!({"unet_name": upscale.unet, "weight_dtype": "default"}),
    );
    node(
        &mut g,
        COND,
        "SeedVR2Conditioning",
        json!({"model": link(UNET, 0), "vae_conditioning": link(CHUNK, 0)}),
    );
    node(
        &mut g,
        SAMPLE,
        "KSampler",
        json!({
            "model": link(UNET, 0),
            "positive": link(COND, 0),
            "negative": link(COND, 1),
            "latent_image": link(CHUNK, 0),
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
        MERGE,
        "SeedVR2TemporalMerge",
        json!({"latents": link(SAMPLE, 0), "temporal_overlap": link(CHUNK, 1)}),
    );
    node(
        &mut g,
        DECODE,
        "VAEDecodeTiled",
        json!({
            "samples": link(MERGE, 0),
            "vae": link(VAE, 0),
            "tile_size": 512,
            "overlap": 128,
            "temporal_size": 64,
            "temporal_overlap": 8,
        }),
    );
    node(
        &mut g,
        POST,
        "SeedVR2PostProcessing",
        json!({
            "images": link(DECODE, 0),
            "original_resized_images": link(RESIZE, 0),
            "color_correction_method": upscale.color_correction,
        }),
    );
    node(
        &mut g,
        CREATE,
        "CreateVideo",
        json!({
            "images": link(POST, 0),
            "audio": link(COMPONENTS, 1),
            "fps": link(COMPONENTS, 2),
            "bit_depth": link(COMPONENTS, 3),
        }),
    );
    node(
        &mut g,
        SAVE,
        "SaveVideo",
        json!({
            "video": link(CREATE, 0),
            "filename_prefix": prefix,
            "format": "auto",
            "format.codec": "auto",
        }),
    );
    Value::Object(g)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Upscale {
        Upscale {
            unet: "seedvr2_3b_int8_convrot.safetensors".into(),
            vae: "seedvr2_ema_vae_fp16.safetensors".into(),
            multiplier: 2.0,
            color_correction: "lab".into(),
            temporal_overlap: 4,
        }
    }

    #[test]
    fn the_seedvr2_graph_wires_every_node_and_carries_audio_and_fps_over() {
        let g = graph(&settings(), "vd-up-j1-t2.mp4", 42, "tmp/j1-t2");
        assert_eq!(g[LOAD]["class_type"], "LoadVideo");
        assert_eq!(g[LOAD]["inputs"]["file"], "vd-up-j1-t2.mp4");
        assert_eq!(g[RESIZE]["inputs"]["resize_type.multiplier"], 2.0);
        assert_eq!(g[CHUNK]["inputs"]["latent"], json!([ENCODE, 0]));
        assert!(g[CHUNK]["inputs"].get("latents").is_none());
        assert_eq!(
            g[UNET]["inputs"]["unet_name"],
            "seedvr2_3b_int8_convrot.safetensors"
        );
        assert_eq!(
            g[VAE]["inputs"]["vae_name"],
            "seedvr2_ema_vae_fp16.safetensors"
        );
        assert_eq!(g[COND]["inputs"]["model"], json!([UNET, 0]));
        assert_eq!(g[COND]["inputs"]["vae_conditioning"], json!([CHUNK, 0]));
        assert_eq!(g[SAMPLE]["inputs"]["model"], json!([UNET, 0]));
        assert_eq!(g[SAMPLE]["inputs"]["positive"], json!([COND, 0]));
        assert_eq!(g[SAMPLE]["inputs"]["negative"], json!([COND, 1]));
        assert_eq!(g[SAMPLE]["inputs"]["latent_image"], json!([CHUNK, 0]));
        assert_eq!(g[SAMPLE]["inputs"]["seed"], 42);
        assert_eq!(g[SAMPLE]["inputs"]["steps"], 1);
        assert_eq!(g[MERGE]["inputs"]["latents"], json!([SAMPLE, 0]));
        assert_eq!(g[MERGE]["inputs"]["temporal_overlap"], json!([CHUNK, 1]));
        assert_eq!(g[POST]["inputs"]["color_correction_method"], "lab");
        assert_eq!(g[CREATE]["inputs"]["audio"], json!([COMPONENTS, 1]));
        assert_eq!(g[CREATE]["inputs"]["fps"], json!([COMPONENTS, 2]));
        assert_eq!(g[CREATE]["inputs"]["bit_depth"], json!([COMPONENTS, 3]));
        assert_eq!(g[SAVE]["class_type"], "SaveVideo");
        assert_eq!(g[SAVE]["inputs"]["filename_prefix"], "tmp/j1-t2");

        // every link points to a node that exists in the graph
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
}
