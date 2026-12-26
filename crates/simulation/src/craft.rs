//! Aircraft types that the player can fly.

use aircraft_systems::TurbofanSpec;
use flight_model::{Airframe, Strut};
use glam::DVec3;

use crate::Loadout;

/// Aircraft type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Craft {
    /// Stealth multirole fighter with weapons.
    #[default]
    Fighter,
    /// Twin-engine passenger jet.
    Airliner,
    /// Reusable winged spacecraft that takes off from a runway.
    Spacecraft,
}

const fn strut(contact: DVec3, stiffness: f64, damping: f64, main: bool) -> Strut {
    Strut {
        contact,
        stiffness,
        damping,
        stroke: 0.45,
        steers: !main,
        brakes: main,
    }
}

impl Craft {
    /// Every type, in the order of the menu.
    pub const ALL: [Self; 3] = [Self::Fighter, Self::Airliner, Self::Spacecraft];

    /// Aerodynamic data and limits.
    pub fn airframe(self) -> Airframe {
        match self {
            Self::Fighter => Airframe::MULTIROLE,
            Self::Airliner => Airframe {
                empty_mass: 45_000.0,
                inertia: DVec3::new(1.15e6, 2.9e6, 3.9e6),
                wing_area: 122.6,
                span: 34.0,
                chord: 4.2,
                balance: 0.02,
                drag_increment: 0.001,
                wave_drag: 0.075,
                airbrake_drag: 0.06,
                gear_drag: 0.022,
                flap_lift: 0.95,
                engine_momentum: 2_400.0,
                max_load_factor: 2.4,
                max_angle_of_attack: 0.27,
                max_roll_rate: 0.55,
            },
            Self::Spacecraft => Airframe {
                empty_mass: 22_000.0,
                inertia: DVec3::new(130_000.0, 420_000.0, 500_000.0),
                wing_area: 110.0,
                span: 15.0,
                chord: 9.0,
                balance: 0.0,
                drag_increment: 0.004,
                wave_drag: 0.030,
                airbrake_drag: 0.09,
                gear_drag: 0.022,
                flap_lift: 0.30,
                engine_momentum: 0.0,
                max_load_factor: 5.0,
                max_angle_of_attack: 0.42,
                max_roll_rate: 1.9,
            },
        }
    }

    /// Propulsion of all engines together.
    pub fn engine(self) -> TurbofanSpec {
        match self {
            Self::Fighter => TurbofanSpec::MULTIROLE,
            Self::Airliner => TurbofanSpec {
                dry_thrust: 240_000.0,
                afterburner_thrust: 240_000.0,
                dry_consumption: 1.0e-5,
                afterburner_consumption: 1.0e-5,
                spool_time: 1.8,
                rocket: false,
            },
            Self::Spacecraft => TurbofanSpec {
                dry_thrust: 380_000.0,
                afterburner_thrust: 1_050_000.0,
                // Far below that of a real rocket, for hours of flight.
                dry_consumption: 1.2e-5,
                afterburner_consumption: 1.2e-5,
                spool_time: 0.5,
                rocket: true,
            },
        }
    }

    /// Fuel capacity in kilograms.
    pub fn fuel_capacity(self) -> f64 {
        match self {
            Self::Fighter => 8_200.0,
            Self::Airliner => 12_000.0,
            Self::Spacecraft => 10_000.0,
        }
    }

    /// Weapons; only the fighter carries any.
    pub fn loadout(self) -> Loadout {
        match self {
            Self::Fighter => Loadout::PLAYER,
            _ => Loadout::NONE,
        }
    }

    /// Landing gear, or `None` for the default gear of a fighter.
    pub(crate) fn struts(self) -> Option<[Strut; 3]> {
        match self {
            Self::Fighter => None,
            Self::Airliner => {
                let main = |side| {
                    strut(
                        DVec3::new(-1.2, side * 3.8, 3.80),
                        900_000.0,
                        150_000.0,
                        true,
                    )
                };
                let nose = strut(DVec3::new(11.5, 0.0, 3.80), 250_000.0, 46_000.0, false);
                Some([nose, main(-1.0), main(1.0)])
            }
            Self::Spacecraft => {
                let main = |side| {
                    strut(
                        DVec3::new(-1.1, side * 2.3, 3.12),
                        540_000.0,
                        80_000.0,
                        true,
                    )
                };
                let nose = strut(DVec3::new(5.3, 0.0, 3.12), 220_000.0, 30_000.0, false);
                Some([nose, main(-1.0), main(1.0)])
            }
        }
    }

    /// Points of the hull that must not touch the ground, in the body frame.
    pub(crate) fn hull(self) -> [DVec3; 6] {
        let v = DVec3::new;
        match self {
            Self::Fighter => [
                v(0.0, 0.0, 1.0),
                v(9.0, 0.0, 0.2),
                v(-8.8, 0.0, 0.7),
                v(-3.0, 6.8, 0.1),
                v(-3.0, -6.8, 0.1),
                v(0.0, 0.0, 1.0),
            ],
            Self::Airliner => [
                v(16.0, 0.0, 0.6),
                v(-17.0, 0.0, -0.8),
                v(-4.0, 17.0, -0.6),
                v(-4.0, -17.0, -0.6),
                v(2.0, 5.75, 2.9),
                v(2.0, -5.75, 2.9),
            ],
            Self::Spacecraft => [
                v(0.0, 0.0, 1.3),
                v(9.0, 0.0, 0.8),
                v(-8.2, 0.0, 0.6),
                v(-4.0, 7.5, 0.7),
                v(-4.0, -7.5, 0.7),
                v(0.0, 0.0, 1.3),
            ],
        }
    }

    /// Height of the centre of mass at which the belly touches the ground.
    pub(crate) fn belly(self) -> f64 {
        match self {
            Self::Fighter => 1.5,
            Self::Airliner => 3.0,
            Self::Spacecraft => 1.7,
        }
    }

    /// Whether thrusters steer the craft where the air is too thin.
    pub fn has_thrusters(self) -> bool {
        self == Self::Spacecraft
    }
}
