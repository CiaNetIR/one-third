//! Hangar aircraft: the X-99 Phantom flies beyond Mach 10.

use flight_model::{ControlInputs, attitude};
use simulation::{Craft, FLEET, PlayerInput, World, fleet, iran};

const STEP: f64 = 1.0 / 120.0;

fn level(world: &World) -> ControlInputs {
    let (_, pitch, roll) = attitude::to_heading_pitch_roll(world.player().state().attitude);
    ControlInputs {
        throttle: 1.0,
        pitch: ((0.02 - pitch) * 2.0).clamp(-0.5, 0.5),
        roll: (-roll).clamp(-0.4, 0.4),
        ..ControlInputs::default()
    }
}

fn top_mach(index: usize, seconds: f64) -> f64 {
    let mut world = World::free_airborne(Craft::Fighter, &iran::AIRPORTS[0], 5);
    world.fit_aircraft(index);
    let mut best: f64 = 0.0;
    let steps = (seconds / STEP) as usize;
    for _ in 0..steps {
        let controls = level(&world);
        world.step(
            &PlayerInput {
                controls,
                ..PlayerInput::default()
            },
            STEP,
        );
        best = best.max(world.player().air.mach);
    }
    best
}

#[test]
fn the_x99_phantom_passes_mach_10() {
    assert!(FLEET[fleet::X99].is_x99());
    let mach = top_mach(fleet::X99, 240.0);
    assert!(mach > 10.0, "X-99 reached Mach {mach:.2}");
}

#[test]
fn a_fighter_stays_far_below_the_x99() {
    let mach = top_mach(6, 240.0);
    assert!(mach < 4.0, "F-5 reached Mach {mach:.2}");
}
