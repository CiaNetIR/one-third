use flight_model::FIXED_TIMESTEP;

/// Longest real frame that is simulated, in seconds.
const MAX_FRAME_TIME: f64 = 0.25;

/// Work to do in one animation frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FramePlan {
    /// Number of fixed simulation steps to run.
    pub steps: u32,
    /// Blend factor between the previous and current state, in `0..1`.
    pub interpolation: f64,
}

/// Converts variable display time into fixed simulation steps.
///
/// Frames longer than 0.25 s are truncated, so a stalled or hidden tab slows
/// the game down instead of queuing an ever-growing backlog.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FixedTimestep {
    accumulator: f64,
}

impl FixedTimestep {
    /// Accounts for `frame_time` seconds of real time.
    ///
    /// Negative and NaN values count as zero.
    pub fn advance(&mut self, frame_time: f64) -> FramePlan {
        if !frame_time.is_nan() {
            self.accumulator += frame_time.clamp(0.0, MAX_FRAME_TIME);
        }
        let steps = (self.accumulator / FIXED_TIMESTEP).floor();
        self.accumulator = (self.accumulator - steps * FIXED_TIMESTEP).max(0.0);
        FramePlan {
            steps: steps as u32,
            interpolation: self.accumulator / FIXED_TIMESTEP,
        }
    }

    /// Drops accumulated time, for example when the game resumes.
    pub fn reset(&mut self) {
        self.accumulator = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_rate_does_not_depend_on_display_rate() {
        for display_rate in [30.0, 60.0, 144.0, 240.0] {
            let mut clock = FixedTimestep::default();
            let frames = (display_rate * 10.0) as u32;
            let steps: u32 = (0..frames)
                .map(|_| clock.advance(1.0 / display_rate).steps)
                .sum();
            assert!(steps.abs_diff(1_200) <= 1, "{display_rate} Hz: {steps}");
        }
    }

    #[test]
    fn long_stalls_are_truncated() {
        let plan = FixedTimestep::default().advance(60.0);
        assert_eq!(plan.steps, 30);
    }

    #[test]
    fn invalid_frame_times_run_no_steps() {
        let mut clock = FixedTimestep::default();
        assert_eq!(clock.advance(-1.0).steps, 0);
        assert_eq!(clock.advance(f64::NAN).steps, 0);
    }
}
