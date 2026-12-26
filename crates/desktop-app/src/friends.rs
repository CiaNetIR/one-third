//! Aircraft of other players: their models, weapons and effects.

use flight_model::EntityId;
use glam::DVec3;
use simulation::{Event, Jet, JetStatus, Team};

use crate::lan::State;

/// First identifier of a friend; the own world counts up from zero.
const FIRST_ID: u32 = 0x4000_0000;
/// Life of a tracer, a missile and a countermeasure in seconds.
const TRACER_LIFE: f64 = 1.6;
const MISSILE_LIFE: f64 = 7.0;
const FLARE_LIFE: f64 = 4.0;
/// Time a missile burns, in seconds, and its acceleration in m/s².
const BURN: f64 = 4.0;
const THRUST: f64 = 210.0;
/// Time between two visible tracers in seconds.
const TRACER_PACE: f64 = 0.05;

/// One aircraft that somebody else flies.
#[derive(Debug)]
pub(crate) struct Friend {
    pub(crate) id: u8,
    pub(crate) name: String,
    pub(crate) jet: Jet,
    pub(crate) paused: bool,
    last: State,
    /// Time until the next tracer.
    tracer: f64,
}

/// What a round is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Tracer,
    Missile,
    Flare,
}

/// Something that a friend has fired. It is only shown and hits nothing.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Round {
    pub(crate) id: u32,
    pub(crate) kind: Kind,
    pub(crate) position: DVec3,
    pub(crate) velocity: DVec3,
    pub(crate) age: f64,
}

impl Round {
    pub(crate) fn is_burning(&self) -> bool {
        self.kind == Kind::Missile && self.age < BURN
    }

    fn life(&self) -> f64 {
        match self.kind {
            Kind::Tracer => TRACER_LIFE,
            Kind::Missile => MISSILE_LIFE,
            Kind::Flare => FLARE_LIFE,
        }
    }
}

/// Everybody else in the same flight.
#[derive(Debug, Default)]
pub(crate) struct Friends {
    pub(crate) list: Vec<Friend>,
    pub(crate) rounds: Vec<Round>,
    events: Vec<Event>,
    count: u32,
}

impl Friends {
    /// Shows the given aircraft, each with its number and name, after a frame
    /// of `dt` seconds.
    pub(crate) fn follow(&mut self, states: &[(u8, &str, State)], dt: f64) {
        let dt = dt.clamp(0.0, 0.1);
        self.list
            .retain(|friend| states.iter().any(|(id, ..)| *id == friend.id));
        for (id, name, state) in states {
            let known = self.list.iter().position(|friend| {
                // Another aircraft type means a new flight.
                friend.id == *id && friend.jet.craft == state.craft
            });
            let index = known.unwrap_or_else(|| {
                self.list.retain(|friend| friend.id != *id);
                let entity = EntityId(FIRST_ID + u32::from(*id));
                let flight = state.flight;
                self.list.push(Friend {
                    id: *id,
                    name: String::new(),
                    jet: Jet::of_type(state.craft, entity, Team::Blue, flight, 0.5, 1),
                    paused: false,
                    last: *state,
                    tracer: 0.0,
                });
                self.list.len() - 1
            });
            if self.list[index].name != *name {
                (*name).clone_into(&mut self.list[index].name);
            }
            self.advance(index, state, dt);
        }
    }

    fn advance(&mut self, index: usize, state: &State, dt: f64) {
        let friend = &mut self.list[index];
        let jet = &mut friend.jet;
        let (last, id) = (friend.last, jet.id);
        friend.paused = state.paused;
        friend.last = *state;
        jet.follow(state.flight, &state.controls, dt);
        let flight = *jet.state();
        if !state.alive {
            if jet.status == JetStatus::Alive {
                jet.status = JetStatus::Destroyed;
                if last.alive {
                    self.events.push(Event::Explosion {
                        position: flight.position,
                        velocity: flight.velocity * 0.3,
                        size: 2.0,
                    });
                }
            }
            return;
        }
        jet.status = JetStatus::Alive;
        jet.gun.set_trigger(state.gun);
        combat::Weapon::update(&mut jet.gun, dt);
        let firing = jet.gun.is_firing();
        let mut fire = |kind, position: DVec3, velocity| {
            self.count = self.count.wrapping_add(1);
            self.rounds.push(Round {
                id: FIRST_ID + 0x100 + self.count % 0x0100_0000,
                kind,
                position,
                velocity,
                age: 0.0,
            });
        };
        let place = |x, y, z| flight.position + flight.attitude * DVec3::new(x, y, z);
        let ahead = flight.attitude * DVec3::X;
        friend.tracer -= dt;
        if firing && friend.tracer <= 0.0 {
            friend.tracer = TRACER_PACE;
            fire(
                Kind::Tracer,
                place(6.0, 1.26, -0.6),
                flight.velocity + ahead * 1_030.0,
            );
        }
        // Counters wrap around. A step back means that a new flight began, and
        // after a long gap only the last few are shown.
        let fresh = |now: u8, before: u8| Some(now.wrapping_sub(before)).filter(|n| *n < 128);
        let missiles = fresh(state.missiles, last.missiles).map_or(0, |n| n.min(2));
        for k in 0..missiles {
            let side = if (state.missiles ^ k) & 1 == 1 {
                1.0
            } else {
                -1.0
            };
            let position = place(1.0, side * 4.0, 0.9);
            fire(Kind::Missile, position, flight.velocity + ahead * 25.0);
            self.events.push(Event::Launch {
                position,
                shooter: id,
                radar: false,
            });
        }
        for k in 0..fresh(state.flares, last.flares).map_or(0, |n| n.min(3)) {
            let side = if (state.flares ^ k) & 1 == 1 {
                1.0
            } else {
                -1.0
            };
            let position = place(-6.0, side, 0.6);
            let push = flight.attitude * DVec3::new(-15.0, side * 18.0, 22.0);
            fire(Kind::Flare, position, flight.velocity * 0.9 + push);
            self.events.push(Event::Flare {
                position,
                owner: id,
            });
        }
    }

    /// Moves the rounds; returns what happened since the last call.
    pub(crate) fn step(&mut self, dt: f64) -> Vec<Event> {
        for round in &mut self.rounds {
            round.age += dt;
            if round.is_burning() {
                round.velocity += round.velocity.normalize_or_zero() * THRUST * dt;
            }
            if round.kind != Kind::Missile {
                let drag = if round.kind == Kind::Flare { 0.9 } else { 0.35 };
                round.velocity *= (-drag * dt).exp();
                round.velocity.z += flight_model::STANDARD_GRAVITY * dt;
            }
            round.position += round.velocity * dt;
        }
        let ground = |p: DVec3| simulation::terrain::surface(p.x, p.y);
        self.rounds
            .retain(|round| round.age < round.life() && -round.position.z > ground(round.position));
        std::mem::take(&mut self.events)
    }

    /// Aircraft of the others.
    pub(crate) fn jets(&self) -> impl Iterator<Item = &Jet> {
        self.list.iter().map(|friend| &friend.jet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flight_model::{ControlInputs, FlightState};
    use simulation::Craft;

    fn state(missiles: u8) -> State {
        State {
            craft: Craft::Fighter,
            flight: FlightState {
                position: DVec3::new(0.0, 0.0, -9_000.0),
                velocity: DVec3::X * 250.0,
                ..FlightState::default()
            },
            controls: ControlInputs {
                throttle: 1.0,
                gear: 1.0,
                ..ControlInputs::default()
            },
            alive: true,
            gun: false,
            paused: false,
            missiles,
            flares: 0,
        }
    }

    #[test]
    fn a_friend_appears_moves_its_parts_and_leaves() {
        let mut friends = Friends::default();
        for _ in 0..600 {
            friends.follow(&[(3, "شاهین", state(9))], 0.02);
        }
        let friend = &friends.list[0];
        assert_eq!((friend.name.as_str(), friends.list.len()), ("شاهین", 1));
        assert!(friend.jet.engine.reheat() > 0.9, "full afterburner");
        assert!(friend.jet.gear.is_down());
        assert!(friends.rounds.is_empty() && friends.step(0.02).is_empty());
        friends.follow(&[], 0.02);
        assert!(friends.list.is_empty());
    }

    #[test]
    fn shots_are_shown_once_and_fade() {
        let mut friends = Friends::default();
        friends.follow(&[(1, "الف", state(255))], 0.02);
        for _ in 0..5 {
            friends.follow(&[(1, "الف", state(0))], 0.02);
        }
        assert_eq!(friends.rounds.len(), 1, "one missile, over the wrap");
        assert!(matches!(friends.step(0.02)[..], [Event::Launch { .. }]));
        let mut firing = state(0);
        firing.gun = true;
        for _ in 0..50 {
            friends.follow(&[(1, "الف", firing)], 0.02);
        }
        let tracers = friends.rounds.iter().filter(|r| r.kind == Kind::Tracer);
        assert!((8..=20).contains(&tracers.count()));
        for _ in 0..500 {
            let _ = friends.step(0.02);
        }
        assert!(friends.rounds.is_empty());
    }

    #[test]
    fn a_lost_friend_explodes_once() {
        let mut friends = Friends::default();
        friends.follow(&[(1, "الف", state(0))], 0.02);
        let mut lost = state(0);
        lost.alive = false;
        for _ in 0..3 {
            friends.follow(&[(1, "الف", lost)], 0.02);
        }
        assert!(matches!(friends.step(0.02)[..], [Event::Explosion { .. }]));
        friends.follow(&[(1, "الف", state(0))], 0.02);
        assert!(friends.list[0].jet.is_alive(), "a new flight");
        friends.follow(&[(1, "الف", state(4))], 0.02);
        let fired = friends.rounds.len();
        friends.follow(&[(1, "الف", state(0))], 0.02);
        assert_eq!(friends.rounds.len(), fired, "the count began again");
    }
}
