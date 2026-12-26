use glam::{DQuat, DVec3};

use crate::{FlightModelError, atmosphere};

/// Airspeed below which flow angles are reported as zero, in m/s.
const MIN_FLOW_SPEED: f64 = 0.1;

/// Complete rigid-body state of one aircraft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlightState {
    /// Position in the NED world frame, in metres.
    pub position: DVec3,
    /// Velocity in the NED world frame, in m/s.
    pub velocity: DVec3,
    /// Unit quaternion that rotates body vectors into the world frame.
    pub attitude: DQuat,
    /// Angular velocity in the body frame (roll, pitch, yaw), in rad/s.
    pub angular_velocity: DVec3,
}

impl Default for FlightState {
    fn default() -> Self {
        Self {
            position: DVec3::ZERO,
            velocity: DVec3::ZERO,
            attitude: DQuat::IDENTITY,
            angular_velocity: DVec3::ZERO,
        }
    }
}

impl FlightState {
    /// Altitude above the world origin in metres.
    pub fn altitude(&self) -> f64 {
        -self.position.z
    }

    /// Unit vector along the nose, in the world frame.
    pub fn forward(&self) -> DVec3 {
        self.attitude * DVec3::X
    }

    /// Velocity relative to the ground, in the body frame.
    pub fn velocity_body(&self) -> DVec3 {
        self.attitude.conjugate() * self.velocity
    }

    /// Derives air data for a given world-frame wind.
    pub fn air_data(&self, wind_world: DVec3) -> AirData {
        let flow = self.attitude.conjugate() * (self.velocity - wind_world);
        let true_airspeed = flow.length();
        let (angle_of_attack, sideslip) = if true_airspeed < MIN_FLOW_SPEED {
            (0.0, 0.0)
        } else {
            (
                flow.z.atan2(flow.x),
                (flow.y / true_airspeed).clamp(-1.0, 1.0).asin(),
            )
        };
        let air = atmosphere::sample(self.altitude());
        AirData {
            true_airspeed,
            angle_of_attack,
            sideslip,
            mach: true_airspeed / air.speed_of_sound,
            dynamic_pressure: 0.5 * air.density * true_airspeed * true_airspeed,
            density: air.density,
        }
    }

    /// Checks that no component is NaN or infinite.
    pub fn validate(&self) -> Result<(), FlightModelError> {
        let checks = [
            (self.position.is_finite(), "position"),
            (self.velocity.is_finite(), "velocity"),
            (self.attitude.is_finite(), "attitude"),
            (self.angular_velocity.is_finite(), "angular_velocity"),
        ];
        match checks.iter().find(|(finite, _)| !finite) {
            Some((_, field)) => Err(FlightModelError::NonFinite(field)),
            None => Ok(()),
        }
    }
}

/// Air-relative quantities consumed by aerodynamics, engines and the HUD.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AirData {
    /// True airspeed in m/s.
    pub true_airspeed: f64,
    /// Angle of attack in radians; positive when air meets the belly.
    pub angle_of_attack: f64,
    /// Sideslip in radians; positive when air arrives from the right.
    pub sideslip: f64,
    /// Mach number.
    pub mach: f64,
    /// Dynamic pressure in pascals.
    pub dynamic_pressure: f64,
    /// Air density in kg/m³.
    pub density: f64,
}
