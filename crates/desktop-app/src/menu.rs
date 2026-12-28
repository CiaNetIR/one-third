//! Main menu, pause menu and debriefing, in Persian and from right to left.

use glam::{Vec2, vec2};

use crate::commands::Menu;
use crate::mission::{Mission, Mode, aircraft_label};
use crate::overlay::{AMBER, Align, BLUE, Canvas, Color, GREEN, Margins, WHITE};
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
    /// Flies the highlighted hangar aircraft.
    Pick,
    /// Leaves the hangar.
    Back,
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

    /// Centre of the first item in pixels.
    #[cfg(test)]
    pub(crate) fn first_item(&self, size: Vec2) -> Vec2 {
        let (low, extent) = self.place(0, size);
        (low + extent * 0.5) * self.scale(size).0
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
        if self.page == Page::Hangar {
            return self.update_hangar(menu, pointer, click, size);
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
        if self.page == Page::Hangar {
            return self.draw_hangar(canvas, size, settings);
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
            vec2(edge - 3.0 * s, 0.0),
            vec2(edge, extent.y),
            [1.0, 0.66, 0.2, 0.55],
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

/// Rows of the hangar list that are visible at once.
const HANGAR_ROWS: usize = 12;

impl Screen {
    /// First visible row of the hangar list, so the highlight stays in view.
    fn hangar_first(&self) -> usize {
        let half = HANGAR_ROWS / 2;
        self.hangar
            .saturating_sub(half)
            .min(FLEET.len() - HANGAR_ROWS)
    }

    /// Rectangle of a visible hangar row, in menu units.
    fn hangar_row(&self, row: usize, size: Vec2) -> (Vec2, Vec2) {
        let right = self.scale(size).1;
        let top = if self.touch.is_some() { 150.0 } else { 190.0 };
        (
            vec2(right - 600.0, top + 50.0 * row as f32),
            vec2(600.0, 46.0),
        )
    }

    /// Buttons under the specification card: pick and back.
    fn hangar_button(&self, index: usize, size: Vec2) -> (Vec2, Vec2) {
        let right = self.scale(size).1;
        let top = if self.touch.is_some() { 800.0 } else { 880.0 };
        let x = right - 1_240.0 + index as f32 * 330.0;
        (vec2(x, top), vec2(310.0, 58.0))
    }

    fn update_hangar(
        &mut self,
        menu: Menu,
        pointer: Option<Vec2>,
        click: bool,
        size: Vec2,
    ) -> Option<(Choice, i32)> {
        let count = FLEET.len();
        if menu.down {
            self.hangar = (self.hangar + 1) % count;
        }
        if menu.up {
            self.hangar = (self.hangar + count - 1) % count;
        }
        if menu.back {
            return Some((Choice::Back, 0));
        }
        if let Some(p) = pointer {
            let p = p / self.scale(size).0;
            let first = self.hangar_first();
            for row in 0..HANGAR_ROWS {
                let (low, extent) = self.hangar_row(row, size);
                if p.cmpge(low).all() && p.cmple(low + extent).all() {
                    self.hangar = first + row;
                    if click {
                        return Some((Choice::Pick, 0));
                    }
                }
            }
            if click {
                for (index, choice) in [(0, Choice::Pick), (1, Choice::Back)] {
                    let (low, extent) = self.hangar_button(index, size);
                    if p.cmpge(low).all() && p.cmple(low + extent).all() {
                        return Some((choice, 0));
                    }
                }
            }
        }
        menu.accept.then_some((Choice::Pick, 0))
    }

    fn draw_hangar(&self, canvas: &mut Canvas, size: (u32, u32), settings: &Settings) {
        let extent = vec2(size.0 as f32, size.1 as f32);
        let (s, _) = self.scale(extent);
        let faint: Color = [0.80, 0.88, 1.0, 0.78];
        canvas.bar(Vec2::ZERO, extent, [0.0, 0.01, 0.03, 0.62]);
        let top = if self.touch.is_some() { 60.0 } else { 80.0 };
        let right = self.scale(extent).1;
        let at = |x: f32, y: f32| vec2(right - x, y) * s;
        canvas.weight = 0.15;
        canvas.text(
            at(0.0, top),
            44.0 * s,
            Align::Right,
            WHITE,
            "آشیانهٔ هواپیماها",
        );
        canvas.text(
            at(0.0, top + 58.0),
            18.0 * s,
            Align::Right,
            AMBER,
            "AIR DOMINION — فرمانروای آسمان  •  ۳۴ هواپیما",
        );
        // Small vector icons: a hangar roof and a jet silhouette.
        let icon = at(470.0, top + 10.0);
        let k = s;
        canvas.path(
            &[
                icon + vec2(0.0, 26.0) * k,
                icon + vec2(22.0, 0.0) * k,
                icon + vec2(44.0, 26.0) * k,
            ],
            3.0 * k,
            AMBER,
        );
        canvas.frame(
            icon + vec2(4.0, 26.0) * k,
            icon + vec2(40.0, 48.0) * k,
            3.0 * k,
            AMBER,
        );

        let first = self.hangar_first();
        for row in 0..HANGAR_ROWS {
            let index = first + row;
            let plane = &FLEET[index];
            let (low, ext) = self.hangar_row(row, extent);
            let high = low + ext;
            let active = index == self.hangar;
            canvas.bar(
                low * s,
                high * s,
                if active {
                    [1.0, 0.66, 0.2, 0.20]
                } else {
                    [0.6, 0.75, 1.0, 0.05]
                },
            );
            if active {
                canvas.bar(vec2(high.x - 5.0, low.y) * s, high * s, AMBER);
            }
            let y = (low.y + 11.0) * s;
            let color = if active { AMBER } else { WHITE };
            let number = persian_number(index + 1);
            canvas.weight = 0.13;
            canvas.text(
                vec2(high.x - 18.0, low.y + 11.0) * s,
                19.0 * s,
                Align::Right,
                color,
                &format!("{number}. {}", plane.persian),
            );
            let ready = plane.status == ModelStatus::Dedicated;
            let badge = plane.status.badge();
            let badge_color = if ready { GREEN } else { faint };
            canvas.text(
                vec2(low.x + 16.0, low.y + 12.0) * s,
                16.0 * s,
                Align::Left,
                badge_color,
                badge,
            );
            let _ = y;
        }

        // Specification card on the left.
        let plane = &FLEET[self.hangar];
        let card_right = right - 660.0;
        let card_left = card_right - 600.0;
        let card_top = if self.touch.is_some() { 150.0 } else { 190.0 };
        canvas.bar(
            vec2(card_left, card_top) * s,
            vec2(card_right, card_top + 620.0) * s,
            [0.02, 0.05, 0.10, 0.82],
        );
        canvas.frame(
            vec2(card_left, card_top) * s,
            vec2(card_right, card_top + 620.0) * s,
            2.0 * s,
            [1.0, 0.66, 0.2, 0.5],
        );
        let rx = (card_right - 28.0) * s;
        canvas.weight = 0.15;
        canvas.text(
            vec2(rx, (card_top + 22.0) * s),
            34.0 * s,
            Align::Right,
            WHITE,
            plane.persian,
        );
        canvas.text(
            vec2(rx, (card_top + 70.0) * s),
            20.0 * s,
            Align::Right,
            BLUE,
            plane.name,
        );
        let ready = plane.status == ModelStatus::Dedicated;
        canvas.text(
            vec2(rx, (card_top + 106.0) * s),
            20.0 * s,
            Align::Right,
            if ready { GREEN } else { AMBER },
            plane.status.badge(),
        );
        let kmh = plane.max_mach * 1_225.0;
        let rows = [
            ("کشور سازنده", plane.country.to_owned()),
            ("کلاس", plane.class.to_owned()),
            (
                "سرعت بیشینه",
                format!(
                    "ماخ {:.1}  (حدود {} کیلومتر بر ساعت)",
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
        canvas.weight = 0.13;
        for (i, (label, value)) in rows.iter().enumerate() {
            let y = (card_top + 160.0 + 45.0 * i as f32) * s;
            canvas.text(vec2(rx, y), 18.0 * s, Align::Right, faint, label);
            canvas.text(
                vec2((card_left + 26.0) * s, y),
                18.0 * s,
                Align::Left,
                WHITE,
                value,
            );
        }
        let chosen = settings.mission.fleet() == Some(self.hangar);
        for (index, label) in [
            (
                0,
                if chosen {
                    "انتخاب شده ✓"
                } else {
                    "انتخاب این هواپیما"
                },
            ),
            (1, "بازگشت به منو"),
        ] {
            let (low, ext) = self.hangar_button(index, extent);
            canvas.bar(
                low * s,
                (low + ext) * s,
                if index == 0 {
                    [1.0, 0.66, 0.2, 0.28]
                } else {
                    [0.6, 0.75, 1.0, 0.10]
                },
            );
            canvas.text(
                (low + ext * 0.5 + vec2(0.0, 15.0)) * s,
                21.0 * s,
                Align::Centre,
                WHITE,
                label,
            );
        }
        let brand = "ساخته‌شده توسط سیانت — cianet.ir  •  github.com/CiaNetIR/one-third";
        canvas.text(
            vec2(right * s, extent.y - 40.0 * s),
            14.0 * s,
            Align::Right,
            faint,
            brand,
        );
    }
}

/// Whole number in Persian digits, with thousands separators.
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
        let down = Menu {
            down: true,
            ..Menu::default()
        };
        let mut screen = Screen::new(Page::Main);
        let choice = screen.update(accept, None, false, SIZE, &settings());
        assert_eq!(choice, Some((Choice::Start, 1)));
        assert_eq!(screen.update(down, None, false, SIZE, &settings()), None);
        let choice = screen.update(accept, None, false, SIZE, &settings());
        assert_eq!(choice, Some((Choice::Lan, 1)));
        assert_eq!(screen.update(down, None, false, SIZE, &settings()), None);
        let left = Menu {
            left: true,
            ..Menu::default()
        };
        let choice = screen.update(left, None, false, SIZE, &settings());
        assert_eq!(choice, Some((Choice::Mode, 1)));
    }

    #[test]
    fn clicks_count_on_the_items_at_the_right() {
        let mut screen = Screen::new(Page::Main);
        let mut click = |at| {
            let menu = Menu::default();
            screen.update(menu, Some(at), true, SIZE, &settings())
        };
        assert_eq!(click(vec2(300.0, 420.0)), None);
        let first = Screen::new(Page::Main).first_item(SIZE);
        assert!(first.x > SIZE.x / 2.0, "the menu reads from the right");
        assert_eq!(click(first), Some((Choice::Start, 1)));
        assert_eq!(click(first + vec2(0.0, 66.0)), Some((Choice::Lan, 1)));
        assert_eq!(click(first + vec2(0.0, 132.0)), Some((Choice::Mode, 1)));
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
