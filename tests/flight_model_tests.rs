//! Behavioural tests for the public `flight-model` API.

use std::f64::consts::{FRAC_PI_2, TAU};

use flight_model::{
    ControlInputs, FIXED_TIMESTEP, FlightModel, FlightModelError, FlightState, ForceAccumulator,
    MassProperties, STANDARD_GRAVITY, atmosphere, attitude,
};
use glam::{DMat3, DQuat, DVec3};
use integration_tests::{TEST_INERTIA, TEST_MASS, assert_vec_close, test_body};

#[test]
fn normalizing_a_scaled_quaternion_restores_the_rotation() {
    let rotation = attitude::from_heading_pitch_roll(0.7, 0.2, -0.4);
    let normalized = attitude::normalize(rotation * 37.5).unwrap();
    assert!((normalized.length() - 1.0).abs() < 1e-12);
    assert!(normalized.angle_between(rotation) < 1e-6);
}

#[test]
fn degenerate_quaternions_are_rejected() {
    for q in [
        DQuat::from_xyzw(0.0, 0.0, 0.0, 0.0),
        DQuat::from_xyzw(f64::NAN, 0.0, 0.0, 1.0),
        DQuat::from_xyzw(f64::INFINITY, 0.0, 0.0, 1.0),
    ] {
        assert_eq!(
            attitude::normalize(q),
            Err(FlightModelError::DegenerateQuaternion)
        );
    }
}

#[test]
fn heading_pitch_and_roll_follow_the_documented_signs() {
    let east = attitude::from_heading_pitch_roll(FRAC_PI_2, 0.0, 0.0);
    assert_vec_close(east * DVec3::X, DVec3::Y, 1e-12);

    let nose_up = attitude::from_heading_pitch_roll(0.0, 0.3, 0.0);
    assert!((nose_up * DVec3::X).z < 0.0, "down component must shrink");

    let right_wing_down = attitude::from_heading_pitch_roll(0.0, 0.0, 0.3);
    assert!((right_wing_down * DVec3::Y).z > 0.0);
}

#[test]
fn heading_pitch_roll_round_trips() {
    let (h, p, r) = (5.1, -0.35, 0.9);
    let (heading, pitch, roll) =
        attitude::to_heading_pitch_roll(attitude::from_heading_pitch_roll(h, p, r));
    assert!((heading - h).abs() < 1e-9);
    assert!((pitch - p).abs() < 1e-9);
    assert!((roll - r).abs() < 1e-9);
}

#[test]
fn accumulator_sums_forces_and_offset_moments() {
    let mut loads = ForceAccumulator::new();
    loads.add_force(DVec3::new(100.0, 0.0, 0.0));
    // Lift (up is -Z) one metre ahead of the centre of mass pitches the nose up.
    loads.add_force_at(DVec3::new(0.0, 0.0, -50.0), DVec3::X);
    loads.add_moment(DVec3::new(1.0, 2.0, 3.0));

    let total = loads.total();
    assert_vec_close(total.force, DVec3::new(100.0, 0.0, -50.0), 1e-12);
    assert_vec_close(total.moment, DVec3::new(1.0, 52.0, 3.0), 1e-12);

    loads.clear();
    assert_eq!(loads, ForceAccumulator::new());
}

#[test]
fn world_forces_are_rotated_into_the_body_frame() {
    let heading_east = attitude::from_heading_pitch_roll(FRAC_PI_2, 0.0, 0.0);
    let mut loads = ForceAccumulator::new();
    loads.add_world_force(DVec3::Y * 10.0, heading_east);
    assert_vec_close(loads.total().force, DVec3::X * 10.0, 1e-12);
}

#[test]
fn an_unloaded_body_falls_under_gravity() {
    let mut body = test_body(FlightState::default());
    for _ in 0..120 {
        body.step(&ForceAccumulator::new(), FIXED_TIMESTEP).unwrap();
    }
    assert!((body.state().velocity.z - STANDARD_GRAVITY).abs() < 1e-9);
    // Semi-implicit Euler overshoots ½gt² by ½g·t·dt.
    let expected = 0.5 * STANDARD_GRAVITY * (1.0 + FIXED_TIMESTEP);
    assert!((body.state().position.z - expected).abs() < 1e-9);
}

#[test]
fn lift_equal_to_weight_holds_altitude() {
    let mut body = test_body(FlightState {
        velocity: DVec3::X * 200.0,
        ..FlightState::default()
    });
    let mut loads = ForceAccumulator::new();
    loads.add_force(DVec3::NEG_Z * TEST_MASS * STANDARD_GRAVITY);
    for _ in 0..120 {
        body.step(&loads, FIXED_TIMESTEP).unwrap();
    }
    assert_vec_close(body.state().position, DVec3::X * 200.0, 1e-6);
}

#[test]
fn a_moment_produces_the_expected_angular_rate() {
    let mut body = test_body(FlightState::default());
    let mut loads = ForceAccumulator::new();
    loads.add_moment(DVec3::X * TEST_INERTIA.x);
    body.step(&loads, FIXED_TIMESTEP).unwrap();
    assert_vec_close(
        body.state().angular_velocity,
        DVec3::X * FIXED_TIMESTEP,
        1e-12,
    );
}

#[test]
fn attitude_stays_normalized_through_a_long_roll() {
    let mut body = test_body(FlightState {
        angular_velocity: DVec3::X * TAU,
        ..FlightState::default()
    });
    // Ten seconds at one revolution per second ends where it began.
    for _ in 0..1_200 {
        body.step(&ForceAccumulator::new(), FIXED_TIMESTEP).unwrap();
        assert!((body.state().attitude.length() - 1.0).abs() < 1e-12);
    }
    assert_vec_close(body.state().attitude * DVec3::Y, DVec3::Y, 1e-9);
}

#[test]
fn invalid_steps_leave_the_state_unchanged() {
    let mut body = test_body(FlightState::default());
    let before = *body.state();
    for dt in [0.0, -0.1, f64::INFINITY] {
        assert_eq!(
            body.step(&ForceAccumulator::new(), dt),
            Err(FlightModelError::InvalidTimestep(dt))
        );
    }
    let mut loads = ForceAccumulator::new();
    loads.add_force(DVec3::splat(f64::NAN));
    assert!(body.step(&loads, FIXED_TIMESTEP).is_err());
    assert_eq!(*body.state(), before);
}

#[test]
fn invalid_mass_properties_are_rejected() {
    assert_eq!(
        MassProperties::new(0.0, DMat3::IDENTITY),
        Err(FlightModelError::InvalidMass(0.0))
    );
    assert_eq!(
        MassProperties::new(1.0, DMat3::ZERO),
        Err(FlightModelError::InvalidInertia)
    );
}

#[test]
fn control_inputs_are_clamped_and_nan_safe() {
    let controls = ControlInputs {
        pitch: 4.0,
        roll: f64::NAN,
        throttle: -1.0,
        ..ControlInputs::default()
    }
    .sanitized();
    assert_eq!(controls.pitch, 1.0);
    assert_eq!(controls.roll, 0.0);
    assert_eq!(controls.throttle, 0.0);
}

#[test]
fn atmosphere_matches_published_isa_values() {
    let sea_level = atmosphere::sample(0.0);
    assert!((sea_level.density - 1.225).abs() < 1e-3);
    assert!((sea_level.speed_of_sound - 340.29).abs() < 0.05);

    let tropopause = atmosphere::sample(11_000.0);
    assert!((tropopause.temperature - 216.65).abs() < 1e-9);
    assert!((tropopause.pressure - 22_632.0).abs() < 10.0);
}

#[test]
fn air_data_reports_angle_of_attack_and_sideslip() {
    let state = FlightState {
        velocity: DVec3::new(100.0, 0.0, 10.0),
        ..FlightState::default()
    };
    let air = state.air_data(DVec3::ZERO);
    assert!((air.angle_of_attack - 0.1_f64.atan()).abs() < 1e-12);
    assert_eq!(air.sideslip, 0.0);

    // Wind from the right (blowing toward -Y) produces positive sideslip.
    let gust = state.air_data(DVec3::NEG_Y * 5.0);
    assert!(gust.sideslip > 0.0);

    let parked = FlightState::default().air_data(DVec3::ZERO);
    assert_eq!(parked.angle_of_attack, 0.0);
}
