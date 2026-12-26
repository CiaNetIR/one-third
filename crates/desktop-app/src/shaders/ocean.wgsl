struct VOut { @builtin(position) clip: vec4f, @location(0) rel: vec3f, @location(1) flat_pos: vec2f, @location(2) crest: f32 };

// Swell for the mesh: direction, wavelength and amplitude of Gerstner waves.
const SWELL = array<vec4f, 6>(
    vec4f(0.80, 0.60, 118.0, 0.62), vec4f(0.99, 0.14, 71.0, 0.40), vec4f(0.45, 0.89, 47.0, 0.27),
    vec4f(0.90, -0.44, 31.0, 0.17), vec4f(0.20, 0.98, 21.0, 0.11), vec4f(0.70, 0.71, 13.5, 0.075));

@vertex fn vs(@builtin(vertex_index) index: u32) -> VOut {
    // Polar grid around the camera, with rings that grow geometrically. From
    // high above it starts wider and reaches the horizon.
    let sector = index % 321u;
    let ring = index / 321u;
    let first = max(1.6, g.camera.y * 0.02);
    let last = clamp(1.25 * sqrt(2.0 * EARTH * max(g.camera.y, 0.0)) + 12000.0, 150000.0, 700000.0);
    let r = select(first * pow(last / first, f32(ring) / 230.0), 0.0, ring == 0u);
    let a = f32(sector) * 6.2831853 / 320.0;
    let around = r * vec2f(cos(a), sin(a));
    let world = g.camera.xz + around;
    let near = g.wrap.xy + around;
    let deep = clamp(-land(world).x / 14.0, 0.06, 1.0);
    let spacing = max(r * 0.05, 0.5);
    var p = vec3f(around.x, -g.camera.y, around.y);
    var crest = 0.0;
    for (var i = 0; i < 6; i++) {
        let w = SWELL[i];
        let k = 6.2831853 / w.z;
        let amp = w.w * deep * exp(-pow(spacing * k * 0.32, 2.0));
        let phase = k * dot(w.xy, near) - sqrt(9.81 * k) * g.camera.w;
        p += vec3f(-w.x * 0.75 * amp * sin(phase), amp * cos(phase), -w.y * 0.75 * amp * sin(phase));
        crest += amp * cos(phase);
    }
    return VOut(g.view_proj * vec4f(bend(p), 1.0), p, around, crest);
}

@fragment fn fs(i: VOut) -> @location(0) vec4f {
    // Waves use the wrapped position, everything large the true one.
    let place = g.camera.xz + i.flat_pos;
    let world = g.wrap.xy + i.flat_pos;
    let rim = max(abs(place.x - IRAN.x), abs(place.y - IRAN.y)) - IRAN_HALF;
    let away = smoothstep(4000.0, 9000.0, g.camera.y);
    if (rim > 0.0 && length(place) > 60000.0 && away > dither(i.clip.xy)) { discard; }
    let d = length(i.rel);
    let v = -i.rel / d;
    let t = g.camera.w;
    // Footprint of a pixel on the water; finer waves turn into roughness.
    let pixel = d * 1.15 * g.size.w;
    let along = pixel / max(v.y, 0.03);
    let depth_here = land(place).x;
    let deep = clamp(-depth_here / 14.0, 0.10, 1.0);
    let gust = 0.72 + 0.6 * textureSampleLevel(noise_map, tiled, (place + t * vec2f(6.0, 4.0)) / 1700.0, 0.0).g;

    // Bent and patchy wave trains hide the regular sum of sines from afar.
    let warp = (textureSampleLevel(noise_map, tiled, place / 1300.0, 0.0).gb - 0.5) * 150.0;
    let patches = textureSampleLevel(noise_map, tiled, place / 640.0 + vec2f(t * 0.002, 0.3), 0.0).rg;
    let calm = exp(-d / 5200.0);
    var slope = vec2f(0.0);
    var lost = 0.0;
    var bend = 0.0;
    var angle = 0.64;
    var length_ = 118.0;
    for (var k = 0; k < 26; k++) {
        // Waves far below the size of a pixel only roughen the surface.
        if (length_ < pixel * 1.2) { lost += 0.00042 * f32(26 - k) * gust; break; }
        // Directions spread around the wind; energy falls towards ripples.
        let spread = sin(f32(k) * 2.399963 + 0.7) * (0.35 + 0.9 * clamp(1.0 - length_ / 60.0, 0.0, 1.0));
        let dir = vec2f(cos(angle + spread), sin(angle + spread));
        let wave = 6.2831853 / length_;
        let steep = 0.031 * gust * mix(deep, 1.0, clamp(1.0 - length_ / 25.0, 0.0, 1.0)) * (0.75 + 0.5 * fract(f32(k) * 0.618))
            * mix(1.0, (0.25 + 0.75 * calm) * (0.4 + 1.2 * select(patches.x, patches.y, (k & 1) == 0)), clamp(length_ / 30.0, 0.0, 1.0));
        let foot = mix(pixel, along, abs(dot(dir, normalize(v.xz + vec2f(1e-5)))));
        let keep = exp(-pow(foot * wave * 0.42, 2.0));
        let phase = wave * dot(dir, world + warp) - sqrt(9.81 * wave + 0.00007 * wave * wave * wave) * t + f32(k) * 1.93;
        slope += dir * steep * cos(phase) * keep;
        bend += steep * sin(phase) * keep;
        lost += steep * steep * 0.5 * (1.0 - keep * keep);
        length_ *= 0.808;
    }
    // Capillary texture breaks up the regular wave trains near the camera.
    let r1 = textureSampleLevel(noise_map, tiled, world / 9.0 + t * vec2f(0.05, 0.03), 0.0);
    let r2 = textureSampleLevel(noise_map, tiled, world / 4.3 - t * vec2f(0.06, 0.045), 0.0);
    slope += (vec2f(r1.g, r1.b) + vec2f(r2.b, r2.g) - 1.0) * 0.16 * exp(-pixel * 9.0) * gust;
    // Fine capillary ripples and wind streaks, only where a pixel is small.
    let r3 = textureSampleLevel(noise_map, tiled, world / 1.7 + t * vec2f(0.11, -0.07), 0.0);
    let r4 = textureSampleLevel(noise_map, tiled, world / 0.9 - t * vec2f(0.08, 0.13), 0.0);
    slope += (vec2f(r3.b, r3.r) - 0.5) * 0.22 * exp(-pixel * 22.0) * gust + (vec2f(r4.g, r4.b) - 0.5) * 0.14 * exp(-pixel * 40.0);
    lost += 0.0012;
    let n = normalize(vec3f(-slope.x, 1.0, -slope.y));

    let nv = max(dot(n, v), 0.02);
    // Averaged Fresnel for a rough sea surface.
    let sigma2 = min(lost + 0.0007, 0.09);
    let sigma = sqrt(sigma2);
    let f = 0.02 + 0.98 * pow(1.0 - nv, 5.0 * exp(-2.69 * sigma)) / (1.0 + 22.7 * pow(sigma, 1.5));
    var r = reflect(-v, n);
    r.y = abs(r.y) + sigma * 0.35;
    r = normalize(r);
    var reflected = sky(r, clamp(sigma * 14.0, 0.0, 4.0));

    let lit = cloud_shadow(vec3f(place.x, 0.0, place.y)) * land(place).y;
    // Sun glint: Gaussian facet slopes around the mirror direction.
    let half_ = normalize(g.sun.xyz + v);
    let hs = -half_.xz / max(half_.y, 0.05) - slope * 1.0;
    let facets = exp(-dot(hs, hs) / (2.0 * sigma2)) / (2.0 * PI * sigma2 * pow(max(half_.y, 0.2), 4.0));
    let glint_f = 0.02 + 0.98 * pow(1.0 - max(dot(v, half_), 0.0), 5.0);
    // Sparkle: sharp sun glints from the capillary facets near the camera.
    let sparkle_n = textureSampleLevel(noise_map, tiled, world / 1.3 + t * vec2f(0.09, 0.05), 0.0);
    let sparkle = pow(smoothstep(0.62, 0.86, sparkle_n.r * 0.55 + sparkle_n.b * 0.45), 2.0) * exp(-pixel * 18.0);
    let mirror = pow(max(dot(r, g.sun.xyz), 0.0), 60.0);
    let glint = g.sun_color.rgb * lit * (facets * glint_f / (4.0 * max(v.y, 0.06)) * 0.5 + sparkle * mirror * 9.0);

    // Water body: deep navy, teal where light scatters back from the shallows.
    let bed = max(-depth_here, 0.0);
    let sun_in = g.sun_color.rgb * lit * max(g.sun.y, 0.0) + irradiance(vec3f(0.0, 1.0, 0.0));
    let absorb = vec3f(0.42, 0.075, 0.048);
    let path = bed * (1.0 + 1.0 / max(v.y, 0.25));
    let bottom = vec3f(0.34, 0.30, 0.21) * exp(-absorb * path);
    let volume = vec3f(0.0022, 0.0115, 0.0185) * (1.0 - exp(-path * 0.12)) + vec3f(0.004, 0.026, 0.024) * exp(-bed * 0.06) * (1.0 - exp(-path * 0.4));
    var body = sun_in * (bottom / PI + volume);
    // Light through the crests, seen against the sun.
    let back = pow(max(dot(-v, normalize(g.sun.xyz + vec3f(0.0, -0.35, 0.0))), 0.0), 3.0);
    body += g.sun_color.rgb * lit * vec3f(0.004, 0.030, 0.026) * (back * 1.6 + 0.35) * clamp(i.crest * 0.8 + 0.25, 0.0, 1.4) * exp(-d / 2500.0);

    var color = mix(body, reflected, f) + glint;

    // Foam: whitecaps on steep crests, and surf that runs up the beach.
    let lace = textureSampleLevel(noise_map, tiled, world / 17.0 + t * vec2f(0.012, 0.02), log2(max(pixel * 1024.0 / 17.0, 1.0)));
    let lace2 = textureSampleLevel(noise_map, tiled, world / 5.3 - t * 0.02, log2(max(pixel * 1024.0 / 5.3, 1.0)));
    let web = smoothstep(0.42, 0.70, lace.b * 0.6 + lace2.b * 0.55);
    let caps = smoothstep(0.115, 0.20, bend * 0.55 + i.crest * 0.05) * smoothstep(0.52, 0.74, lace.g + 0.12 * gust) * exp(-pixel * 0.8);
    // Way to the beach in metres: flat shallows must not turn into foam.
    var shore = 1e4;
    if (bed < 6.0) {
        let gx = land(place + vec2f(25.0, 0.0)).x - land(place - vec2f(25.0, 0.0)).x;
        let gy = land(place + vec2f(0.0, 25.0)).x - land(place - vec2f(0.0, 25.0)).x;
        shore = bed / max(length(vec2f(gx, gy)) / 50.0, 0.002);
    }
    let surf_phase = sin(shore * 0.16 - t * 0.85 + lace.r * 6.0);
    let surf = smoothstep(42.0, 4.0, shore) * (0.35 + 0.65 * smoothstep(-0.1, 0.8, surf_phase));
    let edge = smoothstep(9.0, 0.0, shore);
    // Lacy foam lines left behind the surf, drifting with the waves.
    let lace3 = textureSampleLevel(noise_map, tiled, world / 2.4 + t * vec2f(-0.01, 0.015), log2(max(pixel * 1024.0 / 2.4, 1.0)));
    let lace_foam = smoothstep(24.0, 3.0, shore) * smoothstep(0.55, 0.72, lace3.g * 0.6 + lace2.b * 0.5) * exp(-pixel * 3.0);
    let foam = clamp(caps * web * 1.4 + surf * web * 1.25 + edge * 0.85 + lace_foam * 0.55, 0.0, 1.0) * step(depth_here, 2.0);
    color = mix(color, (g.sun_color.rgb * lit * max(g.sun.y, 0.0) + irradiance(n)) * 0.72 / PI * 1.05, foam);
    color = overcast(color, place);
    return vec4f(aerial(color, i.rel), 1.0);
}
