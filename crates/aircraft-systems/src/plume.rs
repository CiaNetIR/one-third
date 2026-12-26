//! Geometry of the shock-cell train in an afterburner plume.
//!
//! An under- or over-expanded supersonic jet carries a chain of oblique shocks
//! whose crossings glow as "Mach diamonds". The first-order spacing comes from
//! the Prandtl vortex-sheet model that Tam also uses for shock noise.

use std::f64::consts::PI;

/// First zero of the Bessel function J0.
const BESSEL_ZERO: f64 = 2.404_825_557_695_773;
/// Ratio of specific heats of afterburner exhaust.
const EXHAUST_GAMMA: f64 = 1.3;

/// A round supersonic jet at the nozzle exit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plume {
    /// Nozzle exit diameter in metres.
    pub diameter: f64,
    /// Fully expanded jet Mach number.
    pub jet_mach: f64,
    /// Number of cells before the shear layer reaches the axis.
    pub cells: u32,
}

impl Plume {
    /// Plume for a nozzle at a flight Mach number and reheat level.
    ///
    /// Ram compression raises the nozzle pressure ratio, so the diamonds
    /// stretch as the aircraft accelerates.
    pub fn new(diameter: f64, flight_mach: f64, reheat: f64) -> Self {
        let ram = (1.0 + 0.2 * flight_mach.clamp(0.0, 2.5).powi(2)).powf(3.5) - 1.0;
        let pressure_ratio = 3.3 + 0.9 * reheat.clamp(0.0, 1.0) + 0.75 * ram;
        Self {
            diameter,
            jet_mach: fully_expanded_mach(pressure_ratio),
            cells: 5 + (2.0 * reheat.clamp(0.0, 1.0)).round() as u32,
        }
    }

    /// Length of the first shock cell in metres: `π·β·D / 2.405`.
    pub fn cell_length(&self) -> f64 {
        let beta = (self.jet_mach * self.jet_mach - 1.0).max(0.01).sqrt();
        PI * beta * self.diameter / BESSEL_ZERO
    }

    /// Distance of a shock crossing from the nozzle exit, in metres.
    ///
    /// Cells shorten by about 6 % each as the shear layer eats into the core.
    pub fn diamond(&self, index: u32) -> f64 {
        let ratio: f64 = 0.94;
        let sum = (1.0 - ratio.powi(index as i32)) / (1.0 - ratio);
        self.cell_length() * (0.55 + sum)
    }

    /// Length of the visible core in metres.
    pub fn core_length(&self) -> f64 {
        self.diamond(self.cells)
    }
}

/// Mach number of an ideally expanded jet at a nozzle pressure ratio.
pub fn fully_expanded_mach(pressure_ratio: f64) -> f64 {
    let exponent = (EXHAUST_GAMMA - 1.0) / EXHAUST_GAMMA;
    (2.0 / (EXHAUST_GAMMA - 1.0) * (pressure_ratio.max(1.0).powf(exponent) - 1.0)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isentropic_expansion_matches_the_tables() {
        // γ = 1.3: p0/p = (1 + 0.15 M²)^(13/3).
        for mach in [1.0_f64, 1.5, 2.0] {
            let ratio = (1.0 + 0.15 * mach * mach).powf(13.0 / 3.0);
            assert!((fully_expanded_mach(ratio) - mach).abs() < 1e-9);
        }
        assert_eq!(fully_expanded_mach(0.5), 0.0);
    }

    #[test]
    fn diamonds_are_about_one_diameter_apart_and_close_up() {
        let plume = Plume::new(1.0, 0.0, 1.0);
        assert_eq!(plume.cells, 7);
        assert!((0.9..2.0).contains(&plume.cell_length()));
        let gaps: Vec<f64> = (1..plume.cells)
            .map(|i| plume.diamond(i) - plume.diamond(i - 1))
            .collect();
        assert!((gaps[0] - plume.cell_length()).abs() < 1e-9);
        assert!(gaps.windows(2).all(|pair| pair[1] < pair[0]));
    }

    #[test]
    fn speed_stretches_the_cells() {
        let slow = Plume::new(1.0, 0.2, 1.0).cell_length();
        let fast = Plume::new(1.0, 1.6, 1.0).cell_length();
        assert!(fast > 1.2 * slow);
    }
}
