//! One still as ComfyUI is asked for it: the graph of nodes, wired like the workflows of the
//! two families of image models.
//!
//! Both take a prompt and pictures the prompt calls `<Picture 1>`, `<Picture 2>`, ...: the
//! picture to change is the first, the reference pictures follow. With a picture to change
//! the still has its shape, at the size of the model; without one it is made from the words
//! alone, in the shape that was asked for.
use crate::{
    config::{Family, ImageChoice},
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
}
