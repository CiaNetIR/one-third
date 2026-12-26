// Keyboard, mouse, gamepad and touch controls, merged into one command.
import { BUTTON } from "./sim.js";

const KEYS = {
  KeyW: "down", ArrowUp: "down", KeyS: "up", ArrowDown: "up", KeyA: "left", ArrowLeft: "left", KeyD: "right", ArrowRight: "right",
  KeyQ: "yawLeft", KeyE: "yawRight", ShiftLeft: "faster", ShiftRight: "faster", ControlLeft: "slower", ControlRight: "slower", KeyZ: "slower",
  Space: "gun", KeyF: "missile", KeyX: "flares", KeyT: "nextTarget", KeyR: "switchWeapon", KeyB: "airbrake",
};
const PRESSES = { KeyC: "camera", KeyP: "pause", Escape: "pause", KeyM: "mouse", KeyN: "mute" };
// Standard gamepad layout: A gun, B flares, X missile, Y next target.
const PAD = { 0: "gun", 1: "flares", 2: "missile", 3: "nextTarget", 4: "yawLeft", 5: "yawRight", 10: "switchWeapon" };

export class Input {
  constructor(surface, actions) {
    this.surface = surface;
    this.actions = actions;
    this.active = false;
    this.invert = false;
    this.mouseFlight = false;
    this.down = new Map(); // control name -> number of sources holding it
    this.edge = 0;
    this.axes = { pitch: 0, roll: 0, yaw: 0 };
    this.throttle = 0.75;
    this.stick = { x: 0, y: 0, id: null };
    this.mouse = { x: 0, y: 0 };
    this.padBefore = [];
    this.touch = matchMedia("(pointer: coarse)").matches || (navigator.maxTouchPoints > 1 && !matchMedia("(any-pointer: fine)").matches);
    this.keyboard();
    this.pointer();
    this.touchControls();
  }

  press(name) {
    this.down.set(name, (this.down.get(name) ?? 0) + 1);
    if (BUTTON[name]) this.edge |= BUTTON[name];
  }

  lift(name) {
    const count = (this.down.get(name) ?? 0) - 1;
    if (count > 0) this.down.set(name, count);
    else this.down.delete(name);
  }

  releaseAll() {
    this.down.clear();
    this.edge = 0;
    this.stick.x = this.stick.y = 0;
    this.stick.id = null;
    this.keys.clear();
    this.placeKnob();
    document.querySelectorAll(".pad-button.on").forEach((node) => node.classList.remove("on"));
  }

  keyboard() {
    this.keys = new Set();
    addEventListener("keydown", (event) => {
      if (event.repeat || event.metaKey || event.altKey) return;
      const action = PRESSES[event.code];
      if (action) this.actions[action]?.();
      if (!this.active) return;
      const name = KEYS[event.code];
      if (!name) return;
      // Also stops the browser from scrolling or acting on Ctrl shortcuts.
      event.preventDefault();
      if (this.keys.has(event.code)) return;
      this.keys.add(event.code);
      this.press(name);
    });
    addEventListener("keyup", (event) => {
      if (this.keys.delete(event.code)) this.lift(KEYS[event.code]);
    });
    addEventListener("blur", () => this.releaseAll());
  }

  pointer() {
    const { surface } = this;
    const buttons = { 0: "gun", 2: "missile" };
    surface.addEventListener("contextmenu", (event) => event.preventDefault());
    surface.addEventListener("pointerdown", (event) => {
      if (event.pointerType === "mouse" && this.active) {
        const name = buttons[event.button];
        if (!name) return;
        surface.setPointerCapture(event.pointerId);
        this.held = { ...this.held, [event.button]: name };
        this.press(name);
      } else if (event.pointerType !== "mouse") this.drag = { id: event.pointerId, x: event.clientX, y: event.clientY };
    });
    addEventListener("pointerup", (event) => {
      if (event.pointerType === "mouse" && this.held?.[event.button]) {
        this.lift(this.held[event.button]);
        delete this.held[event.button];
      }
      if (this.drag?.id === event.pointerId) this.drag = null;
    });
    addEventListener("pointermove", (event) => {
      if (event.pointerType === "mouse") {
        const size = Math.min(innerWidth, innerHeight) * 0.42;
        this.mouse.x = Math.max(-1, Math.min(1, (event.clientX - innerWidth / 2) / size));
        this.mouse.y = Math.max(-1, Math.min(1, (event.clientY - innerHeight / 2) / size));
        if (!this.mouseFlight && !event.buttons) this.actions.orbit?.(event.movementX * 0.004, event.movementY * 0.004);
      } else if (this.drag?.id === event.pointerId) {
        this.actions.orbit?.((event.clientX - this.drag.x) * 0.008, (event.clientY - this.drag.y) * 0.008);
        this.drag.x = event.clientX;
        this.drag.y = event.clientY;
      }
    });
    surface.addEventListener("wheel", (event) => {
      event.preventDefault();
      if (this.active) this.throttle = Math.min(1, Math.max(0, this.throttle - Math.sign(event.deltaY) * 0.05));
    }, { passive: false });
  }

  touchControls() {
    const zone = document.getElementById("stick"), knob = document.getElementById("knob");
    const slider = document.getElementById("throttle");
    this.placeKnob = () => {
      const r = zone.clientWidth * 0.34;
      knob.style.transform = `translate(-50%, -50%) translate(${this.stick.x * r}px, ${this.stick.y * r}px)`;
    };
    const steer = (event) => {
      const box = zone.getBoundingClientRect(), r = box.width * 0.34;
      let x = (event.clientX - box.left - box.width / 2) / r, y = (event.clientY - box.top - box.height / 2) / r;
      const length = Math.hypot(x, y);
      if (length > 1) [x, y] = [x / length, y / length];
      this.stick.x = x;
      this.stick.y = y;
      this.placeKnob();
    };
    zone.addEventListener("pointerdown", (event) => {
      if (this.stick.id !== null) return;
      this.stick.id = event.pointerId;
      zone.setPointerCapture(event.pointerId);
      steer(event);
    });
    zone.addEventListener("pointermove", (event) => event.pointerId === this.stick.id && steer(event));
    const centre = (event) => {
      if (event.pointerId !== this.stick.id) return;
      this.stick = { x: 0, y: 0, id: null };
      this.placeKnob();
    };
    zone.addEventListener("pointerup", centre);
    zone.addEventListener("pointercancel", centre);

    const slide = (event) => {
      const box = slider.getBoundingClientRect();
      const value = 1 - (event.clientY - box.top - 14) / (box.height - 28);
      this.throttle = Math.min(1, Math.max(0, value));
    };
    slider.addEventListener("pointerdown", (event) => {
      slider.setPointerCapture(event.pointerId);
      slide(event);
    });
    slider.addEventListener("pointermove", (event) => slider.hasPointerCapture(event.pointerId) && slide(event));

    for (const button of document.querySelectorAll(".pad-button")) {
      const { control, action } = button.dataset;
      const release = () => {
        if (!button.classList.contains("on")) return;
        button.classList.remove("on");
        if (control) this.lift(control);
      };
      button.addEventListener("pointerdown", (event) => {
        event.preventDefault();
        button.setPointerCapture(event.pointerId);
        button.classList.add("on");
        if (control) this.press(control);
        else this.actions[action]?.();
        navigator.vibrate?.(12);
      });
      button.addEventListener("pointerup", release);
      button.addEventListener("pointercancel", release);
    }
    // iOS ignores user-scalable=no; block its pinch gesture as well.
    for (const name of ["gesturestart", "gesturechange", "dblclick"]) document.addEventListener(name, (event) => event.preventDefault());
    document.addEventListener("touchmove", (event) => !event.target.closest?.(".scroll") && event.preventDefault(), { passive: false });
  }

  gamepad() {
    const pad = [...(navigator.getGamepads?.() ?? [])].find((candidate) => candidate?.connected);
    if (!pad) return null;
    pad.buttons.forEach((button, i) => {
      const before = this.padBefore[i] ?? false;
      if (button.pressed !== before) {
        if (PAD[i]) (button.pressed ? this.press : this.lift).call(this, PAD[i]);
        if (button.pressed && i === 9) this.actions.pause?.();
        if (button.pressed && i === 8) this.actions.camera?.();
      }
      this.padBefore[i] = button.pressed;
    });
    const dead = (v = 0) => (Math.abs(v) < 0.12 ? 0 : (v - Math.sign(v) * 0.12) / 0.88);
    return { x: dead(pad.axes[0]), y: dead(pad.axes[1]), yaw: dead(pad.axes[2]), throttle: (pad.buttons[7]?.value ?? 0) - (pad.buttons[6]?.value ?? 0) };
  }

  /** Reads every device and returns the command for this frame. */
  sample(dt) {
    const pad = this.gamepad();
    const key = (name) => (this.down.has(name) ? 1 : 0);
    let pitch = key("up") - key("down"), roll = key("right") - key("left"), yaw = key("yawRight") - key("yawLeft");
    // Keys ramp towards full deflection; analogue inputs act at once.
    const approach = (axis, wanted) => {
      const rate = wanted === 0 ? 7 : 4.2;
      const step = rate * dt, delta = wanted - this.axes[axis];
      this.axes[axis] += Math.max(-step, Math.min(step, delta));
      return this.axes[axis];
    };
    pitch = approach("pitch", pitch);
    roll = approach("roll", roll);
    yaw = approach("yaw", yaw);
    const curve = (v) => 0.55 * v + 0.45 * v ** 3;
    const invert = this.invert ? -1 : 1;
    const analogue = [];
    if (this.stick.id !== null) analogue.push([this.stick.x, this.stick.y]);
    if (pad) {
      analogue.push([pad.x, pad.y]);
      yaw += pad.yaw;
      this.throttle += pad.throttle * 0.7 * dt;
    }
    if (this.mouseFlight && !this.touch) analogue.push([this.mouse.x, this.mouse.y]);
    for (const [x, y] of analogue) {
      roll += curve(x);
      pitch += curve(y);
    }
    this.throttle = Math.min(1, Math.max(0, this.throttle + (key("faster") - key("slower")) * 0.75 * dt));
    let held = 0;
    for (const name of this.down.keys()) held |= BUTTON[name] ?? 0;
    const pressed = this.edge;
    this.edge = 0;
    const clamp = (v) => Math.max(-1, Math.min(1, v));
    return { pitch: clamp(pitch * invert), roll: clamp(roll), yaw: clamp(yaw), throttle: this.throttle, pressed, held };
  }
}
