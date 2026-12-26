---
name: rust-game-development
description: Write idiomatic, tested Rust for the AIR DOMINION workspace. Use for any change to a crate's source, manifest, lints or dependencies.
---

# Rust game development

## 1. Skill name

`rust-game-development`

## 2. Description

Write idiomatic, tested Rust for the AIR DOMINION workspace. Use for any change to a crate's source, manifest, lints or dependencies.

## 3. Scope

In scope:

- Crate source, manifests, features and lints.
- Error types, public APIs and documentation comments.
- Dependency selection and `Cargo.lock`.

Out of scope: browser APIs (`wasm-webgpu-development`) and shader code (`wgsl-shader-engineering`).

## 4. Required technical knowledge

- Rust 2024 edition, ownership, traits and error handling.
- `glam` vector, matrix and quaternion types.
- Cargo workspaces, feature unification and minimum supported Rust version.

## 5. Workflow

1. Read the crate's module documentation and its tests.
2. Write or extend a test that describes the behaviour.
3. Implement the smallest change that passes.
4. Run format, Clippy and tests for the whole workspace.
5. If a dependency changed, check it on Rust 1.85 and on `wasm32-unknown-unknown`.

## 6. Engineering standards

- `unsafe` is forbidden by the workspace lints.
- Validate at construction, as `MassProperties::new` does, so that later code can rely on it.
- Use `f64` in the simulation and convert to `f32` in `renderer` only.
- Keep `unwrap` and `expect` to tests and to conditions that cannot occur.
- Declare dependencies once, in `[workspace.dependencies]`, with only the features in use.

## 7. Testing requirements

- Every public behaviour has a test, including its error path.
- Compare floating-point values with an explicit tolerance.
- Name each test after the behaviour that it proves.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| NaN spreads through the simulation | An input was not validated. Check it at the boundary and return an error. |
| `clamp` still returns NaN | `f64::clamp` passes NaN through. Handle NaN first, as `ControlInputs::sanitized` does. |
| CI fails while the local build passes | `Cargo.lock` is stale or not committed. Build with `--locked`. |
| A new dependency breaks the browser build | It needs threads, files or a system clock. Pick another crate or disable the feature. |

## 9. Integration rules

- Public API changes follow the shared-interface process in `AGENTS.md`.
- Raise `rust-version`, the CI job and the README together.
- Add re-exports in `lib.rs` so that callers do not depend on private modules.

## 10. Quality checklist

- [ ] `cargo fmt --all -- --check` passes.
- [ ] Clippy passes with `-D warnings` on all targets.
- [ ] `cargo test --workspace --locked` passes.
- [ ] Public items state units and coordinate frames.
- [ ] No unused dependency or feature was added.
