# AIR DOMINION

[![CI](https://github.com/CiaNetIR/one-third/actions/workflows/ci.yml/badge.svg)](https://github.com/CiaNetIR/one-third/actions/workflows/ci.yml)

AIR DOMINION is a combat flight simulator that runs in the browser. The simulation is written in Rust, compiled to WebAssembly and drawn with WebGPU.

**Status: Phase 1 of 9.** The crates define the interfaces, and the rigid-body core works and is tested. The web page checks for WebGPU and loads the engine, but nothing is rendered and you cannot fly yet.

## Technology

| Area | Choice |
| --- | --- |
| Language | Rust, edition 2024, minimum version 1.85 |
| Browser target | WebAssembly through `wasm-bindgen` and `wasm-pack` |
| Graphics | WebGPU through `wgpu`, with WGSL shaders |
| Window and input | `winit` |
| Mathematics | `glam`: `f64` in the simulation, `f32` on the GPU |

## Architecture

| Crate | Responsibility |
| --- | --- |
| [`flight-model`](crates/flight-model) | Rigid-body state, forces, atmosphere and flight-model traits |
| [`aircraft-systems`](crates/aircraft-systems) | Engine, fuel, electrical, hydraulic, avionics and radar interfaces |
| [`combat`](crates/combat) | Weapons, ballistics, guidance, tracking and damage |
| [`renderer`](crates/renderer) | Camera, frame packets, shaders and the renderer interface |
| [`audio`](crates/audio) | Sound events, spatial model and the audio interface |
| [`ui`](crates/ui) | HUD telemetry, radar scope and menu flow |
| [`web-bindings`](crates/web-bindings) | Browser entry point, input, frame timing and surface setup |

Workspace-level tests are in [`tests`](tests). [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) covers the dependency graph, coordinate frames and simulation loop.

## Build and test

You need Rust 1.85 or newer, installed with [rustup](https://rustup.rs).

```sh
git clone https://github.com/CiaNetIR/one-third.git
cd one-third
cargo test --workspace
```

CI runs these checks, together with the WASM build and a check on Rust 1.85:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

### Build for the browser

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-pack --locked
wasm-pack build crates/web-bindings --target web --out-dir ../../web/pkg --release
```

Then serve the `web` directory with any static file server, for example:

```sh
python3 -m http.server 8080 --directory web
```

Open <http://localhost:8080> in a browser with WebGPU. The status line shows the engine version, or the reason it could not start. WebGPU works only over HTTPS or on localhost.

## Roadmap

| Phase | Name | Result |
| --- | --- | --- |
| 1 | Foundation | Workspace, crate interfaces, skills, documentation and CI |
| 2 | Engine core and first render | Event loop on the canvas, `wgpu` renderer, a lit mesh moving at a fixed timestep |
| 3 | Flight dynamics and aerodynamics | A controllable aircraft with table-driven aerodynamics, stall and trim |
| 4 | Aircraft systems and sensors | Engine, fuel, power, hydraulics, avionics and radar |
| 5 | Combat and AI | Guns, missiles, damage, target tracking and AI opponents |
| 6 | Cockpit, HUD and menus | HUD symbology, multi-function displays, menus and accessibility options |
| 7 | World, assets and audio | Terrain, sky, weather, glTF pipeline and spatial audio |
| 8 | Performance and QA hardening | Frame budgets met on target hardware, browser matrix, soak tests |
| 9 | Release | Production build, hosting, versioned releases and player documentation |

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#roadmap) lists the exit criteria for each phase.

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) before you open a pull request. [AGENTS.md](AGENTS.md) describes who owns what, and [.agents/skills](.agents/skills) holds the working guides. Report vulnerabilities as described in [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE)
