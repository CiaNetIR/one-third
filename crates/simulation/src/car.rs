//! Cars that the player can drive on the ground of the whole map.
//!
//! The model is a bicycle with a sliding rear: steering turns the body, and the
//! tyres pull the velocity back into its direction. It is made for fun with a
//! thumb or a keyboard, but accelerates, brakes and corners like the real cars.

use flight_model::{STANDARD_GRAVITY, attitude};
use glam::{DQuat, DVec2, DVec3};

use crate::iran::{self, Airport};
use crate::{city, terrain};

/// Model of a car.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarKind {
    /// Peugeot 206, a small hatchback.
    Peugeot206,
    /// Peugeot Pars, a saloon.
    Pars,
    /// Foreign sports saloon.
    Sport,
}

/// Measures and performance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CarSpec {
    /// Acceleration from standstill in m/s².
    pub pull: f64,
    /// Top speed in m/s.
    pub top: f64,
    /// Deceleration of the brakes in m/s².
    pub brake: f64,
    /// Sideways acceleration that the tyres hold, in m/s².
    pub grip: f64,
    /// Distance between the axles in metres.
    pub wheelbase: f64,
    /// Half length and half width of the body in metres.
    pub half: (f64, f64),
    /// Radius of a wheel in metres.
    pub wheel: f64,
}

impl CarKind {
    /// Every car, in the order in which they are parked.
    pub const ALL: [Self; 3] = [Self::Peugeot206, Self::Pars, Self::Sport];

    /// Measures and performance.
    pub const fn spec(self) -> CarSpec {
        match self {
            Self::Peugeot206 => CarSpec {
                pull: 4.6,
                top: 50.0,
                brake: 9.0,
                grip: 8.8,
                wheelbase: 2.44,
                half: (1.92, 0.83),
                wheel: 0.29,
            },
            Self::Pars => CarSpec {
                pull: 4.4,
                top: 52.0,
                brake: 9.0,
                grip: 8.4,
                wheelbase: 2.67,
                half: (2.25, 0.86),
                wheel: 0.30,
            },
            Self::Sport => CarSpec {
                pull: 8.8,
                top: 80.0,
                brake: 12.0,
                grip: 11.5,
                wheelbase: 2.86,
                half: (2.40, 0.94),
                wheel: 0.35,
            },
        }
    }

    /// The next car in the list.
    pub fn next(self) -> Self {
        match self {
            Self::Peugeot206 => Self::Pars,
            Self::Pars => Self::Sport,
            Self::Sport => Self::Peugeot206,
        }
    }
}

/// Commands of the driver.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DriveInput {
    /// Steering wheel, from -1 (left) to 1 (right).
    pub steer: f64,
    /// Accelerator, from 0 to 1.
    pub throttle: f64,
    /// Brake, from 0 to 1; reverses once the car stands.
    pub brake: f64,
    /// Handbrake, which lets the rear slide.
    pub handbrake: bool,
    /// Switch the lamps, on the press.
    pub lights: bool,
    /// Take the next car, on the press.
    pub next: bool,
}

/// Position and attitude of a car.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CarPose {
    /// Point on the ground below the middle, in the world frame.
    pub position: DVec3,
    /// Rotation from the body to the world.
    pub attitude: DQuat,
    /// Angle of the front wheels in radians; positive is right.
    pub steer: f64,
    /// Angle by which the wheels have rolled, in radians.
    pub roll: f64,
}

/// A car on the map.
#[derive(Debug, Clone, PartialEq)]
pub struct Car {
    /// Model.
    pub kind: CarKind,
    /// Whether the lamps are on.
    pub lights: bool,
    /// Whether the brakes are on.
    pub braking: bool,
    /// Whether the car goes backwards on purpose.
    pub reversing: bool,
    /// Pose after the last step.
    pub pose: CarPose,
    /// Pose before the last step, for smooth pictures.
    pub previous: CarPose,
    heading: f64,
    /// Velocity to the north and to the east.
    velocity: DVec2,
    /// Lean of the body in a corner and under braking.
    lean: DVec2,
}

impl Car {
    /// Fastest speed backwards in m/s.
    const REVERSE: f64 = 9.0;
    /// Largest angle of the front wheels in radians.
    const LOCK: f64 = 0.58;

    /// Parks a car; the heading is in radians.
    pub fn new(kind: CarKind, north: f64, east: f64, heading: f64) -> Self {
        let pose = CarPose {
            position: DVec3::new(north, east, 0.0),
            attitude: DQuat::IDENTITY,
            steer: 0.0,
            roll: 0.0,
        };
        let mut car = Self {
            kind,
            lights: false,
            braking: false,
            reversing: false,
            pose,
            previous: pose,
            heading,
            velocity: DVec2::ZERO,
            lean: DVec2::ZERO,
        };
        car.settle();
        car.previous = car.pose;
        car
    }

    /// Direction of the bonnet in radians, clockwise from north.
    pub fn heading(&self) -> f64 {
        self.heading
    }

    /// Speed along the body in m/s; negative is backwards.
    pub fn speed(&self) -> f64 {
        self.velocity.dot(DVec2::from_angle(self.heading))
    }

    /// Speed across the body in m/s: how much the car slides.
    pub fn slide(&self) -> f64 {
        self.velocity.dot(DVec2::from_angle(self.heading).perp())
    }

    /// Velocity in the world frame.
    pub fn velocity(&self) -> DVec3 {
        self.velocity.extend(0.0)
    }

    /// Whether the car stands still.
    pub fn is_stopped(&self) -> bool {
        self.velocity.length() < 1.2
    }

    /// Selected gear for the display: -1 is reverse and 0 is neutral.
    pub fn gear(&self) -> i32 {
        let v = self.speed();
        if self.reversing {
            -1
        } else if v < 0.4 {
            0
        } else {
            1 + ((v / self.kind.spec().top).max(0.0).powf(0.8) * 5.0).min(4.9) as i32
        }
    }

    /// Engine speed as a share of its limit.
    pub fn revs(&self) -> f64 {
        let top = self.kind.spec().top;
        let share = (self.speed().abs() / top).powf(0.8) * 5.0;
        if self.reversing {
            0.25 + 0.5 * self.speed().abs() / Self::REVERSE
        } else {
            (0.22 + 0.68 * share.fract() + 0.02 * share).min(1.0)
        }
    }

    /// Stops the car where it stands.
    pub fn stop(&mut self) {
        self.velocity = DVec2::ZERO;
        self.lean = DVec2::ZERO;
        self.reversing = false;
        self.braking = false;
        self.pose.steer = 0.0;
        self.settle();
        self.previous = self.pose;
    }

    /// Whether the body at a place would touch something solid or the sea.
    fn collides(&self, at: DVec2, heading: f64, solid: &impl Fn(f64, f64) -> bool) -> bool {
        let (long, wide) = self.kind.spec().half;
        let ahead = DVec2::from_angle(heading);
        [
            (1.0, 1.0),
            (1.0, -1.0),
            (-1.0, 1.0),
            (-1.0, -1.0),
            (1.0, 0.0),
        ]
        .into_iter()
        .any(|(x, y)| {
            let p = at + ahead * (long * x) + ahead.perp() * (wide * y);
            solid(p.x, p.y)
        })
    }

    /// Advances the car. Returns the speed of a collision in m/s, if any.
    pub fn step(
        &mut self,
        input: &DriveInput,
        solid: impl Fn(f64, f64) -> bool,
        dt: f64,
    ) -> Option<f64> {
        self.previous = self.pose;
        let spec = self.kind.spec();
        let clean = |v: f64, low: f64| {
            if v.is_finite() {
                v.clamp(low, 1.0)
            } else {
                0.0
            }
        };
        let (steer, throttle, brake) = (
            clean(input.steer, -1.0),
            clean(input.throttle, 0.0),
            clean(input.brake, 0.0),
        );
        if input.lights {
            self.lights = !self.lights;
        }
        let v = self.speed();
        // The wheels turn less at speed, so that thumbs can hold a lane.
        let limit = (1.25 * spec.grip * spec.wheelbase / (v * v).max(1.0)).atan();
        let wanted = steer * limit.min(Self::LOCK);
        self.pose.steer += (wanted - self.pose.steer) * (1.0 - (-9.0 * dt).exp());

        let most = spec.grip * if input.handbrake { 1.5 } else { 1.0 } / v.abs().max(1.0);
        let turn = (v / spec.wheelbase * self.pose.steer.tan()).clamp(-most, most);
        let heading = self.heading + turn * dt;

        // Along the body: engine, brakes, air and the slope.
        let ahead = DVec2::from_angle(heading);
        let mut along = self.velocity.dot(ahead);
        let mut across = self.velocity.dot(ahead.perp());
        if along > 0.6 || throttle > 0.05 {
            self.reversing = false;
        } else if brake > 0.05 {
            self.reversing = true;
        } else if along > -0.3 {
            self.reversing = false;
        }
        self.braking = (brake > 0.05 && !self.reversing) || (throttle > 0.05 && along < -0.6);
        let before = along;
        let share = (along / spec.top).max(0.0);
        let mut force = throttle * spec.pull * (1.0 - share.powf(1.6));
        let mut hold = 0.12 + 0.0006 * along * along;
        if self.reversing {
            force = -brake * spec.pull * 0.7 * (1.0 + along / Self::REVERSE).clamp(0.0, 1.0);
        } else {
            hold += brake * spec.brake;
        }
        if self.braking && along < 0.0 {
            hold += spec.brake;
        }
        if input.handbrake {
            hold += 0.45 * spec.brake;
        }
        if throttle < 0.05 && !(self.reversing && brake > 0.05) {
            // Engine braking, and the parking brake once the car stands.
            hold += if along.abs() < 1.0 { 4.0 } else { 1.4 };
        }
        let nose = self.pose.attitude * DVec3::X;
        along += (force + STANDARD_GRAVITY * nose.z) * dt;
        along -= along.signum() * (hold * dt).min(along.abs());
        let grip = if input.handbrake { 1.7 } else { 7.5 };
        across *= (-grip * dt).exp();
        self.velocity = ahead * along + ahead.perp() * across;

        let lean = DVec2::new(
            ((along - before) / dt * 0.0042).clamp(-0.045, 0.045),
            (turn * along * 0.0050).clamp(-0.06, 0.06),
        );
        self.lean += (lean - self.lean) * (1.0 - (-7.0 * dt).exp());

        let here = DVec2::new(self.pose.position.x, self.pose.position.y);
        let next = here + self.velocity * dt;
        let mut crash = None;
        if self.collides(next, heading, &solid) && !self.collides(here, self.heading, &solid) {
            crash = Some(self.velocity.length());
            self.velocity *= -0.22;
        } else {
            self.heading = heading.rem_euclid(std::f64::consts::TAU);
            self.pose.position.x = next.x;
            self.pose.position.y = next.y;
            self.pose.roll = (self.pose.roll + along / spec.wheel * dt).rem_euclid(1.0e4);
        }
        self.settle();
        crash
    }

    /// Puts the wheels on the ground.
    fn settle(&mut self) {
        let spec = self.kind.spec();
        let ahead = DVec2::from_angle(self.heading);
        let (long, wide) = (spec.wheelbase / 2.0, spec.half.1 * 0.9);
        let at = DVec2::new(self.pose.position.x, self.pose.position.y);
        let ground = |x: f64, y: f64| {
            let p = at + ahead * (long * x) + ahead.perp() * (wide * y);
            terrain::surface(p.x, p.y)
        };
        let (fr, fl, br, bl) = (
            ground(1.0, 1.0),
            ground(1.0, -1.0),
            ground(-1.0, 1.0),
            ground(-1.0, -1.0),
        );
        let pitch = ((fr + fl - br - bl) / (4.0 * long)).atan();
        let roll = ((fl + bl - fr - br) / (4.0 * wide)).atan();
        self.pose.position.z = -(fr + fl + br + bl) / 4.0;
        self.pose.attitude = attitude::from_heading_pitch_roll(
            self.heading,
            pitch + self.lean.x,
            roll - self.lean.y,
        );
    }
}

/// Place of the terminal building in the frame of an airport: along the runway
/// and across it, with half its size.
pub const TERMINAL: ((f64, f64), (f64, f64)) = ((680.0, 330.0), (88.0, 26.0));

/// Whether a building of an airport stands at a position.
pub fn airfield_building(north: f64, east: f64) -> bool {
    let (along, across) = iran::nearest_airport(north, east).local(north, east);
    if !(200.0..480.0).contains(&across) || along.abs() > 900.0 {
        return false;
    }
    let within = |place: (f64, f64), half: (f64, f64)| {
        (along - place.0).abs() < half.0 && (across - place.1).abs() < half.1
    };
    // The hangars are open towards the south, so a car can drive in.
    let hangar = (0..6).any(|k| {
        let place = (
            -300.0 + 140.0 * f64::from(k),
            if k % 2 == 0 { 436.0 } else { 440.0 },
        );
        let inside = (across - place.1).abs() < 20.0 && along - place.0 < 27.0;
        within(place, (30.0, 28.5)) && !inside
    });
    let tank = (0..4).any(|k| {
        let (row, column) = (k / 2, k % 2);
        within(
            (
                -520.0 - 26.0 * f64::from(row),
                330.0 + 26.0 * f64::from(column),
            ),
            (10.0, 10.0),
        )
    });
    hangar || tank || within((520.0, 300.0), (10.0, 14.0)) || within(TERMINAL.0, TERMINAL.1)
}

/// Whether a car cannot drive to a position: walls, water or a cliff.
pub(crate) fn is_blocked(north: f64, east: f64) -> bool {
    let ground = terrain::height(north, east);
    ground < 0.25 || airfield_building(north, east) || city::is_inside(north, east, ground + 0.8)
}

/// The three cars behind the terminal of an airport.
#[allow(dead_code)]
pub(crate) fn at_terminal(airport: &Airport) -> [Car; 3] {
    let ((along, across), _) = TERMINAL;
    let heading = (airport.heading + 90.0).to_radians();
    let mut slot = 0.0;
    CarKind::ALL.map(|kind| {
        let (north, east) = airport.world(along - 12.0 + 4.0 * slot, across + 40.0);
        slot += 1.0;
        Car::new(kind, north, east, heading)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1.0 / 120.0;

    fn on_runway(kind: CarKind) -> Car {
        let a = &iran::AIRPORTS[0];
        let (n, e) = a.world(-1_400.0, 0.0);
        Car::new(kind, n, e, a.heading.to_radians())
    }

    fn run(car: &mut Car, input: DriveInput, seconds: f64) {
        for _ in 0..(seconds / DT) as usize {
            car.step(&input, is_blocked, DT);
        }
    }

    #[test]
    fn every_car_accelerates_brakes_and_reverses() {
        let gas = DriveInput {
            throttle: 1.0,
            ..DriveInput::default()
        };
        let stop = DriveInput {
            brake: 1.0,
            ..DriveInput::default()
        };
        let mut speeds = Vec::new();
        for kind in CarKind::ALL {
            let mut car = on_runway(kind);
            run(&mut car, gas, 10.0);
            let fast = car.speed();
            assert!(
                fast > 24.0 && fast < kind.spec().top,
                "{kind:?}: {fast} m/s"
            );
            assert!(car.gear() > 1);
            speeds.push(fast);
            run(&mut car, stop, 0.5);
            assert!(car.braking && car.speed() < fast - 3.0);
            run(&mut car, stop, 12.0);
            assert!(car.reversing && car.gear() == -1);
            assert!((-9.5..-4.0).contains(&car.speed()), "{}", car.speed());
            run(&mut car, DriveInput::default(), 12.0);
            assert!(car.is_stopped());
        }
        assert!(speeds[2] > speeds[0] * 1.3, "the sports car is the fastest");
    }

    #[test]
    fn steering_right_turns_clockwise_and_stays_on_the_ground() {
        let mut car = on_runway(CarKind::Pars);
        let input = DriveInput {
            throttle: 0.4,
            steer: 1.0,
            ..DriveInput::default()
        };
        let before = car.heading();
        run(&mut car, input, 1.5);
        let turned = (car.heading() - before).rem_euclid(std::f64::consts::TAU);
        assert!(turned > 0.2 && turned < 3.0, "{turned}");
        let p = car.pose.position;
        assert!((-p.z - terrain::surface(p.x, p.y)).abs() < 0.2);
        assert!(car.pose.attitude.is_normalized());
    }

    #[test]
    fn walls_stop_a_car_and_hangars_are_open() {
        let a = &iran::AIRPORTS[0];
        let ((along, across), _) = TERMINAL;
        let (n, e) = a.world(along, across - 80.0);
        let mut car = Car::new(CarKind::Sport, n, e, (a.heading + 90.0).to_radians());
        let gas = DriveInput {
            throttle: 1.0,
            ..DriveInput::default()
        };
        let mut hits = 0;
        for _ in 0..600 {
            hits += usize::from(car.step(&gas, is_blocked, DT).is_some());
        }
        let gap = a.local(car.pose.position.x, car.pose.position.y).1;
        assert!(hits > 0 && gap < across, "stopped at {gap}");
        let (n, e) = a.world(-300.0, 436.0);
        assert!(!is_blocked(n, e));
        let (n, e) = a.world(-300.0, 460.0);
        assert!(is_blocked(n, e));
    }

    #[test]
    fn the_cars_wait_on_free_ground_at_every_airport() {
        for airport in iran::airports() {
            for car in at_terminal(airport) {
                let p = car.pose.position;
                assert!(!is_blocked(p.x, p.y), "{}", airport.name);
                assert!(terrain::on_airfield(p.x, p.y), "{}", airport.name);
            }
        }
    }
}
