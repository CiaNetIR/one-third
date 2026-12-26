// Head-up display, drawn on a 2D canvas above the 3D view.
import * as THREE from "three";
import { HUD, JET } from "./sim.js";

const GREEN = "#7dffb2", DIM = "rgba(150,255,195,0.8)", AMBER = "#ffc34d", RED = "#ff5a48", BLUE = "#7fd0ff";
const CALLSIGNS = ["VIPER", "COBRA", "RAPTOR", "JACKAL", "HAWK", "MAMBA", "ORION", "SABRE", "TALON", "WRAITH"];
const RADAR_RANGE = 12000;

export const callsign = (id) => (id === 0 ? "YOU" : `${CALLSIGNS[id % CALLSIGNS.length]} ${(id % 9) + 1}`);

export class Hud {
  constructor(canvas) {
    this.canvas = canvas;
    this.g = canvas.getContext("2d");
    this.feed = [];
    this.marker = { time: -9, kill: false };
    this.banner = { text: "", time: -9, color: GREEN };
    this.damage = -9;
    this.v = new THREE.Vector3();
  }

  resize(width, height, ratio, touch) {
    this.w = width;
    this.h = height;
    this.touch = touch;
    this.canvas.width = Math.round(width * ratio);
    this.canvas.height = Math.round(height * ratio);
    this.ratio = ratio;
    this.u = Math.min(Math.max(Math.min(width, height) / 760, 0.72), 1.35);
    const style = getComputedStyle(document.documentElement);
    const inset = (side) => parseFloat(style.getPropertyValue(`--safe-${side}`)) || 0;
    this.safe = { top: inset("top"), right: inset("right"), bottom: inset("bottom"), left: inset("left") };
  }

  announce(text, time, color = GREEN) {
    this.banner = { text, time, color };
  }

  kill(text, time, color) {
    this.feed.unshift({ text, time, color });
    this.feed.length = Math.min(this.feed.length, 4);
  }

  hit(time, kill) {
    this.marker = { time, kill };
  }

  /** Screen position of a world point, or null when it is behind the camera. */
  project(x, y, z, camera) {
    const v = this.v.set(x, y, z).applyMatrix4(camera.matrixWorldInverse);
    const behind = v.z > -0.5;
    v.applyMatrix4(camera.projectionMatrix);
    return { x: ((v.x + 1) / 2) * this.w, y: ((1 - v.y) / 2) * this.h, behind };
  }

  text(string, x, y, size = 13, align = "left", color = GREEN) {
    const { g } = this;
    g.font = `600 ${size * this.u}px "SFMono-Regular", Consolas, "DejaVu Sans Mono", monospace`;
    g.textAlign = align;
    g.textBaseline = "middle";
    g.fillStyle = color;
    g.fillText(string, x, y);
  }

  line(...points) {
    const { g } = this;
    g.beginPath();
    points.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y)));
    g.stroke();
  }

  draw(mission, camera, view, time) {
    const { g, w, h, u } = this;
    const { hud, jets } = mission;
    g.setTransform(this.ratio, 0, 0, this.ratio, 0, 0);
    g.clearRect(0, 0, w, h);
    if (mission.demo) return;
    g.strokeStyle = g.fillStyle = GREEN;
    g.lineWidth = 1.5 * u;
    g.shadowColor = "rgba(0,18,8,0.85)";
    g.shadowBlur = 2;
    g.lineJoin = "round";

    const position = new THREE.Vector3().fromArray(jets, JET.x);
    const attitude = new THREE.Quaternion().fromArray(jets, JET.qx);
    const velocity = new THREE.Vector3().fromArray(jets, JET.vx);
    const alive = hud[HUD.stage] !== 2;

    if (alive) {
      if (view !== "tactical") this.flightSymbols(hud, camera, position, attitude, velocity);
      this.targets(mission, camera, position, attitude, view, time);
      this.warnings(hud, time);
    }
    if (this.touch) this.compact(hud);
    else this.tapes(hud);
    this.radar(mission, attitude, time);
    this.stores(hud, time);
    this.header(hud, time);

    const since = time - this.marker.time;
    if (since < 0.28) {
      const size = (this.marker.kill ? 17 : 10) * u * (1 + since);
      g.strokeStyle = this.marker.kill ? RED : "#ffffff";
      g.lineWidth = 2.4 * u;
      const c = this.boresight ?? { x: w / 2, y: h / 2 };
      for (const [a, b] of [[1, 1], [1, -1], [-1, 1], [-1, -1]]) this.line([c.x + a * size * 0.45, c.y + b * size * 0.45], [c.x + a * size, c.y + b * size]);
    }
    const hurt = time - this.damage;
    if (hurt < 0.6 || (alive && hud[HUD.health] < 0.3)) {
      g.shadowBlur = 0;
      const strength = Math.max(0.5 * (1 - hurt / 0.6), hud[HUD.health] < 0.3 ? 0.16 + 0.07 * Math.sin(time * 5) : 0);
      const edge = g.createRadialGradient(w / 2, h / 2, Math.min(w, h) * 0.36, w / 2, h / 2, Math.hypot(w, h) / 2);
      edge.addColorStop(0, "rgba(190,20,10,0)");
      edge.addColorStop(1, `rgba(190,20,10,${strength})`);
      g.fillStyle = edge;
      g.fillRect(0, 0, w, h);
    }
    // Blackout at sustained high g.
    this.strain = (this.strain ?? 0) + ((Math.max(hud[HUD.g] - 7.2, 0) / 1.8) - (this.strain ?? 0)) * 0.03;
    if (this.strain > 0.04 && alive) {
      g.shadowBlur = 0;
      const tunnel = g.createRadialGradient(w / 2, h / 2, Math.min(w, h) * 0.32, w / 2, h / 2, Math.hypot(w, h) * 0.55);
      tunnel.addColorStop(0, "rgba(0,0,0,0)");
      tunnel.addColorStop(1, `rgba(0,0,0,${Math.min(this.strain, 1) * 0.72})`);
      g.fillStyle = tunnel;
      g.fillRect(0, 0, w, h);
    }
  }

  flightSymbols(hud, camera, position, attitude, velocity) {
    const { g, u, w, h } = this;
    const far = (d) => this.project(position.x + d.x * 3000, position.y + d.y * 3000, position.z + d.z * 3000, camera);
    const nose = far(new THREE.Vector3(0, 0, -1).applyQuaternion(attitude));
    this.boresight = nose.behind ? null : nose;

    // Pitch ladder: real directions, so it stays glued to the horizon.
    const heading = THREE.MathUtils.degToRad(hud[HUD.heading]);
    const reach = Math.min(w, h) * 0.34;
    const centre = this.boresight ?? { x: w / 2, y: h / 2 };
    g.save();
    g.beginPath();
    g.arc(centre.x, centre.y, reach, 0, 7);
    g.clip();
    for (let degrees = -80; degrees <= 80; degrees += this.touch ? 20 : 10) {
      const p = THREE.MathUtils.degToRad(degrees);
      if (Math.abs(degrees - hud[HUD.pitch]) > 32) continue;
      const at = (offset) => {
        const yaw = heading + offset / Math.max(Math.cos(p), 0.2);
        return far(new THREE.Vector3(Math.sin(yaw) * Math.cos(p), Math.sin(p), -Math.cos(yaw) * Math.cos(p)));
      };
      const span = degrees === 0 ? 0.42 : 0.12, gap = 0.045;
      const [a, b, c, d] = [at(-span), at(-gap), at(gap), at(span)];
      if (a.behind || d.behind) continue;
      g.strokeStyle = degrees === 0 ? GREEN : DIM;
      g.setLineDash(degrees < 0 ? [7 * u, 5 * u] : []);
      this.line([a.x, a.y], [b.x, b.y]);
      this.line([c.x, c.y], [d.x, d.y]);
      g.setLineDash([]);
      if (degrees !== 0) {
        this.text(`${Math.abs(degrees)}`, a.x - 12 * u, a.y, 11, "center", DIM);
        this.text(`${Math.abs(degrees)}`, d.x + 12 * u, d.y, 11, "center", DIM);
      }
    }
    g.restore();
    g.strokeStyle = GREEN;

    if (this.boresight) {
      // Gun cross.
      const { x, y } = this.boresight, s = 9 * u;
      this.line([x - 2.2 * s, y], [x - 0.7 * s, y]);
      this.line([x + 0.7 * s, y], [x + 2.2 * s, y]);
      this.line([x, y - 1.6 * s], [x, y - 0.6 * s]);
      this.line([x, y + 0.6 * s], [x, y + 1.6 * s]);
      g.fillRect(x - 1.2 * u, y - 1.2 * u, 2.4 * u, 2.4 * u);
    }
    const path = velocity.lengthSq() > 100 ? far(velocity.clone().normalize()) : null;
    if (path && !path.behind) {
      // Flight path marker.
      const r = 6 * u;
      g.beginPath();
      g.arc(path.x, path.y, r, 0, 7);
      g.stroke();
      this.line([path.x - r * 2.4, path.y], [path.x - r, path.y]);
      this.line([path.x + r, path.y], [path.x + r * 2.4, path.y]);
      this.line([path.x, path.y - r], [path.x, path.y - r * 2]);
    }
  }

  targets(mission, camera, position, attitude, view, time) {
    const { g, u, w, h } = this;
    const { hud, jets, missiles } = mission;
    const selected = hud[HUD.target];
    for (let i = JET.stride; i < jets.length; i += JET.stride) {
      if (jets[i + JET.status] !== 0) continue;
      const id = jets[i];
      const [x, y, z] = [jets[i + 3], jets[i + 4], jets[i + 5]];
      const range = position.distanceTo(this.v.set(x, y, z));
      const p = this.project(x, y, z, camera);
      const on = !p.behind && p.x > 0 && p.x < w && p.y > 0 && p.y < h;
      const chosen = id === selected;
      if (on) {
        const locked = chosen && hud[HUD.lock] === 2;
        const color = locked ? RED : chosen ? AMBER : "rgba(255,120,90,0.85)";
        const s = (chosen ? 15 : 9) * u;
        g.strokeStyle = color;
        g.lineWidth = (chosen ? 2 : 1.3) * u;
        g.strokeRect(p.x - s, p.y - s, s * 2, s * 2);
        if (chosen) {
          // The seeker circle closes in on the box and becomes a diamond.
          const progress = hud[HUD.lockProgress];
          if (locked) {
            const d = s * 1.55 * (1 + 0.05 * Math.sin(time * 22));
            this.line([p.x, p.y - d], [p.x + d, p.y], [p.x, p.y + d], [p.x - d, p.y], [p.x, p.y - d]);
            this.text("SHOOT", p.x, p.y - d - 11 * u, 13, "center", RED);
          } else if (hud[HUD.lock] === 1) {
            g.setLineDash([5 * u, 4 * u]);
            g.beginPath();
            g.arc(p.x, p.y, s * (3.4 - 2 * progress), time * 3, time * 3 + 6.283);
            g.stroke();
            g.setLineDash([]);
          }
          // The label moves to the left of the box near the right edge.
          const flip = p.x + s + 80 * u > w;
          const side = p.x + (flip ? -1 : 1) * (s * 1.6 + 7 * u);
          this.text(`${(range / 1000).toFixed(1)} km`, side, p.y - 7 * u, 12, flip ? "right" : "left", color);
          this.text(callsign(id), side, p.y + 8 * u, 12, flip ? "right" : "left", color);
          const health = jets[i + JET.health];
          g.fillStyle = "rgba(0,0,0,0.45)";
          g.fillRect(p.x - s, p.y + s + 5 * u, s * 2, 3 * u);
          g.fillStyle = health > 0.5 ? AMBER : RED;
          g.fillRect(p.x - s, p.y + s + 5 * u, s * 2 * health, 3 * u);
        }
      } else if (chosen) {
        // Arrow towards a target outside the view.
        const local = this.v.set(x, y, z).applyMatrix4(camera.matrixWorldInverse);
        const angle = Math.atan2(-local.y, local.x);
        const r = Math.min(w, h) * 0.33;
        g.save();
        g.translate(w / 2 + Math.cos(angle) * r, h / 2 + Math.sin(angle) * r);
        g.rotate(angle);
        g.fillStyle = AMBER;
        g.beginPath();
        g.moveTo(13 * u, 0);
        g.lineTo(-7 * u, 8 * u);
        g.lineTo(-3 * u, 0);
        g.lineTo(-7 * u, -8 * u);
        g.fill();
        g.restore();
        this.text(`${(range / 1000).toFixed(1)}`, w / 2 + Math.cos(angle) * (r - 22 * u), h / 2 + Math.sin(angle) * (r - 22 * u), 11, "center", AMBER);
      }
    }

    // Lead pipper: put the gun cross on it and fire.
    if (hud[HUD.leadRange] > 0 && view !== "tactical") {
      const p = this.project(position.x + hud[HUD.leadX] * 3000, position.y + hud[HUD.leadY] * 3000, position.z + hud[HUD.leadZ] * 3000, camera);
      if (!p.behind) {
        const near = hud[HUD.leadRange] < 1100;
        const aim = this.boresight ? Math.hypot(p.x - this.boresight.x, p.y - this.boresight.y) : 999;
        g.strokeStyle = g.fillStyle = near && aim < 15 * u ? RED : near ? GREEN : DIM;
        g.lineWidth = 2 * u;
        const r = 17 * u;
        g.beginPath();
        g.arc(p.x, p.y, r, 0, 7);
        g.stroke();
        // The inner arc shows the range to the target.
        g.lineWidth = 3.4 * u;
        g.beginPath();
        g.arc(p.x, p.y, r - 4 * u, -Math.PI / 2, -Math.PI / 2 + 6.283 * Math.min(hud[HUD.leadRange] / 2600, 1));
        g.stroke();
        g.beginPath();
        g.arc(p.x, p.y, 2 * u, 0, 7);
        g.fill();
      }
    }
    for (let i = 0; i < missiles.length; i += 10) {
      if (!missiles[i + 9]) continue;
      const p = this.project(missiles[i + 1], missiles[i + 2], missiles[i + 3], camera);
      if (p.behind) continue;
      g.strokeStyle = RED;
      g.lineWidth = 2 * u;
      const s = 9 * u;
      this.line([p.x, p.y - s], [p.x + s, p.y + s * 0.8], [p.x - s, p.y + s * 0.8], [p.x, p.y - s]);
    }
  }

  warnings(hud, time) {
    const { g, u, w, h } = this;
    const blink = Math.sin(time * 14) > -0.35;
    const flags = hud[HUD.flags];
    const top = h * (this.touch && h > w ? 0.27 : 0.215);
    if (hud[HUD.warning] === 3) {
      if (blink) this.plate(`MISSILE  ${(hud[HUD.missileRange] / 1000).toFixed(1)} km`, w / 2, top, RED);
      // Bearing arc: up is ahead, down is behind.
      const angle = hud[HUD.bearing] - Math.PI / 2, r = Math.min(w, h) * 0.24;
      g.strokeStyle = RED;
      g.lineWidth = 5 * u;
      g.beginPath();
      g.arc(w / 2, h / 2, r, angle - 0.16, angle + 0.16);
      g.stroke();
    } else if (hud[HUD.warning] === 2) this.text("RWR  LOCK", w / 2, top, 14, "center", AMBER);
    if (flags & 2 && blink) this.plate("PULL UP", w / 2, h * 0.64, RED);
    else if (flags & 1 && blink) this.plate("STALL", w / 2, h * 0.64, AMBER);
    else if (flags & 8) this.plate("LEAVING COMBAT AREA", w / 2, h * 0.64, AMBER);
    if (flags & 4) this.text("BINGO FUEL", w / 2, h * 0.70, 13, "center", AMBER);
  }

  plate(string, x, y, color) {
    const { g, u } = this;
    g.font = `700 ${19 * u}px ui-monospace, Consolas, monospace`;
    const half = g.measureText(string).width / 2 + 14 * u;
    g.shadowBlur = 0;
    g.fillStyle = "rgba(10,4,2,0.55)";
    g.fillRect(x - half, y - 15 * u, half * 2, 30 * u);
    g.strokeStyle = color;
    g.lineWidth = 1.8 * u;
    g.strokeRect(x - half, y - 15 * u, half * 2, 30 * u);
    this.text(string, x, y + 1, 18, "center", color);
    g.shadowBlur = 3;
  }

  tapes(hud) {
    const { g, w, h, u } = this;
    const mid = h * 0.47, tall = 118 * u;
    const inset = Math.min(w * 0.23, 330 * u);
    const tape = (x, side, value, step, labelled, scale, format) => {
      g.save();
      g.beginPath();
      g.rect(side < 0 ? x - 70 * u : x, mid - tall, 70 * u, tall * 2);
      g.clip();
      g.strokeStyle = DIM;
      g.lineWidth = 1.2 * u;
      const first = Math.ceil((value - tall / scale) / step) * step;
      for (let v = first; v <= value + tall / scale; v += step) {
        if (v < 0) continue;
        const y = mid - (v - value) * scale;
        const major = Math.round(v / step) % labelled === 0;
        this.line([x, y], [x + side * (major ? 11 : 6) * u, y]);
        if (major) this.text(format(v), x + side * 16 * u, y, 11, side < 0 ? "right" : "left", DIM);
      }
      g.restore();
      g.strokeStyle = GREEN;
      const bx = side < 0 ? x - 84 * u : x + 8 * u;
      g.fillStyle = "rgba(4,16,10,0.72)";
      g.fillRect(bx, mid - 13 * u, 76 * u, 26 * u);
      g.strokeRect(bx, mid - 13 * u, 76 * u, 26 * u);
      this.text(format(value), bx + 68 * u, mid, 17, "right");
    };
    const left = w / 2 - inset, right = w / 2 + inset;
    tape(left, -1, hud[HUD.speed], 20, 5, 0.62 * u, (v) => `${Math.round(v)}`);
    tape(right, 1, hud[HUD.altitude], 200, 5, 0.058 * u, (v) => `${Math.round(v)}`);
    this.text("KT", left - 84 * u, mid - 24 * u, 11, "left", DIM);
    this.text("FT", right + 84 * u, mid - 24 * u, 11, "right", DIM);
    const under = mid + tall + 14 * u;
    this.text(`M  ${hud[HUD.mach].toFixed(2)}`, left - 84 * u, under, 13);
    this.text(`G  ${hud[HUD.g].toFixed(1)}`, left - 84 * u, under + 18 * u, 13, "left", hud[HUD.g] > 8 ? AMBER : GREEN);
    this.text(`α  ${hud[HUD.aoa].toFixed(1)}`, left - 84 * u, under + 36 * u, 13, "left", hud[HUD.aoa] > 22 ? AMBER : GREEN);
    this.text(`VS ${(hud[HUD.climb] / 1000).toFixed(1)}k`, right + 84 * u, under, 13, "right");
    if (hud[HUD.agl] < 1500) this.text(`R  ${Math.round(hud[HUD.agl] * 3.281)}`, right + 84 * u, under + 18 * u, 13, "right", hud[HUD.agl] < 200 ? AMBER : GREEN);
  }

  compact(hud) {
    const { w, h, u, safe } = this;
    const portrait = h > w;
    const y = portrait ? h * 0.36 : h * 0.40;
    const x = portrait ? 12 + safe.left : Math.max(w * 0.2, 120) + safe.left;
    const r = w - (portrait ? 12 + safe.right : Math.max(w * 0.2, 120) + safe.right);
    this.text(`${Math.round(hud[HUD.speed])}`, x, y, 22);
    this.text(`KT  M${hud[HUD.mach].toFixed(2)}`, x, y + 18 * u, 12, "left", DIM);
    this.text(`G ${hud[HUD.g].toFixed(1)}  α ${hud[HUD.aoa].toFixed(0)}`, x, y + 35 * u, 12, "left", hud[HUD.g] > 8 ? AMBER : DIM);
    this.text(`${Math.round(hud[HUD.altitude])}`, r, y, 22, "right");
    this.text(`FT  VS ${(hud[HUD.climb] / 1000).toFixed(1)}k`, r, y + 18 * u, 12, "right", DIM);
  }

  /** Heading tape, score and the message feed. */
  header(hud, time) {
    const { g, w, h, u, safe } = this;
    const top = safe.top + 26 * u;
    const width = Math.min(w * 0.34, 250 * u), scale = width / 60;
    const portrait = this.touch && h > w;
    const y = portrait ? top + 46 * u : top;
    g.strokeStyle = DIM;
    g.lineWidth = 1.2 * u;
    const heading = hud[HUD.heading];
    for (let d = Math.ceil((heading - 30) / 5) * 5; d <= heading + 30; d += 5) {
      const x = w / 2 + (d - heading) * scale;
      const major = d % 10 === 0;
      this.line([x, y + 9 * u], [x, y + (major ? 17 : 13) * u]);
      const name = ((d % 360) + 360) % 360;
      if (d % 30 === 0) this.text({ 0: "N", 90: "E", 180: "S", 270: "W" }[name] ?? `${name / 10}`, x, y + 27 * u, 12, "center");
    }
    g.fillStyle = "rgba(4,16,10,0.72)";
    g.fillRect(w / 2 - 22 * u, y - 13 * u, 44 * u, 20 * u);
    g.strokeStyle = GREEN;
    g.strokeRect(w / 2 - 22 * u, y - 13 * u, 44 * u, 20 * u);
    this.text(`${Math.round(heading) % 360}`.padStart(3, "0"), w / 2, y - 3 * u, 14, "center");

    const right = w - safe.right - (this.touch ? 60 : 72) * (this.touch ? 1 : u);
    this.text(`${Math.round(hud[HUD.score])}`.padStart(6, "0"), right, top - 6 * u, 20, "right");
    this.text(`WAVE ${hud[HUD.wave]}  ·  BANDITS ${hud[HUD.bandits]}`, right, top + 14 * u, 12, "right", DIM);
    this.feed = this.feed.filter((entry) => time - entry.time < 6);
    this.feed.forEach((entry, i) => {
      g.globalAlpha = Math.min(1, (6 - (time - entry.time)) / 1.5);
      this.text(entry.text, right, top + ((portrait ? 92 : 36) + i * 18) * u, 12, "right", entry.color);
      g.globalAlpha = 1;
    });
    const age = time - this.banner.time;
    if (age < 3) {
      g.globalAlpha = Math.min(1, age * 4, (3 - age) * 1.4);
      this.text(this.banner.text, w / 2, h * (portrait ? 0.225 : 0.155), 22, "center", this.banner.color);
      g.globalAlpha = 1;
    } else if (hud[HUD.stage] === 1) {
      this.text(`NEXT WAVE IN ${Math.ceil(hud[HUD.stageTime])}  ·  REARMING`, w / 2, h * (portrait ? 0.225 : 0.155), 15, "center", BLUE);
    }
  }

  radar(mission, attitude, time) {
    const { g, w, h, u, safe } = this;
    const { hud, jets, missiles } = mission;
    const r = (this.touch ? 46 : 78) * u;
    const x = safe.left + r + 14, y = this.touch ? safe.top + r + 14 : h - safe.bottom - r - 18;
    g.save();
    g.shadowBlur = 0;
    g.fillStyle = "rgba(3,16,10,0.55)";
    g.strokeStyle = DIM;
    g.lineWidth = 1.3 * u;
    g.beginPath();
    g.arc(x, y, r, 0, 7);
    g.fill();
    g.stroke();
    g.clip();
    g.globalAlpha = 0.45;
    g.beginPath();
    g.arc(x, y, r / 2, 0, 7);
    g.stroke();
    this.line([x, y], [x - r * 0.62, y - r]);
    this.line([x, y], [x + r * 0.62, y - r]);
    const sweep = -Math.PI / 2 + Math.sin(time * 1.7) * 0.55;
    this.line([x, y], [x + Math.cos(sweep) * r, y + Math.sin(sweep) * r]);
    g.globalAlpha = 1;
    const heading = THREE.MathUtils.degToRad(hud[HUD.heading]);
    const c = Math.cos(heading), s = Math.sin(heading);
    const place = (px, pz) => {
      const dx = px - jets[JET.x], dz = pz - jets[JET.x + 2];
      let rx = (dx * c + dz * s) / RADAR_RANGE, ry = (-dx * s + dz * c) / RADAR_RANGE;
      const length = Math.hypot(rx, ry);
      if (length > 0.93) {
        rx *= 0.93 / length;
        ry *= 0.93 / length;
      }
      return [x + rx * r, y + ry * r];
    };
    for (let i = JET.stride; i < jets.length; i += JET.stride) {
      if (jets[i + JET.status] !== 0) continue;
      const [bx, by] = place(jets[i + 3], jets[i + 5]);
      const chosen = jets[i] === hud[HUD.target];
      g.fillStyle = chosen ? AMBER : RED;
      const k = (chosen ? 4 : 3) * u;
      g.fillRect(bx - k, by - k, k * 2, k * 2);
      // A tick shows whether the contact is above or below.
      const above = jets[i + 4] - jets[JET.x + 1];
      if (Math.abs(above) > 300) g.fillRect(bx - 0.7 * u, by + (above > 0 ? -k - 5 * u : k), 1.4 * u, 5 * u);
    }
    for (let i = 0; i < missiles.length; i += 10) {
      const [mx, my] = place(missiles[i + 1], missiles[i + 3]);
      g.fillStyle = missiles[i + 8] ? "#ffffff" : BLUE;
      g.beginPath();
      g.arc(mx, my, 2.2 * u, 0, 7);
      g.fill();
    }
    g.restore();
    g.fillStyle = BLUE;
    g.beginPath();
    g.moveTo(x, y - 6 * u);
    g.lineTo(x + 4.5 * u, y + 5 * u);
    g.lineTo(x - 4.5 * u, y + 5 * u);
    g.fill();
  }

  bar(x, y, width, value, color, label) {
    const { g, u } = this;
    g.shadowBlur = 0;
    g.fillStyle = "rgba(3,16,10,0.55)";
    g.fillRect(x, y, width, 7 * u);
    g.fillStyle = color;
    g.fillRect(x, y, width * Math.min(Math.max(value, 0), 1), 7 * u);
    g.strokeStyle = DIM;
    g.lineWidth = 1;
    g.strokeRect(x, y, width, 7 * u);
    g.shadowBlur = 3;
    this.text(label, x, y - 8 * u, 11, "left", DIM);
  }

  /** Weapons, throttle, fuel and structure. */
  stores(hud, time) {
    const { w, h, u, safe, touch } = this;
    const infrared = hud[HUD.weapon] === 0;
    const health = hud[HUD.health];
    const healthColor = health > 0.6 ? GREEN : health > 0.3 ? AMBER : RED;
    if (touch) {
      // One column under the radar; the touch buttons show ammunition.
      const x = safe.left + 14, y = safe.top + 124 * u, width = 92 * u;
      this.bar(x, y, width, health, healthColor, "HULL");
      this.bar(x, y + 24 * u, width, hud[HUD.fuel], hud[HUD.fuel] < 0.15 ? AMBER : GREEN, "FUEL");
      return;
    }
    const width = 168 * u, x = w - safe.right - width - 20, y = h - safe.bottom - 150 * u;
    const row = (label, value, line, active, color = GREEN) => {
      this.text(`${active ? "▸" : " "} ${label}`, x, y + line * 18 * u, 13, "left", active ? color : DIM);
      this.text(`${value}`, x + width, y + line * 18 * u, 14, "right", active ? color : DIM);
    };
    row("GUN 20MM", Math.round(hud[HUD.ammo]), 0, true, hud[HUD.ammo] < 100 ? AMBER : GREEN);
    row("AIM-9X IR", hud[HUD.infrared], 1, infrared, hud[HUD.lock] === 2 ? RED : GREEN);
    row("AIM-120 RDR", hud[HUD.radar], 2, !infrared, hud[HUD.lock] === 2 ? RED : GREEN);
    row("FLARES", hud[HUD.flares], 3, hud[HUD.flares] > 0, hud[HUD.warning] === 3 && Math.sin(time * 14) > 0 ? RED : GREEN);
    this.bar(x, y + 84 * u, width, hud[HUD.throttle], hud[HUD.reheat] > 0.1 ? AMBER : GREEN, hud[HUD.reheat] > 0.1 ? "THR  AFTERBURNER" : `THR  ${Math.round(hud[HUD.throttle] * 100)}%`);
    this.bar(x, y + 108 * u, width * 0.47, hud[HUD.fuel], hud[HUD.fuel] < 0.15 ? AMBER : GREEN, "FUEL");
    this.bar(x + width * 0.53, y + 108 * u, width * 0.47, health, healthColor, "HULL");
  }
}
