//! Block compression of model textures.
//!
//! BC7 mode 6 keeps colour and opacity in one byte per texel, BC5 the two
//! components of a normal map. Both take a quarter of the plain memory, and the
//! graphics card reads them faster.

/// Block format of a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Blocks {
    /// Four 8-bit channels without compression.
    Plain,
    /// BC7.
    Color,
    /// BC5 of the first two channels.
    Normal,
}

const WEIGHTS: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

/// Packs an RGBA level into blocks; the edge repeats in partial ones.
pub(crate) fn pack(width: u32, height: u32, pixels: &[u8], blocks: Blocks) -> Vec<u8> {
    if blocks == Blocks::Plain {
        return pixels.to_vec();
    }
    let (w, h) = (width as usize, height as usize);
    let (across, down) = (w.div_ceil(4), h.div_ceil(4));
    let mut out = vec![0_u8; across * down * 16];
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get().min(8));
    let rows = down.div_ceil(workers).max(1);
    std::thread::scope(|scope| {
        for (chunk, lines) in out.chunks_mut(rows * across * 16).enumerate() {
            scope.spawn(move || {
                for (i, target) in lines.chunks_exact_mut(16).enumerate() {
                    let (bx, by) = (i % across, i / across + chunk * rows);
                    let block: [[u8; 4]; 16] = std::array::from_fn(|k| {
                        let x = (bx * 4 + k % 4).min(w - 1);
                        let y = (by * 4 + k / 4).min(h - 1);
                        let at = (y * w + x) * 4;
                        [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
                    });
                    if blocks == Blocks::Color {
                        target.copy_from_slice(&color(&block).to_le_bytes());
                    } else {
                        target[..8].copy_from_slice(&single(&block, 0).to_le_bytes());
                        target[8..].copy_from_slice(&single(&block, 1).to_le_bytes());
                    }
                }
            });
        }
    });
    out
}

/// One BC7 block in mode 6.
fn color(block: &[[u8; 4]; 16]) -> u128 {
    let texels = block.map(|t| glam::Vec4::from_array(t.map(f32::from)));
    let mean = texels.iter().sum::<glam::Vec4>() / 16.0;
    // The colours of a block lie close to a line through their mean.
    let mut axis = glam::Vec4::ZERO;
    for t in &texels {
        let d = *t - mean;
        axis += if d.dot(axis) < 0.0 { -d } else { d };
    }
    for _ in 0..3 {
        let next: glam::Vec4 = texels
            .iter()
            .map(|t| {
                let d = *t - mean;
                d * d.dot(axis)
            })
            .sum();
        let length = next.length();
        if length < 1e-4 {
            break;
        }
        axis = next / length;
    }
    let axis = axis.normalize_or_zero();
    let along = texels.map(|t| (t - mean).dot(axis));
    let (low, high) = along
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
    let end = |v: f32| {
        let wanted = (mean + axis * v).clamp(glam::Vec4::ZERO, glam::Vec4::splat(255.0));
        // Seven bits per channel and one shared lowest bit.
        let with = |p: i32| {
            let c = wanted
                .to_array()
                .map(|x| (((x - p as f32) * 0.5 + 0.5) as i32).clamp(0, 127));
            let error: f32 = (0..4)
                .map(|k| ((c[k] * 2 + p) as f32 - wanted[k]).powi(2))
                .sum();
            (error, c, p)
        };
        let (a, b) = (with(0), with(1));
        if a.0 <= b.0 { (a.1, a.2) } else { (b.1, b.2) }
    };
    let (mut first, mut second) = (end(low), end(high));
    let span = (high - low).max(1e-3);
    let mut index = along.map(|v| {
        let share = (v - low) / span * 64.0;
        let guess = (share * 15.0 / 64.0 + 0.5) as usize;
        guess.min(15)
    });
    debug_assert!(WEIGHTS[15] == 64);
    // The first index has only three bits.
    if index[0] > 7 {
        std::mem::swap(&mut first, &mut second);
        index = index.map(|i| 15 - i);
    }
    let (mut bits, mut at) = (0_u128, 0);
    let mut put = |value: usize, count: u32| {
        bits |= (value as u128) << at;
        at += count;
    };
    put(1 << 6, 7);
    for k in 0..4 {
        put(first.0[k] as usize, 7);
        put(second.0[k] as usize, 7);
    }
    put(first.1 as usize, 1);
    put(second.1 as usize, 1);
    for (k, i) in index.into_iter().enumerate() {
        put(i, if k == 0 { 3 } else { 4 });
    }
    bits
}

/// One channel as a BC4 block.
fn single(block: &[[u8; 4]; 16], channel: usize) -> u64 {
    let values = block.map(|t| i32::from(t[channel]));
    let low = values.iter().copied().min().unwrap_or(0);
    let high = values.iter().copied().max().unwrap_or(0);
    let mut bits = high as u64 | (low as u64) << 8;
    if high == low {
        return bits;
    }
    for (k, v) in values.into_iter().enumerate() {
        let step = ((high - v) * 14 + (high - low)) / (2 * (high - low));
        let index = match step {
            0 => 0,
            7 => 1,
            other => other as u64 + 1,
        };
        bits |= index << (16 + 3 * k);
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unpack(bits: u128) -> [[i32; 4]; 16] {
        let take = |at: u32, count: u32| ((bits >> at) & ((1 << count) - 1)) as i32;
        assert_eq!(take(0, 7), 64, "mode 6");
        let end = |side: u32| -> [i32; 4] {
            std::array::from_fn(|k| take(7 + 14 * k as u32 + 7 * side, 7) * 2 + take(63 + side, 1))
        };
        let (a, b) = (end(0), end(1));
        let mut at = 65;
        std::array::from_fn(|k| {
            let count = if k == 0 { 3 } else { 4 };
            let w = WEIGHTS[take(at, count) as usize];
            at += count;
            std::array::from_fn(|c| ((64 - w) * a[c] + w * b[c] + 32) >> 6)
        })
    }

    #[test]
    fn colours_survive_compression() {
        for turn in 0..16 {
            let block: [[u8; 4]; 16] = std::array::from_fn(|i| {
                let v = ((i + turn) % 16) as u8;
                [20 + v * 12, 200 - v * 5, 90 + v, 255]
            });
            for (a, b) in unpack(color(&block)).iter().zip(&block) {
                for c in 0..4 {
                    assert!((a[c] - i32::from(b[c])).abs() <= 7, "{a:?} {b:?}");
                }
            }
        }
        let flat = [[13_u8, 77, 201, 128]; 16];
        for texel in unpack(color(&flat)) {
            for c in 0..4 {
                assert!((texel[c] - i32::from(flat[0][c])).abs() <= 1);
            }
        }
    }

    #[test]
    fn single_channels_survive_compression() {
        let block: [[u8; 4]; 16] = std::array::from_fn(|i| [60 + 9 * i as u8, 0, 0, 0]);
        let bits = single(&block, 0);
        let (high, low) = ((bits & 255) as i32, (bits >> 8 & 255) as i32);
        for (k, texel) in block.iter().enumerate() {
            let index = (bits >> (16 + 3 * k) & 7) as i32;
            let value = match index {
                0 => high,
                1 => low,
                i => ((8 - i) * high + (i - 1) * low) / 7,
            };
            assert!((value - i32::from(texel[0])).abs() <= 11);
        }
    }

    #[test]
    fn partial_blocks_are_filled() {
        let pixels = vec![200_u8; 6 * 2 * 4];
        assert_eq!(pack(6, 2, &pixels, Blocks::Color).len(), 32);
        assert_eq!(pack(6, 2, &pixels, Blocks::Plain).len(), 48);
    }
}
