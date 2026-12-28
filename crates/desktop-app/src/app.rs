//! Window, frame loop and mission flow.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Instant;

use glam::{Vec2, vec2};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use crate::assets;
use crate::commands::Controls;
use crate::desktop::Options;
use crate::game::Session;
use crate::gpu::{open_device, plain_format, scaled};
use crate::input::Input;
use crate::lobby::{Lobby, Outcome};
use crate::menu::{Choice, Page, Screen, Settings};
use crate::mission::Mission;
use crate::overlay::{Align, WHITE};
use crate::pace::Pacer;
use crate::render::{Detail, Renderer};
use crate::sound::Sound;
use crate::splash::Splash;

const TITLE: &str = "AIR DOMINION | فرمانروای آسمان";
/// Shortest time that the title is shown, in seconds.
const TITLE_TIME: f32 = 2.5;

struct Graphics {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    loading: Option<Receiver<Result<Renderer, String>>>,
    renderer: Option<Renderer>,
    splash: Splash,
    progress: Arc<assets::Progress>,
    opened: Instant,
    /// Share of the loading bar that is shown.
    shown: f32,
}

impl Graphics {
    fn open(event_loop: &ActiveEventLoop, options: &Options) -> Result<Self, String> {
        let attributes = Window::default_attributes()
            .with_title(TITLE)
            .with_inner_size(LogicalSize::new(1_600.0, 900.0))
            .with_min_inner_size(LogicalSize::new(640.0, 360.0))
            .with_fullscreen((!options.windowed).then_some(Fullscreen::Borderless(None)));
        let window = event_loop
            .create_window(attributes)
            .map_err(|error| format!("پنجرهٔ بازی باز نشد: {error}"))?;
        let window = Arc::new(window);
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let surface = instance
            .create_surface(Arc::clone(&window))
            .map_err(|error| error.to_string())?;
        let (adapter, device, queue) = open_device(&instance, Some(&surface))?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("کارت گرافیک نمی‌تواند در این پنجره رسم کند.")?;
        config.format = plain_format(&surface, &adapter, config.format);
        config.present_mode = wgpu::PresentMode::AutoVsync;
        config.desired_maximum_frame_latency = 2;
        surface.configure(&device, &config);

        let splash = Splash::new(&device, &queue, config.format);
        let progress = Arc::new(assets::Progress::default());
        let their_progress = Arc::clone(&progress);
        // Assets load on another thread, so that the window stays responsive.
        let (sender, receiver) = channel();
        let (their_device, their_queue) = (device.clone(), queue.clone());
        let format = config.format;
        let extent = scaled((config.width, config.height), options.scale);
        std::thread::spawn(move || {
            let renderer = assets::Store::open().and_then(|store| {
                Renderer::new(
                    (their_device, their_queue),
                    format,
                    extent,
                    &store,
                    Detail::DESKTOP,
                    &their_progress,
                )
            });
            // The window may have been closed in the meantime.
            let _ = sender.send(renderer);
        });
        Ok(Self {
            window,
            surface,
            config,
            device,
            queue,
            loading: Some(receiver),
            renderer: None,
            splash,
            progress,
            opened: Instant::now(),
            shown: 0.0,
        })
    }

    /// Next image of the window; `None` skips a frame.
    fn acquire(&mut self) -> Option<wgpu::SurfaceTexture> {
        match self.surface.get_current_texture() {
            Ok(texture) => Some(texture),
            Err(wgpu::SurfaceError::Timeout) => None,
            Err(error) => {
                if !matches!(
                    error,
                    wgpu::SurfaceError::Outdated | wgpu::SurfaceError::Lost
                ) {
                    crate::log(&format!("no image: {error}"));
                }
                self.surface.configure(&self.device, &self.config);
                None
            }
        }
    }

    /// Dark picture while the assets load.
    fn blank(&mut self) {
        let Some(texture) = self.acquire() else {
            return;
        };
        let view = texture.texture.create_view(&Default::default());
        self.shown += (self.progress.share() - self.shown) * 0.08;
        let time = self.opened.elapsed().as_secs_f32();
        let size = (self.config.width, self.config.height);
        let state = (self.shown, time);
        self.splash
            .draw(&self.device, &self.queue, &view, size, state);
        texture.present();
    }
}

struct App {
    options: Options,
    settings: Settings,
    graphics: Option<Graphics>,
    input: Input,
    sound: Sound,
    session: Session,
    menu: Option<Screen>,
    lobby: Lobby,
    pointer: Option<Vec2>,
    pointer_moved: bool,
    last: Instant,
    /// Smoothed frame time in seconds.
    pace: f64,
    pacer: Pacer,
    show_stats: bool,
    missions: u32,
    failure: Option<String>,
}

/// Runs the game until the window closes.
pub(crate) fn run(options: Options) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|error| error.to_string())?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        settings: Settings {
            difficulty: 1,
            scale: options.scale,
            mission: Mission::default(),
        },
        session: Session::preview(&Mission::default(), options.seed),
        options,
        graphics: None,
        input: Input::new(),
        sound: Sound::open(),
        menu: Some(Screen::new(Page::Main)),
        lobby: Lobby::new(),
        pointer: None,
        pointer_moved: false,
        last: Instant::now(),
        pace: 0.0,
        show_stats: false,
        pacer: Pacer::default(),
        missions: 0,
        failure: None,
    };
    event_loop
        .run_app(&mut app)
        .map_err(|error| error.to_string())?;
    app.failure.map_or(Ok(()), Err)
}

impl App {
    fn fail(&mut self, event_loop: &ActiveEventLoop, error: String) {
        self.failure = Some(error);
        event_loop.exit();
    }

    /// Hides and locks the pointer during flight.
    fn capture_pointer(&self, capture: bool) {
        let Some(graphics) = &self.graphics else {
            return;
        };
        let window = &graphics.window;
        window.set_cursor_visible(!capture);
        let grabbed = if capture {
            window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined))
        } else {
            window.set_cursor_grab(CursorGrabMode::None)
        };
        if let Err(error) = grabbed {
            crate::log(&format!("pointer: {error}"));
        }
    }

    fn choose(&mut self, choice: Choice, by: i32, event_loop: &ActiveEventLoop) {
        match choice {
            Choice::Start => {}
            Choice::Hangar => {
                if let Some(screen) = &mut self.menu {
                    screen.page = Page::Hangar;
                    screen.hangar = self.settings.mission.fleet().unwrap_or(4);
                }
                return;
            }
            Choice::Back => {
                if let Some(screen) = &mut self.menu {
                    screen.page = Page::Main;
                }
                return;
            }
            Choice::Show => {
                let index = self.menu.map_or(4, |screen| screen.hangar);
                self.settings.mission.choose_aircraft(index);
                self.session = Session::preview(&self.settings.mission, self.options.seed);
                return;
            }
            Choice::Fly => {
                let index = self.menu.map_or(4, |screen| screen.hangar);
                self.settings.mission.choose_aircraft(index);
            }
            Choice::Lan => return self.lobby.enter(),
            Choice::ToMain => {
                self.lobby.leave();
                self.session = Session::preview(&self.settings.mission, self.options.seed);
                self.menu = Some(Screen::new(Page::Main));
                return;
            }
            Choice::Resume => {
                self.menu = None;
                self.capture_pointer(true);
                return;
            }
            Choice::Quit => return event_loop.exit(),
            setting => {
                if self.settings.adjust(setting, by) {
                    self.session = Session::preview(&self.settings.mission, self.options.seed);
                }
                return;
            }
        }
        self.take_off();
    }

    /// Starts the chosen flight, alone or with friends.
    fn take_off(&mut self) {
        self.missions += 1;
        let seed = self.options.seed.wrapping_add(self.missions * 101);
        self.session = self.lobby.launch(&self.settings, seed);
        self.input.set_throttle(self.session.first_throttle());
        self.menu = None;
        self.capture_pointer(true);
    }

    fn update(&mut self, dt: f64, event_loop: &ActiveEventLoop) {
        self.input.poll();
        let Some(graphics) = &self.graphics else {
            return;
        };
        if self.input.hit(KeyCode::F11) {
            let full = graphics.window.fullscreen().is_none();
            graphics
                .window
                .set_fullscreen(full.then_some(Fullscreen::Borderless(None)));
        }
        self.show_stats ^= self.input.hit(KeyCode::F3);
        self.input.mouse_flight ^= self.input.hit(KeyCode::KeyN);
        let (width, height) = (graphics.config.width, graphics.config.height);
        let size = vec2(width as f32, height as f32);
        let menu = self.input.menu();
        let click = self.input.click();
        let pointer = self.pointer.filter(|_| self.pointer_moved || click);
        self.lobby.poll();
        if self.lobby.open {
            let typed = self.input.typed();
            let pointer = (pointer, click);
            let settings = &mut self.settings;
            match self.lobby.update(menu, &typed, pointer, size, settings) {
                Some(Outcome::Fly) => self.take_off(),
                Some(Outcome::Close | Outcome::Preview) => {
                    self.session = Session::preview(&self.settings.mission, self.options.seed);
                }
                None => {}
            }
        } else if let Some(mut screen) = self.menu {
            let choice = screen.update(menu, pointer, click, size, &self.settings);
            self.menu = Some(screen);
            if let Some((choice, by)) = choice {
                self.choose(choice, by, event_loop);
            }
        } else if menu.back {
            self.menu = Some(Screen::new(Page::Pause));
            self.capture_pointer(false);
        }
        self.pointer_moved = false;

        let paused = matches!(self.menu, Some(screen) if screen.page == Page::Pause);
        let mut synth = self.sound.synth();
        if paused {
            synth.set(audio::SynthInput {
                volume: 0.0,
                ..Default::default()
            });
        } else {
            self.input.driving = self.session.world.driving().is_some();
            let controls = if self.menu.is_none() {
                self.input.controls(dt)
            } else {
                Controls::default()
            };
            self.session.update(&controls, dt, &mut synth);
        }
        self.lobby.exchange(&mut self.session, paused, dt);
        drop(synth);
        if self.menu.is_none() && self.session.is_over() {
            self.menu = Some(Screen::new(Page::Over(self.session.result())));
            self.capture_pointer(false);
        }
        self.input.finish();
    }

    fn draw(&mut self) {
        let Some(graphics) = &mut self.graphics else {
            return;
        };
        let Some(texture) = graphics.acquire() else {
            return;
        };
        let Some(renderer) = &mut graphics.renderer else {
            return;
        };
        let view = texture.texture.create_view(&Default::default());
        let size = scaled(
            (graphics.config.width, graphics.config.height),
            self.settings.scale,
        );
        renderer.resize(size);
        let mut frame = self.session.frame(size, self.menu.is_none());
        if self.lobby.open {
            self.lobby.draw(&mut frame.overlay, size, &self.settings);
        } else if let Some(screen) = &self.menu {
            screen.draw(&mut frame.overlay, size, &self.settings);
        }
        if self.show_stats {
            let stats = renderer.stats;
            let text = format!(
                "{:.0} FPS  {:.1} MS  DRAWS {}  TRIS {:.2}M  TILES {}  TREES {}  CULLED {}",
                1.0 / self.pace.max(1e-4),
                self.pace * 1e3,
                stats.draws,
                stats.triangles as f64 / 1e6,
                stats.tiles,
                stats.trees,
                stats.culled
            );
            let s = size.1 as f32 / 1_080.0;
            let at = vec2(size.0 as f32 - 36.0 * s, 34.0 * s);
            frame.overlay.text(at, 13.0 * s, Align::Right, WHITE, &text);
        }
        renderer.render(&frame, &view, false);
        graphics.window.pre_present_notify();
        texture.present();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.graphics.is_none() {
            match Graphics::open(event_loop, &self.options) {
                Ok(graphics) => self.graphics = Some(graphics),
                Err(error) => self.fail(event_loop, error),
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(graphics) = &mut self.graphics {
                    if size.width > 0 && size.height > 0 {
                        graphics.config.width = size.width;
                        graphics.config.height = size.height;
                        graphics
                            .surface
                            .configure(&graphics.device, &graphics.config);
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    self.input.key(code, event.state);
                }
            }
            WindowEvent::MouseInput { button, state, .. } => self.input.mouse(button, state),
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = Some(vec2(position.x as f32, position.y as f32));
                self.pointer_moved = true;
            }
            WindowEvent::Focused(focused) => {
                self.input.release();
                if !focused && self.menu.is_none() {
                    self.menu = Some(Screen::new(Page::Pause));
                    self.capture_pointer(false);
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last).as_secs_f64();
                self.last = now;
                self.pace += (dt - self.pace) * 0.08;
                let Some(graphics) = &mut self.graphics else {
                    return;
                };
                if let Some(loading) = &graphics.loading {
                    // The title stays long enough to be read.
                    let early = graphics.opened.elapsed().as_secs_f32() < TITLE_TIME;
                    let result = if early {
                        Err(TryRecvError::Empty)
                    } else {
                        loading.try_recv()
                    };
                    match result {
                        Ok(Ok(renderer)) => {
                            graphics.renderer = Some(renderer);
                            graphics.loading = None;
                        }
                        Ok(Err(error)) => return self.fail(event_loop, error),
                        Err(TryRecvError::Empty) => {
                            graphics.blank();
                            std::thread::sleep(std::time::Duration::from_millis(15));
                            return;
                        }
                        Err(TryRecvError::Disconnected) => {
                            let error = "فایل‌های بازی بارگذاری نشد.".to_owned();
                            return self.fail(event_loop, error);
                        }
                    }
                }
                let step = self.pacer.even(dt);
                self.update(step, event_loop);
                self.draw();
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            if self.menu.is_none() {
                self.input.moved(delta.0, delta.1);
            }
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(graphics) = &self.graphics {
            graphics.window.request_redraw();
        }
    }
}
