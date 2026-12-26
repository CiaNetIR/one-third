// Anti-aliased lines, polygons and text strokes in pixels.
struct Screen { size: vec4f };
@group(0) @binding(0) var<uniform> screen: Screen;
struct VOut { @builtin(position) clip: vec4f, @location(0) color: vec4f, @location(1) edge: vec2f };
@vertex fn vs(@location(0) pos: vec2f, @location(1) edge: vec2f, @location(2) color: vec4f) -> VOut {
    return VOut(vec4f(pos.x / screen.size.x * 2.0 - 1.0, 1.0 - pos.y / screen.size.y * 2.0, 0.0, 1.0), color, edge);
}
@fragment fn fs(i: VOut) -> @location(0) vec4f {
    // edge.x is the distance from the centre line, edge.y half the width.
    let cover = clamp(i.edge.y - abs(i.edge.x) + 0.5, 0.0, 1.0);
    return vec4f(i.color.rgb, i.color.a * cover);
}
