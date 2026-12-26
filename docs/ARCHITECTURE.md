# Architecture

## Goals

- **Testable without a browser.** Simulation, combat and interface logic run in plain `cargo test`.
- **Independent of display rate.** The simulation advances in fixed steps.
- **One place for each platform.** Only `web-bindings` knows about the browser, and only `desktop-app` about windows, audio devices and gamepads. `ios-app` alone knows about UIKit.

## Crate dependencies

An arrow means "depends on". The graph has no cycles, and none may be added.

```mermaid
graph TD
    desktop[desktop-app] --> simulation
    desktop --> renderer
    desktop --> ui
    desktop --> audio
    ios[ios-app] --> desktop
    client[web client] --> web[web-bindings]
    web --> simulation
    web --> ui
    web --> audio
    simulation --> combat
    simulation --> systems[aircraft-systems]
    simulation --> flight[flight-model]
    ui --> combat
    combat --> systems
    systems --> flight
```

`desktop-app`, `web-bindings` and `ui` also use the lower crates directly. `renderer` and `audio` depend on no other workspace crate. The desktop client uses the frame conversions in `renderer`; the Three.js client has its own.

## Module boundaries

| Crate | Owns | Must not contain |
| --- | --- | --- |
| `flight-model` | State, integration, loads, atmosphere, frames | Input devices, rendering, weapons |
| `simulation` | Mission rules, entities, terrain, waves, scoring | Browser types, display formatting |
| `aircraft-systems` | Engine, fuel, power, hydraulics, sensors | Weapon rules, display formatting |
| `combat` | Weapons, guidance, tracks, damage | Rendering or sound of effects |
| `renderer` | Camera, frame packets, shaders, GPU resources | Game rules |
| `audio` | Sound events, spatial model, playback | Decisions about when something happens |
| `ui` | Display values, screen flow | GPU calls, simulation changes |
| `desktop-app` | Window, `wgpu` renderer, HUD drawing, menus, sound output, input | Physics, hits or scoring |
| `ios-app` | C interface, UIKit host, app package | Game rules, drawing |
| `web-bindings` | WASM exports, input mapping, conversion to the render frame | Physics or game rules |
| `web` (JavaScript) | Drawing, HUD, sound, input devices, menus | Physics, hits or scoring |

Crates that need a backend define a trait and stay free of platform types. `NullRenderer` and `NullAudioEngine` implement those traits for headless tests.

## Coordinate frames

| Frame | Axes | Precision | Used by |
| --- | --- | --- | --- |
| World | `+X` north, `+Y` east, `+Z` down | `f64` | All simulation crates |
| Body | `+X` forward, `+Y` right, `+Z` down | `f64` | Loads, sensors, damage |
| Render | `+X` east, `+Y` up, `-Z` north | `f64` positions, camera-relative `f32` on the GPU | `renderer`, `desktop-app` |

The web client receives `f32` snapshots in the render frame. The playing area is small enough for that precision.

## Simulation loop

The web client calls `Game` and the desktop client calls `Session` once per animation frame with the elapsed time. `FixedTimestep` turns that into whole steps of 1/120 s, and `World::step` advances the mission once per step. A long frame is truncated, so the game slows down instead of falling further behind.

### Inside one step

1. Read the commands of the player and the computer pilots.
2. Fly-by-wire laws turn stick commands into control surface positions, within the g and angle-of-attack limits.
3. The engine model gives thrust and fuel flow for the altitude and Mach number.
4. Aerodynamic loads and thrust are summed, and the rigid body is integrated.
5. Seekers, cannon rounds, missiles and countermeasures are updated.
6. Hits, crashes, waves and scores become events for the client.

## Data flow

```mermaid
graph LR
    devices[Keyboard, gamepad, touch] --> input[input.js]
    input -->|axes and buttons| game[Game]
    game --> world[World]
    world -->|aircraft, missiles, HUD values| snapshot[Float32Array]
    world -->|shots, hits, kills| events
    snapshot --> graphics[Three.js scene and HUD]
    events --> effects[Effects and sound]
```

Data moves as plain values. A consumer never holds a reference into another subsystem between steps. The arrow from `combat` back to `aircraft-systems` is data routed by the game loop, not a crate dependency.

## Errors

Each crate has one error enum. Recoverable conditions, such as an empty weapon or a lost surface, are values that callers handle. `RigidBodyModel::step` leaves its state unchanged when it fails. Panics are reserved for programming errors and are forwarded to the browser console.

## Technology decisions

| Decision | Reason | Cost |
| --- | --- | --- |
| `f64` simulation | Centimetre accuracy across large maps | More memory traffic than `f32` |
| Semi-implicit Euler at 120 Hz | Simple, and more stable than explicit Euler | First-order accuracy |
| Three.js on WebGL2 | Runs on current desktop and mobile browsers, including those without WebGPU | JavaScript drawing code beside the Rust core |
| `wgpu` 26 for the desktop client | One renderer for DirectX 12 and Vulkan; newest line that supports Rust 1.85 | No ray tracing or mesh shaders |
| Models generated by a Blender script | Reproducible, reviewable, no third-party art | Building the desktop client needs Blender |
| `.gltf` with embedded buffers instead of `.glb` | Same data, stored as text, so it can be reviewed and pushed through text-only tools | About a third larger before compression |
| Terrain function shared by simulation and client | Aircraft collide with exactly what is drawn | The client samples it through WASM at load time |
| Traits at backend boundaries | Headless tests, replaceable backends | Some indirection |

## Desktop client

One frame runs these passes in order:

1. Three shadow cascades.
2. Sky, terrain, ocean, models and trees into a multisampled HDR target with reversed depth.
3. Ambient occlusion and volumetric clouds at half resolution.
4. Afterburner plumes, vapour, smoke and sparks, then heat haze.
5. Motion blur and depth of field, bloom, ACES grading and sharpening.
6. HUD and menus as anti-aliased vectors.

`render.rs` picks what to draw. Each model has up to three levels of detail, chosen by its size on screen. Objects outside the view, below the size limit or behind a mountain are skipped. Trees are drawn instanced and become flat cards far away.

| File in `crates/desktop-app/src` | Role |
| --- | --- |
| `desktop.rs`, `app.rs`, `input.rs`, `sound.rs` | Command line, window and frame loop, devices; not part of the iOS app |
| `touch.rs` | The game for a touch screen: surface, frame, on-screen controls |
| `menu.rs`, `commands.rs` | Menus, commands from any input device |
| `lan.rs`, `lobby.rs`, `friends.rs` | Wi-Fi game: packets and sockets, lobby, aircraft of the other players |
| `game.rs`, `effects.rs`, `hud.rs`, `overlay.rs` | Flight session and cameras, particles, HUD |
| `render.rs`, `gpu.rs`, `shaders/` | Passes, culling, pipelines |
| `landscape.rs`, `sky.rs`, `assets.rs` | Terrain tiles and forests, atmosphere tables, model loading |
| `shots.rs` | `--screenshot`: staged pictures without a window, also used as a release test |

`air-dominion --pack <file>` appends the assets to a copy of the program, and releases are made that way. The game uses the assets inside its own file first, then an `assets` folder beside it. The models are generated by the release workflow and are not stored in Git.

### Wi-Fi game

Players in one local network exchange UDP packets through `std::net`, without a server or another crate. The host relays the states of up to eight players 30 times per second. Every device simulates only its own aircraft. It shows the others 120 ms late, interpolates between their states, and extrapolates for at most half a second when packets are lost.

A room is found in two ways: its host broadcasts a beacon on port 47891, and a searching device sends a probe to port 47890 by broadcast and to each address of its /24 network. The second way exists for iOS, where broadcasts need a permission that Apple grants on request. Packets have a magic number and a version, and damaged ones are dropped.

## iOS app

`crates/ios-app/app/main.m` owns the view, the frame clock, the touches and the audio engine. It calls the C functions in `crates/ios-app/src/lib.rs`, which pass them on to `TouchGame` in `desktop-app`. That crate leaves out its window, gamepad and audio dependencies on iOS.

iOS ends apps that use too much memory. `Detail::PHONE` therefore loads one model and one image at a time, caps textures at 1024 pixels and uses smaller shadow maps and fewer distant trees. The 3D picture has at most 900 lines, and the game lowers that share when the frame rate stays below 40.

The app writes `air-dominion.log` to its Documents folder, which the Files app shows.

## Web client

| File in `web/js` | Role |
| --- | --- |
| `main.js` | Start-up, frame loop, menus and settings |
| `sim.js` | Field offsets of the WASM snapshots. Keep it in step with `crates/web-bindings/src/game.rs` |
| `atmosphere.js`, `clouds.js`, `terrain.js`, `ocean.js`, `noise.js` | Environment |
| `aircraft.js`, `cockpit.js`, `effects.js` | Jets, cockpit, tracers, smoke, flares and explosions |
| `cameras.js`, `hud.js`, `input.js`, `audio.js` | Views, HUD, controls and sound |
| `quality.js` | Presets and automatic resolution scaling |

`esbuild` bundles these files into `web/build/app.js`. `web/build` and `web/pkg` are generated and not committed.

## Known limits

- Aerodynamic tables come from F-16 wind-tunnel tests and are scaled to a fictional aircraft.
- Electrical, hydraulic and radar systems are interfaces only. Damage affects the engine and flight controls, and no other system.
- Frame rate has not been measured on reference hardware.
- The iOS app is tested in the simulator only, which says nothing about frame rate or memory limits on a phone.
- Controls cannot be remapped.
