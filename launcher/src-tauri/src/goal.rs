//! Battery goal: "last another 3 hours". While a game runs on battery, the launcher compares the measured draw with
//! what the goal allows and moves the watt limit; at the lowest limit it lowers the FPS limit. Until switched off or over.
use crate::msi::{PL1_MAX, PL1_MIN};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const HOURS: [u32; 5] = [0, 2, 3, 4, 5];
/// FPS limits to fall back to, highest first.
const FPS: [u32; 4] = [60, 45, 40, 30];

/// Chosen hours and the moment they are over.
static GOAL: Mutex<Option<(u32, Instant)>> = Mutex::new(None);

pub fn set(hours: u32) {
    *GOAL.lock().unwrap_or_else(|e| e.into_inner()) = (hours > 0).then(|| (hours, Instant::now() + Duration::from_secs(hours as u64 * 3600)));
}

/// Chosen hours, 0 = off.
pub fn hours() -> u32 {
    GOAL.lock().unwrap_or_else(|e| e.into_inner()).filter(|(_, end)| *end > Instant::now()).map_or(0, |(h, _)| h)
}

/// Hours still to go; None = no goal.
pub fn remaining() -> Option<f32> {
    let (_, end) = (*GOAL.lock().unwrap_or_else(|e| e.into_inner()))?;
    let left = end.checked_duration_since(Instant::now())?;
    Some(left.as_secs_f32() / 3600.0)
}

/// Next watt limit from the energy left (Wh), the hours to go and the measured draw of the whole device.
pub fn next_watts(w: u32, left_wh: f32, hours: f32, draw: f32) -> u32 {
    let spare = left_wh / hours.max(0.1) - draw;
    // Down fast, up slowly: the draw jumps around, and too much now is missing later.
    let step = if spare < -0.5 { (spare * 0.8).max(-4.0).round() as i32 } else if spare > 1.5 { 1 } else { 0 };
    (w as i32 + step).clamp(PL1_MIN as i32, PL1_MAX as i32) as u32
}

/// Next lower FPS limit when the lowest watt limit still draws too much.
pub fn lower_fps(current: u32) -> Option<u32> {
    FPS.into_iter().find(|f| current == 0 || *f < current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steers_towards_the_allowed_draw() {
        assert_eq!(next_watts(17, 60.0, 3.0, 25.0), 13, "20 W allowed, 25 W drawn");
        assert_eq!(next_watts(17, 60.0, 3.0, 20.3), 17, "close enough");
        assert_eq!(next_watts(12, 60.0, 3.0, 15.0), 13, "up one at a time");
        assert_eq!(next_watts(9, 10.0, 3.0, 20.0), PL1_MIN);
        assert_eq!(next_watts(30, 80.0, 1.0, 20.0), PL1_MAX);
    }

    #[test]
    fn fps_steps_down() {
        assert_eq!((lower_fps(0), lower_fps(60), lower_fps(30)), (Some(60), Some(45), None));
    }

    #[test]
    fn goal_on_and_off() {
        set(3);
        assert_eq!(hours(), 3);
        assert!(remaining().is_some_and(|h| h > 2.9 && h <= 3.0));
        set(0);
        assert_eq!((hours(), remaining()), (0, None));
    }
}
