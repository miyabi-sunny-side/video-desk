//! Talking to ComfyUI: pictures in, a graph in, a video out.
use serde_json::{Value, json};
use std::time::Duration;

/// Where a queued prompt stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    Working,
    /// The saved files, relative to ComfyUI's output directory.
    Done(Vec<String>),
    Failed(String),
}

/// Reads `GET /history/{id}`.
#[must_use]
pub fn progress(history: &Value, id: &str) -> Progress {
    let Some(entry) = history.get(id) else {
        return Progress::Working;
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
        for key in ["video", "videos", "images", "gifs"] {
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

/// The prompts `GET /queue` shows: the running ones, then the waiting ones.
fn entries(queue: &Value) -> impl Iterator<Item = &Value> {
    ["queue_running", "queue_pending"]
        .into_iter()
        .flat_map(|key| queue[key].as_array().into_iter().flatten())
}

/// The prompts in `GET /queue`, running or waiting, whose graph saves its files under `prefix`.
#[must_use]
pub fn saving_under(queue: &Value, prefix: &str) -> Vec<String> {
    let saves = |graph: &Value| {
        graph
            .as_object()
            .into_iter()
            .flat_map(|nodes| nodes.values())
            .any(|node| node["inputs"]["filename_prefix"] == prefix)
    };
    entries(queue)
        .filter(|entry| saves(&entry[2]))
        .filter_map(|entry| entry[1].as_str().map(str::to_owned))
        .collect()
}

#[derive(Clone)]
pub struct Comfy {
    http: reqwest::Client,
    base: String,
}

const QUICK: Duration = Duration::from_secs(30);
/// How long a stopped prompt is given to leave the queue: it leaves between two steps.
const LEAVING: Duration = Duration::from_mins(1);
/// How often the queue is read while a prompt is leaving it.
const LOOK: Duration = Duration::from_millis(500);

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

    /// Queues a graph and answers with the prompt's id.
    pub async fn submit(&self, graph: &Value) -> Result<String, String> {
        let response = self
            .http
            .post(format!("{}/prompt", self.base))
            .json(&json!({"prompt": graph, "client_id": "video-desk"}))
            .timeout(QUICK)
            .send()
            .await
            .map_err(|e| format!("ComfyUI did not answer: {e}"))?;
        let ok = response.status().is_success();
        let body = response.text().await.map_err(|e| e.to_string())?;
        if !ok {
            return Err(rejection(&body));
        }
        serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|data| data["prompt_id"].as_str().map(str::to_owned))
            .ok_or_else(|| "ComfyUI queued the job without an id".into())
    }

    /// Where prompt `id` stands. `Err` means ComfyUI did not answer.
    pub async fn progress(&self, id: &str) -> Result<Progress, String> {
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
        Ok(progress(&history, id))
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
            tokio::time::sleep(LOOK).await;
        }
    }

    /// The prompts ComfyUI runs or queues that save their files under `prefix`.
    pub async fn saving_under(&self, prefix: &str) -> Vec<String> {
        self.queue()
            .await
            .map(|queue| saving_under(&queue, prefix))
            .unwrap_or_default()
    }

    /// Takes prompt `id`, with the graph and the prompt it held, out of ComfyUI's history.
    pub async fn forget(&self, id: &str) {
        let _ = self
            .http
            .post(format!("{}/history", self.base))
            .json(&json!({"delete": [id]}))
            .timeout(QUICK)
            .send()
            .await;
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

    #[test]
    fn a_prompt_that_is_not_in_the_history_yet_is_still_working() {
        assert_eq!(progress(&json!({}), "p1"), Progress::Working);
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
    fn a_prompt_is_in_the_queue_while_it_runs_or_waits() {
        let queue = json!({"queue_running": [[3, "p1", {}, {}, []]], "queue_pending": [[4, "p2", {}, {}, []]]});
        assert!(queued(&queue, "p1"), "p1 runs");
        assert!(queued(&queue, "p2"), "p2 waits");
        assert!(!queued(&queue, "p3"), "p3 has ended");
        assert!(!queued(&json!({}), "p1"), "an empty answer");
    }

    #[test]
    fn the_prompts_of_a_job_are_found_by_where_they_save() {
        let graph = |prefix: &str| {
            json!({"7": {"class_type": "KSampler", "inputs": {"seed": 1}},
            "92": {"class_type": "SaveVideo", "inputs": {"filename_prefix": prefix}}})
        };
        let queue = json!({
            "queue_running": [[3, "p1", graph("video/desk/j1"), {}, []]],
            "queue_pending": [[4, "p2", graph("video/desk/j10"), {}, []], [5, "p3", graph("video/desk/j1"), {}, []]],
        });
        assert_eq!(saving_under(&queue, "video/desk/j1"), ["p1", "p3"]);
        assert_eq!(saving_under(&queue, "video/desk/j10"), ["p2"]);
        assert!(saving_under(&queue, "video/desk/j2").is_empty(), "none");
        assert!(
            saving_under(&json!({}), "video/desk/j1").is_empty(),
            "an empty answer"
        );
    }

    #[test]
    fn the_running_prompt_is_found_in_the_queue() {
        let queue = json!({"queue_running": [[3, "p1", {}, {}, []]], "queue_pending": [[4, "p2", {}, {}, []]]});
        assert!(running(&queue, "p1"), "p1 runs");
        assert!(!running(&queue, "p2"), "p2 only waits");
        assert!(!running(&json!({}), "p1"), "an empty answer");
    }
}
