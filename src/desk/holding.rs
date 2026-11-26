//! Holding the queue from outside: while anyone holds it, the worker makes the take under way
//! to its end, begins no other, and gives back the GPU it borrowed. Orders are taken and their
//! prompts written all the same. The holds are kept in [`HOLDS`] before they are answered: a
//! desk that starts again, after a stop or an update, holds the queue as it was, and takes out
//! a hold that ran out while it was stopped.
use super::{Desk, keep_file, now};
use crate::hold::{self, Holds, Minutes, Put, Standing};
use std::{
    path::Path,
    sync::{MutexGuard, atomic::Ordering},
    time::Duration,
};
use tracing::{info, warn};

/// The file, under the state directory, the holds are kept in.
pub(super) const HOLDS: &str = "hold.json";

/// Why the queue was not held, or a hold not lifted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unheld {
    Refused(hold::Refusal),
    /// The holds could not be kept: nothing was changed.
    Storage(String),
}

/// Reads the holds kept in `file`, taking out those that ran out while the desk was stopped.
pub(super) fn kept(file: &Path) -> std::io::Result<Holds> {
    let mut holds = match std::fs::read_to_string(file) {
        Ok(text) => Holds::read(&text).map_err(|e| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("{}: {e}", file.display()),
            )
        })?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Holds::default()),
        Err(e) => return Err(e),
    };
    let ended = holds.run_out(now());
    for one in &ended {
        info!(by = %one.by, "a hold ran out while the desk was stopped");
    }
    if !ended.is_empty()
        && let Err(e) = keep_file(file, holds.json().as_bytes())
    {
        warn!("{}: {e}", file.display());
    }
    if holds.held() {
        let by: Vec<&str> = holds.all().iter().map(|one| one.by.as_str()).collect();
        info!(?by, "the queue is held");
    }
    Ok(holds)
}

impl Desk {
    fn holding(&self) -> MutexGuard<'_, Holds> {
        self.queue_holds
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Writes the holds down, whole or not at all.
    fn keep_holds(&self, holds: &Holds) -> std::io::Result<()> {
        keep_file(&self.holds_file, holds.json().as_bytes())
    }

    /// Takes out the holds that have run out, and answers whether the queue is held.
    pub(super) fn held(&self) -> bool {
        let mut holds = self.holding();
        let ended = holds.run_out(now());
        if !ended.is_empty() {
            for one in &ended {
                info!(by = %one.by, held = holds.held(), "a hold ran out");
            }
            if let Err(e) = self.keep_holds(&holds) {
                warn!("{}: {e}", self.holds_file.display());
            }
        }
        holds.held()
    }

    /// How long until the first hold runs out: `None` while none does by itself.
    pub(super) fn until_a_hold_ends(&self) -> Option<Duration> {
        let end = self.holding().next_end()?;
        Some(Duration::from_secs(end.saturating_sub(now())))
    }

    /// Tells what waits for the desk to be idle to look again: a take ended, or the GPU was
    /// given back.
    pub(super) fn stir(&self) {
        self.stirs.send_replace(());
    }

    /// Where the queue stands now.
    #[must_use]
    pub fn standing(&self) -> Standing {
        self.held();
        let holds = self.holding();
        let book = self.lock();
        Standing::of(&holds, &book.jobs, self.borrowed.load(Ordering::SeqCst))
    }

    /// Where the queue stands once the desk is idle, or once `wait` has gone by.
    pub async fn standing_after(&self, wait: Duration) -> Standing {
        let mut stirs = self.stirs.subscribe();
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            let standing = self.standing();
            if standing.idle {
                return standing;
            }
            tokio::select! {
                stirred = stirs.changed() => {
                    if stirred.is_err() {
                        return standing;
                    }
                }
                () = tokio::time::sleep_until(deadline) => return self.standing(),
            }
        }
    }

    /// Holds the queue for `by`, for `reason`, as long as `minutes` says: in the place of a
    /// hold of the same name. Kept before it is answered.
    pub fn hold(&self, by: &str, reason: &str, minutes: &Minutes) -> Result<Standing, Unheld> {
        let asked = hold::asked(by, reason, minutes, now()).map_err(Unheld::Refused)?;
        {
            let mut holds = self.holding();
            let before = holds.clone();
            let (by, until) = (asked.by.clone(), asked.until_unix);
            let put = holds.put(asked);
            if let Err(e) = self.keep_holds(&holds) {
                *holds = before;
                return Err(Unheld::Storage(e.to_string()));
            }
            match put {
                Put::New => info!(by, until_unix = ?until, "the queue is held"),
                Put::Again => info!(by, until_unix = ?until, "a hold is asked for again"),
            }
        }
        // the worker looks again: it gives the GPU back once nothing is made, and wakes when
        // the hold runs out
        self.wake.notify_one();
        Ok(self.standing())
    }

    /// Lifts the hold of `by`, or with `None` every hold; one that is not there is lifted as
    /// well. The queue goes on once no hold is left.
    pub fn resume(&self, by: Option<&str>) -> Result<Standing, Unheld> {
        let by = by.map(hold::by).transpose().map_err(Unheld::Refused)?;
        {
            let mut holds = self.holding();
            let before = holds.clone();
            let lifted = holds.lift(by.as_deref());
            if !lifted.is_empty() {
                if let Err(e) = self.keep_holds(&holds) {
                    *holds = before;
                    return Err(Unheld::Storage(e.to_string()));
                }
                for one in &lifted {
                    info!(by = %one.by, held = holds.held(), "a hold is lifted");
                }
            }
        }
        self.wake.notify_one();
        Ok(self.standing())
    }
}
