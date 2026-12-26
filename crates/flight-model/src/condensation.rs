//! Visible condensation: the transonic vapour cone and vortex trails.

use crate::{AirData, aero::smoothstep};

/// Prandtl–Glauert factor `1 / sqrt(|1 − M²|)`, limited to 6.
///
/// Linear theory scales every pressure disturbance by this factor and predicts
/// an infinite value at Mach 1; the limit stands in for the nonlinear flow.
pub fn prandtl_glauert(mach: f64) -> f64 {
    (1.0 / (1.0 - mach * mach).abs().max(1e-6).sqrt()).min(6.0)
}

/// Strength of the vapour cone in `0..=1`.
///
/// It needs a flow close to Mach 1 and the moist air of the lower troposphere.
pub fn vapour_cone(air: &AirData) -> f64 {
    let transonic = smoothstep(2.4, 4.2, prandtl_glauert(air.mach));
    let moisture = smoothstep(0.55, 0.95, air.density);
    transonic * moisture
}

/// Strength of wing-tip and leading-edge vortex condensation in `0..=1`.
///
/// Vortex core suction grows with wing loading, so it follows the load factor
/// at a given dynamic pressure and the angle of attack.
pub fn vortex_trails(air: &AirData, load_factor: f64) -> f64 {
    let pull = smoothstep(3.2, 7.0, load_factor.abs());
    let alpha = smoothstep(0.17, 0.34, air.angle_of_attack);
    pull.max(alpha * smoothstep(3_000.0, 9_000.0, air.dynamic_pressure))
        * smoothstep(0.3, 0.8, air.density)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn air(mach: f64, density: f64) -> AirData {
        AirData {
            mach,
            density,
            ..AirData::default()
        }
    }

    #[test]
    fn the_cone_forms_only_around_mach_one_in_moist_air() {
        assert!(vapour_cone(&air(0.99, 1.1)) > 0.95);
        assert!(vapour_cone(&air(1.02, 1.1)) > 0.95);
        assert_eq!(vapour_cone(&air(0.85, 1.1)), 0.0);
        assert_eq!(vapour_cone(&air(1.25, 1.1)), 0.0);
        assert_eq!(vapour_cone(&air(1.0, 0.4)), 0.0, "dry upper air");
    }

    #[test]
    fn the_prandtl_glauert_factor_matches_theory() {
        assert!((prandtl_glauert(0.6) - 1.25).abs() < 1e-12);
        assert!((prandtl_glauert(2.0_f64.sqrt()) - 1.0).abs() < 1e-9);
        assert_eq!(prandtl_glauert(1.0), 6.0);
    }

    #[test]
    fn hard_turns_leave_trails() {
        assert_eq!(vortex_trails(&air(0.7, 1.0), 1.0), 0.0);
        assert_eq!(vortex_trails(&air(0.7, 1.0), 8.0), 1.0);
    }
}
