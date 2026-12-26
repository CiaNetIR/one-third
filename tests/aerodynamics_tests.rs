//! Behaviour of the aerodynamic model and the flight control laws.

use aircraft_systems::{Powerplant, Turbofan, TurbofanSpec};
use flight_model::{
    AeroContext, AerodynamicsModel, Airframe, ControlInputs, FIXED_TIMESTEP, FighterAerodynamics,
    FlightControlSystem, FlightModel, FlightState, ForceAccumulator, RigidBodyModel,
    STANDARD_GRAVITY, attitude,
};
use glam::DVec3;

const JET: Airframe = Airframe::MULTIROLE;
const FUEL: f64 = 4_000.0;

struct Flight {
    body: RigidBodyModel,
    engine: Turbofan,
    load_factor: f64,
}

impl Flight {
    fn new(altitude: f64, speed: f64) -> Self {
        let state = FlightState {
            position: DVec3::Z * -altitude,
            velocity: DVec3::X * speed,
            ..FlightState::default()
        };
        Self {
            body: RigidBodyModel::new(state, JET.mass_properties(FUEL).unwrap()).unwrap(),
            engine: Turbofan::running(TurbofanSpec::MULTIROLE, 0.8),
            load_factor: 1.0,
        }
    }

    fn fly(&mut self, stick: ControlInputs, seconds: f64) {
        let aero = FighterAerodynamics::new(JET);
        let fcs = FlightControlSystem::new(JET);
        for _ in 0..(seconds / FIXED_TIMESTEP) as usize {
            let state = *self.body.state();
            let air = state.air_data(DVec3::ZERO);
            let mass = self.body.mass_properties().mass();
            self.engine
                .update(stick.throttle, &air, true, FIXED_TIMESTEP)
                .unwrap();
            let surfaces = fcs.surfaces(&stick, &state, &air, mass, 1.0);
            let wrench = aero.loads(&AeroContext {
                state: &state,
                air: &air,
                controls: &surfaces,
                height: f64::INFINITY,
            });
            self.load_factor = -wrench.force.z / (mass * STANDARD_GRAVITY);
            let mut loads = ForceAccumulator::new();
            loads.add_wrench(wrench);
            loads.add_force(DVec3::X * self.engine.state().thrust);
            self.body.step(&loads, FIXED_TIMESTEP).unwrap();
        }
    }
}

fn stick(pitch: f64, roll: f64, throttle: f64) -> ControlInputs {
    ControlInputs {
        pitch,
        roll,
        throttle,
        ..ControlInputs::default()
    }
}

#[test]
fn lift_grows_linearly_and_drops_after_the_stall() {
    let cl = |degrees: f64| JET.lift_coefficient(degrees.to_radians(), 0.4);
    let low = cl(6.0) - cl(4.0);
    let mid = cl(12.0) - cl(10.0);
    assert!((low - mid).abs() < 0.01, "linear range");
    let peak = (0..60).map(|d| cl(f64::from(d))).fold(0.0, f64::max);
    assert!((1.6..1.95).contains(&peak), "CLmax {peak}");
    // TP-1538 shows a broad maximum near 35° and a slow decline after it.
    assert!(cl(45.0) < 0.95 * peak && cl(60.0) < 0.75 * peak);
    assert!(cl(-10.0) < 0.0);
}

#[test]
fn drag_has_parasitic_induced_wave_and_separation_parts() {
    let cd = |degrees: f64, mach: f64| JET.drag_coefficient(degrees.to_radians(), mach);
    assert!((cd(0.0, 0.5) - 0.021 - JET.drag_increment).abs() < 0.001);
    assert!(cd(12.0, 0.5) > 3.0 * cd(0.0, 0.5));
    assert!(cd(0.0, 1.1) > 1.8 * cd(0.0, 0.7), "wave drag");
    assert!(
        cd(0.0, 2.2) < cd(0.0, 1.15),
        "wave drag eases when supersonic"
    );
    assert!(cd(40.0, 0.4) > 0.5, "separated flow");
}

#[test]
fn control_moments_scale_with_dynamic_pressure() {
    let aero = FighterAerodynamics::new(JET);
    let controls = stick(1.0, 1.0, 0.0);
    let moment = |speed: f64| {
        let state = FlightState {
            velocity: DVec3::X * speed,
            ..FlightState::default()
        };
        let air = state.air_data(DVec3::ZERO);
        aero.loads(&AeroContext {
            state: &state,
            air: &air,
            controls: &controls,
            height: f64::INFINITY,
        })
        .moment
    };
    let (slow, fast) = (moment(100.0), moment(200.0));
    assert!(slow.x > 0.0 && slow.y > 0.0);
    assert!((fast.x / slow.x - 4.0).abs() < 1e-6);
    assert!((fast.y / slow.y - 4.0).abs() < 1e-6);
}

#[test]
fn sideslip_is_weathercock_stable_and_rates_are_damped() {
    let aero = FighterAerodynamics::new(JET);
    let state = FlightState {
        velocity: DVec3::new(200.0, 20.0, 0.0),
        angular_velocity: DVec3::new(1.0, 0.5, 0.0),
        ..FlightState::default()
    };
    let air = state.air_data(DVec3::ZERO);
    let wrench = aero.loads(&AeroContext {
        state: &state,
        air: &air,
        controls: &ControlInputs::default(),
        height: f64::INFINITY,
    });
    assert!(wrench.moment.z > 0.0, "the nose swings into the wind");
    assert!(wrench.moment.x < 0.0, "roll is damped");
    assert!(wrench.moment.y < 0.0, "pitch is damped");
    assert!(wrench.force.y < 0.0, "side force opposes the slip");
}

#[test]
fn hands_off_flight_stays_level() {
    let mut flight = Flight::new(3_000.0, 230.0);
    flight.fly(stick(0.0, 0.0, 0.62), 20.0);
    let state = flight.body.state();
    let (_, pitch, roll) = attitude::to_heading_pitch_roll(state.attitude);
    assert!(roll.abs() < 0.01, "roll {roll}");
    assert!(pitch.abs() < 0.12, "pitch {pitch}");
    assert!((flight.load_factor - 1.0).abs() < 0.1);
    assert!(
        (state.altitude() - 3_000.0).abs() < 400.0,
        "{}",
        state.altitude()
    );
}

#[test]
fn full_stick_pulls_nine_g_at_speed_and_much_less_when_slow() {
    let mut fast = Flight::new(1_500.0, 300.0);
    fast.fly(stick(1.0, 0.0, 1.0), 1.2);
    assert!(
        (7.5..9.8).contains(&fast.load_factor),
        "{} g",
        fast.load_factor
    );
    let mut slow = Flight::new(1_500.0, 95.0);
    slow.fly(stick(1.0, 0.0, 0.3), 1.2);
    assert!(slow.load_factor < 3.2, "{} g", slow.load_factor);
}

#[test]
fn roll_command_reaches_a_fighter_like_rate_and_stops() {
    let mut flight = Flight::new(3_000.0, 260.0);
    flight.fly(stick(0.0, 1.0, 0.8), 0.8);
    let rate = flight.body.state().angular_velocity.x.to_degrees();
    assert!((130.0..260.0).contains(&rate), "{rate} deg/s");
    flight.fly(stick(0.0, 0.0, 0.8), 1.0);
    assert!(flight.body.state().angular_velocity.x.abs() < 0.05);
}

#[test]
fn afterburner_accelerates_through_the_sound_barrier() {
    let mut flight = Flight::new(9_000.0, 260.0);
    flight.fly(stick(0.0, 0.0, 1.0), 60.0);
    let mach = flight.body.state().air_data(DVec3::ZERO).mach;
    assert!((1.2..2.3).contains(&mach), "Mach {mach}");
}

#[test]
fn hard_turns_bleed_energy() {
    let mut flight = Flight::new(4_000.0, 260.0);
    flight.fly(stick(0.0, 1.0, 0.8), 0.45);
    let energy = |state: &FlightState| {
        0.5 * state.velocity.length_squared() + STANDARD_GRAVITY * state.altitude()
    };
    let before = energy(flight.body.state());
    flight.fly(stick(1.0, 0.0, 0.8), 6.0);
    assert!(energy(flight.body.state()) < 0.9 * before);
}
