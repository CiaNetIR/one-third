//! The playable game as seen from JavaScript.
//!
//! Snapshots are flat `f32` arrays in the render frame: +X east, +Y up and -Z
//! north, in metres. `web/js/sim.js` holds the matching field offsets.

use aircraft_systems::{EngineMode, FuelSystem, Powerplant, SystemsSnapshot};
use audio::{EngineMix, EngineSound};
use combat::{LockState, Weapon, WeaponKind};
use flight_model::{ControlInputs, FIXED_TIMESTEP, STANDARD_GRAVITY, condensation};
use glam::{DQuat, DVec3};
use simulation::{
    Event, HitKind, Jet, JetStatus, PlayerInput, RadarWarning, STRUCTURE, Stage, Team, World,
    terrain,
};
use ui::HudTelemetry;
use wasm_bindgen::prelude::*;

use crate::FixedTimestep;

/// Button bits accepted by [`Game::advance`].
mod button {
    pub const GUN: u32 = 1;
    pub const MISSILE: u32 = 2;
    pub const FLARES: u32 = 4;
    pub const NEXT_TARGET: u32 = 8;
    pub const SWITCH_WEAPON: u32 = 16;
    pub const AIRBRAKE: u32 = 32;
    pub const GEAR: u32 = 64;
    pub const FLAPS: u32 = 128;
    pub const BRAKES: u32 = 256;
}

/// One mission with its clock.
#[wasm_bindgen]
pub struct Game {
    world: World,
    clock: FixedTimestep,
    blend: f64,
    events: Vec<f32>,
    gear_down: bool,
    flaps_down: bool,
}

#[wasm_bindgen]
impl Game {
    /// Starts a mission. With `demo`, a computer pilot flies the player's jet.
    /// With `runway`, the mission starts on the airbase instead of in the air.
    #[wasm_bindgen(constructor)]
    pub fn new(seed: u32, difficulty: f64, demo: bool, runway: bool) -> Self {
        let runway = runway && !demo;
        let mut world = if runway {
            World::scramble(seed, difficulty)
        } else {
            World::new(seed, difficulty)
        };
        world.set_autopilot(demo);
        Self {
            world,
            clock: FixedTimestep::default(),
            blend: 0.0,
            events: Vec::new(),
            gear_down: runway,
            flaps_down: runway,
        }
    }

    /// Runs the simulation for `frame_time` seconds and returns the step count.
    ///
    /// `pressed` holds buttons that went down since the last call and `held`
    /// those that are down now.
    #[allow(clippy::too_many_arguments)]
    pub fn advance(
        &mut self,
        frame_time: f64,
        pitch: f64,
        roll: f64,
        yaw: f64,
        throttle: f64,
        pressed: u32,
        held: u32,
    ) -> u32 {
        let plan = self.clock.advance(frame_time);
        self.gear_down ^= pressed & button::GEAR != 0;
        self.flaps_down ^= pressed & button::FLAPS != 0;
        if self.world.player().on_ground() {
            self.gear_down = true;
        }
        let mut input = PlayerInput {
            controls: ControlInputs {
                pitch,
                roll,
                yaw,
                throttle,
                airbrake: f64::from(u8::from(held & button::AIRBRAKE != 0)),
                flaps: f64::from(u8::from(self.flaps_down)),
                gear: f64::from(u8::from(self.gear_down)),
                brakes: f64::from(u8::from(held & button::BRAKES != 0)),
            }
            .sanitized(),
            fire_gun: held & button::GUN != 0,
            fire_missile: pressed & button::MISSILE != 0,
            flares: (held | pressed) & button::FLARES != 0,
            next_target: pressed & button::NEXT_TARGET != 0,
            switch_weapon: pressed & button::SWITCH_WEAPON != 0,
            ..PlayerInput::default()
        };
        for _ in 0..plan.steps {
            self.world.step(&input, FIXED_TIMESTEP);
            // A press acts once, however many steps the frame needs.
            input.fire_missile = false;
            input.next_target = false;
            input.switch_weapon = false;
        }
        for event in self.world.drain_events() {
            self.events.extend(encode(&event));
        }
        self.blend = plan.interpolation;
        plan.steps
    }

    /// Drops accumulated time after a pause.
    #[wasm_bindgen(js_name = resetClock)]
    pub fn reset_clock(&mut self) {
        self.clock.reset();
    }

    /// Takes the events since the last call, ten values each:
    /// kind, x, y, z, a, b, c, vx, vy, vz.
    #[wasm_bindgen(js_name = takeEvents)]
    pub fn take_events(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.events)
    }

    /// All aircraft, 20 values each; the player is first.
    pub fn jets(&self) -> Vec<f32> {
        self.world
            .jets()
            .iter()
            .flat_map(|jet| self.encode_jet(jet))
            .collect()
    }

    /// Missiles in flight, 10 values each:
    /// id, x, y, z, vx, vy, vz, burning, hostile, homing on the player.
    pub fn missiles(&self) -> Vec<f32> {
        let back = (1.0 - self.blend) * FIXED_TIMESTEP;
        let player = self.world.player().id;
        self.world
            .missiles()
            .iter()
            .flat_map(|(id, missile)| {
                let body = &missile.body;
                let p = render(body.position - body.velocity * back);
                let v = render(body.velocity);
                [
                    id.0 as f32,
                    p[0],
                    p[1],
                    p[2],
                    v[0],
                    v[1],
                    v[2],
                    flag(missile.is_burning()),
                    flag(missile.shooter != player),
                    flag(missile.target == Some(player)),
                ]
            })
            .collect()
    }

    /// Tracer rounds in flight, 7 values each: x, y, z, vx, vy, vz, hostile.
    pub fn tracers(&self) -> Vec<f32> {
        let back = (1.0 - self.blend) * FIXED_TIMESTEP;
        self.world
            .bullets()
            .iter()
            .filter(|bullet| bullet.tracer)
            .flat_map(|bullet| {
                let p = render(bullet.body.position - bullet.body.velocity * back);
                let v = render(bullet.body.velocity);
                [
                    p[0],
                    p[1],
                    p[2],
                    v[0],
                    v[1],
                    v[2],
                    flag(bullet.team == Team::Red),
                ]
            })
            .collect()
    }

    /// Burning countermeasures, 5 values each: id, x, y, z, age.
    pub fn flares(&self) -> Vec<f32> {
        self.world
            .flares()
            .iter()
            .flat_map(|flare| {
                let p = render(flare.body.position);
                [flare.id.0 as f32, p[0], p[1], p[2], flare.age as f32]
            })
            .collect()
    }

    /// Player instruments. See `HUD` in `web/js/sim.js` for the layout.
    pub fn hud(&self) -> Vec<f32> {
        let world = &self.world;
        let player = world.player();
        let state = player.state();
        let systems = SystemsSnapshot {
            fuel_remaining: player.fuel.remaining(),
            fuel_capacity: player.fuel.capacity(),
            ..SystemsSnapshot::default()
        };
        let telemetry = HudTelemetry::new(
            state,
            &player.air,
            &systems,
            DVec3::Z * -player.load_factor * STANDARD_GRAVITY,
        );
        let (lock, progress) = match player.lock.state() {
            LockState::Searching => (0.0, 0.0),
            LockState::Acquiring(progress) => (1.0, progress),
            LockState::Locked => (2.0, 1.0),
        };
        let target = player
            .target
            .and_then(|id| world.jets().iter().find(|jet| jet.id == id));
        let (target_id, range, closure) = target.map_or((-1.0, 0.0, 0.0), |jet| {
            let offset = jet.state().position - state.position;
            let range = offset.length().max(1.0);
            let closure = -(jet.state().velocity - state.velocity).dot(offset) / range;
            (f64::from(jet.id.0), range, closure)
        });
        let solution = world.gun_solution();
        let lead = render(solution.map_or(DVec3::ZERO, |s| s.direction));
        let (warning, bearing, missile_range) = match world.radar_warning() {
            RadarWarning::Quiet => (0.0, 0.0, 0.0),
            RadarWarning::Searched => (1.0, 0.0, 0.0),
            RadarWarning::Locked => (2.0, 0.0, 0.0),
            RadarWarning::Missile { direction, range } => {
                let body = state.attitude.conjugate() * direction;
                (3.0, body.y.atan2(body.x), range)
            }
        };
        let (stage, stage_time) = match world.stage() {
            Stage::Fighting => (0.0, 0.0),
            Stage::Intermission(left) => (1.0, left),
            Stage::GameOver(since) => (2.0, since),
            Stage::Scramble => (3.0, 0.0),
            Stage::Free => (4.0, 0.0),
        };
        let mix = EngineMix::new(&EngineSound {
            spool: player.engine.state().spool,
            afterburner: player.engine.state().mode == EngineMode::Afterburner,
            dynamic_pressure: player.air.dynamic_pressure,
        });
        let ground = terrain::surface(state.position.x, state.position.y);
        let count = |value: u32| f64::from(value);
        let values = [
            telemetry.airspeed_knots,
            telemetry.mach,
            telemetry.altitude_feet,
            telemetry.vertical_speed_fpm,
            telemetry.heading_degrees,
            telemetry.pitch_degrees,
            telemetry.roll_degrees,
            telemetry.angle_of_attack_degrees,
            telemetry.load_factor,
            telemetry.fuel_fraction,
            player.controls.throttle,
            player.engine.reheat(),
            player.engine.state().spool,
            player.structure / STRUCTURE,
            count(player.gun.remaining()),
            count(player.infrared),
            count(player.radar),
            count(player.flares),
            f64::from(u8::from(player.selected == WeaponKind::RadarMissile)),
            lock,
            progress,
            target_id,
            range,
            closure,
            f64::from(lead[0]),
            f64::from(lead[1]),
            f64::from(lead[2]),
            solution.map_or(0.0, |s| s.range.max(1.0)),
            count(world.score()),
            count(world.wave()),
            count(world.kills()),
            world.bandits_left() as f64,
            warning,
            bearing,
            missile_range,
            count(world.warnings()),
            f64::from(u8::from(player.gun.is_firing())),
            state.altitude() - ground,
            stage,
            stage_time,
            player.air.sideslip.to_degrees(),
            world.time(),
            mix.whine_frequency,
            mix.whine_gain,
            mix.roar_cutoff,
            mix.roar_gain,
            mix.rumble_gain,
            mix.wind_gain,
            player.gear.extension(),
            player.surfaces.position().flaps,
            f64::from(u8::from(player.on_ground())),
            condensation::vapour_cone(&player.air),
            player.controls.brakes,
        ];
        values.iter().map(|value| *value as f32).collect()
    }

    fn encode_jet(&self, jet: &Jet) -> [f32; 20] {
        let (from, to) = (&jet.previous, jet.state());
        let position = render(from.position.lerp(to.position, self.blend));
        let attitude = render_attitude(from.attitude.slerp(to.attitude, self.blend));
        let velocity = render(to.velocity);
        let status = match jet.status {
            JetStatus::Alive => 0.0,
            JetStatus::Falling(_) => 1.0,
            JetStatus::Destroyed => 2.0,
        };
        [
            jet.id.0 as f32,
            flag(jet.team == Team::Red),
            status,
            position[0],
            position[1],
            position[2],
            attitude[0],
            attitude[1],
            attitude[2],
            attitude[3],
            velocity[0],
            velocity[1],
            velocity[2],
            jet.engine.state().spool as f32,
            jet.engine.reheat() as f32,
            (jet.structure / STRUCTURE) as f32,
            jet.load_factor as f32,
            jet.air.angle_of_attack as f32,
            flag(jet.gun.is_firing()),
            jet.air.mach as f32,
        ]
    }
}

/// Samples a square grid of terrain heights for a mesh tile.
///
/// `x0` and `z0` are the render-frame corner, `step` the spacing in metres and
/// `count` the number of samples per side. Rows run along +Z.
#[wasm_bindgen(js_name = terrainGrid)]
pub fn terrain_grid(x0: f64, z0: f64, step: f64, count: u32) -> Vec<f32> {
    (0..count)
        .flat_map(|row| {
            let north = -(z0 + f64::from(row) * step);
            (0..count)
                .map(move |column| terrain::height(north, x0 + f64::from(column) * step) as f32)
        })
        .collect()
}

/// Converts a NED vector to the render frame.
fn render(v: DVec3) -> [f32; 3] {
    [v.y as f32, -v.z as f32, -v.x as f32]
}

/// Converts a body-to-NED attitude to the render frame.
///
/// The change of basis is a proper rotation that applies to body and world
/// axes alike, so only the vector part of the quaternion changes.
fn render_attitude(q: DQuat) -> [f32; 4] {
    let v = render(DVec3::new(q.x, q.y, q.z));
    [v[0], v[1], v[2], q.w as f32]
}

fn flag(value: bool) -> f32 {
    f32::from(u8::from(value))
}

fn kind_code(kind: HitKind) -> f32 {
    match kind {
        HitKind::Gun => 0.0,
        HitKind::Missile => 1.0,
        HitKind::Ground => 2.0,
    }
}

fn encode(event: &Event) -> [f32; 10] {
    let (code, position, extra, velocity) = match *event {
        Event::Hit {
            position,
            victim,
            shooter,
            kind,
        } => (
            1.0,
            position,
            [victim.0 as f32, shooter.0 as f32, kind_code(kind)],
            DVec3::ZERO,
        ),
        Event::Explosion {
            position,
            velocity,
            size,
        } => (2.0, position, [size as f32, 0.0, 0.0], velocity),
        Event::Impact { position, water } => (3.0, position, [flag(water), 0.0, 0.0], DVec3::ZERO),
        Event::Launch {
            position,
            shooter,
            radar,
        } => (
            4.0,
            position,
            [shooter.0 as f32, flag(radar), 0.0],
            DVec3::ZERO,
        ),
        Event::Flare { position, owner } => {
            (5.0, position, [owner.0 as f32, 0.0, 0.0], DVec3::ZERO)
        }
        Event::Decoyed { position, target } => {
            (6.0, position, [target.0 as f32, 0.0, 0.0], DVec3::ZERO)
        }
        Event::Kill {
            position,
            victim,
            shooter,
            kind,
        } => (
            7.0,
            position,
            [victim.0 as f32, shooter.0 as f32, kind_code(kind)],
            DVec3::ZERO,
        ),
        Event::Touchdown {
            position,
            sink_rate,
        } => (9.0, position, [sink_rate as f32, 0.0, 0.0], DVec3::ZERO),
        Event::Gear { down } => (10.0, DVec3::ZERO, [flag(down), 0.0, 0.0], DVec3::ZERO),
        // The browser client has no peaceful mode and ignores these.
        Event::Docked
        | Event::Space { .. }
        | Event::Landmark { .. }
        | Event::Rearmed
        | Event::EnteredCar { .. }
        | Event::LeftCar
        | Event::MustStop
        | Event::Bump { .. } => (12.0, DVec3::ZERO, [0.0; 3], DVec3::ZERO),
        Event::Serviced => (11.0, DVec3::ZERO, [0.0; 3], DVec3::ZERO),
        Event::Wave { number } => (8.0, DVec3::ZERO, [number as f32, 0.0, 0.0], DVec3::ZERO),
    };
    let (p, v) = (render(position), render(velocity));
    [
        code, p[0], p[1], p[2], extra[0], extra[1], extra[2], v[0], v[1], v[2],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use flight_model::attitude;

    #[test]
    fn attitudes_and_vectors_use_the_same_basis() {
        let q = attitude::from_heading_pitch_roll(1.1, 0.4, -0.7);
        let [x, y, z, w] = render_attitude(q);
        let render_q = DQuat::from_xyzw(x.into(), y.into(), z.into(), w.into());
        // The nose is -Z in the model and +X in the body frame.
        for (model, body) in [
            (-DVec3::Z, DVec3::X),
            (DVec3::X, DVec3::Y),
            (DVec3::Y, -DVec3::Z),
        ] {
            let expected = render(q * body);
            let actual = render_q * model;
            assert!((actual.x - f64::from(expected[0])).abs() < 1e-5);
            assert!((actual.y - f64::from(expected[1])).abs() < 1e-5);
            assert!((actual.z - f64::from(expected[2])).abs() < 1e-5);
        }
    }

    #[test]
    fn snapshots_have_the_documented_strides() {
        let mut game = Game::new(3, 0.5, false, false);
        assert_eq!(game.advance(0.1, 0.0, 0.0, 0.0, 0.8, 0, button::GUN), 12);
        assert_eq!(game.jets().len(), 4 * 20);
        assert_eq!(game.hud().len(), 53);
        game.advance(0.25, 0.0, 0.0, 0.0, 0.8, button::FLARES, button::GUN);
        game.advance(0.25, 0.0, 0.0, 0.0, 0.8, 0, button::GUN);
        assert_eq!(game.flares().len() % 5, 0);
        assert!(!game.tracers().is_empty() && game.tracers().len() % 7 == 0);
        let events = game.take_events();
        assert!(!events.is_empty() && events.len() % 10 == 0);
        assert!(game.take_events().is_empty());
        assert!(game.hud()[14] < 900.0, "rounds were fired");
    }

    #[test]
    fn a_runway_start_keeps_the_gear_down_until_airborne() {
        let mut game = Game::new(3, 0.5, false, true);
        game.advance(0.2, 0.0, 0.0, 0.0, 0.0, button::GEAR, 0);
        let hud = game.hud();
        assert_eq!((hud[38], hud[48], hud[50]), (3.0, 1.0, 1.0));
        assert_eq!(game.jets().len(), 20, "no bandits yet");
    }

    #[test]
    fn terrain_grid_matches_the_simulation() {
        let grid = terrain_grid(1_000.0, -2_000.0, 50.0, 3);
        assert_eq!(grid.len(), 9);
        let expected = terrain::height(2_000.0 - 50.0, 1_000.0 + 100.0) as f32;
        assert_eq!(grid[5], expected);
    }
}
