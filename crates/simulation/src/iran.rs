//! Relief, airports, cities and landmarks of the Iran map.
//!
//! The relief comes from ETOPO1 (see `assets/scripts/make_relief.py`). The map
//! is azimuthal equidistant around Tehran at 1:3 in the city and up to 1:7 far
//! away, and heights are scaled by [`HEIGHT_SCALE`], which keeps slopes real.

use std::sync::OnceLock;

use crate::terrain::{airbase, noise, smooth};

/// Side of the map in metres.
pub const SIZE: f64 = 327_680.0;
/// North coordinate of the centre of the map; the training island lies south.
pub const NORTH: f64 = 215_000.0;
/// Heights on the map relative to those in nature.
pub const HEIGHT_SCALE: f64 = 0.62;
const CELLS: usize = 512;
const CELL: f64 = SIZE / CELLS as f64;

struct Relief {
    /// Metres above the sea.
    height: Vec<f32>,
    /// Relief around a cell, which sets the strength of the fine detail.
    rough: Vec<f32>,
}

fn sextet(c: u8) -> Option<u32> {
    Some(u32::from(match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => return None,
    }))
}

/// Decodes Base64 text; everything outside the alphabet is skipped.
pub fn decode(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut bits, mut count) = (0_u32, 0);
    for value in text.bytes().filter_map(sextet) {
        bits = bits << 6 | value;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count & 0xFF) as u8);
        }
    }
    out
}

/// Metres in nature for one byte of the relief data.
pub fn metres(byte: u8) -> f64 {
    let v = f64::from(byte);
    if byte > 40 {
        ((v - 41.0) / 214.0).powi(2) * 5_700.0
    } else {
        -((40.0 - v) / 40.0).powi(2) * 6_400.0
    }
}

fn relief() -> &'static Relief {
    static RELIEF: OnceLock<Relief> = OnceLock::new();
    RELIEF.get_or_init(|| {
        let bytes = decode(include_str!("iran_relief.b64"));
        let height: Vec<f32> = (0..CELLS * CELLS)
            .map(|i| {
                let h = metres(bytes.get(i).copied().unwrap_or(0)) * HEIGHT_SCALE;
                h.max(-90.0) as f32
            })
            .collect();
        let rough = (0..CELLS * CELLS)
            .map(|i| {
                let (row, column) = ((i / CELLS) as isize, (i % CELLS) as isize);
                let (mut low, mut high) = (f32::MAX, f32::MIN);
                for dy in -2..=2 {
                    for dx in -2..=2 {
                        let y = (row + dy).clamp(0, CELLS as isize - 1) as usize;
                        let x = (column + dx).clamp(0, CELLS as isize - 1) as usize;
                        let h = height[y * CELLS + x];
                        low = low.min(h);
                        high = high.max(h);
                    }
                }
                high - low
            })
            .collect();
        Relief { height, rough }
    })
}

/// Smooth cubic B-spline sample; row 0 is the south.
fn sample(grid: &[f32], north: f64, east: f64) -> f64 {
    let y = (north - NORTH + SIZE / 2.0) / CELL - 0.5;
    let x = (east + SIZE / 2.0) / CELL - 0.5;
    let (y0, x0) = (y.floor(), x.floor());
    let weights = |t: f64| {
        let (a, b) = (1.0 - t, t);
        [
            a * a * a / 6.0,
            (3.0 * t * t * t - 6.0 * t * t + 4.0) / 6.0,
            (3.0 * a * a * a - 6.0 * a * a + 4.0) / 6.0,
            b * b * b / 6.0,
        ]
    };
    let (wy, wx) = (weights(y - y0), weights(x - x0));
    let clamp = |v: f64| v.clamp(0.0, CELLS as f64 - 1.0) as usize;
    let mut sum = 0.0;
    for (i, wy) in wy.iter().enumerate() {
        let row = clamp(y0 + i as f64 - 1.0) * CELLS;
        for (j, wx) in wx.iter().enumerate() {
            sum += wy * wx * f64::from(grid[row + clamp(x0 + j as f64 - 1.0)]);
        }
    }
    sum
}

/// Broad relief without the fine detail, in metres.
pub fn broad_height(north: f64, east: f64) -> f64 {
    sample(&relief().height, north, east)
}

/// Whether a position lies on the Iran map.
pub fn contains(north: f64, east: f64) -> bool {
    (north - NORTH).abs() < SIZE / 2.0 && east.abs() < SIZE / 2.0
}

/// Ground without airfields, in metres.
pub(crate) fn natural_height(north: f64, east: f64) -> f64 {
    let relief = relief();
    let base = sample(&relief.height, north, east);
    if base < -30.0 {
        return base;
    }
    let rough = sample(&relief.rough, north, east);
    let calm = 1.0 - 0.92 * city_weight(north, east);
    // Folded ridges, like those of the Zagros, plus gentle desert swells.
    let warp = 420.0 * noise(north / 2_900.0 + 3.1, east / 2_900.0 - 7.7);
    let (x, y) = (north + warp, east - warp);
    let (mut ridge, mut weight, mut total) = (0.0, 1.0, 0.0);
    let (mut frequency, mut amplitude) = (1.0 / 2_600.0, 1.0);
    for octave in 0..6 {
        let offset = f64::from(octave) * 13.7;
        let mut value = 1.0 - noise(x * frequency + offset, y * frequency - offset).abs() * 1.4;
        value = value.max(0.0).powi(2) * weight;
        weight = (value * 1.7).clamp(0.0, 1.0);
        ridge += value * amplitude;
        total += amplitude;
        frequency *= 2.05;
        amplitude *= 0.48;
    }
    let folds = (ridge / total - 0.38) * (rough * 0.55).min(420.0);
    let swells = 5.0 * noise(x / 900.0, y / 900.0) + 1.6 * noise(x / 210.0, y / 210.0);
    let inland = smooth((base + 2.0) / 45.0);
    base + (folds + swells) * inland * calm
}

/// An airport with one runway; its frame has the origin at the runway centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Airport {
    /// Name in Persian.
    pub name: &'static str,
    /// Number at the end of the runway where flights start.
    pub runway: &'static str,
    /// North coordinate of the runway centre in metres.
    pub north: f64,
    /// East coordinate of the runway centre in metres.
    pub east: f64,
    /// Direction of the runway in degrees.
    pub heading: f64,
}

const fn airport(
    name: &'static str,
    runway: &'static str,
    north: f64,
    east: f64,
    heading: f64,
) -> Airport {
    Airport {
        name,
        runway,
        north: NORTH + north,
        east,
        heading,
    }
}

/// Airports on the Iran map; Mehrabad is the first.
pub static AIRPORTS: [Airport; 11] = [
    airport("مهرآباد تهران", "۲۹", 51_610.0, -33_070.0, 290.0),
    airport("امام خمینی", "۲۹", 43_640.0, -36_750.0, 290.0),
    airport("اصفهان", "۲۶", -8_500.0, -23_160.0, 260.0),
    airport("شیراز", "۲۹", -62_510.0, -11_890.0, 290.0),
    airport("مشهد", "۳۱", 67_110.0, 91_260.0, 310.0),
    airport("تبریز", "۳۰", 100_860.0, -109_340.0, 300.0),
    airport("رشت", "۲۷", 87_330.0, -61_970.0, 270.0),
    airport("پایگاه بوشهر", "۳۱", -72_400.0, -39_900.0, 310.0),
    airport("بندرعباس", "۲۱", -97_140.0, 48_300.0, 210.0),
    airport("کیش", "۰۹", -111_150.0, 10_160.0, 90.0),
    airport("یاسوج", "۱۷", -42_600.0, -24_600.0, 170.0),
];

/// The airbase of the training island.
pub static ISLAND: Airport = Airport {
    name: "پایگاه جزیره",
    runway: "۳۶",
    north: airbase::NORTH,
    east: airbase::EAST,
    heading: 0.0,
};

/// Every airport of the world; the island comes last.
pub fn airports() -> impl Iterator<Item = &'static Airport> {
    AIRPORTS.iter().chain(std::iter::once(&ISLAND))
}

/// Airport closest to a position.
pub fn nearest_airport(north: f64, east: f64) -> &'static Airport {
    let gap = |a: &Airport| (a.north - north).hypot(a.east - east);
    airports()
        .min_by(|a, b| gap(a).total_cmp(&gap(b)))
        .unwrap_or(&ISLAND)
}

impl Airport {
    /// Elevation of the airfield in metres.
    pub fn elevation(&self) -> f64 {
        static LEVELS: OnceLock<[f64; AIRPORTS.len()]> = OnceLock::new();
        let levels = LEVELS.get_or_init(|| {
            std::array::from_fn(|i| {
                let a = &AIRPORTS[i];
                natural_height(a.north, a.east).max(6.0).round()
            })
        });
        AIRPORTS
            .iter()
            .position(|other| other.name == self.name)
            .map_or(airbase::ELEVATION, |index| levels[index])
    }

    /// Metres along and to the right of the runway.
    pub fn local(&self, north: f64, east: f64) -> (f64, f64) {
        let (sin, cos) = self.heading.to_radians().sin_cos();
        let (n, e) = (north - self.north, east - self.east);
        (n * cos + e * sin, e * cos - n * sin)
    }

    /// North and east of a point in the frame of the runway.
    pub fn world(&self, along: f64, across: f64) -> (f64, f64) {
        let (sin, cos) = self.heading.to_radians().sin_cos();
        (
            self.north + along * cos - across * sin,
            self.east + along * sin + across * cos,
        )
    }
}

/// A city that is drawn with houses and streets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct City {
    /// Name in Persian.
    pub name: &'static str,
    /// Coordinates of the centre in metres.
    pub north: f64,
    /// East coordinate of the centre.
    pub east: f64,
    /// Half extent to the north in metres.
    pub half_north: f64,
    /// Half extent to the east in metres.
    pub half_east: f64,
    /// Share of high-rise blocks relative to Tehran.
    pub towers: f64,
}

const fn city(name: &'static str, at: (f64, f64), half: (f64, f64), towers: f64) -> City {
    City {
        name,
        north: NORTH + at.0,
        east: at.1,
        half_north: half.0,
        half_east: half.1,
        towers,
    }
}

/// Cities; Tehran is the first.
pub static CITIES: [City; 11] = [
    city("تهران", (52_700.0, -30_700.0), (4_600.0, 7_400.0), 1.0),
    city("کرج", (55_600.0, -42_600.0), (1_900.0, 2_700.0), 0.35),
    city("قم", (26_500.0, -41_310.0), (1_900.0, 2_000.0), 0.15),
    city("اصفهان", (-11_600.0, -27_600.0), (2_300.0, 2_500.0), 0.2),
    city("شیراز", (-58_800.0, -14_600.0), (2_000.0, 2_500.0), 0.3),
    city("مشهد", (71_200.0, 88_000.0), (2_300.0, 2_800.0), 0.5),
    city("تبریز", (97_600.0, -106_000.0), (1_900.0, 2_600.0), 0.35),
    city("بندرعباس", (-95_600.0, 45_300.0), (1_300.0, 2_100.0), 0.2),
    city("بوشهر", (-69_400.0, -38_500.0), (1_500.0, 1_500.0), 0.2),
    city("یاسوج", (-44_550.0, -29_350.0), (1_000.0, 1_100.0), 0.12),
    city("دهدشت", (-42_300.0, -44_950.0), (1_000.0, 1_200.0), 0.05),
];

/// Weight of the built-up area at a position: 1 inside a city, 0 far away.
pub fn city_weight(north: f64, east: f64) -> f64 {
    CITIES
        .iter()
        .map(|c| {
            let (n, e) = (
                (north - c.north) / c.half_north,
                (east - c.east) / c.half_east,
            );
            let squared = n * n + e * e;
            if squared > 2.0 {
                0.0
            } else {
                smooth((1.32 - squared.sqrt()) / 0.32)
            }
        })
        .fold(0.0, f64::max)
}

/// A place worth a visit, shown to the pilot in peaceful flights.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Landmark {
    /// Name in Persian.
    pub name: &'static str,
    /// North coordinate in metres.
    pub north: f64,
    /// East coordinate in metres.
    pub east: f64,
}

const fn landmark(name: &'static str, north: f64, east: f64) -> Landmark {
    Landmark {
        name,
        north: NORTH + north,
        east,
    }
}

/// Azadi Tower.
pub static AZADI: Landmark = landmark("برج آزادی", 53_350.0, -33_050.0);
/// Milad Tower.
pub static MILAD: Landmark = landmark("برج میلاد", 54_250.0, -31_280.0);
/// Persepolis, near Shiraz.
pub static PERSEPOLIS: Landmark = landmark("تخت جمشید", -55_770.0, -6_950.0);
/// Half size of the terrace of Persepolis to the north and to the east.
pub const TERRACE: (f64, f64) = (150.0, 105.0);
/// Height of the terrace above the plain in metres.
pub const TERRACE_HEIGHT: f64 = 12.0;

/// Distance to the edge of the terrace; zero or less is on it.
pub fn terrace_gap(north: f64, east: f64) -> f64 {
    let n = (north - PERSEPOLIS.north).abs() - TERRACE.0;
    let e = (east - PERSEPOLIS.east).abs() - TERRACE.1;
    if n > 0.0 && e > 0.0 {
        n.hypot(e)
    } else {
        n.max(e)
    }
}

/// Old port of Bushehr: the edge of its quay on the shore.
pub static HARBOUR: Landmark = landmark("بندر قدیم بوشهر", -69_600.0, -38_990.0);
/// Height of the quay above the sea in metres.
pub const QUAY: f64 = 2.4;

/// Metres inland and along the shore (to the north-west) from the quay's edge.
pub fn harbour_place(north: f64, east: f64) -> (f64, f64) {
    let (n, e) = (north - HARBOUR.north, east - HARBOUR.east);
    let half = std::f64::consts::FRAC_1_SQRT_2;
    ((n + e) * half, (n - e) * half)
}

/// Where the main mosque of a city stands, in the middle of a block.
pub fn mosque(city: &City) -> (f64, f64) {
    let middle = |v: f64| (v / 100.0).floor() * 100.0 + 50.0;
    (middle(city.north), middle(city.east))
}

/// Digs the basin of the port and levels the ground behind its quay.
fn level_harbour(north: f64, east: f64, natural: f64) -> f64 {
    let (inland, along) = harbour_place(north, east);
    let outside = |v: f64, low: f64, high: f64| (low - v).max(v - high).max(0.0);
    let gap = outside(inland, -75.0, 92.0).hypot(outside(along, -135.0, 135.0));
    if gap >= 90.0 {
        return natural;
    }
    let made = -6.0 + (QUAY - 0.08 + 6.0) * smooth((inland - 5.0) / 14.0);
    natural + (made - natural) * smooth(1.0 - gap / 90.0)
}

/// Levels the ground around the old terrace and the port, as their builders did.
pub(crate) fn level_sites(north: f64, east: f64, natural: f64) -> f64 {
    let natural = level_harbour(north, east, natural);
    let gap = terrace_gap(north, east);
    if gap > 460.0 {
        return natural;
    }
    static PLAIN: OnceLock<f64> = OnceLock::new();
    let plain = *PLAIN.get_or_init(|| natural_height(PERSEPOLIS.north, PERSEPOLIS.east));
    natural + (plain - natural) * smooth(1.0 - (gap - 60.0) / 400.0)
}

/// Mountains, buildings and seas to visit.
pub static LANDMARKS: [Landmark; 10] = [
    AZADI,
    MILAD,
    landmark("قلهٔ دماوند", 58_780.0, -15_790.0),
    landmark("دریای خزر", 92_000.0, -30_000.0),
    PERSEPOLIS,
    landmark("تنگهٔ هرمز", -107_390.0, 49_980.0),
    landmark("شهر بوشهر", -69_400.0, -38_500.0),
    HARBOUR,
    landmark("شهر یاسوج", -44_550.0, -29_350.0),
    landmark("شهر دهدشت", -42_300.0, -44_950.0),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain;

    #[test]
    fn base64_is_decoded() {
        assert_eq!(decode("QUlS\nIQ=="), b"AIR!");
        assert_eq!(decode(include_str!("iran_relief.b64")).len(), CELLS * CELLS);
    }

    #[test]
    fn the_relief_matches_the_geography_of_iran() {
        let at = |north: f64, east: f64| terrain::height(NORTH + north, east);
        assert!(at(100_000.0, -30_000.0) < 0.0, "the Caspian Sea");
        assert!(at(-107_000.0, 0.0) < 0.0, "the Persian Gulf");
        let tehran = at(52_000.0, -32_000.0) / HEIGHT_SCALE;
        assert!((1_000.0..1_500.0).contains(&tehran), "Tehran {tehran}");
        let damavand = (-8..=8)
            .flat_map(|i| (-8..=8).map(move |j| (i, j)))
            .map(|(i, j)| {
                at(
                    58_780.0 + f64::from(i) * 200.0,
                    -15_790.0 + f64::from(j) * 200.0,
                )
            })
            .fold(0.0, f64::max);
        assert!(damavand > 2_200.0, "Damavand {damavand}");
        assert!(at(-20_000.0, 16_000.0) > 500.0, "the central plateau");
    }

    #[test]
    fn airfields_are_level_and_clear() {
        for a in &AIRPORTS {
            for (along, across) in [(0.0, 0.0), (-1_490.0, 25.0), (1_490.0, -25.0), (0.0, 400.0)] {
                let (n, e) = a.world(along, across);
                assert_eq!(terrain::height(n, e), a.elevation(), "{}", a.name);
                assert!(terrain::on_airfield(n, e));
                let (back, side) = a.local(n, e);
                assert!((back - along).abs() < 1e-6 && (side - across).abs() < 1e-6);
            }
            // The departure path climbs at 5 % without an obstacle.
            for step in 1..=30 {
                let distance = 1_500.0 + f64::from(step) * 150.0;
                let (n, e) = a.world(distance, 0.0);
                let clear = a.elevation() + 0.05 * (distance - 1_500.0) + 25.0;
                assert!(
                    terrain::surface(n, e) < clear,
                    "{}: obstacle at {distance}",
                    a.name
                );
            }
        }
    }

    #[test]
    fn the_map_has_no_cliffs() {
        for i in 0..20_000 {
            let north = NORTH - 160_000.0 + f64::from(i) * 16.0;
            let step =
                (terrain::height(north, -31_000.0) - terrain::height(north + 0.5, -31_000.0)).abs();
            assert!(step < 2.0, "{step} m at {north}");
        }
    }
}
