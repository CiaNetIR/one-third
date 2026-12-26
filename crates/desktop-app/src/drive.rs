//! The player's car: pictures, camera, instruments and sound.

use std::f32::consts::PI;

use audio::{Shot, Synth, SynthInput};
use flight_model::{FIXED_TIMESTEP, attitude::to_heading_pitch_roll};
use glam::{DVec3, EulerRot, Quat, Vec2, Vec3, vec2, vec3};
use renderer::{attitude_to_render, world_to_render};
use simulation::{Car, CarKind};

use crate::effects;
use crate::game::{Session, View, ground_at, look_along};
use crate::overlay::{AMBER, Align, Canvas, Color, DIM, GREEN, RED, WHITE};
use crate::render::{Draw, Eye, Flash, ModelId, Motion, Sprite};

/// Cars beyond this distance are not drawn, in metres.
const VISIBLE: f64 = 900.0;

/// Places on a car model, in its own frame.
struct Look {
    model: ModelId,
    /// Camera on the bonnet.
    eye: Vec3,
    /// Right headlight and tail light.
    lamps: (Vec3, Vec3),
}

fn look(kind: CarKind) -> Look {
    match kind {
        CarKind::Peugeot206 => Look {
            model: ModelId::Car206,
            eye: vec3(0.0, 1.22, -0.55),
            lamps: (vec3(0.58, 0.68, -1.80), vec3(0.66, 0.85, 1.84)),
        },
        CarKind::Pars => Look {
            model: ModelId::CarPars,
            eye: vec3(0.0, 1.20, -0.55),
            lamps: (vec3(0.60, 0.66, -2.16), vec3(0.62, 0.80, 2.22)),
        },
        CarKind::Sport => Look {
            model: ModelId::CarSport,
            eye: vec3(0.0, 1.20, -0.55),
            lamps: (vec3(0.70, 0.66, -2.24), vec3(0.72, 0.86, 2.34)),
        },
    }
}

/// Name of a car in Persian.
pub(crate) fn name(kind: CarKind) -> &'static str {
    match kind {
        CarKind::Peugeot206 => "پژو ۲۰۶",
        CarKind::Pars => "پژو پارس",
        CarKind::Sport => "سدان اسپرت",
    }
}

/// Position and rotation between the last two steps; blend runs from 0 to 1.
fn pose(car: &Car, blend: f64) -> (DVec3, Quat) {
    let (from, to) = (&car.previous, &car.pose);
    (
        world_to_render(from.position.lerp(to.position, blend)),
        attitude_to_render(from.attitude.slerp(to.attitude, blend)),
    )
}

fn motions(car: &Car, blend: f64) -> Vec<(&'static str, Motion)> {
    let steer = (car.previous.steer + (car.pose.steer - car.previous.steer) * blend) as f32;
    // The angle wraps around once in a long while.
    let rolled = car.pose.roll - car.previous.roll;
    let rolled = if rolled.abs() < 10.0 { rolled } else { 0.0 };
    let spin = (car.pose.roll - rolled * (1.0 - blend)).rem_euclid(f64::from(2.0 * PI)) as f32;
    let mut motions = vec![
        ("wheel_f", Motion::Wheel { steer, spin }),
        ("wheel_r", Motion::Wheel { steer: 0.0, spin }),
    ];
    for (group, on) in [
        ("on_lamp", car.lights),
        ("on_brake", car.braking),
        ("on_reverse", car.reversing),
    ] {
        if !on {
            motions.push((group, Motion::Hide));
        }
    }
    motions
}

impl Session {
    /// The driven car and its pose for this frame.
    pub(crate) fn driven(&self) -> Option<(&Car, DVec3, Quat)> {
        let car = self.world.driving()?;
        let (at, rotation) = pose(car, self.blend());
        Some((car, at, rotation))
    }

    fn blend(&self) -> f64 {
        (self.accumulator / FIXED_TIMESTEP).clamp(0.0, 1.0)
    }

    /// Adds every car close by, with its lamps.
    pub(crate) fn draw_cars(
        &self,
        eye: &Eye,
        draws: &mut Vec<Draw>,
        extra: &mut Vec<Sprite>,
        flashes: &mut Vec<Flash>,
    ) {
        let own = self.world.driving();
        for car in self.world.cars() {
            let (at, rotation) = pose(car, self.blend());
            if at.distance(eye.position) > VISIBLE {
                continue;
            }
            let look = look(car.kind);
            let driven = own.is_some_and(|own| std::ptr::eq(own, car));
            draws.push(Draw {
                model: look.model,
                position: at,
                rotation,
                motions: motions(car, self.blend()),
                heat: 0.0,
                tracked: driven && self.view != View::Flyby,
            });
            let place = |p: Vec3| at + (rotation * p).as_dvec3();
            let mut shine = |p: Vec3, size: f32, color: Vec3| {
                let spot = (place(p) - eye.position).as_vec3();
                extra.push(effects::glow(spot, size, color));
            };
            let (front, rear) = look.lamps;
            for side in [-1.0, 1.0] {
                let mirror = vec3(side, 1.0, 1.0);
                if car.lights {
                    let lamp = front * mirror + vec3(0.0, 0.0, -0.05);
                    let facing = (rotation * Vec3::NEG_Z)
                        .dot((eye.position - place(lamp)).as_vec3().normalize_or_zero())
                        .max(0.0);
                    shine(lamp, 0.34, vec3(1.0, 0.94, 0.82) * (1.5 + 9.0 * facing));
                    shine(rear * mirror, 0.22, vec3(1.0, 0.06, 0.03) * 1.6);
                }
                if car.braking {
                    shine(rear * mirror, 0.42, vec3(1.0, 0.07, 0.03) * 5.0);
                }
            }
            if car.lights {
                flashes.push(Flash {
                    position: place(vec3(0.0, 1.0, front.z - 5.5)),
                    radius: 19.0,
                    color: vec3(1.0, 0.92, 0.78) * 9.0,
                });
            }
        }
    }

    /// Camera of the driver.
    pub(crate) fn car_eye(&mut self, dt: f32) -> Option<Eye> {
        let (car, at, rotation) = self.driven()?;
        let (kind, heading) = (car.kind, car.heading() as f32);
        let speed = car.speed() as f32;
        let share = (speed.abs() / 60.0).min(1.0);
        let velocity = world_to_render(car.velocity());
        let (_, pitch, _) = to_heading_pitch_roll(car.pose.attitude);
        let level = Quat::from_euler(EulerRot::YXZ, -heading, pitch as f32 * 0.7, 0.0);
        // The camera lags a little in corners, which shows the side of the car.
        self.chase = self
            .chase
            .slerp(level, 1.0 - (-(4.2 + 2.5 * share) * dt).exp())
            .normalize();
        let turn = Quat::from_euler(EulerRot::YXZ, -self.look.0, -self.look.1, 0.0);
        let mut eye = match self.view {
            View::Cockpit => Eye {
                position: at + (rotation * look(kind).eye).as_dvec3(),
                rotation: rotation * turn * Quat::from_rotation_x(-0.03),
                fov: 1.12 + 0.12 * share,
            },
            View::Chase => {
                let frame = self.chase * turn;
                let distance = 5.9 + 1.5 * share;
                let position = at + (frame * vec3(0.0, 1.85, distance)).as_dvec3();
                let target = at + (frame * vec3(0.0, 0.95, -6.0)).as_dvec3();
                Eye {
                    position,
                    rotation: look_along((target - position).as_vec3(), Vec3::Y),
                    fov: 0.94 + 0.22 * share,
                }
            }
            View::Flyby => {
                if self.flyby.distance(at) > 60.0 + velocity.length() * 1.2 {
                    let side = velocity.cross(DVec3::Y).normalize_or(DVec3::X);
                    self.flyby = at + velocity * 1.5 + side * 7.0 + DVec3::Y * 1.6;
                }
                self.flyby.y = self.flyby.y.max(ground_at(self.flyby) + 0.9);
                let offset = (at + DVec3::Y * 0.6 - self.flyby).as_vec3();
                Eye {
                    position: self.flyby,
                    rotation: look_along(offset, Vec3::Y),
                    fov: (7.0 / offset.length().max(5.0)).clamp(0.12, 0.9),
                }
            }
            View::Orbit => {
                let angle = self.look.0 + 2.5 - heading;
                let tilt = 0.16 + self.look.1;
                let out = vec3(
                    angle.sin() * tilt.cos(),
                    tilt.sin(),
                    angle.cos() * tilt.cos(),
                );
                Eye {
                    position: at + (out * 6.2 + Vec3::Y * 0.55).as_dvec3(),
                    rotation: look_along(-out, Vec3::Y),
                    fov: 0.86,
                }
            }
        };
        eye.position.y = eye.position.y.max(ground_at(eye.position) + 0.45);
        Some(eye)
    }

    /// Smoke of sliding tyres and the breath of the exhaust.
    pub(crate) fn car_smoke(&mut self, dt: f32) {
        let Some((car, at, rotation)) = self.driven() else {
            return;
        };
        let slide = car.slide().abs() as f32;
        let velocity = world_to_render(car.velocity()).as_vec3();
        let rear = car.kind.spec().wheelbase as f32 / 2.0;
        let wide = car.kind.spec().half.1 as f32 * 0.88;
        if slide > 2.2 {
            self.skid += (slide * 5.0).min(60.0) * dt;
        }
        while self.skid > 1.0 {
            self.skid -= 1.0;
            for side in [-1.0, 1.0] {
                let wheel = at + (rotation * vec3(side * wide, 0.08, rear)).as_dvec3();
                self.effects.tyre_smoke(wheel, velocity * 0.5, 1);
            }
        }
    }

    /// Reacts to a collision of the car.
    pub(crate) fn bump(&mut self, position: DVec3, speed: f64, synth: &mut Synth) {
        if speed < 1.5 {
            return;
        }
        synth.play(Shot::Impact, (speed / 14.0).min(1.0), 0.0, 0.0);
        self.shake = (self.shake + 0.06 * speed as f32).min(1.0);
        if speed > 6.0 {
            let at = world_to_render(position) + DVec3::Y * 0.6;
            self.effects.sparks(at, Vec3::ZERO);
        }
    }

    /// Engine and tyres of the car in place of the jet.
    pub(crate) fn car_sound(&self, quiet: SynthInput) -> SynthInput {
        let Some(car) = self.world.driving() else {
            return quiet;
        };
        let speed = car.velocity().length();
        SynthInput {
            motor: car.revs(),
            dynamic_pressure: 0.6 * speed * speed,
            rolling: speed * 0.7,
            seeker: 0,
            warning_interval: 0.0,
            gun: false,
            inside: false,
            ..quiet
        }
    }
}

/// Writes a number with Persian digits.
pub(crate) fn persian(value: u32) -> String {
    value
        .to_string()
        .chars()
        .map(|c| {
            c.to_digit(10)
                .and_then(|d| char::from_u32('۰' as u32 + d))
                .unwrap_or(c)
        })
        .collect()
}

/// Speedometer with the gear, the revs and the lamps.
pub(crate) fn instruments(canvas: &mut Canvas, car: &Car, size: Vec2, touch: bool, s: f32) {
    let r = if touch { 92.0 } else { 128.0 } * s;
    let centre = if touch {
        // Between the thumbs.
        vec2(size.x * 0.5, size.y - r - 26.0 * s)
    } else {
        vec2(size.x - r - 46.0 * s, size.y - r - 40.0 * s)
    };
    let kmh = (car.speed().abs() * 3.6) as f32;
    let most = if car.kind == CarKind::Sport {
        300.0
    } else {
        200.0
    };
    let (from, to) = (0.75 * PI, 2.25 * PI);
    let turn = |v: f32| from + (to - from) * (v / most).clamp(0.0, 1.0);
    let face: Vec<Vec2> = (0..48)
        .map(|i| centre + Vec2::from_angle(i as f32 / 48.0 * 2.0 * PI) * (r * 1.12))
        .collect();
    canvas.fill(&face, [0.01, 0.02, 0.035, 0.62]);
    canvas.circle(centre, r * 1.12, 2.0 * s, [0.7, 0.8, 0.9, 0.35]);
    let swept = |canvas: &mut Canvas, radius: f32, range: (f32, f32), width: f32, color: Color| {
        let points: Vec<Vec2> = (0..=40)
            .map(|i| {
                let a = range.0 + (range.1 - range.0) * i as f32 / 40.0;
                centre + Vec2::from_angle(a) * radius
            })
            .collect();
        canvas.path(&points, width, color);
    };
    swept(canvas, r, (from, to), 5.0 * s, [0.5, 0.6, 0.7, 0.28]);
    swept(
        canvas,
        r,
        (from, turn(kmh)),
        6.0 * s,
        [0.25, 0.72, 1.0, 0.95],
    );
    let revs = car.revs() as f32;
    let hot = if revs > 0.86 { RED } else { AMBER };
    let reach = from + (to - from) * revs;
    swept(canvas, r * 0.88, (from, reach), 3.0 * s, hot);
    let step = if most > 250.0 { 50 } else { 40 };
    for v in (0..=most as u32).step_by(step) {
        let out = Vec2::from_angle(turn(v as f32));
        canvas.line(centre + out * r, centre + out * r * 0.91, 2.6 * s, WHITE);
        let at = centre + out * r * 0.74 - vec2(0.0, 6.0 * s);
        canvas.text(at, 11.5 * s, Align::Centre, DIM_WHITE, &persian(v));
    }
    let needle = Vec2::from_angle(turn(kmh));
    canvas.line(
        centre + needle * r * 0.62,
        centre + needle * r,
        4.0 * s,
        RED,
    );
    canvas.text(
        centre - vec2(0.0, 25.0 * s),
        36.0 * s,
        Align::Centre,
        WHITE,
        &persian(kmh.round() as u32),
    );
    let unit = centre + vec2(0.0, 19.0 * s);
    canvas.text(unit, 11.5 * s, Align::Centre, DIM_WHITE, "کیلومتر بر ساعت");
    let gear = match car.gear() {
        -1 => "دنده عقب".to_owned(),
        0 => "خلاص".to_owned(),
        n => format!("دندهٔ {}", persian(n as u32)),
    };
    let at = centre + vec2(0.0, r * 0.58);
    canvas.text(at, 14.0 * s, Align::Centre, GREEN, &gear);
    let flag = centre + vec2(0.0, r * 0.82);
    let (lamp, color) = if car.lights {
        ("چراغ روشن", [0.45, 0.75, 1.0, 1.0])
    } else {
        ("چراغ خاموش", DIM)
    };
    canvas.text(flag, 11.5 * s, Align::Centre, color, lamp);
}

const DIM_WHITE: Color = [0.86, 0.9, 0.95, 0.75];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::Controls;
    use crate::game::Start;
    use simulation::{Craft, DriveInput, World, iran};

    #[test]
    fn numbers_are_written_in_persian() {
        assert_eq!(persian(1_290), "۱۲۹۰");
    }

    #[test]
    fn the_player_drives_in_every_view_and_returns() {
        let mut synth = Synth::new(48_000.0);
        let world = World::free(Craft::Fighter, &iran::AIRPORTS[0], 3);
        let mut session = Session::with_world(world, Start::Runway);
        for _ in 0..60 {
            session.update(&Controls::default(), 1.0 / 60.0, &mut synth);
        }
        let press = Controls {
            enter: true,
            ..Controls::default()
        };
        session.update(&press, 1.0 / 60.0, &mut synth);
        let gas = Controls {
            drive: DriveInput {
                throttle: 1.0,
                steer: 0.2,
                ..DriveInput::default()
            },
            ..Controls::default()
        };
        for view in [View::Chase, View::Cockpit, View::Flyby, View::Orbit] {
            session.view = view;
            for _ in 0..40 {
                session.update(&gas, 1.0 / 60.0, &mut synth);
            }
            let frame = session.frame((1_280, 720), true);
            assert!(frame.draws.iter().any(|d| d.model == ModelId::Car206));
            assert!(!frame.overlay.vertices().is_empty());
            let gap = frame.eye.position.distance(frame.subject);
            assert!(gap < 80.0, "{view:?}: the camera is {gap} m away");
        }
        let brake = Controls {
            drive: DriveInput {
                handbrake: true,
                ..DriveInput::default()
            },
            ..Controls::default()
        };
        for _ in 0..600 {
            session.update(&brake, 1.0 / 60.0, &mut synth);
        }
        session.update(&press, 1.0 / 60.0, &mut synth);
        assert!(session.world.driving().is_none());
    }
}
