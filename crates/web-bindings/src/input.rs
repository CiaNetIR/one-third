use std::collections::HashSet;

use flight_model::ControlInputs;
use glam::DVec2;
use winit::{event::ElementState, keyboard::KeyCode};

/// Relative pointer movement since the last frame, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PointerDelta(pub DVec2);

/// Keyboard and pointer state gathered from `winit` events.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InputState {
    pressed: HashSet<KeyCode>,
    pointer: PointerDelta,
    throttle: f64,
}

impl InputState {
    /// Throttle travel per second while a throttle key is held.
    const THROTTLE_RATE: f64 = 0.5;

    /// Records a key event.
    pub fn key(&mut self, code: KeyCode, state: ElementState) {
        match state {
            ElementState::Pressed => self.pressed.insert(code),
            ElementState::Released => self.pressed.remove(&code),
        };
    }

    /// Adds relative pointer movement.
    pub fn pointer_moved(&mut self, delta: DVec2) {
        self.pointer.0 += delta;
    }

    /// Returns the accumulated pointer movement and resets it.
    pub fn take_pointer(&mut self) -> PointerDelta {
        std::mem::take(&mut self.pointer)
    }

    /// Releases every key.
    ///
    /// Call this when the page loses focus: the browser does not deliver the
    /// key-up events, and controls would otherwise stay stuck.
    pub fn release_all(&mut self) {
        self.pressed.clear();
        self.pointer = PointerDelta::default();
    }

    /// Moves the throttle and returns the controls for one simulation step.
    ///
    /// S/W pitch up/down, D/A roll, E/Q yaw, Shift/Ctrl throttle, B airbrake.
    pub fn controls(&mut self, dt: f64) -> ControlInputs {
        let throttle_axis = self.axis(KeyCode::ShiftLeft, KeyCode::ControlLeft);
        self.throttle = (self.throttle + throttle_axis * Self::THROTTLE_RATE * dt).clamp(0.0, 1.0);
        ControlInputs {
            pitch: self.axis(KeyCode::KeyS, KeyCode::KeyW),
            roll: self.axis(KeyCode::KeyD, KeyCode::KeyA),
            yaw: self.axis(KeyCode::KeyE, KeyCode::KeyQ),
            throttle: self.throttle,
            airbrake: self.value(KeyCode::KeyB),
            flaps: 0.0,
            gear: 0.0,
            brakes: 0.0,
        }
        .sanitized()
    }

    fn axis(&self, positive: KeyCode, negative: KeyCode) -> f64 {
        self.value(positive) - self.value(negative)
    }

    fn value(&self, code: KeyCode) -> f64 {
        f64::from(u8::from(self.pressed.contains(&code)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opposite_keys_cancel() {
        let mut input = InputState::default();
        input.key(KeyCode::KeyD, ElementState::Pressed);
        assert_eq!(input.controls(0.0).roll, 1.0);
        input.key(KeyCode::KeyA, ElementState::Pressed);
        assert_eq!(input.controls(0.0).roll, 0.0);
    }

    #[test]
    fn throttle_persists_after_release_and_saturates() {
        let mut input = InputState::default();
        input.key(KeyCode::ShiftLeft, ElementState::Pressed);
        assert_eq!(input.controls(1.0).throttle, 0.5);
        assert_eq!(input.controls(10.0).throttle, 1.0);
        input.release_all();
        assert_eq!(input.controls(1.0).throttle, 1.0);
    }

    #[test]
    fn pointer_movement_is_consumed_once() {
        let mut input = InputState::default();
        input.pointer_moved(DVec2::new(2.0, 1.0));
        input.pointer_moved(DVec2::X);
        assert_eq!(input.take_pointer().0, DVec2::new(3.0, 1.0));
        assert_eq!(input.take_pointer(), PointerDelta::default());
    }
}
