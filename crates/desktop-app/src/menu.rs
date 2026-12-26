//! Main menu, pause menu and debriefing.

use glam::{Vec2, vec2};

use crate::commands::Menu;
use crate::overlay::{AMBER, Align, BLUE, Canvas, Color, Margins, WHITE};

/// What the menu is shown for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Main,
    Pause,
    Over { score: u32, kills: u32 },
}

/// What the player chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice {
    Runway,
    Air,
    Resume,
    Difficulty,
    Resolution,
    ToMain,
    Quit,
}

/// Open menu with its selection.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Screen {
    pub(crate) page: Page,
    selected: usize,
    touch: Option<Margins>,
}

/// Adjustable settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Settings {
    pub(crate) difficulty: usize,
    pub(crate) scale: f32,
}

const LEVELS: [&str; 3] = ["ROOKIE", "VETERAN", "ACE"];

impl Settings {
    /// Difficulty for the simulation, `0..=1`.
    pub(crate) fn difficulty(&self) -> f64 {
        [0.15, 0.5, 0.95][self.difficulty % 3]
    }

    pub(crate) fn next_difficulty(&mut self) {
        self.difficulty = (self.difficulty + 1) % LEVELS.len();
    }

    pub(crate) fn next_scale(&mut self) {
        self.scale = if self.scale > 0.9 {
            0.75
        } else if self.scale > 0.6 {
            0.5
        } else {
            1.0
        };
    }
}

const CONTROLS: [(&str, &str); 14] = [
    ("PITCH / ROLL", "W S / A D  OR MOUSE"),
    ("RUDDER", "Q E"),
    ("THROTTLE", "SHIFT / CTRL"),
    ("GUN", "SPACE / LEFT BUTTON"),
    ("MISSILE", "M / RIGHT BUTTON"),
    ("FLARES", "X"),
    ("NEXT TARGET", "T"),
    ("WEAPON", "TAB"),
    ("GEAR / FLAPS", "G / F"),
    ("WHEEL / AIR BRAKE", "B / H"),
    ("CAMERA / LOOK", "V / HOLD C"),
    ("MOUSE FLIGHT", "N"),
    ("FULL SCREEN / STATS", "F11 / F3"),
    ("MENU", "ESC"),
];

const TOUCH_CONTROLS: [(&str, &str); 8] = [
    ("LEFT THUMB", "STICK - PULL DOWN TO CLIMB"),
    ("RIGHT LEVER", "THROTTLE - TOP IS AFTERBURNER"),
    ("< >", "RUDDER AND STEERING"),
    ("TGT", "NEXT TARGET"),
    ("WPN", "INFRARED OR RADAR MISSILE"),
    ("BRAKE", "WHEELS AND AIR BRAKE"),
    ("VIEW", "COCKPIT AND OTHER CAMERAS"),
    ("DRAG THE SKY", "LOOK AROUND"),
];

/// Menus are larger on a small touch screen.
const TOUCH_ZOOM: f32 = 1.3;

impl Screen {
    pub(crate) fn new(page: Page) -> Self {
        Self {
            page,
            selected: 0,
            touch: None,
        }
    }

    /// Larger, clear of the notch, and with the touch controls explained.
    pub(crate) fn with_touch(self, margins: Margins) -> Self {
        Self {
            touch: Some(margins),
            ..self
        }
    }

    /// Pixels per menu unit and left edge in units for a picture height.
    fn scale(&self, height: f32) -> (f32, f32) {
        self.touch.map_or((height / 1_080.0, 110.0), |margins| {
            let s = height / 1_080.0 * TOUCH_ZOOM;
            (s, 70.0 + margins.left * height / s)
        })
    }

    /// Centre of the first item in pixels.
    #[cfg(test)]
    pub(crate) fn first_item(&self, height: f32) -> Vec2 {
        let (low, size) = self.place(0, height);
        (low + size * 0.5) * self.scale(height).0
    }

    fn items(&self, settings: &Settings) -> Vec<(String, Choice)> {
        let missions = [
            ("TAKEOFF & SCRAMBLE".to_owned(), Choice::Runway),
            ("INSTANT AIR COMBAT".to_owned(), Choice::Air),
        ];
        let options = [
            (
                format!("DIFFICULTY: {}", LEVELS[settings.difficulty % 3]),
                Choice::Difficulty,
            ),
            (
                format!("3D RESOLUTION: {:.0}%", settings.scale * 100.0),
                Choice::Resolution,
            ),
        ];
        let mut items = Vec::new();
        match self.page {
            Page::Main => {
                items.extend(missions);
                items.extend(options);
                if self.touch.is_none() {
                    items.push(("QUIT".to_owned(), Choice::Quit));
                }
            }
            Page::Pause => {
                items.push(("RESUME".to_owned(), Choice::Resume));
                items.extend(options);
                items.push(("MAIN MENU".to_owned(), Choice::ToMain));
            }
            Page::Over { .. } => {
                items.extend(missions);
                items.push(("MAIN MENU".to_owned(), Choice::ToMain));
            }
        }
        items
    }

    /// Top left corner and size of an item in menu units.
    fn place(&self, index: usize, height: f32) -> (Vec2, Vec2) {
        let top = if self.touch.is_some() { 330.0 } else { 420.0 };
        let left = self.scale(height).1;
        (
            vec2(left, top + 66.0 * index as f32),
            vec2(560.0, if self.touch.is_some() { 60.0 } else { 52.0 }),
        )
    }

    /// Handles input; `pointer` is the mouse position if it moved or clicked.
    pub(crate) fn update(
        &mut self,
        menu: Menu,
        pointer: Option<Vec2>,
        click: bool,
        height: f32,
        settings: &Settings,
    ) -> Option<Choice> {
        let items = self.items(settings);
        if menu.down {
            self.selected = (self.selected + 1) % items.len();
        }
        if menu.up {
            self.selected = (self.selected + items.len() - 1) % items.len();
        }
        let hovered = pointer.and_then(|p| {
            let p = p / self.scale(height).0;
            (0..items.len()).find(|i| {
                let (low, size) = self.place(*i, height);
                p.cmpge(low).all() && p.cmple(low + size).all()
            })
        });
        if let Some(index) = hovered {
            self.selected = index;
        }
        if menu.back && self.page == Page::Pause {
            return Some(Choice::Resume);
        }
        let choice = items[self.selected].1;
        let side = menu.left || menu.right;
        let adjusts = matches!(choice, Choice::Difficulty | Choice::Resolution);
        let accepted = menu.accept || (click && hovered.is_some()) || (side && adjusts);
        accepted.then_some(choice)
    }

    pub(crate) fn draw(&self, canvas: &mut Canvas, size: (u32, u32), settings: &Settings) {
        let (width, height) = (size.0 as f32, size.1 as f32);
        let (s, left) = self.scale(height);
        // Titles stand higher on a touch screen, which shows fewer lines.
        let raise = if self.touch.is_some() { 100.0 } else { 0.0 };
        let faint: Color = [0.8, 0.88, 1.0, 0.72];
        canvas.bar(Vec2::ZERO, vec2(width, height), [0.0, 0.01, 0.03, 0.28]);
        canvas.bar(
            Vec2::ZERO,
            vec2((left + 610.0) * s, height),
            [0.0, 0.012, 0.03, 0.45],
        );
        let at = |x: f32, y: f32| vec2(left + x, y - raise) * s;
        let (title, note) = match self.page {
            Page::Main => (
                "AIR DOMINION".to_owned(),
                "COASTAL AIR SUPERIORITY".to_owned(),
            ),
            Page::Pause => ("PAUSED".to_owned(), "MISSION ON HOLD".to_owned()),
            Page::Over { score, kills } => (
                "MISSION OVER".to_owned(),
                format!("SCORE {score}   KILLS {kills}"),
            ),
        };
        canvas.weight = 0.15;
        canvas.text(at(0.0, 200.0), 60.0 * s, Align::Left, WHITE, &title);
        canvas.weight = 0.13;
        canvas.bar(at(0.0, 288.0), at(140.0, 293.0), AMBER);
        canvas.text(at(0.0, 316.0), 19.0 * s, Align::Left, faint, &note);
        for (index, (text, _)) in self.items(settings).iter().enumerate() {
            let (low, extent) = self.place(index, height);
            let active = index == self.selected;
            if active {
                canvas.bar(low * s, (low + extent) * s, [1.0, 0.66, 0.2, 0.16]);
                canvas.bar(low * s, (low + vec2(5.0, extent.y)) * s, AMBER);
            }
            let color = if active { AMBER } else { WHITE };
            let place = (low + vec2(24.0, 16.0)) * s;
            canvas.text(place, 21.0 * s, Align::Left, color, text);
        }
        let (rows, right, top) = self.touch.map_or(
            (&CONTROLS[..], width - 110.0 * s, height - 480.0 * s),
            |margins| {
                let right = width - (margins.right * height + 60.0 * s);
                (&TOUCH_CONTROLS[..], right, height - 420.0 * s)
            },
        );
        let split = if self.touch.is_some() { 420.0 } else { 330.0 };
        canvas.text(vec2(right, top), 17.0 * s, Align::Right, BLUE, "CONTROLS");
        for (row, (what, keys)) in rows.iter().enumerate() {
            let y = top + (38.0 + 27.0 * row as f32) * s;
            canvas.text(
                vec2(right - split * s, y),
                13.0 * s,
                Align::Right,
                faint,
                what,
            );
            canvas.text(vec2(right, y), 13.0 * s, Align::Right, WHITE, keys);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SETTINGS: Settings = Settings {
        difficulty: 1,
        scale: 1.0,
    };

    #[test]
    fn both_missions_start_from_the_main_menu() {
        let accept = Menu {
            accept: true,
            ..Menu::default()
        };
        let down = Menu {
            down: true,
            ..Menu::default()
        };
        let mut screen = Screen::new(Page::Main);
        let choice = screen.update(accept, None, false, 1_080.0, &SETTINGS);
        assert_eq!(choice, Some(Choice::Runway));
        assert_eq!(screen.update(down, None, false, 1_080.0, &SETTINGS), None);
        let choice = screen.update(accept, None, false, 1_080.0, &SETTINGS);
        assert_eq!(choice, Some(Choice::Air));
    }

    #[test]
    fn clicks_outside_the_items_do_nothing() {
        let mut screen = Screen::new(Page::Main);
        let mut click = |x, y| {
            let menu = Menu::default();
            screen.update(menu, Some(vec2(x, y)), true, 540.0, &SETTINGS)
        };
        assert_eq!(click(900.0, 100.0), None);
        assert_eq!(click(100.0, 255.0), Some(Choice::Air));
    }

    #[test]
    fn settings_cycle() {
        let mut settings = SETTINGS;
        settings.next_difficulty();
        assert_eq!(settings.difficulty(), 0.95);
        for _ in 0..3 {
            settings.next_scale();
        }
        assert_eq!(settings.scale, 1.0);
    }
}
