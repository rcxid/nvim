//! Pure-Rust acceleration state machine and step curves for `accel_jk` (zero `mlua`).

use std::time::{Duration, Instant};

/// Vertical motion direction tracked for repeat acceleration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccelDirection {
    Down,
    Up,
}

impl AccelDirection {
    pub const fn motion_key(self) -> &'static str {
        match self {
            Self::Down => "gj",
            Self::Up => "gk",
        }
    }

    pub const fn raw_key(self) -> &'static str {
        match self {
            Self::Down => "j",
            Self::Up => "k",
        }
    }
}

/// Named ease-out step ramp-up curves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AccelCurve {
    Gentle,
    #[default]
    Smooth,
    Fast,
}

const GENTLE_STEPS: &[i64] = &[1, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 4];
const SMOOTH_STEPS: &[i64] = &[1, 1, 1, 1, 2, 2, 3, 3, 4, 4, 5];
const FAST_STEPS: &[i64] = &[1, 1, 2, 2, 3, 4, 5, 6];

impl AccelCurve {
    pub fn from_name(name: &str) -> Self {
        match name {
            "gentle" => Self::Gentle,
            "fast" => Self::Fast,
            _ => Self::Smooth,
        }
    }

    pub const fn steps(self) -> &'static [i64] {
        match self {
            Self::Gentle => GENTLE_STEPS,
            Self::Smooth => SMOOTH_STEPS,
            Self::Fast => FAST_STEPS,
        }
    }

    /// Compute the line step for a 0-based repeat `streak`, capped at `max_step`.
    pub fn step_for(self, streak: usize, max_step: i64) -> i64 {
        let table = self.steps();
        let raw = table
            .get(streak)
            .copied()
            .or_else(|| table.last().copied())
            .unwrap_or(1);
        let cap = max_step.max(1);
        raw.clamp(1, cap)
    }
}

/// Tracks repeat timing and direction to produce smooth, capped vertical steps.
#[derive(Debug, Default)]
pub struct AccelTracker {
    last_dir: Option<AccelDirection>,
    last_time: Option<Instant>,
    streak: usize,
}

impl AccelTracker {
    pub fn reset(&mut self) {
        self.last_dir = None;
        self.last_time = None;
        self.streak = 0;
    }

    /// Record a press at `now` and return the resulting line step (always `>= 1`).
    pub fn next_step(
        &mut self,
        dir: AccelDirection,
        now: Instant,
        reset_after: Duration,
        curve: AccelCurve,
        max_step: i64,
    ) -> i64 {
        let continues = self.last_dir == Some(dir)
            && self
                .last_time
                .is_some_and(|prev| now.saturating_duration_since(prev) <= reset_after);

        if continues {
            self.streak = self.streak.saturating_add(1);
        } else {
            self.streak = 0;
        }
        self.last_dir = Some(dir);
        self.last_time = Some(now);

        curve.step_for(self.streak, max_step)
    }
}

/// Format the expression-mapping result for a given `direction` and computed `step`.
pub fn format_motion_expr(dir: AccelDirection, step: i64) -> String {
    if step <= 1 {
        dir.motion_key().to_string()
    } else {
        format!("{step}{}", dir.motion_key())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smooth_curve_has_dead_zone_ramps_up_and_caps() {
        let curve = AccelCurve::Smooth;
        let steps: Vec<i64> = (0..15).map(|i| curve.step_for(i, 5)).collect();
        assert_eq!(steps, vec![1, 1, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 5, 5, 5]);
        // Lower cap overrides curve tail.
        assert_eq!(curve.step_for(12, 3), 3);
    }

    #[test]
    fn tracker_resets_on_direction_change_and_timeout() {
        let mut tracker = AccelTracker::default();
        let t0 = Instant::now();
        let win = Duration::from_millis(150);

        // Hold Down past dead zone.
        for i in 0..5 {
            let _ = tracker.next_step(
                AccelDirection::Down,
                t0 + Duration::from_millis(i * 40),
                win,
                AccelCurve::Smooth,
                5,
            );
        }
        let fast = tracker.next_step(
            AccelDirection::Down,
            t0 + Duration::from_millis(200),
            win,
            AccelCurve::Smooth,
            5,
        );
        assert_eq!(fast, 2);

        // Switching direction immediately resets to 1.
        let switched = tracker.next_step(
            AccelDirection::Up,
            t0 + Duration::from_millis(230),
            win,
            AccelCurve::Smooth,
            5,
        );
        assert_eq!(switched, 1);

        // Exceeding reset window resets to 1.
        let after_pause = tracker.next_step(
            AccelDirection::Up,
            t0 + Duration::from_millis(500),
            win,
            AccelCurve::Smooth,
            5,
        );
        assert_eq!(after_pause, 1);
    }

    #[test]
    fn format_motion_expr_omits_count_for_single_line() {
        assert_eq!(format_motion_expr(AccelDirection::Down, 1), "gj");
        assert_eq!(format_motion_expr(AccelDirection::Up, 4), "4gk");
    }
}
