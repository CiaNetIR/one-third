//! Terrain tiles, the land map and tree placement.
//!
//! All of it samples `simulation::terrain`, so the ground looks exactly where
//! aircraft collide with it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc};

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3, vec3};
use half::f16;
use simulation::{city, iran, terrain};

use crate::sky::parallel;

/// Side of the tile tree in metres. It covers the training island and Iran.
pub(crate) const ROOT_SIZE: f64 = 655_360.0;
/// Centre of the tile tree.
pub(crate) const ROOT: (f64, f64) = (0.0, -163_840.0);
/// Side of the area around the camera that the fine land map covers.
pub(crate) const WINDOW: f64 = 81_920.0;
/// Resolution of the land map of the whole tree.
pub(crate) const FAR_MAP: u32 = 1_024;
/// Quads along one side of a terrain tile.
const QUADS: usize = 48;
const SMALLEST_TILE: f64 = 320.0;
/// Side of one tree chunk in metres.
pub(crate) const CHUNK: f64 = 512.0;
/// Distance at which trees disappear, in metres.
pub(crate) const TREE_RANGE: f64 = 9_000.0;
/// Side of one district of a city, a whole number of blocks.
pub(crate) const DISTRICT: f64 = 800.0;

/// Height of the ground at render coordinates.
pub(crate) fn ground(x: f64, z: f64) -> f64 {
    terrain::height(-z, x)
}

/// How green the land is, from 0 in a desert to 1 in a rain forest.
///
/// Clouds from the Caspian Sea rain out on the north side of the Alborz, and
/// oaks grow in the Zagros. The rest of Iran is dry.
pub(crate) fn greenery(x: f64, z: f64) -> f64 {
    let (north, east) = (-z, x);
    if !iran::contains(north, east) {
        return 1.0;
    }
    let (n, e) = (north - iran::NORTH, east);
    let here = iran::broad_height(north, east);
    let mut wet = 0.0_f64;
    if n > 38_000.0 {
        for (dn, de) in [(1.0, 0.0), (0.8, 0.6), (0.8, -0.6)] {
            let mut barrier = 0.0_f64;
            for k in 1..=14 {
                let step = 2_400.0 * f64::from(k);
                let h = iran::broad_height(north + dn * step, east + de * step);
                barrier = barrier.max(h - here);
                if h < 0.0 {
                    // Only the big lake in the north brings rain.
                    let rain = 1.0 - (barrier - 350.0).max(0.0) / 500.0;
                    wet = wet.max(rain * (1.35 - step / 34_000.0));
                    break;
                }
            }
        }
    }
    // Distance from the axis of the Zagros, from the north-west to the south.
    let along = ((60_000.0 - n) * 0.8 + (e + 92_000.0) * 0.6).clamp(0.0, 140_000.0);
    let off = (60_000.0 - along * 0.8 - n).hypot(-92_000.0 + along * 0.6 - e);
    let oaks = 0.30 * (1.0 - off / 22_000.0).clamp(0.0, 1.0);
    let gardens = 0.30 * iran::city_weight(north, east);
    wet.clamp(0.0, 1.0).max(oaks).max(gardens).max(0.06)
}

/// Size of the map of the whole Earth.
pub(crate) const EARTH_MAP: (u32, u32) = (512, 256);

/// Heights of the whole Earth in metres, from the north pole down.
pub(crate) fn earth() -> Vec<f16> {
    iran::decode(include_str!("earth.b64"))
        .into_iter()
        .map(|byte| f16::from_f64(iran::metres(byte)))
        .collect()
}

/// Heights and soft sun shadows of a square of land.
pub(crate) struct LandMap {
    side: usize,
    span: f64,
    /// Centre in render coordinates.
    pub(crate) centre: (f64, f64),
    heights: Vec<f32>,
    /// Half floats: height and sun visibility, and in the map of the whole tree
    /// also how green the land is, and a spare value.
    pub(crate) texels: Vec<f16>,
}

impl LandMap {
    /// Map of the whole tile tree.
    pub(crate) fn far(sun: Vec3) -> Self {
        let mut map = Self::new(sun, ROOT, ROOT_SIZE, FAR_MAP);
        let side = map.side;
        let step = ROOT_SIZE / side as f64;
        let mut green = vec![0.0_f32; side * side];
        parallel(&mut green, side, |row, line| {
            let z = ROOT.1 + (row as f64 + 0.5) * step - ROOT_SIZE / 2.0;
            for (column, out) in line.iter_mut().enumerate() {
                let x = ROOT.0 + (column as f64 + 0.5) * step - ROOT_SIZE / 2.0;
                *out = greenery(x, z) as f32;
            }
        });
        map.texels = map
            .texels
            .chunks_exact(2)
            .zip(&green)
            .flat_map(|(texel, green)| [texel[0], texel[1], f16::from_f32(*green), f16::ONE])
            .collect();
        map
    }

    /// Fine map that covers nothing, until the first real one arrives.
    pub(crate) fn empty() -> Self {
        Self {
            side: 0,
            span: WINDOW,
            centre: (1e9, 1e9),
            heights: Vec::new(),
            texels: Vec::new(),
        }
    }

    /// Fine map around a point.
    pub(crate) fn near(sun: Vec3, camera: DVec3, side: u32) -> Self {
        Self::new(sun, Self::anchor(camera), WINDOW, side)
    }

    /// Centre of the fine map for a camera; it moves in large steps.
    pub(crate) fn anchor(camera: DVec3) -> (f64, f64) {
        let snap = |v: f64| (v / 8_192.0).round() * 8_192.0;
        (snap(camera.x), snap(camera.z))
    }

    fn new(sun: Vec3, centre: (f64, f64), span: f64, side: u32) -> Self {
        let n = side as usize;
        let step = span / n as f64;
        let mut heights = vec![0.0_f32; n * n];
        parallel(&mut heights, n, |row, line| {
            let z = centre.1 + (row as f64 + 0.5) * step - span / 2.0;
            for (column, out) in line.iter_mut().enumerate() {
                let x = centre.0 + (column as f64 + 0.5) * step - span / 2.0;
                *out = ground(x, z) as f32;
            }
        });
        let mut map = Self {
            side: n,
            span,
            centre,
            heights,
            texels: Vec::new(),
        };
        let mut lit = vec![1.0_f32; n * n];
        parallel(&mut lit, n, |row, line| {
            for (column, out) in line.iter_mut().enumerate() {
                let here = map.heights[row * n + column].max(0.0) + 3.0;
                let (mut distance, mut light) = (60.0_f32.max(step as f32 * 0.8), 1.0_f32);
                while distance < 9_000.0 {
                    let up = here + distance * sun.y / sun.x.hypot(sun.z);
                    if up > 3_700.0 {
                        break;
                    }
                    let flat = distance / sun.x.hypot(sun.z) / step as f32;
                    let x = column as f32 + sun.x * flat;
                    let y = row as f32 + sun.z * flat;
                    let gap = up - map.texel(x as i32, y as i32).unwrap_or(-90.0);
                    light = light.min((0.5 + gap / (distance * 0.045)).clamp(0.0, 1.0));
                    distance *= 1.13;
                }
                *out = light;
            }
        });
        map.texels = map
            .heights
            .iter()
            .zip(&lit)
            .flat_map(|(h, l)| [f16::from_f32(*h), f16::from_f32(*l)])
            .collect();
        map
    }

    fn texel(&self, x: i32, y: i32) -> Option<f32> {
        let n = self.side as i32;
        let inside = x >= 0 && y >= 0 && x < n && y < n;
        inside.then(|| self.heights[(y * n + x) as usize])
    }

    /// Height at a position in the render frame, if the map covers it.
    fn height(&self, x: f64, z: f64) -> Option<f32> {
        let scale = self.side as f64 / self.span;
        let at = |v: f64| ((v + self.span / 2.0) * scale).floor() as i32;
        self.texel(at(x - self.centre.0), at(z - self.centre.1))
    }
}

/// The fine and the coarse land map together.
pub(crate) struct Land {
    pub(crate) near: LandMap,
    pub(crate) far: LandMap,
}

impl Land {
    /// Whether terrain hides a sphere from the camera.
    pub(crate) fn hides(&self, camera: DVec3, centre: DVec3, radius: f64) -> bool {
        // Nothing on the ground hides anything from above the highest summit.
        if camera.y > 4_000.0 {
            return false;
        }
        let target = centre + DVec3::Y * radius;
        let span = target - camera;
        let distance = span.length();
        if distance < 900.0 {
            return false;
        }
        let steps = (distance / 90.0).clamp(8.0, 90.0) as i32;
        (1..steps).any(|i| {
            let t = f64::from(i) / f64::from(steps);
            if t * distance > distance - radius * 1.5 {
                return false;
            }
            let p = camera + span * t;
            let height = self.near.height(p.x, p.z);
            let height = height.or_else(|| self.far.height(p.x, p.z));
            // Margin for the width of the object across the ray.
            f64::from(height.unwrap_or(-90.0)) > p.y + 12.0 + radius * t * 0.4
        })
    }
}

/// Position in the tile tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct TileKey {
    level: u8,
    x: i32,
    z: i32,
}

impl TileKey {
    fn size(self) -> f64 {
        ROOT_SIZE / f64::from(1 << self.level)
    }

    /// Corner with the smallest x and z.
    pub(crate) fn corner(self) -> DVec3 {
        let size = self.size();
        DVec3::new(
            ROOT.0 + f64::from(self.x) * size - ROOT_SIZE / 2.0,
            0.0,
            ROOT.1 + f64::from(self.z) * size - ROOT_SIZE / 2.0,
        )
    }

    /// Side length in metres.
    pub(crate) fn span(self) -> f32 {
        self.size() as f32
    }

    /// Distance between two vertices in metres.
    pub(crate) fn step(self) -> f32 {
        (self.size() / QUADS as f64) as f32
    }

    /// Whether the camera has left the tile so far behind that neither it nor
    /// its siblings are in use.
    pub(crate) fn is_far(self, camera: DVec3) -> bool {
        let (size, corner) = (self.size(), self.corner());
        let gap = |v: f64, low: f64| (low - v).max(v - low - size).max(0.0);
        self.level > 3
            && gap(camera.x, corner.x)
                .hypot(gap(camera.z, corner.z))
                .hypot((camera.y - 4_000.0).max(0.0))
                > size * 6.0
    }

    fn children(self) -> [Self; 4] {
        std::array::from_fn(|i| Self {
            level: self.level + 1,
            x: self.x * 2 + (i as i32 & 1),
            z: self.z * 2 + (i as i32 >> 1),
        })
    }
}

/// Terrain vertex; its place in the tile follows from its number.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct GroundVertex {
    height: f32,
    normal: [i8; 4],
}

/// Geometry of one tile.
pub(crate) struct TileMesh {
    pub(crate) vertices: Vec<GroundVertex>,
    pub(crate) low: f32,
    pub(crate) high: f32,
}

fn build_tile(key: TileKey) -> TileMesh {
    let n = QUADS + 1;
    let step = key.size() / QUADS as f64;
    let corner = key.corner();
    let m = n + 2;
    let heights: Vec<f32> = (0..m * m)
        .map(|i| {
            let (x, z) = ((i % m) as f64 - 1.0, (i / m) as f64 - 1.0);
            ground(corner.x + x * step, corner.z + z * step) as f32
        })
        .collect();
    let at = |x: usize, z: usize| heights[(z + 1) * m + x + 1];
    let mut vertices = Vec::with_capacity(n * n + 4 * n);
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    let vertex = |x: usize, z: usize, drop: f32| {
        let i = (z + 1) * m + x + 1;
        let dx = heights[i + 1] - heights[i - 1];
        let dz = heights[i + m] - heights[i - m];
        GroundVertex {
            height: at(x, z) - drop,
            normal: {
                let n = vec3(-dx, 2.0 * step as f32, -dz).normalize() * 127.0;
                [n.x.round() as i8, n.y.round() as i8, n.z.round() as i8, 0]
            },
        }
    };
    for z in 0..n {
        for x in 0..n {
            low = low.min(at(x, z));
            high = high.max(at(x, z));
            vertices.push(vertex(x, z, 0.0));
        }
    }
    // Skirts hide the cracks between levels.
    let drop = (step * 1.2) as f32;
    for i in 0..n {
        vertices.push(vertex(i, 0, drop));
        vertices.push(vertex(i, QUADS, drop));
        vertices.push(vertex(0, i, drop));
        vertices.push(vertex(QUADS, i, drop));
    }
    TileMesh {
        vertices,
        low: low - drop,
        high,
    }
}

/// Index list shared by all tiles.
pub(crate) fn tile_indices() -> Vec<u32> {
    let n = QUADS as u32 + 1;
    let mut out = Vec::new();
    let mut quad = |a: u32, b: u32, c: u32, d: u32| out.extend([a, b, c, b, d, c]);
    for z in 0..QUADS as u32 {
        for x in 0..QUADS as u32 {
            let i = z * n + x;
            quad(i, i + n, i + 1, i + n + 1);
        }
    }
    let skirt = |i: u32, edge: u32| n * n + i * 4 + edge;
    for i in 0..QUADS as u32 {
        quad(i, i + 1, skirt(i, 0), skirt(i + 1, 0));
        let far = QUADS as u32 * n + i;
        quad(far + 1, far, skirt(i + 1, 1), skirt(i, 1));
        quad((i + 1) * n, i * n, skirt(i + 1, 2), skirt(i, 2));
        let right = i * n + QUADS as u32;
        quad(right, right + n, skirt(i, 3), skirt(i + 1, 3));
    }
    out
}

/// Kinds of trees, in the order of their models.
pub(crate) const TREE_MODELS: [&str; 3] = ["tree_pine", "tree_oak", "tree_shrub"];

/// One tree: world position, and scale and turn packed into one number.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Tree {
    pub(crate) position: DVec3,
    pub(crate) yaw: f32,
    pub(crate) scale: f32,
}

impl Tree {
    /// Instance data for impostors.
    pub(crate) fn packed(&self) -> [f32; 4] {
        let turn = (self.yaw / std::f32::consts::TAU).clamp(0.0, 0.99);
        let p = self.position.as_vec3();
        [p.x, p.y, p.z, (self.scale * 100.0).floor() + turn]
    }
}

/// Trees of one square of land, by kind. Their order is random, so any prefix
/// is an even thinning.
pub(crate) struct Grove {
    pub(crate) trees: [Vec<Tree>; 3],
    pub(crate) centre: DVec3,
}

fn random(x: i64, z: i64, salt: u64) -> f64 {
    let mut h = (x as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((z as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
        .wrapping_add(salt.wrapping_mul(0x1656_67B1_9E37_79F9));
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    (h & 0xF_FFFF) as f64 / f64::from(0xF_FFFF)
}

/// Smooth value noise for forest patches.
fn patches(x: f64, z: f64) -> f64 {
    let (x0, z0) = (x.floor(), z.floor());
    let ease = |t: f64| t * t * (3.0 - 2.0 * t);
    let (u, v) = (ease(x - x0), ease(z - z0));
    let at = |dx: i64, dz: i64| random(x0 as i64 + dx, z0 as i64 + dz, 99);
    let near = at(0, 0) * (1.0 - u) + at(1, 0) * u;
    let far = at(0, 1) * (1.0 - u) + at(1, 1) * u;
    near * (1.0 - v) + far * v
}

/// Whether trees must not grow here: on airfields, under approaches and on
/// streets and building plots.
fn is_clear(x: f64, z: f64) -> bool {
    let (north, east) = (-z, x);
    let (along, across) = iran::nearest_airport(north, east).local(north, east);
    let airfield = (-2_150.0..2_050.0).contains(&along) && (-300.0..660.0).contains(&across);
    let runway_ends = along.abs() < 5_200.0 && across.abs() < 130.0;
    if airfield || runway_ends || iran::terrace_gap(north, east) < 25.0 {
        return true;
    }
    let (inland, along) = iran::harbour_place(north, east);
    if (-90.0..100.0).contains(&inland) && along.abs() < 145.0 {
        return true;
    }
    let mosque = |city: &iran::City| {
        let (n, e) = iran::mosque(city);
        (north - n).abs().max((east - e).abs()) < 38.0
    };
    if iran::CITIES.iter().any(mosque) {
        return true;
    }
    let block = |v: f64| (v / city::BLOCK).floor() as i64;
    city::is_built_up(block(north), block(east)) && !in_park(north, east)
}

/// Whether a position lies in a block without buildings, off the street.
fn in_park(north: f64, east: f64) -> bool {
    let block = |v: f64| (v / city::BLOCK).floor();
    let (n, e) = (block(north), block(east));
    let inside = |v: f64| {
        let v = v.rem_euclid(city::BLOCK);
        (city::HALF_AVENUE..city::BLOCK - city::HALF_AVENUE).contains(&v)
    };
    inside(north) && inside(east) && city::buildings(n as i64, e as i64).next().is_none()
}

/// Buildings of one district as the shader reads them, tallest first.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct House {
    /// Centre east and south of the corner of the district, foot and roof.
    place: [f32; 4],
    /// Half size to the east and south, and the look.
    shape: [f32; 3],
    /// Indices of the district, 16 bits each.
    district: u32,
}

/// Buildings of one square of a city.
pub(crate) struct District {
    pub(crate) houses: Vec<House>,
    pub(crate) low: f32,
    pub(crate) high: f32,
}

fn build_district(cx: i32, cz: i32) -> District {
    let blocks = (DISTRICT / city::BLOCK) as i64;
    let (corner_x, corner_z) = (f64::from(cx) * DISTRICT, f64::from(cz) * DISTRICT);
    let mut houses = Vec::new();
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for row in 0..blocks {
        for column in 0..blocks {
            let north = -(i64::from(cz) + 1) * blocks + row;
            let east = i64::from(cx) * blocks + column;
            for b in city::buildings(north, east) {
                low = low.min(b.foot as f32);
                high = high.max(b.roof as f32);
                houses.push(House {
                    place: [
                        (b.east - corner_x) as f32,
                        (-b.north - corner_z) as f32,
                        b.foot as f32,
                        b.roof as f32,
                    ],
                    shape: [b.half_east as f32, b.half_north as f32, b.look as f32],
                    district: ((cx + 32_768) as u32) << 16 | (cz + 32_768) as u32,
                });
            }
        }
    }
    // Any prefix holds the buildings that matter most from afar.
    let tall = |h: &House| h.place[3] - h.place[2];
    houses.sort_by(|a, b| tall(b).total_cmp(&tall(a)));
    District { houses, low, high }
}

fn build_grove(cx: i32, cz: i32) -> Grove {
    let corner = DVec3::new(f64::from(cx) * CHUNK, 0.0, f64::from(cz) * CHUNK);
    let mut trees: [Vec<Tree>; 3] = Default::default();
    let mut height = 0.0;
    let green = {
        let at = |dx: f64, dz: f64| greenery(corner.x + dx * CHUNK, corner.z + dz * CHUNK);
        [at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0), at(1.0, 1.0)]
    };
    for i in 0..1_500_i64 {
        let (x, z) = (
            corner.x + random(i64::from(cx) * 7_919 + i, i64::from(cz), 1) * CHUNK,
            corner.z + random(i64::from(cx) * 7_919 + i, i64::from(cz), 2) * CHUNK,
        );
        let cover = 0.62 * patches(x / 640.0, z / 640.0) + 0.38 * patches(x / 170.0, z / 170.0);
        let (u, v) = ((x - corner.x) / CHUNK, (z - corner.z) / CHUNK);
        let near = green[0] * (1.0 - u) + green[1] * u;
        let far = green[2] * (1.0 - u) + green[3] * u;
        let green = near * (1.0 - v) + far * v;
        let lush = ((green - 0.15) / 0.75).clamp(0.0, 1.0);
        let forest = ((cover - 0.44) * 6.5).clamp(0.035, 1.0);
        let chance = (forest * lush).max(0.10 * green);
        if random(i, i64::from(cx) * 31 + i64::from(cz), 3) > chance || is_clear(x, z) {
            continue;
        }
        let y = ground(x, z);
        if !(6.5..1_600.0).contains(&y) {
            continue;
        }
        let slope = (ground(x + 6.0, z) - y).hypot(ground(x, z + 6.0) - y) / 6.0;
        if slope > 0.62 {
            continue;
        }
        let pick = random(i, i64::from(cz) * 57 + i64::from(cx), 4);
        let highland = (y / 700.0).clamp(0.0, 1.0);
        let shrubs = 0.20 + 0.45 * (1.0 - lush);
        let kind = if pick < shrubs {
            2
        } else if lush > 0.5 && pick < 0.20 + 0.80 * (0.35 + 0.6 * highland) {
            0
        } else {
            1
        };
        let size = 0.72 + 0.62 * random(i, i64::from(cx) - i64::from(cz), 5);
        trees[kind].push(Tree {
            position: DVec3::new(x, y - 0.15, z),
            yaw: (random(i, i64::from(cz), 6) * std::f64::consts::TAU) as f32,
            scale: size as f32,
        });
        height = f64::max(height, y);
    }
    let y = ground(corner.x + CHUNK / 2.0, corner.z + CHUNK / 2.0).max(0.0);
    Grove {
        trees,
        centre: DVec3::new(
            corner.x + CHUNK / 2.0,
            (y + height) / 2.0 + 6.0,
            corner.z + CHUNK / 2.0,
        ),
    }
}

/// Finished background work.
pub(crate) enum Built {
    Tile(TileKey, TileMesh),
    Grove((i32, i32), Grove),
    District((i32, i32), District),
    Land(LandMap),
}

enum Job {
    Tile(TileKey),
    Grove(i32, i32),
    District(i32, i32),
    Land(DVec3),
}

/// State of a square that is loaded around the camera.
type Squares = HashMap<(i32, i32), bool>;

/// Streams scenery on background threads.
pub(crate) struct Streamer {
    jobs: mpsc::Sender<Job>,
    results: mpsc::Receiver<Built>,
    pending: usize,
    tiles: HashMap<TileKey, Option<(f32, f32)>>,
    groves: Squares,
    districts: Squares,
    /// Whether a new fine map is on its way.
    mapping: bool,
}

impl Streamer {
    pub(crate) fn new(sun: Vec3, map_side: u32) -> Self {
        let (jobs, queue) = mpsc::channel::<Job>();
        let (done, results) = mpsc::channel();
        let queue = Arc::new(Mutex::new(queue));
        let workers = std::thread::available_parallelism().map_or(3, |n| n.get().max(2) - 1);
        for _ in 0..workers {
            let (queue, done) = (Arc::clone(&queue), done.clone());
            std::thread::spawn(move || {
                loop {
                    let job = match queue.lock() {
                        Ok(queue) => queue.recv(),
                        Err(_) => return,
                    };
                    let built = match job {
                        Ok(Job::Tile(key)) => Built::Tile(key, build_tile(key)),
                        Ok(Job::Grove(x, z)) => Built::Grove((x, z), build_grove(x, z)),
                        Ok(Job::District(x, z)) => Built::District((x, z), build_district(x, z)),
                        Ok(Job::Land(camera)) => Built::Land(LandMap::near(sun, camera, map_side)),
                        Err(_) => return,
                    };
                    if done.send(built).is_err() {
                        return;
                    }
                }
            });
        }
        Self {
            jobs,
            results,
            pending: 0,
            tiles: HashMap::new(),
            groves: HashMap::new(),
            districts: HashMap::new(),
            mapping: false,
        }
    }

    /// Whether work is still in progress.
    pub(crate) fn busy(&self) -> bool {
        self.pending > 0
    }

    /// Takes finished work, at most `limit` items to keep frames short.
    pub(crate) fn collect(&mut self, limit: usize) -> Vec<Built> {
        let built: Vec<Built> = self.results.try_iter().take(limit).collect();
        self.pending -= built.len();
        for item in &built {
            match item {
                Built::Tile(key, mesh) => {
                    self.tiles.insert(*key, Some((mesh.low, mesh.high)));
                }
                Built::Grove(key, _) => {
                    self.groves.insert(*key, true);
                }
                Built::District(key, _) => {
                    self.districts.insert(*key, true);
                }
                Built::Land(_) => self.mapping = false,
            }
        }
        built
    }

    /// Orders a fine land map around the camera.
    pub(crate) fn map(&mut self, camera: DVec3) {
        if !self.mapping {
            self.mapping = true;
            self.pending += 1;
            let _ = self.jobs.send(Job::Land(camera));
        }
    }

    /// Forgets scenery that the renderer has thrown away.
    pub(crate) fn forget_tile(&mut self, key: &TileKey) {
        self.tiles.remove(key);
    }

    /// Forgets a grove.
    pub(crate) fn forget_grove(&mut self, key: &(i32, i32)) {
        self.groves.remove(key);
    }

    /// Forgets a district.
    pub(crate) fn forget_district(&mut self, key: &(i32, i32)) {
        self.districts.remove(key);
    }

    fn request(&mut self, key: TileKey) -> Option<(f32, f32)> {
        if let Some(state) = self.tiles.get(&key) {
            return *state;
        }
        self.tiles.insert(key, None);
        self.pending += 1;
        // Fails only while the program shuts down.
        let _ = self.jobs.send(Job::Tile(key));
        None
    }

    /// Chooses the tiles to draw: finer ones close to the camera.
    ///
    /// Returns each tile with the lowest and highest point of its surface.
    pub(crate) fn select(&mut self, camera: DVec3) -> Vec<(TileKey, f32, f32)> {
        let mut out = Vec::new();
        let root = TileKey {
            level: 0,
            x: 0,
            z: 0,
        };
        self.descend(root, camera, &mut out);
        out
    }

    fn descend(&mut self, key: TileKey, camera: DVec3, out: &mut Vec<(TileKey, f32, f32)>) {
        let Some((low, high)) = self.request(key) else {
            return;
        };
        let size = key.size();
        let corner = key.corner();
        let gap = |v: f64, low: f64| (low - v).max(v - low - size).max(0.0);
        let above = (camera.y - f64::from(high)).max(0.0);
        let distance = gap(camera.x, corner.x)
            .hypot(gap(camera.z, corner.z))
            .hypot(above);
        // Open sea needs no detail.
        let flat = high < -20.0;
        if size > SMALLEST_TILE * 1.01 && distance < size * 1.5 && !flat {
            let children = key.children();
            let ready = children
                .iter()
                .filter(|child| self.request(**child).is_some())
                .count();
            if ready == 4 {
                for child in children {
                    self.descend(child, camera, out);
                }
                return;
            }
        }
        out.push((key, low, high));
    }

    /// Grid cells whose trees may be visible from the camera.
    pub(crate) fn groves(&mut self, camera: DVec3) -> Vec<(i32, i32)> {
        self.around(camera, TREE_RANGE, CHUNK, false)
    }

    /// Districts whose buildings may be visible from the camera.
    pub(crate) fn districts(&mut self, camera: DVec3, range: f64) -> Vec<(i32, i32)> {
        self.around(camera, range, DISTRICT, true)
    }

    fn around(&mut self, camera: DVec3, range: f64, side: f64, city: bool) -> Vec<(i32, i32)> {
        let reach = (range / side).ceil() as i32;
        let (cx, cz) = (
            (camera.x / side).floor() as i32,
            (camera.z / side).floor() as i32,
        );
        let squares = if city {
            &mut self.districts
        } else {
            &mut self.groves
        };
        let mut out = Vec::new();
        for ring in 0..=reach {
            for x in -ring..=ring {
                for z in -ring..=ring {
                    if x.abs().max(z.abs()) != ring || x * x + z * z > reach * reach {
                        continue;
                    }
                    let key = (cx + x, cz + z);
                    match squares.get(&key) {
                        Some(true) => out.push(key),
                        Some(false) => {}
                        None => {
                            squares.insert(key, false);
                            self.pending += 1;
                            let _ = self.jobs.send(if city {
                                Job::District(key.0, key.1)
                            } else {
                                Job::Grove(key.0, key.1)
                            });
                        }
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_streamer_refines_tiles_near_the_camera() {
        let mut streamer = Streamer::new(Vec3::Y, 64);
        let camera = DVec3::new(1_600.0, 40.0, 18_700.0);
        let mut tiles = streamer.select(camera);
        while streamer.busy() {
            streamer.collect(1_000);
            tiles = streamer.select(camera);
        }
        let area: f64 = tiles.iter().map(|(key, ..)| key.size().powi(2)).sum();
        assert!((area / ROOT_SIZE.powi(2) - 1.0).abs() < 1e-9, "no gaps");
        let finest = tiles.iter().map(|(key, ..)| key.size()).fold(1e9, f64::min);
        assert_eq!(finest, SMALLEST_TILE);
        assert!(tiles.len() < 700, "{} tiles", tiles.len());
    }

    #[test]
    fn the_runway_stays_free_of_trees() {
        for cz in 32..40 {
            for tree in build_grove(3, cz).trees.iter().flatten() {
                assert!(!is_clear(tree.position.x, tree.position.z));
                assert!(tree.position.y > 5.0);
            }
        }
    }

    #[test]
    fn mountains_hide_what_is_behind_them() {
        let flat = |ridge: bool, span: f64| LandMap {
            side: 2_048,
            span,
            centre: (0.0, 0.0),
            heights: (0..2_048_u32 * 2_048)
                .map(|i| {
                    if ridge && (i % 2_048).abs_diff(1_100) < 4 {
                        900.0
                    } else {
                        0.0
                    }
                })
                .collect(),
            texels: Vec::new(),
        };
        let map = Land {
            near: flat(true, WINDOW),
            far: flat(false, ROOT_SIZE),
        };
        let camera = DVec3::new(0.0, 100.0, 0.0);
        assert!(map.hides(camera, DVec3::new(9_000.0, 50.0, 0.0), 40.0));
        assert!(!map.hides(camera, DVec3::new(9_000.0, 3_200.0, 0.0), 40.0));
        assert!(!map.hides(camera, DVec3::new(-9_000.0, 50.0, 0.0), 40.0));
    }

    #[test]
    fn rain_falls_north_of_the_alborz() {
        let at = |n: f64, e: f64| greenery(e, -(iran::NORTH + n));
        assert!(at(80_000.0, -48_000.0) > 0.6, "{}", at(80_000.0, -48_000.0));
        assert!(at(35_000.0, 10_000.0) < 0.2, "the desert is dry");
        assert_eq!(greenery(0.0, 18_000.0), 1.0, "the island is green");
    }

    #[test]
    fn districts_hold_the_buildings_of_the_simulation() {
        let (x, z) = (-30_700.0, -(iran::NORTH + 52_700.0));
        let index = |v: f64| (v / DISTRICT).floor() as i32;
        let district = build_district(index(x), index(z));
        assert!(district.houses.len() > 100);
        for house in &district.houses {
            assert!((0.0..DISTRICT as f32).contains(&house.place[0]));
            assert!((0.0..DISTRICT as f32).contains(&house.place[1]));
            assert!(house.place[3] > house.place[2] + 9.0);
        }
        let empty = build_district(0, 0);
        assert!(empty.houses.is_empty());
    }
}
