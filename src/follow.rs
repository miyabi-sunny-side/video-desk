//! Following a prompt the desk queued in ComfyUI: what to do about it, by what ComfyUI says
//! of it and what lies in its output directory. The same for a job the desk has just queued
//! and for one it finds queued when it starts: ComfyUI goes on while the desk is stopped.
//! And whether ComfyUI still moves on with it ([`Moving`]).
use crate::{comfy::Progress, job};
use std::time::{Duration, Instant};

/// What ComfyUI showed at one look while it makes a take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    /// The newest line of its log: it changes with every line it writes, and with every step
    /// of a progress bar.
    Log(String),
    /// It answered, but showed no log to go by.
    NoLog,
    /// It gave no answer.
    Nothing,
}

/// Why a take is taken for stuck in ComfyUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stall {
    /// ComfyUI gave no answer.
    Silent,
    /// ComfyUI answered, but its log did not move.
    Unmoved,
}

/// Since when ComfyUI has not moved on while it makes a take: what its log showed last, and
/// when that changed.
#[derive(Debug, Clone)]
pub struct Moving {
    mark: Option<String>,
    since: Instant,
}

impl Moving {
    /// A take that was sent at `now`.
    #[must_use]
    pub fn new(now: Instant) -> Self {
        Self {
            mark: None,
            since: now,
        }
    }

    /// Counts anew from `now`: the take was sent again, or ComfyUI was started anew.
    pub fn begin(&mut self, now: Instant) {
        *self = Self::new(now);
    }

    /// Puts down what ComfyUI showed at `now`, and answers why the take is stuck once nothing
    /// moved for `stall` (zero: it is never taken for stuck). A log that changed is a move; no
    /// answer is none. An answer without a log tells nothing, and is not held against the take.
    pub fn look(&mut self, shown: Shown, now: Instant, stall: Duration) -> Option<Stall> {
        let why = match shown {
            Shown::Log(mark) if self.mark.as_ref() != Some(&mark) => {
                self.mark = Some(mark);
                self.since = now;
                return None;
            }
            Shown::Log(_) => Stall::Unmoved,
            Shown::NoLog => {
                self.since = now;
                return None;
            }
            Shown::Nothing => Stall::Silent,
        };
        (!stall.is_zero() && now.saturating_duration_since(self.since) >= stall).then_some(why)
    }
}

/// What the desk does about a prompt it queued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// Take in what was made: a file relative to ComfyUI's output directory.
    Take(String),
    /// The job fails, for this reason.
    Fail(String),
    /// Look again later.
    Wait,
    /// Queue the same graph again, under the same id.
    Resend,
}

/// How many looks in a row ComfyUI has to know nothing of a prompt before it is taken for
/// lost: a prompt that was being queued at the first look is in the queue by the next.
pub const LOOKS: u32 = 3;

/// What to do, from what ComfyUI says of the prompt (`told`, with the queue looked at when
/// the history does not hold it), `unknown` looks in a row of which it knew nothing, this
/// one among them, a file ComfyUI saved for the job and finished (`saved`), and whether the
/// graph was sent again already (`resent`).
#[must_use]
pub fn next(told: &Progress, unknown: u32, saved: Option<&str>, resent: bool) -> Next {
    match told {
        Progress::Done(files) => files.iter().find(|file| job::owns(file)).map_or_else(
            || Next::Fail("ComfyUI finished without saving what it made".into()),
            |file| Next::Take(file.clone()),
        ),
        Progress::Failed(message) => Next::Fail(message.clone()),
        Progress::Working => Next::Wait,
        Progress::Unknown => match saved {
            Some(file) => Next::Take(file.to_owned()),
            None if unknown < LOOKS => Next::Wait,
            None if !resent => Next::Resend,
            None => Next::Fail("ComfyUI lost the job, also after it was queued again".into()),
        },
    }
}

/// Whether `bytes` are a whole file of the kind its `name` says: a file that ComfyUI was
/// writing when it stopped is not one.
#[must_use]
pub fn whole(name: &str, bytes: &[u8]) -> bool {
    match name.rsplit_once('.').map(|(_, ext)| ext) {
        Some("mp4") => whole_mp4(bytes),
        Some("png") => {
            const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
            const END: &[u8] = b"\0\0\0\0IEND\xae\x42\x60\x82";
            bytes.len() >= SIGNATURE.len() + END.len()
                && bytes.starts_with(SIGNATURE)
                && bytes.ends_with(END)
        }
        _ => false,
    }
}

/// Whether the boxes of an MP4 follow one another to its very end and one of them is its
/// index (`moov`), which a writer that stops in the middle has not written, or not whole.
fn whole_mp4(bytes: &[u8]) -> bool {
    let word = |at: usize| -> Option<u64> {
        let four: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(u64::from(u32::from_be_bytes(four)))
    };
    let long = |at: usize| -> Option<u64> {
        let eight: [u8; 8] = bytes.get(at..at + 8)?.try_into().ok()?;
        Some(u64::from_be_bytes(eight))
    };
    let end = bytes.len() as u64;
    let mut at = 0_u64;
    let mut index = false;
    while at < end {
        let Ok(here) = usize::try_from(at) else {
            return false;
        };
        let (Some(size), Some(kind)) = (word(here), bytes.get(here + 4..here + 8)) else {
            return false;
        };
        let (size, head) = match size {
            0 => (end - at, 8),
            1 => match long(here + 8) {
                Some(size) => (size, 16),
                None => return false,
            },
            size => (size, 8),
        };
        if size < head {
            return false;
        }
        index |= kind == b"moov";
        at = match at.checked_add(size) {
            Some(next) => next,
            None => return false,
        };
    }
    at == end && index
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOST: &str = "ComfyUI lost the job, also after it was queued again";

    #[test]
    fn a_prompt_comfyui_has_made_is_taken_in_or_failed() {
        let made = Progress::Done(vec!["flat.png".into(), ".video-desk/j1_00001_.mp4".into()]);
        assert_eq!(
            next(&made, 0, None, false),
            Next::Take(".video-desk/j1_00001_.mp4".into()),
            "the desk's own file"
        );
        assert_eq!(
            next(&Progress::Done(vec!["flat.png".into()]), 0, None, false),
            Next::Fail("ComfyUI finished without saving what it made".into())
        );
        assert_eq!(
            next(
                &Progress::Failed("SamplerCustomAdvanced: CUDA out of memory".into()),
                0,
                None,
                true
            ),
            Next::Fail("SamplerCustomAdvanced: CUDA out of memory".into())
        );
    }

    #[test]
    fn a_prompt_comfyui_is_making_or_has_queued_is_waited_for_and_never_sent_again() {
        for resent in [false, true] {
            assert_eq!(next(&Progress::Working, 0, None, resent), Next::Wait);
        }
    }

    #[test]
    fn a_prompt_comfyui_has_forgotten_is_queued_again_once() {
        for unknown in 1..LOOKS {
            assert_eq!(
                next(&Progress::Unknown, unknown, None, false),
                Next::Wait,
                "it may be on its way into the queue: {unknown}"
            );
        }
        assert_eq!(next(&Progress::Unknown, LOOKS, None, false), Next::Resend);
        assert_eq!(
            next(&Progress::Unknown, LOOKS, None, true),
            Next::Fail(LOST.into()),
            "not a third time"
        );
    }

    #[test]
    fn what_comfyui_saved_before_it_forgot_the_prompt_is_taken_in_at_once() {
        let saved = Some(".video-desk/j1_00001_.mp4");
        for resent in [false, true] {
            assert_eq!(
                next(&Progress::Unknown, 1, saved, resent),
                Next::Take(".video-desk/j1_00001_.mp4".into())
            );
        }
    }

    /// An MP4 of boxes of these kinds, each with a body of `size` bytes.
    fn mp4(boxes: &[(&[u8; 4], usize)]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for (kind, size) in boxes {
            let length = u32::try_from(8 + size).expect("small");
            bytes.extend(length.to_be_bytes());
            bytes.extend(*kind);
            bytes.extend(std::iter::repeat_n(7_u8, *size));
        }
        bytes
    }

    #[test]
    fn a_video_is_whole_when_its_boxes_reach_its_end_and_its_index_is_there() {
        let whole_video = mp4(&[(b"ftyp", 16), (b"mdat", 400), (b"moov", 120)]);
        assert!(whole("j1_00001_.mp4", &whole_video));
        let index_first = mp4(&[(b"ftyp", 16), (b"moov", 120), (b"mdat", 400)]);
        assert!(whole("j1_00001_.mp4", &index_first));
        let cut = &whole_video[..whole_video.len() - 10];
        assert!(!whole("j1_00001_.mp4", cut), "cut off in its index");
        let no_index = mp4(&[(b"ftyp", 16), (b"mdat", 400)]);
        assert!(
            !whole("j1_00001_.mp4", &no_index),
            "the index is written last"
        );
        assert!(!whole("j1_00001_.mp4", b""), "empty");
        assert!(
            !whole("j1_00001_.mp4", &[0, 0, 0, 4, b'f']),
            "a box too short"
        );
    }

    #[test]
    fn a_video_with_a_large_box_is_read_by_its_long_size() {
        let mut large = mp4(&[(b"ftyp", 16), (b"moov", 120)]);
        // a box whose size is in the 8 bytes after its kind: 1 in place of the size
        let body = 300_usize;
        large.extend(1_u32.to_be_bytes());
        large.extend(b"mdat");
        large.extend(u64::try_from(16 + body).expect("small").to_be_bytes());
        large.extend(std::iter::repeat_n(7_u8, body));
        assert!(whole("j1_00001_.mp4", &large));
        assert!(!whole("j1_00001_.mp4", &large[..large.len() - 1]));
        // size 0: the box reaches to the end of the file
        let mut open_ended = mp4(&[(b"ftyp", 16), (b"moov", 120)]);
        open_ended.extend(0_u32.to_be_bytes());
        open_ended.extend(b"mdat");
        open_ended.extend([7_u8; 50]);
        assert!(whole("j1_00001_.mp4", &open_ended));
    }

    #[test]
    fn a_still_is_whole_when_its_last_chunk_is_there() {
        let end = [0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82];
        let mut picture = b"\x89PNG\r\n\x1a\n".to_vec();
        picture.extend([1_u8; 40]);
        assert!(!whole("j1_00001_.png", &picture), "cut off");
        picture.extend(end);
        assert!(whole("j1_00001_.png", &picture));
        assert!(!whole("j1_00001_.png", &end), "no picture before it");
    }

    const STALL: Duration = Duration::from_mins(15);

    fn log(line: &str) -> Shown {
        Shown::Log(line.to_owned())
    }

    #[test]
    fn a_take_whose_log_keeps_moving_is_never_stuck_however_long_it_takes() {
        let sent = Instant::now();
        let mut moving = Moving::new(sent);
        for minute in 1..=60_u64 {
            let at = sent + Duration::from_secs(60 * minute);
            assert_eq!(
                moving.look(log(&format!("step {minute}")), at, STALL),
                None,
                "minute {minute}"
            );
        }
    }

    #[test]
    fn a_take_whose_log_stands_still_is_stuck_once_the_stall_is_over() {
        let sent = Instant::now();
        let mut moving = Moving::new(sent);
        assert_eq!(moving.look(log("loading"), sent, STALL), None);
        let almost = sent + Duration::from_secs(899);
        assert_eq!(moving.look(log("loading"), almost, STALL), None);
        assert_eq!(
            moving.look(log("loading"), sent + STALL, STALL),
            Some(Stall::Unmoved)
        );
        // a line it writes at last starts the count anew
        let later = sent + STALL + Duration::from_secs(5);
        assert_eq!(moving.look(log("sampling"), later, STALL), None);
        assert_eq!(moving.look(log("sampling"), later + STALL / 2, STALL), None);
    }

    #[test]
    fn no_answer_is_no_move() {
        let sent = Instant::now();
        let mut moving = Moving::new(sent);
        assert_eq!(moving.look(log("step 3"), sent, STALL), None);
        let half = sent + STALL / 2;
        assert_eq!(moving.look(Shown::Nothing, half, STALL), None);
        assert_eq!(
            moving.look(Shown::Nothing, sent + STALL, STALL),
            Some(Stall::Silent)
        );
        // the same line once it answers again: it did not move meanwhile
        assert_eq!(
            moving.look(log("step 3"), sent + STALL, STALL),
            Some(Stall::Unmoved)
        );
    }

    #[test]
    fn a_comfyui_that_shows_no_log_is_never_taken_for_stuck() {
        let sent = Instant::now();
        let mut moving = Moving::new(sent);
        for hour in 1..=5_u64 {
            let at = sent + Duration::from_hours(hour);
            assert_eq!(moving.look(Shown::NoLog, at, STALL), None, "hour {hour}");
        }
        // it counts from the last answer it gave without a log
        let at = sent + Duration::from_hours(5) + STALL;
        assert_eq!(moving.look(Shown::Nothing, at, STALL), Some(Stall::Silent));
    }

    #[test]
    fn no_stall_never_takes_a_take_for_stuck() {
        let sent = Instant::now();
        let mut moving = Moving::new(sent);
        let day = sent + Duration::from_hours(24);
        assert_eq!(moving.look(log("x"), sent, Duration::ZERO), None);
        assert_eq!(moving.look(log("x"), day, Duration::ZERO), None);
        assert_eq!(moving.look(Shown::Nothing, day, Duration::ZERO), None);
    }

    #[test]
    fn a_take_sent_again_is_counted_from_then() {
        let sent = Instant::now();
        let mut moving = Moving::new(sent);
        assert_eq!(moving.look(log("x"), sent, STALL), None);
        let again = sent + STALL;
        moving.begin(again);
        assert_eq!(moving.look(log("x"), again, STALL), None, "its first look");
        assert_eq!(moving.look(log("x"), again + STALL / 2, STALL), None);
        assert_eq!(
            moving.look(log("x"), again + STALL, STALL),
            Some(Stall::Unmoved)
        );
    }

    #[test]
    fn a_file_of_another_kind_is_not_taken_for_what_was_made() {
        let video = mp4(&[(b"ftyp", 16), (b"moov", 120), (b"mdat", 400)]);
        assert!(!whole("j1_00001_.webm", &video));
        assert!(!whole("j1_00001_", &video));
    }
}
