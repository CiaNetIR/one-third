//! C interface between the iOS host in `app/main.m` and the game.
//!
//! `app/air_dominion.h` declares the same functions; change them together.
//! Everything except [`game_sound`] must be called on the main thread.

#![cfg(target_os = "ios")]
#![allow(unsafe_code)]

use std::ffi::{CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, TryLockError};

use audio::Synth;
use desktop_app::log;
use desktop_app::touch::{Phase, Status, TouchGame};

/// The game with the reason why it stopped, if it did.
pub struct Game {
    game: Option<TouchGame>,
    failure: CString,
}

/// Sound of a game, used by the audio thread alone.
pub struct Sound {
    synth: Arc<Mutex<Synth>>,
    stereo: Vec<f32>,
}

impl Game {
    fn fail(&mut self, reason: &str) {
        log(&format!("stopped: {reason}"));
        self.game = None;
        self.failure = CString::new(reason.replace('\0', " ")).unwrap_or_default();
    }

    /// Runs one call and turns a panic into a message on the screen.
    fn guard<T>(&mut self, call: impl FnOnce(&mut TouchGame) -> T) -> Option<T> {
        let game = self.game.as_mut()?;
        match catch_unwind(AssertUnwindSafe(|| call(game))) {
            Ok(value) => Some(value),
            Err(_) => {
                self.fail("The game stopped because of an internal error. See air-dominion.log.");
                None
            }
        }
    }
}

fn open(
    layer: *mut c_void,
    size: (u32, u32),
    insets: (f32, f32),
    rate: f32,
) -> Result<TouchGame, String> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::METAL,
        ..Default::default()
    });
    let target = wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer);
    // SAFETY: the host passes a CAMetalLayer that lives as long as the app.
    let surface = unsafe { instance.create_surface_unsafe(target) }.map_err(|e| e.to_string())?;
    TouchGame::new(&instance, surface, size, insets, rate)
}

/// Opens the game on a `CAMetalLayer`. Sizes and insets are in pixels.
///
/// # Safety
///
/// `layer` must point to a `CAMetalLayer` that outlives the game.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_open(
    layer: *mut c_void,
    width: u32,
    height: u32,
    left: f32,
    right: f32,
    sample_rate: f32,
) -> *mut Game {
    std::panic::set_hook(Box::new(|info| log(&format!("internal error: {info}"))));
    log(&format!(
        "air-dominion {} on iOS, {width}x{height}",
        env!("CARGO_PKG_VERSION")
    ));
    let mut game = Box::new(Game {
        game: None,
        failure: CString::default(),
    });
    let opened = catch_unwind(|| open(layer, (width, height), (left, right), sample_rate));
    match opened {
        Ok(Ok(opened)) => game.game = Some(opened),
        Ok(Err(reason)) => game.fail(&reason),
        Err(_) => game.fail("The graphics could not be started. See air-dominion.log."),
    }
    Box::into_raw(game)
}

/// Follows a new screen size.
///
/// # Safety
///
/// `game` must come from [`game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_resize(
    game: *mut Game,
    width: u32,
    height: u32,
    left: f32,
    right: f32,
) {
    // SAFETY: guaranteed by the caller.
    let game = unsafe { &mut *game };
    game.guard(|game| game.resize((width, height), (left, right)));
}

/// Reports a finger in pixels: phase 0 is down, 1 moved, 2 up.
///
/// # Safety
///
/// `game` must come from [`game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_touch(game: *mut Game, id: u64, phase: i32, x: f32, y: f32) {
    let phase = match phase {
        0 => Phase::Down,
        1 => Phase::Moved,
        _ => Phase::Up,
    };
    // SAFETY: guaranteed by the caller.
    let game = unsafe { &mut *game };
    game.guard(|game| game.touch(id, phase, x, y));
}

/// Opens the pause menu and silences the sound.
///
/// # Safety
///
/// `game` must come from [`game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_pause(game: *mut Game) {
    // SAFETY: guaranteed by the caller.
    let game = unsafe { &mut *game };
    game.guard(TouchGame::pause);
}

/// Starts a mission without the menu, for automatic tests.
///
/// # Safety
///
/// `game` must come from [`game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_start(game: *mut Game, from_runway: bool) {
    // SAFETY: guaranteed by the caller.
    let game = unsafe { &mut *game };
    game.guard(|game| game.start(from_runway));
}

/// Advances and draws one frame. Returns 0 while loading, 1 when running and 2
/// after a failure.
///
/// # Safety
///
/// `game` must come from [`game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_tick(game: *mut Game, dt: f64) -> i32 {
    // SAFETY: guaranteed by the caller.
    let game = unsafe { &mut *game };
    match game.guard(|game| game.tick(dt)) {
        Some(Status::Loading) => 0,
        Some(Status::Running) => 1,
        Some(Status::Failed(reason)) => {
            game.fail(&reason);
            2
        }
        None => 2,
    }
}

/// Reason of a failure in UTF-8. Valid until the next call.
///
/// # Safety
///
/// `game` must come from [`game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_failure(game: *const Game) -> *const c_char {
    // SAFETY: guaranteed by the caller.
    unsafe { &*game }.failure.as_ptr()
}

/// Sound source of the game, or null after a failure. It lives forever.
///
/// # Safety
///
/// `game` must come from [`game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_sound_open(game: *const Game) -> *mut Sound {
    // SAFETY: guaranteed by the caller.
    let game = unsafe { &*game };
    game.game.as_ref().map_or(std::ptr::null_mut(), |game| {
        Box::into_raw(Box::new(Sound {
            synth: game.synth(),
            // Room for the largest buffer iOS asks for, so the audio thread
            // does not allocate.
            stereo: vec![0.0; 16_384],
        }))
    })
}

/// Renders sound into two channels; called on the audio thread.
///
/// # Safety
///
/// `sound` must come from [`game_sound_open`] and be used by one thread at a
/// time. `left` and `right` must have room for `frames` samples.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_sound(
    sound: *mut Sound,
    left: *mut f32,
    right: *mut f32,
    frames: u32,
) {
    let frames = frames as usize;
    // SAFETY: guaranteed by the caller.
    let (sound, left, right) = unsafe {
        (
            &mut *sound,
            std::slice::from_raw_parts_mut(left, frames),
            std::slice::from_raw_parts_mut(right, frames),
        )
    };
    let needed = frames * 2;
    if sound.stereo.len() < needed {
        // Only a larger buffer than any seen before grows the storage.
        sound.stereo.resize(needed, 0.0);
    }
    let stereo = &mut sound.stereo[..needed];
    match sound.synth.try_lock() {
        Ok(mut synth) => synth.render(stereo),
        Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner().render(stereo),
        // The game thread holds the synthesiser for a moment: keep the audio
        // thread from waiting and fade the last block instead of blocking.
        Err(TryLockError::WouldBlock) => {
            let mut level = 1.0_f32;
            for sample in stereo.iter_mut() {
                *sample *= level;
                level *= 0.995;
            }
        }
    }
    for (i, pair) in stereo.chunks_exact(2).enumerate() {
        (left[i], right[i]) = (pair[0], pair[1]);
    }
}

/// Room kept clear at the top and above the home indicator, in pixels.
/// Call it after `game_open` and whenever the safe area changes.
///
/// # Safety
///
/// `game` must come from [`game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_safe_edges(game: *mut Game, top: f32, bottom: f32) {
    // SAFETY: guaranteed by the caller.
    let game = unsafe { &mut *game };
    game.guard(|game| game.set_edges(top, bottom));
}
