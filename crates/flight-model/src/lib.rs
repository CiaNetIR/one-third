//! Flight dynamics core for AIR DOMINION.
//!
//! This crate is the bottom of the dependency graph and knows nothing about
//! rendering, audio, input devices or the browser.
//!
//! # Conventions
//!
//! * Units are SI: metres, seconds, kilograms, newtons, radians, kelvin.
//! * The world frame is NED: `+X` north, `+Y` east, `+Z` down.
//! * The body frame is FRD: `+X` forward, `+Y` right, `+Z` down.
//! * Attitude quaternions rotate **body vectors into the world frame**.
//! * Simulation state is `f64`; only the renderer narrows to `f32`.

mod aero;
pub mod atmosphere;
pub mod attitude;
mod controls;
mod error;
mod fcs;
mod forces;
mod model;
mod state;

pub use aero::{Airframe, FighterAerodynamics};
pub use controls::ControlInputs;
pub use error::FlightModelError;
pub use fcs::FlightControlSystem;
pub use forces::{ForceAccumulator, Wrench};
pub use model::{
    AeroContext, AerodynamicsModel, FlightModel, MassProperties, NullAerodynamics, RigidBodyModel,
};
pub use state::{AirData, FlightState};

/// Standard gravitational acceleration in m/s².
pub const STANDARD_GRAVITY: f64 = 9.806_65;

/// Fixed simulation step used by the whole game, in seconds (120 Hz).
pub const FIXED_TIMESTEP: f64 = 1.0 / 120.0;

/// Stable identifier for a simulated entity, shared by every crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntityId(pub u32);
