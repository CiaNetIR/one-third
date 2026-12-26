---
name: real-time-rendering
description: Design render passes, cameras and GPU resource management for the wgpu renderer. Use when implementing the Renderer trait, adding a pass or fixing visual artefacts.
---

# Real-time rendering

## 1. Skill name

`real-time-rendering`

## 2. Description

Design render passes, cameras and GPU resource management for the wgpu renderer. Use when implementing the Renderer trait, adding a pass or fixing visual artefacts.

## 3. Scope

In scope:

- The `Renderer` trait and its `wgpu` implementation.
- Camera, frame packets, sorting, culling and instancing.
- Shadow, opaque, sky, transparent and overlay passes.

Out of scope: WGSL details (`wgsl-shader-engineering`) and the creation of assets.

## 4. Required technical knowledge

- GPU pipelines, bind groups, buffers and synchronisation in WebGPU.
- Reversed-Z projection and camera-relative rendering.
- Physically based shading, tone mapping and linear colour.

## 5. Workflow

1. Describe the pass: inputs, outputs, formats and position in the frame.
2. Extend `FramePacket` only with data that the pass needs.
3. Implement it behind the `Renderer` trait and create pipelines at load time.
4. Capture a frame and compare it with a reference image.
5. Measure CPU and GPU time before and after.

## 6. Engineering standards

- Clear depth to `0.0` and compare with `Greater`.
- Subtract the camera position in `f64` before converting to `f32`.
- Light in linear space and convert to sRGB once, at the output.
- Reuse buffers between frames; do not create pipelines while flying.
- Refer to resources by handle, never by raw GPU object, outside the renderer.

## 7. Testing requirements

- Test matrices, sorting and mesh validation without a GPU.
- Use `NullRenderer` to check that frame packets refer to loaded resources.
- Compare images with a tolerance, because drivers differ.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| Distant surfaces flicker | Depth precision is lost. Check the reversed-Z setup and raise the near plane. |
| Aircraft jitter far from the origin | World positions reached the GPU as `f32`. Use `Camera::relative`. |
| The image is too dark or washed out | sRGB conversion is missing or applied twice. |
| The first shot or explosion stutters | A pipeline was compiled on demand. Create it during loading. |

## 9. Integration rules

- Convert from the simulation frame with `world_to_render` and `attitude_to_render` only.
- The renderer reads a packet and never changes the simulation.
- The HUD is drawn in the overlay pass, after tone mapping.

## 10. Quality checklist

- [ ] The pass has no WebGPU validation errors.
- [ ] It survives resizing and device loss.
- [ ] It draws correctly with an empty scene.
- [ ] Its GPU time is measured and fits the budget.
- [ ] New GPU resources are released when they are no longer used.
