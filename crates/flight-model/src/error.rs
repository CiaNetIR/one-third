use std::fmt;

/// Reasons a flight-model operation can be rejected.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FlightModelError {
    /// The timestep was zero, negative, NaN or infinite.
    InvalidTimestep(f64),
    /// Mass was not a positive finite number.
    InvalidMass(f64),
    /// The inertia tensor was singular or not finite.
    InvalidInertia,
    /// A quaternion was too short, or not finite, and cannot be normalised.
    DegenerateQuaternion,
    /// A state value became NaN or infinite; the payload names the field.
    NonFinite(&'static str),
}

impl fmt::Display for FlightModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTimestep(dt) => write!(f, "invalid timestep: {dt} s"),
            Self::InvalidMass(mass) => write!(f, "invalid mass: {mass} kg"),
            Self::InvalidInertia => f.write_str("inertia tensor is singular or not finite"),
            Self::DegenerateQuaternion => f.write_str("quaternion cannot be normalised"),
            Self::NonFinite(field) => write!(f, "{field} is not finite"),
        }
    }
}

impl std::error::Error for FlightModelError {}
