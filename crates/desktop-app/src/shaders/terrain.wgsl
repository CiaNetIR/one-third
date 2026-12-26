struct VOut { @builtin(position) clip: vec4f, @location(0) rel: vec3f, @location(1) normal: vec3f };

@vertex fn vs(@builtin(vertex_index) index: u32, @location(0) height: f32, @location(1) normal: vec4f, @location(4) offset: vec4f) -> VOut {
    // 49 by 49 vertices, then four skirts: north, south, west and east.
    let edge = index - 2401u;
    let k = f32(edge / 4u);
    let skirt = array<vec2f, 4>(vec2f(k, 0.0), vec2f(k, 48.0), vec2f(0.0, k), vec2f(48.0, k))[edge % 4u];
    let at = select(skirt, vec2f(f32(index % 49u), f32(index / 49u)), index < 2401u);
    let rel = vec3f(at.x * offset.w, height, at.y * offset.w) + offset.xyz;
    return VOut(g.view_proj * vec4f(bend(rel), 1.0), rel, normal.xyz);
}

// Centres and half sizes of the cities, as in iran.rs.
const CITY_COUNT = 11;
const CITY = array<vec4f, 11>(
    vec4f(-30700.0, -267700.0, 7400.0, 4600.0), vec4f(-42600.0, -270600.0, 2700.0, 1900.0),
    vec4f(-41310.0, -241500.0, 2000.0, 1900.0), vec4f(-27600.0, -203400.0, 2500.0, 2300.0),
    vec4f(-14600.0, -156200.0, 2500.0, 2000.0), vec4f(88000.0, -286200.0, 2800.0, 2300.0),
    vec4f(-106000.0, -312600.0, 2600.0, 1900.0), vec4f(45300.0, -119400.0, 2100.0, 1300.0),
    vec4f(-38500.0, -145600.0, 1500.0, 1500.0), vec4f(-29350.0, -170450.0, 1100.0, 1000.0),
    vec4f(-44950.0, -172700.0, 1200.0, 1000.0));

// Noise at a scale in metres. The size of the pixel comes along, because
// most of these reads are inside a branch.
struct Span { x: vec2f, y: vec2f };
fn tex(p: vec2f, scale: f32, s: Span) -> vec4f {
    let k = 1.0 / whole(scale);
    return textureSampleGrad(noise_map, soft, p * k, s.x * k, s.y * k);
}
// Slopes of the same noise.
fn relief(p: vec2f, k: f32, s: Span) -> vec4f {
    return (textureSampleGrad(slope_map, soft, p * k, s.x * k, s.y * k) - 0.5) * 2.0;
}

fn city_weight(world: vec2f) -> f32 {
    var most = 0.0;
    for (var k = 0; k < CITY_COUNT; k++) {
        let q = (world - CITY[k].xy) / CITY[k].zw;
        most = max(most, smoothstep(0.0, 1.0, (1.32 - length(q)) / 0.32));
    }
    return most;
}

// Streets, pavements and yards of a city.
fn streets(world: vec2f, pixel: f32, grain: f32) -> vec3f {
    let line = round(world / 100.0);
    let half_ = select(vec2f(7.0), vec2f(16.0), abs(line - round(line / 5.0) * 5.0) < vec2f(0.5));
    let off = abs(world - line * 100.0);
    let into = off - half_;
    let road = min(into.x, into.y);
    let soft = max(pixel * 0.7, 0.12);
    let lot = floor(world / vec2f(23.0, 31.0));
    let tone = hash21(lot);
    var yard = mix(vec3f(0.20, 0.175, 0.14), vec3f(0.34, 0.31, 0.27), tone);
    yard = mix(yard, vec3f(0.075, 0.10, 0.04), step(0.80, tone));
    yard = mix(yard, vec3f(0.245, 0.225, 0.185), clamp((pixel - 9.0) / 22.0, 0.0, 1.0));
    let asphalt = vec3f(0.068, 0.068, 0.070) * (0.8 + 0.4 * grain);
    let kerb = vec3f(0.27, 0.26, 0.245);
    var c = mix(asphalt, kerb, smoothstep(-2.6 - soft, -2.6 + soft, road));
    c = mix(c, yard, smoothstep(-soft, soft, road));
    // Lane markings, where they are large enough to see.
    let axis = select(world.yx, world.xy, into.x < into.y);
    let across = abs(axis.x - round(axis.x / 100.0) * 100.0);
    let wide = select(half_.y, half_.x, into.x < into.y) > 10.0;
    let lane = select(across, abs(across - 6.5), wide);
    let dash = step(0.5, fract(axis.y / 9.0));
    let single = max(into.x, into.y) > 1.0;
    let mark = smoothstep(0.13 + soft * 0.4, 0.10, lane) * dash * exp(-pixel * 2.5);
    c = mix(c, vec3f(0.62), select(0.0, mark, road < -3.0 && single));
    return mix(c, vec3f(0.205, 0.19, 0.16), clamp((pixel - 20.0) / 50.0, 0.0, 1.0));
}

@fragment fn fs(i: VOut) -> @location(0) vec4f {
    let world = i.rel + g.camera.xyz;
    let d = length(i.rel);
    let p = i.rel.xz + g.wrap.xy;
    let green = country(world.xz).b;
    let lush = smoothstep(0.22, 0.72, green);
    let iran = select(0.0, 1.0, world.z < -45000.0);
    var n = normalize(i.normal);
    let span = Span(dpdx(i.rel.xz), dpdy(i.rel.xz));
    let rise = vec2f(dpdx(i.rel.y), dpdy(i.rel.y));
    let broad = textureSampleGrad(noise_map, soft, world.xz / 2300.0, span.x / 2300.0, span.y / 2300.0);
    let mid = tex(p, 260.0, span);
    let vast = textureSampleLevel(noise_map, soft, world.xz / 31000.0, 0.0);
    let near = tex(p, 23.0, span);
    // Far away the small scales average out, so they are not read at all.
    var fine = vec4f(0.5);
    if (d < 650.0) { fine = tex(p, 3.1, span); }
    let detail = mix(mix(0.5, mid.b, 0.8), near.g, exp(-d / 520.0));
    let grain = mix(0.5, fine.b, exp(-d / 130.0));
    // Micro scales: clumps of grass, pebbles and soil crumbs, faded by the
    // pixel footprint so they never shimmer at a distance.
    let pixel = d * 1.2 * g.size.w;
    let km = exp(-pixel * 2.2);
    let kc = exp(-pixel * 0.7);
    var micro = vec4f(0.5);
    var crumb = vec4f(0.5);
    if (km > 0.02) { micro = mix(micro, tex(p, 0.85, span), smoothstep(0.02, 0.08, km)); }
    if (kc > 0.05) { crumb = mix(crumb, tex(p + vec2f(31.0, 17.0), 2.6, span), smoothstep(0.05, 0.15, kc)); }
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
    // Dry land: gravel plains, salt pans and rust-coloured hills.
    var arid = mix(vec3f(0.255, 0.195, 0.130), vec3f(0.355, 0.285, 0.195), smoothstep(0.30, 0.70, broad.g * 0.55 + vast.r * 0.45));
    arid = mix(arid, vec3f(0.300, 0.185, 0.115), smoothstep(0.52, 0.72, vast.g) * 0.55);
    arid = mix(arid, vec3f(0.52, 0.48, 0.41), smoothstep(0.62, 0.74, vast.b) * (1.0 - smoothstep(0.01, 0.05, slope)) * 0.5);
    arid *= 0.66 + 0.36 * detail + 0.30 * grain + (crumb.g - 0.5) * 0.30 * kc + (micro.b - 0.5) * 0.35 * km;
    // Fields and steppe along the wadis.
    arid = mix(arid, vec3f(0.150, 0.140, 0.062) * (0.7 + 0.6 * detail), smoothstep(0.55, 0.70, mid.g * 0.5 + broad.b * 0.5 + green * 0.35) * 0.55 * (1.0 - smoothstep(0.05, 0.2, slope)));
    ground = mix(arid, ground, lush);
    // Bare dirt and worn tracks where the grass thins.
    let bare = smoothstep(0.60, 0.74, near.r * 0.6 + crumb.b * 0.4) * (1.0 - smoothstep(0.16, 0.34, slope));
    let dirt = vec3f(0.27, 0.21, 0.135) * (0.65 + 0.4 * grain + 0.35 * crumb.g * kc + 0.25 * micro.r * km);
    ground = mix(ground, dirt, bare * 0.85);
    // Cliffs are read only where the ground is steep enough to show them.
    let an = abs(n);
    let facing = an.x > an.z;
    let side_uv = select(vec2f(p.x, world.y), vec2f(p.y, world.y), facing);
    let side = Span(vec2f(select(span.x.x, span.x.y, facing), rise.x), vec2f(select(span.y.x, span.y.y, facing), rise.y));
    let rocks = slope + (detail - 0.5) * 0.16 > 0.158 || slope > 0.158;
    var layers = vec4f(0.5); var cliff = vec4f(0.5); var cliff_fine = vec4f(0.5);
    if (rocks) {
        let turned = vec2f(0.6, 0.8);
        layers = textureSampleGrad(noise_map, soft, vec2f(dot(world.xz, turned), world.y * 2.2) / 190.0,
            vec2f(dot(span.x, turned), rise.x * 2.2) / 190.0, vec2f(dot(span.y, turned), rise.y * 2.2) / 190.0);
        cliff = tex(side_uv, 38.0, side);
        let flat_ = vec2f(1.0, 0.35);
        cliff_fine = tex(side_uv * flat_ + vec2f(5.0, 0.0), 6.5, Span(side.x * flat_, side.y * flat_));
    }
    var stone = mix(vec3f(0.17, 0.155, 0.135), vec3f(0.29, 0.27, 0.24), layers.g) * (0.55 + 0.6 * detail + 0.35 * grain);
    let strata = 0.5 + 0.5 * sin(world.y * 0.55 + cliff.r * 7.0 + cliff_fine.g * 2.0);
    let crack = smoothstep(0.46, 0.50, abs(cliff_fine.b - 0.5) + 0.0) ;
    let steep = smoothstep(0.18, 0.40, slope);
    // Strata fade with distance: their bands would otherwise alias into stripes.
    let ks = exp(-d / 1400.0);
    stone *= (1.0 + (0.62 * strata - 0.32) * ks) * (0.74 + 0.48 * cliff.g) * mix(1.0, 0.62 + 0.55 * crack, kc);
    stone = mix(stone, stone * vec3f(1.12, 0.98, 0.82), smoothstep(0.55, 0.8, strata) * 0.6);
    stone *= 1.0 + (micro.g - 0.5) * 0.35 * km;
    stone = mix(stone, stone * vec3f(0.85, 1.0, 0.72), smoothstep(0.55, 0.75, cliff.b) * 0.35 * (1.0 - steep));
    stone *= mix(vec3f(1.0), vec3f(1.30, 1.06, 0.84), iran * (1.0 - 0.7 * lush));
    let scree = vec3f(0.25, 0.225, 0.19) * (0.6 + 0.6 * detail);
    ground = mix(ground, scree, smoothstep(1050.0, 1500.0, h) * 0.85);
    var albedo = mix(ground, stone, smoothstep(0.16, 0.34, slope + (detail - 0.5) * 0.16));
    let snow = smoothstep(1580.0 + 520.0 * iran, 1820.0 + 640.0 * iran, h) * (1.0 - smoothstep(0.30, 0.52, slope));
    albedo = mix(albedo, vec3f(0.78, 0.81, 0.85), snow);
    // Beach: dry sand, then wet sand by the water line.
    let shore = world.y + (mid.g - 0.5) * 3.0;
    let sand = smoothstep(7.5, 3.0, shore) * (1.0 - smoothstep(0.12, 0.3, slope));
    let wet = smoothstep(1.7, 0.5, world.y);
    albedo = mix(albedo, vec3f(0.42, 0.355, 0.245) * (0.78 + 0.3 * grain) * mix(1.0, 0.45, wet), sand);
    // Mown grass on the airfield.
    let from_field = i.rel.xz - g.field.xy;
    let along = from_field.x * g.field.z - from_field.y * g.field.w;
    let across = from_field.x * g.field.w + from_field.y * g.field.z;
    let field = max(abs(across - 160.0) - 400.0, abs(along + 25.0) - 1875.0);
    let lawn = smoothstep(120.0, -30.0, field + (near.r - 0.5) * 60.0);
    let stripes = 0.94 + 0.12 * step(0.5, fract(across / 24.0));
    let grass = mix(vec3f(0.100, 0.130, 0.040), vec3f(0.185, 0.175, 0.075), smoothstep(0.38, 0.66, mid.g)) * (0.5 + 0.55 * near.g + 0.6 * fine.b) * stripes;
    let town = city_weight(world.xz);
    let paved = smoothstep(0.42, 0.72, town + (mid.b - 0.5) * 0.12) * (1.0 - smoothstep(0.10, 0.25, slope)) * smoothstep(0.5, 2.0, world.y);
    if (paved > 0.0) { albedo = mix(albedo, streets(world.xz, pixel, grain), paved); }
    albedo = mix(albedo, mix(arid, grass, 0.35 + 0.65 * lush), lawn);

    // Relief from the same noise, in world space.
    let k1 = exp(-d / 520.0) * (1.0 - 0.6 * snow);
    let k2 = exp(-d / 110.0);
    var s1 = vec2f(0.0); var s2 = vec2f(0.0); var s4 = vec2f(0.0);
    if (d < 2100.0) { s1 = relief(p, 1.0 / whole(47.0), span).xy * 1.7; }
    if (d < 420.0) { s2 = relief(p, 1.0 / whole(3.1), span).zw * 0.9; }
    // Gullies and ledges that still show from the air.
    let s3 = relief(world.xz + (broad.rg - 0.5) * 290.0, 1.0 / 830.0, span).xy * 1.2;
    let rocky = mix(1.0, 3.2, smoothstep(0.14, 0.34, slope)) * mix(1.0, 0.25, lawn) * (1.0 - 0.85 * paved);
    // Crumbs, pebbles and grass clumps close to the camera.
    if (kc > 0.05) { s4 = relief(p, 1.0 / whole(2.6), span).xy * 0.9 * smoothstep(0.05, 0.15, kc); }
    var s5 = vec2f(0.0);
    if (rocks && kc > 0.05) { s5 = relief(side_uv, 1.0 / 6.5, side).zw * 0.9; }
    let cliff_bump = select(vec3f(s5.x, 0.6 * s5.y, 0.0), vec3f(0.0, 0.6 * s5.y, s5.x), facing) * steep * kc * 2.2;
    let bump = (s1 * 2.6 * rocky * k1 + s2 * 1.1 * k2) + s3 * 1.5 * max(rocky - 0.6, 0.0) * (1.0 - 0.5 * snow) * (1.0 - lawn)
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
    // Seen from above, the edge of the map melts into the rest of the planet.
    let rim = max(abs(world.x - IRAN.x), abs(world.z - IRAN.y));
    let edge = smoothstep(IRAN_HALF - 26000.0, IRAN_HALF - 2000.0, rim) * smoothstep(4000.0, 9000.0, g.camera.y) * iran;
    if (edge > 0.0) { color = mix(color, planet(world.xz), edge); }
    color = overcast(color, world.xz);
    return vec4f(aerial(color, i.rel), 1.0);
}
