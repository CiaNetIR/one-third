// Minimal opaque pass: one directional light plus a constant ambient term.
// `Camera` mirrors `renderer::CameraUniform`; a unit test compares their sizes.

struct Camera {
    view_projection: mat4x4<f32>,
}

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) normal: vec3<f32>,
}

@group(0) @binding(0) var<uniform> camera: Camera;

const LIGHT_DIRECTION: vec3<f32> = vec3<f32>(0.408, 0.816, 0.408);
const AMBIENT: f32 = 0.15;

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.clip_position = camera.view_projection * vec4<f32>(input.position, 1.0);
    output.normal = input.normal;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let diffuse = max(dot(normalize(input.normal), LIGHT_DIRECTION), 0.0);
    let intensity = AMBIENT + (1.0 - AMBIENT) * diffuse;
    return vec4<f32>(vec3<f32>(intensity), 1.0);
}
