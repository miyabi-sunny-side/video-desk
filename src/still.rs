//! One still as ComfyUI is asked for it: the graph of nodes, wired like the workflows of the
//! families of image models.
//!
//! All take a prompt and pictures the prompt names by their tags, `<Picture 1>`,
//! `<Picture 2>`, ... or `<image1>`, `<image2>`, ... ([`Family::tags`]): the picture to
//! change is the first, the reference pictures follow. With a picture to change the still
//! has its shape, at the size of the model; without one it is made from the words alone, in
//! the shape that was asked for.
use crate::{
    config::{self, Family, ImageChoice},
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
    /// Where ComfyUI saves, without the counter and the extension.
    pub prefix: &'a str,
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

/// The models, and the size of a still that is made from words alone.
fn loaders(g: &mut Map<String, Value>, choice: &ImageChoice, still: &Still) {
    node(
        g,
        UNET,
        "UNETLoader",
        json!({"unet_name": choice.unet, "weight_dtype": "default"}),
    );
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

/// The prompt and the pictures as the model of the family takes them (`take`), and the
/// sampler that makes the still of them.
fn sampler(g: &mut Map<String, Value>, choice: &ImageChoice, still: &Still, take: Value) {
    match choice.family {
        // has a graph of its own: [`qwen`]
        Family::QwenImage21 => {}
        Family::MinimaxH3Image => {
            node(g, TAKE, "MiniMaxH3ImageConditioning", take);
            node(
                g,
                "zero",
                "ConditioningZeroOut",
                json!({"conditioning": link(TAKE, 0)}),
            );
            node(
                g,
                SAMPLED,
                "KSampler",
                json!({
                    "model": link(UNET, 0),
                    "seed": still.seed,
                    "steps": choice.steps.unwrap_or(1),
                    "cfg": 1.0,
                    "sampler_name": choice.sampler,
                    "scheduler": choice.scheduler.as_deref().unwrap_or("simple"),
                    "positive": link(TAKE, 0),
                    "negative": link("zero", 0),
                    "latent_image": link(TAKE, 1),
                    "denoise": 1.0,
                }),
            );
        }
        Family::PH3Image => {
            node(g, TAKE, "PH3ImageConditioning", take);
            node(
                g,
                "shift",
                "MiniMaxH3SigmaShift",
                json!({"model": link(UNET, 0), "shift_video": 1.0, "shift_audio": 1.0}),
            );
            node(
                g,
                "130",
                "BasicGuider",
                json!({"model": link("shift", 0), "conditioning": link(TAKE, 0)}),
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
            node(g, "131", "RandomNoise", json!({"noise_seed": still.seed}));
            node(
                g,
                SAMPLED,
                "SamplerCustomAdvanced",
                json!({
                    "noise": link("131", 0),
                    "guider": link("130", 0),
                    "sampler": link("127", 0),
                    "sigmas": link("128", 0),
                    "latent_image": link(TAKE, 1),
                }),
            );
        }
    }
}

/// The graph for `POST /prompt`: `still`, made with the image model `choice`.
#[must_use]
pub fn graph(choice: &ImageChoice, still: &Still) -> Value {
    let mut g = Map::new();
    if choice.family == Family::QwenImage21 {
        qwen(&mut g, choice, still);
        return Value::Object(g);
    }
    loaders(&mut g, choice, still);
    let taken = pictures(&mut g, choice, still);
    // With a picture to change the still has its size; without one, the size of the shape.
    // The size is named to both families: left to the node, `PH3ImageConditioning` would
    // make the still as large as the picture all the same, but take in every reference
    // picture at up to its own largest size, whatever the size of the still.
    if still.base.is_some() {
        node(&mut g, SIZE, "GetImageSize", json!({"image": taken[0]}));
    }
    let (width, height) = (link(SIZE, 0), link(SIZE, 1));
    let mut take = json!({
        "clip": link(TEXT_ENCODER, 0),
        "vae": link(VAE, 0),
        "prompt": still.prompt,
        "width": width,
        "height": height,
    });
    for (n, picture) in taken.into_iter().enumerate() {
        take[format!("images.image_{}", n + 1)] = picture;
    }
    sampler(&mut g, choice, still, take);
    node(
        &mut g,
        "126",
        "VAEDecode",
        json!({"samples": link(SAMPLED, 0), "vae": link(VAE, 0)}),
    );
    node(
        &mut g,
        "9",
        "SaveImage",
        json!({"images": link("126", 0), "filename_prefix": still.prefix}),
    );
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
    let mut model = link(UNET, 0);
    for (n, lora) in choice.loras.iter().enumerate() {
        let id = format!("lora_{}", n + 1);
        node(
            g,
            &id,
            "LoraLoaderModelOnly",
            json!({"model": model, "lora_name": lora.file, "strength_model": lora.strength}),
        );
        model = link(&id, 0);
    }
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
    // the VAE reads the pictures, and makes the still where no pixel head does
    if !pictures.is_empty() || choice.pixel_head.is_none() {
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
fn qwen(g: &mut Map<String, Value>, choice: &ImageChoice, still: &Still) {
    const GUIDER: &str = "130";
    const SIGMAS: &str = "128";
    const DECODED: &str = "126";
    let cfg = choice.cfg.unwrap_or(1.0);
    let (cached, model) = qwen_model(g, choice);
    let latent = qwen_take(g, choice, still, cfg);
    node(
        g,
        GUIDER,
        "CFGGuider",
        json!({
            "model": model,
            "positive": link(TAKE, 0),
            "negative": link(TAKE, 1),
            "cfg": cfg,
        }),
    );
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
    node(g, "131", "RandomNoise", json!({"noise_seed": still.seed}));
    node(
        g,
        SAMPLED,
        "SamplerCustomAdvanced",
        json!({
            "noise": link("131", 0),
            "guider": link(GUIDER, 0),
            "sampler": link("127", 0),
            "sigmas": link(SIGMAS, 0),
            "latent_image": latent,
        }),
    );

    // the picture, without its alpha: the model makes one, and a still is not see-through
    let picture = if let Some(head) = &choice.pixel_head {
        node(
            g,
            "head",
            "QwenImage21PixelHeadLoader",
            json!({"head_name": head, "precision": "bf16_trunk_fp32_out"}),
        );
        node(
            g,
            DECODED,
            "QwenImage21PixelDecode",
            json!({
                "samples": link(SAMPLED, 0),
                "pixel_head": link("head", 0),
                "pixel_tap": link("tap", 1),
                "output_scale": "auto",
                "tile_mode": "auto",
            }),
        );
        link(DECODED, 0)
    } else {
        node(
            g,
            DECODED,
            "VAEDecode",
            json!({"samples": link(SAMPLED, 0), "vae": link(VAE, 0)}),
        );
        node(
            g,
            "opaque",
            "SplitImageWithAlpha",
            json!({"image": link(DECODED, 0)}),
        );
        link("opaque", 0)
    };
    node(
        g,
        "9",
        "SaveImage",
        json!({"images": picture, "filename_prefix": still.prefix}),
    );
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
}
