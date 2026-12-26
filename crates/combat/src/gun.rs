//! Rotary cannon and gunnery solution.

use flight_model::{EntityId, STANDARD_GRAVITY};
use glam::DVec3;

use crate::{
    LaunchContext, LaunchEvent, Projectile, Rng, TargetTrack, Weapon, WeaponError, WeaponKind,
    WeaponSpec, intercept_time,
};

/// Six-barrel 20 mm rotary cannon in the class of the M61.
#[derive(Debug, Clone, PartialEq)]
pub struct RotaryCannon {
    spec: WeaponSpec,
    remaining: u32,
    cooldown: f64,
    spin: f64,
    trigger: bool,
    rng: Rng,
}

impl RotaryCannon {
    /// Muzzle velocity in m/s.
    pub const MUZZLE_SPEED: f64 = 1_030.0;
    /// `Cd·A / m` of a 0.1 kg, 20 mm round.
    pub const DRAG_FACTOR: f64 = 8.5e-4;
    /// Time for the barrels to reach full speed, in seconds.
    pub const SPIN_UP: f64 = 0.22;
    /// Standard deviation of the dispersion in radians.
    pub const DISPERSION: f64 = 0.002_2;

    /// Creates a gun with `rounds` rounds that each deal `damage`.
    pub fn new(rounds: u32, damage: f64, seed: u32) -> Self {
        Self {
            spec: WeaponSpec {
                kind: WeaponKind::Cannon,
                mass: 0.1,
                muzzle_speed: Self::MUZZLE_SPEED,
                cycle_time: 0.01,
                damage,
            },
            remaining: rounds,
            cooldown: 0.0,
            spin: 0.0,
            trigger: false,
            rng: Rng::new(seed),
        }
    }

    /// Holds or releases the trigger, which spins the barrels.
    pub fn set_trigger(&mut self, held: bool) {
        self.trigger = held && self.remaining > 0;
    }

    /// Whether rounds are leaving the barrels.
    pub fn is_firing(&self) -> bool {
        self.trigger && self.spin >= 1.0 && self.remaining > 0
    }

    /// Adds rounds up to `capacity`.
    pub fn reload(&mut self, rounds: u32, capacity: u32) {
        self.remaining = (self.remaining + rounds).min(capacity);
    }
}

impl Weapon for RotaryCannon {
    fn spec(&self) -> &WeaponSpec {
        &self.spec
    }

    fn remaining(&self) -> u32 {
        self.remaining
    }

    fn update(&mut self, dt: f64) {
        let direction = if self.trigger { 1.0 } else { -0.5 };
        self.spin = (self.spin + direction * dt / Self::SPIN_UP).clamp(0.0, 1.0);
        // Unspent time carries over, so the average rate does not depend on dt.
        self.cooldown = (self.cooldown - dt).max(-dt);
    }

    fn fire(&mut self, context: &LaunchContext<'_>) -> Result<LaunchEvent, WeaponError> {
        if !context.master_arm {
            return Err(WeaponError::NotArmed);
        }
        if self.remaining == 0 {
            return Err(WeaponError::Empty);
        }
        if self.spin < 1.0 || self.cooldown > 0.0 {
            return Err(WeaponError::NotReady);
        }
        self.remaining -= 1;
        self.cooldown += self.spec.cycle_time;
        let state = context.state;
        let spread = DVec3::new(
            1.0,
            self.rng.normal() * Self::DISPERSION,
            self.rng.normal() * Self::DISPERSION,
        )
        .normalize();
        let muzzle = DVec3::new(3.0, 1.26, -0.6);
        Ok(LaunchEvent {
            shooter: context.shooter,
            weapon: self.spec,
            projectile: Projectile {
                position: state.position + state.attitude * muzzle,
                velocity: state.velocity + state.attitude * spread * self.spec.muzzle_speed,
                drag_factor: Self::DRAG_FACTOR,
            },
            target: None,
        })
    }
}

/// Aim solution for an unguided shot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GunSolution {
    /// Entity the solution is for.
    pub target: EntityId,
    /// Unit vector to point the gun along, in the world frame.
    pub direction: DVec3,
    /// Time of flight in seconds.
    pub time_of_flight: f64,
    /// Distance to the target in metres.
    pub range: f64,
}

/// Computes where to aim so that a round meets a target of constant velocity.
///
/// Accounts for the shooter's own velocity, drag and gravity drop.
pub fn gun_solution(
    position: DVec3,
    velocity: DVec3,
    target: &TargetTrack,
    air_density: f64,
) -> Option<GunSolution> {
    let offset = target.position - position;
    let relative = target.velocity - velocity;
    let k = 0.5 * air_density * RotaryCannon::DRAG_FACTOR;
    let mut speed = RotaryCannon::MUZZLE_SPEED;
    let mut time = intercept_time(offset, relative, speed)?;
    let mut aim = offset;
    for _ in 0..6 {
        // Quadratic drag along the path: s(t) = ln(1 + k·v0·t) / k.
        let launch = velocity + aim.normalize_or_zero() * RotaryCannon::MUZZLE_SPEED;
        let v0 = launch.length();
        let travelled = (k * v0 * time).ln_1p() / k.max(1e-12);
        let lag = launch.normalize_or_zero() * (v0 * time - travelled);
        let drop = DVec3::Z * 0.5 * STANDARD_GRAVITY * time * time;
        aim = offset + relative * time - drop + lag;
        speed = RotaryCannon::MUZZLE_SPEED;
        time = aim.length() / speed;
        if !time.is_finite() || time > 10.0 {
            return None;
        }
    }
    Some(GunSolution {
        target: target.id,
        direction: aim.try_normalize()?,
        time_of_flight: time,
        range: offset.length(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flight_model::FlightState;

    fn shooter() -> FlightState {
        FlightState {
            position: DVec3::Z * -3_000.0,
            velocity: DVec3::X * 240.0,
            ..FlightState::default()
        }
    }

    #[test]
    fn rate_of_fire_is_six_thousand_rounds_per_minute() {
        let mut gun = RotaryCannon::new(500, 10.0, 1);
        let state = shooter();
        let context = LaunchContext {
            shooter: EntityId(1),
            state: &state,
            target: None,
            master_arm: true,
        };
        assert_eq!(gun.fire(&context), Err(WeaponError::NotReady));
        gun.set_trigger(true);
        let dt = 1.0 / 120.0;
        for _ in 0..60 {
            gun.update(dt);
        }
        let mut fired = 0;
        for _ in 0..240 {
            gun.update(dt);
            while gun.fire(&context).is_ok() {
                fired += 1;
            }
        }
        assert!((195..=205).contains(&fired), "{fired} rounds in 2 s");
        assert_eq!(gun.remaining(), 500 - fired);
    }

    #[test]
    fn rounds_drop_and_slow_down() {
        let mut round = Projectile {
            position: DVec3::ZERO,
            velocity: DVec3::X * RotaryCannon::MUZZLE_SPEED,
            drag_factor: RotaryCannon::DRAG_FACTOR,
        };
        for _ in 0..120 {
            round.step(1.225, 1.0 / 120.0);
        }
        assert!(
            (3.0..5.2).contains(&round.position.z),
            "{}",
            round.position.z
        );
        assert!((600.0..800.0).contains(&round.velocity.x));
    }

    #[test]
    fn the_pipper_leads_to_a_hit() {
        let state = shooter();
        let mut target = TargetTrack {
            id: EntityId(2),
            position: DVec3::new(800.0, -150.0, -3_080.0),
            velocity: DVec3::new(180.0, 140.0, -20.0),
            age: 0.0,
        };
        let density = state.air_data(DVec3::ZERO).density;
        let solution = gun_solution(state.position, state.velocity, &target, density).unwrap();
        let mut round = Projectile {
            position: state.position,
            velocity: state.velocity + solution.direction * RotaryCannon::MUZZLE_SPEED,
            drag_factor: RotaryCannon::DRAG_FACTOR,
        };
        let mut closest = f64::INFINITY;
        let dt = 1.0 / 2_000.0;
        for _ in 0..6_000 {
            round.step(density, dt);
            target.position += target.velocity * dt;
            closest = closest.min(round.position.distance(target.position));
        }
        assert!(closest < 3.0, "missed by {closest} m");
    }
}
