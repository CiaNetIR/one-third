//! Fighter aerodynamics: NASA TP-1538 coefficients scaled to an airframe.
//!
//! The non-dimensional F-16 data in [`crate::tp1538`] give stall, post-stall
//! and departure behaviour. They are applied to the reference geometry of the
//! aircraft in the game, which is larger than an F-16 but has a similar wing
//! loading. Three effects outside the report are added as smooth fits:
//!
//! * compressibility: transonic lift rise, wave drag, aft shift of the
//!   aerodynamic centre and loss of control power. The Mach range follows the
//!   supersonic tunnel tests in NASA TP-3355 (Mach 1.60 to 2.16), but the
//!   magnitudes are representative and not digitised from its plots;
//! * landing gear, flaps, airbrake and ground effect;
//! * flat-plate loads beyond the tabulated angles.

use glam::{DMat3, DVec3};

use crate::{
    AeroContext, AerodynamicsModel, ControlInputs, FlightModelError, MassProperties, Wrench,
    tp1538::{self, Coefficients, Deflections},
};

/// Airspeed below which rate damping terms are frozen, in m/s.
const MIN_DAMPING_SPEED: f64 = 30.0;

/// Geometry, inertia and limits of one aircraft type.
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
    /// Centre of mass ahead of the 0.35-chord reference point, in chords.
    ///
    /// Zero is the relaxed-stability loading of the report.
    pub balance: f64,
    /// Drag added to the tunnel data for stores and surface finish.
    pub drag_increment: f64,
    /// Peak wave drag coefficient near Mach 1.15.
    pub wave_drag: f64,
    /// Additional drag coefficient with the airbrake fully open.
    pub airbrake_drag: f64,
    /// Additional drag coefficient with the landing gear down.
    pub gear_drag: f64,
    /// Lift coefficient added by full flap.
    pub flap_lift: f64,
    /// Angular momentum of the engine rotors at full speed, in kg·m²/s.
    pub engine_momentum: f64,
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
        balance: 0.0,
        drag_increment: -0.002,
        wave_drag: 0.024,
        airbrake_drag: 0.075,
        gear_drag: 0.026,
        flap_lift: 0.38,
        engine_momentum: 900.0,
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
        drag_increment: 0.001,
        wave_drag: 0.029,
        max_load_factor: 8.0,
        max_angle_of_attack: 0.42,
        max_roll_rate: 3.5,
        ..Self::MULTIROLE
    };

    /// Mass properties with `payload` kilograms of fuel and stores on board.
    pub fn mass_properties(&self, payload: f64) -> Result<MassProperties, FlightModelError> {
        let mass = self.empty_mass + payload;
        MassProperties::new(mass, DMat3::from_diagonal(self.inertia_at(mass)))
    }

    /// Principal inertia at a gross mass.
    ///
    /// Fuel sits close to the centre of mass, so inertia grows more slowly.
    pub(crate) fn inertia_at(&self, mass: f64) -> DVec3 {
        self.inertia * (1.0 + 0.35 * (mass - self.empty_mass) / self.empty_mass)
    }

    /// Lift multiplier for compressibility: a transonic rise, then the
    /// supersonic decline of the lift-curve slope.
    pub fn compressibility(&self, mach: f64) -> f64 {
        let transonic = 0.20 * (-((mach - 0.95) / 0.22).powi(2)).exp();
        1.0 + transonic - 0.42 * smoothstep(1.0, 2.2, mach)
    }

    /// Aft shift of the aerodynamic centre, in chords.
    pub fn neutral_point_shift(&self, mach: f64) -> f64 {
        0.16 * smoothstep(0.9, 1.25, mach)
    }

    /// Fraction of low-speed control power that is left.
    pub fn control_power(&self, mach: f64) -> f64 {
        1.0 - 0.5 * smoothstep(0.95, 2.0, mach)
    }

    /// Wave drag coefficient.
    pub fn wave_drag_at(&self, mach: f64) -> f64 {
        let rise = smoothstep(0.86, 1.14, mach);
        self.wave_drag * rise * (1.0 - 0.35 * smoothstep(1.2, 2.2, mach))
    }

    /// Lift coefficient with the stabilator neutral, over any angle.
    pub fn lift_coefficient(&self, alpha: f64, mach: f64) -> f64 {
        let c = self.static_coefficients(alpha, 0.0, mach, &Deflections::default());
        c.cx * alpha.sin() - c.cz * alpha.cos()
    }

    /// Drag coefficient with the stabilator neutral, over any angle.
    pub fn drag_coefficient(&self, alpha: f64, mach: f64) -> f64 {
        let c = self.static_coefficients(alpha, 0.0, mach, &Deflections::default());
        -c.cx * alpha.cos() - c.cz * alpha.sin()
    }

    /// Angle of attack that gives a lift coefficient, inside the limiter.
    pub(crate) fn alpha_for_lift(&self, lift: f64, mach: f64) -> f64 {
        let (mut low, mut high) = (-0.6 * self.max_angle_of_attack, self.max_angle_of_attack);
        for _ in 0..12 {
            let middle = 0.5 * (low + high);
            if self.lift_coefficient(middle, mach) < lift {
                low = middle;
            } else {
                high = middle;
            }
        }
        0.5 * (low + high)
    }

    /// Weight of the flat-plate model outside the tabulated range.
    fn beyond_tables(alpha_degrees: f64) -> f64 {
        smoothstep(45.0, 62.0, alpha_degrees).max(smoothstep(10.0, 26.0, -alpha_degrees))
    }

    /// Coefficients without rate terms. Angles are in radians.
    fn static_coefficients(
        &self,
        alpha: f64,
        beta: f64,
        mach: f64,
        d: &Deflections,
    ) -> Coefficients {
        let degrees = alpha.to_degrees();
        let mut c = tp1538::coefficients(degrees, beta.to_degrees(), d, [0.0; 3]);
        // The supersonic flow separates less, so only the slope changes.
        c.cz *= self.compressibility(mach);
        let drag = self.drag_increment + self.wave_drag_at(mach);
        c.cx -= drag * alpha.cos();
        c.cz -= drag * alpha.sin();
        let plate = Self::beyond_tables(degrees);
        if plate > 0.0 {
            let (sin, cos) = alpha.sin_cos();
            let blend = |table: f64, flat: f64| table + (flat - table) * plate;
            c.cx = blend(c.cx, -0.10 * cos);
            c.cz = blend(c.cz, -2.0 * sin);
            // Restoring moment: the area centroid lies behind the mass centre.
            c.cm = blend(c.cm, -0.45 * sin + 0.12 * c.cm);
            c.cl *= 1.0 - 0.7 * plate;
            c.cn = blend(c.cn, 0.12 * beta.sin());
        }
        c.cm += c.cz * (self.neutral_point_shift(mach) + self.balance);
        c
    }

    /// Full build-up in the body frame, including rates and high-lift devices.
    ///
    /// `rates` are body rates in rad/s and `height` is the wing height above
    /// the ground in metres.
    pub(crate) fn coefficients(
        &self,
        context: &AeroContext<'_>,
        deflections: &Deflections,
    ) -> Coefficients {
        let (air, controls) = (context.air, context.controls);
        let (alpha, beta) = (air.angle_of_attack, air.sideslip);
        let power = self.control_power(air.mach);
        let d = Deflections {
            stabilator: deflections.stabilator * power,
            aileron: deflections.aileron * power,
            rudder: deflections.rudder * power,
        };
        let mut c = self.static_coefficients(alpha, beta, air.mach, &d);

        let speed = air.true_airspeed.max(MIN_DAMPING_SPEED);
        let rates = context.state.angular_velocity;
        let half = 1.0 / (2.0 * speed);
        let (p, q, r) = (
            rates.x * self.span * half,
            rates.y * self.chord * half,
            rates.z * self.span * half,
        );
        let k = tp1538::rate_derivatives(alpha.to_degrees());
        c.cx += k.cx_q * q;
        c.cy += k.cy_r * r + k.cy_p * p;
        c.cz += k.cz_q * q;
        c.cl += k.cl_r * r + k.cl_p * p;
        c.cm += k.cm_q * q;
        c.cn += k.cn_r * r + k.cn_p * p;

        // Devices and ground effect act in the stability axes.
        let (sin, cos) = alpha.sin_cos();
        let attached = 1.0 - smoothstep(0.35, 0.6, alpha.abs());
        let flap = self.flap_lift * controls.flaps * attached;
        let clean = c.cx * sin - c.cz * cos;
        let (ground_lift, induced) = ground_effect(context.height / self.span);
        let lift = flap + (clean + flap) * ground_lift;
        let drag = 0.045 * controls.flaps
            + self.gear_drag * controls.gear
            + self.airbrake_drag * controls.airbrake
            - 0.11 * (clean + flap).powi(2) * induced;
        c.cx += lift * sin - drag * cos;
        c.cz -= lift * cos + drag * sin;
        c.cm -= 0.035 * controls.flaps * attached;
        c
    }
}

/// Ground effect at a height in wing spans: `(lift gain, induced drag cut)`.
///
/// The drag term is McCormick's horseshoe-vortex result
/// `φ = (16h/b)² / (1 + (16h/b)²)`; the lift gain is a small fit to the usual
/// 10 % near touchdown.
pub fn ground_effect(height_over_span: f64) -> (f64, f64) {
    let h = (16.0 * height_over_span.max(0.0)).powi(2);
    let cut = if h.is_finite() { 1.0 / (1.0 + h) } else { 0.0 };
    let gain = 0.12 * (-5.0 * height_over_span.max(0.0)).exp();
    (gain, cut)
}

/// Converts normalised surface commands to the deflections of the report.
pub(crate) fn deflections(controls: &ControlInputs) -> Deflections {
    Deflections {
        stabilator: -controls.pitch * tp1538::STABILATOR_LIMIT,
        aileron: -controls.roll * tp1538::AILERON_LIMIT,
        rudder: -controls.yaw * tp1538::RUDDER_LIMIT,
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
        let (a, air) = (&self.airframe, context.air);
        let Some(direction) = context.state.velocity_body().try_normalize() else {
            return Wrench::default();
        };
        let c = a.coefficients(context, &deflections(context.controls));
        let wear = 1.0 - self.integrity.clamp(0.0, 1.0);
        let load = air.dynamic_pressure * a.wing_area;
        let extra_drag = 0.03 * wear + 0.4 * air.sideslip.sin().powi(2);
        Wrench {
            force: (DVec3::new(c.cx, c.cy, c.cz * (1.0 - 0.18 * wear)) - direction * extra_drag)
                * load,
            moment: DVec3::new(c.cl * a.span, c.cm * a.chord, c.cn * a.span) * load,
        }
    }
}

/// Hermite step from 0 at `low` to 1 at `high`.
pub(crate) fn smoothstep(low: f64, high: f64, x: f64) -> f64 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
