---
name: wasm-webgpu-development
description: Build the browser boundary with wasm-bindgen, winit and wgpu. Use for WASM exports, canvas and surface setup, the event loop, input or the web shell.
---

# WebAssembly and WebGPU development

## 1. Skill name

`wasm-webgpu-development`

## 2. Description

Build the browser boundary with wasm-bindgen, winit and wgpu. Use for WASM exports, canvas and surface setup, the event loop, input or the web shell.

## 3. Scope

In scope:

- `crates/web-bindings` and the script in `web/index.html`.
- Adapter, device and surface lifecycle.
- Keyboard, pointer, focus and visibility events.

Out of scope: render passes and shaders, and game rules.

## 4. Required technical knowledge

- `wasm-bindgen` exports, promises and error conversion.
- WebGPU adapters, limits, features and device loss.
- `winit` application handling on the web, and secure-context rules.

## 5. Workflow

1. Put decisions in a pure function or struct that native tests can call.
2. Keep the exported function thin: convert input, call the logic, convert errors.
3. Build with `wasm-pack build crates/web-bindings --target web --out-dir ../../web/pkg --release`.
4. Serve `web/` over localhost and check the page and console in a WebGPU browser.
5. Repeat with WebGPU disabled to check the error message.

## 6. Engineering standards

- Exports use camelCase names and return `Result<_, JsError>` when they can fail.
- Request only the features and limits that the renderer needs.
- Never block the main thread; asynchronous work uses `async` exports.
- Panics are forwarded to the console by the module's start function.
- `web/pkg` is generated and is never committed.

## 7. Testing requirements

- Test input mapping, frame timing and surface configuration natively.
- Lint for `wasm32-unknown-unknown` as well as the host.
- Check in a real browser before you claim that a page works, and name the browser and version.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| `RuntimeError: unreachable` | A Rust panic. Read the message that the panic hook prints above it. |
| `navigator.gpu` is undefined | The page is not on HTTPS or localhost, or the browser lacks WebGPU. Show a clear message. |
| Surface configuration fails | The canvas is hidden or exceeds device limits. Skip zero sizes and use `SurfaceSize::fit`. |
| Controls stay stuck after switching windows | The key-up event never arrived. Call `InputState::release_all` when focus is lost. |

## 9. Integration rules

- Only this crate may depend on `winit`, `wasm-bindgen` or a window surface.
- Simulation code receives `ControlInputs`, never raw events.
- Pause the simulation and reset the clock when the page is hidden.

## 10. Quality checklist

- [ ] The release WASM build succeeds.
- [ ] The page loads with no console errors.
- [ ] Missing WebGPU produces a readable message.
- [ ] Resize, focus loss and tab switching were tried.
- [ ] The change in WASM size was checked.
