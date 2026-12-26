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
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var tiled: sampler;
@group(0) @binding(2) var clamped: sampler;
@group(0) @binding(3) var sky_map: texture_2d<f32>;
@group(0) @binding(4) var noise_map: texture_2d<f32>;
@group(0) @binding(5) var land_map: texture_2d<f32>;    // height, sun visibility
@group(0) @binding(6) var cloud_noise: texture_3d<f32>;

const PI = 3.14159265;
const LAND_SIZE = 81920.0;
const CLOUD_BASE = 1750.0;
const CLOUD_TOP = 3500.0;

fn sky(dir: vec3f, lod: f32) -> vec3f {
    let elevation = asin(clamp(dir.y, -1.0, 1.0)) / (0.5 * PI);
    let v = 0.5 - 0.5 * sign(elevation) * sqrt(abs(elevation));
    let u = atan2(dir.x, -dir.z) / (2.0 * PI) + 0.5;
    return textureSampleLevel(sky_map, tiled, vec2f(u, clamp(v, 0.004, 0.996)), lod).rgb;
}

fn irradiance(n: vec3f) -> vec3f {
    let e = g.sh[0].rgb * 0.282095
        + (g.sh[1].rgb * n.y + g.sh[2].rgb * n.z + g.sh[3].rgb * n.x) * 0.488603
        + (g.sh[4].rgb * n.x * n.y + g.sh[5].rgb * n.y * n.z + g.sh[7].rgb * n.x * n.z) * 1.092548
        + g.sh[6].rgb * 0.315392 * (3.0 * n.z * n.z - 1.0) + g.sh[8].rgb * 0.546274 * (n.x * n.x - n.y * n.y);
    return max(e, vec3f(0.0));
}

fn land(world: vec2f) -> vec2f {
    return textureSampleLevel(land_map, clamped, world / LAND_SIZE + 0.5, 0.0).rg;
}

// Optical depth of haze between the camera and a point.
fn haze(rel: vec3f) -> f32 {
    let d = length(rel);
    let k = 1.0 / 1600.0;
    let h0 = max(g.camera.y, 0.0);
    let dh = rel.y;
    let mean = exp(-h0 * k) * select((1.0 - exp(-clamp(dh * k, -20.0, 60.0))) / (dh * k), 1.0, abs(dh * k) < 1e-3);
    return d * (1.45e-5 * mean + 3.0e-6);
}

fn aerial(color: vec3f, rel: vec3f) -> vec3f {
    let dir = normalize(rel);
    let t = exp(-haze(rel) * vec3f(0.75, 1.0, 1.35));
    let mie = pow(max(dot(dir, g.sun.xyz), 0.0), 12.0);
    let glow = sky(normalize(vec3f(dir.x, max(dir.y, 0.015), dir.z)), 2.0) * (0.92 + 0.35 * mie);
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
        let fall = max(1.0 - r / max(g.light[i].w, 0.1), 0.0);
        color += g.light_color[i].rgb * diffuse / PI * (max(dot(n, d / r), 0.0) * 0.85 + 0.15) * fall * fall / (r * r);
    }
    let r = reflect(-v, n);
    let horizon = clamp(1.0 + 1.4 * dot(r, n), 0.0, 1.0);
    let ambient = diffuse * irradiance(n) * s.ao;
    var spec = sky(normalize(r + vec3f(0.0, 0.02, 0.0)), s.rough * 6.5) * env_brdf(f0, s.rough, nv) * horizon * mix(s.ao, 1.0, 0.25);
    // Metallic skins mirror the sky more clearly at grazing angles.
    spec *= 1.0 + 0.30 * s.metal;
    return color + ambient + spec;
}
