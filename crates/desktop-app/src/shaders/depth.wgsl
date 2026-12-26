// Shadow map pass.
struct Cascade { matrix: mat4x4f };
@group(0) @binding(0) var<uniform> cascade: Cascade;
@group(0) @binding(1) var tiled: sampler;
struct Material { base: vec4f, emissive: vec4f, params: vec4f };
@group(1) @binding(0) var<uniform> m: Material;
@group(1) @binding(1) var albedo_map: texture_2d<f32>;

struct VOut { @builtin(position) clip: vec4f, @location(0) uv: vec2f };
@vertex fn vs(@location(0) pos: vec3f, @location(2) uv: vec2f, @location(4) r0: vec4f, @location(5) r1: vec4f, @location(6) r2: vec4f) -> VOut {
    let q = vec4f(pos, 1.0);
    return VOut(cascade.matrix * vec4f(dot(r0, q), dot(r1, q), dot(r2, q), 1.0), uv);
}
@fragment fn fs(i: VOut) {
    if (textureSample(albedo_map, tiled, i.uv).a < m.params.z) { discard; }
}
