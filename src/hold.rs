//! Holding the queue: who asked that the desk begin no next take, why, and until when. While
//! one hold is left, the take under way is made to its end and the others wait in their order;
//! the queue goes on once the last hold is lifted or runs out.
use crate::job::{Job, Take};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

/// How long a hold lasts when the asking names no time, in minutes.
pub const DEFAULT_MINUTES: u64 = 30;
/// The longest a hold may be asked for, in minutes.
pub const MOST_MINUTES: u64 = 240;
/// The longest a request may wait for the desk to be idle, in seconds.
pub const MOST_WAIT: u64 = 600;
/// The most characters the name of who holds the queue has.
pub const BY_MAX: usize = 40;
/// The most characters the reason of a hold has.
pub const REASON_MAX: usize = 120;

/// One who holds the queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hold {
    /// Who holds it: a hold of the same name takes the place of this one.
    pub by: String,
    /// What for.
    pub reason: String,
    /// Since when this one has held the queue.
    pub since_unix: u64,
    /// When the hold runs out by itself; `None` for one that lasts until it is lifted.
    pub until_unix: Option<u64>,
}

/// How long a hold is asked for, as the asking says it.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Minutes {
    /// Not said: [`DEFAULT_MINUTES`].
    #[default]
    Unsaid,
    /// A number of minutes, or `null` for a hold that lasts until it is lifted.
    Said(Value),
}

impl<'de> Deserialize<'de> for Minutes {
    fn deserialize<D: serde::Deserializer<'de>>(field: D) -> Result<Self, D::Error> {
        Value::deserialize(field).map(Self::Said)
    }
}

/// Why a hold was not put.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    ByEmpty,
    ByTooLong,
    ReasonEmpty,
    ReasonTooLong,
    /// Not a whole number of minutes from 1 to [`MOST_MINUTES`], nor `null`.
    Minutes,
}

/// A text as it is kept: on one line, without the space around it; `None` when nothing is left.
fn line(text: &str) -> Option<String> {
    let shown: String = text
        .chars()
        .filter(|c| c.is_whitespace() || !c.is_control())
        .collect();
    let line = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    (!line.is_empty()).then_some(line)
}

/// The name of who holds the queue, as it is kept and looked for.
pub fn by(text: &str) -> Result<String, Refusal> {
    let by = line(text).ok_or(Refusal::ByEmpty)?;
    if by.chars().count() > BY_MAX {
        return Err(Refusal::ByTooLong);
    }
    Ok(by)
}

/// When a hold asked for at `now` runs out: `None` for one that lasts until it is lifted.
pub fn until(minutes: &Minutes, now: u64) -> Result<Option<u64>, Refusal> {
    let minutes = match minutes {
        Minutes::Unsaid => DEFAULT_MINUTES,
        Minutes::Said(Value::Null) => return Ok(None),
        Minutes::Said(said) => said
            .as_u64()
            .filter(|minutes| (1..=MOST_MINUTES).contains(minutes))
            .ok_or(Refusal::Minutes)?,
    };
    Ok(Some(now + minutes * 60))
}

/// How long a hold is asked for where it must run out by itself: an agent, over MCP, may
/// forget to lift it. `null`, a hold that lasts until it is lifted, is refused there as a
/// wrong number of minutes is.
pub fn ending(minutes: Minutes) -> Result<Minutes, Refusal> {
    match minutes {
        Minutes::Said(Value::Null) => Err(Refusal::Minutes),
        minutes => Ok(minutes),
    }
}

/// How long a request waits for the desk to be idle when it asks for `seconds`: at most
/// [`MOST_WAIT`].
#[must_use]
pub fn wait(seconds: u64) -> Duration {
    Duration::from_secs(seconds.min(MOST_WAIT))
}

/// The hold `by` asks for at `now`, for `reason` and as long as `minutes` says.
pub fn asked(by: &str, reason: &str, minutes: &Minutes, now: u64) -> Result<Hold, Refusal> {
    let by = self::by(by)?;
    let reason = line(reason).ok_or(Refusal::ReasonEmpty)?;
    if reason.chars().count() > REASON_MAX {
        return Err(Refusal::ReasonTooLong);
    }
    Ok(Hold {
        by,
        reason,
        since_unix: now,
        until_unix: until(minutes, now)?,
    })
}

/// What came of putting a hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Put {
    /// A new one holds the queue.
    New,
    /// One who held it already asked again: for longer, or for another reason.
    Again,
}

/// Those who hold the queue, in the order they began to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Holds(Vec<Hold>);

impl Holds {
    /// Reads what [`Holds::json`] wrote.
    pub fn read(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }

    #[must_use]
    pub fn json(&self) -> String {
        serde_json::to_string(&self.0).unwrap_or_default()
    }

    #[must_use]
    pub fn all(&self) -> &[Hold] {
        &self.0
    }

    /// Whether anyone holds the queue.
    #[must_use]
    pub fn held(&self) -> bool {
        !self.0.is_empty()
    }

    /// Puts `hold` in: in the place of the one of the same name, whose beginning it keeps.
    pub fn put(&mut self, hold: Hold) -> Put {
        if let Some(one) = self.0.iter_mut().find(|one| one.by == hold.by) {
            *one = Hold {
                since_unix: one.since_unix,
                ..hold
            };
            Put::Again
        } else {
            self.0.push(hold);
            Put::New
        }
    }

    /// Lifts the hold of `by`, or with `None` every hold. Answers the holds that were lifted:
    /// none when nobody of that name held the queue.
    pub fn lift(&mut self, by: Option<&str>) -> Vec<Hold> {
        let (lifted, kept) = std::mem::take(&mut self.0)
            .into_iter()
            .partition(|one| by.is_none_or(|by| one.by == by));
        self.0 = kept;
        lifted
    }

    /// Takes out the holds that have run out at `now`, and answers them.
    pub fn run_out(&mut self, now: u64) -> Vec<Hold> {
        let (ended, kept) = std::mem::take(&mut self.0)
            .into_iter()
            .partition(|one| one.until_unix.is_some_and(|until| until <= now));
        self.0 = kept;
        ended
    }

    /// When the first of the holds runs out: `None` while none of them does by itself.
    #[must_use]
    pub fn next_end(&self) -> Option<u64> {
        self.0.iter().filter_map(|one| one.until_unix).min()
    }
}

/// Where the queue stands, as `/api/hold` answers it. It names no job: how many takes are
/// made and wait, of every label, and nothing of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Standing {
    pub held: bool,
    pub holds: Vec<Hold>,
    /// How many takes are being made: 0 or 1.
    pub making: usize,
    /// How many takes wait for their turn, or for the prompt of their job.
    pub queued: usize,
    /// Nothing is being made, and the desk has given back the GPU it borrowed.
    pub idle: bool,
}

impl Standing {
    /// Where the queue stands with `holds` and `jobs`, while the desk has a GPU to give back
    /// (`borrowed`) or not.
    #[must_use]
    pub fn of(holds: &Holds, jobs: &[Job], borrowed: bool) -> Self {
        let takes = || jobs.iter().flat_map(|job| job.takes.iter());
        let making = takes().filter(|take| Take::under_way(take)).count();
        Self {
            held: holds.held(),
            holds: holds.all().to_vec(),
            making,
            queued: takes().filter(|take| take.waits()).count(),
            idle: making == 0 && !borrowed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::Phase;
    use serde_json::json;

    const NOW: u64 = 1_800_000_000;

    fn hold(by: &str, until: Option<u64>) -> Hold {
        Hold {
            by: by.into(),
            reason: format!("{by} の仕事"),
            since_unix: NOW,
            until_unix: until,
        }
    }

    fn names(holds: &[Hold]) -> Vec<&str> {
        holds.iter().map(|one| one.by.as_str()).collect()
    }

    fn minutes(body: Value) -> Minutes {
        #[derive(Deserialize)]
        struct Asked {
            #[serde(default)]
            minutes: Minutes,
        }
        serde_json::from_value::<Asked>(body)
            .expect("a body")
            .minutes
    }

    #[test]
    fn minutes_left_out_are_thirty_null_is_until_lifted_and_a_number_is_so_many() {
        assert_eq!(until(&minutes(json!({})), NOW), Ok(Some(NOW + 30 * 60)));
        assert_eq!(until(&minutes(json!({"minutes": null})), NOW), Ok(None));
        assert_eq!(
            until(&minutes(json!({"minutes": 1})), NOW),
            Ok(Some(NOW + 60))
        );
        assert_eq!(
            until(&minutes(json!({"minutes": 240})), NOW),
            Ok(Some(NOW + 240 * 60))
        );
    }

    #[test]
    fn minutes_out_of_range_or_not_whole_are_refused() {
        for said in [
            json!(0),
            json!(241),
            json!(-1),
            json!(1.5),
            json!("30"),
            json!(true),
        ] {
            assert_eq!(
                until(&minutes(json!({ "minutes": said })), NOW),
                Err(Refusal::Minutes),
                "{said}"
            );
        }
    }

    #[test]
    fn where_a_hold_must_end_one_without_an_end_is_refused() {
        assert_eq!(ending(Minutes::Unsaid), Ok(Minutes::Unsaid), "30 minutes");
        let five = minutes(json!({"minutes": 5}));
        assert_eq!(ending(five.clone()), Ok(five));
        assert_eq!(
            ending(minutes(json!({"minutes": null}))),
            Err(Refusal::Minutes)
        );
    }

    #[test]
    fn a_wait_for_the_desk_to_be_idle_lasts_ten_minutes_at_most() {
        assert_eq!(wait(0), Duration::ZERO);
        assert_eq!(wait(MOST_WAIT), Duration::from_mins(10));
        assert_eq!(wait(601), Duration::from_mins(10));
        assert_eq!(wait(u64::MAX), Duration::from_mins(10));
    }

    #[test]
    fn a_hold_is_asked_for_by_a_name_and_for_a_reason() {
        let asked = asked(
            "  three-live\n",
            " 描画の\t書き出し ",
            &Minutes::Unsaid,
            NOW,
        );
        assert_eq!(
            asked,
            Ok(Hold {
                by: "three-live".into(),
                reason: "描画の 書き出し".into(),
                since_unix: NOW,
                until_unix: Some(NOW + 30 * 60),
            }),
            "kept on one line, without the space around"
        );
        let none = Minutes::Unsaid;
        assert_eq!(super::asked(" ", "描画", &none, NOW), Err(Refusal::ByEmpty));
        assert_eq!(
            super::asked("a", "\n", &none, NOW),
            Err(Refusal::ReasonEmpty)
        );
        let long = "x".repeat(BY_MAX + 1);
        assert_eq!(
            super::asked(&long, "描画", &none, NOW),
            Err(Refusal::ByTooLong)
        );
        let long = "字".repeat(REASON_MAX + 1);
        assert_eq!(
            super::asked("a", &long, &none, NOW),
            Err(Refusal::ReasonTooLong)
        );
        let longest = "字".repeat(REASON_MAX);
        assert!(
            super::asked("a", &longest, &none, NOW).is_ok(),
            "as long as it may be"
        );
        let wrong = minutes(json!({"minutes": 0}));
        assert_eq!(super::asked("a", "b", &wrong, NOW), Err(Refusal::Minutes));
    }

    #[test]
    fn a_hold_of_the_same_name_takes_the_place_of_the_one_before_and_keeps_its_beginning() {
        let mut holds = Holds::default();
        assert_eq!(holds.put(hold("a", Some(NOW + 60))), Put::New);
        assert_eq!(holds.put(hold("b", None)), Put::New);
        let again = Hold {
            reason: "もう少し".into(),
            since_unix: NOW + 50,
            ..hold("a", Some(NOW + 3600))
        };
        assert_eq!(holds.put(again), Put::Again);
        assert_eq!(names(holds.all()), ["a", "b"], "in the order they began");
        assert_eq!(
            holds.all()[0],
            Hold {
                by: "a".into(),
                reason: "もう少し".into(),
                since_unix: NOW,
                until_unix: Some(NOW + 3600),
            }
        );
    }

    #[test]
    fn a_hold_is_lifted_by_its_name_and_every_hold_without_one() {
        let mut holds = Holds::default();
        holds.put(hold("a", None));
        holds.put(hold("b", Some(NOW + 60)));
        assert!(holds.lift(Some("nobody")).is_empty(), "nothing to lift");
        assert_eq!(names(&holds.lift(Some("a"))), ["a"]);
        assert!(holds.held(), "b holds it still");
        holds.put(hold("c", None));
        assert_eq!(names(&holds.lift(None)), ["b", "c"]);
        assert!(!holds.held());
    }

    #[test]
    fn holds_run_out_at_their_time_and_the_next_end_is_the_first_of_them() {
        let mut holds = Holds::default();
        assert_eq!(holds.next_end(), None);
        holds.put(hold("late", Some(NOW + 120)));
        holds.put(hold("forever", None));
        holds.put(hold("soon", Some(NOW + 60)));
        assert_eq!(holds.next_end(), Some(NOW + 60));
        assert!(holds.run_out(NOW + 59).is_empty());
        assert_eq!(names(&holds.run_out(NOW + 60)), ["soon"]);
        assert_eq!(holds.next_end(), Some(NOW + 120));
        assert_eq!(names(&holds.run_out(NOW + 10_000)), ["late"]);
        assert_eq!(holds.next_end(), None, "one lasts until it is lifted");
        assert_eq!(names(holds.all()), ["forever"]);
    }

    #[test]
    fn holds_are_read_as_they_were_kept() {
        let mut holds = Holds::default();
        holds.put(hold("a", Some(NOW + 60)));
        holds.put(hold("b", None));
        assert_eq!(Holds::read(&holds.json()), Ok(holds));
        assert_eq!(Holds::read("[]"), Ok(Holds::default()));
        assert!(Holds::read("{").is_err());
    }

    fn job(phases: &[Phase]) -> Job {
        crate::job::with_takes("20261127-010000-ab12", 100, phases)
    }

    #[test]
    fn the_queue_stands_by_what_is_made_what_waits_and_the_gpu_of_the_desk() {
        let jobs = [
            job(&[Phase::Done, Phase::Generating]),
            job(&[Phase::Queued, Phase::Writing, Phase::Failed]),
            job(&[Phase::Cancelled]),
        ];
        let mut holds = Holds::default();
        holds.put(hold("a", None));
        let standing = Standing::of(&holds, &jobs, false);
        assert_eq!(
            standing,
            Standing {
                held: true,
                holds: holds.all().to_vec(),
                making: 1,
                queued: 2,
                idle: false,
            }
        );
        let made = [job(&[Phase::Done]), job(&[Phase::Queued])];
        let idle = Standing::of(&Holds::default(), &made, false);
        assert_eq!(
            (idle.held, idle.making, idle.queued, idle.idle),
            (false, 0, 1, true)
        );
        assert!(
            !Standing::of(&holds, &made, true).idle,
            "not before the GPU it borrowed is given back"
        );
        let waiting = [job(&[Phase::Waiting])];
        assert_eq!(
            Standing::of(&holds, &waiting, false).making,
            1,
            "waiting for the GPU"
        );
    }

    #[test]
    fn the_standing_names_no_job() {
        let jobs = [job(&[Phase::Generating, Phase::Queued])];
        let mut holds = Holds::default();
        holds.put(hold("a", Some(NOW + 60)));
        let answer = serde_json::to_value(Standing::of(&holds, &jobs, true)).expect("json");
        let keys: Vec<&String> = answer.as_object().expect("an object").keys().collect();
        assert_eq!(keys, ["held", "holds", "idle", "making", "queued"]);
        let hold: Vec<&String> = answer["holds"][0]
            .as_object()
            .expect("a hold")
            .keys()
            .collect();
        assert_eq!(hold, ["by", "reason", "since_unix", "until_unix"]);
    }
}
