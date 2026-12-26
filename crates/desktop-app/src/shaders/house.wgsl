// Houses and towers of the cities: one box per instance.
struct IIn {
    @location(4) place: vec4f,     // east and south of the corner of the district, foot, roof
    @location(5) shape: vec3f,     // half size east and south, look
    @location(6) district: u32,
};
fn house_corner(index: u32) -> vec4f {
    // Four walls and a roof; w is the number of the face.
    let face = index / 6u;
    let c = array<vec2f, 6>(vec2f(-1.0, 0.0), vec2f(1.0, 0.0), vec2f(1.0, 1.0), vec2f(-1.0, 0.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0))[index % 6u];
    if (face == 0u) { return vec4f(c.x, c.y, 1.0, 0.0); }
    if (face == 1u) { return vec4f(-c.x, c.y, -1.0, 1.0); }
    if (face == 2u) { return vec4f(1.0, c.y, -c.x, 2.0); }
    if (face == 3u) { return vec4f(-1.0, c.y, c.x, 3.0); }
    return vec4f(c.x, 1.0, 1.0 - 2.0 * c.y, 4.0);
}
fn house_place(v: IIn, corner: vec3f, cell: vec4f, camera_y: f32) -> vec3f {
    let d = vec2f(f32(v.district >> 16u) - 32768.0, f32(v.district & 65535u) - 32768.0);
    let base = (d - cell.xy) * 800.0 + v.place.xy - cell.zw;
    return vec3f(base.x + corner.x * v.shape.x, mix(v.place.z, v.place.w, corner.y) - camera_y, base.y + corner.z * v.shape.y);
}
