//! AIR DOMINION for Windows and Linux.
//!
//! The same simulation crates as in the browser, drawn by a `wgpu` renderer on
//! DirectX 12 or Vulkan. Run with `--help` for the command line.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(not(target_os = "ios"))]
fn main() -> std::process::ExitCode {
    desktop_app::run()
}

/// The iOS app uses the library through the `ios-app` crate.
#[cfg(target_os = "ios")]
fn main() {}
