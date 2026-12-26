struct VOut { @builtin(position) clip: vec4f, @location(0) uv: vec2f };
@vertex fn vs(@builtin(vertex_index) i: u32) -> VOut {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return VOut(vec4f(uv * 2.0 - 1.0, 0.0, 1.0), vec2f(uv.x, 1.0 - uv.y));
}

// The Earth beyond the edge of the map.
fn globe(dir: vec3f) -> vec4f {
    let h = max(g.camera.y, 1.0);
    let b = dir.y * (EARTH + h);
    let c = h * (2.0 * EARTH + h);
    let q = b * b - c;
    if (dir.y >= 0.0 || q < 0.0) { return vec4f(0.0); }
    let t = c / (-b + sqrt(q));
    let p = dir * t;
    let out = length(p.xz);
    let s = atan2(out, EARTH + h + p.y) * (EARTH + h);
    let flat_ = p.xz / max(out, 1.0) * s;
    let world = g.camera.xz + flat_;
    var color = planet(world);
    // The sea mirrors the sun and, near the horizon, the sky.
    color = overcast(color, world);
    // Air is thicker where the view grazes the globe.
    let slant = clamp(1.0 / max(sqrt(q) / (EARTH + h) * 3.0, 0.06), 1.0, 5.0);
    let rel = vec3f(flat_.x, -h, flat_.y);
    let hazy = aerial(color, rel);
    return vec4f(mix(color, hazy, clamp(0.6 + 0.4 * slant, 0.0, 1.6)), 1.0);
}

// One star in some cells of a grid through which the view passes.
fn stars(dir: vec3f) -> vec3f {
    let p = dir * 170.0;
    let cell = floor(p);
    let a = hash21(cell.xy + cell.z * 37.7);
    if (a < 0.90) { return vec3f(0.0); }
    let spot = vec3f(hash21(cell.yz + 3.1), hash21(cell.zx + 7.7), hash21(cell.xy + cell.z * 11.3 + 5.0)) * 0.6 + 0.2;
    let gap = length(cross(p - cell - spot + (cell + spot), normalize(cell + spot)));
    let size = 0.0009 * 170.0 * max(1080.0 * g.size.w, 0.6);
    let bright = pow(hash21(cell.yx + 1.7), 6.0) * 5.0 + 0.35;
    let tint = mix(vec3f(1.0, 0.82, 0.62), vec3f(0.70, 0.84, 1.15), hash21(cell.xz + 9.0));
    return tint * bright * smoothstep(size, size * 0.3, gap);
}

@fragment fn fs(i: VOut) -> @location(0) vec4f {
    let p = g.inv_view_proj * vec4f(i.uv.x * 2.0 - 1.0, 1.0 - i.uv.y * 2.0, 1.0, 1.0);
    let dir = normalize(p.xyz / p.w);
    let ground = globe(dir);
    if (ground.a > 0.0) { return vec4f(ground.rgb, 1.0); }
    var color = sky(dir, 0.0) + stars(dir) * g.space.x * (1.0 - exp(-max(asin(clamp(dir.y, -1.0, 1.0)) + g.space.y, 0.0) * 25.0));
    let c = dot(dir, g.sun.xyz);
    let disc = smoothstep(0.999982, 0.999992, c);
    color += g.sun_color.rgb * (disc * 900.0 + 0.55 * pow(max(c, 0.0), 2600.0) + 0.05 * pow(max(c, 0.0), 220.0));
    // Thin high cirrus.
    if (dir.y > 0.02 && g.space.x < 1.0) {
        let q = dir.xz / (dir.y + 0.09);
        let a = textureSampleLevel(noise_map, tiled, q * vec2f(0.055, 0.021) + g.camera.w * 0.0002, 0.0).g;
        let b = textureSampleLevel(noise_map, tiled, q * vec2f(0.21, 0.052) + a * 0.11, 0.0).b;
        let veil = smoothstep(0.50, 0.95, a * 0.72 + b * 0.42) * smoothstep(0.02, 0.22, dir.y) * 0.5 * (1.0 - g.space.x);
        color = mix(color, g.sun_color.rgb * (0.085 + 0.22 * pow(max(c, 0.0), 5.0)) + irradiance(vec3f(0.0, 1.0, 0.0)) * 0.12, veil);
    }
    return vec4f(color, 1.0);
}
