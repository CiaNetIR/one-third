//! Peaceful flights, civil aircraft and the way to the space station.

use aircraft_systems::FuelSystem;
use flight_model::{ControlInputs, attitude};
use glam::DVec3;
use simulation::{Craft, Event, JetStatus, PlayerInput, Stage, World, iran, space};

const STEP: f64 = 1.0 / 120.0;

fn input(controls: ControlInputs) -> PlayerInput {
    PlayerInput {
        controls,
        ..PlayerInput::default()
    }
}

/// Takes off and climbs; returns the seconds until the wheels left the ground.
fn take_off(world: &mut World, pitch: f64, seconds: f64) -> f64 {
    let mut lifted = f64::INFINITY;
    while world.time() < seconds {
        let jet = world.player();
        let (_, now, roll) = attitude::to_heading_pitch_roll(jet.state().attitude);
        let fast = jet.air.true_airspeed
            > if jet.craft == Craft::Airliner {
                74.0
            } else {
                88.0
            };
        let up = !jet.on_ground() && jet.height() > 15.0;
        let controls = ControlInputs {
            throttle: 1.0,
            flaps: f64::from(u8::from(
                world.time() < 60.0 && jet.craft == Craft::Airliner,
            )),
            gear: f64::from(u8::from(!up)),
            pitch: if fast {
                ((pitch - now) * 4.0).clamp(-0.5, 0.8)
            } else {
                0.0
            },
            roll: (-roll * 2.0).clamp(-0.5, 0.5),
            ..ControlInputs::default()
        };
        if up && lifted.is_infinite() {
            lifted = world.time();
        }
        world.step(&input(controls), STEP);
        assert_eq!(
            world.player().status,
            JetStatus::Alive,
            "lost at {:.1} s, height {:.1}, speed {:.1}",
            world.time(),
            world.player().height(),
            world.player().air.true_airspeed
        );
    }
    lifted
}

#[test]
fn nobody_attacks_in_free_flight() {
    for craft in Craft::ALL {
        let mut world = World::free_airborne(craft, &iran::AIRPORTS[0], 5);
        for _ in 0..(120.0 / STEP) as u32 {
            let state = *world.player().state();
            let (_, pitch, roll) = attitude::to_heading_pitch_roll(state.attitude);
            let height = world.player().height();
            let controls = ControlInputs {
                throttle: 0.5,
                pitch: ((3_000.0 - height) * 0.0002 - state.velocity.z.abs() * 0.0 - pitch * 0.6)
                    .clamp(-0.3, 0.6),
                roll: ((0.3 - roll) * 1.5).clamp(-0.4, 0.4),
                ..ControlInputs::default()
            };
            let mut input = input(controls);
            input.fire_gun = true;
            input.fire_missile = true;
            world.step(&input, STEP);
            assert_eq!(
                world.stage(),
                Stage::Free,
                "{craft:?} at {:.0} s",
                world.time()
            );
            assert_eq!(world.jets().len(), 1);
            if craft != Craft::Fighter {
                assert!(world.missiles().is_empty() && world.bullets().is_empty());
            }
        }
        assert_eq!((world.wave(), world.score()), (0, 0));
    }
}

#[test]
fn combat_still_brings_enemies() {
    let world = World::intercept(&iran::AIRPORTS[0], 3, 0.4);
    assert!(world.bandits_left() > 0);
    assert!(!world.is_peaceful());
}

#[test]
fn the_airliner_takes_off_from_every_airport() {
    for airport in &iran::AIRPORTS {
        let mut world = World::free(Craft::Airliner, airport, 1);
        let lifted = take_off(&mut world, 0.15, 75.0);
        assert!(lifted < 50.0, "{}: {lifted:.0} s", airport.name);
        let jet = world.player();
        assert!(
            jet.height() > 150.0,
            "{}: {:.0} m",
            airport.name,
            jet.height()
        );
    }
}

#[test]
fn bushehr_yasuj_and_dehdasht_can_be_reached() {
    let field = |name: &str| {
        iran::AIRPORTS
            .iter()
            .find(|a| a.name.contains(name))
            .expect("the airport exists")
    };
    for (city, from) in [("بوشهر", "بوشهر"), ("یاسوج", "یاسوج"), ("دهدشت", "یاسوج")]
    {
        let place = iran::LANDMARKS
            .iter()
            .find(|l| l.name.ends_with(city))
            .expect("the city is a landmark");
        let start = field(from);
        // Fly a straight line from above the airport to the city.
        let offset = DVec3::new(place.north - start.north, place.east - start.east, 0.0);
        assert!(offset.length() < 25_000.0, "{city} is near {from}");
        let course = offset.y.atan2(offset.x);
        let state = flight_model::FlightState {
            position: DVec3::new(start.north, start.east, -4_200.0),
            velocity: offset.normalize() * 220.0,
            attitude: attitude::from_heading_pitch_roll(course, 0.02, 0.0),
            ..flight_model::FlightState::default()
        };
        let mut world = World::free_at(Craft::Fighter, state, 1);
        let mut reached = false;
        while world.time() < 150.0 && !reached {
            let (_, pitch, roll) = attitude::to_heading_pitch_roll(world.player().state().attitude);
            let controls = ControlInputs {
                throttle: 0.6,
                pitch: ((0.02 - pitch) * 3.0).clamp(-0.4, 0.6),
                roll: (-roll * 2.0).clamp(-0.5, 0.5),
                ..ControlInputs::default()
            };
            world.step(&input(controls), STEP);
            assert!(world.player().is_alive(), "{city}: lost on the way");
            reached = world
                .drain_events()
                .into_iter()
                .any(|event| matches!(event, Event::Landmark { name } if name == place.name));
        }
        assert!(reached, "{city} was not reached from {from}");
    }
}

#[test]
fn the_airliner_handles_like_a_heavy_aircraft() {
    let mut world = World::free_airborne(Craft::Airliner, &iran::AIRPORTS[2], 1);
    let mut top = 0.0_f64;
    for _ in 0..600 {
        let controls = ControlInputs {
            roll: 1.0,
            throttle: 0.7,
            ..ControlInputs::default()
        };
        world.step(&input(controls), STEP);
        top = top.max(world.player().state().angular_velocity.x);
    }
    assert!((0.15..0.7).contains(&top), "{top:.2} rad/s");
}

#[test]
fn the_spacecraft_flies_from_the_runway_to_space() {
    let mut world = World::free(Craft::Spacecraft, &iran::AIRPORTS[0], 1);
    let lifted = take_off(&mut world, 0.35, 40.0);
    assert!(lifted < 25.0, "{lifted:.0} s");
    let mut left = false;
    let mut fastest = 0.0_f64;
    while world.time() < 400.0 && !left {
        let (_, pitch, roll) = attitude::to_heading_pitch_roll(world.player().state().attitude);
        let controls = ControlInputs {
            throttle: 1.0,
            pitch: ((1.15 - pitch) * 2.0).clamp(-0.5, 0.7),
            roll: (-roll).clamp(-0.4, 0.4),
            ..ControlInputs::default()
        };
        world.step(&input(controls), STEP);
        fastest = fastest.max(world.player().air.true_airspeed);
        left = world
            .drain_events()
            .contains(&Event::Space { leaving: true });
    }
    assert!(left, "altitude {:.0}", world.player().state().altitude());
    assert!(world.player().fuel.remaining() > 1_000.0);
    assert!((900.0..2_700.0).contains(&fastest), "{fastest:.0} m/s");
}

#[test]
fn ships_float_in_orbit_and_dock() {
    let mut world = World::orbit(1);
    let start = world.player().state().position;
    for _ in 0..240 {
        world.step(&PlayerInput::default(), STEP);
    }
    let now = *world.player().state();
    assert!((now.position.z - start.z).abs() < 1.0, "free fall");
    let mut docked = false;
    for _ in 0..(240.0 / STEP) as u32 {
        let state = *world.player().state();
        let gap = space::STATION + space::PORT - state.position - DVec3::X * 8.0;
        // Fly along the axis of the port, like a pilot who lines up first.
        let aim = if gap.truncate().length() > 100.0 {
            gap - DVec3::X * 60.0
        } else {
            gap
        };
        let (heading, pitch, _) = attitude::to_heading_pitch_roll(state.attitude);
        let wanted = (gap.length() * 0.08).clamp(4.0, 40.0);
        let speed = state.velocity.length();
        let controls = ControlInputs {
            yaw: ((aim.y / aim.x.max(1.0)).atan() - heading).clamp(-0.5, 0.5),
            pitch: ((-aim.z / aim.x.max(1.0)).atan() - pitch).clamp(-0.5, 0.5),
            throttle: if speed < wanted * 0.6 { 0.12 } else { 0.0 },
            airbrake: ((speed - wanted) * 0.05).clamp(0.0, 0.45),
            ..ControlInputs::default()
        };
        world.step(&input(controls), STEP);
        docked |= world.drain_events().contains(&Event::Docked);
    }
    assert!(
        docked,
        "{:?}",
        world.player().state().position - space::STATION
    );
    assert!(world.is_docked());
    assert!(world.player().state().velocity.length() < 0.5);
}
