struct VOut {
    @builtin(position) clip: vec4f, @location(0) rel: vec3f, @location(1) @interpolate(flat) normal: vec3f,
    @location(2) wall: vec3f, @location(3) @interpolate(flat) size: vec3f,
};
@vertex fn vs(@builtin(vertex_index) i: u32, v: IIn) -> VOut {
    let c = house_corner(i);
    let rel = house_place(v, c.xyz, g.cell, g.camera.y);
    let centre = house_place(v, vec3f(0.0, 0.0, 0.0), g.cell, g.camera.y);
    let normal = array<vec3f, 5>(vec3f(0.0, 0.0, 1.0), vec3f(0.0, 0.0, -1.0), vec3f(1.0, 0.0, 0.0), vec3f(-1.0, 0.0, 0.0), vec3f(0.0, 1.0, 0.0))[u32(c.w)];
    // Metres along the wall and above the ground, and the number of the face.
    let along = select(c.x * v.shape.x, c.z * v.shape.y, c.w > 1.5 && c.w < 3.5);
    let up = select((c.y - 1.0) * (v.place.w - v.place.z), c.z * v.shape.y, c.w > 3.5);
    return VOut(g.view_proj * vec4f(bend_rigid(centre, rel), 1.0), rel, normal, vec3f(along, up, c.w),
        vec3f(v.place.w - v.place.z - 9.0, v.shape.z, min(v.shape.x, v.shape.y)));
}

@fragment fn fs(i: VOut) -> @location(0) vec4f {
    let look = i.size.y;
    let tall = i.size.x;
    let pick = fract(look * 17.31);
    let paint = array<vec3f, 7>(vec3f(0.50, 0.42, 0.32), vec3f(0.42, 0.35, 0.27), vec3f(0.60, 0.57, 0.51), vec3f(0.35, 0.33, 0.30),
        vec3f(0.44, 0.31, 0.22), vec3f(0.55, 0.48, 0.38), vec3f(0.47, 0.45, 0.42))[u32(look * 6.99)] * vec3f(1.06, 0.96, 0.82) * (0.78 + 0.35 * pick);
    let d = length(i.rel);
    let pixel = d * 1.15 * g.size.w / max(abs(dot(normalize(i.rel), i.normal)), 0.12);
    var s: Surface;
    s.metal = 0.0;
    s.normal = i.normal;
    s.ao = 1.0;
    s.through = 0.0;
    if (i.wall.z > 3.5) {
        // Flat roofs with a parapet, stains, and tanks and coolers near by.
        let n = textureSampleLevel(noise_map, tiled, i.wall.xy / 21.0 + look * 7.0, 1.0);
        s.albedo = mix(vec3f(0.24, 0.225, 0.20), vec3f(0.40, 0.375, 0.33), pick) * (0.70 + 0.6 * n.g);
        let q = i.wall.xy / 5.5 + look * 31.0;
        let box = max(abs(fract(q.x) - 0.5), abs(fract(q.y) - 0.5));
        let unit = step(0.80, hash21(floor(q))) * (1.0 - smoothstep(0.16, 0.20, box)) * exp(-pixel * 0.9);
        s.albedo = mix(s.albedo, vec3f(0.55, 0.56, 0.57), unit);
        s.rough = 0.92;
    } else {
        let level = tall + i.wall.y;
        let glassy = select(0.0, 1.0, tall > 42.0 && pick > 0.52);
        let bay = mix(2.7 + 1.1 * fract(look * 5.3), 1.6, glassy);
        let floor_ = 3.3;
        let q = vec2f(i.wall.x / bay, level / floor_);
        let e = vec2f(pixel / bay, pixel / floor_) + 0.02;
        let edge = mix(vec2f(0.27, 0.27), vec2f(0.44, 0.40), glassy);
        let m = abs(fract(q) - vec2f(0.5, 0.52));
        let w = smoothstep(edge + e, edge - e, m);
        // From afar the pattern turns into its mean.
        let blur = clamp((pixel - 0.9) / 2.2, 0.0, 1.0);
        let mean = 4.0 * edge.x * edge.y;
        let pane = hash21(floor(q) + look * 91.0);
        // Some walls have no windows at all.
        let blind = select(1.0, 0.0, i.wall.z > 1.5 && pick < 0.35 && glassy < 0.5);
        let window = mix(w.x * w.y, mean, blur) * blind * step(0.0, level);
        let tint = mix(vec3f(0.028, 0.036, 0.045), vec3f(0.030, 0.052, 0.066), glassy) * (0.6 + 1.3 * mix(pane, 0.5, blur));
        // Slabs, balconies and stains.
        let slab = smoothstep(0.46 - e.y, 0.46 + e.y, m.y) * (1.0 - blur) * (1.0 - glassy);
        let stain = textureSampleLevel(noise_map, tiled, vec2f(i.wall.x / 34.0 + look * 3.0, level / 60.0), 1.0);
        let wall = paint * (0.80 + 0.42 * stain.g) * (1.0 + 0.22 * slab);
        let shop = smoothstep(3.6, 3.2, level) * 0.45;
        s.albedo = mix(wall * (1.0 - shop), tint, window);
        s.rough = mix(0.88, 0.16 + 0.35 * blur, window);
        s.ao = mix(0.55, 1.0, smoothstep(-1.0, 14.0, level));
    }
    let color = shade(s, i.rel, sun_shadow(i.rel, i.normal, i.clip.xy));
    return vec4f(aerial(color, i.rel), 1.0);
}
