//! Main menu, pause menu and debriefing, in Persian and from right to left.

use glam::{Vec2, vec2};

use crate::commands::Menu;
use crate::mission::{Mission, Mode, aircraft_label};
use crate::overlay::{AMBER, Align, BLUE, Canvas, Color, Margins, WHITE};
use simulation::FLEET;
use simulation::fleet::ModelStatus;

/// What the menu is shown for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Main,
    /// The hangar with all aircraft, their specs and model status.
    Hangar,
    Pause,
    /// The flight has ended; the result is `None` in peaceful modes.
    Over(Option<(u32, u32)>),
}

/// What the player chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice {
    Start,
    /// Play with friends on the same network.
    Lan,
    Mode,
    Craft,
    Airport,
    Origin,
    Difficulty,
    Resolution,
    Resume,
    ToMain,
    Quit,
    /// Opens the hangar.
    Hangar,
    /// Leaves the hangar.
    Back,
    /// Shows the highlighted hangar aircraft without leaving the hangar.
    Show,
    /// Flies the highlighted hangar aircraft straight away.
    Fly,
}

impl Choice {
    /// Whether the entry holds a value instead of leading somewhere.
    fn adjusts(self) -> bool {
        use Choice::{Airport, Craft, Difficulty, Mode, Origin, Resolution};
        matches!(
            self,
            Mode | Craft | Airport | Origin | Difficulty | Resolution
        )
    }
}

/// Open menu with its selection.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Screen {
    pub(crate) page: Page,
    selected: usize,
    touch: Option<Margins>,
    /// Highlighted aircraft in the hangar.
    pub(crate) hangar: usize,
    /// Overlay open on the cinematic showcase.
    panel: Panel,
}

/// Adjustable settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Settings {
    pub(crate) difficulty: usize,
    pub(crate) scale: f32,
    pub(crate) mission: Mission,
}

const LEVELS: [&str; 3] = ["تازه‌کار", "کارکشته", "تک‌خال"];

impl Settings {
    /// Difficulty for the simulation, `0..=1`.
    pub(crate) fn difficulty(&self) -> f64 {
        [0.15, 0.5, 0.95][self.difficulty % 3]
    }

    /// Moves a setting forwards or backwards; tells whether it changed the
    /// flight that the menu shows.
    pub(crate) fn adjust(&mut self, choice: Choice, by: i32) -> bool {
        match choice {
            Choice::Mode => self.mission.next_mode(by),
            Choice::Craft => self.mission.next_craft(by),
            Choice::Airport => self.mission.next_airport(by),
            Choice::Origin => self.mission.airborne ^= true,
            Choice::Difficulty => {
                let count = LEVELS.len() as i32;
                self.difficulty = (self.difficulty as i32 + by).rem_euclid(count) as usize;
            }
            Choice::Resolution => {
                self.scale = if self.scale > 0.9 {
                    0.75
                } else if self.scale > 0.6 {
                    0.5
                } else {
                    1.0
                };
            }
            _ => {}
        }
        matches!(
            choice,
            Choice::Mode | Choice::Craft | Choice::Airport | Choice::Origin
        )
    }
}

const CONTROLS: [(&str, &str); 14] = [
    ("بالا و پایین / غلت", "[W] [S] / [A] [D] یا ماوس"),
    ("سکان", "[Q] [E]"),
    ("گاز", "[Shift] / [Ctrl]"),
    ("مسلسل", "[Space] یا کلیک چپ"),
    ("موشک", "[M] یا کلیک راست"),
    ("شرارهٔ فریب", "[X]"),
    ("هدف بعدی", "[T]"),
    ("تعویض موشک", "[Tab]"),
    ("ارابهٔ فرود / فلپ", "[G] / [F]"),
    ("ترمز چرخ / ترمز هوایی", "[B] / [H]"),
    ("دوربین / نگاه آزاد", "[V] / [C]"),
    ("پرواز با ماوس", "[N]"),
    ("تمام‌صفحه / آمار", "[F11] / [F3]"),
    ("منو", "[Esc]"),
];

const TOUCH_CONTROLS: [(&str, &str); 7] = [
    ("شست چپ", "فرمان؛ برای اوج گرفتن پایین بکشید"),
    ("اهرم راست", "گاز؛ بالای اهرم پس‌سوز است"),
    ("پیکان‌ها", "سکان و هدایت روی زمین"),
    ("هدف", "انتخاب هدف بعدی"),
    ("ترمز", "ترمز چرخ و ترمز هوایی"),
    ("دوربین", "نمای کابین و نماهای دیگر"),
    ("کشیدن روی آسمان", "نگاه به اطراف"),
];

/// Menus are larger on a small touch screen.
const TOUCH_ZOOM: f32 = 1.3;
/// Width of an entry in menu units.
const WIDE: f32 = 640.0;

impl Screen {
    pub(crate) fn new(page: Page) -> Self {
        Self {
            page,
            selected: 0,
            touch: None,
            hangar: 4,
            panel: Panel::None,
        }
    }

    /// Larger, clear of the notch, and with the touch controls explained.
    pub(crate) fn with_touch(self, margins: Margins) -> Self {
        Self {
            touch: Some(margins),
            ..self
        }
    }

    /// Pixels per menu unit and right edge of the panel in units.
    fn scale(&self, size: Vec2) -> (f32, f32) {
        let zoom = if self.touch.is_some() {
            TOUCH_ZOOM
        } else {
            1.0
        };
        // Narrow screens must still show the panel and part of the picture.
        let s = (size.y / 1_080.0 * zoom).min(size.x / 1_000.0);
        let margin = self
            .touch
            .map_or(96.0, |margins| 56.0 + margins.right * size.y / s);
        (s, size.x / s - margin)
    }

    /// Entries with their label, value and meaning.
    fn items(&self, settings: &Settings) -> Vec<(&'static str, String, Choice)> {
        let plain = |label, choice| (label, String::new(), choice);
        let mission = &settings.mission;
        let level = LEVELS[settings.difficulty % LEVELS.len()].to_owned();
        let resolution = format!("{:.0}%", settings.scale * 100.0);
        let mut items = Vec::with_capacity(9);
        match self.page {
            Page::Hangar => {}
            Page::Main => {
                items.push(plain("شروع پرواز", Choice::Start));
                items.push(plain("بازی گروهی روی وای‌فای", Choice::Lan));
                items.push(("نوع پرواز", mission.mode.name().to_owned(), Choice::Mode));
                if mission.mode.chooses_aircraft() {
                    let name = aircraft_label(mission);
                    items.push(("هواپیما", name, Choice::Craft));
                }
                items.push(plain("آشیانهٔ هواپیماها", Choice::Hangar));
                if !mission.in_orbit() {
                    let name = mission.airport().name.to_owned();
                    items.push(("فرودگاه", name, Choice::Airport));
                }
                let origin = mission.origin().to_owned();
                items.push(("شروع از", origin, Choice::Origin));
                if mission.mode == Mode::Combat {
                    items.push(("درجهٔ سختی", level, Choice::Difficulty));
                }
                items.push(("وضوح تصویر", resolution, Choice::Resolution));
                if self.touch.is_none() {
                    items.push(plain("خروج از بازی", Choice::Quit));
                }
            }
            Page::Pause => {
                items.push(plain("ادامهٔ پرواز", Choice::Resume));
                items.push(("وضوح تصویر", resolution, Choice::Resolution));
                items.push(plain("منوی اصلی", Choice::ToMain));
            }
            Page::Over(_) => {
                items.push(plain("پرواز دوباره", Choice::Start));
                items.push(plain("منوی اصلی", Choice::ToMain));
            }
        }
        items
    }

    /// Top left corner and size of an item in menu units.
    fn place(&self, index: usize, size: Vec2) -> (Vec2, Vec2) {
        let top = if self.touch.is_some() { 236.0 } else { 356.0 };
        let step = if self.touch.is_some() { 58.0 } else { 60.0 };
        let right = self.scale(size).1;
        (
            vec2(right - WIDE, top + step * index as f32),
            vec2(WIDE, if self.touch.is_some() { 60.0 } else { 54.0 }),
        )
    }

    /// Handles input; `pointer` is the mouse position if it moved or clicked.
    ///
    /// Returns the chosen entry and the direction in which its value moves.
    pub(crate) fn update(
        &mut self,
        menu: Menu,
        pointer: Option<Vec2>,
        click: bool,
        size: Vec2,
        settings: &Settings,
    ) -> Option<(Choice, i32)> {
        if matches!(self.page, Page::Hangar | Page::Main) {
            return self.update_style(menu, pointer, click, size, settings);
        }
        let items = self.items(settings);
        self.selected = self.selected.min(items.len() - 1);
        if menu.down {
            self.selected = (self.selected + 1) % items.len();
        }
        if menu.up {
            self.selected = (self.selected + items.len() - 1) % items.len();
        }
        let hovered = pointer.and_then(|p| {
            let p = p / self.scale(size).0;
            (0..items.len()).find(|i| {
                let (low, extent) = self.place(*i, size);
                p.cmpge(low).all() && p.cmple(low + extent).all()
            })
        });
        if let Some(index) = hovered {
            self.selected = index;
        }
        if menu.back && self.page == Page::Pause {
            return Some((Choice::Resume, 1));
        }
        let choice = items[self.selected].2;
        if choice.adjusts() && (menu.left || menu.right) {
            // Text runs to the left, so left means forwards.
            return Some((choice, if menu.left { 1 } else { -1 }));
        }
        let accepted = menu.accept || (click && hovered.is_some());
        accepted.then_some((choice, 1))
    }

    pub(crate) fn draw(&self, canvas: &mut Canvas, size: (u32, u32), settings: &Settings) {
        if matches!(self.page, Page::Hangar | Page::Main) {
            return self.draw_style(canvas, size, settings);
        }
        let extent = vec2(size.0 as f32, size.1 as f32);
        let (s, right) = self.scale(extent);
        // Titles stand higher on a touch screen, which shows fewer lines.
        let raise = if self.touch.is_some() { 132.0 } else { 0.0 };
        let faint: Color = [0.80, 0.88, 1.0, 0.78];
        canvas.bar(Vec2::ZERO, extent, [0.0, 0.01, 0.03, 0.18]);
        let edge = (right - WIDE - 48.0) * s;
        canvas.bar(vec2(edge, 0.0), extent, [0.0, 0.012, 0.03, 0.60]);
        canvas.bar(
            vec2(edge - 1.0 * s, 0.0),
            vec2(edge, extent.y),
            [0.55, 0.70, 0.82, 0.45],
        );
        let at = |x: f32, y: f32| vec2(right - x, y - raise) * s;
        let (title, note) = match self.page {
            Page::Main => ("فرمانروای آسمان", settings.mission.mode.note().to_owned()),
            Page::Hangar => ("آشیانهٔ هواپیماها", String::new()),
            Page::Pause => ("توقف", "پرواز متوقف شده است".to_owned()),
            Page::Over(Some((score, kills))) => (
                "پایان مأموریت",
                format!("امتیاز {score}  •  سرنگونی {kills}"),
            ),
            Page::Over(None) => ("پایان پرواز", "هواپیما از دست رفت".to_owned()),
        };
        canvas.weight = 0.15;
        if self.page == Page::Main && self.touch.is_none() {
            canvas.text(
                at(0.0, 128.0),
                19.0 * s,
                Align::Right,
                AMBER,
                "AIR DOMINION",
            );
        }
        canvas.text(at(0.0, 186.0), 56.0 * s, Align::Right, WHITE, title);
        canvas.weight = 0.13;
        canvas.bar(at(140.0, 292.0), at(0.0, 297.0), AMBER);
        canvas.text(at(0.0, 326.0), 18.0 * s, Align::Right, faint, &note);
        for (index, (label, value, choice)) in self.items(settings).iter().enumerate() {
            let (low, extent) = self.place(index, extent);
            let high = low + extent;
            let active = index == self.selected;
            if active {
                canvas.bar(low * s, high * s, [1.0, 0.66, 0.2, 0.17]);
                canvas.bar(vec2(high.x - 5.0, low.y) * s, high * s, AMBER);
            } else {
                canvas.bar(low * s, high * s, [0.6, 0.75, 1.0, 0.05]);
            }
            let color = if active { AMBER } else { WHITE };
            let y = low.y + (extent.y - 20.0) * 0.5;
            canvas.weight = if choice.adjusts() { 0.13 } else { 0.15 };
            let place = vec2(high.x - 24.0, y) * s;
            canvas.text(place, 20.0 * s, Align::Right, color, label);
            canvas.weight = 0.13;
            if choice.adjusts() {
                let middle = low.x + 200.0;
                let place = vec2(middle, y + 1.0) * s;
                canvas.text(place, 18.0 * s, Align::Centre, color, value);
                let level = low.y + extent.y * 0.5;
                for side in [-1.0, 1.0] {
                    let tip = vec2(middle + side * 180.0, level);
                    let back = vec2(-side * 9.0, 9.0);
                    let points = [tip + back, tip, tip + vec2(back.x, -back.y)].map(|p| p * s);
                    canvas.path(&points, 2.4 * s, if active { AMBER } else { faint });
                }
            }
        }
        self.controls(canvas, extent, s, settings);
        let brand = "ساخته‌شده توسط سیانت — cianet.ir";
        let place = vec2(right * s, extent.y - 46.0 * s);
        canvas.text(place, 14.0 * s, Align::Right, faint, brand);
    }

    /// Lists the controls at the lower left.
    fn controls(&self, canvas: &mut Canvas, size: Vec2, s: f32, settings: &Settings) {
        let faint: Color = [0.80, 0.88, 1.0, 0.85];
        let armed = settings.mission.mode == Mode::Combat;
        let touch = self.touch.is_some();
        let rows: Vec<&(&str, &str)> = if touch {
            TOUCH_CONTROLS
                .iter()
                .filter(|row| armed || row.0 != "هدف")
                .collect()
        } else {
            // Weapons mean nothing in a peaceful flight.
            let weapons = 3..=7;
            let keep = |index: usize| armed || !weapons.contains(&index);
            let rows = CONTROLS.iter().enumerate();
            rows.filter(|(i, _)| keep(*i)).map(|(_, row)| row).collect()
        };
        let left = self.touch.map_or(72.0 * s, |m| m.left * size.y + 48.0 * s);
        let (wide, line, small) = if touch {
            (520.0, 33.0, 14.0)
        } else {
            (500.0, 29.0, 13.5)
        };
        let room = (self.scale(size).1 - WIDE - 72.0) * s - left;
        if room < wide * s {
            return;
        }
        let high = vec2(left + wide * s, size.y - 48.0 * s);
        let low = vec2(left, high.y - (rows.len() as f32 * line + 76.0) * s);
        canvas.bar(low, high, [0.0, 0.012, 0.03, 0.50]);
        let right = high.x - 22.0 * s;
        let top = low.y + 20.0 * s;
        canvas.weight = 0.15;
        canvas.text(
            vec2(right, top),
            17.0 * s,
            Align::Right,
            BLUE,
            "راهنمای کنترل‌ها",
        );
        canvas.weight = 0.13;
        for (row, (what, keys)) in rows.into_iter().enumerate() {
            let y = top + (42.0 + line * row as f32) * s;
            canvas.text(vec2(right, y), small * s, Align::Right, faint, what);
            let place = vec2(left + 22.0 * s, y);
            canvas.text(place, small * s, Align::Left, WHITE, keys);
        }
    }
}

fn persian_number(value: usize) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('٬');
        }
        out.push(char::from_u32('۰' as u32 + c.to_digit(10).unwrap_or(0)).unwrap_or(c));
    }
    out
}

// ---------------------------------------------------------------------------
// Style A: cinematic hangar and main menu, laid out like a premium flight sim.
// Coordinates are in 1080-high units; the layout spans the real screen width.

const GOLD: Color = [1.0, 0.76, 0.36, 1.0];
const GOLD_SOFT: Color = [1.0, 0.82, 0.52, 0.85];
const GLASS: Color = [0.02, 0.025, 0.035, 0.62];
const HAIRLINE: Color = [1.0, 1.0, 1.0, 0.18];
const MUTED: Color = [0.86, 0.88, 0.92, 0.82];
const CARDS: usize = 5;
const MODES: [Mode; 8] = [
    Mode::Combat,
    Mode::Open,
    Mode::Airliner,
    Mode::Space,
    Mode::Race,
    Mode::Landing,
    Mode::Bomber,
    Mode::Hypersonic,
];

/// Which overlay is open on top of the showcase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Panel {
    None,
    Modes,
    Specs,
    Settings,
}

/// Silhouette family drawn on a carousel card.
#[derive(Clone, Copy)]
enum Shape {
    Fighter,
    TwinTail,
    Delta,
    Wing,
    Needle,
    Dart,
}

fn shape_of(index: usize) -> Shape {
    let plane = &FLEET[index];
    match plane.model {
        Some("f14_tomcat") => Shape::TwinTail,
        Some("f22_raptor" | "su57_felon") => Shape::Delta,
        Some("b2_spirit") => Shape::Wing,
        Some("sr71_blackbird") => Shape::Needle,
        Some("x99_phantom") => Shape::Dart,
        _ => match plane.role {
            simulation::fleet::Role::Bomber => Shape::Wing,
            simulation::fleet::Role::Recon => Shape::Needle,
            simulation::fleet::Role::Experimental => Shape::Dart,
            simulation::fleet::Role::Fighter => {
                if plane.class.contains("پنهان") {
                    Shape::Delta
                } else if plane.span > 16.0 {
                    Shape::TwinTail
                } else {
                    Shape::Fighter
                }
            }
        },
    }
}

/// Top view outline, nose up, in a box of about 2 by 2 centred on the origin.
fn outline(shape: Shape) -> &'static [(f32, f32)] {
    match shape {
        Shape::Fighter => &[
            (0.0, -1.0),
            (0.10, -0.62),
            (0.13, -0.30),
            (0.95, 0.22),
            (0.95, 0.36),
            (0.16, 0.30),
            (0.15, 0.62),
            (0.46, 0.86),
            (0.46, 0.96),
            (0.10, 0.90),
            (0.0, 1.0),
            (-0.10, 0.90),
            (-0.46, 0.96),
            (-0.46, 0.86),
            (-0.15, 0.62),
            (-0.16, 0.30),
            (-0.95, 0.36),
            (-0.95, 0.22),
            (-0.13, -0.30),
            (-0.10, -0.62),
        ],
        Shape::TwinTail => &[
            (0.0, -1.0),
            (0.09, -0.66),
            (0.30, -0.40),
            (0.98, 0.05),
            (0.98, 0.20),
            (0.34, 0.30),
            (0.30, 0.60),
            (0.62, 0.84),
            (0.60, 0.95),
            (0.26, 0.86),
            (0.0, 0.98),
            (-0.26, 0.86),
            (-0.60, 0.95),
            (-0.62, 0.84),
            (-0.30, 0.60),
            (-0.34, 0.30),
            (-0.98, 0.20),
            (-0.98, 0.05),
            (-0.30, -0.40),
            (-0.09, -0.66),
        ],
        Shape::Delta => &[
            (0.0, -1.0),
            (0.10, -0.55),
            (0.22, -0.30),
            (0.92, 0.55),
            (0.86, 0.70),
            (0.30, 0.62),
            (0.22, 0.95),
            (0.0, 0.80),
            (-0.22, 0.95),
            (-0.30, 0.62),
            (-0.86, 0.70),
            (-0.92, 0.55),
            (-0.22, -0.30),
            (-0.10, -0.55),
        ],
        Shape::Wing => &[
            (0.0, -0.55),
            (0.30, -0.30),
            (1.0, 0.20),
            (0.92, 0.34),
            (0.55, 0.22),
            (0.40, 0.42),
            (0.22, 0.30),
            (0.0, 0.50),
            (-0.22, 0.30),
            (-0.40, 0.42),
            (-0.55, 0.22),
            (-0.92, 0.34),
            (-1.0, 0.20),
            (-0.30, -0.30),
        ],
        Shape::Needle => &[
            (0.0, -1.0),
            (0.07, -0.50),
            (0.12, -0.10),
            (0.95, 0.45),
            (0.95, 0.58),
            (0.30, 0.50),
            (0.26, 0.80),
            (0.10, 0.95),
            (0.0, 0.86),
            (-0.10, 0.95),
            (-0.26, 0.80),
            (-0.30, 0.50),
            (-0.95, 0.58),
            (-0.95, 0.45),
            (-0.12, -0.10),
            (-0.07, -0.50),
        ],
        Shape::Dart => &[
            (0.0, -1.0),
            (0.12, -0.40),
            (0.30, -0.05),
            (0.98, 0.62),
            (0.70, 0.70),
            (0.40, 0.58),
            (0.30, 0.92),
            (0.14, 0.80),
            (0.0, 0.95),
            (-0.14, 0.80),
            (-0.30, 0.92),
            (-0.40, 0.58),
            (-0.70, 0.70),
            (-0.98, 0.62),
            (-0.30, -0.05),
            (-0.12, -0.40),
        ],
    }
}

#[allow(dead_code)]
fn silhouette(canvas: &mut Canvas, centre: Vec2, size: f32, shape: Shape, color: Color) {
    let points: Vec<Vec2> = outline(shape)
        .iter()
        .map(|(x, y)| centre + vec2(*x, *y) * size)
        .collect();
    canvas.fill(&points, color);
}

/// Rectangle with chamfered corners.
fn chamfer(low: Vec2, high: Vec2, cut: f32) -> [Vec2; 8] {
    [
        vec2(low.x + cut, low.y),
        vec2(high.x - cut, low.y),
        vec2(high.x, low.y + cut),
        vec2(high.x, high.y - cut),
        vec2(high.x - cut, high.y),
        vec2(low.x + cut, high.y),
        vec2(low.x, high.y - cut),
        vec2(low.x, low.y + cut),
    ]
}

fn inside(p: Vec2, low: Vec2, high: Vec2) -> bool {
    p.cmpge(low).all() && p.cmple(high).all()
}

/// Layout of the showcase in pixels.
#[derive(Clone, Copy)]
struct Stage {
    s: f32,
    w: f32,
    h: f32,
    inset: f32,
    /// Room kept clear at the top, in pixels.
    top: f32,
    /// Room kept clear above the home indicator, in pixels.
    bottom: f32,
}

impl Stage {
    fn new(screen: &Screen, size: Vec2) -> Self {
        let s = (size.y / 1_080.0).min(size.x / 1_600.0);
        let inset = screen.touch.map_or(0.0, |m| m.left.max(m.right) * size.y);
        let top = screen.touch.map_or(0.0, |m| m.top * size.y);
        let bottom = screen.touch.map_or(0.0, |m| m.bottom * size.y);
        Self {
            s,
            w: size.x,
            h: size.y,
            inset,
            top,
            bottom,
        }
    }

    /// Bottom edge of the dock (fly button and carousel), above the home indicator.
    fn dock_bottom(&self) -> f32 {
        self.h - 86.0 * self.s - self.bottom
    }

    fn fly(&self) -> (Vec2, Vec2) {
        let s = self.s;
        let low = vec2(56.0 * s + self.inset, self.dock_bottom() - 150.0 * s);
        (low, low + vec2(250.0 * s, 150.0 * s))
    }

    fn card(&self, slot: usize) -> (Vec2, Vec2) {
        let s = self.s;
        let left = self.carousel_left();
        let right = self.w - 150.0 * s - self.inset;
        let gap = 18.0 * s;
        let wide = (right - left - gap * (CARDS as f32 - 1.0)) / CARDS as f32;
        // Slot 0 is the rightmost card, following the right-to-left order.
        let x = right - wide - slot as f32 * (wide + gap);
        let low = vec2(x, self.dock_bottom() - 150.0 * s);
        (low, vec2(x + wide, self.dock_bottom()))
    }

    fn arrow(&self, next: bool) -> (Vec2, Vec2) {
        let s = self.s;
        let y = self.dock_bottom() - 110.0 * s;
        if next {
            let low = vec2(self.w - 128.0 * s - self.inset, y);
            (low, low + vec2(64.0 * s, 70.0 * s))
        } else {
            let right = self.carousel_left() - 8.0 * s;
            (vec2(right - 44.0 * s, y), vec2(right, y + 70.0 * s))
        }
    }

    fn utility(&self, index: usize) -> (Vec2, Vec2) {
        let s = self.s;
        let right = self.w - 56.0 * s - self.inset;
        let x = right - (index as f32 + 1.0) * 84.0 * s;
        (
            vec2(x, 34.0 * s + self.top),
            vec2(x + 68.0 * s, 102.0 * s + self.top),
        )
    }

    /// Mode / Aircraft switcher tabs directly above the carousel (RTL: 0 = right, 1 = left).
    fn tab(&self, index: usize) -> (Vec2, Vec2) {
        let s = self.s;
        let right = self.w - 150.0 * s - self.inset;
        let wide = 200.0 * s;
        let gap = 14.0 * s;
        let high_x = right - index as f32 * (wide + gap);
        let low_y = self.dock_bottom() - 204.0 * s;
        (vec2(high_x - wide, low_y), vec2(high_x, low_y + 42.0 * s))
    }
}

fn stat_bars(plane: &simulation::fleet::Aircraft) -> [(&'static str, f32); 4] {
    let speed = (plane.max_mach / 10.5).clamp(0.08, 1.0) as f32;
    let agility =
        ((plane.max_g / 9.5) * 0.7 + (plane.roll_rate / 300.0) * 0.3).clamp(0.08, 1.0) as f32;
    let thrust = (plane.thrust / (plane.mass * 9.80665)).clamp(0.0, 1.4) as f32 / 1.4;
    let stealth = if plane.class.contains("پنهان") {
        0.92
    } else if matches!(plane.role, simulation::fleet::Role::Recon) {
        0.55
    } else {
        0.32
    };
    [
        ("سرعت", speed),
        ("چابکی", agility.max(0.08)),
        ("رانش", thrust.max(0.08)),
        ("پنهان‌کاری", stealth),
    ]
}

impl Stage {
    fn carousel_left(&self) -> f32 {
        372.0 * self.s + self.inset
    }
}

/// White-to-gold fill (`#FFF8E7` -> `#F5B841`) drawn in thin slices.
fn gold_gradient(canvas: &mut Canvas, low: Vec2, high: Vec2) {
    const FROM: [f32; 3] = [1.0, 0.973, 0.906];
    const TO: [f32; 3] = [0.961, 0.722, 0.255];
    let steps = 24;
    let width = high.x - low.x;
    if width <= 0.0 {
        return;
    }
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i as f32 + 1.0) / steps as f32;
        let t = (t0 + t1) * 0.5;
        let mix = |k: usize| FROM[k] + (TO[k] - FROM[k]) * t;
        canvas.bar(
            vec2(low.x + width * t0, low.y),
            vec2(low.x + width * t1 + 0.5, high.y),
            [mix(0), mix(1), mix(2), 1.0],
        );
    }
}

fn glow_frame(canvas: &mut Canvas, low: Vec2, high: Vec2, cut: f32, s: f32, color: Color) {
    for (grow, alpha, width) in [(7.0, 0.10, 8.0), (3.5, 0.22, 5.0), (0.0, 1.0, 2.2)] {
        let g = grow * s;
        let points = chamfer(low - Vec2::splat(g), high + Vec2::splat(g), cut + g);
        let mut c = color;
        c[3] *= alpha;
        canvas.outline(&points, width * s, c);
    }
}

fn icon_modes(canvas: &mut Canvas, c: Vec2, s: f32, color: Color) {
    for i in 0..3 {
        let y = c.y + (i as f32 - 1.0) * 11.0 * s;
        canvas.line(
            vec2(c.x - 16.0 * s, y),
            vec2(c.x + 16.0 * s, y),
            2.4 * s,
            color,
        );
        canvas.circle(
            vec2(c.x + (i as f32 - 1.0) * 8.0 * s, y),
            3.2 * s,
            2.0 * s,
            color,
        );
    }
}

fn icon_specs(canvas: &mut Canvas, c: Vec2, s: f32, color: Color) {
    canvas.frame(
        c - vec2(13.0, 17.0) * s,
        c + vec2(13.0, 17.0) * s,
        2.2 * s,
        color,
    );
    for i in 0..3 {
        let y = c.y + (i as f32 - 1.0) * 8.0 * s;
        canvas.line(
            vec2(c.x - 7.0 * s, y),
            vec2(c.x + 7.0 * s, y),
            2.0 * s,
            color,
        );
    }
}

fn icon_settings(canvas: &mut Canvas, c: Vec2, s: f32, color: Color) {
    canvas.circle(c, 11.0 * s, 2.4 * s, color);
    canvas.circle(c, 4.0 * s, 2.0 * s, color);
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.0;
        let d = vec2(a.cos(), a.sin());
        canvas.line(c + d * 12.0 * s, c + d * 17.0 * s, 3.0 * s, color);
    }
}

fn stat_icon(canvas: &mut Canvas, kind: usize, c: Vec2, s: f32, color: Color) {
    match kind {
        0 => {
            // Speed: a gauge.
            canvas.arc(
                c + vec2(0.0, 4.0) * s,
                13.0 * s,
                (std::f32::consts::PI, std::f32::consts::TAU),
                2.2 * s,
                color,
            );
            canvas.line(
                c + vec2(0.0, 4.0) * s,
                c + vec2(7.0, -6.0) * s,
                2.2 * s,
                color,
            );
        }
        1 => {
            // Agility: a star.
            let mut pts = Vec::new();
            for i in 0..10 {
                let r = if i % 2 == 0 { 14.0 } else { 6.0 } * s;
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                pts.push(c + vec2(a.cos(), a.sin()) * r);
            }
            canvas.outline(&pts, 2.0 * s, color);
        }
        2 => {
            // Thrust: a flame.
            let pts = [
                vec2(0.0, -15.0),
                vec2(8.0, -2.0),
                vec2(6.0, 10.0),
                vec2(0.0, 14.0),
                vec2(-6.0, 10.0),
                vec2(-8.0, -2.0),
            ]
            .map(|p| c + p * s);
            canvas.outline(&pts, 2.0 * s, color);
        }
        _ => {
            // Stealth: a small delta jet.
            silhouette(canvas, c, 14.0 * s, Shape::Delta, color);
        }
    }
}

fn brand(canvas: &mut Canvas, stage: &Stage) {
    let s = stage.s;
    let x = 56.0 * s + stage.inset;
    let y = 44.0 * s + stage.top;
    // Geometric wing emblem.
    let e = vec2(x, y + 6.0 * s);
    let wing = |flip: f32| {
        [
            vec2(0.0, 30.0),
            vec2(flip * 46.0, 0.0),
            vec2(flip * 34.0, 12.0),
            vec2(flip * 40.0, 16.0),
            vec2(flip * 22.0, 26.0),
            vec2(flip * 26.0, 30.0),
            vec2(0.0, 44.0),
        ]
        .map(|p| e + p * s)
    };
    canvas.fill(&wing(1.0), WHITE);
    canvas.fill(&wing(-1.0), WHITE);
    let tx = x + 66.0 * s;
    canvas.shadow = 0.8;
    canvas.weight = 0.16;
    canvas.text(vec2(tx, y), 40.0 * s, Align::Left, WHITE, "فرمانروای آسمان");
    canvas.weight = 0.13;
    canvas.text(
        vec2(tx + 2.0 * s, y + 52.0 * s),
        18.0 * s,
        Align::Left,
        GOLD,
        "AIR DOMINION",
    );
    canvas.shadow = 0.0;
}

fn credit(canvas: &mut Canvas, stage: &Stage) {
    let s = stage.s;
    canvas.shadow = 0.6;
    canvas.text(
        vec2(stage.w * 0.5, stage.h - 40.0 * s - stage.bottom),
        14.0 * s,
        Align::Centre,
        [0.9, 0.9, 0.92, 0.7],
        "ساخته‌شده توسط سیانت — cianet.ir  •  github.com/CiaNetIR/one-third",
    );
    canvas.shadow = 0.0;
}

fn vignette(canvas: &mut Canvas, stage: &Stage) {
    // Very soft shade on the far right, only enough to read the floating text.
    // It fades in smoothly (smoothstep) so no edge of a panel is ever visible.
    let steps = 40;
    let width = 900.0 * stage.s;
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let x0 = stage.w - width + width * t0;
        let x1 = stage.w - width + width * (i as f32 + 1.0) / steps as f32;
        let a = 0.40 * t0 * t0 * (3.0 - 2.0 * t0);
        canvas.bar(vec2(x0, 0.0), vec2(x1 + 1.0, stage.h), [0.0, 0.01, 0.02, a]);
    }
    // Gentle shade along the bottom for the carousel.
    canvas.gradient(
        vec2(0.0, stage.h - 330.0 * stage.s),
        vec2(stage.w, stage.h),
        [0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.55],
    );
}

fn fly_button(canvas: &mut Canvas, stage: &Stage) {
    let s = stage.s;
    let (low, high) = stage.fly();
    let cut = 22.0 * s;
    canvas.fill(&chamfer(low, high, cut), [0.03, 0.035, 0.045, 0.78]);
    glow_frame(canvas, low, high, cut, s, GOLD);
    let mid = (low + high) * 0.5;
    canvas.weight = 0.17;
    canvas.text(
        vec2(mid.x + 16.0 * s, mid.y - 30.0 * s),
        60.0 * s,
        Align::Centre,
        WHITE,
        "پرواز",
    );
    // Chevron pointing left, the forward direction in a right-to-left layout.
    let tip = vec2(low.x + 44.0 * s, mid.y);
    canvas.path(
        &[tip + vec2(14.0, -20.0) * s, tip, tip + vec2(14.0, 20.0) * s],
        4.0 * s,
        GOLD,
    );
    canvas.weight = 0.13;
}

fn check_badge(canvas: &mut Canvas, c: Vec2, s: f32) {
    canvas.circle(c, 15.0 * s, 15.0 * s, GOLD);
    canvas.path(
        &[
            c + vec2(-7.0, 0.0) * s,
            c + vec2(-2.0, 5.0) * s,
            c + vec2(7.0, -5.0) * s,
        ],
        2.6 * s,
        [0.1, 0.08, 0.04, 1.0],
    );
}

/// Filled top-view silhouette built from convex pieces.
fn plane_icon(canvas: &mut Canvas, c: Vec2, k: f32, shape: Shape, color: Color) {
    let p = |x: f32, y: f32| c + vec2(x, y) * k;
    let poly = |pts: &[(f32, f32)]| pts.iter().map(|(x, y)| p(*x, *y)).collect::<Vec<_>>();
    let body_w = match shape {
        Shape::Wing => 0.34,
        Shape::Needle => 0.10,
        _ => 0.14,
    };
    let nose = if matches!(shape, Shape::Wing) {
        -0.55
    } else {
        -1.0
    };
    canvas.fill(
        &poly(&[
            (0.0, nose),
            (body_w, nose + 0.45),
            (body_w, 0.85),
            (0.0, 1.0),
            (-body_w, 0.85),
            (-body_w, nose + 0.45),
        ]),
        color,
    );
    let wing: &[(f32, f32)] = match shape {
        Shape::Fighter => &[(0.08, -0.22), (0.98, 0.30), (0.98, 0.44), (0.08, 0.36)],
        Shape::TwinTail => &[(0.1, -0.30), (1.0, 0.12), (1.0, 0.28), (0.1, 0.36)],
        Shape::Delta => &[(0.08, -0.40), (0.95, 0.62), (0.80, 0.74), (0.08, 0.62)],
        Shape::Wing => &[(0.1, -0.40), (1.0, 0.22), (0.92, 0.36), (0.1, 0.30)],
        Shape::Needle => &[(0.06, -0.05), (0.98, 0.50), (0.98, 0.62), (0.06, 0.52)],
        Shape::Dart => &[(0.08, -0.30), (1.0, 0.66), (0.66, 0.74), (0.08, 0.56)],
    };
    for side in [1.0, -1.0] {
        let w: Vec<Vec2> = wing.iter().map(|(x, y)| p(x * side, *y)).collect();
        canvas.fill(&w, color);
    }
    if !matches!(shape, Shape::Wing) {
        let tail: &[(f32, f32)] = &[(0.06, 0.62), (0.48, 0.86), (0.46, 0.97), (0.06, 0.90)];
        let spread = if matches!(shape, Shape::Needle) {
            0.7
        } else {
            1.0
        };
        for side in [1.0, -1.0] {
            let t: Vec<Vec2> = tail.iter().map(|(x, y)| p(x * side * spread, *y)).collect();
            canvas.fill(&t, color);
        }
    }
}

impl Screen {
    #[cfg(test)]
    pub(crate) fn fly_centre(&self, size: Vec2) -> Vec2 {
        let (low, high) = Stage::new(self, size).fly();
        (low + high) * 0.5
    }

    /// First item shown in a carousel of `count` items, keeping `current` visible.
    fn carousel_first_for(current: usize, count: usize) -> usize {
        if count <= CARDS {
            return 0;
        }
        let page = current / CARDS;
        (page * CARDS).min(count - CARDS)
    }

    fn draw_showcase_chrome(&self, canvas: &mut Canvas, stage: &Stage) {
        vignette(canvas, stage);
        brand(canvas, stage);
        let s = stage.s;
        for (i, _) in (0..3).enumerate() {
            let (low, high) = stage.utility(i);
            let c = (low + high) * 0.5;
            let active = matches!(
                (i, self.panel),
                (0, Panel::Modes) | (1, Panel::Specs) | (2, Panel::Settings)
            );
            let color = if active { GOLD } else { WHITE };
            match i {
                0 => icon_modes(canvas, c, s, color),
                1 => icon_specs(canvas, c, s, color),
                _ => icon_settings(canvas, c, s, color),
            }
        }
        // Clear 1-tap switcher tabs between Aircraft (34) and Game Modes.
        let hangar = self.page == Page::Hangar;
        for (i, (label, active)) in [
            ("هواپیماها (۳۴)", hangar),
            ("مود بازی", !hangar),
        ]
        .into_iter()
        .enumerate()
        {
            let (low, high) = stage.tab(i);
            let fill = if active {
                [0.98, 0.72, 0.24, 0.26]
            } else {
                [0.08, 0.11, 0.16, 0.62]
            };
            let border = if active {
                GOLD
            } else {
                [1.0, 1.0, 1.0, 0.24]
            };
            let poly = chamfer(low, high, 8.0 * s);
            canvas.fill(&poly, fill);
            canvas.outline(&poly, 1.8 * s, border);
            canvas.weight = if active { 0.16 } else { 0.12 };
            canvas.text(
                vec2((low.x + high.x) * 0.5, low.y + 8.0 * s),
                20.0 * s,
                Align::Centre,
                if active { GOLD } else { WHITE },
                label,
            );
        }
        fly_button(canvas, stage);
        credit(canvas, stage);
    }

    fn draw_carousel(&self, canvas: &mut Canvas, stage: &Stage, settings: &Settings, modes: bool) {
        let s = stage.s;
        let current = if modes {
            MODES
                .iter()
                .position(|m| *m == settings.mission.mode)
                .unwrap_or(0)
        } else {
            self.hangar
        };
        let count = if modes { MODES.len() } else { FLEET.len() };
        let first = Self::carousel_first_for(current, count);
        let chosen = settings.mission.fleet();
        for slot in 0..CARDS {
            let index = first + slot;
            let (low, high) = stage.card(slot);
            let active = if modes {
                MODES
                    .get(index)
                    .is_some_and(|m| *m == settings.mission.mode)
            } else {
                index == self.hangar
            };
            let cut = 10.0 * s;
            canvas.fill(&chamfer(low, high, cut), GLASS);
            if active {
                glow_frame(canvas, low, high, cut, s, GOLD);
            } else {
                canvas.outline(&chamfer(low, high, cut), 1.4 * s, HAIRLINE);
            }
            let mid = (low.x + high.x) * 0.5;
            if modes {
                let Some(mode) = MODES.get(index) else {
                    continue;
                };
                canvas.weight = 0.15;
                canvas.text(
                    vec2(mid, low.y + 44.0 * s),
                    26.0 * s,
                    Align::Centre,
                    WHITE,
                    mode.name(),
                );
                canvas.weight = 0.12;
            } else {
                let plane = &FLEET[index];
                plane_icon(
                    canvas,
                    vec2(mid, low.y + 52.0 * s),
                    34.0 * s,
                    shape_of(index),
                    if active {
                        WHITE
                    } else {
                        [0.88, 0.90, 0.94, 0.9]
                    },
                );
                canvas.weight = 0.15;
                let room = (high.x - low.x) - 20.0 * s;
                let mut size = 19.0 * s;
                let width = Canvas::text_width(size, plane.persian);
                if width > room {
                    size *= room / width;
                }
                canvas.text(
                    vec2(mid, high.y - 58.0 * s),
                    size,
                    Align::Centre,
                    WHITE,
                    plane.persian,
                );
                canvas.weight = 0.12;
                // Role subtitle; a queued model is marked quietly instead.
                let ready = plane.status == ModelStatus::Dedicated;
                let subtitle = if ready {
                    plane.class
                } else {
                    "در صف مدل‌سازی"
                };
                let room = (high.x - low.x) - 20.0 * s;
                let mut size = 13.0 * s;
                let width = Canvas::text_width(size, subtitle);
                if width > room {
                    size *= room / width;
                }
                canvas.text(
                    vec2(mid, high.y - 28.0 * s),
                    size,
                    Align::Centre,
                    if active { GOLD_SOFT } else { MUTED },
                    subtitle,
                );
                let _ = chosen;
            }
            if active {
                check_badge(canvas, vec2(high.x - 6.0 * s, low.y + 4.0 * s), s);
            }
        }
        // Step arrows: right button (`next=true`) points right (>), left button (`next=false`) points left (<).
        for next in [false, true] {
            let (low, high) = stage.arrow(next);
            let c = (low + high) * 0.5;
            let dir = if next { 1.0 } else { -1.0 };
            canvas.path(
                &[
                    c + vec2(-dir * 9.0, -18.0) * s,
                    c + vec2(dir * 9.0, 0.0) * s,
                    c + vec2(-dir * 9.0, 18.0) * s,
                ],
                3.2 * s,
                WHITE,
            );
        }
    }

    fn draw_hero_info(&self, canvas: &mut Canvas, stage: &Stage, index: usize) {
        let s = stage.s;
        let plane = &FLEET[index];
        let right = stage.w - 70.0 * s - stage.inset;
        let mut y = 170.0 * s + stage.top;
        canvas.shadow = 0.7;
        canvas.weight = 0.13;
        let badge = format!("{} • {}", plane.country, plane.class);
        // Small faction diamond in front of the faction label.
        let badge_width = Canvas::text_width(20.0 * s, &badge);
        let d = vec2(right - badge_width - 20.0 * s, y + 13.0 * s);
        let r = 8.0 * s;
        canvas.outline(
            &[
                d + vec2(0.0, -r),
                d + vec2(r, 0.0),
                d + vec2(0.0, r),
                d + vec2(-r, 0.0),
            ],
            1.8 * s,
            GOLD,
        );
        canvas.fill(
            &[
                d + vec2(0.0, -r * 0.45),
                d + vec2(r * 0.45, 0.0),
                d + vec2(0.0, r * 0.45),
                d + vec2(-r * 0.45, 0.0),
            ],
            GOLD_SOFT,
        );
        canvas.text(vec2(right, y), 20.0 * s, Align::Right, GOLD_SOFT, &badge);
        y += 40.0 * s;
        let ready = plane.status == ModelStatus::Dedicated;
        let label = if ready {
            "مدل اختصاصی آماده"
        } else {
            "در صف مدل‌سازی"
        };
        let width = Canvas::text_width(15.0 * s, label);
        let pill_high = vec2(right, y + 28.0 * s);
        let pill_low = vec2(right - width - 28.0 * s, y - 4.0 * s);
        canvas.bar(pill_low, pill_high, [0.0, 0.0, 0.0, 0.35]);
        canvas.frame(
            pill_low,
            pill_high,
            1.2 * s,
            if ready { GOLD_SOFT } else { HAIRLINE },
        );
        canvas.text(
            vec2(right - 14.0 * s, y + 4.0 * s),
            15.0 * s,
            Align::Right,
            if ready { GOLD } else { MUTED },
            label,
        );
        y += 56.0 * s;
        canvas.weight = 0.17;
        canvas.text(vec2(right, y), 64.0 * s, Align::Right, WHITE, plane.persian);
        y += 92.0 * s;
        // Glowing golden-white hairline under the aircraft name.
        for (grow, alpha) in [(5.0, 0.10), (2.5, 0.22)] {
            canvas.bar(
                vec2(right - 420.0 * s, y + 1.0 * s - grow * s),
                vec2(right, y + 1.0 * s + grow * s),
                [1.0, 0.86, 0.55, alpha],
            );
        }
        gold_gradient(canvas, vec2(right - 420.0 * s, y), vec2(right, y + 2.0 * s));
        y += 36.0 * s;
        for (i, (label, value)) in stat_bars(plane).into_iter().enumerate() {
            let icon = vec2(right - 16.0 * s, y + 12.0 * s);
            stat_icon(canvas, i, icon, s, WHITE);
            canvas.weight = 0.14;
            canvas.text(
                vec2(right - 48.0 * s, y),
                22.0 * s,
                Align::Right,
                WHITE,
                label,
            );
            let bar_right = right - 196.0 * s;
            let bar_left = right - 430.0 * s;
            let by = y + 13.0 * s;
            // Thin dark translucent track with a faint top highlight.
            canvas.bar(
                vec2(bar_left, by - 3.0 * s),
                vec2(bar_right, by + 5.0 * s),
                [0.0, 0.0, 0.0, 0.42],
            );
            canvas.bar(
                vec2(bar_left, by + 4.0 * s),
                vec2(bar_right, by + 5.0 * s),
                [1.0, 1.0, 1.0, 0.14],
            );
            // The fill grows from the right, the reading start of Persian.
            let end = bar_right - (bar_right - bar_left) * value;
            canvas.bar(
                vec2(end, by - 7.0 * s),
                vec2(bar_right, by + 9.0 * s),
                [1.0, 0.76, 0.32, 0.16],
            );
            gold_gradient(
                canvas,
                vec2(end, by - 3.0 * s),
                vec2(bar_right, by + 5.0 * s),
            );
            y += 62.0 * s;
        }
        canvas.weight = 0.13;
        canvas.shadow = 0.0;
    }
}

fn glass_panel(canvas: &mut Canvas, low: Vec2, high: Vec2, s: f32) {
    canvas.fill(&chamfer(low, high, 14.0 * s), [0.02, 0.025, 0.035, 0.86]);
    canvas.outline(&chamfer(low, high, 14.0 * s), 1.6 * s, GOLD_SOFT);
}

impl Screen {
    fn overlay_box(&self, stage: &Stage) -> (Vec2, Vec2) {
        let s = stage.s;
        let wide = 760.0 * s;
        let high = 640.0 * s;
        let low = vec2((stage.w - wide) * 0.5, (stage.h - high) * 0.42);
        (low, low + vec2(wide, high))
    }

    fn draw_panel(&self, canvas: &mut Canvas, stage: &Stage, settings: &Settings) {
        if self.panel == Panel::None {
            return;
        }
        let s = stage.s;
        canvas.bar(Vec2::ZERO, vec2(stage.w, stage.h), [0.0, 0.0, 0.0, 0.35]);
        let (low, high) = self.overlay_box(stage);
        glass_panel(canvas, low, high, s);
        let right = high.x - 40.0 * s;
        canvas.weight = 0.16;
        let title = match self.panel {
            Panel::Modes => "مودهای بازی",
            Panel::Specs => "مشخصات کامل",
            _ => "تنظیمات",
        };
        canvas.text(
            vec2(right, low.y + 26.0 * s),
            32.0 * s,
            Align::Right,
            WHITE,
            title,
        );
        canvas.bar(
            vec2(right - 200.0 * s, low.y + 76.0 * s),
            vec2(right, low.y + 78.0 * s),
            GOLD,
        );
        canvas.weight = 0.13;
        match self.panel {
            Panel::Modes => {
                for (i, mode) in MODES.iter().enumerate() {
                    let y = low.y + 100.0 * s + i as f32 * 62.0 * s;
                    let active = *mode == settings.mission.mode;
                    if active {
                        canvas.bar(
                            vec2(low.x + 24.0 * s, y - 8.0 * s),
                            vec2(high.x - 24.0 * s, y + 44.0 * s),
                            [1.0, 0.76, 0.36, 0.16],
                        );
                    }
                    canvas.text(
                        vec2(right, y),
                        24.0 * s,
                        Align::Right,
                        if active { GOLD } else { WHITE },
                        mode.name(),
                    );
                }
            }
            Panel::Specs => {
                let plane = &FLEET[self.hangar];
                canvas.text(
                    vec2(low.x + 40.0 * s, low.y + 32.0 * s),
                    22.0 * s,
                    Align::Left,
                    GOLD,
                    plane.persian,
                );
                let kmh = plane.max_mach * 1_225.0;
                let rows = [
                    ("کشور سازنده", plane.country.to_owned()),
                    ("کلاس", plane.class.to_owned()),
                    (
                        "سرعت بیشینه",
                        format!(
                            "ماخ {:.1} • {} کیلومتر/ساعت",
                            plane.max_mach,
                            persian_number(kmh.round() as usize)
                        ),
                    ),
                    (
                        "سقف پرواز",
                        format!("{} متر", persian_number(plane.ceiling as usize)),
                    ),
                    ("موتورها", plane.engines.to_owned()),
                    ("تسلیحات", plane.weapons.to_owned()),
                    (
                        "وزن خالی",
                        format!("{} کیلوگرم", persian_number(plane.mass as usize)),
                    ),
                    (
                        "رانش بیشینه",
                        format!(
                            "{} کیلونیوتن",
                            persian_number((plane.thrust / 1000.0).round() as usize)
                        ),
                    ),
                    (
                        "سوخت داخلی",
                        format!("{} کیلوگرم", persian_number(plane.fuel as usize)),
                    ),
                    ("حد بار", format!("{:.1} g", plane.max_g)),
                ];
                for (i, (label, value)) in rows.iter().enumerate() {
                    let y = low.y + 104.0 * s + i as f32 * 50.0 * s;
                    canvas.text(vec2(right, y), 19.0 * s, Align::Right, MUTED, label);
                    canvas.text(
                        vec2(low.x + 40.0 * s, y),
                        19.0 * s,
                        Align::Left,
                        WHITE,
                        value,
                    );
                }
            }
            Panel::Settings => {
                let rows = self.items(settings);
                for (i, (label, value, _)) in rows.iter().enumerate() {
                    let y = low.y + 104.0 * s + i as f32 * 54.0 * s;
                    let active = i == self.selected;
                    canvas.text(
                        vec2(right, y),
                        22.0 * s,
                        Align::Right,
                        if active { GOLD } else { WHITE },
                        label,
                    );
                    if !value.is_empty() {
                        canvas.text(
                            vec2(low.x + 40.0 * s, y),
                            20.0 * s,
                            Align::Left,
                            WHITE,
                            value,
                        );
                    }
                }
            }
            Panel::None => {}
        }
    }
}

impl Screen {
    fn draw_mode_info(&self, canvas: &mut Canvas, stage: &Stage, settings: &Settings) {
        let s = stage.s;
        let right = stage.w - 70.0 * s - stage.inset;
        let mut y = 190.0 * s + stage.top;
        canvas.shadow = 0.7;
        canvas.weight = 0.13;
        canvas.text(
            vec2(right, y),
            20.0 * s,
            Align::Right,
            GOLD_SOFT,
            "مود انتخاب‌شده",
        );
        y += 44.0 * s;
        canvas.weight = 0.17;
        canvas.text(
            vec2(right, y),
            56.0 * s,
            Align::Right,
            WHITE,
            settings.mission.mode.name(),
        );
        y += 84.0 * s;
        canvas.bar(vec2(right - 420.0 * s, y), vec2(right, y + 2.0 * s), GOLD);
        y += 30.0 * s;
        canvas.weight = 0.13;
        canvas.text(
            vec2(right, y),
            22.0 * s,
            Align::Right,
            MUTED,
            settings.mission.mode.note(),
        );
        y += 50.0 * s;
        let aircraft = aircraft_label(&settings.mission);
        canvas.text(
            vec2(right, y),
            22.0 * s,
            Align::Right,
            WHITE,
            &format!("هواپیما: {aircraft}"),
        );
        canvas.shadow = 0.0;
    }

    fn draw_style(&self, canvas: &mut Canvas, size: (u32, u32), settings: &Settings) {
        let extent = vec2(size.0 as f32, size.1 as f32);
        let stage = Stage::new(self, extent);
        self.draw_showcase_chrome(canvas, &stage);
        if self.page == Page::Hangar {
            self.draw_hero_info(canvas, &stage, self.hangar.min(FLEET.len() - 1));
            self.draw_carousel(canvas, &stage, settings, false);
        } else {
            self.draw_mode_info(canvas, &stage, settings);
            self.draw_carousel(canvas, &stage, settings, true);
        }
        self.draw_panel(canvas, &stage, settings);
    }

    /// Input on the cinematic hangar and main menu.
    fn update_style(
        &mut self,
        menu: Menu,
        pointer: Option<Vec2>,
        click: bool,
        size: Vec2,
        settings: &Settings,
    ) -> Option<(Choice, i32)> {
        let stage = Stage::new(self, size);
        let hangar = self.page == Page::Hangar;
        if self.panel != Panel::None {
            if menu.back {
                self.panel = Panel::None;
                return None;
            }
            if click {
                if let Some(p) = pointer {
                    let (low, high) = self.overlay_box(&stage);
                    if self.panel == Panel::Modes {
                        for (i, _) in MODES.iter().enumerate() {
                            let y = low.y + 100.0 * stage.s + i as f32 * 62.0 * stage.s;
                            if p.x >= low.x
                                && p.x <= high.x
                                && p.y >= y - 8.0 * stage.s
                                && p.y <= y + 44.0 * stage.s
                            {
                                self.panel = Panel::None;
                                let current = MODES
                                    .iter()
                                    .position(|m| *m == settings.mission.mode)
                                    .unwrap_or(0);
                                return Some((Choice::Mode, i as i32 - current as i32));
                            }
                        }
                    }
                    if !inside(p, low, high) {
                        self.panel = Panel::None;
                    }
                }
            }
            return None;
        }
        let count = if hangar { FLEET.len() } else { MODES.len() };
        let current = if hangar {
            self.hangar
        } else {
            MODES
                .iter()
                .position(|m| *m == settings.mission.mode)
                .unwrap_or(0)
        };
        let mut target = None;
        if menu.right || menu.down {
            target = Some((current + 1) % count);
        }
        if menu.left || menu.up {
            target = Some((current + count - 1) % count);
        }
        if menu.back && hangar {
            return Some((Choice::Back, 0));
        }
        if menu.accept {
            return Some(if hangar {
                (Choice::Fly, 0)
            } else {
                (Choice::Start, 1)
            });
        }
        if let Some(p) = pointer {
            if click {
                for (i, panel) in [(0, Panel::Modes), (1, Panel::Specs), (2, Panel::Settings)] {
                    let (low, high) = stage.utility(i);
                    if inside(p, low, high) {
                        if panel == Panel::Specs && !hangar {
                            self.page = Page::Hangar;
                            self.hangar = settings.mission.fleet().unwrap_or(self.hangar);
                            return Some((Choice::Show, 0));
                        }
                        self.panel = panel;
                        return None;
                    }
                }
                let (low, high) = stage.fly();
                if inside(p, low, high) {
                    return Some(if hangar {
                        (Choice::Fly, 0)
                    } else {
                        (Choice::Start, 1)
                    });
                }
                for (i, want_hangar) in [(0, true), (1, false)] {
                    let (low, high) = stage.tab(i);
                    let pad = Vec2::splat(6.0 * stage.s);
                    if inside(p, low - pad, high + pad) {
                        if want_hangar && !hangar {
                            self.page = Page::Hangar;
                            self.hangar = settings.mission.fleet().unwrap_or(self.hangar);
                            return Some((Choice::Show, 0));
                        } else if !want_hangar && hangar {
                            self.page = Page::Main;
                            return None;
                        }
                        return None;
                    }
                }
                let first = Self::carousel_first_for(current, count);
                for slot in 0..CARDS {
                    let index = first + slot;
                    if index >= count {
                        continue;
                    }
                    let (low, high) = stage.card(slot);
                    if inside(p, low, high) {
                        target = Some(index);
                    }
                }
                // RTL carousel: left arrow (`false`, <) steps forward (+1); right arrow (`true`, >) steps back (-1).
                let arrow_pad = Vec2::splat(18.0 * stage.s);
                for (next, step) in [(false, 1usize), (true, count - 1)] {
                    let (low, high) = stage.arrow(next);
                    if inside(p, low - arrow_pad, high + arrow_pad) {
                        target = Some((current + step) % count);
                    }
                }
            }
        }
        let next = target?;
        if hangar {
            if next != self.hangar {
                self.hangar = next;
                return Some((Choice::Show, 0));
            }
            None
        } else if next != current {
            Some((Choice::Mode, next as i32 - current as i32))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Vec2 = vec2(1_920.0, 1_080.0);

    fn settings() -> Settings {
        Settings {
            difficulty: 1,
            scale: 1.0,
            mission: Mission::default(),
        }
    }

    #[test]
    fn a_flight_starts_from_the_main_menu() {
        let accept = Menu {
            accept: true,
            ..Menu::default()
        };
        let mut screen = Screen::new(Page::Main);
        assert_eq!(
            screen.update(accept, None, false, SIZE, &settings()),
            Some((Choice::Start, 1))
        );
        let fly = Screen::new(Page::Main).fly_centre(SIZE);
        let mut screen = Screen::new(Page::Main);
        assert_eq!(
            screen.update(Menu::default(), Some(fly), true, SIZE, &settings()),
            Some((Choice::Start, 1))
        );
    }

    #[test]
    fn carousel_arrows_step_one_by_one_and_tabs_switch_aircraft_and_modes() {
        let mut screen = Screen::new(Page::Main);
        let stage = Stage::new(&screen, SIZE);
        let settings = settings();
        // Left arrow (<) moves +1 deterministically from mode 0 to mode 1.
        let (ll, lh) = stage.arrow(false);
        assert_eq!(
            screen.update(Menu::default(), Some((ll + lh) * 0.5), true, SIZE, &settings),
            Some((Choice::Mode, 1))
        );
        // Tapping Aircraft tab opens Page::Hangar so player can switch all 34 aircraft.
        let (tl, th) = stage.tab(0);
        assert_eq!(
            screen.update(Menu::default(), Some((tl + th) * 0.5), true, SIZE, &settings),
            Some((Choice::Show, 0))
        );
        assert_eq!(screen.page, Page::Hangar);
        let before = screen.hangar;
        // Left arrow (<) steps aircraft +1; right arrow (>) steps aircraft -1 back.
        assert_eq!(
            screen.update(Menu::default(), Some((ll + lh) * 0.5), true, SIZE, &settings),
            Some((Choice::Show, 0))
        );
        assert_eq!(screen.hangar, (before + 1) % FLEET.len());
        let (rl, rh) = stage.arrow(true);
        assert_eq!(
            screen.update(Menu::default(), Some((rl + rh) * 0.5), true, SIZE, &settings),
            Some((Choice::Show, 0))
        );
        assert_eq!(screen.hangar, before);
        // Tapping Mode tab switches cleanly back to Page::Main.
        let (ml, mh) = stage.tab(1);
        assert_eq!(
            screen.update(Menu::default(), Some((ml + mh) * 0.5), true, SIZE, &settings),
            None
        );
        assert_eq!(screen.page, Page::Main);
    }

    #[test]
    fn arrows_step_through_the_modes() {
        let right = Menu {
            right: true,
            ..Menu::default()
        };
        let mut screen = Screen::new(Page::Main);
        assert_eq!(
            screen.update(right, None, false, SIZE, &settings()),
            Some((Choice::Mode, 1))
        );
    }

    #[test]
    fn settings_cycle() {
        let mut settings = settings();
        settings.adjust(Choice::Difficulty, 1);
        assert_eq!(settings.difficulty(), 0.95);
        for _ in 0..3 {
            assert!(!settings.adjust(Choice::Resolution, 1));
        }
        assert_eq!(settings.scale, 1.0);
        assert!(settings.adjust(Choice::Mode, 1));
        assert_eq!(settings.mission.mode, Mode::Open);
    }

    #[test]
    fn peaceful_modes_have_no_difficulty() {
        let screen = Screen::new(Page::Main);
        let mut settings = settings();
        let has = |settings: &Settings, wanted| {
            screen.items(settings).iter().any(|item| item.2 == wanted)
        };
        assert!(
            has(&settings, Choice::Difficulty)
                && has(&settings, Choice::Craft)
                && has(&settings, Choice::Hangar)
        );
        settings.adjust(Choice::Mode, 1);
        assert!(!has(&settings, Choice::Difficulty) && has(&settings, Choice::Craft));
    }

    #[test]
    fn everything_fits_on_the_screens() {
        for (size, touch) in [((1_920, 1_080), false), ((2_556, 1_179), true)] {
            let mut screen = Screen::new(Page::Main);
            if touch {
                let margin = 0.15;
                screen = screen.with_touch(Margins {
                    left: margin,
                    right: margin,
                    ..Margins::default()
                });
            }
            let extent = vec2(size.0 as f32, size.1 as f32);
            let last = screen.items(&settings()).len() - 1;
            let (low, item) = screen.place(last, extent);
            let bottom = (low + item) * screen.scale(extent).0;
            assert!(bottom.y < extent.y - 50.0, "{bottom} of {extent}");
        }
    }
}
