//! Flight outside the air: free fall, thrusters and the space station.

use flight_model::{AirData, ControlInputs, FlightState, Wrench};
use glam::{DMat3, DVec3};

use crate::iran;

/// Height at which space begins, in metres.
pub const EDGE: f64 = 100_000.0;
/// Centre of the space station: north, east, down.
pub const STATION: DVec3 = DVec3::new(iran::NORTH + 30_000.0, -12_000.0, -142_000.0);
/// Docking port relative to the centre; ships arrive from the south.
pub const PORT: DVec3 = DVec3::new(-19.0, 0.0, 0.0);
/// Distance from the port at which the clamps catch a ship, in metres.
pub const CAPTURE: f64 = 16.0;
/// Closing speed that the clamps can take, in m/s.
pub const CAPTURE_SPEED: f64 = 12.0;
/// Fastest speed the flight computer of the spacecraft allows, in m/s.
const TOP_SPEED: f64 = 2_600.0;

fn step(low: f64, high: f64, x: f64) -> f64 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Share of the weight that a crew still feels at an altitude.
///
/// The map does not move below a ship in orbit, so free fall is blended in
/// between 60 and 100 km instead of being earned with orbital speed.
pub fn gravity(altitude: f64) -> f64 {
    1.0 - step(60_000.0, EDGE, altitude)
}

/// Share of the control that thrusters have over wings, by dynamic pressure.
pub fn authority(air: &AirData) -> f64 {
    1.0 - step(300.0, 2_500.0, air.dynamic_pressure)
}

/// Throttling of the main engine at high dynamic pressure and at top speed.
pub(crate) fn throttling(air: &AirData) -> f64 {
    let pressure = 1.0 - 0.85 * step(38_000.0, 62_000.0, air.dynamic_pressure);
    pressure * (1.0 - step(TOP_SPEED - 500.0, TOP_SPEED, air.true_airspeed))
}

/// Reaction control system: attitude rates, drift damping and retro thrust.
pub(crate) fn thrusters(
    controls: &ControlInputs,
    state: &FlightState,
    air: &AirData,
    mass: f64,
    inertia: DMat3,
) -> Wrench {
    let share = authority(air);
    if share <= 0.0 {
        return Wrench::default();
    }
    let wanted = DVec3::new(
        controls.roll * 0.9,
        controls.pitch * 0.5,
        controls.yaw * 0.4,
    );
    let moment = inertia * (wanted - state.angular_velocity) * 3.0 * share;
    // Below the edge of space the drift is the climb itself; leave it alone.
    let height = step(45_000.0, 80_000.0, state.altitude());
    let velocity = state.velocity_body();
    let drift = DVec3::new(0.0, velocity.y, velocity.z);
    let side = (-drift * 0.55).clamp_length_max(24.0) * height;
    let retro = -(velocity.x * 0.8).clamp(-22.0, 22.0) * controls.airbrake * height;
    Wrench {
        force: (side + DVec3::X * retro) * mass * share,
        moment,
    }
}
