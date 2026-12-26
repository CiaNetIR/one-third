# Architecture

## Goals

- **Testable without a browser.** Simulation, combat and interface logic run in plain `cargo test`.
- **Independent of display rate.** The simulation advances in fixed steps.
- **One place for each platform.** Only `web-bindings` knows about the browser.

## Crate dependencies

An arrow means "depends on". The graph has no cycles, and none may be added.

```mermaid
graph TD
    web[web-bindings] --> flight[flight-model]
    web -. Phase 2 .-> renderer
    web -. Phase 2 .-> ui
    web -. Phase 4 .-> systems[aircraft-systems]
    web -. Phase 5 .-> combat
    web -. Phase 7 .-> audio
    ui --> combat
    ui --> systems
    ui --> flight
    combat --> systems
    combat --> flight
    systems --> flight
```

Dotted arrows are planned and do not exist yet. `renderer` and `audio` depend on no other workspace crate; `renderer` uses `flight-model` in its tests only.

## Module boundaries

| Crate | Owns | Must not contain |
| --- | --- | --- |
| `flight-model` | State, integration, loads, atmosphere, frames | Input devices, rendering, weapons |
| `aircraft-systems` | Engine, fuel, power, hydraulics, sensors | Weapon rules, display formatting |
| `combat` | Weapons, guidance, tracks, damage | Rendering or sound of effects |
| `renderer` | Camera, frame packets, shaders, GPU resources | Game rules |
| `audio` | Sound events, spatial model, playback | Decisions about when something happens |
| `ui` | Display values, screen flow | GPU calls, simulation changes |
| `web-bindings` | Canvas, events, timing, WASM exports, wiring | Physics or game rules |

Crates that need a backend define a trait and stay free of platform types. `NullRenderer` and `NullAudioEngine` implement those traits for headless tests.

## Coordinate frames

| Frame | Axes | Precision | Used by |
| --- | --- | --- | --- |
| World | `+X` north, `+Y` east, `+Z` down | `f64` | All simulation crates |
| Body | `+X` forward, `+Y` right, `+Z` down | `f64` | Loads, sensors, damage |
| Render | `+X` east, `+Y` up, `-Z` north | `f64` positions, camera-relative `f32` on the GPU | `renderer` |

Subtracting the camera position in `f64` before narrowing keeps distant aircraft from jittering. The projection is reversed-Z with an infinite far plane, which spreads depth precision across long view distances.

## Simulation loop

The browser calls the game once per animation frame. `FixedTimestep` turns the elapsed time into whole steps of 1/120 s:

```text
on animation frame:
    plan = clock.advance(elapsed)
    repeat plan.steps times:
        controls = input.controls(dt)
        simulate(controls, dt)
    render(plan.interpolation)
```

A frame longer than 0.25 s is truncated. The game then slows down instead of falling further behind. The renderer blends the previous and current states with the interpolation factor, so motion stays smooth at any display rate.

### Order inside one step

1. Sanitise the controls from the player and AI.
2. Compute air data from the state and wind.
3. Update engine, fuel, power and hydraulics.
4. Collect thrust, aerodynamic and store loads in a `ForceAccumulator`.
5. Step each `FlightModel`, which adds gravity.
6. Scan sensors and update target tracks.
7. Update weapons, projectiles and damage.
8. Publish snapshots and events for rendering, audio and the interface.

Phase 1 implements the clock, the input mapping and steps 1, 2 and 5. The browser event loop that runs them arrives in Phase 2.

## Data flow

```mermaid
graph LR
    input[InputState] -->|ControlInputs| flight[flight-model]
    systems[aircraft-systems] -->|thrust| flight
    flight -->|AirData, FlightState| systems
    systems -->|RadarContact| combat
    combat -->|DamageReport| systems
    flight -->|FlightState| frame[FramePacket]
    systems -->|SystemsSnapshot| hud[HudFrame]
    combat -->|tracks, ammunition| hud
    combat -->|LaunchEvent| sound[SoundEvent]
    frame --> renderer
    hud --> renderer
    sound --> audio
```

Data moves as plain values. A consumer never holds a reference into another subsystem between steps. The arrow from `combat` back to `aircraft-systems` is data routed by the game loop, not a crate dependency.

## Errors

Each crate has one error enum. Recoverable conditions, such as an empty weapon or a lost surface, are values that callers handle. `RigidBodyModel::step` leaves its state unchanged when it fails. Panics are reserved for programming errors and are forwarded to the browser console.

## Technology decisions

| Decision | Reason | Cost |
| --- | --- | --- |
| `f64` simulation | Centimetre accuracy across large maps | More memory traffic than `f32` |
| Semi-implicit Euler at 120 Hz | Simple, and more stable than explicit Euler | First-order accuracy; Phase 3 measures whether it is enough |
| `wgpu` 26 | Newest line that supports Rust 1.85 | Newer `wgpu` releases need a higher minimum Rust version |
| WebGPU only | One modern rendering path | No WebGL fallback for older browsers |
| Traits at backend boundaries | Headless tests, replaceable backends | Some indirection |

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

### Exit criteria

1. **Foundation:** formatting, Clippy, tests and the WASM build pass in CI.
2. **Engine core and first render:** the canvas shows a lit mesh driven by `RigidBodyModel`; resizing, hiding the tab and losing the device are handled.
3. **Flight dynamics and aerodynamics:** the aircraft trims, stalls and recovers; results are checked against documented reference values.
4. **Aircraft systems and sensors:** fuel starvation, power loss and hydraulic failure have visible consequences; radar detection follows range and field of regard.
5. **Combat and AI:** a complete engagement against an AI opponent can be won and lost using only information the AI could sense.
6. **Cockpit, HUD and menus:** a mission can be played from menu to debrief without developer tools; controls can be remapped.
7. **World, assets and audio:** terrain streams without visible gaps; every asset has a recorded license.
8. **Performance and QA hardening:** agreed frame-time and memory budgets are met on named reference hardware and browsers.
9. **Release:** a tagged build is deployed, its public URL is verified, and rollback has been tested.
