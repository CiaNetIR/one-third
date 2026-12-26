// Shared by every pass. Positions are relative to the camera, in metres:
// +X east, +Y up, -Z north. Depth is reversed with an infinite far plane.
struct Globals {
    view_proj: mat4x4f,
    inv_view_proj: mat4x4f,
    prev_view_proj: mat4x4f,
    shadow: array<mat4x4f, 3>,
    camera: vec4f,      // world position; w is the time
    sun: vec4f,         // direction to the sun; w is the exposure
    sun_color: vec4f,   // irradiance at the ground; w is the cloud cover
    size: vec4f,        // resolution and its inverse
    lens: vec4f,        // focus distance, blur strength, shutter, near plane
    moved: vec4f,       // camera movement since the last frame
    light: array<vec4f, 4>,        // position and radius of flashes and flames
    light_color: array<vec4f, 4>,
    sh: array<vec4f, 9>,
    space: vec4f,       // share of space, dip of the horizon, share of painted clouds, height of the ground below
    wrap: vec4f,        // camera position in the cell of the fine noise
    window: vec4f,      // centre of the fine land map and its inverse size
    field: vec4f,       // nearest airfield relative to the camera, sine and cosine of its heading
    cell: vec4f,        // district of the camera, and the camera inside it
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var tiled: sampler;
@group(0) @binding(2) var clamped: sampler;
@group(0) @binding(3) var sky_map: texture_2d<f32>;
@group(0) @binding(4) var noise_map: texture_2d<f32>;
@group(0) @binding(5) var land_map: texture_2d<f32>;    // height, sun visibility
@group(0) @binding(6) var cloud_noise: texture_3d<f32>;
@group(0) @binding(7) var far_map: texture_2d<f32>;     // the same for the whole map, and greenery
@group(0) @binding(8) var earth_map: texture_2d<f32>;   // height by longitude and latitude
@group(0) @binding(9) var slope_map: texture_2d<f32>;   // slopes of noise_map: green in xy, blue in zw
@group(0) @binding(10) var soft: sampler;             // repeats, with little anisotropy

const PI = 3.14159265;
const ROOT_SIZE = 655360.0;
const ROOT = vec2f(0.0, -163840.0);
// The Iran map: its centre and half its side.
const IRAN = vec2f(0.0, -215000.0);
const IRAN_HALF = 163840.0;
// Radius of the bent ground and the distance up to which it stays flat.
const EARTH = 1061000.0;
const FLAT = 4000.0;
// Fine noise repeats after this distance, which keeps numbers small.
const WRAP = 8192.0;
const CLOUD_BASE = 1750.0;
const CLOUD_TOP = 3500.0;

// Puts a point on the round Earth; see globe.rs.
fn bend(rel: vec3f) -> vec3f {
    let s = length(rel.xz);
    let beyond = s - FLAT;
    if (beyond <= 0.0) { return rel; }
    let camera = max(g.camera.y, 0.0);
    let height = EARTH + camera + rel.y;
    let angle = beyond / (EARTH + camera);
    let half_ = sin(angle * 0.5);
    let k = (FLAT + height * sin(angle)) / s;
    return vec3f(rel.x * k, rel.y - height * 2.0 * half_ * half_, rel.z * k);
}

// The same for a point of a rigid body with a given centre.
fn bend_rigid(centre: vec3f, rel: vec3f) -> vec3f {
    let s = length(centre.xz);
    let beyond = s - FLAT;
    if (beyond <= 0.0) { return rel; }
    let v = rel - centre;
    let tilt = sin(beyond / (EARTH + max(g.camera.y, 0.0)));
    return bend(centre) + v - vec3f(0.0, dot(v.xz, centre.xz / s) * tilt, 0.0);
}

fn air(dir: vec3f, lod: f32) -> vec3f {
    let elevation = asin(clamp(dir.y, -1.0, 1.0)) / (0.5 * PI);
    let v = 0.5 - 0.5 * sign(elevation) * sqrt(abs(elevation));
    let u = atan2(dir.x, -dir.z) / (2.0 * PI) + 0.5;
    return textureSampleLevel(sky_map, tiled, vec2f(u, clamp(v, 0.004, 0.996)), lod).rgb;
}

fn sky(dir: vec3f, lod: f32) -> vec3f {
    if (g.space.x <= 0.0) { return air(dir, lod); }
    // Above the air only a thin blue band is left over the horizon.
    let up = asin(clamp(dir.y, -1.0, 1.0)) + g.space.y;
    let c = air(vec3f(dir.x, sin(clamp(up, -1.57, 1.57)), dir.z), lod);
    let band = exp(-max(up, 0.0) / mix(0.30, 0.016, g.space.x));
    let thin = select(c * band * mix(vec3f(1.0), vec3f(0.45, 0.80, 1.35), g.space.x), c * 0.8, up < 0.0);
    return mix(c, thin, g.space.x);
}

fn irradiance(n: vec3f) -> vec3f {
    let e = g.sh[0].rgb * 0.282095
        + (g.sh[1].rgb * n.y + g.sh[2].rgb * n.z + g.sh[3].rgb * n.x) * 0.488603
        + (g.sh[4].rgb * n.x * n.y + g.sh[5].rgb * n.y * n.z + g.sh[7].rgb * n.x * n.z) * 1.092548
        + g.sh[6].rgb * 0.315392 * (3.0 * n.z * n.z - 1.0) + g.sh[8].rgb * 0.546274 * (n.x * n.x - n.y * n.y);
    // In space only the Earth below adds to the sun.
    let left = mix(1.0, 0.10 + 0.55 * max(-n.y, 0.0), g.space.x);
    return max(e, vec3f(0.0)) * left;
}

fn country(world: vec2f) -> vec4f {
    return textureSampleLevel(far_map, clamped, (world - ROOT) / ROOT_SIZE + 0.5, 0.0);
}

// Height of the ground and visibility of the sun.
fn land(world: vec2f) -> vec2f {
    let q = (world - g.window.xy) * g.window.z;
    let edge = max(abs(q.x), abs(q.y));
    if (edge >= 0.5) { return country(world).rg; }
    let near = textureSampleLevel(land_map, clamped, q + 0.5, 0.0).rg;
    if (edge < 0.46) { return near; }
    return mix(near, country(world).rg, smoothstep(0.46, 0.5, edge));
}

// Scale of a noise layer that repeats with the wrapped coordinates.
fn whole(scale: f32) -> f32 { return WRAP / round(WRAP / scale); }

// Optical depth of haze between the camera and a point.
fn haze(rel: vec3f) -> f32 {
    let h = max(g.camera.y, 0.0);
    let low = column(h, rel.y, 1.0 / 1600.0);
    let high = column(h, rel.y, 1.0 / 8000.0);
    return length(rel) * (1.45e-5 * low + 3.0e-6 * high * (1.0 + 1.5 * g.space.x));
}

// Mean density of an exponential layer along a path that climbs by dh.
fn column(h: f32, dh: f32, k: f32) -> f32 {
    let a = exp(-min(h * k, 60.0));
    if (abs(dh * k) < 1e-2) { return a * (1.0 - 0.5 * dh * k); }
    let b = exp(-min(max(h + dh, 0.0) * k, 60.0));
    return (a - b) / (dh * k);
}

fn aerial(color: vec3f, rel: vec3f) -> vec3f {
    let dir = normalize(rel);
    let t = exp(-haze(rel) * vec3f(0.75, 1.0, 1.35));
    let mie = pow(max(dot(dir, g.sun.xyz), 0.0), 12.0);
    let glow = air(normalize(vec3f(dir.x, max(dir.y, 0.015), dir.z)), 2.0) * (0.92 + 0.35 * mie);
    return color * t + glow * (1.0 - t);
}

fn hash21(p: vec2f) -> f32 {
    var q = fract(vec3f(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn dither(p: vec2f) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715))));
}

fn weather(world: vec2f) -> f32 {
    let drift = vec2f(g.camera.w * 9.0, g.camera.w * 4.0);
    let a = textureSampleLevel(noise_map, tiled, (world + drift) / 21000.0, 0.0).r;
    let b = textureSampleLevel(noise_map, tiled, (world + drift) / 6100.0 + 0.37, 0.0).g;
    return clamp((a * 0.68 + b * 0.32 - (1.0 - g.sun_color.w)) * 4.2, 0.0, 1.0);
}

fn cloud_shadow(world: vec3f) -> f32 {
    if (world.y > CLOUD_TOP) { return 1.0; }
    let lift = max(CLOUD_BASE + 500.0 - world.y, 0.0) / max(g.sun.y, 0.05);
    let c = weather(world.xz + g.sun.xz * lift);
    return mix(1.0, 0.30, smoothstep(0.15, 0.75, c) * clamp((CLOUD_TOP - world.y) / 1200.0, 0.0, 1.0));
}

// Clouds as paint, for views from above the weather.
fn overcast(color: vec3f, world: vec2f) -> vec3f {
    if (g.space.z <= 0.0) { return color; }
    let a = textureSampleLevel(noise_map, tiled, world / 187000.0 + 0.21, 0.0).r;
    let b = textureSampleLevel(noise_map, tiled, world / 47000.0 + a * 0.6, 1.0).g;
    let c = textureSampleLevel(noise_map, tiled, world / 11000.0 + b * 0.5, 2.0).b;
    let cover = smoothstep(0.50, 0.74, a * 0.52 + b * 0.36 + c * 0.24 - 0.05);
    let lit = g.sun_color.rgb * max(g.sun.y, 0.0) / PI * (0.62 + 0.4 * c) + irradiance(vec3f(0.0, -1.0, 0.0)) * 0.1;
    return mix(color, lit, cover * 0.88 * g.space.z);
}

// Colour of the Earth outside the map, from a small map of the whole planet.
fn planet(world: vec2f) -> vec3f {
    // The map shrinks distances from Tehran; undo that to find the place.
    let d = vec2f(world.x + 32000.0, -world.y - 267000.0) / 1000.0;
    let r = max(length(d), 0.01);
    let a = (3.0 * r + 4.0 * r * r / (r + 40.0)) / 6371.0;
    let b = d / r;
    let sin0 = 0.58354; let cos0 = 0.81209;
    let sin_lat = clamp(sin0 * cos(a) + cos0 * sin(a) * b.y, -1.0, 1.0);
    let lat = asin(sin_lat);
    let lon = 0.89623 + atan2(b.x * sin(a) * cos0, cos(a) - sin0 * sin_lat);
    let wobble = textureSampleLevel(noise_map, tiled, world / 61000.0, 0.0).rg - 0.5;
    let uv = vec2f(lon / (2.0 * PI) + 0.5, 0.5 - lat / PI) + wobble * vec2f(0.0030, 0.0050);
    let h = textureSampleLevel(earth_map, tiled, uv, 0.0).r;
    let n = textureSampleLevel(noise_map, tiled, world / 23000.0, 0.0);
    let dry = smoothstep(0.17, 0.26, lat) * smoothstep(0.76, 0.62, lat);
    var soil = mix(vec3f(0.060, 0.085, 0.030), vec3f(0.33, 0.255, 0.165), clamp(dry * 1.15 + (n.r - 0.5) * 0.5, 0.0, 1.0));
    soil = mix(soil, vec3f(0.19, 0.155, 0.12), smoothstep(700.0, 2600.0, h) * 0.6) * (0.72 + 0.55 * n.g);
    soil = mix(soil, vec3f(0.75, 0.78, 0.82), smoothstep(3300.0, 4300.0, h + n.b * 900.0) + smoothstep(1.02, 1.15, lat));
    let shelf = smoothstep(-260.0, 0.0, h);
    let sea = mix(vec3f(0.006, 0.020, 0.042), vec3f(0.020, 0.085, 0.095), shelf * shelf);
    let light = g.sun_color.rgb * max(g.sun.y, 0.0) / PI + irradiance(vec3f(0.0, 1.0, 0.0)) / PI;
    return mix(sea * 1.4, soil, smoothstep(-25.0, 25.0, h + (n.b - 0.5) * 90.0)) * light;
}

fn ggx(nh: f32, a: f32) -> f32 {
    let a2 = a * a;
    let d = nh * nh * (a2 - 1.0) + 1.0;
    return a2 / max(PI * d * d, 1e-7);
}

fn smith(nv: f32, nl: f32, a: f32) -> f32 {
    let a2 = a * a;
    let v = nl * sqrt(nv * nv * (1.0 - a2) + a2) + nv * sqrt(nl * nl * (1.0 - a2) + a2);
    return 0.5 / max(v, 1e-5);
}

fn env_brdf(f0: vec3f, rough: f32, nv: f32) -> vec3f {
    let r = rough * vec4f(-1.0, -0.0275, -0.572, 0.022) + vec4f(1.0, 0.0425, 1.04, -0.04);
    let a = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    let ab = vec2f(-1.04, 1.04) * a + r.zw;
    return f0 * ab.x + ab.y;
}

struct Surface { albedo: vec3f, metal: f32, rough: f32, normal: vec3f, ao: f32, through: f32 };

fn shade(s: Surface, rel: vec3f, sunlight: f32) -> vec3f {
    let v = -normalize(rel);
    let n = s.normal;
    let nv = max(dot(n, v), 1e-3);
    let a = max(s.rough * s.rough, 0.003);
    let f0 = mix(vec3f(0.04), s.albedo, s.metal);
    let diffuse = s.albedo * (1.0 - s.metal);
    let l = g.sun.xyz;
    let nl = max(dot(n, l), 0.0);
    let h = normalize(l + v);
    let f = f0 + (1.0 - f0) * pow(1.0 - max(dot(v, h), 0.0), 5.0);
    var color = g.sun_color.rgb * sunlight * nl * (diffuse / PI * (1.0 - f) + (1.0 - 0.8 * s.through) * f * ggx(max(dot(n, h), 0.0), a) * smith(nv, nl, a));
    // Light that leaks through leaves.
    color += g.sun_color.rgb * sunlight * s.through * diffuse / PI * (0.22 * max(-dot(n, l), 0.0) + 0.14 * pow(max(dot(-v, l), 0.0), 4.0));
    for (var i = 0; i < 4; i++) {
        let d = g.light[i].xyz - rel;
        let r = max(length(d), 0.6);
        if (r >= g.light[i].w) { continue; }
        let fall = max(1.0 - r / max(g.light[i].w, 0.1), 0.0);
        color += g.light_color[i].rgb * diffuse / PI * (max(dot(n, d / r), 0.0) * 0.85 + 0.15) * fall * fall / (r * r);
    }
    let r = reflect(-v, n);
    let horizon = clamp(1.0 + 1.4 * dot(r, n), 0.0, 1.0);
    let ambient = diffuse * irradiance(n) * s.ao;
    var spec = sky(normalize(r + vec3f(0.0, 0.02, 0.0)), s.rough * 6.5) * env_brdf(f0, s.rough, nv) * horizon * mix(s.ao, 1.0, 0.25);
    // Metallic skins mirror the sky more clearly at grazing angles.
    spec *= 1.0 + 0.30 * s.metal;
    // Low sun behind an object draws a bright line along its edge.
    let behind = smoothstep(-0.25, 0.85, -dot(v, l));
    let rim = pow(1.0 - nv, 5.0) * behind * clamp(dot(n, l) + 0.35, 0.0, 1.0) * (1.0 - s.through) * (1.0 - s.rough * 0.6);
    color += g.sun_color.rgb * sunlight * rim * mix(0.10, 0.22, s.metal);
    return color + ambient + spec;
}
