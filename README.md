# AIR DOMINION

[![CI](https://github.com/CiaNetIR/one-third/actions/workflows/ci.yml/badge.svg)](https://github.com/CiaNetIR/one-third/actions/workflows/ci.yml)
[![Pages](https://github.com/CiaNetIR/one-third/actions/workflows/pages.yml/badge.svg)](https://github.com/CiaNetIR/one-third/actions/workflows/pages.yml)

AIR DOMINION is a combat flight simulator that runs in the browser, on desktop and on phones. You fly a twin-engine fighter over a chain of islands and fight waves of enemy jets with a cannon and guided missiles.

The simulation is written in Rust and compiled to WebAssembly. Three.js draws it with WebGL2.

## Features

- **Flight:** six degrees of freedom at 120 Hz, nonlinear lift and drag with stall and wave drag, an afterburning turbofan, fuel burn and fly-by-wire limits of 9 g.
- **Combat:** a 20 mm cannon with a lead pipper, AIM-9X and AIM-120 missiles with proportional navigation, seeker lock, flares and chaff, and a radar warning receiver.
- **Opponents:** computer pilots fly the same physics as you do. Waves grow from three to five jets, and the pilots get more skilled.
- **Graphics:** physically based materials, ACES tone mapping, atmospheric scattering, clouds, an animated ocean, shadows, bloom, contrails, and explosions.
- **Views:** chase, cockpit with working displays, and tactical.
- **Sound:** engines, weapons, warnings and explosions are synthesised with Web Audio.

## Controls

| Action | Keyboard and mouse | Gamepad | Touch |
| --- | --- | --- | --- |
| Pitch and roll | W S A D or arrow keys | Left stick | Left stick |
| Rudder | Q E | Right stick or bumpers | — |
| Throttle | Shift up, Ctrl or Z down | Triggers | Slider |
| Cannon | Space or left click | A | GUN |
| Launch missile | F or right click | X | MSL |
| Flares and chaff | X | B | FLARE |
| Next target | T | Y | LOCK |
| Switch missile | R | Left stick click | 9X IR / 120 RDR |
| Airbrake | B | — | — |
| Camera | C | Back | CAM |
| Pause | P or Esc | Start | II |
| Mouse flight, sound | M, N | — | — |

Graphics quality (Low, Medium, High, Ultra), camera and sound are in the settings of the start and pause menus. The game picks a preset from your device and lowers the resolution when frames get slow.

## Build and run

You need Rust 1.85 or newer from [rustup](https://rustup.rs), [`wasm-pack`](https://github.com/drager/wasm-pack) and Node.js 22 or newer.

```sh
git clone https://github.com/CiaNetIR/one-third.git
cd one-third
rustup target add wasm32-unknown-unknown
wasm-pack build crates/web-bindings --target web --out-dir ../../web/pkg --release
npm --prefix web ci
npm --prefix web run build
python3 -m http.server 8080 --directory web
```

Open <http://localhost:8080>. The browser needs WebGL2 and WebAssembly.

## Test

CI runs these checks, a check on Rust 1.85, and the web build:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

## Deploy

[`pages.yml`](.github/workflows/pages.yml) builds the game and publishes it to GitHub Pages on every push to `main`. Turn it on once under **Settings → Pages → Build and deployment → Source: GitHub Actions**.

## Project layout

| Path | Contents |
| --- | --- |
| [`crates/flight-model`](crates/flight-model) | Rigid body, aerodynamics, flight control laws, atmosphere |
| [`crates/aircraft-systems`](crates/aircraft-systems) | Turbofan, fuel, system health and sensor interfaces |
| [`crates/combat`](crates/combat) | Cannon, missiles, seekers, countermeasures, computer pilots |
| [`crates/simulation`](crates/simulation) | Mission: aircraft, projectiles, terrain, waves, scoring |
| [`crates/web-bindings`](crates/web-bindings) | WebAssembly interface and input mapping |
| [`crates/renderer`](crates/renderer), [`crates/audio`](crates/audio), [`crates/ui`](crates/ui) | Platform-neutral camera, sound and HUD types |
| [`web`](web) | Three.js client: graphics, HUD, sound and controls |
| [`assets/scripts`](assets/scripts) | Blender script that generates the 3D models |
| [`tests`](tests) | Tests that span several crates |

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) explains the design.

## 3D models

A Blender script models the aircraft, missile and cockpit and paints their textures, so the project contains no third-party art. To regenerate them:

```sh
blender --background --factory-startup --python assets/scripts/generate_models.py
```

The flight coefficients follow textbook trends for a large twin-engine fighter. They are not measured data from a real aircraft.

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) before you open a pull request. [AGENTS.md](AGENTS.md) describes who owns what, and [.agents/skills](.agents/skills) holds the working guides. Report vulnerabilities as described in [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE)
