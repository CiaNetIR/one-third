//! Prints the course of a computer-against-computer mission.
//!
//! Run with `cargo run --release -p simulation --example dogfight -- 1 120`.

use flight_model::FIXED_TIMESTEP;
use simulation::{Event, PlayerInput, World};

fn main() {
    let mut arguments = std::env::args().skip(1);
    let seed = arguments.next().and_then(|a| a.parse().ok()).unwrap_or(1);
    let seconds: u32 = arguments.next().and_then(|a| a.parse().ok()).unwrap_or(120);
    let mut world = World::new(seed, 0.6);
    world.set_autopilot(true);
    for step in 0..seconds * 120 {
        world.step(&PlayerInput::default(), FIXED_TIMESTEP);
        for event in world.drain_events() {
            if matches!(
                event,
                Event::Kill { .. }
                    | Event::Launch { .. }
                    | Event::Wave { .. }
                    | Event::Decoyed { .. }
            ) {
                println!("{:6.1}  {event:?}", world.time());
            }
        }
        if step % 360 == 0 {
            for jet in world.jets() {
                let state = jet.state();
                let target = world
                    .jets()
                    .iter()
                    .find(|other| Some(other.id) == jet.target);
                let (range, off) = target.map_or((0.0, 0.0), |other| {
                    let offset = other.state().position - state.position;
                    (
                        offset.length(),
                        state.forward().angle_between(offset).to_degrees(),
                    )
                });
                println!(
                    "{:6.1}  #{:<3} {:?} {:4.0} m/s  {:5.0} m  {:4.1} g  aoa {:4.1}  hp {:3.0}  fl {:2}  -> {range:6.0} m, {off:4.0} deg off",
                    world.time(),
                    jet.id.0,
                    jet.pilot.manoeuvre(),
                    jet.air.true_airspeed,
                    state.altitude(),
                    jet.load_factor,
                    jet.air.angle_of_attack.to_degrees(),
                    jet.structure,
                    jet.flares,
                );
            }
        }
    }
}
