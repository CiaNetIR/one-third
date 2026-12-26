//! Fly-by-wire flight control laws.

use crate::{AirData, Airframe, ControlInputs, FlightState, STANDARD_GRAVITY};

/// Converts stick commands into surface deflections.
///
/// Pitch commands load factor, roll commands roll rate and yaw commands
/// sideslip. Each axis inverts the known aerodynamics and then saturates, so
/// the aircraft is precise at speed and genuinely runs out of authority when
/// dynamic pressure is low.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlightControlSystem {
    airframe: Airframe,
}

impl FlightControlSystem {
    /// Creates control laws tuned for `airframe`.
    pub fn new(airframe: Airframe) -> Self {
        Self { airframe }
    }

    /// Computes surface deflections in `-1..=1`.
    ///
    /// `authority` scales the actuators, for example after hydraulic damage.
    pub fn surfaces(
        &self,
        stick: &ControlInputs,
        state: &FlightState,
        air: &AirData,
        mass: f64,
        authority: f64,
    ) -> ControlInputs {
        let a = &self.airframe;
        let stick = stick.sanitized();
        let speed = air.true_airspeed.max(40.0);
        let load = air.dynamic_pressure.max(200.0) * a.wing_area;
        let weight = mass * STANDARD_GRAVITY;
        let rates = state.angular_velocity;
        // Gravity direction in the body frame: +Z down is 1 in level flight.
        let down = state.attitude.conjugate() * glam::DVec3::Z;
        let growth = 1.0 + 0.35 * (mass - a.empty_mass) / a.empty_mass;
        let inertia = a.inertia * growth;

        // Pitch: load factor -> angle of attack -> stabilator.
        let demand = if stick.pitch >= 0.0 {
            down.z + stick.pitch * (a.max_load_factor - down.z)
        } else {
            down.z + stick.pitch * (3.0 + down.z)
        };
        let slope = a.lift_slope_at(air.mach);
        let alpha_command = ((demand * weight / load - a.lift_zero) / slope)
            .clamp(-0.55 * a.max_angle_of_attack, a.max_angle_of_attack);
        let load_factor = a.lift_coefficient(air.angle_of_attack, air.mach) * load / weight;
        let steady_rate = STANDARD_GRAVITY / speed * (load_factor - down.z);
        let pitch_acceleration =
            20.0 * (alpha_command - air.angle_of_attack) - 7.5 * (rates.y - steady_rate);
        let pitch = (inertia.y * pitch_acceleration / (load * a.chord)
            - a.pitch_stability * air.angle_of_attack.sin()
            - a.pitch_damping * rates.y * a.chord / (2.0 * speed))
            / a.pitch_control;

        // Roll: rate command, softened at low speed and high angle of attack.
        let softening = air.dynamic_pressure / (air.dynamic_pressure + 5_000.0)
            * (1.0 - 0.45 * (air.angle_of_attack.abs() / a.max_angle_of_attack).min(1.0));
        let roll_acceleration = 7.0 * (stick.roll * a.max_roll_rate * softening - rates.x);
        let roll = (inertia.x * roll_acceleration / (load * a.span)
            - a.roll_sideslip * air.sideslip
            - a.roll_damping * rates.x * a.span / (2.0 * speed))
            / a.roll_control;

        // Yaw: hold the commanded sideslip and coordinate turns and rolls.
        let sideslip_command = -0.13 * stick.yaw;
        let coordination =
            STANDARD_GRAVITY / speed * down.y + rates.x * air.angle_of_attack.clamp(-0.5, 0.5);
        let yaw_acceleration =
            7.0 * (air.sideslip - sideslip_command) - 4.0 * (rates.z - coordination);
        let yaw = (inertia.z * yaw_acceleration / (load * a.span)
            - a.yaw_stability * air.sideslip
            - a.yaw_damping * rates.z * a.span / (2.0 * speed))
            / a.yaw_control;

        let limit = authority.clamp(0.0, 1.0);
        ControlInputs {
            pitch: pitch.clamp(-limit, limit),
            roll: roll.clamp(-limit, limit),
            yaw: yaw.clamp(-limit, limit),
            ..stick
        }
    }
}
