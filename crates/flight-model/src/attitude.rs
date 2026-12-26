//! Attitude helpers. Every quaternion here rotates body vectors into the world.

use glam::{DQuat, DVec3, EulerRot};

use crate::FlightModelError;

/// Squared length below which a quaternion carries no usable direction.
const MIN_LENGTH_SQUARED: f64 = 1.0e-18;

/// Normalises a quaternion, rejecting values that have no meaningful direction.
pub fn normalize(q: DQuat) -> Result<DQuat, FlightModelError> {
    let length_squared = q.length_squared();
    if !length_squared.is_finite() || length_squared < MIN_LENGTH_SQUARED {
        return Err(FlightModelError::DegenerateQuaternion);
    }
    Ok(q / length_squared.sqrt())
}

/// Builds an attitude from heading, pitch and roll in radians.
///
/// Positive heading turns from north toward east, positive pitch raises the
/// nose and positive roll drops the right wing.
pub fn from_heading_pitch_roll(heading: f64, pitch: f64, roll: f64) -> DQuat {
    DQuat::from_euler(EulerRot::ZYX, heading, pitch, roll)
}

/// Returns `(heading, pitch, roll)` in radians, with heading in `[0, 2π)`.
///
/// Heading and roll are not unique when pitch is ±90°. Use this for display
/// only and never feed it back into the integrator.
pub fn to_heading_pitch_roll(attitude: DQuat) -> (f64, f64, f64) {
    let (heading, pitch, roll) = attitude.to_euler(EulerRot::ZYX);
    (heading.rem_euclid(std::f64::consts::TAU), pitch, roll)
}

/// Advances an attitude by a body-frame angular velocity (rad/s) held for `dt`.
///
/// Uses the exponential map, so a constant rate is integrated without the
/// drift of the linearised `q + q̇·dt` update.
pub fn integrate(
    attitude: DQuat,
    angular_velocity_body: DVec3,
    dt: f64,
) -> Result<DQuat, FlightModelError> {
    normalize(attitude * DQuat::from_scaled_axis(angular_velocity_body * dt))
}
