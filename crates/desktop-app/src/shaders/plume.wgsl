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

fn width(state: vec4f) -> f32 { return select(1.75, 1.0, state.z > 0.5); }

@vertex fn vs(@builtin(vertex_index) i: u32, v: IIn) -> VOut {
    var cube = CUBE; var faces = FACES;
    let c = cube[faces[i]];
    let k = width(v.state) * v.shape.x;
    let q = vec4f(c.x * k, c.y * k, c.z * v.shape.y, 1.0);
    let rel = vec3f(dot(v.r0, q), dot(v.r1, q), dot(v.r2, q));
    return VOut(g.view_proj * vec4f(bend_rigid(vec3f(v.r0.w, v.r1.w, v.r2.w), rel), 1.0), rel, v.r0, v.r1, v.r2, v.shape, v.state);
}

fn turbulence(p: vec3f) -> f32 { return textureSampleLevel(cloud_noise, tiled, p, 0.0).g; }

// Emitted light at a point in the plume, s metres behind the nozzle exit.
fn flame(p: vec3f, i: VOut) -> vec4f {
    let radius = i.shape.x; let total = i.shape.y; let cell = i.shape.z; let cells = i.shape.w;
    let reheat = i.state.x;
    let s = p.z;
    let t = g.camera.w;
    let u = s / total;
    let churn = turbulence(vec3f(p.xy * 0.16, s * 0.055 - t * 2.9) + i.state.y);
    let churn2 = turbulence(vec3f(p.xy * 0.42, s * 0.16 - t * 5.3) + i.state.y * 1.7);
    // Only the outer shear layer churns; the shock train stays steady.
    let wobble = (churn - 0.5) * 0.40 * u;
    let r_raw = length(p.xy) / radius;
    let r = mix(r_raw, length(p.xy + vec2f(wobble, (churn2 - 0.5) * 0.25 * u)) / radius, smoothstep(0.45, 0.95, r_raw));
    // The jet boundary breathes with the shock cells, then the core closes.
    let phase = s / cell;
    let bound = (0.90 + 0.075 * sin(phase * 6.2832 - 1.2) * exp(-u * 1.8)) * mix(1.0, 0.50, u * u);
    let core = smoothstep(bound, bound * 0.35, r) * exp(-u * 2.0) * (1.0 - smoothstep(0.86, 1.0, u));
    let shear = exp(-pow((r - bound * 0.92) / (0.13 + 0.34 * u), 2.0)) * (1.0 - smoothstep(0.50, 1.0, u)) * smoothstep(0.0, 0.03, u) * (0.15 + 0.75 * churn + 0.3 * churn2);
    let flicker = 0.94 + 0.06 * sin(t * 61.0 + i.state.y * 9.0) * sin(t * 37.0 + 1.0);
    // Translucent supersonic jet: a blue-white column leaving the nozzle,
    // warming to amber downstream, wrapped in an orange shear layer.
    let tail = 1.0 - smoothstep(0.70, 1.0, u);
    let blue = vec3f(0.28, 0.48, 1.0) * core * 1.5 * exp(-u * 1.15);
    let white = vec3f(0.75, 0.86, 1.0) * pow(core, 1.4) * 1.1 * exp(-u * 2.6);
    let amber = vec3f(1.0, 0.46, 0.12) * smoothstep(1.05, 0.05, r) * exp(-u * 0.85) * tail * 0.62 * smoothstep(0.06, 0.26, u);
    let rim = vec3f(1.0, 0.36, 0.08) * shear * 0.75 * exp(-u * 0.7);
    var light = blue + white + amber + rim;
    // Mach diamonds: each shock cell is a translucent diamond bounded by the
    // bright oblique shocks, with an incandescent knot where they cross on
    // the axis. Blue-white beside the nozzle, turning orange-amber downstream.
    let rd = r_raw;
    var at = 0.55 * cell;
    var step_ = cell;
    for (var k = 0.0; k < cells; k += 1.0) {
        let x = (s - at) / step_;
        let age = clamp(k / max(cells - 1.0, 1.0), 0.0, 1.0);
        let tint = mix(vec3f(0.50, 0.70, 1.0), vec3f(1.0, 0.56, 0.18), smoothstep(0.0, 0.8, age));
        let knot_tint = mix(vec3f(0.85, 0.92, 1.0), vec3f(1.0, 0.80, 0.50), smoothstep(0.0, 0.85, age));
        let ax = abs(x);
        // Diamond half-width shrinks linearly from the crossing to the cell ends.
        let half_w = 0.70 * bound * (1.0 - ax * 2.0);
        let in_cell = step(ax, 0.5) * step(0.0, half_w);
        // Distance to the oblique shock lines, measured across the radius.
        let gap = abs(rd - half_w);
        let edge = exp(-pow(gap / 0.040, 2.0)) * in_cell * smoothstep(1.05 * bound, 0.80 * bound, rd);
        let inside = smoothstep(half_w, half_w - 0.10, rd) * in_cell;
        // Shock disc across the jet at the crossing, and the hot knot on the axis.
        let disc = exp(-pow(x * 11.0, 2.0)) * smoothstep(0.66 * bound, 0.30 * bound, rd);
        let knot = exp(-pow(x * 7.0, 2.0) - pow(rd * 3.6, 2.0));
        let fade = pow(0.84, k) * flicker * tail;
        // Thin shock lines and hot knots, with only a faint fill, so the
        // diamonds read as translucent shocks inside the luminous jet
        // instead of a row of solid tiles.
        light += tint * (inside * 0.04 + edge * 4.6) * fade;
        light += knot_tint * (disc * 1.6 + knot * 11.0) * fade;
        at += step_;
        step_ *= 0.94;
    }
    light *= reheat;
    let hazed = (shear * 0.02 + core * 0.012) * reheat;
    return vec4f(light / radius * 0.50, hazed / radius);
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
    let steps = 56;
    let ds = (t1 - t0) / f32(steps);
    var glow = vec3f(0.0);
    var clear = 1.0;
    let start = t0 + ds * dither(i.clip.xy);
    let lit = g.sun_color.rgb * 0.16 + irradiance(vec3f(0.0, 1.0, 0.0)) * 0.30;
    for (var n = 0; n < steps; n++) {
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
    let offset = (slow + shimmer) * amount * 0.22 * clamp(26.0 / max(t, 6.0), 0.0, 1.2);
    return vec4f(offset + p.xy * 0.0, 0.0, amount * 0.3);
}
