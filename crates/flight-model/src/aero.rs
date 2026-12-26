//! Nonlinear fighter aerodynamics.
//!
//! The coefficients are representative of a large twin-engine fighter. They
//! were chosen from textbook trends, not measured on a real aircraft.

use glam::{DMat3, DVec3};

use crate::{AeroContext, AerodynamicsModel, FlightModelError, MassProperties, Wrench};

/// Airspeed below which rate damping terms are frozen, in m/s.
const MIN_DAMPING_SPEED: f64 = 30.0;

/// Geometry, inertia and aerodynamic derivatives of one aircraft type.
///
/// Moments use the usual reference lengths: mean chord for pitch, span for
/// roll and yaw. Angles are in radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Airframe {
    /// Mass without fuel, in kilograms.
    pub empty_mass: f64,
    /// Principal moments of inertia (roll, pitch, yaw), in kg·m².
    pub inertia: DVec3,
    /// Wing reference area in m².
    pub wing_area: f64,
    /// Wing span in metres.
    pub span: f64,
    /// Mean aerodynamic chord in metres.
    pub chord: f64,
    /// Lift coefficient at zero angle of attack.
    pub lift_zero: f64,
    /// Subsonic lift-curve slope per radian.
    pub lift_slope: f64,
    /// Angle of attack at which half of the attached flow is lost.
    pub stall_angle: f64,
    /// Parasitic drag coefficient.
    pub drag_zero: f64,
    /// Induced drag factor in `CD = CD0 + k·CL²`.
    pub induced_drag: f64,
    /// Peak wave drag coefficient near Mach 1.1.
    pub wave_drag: f64,
    /// Additional drag coefficient with the airbrake fully open.
    pub airbrake_drag: f64,
    /// Side force per radian of sideslip.
    pub side_force: f64,
    /// Pitching moment per unit `sin(alpha)`; negative is stable.
    pub pitch_stability: f64,
    /// Pitch damping.
    pub pitch_damping: f64,
    /// Pitching moment at full stabilator deflection.
    pub pitch_control: f64,
    /// Rolling moment per radian of sideslip (dihedral effect).
    pub roll_sideslip: f64,
    /// Roll damping.
    pub roll_damping: f64,
    /// Rolling moment at full aileron deflection.
    pub roll_control: f64,
    /// Yawing moment per radian of sideslip; positive is weathercock stable.
    pub yaw_stability: f64,
    /// Yaw damping.
    pub yaw_damping: f64,
    /// Yawing moment at full rudder deflection.
    pub yaw_control: f64,
    /// Largest load factor the flight controls allow.
    pub max_load_factor: f64,
    /// Largest angle of attack the flight controls allow.
    pub max_angle_of_attack: f64,
    /// Largest commanded roll rate in rad/s.
    pub max_roll_rate: f64,
}

impl Airframe {
    /// Stealth multirole fighter flown by the player.
    pub const MULTIROLE: Self = Self {
        empty_mass: 20_200.0,
        inertia: DVec3::new(48_000.0, 235_000.0, 270_000.0),
        wing_area: 78.0,
        span: 13.6,
        chord: 5.9,
        lift_zero: 0.03,
        lift_slope: 3.5,
        stall_angle: 0.52,
        drag_zero: 0.0175,
        induced_drag: 0.125,
        wave_drag: 0.026,
        airbrake_drag: 0.075,
        side_force: -0.95,
        pitch_stability: -0.12,
        pitch_damping: -4.5,
        pitch_control: 0.24,
        roll_sideslip: -0.06,
        roll_damping: -0.32,
        roll_control: 0.062,
        yaw_stability: 0.14,
        yaw_damping: -0.42,
        yaw_control: 0.055,
        max_load_factor: 9.0,
        max_angle_of_attack: 0.45,
        max_roll_rate: 4.2,
    };

    /// Heavy air-superiority fighter flown by the bandits.
    pub const INTERCEPTOR: Self = Self {
        empty_mass: 19_000.0,
        inertia: DVec3::new(52_000.0, 262_000.0, 300_000.0),
        wing_area: 62.0,
        span: 14.1,
        chord: 5.0,
        drag_zero: 0.0205,
        induced_drag: 0.14,
        wave_drag: 0.031,
        pitch_control: 0.23,
        max_load_factor: 8.0,
        max_angle_of_attack: 0.42,
        max_roll_rate: 3.5,
        ..Self::MULTIROLE
    };

    /// Mass properties with `payload` kilograms of fuel and stores on board.
    pub fn mass_properties(&self, payload: f64) -> Result<MassProperties, FlightModelError> {
        let mass = self.empty_mass + payload;
        // Fuel sits close to the centre of mass, so inertia grows more slowly.
        let growth = 1.0 + 0.35 * payload / self.empty_mass;
        MassProperties::new(mass, DMat3::from_diagonal(self.inertia * growth))
    }

    /// Lift-curve slope at a Mach number, with a transonic peak.
    pub fn lift_slope_at(&self, mach: f64) -> f64 {
        let transonic = 0.22 * (-((mach - 0.95) / 0.22).powi(2)).exp();
        self.lift_slope * (1.0 + transonic - 0.4 * smoothstep(1.0, 2.2, mach))
    }

    /// Fraction of the wing flow that has separated, in `0..=1`.
    pub fn separation(&self, alpha: f64) -> f64 {
        1.0 / (1.0 + (-(alpha.abs() - self.stall_angle) / 0.035).exp())
    }

    /// Lift coefficient over the full angle-of-attack range.
    ///
    /// Attached flow is linear. Past the stall it blends into flat-plate lift,
    /// which is clearly lower, so the curve has a real peak and drop-off.
    pub fn lift_coefficient(&self, alpha: f64, mach: f64) -> f64 {
        let attached = self.lift_zero + self.lift_slope_at(mach) * alpha.clamp(-0.8, 0.8);
        let separated = 0.95 * (2.0 * alpha).sin();
        let s = self.separation(alpha);
        attached * (1.0 - s) + separated * s
    }

    /// Drag coefficient: parasitic, induced, wave and separation drag.
    pub fn drag_coefficient(&self, alpha: f64, mach: f64) -> f64 {
        let s = self.separation(alpha);
        let lift = self.lift_coefficient(alpha, mach);
        let induced = self.induced_drag * lift * lift * (1.0 + 0.5 * smoothstep(1.0, 1.8, mach));
        let rise = smoothstep(0.86, 1.12, mach);
        let wave = self.wave_drag * rise * (1.0 - 0.45 * smoothstep(1.15, 2.4, mach));
        self.drag_zero + wave + induced + 1.7 * s * alpha.sin().powi(2)
    }
}

/// Aerodynamic loads for an [`Airframe`].
///
/// `AeroContext::controls` holds normalised **surface deflections** here, not
/// stick positions. [`FlightControlSystem`](crate::FlightControlSystem)
/// converts one into the other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FighterAerodynamics {
    /// Aircraft type.
    pub airframe: Airframe,
    /// Structural integrity in `0..=1`; damage costs lift and adds drag.
    pub integrity: f64,
}

impl FighterAerodynamics {
    /// Creates the model for an undamaged aircraft.
    pub fn new(airframe: Airframe) -> Self {
        Self {
            airframe,
            integrity: 1.0,
        }
    }
}

impl AerodynamicsModel for FighterAerodynamics {
    fn loads(&self, context: &AeroContext<'_>) -> Wrench {
        let (a, air, controls) = (&self.airframe, context.air, context.controls);
        let flow = context.state.velocity_body();
        let Some(direction) = flow.try_normalize() else {
            return Wrench::default();
        };
        let (alpha, beta) = (air.angle_of_attack, air.sideslip);
        let wear = 1.0 - self.integrity.clamp(0.0, 1.0);
        let load = air.dynamic_pressure * a.wing_area;

        let lift = a.lift_coefficient(alpha, air.mach) * (1.0 - 0.18 * wear) * beta.cos();
        let drag = a.drag_coefficient(alpha, air.mach)
            + controls.airbrake * a.airbrake_drag
            + 0.03 * wear
            + 0.5 * beta.sin().powi(2);
        let (sin, cos) = alpha.sin_cos();
        let force = (DVec3::new(sin, 0.0, -cos) * lift - direction * drag
            + DVec3::Y * a.side_force * beta)
            * load;

        // Non-dimensional rates. The surfaces lose bite as the flow separates.
        let speed = air.true_airspeed.max(MIN_DAMPING_SPEED);
        let rates = context.state.angular_velocity;
        let roll_rate = rates.x * a.span / (2.0 * speed);
        let pitch_rate = rates.y * a.chord / (2.0 * speed);
        let yaw_rate = rates.z * a.span / (2.0 * speed);
        let bite = 1.0 - 0.6 * a.separation(alpha);
        let moment = DVec3::new(
            (a.roll_sideslip * beta
                + a.roll_damping * roll_rate
                + a.roll_control * bite * controls.roll)
                * a.span,
            (a.pitch_stability * sin
                + a.pitch_damping * pitch_rate
                + a.pitch_control * controls.pitch)
                * a.chord,
            (a.yaw_stability * beta
                + a.yaw_damping * yaw_rate
                + a.yaw_control * bite * controls.yaw)
                * a.span,
        ) * load;
        Wrench { force, moment }
    }
}

/// Hermite step from 0 at `low` to 1 at `high`.
pub(crate) fn smoothstep(low: f64, high: f64, x: f64) -> f64 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
