//! Interface state: what the HUD, displays and menus show.
//!
//! This crate converts simulation state into display values and owns the menu
//! state machine. Drawing is left to a [`HudRenderer`], which Phase 6 adds.

use std::fmt;

use aircraft_systems::{Alert, RadarContact, SystemsSnapshot};
use combat::WeaponKind;
use flight_model::{AirData, EntityId, FlightState, STANDARD_GRAVITY, attitude};
use glam::{DVec2, DVec3};

const MPS_TO_KNOTS: f64 = 3_600.0 / 1_852.0;
const METRES_TO_FEET: f64 = 1.0 / 0.304_8;

/// Errors raised by the interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiError {
    /// The command is not allowed on the current screen.
    InvalidTransition {
        /// Screen that was active.
        from: Screen,
        /// Command that was refused.
        command: UiCommand,
    },
    /// The HUD could not be drawn.
    Draw(String),
}

impl fmt::Display for UiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTransition { from, command } => {
                write!(f, "{command:?} is not allowed from {from:?}")
            }
            Self::Draw(reason) => write!(f, "HUD draw failed: {reason}"),
        }
    }
}

impl std::error::Error for UiError {}

/// Flight values in the units pilots read.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HudTelemetry {
    /// True airspeed in knots.
    pub airspeed_knots: f64,
    /// Mach number.
    pub mach: f64,
    /// Altitude in feet.
    pub altitude_feet: f64,
    /// Vertical speed in feet per minute; positive when climbing.
    pub vertical_speed_fpm: f64,
    /// Heading in degrees, in `[0, 360)`.
    pub heading_degrees: f64,
    /// Pitch in degrees.
    pub pitch_degrees: f64,
    /// Roll in degrees.
    pub roll_degrees: f64,
    /// Angle of attack in degrees.
    pub angle_of_attack_degrees: f64,
    /// Normal load factor in g; 1.0 in level flight.
    pub load_factor: f64,
    /// Fuel remaining as a fraction of capacity.
    pub fuel_fraction: f64,
}

impl HudTelemetry {
    /// Builds telemetry from simulation output.
    ///
    /// `specific_force_body` is the non-gravitational force per unit mass in
    /// the body frame, in m/s². It is what an accelerometer measures.
    pub fn new(
        state: &FlightState,
        air: &AirData,
        systems: &SystemsSnapshot,
        specific_force_body: DVec3,
    ) -> Self {
        let (heading, pitch, roll) = attitude::to_heading_pitch_roll(state.attitude);
        let fuel_fraction = if systems.fuel_capacity > 0.0 {
            (systems.fuel_remaining / systems.fuel_capacity).clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self {
            airspeed_knots: air.true_airspeed * MPS_TO_KNOTS,
            mach: air.mach,
            altitude_feet: state.altitude() * METRES_TO_FEET,
            vertical_speed_fpm: -state.velocity.z * METRES_TO_FEET * 60.0,
            heading_degrees: heading.to_degrees(),
            pitch_degrees: pitch.to_degrees(),
            roll_degrees: roll.to_degrees(),
            angle_of_attack_degrees: air.angle_of_attack.to_degrees(),
            load_factor: -specific_force_body.z / STANDARD_GRAVITY,
            fuel_fraction,
        }
    }
}

/// Page shown on a multi-function display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MfdPage {
    /// Radar B-scope.
    #[default]
    Radar,
    /// Weapons and stations.
    Stores,
    /// Engine and fuel.
    Engine,
    /// Moving map.
    Map,
}

/// A contact placed on the radar scope.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadarBlip {
    /// Entity behind the blip.
    pub id: EntityId,
    /// Scope position: `x` is azimuth in `-1..=1`, `y` is range in `0..=1`.
    pub position: DVec2,
    /// Whether this is the locked target.
    pub locked: bool,
}

/// B-scope settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadarDisplay {
    /// Range at the top of the scope, in metres.
    pub max_range: f64,
    /// Azimuth at the edge of the scope, in radians.
    pub max_azimuth: f64,
}

impl RadarDisplay {
    /// Places contacts on the scope and drops the ones outside it.
    pub fn blips(&self, contacts: &[RadarContact], locked: Option<EntityId>) -> Vec<RadarBlip> {
        contacts
            .iter()
            .filter(|c| c.range <= self.max_range && c.azimuth.abs() <= self.max_azimuth)
            .map(|c| RadarBlip {
                id: c.id,
                position: DVec2::new(c.azimuth / self.max_azimuth, c.range / self.max_range),
                locked: locked == Some(c.id),
            })
            .collect()
    }
}

/// Everything a HUD needs for one frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HudFrame {
    /// Flight values.
    pub telemetry: HudTelemetry,
    /// Selected weapon and rounds remaining.
    pub weapon: Option<(WeaponKind, u32)>,
    /// Active alerts, most urgent first.
    pub alerts: Vec<Alert>,
    /// Active display page.
    pub page: MfdPage,
    /// Radar scope contents.
    pub blips: Vec<RadarBlip>,
}

/// Draws the HUD.
pub trait HudRenderer {
    /// Draws one HUD frame into a viewport given in physical pixels.
    fn draw(&mut self, frame: &HudFrame, width: u32, height: u32) -> Result<(), UiError>;
}

/// Top-level screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Screen {
    /// Assets are loading.
    #[default]
    Loading,
    /// Main menu.
    MainMenu,
    /// Flying.
    InFlight,
    /// Flight is paused.
    Paused,
    /// Mission results.
    Debrief,
}

/// Requests from input devices or the simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiCommand {
    /// Loading finished.
    LoadingComplete,
    /// Start a mission.
    StartMission,
    /// Pause or resume.
    TogglePause,
    /// The mission ended.
    EndMission,
    /// Go back to the main menu.
    ReturnToMenu,
}

/// Owns the current screen and decides which commands are legal.
pub trait UiController {
    /// Active screen.
    fn screen(&self) -> Screen;

    /// Applies a command. On error the screen does not change.
    fn handle(&mut self, command: UiCommand) -> Result<Screen, UiError>;

    /// Whether the simulation should advance on this screen.
    fn simulation_running(&self) -> bool {
        self.screen() == Screen::InFlight
    }
}

/// Standard screen flow of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScreenFlow {
    screen: Screen,
}

impl UiController for ScreenFlow {
    fn screen(&self) -> Screen {
        self.screen
    }

    fn handle(&mut self, command: UiCommand) -> Result<Screen, UiError> {
        self.screen = match (self.screen, command) {
            (Screen::Loading, UiCommand::LoadingComplete) => Screen::MainMenu,
            (Screen::MainMenu | Screen::Debrief, UiCommand::StartMission) => Screen::InFlight,
            (Screen::InFlight, UiCommand::TogglePause) => Screen::Paused,
            (Screen::Paused, UiCommand::TogglePause) => Screen::InFlight,
            (Screen::InFlight, UiCommand::EndMission) => Screen::Debrief,
            (Screen::Paused | Screen::Debrief, UiCommand::ReturnToMenu) => Screen::MainMenu,
            (from, command) => return Err(UiError::InvalidTransition { from, command }),
        };
        Ok(self.screen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telemetry_uses_pilot_units() {
        let state = FlightState {
            position: DVec3::Z * -304.8,
            velocity: DVec3::new(100.0, 0.0, -5.08),
            ..FlightState::default()
        };
        let air = state.air_data(DVec3::ZERO);
        let systems = SystemsSnapshot {
            fuel_remaining: 50.0,
            fuel_capacity: 200.0,
            ..SystemsSnapshot::default()
        };
        let level = DVec3::Z * -STANDARD_GRAVITY;
        let hud = HudTelemetry::new(&state, &air, &systems, level);
        assert!((hud.altitude_feet - 1_000.0).abs() < 1e-9);
        assert!((hud.vertical_speed_fpm - 1_000.0).abs() < 1e-9);
        assert!((hud.airspeed_knots - 194.63).abs() < 0.01);
        assert_eq!(hud.load_factor, 1.0);
        assert_eq!(hud.fuel_fraction, 0.25);
    }

    #[test]
    fn scope_drops_contacts_outside_its_limits() {
        let contact = |id, range, azimuth| RadarContact {
            id: EntityId(id),
            range,
            azimuth,
            elevation: 0.0,
            closure: 0.0,
        };
        let display = RadarDisplay {
            max_range: 40_000.0,
            max_azimuth: 1.0,
        };
        let contacts = [
            contact(1, 20_000.0, -0.5),
            contact(2, 50_000.0, 0.0),
            contact(3, 10_000.0, 1.2),
        ];
        let blips = display.blips(&contacts, Some(EntityId(1)));
        assert_eq!(blips.len(), 1);
        assert_eq!(blips[0].position, DVec2::new(-0.5, 0.5));
        assert!(blips[0].locked);
    }

    #[test]
    fn illegal_commands_do_not_change_the_screen() {
        let mut flow = ScreenFlow::default();
        assert!(flow.handle(UiCommand::StartMission).is_err());
        assert_eq!(flow.screen(), Screen::Loading);
        flow.handle(UiCommand::LoadingComplete).unwrap();
        flow.handle(UiCommand::StartMission).unwrap();
        assert!(flow.simulation_running());
        flow.handle(UiCommand::TogglePause).unwrap();
        assert!(!flow.simulation_running());
    }
}
