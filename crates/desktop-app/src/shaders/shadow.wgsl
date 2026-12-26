@group(1) @binding(0) var shadow_map: texture_depth_2d_array;
@group(1) @binding(1) var shadow_cmp: sampler_comparison;

const DISC = array<vec2f, 12>(
    vec2f(-0.326, -0.406), vec2f(-0.840, -0.074), vec2f(-0.696, 0.457), vec2f(-0.203, 0.621),
    vec2f(0.962, -0.195), vec2f(0.473, -0.480), vec2f(0.519, 0.767), vec2f(0.185, -0.893),
    vec2f(0.507, 0.064), vec2f(0.896, 0.412), vec2f(-0.322, -0.933), vec2f(-0.792, -0.598));

fn sun_shadow(rel: vec3f, n: vec3f, pixel: vec2f) -> f32 {
    let world = rel + g.camera.xyz;
    var lit = cloud_shadow(world) * select(1.0, mix(1.0, land(world.xz).g, smoothstep(150.0, 900.0, length(rel))), world.y < 3700.0);
    let turn = dither(pixel) * 6.2832;
    let rot = mat2x2f(cos(turn), sin(turn), -sin(turn), cos(turn));
    for (var i = 0; i < 3; i++) {
        let bias = array<f32, 3>(0.035, 0.12, 1.2)[i];
        let p = g.shadow[i] * vec4f(rel + n * bias, 1.0);
        let uv = vec2f(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
        if (all(uv > vec2f(0.012)) && all(uv < vec2f(0.988)) && p.z < 1.0 && p.z > 0.0) {
            let spread = array<f32, 3>(1.9, 1.7, 1.4)[i] / f32(textureDimensions(shadow_map).x);
            // Most places are fully lit or fully dark: four reads tell.
            var sum = 0.0;
            for (var k = 0; k < 4; k++) {
                sum += textureSampleCompareLevel(shadow_map, shadow_cmp, uv + rot * DISC[k * 3 + 1] * spread, i, p.z - 0.00012);
            }
            if (sum < 0.001 || sum > 3.999) { return lit * sum * 0.25; }
            for (var k = 0; k < 4; k++) {
                sum += textureSampleCompareLevel(shadow_map, shadow_cmp, uv + rot * DISC[k * 3] * spread, i, p.z - 0.00012);
            }
            return lit * sum / 8.0;
        }
    }
    return lit;
}
