//! Precomputed light: atmosphere, ambient light and noise textures.
//!
//! The sky integrates single Rayleigh, Mie and ozone scattering with a
//! constant-phase term for higher orders. It runs on the CPU at start-up.

use glam::{Vec3, vec3};
use half::f16;

/// Size of the sky map; elevation is stored with more rows at the horizon.
pub(crate) const SKY_SIZE: (u32, u32) = (512, 256);
/// Side of the tiling noise texture.
pub(crate) const NOISE_SIZE: u32 = 1024;
/// Side of the volumetric cloud noise.
pub(crate) const CLOUD_SIZE: u32 = 96;

const GROUND: f32 = 6_360_000.0;
const TOP: f32 = 6_440_000.0;
const RAYLEIGH: Vec3 = vec3(5.802e-6, 13.558e-6, 33.1e-6);
const MIE: f32 = 4.4e-6;
const OZONE: Vec3 = vec3(0.65e-6, 1.881e-6, 0.085e-6);
/// Irradiance of the sun above the atmosphere, in renderer units.
const SUN: Vec3 = vec3(21.0, 20.4, 19.6);

/// Runs `f(row, chunk)` over equal chunks on all processor cores.
pub(crate) fn parallel<T: Send>(data: &mut [T], chunk: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let workers = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    let rows = data.len().div_ceil(chunk);
    let band = rows.div_ceil(workers).max(1);
    std::thread::scope(|scope| {
        for (index, part) in data.chunks_mut(band * chunk).enumerate() {
            let f = &f;
            scope.spawn(move || {
                for (row, line) in part.chunks_mut(chunk).enumerate() {
                    f(index * band + row, line);
                }
            });
        }
    });
}

fn exit_distance(origin: Vec3, dir: Vec3, radius: f32) -> f32 {
    let b = origin.dot(dir);
    let c = origin.length_squared() - radius * radius;
    -b + (b * b - c).max(0.0).sqrt()
}

/// Rayleigh, Mie and ozone densities at a height above the ground.
fn densities(height: f32) -> Vec3 {
    vec3(
        (-height / 8_000.0).exp(),
        (-height / 1_200.0).exp(),
        (1.0 - (height - 25_000.0).abs() / 15_000.0).max(0.0),
    )
}

fn extinction(column: Vec3) -> Vec3 {
    let tau = RAYLEIGH * column.x + Vec3::splat(MIE * 1.11) * column.y + OZONE * column.z;
    (-tau).exp()
}

fn sun_transmittance(origin: Vec3, dir: Vec3) -> Vec3 {
    let length = exit_distance(origin, dir, TOP);
    let steps = 24;
    let ds = length / steps as f32;
    let column = (0..steps).fold(Vec3::ZERO, |sum, i| {
        let p = origin + dir * ds * (i as f32 + 0.5);
        sum + densities((p.length() - GROUND).max(0.0)) * ds
    });
    extinction(column)
}

/// Everything the renderer needs to know about the sky.
pub(crate) struct Sky {
    /// Mip levels of the environment map as RGBA half floats.
    pub(crate) levels: Vec<Vec<f16>>,
    /// Irradiance as second-order spherical harmonics.
    pub(crate) harmonics: [[f32; 4]; 9],
    /// Direct irradiance at the ground.
    pub(crate) sun_color: Vec3,
}

impl Sky {
    /// Integrates the sky for a direction towards the sun.
    pub(crate) fn new(sun: Vec3) -> Self {
        let (width, height) = SKY_SIZE;
        let origin = vec3(0.0, GROUND + 600.0, 0.0);
        let sun_color = SUN * sun_transmittance(origin, sun);
        let mut base = vec![Vec3::ZERO; (width * height) as usize];
        parallel(&mut base, width as usize, |row, line| {
            let v = (row as f32 + 0.5) / height as f32 * 2.0 - 1.0;
            let elevation = -v.signum() * v * v * std::f32::consts::FRAC_PI_2;
            for (column, out) in line.iter_mut().enumerate() {
                let azimuth = ((column as f32 + 0.5) / width as f32 - 0.5) * std::f32::consts::TAU;
                let dir = vec3(
                    azimuth.sin() * elevation.cos(),
                    elevation.sin(),
                    -azimuth.cos() * elevation.cos(),
                );
                *out = radiance(origin, dir, sun, sun_color);
            }
        });
        let harmonics = project(&base, width, height);
        let mut levels = Vec::new();
        let (mut w, mut h) = (width as usize, height as usize);
        loop {
            levels.push(
                base.iter()
                    .flat_map(|c| [c.x, c.y, c.z, 1.0].map(f16::from_f32))
                    .collect(),
            );
            if h <= 2 {
                break;
            }
            // Wider than a box, so that rough reflections stay smooth.
            let (nw, nh) = (w / 2, h / 2);
            let source = &base;
            let tap = |x: isize, y: isize| {
                let y = y.clamp(0, h as isize - 1) as usize;
                source[y * w + x.rem_euclid(w as isize) as usize]
            };
            let mut next = vec![Vec3::ZERO; nw * nh];
            for y in 0..nh {
                for x in 0..nw {
                    let mut sum = Vec3::ZERO;
                    for (dy, wy) in [(-1, 1.0), (0, 3.0), (1, 3.0), (2, 1.0_f32)] {
                        for (dx, wx) in [(-1, 1.0), (0, 3.0), (1, 3.0), (2, 1.0_f32)] {
                            sum += tap(2 * x as isize + dx, 2 * y as isize + dy) * wx * wy;
                        }
                    }
                    next[y * nw + x] = sum / 64.0;
                }
            }
            base = next;
            (w, h) = (nw, nh);
        }
        Self {
            levels,
            harmonics,
            sun_color,
        }
    }
}

fn radiance(origin: Vec3, dir: Vec3, sun: Vec3, sun_color: Vec3) -> Vec3 {
    // Below the horizon there is hazy sea.
    let below = (-dir.y).max(0.0);
    let dir = vec3(dir.x, dir.y.abs().max(0.001), dir.z).normalize();
    let length = exit_distance(origin, dir, TOP);
    let c = dir.dot(sun);
    let rayleigh = 0.059_683 * (1.0 + c * c);
    let k = 0.76_f32;
    let mie = 0.119_366 * (1.0 - k * k) * (1.0 + c * c)
        / ((2.0 + k * k) * (1.0 + k * k - 2.0 * k * c).powf(1.5));
    let steps = 40;
    let (mut column, mut light, mut previous) = (Vec3::ZERO, Vec3::ZERO, 0.0);
    for i in 0..steps {
        let t = length * ((i as f32 + 1.0) / steps as f32).powi(2);
        let ds = t - previous;
        let p = origin + dir * (previous + ds * 0.5);
        previous = t;
        let d = densities((p.length() - GROUND).max(0.0));
        column += d * ds;
        let view = extinction(column - d * ds * 0.5);
        let lit = sun_transmittance(p, sun);
        let single = RAYLEIGH * d.x * rayleigh + Vec3::splat(MIE * d.y * mie);
        let multiple = (RAYLEIGH * d.x + Vec3::splat(MIE * d.y)) * 0.030;
        light += view * lit * SUN * (single + multiple) * ds;
    }
    let water = vec3(0.012, 0.030, 0.042) * sun_color * sun.y.max(0.0);
    light.lerp(light * 0.10 + water, (below * 9.0).min(1.0))
}

/// Cosine-convolved spherical harmonics of the environment.
fn project(map: &[Vec3], width: u32, height: u32) -> [[f32; 4]; 9] {
    let mut sums = [Vec3::ZERO; 9];
    let count = 6_000;
    for i in 0..count {
        let y = 1.0 - 2.0 * (i as f32 + 0.5) / count as f32;
        let a = 2.399_963 * i as f32;
        let r = (1.0 - y * y).sqrt();
        let n = vec3(r * a.cos(), y, r * a.sin());
        let elevation = y.asin() / std::f32::consts::FRAC_PI_2;
        let v = 0.5 - 0.5 * elevation.signum() * elevation.abs().sqrt();
        let u = n.x.atan2(-n.z) / std::f32::consts::TAU + 0.5;
        let column = ((u * width as f32) as u32).min(width - 1);
        let row = ((v * height as f32) as u32).min(height - 1);
        let c = map[(row * width + column) as usize];
        let basis = [
            0.282_095,
            0.488_603 * n.y,
            0.488_603 * n.z,
            0.488_603 * n.x,
            1.092_548 * n.x * n.y,
            1.092_548 * n.y * n.z,
            0.315_392 * (3.0 * n.z * n.z - 1.0),
            1.092_548 * n.x * n.z,
            0.546_274 * (n.x * n.x - n.y * n.y),
        ];
        for (sum, b) in sums.iter_mut().zip(basis) {
            *sum += c * b;
        }
    }
    let weight = 4.0 * std::f32::consts::PI / count as f32;
    let band = |i: usize| match i {
        0 => std::f32::consts::PI,
        1..=3 => 2.094_395,
        _ => std::f32::consts::FRAC_PI_4,
    };
    std::array::from_fn(|i| {
        let c = sums[i] * weight * band(i);
        [c.x, c.y, c.z, 0.0]
    })
}

fn hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = (x as u32)
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add((y as u32).wrapping_mul(0x85EB_CA77))
        .wrapping_add((z as u32).wrapping_mul(0xC2B2_AE3D))
        .wrapping_add(seed.wrapping_mul(0x27D4_EB2F));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

fn unit(h: u32) -> f32 {
    (h & 0xFFFF) as f32 / 65_535.0
}

/// Tiling gradient noise in three dimensions, roughly `-1..1`.
fn perlin(p: Vec3, period: i32, seed: u32) -> f32 {
    let base = p.floor();
    let f = p - base;
    let u = f * f * f * (f * (f * 6.0 - Vec3::splat(15.0)) + Vec3::splat(10.0));
    let corner = |dx: i32, dy: i32, dz: i32| {
        let h = hash(
            (base.x as i32 + dx).rem_euclid(period),
            (base.y as i32 + dy).rem_euclid(period),
            (base.z as i32 + dz).rem_euclid(period),
            seed,
        );
        let g = vec3(unit(h), unit(h.rotate_left(11)), unit(h.rotate_left(21))) * 2.0 - Vec3::ONE;
        g.dot(f - vec3(dx as f32, dy as f32, dz as f32))
    };
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let layer = |dz: i32| {
        mix(
            mix(corner(0, 0, dz), corner(1, 0, dz), u.x),
            mix(corner(0, 1, dz), corner(1, 1, dz), u.x),
            u.y,
        )
    };
    mix(layer(0), layer(1), u.z) * 1.35
}

/// Tiling inverted cellular noise in `0..1`; 1 at the cell centres.
fn worley(p: Vec3, period: i32, seed: u32) -> f32 {
    let base = p.floor();
    let mut best = 9.0_f32;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let cell = base + vec3(dx as f32, dy as f32, dz as f32);
                let h = hash(
                    (cell.x as i32).rem_euclid(period),
                    (cell.y as i32).rem_euclid(period),
                    (cell.z as i32).rem_euclid(period),
                    seed,
                );
                let point = cell + vec3(unit(h), unit(h.rotate_left(11)), unit(h.rotate_left(21)));
                best = best.min(point.distance_squared(p));
            }
        }
    }
    (1.0 - best.sqrt()).max(0.0)
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Volumetric noise: a cloud shape and three cellular octaves.
pub(crate) fn cloud_noise() -> Vec<u8> {
    let n = CLOUD_SIZE as usize;
    let mut data = vec![0_u8; n * n * n * 4];
    parallel(&mut data, n * n * 4, |z, slab| {
        for y in 0..n {
            for x in 0..n {
                let p = vec3(x as f32, y as f32, z as f32) / n as f32;
                let fbm: f32 = (0..4)
                    .map(|o| {
                        let k = 4 << o;
                        perlin(p * k as f32, k, 5 + o) * 0.5_f32.powi(o as i32)
                    })
                    .sum();
                let w = |k: i32, seed| worley(p * k as f32, k, seed);
                let (a, b, c) = (w(4, 71), w(9, 72), w(18, 73));
                let cells = a * 0.625 + b * 0.25 + c * 0.125;
                // Perlin noise remapped by cells gives connected billows.
                let soft = 0.5 + 0.5 * fbm;
                let shape = (soft - (1.0 - cells) * 0.55) / (1.0 - (1.0 - cells) * 0.55);
                let out = (y * n + x) * 4;
                slab[out] = byte(shape * 1.12);
                slab[out + 1] = byte(b * 0.62 + c * 0.38);
                slab[out + 2] = byte(c * 0.6 + w(27, 74) * 0.4);
                slab[out + 3] = byte(w(27, 74) * 0.65 + w(36, 75) * 0.35);
            }
        }
    });
    data
}

/// Tiling two-dimensional noise with four independent spectra.
pub(crate) fn surface_noise() -> Vec<u8> {
    let n = NOISE_SIZE as usize;
    let mut data = vec![0_u8; n * n * 4];
    parallel(&mut data, n * 4, |y, line| {
        for x in 0..n {
            let p = vec3(x as f32 / n as f32, y as f32 / n as f32, 0.0);
            let fbm = |first: i32, octaves: i32, gain: f32, seed: u32| -> f32 {
                let (mut sum, mut amplitude, mut total) = (0.0, 1.0, 0.0);
                for o in 0..octaves {
                    let k = first << o;
                    sum += perlin(
                        vec3(p.x * k as f32, p.y * k as f32, 0.37),
                        k,
                        seed + o as u32,
                    ) * amplitude;
                    total += amplitude;
                    amplitude *= gain;
                }
                sum / total
            };
            let out = x * 4;
            line[out] = byte(0.5 + 0.95 * fbm(4, 5, 0.5, 11));
            line[out + 1] = byte(0.5 + 1.05 * fbm(8, 6, 0.55, 31));
            line[out + 2] = byte(0.5 + 1.15 * fbm(24, 5, 0.68, 51));
            line[out + 3] = byte(worley(vec3(p.x * 24.0, p.y * 24.0, 0.5), 24, 91));
        }
    });
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_low_sun_is_redder_and_dimmer() {
        let origin = vec3(0.0, GROUND + 600.0, 0.0);
        let high = sun_transmittance(origin, Vec3::Y);
        let low = sun_transmittance(origin, vec3(1.0, 0.03, 0.0).normalize());
        assert!(high.x > 0.85 && low.x < high.x);
        assert!(low.x / low.z > 2.0 * high.x / high.z);
    }

    #[test]
    fn the_zenith_is_blue_and_ambient_light_comes_from_above() {
        let sky = Sky::new(vec3(0.5, 0.6, 0.3).normalize());
        let (width, _) = SKY_SIZE;
        let zenith = &sky.levels[0][(width as usize * 4) * 2..][..3];
        assert!(zenith[2].to_f32() > 1.8 * zenith[0].to_f32());
        assert!(sky.harmonics[1][2] > 0.0);
    }

    #[test]
    fn noise_tiles_without_seams() {
        let p = vec3(0.0, 2.4, 1.7);
        let q = p + vec3(8.0, 0.0, 0.0);
        assert!((perlin(p, 8, 3) - perlin(q, 8, 3)).abs() < 1e-5);
        assert!((worley(p, 8, 3) - worley(q, 8, 3)).abs() < 1e-5);
    }
}
