// Procedural sound. Everything is synthesised with the Web Audio API.
import { EVENT, HUD } from "./sim.js";

const SPEED_OF_SOUND = 340;

export class Audio {
  constructor() {
    this.enabled = true;
    this.context = null;
    this.lastBeep = 0;
  }

  /** Must run inside a user gesture; browsers block audio before one. */
  unlock() {
    if (this.context) {
      if (this.context.state === "suspended") this.context.resume();
      return;
    }
    const Context = window.AudioContext ?? window.webkitAudioContext;
    if (!Context) return;
    const ctx = (this.context = new Context({ latencyHint: "interactive" }));
    this.master = ctx.createGain();
    this.master.gain.value = 0;
    const limiter = ctx.createDynamicsCompressor();
    limiter.threshold.value = -14;
    limiter.ratio.value = 9;
    this.master.connect(limiter).connect(ctx.destination);
    this.world = ctx.createGain();
    this.world.connect(this.master);

    this.noise = ctx.createBuffer(1, ctx.sampleRate * 2, ctx.sampleRate);
    const samples = this.noise.getChannelData(0);
    for (let i = 0; i < samples.length; i++) samples[i] = Math.random() * 2 - 1;
    // Brown noise carries the low end of the exhaust.
    this.brown = ctx.createBuffer(1, ctx.sampleRate * 4, ctx.sampleRate);
    const low = this.brown.getChannelData(0);
    let last = 0;
    for (let i = 0; i < low.length; i++) low[i] = 3.4 * (last = (last + 0.02 * (Math.random() * 2 - 1)) / 1.02);

    const oscillator = (type, frequency, gain, destination = this.master) => {
      const node = ctx.createOscillator(), level = ctx.createGain();
      node.type = type;
      node.frequency.value = frequency;
      level.gain.value = gain;
      node.connect(level).connect(destination);
      node.start();
      return { node, level };
    };
    const loop = (buffer, type, frequency, q = 0.7) => {
      const source = ctx.createBufferSource(), filter = ctx.createBiquadFilter(), level = ctx.createGain();
      source.buffer = buffer;
      source.loop = true;
      filter.type = type;
      filter.frequency.value = frequency;
      filter.Q.value = q;
      level.gain.value = 0;
      source.connect(filter).connect(level).connect(this.world);
      source.start(0, Math.random());
      return { filter, level };
    };

    const whineBus = ctx.createGain();
    whineBus.gain.value = 0;
    whineBus.connect(this.world);
    this.whine = { bus: whineBus, tones: [1, 1.507, 2.01].map((ratio, i) => ({ ratio, ...oscillator(i ? "sine" : "triangle", 500, [0.10, 0.05, 0.03][i], whineBus) })) };
    this.roar = loop(this.brown, "lowpass", 400);
    this.rumble = loop(this.brown, "lowpass", 95, 1.6);
    this.crackle = loop(this.noise, "bandpass", 620, 0.5);
    this.wind = loop(this.noise, "bandpass", 900, 0.4);

    // Rotary cannon: noise and a low saw, chopped at the firing rate.
    const gun = (this.gun = ctx.createGain());
    gun.gain.value = 0;
    gun.connect(this.world);
    const chop = ctx.createGain();
    chop.gain.value = 0.5;
    chop.connect(gun);
    const rate = ctx.createOscillator(), depth = ctx.createGain();
    rate.type = "square";
    rate.frequency.value = 100;
    depth.gain.value = 0.5;
    rate.connect(depth).connect(chop.gain);
    rate.start();
    const blast = loop(this.noise, "lowpass", 1900);
    blast.level.disconnect();
    blast.level.gain.value = 1.1;
    blast.level.connect(chop);
    oscillator("sawtooth", 100, 0.5, chop);
    oscillator("triangle", 50, 0.8, chop);

    // Seeker tone: a growl while searching, a solid high tone when locked.
    this.tone = oscillator("sawtooth", 380, 0);
    this.toneFilter = ctx.createBiquadFilter();
    this.toneFilter.type = "bandpass";
    this.toneFilter.Q.value = 2.5;
    this.tone.level.disconnect();
    this.tone.level.connect(this.toneFilter).connect(this.master);
    this.flutter = oscillator("sine", 23, 0, this.tone.node.frequency);
  }

  setEnabled(enabled) {
    this.enabled = enabled;
    if (this.master && !enabled) this.master.gain.setTargetAtTime(0, this.context.currentTime, 0.05);
  }

  /** Continuous sounds. `active` is false in menus and while paused. */
  update(hud, view, active) {
    if (!this.context || !this.enabled) return;
    const t = this.context.currentTime;
    const set = (param, value, time = 0.06) => param.setTargetAtTime(value, t, time);
    set(this.master.gain, active ? 0.75 : 0, 0.12);
    if (!active) return;
    const inside = view === "cockpit" ? 0.6 : 1;
    this.whine.tones.forEach(({ node, ratio }) => set(node.frequency, hud[HUD.whineFrequency] * ratio, 0.1));
    set(this.whine.bus.gain, hud[HUD.whineGain] * (view === "cockpit" ? 1.1 : 0.7));
    set(this.roar.filter.frequency, hud[HUD.roarCutoff] * inside);
    set(this.roar.level.gain, hud[HUD.roarGain] * inside);
    set(this.rumble.level.gain, hud[HUD.rumbleGain] * 1.5 * inside);
    set(this.crackle.level.gain, hud[HUD.rumbleGain] * 0.13 * inside);
    set(this.wind.level.gain, hud[HUD.windGain] * (view === "cockpit" ? 0.30 : 0.18));
    set(this.wind.filter.frequency, 500 + 1500 * hud[HUD.windGain]);
    set(this.gun.gain, hud[HUD.firing] ? 0.55 * inside : 0, 0.015);

    const lock = hud[HUD.stage] === 2 ? 0 : hud[HUD.lock];
    set(this.tone.level.gain, lock === 2 ? 0.09 : lock === 1 ? 0.06 : 0, 0.03);
    set(this.tone.node.frequency, lock === 2 ? 920 : 300 + 180 * hud[HUD.lockProgress], 0.02);
    set(this.flutter.level.gain, lock === 1 ? 55 : 0, 0.02);
    set(this.toneFilter.frequency, lock === 2 ? 1500 : 800, 0.02);

    // Warning receiver: faster beeps as the missile closes in.
    const warning = hud[HUD.stage] === 2 ? 0 : hud[HUD.warning];
    const interval = warning === 3 ? 0.09 + Math.min(hud[HUD.missileRange] / 5000, 1) * 0.22 : warning === 2 ? 0.75 : 0;
    if (interval && t - this.lastBeep > interval) {
      this.lastBeep = t;
      this.beep(warning === 3 ? 1450 : 860, warning === 3 ? 0.055 : 0.09, warning === 3 ? 0.14 : 0.06);
    }
    if (hud[HUD.flags] & 2 && t - (this.lastPull ?? 0) > 0.9) {
      this.lastPull = t;
      this.beep(420, 0.16, 0.13);
      this.beep(620, 0.2, 0.13, 0.2);
    }
  }

  beep(frequency, length, level, delay = 0) {
    if (!this.context || !this.enabled) return;
    const t = this.context.currentTime + delay;
    const node = this.context.createOscillator(), gain = this.context.createGain();
    node.type = "square";
    node.frequency.value = frequency;
    gain.gain.setValueAtTime(0, t);
    gain.gain.linearRampToValueAtTime(level, t + 0.004);
    gain.gain.setValueAtTime(level, t + length);
    gain.gain.linearRampToValueAtTime(0, t + length + 0.01);
    node.connect(gain).connect(this.master);
    node.start(t);
    node.stop(t + length + 0.02);
  }

  /** A filtered noise burst with distance gain, delay and stereo position. */
  burst(place, { from, to, length, level, buffer = this.noise, type = "lowpass", attack = 0.004 }) {
    const { gain, delay, pan } = place;
    if (gain * level < 0.004) return;
    const ctx = this.context, t = ctx.currentTime + delay;
    const source = ctx.createBufferSource(), filter = ctx.createBiquadFilter(), envelope = ctx.createGain();
    source.buffer = buffer;
    source.loop = true;
    filter.type = type;
    filter.frequency.setValueAtTime(from, t);
    filter.frequency.exponentialRampToValueAtTime(to, t + length);
    envelope.gain.setValueAtTime(0.0001, t);
    envelope.gain.exponentialRampToValueAtTime(Math.max(level * gain, 0.0002), t + attack);
    envelope.gain.exponentialRampToValueAtTime(0.0001, t + length);
    let out = source.connect(filter).connect(envelope);
    if (ctx.createStereoPanner) {
      const panner = ctx.createStereoPanner();
      panner.pan.value = pan;
      out = out.connect(panner);
    }
    out.connect(this.world);
    source.start(t, Math.random());
    source.stop(t + length + 0.05);
  }

  place(event, camera, reference) {
    const dx = event.x - camera.position.x, dy = event.y - camera.position.y, dz = event.z - camera.position.z;
    const distance = Math.hypot(dx, dy, dz);
    const e = camera.matrixWorld.elements;
    return {
      gain: Math.min(reference / Math.max(distance, reference), 1),
      // Sound arrives late from far away, but never so late that it confuses.
      delay: Math.min(distance / SPEED_OF_SOUND, 2.5),
      pan: Math.max(-1, Math.min(1, ((dx * e[0] + dy * e[1] + dz * e[2]) / Math.max(distance, 1)) * 0.85)),
    };
  }

  handle(event, camera, isPlayer) {
    if (!this.context || !this.enabled) return;
    switch (event.kind) {
      case EVENT.explosion: {
        const place = this.place(event, camera, 380);
        this.burst(place, { from: 2400, to: 60, length: 1.1 + event.a, level: 1.3 });
        this.burst(place, { from: 220, to: 35, length: 2.2 + event.a, level: 2.2, buffer: this.brown, attack: 0.02 });
        break;
      }
      case EVENT.launch: {
        const place = this.place(event, camera, 160);
        this.burst({ ...place, delay: Math.min(place.delay, 0.6) }, { from: 3200, to: 240, length: 2.1, level: 1.0, type: "bandpass", attack: 0.05 });
        this.burst({ ...place, delay: Math.min(place.delay, 0.6) }, { from: 500, to: 90, length: 1.7, level: 1.2, buffer: this.brown });
        break;
      }
      case EVENT.flare:
        this.burst(this.place(event, camera, 60), { from: 1500, to: 280, length: 0.28, level: 0.9 });
        break;
      case EVENT.hit:
        if (isPlayer(event.a)) this.burst({ gain: 1, delay: 0, pan: (Math.random() - 0.5) * 0.8 }, { from: 1400, to: 110, length: 0.22, level: 0.9 });
        else if (isPlayer(event.b)) this.beep(2100, 0.012, 0.05);
        break;
      case EVENT.kill:
        if (isPlayer(event.b) && !isPlayer(event.a)) [660, 880, 1320].forEach((f, i) => this.beep(f, 0.06, 0.06, i * 0.09));
        break;
      default:
    }
  }
}
