//! Ground of the whole world: a training island and, north of it, Iran.
//!
//! The renderer samples the same function through the WASM boundary, so what
//! the player sees is exactly what aircraft collide with.

use crate::iran;

/// Radius of the training island in metres; around it there is only open sea.
pub const WORLD_RADIUS: f64 = 34_000.0;

/// Coastal airbase with one runway that points north, towards the sea.
pub mod airbase {
    /// North coordinate of the runway centre, in metres.
    pub const NORTH: f64 = -18_700.0;
    /// East coordinate of the runway centre line, in metres.
    pub const EAST: f64 = 1_600.0;
    /// Elevation of the runway in metres.
    pub const ELEVATION: f64 = 14.0;
    /// Runway length in metres.
    pub const LENGTH: f64 = 3_000.0;
    /// Runway width in metres.
    pub const WIDTH: f64 = 60.0;
    /// Where a scramble starts, metres south of the runway centre.
    pub const THRESHOLD: f64 = 1_380.0;

    /// Weight of the flattened airfield at a position, in `0..=1`.
    pub(super) fn weight(north: f64, east: f64) -> f64 {
        let outside = |offset: f64, low: f64, high: f64| (low - offset).max(offset - high).max(0.0);
        let along = outside(north - NORTH, -1_900.0, 1_850.0);
        let across = outside(east - EAST, -240.0, 560.0);
        let t = (1.0 - along.hypot(across) / 1_100.0).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Obstacle clearance surface south of the runway: it rises 1 in 25.
    pub(super) fn approach_ceiling(north: f64) -> f64 {
        ELEVATION + 0.04 * (NORTH - 1_900.0 - north).max(0.0)
    }

    /// Weight of the approach corridor in which hills are cut down.
    pub(super) fn approach_weight(north: f64, east: f64) -> f64 {
        let distance = NORTH - 1_900.0 - north;
        let side = (east - EAST).abs() - 350.0 - 0.2 * distance.max(0.0);
        let across = (1.0 - side / 1_300.0).clamp(0.0, 1.0);
        let along = (1.0 + distance / 1_300.0).clamp(0.0, 1.0)
            * (1.0 - (distance - 5_000.0) / 2_500.0).clamp(0.0, 1.0);
        let t = across * along;
        t * t * (3.0 - 2.0 * t)
    }

    /// Whether a position lies on the levelled airfield.
    pub fn contains(north: f64, east: f64) -> bool {
        weight(north, east) >= 1.0
    }

    /// Whether a position lies on the runway itself.
    pub fn on_runway(north: f64, east: f64) -> bool {
        (north - NORTH).abs() <= LENGTH / 2.0 && (east - EAST).abs() <= WIDTH / 2.0
    }
}

/// Whether a position lies on the levelled ground of any airport.
pub fn on_airfield(north: f64, east: f64) -> bool {
    airbase::contains(north, east) || airfield(north, east).is_some_and(|(_, level)| level >= 1.0)
}

/// North coordinate of the centre of the map around a position and its radius.
pub fn map_centre(north: f64) -> (f64, f64) {
    if north > iran::NORTH - iran::SIZE / 2.0 - 2_000.0 {
        (iran::NORTH, iran::SIZE / 2.0)
    } else {
        (0.0, WORLD_RADIUS)
    }
}

/// Whether a position lies on the island, on the Iran map or between them.
pub fn in_bounds(north: f64, east: f64) -> bool {
    let island = north.hypot(east) < WORLD_RADIUS * 1.15;
    let strait = (0.0..iran::NORTH).contains(&north) && east.abs() < WORLD_RADIUS;
    let reach = iran::SIZE / 2.0 + 4_000.0;
    island || strait || ((north - iran::NORTH).abs() < reach && east.abs() < reach)
}

/// Airport close to a position and the weight of its levelled ground.
fn airfield(north: f64, east: f64) -> Option<(&'static iran::Airport, f64)> {
    iran::AIRPORTS.iter().find_map(|airport| {
        let close =
            (north - airport.north).abs() < 12_000.0 && (east - airport.east).abs() < 12_000.0;
        let (along, across) = airport.local(north, east);
        let outside = |v: f64, low: f64, high: f64| (low - v).max(v - high).max(0.0);
        let gap = outside(along, -1_900.0, 1_850.0).hypot(outside(across, -240.0, 560.0));
        let corridor = (along.abs() < 9_400.0 && across.abs() < 3_200.0) || gap < 1_100.0;
        (close && corridor).then(|| (airport, smooth(1.0 - gap / 1_100.0)))
    })
}

fn iran_height(north: f64, east: f64) -> f64 {
    let natural = iran::level_sites(north, east, iran::natural_height(north, east));
    let Some((airport, level)) = airfield(north, east) else {
        return natural;
    };
    let elevation = airport.elevation();
    if level >= 1.0 {
        return elevation;
    }
    // Hills are cut down under the approaches at both ends of the runway.
    let (along, across) = airport.local(north, east);
    let distance = along.abs() - 1_900.0;
    let ceiling = elevation + 0.035 * distance.max(0.0);
    let side = across.abs() - 350.0 - 0.2 * distance.max(0.0);
    let weight = smooth(1.0 - side / 1_300.0)
        * smooth(1.0 + distance / 1_300.0)
        * smooth(1.0 - (distance - 5_000.0) / 2_500.0);
    let natural = natural - (natural - ceiling).max(0.0) * weight;
    natural + (elevation - natural) * level
}

/// Terrain height in metres at a north/east position. Negative is under water.
pub fn height(north: f64, east: f64) -> f64 {
    if iran::contains(north, east) {
        return iran_height(north, east);
    }
    let level = airbase::weight(north, east);
    if level >= 1.0 {
        return airbase::ELEVATION;
    }
    let natural = natural_height(north, east);
    let natural = natural
        - (natural - airbase::approach_ceiling(north)).max(0.0)
            * airbase::approach_weight(north, east);
    natural + (airbase::ELEVATION - natural) * level
}

/// Terrain without the airfield.
fn natural_height(north: f64, east: f64) -> f64 {
    let radius = north.hypot(east) / WORLD_RADIUS;
    let warp = 1_400.0 * noise(north / 5_200.0 + 7.3, east / 5_200.0 - 2.1);
    let (x, y) = (north + warp, east - warp);
    let continent = 0.62 * noise(x / 10_500.0 + 11.7, y / 10_500.0 + 3.9)
        + 0.28 * noise(x / 4_700.0 - 5.2, y / 4_700.0 + 8.4)
        + 0.10 * noise(x / 1_900.0 + 1.9, y / 1_900.0 - 6.6);
    let land = continent * 1.9 + 0.02 - radius.powi(6);
    if land < -0.03 {
        return (land * 260.0).max(-90.0);
    }
    // Ridged noise gives sharp crests; amplitude grows inland.
    let (mut ridge, mut weight, mut total) = (0.0, 1.0, 0.0);
    let (mut frequency, mut amplitude) = (1.0 / 4_300.0, 1.0);
    for octave in 0..7 {
        let offset = f64::from(octave) * 17.31;
        let mut value = 1.0 - noise(x * frequency + offset, y * frequency - offset).abs() * 1.35;
        value = value.max(0.0).powi(2) * weight;
        weight = (value * 1.7).clamp(0.0, 1.0);
        ridge += value * amplitude;
        total += amplitude;
        frequency *= 2.07;
        amplitude *= 0.47;
    }
    ridge /= total;
    let inland = (land * 1.5).clamp(0.0, 1.0);
    let hills = 26.0 * (noise(x / 620.0, y / 620.0) + 0.6) * (land * 8.0).clamp(0.0, 1.0);
    land * 130.0 + hills + 2_350.0 * inland.powf(1.35) * ridge.powf(1.7)
}

/// Height of the solid or water surface, whichever is higher.
pub fn surface(north: f64, east: f64) -> f64 {
    height(north, east).max(0.0)
}

/// Smooth step of a value that is first clamped to `0..=1`.
pub(crate) fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash(x: i64, y: i64) -> f64 {
    let mut h = (x as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    (h & 0xFFFF_FFFF) as f64 / f64::from(u32::MAX)
}

/// Gradient noise in roughly `-1..1` with continuous second derivatives.
pub(crate) fn noise(x: f64, y: f64) -> f64 {
    if !x.is_finite() || !y.is_finite() {
        return 0.0;
    }
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let gradient = |i: i64, j: i64| {
        let angle =
            hash((x0 as i64).wrapping_add(i), (y0 as i64).wrapping_add(j)) * std::f64::consts::TAU;
        let (sin, cos) = angle.sin_cos();
        cos * (fx - i as f64) + sin * (fy - j as f64)
    };
    let (u, v) = (fade(fx), fade(fy));
    let low = gradient(0, 0) * (1.0 - u) + gradient(1, 0) * u;
    let high = gradient(0, 1) * (1.0 - u) + gradient(1, 1) * u;
    (low * (1.0 - v) + high * v) * 1.5
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_has_sea_lowland_and_mountains() {
        let (mut sea, mut land, mut peak) = (0, 0, 0.0_f64);
        for i in -60..60 {
            for j in -60..60 {
                let h = height(f64::from(i) * 500.0, f64::from(j) * 500.0);
                assert!(h.is_finite());
                if h < 0.0 {
                    sea += 1;
                } else {
                    land += 1;
                }
                peak = peak.max(h);
            }
        }
        assert!(sea > 4_000 && land > 2_000, "sea {sea}, land {land}");
        assert!((900.0..2_600.0).contains(&peak), "peak {peak}");
    }

    #[test]
    fn terrain_is_continuous() {
        for i in 0..4_000 {
            let x = f64::from(i) * 11.0 - 22_000.0;
            let step = (height(x, 3_000.0) - height(x + 0.5, 3_000.0)).abs();
            assert!(step < 12.0, "cliff of {step} m at {x}");
        }
    }

    #[test]
    fn the_airbase_is_level_and_opens_to_the_sea() {
        let (n, e) = (airbase::NORTH, airbase::EAST);
        for step in -15..=15 {
            let north = n + f64::from(step) * 100.0;
            for east in [e - 30.0, e, e + 30.0, e + 400.0] {
                assert_eq!(height(north, east), airbase::ELEVATION);
            }
        }
        assert!(airbase::on_runway(n + 1_499.0, e - 29.0));
        assert!(!airbase::on_runway(n, e + 31.0));
        // The departure path climbs over water, not into a hill.
        for step in 1..=40 {
            let distance = 1_500.0 + f64::from(step) * 150.0;
            let clear = airbase::ELEVATION + 0.05 * (distance - 1_500.0) + 25.0;
            assert!(height(n + distance, e) < clear, "obstacle at {distance} m");
            // A 3° approach from the south stays above the ground too.
            let glide = airbase::ELEVATION + 0.052 * (distance - 900.0);
            assert!(height(n - distance, e) < glide, "approach at {distance} m");
        }
    }

    #[test]
    fn the_world_edge_is_open_water() {
        assert!(height(WORLD_RADIUS * 1.2, 0.0) < 0.0);
        assert_eq!(surface(0.0, WORLD_RADIUS * 1.3), 0.0);
    }
}
