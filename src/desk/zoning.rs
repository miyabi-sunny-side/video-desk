//! Making the depot's label R18 when a label of the desk is made R18.
//!
//! What a label wrote to the depot, and the reference pictures it left there, lie under the
//! depot's label of the same name ([`depot::label_name`]). Once the label is R18 they belong
//! in the depot's zone as well, so the depot is asked to make its label of that name R18: that
//! takes in everything under it, whoever put it there. A depot without such a label, or with
//! one that is R18 already, is asked nothing more, and no empty R18 label is made there.
//!
//! What is still to be done is written down with the label ([`Label::depot_mark`]) in the
//! moment it becomes R18: a desk that stops first does it when it starts again. A depot that
//! does not answer, or refuses, is asked again by itself, soon at first and then once a
//! minute, for as long as the label is R18; why it failed is told with the label. A label that
//! is made ordinary again asks nothing of the depot: the depot's label is made ordinary on the
//! depot's page.
use super::{
    Desk,
    export::{refused, unanswered},
};
use crate::{depot, label::Label};
use serde::Serialize;
use serde_json::Value;
use std::{sync::Arc, time::Duration};
use tracing::{info, warn};

/// How long the depot may take to answer.
const ASKING: Duration = Duration::from_secs(30);
/// How long the worker waits before it asks a depot that failed once, and the most it waits.
const FIRST_RETRY: Duration = Duration::from_secs(2);
const LAST_RETRY: Duration = Duration::from_mins(1);

/// How long the worker waits before it asks the depot again, after `failures` tries in a row
/// that failed: twice as long after each, up to a minute.
fn retry_after(failures: u32) -> Duration {
    let doubled = 2_u32.saturating_pow(failures.saturating_sub(1));
    FIRST_RETRY.saturating_mul(doubled).min(LAST_RETRY)
}

/// The depot's label a label still owes it to make R18.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DepotMark {
    /// The name of the depot's label: the name the label had when it was made R18.
    pub name: String,
    /// Why the depot did not make it R18 the last time it was asked; `None` until it failed.
    pub failure: Option<String>,
}

/// What became of a depot's label a label owed it to make R18.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Zoned {
    /// The depot made it R18.
    Made,
    /// The depot has no ordinary label of the name: nothing to make R18.
    Absent,
    /// The label was made ordinary, or removed, before the depot was asked.
    Dropped,
}

/// The last failure for a label, and the name it was for.
pub(super) type Failures = std::collections::HashMap<String, (String, String)>;

impl Desk {
    fn failures(&self) -> std::sync::MutexGuard<'_, Failures> {
        self.zoning_failures
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// What `label` still owes the depot, as it is told; `None` when it owes nothing, and
    /// whenever no depot is set.
    #[must_use]
    pub fn depot_mark(&self, label: &Label) -> Option<DepotMark> {
        self.config.depot.as_ref()?;
        let name = label.depot_mark.clone()?;
        let failure = self
            .failures()
            .get(&label.id)
            .filter(|(failed, _)| *failed == name)
            .map(|(_, why)| why.clone());
        Some(DepotMark { name, failure })
    }

    /// The worker that makes the depot's labels R18 for the labels that were made R18, as long
    /// as the server runs. It begins with what a stopped server left owed.
    pub(super) async fn zone_depot(self: Arc<Self>) {
        let Some(depot) = self.config.depot.clone() else {
            return;
        };
        let mut failures = 0;
        loop {
            let owed = self.lock().shelf.owed();
            // what is no longer owed has no failure to tell
            self.failures()
                .retain(|id, _| owed.iter().any(|(owing, _)| owing == id));
            let mut failed = false;
            for (id, name) in owed {
                match self.zone_depot_label(&depot, &id, &name).await {
                    Ok(zoned) => self.zoned(&id, &name, zoned),
                    Err(why) => {
                        failed = true;
                        self.unzoned(&id, &name, why);
                    }
                }
            }
            if failed {
                failures += 1;
                tokio::select! {
                    () = self.zonings.notified() => {}
                    () = tokio::time::sleep(retry_after(failures)) => {}
                }
            } else {
                failures = 0;
                self.zonings.notified().await;
            }
        }
    }

    /// Makes the depot's label of the name `owed` R18 for label `id`, when the depot has it
    /// and it is ordinary, and the label still owes it then.
    async fn zone_depot_label(&self, depot: &str, id: &str, owed: &str) -> Result<Zoned, String> {
        let name = depot::label_name(owed);
        let mut url =
            reqwest::Url::parse(depot).map_err(|e| format!("the depot's address: {e}"))?;
        url.path_segments_mut()
            .map_err(|()| "the depot's address cannot hold a path")?
            .extend(["api", "labels"]);
        let response = self
            .http
            .get(url)
            .timeout(ASKING)
            .send()
            .await
            .map_err(unanswered)?;
        if !response.status().is_success() {
            return Err(refused(response).await);
        }
        let labels: Value = response.json().await.map_err(|e| e.to_string())?;
        if depot::zoned(&labels, &name) != Some(false) {
            return Ok(Zoned::Absent);
        }
        // made ordinary while the depot was asked: the depot's label is left ordinary
        let owing = self.lock().shelf.owed();
        if !owing
            .iter()
            .any(|(owing, name)| owing == id && name == owed)
        {
            return Ok(Zoned::Dropped);
        }
        self.mark(depot, &name).await.map(|_| Zoned::Made)
    }

    /// Notes that label `id` owes the depot nothing more for `name`.
    fn zoned(&self, id: &str, name: &str, zoned: Zoned) {
        let failed = self.failures().remove(id).is_some();
        {
            let mut book = self.lock();
            if book.shelf.marked(id, name)
                && let Err(e) = self.keep_shelf(&book.shelf)
            {
                // asked once more when the desk starts again, and then found R18
                warn!(label = %id, "that the depot's label was made R18 is not kept: {e}");
            }
        }
        match (zoned, failed) {
            (Zoned::Made, true) => info!(label = %id, "the depot's label was made R18 after all"),
            (Zoned::Made, false) => info!(label = %id, "the depot's label was made R18"),
            (Zoned::Absent, _) => {
                info!(label = %id, "the depot has no ordinary label of the name: nothing was made R18");
            }
            (Zoned::Dropped, _) => {}
        }
    }

    /// Notes why the depot did not make the label of `name` R18 for label `id`. The log says
    /// so once, and not why: the label is R18.
    fn unzoned(&self, id: &str, name: &str, why: String) {
        let first = self
            .failures()
            .insert(id.to_owned(), (name.to_owned(), why))
            .is_none();
        if first {
            warn!(label = %id, "the depot's label was not made R18; it is asked again");
        }
    }

    /// Wakes the worker: a label was changed.
    pub(super) fn rezone(&self) {
        self.zonings.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_depot_that_fails_is_asked_again_later_and_later_up_to_a_minute() {
        let waits: Vec<u64> = (1..=8).map(|n| retry_after(n).as_secs()).collect();
        assert_eq!(waits, [2, 4, 8, 16, 32, 60, 60, 60]);
        assert_eq!(retry_after(u32::MAX), LAST_RETRY, "no overflow");
        assert_eq!(retry_after(0), FIRST_RETRY);
    }
}
