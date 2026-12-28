//! Fleet balance: parking, takeoff, handling, landing and loadouts.

use combat::Weapon;
use flight_model::{ControlInputs, EntityId, FIXED_TIMESTEP, attitude};
use glam::DVec3;
use simulation::{
    Craft, Event, FLEET, Jet, JetStatus, PlayerInput, Team, World, fleet, iran, terrain,
};

fn input(controls: ControlInputs) -> PlayerInput {
    PlayerInput {
        controls,
        ..PlayerInput::default()
    }
}

/// Representative aircraft: F-16, F-14, Su-35, B-52, B-2, SR-71, X-99.
const REPRESENTATIVE: [usize; 7] = [2, 0, 18, 11, 9, 30, 33];

fn index_of(name: &str) -> usize {
    FLEET
        .iter()
        .position(|plane| plane.name.starts_with(name))
        .unwrap_or_else(|| panic!("{name} is in the hangar"))
}

#[test]
fn every_aircraft_stands_still_on_its_own_gear() {
    for (index, _) in FLEET.iter().enumerate() {
        let mut world = World::free(Craft::Fighter, &iran::AIRPORTS[0], 3);
        world.fit_aircraft(index);
        let start = world.player().state().position;
        let mut bounce = 0.0_f64;
        for _ in 0..(8.0 / FIXED_TIMESTEP) as usize {
            world.step(
                &input(ControlInputs {
                    gear: 1.0,
                    brakes: 1.0,
                    ..ControlInputs::default()
                }),
                FIXED_TIMESTEP,
            );
            bounce = bounce.max(-world.player().state().velocity.z);
        }
        let jet = world.player();
        let drift = jet.state().position.distance(start);
        assert_eq!(jet.status, JetStatus::Alive, "{} parked", FLEET[index].name);
        assert!(
            jet.on_ground(),
            "{} left the ground while parked",
            FLEET[index].name
        );
        assert!(
            drift < 1.0,
            "{} drifted {drift:.2} m while parked",
            FLEET[index].name
        );
        assert!(
            bounce < 0.5,
            "{} bounced at {bounce:.2} m/s while parked",
            FLEET[index].name
        );
        let gear = jet.gear.struts[1];
        assert!(
            gear.stiffness > 0.0 && gear.damping > 0.0,
            "{}",
            FLEET[index].name
        );
    }
}

fn takeoff(index: usize) -> (JetStatus, Option<f64>) {
    let mut world = World::free(Craft::Fighter, &iran::AIRPORTS[0], 3);
    world.fit_aircraft(index);
    let start = world.player().state().position;
    let mut controls = ControlInputs {
        throttle: 1.0,
        flaps: 1.0,
        gear: 1.0,
        ..ControlInputs::default()
    };
    let mut liftoff = None;
    for _ in 0..(120.0 / FIXED_TIMESTEP) as usize {
        let jet = world.player();
        if !jet.is_alive() {
            break;
        }
        let (_, pitch, _) = attitude::to_heading_pitch_roll(jet.state().attitude);
        if jet.air.true_airspeed > 60.0 {
            controls.pitch = ((0.17 - pitch) * 5.0).clamp(-0.4, 0.8);
        }
        if liftoff.is_none() && !jet.on_ground() && jet.height() > 4.0 {
            liftoff = Some(jet.state().position.distance(start));
        }
        if jet.height() > 80.0 {
            break;
        }
        world.step(&input(controls), FIXED_TIMESTEP);
    }
    (
        world.player().status,
        liftoff.filter(|_| world.player().height() > 80.0),
    )
}

#[test]
fn representative_aircraft_take_off_and_climb_away() {
    for index in REPRESENTATIVE {
        let (status, liftoff) = takeoff(index);
        assert_eq!(
            status,
            JetStatus::Alive,
            "{} crashed on takeoff",
            FLEET[index].name
        );
        let distance =
            liftoff.unwrap_or_else(|| panic!("{} did not climb through 80 m", FLEET[index].name));
        assert!(
            distance < 3_200.0,
            "{} lifted off after {distance:.0} m",
            FLEET[index].name
        );
    }
}

fn peak_rate(index: usize, roll: f64, pitch: f64) -> (f64, f64) {
    let mut world = World::free_airborne(Craft::Fighter, &iran::AIRPORTS[0], 3);
    world.fit_aircraft(index);
    let mut peak_roll = 0.0_f64;
    let mut peak_pitch = 0.0_f64;
    for _ in 0..(3.0 / FIXED_TIMESTEP) as usize {
        world.step(
            &input(ControlInputs {
                throttle: 0.8,
                roll,
                pitch,
                ..ControlInputs::default()
            }),
            FIXED_TIMESTEP,
        );
        let w = world.player().state().angular_velocity;
        peak_roll = peak_roll.max(w.x.abs());
        peak_pitch = peak_pitch.max(w.y.abs());
    }
    assert!(
        world.player().is_alive(),
        "{} departed controlled flight",
        FLEET[index].name
    );
    (peak_roll, peak_pitch)
}

#[test]
fn classes_roll_and_pitch_differently() {
    let light = peak_rate(index_of("F-16"), 1.0, 0.0).0;
    let heavy = peak_rate(index_of("F-14"), 1.0, 0.0).0;
    let su = peak_rate(index_of("Su-35"), 1.0, 0.0).0;
    let bomber = peak_rate(index_of("B-52"), 1.0, 0.0).0;
    let b2 = peak_rate(index_of("B-2"), 1.0, 0.0).0;
    assert!(
        light > bomber * 1.3,
        "F-16 roll {light:.2} vs B-52 {bomber:.2}"
    );
    assert!(light > b2 * 1.2, "F-16 roll {light:.2} vs B-2 {b2:.2}");
    assert!(light > heavy, "F-16 roll {light:.2} vs F-14 {heavy:.2}");
    assert!(su > bomber, "Su-35 roll {su:.2} vs B-52 {bomber:.2}");

    let light_pitch = peak_rate(index_of("F-16"), 0.0, 1.0).1;
    let bomber_pitch = peak_rate(index_of("B-52"), 0.0, 1.0).1;
    assert!(
        light_pitch > bomber_pitch,
        "F-16 pitch {light_pitch:.2} vs B-52 {bomber_pitch:.2}"
    );
}

#[test]
fn representative_aircraft_hold_level_flight() {
    for index in REPRESENTATIVE {
        let mut world = World::free_airborne(Craft::Fighter, &iran::AIRPORTS[0], 3);
        world.fit_aircraft(index);
        let start = world.player().height();
        for _ in 0..(20.0 / FIXED_TIMESTEP) as usize {
            let jet = world.player();
            let (_, pitch, roll) = attitude::to_heading_pitch_roll(jet.state().attitude);
            let climb = -jet.state().velocity.z;
            world.step(
                &input(ControlInputs {
                    throttle: 0.75,
                    pitch: (-climb * 0.08 - pitch * 0.6).clamp(-0.4, 0.4),
                    roll: (-roll * 2.0).clamp(-0.5, 0.5),
                    ..ControlInputs::default()
                }),
                FIXED_TIMESTEP,
            );
        }
        let jet = world.player();
        assert!(jet.is_alive(), "{} lost level flight", FLEET[index].name);
        let change = (jet.height() - start).abs();
        assert!(
            change < 600.0,
            "{} changed height by {change:.0} m",
            FLEET[index].name
        );
    }
}

struct Landing {
    status: JetStatus,
    touchdowns: u32,
    sink: f64,
    stopped: bool,
    on_airfield: bool,
}

fn approach_speed(index: usize) -> f64 {
    // Flying wings arrive nose-low when fast, so the B-2 flies a slower final.
    if FLEET[index].name.starts_with("B-2") {
        55.0
    } else {
        74.0
    }
}

fn land(index: usize, speed: f64) -> Landing {
    let jet = Jet::on_final(
        EntityId(0),
        Team::Blue,
        DVec3::new(terrain::airbase::NORTH, terrain::airbase::EAST, 0.0),
        speed,
        3.6,
    );
    let mut world = World::with_player(jet, 1);
    world.fit_aircraft(index);
    let mut touchdown = None;
    let mut touchdowns = 0;
    let mut was_on = false;
    for _ in 0..(120.0 / FIXED_TIMESTEP) as usize {
        let jet = world.player();
        if !jet.is_alive() {
            break;
        }
        let (_, pitch, roll) = attitude::to_heading_pitch_roll(jet.state().attitude);
        let down = jet.state().velocity.z;
        let wanted = if jet.height() < 14.0 { 0.8 } else { 3.6 };
        let controls = if touchdown.is_some() {
            ControlInputs {
                gear: 1.0,
                brakes: 1.0,
                airbrake: 1.0,
                ..ControlInputs::default()
            }
        } else {
            ControlInputs {
                pitch: ((down - wanted) * 0.05 - (pitch - 0.16).max(0.0)).clamp(-0.2, 0.3),
                roll: (-roll * 2.0).clamp(-0.5, 0.5),
                throttle: 0.32,
                flaps: 1.0,
                gear: 1.0,
                ..ControlInputs::default()
            }
        };
        world.step(&input(controls), FIXED_TIMESTEP);
        let on = world.player().on_ground();
        if on && !was_on {
            touchdowns += 1;
        }
        was_on = on;
        for event in world.drain_events() {
            if let Event::Touchdown { sink_rate, .. } = event {
                touchdown.get_or_insert(sink_rate);
            }
        }
        if touchdown.is_some() && world.player().state().velocity.length() < 0.5 {
            break;
        }
    }
    let jet = world.player();
    let p = jet.state().position;
    Landing {
        status: jet.status,
        touchdowns,
        sink: touchdown.unwrap_or(f64::NAN),
        stopped: jet.state().velocity.length() < 0.5,
        on_airfield: terrain::on_airfield(p.x, p.y),
    }
}

#[test]
fn representative_classes_land_and_stop_on_the_airfield() {
    for index in REPRESENTATIVE {
        let speed = approach_speed(index);
        let landing = land(index, speed);
        let name = FLEET[index].name;
        assert_eq!(
            landing.status,
            JetStatus::Alive,
            "{name} crashed on landing at {speed:.0} m/s"
        );
        assert!(landing.touchdowns >= 1, "{name} never touched down");
        assert!(
            landing.touchdowns <= 2,
            "{name} bounced {} times",
            landing.touchdowns - 1
        );
        assert!(
            landing.sink < 7.0,
            "{name} touched down at {:.2} m/s",
            landing.sink
        );
        assert!(landing.stopped, "{name} did not stop");
        assert!(landing.on_airfield, "{name} stopped off the airfield");
    }
}

#[test]
fn fitted_aircraft_carry_their_fleet_loadout() {
    for (index, _) in FLEET.iter().enumerate() {
        let mut world = World::free(Craft::Fighter, &iran::AIRPORTS[0], 3);
        world.fit_aircraft(index);
        let expected = FLEET[index].loadout();
        let jet = world.player();
        assert_eq!(
            jet.loadout().rounds,
            expected.rounds,
            "{}",
            FLEET[index].name
        );
        assert_eq!(
            jet.infrared, expected.infrared,
            "{} infrared",
            FLEET[index].name
        );
        assert_eq!(jet.radar, expected.radar, "{} radar", FLEET[index].name);
        assert_eq!(jet.flares, expected.flares, "{} flares", FLEET[index].name);
        assert_eq!(
            Weapon::remaining(&jet.gun),
            expected.rounds,
            "{} gun",
            FLEET[index].name
        );
    }
}

#[test]
fn rearming_in_free_flight_restores_the_fleet_loadout() {
    for (index, _) in FLEET.iter().enumerate() {
        let expected = FLEET[index].loadout();
        if expected.infrared + expected.radar == 0 {
            continue;
        }
        let mut world = World::free_airborne(Craft::Fighter, &iran::AIRPORTS[0], 3);
        world.fit_aircraft(index);
        // Empty the rails and the dispensers.
        for k in 0..(40.0 / FIXED_TIMESTEP) as usize {
            let jet = world.player();
            if jet.missiles_left() == 0 && jet.flares == 0 {
                break;
            }
            let pulse = k % 30 == 0;
            world.step(
                &PlayerInput {
                    controls: ControlInputs {
                        throttle: 0.8,
                        ..ControlInputs::default()
                    },
                    fire_missile: pulse,
                    switch_weapon: pulse && k % 60 == 0,
                    flares: true,
                    ..PlayerInput::default()
                },
                FIXED_TIMESTEP,
            );
        }
        let jet = world.player();
        assert_eq!(
            jet.missiles_left(),
            0,
            "{} did not expend missiles",
            FLEET[index].name
        );
        for _ in 0..(12.0 / FIXED_TIMESTEP) as usize {
            world.step(
                &input(ControlInputs {
                    throttle: 0.8,
                    ..ControlInputs::default()
                }),
                FIXED_TIMESTEP,
            );
        }
        let jet = world.player();
        assert_eq!(
            jet.infrared, expected.infrared,
            "{} infrared after rearm",
            FLEET[index].name
        );
        assert_eq!(
            jet.radar, expected.radar,
            "{} radar after rearm",
            FLEET[index].name
        );
        assert_eq!(
            jet.flares, expected.flares,
            "{} flares after rearm",
            FLEET[index].name
        );
    }
    let _ = fleet::X99;
}
