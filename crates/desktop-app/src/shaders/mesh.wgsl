override ALPHA_TEST: bool = false;

struct Material { base: vec4f, emissive: vec4f, params: vec4f }; // metal, rough, cutoff, kind
@group(2) @binding(0) var<uniform> m: Material;
@group(2) @binding(1) var albedo_map: texture_2d<f32>;
@group(2) @binding(2) var orm_map: texture_2d<f32>;
@group(2) @binding(3) var normal_map: texture_2d<f32>;
@group(2) @binding(4) var emissive_map: texture_2d<f32>;

struct VIn {
    @location(0) pos: vec3f, @location(1) normal: vec3f, @location(2) uv: vec2f, @location(3) color: vec4f,
    @location(4) r0: vec4f, @location(5) r1: vec4f, @location(6) r2: vec4f, @location(7) extra: vec4f,
};
struct VOut {
    @builtin(position) clip: vec4f, @location(0) rel: vec3f, @location(1) normal: vec3f,
    @location(2) uv: vec2f, @location(3) ao: f32, @location(4) @interpolate(flat) extra: vec4f,
};

@vertex fn vs(v: VIn) -> VOut {
    var o: VOut;
    var p = v.pos;
    if (m.params.w == 2.0) {
        // Leaves sway in the wind, more towards the top.
        let t = g.camera.w * 1.7 + v.r0.w * 0.13 + v.r2.w * 0.09;
        p += vec3f(sin(t + p.y), 0.3 * sin(t * 1.7 + p.x * 2.0), cos(t * 0.8 + p.z)) * 0.012 * p.y;
    }
    let q = vec4f(p, 1.0);
    o.rel = vec3f(dot(v.r0, q), dot(v.r1, q), dot(v.r2, q));
    o.normal = vec3f(dot(v.r0.xyz, v.normal), dot(v.r1.xyz, v.normal), dot(v.r2.xyz, v.normal));
    o.uv = v.uv;
    o.ao = v.color.r;
    o.extra = v.extra;
    o.clip = g.view_proj * vec4f(bend_rigid(vec3f(v.r0.w, v.r1.w, v.r2.w), o.rel), 1.0);
    return o;
}

// Impostors: camera-facing cards that pick the nearest baked view.
struct IIn { @location(0) pos: vec3f, @location(1) normal: vec3f, @location(2) uv: vec2f, @location(3) color: vec4f, @location(4) place: vec4f };

@vertex fn vs_impostor(v: IIn) -> VOut {
    var o: VOut;
    let base = v.place.xyz - g.camera.xyz;
    let scale = floor(v.place.w) * 0.01;
    let yaw = fract(v.place.w) * 6.283185;
    let to = normalize(vec3f(-base.x, 0.0, -base.z));
    let right = vec3f(to.z, 0.0, -to.x);
    o.rel = base + (right * v.pos.x + vec3f(0.0, v.pos.y, 0.0)) * scale;
    let turn = (atan2(to.x, to.z) - yaw) / 6.283185;
    let cell = floor(fract(turn) * 8.0 + 0.5) % 8.0;
    o.uv = vec2f((cell + clamp(v.uv.x, 0.01, 0.99)) / 8.0, v.uv.y);
    o.normal = to;
    o.ao = 1.0;
    // Fade with the dither pattern where it takes over from the mesh.
    // Cards now stand in for every tree, near and far.
    o.extra = vec4f(0.0, 0.0, 0.0, 0.0);
    o.clip = g.view_proj * vec4f(bend_rigid(base, o.rel), 1.0);
    return o;
}

fn perturb(n: vec3f, rel: vec3f, uv: vec2f, t: vec3f) -> vec3f {
    let dp1 = dpdx(rel); let dp2 = dpdy(rel);
    let du1 = dpdx(uv); let du2 = dpdy(uv);
    let p2 = cross(dp2, n); let p1 = cross(n, dp1);
    let tan = p2 * du1.x + p1 * du2.x;
    let bit = p2 * du1.y + p1 * du2.y;
    let k = max(dot(tan, tan), dot(bit, bit));
    if (k < 1e-16) { return n; }
    let inv = inverseSqrt(k);
    return normalize(tan * inv * t.x - bit * inv * t.y + n * t.z);
}

// Samples with a gradient that is never zero: some drivers return garbage for
// anisotropic lookups on vertices that share one texture coordinate.
fn fetch(map: texture_2d<f32>, uv: vec2f, gx: vec2f, gy: vec2f) -> vec4f { return textureSampleGrad(map, tiled, uv, gx, gy); }

fn surface(i: VOut, front: bool, impostor: bool) -> Surface {
    let gx = dpdx(i.uv) + vec2f(1e-6, 0.0);
    let gy = dpdy(i.uv) + vec2f(0.0, 1e-6);
    let tex = fetch(albedo_map, i.uv, gx, gy);
    let orm = fetch(orm_map, i.uv, gx, gy);
    // Compressed normal maps hold two components.
    let flat_ = fetch(normal_map, i.uv, gx, gy).xy * 2.0 - 1.0;
    let t = vec3f(flat_, sqrt(max(1.0 - dot(flat_, flat_), 0.0025)));
    if (ALPHA_TEST) {
        let width = max(length(fwidth(i.uv)) * 60.0, 0.0);
        if (tex.a < m.params.z / (1.0 + 0.35 * min(width, 2.0)) || i.extra.y > dither(i.clip.xy) + 0.001) { discard; }
    }
    var n = normalize(i.normal);
    if (impostor) {
        let right = vec3f(n.z, 0.0, -n.x);
        n = normalize(right * t.x + vec3f(0.0, 1.0, 0.0) * t.y + n * t.z);
    } else if (m.params.w != 2.0) {
        if (!front) { n = -n; }
        n = perturb(n, i.rel, i.uv, vec3f(t.xy * m.params.z, t.z));
    }
    var s: Surface;
    s.albedo = m.base.rgb * tex.rgb;
    s.metal = m.params.x * orm.b;
    // Widen highlights where normals vary inside a pixel.
    let spread = dot(dpdx(n), dpdx(n)) + dot(dpdy(n), dpdy(n));
    s.rough = clamp(sqrt(pow(m.params.y * orm.g, 2.0) + min(spread * 0.5, 0.12)), 0.03, 1.0);
    s.normal = n;
    s.ao = i.ao;
    s.through = select(0.0, 1.0, m.params.w == 2.0 || impostor);
    return s;
}

@fragment fn fs(i: VOut, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let s = surface(i, front, false);
    var color = shade(s, i.rel, sun_shadow(i.rel, normalize(i.normal), i.clip.xy));
    color += m.emissive.rgb * m.emissive.w * fetch(emissive_map, i.uv, dpdx(i.uv) + vec2f(1e-6, 0.0), dpdy(i.uv) + vec2f(0.0, 1e-6)).rgb;
    if (m.params.w == 1.0) {
        // Hot section: glows with reheat, brightest inside the throat.
        let heat = i.extra.x;
        color += vec3f(9.0, 2.6, 0.55) * heat * heat * (0.35 + 0.65 * s.ao) + vec3f(0.35, 0.05, 0.01) * i.extra.z;
    }
    return vec4f(aerial(color, i.rel), i.extra.w);
}

@fragment fn fs_impostor(i: VOut) -> @location(0) vec4f {
    var s = surface(i, true, true);
    // Cards have no inner shading, so darken them to match the meshes.
    s.albedo *= 0.62;
    s.through *= 0.4;
    let up = normalize(s.normal + vec3f(0.0, 0.4, 0.0));
    return vec4f(aerial(shade(s, i.rel, sun_shadow(i.rel, up, i.clip.xy)), i.rel), 1.0);
}

// Canopy: reflections over a faint tint, premultiplied.
@fragment fn fs_glass(i: VOut, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    var n = normalize(i.normal);
    let v = -normalize(i.rel);
    if (dot(n, v) < 0.0) { n = -n; }
    let depth = textureLoad(scene_depth, vec2i(i.clip.xy), 0);
    if (i.clip.z < depth) { discard; }
    let nv = max(dot(n, v), 0.02);
    // Coated canopy: a slightly stronger, gold-green tinted reflection.
    let f = 0.06 + 0.94 * pow(1.0 - nv, 4.0);
    let lit = cloud_shadow(i.rel + g.camera.xyz);
    let h = normalize(g.sun.xyz + v);
    let coat = vec3f(1.0, 0.93, 0.72);
    var color = sky(reflect(-v, n), 0.6) * f * coat * 1.15;
    color += g.sun_color.rgb * lit * ggx(max(dot(n, h), 0.0), 0.0025) * 0.04 * 0.35;
    // Fine scratches and dust on the transparency, lit by the sky.
    let sc1 = textureSampleLevel(noise_map, tiled, i.uv * vec2f(9.0, 1.4) + vec2f(0.3, 0.1), 0.0);
    let sc2 = textureSampleLevel(noise_map, tiled, i.uv * vec2f(1.6, 11.0) + vec2f(0.7, 0.4), 0.0);
    let scratch = smoothstep(0.80, 0.90, sc1.b) * smoothstep(0.35, 0.65, sc1.r) + 0.6 * smoothstep(0.83, 0.92, sc2.g) * smoothstep(0.4, 0.7, sc2.b);
    let dust = smoothstep(0.62, 0.80, sc2.r) * 0.25;
    color += (irradiance(n) * 0.10 + sky(n, 3.0) * 0.05) * (scratch * 0.9 + dust);
    let tint = mix(vec3f(1.0), vec3f(0.80, 0.70, 0.42), 0.35);
    color += m.base.rgb * tint * irradiance(n) * m.base.a * 0.5;
    return vec4f(min(color, vec3f(60.0)), clamp(m.base.a * 0.7 + f * 0.9 + scratch * 0.12, 0.0, 1.0));
}
