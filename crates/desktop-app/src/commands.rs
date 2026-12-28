//! What the player wants, independent of the input device.

use simulation::DriveInput;

/// Pilot commands of one frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Controls {
    pub(crate) pitch: f64,
    pub(crate) roll: f64,
    pub(crate) yaw: f64,
    pub(crate) throttle: f64,
    pub(crate) gun: bool,
    pub(crate) flares: bool,
    pub(crate) airbrake: bool,
    pub(crate) brakes: bool,
    pub(crate) missile: bool,
    pub(crate) target: bool,
    pub(crate) weapon: bool,
    pub(crate) gear: bool,
    pub(crate) flaps: bool,
    pub(crate) camera: bool,
    /// Change between the aircraft and a car.
    pub(crate) enter: bool,
    /// Commands for a car.
    pub(crate) drive: DriveInput,
    /// Switch light speed on or off, on the press.
    pub(crate) warp: bool,
    /// Camera turn in radians: right and up.
    pub(crate) look: (f32, f32),
}

/// Menu commands of one frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Menu {
    pub(crate) up: bool,
    pub(crate) down: bool,
    pub(crate) left: bool,
    pub(crate) right: bool,
    pub(crate) accept: bool,
    pub(crate) back: bool,
}
