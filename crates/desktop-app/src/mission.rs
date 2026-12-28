//! What the player chooses to fly, from where and against whom.

use simulation::iran::{AIRPORTS, Airport, ISLAND};
use simulation::{Craft, FLEET, World};

/// Kind of flight. Enemies exist in [`Mode::Combat`] only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Combat,
    Open,
    Airliner,
    Space,
    /// Air race through glowing checkpoint rings.
    Race,
    /// Takeoff and precision landing challenge.
    Landing,
    /// High-altitude bombing run.
    Bomber,
    /// Hypersonic flight and exit from the atmosphere.
    Hypersonic,
}

impl Mode {
    const ALL: [Self; 8] = [
        Self::Combat,
        Self::Open,
        Self::Race,
        Self::Landing,
        Self::Bomber,
        Self::Hypersonic,
        Self::Airliner,
        Self::Space,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Combat => "مود جنگی",
            Self::Open => "جهان باز / پرواز آزاد",
            Self::Airliner => "پرواز مسافربری",
            Self::Space => "مأموریت فضایی",
            Self::Race => "مسابقهٔ هوایی",
            Self::Landing => "تیک‌آف و فرود",
            Self::Bomber => "مأموریت بمب‌افکن",
            Self::Hypersonic => "آزمایش هایپرسونیک و فضا",
        }
    }

    /// One line that explains the mode in the menu.
    pub(crate) fn note(self) -> &'static str {
        match self {
            Self::Combat => "نبرد هوایی با جنگنده در برابر موج‌های دشمن",
            Self::Open => "گشت‌وگذار آرام در آسمان ایران، بدون هیچ دشمنی",
            Self::Airliner => "پرواز آرام با هواپیمای مسافربری میان فرودگاه‌های ایران",
            Self::Space => "از باند فرودگاه تا مدار زمین و ایستگاه فضایی",
            Self::Race => "عبور از حلقه‌های نورانی در مسیر دیدنی، با زمان‌سنج و بهترین زمان",
            Self::Landing => "برخاستن از باند، دور زدن و فرود دقیق با امتیاز سرعت عمودی",
            Self::Bomber => "پرواز بلند و رها کردن بمب روی هدف‌های زمینی با بمب‌افکن",
            Self::Hypersonic => "پرواز هایپرسونیک واقعی تا ماخ ۱۰ و خروج از جو تا مرز فضا",
        }
    }

    /// Whether the mode lets the player pick any aircraft of the hangar.
    pub(crate) fn chooses_aircraft(self) -> bool {
        !matches!(self, Self::Airliner | Self::Space)
    }

    /// Whether the mode is one of the new challenges.
    pub(crate) fn is_challenge(self) -> bool {
        matches!(
            self,
            Self::Race | Self::Landing | Self::Bomber | Self::Hypersonic
        )
    }
}

/// Name of an aircraft type.
pub(crate) fn craft_name(craft: Craft) -> &'static str {
    match craft {
        Craft::Fighter => "جنگنده",
        Craft::Airliner => "هواپیمای مسافربری",
        Craft::Spacecraft => "فضاپیما",
    }
}

/// Name of the aircraft chosen in the menu.
pub(crate) fn aircraft_label(mission: &Mission) -> String {
    match mission.mode {
        Mode::Airliner => craft_name(Craft::Airliner).to_owned(),
        Mode::Space => craft_name(Craft::Spacecraft).to_owned(),
        _ => match (mission.fleet(), mission.craft) {
            (Some(index), _) => simulation::fleet::aircraft(index).persian.to_owned(),
            (None, Craft::Fighter) => "جنگنده (مدل فعلی)".to_owned(),
            (None, craft) => craft_name(craft).to_owned(),
        },
    }
}

/// Choices of the main menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Mission {
    pub(crate) mode: Mode,
    /// Aircraft of the open world; the other modes fix it.
    pub(crate) craft: Craft,
    /// Index into the airports, with the island last.
    pub(crate) airport: usize,
    /// Starts in the air, or in orbit.
    pub(crate) airborne: bool,
    /// Aircraft of the hangar, if one was chosen.
    pub(crate) fleet: Option<usize>,
}

impl Default for Mission {
    fn default() -> Self {
        Self {
            mode: Mode::Combat,
            craft: Craft::Fighter,
            airport: 0,
            airborne: false,
            fleet: None,
        }
    }
}

fn step<T: PartialEq + Copy>(all: &[T], now: T, by: i32) -> T {
    let index = all.iter().position(|v| *v == now).unwrap_or(0) as i32;
    all[(index + by).rem_euclid(all.len() as i32) as usize]
}

impl Mission {
    pub(crate) fn next_mode(&mut self, by: i32) {
        self.mode = step(&Mode::ALL, self.mode, by);
    }

    /// Steps through the hangar: the 34 aircraft, then the airliner and the spacecraft.
    pub(crate) fn next_craft(&mut self, by: i32) {
        let count = (FLEET.len() + 2) as i32;
        let now = match (self.fleet, self.craft) {
            (Some(index), _) => index as i32,
            (None, Craft::Airliner) => FLEET.len() as i32,
            (None, Craft::Spacecraft) => FLEET.len() as i32 + 1,
            (None, Craft::Fighter) => 4,
        };
        let next = (now + by).rem_euclid(count) as usize;
        if next < FLEET.len() {
            self.fleet = Some(next);
            self.craft = Craft::Fighter;
        } else {
            self.fleet = None;
            self.craft = if next == FLEET.len() {
                Craft::Airliner
            } else {
                Craft::Spacecraft
            };
        }
    }

    /// Chooses a hangar aircraft.
    pub(crate) fn choose_aircraft(&mut self, index: usize) {
        self.fleet = Some(index % FLEET.len());
        self.craft = Craft::Fighter;
    }

    /// Hangar aircraft in use, if the mode flies one.
    pub(crate) fn fleet(&self) -> Option<usize> {
        match self.mode {
            Mode::Airliner | Mode::Space => None,
            Mode::Bomber => Some(
                self.fleet
                    .filter(|i| {
                        FLEET
                            .get(*i)
                            .is_some_and(|a| a.role == simulation::Role::Bomber)
                    })
                    .unwrap_or(9),
            ),
            Mode::Hypersonic => Some(self.fleet.unwrap_or(simulation::fleet::X99)),
            _ => self.fleet,
        }
    }

    pub(crate) fn next_airport(&mut self, by: i32) {
        let count = AIRPORTS.len() as i32 + 1;
        self.airport = (self.airport as i32 + by).rem_euclid(count) as usize;
    }

    pub(crate) fn craft(&self) -> Craft {
        match self.mode {
            Mode::Airliner => Craft::Airliner,
            Mode::Space => Craft::Spacecraft,
            Mode::Open => self.craft,
            _ => Craft::Fighter,
        }
    }

    pub(crate) fn airport(&self) -> &'static Airport {
        AIRPORTS.get(self.airport).unwrap_or(&ISLAND)
    }

    /// Whether this mission actually spawns in the air.
    pub(crate) fn starts_airborne(&self) -> bool {
        self.airborne || matches!(self.mode, Mode::Race | Mode::Hypersonic)
    }

    /// Where the flight begins, in words.
    pub(crate) fn origin(&self) -> &'static str {
        match (self.starts_airborne(), self.mode) {
            (false, _) => "باند فرودگاه",
            (true, Mode::Space) => "مدار زمین",
            (true, _) => "در آسمان",
        }
    }

    /// The choices for a packet of a network game.
    pub(crate) fn to_bytes(self) -> [u8; 4] {
        let place = |found: Option<usize>| found.unwrap_or(0) as u8;
        // Hangar aircraft always fly the Fighter base; when set, the lower 7 bits
        // carry the fleet index without colliding with the Craft bits.
        let craft = match self.fleet {
            Some(index) => 0x80 | (index as u8 & 0x7f),
            None => place(Craft::ALL.iter().position(|craft| *craft == self.craft)),
        };
        [
            place(Mode::ALL.iter().position(|mode| *mode == self.mode)),
            craft,
            self.airport as u8,
            u8::from(self.airborne),
        ]
    }

    /// Reads the choices, unless one of them does not exist here.
    pub(crate) fn from_bytes([mode, craft, airport, airborne]: [u8; 4]) -> Option<Self> {
        let airport = usize::from(airport);
        let fleet = (craft & 0x80 != 0).then_some(usize::from(craft & 0x7f));
        if fleet.is_some_and(|index| index >= FLEET.len()) {
            return None;
        }
        let craft = if fleet.is_some() {
            Craft::Fighter
        } else {
            *Craft::ALL.get(usize::from(craft & 3))?
        };
        (airport <= AIRPORTS.len()).then_some(Self {
            mode: *Mode::ALL.get(usize::from(mode))?,
            craft,
            airport,
            airborne: airborne != 0,
            fleet,
        })
    }

    /// Whether the flight begins next to the space station.
    pub(crate) fn in_orbit(&self) -> bool {
        self.airborne && self.mode == Mode::Space
    }

    /// Builds the world of the flight.
    pub(crate) fn world(&self, seed: u32, difficulty: f64) -> World {
        let (craft, airport) = (self.craft(), self.airport());
        let mut world = match (self.mode, self.airborne) {
            (Mode::Combat, false) => World::scramble_from(airport, seed, difficulty),
            (Mode::Combat, true) => World::intercept(airport, seed, difficulty),
            (Mode::Space, true) => World::orbit(seed),
            (Mode::Hypersonic, _) => World::free_airborne(craft, airport, seed),
            (Mode::Race, _) => World::free_airborne(craft, airport, seed),
            (_, false) => World::free(craft, airport, seed),
            (_, true) => World::free_airborne(craft, airport, seed),
        };
        if let Some(index) = self.fleet() {
            world.fit_aircraft(index);
        }
        world
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_combat_mode_has_enemies() {
        for mode in Mode::ALL {
            for airborne in [false, true] {
                let mission = Mission {
                    mode,
                    airborne,
                    ..Mission::default()
                };
                let world = mission.world(3, 0.5);
                assert_eq!(world.is_peaceful(), mode != Mode::Combat, "{mode:?}");
            }
        }
    }

    #[test]
    fn choices_wrap_around() {
        let mut mission = Mission::default();
        mission.next_mode(-1);
        assert_eq!(
            (mission.mode, mission.craft()),
            (Mode::Space, Craft::Spacecraft)
        );
        for _ in 0..AIRPORTS.len() {
            mission.next_airport(1);
        }
        assert_eq!(mission.airport(), &ISLAND);
        mission.next_airport(1);
        assert_eq!(mission.airport(), &AIRPORTS[0]);
    }

    #[test]
    fn network_bytes_round_trip_every_fleet_aircraft() {
        for index in 0..FLEET.len() {
            let mission = Mission {
                mode: Mode::Open,
                craft: Craft::Fighter,
                airport: index % AIRPORTS.len(),
                airborne: index % 2 == 1,
                fleet: Some(index),
            };
            assert_eq!(
                Mission::from_bytes(mission.to_bytes()),
                Some(mission),
                "{index}"
            );
        }
        for craft in Craft::ALL {
            let mission = Mission {
                mode: Mode::Open,
                craft,
                fleet: None,
                ..Mission::default()
            };
            assert_eq!(
                Mission::from_bytes(mission.to_bytes()),
                Some(mission),
                "{craft:?}"
            );
        }
    }

    #[test]
    fn race_and_hypersonic_start_airborne() {
        for mode in [Mode::Race, Mode::Hypersonic] {
            let mission = Mission {
                mode,
                airborne: false,
                ..Mission::default()
            };
            assert!(mission.starts_airborne(), "{mode:?}");
            assert_eq!(mission.origin(), "در آسمان");
        }
    }
}
