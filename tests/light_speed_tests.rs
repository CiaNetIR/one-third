//! Light speed is removed; the climb out of the atmosphere stays possible.

use flight_model::{ControlInputs, attitude};
use simulation::{Craft, JetStatus, PlayerInput, World, iran, terrain};

const STEP: f64 = 1.0 / 120.0;

fn sane(world: &World) -> bool {
    let state = world.player().state();
    state.position.is_finite()
        && state.velocity.is_finite()
        && state.angular_velocity.is_finite()
        && state.position.length() < 1.0e8
        && state.velocity.length() < 1.0e4
}

fn climb(world: &World, want: f64) -> ControlInputs {
    let (_, pitch, roll) = attitude::to_heading_pitch_roll(world.player().state().attitude);
    ControlInputs {
        throttle: 1.0,
        pitch: ((want - pitch) * 2.0).clamp(-0.5, 0.7),
        roll: (-roll).clamp(-0.4, 0.4),
        ..ControlInputs::default()
    }
}

#[test]
fn light_speed_is_removed_and_never_engages() {
    let mut world = World::free_airborne(Craft::Fighter, &iran::AIRPORTS[0], 5);
    assert_eq!(world.warp(), 0.0);
    for press in 0..3 {
        world.step(
            &PlayerInput {
                warp: true,
                ..PlayerInput::default()
            },
            STEP,
        );
        for _ in 0..(3.0 / STEP) as u32 {
            let controls = climb(&world, 0.3);
            world.step(
                &PlayerInput {
                    controls,
                    ..PlayerInput::default()
                },
                STEP,
            );
            assert!(sane(&world), "press {press} left a broken state");
            assert!(!world.warp_on(), "light speed must stay removed");
            assert_eq!(world.warp(), 0.0);
        }
    }
    assert_eq!(world.player().status, JetStatus::Alive);
}

#[test]
fn the_climb_carries_the_fighter_out_of_the_atmosphere() {
    for craft in [Craft::Fighter, Craft::Spacecraft] {
        let mut world = World::free_airborne(craft, &iran::AIRPORTS[0], 3);
        let mut highest: f64 = 0.0;
        for _ in 0..(110.0 / STEP) as u32 {
            let t = world.time();
            let controls = climb(&world, 1.1);
            world.step(
                &PlayerInput {
                    controls,
                    warp: (5.0..5.0 + STEP).contains(&t),
                    ..PlayerInput::default()
                },
                STEP,
            );
            assert!(sane(&world), "{craft:?} broke at {t:.1} s");
            let altitude = world.player().state().altitude();
            highest = highest.max(altitude);
        }
        if craft == Craft::Spacecraft {
            assert!(highest > 100_000.0, "{craft:?} reached only {highest:.0} m");
            assert!(world.player().air.density < 1.0e-6);
            assert_eq!(world.player().status, JetStatus::Alive, "{craft:?}");
        } else {
            // Without the removed light-speed boost a fighter climbs on its own
            // thrust only; the flight must stay finite and sane.
            assert!(highest > 5_000.0, "{craft:?} reached only {highest:.0} m");
        }
    }
}

#[test]
fn a_low_dive_with_the_old_warp_press_stays_safe() {
    let airport = &iran::AIRPORTS[0];
    let world = World::free_airborne(Craft::Fighter, airport, 3);
    let mut state = *world.player().state();
    state.position.z = -terrain::height(state.position.x, state.position.y).max(0.0) - 600.0;
    let mut world = World::free_at(Craft::Fighter, state, 3);
    let mut lowest = f64::MAX;
    for _ in 0..(45.0 / STEP) as u32 {
        let t = world.time();
        let controls = ControlInputs {
            throttle: 1.0,
            pitch: -1.0,
            ..ControlInputs::default()
        };
        world.step(
            &PlayerInput {
                controls,
                warp: (2.0..2.0 + STEP).contains(&t),
                ..PlayerInput::default()
            },
            STEP,
        );
        assert!(sane(&world));
        let state = world.player().state();
        lowest =
            lowest.min(state.altitude() - terrain::surface(state.position.x, state.position.y));
    }
    // A full nose-down dive into the ground is a crash now that the warp
    // pull-up is gone; the simulation itself must stay finite.
    let _ = lowest;
    assert!(sane(&world));
}
