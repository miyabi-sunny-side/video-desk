//! Holding the GPU with a lease while a take is made. The lease is taken before the take is
//! queued in ComfyUI, renewed as often as gpu-switch says while the take is under way and
//! while what it left in ComfyUI is taken back out, and ended with "done" once what it made is
//! kept. Until then gpu-switch hands the GPU to nobody else, so it does not stop ComfyUI under
//! the take; who gets the GPU after it is up to gpu-switch. When the lease goes to another
//! tenant all the same (it was taken back, or ran out, while a tenant waited in line), the take
//! asks for the GPU again in line once ComfyUI does not answer, and a take whose prompt ComfyUI
//! lost meanwhile is made again. A gpu-switch older than leases is asked as before there were
//! any. While gpu-switch does not answer, the take waits for it.
use super::{Desk, now};
use crate::{
    gpu::{Asked, Done, Leasing, Switch, Unasked},
    job::{Job, Phase, Take},
    model::{Held, Mark},
};
use std::{
    sync::{Arc, MutexGuard},
    time::{Duration, Instant},
};
use tracing::{info, warn};

/// How often the GPU is asked for again while someone else is busy on it, of a gpu-switch
/// older than leases.
const ASK_AGAIN: Duration = Duration::from_secs(3);
/// How long a request for the GPU stands in gpu-switch's line before it is sent again: the
/// answer tells the page who is busy then.
const LINE_WAIT: Duration = Duration::from_secs(10);
/// What a take waits for, in `waiting_for`, while gpu-switch does not answer.
const GPU_SWITCH: &str = "gpu-switch";
/// What a take waits for, in `waiting_for`, while ComfyUI, stuck with it, is started anew.
const RESTART: &str = "ComfyUI restart";

/// What a take asks gpu-switch for the GPU for, which decides how it asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asking {
    /// To make it: before it is queued in ComfyUI, the first time or again, and while ComfyUI
    /// does not answer for it. It waits while gpu-switch does not answer, and a gpu-switch
    /// older than leases is asked without one.
    ToMake,
    /// For a take a stopped server left in ComfyUI, before ComfyUI is asked about it: with a
    /// lease only, and given up while gpu-switch does not answer, so that ComfyUI is followed
    /// meanwhile.
    Resumed,
}

impl Desk {
    pub(super) fn leasing(&self) -> MutexGuard<'_, Leasing> {
        self.lease
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// gpu-switch has just started ComfyUI, or had it let go of what another tenant loaded:
    /// it holds no model, and what it shows of its work came before.
    fn emptied(&self) {
        self.holds(Held::Nothing);
        *self.seen() = Mark::Emptied;
    }

    /// Asks gpu-switch for the GPU for a take, with a lease where gpu-switch keeps leases, for
    /// as long as others go before it: meanwhile the take waits, and says for whom. The first
    /// request does not stand in line, so a refusal names at once who is busy; the next ones
    /// do. Where gpu-switch keeps no leases, the GPU is asked for without one, every three
    /// seconds as before there were leases; or, for a take that was `Resumed`, not at all.
    /// While gpu-switch does not answer, the take waits for it, says so, and asks again every
    /// three seconds, for as long as it takes; one that was `Resumed` gives up. An error
    /// gpu-switch answers with is given up at once. Answers whether the GPU came from another
    /// tenant (`changed`).
    pub(super) async fn take_gpu(
        &self,
        job: &Job,
        take: &Take,
        switch: &Switch,
        asking: Asking,
    ) -> Result<bool, String> {
        let n = take.n;
        let started = Instant::now();
        // since when gpu-switch has not answered the take, while it waits for that
        let mut unanswered = None;
        let owner = loop {
            match switch.owner().await {
                Ok(owner) => break owner,
                Err(e) => self.unheard(job, take, asking, e, &mut unanswered).await?,
            }
        };
        if owner.as_deref() != Some(switch.tenant()) {
            self.borrow(owner);
        }
        // the seconds to stand in line, while the GPU is asked for with a lease
        let mut wait = Some(0);
        // it waited: for others, or for gpu-switch to answer
        let mut waited = unanswered.is_some();
        let changed = loop {
            let asked = match switch.ask(wait.is_some(), wait.unwrap_or(0)).await {
                Ok(asked) => asked,
                Err(e) => {
                    self.unheard(job, take, asking, e, &mut unanswered).await?;
                    waited = true;
                    continue;
                }
            };
            if let Some(since) = unanswered.take() {
                info!(job = %job.id, take = n, seconds = since.elapsed().as_secs_f64(), "gpu-switch answers again");
            }
            self.leasing().answered(&asked);
            match asked {
                Asked::Granted { changed, .. } => break changed,
                Asked::Busy(names) => {
                    waited = true;
                    self.update_take(&job.id, n, |take| {
                        if take.phase != Phase::Waiting {
                            take.enter(Phase::Waiting, now());
                        }
                        take.waiting_for = names;
                    });
                    match wait {
                        Some(_) => wait = Some(crate::pace::of(LINE_WAIT).as_secs().max(1)),
                        None => crate::pace::wait(ASK_AGAIN).await,
                    }
                }
                Asked::Unleased if asking == Asking::Resumed => return Ok(false),
                Asked::Unleased => wait = None,
            }
        };
        // a lease to renew from now on
        self.leases.notify_one();
        if changed {
            // A tenant that had the GPU already may have used ComfyUI in any way.
            self.emptied();
        }
        // how long it waited, once it waited, or the first time; and nobody is waited for now
        let unsaid = self.job(&job.id).and_then(|job| {
            let take = job.take(n)?;
            Some(take.took.waiting.is_none() || !take.waiting_for.is_empty())
        });
        if waited || unsaid == Some(true) {
            self.update_take(&job.id, n, |take| {
                take.waiting_for.clear();
                if waited || take.took.waiting.is_none() {
                    take.took.waiting = Some(started.elapsed().as_secs_f64());
                }
            });
        }
        Ok(changed)
    }

    /// What a take does when gpu-switch gave no answer to its request for the GPU (`e`): it
    /// waits while gpu-switch does not answer, says so the first time, and asks again a moment
    /// later. A take that was `Resumed`, and an error gpu-switch answered with, give up.
    /// `since` is when gpu-switch stopped answering the take.
    async fn unheard(
        &self,
        job: &Job,
        take: &Take,
        asking: Asking,
        e: Unasked,
        since: &mut Option<Instant>,
    ) -> Result<(), String> {
        let e = match e {
            Unasked::Unanswered(e) if asking == Asking::ToMake => e,
            e => return Err(e.to_string()),
        };
        if since.is_none() {
            *since = Some(Instant::now());
            warn!(job = %job.id, take = take.n, "{e}: the take waits for gpu-switch, and asks again");
            self.update_take(&job.id, take.n, |take| {
                if take.phase != Phase::Waiting {
                    take.enter(Phase::Waiting, now());
                }
                take.waiting_for = vec![GPU_SWITCH.to_owned()];
            });
        }
        crate::pace::wait(ASK_AGAIN).await;
        Ok(())
    }

    /// Asks for the GPU again for a take that is in ComfyUI while ComfyUI does not answer, as
    /// while gpu-switch has stopped it for another tenant. Waits in line until gpu-switch hands
    /// the GPU back, which starts ComfyUI, and waits while gpu-switch does not answer: ComfyUI
    /// is not counted as gone meanwhile. Answers whether the GPU came back from another
    /// tenant. An error gpu-switch answers with fails nothing: the take goes on as ComfyUI
    /// tells, and the GPU is asked for again at the next look. `unanswered` counts such
    /// answers in a row.
    pub(super) async fn regain(
        &self,
        job: &Job,
        take: &Take,
        switch: &Switch,
        unanswered: &mut u32,
    ) -> bool {
        match self.take_gpu(job, take, switch, Asking::ToMake).await {
            Ok(changed) => {
                *unanswered = 0;
                changed
            }
            Err(e) => {
                *unanswered = unanswered.saturating_add(1);
                if *unanswered == 1 {
                    warn!(job = %job.id, take = take.n, "{e}: the GPU is asked for again");
                }
                false
            }
        }
    }

    /// Has ComfyUI, stuck with a take, started anew: gpu-switch takes the GPU back from the
    /// tenant by force, which ends ComfyUI's jobs and stops it, and the take asks for the GPU
    /// again as for a new one ([`Desk::take_gpu`]), which starts ComfyUI. Meanwhile the take
    /// says so. The lease ends with the force: it is not renewed until the take holds a new one.
    /// `Ok(false)` when gpu-switch did not take the GPU back, and ComfyUI was not started anew.
    pub(super) async fn restart(
        &self,
        job: &Job,
        take: &Take,
        switch: &Switch,
    ) -> Result<bool, String> {
        self.update_take(&job.id, take.n, |take| {
            if take.phase != Phase::Waiting {
                take.enter(Phase::Waiting, now());
            }
            take.waiting_for = vec![RESTART.to_owned()];
        });
        {
            let _line = self.lease_line.lock().await;
            if let Err(e) = switch.force_release().await {
                warn!(job = %job.id, take = take.n, "{e}: ComfyUI was not started anew");
                self.update_take(&job.id, take.n, |take| take.waiting_for.clear());
                return Ok(false);
            }
            *self.leasing() = Leasing::default();
        }
        self.take_gpu(job, take, switch, Asking::ToMake).await?;
        Ok(true)
    }

    /// The worker that renews the lease while a take holds one, as often as gpu-switch says.
    /// A lease that ran out, or was taken back with nobody in line, is taken anew by the same
    /// request. One that went to another tenant is not renewed any more: gpu-switch stops
    /// ComfyUI for that tenant, and the take asks for the GPU again, in line, once ComfyUI does
    /// not answer ([`Desk::regain`]). A renewal that is not answered is tried again the next
    /// time, within the time the lease lasts.
    pub(super) async fn keep_lease(self: Arc<Self>) {
        let Some(switch) = self.switch.clone() else {
            return;
        };
        let mut unanswered = 0_u32;
        loop {
            let Some(every) = self.leasing().every else {
                self.leases.notified().await;
                continue;
            };
            tokio::select! {
                () = tokio::time::sleep(every) => {}
                // taken anew, or let go of
                () = self.leases.notified() => continue,
            }
            let _line = self.lease_line.lock().await;
            if self.leasing().every.is_none() {
                continue;
            }
            let asked = match switch.ask(true, 0).await {
                Ok(asked) => asked,
                Err(e) => {
                    unanswered = unanswered.saturating_add(1);
                    if unanswered == 1 {
                        warn!("the lease on the GPU was not renewed: {e}; it is tried again");
                    }
                    continue;
                }
            };
            unanswered = 0;
            self.leasing().answered(&asked);
            match asked {
                Asked::Granted {
                    from,
                    changed,
                    lease,
                } => {
                    if lease.is_some_and(|lease| !lease.renewed) {
                        info!("the lease on the GPU had ended: it is held anew");
                    }
                    if changed {
                        warn!(
                            from = from.as_deref().unwrap_or("nobody"),
                            "the GPU came back from another tenant: ComfyUI was started anew"
                        );
                        if from.as_deref() != Some(switch.tenant()) {
                            self.borrow(from);
                        }
                        self.emptied();
                    }
                }
                Asked::Busy(names) => {
                    warn!(busy = ?names, "the lease on the GPU went to another tenant");
                }
                Asked::Unleased => info!("gpu-switch keeps no leases any more"),
            }
        }
    }

    /// Says that take `n` of a job is done, for the lease it held: once what it made is kept,
    /// and what it left in ComfyUI is taken back out, also for a take that failed or was
    /// stopped. From then on gpu-switch may hand the GPU to another tenant, and stop ComfyUI.
    /// Nothing is said for a take that took no lease.
    pub(super) async fn say_done(&self, id: &str, n: u32) {
        let Some(switch) = &self.switch else {
            return;
        };
        let _line = self.lease_line.lock().await;
        let leasing = std::mem::take(&mut *self.leasing());
        if !leasing.taken {
            return;
        }
        if let Some(job) = self.job(id)
            && let Some(take) = job.take(n).filter(|take| take.phase == Phase::Done)
            && let Some(file) = self.video_of(&job, take)
            && !file.is_file()
        {
            warn!(job = %id, take = n, "what the take made is not where its record says");
        }
        match switch.done().await {
            // the take is named by the line that said how it ended
            Ok(Done::Ended { next }) => {
                info!(
                    next = next.as_deref().unwrap_or("nobody"),
                    "told gpu-switch that the take is done"
                );
            }
            Ok(Done::Unheld { taken_back }) => {
                info!(
                    taken_back = taken_back.as_deref().unwrap_or("no"),
                    "the lease on the GPU had ended before the take was done"
                );
            }
            Ok(Done::Unknown) => {}
            Err(e) => {
                warn!(job = %id, take = n, "{e}: gpu-switch was not told that the take is done, and lets the lease run out");
            }
        }
    }
}
