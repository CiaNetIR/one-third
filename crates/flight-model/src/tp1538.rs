//! F-16 wind-tunnel coefficients from NASA TP-1538.
//!
//! Nguyen, Ogburn, Gilbert, Kibler, Brown and Deal, *Simulator Study of
//! Stall/Post-Stall Characteristics of a Fighter Airplane With Relaxed
//! Longitudinal Static Stability*, NASA TP-1538, December 1979.
//!
//! The report is a public-domain NASA publication. The values below are the
//! reduced data set that Stevens and Lewis made from it (*Aircraft Control and
//! Simulation*, appendix A): angle of attack from −10° to +45° every 5°,
//! sideslip from −30° to +30° and the leading-edge flap folded into the basic
//! data. The tunnel data are low-speed; compressibility is added in
//! [`crate::Airframe`] and is not part of the report.
//!
//! Signs follow the report: positive stabilator lowers the nose, positive
//! aileron rolls left and positive rudder yaws left. Angles are in degrees.

/// Number of angle-of-attack breakpoints.
const ROWS: usize = 12;

/// Lowest tabulated angle of attack, in degrees.
pub const ALPHA_MIN: f64 = -10.0;
/// Highest tabulated angle of attack, in degrees.
pub const ALPHA_MAX: f64 = 45.0;
/// Largest tabulated sideslip, in degrees.
pub const BETA_MAX: f64 = 30.0;
/// Stabilator travel, in degrees.
pub const STABILATOR_LIMIT: f64 = 25.0;
/// Aileron travel, in degrees.
pub const AILERON_LIMIT: f64 = 21.5;
/// Rudder travel, in degrees.
pub const RUDDER_LIMIT: f64 = 30.0;

/// Axial force against alpha, for stabilator −24°, −12°, 0°, 12° and 24°.
#[rustfmt::skip]
const CX: [[f64; ROWS]; 5] = [
    [-0.099, -0.081, -0.081, -0.063, -0.025, 0.044, 0.097, 0.113, 0.145, 0.167, 0.174, 0.166],
    [-0.048, -0.038, -0.040, -0.021, 0.016, 0.083, 0.127, 0.137, 0.162, 0.177, 0.179, 0.167],
    [-0.022, -0.020, -0.021, -0.004, 0.032, 0.094, 0.128, 0.130, 0.154, 0.161, 0.155, 0.138],
    [-0.040, -0.038, -0.039, -0.025, 0.006, 0.062, 0.087, 0.085, 0.100, 0.110, 0.104, 0.091],
    [-0.083, -0.073, -0.076, -0.072, -0.046, 0.012, 0.024, 0.025, 0.043, 0.053, 0.047, 0.040],
];

/// Normal (body Z) force against alpha.
#[rustfmt::skip]
const CZ: [f64; ROWS] = [
    0.770, 0.241, -0.100, -0.415, -0.731, -1.053, -1.355, -1.646, -1.917, -2.120, -2.248, -2.229,
];

/// Pitching moment against alpha, for stabilator −24°, −12°, 0°, 12° and 24°.
#[rustfmt::skip]
const CM: [[f64; ROWS]; 5] = [
    [0.205, 0.168, 0.186, 0.196, 0.213, 0.251, 0.245, 0.238, 0.252, 0.231, 0.198, 0.192],
    [0.081, 0.077, 0.107, 0.110, 0.110, 0.141, 0.127, 0.119, 0.133, 0.108, 0.081, 0.093],
    [-0.046, -0.020, -0.009, -0.005, -0.006, 0.010, 0.006, -0.001, 0.014, 0.000, -0.013, 0.032],
    [-0.174, -0.145, -0.121, -0.127, -0.129, -0.102, -0.097, -0.113, -0.087, -0.084, -0.069, -0.006],
    [-0.259, -0.202, -0.184, -0.193, -0.199, -0.150, -0.160, -0.167, -0.104, -0.076, -0.041, -0.005],
];

/// Rolling moment against alpha, for sideslip 0° to 30° every 5°.
#[rustfmt::skip]
const CL: [[f64; ROWS]; 7] = [
    [0.0; ROWS],
    [-0.001, -0.004, -0.008, -0.012, -0.016, -0.022, -0.022, -0.021, -0.015, -0.008, -0.013, -0.015],
    [-0.003, -0.009, -0.017, -0.024, -0.030, -0.041, -0.045, -0.040, -0.016, -0.002, -0.010, -0.019],
    [-0.001, -0.010, -0.020, -0.030, -0.039, -0.054, -0.057, -0.054, -0.023, -0.006, -0.014, -0.027],
    [0.000, -0.010, -0.022, -0.034, -0.047, -0.060, -0.069, -0.067, -0.033, -0.036, -0.035, -0.035],
    [0.007, -0.010, -0.023, -0.034, -0.049, -0.063, -0.081, -0.079, -0.060, -0.058, -0.062, -0.059],
    [0.009, -0.011, -0.023, -0.037, -0.050, -0.068, -0.089, -0.088, -0.091, -0.076, -0.077, -0.076],
];

/// Yawing moment against alpha, for sideslip 0° to 30° every 5°.
#[rustfmt::skip]
const CN: [[f64; ROWS]; 7] = [
    [0.0; ROWS],
    [0.018, 0.019, 0.018, 0.019, 0.019, 0.018, 0.013, 0.007, 0.004, -0.014, -0.017, -0.033],
    [0.038, 0.042, 0.042, 0.042, 0.043, 0.039, 0.030, 0.017, 0.004, -0.035, -0.047, -0.057],
    [0.056, 0.057, 0.059, 0.058, 0.058, 0.053, 0.032, 0.012, 0.002, -0.046, -0.071, -0.073],
    [0.064, 0.077, 0.076, 0.074, 0.073, 0.057, 0.029, 0.007, 0.012, -0.034, -0.065, -0.041],
    [0.074, 0.086, 0.093, 0.089, 0.080, 0.062, 0.049, 0.022, 0.028, -0.012, -0.002, -0.013],
    [0.079, 0.090, 0.106, 0.106, 0.096, 0.080, 0.068, 0.030, 0.064, 0.015, 0.011, -0.001],
];

/// Rolling moment of 20° aileron, for sideslip −30° to 30° every 10°.
#[rustfmt::skip]
const DLDA: [[f64; ROWS]; 7] = [
    [-0.041, -0.052, -0.053, -0.056, -0.050, -0.056, -0.082, -0.059, -0.042, -0.038, -0.027, -0.017],
    [-0.041, -0.053, -0.053, -0.053, -0.050, -0.051, -0.066, -0.043, -0.038, -0.027, -0.023, -0.016],
    [-0.042, -0.053, -0.052, -0.051, -0.049, -0.049, -0.043, -0.035, -0.026, -0.016, -0.018, -0.014],
    [-0.040, -0.052, -0.051, -0.052, -0.048, -0.048, -0.042, -0.037, -0.031, -0.026, -0.017, -0.012],
    [-0.043, -0.049, -0.048, -0.049, -0.043, -0.042, -0.042, -0.036, -0.025, -0.021, -0.016, -0.011],
    [-0.044, -0.048, -0.048, -0.047, -0.042, -0.041, -0.020, -0.028, -0.013, -0.014, -0.011, -0.010],
    [-0.043, -0.049, -0.047, -0.045, -0.042, -0.037, -0.003, -0.013, -0.010, -0.003, -0.007, -0.008],
];

/// Rolling moment of 30° rudder, for sideslip −30° to 30° every 10°.
#[rustfmt::skip]
const DLDR: [[f64; ROWS]; 7] = [
    [0.005, 0.017, 0.014, 0.010, -0.005, 0.009, 0.019, 0.005, 0.000, -0.005, -0.011, 0.008],
    [0.007, 0.016, 0.014, 0.014, 0.013, 0.009, 0.012, 0.005, 0.000, 0.004, 0.009, 0.007],
    [0.013, 0.013, 0.011, 0.012, 0.011, 0.009, 0.008, 0.005, -0.002, 0.005, 0.003, 0.005],
    [0.018, 0.015, 0.015, 0.014, 0.014, 0.014, 0.014, 0.015, 0.013, 0.011, 0.006, 0.001],
    [0.015, 0.014, 0.013, 0.013, 0.012, 0.011, 0.011, 0.010, 0.008, 0.008, 0.007, 0.003],
    [0.021, 0.011, 0.010, 0.011, 0.010, 0.009, 0.008, 0.010, 0.006, 0.005, 0.000, 0.001],
    [0.023, 0.010, 0.011, 0.011, 0.011, 0.010, 0.008, 0.010, 0.006, 0.014, 0.020, 0.000],
];

/// Yawing moment of 20° aileron, for sideslip −30° to 30° every 10°.
#[rustfmt::skip]
const DNDA: [[f64; ROWS]; 7] = [
    [0.001, -0.027, -0.017, -0.013, -0.012, -0.016, 0.001, 0.017, 0.011, 0.017, 0.008, 0.016],
    [0.002, -0.014, -0.016, -0.016, -0.014, -0.019, -0.021, 0.002, 0.012, 0.016, 0.015, 0.011],
    [-0.006, -0.008, -0.006, -0.006, -0.005, -0.008, -0.005, 0.007, 0.004, 0.007, 0.006, 0.006],
    [-0.011, -0.011, -0.010, -0.009, -0.008, -0.006, 0.000, 0.004, 0.007, 0.010, 0.004, 0.010],
    [-0.015, -0.015, -0.014, -0.012, -0.011, -0.008, -0.002, 0.002, 0.006, 0.012, 0.011, 0.011],
    [-0.024, -0.010, -0.004, -0.002, -0.001, 0.003, 0.014, 0.006, -0.001, 0.004, 0.004, 0.006],
    [-0.022, 0.002, -0.003, -0.005, -0.003, -0.001, -0.009, -0.009, -0.001, 0.003, -0.002, 0.001],
];

/// Yawing moment of 30° rudder, for sideslip −30° to 30° every 10°.
#[rustfmt::skip]
const DNDR: [[f64; ROWS]; 7] = [
    [-0.018, -0.052, -0.052, -0.052, -0.054, -0.049, -0.059, -0.051, -0.030, -0.037, -0.026, -0.013],
    [-0.028, -0.051, -0.043, -0.046, -0.045, -0.049, -0.057, -0.052, -0.030, -0.033, -0.030, -0.008],
    [-0.037, -0.041, -0.038, -0.040, -0.040, -0.038, -0.037, -0.030, -0.027, -0.024, -0.019, -0.013],
    [-0.048, -0.045, -0.045, -0.045, -0.044, -0.045, -0.047, -0.048, -0.049, -0.045, -0.033, -0.016],
    [-0.043, -0.044, -0.041, -0.041, -0.040, -0.038, -0.034, -0.035, -0.035, -0.029, -0.022, -0.009],
    [-0.052, -0.034, -0.036, -0.036, -0.035, -0.028, -0.024, -0.023, -0.020, -0.016, -0.010, -0.014],
    [-0.062, -0.034, -0.027, -0.028, -0.027, -0.027, -0.023, -0.023, -0.019, -0.009, -0.025, -0.010],
];

/// Rate derivatives against alpha: CXq, CYr, CYp, CZq, Clr, Clp, Cmq, Cnr, Cnp.
///
/// Common reprints give Cmq = −0.540 at −5°. The neighbours are −7.21 and
/// −5.23, so this is read as a misplaced decimal point and entered as −5.40.
#[rustfmt::skip]
const DAMPING: [[f64; ROWS]; 9] = [
    [-0.267, -0.110, 0.308, 1.34, 2.08, 2.91, 2.76, 2.05, 1.50, 1.49, 1.83, 1.21],
    [0.882, 0.852, 0.876, 0.958, 0.962, 0.974, 0.819, 0.483, 0.590, 1.21, -0.493, -1.04],
    [-0.108, -0.108, -0.188, 0.110, 0.258, 0.226, 0.344, 0.362, 0.611, 0.529, 0.298, -2.27],
    [-8.80, -25.8, -28.9, -31.4, -31.2, -30.7, -27.7, -28.2, -29.0, -29.8, -38.3, -35.3],
    [-0.126, -0.026, 0.063, 0.113, 0.208, 0.230, 0.319, 0.437, 0.680, 0.100, 0.447, -0.330],
    [-0.360, -0.359, -0.443, -0.420, -0.383, -0.375, -0.329, -0.294, -0.230, -0.210, -0.120, -0.100],
    [-7.21, -5.40, -5.23, -5.26, -6.11, -6.64, -5.69, -6.00, -6.20, -6.40, -6.60, -6.00],
    [-0.380, -0.363, -0.378, -0.386, -0.370, -0.453, -0.550, -0.582, -0.595, -0.637, -1.02, -0.840],
    [0.061, 0.052, 0.052, -0.012, -0.013, -0.024, 0.050, 0.150, 0.130, 0.158, 0.240, 0.150],
];

/// Six body-axis force and moment coefficients.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Coefficients {
    /// Axial force; positive forward.
    pub cx: f64,
    /// Side force; positive right.
    pub cy: f64,
    /// Normal force; positive down.
    pub cz: f64,
    /// Rolling moment; positive right wing down.
    pub cl: f64,
    /// Pitching moment; positive nose up.
    pub cm: f64,
    /// Yawing moment; positive nose right.
    pub cn: f64,
}

/// Surface deflections in degrees, with the signs of the report.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Deflections {
    /// Stabilator; positive lowers the nose.
    pub stabilator: f64,
    /// Aileron; positive rolls left.
    pub aileron: f64,
    /// Rudder; positive yaws left.
    pub rudder: f64,
}

/// Rate derivatives at one angle of attack, per unit non-dimensional rate.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RateDerivatives {
    /// Axial force due to pitch rate.
    pub cx_q: f64,
    /// Side force due to yaw rate.
    pub cy_r: f64,
    /// Side force due to roll rate.
    pub cy_p: f64,
    /// Normal force due to pitch rate.
    pub cz_q: f64,
    /// Rolling moment due to yaw rate.
    pub cl_r: f64,
    /// Roll damping.
    pub cl_p: f64,
    /// Pitch damping.
    pub cm_q: f64,
    /// Yaw damping.
    pub cn_r: f64,
    /// Yawing moment due to roll rate.
    pub cn_p: f64,
}

/// Splits a table coordinate into a cell index and a fraction.
///
/// Values outside the table are clamped to its edge.
fn cell(value: f64, start: f64, step: f64, count: usize) -> (usize, f64) {
    let position = ((value - start) / step).clamp(0.0, (count - 1) as f64);
    let index = (position as usize).min(count - 2);
    (index, position - index as f64)
}

fn row(table: &[f64; ROWS], (i, f): (usize, f64)) -> f64 {
    table[i] + (table[i + 1] - table[i]) * f
}

fn plane<const N: usize>(table: &[[f64; ROWS]; N], a: (usize, f64), (j, f): (usize, f64)) -> f64 {
    let low = row(&table[j], a);
    low + (row(&table[j + 1], a) - low) * f
}

fn alpha_cell(alpha: f64) -> (usize, f64) {
    cell(alpha, ALPHA_MIN, 5.0, ROWS)
}

/// Axial force coefficient.
pub fn axial(alpha: f64, stabilator: f64) -> f64 {
    plane(&CX, alpha_cell(alpha), cell(stabilator, -24.0, 12.0, 5))
}

/// Normal force coefficient (body Z, so lift is negative).
pub fn normal(alpha: f64, beta: f64, stabilator: f64) -> f64 {
    let beta = beta.clamp(-BETA_MAX, BETA_MAX).to_radians();
    row(&CZ, alpha_cell(alpha)) * (1.0 - beta * beta) - 0.19 * stabilator / STABILATOR_LIMIT
}

/// Pitching moment coefficient about 0.35 chord.
pub fn pitching(alpha: f64, stabilator: f64) -> f64 {
    plane(&CM, alpha_cell(alpha), cell(stabilator, -24.0, 12.0, 5))
}

/// Stabilator angle that produces `moment`, or the nearest limit.
///
/// Up to about 30° alpha the moment falls steadily with deflection. Above that
/// the last 12° lose effect in the tunnel data; the search then returns the
/// deflection with the strongest nose-down moment.
pub fn stabilator_for(alpha: f64, moment: f64) -> f64 {
    let a = alpha_cell(alpha);
    let mut before = row(&CM[0], a);
    if moment >= before {
        return -24.0;
    }
    let mut lowest = (before, -24.0);
    for (index, table) in CM.iter().enumerate().skip(1) {
        let here = row(table, a);
        if moment >= here {
            let fraction = (before - moment) / (before - here).max(1e-9);
            return -24.0 + 12.0 * (index as f64 - 1.0 + fraction);
        }
        if here < lowest.0 {
            lowest = (here, -24.0 + 12.0 * index as f64);
        }
        before = here;
    }
    lowest.1
}

/// Rolling and yawing moments due to sideslip alone.
pub fn sideslip_moments(alpha: f64, beta: f64) -> (f64, f64) {
    let (a, b) = (alpha_cell(alpha), cell(beta.abs(), 0.0, 5.0, 7));
    let sign = beta.signum();
    (plane(&CL, a, b) * sign, plane(&CN, a, b) * sign)
}

/// Lateral control power as `[[dCl/da, dCl/dr], [dCn/da, dCn/dr]]` per degree.
pub fn lateral_control(alpha: f64, beta: f64) -> [[f64; 2]; 2] {
    let (a, b) = (alpha_cell(alpha), cell(beta, -BETA_MAX, 10.0, 7));
    [
        [plane(&DLDA, a, b) / 20.0, plane(&DLDR, a, b) / 30.0],
        [plane(&DNDA, a, b) / 20.0, plane(&DNDR, a, b) / 30.0],
    ]
}

/// Rate derivatives at an angle of attack.
pub fn rate_derivatives(alpha: f64) -> RateDerivatives {
    let a = alpha_cell(alpha);
    let at = |index: usize| row(&DAMPING[index], a);
    RateDerivatives {
        cx_q: at(0),
        cy_r: at(1),
        cy_p: at(2),
        cz_q: at(3),
        cl_r: at(4),
        cl_p: at(5),
        cm_q: at(6),
        cn_r: at(7),
        cn_p: at(8),
    }
}

/// Complete coefficient build-up.
///
/// `rates` are the non-dimensional roll, pitch and yaw rates `pb/2V`,
/// `qc/2V` and `rb/2V`. Moments are about the reference centre of mass.
pub fn coefficients(alpha: f64, beta: f64, d: &Deflections, rates: [f64; 3]) -> Coefficients {
    let [p, q, r] = rates;
    let k = rate_derivatives(alpha);
    let control = lateral_control(alpha, beta);
    let (cl, cn) = sideslip_moments(alpha, beta);
    Coefficients {
        cx: axial(alpha, d.stabilator) + k.cx_q * q,
        cy: -0.02 * beta
            + 0.021 * d.aileron / 20.0
            + 0.086 * d.rudder / RUDDER_LIMIT
            + k.cy_r * r
            + k.cy_p * p,
        cz: normal(alpha, beta, d.stabilator) + k.cz_q * q,
        cl: cl + control[0][0] * d.aileron + control[0][1] * d.rudder + k.cl_r * r + k.cl_p * p,
        cm: pitching(alpha, d.stabilator) + k.cm_q * q,
        cn: cn + control[1][0] * d.aileron + control[1][1] * d.rudder + k.cn_r * r + k.cn_p * p,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breakpoints_return_the_published_values() {
        assert_eq!(axial(0.0, 0.0), -0.021);
        assert_eq!(axial(45.0, 24.0), 0.040);
        assert_eq!(normal(20.0, 0.0, 0.0), -1.355);
        assert_eq!(normal(20.0, 0.0, 25.0), -1.355 - 0.19);
        assert_eq!(pitching(15.0, -24.0), 0.251);
        assert_eq!(sideslip_moments(10.0, 10.0), (-0.030, 0.043));
        assert_eq!(rate_derivatives(0.0).cm_q, -5.23);
    }

    #[test]
    fn interpolation_is_linear_between_breakpoints_and_clamped_outside() {
        assert!((axial(2.5, 6.0) - (-0.021 - 0.004 - 0.039 - 0.025) / 4.0).abs() < 1e-12);
        assert_eq!(normal(90.0, 0.0, 0.0), normal(45.0, 0.0, 0.0));
        assert_eq!(pitching(-40.0, 60.0), pitching(-10.0, 24.0));
    }

    #[test]
    fn sideslip_moments_are_antisymmetric() {
        for alpha in [-8.0, 3.0, 17.0, 33.0] {
            for beta in [2.0, 11.0, 29.0] {
                let (l, n) = sideslip_moments(alpha, beta);
                assert_eq!(sideslip_moments(alpha, -beta), (-l, -n));
            }
        }
    }

    #[test]
    fn directional_stability_is_lost_above_thirty_degrees() {
        assert!(sideslip_moments(10.0, 5.0).1 > 0.0);
        assert!(
            sideslip_moments(35.0, 5.0).1 < 0.0,
            "yaw departure region of the report"
        );
    }

    #[test]
    fn the_airframe_has_relaxed_static_stability() {
        // Untrimmed pitching moment barely changes from 0° to 25° alpha.
        let slope = (pitching(25.0, 0.0) - pitching(0.0, 0.0)) / 25.0;
        assert!(slope > -0.001, "slope {slope} per degree");
    }

    #[test]
    fn the_stabilator_inverse_recovers_the_deflection() {
        for alpha in [-5.0, 4.0, 13.0, 22.0] {
            for angle in [-20.0, -3.0, 0.0, 9.0, 21.0] {
                let found = stabilator_for(alpha, pitching(alpha, angle));
                assert!((found - angle).abs() < 1e-9, "{alpha} {angle} {found}");
            }
        }
    }
}
