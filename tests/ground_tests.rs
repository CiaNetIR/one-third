//! Free fire in a peaceful sky, and changes between the aircraft and a car.

use combat::Weapon;
use flight_model::{ControlInputs, FIXED_TIMESTEP};
use simulation::{CarKind, Craft, DriveInput, Event, PlayerInput, Stage, World, iran};

fn run(world: &mut World, input: &PlayerInput, seconds: f64) {
    for _ in 0..(seconds / FIXED_TIMESTEP) as usize {
        world.step(input, FIXED_TIMESTEP);
    }
}

fn press_enter(world: &mut World) {
    let input = PlayerInput {
        enter: true,
        ..PlayerInput::default()
    };
    world.step(&input, FIXED_TIMESTEP);
}

#[test]
fn the_fighter_fires_freely_in_a_peaceful_sky_and_is_filled_again() {
    let mut world = World::free_airborne(Craft::Fighter, &iran::AIRPORTS[0], 5);
    assert!(world.is_peaceful() && world.is_armed());
    let level = ControlInputs {
        throttle: 0.6,
        ..ControlInputs::default()
    };
    let mut input = PlayerInput {
        controls: level,
        fire_missile: true,
        fire_gun: true,
        flares: true,
        ..PlayerInput::default()
    };
    world.step(&input, FIXED_TIMESTEP);
    assert_eq!(world.missiles().len(), 1);
    input.fire_missile = false;
    run(&mut world, &input, 1.5);
    assert!(!world.bullets().is_empty() && !world.flares().is_empty());
    let mut rearmed = false;
    for step in 0..(40.0 / FIXED_TIMESTEP) as usize {
        input.fire_missile = step % 120 == 0;
        world.step(&input, FIXED_TIMESTEP);
        rearmed |= world.drain_events().contains(&Event::Rearmed);
        if rearmed {
            break;
        }
    }
    let jet = world.player();
    assert!(rearmed && jet.gun.remaining() > 0 && jet.missiles_left() > 0);
    assert_eq!(world.stage(), Stage::Free);
}

#[test]
fn only_the_fighter_is_armed() {
    for craft in [Craft::Airliner, Craft::Spacecraft] {
        let mut world = World::free(craft, &iran::AIRPORTS[0], 5);
        let input = PlayerInput {
            fire_gun: true,
            fire_missile: true,
            flares: true,
            ..PlayerInput::default()
        };
        run(&mut world, &input, 1.0);
        assert!(!world.is_armed());
        assert!(world.bullets().is_empty() && world.missiles().is_empty());
        assert!(world.flares().is_empty());
    }
}

#[test]
fn the_player_drives_a_car_and_returns_to_the_aircraft() {
    for craft in Craft::ALL {
        for name in ["مهرآباد تهران", "پایگاه بوشهر", "یاسوج"] {
            let airport = iran::AIRPORTS.iter().find(|a| a.name == name);
            let airport = airport.expect("the airport exists");
            let mut world = World::free(craft, airport, 5);
            run(&mut world, &PlayerInput::default(), 1.0);
            let parked = world.player().state().position;
            press_enter(&mut world);
            let kind = world.driving().expect("the player sits in a car").kind;
            assert!(world.drain_events().contains(&Event::EnteredCar { kind }));
            let mut input = PlayerInput {
                controls: ControlInputs {
                    throttle: 1.0,
                    ..ControlInputs::default()
                },
                fire_gun: true,
                drive: DriveInput {
                    throttle: 1.0,
                    ..DriveInput::default()
                },
                ..PlayerInput::default()
            };
            run(&mut world, &input, 6.0);
            let car = world.driving().expect("still in the car");
            assert!(car.speed() > 12.0, "{name}: {} m/s", car.speed());
            assert!(world.bullets().is_empty(), "nobody shoots from a car");
            assert!(world.player().state().position.distance(parked) < 0.5);

            // Nobody jumps out of a moving car.
            press_enter(&mut world);
            assert!(world.driving().is_some());
            assert!(world.drain_events().contains(&Event::MustStop));
            input.drive = DriveInput {
                brake: 1.0,
                ..DriveInput::default()
            };
            while world.driving().is_some_and(|car| !car.is_stopped()) {
                world.step(&input, FIXED_TIMESTEP);
            }
            press_enter(&mut world);
            assert!(world.driving().is_none() && world.player().is_alive());
            assert!(world.drain_events().contains(&Event::LeftCar));
        }
    }
}

#[test]
fn the_next_car_is_one_press_away() {
    let mut world = World::free(Craft::Fighter, &iran::AIRPORTS[0], 5);
    run(&mut world, &PlayerInput::default(), 1.0);
    press_enter(&mut world);
    let next = PlayerInput {
        drive: DriveInput {
            next: true,
            ..DriveInput::default()
        },
        ..PlayerInput::default()
    };
    let mut seen = Vec::new();
    for _ in 0..3 {
        seen.push(world.driving().expect("in a car").kind);
        world.step(&next, FIXED_TIMESTEP);
    }
    for kind in CarKind::ALL {
        assert!(seen.contains(&kind), "{kind:?}");
    }
}

#[test]
fn nobody_steps_out_in_flight() {
    let mut world = World::free_airborne(Craft::Fighter, &iran::AIRPORTS[0], 5);
    assert!(!world.can_change_vehicle());
    press_enter(&mut world);
    assert!(world.driving().is_none());
    assert!(world.drain_events().contains(&Event::MustStop));
}
