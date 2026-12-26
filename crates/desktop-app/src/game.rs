//! One mission: simulation clock, cameras, effects and sound cues.

use aircraft_systems::{Plume, Powerplant};
use audio::{Shot, Synth, SynthInput};
use combat::LockState;
use flight_model::{ControlInputs, EntityId, FIXED_TIMESTEP, STANDARD_GRAVITY, condensation};
use glam::{DVec3, EulerRot, Quat, Vec3, dvec3, vec3};
use renderer::{attitude_to_render, world_to_render};
use simulation::{
    Event, HitKind, Jet, JetStatus, PlayerInput, RadarWarning, Stage, Team, World, terrain,
};

use crate::commands::Controls;
use crate::effects::{self, Effects, Trail};
use crate::hud;
use crate::overlay::{AMBER, Canvas, Color, GREEN, Margins, RED, WHITE};
use crate::render::{Draw, Eye, Flash, Frame, Jetstream, ModelId, Motion, along};

/// Pilot's eye in the player model.
const PILOT_EYE: Vec3 = vec3(0.0, 1.12, -5.25);

/// Camera positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum View {
    Chase,
    Cockpit,
    Flyby,
    Orbit,
}

/// Where a mission begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Start {
    Runway,
    Air,
    /// A computer pilot flies, behind the menu.
    Demo,
}

/// Line of text that fades out.
#[derive(Debug, Clone)]
pub(crate) struct Message {
    pub(crate) text: String,
    pub(crate) color: Color,
    pub(crate) left: f32,
}

/// A running mission.
pub(crate) struct Session {
    pub(crate) world: World,
    pub(crate) view: View,
    pub(crate) messages: Vec<Message>,
    /// Time left for the hit marker.
    pub(crate) hit_marker: f32,
    pub(crate) gear_down: bool,
    pub(crate) flaps_down: bool,
    /// Set when the game is played on a touch screen.
    pub(crate) touch: Option<Margins>,
    /// Camera set from outside, for screenshots.
    pub(crate) fixed_eye: Option<Eye>,
    start: Start,
    accumulator: f64,
    effects: Effects,
    chase: Quat,
    look: (f32, f32),
    shake: f32,
    zoom: f32,
    flyby: DVec3,
    last_eye: Eye,
    time: f64,
}

/// Rotation of a camera that looks along a direction.
pub(crate) fn look_along(direction: Vec3, up: Vec3) -> Quat {
    let z = -direction.normalize_or(Vec3::NEG_Z);
    let x = up.cross(z).normalize_or(Vec3::X);
    Quat::from_mat3(&glam::Mat3::from_cols(x, z.cross(x), z))
}

fn ground_at(position: DVec3) -> f64 {
    terrain::surface(-position.z, position.x)
}

impl Session {
    pub(crate) fn new(seed: u32, difficulty: f64, start: Start) -> Self {
        let mut world = match start {
            Start::Runway => World::scramble(seed, difficulty),
            _ => World::new(seed, difficulty),
        };
        world.set_autopilot(start == Start::Demo);
        Self::with_world(world, start)
    }

    /// Wraps an existing world.
    pub(crate) fn with_world(world: World, start: Start) -> Self {
        let state = *world.player().state();
        let chase = attitude_to_render(state.attitude);
        let position = world_to_render(state.position);
        let mut session = Self {
            world,
            view: if start == Start::Demo {
                View::Orbit
            } else {
                View::Chase
            },
            messages: Vec::new(),
            hit_marker: 0.0,
            gear_down: start == Start::Runway,
            flaps_down: start == Start::Runway,
            touch: None,
            fixed_eye: None,
            start,
            accumulator: 0.0,
            effects: Effects::new(),
            chase,
            look: (0.0, 0.0),
            shake: 0.0,
            zoom: 0.92,
            flyby: position,
            last_eye: Eye {
                position,
                rotation: chase,
                fov: 0.92,
            },
            time: 0.0,
        };
        if start == Start::Runway {
            session.say("READY ON RUNWAY 36", GREEN);
        }
        session
    }

    fn say(&mut self, text: &str, color: Color) {
        self.messages.push(Message {
            text: text.to_owned(),
            color,
            left: 3.6,
        });
        if self.messages.len() > 4 {
            self.messages.remove(0);
        }
    }

    /// Position and rotation between the last two simulation steps.
    fn pose(&self, jet: &Jet) -> (DVec3, Quat) {
        let blend = self.accumulator / FIXED_TIMESTEP;
        let (from, to) = (&jet.previous, jet.state());
        (
            world_to_render(from.position.lerp(to.position, blend)),
            attitude_to_render(from.attitude.slerp(to.attitude, blend)),
        )
    }

    /// Advances the mission by the time of one frame.
    pub(crate) fn update(&mut self, controls: &Controls, frame_time: f64, synth: &mut Synth) {
        let dt = frame_time.clamp(0.0, 0.1);
        self.time += dt;
        self.accumulator += dt;
        self.gear_down ^= controls.gear;
        self.flaps_down ^= controls.flaps;
        if self.world.player().on_ground() {
            self.gear_down = true;
        }
        let on = |value: bool| f64::from(u8::from(value));
        let mut input = PlayerInput {
            controls: ControlInputs {
                pitch: controls.pitch,
                roll: controls.roll,
                yaw: controls.yaw,
                throttle: controls.throttle,
                airbrake: on(controls.airbrake),
                flaps: on(self.flaps_down),
                gear: on(self.gear_down),
                brakes: on(controls.brakes),
            }
            .sanitized(),
            fire_gun: controls.gun,
            fire_missile: controls.missile,
            flares: controls.flares,
            next_target: controls.target,
            switch_weapon: controls.weapon,
        };
        while self.accumulator >= FIXED_TIMESTEP {
            self.accumulator -= FIXED_TIMESTEP;
            self.world.step(&input, FIXED_TIMESTEP);
            // A press acts once, however many steps the frame needs.
            input.fire_missile = false;
            input.next_target = false;
            input.switch_weapon = false;
        }
        let step = dt as f32;
        self.effects.step(step);
        for event in self.world.drain_events() {
            self.react(&event, synth);
        }
        self.leave_trails();
        if controls.camera && self.start != Start::Demo {
            self.view = match self.view {
                View::Chase => View::Cockpit,
                View::Cockpit => View::Flyby,
                View::Flyby => View::Orbit,
                View::Orbit => View::Chase,
            };
        }
        self.move_camera(controls, step);
        self.hit_marker = (self.hit_marker - step).max(0.0);
        for message in &mut self.messages {
            message.left -= step;
        }
        self.messages.retain(|message| message.left > 0.0);
        synth.set(self.sound());
    }

    fn react(&mut self, event: &Event, synth: &mut Synth) {
        let me = self.world.player().id;
        let eye = self.last_eye;
        let mut play = |kind, position: DVec3, loudness: f64| {
            let offset = world_to_render(position) - eye.position;
            let distance = offset.length();
            let gain = loudness * (45.0 / distance.max(45.0)).powf(0.8);
            let side = (eye.rotation * Vec3::X).as_dvec3().dot(offset) / distance.max(1.0);
            // Sound takes about three seconds for a kilometre.
            synth.play(kind, gain, side * 0.8, distance / audio::SPEED_OF_SOUND);
        };
        match *event {
            Event::Hit {
                position,
                victim,
                shooter,
                kind,
            } => {
                if victim == me {
                    play(Shot::Impact, position, 1.0);
                    self.shake = (self.shake + 0.35).min(1.5);
                } else if shooter == me {
                    self.hit_marker = 0.25;
                }
                if kind == HitKind::Gun {
                    let drift = self.velocity_of(victim);
                    self.effects.sparks(world_to_render(position), drift);
                }
            }
            Event::Explosion {
                position,
                velocity,
                size,
            } => {
                play(Shot::Explosion, position, 1.2 * size);
                let at = world_to_render(position);
                let drift = world_to_render(velocity).as_vec3();
                self.effects.explosion(at, drift, size as f32);
                let distance = at.distance(eye.position) as f32;
                self.shake = (self.shake + 45.0 * size as f32 / distance.max(30.0)).min(1.8);
            }
            Event::Impact { position, water } => {
                self.effects.splash(world_to_render(position), water, 1.0);
            }
            Event::Launch {
                position,
                shooter,
                radar,
            } => {
                play(Shot::Missile, position, 1.0);
                let drift = self.velocity_of(shooter);
                self.effects.launch(world_to_render(position), drift);
                if shooter == me {
                    self.say(if radar { "FOX THREE" } else { "FOX TWO" }, GREEN);
                }
            }
            Event::Flare { position, .. } => play(Shot::Flare, position, 0.6),
            Event::Decoyed { target, .. } => {
                if target == me {
                    self.say("MISSILE DECOYED", GREEN);
                }
            }
            Event::Kill {
                victim,
                shooter,
                kind,
                ..
            } => {
                if victim == me {
                    self.say("AIRCRAFT LOST", RED);
                } else if shooter == me {
                    synth.play(Shot::Beep, 0.6, 0.0, 0.0);
                    let how = match kind {
                        HitKind::Gun => "GUN KILL",
                        HitKind::Missile => "MISSILE KILL",
                        HitKind::Ground => "TERRAIN KILL",
                    };
                    self.say(how, WHITE);
                }
            }
            Event::Touchdown {
                position,
                sink_rate,
            } => {
                play(Shot::Screech, position, 0.8);
                self.shake = (self.shake + 0.12 * sink_rate as f32).min(1.0);
                let (at, rotation) = self.pose(self.world.player());
                let drift = self.velocity_of(me);
                for side in [-1.85, 1.85] {
                    let wheel = at + (rotation * vec3(side, -2.4, 0.85)).as_dvec3();
                    self.effects.tyre_smoke(wheel, drift, 14);
                }
            }
            Event::Gear { .. } => synth.play(Shot::Gear, 0.7, 0.0, 0.0),
            Event::Serviced => self.say("REARMED AND REFUELLED", GREEN),
            Event::Wave { number } => self.say(&format!("WAVE {number} - BANDITS INBOUND"), AMBER),
        }
    }

    fn velocity_of(&self, id: EntityId) -> Vec3 {
        self.world
            .jets()
            .iter()
            .find(|jet| jet.id == id)
            .map_or(Vec3::ZERO, |jet| {
                world_to_render(jet.state().velocity).as_vec3()
            })
    }

    fn leave_trails(&mut self) {
        let mut trails = Vec::new();
        for (id, missile) in self.world.missiles() {
            let key = u64::from(id.0) << 8;
            if missile.is_burning() {
                let at = world_to_render(missile.body.position);
                let velocity = world_to_render(missile.body.velocity).as_vec3();
                let tail = at - velocity.normalize_or_zero().as_dvec3() * 1.8;
                trails.push((key, Trail::Missile, tail, velocity, 1.0));
            }
        }
        for flare in self.world.flares() {
            let at = world_to_render(flare.body.position);
            let velocity = world_to_render(flare.body.velocity).as_vec3();
            trails.push((u64::from(flare.id.0) << 8, Trail::Flare, at, velocity, 1.0));
        }
        for jet in self.world.jets() {
            let key = u64::from(jet.id.0) << 8;
            let (at, rotation) = self.pose(jet);
            let velocity = world_to_render(jet.state().velocity).as_vec3();
            let spot = |x, y, z| at + (rotation * vec3(x, y, z)).as_dvec3();
            match jet.status {
                JetStatus::Falling(_) => {
                    trails.push((key + 1, Trail::Burning, spot(0.0, 0.3, 4.0), velocity, 1.0));
                }
                JetStatus::Alive => {
                    let hurt = 1.0 - (jet.structure / 55.0) as f32;
                    if hurt > 0.0 {
                        let at = spot(0.6, 0.3, 7.0);
                        trails.push((key + 2, Trail::Damage, at, velocity, 0.5 + hurt));
                    }
                    let strength = condensation::vortex_trails(&jet.air, jet.load_factor) as f32;
                    for (side, x) in [(3, -1.0), (4, 1.0)] {
                        let half = if jet.team == Team::Blue { 6.3 } else { 6.9 };
                        if strength > 0.05 {
                            let tip = spot(x * half, -0.05, 4.2);
                            let kind = Trail::Vortex(side as u8);
                            trails.push((key + side, kind, tip, velocity, strength));
                        } else {
                            self.effects.end_trail(key + side);
                        }
                    }
                }
                JetStatus::Destroyed => {}
            }
        }
        for (key, kind, at, velocity, power) in trails {
            self.effects.trail(key, kind, at, velocity, power);
        }
    }

    fn move_camera(&mut self, controls: &Controls, dt: f32) {
        let player = self.world.player();
        let (at, rotation) = self.pose(player);
        self.chase = self
            .chase
            .slerp(rotation, 1.0 - (-6.5 * dt).exp())
            .normalize();
        self.look.0 += controls.look.0;
        self.look.1 = (self.look.1 + controls.look.1).clamp(-1.3, 1.3);
        if controls.look == (0.0, 0.0) && self.view != View::Orbit {
            let keep = (-1.6 * dt).exp();
            self.look = (self.look.0 * keep, self.look.1 * keep);
        }
        self.shake *= (-3.2 * dt).exp();
        let reheat = player.engine.reheat() as f32;
        self.zoom += (0.90 + 0.09 * reheat - self.zoom) * (1.0 - (-2.0 * dt).exp());

        let velocity = world_to_render(player.state().velocity);
        let turn = Quat::from_euler(EulerRot::YXZ, -self.look.0, -self.look.1, 0.0);
        let gone = player.status == JetStatus::Destroyed;
        let mut eye = match self.view {
            _ if gone => Eye {
                rotation: self.last_eye.rotation,
                position: self.last_eye.position,
                fov: 0.9,
            },
            View::Cockpit => {
                // The head sinks and leans with the load factor.
                let g = (player.load_factor as f32 - 1.0).clamp(-3.0, 8.0);
                let head = PILOT_EYE + vec3(0.0, -0.006 * g, 0.004 * g);
                Eye {
                    position: at + (rotation * head).as_dvec3(),
                    rotation: rotation * turn * Quat::from_rotation_x(-0.13),
                    fov: 1.22,
                }
            }
            View::Chase => {
                let frame = self.chase * turn;
                let distance = 17.5 + 3.0 * reheat;
                let position = at + (frame * vec3(0.0, 3.6, distance)).as_dvec3();
                let target = at + (frame * vec3(0.0, 1.9, -45.0)).as_dvec3();
                Eye {
                    position,
                    rotation: look_along((target - position).as_vec3(), frame * Vec3::Y),
                    fov: self.zoom,
                }
            }
            View::Flyby => {
                if self.flyby.distance(at) > 420.0 + velocity.length() * 0.6 {
                    let side = velocity.cross(DVec3::Y).normalize_or(DVec3::X);
                    self.flyby = at + velocity * 1.4 + side * 22.0 + DVec3::Y * 5.0;
                }
                self.flyby.y = self.flyby.y.max(ground_at(self.flyby) + 2.0);
                let offset = (at - self.flyby).as_vec3();
                Eye {
                    position: self.flyby,
                    rotation: look_along(offset, Vec3::Y),
                    fov: (30.0 / offset.length().max(20.0)).clamp(0.12, 0.9),
                }
            }
            View::Orbit => {
                let angle = self.look.0
                    + if self.start == Start::Demo {
                        self.time as f32 * 0.10 + 2.4
                    } else {
                        2.4
                    };
                let tilt = 0.16 + self.look.1;
                let out = vec3(
                    angle.sin() * tilt.cos(),
                    tilt.sin(),
                    angle.cos() * tilt.cos(),
                );
                Eye {
                    position: at + (out * 18.5).as_dvec3(),
                    rotation: look_along(-out, Vec3::Y),
                    fov: 0.85,
                }
            }
        };
        if gone {
            let away = (at - eye.position).as_vec3();
            eye.rotation = eye
                .rotation
                .slerp(look_along(away, Vec3::Y), 1.0 - (-2.0 * dt).exp());
        }
        let buffet = ((player.air.angle_of_attack - 0.28) * 3.0).clamp(0.0, 0.5) as f32;
        let rolling = if player.on_ground() {
            (velocity.length() as f32 / 90.0).min(1.0) * 0.10
        } else {
            0.0
        };
        let shake = (self.shake + buffet * 0.4 + rolling + reheat * 0.05) * 0.010;
        let t = self.time as f32;
        let wave = |a: f32, b: f32| (t * a).sin() * 0.6 + (t * b + 1.3).sin() * 0.4;
        eye.rotation *= Quat::from_euler(
            EulerRot::YXZ,
            wave(43.0, 71.0) * shake,
            wave(51.0, 83.0) * shake,
            wave(37.0, 61.0) * shake * 0.7,
        );
        eye.position.y = eye.position.y.max(ground_at(eye.position) + 1.1);
        self.last_eye = self.fixed_eye.unwrap_or(eye);
    }

    fn sound(&self) -> SynthInput {
        let player = self.world.player();
        let (at, rotation) = self.pose(player);
        let offset = (self.last_eye.position - at).as_vec3();
        let distance = f64::from(offset.length());
        let nose = rotation * Vec3::NEG_Z;
        let aspect = f64::from(nose.angle_between(offset.normalize_or(Vec3::Z)));
        let alive = player.status != JetStatus::Destroyed;
        let plume = Plume::new(1.04, player.air.mach, player.engine.reheat());
        let locked = |state| match state {
            LockState::Searching => 0,
            LockState::Acquiring(_) => 1,
            LockState::Locked => 2,
        };
        let demo = self.start == Start::Demo;
        SynthInput {
            spool: player.engine.state().spool,
            reheat: player.engine.reheat(),
            dynamic_pressure: player.air.dynamic_pressure,
            aspect,
            engine_gain: if alive {
                (30.0 / distance.max(30.0)).min(1.0)
            } else {
                0.0
            },
            shock_cell: plume.cell_length(),
            inside: self.view == View::Cockpit,
            gun: player.gun.is_firing() && alive,
            seeker: if demo || !alive {
                0
            } else {
                locked(player.lock.state())
            },
            warning_interval: match self.world.radar_warning() {
                _ if demo || !alive => 0.0,
                RadarWarning::Missile { range, .. } => (range / 9_000.0).clamp(0.09, 0.32),
                RadarWarning::Locked => 0.9,
                _ => 0.0,
            },
            rolling: if player.on_ground() {
                player.state().velocity.length()
            } else {
                0.0
            },
            volume: if demo { 0.35 } else { 0.8 },
        }
    }

    /// Camera of the current frame.
    pub(crate) fn eye(&self) -> Eye {
        self.last_eye
    }

    /// Whether the player's part of the mission has ended for good.
    pub(crate) fn is_over(&self) -> bool {
        matches!(self.world.stage(), Stage::GameOver(since) if since > 2.5)
    }

    /// Describes the current moment to the renderer.
    pub(crate) fn frame(&self, size: (u32, u32), show_hud: bool) -> Frame {
        let eye = self.last_eye;
        let player = self.world.player();
        let mut draws = Vec::new();
        let mut streams = Vec::new();
        let mut extra = Vec::new();
        let mut flashes: Vec<Flash> = self.effects.flashes().collect();
        let inside = self.view == View::Cockpit
            && self.fixed_eye.is_none()
            && player.status != JetStatus::Destroyed;
        let subject = self.pose(player).0;

        for jet in self.world.jets() {
            if jet.status == JetStatus::Destroyed {
                continue;
            }
            let own = jet.id == player.id;
            let (position, rotation) = self.pose(jet);
            let blue = jet.team == Team::Blue;
            let reheat = jet.engine.reheat();
            let spool = jet.engine.state().spool as f32;
            let seat = if own && inside { PILOT_EYE } else { Vec3::ZERO };
            draws.push(Draw {
                model: match (own && inside, blue) {
                    (true, _) => ModelId::Cockpit,
                    (_, true) => ModelId::Player,
                    _ => ModelId::Bandit,
                },
                position: position + (rotation * seat).as_dvec3(),
                rotation,
                motions: motions(jet),
                heat: reheat as f32,
                tracked: own,
            });
            let at = |p: Vec3| position + (rotation * p).as_dvec3();
            if !(own && inside) {
                if blue {
                    for (model, position) in stores(jet) {
                        draws.push(Draw {
                            model,
                            position: at(position),
                            rotation,
                            motions: Vec::new(),
                            heat: 0.0,
                            tracked: own,
                        });
                    }
                }
                let (nozzle, radius) = if blue {
                    (vec3(0.95, 0.06, 9.0), 0.52_f32)
                } else {
                    (vec3(1.2, -0.1, 9.85), 0.48)
                };
                if position.distance(eye.position) < 6_000.0 {
                    let plume = Plume::new(f64::from(radius) * 2.0, jet.air.mach, reheat);
                    for side in [-1.0, 1.0] {
                        streams.push(Jetstream {
                            position: at(vec3(side * nozzle.x, nozzle.y, nozzle.z)),
                            rotation,
                            shape: [
                                radius,
                                plume.core_length() as f32 * 1.25,
                                plume.cell_length() as f32,
                                plume.cells as f32,
                            ],
                            state: [reheat as f32, 0.37 + side * 0.21, 0.0, spool],
                        });
                    }
                }
                if reheat > 0.1 {
                    flashes.push(Flash {
                        position: at(vec3(0.0, 0.0, nozzle.z + 2.6)),
                        radius: 24.0,
                        color: vec3(1.0, 0.52, 0.26) * 26.0 * reheat as f32,
                    });
                }
            }
            let cone = condensation::vapour_cone(&jet.air) as f32;
            if cone > 0.02 && !(own && inside) {
                streams.push(Jetstream {
                    position: at(vec3(0.0, 0.1, -1.5)),
                    rotation,
                    shape: [8.4, 9.5, 1.0, 0.0],
                    state: [cone, 0.0, 1.0, 0.0],
                });
            }
            if jet.gun.is_firing() && jet.is_alive() {
                let muzzle = at(if blue {
                    vec3(-1.15, 0.55, -4.2)
                } else {
                    vec3(1.1, 0.4, -4.5)
                });
                let blink = 0.6 + 0.4 * (self.time * 311.0).sin() as f32;
                let place = (muzzle - eye.position).as_vec3();
                let color = vec3(1.0, 0.72, 0.38);
                extra.push(effects::glow(place, 0.8, color * 14.0 * blink));
                flashes.push(Flash {
                    position: muzzle,
                    radius: 12.0,
                    color: color * 22.0 * blink,
                });
            }
        }
        self.weapons(&eye, &mut draws, &mut streams, &mut extra, &mut flashes);

        let scale = size.1 as f32 / 1_080.0;
        let mut overlay = Canvas::new();
        if show_hud && self.start != Start::Demo {
            hud::draw(&mut overlay, self, size);
        }
        let focus = if inside {
            (400.0, 1.6 * scale)
        } else {
            let distance = subject.distance(eye.position) as f32;
            (distance.clamp(4.0, 600.0), 1.1 * scale)
        };
        Frame {
            eye,
            time: self.time,
            draws,
            sprites: self.effects.sprites(eye.position, &extra),
            streams,
            flashes,
            overlay,
            panels: inside.then(|| hud::panels(self)),
            focus,
            shutter: 0.45,
            exposure: 0.74,
            subject,
        }
    }

    /// Adds missiles, tracers and countermeasures in flight.
    fn weapons(
        &self,
        eye: &Eye,
        draws: &mut Vec<Draw>,
        streams: &mut Vec<Jetstream>,
        extra: &mut Vec<crate::render::Sprite>,
        flashes: &mut Vec<Flash>,
    ) {
        let back = FIXED_TIMESTEP - self.accumulator;
        for (id, missile) in self.world.missiles() {
            let body = &missile.body;
            let position = world_to_render(body.position - body.velocity * back);
            let forward = world_to_render(body.velocity)
                .as_vec3()
                .normalize_or(Vec3::NEG_Z);
            let rotation = along(-forward);
            let radar = missile.spec.kind == combat::WeaponKind::RadarMissile;
            draws.push(Draw {
                model: if radar {
                    ModelId::RadarMissile
                } else {
                    ModelId::Missile
                },
                position,
                rotation,
                motions: Vec::new(),
                heat: 0.0,
                tracked: false,
            });
            if missile.is_burning() {
                let tail = position - forward.as_dvec3() * 1.55;
                let place = (tail - eye.position).as_vec3();
                extra.push(effects::glow(place, 1.5, vec3(1.0, 0.72, 0.42) * 26.0));
                streams.push(Jetstream {
                    position: tail,
                    rotation,
                    shape: [0.14, 4.2, 0.42, 5.0],
                    state: [1.0, id.0 as f32 * 0.37, 0.0, 1.0],
                });
                flashes.push(Flash {
                    position: tail,
                    radius: 40.0,
                    color: vec3(1.0, 0.7, 0.4) * 40.0,
                });
            }
        }
        for bullet in self.world.bullets().iter().filter(|b| b.tracer) {
            let body = &bullet.body;
            let position = world_to_render(body.position - body.velocity * back);
            let forward = world_to_render(body.velocity).as_vec3().normalize_or_zero();
            let place = (position - eye.position).as_vec3();
            let color = if bullet.team == Team::Blue {
                vec3(1.0, 0.46, 0.14)
            } else {
                vec3(0.35, 1.0, 0.40)
            };
            // Keep distant rounds at least a pixel or so wide.
            let width = 0.055 + place.length() * 0.0009;
            extra.push(effects::streak(place, width, forward * 5.0, color * 30.0));
        }
        for flare in self.world.flares() {
            let position = world_to_render(flare.body.position);
            let left = (1.0 - flare.age as f32 / 4.0).clamp(0.0, 1.0).sqrt();
            let place = (position - eye.position).as_vec3();
            let color = vec3(1.0, 0.86, 0.66);
            extra.push(effects::glow(place, 0.6, color * 70.0 * left));
            extra.push(effects::glow(place, 3.6, color * 5.0 * left));
            flashes.push(Flash {
                position,
                radius: 34.0,
                color: color * 26.0 * left,
            });
        }
    }

    /// Kinds of trails that a screenshot scene may need to warm up.
    pub(crate) fn time(&self) -> f64 {
        self.time
    }
}

/// Missiles still on the rails, in the frame of the player model.
fn stores(jet: &Jet) -> Vec<(ModelId, Vec3)> {
    let station = |model, count: u32, outer: f32, inner: f32, z: f32| {
        (0..count.min(4)).map(move |i| {
            let side = if i % 2 == 1 { 1.0 } else { -1.0 };
            let x = if i < 2 { inner } else { outer };
            (model, vec3(side * x, -0.72, z))
        })
    };
    station(ModelId::Missile, jet.infrared, 4.88, 4.52, 2.4)
        .chain(station(ModelId::RadarMissile, jet.radar, 3.18, 2.82, 1.0))
        .collect()
}

/// Deflections of the movable parts.
fn motions(jet: &Jet) -> Vec<(&'static str, Motion)> {
    let s = jet.surfaces.position();
    let (pitch, roll, yaw, flaps) = (s.pitch as f32, s.roll as f32, s.yaw as f32, s.flaps as f32);
    let mut motions = vec![
        ("flap_R", Motion::Turn(0.55 * flaps - 0.32 * roll)),
        ("flap_L", Motion::Turn(0.55 * flaps + 0.32 * roll)),
        ("stab_R", Motion::Turn(-0.36 * pitch - 0.12 * roll)),
        ("stab_L", Motion::Turn(-0.36 * pitch + 0.12 * roll)),
        ("rudder", Motion::Turn(0.45 * yaw)),
    ];
    let extension = jet.gear.extension() as f32;
    if extension < 0.01 {
        motions.extend(["gear_bay", "gear_nose", "gear_main"].map(|name| (name, Motion::Hide)));
        return motions;
    }
    let squeeze = jet.gear.loads().compression;
    let fold = |x: f32| 1.66 * (1.0 - ((x - 0.25) / 0.75).clamp(0.0, 1.0));
    let open = (extension * 4.0).min(1.0);
    motions.extend([
        ("gear_nose", Motion::Leg(fold(extension), squeeze[0] as f32)),
        (
            "gear_main_L",
            Motion::Leg(fold(extension), squeeze[1] as f32),
        ),
        (
            "gear_main_R",
            Motion::Leg(fold(extension), squeeze[2] as f32),
        ),
        ("gear_door_nose", Motion::Turn(1.48 * open)),
        ("gear_door_main", Motion::Turn(1.43 * open)),
    ]);
    motions
}

/// Heading, pitch and roll of the player in radians.
pub(crate) fn attitude(jet: &Jet) -> (f64, f64, f64) {
    flight_model::attitude::to_heading_pitch_roll(jet.state().attitude)
}

/// Load factor as an accelerometer in the body frame.
pub(crate) fn specific_force(jet: &Jet) -> DVec3 {
    dvec3(0.0, 0.0, -jet.load_factor * STANDARD_GRAVITY)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn silent() -> Synth {
        Synth::new(48_000.0)
    }

    #[test]
    fn a_camera_looks_where_it_is_told() {
        let direction = vec3(0.3, -0.2, 0.7).normalize();
        let rotation = look_along(direction, Vec3::Y);
        assert!((rotation * Vec3::NEG_Z).distance(direction) < 1e-5);
        assert!((rotation * Vec3::X).y.abs() < 1e-6, "no roll");
    }

    #[test]
    fn a_scramble_takes_off() {
        let mut session = Session::new(4, 0.3, Start::Runway);
        let mut synth = silent();
        for _ in 0..60 * 45 {
            let player = session.world.player();
            let fast = player.air.true_airspeed > 78.0;
            let controls = Controls {
                throttle: 1.0,
                pitch: if fast { 0.4 } else { 0.0 },
                ..Controls::default()
            };
            session.update(&controls, 1.0 / 60.0, &mut synth);
            if session.world.player().height() > 60.0 {
                assert!(session.world.player().is_alive());
                return;
            }
        }
        panic!("still on the runway");
    }

    #[test]
    fn frames_describe_the_scene() {
        let mut session = Session::new(4, 0.3, Start::Air);
        session.update(&Controls::default(), 0.05, &mut silent());
        let outside = session.frame((1_280, 720), true);
        assert!(outside.draws.iter().any(|d| d.model == ModelId::Player));
        assert_eq!(
            outside
                .draws
                .iter()
                .filter(|d| matches!(d.model, ModelId::Missile | ModelId::RadarMissile))
                .count(),
            8
        );
        assert!(!outside.overlay.vertices().is_empty() && outside.panels.is_none());
        session.view = View::Cockpit;
        session.update(&Controls::default(), 0.02, &mut silent());
        let inside = session.frame((1_280, 720), true);
        assert!(inside.draws.iter().all(|d| d.model != ModelId::Player));
        assert!(inside.panels.is_some());
    }

    #[test]
    fn views_cycle_and_the_demo_keeps_its_own() {
        let next = Controls {
            camera: true,
            ..Controls::default()
        };
        let mut session = Session::new(1, 0.3, Start::Air);
        session.update(&next, 0.01, &mut silent());
        assert_eq!(session.view, View::Cockpit);
        let mut demo = Session::new(1, 0.3, Start::Demo);
        demo.update(&next, 0.01, &mut silent());
        assert_eq!(demo.view, View::Orbit);
    }
}
