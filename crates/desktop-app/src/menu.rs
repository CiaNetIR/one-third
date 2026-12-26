//! Main menu, pause menu and debriefing.

use glam::{Vec2, vec2};

use crate::input::Menu;
use crate::overlay::{AMBER, Align, BLUE, Canvas, Color, WHITE};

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

impl Screen {
    pub(crate) fn new(page: Page) -> Self {
        Self { page, selected: 0 }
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
                items.push(("QUIT".to_owned(), Choice::Quit));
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

    /// Top left corner and size of an item in a 1080-line picture.
    fn place(index: usize) -> (Vec2, Vec2) {
        (vec2(110.0, 420.0 + 66.0 * index as f32), vec2(560.0, 52.0))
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
            let p = p * 1_080.0 / height;
            (0..items.len()).find(|i| {
                let (low, size) = Self::place(*i);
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
        let s = size.1 as f32 / 1_080.0;
        let (width, height) = (size.0 as f32, size.1 as f32);
        let faint: Color = [0.8, 0.88, 1.0, 0.72];
        canvas.bar(Vec2::ZERO, vec2(width, height), [0.0, 0.01, 0.03, 0.28]);
        canvas.bar(
            Vec2::ZERO,
            vec2(720.0 * s, height),
            [0.0, 0.012, 0.03, 0.45],
        );
        let at = |x: f32, y: f32| vec2(x, y) * s;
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
        canvas.text(at(110.0, 200.0), 60.0 * s, Align::Left, WHITE, &title);
        canvas.weight = 0.13;
        canvas.bar(at(110.0, 288.0), at(250.0, 293.0), AMBER);
        canvas.text(at(110.0, 316.0), 19.0 * s, Align::Left, faint, &note);
        for (index, (text, _)) in self.items(settings).iter().enumerate() {
            let (low, extent) = Self::place(index);
            let active = index == self.selected;
            if active {
                canvas.bar(low * s, (low + extent) * s, [1.0, 0.66, 0.2, 0.16]);
                canvas.bar(low * s, (low + vec2(5.0, extent.y)) * s, AMBER);
            }
            let color = if active { AMBER } else { WHITE };
            let place = (low + vec2(24.0, 16.0)) * s;
            canvas.text(place, 21.0 * s, Align::Left, color, text);
        }
        let right = width - 110.0 * s;
        let top = height - 480.0 * s;
        canvas.text(vec2(right, top), 17.0 * s, Align::Right, BLUE, "CONTROLS");
        for (row, (what, keys)) in CONTROLS.iter().enumerate() {
            let y = top + (38.0 + 27.0 * row as f32) * s;
            canvas.text(
                vec2(right - 330.0 * s, y),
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
