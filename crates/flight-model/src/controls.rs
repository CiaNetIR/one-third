/// Normalised pilot commands for one simulation step.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ControlInputs {
    /// Pitch command in `-1..=1`; positive raises the nose.
    pub pitch: f64,
    /// Roll command in `-1..=1`; positive drops the right wing.
    pub roll: f64,
    /// Yaw command in `-1..=1`; positive moves the nose right.
    pub yaw: f64,
    /// Throttle in `0..=1`.
    pub throttle: f64,
    /// Airbrake deployment in `0..=1`.
    pub airbrake: f64,
    /// Flap deployment in `0..=1`.
    pub flaps: f64,
    /// Landing gear: selector position or extension in `0..=1`, 1 is down.
    pub gear: f64,
    /// Wheel brakes in `0..=1`.
    pub brakes: f64,
}

impl ControlInputs {
    /// Clamps every axis to its legal range and replaces NaN with zero.
    ///
    /// Call this at the boundary where device, network or AI input enters the
    /// simulation.
    #[must_use]
    pub fn sanitized(self) -> Self {
        let axis = |v: f64, min: f64| if v.is_nan() { 0.0 } else { v.clamp(min, 1.0) };
        Self {
            pitch: axis(self.pitch, -1.0),
            roll: axis(self.roll, -1.0),
            yaw: axis(self.yaw, -1.0),
            throttle: axis(self.throttle, 0.0),
            airbrake: axis(self.airbrake, 0.0),
            flaps: axis(self.flaps, 0.0),
            gear: axis(self.gear, 0.0),
            brakes: axis(self.brakes, 0.0),
        }
    }
}
