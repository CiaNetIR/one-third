//! Fly-by-wire flight control laws.

use glam::DVec3;

use crate::{
    AeroContext, AirData, Airframe, ControlInputs, FlightState, STANDARD_GRAVITY,
    aero::deflections, tp1538,
};

/// Converts stick commands into surface deflections.
///
/// The airframe has relaxed static stability, so it cannot be flown without
/// these laws. Pitch commands load factor inside an angle-of-attack limiter,
/// roll commands roll rate about the velocity vector and yaw commands
/// sideslip. Each axis inverts the aerodynamic model and then saturates, so
/// the aircraft is precise at speed and genuinely runs out of authority when
/// dynamic pressure is low. With weight on the wheels the stick moves the
/// stabilator directly.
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
        self.command(stick, state, air, mass, authority, false)
    }

    /// Like [`Self::surfaces`], with the ground law when `on_ground` is set.
    pub fn command(
        &self,
        stick: &ControlInputs,
        state: &FlightState,
        air: &AirData,
        mass: f64,
        authority: f64,
        on_ground: bool,
    ) -> ControlInputs {
        let a = &self.airframe;
        let stick = stick.sanitized();
        let speed = air.true_airspeed.max(40.0);
        let load = air.dynamic_pressure.max(200.0) * a.wing_area;
        let weight = mass * STANDARD_GRAVITY;
        let rates = state.angular_velocity;
        let inertia = a.inertia_at(mass);
        let limit = authority.clamp(0.0, 1.0);
        let alpha = air.angle_of_attack;
        // Gravity direction in the body frame: +Z down is 1 in level flight.
        let down = state.attitude.conjugate() * DVec3::Z;

        // Moments of the airframe with the control surfaces neutral.
        let neutral = ControlInputs {
            pitch: 0.0,
            roll: 0.0,
            yaw: 0.0,
            ..stick
        };
        let bare = a.coefficients(
            &AeroContext {
                state,
                air,
                controls: &neutral,
                height: f64::INFINITY,
            },
            &deflections(&neutral),
        );
        let power = a.control_power(air.mach);

        // Pitch: load factor -> angle of attack -> stabilator.
        let pitch = if on_ground {
            // Direct law, eased off before the nozzles can strike the runway.
            let attitude = state.forward().z.clamp(-1.0, 1.0).asin();
            let tail_strike = ((-attitude - 0.18) * 9.0 + rates.y * 1.2).max(0.0);
            stick.pitch - tail_strike * f64::from(u8::from(stick.pitch > 0.0))
        } else {
            // Full stick asks for what the wing can give, so the response
            // stays proportional on a slow approach.
            let available = a.lift_coefficient(a.max_angle_of_attack, air.mach) * load / weight;
            let top = a.max_load_factor.min(available.max(down.z + 0.3));
            let demand = if stick.pitch >= 0.0 {
                down.z + stick.pitch * (top - down.z)
            } else {
                down.z + stick.pitch * (top / 3.0 + down.z)
            };
            // Flaps and pitch rate carry part of the load at a lower angle.
            let pitch_lift = -tp1538::rate_derivatives(alpha.to_degrees()).cz_q
                * rates.y.clamp(-0.6, 0.6)
                * a.chord
                / (2.0 * speed);
            let lift = demand * weight / load - a.flap_lift * stick.flaps - pitch_lift;
            let alpha_command = a.alpha_for_lift(lift, air.mach);
            let load_factor = -bare.cz * load / weight;
            let steady_rate = STANDARD_GRAVITY / speed * (load_factor - down.z);
            let acceleration = 20.0 * (alpha_command - alpha) - 7.5 * (rates.y - steady_rate);
            // Euler and rotor coupling that the stabilator has to cancel.
            let coupling = (inertia.x - inertia.z) * rates.x * rates.z;
            let wanted = (inertia.y * acceleration - coupling) / (load * a.chord);
            let degrees = alpha.to_degrees();
            let trim = tp1538::pitching(degrees, 0.0);
            let angle = tp1538::stabilator_for(degrees, trim + wanted - bare.cm);
            -angle / power / tp1538::STABILATOR_LIMIT
        };

        // Roll: rate command, softened at low speed and high angle of attack.
        let softening = air.dynamic_pressure / (air.dynamic_pressure + 5_000.0)
            * (1.0 - 0.45 * (alpha.abs() / a.max_angle_of_attack).min(1.0));
        let roll_acceleration = 7.0 * (stick.roll * a.max_roll_rate * softening - rates.x);
        // Yaw: hold the commanded sideslip and coordinate turns and rolls.
        let sideslip_command = -0.13 * stick.yaw;
        let coordination = STANDARD_GRAVITY / speed * down.y + rates.x * alpha.clamp(-0.5, 0.5);
        let yaw_acceleration =
            7.0 * (air.sideslip - sideslip_command) - 4.0 * (rates.z - coordination);
        let roll_coupling = (inertia.y - inertia.z) * rates.y * rates.z;
        let yaw_coupling = (inertia.x - inertia.y) * rates.x * rates.y;
        let cl = (inertia.x * roll_acceleration - roll_coupling) / (load * a.span) - bare.cl;
        let cn = (inertia.z * yaw_acceleration - yaw_coupling) / (load * a.span) - bare.cn;
        // Aileron and rudder both roll and yaw the jet; solve them together.
        let [[la, lr], [na, nr]] =
            tp1538::lateral_control(alpha.to_degrees(), air.sideslip.to_degrees());
        let determinant = la * nr - lr * na;
        let (aileron, rudder) = if determinant.abs() > 1e-7 {
            (
                (cl * nr - cn * lr) / determinant / power,
                (cn * la - cl * na) / determinant / power,
            )
        } else {
            (cl.signum() * -tp1538::AILERON_LIMIT, 0.0)
        };
        let (roll, yaw) = if on_ground {
            (stick.roll, stick.yaw)
        } else {
            (
                -aileron / tp1538::AILERON_LIMIT,
                -rudder / tp1538::RUDDER_LIMIT,
            )
        };

        ControlInputs {
            pitch: pitch.clamp(-limit, limit),
            roll: roll.clamp(-limit, limit),
            yaw: yaw.clamp(-limit, limit),
            ..stick
        }
    }
}

/// Hydraulic actuators: a first-order lag with a rate limit.
///
/// The 20.2 rad/s bandwidth and the 60, 80 and 120 °/s rates are those of the
/// F-16 simulation in TP-1538.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Actuators {
    position: ControlInputs,
}

impl Actuators {
    const BANDWIDTH: f64 = 20.2;

    /// Current normalised deflections.
    pub fn position(&self) -> &ControlInputs {
        &self.position
    }

    /// Moves the surfaces towards `command` and returns where they are.
    pub fn update(&mut self, command: &ControlInputs, dt: f64) -> ControlInputs {
        let follow = |now: f64, wanted: f64, rate: f64| {
            now + ((wanted - now) * (1.0 - (-Self::BANDWIDTH * dt).exp()))
                .clamp(-rate * dt, rate * dt)
        };
        let now = self.position;
        self.position = ControlInputs {
            pitch: follow(now.pitch, command.pitch, 60.0 / tp1538::STABILATOR_LIMIT),
            roll: follow(now.roll, command.roll, 80.0 / tp1538::AILERON_LIMIT),
            yaw: follow(now.yaw, command.yaw, 120.0 / tp1538::RUDDER_LIMIT),
            flaps: follow(now.flaps, command.flaps, 0.4),
            airbrake: follow(now.airbrake, command.airbrake, 1.5),
            ..*command
        };
        self.position
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actuators_lag_and_respect_their_rate_limit() {
        let full = ControlInputs {
            pitch: 1.0,
            flaps: 1.0,
            ..ControlInputs::default()
        };
        let mut surfaces = Actuators::default();
        surfaces.update(&full, 0.01);
        assert!((surfaces.position().pitch - 0.024).abs() < 1e-9, "60 deg/s");
        for _ in 0..100 {
            surfaces.update(&full, 0.01);
        }
        assert!(surfaces.position().pitch > 0.99);
        assert!(surfaces.position().flaps < 0.5, "flaps are slow");
    }
}
