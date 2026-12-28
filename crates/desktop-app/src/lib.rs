//! The native game: missions, renderer, HUD, menus and sound.
//!
//! The Windows and Linux program and the iOS app share everything below the
//! window. [`run`] is the desktop program; [`touch::TouchGame`] is the game for a
//! touch screen, which a host app drives.

// Few items leave this crate, and wider visibility would hide dead code.
#![allow(clippy::redundant_pub_crate)]

#[cfg(not(target_os = "ios"))]
mod app;
mod assets;
mod challenge;
mod challenge_hud;
mod commands;
mod compress;
mod drive;
mod effects;
mod friends;
mod game;
mod globe;
mod gpu;
mod hud;
#[cfg(not(target_os = "ios"))]
mod input;
mod lan;
mod landscape;
mod lobby;
mod menu;
mod mission;
mod overlay;
mod pace;
mod render;
#[cfg(not(target_os = "ios"))]
mod shots;
mod sky;
#[cfg(not(target_os = "ios"))]
mod sound;
mod splash;
mod text;
pub mod touch;

use std::io::Write;
use std::path::PathBuf;

#[cfg(not(target_os = "ios"))]
pub use desktop::run;

/// Folder of the log file.
fn log_folder() -> PathBuf {
    // The Files app of the phone shows this folder.
    #[cfg(target_os = "ios")]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join("Documents");
    }
    std::env::temp_dir()
}

/// Writes a line to the log file and the terminal.
pub fn log(text: &str) {
    eprintln!("{text}");
    let path = log_folder().join("air-dominion.log");
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path);
    if let Ok(mut file) = file {
        // The log is a convenience; the game goes on without it.
        let _ = writeln!(file, "{text}");
    }
}

#[cfg(not(target_os = "ios"))]
mod desktop;
