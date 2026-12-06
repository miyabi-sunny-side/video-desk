//! The real binary against stand-ins for ComfyUI and the LLM.
#![allow(clippy::unwrap_used)] // helpers outside #[test] fns
use reqwest::multipart::{Form, Part};
use serde_json::{Value, json};
use std::{
    io::Cursor,
    path::PathBuf,
    process::{Child, Command},
    time::{Duration, Instant},
};

use rig::{Rig, SUPPORT, TERM, TRIES, free_port, photo_on_its_side, png, tempo};
use video::{MOVED, QUARTER, apart};

#[path = "support/rig.rs"]
mod rig;
#[path = "support/video.rs"]
mod video;

/// How a process is ended that cannot do anything about it.
const KILL: &str = "KILL";

/// Which `ffmpeg` the desk under test finds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ffmpeg {
    Real,
    Missing,
    /// The real one, which can be held on its way, by files in the rig's directory: it
    /// writes `ffmpeg_began` and does not begin for as long as `ffmpeg_wait` is there; when
    /// it has done its work it writes `ffmpeg_ran` and does not end for as long as
    /// `ffmpeg_hold` is there.
    Held,
}

/// What the desk under test is given.
#[derive(Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
struct Setup {
    ffmpeg: Ffmpeg,
    offer: Offer,
    /// Whether the `SeedVR2` video upscaler is configured.
    upscale: bool,
    /// Whether ComfyUI history and uploaded inputs are cleaned after each take.
    clean_comfyui: bool,
    /// Whether an optional 360° orbit video `LoRA` is configured under `video.loras`.
    video_loras: bool,
    /// Whether `Kandinsky ImageSR 2.0` still upscaling is configured under `image.upscale`.
    still_upscale: bool,
    /// Whether `PramaLLC/BEN3` still background removal is configured under `image.background_removal`.
    still_background_removal: bool,
    /// Whether multi-directory `RefMod` zoning (`["", "alt"]`, save to `"alt"`, managed `refmods_dir`) is enabled.
    refmod_zoning: bool,
    /// Whether `H3 Ripple` frame-edit propagation is configured under `video.ripple`.
    ripple: bool,
    /// Whether the decoupled voice studio (`irodori-server`) is configured under `voice.url`.
    voice_studio: bool,
    /// Whether the decoupled still desk (`image-desk`) is configured under `image_desk.url`.
    image_desk: bool,
}

/// The models the desk under test offers.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Offer {
    /// One video model.
    One,
    /// Two video models, 本体 A and 本体 B.
    Two,
    /// One video model, and two image models for stills, 画像 A and 画像 B, one of each
    /// family.
    Stills,
    /// The same, and image models of the third family: 画像 Q, sampled along sigmas and
    /// decoded by a pixel head; two of one file, 画像 Q 8, in a few steps with a `LoRA`, and
    /// 画像 Q 35, in many steps without it, led by the prompt, decoded by the VAE; and 画像 Q
    /// 小, which names a pixel head for stills that are too small for one.
    Qwen,
    /// The two video models of [`Offer::Two`] and the image models of [`Offer::Qwen`]: what
    /// the desk of the page's tests offers.
    All,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            ffmpeg: Ffmpeg::Real,
            offer: Offer::One,
            upscale: false,
            clean_comfyui: false,
            video_loras: false,
            still_upscale: false,
            still_background_removal: false,
            refmod_zoning: false,
            ripple: false,
            voice_studio: false,
            image_desk: false,
        }
    }
}

/// The image models of the settings that offer stills.
const STILLS: &str = "image:
  megapixels: 2
  choices:
    - name: 画像 A
      family: minimax-h3-image
      unet: image-a.safetensors
      text_encoder: te.safetensors
      vae: image-a-vae.safetensors
      steps: 6
      sampler: euler
      scheduler: simple
    - name: 画像 B
      family: p-h3-image
      unet: image-b.safetensors
      text_encoder: image-b-te.safetensors
      vae: image-b-vae.safetensors
      sampler: euler
      sigmas: [1.0, 0.9, 0.5, 0.0]
";

/// The image models of the third family, after the ones of [`STILLS`].
const QWEN: &str = "    - name: 画像 Q
      family: qwen-image-2.1
      unet: image-q.safetensors
      text_encoder: image-q-te.safetensors
      vae: image-q-vae.safetensors
      sampler: euler
      sigmas: [1.0, 0.9, 0.5, 0.0]
      pixel_head: head.safetensors
    - name: 画像 Q 8
      family: qwen-image-2.1
      unet: image-q-full.safetensors
      text_encoder: image-q-te.safetensors
      vae: image-q-vae.safetensors
      sampler: euler
      steps: 8
      scheduler: simple
      pixel_head: head.safetensors
      loras:
        - file: fast.safetensors
    - name: 画像 Q 35
      family: qwen-image-2.1
      unet: image-q-full.safetensors
      text_encoder: image-q-te.safetensors
      vae: image-q-vae.safetensors
      sampler: er_sde
      steps: 35
      scheduler: simple
      cfg: 5
      megapixels: 1
    - name: 画像 Q 小
      family: qwen-image-2.1
      unet: image-q.safetensors
      text_encoder: image-q-te.safetensors
      vae: image-q-vae.safetensors
      sampler: euler
      sigmas: [1.0, 0.9, 0.5, 0.0]
      pixel_head: head.safetensors
      megapixels: 0.5
";

/// The video model of the settings that offer one.
const ONE: &str = "  unet: unet.safetensors
  steps: 8
  sampler: euler
  scheduler: simple
";

/// The video models of the settings that offer two. 本体 B makes the sound of its videos
/// quieter, by 6 dB.
const TWO: &str = "  choices:
    - name: 本体 A
      unet: model-a.safetensors
      steps: 8
      sampler: euler
      scheduler: simple
    - name: 本体 B
      unet: model-b.safetensors
      steps: 20
      sampler: lcm
      scheduler: beta
      volume_db: -6
";

/// Where a program is, as the shell would find it.
fn on_path(program: &str) -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join(program))
        .find(|file| file.is_file())
        .unwrap_or_else(|| panic!("{program} is not on PATH"))
}

impl Rig {
    async fn new() -> Self {
        Self::set_up(Setup::default()).await
    }

    /// A desk with `clean_comfyui: true`.
    async fn clean() -> Self {
        Self::set_up(Setup {
            clean_comfyui: true,
            ..Setup::default()
        })
        .await
    }

    /// A desk that offers stills beside its one video model.
    async fn stills() -> Self {
        Self::set_up(Setup {
            offer: Offer::Stills,
            ..Setup::default()
        })
        .await
    }

    /// A desk that offers image models of all three families.
    async fn qwen() -> Self {
        Self::set_up(Setup {
            offer: Offer::Qwen,
            ..Setup::default()
        })
        .await
    }

    /// A desk that offers two video models.
    async fn two() -> Self {
        Self::set_up(Setup {
            offer: Offer::Two,
            ..Setup::default()
        })
        .await
    }

    async fn set_up(setup: Setup) -> Self {
        let mut rig = Rig::stand_ins();
        let clean = if setup.clean_comfyui {
            "clean_comfyui: true\n"
        } else {
            ""
        };
        let upscale = if setup.upscale || setup.offer == Offer::All {
            "upscale:\n  unet: seedvr2_7b_int8_convrot.safetensors\n  draft_unet: seedvr2_3b_int8_convrot.safetensors\n  vae: seedvr2_ema_vae_fp16.safetensors\n"
        } else {
            ""
        };
        let mut video_extra = String::new();
        if setup.video_loras {
            video_extra.push_str(
                "  loras:\n    - name: 360° ターンテーブル\n      file: minimax_h3_flf2v_lora_v1.safetensors\n      strength: 1.0\n      orbit: true\n",
            );
        }
        if setup.refmod_zoning {
            use std::fmt::Write as _;
            let root = rig.path("refmods_root");
            std::fs::create_dir_all(&root).unwrap();
            std::fs::write(rig.path("refmods_dir"), root.display().to_string()).unwrap();
            let _ = writeln!(video_extra, "  refmods_dir: {}", root.display());
            video_extra.push_str("  refmod_dirs: [\"\", \"alt\"]\n  refmod_save_dir: \"alt\"\n");
        }
        if setup.ripple || setup.offer == Offer::All {
            video_extra.push_str(
                "  ripple:\n    lora: H3/minimax_H3_Ripple-v1.safetensors\n    unet: minimax_h3_fl2va_pruned_fp8_Q4_0.gguf\n    pika_lora: H3/pika_h3_flex_fl2va_v1_bf16.safetensors\n    steps: 6\n    sampler: lcm\n    scheduler: simple\n",
            );
        }
        let video_section = if video_extra.is_empty() {
            String::new()
        } else {
            format!("video:\n{video_extra}")
        };
        let still_upscale = if setup.still_upscale {
            "  upscale:\n    model: kandinsky_imagesr_2.0.safetensors\n    vae: ae.safetensors\n"
        } else {
            ""
        };
        let still_bg_remove = if setup.still_background_removal || setup.offer == Offer::All {
            "  background_removal:\n    model: ben3.pth\n"
        } else {
            ""
        };
        let voice = if setup.voice_studio || setup.offer == Offer::All {
            format!("voice:\n  url: http://127.0.0.1:{}\n", rig.voice)
        } else {
            String::new()
        };
        let image_desk = if setup.image_desk {
            format!("image_desk:\n  url: http://127.0.0.1:{}\n", rig.image_desk)
        } else {
            String::new()
        };
        let yaml = format!(
            "comfyui: http://127.0.0.1:{comfy}\n{clean}{voice}{image_desk}llm:\n  url: http://127.0.0.1:{llm}/v1\nmodel:\n  text_encoder: te.safetensors\n  video_vae: vae.safetensors\n  audio_vae: audio.safetensors\n{video}{video_section}{stills}{still_upscale}{still_bg_remove}{upscale}",
            video = if matches!(setup.offer, Offer::Two | Offer::All) {
                TWO
            } else {
                ONE
            },
            stills = match setup.offer {
                Offer::Stills => STILLS.to_owned(),
                Offer::Qwen | Offer::All => format!("{STILLS}{QWEN}"),
                Offer::One | Offer::Two => String::new(),
            },
            comfy = rig.comfy,
            llm = rig.llm,
        );
        let tools = rig.path("tools");
        std::fs::create_dir(&tools).unwrap();
        rig.tools = match setup.ffmpeg {
            Ffmpeg::Real => None,
            Ffmpeg::Missing => Some(tools.into_os_string()),
            Ffmpeg::Held => {
                use std::os::unix::fs::PermissionsExt;
                let script = format!(
                    "#!/bin/sh\n: > '{began}'\nwhile [ -e '{wait}' ]; do sleep 0.05; done\n'{real}' \"$@\"\nended=$?\n: > '{ran}'\nwhile [ -e '{hold}' ]; do sleep 0.05; done\nexit $ended\n",
                    real = on_path("ffmpeg").display(),
                    began = rig.path("ffmpeg_began").display(),
                    wait = rig.path("ffmpeg_wait").display(),
                    ran = rig.path("ffmpeg_ran").display(),
                    hold = rig.path("ffmpeg_hold").display(),
                );
                std::fs::write(tools.join("ffmpeg"), script).unwrap();
                let run = std::fs::Permissions::from_mode(0o755);
                std::fs::set_permissions(tools.join("ffmpeg"), run).unwrap();
                let mut path = vec![tools];
                path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
                Some(std::env::join_paths(path).unwrap())
            }
        };
        rig.start(&yaml).await;
        rig
    }

    /// Every request the stand-ins got, for one service.
    fn calls(&self, service: &str) -> Vec<Value> {
        std::fs::read_to_string(self.path("calls"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|call| call["service"] == service)
            .collect()
    }

    fn posts(&self, service: &str, path: &str) -> Vec<Value> {
        self.calls(service)
            .into_iter()
            .filter(|call| call["method"] == "POST" && call["path"] == path)
            .map(|call| call["body"].clone())
            .collect()
    }

    async fn order(&self, form: Form) -> (u16, Value) {
        let response = self
            .http
            .post(self.url("/api/jobs"))
            .multipart(form)
            .send()
            .await
            .unwrap();
        let status = response.status().as_u16();
        (status, response.json().await.unwrap())
    }

    /// Every file and directory the desk keeps, under its state directory.
    fn kept(&self) -> Vec<PathBuf> {
        fn under(dir: &std::path::Path, found: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(dir).into_iter().flatten() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    under(&path, found);
                }
                found.push(path);
            }
        }
        let mut found = Vec::new();
        under(&self.path("state"), &mut found);
        found.sort();
        found
    }

    /// Orders a video and answers with the job's id.
    async fn ordered(&self, form: Form) -> String {
        let (status, job) = self.order(form).await;
        assert_eq!(status, 201, "{job}");
        job["id"].as_str().unwrap().to_owned()
    }

    async fn get(&self, path: &str) -> (u16, Value) {
        let response = self.http.get(self.url(path)).send().await.unwrap();
        let status = response.status().as_u16();
        (status, response.json().await.unwrap_or(Value::Null))
    }

    /// Sends JSON and answers with the status and what came back.
    async fn send(&self, method: reqwest::Method, path: &str, body: Value) -> (u16, Value) {
        let response = self
            .http
            .request(method, self.url(path))
            .json(&body)
            .send()
            .await
            .unwrap();
        let status = response.status().as_u16();
        (status, response.json().await.unwrap_or(Value::Null))
    }

    async fn labels(&self) -> Vec<Value> {
        let (_, list) = self.get("/api/labels").await;
        list["labels"].as_array().unwrap().clone()
    }

    /// Adds a label and answers with its id.
    async fn label(&self, name: &str) -> String {
        let (status, label) = self
            .send(reqwest::Method::POST, "/api/labels", json!({"name": name}))
            .await;
        assert_eq!(status, 201, "{label}");
        label["id"].as_str().unwrap().to_owned()
    }

    /// Puts a job under a label.
    async fn relabel(&self, id: &str, label: &str) -> (u16, Value) {
        self.send(
            reqwest::Method::PATCH,
            &format!("/api/jobs/{id}"),
            json!({"label": label}),
        )
        .await
    }

    /// The ids of the jobs a list shows: the list of a label, or the one that names none.
    async fn listed(&self, label: Option<&str>) -> Vec<String> {
        let path = label.map_or("/api/jobs".to_owned(), |label| {
            format!("/api/jobs?label={label}")
        });
        let (status, list) = self.get(&path).await;
        assert_eq!(status, 200, "{path}: {list}");
        list["jobs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|job| job["id"].as_str().unwrap().to_owned())
            .collect()
    }

    /// Asks for the jobs of a label to be put in an order.
    async fn reorder(&self, label: &str, jobs: &[&str]) -> (u16, Value) {
        let path = format!("/api/labels/{label}/order");
        self.send(reqwest::Method::PUT, &path, json!({"jobs": jobs}))
            .await
    }

    /// The order of a label, as the desk tells it: the ids of its jobs, and those of the
    /// videos an export joins.
    async fn order_of(&self, label: &str) -> (Vec<String>, Vec<String>) {
        let (status, order) = self.get(&format!("/api/labels/{label}/order")).await;
        assert_eq!(status, 200, "{order}");
        let ids = |key: &str| -> Vec<String> {
            let list = order[key].as_array().unwrap().iter();
            list.map(|id| id.as_str().unwrap().to_owned()).collect()
        };
        (ids("jobs"), ids("videos"))
    }

    /// Joins the videos of a label, downloads the joined MP4 via the browser download endpoint,
    /// and answers with its length in seconds and its decoded frames.
    async fn written(&self, label: &str) -> (f64, Vec<Vec<u8>>) {
        let (status, started) = self.export(label).await;
        assert_eq!(status, 202, "{started}");
        let done = self.exported(label, "done").await;
        assert_eq!(done["failure"], Value::Null, "{done}");
        let download = done["download"].as_str().expect("download url");
        let file = self.download_export(download).await;
        let (seconds, width, height) = probed(&file);
        let size = |n: u64| u32::try_from(n).unwrap();
        (seconds, video::pictures(&file, size(width), size(height)))
    }

    /// Downloads the joined export video at `download_path` into a temp file under the rig dir.
    async fn download_export(&self, download_path: &str) -> PathBuf {
        let response = self.http.get(self.url(download_path)).send().await.unwrap();
        assert_eq!(response.status(), 200, "{download_path}");
        assert_eq!(
            response.headers()["content-type"],
            "video/mp4",
            "{download_path}"
        );
        let disposition = response.headers()["content-disposition"]
            .to_str()
            .unwrap()
            .to_owned();
        assert!(disposition.starts_with("attachment;"), "{disposition}");
        let bytes = response.bytes().await.unwrap();
        let file = self.path("downloaded-export.mp4");
        std::fs::write(&file, &bytes).unwrap();
        file
    }

    /// A job, whichever label it is under.
    async fn job(&self, id: &str) -> Value {
        for label in self.labels().await {
            let (_, list) = self
                .get(&format!(
                    "/api/jobs?label={}",
                    label["id"].as_str().unwrap()
                ))
                .await;
            let found = list["jobs"]
                .as_array()
                .unwrap()
                .iter()
                .find(|job| job["id"] == id);
            if let Some(job) = found {
                return job.clone();
            }
        }
        Value::Null
    }

    /// What ComfyUI's history holds for a prompt: `{}` when there is nothing.
    async fn history(&self, prompt: &str) -> Value {
        self.http
            .get(format!("http://127.0.0.1:{}/history/{prompt}", self.comfy))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    }

    /// The files ComfyUI's output directory holds for the desk.
    fn saved(&self) -> Vec<String> {
        video_desk::job::SAVED_IN
            .into_iter()
            .flat_map(|dir| self.files(&format!("output/{dir}")))
            .collect()
    }

    /// The pictures ComfyUI's input directory holds, with their sizes.
    fn uploaded(&self) -> Vec<(String, u64)> {
        std::fs::read_dir(self.path("input"))
            .map(|entries| {
                entries
                    .map(|entry| {
                        let entry = entry.unwrap();
                        (
                            entry.file_name().to_string_lossy().into_owned(),
                            entry.metadata().unwrap().len(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Waits until the job is in `phase`.
    async fn reaches(&self, id: &str, phase: &str) -> Value {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let job = self.job(id).await;
            if job["phase"] == phase {
                return job;
            }
            assert!(
                Instant::now() < deadline,
                "the job did not reach {phase}: {job}"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Waits until the stand-in for `service` got a POST to `path`.
    async fn posted(&self, service: &str, path: &str) -> Vec<Value> {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let posts = self.posts(service, path);
            if !posts.is_empty() {
                return posts;
            }
            assert!(
                Instant::now() < deadline,
                "{service} got no POST {path}: {:?}",
                self.calls(service)
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    fn graph(&self) -> Value {
        self.posts("comfyui", "/prompt").last().unwrap()["prompt"].clone()
    }

    /// What ComfyUI was asked about its video models, in the order it was asked: "free" for
    /// letting go of them all, asked once or several times in a row, and the file of the
    /// model for each prompt.
    fn swaps(&self) -> Vec<String> {
        let asked = |call: Value| match call["path"].as_str() {
            Some("/free") => Some("free".to_owned()),
            Some("/prompt") => {
                let unet = &call["body"]["prompt"]["136"]["inputs"]["unet_name"];
                Some(unet.as_str().unwrap().to_owned())
            }
            _ => None,
        };
        let calls = self.calls("comfyui").into_iter();
        let mut swaps: Vec<String> = calls.filter_map(asked).collect();
        swaps.dedup_by(|next, last| next == "free" && last == "free");
        swaps
    }

    /// Queues a video in ComfyUI as another program would, made with the model of `unet`.
    /// Answers with the id ComfyUI queued it under.
    async fn elsewhere(&self, unet: &str) -> String {
        let graph = json!({
            "136": {"class_type": "UNETLoader", "inputs": {"unet_name": unet}},
            "92": {"class_type": "SaveVideo", "inputs": {"filename_prefix": "video/other/x"}},
        });
        let queued = self
            .http
            .post(format!("http://127.0.0.1:{}/prompt", self.comfy))
            .json(&json!({"prompt": graph}))
            .send()
            .await
            .unwrap();
        assert_eq!(
            queued.status(),
            200,
            "ComfyUI took the other program's video"
        );
        let answer: Value = queued.json().await.unwrap();
        answer["prompt_id"].as_str().unwrap().to_owned()
    }

    /// The most video models the stand-in for ComfyUI held at once.
    fn most_held(&self) -> String {
        std::fs::read_to_string(self.path("most_held")).unwrap_or_default()
    }

    /// The model the desk offers first, as it tells the page.
    async fn offered(&self) -> Value {
        self.get("/api/info").await.1["default_model"].clone()
    }

    /// Orders a video under a label and waits until it is made. Answers with the job's id.
    async fn made(&self, label: &str) -> String {
        let id = self
            .ordered(words("猫が振り向く").text("label", label.to_owned()))
            .await;
        self.reaches(&id, "done").await;
        id
    }

    /// Asks for the videos of a label to be joined into a downloadable MP4.
    async fn export(&self, label: &str) -> (u16, Value) {
        let path = format!("/api/labels/{label}/export");
        self.send(reqwest::Method::POST, &path, Value::Null).await
    }

    /// Waits until the export of a label is in `phase`.
    async fn exported(&self, label: &str, phase: &str) -> Value {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let (status, answer) = self.get(&format!("/api/labels/{label}/export")).await;
            assert_eq!(status, 200, "{answer}");
            if answer["export"]["phase"] == phase {
                return answer["export"].clone();
            }
            assert!(
                Instant::now() < deadline,
                "the export did not reach {phase}: {answer}"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Uploads a picture into the local asset library and answers with the asset JSON.
    async fn add_asset(&self, bytes: Vec<u8>, name: &str, label: Option<&str>) -> Value {
        let mut form = Form::new().part("file", file(bytes, name));
        if let Some(label) = label {
            form = form.text("label", label.to_owned());
        }
        let response = self
            .http
            .post(self.url("/api/assets"))
            .multipart(form)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 201, "POST /api/assets {name}");
        response.json().await.unwrap()
    }

    /// The names of the files in a directory under the rig's; none when it is not there.
    fn files(&self, dir: &str) -> Vec<String> {
        std::fs::read_dir(self.path(dir))
            .map(|entries| {
                entries
                    .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// What the desk wrote into its log about `label`, without the colours.
    fn logged(&self, label: &str) -> Vec<String> {
        std::fs::read_to_string(self.path("server.log"))
            .unwrap_or_default()
            .lines()
            .filter(|line| line.contains(label))
            .map(|line| {
                let mut plain = String::new();
                let mut escape = false;
                for c in line.chars() {
                    match (escape, c) {
                        (false, '\u{1b}') => escape = true,
                        (false, c) => plain.push(c),
                        (true, 'm') => escape = false,
                        (true, _) => {}
                    }
                }
                plain
            })
            .collect()
    }

    /// Waits until a file is in the rig's directory.
    async fn appears(&self, name: &str) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while !self.path(name).exists() {
            assert!(Instant::now() < deadline, "{name} did not appear");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

/// What `ffprobe` tells of a video: its length in seconds, and the size of its picture.
fn probed(file: &std::path::Path) -> (f64, u64, u64) {
    let ran = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries"])
        .args(["stream=width,height:format=duration", "-of", "json"])
        .arg(file)
        .output()
        .unwrap();
    assert!(ran.status.success(), "ffprobe {}", file.display());
    let told: Value = serde_json::from_slice(&ran.stdout).unwrap();
    (
        told["format"]["duration"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap(),
        told["streams"][0]["width"].as_u64().unwrap(),
        told["streams"][0]["height"].as_u64().unwrap(),
    )
}

/// What a log line tells after `said`, its message, leaving out the job it names: where the
/// desk would tell a reason. The time before the message, and the id of the job (its date and
/// time), hold numbers of their own.
fn beyond(line: &str, said: &str) -> String {
    let (_, after) = line.split_once(said).unwrap_or_default();
    after
        .split_whitespace()
        .filter(|field| !field.starts_with("job="))
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn a_reason_is_looked_for_beyond_the_time_and_the_job() {
    let said = "the prompt could not be checked";
    // the line that tells no reason holds 500 in its time and in the job's id
    let quiet = format!(
        "2026-11-27T05:50:06.500123Z  WARN video_desk::desk: {said} job=20261127-055006-2469"
    );
    assert!(quiet.contains("500"));
    assert!(!beyond(&quiet, said).contains("500"), "{quiet}");
    for told in [
        format!(
            "2026-11-27T05:51:16.123456Z  WARN video_desk::desk: {said}: HTTP 500 job=20261127-055116-2a4b"
        ),
        format!(
            "2026-11-27T05:51:16.123456Z  WARN video_desk::desk: {said} job=20261127-055116-2a4b why=500"
        ),
    ] {
        assert!(beyond(&told, said).contains("500"), "{told}");
    }
}

/// Whether `name` is `<label>-<date>-<time>.mp4`.
fn named_after(name: &str, label: &str) -> bool {
    name.strip_prefix(label)
        .and_then(|rest| rest.strip_suffix(".mp4"))
        .is_some_and(|stamp| {
            stamp.len() == 16
                && stamp.bytes().enumerate().all(|(n, b)| match n {
                    0 | 9 => b == b'-',
                    _ => b.is_ascii_digit(),
                })
        })
}

/// The stem of the take a prefix the desk had ComfyUI save under names.
fn saved_stem(prefix: &str) -> Option<&str> {
    prefix.strip_prefix(".video-desk/")
}

fn words(instruction: &str) -> Form {
    Form::new().text("instruction", instruction.to_owned())
}

fn file(bytes: Vec<u8>, name: &str) -> Part {
    Part::bytes(bytes).file_name(name.to_owned())
}

#[tokio::test]
async fn words_become_a_video() {
    let rig = Rig::new().await;
    let id = rig.ordered(words("猫が振り向く")).await;
    let job = rig.reaches(&id, "done").await;

    let asked = rig.posts("llm", "/v1/chat/completions");
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(
        asked[0]["texts"],
        json!([
            "Length of the video: 5 seconds. Frame: 16:9, landscape.",
            "Timeline:\n猫が振り向く"
        ])
    );
    assert_eq!(
        asked[0]["order"],
        json!([
            "pictures", "setting", "scene", "steps", "camera", "keeps", "sounds", "words", "does",
            "how", "seconds"
        ]),
        "the order the LLM writes its answer in: the user's own words before their translation"
    );
    assert_eq!(
        job["prompt"],
        "integrated_multimodal_description: [Shot 1] A video of: 猫が振り向く A static camera. It begins. Slowly. It happens. Preserving everything else.\n\
         \n\
         overall_soundscape: A soft thud. No speech.\n\
         \n\
         non_diegetic_music: N/A",
        "put together from the LLM's parts in official MiniMax H3 base-en format, with background music ruled out"
    );
    assert!(job.get("gist").is_none(), "no redundant gist field");

    let graph = rig.graph();
    assert_eq!(graph["133"]["class_type"], "MiniMaxH3ImageToVideo");
    assert_eq!(graph["133"]["inputs"]["prompt"], job["prompt"]);
    assert_eq!(graph["133"]["inputs"]["length"], 124);
    assert_eq!(graph["131"]["inputs"]["noise_seed"], job["seed"]);
    assert_eq!(
        graph["92"]["inputs"]["filename_prefix"],
        format!(".video-desk/{id}")
    );

    assert_eq!(job["video"], "video.mp4");
    let sample = std::fs::read(format!("{SUPPORT}/sample.mp4")).unwrap();
    let part = rig
        .http
        .get(rig.url(&format!("/api/jobs/{id}/video")))
        .header("range", "bytes=0-99")
        .send()
        .await
        .unwrap();
    assert_eq!(part.status(), 206, "a player can seek");
    assert_eq!(part.headers()["content-type"], "video/mp4");
    assert_eq!(part.bytes().await.unwrap()[..], sample[..100]);
    assert!(
        job["took"]["generating"].as_f64().unwrap() > 0.0,
        "{}",
        job["took"]
    );
}

#[tokio::test]
async fn a_video_of_one_second_is_asked_of_comfyui_as_22_frames() {
    let rig = Rig::new().await;
    let id = rig
        .ordered(words("猫が瞬きする").text("seconds", "1"))
        .await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job["seconds"], 1);

    let asked = rig.posts("llm", "/v1/chat/completions");
    assert_eq!(
        asked[0]["texts"][0],
        "Length of the video: 1 second. Frame: 16:9, landscape."
    );
    let prompt = job["prompt"].as_str().unwrap();
    assert!(
        prompt.starts_with("integrated_multimodal_description: [Shot 1] ")
            && prompt.contains("It begins. Slowly. It happens.")
            && prompt.ends_with("non_diegetic_music: N/A"),
        "official base-en prompt for 1-second video: {prompt}"
    );
    assert_eq!(rig.graph()["133"]["inputs"]["length"], 22);
}

#[tokio::test]
async fn a_photo_turned_by_its_exif_data_reaches_the_llm_upright_and_comfyui_as_it_is() {
    let rig = Rig::new().await;
    let photo = photo_on_its_side();
    let form = words("猫が振り向く").part("first", file(photo.clone(), "photo.jpg"));
    let id = rig.ordered(form).await;
    let job = rig.reaches(&id, "done").await;
    let first = &job["pictures"]["first"];
    assert_eq!(
        (&first["width"], &first["height"]),
        (&json!(20), &json!(40))
    );

    // the LLM is shown the photo as it is seen: 20 wide, 40 high, red at the top
    let asked = &rig.posts("llm", "/v1/chat/completions")[0];
    let url = asked["pictures"][0].as_str().unwrap();
    let bytes = base64::Engine::decode(
        &base64::engine::general_purpose::STANDARD,
        url.strip_prefix("data:image/jpeg;base64,").unwrap(),
    )
    .unwrap();
    let seen = image::load_from_memory(&bytes).unwrap().to_rgb8();
    assert_eq!(seen.dimensions(), (20, 40));
    let [r, _, b] = seen.get_pixel(10, 2).0;
    assert!(r > 200 && b < 60, "red at the top: {r} {b}");
    // ComfyUI is given the file as it came, and turns it itself
    let kept = std::fs::read(rig.path(&format!("state/jobs/{id}/first.jpg"))).unwrap();
    assert_eq!(kept, photo);
}

#[tokio::test]
async fn pictures_reach_the_llm_and_comfyui() {
    let rig = Rig::new().await;
    let form = words("彼女が振り向く")
        .text("seconds", "8")
        .text("shape", "tall")
        .text("seed", "42")
        .part("first", file(png(64, 36), "a.png"))
        .part("last", file(png(64, 36), "b.png"))
        .part("ref", file(png(80, 40), "sheet.png"));
    let id = rig.ordered(form).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job["seed"], 42);
    let sheet = png(80, 40);
    let expected_asset = video_desk::assets::id_of(&sheet);
    assert_eq!(
        job["pictures"],
        json!({
            "first": {"file": "first.png", "width": 64, "height": 36, "name": "a.png"},
            "last": {"file": "last.png", "width": 64, "height": 36, "name": "b.png"},
            "base": null,
            "refs": [{"file": "ref1.png", "width": 80, "height": 40, "name": "sheet.png", "asset": expected_asset}],
        })
    );

    let asked = &rig.posts("llm", "/v1/chat/completions")[0];
    assert_eq!(
        asked["texts"],
        json!([
            "Length of the video: 8 seconds. Frame: 9:16, portrait.",
            "First frame:",
            "Last frame:",
            "Reference image <Picture 1>:",
            "Timeline:\n彼女が振り向く"
        ])
    );
    assert_eq!(
        asked["images"],
        json!([
            "data:image/jpeg;base64,",
            "data:image/jpeg;base64,",
            "data:image/jpeg;base64,"
        ])
    );
    let ref_prompt = job["prompt"].as_str().unwrap();
    assert!(
        ref_prompt.starts_with("subject_definitions:\n<Subject 1> is the thing 1 in <Picture 1>.\n\nsummary:\n[reference generation] "),
        "Ref2VA prompt uses official ref-en 6-section format binding <Picture 1> to <Subject 1>: {ref_prompt}"
    );
    assert!(
        !ref_prompt.contains("How the reference pictures align"),
        "Ref2VA + MiniMaxH3AddGuide must never emit FL2VA keyframe alignment lines that collide with <Picture 1>: {ref_prompt}"
    );

    let uploads = rig.posts("comfyui", "/upload/image");
    assert_eq!(uploads.len(), 3, "{uploads:?}");
    let graph = rig.graph();
    assert_eq!(graph["133"]["class_type"], "MiniMaxH3ReferenceToVideo");
    assert_eq!(graph["133"]["inputs"]["length"], 192);
    assert_eq!(
        graph["115"]["inputs"]["aspect_ratio"],
        "9:16 (Portrait Widescreen)"
    );
    assert_eq!(
        graph["load_first"]["inputs"]["image"],
        uploads[0]["filename"]
    );
    assert_eq!(
        graph["load_last"]["inputs"]["image"],
        uploads[1]["filename"]
    );
    assert_eq!(
        graph["load_ref1"]["inputs"]["image"],
        uploads[2]["filename"]
    );
    assert_eq!(
        uploads[0]["filename"], uploads[1]["filename"],
        "the same picture is kept once"
    );
    assert_eq!(graph["pin_last"]["inputs"]["frame_idx"], -1);

    let thumb = rig
        .http
        .get(rig.url(&format!("/api/jobs/{id}/pictures/ref1.thumb.jpg")))
        .send()
        .await
        .unwrap();
    assert_eq!(thumb.status(), 200);
    assert_eq!(thumb.headers()["content-type"], "image/jpeg");
    for other in ["job.json", "ref2.png", "..%2Fx"] {
        let response = rig
            .http
            .get(rig.url(&format!("/api/jobs/{id}/pictures/{other}")))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 404, "{other}");
    }
}

#[tokio::test]
async fn the_pictures_of_an_earlier_job_can_be_used_again() {
    let rig = Rig::new().await;
    let form = words("彼女が振り向く")
        .part("first", file(png(64, 36), "a.png"))
        .part("last", file(png(64, 36), "b.png"))
        .part("ref", file(png(80, 40), "sheet.png"));
    let id = rig.ordered(form).await;
    rig.reaches(&id, "done").await;

    let again = words("今度は手を振る")
        .text("raw", "true")
        .text("first", format!("job:{id}/first.png"))
        .text("ref", format!("job:{id}/ref1.png"));
    let second = rig.ordered(again).await;
    let job = rig.reaches(&second, "done").await;
    assert_eq!(job["pictures"]["first"]["width"], 64);
    assert_eq!(job["pictures"]["last"], Value::Null);
    assert_eq!(job["prompt"], "今度は手を振る", "raw: as written");
    assert!(job.get("gist").is_none());
    assert_eq!(
        rig.posts("llm", "/v1/chat/completions").len(),
        1,
        "the LLM is not asked for a raw prompt"
    );
    assert_eq!(rig.graph()["133"]["inputs"]["prompt"], "今度は手を振る");
}

#[tokio::test]
async fn a_prompt_is_neither_written_apart_from_an_order_nor_translated() {
    let rig = Rig::new().await;
    let before = rig.kept();
    let post = |path: &str| rig.http.post(rig.url(path));
    let none = post("/api/nothing").send().await.unwrap();
    assert_eq!(none.status(), 404);
    let none = none.text().await.unwrap();
    for (path, asked) in [
        (
            "/api/prompts",
            post("/api/prompts").multipart(words("猫が振り向く").text("label", "default")),
        ),
        (
            "/api/translate",
            post("/api/translate").json(&json!({"text": "He waves.", "to": "ja"})),
        ),
    ] {
        let answer = asked.send().await.unwrap();
        assert_eq!(answer.status(), 404, "{path}");
        assert_eq!(
            answer.text().await.unwrap(),
            none,
            "{path}: as a path the desk does not know"
        );
    }
    assert!(
        rig.posts("llm", "/v1/chat/completions").is_empty(),
        "the LLM is not asked"
    );
    assert_eq!(rig.kept(), before, "nothing is kept");
}

#[tokio::test]
async fn an_order_that_brings_its_prompt_is_made_with_it_as_it_is() {
    let mut rig = Rig::two().await;
    let prompt = "A cat sits on a sofa.\n\nTimeline:\n- [0s-5s] The cat turns its head.";
    let form = with_model("猫が振り向く", "本体 B")
        .text("prompt", format!("\n{prompt}\n"))
        .part("ref", file(png(80, 40), "sheet.png"));
    let (status, job) = rig.order(form).await;
    assert_eq!(status, 201, "{job}");
    let id = job["id"].as_str().unwrap();
    assert_eq!(job["instruction"], "猫が振り向く", "the user's own words");
    assert_eq!(job["raw"], false, "which are not the prompt");
    assert_eq!(job["wording"], "given");
    assert_eq!(job["prompt"], prompt, "there from the start");

    let done = rig.reaches(id, "done").await;
    assert!(
        rig.posts("llm", "/v1/chat/completions").is_empty(),
        "the LLM is not asked"
    );
    let graph = rig.graph();
    assert_eq!(graph["133"]["class_type"], "MiniMaxH3ReferenceToVideo");
    assert_eq!(
        graph["133"]["inputs"]["prompt"], prompt,
        "nothing is added: no line about music, no sentence for the reference picture"
    );
    assert_eq!(graph["136"]["inputs"]["unet_name"], "model-b.safetensors");
    assert_eq!(
        done["model"]["name"], "本体 B",
        "made with the model it names"
    );
    assert_eq!(done["instruction"], "猫が振り向く");
    assert_eq!(done["prompt"], prompt);
    assert!(done.get("gist").is_none());
    assert_eq!(done["took"]["writing"], Value::Null);

    rig.stop_server();
    rig.start_server().await;
    let kept = rig.job(id).await;
    assert_eq!(kept["wording"], "given", "kept with the job");
    assert_eq!(kept["prompt"], prompt);
}

#[tokio::test]
async fn a_prompt_that_comes_without_words_is_words_used_as_they_are() {
    let mut rig = Rig::new().await;
    let (status, job) = rig
        .order(Form::new().text("prompt", "A cat turns its head."))
        .await;
    assert_eq!(status, 201, "{job}");
    assert_eq!(job["instruction"], "A cat turns its head.");
    assert_eq!(job["raw"], true);
    assert_eq!(job["wording"], "written");
    let raw = job["id"].as_str().unwrap();
    let done = rig.reaches(raw, "done").await;
    assert_eq!(done["prompt"], "A cat turns its head.");
    assert_eq!(
        rig.graph()["133"]["inputs"]["prompt"],
        "A cat turns its head."
    );
    assert!(rig.posts("llm", "/v1/chat/completions").is_empty());
    rig.stop_server();
    rig.start_server().await;
    let kept = rig.job(raw).await;
    assert_eq!(kept["raw"], true, "kept with the job");
    assert_eq!(kept["instruction"], "A cat turns its head.");

    // an empty prompt is none: the LLM writes one
    let id = rig.ordered(words("猫が振り向く").text("prompt", " ")).await;
    let done = rig.reaches(&id, "done").await;
    assert_eq!(done["wording"], "written");
    assert_eq!(rig.posts("llm", "/v1/chat/completions").len(), 1);
    assert!(
        done["prompt"]
            .as_str()
            .unwrap()
            .contains("integrated_multimodal_description: [Shot 1]"),
        "{done}"
    );
}

#[tokio::test]
async fn a_picture_can_be_picked_from_the_local_asset_library() {
    let rig = Rig::new().await;
    let study = rig.label("study").await;
    let asset = rig.add_asset(png(48, 32), "絵.png", Some(&study)).await;
    let asset_id = asset["id"].as_str().unwrap().to_owned();
    assert_eq!(asset["name"], "絵.png");
    assert_eq!(
        (&asset["width"], &asset["height"]),
        (&json!(48), &json!(32))
    );
    assert_eq!(asset["labels"], json!([study]));

    let (_, list) = rig.get("/api/assets").await;
    assert_eq!(list["assets"].as_array().unwrap().len(), 1, "{list}");
    assert_eq!(list["assets"][0]["id"], asset_id);

    let (_, filtered) = rig.get(&format!("/api/assets?label={study}")).await;
    assert_eq!(filtered["assets"].as_array().unwrap().len(), 1);
    let (_, other) = rig.get("/api/assets?label=default").await;
    assert!(other["assets"].as_array().unwrap().is_empty());

    let thumb = rig
        .http
        .get(rig.url(&format!("/api/assets/{asset_id}/thumb")))
        .send()
        .await
        .unwrap();
    assert_eq!(thumb.status(), 200);
    let full = rig
        .http
        .get(rig.url(&format!("/api/assets/{asset_id}")))
        .send()
        .await
        .unwrap();
    assert_eq!(full.status(), 200);

    let id = rig
        .ordered(words("猫").text("first", format!("asset:{asset_id}")))
        .await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(
        job["pictures"]["first"],
        json!({"file": "first.png", "width": 48, "height": 32, "name": "絵.png", "asset": asset_id}),
        "named after the local asset it came from"
    );

    // deleting the asset removes it from the library without breaking existing jobs
    let (status, _) = rig
        .send(
            reqwest::Method::DELETE,
            &format!("/api/assets/{asset_id}"),
            Value::Null,
        )
        .await;
    assert_eq!(status, 204);
    let (status, refused) = rig
        .order(words("猫").text("last", format!("asset:{asset_id}")))
        .await;
    assert_eq!(status, 400);
    assert_eq!(refused["error"], "picture_gone");
    assert_eq!(refused["slot"], "last");
}

#[tokio::test]
async fn a_picture_that_is_gone_is_told_with_its_slot() {
    let rig = Rig::stills().await;
    let refused = |form: Form| async {
        let (status, said) = rig.order(form).await;
        (status, said["error"].clone(), said["slot"].clone())
    };
    let gone = |slot: &str| (400, json!("picture_gone"), json!(slot));

    // an asset that does not exist in the local library
    assert_eq!(
        refused(words("猫").text("ref", "asset:0123456789abcdef")).await,
        gone("ref1")
    );

    // a picture of a job that was deleted
    let job = rig
        .ordered(words("猫").part("first", file(png(64, 36), "a.png")))
        .await;
    rig.reaches(&job, "done").await;
    let (status, _) = rig
        .send(
            reqwest::Method::DELETE,
            &format!("/api/jobs/{job}"),
            Value::Null,
        )
        .await;
    assert_eq!(status, 204);
    assert_eq!(
        refused(words("猫").text("first", format!("job:{job}/first.png"))).await,
        gone("first")
    );

    // the still of a take that was deleted, while the job stays
    rig.set("sample_still", "made.png");
    std::fs::write(rig.path("made.png"), png(96, 54)).unwrap();
    let made = rig.ordered(still("窓辺で眠る猫")).await;
    rig.reaches(&made, "done").await;
    let second = rig.added(&made).await;
    rig.take_reaches(&made, second, "done").await;
    assert_eq!(rig.delete_take(&made, &second.to_string()).await.0, 204);
    assert_eq!(
        refused(still("猫を白くする").text("base", format!("still:{made}/{second}"))).await,
        gone("base")
    );
    // the take that stays is a picture as before
    let next = rig
        .ordered(still("猫を白くする").text("base", format!("still:{made}/1")))
        .await;
    assert_eq!(
        rig.reaches(&next, "done").await["pictures"]["base"]["width"],
        96
    );
}

#[tokio::test]
async fn a_video_is_ordered_with_a_setting_beside_its_timeline_or_alone() {
    let rig = Rig::new().await;
    let setting = "夕方の海辺。カメラは引きで固定。";
    let id = rig
        .ordered(words("猫が振り向く").text("setting", setting))
        .await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job["setting"], setting);
    assert_eq!(job["instruction"], "猫が振り向く");
    let asked = rig.posts("llm", "/v1/chat/completions");
    assert_eq!(
        asked[0]["texts"],
        json!([
            "Length of the video: 5 seconds. Frame: 16:9, landscape.",
            format!("Setting:\n{setting}"),
            "Timeline:\n猫が振り向く"
        ]),
        "the two parts apart"
    );

    // a setting alone, and a timeline alone
    let id = rig.ordered(Form::new().text("setting", setting)).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job["instruction"], "");
    let asked = rig.posts("llm", "/v1/chat/completions");
    assert_eq!(
        asked[1]["texts"],
        json!([
            "Length of the video: 5 seconds. Frame: 16:9, landscape.",
            format!("Setting:\n{setting}")
        ])
    );
    let id = rig.ordered(words("猫が振り向く")).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job.get("setting"), None, "{job}");

    for (form, error) in [
        (words(" ").text("setting", "\n"), "instruction_empty"),
        (
            words("猫").text("kind", "still").text("setting", setting),
            "setting_not_taken",
        ),
        (
            words("A cat.").text("raw", "true").text("setting", setting),
            "setting_not_taken",
        ),
        (
            words("猫")
                .text("prompt", "A cat.")
                .text("setting", setting),
            "setting_not_taken",
        ),
    ] {
        let (status, refused) = rig.order(form).await;
        assert_eq!(status, 400, "{refused}");
        assert_eq!(refused["error"], error, "{refused}");
    }
}

#[tokio::test]
async fn orders_that_cannot_be_made_are_refused_with_the_reason() {
    let rig = Rig::new().await;
    for (form, error) in [
        (words("   "), "instruction_empty"),
        (words("猫").text("seconds", "4"), "seconds_not_offered"),
        (
            (0..10).fold(words("猫"), |form, n| {
                form.part("ref", file(png(4, 4), &format!("{n}.png")))
            }),
            "too_many_refs",
        ),
        (words("猫").text("shape", "round"), "invalid"),
        (words("猫").text("first", "/etc/passwd"), "invalid"),
    ] {
        let (status, refused) = rig.order(form).await;
        assert_eq!(status, 400, "{refused}");
        assert_eq!(refused["error"], error, "{refused}");
    }
    let (status, refused) = rig
        .order(
            words("猫")
                .part("first", file(png(4, 4), "ok.png"))
                .part("ref", file(b"not a picture".to_vec(), "notes.txt")),
        )
        .await;
    assert_eq!(status, 400);
    assert_eq!(refused["error"], "picture_unusable");
    assert_eq!(refused["slot"], "ref1");
    let list: Value = rig
        .http
        .get(rig.url("/api/jobs"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list["jobs"], json!([]), "nothing was queued");
    assert_eq!(
        std::fs::read_dir(rig.path("state/jobs")).unwrap().count(),
        0,
        "nothing was kept"
    );
}

#[tokio::test]
async fn words_the_llm_left_out_are_asked_for_again_and_fail_the_take_when_they_stay_out() {
    let rig = Rig::new().await;
    let order = "猫がゆっくり振り向いて、一度だけ鳴く";
    // the LLM hands every part of the instruction to a step but this one
    rig.set("llm_forgets", "ゆっくり振り向いて、");
    let id = rig.ordered(words(order)).await;
    let job = rig.reaches(&id, "done").await;
    let asked = rig.posts("llm", "/v1/chat/completions");
    assert_eq!(asked.len(), 2, "asked again: {asked:?}");
    assert_eq!(
        asked[0]["texts"].as_array().unwrap().len(),
        2,
        "nothing is missing the first time"
    );
    assert_eq!(
        asked[1]["texts"][2],
        "Your last answer left these parts of the request out of \"setting\" and of every \
         step's \"words\": 「ゆっくり振り向いて」. Hand them out too."
    );
    assert!(
        job["prompt"]
            .as_str()
            .unwrap()
            .contains("A video of: 猫がゆっくり振り向いて、一度だけ鳴く"),
        "nothing is missing in the end"
    );

    // an LLM that does not listen: the video is not made of what it wrote
    rig.set("llm_deaf", "");
    let id = rig.ordered(words(order)).await;
    let job = rig.reaches(&id, "failed").await;
    assert_eq!(
        rig.posts("llm", "/v1/chat/completions").len(),
        2 + 3,
        "three tries"
    );
    assert_eq!(job["failure"]["at"], "llm");
    assert_eq!(
        job["failure"]["message"], "prompt に入らなかった部分: 「ゆっくり振り向いて」",
        "the user is told what did not arrive"
    );
    assert_eq!(job["prompt"], Value::Null, "{job}");
    assert_eq!(
        rig.posts("comfyui", "/prompt").len(),
        1,
        "nothing is queued but the first video"
    );
}

#[tokio::test]
async fn a_long_30s_japanese_prompt_splits_into_sections_and_completes_all_clips() {
    let mut rig = Rig::stand_ins();
    let yaml = format!(
        "comfyui: http://127.0.0.1:{}\nllm:\n  url: http://127.0.0.1:{}/v1\nmodel:\n  text_encoder: te.safetensors\n  video_vae: vae.safetensors\n  audio_vae: audio.safetensors\n{ONE}video:\n  seconds: [1, 3, 5, 8, 15, 22, 30]\n  default_seconds: 5\n",
        rig.comfy, rig.llm,
    );
    rig.start(&yaml).await;
    let setting = "3Dアニメ調のセルシェーディング表現。".repeat(25);
    let instruction = "白いタイル床の上で激しいダンスを踊り、ターンとジャンプを決める。".repeat(30);
    let id = rig
        .ordered(
            reqwest::multipart::Form::new()
                .text("setting", setting)
                .text("instruction", instruction)
                .text("seconds", "30"),
        )
        .await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(
        job["chain_clips"], 7,
        "30s video chains into 7 clips: {job}"
    );
    assert_eq!(
        job["clip_prompts"].as_array().map(Vec::len),
        Some(7),
        "all 7 clip prompts were produced: {job}"
    );
    let asked = rig.posts("llm", "/v1/chat/completions");
    let setting_calls: Vec<_> = asked
        .iter()
        .filter(|req| req["asked"] == "video_setting")
        .collect();
    let section_calls: Vec<_> = asked
        .iter()
        .filter(|req| req["asked"] == "video_section")
        .collect();
    assert!(
        setting_calls.len() >= 2,
        "long setting must split into multiple video_setting chunks: {asked:?}"
    );
    assert!(
        section_calls.len() >= 3,
        "long timeline must split into multiple video_section chunks: {asked:?}"
    );
    assert!(
        asked
            .iter()
            .all(|req| req["max_tokens"].as_u64().unwrap_or(0) >= 4096),
        "every chunk call must request >= 4096 max_tokens: {asked:?}"
    );
}

#[tokio::test]
async fn long_video_retries_only_the_section_that_missed_words_and_bisects_when_retries_still_miss()
{
    let mut rig = Rig::stand_ins();
    let yaml = format!(
        "comfyui: http://127.0.0.1:{}\nllm:\n  url: http://127.0.0.1:{}/v1\nmodel:\n  text_encoder: te.safetensors\n  video_vae: vae.safetensors\n  audio_vae: audio.safetensors\n{ONE}video:\n  seconds: [1, 3, 5, 8, 15, 22, 30]\n  default_seconds: 5\n",
        rig.comfy, rig.llm,
    );
    rig.start(&yaml).await;

    let sec1 = "【0〜10秒】白い床の上で彼女が両手を腰に当てて立ち、リズムに合わせて肩を左右に揺らす。右足を一歩前に踏み出してカメラへ笑顔を向ける。左手を軽く振って合図を送り、その場で小さくステップを踏む。";
    let sec2 = "【10〜20秒】右手を高く掲げながら左へ3歩サイドステップし、その場で大きくジャンプする。着地と同時に両腕を水平に広げて胸を張り、素早く右回りに一回転ターンを決める。ツインテールが大きく横に広がる。";
    let sec3 = "【20〜30秒】カメラへ向かって明るく叫びながら2歩駆け寄り、両手でハートを作ってウインクする。後ろへ軽やかにステップバックし、最後に右手を斜め上に突き上げて決めポーズを保つ。";
    let timeline = format!("{sec1}\n\n{sec2}\n\n{sec3}");

    // Case 1: Only section 2 misses a phrase on its first try -> sections 1 and 3 are never retried.
    rig.set("llm_forgets", "右回りに一回転ターン");
    let id = rig
        .ordered(
            reqwest::multipart::Form::new()
                .text("instruction", timeline.clone())
                .text("seconds", "30"),
        )
        .await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job["chain_clips"], 7, "chained into 7 clips: {job}");
    let asked = rig.posts("llm", "/v1/chat/completions");
    assert_eq!(
        asked.len(),
        4,
        "3 sections + 1 retry for section 2 only (no wasted rebuild of section 1 or 3): {asked:?}"
    );
    assert_eq!(
        asked[0]["asked"], "video_prompt",
        "section 1 opens the video"
    );
    assert_eq!(asked[1]["asked"], "video_section", "section 2 first try");
    assert_eq!(
        asked[2]["asked"], "video_section",
        "section 2 targeted retry"
    );
    assert_eq!(asked[3]["asked"], "video_section", "section 3 single try");

    // Case 2: Section 2 keeps dropping the phrase whenever a section exceeds 80 chars -> adaptive
    // bisection splits section 2 into two smaller halves and passes without rebuilding section 1.
    rig.set("llm_forgets_over", "80");
    let id2 = rig
        .ordered(
            reqwest::multipart::Form::new()
                .text("instruction", timeline)
                .text("seconds", "30"),
        )
        .await;
    let job2 = rig.reaches(&id2, "done").await;
    assert_eq!(
        job2["chain_clips"], 7,
        "completed after adaptive bisection: {job2}"
    );
    let asked_all = rig.posts("llm", "/v1/chat/completions");
    let run2 = &asked_all[4..];
    let sec1_calls = run2
        .iter()
        .filter(|req| req["asked"] == "video_prompt")
        .count();
    assert_eq!(
        sec1_calls, 1,
        "section 1 stays untouched when section 2 bisects: {run2:?}"
    );
    assert!(
        run2.len() >= 6,
        "section 2 failed twice then bisected into smaller passing halves: {run2:?}"
    );
}

#[tokio::test]
async fn long_setting_sends_first_and_refs_once_and_last_frame_only_to_final_section() {
    let mut rig = Rig::stand_ins();
    let yaml = format!(
        "comfyui: http://127.0.0.1:{}\nllm:\n  url: http://127.0.0.1:{}/v1\nmodel:\n  text_encoder: te.safetensors\n  video_vae: vae.safetensors\n  audio_vae: audio.safetensors\n{ONE}video:\n  seconds: [1, 3, 5, 8, 15, 22, 30]\n  default_seconds: 5\n",
        rig.comfy, rig.llm,
    );
    rig.start(&yaml).await;

    let setting = "明るい白いタイルのダンススタジオ。設定画のキャラクターが白いパーカーを着ている。天井から均一な照明が差し込み、壁一面には大きな鏡が張られている。床には反射が映り、後ろのスピーカーから音楽が鳴っている。".repeat(3);
    let timeline = [
        "【0〜10秒】カメラの前で右手を高く上げてリズムを取り、左足を一歩前に踏み出して明るい笑顔を向ける。腰を軽く左右に揺らしながら肩を弾ませ、左手を腰に添えて軽快にステップを踏み続け、視線を正面に保つ。",
        "【10〜20秒】その場で素早く右回りに一回転ターンを決め、着地と同時に両腕を大きく水平に広げて前へ二歩ステップする。髪とパーカーの裾が動きに合わせて大きく揺れ、視線をカメラに戻しながら胸を張る。",
        "【20〜30秒】最後に後ろへ軽やかに二歩下がりながらカメラへ明るくウインクし、右手を斜め上に力強く掲げて胸を張る。左手を腰に当てたまま、満面の笑顔でその決めポーズを最後までしっかりと保つ。",
    ]
    .join("\n\n");

    let img = png(64, 36);
    let id = rig
        .ordered(
            reqwest::multipart::Form::new()
                .text("setting", setting)
                .text("instruction", timeline)
                .text("seconds", "30")
                .part("first", file(img.clone(), "first.png"))
                .part("last", file(img.clone(), "last.png"))
                .part("ref", file(img, "ref.png")),
        )
        .await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(
        job["chain_clips"], 7,
        "30s video chains into 7 clips: {job}"
    );
    let asked = rig.posts("llm", "/v1/chat/completions");
    let setting_calls: Vec<_> = asked
        .iter()
        .filter(|r| r["asked"] == "video_setting")
        .collect();
    let section_calls: Vec<_> = asked
        .iter()
        .filter(|r| r["asked"] == "video_section")
        .collect();
    assert!(setting_calls.len() >= 2, "setting split: {asked:?}");
    assert_eq!(section_calls.len(), 3, "3 explicit sections: {asked:?}");

    // First setting chunk receives First + Reference (2 images), NOT Last.
    assert_eq!(
        setting_calls[0]["images"].as_array().map(Vec::len),
        Some(2),
        "first setting chunk sees first+ref: {:?}",
        setting_calls[0]
    );
    assert!(
        setting_calls[1..]
            .iter()
            .all(|r| r["images"].as_array().is_some_and(Vec::is_empty)),
        "continuation setting chunks resend no images: {setting_calls:?}"
    );
    // Middle timeline sections send no images; final section receives Last frame (1 image).
    assert!(
        section_calls[..section_calls.len() - 1]
            .iter()
            .all(|r| r["images"].as_array().is_some_and(Vec::is_empty)),
        "non-final timeline sections send no images: {section_calls:?}"
    );
    assert_eq!(
        section_calls
            .last()
            .and_then(|r| r["images"].as_array())
            .map(Vec::len),
        Some(1),
        "final timeline section receives Last frame: {:?}",
        section_calls.last()
    );
}

#[tokio::test]
async fn a_failure_says_where_it_happened() {
    let rig = Rig::new().await;
    rig.set("llm_down", "");
    let id = rig.ordered(words("猫")).await;
    let job = rig.reaches(&id, "failed").await;
    assert_eq!(job["failure"]["at"], "llm");
    assert!(
        job["failure"]["message"].as_str().unwrap().contains("500"),
        "{job}"
    );
    rig.clear("llm_down");

    rig.set("llm_reply", "I would rather not.");
    let id = rig.ordered(words("猫")).await;
    let job = rig.reaches(&id, "failed").await;
    assert_eq!(job["failure"]["at"], "llm");
    assert_eq!(
        rig.posts("llm", "/v1/chat/completions").len(),
        1 + 3,
        "asked three times before giving up"
    );
    rig.clear("llm_reply");

    rig.set("comfy_reject", "");
    let id = rig.ordered(words("猫")).await;
    let job = rig.reaches(&id, "failed").await;
    assert_eq!(job["failure"]["at"], "comfyui");
    assert_eq!(
        job["failure"]["message"],
        "Prompt outputs failed validation; UNETLoader: Value not in list (unet_name)"
    );
    rig.clear("comfy_reject");

    rig.set("comfy_error", "");
    let id = rig.ordered(words("猫")).await;
    let job = rig.reaches(&id, "failed").await;
    assert_eq!(
        job["failure"],
        json!({"at": "comfyui", "message": "SamplerCustomAdvanced: CUDA out of memory"})
    );
}

#[tokio::test]
async fn a_job_can_be_stopped_while_it_waits_or_runs() {
    let rig = Rig::new().await;
    rig.set("hold", "");
    let running = rig.ordered(words("一本目")).await;
    let waiting = rig.ordered(words("二本目")).await;
    rig.reaches(&running, "generating").await;
    rig.posted("comfyui", "/prompt").await;

    let cancel = |id: &str| {
        rig.http
            .post(rig.url(&format!("/api/jobs/{id}/cancel")))
            .send()
    };
    let stopped: Value = cancel(&waiting).await.unwrap().json().await.unwrap();
    assert_eq!(stopped["phase"], "cancelled", "a queued job ends at once");

    let prompt = rig.job(&running).await["prompt_id"].clone();
    assert_eq!(cancel(&running).await.unwrap().status(), 200);
    rig.reaches(&running, "cancelled").await;
    assert_eq!(
        rig.posts("comfyui", "/queue"),
        [json!({"delete": [prompt]})],
        "taken out of ComfyUI's queue"
    );
    assert_eq!(
        rig.posts("comfyui", "/interrupt"),
        [json!({"prompt_id": prompt})],
        "and interrupted, as it was running"
    );
    assert_eq!(cancel("nope").await.unwrap().status(), 404);
}

#[tokio::test]
async fn deleting_a_job_removes_its_pictures_and_its_video() {
    let rig = Rig::new().await;
    let id = rig
        .ordered(words("猫").part("first", file(png(8, 8), "a.png")))
        .await;
    rig.reaches(&id, "done").await;
    let kept = rig.path(&format!("state/jobs/{id}"));
    assert!(
        kept.join("video.mp4").is_file() && kept.join("first.png").is_file(),
        "kept locally in state_dir"
    );

    let deleted = rig
        .http
        .delete(rig.url(&format!("/api/jobs/{id}")))
        .send()
        .await
        .unwrap();
    assert_eq!(deleted.status(), 204);
    assert!(!kept.exists(), "gone");
    assert_eq!(rig.job(&id).await, Value::Null);
    for path in ["video", "pictures/first.png"] {
        let response = rig
            .http
            .get(rig.url(&format!("/api/jobs/{id}/{path}")))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 404, "{path}");
    }
}

#[tokio::test]
async fn a_restart_keeps_the_jobs_and_goes_on_with_the_one_under_way() {
    let mut rig = Rig::new().await;
    let done = rig.ordered(words("一本目")).await;
    rig.reaches(&done, "done").await;
    rig.set("hold", "");
    let under_way = rig.ordered(words("二本目")).await;
    rig.reaches(&under_way, "generating").await;
    rig.posted("comfyui", "/prompt").await;

    rig.stop_server();
    rig.start_server().await;

    let job = rig.job(&under_way).await;
    assert_eq!(job["phase"], "generating", "{job}");
    rig.clear("hold");
    rig.reaches(&under_way, "done").await;
    assert_eq!(
        rig.posts("comfyui", "/prompt").len(),
        2,
        "the first job and the second, each once"
    );
    let job = rig.job(&done).await;
    assert_eq!(job["phase"], "done");
    let video = rig
        .http
        .get(rig.url(&format!("/api/jobs/{done}/video")))
        .send()
        .await
        .unwrap();
    assert_eq!(video.status(), 200, "still served");
}

#[tokio::test]
async fn the_page_is_told_what_can_be_ordered() {
    let rig = Rig::new().await;
    let answer = reqwest::get(rig.url("/api/info")).await.unwrap();
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(
        answer.headers()["x-desk-version"],
        version,
        "every answer names its version"
    );
    let info: Value = answer.json().await.unwrap();
    assert_eq!(
        info,
        json!({
            "seconds": [1, 3, 5, 8], "default_seconds": 5, "video_megapixels": 0.4,
            "max_refs": 9, "max_ref_videos": 3, "fps": 24,
            "ffmpeg": true, "upscale": false, "still_upscale": false, "still_background_removal": false,
            "upscale_presets": [], "default_rough_upscale": null, "default_cut_upscale": null,
            "video_loras": [],
            "controlnet": false, "default_control_strength": null,
            "ripple": false, "voice_studio": false, "image_desk": false,
            "models": [{"name": "unet", "unet": "unet.safetensors", "steps": 8, "sampler": "euler", "scheduler": "simple", "volume_db": 0}],
            "default_model": "unet",
            "image_models": [], "default_image_model": null, "max_still_pictures": 8,
            "max_steps": 8, "max_takes": 8, "version": version,
        }),
        "a desk whose settings name no image model offers no stills"
    );
    for path in ["/", "/api/jobs", "/api/nothing", "/healthz"] {
        let answer = reqwest::get(rig.url(path)).await.unwrap();
        assert_eq!(answer.headers()["x-desk-version"], version, "{path}");
    }
}

/// An order for a video made with the model of that name.
fn with_model(instruction: &str, model: &str) -> Form {
    words(instruction).text("model", model.to_owned())
}

#[tokio::test]
async fn a_video_is_made_with_the_model_its_order_names() {
    let rig = Rig::two().await;
    let (_, info) = rig.get("/api/info").await;
    assert_eq!(
        info["models"],
        json!([
            {"name": "本体 A", "unet": "model-a.safetensors", "steps": 8, "sampler": "euler", "scheduler": "simple", "volume_db": 0},
            {"name": "本体 B", "unet": "model-b.safetensors", "steps": 20, "sampler": "lcm", "scheduler": "beta", "volume_db": -6},
        ])
    );
    assert_eq!(info["default_model"], "本体 A", "the first, before any job");

    let id = rig.ordered(with_model("猫が振り向く", "本体 B")).await;
    let job = rig.reaches(&id, "done").await;
    let graph = rig.graph();
    assert_eq!(graph["136"]["inputs"]["unet_name"], "model-b.safetensors");
    assert_eq!(graph["128"]["inputs"]["steps"], 20);
    assert_eq!(graph["128"]["inputs"]["scheduler"], "beta");
    assert_eq!(graph["127"]["inputs"]["sampler_name"], "lcm");
    assert_eq!(graph["137"]["inputs"]["clip_name"], "te.safetensors");
    assert_eq!(
        job["model"], info["models"][1],
        "the job says what it was made with"
    );
    let kept: Value = serde_json::from_str(
        &std::fs::read_to_string(rig.path(&format!("state/jobs/{id}/job.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(kept["model"], info["models"][1], "and so does its record");

    let (status, refused) = rig.order(with_model("猫", "本体 C")).await;
    assert_eq!(status, 400, "{refused}");
    assert_eq!(refused["error"], "no_such_model");
    let (status, refused) = rig.order(with_model("猫", "model-a.safetensors")).await;
    assert_eq!((status, &refused["error"]), (400, &json!("no_such_model")));
}

#[tokio::test]
async fn the_first_model_on_offer_is_offered_first_whatever_was_sent_last() {
    let mut rig = Rig::two().await;
    let id = rig.ordered(with_model("猫が振り向く", "本体 B")).await;
    rig.reaches(&id, "done").await;
    // 本体 B turns the sound down between its decoding and the video
    let graph = rig.graph();
    assert_eq!(graph["136"]["inputs"]["unet_name"], "model-b.safetensors");
    let volume = rig.node("AudioAdjustVolume");
    assert_eq!(volume["volume"], -6);
    assert_eq!(volume["audio"], json!(["125", 0]));
    assert_eq!(graph["125"]["class_type"], "VAEDecodeAudio");
    let audio = &rig.node("CreateVideo")["audio"];
    assert_eq!(
        graph[audio[0].as_str().unwrap()]["class_type"],
        "AudioAdjustVolume"
    );
    assert_eq!(
        rig.offered().await,
        "本体 A",
        "the first, though 本体 B was sent last"
    );

    // an order that names no model is made with the first, which leaves the sound be
    let unnamed = rig.ordered(words("猫が座る")).await;
    let job = rig.reaches(&unnamed, "done").await;
    assert_eq!(job["model"]["name"], "本体 A");
    let graph = rig.graph();
    assert_eq!(graph["136"]["inputs"]["unet_name"], "model-a.safetensors");
    assert_eq!(rig.node("CreateVideo")["audio"], json!(["125", 0]));
    assert!(
        !rig.classes()
            .iter()
            .any(|class| class == "AudioAdjustVolume")
    );

    // and so once more, after 本体 B, for a desk that starts again
    let again = rig.ordered(with_model("猫が伸びる", "本体 B")).await;
    rig.reaches(&again, "done").await;
    rig.stop_server();
    rig.start_server().await;
    assert_eq!(rig.offered().await, "本体 A");
    let unnamed = rig.ordered(words("猫が眠る")).await;
    let job = rig.reaches(&unnamed, "done").await;
    assert_eq!(job["model"]["name"], "本体 A");
}

#[tokio::test]
async fn comfyui_lets_go_of_a_model_only_before_a_job_with_another_one() {
    let rig = Rig::two().await;
    rig.set("hold", "");
    let mut ids = Vec::new();
    for (words, model) in [
        ("一本目", "本体 A"),
        ("二本目", "本体 A"),
        ("三本目", "本体 B"),
        ("四本目", "本体 B"),
        ("五本目", "本体 A"),
    ] {
        ids.push(rig.ordered(with_model(words, model)).await);
    }
    rig.reaches(&ids[0], "generating").await;
    rig.clear("hold");
    let mut swapped = Vec::new();
    for id in &ids {
        let job = rig.reaches(id, "done").await;
        swapped.push(job["took"]["swapping"].as_f64().is_some_and(|s| s > 0.0));
    }
    assert_eq!(
        rig.swaps(),
        [
            "free",
            "model-a.safetensors",
            "model-a.safetensors",
            "free",
            "model-b.safetensors",
            "model-b.safetensors",
            "free",
            "model-a.safetensors",
        ],
        "the first job makes sure, then nothing is freed between two jobs with one model"
    );
    let asked = rig.posts("comfyui", "/free");
    assert!(
        asked.len() >= 3,
        "at start and once for each swap: {asked:?}"
    );
    assert!(
        asked
            .iter()
            .all(|body| *body == json!({"unload_models": true, "free_memory": true}))
    );
    assert_eq!(
        swapped,
        [false, false, true, false, true],
        "the jobs say so"
    );
    assert_eq!(rig.most_held(), "1", "never two models at once");
}

#[tokio::test]
async fn a_swap_is_waited_for_and_shown_and_can_be_stopped() {
    let rig = Rig::two().await;
    rig.set("hold", "");
    let first = rig.ordered(with_model("一本目", "本体 A")).await;
    let second = rig.ordered(with_model("二本目", "本体 B")).await;
    let third = rig.ordered(with_model("三本目", "本体 B")).await;
    rig.reaches(&first, "generating").await;
    rig.set("comfy_slow", "");
    rig.clear("hold");
    rig.reaches(&first, "done").await;

    // ComfyUI has answered, and the first model is still leaving: the job is not queued beside it
    let deadline = Instant::now() + Duration::from_secs(15);
    while rig.posts("comfyui", "/free").len() < 2 {
        assert!(Instant::now() < deadline, "did not ask ComfyUI to free");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let job = rig.job(&second).await;
    assert_eq!(job["phase"], "waiting");
    assert_eq!(job["took"]["swapping"], 0.0, "it says that it swaps");
    assert_eq!(job["waiting_for"], json!([]), "nobody else is waited for");
    assert_eq!(rig.swaps(), ["free", "model-a.safetensors", "free"]);

    // stopped in the middle: what ComfyUI holds is not known, so the next job makes sure
    let stopped = rig
        .http
        .post(rig.url(&format!("/api/jobs/{second}/cancel")))
        .send()
        .await
        .unwrap();
    assert_eq!(stopped.status(), 200);
    rig.reaches(&second, "cancelled").await;
    let asked = rig.posts("comfyui", "/free").len();
    rig.clear("comfy_slow");
    let job = rig.reaches(&third, "done").await;
    assert!(
        rig.posts("comfyui", "/free").len() > asked,
        "asked again for the next job"
    );
    assert_eq!(
        rig.swaps(),
        ["free", "model-a.safetensors", "free", "model-b.safetensors"]
    );
    assert_eq!(
        job["took"]["swapping"],
        Value::Null,
        "it is not known what was let go of"
    );
    assert_eq!(rig.most_held(), "1");
}

#[tokio::test]
async fn what_comfyui_holds_is_made_sure_of_when_the_desk_cannot_know() {
    let mut rig = Rig::two().await;
    let id = rig.ordered(with_model("一本目", "本体 A")).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(rig.swaps(), ["free", "model-a.safetensors"]);
    assert_eq!(
        job["took"]["swapping"],
        Value::Null,
        "nothing is known of another model"
    );
    let id = rig.ordered(with_model("二本目", "本体 A")).await;
    rig.reaches(&id, "done").await;
    assert_eq!(
        rig.swaps(),
        ["free", "model-a.safetensors", "model-a.safetensors"],
        "the desk sent the first job itself"
    );

    // a desk that starts again knows nothing
    rig.stop_server();
    rig.start_server().await;
    let id = rig.ordered(with_model("三本目", "本体 A")).await;
    rig.reaches(&id, "done").await;
    assert_eq!(rig.swaps().len(), 5, "{:?}", rig.swaps());
    assert_eq!(rig.swaps()[3..], ["free", "model-a.safetensors"]);
}

#[tokio::test]
async fn a_comfyui_that_did_not_hear_is_asked_again() {
    let rig = Rig::two().await;
    let id = rig.ordered(with_model("一本目", "本体 A")).await;
    rig.reaches(&id, "done").await;
    let before = rig.posts("comfyui", "/free").len();
    rig.set("comfy_unheard", "");
    let id = rig.ordered(with_model("二本目", "本体 B")).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(
        rig.posts("comfyui", "/free").len() - before,
        2,
        "the request that was not heard, and one more"
    );
    assert_eq!(
        rig.swaps(),
        ["free", "model-a.safetensors", "free", "model-b.safetensors"]
    );
    assert_eq!(
        rig.most_held(),
        "1",
        "the first model had gone when the second came"
    );
    // it asked again after its looks, which the tempo shortens
    assert!(
        job["took"]["swapping"].as_f64().unwrap() >= 1.0 / f64::from(tempo()),
        "{job}"
    );
}

#[tokio::test]
async fn a_desk_with_one_model_asks_comfyui_to_let_go_of_nothing() {
    let mut rig = Rig::new().await;
    let id = rig.ordered(words("一本目")).await;
    rig.reaches(&id, "done").await;
    rig.stop_server();
    rig.start_server().await;
    let id = rig.ordered(words("二本目")).await;
    rig.reaches(&id, "done").await;
    assert_eq!(
        rig.swaps(),
        ["unet.safetensors", "unet.safetensors"],
        "as before there was a choice"
    );
}

#[tokio::test]
async fn a_failure_to_let_go_of_a_model_fails_the_job() {
    let rig = Rig::two().await;
    rig.set("comfy_down", "");
    let id = rig.ordered(words("猫").text("raw", "true")).await;
    let job = rig.reaches(&id, "failed").await;
    assert_eq!(job["failure"]["at"], "comfyui");
    let message = job["failure"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("ComfyUI did not let go of the model it held"),
        "it failed before anything was sent: {message}"
    );
}

#[tokio::test]
async fn nine_reference_pictures_are_as_many_as_the_model_takes() {
    let rig = Rig::new().await;
    let form = (1..=9).fold(words("彼女が振り向く"), |form, n| {
        form.part("ref", file(png(8 + n, 8), &format!("{n}.png")))
    });
    let id = rig.ordered(form).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job["pictures"]["refs"].as_array().unwrap().len(), 9);
    let prompt = job["prompt"].as_str().unwrap();
    assert!(
        prompt.contains("<Picture 1>") && prompt.contains("<Picture 9>"),
        "{prompt}"
    );
    let take = &rig.graph()["133"]["inputs"];
    assert!(take.get("ref_images.ref_image_0").is_some(), "{take}");
    assert!(take.get("ref_images.ref_image_8").is_some(), "{take}");
}

#[tokio::test]
async fn labels_are_added_renamed_and_removed() {
    let rig = Rig::new().await;
    assert_eq!(
        rig.labels().await,
        [json!({"id": "default", "name": "未分類", "jobs": 0, "videos": 0})]
    );
    let lessons = rig.label(" 解説 ").await;
    let id = rig
        .ordered(words("猫が振り向く").text("label", lessons.clone()))
        .await;
    assert_eq!(rig.reaches(&id, "done").await["label"], lessons.as_str());
    assert_eq!(
        rig.labels().await[1],
        json!({"id": lessons, "name": "解説", "jobs": 1, "videos": 1})
    );

    let patch = reqwest::Method::PATCH;
    let (status, renamed) = rig
        .send(
            patch.clone(),
            &format!("/api/labels/{lessons}"),
            json!({"name": "講座"}),
        )
        .await;
    assert_eq!(
        (status, &renamed["name"], &renamed["jobs"]),
        (200, &json!("講座"), &json!(1))
    );
    let (status, _) = rig
        .send(
            patch.clone(),
            "/api/labels/default",
            json!({"name": "ふだん"}),
        )
        .await;
    assert_eq!(status, 200, "the default label takes another name");

    let (status, moved) = rig.relabel(&id, "default").await;
    assert_eq!((status, &moved["label"]), (200, &json!("default")));
    let (status, _) = rig
        .send(
            reqwest::Method::DELETE,
            &format!("/api/labels/{lessons}"),
            Value::Null,
        )
        .await;
    assert_eq!(status, 204, "an empty label goes");
    assert_eq!(
        rig.labels().await,
        [json!({"id": "default", "name": "ふだん", "jobs": 1, "videos": 1})]
    );
}

#[tokio::test]
async fn changes_to_the_labels_that_cannot_be_made_are_refused_with_the_reason() {
    let rig = Rig::new().await;
    let lessons = rig.label("講座").await;
    let id = rig
        .ordered(words("猫が振り向く").text("label", lessons.clone()))
        .await;
    let patch = reqwest::Method::PATCH;
    for (method, path, body, status, error) in [
        (
            reqwest::Method::POST,
            "/api/labels".to_owned(),
            json!({"name": "講座"}),
            409,
            "name_taken",
        ),
        (
            reqwest::Method::POST,
            "/api/labels".to_owned(),
            json!({"name": "  "}),
            400,
            "name_empty",
        ),
        (
            reqwest::Method::POST,
            "/api/labels".to_owned(),
            json!({"name": "あ".repeat(25)}),
            400,
            "name_too_long",
        ),
        (
            patch.clone(),
            "/api/labels/nowhere".to_owned(),
            json!({"name": "x"}),
            404,
            "no_such_label",
        ),
        (
            patch.clone(),
            format!("/api/jobs/{id}"),
            json!({"label": "nowhere"}),
            400,
            "no_such_label",
        ),
        (
            patch.clone(),
            "/api/jobs/nowhere".to_owned(),
            json!({"label": "default"}),
            404,
            "not_found",
        ),
        (
            reqwest::Method::DELETE,
            format!("/api/labels/{lessons}"),
            Value::Null,
            409,
            "not_empty",
        ),
        (
            reqwest::Method::DELETE,
            "/api/labels/default".to_owned(),
            Value::Null,
            409,
            "default_label",
        ),
        (
            reqwest::Method::DELETE,
            "/api/labels/nowhere".to_owned(),
            Value::Null,
            404,
            "no_such_label",
        ),
    ] {
        let (got, answer) = rig.send(method.clone(), &path, body).await;
        assert_eq!(
            (got, answer["error"].as_str()),
            (status, Some(error)),
            "{method} {path}"
        );
    }
    let (status, refused) = rig.order(words("猫").text("label", "nowhere")).await;
    assert_eq!(
        (status, refused["error"].as_str()),
        (400, Some("no_such_label"))
    );
    assert_eq!(rig.get("/api/jobs?label=nowhere").await.0, 404);
    assert_eq!(rig.labels().await.len(), 2, "nothing was changed");
}

#[tokio::test]
async fn clean_comfyui_clears_history_and_blanks_uploaded_pictures_only_when_enabled() {
    let rig = Rig::clean().await;
    let id = rig
        .ordered(words("犬が走る").part("first", file(png(64, 36), "a.png")))
        .await;
    let job = rig.reaches(&id, "done").await;
    let prompt_id = job["prompt_id"].as_str().unwrap().to_owned();
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let history = rig.history(&prompt_id).await;
        let uploads = rig.uploaded();
        let blanked = !uploads.is_empty() && uploads.iter().all(|(_, len)| *len < 100);
        if history == json!({}) && blanked {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "ComfyUI traces were not cleaned: history={history} uploads={uploads:?}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // stopped takes also remove their ComfyUI history entry when clean_comfyui is enabled
    rig.set("hold", "");
    let stopped = rig.ordered(words("猫が跳ぶ")).await;
    rig.reaches(&stopped, "generating").await;
    rig.posted("comfyui", "/prompt").await;
    let stopped_prompt = rig.job(&stopped).await["prompt_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let cancelled = rig
        .http
        .post(rig.url(&format!("/api/jobs/{stopped}/cancel")))
        .send()
        .await
        .unwrap();
    assert_eq!(cancelled.status(), 200);
    rig.reaches(&stopped, "cancelled").await;
    rig.clear("hold");
    let deadline = Instant::now() + Duration::from_secs(15);
    while rig.history(&stopped_prompt).await != json!({}) {
        assert!(
            Instant::now() < deadline,
            "stopped prompt stayed in history"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // default (clean_comfyui: false) leaves ComfyUI history and uploaded pictures untouched
    let plain = Rig::new().await;
    let id2 = plain
        .ordered(words("猫が歩く").part("first", file(png(64, 36), "b.png")))
        .await;
    let job2 = plain.reaches(&id2, "done").await;
    let prompt2 = job2["prompt_id"].as_str().unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_ne!(plain.history(prompt2).await, json!({}));
    assert!(
        plain.posts("comfyui", "/history").is_empty(),
        "no history deletion when clean_comfyui is false"
    );
}

#[tokio::test]
async fn a_job_file_from_before_the_labels_is_under_the_default_label() {
    let mut rig = Rig::new().await;
    rig.stop_server();
    // job.json as v0.1.1 wrote it, with video kept locally in the job directory
    let id = "20261124-101500-2abc";
    let dir = rig.path(&format!("state/jobs/{id}"));
    std::fs::create_dir_all(&dir).unwrap();
    let old = json!({
        "id": id, "created_unix": 1_795_000_000, "instruction": "猫が振り向く", "raw": false,
        "seconds": 5, "shape": "wide", "seed": 7,
        "pictures": {"first": {"file": "first.png", "width": 8, "height": 8}, "last": null, "refs": []},
        "phase": "done", "phase_since_unix": 1_795_000_100, "waiting_for": [], "failure": null,
        "prompt": "A cat turns around.", "gist": "猫が振り向きます。",
        "video": "video.mp4",
        "took": {"writing": 9.5, "waiting": 1.0, "generating": 180.0}
    });
    let written = serde_json::to_string_pretty(&old).unwrap();
    std::fs::write(dir.join("job.json"), &written).unwrap();
    std::fs::write(dir.join("first.png"), png(8, 8)).unwrap();
    std::fs::copy(format!("{SUPPORT}/sample.mp4"), dir.join("video.mp4")).unwrap();
    rig.start_server().await;

    assert_eq!(rig.listed(None).await, [id]);
    assert_eq!(rig.listed(Some("default")).await, [id]);
    let job = rig.job(id).await;
    assert_eq!(job["label"], "default");
    assert_eq!(job["instruction"], "猫が振り向く");
    assert_eq!(job["model"], Value::Null, "nothing is known of its model");
    assert_eq!(job["wording"], "written", "it brought no prompt");
    assert_eq!(
        rig.offered().await,
        "unet",
        "and nothing of what was sent last"
    );
    assert_eq!(
        rig.labels().await,
        [json!({"id": "default", "name": "未分類", "jobs": 1, "videos": 1})]
    );
    for path in ["video", "pictures/first.png"] {
        let response = rig
            .http
            .get(rig.url(&format!("/api/jobs/{id}/{path}")))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200, "{path}");
    }
    assert_eq!(
        std::fs::read_to_string(dir.join("job.json")).unwrap(),
        written,
        "a start does not rewrite the job"
    );
}

#[tokio::test]
async fn the_finished_videos_of_a_label_are_joined_and_downloaded() {
    let rig = Rig::new().await;
    let study = rig.label("study").await;
    rig.made(&study).await;
    rig.set("comfy_error", "");
    let failed = rig
        .ordered(words("猫が跳ぶ").text("label", study.clone()))
        .await;
    rig.reaches(&failed, "failed").await;
    rig.clear("comfy_error");
    rig.made(&study).await;
    rig.made("default").await;
    rig.set("hold", "");
    let under_way = rig
        .ordered(words("猫が眠る").text("label", study.clone()))
        .await;
    rig.reaches(&under_way, "generating").await;

    let labels = rig.labels().await;
    let shown = labels.iter().find(|label| label["id"] == study.as_str());
    let shown = shown.unwrap();
    assert_eq!(
        (&shown["jobs"], &shown["videos"]),
        (&json!(4), &json!(2)),
        "the videos that would be joined are counted apart from the jobs"
    );
    let (status, none) = rig.get(&format!("/api/labels/{study}/export")).await;
    assert_eq!(
        (status, &none),
        (200, &json!({"export": null})),
        "nothing yet"
    );
    let missing = rig
        .http
        .get(rig.url(&format!("/api/labels/{study}/export/video")))
        .send()
        .await
        .unwrap();
    assert_eq!(missing.status(), 404, "no video before export");

    let (status, started) = rig.export(&study).await;
    assert_eq!(status, 202, "{started}");
    assert_eq!(started["export"]["videos"], 2, "{started}");
    let done = rig.exported(&study, "done").await;
    assert_eq!(done["failure"], Value::Null, "{done}");
    let download = done["download"].as_str().unwrap();
    assert_eq!(download, format!("/api/labels/{study}/export/video"));
    let filename = done["filename"].as_str().unwrap();
    assert!(named_after(filename, "study"), "{filename}");

    let file = rig.download_export(download).await;
    let (seconds, width, height) = probed(&file);
    assert!(
        (seconds - 2.0).abs() < 0.2,
        "two videos of a second each, not the failed and the unfinished: {seconds}"
    );
    assert_eq!((width, height), (160, 96));

    let forget = format!("/api/labels/{study}/export");
    let (status, _) = rig
        .send(reqwest::Method::DELETE, &forget, Value::Null)
        .await;
    assert_eq!(status, 204, "the result is put away");
    let (_, none) = rig.get(&forget).await;
    assert_eq!(none, json!({"export": null}));
    assert!(
        rig.files("state/exports").is_empty(),
        "forgetting removes the joined MP4"
    );
}

#[tokio::test]
async fn videos_of_different_shapes_become_one_video() {
    let rig = Rig::new().await;
    let made = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-f", "lavfi", "-i"])
        .args(["color=c=red:size=96x160:rate=24:duration=1.5", "-pix_fmt"])
        .args(["yuv420p", "-c:v", "libx264"])
        .arg(rig.path("tall.mp4"))
        .status()
        .unwrap();
    assert!(made.success(), "a tall video without sound");
    let mixed = rig.label("mixed").await;
    rig.made(&mixed).await;
    rig.set("sample", "tall.mp4");
    rig.made(&mixed).await;
    rig.clear("sample");
    rig.made(&mixed).await;

    let (status, started) = rig.export(&mixed).await;
    assert_eq!(status, 202, "{started}");
    let done = rig.exported(&mixed, "done").await;
    assert_eq!(done["videos"], 3, "{done}");
    let file = rig
        .download_export(done["download"].as_str().unwrap())
        .await;
    let (seconds, width, height) = probed(&file);
    assert!(
        (seconds - 3.5).abs() < 0.2,
        "1 + 1.5 + 1 seconds: {seconds}"
    );
    assert_eq!((width, height), (160, 96), "the frame of the first video");
}

#[tokio::test]
async fn a_failed_export_says_where_it_stopped() {
    let rig = Rig::new().await;
    let study = rig.label("study").await;
    let id = rig.made(&study).await;

    std::fs::remove_file(rig.path(&format!("state/jobs/{id}/video.mp4"))).unwrap();
    let (status, started) = rig.export(&study).await;
    assert_eq!(status, 202, "{started}");
    let failed = rig.exported(&study, "failed").await;
    assert_eq!(failed["failure"]["at"], "join", "{failed}");
    assert_eq!(failed["download"], Value::Null);
    assert!(rig.files("state/exports").is_empty(), "nothing is left");
}

#[tokio::test]
async fn an_export_that_cannot_begin_is_refused_with_the_reason() {
    let rig = Rig::new().await;
    let empty = rig.label("empty").await;
    rig.set("comfy_error", "");
    let failed = rig
        .ordered(words("猫が跳ぶ").text("label", empty.clone()))
        .await;
    rig.reaches(&failed, "failed").await;
    let (status, refused) = rig.export(&empty).await;
    assert_eq!((status, &refused["error"]), (409, &json!("no_videos")));
    let (status, refused) = rig.export("nobody").await;
    assert_eq!((status, &refused["error"]), (404, &json!("no_such_label")));
    let (status, refused) = rig.get("/api/labels/nobody/export").await;
    assert_eq!((status, &refused["error"]), (404, &json!("no_such_label")));
}

#[tokio::test]
async fn without_ffmpeg_nothing_is_written() {
    let rig = Rig::set_up(Setup {
        ffmpeg: Ffmpeg::Missing,
        ..Setup::default()
    })
    .await;
    let (_, info) = rig.get("/api/info").await;
    assert_eq!(
        info["ffmpeg"],
        json!(false),
        "the page is told, and not as a failure"
    );
    rig.made("default").await;
    let (status, refused) = rig.export("default").await;
    assert_eq!((status, &refused["error"]), (409, &json!("no_ffmpeg")));
    let (status, none) = rig.get("/api/labels/default/export").await;
    assert_eq!((status, &none), (200, &json!({"export": null})));
}

impl Rig {
    /// Begins an export and waits until `ffmpeg` has joined the videos. It is held there:
    /// the desk goes on when the file `ffmpeg_hold` is cleared.
    async fn joined(&self, label: &str) {
        let _ = std::fs::remove_file(self.path("ffmpeg_ran"));
        self.set("ffmpeg_hold", "");
        let (status, started) = self.export(label).await;
        assert_eq!(status, 202, "{started}");
        self.appears("ffmpeg_ran").await;
    }

    /// The export of `label` has stopped because something was changed, though `ffmpeg` is
    /// still held; what it had joined is gone, and the log does not say more than that.
    async fn broke_off(&self, label: &str) {
        for suffix in ["mp4", "mp4.part", "txt"] {
            assert!(
                !self
                    .path(&format!("state/exports/{label}.{suffix}"))
                    .exists(),
                "what was joined ({label}.{suffix}) is removed with the change, not after it"
            );
        }
        let failed = self.exported(label, "failed").await;
        assert_eq!(failed["failure"]["at"], "changed", "{failed}");
        let logged = self.logged(label);
        let failures: Vec<&String> = logged
            .iter()
            .filter(|line| line.contains("export failed"))
            .collect();
        assert_eq!(failures.len(), 1, "{logged:?}");
        assert!(
            !failures[0].contains("export failed:"),
            "the log names the label and the step, and no reason: {}",
            failures[0]
        );
    }
}

#[tokio::test]
async fn an_export_is_broken_off_at_once_when_the_label_or_its_videos_change() {
    let rig = Rig::set_up(Setup {
        ffmpeg: Ffmpeg::Held,
        ..Setup::default()
    })
    .await;
    let other = rig.label("other").await;

    // a video moves to another label while its old label's videos are being joined
    let study = rig.label("study").await;
    rig.made(&study).await;
    let moved = rig.made(&study).await;
    rig.joined(&study).await;
    let (status, _) = rig.relabel(&moved, &other).await;
    assert_eq!(status, 200, "moved");
    rig.broke_off(&study).await;
    rig.clear("ffmpeg_hold");

    // a label gets another name, and a joined video is deleted
    let renamed = rig.label("renamed").await;
    rig.made(&renamed).await;
    rig.joined(&renamed).await;
    let (status, _) = rig
        .send(
            reqwest::Method::PATCH,
            &format!("/api/labels/{renamed}"),
            json!({"name": "notes"}),
        )
        .await;
    assert_eq!(status, 200, "renamed");
    rig.broke_off(&renamed).await;
    rig.clear("ffmpeg_hold");

    let emptied = rig.label("emptied").await;
    let gone = rig.made(&emptied).await;
    rig.joined(&emptied).await;
    let deleted = rig
        .http
        .delete(rig.url(&format!("/api/jobs/{gone}")))
        .send()
        .await
        .unwrap();
    assert_eq!(deleted.status(), 204, "deleted");
    rig.broke_off(&emptied).await;
    rig.clear("ffmpeg_hold");

    // an export that was broken off can be made again under the new name
    let (status, again) = rig.export(&renamed).await;
    assert_eq!(status, 202, "{again}");
    let done = rig.exported(&renamed, "done").await;
    assert!(
        done["filename"].as_str().unwrap().starts_with("notes-"),
        "under the new name: {done}"
    );
}

#[tokio::test]
async fn videos_ordered_in_one_second_keep_their_order_through_a_restart() {
    let mut rig = Rig::new().await;
    let study = rig.label("study").await;
    rig.set("hold", "");
    let mut ordered = Vec::new();
    for n in 0..6 {
        let form = words(&format!("猫 {n}")).text("label", study.clone());
        ordered.push(rig.ordered(form).await);
    }
    assert_eq!(rig.listed(Some(&study)).await, ordered, "oldest first");
    let newest_first: Vec<String> = ordered.iter().rev().cloned().collect();
    assert_eq!(
        rig.listed(None).await,
        newest_first,
        "the list that names no label is newest first, as it was"
    );
    rig.stop_server();
    rig.start_server().await;
    assert_eq!(
        rig.listed(Some(&study)).await,
        ordered,
        "the order they were ordered in, not the order of their ids"
    );
}

#[tokio::test]
async fn what_a_stopped_server_left_of_an_export_is_removed_when_it_starts() {
    let mut rig = Rig::new().await;
    rig.stop_server();
    std::fs::create_dir_all(rig.path("state/exports")).unwrap();
    std::fs::write(rig.path("state/exports/default.mp4"), b"half a video").unwrap();
    rig.start_server().await;
    assert!(
        rig.files("state/exports").is_empty(),
        "half-made files are gone"
    );
}

/// Orders a video under a label and answers with the job's id, without waiting for it.
async fn queued(rig: &Rig, text: &str, label: &str) -> String {
    rig.ordered(words(text).text("label", label.to_owned()))
        .await
}

/// Stops a job and deletes it.
async fn removed(rig: &Rig, id: &str) {
    let cancel = format!("/api/jobs/{id}/cancel");
    let (status, _) = rig.send(reqwest::Method::POST, &cancel, Value::Null).await;
    assert_eq!(status, 200, "stopped");
    rig.reaches(id, "cancelled").await;
    let delete = format!("/api/jobs/{id}");
    let (status, _) = rig
        .send(reqwest::Method::DELETE, &delete, Value::Null)
        .await;
    assert_eq!(status, 204, "deleted");
}

#[tokio::test]
async fn the_jobs_of_a_label_are_put_in_an_order_that_is_kept_through_a_restart() {
    let mut rig = Rig::new().await;
    let study = rig.label("study").await;
    rig.set("hold", "");
    let cat_a = queued(&rig, "猫 a", &study).await;
    let cat_a = cat_a.as_str();
    let cat_b = queued(&rig, "猫 b", &study).await;
    let cat_b = cat_b.as_str();
    let cat_c = queued(&rig, "猫 c", &study).await;
    let cat_c = cat_c.as_str();
    assert_eq!(
        rig.listed(Some(&study)).await,
        [cat_a, cat_b, cat_c],
        "as they were ordered, until they are put in another order"
    );
    let (jobs, videos) = rig.order_of(&study).await;
    assert_eq!(jobs, [cat_a, cat_b, cat_c], "the same order");
    assert!(videos.is_empty(), "no video is made yet: {videos:?}");

    let (status, order) = rig.reorder(&study, &[cat_c, cat_a, cat_b]).await;
    assert_eq!(status, 200, "{order}");
    assert_eq!(order, json!({"jobs": [cat_c, cat_a, cat_b], "videos": []}));
    assert_eq!(rig.listed(Some(&study)).await, [cat_c, cat_a, cat_b]);

    let cat_d = queued(&rig, "猫 d", &study).await;
    let cat_d = cat_d.as_str();
    assert_eq!(
        rig.listed(Some(&study)).await,
        [cat_c, cat_a, cat_b, cat_d],
        "a new job goes last"
    );

    rig.stop_server();
    rig.start_server().await;
    assert_eq!(
        rig.listed(Some(&study)).await,
        [cat_c, cat_a, cat_b, cat_d],
        "kept through a restart"
    );
    assert_eq!(rig.order_of(&study).await.0, [cat_c, cat_a, cat_b, cat_d]);
}

#[tokio::test]
async fn the_order_of_a_label_holds_when_jobs_are_moved_and_deleted() {
    let rig = Rig::new().await;
    let study = rig.label("study").await;
    let other = rig.label("other").await;
    rig.set("hold", "");
    let cat_a = queued(&rig, "猫 a", &study).await;
    let cat_a = cat_a.as_str();
    let cat_b = queued(&rig, "猫 b", &study).await;
    let cat_b = cat_b.as_str();
    let cat_c = queued(&rig, "猫 c", &study).await;
    let cat_c = cat_c.as_str();
    let dog_x = queued(&rig, "犬 x", &other).await;
    let dog_x = dog_x.as_str();
    let dog_y = queued(&rig, "犬 y", &other).await;
    let dog_y = dog_y.as_str();
    let (status, _) = rig.reorder(&study, &[cat_c, cat_a, cat_b]).await;
    assert_eq!(status, 200, "put in order");

    let (status, _) = rig.relabel(dog_x, &study).await;
    assert_eq!(status, 200, "moved in");
    assert_eq!(
        rig.listed(Some(&study)).await,
        [cat_c, cat_a, cat_b, dog_x],
        "a job that is put under the label goes last, like a new one"
    );
    let (status, _) = rig.relabel(cat_a, &other).await;
    assert_eq!(status, 200, "moved out");
    assert_eq!(rig.listed(Some(&study)).await, [cat_c, cat_b, dog_x]);
    assert_eq!(
        rig.listed(Some(&other)).await,
        [dog_y, cat_a],
        "last there too, though it was ordered before y"
    );
    removed(&rig, cat_b).await;
    assert_eq!(rig.listed(Some(&study)).await, [cat_c, dog_x], "without b");

    // a page that read the list before all this asks for an order of what it knows
    let cat_e = queued(&rig, "猫 e", &study).await;
    let cat_e = cat_e.as_str();
    let (status, order) = rig
        .reorder(
            &study,
            &[dog_x, cat_b, "20260101-000000-0000", dog_y, cat_c, dog_x],
        )
        .await;
    assert_eq!(status, 200, "{order}");
    assert_eq!(
        order["jobs"],
        json!([dog_x, cat_c, cat_e]),
        "the deleted job, an unknown one and a job of another label are passed over; the new job stays last"
    );
    assert_eq!(rig.listed(Some(&study)).await, [dog_x, cat_c, cat_e]);
    assert_eq!(
        rig.listed(Some(&other)).await,
        [dog_y, cat_a],
        "the other label is as it was"
    );
    let (status, order) = rig.reorder(&study, &[cat_e]).await;
    assert_eq!(
        (status, &order["jobs"]),
        (200, &json!([cat_e, dog_x, cat_c]))
    );

    for method in [reqwest::Method::GET, reqwest::Method::PUT] {
        let (status, answer) = rig
            .send(
                method.clone(),
                "/api/labels/nowhere/order",
                json!({"jobs": []}),
            )
            .await;
        assert_eq!(
            (status, &answer["error"]),
            (404, &json!("no_such_label")),
            "{method}"
        );
    }
    let (status, _) = rig
        .send(
            reqwest::Method::PUT,
            &format!("/api/labels/{study}/order"),
            json!({"jobs": "all of them"}),
        )
        .await;
    assert!((400..500).contains(&status), "not a list: {status}");
    assert_eq!(
        rig.listed(Some(&study)).await,
        [cat_e, dog_x, cat_c],
        "nothing changed"
    );
}

#[tokio::test]
async fn an_export_joins_the_videos_in_the_order_of_the_label() {
    let rig = Rig::new().await;
    let made = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-f", "lavfi", "-i"])
        .args(["color=c=red:size=96x160:rate=24:duration=1.5", "-pix_fmt"])
        .args(["yuv420p", "-c:v", "libx264"])
        .arg(rig.path("tall.mp4"))
        .status()
        .unwrap();
    assert!(made.success(), "a tall video without sound");
    let mixed = rig.label("mixed").await;
    let wide = rig.made(&mixed).await;
    let wide = wide.as_str();
    rig.set("comfy_error", "");
    let failed = queued(&rig, "猫が跳ぶ", &mixed).await;
    let failed = failed.as_str();
    rig.reaches(failed, "failed").await;
    rig.clear("comfy_error");
    rig.set("sample", "tall.mp4");
    let tall = rig.made(&mixed).await;
    let tall = tall.as_str();
    rig.clear("sample");
    let (jobs, videos) = rig.order_of(&mixed).await;
    assert_eq!(jobs, [wide, failed, tall], "as they were ordered");
    assert_eq!(
        videos,
        [wide, tall],
        "the videos are the finished jobs, in the order of the label"
    );

    let (status, order) = rig.reorder(&mixed, &[tall, failed, wide]).await;
    assert_eq!(status, 200, "{order}");
    assert_eq!(order["videos"], json!([tall, wide]));
    let (_, list) = rig.get(&format!("/api/jobs?label={mixed}")).await;
    assert_eq!(
        list["videos"],
        json!([tall, wide]),
        "the list of the label tells them too"
    );

    let (status, started) = rig.export(&mixed).await;
    assert_eq!(status, 202, "{started}");
    let done = rig.exported(&mixed, "done").await;
    assert_eq!(done["videos"], 2, "{done}");
    let file = rig
        .download_export(done["download"].as_str().unwrap())
        .await;
    let (seconds, width, height) = probed(&file);
    assert!((seconds - 2.5).abs() < 0.2, "1.5 + 1 seconds: {seconds}");
    assert_eq!(
        (width, height),
        (96, 160),
        "the frame is the first video's: the tall one was put first"
    );
}

#[tokio::test]
async fn jobs_from_before_the_order_could_be_changed_are_listed_as_they_were_ordered() {
    let mut rig = Rig::new().await;
    rig.stop_server();
    // job.json as v0.1.4 wrote it, without a place; the ids are not in the order of the times
    let old = [
        ("20261124-101500-9fff", 1_795_000_000_u64, 5_u64),
        ("20261124-101500-1aaa", 1_795_000_000, 9),
        ("20261124-101400-5ccc", 1_795_000_060, 0),
    ];
    let mut written = Vec::new();
    for (id, created_unix, created_micros) in old {
        let dir = rig.path(&format!("state/jobs/{id}"));
        std::fs::create_dir_all(&dir).unwrap();
        let job = json!({
            "id": id, "created_unix": created_unix, "created_micros": created_micros,
            "instruction": "猫が振り向く", "raw": false, "seconds": 5, "shape": "wide", "seed": 7,
            "pictures": {"first": null, "last": null, "refs": []},
            "phase": "cancelled", "phase_since_unix": created_unix, "waiting_for": [],
            "failure": null, "prompt": null, "gist": null, "video": null,
            "took": {"writing": null, "waiting": null, "generating": null},
            "label": "default", "prompt_id": null
        });
        let text = serde_json::to_string_pretty(&job).unwrap();
        std::fs::write(dir.join("job.json"), &text).unwrap();
        written.push((dir.join("job.json"), text));
    }
    rig.start_server().await;
    let ids: Vec<&str> = old.iter().map(|(id, ..)| *id).collect();
    assert_eq!(
        rig.listed(Some("default")).await,
        ids,
        "oldest first, as an export joined them before"
    );
    for (file, text) in &written {
        assert_eq!(
            &std::fs::read_to_string(file).unwrap(),
            text,
            "a start does not rewrite the job"
        );
    }

    // they are put in an order like any others, and a new job still goes last
    let (status, order) = rig.reorder("default", &[ids[2], ids[0]]).await;
    assert_eq!(
        (status, &order["jobs"]),
        (200, &json!([ids[2], ids[0], ids[1]]))
    );
    rig.set("hold", "");
    let new = queued(&rig, "猫", "default").await;
    let new = new.as_str();
    rig.stop_server();
    rig.start_server().await;
    assert_eq!(
        rig.listed(Some("default")).await,
        [ids[2], ids[0], ids[1], new]
    );
}

#[tokio::test]
async fn the_joined_video_goes_straight_on_from_each_video_to_the_next() {
    let rig = Rig::new().await;
    let study = rig.label("study").await;
    let first = rig.made(&study).await;
    let first = first.as_str();
    rig.set("comfy_error", "");
    let failed = queued(&rig, "猫が跳ぶ", &study).await;
    rig.reaches(&failed, "failed").await;
    rig.clear("comfy_error");
    let second = rig.made(&study).await;
    let second = second.as_str();
    let third = rig.made(&study).await;
    let third = third.as_str();

    let (_, info) = rig.get("/api/info").await;
    assert_eq!(info.get("pause_seconds"), None, "{info}");
    let (status, order) = rig.reorder(&study, &[third, first, &failed, second]).await;
    assert_eq!(status, 200, "{order}");
    assert_eq!(
        order,
        json!({"jobs": [third, first, failed, second], "videos": [third, first, second]}),
        "the jobs, and the videos that are joined"
    );
    let (_, list) = rig.get(&format!("/api/jobs?label={study}")).await;
    assert_eq!(list.get("pauses"), None, "{list}");
    let told = list["jobs"].as_array().unwrap();
    assert!(told.iter().all(|job| job.get("pause").is_none()), "{list}");

    // 24 pictures a second: the third video, the first, the second, and nothing between them
    let (seconds, shown) = rig.written(&study).await;
    assert!(
        (seconds - 3.0).abs() < 0.2,
        "three videos of a second each and nothing more: {seconds}"
    );
    assert_eq!(shown.len(), 72, "three seconds of pictures");
    for end in [24, 48, 72] {
        assert!(
            apart(&shown[end - 1 - QUARTER], &shown[end - 1]) > MOVED,
            "the video moves until it ends at {end}"
        );
    }
    for start in [24, 48] {
        assert!(
            apart(&shown[start - 1], &shown[start]) > MOVED,
            "the next video begins at once at {start}"
        );
    }
}

/// Sends a change of a job, and answers with the status and what was said.
async fn patched(rig: &Rig, id: &str, body: &Value) -> (u16, String) {
    let response = rig
        .http
        .patch(rig.url(&format!("/api/jobs/{id}")))
        .json(body)
        .send()
        .await
        .unwrap();
    (response.status().as_u16(), response.text().await.unwrap())
}

#[tokio::test]
async fn a_change_of_a_job_that_names_a_pause_is_refused_like_a_field_it_does_not_know() {
    let rig = Rig::new().await;
    let study = rig.label("study").await;
    let other = rig.label("other").await;
    let cat = rig.made(&study).await;

    let (unknown, said) = patched(&rig, &cat, &json!({"still": true})).await;
    assert_eq!(unknown, 422, "{said}");
    assert!(said.contains("unknown field `still`"), "{said}");
    for body in [
        json!({"pause": false}),
        json!({"pause": true}),
        json!({"label": other, "pause": false}),
    ] {
        let (status, told) = patched(&rig, &cat, &body).await;
        assert_eq!(status, unknown, "{body}: {told}");
        assert!(told.contains("unknown field `pause`"), "{body}: {told}");
    }
    assert_eq!(
        rig.listed(Some(&study)).await,
        [cat.as_str()],
        "nothing was changed, the label neither"
    );
    let (status, moved) = rig.relabel(&cat, &other).await;
    assert_eq!(status, 200, "{moved}");
    assert_eq!(moved.get("pause"), None, "{moved}");
}

#[tokio::test]
async fn videos_whose_records_have_a_pause_are_read_and_joined_without_one() {
    let mut rig = Rig::new().await;
    rig.stop_server();
    // job.json as v0.1.6 to v0.1.18 wrote it, with a pause after the video and without one
    let mut kept = Vec::new();
    for (n, pause) in [true, false].into_iter().enumerate() {
        let id = format!("20261124-10150{n}-9fff");
        let dir = rig.path(&format!("state/jobs/{id}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(format!("{SUPPORT}/sample.mp4"), dir.join("video.mp4")).unwrap();
        let job = json!({
            "id": id, "created_unix": 1_795_000_000_u64 + n as u64, "created_micros": 5,
            "instruction": "猫が振り向く", "raw": false, "seconds": 5, "shape": "wide", "seed": 7,
            "pictures": {"first": null, "last": null, "refs": []},
            "phase": "done", "phase_since_unix": 1_795_000_090_u64, "waiting_for": [],
            "failure": null, "prompt": null, "gist": null, "video": "video.mp4",
            "took": {"writing": null, "waiting": null, "generating": 80.0},
            "label": "default", "prompt_id": null, "place": n + 1, "pause": pause
        });
        let text = serde_json::to_string_pretty(&job).unwrap();
        std::fs::write(dir.join("job.json"), &text).unwrap();
        kept.push((id, dir.join("job.json"), text));
    }
    rig.start_server().await;

    for (id, file, text) in &kept {
        let job = rig.job(id).await;
        assert_eq!(job["phase"], "done", "{job}");
        assert_eq!(job.get("pause"), None, "{job}");
        assert_eq!(
            &std::fs::read_to_string(file).unwrap(),
            text,
            "a start does not rewrite the job"
        );
    }
    let (seconds, shown) = rig.written("default").await;
    assert!(
        (seconds - 2.0).abs() < 0.2,
        "two videos of a second each and nothing more: {seconds}"
    );
    assert_eq!(shown.len(), 48);
    assert!(
        apart(&shown[23], &shown[24]) > MOVED,
        "the second video begins where the first ends"
    );

    // a record written again, once its job is changed, has no pause
    let other = rig.label("other").await;
    let (status, moved) = rig.relabel(&kept[0].0, &other).await;
    assert_eq!(status, 200, "{moved}");
    let record: Value = serde_json::from_slice(&std::fs::read(&kept[0].1).unwrap()).unwrap();
    assert_eq!(record["label"], json!(other), "{record}");
    assert_eq!(record.get("pause"), None, "{record}");
}

/// An order for a still.
fn still(instruction: &str) -> Form {
    words(instruction).text("kind", "still")
}

impl Rig {
    /// What `GET` answers for a path of the desk: the status, the kind of content, the bytes.
    async fn fetched(&self, path: &str) -> (u16, String, Vec<u8>) {
        let response = self.http.get(self.url(path)).send().await.unwrap();
        let status = response.status().as_u16();
        let kind = response.headers().get("content-type");
        let kind = kind.map_or(String::new(), |kind| kind.to_str().unwrap().to_owned());
        (status, kind, response.bytes().await.unwrap().to_vec())
    }

    /// The classes of the nodes of the graph ComfyUI was sent last.
    fn classes(&self) -> Vec<String> {
        let graph = self.graph();
        let nodes = graph.as_object().unwrap().values();
        nodes
            .map(|node| node["class_type"].as_str().unwrap().to_owned())
            .collect()
    }
}

#[tokio::test]
async fn a_picture_is_changed_into_a_still_by_an_image_model() {
    let rig = Rig::stills().await;
    let form = still("猫の毛を白くする")
        .text("seed", "42")
        .part("base", file(png(864, 480), "frame.png"))
        .part("ref", file(png(80, 40), "hat.png"));
    let id = rig.ordered(form).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job["kind"], "still");
    assert_eq!(job["seconds"], 0, "a still has no length");
    assert_eq!(job["shape"], "wide", "the shape of the picture it changes");
    assert_eq!(job["model"], Value::Null, "no video model");
    assert_eq!(job["image_model"]["name"], "画像 A", "the first on offer");
    let hat_asset = video_desk::assets::id_of(&png(80, 40));
    assert_eq!(
        job["pictures"],
        json!({
            "first": null, "last": null,
            "base": {"file": "base.png", "width": 864, "height": 480, "name": "frame.png"},
            "refs": [{"file": "ref1.png", "width": 80, "height": 40, "name": "hat.png", "asset": hat_asset}],
        })
    );

    // the LLM is asked as for a still: the pictures by their tags and the names the user
    // calls them on the page, no length, no frame
    let asked = &rig.posts("llm", "/v1/chat/completions")[0];
    assert_eq!(asked["asked"], "still_prompt");
    assert_eq!(
        asked["texts"],
        json!([
            "The picture to change, <Picture 1> (the user calls it 元画像):",
            "Reference image <Picture 2> (the user calls it 設定画 or 設定画1):",
            "The request:\n猫の毛を白くする"
        ])
    );
    assert_eq!(asked["images"].as_array().unwrap().len(), 2);
    assert_eq!(
        asked["order"],
        json!(["pictures", "parts", "keeps", "words", "says", "looks"]),
        "the order the LLM writes its answer in: the user's words before their translation"
    );
    assert_eq!(
        job["prompt"],
        "<Picture 1> shows the thing 1. <Picture 2> shows the thing 2. \
         Make it: 猫の毛を白くする. It looks new. Keep the light. Everything else stays.",
        "one paragraph, with every picture named; no timeline and no line about music"
    );
    assert!(job.get("gist").is_none());

    // ComfyUI is given the graph of the image model's family
    let graph = rig.graph();
    assert_eq!(graph["133"]["class_type"], "MiniMaxH3ImageConditioning");
    assert_eq!(graph["133"]["inputs"]["prompt"], job["prompt"]);
    assert_eq!(graph["136"]["inputs"]["unet_name"], "image-a.safetensors");
    assert_eq!(graph["129"]["class_type"], "KSampler");
    assert_eq!(graph["129"]["inputs"]["seed"], 42);
    assert_eq!(graph["scale_1"]["inputs"]["resize_type.megapixels"], 2.0);
    assert_eq!(
        graph["9"]["inputs"]["filename_prefix"],
        format!(".video-desk/{id}")
    );
    let classes = rig.classes();
    assert!(
        !classes.iter().any(|class| class.contains("Video")),
        "nothing of a video: {classes:?}"
    );
    let uploaded = rig.uploaded();
    assert_eq!(uploaded.len(), 2, "{uploaded:?}");
    let loaded = |node: &str| graph[node]["inputs"]["image"].as_str().unwrap().to_owned();
    assert_ne!(loaded("load_1"), loaded("load_2"));

    // the still is kept locally in the job directory, and served as a picture
    assert_eq!(job["video"], "still.png");
    let (status, kind, bytes) = rig.fetched(&format!("/api/jobs/{id}/still")).await;
    assert_eq!((status, kind.as_str()), (200, "image/png"));
    assert_eq!(image::load_from_memory(&bytes).unwrap().width(), 64);
    let (status, ..) = rig.fetched(&format!("/api/jobs/{id}/video")).await;
    assert_eq!(status, 404, "a still is no video");
    let saved = rig
        .http
        .get(rig.url(&format!("/api/jobs/{id}/still?download")))
        .send()
        .await
        .unwrap();
    assert_eq!(
        saved.headers()["content-disposition"],
        format!("attachment; filename=\"{id}.png\"")
    );
}

#[tokio::test]
async fn words_alone_make_a_still_in_the_shape_that_is_asked_for() {
    let rig = Rig::stills().await;
    let id = rig
        .ordered(
            still("窓辺で眠る猫")
                .text("shape", "tall")
                .text("model", "画像 B"),
        )
        .await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job["shape"], "tall");
    assert_eq!(job["image_model"]["family"], "p-h3-image");
    let asked = &rig.posts("llm", "/v1/chat/completions")[0];
    assert_eq!(
        asked["texts"],
        json!(["Frame: 9:16, portrait.", "The request:\n窓辺で眠る猫"])
    );
    assert_eq!(
        asked["order"],
        json!(["parts", "style", "words", "says"]),
        "nothing about how a part looks: that is asked only where a picture is changed"
    );
    assert_eq!(
        job["prompt"], "Make it: 窓辺で眠る猫. Keep the light. A plain photograph.",
        "the user's words alone, and a style where they named none"
    );
    let graph = rig.graph();
    assert_eq!(graph["133"]["class_type"], "PH3ImageConditioning");
    assert_eq!(graph["115"]["class_type"], "ResolutionSelector");
    assert_eq!(graph["133"]["inputs"]["width"], json!(["115", 0]));
    assert_eq!(
        graph["115"]["inputs"]["aspect_ratio"],
        "9:16 (Portrait Widescreen)"
    );
    assert_eq!(graph["128"]["inputs"]["sigmas"], "1, 0.9, 0.5, 0");
    assert!(rig.uploaded().is_empty(), "no picture goes to ComfyUI");
}

#[tokio::test]
async fn a_still_that_brings_its_prompt_is_made_with_it_as_it_is() {
    let rig = Rig::stills().await;
    let prompt = "Change the fur of the cat in <Picture 1> to white.\nKeep the room.";
    let form = still("猫の毛を白くする")
        .text("prompt", prompt)
        .part("base", file(png(64, 36), "frame.png"));
    let id = rig.ordered(form).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job["wording"], "given");
    assert_eq!(
        job["instruction"], "猫の毛を白くする",
        "the user's words stay"
    );
    assert_eq!(rig.graph()["133"]["inputs"]["prompt"], prompt);
    assert!(
        rig.posts("llm", "/v1/chat/completions").is_empty(),
        "the LLM is not asked"
    );

    // words used as they are
    let id = rig
        .ordered(still("A grey cat on a windowsill.").text("raw", "true"))
        .await;
    rig.reaches(&id, "done").await;
    assert_eq!(
        rig.graph()["133"]["inputs"]["prompt"],
        "A grey cat on a windowsill."
    );
    assert!(rig.posts("llm", "/v1/chat/completions").is_empty());
}

#[tokio::test]
async fn words_a_still_left_out_are_asked_for_again_and_fail_the_take_when_they_stay_out() {
    let rig = Rig::stills().await;
    rig.set("llm_forgets", "首に赤いリボン");
    let id = rig.ordered(still("猫の首に赤いリボンを結ぶ")).await;
    let job = rig.reaches(&id, "done").await;
    let asked = rig.posts("llm", "/v1/chat/completions");
    assert_eq!(asked.len(), 2, "asked again: {asked:?}");
    let again = asked[1]["texts"].as_array().unwrap();
    assert_eq!(
        again.last().unwrap(),
        "Your last answer left these pieces of the request out of the \"words\" of every part: \
         「首に赤いリボン」. Hand them out too."
    );
    assert!(
        job["prompt"]
            .as_str()
            .unwrap()
            .contains("Make it: 猫の首に赤いリボンを結ぶ")
    );

    // an LLM that does not listen: the still is not made of what it wrote
    rig.set("llm_deaf", "");
    let id = rig.ordered(still("猫の首に赤いリボンを結ぶ")).await;
    let job = rig.reaches(&id, "failed").await;
    assert_eq!(rig.posts("llm", "/v1/chat/completions").len(), 2 + 3);
    assert_eq!(job["failure"]["at"], "llm");
    assert_eq!(
        job["failure"]["message"],
        "prompt に入らなかった部分: 「首に赤いリボン」"
    );
    assert_eq!(
        rig.posts("comfyui", "/prompt").len(),
        1,
        "the first still alone"
    );
}

/// A still that changes a picture after a reference picture, with a fixed seed.
fn still_with_pictures(instruction: &str) -> Form {
    still(instruction)
        .text("seed", "42")
        .part("base", file(png(64, 36), "frame.png"))
        .part("ref", file(png(80, 40), "beach.png"))
}

/// The prompt the stand-in's answer makes for an instruction, without the sentences that name
/// the pictures.
fn made_of(instruction: &str) -> String {
    format!("Make it: {instruction}. It looks new. Keep the light. Everything else stays.")
}

/// A reply of the reader that finds the light kept where the request replaces the background.
const LIGHT_KEPT: &str = r#"{"orders": [{"words": "", "by": [1], "back": "", "same": "yes", "note": ""}, {"words": "", "by": [3], "back": "", "same": "yes", "note": ""}], "stays": [{"thing": "the light", "fate": "gone with the background", "note": "背景を替えるのに、光を残すと書いています。"}]}"#;

#[tokio::test]
async fn the_prompt_of_a_still_with_pictures_is_read_again_against_the_request() {
    let rig = Rig::stills().await;
    let id = rig.ordered(still_with_pictures("背景を浜辺にする")).await;
    let job = rig.reaches(&id, "done").await;
    let asked = rig.posts("llm", "/v1/chat/completions");
    assert_eq!(asked.len(), 2, "written, then read: {asked:?}");
    assert_eq!(asked[0]["asked"], "still_prompt");
    let read = &asked[1];
    assert_eq!(read["asked"], "prompt_check");
    assert_eq!(read["images"], json!([]), "the reader is shown no picture");
    assert_eq!(read["seed"], 42);
    assert_eq!(read["order"], json!(["orders", "stays"]));
    assert_eq!(
        read["system"],
        "You check a prompt that was written for an image model against what the user asked for"
    );
    assert_eq!(
        read["texts"],
        json!([
            "The pictures: 元画像 (the picture to change), 設定画 (reference image)\n\
             \n\
             The request:\n\
             背景を浜辺にする\n\
             \n\
             The prompt:\n\
             1. [order] Make it: 背景を浜辺にする.\n\
             2. [looks] It looks new.\n\
             3. [order] Keep the light.\n\
             4. [stays] Everything else stays."
        ]),
        "the sentences as the code put them together, the pictures by their names"
    );
    assert_eq!(
        job["prompt"],
        format!(
            "<Picture 1> shows the thing 1. <Picture 2> shows the thing 2. {}",
            made_of("背景を浜辺にする")
        ),
        "a prompt the reader finds no fault in is made as it was written"
    );
    let checked = rig.logged("the prompt is checked");
    assert_eq!(checked.len(), 1, "{checked:?}");
    assert!(
        checked[0].contains("found=0") && checked[0].contains("rewrites=0"),
        "{checked:?}"
    );
    assert!(
        !checked[0].contains("浜辺"),
        "the log quotes nothing of the job: {checked:?}"
    );

    // the one picture of the third family is "the image" to the reader too
    let qwen = Rig::qwen().await;
    let form = still("猫の毛を白くする")
        .text("model", "画像 Q")
        .part("base", file(png(64, 36), "frame.png"));
    let id = qwen.ordered(form).await;
    qwen.reaches(&id, "done").await;
    let asked = qwen.posts("llm", "/v1/chat/completions");
    assert_eq!(asked.len(), 2, "{asked:?}");
    let text = asked[1]["texts"][0].as_str().unwrap();
    assert!(
        text.starts_with(
            "The pictures: 元画像 (the picture to change). The prompt calls it \"the image\".\n"
        ),
        "{text}"
    );
}

/// What a reader of the prompt that found the light kept is told when the answer is written
/// again: the `prompt` it found it in.
fn told_light_kept(prompt: &str) -> String {
    format!(
        "A reader checked the prompt that was put together from your last answer against the \
         request. That prompt was:\n\
         {prompt}\n\
         It does not say what the user said in these places:\n\
         - \"keeps\" names \"the light\", which the request does not leave as it is. \
         背景を替えるのに、光を残すと書いています。\n\
         Write your answer again so that these places say what the user said. Change nothing else."
    )
}

/// The still a reader that found the light kept fails with.
const LIGHT_KEPT_STAYS: &str =
    "prompt が指示と食い違う所: 「背景を替えるのに、光を残すと書いています。」";

#[tokio::test]
async fn a_still_whose_prompt_differs_from_the_request_is_written_again_until_it_does_not() {
    let rig = Rig::stills().await;
    // the reader finds the light kept twice; the answer written the third time it finds right
    rig.set("llm_check", &format!("{LIGHT_KEPT}\n{LIGHT_KEPT}\n"));
    let id = rig.ordered(still_with_pictures("背景を浜辺にする")).await;
    let job = rig.reaches(&id, "done").await;
    let asked = rig.posts("llm", "/v1/chat/completions");
    let kinds: Vec<&Value> = asked.iter().map(|asked| &asked["asked"]).collect();
    assert_eq!(
        kinds,
        [
            "still_prompt",
            "prompt_check",
            "still_prompt",
            "prompt_check",
            "still_prompt",
            "prompt_check"
        ],
        "written, read, and again until the reader finds nothing"
    );
    let told = |n: usize| {
        asked[n]["texts"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone()
    };
    assert_eq!(
        told(2),
        told_light_kept(&made_of("背景を浜辺にする")),
        "told last, after the request"
    );
    let second = "Make it: 背景を浜辺にする. It looks new, as written again with seed 45. \
                  Keep the light. Everything else stays.";
    assert_eq!(
        told(4),
        told_light_kept(second),
        "told of the answer written again"
    );
    assert_eq!(
        asked[2]["images"].as_array().unwrap().len(),
        2,
        "with the pictures"
    );
    assert_eq!(
        [&asked[2]["seed"], &asked[4]["seed"]],
        [45, 48],
        "a seed of its own each time"
    );
    let third = "<Picture 1> shows the thing 1. <Picture 2> shows the thing 2. \
                 Make it: 背景を浜辺にする. It looks new, as written again with seed 48. \
                 Keep the light. Everything else stays.";
    assert_eq!(job["prompt"], third, "the third answer is used");
    assert_eq!(rig.graph()["133"]["inputs"]["prompt"], third, "and made");

    // a reader that finds the same fault every time: after the third reading the still is
    // not made, and the user is told where its prompt differs
    rig.set(
        "llm_check",
        &format!("{LIGHT_KEPT}\n{LIGHT_KEPT}\n{LIGHT_KEPT}\n"),
    );
    let id = rig.ordered(still_with_pictures("背景を浜辺にする")).await;
    let job = rig.reaches(&id, "failed").await;
    let asked = rig.posts("llm", "/v1/chat/completions");
    assert_eq!(
        asked.len(),
        12,
        "six more, and no fourth reading: {asked:?}"
    );
    assert_eq!(job["failure"]["at"], "llm");
    assert_eq!(job["failure"]["message"], LIGHT_KEPT_STAYS);
    assert_eq!(job["prompt"], Value::Null);
    assert_eq!(
        rig.posts("comfyui", "/prompt").len(),
        1,
        "the first still alone"
    );

    // an answer written again that leaves words out however often it is told: both are told
    rig.set("llm_check", LIGHT_KEPT);
    rig.set("llm_forgets_read", "背景を浜辺");
    rig.set("llm_deaf", "");
    let id = rig.ordered(still_with_pictures("背景を浜辺にする")).await;
    let job = rig.reaches(&id, "failed").await;
    assert_eq!(
        job["failure"]["message"],
        format!("{LIGHT_KEPT_STAYS}\nprompt に入らなかった部分: 「背景を浜辺」")
    );
    assert_eq!(rig.posts("comfyui", "/prompt").len(), 1);
    for flag in ["llm_check", "llm_forgets_read", "llm_deaf"] {
        rig.clear(flag);
    }
    let checked = rig.logged("the prompt is checked");
    assert!(
        checked
            .iter()
            .all(|line| !line.contains("浜辺") && !line.contains("光")),
        "the log quotes nothing of the job: {checked:?}"
    );
}

#[tokio::test]
async fn a_prompt_the_reader_cannot_read_is_used_as_it_was_written() {
    let rig = Rig::stills().await;
    rig.set("llm_check_down", "");
    let id = rig.ordered(still_with_pictures("背景を浜辺にする")).await;
    let job = rig.reaches(&id, "done").await;
    let asked = rig.posts("llm", "/v1/chat/completions");
    assert_eq!(asked.len(), 2, "not written again: {asked:?}");
    assert_eq!(
        job["prompt"],
        format!(
            "<Picture 1> shows the thing 1. <Picture 2> shows the thing 2. {}",
            made_of("背景を浜辺にする")
        )
    );
    let warned = rig.logged("the prompt could not be checked");
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert!(
        warned[0].contains("WARN") && warned[0].contains(&id),
        "{warned:?}"
    );
    assert!(
        !beyond(&warned[0], "the prompt could not be checked").contains("500"),
        "why is not told: {warned:?}"
    );
    rig.clear("llm_check_down");

    // nor a reply that is no reading
    rig.set("llm_check", "Looks fine to me.");
    let id = rig.ordered(still_with_pictures("背景を浜辺にする")).await;
    let job = rig.reaches(&id, "done").await;
    assert!(
        job["prompt"]
            .as_str()
            .unwrap()
            .contains("Make it: 背景を浜辺にする"),
        "nothing differs"
    );
    assert_eq!(rig.posts("llm", "/v1/chat/completions").len(), 4);

    // an answer written again that cannot be read does not put right what was found before
    rig.set("llm_check", &format!("{LIGHT_KEPT}\nLooks fine to me.\n"));
    let id = rig.ordered(still_with_pictures("背景を浜辺にする")).await;
    let job = rig.reaches(&id, "failed").await;
    assert_eq!(
        rig.posts("llm", "/v1/chat/completions").len(),
        4 + 4,
        "written, read, written again, not read, and no more"
    );
    assert_eq!(job["failure"]["message"], LIGHT_KEPT_STAYS);
    assert_eq!(
        rig.posts("comfyui", "/prompt").len(),
        2,
        "the stills before alone"
    );
    rig.clear("llm_check");
}

#[tokio::test]
async fn only_a_still_with_pictures_has_its_prompt_read_again() {
    let rig = Rig::stills().await;
    let id = rig.ordered(still("窓辺で眠る猫")).await;
    rig.reaches(&id, "done").await;
    let id = rig
        .ordered(words("猫が振り向く").part("first", file(png(64, 36), "a.png")))
        .await;
    rig.reaches(&id, "done").await;
    let asked = rig.posts("llm", "/v1/chat/completions");
    let kinds: Vec<&Value> = asked.iter().map(|asked| &asked["asked"]).collect();
    assert_eq!(
        kinds,
        ["still_prompt", "video_prompt"],
        "words alone and a video are written once"
    );
    assert!(rig.logged("the prompt is checked").is_empty());
}

#[tokio::test]
async fn one_model_makes_way_for_the_next_between_videos_and_stills() {
    let rig = Rig::stills().await;
    // the tenant has the GPU already: what ComfyUI holds is the desk's to know
    rig.set("owner", "video");
    let made = |form: Form| async {
        let id = rig.ordered(form).await;
        rig.reaches(&id, "done").await
    };
    made(words("猫が振り向く")).await;
    let first = made(still("猫を白くする").text("model", "画像 A")).await;
    assert!(
        first["took"]["swapping"].as_f64().is_some(),
        "the video model made way: {}",
        first["took"]
    );
    made(still("猫を黒くする").text("model", "画像 A")).await;
    made(still("猫を青くする").text("model", "画像 B")).await;
    made(words("猫が座る")).await;
    assert_eq!(
        rig.swaps(),
        [
            // what the tenant held before the desk started is not known
            "free",
            "unet.safetensors",
            "free",
            "image-a.safetensors",
            // the same image model again: nothing to let go of
            "image-a.safetensors",
            "free",
            "image-b.safetensors",
            "free",
            "unet.safetensors",
        ]
    );
    assert_eq!(rig.most_held(), "1", "never two models at once");
}

#[tokio::test]
async fn a_video_is_asked_of_comfyui_as_before_on_a_desk_that_offers_stills() {
    let plain = Rig::new().await;
    let offering = Rig::stills().await;
    let mut graphs = Vec::new();
    for rig in [&plain, &offering] {
        let form = words("猫が振り向く")
            .text("seed", "42")
            .part("first", file(png(64, 36), "a.png"))
            .part("ref", file(png(80, 40), "sheet.png"));
        let id = rig.ordered(form).await;
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["kind"], "video");
        assert_eq!(job["image_model"], Value::Null);
        let mut graph = rig.graph();
        assert_eq!(
            graph["92"]["inputs"]["filename_prefix"],
            format!(".video-desk/{id}")
        );
        graph["92"]["inputs"]["filename_prefix"] = Value::Null;
        graphs.push(graph);
    }
    assert_eq!(graphs[0], graphs[1], "the same graph");
    assert_eq!(
        plain.swaps(),
        ["unet.safetensors"],
        "one model on offer: nothing is asked to make way"
    );
}

#[tokio::test]
async fn a_desk_without_image_models_takes_no_order_for_a_still() {
    let rig = Rig::new().await;
    let before = rig.kept();
    let (status, refused) = rig.order(still("猫を白くする")).await;
    assert_eq!(status, 400, "{refused}");
    assert_eq!(refused["error"], "stills_not_offered");
    assert_eq!(rig.kept(), before, "nothing is kept");
    assert!(rig.calls("llm").is_empty() && rig.calls("comfyui").is_empty());
    // a video is ordered as ever
    let id = rig
        .ordered(words("猫が振り向く").text("kind", "video"))
        .await;
    rig.reaches(&id, "done").await;
}

#[tokio::test]
async fn stills_that_cannot_be_made_are_refused_with_the_reason() {
    let rig = Rig::stills().await;
    let picture = || file(png(64, 36), "a.png");
    let refused = |form: Form| async {
        let (status, answer) = rig.order(form).await;
        assert_eq!(status, 400, "{answer}");
        (
            answer["error"].as_str().unwrap().to_owned(),
            answer["slot"].clone(),
        )
    };
    assert_eq!(
        refused(still("猫").part("first", picture())).await,
        ("picture_misplaced".to_owned(), json!("first")),
        "a still has no first picture"
    );
    assert_eq!(
        refused(still("猫").part("last", picture())).await.0,
        "picture_misplaced"
    );
    assert_eq!(
        refused(words("猫").part("base", picture())).await,
        ("picture_misplaced".to_owned(), json!("base")),
        "a video has no picture to change"
    );
    assert_eq!(
        refused(still("猫").text("model", "unet")).await.0,
        "no_such_model",
        "a video model makes no still"
    );
    assert_eq!(
        refused(words("猫").text("model", "画像 A")).await.0,
        "no_such_model",
        "an image model makes no video"
    );
    assert_eq!(refused(still(" ")).await.0, "instruction_empty");
    let mut crowded = still("猫").part("base", picture());
    for _ in 0..8 {
        crowded = crowded.part("ref", picture());
    }
    assert_eq!(
        refused(crowded).await.0,
        "too_many_refs",
        "eight pictures at most, the one to change among them"
    );
    let (status, answer) = rig.order(still("猫").text("kind", "picture")).await;
    assert_eq!((status, answer["error"].as_str()), (400, Some("invalid")));
    assert!(
        rig.listed(Some("default")).await.is_empty(),
        "no job was made"
    );

    // eight pictures are taken
    let mut full = still("猫").part("base", picture());
    for _ in 0..7 {
        full = full.part("ref", picture());
    }
    let id = rig.ordered(full).await;
    rig.reaches(&id, "done").await;
    assert_eq!(
        rig.graph()["133"]["inputs"]["images.image_8"],
        json!(["fit_8", 0])
    );
}

#[tokio::test]
async fn a_still_becomes_a_picture_of_the_next_job() {
    let rig = Rig::stills().await;
    rig.set("sample_still", "made.png");
    std::fs::write(rig.path("made.png"), png(96, 54)).unwrap();
    let made = rig.ordered(still("窓辺で眠る猫")).await;
    rig.reaches(&made, "done").await;

    // the picture the next still changes
    let next = rig
        .ordered(still("猫を白くする").text("base", format!("still:{made}")))
        .await;
    let job = rig.reaches(&next, "done").await;
    assert_eq!(
        job["pictures"]["base"],
        json!({"file": "base.png", "width": 96, "height": 54, "name": format!("{made}.png")}),
        "a copy of its own, named as the still is saved"
    );
    // the first picture of the next video, and one of its reference pictures
    let video = rig
        .ordered(
            words("猫が起きる")
                .text("first", format!("still:{made}"))
                .text("ref", format!("still:{made}")),
        )
        .await;
    let job = rig.reaches(&video, "done").await;
    assert_eq!(job["pictures"]["first"]["width"], 96);
    assert_eq!(job["pictures"]["refs"][0]["width"], 96);
    assert_eq!(
        rig.graph()["133"]["class_type"],
        "MiniMaxH3ReferenceToVideo"
    );

    // a video has no still to give
    let (status, refused) = rig
        .order(words("猫").text("first", format!("still:{video}")))
        .await;
    assert_eq!(status, 400, "{refused}");
    assert_eq!(refused["error"], "picture_gone");
    assert_eq!(refused["slot"], "first");
}

#[tokio::test]
async fn the_first_image_model_on_offer_is_offered_first_for_a_still_whatever_was_sent_last() {
    let mut rig = Rig::stills().await;
    let (_, info) = rig.get("/api/info").await;
    assert_eq!(info["default_image_model"], "画像 A", "the first on offer");
    assert_eq!(info["default_model"], "unet");
    let names: Vec<&str> = info["image_models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|model| model["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["画像 A", "画像 B"]);
    assert_eq!(info["image_models"][1]["family"], "p-h3-image");

    let id = rig.ordered(still("猫").text("model", "画像 B")).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job["image_model"]["name"], "画像 B");
    let (_, info) = rig.get("/api/info").await;
    assert_eq!(
        info["default_image_model"], "画像 A",
        "though 画像 B was sent last"
    );
    // a still that names no model is made with the first
    let id = rig.ordered(still("犬")).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job["image_model"]["name"], "画像 A");

    let id = rig.ordered(still("鳥").text("model", "画像 B")).await;
    rig.reaches(&id, "done").await;
    rig.stop_server();
    rig.start_server().await;
    let (_, info) = rig.get("/api/info").await;
    assert_eq!(
        info["default_image_model"], "画像 A",
        "after a start as well"
    );
}

#[tokio::test]
async fn a_still_is_listed_with_the_videos_and_is_no_part_of_the_joined_video() {
    let rig = Rig::stills().await;
    let first = rig.made("default").await;
    let picture = rig.ordered(still("窓辺で眠る猫")).await;
    rig.reaches(&picture, "done").await;
    let second = rig.made("default").await;
    let (jobs, videos) = rig.order_of("default").await;
    assert_eq!(jobs, [first.clone(), picture.clone(), second.clone()]);
    assert_eq!(videos, [first.clone(), second.clone()], "the videos alone");
    let labels = rig.labels().await;
    assert_eq!(
        (labels[0]["jobs"].clone(), labels[0]["videos"].clone()),
        (json!(3), json!(2))
    );
    // it takes a place in the order like any job
    let (status, order) = rig.reorder("default", &[&picture, &second, &first]).await;
    assert_eq!(status, 200, "{order}");
    assert_eq!(order["jobs"], json!([picture, second, first]));
    assert_eq!(order["videos"], json!([second, first]));
}

#[tokio::test]
async fn a_failed_still_says_where_it_happened() {
    let rig = Rig::stills().await;
    rig.set("comfy_error", "");
    let id = rig.ordered(still("猫を白くする")).await;
    let job = rig.reaches(&id, "failed").await;
    assert_eq!(job["failure"]["at"], "comfyui");
    assert_eq!(job["video"], Value::Null);
    let (status, ..) = rig.fetched(&format!("/api/jobs/{id}/still")).await;
    assert_eq!(status, 404, "nothing was made");
    rig.clear("comfy_error");
    rig.set("llm_down", "");
    let id = rig.ordered(still("猫を黒くする")).await;
    let job = rig.reaches(&id, "failed").await;
    assert_eq!(job["failure"]["at"], "llm");
    assert_eq!(
        rig.posts("comfyui", "/prompt").len(),
        1,
        "it never got to ComfyUI"
    );
}

impl Rig {
    /// The inputs of the one node of a class in the graph ComfyUI was sent last.
    fn node(&self, class: &str) -> Value {
        let graph = self.graph();
        let mut found = graph
            .as_object()
            .unwrap()
            .values()
            .filter(|node| node["class_type"] == class);
        let node = found
            .next()
            .unwrap_or_else(|| panic!("no {class}: {:?}", self.classes()));
        assert!(found.next().is_none(), "more than one {class}");
        node["inputs"].clone()
    }
}

#[tokio::test]
async fn a_still_of_the_third_family_names_its_pictures_by_the_tags_its_model_reads() {
    let rig = Rig::qwen().await;
    let form = still("猫の毛を白くする")
        .text("seed", "42")
        .text("model", "画像 Q")
        .part("base", file(png(864, 480), "frame.png"))
        .part("ref", file(png(80, 40), "hat.png"));
    let id = rig.ordered(form).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job["image_model"]["family"], "qwen-image-2.1");
    assert_eq!(job["image_model"]["pixel_head"], "head.safetensors");
    assert_eq!(job["shape"], "wide", "the shape of the picture it changes");

    // the LLM is told the pictures by the tags of the model and by the names the user calls
    // them on the page, and answers under the tags; what it is told about its job is the
    // family's own
    let asked = &rig.posts("llm", "/v1/chat/completions")[0];
    assert_eq!(
        asked["texts"],
        json!([
            "The picture to change, <image1> (the user calls it 元画像):",
            "Reference image <image2> (the user calls it 設定画 or 設定画1):",
            "The request:\n猫の毛を白くする"
        ])
    );
    assert_eq!(
        asked["system"],
        "You prepare the prompt for an image-editing model that makes one still picture from \
         a text prompt and the images given with it"
    );
    assert_eq!(
        job["prompt"],
        "<image1> shows the thing 1. <image2> shows the thing 2. \
         Make it: 猫の毛を白くする. It looks new. Keep the light. Everything else stays.",
        "every picture is named, in the form the model reads"
    );

    // ComfyUI is given the graph of the family
    let graph = rig.graph();
    assert_eq!(graph["136"]["inputs"]["unet_name"], "image-q.safetensors");
    assert_eq!(graph["137"]["inputs"]["type"], "qwen_image");
    assert_eq!(graph["133"]["class_type"], "TextEncodeQwenImage21");
    let take = &graph["133"]["inputs"];
    assert_eq!(take["prompt"], job["prompt"]);
    assert_eq!(take["negative_prompt"], "");
    assert_eq!(take["resolution"], 1408, "2 megapixels");
    assert_eq!(take["images.image_1"], json!(["load_1", 0]));
    assert_eq!(take["images.image_2"], json!(["load_2", 0]));
    assert_eq!(rig.uploaded().len(), 2);
    assert_eq!(rig.node("CFGGuider")["cfg"], 1.0);
    assert_eq!(rig.node("ManualSigmas")["sigmas"], "1, 0.9, 0.5, 0");
    assert_eq!(rig.node("RandomNoise")["noise_seed"], 42);
    assert_eq!(
        rig.node("QwenImage21PixelHeadLoader")["head_name"],
        "head.safetensors"
    );
    assert_eq!(
        rig.node("QwenImage21PixelDecode")["samples"],
        json!(["129", 0])
    );
    assert_eq!(graph["129"]["inputs"]["latent_image"], json!(["133", 2]));
    let classes = rig.classes();
    assert!(
        !classes.iter().any(|class| class == "VAEDecode"),
        "{classes:?}"
    );

    // the still is kept and served like any other
    assert_eq!(job["video"], "still.png");
    let (status, kind, _) = rig.fetched(&format!("/api/jobs/{id}/still")).await;
    assert_eq!((status, kind.as_str()), (200, "image/png"));
}

#[tokio::test]
async fn a_still_of_the_third_family_from_one_picture_names_it_by_no_tag() {
    let rig = Rig::qwen().await;
    let form = |model: &str| {
        still("猫の毛を白くする")
            .text("seed", "42")
            .text("model", model.to_owned())
            .part("base", file(png(64, 36), "frame.png"))
    };
    let id = rig.ordered(form("画像 Q")).await;
    let job = rig.reaches(&id, "done").await;
    let asked = rig.posts("llm", "/v1/chat/completions");
    assert_eq!(
        asked[0]["texts"],
        json!([
            "The picture to change, <image1> (the user calls it 元画像):",
            "The request:\n猫の毛を白くする"
        ])
    );
    // the model's makers write an edit of one picture with no tag: the picture is
    // "the image", and no sentence is put before the prompt to name it
    let plain = "Make it: 猫の毛を白くする. It looks new. Keep the light. Everything else stays.";
    assert_eq!(job["prompt"], plain);
    assert_eq!(rig.graph()["133"]["inputs"]["prompt"], plain);
    assert_eq!(
        rig.graph()["133"]["inputs"]["images.image_1"],
        json!(["load_1", 0]),
        "the picture goes with it all the same"
    );

    // the first families name their one picture by its tag
    let id = rig.ordered(form("画像 B")).await;
    let job = rig.reaches(&id, "done").await;
    let asked = rig.posts("llm", "/v1/chat/completions");
    let written = asked
        .iter()
        .rev()
        .find(|asked| asked["asked"] == "still_prompt");
    assert_eq!(
        written.unwrap()["texts"][0],
        "The picture to change, <Picture 1> (the user calls it 元画像):"
    );
    assert_eq!(
        job["prompt"],
        "<Picture 1> shows the thing 1. Make it: 猫の毛を白くする. It looks new. \
         Keep the light. Everything else stays."
    );
}

#[tokio::test]
async fn what_a_still_of_the_third_family_takes_from_a_reference_picture_is_not_told_in_words() {
    let rig = Rig::qwen().await;
    // an LLM that tells how the hat of the reference picture looks, though asked not to
    let reply = json!({
        "pictures": {"<image1>": "the cat on the sofa", "<image2>": "the red hat"},
        "parts": [
            {"words": "設定画の帽子をかぶせて、",
             "says": "Put the hat from <image2> on the head of the cat in <image1>.",
             "looks": "A red felt hat with a wide brim sits on its head."},
            {"words": "毛を白くする",
             "says": "Change the fur of the cat in <image1> to white.",
             "looks": "Its whole coat is clean white."},
        ],
        "keeps": "Keep the cat's face, its pose and the sofa in <image1> unchanged.",
    });
    rig.set("llm_reply", &reply.to_string());
    let form = still("設定画の帽子をかぶせて、毛を白くする")
        .text("model", "画像 Q")
        .part("base", file(png(64, 36), "frame.png"))
        .part("ref", file(png(80, 40), "hat.png"));
    let id = rig.ordered(form).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(
        job["prompt"],
        "Put the hat from <image2> on the head of the cat in <image1>. \
         Change the fur of the cat in <image1> to white. Its whole coat is clean white. \
         Keep the cat's face, its pose and the sofa in <image1> unchanged.",
        "the model looks at the hat in its picture; how the fur of the cat is changed is told"
    );
    rig.clear("llm_reply");
}

#[tokio::test]
async fn a_model_in_steps_is_asked_of_comfyui_with_its_guidance_and_its_loras() {
    let rig = Rig::qwen().await;
    let id = rig
        .ordered(
            still("窓辺で眠る猫")
                .text("shape", "tall")
                .text("model", "画像 Q 35"),
        )
        .await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job["image_model"]["cfg"], 5.0);
    let graph = rig.graph();
    assert_eq!(
        graph["136"]["inputs"]["unet_name"],
        "image-q-full.safetensors"
    );
    assert_eq!(
        rig.node("QwenImage21Cache")["model"],
        json!(["136", 0]),
        "no LoRA"
    );
    assert_eq!(rig.node("CFGGuider")["cfg"], 5.0);
    assert_eq!(rig.node("KSamplerSelect")["sampler_name"], "er_sde");
    assert_eq!(graph["133"]["inputs"]["negative_prompt"], " ");
    assert_eq!(graph["133"]["inputs"]["resolution"], 1024, "1 megapixel");
    let scheduler = rig.node("BasicScheduler");
    assert_eq!(
        (&scheduler["steps"], &scheduler["scheduler"]),
        (&json!(35), &json!("simple"))
    );
    // from words alone: in the shape that was asked for, and no picture goes to ComfyUI
    assert_eq!(
        rig.node("EmptyLatentImage"),
        json!({"width": 768, "height": 1376, "batch_size": 1})
    );
    assert!(rig.uploaded().is_empty());
    assert!(graph["133"]["inputs"].get("images.image_1").is_none());
    // the VAE makes the picture, saved without its alpha
    assert_eq!(rig.node("VAEDecode")["samples"], json!(["129", 0]));
    assert_eq!(rig.node("SaveImage")["images"], json!(["opaque", 0]));
    assert_eq!(graph["opaque"]["class_type"], "SplitImageWithAlpha");

    // the same file in a few steps: its LoRA lies between the model and its cache
    let id = rig
        .ordered(still("窓辺で眠る猫").text("model", "画像 Q 8"))
        .await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(
        job["image_model"]["loras"],
        json!([{"file": "fast.safetensors", "strength": 1.0}])
    );
    let lora = rig.node("LoraLoaderModelOnly");
    assert_eq!(
        lora,
        json!({"model": ["136", 0], "lora_name": "fast.safetensors", "strength_model": 1.0})
    );
    assert_eq!(rig.node("QwenImage21Cache")["model"], json!(["lora_1", 0]));
    assert_eq!(rig.node("CFGGuider")["cfg"], 1.0);
    assert_eq!(rig.graph()["133"]["inputs"]["negative_prompt"], "");
    assert_eq!(rig.node("BasicScheduler")["steps"], 8);
    assert_eq!(
        rig.node("QwenImage21PixelDecode")["samples"],
        json!(["129", 0])
    );
}

#[tokio::test]
async fn a_prompt_that_names_its_pictures_in_the_other_form_is_rewritten_for_the_model() {
    let rig = Rig::qwen().await;
    let sent = || rig.graph()["133"]["inputs"]["prompt"].clone();
    // written for a model of the one form, made with a model of the other
    let prompt = "Give the cat in <Picture 1> the hat of <Picture 2>.\nKeep the room.";
    let form = |model: &str, prompt: &str| {
        still("猫に帽子をかぶせる")
            .text("model", model.to_owned())
            .text("prompt", prompt.to_owned())
            .part("base", file(png(64, 36), "frame.png"))
            .part("ref", file(png(80, 40), "hat.png"))
    };
    let id = rig.ordered(form("画像 Q", prompt)).await;
    let job = rig.reaches(&id, "done").await;
    let rewritten = "Give the cat in <image1> the hat of <image2>.\nKeep the room.";
    assert_eq!(
        sent(),
        rewritten,
        "the model reads its pictures under these"
    );
    assert_eq!(job["prompt"], rewritten, "and the job shows what was sent");
    assert_eq!(job["wording"], "given");

    // and the other way round
    let id = rig.ordered(form("画像 B", rewritten)).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(sent(), prompt);
    assert_eq!(job["prompt"], prompt);

    // a prompt in the form of its model goes as it is
    let id = rig.ordered(form("画像 Q", rewritten)).await;
    rig.reaches(&id, "done").await;
    assert_eq!(sent(), rewritten);

    // words used as they are
    let raw = still("The cat of <Picture 1> sleeps.")
        .text("raw", "true")
        .text("model", "画像 Q")
        .part("base", file(png(64, 36), "frame.png"));
    let id = rig.ordered(raw).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(sent(), "The cat of <image1> sleeps.");
    assert_eq!(
        job["instruction"], "The cat of <Picture 1> sleeps.",
        "what the user wrote stays"
    );
    assert!(
        rig.posts("llm", "/v1/chat/completions").is_empty(),
        "the LLM is not asked"
    );

    // a video counts its pictures in another way: its prompt is not touched
    let video = words("猫が振り向く").text("prompt", "The cat of <image1> turns around.");
    let id = rig.ordered(video).await;
    rig.reaches(&id, "done").await;
    let graph = rig.graph();
    let prompts: Vec<&str> = graph
        .as_object()
        .unwrap()
        .values()
        .filter_map(|node| node["inputs"]["prompt"].as_str())
        .collect();
    assert_eq!(prompts, ["The cat of <image1> turns around."]);
}

#[tokio::test]
async fn models_of_the_third_family_make_way_like_the_others() {
    let rig = Rig::qwen().await;
    // the tenant has the GPU already: what ComfyUI holds is the desk's to know
    rig.set("owner", "video");
    let made = |form: Form| async {
        let id = rig.ordered(form).await;
        rig.reaches(&id, "done").await
    };
    made(words("猫が振り向く")).await;
    let first = made(still("猫を白くする").text("model", "画像 Q")).await;
    assert!(
        first["took"]["swapping"].as_f64().is_some(),
        "the video model made way: {}",
        first["took"]
    );
    made(still("猫を黒くする").text("model", "画像 Q")).await;
    made(still("猫を青くする").text("model", "画像 B")).await;
    made(still("猫を赤くする").text("model", "画像 Q 35")).await;
    // the same file with a LoRA, and without it again: the file stays loaded, and each
    // graph names the LoRAs of its own model only
    let with_lora = made(still("猫を黄色くする").text("model", "画像 Q 8")).await;
    assert_eq!(
        with_lora["took"]["swapping"],
        Value::Null,
        "{}",
        with_lora["took"]
    );
    assert_eq!(
        rig.classes()
            .iter()
            .filter(|class| *class == "LoraLoaderModelOnly")
            .count(),
        1
    );
    made(still("猫を紫にする").text("model", "画像 Q 35")).await;
    assert!(
        !rig.classes()
            .iter()
            .any(|class| class == "LoraLoaderModelOnly")
    );
    made(still("猫を緑にする").text("model", "画像 Q")).await;
    made(words("猫が座る")).await;
    assert_eq!(
        rig.swaps(),
        [
            // what the tenant held before the desk started is not known
            "free",
            "unet.safetensors",
            "free",
            "image-q.safetensors",
            // the same model again: nothing to let go of
            "image-q.safetensors",
            "free",
            "image-b.safetensors",
            "free",
            "image-q-full.safetensors",
            // the same file, loaded with a LoRA and without: nothing to let go of
            "image-q-full.safetensors",
            "image-q-full.safetensors",
            "free",
            "image-q.safetensors",
            "free",
            "unet.safetensors",
        ]
    );
    assert_eq!(rig.most_held(), "1", "never two models at once");
}

#[tokio::test]
async fn videos_and_stills_of_the_first_families_are_asked_for_as_before_beside_the_third() {
    let before = Rig::stills().await;
    let beside = Rig::qwen().await;
    let orders = || {
        let picture = |name: &str| file(png(64, 36), name);
        vec![
            words("猫が振り向く")
                .text("seed", "42")
                .part("first", picture("a.png"))
                .part("ref", file(png(80, 40), "sheet.png")),
            still("猫を白くする")
                .text("seed", "42")
                .text("model", "画像 A")
                .part("base", picture("frame.png"))
                .part("ref", file(png(80, 40), "hat.png")),
            still("猫を黒くする")
                .text("seed", "42")
                .text("model", "画像 B")
                .part("base", picture("frame.png"))
                .part("ref", file(png(80, 40), "hat.png")),
            still("窓辺で眠る猫")
                .text("seed", "42")
                .text("model", "画像 B"),
        ]
    };
    let mut graphs = Vec::new();
    for rig in [&before, &beside] {
        let mut made = Vec::new();
        for form in orders() {
            let id = rig.ordered(form).await;
            let job = rig.reaches(&id, "done").await;
            let graph = rig.graph().to_string().replace(&id, "ID");
            made.push((job["prompt"].clone(), graph));
        }
        graphs.push(made);
    }
    assert_eq!(graphs[0], graphs[1], "the same prompts and the same graphs");
    assert!(graphs[0][1].1.contains("<Picture 1>"), "{}", graphs[0][1].1);
}

#[tokio::test]
async fn a_comfyui_without_the_pixel_head_says_what_it_lacks() {
    let rig = Rig::qwen().await;
    // the node is not installed
    rig.set("comfy_lacks", "QwenImage21Pixel");
    let id = rig
        .ordered(still("猫を白くする").text("model", "画像 Q"))
        .await;
    let job = rig.reaches(&id, "failed").await;
    assert_eq!(job["failure"]["at"], "comfyui");
    assert_eq!(
        job["failure"]["message"],
        "Node 'QwenImage21PixelDecode' not found. The custom node may not be installed.",
        "the first of its nodes that ComfyUI comes upon"
    );
    // a model that is decoded by the VAE is made all the same
    let id = rig
        .ordered(still("猫を黒くする").text("model", "画像 Q 35"))
        .await;
    rig.reaches(&id, "done").await;
    rig.clear("comfy_lacks");
    // the weights of the pixel head are not there
    rig.set("comfy_unlisted", "head.safetensors");
    let id = rig
        .ordered(still("猫を青くする").text("model", "画像 Q"))
        .await;
    let job = rig.reaches(&id, "failed").await;
    assert_eq!(job["failure"]["at"], "comfyui");
    assert_eq!(
        job["failure"]["message"],
        "Prompt outputs failed validation; QwenImage21PixelHeadLoader: Value not in list \
         (head_name: 'head.safetensors' not in [])"
    );
}

#[tokio::test]
async fn a_still_too_small_for_the_pixel_head_is_decoded_by_the_vae() {
    let rig = Rig::qwen().await;
    let id = rig
        .ordered(still("窓辺で眠る猫").text("model", "画像 Q 小"))
        .await;
    let job = rig.reaches(&id, "done").await;
    // under one megapixel a pixel head leaves a mesh over the picture: the VAE decodes,
    // and the job says so
    assert_eq!(
        job["image_model"].get("pixel_head"),
        None,
        "{}",
        job["image_model"]
    );
    assert_eq!(rig.graph()["133"]["inputs"]["resolution"], 704);
    assert_eq!(rig.node("VAEDecode")["samples"], json!(["129", 0]));
    let classes = rig.classes();
    assert!(
        !classes
            .iter()
            .any(|class| class.starts_with("QwenImage21Pixel")),
        "{classes:?}"
    );
    let (_, info) = rig.get("/api/info").await;
    let small = &info["image_models"][5];
    assert_eq!(small["name"], "画像 Q 小");
    assert_eq!(small.get("pixel_head"), None, "{small}");
}

#[tokio::test]
async fn the_page_is_told_the_family_of_each_image_model() {
    let rig = Rig::qwen().await;
    let (_, info) = rig.get("/api/info").await;
    let models = info["image_models"].as_array().unwrap();
    let families: Vec<&str> = models
        .iter()
        .map(|model| model["family"].as_str().unwrap())
        .collect();
    assert_eq!(families[..2], ["minimax-h3-image", "p-h3-image"]);
    assert!(
        families[2..]
            .iter()
            .all(|family| *family == "qwen-image-2.1")
    );
    assert_eq!(families.len(), 6);
    assert_eq!(
        models[3],
        json!({
            "name": "画像 Q 8", "family": "qwen-image-2.1", "unet": "image-q-full.safetensors",
            "text_encoder": "image-q-te.safetensors", "vae": "image-q-vae.safetensors",
            "sampler": "euler", "steps": 8, "scheduler": "simple", "sigmas": null,
            "megapixels": 2.0, "pixel_head": "head.safetensors",
            "loras": [{"file": "fast.safetensors", "strength": 1.0}],
        })
    );
    assert_eq!(models[4]["cfg"], 5.0);
    assert!(models[4].get("loras").is_none(), "{}", models[4]);
    assert!(models[1].get("cfg").is_none(), "as before: {}", models[1]);
    assert_eq!(info["max_still_pictures"], 8);
}

/// The desk is ended in the middle of its work, by `kill -9` or as systemd stops it, and
/// started again on the same state: its work goes on from where it was. Slower than the
/// rest: `cargo test --test desk restart::` runs these alone, and `-- --skip restart::` the
/// rest.
/// A job made several times over, with a seed for each take: the takes and what they share.
mod takes {
    use super::*;

    /// What the files of take `n` of job `id` are named after.
    pub(super) fn stem(id: &str, n: u64) -> String {
        if n == 1 {
            id.to_owned()
        } else {
            format!("{id}-t{n}")
        }
    }

    /// A video of one colour, a second long, as the stand-in for ComfyUI saves it in its
    /// place, under the rig's directory: all of them alike but for their colour.
    pub(super) fn coloured(rig: &Rig, name: &str, colour: &str) {
        let made = Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg(format!("color=c={colour}:size=64x48:rate=24:duration=1"))
            .args(["-pix_fmt", "yuv420p", "-c:v", "libx264"])
            .arg(rig.path(name))
            .status()
            .unwrap();
        assert!(made.success(), "a {colour} video");
    }

    /// The mean of each colour of a picture.
    fn colour(picture: &[u8]) -> [u8; 3] {
        let mut sum = [0_u64; 3];
        for pixel in picture.chunks(3) {
            for (total, value) in sum.iter_mut().zip(pixel) {
                *total += u64::from(*value);
            }
        }
        let pixels = (picture.len() / 3) as u64;
        sum.map(|total| u8::try_from(total / pixels).unwrap())
    }

    /// A graph without what differs from one take of a job to the next: the seed, and where
    /// what it makes is saved.
    fn but_seed(graph: &Value) -> Value {
        let mut graph = graph.clone();
        for node in graph.as_object_mut().unwrap().values_mut() {
            let inputs = node["inputs"].as_object_mut().unwrap();
            for key in ["noise_seed", "seed", "filename_prefix"] {
                inputs.remove(key);
            }
        }
        graph
    }

    impl Rig {
        /// Adds a take to a job, with `seed` or a fresh one.
        pub(super) async fn add_take(&self, id: &str, seed: Option<u64>) -> (u16, Value) {
            let request = self.http.post(self.url(&format!("/api/jobs/{id}/takes")));
            let request = match seed {
                Some(seed) => request.json(&json!({"seed": seed})),
                None => request,
            };
            let response = request.send().await.unwrap();
            let status = response.status().as_u16();
            (status, response.json().await.unwrap_or(Value::Null))
        }

        /// Adds a take to a job and answers with its number.
        pub(super) async fn added(&self, id: &str) -> u64 {
            let (status, job) = self.add_take(id, None).await;
            assert_eq!(status, 201, "{job}");
            job["last_take"].as_u64().unwrap()
        }

        /// Take `n` of a job, as the list shows it.
        pub(super) async fn take(&self, id: &str, n: u64) -> Value {
            let job = self.job(id).await;
            let takes = job["takes"].as_array().cloned().unwrap_or_default();
            takes
                .into_iter()
                .find(|take| take["n"] == n)
                .unwrap_or(Value::Null)
        }

        /// Waits until take `n` of a job is in `phase`.
        pub(super) async fn take_reaches(&self, id: &str, n: u64, phase: &str) -> Value {
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                let take = self.take(id, n).await;
                if take["phase"] == phase {
                    return take;
                }
                assert!(
                    Instant::now() < deadline,
                    "take {n} did not reach {phase}: {take}"
                );
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }

        /// Chooses the take a job uses: a number, or `null`.
        pub(super) async fn choose(&self, id: &str, chosen: Value) -> (u16, Value) {
            let path = format!("/api/jobs/{id}");
            self.send(reqwest::Method::PATCH, &path, json!({"chosen": chosen}))
                .await
        }

        pub(super) async fn cancel_take(&self, id: &str, n: &str) -> (u16, Value) {
            let path = format!("/api/jobs/{id}/takes/{n}/cancel");
            self.send(reqwest::Method::POST, &path, Value::Null).await
        }

        pub(super) async fn delete_take(&self, id: &str, n: &str) -> (u16, Value) {
            let path = format!("/api/jobs/{id}/takes/{n}");
            self.send(reqwest::Method::DELETE, &path, Value::Null).await
        }

        pub(super) async fn delete_job(&self, id: &str) -> (u16, Value) {
            let path = format!("/api/jobs/{id}");
            self.send(reqwest::Method::DELETE, &path, Value::Null).await
        }

        /// Makes take `n` a job's video for good, deleting its other takes.
        pub(super) async fn settle(&self, id: &str, n: &str) -> (u16, Value) {
            let path = format!("/api/jobs/{id}/takes/{n}/settle");
            self.send(reqwest::Method::POST, &path, Value::Null).await
        }

        /// Waits until ComfyUI was asked to queue take `n` of a job, and answers with the id
        /// it was queued under.
        pub(super) async fn queued_for(&self, id: &str, n: u64) -> String {
            let deadline = Instant::now() + Duration::from_secs(30);
            while self.graphs(id, n).is_empty() {
                assert!(Instant::now() < deadline, "take {n} was not queued");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let take = self.take(id, n).await;
            take["prompt_id"].as_str().unwrap().to_owned()
        }

        /// Waits until take `n` of a job is gone, or the job, and what it made with it: the
        /// desk lets go of its record first, and of its files after.
        pub(super) async fn take_goes(&self, id: &str, n: u64) {
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                let take = self.take(id, n).await;
                if take.is_null() {
                    break;
                }
                assert!(Instant::now() < deadline, "take {n} stays: {take}");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            self.files_go(&[format!("state/left/{id}-t{n}.json")], deadline)
                .await;
        }

        /// Waits until a job is gone, and its files with it: the desk lets go of its record
        /// first, and of its files after.
        pub(super) async fn job_goes(&self, id: &str) {
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                let job = self.job(id).await;
                if job.is_null() {
                    break;
                }
                assert!(Instant::now() < deadline, "the job stays: {job}");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let files = [format!("state/jobs/{id}")];
            self.files_go(&files, deadline).await;
        }

        /// Waits until none of `names` is under the rig's directory.
        async fn files_go(&self, names: &[String], deadline: Instant) {
            while let Some(stays) = names.iter().find(|name| self.path(name).exists()) {
                assert!(Instant::now() < deadline, "{stays} stays");
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }

        /// The numbers of a job's takes, as the list shows them.
        pub(super) async fn numbers(&self, id: &str) -> Vec<u64> {
            let job = self.job(id).await;
            let takes = job["takes"].as_array().cloned().unwrap_or_default();
            takes
                .iter()
                .map(|take| take["n"].as_u64().unwrap())
                .collect()
        }

        /// Waits until what deleted takes owed ComfyUI (`clean_comfyui: true`) is paid, and
        /// answers with the prompts the desk took out of its history.
        pub(super) async fn paid(&self) -> Vec<Value> {
            let deadline = Instant::now() + Duration::from_secs(20);
            while !self.files("state/owed").is_empty() {
                assert!(
                    Instant::now() < deadline,
                    "still owed: {:?}",
                    self.files("state/owed")
                );
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let forgotten = self.posts("comfyui", "/history").into_iter();
            forgotten
                .flat_map(|body| body["delete"].as_array().cloned().unwrap_or_default())
                .collect()
        }

        /// The bytes a path of the desk answers with, and its status.
        pub(super) async fn bytes(&self, path: &str) -> (u16, Vec<u8>) {
            let response = self.http.get(self.url(path)).send().await.unwrap();
            let status = response.status().as_u16();
            (status, response.bytes().await.unwrap().to_vec())
        }

        /// The graphs ComfyUI was asked to queue for take `n` of a job.
        pub(super) fn graphs(&self, id: &str, n: u64) -> Vec<Value> {
            let stem = stem(id, n);
            let prefix = json!(format!(".video-desk/{stem}"));
            let saves = |graph: &Value| {
                (graph.as_object().into_iter())
                    .flat_map(|nodes| nodes.values())
                    .any(|node| node["inputs"]["filename_prefix"] == prefix)
            };
            let posts = self.posts("comfyui", "/prompt").into_iter();
            posts
                .map(|body| body["prompt"].clone())
                .filter(saves)
                .collect()
        }

        /// The requests the LLM got to write a prompt.
        pub(super) fn written_for(&self) -> usize {
            self.posts("llm", "/v1/chat/completions").len()
        }

        /// The most requests the LLM had at once.
        pub(super) fn llm_most(&self) -> String {
            std::fs::read_to_string(self.path("llm_most")).unwrap_or_default()
        }
    }

    #[tokio::test]
    async fn an_order_is_a_job_with_one_take() {
        let rig = Rig::new().await;
        let (status, job) = rig.order(words("猫が振り向く").text("seed", "42")).await;
        assert_eq!(status, 201, "{job}");
        assert_eq!(job["last_take"], 1);
        assert_eq!(job["takes"].as_array().unwrap().len(), 1, "{job}");
        assert_eq!(job["takes"][0]["n"], 1);
        assert_eq!(job["takes"][0]["seed"], 42);
        assert_eq!(job["chosen"], Value::Null);
        assert_eq!(job["using"], Value::Null, "nothing is made yet");
        assert_eq!(job["take"], 1, "the take its other fields tell of");
        assert_eq!(job["seed"], 42);
        let id = job["id"].as_str().unwrap();
        let job = rig.reaches(id, "done").await;
        assert_eq!(job["using"], 1);
        assert_eq!(job["takes"][0]["phase"], "done");
        assert_eq!(job["video"], "video.mp4");
        let (status, used) = rig.bytes(&format!("/api/jobs/{id}/video")).await;
        let (_, first) = rig.bytes(&format!("/api/jobs/{id}/takes/1/video")).await;
        assert_eq!(status, 200);
        assert_eq!(used, first, "the take it uses");
        for missing in ["2", "0", "01", "x"] {
            let (status, _) = rig
                .bytes(&format!("/api/jobs/{id}/takes/{missing}/video"))
                .await;
            assert_eq!(status, 404, "{missing}");
        }
        let (status, _) = rig.bytes(&format!("/api/jobs/{id}/takes/1/still")).await;
        assert_eq!(status, 404, "a video is no still");
    }

    #[tokio::test]
    async fn prompts_are_written_while_a_video_is_made_one_at_a_time() {
        let rig = Rig::new().await;
        rig.set("hold", "");
        let first = rig.ordered(words("一本目")).await;
        rig.reaches(&first, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        let second = rig.ordered(words("二本目")).await;
        let third = rig.ordered(words("三本目")).await;
        for id in [&second, &third] {
            let job = rig.reaches(id, "queued").await;
            assert!(job["prompt"].as_str().unwrap().contains("本目"), "{job}");
            assert!(job["took"]["writing"].as_f64().is_some(), "{job}");
        }
        assert_eq!(
            rig.job(&first).await["phase"],
            "generating",
            "written while the first is made"
        );
        assert_eq!(rig.written_for(), 3);
        assert_eq!(rig.llm_most(), "1", "one request at a time");
        rig.clear("hold");
        for id in [&first, &second, &third] {
            rig.reaches(id, "done").await;
        }
        assert_eq!(rig.written_for(), 3, "not written again");
    }

    #[tokio::test]
    async fn added_takes_share_the_prompt_the_pictures_and_the_settings() {
        let rig = Rig::new().await;
        let id = rig
            .ordered(
                words("猫が振り向く")
                    .text("seconds", "3")
                    .text("shape", "tall")
                    .part("first", file(png(64, 36), "a.png"))
                    .part("ref", file(png(36, 64), "b.png")),
            )
            .await;
        rig.reaches(&id, "done").await;
        for _ in 0..3 {
            rig.added(&id).await;
        }
        for n in 2..=4 {
            rig.take_reaches(&id, n, "done").await;
        }
        assert_eq!(rig.written_for(), 1, "the prompt is written once");
        let job = rig.job(&id).await;
        let numbers: Vec<&Value> = job["takes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| &t["n"])
            .collect();
        assert_eq!(numbers, [&json!(1), &json!(2), &json!(3), &json!(4)]);
        let graphs: Vec<Value> = (1..=4)
            .map(|n| {
                let graphs = rig.graphs(&id, n);
                assert_eq!(graphs.len(), 1, "take {n} is queued once");
                graphs[0].clone()
            })
            .collect();
        for graph in &graphs[1..] {
            assert_eq!(
                but_seed(graph),
                but_seed(&graphs[0]),
                "the same but for the seed"
            );
        }
        let mut seeds: Vec<&Value> = graphs
            .iter()
            .map(|graph| &graph["131"]["inputs"]["noise_seed"])
            .collect();
        let takes = job["takes"].as_array().unwrap();
        for (take, seed) in takes.iter().zip(&seeds) {
            assert_eq!(&take["seed"], *seed, "{take}");
        }
        seeds.sort_by_key(|seed| seed.as_u64());
        seeds.dedup();
        assert_eq!(seeds.len(), 4, "every take has a seed of its own");
        assert_eq!(graphs[0]["133"]["inputs"]["prompt"], job["prompt"]);
        // the job keeps one set of pictures, and ComfyUI was given the same ones each time
        let kept = rig.files(&format!("state/jobs/{id}"));
        let png = |name: &&String| {
            let ext = std::path::Path::new(name.as_str()).extension();
            ext.is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        };
        let pictures = kept.iter().filter(png).count();
        assert_eq!(pictures, 2, "{kept:?}");
        let uploads: Vec<Value> = rig
            .posts("comfyui", "/upload/image")
            .into_iter()
            .map(|body| body["filename"].clone())
            .collect();
        assert_eq!(uploads.len(), 8, "two pictures for each take");
        let mut names = uploads.clone();
        names.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
        names.dedup();
        assert_eq!(names.len(), 2, "the same two: {uploads:?}");
    }

    #[tokio::test]
    async fn a_take_is_added_with_the_seed_it_is_given_and_a_fresh_one_is_its_own() {
        let rig = Rig::new().await;
        let id = rig.ordered(words("猫が振り向く").text("seed", "5")).await;
        let (status, job) = rig.add_take(&id, Some(5)).await;
        assert_eq!(status, 201, "{job}");
        assert_eq!(
            job["takes"][1]["seed"], 5,
            "the seed it was given, even one that is taken"
        );
        let (_, job) = rig.add_take(&id, Some(77)).await;
        assert_eq!(job["takes"][2]["seed"], 77);
        for _ in 0..5 {
            rig.added(&id).await;
        }
        let job = rig.job(&id).await;
        let takes = job["takes"].as_array().unwrap();
        let fresh: Vec<u64> = takes[3..]
            .iter()
            .map(|take| take["seed"].as_u64().unwrap())
            .collect();
        for seed in &fresh {
            assert!(*seed < 1 << 53, "the page shows it whole");
            let same = takes.iter().filter(|take| take["seed"] == *seed).count();
            assert_eq!(same, 1, "a fresh seed is no other take's: {seed}");
        }
        let response = rig
            .http
            .post(rig.url(&format!("/api/jobs/{id}/takes")))
            .json(&json!({"seed": -1}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 400, "a seed is a number from 0");
        let (status, _) = rig.add_take("20261125-000000-0000", None).await;
        assert_eq!(status, 404, "no such job");
    }

    impl Rig {
        /// Puts take `n` of a job back in the queue, to be made again.
        pub(super) async fn retake(&self, id: &str, n: u64) -> (u16, Value) {
            let path = format!("/api/jobs/{id}/takes/{n}/retake");
            self.send(reqwest::Method::POST, &path, Value::Null).await
        }

        /// The stems of the takes ComfyUI was asked to queue, in their order.
        pub(super) fn queued_stems(&self) -> Vec<String> {
            let posts = self.posts("comfyui", "/prompt").into_iter();
            posts
                .filter_map(|body| {
                    let nodes = body["prompt"].as_object()?.clone();
                    let prefix = nodes
                        .values()
                        .find_map(|node| node["inputs"]["filename_prefix"].as_str())?;
                    Some(saved_stem(prefix).unwrap_or(prefix).to_owned())
                })
                .collect()
        }
    }

    #[tokio::test]
    async fn a_take_that_failed_is_made_again_under_its_number_with_its_seed_and_its_model() {
        let rig = Rig::two().await;
        let (_, b) = two_models(&rig).await;
        // a job of one take, of a seed that a double does not hold whole
        let big: u64 = (1 << 53) + 1;
        rig.set("comfy_error", "");
        let id = rig
            .ordered(words("犬が走る").text("seed", big.to_string()))
            .await;
        let failed = rig.take_reaches(&id, 1, "failed").await;
        assert_eq!(failed["failure"]["at"], "comfyui", "{failed}");
        // a take of a model of its own beside the job's
        let path = format!("/api/jobs/{id}/takes");
        let (status, job) = rig
            .send(reqwest::Method::POST, &path, json!({"model": "本体 B"}))
            .await;
        assert_eq!(status, 201, "{job}");
        rig.take_reaches(&id, 2, "failed").await;
        rig.clear("comfy_error");
        let seed = job["takes"][1]["seed"].clone();
        for n in [1, 2] {
            let (status, job) = rig.retake(&id, n).await;
            assert_eq!(status, 200, "{job}");
            assert_eq!(rig.numbers(&id).await, [1, 2], "none added");
            assert_eq!(job["last_take"], 2);
            let take = &job["takes"][usize::try_from(n - 1).unwrap()];
            assert!(take["failure"].is_null(), "{take}");
            assert_ne!(take["phase"], "failed", "{take}");
        }
        let first = rig.take_reaches(&id, 1, "done").await;
        let second = rig.take_reaches(&id, 2, "done").await;
        assert_eq!(first["seed"].as_u64(), Some(big), "every digit of it");
        assert_eq!(second["seed"], seed);
        assert_eq!(second["model"]["name"], "本体 B");
        let graphs = rig.graphs(&id, 1);
        assert_eq!(graphs.len(), 2, "once failed, once made");
        assert_eq!(graphs[1]["131"]["inputs"]["noise_seed"].as_u64(), Some(big));
        let graphs = rig.graphs(&id, 2);
        assert_eq!(graphs[1]["131"]["inputs"]["noise_seed"], seed);
        assert_eq!(
            unet_of(&graphs[1]),
            b["unet"].as_str().unwrap(),
            "its own model"
        );
        assert_eq!(rig.numbers(&id).await, [1, 2]);
    }

    #[tokio::test]
    async fn a_take_made_again_waits_behind_those_asked_for_before_and_only_one_that_ended_so() {
        let rig = Rig::new().await;
        rig.set("comfy_error", "");
        let failed = rig.ordered(words("犬が走る")).await;
        rig.take_reaches(&failed, 1, "failed").await;
        rig.clear("comfy_error");
        // a take under way, a take that waits behind it, and one that was made
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.queued_for(&id, 1).await;
        let waiting = rig.added(&id).await;
        let path = |n: u64| format!("/api/jobs/{id}/takes/{n}/retake");
        for (n, phase) in [(1, "under way"), (waiting, "waits")] {
            let before = restart::record(&rig, &id);
            let (status, answer) = rig.send(reqwest::Method::POST, &path(n), Value::Null).await;
            assert_eq!(
                (status, &answer["error"]),
                (409, &json!("not_over")),
                "{phase}"
            );
            assert_eq!(restart::record(&rig, &id), before, "{phase}");
        }
        let (status, job) = rig.retake(&failed, 1).await;
        assert_eq!(status, 200, "{job}");
        rig.clear("hold");
        rig.take_reaches(&failed, 1, "done").await;
        assert_eq!(
            rig.queued_stems(),
            [
                failed.clone(),
                id.clone(),
                stem(&id, waiting),
                failed.clone()
            ],
            "behind the take that waited"
        );
        let (status, answer) = rig.retake(&id, 1).await;
        assert_eq!(
            (status, &answer["error"]),
            (409, &json!("not_over")),
            "made"
        );
        for (path, status, error) in [
            (
                format!("/api/jobs/{id}/takes/9/retake"),
                404,
                "no_such_take",
            ),
            (
                format!("/api/jobs/{id}/takes/0/retake"),
                404,
                "no_such_take",
            ),
            (
                "/api/jobs/20261125-000000-0000/takes/1/retake".to_owned(),
                404,
                "not_found",
            ),
        ] {
            let (got, answer) = rig.send(reqwest::Method::POST, &path, Value::Null).await;
            assert_eq!((got, &answer["error"]), (status, &json!(error)), "{path}");
        }
        // a take is no longer added as another made again
        let (status, answer) = rig
            .send(
                reqwest::Method::POST,
                &format!("/api/jobs/{id}/takes"),
                json!({"retake": 1}),
            )
            .await;
        assert_eq!((status, &answer["error"]), (400, &json!("invalid")));
        assert_eq!(rig.numbers(&id).await, [1, 2], "none added");
    }

    #[tokio::test]
    async fn a_take_that_was_stopped_is_made_again_and_one_being_stopped_is_not() {
        let rig = Rig::new().await;
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.queued_for(&id, 1).await;
        let waiting = rig.added(&id).await;
        // stopped while it waited
        let (status, _) = rig.cancel_take(&id, &waiting.to_string()).await;
        assert_eq!(status, 200);
        rig.take_reaches(&id, waiting, "cancelled").await;
        // stopped while it was made: being stopped until ComfyUI lets it go
        rig.set("comfy_stop_hold", "");
        let (status, job) = rig.cancel_take(&id, "1").await;
        assert_eq!(status, 200, "{job}");
        rig.posted("comfyui", "/queue").await;
        let before = restart::record(&rig, &id);
        assert_eq!(before["takes"][0]["stopping"], true, "{before}");
        let (status, answer) = rig.retake(&id, 1).await;
        assert_eq!(
            (status, &answer["error"]),
            (409, &json!("not_over")),
            "being stopped"
        );
        assert_eq!(restart::record(&rig, &id), before);
        rig.clear("comfy_stop_hold");
        rig.take_reaches(&id, 1, "cancelled").await;
        rig.clear("hold");
        for n in [waiting, 1] {
            let (status, job) = rig.retake(&id, n).await;
            assert_eq!(status, 200, "{job}");
        }
        rig.take_reaches(&id, waiting, "done").await;
        rig.take_reaches(&id, 1, "done").await;
        assert_eq!(rig.numbers(&id).await, [1, 2]);
    }

    #[tokio::test]
    async fn a_take_whose_prompt_was_not_written_is_made_again_from_one_the_llm_writes_anew() {
        let rig = Rig::new().await;
        rig.set("llm_down", "");
        let id = rig.ordered(words("猫が振り向く").text("seed", "5")).await;
        let failed = rig.take_reaches(&id, 1, "failed").await;
        assert_eq!(failed["failure"]["at"], "llm", "{failed}");
        rig.clear("llm_down");
        let before = rig.written_for();
        let (status, job) = rig.retake(&id, 1).await;
        assert_eq!(status, 200, "{job}");
        let take = rig.take_reaches(&id, 1, "done").await;
        assert_eq!(take["seed"], 5);
        assert!(take["took"]["writing"].as_f64().is_some(), "{take}");
        assert_eq!(rig.written_for(), before + 1, "asked once more");
        assert_eq!(rig.numbers(&id).await, [1]);
    }

    #[tokio::test]
    async fn a_take_made_again_is_made_once_after_a_kill_right_after_the_answer() {
        let mut rig = Rig::new().await;
        rig.set("comfy_error", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.take_reaches(&id, 1, "failed").await;
        rig.clear("comfy_error");
        let (status, job) = rig.retake(&id, 1).await;
        assert_eq!(status, 200, "{job}");
        rig.kill_server(KILL);
        assert_ne!(restart::record(&rig, &id)["takes"][0]["phase"], "failed");
        rig.start_server().await;
        rig.take_reaches(&id, 1, "done").await;
        assert_eq!(rig.graphs(&id, 1).len(), 2, "once failed, once made");
        assert_eq!(rig.numbers(&id).await, [1]);
    }

    /// The file of the model a graph loads.
    pub(super) fn unet_of(graph: &Value) -> String {
        let nodes = graph.as_object().unwrap().values();
        let mut loaders = nodes.filter(|node| node["class_type"] == "UNETLoader");
        let unet = &loaders.next().expect("a model")["inputs"]["unet_name"];
        unet.as_str().unwrap().to_owned()
    }

    /// The volume a video graph turns the sound to, in dB: 0 when it leaves it be.
    pub(super) fn volume_of(graph: &Value) -> i64 {
        let nodes = graph.as_object().unwrap().values();
        let mut turned = nodes.filter(|node| node["class_type"] == "AudioAdjustVolume");
        turned
            .next()
            .map_or(0, |node| node["inputs"]["volume"].as_i64().unwrap())
    }

    #[tokio::test]
    async fn a_take_is_made_with_the_model_it_is_added_with_and_the_others_keep_theirs() {
        let rig = Rig::two().await;
        let (a, b) = two_models(&rig).await;
        let (a, b) = (&a, &b);
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        let path = format!("/api/jobs/{id}/takes");
        let post = |body: Value| rig.send(reqwest::Method::POST, &path, body);
        let (status, job) = post(json!({"model": "本体 B"})).await;
        assert_eq!(status, 201, "{job}");
        // a model on offer is written down with its volume; the job's stays its own
        assert_eq!(job["takes"][1]["model"]["name"], "本体 B");
        assert_eq!(job["takes"][1]["model"]["volume_db"], -6);
        assert_eq!(job["takes"][0]["model"]["name"], "本体 A");
        let (status, job) = post(json!({})).await;
        assert_eq!(status, 201, "{job}");
        assert_eq!(job["takes"][2]["model"]["name"], "本体 A", "the job's");
        let (status, job) = post(json!({"model": "本体 B"})).await;
        assert_eq!(status, 201, "{job}");
        assert_eq!(job["takes"][3]["model"]["name"], "本体 B");
        for (body, status, error) in [
            (json!({"model": "本体 C"}), 400, "no_such_model"),
            (
                json!({"model": "model-a.safetensors"}),
                400,
                "no_such_model",
            ),
            (
                json!({"models": ["本体 B", "本体 C"]}),
                400,
                "no_such_model",
            ),
            (json!({"retake": 1}), 400, "invalid"),
            (
                json!({"model": "本体 B", "models": ["本体 A"]}),
                400,
                "invalid",
            ),
            (json!({"models": []}), 400, "invalid"),
        ] {
            let (got, answer) = post(body.clone()).await;
            assert_eq!((got, &answer["error"]), (status, &json!(error)), "{body}");
        }
        assert_eq!(rig.numbers(&id).await, [1, 2, 3, 4], "none added");
        let kept = restart::record(&rig, &id);
        assert_eq!(kept["takes"][1]["model"], *b, "with its values");
        assert_eq!(kept["takes"][3]["model"], *b);
        for n in [0, 2] {
            assert!(kept["takes"][n].get("model").is_none(), "the job's: {kept}");
        }

        // made in the order they were asked for, the model let go of at each change
        rig.clear("hold");
        for n in 1..=4 {
            rig.take_reaches(&id, n, "done").await;
        }
        let graphs: Vec<Value> = (1..=4).map(|n| rig.graphs(&id, n)[0].clone()).collect();
        let made: Vec<(String, i64)> = (graphs.iter())
            .map(|graph| (unet_of(graph), volume_of(graph)))
            .collect();
        let (with_a, with_b) = (
            ("model-a.safetensors".to_owned(), 0),
            ("model-b.safetensors".to_owned(), -6),
        );
        assert_eq!(made, [with_a.clone(), with_b.clone(), with_a, with_b]);
        assert_eq!(graphs[1]["128"]["inputs"]["steps"], 20, "本体 B's steps");
        assert_eq!(
            rig.swaps(),
            [
                "free",
                "model-a.safetensors",
                "free",
                "model-b.safetensors",
                "free",
                "model-a.safetensors",
                "free",
                "model-b.safetensors",
            ]
        );
        assert_eq!(rig.most_held(), "1");

        // the job shows the model of the take it shows, and its takes are worked as before
        let job = rig.job(&id).await;
        assert_eq!((&job["take"], &job["model"]), (&json!(1), a));
        let (status, job) = rig.choose(&id, json!(2)).await;
        assert_eq!(status, 200, "{job}");
        assert_eq!((&job["take"], &job["model"]), (&json!(2), b));
        let (status, _) = rig.delete_take(&id, "3").await;
        assert_eq!(status, 204);
        let (status, job) = rig.settle(&id, "4").await;
        assert_eq!(status, 200, "{job}");
        assert_eq!(rig.numbers(&id).await, [4]);
        assert_eq!((&job["model"], &job["takes"][0]["model"]), (b, b));
        let (status, video) = rig.bytes(&format!("/api/jobs/{id}/video")).await;
        assert_eq!((status, video.is_empty()), (200, false));
    }

    /// The video models of [`Offer::Two`], 本体 A and 本体 B, as a job names them: without a
    /// volume of 0.
    async fn two_models(rig: &Rig) -> (Value, Value) {
        let (_, info) = rig.get("/api/info").await;
        let mut a = info["models"][0].clone();
        let volume = a.as_object_mut().unwrap().remove("volume_db");
        assert_eq!(volume, Some(json!(0)), "本体 A leaves the sound be");
        (a, info["models"][1].clone())
    }

    #[tokio::test]
    async fn an_order_is_made_with_a_take_for_each_model_it_names_and_the_job_with_the_first() {
        let rig = Rig::two().await;
        let (a, b) = two_models(&rig).await;
        let both = |first: &str, second: &str| {
            words("犬が走る")
                .text("models", first.to_owned())
                .text("models", second.to_owned())
        };
        let (status, refused) = rig.order(both("本体 B", "本体 C")).await;
        assert_eq!((status, &refused["error"]), (400, &json!("no_such_model")));
        let (status, refused) = rig
            .order(with_model("犬が走る", "本体 A").text("models", "本体 B"))
            .await;
        assert_eq!((status, &refused["error"]), (400, &json!("invalid")));
        assert!(rig.listed(None).await.is_empty(), "neither was taken");
        let (status, job) = rig.order(both("本体 B", "本体 A")).await;
        assert_eq!(status, 201, "{job}");
        assert_eq!(job["model"], b);
        let models: Vec<&Value> = (job["takes"].as_array().unwrap().iter())
            .map(|take| &take["model"]["name"])
            .collect();
        assert_eq!(models, ["本体 B", "本体 A"]);
        assert_ne!(job["takes"][0]["seed"], job["takes"][1]["seed"]);
        let id = job["id"].as_str().unwrap();
        let kept = restart::record(&rig, id);
        assert_eq!((&kept["model"], kept["takes"][0].get("model")), (&b, None));
        assert_eq!(kept["takes"][1]["model"], a);
        rig.take_reaches(id, 2, "done").await;
        let made = |n| unet_of(&rig.graphs(id, n)[0]);
        assert_eq!(
            (made(1), made(2)),
            ("model-b.safetensors".into(), "model-a.safetensors".into())
        );
        assert_eq!(rig.written_for(), 1, "one prompt for both");
    }

    #[tokio::test]
    async fn takes_of_three_image_models_added_at_once_are_sent_in_the_tags_of_each_and_made_once_through_a_kill()
     {
        let mut rig = Rig::qwen().await;
        let form = still("猫に帽子をかぶせる")
            .text("model", "画像 A")
            .text(
                "prompt",
                "Give the cat in <Picture 1> the hat of <Picture 2>.",
            )
            .part("base", file(png(64, 36), "frame.png"))
            .part("ref", file(png(80, 40), "hat.png"));
        let id = rig.ordered(form).await;
        rig.reaches(&id, "done").await;
        let path = format!("/api/jobs/{id}/takes");
        let (status, refused) = rig
            .send(
                reqwest::Method::POST,
                &path,
                json!({"models": ["画像 Q", "画像 B", "画像 Z"]}),
            )
            .await;
        assert_eq!((status, &refused["error"]), (400, &json!("no_such_model")));
        assert_eq!(rig.numbers(&id).await, [1], "none of them is added");

        rig.set("hold", "");
        let (status, job) = rig
            .send(
                reqwest::Method::POST,
                &path,
                json!({"models": ["画像 Q", "画像 B", "画像 Q 8"]}),
            )
            .await;
        assert_eq!(status, 201, "{job}");
        let names: Vec<&Value> = (job["takes"].as_array().unwrap().iter())
            .map(|take| &take["image_model"]["name"])
            .collect();
        assert_eq!(names, ["画像 A", "画像 Q", "画像 B", "画像 Q 8"]);
        let mut seeds: Vec<u64> = (job["takes"].as_array().unwrap().iter())
            .map(|take| take["seed"].as_u64().unwrap())
            .collect();
        seeds.sort_unstable();
        seeds.dedup();
        assert_eq!(seeds.len(), 4, "a seed of its own for each");

        // killed while the first of them is made: it goes on with its own model, and the others
        // are made once each, with theirs
        rig.take_reaches(&id, 2, "generating").await;
        rig.queued_for(&id, 2).await;
        rig.kill_server(KILL);
        rig.start_server().await;
        rig.clear("hold");
        for n in 2..=4 {
            rig.take_reaches(&id, n, "done").await;
        }
        let sent: Vec<(String, String)> = (1..=4)
            .map(|n| {
                let graphs = rig.graphs(&id, n);
                assert_eq!(graphs.len(), 1, "take {n} is queued once");
                let prompt = graphs[0]["133"]["inputs"]["prompt"].as_str().unwrap();
                (unet_of(&graphs[0]), prompt.to_owned())
            })
            .collect();
        let picture = "Give the cat in <Picture 1> the hat of <Picture 2>.".to_owned();
        let image = "Give the cat in <image1> the hat of <image2>.".to_owned();
        assert_eq!(
            sent,
            [
                ("image-a.safetensors".into(), picture.clone()),
                ("image-q.safetensors".into(), image.clone()),
                ("image-b.safetensors".into(), picture.clone()),
                ("image-q-full.safetensors".into(), image),
            ]
        );
        let stems: Vec<String> = (1..=4).map(|n| stem(&id, n)).collect();
        assert_eq!(
            restart::queued_in_order(&rig),
            stems,
            "in the order asked for"
        );
        let job = rig.job(&id).await;
        assert_eq!(
            job["prompt"], picture,
            "the job keeps the form of its own model"
        );
        assert_eq!(rig.most_held(), "1");
    }

    /// The prompt take `n` of job `id` was sent.
    fn sent_prompt(rig: &Rig, id: &str, n: u64) -> String {
        let graphs = rig.graphs(id, n);
        assert_eq!(graphs.len(), 1, "take {n} is queued once");
        graphs[0]["133"]["inputs"]["prompt"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// The first sentence of the rules the LLM was told by, each time it wrote a still.
    fn rules_written_by(rig: &Rig) -> Vec<String> {
        (rig.posts("llm", "/v1/chat/completions").iter())
            .filter(|asked| asked["asked"] == "still_prompt")
            .map(|asked| asked["system"].as_str().unwrap().to_owned())
            .collect()
    }

    #[tokio::test]
    async fn a_take_of_a_model_of_another_form_of_tags_is_made_from_prompts_written_by_its_rules_once_through_a_kill()
     {
        let mut rig = Rig::qwen().await;
        let form = |model: &str| {
            still("猫の毛を白くする")
                .text("seed", "42")
                .text("model", model.to_owned())
                .part("base", file(png(64, 36), "frame.png"))
        };
        let id = rig.ordered(form("画像 A")).await;
        rig.reaches(&id, "done").await;
        let own = rules_written_by(&rig);
        assert_eq!(own.len(), 1);
        let job = rig.job(&id).await;
        let picture = job["prompt"].as_str().unwrap().to_owned();
        assert!(picture.starts_with("<Picture 1> shows"), "{picture}");

        // a take of a model that reads <imageN>: the LLM writes again, by the rules of that
        // form, and is killed while it does
        rig.set("llm_hold", "");
        let path = format!("/api/jobs/{id}/takes");
        let (status, _) = rig
            .send(reqwest::Method::POST, &path, json!({"model": "画像 Q"}))
            .await;
        assert_eq!(status, 201);
        assert_eq!(
            rig.take_reaches(&id, 2, "writing").await["phase"],
            "writing"
        );
        rig.posted("llm", "/v1/chat/completions").await;
        rig.kill_server(KILL);
        rig.start_server().await;
        rig.clear("llm_hold");
        rig.take_reaches(&id, 2, "done").await;
        let rules = rules_written_by(&rig);
        assert!(rules.len() >= 2, "{rules:?}");
        assert!(
            rules[1..].iter().all(|rule| *rule != own[0]),
            "by the rules of the other form: {rules:?}"
        );
        // its one picture is named by no tag, as the makers of the model write it
        let image = sent_prompt(&rig, &id, 2);
        assert!(
            !image.contains("<image") && !image.contains("<Picture"),
            "{image}"
        );
        assert_eq!(sent_prompt(&rig, &id, 1), picture);
        let kept = restart::record(&rig, &id);
        assert_eq!(kept["prompt"], picture.as_str(), "the job keeps its own");
        assert_eq!(kept["others"].as_array().unwrap().len(), 1, "{kept}");
        assert_eq!(kept["others"][0]["tags"], "image");
        assert_eq!(kept["others"][0]["prompts"], json!([image]));

        // another take of that form, and one of the job's form: neither asks the LLM
        let asked = rig.written_for();
        let (status, _) = rig
            .send(
                reqwest::Method::POST,
                &path,
                json!({"models": ["画像 Q 8", "画像 B"]}),
            )
            .await;
        assert_eq!(status, 201);
        rig.take_reaches(&id, 4, "done").await;
        assert_eq!(rig.written_for(), asked, "written already");
        assert_eq!(sent_prompt(&rig, &id, 3), image);
        assert_eq!(sent_prompt(&rig, &id, 4), picture);
        // the job shows the prompt of the take on show
        let (status, chosen) = rig.choose(&id, json!(2)).await;
        assert_eq!(status, 200, "{chosen}");
        assert_eq!(chosen["prompt"], image.as_str());
        let (status, chosen) = rig.choose(&id, json!(4)).await;
        assert_eq!(status, 200, "{chosen}");
        assert_eq!(chosen["prompt"], picture.as_str());

        // the other way: a job of that form, and a take of the first ones, whose one picture
        // is named by its tag
        let other = rig.ordered(form("画像 Q")).await;
        rig.reaches(&other, "done").await;
        let path = format!("/api/jobs/{other}/takes");
        let (status, _) = rig
            .send(reqwest::Method::POST, &path, json!({"model": "画像 B"}))
            .await;
        assert_eq!(status, 201);
        rig.take_reaches(&other, 2, "done").await;
        assert_eq!(sent_prompt(&rig, &other, 2), picture);
        assert!(!sent_prompt(&rig, &other, 1).contains('<'));
    }

    #[tokio::test]
    async fn a_take_added_while_the_prompt_is_written_waits_for_it() {
        let rig = Rig::new().await;
        rig.set("llm_hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "writing").await;
        rig.posted("llm", "/v1/chat/completions").await;
        let n = rig.added(&id).await;
        let take = rig.take(&id, n).await;
        assert_eq!(take["phase"], "writing", "{take}");
        rig.clear("llm_hold");
        rig.take_reaches(&id, 1, "done").await;
        rig.take_reaches(&id, n, "done").await;
        assert_eq!(rig.written_for(), 1);
        let (first, second) = (&rig.graphs(&id, 1)[0], &rig.graphs(&id, n)[0]);
        assert_eq!(
            first["133"]["inputs"]["prompt"],
            second["133"]["inputs"]["prompt"]
        );
    }

    #[tokio::test]
    async fn a_job_that_brought_its_prompt_is_made_while_another_ones_is_written() {
        let mut rig = Rig::new().await;
        rig.set("llm_hold", "");
        let slow = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&slow, "writing").await;
        let ready = rig
            .ordered(words("犬が走る").text("prompt", "A dog runs."))
            .await;
        let raw = rig
            .ordered(words("A bird flies.").text("raw", "true"))
            .await;
        rig.reaches(&ready, "done").await;
        rig.reaches(&raw, "done").await;
        assert_eq!(rig.job(&slow).await["phase"], "writing");
        rig.clear("llm_hold");
        rig.reaches(&slow, "done").await;
        assert_eq!(restart::queued_in_order(&rig), [ready, raw, slow.clone()]);
        rig.stop_server();
    }

    #[tokio::test]
    async fn a_prompt_the_llm_did_not_write_fails_the_takes_that_waited_and_a_new_take_asks_again()
    {
        let rig = Rig::new().await;
        rig.set("llm_hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "writing").await;
        rig.posted("llm", "/v1/chat/completions").await;
        let second = rig.added(&id).await;
        rig.set("llm_down", "");
        rig.clear("llm_hold");
        for n in [1, second] {
            let take = rig.take_reaches(&id, n, "failed").await;
            assert_eq!(take["failure"]["at"], "llm", "{take}");
        }
        assert_eq!(rig.written_for(), 1);
        assert!(rig.posts("comfyui", "/prompt").is_empty());
        rig.clear("llm_down");
        let third = rig.added(&id).await;
        let take = rig.take_reaches(&id, third, "done").await;
        assert_eq!(rig.written_for(), 2, "asked once more");
        assert!(take["took"]["writing"].as_f64().is_some(), "{take}");
        for n in [1, second] {
            assert_eq!(rig.take(&id, n).await["phase"], "failed", "{n}");
        }
        assert_eq!(rig.job(&id).await["using"], third);
    }

    #[tokio::test]
    async fn one_take_is_stopped_and_the_others_go_on() {
        let rig = Rig::new().await;
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        let second = rig.added(&id).await;
        let third = rig.added(&id).await;
        let (status, job) = rig.cancel_take(&id, &second.to_string()).await;
        assert_eq!(status, 200, "{job}");
        assert_eq!(rig.take(&id, second).await["phase"], "cancelled", "at once");
        assert_eq!(rig.take(&id, 1).await["phase"], "generating");
        assert_eq!(rig.take(&id, third).await["phase"], "queued");
        let (status, _) = rig.cancel_take(&id, "1").await;
        assert_eq!(status, 200);
        rig.take_reaches(&id, 1, "cancelled").await;
        rig.take_reaches(&id, third, "generating").await;
        rig.clear("hold");
        rig.take_reaches(&id, third, "done").await;
        assert!(rig.graphs(&id, second).is_empty(), "never queued");
        let (status, again) = rig.cancel_take(&id, &third.to_string()).await;
        assert_eq!(status, 200, "a finished take stays as it is: {again}");
        assert_eq!(rig.take(&id, third).await["phase"], "done");
        for (n, status) in [("9", 404), ("0", 404), ("x", 404)] {
            assert_eq!(rig.cancel_take(&id, n).await.0, status, "{n}");
        }
    }

    #[tokio::test]
    async fn a_deleted_take_takes_its_file_and_the_last_one_takes_the_job() {
        let rig = Rig::new().await;
        let id = rig
            .ordered(words("猫が振り向く").part("first", file(png(64, 36), "a.png")))
            .await;
        rig.reaches(&id, "done").await;
        let second = rig.added(&id).await;
        rig.take_reaches(&id, second, "done").await;
        let kept = |n: u64| {
            let file = if n == 1 {
                "video.mp4".to_owned()
            } else {
                format!("video-{n}.mp4")
            };
            rig.path(&format!("state/jobs/{id}/{file}"))
        };
        assert!(kept(1).is_file() && kept(second).is_file());
        let (status, _) = rig.choose(&id, json!(second)).await;
        assert_eq!(status, 200);

        // a take that was stopped is deleted as one that was made
        rig.set("hold", "");
        let third = rig.added(&id).await;
        rig.take_reaches(&id, third, "generating").await;
        rig.cancel_take(&id, &third.to_string()).await;
        rig.take_reaches(&id, third, "cancelled").await;
        rig.clear("hold");

        let (status, _) = rig.delete_take(&id, &second.to_string()).await;
        assert_eq!(status, 204);
        assert!(!kept(second).exists(), "its video is gone");
        assert!(kept(1).is_file(), "the other one's stays");
        let job = rig.job(&id).await;
        assert_eq!(job["chosen"], Value::Null, "the chosen one is gone");
        assert_eq!(job["using"], 1);
        assert_eq!(job["takes"].as_array().unwrap().len(), 2);
        assert!(
            rig.path(&format!("state/jobs/{id}/first.png")).is_file(),
            "its picture stays"
        );
        assert_eq!(rig.delete_take(&id, &second.to_string()).await.0, 404);
        assert_eq!(
            rig.added(&id).await,
            third + 1,
            "a number is not given twice"
        );
        rig.take_reaches(&id, third + 1, "done").await;

        for n in [1, third, third + 1] {
            assert_eq!(rig.delete_take(&id, &n.to_string()).await.0, 204, "{n}");
        }
        assert_eq!(
            rig.job(&id).await,
            Value::Null,
            "the job went with its last take"
        );
        assert!(!rig.path(&format!("state/jobs/{id}")).exists());
        assert_eq!(rig.delete_take(&id, "1").await.0, 404);
    }

    #[tokio::test]
    async fn a_take_that_waits_is_deleted_at_once_and_never_reaches_comfyui() {
        let rig = Rig::new().await;
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.queued_for(&id, 1).await;
        let second = rig.added(&id).await;
        rig.take_reaches(&id, second, "queued").await;
        let (status, answer) = rig.delete_take(&id, &second.to_string()).await;
        assert_eq!((status, &answer), (204, &Value::Null));
        assert_eq!(rig.numbers(&id).await, [1], "gone at once");
        assert_eq!(rig.take(&id, 1).await["phase"], "generating");
        // a job that only waits goes at once with its take
        let waits = rig.ordered(words("犬が走る")).await;
        rig.reaches(&waits, "queued").await;
        assert_eq!(rig.delete_job(&waits).await.0, 204);
        assert_eq!(rig.job(&waits).await, Value::Null);
        assert!(!rig.path(&format!("state/jobs/{waits}")).exists());
        rig.clear("hold");
        rig.take_reaches(&id, 1, "done").await;
        // the desk takes what comes next: nothing of what was deleted
        let next = rig.ordered(words("鳥が飛ぶ")).await;
        rig.reaches(&next, "done").await;
        assert!(rig.graphs(&id, second).is_empty(), "never queued");
        assert!(rig.graphs(&waits, 1).is_empty(), "never queued");
        assert_eq!(rig.numbers(&id).await, [1]);
    }

    #[tokio::test]
    async fn a_job_whose_prompt_is_being_written_goes_with_its_takes_and_the_writing_ends() {
        let rig = Rig::new().await;
        rig.set("llm_hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "writing").await;
        rig.posted("llm", "/v1/chat/completions").await;
        let second = rig.added(&id).await;
        assert_eq!(rig.take(&id, second).await["phase"], "writing");
        assert_eq!(rig.delete_take(&id, "1").await.0, 204);
        assert_eq!(
            rig.take(&id, second).await["phase"],
            "writing",
            "the other one waits on for the prompt"
        );
        assert_eq!(rig.delete_take(&id, &second.to_string()).await.0, 204);
        assert_eq!(
            rig.job(&id).await,
            Value::Null,
            "the job went with its last take"
        );
        assert!(!rig.path(&format!("state/jobs/{id}")).exists());
        // the writing was broken off: the next prompt is asked for while the LLM still holds
        // the request of the job that went
        let next = rig.ordered(words("犬が走る")).await;
        let deadline = Instant::now() + Duration::from_secs(10);
        while rig.written_for() < 2 {
            assert!(Instant::now() < deadline, "the writing goes on");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(rig.job(&next).await["phase"], "writing");
        rig.clear("llm_hold");
        rig.reaches(&next, "done").await;
        assert_eq!(rig.job(&id).await, Value::Null, "not back");
        assert!(!rig.path(&format!("state/jobs/{id}")).exists());
        assert!(rig.graphs(&id, 1).is_empty() && rig.graphs(&id, second).is_empty());
    }

    #[tokio::test]
    async fn a_take_under_way_that_is_deleted_is_stopped_and_goes_once_it_has_ended() {
        let rig = Rig::new().await;
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "done").await;
        rig.set("hold", "");
        let second = rig.added(&id).await;
        let prompt = rig.queued_for(&id, second).await;
        // ComfyUI does not answer while the take is taken out of its queue: it stays meanwhile
        rig.set("comfy_stop_hold", "");
        let n = second.to_string();
        let (status, job) = rig.delete_take(&id, &n).await;
        assert_eq!(status, 202, "{job}");
        let marks = |job: &Value| {
            let takes = job["takes"].as_array().unwrap();
            let take = takes.iter().find(|take| take["n"] == second).unwrap();
            [&take["phase"], &take["stopping"], &take["discard"]].map(Value::clone)
        };
        let stopping = [json!("generating"), json!(true), json!(true)];
        assert_eq!(marks(&job), stopping, "{job}");
        assert_eq!(
            rig.posted("comfyui", "/queue").await,
            [json!({"delete": [prompt]})]
        );
        // asked again meanwhile: the same answers, and it goes once
        let (status, again) = rig.delete_take(&id, &n).await;
        assert_eq!((status, marks(&again)), (202, stopping.clone()), "{again}");
        let (status, again) = rig.cancel_take(&id, &n).await;
        assert_eq!((status, marks(&again)), (200, stopping), "{again}");
        // a take added before it ended stays, and so does the job
        let third = rig.added(&id).await;
        rig.clear("comfy_stop_hold");
        rig.take_goes(&id, second).await;
        assert_eq!(
            rig.posts("comfyui", "/interrupt"),
            [json!({"prompt_id": prompt})]
        );
        assert_eq!(rig.posts("comfyui", "/queue").len(), 1, "stopped once");
        assert_eq!(rig.numbers(&id).await, [1, third]);
        rig.clear("hold");
        rig.take_reaches(&id, third, "done").await;
        let mut kept = rig.files(&format!("state/jobs/{id}"));
        kept.sort();
        assert_eq!(
            kept,
            ["job.json", &format!("video-{third}.mp4"), "video.mp4"],
            "nothing of the deleted take"
        );
        let deleted: Vec<String> = rig
            .logged(&id)
            .into_iter()
            .filter(|line| line.contains("deleted"))
            .collect();
        assert_eq!(deleted.len(), 1, "{deleted:?}");
    }

    #[tokio::test]
    async fn a_job_goes_at_once_but_for_a_take_under_way_which_takes_it_along_when_it_ends() {
        let rig = Rig::new().await;
        let id = rig
            .ordered(words("猫が振り向く").part("first", file(png(64, 36), "a.png")))
            .await;
        rig.reaches(&id, "done").await;
        let second = rig.added(&id).await;
        rig.take_reaches(&id, second, "done").await;
        rig.set("hold", "");
        let third = rig.added(&id).await;
        rig.queued_for(&id, third).await;
        let fourth = rig.added(&id).await;
        rig.take_reaches(&id, fourth, "queued").await;
        rig.set("comfy_stop_hold", "");
        let (status, job) = rig.delete_job(&id).await;
        assert_eq!(status, 202, "{job}");
        let takes = job["takes"].as_array().unwrap();
        assert_eq!(takes.len(), 1, "{job}");
        assert_eq!(
            (&takes[0]["n"], &takes[0]["stopping"], &takes[0]["discard"]),
            (&json!(third), &json!(true), &json!(true))
        );
        assert_eq!(rig.numbers(&id).await, [third], "the others went at once");
        let kept = rig.path(&format!("state/jobs/{id}"));
        assert!(
            !kept.join("video.mp4").exists() && !kept.join("video-2.mp4").exists(),
            "the deleted takes' videos went at once"
        );
        assert!(
            kept.join("first.png").is_file(),
            "while a take of it is made"
        );
        rig.clear("comfy_stop_hold");
        rig.job_goes(&id).await;
        assert!(!kept.exists());
        rig.clear("hold");
        let next = rig.ordered(words("犬が走る")).await;
        rig.reaches(&next, "done").await;
        assert!(rig.graphs(&id, fourth).is_empty(), "never queued");
        assert_eq!(rig.job(&id).await, Value::Null);
        assert_eq!(rig.delete_job(&id).await.0, 404);
    }

    #[tokio::test]
    async fn the_video_of_a_job_is_the_take_it_uses_now_however_it_is_asked_for() {
        let rig = Rig::new().await;
        for (name, colour) in [("red.mp4", "red"), ("green.mp4", "green")] {
            coloured(&rig, name, colour);
        }
        rig.set("sample", "red.mp4");
        let id = rig.made("default").await;
        rig.set("sample", "green.mp4");
        let second = rig.added(&id).await;
        rig.take_reaches(&id, second, "done").await;
        let file = |name: &str| std::fs::read(rig.path(name)).unwrap();
        let path = format!("/api/jobs/{id}/video");
        // asked for again as a browser does, with what it was told the time before: the
        // older take after the newer one, and the newer after the older
        let mut told: Option<String> = None;
        for (chosen, expected) in [(1, "red.mp4"), (second, "green.mp4"), (1, "red.mp4")] {
            let (status, job) = rig.choose(&id, json!(chosen)).await;
            assert_eq!(status, 200, "{job}");
            let mut request = rig.http.get(rig.url(&path));
            if let Some(time) = &told {
                request = request.header("if-modified-since", time);
            }
            let response = request.send().await.unwrap();
            assert_eq!(response.status(), 200, "take {chosen}");
            assert_eq!(
                response.headers()["cache-control"],
                "no-store",
                "kept by no browser"
            );
            told = Some(
                response
                    .headers()
                    .get("last-modified")
                    .map_or("Thu, 01 Jan 2026 00:00:00 GMT", |time| {
                        time.to_str().unwrap()
                    })
                    .to_owned(),
            );
            let bytes = response.bytes().await.unwrap();
            assert_eq!(bytes.to_vec(), file(expected), "take {chosen}");
        }
        // the file of one take is the same file for as long as it is there
        let take = rig
            .http
            .get(rig.url(&format!("/api/jobs/{id}/takes/1/video")));
        let response = take.send().await.unwrap();
        assert!(response.headers().get("cache-control").is_none());
        assert!(response.headers().get("last-modified").is_some());
    }

    #[tokio::test]
    async fn settling_on_a_take_chooses_it_and_deletes_every_other() {
        let rig = Rig::new().await;
        for (name, colour) in [("red.mp4", "red"), ("green.mp4", "green")] {
            coloured(&rig, name, colour);
        }
        let study = rig.label("study").await;
        rig.set("sample", "red.mp4");
        let id = rig.made(&study).await;
        rig.set("sample", "green.mp4");
        let second = rig.added(&id).await;
        rig.take_reaches(&id, second, "done").await;
        rig.set("comfy_error", "");
        let failed = rig.added(&id).await;
        rig.take_reaches(&id, failed, "failed").await;
        rig.clear("comfy_error");
        rig.set("hold", "");
        let under_way = rig.added(&id).await;
        rig.queued_for(&id, under_way).await;
        let waits = rig.added(&id).await;
        rig.take_reaches(&id, waits, "queued").await;
        let file = |name: &str| std::fs::read(rig.path(name)).unwrap();
        assert_eq!(
            rig.bytes(&format!("/api/jobs/{id}/video")).await.1,
            file("red.mp4"),
            "the first that was made"
        );

        rig.set("comfy_stop_hold", "");
        let (status, job) = rig.settle(&id, &second.to_string()).await;
        assert_eq!(status, 200, "{job}");
        assert_eq!(
            (&job["chosen"], &job["using"]),
            (&json!(second), &json!(second))
        );
        assert_eq!(rig.numbers(&id).await, [second, under_way], "at once");
        assert_eq!(rig.take(&id, under_way).await["discard"], true);
        assert!(
            !rig.path(&format!("state/jobs/{id}/video.mp4")).exists(),
            "take 1's video went"
        );
        assert!(
            rig.path(&format!("state/jobs/{id}/video-{second}.mp4"))
                .is_file(),
            "settled take's video stayed"
        );
        assert_eq!(
            rig.bytes(&format!("/api/jobs/{id}/video")).await.1,
            file("green.mp4")
        );
        let (_, videos) = rig.order_of(&study).await;
        assert_eq!(videos, std::slice::from_ref(&id));
        rig.clear("comfy_stop_hold");
        rig.take_goes(&id, under_way).await;
        assert_eq!(rig.numbers(&id).await, [second]);
        rig.clear("hold");
        let next = rig.ordered(words("犬が走る")).await;
        rig.reaches(&next, "done").await;
        assert!(rig.graphs(&id, waits).is_empty(), "never queued");
        let job = rig.job(&id).await;
        assert_eq!(
            (&job["chosen"], &job["using"]),
            (&json!(second), &json!(second))
        );
        assert_eq!(
            rig.bytes(&format!("/api/jobs/{id}/video")).await.1,
            file("green.mp4")
        );
    }

    #[tokio::test]
    async fn only_a_take_that_was_made_is_settled_on_and_one_alone_is_only_chosen() {
        let rig = Rig::new().await;
        let alone = rig.ordered(words("犬が走る")).await;
        rig.reaches(&alone, "done").await;
        let (status, job) = rig.settle(&alone, "1").await;
        assert_eq!(status, 200, "{job}");
        assert_eq!(
            (&job["chosen"], rig.numbers(&alone).await),
            (&json!(1), vec![1])
        );
        assert!(
            rig.path(&format!("state/jobs/{alone}/video.mp4")).is_file(),
            "nothing went"
        );

        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "done").await;
        rig.set("comfy_error", "");
        let failed = rig.added(&id).await;
        rig.take_reaches(&id, failed, "failed").await;
        rig.clear("comfy_error");
        rig.set("hold", "");
        let under_way = rig.added(&id).await;
        rig.queued_for(&id, under_way).await;
        let waits = rig.added(&id).await;
        let before = rig.job(&id).await;
        for (n, status, error) in [
            (failed.to_string(), 400, "not_made"),
            (under_way.to_string(), 400, "not_made"),
            (waits.to_string(), 400, "not_made"),
            ("9".to_owned(), 404, "no_such_take"),
            ("0".to_owned(), 404, "no_such_take"),
            ("x".to_owned(), 404, "no_such_take"),
        ] {
            let (got, refused) = rig.settle(&id, &n).await;
            assert_eq!(
                (got, &refused["error"]),
                (status, &json!(error)),
                "{n}: {refused}"
            );
        }
        let (got, refused) = rig.settle("20261125-000000-0000", "1").await;
        assert_eq!((got, &refused["error"]), (404, &json!("not_found")));
        let after = rig.job(&id).await;
        assert_eq!(after["takes"], before["takes"], "nothing changed");
        assert_eq!(after["chosen"], Value::Null);
        rig.clear("hold");
    }

    #[tokio::test]
    async fn only_a_take_that_was_made_is_chosen_and_the_choice_is_kept() {
        let mut rig = Rig::new().await;
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "done").await;
        rig.set("comfy_error", "");
        let failed = rig.added(&id).await;
        rig.take_reaches(&id, failed, "failed").await;
        rig.clear("comfy_error");
        rig.set("hold", "");
        let under_way = rig.added(&id).await;
        rig.take_reaches(&id, under_way, "generating").await;
        for (chosen, error) in [
            (json!(failed), "not_made"),
            (json!(under_way), "not_made"),
            (json!(9), "no_such_take"),
        ] {
            let (status, refused) = rig.choose(&id, chosen.clone()).await;
            assert_eq!(
                (status, &refused["error"]),
                (400, &json!(error)),
                "{chosen}: {refused}"
            );
        }
        assert_eq!(rig.job(&id).await["chosen"], Value::Null, "unchanged");
        let (status, job) = rig.choose(&id, json!(1)).await;
        assert_eq!(status, 200, "{job}");
        assert_eq!((&job["chosen"], &job["using"]), (&json!(1), &json!(1)));
        rig.clear("hold");
        rig.take_reaches(&id, under_way, "done").await;
        rig.stop_server();
        rig.start_server().await;
        let job = rig.job(&id).await;
        assert_eq!(job["chosen"], 1, "kept: {job}");
        let (_, job) = rig.choose(&id, json!(under_way)).await;
        assert_eq!(job["using"], under_way);
        let (_, job) = rig.choose(&id, Value::Null).await;
        assert_eq!(
            (&job["chosen"], &job["using"]),
            (&Value::Null, &json!(1)),
            "none chosen: the first that was made"
        );
        let unmade = rig.ordered(words("犬が走る").text("raw", "true")).await;
        rig.set("comfy_error", "");
        let job = rig.reaches(&unmade, "failed").await;
        assert_eq!(job["using"], Value::Null, "nothing was made");
        rig.clear("comfy_error");
        let (status, _) = rig.choose("20261125-000000-0000", json!(1)).await;
        assert_eq!(status, 404);
    }

    #[tokio::test]
    async fn an_export_joins_the_take_each_job_uses() {
        let rig = Rig::new().await;
        for (name, colour) in [
            ("red.mp4", "red"),
            ("green.mp4", "green"),
            ("blue.mp4", "blue"),
            ("white.mp4", "white"),
        ] {
            coloured(&rig, name, colour);
        }
        let study = rig.label("study").await;
        rig.set("sample", "red.mp4");
        let three = rig.made(&study).await;
        rig.set("sample", "green.mp4");
        let second = rig.added(&three).await;
        rig.take_reaches(&three, second, "done").await;
        rig.set("sample", "blue.mp4");
        let third = rig.added(&three).await;
        rig.take_reaches(&three, third, "done").await;
        rig.set("sample", "white.mp4");
        let one = rig.made(&study).await;

        let (_, videos) = rig.order_of(&study).await;
        assert_eq!(
            videos,
            [three.clone(), one.clone()],
            "one video for each job"
        );
        let label = rig
            .labels()
            .await
            .into_iter()
            .find(|label| label["id"] == study)
            .unwrap();
        assert_eq!(
            (&label["jobs"], &label["videos"]),
            (&json!(2), &json!(2)),
            "{label}"
        );
        let (_, listed) = rig.get(&format!("/api/jobs?label={study}")).await;
        assert_eq!(listed["videos"], json!([three, one]));

        let file = |name: &str| std::fs::read(rig.path(name)).unwrap();
        assert_eq!(
            rig.bytes(&format!("/api/jobs/{three}/video")).await.1,
            file("red.mp4"),
            "the take it uses"
        );
        assert_eq!(
            rig.bytes(&format!("/api/jobs/{three}/takes/{third}/video"))
                .await
                .1,
            file("blue.mp4")
        );
        assert_eq!(
            rig.bytes(&format!("/api/jobs/{three}/takes/{second}/video"))
                .await
                .1,
            file("green.mp4")
        );

        let (seconds, pictures) = rig.written(&study).await;
        assert!(
            (seconds - 2.0).abs() < 0.2,
            "two videos of a second each: {seconds}"
        );
        let first = colour(&pictures[0]);
        assert!(
            first[0] > 200 && first[1] < 60 && first[2] < 60,
            "red first: {first:?}"
        );
        let last = colour(pictures.last().unwrap());
        assert!(
            last.iter().all(|value| *value > 200),
            "white last: {last:?}"
        );

        let (status, _) = rig.choose(&three, json!(third)).await;
        assert_eq!(status, 200);
        let (seconds, pictures) = rig.written(&study).await;
        assert!((seconds - 2.0).abs() < 0.2, "{seconds}");
        let first = colour(&pictures[0]);
        assert!(
            first[2] > 200 && first[0] < 60 && first[1] < 60,
            "blue first: {first:?}"
        );
        assert_eq!(
            rig.bytes(&format!("/api/jobs/{three}/video")).await.1,
            file("blue.mp4")
        );
    }

    #[tokio::test]
    async fn an_export_is_broken_off_when_the_take_a_job_uses_changes() {
        let rig = Rig::set_up(Setup {
            ffmpeg: Ffmpeg::Held,
            ..Setup::default()
        })
        .await;
        // under a label of its own each time: a job with two takes that were made
        let rig = &rig;
        let made = async |name: &str| {
            let label = rig.label(name).await;
            let id = rig.made(&label).await;
            let second = rig.added(&id).await;
            rig.take_reaches(&id, second, "done").await;
            (label, id, second)
        };

        let (same, id, _) = made("same").await;
        rig.joined(&same).await;
        let (status, _) = rig.choose(&id, json!(1)).await;
        assert_eq!(status, 200);
        rig.clear("ffmpeg_hold");
        let done = rig.exported(&same, "done").await;
        assert_eq!(
            done["failure"],
            Value::Null,
            "the same take: nothing changed: {done}"
        );

        let (chosen, id, second) = made("chosen").await;
        rig.joined(&chosen).await;
        let (status, _) = rig.choose(&id, json!(second)).await;
        assert_eq!(status, 200);
        rig.broke_off(&chosen).await;
        rig.clear("ffmpeg_hold");

        let (deleted, id, second) = made("deleted").await;
        rig.choose(&id, json!(second)).await;
        rig.joined(&deleted).await;
        let (status, _) = rig.delete_take(&id, &second.to_string()).await;
        assert_eq!(status, 204);
        rig.broke_off(&deleted).await;
        rig.clear("ffmpeg_hold");

        // settling on another take than the one it joins
        let (settled, id, second) = made("settled").await;
        rig.joined(&settled).await;
        let (status, _) = rig.settle(&id, &second.to_string()).await;
        assert_eq!(status, 200);
        rig.broke_off(&settled).await;
        rig.clear("ffmpeg_hold");

        // a take the export does not join changes nothing: deleted, or let go by settling on
        // the one it joins
        let (other, id, second) = made("other").await;
        rig.joined(&other).await;
        let (status, _) = rig.delete_take(&id, &second.to_string()).await;
        assert_eq!(status, 204);
        rig.clear("ffmpeg_hold");
        let done = rig.exported(&other, "done").await;
        assert_eq!(done["failure"], Value::Null, "{done}");
        let (kept, id, _) = made("kept").await;
        rig.joined(&kept).await;
        let (status, _) = rig.settle(&id, "1").await;
        assert_eq!(status, 200);
        rig.clear("ffmpeg_hold");
        let done = rig.exported(&kept, "done").await;
        assert_eq!(done["failure"], Value::Null, "{done}");
    }

    #[tokio::test]
    async fn the_takes_of_a_still_share_its_prompt_and_the_one_in_use_is_used_again() {
        let rig = Rig::stills().await;
        let still = |rgb: [u8; 3]| {
            let mut out = Vec::new();
            image::RgbImage::from_pixel(64, 36, image::Rgb(rgb))
                .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
                .unwrap();
            out
        };
        let colours = [[200, 30, 30], [30, 200, 30], [30, 30, 200]];
        for (n, rgb) in colours.iter().enumerate() {
            std::fs::write(rig.path(&format!("still{n}.png")), still(*rgb)).unwrap();
        }
        rig.set("sample_still", "still0.png");
        let id = rig.ordered(words("猫の絵").text("kind", "still")).await;
        rig.reaches(&id, "done").await;
        rig.set("sample_still", "still1.png");
        let second = rig.added(&id).await;
        rig.take_reaches(&id, second, "done").await;
        rig.set("sample_still", "still2.png");
        let third = rig.added(&id).await;
        rig.take_reaches(&id, third, "done").await;
        assert_eq!(rig.written_for(), 1, "the prompt is written once");
        let made = |n: usize| std::fs::read(rig.path(&format!("still{n}.png"))).unwrap();
        assert_eq!(rig.bytes(&format!("/api/jobs/{id}/still")).await.1, made(0));
        assert_eq!(
            rig.bytes(&format!("/api/jobs/{id}/takes/{third}/still"))
                .await
                .1,
            made(2)
        );
        let saved = rig
            .http
            .get(rig.url(&format!("/api/jobs/{id}/takes/{third}/still?download")))
            .send()
            .await
            .unwrap();
        assert_eq!(
            saved.headers()["content-disposition"],
            format!("attachment; filename=\"{id}-{third}.png\"").as_str()
        );

        rig.choose(&id, json!(second)).await;
        let next = |source: String| words("猫が振り向く").text("first", source);
        let from_used = rig.ordered(next(format!("still:{id}"))).await;
        let from_third = rig.ordered(next(format!("still:{id}/{third}"))).await;
        let kept =
            |job: &str| std::fs::read(rig.path(&format!("state/jobs/{job}/first.png"))).unwrap();
        assert_eq!(kept(&from_used), made(1), "the still of the take it uses");
        assert_eq!(kept(&from_third), made(2), "the still of the take it names");
        let (status, refused) = rig.order(next(format!("still:{id}/9"))).await;
        assert_eq!(
            (status, &refused["slot"]),
            (400, &json!("first")),
            "{refused}"
        );

        rig.delete_take(&id, &second.to_string()).await;
        let job = rig.job(&id).await;
        assert_eq!((&job["chosen"], &job["using"]), (&Value::Null, &json!(1)));
        assert_eq!(rig.bytes(&format!("/api/jobs/{id}/still")).await.1, made(0));
        let (status, _) = rig.bytes(&format!("/api/jobs/{id}/video")).await;
        assert_eq!(status, 404, "a still is no video");
        for n in [1, third] {
            assert_eq!(rig.graphs(&id, n).len(), 1, "{n}");
        }
    }

    #[tokio::test]
    async fn clean_comfyui_takes_back_settled_and_deleted_takes() {
        let rig = Rig::clean().await;
        let id = rig
            .ordered(words("猫が振り向く").part("first", file(png(64, 36), "a.png")))
            .await;
        rig.reaches(&id, "done").await;
        let second = rig.added(&id).await;
        rig.take_reaches(&id, second, "done").await;
        let record = rig.path(&format!("state/jobs/{id}/job.json"));
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let kept = std::fs::read_to_string(&record).unwrap();
            if !kept.contains("pictures_left") && !kept.contains("leftovers") {
                break;
            }
            assert!(Instant::now() < deadline, "still owed: {kept}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let blank = || rig.uploaded().iter().all(|(_, size)| *size < 100);
        assert!(
            blank(),
            "the pictures are written over once nothing is to be made"
        );

        // settling on the first while another is made
        rig.set("hold", "");
        let third = rig.added(&id).await;
        let settled = rig.queued_for(&id, third).await;
        assert!(!blank(), "uploaded again for the third");
        let (status, job) = rig.settle(&id, "1").await;
        assert_eq!(status, 200, "{job}");
        rig.take_goes(&id, third).await;
        assert!(rig.paid().await.contains(&json!(settled)));
        assert_eq!(rig.history(&settled).await, json!({}));
        assert_eq!(rig.numbers(&id).await, [1]);
        let kept = |name: &str| rig.path(&format!("state/jobs/{id}/{name}"));
        assert!(kept("video.mp4").is_file());
        assert!(!kept(&format!("video-{second}.mp4")).exists());

        // deleting a take while it is made
        let fourth = rig.added(&id).await;
        let deleted = rig.queued_for(&id, fourth).await;
        let (status, _) = rig.delete_take(&id, &fourth.to_string()).await;
        assert_eq!(status, 202);
        rig.take_goes(&id, fourth).await;
        assert!(rig.paid().await.contains(&json!(deleted)));
        assert_eq!(rig.history(&deleted).await, json!({}));

        // deleting the job while a take of it is made
        let fifth = rig.added(&id).await;
        let last = rig.queued_for(&id, fifth).await;
        let (status, _) = rig.delete_job(&id).await;
        assert_eq!(status, 202);
        rig.job_goes(&id).await;
        assert!(rig.paid().await.contains(&json!(last)));
        assert_eq!(rig.history(&last).await, json!({}));
        assert!(blank(), "{:?}", rig.uploaded());
        rig.clear("hold");
        assert!(!rig.path(&format!("state/jobs/{id}")).exists());
    }

    #[tokio::test]
    async fn a_job_moved_with_a_take_chosen_is_changed_whole_or_not_at_all() {
        let rig = Rig::new().await;
        let shelf = rig.label("棚").await;
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "done").await;
        let second = rig.added(&id).await;
        rig.take_reaches(&id, second, "done").await;
        let path = format!("/api/jobs/{id}");
        let method = reqwest::Method::PATCH;
        // a take that is not there, as one deleted a moment ago: the job is not moved
        let (status, refused) = rig
            .send(method.clone(), &path, json!({"label": shelf, "chosen": 9}))
            .await;
        assert_eq!((status, &refused["error"]), (400, &json!("no_such_take")));
        let job = rig.job(&id).await;
        assert_eq!(
            (&job["label"], &job["chosen"]),
            (&json!("default"), &Value::Null)
        );
        // a label that is not there: the take is not chosen
        let (status, refused) = rig
            .send(
                method.clone(),
                &path,
                json!({"label": "nowhere", "chosen": second}),
            )
            .await;
        assert!(status >= 400, "{status} {refused}");
        let job = rig.job(&id).await;
        assert_eq!(
            (&job["label"], &job["chosen"]),
            (&json!("default"), &Value::Null)
        );
        // both
        let (status, job) = rig
            .send(method, &path, json!({"label": shelf, "chosen": second}))
            .await;
        assert_eq!(status, 200, "{job}");
        let job = rig.job(&id).await;
        assert_eq!(
            (&job["label"], &job["chosen"]),
            (&json!(shelf), &json!(second))
        );
    }
}

/// Local asset library: reference pictures registered automatically on order, deduplicated,
/// filtered by label, reused via `asset:<id>`, and removable.
mod assets {
    use super::*;

    fn coloured(rgb: [u8; 3]) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbImage::from_pixel(24, 16, image::Rgb(rgb))
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    #[tokio::test]
    async fn reference_pictures_of_orders_are_saved_deduplicated_and_reusable() {
        let rig = Rig::new().await;
        let a = rig.label("一話").await;
        let b = rig.label("二話").await;
        let red = coloured([200, 40, 40]);
        let blue = coloured([40, 40, 200]);

        let first = rig
            .ordered(
                words("猫が歩く")
                    .text("label", a.clone())
                    .part("first", file(coloured([20, 200, 20]), "start.png"))
                    .part("ref", file(red.clone(), "hero.png")),
            )
            .await;
        let first_job = rig.reaches(&first, "done").await;
        let red_id = video_desk::assets::id_of(&red);
        assert_eq!(first_job["pictures"]["refs"][0]["asset"], red_id);
        assert_eq!(
            first_job["pictures"]["first"].get("asset"),
            None,
            "first frame is not auto-saved as a ref asset"
        );

        let (_, list_a) = rig.get(&format!("/api/assets?label={a}")).await;
        assert_eq!(list_a["assets"].as_array().unwrap().len(), 1);
        assert_eq!(list_a["assets"][0]["id"], red_id);
        assert_eq!(list_a["assets"][0]["name"], "hero.png");

        // submitting the exact same ref bytes under another label deduplicates and merges labels
        let second = rig
            .ordered(
                words("猫が走る")
                    .text("label", b.clone())
                    .part("ref", file(red.clone(), "hero-copy.png"))
                    .part("ref", file(blue.clone(), "sidekick.png")),
            )
            .await;
        rig.reaches(&second, "done").await;

        let (_, all) = rig.get("/api/assets").await;
        assert_eq!(
            all["assets"].as_array().unwrap().len(),
            2,
            "deduplicated: {all}"
        );
        let (_, list_b) = rig.get(&format!("/api/assets?label={b}")).await;
        assert_eq!(list_b["assets"].as_array().unwrap().len(), 2);

        // reuse via asset:<id>
        let third = rig
            .ordered(
                words("猫が座る")
                    .text("label", a.clone())
                    .text("ref", format!("asset:{red_id}")),
            )
            .await;
        let third_job = rig.reaches(&third, "done").await;
        assert_eq!(third_job["pictures"]["refs"][0]["asset"], red_id);
        assert_eq!(third_job["pictures"]["refs"][0]["name"], "hero.png");
    }
}

mod restart {
    use super::*;

    /// How often ComfyUI was asked to queue the graph of job `id`.
    fn queued(rig: &Rig, id: &str) -> usize {
        let prefix = json!(format!(".video-desk/{id}"));
        let saves = |graph: &Value| {
            graph
                .as_object()
                .into_iter()
                .flat_map(|nodes| nodes.values())
                .any(|node| node["inputs"]["filename_prefix"] == prefix)
        };
        rig.posts("comfyui", "/prompt")
            .iter()
            .filter(|body| saves(&body["prompt"]))
            .count()
    }

    /// The jobs ComfyUI was asked to queue, in the order it was asked, by their ids.
    pub(super) fn queued_in_order(rig: &Rig) -> Vec<String> {
        rig.posts("comfyui", "/prompt")
            .iter()
            .filter_map(|body| {
                let nodes = body["prompt"].as_object()?;
                let prefix = nodes
                    .values()
                    .find_map(|node| node["inputs"]["filename_prefix"].as_str())?;
                saved_stem(prefix).map(str::to_owned)
            })
            .collect()
    }

    /// The record of a job outside the zone, as it lies on the disk.
    pub(super) fn record(rig: &Rig, id: &str) -> Value {
        let file = rig.path(&format!("state/jobs/{id}/job.json"));
        serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
    }

    /// The record of take `n` of a job outside the zone, as it lies on the disk.
    fn take_record(rig: &Rig, id: &str, n: u64) -> Value {
        let job = record(rig, id);
        let mut takes = job["takes"].as_array().unwrap().iter();
        takes.find(|take| take["n"] == n).unwrap().clone()
    }

    /// How often the desk has said in its log that a job went on after a restart.
    fn went_on(rig: &Rig) -> usize {
        std::fs::read_to_string(rig.path("server.log"))
            .unwrap_or_default()
            .matches("goes on from where it was")
            .count()
    }

    /// Waits until the desk has gone on with a job `times` times in all.
    async fn goes_on(rig: &Rig, times: usize) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while went_on(rig) < times {
            assert!(Instant::now() < deadline, "no job went on");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The ids ComfyUI's queue shows, running or waiting, once for each time it holds one.
    async fn comfy_queue(rig: &Rig) -> Vec<String> {
        let queue: Value = rig
            .http
            .get(format!("http://127.0.0.1:{}/queue", rig.comfy))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        ["queue_running", "queue_pending"]
            .iter()
            .flat_map(|key| queue[key].as_array().cloned().unwrap_or_default())
            .map(|entry| entry[1].as_str().unwrap().to_owned())
            .collect()
    }

    /// Makes a job, ends the desk with `signal` while ComfyUI is making it, and starts the
    /// desk again. Answers with the job's id; ComfyUI holds the job until `hold` is cleared.
    async fn ended_while_generating(rig: &mut Rig, signal: &str) -> String {
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        rig.kill_server(signal);
        id
    }

    async fn waiting_jobs_are_made_in_their_order(signal: &str) {
        let mut rig = Rig::new().await;
        rig.set("hold", "");
        let first = rig.ordered(words("一本目")).await;
        rig.reaches(&first, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        let second = rig.ordered(words("二本目")).await;
        let third = rig.ordered(words("三本目")).await;
        // their prompts are written while the first is made, and they wait behind it
        rig.reaches(&second, "queued").await;
        rig.reaches(&third, "queued").await;

        rig.kill_server(signal);
        rig.start_server().await;
        for id in [&second, &third] {
            assert_eq!(rig.job(id).await["phase"], "queued", "{id}");
        }
        rig.clear("hold");
        for id in [&first, &second, &third] {
            rig.reaches(id, "done").await;
        }
        assert_eq!(
            queued_in_order(&rig),
            [first, second, third],
            "the one under way first and once, then the queue in its order"
        );
    }

    #[tokio::test]
    async fn waiting_jobs_are_made_in_their_order_after_a_kill() {
        waiting_jobs_are_made_in_their_order(KILL).await;
    }

    #[tokio::test]
    async fn waiting_jobs_are_made_in_their_order_after_a_stop() {
        waiting_jobs_are_made_in_their_order(TERM).await;
    }

    #[tokio::test]
    async fn a_prompt_that_was_being_written_is_asked_for_again() {
        let mut rig = Rig::new().await;
        rig.set("llm_hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "writing").await;
        rig.posted("llm", "/v1/chat/completions").await;

        rig.kill_server(KILL);
        rig.start_server().await;
        let deadline = Instant::now() + Duration::from_secs(20);
        while rig.posts("llm", "/v1/chat/completions").len() < 2 {
            assert!(Instant::now() < deadline, "the LLM was not asked again");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(rig.job(&id).await["phase"], "writing");
        rig.clear("llm_hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(rig.posts("llm", "/v1/chat/completions").len(), 2);
        assert!(
            job["prompt"].as_str().unwrap().contains("猫が振り向く"),
            "{job}"
        );
        assert_eq!(queued(&rig, &id), 1);
    }

    async fn a_job_comfyui_is_making_is_followed(signal: &str) {
        let mut rig = Rig::new().await;
        let id = ended_while_generating(&mut rig, signal).await;
        let prompt = take_record(&rig, &id, 1)["prompt_id"].clone();
        rig.start_server().await;
        goes_on(&rig, 1).await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let job = rig.job(&id).await;
        assert_eq!(job["phase"], "generating", "{job}");
        assert_eq!(job["prompt_id"], prompt, "the prompt it was queued under");
        rig.clear("hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(queued(&rig, &id), 1, "not queued again");
        assert_eq!(job["video"], "video.mp4", "kept locally in state_dir");
        assert!(job["took"]["generating"].as_f64().unwrap() >= 1.5, "{job}");
    }

    #[tokio::test]
    async fn a_job_comfyui_is_making_is_followed_after_a_kill() {
        a_job_comfyui_is_making_is_followed(KILL).await;
    }

    #[tokio::test]
    async fn a_job_comfyui_is_making_is_followed_after_a_stop() {
        a_job_comfyui_is_making_is_followed(TERM).await;
    }

    #[tokio::test]
    async fn a_job_comfyui_made_while_the_desk_was_stopped_is_done_at_once() {
        let mut rig = Rig::new().await;
        let id = ended_while_generating(&mut rig, KILL).await;
        rig.clear("hold");
        rig.start_server().await;
        let started = Instant::now();
        rig.reaches(&id, "done").await;
        assert!(started.elapsed() < Duration::from_secs(3), "at once");
        assert_eq!(queued(&rig, &id), 1);
    }

    #[tokio::test]
    async fn a_job_comfyui_forgot_is_queued_again_once() {
        let mut rig = Rig::new().await;
        let id = ended_while_generating(&mut rig, KILL).await;
        let prompt = take_record(&rig, &id, 1)["prompt_id"].clone();
        rig.set("comfy_restarted", "");
        rig.clear("hold");
        rig.start_server().await;
        let job = rig.reaches(&id, "done").await;
        assert_eq!(queued(&rig, &id), 2, "once more, and only once");
        assert_eq!(job["sends"], 2);
        assert_eq!(job["prompt_id"], prompt, "under the same id");
        let sent = rig.posts("comfyui", "/prompt");
        assert_eq!(
            sent[0]["prompt"], sent[1]["prompt"],
            "the same graph, with the same seed"
        );
    }

    #[tokio::test]
    async fn a_job_comfyui_loses_twice_fails() {
        let mut rig = Rig::new().await;
        let id = ended_while_generating(&mut rig, KILL).await;
        rig.set("comfy_restarted", "");
        rig.start_server().await;
        let deadline = Instant::now() + Duration::from_secs(20);
        while queued(&rig, &id) < 2 {
            assert!(Instant::now() < deadline, "not queued again");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        rig.set("comfy_restarted", "");
        let job = rig.reaches(&id, "failed").await;
        assert_eq!(
            job["failure"],
            json!({"at": "comfyui", "message": "ComfyUI lost the job, also after it was queued again"})
        );
        assert_eq!(queued(&rig, &id), 2, "not a third time");
    }

    #[tokio::test]
    async fn a_job_queued_in_the_moment_the_desk_stopped_is_queued_once() {
        let mut rig = Rig::new().await;
        rig.set("hold", "");
        rig.set("prompt_hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        // ComfyUI has the request and has queued the job; its answer has not come
        rig.posted("comfyui", "/prompt").await;
        rig.kill_server(KILL);
        rig.clear("prompt_hold");
        rig.start_server().await;
        goes_on(&rig, 1).await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let prompt = rig.job(&id).await["prompt_id"].as_str().unwrap().to_owned();
        assert_eq!(comfy_queue(&rig).await, [prompt], "once in ComfyUI's queue");
        rig.clear("hold");
        rig.reaches(&id, "done").await;
        assert_eq!(queued(&rig, &id), 1);
    }

    #[tokio::test]
    async fn a_job_comfyui_failed_while_the_desk_was_stopped_fails_with_its_reason() {
        let mut rig = Rig::new().await;
        let id = ended_while_generating(&mut rig, KILL).await;
        rig.set("comfy_error", "");
        rig.clear("hold");
        rig.start_server().await;
        let job = rig.reaches(&id, "failed").await;
        assert_eq!(
            job["failure"],
            json!({"at": "comfyui", "message": "SamplerCustomAdvanced: CUDA out of memory"})
        );
        assert_eq!(queued(&rig, &id), 1);
    }

    #[tokio::test]
    async fn a_job_that_was_being_stopped_ends_as_cancelled() {
        let mut rig = Rig::new().await;
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        let prompt = rig.job(&id).await["prompt_id"].as_str().unwrap().to_owned();
        // ComfyUI does not answer while the job is taken out of its queue
        rig.set("comfy_stop_hold", "");
        let cancel = rig.url(&format!("/api/jobs/{id}/cancel"));
        assert_eq!(rig.http.post(cancel).send().await.unwrap().status(), 200);
        rig.posted("comfyui", "/queue").await;
        rig.kill_server(KILL);
        let kept = take_record(&rig, &id, 1);
        assert_eq!(
            (&kept["phase"], &kept["stopping"]),
            (&json!("generating"), &json!(true)),
            "{kept}"
        );
        assert!(comfy_queue(&rig).await.contains(&prompt), "still there");

        rig.start_server().await;
        rig.clear("comfy_stop_hold");
        let job = rig.reaches(&id, "cancelled").await;
        assert!(job.get("stopping").is_none(), "{job}");
        assert_eq!(
            rig.posts("comfyui", "/interrupt"),
            [json!({"prompt_id": prompt})],
            "interrupted by the desk that started again"
        );
        let deadline = Instant::now() + Duration::from_secs(10);
        while comfy_queue(&rig).await.contains(&prompt) {
            assert!(Instant::now() < deadline, "left in ComfyUI's queue");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(queued(&rig, &id), 1);
    }

    /// Makes a job with a take that was made and one ComfyUI is making, and deletes the one
    /// under way, or with `settle` settles on the other; ComfyUI does not answer while the
    /// take is taken out of its queue, and the desk is killed meanwhile. Answers with the job's
    /// id and the number of the take that was under way.
    async fn killed_while_a_take_goes(rig: &mut Rig, settle: bool) -> (String, u64) {
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "done").await;
        rig.set("hold", "");
        let second = rig.added(&id).await;
        rig.queued_for(&id, second).await;
        rig.set("comfy_stop_hold", "");
        let (status, job) = if settle {
            rig.settle(&id, "1").await
        } else {
            rig.delete_take(&id, &second.to_string()).await
        };
        assert_eq!(status, if settle { 200 } else { 202 }, "{job}");
        rig.posted("comfyui", "/queue").await;
        rig.kill_server(KILL);
        let kept = take_record(rig, &id, second);
        assert_eq!(
            (&kept["phase"], &kept["stopping"], &kept["discard"]),
            (&json!("generating"), &json!(true), &json!(true)),
            "{kept}"
        );
        (id, second)
    }

    #[tokio::test]
    async fn a_take_deleted_while_it_was_made_goes_after_a_kill_and_is_not_made_again() {
        let mut rig = Rig::new().await;
        let (id, second) = killed_while_a_take_goes(&mut rig, false).await;
        rig.start_server().await;
        rig.clear("comfy_stop_hold");
        rig.take_goes(&id, second).await;
        assert_eq!(rig.numbers(&id).await, [1]);
        assert_eq!(rig.graphs(&id, second).len(), 1, "not queued again");
        rig.clear("hold");
        assert_eq!(rig.saved(), [format!("{id}_00001_.mp4")]);
        assert_eq!(record(&rig, &id)["takes"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_settled_job_stays_settled_after_a_kill() {
        let mut rig = Rig::new().await;
        let (id, second) = killed_while_a_take_goes(&mut rig, true).await;
        let kept = record(&rig, &id);
        assert_eq!(kept["chosen"], 1, "{kept}");
        rig.start_server().await;
        let job = rig.job(&id).await;
        assert_eq!((&job["chosen"], &job["using"]), (&json!(1), &json!(1)));
        rig.clear("comfy_stop_hold");
        rig.take_goes(&id, second).await;
        assert_eq!(rig.numbers(&id).await, [1]);
        assert_eq!(rig.graphs(&id, second).len(), 1, "not queued again");
        rig.clear("hold");
        assert_eq!(rig.job(&id).await["chosen"], 1);
    }

    #[tokio::test]
    async fn a_deleted_take_that_had_ended_when_the_desk_stopped_goes_when_it_starts_again() {
        let mut rig = Rig::new().await;
        let (id, second) = killed_while_a_take_goes(&mut rig, false).await;
        // as a desk leaves it that stops after the take ended and before it went: written
        // down as ended, and still to go
        let file = rig.path(&format!("state/jobs/{id}/job.json"));
        let mut kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        let take = kept["takes"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|take| take["n"] == second)
            .unwrap();
        take["phase"] = json!("cancelled");
        take.as_object_mut().unwrap().remove("stopping");
        std::fs::write(&file, serde_json::to_vec_pretty(&kept).unwrap()).unwrap();
        rig.clear("comfy_stop_hold");
        rig.start_server().await;
        assert_eq!(rig.numbers(&id).await, [1], "gone as the desk starts");
        assert_eq!(record(&rig, &id)["takes"].as_array().unwrap().len(), 1);
        rig.clear("hold");
        assert_eq!(rig.graphs(&id, second).len(), 1, "not queued again");
    }

    #[tokio::test]
    async fn clean_comfyui_leftovers_are_cleaned_after_a_kill() {
        let mut rig = Rig::clean().await;
        rig.set("hold", "");
        let id = rig
            .ordered(words("猫が振り向く").part("first", file(png(64, 36), "a.png")))
            .await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        let prompt = rig.job(&id).await["prompt_id"].as_str().unwrap().to_owned();
        // the job is made, and the desk stops while it takes it back out of ComfyUI
        rig.set("comfy_stop_hold", "");
        rig.clear("hold");
        rig.reaches(&id, "done").await;
        rig.posted("comfyui", "/queue").await;
        rig.kill_server(KILL);
        let record = rig.path(&format!("state/jobs/{id}/job.json"));
        let kept: Value = serde_json::from_slice(&std::fs::read(&record).unwrap()).unwrap();
        assert_eq!(kept["takes"][0]["leftovers"], true, "its prompt: {kept}");
        assert_eq!(kept["pictures_left"], true, "and its pictures: {kept}");
        assert_ne!(
            rig.history(&prompt).await,
            json!({}),
            "still in the history"
        );

        rig.start_server().await;
        rig.clear("comfy_stop_hold");
        let deadline = Instant::now() + Duration::from_secs(10);
        while rig.history(&prompt).await != json!({})
            || rig.uploaded().iter().any(|(_, size)| *size >= 100)
        {
            assert!(
                Instant::now() < deadline,
                "left in ComfyUI: {:?}",
                rig.uploaded()
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let kept: Value = serde_json::from_slice(&std::fs::read(&record).unwrap()).unwrap();
            if kept.get("pictures_left").is_none() && kept["takes"][0].get("leftovers").is_none() {
                break;
            }
            assert!(Instant::now() < deadline, "still owed: {kept}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(rig.job(&id).await["phase"], "done");
    }

    #[tokio::test]
    async fn the_records_of_an_earlier_version_are_read_and_left_as_they_are() {
        let mut rig = Rig::new().await;
        rig.stop_server();
        // job.json as v0.1.17 wrote it: a job a stopped server failed, and others
        let mut written = Vec::new();
        for (n, (phase, failure)) in [
            ("failed", json!({"at": "interrupted", "message": "the server stopped while this was under way"})),
            ("failed", json!({"at": "llm", "message": "the LLM answered HTTP 500"})),
            ("cancelled", Value::Null),
            ("done", Value::Null),
        ]
        .into_iter()
        .enumerate()
        {
            let id = format!("20261125-10150{n}-1aaa");
            let video = (phase == "done").then(|| "video.mp4".to_owned());
            let dir = rig.path(&format!("state/jobs/{id}"));
            std::fs::create_dir_all(&dir).unwrap();
            if let Some(video) = &video {
                std::fs::copy(format!("{SUPPORT}/sample.mp4"), dir.join(video)).unwrap();
            }
            let job = json!({
                "id": id, "created_unix": 1_795_000_000_u64 + n as u64, "created_micros": 5,
                "instruction": "猫が振り向く", "raw": false, "seconds": 5, "shape": "wide",
                "seed": 7, "pictures": {"first": null, "last": null, "base": null, "refs": []},
                "phase": phase, "phase_since_unix": 1_795_000_090_u64, "waiting_for": [],
                "failure": failure, "prompt": "A cat turns around.", "wording": "written",
                "gist": null, "video": video,
                "took": {"writing": 9.5, "waiting": 1.0, "swapping": null, "generating": null},
                "label": "default", "prompt_id": "5b0c1f0e-2f7c-4a43-9f0e-7d1a2b3c4d5e",
                "place": n + 1, "pause": true,
                "model": {"name": "unet", "unet": "unet.safetensors", "steps": 8,
                          "sampler": "euler", "scheduler": "simple"},
                "kind": "video", "image_model": null
            });
            let text = serde_json::to_string_pretty(&job).unwrap();
            std::fs::write(dir.join("job.json"), &text).unwrap();
            written.push((id, phase, dir.join("job.json"), text));
        }
        rig.start_server().await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        for (id, phase, file, text) in &written {
            let job = rig.job(id).await;
            assert_eq!(job["phase"], *phase, "{job}");
            assert_eq!(
                &std::fs::read_to_string(file).unwrap(),
                text,
                "a start does not rewrite the job"
            );
        }
        assert_eq!(
            rig.job(&written[0].0).await["failure"]["at"],
            "interrupted",
            "read as it was"
        );
        assert!(
            rig.posts("comfyui", "/prompt").is_empty(),
            "nothing is made again"
        );
    }

    #[tokio::test]
    async fn three_kills_in_a_row_queue_the_job_once() {
        let mut rig = Rig::new().await;
        let id = ended_while_generating(&mut rig, KILL).await;
        for times in 1..=3 {
            rig.start_server().await;
            goes_on(&rig, times).await;
            tokio::time::sleep(Duration::from_millis(300)).await;
            if times < 3 {
                rig.kill_server(KILL);
            }
        }
        rig.clear("hold");
        rig.reaches(&id, "done").await;
        assert_eq!(queued(&rig, &id), 1);
    }

    #[tokio::test]
    async fn a_prompt_being_written_for_three_takes_is_asked_for_once_more_after_a_kill() {
        let mut rig = Rig::new().await;
        rig.set("llm_hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "writing").await;
        rig.posted("llm", "/v1/chat/completions").await;
        let second = rig.added(&id).await;
        let third = rig.added(&id).await;
        rig.kill_server(KILL);
        let kept = record(&rig, &id);
        let phases: Vec<&Value> = kept["takes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|take| &take["phase"])
            .collect();
        assert_eq!(phases, [&json!("writing"); 3], "{kept}");

        rig.start_server().await;
        let deadline = Instant::now() + Duration::from_secs(20);
        while rig.written_for() < 2 {
            assert!(Instant::now() < deadline, "the LLM was not asked again");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        rig.clear("llm_hold");
        for n in [1, second, third] {
            rig.take_reaches(&id, n, "done").await;
            assert_eq!(rig.graphs(&id, n).len(), 1, "take {n} is made once");
        }
        assert_eq!(rig.written_for(), 2, "once more, for all three");
    }

    #[tokio::test]
    async fn four_takes_are_made_once_each_after_a_kill() {
        let mut rig = Rig::new().await;
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        let mut takes = vec![1];
        for _ in 0..3 {
            takes.push(rig.added(&id).await);
        }
        for n in &takes[1..] {
            rig.take_reaches(&id, *n, "queued").await;
        }
        rig.kill_server(KILL);
        rig.start_server().await;
        goes_on(&rig, 1).await;
        rig.clear("hold");
        for n in &takes {
            rig.take_reaches(&id, *n, "done").await;
        }
        for n in &takes {
            assert_eq!(rig.graphs(&id, *n).len(), 1, "take {n} is queued once");
        }
        let order: Vec<String> = queued_in_order(&rig);
        let stems: Vec<String> = takes.iter().map(|n| takes::stem(&id, *n)).collect();
        assert_eq!(
            order, stems,
            "the one under way first, then the others in their order"
        );
    }

    #[tokio::test]
    async fn a_take_that_was_added_and_a_take_that_was_chosen_are_kept_through_a_kill() {
        let mut rig = Rig::new().await;
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "done").await;
        rig.set("hold", "");
        let (status, job) = rig.add_take(&id, Some(99)).await;
        assert_eq!(status, 201, "{job}");
        rig.kill_server(KILL);
        rig.start_server().await;
        let take = rig.take(&id, 2).await;
        assert_eq!(
            (&take["seed"], &take["n"]),
            (&json!(99), &json!(2)),
            "{take}"
        );
        rig.clear("hold");
        rig.take_reaches(&id, 2, "done").await;
        assert_eq!(rig.graphs(&id, 2).len(), 1);

        let (status, _) = rig.choose(&id, json!(2)).await;
        assert_eq!(status, 200);
        rig.kill_server(KILL);
        rig.start_server().await;
        let job = rig.job(&id).await;
        assert_eq!(
            (&job["chosen"], &job["using"]),
            (&json!(2), &json!(2)),
            "{job}"
        );
    }

    #[tokio::test]
    async fn the_records_of_an_earlier_version_are_all_read_after_kills_in_the_middle() {
        let mut rig = Rig::new().await;
        rig.stop_server();
        let study = "20261125-090000-1aaa";
        let labels = json!({"labels": [
            {"id": "default", "name": "未分類", "r18": false},
            {"id": study, "name": "study", "r18": false},
        ]});
        std::fs::create_dir_all(rig.path("state")).unwrap();
        std::fs::write(rig.path("state/labels.json"), labels.to_string()).unwrap();
        let written = earlier_records(&rig, study);
        // a kill while a record was written: the new one did not take its place
        std::fs::write(
            written[0].3.join("job.json.tmp"),
            "{\"id\": \"20261125-1015",
        )
        .unwrap();

        // killed as it starts, and again while it works on what was left under way
        rig.set("hold", "");
        rig.start_server().await;
        rig.kill_server(KILL);
        rig.start_server().await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        rig.kill_server(KILL);
        rig.clear("hold");
        rig.start_server().await;

        let (jobs, _) = rig.order_of(study).await;
        let ids =
            |at: &[usize]| -> Vec<String> { at.iter().map(|n| written[*n].0.clone()).collect() };
        assert_eq!(jobs, ids(&[1, 2, 0, 3, 4, 5, 6]), "the label's order");
        for (id, label, phase, dir, text, failure) in &written {
            let unfinished = ["queued", "writing", "waiting"].contains(phase);
            let job = if unfinished {
                rig.reaches(id, "done").await
            } else {
                rig.job(id).await
            };
            assert_eq!(&job["label"], label, "{job}");
            assert_eq!(job["takes"].as_array().unwrap().len(), 1, "{job}");
            if !unfinished {
                assert_eq!(&job["phase"], phase, "{job}");
                assert_eq!(&job["failure"], failure, "{job}");
                assert_eq!(
                    &std::fs::read_to_string(dir.join("job.json")).unwrap(),
                    text,
                    "a finished job is left as it was written"
                );
            }
            if job["phase"] == "done" {
                let (status, video) = rig.bytes(&format!("/api/jobs/{id}/video")).await;
                assert_eq!(status, 200, "{id}");
                assert!(video.len() > 1000, "{id}");
            }
        }
        let (_, videos) = rig.order_of(study).await;
        assert_eq!(
            videos,
            ids(&[1, 2, 0, 6]),
            "the videos it joins, the one made since among them"
        );
        assert_eq!(listed_ids(&rig, None).await.len(), 2 + 7, "nothing is lost");
        for n in [6, 7, 8] {
            assert_eq!(
                queued(&rig, &written[n].0),
                1,
                "{} is made once",
                written[n].0
            );
        }
    }

    /// Writes the records of two jobs as v0.1.43 wrote them, with the files they made, and
    /// answers with each one's id, record and text: a video of two takes, made with 本体 B at
    /// -6 dB, and a still of 画像 Q.
    fn records_before_takes_had_models(rig: &Rig) -> Vec<(&'static str, Value, String)> {
        let b = json!({"name": "本体 B", "unet": "model-b.safetensors", "steps": 20,
                       "sampler": "lcm", "scheduler": "beta", "volume_db": -6});
        let q = json!({"name": "画像 Q", "family": "qwen-image-2.1", "unet": "image-q.safetensors",
                       "text_encoder": "image-q-te.safetensors", "vae": "image-q-vae.safetensors",
                       "sampler": "euler", "steps": null, "scheduler": null,
                       "sigmas": [1.0, 0.9, 0.5, 0.0], "megapixels": 2.0,
                       "pixel_head": "head.safetensors"});
        let (video, still) = ("20261127-091500-1aaa", "20261127-091600-2bbb");
        let take = |n: u64, phase: &str, file: Option<String>| {
            json!({"n": n, "asked_micros": 1_795_000_000_000_000_u64 + n, "seed": 6 + n,
                   "phase": phase, "phase_since_unix": 1_795_000_090_u64, "waiting_for": [],
                   "failure": (phase == "failed").then(|| json!({"at": "comfyui", "message": "it broke"})),
                   "video": file,
                   "took": {"writing": 9.5, "waiting": 1.0, "swapping": null, "generating": 30.0},
                   "prompt_id": format!("5b0c1f0e-2f7c-4a43-9f0e-7d1a2b3c4d{n:02}"), "sends": 1})
        };
        let written = |id: &str, kind: &str, takes: Vec<Value>| {
            json!({"id": id, "created_unix": 1_795_000_000_u64,
                   "created_micros": 1_795_000_000_000_000_u64, "instruction": "猫が振り向く",
                   "raw": false, "seconds": if kind == "video" { 5 } else { 0 }, "shape": "wide",
                   "pictures": {"first": null, "last": null, "base": null, "refs": []},
                   "prompt": "A cat turns around.", "wording": "given", "gist": null,
                   "label": "default", "place": if kind == "video" { 1 } else { 2 },
                   "model": if kind == "video" { b.clone() } else { Value::Null },
                   "kind": kind,
                   "image_model": if kind == "video" { Value::Null } else { q.clone() },
                   "takes": takes, "chosen": null, "last_take": 2})
        };
        let records = [
            (
                video,
                written(
                    video,
                    "video",
                    vec![
                        take(1, "done", Some("video.mp4".into())),
                        take(2, "failed", None),
                    ],
                ),
            ),
            (
                still,
                written(
                    still,
                    "still",
                    vec![take(1, "done", Some("still.png".into()))],
                ),
            ),
        ];
        records
            .into_iter()
            .map(|(id, job)| {
                let dir = rig.path(&format!("state/jobs/{id}"));
                std::fs::create_dir_all(&dir).unwrap();
                if id == video {
                    std::fs::copy(format!("{SUPPORT}/sample.mp4"), dir.join("video.mp4")).unwrap();
                } else {
                    std::fs::write(dir.join("still.png"), png(64, 36)).unwrap();
                }
                let text = serde_json::to_string_pretty(&job).unwrap();
                std::fs::write(dir.join("job.json"), &text).unwrap();
                (id, job, text)
            })
            .collect()
    }

    #[tokio::test]
    async fn the_records_of_the_version_before_takes_had_models_are_read_and_written_back_as_they_were()
     {
        let mut rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        rig.stop_server();
        let records = records_before_takes_had_models(&rig);
        rig.start_server().await;

        // read as they were, each take made with its job's model
        for (id, job, text) in &records {
            let shown = rig.job(id).await;
            for take in shown["takes"].as_array().unwrap() {
                assert_eq!(
                    (&take["model"], &take["image_model"]),
                    (&job["model"], &job["image_model"])
                );
            }
            assert_eq!(
                (&shown["model"], &shown["image_model"]),
                (&job["model"], &job["image_model"])
            );
            let kept = std::fs::read_to_string(rig.path(&format!("state/jobs/{id}/job.json")));
            assert_eq!(&kept.unwrap(), text, "left as it was written");
        }
        // written back when a take is added: with the job's model, and the rest as it was
        let video = records[0].0;
        rig.added(video).await;
        rig.take_reaches(video, 3, "done").await;
        let graph = &rig.graphs(video, 3)[0];
        assert_eq!(
            (takes::unet_of(graph), takes::volume_of(graph)),
            ("model-b.safetensors".into(), -6)
        );
        let kept = record(&rig, video);
        let earlier = &records[0].1;
        for (key, value) in earlier.as_object().unwrap() {
            match key.as_str() {
                "last_take" => assert_eq!(kept[key], 3),
                "takes" => {
                    let takes = kept[key].as_array().unwrap();
                    assert_eq!(
                        takes[..2],
                        value.as_array().unwrap()[..],
                        "the two as they were"
                    );
                    assert!(takes[2].get("model").is_none(), "the job's: {}", takes[2]);
                }
                _ => assert_eq!(&kept[key], value, "{key}"),
            }
        }
    }

    /// One of the records [`earlier_records`] writes: its job's id, label and phase, the
    /// directory it lies in, the record as it was written, and its failure.
    type Earlier = (String, &'static str, &'static str, PathBuf, String, Value);

    /// Writes the records of jobs as v0.1.19 wrote them, under `study` and the default label:
    /// done, failed at the LLM and at ComfyUI, stopped, waiting, being written and waiting.
    fn earlier_records(rig: &Rig, study: &'static str) -> Vec<Earlier> {
        let mut written = Vec::new();
        for (n, (label, phase, place, prompt, failure)) in [
            (study, "done", 3, true, Value::Null),
            (study, "done", 1, true, Value::Null),
            (study, "done", 2, true, Value::Null),
            (
                study,
                "failed",
                4,
                false,
                json!({"at": "llm", "message": "the LLM answered HTTP 500"}),
            ),
            (
                study,
                "failed",
                5,
                true,
                json!({"at": "comfyui", "message": "it broke"}),
            ),
            (study, "cancelled", 6, false, Value::Null),
            (study, "queued", 7, false, Value::Null),
            ("default", "writing", 1, false, Value::Null),
            ("default", "waiting", 2, true, Value::Null),
        ]
        .into_iter()
        .enumerate()
        {
            let id = format!("20261125-10150{n}-1aaa");
            let video = (phase == "done").then(|| "video.mp4".to_owned());
            let dir = rig.path(&format!("state/jobs/{id}"));
            std::fs::create_dir_all(&dir).unwrap();
            if let Some(video) = &video {
                std::fs::copy(format!("{SUPPORT}/sample.mp4"), dir.join(video)).unwrap();
            }
            let job = json!({
                "id": id, "created_unix": 1_795_000_000_u64 + n as u64,
                "created_micros": 1_795_000_000_000_000_u64 + n as u64 * 1_000_000,
                "instruction": "猫が振り向く", "raw": false, "seconds": 5, "shape": "wide",
                "seed": 7 + n, "pictures": {"first": null, "last": null, "base": null, "refs": []},
                "phase": phase, "phase_since_unix": 1_795_000_090_u64, "waiting_for": [],
                "failure": failure, "prompt": prompt.then_some("A cat turns around."),
                "wording": "written", "gist": null, "video": video,
                "took": {"writing": 9.5, "waiting": null, "swapping": null, "generating": null},
                "label": label, "prompt_id": (phase == "done").then_some("5b0c1f0e-2f7c-4a43-9f0e-7d1a2b3c4d5e"),
                "place": place, "sends": u32::from(phase == "done"),
                "model": {"name": "unet", "unet": "unet.safetensors", "steps": 8,
                          "sampler": "euler", "scheduler": "simple"},
                "kind": "video", "image_model": null
            });
            let text = serde_json::to_string_pretty(&job).unwrap();
            std::fs::write(dir.join("job.json"), &text).unwrap();
            written.push((id, label, phase, dir, text, failure_of(&job)));
        }
        written
    }

    /// What a record says of a failure.
    fn failure_of(job: &Value) -> Value {
        job["failure"].clone()
    }

    /// The ids of the jobs a list shows.
    async fn listed_ids(rig: &Rig, label: Option<&str>) -> Vec<String> {
        match label {
            Some(label) => rig.order_of(label).await.0,
            None => rig.listed(None).await,
        }
    }
}

/// Prompts that reach ComfyUI by other means than the desk: from ComfyUI's own page, from a
/// script of the same tenant, or from a second desk.
mod renamed {
    use super::*;

    /// `settings` with the video model 本体 A called 本体 A2, and the image model 画像 A
    /// called 画像 A2: each said to have been called by its name before, when `formerly`.
    fn renamed(settings: &str, formerly: bool) -> String {
        let named = |before: &str| {
            let said = format!("      formerly: [{before}]\n");
            format!(
                "    - name: {before}2\n{}",
                if formerly { &said } else { "" }
            )
        };
        settings
            .replace("    - name: 本体 A\n", &named("本体 A"))
            .replace("    - name: 画像 A\n", &named("画像 A"))
    }

    /// The record of job `id`, as it lies on the disk outside the zone.
    fn kept(rig: &Rig, id: &str) -> String {
        std::fs::read_to_string(rig.path(&format!("state/jobs/{id}/job.json"))).unwrap()
    }

    /// The lines of the desk's log that say how many records of a model were renamed.
    fn renamings(rig: &Rig) -> Vec<String> {
        rig.logged("is called by its new name")
    }

    /// Makes a video of 本体 A with takes added of 本体 B and of 本体 A, a video of 本体 B
    /// alone, a still of 画像 A, and a video of 本体 A under a second label: their ids.
    async fn four_jobs(rig: &Rig) -> [String; 4] {
        let both = rig
            .ordered(with_model("二つのモデルの動画", "本体 A"))
            .await;
        rig.reaches(&both, "done").await;
        let path = format!("/api/jobs/{both}/takes");
        for (n, model) in [(2, "本体 B"), (3, "本体 A")] {
            let (status, job) = rig
                .send(reqwest::Method::POST, &path, json!({"model": model}))
                .await;
            assert_eq!(status, 201, "{job}");
            rig.take_reaches(&both, n, "done").await;
        }
        let other = rig.ordered(with_model("別のモデルの動画", "本体 B")).await;
        let still = rig
            .ordered(with_model("一枚の絵", "画像 A").text("kind", "still"))
            .await;
        let extra = rig.label("別棚").await;
        let second = rig
            .ordered(with_model("別の棚の動画", "本体 A").text("label", extra))
            .await;
        for id in [&other, &still, &second] {
            rig.reaches(id, "done").await;
        }
        [both, other, still, second]
    }

    /// The names of the models job `job` and each of its takes are made with: `key` names
    /// `model` or `image_model`.
    fn names(job: &Value, key: &str) -> Vec<Value> {
        let takes = job["takes"].as_array().unwrap().iter();
        let mut names = vec![job[key]["name"].clone()];
        names.extend(takes.map(|take| take[key]["name"].clone()));
        names
    }

    #[tokio::test]
    async fn jobs_and_takes_of_a_model_called_by_a_new_name_are_of_that_model() {
        let mut rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let settings = std::fs::read_to_string(rig.path("desk.yaml")).unwrap();
        let [both, other, still, second] = four_jobs(&rig).await;
        let second_before = rig.job(&second).await;
        rig.stop_server();
        let written: Vec<String> = [&both, &other, &still].map(|id| kept(&rig, id)).into();

        std::fs::write(rig.path("desk.yaml"), renamed(&settings, true)).unwrap();
        rig.start_server().await;
        // the records of the names before are of the names now, and nothing else changed
        let now = |text: &str| {
            text.replace("\"本体 A\"", "\"本体 A2\"")
                .replace("\"画像 A\"", "\"画像 A2\"")
        };
        for (id, text) in [&both, &other, &still].iter().zip(&written) {
            assert_eq!(kept(&rig, id), now(text), "{id}");
        }
        assert_ne!(kept(&rig, &both), written[0], "renamed");
        assert_eq!(kept(&rig, &other), written[1], "of 本体 B alone: as it was");
        let job = rig.job(&both).await;
        assert_eq!(
            names(&job, "model"),
            ["本体 A2", "本体 A2", "本体 B", "本体 A2"]
        );
        assert_eq!(job["model"]["steps"], 8, "the rest as it was");
        let pictured = rig.job(&still).await;
        assert_eq!(names(&pictured, "image_model"), ["画像 A2", "画像 A2"]);
        let second_now = rig.job(&second).await;
        assert_eq!(names(&second_now, "model"), ["本体 A2", "本体 A2"]);
        assert_eq!(
            second_now["takes"][0]["video"],
            second_before["takes"][0]["video"]
        );
        // said once for each name, with how many records of jobs and of takes it was in (a
        // job's first take is written down with the job's model)
        let said = renamings(&rig);
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(
            said.iter()
                .any(|line| line.contains("before=本体 A now=本体 A2 jobs=2 takes=1")),
            "{said:?}"
        );
        assert!(
            said.iter()
                .any(|line| line.contains("before=画像 A now=画像 A2 jobs=1 takes=0")),
            "{said:?}"
        );
        let (_, info) = rig.get("/api/info").await;
        assert_eq!(info["models"][0]["name"], "本体 A2");
        assert_eq!(info["image_models"][0]["name"], "画像 A2");
        assert!(
            info["models"][0].get("formerly").is_none(),
            "names now only"
        );
        assert!(info["image_models"][0].get("formerly").is_none());

        // an order and a take that name a model by its name before are made with it, and
        // written down under its name now
        let late = rig.ordered(with_model("前の名前の動画", "本体 A")).await;
        let job = rig.reaches(&late, "done").await;
        assert_eq!(job["model"]["name"], "本体 A2");
        assert_eq!(takes::unet_of(&rig.graph()), "model-a.safetensors");
        let path = format!("/api/jobs/{other}/takes");
        let (status, job) = rig
            .send(reqwest::Method::POST, &path, json!({"models": ["本体 A"]}))
            .await;
        assert_eq!(status, 201, "{job}");
        assert_eq!(job["takes"][1]["model"]["name"], "本体 A2");
        assert_eq!(job["takes"][1]["model"]["unet"], "model-a.safetensors");
        let pictured = rig
            .ordered(with_model("前の名前の絵", "画像 A").text("kind", "still"))
            .await;
        let pictured = rig.reaches(&pictured, "done").await;
        assert_eq!(pictured["image_model"]["name"], "画像 A2");
        rig.take_reaches(&other, 2, "done").await;

        // started again, nothing more is renamed; nor once the names before are left out
        let written: Vec<String> = [&both, &other, &still].map(|id| kept(&rig, id)).into();
        for formerly in [true, false] {
            rig.stop_server();
            std::fs::write(rig.path("desk.yaml"), renamed(&settings, formerly)).unwrap();
            rig.start_server().await;
            for (id, text) in [&both, &other, &still].iter().zip(&written) {
                assert_eq!(&kept(&rig, id), text, "{id}, formerly: {formerly}");
            }
            assert_eq!(renamings(&rig).len(), 2, "formerly: {formerly}");
            let names = names(&rig.job(&second).await, "model");
            assert_eq!(names, ["本体 A2", "本体 A2"], "formerly: {formerly}");
        }
    }

    #[tokio::test]
    async fn a_job_comfyui_was_making_goes_on_under_the_new_name() {
        let mut rig = Rig::two().await;
        let settings = std::fs::read_to_string(rig.path("desk.yaml")).unwrap();
        rig.set("hold", "");
        let id = rig.ordered(with_model("途中の動画", "本体 A")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        rig.kill_server(KILL);
        std::fs::write(rig.path("desk.yaml"), renamed(&settings, true)).unwrap();
        rig.start_server().await;
        let job = rig.job(&id).await;
        assert_eq!(job["model"]["name"], "本体 A2", "{job}");
        rig.clear("hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["takes"][0]["model"]["name"], "本体 A2");
        assert_eq!(
            rig.posts("comfyui", "/prompt").len(),
            1,
            "followed, not queued again"
        );
    }
}

mod others {
    use super::*;

    /// A second desk on the same stand-ins, with a state directory of its own.
    struct Twin {
        server: Child,
        port: u16,
    }

    impl Drop for Twin {
        fn drop(&mut self) {
            let _ = self.server.kill();
            let _ = self.server.wait();
        }
    }

    impl Rig {
        /// Starts a second desk with the same settings, beside the first one.
        async fn twin(&self) -> Twin {
            let log = self.path("twin.log");
            for _ in 0..TRIES {
                let port = free_port();
                let output = std::fs::File::create(&log).unwrap();
                let mut server = Command::new(env!("CARGO_BIN_EXE_video-desk"))
                    .arg(self.path("desk.yaml"))
                    .arg("--state")
                    .arg(self.path("twin-state"))
                    .env("PORT", port.to_string())
                    .env("LOG_LEVEL", "info")
                    .env("DESK_TEMPO", tempo().to_string())
                    .stdout(output)
                    .spawn()
                    .unwrap();
                let deadline = Instant::now() + Duration::from_secs(20);
                loop {
                    let said = std::fs::read_to_string(&log).unwrap_or_default();
                    if said.contains("server listening") {
                        return Twin { server, port };
                    }
                    if server.try_wait().unwrap().is_some() {
                        break;
                    }
                    assert!(Instant::now() < deadline, "the second desk did not come up");
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            }
            panic!("the second desk did not start");
        }

        /// Talks to the desk on `port` from now on. Answers with the one it talked to before.
        fn talk_to(&mut self, port: u16) -> u16 {
            std::mem::replace(&mut self.port, port)
        }

        /// Has ComfyUI let go of its models, as another program would before it queues a
        /// prompt with a model of its own, and waits until it has.
        async fn let_go_elsewhere(&self) {
            let base = format!("http://127.0.0.1:{}", self.comfy);
            let asked = self
                .http
                .post(format!("{base}/free"))
                .json(&json!({"unload_models": true, "free_memory": true}))
                .send()
                .await
                .unwrap();
            assert_eq!(asked.status(), 200, "ComfyUI was asked to let go");
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let stats: Value = self
                    .http
                    .get(format!("{base}/system_stats"))
                    .send()
                    .await
                    .unwrap()
                    .json()
                    .await
                    .unwrap();
                if stats["devices"][0]["vram_free"] == json!(15_u64 << 30) {
                    return;
                }
                assert!(Instant::now() < deadline, "ComfyUI did not let go: {stats}");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }

        /// The ids of the entries of ComfyUI's history, the newest last.
        async fn history_ids(&self) -> Vec<String> {
            let history: Value = self
                .http
                .get(format!("http://127.0.0.1:{}/history", self.comfy))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            let mut entries: Vec<(u64, String)> = history
                .as_object()
                .unwrap()
                .iter()
                .map(|(id, entry)| (entry["prompt"][0].as_u64().unwrap(), id.clone()))
                .collect();
            entries.sort();
            entries.into_iter().map(|(_, id)| id).collect()
        }

        /// Waits until job `id` waits for the prompts of others in ComfyUI's queue, and
        /// answers with it.
        async fn waits_for_comfyui(&self, id: &str) -> Value {
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                let job = self.job(id).await;
                if job["waiting_for"] == json!(["ComfyUI"]) {
                    return job;
                }
                assert!(
                    Instant::now() < deadline,
                    "the job does not wait for ComfyUI: {job}"
                );
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }

    const A: &str = "model-a.safetensors";
    const B: &str = "model-b.safetensors";

    #[tokio::test]
    async fn a_prompt_of_others_between_two_jobs_has_comfyui_let_go_first() {
        let rig = Rig::two().await;
        // the tenant keeps the GPU: the switch does not empty ComfyUI in between
        rig.set("owner", "video");
        let id = rig.ordered(with_model("一本目", "本体 A")).await;
        rig.reaches(&id, "done").await;
        // a script of the tenant makes a video with the other model, as the desk would
        rig.let_go_elsewhere().await;
        rig.elsewhere(B).await;
        let id = rig.ordered(with_model("二本目", "本体 A")).await;
        let job = rig.reaches(&id, "done").await;
        assert_eq!(
            rig.swaps(),
            ["free", A, "free", B, "free", A],
            "the other prompt is on top of ComfyUI's history"
        );
        assert_eq!(rig.most_held(), "1", "never two models at once");
        assert_eq!(
            job["took"]["swapping"],
            Value::Null,
            "the model of the other prompt is not known"
        );
        // nobody else since
        let id = rig.ordered(with_model("三本目", "本体 A")).await;
        rig.reaches(&id, "done").await;
        assert_eq!(rig.swaps(), ["free", A, "free", B, "free", A, A]);
    }

    #[tokio::test]
    async fn the_takes_of_a_job_follow_each_other_without_letting_go() {
        let rig = Rig::two().await;
        // the tenant keeps the GPU: the desk does not give it back between the takes
        rig.set("owner", "video");
        rig.set("hold", "");
        let id = rig.ordered(with_model("猫が振り向く", "本体 A")).await;
        rig.reaches(&id, "generating").await;
        let second = rig.added(&id).await;
        let third = rig.added(&id).await;
        rig.clear("hold");
        rig.take_reaches(&id, third, "done").await;
        rig.take_reaches(&id, second, "done").await;
        assert_eq!(
            rig.swaps(),
            ["free", A, A, A],
            "its own prompts are the desk's"
        );
        // the newest take is deleted: its entry stays on top of ComfyUI's history
        let (status, _) = rig.delete_take(&id, &third.to_string()).await;
        assert_eq!(status, 204);
        let fourth = rig.added(&id).await;
        rig.take_reaches(&id, fourth, "done").await;
        assert_eq!(rig.swaps(), ["free", A, A, A, A]);
        assert_eq!(rig.most_held(), "1");
    }

    #[tokio::test]
    async fn takes_that_are_stopped_one_after_the_other_are_the_desks_own_while_they_leave() {
        let rig = Rig::two().await;
        rig.set("owner", "video");
        rig.set("hold", "");
        let id = rig.ordered(with_model("猫が振り向く", "本体 A")).await;
        rig.reaches(&id, "generating").await;
        let second = rig.added(&id).await;
        let third = rig.added(&id).await;
        // the first take is stopped while ComfyUI makes it, the second once it is queued: the
        // first may have left by the time the third is queued, and the second not
        let (status, _) = rig.cancel_take(&id, "1").await;
        assert_eq!(status, 200);
        let deadline = Instant::now() + Duration::from_secs(30);
        while rig.posts("comfyui", "/prompt").len() < 2 {
            assert!(Instant::now() < deadline, "the second take was not queued");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let (status, _) = rig.cancel_take(&id, &second.to_string()).await;
        assert_eq!(status, 200);
        rig.take_reaches(&id, third, "generating").await;
        rig.clear("hold");
        rig.take_reaches(&id, third, "done").await;
        assert_eq!(
            rig.swaps(),
            ["free", A, A, A],
            "nothing of others came in between"
        );
        assert_eq!(rig.most_held(), "1");
    }

    #[tokio::test]
    async fn clean_comfyui_taking_entries_out_of_history_has_comfyui_let_go_no_more_than_once() {
        let rig = Rig::set_up(Setup {
            offer: Offer::Two,
            clean_comfyui: true,
            ..Setup::default()
        })
        .await;
        let id = rig.ordered(with_model("一本目", "本体 A")).await;
        rig.reaches(&id, "done").await;
        rig.let_go_elsewhere().await;
        let other = rig.elsewhere(B).await;
        for words in ["二本目", "三本目", "四本目"] {
            let order = with_model(words, "本体 A");
            let id = rig.ordered(order).await;
            rig.reaches(&id, "done").await;
        }
        assert_eq!(
            rig.swaps(),
            ["free", A, "free", B, "free", A, A, A],
            "the other prompt is on top again once the desk took its own out"
        );
        let deadline = Instant::now() + Duration::from_secs(10);
        while rig.history_ids().await.last() != Some(&other) {
            assert!(Instant::now() < deadline, "{:?}", rig.history_ids().await);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(rig.most_held(), "1");
    }

    #[tokio::test]
    async fn prompts_of_others_in_comfyuis_queue_are_waited_for() {
        let rig = Rig::two().await;
        rig.set("owner", "video");
        let id = rig.ordered(with_model("一本目", "本体 A")).await;
        rig.reaches(&id, "done").await;
        rig.let_go_elsewhere().await;
        rig.set("hold", "");
        rig.elsewhere(B).await;
        let id = rig.ordered(with_model("二本目", "本体 A")).await;
        let job = rig.waits_for_comfyui(&id).await;
        assert_eq!(job["phase"], "waiting");
        // ComfyUI would let go before the other prompt ends, and load it beside the next one
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert_eq!(
            rig.swaps(),
            ["free", A, "free", B],
            "nothing is asked of ComfyUI meanwhile"
        );
        rig.clear("hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(rig.swaps(), ["free", A, "free", B, "free", A]);
        assert_eq!(job["waiting_for"], json!([]));
        assert_eq!(rig.most_held(), "1");
    }

    #[tokio::test]
    async fn a_take_stopped_while_it_waits_for_others_leaves_the_model_not_known() {
        // the GPU is handed over for the first take: ComfyUI was emptied then
        let rig = Rig::two().await;
        rig.set("hold", "");
        let other = rig.elsewhere(B).await;
        let order = with_model("A cat turns its head.", "本体 A").text("raw", "true");
        let stopped = rig.ordered(order).await;
        rig.waits_for_comfyui(&stopped).await;
        // the next take waits for its prompt meanwhile, so the GPU is kept
        rig.set("llm_hold", "");
        let next = rig.ordered(with_model("二本目", "本体 A")).await;
        rig.reaches(&next, "writing").await;
        let cancel = rig.url(&format!("/api/jobs/{stopped}/cancel"));
        assert_eq!(rig.http.post(cancel).send().await.unwrap().status(), 200);
        rig.reaches(&stopped, "cancelled").await;
        // the other prompt ends, and its model is in ComfyUI when the next take comes
        rig.clear("hold");
        let deadline = Instant::now() + Duration::from_secs(30);
        while rig.history_ids().await.last() != Some(&other) {
            assert!(Instant::now() < deadline, "the other prompt did not end");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        rig.clear("llm_hold");
        rig.reaches(&next, "done").await;
        assert_eq!(rig.swaps(), [B, "free", A]);
    }

    #[tokio::test]
    async fn a_prompt_of_others_that_was_waited_for_counts_when_its_entry_is_gone() {
        let rig = Rig::two().await;
        rig.set("owner", "video");
        let id = rig.ordered(with_model("一本目", "本体 A")).await;
        rig.reaches(&id, "done").await;
        rig.let_go_elsewhere().await;
        rig.set("hold", "");
        let other = rig.elsewhere(B).await;
        let id = rig.ordered(with_model("二本目", "本体 A")).await;
        rig.waits_for_comfyui(&id).await;
        // the other program takes its entry out as soon as its prompt has ended, as a desk
        // with clean_comfyui does: the desk's own entry is on top again
        rig.clear("hold");
        let gone = rig
            .http
            .post(format!("http://127.0.0.1:{}/history", rig.comfy))
            .json(&json!({"delete": [other]}))
            .send()
            .await
            .unwrap();
        assert_eq!(gone.status(), 200);
        rig.reaches(&id, "done").await;
        assert_eq!(rig.swaps(), ["free", A, "free", B, "free", A]);
        assert_eq!(rig.most_held(), "1");
    }

    #[tokio::test]
    async fn a_prompt_of_others_that_ends_while_the_desk_looks_is_seen() {
        let rig = Rig::two().await;
        rig.set("owner", "video");
        let id = rig.ordered(with_model("一本目", "本体 A")).await;
        rig.reaches(&id, "done").await;
        rig.let_go_elsewhere().await;
        rig.set("hold", "");
        rig.elsewhere(B).await;
        // the other prompt ends between the two things the desk reads
        rig.set("end_after_history", "");
        let id = rig.ordered(with_model("二本目", "本体 A")).await;
        rig.reaches(&id, "done").await;
        assert_eq!(rig.swaps(), ["free", A, "free", B, "free", A]);
        assert_eq!(rig.most_held(), "1");
    }

    #[tokio::test]
    async fn a_prompt_of_others_that_comes_while_comfyui_lets_go_is_seen() {
        let rig = Rig::two().await;
        rig.set("owner", "video");
        let id = rig.ordered(with_model("一本目", "本体 A")).await;
        rig.reaches(&id, "done").await;
        // a script of the tenant gets its prompt in as soon as ComfyUI has let go for the desk
        rig.set("others_after_free", "model-c.safetensors");
        let id = rig.ordered(with_model("二本目", "本体 B")).await;
        rig.reaches(&id, "done").await;
        assert!(!rig.path("others_after_free").exists(), "the script came");
        assert_eq!(rig.most_held(), "1", "never two models at once");
    }

    #[tokio::test]
    async fn two_desks_on_one_comfyui_tell_each_others_prompts() {
        let mut rig = Rig::two().await;
        // the tenant has the GPU: neither desk borrows it, so neither gives it back
        rig.set("owner", "video");
        let twin = rig.twin().await;
        let first = rig.port;
        let id = rig.ordered(with_model("一本目", "本体 A")).await;
        rig.reaches(&id, "done").await;
        rig.talk_to(twin.port);
        let id = rig.ordered(with_model("二本目", "本体 B")).await;
        rig.reaches(&id, "done").await;
        rig.talk_to(first);
        let id = rig.ordered(with_model("三本目", "本体 A")).await;
        rig.reaches(&id, "done").await;
        assert_eq!(
            rig.swaps(),
            ["free", A, "free", B, "free", A],
            "each desk starts knowing nothing, and finds the other's prompt on top"
        );
        // the first desk's prompt is in ComfyUI's queue when the second one comes
        rig.set("hold", "");
        let id = rig.ordered(with_model("四本目", "本体 A")).await;
        rig.reaches(&id, "generating").await;
        rig.talk_to(twin.port);
        let other = rig.ordered(with_model("五本目", "本体 B")).await;
        rig.waits_for_comfyui(&other).await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert_eq!(rig.swaps(), ["free", A, "free", B, "free", A, A]);
        rig.clear("hold");
        rig.reaches(&other, "done").await;
        rig.talk_to(first);
        rig.reaches(&id, "done").await;
        assert_eq!(rig.swaps(), ["free", A, "free", B, "free", A, A, "free", B]);
        assert_eq!(rig.most_held(), "1", "never two models at once");
    }

    #[tokio::test]
    async fn a_history_that_was_cleared_has_comfyui_let_go_first() {
        let rig = Rig::two().await;
        rig.set("owner", "video");
        let id = rig.ordered(with_model("一本目", "本体 A")).await;
        rig.reaches(&id, "done").await;
        let cleared = rig
            .http
            .post(format!("http://127.0.0.1:{}/history", rig.comfy))
            .json(&json!({"clear": true}))
            .send()
            .await
            .unwrap();
        assert_eq!(cleared.status(), 200);
        let id = rig.ordered(with_model("二本目", "本体 A")).await;
        rig.reaches(&id, "done").await;
        assert_eq!(
            rig.swaps(),
            ["free", A, "free", A],
            "what ComfyUI ran meanwhile is not known"
        );
    }
}

/// The answers the page reads, as the page's tests keep them in `client/src/testing/samples`:
/// their stand-in for the desk answers with copies of them. Each test here takes the real desk
/// through a scenario, puts to fixed values what changes from run to run, and compares what
/// the desk answered with the samples. `SAMPLES=write` writes them anew.
mod holding {
    use super::*;
    use reqwest::Method;

    /// Holds the queue for `by`, as long as `minutes` says (`Value::Null` until it is lifted;
    /// left out for the 30 minutes of a hold that names no time).
    async fn hold(rig: &Rig, by: &str, minutes: Option<Value>) -> Value {
        let mut body = json!({"by": by, "reason": format!("{by} の確認")});
        if let Some(minutes) = minutes {
            body["minutes"] = minutes;
        }
        let (status, standing) = rig.send(Method::PUT, "/api/hold", body).await;
        assert_eq!(status, 200, "{standing}");
        standing
    }

    /// Lifts the hold of `by`, or every hold.
    async fn lift(rig: &Rig, by: Option<&str>) -> Value {
        let path = by.map_or("/api/hold".to_owned(), |by| format!("/api/hold?by={by}"));
        let (status, standing) = rig.send(Method::DELETE, &path, Value::Null).await;
        assert_eq!(status, 200, "{standing}");
        standing
    }

    async fn standing(rig: &Rig) -> Value {
        let (status, standing) = rig.get("/api/hold").await;
        assert_eq!(status, 200, "{standing}");
        standing
    }

    /// Who holds the queue, as the desk answers.
    fn holders(standing: &Value) -> Vec<String> {
        let holds = standing["holds"].as_array().unwrap().iter();
        holds
            .map(|one| one["by"].as_str().unwrap().to_owned())
            .collect()
    }

    /// Long enough for a desk that is not held to begin the next take: it looks again at once,
    /// and asks the GPU again every 3 seconds at tempo 1.
    async fn a_while() {
        tokio::time::sleep(Duration::from_millis(1500)).await;
    }

    /// Waits until the desk is idle, as `?wait=` answers it.
    async fn idle(rig: &Rig) -> Value {
        let (status, standing) = rig.get("/api/hold?wait=20").await;
        assert_eq!(status, 200, "{standing}");
        assert_eq!(standing["idle"], true, "{standing}");
        standing
    }

    #[tokio::test]
    async fn a_held_queue_makes_the_take_under_way_gives_the_gpu_back_and_begins_no_other() {
        let rig = Rig::new().await;
        rig.set("hold", "");
        let first = rig.ordered(words("一本目").text("raw", "true")).await;
        rig.reaches(&first, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        // the prompt of the second is written while the queue is held
        rig.set("llm_hold", "");
        let second = rig.ordered(words("二本目")).await;
        rig.reaches(&second, "writing").await;

        let held = hold(&rig, "render", Some(json!(30))).await;
        assert_eq!(held["held"], true, "{held}");
        assert_eq!(holders(&held), ["render"]);
        assert_eq!(
            (held["making"].clone(), held["queued"].clone()),
            (json!(1), json!(1))
        );
        assert_eq!(held["idle"], false, "a take is made");
        let until = held["holds"][0]["until_unix"].as_u64().unwrap();
        let since = held["holds"][0]["since_unix"].as_u64().unwrap();
        assert_eq!(until - since, 30 * 60, "{held}");
        let text = held.to_string();
        for named in [
            first.as_str(),
            second.as_str(),
            "一本目",
            "二本目",
            "default",
        ] {
            assert!(!text.contains(named), "the answer names no job: {text}");
        }

        rig.clear("hold");
        rig.reaches(&first, "done").await;
        let idle = idle(&rig).await;
        assert_eq!(
            (idle["making"].clone(), idle["queued"].clone()),
            (json!(0), json!(1))
        );
        assert_eq!(rig.job(&second).await["phase"], "writing");
        rig.clear("llm_hold");
        rig.reaches(&second, "queued").await;
        // an order is taken while the queue is held, and waits behind the one before it
        let third = rig.ordered(words("三本目")).await;
        rig.reaches(&third, "queued").await;
        a_while().await;
        assert_eq!(rig.job(&second).await["phase"], "queued", "not begun");
        assert_eq!(restart::queued_in_order(&rig), std::slice::from_ref(&first));

        let lifted = lift(&rig, Some("render")).await;
        assert_eq!(lifted["held"], false, "{lifted}");
        rig.reaches(&third, "done").await;
        assert_eq!(rig.job(&second).await["phase"], "done");
        assert_eq!(
            restart::queued_in_order(&rig),
            [first, second, third],
            "in the order they were asked for, each once"
        );
        let logged = rig.logged("render");
        assert!(
            logged.iter().any(|line| line.contains("the queue is held"))
                && logged.iter().any(|line| line.contains("a hold is lifted")),
            "{logged:?}"
        );
        assert!(
            !std::fs::read_to_string(rig.path("server.log"))
                .unwrap()
                .contains("render の確認"),
            "the reason stays out of the log"
        );
    }

    #[tokio::test]
    async fn waiting_for_the_desk_to_be_idle_answers_once_the_take_is_made_and_the_gpu_given_back()
    {
        let rig = Rig::new().await;
        rig.set("hold", "");
        let id = rig.ordered(words("猫")).await;
        rig.reaches(&id, "generating").await;
        hold(&rig, "render", None).await;

        let started = Instant::now();
        let (status, busy) = rig.get("/api/hold?wait=1").await;
        assert_eq!(status, 200);
        assert_eq!(busy["idle"], false, "{busy}");
        assert!(
            started.elapsed() >= Duration::from_secs(1),
            "it waited the second"
        );

        let waiting = {
            let http = rig.http.clone();
            let url = rig.url("/api/hold?wait=30");
            tokio::spawn(async move {
                let answer = http.get(url).send().await.unwrap();
                answer.json::<Value>().await.unwrap()
            })
        };
        a_while().await;
        assert!(!waiting.is_finished(), "not while the take is made");
        rig.clear("hold");
        let cleared = Instant::now();
        let answered = waiting.await.unwrap();
        assert!(
            cleared.elapsed() < Duration::from_secs(10),
            "answered once it was idle, not at the end of the wait"
        );
        assert_eq!(answered["idle"], true, "{answered}");
        assert_eq!(answered["making"], 0);
        assert!(!rig.path("owner").exists(), "the GPU was given back first");
        assert_eq!(rig.job(&id).await["phase"], "done");

        let (status, at_once) = rig.get("/api/hold?wait=600").await;
        assert_eq!(
            (status, at_once["idle"].clone()),
            (200, json!(true)),
            "idle at once"
        );
    }

    #[tokio::test]
    async fn the_queue_goes_on_once_the_last_of_two_holds_is_lifted() {
        let rig = Rig::new().await;
        hold(&rig, "a", None).await;
        let both = hold(&rig, "b", Some(Value::Null)).await;
        assert_eq!(holders(&both), ["a", "b"]);
        assert_eq!(
            both["holds"][1]["until_unix"],
            Value::Null,
            "until it is lifted"
        );
        let id = rig.ordered(words("猫")).await;
        rig.reaches(&id, "queued").await;

        let one = lift(&rig, Some("a")).await;
        assert_eq!(
            (one["held"].clone(), holders(&one)),
            (json!(true), vec!["b".to_owned()])
        );
        let nobody = lift(&rig, Some("nobody")).await;
        assert_eq!(
            nobody, one,
            "lifting what is not there answers how it stands"
        );
        a_while().await;
        assert_eq!(rig.job(&id).await["phase"], "queued", "b holds it still");

        let unix = || {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
            now.unwrap().as_secs()
        };
        let asked = unix();
        let again = hold(&rig, "b", Some(json!(5))).await;
        assert_eq!(holders(&again), ["b"], "the same name, now for 5 minutes");
        let until = again["holds"][0]["until_unix"].as_u64().unwrap();
        assert!(
            (asked + 5 * 60..=unix() + 5 * 60).contains(&until),
            "{again}"
        );
        assert_eq!(
            again["holds"][0]["since_unix"], both["holds"][1]["since_unix"],
            "held since it was first asked for"
        );
        lift(&rig, Some("b")).await;
        rig.reaches(&id, "done").await;

        hold(&rig, "a", None).await;
        hold(&rig, "b", None).await;
        let none = lift(&rig, None).await;
        assert_eq!(
            (none["held"].clone(), none["holds"].clone()),
            (json!(false), json!([]))
        );
    }

    #[tokio::test]
    async fn a_hold_runs_out_at_its_time_also_after_a_restart() {
        let mut rig = Rig::new().await;
        hold(&rig, "render", None).await;
        let id = rig.ordered(words("猫")).await;
        rig.reaches(&id, "queued").await;
        rig.stop_server();
        // the time has nearly come while the desk was stopped
        let file = rig.path("state/hold.json");
        let mut kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        kept[0]["until_unix"] = json!(now + 3);
        std::fs::write(&file, kept.to_string()).unwrap();
        rig.start_server().await;
        let held = standing(&rig).await;
        assert_eq!(held["held"], true, "{held}");
        assert_eq!(held["holds"][0]["until_unix"], now + 3, "the time it had");
        assert_eq!(rig.job(&id).await["phase"], "queued");
        rig.reaches(&id, "done").await;
        let done = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert!(done >= now + 3, "not before its time");
        assert_eq!(standing(&rig).await["held"], false, "ran out");
        assert!(
            rig.logged("render")
                .iter()
                .any(|line| line.contains("a hold ran out")),
            "said with who held it"
        );

        // one that ran out while the desk was stopped is gone when it starts
        hold(&rig, "later", None).await;
        rig.stop_server();
        let mut kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        kept[0]["until_unix"] = json!(now - 1);
        std::fs::write(&file, kept.to_string()).unwrap();
        rig.start_server().await;
        assert_eq!(standing(&rig).await["held"], false);
        let logged = rig.logged("later");
        assert!(
            logged
                .iter()
                .any(|line| line.contains("ran out while the desk was stopped")),
            "{logged:?}"
        );
        let other = rig.ordered(words("犬")).await;
        rig.reaches(&other, "done").await;
    }

    #[tokio::test]
    async fn a_held_queue_stays_held_after_a_kill_and_makes_the_take_it_was_making() {
        let mut rig = Rig::new().await;
        rig.set("hold", "");
        let first = rig.ordered(words("一本目")).await;
        rig.reaches(&first, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        let second = rig.ordered(words("二本目")).await;
        rig.reaches(&second, "queued").await;
        hold(&rig, "画面", Some(Value::Null)).await;
        rig.kill_server(KILL);

        rig.start_server().await;
        let held = standing(&rig).await;
        assert_eq!(
            (held["held"].clone(), holders(&held)),
            (json!(true), vec!["画面".to_owned()])
        );
        assert_eq!(held["making"], 1, "the take it was making goes on");
        rig.clear("hold");
        rig.reaches(&first, "done").await;
        idle(&rig).await;
        a_while().await;
        assert_eq!(rig.job(&second).await["phase"], "queued", "not begun");
        assert!(!rig.path("owner").exists(), "the GPU was given back");
        assert_eq!(
            restart::queued_in_order(&rig),
            std::slice::from_ref(&first),
            "made once"
        );

        lift(&rig, None).await;
        rig.reaches(&second, "done").await;
        assert_eq!(restart::queued_in_order(&rig), [first, second]);
    }

    #[tokio::test]
    async fn holds_that_cannot_be_put_are_refused_with_the_reason() {
        let rig = Rig::new().await;
        let put = |body: Value| rig.send(Method::PUT, "/api/hold", body);
        for (body, error) in [
            (json!({"by": " ", "reason": "描画"}), "by_empty"),
            (
                json!({"by": "x".repeat(41), "reason": "描画"}),
                "by_too_long",
            ),
            (json!({"by": "render", "reason": ""}), "reason_empty"),
            (
                json!({"by": "render", "reason": "字".repeat(121)}),
                "reason_too_long",
            ),
            (
                json!({"by": "render", "reason": "描画", "minutes": 0}),
                "minutes_invalid",
            ),
            (
                json!({"by": "render", "reason": "描画", "minutes": 241}),
                "minutes_invalid",
            ),
            (
                json!({"by": "render", "reason": "描画", "minutes": "30"}),
                "minutes_invalid",
            ),
            (json!({"by": "render"}), "invalid"),
            (
                json!({"by": "render", "reason": "描画", "until": 1}),
                "invalid",
            ),
        ] {
            let (status, refused) = put(body.clone()).await;
            assert_eq!(
                (status, refused["error"].as_str()),
                (400, Some(error)),
                "{body}"
            );
        }
        let (status, refused) = rig.send(Method::DELETE, "/api/hold?by=", Value::Null).await;
        assert_eq!((status, refused["error"].as_str()), (400, Some("by_empty")));
        let (status, refused) = rig.get("/api/hold?wait=soon").await;
        assert_eq!((status, refused["error"].as_str()), (400, Some("invalid")));
        assert_eq!(standing(&rig).await["held"], false, "nothing was held");
        assert!(!rig.path("state/hold.json").exists(), "nothing was kept");
    }

    /// The same holds through the MCP tools at `/mcp`: what the tools reach is what the API
    /// reaches, so these see that each tool gets there.
    mod mcp {
        use super::*;
        use tokio::task::JoinHandle;

        /// A minimal MCP client: one session over streamable HTTP.
        struct Mcp {
            http: reqwest::Client,
            url: String,
            session: Option<String>,
            next_id: u32,
        }

        impl Mcp {
            /// Opens a session with the desk of `rig`.
            async fn open(rig: &Rig) -> Self {
                let mut mcp = Self {
                    http: rig.http.clone(),
                    url: rig.url("/mcp"),
                    session: None,
                    next_id: 0,
                };
                let hello = mcp
                    .send(
                        "initialize",
                        json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}),
                    )
                    .await;
                mcp.session = hello
                    .headers()
                    .get("mcp-session-id")
                    .map(|id| id.to_str().unwrap().to_owned());
                hello.text().await.unwrap();
                mcp.send("notifications/initialized", json!({})).await;
                mcp
            }

            /// A client that calls the desk of `rig` straight away: it has not said hello, and
            /// it sends no session id.
            fn bare(rig: &Rig) -> Self {
                Self {
                    http: rig.http.clone(),
                    url: rig.url("/mcp"),
                    session: None,
                    next_id: 0,
                }
            }

            async fn send(&mut self, method: &str, params: Value) -> reqwest::Response {
                self.next_id += 1;
                let mut body = json!({"jsonrpc": "2.0", "method": method, "params": params});
                if !method.starts_with("notifications/") {
                    body["id"] = json!(self.next_id);
                }
                let mut request = self
                    .http
                    .post(&self.url)
                    .header("accept", "application/json, text/event-stream")
                    .json(&body);
                if let Some(id) = &self.session {
                    request = request.header("mcp-session-id", id);
                }
                let answer = request.send().await.unwrap();
                assert!(answer.status().is_success(), "{method}: {answer:?}");
                answer
            }

            /// The JSON-RPC answer, taken from the event stream.
            async fn call(&mut self, method: &str, params: Value) -> Value {
                let text = self.send(method, params).await.text().await.unwrap();
                let line = text
                    .lines()
                    .rev()
                    .find(|line| line.starts_with("data: {"))
                    .unwrap_or_else(|| panic!("no data in {text:?}"));
                serde_json::from_str(&line["data: ".len()..]).unwrap()
            }

            /// The answer of the tool `name`: what it answered, or the text it was refused with.
            async fn tool(&mut self, name: &str, arguments: Value) -> Result<Value, String> {
                let answer = self
                    .call("tools/call", json!({"name": name, "arguments": arguments}))
                    .await;
                let result = &answer["result"];
                let text = result["content"][0]["text"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{answer}"));
                if result["isError"] == true {
                    Err(text.to_owned())
                } else {
                    Ok(serde_json::from_str(text).unwrap())
                }
            }

            /// The answer of `name`, which the desk answers.
            async fn answered(&mut self, name: &str, arguments: Value) -> Value {
                self.tool(name, arguments.clone())
                    .await
                    .unwrap_or_else(|refused| panic!("{name} {arguments}: {refused}"))
            }
        }

        /// Calls `name` in a session of its own, which may wait: its answer comes when it is
        /// joined.
        async fn asked(rig: &Rig, name: &'static str, arguments: Value) -> JoinHandle<Value> {
            let mut mcp = Mcp::open(rig).await;
            tokio::spawn(async move { mcp.answered(name, arguments).await })
        }

        /// Lets the take that the stand-in for ComfyUI keeps under way be made, and answers what
        /// the call `waiting` answered, which it had not before: once the desk was idle.
        async fn answered_once_made(rig: &Rig, waiting: JoinHandle<Value>) -> Value {
            tokio::time::sleep(Duration::from_millis(500)).await;
            assert!(!waiting.is_finished(), "not while the take is made");
            rig.clear("hold");
            let cleared = Instant::now();
            let answered = waiting.await.unwrap();
            assert!(
                cleared.elapsed() < Duration::from_secs(10),
                "answered once it was idle, not at the end of the wait"
            );
            assert_eq!(
                (&answered["idle"], &answered["making"]),
                (&json!(true), &json!(0)),
                "{answered}"
            );
            assert!(!rig.path("owner").exists(), "the GPU was given back first");
            answered
        }

        /// Holds the queue from the page: until it is lifted.
        async fn held_by_the_page(rig: &Rig) {
            let page = json!({"by": "画面", "reason": "画面から", "minutes": null});
            let (status, held) = rig.send(Method::PUT, "/api/hold", page).await;
            assert_eq!(status, 200, "{held}");
        }

        /// How many minutes the first hold of `standing` was put for.
        fn minutes_of(standing: &Value) -> u64 {
            let hold = &standing["holds"][0];
            (hold["until_unix"].as_u64().unwrap() - hold["since_unix"].as_u64().unwrap()) / 60
        }

        /// A take the stand-in for ComfyUI keeps under way until the test clears `hold`.
        async fn made_until_cleared(rig: &Rig, words: &str) -> String {
            rig.set("hold", "");
            let id = rig.ordered(super::words(words).text("raw", "true")).await;
            rig.reaches(&id, "generating").await;
            rig.posted("comfyui", "/prompt").await;
            id
        }

        #[tokio::test]
        async fn an_agent_holds_the_queue_waits_until_the_desk_is_idle_and_lifts_its_own_hold() {
            let rig = Rig::new().await;
            let mut mcp = Mcp::open(&rig).await;
            let first = made_until_cleared(&rig, "一本目").await;
            let second = rig.ordered(words("二本目").text("raw", "true")).await;
            rig.reaches(&second, "queued").await;

            let for_five = json!({"by": "render", "reason": "描画の書き出し", "minutes": 5});
            let put = mcp.answered("queue_hold", for_five).await;
            assert_eq!(holders(&put), ["render"]);
            assert_eq!(
                (&put["held"], &put["making"], &put["queued"], &put["idle"]),
                (&json!(true), &json!(1), &json!(1), &json!(false)),
                "{put}"
            );
            assert_eq!(minutes_of(&put), 5);
            assert_eq!(standing(&rig).await, put, "the same as the API");
            let text = put.to_string();
            for named in [first.as_str(), second.as_str(), "一本目", "default"] {
                assert!(!text.contains(named), "the answer names no job: {text}");
            }

            let waiting = asked(&rig, "queue_status", json!({"wait_seconds": 30})).await;
            let idle = answered_once_made(&rig, waiting).await;
            assert_eq!(idle["queued"], 1, "{idle}");
            assert_eq!(rig.job(&first).await["phase"], "done");
            a_while().await;
            assert_eq!(rig.job(&second).await["phase"], "queued", "not begun");

            // the hold of another stays when the agent lifts its own
            held_by_the_page(&rig).await;
            let own = mcp.answered("queue_resume", json!({"by": "render"})).await;
            assert_eq!(
                (&own["held"], holders(&own)),
                (&json!(true), vec!["画面".to_owned()])
            );
            let none = mcp.answered("queue_resume", json!({"by": "画面"})).await;
            assert_eq!(none["held"], false, "{none}");
            rig.reaches(&second, "done").await;
        }

        #[tokio::test]
        async fn an_agent_that_holds_the_queue_waits_for_the_desk_in_the_same_call() {
            let rig = Rig::new().await;
            made_until_cleared(&rig, "一本目").await;
            let asked_for = json!({"by": "render", "reason": "描画", "wait_seconds": 30});
            let waiting = asked(&rig, "queue_hold", asked_for).await;
            let idle = answered_once_made(&rig, waiting).await;
            assert_eq!(
                (&idle["held"], holders(&idle)),
                (&json!(true), vec!["render".to_owned()])
            );
            assert_eq!(minutes_of(&idle), 30, "when none are said");
            let mut mcp = Mcp::open(&rig).await;
            let lifted = mcp.answered("queue_resume", json!({"by": "render"})).await;
            assert_eq!(lifted["held"], false, "{lifted}");
        }

        #[tokio::test]
        async fn an_agent_goes_on_with_its_tools_after_the_desk_is_started_anew() {
            let mut rig = Rig::new().await;
            let mut mcp = Mcp::open(&rig).await;
            let first = made_until_cleared(&rig, "一本目").await;
            let second = rig.ordered(words("二本目").text("raw", "true")).await;
            rig.reaches(&second, "queued").await;
            let for_five = json!({"by": "render", "reason": "描画の書き出し", "minutes": 5});
            let put = mcp.answered("queue_hold", for_five).await;

            // a release puts a new desk in place while the agent holds the queue
            rig.stop_server();
            rig.start_server().await;
            mcp.url = rig.url("/mcp");
            // what an agent sends that opened its session with the desk before
            mcp.session = Some("6f9a2c1e-4b7d-4e0a-9c3f-2d8b5e1a7c40".to_owned());
            let after = mcp.answered("queue_status", json!({})).await;
            assert_eq!(
                (&after["held"], &after["holds"]),
                (&json!(true), &put["holds"]),
                "{after}"
            );
            let mut bare = Mcp::bare(&rig);
            assert_eq!(bare.answered("queue_status", json!({})).await, after);

            rig.clear("hold");
            rig.reaches(&first, "done").await;
            let lifted = mcp.answered("queue_resume", json!({"by": "render"})).await;
            assert_eq!(lifted["held"], false, "{lifted}");
            rig.reaches(&second, "done").await;
        }

        #[tokio::test]
        async fn the_tools_are_offered_and_what_an_agent_cannot_put_or_lift_is_refused() {
            let rig = Rig::new().await;
            let mut mcp = Mcp::open(&rig).await;
            let list = mcp.call("tools/list", json!({})).await;
            let tools = list["result"]["tools"].as_array().unwrap();
            let mut names: Vec<&str> = tools
                .iter()
                .map(|tool| tool["name"].as_str().unwrap())
                .collect();
            names.sort_unstable();
            assert_eq!(names, ["queue_hold", "queue_resume", "queue_status"]);
            let schema = |name: &str| {
                let tool = tools.iter().find(|tool| tool["name"] == name).unwrap();
                tool["inputSchema"].clone()
            };
            assert_eq!(schema("queue_resume")["required"], json!(["by"]));
            assert_eq!(
                schema("queue_hold")["properties"]["minutes"]["type"],
                "integer",
                "a hold without an end is not offered"
            );

            held_by_the_page(&rig).await;
            let page = standing(&rig).await;
            for (name, arguments, why) in [
                (
                    "queue_hold",
                    json!({"by": "a", "reason": "b", "minutes": 0}),
                    "`minutes`",
                ),
                (
                    "queue_hold",
                    json!({"by": "a", "reason": "b", "minutes": 241}),
                    "`minutes`",
                ),
                (
                    "queue_hold",
                    json!({"by": "a", "reason": "b", "minutes": null}),
                    "`minutes`",
                ),
                ("queue_hold", json!({"by": " ", "reason": "b"}), "`by`"),
                ("queue_hold", json!({"by": "a", "reason": ""}), "`reason`"),
                ("queue_resume", json!({"by": ""}), "`by`"),
                ("queue_resume", json!({}), "`by`"),
                (
                    "queue_hold",
                    json!({"by": "a", "reason": "b", "until": 1}),
                    "`until`",
                ),
            ] {
                let refused = mcp.tool(name, arguments.clone()).await;
                assert!(
                    refused.as_ref().is_err_and(|text| text.contains(why)),
                    "{name} {arguments}: {refused:?}"
                );
            }
            assert_eq!(
                standing(&rig).await,
                page,
                "the hold of the page stays alone"
            );
        }
    }
}

/// The templates a label keeps of its stills: taken from a take that came out well, changed
/// and kept by the label's id, and lying with the label's zone, their pictures with them.
mod templates {
    use super::*;
    use reqwest::Method;

    const WHITE: &str = "Make the cat in <Picture 1> white like <Picture 2>.";

    /// A still of 画像 A, of the tags `<Picture N>`, that brought its prompt, under `label`,
    /// with a picture to change and a reference picture: take 1 of 画像 A and take 2 of 画像 Q,
    /// of the tags `<imageN>`, made. Its id.
    async fn a_still(rig: &Rig, label: &str) -> String {
        let form = with_model("猫を白くする", "画像 A")
            .text("kind", "still")
            .text("prompt", WHITE)
            .text("label", label.to_owned())
            .part("base", file(png(64, 36), "frame.png"))
            .part("ref", file(png(80, 40), "white.png"));
        let id = rig.ordered(form).await;
        rig.reaches(&id, "done").await;
        let path = format!("/api/jobs/{id}/takes");
        let (status, job) = rig
            .send(Method::POST, &path, json!({"model": "画像 Q"}))
            .await;
        assert_eq!(status, 201, "{job}");
        rig.take_reaches(&id, 2, "done").await;
        id
    }

    fn names(listed: &Value) -> Vec<String> {
        let templates = listed["templates"].as_array().unwrap().iter();
        templates
            .map(|one| one["name"].as_str().unwrap().to_owned())
            .collect()
    }

    async fn listed(rig: &Rig, label: &str) -> Value {
        let (status, listed) = rig.get(&format!("/api/labels/{label}/templates")).await;
        assert_eq!(status, 200, "{listed}");
        listed
    }

    /// Takes a template named `name` from take `take` of job `job`, under `label`: its id.
    async fn add(rig: &Rig, label: &str, job: &str, take: u32, name: &str) -> String {
        let path = format!("/api/labels/{label}/templates");
        let body = json!({"job": job, "take": take, "name": name});
        let (status, added) = rig.send(Method::POST, &path, body).await;
        assert_eq!(status, 201, "{added}");
        added["template"].as_str().unwrap().to_owned()
    }

    #[tokio::test]
    async fn a_template_takes_what_a_take_was_sent_and_keeps_its_pictures_when_the_job_goes() {
        let rig = Rig::qwen().await;
        let label = rig.label("解説").await;
        let path = format!("/api/labels/{label}/templates");
        assert_eq!(names(&listed(&rig, &label).await), Vec::<String>::new());
        let job = a_still(&rig, &label).await;

        let (status, added) = rig
            .send(
                Method::POST,
                &path,
                json!({"job": job, "take": 2, "name": " 白い猫 "}),
            )
            .await;
        assert_eq!(status, 201, "{added}");
        let white = added["template"].as_str().unwrap().to_owned();
        let one = &added["templates"][0];
        assert_eq!(one["id"], white.as_str());
        assert_eq!(one["name"], "白い猫");
        assert_eq!(
            one["prompt"], "Make the cat in <image1> white like <image2>.",
            "the prompt take 2 was sent, in the tags of its model"
        );
        assert_eq!(
            (&one["model"], &one["offered"]),
            (&json!("画像 Q"), &json!(true))
        );
        assert_eq!(one["refs"][0]["file"], "ref1.png");
        assert_eq!(one["refs"][0]["width"], 80);
        // its own copy of the reference picture: it stays when the job goes
        let picture = format!("{path}/{white}/pictures/ref1.png");
        let (status, _, bytes) = rig.fetched(&picture).await;
        assert_eq!((status, bytes), (200, png(80, 40)));
        let (status, _) = rig
            .send(Method::DELETE, &format!("/api/jobs/{job}"), Value::Null)
            .await;
        assert_eq!(status, 204);
        let (status, _, bytes) = rig.fetched(&picture).await;
        assert_eq!((status, bytes), (200, png(80, 40)), "the job is gone");
        let (status, _, _) = rig
            .fetched(&format!("{path}/{white}/pictures/ref1.thumb.jpg"))
            .await;
        assert_eq!(status, 200, "its small copy");
        let (status, _, _) = rig
            .fetched(&format!("{path}/{white}/pictures/job.json"))
            .await;
        assert_eq!(status, 404, "nothing but its pictures");
    }

    #[tokio::test]
    async fn templates_are_changed_removed_and_put_in_order_and_go_with_their_label() {
        let rig = Rig::qwen().await;
        let label = rig.label("解説").await;
        let path = format!("/api/labels/{label}/templates");
        let job = a_still(&rig, &label).await;
        let white = add(&rig, &label, &job, 2, "白い猫").await;
        let labels = std::fs::read_to_string(rig.path("state/labels.json")).unwrap();
        // taken from take 1, given another prompt and model at once
        let body = json!({"job": job, "take": 1, "name": "猫", "prompt": " Make it grey. ", "model": "画像 B"});
        let (status, added) = rig.send(Method::POST, &path, body).await;
        assert_eq!(status, 201, "{added}");
        let grey = added["template"].as_str().unwrap().to_owned();
        assert_eq!(added["templates"][1]["prompt"], "Make it grey.");
        assert_eq!(added["templates"][1]["model"], "画像 B");
        let lines = add(&rig, &label, &job, 1, "線").await;
        assert_eq!(
            listed(&rig, &label).await["templates"][2]["prompt"],
            WHITE,
            "take 1 was sent the prompt as it came"
        );

        // changed: the name, the prompt, the model
        let (status, changed) = rig
            .send(
                Method::PATCH,
                &format!("{path}/{lines}"),
                json!({"name": "線を太く", "prompt": "Thicken the lines.", "model": "画像 Q"}),
            )
            .await;
        assert_eq!(status, 200, "{changed}");
        let one = &changed["templates"][2];
        assert_eq!(
            (&one["name"], &one["prompt"], &one["model"]),
            (
                &json!("線を太く"),
                &json!("Thicken the lines."),
                &json!("画像 Q")
            )
        );
        // put in order, by a list that may be older than the templates
        let (status, arranged) = rig
            .send(
                Method::PUT,
                &format!("{path}/order"),
                json!({"templates": [lines, "gone", white]}),
            )
            .await;
        assert_eq!(status, 200, "{arranged}");
        assert_eq!(names(&arranged), ["線を太く", "白い猫", "猫"]);

        let (status, left) = rig
            .send(Method::DELETE, &format!("{path}/{grey}"), Value::Null)
            .await;
        assert_eq!(
            (status, names(&left)),
            (200, vec!["線を太く".to_owned(), "白い猫".to_owned()])
        );
        assert!(
            !rig.path(&format!("state/phrases/{label}/{grey}")).exists(),
            "its pictures went"
        );
        assert_eq!(
            std::fs::read_to_string(rig.path("state/labels.json")).unwrap(),
            labels,
            "the templates are kept apart from the labels"
        );

        // the label takes another name: its templates stay
        let (status, _) = rig
            .send(
                Method::PATCH,
                &format!("/api/labels/{label}"),
                json!({"name": "講座"}),
            )
            .await;
        assert_eq!(status, 200);
        assert_eq!(names(&listed(&rig, &label).await), ["線を太く", "白い猫"]);
        // the label goes, once its jobs have: its templates with it, and their pictures
        let (status, _) = rig
            .send(Method::DELETE, &format!("/api/jobs/{job}"), Value::Null)
            .await;
        assert_eq!(status, 204);
        let (status, _) = rig
            .send(Method::DELETE, &format!("/api/labels/{label}"), Value::Null)
            .await;
        assert_eq!(status, 204);
        assert!(
            rig.files("state/phrases").is_empty(),
            "{:?}",
            rig.files("state/phrases")
        );
        let (status, _) = rig.get(&path).await;
        assert_eq!(status, 404, "no label, no templates");
    }

    #[tokio::test]
    async fn templates_that_cannot_be_taken_are_refused_with_the_reason() {
        let rig = Rig::qwen().await;
        let label = rig.label("解説").await;
        let path = format!("/api/labels/{label}/templates");
        let job = a_still(&rig, &label).await;
        add(&rig, &label, &job, 1, "線").await;
        add(&rig, &label, &job, 1, "白").await;
        // a still from words, one of two steps, a video, a take not made, another label's
        let from_words = rig
            .ordered(still("猫を描く").text("label", label.clone()))
            .await;
        let steps = rig
            .ordered(
                still("猫を白くする")
                    .text("label", label.clone())
                    .part("base", file(png(64, 36), "frame.png"))
                    .text("step", "影を消す"),
            )
            .await;
        let video = rig
            .ordered(words("猫が歩く").text("label", label.clone()))
            .await;
        let other = a_still(&rig, "default").await;
        for id in [&from_words, &steps, &video] {
            rig.reaches(id, "done").await;
        }
        rig.set("hold", "");
        let path_takes = format!("/api/jobs/{job}/takes");
        let (status, _) = rig.send(Method::POST, &path_takes, json!({})).await;
        assert_eq!(status, 201);
        rig.take_reaches(&job, 3, "generating").await;
        let taking =
            |job: &str, take: u32, name: &str| json!({"job": job, "take": take, "name": name});
        for (body, status, error) in [
            (taking(&job, 1, " "), 400, "name_empty"),
            (taking(&job, 1, &"あ".repeat(25)), 400, "name_too_long"),
            (taking(&job, 1, " 白"), 409, "template_taken"),
            (taking(&from_words, 1, "a"), 409, "not_one_step"),
            (taking(&steps, 1, "a"), 409, "not_one_step"),
            (taking(&video, 1, "a"), 409, "not_one_step"),
            (taking(&job, 3, "a"), 409, "not_made"),
            (taking(&job, 9, "a"), 409, "not_made"),
            (taking(&other, 1, "a"), 400, "no_such_job"),
            (taking("nothing", 1, "a"), 400, "no_such_job"),
            (
                json!({"job": job, "take": 1, "name": "a", "model": "なし"}),
                400,
                "no_such_model",
            ),
            (
                json!({"job": job, "take": 1, "name": "a", "prompt": " "}),
                400,
                "prompt_empty",
            ),
            (
                json!({"job": job, "take": 1, "name": "a", "prompt": "a".repeat(4001)}),
                400,
                "prompt_too_long",
            ),
        ] {
            let (got, refused) = rig.send(Method::POST, &path, body.clone()).await;
            assert_eq!(
                (got, refused["error"].as_str()),
                (status, Some(error)),
                "{body}"
            );
        }
        rig.clear("hold");
        assert_eq!(
            names(&listed(&rig, &label).await),
            ["線", "白"],
            "nothing taken"
        );
        assert_eq!(
            rig.files(&format!("state/phrases/{label}")).len(),
            2,
            "two have pictures"
        );
    }

    #[tokio::test]
    async fn changes_to_a_template_that_cannot_be_made_are_refused_with_the_reason() {
        let rig = Rig::qwen().await;
        let label = rig.label("解説").await;
        let path = format!("/api/labels/{label}/templates");
        let job = a_still(&rig, &label).await;
        let lines = add(&rig, &label, &job, 1, "線").await;
        add(&rig, &label, &job, 1, "白").await;
        let taking = json!({"job": job, "take": 1, "name": "a"});
        let (status, refused) = rig
            .send(Method::POST, "/api/labels/nowhere/templates", taking)
            .await;
        assert_eq!((status, &refused["error"]), (404, &json!("no_such_label")));
        for (change, status, error) in [
            (json!({"name": "白"}), 409, "template_taken"),
            (json!({"model": "なし"}), 400, "no_such_model"),
            (json!({"prompt": ""}), 400, "prompt_empty"),
        ] {
            let (got, refused) = rig
                .send(Method::PATCH, &format!("{path}/{lines}"), change)
                .await;
            assert_eq!((got, refused["error"].as_str()), (status, Some(error)));
        }
        let (status, refused) = rig
            .send(Method::DELETE, &format!("{path}/nothing"), Value::Null)
            .await;
        assert_eq!(
            (status, &refused["error"]),
            (404, &json!("no_such_template"))
        );
        assert_eq!(
            names(&listed(&rig, &label).await),
            ["線", "白"],
            "nothing changed"
        );
        assert_eq!(
            rig.files(&format!("state/phrases/{label}")).len(),
            2,
            "two have pictures"
        );
    }

    /// Posts `form` to `path`: what came back.
    async fn given(rig: &Rig, path: &str, form: Form) -> (u16, Value) {
        let response = rig
            .http
            .post(rig.url(path))
            .multipart(form)
            .send()
            .await
            .unwrap();
        let status = response.status().as_u16();
        (status, response.json().await.unwrap_or(Value::Null))
    }

    /// The files of the reference pictures of the first template in `answer`.
    fn ref_files(answer: &Value) -> Vec<String> {
        let refs = answer["templates"][0]["refs"].as_array().unwrap().iter();
        refs.map(|one| one["file"].as_str().unwrap().to_owned())
            .collect()
    }

    /// A label, a still under it and a template taken from the still: their ids, and where
    /// the pictures of the template are asked for.
    async fn a_template(rig: &Rig) -> (String, String, String, String) {
        let label = rig.label("解説").await;
        let job = a_still(rig, &label).await;
        let white = add(rig, &label, &job, 1, "白い猫").await;
        let path = format!("/api/labels/{label}/templates/{white}/pictures");
        (label, job, white, path)
    }

    /// The files kept in `dir` under the state, in the order of their names.
    fn kept_in(rig: &Rig, dir: &str) -> Vec<String> {
        let mut kept = rig.files(dir);
        kept.sort();
        kept
    }

    #[tokio::test]
    async fn pictures_are_added_to_a_template_put_in_order_and_taken_out() {
        let rig = Rig::qwen().await;
        let (label, job, white, path) = a_template(&rig).await;

        // a file, a picture of a job and the still a job made, after the one it had
        let form = Form::new()
            .part("ref", file(png(30, 20), "hat.png"))
            .text("ref", format!("job:{job}/base.png"))
            .text("ref", format!("still:{job}"));
        let (status, added) = given(&rig, &path, form).await;
        assert_eq!(status, 201, "{added}");
        let files = ref_files(&added);
        assert_eq!(files.len(), 4, "{added}");
        assert_eq!(files[0], "ref1.png");
        let refs = &added["templates"][0]["refs"];
        assert_eq!(
            (&refs[1]["width"], &refs[1]["name"], &refs[2]["width"]),
            (&json!(30), &json!("hat.png"), &json!(64))
        );
        let (status, _, bytes) = rig.fetched(&format!("{path}/{}", files[1])).await;
        assert_eq!((status, bytes), (200, png(30, 20)));
        for file in &files {
            let thumb = format!("{path}/{}", file.replace(".png", ".thumb.jpg"));
            assert_eq!(rig.fetched(&thumb).await.0, 200, "{thumb}");
        }

        let order = json!({"refs": [files[3], "gone.png", files[0]]});
        let (status, arranged) = rig.send(Method::PUT, &format!("{path}/order"), order).await;
        assert_eq!(status, 200, "{arranged}");
        assert_eq!(
            ref_files(&arranged),
            [&*files[3], &*files[0], &*files[1], &*files[2]]
        );

        let (status, removed) = rig
            .send(Method::DELETE, &format!("{path}/ref1.png"), Value::Null)
            .await;
        assert_eq!(status, 200, "{removed}");
        assert_eq!(ref_files(&removed), [&*files[3], &*files[1], &*files[2]]);
        assert_eq!(rig.fetched(&format!("{path}/ref1.png")).await.0, 404);
        let on_disk = kept_in(&rig, &format!("state/phrases/{label}/{white}"));
        assert_eq!(on_disk.len(), 6, "each with its small copy: {on_disk:?}");
        assert!(!on_disk.iter().any(|file| file.starts_with("ref1.")));
        // the same picture again is another file: never the name of one it had
        let again = Form::new().text("ref", format!("job:{job}/ref1.png"));
        let (status, again) = given(&rig, &path, again).await;
        assert_eq!(status, 201, "{again}");
        let back = ref_files(&again).pop().unwrap();
        assert!(!files.contains(&back), "{back}");
    }

    #[tokio::test]
    async fn pictures_a_template_cannot_take_are_refused_and_it_stays_as_it_was() {
        let rig = Rig::qwen().await;
        let (label, job, white, path) = a_template(&rig).await;
        let six = (0..6).fold(Form::new(), |form, _| {
            form.text("ref", format!("still:{job}"))
        });
        let not_a_picture = Form::new().part("ref", file(b"not a picture".to_vec(), "a.png"));
        let elsewhere = format!("/api/labels/{label}/templates/no-such/pictures");
        let refused = [
            (
                Form::new().text("ref", format!("still:{job}")),
                &path,
                201,
                None,
            ),
            (six, &path, 400, Some("too_many_refs")),
            (not_a_picture, &path, 400, Some("picture_unusable")),
            (
                Form::new().text("ref", format!("still:{job}")),
                &elsewhere,
                404,
                Some("no_such_template"),
            ),
            (Form::new(), &path, 400, Some("invalid")),
            (Form::new().text("prompt", "x"), &path, 400, Some("invalid")),
        ];
        for (form, to, code, error) in refused {
            let (status, answer) = given(&rig, to, form).await;
            assert_eq!(
                (status, answer["error"].as_str()),
                (code, error),
                "{answer}"
            );
        }
        let (status, answer) = rig
            .send(Method::DELETE, &format!("{path}/ref9.png"), Value::Null)
            .await;
        assert_eq!((status, &answer["error"]), (404, &json!("no_such_picture")));
        assert_eq!(ref_files(&listed(&rig, &label).await).len(), 2);
        let dir = format!("state/phrases/{label}/{white}");
        assert_eq!(kept_in(&rig, &dir).len(), 4, "none left by those refused");
    }

    /// Whether a file under the state of the rig holds `text`.
    fn holds(rig: &Rig, file: &str, text: &str) -> bool {
        std::fs::read_to_string(rig.path(file)).is_ok_and(|kept| kept.contains(text))
    }

    #[tokio::test]
    async fn the_model_of_a_template_follows_a_new_name_and_one_no_longer_offered_is_told_so() {
        let mut rig = Rig::qwen().await;
        let settings = std::fs::read_to_string(rig.path("desk.yaml")).unwrap();
        let job = a_still(&rig, "default").await;
        add(&rig, "default", &job, 1, "白").await;
        add(&rig, "default", &job, 2, "灰").await;
        rig.stop_server();
        let renamed = settings.replace(
            "    - name: 画像 A\n",
            "    - name: 画像 A2\n      formerly: [画像 A]\n",
        );
        std::fs::write(rig.path("desk.yaml"), &renamed).unwrap();
        rig.start_server().await;
        let models = |listed: &Value| -> Vec<(Value, Value)> {
            let templates = listed["templates"].as_array().unwrap().iter();
            templates
                .map(|one| (one["model"].clone(), one["offered"].clone()))
                .collect()
        };
        assert_eq!(
            models(&listed(&rig, "default").await),
            [
                (json!("画像 A2"), json!(true)),
                (json!("画像 Q"), json!(true))
            ]
        );
        assert!(
            holds(&rig, "state/phrases/default.json", "画像 A2"),
            "written down"
        );

        // 画像 Q is no longer offered: its template stays, and says so
        rig.stop_server();
        let qwen = renamed.find("    - name: 画像 Q").unwrap();
        std::fs::write(rig.path("desk.yaml"), &renamed[..qwen]).unwrap();
        rig.start_server().await;
        assert_eq!(
            models(&listed(&rig, "default").await),
            [
                (json!("画像 A2"), json!(true)),
                (json!("画像 Q"), json!(false))
            ]
        );
    }

    #[tokio::test]
    async fn the_phrases_a_version_before_kept_are_templates_of_the_model_offered_first() {
        let mut rig = Rig::stills().await;
        let label = rig.label("夜").await;
        rig.stop_server();
        let before = r#"{"phrases": [{"id": "20261127-101500-2abc", "name": "白", "text": "背景を白にする"}, {"id": "20261127-101501-2abd", "name": "", "text": "影を消す"}]}"#;
        std::fs::create_dir_all(rig.path("state/phrases")).unwrap();
        std::fs::write(rig.path(&format!("state/phrases/{label}.json")), before).unwrap();
        rig.start_server().await;
        let listed = listed(&rig, &label).await;
        assert_eq!(names(&listed), ["白", "影を消す"]);
        let one = &listed["templates"][1];
        assert_eq!(
            (&one["prompt"], &one["model"], &one["offered"], &one["refs"]),
            (
                &json!("影を消す"),
                &json!("画像 A"),
                &json!(true),
                &json!([])
            )
        );
        assert_eq!(
            std::fs::read_to_string(rig.path(&format!("state/phrases/{label}.json"))).unwrap(),
            before,
            "the file as it was: a version before reads it again"
        );
    }
}

mod samples {
    use super::*;
    use std::path::Path;

    const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/client/src/testing/samples");

    /// Every sample: a file that is not named here is one that no test compares.
    const NAMES: &[&str] = &[
        "asset-added",
        "asset-patched",
        "asset-removed",
        "assets",
        "assets.label",
        "assets.none",
        "cancelled",
        "catalog-video-added",
        "catalog-video-patched",
        "catalog-video-removed",
        "catalog-videos",
        "chosen",
        "chosen.five-second",
        "chosen.five-third",
        "chosen.four-third",
        "chosen.second",
        "chosen.still-fourth",
        "chosen.third",
        "chosen.three-second",
        "chosen.three-third",
        "cue-translated",
        "cutout",
        "deleted",
        "deleted.making",
        "export-forgotten",
        "export-started",
        "export.done",
        "export.failed",
        "export.none",
        "flow",
        "flow-kept",
        "hold",
        "hold-lifted",
        "hold-placed",
        "hold.agent",
        "image-desk-album",
        "image-desk-characters",
        "image-desk-deposited",
        "image-desk-deposited.outdated",
        "image-desk-deposited.refused",
        "image-desk-finals",
        "image-desk-finals.unreachable",
        "image-desk-imported",
        "image-desk-labels",
        "image-desk-labels.outdated",
        "info",
        "info.one",
        "jobs.cancelled",
        "jobs.deleting",
        "jobs.done",
        "jobs.done-again",
        "jobs.failed",
        "jobs.failed-again",
        "jobs.failed-comfyui",
        "jobs.generating",
        "jobs.generating-swapped",
        "jobs.pictures",
        "jobs.queued",
        "jobs.settled-alone",
        "jobs.settled-one-more",
        "jobs.settled-two-making",
        "jobs.still",
        "jobs.still-again",
        "jobs.still-differs",
        "jobs.still-failed",
        "jobs.still-steps",
        "jobs.still-templates",
        "jobs.still-takes",
        "jobs.still-takes-making",
        "jobs.still-takes-stopped",
        "jobs.swapping",
        "jobs.takes",
        "jobs.takes-adopted",
        "jobs.takes-adopted-making",
        "jobs.takes-all-made",
        "jobs.takes-fifth-making",
        "jobs.takes-five",
        "jobs.takes-made",
        "jobs.takes-models",
        "jobs.takes-one-left",
        "jobs.takes-stopping",
        "jobs.takes-three",
        "jobs.takes-unadopted",
        "jobs.three-takes",
        "jobs.three-takes-chosen",
        "jobs.waiting",
        "jobs.writing",
        "jobs.writing-takes",
        "keyframe",
        "label-added",
        "label-changed",
        "label-removed",
        "labels",
        "labels-arranged",
        "midway",
        "milestone",
        "moved",
        "order",
        "ordered",
        "ordered.raw",
        "ordered.still",
        "ordered.templates",
        "picture",
        "refined",
        "refmod-cloned",
        "refmod-created",
        "refmod-decoded",
        "refmod-deleted",
        "refmod-described",
        "refmod-rebaked",
        "refmod-translated",
        "refmod-updated",
        "refmods",
        "refused",
        "refused.export-running",
        "refused.gone",
        "refused.gone-first",
        "refused.name-taken",
        "refused.template-taken",
        "refused.templates",
        "retaken",
        "rippled",
        "settled",
        "settled.second",
        "settled.stopping",
        "still",
        "take-added",
        "take-added.model",
        "take-added.models",
        "take-deleted",
        "take-stopping",
        "template-added",
        "template-added.changed",
        "template-changed",
        "template-picture-removed",
        "template-pictures-added",
        "template-pictures-arranged",
        "template-removed",
        "templates",
        "templates-arranged",
        "upscaled",
        "voice-generations",
        "voice-speech",
        "voice-voices",
    ];

    /// The words every job of the samples is ordered with: the page's stand-in puts its own
    /// in their place.
    const WORDS: &str = "猫が振り向く";
    /// What the times of the samples are put to.
    const TIME: u64 = 1_800_000_000;
    /// What the seeds are put to.
    const SEED: u64 = 7;
    /// What the time a step took is put to, in seconds.
    const TOOK: u64 = 60;

    /// Whether `text` holds what `shape` is the shape of at `at`: `d` a digit, `h` a hex digit,
    /// and anything else itself.
    fn shaped(text: &[u8], at: usize, shape: &[u8]) -> bool {
        text.len() >= at + shape.len()
            && shape.iter().zip(&text[at..]).all(|(kind, b)| match kind {
                b'd' => b.is_ascii_digit(),
                b'h' => b.is_ascii_hexdigit(),
                _ => b == kind,
            })
    }

    /// An id of the desk: `20261124-153012-a1b2`.
    const ID: &[u8] = b"dddddddd-dddddd-hhhh";
    /// A time in a file's name: `20261124-153012`.
    const STAMP: &[u8] = b"dddddddd-dddddd";
    /// A UUID, as ComfyUI's prompts are named.
    const UUID: &[u8] = b"hhhhhhhh-hhhh-hhhh-hhhh-hhhhhhhhhhhh";

    /// `text` with the ids of the desk put as `id-1`, `id-2`… in the order `ids` met them, the
    /// times in the names of files as one (with the number a second file of the same second
    /// has), UUIDs as nothing but zeros, and the ports of the stand-ins as 0.
    fn plain(text: &str, ids: &mut Vec<String>) -> String {
        const HOST: &str = "127.0.0.1:";
        let bytes = text.as_bytes();
        let mut out = String::new();
        let mut at = 0;
        while at < bytes.len() {
            if shaped(bytes, at, UUID) {
                out.push_str("00000000-0000-0000-0000-000000000000");
                at += UUID.len();
            } else if shaped(bytes, at, ID) {
                let id = &text[at..at + ID.len()];
                let n = ids.iter().position(|one| one == id).unwrap_or_else(|| {
                    ids.push(id.to_owned());
                    ids.len() - 1
                });
                out.push_str("id-");
                out.push_str(&(n + 1).to_string());
                at += ID.len();
            } else if shaped(bytes, at, STAMP) {
                out.push_str("20300101-000000");
                at += STAMP.len();
                // the number of another file named in the same second: `-2.mp4`
                let digits = bytes[at..]
                    .iter()
                    .skip(1)
                    .take_while(|b| b.is_ascii_digit());
                let digits = digits.count();
                if bytes.get(at) == Some(&b'-')
                    && digits > 0
                    && bytes.get(at + 1 + digits) == Some(&b'.')
                {
                    at += 1 + digits;
                }
            } else if text[at..].starts_with(HOST) {
                out.push_str(HOST);
                out.push('0');
                at += HOST.len();
                while at < bytes.len() && bytes[at].is_ascii_digit() {
                    at += 1;
                }
            } else {
                let one = text[at..].chars().next().unwrap();
                out.push(one);
                at += one.len_utf8();
            }
        }
        out
    }

    /// `value` with what changes from run to run put to fixed values: the ids, the times (the
    /// fields named `…_unix` and `…_micros`), the seeds, how long each step took, and the
    /// version of the desk.
    fn settled(value: &Value, ids: &mut Vec<String>) -> Value {
        match value {
            Value::String(text) => Value::String(plain(text, ids)),
            Value::Array(items) => items.iter().map(|item| settled(item, ids)).collect(),
            Value::Object(fields) => fields
                .iter()
                .map(|(key, field)| {
                    let fixed = match (key.as_str(), field) {
                        (time, Value::Number(_)) if time.ends_with("_unix") => json!(TIME),
                        (time, Value::Number(_)) if time.ends_with("_micros") => {
                            json!(TIME * 1_000_000)
                        }
                        ("seed", Value::Number(_)) => json!(SEED),
                        ("version", Value::String(_)) => json!("0.0.0"),
                        ("took", Value::Object(steps)) => steps
                            .iter()
                            .map(|(step, took)| {
                                let took = if took.is_number() {
                                    json!(TOOK)
                                } else {
                                    took.clone()
                                };
                                (step.clone(), took)
                            })
                            .collect(),
                        _ => settled(field, ids),
                    };
                    (key.clone(), fixed)
                })
                .collect(),
            other => other.clone(),
        }
    }

    #[test]
    fn what_changes_from_run_to_run_is_put_to_fixed_values() {
        let mut ids = Vec::new();
        let answer = json!({
            "id": "20261126-224512-ab12",
            "video": "video/desk/20261126-224512-ab12-t2_00001_.mp4",
            "label": "20261126-224513-00f0",
            "prompt_id": "0b9c7c2e-6f7d-4c1a-9a51-2f6d0f1e9c3d",
            "page": "http://127.0.0.1:41234/view/video-desk/%E6%9C%AA-20261126-225250.mp4",
            "created_unix": 1_764_200_000, "phase_since_unix": 1_764_200_001,
            "created_micros": 1_764_200_000_123_456_u64,
            "seed": 123_456_789, "version": "0.1.36",
            "took": {"writing": 0.25, "waiting": null},
            "takes": [{"seed": 99, "asked_micros": 1_764_200_000_654_321_u64,
                       "video": "video/desk/20261126-224512-ab12_00001_.mp4"}],
            "instruction": "猫が振り向く", "seconds": 5,
        });
        assert_eq!(
            settled(&answer, &mut ids),
            json!({
                "id": "id-1",
                "video": "video/desk/id-1-t2_00001_.mp4",
                "label": "id-2",
                "prompt_id": "00000000-0000-0000-0000-000000000000",
                "page": "http://127.0.0.1:0/view/video-desk/%E6%9C%AA-20300101-000000.mp4",
                "created_unix": TIME, "phase_since_unix": TIME,
                "created_micros": TIME * 1_000_000,
                "seed": SEED, "version": "0.0.0",
                "took": {"writing": TOOK, "waiting": null},
                "takes": [{"seed": SEED, "asked_micros": TIME * 1_000_000,
                           "video": "video/desk/id-1_00001_.mp4"}],
                "instruction": "猫が振り向く", "seconds": 5,
            }),
            "ids are numbered in the order they are met, and kept from one answer to the next"
        );
        assert_eq!(
            plain("/api/jobs/20261126-224513-00f0/takes", &mut ids),
            "/api/jobs/id-2/takes",
            "a path names the ids the answers named"
        );
        assert_eq!(
            plain("/view/video-desk/a-20261126-225250-2.mp4", &mut ids),
            "/view/video-desk/a-20300101-000000.mp4",
            "the number of another file named in the same second goes with the time"
        );
    }

    /// What the page sends with a request.
    enum Sent {
        Nothing,
        Json(Value),
        Form(Form),
    }

    /// The samples a test takes, with the ids they named.
    #[derive(Default)]
    struct Samples {
        ids: Vec<String>,
        kept: Vec<(String, Value)>,
    }

    impl Samples {
        /// Asks the desk what the page asks, and keeps the answer as sample `name`: the request,
        /// the status, the type of what came back and, when it is JSON, what it says. Answers
        /// with what came back.
        async fn ask(
            &mut self,
            rig: &Rig,
            name: &str,
            method: &str,
            path: &str,
            sent: Sent,
        ) -> Value {
            let method = reqwest::Method::from_bytes(method.as_bytes()).unwrap();
            let request = rig.http.request(method.clone(), rig.url(path));
            let request = match sent {
                Sent::Nothing => request,
                Sent::Json(body) => request.json(&body),
                Sent::Form(form) => request.multipart(form),
            };
            let response = request.send().await.unwrap();
            let status = response.status().as_u16();
            let kind = response
                .headers()
                .get("content-type")
                .map(|kind| kind.to_str().unwrap().split(';').next().unwrap().to_owned());
            let bytes = response.bytes().await.unwrap();
            let body = if kind.as_deref() == Some("application/json") {
                serde_json::from_slice(&bytes).unwrap()
            } else {
                Value::Null
            };
            let sample = json!({
                "asked": format!("{method} {path}"),
                "status": status,
                "type": kind,
                "body": body,
            });
            assert!(NAMES.contains(&name), "{name} is listed in NAMES");
            let sample = settled(&sample, &mut self.ids);
            self.kept.push((name.to_owned(), sample));
            body
        }

        /// Keeps the jobs under `label`, as the page lists them, as sample `name`.
        async fn list(&mut self, rig: &Rig, name: &str, label: &str) -> Value {
            let path = format!("/api/jobs?label={label}");
            self.ask(rig, name, "GET", &path, Sent::Nothing).await
        }

        /// Writes the samples, with `SAMPLES=write`; else fails unless the files say the same.
        fn compare(self) {
            let write = std::env::var("SAMPLES").is_ok_and(|asked| asked == "write");
            let mut differ = Vec::new();
            for (name, sample) in &self.kept {
                let file = Path::new(DIR).join(format!("{name}.json"));
                if write {
                    let text = serde_json::to_string_pretty(sample).unwrap();
                    std::fs::write(&file, format!("{text}\n")).unwrap();
                    continue;
                }
                let kept: Option<Value> = std::fs::read_to_string(&file)
                    .ok()
                    .and_then(|text| serde_json::from_str(&text).ok());
                if kept.as_ref() != Some(sample) {
                    differ.push(name.clone());
                }
            }
            assert!(
                differ.is_empty(),
                "the desk does not answer as the samples {differ:?} say, which the page's tests answer with: \
                 write them anew (SAMPLES=write cargo test --test desk samples::), and see what changed \
                 with git diff client/src/testing/samples"
            );
        }
    }

    #[test]
    fn every_sample_is_one_a_test_compares() {
        let mut files: Vec<String> = std::fs::read_dir(DIR)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        files.sort();
        let mut named: Vec<String> = NAMES.iter().map(|name| format!("{name}.json")).collect();
        named.sort();
        assert_eq!(files, named, "the files of {DIR} are the samples of NAMES");
    }

    /// Seeds two local assets, one tagged with `default` and one untagged, ordered so `office.png`
    /// always sorts first regardless of whether both uploads land in the same second.
    async fn seed_assets(rig: &Rig) {
        let a = png(2, 1);
        let b = png(3, 1);
        let (office, other) = if video_desk::assets::id_of(&a) < video_desk::assets::id_of(&b) {
            (a, b)
        } else {
            (b, a)
        };
        rig.add_asset(other, "other.png", None).await;
        rig.add_asset(office, "office.png", Some("default")).await;
    }

    /// The samples of the pictures added to template `one` (its path), put in order and taken
    /// out.
    async fn template_pictures(rig: &Rig, samples: &mut Samples, one: &str) {
        let pictures = format!("{one}/pictures");
        let hat = Sent::Form(Form::new().part("ref", file(png(30, 20), "hat.png")));
        let given = samples
            .ask(rig, "template-pictures-added", "POST", &pictures, hat)
            .await;
        let refs = given["templates"][0]["refs"].as_array().unwrap();
        let added = refs[1]["file"].as_str().unwrap().to_owned();
        let order = Sent::Json(json!({"refs": [added, "ref1.png"]}));
        samples
            .ask(
                rig,
                "template-pictures-arranged",
                "PUT",
                &format!("{pictures}/order"),
                order,
            )
            .await;
        samples
            .ask(
                rig,
                "template-picture-removed",
                "DELETE",
                &format!("{pictures}/ref1.png"),
                Sent::Nothing,
            )
            .await;
    }

    async fn label_samples(rig: &Rig, samples: &mut Samples) -> (String, String) {
        samples
            .ask(rig, "info", "GET", "/api/info", Sent::Nothing)
            .await;
        samples
            .ask(rig, "labels", "GET", "/api/labels", Sent::Nothing)
            .await;
        samples
            .ask(rig, "assets", "GET", "/api/assets", Sent::Nothing)
            .await;
        samples
            .ask(
                rig,
                "export.none",
                "GET",
                "/api/labels/default/export",
                Sent::Nothing,
            )
            .await;
        let added = json!({"name": "解説"});
        let label = samples
            .ask(rig, "label-added", "POST", "/api/labels", Sent::Json(added))
            .await;
        let id = label["id"].as_str().unwrap().to_owned();
        let arranged_labels = Sent::Json(json!({"labels": [id, "default"]}));
        samples
            .ask(
                rig,
                "labels-arranged",
                "PUT",
                "/api/labels/order",
                arranged_labels,
            )
            .await;
        let path = format!("/api/labels/{id}");
        let renamed = Sent::Json(json!({"name": "解説 2"}));
        samples
            .ask(rig, "label-changed", "PATCH", &path, renamed)
            .await;
        (id, path)
    }

    #[tokio::test]
    #[allow(clippy::too_many_lines)]
    async fn the_answers_about_the_desk_and_its_labels_are_the_samples() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        seed_assets(&rig).await;
        let mut samples = Samples::default();
        let (id, path) = label_samples(&rig, &mut samples).await;
        // the templates of the label, taken from a still made under it
        let form = with_model("猫を白くする", "画像 A")
            .text("kind", "still")
            .text(
                "prompt",
                "Make the cat in <Picture 1> white like <Picture 2>.",
            )
            .text("label", id.clone())
            .part("base", file(png(64, 36), "frame.png"))
            .part("ref", file(png(80, 40), "white.png"));
        let job = rig.ordered(form).await;
        rig.reaches(&job, "done").await;
        let templates = format!("{path}/templates");
        let first = Sent::Json(json!({"job": job, "take": 1, "name": "白い猫"}));
        let added = samples
            .ask(&rig, "template-added", "POST", &templates, first)
            .await;
        let white = added["template"].as_str().unwrap().to_owned();
        let again = Sent::Json(json!({"job": job, "take": 1, "name": "白い猫"}));
        samples
            .ask(&rig, "refused.template-taken", "POST", &templates, again)
            .await;
        let second = Sent::Json(
            json!({"job": job, "take": 1, "name": "線", "prompt": "Thicken the lines.", "model": "画像 Q"}),
        );
        let added = samples
            .ask(&rig, "template-added.changed", "POST", &templates, second)
            .await;
        let lines = added["template"].as_str().unwrap().to_owned();
        samples
            .ask(&rig, "templates", "GET", &templates, Sent::Nothing)
            .await;
        let one = format!("{templates}/{lines}");
        let changed =
            Sent::Json(json!({"name": "線を細く", "prompt": "Thin the lines.", "model": "画像 B"}));
        samples
            .ask(&rig, "template-changed", "PATCH", &one, changed)
            .await;
        let order = Sent::Json(json!({"templates": [lines, white]}));
        let arranged = format!("{templates}/order");
        samples
            .ask(&rig, "templates-arranged", "PUT", &arranged, order)
            .await;
        // the still the templates were taken from goes first: the label lists what they make
        // alone
        let gone = |job: String| {
            let rig = &rig;
            async move {
                let path = format!("/api/jobs/{job}");
                let (status, _) = rig.send(reqwest::Method::DELETE, &path, Value::Null).await;
                assert_eq!(status, 204, "{path}");
            }
        };
        gone(job).await;
        gone(templates_ordered(&rig, &mut samples, &id, [&white, &lines]).await).await;
        template_pictures(&rig, &mut samples, &one).await;
        samples
            .ask(&rig, "template-removed", "DELETE", &one, Sent::Nothing)
            .await;
        // refine, upscale, milestone, ripple and keyframe import samples
        let (draft_id, kf_id, ripple_id) = redesign_samples(&rig, &mut samples, &id).await;
        gone(ripple_id).await;
        gone(draft_id).await;
        gone(kf_id).await;
        let refmod_form = Form::new()
            .text("name", "moka")
            .text("resolution", "1024")
            .part("ref", file(png(64, 36), "sheet.png"));
        samples
            .ask(
                &rig,
                "refmod-created",
                "POST",
                "/api/refmods",
                Sent::Form(refmod_form),
            )
            .await;
        samples
            .ask(&rig, "refmods", "GET", "/api/refmods", Sent::Nothing)
            .await;
        samples
            .ask(
                &rig,
                "refmod-updated",
                "PATCH",
                "/api/refmods/moka",
                Sent::Json(json!({"description": "Updated appearance summary."})),
            )
            .await;
        samples
            .ask(
                &rig,
                "refmod-deleted",
                "DELETE",
                "/api/refmods/moka",
                Sent::Nothing,
            )
            .await;
        samples
            .ask(
                &rig,
                "voice-voices",
                "GET",
                "/api/voice/voices",
                Sent::Nothing,
            )
            .await;
        samples
            .ask(
                &rig,
                "voice-generations",
                "GET",
                "/api/voice/generations",
                Sent::Nothing,
            )
            .await;
        samples
            .ask(
                &rig,
                "voice-speech",
                "POST",
                "/api/voice/speech",
                Sent::Json(json!({"voice_id": 1, "text": "おはよう！", "speed": 1.0})),
            )
            .await;
        samples
            .ask(&rig, "label-removed", "DELETE", &path, Sent::Nothing)
            .await;
        samples.compare();
    }

    #[tokio::test]
    async fn the_answers_about_image_desk_are_the_samples() {
        let mut rig = Rig::set_up(Setup {
            image_desk: true,
            ..Setup::default()
        })
        .await;
        let mut samples = Samples::default();
        let shelf = "/api/image-desk/finals";
        samples
            .ask(&rig, "image-desk-finals", "GET", shelf, Sent::Nothing)
            .await;
        samples
            .ask(
                &rig,
                "image-desk-characters",
                "GET",
                "/api/image-desk/characters",
                Sent::Nothing,
            )
            .await;
        samples
            .ask(
                &rig,
                "image-desk-imported",
                "POST",
                "/api/image-desk/import",
                Sent::Json(json!({"pictures": [5, 3], "label": "default"})),
            )
            .await;
        // image-desk stopped: nothing listens where the settings say it is
        rig.stop_server();
        let settings = std::fs::read_to_string(rig.path("desk.yaml")).unwrap();
        let stopped = settings.replace(
            &format!("127.0.0.1:{}\n", rig.image_desk),
            &format!("127.0.0.1:{}\n", free_port()),
        );
        std::fs::write(rig.path("desk.yaml"), stopped).unwrap();
        rig.start_server().await;
        samples
            .ask(
                &rig,
                "image-desk-finals.unreachable",
                "GET",
                shelf,
                Sent::Nothing,
            )
            .await;
        samples.compare();
    }

    #[tokio::test]
    async fn the_answers_about_image_desks_album_and_inbox_are_the_samples() {
        let rig = Rig::set_up(Setup {
            image_desk: true,
            ..Setup::default()
        })
        .await;
        let mut samples = Samples::default();
        samples
            .ask(
                &rig,
                "image-desk-labels",
                "GET",
                "/api/image-desk/labels",
                Sent::Nothing,
            )
            .await;
        samples
            .ask(
                &rig,
                "image-desk-album",
                "GET",
                "/api/image-desk/album?labels=1",
                Sent::Nothing,
            )
            .await;
        rig.set("image_desk_old", "");
        samples
            .ask(
                &rig,
                "image-desk-labels.outdated",
                "GET",
                "/api/image-desk/labels",
                Sent::Nothing,
            )
            .await;
        let frame = || {
            Sent::Form(
                Form::new()
                    .part(
                        "picture",
                        file(png(48, 32), "20261204-083000-ab12-f0077.png"),
                    )
                    .text("note", "空を夕焼けにして")
                    .text("source_job", "20261204-083000-ab12")
                    .text("source_take", "1")
                    .text("source_time", "3.2"),
            )
        };
        let inbox = "/api/image-desk/inbox";
        samples
            .ask(
                &rig,
                "image-desk-deposited.outdated",
                "POST",
                inbox,
                frame(),
            )
            .await;
        rig.clear("image_desk_old");
        samples
            .ask(&rig, "image-desk-deposited", "POST", inbox, frame())
            .await;
        rig.set("image_desk_full", "");
        samples
            .ask(&rig, "image-desk-deposited.refused", "POST", inbox, frame())
            .await;
        rig.clear("image_desk_full");
        samples.compare();
    }

    #[tokio::test]
    async fn the_answers_about_refmod_studio_are_the_samples() {
        let rig = Rig::set_up(Setup {
            offer: Offer::Stills,
            refmod_zoning: true,
            ..Setup::default()
        })
        .await;
        let mut samples = Samples::default();
        let create_form = Form::new()
            .text("name", "moka")
            .text("resolution", "1024")
            .text("auto_describe", "false")
            .part("ref", file(png(64, 36), "sheet.png"));
        let res = rig
            .http
            .post(rig.url("/api/refmods"))
            .multipart(create_form)
            .send()
            .await
            .unwrap();
        assert_eq!(res.status().as_u16(), 201);
        let rebake_form = Form::new()
            .text("resolution", "2048")
            .text("description", "Handwritten appearance summary.")
            .part("ref", file(png(80, 40), "sheet2.png"));
        samples
            .ask(
                &rig,
                "refmod-rebaked",
                "PUT",
                "/api/refmods/alt/moka",
                Sent::Form(rebake_form),
            )
            .await;
        samples
            .ask(
                &rig,
                "refmod-translated",
                "POST",
                "/api/refmod-translate",
                Sent::Json(json!({"text": "銀髪ショート・青い目", "name": "alt/moka"})),
            )
            .await;
        samples
            .ask(
                &rig,
                "cue-translated",
                "POST",
                "/api/cue-translate",
                Sent::Json(
                    json!({"text": "カメラを見て微笑む", "context": "A girl stands on stage."}),
                ),
            )
            .await;
        samples
            .ask(
                &rig,
                "refmod-decoded",
                "POST",
                "/api/refmod-decode",
                Sent::Json(json!({"name": "alt/moka"})),
            )
            .await;
        let describe_form = Form::new()
            .text("name", "moka")
            .part("ref", file(png(64, 36), "preview.png"));
        samples
            .ask(
                &rig,
                "refmod-described",
                "POST",
                "/api/refmod-describe",
                Sent::Form(describe_form),
            )
            .await;
        samples
            .ask(
                &rig,
                "refmod-cloned",
                "POST",
                "/api/refmod-clone",
                Sent::Json(json!({"name": "alt/moka", "new_name": "moka_v2"})),
            )
            .await;
        samples.compare();
    }

    async fn redesign_samples(
        rig: &Rig,
        samples: &mut Samples,
        label: &str,
    ) -> (String, String, String) {
        let draft_id = rig
            .ordered(
                words(WORDS)
                    .text("label", label.to_owned())
                    .text("steps", "2"),
            )
            .await;
        rig.reaches(&draft_id, "done").await;
        samples
            .ask(
                rig,
                "milestone",
                "PATCH",
                &format!("/api/jobs/{draft_id}"),
                Sent::Json(json!({"milestone": true})),
            )
            .await;
        samples
            .ask(
                rig,
                "refined",
                "POST",
                &format!("/api/jobs/{draft_id}/takes/1/refine"),
                Sent::Nothing,
            )
            .await;
        rig.take_reaches(&draft_id, 2, "done").await;
        samples
            .ask(
                rig,
                "upscaled",
                "POST",
                &format!("/api/jobs/{draft_id}/takes/2/upscale"),
                Sent::Nothing,
            )
            .await;
        rig.take_reaches(&draft_id, 3, "done").await;
        let kf = samples
            .ask(
                rig,
                "keyframe",
                "POST",
                "/api/jobs/keyframe",
                Sent::Form(
                    Form::new()
                        .text("label", label.to_owned())
                        .text("title", "最初のカット")
                        .part("picture", file(png(64, 36), "kf.png")),
                ),
            )
            .await;
        let kf_id = kf["id"].as_str().unwrap().to_owned();
        samples
            .ask(
                rig,
                "cutout",
                "POST",
                &format!("/api/jobs/{kf_id}/takes/1/remove-background"),
                Sent::Nothing,
            )
            .await;
        rig.take_reaches(&kf_id, 2, "done").await;
        let rippled = samples
            .ask(
                rig,
                "rippled",
                "POST",
                &format!("/api/jobs/{draft_id}/takes/1/ripple"),
                Sent::Form(
                    Form::new()
                        .text("time_1", "0.5")
                        .text("note", "赤ジャケット")
                        .part("anchor_1", file(png(64, 36), "edited.png")),
                ),
            )
            .await;
        let ripple_id = rippled["id"].as_str().unwrap().to_owned();
        rig.reaches(&ripple_id, "done").await;
        (draft_id, kf_id, ripple_id)
    }

    #[tokio::test]
    async fn the_answers_of_a_desk_of_one_model_are_the_samples() {
        let rig = Rig::new().await;
        let mut samples = Samples::default();
        samples
            .ask(&rig, "info.one", "GET", "/api/info", Sent::Nothing)
            .await;
        samples.compare();
    }

    /// Orders the words of the samples under `label`, and answers with the job's id.
    async fn order(rig: &Rig, label: &str) -> String {
        rig.ordered(words(WORDS).text("label", label.to_owned()))
            .await
    }

    /// Waits until the job under `label` is in `phase`, and keeps the list of the label as
    /// sample `name`.
    /// The flow of label `id` as it is read and kept, of the templates `two` (of 画像 A and
    /// 画像 B), a still ordered of them and one refused, and the label's jobs once it is made.
    /// The id of the still.
    async fn templates_ordered(
        rig: &Rig,
        samples: &mut Samples,
        id: &str,
        two: [&String; 2],
    ) -> String {
        let flow = format!("/api/labels/{id}/flow");
        samples.ask(rig, "flow", "GET", &flow, Sent::Nothing).await;
        let kept = Sent::Json(json!({"templates": two, "takes": 2}));
        samples.ask(rig, "flow-kept", "PUT", &flow, kept).await;
        let order = |takes: &str| {
            Form::new()
                .text("kind", "still")
                .text("label", id.to_owned())
                .text("templates", two[0].clone())
                .text("templates", two[1].clone())
                .text("takes", takes.to_owned())
                .part("base", file(png(64, 36), "frame.png"))
        };
        let ordered = Sent::Form(order("1"));
        let job = samples
            .ask(rig, "ordered.templates", "POST", "/api/jobs", ordered)
            .await;
        let refused = Sent::Form(order("9"));
        samples
            .ask(rig, "refused.templates", "POST", "/api/jobs", refused)
            .await;
        let job = job["id"].as_str().unwrap().to_owned();
        rig.reaches(&job, "done").await;
        samples.list(rig, "jobs.still-templates", id).await;
        job
    }

    async fn listed_in(rig: &Rig, samples: &mut Samples, name: &str, label: &str, phase: &str) {
        let id = rig.listed(Some(label)).await[0].clone();
        rig.reaches(&id, phase).await;
        samples.list(rig, name, label).await;
    }

    #[tokio::test]
    async fn the_answers_about_orders_are_the_samples() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let mut samples = Samples::default();
        let empty = Sent::Form(words(""));
        samples
            .ask(&rig, "refused", "POST", "/api/jobs", empty)
            .await;

        let label = rig.label("出来た").await;
        let form = Sent::Form(words(WORDS).text("label", label.clone()));
        let job = samples
            .ask(&rig, "ordered", "POST", "/api/jobs", form)
            .await;
        let id = job["id"].as_str().unwrap().to_owned();
        listed_in(&rig, &mut samples, "jobs.done", &label, "done").await;
        let path = format!("/api/jobs/{id}/takes");
        samples
            .ask(&rig, "take-added", "POST", &path, Sent::Nothing)
            .await;
        rig.take_reaches(&id, 2, "done").await;
        samples.list(&rig, "jobs.done-again", &label).await;

        let label = rig.label("失敗").await;
        rig.set("llm_down", "");
        let id = order(&rig, &label).await;
        listed_in(&rig, &mut samples, "jobs.failed", &label, "failed").await;
        rig.clear("llm_down");
        assert_eq!(rig.added(&id).await, 2, "another take");
        rig.take_reaches(&id, 2, "done").await;
        samples.list(&rig, "jobs.failed-again", &label).await;
        // the take that failed is made again, under its number
        let path = format!("/api/jobs/{id}/takes/1/retake");
        samples
            .ask(&rig, "retaken", "POST", &path, Sent::Nothing)
            .await;
        rig.take_reaches(&id, 1, "done").await;
        samples.compare();
    }

    #[tokio::test]
    async fn the_answers_about_jobs_under_way_are_the_samples() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let mut samples = Samples::default();
        let label = rig.label("書いている").await;
        rig.set("llm_hold", "");
        let for_the_prompt = order(&rig, &label).await;
        listed_in(&rig, &mut samples, "jobs.writing", &label, "writing").await;
        rig.clear("llm_hold");
        rig.reaches(&for_the_prompt, "done").await;

        let label = rig.label("順番を待つ").await;
        rig.set("hold", "");
        rig.elsewhere("other.safetensors").await;
        let for_the_gpu = order(&rig, &label).await;
        // the desk names who holds ComfyUI once it sees another prompt in the queue
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let job = rig.job(&for_the_gpu).await;
            if job["phase"] == "waiting" && job["waiting_for"] != json!([]) {
                break;
            }
            assert!(Instant::now() < deadline, "the job did not wait: {job}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        samples.list(&rig, "jobs.waiting", &label).await;
        rig.clear("hold");
        rig.reaches(&for_the_gpu, "done").await;

        let label = rig.label("作っている").await;
        rig.set("hold", "");
        let generating = order(&rig, &label).await;
        listed_in(&rig, &mut samples, "jobs.generating", &label, "generating").await;
        let label = rig.label("順番待ち").await;
        let queued = order(&rig, &label).await;
        listed_in(&rig, &mut samples, "jobs.queued", &label, "queued").await;
        let path = format!("/api/jobs/{queued}/cancel");
        samples
            .ask(&rig, "cancelled", "POST", &path, Sent::Nothing)
            .await;
        listed_in(&rig, &mut samples, "jobs.cancelled", &label, "cancelled").await;
        rig.clear("hold");
        rig.reaches(&generating, "done").await;
        samples.compare();
    }

    #[tokio::test]
    async fn the_answers_about_a_job_that_swaps_models_are_the_samples() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let mut samples = Samples::default();
        rig.set("hold", "");
        let first = rig.ordered(with_model(WORDS, "本体 A")).await;
        rig.reaches(&first, "generating").await;
        let label = rig.label("入れ替え").await;
        let form = with_model(WORDS, "本体 B").text("label", label.clone());
        let second = rig.ordered(form).await;
        rig.set("comfy_slow", "");
        rig.clear("hold");
        rig.reaches(&first, "done").await;
        // ComfyUI lets go of the first model slowly: meanwhile the job says that it swaps
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let job = rig.job(&second).await;
            if job["phase"] == "waiting" && !job["took"]["swapping"].is_null() {
                break;
            }
            assert!(Instant::now() < deadline, "the job did not swap: {job}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        samples.list(&rig, "jobs.swapping", &label).await;
        rig.set("hold", "");
        rig.clear("comfy_slow");
        let (name, phase) = ("jobs.generating-swapped", "generating");
        listed_in(&rig, &mut samples, name, &label, phase).await;
        rig.clear("hold");
        rig.reaches(&second, "done").await;
        samples.compare();
    }

    #[tokio::test]
    async fn the_answers_about_takes_of_other_models_are_the_samples() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let mut samples = Samples::default();
        let label = rig.label("モデル違い").await;
        let form = with_model(WORDS, "本体 A").text("label", label.clone());
        let id = rig.ordered(form).await;
        rig.reaches(&id, "done").await;
        let path = format!("/api/jobs/{id}/takes");
        let both = Sent::Json(json!({"models": ["本体 B", "本体 A"]}));
        samples
            .ask(&rig, "take-added.models", "POST", &path, both)
            .await;
        rig.take_reaches(&id, 2, "done").await;
        rig.take_reaches(&id, 3, "done").await;
        // takes of two models, made: 本体 A's first and third, 本体 B's second
        samples.list(&rig, "jobs.takes-models", &label).await;

        let id = rig.ordered(with_model(WORDS, "本体 A")).await;
        rig.reaches(&id, "done").await;
        let path = format!("/api/jobs/{id}/takes");
        let one = Sent::Json(json!({"model": "本体 B"}));
        samples
            .ask(&rig, "take-added.model", "POST", &path, one)
            .await;
        rig.take_reaches(&id, 2, "done").await;
        samples.compare();
    }

    #[tokio::test]
    async fn the_answers_to_changes_of_jobs_are_the_samples() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let mut samples = Samples::default();
        let first = order(&rig, "default").await;
        let second = order(&rig, "default").await;
        rig.reaches(&first, "done").await;
        rig.reaches(&second, "done").await;
        let turned = Sent::Json(json!({"jobs": [second, first]}));
        let path = "/api/labels/default/order";
        samples.ask(&rig, "order", "PUT", path, turned).await;

        rig.added(&second).await;
        rig.take_reaches(&second, 2, "done").await;
        let path = format!("/api/jobs/{second}");
        let chosen = Sent::Json(json!({"chosen": 2}));
        samples.ask(&rig, "chosen", "PATCH", &path, chosen).await;
        rig.added(&second).await;
        rig.take_reaches(&second, 3, "done").await;
        let path = format!("/api/jobs/{second}/takes/3");
        samples
            .ask(&rig, "take-deleted", "DELETE", &path, Sent::Nothing)
            .await;
        let path = format!("/api/jobs/{second}/takes/2/settle");
        samples
            .ask(&rig, "settled", "POST", &path, Sent::Nothing)
            .await;

        let path = "/api/labels/default/export";
        samples
            .ask(&rig, "export-started", "POST", path, Sent::Nothing)
            .await;
        rig.exported("default", "done").await;
        samples
            .ask(&rig, "export.done", "GET", path, Sent::Nothing)
            .await;
        samples
            .ask(&rig, "export-forgotten", "DELETE", path, Sent::Nothing)
            .await;

        let label = rig.label("移す先").await;
        let path = format!("/api/jobs/{first}");
        let moved = Sent::Json(json!({"label": label}));
        samples.ask(&rig, "moved", "PATCH", &path, moved).await;
        samples
            .ask(&rig, "deleted", "DELETE", &path, Sent::Nothing)
            .await;
        samples.compare();
    }

    #[tokio::test]
    async fn the_answers_about_pictures_are_the_samples() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let mut samples = Samples::default();
        let label = rig.label("絵つき").await;
        let form = words(WORDS)
            .text("label", label.clone())
            .part("first", file(png(32, 18), "first.png"))
            .part("ref", file(png(18, 32), "ref.png"));
        let id = rig.ordered(form).await;
        listed_in(&rig, &mut samples, "jobs.pictures", &label, "done").await;
        let path = format!("/api/jobs/{id}/pictures/first.png");
        samples
            .ask(&rig, "picture", "GET", &path, Sent::Nothing)
            .await;

        let label = rig.label("静止画").await;
        let form = words(WORDS)
            .text("label", label.clone())
            .text("kind", "still");
        let still = samples
            .ask(&rig, "ordered.still", "POST", "/api/jobs", Sent::Form(form))
            .await;
        let id = still["id"].as_str().unwrap().to_owned();
        listed_in(&rig, &mut samples, "jobs.still", &label, "done").await;
        let path = format!("/api/jobs/{id}/takes/1/still");
        samples
            .ask(&rig, "still", "GET", &path, Sent::Nothing)
            .await;
        assert_eq!(rig.added(&id).await, 2, "another take");
        rig.take_reaches(&id, 2, "done").await;
        samples.list(&rig, "jobs.still-again", &label).await;

        // a still of three steps, the second with a reference picture of its own
        let label = rig.label("段").await;
        let form = words(WORDS)
            .text("label", label.clone())
            .text("kind", "still")
            .text("step", "帽子をかぶせる")
            .part("ref", file(png(18, 32), "hat.png"))
            .text("step", "背景を夜にする");
        let id = rig.ordered(form).await;
        listed_in(&rig, &mut samples, "jobs.still-steps", &label, "done").await;
        let path = format!("/api/jobs/{id}/takes/1/midway/1");
        samples
            .ask(&rig, "midway", "GET", &path, Sent::Nothing)
            .await;

        // an asset that is not in the library
        let gone = words(WORDS).text("ref", "asset:0000000000000000");
        samples
            .ask(&rig, "refused.gone", "POST", "/api/jobs", Sent::Form(gone))
            .await;
        // the same, the picture a video begins with
        let gone = words(WORDS).text("first", "asset:0000000000000000");
        samples
            .ask(
                &rig,
                "refused.gone-first",
                "POST",
                "/api/jobs",
                Sent::Form(gone),
            )
            .await;
        samples.compare();
    }

    #[tokio::test]
    async fn the_answers_about_the_asset_library_are_the_samples() {
        let rig = Rig::new().await;
        let mut samples = Samples::default();
        // empty library under default
        let path = "/api/assets?label=default";
        samples
            .ask(&rig, "assets.none", "GET", path, Sent::Nothing)
            .await;
        // uploading an asset directly to the library under default
        let upload = Sent::Form(
            Form::new()
                .text("label", "default")
                .part("file", file(png(18, 32), "猫.png")),
        );
        let added = samples
            .ask(&rig, "asset-added", "POST", "/api/assets", upload)
            .await;
        let asset_id = added["id"].as_str().unwrap().to_owned();
        samples
            .ask(
                &rig,
                "asset-patched",
                "PATCH",
                &format!("/api/assets/{asset_id}"),
                Sent::Json(json!({"category": "pose", "tags": ["立ち姿"]})),
            )
            .await;
        samples
            .ask(&rig, "assets.label", "GET", path, Sent::Nothing)
            .await;
        samples
            .ask(
                &rig,
                "asset-removed",
                "DELETE",
                &format!("/api/assets/{asset_id}"),
                Sent::Nothing,
            )
            .await;
        samples.compare();
    }

    #[tokio::test]
    async fn the_answers_about_catalog_videos_are_the_samples() {
        let rig = Rig::new().await;
        let mut samples = Samples::default();
        let mp4 = make_sample_mp4(&rig.path("sample_catalog.mp4"));
        let upload = Sent::Form(
            Form::new()
                .part(
                    "file",
                    Part::bytes(mp4)
                        .file_name("turn.mp4")
                        .mime_str("video/mp4")
                        .unwrap(),
                )
                .text("role", "reference")
                .text("category", "dance")
                .text("tags", "ターン"),
        );
        let added = samples
            .ask(
                &rig,
                "catalog-video-added",
                "POST",
                "/api/catalog/videos",
                upload,
            )
            .await;
        let id = added["id"].as_str().unwrap().to_owned();
        samples
            .ask(
                &rig,
                "catalog-video-patched",
                "PATCH",
                &format!("/api/catalog/videos/{id}"),
                Sent::Json(json!({"name": "360度ターン", "tags": ["ターン", "全身"]})),
            )
            .await;
        samples
            .ask(
                &rig,
                "catalog-videos",
                "GET",
                "/api/catalog/videos",
                Sent::Nothing,
            )
            .await;
        samples
            .ask(
                &rig,
                "catalog-video-removed",
                "DELETE",
                &format!("/api/catalog/videos/{id}"),
                Sent::Nothing,
            )
            .await;
        samples.compare();
    }

    #[tokio::test]
    async fn the_answers_about_holding_the_queue_are_the_samples() {
        let rig = Rig::new().await;
        let mut samples = Samples::default();
        samples
            .ask(&rig, "hold", "GET", "/api/hold", Sent::Nothing)
            .await;
        // as the page holds it, until it is lifted
        let page = json!({"by": "画面", "reason": "画面から", "minutes": null});
        samples
            .ask(&rig, "hold-placed", "PUT", "/api/hold", Sent::Json(page))
            .await;
        samples
            .ask(&rig, "hold-lifted", "DELETE", "/api/hold", Sent::Nothing)
            .await;

        // an agent holds it for a while, with one take made and one waiting
        rig.set("hold", "");
        let first = order(&rig, "default").await;
        rig.reaches(&first, "generating").await;
        let second = order(&rig, "default").await;
        rig.reaches(&second, "queued").await;
        let agent = json!({"by": "render", "reason": "描画の確認", "minutes": 30});
        let (status, _) = rig.send(reqwest::Method::PUT, "/api/hold", agent).await;
        assert_eq!(status, 200);
        samples
            .ask(&rig, "hold.agent", "GET", "/api/hold", Sent::Nothing)
            .await;
        rig.clear("hold");
        let (status, _) = rig
            .send(reqwest::Method::DELETE, "/api/hold?by=render", Value::Null)
            .await;
        assert_eq!(status, 200);
        rig.reaches(&second, "done").await;
        samples.compare();
    }

    #[tokio::test]
    async fn the_answers_about_a_still_that_fails_are_the_samples() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let mut samples = Samples::default();
        // ComfyUI lacks the node of the pixel head the model is decoded by
        let label = rig.label("作れない静止画").await;
        rig.set("comfy_lacks", "QwenImage21Pixel");
        let form = words(WORDS)
            .text("kind", "still")
            .text("model", "画像 Q")
            .text("label", label.clone());
        rig.ordered(form).await;
        listed_in(&rig, &mut samples, "jobs.still-failed", &label, "failed").await;
        rig.clear("comfy_lacks");
        samples.compare();
    }

    #[tokio::test]
    async fn the_answers_about_a_still_that_differs_and_a_raw_prompt_are_the_samples() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let mut samples = Samples::default();
        // a still whose prompt still differed after it was written again: it failed, telling
        // where
        let label = rig.label("食い違う静止画").await;
        rig.set(
            "llm_check",
            &format!("{LIGHT_KEPT}\n{LIGHT_KEPT}\n{LIGHT_KEPT}\n"),
        );
        rig.ordered(still_with_pictures(WORDS).text("label", label.clone()))
            .await;
        listed_in(&rig, &mut samples, "jobs.still-differs", &label, "failed").await;
        rig.clear("llm_check");

        // a prompt without words: it is the words, used as they are
        let form = Sent::Form(Form::new().text("prompt", WORDS).text("label", "default"));
        samples
            .ask(&rig, "ordered.raw", "POST", "/api/jobs", form)
            .await;
        samples.compare();
    }

    #[tokio::test]
    async fn the_answers_about_a_video_comfyui_did_not_make_are_the_samples() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let mut samples = Samples::default();
        // ComfyUI fails the graph it is given: the video is not made
        let label = rig.label("作れなかった").await;
        rig.set("comfy_error", "");
        order(&rig, &label).await;
        listed_in(&rig, &mut samples, "jobs.failed-comfyui", &label, "failed").await;
        rig.clear("comfy_error");
        samples.compare();
    }

    #[tokio::test]
    async fn the_answers_about_turning_adopting_and_deleting_takes_are_the_samples() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let mut samples = Samples::default();
        // a card of four takes: one made, one ComfyUI could not make, one made, one in the making
        let label = rig.label("候補").await;
        let id = order(&rig, &label).await;
        rig.reaches(&id, "done").await;
        rig.set("comfy_error", "");
        let failed = rig.added(&id).await;
        rig.take_reaches(&id, failed, "failed").await;
        rig.clear("comfy_error");
        let made = rig.added(&id).await;
        rig.take_reaches(&id, made, "done").await;
        rig.set("hold", "");
        let making = rig.added(&id).await;
        rig.take_reaches(&id, making, "generating").await;
        samples.list(&rig, "jobs.takes", &label).await;
        rig.clear("hold");
        rig.take_reaches(&id, making, "done").await;
        samples.list(&rig, "jobs.takes-made", &label).await;
        // the third is adopted
        let path = format!("/api/jobs/{id}");
        let chosen = Sent::Json(json!({"chosen": made}));
        samples
            .ask(&rig, "chosen.third", "PATCH", &path, chosen)
            .await;
        // another take is deleted in the making while ComfyUI does not answer: it is stopped first
        rig.set("hold", "");
        let fifth = rig.added(&id).await;
        rig.take_reaches(&id, fifth, "generating").await;
        samples
            .list(&rig, "jobs.takes-adopted-making", &label)
            .await;
        rig.set("comfy_stop_hold", "");
        let path = format!("/api/jobs/{id}/takes/{fifth}");
        samples
            .ask(&rig, "take-stopping", "DELETE", &path, Sent::Nothing)
            .await;
        samples.list(&rig, "jobs.takes-stopping", &label).await;
        rig.clear("comfy_stop_hold");
        rig.clear("hold");
        rig.take_goes(&id, fifth).await;
        samples.list(&rig, "jobs.takes-adopted", &label).await;
        // the takes go: one that is not adopted, the adopted one, and all but the last
        for n in [failed, made] {
            assert_eq!(rig.delete_take(&id, &n.to_string()).await.0, 204);
        }
        samples.list(&rig, "jobs.takes-unadopted", &label).await;
        assert_eq!(rig.delete_take(&id, &making.to_string()).await.0, 204);
        samples.list(&rig, "jobs.takes-one-left", &label).await;

        // a card of four takes, all made, the second of them adopted
        let label = rig.label("キーボード").await;
        let id = order(&rig, &label).await;
        rig.reaches(&id, "done").await;
        for _ in 0..3 {
            let n = rig.added(&id).await;
            rig.take_reaches(&id, n, "done").await;
        }
        samples.list(&rig, "jobs.takes-all-made", &label).await;
        let path = format!("/api/jobs/{id}");
        let chosen = Sent::Json(json!({"chosen": 2}));
        samples
            .ask(&rig, "chosen.second", "PATCH", &path, chosen)
            .await;
        samples.compare();
    }

    #[tokio::test]
    async fn the_answers_about_jobs_given_more_takes_are_the_samples() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let mut samples = Samples::default();
        // a video of three takes, all made: none adopted, and then the second
        let label = rig.label("三本").await;
        let id = order(&rig, &label).await;
        rig.reaches(&id, "done").await;
        for _ in 0..2 {
            let n = rig.added(&id).await;
            rig.take_reaches(&id, n, "done").await;
        }
        samples.list(&rig, "jobs.three-takes", &label).await;
        assert_eq!(rig.choose(&id, json!(2)).await.0, 200);
        samples.list(&rig, "jobs.three-takes-chosen", &label).await;

        // two takes added while the prompt is being written
        let label = rig.label("書いている間").await;
        rig.set("llm_hold", "");
        let id = order(&rig, &label).await;
        rig.reaches(&id, "writing").await;
        for _ in 0..2 {
            rig.added(&id).await;
        }
        samples.list(&rig, "jobs.writing-takes", &label).await;
        rig.clear("llm_hold");
        rig.take_reaches(&id, 3, "done").await;

        // a still of three takes, the third of a seed of its own; three more, two of them
        // stopped in the making, which then go; the fourth is adopted
        let label = rig.label("静止画の候補").await;
        let form = words(WORDS)
            .text("label", label.clone())
            .text("kind", "still");
        let id = rig.ordered(form).await;
        rig.reaches(&id, "done").await;
        let n = rig.added(&id).await;
        rig.take_reaches(&id, n, "done").await;
        let (status, _) = rig.add_take(&id, Some(77)).await;
        assert_eq!(status, 201);
        rig.take_reaches(&id, 3, "done").await;
        samples.list(&rig, "jobs.still-takes", &label).await;
        let n = rig.added(&id).await;
        rig.take_reaches(&id, n, "done").await;
        rig.set("hold", "");
        let making = rig.added(&id).await;
        rig.take_reaches(&id, making, "generating").await;
        let waiting = rig.added(&id).await;
        samples.list(&rig, "jobs.still-takes-making", &label).await;
        let path = format!("/api/jobs/{id}/cancel");
        assert_eq!(
            rig.send(reqwest::Method::POST, &path, Value::Null).await.0,
            200
        );
        for n in [making, waiting] {
            rig.take_reaches(&id, n, "cancelled").await;
        }
        samples.list(&rig, "jobs.still-takes-stopped", &label).await;
        rig.clear("hold");
        for n in [making, waiting] {
            assert_eq!(rig.delete_take(&id, &n.to_string()).await.0, 204);
        }
        let path = format!("/api/jobs/{id}");
        let chosen = Sent::Json(json!({"chosen": 4}));
        samples
            .ask(&rig, "chosen.still-fourth", "PATCH", &path, chosen)
            .await;
        samples.compare();
    }

    /// Orders the words of the samples under `label`, and gives the job takes until it has
    /// `takes` of them, each made: answers with its id.
    async fn made_takes(rig: &Rig, label: &str, takes: u64) -> String {
        let id = order(rig, label).await;
        rig.reaches(&id, "done").await;
        for _ in 1..takes {
            let n = rig.added(&id).await;
            rig.take_reaches(&id, n, "done").await;
        }
        id
    }

    #[tokio::test]
    async fn the_answers_about_adopting_and_settling_on_takes_are_the_samples() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let mut samples = Samples::default();
        let adopt = |n: u64| Sent::Json(json!({"chosen": n}));

        // three takes made: the second adopted, and then the third
        let label = rig.label("見比べる").await;
        let id = made_takes(&rig, &label, 3).await;
        samples.list(&rig, "jobs.takes-three", &label).await;
        let path = format!("/api/jobs/{id}");
        samples
            .ask(&rig, "chosen.three-second", "PATCH", &path, adopt(2))
            .await;
        samples
            .ask(&rig, "chosen.three-third", "PATCH", &path, adopt(3))
            .await;

        // four takes made: a fifth in the making, and made; the second and the third adopted
        // in a row
        let label = rig.label("五本目").await;
        let id = made_takes(&rig, &label, 4).await;
        rig.set("hold", "");
        let fifth = rig.added(&id).await;
        rig.take_reaches(&id, fifth, "generating").await;
        samples.list(&rig, "jobs.takes-fifth-making", &label).await;
        rig.clear("hold");
        rig.take_reaches(&id, fifth, "done").await;
        samples.list(&rig, "jobs.takes-five", &label).await;
        let path = format!("/api/jobs/{id}");
        samples
            .ask(&rig, "chosen.five-second", "PATCH", &path, adopt(2))
            .await;
        samples
            .ask(&rig, "chosen.five-third", "PATCH", &path, adopt(3))
            .await;

        // four takes made: the third adopted
        let label = rig.label("三本目").await;
        let id = made_takes(&rig, &label, 4).await;
        let path = format!("/api/jobs/{id}");
        samples
            .ask(&rig, "chosen.four-third", "PATCH", &path, adopt(3))
            .await;

        // four takes made, settled on the second; one more made, two in the making, and settled
        // on the second again: the one under way is stopped first, and goes once it is
        let label = rig.label("本採用").await;
        let id = made_takes(&rig, &label, 4).await;
        let settle = format!("/api/jobs/{id}/takes/2/settle");
        samples
            .ask(&rig, "settled.second", "POST", &settle, Sent::Nothing)
            .await;
        let more = rig.added(&id).await;
        rig.take_reaches(&id, more, "done").await;
        samples.list(&rig, "jobs.settled-one-more", &label).await;
        rig.set("hold", "");
        let making = rig.added(&id).await;
        rig.take_reaches(&id, making, "generating").await;
        rig.added(&id).await;
        samples.list(&rig, "jobs.settled-two-making", &label).await;
        rig.set("comfy_stop_hold", "");
        samples
            .ask(&rig, "settled.stopping", "POST", &settle, Sent::Nothing)
            .await;
        rig.clear("comfy_stop_hold");
        rig.clear("hold");
        rig.take_goes(&id, making).await;
        samples.list(&rig, "jobs.settled-alone", &label).await;

        // a job in the making is deleted: it stays until it is stopped, and then goes
        let label = rig.label("消す").await;
        rig.set("hold", "");
        let id = order(&rig, &label).await;
        rig.reaches(&id, "generating").await;
        rig.set("comfy_stop_hold", "");
        let path = format!("/api/jobs/{id}");
        samples
            .ask(&rig, "deleted.making", "DELETE", &path, Sent::Nothing)
            .await;
        samples.list(&rig, "jobs.deleting", &label).await;
        rig.clear("comfy_stop_hold");
        rig.clear("hold");
        let deadline = Instant::now() + Duration::from_secs(30);
        while !rig.listed(Some(&label)).await.is_empty() {
            assert!(Instant::now() < deadline, "the job stays");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        samples.compare();
    }

    #[tokio::test]
    async fn the_answers_about_exports_and_refusals_are_the_samples() {
        let rig = Rig::set_up(Setup {
            ffmpeg: Ffmpeg::Held,
            ..Setup::default()
        })
        .await;
        let mut samples = Samples::default();
        let label = rig.label("書き出し").await;
        let id = order(&rig, &label).await;
        rig.reaches(&id, "done").await;
        let path = format!("/api/labels/{label}/export");

        // hold ffmpeg while joining so a second export is refused, then rename the label to
        // produce a deterministic export failure
        rig.set("ffmpeg_hold", "");
        rig.export(&label).await;
        let deadline = Instant::now() + Duration::from_secs(10);
        while !rig.path("ffmpeg_began").exists() {
            assert!(Instant::now() < deadline, "ffmpeg did not start");
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        samples
            .ask(&rig, "refused.export-running", "POST", &path, Sent::Nothing)
            .await;
        let label_path = format!("/api/labels/{label}");
        let (status, _) = rig
            .send(
                reqwest::Method::PATCH,
                &label_path,
                json!({"name": "書き出し 2"}),
            )
            .await;
        assert_eq!(status, 200);
        rig.clear("ffmpeg_hold");
        rig.exported(&label, "failed").await;
        samples
            .ask(&rig, "export.failed", "GET", &path, Sent::Nothing)
            .await;

        // renaming a label to another label's name is refused
        let taken = Sent::Json(json!({"name": "未分類"}));
        samples
            .ask(&rig, "refused.name-taken", "PATCH", &label_path, taken)
            .await;
        samples.compare();
    }
}

/// A still of steps: each step after the first changes the picture the one before made, in one
/// graph for each take.
mod steps {
    use super::*;

    /// A still that changes a picture in three steps: its own words and reference picture, then
    /// two more steps, the first of them with a reference picture of its own.
    pub(super) fn three(base: bool) -> Form {
        let first = still("猫の毛を白くする")
            .text("seed", "42")
            .part("ref", file(png(80, 40), "帽子.png"));
        let first = if base {
            first.part("base", file(png(64, 36), "frame.png"))
        } else {
            first
        };
        first
            .text("step", "帽子をかぶせる")
            .part("ref", file(png(40, 40), "海.png"))
            .text("step", "背景を夜にする")
    }

    /// The prefixes the graph ComfyUI was sent last saves under, in their order.
    fn saved_as(graph: &Value) -> Vec<String> {
        let nodes = graph.as_object().unwrap().values();
        let mut saves: Vec<String> = nodes
            .filter(|node| node["class_type"] == "SaveImage")
            .map(|node| {
                node["inputs"]["filename_prefix"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        saves.sort();
        saves
    }

    /// The prefixes a graph of three steps saves take `stem` under, in their order.
    fn three_saves(stem: &str) -> [String; 3] {
        ["", "_step1", "_step2"].map(|after| format!(".video-desk/{stem}{after}"))
    }

    /// The prompts the conditionings of the graph ComfyUI was sent last carry.
    fn prompts(graph: &Value) -> Vec<String> {
        let nodes = graph.as_object().unwrap().values();
        let mut said: Vec<String> = nodes
            .filter(|node| node["class_type"] == "MiniMaxH3ImageConditioning")
            .map(|node| node["inputs"]["prompt"].as_str().unwrap().to_owned())
            .collect();
        said.sort();
        said
    }

    #[tokio::test]
    async fn a_still_of_three_steps_has_each_written_and_is_made_in_one_graph_with_its_pictures_on_the_way()
     {
        let rig = Rig::stills().await;
        let id = rig.ordered(three(true)).await;
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["instruction"], "猫の毛を白くする");
        assert_eq!(job["pictures"]["refs"][0]["file"], "ref1.png");
        let steps = job["steps"].as_array().unwrap();
        assert_eq!(steps.len(), 2, "{job}");
        assert_eq!(steps[0]["instruction"], "帽子をかぶせる");
        let sea_asset = video_desk::assets::id_of(&png(40, 40));
        assert_eq!(
            steps[0]["refs"],
            json!([{"file": "step2-ref1.png", "width": 40, "height": 40, "name": "海.png", "asset": sea_asset}])
        );
        assert_eq!(steps[1]["instruction"], "背景を夜にする");
        assert_eq!(steps[1]["refs"], json!([]));

        // the LLM writes each step apart, told of the picture the step before makes, which it
        // is not shown, and shown the step's own reference pictures
        let asked = rig.posts("llm", "/v1/chat/completions");
        let kinds: Vec<&Value> = asked.iter().map(|asked| &asked["asked"]).collect();
        assert_eq!(kinds, ["still_prompt", "prompt_check"].repeat(3));
        assert_eq!(
            asked[2]["texts"],
            json!([
                "The picture to change, <Picture 1> (the user calls it 前の段の絵): it is not shown \
                 here. It is the picture the steps before this one made.",
                "Reference image <Picture 2> (the user calls it 設定画 or 設定画1):",
                "The request:\n帽子をかぶせる"
            ])
        );
        assert_eq!(
            asked[2]["images"].as_array().unwrap().len(),
            1,
            "not 元画像"
        );
        assert_eq!(asked[4]["texts"].as_array().unwrap().len(), 2);
        assert_eq!(asked[4]["images"], json!([]));
        assert_eq!(
            steps[0]["prompt"],
            "<Picture 1> shows the thing 1. <Picture 2> shows the thing 2. Make it: 帽子をかぶせる. \
             It looks new. Keep the light. Everything else stays."
        );
        assert!(steps[0].get("gist").is_none());
        assert!(steps[1].get("gist").is_none());

        // one graph: a conditioning for each step, a picture saved for each
        let graph = rig.graph();
        let mut written = vec![
            job["prompt"].as_str().unwrap().to_owned(),
            steps[0]["prompt"].as_str().unwrap().to_owned(),
            steps[1]["prompt"].as_str().unwrap().to_owned(),
        ];
        written.sort();
        assert_eq!(prompts(&graph), written);
        assert_eq!(saved_as(&graph), three_saves(&id));
        assert_eq!(
            rig.uploaded().len(),
            3,
            "the picture, the reference pictures"
        );

        // the take's still is the last step's picture; those on the way are kept and served
        assert_eq!(job["video"], "still.png");
        let take = &job["takes"][0];
        assert_eq!(
            take["midway"],
            json!(["still-step1.png", "still-step2.png"])
        );
        for (k, served) in [("1", 200), ("2", 200), ("3", 404), ("0", 404), ("x", 404)] {
            let path = format!("/api/jobs/{id}/takes/1/midway/{k}");
            let (status, kind, _) = rig.fetched(&path).await;
            assert_eq!(status, served, "{k}");
            assert!(served == 404 || kind == "image/png", "{k}: {kind}");
        }

        // a take added is made in all the steps, from the prompts written once
        let n = rig.added(&id).await;
        let take = rig.take_reaches(&id, n, "done").await;
        assert_eq!(
            rig.posts("llm", "/v1/chat/completions").len(),
            6,
            "the LLM is not asked"
        );
        assert_eq!(take["midway"].as_array().unwrap().len(), 2, "{take}");
        assert_eq!(prompts(&rig.graph()), written);
        assert_eq!(saved_as(&rig.graph()), three_saves(&takes::stem(&id, n)));
    }

    #[tokio::test]
    async fn steps_after_a_still_from_words_change_a_picture_the_llm_is_not_shown() {
        let rig = Rig::stills().await;
        let id = rig.ordered(three(false).text("shape", "tall")).await;
        let job = rig.reaches(&id, "done").await;
        let asked = rig.posts("llm", "/v1/chat/completions");
        let written: Vec<&Value> = asked
            .iter()
            .filter(|asked| asked["asked"] == "still_prompt")
            .collect();
        assert_eq!(written.len(), 3, "{asked:?}");
        assert_eq!(
            written[0]["texts"][0], "Frame: 9:16, portrait.",
            "the first step is made from words"
        );
        assert_eq!(
            written[1]["texts"],
            json!([
                "The picture to change, <Picture 1> (the user calls it 前の段の絵): it is not shown \
                 here. It is the picture the steps before this one made.",
                "Reference image <Picture 2> (the user calls it 設定画 or 設定画1):",
                "The request:\n帽子をかぶせる"
            ])
        );
        assert_eq!(written[1]["images"].as_array().unwrap().len(), 1);
        assert_eq!(written[2]["images"], json!([]));
        assert_eq!(job["shape"], "tall");
        assert_eq!(job["takes"][0]["midway"].as_array().unwrap().len(), 2);
        assert_eq!(rig.graph()["115"]["class_type"], "ResolutionSelector");
    }

    #[tokio::test]
    async fn a_still_of_one_step_is_asked_for_and_written_down_as_before() {
        let rig = Rig::stills().await;
        let form = still("猫の毛を白くする")
            .part("base", file(png(64, 36), "frame.png"))
            .part("ref", file(png(80, 40), "hat.png"));
        let id = rig.ordered(form).await;
        rig.reaches(&id, "done").await;
        let record = restart::record(&rig, &id);
        assert!(record.get("steps").is_none(), "{record}");
        assert!(record["takes"][0].get("midway").is_none(), "{record}");
        assert_eq!(saved_as(&rig.graph()), [format!(".video-desk/{id}")]);
        assert!(rig.path(&format!("state/jobs/{id}/still.png")).is_file());
    }

    #[tokio::test]
    async fn a_still_of_steps_made_again_leaves_nothing_of_the_making_before() {
        let rig = Rig::stills().await;
        rig.set("comfy_error", "");
        let id = rig.ordered(three(true)).await;
        rig.take_reaches(&id, 1, "failed").await;
        rig.clear("comfy_error");
        let (status, job) = rig.retake(&id, 1).await;
        assert_eq!(status, 200, "{job}");
        let take = rig.take_reaches(&id, 1, "done").await;
        assert_eq!(
            take["midway"],
            json!(["still-step1.png", "still-step2.png"])
        );
        let dir = rig.path(&format!("state/jobs/{id}"));
        for name in ["still.png", "still-step1.png", "still-step2.png"] {
            assert!(dir.join(name).is_file(), "{name} fetched locally");
        }
    }

    #[tokio::test]
    async fn a_still_of_steps_goes_on_from_where_it_was_after_a_restart() {
        let mut rig = Rig::stills().await;
        rig.set("hold", "");
        let id = rig.ordered(three(true)).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        rig.kill_server(KILL);
        rig.start_server().await;
        rig.clear("hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(rig.posts("comfyui", "/prompt").len(), 1, "queued once");
        assert_eq!(
            job["takes"][0]["midway"].as_array().unwrap().len(),
            2,
            "{job}"
        );
        assert_eq!(rig.posts("llm", "/v1/chat/completions").len(), 6);
    }

    #[tokio::test]
    async fn the_pictures_on_the_way_go_where_the_still_goes() {
        let rig = Rig::set_up(Setup {
            offer: Offer::Stills,
            clean_comfyui: true,
            ..Setup::default()
        })
        .await;
        // kept locally in the job directory: gone with their take, with the takes that are
        // let go when one is settled on, and with their job
        let id = rig.ordered(three(true)).await;
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["video"], "still.png");
        assert_eq!(
            job["takes"][0]["midway"],
            json!(["still-step1.png", "still-step2.png"])
        );
        let dir = rig.path("state/jobs").join(&id);
        for name in [
            "still.png",
            "still-step1.png",
            "still-step2.png",
            "step2-ref1.png",
        ] {
            assert!(dir.join(name).is_file(), "{name} lies in the job directory");
        }
        let second = rig.added(&id).await;
        let take2 = rig.take_reaches(&id, second, "done").await;
        assert_eq!(
            take2["midway"],
            json!([
                format!("still-{second}-step1.png"),
                format!("still-{second}-step2.png")
            ])
        );
        // clean_comfyui removes the ComfyUI history entry once the take finishes
        let prompt = take2["prompt_id"].as_str().unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while rig.history(prompt).await != json!({}) {
            assert!(Instant::now() < deadline, "{}", rig.history(prompt).await);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let (status, kind, _) = rig
            .fetched(&format!("/api/jobs/{id}/takes/{second}/midway/2"))
            .await;
        assert_eq!((status, kind.as_str()), (200, "image/png"));
        let third = rig.added(&id).await;
        rig.take_reaches(&id, third, "done").await;
        let (status, _) = rig.delete_take(&id, &third.to_string()).await;
        assert_eq!(status, 204);
        for name in [
            format!("still-{third}.png"),
            format!("still-{third}-step1.png"),
            format!("still-{third}-step2.png"),
        ] {
            assert!(!dir.join(&name).exists(), "{name} went with its take");
        }
        let (status, _) = rig.settle(&id, &second.to_string()).await;
        assert_eq!(status, 200);
        for name in ["still.png", "still-step1.png", "still-step2.png"] {
            assert!(!dir.join(name).exists(), "{name} went on settle");
        }
        assert!(dir.join(format!("still-{second}-step1.png")).is_file());
        let (status, _) = rig.delete_job(&id).await;
        assert_eq!(status, 204);
        assert!(!dir.exists(), "job directory removed on delete");
    }

    #[tokio::test]
    async fn orders_of_steps_that_cannot_be_made_are_refused_with_the_reason() {
        let rig = Rig::stills().await;
        let refused = |form: Form| async {
            let (status, answer) = rig.order(form).await;
            assert_eq!(status, 400, "{answer}");
            answer
        };
        let mut nine = still("一段目");
        for n in 2..=9 {
            nine = nine.text("step", format!("{n}段目"));
        }
        let answer = refused(nine).await;
        assert_eq!(answer["error"], "too_many_steps", "{answer}");
        let answer = refused(still("一段目").text("step", " ").text("step", "三段目")).await;
        assert_eq!(answer["error"], "step_empty", "{answer}");
        assert_eq!(answer["message"], "step 2 says nothing");
        // a step of pictures alone says nothing as well
        for words in ["", " "] {
            let form = still("一段目")
                .text("step", "二段目")
                .text("step", words)
                .part("ref", file(png(8, 8), "a.png"));
            let answer = refused(form).await;
            assert_eq!(answer["error"], "step_empty", "{answer}");
            assert_eq!(answer["message"], "step 3 says nothing");
        }
        let mut full = still("一段目").text("step", "二段目");
        for n in 0..8 {
            full = full.part("ref", file(png(8, 8), &format!("{n}.png")));
        }
        let answer = refused(full).await;
        assert_eq!(answer["error"], "too_many_refs", "{answer}");
        assert_eq!(answer["message"], "step 2: at most 7 reference pictures");
        let answer = refused(words("一段目").text("step", "二段目")).await;
        assert_eq!(answer["error"], "steps_not_offered", "{answer}");
        let answer = refused(still("一段目").text("raw", "true").text("step", "二段目")).await;
        assert_eq!(answer["error"], "steps_worded", "{answer}");
        let (_, info) = rig.get("/api/info").await;
        assert_eq!(info["max_steps"], 8);
    }
}

mod template_orders {
    use super::*;
    use reqwest::Method;

    /// Keeps templates for `label` as the desk keeps them, each `(id, name,
    /// image model)` with the prompt `Change <Picture 1> by <id>.`; the first and `t3` with a
    /// reference picture of their own.
    fn keep(rig: &Rig, label: &str, templates: &[(&str, &str, &str)]) {
        let home = rig.path("state/phrases");
        let kept: Vec<Value> = templates
            .iter()
            .enumerate()
            .map(|(n, (id, name, model))| {
                let unet = if *model == "画像 A" {
                    "image-a.safetensors"
                } else {
                    "image-b.safetensors"
                };
                let refs = if n == 0 || *id == "t3" {
                    let dir = home.join(label).join(id);
                    std::fs::create_dir_all(&dir).unwrap();
                    std::fs::write(dir.join("ref1.png"), png(40, 40)).unwrap();
                    std::fs::write(dir.join("ref1.thumb.jpg"), png(8, 8)).unwrap();
                    json!([{"file": "ref1.png", "width": 40, "height": 40, "name": "hat.png"}])
                } else {
                    json!([])
                };
                json!({"id": id, "name": name, "text": format!("Change <Picture 1> by {id}."),
                       "model": {"name": model, "unet": unet}, "refs": refs})
            })
            .collect();
        std::fs::create_dir_all(&home).unwrap();
        let file = home.join(format!("{label}.json"));
        std::fs::write(file, json!({"phrases": kept}).to_string()).unwrap();
    }

    /// Three templates of `label`: two of 画像 A, then one of 画像 B.
    fn three(rig: &Rig, label: &str) {
        let kept = [
            ("t1", "一", "画像 A"),
            ("t2", "二", "画像 A"),
            ("t3", "三", "画像 B"),
        ];
        keep(rig, label, &kept);
    }

    /// An order of the templates `ids`, in `takes` takes, under `label`, of a picture.
    fn of(ids: &[&str], takes: u32, label: &str) -> Form {
        let mut form = Form::new()
            .text("kind", "still")
            .text("label", label.to_owned())
            .text("takes", takes.to_string())
            .part("base", file(png(64, 36), "frame.png"));
        for id in ids {
            form = form.text("templates", (*id).to_owned());
        }
        form
    }

    /// The graphs ComfyUI was sent, in their order.
    fn graphs(rig: &Rig) -> Vec<Value> {
        let posts = rig.posts("comfyui", "/prompt").into_iter();
        posts.map(|post| post["prompt"].clone()).collect()
    }

    /// What a graph saves its pictures under, and the prompts it gives, in their order.
    fn saves(graph: &Value) -> Vec<String> {
        let mut saves: Vec<String> = (graph.as_object().unwrap().values())
            .filter_map(|node| node["inputs"]["filename_prefix"].as_str())
            .map(str::to_owned)
            .collect();
        saves.sort();
        saves
    }

    fn prompts(graph: &Value) -> Vec<String> {
        let mut said: Vec<String> = (graph.as_object().unwrap().values())
            .filter_map(|node| node["inputs"]["prompt"].as_str())
            .map(str::to_owned)
            .collect();
        said.sort();
        said
    }

    /// Waits until take `n` of a job has made the parts before its last and waits for ComfyUI
    /// to let go of the model of the first.
    async fn between_parts(rig: &Rig, id: &str, n: u64) -> Value {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let take = rig.take(id, n).await;
            let midway = take["midway"].as_array().map_or(0, Vec::len);
            if midway == 2 && take["phase"] == "waiting" {
                return take;
            }
            assert!(Instant::now() < deadline, "{take}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    #[tokio::test]
    async fn a_still_of_templates_is_made_take_after_take_and_part_after_part_without_the_llm() {
        let rig = Rig::stills().await;
        three(&rig, "default");
        let (status, job) = rig.order(of(&["t1", "t2", "t3"], 2, "default")).await;
        assert_eq!(status, 201, "{job}");
        let id = job["id"].as_str().unwrap().to_owned();
        assert_eq!(job["templates"], json!(["t1", "t2", "t3"]));
        assert_eq!(job["wording"], "given");
        assert_eq!(
            (&job["instruction"], &job["prompt"]),
            (&json!("一"), &json!("Change <Picture 1> by t1."))
        );
        assert_eq!(job["image_model"]["name"], "画像 A");
        assert_eq!(job["pictures"]["refs"][0]["file"], "ref1.png");
        let steps = job["steps"].as_array().unwrap();
        let told: Vec<(&Value, &Value, &Value)> = steps
            .iter()
            .map(|step| {
                (
                    &step["instruction"],
                    &step["prompt"],
                    &step["model"]["name"],
                )
            })
            .collect();
        assert_eq!(
            told,
            [
                (
                    &json!("二"),
                    &json!("Change <Picture 1> by t2."),
                    &json!("画像 A")
                ),
                (
                    &json!("三"),
                    &json!("Change <Picture 1> by t3."),
                    &json!("画像 B")
                ),
            ]
        );
        // what the order took is the job's: the templates change and go afterwards
        let gone = [("t3", "三", "画像 A")];
        keep(&rig, "default", &gone);
        let kept = rig.path("state/phrases/default.json");
        let text = std::fs::read_to_string(&kept).unwrap();
        std::fs::write(&kept, text.replace("by t3.", "by another.")).unwrap();

        rig.take_reaches(&id, 2, "done").await;
        assert!(rig.posts("llm", "/v1/chat/completions").is_empty());
        // each take in two parts, one after the other: the first model is let go of between
        let graphs = graphs(&rig);
        assert_eq!(graphs.len(), 4);
        let a = "image-a.safetensors";
        let b = "image-b.safetensors";
        assert_eq!(rig.swaps(), ["free", a, "free", b, "free", a, "free", b]);
        assert_eq!(rig.most_held(), "1");
        let second = format!("{id}-t2");
        for (graph, stem) in [(&graphs[0], &id), (&graphs[2], &second)] {
            assert_eq!(
                saves(graph),
                [
                    format!(".video-desk/{stem}_step1"),
                    format!(".video-desk/{stem}_step2")
                ]
            );
            assert_eq!(
                prompts(graph),
                ["Change <Picture 1> by t1.", "Change <Picture 1> by t2."]
            );
        }
        // the second part changes what the first saved, uploaded to ComfyUI input, from its own seed
        for (graph, stem, n) in [(&graphs[1], &id, 1), (&graphs[3], &second, 2)] {
            assert_eq!(saves(graph), [format!(".video-desk/{stem}")]);
            assert_eq!(prompts(graph), ["Change <Picture 1> by t3."]);
            let handed = graph["load_1"]["inputs"]["image"].as_str().unwrap();
            assert!(
                handed.starts_with("video-desk-")
                    && std::path::Path::new(handed)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("png")),
                "handed uploaded image: {handed}"
            );
            assert_eq!(
                graph["load_2"]["class_type"], "LoadImage",
                "its own picture"
            );
            assert!(graph.get("load_3").is_none());
            let seed = rig.take(&id, n).await["seed"].as_u64().unwrap();
            assert_eq!(graph["131"]["inputs"]["noise_seed"], seed + 2);
        }
        let take = rig.take(&id, 1).await;
        assert_eq!(take["video"], "still.png");
        for k in [1, 2] {
            let path = format!("/api/jobs/{id}/takes/1/midway/{k}");
            assert_eq!(rig.fetched(&path).await.0, 200, "{path}");
        }
        assert_eq!(
            take["midway"],
            json!(["still-step1.png", "still-step2.png"])
        );
        // the first part's entry left the history with it: the take leaves one
        let first = rig.posts("comfyui", "/prompt")[0]["prompt_id"].clone();
        assert_eq!(rig.history(first.as_str().unwrap()).await, json!({}));

        added_as_ordered(&rig, &id).await;
    }

    /// Another take of a still of templates whose third template, of 画像 B, was changed since:
    /// it is made as it was ordered, and in no other model.
    async fn added_as_ordered(rig: &Rig, id: &str) {
        let n = rig.added(id).await;
        rig.take_reaches(id, n, "done").await;
        let graphs = graphs(rig);
        let last = &graphs[5];
        assert_eq!(prompts(last), ["Change <Picture 1> by t3."], "{last}");
        let unet = &last["136"]["inputs"]["unet_name"];
        assert_eq!(unet, "image-b.safetensors", "{last}");
        let path = format!("/api/jobs/{id}/takes");
        let (status, refused) = rig
            .send(Method::POST, &path, json!({"model": "画像 B"}))
            .await;
        assert_eq!(status, 409, "{refused}");
        assert_eq!(refused["error"], "models_of_templates", "{refused}");
    }

    #[tokio::test]
    async fn templates_of_one_model_are_made_in_one_graph() {
        let rig = Rig::stills().await;
        three(&rig, "default");
        let id = rig.ordered(of(&["t1", "t2"], 1, "default")).await;
        rig.reaches(&id, "done").await;
        assert_eq!(graphs(&rig).len(), 1);
        assert_eq!(
            saves(&rig.graph()),
            [
                format!(".video-desk/{id}"),
                format!(".video-desk/{id}_step1")
            ]
        );
        assert_eq!(rig.swaps(), ["free", "image-a.safetensors"]);
    }

    #[tokio::test]
    async fn a_take_of_templates_goes_on_after_kills_between_its_parts_and_in_one() {
        let mut rig = Rig::stills().await;
        three(&rig, "default");
        rig.set("comfy_slow", "");
        let id = rig.ordered(of(&["t1", "t2", "t3"], 1, "default")).await;
        let take = between_parts(&rig, &id, 1).await;
        assert_eq!(take["prompt_id"], Value::Null, "{take}");
        rig.kill_server(KILL);
        rig.start_server().await;
        rig.set("hold", "");
        rig.clear("comfy_slow");
        while graphs(&rig).len() < 2 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        rig.reaches(&id, "generating").await;
        rig.kill_server(KILL);
        rig.start_server().await;
        rig.clear("hold");
        let job = rig.reaches(&id, "done").await;
        let graphs = graphs(&rig);
        assert_eq!(graphs.len(), 2, "each part queued once");
        assert_eq!(prompts(&graphs[1]), ["Change <Picture 1> by t3."]);
        assert_eq!(job["takes"][0]["midway"].as_array().unwrap().len(), 2);
        assert_eq!(job["video"], "still.png");
    }

    #[tokio::test]
    async fn a_take_of_templates_that_fails_in_a_part_says_where_and_leaves_nothing_on_the_way() {
        let rig = Rig::stills().await;
        three(&rig, "default");
        let id = rig.ordered(of(&["t1", "t2", "t3"], 2, "default")).await;
        // ComfyUI refuses the second part of the first take alone
        rig.set("comfy_unlisted", &format!(".video-desk/{id}"));
        let failed = rig.take_reaches(&id, 1, "failed").await;
        let message = failed["failure"]["message"].as_str().unwrap();
        assert!(message.starts_with("step 3: "), "{message}");
        assert_eq!(failed["midway"], Value::Null);
        rig.take_reaches(&id, 2, "done").await;
        let dir = rig.path(&format!("state/jobs/{id}"));
        let kept_for = |n: u64| -> Vec<String> {
            let prefix = if n == 1 {
                "still".to_owned()
            } else {
                format!("still-{n}")
            };
            let mut out: Vec<String> = std::fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|name| {
                    if n == 1 {
                        name == "still.png" || name.starts_with("still-step")
                    } else {
                        name == &format!("{prefix}.png")
                            || name.starts_with(&format!("{prefix}-step"))
                    }
                })
                .collect();
            out.sort();
            out
        };
        assert!(kept_for(1).is_empty(), "{:?}", kept_for(1));
        assert_eq!(kept_for(2).len(), 3, "{:?}", kept_for(2));
        // made again: from its first step, under its number
        rig.clear("comfy_unlisted");
        let (status, _) = rig.retake(&id, 1).await;
        assert_eq!(status, 200);
        let take = rig.take_reaches(&id, 1, "done").await;
        assert_eq!(take["midway"].as_array().unwrap().len(), 2);
        assert_eq!(graphs(&rig).len(), 1 + 1 + 2 + 2);
        assert_eq!(kept_for(1).len(), 3, "{:?}", kept_for(1));

        // stopped, or deleted, between its parts: nothing of it is left
        for stops in [true, false] {
            rig.set("hold", "");
            let n = rig.added(&id).await;
            rig.take_reaches(&id, n, "generating").await;
            rig.set("comfy_slow", "");
            rig.clear("hold");
            between_parts(&rig, &id, n).await;
            assert_eq!(kept_for(n).len(), 2);
            let (status, _) = if stops {
                rig.cancel_take(&id, &n.to_string()).await
            } else {
                rig.delete_take(&id, &n.to_string()).await
            };
            assert!([200, 202].contains(&status), "{status}");
            let deadline = Instant::now() + Duration::from_secs(10);
            while !kept_for(n).is_empty() {
                assert!(Instant::now() < deadline, "{:?}", kept_for(n));
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            if stops {
                let take = rig.take_reaches(&id, n, "cancelled").await;
                assert_eq!(take["midway"], Value::Null);
            }
            rig.clear("comfy_slow");
        }
        rig.set("hold", "");
        let n = rig.added(&id).await;
        rig.take_reaches(&id, n, "generating").await;
        rig.set("comfy_slow", "");
        rig.clear("hold");
        between_parts(&rig, &id, n).await;
        let (status, _) = rig.delete_job(&id).await;
        assert_eq!(status, 202, "the take under way goes once it is stopped");
        let deadline = Instant::now() + Duration::from_secs(10);
        while dir.exists() {
            assert!(Instant::now() < deadline, "job dir stayed");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    #[tokio::test]
    async fn a_still_of_templates_keeps_flow_and_cleans_comfyui_when_enabled() {
        let rig = Rig::set_up(Setup {
            offer: Offer::Stills,
            clean_comfyui: true,
            ..Setup::default()
        })
        .await;
        let label = rig.label("work").await;
        three(&rig, &label);
        let id = rig.ordered(of(&["t1", "t3"], 1, &label)).await;
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["video"], "still.png");
        assert_eq!(job["takes"][0]["midway"], json!(["still-step1.png"]));
        let dir = rig.path("state/jobs").join(&id);
        for name in ["still.png", "still-step1.png", "ref1.png"] {
            assert!(dir.join(name).is_file(), "{name}");
        }
        let posts = rig.posts("comfyui", "/prompt");
        let saved = saves(&posts[1]["prompt"]);
        assert_eq!(saved, [format!(".video-desk/{id}")]);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let mut left = Vec::new();
            for post in &posts {
                let entry = rig.history(post["prompt_id"].as_str().unwrap()).await;
                if entry != json!({}) {
                    left.push(entry);
                }
            }
            if left.is_empty() {
                break;
            }
            assert!(Instant::now() < deadline, "{left:?}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        // the flow of a label: kept with its templates, without those removed since
        let path = format!("/api/labels/{label}/flow");
        let (status, flow) = rig.get(&path).await;
        assert_eq!(
            (status, &flow),
            (200, &json!({"templates": [], "takes": 1}))
        );
        let asked = json!({"templates": ["t3", "x", "t1", "t3"], "takes": 3});
        let (status, flow) = rig.send(Method::PUT, &path, asked).await;
        assert_eq!(status, 200, "{flow}");
        assert_eq!(flow, json!({"templates": ["t3", "t1", "t3"], "takes": 3}));
        let (status, _) = rig
            .send(
                Method::DELETE,
                &format!("/api/labels/{label}/templates/t1"),
                Value::Null,
            )
            .await;
        assert_eq!(status, 200);
        let (_, flow) = rig.get(&path).await;
        assert_eq!(flow, json!({"templates": ["t3", "t3"], "takes": 3}));
        let kept = std::fs::read_to_string(rig.path(&format!("state/phrases/{label}.json")));
        assert!(kept.unwrap().contains("\"flow\""));
        let (_, other) = rig.get("/api/labels/default/flow").await;
        assert_eq!(other, json!({"templates": [], "takes": 1}));
        for (asked, error) in [
            (
                json!({"templates": vec!["t3"; 9], "takes": 1}),
                "too_many_steps",
            ),
            (
                json!({"templates": ["t3"], "takes": 0}),
                "takes_out_of_range",
            ),
            (
                json!({"templates": ["t3"], "takes": 9}),
                "takes_out_of_range",
            ),
        ] {
            let (status, refused) = rig.send(Method::PUT, &path, asked).await;
            assert_eq!((status, refused["error"].as_str()), (400, Some(error)));
        }
        let (status, _) = rig.get("/api/labels/nobody/flow").await;
        assert_eq!(status, 404);
        let (_, info) = rig.get("/api/info").await;
        assert_eq!(info["max_takes"], 8);
    }

    #[tokio::test]
    async fn orders_of_templates_that_cannot_be_made_are_refused_with_the_reason() {
        let rig = Rig::stills().await;
        keep(
            &rig,
            "default",
            &[("t1", "一", "画像 A"), ("t2", "二", "画像 B")],
        );
        // a template whose model the settings no longer offer
        let kept = rig.path("state/phrases/default.json");
        let text = std::fs::read_to_string(&kept).unwrap();
        std::fs::write(
            &kept,
            text.replace("image-b.safetensors", "gone.safetensors"),
        )
        .unwrap();
        let other = rig.label("other").await;
        let nine: Vec<&str> = ["t1"; 9].to_vec();
        let cases = [
            (
                of(&["t1"], 1, "default").text("instruction", "words"),
                "templates_alone",
            ),
            (
                of(&["t1"], 1, "default").text("prompt", "a prompt"),
                "templates_alone",
            ),
            (
                of(&["t1"], 1, "default").text("raw", "true"),
                "templates_alone",
            ),
            (
                of(&["t1"], 1, "default").text("step", "more"),
                "templates_alone",
            ),
            (
                of(&["t1"], 1, "default").text("model", "画像 A"),
                "templates_alone",
            ),
            (
                of(&["t1"], 1, "default").part("ref", file(png(8, 8), "r.png")),
                "templates_alone",
            ),
            (
                Form::new().text("kind", "still").text("templates", "t1"),
                "base_missing",
            ),
            (of(&["x"], 1, "default"), "no_such_template"),
            (of(&["t1"], 1, &other), "no_such_template"),
            (of(&["t2"], 1, "default"), "template_not_offered"),
            (of(&nine, 1, "default"), "too_many_steps"),
            (of(&["t1"], 0, "default"), "takes_out_of_range"),
            (of(&["t1"], 9, "default"), "takes_out_of_range"),
            (still("words").text("takes", "2"), "takes_without_templates"),
        ];
        for (form, error) in cases {
            let (status, refused) = rig.order(form).await;
            assert!(
                status == 400 || status == 404,
                "{error}: {status} {refused}"
            );
            assert_eq!(refused["error"], error, "{refused}");
        }
        assert!(graphs(&rig).is_empty());
        assert_eq!(rig.files("state/jobs").len(), 0, "nothing is kept");
    }
}

mod redesign {
    use super::*;
    use reqwest::Method;

    #[tokio::test]
    async fn draft_steps_low_res_same_seed_refine_and_seedvr2_upscale_work_end_to_end() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let (_, info) = rig.get("/api/info").await;
        assert_eq!(info["upscale"], true);
        assert_eq!(info["video_megapixels"], 0.4);

        // Order a 2-step, 0.2 MP draft take.
        let id = rig
            .ordered(
                words("猫が走る")
                    .text("steps", "2")
                    .text("megapixels", "0.2"),
            )
            .await;
        let job = rig.reaches(&id, "done").await;
        let seed = job["takes"][0]["seed"].as_u64().unwrap();
        assert_eq!(job["takes"][0]["sample_steps"], 2);
        assert_eq!(job["takes"][0]["megapixels"], 0.2);

        let draft_graph = rig.posts("comfyui", "/prompt")[0]["prompt"].clone();
        assert_eq!(draft_graph["128"]["inputs"]["steps"], 2);
        assert_eq!(draft_graph["115"]["inputs"]["megapixels"], 0.2);

        // Refine take 1: same seed, same megapixels, full model default steps (8).
        let (status, refined) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/1/refine"),
                Value::Null,
            )
            .await;
        assert_eq!(status, 201, "{refined}");
        let take2 = rig.take_reaches(&id, 2, "done").await;
        assert_eq!(take2["seed"].as_u64(), Some(seed));
        assert!(take2.get("sample_steps").is_none(), "default steps omitted");
        assert_eq!(take2["megapixels"], 0.2);

        let refine_graph = rig.posts("comfyui", "/prompt")[1]["prompt"].clone();
        assert_eq!(refine_graph["131"]["inputs"]["noise_seed"], seed);
        assert_eq!(refine_graph["128"]["inputs"]["steps"], 8);
        assert_eq!(refine_graph["115"]["inputs"]["megapixels"], 0.2);

        // Refining an already full-step take without specifying higher steps is rejected (409).
        let (status, refused) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/2/refine"),
                Value::Null,
            )
            .await;
        assert_eq!(status, 409, "{refused}");
        assert_eq!(refused["error"], "not_refinable");

        // Upscale take 2 with SeedVR2: unloads video model first, uploads source mp4, runs SeedVR2 graph.
        let (status, upscaled) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/2/upscale"),
                Value::Null,
            )
            .await;
        assert_eq!(status, 201, "{upscaled}");
        let take3 = rig.take_reaches(&id, 3, "done").await;
        assert_eq!(take3["upscaled_from"], 2);
        assert_eq!(take3["seed"].as_u64(), Some(seed));

        let up_graph = rig.posts("comfyui", "/prompt")[2]["prompt"].clone();
        assert_eq!(up_graph["1"]["class_type"], "LoadVideo");
        assert_eq!(
            up_graph["1"]["inputs"]["file"],
            format!("vd-up-{id}-t3.mp4")
        );
        assert_eq!(
            up_graph["8"]["inputs"]["unet_name"],
            "seedvr2_7b_int8_convrot.safetensors"
        );
        assert_eq!(up_graph["92"]["class_type"], "SaveVideo");
        // Model swapping ensured ComfyUI never held video + SeedVR2 simultaneously.
        assert_eq!(
            std::fs::read_to_string(rig.path("most_held"))
                .unwrap()
                .trim(),
            "1",
            "video model was unloaded before SeedVR2 loaded"
        );
    }

    #[tokio::test]
    async fn clean_comfyui_upscale_blanks_uploaded_source_video() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            clean_comfyui: true,
            ..Setup::default()
        })
        .await;
        let label = rig.label("work").await;
        let id = rig.ordered(words("猫").text("label", label.clone())).await;
        rig.reaches(&id, "done").await;
        let (status, _) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/1/upscale"),
                Value::Null,
            )
            .await;
        assert_eq!(status, 201);
        let take2 = rig.take_reaches(&id, 2, "done").await;
        assert_eq!(take2["video"], "video-2.mp4");
        assert!(rig.path(&format!("state/jobs/{id}/video-2.mp4")).is_file());

        // Wait until clean_comfyui blanks the uploaded mp4 in ComfyUI input.
        let uploaded = rig.path(&format!("input/vd-up-{id}-t2.mp4"));
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(bytes) = std::fs::read(&uploaded)
                && bytes.starts_with(b"\x89PNG")
            {
                break;
            }
            assert!(Instant::now() < deadline, "uploaded video was not blanked");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    #[tokio::test]
    async fn milestone_flag_filters_label_videos_and_survives_restart() {
        let mut rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let draft = rig.ordered(words("下書き")).await;
        rig.reaches(&draft, "done").await;
        let cut = rig.ordered(words("本番カット")).await;
        rig.reaches(&cut, "done").await;
        let key = rig.ordered(still("キーフレーム")).await;
        rig.reaches(&key, "done").await;

        // Before any milestone video: both videos are in `videos`.
        let (_, listed) = rig.get("/api/jobs?label=default").await;
        assert_eq!(listed["videos"], json!([draft, cut]));

        // Marking a still as milestone does NOT hide videos.
        let (status, patched) = rig
            .send(
                Method::PATCH,
                &format!("/api/jobs/{key}"),
                json!({"milestone": true}),
            )
            .await;
        assert_eq!(status, 200);
        assert_eq!(patched["milestone"], true);
        let (_, listed) = rig.get("/api/jobs?label=default").await;
        assert_eq!(listed["videos"], json!([draft, cut]));

        // Marking `cut` as milestone filters `videos` to ONLY milestone videos.
        let (status, patched) = rig
            .send(
                Method::PATCH,
                &format!("/api/jobs/{cut}"),
                json!({"chosen": 1, "milestone": true}),
            )
            .await;
        assert_eq!(status, 200);
        assert_eq!(patched["milestone"], true);
        assert_eq!(patched["chosen"], 1);
        let (_, listed) = rig.get("/api/jobs?label=default").await;
        assert_eq!(listed["videos"], json!([cut]));

        // Survives server restart.
        rig.kill_server(KILL);
        rig.start_server().await;
        let (_, listed) = rig.get("/api/jobs?label=default").await;
        assert_eq!(listed["videos"], json!([cut]));
    }

    #[tokio::test]
    async fn storyboard_keyframe_import_batch_count_and_between_cut_ordering() {
        let rig = Rig::two().await;
        // 1. Import 2 keyframes directly without invoking ComfyUI or LLM
        let mut kf_ids = Vec::new();
        for title in ["0秒・構え", "5秒・回転"] {
            let form = Form::new()
                .text("label", "default")
                .text("title", title)
                .part("picture", file(png(64, 36), "kf.png"));
            let res = rig
                .http
                .post(rig.url("/api/jobs/keyframe"))
                .multipart(form)
                .send()
                .await
                .unwrap();
            assert_eq!(res.status(), 201);
            let job: Value = res.json().await.unwrap();
            assert_eq!(job["kind"], "still");
            assert_eq!(job["milestone"], true);
            assert_eq!(job["phase"], "done");
            assert_eq!(job["instruction"], title);
            let id = job["id"].as_str().unwrap().to_owned();
            let (status, bytes) = rig.bytes(&format!("/api/jobs/{id}/still")).await;
            assert_eq!(status, 200);
            assert!(bytes.starts_with(b"\x89PNG"));
            kf_ids.push(id);
        }

        // 2. Order a 2-round multi-model gacha (`count: 2` × 2 models = 4 takes, 0.1MP)
        let (status, gacha) = rig
            .order(
                words("爆速ガチャ")
                    .text("models", "本体 A")
                    .text("models", "本体 B")
                    .text("count", "2")
                    .text("steps", "4")
                    .text("megapixels", "0.1"),
            )
            .await;
        assert_eq!(status, 201, "{gacha}");
        assert_eq!(gacha["takes"].as_array().unwrap().len(), 4);
        let gacha_id = gacha["id"].as_str().unwrap().to_owned();
        for n in 1..=4 {
            rig.take_reaches(&gacha_id, n, "done").await;
        }
        // Add 3 more takes with count=3 preserving 0.1MP
        let (status, more) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{gacha_id}/takes"),
                json!({"model": "本体 A", "steps": 4, "megapixels": 0.1, "count": 3}),
            )
            .await;
        assert_eq!(status, 201, "{more}");
        assert_eq!(more["takes"].as_array().unwrap().len(), 7);
        assert_eq!(more["takes"][6]["megapixels"], 0.1);

        // 3. Order a Storyboard cut bridging KF 1 -> KF 2
        let (status, cut) = rig
            .order(
                words("カット1→2")
                    .text("between_first", kf_ids[0].clone())
                    .text("between_last", kf_ids[1].clone())
                    .text("steps", "2"),
            )
            .await;
        assert_eq!(status, 201, "{cut}");
        assert_eq!(cut["between"], json!([kf_ids[0], kf_ids[1]]));
        let cut_id = cut["id"].as_str().unwrap().to_owned();
        rig.reaches(&cut_id, "done").await;

        // Storyboard cut supersedes plain gacha video in `videos` join list
        let (_, listed) = rig.get("/api/jobs?label=default").await;
        assert_eq!(listed["videos"], json!([cut_id]));
    }

    #[tokio::test]
    async fn direct_kf_candidate_with_provenance() {
        let mut rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let rough_id = rig
            .ordered(
                words("海辺のラフ動画")
                    .text("steps", "2")
                    .text("megapixels", "0.2"),
            )
            .await;
        rig.reaches(&rough_id, "done").await;

        let comfy_before = rig.posts("comfyui", "/prompt").len();
        let llm_before = rig.posts("llm", "/v1/chat/completions").len();

        // 1. Drop a captured frame directly as a KF candidate (milestone=false) with provenance
        let res = rig
            .http
            .post(rig.url("/api/jobs/keyframe"))
            .multipart(
                Form::new()
                    .text("label", "default")
                    .text("title", "海辺のラフ動画 (最終コマ)")
                    .text("milestone", "false")
                    .text("source_job", rough_id.clone())
                    .text("source_take", "1")
                    .text("source_time", "4.85")
                    .part("picture", file(png(64, 36), "frame.png")),
            )
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), 201);
        let kf: Value = res.json().await.unwrap();
        let kf_id = kf["id"].as_str().unwrap().to_owned();
        assert_eq!(kf["kind"], "still");
        assert!(kf.get("milestone").is_none(), "candidate is not milestone");
        assert_eq!(kf["phase"], "done");
        assert_eq!(
            kf["source"],
            json!({"job_id": rough_id, "take": 1, "time_secs": 4.85})
        );
        // Zero ComfyUI or LLM calls for direct frame drop
        assert_eq!(rig.posts("comfyui", "/prompt").len(), comfy_before);
        assert_eq!(rig.posts("llm", "/v1/chat/completions").len(), llm_before);

        // 2. Promoting derived KF never auto-archives source video, and provenance survives restart
        let (status, promoted) = rig
            .send(
                Method::PATCH,
                &format!("/api/jobs/{kf_id}"),
                json!({"milestone": true}),
            )
            .await;
        assert_eq!(status, 200);
        assert_eq!(promoted["milestone"], true);
        assert!(
            rig.job(&rough_id).await.get("archived").is_none(),
            "promoting derived KF must never auto-archive source video"
        );
        rig.kill_server(KILL);
        rig.start_server().await;
        assert_eq!(
            rig.job(&kf_id).await["source"],
            json!({"job_id": rough_id, "take": 1, "time_secs": 4.85})
        );
    }

    #[tokio::test]
    async fn manual_archive_hides_videos_persists_and_protects_milestones() {
        let mut rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let rough_id = rig.ordered(words("海辺のラフ動画")).await;
        rig.reaches(&rough_id, "done").await;
        let res = rig
            .http
            .post(rig.url("/api/jobs/keyframe"))
            .multipart(
                Form::new()
                    .text("label", "default")
                    .text("title", "確定KF")
                    .part("picture", file(png(64, 36), "frame.png")),
            )
            .send()
            .await
            .unwrap();
        let kf_id = res.json::<Value>().await.unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();

        // Archiving a confirmed milestone asset is refused (409).
        let (status, refused) = rig
            .send(
                Method::PATCH,
                &format!("/api/jobs/{kf_id}"),
                json!({"archived": true}),
            )
            .await;
        assert_eq!(status, 409, "{refused}");
        assert_eq!(refused["error"], "milestone_archived");

        // Archiving the rough video manually works and excludes it from `videos`.
        let (status, archived) = rig
            .send(
                Method::PATCH,
                &format!("/api/jobs/{rough_id}"),
                json!({"archived": true}),
            )
            .await;
        assert_eq!(status, 200, "{archived}");
        assert_eq!(archived["archived"], true);
        let (_, listed) = rig.get("/api/jobs?label=default").await;
        assert_eq!(listed["videos"], json!([]));

        // Restart preserves `archived`.
        rig.kill_server(KILL);
        rig.start_server().await;
        assert_eq!(rig.job(&rough_id).await["archived"], true);

        // Unarchiving restores it cleanly.
        let (status, restored) = rig
            .send(
                Method::PATCH,
                &format!("/api/jobs/{rough_id}"),
                json!({"archived": false}),
            )
            .await;
        assert_eq!(status, 200, "{restored}");
        assert!(restored.get("archived").is_none());
        let (_, listed) = rig.get("/api/jobs?label=default").await;
        assert_eq!(listed["videos"], json!([rough_id]));
    }

    #[tokio::test]
    async fn one_shot_rough_finish_to_1mp_chains_refine_and_seedvr2_and_cleans_intermediate() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;

        // 1. Order a 0.2MP 2step rough video.
        let id = rig
            .ordered(
                words("霧の森を走る")
                    .text("steps", "2")
                    .text("megapixels", "0.2"),
            )
            .await;
        let job = rig.reaches(&id, "done").await;
        let seed = job["takes"][0]["seed"].as_u64().unwrap();

        // 2. Request one-shot refine + 1.0MP SeedVR2 on take 1.
        let (status, queued) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/1/refine"),
                json!({"upscale_megapixels": 1.0}),
            )
            .await;
        assert_eq!(status, 201, "{queued}");
        let take2 = rig.take_reaches(&id, 2, "done").await;
        assert_eq!(take2["seed"].as_u64(), Some(seed));
        assert!(take2.get("sample_steps").is_none(), "full default steps");
        assert_eq!(take2["megapixels"], 0.2);
        assert_eq!(take2["upscale_megapixels"], 1.0);
        assert!(take2.get("upscaled_from").is_none());
        assert!(take2.get("upscaling").is_none(), "cleared on done");
        assert!(take2.get("midway").is_none(), "intermediate cleared");

        // ComfyUI ran: [0] 0.2MP 2step draft, [1] Stage 1 0.2MP 8step (`_step1`), [2] Stage 2 SeedVR2 (2.236x)
        let prompts = rig.posts("comfyui", "/prompt");
        assert_eq!(prompts.len(), 3, "draft + stage1 + stage2");
        let stage1 = &prompts[1]["prompt"];
        assert_eq!(stage1["131"]["inputs"]["noise_seed"], seed);
        assert_eq!(stage1["128"]["inputs"]["steps"], 8);
        assert_eq!(stage1["115"]["inputs"]["megapixels"], 0.2);
        assert_eq!(
            stage1["92"]["inputs"]["filename_prefix"],
            format!(".video-desk/{id}-t2_step1")
        );
        let stage2 = &prompts[2]["prompt"];
        assert_eq!(stage2["1"]["class_type"], "LoadVideo");
        assert_eq!(stage2["1"]["inputs"]["file"], format!("vd-up-{id}-t2.mp4"));
        assert_eq!(
            stage2["8"]["inputs"]["unet_name"], "seedvr2_3b_int8_convrot.safetensors",
            "rough -> 1MP finish uses draft_unet (3B)"
        );
        assert_eq!(stage2["3"]["inputs"]["resize_type.multiplier"], 2.236);
        assert_eq!(
            stage2["92"]["inputs"]["filename_prefix"],
            format!(".video-desk/{id}-t2")
        );
        // Video model was unloaded before SeedVR2 loaded.
        assert_eq!(
            std::fs::read_to_string(rig.path("most_held"))
                .unwrap()
                .trim(),
            "1"
        );
        // Intermediate Stage 1 file was deleted from the job directory.
        assert!(
            !rig.path(&format!("state/jobs/{id}/chain-t2-c1.mp4"))
                .exists(),
            "intermediate 0.2MP file should be removed after Stage 2"
        );

        // 3. Cannot refine/1MP-finish an already 1MP take again (409).
        let (status, refused) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/2/refine"),
                json!({"upscale_megapixels": 1.0}),
            )
            .await;
        assert_eq!(status, 409, "{refused}");
        assert_eq!(refused["error"], "not_refinable");

        // 4. For a rough video already at standard steps (0.2MP 8step), 1MP finish skips Stage 1!
        let std_id = rig
            .ordered(words("標準ステップのラフ").text("megapixels", "0.2"))
            .await;
        rig.reaches(&std_id, "done").await;
        let prompts_before = rig.posts("comfyui", "/prompt").len();
        let (status, direct) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{std_id}/takes/1/refine"),
                json!({"upscale_megapixels": 1.0}),
            )
            .await;
        assert_eq!(status, 201, "{direct}");
        let direct_t2 = rig.take_reaches(&std_id, 2, "done").await;
        assert_eq!(direct_t2["upscaled_from"], 1);
        assert_eq!(direct_t2["upscale_megapixels"], 1.0);
        let prompts_after = rig.posts("comfyui", "/prompt");
        assert_eq!(
            prompts_after.len(),
            prompts_before + 1,
            "only SeedVR2 stage ran"
        );
        let direct_graph = &prompts_after.last().unwrap()["prompt"];
        assert_eq!(
            direct_graph["8"]["inputs"]["unet_name"], "seedvr2_3b_int8_convrot.safetensors",
            "direct 1MP finish uses draft_unet (3B)"
        );
        assert_eq!(direct_graph["3"]["inputs"]["resize_type.multiplier"], 2.236);
    }

    #[tokio::test]
    async fn standard_2x_upscale_fires_7b_without_latent_chunking() {
        let rig = Rig::set_up(Setup {
            upscale: true,
            ..Setup::default()
        })
        .await;
        let long_id = rig
            .ordered(words("8秒の本番動画").text("seconds", "8"))
            .await;
        rig.reaches(&long_id, "done").await;
        let (status, long_up) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{long_id}/takes/1/upscale"),
                Value::Null,
            )
            .await;
        assert_eq!(status, 201, "{long_up}");
        rig.take_reaches(&long_id, 2, "done").await;
        let long_prompts = rig.posts("comfyui", "/prompt");
        let long_graph = &long_prompts.last().unwrap()["prompt"];
        assert_eq!(
            long_graph["8"]["inputs"]["unet_name"], "seedvr2_7b_int8_convrot.safetensors",
            "2x upscale fires 7B"
        );
        assert!(
            long_graph
                .as_object()
                .expect("graph")
                .values()
                .all(|n| n["class_type"] != "SeedVR2TemporalChunk"),
            "must never emit latent chunking: {long_graph}"
        );
    }

    #[tokio::test]
    async fn chained_refine_and_2x_upscale_runs_8step_then_7b_2x_and_cleans_intermediate() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;

        // 1. Order a 0.4MP 2step draft cut.
        let id = rig
            .ordered(words("本動画カットの下書き").text("steps", "2"))
            .await;
        let job = rig.reaches(&id, "done").await;
        let seed = job["takes"][0]["seed"].as_u64().expect("seed");

        // 2. Request chained 8step refine + 2x SeedVR2 on take 1.
        let (status, queued) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/1/refine"),
                json!({"upscale": true}),
            )
            .await;
        assert_eq!(status, 201, "{queued}");
        let take2 = rig.take_reaches(&id, 2, "done").await;
        assert_eq!(take2["seed"].as_u64(), Some(seed), "same seed kept");
        assert!(take2.get("sample_steps").is_none(), "full default steps");
        assert_eq!(take2["upscale"], true, "marked as two-stage 2x refine");
        assert!(take2.get("upscaled_from").is_none(), "not direct upscale");
        assert!(
            take2.get("upscale_megapixels").is_none(),
            "uses 2x factor, not target MP"
        );
        assert!(take2.get("upscaling").is_none(), "cleared on done");
        assert!(take2.get("midway").is_none(), "intermediate cleared");

        // ComfyUI ran: [0] 2step draft, [1] Stage 1 8step (`_step1`), [2] Stage 2 SeedVR2 7B 2.0x
        let prompts = rig.posts("comfyui", "/prompt");
        assert_eq!(prompts.len(), 3, "draft + stage1 + stage2");
        let stage1 = &prompts[1]["prompt"];
        assert_eq!(stage1["131"]["inputs"]["noise_seed"], seed, "stage1 seed");
        assert_eq!(stage1["128"]["inputs"]["steps"], 8, "stage1 full steps");
        assert_eq!(stage1["115"]["inputs"]["megapixels"], 0.4, "stage1 0.4MP");
        assert_eq!(
            stage1["92"]["inputs"]["filename_prefix"],
            format!(".video-desk/{id}-t2_step1"),
            "stage1 written under .video-desk/"
        );
        let stage2 = &prompts[2]["prompt"];
        assert_eq!(stage2["1"]["class_type"], "LoadVideo", "stage2 loads video");
        assert_eq!(
            stage2["1"]["inputs"]["file"],
            format!("vd-up-{id}-t2.mp4"),
            "stage2 uploaded stage1 output"
        );
        assert_eq!(
            stage2["8"]["inputs"]["unet_name"], "seedvr2_7b_int8_convrot.safetensors",
            "chained 2x cut upscale uses primary 7B unet"
        );
        assert_eq!(
            stage2["3"]["inputs"]["resize_type.multiplier"], 2.0,
            "stage2 uses 2.0x multiplier"
        );
        assert_eq!(
            stage2["92"]["inputs"]["filename_prefix"],
            format!(".video-desk/{id}-t2"),
            "stage2 final written under .video-desk/"
        );
        assert_eq!(
            std::fs::read_to_string(rig.path("most_held"))
                .expect("most_held")
                .trim(),
            "1",
            "video model unloaded before SeedVR2 loaded"
        );
        assert!(
            !rig.path(&format!("state/jobs/{id}/chain-t2-c1.mp4"))
                .exists(),
            "intermediate Stage 1 file removed after Stage 2"
        );

        // 3. Reject re-refining an upscaled take (409) and mutually exclusive upscale modes (400).
        let (status, refused) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/2/refine"),
                json!({"upscale": true}),
            )
            .await;
        assert_eq!(status, 409, "{refused}");
        assert_eq!(refused["error"], "not_refinable", "already upscaled");
        let (status, bad) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/1/refine"),
                json!({"upscale": true, "upscale_megapixels": 1.0}),
            )
            .await;
        assert_eq!(status, 400, "{bad}");
        assert_eq!(bad["error"], "invalid", "mutually exclusive upscale flags");
    }

    #[tokio::test]
    async fn chained_refine_on_full_step_take_skips_stage1_and_runs_7b_2x() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let std_id = rig.ordered(words("標準ステップの本カット")).await;
        rig.reaches(&std_id, "done").await;
        let prompts_before = rig.posts("comfyui", "/prompt").len();
        let (status, direct) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{std_id}/takes/1/refine"),
                json!({"upscale": true}),
            )
            .await;
        assert_eq!(status, 201, "{direct}");
        let direct_t2 = rig.take_reaches(&std_id, 2, "done").await;
        assert_eq!(direct_t2["upscaled_from"], 1, "direct upscale skips stage1");
        assert!(
            direct_t2.get("upscale").is_none(),
            "direct upscale omits two-stage flag"
        );
        let prompts_after = rig.posts("comfyui", "/prompt");
        assert_eq!(
            prompts_after.len(),
            prompts_before + 1,
            "only SeedVR2 stage ran"
        );
        let direct_graph = &prompts_after.last().expect("graph")["prompt"];
        assert_eq!(
            direct_graph["8"]["inputs"]["unet_name"], "seedvr2_7b_int8_convrot.safetensors",
            "direct 2x upscale uses 7B"
        );
        assert_eq!(
            direct_graph["3"]["inputs"]["resize_type.multiplier"], 2.0,
            "direct 2x multiplier"
        );
    }

    fn upscale_presets_yaml(rig: &Rig) -> String {
        format!(
            "comfyui: http://127.0.0.1:{comfy}
llm:
  url: http://127.0.0.1:{llm}/v1
model:
  text_encoder: te.safetensors
  video_vae: vae.safetensors
  audio_vae: audio.safetensors
{ONE}upscale:
  unet: seedvr2_3b_int8_convrot.safetensors
  vae: seedvr2_ema_vae_fp16.safetensors
  default_rough: SeedVR2(FP16) 3B
  default_cut: SeedVR2(FP16) 7B lab
  choices:
    - name: SeedVR2(FP16) 3B
      unet: seedvr2_3b_fp16.safetensors
      color_correction: none
    - name: SeedVR2(FP16) 7B lab
      unet: seedvr2_7b_fp16.safetensors
      color_correction: lab
    - name: SPAN 2x
      kind: model
      model: 2xNomosUni_span_multijpg_ldl.safetensors
    - name: RelayVSR 2x
      kind: relay_vsr
      unet: relayvsr_x2_lightx2v_int8_convrot.safetensors
      vae: relayvsr_flash_vae_x2_fp32.safetensors
    - name: ReCaVSR
      kind: recavsr
      unet: transformer_int8_convrot.safetensors
      color_correction: wavelet
    - name: Kandinsky 6.0 VSR 2.0
      kind: kandinsky_vsr
      unet: kandinsky-sr/kandinsky6_vsr_2.0_distilled2steps_int8_convrot.safetensors
      vae: kandinsky-sr/kandinsky_kvae_3d_2.0_t4s16_bf16.safetensors
      upscaler_x2: kandinsky-sr/kandinsky6_sr_latent_upscaler_x2_bf16.safetensors
      upscaler_x4: kandinsky-sr/kandinsky6_sr_latent_upscaler_x4_bf16.safetensors
",
            comfy = rig.comfy,
            llm = rig.llm,
        )
    }

    #[tokio::test]
    async fn named_upscale_presets_route_to_seedvr2_fp16_lab_and_lightweight_span_model() {
        let mut rig = Rig::stand_ins();
        let yaml = upscale_presets_yaml(&rig);
        rig.start(&yaml).await;

        let (status, info) = rig.get("/api/info").await;
        assert_eq!(status, 200, "{info}");
        assert_eq!(info["default_rough_upscale"], "SeedVR2(FP16) 3B", "{info}");
        assert_eq!(
            info["default_cut_upscale"], "SeedVR2(FP16) 7B lab",
            "{info}"
        );
        assert_eq!(
            info["upscale_presets"].as_array().map(Vec::len),
            Some(6),
            "{info}"
        );

        let id = rig
            .ordered(words("プリセット比較").text("steps", "2"))
            .await;
        rig.reaches(&id, "done").await;

        // 1. Chained 8step -> 2x with SeedVR2(FP16) 7B lab
        let (status, queued) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/1/refine"),
                json!({"upscale": true, "upscale_preset": "SeedVR2(FP16) 7B lab"}),
            )
            .await;
        assert_eq!(status, 201, "{queued}");
        let take2 = rig.take_reaches(&id, 2, "done").await;
        assert_eq!(
            take2["upscale_preset"], "SeedVR2(FP16) 7B lab",
            "preset stored on take"
        );
        let stage2 = &rig.posts("comfyui", "/prompt")[2]["prompt"];
        assert_eq!(
            stage2["8"]["inputs"]["unet_name"], "seedvr2_7b_fp16.safetensors",
            "FP16 7B unet used"
        );
        assert_eq!(
            stage2["13"]["inputs"]["color_correction_method"], "lab",
            "lab color correction used"
        );

        // 2. Direct 2x upscale with lightweight SPAN 2x Spandrel model
        let (status, queued_span) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/1/upscale"),
                json!({"upscale_preset": "SPAN 2x"}),
            )
            .await;
        assert_eq!(status, 201, "{queued_span}");
        let take3 = rig.take_reaches(&id, 3, "done").await;
        assert_eq!(take3["upscale_preset"], "SPAN 2x", "SPAN preset recorded");
        let span_graph = &rig.posts("comfyui", "/prompt")[3]["prompt"];
        assert_eq!(
            span_graph["3"]["class_type"], "UpscaleModelLoader",
            "loads Spandrel model"
        );
        assert_eq!(
            span_graph["3"]["inputs"]["model_name"], "2xNomosUni_span_multijpg_ldl.safetensors",
            "SPAN filename"
        );
        assert_eq!(
            span_graph["4"]["class_type"], "ImageUpscaleWithModel",
            "upscales with model"
        );

        // 3. Unknown preset is rejected with 400
        let (status, bad) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/1/upscale"),
                json!({"upscale_preset": "存在しない設定"}),
            )
            .await;
        assert_eq!(status, 400, "{bad}");
        assert_eq!(bad["error"], "no_such_upscale_preset", "rejected unknown");
    }

    #[tokio::test]
    async fn relay_vsr_preset_builds_native_wan_vsr_prompt() {
        let mut rig = Rig::stand_ins();
        let yaml = upscale_presets_yaml(&rig);
        rig.start(&yaml).await;
        let id = rig.ordered(words("RelayVSR確認")).await;
        rig.reaches(&id, "done").await;
        let (status, queued) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/1/upscale"),
                json!({"upscale_preset": "RelayVSR 2x"}),
            )
            .await;
        assert_eq!(status, 201, "{queued}");
        let take2 = rig.take_reaches(&id, 2, "done").await;
        assert_eq!(take2["upscale_preset"], "RelayVSR 2x", "preset stored");
        let graph = &rig.posts("comfyui", "/prompt")[1]["prompt"];
        assert_eq!(
            graph["8"]["inputs"]["unet_name"], "relayvsr_x2_lightx2v_int8_convrot.safetensors",
            "RelayVSR unet"
        );
        assert_eq!(
            graph["5"]["inputs"]["vae_name"], "relayvsr_flash_vae_x2_fp32.safetensors",
            "RelayVSR flash vae"
        );
        assert_eq!(graph["9"]["class_type"], "RelayVSRConditioning", "cond");
        assert_eq!(graph["12"]["class_type"], "VSRDecode", "decode");
    }

    #[tokio::test]
    async fn recavsr_and_kandinsky_vsr_presets_build_streaming_upscale_prompts() {
        let mut rig = Rig::stand_ins();
        let yaml = upscale_presets_yaml(&rig);
        rig.start(&yaml).await;
        let id = rig.ordered(words("VSR比較")).await;
        rig.reaches(&id, "done").await;

        let (status, queued) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/1/upscale"),
                json!({"upscale_preset": "ReCaVSR"}),
            )
            .await;
        assert_eq!(status, 201, "{queued}");
        let take2 = rig.take_reaches(&id, 2, "done").await;
        assert_eq!(take2["upscale_preset"], "ReCaVSR", "ReCaVSR preset stored");
        let recavsr_graph = &rig.posts("comfyui", "/prompt")[1]["prompt"];
        assert_eq!(recavsr_graph["3"]["class_type"], "ReCaVSRLoader");
        assert_eq!(
            recavsr_graph["3"]["inputs"]["transformer"],
            "transformer_int8_convrot.safetensors"
        );
        assert_eq!(recavsr_graph["4"]["class_type"], "ReCaVSRUpscale");
        assert_eq!(recavsr_graph["4"]["inputs"]["color_fix"], "wavelet");
        assert_eq!(recavsr_graph["92"]["class_type"], "SaveVideo");

        let (status, queued2) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/1/upscale"),
                json!({"upscale_preset": "Kandinsky 6.0 VSR 2.0"}),
            )
            .await;
        assert_eq!(status, 201, "{queued2}");
        let take3 = rig.take_reaches(&id, 3, "done").await;
        assert_eq!(
            take3["upscale_preset"], "Kandinsky 6.0 VSR 2.0",
            "Kandinsky VSR preset stored"
        );
        let kvsr_graph = &rig.posts("comfyui", "/prompt")[2]["prompt"];
        assert_eq!(kvsr_graph["3"]["class_type"], "KandinskyVideoSRLoader");
        assert_eq!(
            kvsr_graph["3"]["inputs"]["dit"],
            "kandinsky-sr/kandinsky6_vsr_2.0_distilled2steps_int8_convrot.safetensors"
        );
        assert_eq!(kvsr_graph["4"]["class_type"], "KandinskyVideoSRUpscale");
        assert_eq!(kvsr_graph["4"]["inputs"]["scale"], "2x");
        assert_eq!(kvsr_graph["4"]["inputs"]["stitch"], "latent");
        assert_eq!(kvsr_graph["92"]["class_type"], "SaveVideo");
    }

    #[tokio::test]
    async fn labels_order_endpoint_reorders_and_persists_across_restart() {
        let mut rig = Rig::stand_ins();
        let yaml = upscale_presets_yaml(&rig);
        rig.start(&yaml).await;

        let (_, a) = rig
            .send(Method::POST, "/api/labels", json!({"name": "企画A"}))
            .await;
        let (_, b) = rig
            .send(Method::POST, "/api/labels", json!({"name": "企画B"}))
            .await;
        let id_a = a["id"].as_str().unwrap().to_owned();
        let id_b = b["id"].as_str().unwrap().to_owned();

        let (status, arranged) = rig
            .send(
                Method::PUT,
                "/api/labels/order",
                json!({"labels": [&id_b, "default", &id_a]}),
            )
            .await;
        assert_eq!(status, 200, "{arranged}");
        let ids = |v: &Value| -> Vec<String> {
            v["labels"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l["id"].as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(
            ids(&arranged),
            vec![id_b.clone(), "default".into(), id_a.clone()]
        );

        // Restart the desk and verify the persisted label order is restored from labels.json
        rig.stop_server();
        rig.start_server().await;
        let (status, listed) = rig.get("/api/labels").await;
        assert_eq!(status, 200, "{listed}");
        assert_eq!(ids(&listed), vec![id_b, "default".into(), id_a]);
    }

    #[tokio::test]
    async fn rough_vs_cut_role_selects_default_upscale_preset_and_1mp_model_upscale_snaps_even_dimensions()
     {
        let mut rig = Rig::stand_ins();
        let yaml = upscale_presets_yaml(&rig);
        rig.start(&yaml).await;

        // 1. 0.4MP rough video (no cut=true) uses default_rough_upscale when preset is omitted
        let rough_id = rig.ordered(words("高解像度ラフ").text("steps", "2")).await;
        rig.reaches(&rough_id, "done").await;
        let (status, rough_refined) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{rough_id}/takes/1/refine"),
                json!({"upscale_megapixels": 1.0}),
            )
            .await;
        assert_eq!(status, 201, "{rough_refined}");
        let rough_take2 = rig.take_reaches(&rough_id, 2, "done").await;
        assert_eq!(
            rough_take2["upscale_preset"], "SeedVR2(FP16) 3B",
            "0.4MP rough video falls back to default_rough_upscale, not cut"
        );

        // 2. 0.2MP rough video with SPAN 2x -> 1MP snaps ResizeImageMaskNode to even dimensions
        let rough02_id = rig
            .ordered(
                words("0.2MPモデル1MP化")
                    .text("steps", "2")
                    .text("megapixels", "0.2"),
            )
            .await;
        rig.reaches(&rough02_id, "done").await;
        let (status, span_1mp) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{rough02_id}/takes/1/refine"),
                json!({"upscale_megapixels": 1.0, "upscale_preset": "SPAN 2x"}),
            )
            .await;
        assert_eq!(status, 201, "{span_1mp}");
        rig.take_reaches(&rough02_id, 2, "done").await;
        let prompts = rig.posts("comfyui", "/prompt");
        let stage2 = &prompts.last().unwrap()["prompt"];
        assert_eq!(stage2["5"]["class_type"], "ResizeImageMaskNode", "{stage2}");
        assert_eq!(
            stage2["5"]["inputs"]["resize_type"], "scale dimensions",
            "{stage2}"
        );
        let w = stage2["5"]["inputs"]["resize_type.width"].as_u64().unwrap();
        let h = stage2["5"]["inputs"]["resize_type.height"]
            .as_u64()
            .unwrap();
        assert_eq!(w % 2, 0, "width {w} must be even for libx264");
        assert_eq!(h % 2, 0, "height {h} must be even for libx264");

        // 3. 0.2MP production cut (cut=true) uses default_cut_upscale when preset is omitted
        let cut_id = rig
            .ordered(
                words("軽量本動画カット")
                    .text("cut", "true")
                    .text("steps", "2")
                    .text("megapixels", "0.2"),
            )
            .await;
        let cut_job = rig.reaches(&cut_id, "done").await;
        assert_eq!(cut_job["cut"], true, "cut flag persisted on job");
        let (status, cut_refined) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{cut_id}/takes/1/refine"),
                json!({"upscale": true}),
            )
            .await;
        assert_eq!(status, 201, "{cut_refined}");
        let cut_take2 = rig.take_reaches(&cut_id, 2, "done").await;
        assert_eq!(
            cut_take2["upscale_preset"], "SeedVR2(FP16) 7B lab",
            "0.2MP cut falls back to default_cut_upscale, not rough"
        );
    }

    #[tokio::test]
    async fn parallel_upscale_finishes_while_video_generation_is_still_running() {
        let mut rig = Rig::stand_ins();
        let yaml = format!(
            "{}parallel_upscale: true\nmanage_models: false\n",
            upscale_presets_yaml(&rig)
        );
        rig.start(&yaml).await;

        // 1. Produce a finished source video first
        let src_id = rig.ordered(words("元動画").text("steps", "2")).await;
        rig.reaches(&src_id, "done").await;

        // 2. Hold video generation in ComfyUI and start a new video job
        rig.set("hold_generate", "");
        let slow_id = rig.ordered(words("生成中の動画").text("steps", "2")).await;
        rig.reaches(&slow_id, "generating").await;

        // 3. Queue a standalone upscale while slow_id is still generating: upscale lane completes
        //    in parallel without waiting for slow_id to finish
        let (status, upscaled) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{src_id}/takes/1/upscale"),
                json!({"upscale_preset": "SPAN 2x"}),
            )
            .await;
        assert_eq!(status, 201, "{upscaled}");
        let up_done = rig.take_reaches(&src_id, 2, "done").await;
        assert_eq!(up_done["phase"], "done", "upscale finished in parallel");

        let slow_still = rig.job(&slow_id).await;
        assert_eq!(
            slow_still["takes"][0]["phase"], "generating",
            "video generation was still running when upscale completed"
        );

        // 4. Release video generation and confirm it finishes cleanly too
        rig.clear("hold_generate");
        rig.reaches(&slow_id, "done").await;
        assert!(
            rig.posts("comfyui", "/free").is_empty(),
            "manage_models: false delegates /free to the ComfyUI proxy"
        );
    }

    #[tokio::test]
    async fn remote_comfyui_output_is_fetched_via_view() {
        let mut rig = Rig::stand_ins();
        let yaml = format!(
            "{}parallel_upscale: false\nmanage_models: false\n",
            upscale_presets_yaml(&rig)
        );
        rig.start(&yaml).await;

        let id = rig.ordered(words("リモート生成").text("steps", "2")).await;
        rig.reaches(&id, "done").await;

        let views: Vec<_> = rig
            .calls("comfyui")
            .into_iter()
            .filter(|c| {
                c["method"] == "GET" && c["path"].as_str().unwrap_or("").starts_with("/view?")
            })
            .collect();
        assert_eq!(
            views.len(),
            1,
            "fetched remote output via GET /view: {views:?}"
        );

        let (status, bytes) = rig.bytes(&format!("/api/jobs/{id}/video")).await;
        assert_eq!(status, 200, "serves fetched video from job directory");
        assert!(!bytes.is_empty(), "downloaded video is non-empty");
    }

    #[tokio::test]
    async fn priority_queue_runs_refine_and_still_repair_ahead_of_queued_gachas() {
        let rig = Rig::stills().await;

        // 1. Produce a finished 2-step draft rough video so we can trigger an 8-step refine on it
        let draft_id = rig
            .ordered(words("下書き").text("steps", "2").text("raw", "true"))
            .await;
        rig.reaches(&draft_id, "done").await;

        // 2. Hold ComfyUI on a blocker job so subsequent orders pile up in the queue
        rig.set("hold", "");
        let blocker = rig.ordered(words("実行中").text("raw", "true")).await;
        rig.queued_for(&blocker, 1).await;

        // 3. Queue lower-priority jobs first: cut gacha, then rough gacha
        let cut_gacha = rig
            .ordered(
                words("カットガチャ")
                    .text("cut", "true")
                    .text("raw", "true"),
            )
            .await;
        let rough_gacha = rig.ordered(words("ラフガチャ").text("raw", "true")).await;

        // 4. Queue higher-priority jobs later: still repair, then 8-step pre-finish refine
        let still_repair = rig
            .ordered(
                still("顔パーツ補修")
                    .text("raw", "true")
                    .part("base", file(png(64, 36), "kf.png")),
            )
            .await;
        let (status, refined) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{draft_id}/takes/1/refine"),
                json!({}),
            )
            .await;
        assert_eq!(status, 201, "{refined}");
        assert_eq!(
            refined["takes"][1]["refined_from"], 1,
            "8-step refine records refined_from"
        );

        // 5. Release hold and check exact ComfyUI dispatch order
        rig.clear("hold");
        rig.take_reaches(&draft_id, 2, "done").await;
        rig.reaches(&still_repair, "done").await;
        rig.reaches(&rough_gacha, "done").await;
        rig.reaches(&cut_gacha, "done").await;

        let order = restart::queued_in_order(&rig);
        let tail: Vec<_> = order.into_iter().skip(2).collect();
        assert_eq!(
            tail,
            vec![
                format!("{draft_id}-t2"),
                still_repair,
                rough_gacha,
                cut_gacha
            ],
            "8-step refine preempts still repair, which preempts rough gacha, which preempts cut gacha"
        );
    }

    #[tokio::test]
    async fn chained_clip_prompts_runs_without_llm_transfers_portable_latents_and_joins_video() {
        let rig = Rig::set_up(Setup::default()).await;
        rig.set("llm_down", "");
        let id = rig
            .ordered(
                words("シャーレ執務室で踊る（3クリップ）")
                    .text("clip_prompt", "Clip 1 opening dance move.")
                    .text("clip_prompt", "Clip 2 spinning jump.")
                    .text("clip_prompt", "Clip 3 finishing pose.")
                    .part("first", file(png(64, 36), "kf1.png"))
                    .part("last", file(png(64, 36), "kf2.png"))
                    .part("ref", file(png(64, 36), "sheet.png")),
            )
            .await;

        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["wording"], "given");
        assert_eq!(job["chain_clips"], 3);
        assert_eq!(job["clip_prompts"].as_array().map(Vec::len), Some(3));
        assert!(job["takes"][0].get("midway").is_none());
        assert!(rig.calls("llm").is_empty(), "offline LLM never contacted");

        let prompts = rig.posts("comfyui", "/prompt");
        assert_eq!(prompts.len(), 3, "ran 3 sequential Motion Context clips");
        let (g1, g2, g3) = (
            &prompts[0]["prompt"],
            &prompts[1]["prompt"],
            &prompts[2]["prompt"],
        );
        assert_eq!(g1["133"]["inputs"]["prompt"], "Clip 1 opening dance move.");
        assert_eq!(g1["133"]["inputs"]["length"], 141);
        assert!(g1.get("pin_first").is_some() && g1.get("pin_last").is_none());
        assert_eq!(g1["load_lat"]["inputs"]["clip_index"], 0);
        assert_eq!(g1["mc"]["inputs"]["hold"], "masked");
        assert_eq!(g1["mc"]["inputs"]["geiru_drop"], true);
        assert_eq!(
            g1["save_lat"]["inputs"]["filename_prefix"],
            format!(".video-desk-latents/{id}")
        );
        assert!(g1["trim"]["inputs"].get("geiru_drop").is_some());

        assert_eq!(g2["133"]["inputs"]["prompt"], "Clip 2 spinning jump.");
        assert!(g2.get("pin_first").is_none() && g2.get("pin_last").is_none());
        assert_eq!(g2["load_lat"]["inputs"]["clip_index"], 1);
        assert_eq!(g2["load_lat"]["inputs"]["folder"], "input");
        assert_eq!(
            g2["load_lat"]["inputs"]["latent_path"],
            format!("vd-lat-{id}-c1.safetensors")
        );
        assert!(g2.get("save_lat").is_some());

        assert_eq!(g3["133"]["inputs"]["prompt"], "Clip 3 finishing pose.");
        assert!(g3.get("pin_first").is_none() && g3.get("pin_last").is_some());
        assert_eq!(g3["load_lat"]["inputs"]["clip_index"], 2);
        assert_eq!(
            g3["load_lat"]["inputs"]["latent_path"],
            format!("vd-lat-{id}-c2.safetensors")
        );
        assert!(g3.get("save_lat").is_none());
        assert!(g3["trim"]["inputs"].get("geiru_drop").is_none());

        let uploads: Vec<String> = rig
            .posts("comfyui", "/upload/image")
            .into_iter()
            .filter_map(|body| body["filename"].as_str().map(str::to_owned))
            .collect();
        assert!(uploads.contains(&format!("vd-lat-{id}-c1.safetensors")));
        assert!(uploads.contains(&format!("vd-lat-{id}-c2.safetensors")));

        let (status, bytes) = rig.bytes(&format!("/api/jobs/{id}/video")).await;
        assert_eq!(status, 200);
        assert!(video_desk::follow::whole("video.mp4", &bytes));
        let job_files: Vec<String> = std::fs::read_dir(rig.path(&format!("state/jobs/{id}")))
            .expect("job dir")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(job_files.iter().all(|name| !name.starts_with("chain-t")));
    }

    #[tokio::test]
    async fn chained_video_works_with_remote_only_comfyui_via_get_view() {
        let mut rig = Rig::stand_ins();
        let yaml = format!(
            "{}parallel_upscale: false\nmanage_models: false\n",
            upscale_presets_yaml(&rig)
        );
        rig.start(&yaml).await;
        rig.set("llm_down", "");

        let id = rig
            .ordered(
                words("リモート長尺")
                    .text("clip_prompt", "Remote clip 1.")
                    .text("clip_prompt", "Remote clip 2."),
            )
            .await;
        rig.reaches(&id, "done").await;

        let view_paths: Vec<String> = rig
            .calls("comfyui")
            .into_iter()
            .filter(|c| c["method"] == "GET")
            .filter_map(|c| c["path"].as_str().map(str::to_owned))
            .filter(|p| p.starts_with("/view?"))
            .collect();
        assert!(
            view_paths.iter().any(|p| p.contains(".mp4")),
            "fetched clips via GET /view: {view_paths:?}"
        );
        assert!(
            view_paths.iter().any(|p| p.contains(".safetensors")),
            "fetched portable latent via GET /view: {view_paths:?}"
        );
        let (status, bytes) = rig.bytes(&format!("/api/jobs/{id}/video")).await;
        assert_eq!(status, 200);
        assert!(video_desk::follow::whole("video.mp4", &bytes));
    }

    #[tokio::test]
    async fn chained_video_resumes_from_next_clip_after_server_restart() {
        let mut rig = Rig::set_up(Setup::default()).await;
        rig.set("llm_down", "");
        // Let clip 1 finish cleanly, then hold clip 2 in ComfyUI so we can stop the server mid-chain.
        rig.set("hold_from", "2");

        let id = rig
            .ordered(
                words("再起動テスト")
                    .text("clip_prompt", "Resume clip 1.")
                    .text("clip_prompt", "Resume clip 2."),
            )
            .await;

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        loop {
            let job = rig.job(&id).await;
            let midway = job["takes"][0]["midway"].as_array().map_or(0, Vec::len);
            if midway == 1 && rig.posts("comfyui", "/prompt").len() == 2 {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for clip 2 to be held: {job}"
            );
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }

        // Abruptly restart both video-desk and ComfyUI while clip 2 is running.
        rig.stop_server();
        rig.set("comfy_restarted", "");
        rig.clear("hold_from");
        rig.start_server().await;

        rig.reaches(&id, "done").await;
        let prompts = rig.posts("comfyui", "/prompt");
        let clip1_calls = prompts
            .iter()
            .filter(|body| body["prompt"]["133"]["inputs"]["prompt"] == "Resume clip 1.")
            .count();
        let clip2_calls = prompts
            .iter()
            .filter(|body| body["prompt"]["133"]["inputs"]["prompt"] == "Resume clip 2.")
            .count();
        assert_eq!(clip1_calls, 1, "clip 1 was never regenerated after restart");
        assert_eq!(
            clip2_calls, 2,
            "clip 2 was resent cleanly after ComfyUI restart"
        );
        let (status, bytes) = rig.bytes(&format!("/api/jobs/{id}/video")).await;
        assert_eq!(status, 200);
        assert!(video_desk::follow::whole("video.mp4", &bytes));
    }

    #[tokio::test]
    async fn long_video_over_8s_splits_llm_timeline_into_chained_clips() {
        let mut rig = Rig::stand_ins();
        let yaml = format!(
            "{}video:\n  seconds: [1, 3, 5, 8, 15, 22]\n  default_seconds: 5\n",
            upscale_presets_yaml(&rig)
        );
        rig.start(&yaml).await;

        let id = rig
            .ordered(words("猫が廊下を歩いて振り向き、窓の外を見て笑う").text("seconds", "15"))
            .await;
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["seconds"], 15);
        assert_eq!(job["chain_clips"], 4, "15s without last frame uses 4 clips");
        assert_eq!(
            job["clip_prompts"].as_array().map(Vec::len),
            Some(4),
            "LLM timeline split into 4 clip prompts"
        );
        assert_eq!(rig.posts("comfyui", "/prompt").len(), 4);
        let (status, bytes) = rig.bytes(&format!("/api/jobs/{id}/video")).await;
        assert_eq!(status, 200);
        assert!(video_desk::follow::whole("video.mp4", &bytes));
    }

    #[tokio::test]
    async fn background_mode_green_and_white_inject_backdrop_constraints_while_default_stays_unchanged()
     {
        let mut rig = Rig::stand_ins();
        rig.start(&upscale_presets_yaml(&rig)).await;
        let (status, default_job) = rig.order(words("猫が歩く").text("raw", "true")).await;
        assert_eq!(status, 201);
        assert!(default_job.get("background").is_none());

        let (status, green_job) = rig
            .order(
                words("A girl jumps and waves.")
                    .text("raw", "true")
                    .text("background", "green"),
            )
            .await;
        assert_eq!(status, 201);
        assert_eq!(green_job["background"], "green");
        let green_id = green_job["id"].as_str().expect("id");
        let done = rig.reaches(green_id, "done").await;
        assert_eq!(done["background"], "green");
        let comfy_posts = rig.posts("comfyui", "/prompt");
        let green_prompt = comfy_posts
            .iter()
            .filter_map(|body| body["prompt"]["133"]["inputs"]["prompt"].as_str())
            .find(|p| p.contains("A girl jumps and waves."))
            .expect("green prompt sent to ComfyUI");
        assert!(green_prompt.contains("chroma-key bright green (#00FF00)"));

        let (status, white_job) = rig
            .order(
                words("A girl spins gracefully.")
                    .text("raw", "true")
                    .text("background", "white"),
            )
            .await;
        assert_eq!(status, 201);
        assert_eq!(white_job["background"], "white");
        let white_id = white_job["id"].as_str().expect("id");
        let _ = rig.reaches(white_id, "done").await;
        let comfy_posts = rig.posts("comfyui", "/prompt");
        let white_prompt = comfy_posts
            .iter()
            .filter_map(|body| body["prompt"]["133"]["inputs"]["prompt"].as_str())
            .find(|p| p.contains("A girl spins gracefully."))
            .expect("white prompt sent to ComfyUI");
        assert!(white_prompt.contains("pure white studio backdrop"));

        let (status, bad) = rig.order(words("猫").text("background", "purple")).await;
        assert_eq!(status, 400);
        assert_eq!(bad["error"], "invalid");
    }

    #[tokio::test]
    async fn ref_image_size_defaults_to_match_accepts_max_and_propagates_across_takes_and_refine() {
        let rig = Rig::stills().await;

        // 1. Default video order with a reference image omits ref_image_size in JSON and sends "match" to MiniMaxH3ReferenceToVideo.
        let (status, default_job) = rig
            .order(
                words("A cat walks.")
                    .text("raw", "true")
                    .text("steps", "2")
                    .part("ref", file(png(80, 40), "sheet.png")),
            )
            .await;
        assert_eq!(status, 201, "{default_job}");
        assert!(default_job["takes"][0].get("ref_image_size").is_none());
        let default_id = default_job["id"].as_str().expect("id");
        rig.reaches(default_id, "done").await;
        let first_graph = &rig.posts("comfyui", "/prompt")[0]["prompt"];
        assert_eq!(
            first_graph["133"]["class_type"],
            "MiniMaxH3ReferenceToVideo"
        );
        assert_eq!(first_graph["133"]["inputs"]["ref_image_size"], "match");

        // 2. Video order with ref_image_size=max persists on take and sends "max" to ComfyUI.
        let (status, max_job) = rig
            .order(
                words("A dancer spins.")
                    .text("raw", "true")
                    .text("steps", "2")
                    .text("ref_image_size", "max")
                    .part("ref", file(png(80, 40), "sheet.png")),
            )
            .await;
        assert_eq!(status, 201, "{max_job}");
        assert_eq!(max_job["takes"][0]["ref_image_size"], "max");
        let max_id = max_job["id"].as_str().expect("id");
        rig.reaches(max_id, "done").await;
        let max_graph = &rig.posts("comfyui", "/prompt")[1]["prompt"];
        assert_eq!(max_graph["133"]["class_type"], "MiniMaxH3ReferenceToVideo");
        assert_eq!(max_graph["133"]["inputs"]["ref_image_size"], "max");

        // 3. Adding a take via JSON API accepts ref_image_size="max".
        let (status, added) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{default_id}/takes"),
                json!({"steps": 2, "ref_image_size": "max"}),
            )
            .await;
        assert_eq!(status, 201, "{added}");
        assert_eq!(added["takes"][1]["ref_image_size"], "max");
        rig.take_reaches(default_id, 2, "done").await;
        let added_graph = &rig.posts("comfyui", "/prompt")[2]["prompt"];
        assert_eq!(added_graph["133"]["inputs"]["ref_image_size"], "max");

        // 4. Refining a ref_image_size="max" take preserves "max" at full steps.
        let (status, refined) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{max_id}/takes/1/refine"),
                json!({}),
            )
            .await;
        assert_eq!(status, 201, "{refined}");
        assert_eq!(refined["takes"][1]["ref_image_size"], "max");
        rig.take_reaches(max_id, 2, "done").await;
        let refined_graph = &rig.posts("comfyui", "/prompt")[3]["prompt"];
        assert_eq!(refined_graph["133"]["inputs"]["ref_image_size"], "max");

        // 5. Invalid value and still orders with ref_image_size=max are rejected with 400.
        let (status, bad) = rig.order(words("猫").text("ref_image_size", "ultra")).await;
        assert_eq!(status, 400, "{bad}");
        assert_eq!(bad["error"], "invalid");

        let (status, still_bad) = rig
            .order(
                words("静止画")
                    .text("kind", "still")
                    .text("ref_image_size", "max"),
            )
            .await;
        assert_eq!(status, 400, "{still_bad}");
        assert_eq!(still_bad["error"], "video_options_not_offered");
    }

    #[tokio::test]
    #[allow(clippy::too_many_lines)]
    async fn refmod_lists_creates_and_attaches_to_video_graph() {
        let rig = Rig::stills().await;

        // 1. Initially ComfyUI advertises MiniMaxH3RefModsLoader with no saved RefMods.
        let (status, initial) = rig.get("/api/refmods").await;
        assert_eq!(status, 200);
        assert_eq!(
            initial,
            json!({"available": true, "refmods": [], "items": []})
        );

        // 2. Creating a RefMod uploads the picture, auto-describes via LLM, records assets,
        //    and queues MiniMaxH3RefModExtract.
        let create_form = Form::new()
            .text("name", "miyamai_moka")
            .text("resolution", "2048")
            .part("ref", file(png(80, 40), "moka.png"));
        let res = rig
            .http
            .post(rig.url("/api/refmods"))
            .multipart(create_form)
            .send()
            .await
            .expect("POST /api/refmods");
        assert_eq!(res.status().as_u16(), 201);
        let created: Value = res.json().await.expect("json");
        assert_eq!(created["name"], "miyamai_moka");
        assert_eq!(created["refmods"], json!(["miyamai_moka"]));
        let item = &created["items"][0];
        assert_eq!(item["name"], "miyamai_moka");
        assert_eq!(
            item["description"],
            "2D anime girl with white hair and twin-cat choker."
        );
        assert_eq!(item["resolution"], 2048);
        assert_eq!(item["assets"].as_array().expect("assets").len(), 1);
        assert_eq!(item["assets"][0]["name"], "moka.png");

        let prompts = rig.posts("comfyui", "/prompt");
        let extract = &prompts[0]["prompt"]["extract"];
        assert_eq!(extract["class_type"], "MiniMaxH3RefModExtract");
        assert_eq!(extract["inputs"]["name"], "miyamai_moka");
        assert_eq!(extract["inputs"]["mode"], "Full Reference");
        assert_eq!(extract["inputs"]["image_refs"], "separate");
        assert_eq!(extract["inputs"]["ref_resolution"], 2048);
        assert_eq!(
            extract["inputs"]["description"],
            "2D anime girl with white hair and twin-cat choker."
        );

        // 3. Ordering a video with refmod=miyamai_moka injects appearance hints into the LLM
        //    and wires Loader + Apply into BasicGuider.
        let (status, job) = rig
            .order(words("ステージで踊る").text("refmod", "miyamai_moka"))
            .await;
        assert_eq!(status, 201, "{job}");
        assert_eq!(job["refmods"], json!(["miyamai_moka"]));
        let job_id = job["id"].as_str().expect("id");
        rig.reaches(job_id, "done").await;

        let llm_posts = rig.posts("llm", "/v1/chat/completions");
        let video_llm = llm_posts
            .iter()
            .find(|p| p["asked"] == "video_prompt")
            .expect("video prompt LLM call");
        let llm_texts = video_llm["texts"].as_array().expect("texts");
        assert!(
            llm_texts.iter().any(|t| t
                .as_str()
                .is_some_and(|s| s.contains("Active RefMod") && s.contains("twin-cat choker"))),
            "expected RefMod hint injected into video LLM call: {llm_texts:?}"
        );

        let video_graph = &rig.posts("comfyui", "/prompt")[1]["prompt"];
        assert_eq!(
            video_graph["refmods_load"]["class_type"],
            "MiniMaxH3RefModsLoader"
        );
        assert_eq!(
            video_graph["refmods_load"]["inputs"]["mod_1"],
            "miyamai_moka"
        );
        assert_eq!(
            video_graph["refmods_apply"]["class_type"],
            "MiniMaxH3RefModApply"
        );
        assert_eq!(
            video_graph["130"]["inputs"]["conditioning"],
            json!(["refmods_apply", 0])
        );

        // 4. Default zoning ([""]) hides subdirectory RefMods and refuses them in orders & API.
        std::fs::write(rig.path("refmods"), "alt/isolated_char\n").unwrap();
        let (status, zoned) = rig.get("/api/refmods").await;
        assert_eq!(status, 200);
        assert_eq!(zoned["refmods"], json!(["miyamai_moka"]));
        let (status, refused_sub) = rig
            .order(words("猫").text("refmod", "alt/isolated_char"))
            .await;
        assert_eq!(status, 400, "{refused_sub}");
        assert_eq!(refused_sub["error"], "invalid_refmod");
        let patch_sub = rig
            .http
            .patch(rig.url("/api/refmods/alt/isolated_char"))
            .json(&json!({"description": "nope"}))
            .send()
            .await
            .expect("PATCH out-of-zone");
        assert_eq!(patch_sub.status().as_u16(), 403);

        // 5. Invalid refmod name and still orders with refmod are refused.
        let (status, bad_name) = rig.order(words("猫").text("refmod", "../evil")).await;
        assert_eq!(status, 400, "{bad_name}");
        assert_eq!(bad_name["error"], "invalid_refmod");

        let (status, still_refmod) = rig
            .order(
                words("静止画")
                    .text("kind", "still")
                    .text("refmod", "miyamai_moka"),
            )
            .await;
        assert_eq!(status, 400, "{still_refmod}");
        assert_eq!(still_refmod["error"], "video_options_not_offered");
    }

    #[tokio::test]
    async fn refmod_zoning_rename_edit_and_delete() {
        let rig = Rig::set_up(Setup {
            offer: Offer::Stills,
            refmod_zoning: true,
            ..Setup::default()
        })
        .await;
        // Seed one built-in sample (outside refmods_dir) and one root file inside refmods_dir.
        std::fs::write(rig.path("refmods"), "vanellope_example\n").unwrap();

        // 1. Create under configured save_dir ("alt") with custom description.
        let create_form = Form::new()
            .text("name", "moka_alt")
            .text("description", "Initial custom description.")
            .part("ref", file(png(80, 40), "m1.png"))
            .part("ref", file(png(80, 40), "m2.png"));
        let res = rig
            .http
            .post(rig.url("/api/refmods"))
            .multipart(create_form)
            .send()
            .await
            .expect("POST /api/refmods");
        assert_eq!(res.status().as_u16(), 201);
        let created: Value = res.json().await.expect("json");
        assert_eq!(created["name"], "alt/moka_alt");
        assert_eq!(
            created["refmods"],
            json!(["alt/moka_alt", "vanellope_example"])
        );
        let alt_item = created["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["name"] == "alt/moka_alt")
            .expect("alt/moka_alt");
        assert_eq!(alt_item["dir"], "alt");
        assert_eq!(alt_item["can_manage"], true);
        assert_eq!(alt_item["description"], "Initial custom description.");
        assert_eq!(alt_item["members"], 2);
        let builtin_item = created["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["name"] == "vanellope_example")
            .expect("vanellope_example");
        assert_eq!(builtin_item["can_manage"], false);

        let extract = &rig.posts("comfyui", "/prompt")[0]["prompt"]["extract"];
        assert_eq!(extract["inputs"]["subfolder"], "alt");
        assert_eq!(
            extract["inputs"]["description"],
            "Initial custom description."
        );

        // 2. Rename and edit description of managed RefMod under "alt".
        let patched = rig
            .http
            .patch(rig.url("/api/refmods/alt/moka_alt"))
            .json(&json!({"new_name": "moka_v2", "description": "Updated outfit details."}))
            .send()
            .await
            .expect("PATCH");
        assert_eq!(patched.status().as_u16(), 200);
        let body: Value = patched.json().await.expect("json");
        assert_eq!(body["name"], "alt/moka_v2");
        assert_eq!(body["refmods"], json!(["alt/moka_v2", "vanellope_example"]));
        let renamed_item = body["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["name"] == "alt/moka_v2")
            .expect("alt/moka_v2");
        assert_eq!(renamed_item["description"], "Updated outfit details.");
        assert!(rig.path("refmods_root/alt/moka_v2.safetensors").is_file());
        assert!(!rig.path("refmods_root/alt/moka_alt.safetensors").exists());

        // 3. Built-in example cannot be renamed on disk, but DELETE hides it cleanly.
        let bad_rename = rig
            .http
            .patch(rig.url("/api/refmods/vanellope_example"))
            .json(&json!({"new_name": "van2"}))
            .send()
            .await
            .expect("PATCH builtin");
        assert_eq!(bad_rename.status().as_u16(), 400);
        let hide_res = rig
            .http
            .delete(rig.url("/api/refmods/vanellope_example"))
            .send()
            .await
            .expect("DELETE builtin");
        assert_eq!(hide_res.status().as_u16(), 200);
        let after_hide: Value = hide_res.json().await.expect("json");
        assert_eq!(after_hide["refmods"], json!(["alt/moka_v2"]));

        // 4. DELETE on managed RefMod removes the file on disk and from list.
        let del_res = rig
            .http
            .delete(rig.url("/api/refmods/alt/moka_v2"))
            .send()
            .await
            .expect("DELETE managed");
        assert_eq!(del_res.status().as_u16(), 200);
        let after_del: Value = del_res.json().await.expect("json");
        assert_eq!(after_del["refmods"], json!([]));
        assert!(!rig.path("refmods_root/alt/moka_v2.safetensors").exists());
    }

    fn find_refmod_item<'a>(body: &'a Value, name: &str) -> &'a Value {
        body["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["name"] == name)
            .unwrap_or_else(|| panic!("missing RefMod item {name} in {body}"))
    }

    #[tokio::test]
    async fn refmod_studio_zoning_decode_and_translate_persist_across_restart() {
        let mut rig = Rig::set_up(Setup {
            offer: Offer::Stills,
            refmod_zoning: true,
            ..Setup::default()
        })
        .await;

        let ext_meta = json!({
            "_format_version": 5,
            "kind": "bundle",
            "name": "shared_ext",
            "members": [
                {"name": "shared_ext_01", "kind": "image", "latent_t": 1, "latent_h": 32, "latent_w": 32, "description": "External bundle note"},
                {"name": "shared_ext_02", "kind": "image", "latent_t": 1, "latent_h": 32, "latent_w": 32, "description": "External bundle note"}
            ]
        });
        let ext_header = json!({"__metadata__": {"refmod_meta": ext_meta.to_string()}}).to_string();
        let mut ext_bytes = (ext_header.len() as u64).to_le_bytes().to_vec();
        ext_bytes.extend_from_slice(ext_header.as_bytes());
        std::fs::write(rig.path("refmods_root/shared_ext.safetensors"), &ext_bytes).unwrap();

        let (st, listed) = rig.get("/api/refmods").await;
        assert_eq!(st, 200);
        let shared = find_refmod_item(&listed, "shared_ext");
        assert_eq!(shared["can_manage"], true);
        assert_eq!(shared["can_overwrite"], false);
        assert_eq!(shared["can_decode"], true);
        assert_eq!(shared["members"], 2);
        assert_eq!(shared["assets"].as_array().unwrap().len(), 0);
        assert!(shared["updated_unix"].as_u64().unwrap_or(0) > 0);

        let bad_overwrite = Form::new()
            .text("resolution", "1024")
            .part("ref", file(png(64, 36), "p1.png"));
        let res = rig
            .http
            .put(rig.url("/api/refmods/shared_ext"))
            .multipart(bad_overwrite)
            .send()
            .await
            .unwrap();
        assert_eq!(res.status().as_u16(), 403);

        let (st, decoded) = rig
            .send(
                Method::POST,
                "/api/refmod-decode",
                json!({"name": "shared_ext"}),
            )
            .await;
        assert_eq!(st, 200, "{decoded}");
        let dec_item = find_refmod_item(&decoded, "shared_ext");
        let dec_assets = dec_item["assets"].as_array().unwrap();
        assert_eq!(dec_assets.len(), 2, "{dec_item}");
        assert_ne!(dec_assets[0]["id"], dec_assets[1]["id"]);
        assert_eq!(dec_item["description"], "External bundle note");

        let (st, tr) = rig
            .send(
                Method::POST,
                "/api/refmod-translate",
                json!({"text": "銀髪ショート・青い目・黒いジャケット", "name": "hero"}),
            )
            .await;
        assert_eq!(st, 200, "{tr}");
        assert_eq!(
            tr["description"],
            "English: 銀髪ショート・青い目・黒いジャケット"
        );
        let (st_empty, _) = rig
            .send(
                Method::POST,
                "/api/refmod-translate",
                json!({"text": "   "}),
            )
            .await;
        assert_eq!(st_empty, 400);

        rig.kill_server(KILL);
        rig.start_server().await;
        let (st, after) = rig.get("/api/refmods").await;
        assert_eq!(st, 200);
        assert_eq!(
            find_refmod_item(&after, "shared_ext")["assets"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }

    async fn send_refmod_form(rig: &Rig, method: Method, path: &str, form: Form) -> (u16, Value) {
        let res = rig
            .http
            .request(method, rig.url(path))
            .multipart(form)
            .send()
            .await
            .unwrap();
        let status = res.status().as_u16();
        let body: Value = res.json().await.unwrap();
        (status, body)
    }

    #[tokio::test]
    async fn refmod_studio_rebake_and_copy_persist_across_restart() {
        let mut rig = Rig::set_up(Setup {
            offer: Offer::Stills,
            refmod_zoning: true,
            ..Setup::default()
        })
        .await;

        let llm_before = rig.posts("llm", "/v1/chat/completions").len();
        let create_form = Form::new()
            .text("name", "hero")
            .text("resolution", "1024")
            .text("auto_describe", "false")
            .text("create_only", "true")
            .part("ref", file(png(64, 36), "a.png"))
            .part("ref", file(png(80, 40), "b.png"));
        let (st, created) = send_refmod_form(&rig, Method::POST, "/api/refmods", create_form).await;
        assert_eq!(st, 201);
        assert_eq!(created["name"], "alt/hero");
        assert_eq!(rig.posts("llm", "/v1/chat/completions").len(), llm_before);
        let hero_item = find_refmod_item(&created, "alt/hero");
        assert_eq!(hero_item["can_overwrite"], true);
        assert_eq!(hero_item["description"], "");
        let orig_assets = hero_item["assets"].as_array().unwrap();
        let id_a = orig_assets[0]["id"].as_str().unwrap().to_owned();
        let id_b = orig_assets[1]["id"].as_str().unwrap().to_owned();

        let dup_form = Form::new()
            .text("name", "hero")
            .text("create_only", "true")
            .text("ref", format!("asset:{id_a}"));
        let (dup_st, _) = send_refmod_form(&rig, Method::POST, "/api/refmods", dup_form).await;
        assert_eq!(dup_st, 409);

        let rebake_form = Form::new()
            .text("resolution", "2048")
            .text("description", "Handwritten English description.")
            .text("ref", format!("asset:{id_b}"))
            .part("ref", file(png(96, 48), "c.png"));
        let (put_st, rebaked) =
            send_refmod_form(&rig, Method::PUT, "/api/refmods/alt/hero", rebake_form).await;
        assert_eq!(put_st, 200);
        let rebaked_item = find_refmod_item(&rebaked, "alt/hero");
        assert_eq!(rebaked_item["resolution"], 2048);
        assert_eq!(
            rebaked_item["description"],
            "Handwritten English description."
        );
        let rebaked_assets = rebaked_item["assets"].as_array().unwrap();
        assert_eq!(rebaked_assets[0]["id"], id_b);
        assert_ne!(rebaked_assets[1]["id"], id_a);
        let id_c = rebaked_assets[1]["id"].as_str().unwrap().to_owned();

        let copy_form = Form::new()
            .text("name", "hero_v2")
            .text("resolution", "1024")
            .text("description", "Variant v2 notes.")
            .text("auto_describe", "false")
            .text("create_only", "true")
            .text("ref", format!("asset:{id_c}"));
        let (copy_st, copied) =
            send_refmod_form(&rig, Method::POST, "/api/refmods", copy_form).await;
        assert_eq!(copy_st, 201);
        assert_eq!(copied["name"], "alt/hero_v2");

        rig.kill_server(KILL);
        rig.start_server().await;
        let (st, after) = rig.get("/api/refmods").await;
        assert_eq!(st, 200);
        let hero_after = find_refmod_item(&after, "alt/hero");
        assert_eq!(hero_after["resolution"], 2048);
        assert_eq!(
            hero_after["description"],
            "Handwritten English description."
        );
        let ids_after: Vec<&str> = hero_after["assets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids_after, vec![id_b.as_str(), id_c.as_str()]);
        assert_eq!(
            find_refmod_item(&after, "alt/hero_v2")["assets"][0]["id"],
            id_c
        );
    }

    #[tokio::test]
    async fn refmod_clone_and_prebake_llm_describe_and_refine_skip_comfyui() {
        let mut rig = Rig::set_up(Setup {
            offer: Offer::Stills,
            refmod_zoning: true,
            ..Setup::default()
        })
        .await;

        // 1. Pre-bake image description + iterative Japanese revision MUST NOT call ComfyUI.
        let comfy_before = rig.posts("comfy", "/prompt").len();
        let desc_form = Form::new()
            .text("name", "moka")
            .part("ref", file(png(64, 36), "front.png"));
        let (st, described) =
            send_refmod_form(&rig, Method::POST, "/api/refmod-describe", desc_form).await;
        assert_eq!(st, 200, "{described}");
        assert!(
            described["description"]
                .as_str()
                .unwrap()
                .contains("white hair")
        );
        assert!(described["ja"].as_str().unwrap().contains("白髪"));
        assert_eq!(
            rig.posts("comfy", "/prompt").len(),
            comfy_before,
            "refmod-describe must not queue ComfyUI"
        );

        let (st, refined) = rig
            .send(
                Method::POST,
                "/api/refmod-translate",
                json!({
                    "text": "髪を銀髪ボブに統一して",
                    "current": described["description"],
                    "name": "moka"
                }),
            )
            .await;
        assert_eq!(st, 200, "{refined}");
        assert!(
            refined["description"]
                .as_str()
                .unwrap()
                .contains("Revised: 髪を銀髪ボブに統一して")
        );
        assert!(refined["ja"].as_str().unwrap().contains("修正反映"));
        assert_eq!(rig.posts("comfy", "/prompt").len(), comfy_before);

        // 2. Create one RefMod, then clone it instantly on disk without touching ComfyUI.
        let create_form = Form::new()
            .text("name", "orig")
            .text("resolution", "1024")
            .text("description", "Initial summary.")
            .text("auto_describe", "false")
            .part("ref", file(png(64, 36), "p1.png"));
        let (st, created) = send_refmod_form(&rig, Method::POST, "/api/refmods", create_form).await;
        assert_eq!(st, 201);
        let orig_asset = find_refmod_item(&created, "alt/orig")["assets"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned();

        let comfy_after_create = rig.posts("comfy", "/prompt").len();
        let (st, cloned) = rig
            .send(
                Method::POST,
                "/api/refmod-clone",
                json!({"name": "alt/orig", "new_name": "orig_v2"}),
            )
            .await;
        assert_eq!(st, 201, "{cloned}");
        assert_eq!(cloned["name"], "alt/orig_v2");
        assert_eq!(
            rig.posts("comfy", "/prompt").len(),
            comfy_after_create,
            "clone must copy on disk without ComfyUI"
        );
        let cloned_item = find_refmod_item(&cloned, "alt/orig_v2");
        assert_eq!(cloned_item["description"], "Initial summary.");
        assert_eq!(cloned_item["assets"][0]["id"], orig_asset);

        // Duplicate clone returns 409.
        let (dup_st, _) = rig
            .send(
                Method::POST,
                "/api/refmod-clone",
                json!({"name": "alt/orig", "new_name": "orig_v2"}),
            )
            .await;
        assert_eq!(dup_st, 409);

        // Cloned RefMod & source assets persist cleanly across restart.
        rig.kill_server(KILL);
        rig.start_server().await;
        let (st, after) = rig.get("/api/refmods").await;
        assert_eq!(st, 200);
        let copy_after = find_refmod_item(&after, "alt/orig_v2");
        assert_eq!(copy_after["description"], "Initial summary.");
        assert_eq!(copy_after["assets"][0]["id"], orig_asset);
    }

    #[tokio::test]
    async fn video_lora_lists_in_info_wires_lora_loader_and_rejects_unknown() {
        let rig = Rig::set_up(Setup {
            offer: Offer::Stills,
            video_loras: true,
            ..Setup::default()
        })
        .await;

        let (status, info) = rig.get("/api/info").await;
        assert_eq!(status, 200);
        assert_eq!(
            info["video_loras"],
            json!([{"name": "360° ターンテーブル", "orbit": true}])
        );

        let (status, job) = rig
            .order(
                words("One frozen instant. In a continuous 360 orbit.")
                    .text("raw", "true")
                    .text("seconds", "3")
                    .text("lora", "360° ターンテーブル")
                    .part("first", file(png(80, 80), "pose.png"))
                    .part("last", file(png(80, 80), "pose.png")),
            )
            .await;
        assert_eq!(status, 201, "{job}");
        assert_eq!(job["loras"], json!(["360° ターンテーブル"]));
        let id = job["id"].as_str().expect("id");
        rig.reaches(id, "done").await;

        let graph = &rig.posts("comfyui", "/prompt")[0]["prompt"];
        assert_eq!(graph["lora_1"]["class_type"], "LoraLoaderModelOnly");
        assert_eq!(
            graph["lora_1"]["inputs"]["lora_name"],
            "minimax_h3_flf2v_lora_v1.safetensors"
        );
        assert_eq!(graph["lora_1"]["inputs"]["strength_model"], 1.0);
        assert_eq!(graph["130"]["inputs"]["model"], json!(["lora_1", 0]));
        assert_eq!(graph["128"]["inputs"]["model"], json!(["lora_1", 0]));

        let (status, bad) = rig.order(words("猫").text("lora", "no-such")).await;
        assert_eq!(status, 400, "{bad}");
        assert_eq!(bad["error"], "no_such_lora");

        let (status, still_bad) = rig
            .order(
                words("静止画")
                    .text("kind", "still")
                    .text("lora", "360° ターンテーブル"),
            )
            .await;
        assert_eq!(status, 400, "{still_bad}");
        assert_eq!(still_bad["error"], "video_options_not_offered");
    }

    #[tokio::test]
    async fn still_upscale_uses_kandinsky_imagesr_and_rejects_when_unconfigured() {
        // 1. Without image.upscale, POST /api/jobs/{still}/takes/1/upscale returns 400 upscale_not_offered.
        let plain = Rig::stills().await;
        let (_, plain_info) = plain.get("/api/info").await;
        assert_eq!(plain_info["still_upscale"], false);
        let (_, plain_still) = plain
            .order(words("立ち絵").text("kind", "still").text("raw", "true"))
            .await;
        let plain_id = plain_still["id"].as_str().expect("id");
        plain.reaches(plain_id, "done").await;
        let (status, err) = plain
            .send(
                Method::POST,
                &format!("/api/jobs/{plain_id}/takes/1/upscale"),
                json!({}),
            )
            .await;
        assert_eq!(status, 400, "{err}");
        assert_eq!(err["error"], "upscale_not_offered");

        // 2. With image.upscale configured, still upscale queues KandinskySRUpscale and produces PNG take 2.
        let rig = Rig::set_up(Setup {
            offer: Offer::Stills,
            still_upscale: true,
            ..Setup::default()
        })
        .await;
        let (_, info) = rig.get("/api/info").await;
        assert_eq!(info["still_upscale"], true);

        let (status, still_job) = rig
            .order(
                words("A character standing on stage.")
                    .text("kind", "still")
                    .text("prompt", "A character standing on stage."),
            )
            .await;
        assert_eq!(status, 201, "{still_job}");
        let id = still_job["id"].as_str().expect("id");
        rig.reaches(id, "done").await;

        let (status, upscaled) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/1/upscale"),
                json!({}),
            )
            .await;
        assert_eq!(status, 201, "{upscaled}");
        assert_eq!(upscaled["takes"][1]["upscaled_from"], 1);
        rig.take_reaches(id, 2, "done").await;

        let graph = &rig.posts("comfyui", "/prompt")[1]["prompt"];
        assert_eq!(graph["sr_model"]["class_type"], "KandinskySRModelLoader");
        assert_eq!(
            graph["sr_model"]["inputs"]["model_name"],
            "kandinsky_imagesr_2.0.safetensors"
        );
        assert_eq!(graph["vae"]["inputs"]["vae_name"], "ae.safetensors");
        assert_eq!(graph["upscale"]["class_type"], "KandinskySRUpscale");
        assert_eq!(graph["upscale"]["inputs"]["upscale_factor"], "2");
        assert_eq!(graph["9"]["class_type"], "SaveImage");

        // 3. Upscaling an already-upscaled still take is rejected.
        let (status, again) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/2/upscale"),
                json!({}),
            )
            .await;
        assert_eq!(status, 409, "{again}");
    }

    #[tokio::test]
    async fn still_background_removal_uses_ben3_and_rejects_invalid_requests() {
        // 1. Without image.background_removal, POST .../remove-background returns 400.
        let plain = Rig::stills().await;
        let (_, plain_info) = plain.get("/api/info").await;
        assert_eq!(plain_info["still_background_removal"], false);
        let (_, plain_still) = plain
            .order(words("立ち絵").text("kind", "still").text("raw", "true"))
            .await;
        let plain_id = plain_still["id"].as_str().expect("id");
        plain.reaches(plain_id, "done").await;
        let (status, err) = plain
            .send(
                Method::POST,
                &format!("/api/jobs/{plain_id}/takes/1/remove-background"),
                json!({}),
            )
            .await;
        assert_eq!(status, 400, "{err}");
        assert_eq!(err["error"], "background_removal_not_offered");

        // 2. With image.background_removal configured, queues BEN3RemoveBackground and produces take 2.
        let rig = Rig::set_up(Setup {
            offer: Offer::Stills,
            still_upscale: true,
            still_background_removal: true,
            ..Setup::default()
        })
        .await;
        let (_, info) = rig.get("/api/info").await;
        assert_eq!(info["still_background_removal"], true);

        let (status, still_job) = rig
            .order(
                words("A character standing on stage.")
                    .text("kind", "still")
                    .text("raw", "true"),
            )
            .await;
        assert_eq!(status, 201, "{still_job}");
        let id = still_job["id"].as_str().expect("id");
        rig.reaches(id, "done").await;

        let (status, queued) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/1/remove-background"),
                json!({}),
            )
            .await;
        assert_eq!(status, 201, "{queued}");
        assert_eq!(queued["takes"][1]["cutout_from"], 1);
        rig.take_reaches(id, 2, "done").await;
        let done = rig.job(id).await;
        assert_eq!(done["takes"][1]["cutout_from"], 1);
        assert!(done["takes"][1]["video"].as_str().is_some());

        let graph = &rig.posts("comfyui", "/prompt")[1]["prompt"];
        assert_eq!(graph["load"]["class_type"], "LoadImage");
        assert_eq!(graph["bg_remove"]["class_type"], "BEN3RemoveBackground");
        assert_eq!(graph["bg_remove"]["inputs"]["model_name"], "ben3.pth");
        assert_eq!(graph["bg_remove"]["inputs"]["background"], "transparent");
        assert_eq!(graph["bg_remove"]["inputs"]["precision"], "fp16");
        assert_eq!(graph["9"]["class_type"], "SaveImage");

        // 3. Removing background again or upscaling a cutout take is rejected with 409.
        let (status, again) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/2/remove-background"),
                json!({}),
            )
            .await;
        assert_eq!(status, 409, "{again}");
        let (status, up_cutout) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/2/upscale"),
                json!({}),
            )
            .await;
        assert_eq!(status, 409, "{up_cutout}");

        // 4. Calling remove-background on a video job returns 400 not_still.
        let (_, video_job) = rig.order(words("歩く").text("raw", "true")).await;
        let vid_id = video_job["id"].as_str().expect("id");
        rig.reaches(vid_id, "done").await;
        let (status, not_still) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{vid_id}/takes/1/remove-background"),
                json!({}),
            )
            .await;
        assert_eq!(status, 400, "{not_still}");
        assert_eq!(not_still["error"], "not_still");
    }

    #[tokio::test]
    async fn auto_seconds_picks_duration_from_llm_and_refuses_raw_or_still() {
        let rig = Rig::stills().await;
        // Ask fake LLM to pick 8s when `recommended_seconds` is requested.
        std::fs::write(rig.path("llm_seconds"), "8").unwrap();

        let (status, ordered) = rig
            .order(words("ゆっくり立ち上がって1回転してから手を振る").text("seconds", "auto"))
            .await;
        assert_eq!(status, 201, "{ordered}");
        assert_eq!(ordered["auto_seconds"], true);
        let id = ordered["id"].as_str().expect("id");
        let done = rig.reaches(id, "done").await;
        assert_eq!(done["auto_seconds"], true);
        assert_eq!(done["seconds"], 8);

        let llm_call = rig
            .posts("llm", "/v1/chat/completions")
            .into_iter()
            .find(|p| p["asked"] == "video_prompt")
            .expect("video_prompt");
        let order = llm_call["order"].as_array().expect("schema order");
        assert!(
            order.iter().any(|k| k == "recommended_seconds"),
            "expected recommended_seconds in LLM schema: {order:?}"
        );
        // ComfyUI graph received 8s frame count (192 frames for MiniMax H3).
        let graph = &rig.posts("comfyui", "/prompt")[0]["prompt"];
        let i2v = graph
            .as_object()
            .expect("graph object")
            .values()
            .find(|node| node["class_type"] == "MiniMaxH3ImageToVideo")
            .expect("MiniMaxH3ImageToVideo node");
        assert_eq!(i2v["inputs"]["length"], 192);

        // Raw prompt and still orders reject seconds=auto.
        let (status, raw_bad) = rig
            .order(
                words("A girl waves.")
                    .text("raw", "true")
                    .text("seconds", "auto"),
            )
            .await;
        assert_eq!(status, 400, "{raw_bad}");
        assert_eq!(raw_bad["error"], "auto_seconds_needs_llm");

        let (status, still_bad) = rig
            .order(
                words("静止画")
                    .text("kind", "still")
                    .text("seconds", "auto"),
            )
            .await;
        assert_eq!(status, 400, "{still_bad}");
        assert_eq!(still_bad["error"], "video_options_not_offered");
    }

    #[tokio::test]
    async fn asset_import_from_url_upgrades_depot_view_and_thumb_urls() {
        use axum::{Router, http::header, response::IntoResponse, routing::get};

        let sample_png = png(64, 48);
        let bytes_for_files = sample_png.clone();
        let mock = Router::new()
            .route(
                "/files/comfyui/moca.png",
                get(move || {
                    let body = bytes_for_files.clone();
                    async move { ([(header::CONTENT_TYPE, "image/png")], body) }
                }),
            )
            .route(
                "/view/comfyui/moca.png",
                get(|| async { "<html>viewer</html>".into_response() }),
            )
            .route(
                "/not-an-image",
                get(|| async { "plain text".into_response() }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, mock).await;
        });

        let rig = Rig::new().await;
        let client = reqwest::Client::new();

        // 1. Importing a depot /view/ URL upgrades to /files/ and stores the full-res PNG.
        let view_url = format!("http://{addr}/view/comfyui/moca.png");
        let resp = client
            .post(rig.url("/api/assets"))
            .multipart(Form::new().text("url", view_url).text("label", "default"))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 201);
        let asset: Value = resp.json().await.unwrap();
        assert_eq!(asset["width"], 64);
        assert_eq!(asset["height"], 48);
        assert_eq!(asset["name"], "moca.png");
        let first_id = asset["id"].as_str().unwrap().to_owned();

        // 2. Importing the matching /thumbs/ URL upgrades to the same /files/ PNG and deduplicates.
        let thumb_url = format!("http://{addr}/thumbs/comfyui/moca.png?v=12345");
        let resp2 = client
            .post(rig.url("/api/assets"))
            .multipart(Form::new().text("url", thumb_url))
            .send()
            .await
            .unwrap();
        assert_eq!(resp2.status(), 201);
        let asset2: Value = resp2.json().await.unwrap();
        assert_eq!(asset2["id"], first_id);

        // 3. Non-image remote URL is cleanly refused with 400.
        let bad_url = format!("http://{addr}/not-an-image");
        let bad_resp = client
            .post(rig.url("/api/assets"))
            .multipart(Form::new().text("url", bad_url))
            .send()
            .await
            .unwrap();
        assert_eq!(bad_resp.status(), 400);

        server.abort();
    }

    #[tokio::test]
    async fn cue_translate_translates_short_japanese_cue_and_rejects_empty_text() {
        let rig = Rig::new().await;
        let client = reqwest::Client::new();

        let resp = client
            .post(rig.url("/api/cue-translate"))
            .json(&json!({
                "text": "ここでカメラを見てニコッと微笑む",
                "context": "A silver-haired girl dances on stage."
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 200);
        let body: Value = resp.json().await.unwrap();
        assert_eq!(
            body["cue"],
            "Directing cue: ここでカメラを見てニコッと微笑む."
        );

        let asked = rig.posts("llm", "/v1/chat/completions");
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0]["asked"], "timeline_cue");

        let empty = client
            .post(rig.url("/api/cue-translate"))
            .json(&json!({ "text": "   " }))
            .send()
            .await
            .unwrap();
        assert_eq!(empty.status(), 400);
    }

    #[tokio::test]
    async fn ripple_propagates_still_and_uploaded_anchors_and_rejects_unconfigured_desk() {
        let plain = Rig::new().await;
        let v0 = plain.ordered(words("猫が歩く")).await;
        plain.reaches(&v0, "done").await;
        let client = reqwest::Client::new();
        let refused = client
            .post(plain.url(&format!("/api/jobs/{v0}/takes/1/ripple")))
            .multipart(
                Form::new()
                    .text("frame_1", "10")
                    .part("anchor_1", file(png(64, 36), "edit.png")),
            )
            .send()
            .await
            .unwrap();
        assert_eq!(refused.status(), 400);
        let err: Value = refused.json().await.unwrap();
        assert_eq!(err["error"], "ripple_not_offered");

        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let video_id = rig.ordered(words("ステージで踊る")).await;
        rig.reaches(&video_id, "done").await;
        let kf_resp = client
            .post(rig.url("/api/jobs/keyframe"))
            .multipart(
                Form::new()
                    .text("label", "default")
                    .text("title", "赤ジャケット版")
                    .part("picture", file(png(64, 36), "red.png")),
            )
            .send()
            .await
            .unwrap();
        assert_eq!(kf_resp.status(), 201);
        let kf: Value = kf_resp.json().await.unwrap();
        let kf_id = kf["id"].as_str().unwrap().to_owned();

        let llm_before = rig.posts("llm", "/v1/chat/completions").len();
        let resp = client
            .post(rig.url(&format!("/api/jobs/{video_id}/takes/1/ripple")))
            .multipart(
                Form::new()
                    .text("anchor_1", format!("still:{kf_id}"))
                    .text("frame_1", "5")
                    .text("frame_2", "18")
                    .text("note", "赤ジャケット＋メガネ")
                    .part("anchor_2", file(png(64, 36), "glasses.png")),
            )
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 201);
        let rippled: Value = resp.json().await.unwrap();
        let ripple_id = rippled["id"].as_str().unwrap().to_owned();
        assert_eq!(rippled["source"]["job_id"], video_id);
        assert_eq!(rippled["source"]["take"], 1);
        assert_eq!(rippled["ripple"]["anchors"].as_array().unwrap().len(), 2);
        assert_eq!(
            rippled["instruction"],
            "ステージで踊る（コマ編集: 赤ジャケット＋メガネ）"
        );

        rig.reaches(&ripple_id, "done").await;
        assert_eq!(
            rig.posts("llm", "/v1/chat/completions").len(),
            llm_before,
            "ripple skips LLM prompt writing"
        );

        let prompts = rig.posts("comfyui", "/prompt");
        let last_graph = &prompts.last().unwrap()["prompt"];
        assert_eq!(last_graph["1"]["class_type"], "UnetLoaderGGUF");
        assert_eq!(last_graph["2"]["class_type"], "LoraLoaderModelOnly");
        assert_eq!(last_graph["3"]["class_type"], "LoraLoaderModelOnly");
        assert_eq!(last_graph["6"]["class_type"], "LoadVideo");
        assert_eq!(last_graph["9"]["class_type"], "MiniMaxH3AddGuide");
        assert_eq!(last_graph["9"]["inputs"]["frame_idx"], 0);
        assert_eq!(last_graph["anchor_guide_1"]["inputs"]["frame_idx"], 5);
        assert_eq!(last_graph["anchor_guide_2"]["inputs"]["frame_idx"], 18);
        assert_eq!(last_graph["92"]["class_type"], "SaveVideo");

        let anchor_file = rippled["ripple"]["anchors"][0]["file"].as_str().unwrap();
        let pic_resp = client
            .get(rig.url(&format!("/api/jobs/{ripple_id}/pictures/{anchor_file}")))
            .send()
            .await
            .unwrap();
        assert_eq!(pic_resp.status(), 200);
    }

    fn pcm_wav_1s() -> Vec<u8> {
        let sr: u32 = 16_000;
        let data_size = sr * 2;
        let mut buf = Vec::with_capacity(44 + data_size as usize);
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&(36 + data_size).to_le_bytes());
        buf.extend_from_slice(b"WAVEfmt ");
        buf.extend_from_slice(&16_u32.to_le_bytes());
        buf.extend_from_slice(&1_u16.to_le_bytes());
        buf.extend_from_slice(&1_u16.to_le_bytes());
        buf.extend_from_slice(&sr.to_le_bytes());
        buf.extend_from_slice(&(sr * 2).to_le_bytes());
        buf.extend_from_slice(&2_u16.to_le_bytes());
        buf.extend_from_slice(&16_u16.to_le_bytes());
        buf.extend_from_slice(b"data");
        buf.extend_from_slice(&data_size.to_le_bytes());
        buf.resize(44 + data_size as usize, 0);
        buf
    }

    #[tokio::test]
    async fn voice_studio_unconfigured_is_graceful_and_local_wav_still_works() {
        let client = reqwest::Client::new();
        let bare = Rig::new().await;
        let (st, info) = bare.get("/api/info").await;
        assert_eq!(st, 200);
        assert_eq!(info["voice_studio"], false);

        let (st, voices) = bare.get("/api/voice/voices").await;
        assert_eq!(st, 200);
        assert_eq!(voices["available"], false);
        assert_eq!(voices["voices"], json!([]));

        let synth_resp = client
            .post(bare.url("/api/voice/speech"))
            .json(&json!({"voice_id": 1, "text": "こんにちは"}))
            .send()
            .await
            .unwrap();
        assert_eq!(synth_resp.status(), 503);
        let err: Value = synth_resp.json().await.unwrap();
        assert_eq!(err["error"], "voice_studio_not_offered");

        let refused = client
            .post(bare.url("/api/jobs"))
            .multipart(words("「おはよう」と微笑む").text("speech", "voice_gen:10"))
            .send()
            .await
            .unwrap();
        assert_eq!(refused.status(), 400);
        let refused_body: Value = refused.json().await.unwrap();
        assert_eq!(refused_body["error"], "voice_studio_not_offered");

        let local_resp = client
            .post(bare.url("/api/jobs"))
            .multipart(
                words("「おはよう」と微笑む").part(
                    "speech",
                    Part::bytes(pcm_wav_1s())
                        .file_name("local.wav")
                        .mime_str("audio/wav")
                        .unwrap(),
                ),
            )
            .send()
            .await
            .unwrap();
        assert_eq!(local_resp.status(), 201);
        let local_job: Value = local_resp.json().await.unwrap();
        assert_eq!(local_job["speech"]["name"], "local.wav");
        bare.reaches(local_job["id"].as_str().unwrap(), "done")
            .await;
    }

    #[tokio::test]
    async fn voice_studio_proxy_and_graceful_outage() {
        let client = reqwest::Client::new();
        let rig = Rig::set_up(Setup {
            voice_studio: true,
            ..Setup::default()
        })
        .await;
        let (st, info) = rig.get("/api/info").await;
        assert_eq!(st, 200);
        assert_eq!(info["voice_studio"], true);

        let (st, voices) = rig.get("/api/voice/voices").await;
        assert_eq!(st, 200);
        assert_eq!(voices["available"], true);
        assert_eq!(voices["voices"].as_array().unwrap().len(), 2);
        assert_eq!(voices["voices"][0]["name"], "あかり");

        let (st, gens) = rig.get("/api/voice/generations").await;
        assert_eq!(st, 200);
        assert_eq!(gens["available"], true);
        assert_eq!(gens["generations"][0]["id"], 10);

        let sample_audio = client
            .get(rig.url("/api/voice/voices/1/audio"))
            .send()
            .await
            .unwrap();
        assert_eq!(sample_audio.status(), 200);
        assert_eq!(
            sample_audio.headers().get("content-type").unwrap(),
            "audio/wav"
        );
        assert_eq!(&sample_audio.bytes().await.unwrap()[..4], b"RIFF");

        let synth = client
            .post(rig.url("/api/voice/speech"))
            .json(&json!({"voice_id": 2, "text": "また明日ね", "speed": 1.15}))
            .send()
            .await
            .unwrap();
        assert_eq!(synth.status(), 200);
        let synth_body: Value = synth.json().await.unwrap();
        let gen_id = synth_body["generation_id"].as_u64().unwrap();
        assert!(gen_id >= 11);
        assert_eq!(
            synth_body["audio_url"],
            format!("/api/voice/generations/{gen_id}/audio")
        );
        assert!(synth_body["duration_secs"].as_f64().unwrap() > 1.0);

        let gen_audio = client
            .get(rig.url(synth_body["audio_url"].as_str().unwrap()))
            .send()
            .await
            .unwrap();
        assert_eq!(gen_audio.status(), 200);
        assert_eq!(&gen_audio.bytes().await.unwrap()[..4], b"RIFF");

        rig.set("voice_down", "1");
        let (st, down_voices) = rig.get("/api/voice/voices").await;
        assert_eq!(st, 200);
        assert_eq!(down_voices["available"], false);
        assert!(down_voices["error"].as_str().is_some());
        rig.clear("voice_down");
    }

    fn graph_classes(graph: &Value) -> Vec<&str> {
        graph
            .as_object()
            .unwrap()
            .values()
            .filter_map(|n| n.get("class_type").and_then(Value::as_str))
            .collect()
    }

    fn assert_speech_locked_graph(graph: &Value) {
        let classes = graph_classes(graph);
        for required in [
            "LoadAudio",
            "EmptyAudio",
            "AudioConcat",
            "VAEEncodeAudio",
            "SolidMask",
            "SetLatentNoiseMask",
            "LTXVConcatAVLatent",
        ] {
            assert!(
                classes.contains(&required),
                "expected stock node {required} in speech-locked graph, got {classes:?}"
            );
        }
        assert_eq!(
            graph["speech_mask"]["inputs"]["value"], 0.0,
            "locked speech audio noise mask must stay at 0.0"
        );
        assert!(
            !classes.contains(&"AudioAdjustVolume"),
            "locked speech must bypass model volume_db adjustment, got {classes:?}"
        );
    }

    #[tokio::test]
    async fn locked_speech_lip_sync_graph_mux_retake_and_clean_comfyui() {
        let client = reqwest::Client::new();
        let rig = Rig::set_up(Setup {
            offer: Offer::Two,
            voice_studio: true,
            clean_comfyui: true,
            ..Setup::default()
        })
        .await;

        let resp = client
            .post(rig.url("/api/jobs"))
            .multipart(
                with_model("カメラ目線で「おはよう！」と微笑む", "本体 B")
                    .text("seconds", "auto")
                    .text("speech", "voice_gen:10")
                    .text("speech_start", "0.5"),
            )
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 201);
        let job: Value = resp.json().await.unwrap();
        let job_id = job["id"].as_str().unwrap().to_owned();
        assert_eq!(job["speech"]["character"], "あかり");
        assert_eq!(job["speech"]["text"], "おはよう！");
        assert_eq!(job["speech"]["voice_id"], 1);
        assert_eq!(job["speech"]["generation_id"], 10);
        assert_eq!(job["speech"]["start_secs"], 0.5);
        assert!(job["speech"]["duration_secs"].as_f64().unwrap() > 1.0);
        rig.reaches(&job_id, "done").await;

        let llm_calls = rig.posts("llm", "/v1/chat/completions");
        let llm_texts = llm_calls.last().unwrap()["texts"].as_array().unwrap();
        assert!(llm_texts.iter().any(|t| {
            let s = t.as_str().unwrap_or("");
            s.contains("あかり") && s.contains("おはよう！") && s.contains("0.5")
        }));

        let prompts = rig.posts("comfyui", "/prompt");
        assert_speech_locked_graph(&prompts.last().unwrap()["prompt"]);

        let speech_resp = client
            .get(rig.url(&format!("/api/jobs/{job_id}/speech")))
            .send()
            .await
            .unwrap();
        assert_eq!(speech_resp.status(), 200);
        let speech_bytes = speech_resp.bytes().await.unwrap();
        assert_eq!(&speech_bytes[..4], b"RIFF");
        assert!(speech_bytes.len() > 20_000);

        let uploaded_speech = std::fs::read_dir(rig.path("input"))
            .unwrap()
            .filter_map(Result::ok)
            .find(|e| e.file_name().to_string_lossy().starts_with("vd-speech-"))
            .expect("expected vd-speech-* file in ComfyUI input/");
        // clean_comfyui silences the uploaded speech after the take is done, not with it
        let deadline = Instant::now() + Duration::from_secs(10);
        while uploaded_speech.metadata().unwrap().len() >= 2_000 {
            assert!(
                Instant::now() < deadline,
                "uploaded speech was not silenced"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        let voice_calls_before = rig.calls("voice").len();
        let retake_resp = client
            .post(rig.url("/api/jobs"))
            .multipart(
                with_model("リテイク：ゆっくり頷く", "本体 A")
                    .text("speech", format!("job:{job_id}/speech.wav"))
                    .text("speech_character", "あかり")
                    .text("speech_text", "おはよう！"),
            )
            .send()
            .await
            .unwrap();
        assert_eq!(retake_resp.status(), 201);
        let retake_id = retake_resp.json::<Value>().await.unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        rig.reaches(&retake_id, "done").await;
        assert_eq!(rig.calls("voice").len(), voice_calls_before);

        let plain_id = rig.ordered(words("風になびく草原")).await;
        rig.reaches(&plain_id, "done").await;
        let plain_prompts = rig.posts("comfyui", "/prompt");
        let plain_classes = graph_classes(&plain_prompts.last().unwrap()["prompt"]);
        assert!(!plain_classes.contains(&"LoadAudio"));
        assert!(!plain_classes.contains(&"LTXVConcatAVLatent"));
    }
}

mod image_desk {
    use super::*;
    use reqwest::Method;

    /// A desk whose settings name the stand-in for image-desk.
    async fn desk() -> Rig {
        Rig::set_up(Setup {
            image_desk: true,
            ..Setup::default()
        })
        .await
    }

    /// The ids of the finished pictures a page of the shelf lists, and where the next begins.
    fn page(shelf: &Value) -> (Vec<u64>, Value) {
        let ids = shelf["finals"]
            .as_array()
            .unwrap()
            .iter()
            .map(|one| one["id"].as_u64().unwrap())
            .collect();
        (ids, shelf["next"].clone())
    }

    /// The PNG image-desk keeps of finished picture `n`, asked of the stand-in itself.
    async fn whole(rig: &Rig, n: u64) -> Vec<u8> {
        let url = format!("http://127.0.0.1:{}/api/finals/{n}/picture", rig.image_desk);
        reqwest::get(url)
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap()
            .to_vec()
    }

    async fn import(rig: &Rig, body: Value) -> (u16, Value) {
        rig.send(Method::POST, "/api/image-desk/import", body).await
    }

    #[tokio::test]
    async fn an_instance_is_linked_to_services_of_its_own_by_its_environment() {
        // one settings file, linked to the voice studio and to image-desk somewhere else
        let mut rig = Rig::set_up(Setup {
            voice_studio: true,
            ..Setup::default()
        })
        .await;
        rig.stop_server();
        let settings = std::fs::read_to_string(rig.path("desk.yaml")).unwrap();
        let elsewhere = format!(
            "{settings}image_desk:\n  url: http://127.0.0.1:{}\n",
            free_port()
        );
        std::fs::write(rig.path("desk.yaml"), elsewhere).unwrap();

        // this instance: its own image-desk, and no voice studio
        rig.env = vec![
            (
                "DESK_IMAGE_DESK_URL".to_owned(),
                format!("http://127.0.0.1:{}/", rig.image_desk),
            ),
            ("DESK_VOICE_URL".to_owned(), String::new()),
        ];
        rig.start_server().await;
        let (_, info) = rig.get("/api/info").await;
        assert_eq!(
            (&info["image_desk"], &info["voice_studio"]),
            (&json!(true), &json!(false))
        );
        let (status, shelf) = rig.get("/api/image-desk/finals?limit=1").await;
        assert_eq!((status, &shelf["finals"][0]["id"]), (200, &json!(14)));
        let (status, voices) = rig.get("/api/voice/voices").await;
        assert_eq!((status, &voices["available"]), (200, &json!(false)));
        assert!(
            rig.calls("voice").is_empty(),
            "the voice studio is not asked"
        );

        // an address that is none stops the start, naming the variable
        rig.stop_server();
        rig.env = vec![("DESK_VOICE_URL".to_owned(), "127.0.0.1:7863".to_owned())];
        let checked = Command::new(env!("CARGO_BIN_EXE_video-desk"))
            .arg("--check")
            .arg(rig.path("desk.yaml"))
            .envs(rig.env.iter().map(|(key, value)| (key, value)))
            .output()
            .unwrap();
        assert!(!checked.status.success());
        let said = String::from_utf8_lossy(&checked.stderr);
        assert!(said.contains("DESK_VOICE_URL"), "{said}");
    }

    #[tokio::test]
    async fn without_its_url_nothing_of_image_desk_is_offered() {
        let rig = Rig::new().await;
        let (_, info) = rig.get("/api/info").await;
        assert_eq!(info["image_desk"], false);
        for path in [
            "/api/image-desk/finals",
            "/api/image-desk/finals/1/small",
            "/api/image-desk/labels",
            "/api/image-desk/album",
            "/api/image-desk/characters",
            "/api/image-desk/characters/1",
        ] {
            let (status, answer) = rig.get(path).await;
            assert_eq!(
                (status, &answer["error"]),
                (503, &json!("image_desk_not_offered")),
                "{path}"
            );
        }
        let (status, answer) = import(&rig, json!({"pictures": [1]})).await;
        assert_eq!(
            (status, &answer["error"]),
            (503, &json!("image_desk_not_offered"))
        );
        let (status, answer) = deposit(
            &rig,
            Form::new()
                .part("picture", file(png(8, 8), "f.png"))
                .text("note", "背景を消して"),
        )
        .await;
        assert_eq!(
            (status, &answer["error"]),
            (503, &json!("image_desk_not_offered"))
        );
        assert!(
            rig.calls("image-desk").is_empty(),
            "image-desk is not asked"
        );
    }

    #[tokio::test]
    async fn the_shelf_is_relayed_drawn_and_newest_first_a_page_at_a_time() {
        let rig = desk().await;
        let (_, info) = rig.get("/api/info").await;
        assert_eq!(info["image_desk"], true);

        let (status, first) = rig.get("/api/image-desk/finals?limit=5").await;
        assert_eq!(status, 200, "{first}");
        assert_eq!(
            page(&first),
            (vec![14, 12, 11, 10], json!(10)),
            "13 is still being drawn; the page was full, so the next begins before 10"
        );
        assert_eq!(
            first["finals"][0],
            json!({
                "id": 14, "kind": "import", "width": 48, "height": 32, "model": null,
                "name": "harbor-14.png", "created_unix": 1_764_800_014,
                "small": "/api/image-desk/finals/14/small",
            })
        );
        assert_eq!(
            (
                &first["finals"][1]["kind"],
                &first["finals"][1]["model"],
                &first["finals"][1]["name"]
            ),
            (&json!("gacha"), &json!("anima-turbo"), &Value::Null)
        );
        let (_, second) = rig.get("/api/image-desk/finals?before=10&limit=5").await;
        assert_eq!(page(&second), (vec![9, 8, 7, 6, 5], json!(5)));
        let (_, last) = rig.get("/api/image-desk/finals?before=5&limit=5").await;
        assert_eq!(
            page(&last),
            (vec![4, 3, 2, 1], Value::Null),
            "the last page"
        );
        let (_, whole) = rig.get("/api/image-desk/finals?limit=500").await;
        assert_eq!(page(&whole).0.len(), 13, "every drawn picture, at most 100");
        let asked: Vec<Value> = rig
            .calls("image-desk")
            .iter()
            .map(|call| call["path"].clone())
            .collect();
        assert_eq!(
            asked,
            [
                "/api/finals?limit=5",
                "/api/finals?limit=5&before=10",
                "/api/finals?limit=5&before=5",
                "/api/finals?limit=100",
            ]
        );

        let small = rig
            .http
            .get(rig.url("/api/image-desk/finals/12/small"))
            .send()
            .await
            .unwrap();
        assert_eq!(small.status(), 200);
        assert_eq!(small.headers()["content-type"], "image/png");
        let bytes = small.bytes().await.unwrap();
        assert_eq!(
            image::load_from_memory(&bytes).unwrap().width(),
            12,
            "image-desk's small picture, as it is"
        );
        let (status, answer) = rig.get("/api/image-desk/finals/13/small").await;
        assert_eq!(
            (status, &answer["error"]),
            (404, &json!("image_desk_not_found"))
        );
    }

    #[tokio::test]
    async fn the_album_is_relayed_by_its_labels_a_page_at_a_time() {
        let rig = desk().await;
        let (status, labels) = rig.get("/api/image-desk/labels").await;
        assert_eq!(status, 200, "{labels}");
        assert_eq!(
            labels,
            json!({"labels": [
                {"id": 1, "name": "海", "reading": "うみ", "count": 2},
                {"id": 2, "name": "建物", "reading": "たてもの", "count": 1},
            ], "album": 3})
        );
        let ids = |album: &Value| {
            album["pictures"]
                .as_array()
                .unwrap()
                .iter()
                .map(|one| one["id"].as_u64().unwrap())
                .collect::<Vec<_>>()
        };
        let (status, whole) = rig.get("/api/image-desk/album").await;
        assert_eq!(status, 200, "{whole}");
        assert_eq!(
            (ids(&whole), &whole["total"], &whole["limit"]),
            (vec![12, 7, 5], &json!(3), &json!(50)),
            "the last put in first"
        );
        assert_eq!(
            whole["pictures"][1],
            json!({
                "id": 7, "kind": "edit", "width": 48, "height": 32, "model": "anima-turbo",
                "name": null, "created_unix": 1_764_800_007, "added_unix": 1_764_900_000,
                "small": "/api/image-desk/finals/7/small",
                "labels": [{"id": 1, "name": "海"}, {"id": 2, "name": "建物"}],
            })
        );
        let (_, both) = rig.get("/api/image-desk/album?labels=1,2").await;
        assert_eq!(ids(&both), [7], "every label asked for");
        let (_, sea) = rig
            .get("/api/image-desk/album?labels=1&offset=1&limit=1")
            .await;
        assert_eq!(
            (ids(&sea), &sea["total"], &sea["offset"]),
            (vec![7], &json!(2), &json!(1))
        );
        let (_, brought) = rig.get("/api/image-desk/album?kind=import").await;
        assert_eq!(ids(&brought), [5]);
        let asked: Vec<Value> = rig
            .calls("image-desk")
            .iter()
            .map(|call| call["path"].clone())
            .collect();
        assert_eq!(
            asked,
            [
                "/api/labels",
                "/api/album?offset=0&limit=50",
                "/api/album?offset=0&limit=50&labels=1,2",
                "/api/album?offset=1&limit=1&labels=1",
                "/api/album?offset=0&limit=50&kind=import",
            ]
        );
        for path in [
            "/api/image-desk/album?labels=sea",
            "/api/image-desk/album?kind=video",
        ] {
            let (status, answer) = rig.get(path).await;
            assert_eq!(
                (status, &answer["error"]),
                (400, &json!("invalid")),
                "{path}"
            );
        }

        // an image-desk of a version before the album: it says so, and the shelf goes on
        rig.set("image_desk_old", "");
        for path in ["/api/image-desk/labels", "/api/image-desk/album"] {
            let (status, answer) = rig.get(path).await;
            assert_eq!(
                (status, &answer["error"]),
                (502, &json!("image_desk_outdated")),
                "{path}"
            );
        }
        let (status, _) = rig.get("/api/image-desk/finals").await;
        assert_eq!(status, 200, "the shelf as ever");
    }

    /// Hands a picture in to image-desk's inbox through the desk, as the page does.
    async fn deposit(rig: &Rig, form: Form) -> (u16, Value) {
        let response = rig
            .http
            .post(rig.url("/api/image-desk/inbox"))
            .multipart(form)
            .send()
            .await
            .unwrap();
        let status = response.status().as_u16();
        (status, response.json().await.unwrap_or(Value::Null))
    }

    /// What the stand-in's inbox keeps, in the order it came, each with its picture.
    fn inbox(rig: &Rig) -> Vec<(Value, Vec<u8>)> {
        let Ok(kept) = std::fs::read(rig.path("inbox.json")) else {
            return Vec::new();
        };
        let kept: Vec<Value> = serde_json::from_slice(&kept).unwrap();
        kept.into_iter()
            .map(|item| {
                let picture =
                    std::fs::read(rig.path(&format!("inbox-{}.bin", item["id"]))).unwrap();
                (item, picture)
            })
            .collect()
    }

    /// The id of a still made of a picture brought in, as a keyframe is.
    async fn still(rig: &Rig) -> String {
        let made: Value = rig
            .http
            .post(rig.url("/api/jobs/keyframe"))
            .multipart(
                Form::new()
                    .text("label", "default")
                    .text("title", "灯台")
                    .part("picture", file(png(64, 36), "kf.png")),
            )
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        made["id"].as_str().unwrap().to_owned()
    }

    #[tokio::test]
    async fn frames_stills_and_assets_are_handed_in_to_the_inbox_telling_whence_and_who_sends() {
        let rig = desk().await;
        let asset = rig.add_asset(png(40, 30), "harbor.png", None).await;
        let asset = asset["id"].as_str().unwrap();
        let job = still(&rig).await;

        // a frame the page drew of a video, its still, and an asset
        let frame = png(48, 32);
        let (status, handed) = deposit(
            &rig,
            Form::new()
                .part("picture", file(frame.clone(), "frame-0077.png"))
                .text("note", "  空を夕焼けにして  ")
                .text("source_job", job.clone())
                .text("source_take", "1")
                .text("source_time", "3.2"),
        )
        .await;
        assert_eq!(status, 201, "{handed}");
        let sender = format!("video-desk 127.0.0.1:{}", rig.port);
        let of_frame = format!("ジョブ {job} のテイク 1、3.20 秒のコマ");
        assert_eq!(
            handed,
            json!({
                "id": 1, "sender": sender, "note": "空を夕焼けにして", "source": of_frame,
                "name": "frame-0077.png", "width": 48, "height": 32,
            })
        );
        for (picture, note) in [
            (format!("still:{job}/1"), "背景を消して"),
            (format!("asset:{asset}"), "倍の大きさに"),
        ] {
            let form = Form::new().text("picture", picture).text("note", note);
            assert_eq!(deposit(&rig, form).await.0, 201, "{note}");
        }
        let kept = inbox(&rig);
        let told: Vec<Value> = kept
            .iter()
            .map(|(item, _)| {
                json!([
                    item["sender"],
                    item["note"],
                    item["source"],
                    item["name"],
                    item["type"]
                ])
            })
            .collect();
        assert_eq!(
            told,
            [
                json!([
                    sender,
                    "空を夕焼けにして",
                    of_frame,
                    "frame-0077.png",
                    "image/png"
                ]),
                json!([
                    sender,
                    "背景を消して",
                    format!("ジョブ {job} のテイク 1 の静止画"),
                    format!("{job}.png"),
                    "image/png"
                ]),
                json!([
                    sender,
                    "倍の大きさに",
                    "素材「harbor.png」",
                    "harbor.png",
                    "image/png"
                ]),
            ]
        );
        let (_, kept_still) = rig.bytes(&format!("/api/jobs/{job}/still")).await;
        let (_, kept_asset) = rig.bytes(&format!("/api/assets/{asset}")).await;
        assert_eq!(
            [&kept[0].1, &kept[1].1, &kept[2].1],
            [&frame, &kept_still, &kept_asset],
            "each picture as it is kept"
        );
    }

    #[tokio::test]
    async fn what_will_not_do_and_what_image_desk_refuses_are_told_and_nothing_is_kept() {
        let rig = desk().await;
        let job = still(&rig).await;

        // what will not do is refused before image-desk is asked
        for (form, why) in [
            (
                Form::new().text("picture", format!("still:{job}")),
                "a note",
            ),
            (
                Form::new()
                    .text("picture", format!("still:{job}"))
                    .text("note", "あ".repeat(501)),
                "a note of 500 characters at most",
            ),
            (Form::new().text("note", "背景を消して"), "a picture"),
            (
                Form::new()
                    .part("picture", file(png(8, 8), "f.png"))
                    .text("note", "背景を消して")
                    .text("source_take", "1"),
                "the job of a take",
            ),
        ] {
            let (status, answer) = deposit(&rig, form).await;
            assert_eq!(
                (status, &answer["error"]),
                (400, &json!("invalid")),
                "{why}"
            );
        }
        let gone = Form::new()
            .text("picture", "asset:0000000000000000")
            .text("note", "背景を消して");
        let (status, answer) = deposit(&rig, gone).await;
        assert_eq!(
            (status, &answer["error"]),
            (400, &json!("picture_gone")),
            "{answer}"
        );
        assert!(
            rig.calls("image-desk").is_empty(),
            "image-desk is not asked"
        );

        // what image-desk refuses, an image-desk without an inbox, and one that fails, are told
        for (flag, error, message) in [
            (
                "image_desk_full",
                "image_desk_failed",
                Some("the inbox holds 100 pictures"),
            ),
            ("image_desk_old", "image_desk_outdated", None),
            ("image_desk_down", "image_desk_failed", Some("unavailable")),
        ] {
            rig.set(flag, "");
            let form = Form::new()
                .text("picture", format!("still:{job}"))
                .text("note", "背景を消して");
            let (status, answer) = deposit(&rig, form).await;
            rig.clear(flag);
            assert_eq!((status, &answer["error"]), (502, &json!(error)), "{flag}");
            if let Some(message) = message {
                assert_eq!(answer["message"], message, "{flag}");
            }
        }
        assert!(inbox(&rig).is_empty(), "nothing was kept");
    }

    #[tokio::test]
    async fn the_characters_are_relayed_with_their_pictures_in_order_and_their_roles() {
        let rig = desk().await;
        let (status, listed) = rig.get("/api/image-desk/characters").await;
        assert_eq!(status, 200, "{listed}");
        let characters = listed["characters"].as_array().unwrap();
        assert_eq!(
            characters
                .iter()
                .map(|one| (
                    one["name"].clone(),
                    one["pictures"].as_array().unwrap().len()
                ))
                .collect::<Vec<_>>(),
            [(json!("大きな束"), 11), (json!("灯台守"), 3)],
            "the last changed first, as image-desk lists them"
        );
        let keeper = &characters[1];
        assert_eq!(
            keeper,
            &json!({
                "id": 1, "name": "灯台守", "reading": "とうだいもり", "updated_unix": 1_764_800_000,
                "pictures": [
                    {"id": 5, "role": "正面", "width": 48, "height": 32, "small": "/api/image-desk/finals/5/small"},
                    {"id": 3, "role": "全身", "width": 48, "height": 32, "small": "/api/image-desk/finals/3/small"},
                    {"id": 7, "role": "", "width": 48, "height": 32, "small": "/api/image-desk/finals/7/small"},
                ],
            })
        );
        let (status, one) = rig.get("/api/image-desk/characters/1").await;
        assert_eq!((status, &one), (200, keeper));
        let (status, answer) = rig.get("/api/image-desk/characters/9").await;
        assert_eq!(
            (status, &answer["error"]),
            (404, &json!("image_desk_not_found"))
        );
    }

    #[tokio::test]
    async fn pictures_taken_from_image_desk_are_kept_once_as_assets_in_their_order() {
        let rig = desk().await;
        let harbor = rig.label("港").await;
        let (status, taken) = import(&rig, json!({"pictures": [5, 3, 7], "label": harbor})).await;
        assert_eq!(status, 201, "{taken}");
        let assets = taken["assets"].as_array().unwrap();
        assert_eq!(
            assets
                .iter()
                .map(|one| one["name"].clone())
                .collect::<Vec<_>>(),
            ["image-desk-5.png", "image-desk-3.png", "image-desk-7.png"],
            "in the order asked for"
        );
        for (asset, n) in assets.iter().zip([5, 3, 7]) {
            let id = asset["id"].as_str().unwrap();
            assert_eq!(id, video_desk::assets::id_of(&whole(&rig, n).await));
            assert_eq!(asset["labels"], json!([harbor]));
            let kept = rig
                .http
                .get(rig.url(&format!("/api/assets/{id}")))
                .send()
                .await
                .unwrap();
            assert_eq!(
                kept.bytes().await.unwrap().to_vec(),
                whole(&rig, n).await,
                "a copy of image-desk's PNG"
            );
        }
        let three = assets[1]["id"].clone();

        // the same picture again, under another label: the same asset
        let (status, again) = import(&rig, json!({"pictures": [3], "label": "default"})).await;
        assert_eq!(status, 201, "{again}");
        assert_eq!(again["assets"][0]["id"], three);
        assert_eq!(again["assets"][0]["labels"], json!([harbor, "default"]));
        let (_, library) = rig.get("/api/assets").await;
        assert_eq!(library["assets"].as_array().unwrap().len(), 3, "{library}");

        // it is an asset as any other: an order names it, and keeps its own copy
        let order =
            words("灯台の上を飛ぶ鳥").text("ref", format!("asset:{}", three.as_str().unwrap()));
        let job = rig.ordered(order).await;
        rig.reaches(&job, "done").await;

        let refused = [
            (json!({"pictures": []}), 400, "invalid"),
            (
                json!({"pictures": (1..=17).collect::<Vec<_>>()}),
                400,
                "invalid",
            ),
            (json!({"pictures": [0]}), 400, "invalid"),
            (
                json!({"pictures": [5], "label": "nowhere"}),
                400,
                "no_such_label",
            ),
            (json!({"pictures": [13]}), 404, "image_desk_not_found"),
        ];
        for (body, status, error) in refused {
            let answer = import(&rig, body.clone()).await;
            assert_eq!(
                (answer.0, &answer.1["error"]),
                (status, &json!(error)),
                "{body}"
            );
        }
        let (_, library) = rig.get("/api/assets").await;
        assert_eq!(
            library["assets"].as_array().unwrap().len(),
            3,
            "nothing more kept"
        );
    }

    #[tokio::test]
    async fn an_image_desk_that_cannot_be_used_is_told_and_the_rest_goes_on() {
        let mut rig = desk().await;
        rig.set("image_desk_down", "");
        let (status, answer) = rig.get("/api/image-desk/finals").await;
        assert_eq!(
            (status, &answer["error"], &answer["message"]),
            (502, &json!("image_desk_failed"), &json!("unavailable")),
            "what image-desk said"
        );
        let (status, answer) = import(&rig, json!({"pictures": [5]})).await;
        assert_eq!(
            (status, &answer["error"]),
            (502, &json!("image_desk_failed"))
        );
        rig.clear("image_desk_down");

        rig.set("image_desk_odd", "");
        for path in ["/api/image-desk/finals", "/api/image-desk/characters"] {
            let (status, answer) = rig.get(path).await;
            assert_eq!(
                (status, &answer["error"]),
                (502, &json!("image_desk_odd")),
                "{path}"
            );
        }
        rig.clear("image_desk_odd");

        // image-desk stopped: nothing listens where the settings say it is
        rig.stop_server();
        let settings = std::fs::read_to_string(rig.path("desk.yaml")).unwrap();
        let stopped = settings.replace(
            &format!("127.0.0.1:{}\n", rig.image_desk),
            &format!("127.0.0.1:{}\n", free_port()),
        );
        std::fs::write(rig.path("desk.yaml"), stopped).unwrap();
        rig.start_server().await;
        for path in ["/api/image-desk/finals", "/api/image-desk/characters"] {
            let (status, answer) = rig.get(path).await;
            assert_eq!(
                (status, &answer["error"]),
                (502, &json!("image_desk_unreachable")),
                "{path}"
            );
        }
        let (status, answer) = import(&rig, json!({"pictures": [5]})).await;
        assert_eq!(
            (status, &answer["error"]),
            (502, &json!("image_desk_unreachable"))
        );

        // the rest goes on
        let (status, library) = rig.get("/api/assets").await;
        assert_eq!(
            (status, library["assets"].as_array().unwrap().len()),
            (200, 0)
        );
        let job = rig.ordered(words("港に入る船")).await;
        rig.reaches(&job, "done").await;
    }
}

#[tokio::test]
async fn server_refuses_unknown_hosts_and_cross_site_mutations() {
    let rig = Rig::new().await;
    let client = reqwest::Client::new();
    let own = format!("127.0.0.1:{}", rig.port);
    let rebound = format!("rebind.attacker.example:{}", rig.port);

    // Allowed host passes and sets framing headers
    let ok = client
        .get(rig.url("/api/info"))
        .header("host", &own)
        .send()
        .await
        .expect("allowed host answers");
    assert_eq!(ok.status().as_u16(), 200, "allowed host returns 200");
    assert_eq!(
        ok.headers()
            .get("x-frame-options")
            .and_then(|v| v.to_str().ok()),
        Some("DENY"),
        "sets X-Frame-Options"
    );

    // DNS rebinding Host refused on API and MCP
    for (method, path) in [
        (reqwest::Method::GET, "/api/info"),
        (reqwest::Method::POST, "/mcp"),
    ] {
        let res = client
            .request(method, rig.url(path))
            .header("host", &rebound)
            .send()
            .await
            .expect("rebind host answers");
        assert_eq!(res.status().as_u16(), 403, "refused unknown host on {path}");
        let body = res.text().await.expect("error body");
        assert!(
            body.contains("hosts"),
            "refusal mentions hosts setting: {body}"
        );
    }

    // /healthz answers any host
    let hz = client
        .get(rig.url("/healthz"))
        .header("host", &rebound)
        .send()
        .await
        .expect("healthz answers");
    assert_eq!(hz.status().as_u16(), 200, "healthz answers any host");

    // Cross-site mutation refused; same-origin and program (no Origin) pass
    let evil = client
        .post(rig.url("/api/jobs/nonexistent/cancel"))
        .header("host", &own)
        .header("origin", "http://evil.example")
        .header("sec-fetch-site", "cross-site")
        .send()
        .await
        .expect("cross-site cancel answers");
    assert_eq!(evil.status().as_u16(), 403, "cross-site POST refused");

    let same = client
        .delete(rig.url("/api/hold"))
        .header("host", &own)
        .header("origin", format!("http://{own}"))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .expect("same-origin delete hold answers");
    assert_eq!(same.status().as_u16(), 200, "same-origin DELETE allowed");

    let prog = client
        .delete(rig.url("/api/hold"))
        .send()
        .await
        .expect("program delete hold answers");
    assert_eq!(
        prog.status().as_u16(),
        200,
        "server/CLI request without Origin allowed"
    );
}

fn make_sample_mp4(path: &std::path::Path) -> Vec<u8> {
    let status = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=320x180:r=30:d=1",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(path)
        .status()
        .expect("ffmpeg generates sample clip");
    assert!(status.success(), "ffmpeg sample mp4 succeeded");
    std::fs::read(path).expect("read sample mp4")
}

async fn upload_sample_catalog_video(rig: &Rig, client: &reqwest::Client) -> Value {
    let mp4_bytes = make_sample_mp4(&rig.path("input_30fps.mp4"));
    let upload = Form::new()
        .part(
            "file",
            Part::bytes(mp4_bytes)
                .file_name("turn_around.mp4")
                .mime_str("video/mp4")
                .expect("mime"),
        )
        .text("role", "reference")
        .text("category", "dance")
        .text("tags", "ターン, 全身")
        .text("note", "全身画角推奨");
    let resp = client
        .post(rig.url("/api/catalog/videos"))
        .multipart(upload)
        .send()
        .await
        .expect("upload catalog video");
    assert_eq!(resp.status().as_u16(), 201, "catalog video created");
    resp.json().await.expect("catalog json")
}

#[tokio::test]
async fn catalog_videos_and_asset_tags_filter_patch_and_delete() {
    let rig = Rig::new().await;
    let client = reqwest::Client::new();
    let created = upload_sample_catalog_video(&rig, &client).await;
    let cid = created["id"].as_str().expect("catalog id").to_owned();
    assert_eq!(created["role"], "reference", "role saved");
    assert_eq!(created["category"], "dance", "category saved");
    assert_eq!(created["frame_count"], 24, "normalized from 30fps to 24fps");
    assert_eq!(created["tags"], json!(["ターン", "全身"]), "tags saved");

    let thumb = client
        .get(rig.url(&format!("/api/catalog/videos/{cid}/thumb")))
        .send()
        .await
        .expect("thumb");
    assert_eq!(thumb.status().as_u16(), 200, "thumb served");
    let media = client
        .get(rig.url(&format!("/api/catalog/videos/{cid}")))
        .send()
        .await
        .expect("video media");
    assert_eq!(media.status().as_u16(), 200, "catalog mp4 served");

    let (code, listed) = rig
        .get("/api/catalog/videos?category=dance&tag=ターン")
        .await;
    assert_eq!(code, 200, "filtered catalog list");
    assert_eq!(
        listed["videos"].as_array().expect("videos").len(),
        1,
        "one matching catalog video"
    );

    let patched: Value = client
        .patch(rig.url(&format!("/api/catalog/videos/{cid}")))
        .json(&json!({"name": "360度ターン", "tags": ["ターン", "360度"]}))
        .send()
        .await
        .expect("patch catalog video")
        .json()
        .await
        .expect("patched json");
    assert_eq!(patched["name"], "360度ターン", "name updated");

    let img_form = Form::new().part(
        "file",
        Part::bytes(png(64, 64))
            .file_name("hero.png")
            .mime_str("image/png")
            .expect("png mime"),
    );
    let asset: Value = client
        .post(rig.url("/api/assets"))
        .multipart(img_form)
        .send()
        .await
        .expect("upload asset")
        .json()
        .await
        .expect("asset json");
    let aid = asset["id"].as_str().expect("asset id");
    let asset_patch = client
        .patch(rig.url(&format!("/api/assets/{aid}")))
        .json(&json!({"category": "pose", "tags": ["立ち姿", "正面"]}))
        .send()
        .await
        .expect("patch asset");
    assert_eq!(asset_patch.status().as_u16(), 200, "asset patch ok");
    let (code, filtered_assets) = rig.get("/api/assets?category=pose&tag=立ち姿").await;
    assert_eq!(code, 200, "filtered assets");
    assert_eq!(
        filtered_assets["assets"].as_array().expect("assets").len(),
        1,
        "one matching asset"
    );

    let del = client
        .delete(rig.url(&format!("/api/catalog/videos/{cid}")))
        .send()
        .await
        .expect("delete catalog video");
    assert_eq!(del.status().as_u16(), 204, "catalog video deleted");
    let (code, after_del) = rig.get("/api/catalog/videos").await;
    assert_eq!(code, 200, "empty catalog list");
    assert!(
        after_del["videos"].as_array().expect("videos").is_empty(),
        "catalog empty after delete"
    );
}

#[tokio::test]
async fn catalog_videos_and_native_ref_videos_work_end_to_end() {
    let rig = Rig::new().await;
    let client = reqwest::Client::new();
    let created = upload_sample_catalog_video(&rig, &client).await;
    let cid = created["id"].as_str().expect("catalog id").to_owned();

    let order = Form::new()
        .text(
            "instruction",
            "<Video 1> の動きに合わせてキャラクターが回転する",
        )
        .text("raw", "true")
        .text("seconds", "3")
        .text("ref_video", format!("catalog:{cid}"));
    let job = rig.ordered(order).await;
    rig.reaches(&job, "done").await;

    let (code, jobs_list) = rig.get("/api/jobs").await;
    assert_eq!(code, 200, "jobs list");
    let card = jobs_list["jobs"]
        .as_array()
        .expect("jobs array")
        .iter()
        .find(|j| j["id"] == job)
        .expect("our job");
    assert_eq!(
        card["ref_videos"].as_array().expect("ref_videos").len(),
        1,
        "job records one ref_video"
    );
    assert_eq!(
        card["ref_videos"][0]["catalog_id"],
        json!(cid),
        "job links back to catalog id"
    );
    let job_rv = client
        .get(rig.url(&format!("/api/jobs/{job}/ref-videos/1")))
        .send()
        .await
        .expect("job ref video");
    assert_eq!(job_rv.status().as_u16(), 200, "job ref video served");

    let graph = rig.graph();
    assert_eq!(
        graph["133"]["class_type"], "MiniMaxH3ReferenceToVideo",
        "ComfyUI got MiniMaxH3ReferenceToVideo"
    );
    assert_eq!(
        graph["load_refvid1"]["class_type"], "LoadVideo",
        "LoadVideo node present"
    );
    assert_eq!(
        graph["comp_refvid1"]["class_type"], "GetVideoComponents",
        "GetVideoComponents node present"
    );
    assert_eq!(
        graph["133"]["inputs"]["ref_videos.ref_video_0"],
        json!(["comp_refvid1", 0]),
        "ref_video_0 wired to GetVideoComponents frames"
    );
}
