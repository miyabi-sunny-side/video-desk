//! The real binary against stand-ins for ComfyUI, gpu-switch, the LLM and the depot.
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
struct Setup {
    /// Whether it is told about gpu-switch.
    switch: bool,
    /// Whether it is told about the depot.
    depot: bool,
    ffmpeg: Ffmpeg,
    offer: Offer,
    /// How long ComfyUI may not move on with a take before it is started anew; the default of
    /// the settings when `None`.
    stall: Option<u32>,
    /// Whether the `SeedVR2` video upscaler is configured.
    upscale: bool,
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
            switch: true,
            depot: true,
            ffmpeg: Ffmpeg::Real,
            offer: Offer::One,
            stall: None,
            upscale: false,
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

    /// `switch`: whether the desk is told about gpu-switch.
    async fn with(switch: bool) -> Self {
        Self::set_up(Setup {
            switch,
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
        let gpu = if setup.switch {
            let stall = setup
                .stall
                .map(|seconds| format!("  stall_seconds: {seconds}\n"))
                .unwrap_or_default();
            format!(
                "gpu:\n  switch: http://127.0.0.1:{}\n  tenant: video\n{stall}",
                rig.switch
            )
        } else {
            String::new()
        };
        let depot = if setup.depot {
            format!("depot: http://127.0.0.1:{}\n", rig.depot)
        } else {
            String::new()
        };
        let upscale = if setup.upscale || setup.offer == Offer::All {
            "upscale:\n  unet: seedvr2_7b_int8_convrot.safetensors\n  draft_unet: seedvr2_3b_int8_convrot.safetensors\n  vae: seedvr2_ema_vae_fp16.safetensors\n"
        } else {
            ""
        };
        let yaml = format!(
            "comfyui: http://127.0.0.1:{comfy}\noutput_dir: {output}\n{gpu}llm:\n  url: http://127.0.0.1:{llm}/v1\n{depot}model:\n  text_encoder: te.safetensors\n  video_vae: vae.safetensors\n  audio_vae: audio.safetensors\n{video}{stills}{upscale}",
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
            output = rig.path("output").display(),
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
    async fn label(&self, name: &str, r18: bool) -> String {
        let (status, label) = self
            .send(
                reqwest::Method::POST,
                "/api/labels",
                json!({"name": name, "r18": r18}),
            )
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

    /// Writes the videos of a label to the depot and answers with the one file that lies
    /// there then: its length in seconds, and its pictures.
    async fn written(&self, label: &str) -> (f64, Vec<Vec<u8>>) {
        let (status, started) = self.export(label).await;
        assert_eq!(status, 202, "{started}");
        let done = self.exported(label, "done").await;
        assert_eq!(done["failure"], Value::Null, "{done}");
        let sent = self.sent();
        assert_eq!(sent.len(), 1, "{sent:?}");
        let (seconds, width, height) = probed(&sent[0]);
        let size = |n: u64| u32::try_from(n).unwrap();
        (
            seconds,
            video::pictures(&sent[0], size(width), size(height)),
        )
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

    /// The files ComfyUI's output directory holds for the desk, in the directories it has
    /// ComfyUI save in: those of the labels that are not R18, of the R18 labels, and of the
    /// versions before 0.1.70.
    fn saved(&self) -> Vec<String> {
        ["tmp", "tmp-r18", "video/desk"]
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

    /// Waits until the desk has told gpu-switch that `count` takes are done: it tells it once
    /// it has taken out of ComfyUI what the take left there (the history entry, the pictures
    /// of an R18 label's job).
    async fn said_done(&self, count: usize) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.posts("gpu-switch", "/api/done").len() < count {
            assert!(
                Instant::now() < deadline,
                "gpu-switch was not told {count} takes are done: {:?}",
                self.calls("gpu-switch")
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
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

    /// Asks for the videos of a label to be joined and written to the depot.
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

    /// What the stand-in for the depot was asked to change, in the order it was asked:
    /// the path of each request, with its query.
    fn puts(&self) -> Vec<String> {
        self.calls("depot")
            .into_iter()
            .filter(|call| call["method"] == "PUT")
            .map(|call| call["path"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The files the stand-in for the depot holds under the source `video-desk`.
    fn sent(&self) -> Vec<PathBuf> {
        fn walk(dir: &std::path::Path, found: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(dir).into_iter().flatten() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, found);
                } else {
                    found.push(path);
                }
            }
        }
        let mut found = Vec::new();
        walk(&self.path("depot_store/video-desk"), &mut found);
        found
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

    /// The labels of the stand-in for the depot, by name: whether each is R18.
    async fn depot_labels(&self) -> Value {
        let url = format!("http://127.0.0.1:{}/api/labels", self.depot);
        let list: Value = self
            .http
            .get(url)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        list["labels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|label| {
                (
                    label["name"].as_str().unwrap().to_owned(),
                    label["r18"].clone(),
                )
            })
            .collect::<serde_json::Map<_, _>>()
            .into()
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

/// The stem of the take a prefix the desk had ComfyUI save under names: under a label that is
/// not R18, or under an R18 label.
fn saved_stem(prefix: &str) -> Option<&str> {
    (prefix.strip_prefix("tmp/")).or_else(|| prefix.strip_prefix("tmp-r18/"))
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
            "how", "seconds", "back"
        ]),
        "the order the LLM writes its answer in: the user's own words before their translation"
    );
    assert_eq!(
        job["prompt"],
        "A video of: 猫が振り向く\n\
         \n\
         Timeline:\n\
         - [0s-2s] It begins. Slowly.\n\
         - [2s-5s] It happens.\n\
         \n\
         Style & Constraints:\n\
         - Camera: A static camera.\n\
         - Consistency: Everything else.\n\
         - Audio: A soft thud. No speech.\n\
         \n\
         non_diegetic_music: N/A",
        "put together from the LLM's parts, with background music ruled out"
    );
    assert_eq!(
        job["gist"], "「猫が振り向く」の動画です。",
        "the steps said back"
    );

    let graph = rig.graph();
    assert_eq!(graph["133"]["class_type"], "MiniMaxH3ImageToVideo");
    assert_eq!(graph["133"]["inputs"]["prompt"], job["prompt"]);
    assert_eq!(graph["133"]["inputs"]["length"], 124);
    assert_eq!(graph["131"]["inputs"]["noise_seed"], job["seed"]);
    assert_eq!(
        graph["92"]["inputs"]["filename_prefix"],
        format!("tmp/{id}")
    );

    assert_eq!(job["video"], format!("tmp/{id}_00001_.mp4"));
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
        prompt.contains("- [0s-0.4s] It begins. Slowly.\n- [0.4s-1s] It happens.\n"),
        "the steps share the one second: {prompt}"
    );
    assert_eq!(rig.graph()["133"]["inputs"]["length"], 22);
}

#[tokio::test]
async fn a_borrowed_gpu_is_given_back_when_the_queue_is_empty() {
    let rig = Rig::new().await;
    rig.set("hold", "");
    let first = rig.ordered(words("一本目")).await;
    let second = rig.ordered(words("二本目")).await;
    rig.reaches(&first, "generating").await;
    // its prompt is written while the first is made
    rig.reaches(&second, "queued").await;
    assert_eq!(
        rig.job(&first).await["phase"],
        "generating",
        "one at a time"
    );
    assert_eq!(
        rig.posts("gpu-switch", "/api/switch"),
        [json!({"to": "video", "lease": true})]
    );
    rig.clear("hold");
    rig.reaches(&second, "done").await;
    assert_eq!(rig.job(&first).await["phase"], "done");
    let released = rig.posted("gpu-switch", "/api/release").await;
    assert_eq!(released, [json!({"tenant": "video"})], "once, at the end");
    assert_eq!(
        rig.posts("gpu-switch", "/api/switch").len(),
        2,
        "asked for each job"
    );
    assert!(!rig.path("owner").exists(), "nobody owns the GPU");
}

#[tokio::test]
async fn a_gpu_that_was_already_ours_is_left_alone() {
    let rig = Rig::new().await;
    rig.set("owner", "video");
    let id = rig.ordered(words("猫")).await;
    rig.reaches(&id, "done").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        rig.posts("gpu-switch", "/api/release").is_empty(),
        "someone uses ComfyUI by hand"
    );
    assert_eq!(std::fs::read_to_string(rig.path("owner")).unwrap(), "video");
}

#[tokio::test]
async fn the_gpu_is_waited_for_while_someone_else_is_busy() {
    let rig = Rig::new().await;
    rig.set("gpu_busy", "");
    let id = rig.ordered(words("猫")).await;
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let job = rig.job(&id).await;
        if job["waiting_for"] == json!(["Render"]) {
            assert_eq!(job["phase"], "waiting");
            break;
        }
        assert!(Instant::now() < deadline, "never said who is busy: {job}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(rig.posts("comfyui", "/prompt").is_empty(), "nothing queued");
    rig.clear("gpu_busy");
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job["waiting_for"], json!([]));
    // it asked for the GPU again after its wait, which the tempo shortens
    assert!(
        job["took"]["waiting"].as_f64().unwrap() > 1.0 / f64::from(tempo()),
        "{job}"
    );
}

#[tokio::test]
async fn without_a_switch_comfyui_is_used_directly() {
    let rig = Rig::with(false).await;
    let id = rig.ordered(words("猫")).await;
    rig.reaches(&id, "done").await;
    assert!(rig.calls("gpu-switch").is_empty(), "never asked");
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
    assert_eq!(
        job["pictures"],
        json!({
            "first": {"file": "first.png", "width": 64, "height": 36, "name": "a.png"},
            "last": {"file": "last.png", "width": 64, "height": 36, "name": "b.png"},
            "base": null,
            "refs": [{"file": "ref1.png", "width": 80, "height": 40, "name": "sheet.png"}],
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
    assert!(
        job["prompt"]
            .as_str()
            .unwrap()
            .starts_with("The thing 1 looks as shown in <Picture 1>.\n\n"),
        "the tag the LLM forgot is added, by what it said the picture shows: {}",
        job["prompt"]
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
    assert_eq!(job["gist"], Value::Null);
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
    assert_eq!(done["gist"], Value::Null, "nothing was said back");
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
        done["prompt"].as_str().unwrap().contains("Timeline:"),
        "{done}"
    );
}

#[tokio::test]
async fn a_prompt_that_comes_with_an_order_under_an_r18_label_stays_in_the_zone() {
    let rig = Rig::new().await;
    let zone = rig.label("別室", true).await;
    let prompt = "A lighthouse keeper climbs the stairs with a lantern.";
    let id = rig
        .ordered(
            words("灯台守がランタンを持って階段を上る")
                .text("prompt", prompt)
                .text("label", zone.clone()),
        )
        .await;
    rig.reaches(&id, "done").await;
    assert_eq!(rig.listed(Some(&zone)).await, std::slice::from_ref(&id));
    assert!(
        rig.listed(None).await.is_empty(),
        "not in the list that names no label"
    );
    let state = rig.path("state");
    for text in [id.as_str(), prompt, "灯台守"] {
        assert_eq!(
            naming(&state, text),
            Vec::<PathBuf>::new(),
            "{text}: nothing of the job outside the zone"
        );
    }
    // the log names the job by its id, and says nothing of what it holds
    let log = std::fs::read_to_string(rig.path("server.log")).unwrap();
    for text in [prompt, "灯台守"] {
        assert!(!log.contains(text), "{text}: not in the log");
    }
    assert!(
        state.join(format!("r18/jobs/{id}/job.json")).is_file(),
        "the record is in the zone"
    );
}

#[tokio::test]
async fn a_picture_can_be_picked_from_the_depot() {
    let rig = Rig::new().await;
    std::fs::create_dir_all(rig.path("depot/comfyui/sub dir")).unwrap();
    std::fs::write(rig.path("depot/comfyui/sub dir/絵.png"), png(48, 32)).unwrap();
    rig.set(
        "depot.json",
        &json!({"items": [
            {"kind": "image", "source": "comfyui", "path": "sub dir/絵.png", "modified_ms": 2, "trashed_ms": null, "title": null, "labels": [], "width": 48, "height": 32},
            {"kind": "video", "source": "comfyui", "path": "a.mp4", "modified_ms": 3, "trashed_ms": null},
        ]})
        .to_string(),
    );
    let list: Value = rig
        .http
        .get(rig.url("/api/depot/pictures"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list["pictures"].as_array().unwrap().len(), 1, "{list}");
    assert_eq!(list["pictures"][0]["path"], "sub dir/絵.png");
    let thumb = rig
        .http
        .get(rig.url("/api/depot/thumb/comfyui/sub%20dir/%E7%B5%B5.png"))
        .send()
        .await
        .unwrap();
    assert_eq!(thumb.status(), 200);

    let id = rig
        .ordered(words("猫").text("first", "depot:comfyui/sub dir/絵.png"))
        .await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(
        job["pictures"]["first"],
        json!({"file": "first.png", "width": 48, "height": 32, "name": "絵.png",
               "depot": "comfyui/sub dir/絵.png"}),
        "named after the item it came from"
    );
    let (status, refused) = rig
        .order(words("猫").text("last", "depot:comfyui/missing.png"))
        .await;
    assert_eq!(status, 400);
    assert_eq!(refused["error"], "picture_gone");
    assert_eq!(refused["slot"], "last");
}

#[tokio::test]
async fn a_picture_that_is_gone_or_that_the_depot_does_not_give_is_told_apart_with_its_slot() {
    let rig = Rig::stills().await;
    std::fs::create_dir_all(rig.path("depot/threejs")).unwrap();
    std::fs::write(rig.path("depot/threejs/office.png"), png(48, 32)).unwrap();
    let refused = |form: Form| async {
        let (status, said) = rig.order(form).await;
        (status, said["error"].clone(), said["slot"].clone())
    };
    let gone = |slot: &str| (400, json!("picture_gone"), json!(slot));

    // an item the depot no longer has, and a depot that fails to give one
    assert_eq!(
        refused(words("猫").text("ref", "depot:threejs/missing.png")).await,
        gone("ref1")
    );
    rig.set("depot_files_down", "");
    assert_eq!(
        refused(words("猫").text("ref", "depot:threejs/office.png")).await,
        (502, json!("depot_unavailable"), json!("ref1"))
    );
    rig.clear("depot_files_down");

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
    let said = "「猫がゆっくり振り向いて、一度だけ鳴く」の動画です。";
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
    assert_eq!(job["gist"], said, "nothing is missing in the end");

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
    assert!(
        rig.calls("gpu-switch").is_empty(),
        "the GPU was not asked for"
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
    rig.posted("gpu-switch", "/api/release").await;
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
    rig.posted("gpu-switch", "/api/release").await;
    assert_eq!(cancel("nope").await.unwrap().status(), 404);
}

#[tokio::test]
async fn deleting_a_job_removes_its_pictures_and_its_video() {
    let rig = Rig::new().await;
    let id = rig
        .ordered(words("猫").part("first", file(png(8, 8), "a.png")))
        .await;
    rig.reaches(&id, "done").await;
    let video = rig.path(&format!("output/tmp/{id}_00001_.mp4"));
    let kept = rig.path(&format!("state/jobs/{id}"));
    assert!(video.is_file() && kept.join("first.png").is_file(), "kept");

    let deleted = rig
        .http
        .delete(rig.url(&format!("/api/jobs/{id}")))
        .send()
        .await
        .unwrap();
    assert_eq!(deleted.status(), 204);
    assert!(!video.exists() && !kept.exists(), "gone");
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
            "max_refs": 9, "fps": 24,
            "depot": true, "ffmpeg": true, "upscale": false,
            "upscale_presets": [], "default_rough_upscale": null, "default_cut_upscale": null,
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
            "model-a.safetensors",
            "model-a.safetensors",
            "free",
            "model-b.safetensors",
            "model-b.safetensors",
            "free",
            "model-a.safetensors",
        ],
        "nothing is asked of a ComfyUI the switch has just started, nor between two jobs with one model"
    );
    let asked = rig.posts("comfyui", "/free");
    assert_eq!(asked.len(), 2, "once for each swap: {asked:?}");
    assert_eq!(
        asked[0],
        json!({"unload_models": true, "free_memory": true})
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
    rig.posted("comfyui", "/free").await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let job = rig.job(&second).await;
    assert_eq!(job["phase"], "waiting");
    assert_eq!(job["took"]["swapping"], 0.0, "it says that it swaps");
    assert_eq!(job["waiting_for"], json!([]), "nobody else is waited for");
    assert_eq!(rig.swaps(), ["model-a.safetensors", "free"]);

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
        ["model-a.safetensors", "free", "model-b.safetensors"]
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
    // the GPU is the tenant's already: someone may have used ComfyUI, with any model
    let mut rig = Rig::two().await;
    rig.set("owner", "video");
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
async fn a_gpu_that_was_given_back_and_is_found_taken_is_not_trusted() {
    let rig = Rig::two().await;
    let id = rig.ordered(with_model("一本目", "本体 A")).await;
    rig.reaches(&id, "done").await;
    rig.posted("gpu-switch", "/api/release").await;
    // handed over anew, ComfyUI holds nothing
    let id = rig.ordered(with_model("二本目", "本体 B")).await;
    rig.reaches(&id, "done").await;
    assert_eq!(rig.swaps(), ["model-a.safetensors", "model-b.safetensors"]);
    let deadline = Instant::now() + Duration::from_secs(30);
    while rig.posts("gpu-switch", "/api/release").len() < 2 {
        assert!(Instant::now() < deadline, "the GPU was not given back");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // someone took the GPU for the tenant in the meantime
    rig.set("owner", "video");
    let id = rig.ordered(with_model("三本目", "本体 B")).await;
    rig.reaches(&id, "done").await;
    assert_eq!(
        rig.swaps(),
        [
            "model-a.safetensors",
            "model-b.safetensors",
            "free",
            "model-b.safetensors"
        ]
    );
    assert_eq!(rig.most_held(), "1", "the switch stops ComfyUI in between");
}

#[tokio::test]
async fn a_gpu_the_switch_keeps_for_the_tenant_keeps_the_model_the_desk_sent() {
    let rig = Rig::two().await;
    rig.set("release_keeps", "");
    rig.set("hold", "");
    let id = rig.ordered(with_model("一本目", "本体 A")).await;
    rig.reaches(&id, "generating").await;
    // the queue is held: the desk gives the GPU back once the take is made, and is idle
    let (status, held) = rig
        .send(
            reqwest::Method::PUT,
            "/api/hold",
            json!({"by": "render", "reason": "確認"}),
        )
        .await;
    assert_eq!(status, 200, "{held}");
    rig.clear("hold");
    rig.reaches(&id, "done").await;
    let (_, standing) = rig.get("/api/hold?wait=20").await;
    assert_eq!(standing["idle"], true, "{standing}");
    nothing_to_give_back(&rig).await;
    assert_eq!(rig.posts("gpu-switch", "/api/release").len(), 1);
    assert_eq!(
        std::fs::read_to_string(rig.path("owner")).unwrap(),
        "video",
        "the switch kept the tenant the owner"
    );
    let (status, _) = rig
        .send(reqwest::Method::DELETE, "/api/hold", Value::Null)
        .await;
    assert_eq!(status, 200);

    let id = rig.ordered(with_model("二本目", "本体 A")).await;
    rig.reaches(&id, "done").await;
    assert_eq!(
        rig.swaps(),
        ["model-a.safetensors", "model-a.safetensors"],
        "ComfyUI still holds the model the desk sent"
    );
    let id = rig.ordered(with_model("三本目", "本体 B")).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(
        rig.swaps(),
        [
            "model-a.safetensors",
            "model-a.safetensors",
            "free",
            "model-b.safetensors"
        ],
        "another model is swapped in as before"
    );
    assert!(
        job["took"]["swapping"].as_f64().is_some_and(|s| s > 0.0),
        "known to be a swap: {job}"
    );
    assert_eq!(rig.most_held(), "1");
}

#[tokio::test]
async fn a_gpu_another_program_took_for_the_tenant_while_the_desk_waited_is_not_trusted() {
    let rig = Rig::two().await;
    rig.set("gpu_busy", "");
    let id = rig.ordered(with_model("猫が振り向く", "本体 B")).await;
    rig.reaches(&id, "waiting").await;
    rig.posted("gpu-switch", "/api/switch").await;
    // the other tenant ends; a script of this tenant gets the GPU first and makes a video
    rig.set("owner", "video");
    rig.elsewhere("model-a.safetensors").await;
    rig.clear("gpu_busy");
    let job = rig.reaches(&id, "done").await;
    assert_eq!(
        rig.swaps(),
        ["model-a.safetensors", "free", "model-b.safetensors"],
        "the tenant had the GPU when it was granted: ComfyUI may hold anything"
    );
    assert_eq!(rig.most_held(), "1");
    assert_eq!(
        job["took"]["swapping"],
        Value::Null,
        "the desk did not know of it"
    );
}

#[tokio::test]
async fn a_comfyui_that_did_not_hear_is_asked_again() {
    let rig = Rig::two().await;
    rig.set("owner", "video");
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
async fn a_gpu_that_could_not_be_given_back_keeps_its_model() {
    let rig = Rig::two().await;
    rig.set("hold", "");
    rig.set("release_busy", "");
    let stopped = rig.ordered(with_model("一本目", "本体 A")).await;
    rig.reaches(&stopped, "generating").await;
    rig.posted("comfyui", "/prompt").await;
    let cancel = rig.url(&format!("/api/jobs/{stopped}/cancel"));
    assert_eq!(rig.http.post(cancel).send().await.unwrap().status(), 200);
    rig.reaches(&stopped, "cancelled").await;
    // the switch refuses: the stopped prompt is still leaving ComfyUI's queue
    rig.posted("gpu-switch", "/api/release").await;
    rig.clear("hold");
    let id = rig.ordered(with_model("二本目", "本体 A")).await;
    rig.reaches(&id, "done").await;
    assert_eq!(
        rig.swaps(),
        ["model-a.safetensors", "model-a.safetensors"],
        "ComfyUI went on with the model the desk gave it"
    );
}

/// Orders one job and stops it while ComfyUI makes it, with the switch refusing to take the
/// GPU back, as the real one does while the stopped prompt is still leaving ComfyUI's queue:
/// it refuses for as long as `release_busy` is there.
async fn stopped_while_refused(rig: &Rig) {
    rig.set("hold", "");
    rig.set("release_busy", "");
    let id = rig.ordered(words("猫が振り向く")).await;
    rig.reaches(&id, "generating").await;
    rig.posted("comfyui", "/prompt").await;
    let cancel = rig.url(&format!("/api/jobs/{id}/cancel"));
    let stopped = rig.http.post(cancel).send().await.unwrap();
    assert_eq!(stopped.status(), 200, "stopped");
    rig.reaches(&id, "cancelled").await;
    rig.clear("hold");
}

/// The same, answering when the switch has refused once.
async fn stopped_and_refused(rig: &Rig) {
    stopped_while_refused(rig).await;
    rig.posted("gpu-switch", "/api/release").await;
}

/// Waits until nobody owns the GPU of the stand-in for gpu-switch.
async fn given_back(rig: &Rig) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while rig.path("owner").exists() {
        assert!(
            Instant::now() < deadline,
            "the GPU was not given back: {:?}",
            rig.posts("gpu-switch", "/api/release")
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Waits until the desk keeps nothing more to give back. It forgets the GPU once the switch
/// has answered, a moment after the switch let go of it.
async fn nothing_to_give_back(rig: &Rig) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while rig.path("state/gpu.json").exists() {
        assert!(Instant::now() < deadline, "nothing more to give back");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn a_gpu_that_could_not_be_given_back_is_given_back_once_it_can_be() {
    let rig = Rig::new().await;
    stopped_and_refused(&rig).await;
    assert_eq!(std::fs::read_to_string(rig.path("owner")).unwrap(), "video");
    assert!(rig.path("state/gpu.json").is_file(), "still to give back");
    rig.clear("release_busy");
    given_back(&rig).await;
    nothing_to_give_back(&rig).await;
    let asked = rig.posts("gpu-switch", "/api/release").len();
    // long enough for the next try, had there been one
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(
        rig.posts("gpu-switch", "/api/release").len(),
        asked,
        "not asked again once it was given back"
    );
}

#[tokio::test]
async fn a_gpu_that_could_not_be_given_back_is_kept_for_a_job_that_comes_meanwhile() {
    let rig = Rig::new().await;
    stopped_and_refused(&rig).await;
    rig.set("hold", "");
    let id = rig.ordered(words("犬が走る")).await;
    rig.reaches(&id, "generating").await;
    // the desk asked again, and was refused, as often as it did before the job came: it asks
    // between jobs only, so none of them is still on its way
    let refused = rig.posts("gpu-switch", "/api/release").len();
    rig.clear("release_busy");
    // longer than the desk waits before it asks again
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(
        rig.posts("gpu-switch", "/api/release").len(),
        refused,
        "kept while the job is made"
    );
    assert_eq!(std::fs::read_to_string(rig.path("owner")).unwrap(), "video");
    rig.clear("hold");
    rig.reaches(&id, "done").await;
    given_back(&rig).await;
    assert_eq!(rig.posts("gpu-switch", "/api/release").len(), refused + 1);
    nothing_to_give_back(&rig).await;
}

#[tokio::test]
async fn a_gpu_that_was_already_ours_is_left_alone_after_a_job_was_stopped() {
    let rig = Rig::new().await;
    rig.set("owner", "video");
    stopped_while_refused(&rig).await;
    rig.clear("release_busy");
    // longer than the desk waits before it asks again
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert!(
        rig.posts("gpu-switch", "/api/release").is_empty(),
        "someone uses ComfyUI by hand"
    );
    assert_eq!(std::fs::read_to_string(rig.path("owner")).unwrap(), "video");
}

#[tokio::test]
async fn a_desk_with_one_model_asks_comfyui_to_let_go_of_nothing() {
    let mut rig = Rig::new().await;
    rig.set("owner", "video");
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
async fn without_a_switch_the_first_job_makes_sure_and_the_next_ones_swap() {
    let rig = Rig::set_up(Setup {
        switch: false,
        offer: Offer::Two,
        ..Setup::default()
    })
    .await;
    for (words, model) in [
        ("一本目", "本体 B"),
        ("二本目", "本体 B"),
        ("三本目", "本体 A"),
    ] {
        let id = rig.ordered(with_model(words, model)).await;
        rig.reaches(&id, "done").await;
    }
    assert_eq!(
        rig.swaps(),
        [
            "free",
            "model-b.safetensors",
            "model-b.safetensors",
            "free",
            "model-a.safetensors"
        ]
    );
    assert_eq!(rig.most_held(), "1");
}

#[tokio::test]
async fn a_failure_to_let_go_of_a_model_fails_the_job() {
    let rig = Rig::set_up(Setup {
        switch: false,
        offer: Offer::Two,
        ..Setup::default()
    })
    .await;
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
        [
            json!({"id": "default", "name": "未分類", "r18": false, "jobs": 0, "videos": 0, "depot_mark": null, "depot_rename": null})
        ]
    );
    let lessons = rig.label(" 解説 ", false).await;
    let id = rig
        .ordered(words("猫が振り向く").text("label", lessons.clone()))
        .await;
    assert_eq!(rig.reaches(&id, "done").await["label"], lessons.as_str());
    assert_eq!(
        rig.labels().await[1],
        json!({"id": lessons, "name": "解説", "r18": false, "jobs": 1, "videos": 1, "depot_mark": null, "depot_rename": null})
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
    // the depot has no label of the old name: nothing is owed it
    renaming::settled(&rig, "default").await;
    assert_eq!(
        rig.labels().await,
        [
            json!({"id": "default", "name": "ふだん", "r18": false, "jobs": 1, "videos": 1, "depot_mark": null, "depot_rename": null})
        ]
    );
}

#[tokio::test]
async fn changes_to_the_labels_that_cannot_be_made_are_refused_with_the_reason() {
    let rig = Rig::new().await;
    let lessons = rig.label("講座", false).await;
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
            "/api/labels/default".to_owned(),
            json!({"r18": true}),
            409,
            "default_label",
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
async fn the_jobs_of_an_r18_label_are_listed_only_under_its_name_and_lie_apart() {
    let rig = Rig::new().await;
    let zone = rig.label("夜", true).await;
    let plain = rig.ordered(words("猫が振り向く")).await;
    let id = rig
        .ordered(
            words("犬が走る")
                .text("label", zone.clone())
                .part("first", file(png(64, 36), "a.png")),
        )
        .await;
    rig.reaches(&plain, "done").await;
    let job = rig.reaches(&id, "done").await;
    rig.said_done(2).await;

    assert_eq!(rig.listed(None).await, [plain.as_str()], "no label named");
    assert_eq!(rig.listed(Some(&zone)).await, [id.as_str()]);
    assert_eq!(rig.listed(Some("default")).await, [plain.as_str()]);
    assert_eq!(
        rig.labels().await[1],
        json!({"id": zone, "name": "夜", "r18": true, "jobs": 1, "videos": 1, "depot_mark": null, "depot_rename": null}),
        "the label itself is named to everyone, so that it can be left alone"
    );

    // its files lie under r18/, with the video; ComfyUI's output keeps the other job's only
    let kept = rig.path(&format!("state/r18/jobs/{id}"));
    for name in ["job.json", "first.png", "first.thumb.jpg", "video.mp4"] {
        assert!(kept.join(name).is_file(), "{name}");
    }
    assert!(
        !rig.path(&format!("state/jobs/{id}")).exists(),
        "not among the others"
    );
    assert_eq!(rig.saved(), [format!("{plain}_00001_.mp4")]);
    assert_eq!(job["video"], "video.mp4");
    for path in ["video", "pictures/first.png", "pictures/first.thumb.jpg"] {
        let response = rig
            .http
            .get(rig.url(&format!("/api/jobs/{id}/{path}")))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200, "{path}");
    }

    // nothing of it stays in ComfyUI: the picture is written over, the history entry is gone
    let uploaded = rig.uploaded();
    assert_eq!(uploaded.len(), 1, "{uploaded:?}");
    assert!(uploaded[0].1 < 100, "one empty pixel: {uploaded:?}");
    let forgotten = rig.posts("comfyui", "/history");
    assert_eq!(
        forgotten,
        [json!({"delete": [job["prompt_id"]]})],
        "only the R18 job"
    );

    let deleted = rig
        .http
        .delete(rig.url(&format!("/api/jobs/{id}")))
        .send()
        .await
        .unwrap();
    assert_eq!(deleted.status(), 204);
    assert!(!kept.exists(), "gone with its video");
}

#[tokio::test]
async fn a_job_put_under_an_r18_label_takes_its_files_and_its_video_along() {
    let rig = Rig::new().await;
    let zone = rig.label("夜", true).await;
    let id = rig
        .ordered(words("猫が振り向く").part("first", file(png(8, 8), "a.png")))
        .await;
    rig.reaches(&id, "done").await;
    let saved = rig.path(&format!("output/tmp/{id}_00001_.mp4"));
    let plain = rig.path(&format!("state/jobs/{id}"));
    let zoned = rig.path(&format!("state/r18/jobs/{id}"));
    assert!(
        saved.is_file() && plain.join("first.png").is_file(),
        "as before the labels"
    );

    let (status, moved) = rig.relabel(&id, &zone).await;
    assert_eq!((status, &moved["label"]), (200, &json!(zone)));
    assert!(
        rig.listed(None).await.is_empty(),
        "out of the list that names no label"
    );
    assert_eq!(rig.listed(Some(&zone)).await, [id.as_str()]);
    assert!(!saved.exists() && !plain.exists(), "nothing is left behind");
    for name in ["job.json", "first.png", "video.mp4"] {
        assert!(zoned.join(name).is_file(), "{name}");
    }

    let (status, back) = rig.relabel(&id, "default").await;
    assert_eq!((status, &back["label"]), (200, &json!("default")));
    assert_eq!(rig.listed(None).await, [id.as_str()]);
    assert!(!zoned.exists(), "out of the R18 place");
    assert!(
        plain.join("video.mp4").is_file(),
        "the video stays with the job"
    );
    assert!(
        rig.saved().is_empty(),
        "and is not put back into ComfyUI's output"
    );
    let video = rig
        .http
        .get(rig.url(&format!("/api/jobs/{id}/video")))
        .send()
        .await
        .unwrap();
    assert_eq!(video.status(), 200, "still served");
}

#[tokio::test]
async fn a_label_that_becomes_r18_takes_its_jobs_into_the_zone() {
    let rig = Rig::new().await;
    let label = rig.label("夜", false).await;
    let mut ids = Vec::new();
    for words_of in ["猫が振り向く", "犬が走る"] {
        let id = rig
            .ordered(words(words_of).text("label", label.clone()))
            .await;
        rig.reaches(&id, "done").await;
        ids.push(id);
    }
    let other = rig.ordered(words("鳥が飛ぶ")).await;
    rig.reaches(&other, "done").await;
    assert_eq!(rig.listed(None).await.len(), 3);

    let path = format!("/api/labels/{label}");
    let (status, changed) = rig
        .send(reqwest::Method::PATCH, &path, json!({"r18": true}))
        .await;
    assert_eq!(
        (status, &changed["r18"], &changed["jobs"]),
        (200, &json!(true), &json!(2))
    );
    assert_eq!(rig.listed(None).await, [other.as_str()]);
    assert_eq!(rig.saved(), [format!("{other}_00001_.mp4")]);
    for id in &ids {
        assert!(
            rig.path(&format!("state/r18/jobs/{id}/video.mp4"))
                .is_file(),
            "{id}"
        );
        assert!(!rig.path(&format!("state/jobs/{id}")).exists(), "{id}");
    }

    let (status, _) = rig
        .send(reqwest::Method::PATCH, &path, json!({"r18": false}))
        .await;
    assert_eq!(status, 200);
    assert_eq!(rig.listed(None).await.len(), 3, "listed again");
    for id in &ids {
        assert!(
            rig.path(&format!("state/jobs/{id}/video.mp4")).is_file(),
            "{id}"
        );
    }
    assert!(
        std::fs::read_dir(rig.path("state/r18/jobs"))
            .unwrap()
            .next()
            .is_none(),
        "the R18 place is empty"
    );
}

#[tokio::test]
async fn a_job_put_under_an_r18_label_while_it_is_made_ends_in_the_zone() {
    let rig = Rig::new().await;
    let zone = rig.label("夜", true).await;
    rig.set("hold", "");
    let id = rig
        .ordered(words("猫が振り向く").part("first", file(png(8, 8), "a.png")))
        .await;
    rig.reaches(&id, "generating").await;
    assert_eq!(rig.relabel(&id, &zone).await.0, 200);
    assert!(rig.listed(None).await.is_empty(), "out of the list at once");
    rig.clear("hold");

    let job = rig.reaches(&id, "done").await;
    rig.said_done(1).await;
    assert_eq!(job["video"], "video.mp4");
    assert!(
        rig.path(&format!("state/r18/jobs/{id}/video.mp4"))
            .is_file()
    );
    assert!(rig.saved().is_empty(), "{:?}", rig.saved());
    assert!(rig.uploaded()[0].1 < 100, "the picture is written over");
}

#[tokio::test]
async fn a_job_file_from_before_the_labels_is_under_the_default_label() {
    let mut rig = Rig::new().await;
    rig.stop_server();
    // job.json as v0.1.1 wrote it
    let id = "20261124-101500-2abc";
    let dir = rig.path(&format!("state/jobs/{id}"));
    std::fs::create_dir_all(&dir).unwrap();
    let old = json!({
        "id": id, "created_unix": 1_795_000_000, "instruction": "猫が振り向く", "raw": false,
        "seconds": 5, "shape": "wide", "seed": 7,
        "pictures": {"first": {"file": "first.png", "width": 8, "height": 8}, "last": null, "refs": []},
        "phase": "done", "phase_since_unix": 1_795_000_100, "waiting_for": [], "failure": null,
        "prompt": "A cat turns around.", "gist": "猫が振り向きます。",
        "video": format!("video/desk/{id}_00001_.mp4"),
        "took": {"writing": 9.5, "waiting": 1.0, "generating": 180.0}
    });
    let written = serde_json::to_string_pretty(&old).unwrap();
    std::fs::write(dir.join("job.json"), &written).unwrap();
    std::fs::write(dir.join("first.png"), png(8, 8)).unwrap();
    std::fs::create_dir_all(rig.path("output/video/desk")).unwrap();
    let video = rig.path(&format!("output/video/desk/{id}_00001_.mp4"));
    std::fs::copy(format!("{SUPPORT}/sample.mp4"), &video).unwrap();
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
        [
            json!({"id": "default", "name": "未分類", "r18": false, "jobs": 1, "videos": 1, "depot_mark": null, "depot_rename": null})
        ]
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
    assert!(video.is_file(), "the video stays where it was");
    assert_eq!(
        std::fs::read_to_string(dir.join("job.json")).unwrap(),
        written,
        "a start does not rewrite the job"
    );
}

#[tokio::test]
async fn a_job_in_the_r18_place_whose_label_is_gone_stays_in_an_r18_label() {
    let mut rig = Rig::new().await;
    let zone = rig.label("夜", true).await;
    let id = rig
        .ordered(words("犬が走る").text("label", zone.clone()))
        .await;
    rig.reaches(&id, "done").await;
    rig.stop_server();
    std::fs::remove_file(rig.path("state/labels.json")).unwrap();
    rig.start_server().await;

    assert!(
        rig.listed(None).await.is_empty(),
        "not spilled into the default label"
    );
    assert_eq!(
        rig.labels().await[1],
        json!({"id": zone, "name": "R18", "r18": true, "jobs": 1, "videos": 1, "depot_mark": null, "depot_rename": null})
    );
    assert_eq!(rig.listed(Some(&zone)).await, [id]);
}

#[tokio::test]
async fn a_video_comfyui_has_just_saved_is_not_lost_when_its_job_goes_into_the_zone() {
    let rig = Rig::new().await;
    let zone = rig.label("夜", true).await;
    rig.set("hold", "");
    let id = rig.ordered(words("猫が振り向く")).await;
    rig.reaches(&id, "generating").await;
    // ComfyUI has saved the video; the desk has not asked yet
    std::fs::create_dir_all(rig.path("output/tmp")).unwrap();
    let saved = rig.path(&format!("output/tmp/{id}_00001_.mp4"));
    std::fs::copy(format!("{SUPPORT}/sample.mp4"), &saved).unwrap();

    assert_eq!(rig.relabel(&id, &zone).await.0, 200);
    assert!(
        saved.is_file(),
        "the video of a job under way is left for the job to take in"
    );
    rig.clear("hold");
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job["video"], "video.mp4");
    assert!(
        rig.path(&format!("state/r18/jobs/{id}/video.mp4"))
            .is_file()
    );
    assert!(rig.saved().is_empty(), "{:?}", rig.saved());
    let video = rig
        .http
        .get(rig.url(&format!("/api/jobs/{id}/video")))
        .send()
        .await
        .unwrap();
    assert_eq!(video.status(), 200);
}

#[tokio::test]
async fn a_stopped_job_of_an_r18_label_leaves_no_entry_in_comfyuis_history() {
    let rig = Rig::new().await;
    let zone = rig.label("夜", true).await;
    rig.set("hold", "");
    let id = rig
        .ordered(words("猫が振り向く").text("label", zone.clone()))
        .await;
    rig.reaches(&id, "generating").await;
    rig.posted("comfyui", "/prompt").await;
    let prompt = rig.job(&id).await["prompt_id"].as_str().unwrap().to_owned();
    let cancelled = rig
        .http
        .post(rig.url(&format!("/api/jobs/{id}/cancel")))
        .send()
        .await
        .unwrap();
    assert_eq!(cancelled.status(), 200);
    rig.reaches(&id, "cancelled").await;

    // ComfyUI writes the stopped prompt into its history a moment after it was told to stop:
    // the entry is taken out once it is there
    let forgotten = rig.posted("comfyui", "/history").await;
    assert_eq!(forgotten, [json!({"delete": [prompt]})]);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(rig.history(&prompt).await, json!({}));
}

#[tokio::test]
async fn a_finished_job_put_under_an_r18_label_is_taken_out_of_comfyui_too() {
    let rig = Rig::new().await;
    let zone = rig.label("夜", true).await;
    let id = rig
        .ordered(words("猫が振り向く").part("first", file(png(64, 36), "a.png")))
        .await;
    rig.reaches(&id, "done").await;
    assert!(rig.uploaded()[0].1 >= 100, "the picture as it was uploaded");
    assert!(
        rig.posts("comfyui", "/history").is_empty(),
        "kept in the history"
    );

    let prompt = rig.job(&id).await["prompt_id"].clone();
    assert_eq!(rig.relabel(&id, &zone).await.0, 200);
    assert_eq!(
        rig.posted("comfyui", "/history").await,
        [json!({"delete": [prompt]})]
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while rig.uploaded()[0].1 >= 100 {
        assert!(
            Instant::now() < deadline,
            "the picture stays: {:?}",
            rig.uploaded()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn a_job_in_the_r18_place_under_an_ordinary_label_stays_in_the_zone() {
    let mut rig = Rig::new().await;
    let zone = rig.label("夜", true).await;
    let id = rig
        .ordered(words("犬が走る").text("label", zone.clone()))
        .await;
    rig.reaches(&id, "done").await;
    rig.stop_server();
    // the move into the zone was kept, the label was not: the record names the default label
    let record = rig.path(&format!("state/r18/jobs/{id}/job.json"));
    let mut job: Value = serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
    job["label"] = json!("default");
    std::fs::write(&record, job.to_string()).unwrap();
    rig.start_server().await;

    assert!(
        rig.listed(None).await.is_empty(),
        "not listed without a label"
    );
    assert!(
        rig.listed(Some("default")).await.is_empty(),
        "not under the default label"
    );
    assert!(
        rig.path(&format!("state/r18/jobs/{id}/video.mp4"))
            .is_file()
    );
    let labels = rig.labels().await;
    let kept = labels
        .iter()
        .find(|label| label["jobs"] == 1)
        .expect("a label holds it");
    assert_eq!(kept["r18"], true, "{kept}");
    assert_eq!(rig.listed(kept["id"].as_str()).await, [id.as_str()]);
}

#[tokio::test]
async fn a_video_that_was_taken_in_is_found_again_when_the_record_was_not_kept() {
    let mut rig = Rig::new().await;
    let zone = rig.label("夜", true).await;
    let id = rig
        .ordered(words("犬が走る").text("label", zone.clone()))
        .await;
    rig.reaches(&id, "done").await;
    rig.stop_server();
    // the server stopped after the video was moved and before the record said so
    let record = rig.path(&format!("state/r18/jobs/{id}/job.json"));
    let mut job: Value = serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
    job["video"] = json!(format!("video/desk/{id}_00001_.mp4"));
    std::fs::write(&record, job.to_string()).unwrap();
    rig.start_server().await;

    assert_eq!(rig.job(&id).await["video"], "video.mp4");
    let video = rig
        .http
        .get(rig.url(&format!("/api/jobs/{id}/video")))
        .send()
        .await
        .unwrap();
    assert_eq!(video.status(), 200, "served from where it is");
}

#[tokio::test]
async fn the_finished_videos_of_a_label_are_joined_and_written_to_the_depot() {
    let rig = Rig::new().await;
    let study = rig.label("study", false).await;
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

    let (status, started) = rig.export(&study).await;
    assert_eq!(status, 202, "{started}");
    assert_eq!(started["export"]["videos"], 2, "{started}");
    let done = rig.exported(&study, "done").await;
    assert_eq!(done["failure"], Value::Null, "{done}");

    let puts = rig.puts();
    assert_eq!(puts.len(), 1, "one upload and no label to mark: {puts:?}");
    let (path, query) = puts[0].split_once('?').unwrap();
    let name = path.strip_prefix("/api/files/video-desk/").unwrap();
    assert!(named_after(name, "study"), "{name}");
    assert_eq!(query, "label=study", "no zone is asked for");
    assert_eq!(
        done["page"],
        format!("http://127.0.0.1:{}/view/video-desk/{name}", rig.depot),
        "the page of the item in the depot"
    );

    let sent = rig.sent();
    assert_eq!(sent, [rig.path(&format!("depot_store/video-desk/{name}"))]);
    let (seconds, width, height) = probed(&sent[0]);
    assert!(
        (seconds - 2.0).abs() < 0.2,
        "two videos of a second each, not the failed and the unfinished: {seconds}"
    );
    assert_eq!((width, height), (160, 96));
    assert!(
        rig.files("state/exports").is_empty() && rig.files("state/r18/exports").is_empty(),
        "nothing of the joining is left"
    );

    let forget = format!("/api/labels/{study}/export");
    let (status, _) = rig
        .send(reqwest::Method::DELETE, &forget, Value::Null)
        .await;
    assert_eq!(status, 204, "the result is put away");
    let (_, none) = rig.get(&forget).await;
    assert_eq!(none, json!({"export": null}));
}

#[tokio::test]
async fn a_label_written_out_twice_in_one_second_is_two_files_in_the_depot() {
    let rig = Rig::new().await;
    let study = rig.label("study", false).await;
    rig.made(&study).await;
    // one video alone is copied in a moment: written out again until two begin in one second
    let mut begun: Vec<Value> = Vec::new();
    while begun.len() < 2 || begun[begun.len() - 1] != begun[begun.len() - 2] {
        assert!(begun.len() < 30, "no two exports began in one second");
        let (status, started) = rig.export(&study).await;
        assert_eq!(status, 202, "{started}");
        begun.push(started["export"]["started_unix"].clone());
        let deadline = Instant::now() + Duration::from_secs(30);
        while rig.puts().len() < begun.len() {
            assert!(Instant::now() < deadline, "the file was not sent");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        rig.exported(&study, "done").await;
    }
    let names: Vec<String> = rig
        .sent()
        .iter()
        .map(|file| file.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names.len(),
        begun.len(),
        "one file for each export: {names:?}"
    );
    let numbered = names.iter().find(|name| name.ends_with("-2.mp4"));
    let numbered = numbered.expect("the second of one second is numbered");
    let first = numbered.replace("-2.mp4", ".mp4");
    assert!(named_after(&first, "study"), "{first}");
    assert!(names.contains(&first), "beside the first: {names:?}");
}

#[tokio::test]
async fn an_r18_label_is_marked_in_the_depot_before_its_videos_are_sent_into_the_zone() {
    let rig = Rig::new().await;
    let late = rig.label("late", true).await;
    rig.made(&late).await;
    rig.made(&late).await;
    rig.set("depot_hold", "");

    let (status, started) = rig.export(&late).await;
    assert_eq!(status, 202, "{started}");
    let sending = rig.exported(&late, "sending").await;
    assert_eq!(sending["page"], Value::Null, "{sending}");
    // the upload is held: what was joined lies in the R18 place and nowhere else
    let deadline = Instant::now() + Duration::from_secs(30);
    while rig.puts().len() < 2 {
        assert!(Instant::now() < deadline, "no upload: {:?}", rig.puts());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let mut zoned = rig.files("state/r18/exports");
    zoned.sort();
    assert_eq!(
        zoned,
        [format!("{late}.json"), format!("{late}.mp4")],
        "what was joined, and what was joined from what"
    );
    assert!(rig.files("state/exports").is_empty(), "outside the zone");

    let (status, again) = rig.export(&late).await;
    assert_eq!((status, &again["error"]), (409, &json!("export_running")));
    let (status, kept) = rig
        .send(
            reqwest::Method::DELETE,
            &format!("/api/labels/{late}/export"),
            Value::Null,
        )
        .await;
    assert_eq!((status, &kept["error"]), (409, &json!("export_running")));

    rig.clear("depot_hold");
    let done = rig.exported(&late, "done").await;
    let puts = rig.puts();
    assert_eq!(puts.len(), 2, "{puts:?}");
    assert_eq!(puts[0], "/api/labels/late", "the label is marked first");
    let marked = rig.calls("depot");
    let marked = marked.iter().find(|call| call["method"] == "PUT").unwrap();
    assert_eq!(marked["body"], json!({"r18": true}));
    let (path, query) = puts[1].split_once('?').unwrap();
    let name = path.strip_prefix("/api/files/video-desk/r18/").unwrap();
    assert!(named_after(name, "late"), "in the R18 directory: {path}");
    assert_eq!(
        query, "label=late&zone=r18",
        "the depot is to refuse it outside the zone"
    );
    assert_eq!(rig.depot_labels().await, json!({"late": true}));
    assert_eq!(
        done["page"],
        format!("http://127.0.0.1:{}/view/video-desk/r18/{name}", rig.depot)
    );

    let sent = rig.sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    let (seconds, ..) = probed(&sent[0]);
    assert!(
        (seconds - 2.0).abs() < 0.2,
        "two videos of a second each: {seconds}"
    );
    assert!(rig.files("state/r18/exports").is_empty(), "removed after");
}

#[tokio::test]
async fn nothing_is_sent_when_the_depot_does_not_make_the_label_r18() {
    let rig = Rig::new().await;
    let late = rig.label("late", true).await;
    rig.made(&late).await;
    for flag in ["depot_label_refused", "depot_label_plain"] {
        rig.set(flag, "");
        let (status, started) = rig.export(&late).await;
        assert_eq!(status, 202, "{flag}: {started}");
        let failed = rig.exported(&late, "failed").await;
        assert_eq!(failed["failure"]["at"], "label", "{flag}: {failed}");
        assert_eq!(failed["page"], Value::Null, "{flag}");
        rig.clear(flag);
    }
    let puts = rig.puts();
    assert_eq!(
        puts,
        ["/api/labels/late", "/api/labels/late"],
        "no file followed"
    );
    assert!(rig.sent().is_empty(), "nothing lies in the depot");
    assert!(rig.files("state/r18/exports").is_empty(), "nothing is left");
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
    let mixed = rig.label("mixed", false).await;
    rig.made(&mixed).await;
    rig.set("sample", "tall.mp4");
    rig.made(&mixed).await;
    rig.clear("sample");
    rig.made(&mixed).await;

    let (status, started) = rig.export(&mixed).await;
    assert_eq!(status, 202, "{started}");
    let done = rig.exported(&mixed, "done").await;
    assert_eq!(done["videos"], 3, "{done}");
    let sent = rig.sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    let (seconds, width, height) = probed(&sent[0]);
    assert!(
        (seconds - 3.5).abs() < 0.2,
        "1 + 1.5 + 1 seconds: {seconds}"
    );
    assert_eq!((width, height), (160, 96), "the frame of the first video");
}

#[tokio::test]
async fn a_failed_export_says_where_it_stopped() {
    let rig = Rig::new().await;
    let study = rig.label("study", false).await;
    let id = rig.made(&study).await;

    rig.set("depot_full", "");
    rig.export(&study).await;
    let failed = rig.exported(&study, "failed").await;
    assert_eq!(failed["failure"]["at"], "upload", "{failed}");
    let reason = failed["failure"]["message"].as_str().unwrap();
    assert!(
        reason.contains("no space left"),
        "the depot's words: {reason}"
    );
    rig.clear("depot_full");
    assert!(rig.files("state/exports").is_empty(), "nothing is left");

    std::fs::remove_file(rig.path(&format!("output/tmp/{id}_00001_.mp4"))).unwrap();
    let (status, again) = rig.export(&study).await;
    assert_eq!(status, 202, "a failed export can be tried again: {again}");
    let failed = rig.exported(&study, "failed").await;
    assert_eq!(failed["failure"]["at"], "join", "{failed}");
    assert_eq!(rig.puts().len(), 1, "only the upload that failed before");
    assert!(rig.sent().is_empty());
}

#[tokio::test]
async fn an_export_that_cannot_begin_is_refused_with_the_reason() {
    let rig = Rig::new().await;
    let empty = rig.label("empty", false).await;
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
    assert!(rig.puts().is_empty(), "the depot was not asked");
}

#[tokio::test]
async fn without_a_depot_or_without_ffmpeg_nothing_is_written() {
    for (setup, depot, ffmpeg, error) in [
        (
            Setup {
                depot: false,
                ..Setup::default()
            },
            false,
            true,
            "no_depot",
        ),
        (
            Setup {
                ffmpeg: Ffmpeg::Missing,
                ..Setup::default()
            },
            true,
            false,
            "no_ffmpeg",
        ),
    ] {
        let rig = Rig::set_up(setup).await;
        let (_, info) = rig.get("/api/info").await;
        assert_eq!(
            (&info["depot"], &info["ffmpeg"]),
            (&json!(depot), &json!(ffmpeg)),
            "{error}: the page is told, and not as a failure"
        );
        rig.made("default").await;
        let (status, refused) = rig.export("default").await;
        assert_eq!((status, &refused["error"]), (409, &json!(error)));
        let (status, none) = rig.get("/api/labels/default/export").await;
        assert_eq!((status, &none), (200, &json!({"export": null})), "{error}");
    }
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
        assert!(
            self.files("state/exports").is_empty() && self.files("state/r18/exports").is_empty(),
            "what was joined is removed with the change, not after it"
        );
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
    let night = rig.label("night", true).await;

    // a video goes under an R18 label when its old label's videos have just been joined
    let study = rig.label("study", false).await;
    rig.made(&study).await;
    let moved = rig.made(&study).await;
    rig.joined(&study).await;
    assert!(
        rig.files("state/exports").contains(&format!("{study}.mp4")),
        "joined, outside the zone as the label is"
    );
    let (status, _) = rig.relabel(&moved, &night).await;
    assert_eq!(status, 200, "moved into the zone");
    rig.broke_off(&study).await;
    rig.clear("ffmpeg_hold");

    // a label becomes R18 when its videos have just been joined
    let other = rig.label("other", false).await;
    rig.made(&other).await;
    rig.joined(&other).await;
    let (status, _) = rig
        .send(
            reqwest::Method::PATCH,
            &format!("/api/labels/{other}"),
            json!({"r18": true}),
        )
        .await;
    assert_eq!(status, 200, "made R18");
    rig.broke_off(&other).await;
    rig.clear("ffmpeg_hold");

    // a label becomes R18 before ffmpeg has opened its videos, which are moved away under it
    let early = rig.label("early", false).await;
    rig.made(&early).await;
    let _ = std::fs::remove_file(rig.path("ffmpeg_began"));
    rig.set("ffmpeg_wait", "");
    rig.export(&early).await;
    rig.appears("ffmpeg_began").await;
    let (status, _) = rig
        .send(
            reqwest::Method::PATCH,
            &format!("/api/labels/{early}"),
            json!({"r18": true}),
        )
        .await;
    assert_eq!(status, 200, "made R18");
    rig.broke_off(&early).await;
    rig.clear("ffmpeg_wait");

    // a label gets another name, and a joined video is deleted
    let renamed = rig.label("renamed", false).await;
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
    let emptied = rig.label("emptied", false).await;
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

    assert!(
        rig.puts().is_empty(),
        "the depot was not asked: {:?}",
        rig.puts()
    );
    assert!(rig.sent().is_empty());
    // an export that was broken off can be made again
    let (status, again) = rig.export(&renamed).await;
    assert_eq!(status, 202, "{again}");
    let done = rig.exported(&renamed, "done").await;
    assert!(
        done["page"]
            .as_str()
            .unwrap()
            .contains("/view/video-desk/notes-"),
        "under the new name: {done}"
    );
}

#[tokio::test]
async fn a_label_made_r18_while_its_videos_are_sent_takes_what_arrived_into_the_depots_zone() {
    let rig = Rig::new().await;
    let study = rig.label("study", false).await;
    rig.made(&study).await;
    rig.set("depot_hold", "");
    rig.export(&study).await;
    let deadline = Instant::now() + Duration::from_secs(30);
    while rig.puts().is_empty() {
        assert!(Instant::now() < deadline, "no upload");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // the depot has the whole file and has not answered yet
    let (status, _) = rig
        .send(
            reqwest::Method::PATCH,
            &format!("/api/labels/{study}"),
            json!({"r18": true}),
        )
        .await;
    assert_eq!(status, 200, "made R18");
    assert!(
        rig.files("state/exports").is_empty(),
        "removed with the change"
    );
    let failed = rig.exported(&study, "failed").await;
    assert_eq!(failed["failure"]["at"], "changed", "{failed}");
    assert_eq!(failed["page"], Value::Null, "no link to it: {failed}");

    let puts = rig.puts();
    assert_eq!(puts.len(), 2, "{puts:?}");
    assert!(
        puts[0].ends_with("?label=study"),
        "sent as an ordinary one: {puts:?}"
    );
    assert_eq!(
        puts[1], "/api/labels/study",
        "then the depot's label is made R18"
    );
    rig.clear("depot_hold");
    let deadline = Instant::now() + Duration::from_secs(30);
    while rig.sent().is_empty() {
        assert!(
            Instant::now() < deadline,
            "the depot keeps what it had taken"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        rig.depot_labels().await,
        json!({"study": true}),
        "what arrived is under an R18 label in the depot"
    );

    // the depot does not make its label R18: that is what the export says went wrong
    let other = rig.label("other", false).await;
    rig.made(&other).await;
    rig.set("depot_hold", "");
    rig.set("depot_label_refused", "");
    rig.export(&other).await;
    let deadline = Instant::now() + Duration::from_secs(30);
    while rig.puts().len() < 3 {
        assert!(Instant::now() < deadline, "no upload: {:?}", rig.puts());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let (status, _) = rig
        .send(
            reqwest::Method::PATCH,
            &format!("/api/labels/{other}"),
            json!({"r18": true}),
        )
        .await;
    assert_eq!(status, 200, "made R18");
    let failed = rig.exported(&other, "failed").await;
    assert_eq!(
        failed["failure"]["at"], "label",
        "what arrived may lie outside the zone in the depot: {failed}"
    );
    rig.clear("depot_hold");
}

#[tokio::test]
async fn videos_ordered_in_one_second_keep_their_order_through_a_restart() {
    let mut rig = Rig::new().await;
    let study = rig.label("study", false).await;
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
    for dir in ["state/exports", "state/r18/exports"] {
        std::fs::create_dir_all(rig.path(dir)).unwrap();
        std::fs::write(rig.path(&format!("{dir}/default.mp4")), b"half a video").unwrap();
    }
    rig.start_server().await;
    assert!(
        rig.files("state/exports").is_empty() && rig.files("state/r18/exports").is_empty(),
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
    let study = rig.label("study", false).await;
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
    let study = rig.label("study", false).await;
    let other = rig.label("other", false).await;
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
    let mixed = rig.label("mixed", false).await;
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
    let sent = rig.sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    let (seconds, width, height) = probed(&sent[0]);
    assert!((seconds - 2.5).abs() < 0.2, "1.5 + 1 seconds: {seconds}");
    assert_eq!(
        (width, height),
        (96, 160),
        "the frame is the first video's: the tall one was put first"
    );
}

/// Every file under `dir` outside the R18 place that holds `text`.
fn naming(dir: &std::path::Path, text: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().unwrap() != "r18" {
                found.extend(naming(&path, text));
            }
        } else if path.to_string_lossy().contains(text)
            || String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains(text)
        {
            found.push(path);
        }
    }
    found
}

#[tokio::test]
async fn the_order_of_an_r18_label_is_told_to_its_name_and_kept_in_the_zone() {
    let mut rig = Rig::new().await;
    let late = rig.label("late", true).await;
    rig.set("hold", "");
    let cat_a = queued(&rig, "猫 a", &late).await;
    let cat_a = cat_a.as_str();
    let cat_b = queued(&rig, "猫 b", &late).await;
    let cat_b = cat_b.as_str();
    let plain = queued(&rig, "犬", "default").await;
    let plain = plain.as_str();

    let (status, order) = rig.reorder(&late, &[cat_b, cat_a]).await;
    assert_eq!(
        (status, &order["jobs"]),
        (200, &json!([cat_b, cat_a])),
        "{order}"
    );
    assert_eq!(rig.listed(Some(&late)).await, [cat_b, cat_a]);
    assert_eq!(
        rig.listed(None).await,
        [plain],
        "the list that names no label"
    );
    let (status, order) = rig.reorder("default", &[cat_a, cat_b, plain]).await;
    assert_eq!(
        (status, &order["jobs"]),
        (200, &json!([plain])),
        "the order of another label does not tell of them: {order}"
    );

    rig.stop_server();
    for id in [cat_a, cat_b] {
        assert_eq!(
            naming(&rig.path("state"), id),
            Vec::<PathBuf>::new(),
            "nothing outside the R18 place names the job"
        );
        let kept = rig.path(&format!("state/r18/jobs/{id}/job.json"));
        let kept: Value = serde_json::from_slice(&std::fs::read(kept).unwrap()).unwrap();
        assert!(kept["place"].as_u64().unwrap() > 0, "its place: {kept}");
    }
    rig.start_server().await;
    assert_eq!(rig.listed(Some(&late)).await, [cat_b, cat_a], "kept");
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
    let study = rig.label("study", false).await;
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
    let study = rig.label("study", false).await;
    let other = rig.label("other", false).await;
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
    // job.json as v0.1.6 to v0.1.18 wrote it, with a pause after the video and without
    // one, and the videos where ComfyUI saved them
    let mut kept = Vec::new();
    for (n, pause) in [true, false].into_iter().enumerate() {
        let id = format!("20261124-10150{n}-9fff");
        let video = format!("video/desk/{id}_00001_.mp4");
        let saved = rig.path(&format!("output/{video}"));
        std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
        std::fs::copy(format!("{SUPPORT}/sample.mp4"), saved).unwrap();
        let job = json!({
            "id": id, "created_unix": 1_795_000_000_u64 + n as u64, "created_micros": 5,
            "instruction": "猫が振り向く", "raw": false, "seconds": 5, "shape": "wide", "seed": 7,
            "pictures": {"first": null, "last": null, "refs": []},
            "phase": "done", "phase_since_unix": 1_795_000_090_u64, "waiting_for": [],
            "failure": null, "prompt": null, "gist": null, "video": video,
            "took": {"writing": null, "waiting": null, "generating": 80.0},
            "label": "default", "prompt_id": null, "place": n + 1, "pause": pause
        });
        let dir = rig.path(&format!("state/jobs/{id}"));
        std::fs::create_dir_all(&dir).unwrap();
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
    let other = rig.label("other", false).await;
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
    assert_eq!(
        job["pictures"],
        json!({
            "first": null, "last": null,
            "base": {"file": "base.png", "width": 864, "height": 480, "name": "frame.png"},
            "refs": [{"file": "ref1.png", "width": 80, "height": 40, "name": "hat.png"}],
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
        json!([
            "pictures", "parts", "keeps", "words", "says", "looks", "back"
        ]),
        "the order the LLM writes its answer in: the user's words before their translation"
    );
    assert_eq!(
        job["prompt"],
        "<Picture 1> shows the thing 1. <Picture 2> shows the thing 2. \
         Make it: 猫の毛を白くする. It looks new. Keep the light. Everything else stays.",
        "one paragraph, with every picture named; no timeline and no line about music"
    );
    assert_eq!(job["gist"], "「猫の毛を白くする」の絵です。");

    // ComfyUI is given the graph of the image model's family
    let graph = rig.graph();
    assert_eq!(graph["133"]["class_type"], "MiniMaxH3ImageConditioning");
    assert_eq!(graph["133"]["inputs"]["prompt"], job["prompt"]);
    assert_eq!(graph["136"]["inputs"]["unet_name"], "image-a.safetensors");
    assert_eq!(graph["129"]["class_type"], "KSampler");
    assert_eq!(graph["129"]["inputs"]["seed"], 42);
    assert_eq!(graph["scale_1"]["inputs"]["resize_type.megapixels"], 2.0);
    assert_eq!(graph["9"]["inputs"]["filename_prefix"], format!("tmp/{id}"));
    let classes = rig.classes();
    assert!(
        !classes.iter().any(|class| class.contains("Video")),
        "nothing of a video: {classes:?}"
    );
    let uploaded = rig.uploaded();
    assert_eq!(uploaded.len(), 2, "{uploaded:?}");
    let loaded = |node: &str| graph[node]["inputs"]["image"].as_str().unwrap().to_owned();
    assert_ne!(loaded("load_1"), loaded("load_2"));

    // the still is kept where the videos are, and served as a picture
    assert_eq!(job["video"], format!("tmp/{id}_00001_.png"));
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
        json!(["parts", "style", "words", "says", "back"]),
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
    assert_eq!(job["gist"], "「猫の首に赤いリボンを結ぶ」の絵です。");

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
    assert_eq!(job["gist"], "「背景を浜辺にする」の絵です。");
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
    assert_eq!(job["gist"], "「背景を浜辺にする」の絵です。");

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
    assert_eq!(job["gist"], "「背景を浜辺にする」の絵です。");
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
    assert_eq!(
        job["gist"], "「背景を浜辺にする」の絵です。",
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
            format!("tmp/{id}")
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
async fn a_still_under_an_r18_label_lies_in_the_zone_like_a_video() {
    let rig = Rig::stills().await;
    let zone = rig.label("zone", true).await;
    let form = still("猫を白くする")
        .text("label", zone.clone())
        .part("base", file(png(64, 36), "frame.png"));
    let id = rig.ordered(form).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job["video"], "still.png", "taken in with its job");

    assert!(
        rig.listed(None).await.is_empty(),
        "not in the list that names no label"
    );
    assert_eq!(rig.listed(Some(&zone)).await, std::slice::from_ref(&id));
    let dir = rig.path("state").join("r18/jobs").join(&id);
    for name in ["job.json", "base.png", "still.png"] {
        assert!(dir.join(name).is_file(), "{name} lies in the zone");
    }
    assert!(!rig.path("state/jobs").join(&id).exists());
    // nothing of it is left in ComfyUI: not the still, not the picture, not the prompt
    let deadline = Instant::now() + Duration::from_secs(10);
    while !rig.saved().is_empty() || rig.uploaded().iter().any(|(_, size)| *size > 100) {
        assert!(
            Instant::now() < deadline,
            "{:?} {:?}",
            rig.saved(),
            rig.uploaded()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let prompt = job["prompt_id"].as_str().unwrap();
    assert_eq!(
        rig.history(prompt).await,
        json!({}),
        "no entry in the history"
    );
    let (status, kind, _) = rig.fetched(&format!("/api/jobs/{id}/still")).await;
    assert_eq!((status, kind.as_str()), (200, "image/png"));

    // a still that is stopped leaves nothing behind either
    rig.set("hold", "");
    let stopped = rig
        .ordered(still("猫を黒くする").text("label", zone.clone()))
        .await;
    rig.reaches(&stopped, "generating").await;
    let (status, _) = rig
        .send(
            reqwest::Method::POST,
            &format!("/api/jobs/{stopped}/cancel"),
            Value::Null,
        )
        .await;
    assert_eq!(status, 200);
    rig.reaches(&stopped, "cancelled").await;
    rig.clear("hold");
    assert!(rig.saved().is_empty(), "{:?}", rig.saved());
    assert!(
        rig.logged(&stopped).iter().all(|line| !line.contains("猫")),
        "the words stay out of the log"
    );

    // out of the zone it is listed again, and stays with its job
    let (status, moved) = rig.relabel(&id, "default").await;
    assert_eq!(status, 200, "{moved}");
    assert_eq!(rig.listed(None).await, std::slice::from_ref(&id));
    assert!(rig.path("state/jobs").join(&id).join("still.png").is_file());
}

#[tokio::test]
async fn a_still_put_under_an_r18_label_takes_its_picture_along() {
    let rig = Rig::stills().await;
    let id = rig.ordered(still("窓辺で眠る猫")).await;
    rig.reaches(&id, "done").await;
    assert_eq!(rig.saved(), [format!("{id}_00001_.png")]);
    let zone = rig.label("zone", true).await;
    let (status, moved) = rig.relabel(&id, &zone).await;
    assert_eq!(status, 200, "{moved}");
    assert_eq!(moved["video"], "still.png");
    assert!(rig.saved().is_empty(), "nothing stays in ComfyUI's output");
    assert!(
        rig.path("state/r18/jobs")
            .join(&id)
            .join("still.png")
            .is_file()
    );
    let (status, ..) = rig.fetched(&format!("/api/jobs/{id}/still")).await;
    assert_eq!(status, 200);
    // and it is gone with its job
    let deleted = rig
        .http
        .delete(rig.url(&format!("/api/jobs/{id}")))
        .send()
        .await
        .unwrap();
    assert_eq!(deleted.status(), 204);
    assert!(!rig.path("state/r18/jobs").join(&id).exists());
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
    assert_eq!(job["video"], format!("tmp/{id}_00001_.png"));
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
             "looks": "A red felt hat with a wide brim sits on its head.",
             "back": "設定画の帽子をかぶせます。"},
            {"words": "毛を白くする",
             "says": "Change the fur of the cat in <image1> to white.",
             "looks": "Its whole coat is clean white.",
             "back": "毛を白くします。"},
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
async fn a_still_of_the_third_family_under_an_r18_label_lies_in_the_zone() {
    let rig = Rig::qwen().await;
    let zone = rig.label("zone", true).await;
    let form = still("猫を白くする")
        .text("label", zone.clone())
        .text("model", "画像 Q")
        .part("base", file(png(64, 36), "frame.png"));
    let id = rig.ordered(form).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(job["video"], "still.png", "taken in with its job");
    assert!(
        rig.listed(None).await.is_empty(),
        "not in the list that names no label"
    );
    assert_eq!(rig.listed(Some(&zone)).await, std::slice::from_ref(&id));
    let dir = rig.path("state").join("r18/jobs").join(&id);
    for name in ["job.json", "base.png", "still.png"] {
        assert!(dir.join(name).is_file(), "{name} lies in the zone");
    }
    assert!(!rig.path("state/jobs").join(&id).exists());
    // nothing of it is left in ComfyUI: not the still, not the picture, not the prompt
    let deadline = Instant::now() + Duration::from_secs(10);
    while !rig.saved().is_empty() || rig.uploaded().iter().any(|(_, size)| *size > 100) {
        assert!(
            Instant::now() < deadline,
            "{:?} {:?}",
            rig.saved(),
            rig.uploaded()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let prompt = job["prompt_id"].as_str().unwrap();
    assert_eq!(
        rig.history(prompt).await,
        json!({}),
        "no entry in the history"
    );
    assert!(
        rig.logged(&id).iter().all(|line| !line.contains("猫")),
        "the words stay out of the log"
    );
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
            let files = [
                format!("state/jobs/{id}"),
                format!("state/r18/jobs/{id}"),
                format!("state/left/{id}.json"),
            ];
            self.files_go(&files, deadline).await;
        }

        /// Waits until none of `names` is under the rig's directory. The note of what ComfyUI
        /// saved for takes that went (`left/`) goes last, once what it names went.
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

        /// Waits until what deleted takes of R18 labels owed ComfyUI is paid, and answers with
        /// the prompts the desk took out of its history.
        pub(super) async fn paid(&self) -> Vec<Value> {
            let deadline = Instant::now() + Duration::from_secs(20);
            while !self.files("state/r18/owed").is_empty() {
                assert!(
                    Instant::now() < deadline,
                    "still owed: {:?}",
                    self.files("state/r18/owed")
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
            let prefixes = [
                json!(format!("tmp/{stem}")),
                json!(format!("tmp-r18/{stem}")),
            ];
            let saves = |graph: &Value| {
                (graph.as_object().into_iter())
                    .flat_map(|nodes| nodes.values())
                    .any(|node| prefixes.contains(&node["inputs"]["filename_prefix"]))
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
        assert_eq!(job["video"], format!("tmp/{id}_00001_.mp4"));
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
        let saved = |n: u64| rig.path(&format!("output/tmp/{}_00001_.mp4", stem(&id, n)));
        assert!(saved(1).is_file() && saved(second).is_file());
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
        assert!(!saved(second).exists(), "its video is gone");
        assert!(saved(1).is_file(), "the other one's stays");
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
        assert!(rig.saved().is_empty(), "{:?}", rig.saved());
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
        let mut saved = rig.saved();
        saved.sort();
        assert_eq!(
            saved,
            [
                format!("{id}-t{third}_00001_.mp4"),
                format!("{id}_00001_.mp4")
            ],
            "nothing of the deleted take"
        );
        assert_eq!(rig.files(&format!("state/jobs/{id}")), ["job.json"]);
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
        assert!(
            rig.saved().is_empty(),
            "with their files: {:?}",
            rig.saved()
        );
        let kept = rig.path(&format!("state/jobs/{id}"));
        assert!(
            kept.join("first.png").is_file(),
            "while a take of it is made"
        );
        rig.clear("comfy_stop_hold");
        rig.job_goes(&id).await;
        assert!(!kept.exists());
        assert!(rig.saved().is_empty(), "{:?}", rig.saved());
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
        let study = rig.label("study", false).await;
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
        assert_eq!(
            rig.saved(),
            [format!("{id}-t{second}_00001_.mp4")],
            "the files of those that went"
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
        assert_eq!(rig.saved().len(), 1, "nothing went");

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
        let study = rig.label("study", false).await;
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
        for sent in rig.sent() {
            std::fs::remove_file(sent).unwrap();
        }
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
            let label = rig.label(name, false).await;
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
    async fn the_takes_of_a_job_of_an_r18_label_lie_in_the_zone_and_go_with_it() {
        let rig = Rig::new().await;
        let zone = rig.label("夜", true).await;
        let open = rig.label("昼", false).await;
        rig.set("hold", "");
        let id = rig
            .ordered(
                words("猫が振り向く")
                    .text("label", zone.clone())
                    .part("first", file(png(64, 36), "a.png")),
            )
            .await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        let second = rig.added(&id).await;
        // the second take waits for the GPU once the first is made
        rig.set("gpu_busy", "");
        rig.clear("hold");
        rig.take_reaches(&id, 1, "done").await;
        rig.take_reaches(&id, second, "waiting").await;
        let first_prompt = rig.take(&id, 1).await["prompt_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let deadline = Instant::now() + Duration::from_secs(10);
        while rig.history(&first_prompt).await != json!({}) {
            assert!(
                Instant::now() < deadline,
                "the first take stays in ComfyUI's history"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(
            rig.uploaded().iter().all(|(_, size)| *size >= 100),
            "the picture stays while a take of the job is to be made: {:?}",
            rig.uploaded()
        );
        rig.clear("gpu_busy");
        rig.take_reaches(&id, second, "done").await;
        let deadline = Instant::now() + Duration::from_secs(10);
        while !rig.saved().is_empty() || rig.uploaded().iter().any(|(_, size)| *size >= 100) {
            assert!(
                Instant::now() < deadline,
                "left in ComfyUI: {:?} {:?}",
                rig.saved(),
                rig.uploaded()
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let zoned = |name: &str| rig.path(&format!("state/r18/jobs/{id}/{name}"));
        assert!(zoned("video.mp4").is_file() && zoned("video-2.mp4").is_file());
        let job = rig.job(&id).await;
        assert_eq!(job["takes"][1]["video"], "video-2.mp4", "{job}");
        assert!(
            rig.listed(None).await.is_empty(),
            "out of the list that names no label"
        );
        let sample = std::fs::read(format!("{SUPPORT}/sample.mp4")).unwrap();
        assert_eq!(
            rig.bytes(&format!("/api/jobs/{id}/takes/{second}/video"))
                .await
                .1,
            sample
        );

        let (status, _) = rig.relabel(&id, &open).await;
        assert_eq!(status, 200);
        assert!(!rig.path(&format!("state/r18/jobs/{id}")).exists());
        let out = |name: &str| rig.path(&format!("state/jobs/{id}/{name}"));
        assert!(
            out("video.mp4").is_file() && out("video-2.mp4").is_file(),
            "the takes go along"
        );
        assert_eq!(
            rig.bytes(&format!("/api/jobs/{id}/takes/{second}/video"))
                .await
                .1,
            sample
        );
        let (status, _) = rig.relabel(&id, &zone).await;
        assert_eq!(status, 200);
        assert!(
            zoned("video.mp4").is_file() && zoned("video-2.mp4").is_file(),
            "and back"
        );
        assert_eq!(rig.delete_take(&id, "1").await.0, 204);
        assert!(!zoned("video.mp4").exists() && zoned("video-2.mp4").is_file());
        assert!(rig.logged("夜").is_empty(), "{:?}", rig.logged("夜"));
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let record = std::fs::read_to_string(zoned("job.json")).unwrap();
            if !record.contains("pictures_left") && !record.contains("leftovers") {
                break;
            }
            assert!(Instant::now() < deadline, "still owed: {record}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    #[tokio::test]
    async fn under_an_r18_label_what_takes_that_went_under_way_left_in_comfyui_is_taken_back() {
        let rig = Rig::new().await;
        let zone = rig.label("夜", true).await;
        let id = rig
            .ordered(
                words("猫が振り向く")
                    .text("label", zone.clone())
                    .part("first", file(png(64, 36), "a.png")),
            )
            .await;
        rig.reaches(&id, "done").await;
        let second = rig.added(&id).await;
        rig.take_reaches(&id, second, "done").await;
        let record = rig.path(&format!("state/r18/jobs/{id}/job.json"));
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
        let zoned = |name: &str| rig.path(&format!("state/r18/jobs/{id}/{name}"));
        assert!(zoned("video.mp4").is_file());
        assert!(!zoned(&format!("video-{second}.mp4")).exists());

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
        assert!(rig.saved().is_empty(), "{:?}", rig.saved());
        assert!(!rig.path(&format!("state/r18/jobs/{id}")).exists());
        assert!(rig.logged("夜").is_empty(), "{:?}", rig.logged("夜"));
    }

    #[tokio::test]
    async fn a_job_moved_with_a_take_chosen_is_changed_whole_or_not_at_all() {
        let rig = Rig::new().await;
        let shelf = rig.label("棚", false).await;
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

/// The reference pictures an order leaves in the depot, and the depot's pictures of a label.
mod refs {
    use super::*;

    /// A picture of one colour: each colour is another picture to the depot.
    pub(super) fn coloured(rgb: [u8; 3]) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbImage::from_pixel(24, 16, image::Rgb(rgb))
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    /// The first eight hex digits of the SHA-256 of `bytes`.
    pub(super) fn sha8(bytes: &[u8]) -> String {
        use sha2::Digest;
        let digest = sha2::Sha256::digest(bytes);
        format!(
            "{:08x}",
            u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]])
        )
    }

    /// What the stand-in for the depot was sent or had changed: its items, by `<source>/<path>`.
    pub(super) fn depot_items(rig: &Rig) -> serde_json::Map<String, Value> {
        let known: Value = std::fs::read(rig.path("depot_catalog.json")).map_or_else(
            |_| json!({"items": []}),
            |text| serde_json::from_slice(&text).unwrap(),
        );
        known["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                let key = format!(
                    "{}/{}",
                    item["source"].as_str().unwrap(),
                    item["path"].as_str().unwrap()
                );
                (key, item.clone())
            })
            .collect()
    }

    /// The requests the depot got, as `<method> <path>` with the query, decoded, in order.
    pub(super) fn asked(rig: &Rig) -> Vec<String> {
        rig.calls("depot")
            .iter()
            .map(|call| {
                let path = call["path"].as_str().unwrap().replace('+', " ");
                let path = reqwest::Url::parse(&format!("http://d{path}")).unwrap();
                let query = path.query().map(|query| {
                    let pairs = reqwest::Url::parse(&format!("http://d/?{query}")).unwrap();
                    let pairs: Vec<String> = pairs
                        .query_pairs()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect();
                    format!("?{}", pairs.join("&"))
                });
                let segments: Vec<String> = path
                    .path()
                    .split('/')
                    .map(|part| {
                        reqwest::Url::parse(&format!("http://d/?x={part}"))
                            .unwrap()
                            .query_pairs()
                            .next()
                            .map(|(_, v)| v.into_owned())
                            .unwrap_or_default()
                    })
                    .collect();
                format!(
                    "{} {}{}",
                    call["method"].as_str().unwrap(),
                    segments.join("/"),
                    query.unwrap_or_default()
                )
            })
            .collect()
    }

    /// Waits until job `id` has left its reference pictures in the depot, or tried to.
    pub(super) async fn filed(rig: &Rig, id: &str) -> Value {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let job = rig.job(id).await;
            if job.is_object() && job.get("filing").is_none() {
                return job;
            }
            assert!(
                Instant::now() < deadline,
                "the pictures were not sent: {job}"
            );
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    }

    /// Waits until every take of job `id` has ended.
    async fn all_ended(rig: &Rig, id: &str) -> Value {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let job = rig.job(id).await;
            let takes = job["takes"].as_array().cloned().unwrap_or_default();
            if !takes.is_empty() && takes.iter().all(|take| take["phase"] == "done") {
                return job;
            }
            assert!(Instant::now() < deadline, "the takes did not end: {job}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// The pictures the desk lists for the picker, with the query it is given.
    async fn listed(rig: &Rig, query: &str) -> (u16, Value) {
        rig.get(&format!("/api/depot/pictures{query}")).await
    }

    /// The paths of a list of pictures.
    fn paths(list: &Value) -> Vec<String> {
        list["pictures"]
            .as_array()
            .unwrap()
            .iter()
            .map(|picture| {
                format!(
                    "{}/{}",
                    picture["source"].as_str().unwrap(),
                    picture["path"].as_str().unwrap()
                )
            })
            .collect()
    }

    /// Puts a picture in the depot, as another program would have: `threejs/<name>`, under
    /// `labels`, made at `ms`.
    pub(super) fn in_depot(rig: &Rig, pictures: &[(&str, &[&str], u64, &[u8])]) {
        std::fs::create_dir_all(rig.path("depot/threejs")).unwrap();
        let mut items = Vec::new();
        for (name, labels, ms, bytes) in pictures {
            std::fs::write(rig.path(&format!("depot/threejs/{name}")), bytes).unwrap();
            items.push(json!({"kind": "image", "source": "threejs", "path": name, "modified_ms": ms,
                              "trashed_ms": null, "title": null, "labels": labels, "width": 24, "height": 16}));
        }
        rig.set("depot.json", &json!({"items": items}).to_string());
    }

    #[tokio::test]
    async fn the_reference_pictures_of_an_order_are_left_in_the_depot_under_the_name_of_its_label()
    {
        let rig = Rig::new().await;
        let label = rig.label("猫の部屋", false).await;
        let cat = coloured([200, 120, 30]);
        let apple = coloured([30, 160, 60]);
        let order = || {
            words("猫がりんごを見る")
                .text("label", label.clone())
                .part("first", file(coloured([0, 0, 200]), "始め.png"))
                .part("ref", file(cat.clone(), "猫.png"))
                .part("ref", file(apple.clone(), "りんご.png"))
        };
        let id = rig.ordered(order()).await;
        filed(&rig, &id).await;
        let items = depot_items(&rig);
        let cat_path = format!("refs/猫-{}.png", sha8(&cat));
        let apple_path = format!("refs/りんご-{}.png", sha8(&apple));
        for (path, title, bytes) in [
            (&cat_path, "猫.png", &cat),
            (&apple_path, "りんご.png", &apple),
        ] {
            let item = &items[&format!("video-desk/{path}")];
            assert_eq!(item["labels"], json!(["猫の部屋"]), "{item}");
            assert_eq!(item["title"], title, "{item}");
            let sent = std::fs::read(rig.path(&format!("depot_store/video-desk/{path}"))).unwrap();
            assert_eq!(&sent, bytes, "the picture as it was handed in");
        }
        assert_eq!(items.len(), 2, "the reference pictures only: {items:?}");
        let record =
            std::fs::read_to_string(rig.path(&format!("state/jobs/{id}/job.json"))).unwrap();
        assert!(
            !record.contains("filing"),
            "nothing is left to send: {record}"
        );

        // the same pictures again: the depot has them
        let again = rig.ordered(order()).await;
        filed(&rig, &again).await;
        assert_eq!(depot_items(&rig).len(), 2);
        let sent = |rig: &Rig| {
            asked(rig)
                .iter()
                .filter(|call| call.starts_with("PUT /api/files/"))
                .count()
        };
        assert_eq!(sent(&rig), 2, "{:?}", asked(&rig));

        // more takes of the job send nothing
        all_ended(&rig, &id).await;
        let before = rig.calls("depot").len();
        for _ in 0..3 {
            let (status, job) = rig
                .send(
                    reqwest::Method::POST,
                    &format!("/api/jobs/{id}/takes"),
                    json!({}),
                )
                .await;
            assert_eq!(status, 201, "{job}");
        }
        let job = all_ended(&rig, &id).await;
        assert_eq!(job["takes"].as_array().unwrap().len(), 4);
        assert_eq!(rig.calls("depot").len(), before, "{:?}", asked(&rig));
    }

    #[tokio::test]
    async fn a_still_leaves_its_reference_pictures_and_not_the_picture_it_changes() {
        let rig = Rig::stills().await;
        let base = coloured([10, 10, 10]);
        let cat = coloured([200, 120, 30]);
        let id = rig
            .ordered(
                words("猫を白くする")
                    .text("kind", "still")
                    .part("base", file(base, "元.png"))
                    .part("ref", file(cat.clone(), "猫.png")),
            )
            .await;
        filed(&rig, &id).await;
        let items = depot_items(&rig);
        let keys: Vec<&String> = items.keys().collect();
        assert_eq!(keys, [&format!("video-desk/refs/猫-{}.png", sha8(&cat))]);
        assert_eq!(
            items[keys[0].as_str()]["labels"],
            json!(["未分類"]),
            "the default label"
        );
    }

    #[tokio::test]
    async fn a_picture_from_the_depot_is_given_the_label_where_it_is() {
        let rig = Rig::new().await;
        let office = coloured([90, 90, 200]);
        in_depot(&rig, &[("office.png", &["背景"], 2, &office)]);
        let label = rig.label("猫の部屋", false).await;
        let id = rig
            .ordered(
                words("猫が執務室にいる")
                    .text("label", label)
                    .text("ref", "depot:threejs/office.png"),
            )
            .await;
        filed(&rig, &id).await;
        let calls = asked(&rig);
        assert!(
            calls.contains(&"PATCH /api/items/threejs/office.png".to_owned()),
            "{calls:?}"
        );
        assert!(
            !calls.iter().any(|call| call.starts_with("PUT ")),
            "no copy: {calls:?}"
        );
        let patched = rig
            .calls("depot")
            .into_iter()
            .find(|call| call["method"] == "PATCH")
            .unwrap();
        assert_eq!(patched["body"], json!({"add_labels": ["猫の部屋"]}));
        assert_eq!(
            depot_items(&rig)["threejs/office.png"]["labels"],
            json!(["背景", "猫の部屋"])
        );

        // used again from the job, under another label: the same item
        let again = rig
            .ordered(words("猫が座る").text("ref", format!("job:{id}/ref1.png")))
            .await;
        filed(&rig, &again).await;
        assert!(
            !asked(&rig).iter().any(|call| call.starts_with("PUT ")),
            "{:?}",
            asked(&rig)
        );
        assert_eq!(
            depot_items(&rig)["threejs/office.png"]["labels"],
            json!(["背景", "猫の部屋", "未分類"])
        );
    }

    #[tokio::test]
    async fn a_file_that_names_the_depot_item_it_came_from_gives_that_item_the_label_and_no_copy() {
        let rig = Rig::new().await;
        let office = coloured([90, 90, 200]);
        in_depot(&rig, &[("office.png", &["背景"], 2, &office)]);
        let label = rig.label("猫の部屋", false).await;
        // the picture as the page holds it: a copy, with the item it came from
        let id = rig
            .ordered(
                words("猫が執務室にいる")
                    .text("label", label)
                    .part("ref", file(office.clone(), "office.png"))
                    .text("ref_depot", "threejs/office.png")
                    .part("ref", file(coloured([200, 120, 30]), "猫.png")),
            )
            .await;
        let job = filed(&rig, &id).await;
        assert_eq!(
            job["pictures"]["refs"][0]["depot"], "threejs/office.png",
            "{job}"
        );
        assert_eq!(job["pictures"]["refs"][0]["name"], "office.png");
        assert_eq!(
            job["pictures"]["refs"][1].get("depot"),
            None,
            "the file after it is one of its own: {job}"
        );
        let calls = asked(&rig);
        assert!(
            calls.contains(&"PATCH /api/items/threejs/office.png".to_owned()),
            "{calls:?}"
        );
        let puts: Vec<&String> = calls
            .iter()
            .filter(|call| call.starts_with("PUT /api/files/"))
            .collect();
        assert_eq!(puts.len(), 1, "the other picture alone: {calls:?}");
        assert!(puts[0].contains("猫-"), "{calls:?}");
        assert_eq!(
            depot_items(&rig)["threejs/office.png"]["labels"],
            json!(["背景", "猫の部屋"])
        );
        assert!(
            !depot_items(&rig)
                .keys()
                .any(|key| key.starts_with("video-desk/refs/office-")),
            "no copy of it: {:?}",
            depot_items(&rig)
        );
    }

    #[tokio::test]
    async fn under_an_r18_label_the_depots_label_is_made_r18_before_the_picture_is_sent_into_the_zone()
     {
        let rig = Rig::new().await;
        let zone = rig.label("別室", true).await;
        let cat = coloured([200, 120, 30]);
        let id = rig
            .ordered(
                words("猫が振り向く")
                    .text("label", zone)
                    .part("ref", file(cat.clone(), "猫.png")),
            )
            .await;
        filed(&rig, &id).await;
        let path = format!("r18/refs/猫-{}.png", sha8(&cat));
        let calls = asked(&rig);
        let marked = calls.iter().position(|call| call == "PUT /api/labels/別室");
        let sent = calls.iter().position(|call| {
            call == &format!("PUT /api/files/video-desk/{path}?label=別室&title=猫.png&zone=r18")
        });
        assert!(
            marked.is_some() && sent.is_some() && marked < sent,
            "first the label: {calls:?}"
        );
        assert_eq!(
            calls[0], "PUT /api/labels/別室",
            "before anything else: {calls:?}"
        );
        assert_eq!(rig.depot_labels().await["別室"], true);
        assert_eq!(
            depot_items(&rig)[&format!("video-desk/{path}")]["labels"],
            json!(["別室"])
        );
        // not in the list that names no label
        let (_, open) = rig
            .http
            .get(format!("http://127.0.0.1:{}/api/items", rig.depot))
            .send()
            .await
            .map(|r| (0, r))
            .unwrap();
        let open: Value = open.json().await.unwrap();
        assert_eq!(open["items"], json!([]), "{open}");
        assert!(
            rig.logged(&id)
                .iter()
                .all(|line| !line.contains("猫") && !line.contains("別室")),
            "{:?}",
            rig.logged(&id)
        );
    }

    #[tokio::test]
    async fn under_an_r18_label_a_picture_from_the_depot_is_copied_into_the_zone_and_left_where_it_was()
     {
        let rig = Rig::new().await;
        let office = coloured([90, 90, 200]);
        in_depot(&rig, &[("office.png", &["背景"], 2, &office)]);
        let zone = rig.label("別室", true).await;
        let id = rig
            .ordered(
                words("猫が執務室にいる")
                    .text("label", zone.clone())
                    .text("ref", "depot:threejs/office.png"),
            )
            .await;
        filed(&rig, &id).await;
        let calls = asked(&rig);
        assert!(
            !calls.iter().any(|call| call.starts_with("PATCH ")),
            "the item keeps its labels: {calls:?}"
        );
        let copy = format!("r18/refs/office-{}.png", sha8(&office));
        assert!(
            calls.contains(&format!(
                "PUT /api/files/video-desk/{copy}?label=別室&title=office.png&zone=r18"
            )),
            "{calls:?}"
        );
        let items = depot_items(&rig);
        assert!(
            !items.contains_key("threejs/office.png"),
            "untouched: {items:?}"
        );

        // the copy, chosen again under the label, is the one item
        let again = rig
            .ordered(
                words("猫が座る")
                    .text("label", zone)
                    .text("ref", format!("depot:video-desk/{copy}")),
            )
            .await;
        filed(&rig, &again).await;
        let puts = asked(&rig)
            .iter()
            .filter(|call| call.starts_with("PUT /api/files/"))
            .count();
        assert_eq!(puts, 1, "{:?}", asked(&rig));
    }

    #[tokio::test]
    async fn without_a_depot_nothing_is_sent() {
        let rig = Rig::set_up(Setup {
            depot: false,
            ..Setup::default()
        })
        .await;
        let id = rig
            .ordered(words("猫が振り向く").part("ref", file(coloured([200, 120, 30]), "猫.png")))
            .await;
        let job = rig.reaches(&id, "done").await;
        assert!(job.get("filing").is_none(), "{job}");
        assert!(rig.calls("depot").is_empty());
    }

    #[tokio::test]
    async fn an_order_without_reference_pictures_sends_nothing() {
        let rig = Rig::new().await;
        let id = rig
            .ordered(words("猫が振り向く").part("first", file(coloured([200, 120, 30]), "猫.png")))
            .await;
        let job = rig.reaches(&id, "done").await;
        assert!(job.get("filing").is_none(), "{job}");
        assert!(rig.calls("depot").is_empty(), "{:?}", asked(&rig));
    }

    #[tokio::test]
    async fn a_depot_that_refuses_or_does_not_answer_holds_up_nothing_and_is_said_in_the_log() {
        let rig = Rig::new().await;
        let cat = coloured([200, 120, 30]);
        let order = || words("猫が振り向く").part("ref", file(cat.clone(), "猫.png"));
        rig.set("depot_full", "");
        let id = rig.ordered(order()).await;
        rig.reaches(&id, "done").await;
        filed(&rig, &id).await;
        let said = rig.logged(&id);
        assert!(
            said.iter().any(|line| line.contains("WARN")
                && beyond(line, "reference pictures were not left in the depot").contains("500")),
            "{said:?}"
        );
        assert!(depot_items(&rig).is_empty());
        let record =
            std::fs::read_to_string(rig.path(&format!("state/jobs/{id}/job.json"))).unwrap();
        assert!(!record.contains("filing"), "tried once: {record}");

        // the picture used again, once the depot takes it
        rig.clear("depot_full");
        let again = rig.ordered(order()).await;
        filed(&rig, &again).await;
        assert_eq!(depot_items(&rig).len(), 1);

        // a depot that does not answer
        rig.set("depot_down", "");
        let lost = rig.ordered(order()).await;
        rig.reaches(&lost, "done").await;
        filed(&rig, &lost).await;
        let said = rig.logged(&lost);
        assert!(
            said.iter()
                .any(|line| line.contains("WARN") && line.contains("the depot did not answer")),
            "{said:?}"
        );
    }

    #[tokio::test]
    async fn the_depots_pictures_of_a_label_are_those_under_its_name_there() {
        let rig = Rig::new().await;
        let picture = coloured([90, 90, 200]);
        in_depot(
            &rig,
            &[
                ("office.png", &["猫の部屋"], 3, &picture),
                ("night.png", &["背景"], 2, &picture),
                ("door.png", &["猫の部屋", "背景"], 1, &picture),
            ],
        );
        let label = rig.label("猫の部屋", false).await;
        let (status, all) = listed(&rig, "").await;
        assert_eq!(status, 200, "{all}");
        assert_eq!(
            paths(&all),
            [
                "threejs/office.png",
                "threejs/night.png",
                "threejs/door.png"
            ],
            "as before"
        );
        assert!(asked(&rig).contains(&"GET /api/items".to_owned()));
        // the depot's label is made by an order with a reference picture
        rig.set(
            "depot_catalog.json",
            &json!({"labels": {"猫の部屋": false, "背景": false}, "items": []}).to_string(),
        );
        let (status, mine) = listed(&rig, &format!("?label={label}&from={label}")).await;
        assert_eq!(status, 200, "{mine}");
        assert_eq!(paths(&mine), ["threejs/office.png", "threejs/door.png"]);
        assert!(
            asked(&rig).contains(&"GET /api/items?label=猫の部屋".to_owned()),
            "{:?}",
            asked(&rig)
        );
        let (_, other) = listed(&rig, "?label=default").await;
        assert_eq!(
            other["pictures"],
            json!([]),
            "a label the depot does not have: {other}"
        );
        let (status, _) = listed(&rig, "?label=20990101-000000-0000").await;
        assert_eq!(status, 404);
        let (status, _) = listed(&rig, &format!("?label={label}&from=20990101-000000-0000")).await;
        assert_eq!(status, 404);
    }

    #[tokio::test]
    async fn an_ordinary_label_lists_no_picture_of_an_r18_one() {
        let rig = Rig::new().await;
        let picture = coloured([90, 90, 200]);
        in_depot(
            &rig,
            &[
                ("office.png", &["別室"], 1, &picture),
                ("day.png", &["猫の部屋"], 2, &picture),
            ],
        );
        rig.set(
            "depot_catalog.json",
            &json!({"labels": {"別室": true, "猫の部屋": true}, "items": []}).to_string(),
        );
        let open = rig.label("猫の部屋", false).await;
        let zone = rig.label("別室", true).await;
        let (status, refused) = listed(&rig, &format!("?label={zone}&from={open}")).await;
        assert_eq!(status, 400, "{refused}");
        assert_eq!(refused["error"], "label_zoned");
        let (status, zoned) = listed(&rig, &format!("?label={zone}&from={zone}")).await;
        assert_eq!(status, 200, "{zoned}");
        assert_eq!(
            paths(&zoned),
            ["threejs/office.png"],
            "under the R18 label itself"
        );
        let (status, _) = listed(&rig, &format!("?label={open}&from={zone}")).await;
        assert_eq!(status, 200, "the others, under an R18 label");
        // a label that is ordinary here and R18 in the depot
        let (_, mine) = listed(&rig, &format!("?label={open}&from={open}")).await;
        assert_eq!(mine["pictures"], json!([]), "{mine}");
        assert!(
            !asked(&rig).contains(&"GET /api/items?label=猫の部屋".to_owned()),
            "the depot's zone is not asked for: {:?}",
            asked(&rig)
        );
    }
}

/// A label made R18 takes what was written to the depot under its name, and the reference
/// pictures left there, into the depot's zone.
mod zoning {
    use super::refs::{asked, coloured, filed, in_depot, sha8};
    use super::*;

    /// Makes a label R18, or ordinary, and answers with the label.
    pub(super) async fn make_r18(rig: &Rig, id: &str, r18: bool) -> Value {
        let path = format!("/api/labels/{id}");
        let (status, label) = rig
            .send(reqwest::Method::PATCH, &path, json!({"r18": r18}))
            .await;
        assert_eq!(status, 200, "{label}");
        label
    }

    /// What label `id` still owes the depot, as the list of the labels says.
    async fn owed(rig: &Rig, id: &str) -> Value {
        let labels = rig.labels().await;
        let label = labels.iter().find(|label| label["id"] == id).unwrap();
        label["depot_mark"].clone()
    }

    /// Waits until label `id` owes the depot nothing.
    pub(super) async fn settled(rig: &Rig, id: &str) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let owed = owed(rig, id).await;
            if owed.is_null() {
                return;
            }
            assert!(Instant::now() < deadline, "still owed: {owed}");
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    }

    /// Waits until the depot failed label `id`, and answers with why.
    pub(super) async fn failed(rig: &Rig, id: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let owed = owed(rig, id).await;
            if let Some(why) = owed["failure"].as_str() {
                return why.to_owned();
            }
            assert!(Instant::now() < deadline, "no failure: {owed}");
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    }

    /// The items the stand-in for the depot lists, as `<source>/<path>`: those outside its
    /// zone, or with `label` those under that label.
    pub(super) async fn depot_list(rig: &Rig, label: Option<&str>) -> Vec<String> {
        let mut url =
            reqwest::Url::parse(&format!("http://127.0.0.1:{}/api/items", rig.depot)).unwrap();
        if let Some(label) = label {
            url.query_pairs_mut().append_pair("label", label);
        }
        let list: Value = rig
            .http
            .get(url)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let items = list["items"].as_array().unwrap().iter();
        let mut listed: Vec<String> = items
            .map(|item| {
                format!(
                    "{}/{}",
                    item["source"].as_str().unwrap(),
                    item["path"].as_str().unwrap()
                )
            })
            .collect();
        listed.sort();
        listed
    }

    /// How often the depot was asked to make a label what it is: `PUT /api/labels/…`.
    pub(super) fn marks(rig: &Rig) -> usize {
        let asked = asked(rig);
        asked
            .iter()
            .filter(|call| call.starts_with("PUT /api/labels/"))
            .count()
    }

    /// A label under which a video was written out and a reference picture of a file left, in
    /// the depot: its id, and the name of the picture there.
    pub(super) async fn sent_under(rig: &Rig, name: &str) -> (String, String) {
        let label = rig.label(name, false).await;
        let cat = coloured([200, 120, 30]);
        let id = rig
            .ordered(
                words("猫が振り向く")
                    .text("label", label.clone())
                    .part("ref", file(cat.clone(), "猫.png")),
            )
            .await;
        rig.reaches(&id, "done").await;
        filed(rig, &id).await;
        (label, format!("video-desk/refs/猫-{}.png", sha8(&cat)))
    }

    #[tokio::test]
    async fn what_a_label_wrote_and_left_in_the_depot_goes_into_its_zone_when_the_label_is_made_r18()
     {
        let rig = Rig::new().await;
        // a picture another program put there, chosen from the depot as a reference picture
        in_depot(&rig, &[("office.png", &[], 1, &coloured([90, 90, 200]))]);
        let (label, picture) = sent_under(&rig, "猫の部屋").await;
        let id = rig
            .ordered(
                words("猫が執務室にいる")
                    .text("label", label.clone())
                    .text("ref", "depot:threejs/office.png"),
            )
            .await;
        rig.reaches(&id, "done").await;
        filed(&rig, &id).await;
        let (status, started) = rig.export(&label).await;
        assert_eq!(status, 202, "{started}");
        rig.exported(&label, "done").await;
        let ours = depot_list(&rig, Some("猫の部屋")).await;
        assert_eq!(ours.len(), 3, "{ours:?}");
        assert!(ours.contains(&picture) && ours.contains(&"threejs/office.png".to_owned()));
        let video = ours
            .iter()
            .find(|item| !item.contains("/refs/") && item.starts_with("video-desk/"))
            .unwrap()
            .clone();
        let outside = depot_list(&rig, None).await;
        assert!(
            ours.iter().all(|item| outside.contains(item)),
            "{outside:?}"
        );

        let before = asked(&rig).len();
        let changed = make_r18(&rig, &label, true).await;
        assert_eq!(changed["r18"], true);
        assert_eq!(
            changed["depot_mark"],
            json!({"name": "猫の部屋", "failure": null}),
            "the depot is still to be told"
        );
        settled(&rig, &label).await;
        assert_eq!(
            asked(&rig)[before..],
            ["GET /api/labels", "PUT /api/labels/猫の部屋"],
            "the depot's label of that name is made R18"
        );
        let put = rig.calls("depot").into_iter().last().unwrap();
        assert_eq!(put["body"], json!({"r18": true}));
        assert_eq!(rig.depot_labels().await["猫の部屋"], true);
        // gone from the list that names no label, there under the label's own name
        let outside = depot_list(&rig, None).await;
        for item in [&video, &picture, &"threejs/office.png".to_owned()] {
            assert!(!outside.contains(item), "{item} in {outside:?}");
        }
        assert_eq!(depot_list(&rig, Some("猫の部屋")).await, ours);
    }

    #[tokio::test]
    async fn a_label_the_depot_does_not_have_or_has_made_r18_is_asked_nothing_more() {
        let rig = Rig::new().await;
        let quiet = rig.label("静かな部屋", false).await;
        let before = asked(&rig).len();
        make_r18(&rig, &quiet, true).await;
        settled(&rig, &quiet).await;
        assert_eq!(asked(&rig)[before..], ["GET /api/labels"]);
        assert_eq!(
            rig.depot_labels().await.get("静かな部屋"),
            None,
            "no empty R18 label is made"
        );

        rig.set(
            "depot_catalog.json",
            &json!({"labels": {"別室": true}, "items": []}).to_string(),
        );
        let zoned = rig.label("別室", false).await;
        let before = asked(&rig).len();
        make_r18(&rig, &zoned, true).await;
        settled(&rig, &zoned).await;
        assert_eq!(
            asked(&rig)[before..],
            ["GET /api/labels"],
            "R18 there already"
        );
        // added as an R18 label, or renamed: nothing to make R18
        let added = rig.label("夜の部屋", true).await;
        assert_eq!(owed(&rig, &added).await, Value::Null);
        let (status, _) = rig
            .send(
                reqwest::Method::PATCH,
                &format!("/api/labels/{quiet}"),
                json!({"name": "静かな部屋 2"}),
            )
            .await;
        assert_eq!(status, 200);
        assert_eq!(owed(&rig, &quiet).await, Value::Null);
        assert_eq!(marks(&rig), 0);
    }

    #[tokio::test]
    async fn a_depot_that_refuses_is_asked_again_and_the_label_is_r18_meanwhile() {
        let rig = Rig::new().await;
        let (label, picture) = sent_under(&rig, "猫の部屋").await;
        let job = rig.listed(Some(&label)).await[0].clone();
        rig.set("depot_label_refused", "");
        let changed = make_r18(&rig, &label, true).await;
        assert_eq!(changed["r18"], true, "the change is made");
        let why = failed(&rig, &label).await;
        assert!(why.contains("HTTP 500"), "{why}");
        assert!(
            rig.path(&format!("state/r18/jobs/{job}/job.json"))
                .is_file(),
            "the jobs are in the zone"
        );
        assert!(!rig.listed(None).await.contains(&job));
        let said = rig.logged(&label);
        assert!(
            said.iter()
                .any(|line| line.contains("WARN") && line.contains("not made R18")),
            "{said:?}"
        );
        assert!(
            !said
                .iter()
                .any(|line| line.contains("HTTP 500") || line.contains("catalog")),
            "the reason is on the label, not in the log: {said:?}"
        );
        assert!(depot_list(&rig, None).await.contains(&picture));

        // the depot answers again: asked again by itself
        rig.clear("depot_label_refused");
        settled(&rig, &label).await;
        assert_eq!(rig.depot_labels().await["猫の部屋"], true);
        assert!(!depot_list(&rig, None).await.contains(&picture));
        let said = rig.logged(&label);
        assert!(
            said.iter()
                .any(|line| line.contains("INFO") && line.contains("made R18")),
            "{said:?}"
        );
    }

    #[tokio::test]
    async fn a_depot_that_does_not_answer_is_asked_again_once_it_does() {
        let mut rig = Rig::new().await;
        let (label, picture) = sent_under(&rig, "猫の部屋").await;
        // the depot closes the connection without an answer
        rig.set("depot_down", "");
        make_r18(&rig, &label, true).await;
        let why = failed(&rig, &label).await;
        assert!(why.contains("did not answer"), "{why}");
        assert!(why.contains("closed"), "and why: {why}");
        // and once it answers again after a restart: what is owed is still owed
        rig.stop_server();
        rig.clear("depot_down");
        rig.start_server().await;
        settled(&rig, &label).await;
        assert_eq!(rig.depot_labels().await["猫の部屋"], true);
        assert!(!depot_list(&rig, None).await.contains(&picture));
    }

    #[tokio::test]
    async fn a_label_made_ordinary_again_before_the_depot_took_it_owes_the_depot_nothing() {
        let rig = Rig::new().await;
        let (label, picture) = sent_under(&rig, "猫の部屋").await;
        rig.set("depot_label_refused", "");
        make_r18(&rig, &label, true).await;
        failed(&rig, &label).await;
        let open = make_r18(&rig, &label, false).await;
        assert_eq!(open["depot_mark"], Value::Null);
        assert_eq!(owed(&rig, &label).await, Value::Null);
        rig.clear("depot_label_refused");
        let refused = marks(&rig);
        tokio::time::sleep(Duration::from_millis(2500)).await;
        assert_eq!(marks(&rig), refused, "{:?}", asked(&rig));
        assert_eq!(rig.depot_labels().await["猫の部屋"], false);
        assert!(depot_list(&rig, None).await.contains(&picture));
        let kept = std::fs::read_to_string(rig.path("state/labels.json")).unwrap();
        assert!(!kept.contains("depot_mark"), "{kept}");
    }

    #[tokio::test]
    async fn a_label_made_ordinary_while_the_depot_is_asked_is_left_ordinary_there() {
        let rig = Rig::new().await;
        let (label, picture) = sent_under(&rig, "猫の部屋").await;
        rig.set("depot_labels_hold", "");
        let before = asked(&rig).len();
        make_r18(&rig, &label, true).await;
        let deadline = Instant::now() + Duration::from_secs(20);
        while !asked(&rig)[before..].contains(&"GET /api/labels".to_owned()) {
            assert!(Instant::now() < deadline, "{:?}", asked(&rig));
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        make_r18(&rig, &label, false).await;
        rig.clear("depot_labels_hold");
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(marks(&rig), 0, "{:?}", asked(&rig));
        assert_eq!(rig.depot_labels().await["猫の部屋"], false);
        assert!(depot_list(&rig, None).await.contains(&picture));
    }

    #[tokio::test]
    async fn without_a_depot_a_label_made_r18_asks_nothing_and_fails_nothing() {
        let rig = Rig::set_up(Setup {
            depot: false,
            ..Setup::default()
        })
        .await;
        let label = rig.label("猫の部屋", false).await;
        let changed = make_r18(&rig, &label, true).await;
        assert_eq!(changed["r18"], true);
        assert_eq!(changed["depot_mark"], Value::Null);
        assert_eq!(owed(&rig, &label).await, Value::Null);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(rig.calls("depot").is_empty());
        let kept = std::fs::read_to_string(rig.path("state/labels.json")).unwrap();
        assert!(!kept.contains("depot_mark"), "{kept}");
    }
}

/// A label renamed: the depot's label of the old name gets the new one.
mod renaming {
    use super::refs::asked;
    use super::zoning::{depot_list, sent_under};
    use super::*;

    /// Renames label `id`, and with `r18` makes it R18 or not as well; answers with the label.
    pub(super) async fn rename(rig: &Rig, id: &str, name: &str, r18: Option<bool>) -> Value {
        let mut change = json!({ "name": name });
        if let Some(r18) = r18 {
            change["r18"] = r18.into();
        }
        let path = format!("/api/labels/{id}");
        let (status, label) = rig.send(reqwest::Method::PATCH, &path, change).await;
        assert_eq!(status, 200, "{label}");
        label
    }

    /// What label `id` still owes the depot for a rename, as the list of the labels says.
    async fn owed(rig: &Rig, id: &str) -> Value {
        let labels = rig.labels().await;
        let label = labels.iter().find(|label| label["id"] == id).unwrap();
        label["depot_rename"].clone()
    }

    /// Waits until label `id` owes the depot no rename.
    pub(super) async fn settled(rig: &Rig, id: &str) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let owed = owed(rig, id).await;
            if owed.is_null() {
                return;
            }
            assert!(Instant::now() < deadline, "still owed: {owed}");
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    }

    /// Waits until the depot failed the rename of label `id`, and answers with what it owes.
    pub(super) async fn failed(rig: &Rig, id: &str) -> Value {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let owed = owed(rig, id).await;
            if owed["failure"].is_string() {
                return owed;
            }
            assert!(Instant::now() < deadline, "no failure: {owed}");
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    }

    /// The renames of labels the depot was asked for, with what was sent.
    fn relabels(rig: &Rig) -> Vec<(String, Value)> {
        let calls = rig.calls("depot");
        let paths = asked(rig);
        paths
            .into_iter()
            .zip(calls)
            .filter(|(path, _)| path.starts_with("PATCH /api/labels/"))
            .map(|(path, call)| (path, call["body"].clone()))
            .collect()
    }

    /// Puts the depot's labels, with whether each is R18.
    fn depot_has(rig: &Rig, labels: &Value) {
        rig.set(
            "depot_catalog.json",
            &json!({"labels": labels, "items": []}).to_string(),
        );
    }

    #[tokio::test]
    async fn the_depot_renames_its_label_of_the_old_name_and_the_picker_finds_what_was_left_there()
    {
        let rig = Rig::new().await;
        let (label, picture) = sent_under(&rig, "猫の部屋").await;
        let before = asked(&rig).len();
        let renamed = rename(&rig, &label, "犬の部屋", None).await;
        assert_eq!(renamed["name"], "犬の部屋");
        settled(&rig, &label).await;
        assert_eq!(
            asked(&rig)[before..],
            ["GET /api/labels", "PATCH /api/labels/猫の部屋"]
        );
        assert_eq!(
            relabels(&rig),
            [(
                "PATCH /api/labels/猫の部屋".to_owned(),
                json!({"name": "犬の部屋"})
            )]
        );
        assert_eq!(rig.depot_labels().await, json!({"犬の部屋": false}));
        assert_eq!(
            depot_list(&rig, Some("犬の部屋")).await,
            std::slice::from_ref(&picture)
        );
        // the picker's list of the label's own pictures
        let path = format!("/api/depot/pictures?label={label}&from={label}");
        let (status, list) = rig.get(&path).await;
        assert_eq!(status, 200, "{list}");
        assert!(
            list.to_string().contains(&picture["video-desk/".len()..]),
            "{list}"
        );
        let kept = std::fs::read_to_string(rig.path("state/labels.json")).unwrap();
        assert!(!kept.contains("depot_rename"), "{kept}");
    }

    #[tokio::test]
    async fn the_depot_is_asked_no_rename_without_the_old_name_or_another_name_there() {
        let rig = Rig::new().await;
        // the depot has no label of the old name
        let quiet = rig.label("静かな部屋", false).await;
        let before = asked(&rig).len();
        rename(&rig, &quiet, "静かな居間", None).await;
        settled(&rig, &quiet).await;
        assert_eq!(asked(&rig)[before..], ["GET /api/labels"]);
        // R18 alone, or nothing, changed
        rename(&rig, &quiet, "静かな居間", Some(true)).await;
        let (status, _) = rig
            .send(
                reqwest::Method::PATCH,
                &format!("/api/labels/{quiet}"),
                json!({}),
            )
            .await;
        assert_eq!(status, 200);
        // a name the depot writes as it was
        depot_has(&rig, &json!({"a，b": false}));
        let comma = rig.label("a,b", false).await;
        let changed = rename(&rig, &comma, "a，b", None).await;
        assert_eq!(changed["depot_rename"], Value::Null);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(relabels(&rig), []);
        // and one it writes otherwise: under the depot's names
        rename(&rig, &comma, ".", None).await;
        settled(&rig, &comma).await;
        assert_eq!(
            relabels(&rig),
            [("PATCH /api/labels/a，b".to_owned(), json!({"name": "．"}))]
        );
    }

    #[tokio::test]
    async fn a_label_of_the_new_name_is_merged_and_the_zone_keeps_what_it_holds() {
        let rig = Rig::new().await;
        depot_has(
            &rig,
            &json!({"朝": false, "昼": false, "夕": false, "夜": true}),
        );
        let morning = rig.label("朝", false).await;
        rename(&rig, &morning, "昼", None).await;
        settled(&rig, &morning).await;
        // the new name is R18 in the depot
        let evening = rig.label("夕", false).await;
        rename(&rig, &evening, "夜", None).await;
        settled(&rig, &evening).await;
        assert_eq!(
            relabels(&rig),
            [
                ("PATCH /api/labels/朝".to_owned(), json!({"name": "昼"})),
                (
                    "PATCH /api/labels/夕".to_owned(),
                    json!({"name": "夜", "r18": true})
                ),
            ]
        );
        assert_eq!(
            rig.depot_labels().await,
            json!({"昼": false, "夜": true}),
            "merged"
        );
    }

    #[tokio::test]
    async fn an_r18_label_renamed_or_renamed_as_it_is_made_r18_is_renamed_into_the_zone() {
        let rig = Rig::new().await;
        depot_has(&rig, &json!({"棚": true, "箱": false}));
        let shelf = rig.label("棚", true).await;
        rename(&rig, &shelf, "戸棚", None).await;
        settled(&rig, &shelf).await;
        // renamed and made R18 at once: R18 first, then renamed as R18
        let (label, picture) = sent_under(&rig, "猫の部屋").await;
        let before = asked(&rig).len();
        rename(&rig, &label, "犬の部屋", Some(true)).await;
        settled(&rig, &label).await;
        super::zoning::settled(&rig, &label).await;
        let calls: Vec<String> = asked(&rig)[before..]
            .iter()
            .filter(|call| !call.starts_with("GET "))
            .cloned()
            .collect();
        assert_eq!(
            calls,
            ["PUT /api/labels/猫の部屋", "PATCH /api/labels/猫の部屋"]
        );
        assert_eq!(
            relabels(&rig),
            [
                (
                    "PATCH /api/labels/棚".to_owned(),
                    json!({"name": "戸棚", "r18": true})
                ),
                (
                    "PATCH /api/labels/猫の部屋".to_owned(),
                    json!({"name": "犬の部屋", "r18": true})
                ),
            ]
        );
        let labels = rig.depot_labels().await;
        assert_eq!(labels["戸棚"], true);
        assert_eq!(labels["犬の部屋"], true);
        assert!(!depot_list(&rig, None).await.contains(&picture));
    }

    #[tokio::test]
    async fn a_depot_that_refuses_is_asked_again_with_the_newest_name() {
        let rig = Rig::new().await;
        let (label, picture) = sent_under(&rig, "猫の部屋").await;
        rig.set("depot_label_refused", "");
        let renamed = rename(&rig, &label, "犬の部屋", None).await;
        assert_eq!(renamed["name"], "犬の部屋", "the change is made");
        let owed = failed(&rig, &label).await;
        assert_eq!(owed["name"], "猫の部屋");
        assert!(
            owed["failure"].as_str().unwrap().contains("HTTP 500"),
            "{owed}"
        );
        let said = rig.logged(&label);
        assert!(
            said.iter()
                .any(|line| line.contains("WARN") && line.contains("not renamed")),
            "{said:?}"
        );
        // renamed once more before the depot took it
        rename(&rig, &label, "鳥の部屋", None).await;
        rig.clear("depot_label_refused");
        settled(&rig, &label).await;
        assert_eq!(rig.depot_labels().await, json!({"鳥の部屋": false}));
        assert_eq!(depot_list(&rig, Some("鳥の部屋")).await, [picture]);
    }

    #[tokio::test]
    async fn a_rename_the_desk_was_killed_before_is_done_once_it_starts_again() {
        let mut rig = Rig::new().await;
        let (label, picture) = sent_under(&rig, "猫の部屋").await;
        // the depot does not answer, then the desk is killed while it asks again
        rig.set("depot_down", "");
        rename(&rig, &label, "犬の部屋", None).await;
        let owed = failed(&rig, &label).await;
        assert!(
            owed["failure"].as_str().unwrap().contains("did not answer"),
            "{owed}"
        );
        let kept = std::fs::read_to_string(rig.path("state/labels.json")).unwrap();
        assert!(kept.contains(r#""depot_rename":["猫の部屋"]"#), "{kept}");
        rig.kill_server(KILL);
        rig.clear("depot_down");
        rig.start_server().await;
        settled(&rig, &label).await;
        assert_eq!(relabels(&rig).len(), 1, "{:?}", asked(&rig));
        assert_eq!(depot_list(&rig, Some("犬の部屋")).await, [picture]);
    }

    #[tokio::test]
    async fn without_a_depot_a_renamed_label_asks_nothing() {
        let rig = Rig::set_up(Setup {
            depot: false,
            ..Setup::default()
        })
        .await;
        let label = rig.label("猫の部屋", false).await;
        let renamed = rename(&rig, &label, "犬の部屋", None).await;
        assert_eq!(renamed["name"], "犬の部屋");
        assert_eq!(renamed["depot_rename"], Value::Null);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(rig.calls("depot").is_empty());
        let kept = std::fs::read_to_string(rig.path("state/labels.json")).unwrap();
        assert!(!kept.contains("depot_rename"), "{kept}");
    }
}

/// The pictures an order names where they lie, an earlier job, its still or the depot: those
/// of the zone go into orders, and into the prompts written for them, under R18 labels alone.
mod named {
    use super::refs::{asked, coloured, filed, in_depot, sha8};
    use super::*;

    /// What an answer says of a refusal: the status, the error and the slot.
    fn said((status, said): (u16, Value)) -> (u16, Value, Value) {
        (status, said["error"].clone(), said["slot"].clone())
    }

    /// The refusal of the picture of `slot` that would leave the zone.
    fn zoned(slot: &str) -> (u16, Value, Value) {
        (400, json!("label_zoned"), json!(slot))
    }

    /// `form` under label `label`, or under none.
    fn under(form: Form, label: Option<&str>) -> Form {
        match label {
            Some(label) => form.text("label", label.to_owned()),
            None => form,
        }
    }

    /// A video and a still made under label `label`: the ids of their jobs. The video has a
    /// first picture and a reference picture.
    async fn made_under(rig: &Rig, label: &str) -> (String, String) {
        let video = rig
            .ordered(
                words("灯台に明かりが灯る")
                    .text("label", label.to_owned())
                    .part("first", file(coloured([0, 0, 200]), "始め.png"))
                    .part("ref", file(coloured([200, 120, 30]), "灯台.png")),
            )
            .await;
        let still = rig
            .ordered(still("灯台を描く").text("label", label.to_owned()))
            .await;
        rig.reaches(&video, "done").await;
        rig.reaches(&still, "done").await;
        filed(rig, &video).await;
        (video, still)
    }

    /// Orders that name the pictures of video `video` and still `made`, with the slot each
    /// names one in. A file of the job or a take that is not there is named as one that is:
    /// from outside the zone, nothing tells what it holds.
    fn reaching_in(video: &str, made: &str) -> Vec<(Form, &'static str)> {
        vec![
            (
                words("猫が振り向く").text("first", format!("job:{video}/first.png")),
                "first",
            ),
            (
                words("猫が振り向く")
                    .part("first", file(png(64, 36), "a.png"))
                    .text("ref", format!("job:{video}/ref1.png")),
                "ref1",
            ),
            (
                words("猫が振り向く").text("last", format!("job:{video}/nothing.png")),
                "last",
            ),
            (
                still("猫を白くする").text("base", format!("still:{made}")),
                "base",
            ),
            (
                still("猫を白くする").text("base", format!("still:{made}/1")),
                "base",
            ),
            (
                still("猫を白くする")
                    .part("base", file(png(64, 36), "a.png"))
                    .text("ref", format!("still:{made}/9")),
                "ref1",
            ),
        ]
    }

    #[tokio::test]
    async fn a_picture_of_an_r18_label_is_refused_to_an_ordinary_order() {
        let rig = Rig::stills().await;
        let zone = rig.label("別室", true).await;
        let open = rig.label("猫の部屋", false).await;
        let (video, made) = made_under(&rig, &zone).await;
        let jobs = rig.files("state/jobs");
        let asked_llm = rig.posts("llm", "/v1/chat/completions").len();
        let asked_depot = rig.calls("depot").len();
        let logged = std::fs::read_to_string(rig.path("server.log"))
            .unwrap()
            .len();

        for label in [None, Some(open.as_str()), Some("default")] {
            for (form, slot) in reaching_in(&video, &made) {
                let answer = rig.order(under(form, label)).await;
                assert_eq!(said(answer), zoned(slot), "{label:?} {slot}");
            }
        }

        assert_eq!(
            rig.files("state/jobs"),
            jobs,
            "nothing kept outside the zone"
        );
        assert!(rig.listed(None).await.is_empty());
        assert!(rig.listed(Some(&open)).await.is_empty());
        assert_eq!(rig.listed(Some(&zone)).await.len(), 2, "nor in it");
        assert_eq!(
            rig.posts("llm", "/v1/chat/completions").len(),
            asked_llm,
            "the LLM saw none of the pictures"
        );
        assert_eq!(
            rig.calls("depot").len(),
            asked_depot,
            "nothing was left there"
        );
        let log = std::fs::read_to_string(rig.path("server.log")).unwrap();
        let since = &log[logged..];
        for text in [
            video.as_str(),
            made.as_str(),
            "別室",
            "first.png",
            "ref1.png",
        ] {
            assert!(!since.contains(text), "{text}: not in the log: {since}");
        }
    }

    #[tokio::test]
    async fn pictures_go_on_being_used_within_the_zone_among_the_others_and_into_the_zone() {
        let rig = Rig::stills().await;
        let zone = rig.label("別室", true).await;
        let other_zone = rig.label("奥の間", true).await;
        let open = rig.label("猫の部屋", false).await;
        let (zoned_video, zoned_still) = made_under(&rig, &zone).await;
        let (open_video, open_still) = made_under(&rig, &open).await;

        for (label, video, made) in [
            // within the zone, under another R18 label as well
            (Some(other_zone.as_str()), &zoned_video, &zoned_still),
            (Some(zone.as_str()), &zoned_video, &zoned_still),
            // among the others, under a label or none
            (None, &open_video, &open_still),
            (Some(open.as_str()), &open_video, &open_still),
            // from the others into the zone
            (Some(zone.as_str()), &open_video, &open_still),
        ] {
            let id = rig
                .ordered(under(
                    words("猫が振り向く")
                        .text("first", format!("job:{video}/first.png"))
                        .text("ref", format!("job:{video}/ref1.png")),
                    label,
                ))
                .await;
            let still_id = rig
                .ordered(under(
                    still("猫を白くする")
                        .text("base", format!("still:{made}"))
                        .text("ref", format!("still:{made}/1")),
                    label,
                ))
                .await;
            let shown = label.unwrap_or("default");
            let listed = rig.listed(Some(shown)).await;
            assert!(
                listed.contains(&id) && listed.contains(&still_id),
                "{label:?}"
            );
        }
        let (zoned, _) = rig.order_of(&zone).await;
        assert_eq!(zoned.len(), 2 + 2 + 2, "made in the zone, and come into it");
    }

    #[tokio::test]
    async fn the_desks_zone_in_the_depot_is_named_from_r18_labels_alone() {
        let rig = Rig::new().await;
        let zone = rig.label("別室", true).await;
        let open = rig.label("猫の部屋", false).await;
        let cat = coloured([200, 120, 30]);
        let first = rig
            .ordered(
                words("猫が振り向く")
                    .text("label", zone.clone())
                    .part("ref", file(cat.clone(), "猫.png")),
            )
            .await;
        filed(&rig, &first).await;
        let copy = format!("video-desk/r18/refs/猫-{}.png", sha8(&cat));
        // a job made with it under the R18 label and taken out of it keeps where it came from
        let left = rig
            .ordered(
                words("猫が座る")
                    .text("label", zone.clone())
                    .text("ref", format!("depot:{copy}")),
            )
            .await;
        rig.reaches(&left, "done").await;
        filed(&rig, &left).await;
        let (status, moved) = rig.relabel(&left, &open).await;
        assert_eq!(status, 200, "{moved}");
        assert_eq!(moved["pictures"]["refs"][0]["depot"], copy.as_str());
        let jobs = rig.files("state/jobs");
        let before = asked(&rig).len();
        let asked_llm = rig.posts("llm", "/v1/chat/completions").len();

        for label in [None, Some(open.as_str())] {
            let named = || {
                words("猫が座る")
                    .part("first", file(coloured([0, 0, 200]), "始め.png"))
                    .text("ref", format!("depot:{copy}"))
            };
            // a file that says it came from there
            let came = || {
                words("猫が座る")
                    .part("ref", file(cat.clone(), "猫.png"))
                    .text("ref_depot", copy.clone())
            };
            assert_eq!(said(rig.order(under(named(), label)).await), zoned("ref1"));
            assert_eq!(said(rig.order(under(came(), label)).await), zoned("ref1"));
            // the picture of the job that left the zone, which the page sends as `came`
            let again = || words("猫が座る").text("ref", format!("job:{left}/ref1.png"));
            assert_eq!(said(rig.order(under(again(), label)).await), zoned("ref1"));
        }
        assert_eq!(rig.files("state/jobs"), jobs, "nothing kept");
        let since = &asked(&rig)[before..];
        assert!(
            since.is_empty(),
            "the depot is not asked for the picture, nor to label it: {since:?}"
        );
        assert_eq!(rig.posts("llm", "/v1/chat/completions").len(), asked_llm);

        // under the R18 label, both
        for form in [
            words("猫が座る").text("ref", format!("depot:{copy}")),
            words("猫が座る")
                .part("ref", file(cat.clone(), "猫.png"))
                .text("ref_depot", copy.clone()),
        ] {
            let id = rig.ordered(form.text("label", zone.clone())).await;
            let job = filed(&rig, &id).await;
            assert_eq!(job["pictures"]["refs"][0]["depot"], copy.as_str(), "{job}");
        }
    }

    #[tokio::test]
    async fn items_under_an_r18_label_of_the_depot_are_of_the_zone_wherever_they_lie() {
        use super::zoning::{make_r18, sent_under, settled};
        let rig = Rig::new().await;
        // what the desk left under a label that became R18 afterwards, outside `r18/`
        let (zone, left) = sent_under(&rig, "猫の部屋").await;
        make_r18(&rig, &zone, true).await;
        settled(&rig, &zone).await;
        // and an item another program put there, under an R18 label of the depot
        in_depot(
            &rig,
            &[
                ("night.png", &["夜の棚"], 1, &coloured([0, 0, 90])),
                ("office.png", &["机"], 2, &coloured([90, 90, 200])),
            ],
        );
        let url = format!(
            "http://127.0.0.1:{}/api/labels/%E5%A4%9C%E3%81%AE%E6%A3%9A",
            rig.depot
        );
        let made = rig
            .http
            .put(url)
            .json(&json!({"r18": true}))
            .send()
            .await
            .unwrap();
        assert!(made.status().is_success());
        let open = rig.label("机の上", false).await;
        let jobs = rig.files("state/jobs");
        let before = asked(&rig).len();
        let asked_llm = rig.posts("llm", "/v1/chat/completions").len();

        for item in [left.as_str(), "threejs/night.png"] {
            for label in [None, Some(open.as_str())] {
                let named = words("猫が座る").text("ref", format!("depot:{item}"));
                let came = words("猫が座る")
                    .part("ref", file(coloured([200, 120, 30]), "猫.png"))
                    .text("ref_depot", item.to_owned());
                assert_eq!(said(rig.order(under(named, label)).await), zoned("ref1"));
                assert_eq!(said(rig.order(under(came, label)).await), zoned("ref1"));
            }
        }
        assert_eq!(rig.files("state/jobs"), jobs, "nothing kept");
        let since = &asked(&rig)[before..];
        assert!(
            since
                .iter()
                .all(|call| call.starts_with("GET /api/items/") || call == "GET /api/labels"),
            "the depot is asked what the item is, not for the picture, nor to label it: {since:?}"
        );
        assert_eq!(rig.posts("llm", "/v1/chat/completions").len(), asked_llm);

        // under the R18 label, both; an item under no R18 label, under any label
        for (item, label) in [
            (left.as_str(), zone.as_str()),
            ("threejs/night.png", zone.as_str()),
            ("threejs/office.png", open.as_str()),
        ] {
            let id = rig
                .ordered(
                    words("猫が座る")
                        .text("label", label.to_owned())
                        .text("ref", format!("depot:{item}")),
                )
                .await;
            let job = filed(&rig, &id).await;
            assert_eq!(job["pictures"]["refs"][0]["depot"], item, "{job}");
        }
    }

    #[tokio::test]
    async fn a_depot_that_cannot_tell_what_an_item_is_has_the_picture_refused() {
        let rig = Rig::new().await;
        in_depot(&rig, &[("office.png", &[], 1, &coloured([90, 90, 200]))]);
        rig.set("depot_down", "");
        let came = words("猫が座る")
            .part("ref", file(coloured([200, 120, 30]), "猫.png"))
            .text("ref_depot", "threejs/office.png");
        let (status, said) = rig.order(came).await;
        assert_eq!(
            (status, &said["error"], &said["slot"]),
            (502, &json!("depot_unavailable"), &json!("ref1")),
            "{said}"
        );
        assert!(rig.listed(None).await.is_empty());
    }
}
mod restart {
    use super::*;

    /// The files ComfyUI saved for take `n` of job `id`, and what they hold.
    fn saved_for(rig: &Rig, id: &str, n: u64) -> Vec<(String, Vec<u8>)> {
        let stem = super::takes::stem(id, n);
        let mut files: Vec<(String, Vec<u8>)> = rig
            .saved()
            .into_iter()
            .filter(|name| name.starts_with(&format!("{stem}_")))
            .map(|name| {
                let bytes = std::fs::read(rig.path(&format!("output/tmp/{name}"))).unwrap();
                (name, bytes)
            })
            .collect();
        files.sort();
        files
    }

    /// Puts files back into ComfyUI's output, and writes down under `name` that the takes
    /// `went` went: as a server leaves them that stopped after it wrote the job down, before
    /// it removed what was saved for them.
    fn stopped_before_the_files_went(
        rig: &Rig,
        files: &[(String, Vec<u8>)],
        name: &str,
        went: &Value,
    ) {
        for (file, bytes) in files {
            std::fs::write(rig.path(&format!("output/tmp/{file}")), bytes).unwrap();
        }
        std::fs::create_dir_all(rig.path("state/left")).unwrap();
        std::fs::write(
            rig.path(&format!("state/left/{name}.json")),
            went.to_string(),
        )
        .unwrap();
    }

    #[tokio::test]
    async fn what_was_saved_for_a_deleted_take_or_job_goes_once_the_desk_starts_again() {
        let mut rig = Rig::new().await;
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "done").await;
        let second = rig.added(&id).await;
        rig.take_reaches(&id, second, "done").await;
        let other = rig.ordered(words("犬が走る")).await;
        rig.reaches(&other, "done").await;
        let (first, two, others) = (
            saved_for(&rig, &id, 1),
            saved_for(&rig, &id, second),
            saved_for(&rig, &other, 1),
        );
        assert!(!first.is_empty() && !two.is_empty() && !others.is_empty());
        let (status, _) = rig.delete_take(&id, &second.to_string()).await;
        assert_eq!(status, 204);
        let (status, _) = rig.delete_job(&other).await;
        assert_eq!(status, 204);
        assert!(
            rig.files("state/left").is_empty(),
            "nothing is left written down once the files are gone"
        );
        rig.kill_server(KILL);
        // the take and the job were written down as gone, their files were not removed yet
        stopped_before_the_files_went(
            &rig,
            &two,
            &format!("{id}-t{second}"),
            &json!([[id, second]]),
        );
        stopped_before_the_files_went(&rig, &others, &other, &json!([[other, 1]]));
        // and a deletion that stopped before the job was written down without its take
        stopped_before_the_files_went(&rig, &[], &format!("{id}-t1"), &json!([[id, 1]]));
        rig.start_server().await;
        assert_eq!(saved_for(&rig, &id, second), [], "the take's files went");
        assert_eq!(saved_for(&rig, &other, 1), [], "the job's files went");
        assert_eq!(
            saved_for(&rig, &id, 1),
            first,
            "the take that stays keeps its own"
        );
        assert_eq!(rig.job(&id).await["takes"].as_array().unwrap().len(), 1);
        assert!(
            rig.files("state/left").is_empty(),
            "{:?}",
            rig.files("state/left")
        );
    }

    /// How often ComfyUI was asked to queue the graph of job `id`.
    fn queued(rig: &Rig, id: &str) -> usize {
        let prefixes = [json!(format!("tmp/{id}")), json!(format!("tmp-r18/{id}"))];
        let saves = |graph: &Value| {
            graph
                .as_object()
                .into_iter()
                .flat_map(|nodes| nodes.values())
                .any(|node| prefixes.contains(&node["inputs"]["filename_prefix"]))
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

    #[tokio::test]
    async fn a_job_that_waited_for_the_gpu_waits_on() {
        let mut rig = Rig::new().await;
        rig.set("gpu_busy", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "waiting").await;
        rig.posted("gpu-switch", "/api/switch").await;

        rig.kill_server(KILL);
        rig.start_server().await;
        let deadline = Instant::now() + Duration::from_secs(20);
        while rig.posts("gpu-switch", "/api/switch").len() < 2 {
            assert!(Instant::now() < deadline, "the GPU was not asked for again");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(rig.job(&id).await["phase"], "waiting");
        rig.clear("gpu_busy");
        rig.reaches(&id, "done").await;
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
        assert_eq!(
            job["video"],
            format!("tmp/{id}_00001_.mp4"),
            "what ComfyUI made"
        );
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
        assert_eq!(
            rig.posts("gpu-switch", "/api/switch").len(),
            3,
            "the lease is taken again once the desk starts, and the GPU asked for again as for a new job"
        );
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
    async fn what_comfyui_saved_before_it_forgot_the_job_is_taken_in() {
        let mut rig = Rig::new().await;
        let id = ended_while_generating(&mut rig, KILL).await;
        rig.set("comfy_restarted", "");
        // where a version before 0.1.70 had it saved
        let saved = rig.path(&format!("output/video/desk/{id}_00001_.mp4"));
        std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
        std::fs::copy(format!("{SUPPORT}/sample.mp4"), &saved).unwrap();
        rig.start_server().await;
        let job = rig.reaches(&id, "done").await;
        assert_eq!(queued(&rig, &id), 1, "not queued again");
        assert_eq!(job["video"], format!("video/desk/{id}_00001_.mp4"));
        let video = rig
            .http
            .get(rig.url(&format!("/api/jobs/{id}/video")))
            .send()
            .await
            .unwrap();
        assert_eq!(video.status(), 200);
    }

    #[tokio::test]
    async fn a_take_of_an_r18_label_the_version_before_sent_is_taken_in_from_where_it_saved() {
        let mut rig = Rig::stills().await;
        let zone = rig.label("zone", true).await;
        rig.set("hold", "");
        let id = rig
            .ordered(super::steps::three(true).text("label", zone))
            .await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        rig.kill_server(KILL);
        // ComfyUI makes the take as a version before 0.1.70 queued it: saved under video/desk/
        let sent = rig.posts("comfyui", "/prompt").pop().unwrap();
        let mut graph = sent["prompt"].clone();
        for node in graph.as_object_mut().unwrap().values_mut() {
            if let Some(prefix) = node["inputs"]["filename_prefix"].as_str() {
                let before = prefix.replacen("tmp-r18/", "video/desk/", 1);
                assert_ne!(before, prefix, "saved apart");
                node["inputs"]["filename_prefix"] = json!(before);
            }
        }
        let queued = rig
            .http
            .post(format!("http://127.0.0.1:{}/prompt", rig.comfy))
            .json(&json!({"prompt": graph, "prompt_id": sent["prompt_id"]}))
            .send()
            .await
            .unwrap();
        assert_eq!(queued.status(), 200);
        rig.start_server().await;
        rig.clear("hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["video"], "still.png");
        assert_eq!(
            job["takes"][0]["midway"],
            json!(["still-step1.png", "still-step2.png"])
        );
        let dir = rig.path(&format!("state/r18/jobs/{id}"));
        for name in ["still.png", "still-step1.png", "still-step2.png"] {
            assert!(dir.join(name).is_file(), "{name} lies in the zone");
        }
        assert!(rig.saved().is_empty(), "{:?}", rig.saved());
    }

    #[tokio::test]
    async fn a_video_comfyui_had_not_finished_writing_is_made_again() {
        let mut rig = Rig::new().await;
        let id = ended_while_generating(&mut rig, KILL).await;
        rig.set("comfy_restarted", "");
        rig.clear("hold");
        let saved = rig.path(&format!("output/tmp/{id}_00001_.mp4"));
        std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
        let sample = std::fs::read(format!("{SUPPORT}/sample.mp4")).unwrap();
        std::fs::write(&saved, &sample[..sample.len() / 2]).unwrap();
        rig.start_server().await;
        rig.reaches(&id, "done").await;
        assert_eq!(queued(&rig, &id), 2, "made again");
        assert_eq!(std::fs::read(&saved).unwrap(), sample, "whole");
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
    async fn a_comfyui_that_does_not_answer_has_the_gpu_asked_for_and_its_job_followed() {
        let mut rig = Rig::new().await;
        let id = ended_while_generating(&mut rig, KILL).await;
        // ComfyUI does not answer, and gpu-switch makes the desk wait
        rig.set("comfy_down", "");
        rig.set("gpu_busy", "");
        rig.start_server().await;
        let deadline = Instant::now() + Duration::from_secs(20);
        while rig.posts("gpu-switch", "/api/switch").len() < 2 {
            assert!(Instant::now() < deadline, "the GPU was not asked for");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        rig.reaches(&id, "waiting").await;
        // and the desk stops again while it waits
        rig.kill_server(KILL);
        rig.clear("comfy_down");
        rig.clear("gpu_busy");
        rig.start_server().await;
        goes_on(&rig, 2).await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert_eq!(queued(&rig, &id), 1, "ComfyUI still has it");
        let job = rig.job(&id).await;
        assert_eq!(job["phase"], "generating", "no longer waiting: {job}");
        assert_eq!(job["waiting_for"], json!([]), "{job}");
        rig.clear("hold");
        rig.reaches(&id, "done").await;
        assert_eq!(queued(&rig, &id), 1, "not queued again");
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
    async fn a_gpu_borrowed_before_a_kill_is_given_back_after_it() {
        let mut rig = Rig::new().await;
        let id = ended_while_generating(&mut rig, KILL).await;
        assert!(rig.path("state/gpu.json").is_file(), "kept");
        rig.start_server().await;
        rig.clear("hold");
        rig.reaches(&id, "done").await;
        let released = rig.posted("gpu-switch", "/api/release").await;
        assert_eq!(released, [json!({"tenant": "video"})]);
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(rig.posts("gpu-switch", "/api/release").len(), 1, "once");
        assert!(!rig.path("owner").exists(), "nobody owns the GPU");
        assert!(
            !rig.path("state/gpu.json").exists(),
            "nothing more to give back"
        );
    }

    #[tokio::test]
    async fn a_gpu_the_switch_refused_to_take_back_before_a_kill_is_given_back_after_it() {
        let mut rig = Rig::new().await;
        stopped_and_refused(&rig).await;
        rig.kill_server(KILL);
        assert!(rig.path("state/gpu.json").is_file(), "kept");
        rig.clear("release_busy");
        rig.start_server().await;
        given_back(&rig).await;
        nothing_to_give_back(&rig).await;
    }

    #[tokio::test]
    async fn a_gpu_that_was_the_desks_before_is_kept_after_a_kill() {
        let mut rig = Rig::new().await;
        rig.set("owner", "video");
        let id = ended_while_generating(&mut rig, KILL).await;
        assert!(!rig.path("state/gpu.json").exists(), "nothing borrowed");
        rig.start_server().await;
        rig.clear("hold");
        rig.reaches(&id, "done").await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(
            rig.posts("gpu-switch", "/api/release").is_empty(),
            "someone uses ComfyUI by hand"
        );
        assert_eq!(std::fs::read_to_string(rig.path("owner")).unwrap(), "video");
    }

    async fn an_export_under_way_is_written_once(signal: &str) {
        let mut rig = Rig::new().await;
        let study = rig.label("study", false).await;
        rig.made(&study).await;
        rig.made(&study).await;
        rig.set("depot_hold", "");
        let (status, started) = rig.export(&study).await;
        assert_eq!(status, 202, "{started}");
        let uploads = |rig: &Rig| -> Vec<String> {
            let puts = rig.puts().into_iter();
            puts.filter(|put| put.starts_with("/api/files/")).collect()
        };
        let deadline = Instant::now() + Duration::from_secs(30);
        while uploads(&rig).is_empty() {
            assert!(Instant::now() < deadline, "no upload");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(
            rig.files("state/exports").len(),
            2,
            "the file, and its order"
        );

        rig.kill_server(signal);
        rig.start_server().await;
        let deadline = Instant::now() + Duration::from_secs(30);
        while uploads(&rig).len() < 2 {
            assert!(Instant::now() < deadline, "not begun anew");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        rig.clear("depot_hold");
        let done = rig.exported(&study, "done").await;
        assert_eq!(done["failure"], Value::Null, "{done}");
        assert_eq!(
            done["started_unix"], started["export"]["started_unix"],
            "the export that was begun"
        );
        let sent = uploads(&rig);
        assert_eq!(sent[0], sent[1], "under the same name");
        let deadline = Instant::now() + Duration::from_secs(10);
        while rig.sent().len() != 1 || !rig.files("state/exports").is_empty() {
            assert!(
                Instant::now() < deadline,
                "{:?} {:?}",
                rig.sent(),
                rig.files("state/exports")
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let (seconds, ..) = probed(&rig.sent()[0]);
        assert!(
            (seconds - 2.0).abs() < 0.2,
            "two videos of a second each: {seconds}"
        );
    }

    #[tokio::test]
    async fn an_export_under_way_is_written_once_after_a_kill() {
        an_export_under_way_is_written_once(KILL).await;
    }

    #[tokio::test]
    async fn an_export_under_way_is_written_once_after_a_stop() {
        an_export_under_way_is_written_once(TERM).await;
    }

    #[tokio::test]
    async fn an_export_an_earlier_version_left_with_its_pauses_is_begun_anew_without_them() {
        let mut rig = Rig::new().await;
        let study = rig.label("study", false).await;
        let first = rig.made(&study).await;
        let second = rig.made(&study).await;
        rig.stop_server();
        // what v0.1.18 kept of an export under way: its jobs, each with a pause after it
        let kept = json!({
            "label": study, "name": "study", "r18": false, "stamp": "20261126-101500",
            "started_unix": 1_795_000_000_u64, "parts": [[first, true], [second, true]],
        });
        std::fs::create_dir_all(rig.path("state/exports")).unwrap();
        let file = rig.path(&format!("state/exports/{study}.json"));
        std::fs::write(file, kept.to_string()).unwrap();
        rig.start_server().await;

        let done = rig.exported(&study, "done").await;
        assert_eq!(done["failure"], Value::Null, "{done}");
        assert_eq!(
            done["started_unix"], 1_795_000_000_u64,
            "the export that was begun"
        );
        let sent = rig.sent();
        assert_eq!(sent.len(), 1, "{sent:?}");
        let (seconds, ..) = probed(&sent[0]);
        assert!(
            (seconds - 2.0).abs() < 0.2,
            "two videos of a second each and nothing more: {seconds}"
        );
        assert!(rig.files("state/exports").is_empty(), "nothing is left");
    }

    #[tokio::test]
    async fn a_job_of_an_r18_label_goes_on_after_a_kill_and_leaves_nothing_in_comfyui() {
        let mut rig = Rig::new().await;
        let zone = rig.label("夜", true).await;
        let done = rig
            .ordered(words("犬が走る").text("label", zone.clone()))
            .await;
        rig.reaches(&done, "done").await;
        rig.set("hold", "");
        let id = rig
            .ordered(
                words("猫が振り向く")
                    .text("label", zone.clone())
                    .part("first", file(png(64, 36), "a.png")),
            )
            .await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        let prompt = rig.job(&id).await["prompt_id"].as_str().unwrap().to_owned();

        rig.kill_server(KILL);
        rig.start_server().await;
        assert!(rig.listed(None).await.is_empty(), "still out of the list");
        assert_eq!(rig.listed(Some(&zone)).await, [done.clone(), id.clone()]);
        rig.clear("hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["video"], "video.mp4");
        assert!(
            rig.path(&format!("state/r18/jobs/{id}/video.mp4"))
                .is_file()
        );
        let deadline = Instant::now() + Duration::from_secs(10);
        while !rig.saved().is_empty()
            || rig.uploaded().iter().any(|(_, size)| *size >= 100)
            || rig.history(&prompt).await != json!({})
        {
            assert!(
                Instant::now() < deadline,
                "left in ComfyUI: {:?} {:?}",
                rig.saved(),
                rig.uploaded()
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(queued(&rig, &id), 1);
        let kept = rig.path(&format!("state/r18/jobs/{id}/job.json"));
        let kept: Value = serde_json::from_slice(&std::fs::read(kept).unwrap()).unwrap();
        assert!(
            kept.get("pictures_left").is_none() && kept["takes"][0].get("leftovers").is_none(),
            "nothing more owed: {kept}"
        );
    }

    #[tokio::test]
    async fn what_a_job_of_an_r18_label_left_in_comfyui_is_taken_back_after_a_kill_on_the_way() {
        let mut rig = Rig::new().await;
        let zone = rig.label("夜", true).await;
        rig.set("hold", "");
        let id = rig
            .ordered(
                words("猫が振り向く")
                    .text("label", zone.clone())
                    .part("first", file(png(64, 36), "a.png")),
            )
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
        let record = rig.path(&format!("state/r18/jobs/{id}/job.json"));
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
    async fn a_job_under_way_keeps_its_pictures_while_another_is_taken_out_of_comfyui() {
        let mut rig = Rig::new().await;
        let zone = rig.label("夜", true).await;
        let picture = || words("猫が振り向く").part("first", file(png(64, 36), "a.png"));
        let made = rig.ordered(picture()).await;
        rig.reaches(&made, "done").await;
        rig.set("hold", "");
        let under_way = rig.ordered(picture()).await;
        rig.reaches(&under_way, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        // the job made with the same picture goes into the zone; the worker is busy, and stops
        assert_eq!(rig.relabel(&made, &zone).await.0, 200);
        rig.kill_server(KILL);
        assert_eq!(rig.uploaded().len(), 1, "one picture for both");

        rig.start_server().await;
        goes_on(&rig, 1).await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert!(
            rig.uploaded()[0].1 >= 100,
            "not written over while ComfyUI may still load it"
        );
        rig.clear("hold");
        rig.reaches(&under_way, "done").await;
        let deadline = Instant::now() + Duration::from_secs(10);
        while rig.uploaded()[0].1 >= 100 {
            assert!(Instant::now() < deadline, "the picture stays");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    #[tokio::test]
    async fn what_did_not_reach_comfyui_is_taken_back_when_the_desk_starts_again() {
        let mut rig = Rig::new().await;
        let zone = rig.label("夜", true).await;
        let id = rig
            .ordered(words("猫が振り向く").part("first", file(png(64, 36), "a.png")))
            .await;
        rig.reaches(&id, "done").await;
        rig.set("comfy_down", "");
        assert_eq!(rig.relabel(&id, &zone).await.0, 200);
        let record = rig.path(&format!("state/r18/jobs/{id}/job.json"));
        let deadline = Instant::now() + Duration::from_secs(70);
        while !std::fs::read_to_string(rig.path("server.log"))
            .unwrap()
            .contains("pictures stay in ComfyUI's input directory")
        {
            assert!(Instant::now() < deadline, "not tried");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let kept: Value = serde_json::from_slice(&std::fs::read(&record).unwrap()).unwrap();
        assert_eq!(kept["pictures_left"], true, "still owed: {kept}");
        assert_eq!(
            kept["takes"][0]["leftovers"], true,
            "ComfyUI was not reached: {kept}"
        );

        rig.stop_server();
        rig.clear("comfy_down");
        rig.start_server().await;
        let deadline = Instant::now() + Duration::from_secs(10);
        while rig.uploaded()[0].1 >= 100 {
            assert!(Instant::now() < deadline, "the picture stays");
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
            let video = (phase == "done").then(|| format!("video/desk/{id}_00001_.mp4"));
            if let Some(video) = &video {
                let saved = rig.path(&format!("output/{video}"));
                std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
                std::fs::copy(format!("{SUPPORT}/sample.mp4"), saved).unwrap();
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
            let dir = rig.path(&format!("state/jobs/{id}"));
            std::fs::create_dir_all(&dir).unwrap();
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
        assert!(rig.calls("gpu-switch").is_empty(), "nor the GPU asked for");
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
    async fn what_a_deleted_job_of_an_r18_label_owed_comfyui_is_taken_back_after_a_kill() {
        let mut rig = Rig::new().await;
        let zone = rig.label("夜", true).await;
        rig.set("hold", "");
        let id = rig
            .ordered(
                words("猫が振り向く")
                    .text("label", zone.clone())
                    .part("first", file(png(64, 36), "a.png")),
            )
            .await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        // another job, and a second take behind it: the picture waits for that take
        let other = rig.ordered(words("A dog runs.").text("raw", "true")).await;
        let second = rig.added(&id).await;
        rig.set("gpu_busy", "");
        rig.clear("hold");
        rig.take_reaches(&id, 1, "done").await;
        rig.reaches(&other, "waiting").await;
        assert!(
            rig.uploaded().iter().all(|(_, size)| *size >= 100),
            "the picture waits for the second take"
        );
        // the take that waited is stopped, and the job deleted, while the other one waits
        let (status, _) = rig.cancel_take(&id, &second.to_string()).await;
        assert_eq!(status, 200);
        let deleted = rig
            .http
            .delete(rig.url(&format!("/api/jobs/{id}")))
            .send()
            .await
            .unwrap();
        assert_eq!(deleted.status(), 204);
        assert!(!rig.path(&format!("state/r18/jobs/{id}")).exists());
        rig.kill_server(KILL);
        rig.clear("gpu_busy");
        rig.start_server().await;
        rig.reaches(&other, "done").await;
        let deadline = Instant::now() + Duration::from_secs(10);
        while rig.uploaded().iter().any(|(_, size)| *size >= 100)
            || !rig.files("state/r18/owed").is_empty()
        {
            assert!(
                Instant::now() < deadline,
                "left in ComfyUI: {:?} {:?}",
                rig.uploaded(),
                rig.files("state/r18/owed")
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(rig.logged("夜").is_empty());
    }

    #[tokio::test]
    async fn a_take_of_an_r18_label_that_is_deleted_before_it_was_taken_back_is_taken_back() {
        let rig = Rig::new().await;
        let zone = rig.label("夜", true).await;
        let open = rig.label("昼", false).await;
        let id = rig
            .ordered(
                words("猫が振り向く")
                    .text("label", open.clone())
                    .part("first", file(png(64, 36), "a.png")),
            )
            .await;
        rig.reaches(&id, "done").await;
        let second = rig.added(&id).await;
        rig.take_reaches(&id, second, "done").await;
        let prompt = rig.take(&id, second).await["prompt_id"]
            .as_str()
            .unwrap()
            .to_owned();
        // made outside the zone, moved in while ComfyUI does not answer: still owed
        rig.set("comfy_down", "");
        assert_eq!(rig.relabel(&id, &zone).await.0, 200);
        let record = rig.path(&format!("state/r18/jobs/{id}/job.json"));
        let deadline = Instant::now() + Duration::from_secs(70);
        while !std::fs::read_to_string(rig.path("server.log"))
            .unwrap()
            .contains("pictures stay in ComfyUI's input directory")
        {
            assert!(Instant::now() < deadline, "not tried");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let kept = std::fs::read_to_string(&record).unwrap();
        assert!(kept.contains("leftovers"), "{kept}");
        assert_eq!(rig.delete_take(&id, &second.to_string()).await.0, 204);
        assert_eq!(rig.files("state/r18/owed").len(), 1, "what it owes is kept");
        // ComfyUI does not answer when it is first tried
        let deadline = Instant::now() + Duration::from_secs(30);
        while !std::fs::read_to_string(rig.path("server.log"))
            .unwrap()
            .contains("what a deleted job owes ComfyUI stays owed")
        {
            assert!(Instant::now() < deadline, "not tried");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        rig.clear("comfy_down");
        // the desk has nothing to make: the next order lets it take what is owed back
        rig.made(&open).await;
        let deadline = Instant::now() + Duration::from_secs(10);
        while rig.history(&prompt).await != json!({}) || !rig.files("state/r18/owed").is_empty() {
            assert!(Instant::now() < deadline, "left in ComfyUI's history");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    #[tokio::test]
    async fn a_borrowed_gpu_is_kept_while_the_next_jobs_prompt_is_written() {
        let rig = Rig::new().await;
        rig.set("hold", "");
        let first = rig.ordered(words("A cat turns.").text("raw", "true")).await;
        rig.reaches(&first, "generating").await;
        rig.set("llm_hold", "");
        let next = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&next, "writing").await;
        rig.clear("hold");
        rig.reaches(&first, "done").await;
        tokio::time::sleep(Duration::from_millis(800)).await;
        assert!(
            rig.posts("gpu-switch", "/api/release").is_empty(),
            "kept for the job whose prompt is written"
        );
        rig.clear("llm_hold");
        rig.reaches(&next, "done").await;
        rig.posted("gpu-switch", "/api/release").await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(
            rig.posts("gpu-switch", "/api/release").len(),
            1,
            "given back once, when both were made"
        );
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
        let (study, night) = ("20261125-090000-1aaa", "20261125-090000-2bbb");
        let labels = json!({"labels": [
            {"id": "default", "name": "未分類", "r18": false},
            {"id": study, "name": "study", "r18": false},
            {"id": night, "name": "夜", "r18": true},
        ]});
        std::fs::create_dir_all(rig.path("state")).unwrap();
        std::fs::write(rig.path("state/labels.json"), labels.to_string()).unwrap();
        let written = earlier_records(&rig, study, night);
        // a kill while a record was written: the new one did not take its place
        std::fs::write(
            written[0].3.join("job.json.tmp"),
            "{\"id\": \"20261125-1015",
        )
        .unwrap();
        // an export a stopped v0.1.19 left under way, of the three videos of the label
        std::fs::create_dir_all(rig.path("state/exports")).unwrap();
        let kept = json!({
            "label": study, "name": "study", "r18": false, "stamp": "20261126-101500",
            "started_unix": 1_795_000_000_u64,
            "parts": [written[1].0, written[2].0, written[0].0],
        });
        std::fs::write(
            rig.path(&format!("state/exports/{study}.json")),
            kept.to_string(),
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
        assert_eq!(listed_ids(&rig, Some(night)).await, ids(&[9]));
        assert!(
            !rig.listed(None).await.contains(&written[9].0),
            "the R18 job is out of the list"
        );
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
        // the export that was begun goes on, under one of the starts
        let deadline = Instant::now() + Duration::from_secs(20);
        while rig.sent().len() != 1 || !rig.files("state/exports").is_empty() {
            assert!(
                Instant::now() < deadline,
                "{:?} {:?}",
                rig.sent(),
                rig.files("state/exports")
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let (seconds, ..) = probed(&rig.sent()[0]);
        assert!((seconds - 3.0).abs() < 0.2, "the three videos: {seconds}");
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
        let made = format!("video/desk/{video}_00001_.mp4");
        let pictured = format!("video/desk/{still}_00001_.png");
        let records = [
            (
                video,
                written(
                    video,
                    "video",
                    vec![take(1, "done", Some(made.clone())), take(2, "failed", None)],
                ),
            ),
            (
                still,
                written(
                    still,
                    "still",
                    vec![take(1, "done", Some(pictured.clone()))],
                ),
            ),
        ];
        std::fs::create_dir_all(rig.path("output/video/desk")).unwrap();
        std::fs::copy(
            format!("{SUPPORT}/sample.mp4"),
            rig.path(&format!("output/{made}")),
        )
        .unwrap();
        std::fs::write(rig.path(&format!("output/{pictured}")), png(64, 36)).unwrap();
        records
            .into_iter()
            .map(|(id, job)| {
                let dir = rig.path(&format!("state/jobs/{id}"));
                std::fs::create_dir_all(&dir).unwrap();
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

    /// Writes the records of jobs as v0.1.19 wrote them, under the labels `study` and
    /// `night` (R18) and the default one: done, failed at the LLM and at ComfyUI, stopped,
    /// waiting, being written and waiting for the GPU, with the videos of the done ones.
    fn earlier_records(rig: &Rig, study: &'static str, night: &'static str) -> Vec<Earlier> {
        let mut written = Vec::new();
        // as v0.1.19 wrote them: one making to a job, its fields beside the job's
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
            (night, "done", 1, true, Value::Null),
        ]
        .into_iter()
        .enumerate()
        {
            let id = format!("20261125-10150{n}-1aaa");
            let zoned = label == night;
            let video = (phase == "done").then(|| {
                if zoned {
                    "video.mp4".to_owned()
                } else {
                    format!("video/desk/{id}_00001_.mp4")
                }
            });
            let dir = if zoned {
                rig.path(&format!("state/r18/jobs/{id}"))
            } else {
                rig.path(&format!("state/jobs/{id}"))
            };
            std::fs::create_dir_all(&dir).unwrap();
            if let Some(video) = &video {
                let saved = if zoned {
                    dir.join(video)
                } else {
                    rig.path(&format!("output/{video}"))
                };
                std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
                std::fs::copy(format!("{SUPPORT}/sample.mp4"), saved).unwrap();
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

    #[tokio::test]
    async fn reference_pictures_cut_off_by_a_kill_are_sent_when_the_desk_starts_again() {
        use super::refs::{asked, coloured, depot_items, filed, sha8};
        let mut rig = Rig::new().await;
        let cat = coloured([200, 120, 30]);
        let apple = coloured([30, 160, 60]);
        let second = format!("refs/りんご-{}.png", sha8(&apple));
        // the first is sent; the desk is killed while it sends the second
        rig.set("depot_ask_hold", &second);
        let id = rig
            .ordered(
                words("猫がりんごを見る")
                    .part("ref", file(cat.clone(), "猫.png"))
                    .part("ref", file(apple.clone(), "りんご.png")),
            )
            .await;
        let deadline = Instant::now() + Duration::from_secs(20);
        while !asked(&rig).contains(&format!("GET /api/items/video-desk/{second}")) {
            assert!(Instant::now() < deadline, "{:?}", asked(&rig));
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(
            record(&rig, &id)["filing"],
            json!(["ref2.png"]),
            "what is left to send is written down as it goes"
        );
        rig.kill_server(KILL);
        rig.clear("depot_ask_hold");
        rig.start_server().await;
        filed(&rig, &id).await;
        let items = depot_items(&rig);
        for path in [format!("refs/猫-{}.png", sha8(&cat)), second] {
            assert_eq!(
                items[&format!("video-desk/{path}")]["labels"],
                json!(["未分類"]),
                "{path}"
            );
        }
        let puts = asked(&rig)
            .iter()
            .filter(|call| call.starts_with("PUT /api/files/"))
            .count();
        assert_eq!(puts, 2, "each once: {:?}", asked(&rig));
        assert!(record(&rig, &id).get("filing").is_none());
    }

    #[tokio::test]
    async fn a_label_made_r18_just_before_a_kill_has_the_depot_follow_once_the_desk_starts_again() {
        use super::refs::asked;
        use super::zoning::{depot_list, make_r18, marks, sent_under, settled};
        let mut rig = Rig::new().await;
        let (label, picture) = sent_under(&rig, "猫の部屋").await;
        // the desk is killed while it asks the depot about its labels
        rig.set("depot_labels_hold", "");
        let before = asked(&rig).len();
        make_r18(&rig, &label, true).await;
        let deadline = Instant::now() + Duration::from_secs(20);
        while !asked(&rig)[before..].contains(&"GET /api/labels".to_owned()) {
            assert!(Instant::now() < deadline, "{:?}", asked(&rig));
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let kept = std::fs::read_to_string(rig.path("state/labels.json")).unwrap();
        assert!(
            kept.contains(r#""depot_mark":"猫の部屋""#),
            "written down with the label: {kept}"
        );
        rig.kill_server(KILL);
        rig.clear("depot_labels_hold");
        rig.start_server().await;
        settled(&rig, &label).await;
        assert_eq!(marks(&rig), 1, "{:?}", asked(&rig));
        assert_eq!(rig.depot_labels().await["猫の部屋"], true);
        assert!(!depot_list(&rig, None).await.contains(&picture));
        let kept = std::fs::read_to_string(rig.path("state/labels.json")).unwrap();
        assert!(!kept.contains("depot_mark"), "{kept}");

        // started again: nothing is owed, and nothing is asked
        let asked_before = asked(&rig).len();
        rig.kill_server(KILL);
        rig.start_server().await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(asked(&rig).len(), asked_before, "{:?}", asked(&rig));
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
    /// alone, a still of 画像 A, and a video of 本体 A under an R18 label: their ids.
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
        let zone = rig.label("夜", true).await;
        let zoned = rig
            .ordered(with_model("夜の動画", "本体 A").text("label", zone.clone()))
            .await;
        for id in [&other, &still, &zoned] {
            rig.reaches(id, "done").await;
        }
        [both, other, still, zoned]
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
        let [both, other, still, zoned] = four_jobs(&rig).await;
        let zoned_before = rig.job(&zoned).await;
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
        // under an R18 label as well, where it lay
        let zoned_now = rig.job(&zoned).await;
        assert_eq!(names(&zoned_now, "model"), ["本体 A2", "本体 A2"]);
        assert_eq!(
            zoned_now["takes"][0]["video"],
            zoned_before["takes"][0]["video"]
        );
        assert!(
            rig.path(&format!("state/r18/jobs/{zoned}/job.json"))
                .is_file()
        );
        assert!(!rig.path(&format!("state/jobs/{zoned}")).exists());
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
            let names = names(&rig.job(&zoned).await, "model");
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
    async fn what_an_r18_label_takes_out_of_the_history_has_comfyui_let_go_no_more_than_once() {
        let rig = Rig::two().await;
        rig.set("owner", "video");
        let zone = rig.label("夜", true).await;
        let id = rig.ordered(with_model("一本目", "本体 A")).await;
        rig.reaches(&id, "done").await;
        rig.let_go_elsewhere().await;
        let other = rig.elsewhere(B).await;
        for words in ["二本目", "三本目", "四本目"] {
            let order = with_model(words, "本体 A").text("label", zone.clone());
            let id = rig.ordered(order).await;
            rig.reaches(&id, "done").await;
        }
        assert_eq!(
            rig.swaps(),
            ["free", A, "free", B, "free", A, A, A],
            "the other prompt is on top again once the desk took its own out"
        );
        assert_eq!(
            rig.history_ids().await.last(),
            Some(&other),
            "the takes of the label left no entry"
        );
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
        // does for an R18 label: the desk's own entry is on top again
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
    async fn the_desks_newest_entries_taken_out_together_leave_what_was_below_seen() {
        let rig = Rig::two().await;
        rig.set("owner", "video");
        rig.let_go_elsewhere().await;
        let other = rig.elsewhere(B).await;
        let label = rig.label("棚", false).await;
        let mut prompts = Vec::new();
        for words in ["一本目", "二本目"] {
            let order = with_model(words, "本体 A").text("label", label.clone());
            let id = rig.ordered(order).await;
            let job = rig.reaches(&id, "done").await;
            prompts.push(job["prompt_id"].as_str().unwrap().to_owned());
        }
        // the label is made R18: the entries of both jobs go out of ComfyUI's history
        let path = format!("/api/labels/{label}");
        let (status, _) = rig
            .send(reqwest::Method::PATCH, &path, json!({"r18": true}))
            .await;
        assert_eq!(status, 200);
        let deadline = Instant::now() + Duration::from_secs(30);
        while rig.history_ids().await.last() != Some(&other) {
            assert!(Instant::now() < deadline, "{:?}", rig.history_ids().await);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!rig.history_ids().await.contains(&prompts[0]));
        let id = rig.ordered(with_model("三本目", "本体 A")).await;
        rig.reaches(&id, "done").await;
        assert_eq!(
            rig.swaps(),
            ["free", B, "free", A, A, A],
            "the other prompt ran before the desk's first job"
        );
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
        // given back while the prompt of the second is written: not kept for it
        given_back(&rig).await;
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
        assert_eq!(rig.posts("gpu-switch", "/api/switch").len(), 1);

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
        assert!(rig.posts("gpu-switch", "/api/switch").is_empty());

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

mod leases {
    //! The lease each take holds on the GPU, against the stand-in for gpu-switch 0.1.4: taken
    //! before the take is queued, renewed while it is made, and ended with "done" once what it
    //! made is kept and what it left in ComfyUI is taken back out.
    use super::*;
    use reqwest::Method;
    use takes::stem;

    /// Every request the stand-ins got, in the order they got them.
    fn every_call(rig: &Rig) -> Vec<Value> {
        std::fs::read_to_string(rig.path("calls"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect()
    }

    /// What the desk asked of gpu-switch and ComfyUI about its takes, in the order it asked:
    /// `lease` for a request for the GPU with a lease, `ask` for one without, `prompt <stem>`
    /// for a take queued in ComfyUI, `forget` for an entry taken out of ComfyUI's history,
    /// `done` and `release`.
    fn steps(rig: &Rig) -> Vec<String> {
        let step = |call: &Value| {
            let (service, method) = (call["service"].as_str()?, call["method"].as_str()?);
            if method != "POST" {
                return None;
            }
            Some(match (service, call["path"].as_str()?) {
                ("gpu-switch", "/api/switch") if call["body"]["lease"] == true => {
                    "lease".to_owned()
                }
                ("gpu-switch", "/api/switch") => "ask".to_owned(),
                ("gpu-switch", "/api/done") => "done".to_owned(),
                ("gpu-switch", "/api/release") => "release".to_owned(),
                ("comfyui", "/prompt") => {
                    let nodes = call["body"]["prompt"].as_object()?;
                    let prefix = nodes
                        .values()
                        .find_map(|node| node["inputs"]["filename_prefix"].as_str())?;
                    format!("prompt {}", saved_stem(prefix)?)
                }
                ("comfyui", "/history") if call["body"]["delete"].is_array() => "forget".to_owned(),
                _ => return None,
            })
        };
        every_call(rig).iter().filter_map(step).collect()
    }

    /// How often ComfyUI was asked to queue the take whose files are named after `stem`.
    fn sent(rig: &Rig, stem: &str) -> usize {
        steps(rig)
            .iter()
            .filter(|step| step.strip_prefix("prompt ") == Some(stem))
            .count()
    }

    /// Waits until ComfyUI was asked to queue the take of `stem` `times` times.
    async fn sent_times(rig: &Rig, stem: &str, times: usize) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while sent(rig, stem) < times {
            assert!(
                Instant::now() < deadline,
                "{stem} was not sent {times} times: {:?}",
                steps(rig)
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Waits until gpu-switch was told `times` times that a take is done.
    async fn said_done(rig: &Rig, times: usize) -> Vec<Value> {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let dones = rig.posts("gpu-switch", "/api/done");
            if dones.len() >= times {
                return dones;
            }
            assert!(
                Instant::now() < deadline,
                "done was said {} times: {:?}",
                dones.len(),
                steps(rig)
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Waits until take `n` of a job waits for the GPU, which the tenant `title` has.
    async fn waits_for(rig: &Rig, id: &str, n: u64, title: &str) -> Value {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let take = rig.take(id, n).await;
            if take["waiting_for"] == json!([title]) {
                assert_eq!(take["phase"], "waiting", "{take}");
                return take;
            }
            assert!(
                Instant::now() < deadline,
                "never said who has the GPU: {take}"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Whether the stand-in for gpu-switch saw ComfyUI stopped under a take that had not said
    /// it was done, or a lease run out.
    fn untoward(rig: &Rig) -> Vec<&'static str> {
        ["stopped_before_done", "lease_expired"]
            .into_iter()
            .filter(|flag| rig.path(flag).exists())
            .collect()
    }

    /// The name of the video ComfyUI saves for the take of `stem`.
    fn video(stem: &str) -> String {
        format!("{stem}_00001_.mp4")
    }

    #[tokio::test]
    async fn each_take_holds_the_lease_until_what_it_made_is_kept_and_then_says_it_is_done() {
        let rig = Rig::new().await;
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        let two = rig.added(&id).await;
        let three = rig.added(&id).await;
        rig.clear("hold");
        for n in [1, two, three] {
            rig.take_reaches(&id, n, "done").await;
        }
        let dones = said_done(&rig, 3).await;
        rig.posted("gpu-switch", "/api/release").await;
        let stems: Vec<String> = [1, two, three].iter().map(|&n| stem(&id, n)).collect();
        let mut expected = Vec::new();
        for stem in &stems {
            expected.extend([
                "lease".to_owned(),
                format!("prompt {stem}"),
                "done".to_owned(),
            ]);
        }
        expected.push("release".to_owned());
        assert_eq!(
            steps(&rig),
            expected,
            "one take at a time, and the GPU given back at the end"
        );
        for (n, done) in dones.iter().enumerate() {
            assert_eq!(done["held"], true, "{done}");
            assert_eq!(
                done["done"],
                n + 1,
                "said once its record says done: {done}"
            );
            let kept = done["output"].as_array().unwrap();
            assert!(
                kept.contains(&json!(video(&stems[n]))),
                "said once its video is kept: {done}"
            );
            assert_eq!(kept.len(), n + 1, "{done}");
        }
        assert!(untoward(&rig).is_empty(), "{:?}", untoward(&rig));
    }

    #[tokio::test]
    async fn a_tenant_in_line_gets_the_gpu_once_a_take_is_done_and_the_next_take_waits_for_it() {
        let rig = Rig::new().await;
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "done").await;
        rig.set("hold", "");
        let two = rig.added(&id).await;
        rig.take_reaches(&id, two, "generating").await;
        // another tenant asks for the GPU while the second take is made: it is first in line
        rig.set("next_tenant", "render");
        let three = rig.added(&id).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(
            rig.take(&id, two).await["phase"],
            "generating",
            "not taken away"
        );
        rig.clear("hold");
        rig.take_reaches(&id, two, "done").await;
        waits_for(&rig, &id, three, "Render").await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert_eq!(
            sent(&rig, &stem(&id, three)),
            0,
            "not begun while the other tenant has the GPU"
        );
        assert_eq!(rig.take(&id, three).await["phase"], "waiting");
        // the other tenant is done with the GPU
        rig.clear("gpu_busy");
        let made = rig.take_reaches(&id, three, "done").await;
        assert_eq!(made["failure"], Value::Null, "{made}");
        for n in [1, two, three] {
            assert_eq!(rig.take(&id, n).await["phase"], "done", "take {n}");
            assert_eq!(sent(&rig, &stem(&id, n)), 1, "take {n} made once");
        }
        said_done(&rig, 3).await;
        assert!(untoward(&rig).is_empty(), "{:?}", untoward(&rig));
    }

    #[tokio::test]
    async fn comfyui_is_not_stopped_under_a_take_before_it_says_it_is_done() {
        let rig = Rig::new().await;
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        // stopped while it is made
        let (status, job) = rig.cancel_take(&id, "1").await;
        assert_eq!(status, 200, "{job}");
        rig.take_reaches(&id, 1, "cancelled").await;
        said_done(&rig, 1).await;
        // failed in ComfyUI
        rig.set("comfy_error", "");
        rig.clear("hold");
        let two = rig.added(&id).await;
        rig.take_reaches(&id, two, "failed").await;
        said_done(&rig, 2).await;
        rig.clear("comfy_error");
        // made, while the queue is held: the GPU is given back after it
        rig.set("hold", "");
        let three = rig.added(&id).await;
        rig.take_reaches(&id, three, "generating").await;
        let (status, held) = rig
            .send(
                Method::PUT,
                "/api/hold",
                json!({"by": "render", "reason": "確認"}),
            )
            .await;
        assert_eq!(status, 200, "{held}");
        rig.clear("hold");
        rig.take_reaches(&id, three, "done").await;
        said_done(&rig, 3).await;
        rig.posted("gpu-switch", "/api/release").await;
        // the GPU is given back only between a done and the next lease
        let steps = steps(&rig);
        let mut leased = false;
        for step in &steps {
            match step.as_str() {
                "lease" => leased = true,
                "done" => leased = false,
                "release" => assert!(!leased, "given back under a take: {steps:?}"),
                _ => {}
            }
        }
        assert_eq!(
            steps.iter().filter(|step| *step == "done").count(),
            3,
            "{steps:?}"
        );
        assert!(untoward(&rig).is_empty(), "{:?}", untoward(&rig));
    }

    #[tokio::test]
    async fn a_take_that_held_the_lease_when_the_desk_was_killed_is_followed_and_not_sent_again() {
        let mut rig = Rig::new().await;
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        rig.kill_server(KILL);
        rig.start_server().await;
        let deadline = Instant::now() + Duration::from_secs(20);
        while rig.posts("gpu-switch", "/api/switch").len() < 2 {
            assert!(
                Instant::now() < deadline,
                "the lease was not asked for again"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(
            rig.posts("gpu-switch", "/api/done").is_empty(),
            "not done yet"
        );
        rig.clear("hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["failure"], Value::Null, "{job}");
        let dones = said_done(&rig, 1).await;
        assert_eq!(sent(&rig, &id), 1, "not sent again");
        assert!(
            dones[0]["output"]
                .as_array()
                .unwrap()
                .contains(&json!(video(&id))),
            "{dones:?}"
        );
        assert_eq!(dones[0]["done"], 1, "{dones:?}");
        assert_eq!(dones[0]["held"], true, "the lease was held on: {dones:?}");
        assert!(untoward(&rig).is_empty(), "{:?}", untoward(&rig));
    }

    #[tokio::test]
    async fn a_take_whose_lease_ran_out_while_the_desk_was_stopped_waits_for_the_gpu_and_is_made_again()
     {
        let mut rig = Rig::new().await;
        rig.set("lease_seconds", "2");
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        rig.kill_server(KILL);
        // the lease runs out without being renewed, and the GPU goes to another tenant, which
        // stops ComfyUI: it forgets the take
        tokio::time::sleep(Duration::from_millis(2500)).await;
        rig.set("owner", "render");
        rig.set("gpu_busy", "");
        rig.set("comfy_restarted", "");
        rig.start_server().await;
        waits_for(&rig, &id, 1, "Render").await;
        assert!(rig.path("lease_expired").exists(), "the lease ran out");
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert_eq!(
            sent(&rig, &id),
            1,
            "not sent while the other tenant has the GPU"
        );
        rig.clear("gpu_busy");
        sent_times(&rig, &id, 2).await;
        rig.clear("hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["failure"], Value::Null, "{job}");
        assert_eq!(job["sends"], 2, "made again, once");
        assert_eq!(rig.saved(), [video(&id)], "one video");
        let dones = said_done(&rig, 1).await;
        assert_eq!(
            dones[0]["held"], true,
            "the lease was taken again: {dones:?}"
        );
        assert!(!rig.path("stopped_before_done").exists());
    }

    #[tokio::test]
    async fn a_take_whose_lease_was_taken_back_waits_for_the_gpu_and_is_made_once() {
        let rig = Rig::new().await;
        // renewed every second
        rig.set("lease_seconds", "2");
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        // gpu-switch takes the lease back at its next renewal, hands the GPU to the tenant in
        // line and stops ComfyUI
        rig.set("take_back", "render");
        waits_for(&rig, &id, 1, "Render").await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let job = rig.job(&id).await;
        assert_eq!(job["phase"], "waiting", "not failed: {job}");
        assert_eq!(
            sent(&rig, &id),
            1,
            "not sent while the other tenant has the GPU"
        );
        rig.clear("gpu_busy");
        // ComfyUI was started anew and lost it: it is made again
        sent_times(&rig, &id, 2).await;
        rig.clear("hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["failure"], Value::Null, "{job}");
        assert_eq!(rig.saved(), [video(&id)], "made once, and kept");
        let dones = said_done(&rig, 1).await;
        assert_eq!(dones[0]["done"], 1, "{dones:?}");
        assert_eq!(
            dones[0]["held"], true,
            "the lease was taken again: {dones:?}"
        );
        assert!(!rig.path("stopped_before_done").exists());
    }

    #[tokio::test]
    async fn a_take_whose_lease_is_taken_back_twice_is_made_all_the_same() {
        let rig = Rig::new().await;
        rig.set("lease_seconds", "2");
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        for times in [2, 3] {
            rig.set("take_back", "render");
            waits_for(&rig, &id, 1, "Render").await;
            rig.clear("gpu_busy");
            sent_times(&rig, &id, times).await;
            rig.take_reaches(&id, 1, "generating").await;
        }
        rig.clear("hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(
            job["failure"],
            Value::Null,
            "not lost by ComfyUI itself: {job}"
        );
        assert_eq!(rig.saved(), [video(&id)]);
        said_done(&rig, 1).await;
    }

    #[tokio::test]
    async fn a_switch_that_does_not_answer_while_a_take_is_made_fails_nothing() {
        let rig = Rig::new().await;
        rig.set("lease_seconds", "2");
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        // longer than the lease lasts
        rig.set("switch_down", "");
        tokio::time::sleep(Duration::from_secs(3)).await;
        rig.clear("switch_down");
        let renewed = steps(&rig).len();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !rig.path("lease_expired").exists() || steps(&rig).len() == renewed {
            assert!(
                Instant::now() < deadline,
                "not renewed again: {:?}",
                steps(&rig)
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        rig.clear("hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["failure"], Value::Null, "{job}");
        let dones = said_done(&rig, 1).await;
        assert_eq!(
            dones[0]["held"], true,
            "the lease that ran out was held anew: {dones:?}"
        );
        assert_eq!(sent(&rig, &id), 1);
        assert!(!rig.path("stopped_before_done").exists());
    }

    /// How often the desk said in its log that a take waits for gpu-switch to answer.
    fn waits_said(rig: &Rig) -> usize {
        std::fs::read_to_string(rig.path("server.log"))
            .unwrap_or_default()
            .lines()
            .filter(|line| line.contains("WARN") && line.contains("waits for gpu-switch"))
            .count()
    }

    /// Waits until the desk said `times` times in its log that a take waits for gpu-switch.
    async fn said_it_waits(rig: &Rig, times: usize) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while waits_said(rig) < times {
            assert!(
                Instant::now() < deadline,
                "said {} times that it waits for gpu-switch",
                waits_said(rig)
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    #[tokio::test]
    async fn a_take_begun_while_gpu_switch_does_not_answer_waits_for_it_and_is_made_once_it_answers()
     {
        let mut rig = Rig::new().await;
        // stopped, or being started anew by an update
        rig.set("switch_down", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        waits_for(&rig, &id, 1, "gpu-switch").await;
        // asked again and again meanwhile
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let take = rig.take(&id, 1).await;
        assert_eq!(take["phase"], "waiting", "not failed: {take}");
        assert_eq!(take["waiting_for"], json!(["gpu-switch"]), "{take}");
        assert_eq!(waits_said(&rig), 1, "said once, however often it asks");
        // a desk that starts again meanwhile waits on
        rig.kill_server(KILL);
        rig.start_server().await;
        said_it_waits(&rig, 2).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        let take = rig.take(&id, 1).await;
        assert_eq!(take["phase"], "waiting", "not failed: {take}");
        assert_eq!(take["waiting_for"], json!(["gpu-switch"]), "{take}");
        rig.clear("switch_down");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["failure"], Value::Null, "{job}");
        said_done(&rig, 1).await;
        rig.posted("gpu-switch", "/api/release").await;
        assert_eq!(
            steps(&rig),
            ["lease", &format!("prompt {id}"), "done", "release"],
            "made once gpu-switch answers"
        );
        assert!(untoward(&rig).is_empty(), "{:?}", untoward(&rig));
    }

    #[tokio::test]
    async fn a_take_in_line_waits_on_while_gpu_switch_does_not_answer() {
        let rig = Rig::new().await;
        rig.set("owner", "render");
        rig.set("gpu_busy", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        waits_for(&rig, &id, 1, "Render").await;
        // gpu-switch is started anew: what stood in its line is cut off
        rig.set("switch_down", "");
        waits_for(&rig, &id, 1, "gpu-switch").await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert_eq!(rig.take(&id, 1).await["phase"], "waiting", "not failed");
        // it answers again while the other tenant is still at work
        rig.clear("switch_down");
        waits_for(&rig, &id, 1, "Render").await;
        rig.clear("gpu_busy");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["failure"], Value::Null, "{job}");
        assert_eq!(sent(&rig, &id), 1);
        said_done(&rig, 1).await;
        assert!(untoward(&rig).is_empty(), "{:?}", untoward(&rig));
    }

    #[tokio::test]
    async fn a_take_comfyui_lost_while_gpu_switch_does_not_answer_waits_for_it_and_is_made_again() {
        let rig = Rig::new().await;
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        // ComfyUI is started anew and forgets the take, while gpu-switch does not answer
        rig.set("switch_down", "");
        rig.set("comfy_restarted", "");
        waits_for(&rig, &id, 1, "gpu-switch").await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let job = rig.job(&id).await;
        assert_eq!(job["phase"], "waiting", "not failed: {job}");
        assert_eq!(
            sent(&rig, &id),
            1,
            "the GPU is asked for before it is sent again"
        );
        rig.clear("switch_down");
        sent_times(&rig, &id, 2).await;
        rig.clear("hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["failure"], Value::Null, "{job}");
        assert_eq!(job["sends"], 2, "made again, once");
        assert_eq!(rig.saved(), [video(&id)]);
        said_done(&rig, 1).await;
    }

    #[tokio::test]
    async fn a_take_left_in_a_comfyui_that_stopped_waits_for_gpu_switch_to_start_it_again() {
        let mut rig = Rig::new().await;
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        rig.kill_server(KILL);
        // the machine is started anew: ComfyUI is stopped, and gpu-switch does not answer yet
        rig.set("comfy_off", "");
        rig.set("switch_down", "");
        rig.clear("owner");
        rig.start_server().await;
        waits_for(&rig, &id, 1, "gpu-switch").await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let job = rig.job(&id).await;
        assert_eq!(job["phase"], "waiting", "not failed: {job}");
        // gpu-switch hands the GPU over, which starts ComfyUI anew: it lost the take
        rig.clear("switch_down");
        sent_times(&rig, &id, 2).await;
        rig.clear("hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["failure"], Value::Null, "{job}");
        assert_eq!(job["sends"], 2, "made again, once");
        let dones = said_done(&rig, 1).await;
        assert_eq!(dones[0]["held"], true, "{dones:?}");
    }

    #[tokio::test]
    async fn a_take_whose_comfyui_was_stopped_for_another_tenant_waits_for_gpu_switch_however_long()
    {
        let rig = Rig::new().await;
        rig.set("lease_seconds", "2");
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        // the lease is taken back and ComfyUI stopped for another tenant; then gpu-switch is
        // started anew, and does not answer for longer than ComfyUI is looked at before it
        // counts as gone
        rig.set("take_back", "render");
        waits_for(&rig, &id, 1, "Render").await;
        rig.set("switch_down", "");
        waits_for(&rig, &id, 1, "gpu-switch").await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        let job = rig.job(&id).await;
        assert_eq!(job["phase"], "waiting", "not failed: {job}");
        rig.clear("switch_down");
        waits_for(&rig, &id, 1, "Render").await;
        rig.clear("gpu_busy");
        sent_times(&rig, &id, 2).await;
        rig.clear("hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["failure"], Value::Null, "{job}");
        assert_eq!(rig.saved(), [video(&id)], "made once, and kept");
        let dones = said_done(&rig, 1).await;
        assert_eq!(dones[0]["held"], true, "{dones:?}");
    }

    #[tokio::test]
    async fn a_take_a_killed_desk_left_in_comfyui_is_followed_while_gpu_switch_does_not_answer() {
        let mut rig = Rig::new().await;
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        rig.kill_server(KILL);
        rig.set("switch_down", "");
        rig.start_server().await;
        // ComfyUI ends the take while gpu-switch still does not answer
        rig.clear("hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["failure"], Value::Null, "{job}");
        assert_eq!(sent(&rig, &id), 1, "not sent again");
        assert_eq!(waits_said(&rig), 0, "ComfyUI is followed meanwhile");
        rig.clear("switch_down");
        rig.posted("gpu-switch", "/api/release").await;
    }

    #[tokio::test]
    async fn a_take_that_waits_for_gpu_switch_is_stopped_when_asked_and_the_desk_goes_on() {
        let rig = Rig::new().await;
        rig.set("switch_down", "");
        let first = rig.ordered(words("一本目")).await;
        waits_for(&rig, &first, 1, "gpu-switch").await;
        let (status, job) = rig.cancel_take(&first, "1").await;
        assert_eq!(status, 200, "{job}");
        let take = rig.take_reaches(&first, 1, "cancelled").await;
        assert_eq!(take["failure"], Value::Null, "{take}");
        rig.clear("switch_down");
        let second = rig.ordered(words("二本目")).await;
        let job = rig.reaches(&second, "done").await;
        assert_eq!(job["failure"], Value::Null, "{job}");
        rig.posted("gpu-switch", "/api/release").await;
        assert_eq!(
            steps(&rig),
            ["lease", &format!("prompt {second}"), "done", "release"],
            "the stopped take was never sent, and took no lease"
        );
    }

    #[tokio::test]
    async fn a_take_fails_at_once_when_gpu_switch_answers_with_an_error() {
        let rig = Rig::new().await;
        for (code, said) in [
            ("500", "comfyui.service did not start"),
            ("404", "no tenant \"video\""),
        ] {
            rig.set("switch_error", code);
            let id = rig.ordered(words("猫が振り向く")).await;
            let job = rig.reaches(&id, "failed").await;
            assert_eq!(job["failure"]["at"], "gpu", "{code}: {job}");
            assert_eq!(
                job["failure"]["message"],
                format!("gpu-switch: {said}"),
                "{code}: {job}"
            );
            rig.clear("switch_error");
        }
        assert_eq!(
            rig.posts("gpu-switch", "/api/switch").len(),
            2,
            "asked once each"
        );
        assert!(rig.posts("comfyui", "/prompt").is_empty());
    }

    #[tokio::test]
    async fn a_take_longer_than_its_lease_renews_it_and_keeps_it() {
        let rig = Rig::new().await;
        rig.set("lease_seconds", "2");
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        tokio::time::sleep(Duration::from_millis(4500)).await;
        let leases = steps(&rig).iter().filter(|step| *step == "lease").count();
        assert!(leases >= 4, "taken once and renewed every second: {leases}");
        rig.clear("hold");
        rig.reaches(&id, "done").await;
        said_done(&rig, 1).await;
        rig.posted("gpu-switch", "/api/release").await;
        assert!(untoward(&rig).is_empty(), "{:?}", untoward(&rig));
    }

    #[tokio::test]
    async fn under_an_r18_label_a_take_says_it_is_done_once_its_entry_left_comfyuis_history() {
        let rig = Rig::new().await;
        let zone = rig.label("夜", true).await;
        let id = rig.ordered(words("猫が振り向く").text("label", zone)).await;
        rig.reaches(&id, "done").await;
        said_done(&rig, 1).await;
        let steps = steps(&rig);
        let forget = steps.iter().position(|step| step == "forget");
        let done = steps.iter().position(|step| step == "done");
        assert!(
            forget.is_some() && forget < done,
            "the entry goes before done: {steps:?}"
        );
        assert!(untoward(&rig).is_empty(), "{:?}", untoward(&rig));
    }

    #[tokio::test]
    async fn a_held_queue_says_the_take_under_way_is_done_and_asks_for_no_next_lease() {
        let rig = Rig::new().await;
        rig.set("hold", "");
        let first = rig.ordered(words("一本目")).await;
        rig.reaches(&first, "generating").await;
        let second = rig.ordered(words("二本目")).await;
        rig.reaches(&second, "queued").await;
        let (status, held) = rig
            .send(
                Method::PUT,
                "/api/hold",
                json!({"by": "render", "reason": "確認"}),
            )
            .await;
        assert_eq!(status, 200, "{held}");
        rig.clear("hold");
        rig.reaches(&first, "done").await;
        rig.posted("gpu-switch", "/api/release").await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert_eq!(
            steps(&rig),
            ["lease", &format!("prompt {first}"), "done", "release"]
        );
        assert_eq!(rig.job(&second).await["phase"], "queued");
        let (status, lifted) = rig
            .send(Method::DELETE, "/api/hold?by=render", Value::Null)
            .await;
        assert_eq!(status, 200, "{lifted}");
        rig.reaches(&second, "done").await;
        said_done(&rig, 2).await;
        assert!(untoward(&rig).is_empty(), "{:?}", untoward(&rig));
    }

    #[tokio::test]
    async fn a_switch_older_than_leases_is_asked_as_before() {
        let rig = Rig::new().await;
        rig.set("switch_old", "");
        rig.set("hold", "");
        let first = rig.ordered(words("一本目")).await;
        rig.reaches(&first, "generating").await;
        let second = rig.ordered(words("二本目")).await;
        rig.reaches(&second, "queued").await;
        rig.clear("hold");
        rig.reaches(&second, "done").await;
        let job = rig.reaches(&first, "done").await;
        assert_eq!(job["failure"], Value::Null, "{job}");
        rig.posted("gpu-switch", "/api/release").await;
        assert_eq!(
            steps(&rig),
            [
                "lease",
                "ask",
                &format!("prompt {first}"),
                "lease",
                "ask",
                &format!("prompt {second}"),
                "release"
            ],
            "each take tries a lease, and asks as before"
        );
        assert!(rig.posts("gpu-switch", "/api/done").is_empty());
    }

    /// The requests that took the GPU back from the tenant by force.
    fn forced(rig: &Rig) -> Vec<Value> {
        rig.posts("gpu-switch", "/api/release")
            .into_iter()
            .filter(|body| body["force"] == true)
            .collect()
    }

    /// A desk that takes ComfyUI for stuck once it has not moved on with a take for `seconds`.
    async fn stalling(seconds: u32) -> Rig {
        Rig::set_up(Setup {
            stall: Some(seconds),
            ..Setup::default()
        })
        .await
    }

    #[tokio::test]
    async fn a_take_comfyui_is_stuck_with_has_comfyui_started_anew_and_is_sent_once_more() {
        let rig = stalling(1).await;
        rig.set("comfy_stuck", "");
        rig.set("release_hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        // what the take says while gpu-switch takes the GPU back
        waits_for(&rig, &id, 1, "ComfyUI restart").await;
        rig.clear("release_hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["failure"], Value::Null, "{job}");
        assert_eq!(job["sends"], 2, "sent once more: {job}");
        assert_eq!(forced(&rig), [json!({"tenant": "video", "force": true})]);
        let dones = said_done(&rig, 1).await;
        assert_eq!(dones[0]["held"], true, "under a new lease: {dones:?}");
        let prompt = format!("prompt {id}");
        assert_eq!(
            steps(&rig)[..6],
            ["lease", &prompt, "release", "lease", &prompt, "done"],
            "the GPU taken back, asked for again, and the take sent again"
        );
        assert_eq!(rig.saved(), [video(&id)], "made once, and kept");
    }

    #[tokio::test]
    async fn a_take_comfyui_is_stuck_with_again_after_it_was_started_anew_fails_and_says_why() {
        let rig = stalling(1).await;
        rig.set("comfy_stuck", "always");
        let id = rig.ordered(words("猫が振り向く")).await;
        let job = rig.reaches(&id, "failed").await;
        assert_eq!(job["failure"]["at"], "comfyui", "{job}");
        assert_eq!(
            job["failure"]["message"],
            "ComfyUI did not move on with the take for 1 s, also after it was started anew"
        );
        assert_eq!(job["sends"], 2, "{job}");
        assert_eq!(forced(&rig).len(), 1, "started anew once");
        said_done(&rig, 1).await;
    }

    #[tokio::test]
    async fn a_take_whose_comfyui_gives_no_answer_is_made_once_it_is_started_anew_and_so_is_the_next()
     {
        let rig = stalling(4).await;
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        let two = rig.added(&id).await;
        // ComfyUI stops answering, while the GPU stays the tenant's
        rig.set("comfy_off", "");
        // longer than twenty looks at the tempo of the tests
        tokio::time::sleep(Duration::from_secs(3)).await;
        let take = rig.take(&id, 1).await;
        assert_eq!(take["phase"], "generating", "not failed: {take}");
        assert!(forced(&rig).is_empty(), "not taken for stuck yet");
        rig.clear("hold");
        let made = rig.take_reaches(&id, 1, "done").await;
        assert_eq!(made["failure"], Value::Null, "{made}");
        assert_eq!(made["sends"], 2, "{made}");
        assert_eq!(forced(&rig).len(), 1, "started anew once");
        let next = rig.take_reaches(&id, two, "done").await;
        assert_eq!(next["failure"], Value::Null, "{next}");
        assert_eq!(sent(&rig, &stem(&id, two)), 1, "the next take made once");
        said_done(&rig, 2).await;
    }

    #[tokio::test]
    async fn a_take_gpu_switch_took_the_gpu_back_from_twice_for_a_comfyui_without_answer_fails() {
        let rig = Rig::new().await;
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        rig.posted("comfyui", "/prompt").await;
        // ComfyUI gives no answer, and gpu-switch takes the GPU back for it and starts it anew
        rig.set("comfy_off", "");
        rig.set("hung", "");
        sent_times(&rig, &id, 2).await;
        // the same once more
        rig.set("comfy_off", "");
        rig.set("hung", "");
        let job = rig.reaches(&id, "failed").await;
        assert_eq!(
            job["failure"]["message"],
            "gpu-switch took the GPU back, ComfyUI giving no answer on the take, also after it was started anew"
        );
        assert_eq!(sent(&rig, &id), 2, "not sent a third time");
        assert!(forced(&rig).is_empty(), "gpu-switch took it back by itself");
    }

    #[tokio::test]
    async fn a_take_comfyui_keeps_moving_on_with_is_not_taken_for_stuck_however_long_it_takes() {
        let rig = stalling(1).await;
        rig.set("hold", "");
        let id = rig.ordered(words("猫が振り向く")).await;
        rig.reaches(&id, "generating").await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        rig.clear("hold");
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["sends"], 1, "{job}");
        assert!(forced(&rig).is_empty(), "never taken for stuck");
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
        let label = rig.label("解説", false).await;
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
        let label = rig.label("解説", false).await;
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
        let label = rig.label("解説", false).await;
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
        let label = rig.label("解説", false).await;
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
        let label = rig.label("解説", false).await;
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
        let night = rig.label("夜", true).await;
        let zoned = a_still(&rig, &night).await;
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
                Form::new().text("ref", format!("job:{zoned}/ref1.png")),
                &path,
                400,
                Some("label_zoned"),
            ),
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

    #[tokio::test]
    async fn the_pictures_added_to_a_template_lie_in_the_zone_with_it() {
        let rig = Rig::qwen().await;
        let (label, _, white, path) = a_template(&rig).await;
        let hat = Form::new().part("ref", file(png(30, 20), "hat.png"));
        assert_eq!(given(&rig, &path, hat).await.0, 201);
        let night = rig.label("夜", true).await;
        let zoned = a_still(&rig, &night).await;
        // under an R18 label a picture of the zone is its own, and the pictures lie in the zone
        let moon = add(&rig, &night, &zoned, 1, "月").await;
        let inside = format!("/api/labels/{night}/templates/{moon}/pictures");
        let base = Form::new().text("ref", format!("job:{zoned}/base.png"));
        let (status, answer) = given(&rig, &inside, base).await;
        assert_eq!(status, 201, "{answer}");
        let theirs = ref_files(&answer);
        let zone = format!("state/r18/phrases/{night}/{moon}");
        assert_eq!(rig.files(&zone).len(), 4);
        assert!(!rig.path(&format!("state/phrases/{night}")).exists());
        for logged in ["月", "白い猫", "hat.png"] {
            assert!(rig.logged(logged).is_empty(), "{:?}", rig.logged(logged));
        }

        // made R18 and ordinary again, the pictures added go along with the template
        let dir = format!("state/phrases/{label}/{white}");
        let on_disk = kept_in(&rig, &dir);
        let mine = ref_files(&listed(&rig, &label).await);
        let label_path = format!("/api/labels/{label}");
        for r18 in [true, false] {
            let (status, _) = rig
                .send(Method::PATCH, &label_path, json!({"r18": r18}))
                .await;
            assert_eq!(status, 200);
            let zone = format!("state/r18/phrases/{label}/{white}");
            let (there, not_there) = if r18 { (&zone, &dir) } else { (&dir, &zone) };
            assert_eq!(kept_in(&rig, there), on_disk, "r18 {r18}");
            assert!(!rig.path(not_there).exists(), "r18 {r18}");
            assert_eq!(ref_files(&listed(&rig, &label).await), mine);
        }
        assert_eq!(ref_files(&listed(&rig, &night).await), theirs);
    }

    /// Whether a file under the state of the rig holds `text`.
    fn holds(rig: &Rig, file: &str, text: &str) -> bool {
        std::fs::read_to_string(rig.path(file)).is_ok_and(|kept| kept.contains(text))
    }

    #[tokio::test]
    async fn the_templates_of_a_label_made_r18_go_into_the_zone_with_their_pictures() {
        let mut rig = Rig::qwen().await;
        let label = rig.label("夜", false).await;
        let other = rig.label("昼", false).await;
        let job = a_still(&rig, &label).await;
        let white = add(&rig, &label, &job, 1, "白い背景").await;
        let elsewhere = a_still(&rig, &other).await;
        add(&rig, &other, &elsewhere, 1, "線").await;
        let (outside, inside) = (
            format!("state/phrases/{label}"),
            format!("state/r18/phrases/{label}"),
        );
        assert!(holds(&rig, &format!("{outside}.json"), "白い背景"));
        assert!(rig.path(&format!("{outside}/{white}/ref1.png")).is_file());

        let path = format!("/api/labels/{label}");
        let (status, _) = rig.send(Method::PATCH, &path, json!({"r18": true})).await;
        assert_eq!(status, 200);
        assert!(
            holds(&rig, &format!("{inside}.json"), "白い背景"),
            "in the zone"
        );
        assert!(rig.path(&format!("{inside}/{white}/ref1.png")).is_file());
        assert!(
            rig.path(&format!("{inside}/{white}/ref1.thumb.jpg"))
                .is_file()
        );
        let mut outside_files = rig.files("state/phrases");
        outside_files.sort();
        assert_eq!(
            outside_files,
            [other.clone(), format!("{other}.json")],
            "nothing of it left outside"
        );
        let (status, _, _) = rig
            .fetched(&format!(
                "/api/labels/{label}/templates/{white}/pictures/ref1.png"
            ))
            .await;
        assert_eq!(status, 200, "told to its name");
        // asked for anything else, the desk tells nothing of them
        for path in [
            "/api/labels".to_owned(),
            "/api/jobs".to_owned(),
            "/api/jobs?label=default".to_owned(),
            format!("/api/labels/{other}/templates"),
            "/api/labels/default/templates".to_owned(),
        ] {
            let (_, answer) = rig.get(&path).await;
            assert!(!answer.to_string().contains("白い背景"), "{path}: {answer}");
        }
        let (status, _, _) = rig
            .fetched(&format!(
                "/api/labels/{other}/templates/{white}/pictures/ref1.png"
            ))
            .await;
        assert_eq!(status, 404, "not under another label");
        // one added in the zone stays in it
        let shadow = add(&rig, &label, &job, 2, "影").await;
        assert!(rig.path(&format!("{inside}/{shadow}/ref1.png")).is_file());
        assert!(!rig.path(&format!("{outside}.json")).exists() && !rig.path(&outside).exists());

        let (status, _) = rig.send(Method::PATCH, &path, json!({"r18": false})).await;
        assert_eq!(status, 200);
        assert!(
            holds(&rig, &format!("{outside}.json"), "影"),
            "out of the zone again"
        );
        assert!(rig.path(&format!("{outside}/{shadow}/ref1.png")).is_file());
        assert!(!rig.path(&format!("{inside}.json")).exists() && !rig.path(&inside).exists());
        assert_eq!(names(&listed(&rig, &label).await), ["白い背景", "影"]);
        for logged in ["白い背景", "影", "線", WHITE] {
            assert!(rig.logged(logged).is_empty(), "{:?}", rig.logged(logged));
        }

        // The label was written R18 and the desk stopped before its templates followed (into
        // the zone), or after they had left it (out of the zone): the same files either way.
        let (status, _) = rig.send(Method::PATCH, &path, json!({"r18": true})).await;
        assert_eq!(status, 200);
        rig.stop_server();
        std::fs::rename(
            rig.path(&format!("{inside}.json")),
            rig.path(&format!("{outside}.json")),
        )
        .unwrap();
        std::fs::rename(rig.path(&inside), rig.path(&outside)).unwrap();
        rig.start_server().await;
        assert!(!rig.path(&format!("{outside}.json")).exists() && !rig.path(&outside).exists());
        assert!(rig.path(&format!("{inside}/{white}/ref1.png")).is_file());
        assert_eq!(names(&listed(&rig, &label).await), ["白い背景", "影"]);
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
        let label = rig.label("夜", false).await;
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
        "cancelled",
        "chosen",
        "chosen.five-second",
        "chosen.five-third",
        "chosen.four-third",
        "chosen.second",
        "chosen.still-fourth",
        "chosen.third",
        "chosen.three-second",
        "chosen.three-third",
        "deleted",
        "deleted.making",
        "depot",
        "depot.none",
        "depot.refs",
        "depot.zone",
        "export-forgotten",
        "export-started",
        "export.done",
        "export.done-zone",
        "export.failed",
        "export.none",
        "export.sending",
        "flow",
        "flow-kept",
        "hold",
        "hold-lifted",
        "hold-placed",
        "hold.agent",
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
        "labels.rename-refused",
        "labels.zone-refused",
        "labels.zoning",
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
        "refused",
        "refused.export-running",
        "refused.gone",
        "refused.gone-first",
        "refused.name-taken",
        "refused.template-taken",
        "refused.templates",
        "retaken",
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

    /// A depot of two pictures, one of them under a label: as the page's tests begin with it.
    fn depot(rig: &Rig) {
        std::fs::create_dir_all(rig.path("depot/threejs")).unwrap();
        for name in ["office.png", "other.png"] {
            std::fs::write(rig.path(&format!("depot/threejs/{name}")), png(2, 1)).unwrap();
        }
        rig.set(
            "depot.json",
            &json!({"items": [
                {"kind": "image", "source": "threejs", "path": "office.png", "modified_ms": 2,
                 "trashed_ms": null, "title": "執務室", "labels": ["moca"], "width": 2, "height": 1},
                {"kind": "image", "source": "threejs", "path": "other.png", "modified_ms": 1,
                 "trashed_ms": null, "title": null, "labels": [], "width": 2, "height": 1},
            ]})
            .to_string(),
        );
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
            .ask(rig, "depot", "GET", "/api/depot/pictures", Sent::Nothing)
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
        let added = json!({"name": "解説", "r18": false});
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
    async fn the_answers_about_the_desk_and_its_labels_are_the_samples() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        depot(&rig);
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
        // refine, upscale, milestone and keyframe import samples
        let (draft_id, kf_id) = redesign_samples(&rig, &mut samples, &id).await;
        gone(draft_id).await;
        gone(kf_id).await;
        samples
            .ask(&rig, "label-removed", "DELETE", &path, Sent::Nothing)
            .await;
        samples.compare();
    }

    async fn redesign_samples(rig: &Rig, samples: &mut Samples, label: &str) -> (String, String) {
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
        (draft_id, kf_id)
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

        let label = rig.label("出来た", false).await;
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

        let label = rig.label("失敗", false).await;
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
        let label = rig.label("書いている", false).await;
        rig.set("llm_hold", "");
        let for_the_prompt = order(&rig, &label).await;
        listed_in(&rig, &mut samples, "jobs.writing", &label, "writing").await;
        rig.clear("llm_hold");
        rig.reaches(&for_the_prompt, "done").await;

        let label = rig.label("GPU を待つ", false).await;
        rig.set("gpu_busy", "");
        let for_the_gpu = order(&rig, &label).await;
        // the desk names who holds the GPU once gpu-switch has told it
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
        rig.clear("gpu_busy");
        rig.reaches(&for_the_gpu, "done").await;

        let label = rig.label("作っている", false).await;
        rig.set("hold", "");
        let generating = order(&rig, &label).await;
        listed_in(&rig, &mut samples, "jobs.generating", &label, "generating").await;
        let label = rig.label("順番待ち", false).await;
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
        let label = rig.label("入れ替え", false).await;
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
        let label = rig.label("モデル違い", false).await;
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

        let label = rig.label("移す先", false).await;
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
        let label = rig.label("絵つき", false).await;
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

        let label = rig.label("静止画", false).await;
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
        let label = rig.label("段", false).await;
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

        // a picture of the depot that is not there any more
        let gone = words(WORDS).text("ref", "depot:threejs/office.png");
        samples
            .ask(&rig, "refused.gone", "POST", "/api/jobs", Sent::Form(gone))
            .await;
        // the same, the picture a video begins with
        let gone = words(WORDS).text("first", "depot:threejs/office.png");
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
    async fn the_answers_about_the_depots_labels_are_the_samples() {
        let rig = Rig::new().await;
        depot(&rig);
        let mut samples = Samples::default();
        // the depot holds nothing under the name of the default label
        let path = "/api/depot/pictures?label=default&from=default";
        samples
            .ask(&rig, "depot.none", "GET", path, Sent::Nothing)
            .await;
        // a reference picture an order left in the depot, under the name of its label
        let id = rig
            .ordered(
                words(WORDS)
                    .text("label", "default")
                    .part("ref", file(png(18, 32), "猫.png")),
            )
            .await;
        refs::filed(&rig, &id).await;
        samples
            .ask(&rig, "depot.refs", "GET", path, Sent::Nothing)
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
    async fn the_answers_about_the_depots_zone_are_the_samples() {
        let rig = Rig::new().await;
        let mut samples = Samples::default();
        let zone = rig.label("別室", true).await;
        let id = rig
            .ordered(
                words(WORDS)
                    .text("label", zone.clone())
                    .part("ref", file(png(32, 18), "picture.png")),
            )
            .await;
        refs::filed(&rig, &id).await;
        // the reference picture, left in the depot's zone under the label's name
        let path = format!("/api/depot/pictures?label={zone}&from={zone}");
        samples
            .ask(&rig, "depot.zone", "GET", &path, Sent::Nothing)
            .await;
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
        let label = rig.label("作れない静止画", false).await;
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
        let label = rig.label("食い違う静止画", false).await;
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
        let label = rig.label("作れなかった", false).await;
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
        let label = rig.label("候補", false).await;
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
        let label = rig.label("キーボード", false).await;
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
        let label = rig.label("三本", false).await;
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
        let label = rig.label("書いている間", false).await;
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
        let label = rig.label("静止画の候補", false).await;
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
        let label = rig.label("見比べる", false).await;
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
        let label = rig.label("五本目", false).await;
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
        let label = rig.label("三本目", false).await;
        let id = made_takes(&rig, &label, 4).await;
        let path = format!("/api/jobs/{id}");
        samples
            .ask(&rig, "chosen.four-third", "PATCH", &path, adopt(3))
            .await;

        // four takes made, settled on the second; one more made, two in the making, and settled
        // on the second again: the one under way is stopped first, and goes once it is
        let label = rig.label("本採用", false).await;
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
        let label = rig.label("消す", false).await;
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
    async fn the_answers_about_exports_into_the_depots_zone_and_its_labels_are_the_samples() {
        let rig = Rig::new().await;
        let mut samples = Samples::default();
        // the videos of an R18 label, where the depot does not make its label R18
        let zone = rig.label("別室", true).await;
        let id = order(&rig, &zone).await;
        rig.reaches(&id, "done").await;
        let path = format!("/api/labels/{zone}/export");
        rig.set("depot_label_refused", "");
        rig.export(&zone).await;
        rig.exported(&zone, "failed").await;
        samples
            .ask(&rig, "export.failed", "GET", &path, Sent::Nothing)
            .await;
        rig.clear("depot_label_refused");
        // tried again: the upload is held, and another export is refused meanwhile
        rig.set("depot_hold", "");
        rig.export(&zone).await;
        rig.exported(&zone, "sending").await;
        samples
            .ask(&rig, "export.sending", "GET", &path, Sent::Nothing)
            .await;
        samples
            .ask(&rig, "refused.export-running", "POST", &path, Sent::Nothing)
            .await;
        rig.clear("depot_hold");
        rig.exported(&zone, "done").await;
        samples
            .ask(&rig, "export.done-zone", "GET", &path, Sent::Nothing)
            .await;

        // an ordinary label the depot has a label of the name of, made R18: the depot does not
        // answer for a while, then it refuses
        let lessons = rig.label("講座", false).await;
        let id = order(&rig, &lessons).await;
        rig.reaches(&id, "done").await;
        rig.set(
            "depot_catalog.json",
            &json!({"labels": {"別室": true, "講座": false}, "items": []}).to_string(),
        );
        rig.set("depot_labels_hold", "");
        zoning::make_r18(&rig, &lessons, true).await;
        samples
            .ask(&rig, "labels.zoning", "GET", "/api/labels", Sent::Nothing)
            .await;
        rig.set("depot_label_refused", "");
        rig.clear("depot_labels_hold");
        zoning::failed(&rig, &lessons).await;
        let list = "/api/labels";
        samples
            .ask(&rig, "labels.zone-refused", "GET", list, Sent::Nothing)
            .await;
        rig.clear("depot_label_refused");
        zoning::settled(&rig, &lessons).await;
        // a label renamed, which the depot refuses to follow
        let url = format!("http://127.0.0.1:{}/api/labels/%E6%A3%9A", rig.depot);
        let made = rig.http.put(url).json(&json!({})).send().await.unwrap();
        assert!(made.status().is_success());
        let shelf = rig.label("棚", false).await;
        rig.set("depot_label_refused", "");
        renaming::rename(&rig, &shelf, "戸棚", None).await;
        renaming::failed(&rig, &shelf).await;
        samples
            .ask(&rig, "labels.rename-refused", "GET", list, Sent::Nothing)
            .await;
        rig.clear("depot_label_refused");
        renaming::settled(&rig, &shelf).await;
        // the name of another label
        let path = format!("/api/labels/{lessons}");
        let taken = Sent::Json(json!({"name": "未分類"}));
        samples
            .ask(&rig, "refused.name-taken", "PATCH", &path, taken)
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
        ["", "_step1", "_step2"].map(|after| format!("tmp/{stem}{after}"))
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
        assert_eq!(
            steps[0]["refs"],
            json!([{"file": "step2-ref1.png", "width": 40, "height": 40, "name": "海.png"}])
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
        assert_eq!(steps[0]["gist"], "「帽子をかぶせる」の絵です。");
        assert_eq!(steps[1]["gist"], "「背景を夜にする」の絵です。");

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
        assert_eq!(job["video"], format!("tmp/{id}_00001_.png"));
        let take = &job["takes"][0];
        assert_eq!(
            take["midway"],
            json!([
                format!("tmp/{id}_step1_00001_.png"),
                format!("tmp/{id}_step2_00001_.png"),
            ])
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
    async fn what_is_made_is_saved_apart_by_whether_its_label_is_r18() {
        let rig = Rig::stills().await;
        let zone = rig.label("zone", true).await;
        for (label, dir) in [("default".to_owned(), "tmp/"), (zone, "tmp-r18/")] {
            for (form, kept) in [
                (words("猫が振り向く"), "video.mp4"),
                (still("猫の毛を白くする"), "still.png"),
                (three(true), "still-step2.png"),
            ] {
                let id = rig.ordered(form.text("label", label.clone())).await;
                rig.reaches(&id, "done").await;
                let graph = rig.graph();
                let saves: Vec<&str> = (graph.as_object().unwrap().values())
                    .filter_map(|node| node["inputs"]["filename_prefix"].as_str())
                    .collect();
                assert!(!saves.is_empty(), "{graph}");
                assert!(saves.iter().all(|save| save.starts_with(dir)), "{saves:?}");
                if dir == "tmp-r18/" {
                    // taken out of ComfyUI's output into the zone
                    let dir = rig.path(&format!("state/r18/jobs/{id}"));
                    assert!(dir.join(kept).is_file(), "{kept} lies in the zone");
                    let deadline = Instant::now() + Duration::from_secs(10);
                    while !rig.files("output/tmp-r18").is_empty() {
                        assert!(Instant::now() < deadline, "{:?}", rig.saved());
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                }
            }
        }
        assert_eq!(
            rig.saved().len(),
            1 + 1 + 3,
            "the other label's: {:?}",
            rig.saved()
        );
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
        assert_eq!(saved_as(&rig.graph()), [format!("tmp/{id}")]);
        assert_eq!(rig.saved(), [format!("{id}_00001_.png")]);
    }

    #[tokio::test]
    async fn a_still_of_steps_made_again_leaves_nothing_of_the_making_before() {
        let rig = Rig::stills().await;
        rig.set("comfy_error", "");
        let id = rig.ordered(three(true)).await;
        rig.take_reaches(&id, 1, "failed").await;
        rig.clear("comfy_error");
        // what ComfyUI saved of the making that failed: the first step's picture, and a still,
        // the one where a version before 0.1.70 had it saved
        let left = [format!("{id}_step1_00009_.png"), format!("{id}_00009_.png")];
        for (dir, name) in ["tmp", "video/desk"].into_iter().zip(&left) {
            std::fs::create_dir_all(rig.path(&format!("output/{dir}"))).unwrap();
            std::fs::write(rig.path(&format!("output/{dir}/{name}")), png(8, 8)).unwrap();
        }
        let (status, job) = rig.retake(&id, 1).await;
        assert_eq!(status, 200, "{job}");
        let take = rig.take_reaches(&id, 1, "done").await;
        assert_eq!(
            take["midway"],
            json!([
                format!("tmp/{id}_step1_00001_.png"),
                format!("tmp/{id}_step2_00001_.png"),
            ])
        );
        let saved = rig.saved();
        assert!(left.iter().all(|name| !saved.contains(name)), "{saved:?}");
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
        let rig = Rig::stills().await;
        // outside the zone: in ComfyUI's output, gone with their take, with the takes that are
        // let go when one is settled on, and with their job
        let id = rig.ordered(three(true)).await;
        rig.reaches(&id, "done").await;
        let second = rig.added(&id).await;
        rig.take_reaches(&id, second, "done").await;
        let third = rig.added(&id).await;
        rig.take_reaches(&id, third, "done").await;
        let of = |n: u64| {
            let stem = takes::stem(&id, n);
            let mut files = vec![
                format!("{stem}_00001_.png"),
                format!("{stem}_step1_00001_.png"),
                format!("{stem}_step2_00001_.png"),
            ];
            files.sort();
            files
        };
        let saved = || {
            let mut saved = rig.saved();
            saved.sort();
            saved
        };
        let all: Vec<String> = [of(1), of(second), of(third)].concat();
        let mut all = all;
        all.sort();
        assert_eq!(saved(), all);
        let (status, _) = rig.delete_take(&id, &third.to_string()).await;
        assert_eq!(status, 204);
        let mut left = [of(1), of(second)].concat();
        left.sort();
        assert_eq!(saved(), left);
        let (status, _) = rig.settle(&id, &second.to_string()).await;
        assert_eq!(status, 200);
        assert_eq!(saved(), of(second));
        let (status, _) = rig.delete_job(&id).await;
        assert_eq!(status, 204);
        assert!(saved().is_empty(), "{:?}", saved());

        // in the zone: taken in with the job, and nothing left in ComfyUI
        let zone = rig.label("zone", true).await;
        let id = rig.ordered(three(true).text("label", zone.clone())).await;
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["video"], "still.png");
        assert_eq!(
            job["takes"][0]["midway"],
            json!(["still-step1.png", "still-step2.png"])
        );
        let dir = rig.path("state").join("r18/jobs").join(&id);
        for name in [
            "still.png",
            "still-step1.png",
            "still-step2.png",
            "step2-ref1.png",
        ] {
            assert!(dir.join(name).is_file(), "{name} lies in the zone");
        }
        let n = rig.added(&id).await;
        let take = rig.take_reaches(&id, n, "done").await;
        assert_eq!(
            take["midway"],
            json!([
                format!("still-{n}-step1.png"),
                format!("still-{n}-step2.png")
            ])
        );
        // the files leave the output when the take ends, its entry leaves the history after
        let prompt = take["prompt_id"].as_str().unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !rig.saved().is_empty() || rig.history(prompt).await != json!({}) {
            assert!(
                Instant::now() < deadline,
                "{:?} {}",
                rig.saved(),
                rig.history(prompt).await
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let (status, kind, _) = rig
            .fetched(&format!("/api/jobs/{id}/takes/{n}/midway/2"))
            .await;
        assert_eq!((status, kind.as_str()), (200, "image/png"));
        let (status, _) = rig.delete_take(&id, &n.to_string()).await;
        assert_eq!(status, 204);
        for name in [format!("still-{n}.png"), format!("still-{n}-step1.png")] {
            assert!(!dir.join(&name).exists(), "{name} went with its take");
        }
        assert!(dir.join("still-step1.png").is_file());

        // a still made outside the zone and put under the R18 label takes them along
        let id = rig.ordered(three(true)).await;
        rig.reaches(&id, "done").await;
        let (status, moved) = rig.relabel(&id, &zone).await;
        assert_eq!(status, 200, "{moved}");
        assert_eq!(
            moved["takes"][0]["midway"],
            json!(["still-step1.png", "still-step2.png"])
        );
        assert!(rig.saved().is_empty(), "{:?}", rig.saved());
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

    /// Keeps templates for `label` (`r18` or not) as the desk keeps them, each `(id, name,
    /// image model)` with the prompt `Change <Picture 1> by <id>.`; the first and `t3` with a
    /// reference picture of their own.
    fn keep(rig: &Rig, label: &str, r18: bool, templates: &[(&str, &str, &str)]) {
        let home = rig.path(if r18 {
            "state/r18/phrases"
        } else {
            "state/phrases"
        });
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
    fn three(rig: &Rig, label: &str, r18: bool) {
        let kept = [
            ("t1", "一", "画像 A"),
            ("t2", "二", "画像 A"),
            ("t3", "三", "画像 B"),
        ];
        keep(rig, label, r18, &kept);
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
        three(&rig, "default", false);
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
        keep(&rig, "default", false, &gone);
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
        assert_eq!(rig.swaps(), [a, "free", b, "free", a, "free", b]);
        assert_eq!(rig.most_held(), "1");
        let second = format!("{id}-t2");
        for (graph, stem) in [(&graphs[0], &id), (&graphs[2], &second)] {
            assert_eq!(
                saves(graph),
                [format!("tmp/{stem}_step1"), format!("tmp/{stem}_step2")]
            );
            assert_eq!(
                prompts(graph),
                ["Change <Picture 1> by t1.", "Change <Picture 1> by t2."]
            );
        }
        // the second part changes what the first saved, from the seed of its own step
        for (graph, stem, n) in [(&graphs[1], &id, 1), (&graphs[3], &second, 2)] {
            assert_eq!(saves(graph), [format!("tmp/{stem}")]);
            assert_eq!(prompts(graph), ["Change <Picture 1> by t3."]);
            assert_eq!(
                graph["load_1"]["inputs"]["image"],
                format!("tmp/{stem}_step2_00001_.png [output]")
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
        assert_eq!(take["video"], format!("tmp/{id}_00001_.png"));
        for k in [1, 2] {
            let path = format!("/api/jobs/{id}/takes/1/midway/{k}");
            assert_eq!(rig.fetched(&path).await.0, 200, "{path}");
        }
        assert_eq!(
            take["midway"],
            json!([
                format!("tmp/{id}_step1_00001_.png"),
                format!("tmp/{id}_step2_00001_.png")
            ])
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
        three(&rig, "default", false);
        let id = rig.ordered(of(&["t1", "t2"], 1, "default")).await;
        rig.reaches(&id, "done").await;
        assert_eq!(graphs(&rig).len(), 1);
        assert_eq!(
            saves(&rig.graph()),
            [format!("tmp/{id}"), format!("tmp/{id}_step1")]
        );
        assert_eq!(rig.swaps(), ["image-a.safetensors"]);
    }

    #[tokio::test]
    async fn a_take_of_templates_goes_on_after_kills_between_its_parts_and_in_one() {
        let mut rig = Rig::stills().await;
        three(&rig, "default", false);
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
        assert_eq!(job["video"], format!("tmp/{id}_00001_.png"));
    }

    #[tokio::test]
    async fn a_take_of_templates_that_fails_in_a_part_says_where_and_leaves_nothing_on_the_way() {
        let rig = Rig::stills().await;
        three(&rig, "default", false);
        let id = rig.ordered(of(&["t1", "t2", "t3"], 2, "default")).await;
        // ComfyUI refuses the second part of the first take alone
        rig.set(
            "comfy_unlisted",
            &format!("tmp/{id}_step2_00001_.png [output]"),
        );
        let failed = rig.take_reaches(&id, 1, "failed").await;
        let message = failed["failure"]["message"].as_str().unwrap();
        assert!(message.starts_with("step 3: "), "{message}");
        assert_eq!(failed["midway"], Value::Null);
        rig.take_reaches(&id, 2, "done").await;
        let mine = |stem: &str| -> Vec<String> {
            let saved = rig.saved().into_iter();
            saved
                .filter(|file| file.starts_with(&format!("{stem}_")))
                .collect()
        };
        assert!(mine(&id).is_empty(), "{:?}", rig.saved());
        // made again: from its first step, under its number
        rig.clear("comfy_unlisted");
        let (status, _) = rig.retake(&id, 1).await;
        assert_eq!(status, 200);
        let take = rig.take_reaches(&id, 1, "done").await;
        assert_eq!(take["midway"].as_array().unwrap().len(), 2);
        assert_eq!(graphs(&rig).len(), 1 + 1 + 2 + 2);
        assert_eq!(mine(&id).len(), 3, "{:?}", rig.saved());

        // stopped, or deleted, between its parts: nothing of it is left
        rig.set("comfy_slow", "");
        for stops in [true, false] {
            let n = rig.added(&id).await;
            between_parts(&rig, &id, n).await;
            let stem = format!("{id}-t{n}");
            assert_eq!(mine(&stem).len(), 2);
            let (status, _) = if stops {
                rig.cancel_take(&id, &n.to_string()).await
            } else {
                rig.delete_take(&id, &n.to_string()).await
            };
            assert!([200, 202].contains(&status), "{status}");
            let deadline = Instant::now() + Duration::from_secs(10);
            while !mine(&stem).is_empty() {
                assert!(Instant::now() < deadline, "{:?}", rig.saved());
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            if stops {
                let take = rig.take_reaches(&id, n, "cancelled").await;
                assert_eq!(take["midway"], Value::Null);
            }
        }
        let n = rig.added(&id).await;
        between_parts(&rig, &id, n).await;
        let (status, _) = rig.delete_job(&id).await;
        assert_eq!(status, 202, "the take under way goes once it is stopped");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !rig.saved().is_empty() {
            assert!(Instant::now() < deadline, "{:?}", rig.saved());
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    #[tokio::test]
    async fn a_still_of_templates_of_an_r18_label_lies_in_the_zone_and_its_flow_is_its_own() {
        let rig = Rig::stills().await;
        let zone = rig.label("zone", true).await;
        three(&rig, &zone, true);
        let id = rig.ordered(of(&["t1", "t3"], 1, &zone)).await;
        let job = rig.reaches(&id, "done").await;
        assert_eq!(job["video"], "still.png");
        assert_eq!(job["takes"][0]["midway"], json!(["still-step1.png"]));
        let dir = rig.path("state/r18/jobs").join(&id);
        for name in ["still.png", "still-step1.png", "ref1.png"] {
            assert!(dir.join(name).is_file(), "{name}");
        }
        let posts = rig.posts("comfyui", "/prompt");
        let saved = saves(&posts[1]["prompt"]);
        assert_eq!(saved, [format!("tmp-r18/{id}")]);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let mut left = Vec::new();
            for post in &posts {
                let entry = rig.history(post["prompt_id"].as_str().unwrap()).await;
                if entry != json!({}) {
                    left.push(entry);
                }
            }
            if left.is_empty() && rig.saved().is_empty() {
                break;
            }
            assert!(Instant::now() < deadline, "{left:?} {:?}", rig.saved());
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        // the flow of a label: kept with its templates, without those removed since
        let path = format!("/api/labels/{zone}/flow");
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
                &format!("/api/labels/{zone}/templates/t1"),
                Value::Null,
            )
            .await;
        assert_eq!(status, 200);
        let (_, flow) = rig.get(&path).await;
        assert_eq!(flow, json!({"templates": ["t3", "t3"], "takes": 3}));
        let kept = std::fs::read_to_string(rig.path(&format!("state/r18/phrases/{zone}.json")));
        assert!(kept.unwrap().contains("\"flow\""), "in the zone");
        assert!(!rig.path(&format!("state/phrases/{zone}.json")).exists());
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
            false,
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
        let other = rig.label("other", false).await;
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
    async fn r18_upscale_keeps_output_in_zone_and_blanks_uploaded_source_video() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let zone = rig.label("zone", true).await;
        let id = rig.ordered(words("猫").text("label", zone.clone())).await;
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
        assert!(
            rig.path(&format!("state/r18/jobs/{id}/video-2.mp4"))
                .is_file()
        );

        // Wait until R18 cleanup blanks the uploaded mp4 in ComfyUI input.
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
    async fn direct_kf_candidate_with_provenance_and_r18_zoning() {
        let mut rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let zone = rig.label("zone", true).await;
        let rough_id = rig
            .ordered(
                words("海辺のラフ動画")
                    .text("steps", "2")
                    .text("megapixels", "0.2"),
            )
            .await;
        rig.reaches(&rough_id, "done").await;
        let zoned_id = rig
            .ordered(words("秘密の動画").text("label", zone.clone()))
            .await;
        rig.reaches(&zoned_id, "done").await;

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

        // 2. Cross-zone provenance from an R18 job into an ordinary label is refused
        let res = rig
            .http
            .post(rig.url("/api/jobs/keyframe"))
            .multipart(
                Form::new()
                    .text("label", "default")
                    .text("milestone", "false")
                    .text("source_job", zoned_id)
                    .text("source_take", "1")
                    .part("picture", file(png(64, 36), "frame.png")),
            )
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), 400);
        let err: Value = res.json().await.unwrap();
        assert_eq!(err["error"], "label_zoned");

        // 3. Promoting derived KF never auto-archives source video, and provenance survives restart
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
            format!("tmp/{id}-t2_step1")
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
            format!("tmp/{id}-t2")
        );
        // Video model was unloaded before SeedVR2 loaded.
        assert_eq!(
            std::fs::read_to_string(rig.path("most_held"))
                .unwrap()
                .trim(),
            "1"
        );
        // Intermediate Stage 1 file was deleted from ComfyUI output dir.
        assert!(
            !rig.path(&format!("output/tmp/{id}-t2_step1_00001_.mp4"))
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
            format!("tmp/{id}-t2_step1"),
            "stage1 written under tmp/"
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
            format!("tmp/{id}-t2"),
            "stage2 final written under tmp/"
        );
        assert_eq!(
            std::fs::read_to_string(rig.path("most_held"))
                .expect("most_held")
                .trim(),
            "1",
            "video model unloaded before SeedVR2 loaded"
        );
        assert!(
            !rig.path(&format!("output/tmp/{id}-t2_step1_00001_.mp4"))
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

    #[tokio::test]
    async fn chained_refine_and_2x_upscale_under_zoned_label_routes_through_tmp_r18() {
        let rig = Rig::set_up(Setup {
            offer: Offer::All,
            ..Setup::default()
        })
        .await;
        let (status, created) = rig
            .send(
                Method::POST,
                "/api/labels",
                json!({"name": "限定テスト", "r18": true}),
            )
            .await;
        assert_eq!(status, 201, "{created}");
        let label_id = created["id"].as_str().expect("label id").to_owned();
        let id = rig
            .ordered(
                words("限定カット")
                    .text("label", label_id)
                    .text("steps", "2"),
            )
            .await;
        rig.reaches(&id, "done").await;

        let (status, queued) = rig
            .send(
                Method::POST,
                &format!("/api/jobs/{id}/takes/1/refine"),
                json!({"upscale": true}),
            )
            .await;
        assert_eq!(status, 201, "{queued}");
        rig.take_reaches(&id, 2, "done").await;

        let prompts = rig.posts("comfyui", "/prompt");
        assert_eq!(prompts.len(), 3, "draft + stage1 + stage2");
        assert_eq!(
            prompts[1]["prompt"]["92"]["inputs"]["filename_prefix"],
            format!("tmp-r18/{id}-t2_step1"),
            "stage1 routed to tmp-r18"
        );
        assert_eq!(
            prompts[2]["prompt"]["92"]["inputs"]["filename_prefix"],
            format!("tmp-r18/{id}-t2"),
            "stage2 routed to tmp-r18"
        );
        assert!(
            !rig.path(&format!("output/tmp-r18/{id}-t2_step1_00001_.mp4"))
                .exists(),
            "stage1 temp cleaned from tmp-r18"
        );
        assert!(
            !rig.path(&format!("output/tmp-r18/{id}-t2_00001_.mp4"))
                .exists(),
            "final video lodged out of tmp-r18"
        );
    }

    fn upscale_presets_yaml(rig: &Rig) -> String {
        format!(
            "comfyui: http://127.0.0.1:{comfy}
output_dir: {output}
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
",
            comfy = rig.comfy,
            output = rig.path("output").display(),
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
            Some(4),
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
    async fn labels_order_endpoint_reorders_and_persists_across_restart() {
        let mut rig = Rig::stand_ins();
        let yaml = upscale_presets_yaml(&rig);
        rig.start(&yaml).await;

        let (_, a) = rig
            .send(
                Method::POST,
                "/api/labels",
                json!({"name": "企画A", "r18": false}),
            )
            .await;
        let (_, b) = rig
            .send(
                Method::POST,
                "/api/labels",
                json!({"name": "企画B", "r18": false}),
            )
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
    async fn remote_comfyui_output_is_fetched_via_view_when_absent_from_output_dir() {
        let mut rig = Rig::stand_ins();
        let yaml = format!(
            "{}parallel_upscale: false\nmanage_models: false\n",
            upscale_presets_yaml(&rig)
        );
        rig.start(&yaml).await;
        rig.set("remote_only", "");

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
        for dir in [
            rig.path("output/.video-desk-clips"),
            rig.path("output/.video-desk-latents"),
        ] {
            let any = std::fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .next();
            assert!(any.is_none(), "no leftovers in {}", dir.display());
        }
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
        rig.set("remote_only", "");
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
}
