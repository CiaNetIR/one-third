//! International Standard Atmosphere, valid from sea level to 20 km.
//!
//! Above that the pressure keeps falling exponentially, which is close enough
//! to carry a spacecraft out of the air: at 100 km nothing is left to feel.

use crate::STANDARD_GRAVITY;

const SEA_LEVEL_TEMPERATURE: f64 = 288.15;
const SEA_LEVEL_PRESSURE: f64 = 101_325.0;
const LAPSE_RATE: f64 = 0.006_5;
const TROPOPAUSE: f64 = 11_000.0;
const CEILING: f64 = 200_000.0;
const GAS_CONSTANT: f64 = 287.052_87;
const HEAT_CAPACITY_RATIO: f64 = 1.4;

/// Static air properties at one altitude.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AirSample {
    /// Temperature in kelvin.
    pub temperature: f64,
    /// Static pressure in pascals.
    pub pressure: f64,
    /// Density in kg/m³.
    pub density: f64,
    /// Speed of sound in m/s.
    pub speed_of_sound: f64,
}

/// Samples the standard atmosphere. Altitude is clamped to `0..=200_000` metres.
pub fn sample(altitude: f64) -> AirSample {
    let altitude = altitude.clamp(0.0, CEILING);
    let tropospheric = altitude.min(TROPOPAUSE);
    let temperature = SEA_LEVEL_TEMPERATURE - LAPSE_RATE * tropospheric;
    let exponent = STANDARD_GRAVITY / (GAS_CONSTANT * LAPSE_RATE);
    let mut pressure = SEA_LEVEL_PRESSURE * (temperature / SEA_LEVEL_TEMPERATURE).powf(exponent);
    if altitude > TROPOPAUSE {
        // Isothermal layer above the tropopause.
        let scale_height = GAS_CONSTANT * temperature / STANDARD_GRAVITY;
        pressure *= (-(altitude - TROPOPAUSE) / scale_height).exp();
    }
    AirSample {
        temperature,
        pressure,
        density: pressure / (GAS_CONSTANT * temperature),
        speed_of_sound: (HEAT_CAPACITY_RATIO * GAS_CONSTANT * temperature).sqrt(),
    }
}
