// Afterburner plume and vapour cone, ray-marched inside a bounding box.
@group(1) @binding(0) var scene_depth: texture_depth_multisampled_2d;

struct IIn {
    @location(4) r0: vec4f, @location(5) r1: vec4f, @location(6) r2: vec4f,
    @location(7) shape: vec4f,  // radius, length, cell length, cells
    @location(8) state: vec4f,  // reheat, seed, kind, spool
};
struct VOut {
    @builtin(position) clip: vec4f, @location(0) rel: vec3f,
    @location(1) @interpolate(flat) r0: vec4f, @location(2) @interpolate(flat) r1: vec4f, @location(3) @interpolate(flat) r2: vec4f,
    @location(4) @interpolate(flat) shape: vec4f, @location(5) @interpolate(flat) state: vec4f,
};

const CUBE = array<vec3f, 8>(vec3f(-1.0, -1.0, 0.0), vec3f(1.0, -1.0, 0.0), vec3f(1.0, 1.0, 0.0), vec3f(-1.0, 1.0, 0.0),
    vec3f(-1.0, -1.0, 1.0), vec3f(1.0, -1.0, 1.0), vec3f(1.0, 1.0, 1.0), vec3f(-1.0, 1.0, 1.0));
const FACES = array<u32, 36>(0u,2u,1u, 0u,3u,2u, 4u,5u,6u, 4u,6u,7u, 0u,1u,5u, 0u,5u,4u, 2u,3u,7u, 2u,7u,6u, 1u,2u,6u, 1u,6u,5u, 0u,4u,7u, 0u,7u,3u);

fn width(state: vec4f) -> f32 { return select(2.05, 1.0, state.z > 0.5); }

@vertex fn vs(@builtin(vertex_index) i: u32, v: IIn) -> VOut {
    var cube = CUBE; var faces = FACES;
    let c = cube[faces[i]];
    let k = width(v.state) * v.shape.x;
    let q = vec4f(c.x * k, c.y * k, c.z * v.shape.y, 1.0);
    let rel = vec3f(dot(v.r0, q), dot(v.r1, q), dot(v.r2, q));
    return VOut(g.view_proj * vec4f(bend_rigid(vec3f(v.r0.w, v.r1.w, v.r2.w), rel), 1.0), rel, v.r0, v.r1, v.r2, v.shape, v.state);
}

fn turbulence(p: vec3f) -> f32 { return textureSampleLevel(cloud_noise, tiled, p, 0.0).g; }

// Colour of glowing gas, from a deep red ember to a white-hot core.
fn fire(heat: f32) -> vec3f {
    let h = clamp(heat, 0.0, 1.5);
    return vec3f(1.0, 0.33, 0.030) * smoothstep(0.02, 0.45, h) * h * 0.95
        + vec3f(1.0, 0.54, 0.085) * pow(h, 2.4) * 1.05
        + vec3f(1.0, 0.86, 0.60) * pow(h, 6.0) * 1.9;
}

// Emitted light at a point in the plume, s metres behind the nozzle exit.
fn flame(p: vec3f, i: VOut) -> vec4f {
    let radius = i.shape.x; let total = i.shape.y; let cell = i.shape.z; let cells = i.shape.w;
    let reheat = i.state.x;
    let s = p.z;
    let t = g.camera.w;
    let u = s / total;
    let seed = i.state.y;
    // Billows race downstream; fine tongues race faster and lick outwards.
    let slow = textureSampleLevel(cloud_noise, tiled, vec3f(p.xy * 0.15, s * 0.050 - t * 3.1) + seed, 0.0);
    let fast = textureSampleLevel(cloud_noise, tiled, vec3f(p.xy * 0.47, s * 0.14 - t * 6.2) + seed * 1.7, 0.0);
    let churn = slow.g; let churn2 = fast.g;
    let loose = smoothstep(0.02, 0.75, u);
    let push_ = (vec2f(churn, slow.r) - 0.5) * 1.5 * loose + (vec2f(churn2, fast.r) - 0.5) * 0.75 * loose;
    let r_raw = length(p.xy) / radius;
    let r = length(p.xy / radius + push_);
    let flicker = 0.88 + 0.12 * sin(t * 61.0 + seed * 9.0) * sin(t * 37.0 + 1.0);

    // The jet swells behind the nozzle; its end is torn into tongues.
    let phase = s / cell;
    let bound = (0.92 + 0.07 * sin(phase * 6.2832 - 1.2) * exp(-u * 2.2) + 0.34 * sqrt(u)) * mix(1.0, 0.62, u * u);
    let torn = 1.0 - smoothstep(0.50, 1.0, u + (0.52 - churn) * 0.60 + (0.5 - churn2) * 0.34);
    let body = smoothstep(bound, bound * 0.30, r) * torn;
    let shear = exp(-pow((r - bound * 0.82) / (0.16 + 0.42 * u), 2.0)) * torn * smoothstep(0.0, 0.04, u);

    // Fire: hottest along the axis and near the nozzle, mottled by the eddies.
    let mottle = 0.45 + 1.10 * mix(churn, churn2, 0.45);
    let heat = body * (1.14 - 0.62 * u) * mix(1.0, mottle, 0.35 + 0.65 * loose);
    var light = fire(heat) * 1.02 * flicker;
    light += fire(0.62 * shear * (0.35 + 1.2 * churn2)) * 0.95 * exp(-u * 0.9);

    // The throat glows white-hot, with a trace of blue where fuel still burns.
    let throat = exp(-s / (0.95 * radius)) * smoothstep(1.02, 0.55, r_raw);
    light += vec3f(1.0, 0.80, 0.52) * throat * 2.2 * flicker;
    light += vec3f(0.16, 0.30, 1.0) * smoothstep(bound, bound * 0.6, r_raw) * exp(-u * 5.0) * 0.16;

    // Hot knots of the shock train, wrapped in the fire.
    var at = 0.55 * cell;
    var step_ = cell;
    for (var k = 0.0; k < cells; k += 1.0) {
        let x = (s - at) / step_;
        if (abs(x) < 0.75) {
            let taper = select(abs(x) * 2.6, abs(x) * 1.75, x > 0.0);
            let cone = (0.62 - taper) * bound;
            let edge = smoothstep(cone + 0.12, cone - 0.18, r_raw) * step(0.0, cone + 0.12);
            let heart = exp(-pow(x * 4.6, 2.0) - pow(r_raw * 2.8, 2.0));
            let fade = pow(0.84, k) * flicker * (0.80 + 0.40 * churn2);
            light += (vec3f(1.0, 0.60, 0.24) * edge * 0.55 + vec3f(1.0, 0.86, 0.62) * heart * 2.6) * fade;
        }
        at += step_;
        step_ *= 0.94;
    }
    light *= reheat;
    // Per-class flame profile (state.z): 0 classic fighters, 0.25 fifth-gen and
    // hypersonic, 0.4 bombers and low-bypass cruise.
    let profile = i.state.z;
    if (profile > 0.15 && profile < 0.35) {
        // Electric blue-white flame with a violet-blue core.
        let lum = dot(light, vec3f(0.30, 0.55, 0.15));
        let hot = smoothstep(0.25, 1.6, lum);
        let blue = mix(vec3f(0.22, 0.36, 1.0), vec3f(0.62, 0.78, 1.0), hot) * lum * 1.25;
        let core = vec3f(0.55, 0.45, 1.0) * pow(hot, 3.0) * lum * 0.35;
        light = blue + core + vec3f(0.85, 0.92, 1.0) * pow(hot, 6.0) * lum * 0.8;
    } else if (profile > 0.35 && profile < 0.5) {
        // Short, warm amber exhaust glow with a soft heat haze.
        let lum = dot(light, vec3f(0.30, 0.55, 0.15));
        light = vec3f(1.0, 0.62, 0.22) * lum * 0.55 + vec3f(1.0, 0.80, 0.45) * pow(clamp(lum, 0.0, 1.5), 3.0) * 0.25;
    } else {
        // Classic fighters: keep the fiery orange-white, lift the white-hot core a little.
        light += vec3f(1.0, 0.92, 0.80) * pow(clamp(dot(light, vec3f(0.3, 0.55, 0.15)) - 0.9, 0.0, 2.0), 2.0) * 0.25;
    }
    // Glowing hot nozzle ring right at the exit.
    let ring_glow = exp(-s / (0.22 * radius)) * exp(-pow((r_raw - 0.92) / 0.16, 2.0)) * reheat;
    let ring_color = select(vec3f(1.0, 0.42, 0.12), vec3f(0.45, 0.62, 1.0), profile > 0.15 && profile < 0.35);
    light += ring_color * ring_glow * select(1.6, 0.7, profile > 0.35 && profile < 0.5);
    // Thin hot smoke gathers around the torn end.
    let soot = (body * 1.15 + shear * 0.30 + smoothstep(0.35, 0.95, u) * smoothstep(bound * 1.35, bound * 0.4, r) * churn * 0.16) * reheat;
    return vec4f(light / radius * 1.75, soot / radius);
}

// Condensation cone: a thin shell that flares out behind the shock.
fn vapour(p: vec3f, i: VOut) -> vec4f {
    let u = p.z / i.shape.y;
    let r = length(p.xy) / i.shape.x;
    let shell = 0.30 + 0.62 * pow(u, 0.62);
    let n = turbulence(vec3f(p.xy * 0.07, p.z * 0.09 - g.camera.w * 1.4));
    let body = exp(-pow((r - shell) / (0.05 + 0.11 * u), 2.0)) + 0.32 * smoothstep(shell, shell * 0.6, r) * smoothstep(0.0, 0.3, u);
    let density = body * smoothstep(0.0, 0.10, u) * (1.0 - smoothstep(0.55, 1.0, u)) * (0.35 + 1.1 * n) * i.state.x * 0.17;
    return vec4f(0.0, 0.0, 0.0, density);
}

@fragment fn fs(i: VOut) -> @location(0) vec4f {
    // Local ray: the rows hold a rotation with a uniform scale of one.
    let ax = vec3f(i.r0.x, i.r1.x, i.r2.x); let ay = vec3f(i.r0.y, i.r1.y, i.r2.y); let az = vec3f(i.r0.z, i.r1.z, i.r2.z);
    let origin = -vec3f(i.r0.w, i.r1.w, i.r2.w);
    let far = length(i.rel);
    let dir = i.rel / far;
    let o = vec3f(dot(ax, origin), dot(ay, origin), dot(az, origin));
    let d = vec3f(dot(ax, dir), dot(ay, dir), dot(az, dir));
    let k = width(i.state) * i.shape.x;
    let inv = 1.0 / select(d, vec3f(1e-6), abs(d) < vec3f(1e-6));
    let a = (vec3f(-k, -k, 0.0) - o) * inv; let b = (vec3f(k, k, i.shape.y) - o) * inv;
    let lo = min(a, b); let hi = max(a, b);
    let t0 = max(max(lo.x, max(lo.y, lo.z)), 0.0);
    var t1 = min(hi.x, min(hi.y, hi.z));
    let z = textureLoad(scene_depth, vec2i(i.clip.xy), 0);
    if (z > 0.0) { t1 = min(t1, far * i.clip.z / z); }
    if (t1 <= t0) { discard; }
    let steps = select(34, 26, i.state.z > 0.5);
    let ds = (t1 - t0) / f32(steps);
    var glow = vec3f(0.0);
    var clear = 1.0;
    let start = t0 + ds * dither(i.clip.xy);
    let lit = g.sun_color.rgb * 0.16 + irradiance(vec3f(0.0, 1.0, 0.0)) * 0.30;
    for (var n = 0; n < steps; n++) {
        if (clear < 0.02) { break; }
        let p = o + d * (start + ds * f32(n));
        var e: vec4f;
        if (i.state.z > 0.5) { e = vapour(p, i); e = vec4f(lit * e.a, e.a); } else { e = flame(p, i); }
        glow += clear * e.rgb * ds;
        clear *= exp(-e.a * ds);
    }
    return vec4f(glow, 1.0 - clear);
}

// Refraction behind the nozzles, written to a separate target.
@fragment fn fs_haze(i: VOut) -> @location(0) vec4f {
    let q = vec3f(i.r0.w, i.r1.w, i.r2.w);
    let az = vec3f(i.r0.z, i.r1.z, i.r2.z);
    let dir = normalize(i.rel);
    // Closest approach of the view ray to the jet axis.
    let c = dot(dir, az);
    let s = clamp((dot(-q, az) + dot(q, dir) * c) / max(1.0 - c * c, 1e-3), 0.0, i.shape.y);
    let on = q + az * s;
    let t = max(dot(on, dir), 0.0);
    let gap = length(on - dir * t) / i.shape.x;
    let u = s / i.shape.y;
    let amount = exp(-pow(gap / (0.8 + 0.7 * u), 2.0)) * (1.0 - u * 0.75) * (0.35 + 0.65 * i.state.x) * i.state.w;
    let p = (on - dir * 0.0 + dir * t) * 0.0 + dir * t + g.camera.xyz * 0.0;
    let n1 = textureSampleLevel(noise_map, tiled, vec2f(gap * 0.09 + dir.y * 1.9 + u * 0.7, s * 0.045 - g.camera.w * 2.1), 0.0);
    let n2 = textureSampleLevel(noise_map, tiled, vec2f(dir.x * 2.3 - u, s * 0.11 - g.camera.w * 3.3), 0.0);
    // Fine, fast shimmer on top of the slow billows.
    let n3 = textureSampleLevel(noise_map, tiled, vec2f(gap * 0.31 + u * 1.3, s * 0.27 - g.camera.w * 6.7), 0.0);
    // Subtle shimmer: small, fine ripples rather than big billows, so the
    // shock diamonds stay crisp behind the hot exhaust.
    let shimmer = (vec2f(n3.b, n3.g) - 0.5) * 0.8;
    let slow = (vec2f(n1.g + n2.b, n1.b + n2.g) - 1.0) * 0.45;
    let offset = (slow + shimmer) * amount * 0.40 * clamp(26.0 / max(t, 6.0), 0.0, 1.2);
    return vec4f(offset + p.xy * 0.0, 0.0, amount * 0.3);
}
