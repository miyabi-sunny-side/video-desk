//! The real binary against stand-ins for ComfyUI, gpu-switch, the LLM and the depot.
#![allow(clippy::unwrap_used)] // helpers outside #[test] fns
use reqwest::multipart::{Form, Part};
use serde_json::{Value, json};
use std::{
    io::Cursor,
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const SUPPORT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support");

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    image::RgbImage::from_pixel(width, height, image::Rgb([30, 120, 200]))
        .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

struct Rig {
    dir: tempfile::TempDir,
    fakes: Child,
    server: Option<Child>,
    port: u16,
    http: reqwest::Client,
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.stop_server();
        let _ = self.fakes.kill();
        let _ = self.fakes.wait();
    }
}

impl Rig {
    async fn new() -> Self {
        Self::with(true).await
    }

    /// `switch`: whether the desk is told about gpu-switch.
    async fn with(switch: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let ports: Vec<u16> = (0..4).map(|_| free_port()).collect();
        let fakes = Command::new("python3")
            .arg(format!("{SUPPORT}/fakes.py"))
            .arg(dir.path())
            .args(ports.iter().map(u16::to_string))
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let gpu = if switch {
            format!(
                "gpu:\n  switch: http://127.0.0.1:{}\n  tenant: video\n",
                ports[1]
            )
        } else {
            String::new()
        };
        let yaml = format!(
            "comfyui: http://127.0.0.1:{comfy}\noutput_dir: {output}\n{gpu}llm:\n  url: http://127.0.0.1:{llm}/v1\ndepot: http://127.0.0.1:{depot}\nmodel:\n  unet: unet.safetensors\n  text_encoder: te.safetensors\n  video_vae: vae.safetensors\n  audio_vae: audio.safetensors\n  steps: 8\n  sampler: euler\n  scheduler: simple\n",
            comfy = ports[0],
            output = dir.path().join("output").display(),
            llm = ports[2],
            depot = ports[3],
        );
        std::fs::write(dir.path().join("desk.yaml"), yaml).unwrap();
        let mut rig = Self {
            dir,
            fakes,
            server: None,
            port: free_port(),
            http: reqwest::Client::new(),
        };
        rig.wait_for(&format!("http://127.0.0.1:{}/queue", ports[0]))
            .await;
        rig.start_server().await;
        rig
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn set(&self, flag: &str, content: &str) {
        std::fs::write(self.path(flag), content).unwrap();
    }

    fn clear(&self, flag: &str) {
        std::fs::remove_file(self.path(flag)).unwrap();
    }

    async fn wait_for(&self, url: &str) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while self.http.get(url).send().await.is_err() {
            assert!(Instant::now() < deadline, "{url} did not come up");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    async fn start_server(&mut self) {
        let server = Command::new(env!("CARGO_BIN_EXE_video-desk"))
            .arg(self.path("desk.yaml"))
            .arg("--state")
            .arg(self.path("state"))
            .env("PORT", self.port.to_string())
            .env("LOG_LEVEL", "warn")
            .spawn()
            .unwrap();
        self.server = Some(server);
        self.wait_for(&self.url("/healthz")).await;
    }

    fn stop_server(&mut self) {
        if let Some(mut server) = self.server.take() {
            let _ = Command::new("kill").arg(server.id().to_string()).status();
            let _ = server.wait();
        }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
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

    /// Orders a video and answers with the job's id.
    async fn ordered(&self, form: Form) -> String {
        let (status, job) = self.order(form).await;
        assert_eq!(status, 201, "{job}");
        job["id"].as_str().unwrap().to_owned()
    }

    async fn job(&self, id: &str) -> Value {
        let list: Value = self
            .http
            .get(self.url("/api/jobs"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        list["jobs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|job| job["id"] == id)
            .cloned()
            .unwrap_or(Value::Null)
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
            "The request:\n猫が振り向く"
        ])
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
        format!("video/desk/{id}")
    );

    assert_eq!(job["video"], format!("video/desk/{id}_00001_.mp4"));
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
async fn a_borrowed_gpu_is_given_back_when_the_queue_is_empty() {
    let rig = Rig::new().await;
    rig.set("hold", "");
    let first = rig.ordered(words("一本目")).await;
    let second = rig.ordered(words("二本目")).await;
    rig.reaches(&first, "generating").await;
    assert_eq!(rig.job(&second).await["phase"], "queued", "one at a time");
    assert_eq!(
        rig.posts("gpu-switch", "/api/switch"),
        [json!({"to": "video"})]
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
    assert!(job["took"]["waiting"].as_f64().unwrap() > 1.0, "{job}");
}

#[tokio::test]
async fn without_a_switch_comfyui_is_used_directly() {
    let rig = Rig::with(false).await;
    let id = rig.ordered(words("猫")).await;
    rig.reaches(&id, "done").await;
    assert!(rig.calls("gpu-switch").is_empty(), "never asked");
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
            "first": {"file": "first.png", "width": 64, "height": 36},
            "last": {"file": "last.png", "width": 64, "height": 36},
            "refs": [{"file": "ref1.png", "width": 80, "height": 40}],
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
            "The request:\n彼女が振り向く"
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
        json!({"file": "first.png", "width": 48, "height": 32})
    );
    let (status, refused) = rig
        .order(words("猫").text("last", "depot:comfyui/missing.png"))
        .await;
    assert_eq!(status, 400);
    assert_eq!(refused["error"], "picture_unusable");
    assert_eq!(refused["slot"], "last");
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
async fn words_the_llm_left_out_are_asked_for_again_and_told_when_they_stay_out() {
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

    // an LLM that does not listen
    rig.set("llm_deaf", "");
    let id = rig.ordered(words(order)).await;
    let job = rig.reaches(&id, "done").await;
    assert_eq!(
        rig.posts("llm", "/v1/chat/completions").len(),
        2 + 3,
        "three tries"
    );
    assert_eq!(
        job["gist"],
        format!("{said}\n（prompt に入らなかった部分: 「ゆっくり振り向いて」）"),
        "the user is told what did not arrive"
    );
    assert!(
        job["prompt"].as_str().unwrap().contains("Timeline:"),
        "the video is made all the same: {job}"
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

    let unfinished = rig
        .http
        .delete(rig.url(&format!("/api/jobs/{running}")))
        .send()
        .await
        .unwrap();
    assert_eq!(unfinished.status(), 409, "not while it runs");

    assert_eq!(cancel(&running).await.unwrap().status(), 200);
    rig.reaches(&running, "cancelled").await;
    assert_eq!(
        rig.posts("comfyui", "/queue"),
        [json!({"delete": ["p1"]})],
        "taken out of ComfyUI's queue"
    );
    assert_eq!(
        rig.posts("comfyui", "/interrupt"),
        [json!({"prompt_id": "p1"})],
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
    let video = rig.path(&format!("output/video/desk/{id}_00001_.mp4"));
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
async fn a_restart_keeps_the_jobs_and_fails_the_one_under_way() {
    let mut rig = Rig::new().await;
    let done = rig.ordered(words("一本目")).await;
    rig.reaches(&done, "done").await;
    rig.set("hold", "");
    let under_way = rig.ordered(words("二本目")).await;
    rig.reaches(&under_way, "generating").await;

    rig.stop_server();
    rig.start_server().await;

    let job = rig.job(&under_way).await;
    assert_eq!(job["phase"], "failed");
    assert_eq!(job["failure"]["at"], "interrupted");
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
    let info: Value = reqwest::get(rig.url("/api/info"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        info,
        json!({"seconds": [3, 5, 8], "default_seconds": 5, "max_refs": 9, "fps": 24, "depot": true})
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
