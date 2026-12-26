---
name: 3d-asset-pipeline
description: Prepare aircraft, weapon and environment models for the browser, from source file to GPU upload. Use when adding or converting a model, texture or level of detail.
---

# 3D asset pipeline

## 1. Skill name

`3d-asset-pipeline`

## 2. Description

Prepare aircraft, weapon and environment models for the browser, from source file to GPU upload. Use when adding or converting a model, texture or level of detail.

## 3. Scope

In scope:

- glTF import, validation and conversion to `MeshData`.
- Textures, compression, levels of detail and collision shapes.
- Asset licensing and attribution.

Out of scope: terrain generation (`terrain-and-environment-engineering`) and shading code.

## 4. Required technical knowledge

- glTF 2.0 scenes, materials and tangent space.
- GPU texture compression and mip maps.
- Mesh simplification, index optimisation and quantisation.

## 5. Workflow

1. Record the source, author and license before anything else.
2. Check scale, axes, pivot and naming in the source tool.
3. Export to glTF and run a validator.
4. Convert, build the levels of detail and check them at their switch distance.
5. Measure download size and GPU memory.

## 6. Engineering standards

- One unit is one metre. Meshes face `-Z` with `+X` right and `+Y` up.
- Place the origin at the reference centre of mass.
- Name moving parts consistently, such as `aileron_left` and `gear_nose`.
- Do not commit an asset without a license that allows redistribution.
- Colour textures are sRGB; normal, roughness and metalness maps are linear.

## 7. Testing requirements

- Every mesh passes `MeshData::validate`.
- Normals have unit length and triangles are not degenerate.
- Corrupt and truncated files return an error and do not panic.
- Bounds match the documented aircraft dimensions.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| The model lies on its side or faces backwards | The export axes are wrong. Fix the export, not the renderer. |
| Seams or inverted lighting | Tangents or the normal-map convention differ. |
| Loading takes too long | Textures are too large or uncompressed. Stream higher mip levels later. |
| Visible popping | Levels of detail switch too early. Use screen-space error. |

## 9. Integration rules

- Refer to assets by handle once they are uploaded.
- Agree hardpoints and damage zones with the owner of `combat`; both use the body frame.
- Fetch assets over the network; do not embed them in the WASM module.

## 10. Quality checklist

- [ ] The license and attribution are recorded.
- [ ] Scale, axes and origin were checked in the game.
- [ ] Levels of detail exist and switch without obvious popping.
- [ ] Size and memory fit the budget.
