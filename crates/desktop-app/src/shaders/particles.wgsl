// Billboards for smoke, fire, sparks, vapour and spray; premultiplied output.
@group(1) @binding(0) var scene_depth: texture_depth_multisampled_2d;

struct IIn {
    @location(4) place: vec4f,   // relative position, size
    @location(5) stretch: vec4f, // axis scaled by length, rotation
    @location(6) color: vec4f,
    @location(7) look: vec4f,    // kind, seed, age 0..1, heat
};
struct VOut {
    @builtin(position) clip: vec4f, @location(0) uv: vec2f, @location(1) rel: vec3f,
    @location(2) @interpolate(flat) color: vec4f, @location(3) @interpolate(flat) look: vec4f, @location(4) @interpolate(flat) size: f32,
    @location(5) right: vec3f, @location(6) up: vec3f,
};

@vertex fn vs(@builtin(vertex_index) i: u32, v: IIn) -> VOut {
    var corners = array<vec2f, 6>(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0));
    let c = corners[i];
    let to = normalize(v.place.xyz);
    var right = normalize(cross(to, vec3f(0.0, 1.0, 0.001)));
    var up = cross(right, to);
    let extent = length(v.stretch.xyz);
    var rel: vec3f;
    if (extent > 0.001) {
        // Streak: keep the long axis and turn the short one to the camera.
        let axis = v.stretch.xyz / extent;
        let side = normalize(cross(axis, to) + vec3f(1e-5));
        rel = v.place.xyz + side * c.x * v.place.w + axis * c.y * (extent + v.place.w);
        right = side; up = axis;
    } else {
        let a = v.stretch.w;
        let q = vec2f(c.x * cos(a) - c.y * sin(a), c.x * sin(a) + c.y * cos(a));
        rel = v.place.xyz + (right * q.x + up * q.y) * v.place.w;
        let r2 = right * cos(a) + up * sin(a);
        up = up * cos(a) - right * sin(a);
        right = r2;
    }
    return VOut(g.view_proj * vec4f(bend_rigid(v.place.xyz, rel), 1.0), c, rel, v.color, v.look, v.place.w, right, up);
}

@fragment fn fs(i: VOut) -> @location(0) vec4f {
    let z = textureLoad(scene_depth, vec2i(i.clip.xy), 0);
    let mine = g.lens.w / i.clip.z;
    let soft = select(clamp((g.lens.w / z - mine) / max(i.size * 0.6, 0.15), 0.0, 1.0), 1.0, z <= 0.0);
    if (soft <= 0.0) { discard; }
    let near = smoothstep(0.4, 2.5, mine);
    let r2 = dot(i.uv, i.uv);
    let kind = i32(i.look.x);
    if (kind == 1) {
        // Sparks and tracers: hot core, coloured edge.
        let across = exp(-i.uv.x * i.uv.x * 7.0) * smoothstep(1.0, 0.55, abs(i.uv.y));
        return vec4f(i.color.rgb * across * i.color.a * near, 0.0);
    }
    if (kind == 2) {
        let glow = pow(max(1.0 - sqrt(r2), 0.0), 2.4);
        return vec4f(i.color.rgb * glow * i.color.a * soft * near, 0.0);
    }
    if (r2 > 1.0) { discard; }
    // Volume look from two layers of noise that open up with age.
    let q = i.uv * 0.23 + i.look.y * vec2f(7.13, 3.71);
    let n1 = textureSampleLevel(noise_map, tiled, q + vec2f(0.0, i.look.z * 0.10), 0.0);
    let n2 = textureSampleLevel(noise_map, tiled, q * 2.7 - vec2f(i.look.z * 0.12, 0.0), 0.0);
    let puff = n1.r * 0.62 + n2.b * 0.55;
    // A third, fine layer gives billows their cauliflower edge.
    let n3 = textureSampleLevel(noise_map, tiled, q * 6.1 + vec2f(i.look.z * 0.16, i.look.y), 0.0);
    let crisp = puff + (n3.g - 0.5) * 0.34;
    var density = smoothstep(0.0, 0.42, (1.0 - r2) * 1.30 - (1.08 - crisp) * mix(0.62, 1.22, i.look.z));
    if (kind == 4) { density = (1.0 - r2) * (1.0 - r2) * (0.55 + 0.6 * n1.g); }
    let alpha = clamp(density * i.color.a, 0.0, 1.0) * soft * near;
    let bulge = sqrt(max(1.0 - r2, 0.0));
    let toward = -normalize(i.rel);
    let n = normalize(i.right * (i.uv.x + (n2.g - 0.5) * 1.5 + (n3.b - 0.5) * 0.9) + i.up * (i.uv.y + (n1.b - 0.5) * 1.5 + (n3.r - 0.5) * 0.9) + toward * (bulge + 0.25));
    let lit = cloud_shadow(i.rel + g.camera.xyz);
    let wrap = clamp(dot(n, g.sun.xyz) * 0.62 + 0.38, 0.0, 1.0);
    let forward = pow(max(dot(-toward, g.sun.xyz), 0.0), 6.0) * (1.0 - density) * 1.4;
    // Folds between the billows lie in shade, and light bleeds through rims.
    let fold = mix(0.42, 1.12, smoothstep(0.30, 0.95, crisp)) * mix(0.72, 1.0, n.y * 0.5 + 0.5);
    var color = i.color.rgb * (g.sun_color.rgb * lit * (wrap * fold + forward) / PI + irradiance(n) * 0.95 * fold);
    if (i.look.w > 0.0) {
        // Fireball: black-body colours where it is densest.
        // Dark cracks open first; the glow then retreats into the folds.
        let crack = smoothstep(0.40, 0.92, crisp + 0.16 * bulge - i.look.z * 0.50);
        let heat = clamp(i.look.w * (0.08 + 1.20 * crack) * (0.45 + 0.70 * bulge) - i.look.z * 0.22, 0.0, 1.6);
        color += vec3f(9.5, 2.6, 0.32) * pow(heat, 2.5) + vec3f(6.0, 0.85, 0.05) * pow(heat, 1.15) * 0.45 + vec3f(9.0, 8.0, 5.6) * pow(max(heat - 0.75, 0.0), 2.0);
    }
    let t = exp(-haze(i.rel));
    color = color * t + sky(normalize(vec3f(i.rel.x, max(i.rel.y, 0.0) + 0.5, i.rel.z)), 2.0) * (1.0 - t);
    return vec4f(color * alpha, alpha);
}
