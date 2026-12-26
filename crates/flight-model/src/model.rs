use glam::{DMat3, DVec3};

use crate::{
    AirData, ControlInputs, FlightModelError, FlightState, ForceAccumulator, STANDARD_GRAVITY,
    Wrench, attitude,
};

/// Everything an aerodynamics model may read when it computes loads.
#[derive(Debug, Clone, Copy)]
pub struct AeroContext<'a> {
    /// Current rigid-body state.
    pub state: &'a FlightState,
    /// Air data derived from `state` and the local wind.
    pub air: &'a AirData,
    /// Sanitised pilot or autopilot commands.
    pub controls: &'a ControlInputs,
    /// Height of the wing above the ground in metres, for ground effect.
    ///
    /// Use infinity away from the ground.
    pub height: f64,
}

/// Converts flight conditions into aerodynamic loads.
///
/// Implementations must be pure functions of the context: the same input gives
/// the same output, with no hidden state and no I/O.
pub trait AerodynamicsModel {
    /// Returns the aerodynamic force and moment in the body frame.
    fn loads(&self, context: &AeroContext<'_>) -> Wrench;
}

/// Model without aerodynamic load, for ballistic bodies and tests.
#[derive(Debug, Clone, Copy, Default)]
pub struct NullAerodynamics;

impl AerodynamicsModel for NullAerodynamics {
    fn loads(&self, _context: &AeroContext<'_>) -> Wrench {
        Wrench::default()
    }
}

/// Validated mass and inertia of an aircraft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MassProperties {
    mass: f64,
    inertia: DMat3,
    inverse_inertia: DMat3,
}

impl MassProperties {
    /// Validates a mass (kg) and a body-frame inertia tensor (kg·m²).
    pub fn new(mass: f64, inertia: DMat3) -> Result<Self, FlightModelError> {
        if !mass.is_finite() || mass <= 0.0 {
            return Err(FlightModelError::InvalidMass(mass));
        }
        let determinant = inertia.determinant();
        if !determinant.is_finite() || determinant <= 0.0 {
            return Err(FlightModelError::InvalidInertia);
        }
        Ok(Self {
            mass,
            inertia,
            inverse_inertia: inertia.inverse(),
        })
    }

    /// Mass in kilograms.
    pub fn mass(&self) -> f64 {
        self.mass
    }

    /// Body-frame inertia tensor in kg·m².
    pub fn inertia(&self) -> DMat3 {
        self.inertia
    }
}

/// Advances one aircraft through time.
pub trait FlightModel {
    /// Current state.
    fn state(&self) -> &FlightState;

    /// Advances the state by `dt` seconds under the accumulated loads.
    ///
    /// On error the state is left unchanged.
    fn step(&mut self, loads: &ForceAccumulator, dt: f64) -> Result<(), FlightModelError>;
}

/// Six-degree-of-freedom rigid body over a flat, non-rotating earth.
///
/// Integrates with semi-implicit Euler: rates are updated first and the new
/// rates move the pose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RigidBodyModel {
    state: FlightState,
    mass: MassProperties,
    gravity: f64,
}

impl RigidBodyModel {
    /// Creates a body, normalising the initial attitude.
    pub fn new(mut state: FlightState, mass: MassProperties) -> Result<Self, FlightModelError> {
        state.validate()?;
        state.attitude = attitude::normalize(state.attitude)?;
        Ok(Self {
            state,
            mass,
            gravity: STANDARD_GRAVITY,
        })
    }

    /// Sets the acceleration of free fall in m/s², zero in orbit.
    pub fn set_gravity(&mut self, gravity: f64) {
        self.gravity = gravity;
    }

    /// Changes the velocity without a force, for docking and collisions.
    pub fn set_velocity(&mut self, velocity: DVec3) {
        self.state.velocity = velocity;
    }

    /// Mass properties currently in use.
    pub fn mass_properties(&self) -> &MassProperties {
        &self.mass
    }

    /// Replaces the mass properties, for example after fuel burn or a store release.
    pub fn set_mass_properties(&mut self, mass: MassProperties) {
        self.mass = mass;
    }
}

impl FlightModel for RigidBodyModel {
    fn state(&self) -> &FlightState {
        &self.state
    }

    fn step(&mut self, loads: &ForceAccumulator, dt: f64) -> Result<(), FlightModelError> {
        if !dt.is_finite() || dt <= 0.0 {
            return Err(FlightModelError::InvalidTimestep(dt));
        }
        let Wrench { force, moment } = loads.total();
        let mut next = self.state;

        let gravity = DVec3::Z * self.gravity;
        let acceleration = next.attitude * (force / self.mass.mass) + gravity;
        next.velocity += acceleration * dt;
        next.position += next.velocity * dt;

        // Euler's equation: I·ω̇ = M − ω × (I·ω).
        let omega = next.angular_velocity;
        let gyroscopic = omega.cross(self.mass.inertia * omega);
        next.angular_velocity += self.mass.inverse_inertia * (moment - gyroscopic) * dt;
        next.validate()?;
        next.attitude = attitude::integrate(next.attitude, next.angular_velocity, dt)?;

        self.state = next;
        Ok(())
    }
}
