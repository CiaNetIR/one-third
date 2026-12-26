// Procedural textures shared by the terrain, ocean, clouds and particles.
import * as THREE from "three";

function lattice(period, seed) {
  const values = new Float32Array(period * period);
  let s = seed * 7919 + 17;
  for (let i = 0; i < values.length; i++) {
    s = (Math.imul(s, 1664525) + 1013904223) >>> 0;
    values[i] = s / 4294967296;
  }
  return (x, y) => {
    const x0 = Math.floor(x), y0 = Math.floor(y);
    let fx = x - x0, fy = y - y0;
    fx = fx * fx * (3 - 2 * fx);
    fy = fy * fy * (3 - 2 * fy);
    const at = (i, j) => values[(((y0 + j) % period) + period) % period * period + ((((x0 + i) % period) + period) % period)];
    const a = at(0, 0) + (at(1, 0) - at(0, 0)) * fx;
    const b = at(0, 1) + (at(1, 1) - at(0, 1)) * fx;
    return a + (b - a) * fy;
  };
}

/** Tileable fractal noise in 0..1 over the unit square. */
function fractal(base, octaves, seed) {
  const layers = Array.from({ length: octaves }, (_, o) => lattice(base << o, seed + o));
  return (u, v) => {
    let sum = 0, total = 0, amplitude = 1;
    layers.forEach((layer, o) => {
      sum += amplitude * layer(u * (base << o), v * (base << o));
      total += amplitude;
      amplitude *= 0.52;
    });
    return sum / total;
  };
}

function finish(texture, repeat = true) {
  texture.wrapS = texture.wrapT = repeat ? THREE.RepeatWrapping : THREE.ClampToEdgeWrapping;
  texture.minFilter = THREE.LinearMipmapLinearFilter;
  texture.magFilter = THREE.LinearFilter;
  texture.generateMipmaps = true;
  texture.needsUpdate = true;
  return texture;
}

/** R: broad noise, G: fine noise, B: grain, A: streaks. */
export function noiseTexture(size = 256) {
  const channels = [fractal(4, 5, 1), fractal(16, 4, 9), fractal(48, 2, 21), fractal(8, 5, 33)];
  const data = new Uint8Array(size * size * 4);
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const i = (y * size + x) * 4;
      channels.forEach((f, c) => (data[i + c] = 255 * f(x / size, y / size)));
    }
  }
  const texture = finish(new THREE.DataTexture(data, size, size));
  texture.anisotropy = 4;
  return texture;
}

/** Tangent-space wave normals, tileable. */
export function waveNormals(size = 256) {
  const waves = [];
  let s = 5;
  const random = () => (s = (Math.imul(s, 1664525) + 1013904223) >>> 0) / 4294967296;
  for (let i = 0; i < 46; i++) {
    // Integer wave numbers keep the texture seamless.
    const k = 2 + Math.floor(random() ** 1.7 * 26);
    const angle = (random() - 0.5) * 2.5;
    const kx = Math.round(k * Math.cos(angle)), ky = Math.round(k * Math.sin(angle));
    const length = Math.hypot(kx, ky) || 1;
    waves.push([kx, ky, 0.62 / length ** 1.05, random() * 6.283]);
  }
  const data = new Uint8Array(size * size * 4);
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      let dx = 0, dy = 0;
      for (const [kx, ky, a, phase] of waves) {
        const p = (6.283185 * (kx * x + ky * y)) / size + phase;
        const c = Math.cos(p) * (1 + 0.6 * Math.sin(p)) * a;
        dx += kx * c;
        dy += ky * c;
      }
      const nx = -dx * 0.16, ny = -dy * 0.16, n = 1 / Math.hypot(nx, ny, 1);
      const i = (y * size + x) * 4;
      data[i] = 127.5 + 127.5 * nx * n;
      data[i + 1] = 127.5 + 127.5 * ny * n;
      data[i + 2] = 127.5 + 127.5 * n;
      data[i + 3] = 255;
    }
  }
  const texture = finish(new THREE.DataTexture(data, size, size));
  texture.anisotropy = 8;
  return texture;
}

/** 2×2 atlas of soft, billowing puffs. R: brightness, A: coverage. */
export function puffTexture(size = 256) {
  const total = size * 2;
  const data = new Uint8Array(total * total * 4);
  for (let tile = 0; tile < 4; tile++) {
    const shape = fractal(3, 5, 50 + tile * 7);
    const inner = fractal(6, 4, 90 + tile * 5);
    for (let y = 0; y < size; y++) {
      for (let x = 0; x < size; x++) {
        const u = (x + 0.5) / size, v = (y + 0.5) / size;
        const r = Math.hypot(u - 0.5, v - 0.5) * 2;
        const body = 1 - r * r * 1.05 + (shape(u, v) - 0.5) * 1.5 * (1 - 0.3 * r);
        let a = Math.min(Math.max((body - 0.18) / 0.62, 0), 1);
        a = a * a * (3 - 2 * a) * Math.min(Math.max((1 - r) * 5, 0), 1);
        const i = ((y + (tile >> 1) * size) * total + x + (tile & 1) * size) * 4;
        const shade = 0.55 + 0.45 * Math.min(Math.max((inner(u, v) - 0.25) * 2, 0), 1);
        data[i] = data[i + 1] = data[i + 2] = 255 * shade;
        data[i + 3] = 255 * a;
      }
    }
  }
  return finish(new THREE.DataTexture(data, total, total), false);
}
