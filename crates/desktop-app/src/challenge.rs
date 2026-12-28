//! Challenges of the new game modes: air race, takeoff and landing, bomber
//! strike and the hypersonic and space trial.

use std::sync::{Mutex, MutexGuard, PoisonError};

use glam::DVec3;
use simulation::iran::Airport;
use simulation::terrain;

use crate::mission::Mode;

/// Radius of a race ring, in metres.
pub(crate) const RING_RADIUS: f64 = 150.0;

/// Number of race courses.
pub(crate) const COURSES: usize = 3;

/// Persian names of the race courses.
pub(crate) const COURSE_NAMES: [&str; COURSES] =
    ["حلقهٔ دیدنی", "درهٔ کم‌ارتفاع", "فراز و نشیب کوهستان"];

/// Legs of each course in the runway frame: metres along the runway, to its
/// right and above the ground. The first course is the original scenic loop.
const COURSE_LEGS: [&[(f64, f64, f64)]; COURSES] = [
    &[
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
    ],
    // Low and fast: tight left-right slalom close to the ground.
    &[
        (1_500.0, 0.0, 160.0),
        (3_600.0, 900.0, 120.0),
        (5_400.0, -700.0, 140.0),
        (7_200.0, 1_000.0, 110.0),
        (9_000.0, -600.0, 150.0),
        (10_200.0, 1_200.0, 260.0),
        (9_000.0, 3_200.0, 380.0),
        (6_600.0, 3_600.0, 300.0),
        (4_400.0, 2_400.0, 180.0),
        (2_600.0, 1_000.0, 130.0),
        (1_000.0, -400.0, 120.0),
        (2_200.0, -1_600.0, 200.0),
    ],
    // Mountain run: steep climbs and dives with hard turns at the top.
    &[
        (2_000.0, 0.0, 300.0),
        (4_500.0, -600.0, 1_100.0),
        (6_800.0, 400.0, 1_900.0),
        (8_600.0, 2_400.0, 1_300.0),
        (7_400.0, 4_600.0, 500.0),
        (5_000.0, 5_400.0, 1_400.0),
        (2_600.0, 4_400.0, 2_100.0),
        (800.0, 2_200.0, 1_200.0),
        (1_400.0, -200.0, 400.0),
        (3_400.0, -1_200.0, 900.0),
    ],
];

/// Par time of each course for three stars, in seconds: about 260-270 m/s along the legs.
const COURSE_PAR: [f64; COURSES] = [100.0, 110.0, 110.0];

/// State of the challenge of the current mode.
#[derive(Debug, Clone)]
pub(crate) struct Challenge {
    pub(crate) mode: Mode,
    /// Checkpoint rings of the race, centres in NED metres.
    pub(crate) rings: Vec<DVec3>,
    /// Direction of flight through each ring, a unit vector in NED.
    pub(crate) normals: Vec<DVec3>,
    /// Next ring to fly through.
    pub(crate) next: usize,
    /// Seconds since the start.
    pub(crate) time: f64,
    /// Best finished race time of this course, in seconds.
    pub(crate) best: Option<f64>,
    /// Whether the challenge is finished.
    pub(crate) done: bool,
    /// Race course, index into [`COURSE_NAMES`].
    pub(crate) course: usize,
    /// Stars of the finished race, 1..=3.
    pub(crate) stars: Option<u8>,
    /// Whether the finished race set a new record.
    pub(crate) new_record: bool,
    /// Rings the aircraft flew past without passing through.
    pub(crate) missed: u32,
    /// Ground targets of the bombing run.
    pub(crate) targets: Vec<DVec3>,
    /// Bit mask of destroyed targets.
    pub(crate) hits: usize,
    /// Bombs in the air.
    pub(crate) bombs: Vec<Bomb>,
    /// Bombs still on board.
    pub(crate) bombs_left: u32,
    /// Best accuracy grade of each target: 0 miss, 1 hit, 2 close, 3 direct.
    pub(crate) grades: Vec<u8>,
    /// Frame time not yet simulated, for fixed bomb steps.
    bomb_clock: f64,
    /// Whether the landing challenge has taken off.
    pub(crate) took_off: bool,
    /// Score of the landing, 0..=100.
    pub(crate) landing_score: Option<u32>,
    /// Breakdown of the landing score.
    pub(crate) landing: Option<LandingReport>,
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

/// Where a race starts: in the air, 2 500 m before the runway centre.
fn race_start(airport: &Airport) -> DVec3 {
    runway_frame(airport, -2_500.0, 0.0, 1_300.0)
}

/// Rings and flight directions of a course.
pub(crate) fn course_rings(course: usize, airport: &Airport) -> (Vec<DVec3>, Vec<DVec3>) {
    let rings: Vec<DVec3> = COURSE_LEGS[course % COURSES]
        .iter()
        .map(|&(a, c, u)| runway_frame(airport, a, c, u))
        .collect();
    let mut normals = Vec::with_capacity(rings.len());
    let mut from = race_start(airport);
    for (index, ring) in rings.iter().enumerate() {
        let ahead = rings
            .get(index + 1)
            .map_or(*ring - from, |next| *next - *ring);
        // Average of the legs into and out of the ring, so the disc faces the flight.
        let along = if index + 1 < rings.len() {
            (*ring - from).normalize_or(DVec3::X) + ahead.normalize_or(DVec3::X)
        } else {
            *ring - from
        };
        normals.push(along.normalize_or(DVec3::X));
        from = *ring;
    }
    (rings, normals)
}

/// Par time of a course, in seconds.
pub(crate) fn par_time(course: usize) -> f64 {
    COURSE_PAR[course % COURSES]
}

/// Stars for a finished race: three at or below par, two up to 1.3 par, else one.
pub(crate) fn race_stars(time: f64, par: f64) -> u8 {
    if time <= par {
        3
    } else if time <= par * 1.3 {
        2
    } else {
        1
    }
}

/// Star rating in words, for the HUD font which has no star glyphs.
pub(crate) fn star_text(stars: u8) -> String {
    format!("{} از ۳ ستاره", stars.min(3))
}

/// Records of the race courses, kept for the whole run of the program so that
/// a new flight still knows the best times.
#[derive(Debug)]
struct RaceRecords {
    best: [Option<f64>; COURSES],
    stars: [u8; COURSES],
    /// Course of the next race; every new race moves on to the next course.
    next_course: usize,
}

static RECORDS: Mutex<RaceRecords> = Mutex::new(RaceRecords {
    best: [None; COURSES],
    stars: [0; COURSES],
    next_course: 0,
});

fn records() -> MutexGuard<'static, RaceRecords> {
    RECORDS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Best time and best star rating of a course.
pub(crate) fn course_record(course: usize) -> (Option<f64>, u8) {
    let records = records();
    let course = course % COURSES;
    (records.best[course], records.stars[course])
}

/// Stores a finished race; returns whether it is a new record.
fn save_record(course: usize, time: f64, stars: u8) -> bool {
    let mut records = records();
    let course = course % COURSES;
    records.stars[course] = records.stars[course].max(stars);
    let better = records.best[course].is_none_or(|best| time < best);
    if better {
        records.best[course] = Some(time);
    }
    better
}

fn take_course() -> usize {
    let mut records = records();
    let course = records.next_course % COURSES;
    records.next_course = (course + 1) % COURSES;
    course
}

impl Challenge {
    pub(crate) fn new(mode: Mode, airport: &Airport) -> Option<Self> {
        let course = if mode == Mode::Race { take_course() } else { 0 };
        Self::with_course(mode, airport, course)
    }

    /// Like [`Self::new`], with the race course chosen.
    pub(crate) fn with_course(mode: Mode, airport: &Airport, course: usize) -> Option<Self> {
        if !mode.is_challenge() {
            return None;
        }
        let course = course % COURSES;
        let (rings, normals) = if mode == Mode::Race {
            course_rings(course, airport)
        } else {
            (Vec::new(), Vec::new())
        };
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
            normals,
            next: 0,
            time: 0.0,
            best: course_record(course).0,
            done: false,
            course,
            stars: None,
            new_record: false,
            missed: 0,
            grades: vec![0; targets.len()],
            targets,
            hits: 0,
            bombs: Vec::new(),
            bombs_left: BOMB_LOAD,
            bomb_clock: 0.0,
            took_off: false,
            landing_score: None,
            landing: None,
            best_mach: 0.0,
            best_altitude: 0.0,
            note: String::new(),
            previous: None,
        })
    }

    /// Direction of flight through a ring.
    pub(crate) fn normal(&self, index: usize) -> DVec3 {
        self.normals.get(index).copied().unwrap_or(DVec3::X)
    }

    /// Advances the race: counts the next ring when the flight path crosses
    /// its disc in the direction of the course.
    pub(crate) fn fly(&mut self, position: DVec3, dt: f64) {
        if !self.done {
            self.time += dt;
        }
        let next_ring = match (
            self.previous,
            self.rings.get(self.next),
            self.normals.get(self.next),
        ) {
            (Some(before), Some(&ring), Some(&normal)) => Some((before, ring, normal)),
            _ => None,
        };
        if let Some((before, ring, normal)) = next_ring {
            if self.mode == Mode::Race && !self.done {
                if crosses_forward(before, position, ring, normal, RING_RADIUS) {
                    self.next += 1;
                    self.note = format!("حلقهٔ {} از {}", self.next, self.rings.len());
                    if self.next == self.rings.len() {
                        self.done = true;
                        let stars = race_stars(self.time, par_time(self.course));
                        self.stars = Some(stars);
                        self.new_record = save_record(self.course, self.time, stars);
                        self.best = course_record(self.course).0;
                        self.note = "پایان مسابقه".to_owned();
                    }
                } else {
                    // Past the plane of the ring without going through it: missed.
                    let before_side = (before - ring).dot(normal);
                    let side = (position - ring).dot(normal);
                    if before_side < 0.0 && side >= 0.0 {
                        self.missed += 1;
                        self.note = "حلقه را از دست دادید؛ برگردید".to_owned();
                    }
                }
            }
        }
        self.previous = Some(position);
    }

    /// Releases a bomb from the aircraft.
    pub(crate) fn drop_bomb(&mut self, position: DVec3, velocity: DVec3) {
        if self.mode == Mode::Bomber && !self.done && self.bombs_left > 0 && self.bombs.len() < 24 {
            self.bombs_left -= 1;
            self.bombs.push(Bomb { position, velocity });
        }
    }

    /// Advances falling bombs by the frame time in fixed 1/120 s steps, so the
    /// fall does not depend on the frame rate. Returns ground impacts.
    pub(crate) fn bombs_step(&mut self, dt: f64) -> Vec<DVec3> {
        let mut impacts = Vec::new();
        if self.mode != Mode::Bomber {
            return impacts;
        }
        self.bomb_clock += dt.clamp(0.0, 0.25);
        while self.bomb_clock >= BOMB_STEP {
            self.bomb_clock -= BOMB_STEP;
            impacts.extend(self.bombs_fixed_step(BOMB_STEP));
        }
        impacts
    }

    /// One fixed step of bomb flight: gravity and quadratic drag.
    fn bombs_fixed_step(&mut self, dt: f64) -> Vec<DVec3> {
        let mut landed = Vec::new();
        for bomb in &mut self.bombs {
            let speed = bomb.velocity.length();
            let drag = bomb.velocity * (-BOMB_DRAG * speed);
            bomb.velocity += (DVec3::Z * 9.81 + drag) * dt;
            bomb.position += bomb.velocity * dt;
            let ground = terrain::surface(bomb.position.x, bomb.position.y).max(0.0);
            if -bomb.position.z <= ground {
                landed.push(DVec3::new(bomb.position.x, bomb.position.y, -ground));
            }
        }
        self.bombs.retain(|b| {
            let ground = terrain::surface(b.position.x, b.position.y).max(0.0);
            -b.position.z > ground
        });
        for hit in &landed {
            for (index, target) in self.targets.iter().enumerate() {
                let flat = DVec3::new(hit.x - target.x, hit.y - target.y, 0.0).length();
                let grade = accuracy_grade(flat);
                if grade > self.grades[index] {
                    self.grades[index] = grade;
                }
                if grade > 0 && self.hits & (1 << index) == 0 {
                    self.hits |= 1 << index;
                    self.note = match grade {
                        3 => "اصابت مستقیم! هدف نابود شد",
                        2 => "اصابت نزدیک؛ هدف نابود شد",
                        _ => "هدف نابود شد",
                    }
                    .to_owned();
                }
            }
        }
        let all_hit =
            !self.targets.is_empty() && self.hits.count_ones() as usize == self.targets.len();
        let out_of_bombs = self.bombs_left == 0 && self.bombs.is_empty();
        if !self.done && (all_hit || out_of_bombs) {
            self.done = true;
        }
        landed
    }

    /// Accuracy points of the bombing run.
    pub(crate) fn bomb_points(&self) -> u32 {
        self.grades.iter().map(|&g| u32::from(g)).sum()
    }

    /// Stars of the bombing run, 0..=3.
    pub(crate) fn bomb_stars(&self) -> u8 {
        bomb_stars(self.bomb_points(), self.targets.len())
    }

    /// Notes a takeoff.
    pub(crate) fn airborne(&mut self, on_ground: bool, height: f64) {
        if self.mode == Mode::Landing && !on_ground && height > 30.0 {
            self.took_off = true;
        }
    }

    /// Scores a touchdown of the landing challenge.
    pub(crate) fn touchdown(&mut self, touch: Touchdown, position: DVec3, airport: &Airport) {
        if self.mode != Mode::Landing || !self.took_off || self.landing_score.is_some() {
            return;
        }
        let report = landing_report(&touch, position, airport);
        self.landing_score = Some(report.total);
        self.landing = Some(report);
        self.done = true;
        self.note = format!("امتیاز فرود: {} از ۱۰۰", report.total);
    }

    /// Tracks records of the hypersonic trial.
    pub(crate) fn record(&mut self, mach: f64, altitude: f64) {
        if mach.is_finite() {
            self.best_mach = self.best_mach.max(mach);
        }
        if altitude.is_finite() {
            self.best_altitude = self.best_altitude.max(altitude);
        }
        if self.mode == Mode::Hypersonic
            && altitude.is_finite()
            && altitude > 100_000.0
            && !self.done
        {
            self.done = true;
            self.note = "از جو زمین خارج شدید!".to_owned();
        }
    }

    /// Takes the latest announcement once, so the HUD can display it.
    pub(crate) fn take_note(&mut self) -> Option<String> {
        (!self.note.is_empty()).then(|| std::mem::take(&mut self.note))
    }

    /// Number of destroyed targets.
    pub(crate) fn destroyed(&self) -> usize {
        self.hits.count_ones() as usize
    }
}

/// Whether the segment from a to b passes through the disc of the ring in the
/// direction of `normal`: it must cross the plane of the ring from the front
/// side to the back side, inside the radius.
pub(crate) fn crosses_forward(a: DVec3, b: DVec3, ring: DVec3, normal: DVec3, radius: f64) -> bool {
    let n = normal.normalize_or(DVec3::X);
    let (da, db) = ((a - ring).dot(n), (b - ring).dot(n));
    if da >= 0.0 || db < 0.0 {
        return false;
    }
    let t = da / (da - db);
    let hit = a + (b - a) * t;
    (hit - ring).length() <= radius
}

/// Whether the segment from a to b passes within `radius` of the ring centre.
#[cfg(test)]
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

/// Glide slope of the approach, in degrees.
pub(crate) const GLIDE_SLOPE_DEG: f64 = 3.0;
/// Runway threshold on the approach side, metres along the runway from its centre.
pub(crate) const THRESHOLD_ALONG: f64 = -1_500.0;
/// Aiming point of the glide slope, metres along the runway.
pub(crate) const AIM_ALONG: f64 = -1_150.0;
/// Touchdown zone, metres along the runway.
pub(crate) const ZONE_START: f64 = -1_350.0;
pub(crate) const ZONE_END: f64 = -750.0;
/// Half width of the runway, in metres.
pub(crate) const RUNWAY_HALF_WIDTH: f64 = 30.0;

/// What is known about a touchdown.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Touchdown {
    /// Vertical speed at contact, m/s.
    pub(crate) sink_rate: f64,
    /// Heading of the aircraft, radians.
    pub(crate) heading: f64,
    /// Bank angle, radians, positive right wing down.
    pub(crate) roll: f64,
    /// Whether the landing gear is down.
    pub(crate) gear_down: bool,
}

/// Landing score split into its parts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LandingReport {
    pub(crate) sink: f64,
    pub(crate) centreline: f64,
    pub(crate) zone: f64,
    pub(crate) heading: f64,
    pub(crate) bank: f64,
    /// Metres along the runway and to its right at touchdown.
    pub(crate) along: f64,
    pub(crate) across: f64,
    /// Heading error from the runway direction, degrees.
    pub(crate) heading_error: f64,
    /// Bank angle, degrees.
    pub(crate) bank_angle: f64,
    pub(crate) sink_rate: f64,
    pub(crate) gear_down: bool,
    pub(crate) total: u32,
    pub(crate) stars: u8,
}

/// Height above the runway of the 3° glide slope at a point, in metres.
/// Zero at and beyond the aiming point.
pub(crate) fn glide_slope_height(along: f64) -> f64 {
    (AIM_ALONG - along).max(0.0) * GLIDE_SLOPE_DEG.to_radians().tan()
}

/// Deviations from the approach path at a position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ApproachDeviation {
    /// Metres along the runway and to its right.
    pub(crate) along: f64,
    pub(crate) across: f64,
    /// Height above the runway, in metres.
    pub(crate) height: f64,
    /// Height minus the glide-slope height: positive means too high.
    pub(crate) vertical: f64,
    /// Distance to the aiming point along the runway, in metres.
    pub(crate) to_aim: f64,
}

pub(crate) fn approach_deviation(position: DVec3, airport: &Airport) -> ApproachDeviation {
    let (along, across) = airport.local(position.x, position.y);
    let height = -position.z - airport.elevation();
    ApproachDeviation {
        along,
        across,
        height,
        vertical: height - glide_slope_height(along),
        to_aim: AIM_ALONG - along,
    }
}

fn ramp(value: f64, full: f64, zero: f64) -> f64 {
    (1.0 - ((value - full) / (zero - full)).clamp(0.0, 1.0)).clamp(0.0, 1.0)
}

/// Landing report from the sink rate, the centre line, the touchdown zone
/// along the runway, the heading alignment and the bank angle.
pub(crate) fn landing_report(
    touch: &Touchdown,
    position: DVec3,
    airport: &Airport,
) -> LandingReport {
    let (along, across) = airport.local(position.x, position.y);
    let sink_rate = touch.sink_rate.abs();
    // Full marks up to 1.2 m/s, none at 5 m/s.
    let sink = 30.0 * ramp(sink_rate, 1.2, 5.0);
    // Full within 3 m of the centre line, none at 30 m.
    let centreline = 25.0 * ramp(across.abs(), 3.0, RUNWAY_HALF_WIDTH);
    // Full inside the touchdown zone, falling off over 600 m outside it, and
    // none before the threshold or past the far end.
    let outside = (ZONE_START - along).max(along - ZONE_END).max(0.0);
    let mut zone = 20.0 * ramp(outside, 0.0, 600.0);
    if along < THRESHOLD_ALONG || along > -THRESHOLD_ALONG {
        zone = 0.0;
    }
    let runway = airport.heading.to_radians();
    let mut error = (touch.heading - runway).rem_euclid(std::f64::consts::TAU);
    if error > std::f64::consts::PI {
        error -= std::f64::consts::TAU;
    }
    let heading_error = error.to_degrees();
    // Full within 2°, none at 15°.
    let heading = 15.0 * ramp(heading_error.abs(), 2.0, 15.0);
    let bank_angle = touch.roll.to_degrees();
    // Full within 2°, none at 10°.
    let bank = 10.0 * ramp(bank_angle.abs(), 2.0, 10.0);
    let mut total = sink + centreline + zone + heading + bank;
    if !touch.gear_down {
        total *= 0.5;
    }
    let total = total.round().clamp(0.0, 100.0) as u32;
    let stars = landing_stars(total);
    LandingReport {
        sink,
        centreline,
        zone,
        heading,
        bank,
        along,
        across,
        heading_error,
        bank_angle,
        sink_rate,
        gear_down: touch.gear_down,
        total,
        stars,
    }
}

/// Stars for a landing score.
pub(crate) fn landing_stars(score: u32) -> u8 {
    if score >= 85 {
        3
    } else if score >= 65 {
        2
    } else if score >= 40 {
        1
    } else {
        0
    }
}

/// Persian rating of a landing.
pub(crate) fn landing_rating(stars: u8) -> &'static str {
    match stars {
        3 => "فرود عالی",
        2 => "فرود خوب",
        1 => "فرود قابل قبول",
        _ => "فرود ناموفق",
    }
}

/// Score of a landing from the sink rate and the distance from the centre line.
#[cfg(test)]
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

/// Bomb load of the bomber.
pub(crate) const BOMB_LOAD: u32 = 6;
/// Fixed step of bomb physics, in seconds.
const BOMB_STEP: f64 = 1.0 / 120.0;
/// Quadratic drag factor of a bomb, per metre.
const BOMB_DRAG: f64 = 4.0e-5;
/// Radius of a target, the same as the drawn outer ring, in metres.
pub(crate) const TARGET_RADIUS: f64 = 220.0;

/// Persian names of the targets.
pub(crate) const TARGET_NAMES: [&str; 3] = ["ایستگاه رادار", "انبار مهمات", "پناهگاه"];

/// Accuracy grade of an impact at `flat` metres from the target centre:
/// 3 direct, 2 close, 1 hit, 0 miss.
pub(crate) fn accuracy_grade(flat: f64) -> u8 {
    if flat <= TARGET_RADIUS / 3.0 {
        3
    } else if flat <= TARGET_RADIUS * 2.0 / 3.0 {
        2
    } else if flat <= TARGET_RADIUS {
        1
    } else {
        0
    }
}

/// Stars from accuracy points: three for at least 80% of the maximum.
pub(crate) fn bomb_stars(points: u32, targets: usize) -> u8 {
    let max = (targets * 3).max(1) as u32;
    if points * 10 >= max * 8 {
        3
    } else if points * 10 >= max * 5 {
        2
    } else if points > 0 {
        1
    } else {
        0
    }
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

    /// Flies straight through a ring along its normal.
    fn through(race: &mut Challenge, index: usize, dt: f64) {
        let ring = race.rings[index];
        let n = race.normal(index);
        race.fly(ring - n * 400.0, dt);
        race.fly(ring + n * 400.0, dt);
    }

    fn race(course: usize) -> Challenge {
        Challenge::with_course(Mode::Race, &AIRPORTS[0], course).expect("race")
    }

    #[test]
    fn race_counts_rings_in_order_and_keeps_the_best_time() {
        let mut race = race(0);
        assert_eq!(race.rings.len(), 10);
        // Flying through the second ring first does not count.
        let n1 = race.normal(1);
        race.fly(race.rings[1] - n1 * 300.0, 0.5);
        race.fly(race.rings[1] + n1 * 300.0, 0.5);
        assert_eq!(race.next, 0);
        for index in 0..race.rings.len() {
            through(&mut race, index, 2.5);
        }
        assert_eq!(race.next, 10);
        assert!(race.done);
        assert!(race.best.is_some());
        assert_eq!(clock(65.5), "01:05.50");
    }

    #[test]
    fn a_ring_counts_only_when_its_plane_is_crossed_forwards_inside_the_disc() {
        let ring = DVec3::new(0.0, 0.0, -1_000.0);
        let n = DVec3::X;
        // Straight through the middle, forwards.
        assert!(crosses_forward(
            ring - n * 100.0,
            ring + n * 100.0,
            ring,
            n,
            150.0
        ));
        // Backwards through the middle.
        assert!(!crosses_forward(
            ring + n * 100.0,
            ring - n * 100.0,
            ring,
            n,
            150.0
        ));
        // Passing beside the ring, inside the old sphere but outside the disc.
        let side = DVec3::Y * 200.0;
        assert!(crosses(
            ring - n * 100.0 + side,
            ring + n * 100.0 + side,
            ring,
            250.0
        ));
        assert!(!crosses_forward(
            ring - n * 100.0 + side,
            ring + n * 100.0 + side,
            ring,
            n,
            150.0
        ));
        // Flying past the ring in front of its plane without crossing it.
        assert!(!crosses_forward(
            ring - n * 20.0 - DVec3::Y * 300.0,
            ring - n * 20.0 + DVec3::Y * 300.0,
            ring,
            n,
            150.0
        ));
        // Coming close to the centre from behind and leaving again.
        assert!(!crosses_forward(
            ring + n * 300.0,
            ring + n * 10.0,
            ring,
            n,
            150.0
        ));
        // A diagonal pass through the disc.
        assert!(crosses_forward(
            ring - n * 200.0 - DVec3::Y * 100.0,
            ring + n * 200.0 + DVec3::Y * 100.0,
            ring,
            n,
            150.0
        ));
    }

    #[test]
    fn missing_a_ring_is_counted_and_the_ring_stays_next() {
        let mut race = race(0);
        let ring = race.rings[0];
        let n = race.normal(0);
        let beside = DVec3::Z.cross(n).normalize() * 400.0;
        race.fly(ring - n * 500.0 + beside, 0.0);
        race.fly(ring + n * 500.0 + beside, 1.0);
        assert_eq!(race.next, 0);
        assert_eq!(race.missed, 1);
        // Coming back through it forwards counts.
        race.fly(ring - n * 300.0, 1.0);
        race.fly(ring + n * 300.0, 1.0);
        assert_eq!(race.next, 1);
    }

    #[test]
    fn every_course_can_be_flown_ring_by_ring() {
        for course in 0..COURSES {
            let mut race = race(course);
            assert!(race.rings.len() >= 10, "course {course}");
            assert_eq!(race.normals.len(), race.rings.len());
            for normal in &race.normals {
                assert!((normal.length() - 1.0).abs() < 1e-9);
            }
            for index in 0..race.rings.len() {
                through(&mut race, index, 1.0);
            }
            assert!(race.done, "course {course}");
            assert!(race.stars.is_some());
        }
        // The courses differ.
        let a = course_rings(0, &AIRPORTS[0]).0;
        let b = course_rings(1, &AIRPORTS[0]).0;
        let c = course_rings(2, &AIRPORTS[0]).0;
        assert!(a != b && b != c && a != c);
    }

    #[test]
    fn rings_stay_above_the_ground_on_every_airport() {
        for airport in simulation::iran::airports() {
            for course in 0..COURSES {
                for ring in course_rings(course, airport).0 {
                    let ground = terrain::surface(ring.x, ring.y).max(0.0);
                    assert!(-ring.z - ground >= 80.0, "{} course {course}", airport.name);
                }
            }
        }
    }

    #[test]
    fn new_races_cycle_through_the_courses() {
        let courses: Vec<usize> = (0..4)
            .map(|_| {
                Challenge::new(Mode::Race, &AIRPORTS[0])
                    .expect("race")
                    .course
            })
            .collect();
        for pair in courses.windows(2) {
            assert_eq!(pair[1], (pair[0] + 1) % COURSES, "{courses:?}");
        }
    }

    #[test]
    fn stars_follow_the_par_time() {
        assert_eq!(race_stars(70.0, 80.0), 3);
        assert_eq!(race_stars(80.0, 80.0), 3);
        assert_eq!(race_stars(100.0, 80.0), 2);
        assert_eq!(race_stars(104.0, 80.0), 2);
        assert_eq!(race_stars(120.0, 80.0), 1);
        assert_eq!(star_text(2), "2 از ۳ ستاره");
        assert_eq!(star_text(0), "0 از ۳ ستاره");
    }

    #[test]
    fn records_survive_a_new_flight_and_keep_the_best_time() {
        let course = 1;
        let fly_all = |step: f64| {
            let mut race = race(course);
            for index in 0..race.rings.len() {
                through(&mut race, index, step);
            }
            race
        };
        let fast = fly_all(2.0);
        assert!(fast.done);
        let record = course_record(course).0.expect("record");
        assert!(record <= fast.time);
        // A new flight, as after returning to the menu, still shows the record.
        assert_eq!(race(course).best, Some(record));
        let slow = fly_all(9.0);
        assert!(slow.time > fast.time);
        // A slower race never replaces the record, whoever else raced.
        let after = course_record(course).0.expect("record");
        assert!(after <= record && after <= slow.time);
        assert_eq!(slow.best, Some(after));
        assert_eq!(race(course).best, Some(after));
        assert!(course_record(course).1 >= 1);
    }

    #[test]
    fn a_record_only_improves_and_reports_new_records() {
        // Direct checks of the store, independent of flights.
        let course = 7 % COURSES;
        let first = save_record(course, 500.0, 1);
        let _ = first;
        let before = course_record(course).0.expect("record");
        assert!(!save_record(course, before + 10.0, 1));
        assert_eq!(course_record(course).0, Some(before));
        assert!(save_record(course, before - 1.0, 3));
        assert_eq!(course_record(course).0, Some(before - 1.0));
        assert_eq!(course_record(course).1, 3);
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
        let soft = Touchdown {
            sink_rate: 1.0,
            heading: airport.heading.to_radians(),
            roll: 0.0,
            gear_down: true,
        };
        landing.touchdown(soft, centre, airport);
        assert!(landing.landing_score.is_none(), "must take off first");
        landing.airborne(false, 80.0);
        landing.touchdown(soft, centre, airport);
        assert!(landing.landing_score.is_some());
    }

    #[test]
    fn bombs_fall_and_hit_targets_below_the_bomber() {
        let mut run = Challenge::new(Mode::Bomber, &AIRPORTS[0]).expect("bomber");
        assert_eq!(run.targets.len(), 3);
        assert_eq!(run.bombs_left, BOMB_LOAD);
        for target in run.targets.clone() {
            run.drop_bomb(target - DVec3::Z * 3_000.0, DVec3::ZERO);
        }
        assert_eq!(run.bombs_left, BOMB_LOAD - 3);
        for _ in 0..4_000 {
            run.bombs_step(1.0 / 60.0);
        }
        assert!(run.bombs.is_empty());
        assert_eq!(run.destroyed(), 3, "hits {}", run.hits);
        assert_eq!(run.bomb_stars(), 3);
        assert!(run.done);
    }

    #[test]
    fn bomb_flight_does_not_depend_on_the_frame_rate_and_drag_slows_it() {
        let fall = |frame: f64| {
            let mut run = Challenge::new(Mode::Bomber, &AIRPORTS[0]).expect("bomber");
            let target = run.targets[0];
            run.drop_bomb(target - DVec3::Z * 3_000.0, DVec3::X * 220.0);
            let mut t = 0.0;
            while !run.bombs.is_empty() && t < 120.0 {
                run.bombs_step(frame);
                t += frame;
            }
            (t, run.grades[0])
        };
        let (t30, _) = fall(1.0 / 30.0);
        let (t60, _) = fall(1.0 / 60.0);
        let (t144, _) = fall(1.0 / 144.0);
        assert!((t30 - t60).abs() < 0.05, "{t30} {t60}");
        assert!((t144 - t60).abs() < 0.05, "{t144} {t60}");
        // With drag the bomb covers less ground than in a vacuum.
        let mut run = Challenge::new(Mode::Bomber, &AIRPORTS[0]).expect("bomber");
        let target = run.targets[0];
        let start = target - DVec3::Z * 3_000.0;
        run.drop_bomb(start, DVec3::X * 220.0);
        let mut last = start;
        while let Some(bomb) = run.bombs.first() {
            last = bomb.position;
            run.bombs_step(1.0 / 60.0);
        }
        let travelled = (last.x - start.x).hypot(last.y - start.y);
        let drop = -start.z - terrain::surface(start.x, start.y).max(0.0);
        let vacuum = 220.0 * (2.0 * drop / 9.81).sqrt();
        assert!(travelled < vacuum, "{travelled} vs {vacuum}");
    }

    #[test]
    fn accuracy_grades_and_stars_follow_the_distance() {
        assert_eq!(accuracy_grade(0.0), 3);
        assert_eq!(accuracy_grade(TARGET_RADIUS / 3.0), 3);
        assert_eq!(accuracy_grade(TARGET_RADIUS / 2.0), 2);
        assert_eq!(accuracy_grade(TARGET_RADIUS), 1);
        assert_eq!(accuracy_grade(TARGET_RADIUS + 1.0), 0);
        assert_eq!(accuracy_grade(240.0), 0, "outside the drawn ring");
        assert_eq!(bomb_stars(9, 3), 3);
        assert_eq!(bomb_stars(8, 3), 3);
        assert_eq!(bomb_stars(5, 3), 2);
        assert_eq!(bomb_stars(2, 3), 1);
        assert_eq!(bomb_stars(0, 3), 0);
    }

    #[test]
    fn the_bomb_load_is_finite_and_the_run_ends_when_it_is_gone() {
        let mut run = Challenge::new(Mode::Bomber, &AIRPORTS[0]).expect("bomber");
        let far = run.targets[0] + DVec3::new(5_000.0, 5_000.0, -2_000.0);
        for _ in 0..BOMB_LOAD + 2 {
            run.drop_bomb(far, DVec3::ZERO);
        }
        assert_eq!(run.bombs_left, 0);
        assert_eq!(run.bombs.len(), BOMB_LOAD as usize);
        assert!(!run.done);
        for _ in 0..6_000 {
            run.bombs_step(1.0 / 60.0);
        }
        assert!(run.bombs.is_empty());
        assert!(run.done);
        assert_eq!(run.destroyed(), 0);
        assert_eq!(run.bomb_stars(), 0);
    }

    fn perfect() -> Touchdown {
        Touchdown {
            sink_rate: 0.8,
            heading: AIRPORTS[0].heading.to_radians(),
            roll: 0.0,
            gear_down: true,
        }
    }

    #[test]
    fn a_perfect_landing_in_the_touchdown_zone_scores_full_marks() {
        let airport = &AIRPORTS[0];
        let at = runway_frame(airport, -1_050.0, 0.0, 0.0);
        let report = landing_report(&perfect(), at, airport);
        assert_eq!(report.total, 100, "{report:?}");
        assert_eq!(report.stars, 3);
        assert_eq!(landing_rating(report.stars), "فرود عالی");
    }

    #[test]
    fn every_landing_factor_lowers_the_score() {
        let airport = &AIRPORTS[0];
        let zone = runway_frame(airport, -1_050.0, 0.0, 0.0);
        let best = landing_report(&perfect(), zone, airport).total;
        let hard = landing_report(
            &Touchdown {
                sink_rate: 3.5,
                ..perfect()
            },
            zone,
            airport,
        );
        let off_line = landing_report(
            &perfect(),
            runway_frame(airport, -1_050.0, 18.0, 0.0),
            airport,
        );
        let long = landing_report(&perfect(), runway_frame(airport, 300.0, 0.0, 0.0), airport);
        let short = landing_report(
            &perfect(),
            runway_frame(airport, -1_800.0, 0.0, 0.0),
            airport,
        );
        let crab = landing_report(
            &Touchdown {
                heading: (airport.heading + 8.0f64).to_radians(),
                ..perfect()
            },
            zone,
            airport,
        );
        let banked = landing_report(
            &Touchdown {
                roll: 6.0f64.to_radians(),
                ..perfect()
            },
            zone,
            airport,
        );
        let gear_up = landing_report(
            &Touchdown {
                gear_down: false,
                ..perfect()
            },
            zone,
            airport,
        );
        for (name, report) in [
            ("hard", hard),
            ("off line", off_line),
            ("long", long),
            ("short", short),
            ("crab", crab),
            ("banked", banked),
            ("gear up", gear_up),
        ] {
            assert!(report.total < best, "{name}: {} vs {best}", report.total);
        }
        assert_eq!(short.zone, 0.0, "before the threshold");
        assert!(long.zone < 20.0);
        assert!(
            (crab.heading_error - 8.0).abs() < 1e-6,
            "{}",
            crab.heading_error
        );
        assert_eq!(gear_up.total, 50);
    }

    #[test]
    fn landing_stars_follow_the_score() {
        assert_eq!(landing_stars(100), 3);
        assert_eq!(landing_stars(85), 3);
        assert_eq!(landing_stars(84), 2);
        assert_eq!(landing_stars(65), 2);
        assert_eq!(landing_stars(64), 1);
        assert_eq!(landing_stars(40), 1);
        assert_eq!(landing_stars(39), 0);
    }

    #[test]
    fn the_glide_slope_is_three_degrees_to_the_aiming_point() {
        assert_eq!(glide_slope_height(AIM_ALONG), 0.0);
        assert_eq!(glide_slope_height(AIM_ALONG + 500.0), 0.0);
        let far = glide_slope_height(AIM_ALONG - 1_000.0);
        assert!((far - 1_000.0 * 3.0f64.to_radians().tan()).abs() < 1e-9);
        assert!((far - 52.4).abs() < 0.1, "{far}");
        let airport = &AIRPORTS[3];
        let point = |across: f64, up: f64| {
            let (north, east) = airport.world(AIM_ALONG - 4_000.0, across);
            DVec3::new(north, east, -(airport.elevation() + up))
        };
        let on = point(0.0, glide_slope_height(AIM_ALONG - 4_000.0));
        let dev = approach_deviation(on, airport);
        assert!(dev.vertical.abs() < 1e-6, "{}", dev.vertical);
        assert!(dev.across.abs() < 1e-6);
        assert!((dev.to_aim - 4_000.0).abs() < 1e-6);
        let high = point(25.0, glide_slope_height(AIM_ALONG - 4_000.0) + 40.0);
        let dev = approach_deviation(high, airport);
        assert!((dev.vertical - 40.0).abs() < 1e-6);
        assert!((dev.across - 25.0).abs() < 1e-6, "{}", dev.across);
    }

    #[test]
    fn the_landing_report_is_kept_after_touchdown() {
        let airport = &AIRPORTS[0];
        let mut landing = Challenge::new(Mode::Landing, airport).expect("landing");
        landing.airborne(false, 80.0);
        landing.touchdown(
            perfect(),
            runway_frame(airport, -1_050.0, 0.0, 0.0),
            airport,
        );
        let report = landing.landing.expect("report");
        assert_eq!(Some(report.total), landing.landing_score);
        assert!(landing.done);
    }
}
