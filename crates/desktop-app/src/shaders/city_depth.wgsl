struct Cascade { matrix: mat4x4f, cell: vec4f, camera: vec4f };
@group(0) @binding(0) var<uniform> cascade: Cascade;
@vertex fn vs(@builtin(vertex_index) i: u32, v: IIn) -> @builtin(position) vec4f {
    return cascade.matrix * vec4f(house_place(v, house_corner(i).xyz, cascade.cell, cascade.camera.y), 1.0);
}
