struct VOut { @builtin(position) clip: vec4f, @location(0) uv: vec2f };
@vertex fn vs(@builtin(vertex_index) i: u32) -> VOut {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return VOut(vec4f(uv * 2.0 - 1.0, 0.0, 1.0), vec2f(uv.x, 1.0 - uv.y));
}
@fragment fn fs(i: VOut) -> @location(0) vec4f {
    let p = g.inv_view_proj * vec4f(i.uv.x * 2.0 - 1.0, 1.0 - i.uv.y * 2.0, 1.0, 1.0);
    let dir = normalize(p.xyz / p.w);
    var color = sky(dir, 0.0);
    let c = dot(dir, g.sun.xyz);
    let disc = smoothstep(0.999982, 0.999992, c);
    color += g.sun_color.rgb * (disc * 900.0 + 0.55 * pow(max(c, 0.0), 2600.0) + 0.05 * pow(max(c, 0.0), 220.0));
    // Thin high cirrus.
    if (dir.y > 0.02) {
        let q = dir.xz / (dir.y + 0.09);
        let a = textureSampleLevel(noise_map, tiled, q * vec2f(0.055, 0.021) + g.camera.w * 0.0002, 0.0).g;
        let b = textureSampleLevel(noise_map, tiled, q * vec2f(0.21, 0.052) + a * 0.11, 0.0).b;
        let veil = smoothstep(0.50, 0.95, a * 0.72 + b * 0.42) * smoothstep(0.02, 0.22, dir.y) * 0.5;
        color = mix(color, g.sun_color.rgb * (0.085 + 0.22 * pow(max(c, 0.0), 5.0)) + irradiance(vec3f(0.0, 1.0, 0.0)) * 0.12, veil);
    }
    return vec4f(color, 1.0);
}
