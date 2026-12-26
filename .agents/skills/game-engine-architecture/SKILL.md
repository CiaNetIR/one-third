---
name: game-engine-architecture
description: Design crate boundaries, the simulation loop and data flow for AIR DOMINION. Use when adding a crate, changing a shared trait or altering the order of a simulation step.
---

# Game engine architecture

## 1. Skill name

`game-engine-architecture`

## 2. Description

Design crate boundaries, the simulation loop and data flow for AIR DOMINION. Use when adding a crate, changing a shared trait or altering the order of a simulation step.

## 3. Scope

In scope:

- Workspace layout and the crate dependency graph.
- Shared traits, data types and error enums.
- The fixed-timestep loop, step order and interpolation.

Out of scope: the internals of a single subsystem, which belong to that crate's own skill.

## 4. Required technical knowledge

- Rust workspaces, visibility, trait design and object safety.
- Fixed-timestep simulation with an accumulator and interpolated rendering.
- Data ownership: value snapshots, events and generational or plain identifiers.

## 5. Workflow

1. Write down the need and the crates it touches.
2. Check the dependency table in `docs/ARCHITECTURE.md` and find the lowest crate that can own the new type.
3. Sketch the interface with one real implementation and one null or test implementation.
4. Update every caller and implementation in the same change.
5. Update `AGENTS.md` and `docs/ARCHITECTURE.md`.

## 6. Engineering standards

- The crate graph stays acyclic, and `flight-model` stays at the bottom.
- Platform types (`wgpu`, `winit`, `web-sys`) never appear in simulation crates.
- Subsystems exchange values, not long-lived references.
- Add a trait only where there is a second implementation, or a backend that tests must replace.
- Simulation code takes `dt` as a parameter and never reads a clock.

## 7. Testing requirements

- Test the step count at 30, 60, 144 and 240 Hz display rates.
- Test long stalls, zero-length frames and invalid frame times.
- Cover each new cross-crate path in `tests/cross_crate_tests.rs`.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| The game speeds up on fast displays | Physics runs once per frame. Drive it from `FixedTimestep`. |
| Motion stutters although the frame rate is high | The renderer ignores the interpolation factor. Blend the previous and current states. |
| The page freezes after the tab was hidden | The step backlog is unbounded. Keep the 0.25 s frame limit and reset the clock on resume. |
| Two crates need each other | A shared type sits too high. Move it to the lower crate, or pass a value through the game loop. |

## 9. Integration rules

- The Engine Architect approves every change to a shared interface.
- `web-bindings` wires the subsystems together; it holds no game rules.
- Events such as `LaunchEvent` are translated into sounds and effects by the game loop, not by the emitting crate.

## 10. Quality checklist

- [ ] The dependency graph is still acyclic and documented.
- [ ] New logic can be tested without a browser or GPU.
- [ ] Errors are typed, and a failed step leaves the state valid.
- [ ] Step order changes are documented with a reason.
