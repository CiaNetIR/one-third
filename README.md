# AIR DOMINION

[![CI](https://github.com/CiaNetIR/one-third/actions/workflows/ci.yml/badge.svg)](https://github.com/CiaNetIR/one-third/actions/workflows/ci.yml)
[![Pages](https://github.com/CiaNetIR/one-third/actions/workflows/pages.yml/badge.svg)](https://github.com/CiaNetIR/one-third/actions/workflows/pages.yml)

[![Release](https://github.com/CiaNetIR/one-third/actions/workflows/release.yml/badge.svg)](https://github.com/CiaNetIR/one-third/actions/workflows/release.yml)

AIR DOMINION is a flight game for Windows, Linux and iOS with a Persian interface. Fly a fighter, an airliner or a spaceplane over a map of Iran and up to a space station. Enemies exist in the combat mode only; every other flight is peaceful.

The game is written in Rust and draws with `wgpu` on DirectX 12 or Vulkan. Blender scripts build every 3D model. An earlier, simpler client runs in the browser.

## Download

Get the newest build from [Releases](https://github.com/CiaNetIR/one-third/releases/latest).

- **Windows 10 or 11:** run `AirDominion-v*-windows-x64.exe`. The program is not signed, so SmartScreen may ask first.
- **Linux Mint 22, Ubuntu 22.04 or newer:** make `AirDominion-v*-linux-x64` executable with `chmod +x` and run it. It needs glibc 2.35 and a Vulkan driver.
- **iPhone and iPad (beta):** the newest `v*-ios-beta*` prerelease under [Releases](https://github.com/CiaNetIR/one-third/releases) has an unsigned `.ipa` for iOS 16 or newer. Sign and install it with your own certificate, for example in Feather.

On a computer, the game is one file with everything inside. If the frame rate is low, reduce **وضوح تصویر** (3D resolution) in the menu. `air-dominion --help` lists the command line options.

## Features

- **Modes:** combat, open world, airliner and space mission.
- **Together:** up to eight players in the same Wi-Fi share one sky, on Windows, Linux and iOS.
- **World:** a map of Iran, 328 km wide, from real elevation data, with the Alborz, Damavand, the Zagros, the Caspian Sea and the Persian Gulf, eleven cities from Tehran to Bushehr, Yasuj and Dehdasht, Milad and Azadi towers, eleven airports and the training island.
- **Space:** the sky turns black and the Earth round on the way up, without a loading screen. Thrusters steer the spaceplane to the docking port.
- **Flight:** six degrees of freedom at 120 Hz, with aerodynamics from F-16 wind-tunnel tables (NASA TP-1538), stall and wave drag, fly-by-wire limits, landing gear, flaps and wheel brakes.
- **Combat:** a 20 mm cannon with a lead pipper, infrared and radar missiles with proportional navigation, seeker lock, flares and chaff, and a radar warning receiver.
- **Opponents:** computer pilots fly the same physics as you do. Waves grow and the pilots get more skilled.
- **Graphics:** 4K physically based materials, cascaded shadows, ambient occlusion, volumetric clouds, a simulated ocean, afterburner shock diamonds, vapour cones, wingtip vortices, bloom, motion blur, depth of field and ACES grading in HDR.
- **Detail that follows distance:** three levels for each aircraft, building and tree, instanced drawing, and culling by view, distance and terrain.
- **Views:** chase, cockpit with working displays, flyby and orbit.
- **Sound:** engines, weapons, warnings and explosions are synthesised while you play.

## Controls

| Action | Keyboard and mouse | Gamepad |
| --- | --- | --- |
| Pitch and roll | W S A D, arrow keys or mouse | Left stick |
| Rudder | Q E | Bumpers |
| Throttle | Shift up, Ctrl down | Triggers |
| Cannon | Space or left button | A |
| Launch missile | M or right button | B |
| Switch weapon | Tab | Y |
| Next target | T | X |
| Flares and chaff | X | Left stick click |
| Landing gear, flaps | G, F | D-pad up, left |
| Wheel brakes, airbrake | B, H | D-pad down |
| Camera, look around | V, hold C | Back |
| Mouse flight | N | — |
| Full screen, statistics | F11, F3 | — |
| Menu | Esc | Start |

On iPhone and iPad, the left thumb flies with a stick and the right thumb has the throttle lever and the weapons. The menu explains every button.

The browser client shows its own keys in its start menu.

## Play together on Wi-Fi

1. On every device, choose **بازی گروهی روی وای‌فای** (group game on Wi-Fi) in the main menu.
2. One player chooses **میزبانی بازی** (host), waits for the others and starts the flight.
3. The others pick the room from the list, or enter the address that the host sees on the screen. They can also join a flight that has already started.

Every friend has a marker with name and distance. Enemies, damage and scores belong to each player alone, so friends cannot shoot each other down.

If no room appears: allow the game in the Windows firewall for private networks, allow access to the local network on iOS, turn off VPNs, and check that the router lets its devices talk to each other. Guest networks often do not. The host uses UDP port 47890, the search 47891.

## Build and run

You need Rust 1.85 or newer from [rustup](https://rustup.rs) and Blender 4.3 with [Pillow](https://pypi.org/project/pillow/) in its Python. On Linux, also install `libasound2-dev`, `libudev-dev` and `pkg-config`.

```sh
git clone https://github.com/CiaNetIR/one-third.git
cd one-third
blender --background --factory-startup --python assets/scripts/generate_models.py
cargo run --release -p desktop-app
```

The models are generated once, which takes a few minutes. They are not stored in Git.

To put the program and its models into one file, run `air-dominion --pack <file>`.

### iOS app

On a Mac with Xcode, after generating the models:

```sh
rustup target add aarch64-apple-ios
python3 -m pip install pillow
bash crates/ios-app/build.sh device Payload
```

This makes `Payload/AirDominion.app` without a signature. Use `simulator` instead of `device`, and the target `aarch64-apple-ios-sim`, for the simulator.

### Browser client

It also needs [`wasm-pack`](https://github.com/drager/wasm-pack) and Node.js 22 or newer.

```sh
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

## Release and deploy

[`release.yml`](.github/workflows/release.yml) builds the models, packs them with the program into one file for each system, renders test pictures with those files and publishes a GitHub Release. Raise `version` in `Cargo.toml`, then run the workflow from the **Actions** tab or push a matching `v*` tag.

[`ios-beta.yml`](.github/workflows/ios-beta.yml) builds the unsigned iOS app, starts it in the simulator and publishes the `.ipa` as a prerelease. Run it from the **Actions** tab with the number of the beta.

[`pages.yml`](.github/workflows/pages.yml) builds the game and publishes it to GitHub Pages on every push to `main`. Turn it on once under **Settings → Pages → Build and deployment → Source: GitHub Actions**.

## Project layout

| Path | Contents |
| --- | --- |
| [`crates/flight-model`](crates/flight-model) | Rigid body, aerodynamics, flight control laws, atmosphere |
| [`crates/aircraft-systems`](crates/aircraft-systems) | Turbofan, fuel, system health and sensor interfaces |
| [`crates/combat`](crates/combat) | Cannon, missiles, seekers, countermeasures, computer pilots |
| [`crates/simulation`](crates/simulation) | Mission: aircraft, projectiles, Iran map, cities, space, waves, scoring |
| [`crates/desktop-app`](crates/desktop-app) | Windows and Linux client: graphics, HUD, menus, sound output, input. Also the shared game with touch controls |
| [`crates/ios-app`](crates/ios-app) | iOS app: C interface to the game, UIKit host, icon and build script |
| [`crates/web-bindings`](crates/web-bindings) | WebAssembly interface and input mapping |
| [`crates/renderer`](crates/renderer), [`crates/audio`](crates/audio), [`crates/ui`](crates/ui) | Platform-neutral camera frames, sound synthesis and HUD values |
| [`web`](web) | Three.js client: graphics, HUD, sound and controls |
| [`assets/scripts`](assets/scripts) | Blender scripts that generate the 3D models |
| [`tests`](tests) | Tests that span several crates |

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) explains the design.

## 3D models and data

Blender scripts in [`assets/scripts`](assets/scripts) model the aircraft, weapons, cockpit, airbase, space station, towers of Tehran and trees, build their levels of detail and paint their textures, so the project contains no third-party art. The browser client uses its own lighter models in [`web/assets`](web/assets).

The relief of Iran and the Earth comes from NOAA ETOPO; [`make_relief.py`](assets/scripts/make_relief.py) converts it. The text uses the [Vazirmatn](https://github.com/rastikerdar/vazirmatn) font under the SIL Open Font License.

The aircraft are fictional. The fighter's aerodynamics start from published wind-tunnel data for the F-16 and are adapted to a larger twin-engine fighter.

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) before you open a pull request. [AGENTS.md](AGENTS.md) describes who owns what, and [.agents/skills](.agents/skills) holds the working guides. Report vulnerabilities as described in [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE)
