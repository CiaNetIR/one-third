//! Challenges of the new game modes: air race, takeoff and landing, bomber
//! strike and the hypersonic and space trial.

use glam::DVec3;
use simulation::iran::Airport;
use simulation::terrain;

use crate::mission::Mode;

/// Radius of a race ring, in metres.
pub(crate) const RING_RADIUS: f64 = 150.0;

/// State of the challenge of the current mode.
#[derive(Debug, Clone)]
pub(crate) struct Challenge {
    pub(crate) mode: Mode,
    /// Checkpoint rings of the race, centres in NED metres.
    pub(crate) rings: Vec<DVec3>,
    /// Next ring to fly through.
    pub(crate) next: usize,
    /// Seconds since the start.
    pub(crate) time: f64,
    /// Best finished race time, in seconds.
    pub(crate) best: Option<f64>,
    /// Whether the challenge is finished.
    pub(crate) done: bool,
    /// Ground targets of the bombing run.
    pub(crate) targets: Vec<DVec3>,
    /// Bit mask of destroyed targets.
    pub(crate) hits: usize,
    /// Bombs in the air.
    pub(crate) bombs: Vec<Bomb>,
    /// Whether the landing challenge has taken off.
    pub(crate) took_off: bool,
    /// Score of the landing, 0..=100.
    pub(crate) landing_score: Option<u32>,
    /// Highest Mach number reached.
    pub(crate) best_mach: f64,
    /// Highest altitude reached, in metres.
    pub(crate) best_altitude: f64,
    /// Latest message.
    pub(crate) note: String,
    previous: Option<DVec3>,
}

/// A bomb falling from the aircraft.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bomb {
    pub(crate) position: DVec3,
    pub(crate) velocity: DVec3,
}

fn runway_frame(airport: &Airport, along: f64, across: f64, up: f64) -> DVec3 {
    let (north, east) = airport.world(along, across);
    let ground = terrain::surface(north, east).max(0.0);
    DVec3::new(north, east, -(ground + up))
}

impl Challenge {
    pub(crate) fn new(mode: Mode, airport: &Airport) -> Option<Self> {
        if !mode.is_challenge() {
            return None;
        }
        let mut rings = Vec::new();
        if mode == Mode::Race {
            // A scenic loop: out along the runway, a wide turn and back.
            let legs = [
                (2_500.0, 0.0, 260.0),
                (5_000.0, 300.0, 380.0),
                (7_200.0, 1_600.0, 520.0),
                (7_600.0, 3_800.0, 640.0),
                (6_000.0, 5_600.0, 520.0),
                (3_600.0, 6_000.0, 400.0),
                (1_600.0, 4_800.0, 320.0),
                (600.0, 2_600.0, 260.0),
                (1_200.0, 400.0, 220.0),
                (3_000.0, -200.0, 300.0),
            ];
            rings = legs
                .iter()
                .map(|&(a, c, u)| runway_frame(airport, a, c, u))
                .collect();
        }
        let targets = if mode == Mode::Bomber {
            [(9_000.0, 1_500.0), (11_500.0, -1_200.0), (14_000.0, 600.0)]
                .iter()
                .map(|&(a, c)| runway_frame(airport, a, c, 0.0))
                .collect()
        } else {
            Vec::new()
        };
        Some(Self {
            mode,
            rings,
            next: 0,
            time: 0.0,
            best: None,
            done: false,
            targets,
            hits: 0,
            bombs: Vec::new(),
            took_off: false,
            landing_score: None,
            best_mach: 0.0,
            best_altitude: 0.0,
            note: String::new(),
            previous: None,
        })
    }

    /// Advances the race: counts a ring when the flight path crosses its disc.
    pub(crate) fn fly(&mut self, position: DVec3, dt: f64) {
        if !self.done {
            self.time += dt;
        }
        let crossed = matches!(
            (self.previous, self.rings.get(self.next)),
            (Some(before), Some(ring)) if crosses(before, position, *ring, RING_RADIUS)
        );
        if self.mode == Mode::Race && !self.done && crossed {
            self.next += 1;
            self.note = format!("حلقهٔ {} از {}", self.next, self.rings.len());
            if self.next == self.rings.len() {
                self.done = true;
                self.best = Some(self.best.map_or(self.time, |b| b.min(self.time)));
                self.note = "پایان مسابقه".to_owned();
            }
        }
        self.previous = Some(position);
    }

    /// Releases a bomb from the aircraft.
    pub(crate) fn drop_bomb(&mut self, position: DVec3, velocity: DVec3) {
        if self.mode == Mode::Bomber && !self.done {
            self.bombs.push(Bomb { position, velocity });
        }
    }

    /// Advances falling bombs and scores hits on the targets.
    pub(crate) fn bombs_step(&mut self, dt: f64) {
        let mut landed = Vec::new();
        for bomb in &mut self.bombs {
            bomb.velocity.z += 9.81 * dt;
            bomb.position += bomb.velocity * dt;
            let ground = terrain::surface(bomb.position.x, bomb.position.y).max(0.0);
            if -bomb.position.z <= ground {
                landed.push(bomb.position);
            }
        }
        self.bombs.retain(|b| {
            let ground = terrain::surface(b.position.x, b.position.y).max(0.0);
            -b.position.z > ground
        });
        for hit in landed {
            for (index, target) in self.targets.iter().enumerate() {
                let flat = DVec3::new(hit.x - target.x, hit.y - target.y, 0.0).length();
                if flat < 260.0 && self.hits & (1 << index) == 0 {
                    self.hits |= 1 << index;
                    self.note = "هدف نابود شد".to_owned();
                }
            }
        }
        if self.mode == Mode::Bomber
            && !self.targets.is_empty()
            && self.hits.count_ones() as usize == self.targets.len()
        {
            self.done = true;
        }
    }

    /// Notes a takeoff.
    pub(crate) fn airborne(&mut self, on_ground: bool, height: f64) {
        if self.mode == Mode::Landing && !on_ground && height > 30.0 {
            self.took_off = true;
        }
    }

    /// Scores a touchdown of the landing challenge.
    pub(crate) fn touchdown(&mut self, sink_rate: f64, position: DVec3, airport: &Airport) {
        if self.mode != Mode::Landing || !self.took_off || self.landing_score.is_some() {
            return;
        }
        let score = landing_score(sink_rate, position, airport);
        self.landing_score = Some(score);
        self.done = true;
        self.note = format!("امتیاز فرود: {score} از ۱۰۰");
    }

    /// Tracks records of the hypersonic trial.
    pub(crate) fn record(&mut self, mach: f64, altitude: f64) {
        self.best_mach = self.best_mach.max(mach);
        self.best_altitude = self.best_altitude.max(altitude);
        if self.mode == Mode::Hypersonic && altitude > 100_000.0 {
            self.done = true;
        }
    }

    /// Number of destroyed targets.
    pub(crate) fn destroyed(&self) -> usize {
        self.hits.count_ones() as usize
    }
}

/// Whether the segment from a to b passes through the disc of the ring.
pub(crate) fn crosses(a: DVec3, b: DVec3, ring: DVec3, radius: f64) -> bool {
    let ab = b - a;
    let len2 = ab.length_squared();
    let t = if len2 > 1e-9 {
        ((ring - a).dot(ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a + ab * t - ring).length() < radius
}

/// Score of a landing from the sink rate and the distance from the centre line.
pub(crate) fn landing_score(sink_rate: f64, position: DVec3, airport: &Airport) -> u32 {
    let sink = sink_rate.abs();
    let sink_points = (60.0 * (1.0 - ((sink - 1.0) / 4.0).clamp(0.0, 1.0))).max(0.0);
    let (sin, cos) = airport.heading.to_radians().sin_cos();
    let dn = position.x - airport.north;
    let de = position.y - airport.east;
    let across = (-dn * sin + de * cos).abs();
    let line_points = 40.0 * (1.0 - (across / 30.0).clamp(0.0, 1.0));
    (sink_points + line_points).round() as u32
}

/// Minutes and seconds for the timer.
pub(crate) fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0);
    format!("{:02}:{:05.2}", (s / 60.0) as u32, s % 60.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use simulation::iran::AIRPORTS;

    #[test]
    fn race_counts_rings_in_order_and_keeps_the_best_time() {
        let mut race = Challenge::new(Mode::Race, &AIRPORTS[0]).expect("race");
        assert_eq!(race.rings.len(), 10);
        let first = race.rings[0];
        race.fly(first - DVec3::X * 600.0, 0.0);
        // Flying through the second ring first does not count.
        race.fly(race.rings[1], 1.0);
        assert_eq!(race.next, 0);
        for ring in race.rings.clone() {
            race.fly(ring + DVec3::new(0.0, 3.0, 0.0), 5.0);
        }
        assert_eq!(race.next, 10);
        assert!(race.done);
        assert!(race.best.is_some());
        assert_eq!(clock(65.5), "01:05.50");
    }

    #[test]
    fn landing_score_rewards_soft_and_centred_touchdowns() {
        let airport = &AIRPORTS[0];
        let centre = runway_frame(airport, 0.0, 0.0, 0.0);
        let soft = landing_score(1.0, centre, airport);
        let hard = landing_score(4.5, centre, airport);
        let off = landing_score(1.0, runway_frame(airport, 0.0, 25.0, 0.0), airport);
        assert!(soft > hard && soft > off, "{soft} {hard} {off}");
        assert!(soft >= 95, "{soft}");
        let mut landing = Challenge::new(Mode::Landing, airport).expect("landing");
        landing.touchdown(1.0, centre, airport);
        assert!(landing.landing_score.is_none(), "must take off first");
        landing.airborne(false, 80.0);
        landing.touchdown(1.2, centre, airport);
        assert!(landing.landing_score.is_some());
    }

    #[test]
    fn bombs_fall_and_hit_targets_below_the_bomber() {
        let mut run = Challenge::new(Mode::Bomber, &AIRPORTS[0]).expect("bomber");
        assert_eq!(run.targets.len(), 3);
        for target in run.targets.clone() {
            // Release so that the bomb travels about the distance to the target.
            let height = 3_000.0;
            let fall = (2.0 * height / 9.81f64).sqrt();
            let speed = 220.0;
            let heading = (target - runway_frame(&AIRPORTS[0], 0.0, 0.0, 0.0)).normalize();
            let flat = DVec3::new(heading.x, heading.y, 0.0).normalize();
            run.drop_bomb(
                target - flat * speed * fall - DVec3::Z * height,
                flat * speed,
            );
        }
        for _ in 0..4_000 {
            run.bombs_step(1.0 / 60.0);
        }
        assert!(run.bombs.is_empty());
        assert_eq!(run.destroyed(), 3, "hits {}", run.hits);
        assert!(run.done);
    }
}
