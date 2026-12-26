//! Checks that data crosses crate boundaries with consistent frames and units.

use aircraft_systems::{RadarContact, SensorTarget, SystemsSnapshot};
use combat::{GuidanceLaw, Projectile, ProportionalNavigation, TargetTrack};
use flight_model::{EntityId, FIXED_TIMESTEP, FlightState, STANDARD_GRAVITY, attitude};
use glam::DVec3;
use renderer::{attitude_to_render, world_to_render};
use ui::{HudTelemetry, RadarDisplay};

#[test]
fn a_target_ahead_is_centred_on_the_scope_and_on_the_mesh_nose() {
    let observer = FlightState {
        position: DVec3::new(500.0, -200.0, -3_000.0),
        attitude: attitude::from_heading_pitch_roll(0.8, 0.1, 0.5),
        ..FlightState::default()
    };
    let target = SensorTarget {
        id: EntityId(9),
        position: observer.position + observer.forward() * 10_000.0,
        velocity: DVec3::ZERO,
        radar_cross_section: 5.0,
    };
    let contact = RadarContact::from_geometry(&observer, &target).unwrap();
    let display = RadarDisplay {
        max_range: 20_000.0,
        max_azimuth: 1.0,
    };
    let blips = display.blips(&[contact], None);
    assert!(blips[0].position.x.abs() < 1e-9);
    assert!((blips[0].position.y - 0.5).abs() < 1e-9);

    let sight_line = world_to_render(target.position - observer.position)
        .normalize()
        .as_vec3();
    let nose = attitude_to_render(observer.attitude) * glam::Vec3::NEG_Z;
    assert!(nose.distance(sight_line) < 1e-5);
}

#[test]
fn hud_heading_and_load_factor_match_the_simulation() {
    let state = FlightState {
        attitude: attitude::from_heading_pitch_roll(270_f64.to_radians(), 0.0, 0.0),
        velocity: DVec3::NEG_Y * 250.0,
        ..FlightState::default()
    };
    let hud = HudTelemetry::new(
        &state,
        &state.air_data(DVec3::ZERO),
        &SystemsSnapshot::default(),
        DVec3::Z * -4.0 * STANDARD_GRAVITY,
    );
    assert!((hud.heading_degrees - 270.0).abs() < 1e-9);
    assert!((hud.load_factor - 4.0).abs() < 1e-12);
    assert!(hud.angle_of_attack_degrees.abs() < 1e-9);
}

#[test]
fn a_guided_missile_reaches_a_crossing_target() {
    let law = ProportionalNavigation {
        gain: 4.0,
        max_acceleration: 40.0 * STANDARD_GRAVITY,
    };
    let mut missile = Projectile {
        position: DVec3::ZERO,
        velocity: DVec3::X * 900.0,
        drag_factor: 0.0,
    };
    let mut target = TargetTrack {
        id: EntityId(3),
        position: DVec3::new(6_000.0, 0.0, -500.0),
        velocity: DVec3::Y * 250.0,
        age: 0.0,
    };
    let mut closest = f64::INFINITY;
    for _ in 0..1_500 {
        let command = law.command(&missile, &target);
        // Cancel gravity, which the guidance law does not model.
        missile.velocity += (command - DVec3::Z * STANDARD_GRAVITY) * FIXED_TIMESTEP;
        missile.step(0.0, FIXED_TIMESTEP);
        target.position += target.velocity * FIXED_TIMESTEP;
        closest = closest.min(missile.position.distance(target.position));
    }
    // One step covers about 7.5 m, so this is a hit within step resolution.
    assert!(closest < 10.0, "closest approach was {closest} m");
}
