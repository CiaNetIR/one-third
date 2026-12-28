//! Computer pilot that flies basic fighter manoeuvres.
//!
//! The pilot only sees [`Situation`] and only answers with stick, throttle and
//! trigger commands, so it obeys the same flight physics as the player.

use flight_model::{AirData, ControlInputs, FlightState};
use glam::DVec3;

use crate::{Rng, TargetTrack, gun_solution};

/// Speed that gives the tightest sustained turn, in m/s.
const CORNER_SPEED: f64 = 215.0;

/// Current manoeuvre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Manoeuvre {
    /// Fly towards the opponent with lead for the gun or missiles.
    #[default]
    Pursuit,
    /// Turn as hard as possible across an attacker's nose.
    BreakTurn,
    /// Put an incoming missile on the beam and dispense countermeasures.
    MissileDefence,
    /// Dive and accelerate to regain energy.
    Extend,
    /// Avoid the ground or a collision.
    Recover,
    /// Pull up and over a target that is being closed on too fast, to stay behind it.
    HighYoYo,
    /// Dive inside the target's turn to gain speed and cut the corner.
    LowYoYo,
    /// After flying past the target, reverse hard to bring the nose back.
    Scissors,
}

/// Pursuit geometry chosen by [`pursuit_style`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PursuitStyle {
    /// Aim ahead of the target.
    Lead,
    /// Aim at the target.
    Pure,
    /// Aim behind the target, to avoid flying past it.
    Lag,
}

/// Lead, pure or lag pursuit from the angle off the target's tail and the
/// closure rate. Fast closure from behind calls for lag, a large angle off
/// for lead.
pub fn pursuit_style(angle_off: f64, closure: f64, range: f64) -> PursuitStyle {
    if closure > 60.0 && range < 1_800.0 && angle_off < 0.9 {
        PursuitStyle::Lag
    } else if angle_off > 0.6 {
        PursuitStyle::Lead
    } else {
        PursuitStyle::Pure
    }
}

/// Everything the pilot is allowed to know.
#[derive(Debug, Clone, Copy)]
pub struct Situation<'a> {
    /// Own state.
    pub own: &'a FlightState,
    /// Own air data.
    pub air: &'a AirData,
    /// Opponent, when one is tracked.
    pub opponent: Option<&'a TargetTrack>,
    /// Direction of the opponent's nose, in the world frame.
    pub opponent_nose: DVec3,
    /// Nearest missile that is homing on this aircraft.
    pub threat: Option<&'a TargetTrack>,
    /// Lowest clearance above the terrain along the predicted path, in metres.
    pub clearance: f64,
    /// Whether this pilot may press the attack or should hold off.
    pub aggressive: bool,
    /// Whether a missile lock is complete.
    pub missile_locked: bool,
    /// Place of this aircraft among its side's fighters, 0 for the leader.
    /// Wingmen use it to attack from different sides.
    pub slot: usize,
}

/// Commands for one step.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PilotCommands {
    /// Flight controls.
    pub controls: ControlInputs,
    /// Gun trigger.
    pub fire_gun: bool,
    /// Launch one missile.
    pub fire_missile: bool,
    /// Release one countermeasure.
    pub countermeasure: bool,
}

/// Fighter pilot with a skill level in `0..=1`.
#[derive(Debug, Clone, PartialEq)]
pub struct FighterPilot {
    skill: f64,
    rng: Rng,
    manoeuvre: Manoeuvre,
    /// Time left in the current defensive or energy manoeuvre.
    commitment: f64,
    break_side: f64,
    missile_timer: f64,
    flare_timer: f64,
    burst_timer: f64,
}

impl FighterPilot {
    /// Creates a pilot; equal seeds behave identically.
    pub fn new(skill: f64, seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        Self {
            skill: skill.clamp(0.0, 1.0),
            missile_timer: rng.range(4.0, 11.0),
            break_side: if rng.chance(0.5) { 1.0 } else { -1.0 },
            rng,
            manoeuvre: Manoeuvre::Pursuit,
            commitment: 0.0,
            flare_timer: 0.0,
            burst_timer: 0.0,
        }
    }

    /// Current manoeuvre.
    pub fn manoeuvre(&self) -> Manoeuvre {
        self.manoeuvre
    }

    /// Decides the commands for the next `dt` seconds.
    pub fn decide(&mut self, s: &Situation<'_>, dt: f64) -> PilotCommands {
        self.commitment -= dt;
        self.missile_timer -= dt;
        self.flare_timer -= dt;
        self.burst_timer -= dt;
        self.manoeuvre = self.choose(s);

        let own = s.own;
        let speed = s.air.true_airspeed;
        let mut out = PilotCommands::default();
        let mut throttle = 1.0;
        let mut effort = 0.55 + 0.45 * self.skill;
        let heading = own.velocity.normalize_or(own.forward());

        let direction = match self.manoeuvre {
            Manoeuvre::Recover => {
                effort = 1.0;
                let level = DVec3::new(heading.x, heading.y, 0.0).normalize_or(DVec3::X);
                level - DVec3::Z * 0.9
            }
            Manoeuvre::MissileDefence => {
                effort = 1.0;
                let line = s.threat.map_or(DVec3::X, |t| t.position - own.position);
                let line = line.normalize_or(DVec3::X);
                // Beam: perpendicular to the missile's line of sight, slightly down.
                let beam = line.cross(DVec3::Z).normalize_or(DVec3::Y);
                let beam = beam * beam.dot(heading).signum();
                if self.flare_timer <= 0.0 && s.threat.is_some() {
                    out.countermeasure = true;
                    self.flare_timer = self.rng.range(0.45, 1.1) + 0.6 * (1.0 - self.skill);
                }
                throttle = 0.84;
                beam + DVec3::Z * 0.12
            }
            Manoeuvre::BreakTurn => {
                effort = 1.0;
                let across = heading.cross(DVec3::Z).normalize_or(DVec3::Y) * -self.break_side;
                across + heading * 0.15 + DVec3::Z * 0.1
            }
            Manoeuvre::Extend => {
                effort = 0.4;
                let level = DVec3::new(heading.x, heading.y, 0.0).normalize_or(DVec3::X);
                level + DVec3::Z * 0.16
            }
            Manoeuvre::HighYoYo => {
                effort = 0.9;
                throttle = 0.8;
                match s.opponent {
                    // Climb above the target and roll towards it.
                    Some(opponent) => {
                        let to = (opponent.position - own.position).normalize_or(heading);
                        let side = heading.cross(DVec3::Z).normalize_or(DVec3::Y);
                        let turn = side * side.dot(to).signum();
                        to * 0.5 + turn * 0.3 - DVec3::Z * 0.8
                    }
                    None => heading - DVec3::Z * 0.8,
                }
            }
            Manoeuvre::LowYoYo => {
                effort = 0.7;
                throttle = 1.0;
                match s.opponent {
                    // Dive under and inside, then pull up to the target.
                    Some(opponent) => {
                        let to = (opponent.position - own.position).normalize_or(heading);
                        let side = heading.cross(DVec3::Z).normalize_or(DVec3::Y);
                        let turn = side * side.dot(to).signum();
                        to * 0.6 + turn * 0.4 + DVec3::Z * 0.35
                    }
                    None => heading + DVec3::Z * 0.3,
                }
            }
            Manoeuvre::Scissors => {
                effort = 1.0;
                throttle = 0.7;
                let across = heading.cross(DVec3::Z).normalize_or(DVec3::Y) * self.break_side;
                across + heading * 0.05
            }
            Manoeuvre::Pursuit => {
                let (direction, power) = self.pursue(s, &mut out, dt);
                throttle = power;
                direction
            }
        };

        out.controls = steer(own, direction, effort, speed);
        // Hard turns are tightest near corner speed, so shed excess speed.
        let turning = own.forward().angle_between(direction) > 0.45
            && !matches!(self.manoeuvre, Manoeuvre::Extend | Manoeuvre::Recover);
        if turning && speed > CORNER_SPEED {
            throttle = throttle.min(0.55);
        }
        if speed > 340.0 {
            throttle = throttle.min(0.6);
        }
        out.controls.throttle = throttle;
        if (throttle < 0.5 && speed > 170.0) || (turning && speed > CORNER_SPEED + 45.0) {
            out.controls.airbrake = 1.0;
        }
        out
    }

    fn choose(&mut self, s: &Situation<'_>) -> Manoeuvre {
        if s.clearance < 260.0 {
            return Manoeuvre::Recover;
        }
        if let Some(threat) = s.threat {
            let range = threat.position.distance(s.own.position);
            // Less skilled pilots notice missiles later.
            if range < 2_200.0 + 3_000.0 * self.skill {
                return Manoeuvre::MissileDefence;
            }
        }
        if self.commitment > 0.0
            && matches!(
                self.manoeuvre,
                Manoeuvre::BreakTurn
                    | Manoeuvre::Extend
                    | Manoeuvre::HighYoYo
                    | Manoeuvre::LowYoYo
                    | Manoeuvre::Scissors
            )
        {
            return self.manoeuvre;
        }
        if s.air.true_airspeed < 125.0 {
            self.commitment = 3.0;
            return Manoeuvre::Extend;
        }
        if let Some(opponent) = s.opponent {
            let from_opponent = s.own.position - opponent.position;
            let range = from_opponent.length();
            let on_our_tail = s.own.forward().dot(from_opponent) > 0.3 * range
                && s.opponent_nose.dot(from_opponent) > 0.93 * range;
            if on_our_tail && range < 1_800.0 {
                // Turn into the attacker to raise the crossing angle.
                let right = -s.own.velocity.cross(DVec3::Z);
                self.break_side = if right.dot(from_opponent) > 0.0 {
                    -1.0
                } else {
                    1.0
                };
                self.commitment = self.rng.range(1.8, 4.0);
                return Manoeuvre::BreakTurn;
            }
        }
        if let Some(opponent) = s.opponent {
            let offset = opponent.position - s.own.position;
            let range = offset.length().max(1.0);
            let closure = -(opponent.velocity - s.own.velocity).dot(offset) / range;
            let ahead = s.own.forward().dot(offset) / range;
            let behind_target = offset.dot(opponent.velocity.normalize_or(DVec3::X)) > 0.3 * range;
            // Flew past the target: it is behind and close. Reverse.
            if ahead < -0.2 && range < 1_200.0 {
                let right = -s.own.velocity.cross(DVec3::Z);
                self.break_side = if right.dot(offset) > 0.0 { 1.0 } else { -1.0 };
                self.commitment = 2.0 + 1.5 * self.skill;
                return Manoeuvre::Scissors;
            }
            // Closing too fast from behind: go up and over to keep the position.
            if behind_target
                && ahead > 0.5
                && closure > 90.0
                && s.air.true_airspeed >= CORNER_SPEED - 25.0
                && (250.0..1_300.0).contains(&range)
            {
                self.commitment = 2.5;
                return Manoeuvre::HighYoYo;
            }
            // Slow, with the target turning across: dive inside its turn.
            let angle_off = offset.angle_between(opponent.velocity);
            if s.air.true_airspeed < CORNER_SPEED - 25.0
                && (500.0..2_000.0).contains(&range)
                && angle_off > 0.5
            {
                self.commitment = 2.5;
                return Manoeuvre::LowYoYo;
            }
        }
        Manoeuvre::Pursuit
    }

    /// Returns the direction to fly and the throttle, and sets the triggers.
    fn pursue(&mut self, s: &Situation<'_>, out: &mut PilotCommands, dt: f64) -> (DVec3, f64) {
        let own = s.own;
        let Some(opponent) = s.opponent else {
            // Nobody to fight: hold a gentle orbit.
            let ahead = own.forward();
            let side = ahead.cross(DVec3::Z).normalize_or(DVec3::Y);
            let climb = ((-own.position.z - 3_000.0) / 6_000.0).clamp(-0.2, 0.2);
            return (
                DVec3::new(ahead.x, ahead.y, 0.0) - side * 0.35 + DVec3::Z * climb,
                0.75,
            );
        };
        let offset = opponent.position - own.position;
        let range = offset.length().max(1.0);
        let closure = -(opponent.velocity - own.velocity).dot(offset) / range;

        if range < 220.0 && closure > 40.0 {
            // Pass above instead of colliding.
            return (own.forward() - DVec3::Z * 0.6, 0.8);
        }
        if !s.aggressive {
            // Wingmen hold an offset and wait for their turn, each on its own
            // side and height so they do not stack on one line.
            let slot = s.slot as f64;
            let flank = if s.slot % 2 == 0 { 1.0 } else { -1.0 };
            let side = offset.cross(DVec3::Z).normalize_or(DVec3::Y) * flank;
            let spread = 2_200.0 + 500.0 * (slot / 2.0).floor();
            let height = 700.0 + 250.0 * (slot % 3.0);
            let trail = opponent.velocity.normalize_or(DVec3::X) * (300.0 * slot.min(3.0));
            let point = opponent.position + side * spread - DVec3::Z * height - trail;
            return (point - own.position, 0.82);
        }

        let mut direction = offset;
        let angle_off = offset.angle_between(opponent.velocity);
        match pursuit_style(angle_off, closure, range) {
            PursuitStyle::Lag if range >= 1_600.0 || closure > 90.0 => {
                // Aim behind the target.
                direction = opponent.position
                    - opponent.velocity.normalize_or(DVec3::X) * (range * 0.25).min(500.0)
                    - own.position;
            }
            PursuitStyle::Lead if range >= 1_600.0 => {
                direction += opponent.velocity * (range / 700.0).min(5.0);
            }
            _ => {}
        }
        // Attackers on the same target split to either side a little.
        if s.slot > 0 && range > 900.0 {
            let flank = if s.slot % 2 == 0 { 1.0 } else { -1.0 };
            direction += offset.cross(DVec3::Z).normalize_or(DVec3::Y) * flank * 250.0;
        }
        if range < 1_600.0 {
            if let Some(shot) = gun_solution(own.position, own.velocity, opponent, s.air.density) {
                direction = shot.direction * range;
                let error = own.forward().angle_between(shot.direction);
                let tolerance = (0.012 + 0.018 * (1.0 - self.skill)).max(9.0 / range);
                if error < tolerance && range < 950.0 && self.burst_timer <= 0.0 {
                    out.fire_gun = true;
                    if self.rng.chance(dt / 0.7) {
                        self.burst_timer = self.rng.range(0.6, 1.8 - self.skill);
                    }
                }
            }
        } else {
            // Lead pursuit at range.
            direction += opponent.velocity * (range / 900.0).min(4.0);
        }
        if s.missile_locked && self.missile_timer <= 0.0 && (700.0..7_000.0).contains(&range) {
            out.fire_missile = true;
            self.missile_timer = self.rng.range(13.0, 24.0) - 7.0 * self.skill;
        }
        let throttle = if range < 700.0 && closure > 70.0 {
            0.35
        } else if range < 1_500.0 && closure > 130.0 {
            0.7
        } else {
            1.0
        };
        (direction, throttle)
    }
}

/// Stick commands that turn the flight path towards `direction`.
///
/// Rolls the lift vector onto the target and pulls; close to the target
/// direction it levels the wings and uses fine corrections.
pub fn steer(state: &FlightState, direction: DVec3, effort: f64, speed: f64) -> ControlInputs {
    let local = state.attitude.conjugate() * direction.normalize_or(state.forward());
    let off = local.x.clamp(-1.0, 1.0).acos();
    let roll_error = local.y.atan2(-local.z);
    let down = state.attitude.conjugate() * DVec3::Z;
    let mut controls = ControlInputs::default();
    // Reserve energy when slow.
    let energy = ((speed - 90.0) / 110.0).clamp(0.25, 1.0);
    if off > 0.03 {
        // The rate term stops the roll from overshooting.
        controls.roll = (roll_error * 1.1 - state.angular_velocity.x * 0.22).clamp(-1.0, 1.0)
            * (off * 12.0).min(1.0);
        let aligned = roll_error.cos().max(0.0).powi(2);
        controls.pitch = (off * 9.0).min(1.0) * aligned * effort * energy;
        if off > 0.5 && aligned < 0.1 {
            controls.pitch = 0.15 * effort;
        }
    } else {
        let bank = down.y.atan2(down.z);
        controls.roll =
            (local.y * 9.0 - bank * 0.25 - state.angular_velocity.x * 0.15).clamp(-0.6, 0.6);
        controls.pitch = (-local.z * 14.0 - state.angular_velocity.y * 0.3).clamp(-0.4, 0.9);
        controls.yaw = (local.y * 6.0).clamp(-0.5, 0.5);
    }
    controls
}

#[cfg(test)]
mod tests {
    use super::*;
    use flight_model::EntityId;

    fn own() -> FlightState {
        FlightState {
            position: DVec3::Z * -4_000.0,
            velocity: DVec3::X * 260.0,
            ..FlightState::default()
        }
    }

    fn situation<'a>(
        own: &'a FlightState,
        air: &'a AirData,
        opponent: &'a TargetTrack,
    ) -> Situation<'a> {
        Situation {
            own,
            air,
            opponent: Some(opponent),
            opponent_nose: DVec3::X,
            threat: None,
            clearance: 3_000.0,
            aggressive: true,
            missile_locked: false,
            slot: 0,
        }
    }

    fn track(position: DVec3) -> TargetTrack {
        TargetTrack {
            id: EntityId(1),
            position,
            velocity: DVec3::X * 200.0,
            age: 0.0,
        }
    }

    #[test]
    fn pursuit_rolls_towards_the_target_and_shoots_when_aligned() {
        let own = own();
        let air = own.air_data(DVec3::ZERO);
        let mut pilot = FighterPilot::new(1.0, 3);
        let right = track(DVec3::new(2_000.0, 2_000.0, -4_000.0));
        let commands = pilot.decide(&situation(&own, &air, &right), 0.01);
        assert_eq!(pilot.manoeuvre(), Manoeuvre::Pursuit);
        assert!(commands.controls.roll > 0.5 && !commands.fire_gun);
        let ahead = track(DVec3::new(500.0, 0.0, -4_000.0));
        assert!(pilot.decide(&situation(&own, &air, &ahead), 0.01).fire_gun);
    }

    #[test]
    fn an_attacker_at_six_forces_a_break_turn() {
        let own = own();
        let air = own.air_data(DVec3::ZERO);
        let behind = track(DVec3::new(-700.0, 0.0, -4_000.0));
        let mut pilot = FighterPilot::new(0.5, 3);
        let commands = pilot.decide(&situation(&own, &air, &behind), 0.01);
        assert_eq!(pilot.manoeuvre(), Manoeuvre::BreakTurn);
        assert!(commands.controls.roll.abs() > 0.5);
    }

    #[test]
    fn missiles_and_terrain_take_priority() {
        let own = own();
        let air = own.air_data(DVec3::ZERO);
        let ahead = track(DVec3::new(500.0, 0.0, -4_000.0));
        let missile = track(DVec3::new(-1_500.0, 300.0, -4_000.0));
        let mut pilot = FighterPilot::new(0.5, 3);
        let mut s = situation(&own, &air, &ahead);
        s.threat = Some(&missile);
        assert!(pilot.decide(&s, 0.01).countermeasure);
        assert_eq!(pilot.manoeuvre(), Manoeuvre::MissileDefence);
        s.clearance = 50.0;
        pilot.decide(&s, 0.01);
        assert_eq!(pilot.manoeuvre(), Manoeuvre::Recover);
    }
}

#[cfg(test)]
mod tactics_tests {
    use super::*;
    use flight_model::EntityId;

    fn own(speed: f64) -> FlightState {
        FlightState {
            position: DVec3::Z * -4_000.0,
            velocity: DVec3::X * speed,
            ..FlightState::default()
        }
    }

    fn track(position: DVec3, velocity: DVec3) -> TargetTrack {
        TargetTrack {
            id: EntityId(1),
            position,
            velocity,
            age: 0.0,
        }
    }

    fn situation<'a>(
        own: &'a FlightState,
        air: &'a AirData,
        opponent: &'a TargetTrack,
    ) -> Situation<'a> {
        Situation {
            own,
            air,
            opponent: Some(opponent),
            opponent_nose: DVec3::X,
            threat: None,
            clearance: 3_000.0,
            aggressive: true,
            missile_locked: false,
            slot: 0,
        }
    }

    #[test]
    fn pursuit_style_switches_between_lead_lag_and_pure() {
        assert_eq!(pursuit_style(0.1, 120.0, 900.0), PursuitStyle::Lag);
        assert_eq!(pursuit_style(1.2, 0.0, 2_500.0), PursuitStyle::Lead);
        assert_eq!(pursuit_style(0.1, 0.0, 2_500.0), PursuitStyle::Pure);
        assert_eq!(pursuit_style(0.1, 120.0, 3_000.0), PursuitStyle::Pure);
    }

    #[test]
    fn flying_past_the_target_starts_a_scissors_reversal() {
        let own = own(260.0);
        let air = own.air_data(DVec3::ZERO);
        // Target behind and to the side, flying away across, not chasing us.
        let target = track(DVec3::new(-600.0, 300.0, -4_000.0), DVec3::Y * 200.0);
        let mut pilot = FighterPilot::new(0.8, 5);
        let mut s = situation(&own, &air, &target);
        s.opponent_nose = DVec3::Y;
        pilot.decide(&s, 0.01);
        assert_eq!(pilot.manoeuvre(), Manoeuvre::Scissors);
    }

    #[test]
    fn closing_fast_from_behind_starts_a_high_yo_yo() {
        let own = own(340.0);
        let air = own.air_data(DVec3::ZERO);
        let target = track(DVec3::new(800.0, 0.0, -4_000.0), DVec3::X * 200.0);
        let mut pilot = FighterPilot::new(0.8, 5);
        let commands = pilot.decide(&situation(&own, &air, &target), 0.01);
        assert_eq!(pilot.manoeuvre(), Manoeuvre::HighYoYo);
        assert!(commands.controls.pitch.is_finite());
    }

    #[test]
    fn a_slow_fighter_with_the_target_crossing_uses_a_low_yo_yo() {
        let own = own(170.0);
        let air = own.air_data(DVec3::ZERO);
        let target = track(DVec3::new(900.0, 300.0, -4_000.0), DVec3::Y * 200.0);
        let mut pilot = FighterPilot::new(0.8, 5);
        pilot.decide(&situation(&own, &air, &target), 0.01);
        assert_eq!(pilot.manoeuvre(), Manoeuvre::LowYoYo);
    }

    #[test]
    fn ground_recovery_still_overrides_the_new_manoeuvres() {
        let own = own(340.0);
        let air = own.air_data(DVec3::ZERO);
        let target = track(DVec3::new(800.0, 0.0, -4_000.0), DVec3::X * 200.0);
        let mut pilot = FighterPilot::new(0.8, 5);
        let mut s = situation(&own, &air, &target);
        s.clearance = 100.0;
        pilot.decide(&s, 0.01);
        assert_eq!(pilot.manoeuvre(), Manoeuvre::Recover);
    }

    #[test]
    fn wingmen_on_different_slots_take_different_lines() {
        let own = own(250.0);
        let air = own.air_data(DVec3::ZERO);
        let target = track(DVec3::new(3_000.0, 0.0, -4_000.0), DVec3::X * 220.0);
        let mut results = Vec::new();
        for slot in 0..3 {
            let mut pilot = FighterPilot::new(0.6, 9);
            let mut s = situation(&own, &air, &target);
            s.aggressive = false;
            s.slot = slot;
            let c = pilot.decide(&s, 0.01);
            results.push((c.controls.roll, c.controls.pitch));
        }
        assert!(
            results[0] != results[1] || results[1] != results[2],
            "{results:?}"
        );
    }

    #[test]
    fn the_same_seed_gives_the_same_commands() {
        let own = own(300.0);
        let air = own.air_data(DVec3::ZERO);
        let target = track(DVec3::new(800.0, 200.0, -4_000.0), DVec3::X * 200.0);
        let run = || {
            let mut pilot = FighterPilot::new(0.7, 11);
            (0..600)
                .map(|_| pilot.decide(&situation(&own, &air, &target), 1.0 / 120.0))
                .collect::<Vec<_>>()
        };
        assert_eq!(run(), run());
    }
}
