---
name: wgsl-shader-engineering
description: Write, validate and optimise WGSL shaders and their Rust-side layouts. Use when adding or editing a .wgsl file, a uniform struct or a bind group.
---

# WGSL shader engineering

## 1. Skill name

`wgsl-shader-engineering`

## 2. Description

Write, validate and optimise WGSL shaders and their Rust-side layouts. Use when adding or editing a .wgsl file, a uniform struct or a bind group.

## 3. Scope

In scope:

- Files in `crates/renderer/shaders`.
- Uniform and storage layouts shared with Rust.
- Vertex, fragment and compute entry points.

Out of scope: pass ordering and resource lifetime (`real-time-rendering`).

## 4. Required technical knowledge

- WGSL address spaces, alignment rules and built-ins.
- `bytemuck` and `#[repr(C)]` layouts.
- Numerical precision, derivatives and uniformity analysis.

## 5. Workflow

1. Define the Rust struct and the WGSL struct together.
2. Write the shader in its own `.wgsl` file and load it with `include_str!`.
3. Add a `naga` validation test and a layout size test.
4. View the result with extreme inputs: grazing light, zero-length normals, large distances.
5. Measure on integrated graphics when cost matters.

## 6. Engineering standards

- Align `vec3` fields to 16 bytes, or use `vec4`; document any padding.
- Normalise interpolated normals in the fragment stage.
- Guard divisions, `pow` and `normalize` against zero or negative input.
- Name constants and give units.
- Keep group 0 for per-frame data, group 1 for materials and group 2 for objects.

## 7. Testing requirements

- Every shader parses and validates with `naga` in a unit test.
- Every shared struct has a test comparing its WGSL span with the Rust size.
- Mathematics shared with the CPU has a CPU reference test.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| Uniform values are shifted or random | The layouts differ, usually after a `vec3`. Add padding and a size test. |
| Black or flashing pixels | NaN from `normalize` or `pow`. Guard the input. |
| `textureSample` fails to compile inside a branch | It needs uniform control flow. Use `textureSampleLevel` or move the sample out. |
| The shader works on one GPU only | It relies on undefined values or optional features. Validate, and check adapter limits. |

## 9. Integration rules

- A layout change updates the Rust struct, the shader and the test in one commit.
- Shader modules are created through `Renderer::create_shader` with a descriptive label.
- Optional WebGPU features need a fallback path.

## 10. Quality checklist

- [ ] `naga` validation passes with no extra capabilities.
- [ ] Rust and WGSL sizes match.
- [ ] No unguarded division or normalisation remains.
- [ ] Bindings follow the group convention.
