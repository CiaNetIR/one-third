//! Fixtures shared by the workspace integration tests.

use flight_model::{FlightState, MassProperties, RigidBodyModel};
use glam::{DMat3, DVec3};

/// Mass of the test body in kilograms.
pub const TEST_MASS: f64 = 10_000.0;

/// Principal moments of inertia of the test body in kg·m².
pub const TEST_INERTIA: DVec3 = DVec3::new(12_000.0, 75_000.0, 85_000.0);

/// Builds a fighter-sized rigid body in the given state.
///
/// # Panics
///
/// Panics if `state` is not finite, which is a bug in the calling test.
pub fn test_body(state: FlightState) -> RigidBodyModel {
    let mass = MassProperties::new(TEST_MASS, DMat3::from_diagonal(TEST_INERTIA))
        .expect("test mass properties are valid");
    RigidBodyModel::new(state, mass).expect("test state is finite")
}

/// Asserts that two vectors agree within an absolute tolerance.
///
/// # Panics
///
/// Panics when the distance between the vectors exceeds `tolerance`.
pub fn assert_vec_close(actual: DVec3, expected: DVec3, tolerance: f64) {
    assert!(
        actual.distance(expected) <= tolerance,
        "expected {expected:?} ± {tolerance}, got {actual:?}"
    );
}
