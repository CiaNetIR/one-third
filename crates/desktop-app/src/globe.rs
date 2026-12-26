//! The round Earth under the flat map.
//!
//! The simulation is flat. Only the picture bends: points sink with their
//! distance as on a sphere, and `common.wgsl` does the same.

use glam::{Vec3, vec3};

/// Radius of the bent ground in metres. The map is smaller than the real
/// country, so the Earth is smaller as well.
pub(crate) const RADIUS: f64 = 1_061_000.0;
/// The ground stays flat up to this distance, which covers an airfield.
pub(crate) const FLAT: f64 = 4_000.0;

/// Moves a point, given relative to a camera at some altitude, to its place on
/// the round Earth.
pub(crate) fn bend(rel: Vec3, altitude: f64) -> Vec3 {
    let r = RADIUS as f32;
    let s = rel.x.hypot(rel.z);
    let beyond = s - FLAT as f32;
    if beyond <= 0.0 {
        return rel;
    }
    let camera = altitude.max(0.0) as f32;
    let height = r + camera + rel.y;
    let angle = beyond / (r + camera);
    let half = (angle * 0.5).sin();
    let flat = (FLAT as f32 + height * angle.sin()) / s;
    vec3(
        rel.x * flat,
        rel.y - height * 2.0 * half * half,
        rel.z * flat,
    )
}

/// How far the ground sinks at a distance.
#[cfg(test)]
fn drop(distance: f64) -> f64 {
    (distance - FLAT).max(0.0).powi(2) / (2.0 * RADIUS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ground_sinks_with_the_square_of_the_distance() {
        let near = vec3(0.0, -5.0, -3_900.0);
        assert_eq!(bend(near, 5.0), near);
        let far = bend(vec3(0.0, 0.0, -50_000.0), 0.0);
        assert!((f64::from(far.y) + drop(50_000.0)).abs() < 3.0, "{far}");
        assert!((far.z + 50_000.0).abs() < 60.0);
    }

    #[test]
    fn from_orbit_the_ground_ends_at_a_horizon() {
        let altitude = 142_000.0;
        let angle = |s: f32| {
            let p = bend(vec3(s, -altitude as f32, 0.0), altitude);
            p.y.atan2(p.x)
        };
        let dip = (RADIUS / (RADIUS + altitude)).acos() as f32;
        let best = (1..120)
            .map(|k| angle(k as f32 * 10_000.0))
            .fold(-9.0, f32::max);
        assert!((best + dip).abs() < 0.01, "{best} and {dip}");
    }
}
