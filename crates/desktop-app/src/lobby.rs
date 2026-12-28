//! Screens for playing together on one Wi-Fi network, and the link behind them.

use std::hash::{BuildHasher, Hasher, RandomState};
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Instant;

use flight_model::ControlInputs;
use glam::{Vec2, vec2};

use crate::commands::Menu;
use crate::game::Session;
use crate::lan::{
    End, GAME_PORT, Link, MOST_PLAYERS, Net, Platform, Room, State, Table, local_addresses,
};
use crate::menu::{Choice, Settings};
use crate::mission::{Mission, Mode, craft_name};
use crate::overlay::{AMBER, Align, BLUE, Canvas, Color, GREEN, Margins, RED, WHITE};
use crate::text::VERBATIM;

/// Names in the air to choose from.
const NAMES: [&str; 10] = [
    "عقاب",
    "شاهین",
    "سیمرغ",
    "تندر",
    "آذرخش",
    "توفان",
    "البرز",
    "دماوند",
    "زاگرس",
    "خلیج فارس",
];
const PAD: [&str; 12] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", ".", "0", "پاک"];
/// Widths of the action column and of the list, in units.
const ACTIONS: f32 = 600.0;
const LIST: f32 = 850.0;
/// Rooms that fit on the screen.
const MOST_ROOMS: usize = 6;

/// What the app has to do after an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Begin the flight.
    Fly,
    /// Show the main menu again.
    Close,
    /// The flight behind the menu has changed.
    Preview,
}

/// What a button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Host,
    Address,
    Name,
    Set(Choice),
    Close,
    Join(usize),
    Key(usize),
    Connect,
    Back,
    Fly,
    Leave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    /// Rooms nearby and the way to a new one.
    Home,
    /// Typing the address of a host.
    Address,
    /// Players who wait for the flight.
    Room,
}

struct Button {
    low: Vec2,
    high: Vec2,
    act: Act,
    label: String,
    value: String,
}

impl Button {
    fn adjusts(&self) -> bool {
        matches!(self.act, Act::Name | Act::Set(_))
    }
}

/// Multiplayer from the menu to the end of the flight.
#[derive(Debug)]
pub(crate) struct Lobby {
    /// Whether these screens cover the main menu.
    pub(crate) open: bool,
    link: Option<Link>,
    page: Page,
    selected: usize,
    name: usize,
    /// Address that the player types.
    typed: String,
    notice: Option<(String, Color)>,
    clock: Instant,
    own: Vec<Ipv4Addr>,
    nonce: u32,
    /// Whether this player has taken off since the host began.
    flying: bool,
    margins: Option<Margins>,
}

fn random() -> u32 {
    RandomState::new().build_hasher().finish() as u32
}

/// Text that keeps the Latin digits of an address.
fn address(ip: impl std::fmt::Display) -> String {
    format!("{VERBATIM}{ip}")
}

impl Lobby {
    /// Nothing is opened on the network before [`Self::enter`].
    pub(crate) fn new() -> Self {
        let nonce = random();
        Self {
            open: false,
            link: None,
            page: Page::Home,
            selected: 0,
            name: nonce as usize % NAMES.len(),
            typed: String::new(),
            notice: None,
            clock: Instant::now(),
            own: Vec::new(),
            nonce,
            flying: false,
            margins: None,
        }
    }

    /// Larger buttons, clear of the notch.
    pub(crate) fn set_touch(&mut self, margins: Margins) {
        self.margins = Some(margins);
    }

    fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64()
    }

    /// Opens the first screen and starts to look for rooms.
    pub(crate) fn enter(&mut self) {
        self.open = true;
        self.notice = None;
        self.search();
    }

    fn search(&mut self) {
        self.link = None;
        self.flying = false;
        self.page = Page::Home;
        self.selected = 0;
        self.own = local_addresses();
        match Link::search(&Net::local()) {
            Ok(link) => self.link = Some(link),
            Err(error) => self.fail("جست‌وجو در شبکه ممکن نشد", &error),
        }
    }

    fn fail(&mut self, what: &str, error: &std::io::Error) {
        crate::log(&format!("network: {error}"));
        self.notice = Some((what.to_owned(), RED));
    }

    /// Leaves the room and closes the screens.
    pub(crate) fn leave(&mut self) {
        self.link = None;
        self.open = false;
        self.flying = false;
    }

    fn table(&self) -> Option<&Table> {
        self.link.as_ref().and_then(Link::table)
    }

    /// Whether the player is in a room with an open link.
    pub(crate) fn is_online(&self) -> bool {
        self.table().is_some()
    }

    fn is_host(&self) -> bool {
        matches!(self.link, Some(Link::Host(_)))
    }

    /// The flight of the room, or the own choice without one.
    fn mission(&self, settings: &Settings) -> Mission {
        match self.table() {
            // Everybody picks an aircraft where the mode leaves the choice.
            Some(table) => Mission {
                craft: settings.mission.craft,
                ..table.mission
            },
            None => settings.mission,
        }
    }

    /// Starts the chosen flight, beside the friends if there are any.
    pub(crate) fn launch(&mut self, settings: &Settings, seed: u32) -> Session {
        let mission = self.mission(settings);
        let slot = self
            .table()
            .map_or(0.0, |table| f64::from(table.id % MOST_PLAYERS as u8));
        self.open = false;
        self.flying = self.is_online();
        Session::launch_beside(&mission, seed, settings.difficulty(), slot)
    }

    fn join(&mut self, host: SocketAddr) {
        self.nonce = self.nonce.wrapping_add(1);
        match Link::join(&Net::local(), NAMES[self.name], host, self.nonce) {
            Ok(link) => {
                self.link = Some(link);
                self.page = Page::Room;
                self.selected = 0;
                self.notice = None;
            }
            Err(error) => self.fail("اتصال ممکن نشد", &error),
        }
    }

    fn host(&mut self, mission: Mission) {
        // The search uses other ports, so it may go on until the room is open.
        match Link::host(&Net::local(), NAMES[self.name], mission) {
            Ok(link) => {
                self.link = Some(link);
                self.page = Page::Room;
                self.selected = 0;
                self.notice = None;
                self.own = local_addresses();
            }
            Err(error) => {
                let what = "درگاه بازی آزاد نیست؛ شاید بازی دیگری باز است";
                self.fail(what, &error);
            }
        }
    }

    /// Keeps the link alive; call it in every frame, also during the flight.
    pub(crate) fn poll(&mut self) {
        let now = self.now();
        let end = self.link.as_mut().and_then(|link| link.update(now));
        let Some(end) = end else {
            return;
        };
        let text = match end {
            End::NoAnswer => "میزبان پاسخ نداد؛ نشانی و وای‌فای را بررسی کنید",
            End::Full => "این اتاق پر است",
            End::Closed => "میزبان اتاق را بست",
            End::Lost => "ارتباط با میزبان قطع شد",
        };
        if self.open {
            self.search();
        } else {
            // The flight goes on alone.
            self.link = None;
            self.flying = false;
        }
        self.notice = Some((text.to_owned(), AMBER));
    }

    /// Tells the others about the own flight and shows theirs in the session.
    pub(crate) fn exchange(&mut self, session: &mut Session, paused: bool, dt: f64) {
        if !self.open {
            if let Some((text, _)) = self.notice.take() {
                session.tell(&text);
            }
        }
        let now = self.now();
        if self.flying {
            if let Some(link) = &mut self.link {
                link.share(&session.state(paused), now);
            }
        }
        let states: Vec<(u8, &str, State)> = match self.table() {
            Some(table) if self.flying => table
                .friends
                .iter()
                .filter_map(|friend| {
                    let state = friend.state(now)?;
                    Some((friend.member.id, friend.member.name.as_str(), state))
                })
                .collect(),
            _ => Vec::new(),
        };
        session.friends.follow(&states, dt);
    }

    /// Pixels per unit, size in units, and the left edge of the content.
    fn scale(&self, size: Vec2) -> (f32, Vec2, f32) {
        let zoom = if self.margins.is_some() { 1.25 } else { 1.0 };
        let s = (size.y / 1_080.0 * zoom).min(size.x / 1_640.0);
        let units = size / s;
        let (left, right) = self
            .margins
            .map_or((0.0, 0.0), |m| (m.left * units.y, m.right * units.y));
        let room = units.x - left - right;
        (s, units, left + (room - ACTIONS - LIST - 40.0) * 0.5)
    }

    fn rooms(&self) -> &[Room] {
        match &self.link {
            Some(Link::Search(search)) => &search.rooms,
            _ => &[],
        }
    }

    /// Every button on the screen, with its place in units.
    fn buttons(&self, size: Vec2, settings: &Settings) -> Vec<Button> {
        let (_, _, left) = self.scale(size);
        let mut actions: Vec<(Act, &str, String)> = Vec::new();
        let plain = |act, label| (act, label, String::new());
        let mission = self.mission(settings);
        let craft = || {
            let name = craft_name(mission.craft).to_owned();
            (Act::Set(Choice::Craft), "هواپیمای من", name)
        };
        let flight = |actions: &mut Vec<(Act, &str, String)>| {
            let set = Act::Set;
            let mode = mission.mode.name().to_owned();
            actions.push((set(Choice::Mode), "نوع پرواز", mode));
            if mission.mode == Mode::Open {
                actions.push(craft());
            }
            if !mission.in_orbit() {
                let name = mission.airport().name.to_owned();
                actions.push((set(Choice::Airport), "فرودگاه", name));
            }
            let origin = mission.origin().to_owned();
            actions.push((set(Choice::Origin), "شروع از", origin));
        };
        match self.page {
            Page::Home => {
                actions.push(plain(Act::Host, "میزبانی بازی"));
                actions.push(plain(Act::Address, "اتصال با نشانی IP"));
                actions.push((Act::Name, "نام خلبان", NAMES[self.name].to_owned()));
                flight(&mut actions);
                actions.push(plain(Act::Close, "بازگشت به منو"));
            }
            Page::Address => {
                actions.push(plain(Act::Connect, "اتصال"));
                actions.push(plain(Act::Back, "بازگشت"));
            }
            Page::Room if self.is_host() => {
                actions.push(plain(Act::Fly, "شروع پرواز"));
                flight(&mut actions);
                actions.push(plain(Act::Leave, "بستن اتاق"));
            }
            Page::Room => {
                if mission.mode == Mode::Open && self.has_joined() {
                    actions.push(craft());
                }
                actions.push(plain(Act::Leave, "خروج از اتاق"));
            }
        }
        let corner = left + LIST + 40.0;
        let row = |x: f32, wide: f32, index: usize, high: f32, gap: f32, top: f32| {
            let low = vec2(x, top + index as f32 * (high + gap));
            (low, low + vec2(wide, high))
        };
        let mut out: Vec<Button> = actions
            .into_iter()
            .enumerate()
            .map(|(index, (act, label, value))| {
                let (low, high) = row(corner, ACTIONS, index, 58.0, 10.0, 206.0);
                Button {
                    low,
                    high,
                    act,
                    label: label.to_owned(),
                    value,
                }
            })
            .collect();
        match self.page {
            Page::Home => {
                for (index, room) in self.rooms().iter().take(MOST_ROOMS).enumerate() {
                    let (low, high) = row(left + 24.0, LIST - 48.0, index, 72.0, 8.0, 276.0);
                    out.push(Button {
                        low,
                        high,
                        act: Act::Join(index),
                        label: format!("اتاق {}", room.name),
                        value: room.details(),
                    });
                }
            }
            Page::Address => {
                for (index, key) in PAD.iter().enumerate() {
                    let cell = vec2((index % 3) as f32, (index / 3) as f32);
                    let low = vec2(left + 200.0, 390.0) + cell * vec2(155.0, 88.0);
                    out.push(Button {
                        low,
                        high: low + vec2(140.0, 76.0),
                        act: Act::Key(index),
                        label: (*key).to_owned(),
                        value: String::new(),
                    });
                }
            }
            Page::Room => {}
        }
        out
    }

    fn has_joined(&self) -> bool {
        match &self.link {
            Some(Link::Guest(guest)) => guest.joined,
            _ => self.is_host(),
        }
    }

    fn type_key(&mut self, key: char) {
        match key {
            '0'..='9' | '.' if self.typed.len() < 15 => self.typed.push(key),
            '\u{8}' => {
                self.typed.pop();
            }
            _ => {}
        }
    }

    /// Handles input; `typed` holds digits, dots and backspaces.
    pub(crate) fn update(
        &mut self,
        menu: Menu,
        typed: &str,
        (pointer, click): (Option<Vec2>, bool),
        size: Vec2,
        settings: &mut Settings,
    ) -> Option<Outcome> {
        if let Some(Link::Host(host)) = &mut self.link {
            host.set_mission(settings.mission);
        }
        // A guest takes off as soon as the host does.
        if !self.is_host() && self.has_joined() && self.table().is_some_and(|t| t.started) {
            return Some(Outcome::Fly);
        }
        if self.page == Page::Address {
            typed.chars().for_each(|key| self.type_key(key));
        }
        let buttons = self.buttons(size, settings);
        let count = buttons.len();
        self.selected = self.selected.min(count - 1);
        if menu.down {
            self.selected = (self.selected + 1) % count;
        }
        if menu.up {
            self.selected = (self.selected + count - 1) % count;
        }
        let s = self.scale(size).0;
        let hovered = pointer.and_then(|p| {
            let p = p / s;
            buttons
                .iter()
                .position(|b| p.cmpge(b.low).all() && p.cmple(b.high).all())
        });
        if let Some(index) = hovered {
            self.selected = index;
        }
        let button = &buttons[self.selected];
        if button.adjusts() && (menu.left || menu.right) {
            return self.act(button.act, if menu.left { 1 } else { -1 }, settings);
        }
        if menu.back {
            let act = match self.page {
                Page::Home => Act::Close,
                Page::Address => Act::Back,
                Page::Room => Act::Leave,
            };
            return self.act(act, 1, settings);
        }
        if menu.accept || (click && hovered.is_some()) {
            return self.act(button.act, 1, settings);
        }
        None
    }

    fn act(&mut self, act: Act, by: i32, settings: &mut Settings) -> Option<Outcome> {
        match act {
            Act::Host => self.host(settings.mission),
            Act::Address => {
                self.page = Page::Address;
                self.selected = 0;
                self.notice = None;
                // Most of the address is that of the own network.
                if let (true, Some(own)) = (self.typed.is_empty(), self.own.first()) {
                    let [a, b, c, _] = own.octets();
                    self.typed = format!("{a}.{b}.{c}.");
                }
            }
            Act::Name => {
                let count = NAMES.len() as i32;
                self.name = (self.name as i32 + by).rem_euclid(count) as usize;
            }
            Act::Set(choice) => {
                let changed = settings.adjust(choice, by);
                return changed.then_some(Outcome::Preview);
            }
            Act::Close => {
                self.leave();
                return Some(Outcome::Close);
            }
            Act::Join(index) => {
                if let Some(room) = self.rooms().get(index) {
                    let address = room.address;
                    self.join(address);
                }
            }
            Act::Key(index) => {
                let key = PAD[index].chars().next().filter(char::is_ascii);
                self.type_key(key.unwrap_or('\u{8}'));
            }
            Act::Connect => match self.typed.parse::<Ipv4Addr>() {
                Ok(ip) => self.join(SocketAddr::from((ip, GAME_PORT))),
                Err(_) => {
                    let text = "نشانی کامل نیست؛ مانند ".to_owned() + &address("192.168.1.10");
                    self.notice = Some((text, AMBER));
                }
            },
            Act::Back | Act::Leave => {
                self.notice = None;
                self.search();
            }
            Act::Fly => {
                if let Some(Link::Host(host)) = &mut self.link {
                    host.start();
                }
                return Some(Outcome::Fly);
            }
        }
        None
    }

    pub(crate) fn draw(&self, canvas: &mut Canvas, size: (u32, u32), settings: &Settings) {
        const FAINT: Color = [0.80, 0.88, 1.0, 0.78];
        let extent = vec2(size.0 as f32, size.1 as f32);
        let (s, units, left) = self.scale(extent);
        let right = left + LIST + 40.0 + ACTIONS;
        canvas.bar(Vec2::ZERO, extent, [0.0, 0.010, 0.026, 0.66]);
        let write = |canvas: &mut Canvas, at: Vec2, high: f32, align, color, text: &str| {
            canvas.text(at * s, high * s, align, color, text);
        };
        canvas.weight = 0.15;
        let title = "بازی گروهی روی وای‌فای";
        write(canvas, vec2(right, 58.0), 38.0, Align::Right, WHITE, title);
        canvas.weight = 0.13;
        canvas.bar(
            vec2(right - 140.0, 128.0) * s,
            vec2(right, 132.0) * s,
            AMBER,
        );
        let note = match self.page {
            Page::Home => "با دوستانی که به همین وای‌فای وصل‌اند پرواز کنید؛ اینترنت لازم نیست",
            Page::Address => "نشانی را میزبان در صفحهٔ اتاق خود می‌بیند",
            Page::Room if self.is_host() => "وقتی همه آمدند، پرواز را شروع کنید",
            Page::Room if self.has_joined() => "پرواز با میزبان شروع می‌شود",
            Page::Room => "در حال اتصال به میزبان",
        };
        write(canvas, vec2(right, 154.0), 17.0, Align::Right, FAINT, note);
        if self.page != Page::Address {
            let own = match self.own.first() {
                Some(own) => format!("نشانی این دستگاه: {}", address(own)),
                None => "این دستگاه به شبکه‌ای وصل نیست".to_owned(),
            };
            write(canvas, vec2(left, 154.0), 17.0, Align::Left, FAINT, &own);
        }

        let low = vec2(left, 206.0);
        let high = vec2(left + LIST, 206.0 + 598.0);
        canvas.bar(low * s, high * s, [0.0, 0.016, 0.04, 0.58]);
        canvas.frame(low * s, high * s, 1.4 * s, [0.6, 0.75, 1.0, 0.18]);
        let head = vec2(high.x - 28.0, low.y + 24.0);
        let tail = vec2(low.x + 28.0, low.y + 26.0);
        match self.page {
            Page::Home => self.draw_rooms(canvas, s, (head, tail, low, high)),
            Page::Address => {
                write(canvas, head, 20.0, Align::Right, BLUE, "نشانی میزبان");
                let field = (vec2(low.x + 200.0, 282.0), vec2(low.x + 650.0, 362.0));
                canvas.bar(field.0 * s, field.1 * s, [0.6, 0.75, 1.0, 0.07]);
                canvas.frame(field.0 * s, field.1 * s, 1.8 * s, AMBER);
                let blink = self.now() % 1.0 < 0.55;
                let text = address(&self.typed) + if blink { "_" } else { "" };
                let at = vec2(field.0.x + 28.0, 306.0);
                write(canvas, at, 30.0, Align::Left, WHITE, &text);
            }
            Page::Room => self.draw_players(canvas, s, (head, tail, low, high)),
        }

        for (index, button) in self.buttons(extent, settings).iter().enumerate() {
            self.draw_button(canvas, s, button, index == self.selected);
        }
        if let Some((text, color)) = &self.notice {
            let at = vec2(right, units.y - 46.0);
            write(canvas, at, 18.0, Align::Right, *color, text);
        }
    }

    fn draw_button(&self, canvas: &mut Canvas, s: f32, button: &Button, active: bool) {
        const FAINT: Color = [0.80, 0.88, 1.0, 0.78];
        let (low, high) = (button.low, button.high);
        let color = if active { AMBER } else { WHITE };
        let back = if active {
            [1.0, 0.66, 0.2, 0.17]
        } else {
            [0.6, 0.75, 1.0, 0.07]
        };
        canvas.bar(low * s, high * s, back);
        let middle = (low + high) * 0.5;
        if matches!(button.act, Act::Key(_)) {
            let at = vec2(middle.x, middle.y - 12.0) * s;
            // The same digits as in the field above.
            let label = address(&button.label);
            canvas.text(at, 24.0 * s, Align::Centre, color, &label);
            return;
        }
        if active {
            canvas.bar(vec2(high.x - 5.0, low.y) * s, high * s, AMBER);
        }
        let main = matches!(button.act, Act::Host | Act::Fly | Act::Connect);
        canvas.weight = if button.adjusts() { 0.13 } else { 0.15 };
        let label = if main && !active { GREEN } else { color };
        let at = vec2(high.x - 24.0, middle.y - 10.0) * s;
        canvas.text(at, 20.0 * s, Align::Right, label, &button.label);
        canvas.weight = 0.13;
        if button.adjusts() {
            let centre = low.x + 190.0;
            let at = vec2(centre, middle.y - 9.0) * s;
            canvas.text(at, 17.0 * s, Align::Centre, color, &button.value);
            for side in [-1.0, 1.0] {
                let tip = vec2(centre + side * 170.0, middle.y);
                let back = vec2(-side * 9.0, 9.0);
                let points = [tip + back, tip, tip + vec2(back.x, -back.y)].map(|p| p * s);
                canvas.path(&points, 2.4 * s, if active { AMBER } else { FAINT });
            }
        } else if !button.value.is_empty() {
            let at = vec2(low.x + 24.0, middle.y - 8.0) * s;
            canvas.text(at, 15.0 * s, Align::Left, FAINT, &button.value);
        }
    }

    fn draw_rooms(&self, canvas: &mut Canvas, s: f32, place: (Vec2, Vec2, Vec2, Vec2)) {
        let (head, tail, low, high) = place;
        const FAINT: Color = [0.80, 0.88, 1.0, 0.78];
        let title = "بازی‌های این شبکه";
        canvas.text(head * s, 20.0 * s, Align::Right, BLUE, title);
        let found = self.rooms().len();
        let dots = ".".repeat(1 + (self.now() * 2.0) as usize % 3);
        let state = if found == 0 {
            format!("در حال جست‌وجو{dots}")
        } else {
            format!("{found} اتاق پیدا شد")
        };
        canvas.text(tail * s, 16.0 * s, Align::Left, FAINT, &state);
        if found > 0 {
            return;
        }
        let permission = match Platform::current() {
            Platform::Ios => "اگر آیفون پرسید، دسترسی به شبکهٔ محلی را مجاز کنید",
            Platform::Windows => "اگر ویندوز پرسید، دسترسی بازی به شبکه را مجاز کنید",
            _ => "اگر دیوار آتش دارید، درگاه 47890 را برای UDP باز کنید",
        };
        let hints = [
            "هنوز اتاقی پیدا نشده است",
            "همهٔ دستگاه‌ها باید به یک وای‌فای وصل باشند",
            "VPN را خاموش کنید",
            permission,
            "یا نشانی میزبان را خودتان وارد کنید",
        ];
        for (row, hint) in hints.iter().enumerate() {
            let at = vec2((low.x + high.x) * 0.5, 392.0 + 52.0 * row as f32);
            let (tall, color) = if row == 0 {
                (22.0, WHITE)
            } else {
                (17.0, FAINT)
            };
            canvas.text(at * s, tall * s, Align::Centre, color, hint);
        }
    }

    fn draw_players(&self, canvas: &mut Canvas, s: f32, place: (Vec2, Vec2, Vec2, Vec2)) {
        const FAINT: Color = [0.80, 0.88, 1.0, 0.78];
        let (head, tail, low, high) = place;
        let Some(table) = self.table() else {
            return;
        };
        let count = table.members.len();
        let title = format!("خلبان‌ها: {count} از {MOST_PLAYERS}");
        canvas.text(head * s, 20.0 * s, Align::Right, BLUE, &title);
        let mode = table.mission.mode.name();
        if self.has_joined() {
            canvas.text(tail * s, 16.0 * s, Align::Left, FAINT, mode);
        }
        for (row, member) in table.members.iter().enumerate() {
            let top = 276.0 + 64.0 * row as f32;
            let (from, to) = (vec2(low.x + 24.0, top), vec2(high.x - 24.0, top + 56.0));
            canvas.bar(from * s, to * s, [0.6, 0.75, 1.0, 0.05]);
            let own = member.id == table.id;
            let mark = if own { GREEN } else { BLUE };
            canvas.bar(vec2(to.x - 5.0, from.y) * s, to * s, mark);
            let mut text = member.name.clone();
            if row == 0 {
                text += " (میزبان)";
            }
            if own {
                text += " (شما)";
            }
            let at = vec2(to.x - 24.0, top + 18.0);
            canvas.text(at * s, 20.0 * s, Align::Right, WHITE, &text);
            let at = vec2(from.x + 24.0, top + 20.0);
            let platform = member.platform.name();
            canvas.text(at * s, 16.0 * s, Align::Left, FAINT, platform);
        }
    }

    /// A lobby with made-up rooms or players, for screenshots.
    #[cfg(any(test, not(target_os = "ios")))]
    pub(crate) fn sample() -> Self {
        let mut lobby = Self::new();
        lobby.open = true;
        lobby.name = 0;
        lobby.own = vec![Ipv4Addr::new(192, 168, 1, 23)];
        lobby.link = Some(Link::sample());
        lobby
    }
}

impl Room {
    /// One line about the room.
    fn details(&self) -> String {
        let (mode, platform) = (self.mission.mode.name(), self.platform.name());
        let state = if self.started {
            " • در پرواز"
        } else {
            ""
        };
        let (players, ip) = (self.players, address(self.address.ip()));
        format!("{mode} • {platform} • {players} از {MOST_PLAYERS}{state} • {ip}")
    }
}

impl Session {
    /// What the others need to know about the own aircraft.
    pub(crate) fn state(&self, paused: bool) -> State {
        let player = self.world.player();
        let mut flight = *player.state();
        if paused {
            // The others must not see the aircraft fly on.
            flight.velocity = glam::DVec3::ZERO;
        }
        State {
            craft: player.craft,
            flight,
            controls: ControlInputs {
                gear: f64::from(u8::from(player.gear.extension() > 0.5)),
                ..player.controls
            }
            .sanitized(),
            alive: player.is_alive(),
            gun: player.gun.is_firing(),
            paused,
            missiles: self.fired.0,
            flares: self.fired.1,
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

    fn click(lobby: &mut Lobby, act: Act, settings: &mut Settings) -> Option<Outcome> {
        let s = lobby.scale(SIZE).0;
        let buttons = lobby.buttons(SIZE, settings);
        let button = buttons.iter().find(|b| b.act == act).expect("a button");
        let at = (button.low + button.high) * 0.5 * s;
        lobby.update(Menu::default(), "", (Some(at), true), SIZE, settings)
    }

    #[test]
    fn every_page_fits_on_computers_phones_and_tablets() {
        let settings = settings();
        for (size, notch) in [
            ((1_920, 1_080), None),
            ((1_366, 768), None),
            ((2_556, 1_179), Some(0.15)),
            ((1_334, 750), Some(0.0)),
            ((2_732, 2_048), Some(0.0)),
        ] {
            for page in [Page::Home, Page::Address, Page::Room] {
                let mut lobby = Lobby::sample();
                lobby.page = page;
                if let Some(notch) = notch {
                    lobby.set_touch(Margins {
                        left: notch,
                        right: notch,
                        ..Margins::default()
                    });
                }
                let extent = vec2(size.0 as f32, size.1 as f32);
                let (s, units, left) = lobby.scale(extent);
                let least = vec2(notch.unwrap_or(0.0) * extent.y, 0.0);
                let most = extent - least;
                assert!(left * s >= least.x, "{size:?}");
                assert!((206.0 + 598.0) * s < most.y - 50.0 * s, "{units}");
                let buttons = lobby.buttons(extent, &settings);
                for (index, a) in buttons.iter().enumerate() {
                    assert!((a.low * s).cmpge(least).all(), "{size:?} {}", a.label);
                    assert!((a.high * s).cmple(most).all(), "{size:?} {}", a.label);
                    for b in &buttons[..index] {
                        let apart = a.low.cmpge(b.high).any() || b.low.cmpge(a.high).any();
                        assert!(apart, "{} covers {}", a.label, b.label);
                    }
                }
                let mut canvas = Canvas::new();
                lobby.draw(&mut canvas, size, &settings);
                assert!(canvas.vertices().len() > 300);
            }
        }
    }

    #[test]
    fn an_address_can_be_typed_and_tapped() {
        let (mut lobby, mut settings) = (Lobby::sample(), settings());
        assert_eq!(click(&mut lobby, Act::Address, &mut settings), None);
        assert_eq!(lobby.typed, "192.168.1.", "the own network is given");
        let none = (None, false);
        let _ = lobby.update(Menu::default(), "7x\u{8}4", none, SIZE, &mut settings);
        let _ = click(&mut lobby, Act::Key(10), &mut settings);
        assert_eq!(lobby.typed, "192.168.1.40");
        let _ = click(&mut lobby, Act::Key(11), &mut settings);
        lobby.typed.push_str("..");
        let _ = click(&mut lobby, Act::Connect, &mut settings);
        assert!(lobby.notice.is_some() && lobby.page == Page::Address);
    }

    #[test]
    fn friends_start_side_by_side_and_see_each_other() {
        // Two players on the loopback device, with everything in between.
        let mut settings = settings();
        settings.mission.mode = Mode::Open;
        let mut players = [Lobby::sample(), Lobby::sample()];
        let [host, guest] = Link::pair("عقاب", "شاهین", settings.mission);
        players[0].link = Some(host);
        players[1].link = Some(guest);
        players[1].page = Page::Room;
        players[0].page = Page::Room;
        let begun = Instant::now();
        let mut sessions: [Option<Session>; 2] = [None, None];
        let mut synth = audio::Synth::new(48_000.0);
        let mut met = false;
        while !met {
            assert!(begun.elapsed().as_secs() < 20, "they never met");
            for (index, lobby) in players.iter_mut().enumerate() {
                lobby.poll();
                if let Some(session) = &mut sessions[index] {
                    session.update(&Default::default(), 0.005, &mut synth);
                    lobby.exchange(session, false, 0.005);
                    continue;
                }
                let ready = lobby.table().is_some_and(|t| t.members.len() == 2);
                let none = Menu::default();
                let outcome = if index == 0 && ready {
                    lobby.act(Act::Fly, 1, &mut settings)
                } else {
                    lobby.update(none, "", (None, false), SIZE, &mut settings)
                };
                if outcome == Some(Outcome::Fly) {
                    sessions[index] = Some(lobby.launch(&settings, 1));
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            met = sessions
                .iter()
                .all(|s| s.as_ref().is_some_and(|s| s.friends.list.len() == 1));
        }
        let [Some(a), Some(b)] = &sessions else {
            panic!("two flights");
        };
        let place = |s: &Session| s.world.player().state().position;
        assert!((place(a).distance(place(b)) - 70.0).abs() < 5.0);
        let seen = a.friends.list[0].jet.state().position;
        assert!(seen.distance(place(b)) < 1.0, "in the right place");
        assert_eq!(a.friends.list[0].name, "شاهین");
        let models = a.frame((1_280, 720), true).draws.len();
        assert!(models >= 2, "both aircraft are drawn");

        // The host goes away; the guest flies on and hears about it.
        drop(players[0].link.take());
        let session = sessions[1].as_mut().expect("a flight");
        while players[1].is_online() {
            assert!(begun.elapsed().as_secs() < 20, "nobody said goodbye");
            players[1].poll();
        }
        players[1].exchange(session, false, 0.01);
        assert!(session.friends.list.is_empty());
        assert!(session.messages.iter().any(|m| m.text.contains("میزبان")));
    }
}
