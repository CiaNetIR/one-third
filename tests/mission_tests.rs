//! Whole-mission behaviour of the simulated world.

use combat::LockState;
use flight_model::{ControlInputs, FIXED_TIMESTEP};
use simulation::{Event, HitKind, PlayerInput, RadarWarning, Stage, World};

fn cruise() -> PlayerInput {
    PlayerInput {
        controls: ControlInputs {
            throttle: 0.7,
            ..ControlInputs::default()
        },
        ..PlayerInput::default()
    }
}

#[test]
fn a_mission_starts_with_a_squadron_ahead() {
    let mut world = World::new(1, 0.5);
    assert_eq!(world.wave(), 1);
    assert_eq!(world.bandits_left(), 3);
    assert!(matches!(
        world.drain_events()[..],
        [Event::Wave { number: 1 }]
    ));
    let player = world.player().state().position;
    for jet in &world.jets()[1..] {
        let range = jet.state().position.distance(player);
        assert!((5_000.0..11_000.0).contains(&range));
    }
}

#[test]
fn missiles_fly_straight_without_a_lock_and_destroy_a_bandit_with_one() {
    let mut world = World::new(4, 0.0);
    let mut input = cruise();
    input.fire_missile = true;
    world.step(&input, FIXED_TIMESTEP);
    assert_eq!(world.missiles().len(), 1, "a missile needs no lock");
    assert_eq!(world.missiles()[0].1.target, None);
    assert_eq!(world.player().infrared, 3);

    input.fire_missile = false;
    input.switch_weapon = true;
    world.step(&input, FIXED_TIMESTEP);
    input.switch_weapon = false;
    for _ in 0..360 {
        world.step(&input, FIXED_TIMESTEP);
    }
    assert_eq!(world.player().lock.state(), LockState::Locked);
    world.drain_events();
    let mut kills = 0;
    let mut launches = 0;
    for step in 0..6_000 {
        input.fire_missile = step % 480 == 0;
        world.step(&input, FIXED_TIMESTEP);
        for event in world.drain_events() {
            match event {
                Event::Launch { shooter, .. } if shooter == world.player().id => launches += 1,
                Event::Kill {
                    kind: HitKind::Missile,
                    ..
                } => kills += 1,
                _ => {}
            }
        }
    }
    assert!(
        launches >= 1 && kills >= 1,
        "{launches} launches, {kills} kills"
    );
}

#[test]
fn bandits_attack_a_passive_player() {
    let mut world = World::new(9, 1.0);
    let (mut warned, mut hits) = (false, 0);
    for _ in 0..120 * 120 {
        world.step(&cruise(), FIXED_TIMESTEP);
        warned |= matches!(world.radar_warning(), RadarWarning::Missile { .. });
        hits += world
            .drain_events()
            .iter()
            .filter(|e| matches!(e, Event::Hit { victim, .. } if *victim == world.player().id))
            .count();
        if matches!(world.stage(), Stage::GameOver(_)) {
            break;
        }
    }
    assert!(warned, "no missile warning in two minutes");
    assert!(hits > 0, "the player was never hit");
}

#[test]
fn flying_into_the_sea_ends_the_mission() {
    let mut world = World::new(2, 0.0);
    let mut input = cruise();
    input.controls.pitch = -0.4;
    let mut crashed = false;
    for _ in 0..120 * 60 {
        world.step(&input, FIXED_TIMESTEP);
        crashed |= world.drain_events().iter().any(|e| {
            matches!(
                e,
                Event::Kill {
                    kind: HitKind::Ground,
                    ..
                }
            )
        });
        if crashed {
            break;
        }
    }
    assert!(crashed);
    assert!(matches!(world.stage(), Stage::GameOver(_)));
}

/// A computer pilot flies the player's aircraft through several waves. This
/// covers every weapon and catches diverging states and self-crashing bandits.
#[test]
fn computer_pilots_fight_whole_waves_without_leaving_the_envelope() {
    let mut total = 0;
    for seed in 1..=4 {
        let mut world = World::new(seed, 0.6);
        world.set_autopilot(true);
        let (mut shot_down, mut crashed) = (0, 0);
        for _ in 0..120 * 240 {
            world.step(&PlayerInput::default(), FIXED_TIMESTEP);
            for jet in world.jets().iter().filter(|jet| jet.is_alive()) {
                jet.state().validate().unwrap();
                assert!(
                    jet.air.true_airspeed < 900.0,
                    "{} m/s",
                    jet.air.true_airspeed
                );
                assert!(
                    (-6.0..14.0).contains(&jet.load_factor),
                    "{} g",
                    jet.load_factor
                );
            }
            for event in world.drain_events() {
                match event {
                    Event::Kill {
                        kind: HitKind::Ground,
                        ..
                    } => crashed += 1,
                    Event::Kill { .. } => shot_down += 1,
                    _ => {}
                }
            }
        }
        println!(
            "seed {seed}: wave {}, {shot_down} shot down, {crashed} crashed",
            world.wave()
        );
        assert!(shot_down >= 1, "seed {seed}: nobody was shot down");
        total += shot_down;
        assert!(crashed <= shot_down, "seed {seed}: {crashed} crashed");
    }
    assert!(total >= 8, "only {total} shot down in four fights");
}
