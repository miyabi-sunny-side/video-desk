//! The order of the jobs under a label: the order the page lists them in, and the order an
//! export joins their videos in.
//!
//! Every job carries its place under its label ([`Job::place`]), in the record that is kept
//! with its files: the order of an R18 label lies in the zone with its jobs. Nothing here
//! touches a file.
use crate::job::Job;
use std::collections::HashSet;

/// The jobs under `label`, first to last: by their places, and where two places are the same
/// in the order of `jobs`, which is oldest first as the desk keeps them. Jobs from before
/// there were places all have 0, so they stay in the order they were ordered in.
#[must_use]
pub fn arranged<'a>(jobs: &'a [Job], label: &str) -> Vec<&'a Job> {
    let mut under: Vec<&Job> = jobs.iter().filter(|job| job.label == label).collect();
    // a stable sort: jobs with one place keep the order they came in
    under.sort_by_key(|job| job.place);
    under
}

/// The place of a job that comes under `label`, newly ordered or put there from another
/// label: after every job that is under it.
#[must_use]
pub fn entering(jobs: &[Job], label: &str) -> u64 {
    jobs.iter()
        .filter(|job| job.label == label)
        .map(|job| job.place)
        .max()
        .unwrap_or(0)
        .saturating_add(1)
}

/// The order a label gets when `asked` is asked for while it holds `current`, both lists of
/// job ids. An id that is not under the label (the job is gone, or never was) is passed
/// over, and so is an id named a second time. The jobs `asked` does not name, which came
/// under the label after the list was read, follow in the order they have.
#[must_use]
pub fn settled(current: &[&str], asked: &[String]) -> Vec<String> {
    let mut left: HashSet<&str> = current.iter().copied().collect();
    let named = asked.iter().map(String::as_str);
    named
        .chain(current.iter().copied())
        .filter(|id| left.remove(id))
        .map(str::to_owned)
        .collect()
}

/// The place each job of an order is given: 1 for the first.
pub fn places(order: &[String]) -> impl Iterator<Item = (&str, u64)> {
    order.iter().map(String::as_str).zip(1..)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::{Phase, sample};

    fn job(id: &str, label: &str, place: u64) -> Job {
        let mut job = sample(id, Phase::Done);
        job.label = label.into();
        job.place = place;
        job
    }

    fn ids(jobs: &[&Job]) -> Vec<String> {
        jobs.iter().map(|job| job.id.clone()).collect()
    }

    fn list(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn jobs_without_places_stay_in_the_order_they_were_ordered_in() {
        let jobs = [
            job("a", "study", 0),
            job("x", "other", 0),
            job("b", "study", 0),
            job("c", "study", 0),
        ];
        assert_eq!(ids(&arranged(&jobs, "study")), ["a", "b", "c"]);
        assert_eq!(ids(&arranged(&jobs, "other")), ["x"]);
        assert!(arranged(&jobs, "nowhere").is_empty(), "no such label");
    }

    #[test]
    fn the_places_decide_the_order_and_the_age_where_they_are_the_same() {
        let jobs = [
            job("a", "study", 3),
            job("b", "study", 1),
            job("x", "other", 2),
            job("c", "study", 2),
            job("d", "study", 2),
            job("old", "study", 0),
        ];
        assert_eq!(
            ids(&arranged(&jobs, "study")),
            ["old", "b", "c", "d", "a"],
            "a job without a place comes before the placed ones; c was ordered before d"
        );
    }

    #[test]
    fn a_job_enters_a_label_after_every_job_under_it() {
        let jobs = [
            job("a", "study", 0),
            job("b", "study", 0),
            job("x", "other", 7),
        ];
        assert_eq!(entering(&jobs, "study"), 1, "after jobs without places");
        assert_eq!(entering(&jobs, "other"), 8);
        assert_eq!(entering(&jobs, "empty"), 1);
        let mut jobs = jobs.to_vec();
        jobs.push(job("c", "study", entering(&jobs, "study")));
        jobs.push(job("d", "study", entering(&jobs, "study")));
        assert_eq!(ids(&arranged(&jobs, "study")), ["a", "b", "c", "d"]);
        // the first of a label that was put in order comes out and is put back: it is last
        let jobs = [
            job("a", "study", 1),
            job("b", "study", 2),
            job("c", "study", 5),
        ];
        assert_eq!(entering(&jobs, "study"), 6, "places need not be dense");
        assert_eq!(
            entering(&[job("a", "study", u64::MAX)], "study"),
            u64::MAX,
            "beside the largest place a record written by hand can hold, not wrapped around to the front"
        );
    }

    #[test]
    fn an_order_that_names_every_job_is_taken_as_it_is() {
        assert_eq!(
            settled(&["a", "b", "c"], &list(&["c", "a", "b"])),
            ["c", "a", "b"]
        );
        assert_eq!(settled(&["a"], &list(&["a"])), ["a"]);
        assert!(settled(&[], &[]).is_empty(), "an empty label");
    }

    #[test]
    fn jobs_that_are_gone_or_unknown_are_passed_over() {
        assert_eq!(
            settled(&["a", "c"], &list(&["c", "b", "a", "../x", ""])),
            ["c", "a"],
            "b was deleted after the list was read"
        );
    }

    #[test]
    fn jobs_the_order_does_not_name_follow_in_the_order_they_have() {
        assert_eq!(
            settled(&["a", "b", "c", "d", "e"], &list(&["c", "a"])),
            ["c", "a", "b", "d", "e"],
            "d and e came after the list was read, b was left out"
        );
        assert_eq!(settled(&["a", "b"], &[]), ["a", "b"], "nothing asked");
    }

    #[test]
    fn a_job_named_twice_keeps_its_first_place() {
        assert_eq!(
            settled(&["a", "b", "c"], &list(&["b", "a", "b", "c", "a"])),
            ["b", "a", "c"]
        );
    }

    #[test]
    fn the_places_of_an_order_count_from_one() {
        let order = list(&["c", "a", "b"]);
        let given: Vec<(&str, u64)> = places(&order).collect();
        assert_eq!(given, [("c", 1), ("a", 2), ("b", 3)]);
        // what is given is what is read back
        let jobs: Vec<Job> = [("a", 0), ("b", 0), ("c", 0)]
            .iter()
            .map(|(id, _)| {
                let place = given.iter().find(|(given, _)| given == id).map(|g| g.1);
                job(id, "study", place.unwrap_or(0))
            })
            .collect();
        assert_eq!(ids(&arranged(&jobs, "study")), ["c", "a", "b"]);
    }
}
