# Agent guide

Eleven specialist roles build AIR DOMINION. A role can be filled by a person or by an AI agent. This file defines what each one owns, the interfaces they share and how work passes between them.

## Rules for everyone

1. Read this file, [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and the skills for your role before you edit.
2. Stay inside your ownership boundary. If you need a change elsewhere, ask its owner or make it a separate commit that the owner reviews.
3. Keep each change to one purpose.
4. Never report a test, build, benchmark or deployment result that you did not observe.
5. Never commit secrets.
6. Use Conventional Commits and keep `main` working.

## Roles

Skill names refer to directories in [.agents/skills](.agents/skills).

| # | Role | Owns | Skills |
| --- | --- | --- | --- |
| 1 | Engine Architect | Root `Cargo.toml`, crate boundaries, `docs/ARCHITECTURE.md`, `web-bindings` | `game-engine-architecture`, `rust-game-development`, `wasm-webgpu-development` |
| 2 | Flight Dynamics Engineer | `flight-model`: state, integration, mass, frames | `flight-dynamics-simulation` |
| 3 | Aerodynamics Engineer | `AerodynamicsModel` implementations, coefficient data, atmosphere | `aerodynamics-engineering` |
| 4 | Aircraft Systems Engineer | `aircraft-systems` | `aircraft-systems-simulation` |
| 5 | Combat and AI Engineer | `combat`, `simulation`, AI pilots | `combat-gameplay-engineering`, `game-ai-engineering` |
| 6 | Rendering and WGSL Engineer | `renderer`, `desktop-app`, scene and effects code in `web/js` | `real-time-rendering`, `wgsl-shader-engineering` |
| 7 | 3D Asset and Terrain Engineer | `assets`, `web/assets`, terrain, sky and clouds in `web/js` | `3d-asset-pipeline`, `terrain-and-environment-engineering` |
| 8 | Audio Engineer | `audio`, `web/js/audio.js` | `game-audio-engineering` |
| 9 | UI/UX and HUD Engineer | `ui`, `web/index.html`, `web/css`, HUD and input code in `web/js` | `game-ui-ux-engineering` |
| 10 | QA and Performance Engineer | `tests`, benchmarks, budgets | `game-testing-and-qa`, `performance-optimization` |
| 11 | DevOps and Release Engineer | `.github`, releases, repository policy files | `github-devops-and-deployment`, `technical-documentation` |

Each owner documents their own area. Role 11 keeps the documentation consistent.

## Shared interfaces

| Interface | Defined in | Implemented by | Used by |
| --- | --- | --- | --- |
| `FlightModel` | `flight-model` | 2 | 1, 5, 10 |
| `AerodynamicsModel` | `flight-model` | 3 | 2 |
| `Powerplant`, `FuelSystem`, `ElectricalSystem`, `HydraulicSystem`, `Avionics`, `Radar` | `aircraft-systems` | 4 | 1, 5, 9 |
| `Weapon`, `GuidanceLaw`, `TargetTracker`, `DamageModel` | `combat` | 5 | 1, 4, 9 |
| `Renderer` | `renderer` | 6 | 1, 7 |
| `AudioEngine` | `audio` | 8 | 1 |
| `HudRenderer`, `UiController` | `ui` | 6 (drawing), 9 (control) | 1 |
| `BrowserApp` | `web-bindings` | 1 | 1 |

## Core data structures

| Type | Crate | Meaning |
| --- | --- | --- |
| `EntityId` | `flight-model` | Identity of a simulated object, shared by all crates |
| `FlightState` | `flight-model` | Position, velocity, attitude and angular velocity |
| `ControlInputs` | `flight-model` | Normalised commands from a player, autopilot or AI |
| `ForceAccumulator`, `Wrench` | `flight-model` | Body-frame loads collected in one step |
| `AirData` | `flight-model` | Airspeed, flow angles, Mach number and dynamic pressure |
| `SystemsSnapshot` | `aircraft-systems` | Read-only systems summary, published once per step |
| `RadarContact` | `aircraft-systems` | One detection, relative to the nose |
| `TargetTrack` | `combat` | Estimated target state used by weapons and AI |
| `LaunchEvent`, `DamageReport` | `combat` | Results the game loop turns into entities, sounds and effects |
| `FramePacket` | `renderer` | Everything needed to draw one frame |
| `SoundEvent` | `audio` | One discrete sound request |
| `HudFrame` | `ui` | Everything the HUD shows in one frame |

## Conventions that must not drift

- **Snapshots:** `web/js/sim.js` and `crates/web-bindings/src/game.rs` list the same field offsets. Change them together.
- **Units:** SI and radians. Only `ui` converts to knots, feet and degrees.
- **World frame:** NED (north, east, down). **Body frame:** forward, right, down.
- **Attitude:** a unit quaternion that rotates body vectors into the world.
- **Render frame:** Y-up, `-Z` north. Convert only with `world_to_render` and `attitude_to_render`.
- **Time:** fixed 120 Hz steps from `FIXED_TIMESTEP`. Never read a clock in simulation code.

## Changing a shared interface

1. The requester describes the need and the affected roles in the pull request.
2. The owner of the defining crate and the Engine Architect approve the design.
3. One pull request updates the interface, every implementation, the tests and the tables in this file.
4. The commit is marked as breaking when callers have to change.

## Hand-off

When you finish a piece of work, report:

- what changed, by file;
- which commands you ran and what they returned;
- what is still a stub;
- any interface change and who has to react;
- the next concrete step.

When two roles disagree, the Engine Architect decides on boundaries, the QA and Performance Engineer decides whether evidence is sufficient, and the repository owner decides on scope.
