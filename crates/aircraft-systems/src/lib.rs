//! Aircraft systems: everything between the pilot's switches and the loads,
//! sensor tracks and warnings the rest of the game consumes.
//!
//! [`Turbofan`], [`FuelTank`] and [`SystemHealth`] are implemented. Power buses,
//! hydraulics and sensors are interfaces only.

mod plume;
mod turbofan;

pub use plume::{Plume, fully_expanded_mach};
pub use turbofan::{Turbofan, TurbofanSpec, thrust_to_weight};

use std::fmt;

use flight_model::{AirData, EntityId, FlightState};
use glam::DVec3;

/// Failures reported by aircraft systems.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SystemError {
    /// A quantity was negative, NaN or infinite; the payload names it.
    InvalidQuantity(&'static str),
    /// The system has failed and cannot carry out the request.
    Failed(SystemId),
    /// The system has no electrical power.
    Unpowered(SystemId),
}

impl fmt::Display for SystemError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidQuantity(name) => write!(f, "invalid quantity: {name}"),
            Self::Failed(id) => write!(f, "{id:?} has failed"),
            Self::Unpowered(id) => write!(f, "{id:?} has no electrical power"),
        }
    }
}

impl std::error::Error for SystemError {}

/// Systems that can be damaged, powered or reported on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SystemId {
    /// Engine and its accessories.
    Powerplant,
    /// Tanks, pumps and lines.
    Fuel,
    /// Generators, batteries and buses.
    Electrical,
    /// Pumps and flight-control actuators.
    Hydraulics,
    /// Mission computer and displays.
    Avionics,
    /// Fire-control radar.
    Radar,
}

/// Remaining capability of one system, from `0.0` (destroyed) to `1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SystemHealth(f64);

impl Default for SystemHealth {
    fn default() -> Self {
        Self(1.0)
    }
}

impl SystemHealth {
    /// Fraction of capability that remains.
    pub fn fraction(self) -> f64 {
        self.0
    }

    /// Whether the system still provides any capability.
    pub fn is_operational(self) -> bool {
        self.0 > 0.0
    }

    /// Removes a fraction of full capability. Negative and NaN damage is ignored.
    pub fn damage(&mut self, amount: f64) {
        self.0 = (self.0 - amount.max(0.0)).max(0.0);
    }
}

/// Engine operating mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EngineMode {
    /// Not running.
    #[default]
    Off,
    /// Spooling up to idle.
    Starting,
    /// Running without reheat.
    Dry,
    /// Running with the afterburner lit.
    Afterburner,
    /// Combustion lost in flight.
    Flameout,
}

/// Observable powerplant state.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PowerplantState {
    /// Operating mode.
    pub mode: EngineMode,
    /// Spool speed as a fraction of maximum.
    pub spool: f64,
    /// Net thrust in newtons along body `+X`.
    pub thrust: f64,
    /// Fuel demand in kg/s.
    pub fuel_flow: f64,
    /// Exhaust gas temperature in kelvin.
    pub exhaust_temperature: f64,
}

/// An engine that turns throttle and air data into thrust.
pub trait Powerplant {
    /// Current observable state.
    fn state(&self) -> &PowerplantState;

    /// Advances the engine by `dt` seconds.
    ///
    /// `fuel_available` is false when the feed is starved; the engine must then
    /// flame out instead of reporting an error.
    fn update(
        &mut self,
        throttle: f64,
        air: &AirData,
        fuel_available: bool,
        dt: f64,
    ) -> Result<(), SystemError>;
}

/// A store of fuel feeding one or more engines.
pub trait FuelSystem {
    /// Fuel remaining in kilograms.
    fn remaining(&self) -> f64;

    /// Maximum fuel in kilograms.
    fn capacity(&self) -> f64;

    /// Draws up to `mass` kilograms and returns the amount actually supplied.
    fn draw(&mut self, mass: f64) -> Result<f64, SystemError>;
}

/// A single tank with an optional leak.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FuelTank {
    remaining: f64,
    capacity: f64,
    leak_rate: f64,
}

impl FuelTank {
    /// Creates a full tank holding `capacity` kilograms.
    pub fn full(capacity: f64) -> Result<Self, SystemError> {
        if !capacity.is_finite() || capacity <= 0.0 {
            return Err(SystemError::InvalidQuantity("fuel capacity"));
        }
        Ok(Self {
            remaining: capacity,
            capacity,
            leak_rate: 0.0,
        })
    }

    /// Sets the leak rate in kg/s, for example after battle damage.
    pub fn set_leak_rate(&mut self, rate: f64) -> Result<(), SystemError> {
        self.leak_rate = non_negative(rate, "leak rate")?;
        Ok(())
    }

    /// Applies `dt` seconds of leakage.
    pub fn update(&mut self, dt: f64) -> Result<(), SystemError> {
        let lost = self.leak_rate * non_negative(dt, "timestep")?;
        self.remaining = (self.remaining - lost).max(0.0);
        Ok(())
    }
}

impl FuelSystem for FuelTank {
    fn remaining(&self) -> f64 {
        self.remaining
    }

    fn capacity(&self) -> f64 {
        self.capacity
    }

    fn draw(&mut self, mass: f64) -> Result<f64, SystemError> {
        let supplied = non_negative(mass, "fuel demand")?.min(self.remaining);
        self.remaining -= supplied;
        Ok(supplied)
    }
}

fn non_negative(value: f64, name: &'static str) -> Result<f64, SystemError> {
    if value.is_finite() && value >= 0.0 {
        Ok(value)
    } else {
        Err(SystemError::InvalidQuantity(name))
    }
}

/// Electrical generation and distribution.
pub trait ElectricalSystem {
    /// Whether the bus feeding `system` is energised.
    fn is_powered(&self, system: SystemId) -> bool;

    /// Advances generators and batteries; `spool` is the engine speed fraction.
    fn update(&mut self, spool: f64, dt: f64) -> Result<(), SystemError>;
}

/// Hydraulic supply to the flight controls.
pub trait HydraulicSystem {
    /// Pressure as a fraction of nominal.
    fn pressure(&self) -> f64;

    /// Fraction of commanded surface rate that the actuators can deliver.
    fn actuator_authority(&self) -> f64;

    /// Advances pumps and accumulators; `spool` is the engine speed fraction.
    fn update(&mut self, spool: f64, dt: f64) -> Result<(), SystemError>;
}

/// Severity of a cockpit alert, ordered from least to most urgent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AlertLevel {
    /// Information only.
    Advisory,
    /// Needs attention soon.
    Caution,
    /// Needs action now.
    Warning,
}

/// One active cockpit alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Alert {
    /// System that raised the alert.
    pub source: SystemId,
    /// Urgency.
    pub level: AlertLevel,
    /// Short text for the warning panel.
    pub message: &'static str,
}

/// Mission computer: fuses system states into pilot-facing alerts.
pub trait Avionics {
    /// Alerts raised by the latest snapshot, most urgent first.
    fn alerts(&self) -> &[Alert];

    /// Evaluates a new snapshot of the aircraft.
    fn update(&mut self, snapshot: &SystemsSnapshot);
}

/// Radar operating mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RadarMode {
    /// Powered but not transmitting.
    #[default]
    Standby,
    /// Volume search that keeps several track files.
    TrackWhileScan,
    /// Continuous illumination of one target.
    SingleTargetTrack(EntityId),
}

/// A target the environment offers to a sensor. It may not be detected.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SensorTarget {
    /// Identity of the target.
    pub id: EntityId,
    /// World-frame position in metres.
    pub position: DVec3,
    /// World-frame velocity in m/s.
    pub velocity: DVec3,
    /// Radar cross-section in m².
    pub radar_cross_section: f64,
}

/// A detection produced by the radar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadarContact {
    /// Identity of the detected entity.
    pub id: EntityId,
    /// Slant range in metres.
    pub range: f64,
    /// Azimuth from the nose in radians; positive to the right.
    pub azimuth: f64,
    /// Elevation from the nose in radians; positive up.
    pub elevation: f64,
    /// Closing speed in m/s; positive when range decreases.
    pub closure: f64,
}

impl RadarContact {
    /// Computes ideal, noise-free geometry from an observer to a target.
    ///
    /// Returns `None` when both are at the same position. A [`Radar`]
    /// implementation adds field of regard, signal strength and noise.
    pub fn from_geometry(observer: &FlightState, target: &SensorTarget) -> Option<Self> {
        let offset = target.position - observer.position;
        let range = offset.length();
        let line_of_sight = offset.try_normalize()?;
        let body = observer.attitude.conjugate() * line_of_sight;
        Some(Self {
            id: target.id,
            range,
            azimuth: body.y.atan2(body.x),
            elevation: (-body.z).clamp(-1.0, 1.0).asin(),
            closure: -(target.velocity - observer.velocity).dot(line_of_sight),
        })
    }
}

/// Fire-control radar.
pub trait Radar {
    /// Current mode.
    fn mode(&self) -> RadarMode;

    /// Requests a mode change.
    fn set_mode(&mut self, mode: RadarMode) -> Result<(), SystemError>;

    /// Contacts held after the last scan.
    fn contacts(&self) -> &[RadarContact];

    /// Advances the scan against the targets present in the world.
    fn scan(
        &mut self,
        observer: &FlightState,
        targets: &[SensorTarget],
        dt: f64,
    ) -> Result<(), SystemError>;
}

/// Read-only summary published once per simulation step.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SystemsSnapshot {
    /// Powerplant state.
    pub powerplant: PowerplantState,
    /// Fuel remaining in kilograms.
    pub fuel_remaining: f64,
    /// Fuel capacity in kilograms.
    pub fuel_capacity: f64,
    /// Hydraulic pressure as a fraction of nominal.
    pub hydraulic_pressure: f64,
    /// Whether the main electrical bus is energised.
    pub main_bus_powered: bool,
    /// Current radar contacts.
    pub contacts: Vec<RadarContact>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tank_never_supplies_more_than_it_holds() {
        let mut tank = FuelTank::full(100.0).unwrap();
        assert_eq!(tank.draw(60.0), Ok(60.0));
        assert_eq!(tank.draw(60.0), Ok(40.0));
        assert_eq!(tank.draw(1.0), Ok(0.0));
        assert!(tank.draw(-1.0).is_err());
        assert!(tank.draw(f64::NAN).is_err());
    }

    #[test]
    fn leaks_drain_the_tank_to_zero() {
        let mut tank = FuelTank::full(10.0).unwrap();
        tank.set_leak_rate(2.0).unwrap();
        tank.update(1.0).unwrap();
        assert_eq!(tank.remaining(), 8.0);
        tank.update(100.0).unwrap();
        assert_eq!(tank.remaining(), 0.0);
    }

    #[test]
    fn damage_saturates_and_ignores_invalid_amounts() {
        let mut health = SystemHealth::default();
        health.damage(-1.0);
        health.damage(f64::NAN);
        assert_eq!(health.fraction(), 1.0);
        health.damage(3.0);
        assert!(!health.is_operational());
    }

    #[test]
    fn contact_geometry_uses_cockpit_signs() {
        let target = SensorTarget {
            id: EntityId(7),
            position: DVec3::new(1_000.0, 1_000.0, -200.0),
            velocity: DVec3::ZERO,
            radar_cross_section: 5.0,
        };
        let observer = FlightState {
            velocity: DVec3::X * 100.0,
            ..FlightState::default()
        };
        let contact = RadarContact::from_geometry(&observer, &target).unwrap();
        assert!((contact.azimuth - std::f64::consts::FRAC_PI_4).abs() < 1e-12);
        assert!(contact.elevation > 0.0);
        assert!(contact.closure > 0.0);
    }
}
