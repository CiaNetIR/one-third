//! Takeoff, landing and servicing on the airbase.

use flight_model::{ControlInputs, FIXED_TIMESTEP, attitude, ground_effect};
use glam::DVec3;
use simulation::{Event, Jet, JetStatus, MAX_SINK_RATE, PlayerInput, Stage, Team, World, terrain};

const KNOT: f64 = 1_852.0 / 3_600.0;

fn input(controls: ControlInputs) -> PlayerInput {
    PlayerInput {
        controls,
        ..PlayerInput::default()
    }
}

fn fly(world: &mut World, controls: ControlInputs, seconds: f64) {
    for _ in 0..(seconds / FIXED_TIMESTEP) as usize {
        world.step(&input(controls), FIXED_TIMESTEP);
    }
}

#[test]
fn a_parked_jet_stands_still_on_its_struts() {
    let mut world = World::scramble(1, 0.0);
    assert_eq!(world.bandits_left(), 0);
    let start = world.player().state().position;
    let parked = ControlInputs {
        gear: 1.0,
        brakes: 1.0,
        ..ControlInputs::default()
    };
    fly(&mut world, parked, 5.0);
    let jet = world.player();
    assert!(jet.is_alive() && jet.on_ground());
    assert!(jet.state().position.distance(start) < 1.0);
    assert!(jet.state().velocity.length() < 0.1);
    let weight = jet.mass() * flight_model::STANDARD_GRAVITY;
    assert!((jet.gear.loads().weight / weight - 1.0).abs() < 0.03);
    assert_eq!(world.stage(), Stage::Scramble);
}

#[test]
fn afterburner_takeoff_rotates_lifts_off_and_meets_the_first_wave() {
    let mut world = World::scramble(1, 0.0);
    let start = world.player().state().position;
    let mut controls = ControlInputs {
        throttle: 1.0,
        flaps: 1.0,
        gear: 1.0,
        ..ControlInputs::default()
    };
    let (mut rotation, mut liftoff) = (None, None);
    for _ in 0..(70.0 / FIXED_TIMESTEP) as usize {
        let jet = world.player();
        assert!(jet.is_alive(), "crashed at {} m", jet.height());
        let speed = jet.air.true_airspeed;
        let (_, pitch, _) = attitude::to_heading_pitch_roll(jet.state().attitude);
        if speed > 135.0 * KNOT {
            rotation.get_or_insert(speed);
            controls.pitch = ((0.19 - pitch) * 5.0).clamp(-0.4, 0.8);
        }
        if rotation.is_some() && !jet.on_ground() && liftoff.is_none() {
            liftoff = Some((speed / KNOT, jet.state().position.distance(start)));
        }
        if jet.height() > 60.0 {
            controls.gear = 0.0;
            controls.flaps = 0.0;
        }
        if world.wave() > 0 {
            break;
        }
        world.step(&input(controls), FIXED_TIMESTEP);
    }
    let (knots, roll) = liftoff.expect("the jet never lifted off");
    println!("liftoff at {knots:.0} kt after {roll:.0} m");
    assert!((130.0..190.0).contains(&knots), "liftoff at {knots} kt");
    assert!((250.0..1_300.0).contains(&roll), "ground roll {roll} m");
    assert_eq!(world.wave(), 1, "the climb-out starts the fight");
    assert_eq!(world.player().gear.extension(), 0.0);
}

/// Puts a jet on short final at a sink rate, flares and brakes to a stop.
fn land(sink: f64, flare: bool) -> (JetStatus, f64, f64) {
    let jet = Jet::on_final(
        flight_model::EntityId(0),
        Team::Blue,
        DVec3::new(
            terrain::airbase::NORTH - 1_350.0,
            terrain::airbase::EAST,
            0.0,
        ),
        74.0,
        sink,
    );
    let mut world = World::with_player(jet, 1);
    let mut touchdown = None;
    let mut travelled = 0.0;
    for _ in 0..(60.0 / FIXED_TIMESTEP) as usize {
        let jet = world.player();
        let (_, pitch, roll) = attitude::to_heading_pitch_roll(jet.state().attitude);
        let down = jet.state().velocity.z;
        let wanted = if flare && jet.height() < 14.0 {
            0.8
        } else {
            sink
        };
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
        if touchdown.is_some() {
            travelled += world.player().state().velocity.length() * FIXED_TIMESTEP;
        }
        for event in world.drain_events() {
            if let Event::Touchdown { sink_rate, .. } = event {
                touchdown.get_or_insert(sink_rate);
            }
        }
        if world.player().state().velocity.length() < 0.5 {
            break;
        }
    }
    (
        world.player().status,
        touchdown.unwrap_or(f64::NAN),
        travelled,
    )
}

#[test]
fn a_flared_landing_stops_on_the_runway() {
    let (status, sink_rate, distance) = land(3.6, true);
    println!("touchdown at {sink_rate:.2} m/s, stopped in {distance:.0} m");
    assert_eq!(status, JetStatus::Alive);
    assert!(sink_rate < 3.0, "touchdown at {sink_rate} m/s");
    assert!(
        (300.0..1_800.0).contains(&distance),
        "roll-out {distance} m"
    );
}

#[test]
fn hitting_the_runway_too_hard_breaks_the_jet() {
    let (status, ..) = land(MAX_SINK_RATE + 6.0, false);
    assert_ne!(status, JetStatus::Alive);
}

#[test]
fn ground_effect_fades_within_one_wing_span() {
    let (near_lift, near_drag) = ground_effect(0.1);
    let (far_lift, far_drag) = ground_effect(1.5);
    assert!(near_lift > 0.05 && near_drag > 0.25);
    assert!(far_lift < 0.001 && far_drag < 0.002);
    assert_eq!(ground_effect(f64::INFINITY), (0.0, 0.0));
}

#[test]
fn belly_landings_are_fatal() {
    let mut world = World::new(3, 0.0);
    let dive = ControlInputs {
        pitch: -0.3,
        throttle: 0.6,
        ..ControlInputs::default()
    };
    fly(&mut world, dive, 60.0);
    assert!(!world.player().is_alive());
}
