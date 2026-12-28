//! Game world for AIR DOMINION.
//!
//! This crate wires the flight, systems and combat crates into one mission. It
//! has no platform dependencies: [`World::step`] advances everything by one
//! fixed step, and the browser reads the public state and [`Event`]s to draw
//! and play what happened.

pub mod city;
pub mod iran;
pub mod terrain;

pub mod fleet;
pub mod space;

mod car;
mod craft;
mod jet;
mod world;

pub use car::{Car, CarKind, CarPose, CarSpec, DriveInput, TERMINAL, airfield_building};
pub use craft::Craft;
pub use fleet::{Aircraft, FLEET, ModelStatus, Role};
pub use jet::{Jet, JetStatus, Loadout, MAX_SINK_RATE, STRUCTURE, Team};
pub use world::{Bullet, Event, Flare, HitKind, PlayerInput, RadarWarning, Stage, World, warning};
