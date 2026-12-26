//! Afterburning turbofan performance model.

use flight_model::{AirData, STANDARD_GRAVITY};

use crate::{EngineMode, Powerplant, PowerplantState, SystemError, SystemHealth};

/// Sea-level density of the standard atmosphere, in kg/m³.
const SEA_LEVEL_DENSITY: f64 = 1.225;

/// Installed performance of all engines of one aircraft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurbofanSpec {
    /// Static sea-level thrust without afterburner, in newtons.
    pub dry_thrust: f64,
    /// Static sea-level thrust with full afterburner, in newtons.
    pub afterburner_thrust: f64,
    /// Dry specific fuel consumption, in kg/(N·s).
    pub dry_consumption: f64,
    /// Afterburning specific fuel consumption, in kg/(N·s).
    pub afterburner_consumption: f64,
    /// Time constant of the spool, in seconds.
    pub spool_time: f64,
    /// Carries its own oxidiser: thrust needs no air and idles at nothing.
    pub rocket: bool,
}

impl TurbofanSpec {
    /// Two engines in the 155 kN class.
    pub const MULTIROLE: Self = Self {
        dry_thrust: 208_000.0,
        afterburner_thrust: 312_000.0,
        dry_consumption: 2.2e-5,
        afterburner_consumption: 5.0e-5,
        spool_time: 0.9,
        rocket: false,
    };

    /// Two engines in the 125 kN class.
    pub const INTERCEPTOR: Self = Self {
        dry_thrust: 160_000.0,
        afterburner_thrust: 256_000.0,
        ..Self::MULTIROLE
    };
}

/// Afterburning turbofan with spool lag and altitude and Mach effects.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turbofan {
    spec: TurbofanSpec,
    state: PowerplantState,
    reheat: f64,
    /// Condition of the engines; damage reduces thrust.
    pub health: SystemHealth,
}

impl Turbofan {
    /// Throttle position at which the afterburner lights.
    pub const AFTERBURNER_THROTTLE: f64 = 0.85;

    /// Creates engines that are already running at `spool`.
    pub fn running(spec: TurbofanSpec, spool: f64) -> Self {
        Self {
            spec,
            state: PowerplantState {
                mode: EngineMode::Dry,
                spool: spool.clamp(0.0, 1.0),
                ..PowerplantState::default()
            },
            reheat: 0.0,
            health: SystemHealth::default(),
        }
    }

    /// Afterburner intensity in `0..=1`.
    pub fn reheat(&self) -> f64 {
        self.reheat
    }

    /// Thrust multiplier for density altitude and ram effect.
    pub fn lapse(air: &AirData, afterburner: bool) -> f64 {
        let density = (air.density / SEA_LEVEL_DENSITY).clamp(0.0, 1.0);
        let mach = air.mach.clamp(0.0, 2.5);
        let ram = if afterburner {
            1.0 + 0.32 * mach * mach / (1.0 + 0.25 * mach * mach)
        } else {
            1.0 - 0.28 * mach + 0.22 * mach * mach
        };
        density.powf(0.72) * ram
    }
}

impl Powerplant for Turbofan {
    fn state(&self) -> &PowerplantState {
        &self.state
    }

    fn update(
        &mut self,
        throttle: f64,
        air: &AirData,
        fuel_available: bool,
        dt: f64,
    ) -> Result<(), SystemError> {
        if !dt.is_finite() || dt < 0.0 {
            return Err(SystemError::InvalidQuantity("timestep"));
        }
        let running = fuel_available && self.health.is_operational();
        let throttle = if running && throttle.is_finite() {
            throttle.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let idle = if running && !self.spec.rocket {
            0.08
        } else {
            0.0
        };
        let target = (throttle / Self::AFTERBURNER_THROTTLE).clamp(idle, 1.0);
        self.state.spool +=
            (target - self.state.spool) * (1.0 - (-dt / self.spec.spool_time).exp());

        // The afterburner needs a nearly spooled-up core.
        let wanted = if throttle > Self::AFTERBURNER_THROTTLE && self.state.spool > 0.88 {
            0.35 + 0.65 * (throttle - Self::AFTERBURNER_THROTTLE)
                / (1.0 - Self::AFTERBURNER_THROTTLE)
        } else {
            0.0
        };
        self.reheat += (wanted - self.reheat) * (1.0 - (-dt / 0.22).exp());
        if self.reheat < 1e-3 {
            self.reheat = 0.0;
        }

        let lapse = |afterburner| {
            if self.spec.rocket {
                1.0
            } else {
                Self::lapse(air, afterburner)
            }
        };
        let dry = self.spec.dry_thrust * self.state.spool.powf(1.6) * lapse(false);
        let wet = self.spec.afterburner_thrust * lapse(true);
        let boost = (wet - dry).max(0.0) * self.reheat;
        self.state.thrust = (dry + boost) * (0.35 + 0.65 * self.health.fraction());
        if !running {
            self.state.thrust *= self.state.spool;
        }
        self.state.fuel_flow = if running {
            dry * self.spec.dry_consumption
                + boost * self.spec.afterburner_consumption * 1.6
                + if self.spec.rocket { 0.0 } else { 0.12 }
        } else {
            0.0
        };
        self.state.exhaust_temperature = 480.0 + 420.0 * self.state.spool + 900.0 * self.reheat;
        self.state.mode = match (running, self.reheat > 0.05) {
            (false, _) => EngineMode::Flameout,
            (true, true) => EngineMode::Afterburner,
            (true, false) => EngineMode::Dry,
        };
        Ok(())
    }
}

/// Thrust-to-weight ratio at a given mass in kilograms.
pub fn thrust_to_weight(thrust: f64, mass: f64) -> f64 {
    thrust / (mass * STANDARD_GRAVITY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flight_model::FlightState;
    use glam::DVec3;

    fn air(altitude: f64, speed: f64) -> AirData {
        FlightState {
            position: DVec3::Z * -altitude,
            velocity: DVec3::X * speed,
            ..FlightState::default()
        }
        .air_data(DVec3::ZERO)
    }

    fn settled(throttle: f64, air: &AirData) -> Turbofan {
        let mut engine = Turbofan::running(TurbofanSpec::MULTIROLE, 0.5);
        for _ in 0..1_200 {
            engine.update(throttle, air, true, 1.0 / 120.0).unwrap();
        }
        engine
    }

    #[test]
    fn static_thrust_matches_the_specification() {
        let air = air(0.0, 0.0);
        let dry = settled(Turbofan::AFTERBURNER_THROTTLE, &air);
        let wet = settled(1.0, &air);
        assert!((dry.state().thrust / 208_000.0 - 1.0).abs() < 0.01);
        assert!((wet.state().thrust / 312_000.0 - 1.0).abs() < 0.01);
        assert_eq!(dry.state().mode, EngineMode::Dry);
        assert_eq!(wet.state().mode, EngineMode::Afterburner);
        assert!(wet.state().fuel_flow > 2.0 * dry.state().fuel_flow);
    }

    #[test]
    fn thrust_falls_with_altitude_and_reheat_gains_with_mach() {
        let low = settled(1.0, &air(0.0, 250.0)).state().thrust;
        let high = settled(1.0, &air(11_000.0, 250.0)).state().thrust;
        assert!(high < 0.55 * low);
        let fast = settled(1.0, &air(11_000.0, 550.0)).state().thrust;
        assert!(fast > 1.2 * high);
    }

    #[test]
    fn thrust_lags_the_throttle() {
        let air = air(0.0, 200.0);
        let mut engine = Turbofan::running(TurbofanSpec::MULTIROLE, 0.1);
        engine.update(1.0, &air, true, 0.1).unwrap();
        assert!(engine.state().spool < 0.25);
        assert_eq!(engine.reheat(), 0.0);
    }

    #[test]
    fn fuel_starvation_flames_out() {
        let air = air(3_000.0, 200.0);
        let mut engine = settled(1.0, &air);
        for _ in 0..1_200 {
            engine.update(1.0, &air, false, 1.0 / 120.0).unwrap();
        }
        assert_eq!(engine.state().mode, EngineMode::Flameout);
        assert!(engine.state().thrust < 100.0);
        assert_eq!(engine.state().fuel_flow, 0.0);
    }
}
