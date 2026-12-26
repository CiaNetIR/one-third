// Island terrain tiles with distance-based detail, built from Rust heights.
import * as THREE from "three";
import { terrainGrid } from "./sim.js";

const TILE = 5000;
const EXTENT = 8; // tiles in each direction from the centre
export const MAP_SIZE = TILE * EXTENT * 2;

const HEAD = /* glsl */ `
varying vec3 vWorld;
varying vec3 vUpNormal;
uniform sampler2D noiseMap;
`;

function terrainMaterial(noiseMap) {
  const material = new THREE.MeshStandardMaterial({ roughness: 0.95, metalness: 0, envMapIntensity: 0.55 });
  material.onBeforeCompile = (shader) => {
    shader.uniforms.noiseMap = { value: noiseMap };
    shader.vertexShader = shader.vertexShader
      .replace("#include <common>", "#include <common>\nvarying vec3 vWorld;\nvarying vec3 vUpNormal;")
      .replace("#include <begin_vertex>", "#include <begin_vertex>\nvWorld = (modelMatrix * vec4(position, 1.0)).xyz;\nvUpNormal = normal;");
    shader.fragmentShader = shader.fragmentShader
      .replace("#include <common>", `#include <common>\n${HEAD}`)
      .replace("#include <color_fragment>", /* glsl */ `
        vec2 p = vWorld.xz;
        vec4 broad = texture2D(noiseMap, p / 5200.0);
        vec4 mid = texture2D(noiseMap, p / 700.0);
        vec4 fine = texture2D(noiseMap, p / 90.0);
        // Vertical projection keeps cliffs from smearing.
        vec4 cliff = texture2D(noiseMap, vec2(p.x + p.y, vWorld.y * 1.6) / 260.0);
        float slope = 1.0 - normalize(vUpNormal).y;
        float h = vWorld.y + (mid.r - 0.5) * 160.0;
        vec3 forest = mix(vec3(0.022, 0.050, 0.018), vec3(0.050, 0.085, 0.028), fine.g);
        vec3 meadow = mix(vec3(0.105, 0.135, 0.045), vec3(0.170, 0.165, 0.070), fine.r);
        vec3 rock = mix(vec3(0.115, 0.100, 0.085), vec3(0.275, 0.245, 0.210), cliff.g * 0.65 + cliff.a * 0.35);
        vec3 sand = mix(vec3(0.46, 0.39, 0.27), vec3(0.62, 0.54, 0.40), fine.g);
        float trees = smoothstep(0.43, 0.56, mid.g * 0.55 + broad.r * 0.45) * (1.0 - smoothstep(620.0, 980.0, h));
        vec3 ground = mix(meadow, forest, trees);
        ground = mix(ground, vec3(0.20, 0.175, 0.115), smoothstep(650.0, 1150.0, h) * 0.8);
        ground = mix(ground, rock, smoothstep(0.17, 0.34, slope + (fine.r - 0.5) * 0.16));
        float snow = smoothstep(1180.0, 1420.0, h + (cliff.r - 0.5) * 260.0) * (1.0 - smoothstep(0.30, 0.52, slope));
        ground = mix(ground, vec3(0.86, 0.89, 0.94), snow);
        float beach = (1.0 - smoothstep(4.0, 15.0, vWorld.y + (fine.g - 0.5) * 9.0)) * (1.0 - smoothstep(0.08, 0.25, slope));
        ground = mix(ground, sand, beach);
        ground *= 0.55 + 0.45 * smoothstep(-1.0, 2.0, vWorld.y);
        ground *= 0.80 + 0.40 * mid.b;
        float cloudShade = smoothstep(0.50, 0.64, texture2D(noiseMap, p / 21000.0 + 0.3).r);
        ground *= 1.0 - 0.42 * cloudShade;
        diffuseColor.rgb = ground;`)
      .replace("#include <normal_fragment_maps>", /* glsl */ `
        {
          float fade = 1.0 / (1.0 + length(vViewPosition) / 4500.0);
          vec2 e = vec2(1.0 / 256.0, 0.0);
          vec2 q = p / 240.0, r = p / 38.0;
          vec2 bump = vec2(texture2D(noiseMap, q + e).g - texture2D(noiseMap, q - e).g, texture2D(noiseMap, q + e.yx).g - texture2D(noiseMap, q - e.yx).g) * 1.3;
          bump += vec2(texture2D(noiseMap, r + e).r - texture2D(noiseMap, r - e).r, texture2D(noiseMap, r + e.yx).r - texture2D(noiseMap, r - e.yx).r) * 1.6;
          bump *= (0.7 + 1.6 * trees) * (1.0 - 0.7 * snow) * (1.0 - 0.8 * beach) * (0.35 + 0.65 * fade);
          vec3 n = normalize(normalize(vUpNormal) - vec3(bump.x, 0.0, bump.y) * 1.6);
          normal = normalize((viewMatrix * vec4(n, 0.0)).xyz);
        }`)
      .replace("#include <roughnessmap_fragment>", "float roughnessFactor = mix(0.96, 0.55, snow);");
  };
  return material;
}

export class Terrain {
  constructor(noiseMap, detail) {
    this.group = new THREE.Group();
    this.material = terrainMaterial(noiseMap);

    // A coarse height map finds the land and colours the shallows.
    const n = 512;
    this.heights = terrainGrid(-MAP_SIZE / 2, -MAP_SIZE / 2, MAP_SIZE / (n - 1), n);
    this.mapSize = n;
    const half = new Uint16Array(n * n);
    for (let i = 0; i < half.length; i++) half[i] = THREE.DataUtils.toHalfFloat(this.heights[i]);
    this.heightMap = new THREE.DataTexture(half, n, n, THREE.RedFormat, THREE.HalfFloatType);
    this.heightMap.minFilter = this.heightMap.magFilter = THREE.LinearFilter;
    this.heightMap.needsUpdate = true;

    this.tiles = [];
    for (let j = -EXTENT; j < EXTENT; j++) {
      for (let i = -EXTENT; i < EXTENT; i++) {
        const x = i * TILE, z = j * TILE;
        if (this.highest(x, z) > -6) this.tiles.push({ x, z, level: -1, mesh: null });
      }
    }
    this.setDetail(detail);
  }

  /** Changes the mesh density; tiles rebuild as `update` runs. */
  setDetail(detail) {
    this.levels = detail >= 2 ? [129, 65, 33, 17] : detail === 1 ? [97, 49, 25, 13] : [65, 33, 17, 9];
    this.ranges = detail >= 2 ? [6500, 14000, 30000] : [4500, 10000, 22000];
    for (const tile of this.tiles) tile.level = -1;
  }

  highest(x, z) {
    const scale = (this.mapSize - 1) / MAP_SIZE;
    const index = (v) => Math.min(Math.max(Math.round((v + MAP_SIZE / 2) * scale), 0), this.mapSize - 1);
    let top = -Infinity;
    for (let r = index(z); r <= index(z + TILE); r++) {
      for (let c = index(x); c <= index(x + TILE); c++) top = Math.max(top, this.heights[r * this.mapSize + c]);
    }
    return top;
  }

  /** Height from the coarse map; good enough for cameras and clouds. */
  heightAt(x, z) {
    const scale = (this.mapSize - 1) / MAP_SIZE;
    const c = Math.round((x + MAP_SIZE / 2) * scale), r = Math.round((z + MAP_SIZE / 2) * scale);
    if (c < 0 || r < 0 || c >= this.mapSize || r >= this.mapSize) return -90;
    return this.heights[r * this.mapSize + c];
  }

  /** Rebuilds up to `budget` tiles whose detail no longer fits the distance. */
  update(camera, budget = 1) {
    const wanted = [];
    for (const tile of this.tiles) {
      const dx = Math.max(Math.abs(camera.x - tile.x - TILE / 2) - TILE / 2, 0);
      const dz = Math.max(Math.abs(camera.z - tile.z - TILE / 2) - TILE / 2, 0);
      const distance = Math.hypot(dx, dz);
      let level = this.ranges.findIndex((range) => distance < range);
      if (level < 0) level = this.ranges.length;
      // Hysteresis: only coarsen once clearly past the boundary.
      if (level > tile.level && tile.level >= 0 && distance < this.ranges[tile.level] * 1.15) continue;
      if (level !== tile.level) wanted.push([distance, tile, level]);
    }
    wanted.sort((a, b) => a[0] - b[0]);
    for (const [, tile, level] of wanted.slice(0, budget)) this.build(tile, level);
    return wanted.length;
  }

  build(tile, level) {
    const n = this.levels[level], step = TILE / (n - 1), m = n + 2;
    // One extra row on every side gives seamless normals.
    const h = terrainGrid(tile.x - step, tile.z - step, step, m);
    const count = n * n + 4 * n;
    const position = new Float32Array(count * 3), normal = new Float32Array(count * 3);
    const put = (v, x, y, z, nx, ny, nz) => {
      position.set([x, y, z], v * 3);
      normal.set([nx, ny, nz], v * 3);
    };
    const vertex = (v, r, c, drop) => {
      const at = (dr, dc) => h[(r + 1 + dr) * m + c + 1 + dc];
      const nx = (at(0, -1) - at(0, 1)) / (2 * step), nz = (at(-1, 0) - at(1, 0)) / (2 * step);
      const k = 1 / Math.hypot(nx, 1, nz);
      put(v, c * step, at(0, 0) - drop, r * step, nx * k, k, nz * k);
    };
    let v = 0;
    for (let r = 0; r < n; r++) for (let c = 0; c < n; c++) vertex(v++, r, c, 0);
    // Skirts hide the cracks between levels.
    const depth = step * 1.6;
    const edges = [
      (k) => [0, k], (k) => [n - 1, n - 1 - k], (k) => [n - 1 - k, 0], (k) => [k, n - 1],
    ];
    const index = [];
    for (let r = 0; r < n - 1; r++) {
      for (let c = 0; c < n - 1; c++) {
        const a = r * n + c;
        index.push(a, a + n, a + 1, a + 1, a + n, a + n + 1);
      }
    }
    for (const edge of edges) {
      const base = v;
      for (let k = 0; k < n; k++) vertex(v++, ...edge(k), depth);
      for (let k = 0; k < n - 1; k++) {
        const [r0, c0] = edge(k), [r1, c1] = edge(k + 1);
        const a = r0 * n + c0, b = r1 * n + c1;
        index.push(a, b, base + k, b, base + k + 1, base + k);
      }
    }
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute("position", new THREE.BufferAttribute(position, 3));
    geometry.setAttribute("normal", new THREE.BufferAttribute(normal, 3));
    geometry.setIndex(index);
    geometry.computeBoundingSphere();
    if (tile.mesh) {
      tile.mesh.geometry.dispose();
      tile.mesh.geometry = geometry;
    } else {
      tile.mesh = new THREE.Mesh(geometry, this.material);
      tile.mesh.position.set(tile.x, 0, tile.z);
      this.group.add(tile.mesh);
    }
    tile.level = level;
  }
}
