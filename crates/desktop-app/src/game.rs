//! One mission: simulation clock, cameras, effects and sound cues.

use aircraft_systems::{Plume, Powerplant};
use audio::{EngineTimbre, Shot, Synth, SynthInput};
use combat::LockState;
use flight_model::{ControlInputs, EntityId, FIXED_TIMESTEP, STANDARD_GRAVITY, condensation};
use glam::{DVec3, EulerRot, Quat, Vec3, dvec3, vec3};
use renderer::{attitude_to_render, world_to_render};
use simulation::{
    Craft, Event, HitKind, Jet, JetStatus, PlayerInput, RadarWarning, Stage, Team, World, iran,
    space, terrain,
};

use crate::commands::Controls;
use crate::drive;
use crate::effects::{self, Effects, Trail};
use crate::friends::{Friends, Kind};
use crate::hud;
use crate::mission::Mission;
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
    /// Behind the menu: nobody flies, or a computer pilot.
    Demo,
}

/// Measures of an aircraft type, in the frame of its model.
struct Look {
    model: ModelId,
    /// Pilot's eye; only the fighter has a modelled cockpit.
    eye: Vec3,
    /// Height and distance of the chase camera.
    chase: (f32, f32),
    /// Distance of the orbit camera.
    orbit: f32,
    /// Right wing tip.
    tip: Vec3,
    /// Contact point of the right main wheel.
    wheel: Vec3,
    /// Exit of the right nozzle and its radius.
    nozzle: (Vec3, f32),
    /// Underwing stations of the carried missiles, right side; empty when the
    /// aircraft carries its weapons in internal bays.
    pylons: &'static [Vec3],
}

const FIGHTER: Look = Look {
    model: ModelId::Player,
    eye: PILOT_EYE,
    chase: (3.6, 17.5),
    orbit: 18.5,
    tip: vec3(6.3, -0.05, 4.2),
    wheel: vec3(1.85, -2.4, 0.85),
    nozzle: (vec3(0.95, 0.06, 9.0), 0.52),
    pylons: &[
        vec3(4.52, -0.72, 2.4),
        vec3(4.88, -0.72, 2.4),
        vec3(2.82, -0.72, 1.0),
        vec3(3.18, -0.72, 1.0),
    ],
};
const BANDIT: Look = Look {
    model: ModelId::Bandit,
    tip: vec3(6.9, -0.05, 4.2),
    nozzle: (vec3(1.2, -0.1, 9.85), 0.48),
    ..FIGHTER
};
const AIRLINER: Look = Look {
    model: ModelId::Airliner,
    eye: vec3(0.0, 1.3, -15.6),
    chase: (8.5, 47.0),
    orbit: 44.0,
    tip: vec3(17.0, 0.7, 6.4),
    wheel: vec3(3.8, -3.6, 1.2),
    nozzle: (vec3(5.75, -1.75, 1.4), 0.55),
    pylons: &[],
};
const SPACECRAFT: Look = Look {
    model: ModelId::Spacecraft,
    eye: vec3(0.0, 0.9, -7.4),
    chase: (4.2, 24.0),
    orbit: 23.0,
    tip: vec3(7.4, -0.5, 6.0),
    wheel: vec3(2.3, -2.9, 1.1),
    nozzle: (vec3(0.95, 0.12, 8.0), 0.60),
    pylons: &[],
};

const F14: Look = Look {
    model: ModelId::F14,
    chase: (4.0, 20.0),
    orbit: 21.0,
    tip: vec3(9.6, 0.15, 1.3),
    nozzle: (vec3(1.05, 0.0, -0.1), 0.55),
    // Under the fixed wing gloves, flush with the lower skin.
    pylons: &[
        vec3(3.1, -0.24, -9.0),
        vec3(4.3, -0.20, -9.4),
        vec3(3.1, -0.24, -8.2),
        vec3(4.3, -0.20, -8.6),
    ],
    ..FIGHTER
};
const F22: Look = Look {
    model: ModelId::F22,
    tip: vec3(6.8, 0.0, 2.4),
    nozzle: (vec3(0.85, 0.0, -1.5), 0.5),
    pylons: &[],
    ..FIGHTER
};
const SU57: Look = Look {
    model: ModelId::Su57,
    chase: (4.2, 21.0),
    orbit: 22.0,
    tip: vec3(7.0, 0.0, 2.6),
    nozzle: (vec3(1.35, -0.25, -1.5), 0.58),
    pylons: &[
        vec3(3.6, -0.36, -7.6),
        vec3(4.7, -0.32, -7.6),
        vec3(3.6, -0.33, -6.4),
        vec3(4.7, -0.30, -6.4),
    ],
    ..FIGHTER
};
const B2: Look = Look {
    model: ModelId::B2,
    eye: vec3(0.0, 1.6, -4.0),
    chase: (7.0, 42.0),
    orbit: 40.0,
    tip: vec3(26.2, 0.0, 7.9),
    nozzle: (vec3(3.4, 0.62, -2.6), 0.5),
    pylons: &[],
    ..FIGHTER
};
const SR71: Look = Look {
    model: ModelId::Sr71,
    chase: (5.5, 30.0),
    orbit: 30.0,
    tip: vec3(8.4, -0.05, 10.0),
    nozzle: (vec3(3.0, -0.1, 5.0), 0.72),
    pylons: &[],
    ..FIGHTER
};
const X99: Look = Look {
    model: ModelId::X99,
    chase: (4.4, 22.0),
    orbit: 23.0,
    tip: vec3(7.6, -0.05, 3.2),
    nozzle: (vec3(1.05, -0.55, -1.02), 0.6),
    pylons: &[],
    ..FIGHTER
};

const F15_EAGLE: Look = Look {
    model: ModelId::F15Eagle,
    chase: (4.3, 20.8),
    orbit: 21.8,
    tip: vec3(6.64, 0.0, -1.93),
    nozzle: (vec3(0.92, -0.02, -0.50), 0.58),
    pylons: &[
        vec3(4.30, -0.31, -7.20),
        vec3(2.90, -0.34, -8.20),
        vec3(4.30, -0.31, -7.20),
        vec3(2.90, -0.34, -8.20),
    ],
    ..FIGHTER
};
const F16_FALCON: Look = Look {
    model: ModelId::F16Falcon,
    chase: (3.4, 16.6),
    orbit: 17.3,
    tip: vec3(4.91, 0.0, -1.51),
    nozzle: (vec3(0.00, 0.00, -2.55), 0.56),
    pylons: &[
        vec3(5.09, -0.14, -6.35),
        vec3(5.09, -0.14, -6.35),
        vec3(3.50, -0.52, -7.30),
        vec3(2.30, -0.52, -7.90),
    ],
    ..FIGHTER
};
const FA18_HORNET: Look = Look {
    model: ModelId::Fa18Hornet,
    chase: (3.8, 18.7),
    orbit: 19.6,
    tip: vec3(5.85, 0.0, -1.72),
    nozzle: (vec3(0.62, -0.02, -1.30), 0.46),
    pylons: &[
        vec3(6.03, -0.12, -6.30),
        vec3(6.03, -0.12, -6.30),
        vec3(4.20, -0.52, -7.20),
        vec3(3.00, -0.52, -7.80),
    ],
    ..FIGHTER
};
const F35_LIGHTNING: Look = Look {
    model: ModelId::F35Lightning,
    chase: (3.6, 17.4),
    orbit: 18.2,
    tip: vec3(5.44, 0.0, -1.59),
    nozzle: (vec3(0.00, -0.02, -1.90), 0.56),
    pylons: &[],
    ..FIGHTER
};
const F5_TIGER: Look = Look {
    model: ModelId::F5Tiger,
    chase: (3.3, 16.1),
    orbit: 16.9,
    tip: vec3(4.17, 0.0, -1.46),
    nozzle: (vec3(0.31, -0.02, -2.80), 0.29),
    pylons: &[
        vec3(4.30, -0.21, -8.20),
        vec3(4.30, -0.21, -8.20),
        vec3(2.80, -0.58, -8.30),
        vec3(1.70, -0.58, -8.60),
    ],
    ..FIGHTER
};
const F4_PHANTOM: Look = Look {
    model: ModelId::F4Phantom,
    chase: (4.2, 20.7),
    orbit: 21.7,
    tip: vec3(5.94, 0.0, -1.92),
    nozzle: (vec3(0.52, -0.30, -0.60), 0.50),
    pylons: &[
        vec3(2.20, -0.62, -8.00),
        vec3(3.60, -0.62, -7.40),
        vec3(2.20, -0.62, -8.00),
        vec3(3.60, -0.62, -7.40),
    ],
    ..FIGHTER
};
const A10_WARTHOG: Look = Look {
    model: ModelId::A10Warthog,
    chase: (3.8, 18.6),
    orbit: 19.5,
    tip: vec3(8.84, 0.0, -1.71),
    nozzle: (vec3(1.55, 0.95, -2.50), 0.56),
    pylons: &[
        vec3(5.20, -1.14, -9.40),
        vec3(3.80, -1.14, -9.40),
        vec3(5.20, -1.14, -9.40),
        vec3(2.40, -1.14, -9.40),
    ],
    ..FIGHTER
};
const B1B_LANCER: Look = Look {
    model: ModelId::B1bLancer,
    chase: (9.0, 44.7),
    orbit: 46.9,
    tip: vec3(12.09, 0.0, -4.32),
    nozzle: (vec3(3.60, -1.55, 0.60), 0.62),
    pylons: &[],
    ..FIGHTER
};
const B52_STRATOFORTRESS: Look = Look {
    model: ModelId::B52Stratofortress,
    chase: (9.9, 49.0),
    orbit: 51.4,
    tip: vec3(28.29, 0.0, -4.75),
    nozzle: (vec3(13.22, -0.80, -3.00), 0.55),
    pylons: &[],
    ..FIGHTER
};
const B21_RAIDER: Look = Look {
    model: ModelId::B21Raider,
    chase: (3.8, 18.7),
    orbit: 19.6,
    tip: vec3(22.59, 0.0, -1.72),
    nozzle: (vec3(2.60, 0.62, -6.20), 0.50),
    pylons: &[],
    ..FIGHTER
};
const MIG29_FULCRUM: Look = Look {
    model: ModelId::Mig29Fulcrum,
    chase: (3.9, 18.8),
    orbit: 19.7,
    tip: vec3(5.74, 0.0, -1.73),
    nozzle: (vec3(1.15, -0.30, -1.60), 0.54),
    pylons: &[
        vec3(4.30, -0.54, -6.60),
        vec3(3.10, -0.54, -7.40),
        vec3(4.30, -0.54, -6.60),
        vec3(3.10, -0.54, -7.40),
    ],
    ..FIGHTER
};
const MIG31_FOXHOUND: Look = Look {
    model: ModelId::Mig31Foxhound,
    chase: (5.0, 24.3),
    orbit: 25.5,
    tip: vec3(6.84, 0.0, -2.28),
    nozzle: (vec3(1.05, -0.05, 0.60), 0.70),
    pylons: &[
        vec3(3.20, -0.28, -7.20),
        vec3(4.80, -0.28, -6.40),
        vec3(3.20, -0.28, -7.20),
        vec3(4.80, -0.28, -6.40),
    ],
    ..FIGHTER
};
const SU27_FLANKER: Look = Look {
    model: ModelId::Su27Flanker,
    chase: (4.8, 23.5),
    orbit: 24.6,
    tip: vec3(7.50, 0.0, -2.20),
    nozzle: (vec3(1.25, -0.32, -0.10), 0.62),
    pylons: &[
        vec3(7.68, -0.16, -4.60),
        vec3(7.68, -0.16, -4.60),
        vec3(5.30, -0.56, -6.00),
        vec3(3.80, -0.56, -7.00),
    ],
    ..FIGHTER
};
const SU30_FLANKER: Look = Look {
    model: ModelId::Su30Flanker,
    chase: (4.8, 23.5),
    orbit: 24.6,
    tip: vec3(7.50, 0.0, -2.20),
    nozzle: (vec3(1.25, -0.32, -0.10), 0.62),
    pylons: &[
        vec3(7.68, -0.16, -4.60),
        vec3(7.68, -0.16, -4.60),
        vec3(5.30, -0.56, -6.00),
        vec3(3.80, -0.56, -7.00),
    ],
    ..FIGHTER
};
const SU33_FLANKER: Look = Look {
    model: ModelId::Su33Flanker,
    chase: (4.6, 22.6),
    orbit: 23.7,
    tip: vec3(7.50, 0.0, -2.11),
    nozzle: (vec3(1.25, -0.32, -0.10), 0.62),
    pylons: &[
        vec3(7.68, -0.16, -4.60),
        vec3(7.68, -0.16, -4.60),
        vec3(5.30, -0.56, -6.00),
        vec3(3.80, -0.56, -7.00),
    ],
    ..FIGHTER
};
const SU35_FLANKER: Look = Look {
    model: ModelId::Su35Flanker,
    chase: (4.8, 23.5),
    orbit: 24.6,
    tip: vec3(7.25, 0.0, -2.20),
    nozzle: (vec3(1.35, -0.32, -0.00), 0.62),
    pylons: &[
        vec3(7.43, -0.16, -4.70),
        vec3(7.43, -0.16, -4.70),
        vec3(5.30, -0.56, -6.00),
        vec3(3.80, -0.56, -7.00),
    ],
    ..FIGHTER
};
const RAFALE: Look = Look {
    model: ModelId::Rafale,
    chase: (3.5, 16.8),
    orbit: 17.6,
    tip: vec3(5.55, 0.0, -1.53),
    nozzle: (vec3(0.55, -0.02, -2.40), 0.44),
    pylons: &[
        vec3(5.73, -0.16, -5.30),
        vec3(5.73, -0.16, -5.30),
        vec3(3.60, -0.54, -6.60),
        vec3(2.40, -0.54, -7.40),
    ],
    ..FIGHTER
};
const TYPHOON: Look = Look {
    model: ModelId::Typhoon,
    chase: (3.6, 17.3),
    orbit: 18.1,
    tip: vec3(5.60, 0.0, -1.58),
    nozzle: (vec3(0.52, -0.02, -2.20), 0.44),
    pylons: &[
        vec3(5.78, -0.16, -4.70),
        vec3(5.78, -0.16, -4.70),
        vec3(3.70, -0.54, -6.40),
        vec3(2.50, -0.54, -7.20),
    ],
    ..FIGHTER
};
const GRIPEN: Look = Look {
    model: ModelId::Gripen,
    chase: (3.3, 15.8),
    orbit: 16.5,
    tip: vec3(4.33, 0.0, -1.43),
    nozzle: (vec3(0.00, 0.00, -2.90), 0.48),
    pylons: &[
        vec3(4.46, -0.16, -5.40),
        vec3(4.46, -0.16, -5.40),
        vec3(3.00, -0.54, -6.20),
        vec3(1.80, -0.54, -7.20),
    ],
    ..FIGHTER
};
const MIRAGE_2000: Look = Look {
    model: ModelId::Mirage2000,
    chase: (3.3, 16.2),
    orbit: 17.0,
    tip: vec3(4.64, 0.0, -1.47),
    nozzle: (vec3(0.00, 0.00, -2.90), 0.55),
    pylons: &[
        vec3(1.90, -0.58, -7.20),
        vec3(3.20, -0.58, -5.80),
        vec3(1.90, -0.58, -7.20),
        vec3(3.20, -0.58, -5.80),
    ],
    ..FIGHTER
};
const TORNADO: Look = Look {
    model: ModelId::Tornado,
    chase: (3.8, 18.5),
    orbit: 19.4,
    tip: vec3(4.44, 0.0, -1.70),
    nozzle: (vec3(0.55, -0.04, -1.90), 0.48),
    pylons: &[
        vec3(2.40, -0.42, -6.60),
        vec3(3.30, -0.42, -5.40),
        vec3(2.40, -0.42, -6.60),
        vec3(3.30, -0.42, -5.40),
    ],
    ..FIGHTER
};
const J10C: Look = Look {
    model: ModelId::J10c,
    chase: (3.7, 17.9),
    orbit: 18.7,
    tip: vec3(5.03, 0.0, -1.64),
    nozzle: (vec3(0.00, 0.00, -2.20), 0.55),
    pylons: &[
        vec3(5.16, -0.16, -4.30),
        vec3(5.16, -0.16, -4.30),
        vec3(3.40, -0.56, -5.60),
        vec3(2.00, -0.56, -6.80),
    ],
    ..FIGHTER
};
const J20_MIGHTY_DRAGON: Look = Look {
    model: ModelId::J20MightyDragon,
    chase: (4.5, 21.9),
    orbit: 22.9,
    tip: vec3(6.49, 0.0, -2.04),
    nozzle: (vec3(0.72, -0.04, -0.20), 0.52),
    pylons: &[],
    ..FIGHTER
};
const J35: Look = Look {
    model: ModelId::J35,
    chase: (3.9, 18.8),
    orbit: 19.7,
    tip: vec3(5.84, 0.0, -1.73),
    nozzle: (vec3(0.62, -0.02, -1.60), 0.50),
    pylons: &[],
    ..FIGHTER
};
const F2: Look = Look {
    model: ModelId::F2,
    chase: (3.5, 17.2),
    orbit: 18.0,
    tip: vec3(5.68, 0.0, -1.57),
    nozzle: (vec3(0.00, 0.00, -2.20), 0.55),
    pylons: &[
        vec3(5.81, -0.16, -5.70),
        vec3(5.81, -0.16, -5.70),
        vec3(3.60, -0.54, -6.80),
        vec3(2.20, -0.54, -7.60),
    ],
    ..FIGHTER
};
const X15: Look = Look {
    model: ModelId::X15,
    chase: (3.5, 17.2),
    orbit: 18.0,
    tip: vec3(3.40, 0.0, -1.57),
    nozzle: (vec3(0.00, 0.00, -2.30), 0.50),
    pylons: &[],
    ..FIGHTER
};
const X43A: Look = Look {
    model: ModelId::X43a,
    chase: (3.0, 12.0),
    orbit: 12.0,
    tip: vec3(0.78, 0.0, -0.37),
    nozzle: (vec3(0.00, -0.22, -7.95), 0.17),
    pylons: &[],
    ..FIGHTER
};
const X51A_WAVERIDER: Look = Look {
    model: ModelId::X51aWaverider,
    chase: (3.0, 12.0),
    orbit: 12.0,
    tip: vec3(1.00, 0.0, -0.76),
    nozzle: (vec3(0.00, -0.40, -6.20), 0.15),
    pylons: &[],
    ..FIGHTER
};

/// Dedicated model of a hangar aircraft.
fn fleet_look(index: usize) -> Option<&'static Look> {
    match simulation::fleet::aircraft(index).model? {
        "f14_tomcat" => Some(&F14),
        "f22_raptor" => Some(&F22),
        "su57_felon" => Some(&SU57),
        "b2_spirit" => Some(&B2),
        "sr71_blackbird" => Some(&SR71),
        "x99_phantom" => Some(&X99),
        "f15_eagle" => Some(&F15_EAGLE),
        "f16_falcon" => Some(&F16_FALCON),
        "fa18_hornet" => Some(&FA18_HORNET),
        "f35_lightning" => Some(&F35_LIGHTNING),
        "f5_tiger" => Some(&F5_TIGER),
        "f4_phantom" => Some(&F4_PHANTOM),
        "a10_warthog" => Some(&A10_WARTHOG),
        "b1b_lancer" => Some(&B1B_LANCER),
        "b52_stratofortress" => Some(&B52_STRATOFORTRESS),
        "b21_raider" => Some(&B21_RAIDER),
        "mig29_fulcrum" => Some(&MIG29_FULCRUM),
        "mig31_foxhound" => Some(&MIG31_FOXHOUND),
        "su27_flanker" => Some(&SU27_FLANKER),
        "su30_flanker" => Some(&SU30_FLANKER),
        "su33_flanker" => Some(&SU33_FLANKER),
        "su35_flanker" => Some(&SU35_FLANKER),
        "rafale" => Some(&RAFALE),
        "typhoon" => Some(&TYPHOON),
        "gripen" => Some(&GRIPEN),
        "mirage_2000" => Some(&MIRAGE_2000),
        "tornado" => Some(&TORNADO),
        "j10c" => Some(&J10C),
        "j20_mighty_dragon" => Some(&J20_MIGHTY_DRAGON),
        "j35" => Some(&J35),
        "f2" => Some(&F2),
        "x15" => Some(&X15),
        "x43a" => Some(&X43A),
        "x51a_waverider" => Some(&X51A_WAVERIDER),
        _ => None,
    }
}

fn look(jet: &Jet) -> &'static Look {
    if jet.team == Team::Blue {
        if let Some(look) = jet.fleet.and_then(fleet_look) {
            return look;
        }
    }
    match (jet.craft, jet.team) {
        (Craft::Airliner, _) => &AIRLINER,
        (Craft::Spacecraft, _) => &SPACECRAFT,
        (_, Team::Blue) => &FIGHTER,
        _ => &BANDIT,
    }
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
    /// Other players in the same flight.
    pub(crate) friends: Friends,
    /// Missiles and countermeasures that the player has fired.
    pub(crate) fired: (u8, u8),
    start: Start,
    pub(crate) accumulator: f64,
    pub(crate) effects: Effects,
    pub(crate) chase: Quat,
    pub(crate) look: (f32, f32),
    pub(crate) shake: f32,
    /// Tyre smoke that is due.
    pub(crate) skid: f32,
    zoom: f32,
    pub(crate) flyby: DVec3,
    last_eye: Eye,
    time: f64,
    /// Challenge of the chosen mode, if it is one.
    pub(crate) challenge: Option<crate::challenge::Challenge>,
    /// Airport of the flight, for challenges.
    airport: &'static simulation::iran::Airport,
    /// One-shot button presses latched until the next fixed simulation step.
    pub(crate) pending: Pending,
    /// Whether the sonic boom is armed; it rearms below Mach 0.95.
    boom_armed: bool,
}

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Pending {
    pub(crate) missile: bool,
    target: bool,
    weapon: bool,
    enter: bool,
    warp: bool,
    drive_lights: bool,
    drive_next: bool,
}

/// Sea-level density of the standard atmosphere, in kg/m³.
const SEA_LEVEL_DENSITY: f64 = 1.225;

/// Engine character of the aircraft the player flies.
fn engine_timbre(jet: &Jet) -> EngineTimbre {
    use simulation::fleet::Role;
    if let Some(index) = jet.fleet {
        let plane = simulation::fleet::aircraft(index);
        return match plane.role {
            Role::Bomber => EngineTimbre::Bomber,
            Role::Recon => EngineTimbre::Hypersonic,
            Role::Experimental => {
                if plane.name.contains("X-15") {
                    EngineTimbre::Rocket
                } else {
                    EngineTimbre::Hypersonic
                }
            }
            Role::Fighter => {
                if plane.mass < 11_000.0 {
                    EngineTimbre::LightFighter
                } else {
                    EngineTimbre::HeavyFighter
                }
            }
        };
    }
    match jet.craft {
        Craft::Spacecraft => EngineTimbre::Rocket,
        Craft::Airliner => EngineTimbre::Bomber,
        Craft::Fighter => EngineTimbre::HeavyFighter,
    }
}

/// Rotation of a camera that looks along a direction.
pub(crate) fn look_along(direction: Vec3, up: Vec3) -> Quat {
    let z = -direction.normalize_or(Vec3::NEG_Z);
    let x = up.cross(z).normalize_or(Vec3::X);
    Quat::from_mat3(&glam::Mat3::from_cols(x, z.cross(x), z))
}

pub(crate) fn ground_at(position: DVec3) -> f64 {
    terrain::surface(-position.z, position.x)
}

impl Session {
    #[cfg(not(target_os = "ios"))]
    pub(crate) fn new(seed: u32, difficulty: f64, start: Start) -> Self {
        let mut world = match start {
            Start::Runway => World::scramble(seed, difficulty),
            _ => World::new(seed, difficulty),
        };
        world.set_autopilot(start == Start::Demo);
        Self::with_world(world, start)
    }

    /// Starts the flight that the player chose in the menu.
    #[cfg(not(target_os = "ios"))]
    pub(crate) fn launch(mission: &Mission, seed: u32, difficulty: f64) -> Self {
        Self::launch_beside(mission, seed, difficulty, 0.0)
    }

    /// Like [`Self::launch`], some places away from the first player.
    pub(crate) fn launch_beside(mission: &Mission, seed: u32, difficulty: f64, slot: f64) -> Self {
        let mut world = mission.world(seed, difficulty);
        let start = if mission.starts_airborne() {
            world.shift_start(0.0, 60.0 * slot);
            Start::Air
        } else {
            world.shift_start(70.0 * slot, 0.0);
            Start::Runway
        };
        let mut session = Self::with_world(world, start);
        session.airport = mission.airport();
        session.challenge = crate::challenge::Challenge::new(mission.mode, mission.airport());
        session
    }

    /// Shows the chosen aircraft at the chosen place, behind the menu.
    pub(crate) fn preview(mission: &Mission, seed: u32) -> Self {
        let mut world = if mission.in_orbit() {
            World::orbit(seed)
        } else {
            World::free(mission.craft(), mission.airport(), seed)
        };
        if let Some(index) = mission.fleet() {
            world.fit_aircraft(index);
        }
        let gear = !mission.in_orbit();
        let mut session = Self::with_world(world, Start::Demo);
        session.gear_down = gear;
        session
    }

    /// Lever position at the start.
    pub(crate) fn first_throttle(&self) -> f64 {
        let orbit = self.world.player().state().altitude() > space::EDGE;
        match self.start {
            Start::Air if !orbit => 0.8,
            _ => 0.0,
        }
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
            friends: Friends::default(),
            fired: (0, 0),
            start,
            accumulator: 0.0,
            effects: Effects::new(),
            chase,
            look: (0.0, 0.0),
            shake: 0.0,
            skid: 0.0,
            zoom: 0.92,
            flyby: position,
            last_eye: Eye {
                position,
                rotation: chase,
                fov: 0.92,
            },
            time: 0.0,
            challenge: None,
            airport: &simulation::iran::AIRPORTS[0],
            pending: Pending::default(),
            boom_armed: state.air_data(glam::DVec3::ZERO).mach < 0.95,
        };
        if start == Start::Runway {
            let airport = iran::nearest_airport(state.position.x, state.position.y);
            let text = format!("{} • باند {}", airport.name, airport.runway);
            session.say(&text, GREEN);
        }
        session
    }

    /// Advances the challenge of the mode.
    fn advance_challenge(&mut self, drop: bool, dt: f64, synth: &mut Synth) {
        let player = self.world.player();
        let alive = player.is_alive();
        let state = *player.state();
        let (on_ground, height) = (player.on_ground(), player.height());
        let (mach, altitude) = (player.air.mach, state.altitude());
        let (impacts, note) = {
            let Some(challenge) = &mut self.challenge else {
                return;
            };
            if alive {
                challenge.fly(state.position, dt);
                if drop && !on_ground {
                    challenge.drop_bomb(state.position, state.velocity);
                }
                challenge.airborne(on_ground, height);
                challenge.record(mach, altitude);
            }
            let impacts = challenge.bombs_step(dt);
            (impacts, challenge.take_note())
        };
        for position in impacts {
            let event = Event::Explosion {
                position,
                velocity: DVec3::ZERO,
                size: 1.8,
            };
            self.react(&event, synth);
        }
        if let Some(note) = note {
            self.say(&note, GREEN);
        }
    }

    /// Airport of the flight.
    pub(crate) fn airport(&self) -> &'static simulation::iran::Airport {
        self.airport
    }

    /// Shows a message about the network.
    pub(crate) fn tell(&mut self, text: &str) {
        self.say(text, AMBER);
    }

    /// Shows a short message, as when a landmark is reached.
    #[cfg(not(target_os = "ios"))]
    pub(crate) fn announce(&mut self, text: &str) {
        self.say(text, AMBER);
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
        // One key does both: a car on the ground, flaps everywhere else.
        let driving = self.world.driving().is_some();
        let enter =
            controls.enter && (driving || self.touch.is_some() || self.world.can_change_vehicle());
        self.flaps_down ^= controls.flaps || (controls.enter && !enter);
        if self.world.player().on_ground() {
            self.gear_down = true;
        }
        let bomber = self
            .challenge
            .as_ref()
            .is_some_and(|c| c.mode == crate::mission::Mode::Bomber);
        // Latch one-shot presses so short frames (dt < FIXED_TIMESTEP) never drop a tap.
        self.pending.missile |= controls.missile && !bomber;
        self.pending.target |= controls.target;
        self.pending.weapon |= controls.weapon;
        self.pending.enter |= enter;
        self.pending.warp |= controls.warp;
        self.pending.drive_lights |= controls.drive.lights;
        self.pending.drive_next |= controls.drive.next;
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
            // In the bomber mission the missile button releases a bomb only.
            fire_missile: self.pending.missile
                && !self
                    .challenge
                    .as_ref()
                    .is_some_and(|challenge| challenge.mode == crate::mission::Mode::Bomber),
            flares: controls.flares,
            next_target: self.pending.target,
            switch_weapon: self.pending.weapon,
            enter: self.pending.enter,
            drive: simulation::DriveInput {
                lights: self.pending.drive_lights,
                next: self.pending.drive_next,
                ..controls.drive
            },
            warp: self.pending.warp,
        };
        while self.accumulator >= FIXED_TIMESTEP {
            self.accumulator -= FIXED_TIMESTEP;
            self.world.step(&input, FIXED_TIMESTEP);
            // A press acts once, however many steps the frame needs.
            self.pending = Pending::default();
            input.fire_missile = false;
            input.next_target = false;
            input.switch_weapon = false;
            input.enter = false;
            input.warp = false;
            input.drive.lights = false;
            input.drive.next = false;
        }
        self.advance_challenge(controls.missile, dt, synth);
        let step = dt as f32;
        self.effects.step(step);
        let mut events = self.world.drain_events();
        for event in &events {
            let me = self.world.player().id;
            match event {
                Event::Launch { shooter, .. } if *shooter == me => {
                    self.fired.0 = self.fired.0.wrapping_add(1);
                }
                Event::Flare { owner, .. } if *owner == me => {
                    self.fired.1 = self.fired.1.wrapping_add(1);
                }
                _ => {}
            }
        }
        events.extend(self.friends.step(dt));
        for event in &events {
            self.react(event, synth);
        }
        self.leave_trails();
        self.car_smoke(step);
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
        self.sonic_boom(synth);
        synth.set(self.car_sound(self.sound()));
    }

    /// Plays the sonic boom once each time the player accelerates through Mach 1.
    ///
    /// The boom rearms only below Mach 0.95, so hovering near the speed of
    /// sound does not repeat it.
    fn sonic_boom(&mut self, synth: &mut Synth) {
        let player = self.world.player();
        let mach = player.air.mach;
        if mach < 0.95 {
            self.boom_armed = true;
        } else if self.boom_armed && mach >= 1.0 {
            self.boom_armed = false;
            if player.status != JetStatus::Destroyed && self.world.driving().is_none() {
                synth.play(Shot::SonicBoom, 0.9, 0.0, 0.0);
            }
        }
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
                    let text = if radar {
                        "موشک راداری شلیک شد"
                    } else {
                        "موشک حرارتی شلیک شد"
                    };
                    self.say(text, GREEN);
                }
            }
            Event::Flare { position, .. } => play(Shot::Flare, position, 0.6),
            Event::Decoyed { target, .. } => {
                if target == me {
                    self.say("موشک فریب خورد", GREEN);
                }
            }
            Event::Kill {
                victim,
                shooter,
                kind,
                ..
            } => {
                if victim == me {
                    self.say("هواپیما از دست رفت", RED);
                } else if shooter == me {
                    synth.play(Shot::Beep, 0.6, 0.0, 0.0);
                    let how = match kind {
                        HitKind::Gun => "سرنگونی با مسلسل",
                        HitKind::Missile => "سرنگونی با موشک",
                        HitKind::Ground => "دشمن به زمین خورد",
                    };
                    self.say(how, WHITE);
                }
            }
            Event::Touchdown {
                position,
                sink_rate,
            } => {
                let airport = self.airport;
                let alive = self.world.player().is_alive();
                let note = if alive {
                    self.challenge.as_mut().and_then(|challenge| {
                        let (heading, _, roll) = flight_model::attitude::to_heading_pitch_roll(
                            self.world.player().state().attitude,
                        );
                        challenge.touchdown(
                            crate::challenge::Touchdown {
                                sink_rate,
                                heading,
                                roll,
                                gear_down: self.gear_down,
                            },
                            position,
                            airport,
                        );
                        challenge.take_note()
                    })
                } else {
                    None
                };
                if let Some(note) = note {
                    self.say(&note, GREEN);
                }
                // Hard arrivals thump harder; the gain stays within 0.55..=1.0.
                let intensity = 0.55 + 0.45 * (sink_rate.abs() / 4.0).min(1.0);
                play(Shot::Screech, position, intensity);
                self.shake = (self.shake + 0.12 * sink_rate as f32).min(1.0);
                let (at, rotation) = self.pose(self.world.player());
                let drift = self.velocity_of(me);
                let place = look(self.world.player()).wheel;
                for side in [-1.0, 1.0] {
                    let wheel = vec3(place.x * side, place.y, place.z);
                    let wheel = at + (rotation * wheel).as_dvec3();
                    self.effects.tyre_smoke(wheel, drift, 14);
                }
            }
            Event::Gear { .. } => synth.play(Shot::Gear, 0.7, 0.0, 0.0),
            Event::Serviced => {
                let text = if self.world.player().craft == Craft::Fighter {
                    "سوخت‌گیری و تجهیز کامل شد"
                } else {
                    "سوخت‌گیری کامل شد"
                };
                self.say(text, GREEN);
            }
            Event::Rearmed => self.say("مهمات دوباره پر شد", GREEN),
            Event::EnteredCar { kind } => {
                synth.play(Shot::Gear, 0.25, 0.0, 0.0);
                if !matches!(self.view, View::Chase | View::Cockpit) {
                    self.view = View::Chase;
                }
                self.look = (0.0, 0.0);
                self.say(drive::name(kind), GREEN);
            }
            Event::LeftCar => {
                self.view = View::Chase;
                self.look = (0.0, 0.0);
                self.say("به هواپیما بازگشتید", GREEN);
            }
            Event::MustStop => self.say("اول روی زمین کاملاً بایستید", AMBER),
            Event::Bump { position, speed } => self.bump(position, speed, synth),
            Event::Docked => {
                synth.play(Shot::Gear, 0.8, 0.0, 0.0);
                self.say("به ایستگاه فضایی خوش آمدید", GREEN);
            }
            Event::Space { leaving: true } => self.say("به فضا رسیدید", WHITE),
            Event::Space { leaving: false } => self.say("به جو زمین بازگشتید", WHITE),
            Event::Landmark { name } => self.say(&format!("به {name} رسیدید"), AMBER),
            Event::Wave { number } => {
                self.say(&format!("موج {number}؛ دشمن در راه است"), AMBER);
            }
        }
    }

    fn velocity_of(&self, id: EntityId) -> Vec3 {
        self.world
            .jets()
            .iter()
            .chain(self.friends.jets())
            .find(|jet| jet.id == id)
            .map_or(Vec3::ZERO, |jet| {
                world_to_render(jet.state().velocity).as_vec3()
            })
    }

    fn leave_trails(&mut self) {
        let mut trails = Vec::new();
        let mut embers = Vec::new();
        for (id, missile) in self.world.missiles() {
            let key = u64::from(id.0) << 8;
            if missile.is_burning() {
                let at = world_to_render(missile.body.position);
                let velocity = world_to_render(missile.body.velocity).as_vec3();
                let tail = at - velocity.normalize_or_zero().as_dvec3() * 1.8;
                trails.push((key, Trail::Missile, tail, velocity, 1.0));
            }
        }
        for round in &self.friends.rounds {
            let kind = match round.kind {
                Kind::Missile if round.is_burning() => Trail::Missile,
                Kind::Flare => Trail::Flare,
                _ => continue,
            };
            let velocity = world_to_render(round.velocity).as_vec3();
            let at = world_to_render(round.position);
            let tail = at - velocity.normalize_or_zero().as_dvec3() * 1.8;
            trails.push((u64::from(round.id) << 8, kind, tail, velocity, 1.0));
        }
        for flare in self.world.flares() {
            let at = world_to_render(flare.body.position);
            let velocity = world_to_render(flare.body.velocity).as_vec3();
            trails.push((u64::from(flare.id.0) << 8, Trail::Flare, at, velocity, 1.0));
        }
        for jet in self.world.jets().iter().chain(self.friends.jets()) {
            let key = u64::from(jet.id.0) << 8;
            let (at, rotation) = self.pose(jet);
            let velocity = world_to_render(jet.state().velocity).as_vec3();
            let spot = |x, y, z| at + (rotation * vec3(x, y, z)).as_dvec3();
            match jet.status {
                JetStatus::Falling(_) => {
                    trails.push((key + 1, Trail::Burning, spot(0.0, 0.3, 4.0), velocity, 1.0));
                }
                JetStatus::Alive => {
                    let reheat = jet.engine.reheat() as f32;
                    if reheat > 0.3 && jet.craft == Craft::Fighter {
                        trails.push((
                            key + 5,
                            Trail::Exhaust,
                            spot(0.0, nozzle_of(jet).y, nozzle_of(jet).z),
                            velocity,
                            reheat,
                        ));
                        for exit in nozzle_exits(jet, look(jet)).iter() {
                            embers.push((spot(exit.x, exit.y, exit.z + 0.15), velocity));
                        }
                    }
                    let hurt = 1.0 - (jet.structure / 55.0) as f32;
                    if hurt > 0.0 {
                        let at = spot(0.6, 0.3, 7.0);
                        trails.push((key + 2, Trail::Damage, at, velocity, 0.5 + hurt));
                    }
                    let strength = condensation::vortex_trails(&jet.air, jet.load_factor) as f32;
                    for (side, x) in [(3, -1.0), (4, 1.0)] {
                        let tip = look(jet).tip;
                        if strength > 0.05 {
                            let tip = spot(x * tip.x, tip.y, tip.z);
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
        let near = self.last_eye.position;
        for (at, velocity) in embers {
            if at.distance(near) < 400.0 {
                let back = -velocity.normalize_or(Vec3::NEG_Z);
                self.effects.embers(at, back, velocity);
            }
        }
    }

    fn move_camera(&mut self, controls: &Controls, dt: f32) {
        self.look.0 += controls.look.0;
        self.look.1 = (self.look.1 + controls.look.1).clamp(-1.3, 1.3);
        if controls.look == (0.0, 0.0) && self.view != View::Orbit {
            let keep = (-1.6 * dt).exp();
            self.look = (self.look.0 * keep, self.look.1 * keep);
        }
        self.shake *= (-3.2 * dt).exp();
        if let Some(mut eye) = self.car_eye(dt) {
            let wobble = (self.time as f32 * 47.0).sin() * self.shake * 0.006;
            eye.rotation = (eye.rotation * Quat::from_rotation_x(wobble)).normalize();
            self.last_eye = self.fixed_eye.unwrap_or(eye);
            return;
        }
        let player = self.world.player();
        let (at, rotation) = self.pose(player);
        self.chase = self
            .chase
            .slerp(rotation, 1.0 - (-6.5 * dt).exp())
            .normalize();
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
                let head = look(player).eye + vec3(0.0, -0.006 * g, 0.004 * g);
                Eye {
                    position: at + (rotation * head).as_dvec3(),
                    rotation: rotation * turn * Quat::from_rotation_x(-0.13),
                    fov: 1.22,
                }
            }
            View::Chase => {
                let frame = self.chase * turn;
                let (height, distance) = look(player).chase;
                let distance = distance * (1.0 + 0.17 * reheat);
                let position = at + (frame * vec3(0.0, height, distance)).as_dvec3();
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
            View::Orbit if self.start == Start::Demo => {
                let (_, facing) = self.pose(player);
                // Low three-quarter view from the front left, in the aircraft frame.
                let offset = facing * vec3(-15.0, 2.6, -27.0);
                let target = at + (facing * vec3(6.0, 1.0, 0.0)).as_dvec3();
                let position = at + offset.as_dvec3();
                Eye {
                    position,
                    rotation: look_along((target - position).as_vec3(), Vec3::Y),
                    fov: 0.72,
                }
            }
            View::Orbit => {
                let angle = if self.start == Start::Demo {
                    // Low three-quarter view from the front left.
                    2.55 + std::f32::consts::PI
                } else {
                    self.look.0 + 2.4
                };
                let tilt = if self.start == Start::Demo {
                    0.07
                } else {
                    0.16 + self.look.1
                };
                let out = vec3(
                    angle.sin() * tilt.cos(),
                    tilt.sin(),
                    angle.cos() * tilt.cos(),
                );
                let distance = look(player).orbit;
                let rotation = look_along(-out, Vec3::Y);
                // The showcase keeps the aircraft centre-left, clear of the right info.
                let aside = if self.start == Start::Demo {
                    rotation * Vec3::X * distance * 0.20
                } else {
                    Vec3::ZERO
                };
                Eye {
                    position: at + (out * distance + aside).as_dvec3(),
                    rotation,
                    fov: if self.start == Start::Demo {
                        0.62
                    } else {
                        0.85
                    },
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
        // Light speed widens the view.
        eye.fov *= 1.0 + 0.42 * self.world.warp() as f32;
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
            motor: 0.0,
            volume: if demo { 0.35 } else { 0.8 },
            mach: player.air.mach as f32,
            air_density_ratio: (player.air.density / SEA_LEVEL_DENSITY).clamp(0.0, 1.0) as f32,
            warp: self.world.warp() as f32,
            timbre: engine_timbre(player),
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

    /// Score and kills, which only a fight has.
    pub(crate) fn result(&self) -> Option<(u32, u32)> {
        let world = &self.world;
        (!world.is_peaceful()).then(|| (world.score(), world.kills()))
    }

    /// Describes the current moment to the renderer.
    pub(crate) fn frame(&self, size: (u32, u32), show_hud: bool) -> Frame {
        let eye = self.last_eye;
        let player = self.world.player();
        let mut draws = Vec::new();
        let mut streams = Vec::new();
        let mut extra = Vec::new();
        let mut flashes: Vec<Flash> = self.effects.flashes().collect();
        let driven = self.driven().map(|(_, at, _)| at);
        let inside = self.view == View::Cockpit
            && driven.is_none()
            && self.fixed_eye.is_none()
            && player.status != JetStatus::Destroyed;
        let subject = driven.unwrap_or_else(|| self.pose(player).0);

        for jet in self.world.jets().iter().chain(self.friends.jets()) {
            if jet.status == JetStatus::Destroyed {
                continue;
            }
            let own = jet.id == player.id;
            let (position, rotation) = self.pose(jet);
            let blue = jet.team == Team::Blue;
            let look = look(jet);
            let rocket = jet.craft == Craft::Spacecraft;
            let reheat = match jet.craft {
                Craft::Fighter => jet.engine.reheat(),
                Craft::Airliner => 0.0,
                Craft::Spacecraft => 0.55 * jet.engine.state().spool + 0.45 * jet.engine.reheat(),
            };
            let spool = jet.engine.state().spool as f32;
            let cockpit = own && inside;
            let seat = if cockpit { PILOT_EYE } else { Vec3::ZERO };
            // Only the fighter has a cockpit; the others look out of the nose.
            if cockpit && jet.craft != Craft::Fighter {
                continue;
            }
            draws.push(Draw {
                model: if cockpit {
                    ModelId::Cockpit
                } else {
                    look.model
                },
                position: position + (rotation * seat).as_dvec3(),
                rotation,
                motions: motions(jet),
                heat: reheat as f32,
                tracked: own && driven.is_none(),
            });
            let at = |p: Vec3| position + (rotation * p).as_dvec3();
            if !(own && inside) {
                if jet.craft == Craft::Fighter && blue {
                    for (model, position) in stores(jet, look) {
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
                let (nozzle, radius) = look.nozzle;
                if position.distance(eye.position) < 6_000.0 {
                    let plume = Plume::new(f64::from(radius) * 2.0, jet.air.mach, reheat);
                    for (index, exit) in nozzle_exits(jet, look).iter().enumerate() {
                        // Keeps the flicker phase of the old left (-1) and right (+1) flames.
                        let side = if index % 2 == 0 { -1.0 } else { 1.0 };
                        streams.push(Jetstream {
                            position: at(*exit),
                            rotation,
                            shape: [
                                radius,
                                plume.core_length() as f32
                                    * if flame_profile(jet, reheat) > 0.35 {
                                        0.95
                                    } else {
                                        1.75
                                    },
                                plume.cell_length() as f32,
                                plume.cells as f32,
                            ],
                            state: [
                                plume_light(reheat as f32, rocket),
                                0.37 + side * 0.21,
                                flame_profile(jet, reheat),
                                spool,
                            ],
                        });
                    }
                }
                if reheat > 0.1 {
                    flashes.push(Flash {
                        position: at(vec3(0.0, nozzle.y, nozzle.z + 1.2)),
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
        if !inside {
            self.thrusters(&eye, &mut extra);
        }
        self.draw_cars(&eye, &mut draws, &mut extra, &mut flashes);
        self.weapons(&eye, &mut draws, &mut streams, &mut extra, &mut flashes);

        let scale = size.1 as f32 / 1_080.0;
        let mut overlay = Canvas::new();
        if show_hud && self.start != Start::Demo {
            hud::draw(&mut overlay, self, size);
        }
        if show_hud && self.start != Start::Demo {
            crate::challenge_hud::draw(&mut overlay, self, size);
        }
        let focus = if inside {
            (400.0, 1.6 * scale)
        } else {
            // Outside, everything is far enough away to be sharp.
            (400.0, 0.0)
        };
        Frame {
            eye,
            time: self.time,
            draws,
            sprites: self.effects.sprites(eye.position, &extra),
            streams,
            flashes,
            overlay,
            panels: (inside && player.craft == Craft::Fighter).then(|| hud::panels(self)),
            focus,
            shutter: 0.45,
            exposure: 0.74,
            warp: self.world.warp() as f32,
            subject,
        }
    }

    /// Adds the jets of the thrusters that turn a spacecraft.
    fn thrusters(&self, eye: &Eye, extra: &mut Vec<crate::render::Sprite>) {
        let player = self.world.player();
        if !player.has_thrusters() || !player.is_alive() {
            return;
        }
        let power = space::authority(&player.air) as f32;
        if power < 0.2 || self.world.is_docked() {
            return;
        }
        let (at, rotation) = self.pose(player);
        let c = &player.controls;
        let (pitch, roll, yaw) = (c.pitch as f32, c.roll as f32, c.yaw as f32);
        let flicker = 0.75 + 0.25 * (self.time * 190.0).sin() as f32;
        let up = Vec3::Y;
        // Place, direction of the gas, and strength.
        for (place, gas, strength) in [
            (vec3(0.0, 1.1, -6.6), up, -pitch),
            (vec3(0.0, -1.0, -6.6), -up, pitch),
            (vec3(6.8, -0.3, 4.6), up, roll),
            (vec3(-6.8, -0.3, 4.6), up, -roll),
            (vec3(1.2, 0.1, -6.8), Vec3::X, -yaw),
            (vec3(-1.2, 0.1, -6.8), Vec3::NEG_X, yaw),
        ] {
            let strength = strength * power * flicker;
            if strength < 0.05 {
                continue;
            }
            for k in 0..4 {
                let along = 0.25 + 0.42 * k as f32;
                let spot = at + (rotation * (place + gas * along)).as_dvec3();
                let color = vec3(0.72, 0.84, 1.0) * strength * 5.0 / (1.0 + k as f32);
                let place = (spot - eye.position).as_vec3();
                extra.push(effects::glow(place, 0.28 + 0.26 * k as f32, color));
            }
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
        let own = self.world.missiles().iter().map(|(id, missile)| {
            let body = &missile.body;
            let radar = missile.spec.kind == combat::WeaponKind::RadarMissile;
            let position = body.position - body.velocity * back;
            (id.0, position, body.velocity, radar, missile.is_burning())
        });
        let shown = self.friends.rounds.iter();
        let theirs = shown
            .clone()
            .filter(|r| r.kind == Kind::Missile)
            .map(|r| (r.id, r.position, r.velocity, false, r.is_burning()));
        for (id, position, velocity, radar, burning) in own.chain(theirs) {
            let position = world_to_render(position);
            let forward = world_to_render(velocity)
                .as_vec3()
                .normalize_or(Vec3::NEG_Z);
            let rotation = along(-forward);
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
            if burning {
                let tail = position - forward.as_dvec3() * 1.55;
                let place = (tail - eye.position).as_vec3();
                extra.push(effects::glow(place, 1.5, vec3(1.0, 0.72, 0.42) * 26.0));
                streams.push(Jetstream {
                    position: tail,
                    rotation,
                    shape: [0.14, 4.2, 0.42, 5.0],
                    state: [1.0, (id % 1_000) as f32 * 0.37, 0.0, 1.0],
                });
                flashes.push(Flash {
                    position: tail,
                    radius: 40.0,
                    color: vec3(1.0, 0.7, 0.4) * 40.0,
                });
            }
        }
        let own = self.world.bullets().iter().filter(|b| b.tracer).map(|b| {
            let position = b.body.position - b.body.velocity * back;
            (position, b.body.velocity, b.team == Team::Blue)
        });
        let theirs = shown
            .clone()
            .filter(|r| r.kind == Kind::Tracer)
            .map(|r| (r.position, r.velocity, true));
        for (position, velocity, friendly) in own.chain(theirs) {
            let position = world_to_render(position);
            let forward = world_to_render(velocity).as_vec3().normalize_or_zero();
            let place = (position - eye.position).as_vec3();
            let color = if friendly {
                vec3(1.0, 0.46, 0.14)
            } else {
                vec3(0.35, 1.0, 0.40)
            };
            // Keep distant rounds at least a pixel or so wide.
            let width = 0.055 + place.length() * 0.0009;
            extra.push(effects::streak(place, width, forward * 5.0, color * 30.0));
        }
        let own = self.world.flares().iter().map(|f| (f.body.position, f.age));
        let theirs = shown
            .filter(|r| r.kind == Kind::Flare)
            .map(|r| (r.position, r.age));
        for (position, age) in own.chain(theirs) {
            let position = world_to_render(position);
            let left = (1.0 - age as f32 / 4.0).clamp(0.0, 1.0).sqrt();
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

/// Flame profile of an aircraft, stored in the plume state (see `plume.wgsl`):
/// 0 classic fighters, 0.25 fifth-generation and hypersonic, 0.4 bombers.
fn flame_profile(jet: &Jet, reheat: f64) -> f32 {
    if jet.craft == Craft::Spacecraft {
        return 0.25;
    }
    let Some(index) = jet.fleet.filter(|_| jet.team == Team::Blue) else {
        return 0.0;
    };
    match simulation::fleet::aircraft(index).model {
        Some(
            "f22_raptor" | "f35_lightning" | "su57_felon" | "j20_mighty_dragon" | "j35"
            | "sr71_blackbird" | "x15" | "x43a" | "x51a_waverider" | "x99_phantom",
        ) => 0.25,
        // The B-1B lights its afterburners at high throttle.
        Some("b1b_lancer") if reheat > 0.5 => 0.0,
        Some("a10_warthog" | "b2_spirit" | "b21_raider" | "b52_stratofortress" | "b1b_lancer") => {
            0.4
        }
        _ => 0.0,
    }
}

/// Strength of a plume; a rocket burns whenever its engine runs.
fn plume_light(reheat: f32, rocket: bool) -> f32 {
    if rocket { reheat * 1.35 } else { reheat }
}

/// Missiles still on the rails, in the frame of the player model.
fn nozzle_of(jet: &Jet) -> Vec3 {
    look(jet).nozzle.0
}

/// Where the afterburner flames of an aircraft leave it, in the model frame
/// (x right, y up, z back). At most eight exits.
#[derive(Debug, Clone, Copy, PartialEq)]
struct NozzleExits {
    points: [Vec3; 8],
    count: usize,
}

impl NozzleExits {
    fn iter(&self) -> impl Iterator<Item = &Vec3> {
        self.points[..self.count].iter()
    }
}

fn exits(points: &[Vec3]) -> NozzleExits {
    let mut out = NozzleExits {
        points: [Vec3::ZERO; 8],
        count: points.len(),
    };
    out.points[..points.len()].copy_from_slice(points);
    out
}

/// One flame on the centre line, at the height and station of the nozzle.
fn single(nozzle: Vec3) -> NozzleExits {
    exits(&[vec3(0.0, nozzle.y, nozzle.z)])
}

/// Two flames at the left and right nozzle exits.
fn twin(nozzle: Vec3) -> NozzleExits {
    exits(&[
        vec3(-nozzle.x, nozzle.y, nozzle.z),
        vec3(nozzle.x, nozzle.y, nozzle.z),
    ])
}

/// Nozzle layout of a hangar aircraft, from the measured exits of its own
/// model: one centred flame for single-engine jets, four for the B-1B and
/// eight for the B-52.
fn fleet_exits(index: usize, look: &Look) -> NozzleExits {
    let nozzle = look.nozzle.0;
    match simulation::fleet::aircraft(index).model {
        Some("b1b_lancer") => exits(&[
            vec3(-3.60, -1.55, 0.60),
            vec3(-2.20, -1.55, 0.60),
            vec3(2.20, -1.55, 0.60),
            vec3(3.60, -1.55, 0.60),
        ]),
        Some("b52_stratofortress") => exits(&[
            vec3(-13.22, -0.80, -3.00),
            vec3(-11.98, -0.80, -3.00),
            vec3(-6.82, -0.55, -7.00),
            vec3(-5.58, -0.55, -7.00),
            vec3(5.58, -0.55, -7.00),
            vec3(6.82, -0.55, -7.00),
            vec3(11.98, -0.80, -3.00),
            vec3(13.22, -0.80, -3.00),
        ]),
        _ if nozzle.x.abs() < 1e-3 => single(nozzle),
        _ => twin(nozzle),
    }
}

/// Exits of the flames of this aircraft.
fn nozzle_exits(jet: &Jet, look: &Look) -> NozzleExits {
    match jet.fleet {
        Some(index) if jet.team == Team::Blue => fleet_exits(index, look),
        _ => twin(look.nozzle.0),
    }
}

/// Carried missiles on the underwing stations of this aircraft.
fn stores(jet: &Jet, look: &Look) -> Vec<(ModelId, Vec3)> {
    let stations = look.pylons;
    if stations.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut place = |model: ModelId, count: u32, first: usize| {
        for i in 0..count.min(4) as usize {
            let station = stations[(first + i / 2).min(stations.len() - 1)];
            let side = if i % 2 == 1 { 1.0 } else { -1.0 };
            out.push((model, vec3(side * station.x, station.y, station.z)));
        }
    };
    place(ModelId::Missile, jet.infrared, 0);
    place(ModelId::RadarMissile, jet.radar, 2);
    out
}

/// Deflections of the movable parts.
fn motions(jet: &Jet) -> Vec<(&'static str, Motion)> {
    if jet.craft != Craft::Fighter {
        return large_motions(jet);
    }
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

/// Deflections of the airliner and the spacecraft.
fn large_motions(jet: &Jet) -> Vec<(&'static str, Motion)> {
    let s = jet.surfaces.position();
    let (pitch, roll, yaw, flaps) = (s.pitch as f32, s.roll as f32, s.yaw as f32, s.flaps as f32);
    let mut motions = vec![
        ("flap_R", Motion::Turn(0.50 * flaps - 0.25 * roll)),
        ("flap_L", Motion::Turn(0.50 * flaps + 0.25 * roll)),
        ("elevator", Motion::Turn(-0.36 * pitch)),
        ("rudder", Motion::Turn(0.40 * yaw)),
    ];
    let extension = jet.gear.extension() as f32;
    if extension < 0.02 {
        motions.push(("gear", Motion::Hide));
        return motions;
    }
    let squeeze = jet.gear.loads().compression;
    let lift = 2.2 * (1.0 - extension);
    let names = ["gear_nose", "gear_main_L", "gear_main_R"];
    motions.extend(
        names
            .into_iter()
            .zip(squeeze)
            .map(|(name, squeeze)| (name, Motion::Leg(0.0, squeeze as f32 + lift))),
    );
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
    fn every_hangar_aircraft_emits_from_its_nozzles() {
        let single_engine = [2, 5, 22, 23, 25, 28, 29, 31, 32];
        for index in 0..simulation::fleet::FLEET.len() {
            let look = fleet_look(index).unwrap_or(&FIGHTER);
            let points: Vec<Vec3> = fleet_exits(index, look).iter().copied().collect();
            let nozzle = look.nozzle.0;
            if single_engine.contains(&index) {
                assert_eq!(
                    points,
                    vec![vec3(0.0, nozzle.y, nozzle.z)],
                    "aircraft {index}"
                );
            } else if index == 10 {
                assert_eq!(
                    points,
                    vec![
                        vec3(-3.60, -1.55, 0.60),
                        vec3(-2.20, -1.55, 0.60),
                        vec3(2.20, -1.55, 0.60),
                        vec3(3.60, -1.55, 0.60),
                    ],
                    "B-1B has four nozzles"
                );
            } else if index == 11 {
                assert_eq!(points.len(), 8, "B-52 has eight nozzles");
                assert_eq!(points[7], vec3(13.22, -0.80, -3.00));
            } else {
                assert_eq!(
                    points,
                    vec![
                        vec3(-nozzle.x, nozzle.y, nozzle.z),
                        vec3(nozzle.x, nozzle.y, nozzle.z)
                    ],
                    "aircraft {index}"
                );
                assert!(nozzle.x > 0.0, "aircraft {index}: twin nozzles are apart");
            }
        }
    }

    #[test]
    fn wave_one_aircraft_keep_their_measured_nozzles() {
        for (index, right) in [
            (0, vec3(1.05, 0.0, -0.1)),
            (4, vec3(0.85, 0.0, -1.5)),
            (19, vec3(1.35, -0.25, -1.5)),
            (9, vec3(3.4, 0.62, -2.6)),
            (30, vec3(3.0, -0.1, 5.0)),
            (33, vec3(1.05, -0.55, -1.02)),
        ] {
            let look = fleet_look(index).expect("dedicated model");
            let points: Vec<Vec3> = fleet_exits(index, look).iter().copied().collect();
            assert_eq!(
                points,
                vec![vec3(-right.x, right.y, right.z), right],
                "aircraft {index}"
            );
        }
    }

    #[test]
    fn aircraft_outside_the_hangar_keep_two_flames() {
        for look in [&FIGHTER, &BANDIT, &AIRLINER, &SPACECRAFT] {
            let points: Vec<Vec3> = twin(look.nozzle.0).iter().copied().collect();
            assert_eq!(points.len(), 2);
            assert_eq!(points[1], look.nozzle.0);
        }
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
    fn every_craft_and_mode_can_be_drawn() {
        use crate::mission::Mode;
        for mode in [Mode::Combat, Mode::Open, Mode::Airliner, Mode::Space] {
            for airborne in [false, true] {
                let mission = Mission {
                    mode,
                    airborne,
                    ..Mission::default()
                };
                let mut session = Session::launch(&mission, 5, 0.4);
                for view in [View::Chase, View::Cockpit, View::Orbit] {
                    session.view = view;
                    session.update(&Controls::default(), 0.05, &mut silent());
                    let frame = session.frame((1_280, 720), true);
                    assert!(!frame.overlay.vertices().is_empty());
                    let own = look(session.world.player()).model;
                    let seen = frame.draws.iter().any(|draw| draw.model == own);
                    assert_eq!(seen, view != View::Cockpit, "{mode:?} {view:?}");
                }
                let preview = Session::preview(&mission, 5);
                assert!(preview.world.is_peaceful());
            }
        }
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

    #[test]
    fn releasing_a_bomb_does_not_launch_a_missile() {
        let mission = Mission {
            mode: crate::mission::Mode::Bomber,
            airborne: true,
            ..Mission::default()
        };
        let mut session = Session::launch(&mission, 3, 0.4);
        let before = session.world.missiles().len();
        let press = Controls {
            missile: true,
            ..Controls::default()
        };
        session.update(&press, 1.0 / 60.0, &mut silent());
        assert_eq!(session.world.missiles().len(), before);
        let challenge = session.challenge.as_ref().expect("bomber");
        assert_eq!(challenge.bombs.len(), 1);
        assert_eq!(challenge.bombs_left, crate::challenge::BOMB_LOAD - 1);
    }
}
