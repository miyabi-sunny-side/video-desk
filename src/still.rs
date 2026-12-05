//! One still as ComfyUI is asked for it: the graph of nodes, wired like the workflows of the
//! families of image models.
//!
//! All take a prompt and pictures the prompt names by their tags, `<Picture 1>`,
//! `<Picture 2>`, ... or `<image1>`, `<image2>`, ... ([`Family::tags`]): the picture to
//! change is the first, the reference pictures follow. With a picture to change the still
//! has its shape, at the size of the model; without one it is made from the words alone, in
//! the shape that was asked for.
//!
//! A still of steps is one graph: the models are loaded once, and each step after the first
//! changes the picture the step before it made, at the size it has. Each step is sampled from
//! a noise of its own: the first with the seed of the take, each after it with one more.
//! Every step saves its picture; the last one's is the still. Where a pixel head makes the
//! pictures, the next step changes what the VAE makes of the step before instead.
use crate::{
    config::{self, Family, ImageChoice, StillBackgroundRemoval, StillUpscale},
    shot::Shape,
};
use serde_json::{Map, Value, json};

/// What one still is made from. The pictures are names ComfyUI knows (already uploaded).
#[derive(Debug, Clone, PartialEq)]
pub struct Still<'a> {
    pub prompt: &'a str,
    pub seed: u64,
    /// The shape of a still that has no picture to change.
    pub shape: Shape,
    /// The picture that is changed; the prompt calls it `<Picture 1>`.
    pub base: Option<&'a str>,
    /// Reference pictures, counted on from the picture to change.
    pub refs: &'a [String],
    /// Where ComfyUI saves, without the counter and the extension: the still, or for a still
    /// of steps the picture of the first.
    pub prefix: &'a str,
    /// The steps after the first, in their order.
    pub then: &'a [Then<'a>],
}

/// A step of a still after its first: it changes the picture the step before it made.
#[derive(Debug, Clone, PartialEq)]
pub struct Then<'a> {
    pub prompt: &'a str,
    /// Its reference pictures, counted on from the picture it changes.
    pub refs: &'a [String],
    /// Where ComfyUI saves its picture: the still, for the last step.
    pub prefix: &'a str,
}

/// The id of node `id` of step `k` (from 1): the first step's nodes have the ids of a still of
/// one step.
fn of_step(id: &str, k: usize) -> String {
    if k == 1 {
        id.to_owned()
    } else {
        format!("{id}.{k}")
    }
}

const UNET: &str = "136";
const TEXT_ENCODER: &str = "137";
const VAE: &str = "123";
/// The size of the still: read off the picture to change, or chosen for the shape.
const SIZE: &str = "115";
/// The prompt and the pictures, as the model takes them.
const TAKE: &str = "133";
const SAMPLED: &str = "129";
/// Sizes are multiples of this many pixels.
const GRID: u32 = 32;

fn link(node: &str, slot: u32) -> Value {
    json!([node, slot])
}

fn node(graph: &mut Map<String, Value>, id: &str, class: &str, inputs: Value) {
    let mut node = Map::new();
    node.insert("class_type".into(), class.into());
    node.insert("inputs".into(), inputs);
    graph.insert(id.into(), Value::Object(node));
}

/// The sigmas as `ManualSigmas` reads them.
fn written(sigmas: &[f64]) -> String {
    let sigmas: Vec<String> = sigmas.iter().map(f64::to_string).collect();
    sigmas.join(", ")
}

/// Applies `loras` in order through `LoraLoaderModelOnly`, returning the final model link.
fn apply_loras(g: &mut Map<String, Value>, mut model: Value, loras: &[config::Lora]) -> Value {
    for (n, lora) in loras.iter().enumerate() {
        let id = format!("lora_{}", n + 1);
        node(
            g,
            &id,
            "LoraLoaderModelOnly",
            json!({"model": model, "lora_name": lora.file, "strength_model": lora.strength}),
        );
        model = link(&id, 0);
    }
    model
}

/// The models, and the size of a still that is made from words alone.
/// Answers with the model link after applying any configured `LoRAs`.
fn loaders(g: &mut Map<String, Value>, choice: &ImageChoice, still: &Still) -> Value {
    node(
        g,
        UNET,
        "UNETLoader",
        json!({"unet_name": choice.unet, "weight_dtype": "default"}),
    );
    let model = apply_loras(g, link(UNET, 0), &choice.loras);
    node(
        g,
        TEXT_ENCODER,
        "CLIPLoader",
        json!({"clip_name": choice.text_encoder, "type": "minimax", "device": "default"}),
    );
    node(g, VAE, "VAELoader", json!({"vae_name": choice.vae}));
    if still.base.is_none() {
        node(
            g,
            SIZE,
            "ResolutionSelector",
            json!({"aspect_ratio": still.shape.aspect(), "megapixels": choice.megapixels, "multiple": GRID}),
        );
    }
    model
}

/// Loads the pictures and answers with what the model takes of each, in the order the
/// prompt counts them. The picture to change is brought to the size of the still first: the
/// models are weak at the size of a frame of a video.
fn pictures(g: &mut Map<String, Value>, choice: &ImageChoice, still: &Still) -> Vec<Value> {
    let all = still
        .base
        .into_iter()
        .chain(still.refs.iter().map(String::as_str));
    let mut taken = Vec::new();
    for (n, image) in all.enumerate() {
        let n = n + 1;
        let load = format!("load_{n}");
        node(g, &load, "LoadImage", json!({"image": image}));
        let mut picture = link(&load, 0);
        let changed = n == 1 && still.base.is_some();
        match choice.family {
            Family::MinimaxH3Image => {
                if changed {
                    node(
                        g,
                        "scale_1",
                        "ResizeImageMaskNode",
                        json!({
                            "input": picture,
                            "resize_type": "scale total pixels",
                            "resize_type.megapixels": choice.megapixels,
                            "scale_method": "area",
                        }),
                    );
                    picture = link("scale_1", 0);
                }
                let fit = format!("fit_{n}");
                node(
                    g,
                    &fit,
                    "ResizeImageMaskNode",
                    json!({
                        "input": picture,
                        "resize_type": "scale to multiple",
                        "resize_type.multiple": GRID,
                        "scale_method": "area",
                    }),
                );
                picture = link(&fit, 0);
            }
            // has a graph of its own: [`qwen`]
            Family::QwenImage21 => {}
            Family::PH3Image => {
                if changed {
                    node(
                        g,
                        "scale_1",
                        "ImageScaleToTotalPixels",
                        json!({
                            "image": picture,
                            "upscale_method": "lanczos",
                            "megapixels": choice.megapixels,
                            "resolution_steps": GRID,
                        }),
                    );
                    picture = link("scale_1", 0);
                }
            }
        }
        taken.push(picture);
    }
    taken
}

/// Loads the reference pictures of step `k` after the first and answers with what the model
/// takes of each, as [`pictures`] does for the first step's.
fn step_refs(
    g: &mut Map<String, Value>,
    choice: &ImageChoice,
    refs: &[String],
    k: usize,
) -> Vec<Value> {
    let mut taken = Vec::new();
    for (n, image) in refs.iter().enumerate() {
        let load = of_step(&format!("load_{}", n + 2), k);
        node(g, &load, "LoadImage", json!({"image": image}));
        let mut picture = link(&load, 0);
        if choice.family == Family::MinimaxH3Image {
            let fit = of_step(&format!("fit_{}", n + 2), k);
            node(
                g,
                &fit,
                "ResizeImageMaskNode",
                json!({
                    "input": picture,
                    "resize_type": "scale to multiple",
                    "resize_type.multiple": GRID,
                    "scale_method": "area",
                }),
            );
            picture = link(&fit, 0);
        }
        taken.push(picture);
    }
    taken
}

/// The seed of the noise of step `k` (from 1) of a take of `seed`: the take's for the first
/// step, one on for each step after it. Sampled again and again from the same noise, a
/// picture gathers grain and blotches; the take's seed alone decides them all, so a graph
/// sent again is the same.
#[must_use]
pub fn step_seed(seed: u64, k: usize) -> u64 {
    // a step count of a few at most: the cast keeps the value
    (seed + (k as u64 - 1)) % crate::job::SEEDS
}

/// The name `LoadImage` loads `file`, relative to ComfyUI's output directory, by: a picture a
/// graph before saved there.
#[must_use]
pub fn from_output(file: &str) -> String {
    format!("{file} [output]")
}

/// The noise step `k` of a take of `seed` is sampled from (`RandomNoise`).
fn noise(g: &mut Map<String, Value>, seed: u64, k: usize) -> Value {
    let id = of_step("131", k);
    node(
        g,
        &id,
        "RandomNoise",
        json!({"noise_seed": step_seed(seed, k)}),
    );
    link(&id, 0)
}

/// The prompt and the pictures of step `k` as the model of the family takes them (`take`),
/// and the sampler that makes its picture, from a noise of its own ([`step_seed`] of the
/// take's `seed`). The steps after the first share what does not change from one to the
/// next: the sigmas and the sampler.
fn sampler(
    g: &mut Map<String, Value>,
    choice: &ImageChoice,
    model: &Value,
    seed: u64,
    take: Value,
    k: usize,
) {
    let (taken, sampled) = (of_step(TAKE, k), of_step(SAMPLED, k));
    match choice.family {
        // has a graph of its own: [`qwen`]
        Family::QwenImage21 => {}
        Family::MinimaxH3Image => {
            let zero = of_step("zero", k);
            node(g, &taken, "MiniMaxH3ImageConditioning", take);
            node(
                g,
                &zero,
                "ConditioningZeroOut",
                json!({"conditioning": link(&taken, 0)}),
            );
            node(
                g,
                &sampled,
                "KSampler",
                json!({
                    "model": model.clone(),
                    "seed": step_seed(seed, k),
                    "steps": choice.steps.unwrap_or(1),
                    "cfg": 1.0,
                    "sampler_name": choice.sampler,
                    "scheduler": choice.scheduler.as_deref().unwrap_or("simple"),
                    "positive": link(&taken, 0),
                    "negative": link(&zero, 0),
                    "latent_image": link(&taken, 1),
                    "denoise": 1.0,
                }),
            );
        }
        Family::PH3Image => {
            let guider = of_step("130", k);
            node(g, &taken, "PH3ImageConditioning", take);
            if k == 1 {
                node(
                    g,
                    "shift",
                    "MiniMaxH3SigmaShift",
                    json!({"model": model.clone(), "shift_video": 1.0, "shift_audio": 1.0}),
                );
                node(
                    g,
                    "128",
                    "ManualSigmas",
                    json!({"sigmas": written(choice.sigmas.as_deref().unwrap_or_default())}),
                );
                node(
                    g,
                    "127",
                    "KSamplerSelect",
                    json!({"sampler_name": choice.sampler}),
                );
            }
            let noise = noise(g, seed, k);
            node(
                g,
                &guider,
                "BasicGuider",
                json!({"model": link("shift", 0), "conditioning": link(&taken, 0)}),
            );
            node(
                g,
                &sampled,
                "SamplerCustomAdvanced",
                json!({
                    "noise": noise,
                    "guider": link(&guider, 0),
                    "sampler": link("127", 0),
                    "sigmas": link("128", 0),
                    "latent_image": link(&taken, 1),
                }),
            );
        }
    }
}

/// Decodes what step `k` sampled and saves it under `prefix`. Answers with the picture.
fn decoded(g: &mut Map<String, Value>, k: usize, prefix: &str) -> Value {
    let decode = of_step("126", k);
    node(
        g,
        &decode,
        "VAEDecode",
        json!({"samples": link(&of_step(SAMPLED, k), 0), "vae": link(VAE, 0)}),
    );
    node(
        g,
        &of_step("9", k),
        "SaveImage",
        json!({"images": link(&decode, 0), "filename_prefix": prefix}),
    );
    link(&decode, 0)
}

/// The graph for `POST /prompt`: `still`, made with the image model `choice`.
#[must_use]
pub fn graph(choice: &ImageChoice, still: &Still) -> Value {
    let mut g = Map::new();
    if choice.family == Family::QwenImage21 {
        qwen(&mut g, choice, still);
        return Value::Object(g);
    }
    let model = loaders(&mut g, choice, still);
    let taken = pictures(&mut g, choice, still);
    // With a picture to change the still has its size; without one, the size of the shape.
    // The size is named to both families: left to the node, `PH3ImageConditioning` would
    // make the still as large as the picture all the same, but take in every reference
    // picture at up to its own largest size, whatever the size of the still.
    if still.base.is_some() {
        node(&mut g, SIZE, "GetImageSize", json!({"image": taken[0]}));
    }
    let (width, height) = (link(SIZE, 0), link(SIZE, 1));
    let conditioning = |prompt: &str, pictures: Vec<Value>| {
        let mut take = json!({
            "clip": link(TEXT_ENCODER, 0),
            "vae": link(VAE, 0),
            "prompt": prompt,
            "width": width.clone(),
            "height": height.clone(),
        });
        for (n, picture) in pictures.into_iter().enumerate() {
            take[format!("images.image_{}", n + 1)] = picture;
        }
        take
    };
    sampler(
        &mut g,
        choice,
        &model,
        still.seed,
        conditioning(still.prompt, taken),
        1,
    );
    let mut picture = decoded(&mut g, 1, still.prefix);
    // each step after the first changes the picture of the one before, at the size it has
    for (k, then) in still.then.iter().enumerate() {
        let k = k + 2;
        let pictures = std::iter::once(picture)
            .chain(step_refs(&mut g, choice, then.refs, k))
            .collect();
        sampler(
            &mut g,
            choice,
            &model,
            still.seed,
            conditioning(then.prompt, pictures),
            k,
        );
        picture = decoded(&mut g, k, then.prefix);
    }
    Value::Object(g)
}

/// The size of a still of `shape` that is as large as a square of `side`: both sides on the
/// grid, as `TextEncodeQwenImage21` sizes a picture of that shape.
#[must_use]
pub fn size(shape: Shape, side: u32) -> (u32, u32) {
    let (wide, high) = match shape {
        Shape::Wide => (16.0, 9.0),
        Shape::Tall => (9.0, 16.0),
        Shape::Square => (1.0, 1.0),
    };
    let ratio: f64 = wide / high;
    let grid = f64::from(GRID);
    let on_grid = |pixels: f64| {
        // a few thousand at most: the cast keeps the value
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let pixels = ((pixels / grid).round_ties_even() * grid).max(grid) as u32;
        pixels
    };
    let side = f64::from(side);
    (on_grid(side * ratio.sqrt()), on_grid(side / ratio.sqrt()))
}

/// The model of a `qwen-image-2.1` still: loaded, its `LoRAs` applied in their order,
/// cached, and tapped where a pixel head makes the picture. Answers with the model as its
/// steps are counted for, and as it is sampled.
fn qwen_model(g: &mut Map<String, Value>, choice: &ImageChoice) -> (Value, Value) {
    node(
        g,
        UNET,
        "UNETLoader",
        json!({"unet_name": choice.unet, "weight_dtype": "default"}),
    );
    let model = apply_loras(g, link(UNET, 0), &choice.loras);
    node(
        g,
        "cache",
        "QwenImage21Cache",
        json!({"model": model, "device": "auto", "dtype": "default"}),
    );
    let cached = link("cache", 0);
    if choice.pixel_head.is_none() {
        return (cached.clone(), cached);
    }
    node(
        g,
        "tap",
        "QwenImage21PixelHeadTap",
        json!({"model": cached}),
    );
    (cached, link("tap", 0))
}

/// The prompt and the pictures as a `qwen-image-2.1` model takes them, led by `cfg`.
/// Answers with the latent the still is sampled in: with a picture to change the still has
/// its size, which the node says; without one, the size of the shape.
fn qwen_take(g: &mut Map<String, Value>, choice: &ImageChoice, still: &Still, cfg: f64) -> Value {
    node(
        g,
        TEXT_ENCODER,
        "CLIPLoader",
        json!({"clip_name": choice.text_encoder, "type": "qwen_image", "device": "default"}),
    );
    let pictures: Vec<&str> = still
        .base
        .into_iter()
        .chain(still.refs.iter().map(String::as_str))
        .collect();
    // the VAE reads the pictures, the steps after the first among them, and makes the still
    // where no pixel head does
    if !pictures.is_empty() || !still.then.is_empty() || choice.pixel_head.is_none() {
        node(g, VAE, "VAELoader", json!({"vae_name": choice.vae}));
    }
    let side = config::resolution(choice.megapixels);
    let mut take = json!({
        "clip": link(TEXT_ENCODER, 0),
        "prompt": still.prompt,
        // an empty one would lead away from nothing: the makers of the models say to
        // write a space where the guidance is not 1
        "negative_prompt": if (cfg - 1.0).abs() < f64::EPSILON { "" } else { " " },
        "resolution": side,
    });
    if !pictures.is_empty() {
        take["vae"] = link(VAE, 0);
    }
    // the pictures as they are: the node brings each to the size it is told
    for (n, image) in pictures.iter().enumerate() {
        let load = format!("load_{}", n + 1);
        node(g, &load, "LoadImage", json!({"image": image}));
        take[format!("images.image_{}", n + 1)] = link(&load, 0);
    }
    node(g, TAKE, "TextEncodeQwenImage21", take);
    if still.base.is_some() {
        return link(TAKE, 2);
    }
    let (width, height) = size(still.shape, side);
    node(
        g,
        SIZE,
        "EmptyLatentImage",
        json!({"width": width, "height": height, "batch_size": 1}),
    );
    link(SIZE, 0)
}

/// The graph of a still of a `qwen-image-2.1` model, wired like the workflows ComfyUI
/// brings for the family.
///
/// The model is sampled along the sigmas that are written down, or in steps by a
/// scheduler. The picture is made of what was sampled by a pixel head, which reads it off
/// the last layer of the model, or by the VAE.
///
/// Each step after the first changes the picture the one before made ([`handed_on`]): the
/// node brings it to the size it is told, which is the size it has.
fn qwen(g: &mut Map<String, Value>, choice: &ImageChoice, still: &Still) {
    const SIGMAS: &str = "128";
    let cfg = choice.cfg.unwrap_or(1.0);
    let (cached, model) = qwen_model(g, choice);
    let latent = qwen_take(g, choice, still, cfg);
    match &choice.sigmas {
        Some(sigmas) => node(
            g,
            SIGMAS,
            "ManualSigmas",
            json!({"sigmas": written(sigmas)}),
        ),
        None => node(
            g,
            SIGMAS,
            "BasicScheduler",
            json!({
                "model": cached,
                "scheduler": choice.scheduler.as_deref().unwrap_or("simple"),
                "steps": choice.steps.unwrap_or(1),
                "denoise": 1.0,
            }),
        ),
    }
    node(
        g,
        "127",
        "KSamplerSelect",
        json!({"sampler_name": choice.sampler}),
    );
    noise(g, still.seed, 1);
    if let Some(head) = &choice.pixel_head {
        node(
            g,
            "head",
            "QwenImage21PixelHeadLoader",
            json!({"head_name": head, "precision": "bf16_trunk_fp32_out"}),
        );
    }
    let mut picture = qwen_step(g, choice, &model, cfg, &latent, 1, still.prefix);
    for (k, then) in still.then.iter().enumerate() {
        let k = k + 2;
        noise(g, still.seed, k);
        let taken = of_step(TAKE, k);
        let mut take = json!({
            "clip": link(TEXT_ENCODER, 0),
            "prompt": then.prompt,
            "negative_prompt": g[TAKE]["inputs"]["negative_prompt"].clone(),
            "resolution": g[TAKE]["inputs"]["resolution"].clone(),
            "vae": link(VAE, 0),
            "images.image_1": handed_on(g, choice, k - 1, picture),
        });
        for (n, image) in then.refs.iter().enumerate() {
            let load = of_step(&format!("load_{}", n + 2), k);
            node(g, &load, "LoadImage", json!({"image": image}));
            take[format!("images.image_{}", n + 2)] = link(&load, 0);
        }
        node(g, &taken, "TextEncodeQwenImage21", take);
        picture = qwen_step(g, choice, &model, cfg, &link(&taken, 2), k, then.prefix);
    }
}

/// The picture of step `k` of a `qwen-image-2.1` still that the next step changes, given the
/// one it saved (`saved`). Where a pixel head made that, the VAE decodes what was sampled
/// once more for the next step: a picture of the pixel head, read again by the VAE, loses
/// its fine lines and letters a little more at each step. The pixel head's is still the one
/// that is saved.
fn handed_on(g: &mut Map<String, Value>, choice: &ImageChoice, k: usize, saved: Value) -> Value {
    if choice.pixel_head.is_none() {
        return saved;
    }
    let (decoded, opaque) = (of_step("vae", k), of_step("opaque", k));
    node(
        g,
        &decoded,
        "VAEDecode",
        json!({"samples": link(&of_step(SAMPLED, k), 0), "vae": link(VAE, 0)}),
    );
    node(
        g,
        &opaque,
        "SplitImageWithAlpha",
        json!({"image": link(&decoded, 0)}),
    );
    link(&opaque, 0)
}

/// Samples step `k` of a `qwen-image-2.1` still from what its conditioning (`TAKE` of the step)
/// says, in `latent`, decodes it and saves it under `prefix`. Answers with the picture, without
/// its alpha: the model makes one, and a still is not see-through.
fn qwen_step(
    g: &mut Map<String, Value>,
    choice: &ImageChoice,
    model: &Value,
    cfg: f64,
    latent: &Value,
    k: usize,
    prefix: &str,
) -> Value {
    let (taken, guider, sampled) = (of_step(TAKE, k), of_step("130", k), of_step(SAMPLED, k));
    let decoded = of_step("126", k);
    node(
        g,
        &guider,
        "CFGGuider",
        json!({
            "model": model,
            "positive": link(&taken, 0),
            "negative": link(&taken, 1),
            "cfg": cfg,
        }),
    );
    node(
        g,
        &sampled,
        "SamplerCustomAdvanced",
        json!({
            "noise": link(&of_step("131", k), 0),
            "guider": link(&guider, 0),
            "sampler": link("127", 0),
            "sigmas": link("128", 0),
            "latent_image": latent.clone(),
        }),
    );
    let picture = if choice.pixel_head.is_some() {
        node(
            g,
            &decoded,
            "QwenImage21PixelDecode",
            json!({
                "samples": link(&sampled, 0),
                "pixel_head": link("head", 0),
                "pixel_tap": link("tap", 1),
                "output_scale": "auto",
                "tile_mode": "auto",
            }),
        );
        link(&decoded, 0)
    } else {
        let opaque = of_step("opaque", k);
        node(
            g,
            &decoded,
            "VAEDecode",
            json!({"samples": link(&sampled, 0), "vae": link(VAE, 0)}),
        );
        node(
            g,
            &opaque,
            "SplitImageWithAlpha",
            json!({"image": link(&decoded, 0)}),
        );
        link(&opaque, 0)
    };
    node(
        g,
        &of_step("9", k),
        "SaveImage",
        json!({"images": picture.clone(), "filename_prefix": prefix}),
    );
    picture
}

/// Standalone `Kandinsky ImageSR 2.0` still upscaling graph (`ComfyUI-KSR-Unofficial`):
/// `LoadImage` -> `KandinskySRModelLoader` + FLUX.1 `VAELoader` -> `KandinskySRUpscale` -> `SaveImage`.
#[must_use]
pub fn upscale_graph(cfg: &StillUpscale, image: &str, prefix: &str) -> Value {
    let mut g = Map::new();
    node(&mut g, "load", "LoadImage", json!({"image": image}));
    node(&mut g, "vae", "VAELoader", json!({"vae_name": cfg.vae}));
    node(
        &mut g,
        "sr_model",
        "KandinskySRModelLoader",
        json!({"model_name": cfg.model, "weight_dtype": cfg.weight_dtype}),
    );
    node(
        &mut g,
        "upscale",
        "KandinskySRUpscale",
        json!({
            "sr_model": link("sr_model", 0),
            "vae": link("vae", 0),
            "image": link("load", 0),
            "upscale_factor": cfg.factor.to_string(),
            "creativity": cfg.creativity,
            "overlap": cfg.overlap,
            "tile_batch_size": cfg.tile_batch_size,
        }),
    );
    node(
        &mut g,
        "9",
        "SaveImage",
        json!({"images": link("upscale", 0), "filename_prefix": prefix}),
    );
    Value::Object(g)
}

/// Standalone `PramaLLC/BEN3` still background removal graph (`BEN3RemoveBackground`):
/// `LoadImage` -> `BEN3RemoveBackground` -> `SaveImage` (preserves RGBA alpha when `transparent`).
#[must_use]
pub fn background_removal_graph(cfg: &StillBackgroundRemoval, image: &str, prefix: &str) -> Value {
    let mut g = Map::new();
    node(&mut g, "load", "LoadImage", json!({"image": image}));
    node(
        &mut g,
        "bg_remove",
        "BEN3RemoveBackground",
        json!({
            "image": link("load", 0),
            "model_name": cfg.model,
            "background": cfg.background,
            "batch_size": 1,
            "precision": cfg.precision,
        }),
    );
    node(
        &mut g,
        "9",
        "SaveImage",
        json!({"images": link("bg_remove", 0), "filename_prefix": prefix}),
    );
    Value::Object(g)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stepped() -> ImageChoice {
        ImageChoice {
            name: "画像 A".into(),
            family: Family::MinimaxH3Image,
            unet: "image-a.safetensors".into(),
            text_encoder: "te.safetensors".into(),
            vae: "image-a-vae.safetensors".into(),
            sampler: "euler".into(),
            steps: Some(6),
            scheduler: Some("simple".into()),
            sigmas: None,
            megapixels: 2.0,
            cfg: None,
            pixel_head: None,
            loras: Vec::new(),
        }
    }

    fn along_sigmas() -> ImageChoice {
        ImageChoice {
            name: "画像 B".into(),
            family: Family::PH3Image,
            unet: "image-b.safetensors".into(),
            text_encoder: "image-b-te.safetensors".into(),
            vae: "image-b-vae.safetensors".into(),
            sampler: "euler".into(),
            steps: None,
            scheduler: None,
            sigmas: Some(vec![1.0, 0.984_753, 0.5, 0.0]),
            megapixels: 4.0,
            cfg: None,
            pixel_head: None,
            loras: Vec::new(),
        }
    }

    fn still<'a>(base: Option<&'a str>, refs: &'a [String]) -> Still<'a> {
        Still {
            prompt: "Make the cat white.",
            seed: 7,
            shape: Shape::Tall,
            base,
            refs,
            prefix: "video/desk/j1",
            then: &[],
        }
    }

    fn classes(graph: &Value) -> Vec<&str> {
        let nodes = graph.as_object().expect("a graph is an object").values();
        nodes
            .map(|node| node["class_type"].as_str().expect("a class"))
            .collect()
    }

    /// Every `[node, slot]` in the graph, as (from, input name, to).
    fn links(graph: &Value) -> Vec<(String, String, String)> {
        let mut found = Vec::new();
        for (id, node) in graph.as_object().expect("a graph is an object") {
            for (name, value) in node["inputs"].as_object().expect("inputs") {
                if let Some([to, _slot]) = value.as_array().map(Vec::as_slice) {
                    found.push((
                        id.clone(),
                        name.clone(),
                        to.as_str().expect("id").to_owned(),
                    ));
                }
            }
        }
        found
    }

    #[test]
    fn a_picture_is_changed_at_the_size_of_the_model_and_keeps_its_shape() {
        let g = graph(&stepped(), &still(Some("frame.png"), &[]));
        assert_eq!(g[TAKE]["class_type"], "MiniMaxH3ImageConditioning");
        let take = &g[TAKE]["inputs"];
        assert_eq!(take["prompt"], "Make the cat white.");
        assert_eq!(take["images.image_1"], json!(["fit_1", 0]));
        assert!(take.get("images.image_2").is_none(), "{take}");
        assert_eq!(g["load_1"]["inputs"]["image"], "frame.png");
        let scale = &g["scale_1"]["inputs"];
        assert_eq!(scale["input"], json!(["load_1", 0]));
        assert_eq!(scale["resize_type"], "scale total pixels");
        assert_eq!(scale["resize_type.megapixels"], 2.0);
        let fit = &g["fit_1"]["inputs"];
        assert_eq!(fit["input"], json!(["scale_1", 0]), "then onto the grid");
        assert_eq!(fit["resize_type"], "scale to multiple");
        assert_eq!(fit["resize_type.multiple"], 32);
        // the still is as large as the picture it changes
        assert_eq!(g[SIZE]["class_type"], "GetImageSize");
        assert_eq!(g[SIZE]["inputs"]["image"], json!(["fit_1", 0]));
        assert_eq!(take["width"], json!([SIZE, 0]));
        assert_eq!(take["height"], json!([SIZE, 1]));
    }

    #[test]
    fn a_model_of_the_first_family_is_sampled_in_its_steps() {
        let g = graph(&stepped(), &still(Some("frame.png"), &[]));
        assert_eq!(g[UNET]["inputs"]["unet_name"], "image-a.safetensors");
        assert_eq!(g[TEXT_ENCODER]["inputs"]["clip_name"], "te.safetensors");
        assert_eq!(g[TEXT_ENCODER]["inputs"]["type"], "minimax");
        assert_eq!(g[VAE]["inputs"]["vae_name"], "image-a-vae.safetensors");
        assert_eq!(g[SAMPLED]["class_type"], "KSampler");
        let sampler = &g[SAMPLED]["inputs"];
        assert_eq!(sampler["model"], json!([UNET, 0]));
        assert_eq!(sampler["seed"], 7);
        assert_eq!(sampler["steps"], 6);
        assert_eq!(sampler["cfg"], 1.0);
        assert_eq!(sampler["sampler_name"], "euler");
        assert_eq!(sampler["scheduler"], "simple");
        assert_eq!(sampler["positive"], json!([TAKE, 0]));
        assert_eq!(sampler["negative"], json!(["zero", 0]));
        assert_eq!(sampler["latent_image"], json!([TAKE, 1]));
        assert_eq!(g["zero"]["inputs"]["conditioning"], json!([TAKE, 0]));
        assert_eq!(g["126"]["inputs"]["samples"], json!([SAMPLED, 0]));
        assert_eq!(g["126"]["inputs"]["vae"], json!([VAE, 0]));
        assert_eq!(g["9"]["class_type"], "SaveImage");
        assert_eq!(g["9"]["inputs"]["images"], json!(["126", 0]));
        assert_eq!(g["9"]["inputs"]["filename_prefix"], "video/desk/j1");
    }

    #[test]
    fn minimax_h3_image_chains_loras_into_every_step_sampler() {
        let mut choice = stepped();
        choice.loras = vec![
            config::Lora {
                file: "H3/H3_Image_Fidelity_E10.safetensors".into(),
                strength: 1.0,
            },
            config::Lora {
                file: "H3/extra.safetensors".into(),
                strength: 0.6,
            },
        ];
        let first = Still {
            prompt: "Step one.",
            prefix: "video/desk/j1_step1",
            then: &THEN[..1],
            ..still(Some("frame.png"), &[])
        };
        let g = graph(&choice, &first);
        let loras = of_class(&g, "LoraLoaderModelOnly");
        assert_eq!(
            loras.len(),
            2,
            "loaded once even across multiple steps: {:?}",
            classes(&g)
        );
        let first_lora = loras
            .iter()
            .find(|id| g[**id]["inputs"]["model"] == json!([UNET, 0]))
            .expect("first lora chains from UNETLoader");
        assert_eq!(
            g[*first_lora]["inputs"]["lora_name"],
            "H3/H3_Image_Fidelity_E10.safetensors"
        );
        assert_eq!(g[*first_lora]["inputs"]["strength_model"], 1.0);
        let second_lora = loras
            .iter()
            .find(|id| *id != first_lora)
            .expect("second lora");
        assert_eq!(g[*second_lora]["inputs"]["model"], json!([first_lora, 0]));
        assert_eq!(
            g[*second_lora]["inputs"]["lora_name"],
            "H3/extra.safetensors"
        );
        assert_eq!(g[*second_lora]["inputs"]["strength_model"], 0.6);
        assert_eq!(g[SAMPLED]["inputs"]["model"], json!([second_lora, 0]));
        assert_eq!(
            g[&of_step(SAMPLED, 2)]["inputs"]["model"],
            json!([second_lora, 0])
        );
        for (from, input, to) in links(&g) {
            assert!(g.get(&to).is_some(), "{from}.{input} leads to {to}");
        }
    }

    #[test]
    fn words_alone_make_a_still_in_the_shape_that_was_asked_for() {
        for choice in [stepped(), along_sigmas()] {
            let g = graph(&choice, &still(None, &[]));
            assert!(
                !classes(&g).contains(&"LoadImage"),
                "no picture is loaded: {:?}",
                classes(&g)
            );
            assert_eq!(g[SIZE]["class_type"], "ResolutionSelector");
            let size = &g[SIZE]["inputs"];
            assert_eq!(size["aspect_ratio"], "9:16 (Portrait Widescreen)");
            assert_eq!(size["megapixels"], choice.megapixels);
            assert_eq!(size["multiple"], 32);
            let take = &g[TAKE]["inputs"];
            assert_eq!(take["width"], json!([SIZE, 0]));
            assert_eq!(take["height"], json!([SIZE, 1]));
            assert!(take.get("images.image_1").is_none(), "{take}");
        }
    }

    #[test]
    fn reference_pictures_are_counted_on_from_the_picture_to_change() {
        let refs = ["hat.png".to_owned(), "room.png".to_owned()];
        let g = graph(&stepped(), &still(Some("frame.png"), &refs));
        let take = &g[TAKE]["inputs"];
        assert_eq!(take["images.image_1"], json!(["fit_1", 0]));
        assert_eq!(take["images.image_2"], json!(["fit_2", 0]));
        assert_eq!(take["images.image_3"], json!(["fit_3", 0]));
        assert_eq!(g["load_2"]["inputs"]["image"], "hat.png");
        assert_eq!(g["load_3"]["inputs"]["image"], "room.png");
        assert_eq!(
            g["fit_2"]["inputs"]["input"],
            json!(["load_2", 0]),
            "a reference picture is put on the grid at its own size"
        );
        assert!(
            g.get("scale_2").is_none(),
            "only the first is brought to size"
        );
    }

    #[test]
    fn reference_pictures_alone_start_the_count_and_the_shape_gives_the_size() {
        let refs = ["hat.png".to_owned()];
        for choice in [stepped(), along_sigmas()] {
            let g = graph(&choice, &still(None, &refs));
            assert_eq!(g["load_1"]["inputs"]["image"], "hat.png");
            assert!(g.get("scale_1").is_none(), "it is no picture to change");
            assert_eq!(g[SIZE]["class_type"], "ResolutionSelector");
            assert_eq!(g[TAKE]["inputs"]["width"], json!([SIZE, 0]));
        }
    }

    #[test]
    fn a_model_of_the_second_family_is_sampled_along_its_sigmas() {
        let refs = ["hat.png".to_owned()];
        let g = graph(&along_sigmas(), &still(Some("frame.png"), &refs));
        assert_eq!(g[UNET]["inputs"]["unet_name"], "image-b.safetensors");
        assert_eq!(
            g[TEXT_ENCODER]["inputs"]["clip_name"],
            "image-b-te.safetensors"
        );
        assert_eq!(g[VAE]["inputs"]["vae_name"], "image-b-vae.safetensors");
        assert_eq!(g[TAKE]["class_type"], "PH3ImageConditioning");
        let take = &g[TAKE]["inputs"];
        // the still is as large as the picture it changes, once that is brought to the
        // model's size: the node holds the reference pictures to the size it is told
        assert_eq!(g[SIZE]["class_type"], "GetImageSize");
        assert_eq!(g[SIZE]["inputs"]["image"], json!(["scale_1", 0]));
        assert_eq!(take["width"], json!([SIZE, 0]));
        assert_eq!(take["height"], json!([SIZE, 1]));
        assert_eq!(take["images.image_1"], json!(["scale_1", 0]));
        assert_eq!(g["scale_1"]["class_type"], "ImageScaleToTotalPixels");
        let scale = &g["scale_1"]["inputs"];
        assert_eq!(scale["image"], json!(["load_1", 0]));
        assert_eq!(scale["megapixels"], 4.0);
        assert_eq!(scale["resolution_steps"], 32);
        assert_eq!(scale["upscale_method"], "lanczos");
        assert_eq!(
            take["images.image_2"],
            json!(["load_2", 0]),
            "a reference picture as it is"
        );

        assert_eq!(g["shift"]["class_type"], "MiniMaxH3SigmaShift");
        assert_eq!(g["shift"]["inputs"]["model"], json!([UNET, 0]));
        assert_eq!(g["shift"]["inputs"]["shift_video"], 1.0);
        assert_eq!(g["shift"]["inputs"]["shift_audio"], 1.0);
        assert_eq!(g["130"]["inputs"]["model"], json!(["shift", 0]));
        assert_eq!(g["130"]["inputs"]["conditioning"], json!([TAKE, 0]));
        assert_eq!(g["128"]["class_type"], "ManualSigmas");
        assert_eq!(g["128"]["inputs"]["sigmas"], "1, 0.984753, 0.5, 0");
        assert_eq!(g["127"]["inputs"]["sampler_name"], "euler");
        assert_eq!(g["131"]["inputs"]["noise_seed"], 7);
        assert_eq!(g[SAMPLED]["class_type"], "SamplerCustomAdvanced");
        assert_eq!(g[SAMPLED]["inputs"]["sigmas"], json!(["128", 0]));
        assert_eq!(g[SAMPLED]["inputs"]["latent_image"], json!([TAKE, 1]));
        assert_eq!(g["9"]["inputs"]["filename_prefix"], "video/desk/j1");
    }

    #[test]
    fn every_link_leads_to_a_node_of_the_graph() {
        let refs = ["hat.png".to_owned(), "room.png".to_owned()];
        let none: [String; 0] = [];
        for choice in [stepped(), along_sigmas()] {
            for refs in [&none[..], &refs[..]] {
                for base in [None, Some("frame.png")] {
                    let g = graph(&choice, &still(base, refs));
                    for (from, input, to) in links(&g) {
                        assert!(
                            g.get(&to).is_some(),
                            "{from}.{input} leads to a missing node {to}"
                        );
                    }
                }
            }
        }
    }

    /// A model of the third family: the fast one, sampled along sigmas, decoded by a pixel head.
    fn turbo() -> ImageChoice {
        ImageChoice {
            name: "画像 Q".into(),
            family: Family::QwenImage21,
            unet: "image-q.safetensors".into(),
            text_encoder: "image-q-te.safetensors".into(),
            vae: "image-q-vae.safetensors".into(),
            sampler: "euler".into(),
            steps: None,
            scheduler: None,
            sigmas: Some(vec![1.0, 0.978_453, 0.5, 0.0]),
            megapixels: 2.0,
            cfg: None,
            pixel_head: Some("head.safetensors".into()),
            loras: Vec::new(),
        }
    }

    /// One that is sampled in steps, led by the prompt, with `LoRAs`, and decoded by the VAE.
    fn full() -> ImageChoice {
        ImageChoice {
            name: "画像 Q 35".into(),
            unet: "image-q-full.safetensors".into(),
            steps: Some(35),
            scheduler: Some("simple".into()),
            sigmas: None,
            megapixels: 1.0,
            cfg: Some(5.0),
            pixel_head: None,
            loras: vec![
                config::Lora {
                    file: "sub/fast.safetensors".into(),
                    strength: 0.8,
                },
                config::Lora {
                    file: "look.safetensors".into(),
                    strength: 1.0,
                },
            ],
            ..turbo()
        }
    }

    /// The ids of the nodes of a class.
    fn of_class<'a>(graph: &'a Value, class: &str) -> Vec<&'a str> {
        let nodes = graph.as_object().expect("a graph is an object").iter();
        nodes
            .filter(|(_, node)| node["class_type"] == class)
            .map(|(id, _)| id.as_str())
            .collect()
    }

    /// The one node of a class.
    fn only<'a>(graph: &'a Value, class: &str) -> &'a Value {
        let ids = of_class(graph, class);
        assert_eq!(ids.len(), 1, "one {class} in {:?}", classes(graph));
        &graph[ids[0]]
    }

    #[test]
    fn a_model_of_the_third_family_takes_the_prompt_the_pictures_and_the_size() {
        let refs = ["hat.png".to_owned(), "room.png".to_owned()];
        let g = graph(&turbo(), &still(Some("frame.png"), &refs));
        assert_eq!(g[UNET]["class_type"], "UNETLoader");
        assert_eq!(g[UNET]["inputs"]["unet_name"], "image-q.safetensors");
        assert_eq!(
            g[TEXT_ENCODER]["inputs"]["clip_name"],
            "image-q-te.safetensors"
        );
        assert_eq!(g[TEXT_ENCODER]["inputs"]["type"], "qwen_image");
        assert_eq!(g[TAKE]["class_type"], "TextEncodeQwenImage21");
        let take = &g[TAKE]["inputs"];
        assert_eq!(take["clip"], json!([TEXT_ENCODER, 0]));
        assert_eq!(take["prompt"], "Make the cat white.");
        assert_eq!(
            take["negative_prompt"], "",
            "nothing leads away from it at cfg 1"
        );
        assert_eq!(take["resolution"], 1408, "2 megapixels");
        // the pictures as they are: the node brings each to the size it is told
        assert_eq!(take["images.image_1"], json!(["load_1", 0]));
        assert_eq!(take["images.image_2"], json!(["load_2", 0]));
        assert_eq!(take["images.image_3"], json!(["load_3", 0]));
        assert!(take.get("images.image_4").is_none(), "{take}");
        assert_eq!(g["load_1"]["inputs"]["image"], "frame.png");
        assert_eq!(g["load_3"]["inputs"]["image"], "room.png");
        assert!(
            !classes(&g)
                .iter()
                .any(|class| class.contains("Scale") || class.contains("Resize")),
            "{:?}",
            classes(&g)
        );
        // the pictures are read by the VAE, also where a pixel head makes the still
        assert_eq!(g[VAE]["inputs"]["vae_name"], "image-q-vae.safetensors");
        assert_eq!(take["vae"], json!([VAE, 0]));
        // the still is as large as the picture it changes: the node says how large that is
        assert_eq!(g[SAMPLED]["inputs"]["latent_image"], json!([TAKE, 2]));
        assert!(of_class(&g, "EmptyLatentImage").is_empty());
    }

    #[test]
    fn the_fast_model_is_sampled_along_its_sigmas_and_decoded_by_the_pixel_head() {
        let g = graph(&turbo(), &still(Some("frame.png"), &[]));
        // the model: loaded, cached, tapped
        let cache = only(&g, "QwenImage21Cache");
        assert_eq!(
            cache["inputs"],
            json!({"model": [UNET, 0], "device": "auto", "dtype": "default"})
        );
        let cached = of_class(&g, "QwenImage21Cache")[0];
        let tap = of_class(&g, "QwenImage21PixelHeadTap")[0];
        assert_eq!(g[tap]["inputs"], json!({"model": [cached, 0]}));
        assert!(of_class(&g, "LoraLoaderModelOnly").is_empty());
        let guider = only(&g, "CFGGuider");
        assert_eq!(guider["inputs"]["model"], json!([tap, 0]));
        assert_eq!(guider["inputs"]["positive"], json!([TAKE, 0]));
        assert_eq!(guider["inputs"]["negative"], json!([TAKE, 1]));
        assert_eq!(guider["inputs"]["cfg"], 1.0);
        // sampled along what is written down
        let sigmas = of_class(&g, "ManualSigmas")[0];
        assert_eq!(g[sigmas]["inputs"]["sigmas"], "1, 0.978453, 0.5, 0");
        assert!(of_class(&g, "BasicScheduler").is_empty());
        assert_eq!(g[SAMPLED]["class_type"], "SamplerCustomAdvanced");
        let sampled = &g[SAMPLED]["inputs"];
        assert_eq!(sampled["sigmas"], json!([sigmas, 0]));
        assert_eq!(sampled["guider"], json!([of_class(&g, "CFGGuider")[0], 0]));
        let noise = of_class(&g, "RandomNoise")[0];
        assert_eq!(sampled["noise"], json!([noise, 0]));
        assert_eq!(g[noise]["inputs"]["noise_seed"], 7);
        let select = of_class(&g, "KSamplerSelect")[0];
        assert_eq!(sampled["sampler"], json!([select, 0]));
        assert_eq!(g[select]["inputs"]["sampler_name"], "euler");
        // the picture comes from the pixel head, and not from the VAE
        let head = of_class(&g, "QwenImage21PixelHeadLoader")[0];
        assert_eq!(
            g[head]["inputs"],
            json!({"head_name": "head.safetensors", "precision": "bf16_trunk_fp32_out"})
        );
        let decode = of_class(&g, "QwenImage21PixelDecode")[0];
        assert_eq!(
            g[decode]["inputs"],
            json!({
                "samples": [SAMPLED, 0],
                "pixel_head": [head, 0],
                "pixel_tap": [tap, 1],
                "output_scale": "auto",
                "tile_mode": "auto",
            })
        );
        assert!(of_class(&g, "VAEDecode").is_empty());
        let save = only(&g, "SaveImage");
        assert_eq!(
            save["inputs"]["images"],
            json!([decode, 0]),
            "the picture without its alpha"
        );
        assert_eq!(save["inputs"]["filename_prefix"], "video/desk/j1");
    }

    #[test]
    fn a_model_in_steps_is_led_by_the_prompt_loaded_with_its_loras_and_decoded_by_the_vae() {
        let g = graph(&full(), &still(Some("frame.png"), &[]));
        // the LoRAs in their order, between the model and its cache
        let loras = of_class(&g, "LoraLoaderModelOnly");
        assert_eq!(loras.len(), 2);
        let first = loras
            .iter()
            .find(|id| g[**id]["inputs"]["model"] == json!([UNET, 0]))
            .expect("one is applied to the model as it is loaded");
        assert_eq!(g[*first]["inputs"]["lora_name"], "sub/fast.safetensors");
        assert_eq!(g[*first]["inputs"]["strength_model"], 0.8);
        let second = loras.iter().find(|id| *id != first).expect("two");
        assert_eq!(g[*second]["inputs"]["model"], json!([first, 0]));
        assert_eq!(g[*second]["inputs"]["lora_name"], "look.safetensors");
        assert_eq!(g[*second]["inputs"]["strength_model"], 1.0);
        let cached = of_class(&g, "QwenImage21Cache")[0];
        assert_eq!(g[cached]["inputs"]["model"], json!([second, 0]));
        // no pixel head: nothing taps the model
        assert!(of_class(&g, "QwenImage21PixelHeadTap").is_empty());
        assert!(of_class(&g, "QwenImage21PixelDecode").is_empty());
        let guider = only(&g, "CFGGuider");
        assert_eq!(guider["inputs"]["model"], json!([cached, 0]));
        assert_eq!(guider["inputs"]["cfg"], 5.0);
        assert_eq!(
            g[TAKE]["inputs"]["negative_prompt"], " ",
            "one space: an empty one would not lead away from anything"
        );
        assert_eq!(g[TAKE]["inputs"]["resolution"], 1024, "1 megapixel");
        // in steps, by the scheduler
        assert!(of_class(&g, "ManualSigmas").is_empty());
        let scheduler = of_class(&g, "BasicScheduler")[0];
        assert_eq!(
            g[scheduler]["inputs"],
            json!({"model": [cached, 0], "scheduler": "simple", "steps": 35, "denoise": 1.0})
        );
        assert_eq!(g[SAMPLED]["inputs"]["sigmas"], json!([scheduler, 0]));
        // the VAE makes the picture, and what it makes is saved without its alpha
        let decode = of_class(&g, "VAEDecode")[0];
        assert_eq!(
            g[decode]["inputs"],
            json!({"samples": [SAMPLED, 0], "vae": [VAE, 0]})
        );
        let opaque = of_class(&g, "SplitImageWithAlpha")[0];
        assert_eq!(g[opaque]["inputs"], json!({"image": [decode, 0]}));
        assert_eq!(
            only(&g, "SaveImage")["inputs"]["images"],
            json!([opaque, 0])
        );
    }

    #[test]
    fn words_alone_make_a_still_of_the_third_family_in_the_shape_that_was_asked_for() {
        let refs = ["hat.png".to_owned()];
        let none: [String; 0] = [];
        for refs in [&none[..], &refs[..]] {
            let g = graph(&turbo(), &still(None, refs));
            let empty = of_class(&g, "EmptyLatentImage")[0];
            assert_eq!(
                g[empty]["inputs"],
                json!({"width": 1056, "height": 1888, "batch_size": 1}),
                "tall, 2 megapixels"
            );
            assert_eq!(g[SAMPLED]["inputs"]["latent_image"], json!([empty, 0]));
            let take = &g[TAKE]["inputs"];
            assert_eq!(take["images.image_1"].is_null(), refs.is_empty(), "{take}");
            // no picture, nothing for the VAE to read: the pixel head needs none
            assert_eq!(take.get("vae").is_none(), refs.is_empty(), "{take}");
            assert_eq!(of_class(&g, "VAELoader").is_empty(), refs.is_empty());
        }
        // decoded by the VAE, it is loaded whatever comes with the words
        let g = graph(&full(), &still(None, &[]));
        assert_eq!(
            only(&g, "VAELoader")["inputs"]["vae_name"],
            "image-q-vae.safetensors"
        );
        assert!(g[TAKE]["inputs"].get("vae").is_none(), "no picture to read");
    }

    #[test]
    fn a_shape_is_sized_like_a_picture_of_that_shape() {
        assert_eq!(size(Shape::Square, 1024), (1024, 1024));
        assert_eq!(
            size(Shape::Wide, 1408),
            (1888, 1056),
            "as a frame of a video comes out"
        );
        assert_eq!(size(Shape::Tall, 1408), (1056, 1888));
        assert_eq!(size(Shape::Wide, 2048), (2720, 1536));
        assert_eq!(size(Shape::Square, 512), (512, 512));
        // a side that falls between two lines of the grid goes to the even one, as the
        // node rounds
        assert_eq!(size(Shape::Wide, 704), (928, 512));
        assert_eq!(size(Shape::Tall, 1216), (896, 1632));
        assert_eq!(size(Shape::Wide, 1728), (2304, 1280));
    }

    #[test]
    fn every_link_of_a_graph_of_the_third_family_leads_to_a_node() {
        let refs = ["hat.png".to_owned(), "room.png".to_owned()];
        let none: [String; 0] = [];
        let mut sigmas_and_vae = turbo();
        sigmas_and_vae.pixel_head = None;
        let mut steps_and_head = full();
        steps_and_head.pixel_head = Some("head.safetensors".into());
        for choice in [turbo(), full(), sigmas_and_vae, steps_and_head] {
            for refs in [&none[..], &refs[..]] {
                for base in [None, Some("frame.png")] {
                    let g = graph(&choice, &still(base, refs));
                    for (from, input, to) in links(&g) {
                        assert!(
                            g.get(&to).is_some(),
                            "{from}.{input} leads to a missing node {to}"
                        );
                    }
                    assert_eq!(of_class(&g, "SaveImage").len(), 1);
                    assert_eq!(of_class(&g, "UNETLoader").len(), 1);
                }
            }
        }
    }

    /// The node a link leads to.
    fn to(link: &Value) -> &str {
        link[0].as_str().expect("a link names a node")
    }

    /// Whether node `from` takes, directly or through other nodes, anything of node `wanted`.
    fn reaches(graph: &Value, from: &str, wanted: &str) -> bool {
        let mut seen = Vec::new();
        let mut open = vec![from.to_owned()];
        while let Some(id) = open.pop() {
            if id == wanted {
                return true;
            }
            if seen.contains(&id) {
                continue;
            }
            for value in graph[&id]["inputs"].as_object().expect("inputs").values() {
                if let Some([node, _]) = value.as_array().map(Vec::as_slice) {
                    open.push(node.as_str().expect("id").to_owned());
                }
            }
            seen.push(id);
        }
        false
    }

    /// The file of the picture a link leads to through the nodes that size it.
    fn loaded(graph: &Value, link: &Value) -> String {
        let mut id = to(link).to_owned();
        loop {
            let node = &graph[&id];
            if node["class_type"] == "LoadImage" {
                return node["inputs"]["image"].as_str().expect("a file").to_owned();
            }
            let inputs = &node["inputs"];
            let next = inputs.get("input").or_else(|| inputs.get("image"));
            id = to(next.unwrap_or_else(|| panic!("{id} loads nothing: {node}"))).to_owned();
        }
    }

    const THEN: [Then; 2] = [
        Then {
            prompt: "Step two.",
            refs: &[],
            prefix: "video/desk/j1_step2",
        },
        Then {
            prompt: "Step three.",
            refs: &[],
            prefix: "video/desk/j1",
        },
    ];

    /// The node of the class `conditioning` of a graph that carries `prompt`, and the save
    /// that saves under `prefix`: one each.
    fn step_of<'a>(
        g: &'a Value,
        conditioning: &str,
        prompt: &str,
        prefix: &str,
    ) -> (&'a str, &'a str) {
        let conditioned = of_class(g, conditioning);
        let conditioned: Vec<&str> = conditioned
            .into_iter()
            .filter(|id| g[*id]["inputs"]["prompt"] == prompt)
            .collect();
        assert_eq!(conditioned.len(), 1, "{prompt}");
        let kept = of_class(g, "SaveImage");
        let kept: Vec<&str> = kept
            .into_iter()
            .filter(|id| g[*id]["inputs"]["filename_prefix"] == prefix)
            .collect();
        assert_eq!(kept.len(), 1, "{prefix}");
        (conditioned[0], kept[0])
    }

    #[test]
    fn steps_are_sampled_one_after_the_other_each_from_the_picture_the_one_before_made() {
        let sea = ["sea.png".to_owned()];
        let then = [
            Then {
                refs: &sea,
                ..THEN[0].clone()
            },
            THEN[1].clone(),
        ];
        let hat = ["hat.png".to_owned()];
        let nodes_of = |family: Family| match family {
            Family::MinimaxH3Image => ("MiniMaxH3ImageConditioning", "KSampler"),
            Family::PH3Image => ("PH3ImageConditioning", "SamplerCustomAdvanced"),
            Family::QwenImage21 => ("TextEncodeQwenImage21", "SamplerCustomAdvanced"),
        };
        for choice in [stepped(), along_sigmas(), turbo(), full()] {
            for base in [Some("frame.png"), None] {
                let first = Still {
                    prompt: "Step one.",
                    prefix: "video/desk/j1_step1",
                    then: &then,
                    ..still(base, &hat)
                };
                let g = graph(&choice, &first);
                let said = format!("{} {base:?}", choice.name);
                let (conditioning, sampler) = nodes_of(choice.family);
                assert_eq!(of_class(&g, sampler).len(), 3, "{said}");
                assert_eq!(of_class(&g, "SaveImage").len(), 3, "{said}");
                for loader in ["UNETLoader", "CLIPLoader", "VAELoader"] {
                    assert_eq!(of_class(&g, loader).len(), 1, "{said}: one {loader}");
                }
                // a noise of its own for each step: the take's seed, then one on for each
                for (k, seed) in [(1, 7), (2, 8), (3, 9)] {
                    assert_eq!(seed_of(&g, k), seed, "{said}: the seed of step {k}");
                }
                assert_eq!(graph(&choice, &first), g, "{said}: sent again, the same");
                // one conditioning and one save for each step, in their order
                let steps = [
                    step_of(&g, conditioning, "Step one.", "video/desk/j1_step1"),
                    step_of(&g, conditioning, "Step two.", "video/desk/j1_step2"),
                    step_of(&g, conditioning, "Step three.", "video/desk/j1"),
                ];
                for (k, (made, kept)) in steps.iter().enumerate() {
                    assert!(reaches(&g, kept, made), "{said}: step {} saves", k + 1);
                    if let Some((later, _)) = steps.get(k + 1) {
                        assert!(!reaches(&g, kept, later), "{said}: step {} first", k + 1);
                        if choice.pixel_head.is_some() {
                            continue; // the VAE hands the next step its picture: below
                        }
                        // the next step changes what this one made, at the size it has
                        assert_eq!(
                            g[*later]["inputs"]["images.image_1"],
                            g[*kept]["inputs"]["images"],
                            "{said}: step {} changes the picture of step {}",
                            k + 2,
                            k + 1
                        );
                    }
                }
                // each step with its own reference pictures
                let first = &g[steps[0].0]["inputs"];
                let hat_at = format!("images.image_{}", 1 + usize::from(base.is_some()));
                assert_eq!(loaded(&g, &first[hat_at]), "hat.png", "{said}");
                if base.is_some() {
                    assert_eq!(loaded(&g, &first["images.image_1"]), "frame.png", "{said}");
                }
                let second = &g[steps[1].0]["inputs"];
                assert_eq!(loaded(&g, &second["images.image_2"]), "sea.png", "{said}");
                assert!(second.get("images.image_3").is_none(), "{said}: {second}");
                let third = &g[steps[2].0]["inputs"];
                assert!(third.get("images.image_2").is_none(), "{said}: {third}");
                for (from, input, to) in links(&g) {
                    assert!(g.get(&to).is_some(), "{said}: {from}.{input} leads to {to}");
                }
            }
        }
    }

    /// The seed of the noise step `k` is sampled from.
    fn seed_of(g: &Value, k: usize) -> u64 {
        let sampler = &g[&of_step(SAMPLED, k)]["inputs"];
        let seed = sampler.get("seed").unwrap_or_else(|| {
            let noise = &g[to(&sampler["noise"])];
            assert_eq!(noise["class_type"], "RandomNoise", "{noise}");
            &noise["inputs"]["noise_seed"]
        });
        seed.as_u64().expect("a seed")
    }

    #[test]
    fn the_step_after_the_largest_seed_goes_round_to_nought() {
        for choice in [stepped(), along_sigmas(), turbo(), full()] {
            let largest = Still {
                seed: crate::job::SEEDS - 1,
                then: &THEN[..1],
                ..still(Some("frame.png"), &[])
            };
            let g = graph(&choice, &largest);
            assert_eq!(seed_of(&g, 1), crate::job::SEEDS - 1, "{}", choice.name);
            assert_eq!(seed_of(&g, 2), 0, "{}", choice.name);
        }
    }

    #[test]
    fn a_pixel_head_saves_each_step_and_the_vae_hands_its_picture_to_the_next() {
        let first = Still {
            prompt: "Step one.",
            prefix: "video/desk/j1_step1",
            then: &THEN,
            ..still(Some("frame.png"), &[])
        };
        let g = graph(&turbo(), &first);
        let taken = "TextEncodeQwenImage21";
        let steps = [
            step_of(&g, taken, "Step one.", "video/desk/j1_step1"),
            step_of(&g, taken, "Step two.", "video/desk/j1_step2"),
            step_of(&g, taken, "Step three.", "video/desk/j1"),
        ];
        for (k, (_, kept)) in steps.iter().enumerate() {
            let (k, sampled) = (k + 1, of_step(SAMPLED, k + 1));
            let saved = &g[to(&g[*kept]["inputs"]["images"])];
            assert_eq!(saved["class_type"], "QwenImage21PixelDecode", "step {k}");
            assert_eq!(saved["inputs"]["samples"], json!([sampled, 0]));
            let Some((later, _)) = steps.get(k) else {
                continue;
            };
            let handed = &g[*later]["inputs"]["images.image_1"];
            assert_eq!(handed[1], 0, "step {k}");
            let opaque = &g[to(handed)];
            assert_eq!(opaque["class_type"], "SplitImageWithAlpha", "step {k}");
            let decoded = &g[to(&opaque["inputs"]["image"])];
            assert_eq!(
                decoded["class_type"], "VAEDecode",
                "the step after {k} changes what the VAE made of it"
            );
            assert_eq!(
                decoded["inputs"],
                json!({"samples": [sampled, 0], "vae": [VAE, 0]})
            );
        }
        assert_eq!(
            of_class(&g, "VAEDecode").len(),
            2,
            "none for the last step, which hands on nothing"
        );
        assert_eq!(of_class(&g, "SplitImageWithAlpha").len(), 2);
    }

    #[test]
    fn kandinsky_still_upscale_graph_wires_loader_vae_upscale_and_save() {
        let cfg = StillUpscale {
            model: "kandinsky_imagesr_2.0.safetensors".into(),
            vae: "ae.safetensors".into(),
            factor: 2,
            creativity: 4,
            overlap: 0.25,
            tile_batch_size: 1,
            weight_dtype: "fp8_e4m3fn".into(),
        };
        let g = upscale_graph(&cfg, "src.png", "video/desk/j1-t2");
        assert_eq!(g["load"]["class_type"], "LoadImage");
        assert_eq!(g["load"]["inputs"]["image"], "src.png");
        assert_eq!(g["vae"]["class_type"], "VAELoader");
        assert_eq!(g["vae"]["inputs"]["vae_name"], "ae.safetensors");
        assert_eq!(g["sr_model"]["class_type"], "KandinskySRModelLoader");
        assert_eq!(
            g["sr_model"]["inputs"]["model_name"],
            "kandinsky_imagesr_2.0.safetensors"
        );
        assert_eq!(g["sr_model"]["inputs"]["weight_dtype"], "fp8_e4m3fn");
        assert_eq!(g["upscale"]["class_type"], "KandinskySRUpscale");
        assert_eq!(g["upscale"]["inputs"]["upscale_factor"], "2");
        assert_eq!(g["upscale"]["inputs"]["creativity"], 4);
        assert_eq!(g["upscale"]["inputs"]["sr_model"], json!(["sr_model", 0]));
        assert_eq!(g["upscale"]["inputs"]["vae"], json!(["vae", 0]));
        assert_eq!(g["upscale"]["inputs"]["image"], json!(["load", 0]));
        assert_eq!(g["9"]["class_type"], "SaveImage");
        assert_eq!(g["9"]["inputs"]["images"], json!(["upscale", 0]));
        assert_eq!(g["9"]["inputs"]["filename_prefix"], "video/desk/j1-t2");
    }

    #[test]
    fn ben3_background_removal_graph_wires_load_remove_and_save() {
        let cfg = StillBackgroundRemoval {
            model: "ben3.pth".into(),
            background: "transparent".into(),
            precision: "fp16".into(),
        };
        let g = background_removal_graph(&cfg, "src.png", "video/desk/j1-t2");
        assert_eq!(g["load"]["class_type"], "LoadImage");
        assert_eq!(g["load"]["inputs"]["image"], "src.png");
        assert_eq!(g["bg_remove"]["class_type"], "BEN3RemoveBackground");
        assert_eq!(g["bg_remove"]["inputs"]["image"], json!(["load", 0]));
        assert_eq!(g["bg_remove"]["inputs"]["model_name"], "ben3.pth");
        assert_eq!(g["bg_remove"]["inputs"]["background"], "transparent");
        assert_eq!(g["bg_remove"]["inputs"]["batch_size"], 1);
        assert_eq!(g["bg_remove"]["inputs"]["precision"], "fp16");
        assert_eq!(g["9"]["class_type"], "SaveImage");
        assert_eq!(g["9"]["inputs"]["images"], json!(["bg_remove", 0]));
        assert_eq!(g["9"]["inputs"]["filename_prefix"], "video/desk/j1-t2");
    }
}
