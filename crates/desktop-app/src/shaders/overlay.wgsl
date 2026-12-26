// Anti-aliased lines, polygons and letters in pixels.
struct Screen { size: vec4f };
@group(0) @binding(0) var<uniform> screen: Screen;
@group(0) @binding(1) var letters: texture_2d<f32>;
@group(0) @binding(2) var smooth_: sampler;
struct VOut { @builtin(position) clip: vec4f, @location(0) color: vec4f, @location(1) edge: vec2f };
@vertex fn vs(@location(0) pos: vec2f, @location(1) edge: vec2f, @location(2) color: vec4f) -> VOut {
    return VOut(vec4f(pos.x / screen.size.x * 2.0 - 1.0, 1.0 - pos.y / screen.size.y * 2.0, 0.0, 1.0), color, edge);
}
@fragment fn fs(i: VOut) -> @location(0) vec4f {
    // edge.x is the distance from the centre line, edge.y half the width.
    let line = clamp(i.edge.y - abs(i.edge.x) + 0.5, 0.0, 1.0);
    // Letters have a negative edge.y; edge.x counts their strength in twos.
    let strength = floor(i.edge.x * 0.5 + 1e-4);
    let uv = vec2f(i.edge.x - strength * 2.0, -1.0 - i.edge.y);
    let inside = textureSampleLevel(letters, smooth_, uv, 0.0).r;
    // Twelve atlas pixels span the full range of the distance.
    let texels = max(fwidth(i.edge.y) * f32(textureDimensions(letters).y), 1e-3);
    let sharp = 12.0 / texels;
    let outline = array<f32, 3>(0.5, 0.455, 0.30)[min(u32(max(strength, 0.0)), 2u)];
    let letter = select(clamp((inside - outline) * sharp + 0.5, 0.0, 1.0), smoothstep(0.08, 0.50, inside), strength > 1.5);
    return vec4f(i.color.rgb, i.color.a * select(line, letter, i.edge.y < 0.0));
}
