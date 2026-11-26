//! How fast the desk looks again at what it waits for. It runs at tempo 1 unless
//! `DESK_TEMPO` names another: the tests start it at a higher one, so that the waits between
//! two looks (at ComfyUI, the GPU, the depot) take so many times less. How long anything may
//! take before it is given up is not changed.
use std::{sync::OnceLock, time::Duration};

const INVALID_TEMPO: &str = "DESK_TEMPO must be a whole number from 1";

static TEMPO: OnceLock<u32> = OnceLock::new();

/// Sets how many times shorter the waits between two looks are. It holds from the first call.
pub fn set(tempo: u32) {
    let _ = TEMPO.set(tempo.max(1));
}

/// What is left of `full` at the tempo the desk runs at.
#[must_use]
pub fn of(full: Duration) -> Duration {
    at(full, TEMPO.get().copied().unwrap_or(1))
}

/// Waits `full`, or the part of it the tempo leaves.
pub async fn wait(full: Duration) {
    tokio::time::sleep(of(full)).await;
}

/// What is left of `full` at `tempo`.
fn at(full: Duration, tempo: u32) -> Duration {
    full / tempo.max(1)
}

/// The tempo `DESK_TEMPO` names: 1 when it is not set.
pub fn parse(value: Option<&str>) -> Result<u32, &'static str> {
    let Some(value) = value else {
        return Ok(1);
    };
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(INVALID_TEMPO);
    }
    value
        .parse::<u32>()
        .ok()
        .filter(|tempo| *tempo > 0)
        .ok_or(INVALID_TEMPO)
}

#[cfg(test)]
mod tests {
    use super::{at, parse};
    use std::time::Duration;

    #[test]
    fn a_tempo_divides_the_wait() {
        assert_eq!(at(Duration::from_secs(1), 10), Duration::from_millis(100));
        assert_eq!(
            at(Duration::from_millis(500), 10),
            Duration::from_millis(50)
        );
        assert_eq!(at(Duration::from_secs(3), 1), Duration::from_secs(3));
    }

    #[test]
    fn no_tempo_makes_a_wait_longer() {
        assert_eq!(at(Duration::from_secs(2), 0), Duration::from_secs(2));
    }

    #[test]
    fn an_absent_tempo_is_one() {
        assert_eq!(parse(None), Ok(1));
    }

    #[test]
    fn whole_numbers_from_one_are_tempos() {
        for (value, tempo) in [("1", 1), ("10", 10), ("010", 10)] {
            assert_eq!(parse(Some(value)), Ok(tempo));
        }
    }

    #[test]
    fn anything_else_is_refused() {
        for value in ["", "0", "-1", "1.5", " 10", "ten", "99999999999"] {
            assert!(parse(Some(value)).is_err(), "{value:?}");
        }
    }
}
