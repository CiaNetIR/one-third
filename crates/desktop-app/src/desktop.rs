//! Command line of the Windows and Linux program.

use std::path::{Path, PathBuf};

use crate::assets::{Store, write_pack};
use crate::render::MODEL_NAMES;
use crate::{app, log, shots};

const HELP: &str = "AIR DOMINION

Usage: air-dominion [options]

  --windowed             start in a window instead of full screen
  --scale <0.5..1>       resolution of the 3D scene relative to the window
  --seed <number>        seed of the mission
  --screenshot <file>    render one picture without a window and exit
  --scene <name>         scene for --screenshot: loading, menu, tehran, alborz,
                         airliner, airport, space, station, reentry, gulf,
                         bushehr, yasuj, dehdasht, lan, lan-flight, touch-lan,
                         runway, takeoff, afterburner, combat, vapour, cockpit,
                         airbase, forest, coast, touch, touch-cockpit,
                         touch-menu, touch-loading
  --size <WxH>           size of the picture, 1920x1080 by default
  --pack <file>          write a copy of the program that carries its assets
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
    pub(crate) pack: Option<PathBuf>,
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
            pack: None,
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
            "--pack" => options.pack = Some(value()?.into()),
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

/// Writes this program and its assets into one file.
fn pack(target: &Path) -> Result<(), String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let store = Store::open()?;
    if matches!(store, Store::Pack { .. }) {
        return Err("this program already carries its assets".to_owned());
    }
    let names: Vec<String> = MODEL_NAMES
        .iter()
        .map(|name| format!("models/{name}.gltf"))
        .collect();
    write_pack(&program, &store, &names, target)
        .map_err(|error| format!("{}: {error}", target.display()))
}

/// Runs the program with the arguments of the process.
pub fn run() -> std::process::ExitCode {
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
        if let Some(target) = &options.pack {
            pack(target)
        } else if options.screenshot.is_some() {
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
