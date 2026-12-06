//! Standby detection: a thread sleeps in short steps and compares the wall clock. When far more time passed than
//! it slept, the device was suspended; `on_wake` then re-applies what standby may have reset (lib.rs).
use std::time::{Duration, SystemTime};

const STEP: Duration = Duration::from_secs(5);
/// Extra time beyond STEP that counts as a standby (a busy system can delay the thread by a few seconds).
const SLACK: Duration = Duration::from_secs(20);

/// True when `elapsed` (wall clock) is clearly longer than the `slept` step.
pub fn woke(slept: Duration, elapsed: Duration) -> bool {
    elapsed > slept + SLACK
}

pub fn spawn(on_wake: impl Fn(Duration) + Send + 'static) {
    std::thread::spawn(move || loop {
        let before = SystemTime::now();
        std::thread::sleep(STEP);
        // A clock set backwards gives an error here: that is not a wake-up.
        if let Ok(elapsed) = before.elapsed() {
            if woke(STEP, elapsed) {
                on_wake(elapsed);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_long_gap_is_a_wake_up() {
        let s = Duration::from_secs;
        assert!(!woke(s(5), s(5)));
        assert!(!woke(s(5), s(12)), "a busy system");
        assert!(woke(s(5), s(60)));
        assert!(woke(s(5), s(3600)));
    }
}
