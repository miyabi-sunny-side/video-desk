//! One video as ComfyUI is asked for it: the graph of nodes, wired like the saved workflows.
use crate::config::{Choice, Model};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

pub const FPS: u32 = 24;

/// The number of frames for `seconds`. H3 takes lengths of 17k + 5 frames; this is the shortest
/// one that covers the time. Where that would make the video more than half again as long as
/// asked, it is the one below: one second is 22 frames (0.92 s), not 39 (1.6 s).
#[must_use]
pub fn frames(seconds: u32) -> u32 {
    let asked = seconds * FPS;
    let covering = asked.saturating_sub(5).div_ceil(17) * 17 + 5;
    if covering * 2 > asked * 3 && covering > 22 {
        covering - 17
    } else {
        covering
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    #[default]
    Wide,
    Tall,
    Square,
}

impl Shape {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "wide" => Some(Self::Wide),
            "tall" => Some(Self::Tall),
            "square" => Some(Self::Square),
            _ => None,
        }
    }

    /// The shape nearest to a picture of `width` by `height`: square unless one side is
    /// longer than the other by more than a seventh.
    #[must_use]
    pub fn of(width: u32, height: u32) -> Self {
        let (width, height) = (u64::from(width), u64::from(height));
        if width * 7 > height * 8 {
            Self::Wide
        } else if height * 7 > width * 8 {
            Self::Tall
        } else {
            Self::Square
        }
    }

    /// The name ComfyUI's `ResolutionSelector` knows the shape by.
    #[must_use]
    pub fn aspect(self) -> &'static str {
        match self {
            Self::Wide => "16:9 (Widescreen)",
            Self::Tall => "9:16 (Portrait Widescreen)",
            Self::Square => "1:1 (Square)",
        }
    }

    /// How the shape is told to the LLM.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::Wide => "16:9, landscape",
            Self::Tall => "9:16, portrait",
            Self::Square => "1:1, square",
        }
    }
}

/// What one video is made from. The pictures are names ComfyUI knows (already uploaded).
#[derive(Debug, Clone, PartialEq)]
pub struct Shot<'a> {
    pub prompt: &'a str,
    pub seed: u64,
    pub seconds: u32,
    pub shape: Shape,
    pub megapixels: f64,
    pub first: Option<&'a str>,
    pub last: Option<&'a str>,
    /// Reference pictures; the prompt calls them `<Picture 1>`, `<Picture 2>`, ...
    pub refs: &'a [String],
    /// Where ComfyUI saves, without the counter and the extension.
    pub prefix: &'a str,
}

const UNET: &str = "136";
const TEXT_ENCODER: &str = "137";
const AUDIO_VAE: &str = "124";
const SIZE: &str = "115";
const TAKE: &str = "133";
const VIDEO_VAE: &str = "123";
const VOLUME: &str = "volume";

fn link(node: &str, slot: u32) -> Value {
    json!([node, slot])
}

fn node(graph: &mut Map<String, Value>, id: &str, class: &str, inputs: Value) {
    let mut node = Map::new();
    node.insert("class_type".into(), class.into());
    node.insert("inputs".into(), inputs);
    graph.insert(id.into(), Value::Object(node));
}

/// Loads a picture and fits it to the frame, cropping around the centre.
fn frame(graph: &mut Map<String, Value>, key: &str, image: &str) -> Value {
    let (load, fit) = (format!("load_{key}"), format!("fit_{key}"));
    node(graph, &load, "LoadImage", json!({"image": image}));
    node(
        graph,
        &fit,
        "ResizeImageMaskNode",
        json!({
            "input": link(&load, 0),
            "resize_type": "scale dimensions",
            "resize_type.width": link(SIZE, 0),
            "resize_type.height": link(SIZE, 1),
            "resize_type.crop": "center",
            // nearest-exact turns the edges of a large picture into steps
            "scale_method": "area",
        }),
    );
    link(&fit, 0)
}

/// The models and the size of the frame.
fn loaders(g: &mut Map<String, Value>, model: &Model, choice: &Choice, shot: &Shot) {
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
        json!({"clip_name": model.text_encoder, "type": "minimax", "device": "default"}),
    );
    node(
        g,
        VIDEO_VAE,
        "VAELoader",
        json!({"vae_name": model.video_vae}),
    );
    node(
        g,
        AUDIO_VAE,
        "VAELoader",
        json!({"vae_name": model.audio_vae}),
    );
    node(
        g,
        SIZE,
        "ResolutionSelector",
        json!({"aspect_ratio": shot.shape.aspect(), "megapixels": shot.megapixels, "multiple": 32}),
    );
}

/// The prompt and the pictures. Answers with the conditioning the sampler is guided by.
///
/// Without reference pictures the first and last pictures go to `MiniMaxH3ImageToVideo`. With
/// them `MiniMaxH3ReferenceToVideo` takes the references, and the first and last pictures are
/// pinned to frame 0 and frame -1 with `MiniMaxH3AddGuide`.
fn take(g: &mut Map<String, Value>, shot: &Shot) -> Value {
    let mut take = json!({
        "clip": link(TEXT_ENCODER, 0),
        "vae": link(VIDEO_VAE, 0),
        "prompt": shot.prompt,
        "width": link(SIZE, 0),
        "height": link(SIZE, 1),
        "length": frames(shot.seconds),
    });
    if shot.refs.is_empty() {
        if let Some(first) = shot.first {
            take["first_frame"] = frame(g, "first", first);
        }
        if let Some(last) = shot.last {
            take["last_frame"] = frame(g, "last", last);
        }
        node(g, TAKE, "MiniMaxH3ImageToVideo", take);
        return link(TAKE, 0);
    }
    for (n, image) in shot.refs.iter().enumerate() {
        let load = format!("load_ref{}", n + 1);
        node(g, &load, "LoadImage", json!({"image": image}));
        // the node names its pictures from 0 (ref_image_0 is <Picture 1>)
        take[format!("ref_images.ref_image_{n}")] = link(&load, 0);
    }
    take["ref_image_size"] = json!("match");
    node(g, TAKE, "MiniMaxH3ReferenceToVideo", take);
    let mut conditioning = link(TAKE, 0);
    for (key, index, image) in [("first", 0, shot.first), ("last", -1, shot.last)] {
        let Some(image) = image else { continue };
        let picture = frame(g, key, image);
        let guide = format!("pin_{key}");
        node(
            g,
            &guide,
            "MiniMaxH3AddGuide",
            json!({
                "positive": conditioning,
                "latent": link(TAKE, 1),
                "frame_idx": index,
                "vae": link(VIDEO_VAE, 0),
                "image": picture,
            }),
        );
        conditioning = link(&guide, 0);
    }
    conditioning
}

/// The sound `decoded` turned up or down by `volume_db`. At 0 it is left as it is, and the
/// graph is the one of a model that has no volume of its own.
fn sound(g: &mut Map<String, Value>, volume_db: i32, decoded: Value) -> Value {
    if volume_db == 0 {
        return decoded;
    }
    node(
        g,
        VOLUME,
        "AudioAdjustVolume",
        json!({"audio": decoded, "volume": volume_db}),
    );
    link(VOLUME, 0)
}

/// The graph for `POST /prompt`: `shot`, made with the video model `choice` and the files
/// every choice shares.
#[must_use]
pub fn graph(model: &Model, choice: &Choice, shot: &Shot) -> Value {
    let mut g = Map::new();
    loaders(&mut g, model, choice, shot);
    let conditioning = take(&mut g, shot);
    node(
        &mut g,
        "130",
        "BasicGuider",
        json!({"model": link(UNET, 0), "conditioning": conditioning}),
    );
    node(
        &mut g,
        "128",
        "BasicScheduler",
        json!({"model": link(UNET, 0), "scheduler": choice.scheduler, "steps": choice.steps, "denoise": 1.0}),
    );
    node(
        &mut g,
        "127",
        "KSamplerSelect",
        json!({"sampler_name": choice.sampler}),
    );
    node(
        &mut g,
        "131",
        "RandomNoise",
        json!({"noise_seed": shot.seed}),
    );
    node(
        &mut g,
        "129",
        "SamplerCustomAdvanced",
        json!({
            "noise": link("131", 0),
            "guider": link("130", 0),
            "sampler": link("127", 0),
            "sigmas": link("128", 0),
            "latent_image": link(TAKE, 1),
        }),
    );
    node(
        &mut g,
        "126",
        "VAEDecode",
        json!({"samples": link("129", 0), "vae": link(VIDEO_VAE, 0)}),
    );
    node(
        &mut g,
        "125",
        "VAEDecodeAudio",
        json!({"samples": link("129", 0), "vae": link(AUDIO_VAE, 0)}),
    );
    let audio = sound(&mut g, choice.volume_db, link("125", 0));
    node(
        &mut g,
        "132",
        "CreateVideo",
        json!({"images": link("126", 0), "audio": audio, "fps": f64::from(FPS), "bit_depth": 8}),
    );
    node(
        &mut g,
        "92",
        "SaveVideo",
        json!({"video": link("132", 0), "filename_prefix": shot.prefix, "format": "auto", "format.codec": "auto"}),
    );
    Value::Object(g)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(unet: &str, steps: u32, sampler: &str, scheduler: &str) -> Choice {
        Choice {
            name: unet.into(),
            unet: unet.into(),
            steps,
            sampler: sampler.into(),
            scheduler: scheduler.into(),
            volume_db: 0,
        }
    }

    /// The graph for `shot`, made with the first of two models on offer.
    fn graph(shot: &Shot) -> Value {
        super::graph(&model(), &model().choices[0], shot)
    }

    fn model() -> Model {
        Model {
            text_encoder: "te.safetensors".into(),
            video_vae: "vae.safetensors".into(),
            audio_vae: "audio.safetensors".into(),
            choices: vec![
                choice("unet.safetensors", 8, "euler", "simple"),
                choice("model-b.safetensors", 20, "lcm", "beta"),
            ],
            formerly: crate::config::Formerly::new(),
        }
    }

    fn shot<'a>(first: Option<&'a str>, last: Option<&'a str>, refs: &'a [String]) -> Shot<'a> {
        Shot {
            prompt: "a cat",
            seed: 7,
            seconds: 5,
            shape: Shape::Wide,
            megapixels: 0.4,
            first,
            last,
            refs,
            prefix: "video/desk/j1",
        }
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
    fn the_length_is_the_shortest_17k_plus_5_that_covers_the_time() {
        for (seconds, expected) in [(2, 56), (3, 73), (5, 124), (8, 192), (10, 243), (15, 362)] {
            assert_eq!(frames(seconds), expected, "{seconds} s");
        }
        for seconds in 2..=crate::config::MAX_SECONDS {
            assert_eq!((frames(seconds) - 5) % 17, 0, "{seconds} s is on the grid");
            assert!(frames(seconds) >= seconds * FPS, "{seconds} s is covered");
            assert!(
                frames(seconds) < seconds * FPS + 17,
                "{seconds} s: the shortest"
            );
        }
    }

    #[test]
    fn one_second_is_the_length_nearest_to_it() {
        // covering it would take 39 frames, 1.6 seconds
        assert_eq!(frames(1), 22);
        for seconds in 1..=crate::config::MAX_SECONDS {
            assert!(
                frames(seconds) * 2 <= seconds * FPS * 3,
                "{seconds} s is not made half again as long as asked"
            );
        }
    }

    #[test]
    fn words_alone_make_a_video_without_any_picture() {
        let g = graph(&shot(None, None, &[]));
        assert_eq!(g[TAKE]["class_type"], "MiniMaxH3ImageToVideo");
        let inputs = g[TAKE]["inputs"].as_object().expect("inputs");
        assert!(
            !inputs.contains_key("first_frame") && !inputs.contains_key("last_frame"),
            "{inputs:?}"
        );
        assert_eq!(inputs["prompt"], "a cat");
        assert_eq!(inputs["length"], 124);
        assert_eq!(g["130"]["inputs"]["conditioning"], json!([TAKE, 0]));
        assert!(
            g.as_object()
                .expect("graph")
                .values()
                .all(|n| n["class_type"] != "LoadImage"),
            "no picture is loaded"
        );
    }

    #[test]
    fn the_first_and_last_pictures_become_the_ends_of_the_video() {
        let g = graph(&shot(Some("a.png"), Some("b.png"), &[]));
        assert_eq!(g[TAKE]["class_type"], "MiniMaxH3ImageToVideo");
        assert_eq!(g[TAKE]["inputs"]["first_frame"], json!(["fit_first", 0]));
        assert_eq!(g[TAKE]["inputs"]["last_frame"], json!(["fit_last", 0]));
        assert_eq!(g["load_first"]["inputs"]["image"], "a.png");
        assert_eq!(g["load_last"]["inputs"]["image"], "b.png");
        let fit = &g["fit_last"]["inputs"];
        assert_eq!(fit["input"], json!(["load_last", 0]));
        assert_eq!(fit["resize_type.width"], json!([SIZE, 0]));
        assert_eq!(fit["resize_type.height"], json!([SIZE, 1]));
        assert_eq!(fit["scale_method"], "area");
    }

    #[test]
    fn one_end_can_be_given_alone() {
        let g = graph(&shot(None, Some("b.png"), &[]));
        let inputs = g[TAKE]["inputs"].as_object().expect("inputs");
        assert!(!inputs.contains_key("first_frame"), "{inputs:?}");
        assert_eq!(inputs["last_frame"], json!(["fit_last", 0]));
        assert!(g.get("load_first").is_none(), "nothing is loaded for it");
    }

    #[test]
    fn reference_pictures_are_numbered_and_the_ends_are_pinned_after_them() {
        let refs = ["sheet.png".to_owned(), "room.png".to_owned()];
        let g = graph(&shot(Some("a.png"), Some("b.png"), &refs));
        assert_eq!(g[TAKE]["class_type"], "MiniMaxH3ReferenceToVideo");
        let take = &g[TAKE]["inputs"];
        // the node counts its pictures from 0; the prompt calls the first one <Picture 1>
        assert_eq!(take["ref_images.ref_image_0"], json!(["load_ref1", 0]));
        assert_eq!(take["ref_images.ref_image_1"], json!(["load_ref2", 0]));
        assert!(take.get("ref_images.ref_image_2").is_none(), "{take}");
        assert_eq!(g["load_ref2"]["inputs"]["image"], "room.png");
        assert_eq!(take["ref_image_size"], "match");
        assert!(take.get("first_frame").is_none(), "the ends are guides");

        let first = &g["pin_first"]["inputs"];
        assert_eq!(g["pin_first"]["class_type"], "MiniMaxH3AddGuide");
        assert_eq!(first["frame_idx"], 0);
        assert_eq!(first["positive"], json!([TAKE, 0]));
        assert_eq!(first["latent"], json!([TAKE, 1]));
        assert_eq!(first["image"], json!(["fit_first", 0]));
        let last = &g["pin_last"]["inputs"];
        assert_eq!(last["frame_idx"], -1);
        assert_eq!(last["positive"], json!(["pin_first", 0]), "chained");
        assert_eq!(g["130"]["inputs"]["conditioning"], json!(["pin_last", 0]));
        assert_eq!(g["129"]["inputs"]["latent_image"], json!([TAKE, 1]));
    }

    #[test]
    fn reference_pictures_alone_need_no_guide() {
        let refs = ["sheet.png".to_owned()];
        let g = graph(&shot(None, None, &refs));
        assert_eq!(g["130"]["inputs"]["conditioning"], json!([TAKE, 0]));
        assert!(
            g.get("pin_first").is_none() && g.get("pin_last").is_none(),
            "no guide"
        );
        let only_last = graph(&shot(None, Some("b.png"), &refs));
        assert_eq!(
            only_last["pin_last"]["inputs"]["positive"],
            json!([TAKE, 0])
        );
        assert_eq!(
            only_last["130"]["inputs"]["conditioning"],
            json!(["pin_last", 0])
        );
    }

    #[test]
    fn the_models_the_seed_the_shape_and_the_file_name_are_placed() {
        let mut tall = shot(None, None, &[]);
        tall.shape = Shape::Tall;
        tall.seconds = 3;
        let g = graph(&tall);
        assert_eq!(g[UNET]["inputs"]["unet_name"], "unet.safetensors");
        assert_eq!(g[TEXT_ENCODER]["inputs"]["clip_name"], "te.safetensors");
        assert_eq!(g[VIDEO_VAE]["inputs"]["vae_name"], "vae.safetensors");
        assert_eq!(g[AUDIO_VAE]["inputs"]["vae_name"], "audio.safetensors");
        assert_eq!(g["128"]["inputs"]["steps"], 8);
        assert_eq!(g["128"]["inputs"]["scheduler"], "simple");
        assert_eq!(g["127"]["inputs"]["sampler_name"], "euler");
        assert_eq!(g["131"]["inputs"]["noise_seed"], 7);
        assert_eq!(
            g[SIZE]["inputs"]["aspect_ratio"],
            "9:16 (Portrait Widescreen)"
        );
        assert_eq!(g[SIZE]["inputs"]["megapixels"], 0.4);
        assert_eq!(g[TAKE]["inputs"]["length"], 73);
        assert_eq!(g["92"]["inputs"]["filename_prefix"], "video/desk/j1");
    }

    #[test]
    fn the_video_model_that_was_chosen_is_loaded_and_sampled_its_own_way() {
        let (model, none) = (model(), shot(None, None, &[]));
        let g = super::graph(&model, &model.choices[1], &none);
        assert_eq!(g[UNET]["inputs"]["unet_name"], "model-b.safetensors");
        assert_eq!(g["128"]["inputs"]["steps"], 20);
        assert_eq!(g["128"]["inputs"]["scheduler"], "beta");
        assert_eq!(g["127"]["inputs"]["sampler_name"], "lcm");
        // the files every choice shares, and the rest of the graph, are the same
        assert_eq!(g[TEXT_ENCODER]["inputs"]["clip_name"], "te.safetensors");
        let mut other = graph(&none);
        other[UNET]["inputs"]["unet_name"] = "model-b.safetensors".into();
        other["128"]["inputs"]["steps"] = 20.into();
        other["128"]["inputs"]["scheduler"] = "beta".into();
        other["127"]["inputs"]["sampler_name"] = "lcm".into();
        assert_eq!(g, other, "nothing else depends on the choice");
    }

    /// The graph of every kind: words alone, the first and the last pictures in each of their
    /// four ways, with reference pictures and without.
    fn every_kind(model: &Model, choice: &Choice) -> Vec<Value> {
        let refs = ["sheet.png".to_owned()];
        let none: [String; 0] = [];
        let mut graphs = Vec::new();
        for refs in [&none[..], &refs[..]] {
            for first in [None, Some("a.png")] {
                for last in [None, Some("b.png")] {
                    graphs.push(super::graph(model, choice, &shot(first, last, refs)));
                }
            }
        }
        graphs
    }

    #[test]
    fn the_sound_goes_into_the_video_as_it_is_decoded_for_a_model_that_leaves_it_be() {
        let model = model();
        for g in every_kind(&model, &model.choices[0]) {
            assert_eq!(g["132"]["inputs"]["audio"], json!(["125", 0]));
            let classes = g.as_object().expect("graph").values();
            assert!(
                classes
                    .into_iter()
                    .all(|n| n["class_type"] != "AudioAdjustVolume"),
                "{g}"
            );
        }
    }

    #[test]
    fn the_sound_is_turned_down_between_its_decoding_and_the_video_for_a_quieter_model() {
        let mut model = model();
        model.choices[1].volume_db = -6;
        let loud = every_kind(&model, &model.choices[0]);
        for (n, g) in every_kind(&model, &model.choices[1])
            .into_iter()
            .enumerate()
        {
            let to = g["132"]["inputs"]["audio"][0].as_str().expect("a link");
            let volume = &g[to];
            assert_eq!(volume["class_type"], "AudioAdjustVolume", "{g}");
            assert_eq!(volume["inputs"]["audio"], json!(["125", 0]));
            assert_eq!(volume["inputs"]["volume"], -6);
            assert_eq!(g["125"]["class_type"], "VAEDecodeAudio");
            // the rest is the graph of the model of the same files that leaves the sound be
            let mut rest = g.clone();
            let nodes = rest.as_object_mut().expect("graph");
            nodes.remove(to);
            nodes["132"]["inputs"]["audio"] = json!(["125", 0]);
            let mut other = loud[n].clone();
            other[UNET]["inputs"]["unet_name"] = "model-b.safetensors".into();
            other["128"]["inputs"]["steps"] = 20.into();
            other["128"]["inputs"]["scheduler"] = "beta".into();
            other["127"]["inputs"]["sampler_name"] = "lcm".into();
            assert_eq!(rest, other, "graph {n}");
        }
    }

    #[test]
    fn every_link_leads_to_a_node_of_the_graph() {
        let mut model = model();
        model.choices[1].volume_db = -6;
        for choice in &model.choices {
            for g in every_kind(&model, choice) {
                for (from, input, to) in links(&g) {
                    assert!(
                        g.get(&to).is_some(),
                        "{from}.{input} leads to a missing node {to}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_picture_has_the_shape_nearest_to_its_sides() {
        assert_eq!(Shape::of(864, 480), Shape::Wide);
        assert_eq!(Shape::of(480, 864), Shape::Tall);
        assert_eq!(Shape::of(1024, 1024), Shape::Square);
        assert_eq!(Shape::of(1100, 1024), Shape::Square, "nearly square");
        assert_eq!(Shape::of(1024, 768), Shape::Wide, "4:3");
        assert_eq!(Shape::of(768, 1024), Shape::Tall);
        assert_eq!(Shape::of(0, 0), Shape::Square, "no picture");
    }

    #[test]
    fn shapes_are_read_from_their_names() {
        assert_eq!(Shape::parse("wide"), Some(Shape::Wide));
        assert_eq!(Shape::parse("tall"), Some(Shape::Tall));
        assert_eq!(Shape::parse("square"), Some(Shape::Square));
        assert_eq!(Shape::parse("round"), None);
    }
}
