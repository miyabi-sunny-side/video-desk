//! Talking to ComfyUI: pictures in, a graph in, a video out.
use serde_json::{Value, json};
use std::time::Duration;

/// Where a queued prompt stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    /// Queued, or being made.
    Working,
    /// The saved files, relative to ComfyUI's output directory.
    Done(Vec<String>),
    Failed(String),
    /// Neither made nor known to be queued.
    Unknown,
}

/// Splits a ComfyUI output path relative to its output directory into `(subfolder, filename)`
/// for `GET /view`.
#[must_use]
pub fn view_parts(relative: &str) -> (&str, &str) {
    match relative.rsplit_once('/') {
        Some((folder, file)) => (folder, file),
        None => ("", relative),
    }
}

/// Percent-encodes a `GET /view` query component (RFC 3986 unreserved bytes stay literal).
fn encode_query_component(input: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// Builds the `GET /view?...` query string for a ComfyUI output path relative to `output/`.
#[must_use]
pub fn view_query(relative: &str) -> String {
    let (subfolder, filename) = view_parts(relative);
    format!(
        "filename={}&subfolder={}&type=output",
        encode_query_component(filename),
        encode_query_component(subfolder)
    )
}

/// Reads `GET /history/{id}`.
#[must_use]
pub fn progress(history: &Value, id: &str) -> Progress {
    let Some(entry) = history.get(id) else {
        return Progress::Unknown;
    };
    let status = &entry["status"];
    if status["completed"] == true {
        return Progress::Done(saved(&entry["outputs"]));
    }
    if status["status_str"] == "error" {
        return Progress::Failed(failure(&status["messages"]));
    }
    Progress::Working
}

fn saved(outputs: &Value) -> Vec<String> {
    let mut files = Vec::new();
    for output in outputs.as_object().into_iter().flat_map(|o| o.values()) {
        for key in ["video", "videos", "images", "gifs", "latents"] {
            for file in output[key].as_array().into_iter().flatten() {
                let Some(name) = file["filename"].as_str() else {
                    continue;
                };
                if file["type"].as_str().is_some_and(|kind| kind != "output") {
                    continue;
                }
                files.push(match file["subfolder"].as_str() {
                    Some(folder) if !folder.is_empty() => format!("{folder}/{name}"),
                    _ => name.to_owned(),
                });
            }
        }
    }
    files
}

fn failure(messages: &Value) -> String {
    for message in messages.as_array().into_iter().flatten() {
        match message[0].as_str() {
            Some("execution_error") => {
                let detail = &message[1];
                return format!(
                    "{}: {}",
                    detail["node_type"].as_str().unwrap_or("a node"),
                    detail["exception_message"]
                        .as_str()
                        .unwrap_or("failed")
                        .trim()
                );
            }
            Some("execution_interrupted") => return "interrupted in ComfyUI".into(),
            _ => {}
        }
    }
    "ComfyUI reported an error without a message".into()
}

/// Why `POST /prompt` refused a graph, from its answer.
#[must_use]
pub fn rejection(body: &str) -> String {
    let Ok(data) = serde_json::from_str::<Value>(body) else {
        return body.chars().take(300).collect();
    };
    let mut parts = Vec::new();
    if let Some(message) = data["error"]["message"].as_str() {
        parts.push(message.to_owned());
    }
    for node in data["node_errors"]
        .as_object()
        .into_iter()
        .flat_map(|n| n.values())
    {
        for error in node["errors"].as_array().into_iter().flatten() {
            parts.push(format!(
                "{}: {} ({})",
                node["class_type"].as_str().unwrap_or("a node"),
                error["message"].as_str().unwrap_or("invalid"),
                error["details"].as_str().unwrap_or("")
            ));
        }
    }
    if parts.is_empty() {
        return body.chars().take(300).collect();
    }
    parts.join("; ")
}

/// Reads the answer to `POST /prompt` for a graph sent under `id`: the id it was queued
/// under, or why it is not known to be. ComfyUI answers 400 for a graph it does not queue; an
/// error of the server, or of something between, may come after it was queued.
pub fn queued_as(status: u16, body: &str, id: &str) -> Result<String, Unsent> {
    match status {
        200..300 => {
            let told = serde_json::from_str::<Value>(body).ok();
            let told = told.and_then(|answer| answer["prompt_id"].as_str().map(str::to_owned));
            Ok(told.unwrap_or_else(|| id.to_owned()))
        }
        500.. => Err(Unsent::Unanswered(format!(
            "ComfyUI answered HTTP {status}: {}",
            body.chars().take(300).collect::<String>()
        ))),
        _ => Err(Unsent::Refused(rejection(body))),
    }
}

/// Extracts available `RefMod` names from ComfyUI's `GET /object_info/MiniMaxH3RefModsLoader`
/// response. Returns `None` when the node is not installed, or `Some(names)` (sorted, without
/// `"(none)"`) when installed.
#[must_use]
pub fn refmod_names(object_info: &Value) -> Option<Vec<String>> {
    let choices = object_info
        .get("MiniMaxH3RefModsLoader")?
        .pointer("/input/required/mod_1/0")?
        .as_array()?;
    let mut names: Vec<String> = choices
        .iter()
        .filter_map(Value::as_str)
        .filter(|name| *name != "(none)" && !name.is_empty())
        .map(str::to_owned)
        .collect();
    names.sort();
    names.dedup();
    Some(names)
}

/// One entry returned by ComfyUI's `GET /refmods/library` endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RefmodLibraryEntry {
    pub name: String,
    pub kind: String,
    pub path: String,
    pub tokens: usize,
    pub description: String,
}

/// Parses `GET /refmods/library` JSON into typed entries.
#[must_use]
pub fn refmod_library_entries(value: &Value) -> Vec<RefmodLibraryEntry> {
    let Some(arr) = value.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?.trim();
            if name.is_empty() || name == "(none)" {
                return None;
            }
            let kind = item
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned();
            let path = item
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned();
            #[allow(clippy::cast_possible_truncation)]
            let tokens = item.get("tokens").and_then(Value::as_u64).unwrap_or(0) as usize;
            let description = item
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned();
            Some(RefmodLibraryEntry {
                name: name.to_owned(),
                kind,
                path,
                tokens,
                description,
            })
        })
        .collect()
}

/// The newest line of ComfyUI's log, from `GET /internal/logs/raw`: when it was written, which
/// changes with every line and with every step a progress bar shows. Empty for a log without
/// a line yet; `None` for an answer that holds no log.
#[must_use]
pub fn newest_line(log: &Value) -> Option<String> {
    let lines = log["entries"].as_array()?;
    Some(lines.last().map_or_else(String::new, |line| {
        line["t"].as_str().unwrap_or_default().to_owned()
    }))
}

/// Whether `GET /queue` shows prompt `id` as the one running.
#[must_use]
pub fn running(queue: &Value, id: &str) -> bool {
    queue["queue_running"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|item| item[1] == id)
}

/// Whether `GET /queue` shows prompt `id`, running or waiting.
#[must_use]
pub fn queued(queue: &Value, id: &str) -> bool {
    entries(queue).any(|entry| entry[1] == id)
}

/// The ids of the prompts `GET /queue` shows, running or waiting.
#[must_use]
pub fn prompts(queue: &Value) -> Vec<String> {
    let ids = entries(queue).filter_map(|entry| entry[1].as_str());
    ids.map(str::to_owned).collect()
}

/// What ComfyUI shows of its work: the prompt that ended last, and the ones it runs or queues.
/// Each prompt enters the history when it ends, made, failed or stopped, on top of the ones
/// that ended before it, and stays there until it is taken out.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Work {
    /// The id of the newest entry of its history, `None` for an empty history.
    pub newest: Option<String>,
    /// The ids of the prompts it runs or queues.
    pub queue: Vec<String>,
}

/// The id of the one entry `GET /history?max_items=1` answers with: that of the prompt that
/// ended last, `None` for an empty history. An answer with several entries does not tell
/// which of them ended last.
pub fn newest(history: &Value) -> Result<Option<String>, String> {
    let entries = history
        .as_object()
        .ok_or("ComfyUI did not show its history")?;
    match entries.len() {
        0 | 1 => Ok(entries.keys().next().cloned()),
        n => Err(format!(
            "ComfyUI showed {n} entries of its history for the newest one"
        )),
    }
}

/// The prompts `GET /queue` shows: the running ones, then the waiting ones.
fn entries(queue: &Value) -> impl Iterator<Item = &Value> {
    ["queue_running", "queue_pending"]
        .into_iter()
        .flat_map(|key| queue[key].as_array().into_iter().flatten())
}

/// How much memory ComfyUI has free, in bytes, from `GET /system_stats`: that of the graphics
/// cards and that of the machine, where a model that does not fit on the card lies for the
/// most part. `None` when the answer does not tell.
#[must_use]
pub fn free_memory(stats: &Value) -> Option<u64> {
    let cards = stats["devices"].as_array()?.iter();
    let cards: Option<u64> = cards.map(|card| card["vram_free"].as_u64()).sum();
    Some(cards? + stats["system"]["ram_free"].as_u64()?)
}

/// What a look at the memory ComfyUI has free tells, while it lets go of its models.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// Memory is coming back, or has only just stopped to.
    Wait,
    /// Nothing has come back yet: ComfyUI is to be asked again, in case it did not hear.
    Ask,
    /// It has let go.
    Done,
}

/// Watches the memory ComfyUI has free while it lets go of its models: it has let go once
/// that has grown and no longer does.
///
/// ComfyUI may not hear a request to let go: its worker reads such requests once after each
/// prompt and then sleeps until it is woken, and a request that arrives in between wakes
/// nobody. So while no memory has come back it is asked again, which wakes a worker that
/// sleeps.
#[derive(Debug)]
pub struct LettingGo {
    /// What was free at the last look that told.
    last: Option<u64>,
    /// How many looks in a row found no growth.
    calm: u32,
    /// Memory has come back since ComfyUI was asked.
    grew: bool,
    /// A model is known to be there: memory is expected to come back.
    expects: bool,
}

impl LettingGo {
    /// `before`: what was free before ComfyUI was asked to let go. `expects`: a model is
    /// known to be in its memory.
    #[must_use]
    pub fn new(before: Option<u64>, expects: bool) -> Self {
        Self {
            last: before,
            calm: 0,
            grew: false,
            expects,
        }
    }

    /// Takes the next look at the free memory.
    pub fn look(&mut self, free: Option<u64>) -> Look {
        let grew = matches!((self.last, free), (Some(last), Some(free)) if free > last + RIPPLE);
        self.last = free.or(self.last);
        if grew {
            self.grew = true;
            self.calm = 0;
            return Look::Wait;
        }
        self.calm += 1;
        // nothing came back: a model that is known to be there is given longer to begin
        let enough = if self.expects && !self.grew {
            PATIENCE
        } else {
            CALM
        };
        if self.calm >= enough {
            Look::Done
        } else if self.grew {
            Look::Wait
        } else {
            Look::Ask
        }
    }
}

/// Why a graph is not known to be queued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unsent {
    /// ComfyUI answered, and did not queue it: why, from its answer.
    Refused(String),
    /// No answer came: ComfyUI may have queued it or not.
    Unanswered(String),
}

#[derive(Clone)]
pub struct Comfy {
    http: reqwest::Client,
    base: String,
}

const QUICK: Duration = Duration::from_secs(30);
/// How long a stopped prompt is given to leave the queue: it leaves between two steps.
const LEAVING: Duration = Duration::from_mins(1);
/// How often the queue is read while a prompt is leaving it, and the memory while ComfyUI
/// lets go of its models.
const LOOK: Duration = Duration::from_millis(500);
/// How long ComfyUI is given to let go of its models.
const LETTING_GO: Duration = Duration::from_secs(30);
/// How many looks in a row without growth of the free memory tell that ComfyUI has let go.
const CALM: u32 = 2;
/// How many looks a model that is known to be there is given to begin to leave: five
/// seconds, in which ComfyUI is asked at every look.
const PATIENCE: u32 = 10;
/// How much the free memory may grow between two looks without a model leaving: what other
/// programs give back. A model that leaves frees several times as much in that time.
const RIPPLE: u64 = 512 << 20;

impl Comfy {
    #[must_use]
    pub fn new(http: reqwest::Client, base: &str) -> Self {
        Self {
            http,
            base: base.to_owned(),
        }
    }

    /// Puts a picture into ComfyUI's input directory and answers with the name to load it by.
    pub async fn upload(&self, name: &str, bytes: Vec<u8>) -> Result<String, String> {
        let part = reqwest::multipart::Part::bytes(bytes).file_name(name.to_owned());
        let form = reqwest::multipart::Form::new()
            .part("image", part)
            .text("overwrite", "true");
        let response = self
            .http
            .post(format!("{}/upload/image", self.base))
            .multipart(form)
            .timeout(QUICK)
            .send()
            .await
            .map_err(|e| format!("ComfyUI did not take the picture: {e}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "ComfyUI did not take the picture: HTTP {}",
                response.status()
            ));
        }
        let data: Value = response.json().await.map_err(|e| e.to_string())?;
        let name = data["name"].as_str().ok_or("ComfyUI named no picture")?;
        Ok(match data["subfolder"].as_str() {
            Some(folder) if !folder.is_empty() => format!("{folder}/{name}"),
            _ => name.to_owned(),
        })
    }

    /// Queues a graph under prompt `id`, which the caller chose and wrote down first: a
    /// request that is broken off is found by it. Answers with the id ComfyUI queued it
    /// under, which is `id` unless ComfyUI does not take one from the caller.
    pub async fn submit(&self, graph: &Value, id: &str) -> Result<String, Unsent> {
        let response = self
            .http
            .post(format!("{}/prompt", self.base))
            .json(&json!({"prompt": graph, "client_id": "video-desk", "prompt_id": id}))
            .timeout(QUICK)
            .send()
            .await
            .map_err(|e| Unsent::Unanswered(format!("ComfyUI did not answer: {e}")))?;
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        queued_as(status.as_u16(), &body, id)
    }

    /// Where prompt `id` stands: what the history says, and while it holds nothing of the
    /// prompt, whether the queue does. `Err` means ComfyUI did not answer.
    pub async fn look(&self, id: &str) -> Result<Progress, String> {
        let history: Value = self
            .http
            .get(format!("{}/history/{id}", self.base))
            .timeout(QUICK)
            .send()
            .await
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        match progress(&history, id) {
            Progress::Unknown => {
                let queue = self.queue().await.ok_or("ComfyUI did not show its queue")?;
                Ok(if queued(&queue, id) {
                    Progress::Working
                } else {
                    Progress::Unknown
                })
            }
            told => Ok(told),
        }
    }

    /// The newest line of ComfyUI's log ([`newest_line`]): `None` when it answers without one,
    /// as a ComfyUI from before it showed its log does. `Err` means it did not answer.
    pub async fn log(&self) -> Result<Option<String>, String> {
        let response = self
            .http
            .get(format!("{}/internal/logs/raw", self.base))
            .timeout(QUICK)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Ok(None);
        }
        let log: Option<Value> = response.json().await.ok();
        Ok(log.and_then(|log| newest_line(&log)))
    }

    /// What ComfyUI shows of its work ([`Work`]): the prompts of `GET /queue`, and the newest
    /// entry of its history, from `GET /history?max_items=1`. Only their ids are read. The
    /// queue is read first: a prompt leaves it for the history, so one that ends in between
    /// is seen in one of the two.
    pub async fn work(&self) -> Result<Work, String> {
        let queue = self.queue().await.ok_or("ComfyUI did not show its queue")?;
        let unshown = |e: String| format!("ComfyUI did not show its history: {e}");
        let history: Value = self
            .http
            .get(format!("{}/history?max_items=1", self.base))
            .timeout(QUICK)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| unshown(e.to_string()))?
            .json()
            .await
            .map_err(|e| unshown(e.to_string()))?;
        let newest = newest(&history)?;
        Ok(Work {
            newest,
            queue: prompts(&queue),
        })
    }

    /// `GET /queue`, or `None` when ComfyUI does not answer.
    async fn queue(&self) -> Option<Value> {
        let response = self
            .http
            .get(format!("{}/queue", self.base))
            .timeout(QUICK)
            .send()
            .await
            .ok()?;
        response.json().await.ok()
    }

    /// Waits until ComfyUI neither runs nor queues prompt `id`. A prompt that was stopped
    /// enters the history only then. Gives up when ComfyUI does not answer, or after a while.
    pub async fn left(&self, id: &str) {
        let deadline = tokio::time::Instant::now() + LEAVING;
        while let Some(queue) = self.queue().await {
            if !queued(&queue, id) || tokio::time::Instant::now() >= deadline {
                return;
            }
            crate::pace::wait(LOOK).await;
        }
    }

    /// What ComfyUI has free, or `None` when it does not tell.
    async fn free_memory(&self) -> Option<u64> {
        let stats = self
            .http
            .get(format!("{}/system_stats", self.base))
            .timeout(QUICK)
            .send()
            .await
            .ok()?;
        free_memory(&stats.json().await.ok()?)
    }

    /// Asks ComfyUI to let go of every model it holds. It answers before it does so.
    async fn ask_to_let_go(&self) -> Result<(), String> {
        let refused = |why: String| format!("ComfyUI did not let go of the model it held: {why}");
        let response = self
            .http
            .post(format!("{}/free", self.base))
            .json(&json!({"unload_models": true, "free_memory": true}))
            .timeout(QUICK)
            .send()
            .await
            .map_err(|e| refused(e.to_string()))?;
        if response.status().is_success() {
            Ok(())
        } else {
            Err(refused(format!("HTTP {}", response.status())))
        }
    }

    /// Has ComfyUI let go of every model it holds, and waits until it has. `expects`: a
    /// model is known to be there.
    ///
    /// ComfyUI answers before it lets go, and may not have heard at all ([`LettingGo`]): a
    /// prompt that reached it then would be made first, with its own model beside the one
    /// that was to go. So the memory ComfyUI has free is watched until it has come back,
    /// and ComfyUI is asked again while none has. The wait ends after a while whatever the
    /// memory does: a ComfyUI that is busy with another prompt lets go when that is made,
    /// before it takes the next.
    pub async fn free(&self, expects: bool) -> Result<(), String> {
        let mut watch = LettingGo::new(self.free_memory().await, expects);
        self.ask_to_let_go().await?;
        let deadline = tokio::time::Instant::now() + LETTING_GO;
        loop {
            crate::pace::wait(LOOK).await;
            match watch.look(self.free_memory().await) {
                Look::Done => return Ok(()),
                Look::Ask => self.ask_to_let_go().await?,
                Look::Wait => {}
            }
            if tokio::time::Instant::now() >= deadline {
                return Ok(());
            }
        }
    }

    /// Takes prompt `id`, with the graph and the prompt it held, out of ComfyUI's history.
    /// Answers whether ComfyUI said it did.
    pub async fn forget(&self, id: &str) -> bool {
        let answered = self
            .http
            .post(format!("{}/history", self.base))
            .json(&json!({"delete": [id]}))
            .timeout(QUICK)
            .send()
            .await;
        answered.is_ok_and(|response| response.status().is_success())
    }

    /// Downloads a saved output file via standard ComfyUI `GET /view`.
    pub async fn fetch_view(&self, relative: &str) -> Result<Vec<u8>, String> {
        let query = view_query(relative);
        let response = self
            .http
            .get(format!("{}/view?{query}", self.base))
            .timeout(Duration::from_mins(5))
            .send()
            .await
            .map_err(|e| format!("ComfyUI did not serve {relative}: {e}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "ComfyUI did not serve {relative}: HTTP {}",
                response.status()
            ));
        }
        response
            .bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| format!("reading {relative} from ComfyUI failed: {e}"))
    }

    /// Lists available `RefMod`s from ComfyUI (`GET /object_info/MiniMaxH3RefModsLoader`).
    /// Answers `(available, names)` — gracefully returning `(false, vec![])` when the custom node
    /// is not installed or ComfyUI is unreachable.
    pub async fn refmods(&self) -> (bool, Vec<String>) {
        let Ok(response) = self
            .http
            .get(format!("{}/object_info/MiniMaxH3RefModsLoader", self.base))
            .timeout(Duration::from_secs(3))
            .send()
            .await
        else {
            return (false, Vec::new());
        };
        if !response.status().is_success() {
            return (false, Vec::new());
        }
        let Ok(data) = response.json::<Value>().await else {
            return (false, Vec::new());
        };
        refmod_names(&data).map_or((false, Vec::new()), |names| (true, names))
    }

    /// Reads `RefMod` library metadata from ComfyUI (`GET /refmods/library`).
    /// Returns an empty list when the route is unsupported or ComfyUI is unreachable.
    pub async fn refmods_library(&self) -> Vec<RefmodLibraryEntry> {
        let Ok(response) = self
            .http
            .get(format!("{}/refmods/library", self.base))
            .timeout(Duration::from_secs(3))
            .send()
            .await
        else {
            return Vec::new();
        };
        if !response.status().is_success() {
            return Vec::new();
        }
        let Ok(data) = response.json::<Value>().await else {
            return Vec::new();
        };
        refmod_library_entries(&data)
    }

    /// Takes prompt `id` out of the queue, and interrupts it when it is the one running.
    pub async fn stop(&self, id: &str) {
        let _ = self
            .http
            .post(format!("{}/queue", self.base))
            .json(&json!({"delete": [id]}))
            .timeout(QUICK)
            .send()
            .await;
        let Some(queue) = self.queue().await else {
            return;
        };
        if running(&queue, id) {
            let _ = self
                .http
                .post(format!("{}/interrupt", self.base))
                .json(&json!({"prompt_id": id}))
                .timeout(QUICK)
                .send()
                .await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Look::{Ask, Done, Wait};

    #[test]
    fn a_prompt_the_history_does_not_hold_is_unknown_to_it() {
        // queued, running, or forgotten: the queue tells which
        assert_eq!(progress(&json!({}), "p1"), Progress::Unknown);
        let other =
            json!({"p2": {"status": {"status_str": "success", "completed": true}, "outputs": {}}});
        assert_eq!(progress(&other, "p1"), Progress::Unknown);
        let started =
            json!({"p1": {"status": {"status_str": "success", "completed": false}, "outputs": {}}});
        assert_eq!(progress(&started, "p1"), Progress::Working);
    }

    #[test]
    fn a_finished_prompt_names_the_files_it_saved() {
        let history = json!({"p1": {
            "status": {"status_str": "success", "completed": true, "messages": []},
            "outputs": {
                "92": {"images": [{"filename": "j1_00001_.mp4", "subfolder": "video/desk", "type": "output"}], "animated": [true]},
                "37": {"images": [{"filename": "preview.png", "subfolder": "", "type": "temp"}]},
                "9": {"images": [{"filename": "flat.png", "subfolder": "", "type": "output"}]},
            },
        }});
        let Progress::Done(mut files) = progress(&history, "p1") else {
            panic!("not done");
        };
        files.sort();
        assert_eq!(files, ["flat.png", "video/desk/j1_00001_.mp4"]);
    }

    #[test]
    fn a_finished_prompt_also_names_saved_motion_context_latents() {
        let history = json!({"p1": {
            "status": {"status_str": "success", "completed": true, "messages": []},
            "outputs": {
                "92": {"images": [{"filename": "j1_step1_00001_.mp4", "subfolder": ".video-desk-clips", "type": "output"}], "animated": [true]},
                "save_lat": {"latents": [
                    {"filename": "j1_00001.safetensors", "subfolder": ".video-desk-latents", "type": "output"},
                    {"filename": "ignored.safetensors", "subfolder": "", "type": "temp"}
                ]},
            },
        }});
        let Progress::Done(mut files) = progress(&history, "p1") else {
            panic!("not done");
        };
        files.sort();
        assert_eq!(
            files,
            [
                ".video-desk-clips/j1_step1_00001_.mp4",
                ".video-desk-latents/j1_00001.safetensors",
            ]
        );
    }

    #[test]
    fn a_failed_prompt_names_the_node_and_what_it_said() {
        let history = json!({"p1": {"status": {"status_str": "error", "completed": false, "messages": [
            ["execution_start", {}],
            ["execution_error", {"node_type": "SamplerCustomAdvanced", "exception_message": "CUDA out of memory\n"}],
        ]}}});
        assert_eq!(
            progress(&history, "p1"),
            Progress::Failed("SamplerCustomAdvanced: CUDA out of memory".into())
        );
        let stopped = json!({"p1": {"status": {"status_str": "error", "messages": [["execution_interrupted", {}]]}}});
        assert_eq!(
            progress(&stopped, "p1"),
            Progress::Failed("interrupted in ComfyUI".into())
        );
    }

    #[test]
    fn a_refused_graph_says_which_node_was_wrong() {
        let body = r#"{"error": {"type": "prompt_outputs_failed_validation", "message": "Prompt outputs failed validation"},
            "node_errors": {"136": {"class_type": "UNETLoader", "errors": [{"message": "Value not in list", "details": "unet_name: 'x.safetensors' not in [...]"}]}}}"#;
        assert_eq!(
            rejection(body),
            "Prompt outputs failed validation; UNETLoader: Value not in list (unet_name: 'x.safetensors' not in [...])"
        );
        assert_eq!(rejection("gateway timeout"), "gateway timeout");
        assert_eq!(rejection("{}"), "{}");
    }

    #[test]
    fn a_graph_is_queued_under_the_id_it_was_sent_with_or_the_one_comfyui_gave_it() {
        let id = "5b0c1f0e-2f7c-8a43-9f0e-7d1a2b3c4d5e";
        let taken = format!(r#"{{"prompt_id": "{id}", "number": 3, "node_errors": {{}}}}"#);
        assert_eq!(queued_as(200, &taken, id), Ok(id.to_owned()));
        // a ComfyUI that does not take an id from the caller makes its own
        let own = r#"{"prompt_id": "0f0e0d0c-0b0a-4909-8807-060504030201", "number": 3}"#;
        assert_eq!(
            queued_as(200, own, id),
            Ok("0f0e0d0c-0b0a-4909-8807-060504030201".to_owned())
        );
        assert_eq!(queued_as(200, "{}", id), Ok(id.to_owned()), "no id told");
    }

    #[test]
    fn a_graph_comfyui_refused_is_not_queued_and_an_error_of_the_server_may_be() {
        let refused = r#"{"error": {"type": "prompt_outputs_failed_validation", "message": "Prompt outputs failed validation"}, "node_errors": {}}"#;
        assert_eq!(
            queued_as(400, refused, "p"),
            Err(Unsent::Refused("Prompt outputs failed validation".into()))
        );
        for status in [500, 502, 503, 504] {
            assert!(
                matches!(
                    queued_as(status, "Bad Gateway", "p"),
                    Err(Unsent::Unanswered(_))
                ),
                "{status}"
            );
        }
    }

    #[test]
    fn a_prompt_is_in_the_queue_while_it_runs_or_waits() {
        let queue = json!({"queue_running": [[3, "p1", {}, {}, []]], "queue_pending": [[4, "p2", {}, {}, []]]});
        assert!(queued(&queue, "p1"), "p1 runs");
        assert!(queued(&queue, "p2"), "p2 waits");
        assert!(!queued(&queue, "p3"), "p3 has ended");
        assert!(!queued(&json!({}), "p1"), "an empty answer");
    }

    #[test]
    fn the_log_is_told_by_when_its_newest_line_was_written() {
        // as ComfyUI answers: a step of a progress bar replaces the line before it
        let log = json!({"entries": [
            {"t": "2026-11-27T00:27:04.101", "m": "got prompt\n"},
            {"t": "2026-11-27T00:34:31.552", "m": "\r 12%|█▎        | 1/8 [00:27<03:09, 27.0s/it]"}
        ], "size": {"cols": 80, "rows": 24}});
        assert_eq!(newest_line(&log), Some("2026-11-27T00:34:31.552".into()));
        assert_eq!(
            newest_line(&json!({"entries": [], "size": {}})),
            Some(String::new()),
            "no line yet"
        );
        assert_eq!(newest_line(&json!({})), None, "no log");
        assert_eq!(newest_line(&Value::Null), None);
    }

    #[test]
    fn the_queue_names_the_prompts_it_runs_and_those_that_wait() {
        let queue = json!({"queue_running": [[3, "p1", {}, {}, []]], "queue_pending": [[4, "p2", {}, {}, []], [5, "p3", {}, {}, []]]});
        assert_eq!(prompts(&queue), ["p1", "p2", "p3"]);
        let idle = json!({"queue_running": [], "queue_pending": []});
        assert_eq!(prompts(&idle), Vec::<String>::new());
    }

    #[test]
    fn the_newest_entry_of_the_history_is_the_one_it_answers_alone() {
        // as GET /history?max_items=1 answers: the entry of the prompt that ended last
        let entry = json!({"prompt": [7, "p7", {}, {}, []], "outputs": {}, "status": {"status_str": "success", "completed": true, "messages": []}, "meta": {}});
        assert_eq!(newest(&json!({"p7": entry})), Ok(Some("p7".into())));
        assert_eq!(newest(&json!({})), Ok(None), "an empty history");
        // several entries do not tell which of them ended last
        let two = json!({"p6": entry.clone(), "p7": entry});
        assert!(newest(&two).is_err(), "{two}");
        assert!(newest(&json!([])).is_err(), "no history at all");
    }

    #[test]
    fn the_memory_comfyui_has_free_is_read_from_its_statistics() {
        let stats = json!({"system": {"ram_total": 64_000, "ram_free": 7_000}, "devices": [
            {"name": "cuda:0", "vram_total": 16_000, "vram_free": 1_000, "torch_vram_total": 128},
            {"name": "cuda:1", "vram_total": 16_000, "vram_free": 15_500, "torch_vram_total": 128},
        ]});
        assert_eq!(
            free_memory(&stats),
            Some(23_500),
            "the cards and the machine"
        );
        let no_card = json!({"system": {"ram_free": 7_000}, "devices": []});
        assert_eq!(free_memory(&no_card), Some(7_000));
        for untold in [
            json!({}),
            json!({"system": {"ram_free": 7_000}}),
            json!({"system": {}, "devices": []}),
            json!({"system": {"ram_free": 7_000}, "devices": [{"name": "cuda:0"}]}),
            Value::Null,
        ] {
            assert_eq!(free_memory(&untold), None, "{untold}");
        }
    }

    const GIB: u64 = 1 << 30;

    /// What the watch says to each of these readings of the free memory, in GiB.
    fn looks(watch: &mut LettingGo, free: &[u64]) -> Vec<Look> {
        free.iter()
            .map(|free| watch.look(Some(free * GIB)))
            .collect()
    }

    #[test]
    fn comfyui_has_let_go_once_its_free_memory_no_longer_grows() {
        // a model of 22 GiB leaves: the memory of the machine first, then that of the card
        let mut watch = LettingGo::new(Some(8 * GIB), true);
        assert_eq!(
            looks(&mut watch, &[16, 23, 30, 45, 45, 45]),
            [Wait, Wait, Wait, Wait, Wait, Done],
            "no growth twice in a row"
        );
    }

    #[test]
    fn comfyui_is_asked_again_while_nothing_shows_that_it_heard() {
        // it was tidying up after a prompt when it was asked, and went to sleep without
        // seeing the request: the second one wakes it
        let mut watch = LettingGo::new(Some(8 * GIB), true);
        assert_eq!(
            looks(&mut watch, &[8, 8, 20, 45, 45, 45]),
            [Ask, Ask, Wait, Wait, Wait, Done],
            "not asked again once memory came back"
        );
    }

    #[test]
    fn a_model_that_is_known_to_be_there_is_waited_for_longer_than_a_look_or_two() {
        let mut watch = LettingGo::new(Some(8 * GIB), true);
        let said = looks(&mut watch, &[8; PATIENCE as usize]);
        let (last, before) = said.split_last().expect("looks");
        assert!(before.iter().all(|look| *look == Ask), "{said:?}");
        assert_eq!(*last, Done, "it is gone already, however that came about");
    }

    #[test]
    fn with_no_model_known_to_be_there_comfyui_is_asked_twice() {
        let mut watch = LettingGo::new(Some(45 * GIB), false);
        assert_eq!(looks(&mut watch, &[45, 45]), [Ask, Done]);
        // there was one after all, and the second request reached it
        let mut watch = LettingGo::new(Some(8 * GIB), false);
        assert_eq!(
            looks(&mut watch, &[8, 30, 45, 45, 45]),
            [Ask, Wait, Wait, Wait, Done]
        );
    }

    #[test]
    fn what_others_take_and_give_back_is_not_taken_for_a_model_leaving() {
        // a little more, a little less: other programs on the machine
        let mut watch = LettingGo::new(Some(45 * GIB), false);
        assert_eq!(watch.look(Some(45 * GIB + 300 * (GIB >> 10))), Ask);
        assert_eq!(watch.look(Some(44 * GIB)), Done);
    }

    #[test]
    fn a_look_that_does_not_tell_is_no_sign_of_memory_coming_back() {
        let mut watch = LettingGo::new(None, false);
        assert_eq!(watch.look(None), Ask);
        assert_eq!(watch.look(None), Done);
        // the next look that tells is compared with the last that did
        let mut watch = LettingGo::new(Some(8 * GIB), false);
        assert_eq!(watch.look(None), Ask);
        assert_eq!(watch.look(Some(30 * GIB)), Wait, "it grew in between");
        assert_eq!(looks(&mut watch, &[30, 30]), [Wait, Done]);
    }

    #[test]
    fn the_running_prompt_is_found_in_the_queue() {
        let queue = json!({"queue_running": [[3, "p1", {}, {}, []]], "queue_pending": [[4, "p2", {}, {}, []]]});
        assert!(running(&queue, "p1"), "p1 runs");
        assert!(!running(&queue, "p2"), "p2 only waits");
        assert!(!running(&json!({}), "p1"), "an empty answer");
    }

    #[test]
    fn splits_relative_output_paths_into_view_query_parts() {
        assert_eq!(
            view_parts("tmp/clip_00001_.mp4"),
            ("tmp", "clip_00001_.mp4")
        );
        assert_eq!(
            view_parts("video/desk/clip_00001_.mp4"),
            ("video/desk", "clip_00001_.mp4")
        );
        assert_eq!(view_parts("flat.png"), ("", "flat.png"));
        assert_eq!(
            view_query("video/desk/a b.mp4"),
            "filename=a%20b.mp4&subfolder=video%2Fdesk&type=output"
        );
    }

    #[test]
    fn parses_available_refmods_from_object_info() {
        assert_eq!(refmod_names(&json!({})), None);
        let info = json!({
            "MiniMaxH3RefModsLoader": {
                "input": {
                    "required": {
                        "mod_1": [["(none)", "zeta", "alpha", "alpha"]]
                    }
                }
            }
        });
        assert_eq!(
            refmod_names(&info),
            Some(vec!["alpha".to_owned(), "zeta".to_owned()])
        );
    }

    #[test]
    fn parses_refmod_library_entries() {
        let payload = json!([
            {
                "name": "miyamai_moka",
                "kind": "bundle",
                "path": "/models/refmods/miyamai_moka.safetensors",
                "tokens": 9486,
                "description": "moka_01 (image); moka_02 (image)"
            },
            {
                "name": "(none)",
                "tokens": 0
            }
        ]);
        let entries = refmod_library_entries(&payload);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "miyamai_moka");
        assert_eq!(entries[0].kind, "bundle");
        assert_eq!(entries[0].tokens, 9486);
        assert_eq!(entries[0].description, "moka_01 (image); moka_02 (image)");
    }
}
