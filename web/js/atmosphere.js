// Rayleigh and Mie scattering sky, sun light and aerial perspective.
import * as THREE from "three";

const elevation = THREE.MathUtils.degToRad(24);
const azimuth = THREE.MathUtils.degToRad(98);
export const SUN = new THREE.Vector3(
  Math.sin(azimuth) * Math.cos(elevation),
  Math.sin(elevation),
  -Math.cos(azimuth) * Math.cos(elevation),
).normalize();

const RAYLEIGH = [5.8e-6, 13.5e-6, 33.1e-6];
const MIE = 3.6e-6;
// Stands in for ozone and multiple scattering, which single scattering lacks.
const TINT = [0.93, 0.95, 1.16];
const GROUND = 6371e3, TOP = 6471e3, HR = 8000, HM = 1300, G = 0.77, POWER = 19;

const exitDistance = (y, dy, r) => -y * dy + Math.sqrt(Math.max(y * y * dy * dy - y * y + r * r, 0));

/** Optical depth from height h towards the sun. */
function sunDepth(px, py, pz) {
  const y = Math.hypot(px, py, pz);
  const dy = (px * SUN.x + py * SUN.y + pz * SUN.z) / y;
  const step = exitDistance(y, dy, TOP) / 8;
  let r = 0, m = 0;
  for (let i = 0; i < 8; i++) {
    const t = (i + 0.5) * step;
    const h = Math.hypot(px + SUN.x * t, py + SUN.y * t, pz + SUN.z * t) - GROUND;
    r += Math.exp(-h / HR) * step;
    m += Math.exp(-h / HM) * step;
  }
  return [r, m];
}

/** Sky radiance for a direction. The shader below runs the same integral. */
function scatter(dir) {
  const y0 = GROUND + 1500;
  const step = exitDistance(y0, dir.y, TOP) / 24;
  const mu = dir.dot(SUN);
  const phaseR = 0.0596831 * (1 + mu * mu);
  const phaseM = (0.1193662 * (1 - G * G) * (1 + mu * mu)) / ((2 + G * G) * (1 + G * G - 2 * G * mu) ** 1.5);
  let depthR = 0, depthM = 0;
  const color = [0, 0, 0];
  for (let i = 0; i < 24; i++) {
    const t = (i + 0.5) * step;
    const p = [dir.x * t, y0 + dir.y * t, dir.z * t];
    const h = Math.hypot(...p) - GROUND;
    const r = Math.exp(-h / HR) * step, m = Math.exp(-h / HM) * step;
    depthR += r;
    depthM += m;
    const [sr, sm] = sunDepth(...p);
    for (let c = 0; c < 3; c++) {
      const attenuation = Math.exp(-RAYLEIGH[c] * (depthR + sr) - 1.1 * MIE * (depthM + sm));
      color[c] += attenuation * (r * RAYLEIGH[c] * phaseR + m * MIE * phaseM) * POWER;
    }
  }
  return color.map((c, i) => c * TINT[i]);
}

const horizon = (angle) => {
  const flat = new THREE.Vector3(SUN.x, 0, SUN.z).normalize().applyAxisAngle(new THREE.Vector3(0, 1, 0), angle);
  flat.y = 0.03;
  return scatter(flat.normalize());
};
const [toward, across, away] = [horizon(0.18), horizon(Math.PI / 2), horizon(Math.PI)];
const vec3 = (v) => `vec3(${v.map((x) => x.toFixed(5)).join(", ")})`;

const [sr, sm] = sunDepth(0, GROUND + 1500, 0);
const sunRgb = RAYLEIGH.map((beta) => Math.exp(-beta * sr - 1.1 * MIE * sm));
const brightest = Math.max(...sunRgb);
export const SUN_COLOR = new THREE.Color(...sunRgb.map((c) => c / brightest));

export const SUN_GLSL = /* glsl */ `
const vec3 SUN_DIR = ${vec3(SUN.toArray())};
const vec3 SUN_RGB = ${vec3(SUN_COLOR.toArray())};
`;

/** GLSL shared by every world shader: sun constants and aerial perspective. */
export const HAZE_GLSL = /* glsl */ `
${SUN_GLSL}
vec3 hazeColor(vec3 dir) {
  float mu = dot(normalize(dir.xz + vec2(1e-5)), normalize(SUN_DIR.xz));
  vec3 c = mix(${vec3(across)}, ${vec3(away)}, clamp(-mu, 0.0, 1.0));
  return mix(c, ${vec3(toward)}, pow(clamp(mu, 0.0, 1.0), 5.0));
}
// \`ray\` runs from the camera to the surface. Density falls with height.
vec3 applyHaze(vec3 color, vec3 ray) {
  float dist = length(ray);
  float k = ray.y / 1900.0;
  float path = abs(k) > 1e-3 ? (1.0 - exp(-k)) / k : 1.0;
  float depth = dist * exp(-max(cameraPosition.y, 0.0) / 1900.0) * path / 46000.0 + dist / 150000.0;
  vec3 through = exp(-depth * vec3(0.72, 1.0, 1.42));
  return color * through + hazeColor(ray) * (1.0 - through);
}
`;

/** Replaces three's fog with the haze above, applied before tone mapping. */
export function installHaze() {
  const chunk = THREE.ShaderChunk;
  chunk.fog_pars_vertex = "#ifdef USE_FOG\nvarying vec3 vHaze;\n#endif";
  chunk.fog_vertex = "#ifdef USE_FOG\nvHaze = (vec4(mvPosition.xyz, 0.0) * viewMatrix).xyz;\n#endif";
  chunk.fog_pars_fragment = `#ifdef USE_FOG\nvarying vec3 vHaze;\n${HAZE_GLSL}\n#endif`;
  chunk.tonemapping_fragment = `#ifdef USE_FOG\ngl_FragColor.rgb = applyHaze(gl_FragColor.rgb, vHaze);\n#endif\n${chunk.tonemapping_fragment}`;
  chunk.fog_fragment = "";
}

const SKY_FRAGMENT = /* glsl */ `
precision highp float;
varying vec2 vUv;
uniform sampler2D noiseMap;
const vec3 SUN_DIR = ${vec3(SUN.toArray())};
const vec3 BETA_R = vec3(5.8e-6, 13.5e-6, 33.1e-6);
const float BETA_M = ${MIE.toExponential(3)};
// Kilometres for the geometry keep 32-bit floats accurate.
const float RG = 6371.0, RT = 6471.0;
float exitDistance(float y, float dy, float r) {
  return -y * dy + sqrt(max(y * y * dy * dy - (y - r) * (y + r), 0.0));
}
vec2 density(float h, float ds) { return vec2(exp(-h / 8.0), exp(-h / 1.3)) * ds * 1000.0; }
vec3 scatter(vec3 dir) {
  float y0 = RG + 1.5;
  float ds = exitDistance(y0, dir.y, RT) / 24.0;
  float mu = dot(dir, SUN_DIR);
  float phaseR = 0.0596831 * (1.0 + mu * mu);
  float g = ${G};
  float phaseM = 0.1193662 * (1.0 - g * g) * (1.0 + mu * mu) / ((2.0 + g * g) * pow(1.0 + g * g - 2.0 * g * mu, 1.5));
  vec2 depth = vec2(0.0);
  vec3 sum = vec3(0.0);
  for (int i = 0; i < 24; i++) {
    float t = (float(i) + 0.5) * ds;
    vec3 p = vec3(dir.x * t, y0 + dir.y * t, dir.z * t);
    float r = length(p);
    vec2 here = density(r - RG, ds);
    depth += here;
    float sy = dot(p, SUN_DIR) / r;
    float ss = exitDistance(r, sy, RT) / 8.0;
    vec2 sun = vec2(0.0);
    for (int j = 0; j < 8; j++) {
      float q = (float(j) + 0.5) * ss;
      sun += density(sqrt(r * r + q * q + 2.0 * r * q * sy) - RG, ss);
    }
    vec3 through = exp(-BETA_R * (depth.x + sun.x) - 1.1 * BETA_M * (depth.y + sun.y));
    sum += through * (here.x * BETA_R * phaseR + here.y * BETA_M * phaseM);
  }
  return sum * float(${POWER}) * ${vec3(TINT)};
}
void main() {
  float phi = (vUv.x - 0.5) * 6.2831853;
  float theta = (vUv.y - 0.5) * 3.1415927;
  vec3 dir = vec3(cos(theta) * sin(phi), sin(theta), -cos(theta) * cos(phi));
  vec3 up = normalize(vec3(dir.x, max(dir.y, 0.004), dir.z));
  vec3 color = scatter(up);
  // High cirrus: two stretched layers that thin out towards the horizon.
  if (dir.y > 0.02) {
    vec2 p = dir.xz / (dir.y + 0.16);
    vec2 warp = texture2D(noiseMap, p * 0.11).rg - 0.5;
    float a = texture2D(noiseMap, p * vec2(0.10, 0.27) + warp * 0.22).a;
    float b = texture2D(noiseMap, p * vec2(0.42, 0.95) + warp * 0.35 + 0.4).r;
    float cirrus = smoothstep(0.50, 0.86, a * 0.72 + b * 0.38) * smoothstep(0.03, 0.30, dir.y);
    float glow = 0.75 + 1.5 * pow(max(dot(dir, SUN_DIR), 0.0), 12.0);
    color = mix(color, vec3(0.95, 0.93, 0.92) * glow, cirrus * 0.55);
  }
  gl_FragColor = vec4(color, 1.0);
}`;

export const SKY_LOOKUP = /* glsl */ `
uniform sampler2D skyMap;
vec3 skyRadiance(vec3 d) {
  vec2 uv = vec2(atan(d.x, -d.z) / 6.2831853 + 0.5, asin(clamp(d.y, -1.0, 1.0)) / 3.1415927 + 0.5);
  return texture2D(skyMap, uv).rgb;
}`;

export class Sky {
  constructor(renderer, noiseMap, width) {
    const target = new THREE.WebGLRenderTarget(width, width / 2, {
      type: THREE.HalfFloatType, minFilter: THREE.LinearFilter, magFilter: THREE.LinearFilter, depthBuffer: false,
      wrapS: THREE.RepeatWrapping,
    });
    const quad = new THREE.Mesh(
      new THREE.PlaneGeometry(2, 2),
      new THREE.ShaderMaterial({
        uniforms: { noiseMap: { value: noiseMap } },
        vertexShader: "varying vec2 vUv; void main() { vUv = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }",
        fragmentShader: SKY_FRAGMENT, depthTest: false, depthWrite: false,
      }),
    );
    quad.frustumCulled = false;
    const scene = new THREE.Scene().add(quad);
    renderer.setRenderTarget(target);
    renderer.render(scene, new THREE.Camera());
    renderer.setRenderTarget(null);
    this.map = target.texture;

    this.dome = new THREE.Mesh(
      new THREE.SphereGeometry(1, 48, 32),
      new THREE.ShaderMaterial({
        uniforms: { skyMap: { value: this.map }, sunDisc: { value: 1 } },
        vertexShader: /* glsl */ `
          varying vec3 vDir;
          void main() {
            vDir = position;
            vec4 p = projectionMatrix * vec4(mat3(viewMatrix) * position, 1.0);
            gl_Position = p.xyww;
          }`,
        fragmentShader: /* glsl */ `
          varying vec3 vDir;
          uniform float sunDisc;
          ${SKY_LOOKUP}
          ${HAZE_GLSL}
          void main() {
            vec3 d = normalize(vDir);
            vec3 c = skyRadiance(d);
            c = mix(hazeColor(d), c, smoothstep(-0.005, 0.07, d.y));
            float mu = max(dot(d, SUN_DIR), 0.0);
            c += SUN_RGB * sunDisc * (smoothstep(0.99994, 0.99998, mu) * 60.0 + pow(mu, 1800.0) * 2.2 + pow(mu, 90.0) * 0.14);
            gl_FragColor = vec4(c, 1.0);
            #include <tonemapping_fragment>
            #include <colorspace_fragment>
          }`,
        side: THREE.BackSide, depthWrite: false,
      }),
    );
    this.dome.frustumCulled = false;
    this.dome.renderOrder = -10;

    // Image-based light: the sky plus a dark sea below the horizon.
    const envScene = new THREE.Scene();
    const { uniforms } = this.dome.material;
    uniforms.sunDisc.value = 0.15;
    const envDome = new THREE.Mesh(this.dome.geometry, this.dome.material);
    envDome.frustumCulled = false;
    const sea = new THREE.Mesh(new THREE.CircleGeometry(60, 32).rotateX(-Math.PI / 2), new THREE.MeshBasicMaterial({ color: 0x16303f }));
    sea.position.y = -4;
    envScene.add(envDome, sea);
    const pmrem = new THREE.PMREMGenerator(renderer);
    this.environment = pmrem.fromScene(envScene, 0, 0.1, 100).texture;
    pmrem.dispose();
    uniforms.sunDisc.value = 1;
  }
}
