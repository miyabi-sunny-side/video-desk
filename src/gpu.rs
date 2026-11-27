//! Asking gpu-switch for the GPU, holding it with a lease while a take is made, saying when
//! the take is done, and giving the GPU back.
use crate::config::Gpu;
use serde_json::{Value, json};
use std::time::Duration;

/// A lease gpu-switch granted: nobody else is handed the GPU until the tenant says that its
/// job is done, gives the GPU back, or stops renewing the lease.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lease {
    /// How often it is to be renewed.
    pub every: Duration,
    /// The tenant held it already: the request renewed it.
    pub renewed: bool,
}

/// How often a lease is renewed when gpu-switch does not say: its default.
const RENEW_EVERY: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// The tenant has the GPU. `changed`: it did not have it before this request, so the
    /// switch has just started what the tenant runs, or emptied it of another tenant's work;
    /// `from` had it then. `lease`: the lease the tenant holds from now on, when it asked for
    /// one and gpu-switch keeps leases.
    Granted {
        from: Option<String>,
        changed: bool,
        lease: Option<Lease>,
    },
    /// The titles of the tenants in the middle of a job, holding a lease, or before the tenant
    /// in line.
    Busy(Vec<String>),
    /// gpu-switch is older than leases: it refused the request for one.
    Unleased,
}

/// Reads the answer to `POST /api/switch`. `tenants` is the list from `GET /api/status`, for titles.
pub fn asked(status: u16, body: &Value, tenants: &Value) -> Result<Asked, String> {
    if (200..300).contains(&status) {
        let lease = body["lease"].as_object().map(|lease| Lease {
            every: lease
                .get("renew_every_seconds")
                .and_then(Value::as_u64)
                .map_or(RENEW_EVERY, |seconds| Duration::from_secs(seconds.max(1))),
            renewed: lease.get("renewed") == Some(&Value::Bool(true)),
        });
        return Ok(Asked::Granted {
            from: body["from"].as_str().map(str::to_owned),
            changed: body["changed"] == true,
            lease,
        });
    }
    if status == 422 {
        return Ok(Asked::Unleased);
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

/// What gpu-switch answered when the tenant said that its job is done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    /// The lease ended. `next` is the tenant first in line, which the GPU goes to now.
    Ended { next: Option<String> },
    /// The tenant held no lease any more: it ran out, or was taken back for `taken_back`.
    Unheld { taken_back: Option<String> },
    /// gpu-switch is older than leases.
    Unknown,
}

/// Why gpu-switch gave no answer to go by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unasked {
    /// It did not answer: it is stopped, is being started anew, or cut the request off. It
    /// may answer when it is asked again.
    Unanswered(String),
    /// It answered with an error: a unit did not start or stop, the tenant is not its own, or
    /// the request was not one it takes.
    Failed(String),
}

impl std::fmt::Display for Unasked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unanswered(e) | Self::Failed(e) => f.write_str(e),
        }
    }
}

/// Reads the answer to `POST /api/done`.
pub fn done(status: u16, body: &Value) -> Result<Done, String> {
    match (status, body["error"].as_str()) {
        (200..300, _) => Ok(Done::Ended {
            next: body["next"].as_str().map(str::to_owned),
        }),
        (409, Some("no_lease")) => Ok(Done::Unheld {
            taken_back: body["taken_back"]["reason"].as_str().map(str::to_owned),
        }),
        // a tenant it does not know answers in JSON; an older switch has no such route
        (404, None) => Ok(Done::Unknown),
        _ => Err(format!(
            "gpu-switch: {}",
            body["message"]
                .as_str()
                .map_or_else(|| format!("HTTP {status}"), str::to_owned)
        )),
    }
}

/// Whether the answer to `POST /api/release` keeps `tenant` the owner: gpu-switch 0.1.9 and
/// later end its holds but keep it, ComfyUI and the model ComfyUI holds as they are, until
/// another tenant asks. An older one, or one that handed the GPU on, does not say so.
#[must_use]
pub fn kept_owner(body: &Value, tenant: &str) -> bool {
    body["changed"] == false && body["owner"] == tenant
}

/// When gpu-switch took the GPU back from `tenant` because the service it runs gave no
/// answer, as `GET /api/status` tells (`taken_back` with `reason` `hung`), in Unix seconds:
/// it stopped ComfyUI then. `None` when the last take-back it tells is not such a one.
#[must_use]
pub fn hung(status: &Value, tenant: &str) -> Option<u64> {
    let back = &status["taken_back"];
    if back["tenant"] == tenant && back["reason"] == "hung" {
        back["at_unix"].as_u64()
    } else {
        None
    }
}

/// What the desk knows of the lease the take under way holds on the GPU.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Leasing {
    /// How often it is renewed, while it is held.
    pub every: Option<Duration>,
    /// The take took one: it says that it is done when it ends.
    pub taken: bool,
    /// The GPU came back from another tenant since the take's prompt was sent: gpu-switch
    /// started ComfyUI anew, which lost the prompt through no fault of its own.
    pub anew: bool,
}

impl Leasing {
    /// Puts down what gpu-switch answered to a request for the GPU, a first one or a renewal.
    pub fn answered(&mut self, asked: &Asked) {
        match asked {
            Asked::Granted { changed, lease, .. } => {
                self.every = lease.map(|lease| lease.every);
                self.taken |= lease.is_some();
                self.anew |= *changed;
            }
            // a renewal that is refused: the lease went to another tenant
            Asked::Busy(_) | Asked::Unleased => self.every = None,
        }
    }

    /// The take's prompt was sent to ComfyUI: one that ComfyUI loses from now on is lost anew.
    pub fn sent(&mut self) {
        self.anew = false;
    }
}

#[derive(Clone)]
pub struct Switch {
    http: reqwest::Client,
    gpu: Gpu,
}

/// Stopping the previous owner and starting ComfyUI can take minutes.
const SWITCHING: Duration = Duration::from_mins(10);
/// Ending a lease changes nothing on the machine: the tenant next in line is handed the GPU
/// through its own request.
const QUICK: Duration = Duration::from_secs(30);

impl Switch {
    #[must_use]
    pub fn new(http: reqwest::Client, gpu: Gpu) -> Self {
        Self { http, gpu }
    }

    async fn status(&self) -> Result<Value, Unasked> {
        let response = self
            .http
            .get(format!("{}/api/status", self.gpu.switch))
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| unanswered(&e))?;
        let status = response.status();
        if !status.is_success() {
            return Err(Unasked::Failed(format!("gpu-switch: HTTP {status}")));
        }
        // a status that is cut off on its way
        response.json().await.map_err(|e| unanswered(&e))
    }

    /// The tenant the GPU is with, `None` when it is with nobody.
    pub async fn owner(&self) -> Result<Option<String>, Unasked> {
        Ok(self.status().await?["owner"].as_str().map(str::to_owned))
    }

    /// The tenant the desk asks for the GPU as.
    #[must_use]
    pub fn tenant(&self) -> &str {
        &self.gpu.tenant
    }

    /// Asks for the GPU, with a lease (`lease`), which renews the one the tenant holds. With
    /// `wait` seconds the request stands in gpu-switch's line for up to that long; without,
    /// a refusal comes at once. Either way the caller shows who is busy and asks again.
    pub async fn ask(&self, lease: bool, wait: u64) -> Result<Asked, Unasked> {
        let mut request = json!({"to": self.gpu.tenant});
        if lease {
            request["lease"] = json!(true);
        }
        if wait > 0 {
            request["wait_seconds"] = json!(wait);
        }
        let response = self
            .http
            .post(format!("{}/api/switch", self.gpu.switch))
            .json(&request)
            .timeout(SWITCHING + Duration::from_secs(wait))
            .send()
            .await
            .map_err(|e| unanswered(&e))?;
        let status = response.status().as_u16();
        // an answer that is cut off on its way is none: the request is sent again
        let body = response.bytes().await.map_err(|e| unanswered(&e))?;
        let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        let tenants = if status == 409 {
            self.status().await.map(|s| s["tenants"].clone())?
        } else {
            Value::Null
        };
        asked(status, &body, &tenants).map_err(Unasked::Failed)
    }

    /// Gives the GPU back while the tenant still owns it. Answers whether gpu-switch kept the
    /// tenant the owner, ComfyUI and its model with it ([`kept_owner`]).
    pub async fn give_back(&self) -> Result<bool, String> {
        let response = self
            .http
            .post(format!("{}/api/release", self.gpu.switch))
            .json(&json!({"tenant": self.gpu.tenant}))
            .timeout(SWITCHING)
            .send()
            .await
            .map_err(|e| format!("gpu-switch did not answer: {e}"))?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("gpu-switch: HTTP {status}"));
        }
        let body: Value = response.json().await.unwrap_or(Value::Null);
        Ok(kept_owner(&body, &self.gpu.tenant))
    }

    /// Takes the GPU back from the tenant by force, lease and all: gpu-switch ends its jobs and
    /// stops what it runs, ComfyUI among them. The tenant's next request starts ComfyUI anew.
    pub async fn force_release(&self) -> Result<(), String> {
        let response = self
            .http
            .post(format!("{}/api/release", self.gpu.switch))
            .json(&json!({"tenant": self.gpu.tenant, "force": true}))
            .timeout(SWITCHING)
            .send()
            .await
            .map_err(|e| format!("gpu-switch did not answer: {e}"))?;
        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        let body: Value = response.json().await.unwrap_or(Value::Null);
        Err(format!(
            "gpu-switch: {}",
            body["message"]
                .as_str()
                .map_or_else(|| format!("HTTP {status}"), str::to_owned)
        ))
    }

    /// When gpu-switch last took the GPU back from the tenant because ComfyUI gave no answer
    /// ([`hung`]); `None` for another take-back, or when it does not tell.
    pub async fn hung_at(&self) -> Option<u64> {
        hung(&self.status().await.ok()?, &self.gpu.tenant)
    }

    /// Says that the job the tenant holds a lease for is done: what it made is kept.
    pub async fn done(&self) -> Result<Done, String> {
        let response = self
            .http
            .post(format!("{}/api/done", self.gpu.switch))
            .json(&json!({"tenant": self.gpu.tenant}))
            .timeout(QUICK)
            .send()
            .await
            .map_err(|e| format!("gpu-switch did not answer: {e}"))?;
        let status = response.status().as_u16();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        done(status, &body)
    }
}

/// A request gpu-switch did not answer, or whose answer did not come whole.
fn unanswered(e: &reqwest::Error) -> Unasked {
    Unasked::Unanswered(format!("gpu-switch did not answer: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switch_that_was_made_is_granted() {
        let handed = json!({"from": "render", "to": "video", "owner": "video", "changed": true});
        assert_eq!(
            asked(200, &handed, &Value::Null),
            Ok(Asked::Granted {
                from: Some("render".into()),
                changed: true,
                lease: None
            })
        );
        // the tenant had it already: whatever it runs was not touched
        let kept = json!({"from": "video", "to": "video", "owner": "video", "changed": false, "lease": null});
        assert_eq!(
            asked(200, &kept, &Value::Null),
            Ok(Asked::Granted {
                from: Some("video".into()),
                changed: false,
                lease: None
            })
        );
        assert_eq!(
            asked(200, &json!({"to": "video"}), &Value::Null),
            Ok(Asked::Granted {
                from: None,
                changed: false,
                lease: None
            }),
            "an answer that does not say is not taken for a handover"
        );
    }

    #[test]
    fn a_lease_is_renewed_as_often_as_gpu_switch_says() {
        // as gpu-switch 0.1.4 answers
        let lease = json!({"tenant": "video", "since_unix": 1_764_201_600, "seconds_left": 120,
            "renew_every_seconds": 30, "idle_seconds": 0, "renewed": false});
        let taken =
            json!({"from": null, "to": "video", "owner": "video", "changed": true, "lease": lease});
        assert_eq!(
            asked(200, &taken, &Value::Null),
            Ok(Asked::Granted {
                from: None,
                changed: true,
                lease: Some(Lease {
                    every: Duration::from_secs(30),
                    renewed: false
                })
            })
        );
        let mut lease = lease;
        lease["renewed"] = json!(true);
        lease["renew_every_seconds"] = json!(1);
        let renewed = json!({"from": "video", "to": "video", "owner": "video", "changed": false, "lease": lease});
        assert_eq!(
            asked(200, &renewed, &Value::Null),
            Ok(Asked::Granted {
                from: Some("video".into()),
                changed: false,
                lease: Some(Lease {
                    every: Duration::from_secs(1),
                    renewed: true
                })
            })
        );
        let unsaid = json!({"to": "video", "changed": false, "lease": {"tenant": "video"}});
        assert_eq!(
            asked(200, &unsaid, &Value::Null),
            Ok(Asked::Granted {
                from: None,
                changed: false,
                lease: Some(Lease {
                    every: Duration::from_secs(30),
                    renewed: false
                })
            }),
            "renewed as often as gpu-switch does by default, when it does not say"
        );
    }

    #[test]
    fn a_tenant_that_gave_the_gpu_back_is_kept_only_where_the_switch_says_so() {
        // as gpu-switch 0.1.9 answers a release by the owner with no job running
        let kept = json!({"from": "video", "to": "video", "owner": "video", "changed": false,
            "forced": false, "freed": true, "previous": null});
        assert!(kept_owner(&kept, "video"));
        for (answer, why) in [
            (
                json!({"from": "video", "to": null, "owner": null, "changed": true, "freed": true}),
                "an older gpu-switch leaves the GPU with nobody",
            ),
            (
                json!({"from": "render", "to": null, "owner": "render", "changed": false}),
                "another tenant has it",
            ),
            (
                json!({"owner": "video", "changed": true}),
                "it was handed over in between",
            ),
            (json!({"owner": "video"}), "an answer that does not say"),
            (json!({"changed": false}), "an answer that does not say"),
            (Value::Null, "no JSON"),
        ] {
            assert!(!kept_owner(&answer, "video"), "{why}: {answer}");
        }
        assert!(!kept_owner(&kept, "image"), "kept for another tenant");
    }

    #[test]
    fn a_switch_older_than_leases_refuses_the_request_for_one() {
        // as axum answers a JSON body with a field it does not know
        assert_eq!(asked(422, &Value::Null, &Value::Null), Ok(Asked::Unleased));
    }

    #[test]
    fn done_ends_the_lease_or_finds_none() {
        let ended = json!({"tenant": "video", "ended": true, "owner": "render", "next": "render"});
        assert_eq!(
            done(200, &ended),
            Ok(Done::Ended {
                next: Some("render".into())
            })
        );
        let kept = json!({"tenant": "video", "ended": true, "owner": "video", "next": null});
        assert_eq!(done(200, &kept), Ok(Done::Ended { next: None }));
        let taken = json!({"error": "no_lease", "message": "video holds no lease: nothing to end",
            "owner": "render", "lease": {"tenant": "render"},
            "taken_back": {"tenant": "video", "reason": "idle", "at_unix": 1, "after_seconds": 180}});
        assert_eq!(
            done(409, &taken),
            Ok(Done::Unheld {
                taken_back: Some("idle".into())
            })
        );
        let none = json!({"error": "no_lease", "message": "video holds no lease: nothing to end",
            "owner": "video", "lease": null, "taken_back": null});
        assert_eq!(done(409, &none), Ok(Done::Unheld { taken_back: None }));
        // what gpu-switch 0.1.3 answers: "API route not found", which is no JSON
        assert_eq!(done(404, &Value::Null), Ok(Done::Unknown));
        assert_eq!(
            done(
                404,
                &json!({"error": "unknown_tenant", "message": "no tenant \"video\""})
            ),
            Err("gpu-switch: no tenant \"video\"".into())
        );
        assert_eq!(done(500, &Value::Null), Err("gpu-switch: HTTP 500".into()));
    }

    fn granted(changed: bool, lease: Option<Lease>) -> Asked {
        Asked::Granted {
            from: None,
            changed,
            lease,
        }
    }

    const HELD: Lease = Lease {
        every: Duration::from_secs(30),
        renewed: false,
    };

    #[test]
    fn a_lease_that_was_taken_is_renewed_until_it_is_refused() {
        let mut leasing = Leasing::default();
        leasing.answered(&Asked::Busy(vec!["Render".into()]));
        assert_eq!(
            leasing,
            Leasing::default(),
            "a take that waits for the GPU has lost nothing"
        );
        leasing.answered(&granted(false, Some(HELD)));
        assert_eq!(leasing.every, Some(Duration::from_secs(30)));
        assert!(leasing.taken);
        leasing.answered(&granted(
            false,
            Some(Lease {
                every: Duration::from_secs(5),
                renewed: true,
            }),
        ));
        assert_eq!(leasing.every, Some(Duration::from_secs(5)), "renewed");
        leasing.answered(&Asked::Busy(vec!["Render".into()]));
        assert_eq!(leasing.every, None, "not renewed any more");
        assert!(leasing.taken, "said to be done all the same");
        leasing.answered(&granted(true, Some(HELD)));
        assert_eq!(leasing.every, Some(Duration::from_secs(30)), "taken again");
    }

    #[test]
    fn a_gpu_without_a_lease_is_not_renewed_and_said_to_be_done() {
        let mut leasing = Leasing::default();
        leasing.answered(&Asked::Unleased);
        leasing.answered(&granted(false, None));
        assert_eq!(leasing, Leasing::default());
        let mut leasing = Leasing::default();
        leasing.answered(&granted(false, Some(HELD)));
        leasing.answered(&Asked::Unleased);
        assert_eq!(
            leasing.every, None,
            "a switch that went back to an older version"
        );
    }

    #[test]
    fn a_prompt_is_lost_anew_when_the_gpu_came_back_from_another_tenant_after_it_was_sent() {
        let mut leasing = Leasing::default();
        leasing.answered(&granted(true, Some(HELD)));
        assert!(leasing.anew);
        leasing.sent();
        assert!(!leasing.anew, "sent after ComfyUI was started");
        leasing.answered(&granted(false, Some(HELD)));
        assert!(!leasing.anew);
        leasing.answered(&granted(true, None));
        assert!(leasing.anew, "also without a lease");
    }

    #[test]
    fn a_take_back_from_a_hung_tenant_says_when_it_was() {
        // as gpu-switch 0.1.8 tells it
        let hung_video = json!({"owner": null, "taken_back": {"tenant": "video", "reason": "hung",
            "at_unix": 1_795_800_000_u64, "after_seconds": 300}});
        assert_eq!(hung(&hung_video, "video"), Some(1_795_800_000));
        assert_eq!(hung(&hung_video, "image"), None, "another tenant's");
        for reason in ["idle", "expired", "forced"] {
            let back = json!({"taken_back": {"tenant": "video", "reason": reason,
                "at_unix": 1_795_800_000_u64, "after_seconds": 180}});
            assert_eq!(hung(&back, "video"), None, "{reason}");
        }
        assert_eq!(hung(&json!({"taken_back": null}), "video"), None);
        assert_eq!(hung(&json!({"owner": "video"}), "video"), None, "older");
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
