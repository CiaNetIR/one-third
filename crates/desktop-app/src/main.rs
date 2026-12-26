//! AIR DOMINION for Windows and Linux.
//!
//! The same simulation crates as in the browser, drawn by a `wgpu` renderer on
//! DirectX 12 or Vulkan. Run with `--help` for the command line.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// This is a program, so crate-wide visibility is as wide as it gets.
#![allow(clippy::redundant_pub_crate)]

mod app;
mod assets;
mod effects;
mod game;
mod gpu;
mod hud;
mod input;
mod landscape;
mod menu;
mod overlay;
mod render;
mod shots;
mod sky;
mod sound;

use std::io::Write;
use std::path::PathBuf;

const HELP: &str = "AIR DOMINION

Usage: air-dominion [options]

  --windowed             start in a window instead of full screen
  --scale <0.5..1>       resolution of the 3D scene relative to the window
  --seed <number>        seed of the mission
  --screenshot <file>    render one picture without a window and exit
  --scene <name>         scene for --screenshot: runway, takeoff, afterburner,
                         combat, vapour, cockpit, airbase, forest, coast, menu
  --size <WxH>           size of the picture, 1920x1080 by default
  --version, --help

Set WGPU_BACKEND to dx12 or vulkan to choose the graphics API, and
AIR_DOMINION_ASSETS to load the assets from another folder.";

/// Command line options.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Options {
    pub(crate) windowed: bool,
    pub(crate) scale: f32,
    pub(crate) seed: u32,
    pub(crate) screenshot: Option<PathBuf>,
    pub(crate) scene: String,
    pub(crate) size: (u32, u32),
}

impl Default for Options {
    fn default() -> Self {
        Self {
            windowed: false,
            scale: 1.0,
            seed: 7,
            screenshot: None,
            scene: "afterburner".to_owned(),
            size: (1_920, 1_080),
        }
    }
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        let bad = |text: &str| format!("{arg}: cannot read '{text}'");
        match arg.as_str() {
            "--windowed" => options.windowed = true,
            "--scale" => {
                let text = value()?;
                let scale: f32 = text.parse().map_err(|_| bad(&text))?;
                options.scale = scale.clamp(0.5, 1.0);
            }
            "--seed" => {
                let text = value()?;
                options.seed = text.parse().map_err(|_| bad(&text))?;
            }
            "--screenshot" => options.screenshot = Some(value()?.into()),
            "--scene" => options.scene = value()?,
            "--size" => {
                let text = value()?;
                options.size = text
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .filter(|(w, h)| (64..=8_192).contains(w) && (64..=8_192).contains(h))
                    .ok_or_else(|| bad(&text))?;
            }
            _ => return Err(format!("unknown option {arg}\n\n{HELP}")),
        }
    }
    Ok(options)
}

/// Writes a line to the log file and the terminal.
pub(crate) fn log(text: &str) {
    eprintln!("{text}");
    let path = std::env::temp_dir().join("air-dominion.log");
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path);
    if let Ok(mut file) = file {
        // The log is a convenience; the game goes on without it.
        let _ = writeln!(file, "{text}");
    }
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help") {
        println!("{HELP}");
        return std::process::ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == "--version") {
        println!("air-dominion {}", env!("CARGO_PKG_VERSION"));
        return std::process::ExitCode::SUCCESS;
    }
    std::panic::set_hook(Box::new(|info| log(&format!("internal error: {info}"))));
    let result = parse(args.into_iter()).and_then(|options| {
        if options.screenshot.is_some() {
            shots::run(&options)
        } else {
            log(&format!("air-dominion {}", env!("CARGO_PKG_VERSION")));
            app::run(options)
        }
    });
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            log(&error);
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<Options, String> {
        parse(text.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn options_are_read() {
        let options = read("--windowed --scale 0.1 --size 640x360 --scene menu").expect("valid");
        assert!(options.windowed && options.screenshot.is_none());
        assert_eq!((options.scale, options.size), (0.5, (640, 360)));
        assert_eq!(options.scene, "menu");
    }

    #[test]
    fn bad_options_are_explained() {
        assert!(read("--size 12").is_err_and(|e| e.contains("12")));
        assert!(read("--seed").is_err_and(|e| e.contains("value")));
        assert!(read("--fast").is_err_and(|e| e.contains("--fast")));
    }
}
