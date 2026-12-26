//! Guided missiles, seekers and countermeasures.

use flight_model::{EntityId, FlightState, STANDARD_GRAVITY, atmosphere};
use glam::DVec3;

use crate::{GuidanceLaw, Projectile, ProportionalNavigation, TargetTrack, WeaponKind};

/// Performance of a missile type.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MissileSpec {
    /// Seeker class.
    pub kind: WeaponKind,
    /// Acceleration while the motor burns, in m/s².
    pub boost: f64,
    /// Motor burn time in seconds.
    pub burn_time: f64,
    /// Structural limit on lateral acceleration, in m/s².
    pub max_acceleration: f64,
    /// `Cd·A / m` in m²/kg.
    pub drag_factor: f64,
    /// Half-angle of the lock cone before launch, in radians.
    pub lock_cone: f64,
    /// Seeker gimbal limit in flight, in radians.
    pub gimbal: f64,
    /// Longest lock range in metres.
    pub lock_range: f64,
    /// Time needed to acquire a lock, in seconds.
    pub lock_time: f64,
    /// Proximity fuze radius in metres.
    pub fuze_radius: f64,
    /// Damage at the centre of the blast, in hit points.
    pub damage: f64,
    /// Time until self-destruction, in seconds.
    pub life: f64,
    /// Chance that one countermeasure decoys this seeker.
    pub decoy_chance: f64,
}

impl MissileSpec {
    /// Short-range infrared missile in the class of the AIM-9X.
    pub const INFRARED: Self = Self {
        kind: WeaponKind::InfraredMissile,
        boost: 235.0,
        burn_time: 3.4,
        max_acceleration: 45.0 * STANDARD_GRAVITY,
        drag_factor: 1.1e-4,
        lock_cone: 0.42,
        gimbal: 1.45,
        lock_range: 9_000.0,
        lock_time: 0.9,
        fuze_radius: 9.0,
        damage: 130.0,
        life: 22.0,
        decoy_chance: 0.14,
    };

    /// Medium-range radar missile in the class of the AIM-120.
    pub const RADAR: Self = Self {
        kind: WeaponKind::RadarMissile,
        boost: 165.0,
        burn_time: 6.5,
        max_acceleration: 32.0 * STANDARD_GRAVITY,
        drag_factor: 9.0e-5,
        lock_cone: 0.60,
        gimbal: 1.15,
        lock_range: 26_000.0,
        lock_time: 1.7,
        fuze_radius: 11.0,
        damage: 160.0,
        life: 40.0,
        decoy_chance: 0.09,
    };

    /// Whether `target` is inside the pre-launch cone and range.
    pub fn sees(&self, shooter: &FlightState, target: DVec3) -> bool {
        let offset = target - shooter.position;
        let range = offset.length();
        range > 1.0
            && range <= self.lock_range
            && shooter.forward().dot(offset / range) >= self.lock_cone.cos()
    }
}

/// What happened to a missile during one step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissileOutcome {
    /// Still flying.
    Flying,
    /// The proximity fuze fired on the tracked target.
    Detonated,
    /// The missile ran out of time.
    Expired,
}

/// A missile in flight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Missile {
    /// Performance data.
    pub spec: MissileSpec,
    /// Aircraft that launched it.
    pub shooter: EntityId,
    /// Entity being tracked, if the seeker still has one.
    pub target: Option<EntityId>,
    /// Position and velocity.
    pub body: Projectile,
    /// Seconds since launch.
    pub age: f64,
}

impl Missile {
    /// Time after launch before guidance and fuze become active, in seconds.
    pub const ARMING_TIME: f64 = 0.35;

    /// Launches a missile from `station`, given in the shooter's body frame.
    pub fn launch(
        spec: MissileSpec,
        shooter: EntityId,
        state: &FlightState,
        station: DVec3,
        target: Option<EntityId>,
    ) -> Self {
        Self {
            spec,
            shooter,
            target,
            body: Projectile {
                position: state.position + state.attitude * station,
                velocity: state.velocity + state.forward() * 25.0,
                drag_factor: spec.drag_factor,
            },
            age: 0.0,
        }
    }

    /// Whether the rocket motor is burning.
    pub fn is_burning(&self) -> bool {
        (0.12..self.spec.burn_time).contains(&self.age)
    }

    /// Advances the missile; `track` is the current state of its target.
    pub fn step(&mut self, track: Option<&TargetTrack>, dt: f64) -> MissileOutcome {
        self.age += dt;
        if self.age > self.spec.life {
            return MissileOutcome::Expired;
        }
        let density = atmosphere::sample(-self.body.position.z).density;
        let direction = self.body.velocity.normalize_or(DVec3::X);
        let speed = self.body.velocity.length();
        let mut lateral = DVec3::ZERO;

        if let (Some(track), true) = (track, self.age >= Self::ARMING_TIME) {
            let offset = track.position - self.body.position;
            let in_view = offset
                .try_normalize()
                .is_some_and(|line| direction.dot(line) >= self.spec.gimbal.cos());
            // A target behind the gimbal limit is lost, unless it is so close
            // that the fuze decides.
            if !in_view && offset.length() > 3.0 * self.spec.fuze_radius {
                self.target = None;
            } else if in_view {
                // Fins need dynamic pressure to turn the missile.
                let available =
                    (0.5 * density * speed * speed * 1.5e-3).min(self.spec.max_acceleration);
                let law = ProportionalNavigation {
                    gain: 4.0,
                    max_acceleration: available,
                };
                lateral = law.command(&self.body, track) - DVec3::Z * STANDARD_GRAVITY;
                lateral =
                    (lateral - direction * lateral.dot(direction)).clamp_length_max(available);
                // Turning costs energy.
                let effort = lateral.length() / available.max(1.0);
                self.body.velocity -= direction * 0.09 * effort * lateral.length() * dt;
            }
        }
        if track.is_none() && self.is_burning() {
            // Without a target the fins hold the course against gravity.
            let up = -DVec3::Z * STANDARD_GRAVITY;
            lateral = up - direction * up.dot(direction);
        }
        let boost = if self.is_burning() {
            self.spec.boost
        } else {
            0.0
        };
        self.body.velocity += (lateral + direction * boost) * dt;

        let before = self.body.position;
        self.body.step(density, dt);
        if let (Some(track), true, true) =
            (track, self.target.is_some(), self.age >= Self::ARMING_TIME)
        {
            // Swept test in the target's frame, so nothing is skipped between steps.
            let after = self.body.position - track.velocity * dt;
            if segment_distance(before, after, track.position) <= self.spec.fuze_radius {
                return MissileOutcome::Detonated;
            }
        }
        MissileOutcome::Flying
    }
}

/// Shortest distance from `point` to the segment between `a` and `b`.
pub fn segment_distance(a: DVec3, b: DVec3, point: DVec3) -> f64 {
    let path = b - a;
    let length_squared = path.length_squared();
    if length_squared == 0.0 {
        return a.distance(point);
    }
    let t = ((point - a).dot(path) / length_squared).clamp(0.0, 1.0);
    (a + path * t).distance(point)
}

/// State of a missile lock before launch.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum LockState {
    /// Nothing in the seeker cone.
    #[default]
    Searching,
    /// Acquiring; the value is the progress in `0..1`.
    Acquiring(f64),
    /// Locked and ready to fire.
    Locked,
}

/// Runs the lock timer for the selected target.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LockComputer {
    target: Option<EntityId>,
    elapsed: f64,
    state: LockState,
}

impl LockComputer {
    /// Current state.
    pub fn state(&self) -> LockState {
        self.state
    }

    /// The locked target, once the lock is complete.
    pub fn locked(&self) -> Option<EntityId> {
        self.target.filter(|_| self.state == LockState::Locked)
    }

    /// Clears the lock.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Advances the timer while the target stays inside the cone.
    pub fn update(
        &mut self,
        spec: &MissileSpec,
        shooter: &FlightState,
        target: Option<(EntityId, DVec3)>,
        dt: f64,
    ) {
        let visible = target.filter(|(_, position)| spec.sees(shooter, *position));
        let Some((id, _)) = visible else {
            self.reset();
            return;
        };
        if self.target != Some(id) {
            self.reset();
            self.target = Some(id);
        }
        self.elapsed += dt;
        self.state = if self.elapsed >= spec.lock_time {
            LockState::Locked
        } else {
            LockState::Acquiring(self.elapsed / spec.lock_time)
        };
    }
}

/// Probability that one countermeasure decoys a missile.
///
/// `aspect` is the cosine between the target's nose and the direction from the
/// target to the missile: 1 is head-on, -1 is a tail chase. An afterburner
/// makes the aircraft a brighter target than the flare.
pub fn decoy_probability(spec: &MissileSpec, range: f64, aspect: f64, reheat: f64) -> f64 {
    if !(60.0..=4_500.0).contains(&range) {
        return 0.0;
    }
    match spec.kind {
        WeaponKind::InfraredMissile => {
            let glare = 1.0 - 0.45 * reheat.clamp(0.0, 1.0) * (1.0 - aspect) * 0.5;
            spec.decoy_chance * glare
        }
        // Chaff works best when the target flies across the beam.
        WeaponKind::RadarMissile => spec.decoy_chance * (1.6 - 1.2 * aspect.abs()),
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shooter() -> FlightState {
        FlightState {
            position: DVec3::Z * -4_000.0,
            velocity: DVec3::X * 260.0,
            ..FlightState::default()
        }
    }

    fn engage(spec: MissileSpec, mut track: TargetTrack, turn: DVec3) -> (MissileOutcome, f64) {
        let mut missile =
            Missile::launch(spec, EntityId(1), &shooter(), DVec3::ZERO, Some(track.id));
        let dt = 1.0 / 120.0;
        let mut top_speed: f64 = 0.0;
        loop {
            track.velocity += turn.cross(track.velocity) * dt;
            track.position += track.velocity * dt;
            let current = missile.target.map(|_| track);
            let outcome = missile.step(current.as_ref(), dt);
            top_speed = top_speed.max(missile.body.velocity.length());
            if outcome != MissileOutcome::Flying {
                return (outcome, top_speed);
            }
        }
    }

    fn track(position: DVec3, velocity: DVec3) -> TargetTrack {
        TargetTrack {
            id: EntityId(2),
            position,
            velocity,
            age: 0.0,
        }
    }

    #[test]
    fn both_missiles_hit_a_turning_target() {
        let crossing = track(DVec3::new(3_000.0, 200.0, -4_200.0), DVec3::Y * 220.0);
        for spec in [MissileSpec::INFRARED, MissileSpec::RADAR] {
            let (outcome, top_speed) = engage(spec, crossing, DVec3::Z * 0.15);
            assert_eq!(outcome, MissileOutcome::Detonated, "{:?}", spec.kind);
            assert!((600.0..1_500.0).contains(&top_speed), "{top_speed} m/s");
        }
    }

    #[test]
    fn a_target_outside_the_gimbal_is_lost() {
        let behind = track(DVec3::new(-2_000.0, 0.0, -4_000.0), DVec3::X * -200.0);
        let (outcome, _) = engage(MissileSpec::INFRARED, behind, DVec3::ZERO);
        assert_eq!(outcome, MissileOutcome::Expired);
    }

    #[test]
    fn lock_needs_time_inside_the_cone() {
        let state = shooter();
        let ahead = Some((EntityId(2), state.position + DVec3::X * 3_000.0));
        let mut lock = LockComputer::default();
        lock.update(&MissileSpec::INFRARED, &state, ahead, 0.5);
        assert!(matches!(lock.state(), LockState::Acquiring(_)));
        assert_eq!(lock.locked(), None);
        lock.update(&MissileSpec::INFRARED, &state, ahead, 0.5);
        assert_eq!(lock.locked(), Some(EntityId(2)));
        let abeam = Some((EntityId(2), state.position + DVec3::Y * 3_000.0));
        lock.update(&MissileSpec::INFRARED, &state, abeam, 0.1);
        assert_eq!(lock.state(), LockState::Searching);
    }

    #[test]
    fn countermeasures_depend_on_heat_aspect_and_range() {
        let ir = &MissileSpec::INFRARED;
        let cold = decoy_probability(ir, 1_500.0, -1.0, 0.0);
        let hot = decoy_probability(ir, 1_500.0, -1.0, 1.0);
        assert!(cold > hot && hot > 0.0);
        assert_eq!(decoy_probability(ir, 9_000.0, -1.0, 0.0), 0.0);
        let radar = &MissileSpec::RADAR;
        assert!(
            decoy_probability(radar, 1_500.0, 0.0, 0.0)
                > decoy_probability(radar, 1_500.0, 1.0, 0.0)
        );
    }
}
