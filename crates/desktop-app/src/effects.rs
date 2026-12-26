//! Smoke, fire, sparks, vapour and spray.

use std::collections::HashMap;

use combat::Rng;
use glam::{DVec3, Vec3, vec3};

use crate::render::{Flash, Sprite};

/// Most particles alive at once.
const LIMIT: usize = 9_000;

const SMOKE: f32 = 0.0;
const STREAK: f32 = 1.0;
const GLOW: f32 = 2.0;
const VAPOUR: f32 = 4.0;

#[derive(Debug, Clone, Copy)]
struct Particle {
    position: DVec3,
    velocity: Vec3,
    age: f32,
    life: f32,
    /// Size at birth and at the end of life.
    size: (f32, f32),
    color: Vec3,
    alpha: f32,
    kind: f32,
    heat: f32,
    /// Rotation and its rate.
    turn: (f32, f32),
    seed: f32,
    /// Speed loss per second.
    drag: f32,
    /// Upward acceleration.
    lift: f32,
    /// Half length for stretched particles, along the velocity or `axis`.
    stretch: f32,
    axis: Vec3,
}

impl Default for Particle {
    fn default() -> Self {
        Self {
            position: DVec3::ZERO,
            velocity: Vec3::ZERO,
            age: 0.0,
            life: 1.0,
            size: (1.0, 1.0),
            color: Vec3::ONE,
            alpha: 1.0,
            kind: SMOKE,
            heat: 0.0,
            turn: (0.0, 0.0),
            seed: 0.0,
            drag: 0.5,
            lift: 0.0,
            stretch: 0.0,
            axis: Vec3::ZERO,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Burst {
    flash: Flash,
    age: f32,
    life: f32,
}

/// All particles and short lights.
pub(crate) struct Effects {
    particles: Vec<Particle>,
    bursts: Vec<Burst>,
    /// Last emission point of each trail.
    trails: HashMap<u64, DVec3>,
    rng: Rng,
}

/// What a trail leaves behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trail {
    Missile,
    Flare,
    Burning,
    Damage,
    Vortex(u8),
}

impl Effects {
    pub(crate) fn new() -> Self {
        Self {
            particles: Vec::new(),
            bursts: Vec::new(),
            trails: HashMap::new(),
            rng: Rng::new(77),
        }
    }

    fn scatter(&mut self) -> Vec3 {
        let mut n = || self.rng.normal() as f32;
        vec3(n(), n(), n()) * 0.6
    }

    fn add(&mut self, mut particle: Particle) {
        if self.particles.len() < LIMIT {
            particle.seed = self.rng.uniform() as f32;
            particle.turn = (
                self.rng.range(0.0, std::f64::consts::TAU) as f32,
                self.rng.range(-0.5, 0.5) as f32,
            );
            self.particles.push(particle);
        }
    }

    pub(crate) fn step(&mut self, dt: f32) {
        for p in &mut self.particles {
            p.age += dt;
            p.velocity *= (-p.drag * dt).exp();
            p.velocity.y += p.lift * dt;
            p.position += (p.velocity * dt).as_dvec3();
            p.turn.0 += p.turn.1 * dt;
        }
        self.particles.retain(|p| p.age < p.life);
        for burst in &mut self.bursts {
            burst.age += dt;
        }
        self.bursts.retain(|b| b.age < b.life);
    }

    /// Extends a trail to a new point.
    pub(crate) fn trail(
        &mut self,
        id: u64,
        kind: Trail,
        position: DVec3,
        velocity: Vec3,
        power: f32,
    ) {
        let spacing = match kind {
            Trail::Missile => 3.2,
            Trail::Flare => 2.2,
            Trail::Burning => 3.4,
            Trail::Damage => 4.5,
            Trail::Vortex(_) => 2.6,
        };
        let last = *self.trails.entry(id).or_insert(position);
        let offset = position - last;
        let distance = offset.length();
        if distance > 400.0 {
            self.trails.insert(id, position);
            return;
        }
        let count = (distance / spacing) as usize;
        for i in 1..=count {
            let at = last + offset * (i as f64 * spacing / distance);
            self.puff(kind, at, velocity, power, (offset / distance).as_vec3());
        }
        if count > 0 {
            let used = count as f64 * spacing / distance;
            self.trails.insert(id, last + offset * used);
        }
    }

    /// Ends a trail, so that the next one with this number starts afresh.
    pub(crate) fn end_trail(&mut self, id: u64) {
        self.trails.remove(&id);
    }

    fn puff(&mut self, kind: Trail, position: DVec3, velocity: Vec3, power: f32, axis: Vec3) {
        let jitter = self.scatter();
        let particle = match kind {
            Trail::Missile => Particle {
                life: 6.5,
                size: (0.55, 5.4),
                color: Vec3::splat(0.86),
                alpha: 0.62,
                velocity: velocity * 0.02 + jitter * 1.1,
                ..Particle::default()
            },
            Trail::Flare => Particle {
                life: 3.4,
                size: (0.4, 3.0),
                color: Vec3::splat(0.88),
                alpha: 0.5,
                velocity: velocity * 0.1 + jitter,
                lift: 0.4,
                ..Particle::default()
            },
            Trail::Burning => Particle {
                life: 5.0,
                size: (1.6, 9.0),
                color: Vec3::splat(0.045),
                alpha: 0.85,
                heat: 1.25,
                velocity: velocity * 0.12 + jitter * 3.0,
                lift: 1.2,
                ..Particle::default()
            },
            Trail::Damage => Particle {
                life: 3.2,
                size: (0.6, 5.0),
                color: Vec3::splat(0.12),
                alpha: 0.4 * power,
                velocity: velocity * 0.06 + jitter,
                ..Particle::default()
            },
            Trail::Vortex(_) => Particle {
                kind: VAPOUR,
                life: 0.55 + 0.35 * power,
                size: (0.10, 0.34),
                color: Vec3::splat(0.95),
                alpha: 0.42 * power,
                stretch: 1.7,
                axis,
                ..Particle::default()
            },
        };
        self.add(Particle {
            position,
            ..particle
        });
    }

    fn flash(&mut self, position: DVec3, radius: f32, color: Vec3, life: f32) {
        self.bursts.push(Burst {
            flash: Flash {
                position,
                radius,
                color,
            },
            age: 0.0,
            life,
        });
    }

    /// Fireball with sparks and lingering smoke.
    pub(crate) fn explosion(&mut self, position: DVec3, drift: Vec3, size: f32) {
        self.flash(
            position,
            90.0 * size,
            vec3(1.0, 0.55, 0.22) * 900.0 * size,
            0.5,
        );
        self.add(Particle {
            position,
            velocity: drift,
            life: 0.16,
            size: (9.0 * size, 15.0 * size),
            color: vec3(1.0, 0.75, 0.45) * 26.0,
            kind: GLOW,
            ..Particle::default()
        });
        for _ in 0..(26.0 * size) as usize {
            let out = self.scatter();
            let life = self.rng.range(1.0, 2.1) as f32;
            self.add(Particle {
                position: position + (out * 1.6 * size).as_dvec3(),
                velocity: drift * 0.5 + out * 17.0 * size,
                life,
                size: (1.7 * size, 6.6 * size),
                color: Vec3::splat(0.05),
                alpha: 0.95,
                heat: 1.9,
                drag: 2.4,
                lift: 2.5,
                ..Particle::default()
            });
        }
        for _ in 0..(16.0 * size) as usize {
            let out = self.scatter();
            let life = self.rng.range(4.0, 8.0) as f32;
            self.add(Particle {
                position: position + (out * 2.0 * size).as_dvec3(),
                velocity: drift * 0.35 + out * 10.0 * size,
                life,
                size: (2.4 * size, 12.0 * size),
                color: Vec3::splat(0.075),
                alpha: 0.72,
                heat: 0.75,
                drag: 1.5,
                lift: 1.0,
                ..Particle::default()
            });
        }
        for _ in 0..(46.0 * size) as usize {
            let out = self.scatter();
            let life = self.rng.range(0.4, 1.5) as f32;
            self.add(Particle {
                position,
                velocity: drift + out * 85.0,
                life,
                size: (0.10, 0.03),
                color: vec3(1.0, 0.55, 0.18) * 22.0,
                kind: STREAK,
                drag: 1.2,
                lift: -9.8,
                stretch: 0.022,
                ..Particle::default()
            });
        }
    }

    /// Sparks where rounds strike metal.
    pub(crate) fn sparks(&mut self, position: DVec3, drift: Vec3) {
        self.flash(position, 14.0, vec3(1.0, 0.7, 0.35) * 30.0, 0.1);
        for _ in 0..12 {
            let out = self.scatter();
            let life = self.rng.range(0.12, 0.45) as f32;
            self.add(Particle {
                position,
                velocity: drift * 0.9 + out * 40.0,
                life,
                size: (0.05, 0.02),
                color: vec3(1.0, 0.72, 0.35) * 26.0,
                kind: STREAK,
                stretch: 0.012,
                ..Particle::default()
            });
        }
        self.add(Particle {
            position,
            velocity: drift * 0.7,
            life: 0.9,
            size: (0.4, 2.4),
            color: Vec3::splat(0.2),
            alpha: 0.6,
            heat: 0.9,
            ..Particle::default()
        });
    }

    /// Column of spray or dust where something strikes the surface.
    pub(crate) fn splash(&mut self, position: DVec3, water: bool, size: f32) {
        let color = if water {
            Vec3::splat(0.9)
        } else {
            vec3(0.36, 0.29, 0.20)
        };
        for _ in 0..(9.0 * size) as usize {
            let out = self.scatter();
            let up = self.rng.range(3.0, 16.0) as f32;
            let life = self.rng.range(0.7, 1.7) as f32;
            self.add(Particle {
                position,
                velocity: vec3(out.x * 2.6, up, out.z * 2.6) * size.sqrt(),
                life,
                size: (0.35 * size, 1.9 * size),
                color,
                alpha: 0.75,
                drag: 0.9,
                lift: -9.0,
                ..Particle::default()
            });
        }
    }

    /// Smoke from tyres that spin up or lock.
    pub(crate) fn tyre_smoke(&mut self, position: DVec3, drift: Vec3, amount: usize) {
        for _ in 0..amount {
            let out = self.scatter();
            let life = self.rng.range(0.8, 2.0) as f32;
            self.add(Particle {
                position: position + (out * 0.25).as_dvec3(),
                velocity: drift * 0.25 + vec3(out.x, out.y.abs() * 1.3, out.z) * 2.0,
                life,
                size: (0.3, 2.8),
                color: Vec3::splat(0.78),
                alpha: 0.5,
                drag: 1.6,
                lift: 0.5,
                ..Particle::default()
            });
        }
    }

    /// Light from a rocket motor at launch.
    pub(crate) fn launch(&mut self, position: DVec3, drift: Vec3) {
        self.flash(position, 32.0, vec3(1.0, 0.75, 0.45) * 90.0, 0.22);
        for _ in 0..10 {
            let out = self.scatter();
            self.add(Particle {
                position,
                velocity: drift * 0.85 + out * 5.0,
                life: 1.5,
                size: (0.6, 4.2),
                color: Vec3::splat(0.85),
                alpha: 0.55,
                heat: 0.35,
                ..Particle::default()
            });
        }
    }

    pub(crate) fn flashes(&self) -> impl Iterator<Item = Flash> + '_ {
        self.bursts.iter().map(|burst| {
            let left = 1.0 - burst.age / burst.life;
            Flash {
                color: burst.flash.color * left * left,
                ..burst.flash
            }
        })
    }

    /// Sprites sorted from far to near.
    pub(crate) fn sprites(&self, camera: DVec3, extra: &[Sprite]) -> Vec<Sprite> {
        let mut sprites: Vec<Sprite> = self
            .particles
            .iter()
            .map(|p| {
                let u = p.age / p.life;
                let place = (p.position - camera).as_vec3();
                let grown = 1.0 - (1.0 - u).powi(2);
                let size = p.size.0 + (p.size.1 - p.size.0) * grown;
                let fade = (p.age * 14.0).min(1.0) * (1.0 - u).powf(0.8);
                let axis = if p.kind == STREAK {
                    p.velocity * p.stretch
                } else {
                    p.axis * p.stretch
                };
                Sprite {
                    place: place.extend(size).to_array(),
                    stretch: axis.extend(p.turn.0).to_array(),
                    color: p.color.extend(p.alpha * fade).to_array(),
                    look: [p.kind, p.seed, u, p.heat * (1.0 - u * 1.8).max(0.0)],
                }
            })
            .chain(extra.iter().copied())
            .collect();
        let distance = |s: &Sprite| Vec3::from_slice(&s.place[..3]).length_squared();
        sprites.sort_by(|a, b| distance(b).total_cmp(&distance(a)));
        sprites
    }
}

/// Glowing point.
pub(crate) fn glow(place: Vec3, size: f32, color: Vec3) -> Sprite {
    Sprite {
        place: place.extend(size).to_array(),
        stretch: [0.0; 4],
        color: color.extend(1.0).to_array(),
        look: [GLOW, 0.0, 0.0, 0.0],
    }
}

/// Glowing line, such as a tracer round.
pub(crate) fn streak(place: Vec3, width: f32, axis: Vec3, color: Vec3) -> Sprite {
    Sprite {
        place: place.extend(width).to_array(),
        stretch: axis.extend(0.0).to_array(),
        color: color.extend(1.0).to_array(),
        look: [STREAK, 0.0, 0.0, 0.0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trails_have_even_spacing_whatever_the_frame_rate() {
        let count = |steps: u32| {
            let mut effects = Effects::new();
            for i in 0..=steps {
                let x = 320.0 * f64::from(i) / f64::from(steps);
                effects.trail(1, Trail::Missile, DVec3::X * x, Vec3::ZERO, 1.0);
            }
            effects.particles.len()
        };
        assert!((99..=100).contains(&count(3)));
        assert!((99..=100).contains(&count(200)));
    }

    #[test]
    fn particles_expire_and_stay_bounded() {
        let mut effects = Effects::new();
        for _ in 0..300 {
            effects.explosion(DVec3::ZERO, Vec3::ZERO, 2.0);
        }
        assert_eq!(effects.particles.len(), LIMIT);
        for _ in 0..200 {
            effects.step(0.05);
        }
        assert!(effects.particles.is_empty() && effects.flashes().next().is_none());
    }

    #[test]
    fn sprites_are_sorted_back_to_front() {
        let near = glow(vec3(0.0, 0.0, -5.0), 1.0, Vec3::ONE);
        let far = glow(vec3(0.0, 0.0, -50.0), 1.0, Vec3::ONE);
        let sorted = Effects::new().sprites(DVec3::ZERO, &[near, far]);
        assert_eq!(sorted[0].place[2], -50.0);
    }
}
