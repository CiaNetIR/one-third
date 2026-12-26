//! Browser boundary for AIR DOMINION.
//!
//! This is the only crate that may touch `wasm-bindgen`, `winit` or a `wgpu`
//! surface. Phase 1 exposes the engine version and a WebGPU probe to
//! JavaScript, and provides the tested pieces that the Phase 2 event loop will
//! use: [`FixedTimestep`], [`InputState`] and [`surface_configuration`].

mod frame;
mod input;
mod surface;

pub use frame::{FixedTimestep, FramePlan};
pub use input::{InputState, PointerDelta};
pub use surface::{SurfaceError, SurfaceSize, surface_configuration};

use wasm_bindgen::prelude::*;

/// Hooks the Phase 2 event loop calls on the game.
pub trait BrowserApp {
    /// Called when the canvas size changes, including the first layout.
    fn resized(&mut self, size: SurfaceSize);

    /// Called once per fixed simulation step.
    fn simulate(&mut self, input: &InputState, dt: f64);

    /// Called once per animation frame with an interpolation factor in `0..1`.
    fn render(&mut self, interpolation: f64);

    /// Called when the page is hidden or shown.
    fn visibility_changed(&mut self, visible: bool);
}

/// Runs once when the module is instantiated.
///
/// Forwards Rust panics to the browser console; without this a panic shows up
/// only as `RuntimeError: unreachable`.
#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
}

/// Returns the engine version compiled into this module.
#[wasm_bindgen(js_name = engineVersion)]
pub fn engine_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

/// Requests a WebGPU adapter and returns a short description of it.
///
/// Rejects with a readable message when the browser exposes no usable adapter.
#[wasm_bindgen(js_name = probeWebGpu)]
pub async fn probe_webgpu() -> Result<String, JsError> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::BROWSER_WEBGPU,
        ..Default::default()
    });
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        })
        .await
        .map_err(|error| JsError::new(&format!("no WebGPU adapter: {error}")))?;
    let info = adapter.get_info();
    let limits = adapter.limits();
    let name = if info.name.is_empty() {
        "WebGPU adapter"
    } else {
        &info.name
    };
    Ok(format!(
        "{name}, max texture {} px",
        limits.max_texture_dimension_2d
    ))
}
