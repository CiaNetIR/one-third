//! Houses, towers and streets, generated block by block.
//!
//! The grid runs north and east through the whole map. The renderer draws the
//! same blocks that aircraft can hit, and its ground shader paints the streets
//! between them.

use crate::iran::{self, CITIES};
use crate::terrain;

/// Distance between the centre lines of two streets in metres.
pub const BLOCK: f64 = 100.0;
/// Every so many streets one is an avenue.
pub const AVENUE: i64 = 5;
/// Half width of a street and of an avenue, pavements included.
pub const HALF_STREET: f64 = 7.0;
/// Half width of an avenue.
pub const HALF_AVENUE: f64 = 16.0;

/// One building: an upright box whose foot reaches into the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Building {
    /// Centre.
    pub north: f64,
    /// Centre.
    pub east: f64,
    /// Half size to the north.
    pub half_north: f64,
    /// Half size to the east.
    pub half_east: f64,
    /// Height of the foot above the sea.
    pub foot: f64,
    /// Height of the roof above the sea.
    pub roof: f64,
    /// Random number in `0..1` that picks the facade.
    pub look: f64,
}

fn random(x: i64, y: i64, salt: u64) -> f64 {
    let mut h = (x as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
        .wrapping_add(salt.wrapping_mul(0x1656_67B1_9E37_79F9));
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    (h & 0xF_FFFF) as f64 / f64::from(0x10_0000)
}

/// Highest roof that the approach paths of the airports allow at a position.
fn ceiling(north: f64, east: f64) -> f64 {
    iran::AIRPORTS
        .iter()
        .map(|a| {
            let (along, across) = a.local(north, east);
            let beyond = along.abs() - 1_900.0;
            if !(-1_900.0..7_000.0).contains(&beyond) {
                return f64::INFINITY;
            }
            let beside = (across.abs() - 640.0 - 0.12 * beyond.max(0.0)).max(0.0);
            0.022 * beyond.max(0.0) + 0.3 * beside
        })
        .fold(f64::INFINITY, f64::min)
}

/// Free space around a landmark in metres.
fn near_landmark(north: f64, east: f64) -> bool {
    [
        (iran::AZADI, 330.0),
        (iran::MILAD, 190.0),
        (iran::HARBOUR, 215.0),
    ]
    .iter()
    .any(|(place, reach)| (north - place.north).hypot(east - place.east) < *reach)
        || CITIES.iter().any(|city| {
            let (n, e) = iran::mosque(city);
            (north - n).hypot(east - e) < 60.0
        })
}

/// Whether a block lies in a city at all; parks count.
pub fn is_built_up(block_north: i64, block_east: i64) -> bool {
    let (north, east) = (
        (block_north as f64 + 0.5) * BLOCK,
        (block_east as f64 + 0.5) * BLOCK,
    );
    let edge = 0.45 + 0.45 * random(block_north, block_east, 1);
    iran::city_weight(north, east) > edge && ceiling(north, east) > 7.0
}

/// Buildings of the block whose south-west corner is at the given indices.
pub fn buildings(block_north: i64, block_east: i64) -> impl Iterator<Item = Building> {
    let mut out: [Option<Building>; 6] = [None; 6];
    if is_built_up(block_north, block_east) {
        fill(block_north, block_east, &mut out);
    }
    out.into_iter().flatten()
}

fn fill(block_north: i64, block_east: i64, out: &mut [Option<Building>; 6]) {
    let pick = |salt| random(block_north, block_east, salt);
    let border = |index: i64| {
        if index.rem_euclid(AVENUE) == 0 {
            HALF_AVENUE
        } else {
            HALF_STREET
        }
    };
    let (south, north) = (
        block_north as f64 * BLOCK + border(block_north) + 2.0,
        (block_north + 1) as f64 * BLOCK - border(block_north + 1) - 2.0,
    );
    let (west, east) = (
        block_east as f64 * BLOCK + border(block_east) + 2.0,
        (block_east + 1) as f64 * BLOCK - border(block_east + 1) - 2.0,
    );
    let (middle_n, middle_e) = ((south + north) / 2.0, (west + east) / 2.0);
    if near_landmark(middle_n, middle_e) || pick(2) < 0.055 {
        return;
    }
    let city = CITIES
        .iter()
        .min_by(|a, b| {
            let gap = |c: &iran::City| (c.north - middle_n).hypot(c.east - middle_e);
            gap(a).total_cmp(&gap(b))
        })
        .unwrap_or(&CITIES[0]);
    // High-rises gather in the centre and, as in Tehran, towards the north.
    let uptown = ((middle_n - city.north) / city.half_north).clamp(-1.0, 1.0);
    let centre = 1.0
        - ((middle_n - city.north) / city.half_north)
            .hypot((middle_e - city.east) / city.half_east)
            .min(1.0);
    let chance = city.towers * (0.05 + 0.13 * uptown.max(0.0) + 0.16 * centre);
    let limit = ceiling(middle_n, middle_e);
    let mut count = 0;
    let mut add = |n: f64, e: f64, half_n: f64, half_e: f64, tall: f64, salt: u64| {
        let ground = terrain::height(n, e);
        if count < out.len() && ground > 1.0 {
            out[count] = Some(Building {
                north: n,
                east: e,
                half_north: half_n,
                half_east: half_e,
                foot: ground - 9.0,
                roof: ground + tall.min(limit),
                look: pick(salt),
            });
            count += 1;
        }
    };
    let (wide_n, wide_e) = ((north - south) / 2.0, (east - west) / 2.0);
    if pick(3) < chance && limit > 60.0 {
        // A podium with one tower, or a pair of slabs.
        let tall = 45.0 + 95.0 * pick(4) * pick(5) + 40.0 * centre;
        let half = 11.0 + 6.0 * pick(6);
        add(
            middle_n,
            middle_e,
            wide_n * 0.86,
            wide_e * 0.86,
            9.0 + 6.0 * pick(7),
            20,
        );
        if pick(8) < 0.6 {
            add(
                middle_n,
                middle_e,
                half,
                half * (0.8 + 0.7 * pick(9)),
                tall,
                21,
            );
            add(
                middle_n,
                middle_e,
                half * 0.62,
                half * 0.55,
                tall + 6.0 + 9.0 * pick(10),
                21,
            );
        } else {
            for (side, salt) in [(-1.0, 22), (1.0, 23)] {
                let e = middle_e + side * wide_e * 0.46;
                add(
                    middle_n,
                    e,
                    wide_n * 0.62,
                    8.5,
                    tall * (0.72 + 0.2 * pick(salt + 10)),
                    salt,
                );
            }
        }
        return;
    }
    // Rows of apartment houses of four to nine floors around small yards.
    let floors = |salt: u64| {
        let extra = 5.0 * pick(salt + 40).powi(2) * (0.35 + centre + 0.4 * uptown.max(0.0));
        3.3 * (3.0 + 2.0 * pick(salt + 50) + extra).round()
    };
    let split = if pick(11) < 0.5 { 2 } else { 3 };
    for row in 0..2_u64 {
        for column in 0..split {
            let salt = 60 + row * 3 + column;
            if pick(salt) < 0.09 {
                continue;
            }
            let half_e = wide_e / split as f64;
            let half_n = wide_n / 2.0;
            let n = middle_n + (row as f64 - 0.5) * wide_n;
            let e = west + half_e * (2.0 * column as f64 + 1.0);
            let deep = half_n * (0.70 + 0.16 * pick(salt + 70));
            // Houses stand along the street and leave the yard in the middle.
            let shift = (half_n - deep) * (row as f64 * 2.0 - 1.0);
            add(n + shift, e, deep, half_e * 0.93, floors(salt), salt + 80);
        }
    }
}

/// Whether a point is inside a building or a landmark.
pub fn is_inside(north: f64, east: f64, altitude: f64) -> bool {
    if !iran::contains(north, east) {
        return false;
    }
    let near = |place: &iran::Landmark| {
        let (n, e) = (north - place.north, east - place.east);
        (n, e, altitude - terrain::height(place.north, place.east))
    };
    let (n, e, up) = near(&iran::MILAD);
    let reach = match up {
        up if up < 250.0 => 14.0,
        up if up < 306.0 => 30.0,
        up if up < 435.0 => 3.5,
        _ => 0.0,
    };
    if n.hypot(e) < reach {
        return true;
    }
    let (n, e, up) = near(&iran::AZADI);
    // The vault under the tower runs from south to north and is open.
    if up < 46.0 && n.abs() < 9.0 && e.abs() < 11.0 && !(up < 20.0 && e.abs() < 8.0) {
        return true;
    }
    // The terrace of Persepolis is a solid block of stone.
    if iran::terrace_gap(north, east) < 0.0
        && altitude < terrain::height(north, east) + iran::TERRACE_HEIGHT
    {
        return true;
    }
    // Rows of merchant houses stand along the old port.
    let (inland, along) = iran::harbour_place(north, east);
    let row = (21.0..39.0).contains(&inland) || (57.0..75.0).contains(&inland);
    if row && along.abs() < 107.0 && altitude < iran::QUAY + 10.0 {
        return true;
    }
    if altitude > terrain::height(north, east) + 240.0 || iran::city_weight(north, east) <= 0.0 {
        return false;
    }
    let mosque = |city: &iran::City| {
        let (n, e) = iran::mosque(city);
        let (n, e) = (north - n, east - e);
        let up = altitude - terrain::height(north - n, east - e);
        let hall = (6.0..28.0).contains(&n) && e.abs() < 17.0 && up < 12.0;
        let dome = (n - 18.0).hypot(e) < 8.8 && up < 27.0;
        let minaret = (n - 3.2).hypot(e.abs() - 9.2) < 2.2 && up < 38.0;
        hall || dome || minaret
    };
    if CITIES.iter().any(mosque) {
        return true;
    }
    let block = |v: f64| (v / BLOCK).floor() as i64;
    buildings(block(north), block(east)).any(|b| {
        altitude < b.roof
            && (north - b.north).abs() < b.half_north
            && (east - b.east).abs() < b.half_east
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tehran() -> impl Iterator<Item = Building> {
        let c = CITIES[0];
        let (n, e) = ((c.north / BLOCK) as i64, (c.east / BLOCK) as i64);
        (-50..50).flat_map(move |i| (-80..80).flat_map(move |j| buildings(n + i, e + j)))
    }

    #[test]
    fn tehran_has_many_houses_and_some_towers() {
        let all: Vec<_> = tehran().collect();
        let tall = all.iter().filter(|b| b.roof - b.foot > 60.0).count();
        assert!(all.len() > 20_000, "{} buildings", all.len());
        assert!((200..6_000).contains(&tall), "{tall} towers");
    }

    #[test]
    fn the_cities_of_the_south_west_have_houses() {
        for name in ["بوشهر", "یاسوج", "دهدشت"] {
            let c = CITIES
                .iter()
                .find(|c| c.name == name)
                .expect("the city exists");
            let (n, e) = ((c.north / BLOCK) as i64, (c.east / BLOCK) as i64);
            let all: Vec<_> = (-20..20)
                .flat_map(|i| (-20..20).flat_map(move |j| buildings(n + i, e + j)))
                .collect();
            assert!(all.len() > 700, "{name}: {} buildings", all.len());
            for b in &all {
                // No corner of a house may hang in the air.
                for (dn, de) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
                    let ground =
                        terrain::height(b.north + dn * b.half_north, b.east + de * b.half_east);
                    assert!(b.foot < ground, "{name}: a house floats");
                }
                assert!(!terrain::on_airfield(b.north, b.east), "{name}");
            }
        }
    }

    #[test]
    fn streets_and_runways_stay_free() {
        for b in tehran() {
            let gap = |v: f64| {
                let r = v.rem_euclid(BLOCK);
                r.min(BLOCK - r)
            };
            assert!(gap(b.north - b.half_north) >= HALF_STREET);
            assert!(gap(b.east + b.half_east) >= HALF_STREET);
            assert!(!terrain::on_airfield(b.north, b.east));
        }
    }

    #[test]
    fn walls_are_solid_and_the_azadi_vault_is_open() {
        let b = tehran().next().expect("Tehran has houses");
        assert!(is_inside(b.north, b.east, b.roof - 1.0));
        assert!(!is_inside(b.north, b.east, b.roof + 1.0));
        let a = iran::AZADI;
        let ground = terrain::height(a.north, a.east);
        assert!(!is_inside(a.north, a.east, ground + 8.0));
        assert!(is_inside(a.north, a.east, ground + 35.0));
    }
}
