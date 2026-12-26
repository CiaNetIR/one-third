//! Terrain tiles, the land map and tree placement.
//!
//! All of it samples `simulation::terrain`, so the ground looks exactly where
//! aircraft collide with it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc};

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3, vec3};
use half::f16;
use simulation::terrain;

use crate::sky::parallel;

/// Side of the world covered by the land map and the tile tree, in metres.
pub(crate) const LAND_SIZE: f64 = 81_920.0;
/// Resolution of the land map.
pub(crate) const LAND_MAP: u32 = 2_048;
/// Quads along one side of a terrain tile.
const QUADS: usize = 48;
const SMALLEST_TILE: f64 = 320.0;
/// Side of one tree chunk in metres.
pub(crate) const CHUNK: f64 = 512.0;
/// Distance at which trees disappear, in metres.
pub(crate) const TREE_RANGE: f64 = 9_000.0;

/// Height of the ground at render coordinates.
pub(crate) fn ground(x: f64, z: f64) -> f64 {
    terrain::height(-z, x)
}

/// Heights and soft sun shadows of the whole map.
pub(crate) struct LandMap {
    heights: Vec<f32>,
    /// Height and sun visibility as half floats.
    pub(crate) texels: Vec<f16>,
}

impl LandMap {
    pub(crate) fn new(sun: Vec3) -> Self {
        let n = LAND_MAP as usize;
        let step = LAND_SIZE / n as f64;
        let mut heights = vec![0.0_f32; n * n];
        parallel(&mut heights, n, |row, line| {
            let z = (row as f64 + 0.5) * step - LAND_SIZE / 2.0;
            for (column, out) in line.iter_mut().enumerate() {
                *out = ground((column as f64 + 0.5) * step - LAND_SIZE / 2.0, z) as f32;
            }
        });
        let mut map = Self {
            heights,
            texels: Vec::new(),
        };
        let mut lit = vec![1.0_f32; n * n];
        parallel(&mut lit, n, |row, line| {
            for (column, out) in line.iter_mut().enumerate() {
                let here = map.heights[row * n + column].max(0.0) + 3.0;
                let (mut distance, mut light) = (60.0_f32, 1.0_f32);
                while distance < 9_000.0 {
                    let up = here + distance * sun.y / sun.x.hypot(sun.z);
                    if up > 2_600.0 {
                        break;
                    }
                    let flat = distance / sun.x.hypot(sun.z) / step as f32;
                    let x = column as f32 + sun.x * flat;
                    let y = row as f32 + sun.z * flat;
                    let gap = up - map.texel(x as i32, y as i32);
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

    fn texel(&self, x: i32, y: i32) -> f32 {
        let n = LAND_MAP as i32;
        if x < 0 || y < 0 || x >= n || y >= n {
            return -90.0;
        }
        self.heights[(y * n + x) as usize]
    }

    /// Whether terrain hides a sphere from the camera.
    pub(crate) fn hides(&self, camera: DVec3, centre: DVec3, radius: f64) -> bool {
        let target = centre + DVec3::Y * radius;
        let span = target - camera;
        let distance = span.length();
        if distance < 900.0 {
            return false;
        }
        let steps = (distance / 90.0).clamp(8.0, 90.0) as i32;
        let scale = f64::from(LAND_MAP) / LAND_SIZE;
        (1..steps).any(|i| {
            let t = f64::from(i) / f64::from(steps);
            if t * distance > distance - radius * 1.5 {
                return false;
            }
            let p = camera + span * t;
            let at = |v: f64| ((v + LAND_SIZE / 2.0) * scale) as i32;
            // Margin for the width of the object across the ray.
            f64::from(self.texel(at(p.x), at(p.z))) > p.y + 12.0 + radius * t * 0.4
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
        LAND_SIZE / f64::from(1 << self.level)
    }

    /// Corner with the smallest x and z.
    pub(crate) fn corner(self) -> DVec3 {
        let size = self.size();
        DVec3::new(
            f64::from(self.x) * size - LAND_SIZE / 2.0,
            0.0,
            f64::from(self.z) * size - LAND_SIZE / 2.0,
        )
    }

    /// Side length in metres.
    pub(crate) fn span(self) -> f32 {
        self.size() as f32
    }

    fn children(self) -> [Self; 4] {
        std::array::from_fn(|i| Self {
            level: self.level + 1,
            x: self.x * 2 + (i as i32 & 1),
            z: self.z * 2 + (i as i32 >> 1),
        })
    }
}

/// Terrain vertex relative to the tile corner.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct GroundVertex {
    position: [f32; 3],
    normal: [f32; 3],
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
            position: [
                (x as f64 * step) as f32,
                at(x, z) - drop,
                (z as f64 * step) as f32,
            ],
            normal: vec3(-dx, 2.0 * step as f32, -dz).normalize().to_array(),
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

/// Whether trees may grow here: not on the airfield or under the approach.
fn is_clear(x: f64, z: f64) -> bool {
    let along = -z - terrain::airbase::NORTH;
    let across = x - terrain::airbase::EAST;
    let airfield = (-2_150.0..2_050.0).contains(&along) && (-190.0..660.0).contains(&across);
    let runway_ends = along.abs() < 5_200.0 && across.abs() < 130.0;
    airfield || runway_ends
}

fn build_grove(cx: i32, cz: i32) -> Grove {
    let corner = DVec3::new(f64::from(cx) * CHUNK, 0.0, f64::from(cz) * CHUNK);
    let mut trees: [Vec<Tree>; 3] = Default::default();
    let mut height = 0.0;
    for i in 0..1_500_i64 {
        let (x, z) = (
            corner.x + random(i64::from(cx) * 7_919 + i, i64::from(cz), 1) * CHUNK,
            corner.z + random(i64::from(cx) * 7_919 + i, i64::from(cz), 2) * CHUNK,
        );
        let cover = 0.62 * patches(x / 640.0, z / 640.0) + 0.38 * patches(x / 170.0, z / 170.0);
        let chance = ((cover - 0.44) * 6.5).clamp(0.035, 1.0);
        if random(i, i64::from(cx) * 31 + i64::from(cz), 3) > chance || is_clear(x, z) {
            continue;
        }
        let y = ground(x, z);
        if !(6.5..1_350.0).contains(&y) {
            continue;
        }
        let slope = (ground(x + 6.0, z) - y).hypot(ground(x, z + 6.0) - y) / 6.0;
        if slope > 0.62 {
            continue;
        }
        let pick = random(i, i64::from(cz) * 57 + i64::from(cx), 4);
        let highland = (y / 700.0).clamp(0.0, 1.0);
        let kind = if pick < 0.20 {
            2
        } else if pick < 0.20 + 0.80 * (0.35 + 0.6 * highland) {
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
}

enum Job {
    Tile(TileKey),
    Grove(i32, i32),
}

/// Streams tiles and groves on background threads.
pub(crate) struct Streamer {
    jobs: mpsc::Sender<Job>,
    results: mpsc::Receiver<Built>,
    pending: usize,
    tiles: HashMap<TileKey, Option<(f32, f32)>>,
    groves: HashMap<(i32, i32), bool>,
}

impl Streamer {
    pub(crate) fn new() -> Self {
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
            }
        }
        built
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
        if size > SMALLEST_TILE * 1.01 && distance < size * 1.55 && !flat {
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
        let reach = (TREE_RANGE / CHUNK).ceil() as i32;
        let (cx, cz) = (
            (camera.x / CHUNK).floor() as i32,
            (camera.z / CHUNK).floor() as i32,
        );
        let mut out = Vec::new();
        for ring in 0..=reach {
            for x in -ring..=ring {
                for z in -ring..=ring {
                    if x.abs().max(z.abs()) != ring || x * x + z * z > reach * reach {
                        continue;
                    }
                    let key = (cx + x, cz + z);
                    match self.groves.get(&key) {
                        Some(true) => out.push(key),
                        Some(false) => {}
                        None => {
                            self.groves.insert(key, false);
                            self.pending += 1;
                            let _ = self.jobs.send(Job::Grove(key.0, key.1));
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
        let mut streamer = Streamer::new();
        let camera = DVec3::new(1_600.0, 40.0, 18_700.0);
        let mut tiles = streamer.select(camera);
        while streamer.busy() {
            streamer.collect(1_000);
            tiles = streamer.select(camera);
        }
        let area: f64 = tiles.iter().map(|(key, ..)| key.size().powi(2)).sum();
        assert!((area / LAND_SIZE.powi(2) - 1.0).abs() < 1e-9, "no gaps");
        let finest = tiles.iter().map(|(key, ..)| key.size()).fold(1e9, f64::min);
        assert_eq!(finest, SMALLEST_TILE);
        assert!(tiles.len() < 500, "{} tiles", tiles.len());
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
        let map = LandMap {
            heights: (0..LAND_MAP * LAND_MAP)
                .map(|i| {
                    if (i % LAND_MAP).abs_diff(1_100) < 4 {
                        900.0
                    } else {
                        0.0
                    }
                })
                .collect(),
            texels: Vec::new(),
        };
        let camera = DVec3::new(0.0, 100.0, 0.0);
        assert!(map.hides(camera, DVec3::new(9_000.0, 50.0, 0.0), 40.0));
        assert!(!map.hides(camera, DVec3::new(9_000.0, 3_200.0, 0.0), 40.0));
        assert!(!map.hides(camera, DVec3::new(-9_000.0, 50.0, 0.0), 40.0));
    }
}
