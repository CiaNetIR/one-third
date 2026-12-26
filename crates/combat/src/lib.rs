//! Combat rules: weapons, ballistics, guidance, tracking and damage.
//!
//! [`RotaryCannon`] and [`Missile`] are the weapons, [`LockComputer`] runs the
//! seeker lock, [`gun_solution`] drives the lead pipper and [`FighterPilot`]
//! flies the bandits.

mod gun;
mod missile;
mod pilot;
mod rng;

pub use gun::{GunSolution, RotaryCannon, gun_solution};
pub use missile::{
    LockComputer, LockState, Missile, MissileOutcome, MissileSpec, decoy_probability,
    segment_distance,
};
pub use pilot::{FighterPilot, Manoeuvre, PilotCommands, Situation, steer};
pub use rng::Rng;

use std::fmt;

use aircraft_systems::{RadarContact, SystemId};
use flight_model::{EntityId, FlightState, STANDARD_GRAVITY};
use glam::DVec3;

/// Reasons a weapon cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponError {
    /// The master arm switch is off.
    NotArmed,
    /// No rounds or stores remain.
    Empty,
    /// The weapon is still cycling.
    NotReady,
    /// The weapon needs a lock and has none.
    NoLock,
    /// The station number does not exist on this aircraft.
    UnknownStation(u8),
}

impl fmt::Display for WeaponError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotArmed => f.write_str("master arm is off"),
            Self::Empty => f.write_str("no ammunition remaining"),
            Self::NotReady => f.write_str("weapon is cycling"),
            Self::NoLock => f.write_str("weapon requires a target lock"),
            Self::UnknownStation(station) => write!(f, "unknown station {station}"),
        }
    }
}

impl std::error::Error for WeaponError {}

/// Broad weapon class, which selects guidance and HUD symbology.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeaponKind {
    /// Rapid-fire gun.
    Cannon,
    /// Infrared-homing missile.
    InfraredMissile,
    /// Radar-homing missile.
    RadarMissile,
    /// Unguided bomb.
    Bomb,
    /// Unguided rocket.
    Rocket,
}

/// Static description of a weapon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaponSpec {
    /// Weapon class.
    pub kind: WeaponKind,
    /// Mass of one round or store in kilograms.
    pub mass: f64,
    /// Speed added on launch, in m/s.
    pub muzzle_speed: f64,
    /// Minimum time between shots in seconds.
    pub cycle_time: f64,
    /// Damage delivered by a direct hit, in hit points.
    pub damage: f64,
}

/// Inputs available when the trigger is pulled.
#[derive(Debug, Clone, Copy)]
pub struct LaunchContext<'a> {
    /// Aircraft that fires.
    pub shooter: EntityId,
    /// State of the firing aircraft.
    pub state: &'a FlightState,
    /// Locked target, when there is one.
    pub target: Option<&'a TargetTrack>,
    /// Master arm switch.
    pub master_arm: bool,
}

/// A request for the world to spawn a projectile or store.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaunchEvent {
    /// Aircraft that fired.
    pub shooter: EntityId,
    /// Weapon that was released.
    pub weapon: WeaponSpec,
    /// Initial ballistic state.
    pub projectile: Projectile,
    /// Target assigned at launch.
    pub target: Option<EntityId>,
}

/// A weapon fitted to a station.
pub trait Weapon {
    /// Static description.
    fn spec(&self) -> &WeaponSpec;

    /// Rounds or stores remaining.
    fn remaining(&self) -> u32;

    /// Advances cooldowns and seekers.
    fn update(&mut self, dt: f64);

    /// Tries to fire. A refused shot must not consume ammunition.
    fn fire(&mut self, context: &LaunchContext<'_>) -> Result<LaunchEvent, WeaponError>;
}

/// Point-mass projectile with quadratic drag.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projectile {
    /// World-frame position in metres.
    pub position: DVec3,
    /// World-frame velocity in m/s.
    pub velocity: DVec3,
    /// `Cd·A / m` in m²/kg.
    pub drag_factor: f64,
}

impl Projectile {
    /// Advances the projectile through still air of the given density.
    pub fn step(&mut self, air_density: f64, dt: f64) {
        let gravity = DVec3::Z * STANDARD_GRAVITY;
        let drag_rate = 0.5 * air_density * self.drag_factor * self.velocity.length();
        // Drag is implicit so that a large step can never reverse the velocity.
        self.velocity = (self.velocity + gravity * dt) / (1.0 + drag_rate * dt);
        self.position += self.velocity * dt;
    }
}

/// Time until a constant-speed shot can meet a constant-velocity target.
///
/// `offset` and `relative_velocity` are target minus shooter. Returns the
/// earliest non-negative solution, or `None` when the target cannot be reached.
/// Gravity and drag are ignored.
pub fn intercept_time(offset: DVec3, relative_velocity: DVec3, shot_speed: f64) -> Option<f64> {
    let a = relative_velocity.length_squared() - shot_speed * shot_speed;
    let b = 2.0 * offset.dot(relative_velocity);
    let c = offset.length_squared();
    if c == 0.0 {
        return Some(0.0);
    }
    if a.abs() < 1e-9 {
        // Equal speeds: the quadratic collapses to b·t + c = 0.
        return (b < 0.0).then_some(-c / b);
    }
    let discriminant = b * b - 4.0 * a * c;
    if discriminant < 0.0 {
        return None;
    }
    let root = discriminant.sqrt();
    [(-b - root) / (2.0 * a), (-b + root) / (2.0 * a)]
        .into_iter()
        .filter(|t| t.is_finite() && *t >= 0.0)
        .min_by(f64::total_cmp)
}

/// Computes the lateral acceleration a missile should pull.
pub trait GuidanceLaw {
    /// Returns a world-frame acceleration command in m/s².
    fn command(&self, missile: &Projectile, target: &TargetTrack) -> DVec3;
}

/// True proportional navigation, limited by airframe capability.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProportionalNavigation {
    /// Navigation constant, usually between 3 and 5.
    pub gain: f64,
    /// Largest acceleration the airframe can pull, in m/s².
    pub max_acceleration: f64,
}

impl GuidanceLaw for ProportionalNavigation {
    fn command(&self, missile: &Projectile, target: &TargetTrack) -> DVec3 {
        let offset = target.position - missile.position;
        let Some(line_of_sight) = offset.try_normalize() else {
            return DVec3::ZERO;
        };
        let relative_velocity = target.velocity - missile.velocity;
        let closing_speed = -relative_velocity.dot(line_of_sight);
        let sight_line_rate = offset.cross(relative_velocity) / offset.length_squared();
        (sight_line_rate.cross(line_of_sight) * self.gain * closing_speed)
            .clamp_length_max(self.max_acceleration)
    }
}

/// Estimated state of a tracked target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TargetTrack {
    /// Tracked entity.
    pub id: EntityId,
    /// Estimated world-frame position in metres.
    pub position: DVec3,
    /// Estimated world-frame velocity in m/s.
    pub velocity: DVec3,
    /// Seconds since the last supporting detection.
    pub age: f64,
}

/// Turns raw contacts into stable tracks and manages the lock.
pub trait TargetTracker {
    /// Tracks currently held.
    fn tracks(&self) -> &[TargetTrack];

    /// The locked track, if any.
    fn locked(&self) -> Option<&TargetTrack>;

    /// Locks a tracked entity and returns whether it was found.
    fn lock(&mut self, id: EntityId) -> bool;

    /// Fuses new contacts observed from `observer` and ages old tracks.
    fn update(&mut self, observer: &FlightState, contacts: &[RadarContact], dt: f64);
}

/// One hit on an aircraft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// Impact point in the body frame, in metres.
    pub position_body: DVec3,
    /// Damage in hit points.
    pub damage: f64,
}

/// What a hit did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageReport {
    /// System that was hit, when the impact was inside a system zone.
    pub system: Option<SystemId>,
    /// Structural hit points left.
    pub structure_remaining: f64,
    /// Whether the aircraft is destroyed.
    pub destroyed: bool,
}

/// Applies hits to an aircraft.
pub trait DamageModel {
    /// Applies one hit and reports the outcome.
    fn apply(&mut self, hit: &Hit) -> DamageReport;

    /// Whether the aircraft is destroyed.
    fn is_destroyed(&self) -> bool;
}

/// Spherical volume that maps impacts to a system.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageZone {
    /// System inside the volume.
    pub system: SystemId,
    /// Centre in the body frame, in metres.
    pub center: DVec3,
    /// Radius in metres.
    pub radius: f64,
}

/// Damage model with one structural pool and spherical system zones.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneDamageModel {
    structure: f64,
    zones: Vec<DamageZone>,
}

impl ZoneDamageModel {
    /// Creates a model with `structure` hit points.
    pub fn new(structure: f64, zones: Vec<DamageZone>) -> Self {
        Self { structure, zones }
    }
}

impl DamageModel for ZoneDamageModel {
    fn apply(&mut self, hit: &Hit) -> DamageReport {
        self.structure = (self.structure - hit.damage.max(0.0)).max(0.0);
        let system = self
            .zones
            .iter()
            .find(|zone| zone.center.distance(hit.position_body) <= zone.radius)
            .map(|zone| zone.system);
        DamageReport {
            system,
            structure_remaining: self.structure,
            destroyed: self.is_destroyed(),
        }
    }

    fn is_destroyed(&self) -> bool {
        self.structure <= 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intercept_leads_a_crossing_target() {
        let offset = DVec3::X * 1_000.0;
        let velocity = DVec3::Y * 300.0;
        let time = intercept_time(offset, velocity, 1_000.0).unwrap();
        let aim_point = offset + velocity * time;
        assert!((aim_point.length() - 1_000.0 * time).abs() < 1e-6);
    }

    #[test]
    fn a_faster_receding_target_cannot_be_intercepted() {
        assert_eq!(
            intercept_time(DVec3::X * 1_000.0, DVec3::X * 500.0, 400.0),
            None
        );
    }

    #[test]
    fn drag_slows_a_projectile_without_reversing_it() {
        let mut round = Projectile {
            position: DVec3::ZERO,
            velocity: DVec3::X * 1_000.0,
            drag_factor: 0.01,
        };
        round.step(1.225, 10.0);
        assert!(round.velocity.x > 0.0 && round.velocity.x < 1_000.0);
    }

    #[test]
    fn guidance_accelerates_toward_a_crossing_target() {
        let law = ProportionalNavigation {
            gain: 4.0,
            max_acceleration: 300.0,
        };
        let missile = Projectile {
            position: DVec3::ZERO,
            velocity: DVec3::X * 800.0,
            drag_factor: 0.0,
        };
        let mut target = TargetTrack {
            id: EntityId(2),
            position: DVec3::X * 5_000.0,
            velocity: DVec3::Y * 250.0,
            age: 0.0,
        };
        let command = law.command(&missile, &target);
        assert!(command.y > 0.0 && command.x.abs() < 1e-9);

        target.position = DVec3::X * 50.0;
        assert!(law.command(&missile, &target).length() <= 300.0 + 1e-9);
    }

    #[test]
    fn hits_are_attributed_to_the_zone_they_strike() {
        let mut model = ZoneDamageModel::new(
            100.0,
            vec![DamageZone {
                system: SystemId::Powerplant,
                center: DVec3::X * -5.0,
                radius: 1.5,
            }],
        );
        let report = model.apply(&Hit {
            position_body: DVec3::X * -4.0,
            damage: 40.0,
        });
        assert_eq!(report.system, Some(SystemId::Powerplant));
        assert!(!report.destroyed);

        let report = model.apply(&Hit {
            position_body: DVec3::X * 6.0,
            damage: 60.0,
        });
        assert_eq!(report.system, None);
        assert!(report.destroyed);
    }
}
