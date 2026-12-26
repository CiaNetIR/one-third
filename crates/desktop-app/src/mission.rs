//! What the player chooses to fly, from where and against whom.

use simulation::iran::{AIRPORTS, Airport, ISLAND};
use simulation::{Craft, World};

/// Kind of flight. Enemies exist in [`Mode::Combat`] only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Combat,
    Open,
    Airliner,
    Space,
}

impl Mode {
    const ALL: [Self; 4] = [Self::Combat, Self::Open, Self::Airliner, Self::Space];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Combat => "مود جنگی",
            Self::Open => "جهان باز / پرواز آزاد",
            Self::Airliner => "پرواز مسافربری",
            Self::Space => "مأموریت فضایی",
        }
    }

    /// One line that explains the mode in the menu.
    pub(crate) fn note(self) -> &'static str {
        match self {
            Self::Combat => "نبرد هوایی با جنگنده در برابر موج‌های دشمن",
            Self::Open => "گشت‌وگذار آرام در آسمان ایران، بدون هیچ دشمنی",
            Self::Airliner => "پرواز آرام با هواپیمای مسافربری میان فرودگاه‌های ایران",
            Self::Space => "از باند فرودگاه تا مدار زمین و ایستگاه فضایی",
        }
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
}

impl Default for Mission {
    fn default() -> Self {
        Self {
            mode: Mode::Combat,
            craft: Craft::Fighter,
            airport: 0,
            airborne: false,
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

    pub(crate) fn next_craft(&mut self, by: i32) {
        self.craft = step(&Craft::ALL, self.craft, by);
    }

    pub(crate) fn next_airport(&mut self, by: i32) {
        let count = AIRPORTS.len() as i32 + 1;
        self.airport = (self.airport as i32 + by).rem_euclid(count) as usize;
    }

    pub(crate) fn craft(&self) -> Craft {
        match self.mode {
            Mode::Combat => Craft::Fighter,
            Mode::Open => self.craft,
            Mode::Airliner => Craft::Airliner,
            Mode::Space => Craft::Spacecraft,
        }
    }

    pub(crate) fn airport(&self) -> &'static Airport {
        AIRPORTS.get(self.airport).unwrap_or(&ISLAND)
    }

    /// Where the flight begins, in words.
    pub(crate) fn origin(&self) -> &'static str {
        match (self.airborne, self.mode) {
            (false, _) => "باند فرودگاه",
            (true, Mode::Space) => "مدار زمین",
            (true, _) => "در آسمان",
        }
    }

    /// The choices for a packet of a network game.
    pub(crate) fn to_bytes(self) -> [u8; 4] {
        let place = |found: Option<usize>| found.unwrap_or(0) as u8;
        [
            place(Mode::ALL.iter().position(|mode| *mode == self.mode)),
            place(Craft::ALL.iter().position(|craft| *craft == self.craft)),
            self.airport as u8,
            u8::from(self.airborne),
        ]
    }

    /// Reads the choices, unless one of them does not exist here.
    pub(crate) fn from_bytes([mode, craft, airport, airborne]: [u8; 4]) -> Option<Self> {
        let airport = usize::from(airport);
        (airport <= AIRPORTS.len()).then_some(Self {
            mode: *Mode::ALL.get(usize::from(mode))?,
            craft: *Craft::ALL.get(usize::from(craft))?,
            airport,
            airborne: airborne != 0,
        })
    }

    /// Whether the flight begins next to the space station.
    pub(crate) fn in_orbit(&self) -> bool {
        self.airborne && self.mode == Mode::Space
    }

    /// Builds the world of the flight.
    pub(crate) fn world(&self, seed: u32, difficulty: f64) -> World {
        let (craft, airport) = (self.craft(), self.airport());
        match (self.mode, self.airborne) {
            (Mode::Combat, false) => World::scramble_from(airport, seed, difficulty),
            (Mode::Combat, true) => World::intercept(airport, seed, difficulty),
            (Mode::Space, true) => World::orbit(seed),
            (_, false) => World::free(craft, airport, seed),
            (_, true) => World::free_airborne(craft, airport, seed),
        }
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
}
