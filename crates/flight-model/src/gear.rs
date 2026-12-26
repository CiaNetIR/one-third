//! Retractable landing gear: oleo struts, tyres, brakes and nose steering.

use glam::DVec3;

use crate::{ControlInputs, FlightState, Wrench};

/// Time to extend or retract the gear, in seconds.
const TRANSIT_TIME: f64 = 3.8;
/// Extension below which a wheel cannot carry load.
const DOWN: f64 = 0.98;
/// Rolling friction coefficient of a tyre on dry concrete.
const ROLLING_FRICTION: f64 = 0.02;
/// Additional friction coefficient with full brakes on dry concrete.
const BRAKE_FRICTION: f64 = 0.50;
/// Peak side-force coefficient of a tyre.
const SIDE_FRICTION: f64 = 0.75;
/// Largest nose-wheel deflection at taxi speed, in radians.
const STEERING_LIMIT: f64 = 0.70;

/// One strut with its wheel, as an oleo-pneumatic spring and damper.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strut {
    /// Wheel contact point with the strut fully extended, in the body frame.
    pub contact: DVec3,
    /// Spring rate in N/m.
    pub stiffness: f64,
    /// Compression damping in N·s/m.
    pub damping: f64,
    /// Usable stroke in metres; past it the strut bottoms out.
    pub stroke: f64,
    /// Whether the wheel steers.
    pub steers: bool,
    /// Whether the wheel has a brake.
    pub brakes: bool,
}

impl Strut {
    /// Axial load at a compression (m) and compression speed (m/s).
    ///
    /// Gas compression stiffens the spring towards the end of the stroke, and
    /// orifice damping is weaker on rebound. A strut only pushes.
    pub fn load(&self, compression: f64, speed: f64) -> f64 {
        if compression <= 0.0 {
            return 0.0;
        }
        let ratio = compression / self.stroke;
        let gas = self.stiffness * compression * (1.0 + 0.6 * ratio * ratio);
        let bottomed = 9.0 * self.stiffness * (compression - self.stroke).max(0.0);
        let oil = self.damping * if speed > 0.0 { speed } else { 0.6 * speed };
        (gas + bottomed + oil).max(0.0)
    }
}

/// Loads and contact state from one step.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GearLoads {
    /// Force and moment in the body frame.
    pub wrench: Wrench,
    /// Compression of the nose, left and right struts, in metres.
    pub compression: [f64; 3],
    /// Largest vertical speed of a loaded wheel towards the ground, in m/s.
    pub sink_rate: f64,
    /// Vertical load on all wheels in newtons.
    pub weight: f64,
}

/// Tricycle landing gear with its extension state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LandingGear {
    /// Nose, left main and right main struts.
    pub struts: [Strut; 3],
    extension: f64,
    loads: GearLoads,
}

impl LandingGear {
    /// Tricycle gear for a fighter of about 27 tonnes.
    pub fn new(extended: bool) -> Self {
        let main = |side: f64| Strut {
            contact: DVec3::new(-0.85, side * 1.85, 2.55),
            stiffness: 620_000.0,
            damping: 72_000.0,
            stroke: 0.42,
            steers: false,
            brakes: true,
        };
        Self {
            struts: [
                Strut {
                    contact: DVec3::new(5.3, 0.0, 2.55),
                    stiffness: 210_000.0,
                    damping: 24_000.0,
                    stroke: 0.40,
                    steers: true,
                    brakes: false,
                },
                main(-1.0),
                main(1.0),
            ],
            extension: f64::from(u8::from(extended)),
            loads: GearLoads::default(),
        }
    }

    /// Tricycle gear with other struts, in the order nose, left, right.
    pub fn with_struts(struts: [Strut; 3], extended: bool) -> Self {
        Self {
            struts,
            ..Self::new(extended)
        }
    }

    /// Extension from 0 (up and locked) to 1 (down and locked).
    pub fn extension(&self) -> f64 {
        self.extension
    }

    /// Whether the gear is down and locked.
    pub fn is_down(&self) -> bool {
        self.extension >= DOWN
    }

    /// Loads from the latest step.
    pub fn loads(&self) -> &GearLoads {
        &self.loads
    }

    /// Whether a main wheel carries load.
    pub fn weight_on_wheels(&self) -> bool {
        self.loads.compression[1] > 0.0 || self.loads.compression[2] > 0.0
    }

    /// Height of the centre of mass above the ground when parked, in metres.
    pub fn parked_height(&self, weight: f64) -> f64 {
        let stiffness: f64 = self.struts.iter().map(|strut| strut.stiffness).sum();
        self.struts[1].contact.z - 0.93 * weight / stiffness
    }

    /// Moves the gear and computes the ground loads for one step.
    ///
    /// `controls.gear` selects up or down, `controls.brakes` and
    /// `controls.yaw` work the brakes and the nose wheel. `ground` returns
    /// the surface height at a north and east position. The selector is
    /// ignored on the ground, like the weight-on-wheels lock of a real jet.
    pub fn update(
        &mut self,
        controls: &ControlInputs,
        state: &FlightState,
        ground: impl Fn(f64, f64) -> f64,
        dt: f64,
    ) -> GearLoads {
        let wanted = if controls.gear > 0.5 || self.weight_on_wheels() {
            1.0
        } else {
            0.0
        };
        let step = dt / TRANSIT_TIME;
        self.extension += (wanted - self.extension).clamp(-step, step);
        self.loads = GearLoads::default();
        if !self.is_down() {
            return self.loads;
        }

        let up = state.attitude.conjugate() * DVec3::NEG_Z;
        for (index, strut) in self.struts.iter().enumerate() {
            let wheel = state.position + state.attitude * strut.contact;
            let depth = ground(wheel.x, wheel.y) + wheel.z;
            // The strut works along the body axis; a tilted jet compresses more.
            let compression = depth / up.z.abs().max(0.5);
            if compression <= 0.0 {
                continue;
            }
            // Contact point after compression, and its velocity.
            let arm = strut.contact - DVec3::Z * compression;
            let velocity = state.velocity + state.attitude * state.angular_velocity.cross(arm);
            let load = strut.load(compression, velocity.z);
            let steer = if strut.steers {
                let speed = state.velocity.truncate().length();
                controls.yaw * STEERING_LIMIT / (1.0 + (speed / 11.0).powi(2))
            } else {
                0.0
            };
            let (sin, cos) = steer.sin_cos();
            let mut heading = state.attitude * DVec3::new(cos, sin, 0.0);
            heading.z = 0.0;
            let heading = heading.normalize_or(DVec3::X);
            let side = DVec3::new(-heading.y, heading.x, 0.0);
            let (along, across) = (velocity.dot(heading), velocity.dot(side));

            let brake = if strut.brakes { controls.brakes } else { 0.0 };
            let friction = ROLLING_FRICTION + BRAKE_FRICTION * brake;
            let rolling = -friction * load * (along / 0.15).tanh();
            // Side force builds with slip angle and saturates.
            let slip = across / (along.abs() * 0.11 + 0.35);
            let cornering = -SIDE_FRICTION * load * slip.tanh();
            let force = DVec3::NEG_Z * load + heading * rolling + side * cornering;
            let body = state.attitude.conjugate() * force;
            self.loads.wrench.force += body;
            self.loads.wrench.moment += arm.cross(body);
            self.loads.compression[index] = compression;
            self.loads.sink_rate = self.loads.sink_rate.max(velocity.z);
            self.loads.weight += load;
        }
        self.loads
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn struts_push_harder_with_depth_and_never_pull() {
        let strut = LandingGear::new(true).struts[1];
        assert_eq!(strut.load(-0.1, 3.0), 0.0);
        assert!(strut.load(0.2, 0.0) > 2.0 * strut.load(0.1, 0.0));
        assert!(
            strut.load(0.5, 0.0) > 2.0 * strut.load(0.4, 0.0),
            "bottomed"
        );
        assert_eq!(strut.load(0.05, -4.0), 0.0, "fast rebound");
    }

    #[test]
    fn the_gear_takes_seconds_to_move_and_locks_on_the_ground() {
        let mut gear = LandingGear::new(false);
        let down = ControlInputs {
            gear: 1.0,
            ..ControlInputs::default()
        };
        let state = FlightState {
            position: DVec3::Z * -100.0,
            ..FlightState::default()
        };
        for _ in 0..200 {
            gear.update(&down, &state, |_, _| 0.0, 0.01);
        }
        assert!((0.4..0.7).contains(&gear.extension()));
        for _ in 0..300 {
            gear.update(&down, &state, |_, _| 0.0, 0.01);
        }
        assert!(gear.is_down() && !gear.weight_on_wheels());

        let parked = FlightState {
            position: DVec3::Z * -2.4,
            ..FlightState::default()
        };
        gear.update(&down, &parked, |_, _| 0.0, 0.01);
        assert!(gear.weight_on_wheels());
        for _ in 0..500 {
            gear.update(&ControlInputs::default(), &parked, |_, _| 0.0, 0.01);
        }
        assert!(gear.is_down(), "weight on wheels blocks retraction");
    }

    #[test]
    fn brakes_and_steering_act_through_the_tyres() {
        let state = FlightState {
            position: DVec3::Z * -2.35,
            velocity: DVec3::X * 10.0,
            ..FlightState::default()
        };
        let load = |controls| LandingGear::new(true).update(&controls, &state, |_, _| 0.0, 0.01);
        let free = load(ControlInputs::default());
        let braked = load(ControlInputs {
            brakes: 1.0,
            ..ControlInputs::default()
        });
        assert!(braked.wrench.force.x < 10.0 * free.wrench.force.x);
        let right = load(ControlInputs {
            yaw: 0.5,
            ..ControlInputs::default()
        });
        assert!(right.wrench.moment.z > 0.0, "the nose swings right");
    }
}
