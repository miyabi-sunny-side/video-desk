//! Leaving the reference pictures of an order in depot-server, under the depot's label that
//! has the name of the job's label, where the picker finds them again.
//!
//! It is done once for a job, when it is ordered, by a worker of its own: the order is
//! answered at once, and a take added later sends nothing. The pictures that are still to be
//! sent are written down with the job ([`crate::job::Job::filing`]), so a desk that stops
//! before they are sent sends them when it starts again. A picture is named after what it
//! shows ([`depot::ref_path`]), so the depot holds it once however often it is sent.
//!
//! Under an R18 label the depot's label is made R18 before anything else is asked, and the
//! picture is sent into the zone with `zone=r18`. A picture chosen from the depot is copied
//! there rather than given the label, which would take it out of every other list.
use super::{Desk, export::refused};
use crate::{
    depot::{self, Filing},
    picture,
};
use reqwest::{StatusCode, header};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tracing::{info, warn};

/// How long the depot may take to answer one request about a picture.
const ASKING: Duration = Duration::from_mins(1);

/// Why the depot did not answer, without the address: it names the picture.
fn unanswered(e: reqwest::Error) -> String {
    format!("the depot did not answer: {}", e.without_url())
}

/// Why the depot's pictures of a label are not listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unlisted {
    NoSuchLabel,
    /// The label is R18, and the list was asked for under an ordinary one.
    Zoned,
}

impl Desk {
    /// The name of label `id` and whether it is R18, for the list of the depot's pictures
    /// under the depot's label of that name. The list is asked for under label `from`, when
    /// it says so: the pictures of an R18 label are not listed under an ordinary one.
    pub fn depot_label(&self, id: &str, from: Option<&str>) -> Result<(String, bool), Unlisted> {
        let book = self.lock();
        let label = book.shelf.get(id).ok_or(Unlisted::NoSuchLabel)?;
        if let Some(from) = from {
            let from = book.shelf.get(from).ok_or(Unlisted::NoSuchLabel)?;
            if label.r18 && !from.r18 {
                return Err(Unlisted::Zoned);
            }
        }
        Ok((label.name.clone(), label.r18))
    }

    /// The worker that leaves the reference pictures in the depot: of the jobs that still owe
    /// it, the one that was ordered first. A job's pictures are tried once; what the depot did
    /// not take is said in the log, and is tried again when the picture is used again.
    pub(super) async fn file(self: Arc<Self>) {
        loop {
            let next = self
                .lock()
                .jobs
                .iter()
                .find(|job| !job.filing.is_empty())
                .map(|job| job.id.clone());
            let Some(id) = next else {
                self.filings.notified().await;
                continue;
            };
            self.file_refs(&id).await;
            // sent or not, nothing is left to send
            self.filed(&id, None);
        }
    }

    /// Writes down that the picture kept as `file` of job `id` was left in the depot, or with
    /// `None`, that none of its pictures is left to send.
    fn filed(&self, id: &str, file: Option<&str>) {
        let mut book = self.lock();
        let Some(job) = book.jobs.iter_mut().find(|job| job.id == id) else {
            return;
        };
        let owed = job.filing.len();
        job.filing
            .retain(|left| file.is_some_and(|file| file != left));
        if job.filing.len() != owed {
            self.save(job);
        }
    }

    /// The label job `id` is under now: its id, its name and whether it is R18. `None` when
    /// the job is gone.
    fn label_now(&self, id: &str) -> Option<(String, String, bool)> {
        let book = self.lock();
        let job = book.jobs.iter().find(|job| job.id == id)?;
        let label = book.shelf.get(&job.label)?;
        Some((label.id.clone(), label.name.clone(), label.r18))
    }

    /// Leaves the reference pictures of job `id` that are still to be sent in the depot, in
    /// their order. Each goes by the label the job is under when it is sent.
    async fn file_refs(&self, id: &str) {
        let (Some(depot), Some(job)) = (self.config.depot.clone(), self.job(id)) else {
            return;
        };
        let mut sent = 0;
        let mut missed = None;
        // the depot's label that was made R18, and whether anything went to the zone
        let mut marked: Option<String> = None;
        let mut zoned = false;
        for file in &job.filing {
            let Some(picture) = job.pictures.refs.iter().find(|kept| kept.file == *file) else {
                continue;
            };
            let Some((label, name, r18)) = self.label_now(id) else {
                return;
            };
            // the job and its pictures are gone
            let Ok(bytes) = self.read(id, &picture.file) else {
                return;
            };
            zoned |= r18;
            let mut named = depot::label_name(&name);
            let from = picture
                .depot
                .as_deref()
                .and_then(|item| item.split_once('/'));
            let handed = picture.name.as_deref().unwrap_or(&picture.file);
            let ext = picture::ext(&picture.file);
            let filing = depot::filing(from, handed, &bytes, ext, r18);
            let mut done = async {
                if r18 && marked.as_deref() != Some(named.as_str()) {
                    marked = Some(named.clone());
                    named = self.mark(&depot, &named).await?;
                }
                match filing {
                    Filing::Label { source, path } => {
                        self.label_item(&depot, &source, &path, &named).await
                    }
                    Filing::Upload { path, title } => {
                        self.send_ref(&depot, &path, &title, &named, r18, bytes, ext)
                            .await
                    }
                }
            }
            .await;
            // the label was made R18 while the picture was sent to its ordinary namesake:
            // what the depot took goes into the zone with the depot's label
            if done.is_ok() && !r18 && self.lock().shelf.r18(&label) {
                zoned = true;
                done = self.mark(&depot, &named).await.map(drop);
            }
            match done {
                Ok(()) => {
                    sent += 1;
                    self.filed(id, Some(file));
                }
                Err(e) => {
                    missed = Some(e);
                    break;
                }
            }
        }
        // as with the jobs: what went wrong under an R18 label is not in the log
        let quiet = zoned || self.in_zone(id);
        let of = job.filing.len();
        match missed {
            None => info!(job = %id, pictures = sent, "reference pictures left in the depot"),
            Some(_) if quiet => {
                warn!(job = %id, sent, of, "reference pictures were not left in the depot");
            }
            Some(why) => {
                warn!(job = %id, sent, of, "reference pictures were not left in the depot: {why}");
            }
        }
    }

    /// Puts the depot's label `label` on the item `source`/`path`.
    async fn label_item(
        &self,
        depot: &str,
        source: &str,
        path: &str,
        label: &str,
    ) -> Result<(), String> {
        let response = self
            .http
            .patch(depot::item_url(depot, source, path)?)
            .json(&json!({"add_labels": [label]}))
            .timeout(ASKING)
            .send()
            .await
            .map_err(unanswered)?;
        if !response.status().is_success() {
            return Err(refused(response).await);
        }
        Ok(())
    }

    /// Sends a picture to `path` under the depot's label `label`, titled `title`, unless the
    /// depot has it there: then it is given the label, if it does not carry it yet.
    #[allow(clippy::too_many_arguments)] // what one upload is described by
    async fn send_ref(
        &self,
        depot: &str,
        path: &str,
        title: &str,
        label: &str,
        r18: bool,
        bytes: Vec<u8>,
        ext: &str,
    ) -> Result<(), String> {
        let found = self
            .http
            .get(depot::item_url(depot, depot::SOURCE, path)?)
            .timeout(ASKING)
            .send()
            .await
            .map_err(unanswered)?;
        match found.status() {
            StatusCode::NOT_FOUND => {}
            status if status.is_success() => {
                let item: Value = found.json().await.map_err(|e| e.to_string())?;
                let labels = item["labels"].as_array();
                if labels.is_some_and(|labels| labels.iter().any(|known| known == label)) {
                    return Ok(());
                }
                return self.label_item(depot, depot::SOURCE, path, label).await;
            }
            _ => return Err(refused(found).await),
        }
        let kind = mime_guess::from_ext(ext).first_or_octet_stream();
        let response = self
            .http
            .put(depot::upload_url(depot, path, label, r18, Some(title))?)
            .header(header::CONTENT_TYPE, kind.as_ref())
            .body(bytes)
            .timeout(ASKING)
            .send()
            .await
            .map_err(unanswered)?;
        if !response.status().is_success() {
            return Err(refused(response).await);
        }
        Ok(())
    }
}
