// Typed access to the Rust simulation. Field offsets match game.rs.

export const HUD = Object.freeze(
  Object.fromEntries(
    [
      "speed", "mach", "altitude", "climb", "heading", "pitch", "roll", "aoa", "g", "fuel",
      "throttle", "reheat", "spool", "health", "ammo", "infrared", "radar", "flares", "weapon", "lock",
      "lockProgress", "target", "range", "closure", "leadX", "leadY", "leadZ", "leadRange", "score", "wave",
      "kills", "bandits", "warning", "bearing", "missileRange", "flags", "firing", "agl", "stage", "stageTime",
      "slip", "time", "whineFrequency", "whineGain", "roarCutoff", "roarGain", "rumbleGain", "windGain",
    ].map((name, index) => [name, index]),
  ),
);

export const JET = Object.freeze({
  stride: 20, id: 0, hostile: 1, status: 2, x: 3, qx: 6, vx: 10, spool: 13, reheat: 14, health: 15, g: 16, aoa: 17, firing: 18, mach: 19,
});

export const BUTTON = Object.freeze({ gun: 1, missile: 2, flares: 4, nextTarget: 8, switchWeapon: 16, airbrake: 32 });

export const EVENT = Object.freeze({ hit: 1, explosion: 2, impact: 3, launch: 4, flare: 5, decoyed: 6, kill: 7, wave: 8 });

let engine;

export async function loadEngine() {
  engine = await import("../pkg/web_bindings.js");
  await engine.default();
  return engine.engineVersion();
}

export const terrainGrid = (x, z, step, count) => engine.terrainGrid(x, z, step, count);

/** One mission. Call `advance` once per frame, then read the snapshots. */
export class Mission {
  constructor({ difficulty = 0.4, demo = false } = {}) {
    this.game = new engine.Game((Math.random() * 0xffffffff) >>> 0, difficulty, demo, false);
    this.demo = demo;
    this.read();
  }

  advance(dt, input) {
    this.game.advance(dt, input.pitch, input.roll, input.yaw, input.throttle, input.pressed, input.held);
    this.read();
  }

  read() {
    this.jets = this.game.jets();
    this.missiles = this.game.missiles();
    this.tracers = this.game.tracers();
    this.flares = this.game.flares();
    this.hud = this.game.hud();
    this.events = this.game.takeEvents();
  }

  resume() {
    this.game.resetClock();
  }

  dispose() {
    this.game.free();
  }
}
