//! The settings file: where the other services are and which models make the video.
use serde::Deserialize;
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

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Model {
    pub unet: String,
    pub text_encoder: String,
    pub video_vae: String,
    pub audio_vae: String,
    pub steps: u32,
    pub sampler: String,
    pub scheduler: String,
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
    let model = &config.model;
    for (name, value) in [
        ("unet", &model.unet),
        ("text_encoder", &model.text_encoder),
        ("video_vae", &model.video_vae),
        ("audio_vae", &model.audio_vae),
        ("sampler", &model.sampler),
        ("scheduler", &model.scheduler),
    ] {
        if value.is_empty() {
            return Err(format!("model.{name} is empty"));
        }
    }
    if model.steps == 0 {
        return Err("model.steps is 0".into());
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
        assert_eq!(config.model.steps, 8);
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
}
