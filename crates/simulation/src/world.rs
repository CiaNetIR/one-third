use aircraft_systems::FuelSystem;
use combat::{
    GunSolution, LaunchContext, LockState, Missile, MissileOutcome, MissileSpec, PilotCommands,
    Projectile, Rng, RotaryCannon, Situation, TargetTrack, Weapon, WeaponKind, decoy_probability,
    gun_solution, segment_distance,
};
use flight_model::{ControlInputs, EntityId, FlightState, atmosphere, attitude};
use glam::DVec3;

use crate::car::{self, Car, CarKind, DriveInput};
use crate::iran::{self, Airport};
use crate::{Craft, Jet, JetStatus, STRUCTURE, Team, city, space, terrain};

const PLAYER: EntityId = EntityId(0);
/// Hit sphere of an aircraft for gun rounds, in metres.
const HULL_RADIUS: f64 = 7.0;
/// Time a round exists, in seconds.
const BULLET_LIFE: f64 = 2.6;
/// Burn time of a countermeasure, in seconds.
const FLARE_LIFE: f64 = 4.0;
/// Pause between waves, in seconds.
const INTERMISSION: f64 = 6.0;
/// Height above ground at which a scramble meets its first wave, in metres.
const SCRAMBLE_HEIGHT: f64 = 450.0;
/// Time to rearm and refuel a parked aircraft, in seconds.
const SERVICE_TIME: f64 = 5.0;
/// Time until an empty weapon is filled again in a peaceful sky, in seconds.
const REARM_TIME: f64 = 8.0;
/// Reach of the walk from the aircraft to a car, in metres.
const WALK: f64 = 60.0;
/// Share of missile damage that the player takes.
const PLAYER_ARMOUR: f64 = 0.36;
/// Cruise speed of light-speed flight, in m/s.
const WARP_SPEED: f64 = 3_200.0;
/// Height above the ground below which warp slows down and pulls up, in metres.
const WARP_CLEARANCE: f64 = 120.0;
/// Speed above which the craft is slowed after light speed ends, in m/s.
const WARP_SETTLE_SPEED: f64 = 650.0;
/// Rate at which light speed calms the rotation of the craft, per second.
const WARP_DAMPING: f64 = 60.0;

/// Bits of [`World::warnings`].
pub mod warning {
    /// Close to the stall.
    pub const STALL: u32 = 1;
    /// Terrain ahead.
    pub const PULL_UP: u32 = 2;
    /// Little fuel left.
    pub const LOW_FUEL: u32 = 4;
    /// Leaving the combat area.
    pub const BOUNDARY: u32 = 8;
    /// Low and slow with the landing gear up.
    pub const GEAR: u32 = 16;
}

/// Player commands for one step.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerInput {
    /// Flight controls.
    pub controls: ControlInputs,
    /// Gun trigger, held.
    pub fire_gun: bool,
    /// Launch a missile, on the press.
    pub fire_missile: bool,
    /// Release countermeasures, held.
    pub flares: bool,
    /// Select the next target, on the press.
    pub next_target: bool,
    /// Switch between infrared and radar missiles, on the press.
    pub switch_weapon: bool,
    /// Leave the aircraft for a car or return to it, on the press.
    pub enter: bool,
    /// Commands for the car, while the player drives.
    pub drive: DriveInput,
    /// Switch the light-speed (warp) flight on or off, on the press.
    pub warp: bool,
}

/// Mission progress.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    /// Peaceful flight: nobody attacks and nothing is scored.
    Free,
    /// On the runway or climbing out; the first wave waits for the player.
    Scramble,
    /// Bandits are in the air.
    Fighting,
    /// Waiting for the next wave; the value is the time left.
    Intermission(f64),
    /// The player was shot down or crashed; the value is the time since then.
    GameOver(f64),
}

/// Radar warning receiver state, in rising urgency.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RadarWarning {
    /// No emitters.
    Quiet,
    /// Bandits are searching.
    Searched,
    /// A bandit is locking the player.
    Locked,
    /// A missile is homing on the player.
    Missile {
        /// Direction to the missile in the world frame.
        direction: DVec3,
        /// Distance in metres.
        range: f64,
    },
}

/// Weapon responsible for a hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitKind {
    /// Gun round.
    Gun,
    /// Missile blast.
    Missile,
    /// Terrain or water.
    Ground,
}

/// Something that happened during a step and needs an effect or a sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// An aircraft was hit.
    Hit {
        /// Point of impact.
        position: DVec3,
        /// Aircraft that was hit.
        victim: EntityId,
        /// Aircraft that fired.
        shooter: EntityId,
        /// Weapon.
        kind: HitKind,
    },
    /// A warhead or aircraft exploded.
    Explosion {
        /// Centre.
        position: DVec3,
        /// Velocity of the debris.
        velocity: DVec3,
        /// Relative size; 1 is a missile warhead.
        size: f64,
    },
    /// A round or missile struck the surface.
    Impact {
        /// Point of impact.
        position: DVec3,
        /// Whether it struck water.
        water: bool,
    },
    /// A missile left the rail.
    Launch {
        /// Launch position.
        position: DVec3,
        /// Aircraft that fired.
        shooter: EntityId,
        /// Whether it is a radar missile.
        radar: bool,
    },
    /// A countermeasure was released.
    Flare {
        /// Release position.
        position: DVec3,
        /// Aircraft that released it.
        owner: EntityId,
    },
    /// A countermeasure decoyed a missile.
    Decoyed {
        /// Position of the missile.
        position: DVec3,
        /// Aircraft that escaped.
        target: EntityId,
    },
    /// An aircraft was shot down or crashed.
    Kill {
        /// Position of the victim.
        position: DVec3,
        /// Victim.
        victim: EntityId,
        /// Aircraft credited with the kill.
        shooter: EntityId,
        /// Cause.
        kind: HitKind,
    },
    /// The player's wheels met the ground.
    Touchdown {
        /// Contact point.
        position: DVec3,
        /// Vertical speed in m/s.
        sink_rate: f64,
    },
    /// The player's landing gear started to move.
    Gear {
        /// Whether it extends.
        down: bool,
    },
    /// The player's aircraft was rearmed and refuelled on the runway.
    Serviced,
    /// Empty weapons were filled again in a peaceful sky.
    Rearmed,
    /// The player got into a car.
    EnteredCar {
        /// Model of the car.
        kind: CarKind,
    },
    /// The player returned to the aircraft.
    LeftCar,
    /// The player cannot change the vehicle while it moves or flies.
    MustStop,
    /// The player's car hit something.
    Bump {
        /// Where the car is.
        position: DVec3,
        /// Speed of the impact in m/s.
        speed: f64,
    },
    /// The player docked with the space station.
    Docked,
    /// The player crossed the edge of space.
    Space {
        /// Whether the crossing was upwards.
        leaving: bool,
    },
    /// The player reached a landmark for the first time.
    Landmark {
        /// Its name in Persian.
        name: &'static str,
    },
    /// A new wave arrived.
    Wave {
        /// Wave number, starting at 1.
        number: u32,
    },
}

/// A gun round in flight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bullet {
    /// Ballistic state.
    pub body: Projectile,
    /// Aircraft that fired.
    pub shooter: EntityId,
    /// Side that fired.
    pub team: Team,
    /// Damage on impact.
    pub damage: f64,
    /// Seconds since it was fired.
    pub age: f64,
    /// Whether the round carries a tracer.
    pub tracer: bool,
}

/// A burning countermeasure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flare {
    /// Entity identifier, so that missiles can track it.
    pub id: EntityId,
    /// Ballistic state.
    pub body: Projectile,
    /// Seconds since release.
    pub age: f64,
}

/// The complete simulated world.
#[derive(Debug, Clone)]
pub struct World {
    jets: Vec<Jet>,
    bullets: Vec<Bullet>,
    missiles: Vec<(EntityId, Missile)>,
    flares: Vec<Flare>,
    events: Vec<Event>,
    stage: Stage,
    wave: u32,
    score: u32,
    kills: u32,
    difficulty: f64,
    autopilot: bool,
    time: f64,
    next_id: u32,
    rounds_fired: u32,
    parked: f64,
    docked: bool,
    visited: u32,
    dry: f64,
    cars: Vec<Car>,
    driving: Option<usize>,
    /// Whether the player asked for light speed.
    warp_on: bool,
    /// How far the light-speed flight has ramped up, 0..=1.
    warp: f64,
    /// Whether light speed left the craft faster than normal flight.
    warp_settling: bool,
    /// Hangar aircraft of the player, if one was chosen.
    fleet: Option<usize>,
    rng: Rng,
}

impl World {
    /// Starts a mission. `difficulty` runs from 0 (easy) to 1 (hard).
    pub fn new(seed: u32, difficulty: f64) -> Self {
        let difficulty = difficulty.clamp(0.0, 1.0);
        let state = FlightState {
            position: DVec3::new(-9_000.0, -2_000.0, -3_200.0),
            velocity: DVec3::X * 250.0,
            ..FlightState::default()
        };
        let mut world = Self {
            jets: vec![Jet::new(PLAYER, Team::Blue, state, 0.9, seed)],
            bullets: Vec::new(),
            missiles: Vec::new(),
            flares: Vec::new(),
            events: Vec::new(),
            stage: Stage::Fighting,
            wave: 0,
            score: 0,
            kills: 0,
            difficulty,
            autopilot: false,
            time: 0.0,
            next_id: 1,
            rounds_fired: 0,
            parked: 0.0,
            docked: false,
            visited: 0,
            dry: 0.0,
            cars: Vec::new(),
            driving: None,
            warp_on: false,
            warp: 0.0,
            warp_settling: false,
            fleet: None,
            rng: Rng::new(seed ^ 0xA5A5),
        };
        world.spawn_wave();
        world
    }

    /// Starts a mission on the runway of the airbase, engines idling.
    ///
    /// The first wave arrives once the player has climbed out.
    pub fn scramble(seed: u32, difficulty: f64) -> Self {
        Self::scramble_from(&iran::ISLAND, seed, difficulty)
    }

    /// Like [`Self::scramble`], from any airport.
    pub fn scramble_from(airport: &Airport, seed: u32, difficulty: f64) -> Self {
        let player = Jet::parked(Craft::Fighter, PLAYER, airport, seed);
        let mut world = Self::with_player(player, seed);
        world.difficulty = difficulty.clamp(0.0, 1.0);
        world
    }

    /// Starts a mission in the air above an airport, against the first wave.
    pub fn intercept(airport: &Airport, seed: u32, difficulty: f64) -> Self {
        let state = airborne(airport, 2_600.0, 250.0);
        let mut world = Self::with_player(Jet::new(PLAYER, Team::Blue, state, 0.9, seed), seed);
        world.difficulty = difficulty.clamp(0.0, 1.0);
        world.stage = Stage::Fighting;
        world.spawn_wave();
        world
    }

    /// Starts a peaceful flight from a runway. No enemy ever appears in it.
    pub fn free(craft: Craft, airport: &Airport, seed: u32) -> Self {
        let mut world = Self::with_player(Jet::parked(craft, PLAYER, airport, seed), seed);
        world.stage = Stage::Free;
        world
    }

    /// Starts a peaceful flight in the air above an airport.
    pub fn free_airborne(craft: Craft, airport: &Airport, seed: u32) -> Self {
        let speed = if craft == Craft::Airliner {
            170.0
        } else {
            220.0
        };
        Self::free_at(craft, airborne(airport, 1_300.0, speed), seed)
    }

    /// Starts a peaceful flight in orbit, in sight of the space station.
    pub fn orbit(seed: u32) -> Self {
        let state = FlightState {
            position: space::STATION + DVec3::new(-900.0, 60.0, 25.0),
            velocity: DVec3::X * 20.0,
            ..FlightState::default()
        };
        Self::free_at(Craft::Spacecraft, state, seed)
    }

    /// Starts a peaceful flight in any state.
    pub fn free_at(craft: Craft, state: FlightState, seed: u32) -> Self {
        let player = Jet::of_type(craft, PLAYER, Team::Blue, state, 0.9, seed);
        let mut world = Self::with_player(player, seed);
        world.stage = Stage::Free;
        world
    }

    /// Moves the start of the player forwards and to the right, in metres, so
    /// that friends do not start inside each other.
    pub fn shift_start(&mut self, ahead: f64, right: f64) {
        let state = *self.player().state();
        let (sin, cos) = attitude::to_heading_pitch_roll(state.attitude).0.sin_cos();
        let offset = DVec3::new(ahead * cos - right * sin, ahead * sin + right * cos, 0.0);
        self.jets[0].relocate(FlightState {
            position: state.position + offset,
            ..state
        });
    }

    /// Whether this is a flight without enemies.
    pub fn is_peaceful(&self) -> bool {
        self.stage == Stage::Free || (self.wave == 0 && matches!(self.stage, Stage::GameOver(_)))
    }

    /// Whether the player's ship hangs in the clamps of the space station.
    pub fn is_docked(&self) -> bool {
        self.docked
    }

    /// Starts a quiet world around an existing aircraft, which must have id 0.
    pub fn with_player(player: Jet, seed: u32) -> Self {
        let mut world = Self::new(seed, 0.0);
        world.jets = vec![player];
        world.events.clear();
        world.stage = Stage::Scramble;
        world.wave = 0;
        world.park_cars();
        world
    }

    /// Whether the player can fire: the fighter always carries live weapons.
    pub fn is_armed(&self) -> bool {
        let player = self.player();
        player.craft == Craft::Fighter && player.carries_weapons() && self.driving.is_none()
    }

    /// Cars on the map: three behind the closest terminal, and three that the
    /// player finds beside the aircraft.
    pub fn cars(&self) -> &[Car] {
        &self.cars
    }

    /// The car that the player drives.
    pub fn driving(&self) -> Option<&Car> {
        self.driving.and_then(|index| self.cars.get(index))
    }

    /// Whether the player can change between the aircraft and a car now.
    pub fn can_change_vehicle(&self) -> bool {
        if self.cars.is_empty() {
            return false;
        }
        match self.driving() {
            Some(car) => car.is_stopped(),
            None => {
                let jet = self.player();
                jet.is_alive()
                    && !self.autopilot
                    && self.bandits_left() == 0
                    && jet.on_ground()
                    && jet.state().velocity.length() < 2.5
            }
        }
    }

    /// Puts the cars at the closest airport.
    fn park_cars(&mut self) {
        // v0.7.0: cars are gone, so nothing is parked and no car memory is kept.
        self.cars.clear();
        self.driving = None;
    }

    #[expect(dead_code, reason = "cars were removed in v0.7.0")]
    /// The three cars abreast next to the aircraft, on the side that is free.
    fn cars_beside(&self) -> [Car; 3] {
        let jet = self.player();
        let state = jet.state();
        let heading = attitude::to_heading_pitch_roll(state.attitude).0;
        let (sin, cos) = heading.sin_cos();
        let reach = if jet.craft == Craft::Airliner {
            27.0
        } else {
            14.0
        };
        let place = |side: f64, slot: f64| {
            let (ahead, right) = (1.0, side * (reach + 3.6 * slot));
            (
                state.position.x + ahead * cos - right * sin,
                state.position.y + ahead * sin + right * cos,
            )
        };
        let free = |side: f64| {
            (0..3).all(|slot| {
                let (north, east) = place(side, f64::from(slot));
                !car::is_blocked(north, east)
            })
        };
        let side = if free(1.0) { 1.0 } else { -1.0 };
        let mut slot = 0.0;
        CarKind::ALL.map(|kind| {
            let (north, east) = place(side, slot);
            slot += 1.0;
            Car::new(kind, north, east, heading)
        })
    }

    /// Changes between the aircraft and a car.
    fn change_vehicle(&mut self) {
        if !self.can_change_vehicle() {
            self.events.push(Event::MustStop);
            return;
        }
        if let Some(index) = self.driving.take() {
            self.cars[index].stop();
            self.events.push(Event::LeftCar);
            return;
        }
        let own = self.player().state().position;
        let gap = |car: &Car| (car.pose.position - own).truncate().length();
        if self.cars.iter().all(|car| gap(car) > WALK) {
            self.park_cars();
        }
        let nearest =
            (0..self.cars.len()).min_by(|a, b| gap(&self.cars[*a]).total_cmp(&gap(&self.cars[*b])));
        if let Some(index) = nearest {
            self.driving = Some(index);
            self.events.push(Event::EnteredCar {
                kind: self.cars[index].kind,
            });
        }
    }

    /// Whether the player has switched light speed on.
    pub fn warp_on(&self) -> bool {
        self.warp_on
    }

    /// How far light speed has ramped up, from 0 to 1.
    pub fn warp(&self) -> f64 {
        self.warp
    }

    /// Light speed: ramps the player's craft up to a warp cruise and back.
    ///
    /// The craft keeps its own physics; warp only blends its velocity towards
    /// a fast cruise along the nose, so switching off hands control back
    /// smoothly. Close to the ground the cruise slows and the nose is lifted,
    /// so warp never flies the craft into terrain.
    fn warp_flight(&mut self, toggle: bool, dt: f64) {
        let jet = &mut self.jets[0];
        // Light speed was removed: the toggle never engages warp.
        let _ = toggle;
        self.warp_on = false;
        if !jet.is_alive() {
            self.warp_on = false;
        }
        let state = *jet.state();
        let ground = terrain::surface(state.position.x, state.position.y).max(0.0);
        let clearance = state.altitude() - ground;
        let want = f64::from(u8::from(self.warp_on && !jet.on_ground()));
        let rate = if want > self.warp { 0.45 } else { 0.7 };
        self.warp += (want - self.warp) * (1.0 - (-rate * dt).exp());
        if want == 0.0 && self.warp < 1e-3 {
            self.warp = 0.0;
        }
        let speed = state.velocity.length();
        if self.warp > 0.0 {
            self.warp_settling = true;
        }
        if self.warp <= 0.0 {
            // After light speed the craft is still far faster than its wings
            // were built for; bleed that speed off and calm the rotation so
            // the hand-back to normal flight stays stable.
            if speed <= WARP_SETTLE_SPEED || jet.on_ground() {
                self.warp_settling = false;
            }
            if self.warp_settling && speed > WARP_SETTLE_SPEED && jet.is_alive() && !jet.on_ground()
            {
                let calm = (-12.0 * dt).exp();
                let mut settled = state;
                settled.velocity = state.velocity * (WARP_SETTLE_SPEED / speed).max(calm);
                settled.angular_velocity = state.angular_velocity * calm;
                if settled.velocity.is_finite() && settled.angular_velocity.is_finite() {
                    jet.relocate(settled);
                }
            }
            return;
        }
        // Wings at several times the speed of sound shake the craft apart;
        // light speed holds the rotation down so the flight stays smooth.
        {
            let mut steady = state;
            steady.angular_velocity =
                state.angular_velocity * (-WARP_DAMPING * self.warp * dt).exp();
            if steady.angular_velocity.is_finite() {
                jet.relocate(steady);
            }
        }
        let nose = state.attitude * DVec3::X;
        let heading = if speed > 1.0 {
            state.velocity / speed
        } else {
            nose
        };
        // Steer the flight path towards the nose while warp is strong.
        let mut direction = heading.lerp(nose, (2.0 * dt).min(1.0) * self.warp);
        direction = direction.try_normalize().unwrap_or(nose);
        // Near the ground, keep the path from pointing down and slow down.
        let room = ((clearance - 15.0) / (WARP_CLEARANCE * 3.0)).clamp(0.08, 1.0);
        if clearance < WARP_CLEARANCE * 3.0 {
            let climb = direction.z.min(-0.02);
            direction = DVec3::new(direction.x, direction.y, climb)
                .try_normalize()
                .unwrap_or(nose);
        }
        let cruise = WARP_SPEED * room;
        let desired = if room < 1.0 {
            cruise
        } else {
            cruise.max(speed)
        };
        let target = direction * desired;
        let velocity = state.velocity.lerp(target, self.warp);
        if velocity.is_finite() {
            jet.set_velocity(velocity);
        }
        // Never let one step carry the craft through the ground.
        let next = state.position + jet.state().velocity * dt;
        let floor = terrain::surface(next.x, next.y)
            .max(terrain::surface(state.position.x, state.position.y))
            + 12.0;
        if -next.z < floor && !jet.on_ground() {
            let mut lifted = *jet.state();
            lifted.position.z = -floor;
            if lifted.velocity.z > 0.0 {
                lifted.velocity.z = 0.0;
            }
            if lifted.position.is_finite() && lifted.velocity.is_finite() {
                jet.relocate(lifted);
            }
        }
    }

    /// Moves the player's car.
    fn drive(&mut self, input: &PlayerInput, dt: f64) {
        if input.enter {
            self.change_vehicle();
        }
        let Some(index) = self.driving else {
            return;
        };
        if input.drive.next {
            let car = &mut self.cars[index];
            car.kind = car.kind.next();
            let kind = car.kind;
            self.events.push(Event::EnteredCar { kind });
        }
        let hull = if self.player().craft == Craft::Airliner {
            3.6
        } else {
            2.4
        };
        let jet = self.player().state().position;
        let others: Vec<DVec3> = (0..self.cars.len())
            .filter(|other| *other != index)
            .map(|other| self.cars[other].pose.position)
            .collect();
        let solid = |north: f64, east: f64| {
            let near = |p: DVec3, reach: f64| (p.x - north).hypot(p.y - east) < reach;
            near(jet, hull) || others.iter().any(|p| near(*p, 1.0)) || car::is_blocked(north, east)
        };
        let car = &mut self.cars[index];
        if let Some(speed) = car.step(&input.drive, solid, dt) {
            let position = car.pose.position;
            self.events.push(Event::Bump { position, speed });
        }
    }

    /// Hands the player's aircraft to a computer pilot, for the menu backdrop.
    pub fn set_autopilot(&mut self, enabled: bool) {
        self.autopilot = enabled;
    }

    /// Flies the player in a hangar aircraft.
    pub fn fit_aircraft(&mut self, index: usize) {
        if self.jets[0].craft == Craft::Fighter {
            self.jets[0].fit_aircraft(index);
            self.fleet = Some(index);
        }
    }

    /// Hangar aircraft of the player, if one was chosen.
    pub fn fleet(&self) -> Option<usize> {
        self.fleet
    }

    /// The player's aircraft.
    pub fn player(&self) -> &Jet {
        &self.jets[0]
    }

    /// Every aircraft; the player is first.
    pub fn jets(&self) -> &[Jet] {
        &self.jets
    }

    /// Rounds in flight.
    pub fn bullets(&self) -> &[Bullet] {
        &self.bullets
    }

    /// Missiles in flight.
    pub fn missiles(&self) -> &[(EntityId, Missile)] {
        &self.missiles
    }

    /// Burning countermeasures.
    pub fn flares(&self) -> &[Flare] {
        &self.flares
    }

    /// Mission progress.
    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// Current wave, starting at 1.
    pub fn wave(&self) -> u32 {
        self.wave
    }

    /// Score.
    pub fn score(&self) -> u32 {
        self.score
    }

    /// Bandits shot down.
    pub fn kills(&self) -> u32 {
        self.kills
    }

    /// Bandits that can still fight.
    pub fn bandits_left(&self) -> usize {
        self.jets[1..].iter().filter(|jet| jet.is_alive()).count()
    }

    /// Simulated time in seconds.
    pub fn time(&self) -> f64 {
        self.time
    }

    /// Takes the events raised since the last call.
    pub fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Where the player must aim to hit the selected target with the gun.
    pub fn gun_solution(&self) -> Option<GunSolution> {
        let player = self.player();
        let target = self.jet(player.target?)?;
        let state = player.state();
        let track = target.track();
        if track.position.distance(state.position) > 2_600.0 {
            return None;
        }
        gun_solution(state.position, state.velocity, &track, player.air.density)
    }

    /// Radar warning receiver of the player.
    pub fn radar_warning(&self) -> RadarWarning {
        let own = self.player().state().position;
        let nearest = self
            .missiles
            .iter()
            .filter(|(_, missile)| missile.target == Some(PLAYER))
            .map(|(_, missile)| missile.body.position - own)
            .min_by(|a, b| a.length().total_cmp(&b.length()));
        if let Some(offset) = nearest {
            return RadarWarning::Missile {
                direction: offset.normalize_or_zero(),
                range: offset.length(),
            };
        }
        let bandits = || self.jets[1..].iter().filter(|jet| jet.is_alive());
        if bandits().any(|jet| jet.lock.state() != LockState::Searching) {
            RadarWarning::Locked
        } else if bandits().next().is_some() {
            RadarWarning::Searched
        } else {
            RadarWarning::Quiet
        }
    }

    /// Active cockpit warnings as a set of [`warning`] bits.
    pub fn warnings(&self) -> u32 {
        let player = self.player();
        if !player.is_alive() {
            return 0;
        }
        let state = player.state();
        let mut bits = 0;
        let landing =
            player.gear.is_down() && terrain::on_airfield(state.position.x, state.position.y);
        if player.on_ground() {
            return bits;
        }
        if player.air.angle_of_attack > 0.89 * player.craft.airframe().max_angle_of_attack
            && player.air.true_airspeed < 150.0
            && space::authority(&player.air) < 0.5
        {
            bits |= warning::STALL;
        }
        if clearance(state, 4.5) < 40.0 && !landing && player.gear.extension() < 0.5 {
            bits |= warning::PULL_UP;
        }
        if player.fuel.remaining() < 0.15 * player.fuel.capacity() {
            bits |= warning::LOW_FUEL;
        }
        if !terrain::in_bounds(state.position.x, state.position.y) {
            bits |= warning::BOUNDARY;
        }
        if player.gear.extension() < 0.5
            && player.height() < 200.0
            && player.air.true_airspeed < 105.0
            && state.velocity.z > 0.0
        {
            bits |= warning::GEAR;
        }
        bits
    }

    /// Advances the world by one fixed step.
    pub fn step(&mut self, input: &PlayerInput, dt: f64) {
        self.time += dt;
        self.select_target(input.next_target);
        self.drive(input, dt);
        let waiting = PlayerInput {
            controls: ControlInputs {
                brakes: 1.0,
                gear: 1.0,
                flaps: input.controls.flaps,
                ..ControlInputs::default()
            },
            ..PlayerInput::default()
        };
        let input = if self.driving.is_some() {
            &waiting
        } else {
            input
        };
        for index in 0..self.jets.len() {
            self.fly(index, input, dt);
        }
        self.step_bullets(dt);
        self.step_missiles(dt);
        self.step_flares(dt);
        self.step_stage(dt);
        // Keep the player at index 0; drop wrecks.
        let mut index = 0;
        self.jets.retain(|jet| {
            index += 1;
            index == 1 || jet.status != JetStatus::Destroyed
        });
    }

    fn jet(&self, id: EntityId) -> Option<&Jet> {
        self.jets.iter().find(|jet| jet.id == id)
    }

    fn new_id(&mut self) -> EntityId {
        self.next_id += 1;
        EntityId(self.next_id)
    }

    fn track(&self, id: EntityId) -> Option<TargetTrack> {
        if let Some(jet) = self.jet(id) {
            return (jet.status != JetStatus::Destroyed).then(|| jet.track());
        }
        self.flares
            .iter()
            .find(|flare| flare.id == id)
            .map(|flare| TargetTrack {
                id,
                position: flare.body.position,
                velocity: flare.body.velocity,
                age: 0.0,
            })
    }

    /// Keeps a valid player target, or picks the next one on request.
    fn select_target(&mut self, next: bool) {
        let own = *self.jets[0].state();
        let mut candidates: Vec<(f64, EntityId)> = self.jets[1..]
            .iter()
            .filter(|jet| jet.is_alive())
            .map(|jet| {
                let offset = jet.state().position - own.position;
                let range = offset.length().max(1.0);
                // Prefer what is in front, then what is close.
                let angle = own.forward().dot(offset / range).clamp(-1.0, 1.0).acos();
                (angle + range / 12_000.0, jet.id)
            })
            .collect();
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        let current = self.jets[0]
            .target
            .filter(|id| candidates.iter().any(|(_, other)| other == id));
        self.jets[0].target = if next && candidates.len() > 1 {
            candidates
                .iter()
                .map(|(_, id)| *id)
                .find(|id| Some(*id) != current)
        } else {
            current.or(candidates.first().map(|(_, id)| *id))
        };
    }

    fn fly(&mut self, index: usize, input: &PlayerInput, dt: f64) {
        match self.jets[index].status {
            JetStatus::Destroyed => return,
            JetStatus::Falling(time) => {
                self.jets[index].step(dt);
                let state = *self.jets[index].state();
                let ground = terrain::surface(state.position.x, state.position.y);
                if time <= dt || state.altitude() <= ground {
                    self.explode(state.position, state.velocity * 0.4, 2.2);
                    self.jets[index].status = JetStatus::Destroyed;
                } else {
                    self.jets[index].status = JetStatus::Falling(time - dt);
                }
                return;
            }
            JetStatus::Alive => {}
        }

        let commands = if index == 0 && !self.autopilot {
            let armed = self.is_armed();
            let jet = &mut self.jets[0];
            if input.switch_weapon {
                jet.selected = match jet.selected {
                    WeaponKind::InfraredMissile => WeaponKind::RadarMissile,
                    _ => WeaponKind::InfraredMissile,
                };
                jet.lock.reset();
            }
            PilotCommands {
                controls: input.controls,
                fire_gun: input.fire_gun && armed,
                fire_missile: input.fire_missile && armed,
                countermeasure: input.flares && armed,
            }
        } else {
            self.computer_commands(index, dt)
        };

        let target = self.jets[index]
            .target
            .and_then(|id| self.jet(id))
            .filter(|jet| jet.is_alive())
            .map(|jet| (jet.id, jet.state().position));
        let jet = &mut self.jets[index];
        let was_on_ground = jet.on_ground();
        let gear_command = jet.controls.gear;
        jet.controls = commands.controls;
        jet.step(dt);
        jet.missile_cooldown -= dt;
        jet.flare_cooldown -= dt;
        let spec = jet.missile_spec();
        let state = *jet.state();
        if jet.missiles_left() > 0 {
            jet.lock.update(&spec, &state, target, dt);
        } else {
            jet.lock.reset();
        }

        self.fire_gun(index, commands.fire_gun, dt);
        if commands.fire_missile {
            self.launch_missile(index);
        }
        if commands.countermeasure {
            self.release_flares(index);
        }

        if index == 0 {
            self.ground_events(was_on_ground, gear_command, dt);
            self.travel_events();
            self.refill(dt);
        }
        if index == 0 {
            self.warp_flight(input.warp, dt);
        }
        let p = self.jets[index].state().position;
        if self.jets[index].struck_ground() || city::is_inside(p.x, p.y, -p.z) {
            let id = self.jets[index].id;
            self.kill(index, id, HitKind::Ground);
        }
        if self.autopilot && index == 0 {
            // The demonstration never ends.
            let jet = &mut self.jets[0];
            if jet.structure < 60.0 || jet.missiles_left() == 0 {
                jet.service(100.0);
            }
        }
    }

    /// Raises touchdown and gear events and services a parked aircraft.
    fn ground_events(&mut self, was_on_ground: bool, gear_before: f64, dt: f64) {
        let jet = &mut self.jets[0];
        let state = *jet.state();
        if (jet.controls.gear > 0.5) != (gear_before > 0.5) && !jet.on_ground() {
            self.events.push(Event::Gear {
                down: jet.controls.gear > 0.5,
            });
        }
        // Struts skip on hard landings; one screech per touchdown is enough.
        if jet.on_ground() && !was_on_ground && jet.air.true_airspeed > 20.0 {
            self.events.push(Event::Touchdown {
                position: state.position + DVec3::Z * jet.height(),
                sink_rate: jet.gear.loads().sink_rate,
            });
        }
        let stopped = jet.on_ground() && state.velocity.length() < 1.5;
        self.parked = if stopped { self.parked + dt } else { 0.0 };
        let loadout = jet.loadout();
        let used = jet.structure < STRUCTURE
            || jet.gun.remaining() < loadout.rounds
            || jet.infrared < loadout.infrared
            || jet.radar < loadout.radar
            || (self.stage == Stage::Free && jet.fuel.remaining() < 0.9 * jet.fuel.capacity());
        if self.parked > SERVICE_TIME && used {
            jet.service(STRUCTURE);
            jet.gun.reload(loadout.rounds, loadout.rounds);
            self.parked = 0.0;
            self.events.push(Event::Serviced);
        }
    }

    /// Fills empty weapons in a peaceful sky, where nobody waits for a landing.
    fn refill(&mut self, dt: f64) {
        let armed = self.stage == Stage::Free && self.is_armed();
        let jet = &mut self.jets[0];
        let loadout = jet.loadout();
        let empty = (loadout.rounds > 0 && jet.gun.remaining() == 0)
            || (loadout.infrared > 0 && jet.infrared == 0)
            || (loadout.radar > 0 && jet.radar == 0)
            || (loadout.flares > 0 && jet.flares == 0);
        self.dry = if armed && empty { self.dry + dt } else { 0.0 };
        if self.dry > REARM_TIME {
            self.dry = 0.0;
            jet.rearm();
            self.events.push(Event::Rearmed);
        }
    }

    /// Handles the edge of space, the station and landmarks.
    fn travel_events(&mut self) {
        if self.stage != Stage::Free {
            return;
        }
        let jet = &mut self.jets[0];
        let (before, state) = (jet.previous, *jet.state());
        let (low, high) = (before.altitude(), state.altitude());
        if (low < space::EDGE) != (high < space::EDGE) {
            self.events.push(Event::Space {
                leaving: high > low,
            });
        }
        let offset = state.position - space::STATION;
        if jet.craft == Craft::Spacecraft && offset.length() < 200.0 {
            let port = offset - space::PORT;
            // The nose is what meets the port, eight metres ahead of the seat.
            let gap = (port + state.attitude * DVec3::X * 8.0).length();
            let slow = state.velocity.length() < space::CAPTURE_SPEED;
            let leaves = jet.controls.throttle > 0.15 || jet.controls.airbrake > 0.5;
            if self.docked {
                if leaves {
                    // Springs push the ship away from the port.
                    jet.set_velocity(DVec3::X * -3.0);
                    self.docked = false;
                } else {
                    let aim = DVec3::X * -8.0 - port;
                    jet.set_velocity((aim * 0.8).clamp_length_max(1.5));
                }
            } else if gap < space::CAPTURE && slow && !leaves && port.x < 0.0 {
                self.docked = true;
                jet.service(STRUCTURE);
                self.events.push(Event::Docked);
            } else if offset.length() < 17.0 {
                // The hull of the station is padded; ships bounce off gently.
                let out = offset.normalize_or(DVec3::NEG_X);
                let speed = state.velocity.dot(out);
                if speed < 0.0 {
                    jet.set_velocity((state.velocity - out * speed * 1.4).clamp_length_max(12.0));
                }
            }
        }
        for (index, place) in iran::LANDMARKS.iter().enumerate() {
            let near = (state.position.x - place.north).hypot(state.position.y - place.east);
            if near < 3_000.0 && high < 12_000.0 && self.visited & (1 << index) == 0 {
                self.visited |= 1 << index;
                self.events.push(Event::Landmark { name: place.name });
            }
        }
    }

    fn computer_commands(&mut self, index: usize, dt: f64) -> PilotCommands {
        let own = *self.jets[index].state();
        let team = self.jets[index].team;
        let id = self.jets[index].id;
        let opponent = self
            .jets
            .iter()
            .filter(|jet| jet.team != team && jet.is_alive())
            .min_by(|a, b| {
                let range = |jet: &Jet| jet.state().position.distance_squared(own.position);
                range(a).total_cmp(&range(b))
            });
        let nose = opponent.map_or(DVec3::X, |jet| jet.state().forward());
        let opponent = opponent.map(Jet::track);
        let threat = self
            .missiles
            .iter()
            .filter(|(_, missile)| missile.target == Some(id))
            .min_by(|(_, a), (_, b)| {
                let range = |m: &Missile| m.body.position.distance_squared(own.position);
                range(a).total_cmp(&range(b))
            })
            .map(|(missile_id, missile)| TargetTrack {
                id: *missile_id,
                position: missile.body.position,
                velocity: missile.body.velocity,
                age: 0.0,
            });
        // Two bandits press the attack at a time; the others hold off.
        let rank = self.jets[1..]
            .iter()
            .filter(|jet| jet.is_alive())
            .position(|jet| jet.id == id);
        let incoming = self
            .missiles
            .iter()
            .filter(|(_, missile)| missile.target == Some(PLAYER))
            .count();
        let jet = &mut self.jets[index];
        jet.target = opponent.map(|track| track.id);
        let mut commands = jet.pilot.decide(
            &Situation {
                own: &own,
                air: &jet.air,
                opponent: opponent.as_ref(),
                opponent_nose: nose,
                threat: threat.as_ref(),
                clearance: clearance(&own, 7.0),
                aggressive: team == Team::Blue || rank.is_none_or(|rank| rank < 2),
                missile_locked: jet.lock.locked().is_some(),
                slot: rank.unwrap_or(0),
            },
            dt,
        );
        if team == Team::Red && incoming >= 1 {
            commands.fire_missile = false;
        }
        commands
    }

    fn fire_gun(&mut self, index: usize, trigger: bool, dt: f64) {
        let state = *self.jets[index].state();
        let jet = &mut self.jets[index];
        jet.gun.set_trigger(trigger);
        jet.gun.update(dt);
        let (id, team) = (jet.id, jet.team);
        let context = LaunchContext {
            shooter: id,
            state: &state,
            target: None,
            master_arm: trigger,
        };
        while let Ok(shot) = jet.gun.fire(&context) {
            self.rounds_fired = self.rounds_fired.wrapping_add(1);
            self.bullets.push(Bullet {
                body: shot.projectile,
                shooter: id,
                team,
                damage: shot.weapon.damage,
                age: 0.0,
                tracer: self.rounds_fired % 3 == 0,
            });
        }
    }

    fn launch_missile(&mut self, index: usize) {
        let jet = &mut self.jets[index];
        let target = jet.lock.locked();
        // The player may fire without a lock; the missile then flies straight.
        if target.is_none() && (index != 0 || self.autopilot) {
            return;
        }
        if jet.missile_cooldown > 0.0 {
            return;
        }
        let spec: MissileSpec = jet.missile_spec();
        let Some(station) = jet.take_missile() else {
            return;
        };
        jet.missile_cooldown = 0.8;
        let missile = Missile::launch(spec, jet.id, jet.state(), station, target);
        self.events.push(Event::Launch {
            position: missile.body.position,
            shooter: missile.shooter,
            radar: spec.kind == WeaponKind::RadarMissile,
        });
        let id = self.new_id();
        self.missiles.push((id, missile));
    }

    fn release_flares(&mut self, index: usize) {
        let jet = &mut self.jets[index];
        if jet.flare_cooldown > 0.0 || jet.flares == 0 {
            return;
        }
        jet.flare_cooldown = 0.16;
        jet.flares -= 1;
        let state = *jet.state();
        let (owner, reheat) = (jet.id, jet.engine.reheat());
        let side = if jet.flares % 2 == 0 { 1.0 } else { -1.0 };
        let position = state.position + state.attitude * DVec3::new(-6.0, side * 1.2, 0.8);
        let kick = DVec3::new(-22.0, side * 26.0, 30.0) * self.rng.range(0.8, 1.2);
        let id = self.new_id();
        self.flares.push(Flare {
            id,
            body: Projectile {
                position,
                velocity: state.velocity + state.attitude * kick,
                drag_factor: 0.011,
            },
            age: 0.0,
        });
        self.events.push(Event::Flare { position, owner });

        // Each release gives every inbound missile one chance to be fooled.
        for (_, missile) in &mut self.missiles {
            if missile.target != Some(owner) {
                continue;
            }
            let offset = missile.body.position - state.position;
            let range = offset.length();
            let aspect = state.forward().dot(offset.normalize_or_zero());
            if self
                .rng
                .chance(decoy_probability(&missile.spec, range, aspect, reheat))
            {
                missile.target = Some(id);
                self.events.push(Event::Decoyed {
                    position: missile.body.position,
                    target: owner,
                });
            }
        }
    }

    fn step_bullets(&mut self, dt: f64) {
        let mut hits = Vec::new();
        let (jets, events) = (&self.jets, &mut self.events);
        self.bullets.retain_mut(|bullet| {
            bullet.age += dt;
            if bullet.age > BULLET_LIFE {
                return false;
            }
            let before = bullet.body.position;
            let density = atmosphere::sample(-before.z).density;
            bullet.body.step(density, dt);
            let after = bullet.body.position;
            for (index, jet) in jets.iter().enumerate() {
                if jet.team == bullet.team || !jet.is_alive() {
                    continue;
                }
                // Compare in the target's frame, because both move in this step.
                let end = after - jet.state().velocity * dt;
                let centre = jet.previous.position;
                if segment_distance(before, end, centre) < HULL_RADIUS {
                    hits.push((index, *bullet));
                    return false;
                }
            }
            let ground = terrain::height(after.x, after.y);
            if -after.z <= ground.max(0.0) {
                if bullet.tracer {
                    events.push(Event::Impact {
                        position: DVec3::new(after.x, after.y, -ground.max(0.0)),
                        water: ground < 0.0,
                    });
                }
                return false;
            }
            true
        });
        for (index, bullet) in hits {
            let jet = &self.jets[index];
            // Place the spark on the hull instead of the hit sphere.
            let local =
                jet.state().attitude.conjugate() * (bullet.body.position - jet.state().position);
            let local = DVec3::new(
                local.x.clamp(-7.0, 7.0),
                local.y.clamp(-2.5, 2.5),
                local.z.clamp(-0.8, 0.8),
            );
            let position = jet.state().position + jet.state().attitude * local;
            self.strike(index, position, bullet.damage, bullet.shooter, HitKind::Gun);
        }
    }

    fn step_missiles(&mut self, dt: f64) {
        let mut missiles = std::mem::take(&mut self.missiles);
        missiles.retain_mut(|(_, missile)| {
            let track = missile.target.and_then(|id| self.track(id));
            if track.is_none() {
                missile.target = None;
            }
            let outcome = missile.step(track.as_ref(), dt);
            let position = missile.body.position;
            let ground = terrain::height(position.x, position.y);
            if -position.z <= ground.max(0.0) {
                self.events.push(Event::Impact {
                    position,
                    water: ground < 0.0,
                });
                self.explode(position, DVec3::ZERO, 0.8);
                return false;
            }
            match outcome {
                MissileOutcome::Flying => true,
                MissileOutcome::Expired => {
                    self.explode(position, missile.body.velocity * 0.1, 0.4);
                    false
                }
                MissileOutcome::Detonated => {
                    let drift = track.map_or(DVec3::ZERO, |track| track.velocity * 0.7);
                    self.explode(position, drift, 1.0);
                    self.blast(missile, position);
                    false
                }
            }
        });
        // Nothing launches while missiles move, so no entry can be lost here.
        self.missiles = missiles;
    }

    fn blast(&mut self, missile: &Missile, position: DVec3) {
        for index in 0..self.jets.len() {
            let jet = &self.jets[index];
            let range = jet.state().position.distance(position);
            if !jet.is_alive() || jet.id == missile.shooter || range > 28.0 {
                continue;
            }
            let armour = if index == 0 { PLAYER_ARMOUR } else { 1.0 };
            let amount = missile.spec.damage * (1.0 - range / 45.0) * armour;
            self.strike(index, position, amount, missile.shooter, HitKind::Missile);
        }
    }

    fn strike(
        &mut self,
        index: usize,
        position: DVec3,
        amount: f64,
        shooter: EntityId,
        kind: HitKind,
    ) {
        self.events.push(Event::Hit {
            position,
            victim: self.jets[index].id,
            shooter,
            kind,
        });
        if self.autopilot && index == 0 {
            return;
        }
        if self.jets[index].hit(position, amount) {
            self.kill(index, shooter, kind);
        }
    }

    fn kill(&mut self, index: usize, shooter: EntityId, kind: HitKind) {
        let state = *self.jets[index].state();
        self.events.push(Event::Kill {
            position: state.position,
            victim: self.jets[index].id,
            shooter,
            kind,
        });
        // Gunned aircraft burn and fall; warheads and the ground end it at once.
        let falls = kind == HitKind::Gun && index != 0 && self.rng.chance(0.7);
        self.jets[index].structure = 0.0;
        self.jets[index].status = if falls {
            self.explode(state.position, state.velocity * 0.9, 0.7);
            JetStatus::Falling(self.rng.range(2.5, 6.0))
        } else {
            self.explode(state.position, state.velocity * 0.55, 2.4);
            JetStatus::Destroyed
        };
        if index == 0 {
            self.stage = Stage::GameOver(0.0);
        } else if self.jets[index].team == Team::Red {
            self.kills += 1;
            let base = match kind {
                HitKind::Gun => 250,
                HitKind::Missile => 150,
                HitKind::Ground => 100,
            };
            self.score += base * self.wave.max(1);
        }
    }

    fn explode(&mut self, position: DVec3, velocity: DVec3, size: f64) {
        self.events.push(Event::Explosion {
            position,
            velocity,
            size,
        });
    }

    fn step_flares(&mut self, dt: f64) {
        self.flares.retain_mut(|flare| {
            flare.age += dt;
            let density = atmosphere::sample(-flare.body.position.z).density;
            flare.body.step(density, dt);
            let position = flare.body.position;
            flare.age < FLARE_LIFE && -position.z > terrain::surface(position.x, position.y)
        });
    }

    fn step_stage(&mut self, dt: f64) {
        self.stage = match self.stage {
            Stage::Free => Stage::Free,
            Stage::Scramble if self.player().height() > SCRAMBLE_HEIGHT => {
                self.spawn_wave();
                Stage::Fighting
            }
            Stage::Scramble => Stage::Scramble,
            Stage::Fighting if self.bandits_left() == 0 => {
                self.score += 100 * self.wave;
                Stage::Intermission(INTERMISSION)
            }
            Stage::Fighting => Stage::Fighting,
            Stage::Intermission(left) if left <= dt => {
                self.spawn_wave();
                Stage::Fighting
            }
            Stage::Intermission(left) => Stage::Intermission(left - dt),
            Stage::GameOver(since) => Stage::GameOver(since + dt),
        };
    }

    fn spawn_wave(&mut self) {
        self.wave += 1;
        if self.wave > 1 {
            self.jets[0].service(45.0);
        }
        let own = *self.jets[0].state();
        let count = (self.wave + 2).min(5);
        let skill = (0.2 + 0.45 * self.difficulty + 0.07 * f64::from(self.wave)).min(1.0);
        // Arrive ahead of the player, but inside the map.
        let ahead = DVec3::new(own.forward().x, own.forward().y, 0.0).normalize_or(DVec3::X);
        let (centre, radius) = terrain::map_centre(own.position.x);
        let offset = own.position.with_z(0.0) - DVec3::X * centre;
        let axis = if offset.length() > radius * 0.6 {
            -offset.normalize_or(DVec3::X)
        } else {
            ahead
        };
        let axis = DVec3::Z.cross(axis) * self.rng.range(-0.35, 0.35) + axis;
        let axis = axis.normalize_or(DVec3::X);
        let side = DVec3::Z.cross(axis);
        for slot in 0..count {
            let offset = f64::from(slot) - f64::from(count - 1) / 2.0;
            let mut position =
                own.position + axis * (7_500.0 + 420.0 * offset.abs()) + side * offset * 650.0;
            let floor = terrain::surface(position.x, position.y) + 900.0;
            position.z = -(own.altitude() + self.rng.range(-300.0, 700.0)).max(floor);
            let heading = (-axis.y).atan2(-axis.x);
            let state = FlightState {
                position,
                velocity: -axis * 235.0,
                attitude: attitude::from_heading_pitch_roll(heading, 0.0, 0.0),
                ..FlightState::default()
            };
            let id = self.new_id();
            let seed = (self.rng.uniform() * 1e9) as u32;
            self.jets.push(Jet::new(id, Team::Red, state, skill, seed));
        }
        self.events.push(Event::Wave { number: self.wave });
    }

    /// Muzzle speed of the gun, exposed for display code.
    pub const MUZZLE_SPEED: f64 = RotaryCannon::MUZZLE_SPEED;
}

/// State of an aircraft over an airport, along the runway.
fn airborne(airport: &Airport, height: f64, speed: f64) -> FlightState {
    let (north, east) = airport.world(-2_500.0, 0.0);
    let heading = airport.heading.to_radians();
    let attitude = attitude::from_heading_pitch_roll(heading, 0.03, 0.0);
    FlightState {
        position: DVec3::new(north, east, -(airport.elevation() + height)),
        velocity: DVec3::new(heading.cos(), heading.sin(), 0.0) * speed,
        attitude,
        ..FlightState::default()
    }
}

/// Lowest height above the surface along the current velocity vector.
fn clearance(state: &FlightState, horizon: f64) -> f64 {
    (0..=8)
        .map(|i| {
            let p = state.position + state.velocity * horizon * f64::from(i) / 8.0;
            -p.z - terrain::surface(p.x, p.y)
        })
        .fold(f64::INFINITY, f64::min)
}
