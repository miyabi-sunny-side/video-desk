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
//!
//! A label that is given another name has the depot rename its label of the old name in the
//! same way ([`Label::depot_rename`]): the picker finds what was left there under the label's
//! name, and an export goes in with it. A depot without a label of the old name is asked
//! nothing; one that has the new name as well merges the two. The renamed label is R18 when the
//! label is, or either of the two was ([`depot::relabel`]).
use super::{
    Desk,
    export::{refused, unanswered},
    retry_after,
};
use crate::{depot, label::Label};
use serde::Serialize;
use serde_json::Value;
use std::{sync::Arc, time::Duration};
use tracing::{info, warn};

/// How long the depot may take to answer.
const ASKING: Duration = Duration::from_secs(30);

/// The depot's label a label still owes it to make R18, or to rename.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DepotMark {
    /// The name of the depot's label: the name the label had when it was made R18, or a name
    /// it had before it was renamed.
    pub name: String,
    /// Why the depot did not do it the last time it was asked; `None` until it failed.
    pub failure: Option<String>,
}

/// What a label owes the depot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Owed {
    /// To make its label of a name R18.
    Mark,
    /// To give its label of a name the label's name.
    Rename,
}

/// What became of a depot's label a label owed it to make R18, or to rename.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Zoned {
    /// The depot did it.
    Made,
    /// The depot has no label of the name to do it to (an ordinary one, to make R18).
    Absent,
    /// The label owed it no more by the time the depot was asked.
    Dropped,
}

/// The last failure for a label and what it owed, and the name it was for.
pub(super) type Failures = std::collections::HashMap<(String, Owed), (String, String)>;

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
            .get(&(label.id.clone(), Owed::Mark))
            .filter(|(failed, _)| *failed == name)
            .map(|(_, why)| why.clone());
        Some(DepotMark { name, failure })
    }

    /// The rename `label` still owes the depot, as it is told: the one that failed last, else
    /// the first; `None` when it owes none, and whenever no depot is set.
    #[must_use]
    pub fn depot_rename(&self, label: &Label) -> Option<DepotMark> {
        self.config.depot.as_ref()?;
        let failed = self
            .failures()
            .get(&(label.id.clone(), Owed::Rename))
            .filter(|(failed, _)| label.depot_rename.contains(failed))
            .cloned();
        match failed {
            Some((name, why)) => Some(DepotMark {
                name,
                failure: Some(why),
            }),
            None => Some(DepotMark {
                name: label.depot_rename.first()?.clone(),
                failure: None,
            }),
        }
    }

    /// The worker that makes the depot's labels R18 for the labels that were made R18, as long
    /// as the server runs. It begins with what a stopped server left owed.
    pub(super) async fn zone_depot(self: Arc<Self>) {
        let Some(depot) = self.config.depot.clone() else {
            return;
        };
        let mut failures = 0;
        loop {
            let (owed, relabels) = {
                let book = self.lock();
                (book.shelf.owed(), book.shelf.renames())
            };
            // what is no longer owed has no failure to tell
            self.failures().retain(|(id, owes), (name, _)| match owes {
                Owed::Mark => owed.iter().any(|(owing, _)| owing == id),
                Owed::Rename => relabels
                    .iter()
                    .any(|(owing, from, ..)| owing == id && from == name),
            });
            let mut failed = false;
            // into the zone first: a label renamed as it was made R18 is renamed R18
            for (id, name) in owed {
                match self.zone_depot_label(&depot, &id, &name).await {
                    Ok(zoned) => self.zoned(&id, &name, zoned),
                    Err(why) => {
                        failed = true;
                        self.unzoned(&id, Owed::Mark, &name, why);
                    }
                }
            }
            for (id, from, ..) in relabels {
                match self.rename_depot_label(&depot, &id, &from).await {
                    Ok(renamed) => self.renamed(&id, &from, renamed),
                    Err(why) => {
                        failed = true;
                        self.unzoned(&id, Owed::Rename, &from, why);
                    }
                }
            }
            if failed {
                failures += 1;
                tokio::select! {
                    () = self.zonings.notified() => {}
                    () = crate::pace::wait(retry_after(failures)) => {}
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
        let labels = self.depot_labels(depot).await?;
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

    /// The depot's labels, as `GET /api/labels` answers.
    async fn depot_labels(&self, depot: &str) -> Result<Value, String> {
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
        response.json().await.map_err(|e| e.to_string())
    }

    /// Gives the depot's label of the name `from` the name label `id` has, when the depot has
    /// it and the label still owes it then.
    async fn rename_depot_label(&self, depot: &str, id: &str, from: &str) -> Result<Zoned, String> {
        let labels = self.depot_labels(depot).await?;
        // the label as it is when the depot is asked: renamed again meanwhile, the newest name
        let now = {
            let book = self.lock();
            book.shelf
                .get(id)
                .filter(|label| label.depot_rename.iter().any(|owed| owed == from))
                .map(|label| (label.name.clone(), label.r18))
        };
        let Some((to, r18)) = now else {
            return Ok(Zoned::Dropped);
        };
        let Some((name, body)) = depot::relabel(&labels, from, &to, r18) else {
            return Ok(Zoned::Absent);
        };
        let response = self
            .http
            .patch(depot::label_url(depot, &name)?)
            .json(&body)
            .timeout(ASKING)
            .send()
            .await
            .map_err(unanswered)?;
        if !response.status().is_success() {
            return Err(refused(response).await);
        }
        Ok(Zoned::Made)
    }

    /// Notes that label `id` owes the depot no rename of its label `from` any more.
    fn renamed(&self, id: &str, from: &str, renamed: Zoned) {
        let failed = self
            .failures()
            .remove(&(id.to_owned(), Owed::Rename))
            .is_some();
        {
            let mut book = self.lock();
            if book.shelf.relabeled(id, from)
                && let Err(e) = self.keep_shelf(&book.shelf)
            {
                // asked once more when the desk starts again, and then found gone
                warn!(label = %id, "that the depot's label was renamed is not kept: {e}");
            }
        }
        match (renamed, failed) {
            (Zoned::Made, true) => info!(label = %id, "the depot's label was renamed after all"),
            (Zoned::Made, false) => info!(label = %id, "the depot's label was renamed"),
            (Zoned::Absent | Zoned::Dropped, _) => {}
        }
    }

    /// Notes that something was left in the depot under label `id`'s name `name`: when the
    /// label was renamed meanwhile, the depot's label of that name is renamed as well.
    pub(super) fn left_under(&self, id: &str, name: &str) {
        let mut book = self.lock();
        if book.shelf.left_under(id, name) {
            if let Err(e) = self.keep_shelf(&book.shelf) {
                warn!(label = %id, "that the depot's label is to be renamed is not kept: {e}");
            }
            drop(book);
            self.rezone();
        }
    }

    /// Notes that label `id` owes the depot nothing more for `name`.
    fn zoned(&self, id: &str, name: &str, zoned: Zoned) {
        let failed = self
            .failures()
            .remove(&(id.to_owned(), Owed::Mark))
            .is_some();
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

    /// Notes why the depot did not do what label `id` owes it for its label of `name`. The
    /// log says so once, and not why: the label may be R18.
    fn unzoned(&self, id: &str, owes: Owed, name: &str, why: String) {
        let first = self
            .failures()
            .insert((id.to_owned(), owes), (name.to_owned(), why))
            .is_none();
        match owes {
            _ if !first => {}
            Owed::Mark => {
                warn!(label = %id, "the depot's label was not made R18; it is asked again");
            }
            Owed::Rename => {
                warn!(label = %id, "the depot's label was not renamed; it is asked again");
            }
        }
    }

    /// Wakes the worker: a label was changed.
    pub(super) fn rezone(&self) {
        self.zonings.notify_one();
    }
}
