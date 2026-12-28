struct VOut { @builtin(position) clip: vec4f, @location(0) uv: vec2f };
@vertex fn vs(@builtin(vertex_index) i: u32) -> VOut {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return VOut(vec4f(uv * 2.0 - 1.0, 0.0, 1.0), vec2f(uv.x, 1.0 - uv.y));
}
@group(1) @binding(0) var scene_depth: texture_depth_multisampled_2d;
@group(1) @binding(1) var a_map: texture_2d<f32>;
@group(1) @binding(2) var b_map: texture_2d<f32>;
@group(1) @binding(3) var c_map: texture_2d<f32>;

fn depth_at(uv: vec2f) -> f32 {
    return textureLoad(scene_depth, vec2i(clamp(uv, vec2f(0.0), vec2f(0.9999)) * g.size.xy), 0);
}
fn place(uv: vec2f, z: f32) -> vec3f {
    let p = g.inv_view_proj * vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, z, 1.0);
    return p.xyz / p.w;
}

// Ambient occlusion from depth, at half resolution.
// Middle of the texel whose depth is read. Pixels at half size lie exactly
// between texels, where rounding errors would shade flat ground in bands.
fn texel(uv: vec2f) -> vec2f { return (floor(uv * g.size.xy + 0.25) + 0.5) * g.size.zw; }

@fragment fn fs_ssao(i: VOut) -> @location(0) vec4f {
    let at = texel(i.uv);
    let z = depth_at(at);
    let d = g.lens.w / max(z, 1e-9);
    if (z <= 0.0 || d > 900.0) { return vec4f(1.0); }
    let p = place(at, z);
    // Depth steps between neighbours are too coarse for a clean normal.
    let e = 4.0 * g.size.zw;
    let px = place(at + vec2f(e.x, 0.0), depth_at(at + vec2f(e.x, 0.0))) - p;
    let mx = p - place(at - vec2f(e.x, 0.0), depth_at(at - vec2f(e.x, 0.0)));
    let py = place(i.uv + vec2f(0.0, e.y), depth_at(i.uv + vec2f(0.0, e.y))) - p;
    let my = p - place(i.uv - vec2f(0.0, e.y), depth_at(i.uv - vec2f(0.0, e.y)));
    let n = normalize(cross(select(my, py, dot(py, py) < dot(my, my)), select(mx, px, dot(px, px) < dot(mx, mx))));
    let reach = clamp(d * 0.05, 0.25, 3.0);
    let spread = min(reach / d * 1.0, 0.16);
    let turn = dither(i.clip.xy) * 6.2832;
    var sum = 0.0;
    let samples = select(9.0, 6.0, g.window.w > 0.5);
    for (var k = 0; k < i32(samples); k++) {
        let r = sqrt((f32(k) + 0.5) / samples);
        let a = f32(k) * 2.399963 + turn;
        let uv = texel(i.uv + vec2f(cos(a) * g.size.y * g.size.z, sin(a)) * r * spread);
        let q = place(uv, max(depth_at(uv), 1e-9)) - p;
        let l = length(q);
        sum += max(dot(q / max(l, 1e-4), n) - 0.09, 0.0) * smoothstep(reach * 1.6, reach * 0.4, l);
    }
    return vec4f(clamp(1.0 - sum / samples * 2.2, 0.15, 1.0));
}

// Joins the lit scene with occlusion and clouds.
@fragment fn fs_compose(i: VOut) -> @location(0) vec4f {
    let scene = textureLoad(a_map, vec2i(i.clip.xy), 0);
    let z = textureLoad(scene_depth, vec2i(i.clip.xy), 0);
    let d = g.lens.w / max(z, 1e-9);
    let texel = 2.0 * g.size.zw;
    // Four filtered reads between texels cover 4 x 4 of them, which averages
    // the pattern of the noise.
    let middle = round(i.uv / texel) * texel;
    var ao = 1.0;
    if (z > 0.0 && d < 900.0) {
        ao = 0.0;
        var total = 0.0;
        for (var k = 0; k < 4; k++) {
            let uv = middle + vec2f(select(-1.0, 1.0, (k & 1) == 0), select(-1.0, 1.0, k < 2)) * texel;
            let w = 1.0 / (0.02 + abs(g.lens.w / max(depth_at(uv), 1e-9) - d) / d);
            ao += textureSampleLevel(b_map, clamped, uv, 0.0).r * w;
            total += w;
        }
        ao /= total;
    }
    // Nine reads weigh 5 x 5 texels, which hides the grain of the clouds.
    let q = i.uv / texel - 0.5;
    let f = fract(q);
    let low = floor(q) - 1.0;
    let wide = array<vec2f, 3>(2.0 - f, vec2f(2.0), f);
    let spot = array<vec2f, 3>(low + 1.0 / (2.0 - f), low + 2.5, low + 4.0);
    var cloud = vec4f(0.0); var ctotal = 0.0;
    for (var x = 0; x < 3; x++) { for (var y = 0; y < 3; y++) {
        let uv = (vec2f(spot[x].x, spot[y].y) + 0.5) * texel;
        let zz = depth_at(uv);
        let w = wide[x].x * wide[y].y * select(0.004, 1.0, (zz <= 0.0) == (z <= 0.0) || abs(zz - z) < z * 0.3);
        cloud += textureSampleLevel(c_map, clamped, uv, 0.0) * w;
        ctotal += w;
    } }
    cloud /= ctotal;
    let color = scene.rgb * mix(1.0, ao, smoothstep(900.0, 500.0, d));
    return vec4f(color * cloud.a + cloud.rgb, scene.a);
}

// Motion blur, depth of field and heat haze. a: scene, b: haze offsets.
@fragment fn fs_lens(i: VOut) -> @location(0) vec4f {
    let bend = textureSampleLevel(b_map, clamped, i.uv, 0.0);
    let uv = i.uv + bend.xy * 0.030;
    let z = depth_at(uv);
    let d = g.lens.w / max(z, 1e-9);
    let here = textureSampleLevel(a_map, clamped, uv, 0.0);
    // Screen velocity of static scenery from the camera path.
    let rel = place(uv, max(z, 1e-7));
    let q = g.prev_view_proj * vec4f(rel + g.moved.xyz, 1.0);
    var velocity = (uv - vec2f(q.x / q.w * 0.5 + 0.5, 0.5 - q.y / q.w * 0.5)) * g.lens.z * here.a;
    let speed = length(velocity * g.size.xy);
    // Long smears hide the scenery, so the blur has a limit.
    let most = 0.017 * g.size.y;
    velocity *= min(1.0, most / max(speed, 1e-3));
    let turn = dither(i.clip.xy);
    var sum = here.rgb; var total = 1.0;
    if (speed > 1.2) {
        // Short paths need few samples.
        let count = i32(clamp(ceil(min(speed, most) * 0.6), 3.0, 8.0));
        for (var k = 0; k < count; k++) {
            let t = (f32(k) + turn) / f32(count) - 0.5;
            let s = textureSampleLevel(a_map, clamped, uv + velocity * t, 0.0);
            let w = mix(0.05, 1.0, s.a);
            sum += min(s.rgb, vec3f(24.0)) * w; total += w;
        }
    }
    // Circle of confusion, softened heat-haze blur included.
    let coc = clamp(abs(d - g.lens.x) / max(d, 0.1) * g.lens.y, 0.0, g.lens.y) + bend.w * 1.1;
    if (coc > 0.6) {
        for (var k = 0; k < 16; k++) {
            let r = sqrt((f32(k) + 0.5) / 16.0) * coc;
            let a = f32(k) * 2.399963 + turn * 6.2832;
            let at = uv + vec2f(cos(a), sin(a)) * r * g.size.zw;
            let dd = g.lens.w / max(depth_at(at), 1e-9);
            let own = clamp(abs(dd - g.lens.x) / max(dd, 0.1) * g.lens.y, 0.0, g.lens.y) + bend.w * 1.1;
            let w = select(clamp(own - r + 1.0, 0.0, 1.0), 1.0, dd >= d);
            sum += min(textureSampleLevel(a_map, clamped, at, 0.0).rgb, vec3f(24.0)) * w; total += w;
        }
    }
    return vec4f(sum / total, 1.0);
}

fn tap(uv: vec2f) -> vec3f { return min(textureSampleLevel(a_map, clamped, uv, 0.0).rgb, vec3f(90.0)); }

@fragment fn fs_down(i: VOut) -> @location(0) vec4f {
    let e = 1.0 / vec2f(textureDimensions(a_map));
    var c = tap(i.uv) * 0.125;
    for (var k = 0; k < 4; k++) {
        let s = vec2f(select(-1.0, 1.0, (k & 1) == 0), select(-1.0, 1.0, k < 2));
        c += tap(i.uv + s * e) * 0.125 + tap(i.uv + s * e * 2.0) * 0.03125;
        c += tap(i.uv + vec2f(s.x, 0.0) * e * 2.0 * f32(k & 1)) * 0.0625 + tap(i.uv + vec2f(0.0, s.y) * e * 2.0) * 0.0469;
    }
    return vec4f(c / 1.03, 1.0);
}
@fragment fn fs_up(i: VOut) -> @location(0) vec4f {
    let e = 1.0 / vec2f(textureDimensions(a_map));
    var c = tap(i.uv) * 4.0;
    for (var k = 0; k < 4; k++) {
        let s = vec2f(select(-1.0, 1.0, (k & 1) == 0), select(-1.0, 1.0, k < 2));
        c += tap(i.uv + s * e);
    }
    c += (tap(i.uv + vec2f(e.x, 0.0)) + tap(i.uv - vec2f(e.x, 0.0)) + tap(i.uv + vec2f(0.0, e.y)) + tap(i.uv - vec2f(0.0, e.y))) * 2.0;
    return vec4f(c / 16.0, 1.0);
}


// FXAA (console-style, luma edge detection) on the tone-mapped picture.
fn fl(uv: vec2f) -> f32 {
    let c = textureSampleLevel(a_map, clamped, uv, 0.0).rgb;
    return dot(c, vec3f(0.299, 0.587, 0.114));
}

fn fxaa(uv: vec2f) -> vec3f {
    let e = g.size.zw;
    let m = textureSampleLevel(a_map, clamped, uv, 0.0).rgb;
    let lM = fl(uv);
    let lNW = fl(uv + vec2f(-e.x, -e.y));
    let lNE = fl(uv + vec2f(e.x, -e.y));
    let lSW = fl(uv + vec2f(-e.x, e.y));
    let lSE = fl(uv + vec2f(e.x, e.y));
    let lMin = min(lM, min(min(lNW, lNE), min(lSW, lSE)));
    let lMax = max(lM, max(max(lNW, lNE), max(lSW, lSE)));
    if (lMax - lMin < max(0.0312, lMax * 0.125)) { return m; }
    var dir = vec2f(-((lNW + lNE) - (lSW + lSE)), (lNW + lSW) - (lNE + lSE));
    let reduce = max((lNW + lNE + lSW + lSE) * 0.03125, 0.0078125);
    let rcp = 1.0 / (min(abs(dir.x), abs(dir.y)) + reduce);
    dir = clamp(dir * rcp, vec2f(-8.0), vec2f(8.0)) * e;
    let a = 0.5 * (textureSampleLevel(a_map, clamped, uv + dir * (1.0 / 3.0 - 0.5), 0.0).rgb + textureSampleLevel(a_map, clamped, uv + dir * (2.0 / 3.0 - 0.5), 0.0).rgb);
    let b = a * 0.5 + 0.25 * (textureSampleLevel(a_map, clamped, uv - dir * 0.5, 0.0).rgb + textureSampleLevel(a_map, clamped, uv + dir * 0.5, 0.0).rgb);
    let lB = dot(b, vec3f(0.299, 0.587, 0.114));
    return select(b, a, lB < lMin || lB > lMax);
}

// ACES (Hill's fit of the reference and output transforms).
fn aces(c: vec3f) -> vec3f {
    let a = mat3x3f(vec3f(0.59719, 0.07600, 0.02840), vec3f(0.35458, 0.90834, 0.13383), vec3f(0.04823, 0.01566, 0.83777));
    let b = mat3x3f(vec3f(1.60475, -0.10208, -0.00327), vec3f(-0.53108, 1.10813, -0.07276), vec3f(-0.07367, -0.00605, 1.07602));
    let v = a * c;
    let r = (v * (v + 0.0245786) - 0.000090537) / (v * (0.983729 * v + 0.4329510) + 0.238081);
    return clamp(b * r, vec3f(0.0), vec3f(1.0));
}

@fragment fn fs_grade(i: VOut) -> @location(0) vec4f {
    let c = i.uv - 0.5;
    var color = fxaa(i.uv);
    // A light sharpening restores edges after the multisample resolve and FXAA.
    let e = g.size.zw;
    let blur = (textureSampleLevel(a_map, clamped, i.uv + vec2f(e.x, 0.0), 0.0).rgb + textureSampleLevel(a_map, clamped, i.uv - vec2f(e.x, 0.0), 0.0).rgb
        + textureSampleLevel(a_map, clamped, i.uv + vec2f(0.0, e.y), 0.0).rgb + textureSampleLevel(a_map, clamped, i.uv - vec2f(0.0, e.y), 0.0).rgb) * 0.25;
    color = max(color + clamp((color - blur) * 0.42, -color * 0.30, color * 0.30), vec3f(0.0));
    let bloom = textureSampleLevel(b_map, clamped, i.uv, 0.0).rgb / 3.0;
    // Film halation: the glow around bright light is a little warmer.
    color = mix(color, bloom, 0.045) + bloom * vec3f(0.013, 0.008, 0.005);
    color *= g.sun.w * (1.0 - 0.55 * dot(c, c));
    // A touch of contrast around middle grey before the curve.
    color = 0.18 * pow(max(color, vec3f(1e-5)) / 0.18, vec3f(1.07));
    var out = aces(color * 1.12);
    out = select(1.055 * pow(max(out, vec3f(1e-6)), vec3f(1.0 / 2.4)) - 0.055, out * 12.92, out <= vec3f(0.0031308));
    let luma = dot(out, vec3f(0.2126, 0.7152, 0.0722));
    out = mix(vec3f(luma), out, 1.14);
    // Print film: cool shadows, warm highlights and a soft toe.
    out *= mix(vec3f(0.985, 0.985, 1.045), vec3f(1.012, 1.0, 0.982), smoothstep(0.08, 0.72, luma));
    out = mix(out, out * out * (3.0 - 2.0 * out), 0.14);
    out += (hash21(i.clip.xy + fract(g.camera.w) * 61.0) - 0.5) * 0.013;
    // God rays: light scattered towards the sun, blocked by clouds and terrain.
    let sun_clip = g.view_proj * vec4f(g.sun.xyz * 40000.0, 1.0);
    if (sun_clip.w > 0.0 && g.sun.y > -0.05 && g.space.x < 0.99) {
        let sun_uv = vec2f(sun_clip.x / sun_clip.w * 0.5 + 0.5, 0.5 - sun_clip.y / sun_clip.w * 0.5);
        let to_sun = sun_uv - i.uv;
        let away = length(to_sun);
        if (away < 1.6) {
            let rays = select(12, 8, g.window.w > 0.5);
            var shaft = 0.0;
            let jitter = hash21(i.clip.xy);
            for (var k = 0; k < rays; k++) {
                let f = (f32(k) + jitter) / f32(rays);
                let uv = i.uv + to_sun * f * 0.85;
                if (any(uv < vec2f(0.0)) || any(uv > vec2f(1.0))) { continue; }
                let z = textureLoad(scene_depth, vec2i(uv * g.size.xy), 0);
                let sky = select(0.0, 1.0, z <= 0.0);
                let bright = dot(textureSampleLevel(a_map, clamped, uv, 0.0).rgb, vec3f(0.3, 0.5, 0.2));
                shaft += sky * smoothstep(0.55, 1.4, bright) * (1.0 - f);
            }
            shaft /= f32(rays);
            let low = 1.0 - smoothstep(0.35, 0.8, g.sun.y);
            let tint = mix(vec3f(1.0, 0.95, 0.85), vec3f(1.0, 0.72, 0.42), low);
            out += tint * shaft * (0.12 + 0.2 * low) * (1.0 - smoothstep(0.3, 1.6, away)) * (1.0 - g.space.x);
        }
    }
    // Light speed: radial streaks, a chromatic pull and a blue-white glow.
    let warp = g.moved.w;
    if (warp > 0.002) {
        let aspect = g.size.x * g.size.w;
        let d = (i.uv - 0.5) * vec2f(aspect, 1.0);
        let r = length(d);
        let angle = atan2(d.y, d.x);
        let lanes = 140.0;
        let lane = floor((angle / 6.2831853 + 0.5) * lanes);
        let seed = hash21(vec2f(lane, 7.0));
        let flow = fract(r * 2.2 - g.camera.w * (1.5 + 2.5 * warp) + seed * 3.0);
        let streak = smoothstep(0.55, 1.0, flow) * step(0.35, hash21(vec2f(lane, floor(r * 2.2 - g.camera.w * (1.5 + 2.5 * warp) + seed * 3.0))));
        let edge = smoothstep(0.06, 0.55, r);
        let glow = streak * edge * warp;
        // Chromatic warp: pull red and blue apart along the radius.
        let shift = d * 0.035 * warp / max(r, 1e-3) * vec2f(g.size.z, g.size.w) * r * 2.0;
        let red = textureSampleLevel(a_map, clamped, i.uv + shift, 0.0).r;
        let blue = textureSampleLevel(a_map, clamped, i.uv - shift, 0.0).b;
        out = mix(out, vec3f(red, out.g, blue), warp * 0.8);
        out += vec3f(0.55, 0.8, 1.0) * glow * 0.9;
        out += vec3f(0.25, 0.45, 1.0) * warp * 0.10 * edge;
    }
    return vec4f(clamp(out, vec3f(0.0), vec3f(1.0)), 1.0);
}
