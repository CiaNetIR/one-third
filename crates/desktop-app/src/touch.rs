//! The game for a touch screen: on-screen controls, mission flow and surface.
//!
//! A host app owns the window. It passes a surface and finger positions, calls
//! [`TouchGame::tick`] once per screen refresh and renders the shared [`Synth`].

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};

use aircraft_systems::Turbofan;
use audio::{Synth, SynthInput};
use glam::{Vec2, vec2};

use crate::commands::{Controls, Menu};
use crate::game::Session;
use crate::gpu::{open_device, plain_format, scaled};
use crate::lobby::{Lobby, Outcome};
use crate::menu::{Choice, Page, Screen, Settings};
use crate::mission::Mission;
use crate::overlay::{AMBER, Align, Canvas, Color, GREEN, Margins, RED, WHITE};
use crate::render::{Detail, Renderer};
use crate::splash::Splash;
use crate::{assets, log};

/// Most lines of the 3D picture; the overlay is always drawn at full size.
const MOST_LINES: f32 = 900.0;
const STICK_REACH: f32 = 150.0;
const LEVER: f32 = 480.0;

/// What a finger does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// It touched the screen.
    Down,
    /// It moved.
    Moved,
    /// It left the screen, or the system took it over.
    Up,
}

/// What the host should show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// The models still load; the game draws its title.
    Loading,
    /// The game draws.
    Running,
    /// The game cannot go on, for this reason.
    Failed(String),
}

/// Buttons on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    Gun,
    Missile,
    Flares,
    Target,
    Weapon,
    Brake,
    Left,
    Right,
    Gear,
    Flaps,
    Camera,
    Pause,
}

const KEYS: [(Key, &str); 12] = [
    (Key::Gun, "مسلسل"),
    (Key::Missile, "موشک"),
    (Key::Flares, "شراره"),
    (Key::Target, "هدف"),
    (Key::Weapon, "تعویض"),
    (Key::Brake, "ترمز"),
    (Key::Left, "<"),
    (Key::Right, ">"),
    (Key::Gear, "چرخ"),
    (Key::Flaps, "فلپ"),
    (Key::Camera, "دوربین"),
    (Key::Pause, "||"),
];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Hold {
    /// The stick, with the point where the thumb came down.
    Stick(Vec2),
    Lever,
    Key(Key),
    /// Turns the camera, from the last point.
    Look(Vec2),
}

/// Fingers and controls. Lengths are in units of which a phone is 1080 high.
#[derive(Debug, Clone)]
struct Pads {
    /// Screen size in units and pixels per unit.
    size: Vec2,
    unit: f32,
    /// Units that the notch and the rounded corners take on the left and right.
    insets: (f32, f32),
    fingers: Vec<(u64, Hold)>,
    pressed: Vec<Key>,
    stick: Vec2,
    yaw: f64,
    throttle: f32,
    look: Vec2,
}

impl Pads {
    fn new(size: (u32, u32), insets: (f32, f32)) -> Self {
        let size = vec2(size.0.max(1) as f32, size.1.max(1) as f32);
        // Squarer screens get smaller controls, so that both thumbs keep room.
        let unit = (size.y / 1_080.0).min(size.x / 1_760.0);
        Self {
            size: size / unit,
            unit,
            insets: (insets.0 / unit, insets.1 / unit),
            fingers: Vec::new(),
            pressed: Vec::new(),
            stick: Vec2::ZERO,
            yaw: 0.0,
            throttle: 0.0,
            look: Vec2::ZERO,
        }
    }

    fn margins(&self) -> Margins {
        Margins {
            left: self.insets.0 / self.size.y,
            right: self.insets.1 / self.size.y,
        }
    }

    /// Centre and radius of a button.
    fn place(&self, key: Key) -> (Vec2, f32) {
        let low = vec2(self.insets.0, self.size.y);
        let high = vec2(self.size.x - self.insets.1, self.size.y);
        let top = vec2(high.x, 0.0);
        let (corner, x, y, radius) = match key {
            Key::Gun => (high, -320.0, -190.0, 104.0),
            Key::Missile => (high, -550.0, -150.0, 88.0),
            Key::Flares => (high, -285.0, -410.0, 72.0),
            Key::Target => (high, -465.0, -350.0, 62.0),
            Key::Weapon => (high, -640.0, -320.0, 62.0),
            Key::Brake => (high, -735.0, -140.0, 62.0),
            Key::Left => (low, 545.0, -100.0, 62.0),
            Key::Right => (low, 690.0, -100.0, 62.0),
            Key::Pause => (top, -95.0, 88.0, 56.0),
            Key::Camera => (top, -225.0, 88.0, 56.0),
            Key::Flaps => (top, -355.0, 88.0, 56.0),
            Key::Gear => (top, -485.0, 88.0, 56.0),
        };
        (corner + vec2(x, y), radius)
    }

    fn stick_home(&self) -> Vec2 {
        vec2(self.insets.0 + 280.0, self.size.y - 270.0)
    }

    /// Lower end of the throttle lever.
    fn lever(&self) -> Vec2 {
        vec2(self.size.x - self.insets.1 - 95.0, self.size.y - 85.0)
    }

    fn push(&mut self, at: Vec2) {
        let base = self.lever();
        self.throttle = ((base.y - at.y) / LEVER).clamp(0.0, 1.0);
    }

    fn lean(&mut self, from: Vec2, at: Vec2) {
        self.stick = ((at - from) / STICK_REACH).clamp_length_max(1.0);
    }

    fn touch(&mut self, id: u64, phase: Phase, pixel: Vec2) {
        let at = pixel / self.unit;
        let index = self.fingers.iter().position(|(finger, _)| *finger == id);
        match (phase, index) {
            (Phase::Down, None) => {
                let hold = self.grasp(at);
                self.fingers.push((id, hold));
                match hold {
                    Hold::Key(key) => self.pressed.push(key),
                    Hold::Lever => self.push(at),
                    Hold::Stick(from) => self.lean(from, at),
                    Hold::Look(_) => {}
                }
            }
            (Phase::Moved, Some(index)) => match self.fingers[index].1 {
                Hold::Stick(from) => self.lean(from, at),
                Hold::Lever => self.push(at),
                Hold::Look(last) => {
                    self.look += at - last;
                    self.fingers[index].1 = Hold::Look(at);
                }
                Hold::Key(_) => {}
            },
            (Phase::Up, Some(index)) => {
                if let (_, Hold::Stick(_)) = self.fingers.remove(index) {
                    self.stick = Vec2::ZERO;
                }
            }
            _ => {}
        }
    }

    /// Decides what a new finger holds.
    fn grasp(&self, at: Vec2) -> Hold {
        // The nearest button wins, with some room for thumbs around it.
        let nearest = KEYS
            .iter()
            .map(|(key, _)| {
                let (centre, radius) = self.place(*key);
                (*key, at.distance(centre) - radius)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((key, gap)) = nearest {
            if gap < 0.0 {
                return Hold::Key(key);
            }
        }
        let base = self.lever();
        if at.x > base.x - 85.0 && at.y > base.y - LEVER - 60.0 {
            return Hold::Lever;
        }
        if let Some((key, gap)) = nearest {
            if gap < 22.0 {
                return Hold::Key(key);
            }
        }
        let stick_taken = self
            .fingers
            .iter()
            .any(|(_, hold)| matches!(hold, Hold::Stick(_)));
        if !stick_taken && at.x < self.size.x * 0.4 && at.y > self.size.y * 0.42 {
            // The stick starts where the thumb lands, except at the very edge.
            let least = vec2(self.insets.0, 0.0) + STICK_REACH * 0.6;
            let most = vec2(self.size.x, self.size.y - STICK_REACH * 0.6);
            return Hold::Stick(at.clamp(least, most));
        }
        Hold::Look(at)
    }

    fn holds(&self, key: Key) -> bool {
        self.fingers.iter().any(|(_, hold)| *hold == Hold::Key(key))
    }

    /// Lets go of everything.
    fn release(&mut self) {
        self.fingers.clear();
        self.pressed.clear();
        self.stick = Vec2::ZERO;
        self.look = Vec2::ZERO;
        self.yaw = 0.0;
    }

    /// Pilot commands of one frame; presses count once.
    fn controls(&mut self, dt: f64) -> Controls {
        // Fine control around the centre, full deflection at the rim.
        let curve = |v: f32| f64::from(v.signum() * v.abs().powf(1.5));
        let on = |key| f64::from(u8::from(self.holds(key)));
        let wanted = on(Key::Right) - on(Key::Left);
        self.yaw += (wanted - self.yaw) * (1.0 - (-6.0 * dt).exp());
        let hit = |key| self.pressed.contains(&key);
        let controls = Controls {
            pitch: curve(self.stick.y),
            roll: curve(self.stick.x),
            yaw: self.yaw,
            throttle: f64::from(self.throttle),
            gun: self.holds(Key::Gun) || hit(Key::Gun),
            flares: self.holds(Key::Flares) || hit(Key::Flares),
            airbrake: self.holds(Key::Brake),
            brakes: self.holds(Key::Brake),
            missile: hit(Key::Missile),
            target: hit(Key::Target),
            weapon: hit(Key::Weapon),
            gear: hit(Key::Gear),
            flaps: hit(Key::Flaps),
            camera: hit(Key::Camera),
            look: (self.look * 0.004).into(),
        };
        self.pressed.clear();
        self.look = Vec2::ZERO;
        controls
    }

    /// Draws the controls into a picture of the given height.
    fn draw(&self, canvas: &mut Canvas, height: u32, session: &Session) {
        const FAINT: Color = [0.8, 0.95, 1.0, 0.5];
        const BACK: Color = [0.0, 0.03, 0.05, 0.26];
        const LIT: Color = [0.35, 0.85, 1.0, 0.34];
        let s = height as f32 / self.size.y;
        canvas.shadow = 0.0;
        canvas.weight = 0.15;
        let disc = |canvas: &mut Canvas, centre: Vec2, radius: f32, color| {
            let points: Vec<Vec2> = (0..36)
                .map(|i| {
                    centre + Vec2::from_angle(i as f32 / 36.0 * std::f32::consts::TAU) * radius
                })
                .collect();
            canvas.fill(&points, color);
        };
        let armed = !session.world.is_peaceful();
        for (key, label) in KEYS {
            let weapon = matches!(
                key,
                Key::Gun | Key::Missile | Key::Flares | Key::Target | Key::Weapon
            );
            if weapon && !armed {
                continue;
            }
            let (centre, radius) = self.place(key);
            let (centre, radius) = (centre * s, radius * s);
            let active = match key {
                Key::Gear => session.gear_down,
                Key::Flaps => session.flaps_down,
                _ => false,
            };
            let rim = match key {
                Key::Gun | Key::Missile => RED,
                _ if active => GREEN,
                _ => FAINT,
            };
            disc(
                canvas,
                centre,
                radius,
                if self.holds(key) { LIT } else { BACK },
            );
            canvas.circle(centre, radius, 2.6 * s, [rim[0], rim[1], rim[2], 0.72]);
            let text = match key {
                Key::Gun | Key::Missile => 27.0,
                Key::Left | Key::Right | Key::Pause => 36.0,
                _ => 21.0,
            } * s;
            let at = centre - vec2(0.0, text * 0.5);
            canvas.text(
                at,
                text,
                Align::Centre,
                if active { GREEN } else { WHITE },
                label,
            );
        }

        let held = self.fingers.iter().find_map(|(_, hold)| match hold {
            Hold::Stick(from) => Some(*from),
            _ => None,
        });
        let base = held.unwrap_or_else(|| self.stick_home());
        disc(canvas, base * s, STICK_REACH * s, BACK);
        canvas.circle(base * s, STICK_REACH * s, 2.6 * s, FAINT);
        let knob = (base + self.stick * STICK_REACH) * s;
        disc(
            canvas,
            knob,
            62.0 * s,
            if held.is_some() { LIT } else { BACK },
        );
        canvas.circle(knob, 62.0 * s, 3.0 * s, WHITE);

        let base = self.lever();
        let level = |share: f32| base - vec2(0.0, LEVER * share);
        let wide = vec2(30.0, 0.0);
        canvas.bar((level(1.0) - wide) * s, (base + wide) * s, BACK);
        let reheat = Turbofan::AFTERBURNER_THROTTLE as f32;
        let hot = self.throttle > reheat;
        let fill = if hot { AMBER } else { GREEN };
        let color = [fill[0], fill[1], fill[2], 0.45];
        canvas.bar((level(self.throttle) - wide) * s, (base + wide) * s, color);
        canvas.frame((level(1.0) - wide) * s, (base + wide) * s, 2.6 * s, FAINT);
        let mark = level(reheat);
        canvas.line((mark - wide) * s, (mark + wide) * s, 3.0 * s, AMBER);
        canvas.text(
            (level(0.925) - vec2(0.0, 9.0)) * s,
            18.0 * s,
            Align::Centre,
            AMBER,
            "پس‌سوز",
        );
        let grip = level(self.throttle);
        let (low, high) = (grip - vec2(50.0, 13.0), grip + vec2(50.0, 13.0));
        canvas.bar(low * s, high * s, [0.85, 0.9, 0.95, 0.85]);
        let label = (base + vec2(0.0, 24.0)) * s;
        canvas.text(label, 18.0 * s, Align::Centre, WHITE, "گاز");
    }
}

/// Missions and menus, without any graphics device.
pub(crate) struct Flow {
    pub(crate) session: Session,
    pub(crate) menu: Option<Screen>,
    lobby: Lobby,
    settings: Settings,
    pads: Pads,
    /// Point of a new touch while a menu is open.
    tap: Option<Vec2>,
    size: Vec2,
    missions: u32,
    seed: u32,
}

impl Flow {
    /// Opens the main menu. Sizes are in pixels.
    pub(crate) fn new(size: (u32, u32), insets: (f32, f32), seed: u32) -> Self {
        let mut flow = Self {
            session: Session::preview(&Mission::default(), seed),
            menu: None,
            lobby: Lobby::new(),
            settings: Settings {
                difficulty: 0,
                scale: 0.75,
                mission: Mission::default(),
            },
            pads: Pads::new(size, insets),
            tap: None,
            size: vec2(size.0 as f32, size.1 as f32),
            missions: 0,
            seed,
        };
        flow.lobby.set_touch(flow.pads.margins());
        flow.open(Page::Main);
        flow
    }

    /// Shows the multiplayer screen, for screenshots.
    #[cfg(not(target_os = "ios"))]
    pub(crate) fn show_lobby(&mut self, mut lobby: Lobby) {
        lobby.set_touch(self.pads.margins());
        self.lobby = lobby;
    }

    fn open(&mut self, page: Page) {
        self.pads.release();
        self.tap = None;
        self.menu = Some(Screen::new(page).with_touch(self.pads.margins()));
    }

    /// Changes the screen size and the room beside the notch.
    fn resize(&mut self, size: (u32, u32), insets: (f32, f32)) {
        let throttle = self.pads.throttle;
        self.pads = Pads::new(size, insets);
        self.pads.throttle = throttle;
        self.size = vec2(size.0 as f32, size.1 as f32);
        self.session.touch = Some(self.pads.margins());
        self.lobby.set_touch(self.pads.margins());
        if let Some(screen) = self.menu {
            self.menu = Some(screen.with_touch(self.pads.margins()));
        }
    }

    /// Replaces the running mission.
    pub(crate) fn play(&mut self, session: Session, throttle: f32) {
        self.session = session;
        self.session.touch = Some(self.pads.margins());
        self.pads.release();
        self.pads.throttle = throttle;
        self.menu = None;
    }

    /// Starts the flight that the menu shows.
    fn start(&mut self) {
        self.missions += 1;
        let seed = self.seed.wrapping_add(self.missions * 101);
        let session = self.lobby.launch(&self.settings, seed);
        let throttle = session.first_throttle() as f32;
        self.play(session, throttle);
    }

    fn choose(&mut self, choice: Choice, by: i32) {
        match choice {
            Choice::Start => self.start(),
            Choice::Lan => self.lobby.enter(),
            Choice::Resume => self.menu = None,
            // An app on a phone does not close itself.
            Choice::ToMain | Choice::Quit => {
                self.lobby.leave();
                self.session = Session::preview(&self.settings.mission, self.seed);
                self.open(Page::Main);
            }
            setting => {
                if self.settings.adjust(setting, by) {
                    self.session = Session::preview(&self.settings.mission, self.seed);
                }
            }
        }
    }

    pub(crate) fn touch(&mut self, id: u64, phase: Phase, at: Vec2) {
        if self.menu.is_none() {
            self.pads.touch(id, phase, at);
        } else if phase == Phase::Down {
            self.tap = Some(at);
        }
    }

    /// Stops a flight; the menu lets the player go on.
    fn pause(&mut self) {
        if self.menu.is_none() {
            self.open(Page::Pause);
        }
    }

    /// Advances menus and the mission by one frame.
    pub(crate) fn update(&mut self, dt: f64, synth: &mut Synth) {
        self.lobby.poll();
        let none = Menu::default();
        if self.lobby.open {
            let tap = self.tap.take();
            let pointer = (tap, tap.is_some());
            let settings = &mut self.settings;
            match self.lobby.update(none, "", pointer, self.size, settings) {
                Some(Outcome::Fly) => self.start(),
                Some(Outcome::Close | Outcome::Preview) => {
                    self.session = Session::preview(&self.settings.mission, self.seed);
                }
                None => {}
            }
        } else if let (Some(mut screen), Some(tap)) = (self.menu, self.tap.take()) {
            let choice = screen.update(none, Some(tap), true, self.size, &self.settings);
            self.menu = Some(screen);
            if let Some((choice, by)) = choice {
                self.choose(choice, by);
            }
        } else if self.menu.is_none() && self.pads.pressed.contains(&Key::Pause) {
            self.pause();
        }
        if matches!(self.menu, Some(screen) if screen.page == Page::Pause) {
            synth.set(SynthInput::default());
            self.lobby.exchange(&mut self.session, true, dt);
            return;
        }
        let controls = if self.menu.is_none() {
            self.pads.controls(dt)
        } else {
            Controls::default()
        };
        self.session.update(&controls, dt, synth);
        self.lobby.exchange(&mut self.session, false, dt);
        if self.menu.is_none() && self.session.is_over() {
            self.open(Page::Over(self.session.result()));
        }
    }

    /// Everything that the current frame shows.
    pub(crate) fn frame(&self, size: (u32, u32)) -> crate::render::Frame {
        let mut frame = self.session.frame(size, self.menu.is_none());
        match &self.menu {
            _ if self.lobby.open => self.lobby.draw(&mut frame.overlay, size, &self.settings),
            Some(screen) => screen.draw(&mut frame.overlay, size, &self.settings),
            None => self.pads.draw(&mut frame.overlay, size.1, &self.session),
        }
        frame
    }
}

/// The running game on a surface.
pub struct TouchGame {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    splash: Option<Splash>,
    progress: Arc<assets::Progress>,
    /// Time since the start and the share of the bar that is shown.
    waited: (f32, f32),
    loading: Option<Receiver<Result<Renderer, String>>>,
    renderer: Option<Renderer>,
    failure: Option<String>,
    flow: Flow,
    synth: Arc<Mutex<Synth>>,
    /// Smoothed frame time, and how long it has been too long.
    pace: f64,
    slow: f64,
    since_report: f64,
}

impl TouchGame {
    /// Opens the graphics device and starts to load the models.
    ///
    /// `size` is in pixels. `insets` is the room that the notch takes on the left
    /// and right, also in pixels.
    pub fn new(
        instance: &wgpu::Instance,
        surface: wgpu::Surface<'static>,
        size: (u32, u32),
        insets: (f32, f32),
        sample_rate: f32,
    ) -> Result<Self, String> {
        let (adapter, device, queue) = open_device(instance, Some(&surface))?;
        let mut config = surface
            .get_default_config(&adapter, size.0.max(1), size.1.max(1))
            .ok_or("کارت گرافیک نمی‌تواند روی این صفحه رسم کند.")?;
        config.format = plain_format(&surface, &adapter, config.format);
        config.present_mode = wgpu::PresentMode::AutoVsync;
        config.desired_maximum_frame_latency = 2;
        surface.configure(&device, &config);

        let (sender, receiver) = channel();
        let (their_device, their_queue) = (device.clone(), queue.clone());
        let splash = Splash::new(&device, &queue, config.format);
        let progress = Arc::new(assets::Progress::default());
        let their_progress = Arc::clone(&progress);
        let format = config.format;
        let flow = Flow::new(size, insets, 7);
        let extent = picture_size(size, flow.settings.scale);
        std::thread::spawn(move || {
            let begun = std::time::Instant::now();
            let renderer = assets::Store::open().and_then(|store| {
                Renderer::new(
                    (their_device, their_queue),
                    format,
                    extent,
                    &store,
                    Detail::PHONE,
                    &their_progress,
                )
            });
            log(&format!("loaded in {:.1} s", begun.elapsed().as_secs_f32()));
            // The game may have been closed in the meantime.
            let _ = sender.send(renderer);
        });
        Ok(Self {
            surface,
            config,
            device,
            queue,
            splash: Some(splash),
            progress,
            waited: (0.0, 0.0),
            loading: Some(receiver),
            renderer: None,
            failure: None,
            flow,
            synth: Arc::new(Mutex::new(Synth::new(sample_rate))),
            pace: 1.0 / 60.0,
            slow: 0.0,
            since_report: 0.0,
        })
    }

    /// Synthesiser that the host renders on its audio thread.
    pub fn synth(&self) -> Arc<Mutex<Synth>> {
        Arc::clone(&self.synth)
    }

    /// Follows a new screen size or orientation.
    pub fn resize(&mut self, size: (u32, u32), insets: (f32, f32)) {
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        if size != (self.config.width, self.config.height) {
            (self.config.width, self.config.height) = size;
            self.surface.configure(&self.device, &self.config);
        }
        self.flow.resize(size, insets);
    }

    /// Reports a finger; positions are in pixels from the top left.
    pub fn touch(&mut self, id: u64, phase: Phase, x: f32, y: f32) {
        self.flow.touch(id, phase, vec2(x, y));
    }

    /// Opens the pause menu, for example when the app goes to the background.
    pub fn pause(&mut self) {
        self.flow.pause();
        self.synth
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .set(SynthInput::default());
    }

    /// Starts a mission at once, without the menu.
    pub fn start(&mut self, from_runway: bool) {
        self.flow.settings.mission.airborne = !from_runway;
        self.flow.start();
    }

    /// Advances the game by the time since the last call and draws a frame.
    pub fn tick(&mut self, dt: f64) -> Status {
        if let Some(reason) = &self.failure {
            return Status::Failed(reason.clone());
        }
        if let Some(loading) = &self.loading {
            let result = match loading.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => {
                    self.draw_splash(dt as f32);
                    return Status::Loading;
                }
                Err(TryRecvError::Disconnected) => Err("مدل‌های بازی بارگذاری نشد.".to_owned()),
            };
            self.loading = None;
            match result {
                Ok(renderer) => {
                    self.renderer = Some(renderer);
                    self.splash = None;
                }
                Err(reason) => {
                    log(&reason);
                    self.failure = Some(reason.clone());
                    return Status::Failed(reason);
                }
            }
        }
        {
            let mut synth = self.synth.lock().unwrap_or_else(PoisonError::into_inner);
            self.flow.update(dt, &mut synth);
        }
        self.govern(dt);
        self.draw();
        Status::Running
    }

    /// Shows the title while the models load.
    fn draw_splash(&mut self, dt: f32) {
        let Some(splash) = &mut self.splash else {
            return;
        };
        let Ok(texture) = self.surface.get_current_texture() else {
            return;
        };
        let (time, shown) = &mut self.waited;
        *time += dt.min(0.1);
        *shown += (self.progress.share() - *shown) * (dt * 5.0).min(1.0);
        let view = texture.texture.create_view(&Default::default());
        let size = (self.config.width, self.config.height);
        splash.draw(&self.device, &self.queue, &view, size, (*shown, *time));
        texture.present();
    }

    /// Lowers the resolution when the phone cannot keep up.
    fn govern(&mut self, dt: f64) {
        let dt = dt.min(0.25);
        self.pace += (dt - self.pace) * 0.05;
        self.slow = if self.pace > 1.0 / 40.0 {
            self.slow + dt
        } else {
            0.0
        };
        let scale = &mut self.flow.settings.scale;
        // The first seconds of a scene are slow while the land streams in.
        if self.slow > 6.0 && *scale > 0.5 {
            *scale = if *scale > 0.8 { 0.75 } else { 0.5 };
            self.slow = 0.0;
            log(&format!("resolution lowered to {:.0}%", *scale * 100.0));
        }
        self.since_report += dt;
        if self.since_report > 10.0 {
            self.since_report = 0.0;
            if let Some(renderer) = &self.renderer {
                log(&format!(
                    "{:.0} frames/s at {:.0}%, {} draws, {:.2} M triangles",
                    1.0 / self.pace,
                    self.flow.settings.scale * 100.0,
                    renderer.stats.draws,
                    renderer.stats.triangles as f64 / 1e6
                ));
            }
        }
    }

    fn draw(&mut self) {
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        let texture = match self.surface.get_current_texture() {
            Ok(texture) => texture,
            Err(wgpu::SurfaceError::Timeout) => return,
            Err(error) => {
                log(&format!("no image: {error}"));
                self.surface.configure(&self.device, &self.config);
                return;
            }
        };
        let view = texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let window = (self.config.width, self.config.height);
        let size = picture_size(window, self.flow.settings.scale);
        renderer.resize(size);
        let mut frame = self.flow.frame(size);
        if self.flow.menu.is_some() {
            let s = size.1 as f32 / 1_080.0;
            let at = vec2(size.0 as f32 * 0.5, size.1 as f32 - 40.0 * s);
            let text = format!(
                "نسخهٔ آزمایشی {} • {:.0} فریم در ثانیه",
                env!("CARGO_PKG_VERSION"),
                1.0 / self.pace
            );
            let color = [0.8, 0.88, 1.0, 0.6];
            frame
                .overlay
                .text(at, 15.0 * s, Align::Centre, color, &text);
        }
        renderer.render(&frame, &view, false);
        texture.present();
    }
}

/// Size of the 3D picture for a screen.
fn picture_size(screen: (u32, u32), scale: f32) -> (u32, u32) {
    let most = (MOST_LINES / screen.1.max(1) as f32).min(1.0);
    scaled(screen, most * scale)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::Mode;

    const PHONE: (u32, u32) = (2_556, 1_179);
    const TABLET: (u32, u32) = (2_048, 1_536);

    fn pads() -> Pads {
        Pads::new(PHONE, (177.0, 177.0))
    }

    fn press(pads: &mut Pads, id: u64, key: Key) {
        let at = pads.place(key).0 * pads.unit;
        pads.touch(id, Phase::Down, at);
    }

    #[test]
    fn controls_do_not_overlap_and_stay_on_the_screen() {
        for (size, insets) in [(PHONE, 177.0), (TABLET, 0.0), ((1_334, 750), 0.0)] {
            let pads = Pads::new(size, (insets, insets));
            let mut discs: Vec<_> = KEYS.iter().map(|(key, _)| pads.place(*key)).collect();
            discs.push((pads.stick_home(), STICK_REACH));
            for (i, (a, ra)) in discs.iter().enumerate() {
                assert!(a.x - ra >= 0.0 && a.x + ra <= pads.size.x, "{size:?} {i}");
                assert!(a.y - ra >= 0.0 && a.y + ra <= pads.size.y, "{size:?} {i}");
                for (b, rb) in &discs[i + 1..] {
                    assert!(a.distance(*b) > ra + rb, "{size:?}: {a} and {b}");
                }
            }
        }
    }

    #[test]
    fn two_thumbs_fly_and_shoot_together() {
        let mut pads = pads();
        let home = pads.stick_home();
        pads.touch(1, Phase::Down, home * pads.unit);
        pads.touch(1, Phase::Moved, (home + vec2(0.0, 400.0)) * pads.unit);
        press(&mut pads, 2, Key::Gun);
        press(&mut pads, 3, Key::Missile);
        let c = pads.controls(0.016);
        assert!(c.pitch > 0.99 && c.roll.abs() < 0.01, "pulling down climbs");
        assert!(c.gun && c.missile);
        let c = pads.controls(0.016);
        assert!(c.gun && !c.missile, "a missile needs a new press");
        pads.touch(1, Phase::Up, Vec2::ZERO);
        pads.touch(2, Phase::Up, Vec2::ZERO);
        let c = pads.controls(0.016);
        assert!(c.pitch == 0.0 && !c.gun);
    }

    #[test]
    fn the_lever_stays_where_it_was_left() {
        let mut pads = pads();
        let top = pads.lever() - vec2(0.0, LEVER);
        pads.touch(9, Phase::Down, top * pads.unit);
        pads.touch(9, Phase::Up, top * pads.unit);
        assert!(pads.controls(0.016).throttle > 0.99);
        assert!(pads.controls(0.016).throttle > 0.99);
    }

    #[test]
    fn peaceful_flights_need_no_weapon_buttons() {
        let mut flow = Flow::new(PHONE, (177.0, 177.0), 7);
        let mut inked = |mode| {
            flow.settings.mission.mode = mode;
            flow.start();
            let mut canvas = Canvas::new();
            flow.pads.draw(&mut canvas, PHONE.1, &flow.session);
            canvas.vertices().len()
        };
        assert!(inked(Mode::Combat) > inked(Mode::Open));
    }

    #[test]
    fn a_tap_starts_a_mission_and_pause_stops_it() {
        let mut flow = Flow::new(PHONE, (177.0, 177.0), 7);
        let mut synth = Synth::new(48_000.0);
        let first = flow.menu.expect("the menu is open").first_item(flow.size);
        flow.touch(1, Phase::Down, first);
        flow.update(0.016, &mut synth);
        assert!(flow.menu.is_none() && flow.session.gear_down);
        let time = flow.session.time();
        flow.update(0.016, &mut synth);
        assert!(flow.session.time() > time);
        let at = flow.pads.place(Key::Pause).0 * flow.pads.unit;
        flow.touch(2, Phase::Down, at);
        flow.update(0.016, &mut synth);
        assert!(matches!(flow.menu, Some(screen) if screen.page == Page::Pause));
        let time = flow.session.time();
        flow.update(0.016, &mut synth);
        assert_eq!(flow.session.time(), time);
    }
}
