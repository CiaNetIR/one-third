//! Pictures without a window: staged moments of real simulated flights.

use std::path::Path;

use audio::Synth;
use flight_model::FlightState;
use glam::{DQuat, DVec3, Vec3, dvec3, vec3};
use renderer::world_to_render;
use simulation::{Craft, Event, World, iran, terrain};

use crate::commands::Controls;
use crate::desktop::Options;
use crate::game::{Session, Start, View, look_along};
use crate::gpu::open_device;
use crate::lobby::Lobby;
use crate::menu::{Page, Screen, Settings};
use crate::mission::{Mission, Mode};
use crate::render::{Detail, Eye, Renderer, airbase_position};
use crate::splash::Splash;
use crate::touch::Flow;

const FRAME: f64 = 1.0 / 60.0;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Renders the requested scene into a PNG file.
pub(crate) fn run(options: &Options) -> Result<(), String> {
    let path = options
        .screenshot
        .as_ref()
        .ok_or("no file name was given")?;
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
    let (_, device, queue) = open_device(&instance, None)?;
    let target = crate::gpu::target(&device, options.size, FORMAT, 1, 1);
    let view = crate::gpu::view(&target);
    if options.scene.ends_with("loading") {
        let mut splash = Splash::new(&device, &queue, FORMAT);
        splash.draw(&device, &queue, &view, options.size, (0.64, 2.0));
        let pixels = read_back((&device, &queue), &target, options.size)?;
        return save(path, &pixels, options.size);
    }
    let mut session = stage(&options.scene, options.seed)?;
    let phone = options.scene.starts_with("touch");
    let detail = if phone {
        Detail::PHONE
    } else {
        Detail::DESKTOP
    };
    // A notch takes about an eighth of the height on both sides.
    let wide = options.size.0 > 2 * options.size.1;
    let notch = if wide {
        options.size.1 as f32 * 0.15
    } else {
        0.0
    };
    let mut flow = Flow::new(options.size, (notch, notch), options.seed);
    if phone && notch > 0.0 {
        // A home indicator takes about a twentieth of the height.
        flow.set_edges(0.0, options.size.1 as f32 * 0.055);
    }
    if options.scene == "touch-lan" {
        flow.show_lobby(Lobby::sample());
    } else if phone && options.scene != "touch-menu" {
        flow.play(std::mem::replace(&mut session, stage("menu", 1)?), 1.0);
    }
    let store = crate::assets::Store::open()?;
    let progress = crate::assets::Progress::default();
    let gpu = (device, queue);
    let mut renderer = Renderer::new(gpu, FORMAT, options.size, &store, detail, &progress)?;
    let picture = |session: &Session, flow: &Flow| {
        if phone {
            return flow.frame(options.size);
        }
        let plain = matches!(
            options.scene.as_str(),
            "forest"
                | "airbase"
                | "coast"
                | "lan"
                | "persepolis"
                | "harbour"
                | "mosque"
                | "terminal"
        );
        let mut frame = session.frame(options.size, !plain);
        if options.scene == "hangar" {
            let settings = Settings {
                difficulty: 1,
                scale: 1.0,
                mission: Mission {
                    fleet: Some(33),
                    ..Mission::default()
                },
            };
            let mut screen = Screen::new(Page::Hangar);
            screen.hangar = 33;
            screen.draw(&mut frame.overlay, options.size, &settings);
        }
        if options.scene == "menu" {
            let settings = Settings {
                difficulty: 1,
                scale: 1.0,
                mission: Mission::default(),
            };
            Screen::new(Page::Main).draw(&mut frame.overlay, options.size, &settings);
        }
        if options.scene == "lan" {
            let mission = Mission {
                mode: Mode::Open,
                airport: iran::AIRPORTS.len() - 1,
                ..Mission::default()
            };
            let settings = Settings {
                difficulty: 1,
                scale: 1.0,
                mission,
            };
            Lobby::sample().draw(&mut frame.overlay, options.size, &settings);
        }
        frame
    };
    // Two frames, because motion blur needs a previous camera.
    renderer.render(&picture(&session, &flow), &view, true);
    let controls = Controls {
        throttle: 1.0,
        ..Controls::default()
    };
    session.update(&controls, FRAME, &mut Synth::new(48_000.0));
    flow.update(FRAME, &mut Synth::new(48_000.0));
    renderer.render(&picture(&session, &flow), &view, true);
    if let Some(frames) = std::env::var("AIR_DOMINION_BENCH")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
    {
        // Mean time of a picture, from the first command to the last pixel.
        let mut synth = Synth::new(48_000.0);
        let mut spent = std::time::Duration::ZERO;
        for _ in 0..frames {
            session.update(&controls, FRAME, &mut synth);
            flow.update(FRAME, &mut synth);
            let frame = picture(&session, &flow);
            let begun = std::time::Instant::now();
            renderer.render(&frame, &view, false);
            let _ = renderer.device().poll(wgpu::PollType::Wait);
            spent += begun.elapsed();
        }
        crate::log(&format!(
            "{}: {:.1} ms per picture",
            options.scene,
            spent.as_secs_f64() * 1e3 / f64::from(frames.max(1))
        ));
    }
    let stats = renderer.stats;
    crate::log(&format!(
        "{}: {} draws, {:.2} M triangles, {} tiles, {} trees, {} culled",
        options.scene,
        stats.draws,
        stats.triangles as f64 / 1e6,
        stats.tiles,
        stats.trees,
        stats.culled
    ));
    let pixels = read_back((renderer.device(), renderer.queue()), &target, options.size)?;
    save(path, &pixels, options.size)
}

fn save(path: &Path, pixels: &[u8], (width, height): (u32, u32)) -> Result<(), String> {
    image::save_buffer(path, pixels, width, height, image::ExtendedColorType::Rgb8)
        .map_err(|error| format!("{}: {error}", path.display()))
}

fn read_back(
    (device, queue): (&wgpu::Device, &wgpu::Queue),
    texture: &wgpu::Texture,
    (width, height): (u32, u32),
) -> Result<Vec<u8>, String> {
    let stride = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("picture"),
        size: u64::from(stride) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: Some(height),
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    let (sender, receiver) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            // The receiver lives until the result arrives.
            let _ = sender.send(result);
        });
    device
        .poll(wgpu::PollType::Wait)
        .map_err(|error| error.to_string())?;
    receiver
        .recv()
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
    let data = buffer.slice(..).get_mapped_range();
    Ok(data
        .chunks_exact(stride as usize)
        .flat_map(|row| row[..width as usize * 4].chunks_exact(4))
        .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
        .collect())
}

/// Camera fixed at an offset from the aircraft, in its own frame.
fn watch(session: &Session, offset: Vec3, aim: Vec3, fov: f32) -> Eye {
    let state = session.world.player().state();
    let rotation = renderer::attitude_to_render(state.attitude);
    let at = world_to_render(state.position);
    let direction = rotation * (aim - offset);
    Eye {
        position: at + (rotation * offset).as_dvec3(),
        rotation: look_along(direction, Vec3::Y),
        fov,
    }
}

fn fixed(position: DVec3, target: DVec3, fov: f32) -> Eye {
    Eye {
        position,
        rotation: look_along((target - position).as_vec3(), Vec3::Y),
        fov,
    }
}

/// Runs a session while `pilot` returns commands.
fn fly(session: &mut Session, mut pilot: impl FnMut(&Session) -> Option<Controls>) {
    let mut synth = Synth::new(48_000.0);
    for _ in 0..60 * 120 {
        let Some(controls) = pilot(session) else {
            return;
        };
        session.update(&controls, FRAME, &mut synth);
    }
}

/// A peaceful flight that starts in the air at a place of the Iran map, given
/// its height over the ground, course in degrees and speed.
fn aloft(
    craft: Craft,
    (north, east): (f64, f64),
    height: f64,
    (course, speed): (f64, f64),
    seed: u32,
) -> Session {
    let north = iran::NORTH + north;
    let attitude = DQuat::from_rotation_z(f64::to_radians(course));
    let state = FlightState {
        position: dvec3(north, east, -terrain::height(north, east).max(0.0) - height),
        velocity: attitude * DVec3::X * speed,
        attitude,
        ..FlightState::default()
    };
    Session::with_world(World::free_at(craft, state, seed), Start::Air)
}

/// Commands that hold a bank and climb angle with full afterburner.
fn hold(session: &Session, bank: f64, climb: f64, throttle: f64) -> Controls {
    let player = session.world.player();
    let (_, pitch, roll) = crate::game::attitude(player);
    Controls {
        roll: ((bank - roll) * 1.6).clamp(-1.0, 1.0),
        pitch: ((climb - pitch) * 2.4 + bank.abs() * 0.35).clamp(-1.0, 1.0),
        throttle,
        ..Controls::default()
    }
}

/// An aircraft on the runway of Mehrabad.
fn parked(craft: Craft, seed: u32) -> Session {
    let world = World::free(craft, &iran::AIRPORTS[0], seed);
    Session::with_world(world, Start::Runway)
}

/// A camera in front of the three cars beside the aircraft, or behind them.
fn line_up(session: &mut Session, rear: bool) {
    let cars = session.world.cars();
    if cars.len() < 3 {
        return;
    }
    let middle = world_to_render(cars[1].pose.position);
    let ahead = world_to_render(cars[1].pose.attitude * DVec3::X);
    let right = world_to_render(cars[1].pose.attitude * DVec3::Y);
    let eye = if rear {
        middle - ahead * 7.0 + right * 5.2 + DVec3::Y * 2.0
    } else {
        middle + ahead * 7.0 + right * 5.4 + DVec3::Y * 1.7
    };
    session.fixed_eye = Some(fixed(eye, middle + DVec3::Y * 0.6, 0.72));
}

fn takeoff(session: &mut Session, height: f64) {
    fly(session, |s| {
        let player = s.world.player();
        let fast = player.air.true_airspeed > 80.0;
        let (_, pitch, _) = crate::game::attitude(player);
        (player.height() < height).then(|| Controls {
            throttle: 1.0,
            pitch: if fast {
                ((0.22 - pitch) * 3.0).clamp(-0.3, 0.55)
            } else {
                0.0
            },
            gear: s.gear_down && player.height() > 22.0,
            ..Controls::default()
        })
    });
}

fn stage(scene: &str, seed: u32) -> Result<Session, String> {
    let base = airbase_position();
    let mut session = match scene {
        "runway" | "takeoff" | "airbase" | "forest" | "touch" => {
            Session::new(seed, 0.4, Start::Runway)
        }
        "combat" => return Ok(combat(seed)),
        "touch-weapons" => aloft(
            Craft::Fighter,
            (-71_900.0, -39_300.0),
            520.0,
            (20.0, 210.0),
            seed,
        ),
        "burner" => aloft(
            Craft::Fighter,
            (-70_900.0, -40_600.0),
            330.0,
            (66.0, 250.0),
            seed,
        ),
        "livery" | "livery-airliner" | "livery-ship" => parked(
            match scene {
                "livery" => Craft::Fighter,
                "livery-airliner" => Craft::Airliner,
                _ => Craft::Spacecraft,
            },
            seed,
        ),
        "blast" | "cars" | "cars-rear" | "drive" | "touch-car" | "terminal" => {
            parked(Craft::Fighter, seed)
        }
        "persepolis" => aloft(
            Craft::Fighter,
            (-56_600.0, -7_500.0),
            160.0,
            (30.0, 150.0),
            seed,
        ),
        "mosque" => aloft(
            Craft::Fighter,
            (-59_600.0, -14_900.0),
            200.0,
            (30.0, 150.0),
            seed,
        ),
        "harbour" => aloft(
            Craft::Fighter,
            (-69_900.0, -40_400.0),
            260.0,
            (40.0, 150.0),
            seed,
        ),
        "tehran" => aloft(
            Craft::Airliner,
            (53_100.0, -30_100.0),
            230.0,
            (316.0, 130.0),
            seed,
        ),
        "damavand" => aloft(
            Craft::Fighter,
            (53_000.0, -19_000.0),
            1_900.0,
            (30.0, 240.0),
            seed,
        ),
        "bushehr" => aloft(
            Craft::Fighter,
            (-71_900.0, -39_300.0),
            420.0,
            (20.0, 180.0),
            seed,
        ),
        "yasuj" => aloft(
            Craft::Fighter,
            (-43_300.0, -31_600.0),
            520.0,
            (112.0, 180.0),
            seed,
        ),
        "dehdasht" => aloft(
            Craft::Airliner,
            (-43_700.0, -46_300.0),
            420.0,
            (42.0, 150.0),
            seed,
        ),
        "lan-flight" => aloft(
            Craft::Fighter,
            (-71_000.0, -40_300.0),
            520.0,
            (45.0, 180.0),
            seed,
        ),
        "airport" => Session::launch(
            &Mission {
                mode: Mode::Airliner,
                ..Mission::default()
            },
            seed,
            0.4,
        ),
        "lightspeed" | "touch-clean" => aloft(
            if scene == "lightspeed" {
                Craft::Spacecraft
            } else {
                Craft::Fighter
            },
            (20_000.0, -20_000.0),
            if scene == "lightspeed" {
                112_000.0
            } else {
                2_400.0
            },
            (0.0, 900.0),
            seed,
        ),
        "station" => {
            let mission = Mission {
                mode: Mode::Space,
                airborne: true,
                ..Mission::default()
            };
            Session::launch(&mission, seed, 0.4)
        }
        "edge" => aloft(
            Craft::Spacecraft,
            (20_000.0, -20_000.0),
            88_000.0,
            (0.0, 1_500.0),
            seed,
        ),
        "hangar" => {
            let mission = Mission {
                fleet: Some(33),
                ..Mission::default()
            };
            let mut session = Session::preview(&mission, seed);
            fly(&mut session, |s| (s.time() < 2.0).then(Controls::default));
            return Ok(session);
        }
        "wave1" | "race" => {
            let mission = Mission {
                mode: if scene == "race" {
                    Mode::Race
                } else {
                    Mode::Open
                },
                fleet: Some(if scene == "race" { 0 } else { 33 }),
                airborne: true,
                ..Mission::default()
            };
            Session::launch(&mission, seed, 0.4)
        }
        "menu" | "touch-menu" | "lan" | "touch-lan" => {
            let mut session = Session::preview(&Mission::default(), seed);
            fly(&mut session, |s| (s.time() < 4.0).then(Controls::default));
            return Ok(session);
        }
        _ => {
            let world = World::with_player(World::new(seed, 0.4).player().clone(), seed);
            Session::with_world(world, Start::Air)
        }
    };
    match scene {
        "runway" => {
            // Brakes on, full afterburner, just before the roll starts.
            fly(&mut session, |s| {
                (s.world.player().air.true_airspeed < 22.0).then(|| Controls {
                    throttle: 1.0,
                    ..Controls::default()
                })
            });
            session.fixed_eye = Some(watch(
                &session,
                vec3(-9.5, 0.4, 19.5),
                vec3(0.8, 0.5, 2.0),
                0.82,
            ));
        }
        "tehran" | "damavand" | "bushehr" | "yasuj" | "dehdasht" => {
            fly(&mut session, |s| {
                (s.time() < 1.5).then(|| hold(s, 0.0, 0.0, 0.6))
            });
        }
        "lan-flight" => {
            fly(&mut session, |s| {
                (s.time() < 1.5).then(|| hold(s, 0.0, 0.0, 0.6))
            });
            // Two made-up friends in formation.
            let own = *session.world.player().state();
            let friend = |craft, offset: DVec3| {
                let mut state = session.state(false);
                state.craft = craft;
                state.flight.position = own.position + own.attitude * offset;
                state
            };
            let states = [
                (1, "شاهین", friend(Craft::Fighter, dvec3(38.0, 24.0, -3.0))),
                (
                    2,
                    "سیمرغ",
                    friend(Craft::Airliner, dvec3(170.0, -75.0, -14.0)),
                ),
            ];
            for _ in 0..90 {
                session.friends.follow(&states, FRAME);
            }
        }
        "edge" => fly(&mut session, |s| (s.time() < 1.5).then(Controls::default)),
        "lightspeed" => fly(&mut session, |s| {
            (s.time() < 7.0).then(|| Controls {
                warp: (0.2..0.2 + FRAME).contains(&s.time()),
                throttle: 1.0,
                ..Controls::default()
            })
        }),
        "touch-clean" => fly(&mut session, |s| {
            (s.time() < 2.0).then(|| Controls {
                throttle: 1.0,
                ..Controls::default()
            })
        }),
        "airport" => {
            fly(&mut session, |s| (s.time() < 1.0).then(Controls::default));
            session.fixed_eye = Some(watch(
                &session,
                vec3(-34.0, 5.0, -44.0),
                vec3(6.0, 2.0, 4.0),
                0.8,
            ));
        }
        "station" => {
            fly(&mut session, |s| (s.time() < 34.0).then(Controls::default));
            let ship = world_to_render(session.world.player().state().position);
            let port = world_to_render(simulation::space::STATION);
            let eye = ship + dvec3(-22.0, 13.0, 34.0);
            session.fixed_eye = Some(fixed(eye, port.lerp(ship, 0.55) - DVec3::Y * 14.0, 0.95));
        }
        "touch-weapons" => {
            fly(&mut session, |s| {
                (s.time() < 2.2).then(|| Controls {
                    gun: s.time() > 1.6,
                    missile: (1.2..1.22).contains(&s.time()),
                    flares: s.time() > 1.5,
                    ..hold(s, 0.10, 0.02, 0.75)
                })
            });
        }
        "burner" => {
            fly(&mut session, |s| {
                (s.time() < 4.0).then(|| hold(s, 0.0, 0.03, 1.0))
            });
            session.fixed_eye = Some(watch(
                &session,
                vec3(-9.5, 3.4, 23.0),
                vec3(1.0, 0.2, 7.5),
                0.80,
            ));
        }
        "livery" | "livery-airliner" | "livery-ship" => {
            fly(&mut session, |s| (s.time() < 1.5).then(Controls::default));
            let (eye, aim, fov) = match scene {
                "livery" => (vec3(-7.5, 2.6, 10.5), vec3(-0.4, 0.75, 1.5), 0.72),
                "livery-airliner" => (vec3(-30.0, 3.0, -24.0), vec3(0.0, 1.5, 0.5), 0.66),
                _ => (vec3(-15.0, 3.6, -11.0), vec3(0.0, 0.2, 0.8), 0.72),
            };
            session.fixed_eye = Some(watch(&session, eye, aim, fov));
        }
        "blast" => {
            fly(&mut session, |s| (s.time() < 1.0).then(Controls::default));
            let at = world_to_render(session.world.player().state().position);
            let forward = world_to_render(session.world.player().state().forward());
            let spot = at + forward * 120.0 + DVec3::Y * 7.0;
            session.effects.explosion(spot, Vec3::ZERO, 1.6);
            for _ in 0..42 {
                session.effects.step(FRAME as f32);
            }
            session.fixed_eye = Some(fixed(at + DVec3::Y * 4.0 - forward * 6.0, spot, 0.8));
        }
        "terminal" => {
            let airport = &iran::AIRPORTS[0];
            let ((along, across), _) = simulation::TERMINAL;
            let point = |along: f64, across: f64, up: f64| {
                let (north, east) = airport.world(along, across);
                dvec3(east, airport.elevation() + up, -north)
            };
            session.fixed_eye = Some(fixed(
                point(along - 175.0, across - 120.0, 26.0),
                point(along, across, 8.0),
                0.85,
            ));
        }
        "cars" | "cars-rear" => {
            fly(&mut session, |s| (s.time() < 1.0).then(Controls::default));
            line_up(&mut session, scene == "cars-rear");
        }
        "drive" | "touch-car" => {
            fly(&mut session, |s| {
                (s.time() < 7.0).then(|| Controls {
                    enter: (1.0..1.0 + FRAME).contains(&s.time()),
                    drive: simulation::DriveInput {
                        throttle: 1.0,
                        steer: if s.time() > 6.2 { -0.35 } else { 0.0 },
                        next: (1.5..1.5 + 2.0 * FRAME).contains(&s.time()),
                        ..simulation::DriveInput::default()
                    },
                    ..Controls::default()
                })
            });
        }
        "persepolis" => {
            let p = iran::PERSEPOLIS;
            let ground = terrain::height(p.north, p.east);
            let eye = dvec3(p.east - 215.0, ground + 62.0, -p.north + 190.0);
            let aim = dvec3(p.east, ground + 10.0, -p.north + 10.0);
            session.fixed_eye = Some(fixed(eye, aim, 0.75));
        }
        "harbour" => {
            let p = iran::HARBOUR;
            let eye = dvec3(p.east - 165.0, 46.0, -p.north - 20.0);
            let aim = dvec3(p.east + 20.0, 4.0, -p.north - 10.0);
            session.fixed_eye = Some(fixed(eye, aim, 0.85));
        }
        "mosque" => {
            let (north, east) = iran::mosque(&iran::CITIES[4]);
            let ground = terrain::height(north, east);
            let eye = dvec3(east - 42.0, ground + 34.0, -north + 88.0);
            let aim = dvec3(east, ground + 13.0, -north - 4.0);
            session.fixed_eye = Some(fixed(eye, aim, 0.85));
        }
        "takeoff" | "touch" => takeoff(&mut session, 12.0),
        "airbase" => {
            let eye = base + dvec3(-420.0, 120.0, 900.0);
            session.fixed_eye = Some(fixed(eye, base + dvec3(120.0, 0.0, 0.0), 0.8));
        }
        "forest" => {
            let spot = base + dvec3(620.0, 0.0, -300.0);
            let ground = simulation::terrain::height(-spot.z, spot.x);
            let eye = dvec3(spot.x, ground + 9.0, spot.z);
            session.fixed_eye = Some(fixed(eye, eye + dvec3(300.0, -8.0, -420.0), 0.85));
        }
        "afterburner" => {
            fly(&mut session, |s| {
                let state = s.world.player().state();
                let low = state.altitude() < 380.0;
                let sea = simulation::terrain::height(state.position.x, state.position.y) < -25.0;
                (s.time() < 60.0 && !(low && sea && s.world.player().air.mach > 1.07))
                    .then(|| hold(s, 0.0, if low { 0.03 } else { -0.35 }, 1.0))
            });
            session.fixed_eye = Some(watch(
                &session,
                vec3(-11.0, 4.2, 22.5),
                vec3(0.6, 0.0, 5.0),
                0.80,
            ));
        }
        "vapour" => {
            fly(&mut session, |s| {
                let player = s.world.player();
                let low = player.state().altitude() < 420.0;
                let mach = player.air.mach;
                (s.time() < 100.0 && !(low && (0.985..1.01).contains(&mach))).then(|| {
                    let climb = if low { 0.05 } else { -0.35 };
                    hold(s, 0.0, climb, if mach > 1.0 { 0.55 } else { 1.0 })
                })
            });
            session.fixed_eye = Some(watch(
                &session,
                vec3(-24.0, 3.0, -9.0),
                vec3(0.0, 0.0, 2.5),
                0.75,
            ));
        }
        "cockpit" | "touch-cockpit" => {
            session.view = View::Cockpit;
            session.world = World::new(seed, 0.4);
            fly(&mut session, |s| {
                (s.time() < 3.0).then(|| hold(s, 0.12, 0.0, 0.8))
            });
        }
        "coast" => {
            let eye = base + dvec3(1_500.0, 330.0, -4_300.0);
            session.fixed_eye = Some(fixed(eye, base + dvec3(100.0, 0.0, 0.0), 0.8));
        }
        "wave1" => {
            fly(&mut session, |s| {
                (s.time() < 2.0).then(|| hold(s, 0.25, 0.05, 1.0))
            });
            session.fixed_eye = Some(watch(
                &session,
                vec3(-16.0, 5.0, -24.0),
                vec3(0.0, 0.0, 0.0),
                0.8,
            ));
        }
        "race" => {
            fly(&mut session, |s| {
                (s.time() < 3.0).then(|| hold(s, 0.0, 0.0, 1.0))
            });
            session.messages.clear();
            session.announce("به برج آزادی رسیدید");
        }
        _ => return Err(format!("there is no scene named {scene}")),
    }
    // Let the fixed camera take effect before the first frame.
    let throttle = 1.0;
    let controls = Controls {
        throttle,
        ..Controls::default()
    };
    session.update(&controls, 0.0, &mut Synth::new(48_000.0));
    Ok(session)
}

/// Finds a dramatic moment in dogfights flown by the computer pilot.
fn combat(seed: u32) -> Session {
    let start = |seed: u32| {
        let mut world = World::new(seed, 0.6);
        world.set_autopilot(true);
        Session::with_world(world, Start::Air)
    };
    // First pass: score every step. Second pass: stop at the best one.
    let (score, seed, time) = (seed..seed + 24)
        .map(|seed| {
            let (score, time) = highlight(start(seed).world);
            (score, seed, time)
        })
        .fold((f64::MIN, seed, 1.0), |a, b| if b.0 > a.0 { b } else { a });
    let mut session = start(seed);
    fly(&mut session, |s| {
        (s.world.time() < time).then(Controls::default)
    });
    crate::log(&format!(
        "combat: seed {seed}, score {score:.2} at {time:.1} s"
    ));
    session
}

/// Score and time of the best picture in one fight.
fn highlight(mut world: World) -> (f64, f64) {
    let input = simulation::PlayerInput::default();
    let mut best = (f64::MIN, 1.0);
    let mut blast: Option<(f64, DVec3, f64)> = None;
    for _ in 0..120 * 80 {
        world.step(&input, flight_model::FIXED_TIMESTEP);
        for event in world.drain_events() {
            if let Event::Explosion { position, size, .. } = event {
                blast = Some((world.time(), position, size));
            }
        }
        let player = world.player();
        if !player.is_alive() {
            break;
        }
        let state = player.state();
        let ahead = |position: DVec3| {
            let offset = position - state.position;
            (
                state.forward().dot(offset.normalize_or_zero()),
                offset.length(),
            )
        };
        let mut score = 0.0;
        if let Some((time, position, size)) = blast {
            let (angle, distance) = ahead(position);
            let age = world.time() - time;
            if angle > 0.94 && (0.12..0.7).contains(&age) && (60.0..900.0).contains(&distance) {
                score += 3.0 + size + 500.0 / distance.max(150.0);
            }
        }
        for jet in world.jets().iter().skip(1) {
            let (angle, distance) = ahead(jet.state().position);
            if angle > 0.95 && distance < 700.0 {
                score += 1.0 + 150.0 / distance.max(100.0);
            }
        }
        score += if player.gun.is_firing() { 1.5 } else { 0.0 };
        score += player.engine.reheat() * 4.0;
        score += (world.missiles().len() as f64 * 0.4).min(1.2);
        // Low flight shows more scenery.
        score += (1.0 - state.altitude() / 4_000.0).max(0.0) * 1.5;
        if score > best.0 {
            best = (score, world.time());
        }
    }
    best
}
