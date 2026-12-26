struct VOut { @builtin(position) clip: vec4f, @location(0) rel: vec3f, @location(1) normal: vec3f };

@vertex fn vs(@location(0) pos: vec3f, @location(1) normal: vec3f, @location(4) offset: vec4f) -> VOut {
    let rel = pos + offset.xyz;
    return VOut(g.view_proj * vec4f(rel, 1.0), rel, normal);
}

fn tex(p: vec2f, scale: f32) -> vec4f { return textureSample(noise_map, tiled, p / scale); }

@fragment fn fs(i: VOut) -> @location(0) vec4f {
    let world = i.rel + g.camera.xyz;
    let d = length(i.rel);
    let p = world.xz;
    var n = normalize(i.normal);
    let broad = tex(p, 2300.0);
    let mid = tex(p, 260.0);
    let near = tex(p, 23.0);
    let fine = tex(p, 3.1);
    let detail = mix(mix(0.5, mid.b, 0.8), near.g, exp(-d / 520.0));
    let grain = mix(0.5, fine.b, exp(-d / 130.0));
    // Micro scales: clumps of grass, pebbles and soil crumbs, faded by the
    // pixel footprint so they never shimmer at a distance.
    let pixel = d * 1.2 * g.size.w;
    let micro = tex(p, 0.85);
    let crumb = tex(p + vec2f(31.0, 17.0), 2.6);
    let km = exp(-pixel * 2.2);
    let kc = exp(-pixel * 0.7);
    let slope = 1.0 - n.y;
    let h = world.y + (mid.r - 0.5) * 26.0;

    let meadow = mix(vec3f(0.105, 0.125, 0.045), vec3f(0.20, 0.18, 0.085), smoothstep(0.35, 0.68, broad.g));
    let forest = vec3f(0.040, 0.060, 0.024);
    var ground = mix(meadow, forest, smoothstep(0.46, 0.56, broad.r) * smoothstep(1500.0, 900.0, h));
    ground *= 0.62 + 0.45 * detail + 0.42 * grain;
    // Grass: tufts and dry straw patches, plus fine blade grain up close.
    let tuft = smoothstep(0.38, 0.66, crumb.g);
    let straw = smoothstep(0.55, 0.75, mid.r) * smoothstep(0.3, 0.6, near.b);
    ground = mix(ground, ground * vec3f(1.35, 1.18, 0.72), straw * 0.55 * kc);
    ground *= 1.0 + (tuft - 0.5) * 0.70 * kc + (micro.b - 0.5) * 0.85 * km;
    ground = mix(ground, ground * vec3f(0.78, 1.05, 0.70), (crumb.r - 0.5) * 0.5 * kc + 0.0);
    // Bare dirt and worn tracks where the grass thins.
    let bare = smoothstep(0.60, 0.74, near.r * 0.6 + crumb.b * 0.4) * (1.0 - smoothstep(0.16, 0.34, slope));
    let dirt = vec3f(0.27, 0.21, 0.135) * (0.65 + 0.4 * grain + 0.35 * crumb.g * kc + 0.25 * micro.r * km);
    ground = mix(ground, dirt, bare * 0.85);
    let layers = tex(vec2f(dot(p, vec2f(0.6, 0.8)), world.y * 2.2), 190.0);
    var stone = mix(vec3f(0.17, 0.155, 0.135), vec3f(0.29, 0.27, 0.24), layers.g) * (0.55 + 0.6 * detail + 0.35 * grain);
    // Triplanar cliff detail: strata bands and cracks projected from the side
    // that faces the slope, so steep faces never stretch the top-down noise.
    let an = abs(n);
    let side_uv = select(vec2f(p.x, world.y), vec2f(p.y, world.y), an.x > an.z);
    let cliff = tex(side_uv, 38.0);
    let cliff_fine = tex(side_uv * vec2f(1.0, 0.35) + vec2f(5.0, 0.0), 6.5);
    let strata = 0.5 + 0.5 * sin(world.y * 0.55 + cliff.r * 7.0 + cliff_fine.g * 2.0);
    let crack = smoothstep(0.46, 0.50, abs(cliff_fine.b - 0.5) + 0.0) ;
    let steep = smoothstep(0.18, 0.40, slope);
    // Strata fade with distance: their bands would otherwise alias into stripes.
    let ks = exp(-d / 1400.0);
    stone *= (1.0 + (0.62 * strata - 0.32) * ks) * (0.74 + 0.48 * cliff.g) * mix(1.0, 0.62 + 0.55 * crack, kc);
    stone = mix(stone, stone * vec3f(1.12, 0.98, 0.82), smoothstep(0.55, 0.8, strata) * 0.6);
    stone *= 1.0 + (micro.g - 0.5) * 0.35 * km;
    stone = mix(stone, stone * vec3f(0.85, 1.0, 0.72), smoothstep(0.55, 0.75, cliff.b) * 0.35 * (1.0 - steep));
    let scree = vec3f(0.25, 0.225, 0.19) * (0.6 + 0.6 * detail);
    ground = mix(ground, scree, smoothstep(1050.0, 1500.0, h) * 0.85);
    var albedo = mix(ground, stone, smoothstep(0.16, 0.34, slope + (detail - 0.5) * 0.16));
    let snow = smoothstep(1580.0, 1820.0, h) * (1.0 - smoothstep(0.30, 0.52, slope));
    albedo = mix(albedo, vec3f(0.78, 0.81, 0.85), snow);
    // Beach: dry sand, then wet sand by the water line.
    let shore = world.y + (mid.g - 0.5) * 3.0;
    let sand = smoothstep(7.5, 3.0, shore) * (1.0 - smoothstep(0.12, 0.3, slope));
    let wet = smoothstep(1.7, 0.5, world.y);
    albedo = mix(albedo, vec3f(0.42, 0.355, 0.245) * (0.78 + 0.3 * grain) * mix(1.0, 0.45, wet), sand);
    // Mown grass on the airfield.
    let field = max(abs(p.x - 1760.0) - 400.0, abs(p.y - 18725.0) - 1875.0);
    let lawn = smoothstep(120.0, -30.0, field + (near.r - 0.5) * 60.0);
    let stripes = 0.94 + 0.12 * step(0.5, fract(p.x / 24.0));
    let grass = mix(vec3f(0.100, 0.130, 0.040), vec3f(0.185, 0.175, 0.075), smoothstep(0.38, 0.66, mid.g)) * (0.5 + 0.55 * near.g + 0.6 * fine.b) * stripes;
    albedo = mix(albedo, grass, lawn);

    // Relief from the same noise, in world space.
    let e = 1.2 / 1024.0;
    let k1 = exp(-d / 520.0) * (1.0 - 0.6 * snow);
    let q1 = p / 47.0;
    let q2 = p / 3.1;
    let s1 = vec2f(textureSample(noise_map, tiled, q1 + vec2f(e * 6.0, 0.0)).g - textureSample(noise_map, tiled, q1 - vec2f(e * 6.0, 0.0)).g,
                   textureSample(noise_map, tiled, q1 + vec2f(0.0, e * 6.0)).g - textureSample(noise_map, tiled, q1 - vec2f(0.0, e * 6.0)).g);
    let s2 = vec2f(textureSample(noise_map, tiled, q2 + vec2f(e * 3.0, 0.0)).b - textureSample(noise_map, tiled, q2 - vec2f(e * 3.0, 0.0)).b,
                   textureSample(noise_map, tiled, q2 + vec2f(0.0, e * 3.0)).b - textureSample(noise_map, tiled, q2 - vec2f(0.0, e * 3.0)).b);
    // Gullies and ledges that still show from the air.
    let q3 = p / 830.0 + (broad.rg - 0.5) * 0.35;
    let s3 = vec2f(textureSample(noise_map, tiled, q3 + vec2f(e * 4.0, 0.0)).g - textureSample(noise_map, tiled, q3 - vec2f(e * 4.0, 0.0)).g,
                   textureSample(noise_map, tiled, q3 + vec2f(0.0, e * 4.0)).g - textureSample(noise_map, tiled, q3 - vec2f(0.0, e * 4.0)).g);
    let rocky = mix(1.0, 3.2, smoothstep(0.14, 0.34, slope)) * mix(1.0, 0.25, lawn);
    // Crumbs, pebbles and grass clumps close to the camera.
    let q4 = p / 2.6;
    let s4 = vec2f(textureSample(noise_map, tiled, q4 + vec2f(e * 3.0, 0.0)).g - textureSample(noise_map, tiled, q4 - vec2f(e * 3.0, 0.0)).g,
                   textureSample(noise_map, tiled, q4 + vec2f(0.0, e * 3.0)).g - textureSample(noise_map, tiled, q4 - vec2f(0.0, e * 3.0)).g);
    let q5 = side_uv / 6.5;
    let s5 = vec2f(textureSample(noise_map, tiled, q5 + vec2f(e * 3.0, 0.0)).b - textureSample(noise_map, tiled, q5 - vec2f(e * 3.0, 0.0)).b,
                   textureSample(noise_map, tiled, q5 + vec2f(0.0, e * 3.0)).b - textureSample(noise_map, tiled, q5 - vec2f(0.0, e * 3.0)).b);
    let cliff_bump = select(vec3f(s5.x, 0.6 * s5.y, 0.0), vec3f(0.0, 0.6 * s5.y, s5.x), an.x > an.z) * steep * kc * 2.2;
    let bump = (s1 * 2.6 * rocky * k1 + s2 * 1.1 * exp(-d / 110.0)) + s3 * 1.5 * (rocky - 0.6) * (1.0 - 0.5 * snow) * (1.0 - lawn)
        + s4 * 1.6 * kc * (1.0 - 0.5 * snow);
    n = normalize(n - vec3f(bump.x, 0.0, bump.y) - cliff_bump);

    var s: Surface;
    s.albedo = albedo;
    s.metal = 0.0;
    s.rough = mix(mix(0.93, 0.6, snow), 0.35, wet * sand);
    s.normal = n;
    s.ao = (0.62 + 0.38 * detail) * (0.75 + 0.25 * grain) * (0.86 + 0.14 * crumb.g * kc) * mix(1.0, 0.80 + 0.25 * crack, steep);
    s.through = 0.0;
    var color = shade(s, i.rel, sun_shadow(i.rel, normalize(i.normal), i.clip.xy));
    // Below the surface, light fades with the depth of the water.
    if (world.y < 0.0) { color *= exp(world.y * vec3f(0.55, 0.16, 0.11) * 1.6); }
    return vec4f(aerial(color, i.rel), 1.0);
}
