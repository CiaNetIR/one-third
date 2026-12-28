//! Keyboard, mouse and gamepad.

use std::collections::HashSet;

use gilrs::{Axis, Button, Gilrs};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::KeyCode;

use simulation::DriveInput;

use crate::commands::{Controls, Menu};

/// State of all devices.
pub(crate) struct Input {
    held: HashSet<KeyCode>,
    pressed: HashSet<KeyCode>,
    buttons: HashSet<MouseButton>,
    clicked: HashSet<MouseButton>,
    pad_pressed: Vec<Button>,
    pad: Option<Gilrs>,
    /// Stick position made by mouse movement.
    stick: (f64, f64),
    look: (f32, f32),
    /// Smoothed keyboard axes: pitch, roll and yaw.
    keys: [f64; 3],
    throttle: f64,
    /// Whether mouse movement flies the aircraft.
    pub(crate) mouse_flight: bool,
    /// Whether the player drives a car; the mouse then turns the camera.
    pub(crate) driving: bool,
}

impl Input {
    pub(crate) fn new() -> Self {
        let pad = Gilrs::new()
            .map_err(|error| crate::log(&format!("no gamepad support: {error}")))
            .ok();
        Self {
            pad,
            ..Self::without_pad()
        }
    }

    /// Input for tests and headless runs.
    pub(crate) fn without_pad() -> Self {
        Self {
            held: HashSet::new(),
            pressed: HashSet::new(),
            buttons: HashSet::new(),
            clicked: HashSet::new(),
            pad_pressed: Vec::new(),
            pad: None,
            stick: (0.0, 0.0),
            look: (0.0, 0.0),
            keys: [0.0; 3],
            throttle: 0.0,
            mouse_flight: true,
            driving: false,
        }
    }

    pub(crate) fn key(&mut self, code: KeyCode, state: ElementState) {
        if state.is_pressed() {
            if self.held.insert(code) {
                self.pressed.insert(code);
            }
        } else {
            self.held.remove(&code);
        }
    }

    pub(crate) fn mouse(&mut self, button: MouseButton, state: ElementState) {
        if state.is_pressed() {
            self.buttons.insert(button);
            self.clicked.insert(button);
        } else {
            self.buttons.remove(&button);
        }
    }

    pub(crate) fn moved(&mut self, dx: f64, dy: f64) {
        if self.held.contains(&KeyCode::KeyC)
            || self.buttons.contains(&MouseButton::Middle)
            || self.driving
        {
            self.look.0 += dx as f32 * 0.004;
            self.look.1 += dy as f32 * 0.004;
        } else if self.mouse_flight {
            self.stick.0 = (self.stick.0 + dx * 0.0022).clamp(-1.0, 1.0);
            self.stick.1 = (self.stick.1 + dy * 0.0026).clamp(-1.0, 1.0);
        }
    }

    /// Lets go of everything, for example when the window loses focus.
    pub(crate) fn release(&mut self) {
        self.held.clear();
        self.buttons.clear();
        self.stick = (0.0, 0.0);
    }

    /// Sets the throttle lever, for example at the start of a mission.
    pub(crate) fn set_throttle(&mut self, value: f64) {
        self.throttle = value;
        self.stick = (0.0, 0.0);
        self.keys = [0.0; 3];
    }

    /// Whether a key went down since the last frame.
    pub(crate) fn hit(&self, code: KeyCode) -> bool {
        self.pressed.contains(&code)
    }

    /// Whether the left mouse button went down since the last frame.
    pub(crate) fn click(&self) -> bool {
        self.clicked.contains(&MouseButton::Left)
    }

    /// Reads the gamepad; call once per frame before the other queries.
    pub(crate) fn poll(&mut self) {
        if let Some(pad) = &mut self.pad {
            while let Some(event) = pad.next_event() {
                if let gilrs::EventType::ButtonPressed(button, _) = event.event {
                    self.pad_pressed.push(button);
                }
            }
        }
    }

    /// Forgets presses; call at the end of each frame.
    pub(crate) fn finish(&mut self) {
        self.pressed.clear();
        self.clicked.clear();
        self.pad_pressed.clear();
        self.look = (0.0, 0.0);
    }

    /// Digits, dots and backspaces that were typed since the last frame.
    pub(crate) fn typed(&self) -> String {
        const DIGITS: [[KeyCode; 10]; 2] = {
            use KeyCode::*;
            [
                [
                    Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
                ],
                [
                    Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7,
                    Numpad8, Numpad9,
                ],
            ]
        };
        let read = |code: &KeyCode| match code {
            KeyCode::Period | KeyCode::NumpadDecimal => Some('.'),
            KeyCode::Backspace => Some('\u{8}'),
            _ => DIGITS
                .iter()
                .find_map(|row| row.iter().position(|digit| digit == code))
                .and_then(|digit| char::from_digit(digit as u32, 10)),
        };
        self.pressed.iter().filter_map(read).collect()
    }

    pub(crate) fn menu(&self) -> Menu {
        let pad = |button| self.pad_pressed.contains(&button);
        Menu {
            up: self.hit(KeyCode::ArrowUp) || self.hit(KeyCode::KeyW) || pad(Button::DPadUp),
            down: self.hit(KeyCode::ArrowDown) || self.hit(KeyCode::KeyS) || pad(Button::DPadDown),
            left: self.hit(KeyCode::ArrowLeft) || self.hit(KeyCode::KeyA) || pad(Button::DPadLeft),
            right: self.hit(KeyCode::ArrowRight)
                || self.hit(KeyCode::KeyD)
                || pad(Button::DPadRight),
            accept: self.hit(KeyCode::Enter) || self.hit(KeyCode::Space) || pad(Button::South),
            back: self.hit(KeyCode::Escape) || pad(Button::Start),
        }
    }

    /// Combines all devices into pilot commands.
    pub(crate) fn controls(&mut self, dt: f64) -> Controls {
        use KeyCode::{
            ArrowDown, ArrowLeft, ArrowRight, ArrowUp, ControlLeft, ControlRight, KeyA, KeyB, KeyD,
            KeyE, KeyF, KeyG, KeyH, KeyL, KeyM, KeyQ, KeyS, KeyT, KeyV, KeyW, KeyX, KeyZ,
            ShiftLeft, ShiftRight, Space, Tab,
        };
        let held = |codes: &[KeyCode]| codes.iter().any(|code| self.held.contains(code));
        let axis = |plus: &[KeyCode], minus: &[KeyCode]| {
            f64::from(u8::from(held(plus))) - f64::from(u8::from(held(minus)))
        };
        let wanted = [
            axis(&[KeyS, ArrowDown], &[KeyW, ArrowUp]),
            axis(&[KeyD, ArrowRight], &[KeyA, ArrowLeft]),
            axis(&[KeyE], &[KeyQ]),
        ];
        let lever = axis(&[ShiftLeft, ShiftRight], &[ControlLeft, ControlRight, KeyZ]);
        for (value, target) in self.keys.iter_mut().zip(wanted) {
            // Keys act like a stick that takes a moment to move.
            let rate = if target == 0.0 { 9.0 } else { 5.0 };
            *value += (target - *value) * (1.0 - (-rate * dt).exp());
        }
        let centre = (-1.3 * dt).exp();
        self.stick = (self.stick.0 * centre, self.stick.1 * centre);

        let mut c = Controls {
            pitch: self.keys[0] + self.stick.1,
            roll: self.keys[1] + self.stick.0,
            yaw: self.keys[2],
            gun: held(&[Space]) || self.buttons.contains(&MouseButton::Left),
            flares: held(&[KeyX]),
            airbrake: held(&[KeyH]),
            brakes: held(&[KeyB]),
            missile: self.hit(KeyM) || self.clicked.contains(&MouseButton::Right),
            target: self.hit(KeyT),
            weapon: self.hit(Tab),
            gear: self.hit(KeyG),
            flaps: false,
            // Flaps in the air, and a car on the ground.
            enter: self.hit(KeyF),
            drive: DriveInput {
                steer: self.keys[1],
                throttle: f64::from(u8::from(held(&[KeyW, ArrowUp]))),
                brake: f64::from(u8::from(held(&[KeyS, ArrowDown]))),
                handbrake: held(&[Space, KeyB]),
                lights: self.hit(KeyL),
                next: self.hit(Tab),
            },
            camera: self.hit(KeyV),
            warp: self.hit(KeyL),
            look: self.look,
            throttle: 0.0,
        };
        let mut lever = lever;
        let gamepad = self
            .pad
            .as_ref()
            .and_then(|pad| pad.gamepads().next().map(|(_, gamepad)| gamepad));
        if let Some(gamepad) = gamepad {
            let axis = |axis| {
                let value = f64::from(gamepad.value(axis));
                let free = (value.abs() - 0.12).max(0.0) / 0.88;
                value.signum() * free.powf(1.5)
            };
            let down = |button| gamepad.is_pressed(button);
            let hit = |button| self.pad_pressed.contains(&button);
            c.pitch -= axis(Axis::LeftStickY);
            c.roll += axis(Axis::LeftStickX);
            c.look.0 += (axis(Axis::RightStickX) * 2.4 * dt) as f32;
            c.look.1 -= (axis(Axis::RightStickY) * 1.8 * dt) as f32;
            c.yaw += f64::from(u8::from(down(Button::RightTrigger)))
                - f64::from(u8::from(down(Button::LeftTrigger)));
            let trigger = |button| {
                gamepad
                    .button_data(button)
                    .map_or(0.0, |data| f64::from(data.value()))
            };
            let (gas, brake) = (
                trigger(Button::RightTrigger2),
                trigger(Button::LeftTrigger2),
            );
            lever += gas - brake;
            c.drive.throttle = c.drive.throttle.max(gas);
            c.drive.brake = c.drive.brake.max(brake);
            c.drive.steer = (c.drive.steer + axis(Axis::LeftStickX)).clamp(-1.0, 1.0);
            c.drive.handbrake |= down(Button::South);
            c.drive.lights |= hit(Button::West);
            c.drive.next |= hit(Button::North);
            c.enter |= hit(Button::DPadRight);
            c.gun |= down(Button::South);
            c.missile |= hit(Button::East);
            c.weapon |= hit(Button::North);
            c.target |= hit(Button::West);
            c.flares |= down(Button::LeftThumb);
            c.camera |= hit(Button::Select);
            c.gear |= hit(Button::DPadUp);
            c.flaps |= hit(Button::DPadLeft);
            c.brakes |= down(Button::DPadDown);
            c.airbrake |= down(Button::DPadDown);
        }
        if !self.driving {
            self.throttle = (self.throttle + lever * 0.75 * dt).clamp(0.0, 1.0);
        }
        c.throttle = self.throttle;
        for axis in [&mut c.pitch, &mut c.roll, &mut c.yaw] {
            *axis = axis.clamp(-1.0, 1.0);
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_move_the_stick_and_presses_act_once() {
        let mut input = Input::without_pad();
        input.key(KeyCode::KeyS, ElementState::Pressed);
        input.key(KeyCode::KeyG, ElementState::Pressed);
        input.key(KeyCode::ShiftLeft, ElementState::Pressed);
        let first = input.controls(0.1);
        assert!(first.pitch > 0.3 && first.gear && first.throttle > 0.05);
        input.finish();
        // Key repeat must not count as a new press.
        input.key(KeyCode::KeyG, ElementState::Pressed);
        let second = input.controls(0.1);
        assert!(second.pitch > first.pitch && !second.gear);
    }

    #[test]
    fn the_same_keys_drive_a_car() {
        let mut input = Input::without_pad();
        input.driving = true;
        for code in [KeyCode::KeyW, KeyCode::KeyD, KeyCode::KeyF, KeyCode::KeyL] {
            input.key(code, ElementState::Pressed);
        }
        input.moved(50.0, 0.0);
        let c = input.controls(0.2);
        assert!(c.drive.throttle > 0.99 && c.drive.steer > 0.5 && c.drive.brake == 0.0);
        assert!(c.enter && c.drive.lights && c.look.0 > 0.0);
        assert_eq!(c.throttle, 0.0, "the lever of the aircraft stays");
    }

    #[test]
    fn the_mouse_stick_returns_to_the_centre() {
        let mut input = Input::without_pad();
        input.moved(400.0, 0.0);
        assert!(input.controls(0.01).roll > 0.8);
        for _ in 0..500 {
            input.controls(0.01);
        }
        assert!(input.controls(0.01).roll.abs() < 0.01);
    }
}
