// Volumetric cumulus at half resolution. rgb is light, a is transmittance.
@group(1) @binding(0) var scene_depth: texture_depth_multisampled_2d;
struct VOut { @builtin(position) clip: vec4f, @location(0) uv: vec2f };
@vertex fn vs(@builtin(vertex_index) i: u32) -> VOut {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return VOut(vec4f(uv * 2.0 - 1.0, 0.0, 1.0), vec2f(uv.x, 1.0 - uv.y));
}

fn density(p: vec3f, cheap: bool) -> f32 {
    let h = (p.y - CLOUD_BASE) / (CLOUD_TOP - CLOUD_BASE);
    if (h <= 0.0 || h >= 1.0) { return 0.0; }
    // Shear the column with height, or the towers would stand like pillars.
    let lean = textureSampleLevel(cloud_noise, tiled, vec3f(p.x, p.y * 2.0, p.z) / 5200.0, 0.0).rg - 0.5;
    let cover = smoothstep(0.10, 0.95, weather(p.xz + lean * 1500.0));
    if (cover <= 0.01) { return 0.0; }
    // Flat bases, rounded tops that rise with the coverage.
    let profile = smoothstep(0.0, 0.09, h) * smoothstep(0.22 + 0.78 * cover, 0.10 + 0.35 * cover, h);
    let q = (p * vec3f(1.0, 1.9, 1.0) + vec3f(g.camera.w * 9.0, 0.0, g.camera.w * 4.0)) / 3100.0;
    let shape = textureSampleLevel(cloud_noise, tiled, q, 0.0);
    let base = shape.r * 0.72 + shape.g * 0.20 + shape.b * 0.10;
    var d = (base - (1.0 - cover * profile * 1.05)) * 2.6;
    if (d <= 0.0) { return 0.0; }
    if (!cheap) {
        let fine = textureSampleLevel(cloud_noise, tiled, q * 6.3 + vec3f(0.0, g.camera.w * 0.004, 0.0), 0.0);
        let erode = mix(fine.a, 1.0 - fine.b, clamp(h * 3.0, 0.0, 1.0)) * 0.6 + fine.g * 0.4;
        d -= erode * 0.36 * (1.0 - clamp(d, 0.0, 1.0) * 0.6);
    }
    return clamp(d, 0.0, 1.0);
}

fn phase(c: f32, k: f32) -> f32 { return (1.0 - k * k) / (12.566 * pow(1.0 + k * k - 2.0 * k * c, 1.5)); }

@fragment fn fs(i: VOut) -> @location(0) vec4f {
    let ndc = vec4f(i.uv.x * 2.0 - 1.0, 1.0 - i.uv.y * 2.0, 1.0, 1.0);
    let p = g.inv_view_proj * ndc;
    let ray = p.xyz / p.w;
    let dir = normalize(ray);
    let z = textureLoad(scene_depth, vec2i(i.uv * g.size.xy), 0);
    var limit = 60000.0;
    if (z > 0.0) { limit = length(ray) / z; }
    // Painted clouds take over above the weather.
    let share = 1.0 - g.space.z;
    if (share <= 0.0) { return vec4f(0.0, 0.0, 0.0, 1.0); }
    let y = g.camera.y;
    var t0 = 0.0; var t1 = limit;
    if (abs(dir.y) > 1e-4) {
        let a = (CLOUD_BASE - y) / dir.y; let b = (CLOUD_TOP - y) / dir.y;
        t0 = max(min(a, b), 0.0); t1 = min(max(a, b), limit);
    } else if (y < CLOUD_BASE || y > CLOUD_TOP) { return vec4f(0.0, 0.0, 0.0, 1.0); }
    t1 = min(t1, t0 + 26000.0);
    if (t1 <= t0 || t0 > 55000.0) { return vec4f(0.0, 0.0, 0.0, 1.0); }
    let c = dot(dir, g.sun.xyz);
    let glow = mix(phase(c, 0.78), phase(c, -0.18), 0.45) * 1.25 + 0.035;
    let up = irradiance(vec3f(0.0, 1.0, 0.0)) / PI;
    let down = irradiance(vec3f(0.0, -1.0, 0.0)) / PI;
    var light = vec3f(0.0);
    var clear = 1.0;
    var reach = 0.0;
    var t = t0;
    let jitter = dither(i.clip.xy);
    let phone = g.window.w > 0.5;
    var ds = max((t1 - t0) / select(84.0, 56.0, phone), 40.0);
    t += ds * jitter;
    let steps = select(96, 60, phone);
    for (var n = 0; n < steps; n++) {
        if (t > t1 || clear < 0.015) { break; }
        let q = g.camera.xyz + dir * t;
        // Small steps near the camera, longer ones far away.
        let step_ = max(ds * 0.60, 31.0 + t * 0.0115);
        if (weather(q.xz) <= 0.0) {
            // Clear air: nothing to find before the next cloud.
            t += step_ * select(2.5, 3.2, phone);
            continue;
        }
        let d = density(q, false);
        if (d > 0.0) {
            var depth = 0.0;
            var l = 62.0;
            // Deep inside a cloud the light hardly changes any more.
            let looks = select(4, 2, clear < 0.15);
            for (var k = 0; k < looks; k++) {
                depth += density(q + g.sun.xyz * l, k > 0) * l * 0.95;
                l *= 2.1;
            }
            if (looks == 2) { depth *= 1.7; }
            let sigma = d * 0.034;
            let tau = depth * 0.034;
            // Beer's law plus an approximation of multiple scattering.
            let beam = exp(-tau) + 0.42 * exp(-tau * 0.28) + 0.20 * exp(-tau * 0.07);
            let powder = 1.0 - 0.55 * exp(-d * 5.0);
            let h = clamp((q.y - CLOUD_BASE) / (CLOUD_TOP - CLOUD_BASE), 0.0, 1.0);
            let source = g.sun_color.rgb * beam * glow * powder * 1.55 + mix(down, up, 0.35 + 0.65 * h) * (0.30 + 0.45 * h);
            let a = exp(-sigma * step_);
            light += clear * (1.0 - a) * source;
            reach += clear * (1.0 - a) * t;
            clear *= a;
        }
        t += step_;
    }
    if (clear > 0.995) { return vec4f(0.0, 0.0, 0.0, 1.0); }
    // Aerial perspective at the mean depth of the cloud.
    let cover = 1.0 - clear;
    let rel = dir * reach / cover;
    let hazy = aerial(light / cover, rel);
    let far = smoothstep(52000.0, 26000.0, reach / cover) * share;
    return vec4f(hazy * cover * far, mix(1.0, clear, far));
}
