//! Asking gpu-switch for the GPU and giving it back.
use crate::config::Gpu;
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// The tenant has the GPU. `changed`: it did not have it before this request, so the
    /// switch has just started what the tenant runs, or emptied it of another tenant's work.
    Granted { changed: bool },
    /// The titles of the tenants in the middle of a job.
    Busy(Vec<String>),
}

/// Reads the answer to `POST /api/switch`. `tenants` is the list from `GET /api/status`, for titles.
pub fn asked(status: u16, body: &Value, tenants: &Value) -> Result<Asked, String> {
    if (200..300).contains(&status) {
        return Ok(Asked::Granted {
            changed: body["changed"] == true,
        });
    }
    if status == 409 && body["error"] == "busy" {
        let title = |id: &str| {
            tenants
                .as_array()
                .into_iter()
                .flatten()
                .find(|tenant| tenant["id"] == id)
                .and_then(|tenant| tenant["title"].as_str())
                .unwrap_or(id)
                .to_owned()
        };
        let busy = body["busy"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(title)
            .collect();
        return Ok(Asked::Busy(busy));
    }
    Err(format!(
        "gpu-switch: {}",
        body["message"]
            .as_str()
            .map_or_else(|| format!("HTTP {status}"), str::to_owned)
    ))
}

#[derive(Clone)]
pub struct Switch {
    http: reqwest::Client,
    gpu: Gpu,
}

/// Stopping the previous owner and starting ComfyUI can take minutes.
const SWITCHING: Duration = Duration::from_mins(10);

impl Switch {
    #[must_use]
    pub fn new(http: reqwest::Client, gpu: Gpu) -> Self {
        Self { http, gpu }
    }

    async fn status(&self) -> Result<Value, String> {
        self.http
            .get(format!("{}/api/status", self.gpu.switch))
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| format!("gpu-switch did not answer: {e}"))?
            .json()
            .await
            .map_err(|e| format!("gpu-switch: {e}"))
    }

    /// The tenant the GPU is with, `None` when it is with nobody.
    pub async fn owner(&self) -> Result<Option<String>, String> {
        Ok(self.status().await?["owner"].as_str().map(str::to_owned))
    }

    /// The tenant the desk asks for the GPU as.
    #[must_use]
    pub fn tenant(&self) -> &str {
        &self.gpu.tenant
    }

    /// Asks for the GPU. Does not wait for others to finish: the caller shows who is busy and asks again.
    pub async fn take(&self) -> Result<Asked, String> {
        let response = self
            .http
            .post(format!("{}/api/switch", self.gpu.switch))
            .json(&json!({"to": self.gpu.tenant}))
            .timeout(SWITCHING)
            .send()
            .await
            .map_err(|e| format!("gpu-switch did not answer: {e}"))?;
        let status = response.status().as_u16();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        let tenants = if status == 409 {
            self.status().await.map(|s| s["tenants"].clone())?
        } else {
            Value::Null
        };
        asked(status, &body, &tenants)
    }

    /// Gives the GPU back while the tenant still owns it.
    pub async fn give_back(&self) -> Result<(), String> {
        let response = self
            .http
            .post(format!("{}/api/release", self.gpu.switch))
            .json(&json!({"tenant": self.gpu.tenant}))
            .timeout(SWITCHING)
            .send()
            .await
            .map_err(|e| format!("gpu-switch did not answer: {e}"))?;
        if response.status().is_success() {
            Ok(())
        } else {
            Err(format!("gpu-switch: HTTP {}", response.status()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switch_that_was_made_is_granted() {
        let handed = json!({"from": "render", "to": "video", "owner": "video", "changed": true});
        assert_eq!(
            asked(200, &handed, &Value::Null),
            Ok(Asked::Granted { changed: true })
        );
        // the tenant had it already: whatever it runs was not touched
        let kept = json!({"from": "video", "to": "video", "owner": "video", "changed": false});
        assert_eq!(
            asked(200, &kept, &Value::Null),
            Ok(Asked::Granted { changed: false })
        );
        assert_eq!(
            asked(200, &json!({"to": "video"}), &Value::Null),
            Ok(Asked::Granted { changed: false }),
            "an answer that does not say is not taken for a handover"
        );
    }

    #[test]
    fn a_refusal_names_who_is_busy_by_title() {
        let tenants =
            json!([{"id": "three-live", "title": "three-live"}, {"id": "image", "title": "画像"}]);
        let body = json!({"error": "busy", "message": "in the middle of a job: image", "busy": ["image", "ghost"]});
        assert_eq!(
            asked(409, &body, &tenants),
            Ok(Asked::Busy(vec!["画像".into(), "ghost".into()]))
        );
    }

    #[test]
    fn any_other_answer_is_an_error_with_its_message() {
        assert_eq!(
            asked(
                500,
                &json!({"error": "failed", "message": "comfyui.service did not start"}),
                &Value::Null
            ),
            Err("gpu-switch: comfyui.service did not start".into())
        );
        assert_eq!(
            asked(404, &Value::Null, &Value::Null),
            Err("gpu-switch: HTTP 404".into())
        );
    }
}
