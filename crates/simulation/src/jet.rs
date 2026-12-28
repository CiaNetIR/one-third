use aircraft_systems::{FuelSystem, FuelTank, Powerplant, SystemId, Turbofan, TurbofanSpec};
use combat::{
    DamageModel, DamageZone, FighterPilot, Hit, LockComputer, MissileSpec, RotaryCannon,
    TargetTrack, WeaponKind, ZoneDamageModel,
};
use flight_model::{
    Actuators, AeroContext, AerodynamicsModel, AirData, Airframe, ControlInputs, EntityId,
    FighterAerodynamics, FlightControlSystem, FlightModel, FlightState, ForceAccumulator,
    LandingGear, RigidBodyModel, STANDARD_GRAVITY, attitude,
};
use glam::DVec3;

use crate::iran::Airport;
use crate::{Craft, space, terrain};

/// Structural hit points of an undamaged aircraft.
pub const STRUCTURE: f64 = 100.0;

/// Vertical speed at which the landing gear collapses, in m/s.
pub const MAX_SINK_RATE: f64 = 7.0;

/// Which side an aircraft fights on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Team {
    /// The player.
    Blue,
    /// The computer-controlled bandits.
    Red,
}

/// Life cycle of an aircraft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JetStatus {
    /// Flying and fighting.
    Alive,
    /// Shot down and burning; the value is the time until it breaks up.
    Falling(f64),
    /// Gone.
    Destroyed,
}

/// One aircraft with its systems and weapons.
#[derive(Debug, Clone)]
pub struct Jet {
    /// Entity identifier.
    pub id: EntityId,
    /// Side.
    pub team: Team,
    /// Life cycle.
    pub status: JetStatus,
    /// State before the latest step, for render interpolation.
    pub previous: FlightState,
    /// Air data from the latest step.
    pub air: AirData,
    /// Normal load factor in g.
    pub load_factor: f64,
    /// Pilot commands from the latest step.
    pub controls: ControlInputs,
    /// Propulsion.
    pub engine: Turbofan,
    /// Internal fuel.
    pub fuel: FuelTank,
    /// Rotary cannon.
    pub gun: RotaryCannon,
    /// Infrared missiles left.
    pub infrared: u32,
    /// Radar missiles left.
    pub radar: u32,
    /// Selected missile type.
    pub selected: WeaponKind,
    /// Missile lock.
    pub lock: LockComputer,
    /// Selected target.
    pub target: Option<EntityId>,
    /// Countermeasures left.
    pub flares: u32,
    /// Landing gear.
    pub gear: LandingGear,
    /// Flight control surfaces.
    pub surfaces: Actuators,
    /// Computer pilot.
    pub pilot: FighterPilot,
    /// Structural hit points left.
    pub structure: f64,
    /// Time until the next missile may leave the rail.
    pub missile_cooldown: f64,
    /// Time until the next countermeasure may be released.
    pub flare_cooldown: f64,
    /// Aircraft type.
    pub craft: Craft,
    /// Hangar aircraft, if the player chose one.
    pub fleet: Option<usize>,
    pub(crate) damage: ZoneDamageModel,
    body: RigidBodyModel,
    airframe: Airframe,
    aerodynamics: FighterAerodynamics,
    flight_controls: FlightControlSystem,
    actuators: f64,
}

/// Loadout of a new aircraft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loadout {
    /// Gun rounds.
    pub rounds: u32,
    /// Damage per round.
    pub round_damage: f64,
    /// Infrared missiles.
    pub infrared: u32,
    /// Radar missiles.
    pub radar: u32,
    /// Countermeasures.
    pub flares: u32,
}

impl Loadout {
    /// Loadout of the player.
    pub const PLAYER: Self = Self {
        rounds: 900,
        round_damage: 9.0,
        infrared: 4,
        radar: 4,
        flares: 40,
    };

    /// Loadout of a civil aircraft.
    pub const NONE: Self = Self {
        rounds: 0,
        round_damage: 0.0,
        infrared: 0,
        radar: 0,
        flares: 0,
    };

    /// Loadout of a bandit.
    pub const BANDIT: Self = Self {
        rounds: 500,
        round_damage: 3.2,
        infrared: 2,
        radar: 0,
        flares: 6,
    };
}

impl Jet {
    /// Creates a flying fighter.
    pub fn new(id: EntityId, team: Team, state: FlightState, skill: f64, seed: u32) -> Self {
        Self::of_type(Craft::Fighter, id, team, state, skill, seed)
    }

    /// Creates a flying aircraft of a type; bandits always fly fighters.
    pub fn of_type(
        craft: Craft,
        id: EntityId,
        team: Team,
        state: FlightState,
        skill: f64,
        seed: u32,
    ) -> Self {
        let (airframe, engine, capacity, loadout) = match team {
            Team::Blue => (
                craft.airframe(),
                craft.engine(),
                craft.fuel_capacity(),
                craft.loadout(),
            ),
            Team::Red => (
                Airframe::INTERCEPTOR,
                TurbofanSpec::INTERCEPTOR,
                7_000.0,
                Loadout::BANDIT,
            ),
        };
        let fuel = FuelTank::full(capacity).expect("capacity is a positive constant");
        let mass = airframe
            .mass_properties(capacity)
            .expect("airframe constants are valid");
        Self {
            id,
            team,
            status: JetStatus::Alive,
            previous: state,
            air: state.air_data(DVec3::ZERO),
            load_factor: 1.0,
            controls: ControlInputs::default(),
            engine: Turbofan::running(engine, 0.8),
            fuel,
            gun: RotaryCannon::new(loadout.rounds, loadout.round_damage, seed),
            infrared: loadout.infrared,
            radar: loadout.radar,
            selected: WeaponKind::InfraredMissile,
            lock: LockComputer::default(),
            target: None,
            flares: loadout.flares,
            gear: gear(craft, false),
            surfaces: Actuators::default(),
            pilot: FighterPilot::new(skill, seed ^ 0x55),
            structure: STRUCTURE,
            missile_cooldown: 0.0,
            flare_cooldown: 0.0,
            craft,
            fleet: None,
            damage: damage_model(STRUCTURE),
            body: RigidBodyModel::new(state, mass).expect("spawn states are finite"),
            airframe,
            aerodynamics: FighterAerodynamics::new(airframe),
            flight_controls: FlightControlSystem::new(airframe),
            actuators: 1.0,
        }
    }

    /// Creates an aircraft parked at the start of a runway, engines at idle.
    pub(crate) fn parked(craft: Craft, id: EntityId, airport: &Airport, seed: u32) -> Self {
        let (north, east) = airport.world(-terrain::airbase::THRESHOLD, 0.0);
        let state = FlightState {
            position: DVec3::new(north, east, 0.0),
            attitude: attitude::from_heading_pitch_roll(airport.heading.to_radians(), 0.0, 0.0),
            ..FlightState::default()
        };
        let mut jet = Self::of_type(craft, id, Team::Blue, state, 0.9, seed);
        jet.gear = gear(craft, true);
        let weight = jet.mass() * STANDARD_GRAVITY;
        let height = terrain::surface(north, east) + jet.gear.parked_height(weight);
        let state = FlightState {
            position: DVec3::new(north, east, -height),
            ..state
        };
        jet.body =
            RigidBodyModel::new(state, *jet.body.mass_properties()).expect("the state is finite");
        jet.previous = state;
        jet.engine = Turbofan::running(craft.engine(), 0.08);
        jet.controls.gear = 1.0;
        jet
    }

    /// Creates an aircraft on final approach to the runway, gear and flaps down.
    ///
    /// `touchdown` is the aiming point; the aircraft starts 40 m above it on a
    /// straight path at `speed` with a vertical speed of `sink`, both in m/s.
    pub fn on_final(id: EntityId, team: Team, touchdown: DVec3, speed: f64, sink: f64) -> Self {
        let height = terrain::surface(touchdown.x, touchdown.y) + 40.0;
        let state = FlightState {
            position: DVec3::new(touchdown.x - 40.0 * speed / sink, touchdown.y, -height),
            velocity: DVec3::new(speed, 0.0, sink),
            attitude: attitude::from_heading_pitch_roll(0.0, 0.12, 0.0),
            ..FlightState::default()
        };
        let mut jet = Self::new(id, team, state, 0.9, 1);
        let _ = jet.fuel.draw(jet.fuel.capacity() * 0.7);
        jet.gear = LandingGear::new(true);
        jet.engine = Turbofan::running(TurbofanSpec::MULTIROLE, 0.4);
        jet.controls.gear = 1.0;
        jet
    }

    /// Gross mass in kilograms.
    pub fn mass(&self) -> f64 {
        self.body.mass_properties().mass()
    }

    /// Whether the main wheels stand on the ground.
    pub fn on_ground(&self) -> bool {
        self.gear.weight_on_wheels()
    }

    /// Height of the centre of mass above the surface, in metres.
    pub fn height(&self) -> f64 {
        let p = self.state().position;
        -p.z - terrain::surface(p.x, p.y)
    }

    /// Hull points checked against the ground.
    ///
    /// Hangar aircraft use the fighter hull with the wing tips moved in to the
    /// aircraft's own half span, so a small experimental aircraft is not
    /// destroyed by a wing tip it does not have.
    fn ground_hull(&self) -> [DVec3; 6] {
        let mut hull = self.craft.hull();
        if let Some(index) = self.fleet {
            let half_span = (crate::fleet::aircraft(index).span * 0.5).clamp(0.6, 6.8);
            for point in &mut hull {
                if point.y.abs() > half_span {
                    point.y = half_span * point.y.signum();
                }
            }
        }
        hull
    }

    /// Whether the ground has been struck by something other than the wheels.
    pub(crate) fn struck_ground(&self) -> bool {
        let state = self.state();
        let touches = |point: DVec3| {
            let p = state.position + state.attitude * point;
            p.z >= -terrain::surface(p.x, p.y)
        };
        if !self.gear.is_down() {
            return self.height() <= self.craft.belly();
        }
        self.gear.loads().sink_rate > MAX_SINK_RATE
            || (self.on_ground() && !terrain::on_airfield(state.position.x, state.position.y))
            || self.ground_hull().into_iter().any(touches)
    }

    /// Current rigid-body state.
    pub fn state(&self) -> &FlightState {
        self.body.state()
    }

    /// Changes the velocity at once, for docking and light contact.
    pub(crate) fn set_velocity(&mut self, velocity: DVec3) {
        self.body.set_velocity(velocity);
    }

    /// Places the aircraft in another state at once.
    pub(crate) fn relocate(&mut self, state: FlightState) {
        if let Ok(body) = RigidBodyModel::new(state, *self.body.mass_properties()) {
            self.body = body;
            self.previous = state;
            self.air = state.air_data(DVec3::ZERO);
        }
    }

    /// Weapons loadout of this aircraft, accounting for any fitted hangar model.
    pub fn loadout(&self) -> Loadout {
        self.fleet
            .map(|index| crate::fleet::aircraft(index).loadout())
            .unwrap_or_else(|| self.craft.loadout())
    }

    /// Whether the aircraft carries any gun, missile or countermeasure.
    pub fn carries_weapons(&self) -> bool {
        let loadout = self.loadout();
        loadout.rounds > 0 || loadout.infrared > 0 || loadout.radar > 0 || loadout.flares > 0
    }

    /// Whether thrusters steer this aircraft where the air is too thin.
    pub fn has_thrusters(&self) -> bool {
        self.craft.has_thrusters()
            || self
                .fleet
                .is_some_and(|i| crate::fleet::aircraft(i).reaches_space())
    }

    /// Gives the aircraft the flight profile, fuel and weapons of a hangar
    /// aircraft, keeping its position.
    pub fn fit_aircraft(&mut self, index: usize) {
        let plane = crate::fleet::aircraft(index);
        self.fleet = Some(index);
        self.airframe = plane.airframe();
        self.aerodynamics = FighterAerodynamics::new(self.airframe);
        self.flight_controls = FlightControlSystem::new(self.airframe);
        let spool = self.engine.state().spool;
        self.engine = Turbofan::running(plane.engine(), spool);
        if let Ok(tank) = FuelTank::full(plane.fuel) {
            self.fuel = tank;
        }
        if let Ok(mass) = self.airframe.mass_properties(self.fuel.remaining()) {
            self.body.set_mass_properties(mass);
        }
        // Gear sized for this aircraft's mass, span and role (audio-physics balance).
        let extended = self.gear.is_down();
        self.gear = plane.landing_gear(extended);
        let loadout = plane.loadout();
        self.gun = RotaryCannon::new(loadout.rounds, loadout.round_damage, 7);
        self.infrared = loadout.infrared;
        self.radar = loadout.radar;
        self.flares = loadout.flares;
        if self.infrared == 0 && self.radar > 0 {
            self.selected = WeaponKind::RadarMissile;
        }
        let mut state = *self.state();
        if extended && self.height() < 5.0 {
            let weight = self.mass() * STANDARD_GRAVITY;
            let ground = terrain::surface(state.position.x, state.position.y);
            state.position.z = -(ground + self.gear.parked_height(weight));
        }
        self.relocate(state);
    }

    /// Follows an aircraft that somebody else flies, for example over a
    /// network: the state is given, and only the moving parts are simulated.
    pub fn follow(&mut self, state: FlightState, controls: &ControlInputs, dt: f64) {
        self.relocate(state);
        self.controls = controls.sanitized();
        // The inputs are finite, so the engine cannot reject them.
        let _ = self
            .engine
            .update(self.controls.throttle, &self.air, true, dt);
        let _ = self.surfaces.update(&self.controls, dt);
        let _ = self
            .gear
            .update(&self.controls, self.body.state(), terrain::surface, dt);
    }

    /// Whether the aircraft can fight.
    pub fn is_alive(&self) -> bool {
        self.status == JetStatus::Alive
    }

    /// Perfect track of this aircraft for weapons.
    pub fn track(&self) -> TargetTrack {
        TargetTrack {
            id: self.id,
            position: self.state().position,
            velocity: self.state().velocity,
            age: 0.0,
        }
    }

    /// Data of the selected missile type.
    pub fn missile_spec(&self) -> MissileSpec {
        match self.selected {
            WeaponKind::RadarMissile => MissileSpec::RADAR,
            _ => MissileSpec::INFRARED,
        }
    }

    /// Missiles left of the selected type.
    pub fn missiles_left(&self) -> u32 {
        match self.selected {
            WeaponKind::RadarMissile => self.radar,
            _ => self.infrared,
        }
    }

    /// Removes one missile and returns the station it hung on (body frame).
    pub fn take_missile(&mut self) -> Option<DVec3> {
        let (count, inboard) = match self.selected {
            WeaponKind::RadarMissile => (&mut self.radar, true),
            _ => (&mut self.infrared, false),
        };
        *count = count.checked_sub(1)?;
        let side = if *count % 2 == 1 { 1.0 } else { -1.0 };
        let span = if inboard { 3.0 } else { 4.7 };
        Some(DVec3::new(-1.0, side * span, 0.7))
    }

    /// Applies a hit and returns whether it was fatal.
    pub fn hit(&mut self, position: DVec3, amount: f64) -> bool {
        if !self.is_alive() {
            return false;
        }
        let state = *self.state();
        let report = self.damage.apply(&Hit {
            position_body: state.attitude.conjugate() * (position - state.position),
            damage: amount,
        });
        self.structure = report.structure_remaining;
        self.aerodynamics.integrity = self.structure / STRUCTURE;
        match report.system {
            Some(SystemId::Powerplant) => self.engine.health.damage(amount / 260.0),
            Some(SystemId::Hydraulics) => {
                self.actuators = (self.actuators - amount / 300.0).max(0.45);
            }
            Some(SystemId::Fuel) => {
                // The rate is finite and positive, so this cannot fail.
                let _ = self.fuel.set_leak_rate(amount * 0.05);
            }
            _ => {}
        }
        report.destroyed
    }

    /// Repairs, refuels and rearms between waves.
    pub fn service(&mut self, repair: f64) {
        self.structure = (self.structure + repair).min(STRUCTURE);
        self.damage = damage_model(self.structure);
        self.aerodynamics.integrity = self.structure / STRUCTURE;
        self.engine.health = Default::default();
        self.actuators = 1.0;
        let capacity = self.fuel.capacity();
        self.fuel = FuelTank::full(capacity).expect("capacity was validated");
        let loadout = self.loadout();
        self.gun.reload(600, loadout.rounds);
        self.infrared = loadout.infrared;
        self.radar = loadout.radar;
        self.flares = loadout.flares;
    }

    /// Fills the gun, the rails and the dispensers in the air.
    pub(crate) fn rearm(&mut self) {
        let loadout = self.loadout();
        self.gun.reload(loadout.rounds, loadout.rounds);
        self.infrared = loadout.infrared;
        self.radar = loadout.radar;
        self.flares = loadout.flares;
    }

    /// Advances systems and flight physics by `dt` seconds.
    pub fn step(&mut self, dt: f64) {
        self.previous = *self.state();
        let state = self.previous;
        let falling = matches!(self.status, JetStatus::Falling(_));
        let controls = self.controls.sanitized();
        self.air = state.air_data(DVec3::ZERO);

        let burning = self.fuel.remaining() > 0.0 && !falling;
        // All inputs below are finite, so the systems cannot reject them.
        let _ = self
            .engine
            .update(controls.throttle, &self.air, burning, dt);
        let _ = self.fuel.draw(self.engine.state().fuel_flow * dt);
        let _ = self.fuel.update(dt);
        if let Ok(mass) = self.airframe.mass_properties(self.fuel.remaining()) {
            self.body.set_mass_properties(mass);
        }
        let mass = self.mass();

        let mut loads = ForceAccumulator::new();
        if self.has_thrusters() && !falling {
            let gravity = space::gravity(state.altitude());
            self.body.set_gravity(gravity * STANDARD_GRAVITY);
            let engine = if self.craft.has_thrusters() {
                self.engine.state().thrust * space::throttling(&self.air)
            } else {
                self.engine.state().thrust
            };
            loads.add_force(DVec3::X * engine);
            if !self.on_ground() {
                let inertia = self.body.mass_properties().inertia();
                let wrench = space::thrusters(&controls, &state, &self.air, mass, inertia);
                loads.add_wrench(wrench);
            }
        } else {
            loads.add_force(DVec3::X * self.engine.state().thrust);
        }
        let surfaces = if falling {
            // Shot-away surfaces: an uncontrolled, rolling descent.
            ControlInputs {
                roll: 0.35,
                pitch: -0.05,
                airbrake: 1.0,
                ..ControlInputs::default()
            }
        } else {
            let healthy = self.actuators;
            self.flight_controls.command(
                &controls,
                &state,
                &self.air,
                mass,
                healthy,
                self.on_ground(),
            )
        };
        let surfaces = ControlInputs {
            gear: self.gear.extension(),
            ..self.surfaces.update(&surfaces, dt)
        };
        let aerodynamic = self.aerodynamics.loads(&AeroContext {
            state: &state,
            air: &self.air,
            controls: &surfaces,
            height: self.height(),
        });
        loads.add_wrench(aerodynamic);
        loads.add_wrench(
            self.gear
                .update(&controls, &state, terrain::surface, dt)
                .wrench,
        );
        self.load_factor = -loads.total().force.z / (mass * STANDARD_GRAVITY);
        // Spinning rotors resist being turned: M = −ω × H.
        let rotors = DVec3::X * self.airframe.engine_momentum * self.engine.state().spool;
        loads.add_moment(-state.angular_velocity.cross(rotors));
        if self.body.step(&loads, dt).is_err() {
            // A diverged state would poison the world; remove the aircraft.
            self.status = JetStatus::Destroyed;
        }
    }
}

fn gear(craft: Craft, extended: bool) -> LandingGear {
    craft.struts().map_or_else(
        || LandingGear::new(extended),
        |struts| LandingGear::with_struts(struts, extended),
    )
}

fn damage_model(structure: f64) -> ZoneDamageModel {
    let zone = |system, x: f64, radius| DamageZone {
        system,
        center: DVec3::X * x,
        radius,
    };
    ZoneDamageModel::new(
        structure,
        vec![
            zone(SystemId::Powerplant, -6.5, 3.0),
            zone(SystemId::Fuel, -1.0, 2.2),
            zone(SystemId::Hydraulics, 2.5, 1.6),
            zone(SystemId::Avionics, 5.5, 1.6),
        ],
    )
}
