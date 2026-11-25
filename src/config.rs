//! The settings file: where the other services are, and which models make the videos and
//! the stills.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// ComfyUI, for example `http://127.0.0.1:8188`.
    pub comfyui: String,
    /// The directory ComfyUI saves into. The videos are read from here.
    pub output_dir: PathBuf,
    /// The switch that hands the GPU out. Without it the GPU is taken to be free.
    #[serde(default)]
    pub gpu: Option<Gpu>,
    pub llm: Llm,
    /// depot-server, to pick pictures that are already there.
    #[serde(default)]
    pub depot: Option<String>,
    pub model: Model,
    #[serde(default)]
    pub video: Video,
    /// The image models a still is made with. Without them the desk makes videos only.
    #[serde(default)]
    pub image: Option<Image>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Gpu {
    /// gpu-switch, for example `http://127.0.0.1:5017`.
    pub switch: String,
    /// The tenant that ComfyUI's video work runs as.
    pub tenant: String,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Llm {
    /// The root of an OpenAI-compatible API, for example `http://192.168.1.102:8000/v1`.
    pub url: String,
    /// The model to name in the request; servers with one model need none.
    #[serde(default)]
    pub model: Option<String>,
}

/// The models a video is made with. The text encoder and the two VAEs are shared; the video
/// model itself is one of `choices`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(try_from = "ModelFile")]
pub struct Model {
    pub text_encoder: String,
    pub video_vae: String,
    pub audio_vae: String,
    /// The video models on offer, in the order they are written. At least one.
    pub choices: Vec<Choice>,
}

/// One video model on offer, and how it is sampled.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Choice {
    /// What the page calls it. No two on offer have the same name.
    pub name: String,
    pub unet: String,
    pub steps: u32,
    pub sampler: String,
    pub scheduler: String,
}

/// `model` as it is written: with one video model beside the shared files, or with a list.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelFile {
    text_encoder: String,
    video_vae: String,
    audio_vae: String,
    unet: Option<String>,
    steps: Option<u32>,
    sampler: Option<String>,
    scheduler: Option<String>,
    choices: Option<Vec<ChoiceFile>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChoiceFile {
    name: Option<String>,
    unet: String,
    steps: u32,
    sampler: String,
    scheduler: String,
}

/// The name a model has when the file gives it none: its file, without the directory and the
/// extension.
fn file_stem(unet: &str) -> &str {
    let file = unet.rsplit('/').next().unwrap_or(unet);
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

/// Checks one model on offer. `at` is how the file names it, for the message.
fn choice(at: &str, written: ChoiceFile) -> Result<Choice, String> {
    let name = match written.name {
        Some(name) => name.trim().to_owned(),
        None => file_stem(&written.unet).to_owned(),
    };
    for (key, value) in [
        ("unet", &written.unet),
        ("name", &name),
        ("sampler", &written.sampler),
        ("scheduler", &written.scheduler),
    ] {
        if value.is_empty() {
            return Err(format!("{at}.{key} is empty"));
        }
    }
    if written.steps == 0 {
        return Err(format!("{at}.steps is 0"));
    }
    Ok(Choice {
        name,
        unet: written.unet,
        steps: written.steps,
        sampler: written.sampler,
        scheduler: written.scheduler,
    })
}

impl TryFrom<ModelFile> for Model {
    type Error = String;

    fn try_from(file: ModelFile) -> Result<Self, String> {
        for (key, value) in [
            ("text_encoder", &file.text_encoder),
            ("video_vae", &file.video_vae),
            ("audio_vae", &file.audio_vae),
        ] {
            if value.is_empty() {
                return Err(format!("model.{key} is empty"));
            }
        }
        let alone = (file.unet, file.steps, file.sampler, file.scheduler);
        let choices = match (file.choices, alone) {
            (Some(list), (None, None, None, None)) => {
                if list.is_empty() {
                    return Err("model.choices is empty".into());
                }
                let checked = list
                    .into_iter()
                    .enumerate()
                    .map(|(n, written)| choice(&format!("model.choices[{}]", n + 1), written));
                checked.collect::<Result<Vec<_>, _>>()?
            }
            (Some(_), _) => {
                return Err(
                    "model: write unet, steps, sampler and scheduler under each of choices, or leave choices out; not both"
                        .into(),
                );
            }
            (None, (None, None, None, None)) => {
                return Err("model.choices is missing: the video models on offer".into());
            }
            (None, (unet, steps, sampler, scheduler)) => {
                let missing = |key: &str| format!("model.{key} is missing");
                let written = ChoiceFile {
                    name: None,
                    unet: unet.ok_or_else(|| missing("unet"))?,
                    steps: steps.ok_or_else(|| missing("steps"))?,
                    sampler: sampler.ok_or_else(|| missing("sampler"))?,
                    scheduler: scheduler.ok_or_else(|| missing("scheduler"))?,
                };
                vec![choice("model", written)?]
            }
        };
        for (n, one) in choices.iter().enumerate() {
            if choices[..n].iter().any(|other| other.name == one.name) {
                return Err(format!(
                    "model.choices: two models are named {:?}",
                    one.name
                ));
            }
        }
        Ok(Self {
            text_encoder: file.text_encoder,
            video_vae: file.video_vae,
            audio_vae: file.audio_vae,
            choices,
        })
    }
}

/// The image models a still is made with. Each brings its own text encoder and VAE.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(try_from = "ImageFile")]
pub struct Image {
    /// The image models on offer, in the order they are written. At least one.
    pub choices: Vec<ImageChoice>,
}

/// Which of ComfyUI's image nodes a model is made for: the graph it is run with.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Family {
    /// `MiniMaxH3ImageConditioning`: sampled in a number of steps, by a scheduler.
    MinimaxH3Image,
    /// `PH3ImageConditioning`: sampled along sigmas that are written down.
    #[serde(rename = "p-h3-image")]
    PH3Image,
}

impl Family {
    /// How the settings name the family.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::MinimaxH3Image => "minimax-h3-image",
            Self::PH3Image => "p-h3-image",
        }
    }
}

/// How many pictures one still may take, the one to change and the reference pictures
/// together: what the makers of `p-h3-image` give as its most.
pub const STILL_PICTURES: usize = 8;

/// One image model on offer, and how it is sampled.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct ImageChoice {
    /// What the page calls it. No two on offer have the same name.
    pub name: String,
    pub family: Family,
    pub unet: String,
    pub text_encoder: String,
    pub vae: String,
    pub sampler: String,
    /// The number of steps and the scheduler of a `minimax-h3-image` model.
    pub steps: Option<u32>,
    pub scheduler: Option<String>,
    /// The sigmas of a `p-h3-image` model, from the first step to 0.
    pub sigmas: Option<Vec<f64>>,
    /// How large a still is made: a picture to change is brought to this size first.
    pub megapixels: f64,
}

/// How large a still is made when the settings do not say: what the makers tuned for.
pub const STILL_MEGAPIXELS: f64 = 4.0;
/// The sizes ComfyUI's scaling nodes take, in megapixels.
const STILL_SIZES: std::ops::RangeInclusive<f64> = 0.25..=16.0;

/// `image` as it is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageFile {
    megapixels: Option<f64>,
    choices: Vec<ImageChoiceFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageChoiceFile {
    name: Option<String>,
    family: Family,
    unet: String,
    text_encoder: String,
    vae: String,
    sampler: String,
    steps: Option<u32>,
    scheduler: Option<String>,
    sigmas: Option<Vec<f64>>,
    megapixels: Option<f64>,
}

/// Whether sigmas lead a sampler from noise to the picture: two at least, each smaller than
/// the one before, down to 0.
fn descend(sigmas: &[f64]) -> bool {
    sigmas.len() >= 2
        && sigmas
            .iter()
            .all(|sigma| sigma.is_finite() && *sigma >= 0.0)
        && sigmas.windows(2).all(|pair| pair[0] > pair[1])
        && sigmas.last().is_some_and(|last| *last == 0.0)
}

/// Checks one image model on offer. `at` is how the file names it, for the message;
/// `shared` the size of a model that names none.
fn image_choice(at: &str, written: ImageChoiceFile, shared: f64) -> Result<ImageChoice, String> {
    let name = match written.name {
        Some(name) => name.trim().to_owned(),
        None => file_stem(&written.unet).to_owned(),
    };
    for (key, value) in [
        ("unet", &written.unet),
        ("name", &name),
        ("text_encoder", &written.text_encoder),
        ("vae", &written.vae),
        ("sampler", &written.sampler),
    ] {
        if value.is_empty() {
            return Err(format!("{at}.{key} is empty"));
        }
    }
    let family = written.family.name();
    match written.family {
        Family::MinimaxH3Image => {
            if written.steps.is_none_or(|steps| steps == 0) {
                return Err(format!(
                    "{at}.steps: a {family} model needs a number of steps"
                ));
            }
            if written.scheduler.as_deref().is_none_or(str::is_empty) {
                return Err(format!(
                    "{at}.scheduler: a {family} model needs a scheduler"
                ));
            }
            if written.sigmas.is_some() {
                return Err(format!(
                    "{at}.sigmas: a {family} model is sampled in steps, not along sigmas"
                ));
            }
        }
        Family::PH3Image => {
            if !written.sigmas.as_deref().is_some_and(descend) {
                return Err(format!(
                    "{at}.sigmas: a {family} model needs its sigmas, each smaller than the one before, down to 0"
                ));
            }
            for (key, given) in [
                ("steps", written.steps.is_some()),
                ("scheduler", written.scheduler.is_some()),
            ] {
                if given {
                    return Err(format!(
                        "{at}.{key}: a {family} model is sampled along its sigmas"
                    ));
                }
            }
        }
    }
    let megapixels = written.megapixels.unwrap_or(shared);
    if !STILL_SIZES.contains(&megapixels) {
        return Err(format!(
            "{at}.megapixels: {megapixels} is outside {} to {}",
            STILL_SIZES.start(),
            STILL_SIZES.end()
        ));
    }
    Ok(ImageChoice {
        name,
        family: written.family,
        unet: written.unet,
        text_encoder: written.text_encoder,
        vae: written.vae,
        sampler: written.sampler,
        steps: written.steps,
        scheduler: written.scheduler,
        sigmas: written.sigmas,
        megapixels,
    })
}

impl TryFrom<ImageFile> for Image {
    type Error = String;

    fn try_from(file: ImageFile) -> Result<Self, String> {
        let shared = file.megapixels.unwrap_or(STILL_MEGAPIXELS);
        if !STILL_SIZES.contains(&shared) {
            return Err(format!(
                "image.megapixels: {shared} is outside {} to {}",
                STILL_SIZES.start(),
                STILL_SIZES.end()
            ));
        }
        if file.choices.is_empty() {
            return Err("image.choices is empty: leave image out to make videos only".into());
        }
        let checked = file.choices.into_iter().enumerate().map(|(n, written)| {
            image_choice(&format!("image.choices[{}]", n + 1), written, shared)
        });
        let choices = checked.collect::<Result<Vec<_>, _>>()?;
        for (n, one) in choices.iter().enumerate() {
            if choices[..n].iter().any(|other| other.name == one.name) {
                return Err(format!(
                    "image.choices: two image models are named {:?}",
                    one.name
                ));
            }
        }
        Ok(Self { choices })
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Video {
    /// The size of a frame; 0.4 is 864x480 in 16:9.
    pub megapixels: f64,
    /// The lengths the page offers, in seconds.
    pub seconds: Vec<u32>,
    pub default_seconds: u32,
    /// How many reference pictures one video may take.
    pub max_refs: usize,
}

impl Default for Video {
    fn default() -> Self {
        Self {
            megapixels: 0.4,
            seconds: vec![1, 3, 5, 8],
            default_seconds: 5,
            max_refs: MAX_REFS,
        }
    }
}

/// H3 makes up to about 15 seconds.
pub const MAX_SECONDS: u32 = 15;
/// H3 takes up to nine reference pictures.
pub const MAX_REFS: usize = 9;

fn url(name: &str, value: &mut String) -> Result<(), String> {
    if !(value.starts_with("http://") || value.starts_with("https://")) {
        return Err(format!("{name}: {value:?} is not an http(s) URL"));
    }
    while value.ends_with('/') {
        value.pop();
    }
    Ok(())
}

/// Reads the file. `home` replaces a leading `~/` in `output_dir`.
pub fn parse(yaml: &str, home: Option<&str>) -> Result<Config, String> {
    let mut config: Config = serde_norway::from_str(yaml).map_err(|e| e.to_string())?;
    url("comfyui", &mut config.comfyui)?;
    url("llm.url", &mut config.llm.url)?;
    if let Some(gpu) = &mut config.gpu {
        url("gpu.switch", &mut gpu.switch)?;
        if gpu.tenant.is_empty() {
            return Err("gpu.tenant is empty".into());
        }
    }
    if let Some(depot) = &mut config.depot {
        url("depot", depot)?;
    }
    if let Ok(rest) = config.output_dir.strip_prefix("~") {
        let home = home.ok_or("output_dir starts with ~ but HOME is not set")?;
        config.output_dir = PathBuf::from(home).join(rest);
    }
    if !config.output_dir.is_absolute() {
        return Err(format!(
            "output_dir: {} is not an absolute path",
            config.output_dir.display()
        ));
    }
    let video = &config.video;
    if !(0.1..=2.0).contains(&video.megapixels) {
        return Err(format!(
            "video.megapixels: {} is outside 0.1 to 2.0",
            video.megapixels
        ));
    }
    if video.seconds.is_empty() {
        return Err("video.seconds is empty".into());
    }
    if let Some(bad) = video
        .seconds
        .iter()
        .find(|s| !(1..=MAX_SECONDS).contains(*s))
    {
        return Err(format!(
            "video.seconds: {bad} is outside 1 to {MAX_SECONDS}"
        ));
    }
    if !video.seconds.contains(&video.default_seconds) {
        return Err(format!(
            "video.default_seconds: {} is not one of video.seconds",
            video.default_seconds
        ));
    }
    if video.max_refs > MAX_REFS {
        return Err(format!(
            "video.max_refs: {} is more than {MAX_REFS}",
            video.max_refs
        ));
    }
    Ok(config)
}

#[cfg(test)]
pub(crate) const SAMPLE: &str = "
comfyui: http://127.0.0.1:8188/
output_dir: ~/comfy/output
gpu:
  switch: http://127.0.0.1:5017
  tenant: video
llm:
  url: http://192.168.1.102:8000/v1/
depot: http://127.0.0.1:5015
model:
  unet: unet.safetensors
  text_encoder: te.safetensors
  video_vae: vae.safetensors
  audio_vae: audio.safetensors
  steps: 8
  sampler: euler
  scheduler: simple
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_read_with_the_defaults_for_the_video() {
        let config = parse(SAMPLE, Some("/home/u")).expect("the sample is valid");
        assert_eq!(config.comfyui, "http://127.0.0.1:8188", "trailing slash");
        assert_eq!(config.llm.url, "http://192.168.1.102:8000/v1");
        assert_eq!(config.output_dir, PathBuf::from("/home/u/comfy/output"));
        assert_eq!(
            config.gpu,
            Some(Gpu {
                switch: "http://127.0.0.1:5017".into(),
                tenant: "video".into()
            })
        );
        assert_eq!(config.video, Video::default());
        assert_eq!(config.model.text_encoder, "te.safetensors");
        assert_eq!(
            config.model.choices,
            [Choice {
                name: "unet".into(),
                unet: "unet.safetensors".into(),
                steps: 8,
                sampler: "euler".into(),
                scheduler: "simple".into(),
            }],
            "one model, named after its file"
        );
    }

    /// The sample with its one model replaced by a list of them.
    fn offering(choices: &str) -> String {
        SAMPLE
            .replace(
                "  unet: unet.safetensors\n",
                &if choices.is_empty() {
                    String::new()
                } else {
                    format!("  choices:\n{choices}")
                },
            )
            .replace("  steps: 8\n  sampler: euler\n  scheduler: simple\n", "")
    }

    const TWO: &str = "    - name: 本体 A
      unet: model-a.safetensors
      steps: 8
      sampler: lcm
      scheduler: simple
    - unet: sub/model-b.safetensors
      steps: 20
      sampler: euler
      scheduler: beta
";

    #[test]
    fn several_models_are_offered_in_the_order_they_are_written() {
        let config = parse(&offering(TWO), Some("/h")).expect("two models");
        assert_eq!(config.model.video_vae, "vae.safetensors", "shared");
        assert_eq!(
            config.model.choices,
            [
                Choice {
                    name: "本体 A".into(),
                    unet: "model-a.safetensors".into(),
                    steps: 8,
                    sampler: "lcm".into(),
                    scheduler: "simple".into(),
                },
                Choice {
                    name: "model-b".into(),
                    unet: "sub/model-b.safetensors".into(),
                    steps: 20,
                    sampler: "euler".into(),
                    scheduler: "beta".into(),
                },
            ],
            "a model without a name is called by its file"
        );
    }

    #[test]
    fn mistakes_in_the_models_on_offer_are_named() {
        let home = Some("/h");
        refused(&offering("    []\n"), home, "model.choices is empty");
        refused(
            &SAMPLE.replace("  steps: 8\n", &format!("  steps: 8\n  choices:\n{TWO}")),
            home,
            "not both",
        );
        refused(
            &SAMPLE.replace("  sampler: euler\n", ""),
            home,
            "model.sampler",
        );
        refused(&offering(""), home, "model.choices is missing");
        refused(
            &offering(&TWO.replace("steps: 20", "steps: 0")),
            home,
            "model.choices[2].steps",
        );
        refused(
            &offering(&TWO.replace("unet: model-a.safetensors", "unet: ''")),
            home,
            "model.choices[1].unet",
        );
        refused(
            &offering(&TWO.replace("name: 本体 A", "name: ' '")),
            home,
            "model.choices[1].name",
        );
        refused(
            &offering(&TWO.replace("name: 本体 A", "name: model-b")),
            home,
            "two models are named \"model-b\"",
        );
        refused(
            &offering(&TWO.replace("      sampler: lcm\n", "      sampler: lcm\n      cfg: 1\n")),
            home,
            "cfg",
        );
        let same_file = TWO.replace("sub/model-b.safetensors", "model-a.safetensors");
        let config = parse(
            &offering(&same_file.replace("- unet", "- name: 本体 A 20\n      unet")),
            home,
        )
        .expect("one file may be offered with other settings");
        assert_eq!(config.model.choices[1].unet, config.model.choices[0].unet);
    }

    #[test]
    fn the_switch_and_the_depot_are_optional() {
        let yaml = SAMPLE
            .replace(
                "gpu:\n  switch: http://127.0.0.1:5017\n  tenant: video\n",
                "",
            )
            .replace("depot: http://127.0.0.1:5015\n", "");
        let config = parse(&yaml, Some("/h")).expect("valid without them");
        assert_eq!(config.gpu, None);
        assert_eq!(config.depot, None);
    }

    fn refused(yaml: &str, home: Option<&str>, part: &str) {
        let error = parse(yaml, home).expect_err(part);
        assert!(error.contains(part), "{error:?} does not name {part:?}");
    }

    #[test]
    fn mistakes_are_named() {
        refused(
            &SAMPLE.replace("http://127.0.0.1:8188/", "127.0.0.1:8188"),
            Some("/h"),
            "comfyui",
        );
        refused(SAMPLE, None, "HOME");
        refused(
            &SAMPLE.replace("~/comfy/output", "comfy/output"),
            Some("/h"),
            "absolute",
        );
        refused(&SAMPLE.replace("steps: 8", "steps: 0"), Some("/h"), "steps");
        refused(
            &SAMPLE.replace("unet: unet.safetensors", "unet: ''"),
            Some("/h"),
            "model.unet",
        );
        refused(
            &SAMPLE.replace("tenant: video", "tenant: ''"),
            Some("/h"),
            "gpu.tenant",
        );
        refused(&format!("{SAMPLE}surprise: 1\n"), Some("/h"), "surprise");
    }

    #[test]
    fn the_lengths_on_offer_are_checked() {
        let with = |video: &str| format!("{SAMPLE}video:\n{video}");
        refused(&with("  seconds: []\n"), Some("/h"), "seconds is empty");
        refused(&with("  seconds: [5, 16]\n"), Some("/h"), "16 is outside");
        refused(&with("  seconds: [0, 5]\n"), Some("/h"), "0 is outside");
        refused(&with("  seconds: [3, 8]\n"), Some("/h"), "default_seconds");
        refused(&with("  megapixels: 4\n"), Some("/h"), "megapixels");
        refused(&with("  max_refs: 10\n"), Some("/h"), "max_refs");
        let config = parse(
            &with("  seconds: [4, 10]\n  default_seconds: 10\n  max_refs: 2\n"),
            Some("/h"),
        )
        .expect("valid lengths");
        assert_eq!(config.video.seconds, vec![4, 10]);
        assert_eq!(config.video.max_refs, 2);
        let short = parse(
            &with("  seconds: [1, 15]\n  default_seconds: 1\n"),
            Some("/h"),
        )
        .expect("one second is a length");
        assert_eq!(short.video.default_seconds, 1);
    }

    /// The sample with image models beside the video model.
    fn with_images(image: &str) -> String {
        format!("{SAMPLE}image:\n{image}")
    }

    const STILLS: &str = "  megapixels: 2
  choices:
    - name: 画像 A
      family: minimax-h3-image
      unet: image-a.safetensors
      text_encoder: te.safetensors
      vae: image-a-vae.safetensors
      steps: 6
      sampler: euler
      scheduler: simple
    - family: p-h3-image
      unet: sub/image-b.safetensors
      text_encoder: image-b-te.safetensors
      vae: image-b-vae.safetensors
      sampler: euler
      sigmas: [1.0, 0.9, 0.5, 0.0]
      megapixels: 1.5
";

    #[test]
    fn a_file_without_image_models_makes_videos_only() {
        let config = parse(SAMPLE, Some("/h")).expect("the sample is valid");
        assert_eq!(config.image, None, "no stills on offer");
    }

    #[test]
    fn image_models_are_offered_in_the_order_they_are_written() {
        let config = parse(&with_images(STILLS), Some("/h")).expect("two image models");
        let image = config.image.expect("stills are on offer");
        assert_eq!(
            image.choices,
            [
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
                },
                ImageChoice {
                    name: "image-b".into(),
                    family: Family::PH3Image,
                    unet: "sub/image-b.safetensors".into(),
                    text_encoder: "image-b-te.safetensors".into(),
                    vae: "image-b-vae.safetensors".into(),
                    sampler: "euler".into(),
                    steps: None,
                    scheduler: None,
                    sigmas: Some(vec![1.0, 0.9, 0.5, 0.0]),
                    megapixels: 1.5,
                },
            ],
            "a model without a name is called by its file, one without a size has the shared one"
        );
        // the video models are read as before
        assert_eq!(config.model.choices.len(), 1);
    }

    #[test]
    fn one_image_model_is_enough_and_its_size_has_a_default() {
        let one = "  choices:
    - family: p-h3-image
      unet: image-b.safetensors
      text_encoder: image-b-te.safetensors
      vae: image-b-vae.safetensors
      sampler: euler
      sigmas: [1, 0]
";
        let image = parse(&with_images(one), Some("/h"))
            .expect("one image model")
            .image
            .expect("stills are on offer");
        assert_eq!(image.choices.len(), 1);
        assert!(
            (image.choices[0].megapixels - STILL_MEGAPIXELS).abs() < f64::EPSILON,
            "{}",
            image.choices[0].megapixels
        );
    }

    #[test]
    fn mistakes_in_the_image_models_on_offer_are_named() {
        let home = Some("/h");
        let bad = |from: &str, to: &str, part: &str| {
            assert!(STILLS.contains(from), "{from:?} is in the sample");
            refused(&with_images(&STILLS.replace(from, to)), home, part);
        };
        refused(&with_images("  megapixels: 2\n"), home, "choices");
        refused(
            &with_images("  choices: []\n"),
            home,
            "image.choices is empty",
        );
        bad("family: p-h3-image", "family: other", "family");
        bad(
            "unet: image-a.safetensors",
            "unet: ''",
            "image.choices[1].unet",
        );
        bad(
            "vae: image-b-vae.safetensors",
            "vae: ''",
            "image.choices[2].vae",
        );
        bad("name: 画像 A", "name: ' '", "image.choices[1].name");
        bad(
            "name: 画像 A",
            "name: image-b",
            "two image models are named \"image-b\"",
        );
        // each family is stepped in its own way
        bad("      steps: 6\n", "", "image.choices[1].steps");
        bad(
            "      scheduler: simple\n",
            "",
            "image.choices[1].scheduler",
        );
        bad("steps: 6", "steps: 0", "image.choices[1].steps");
        bad(
            "      scheduler: simple\n",
            "      scheduler: simple\n      sigmas: [1, 0]\n",
            "image.choices[1].sigmas",
        );
        bad(
            "      sigmas: [1.0, 0.9, 0.5, 0.0]\n",
            "",
            "image.choices[2].sigmas",
        );
        bad(
            "sigmas: [1.0, 0.9, 0.5, 0.0]",
            "sigmas: [1.0]",
            "image.choices[2].sigmas",
        );
        bad(
            "sigmas: [1.0, 0.9, 0.5, 0.0]",
            "sigmas: [0.5, 0.9, 0.0]",
            "image.choices[2].sigmas",
        );
        bad(
            "      sigmas: [1.0, 0.9, 0.5, 0.0]\n",
            "      sigmas: [1.0, 0.9, 0.5, 0.0]\n      steps: 8\n",
            "image.choices[2].steps",
        );
        bad(
            "megapixels: 1.5",
            "megapixels: 40",
            "image.choices[2].megapixels",
        );
        bad("  megapixels: 2\n", "  megapixels: 0\n", "image.megapixels");
        bad(
            "      sampler: euler\n      sigmas",
            "      cfg: 1\n      sampler: euler\n      sigmas",
            "cfg",
        );
    }
}
