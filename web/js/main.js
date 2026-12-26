// AIR DOMINION web client: draws the Rust simulation with three.js.
import * as THREE from "three";
import { EffectComposer } from "three/addons/postprocessing/EffectComposer.js";
import { OutputPass } from "three/addons/postprocessing/OutputPass.js";
import { RenderPass } from "three/addons/postprocessing/RenderPass.js";
import { UnrealBloomPass } from "three/addons/postprocessing/UnrealBloomPass.js";
import { Aircraft, loadModels } from "./aircraft.js";
import { SUN, SUN_COLOR, Sky, installHaze } from "./atmosphere.js";
import { Audio } from "./audio.js";
import { CameraRig } from "./cameras.js";
import { Clouds } from "./clouds.js";
import { Cockpit } from "./cockpit.js";
import { Effects } from "./effects.js";
import { Hud, callsign } from "./hud.js";
import { Input } from "./input.js";
import { noiseTexture, puffTexture, waveNormals } from "./noise.js";
import { Ocean } from "./ocean.js";
import { PRESETS, ResolutionScaler, detectPreset } from "./quality.js";
import { EVENT, HUD, JET, Mission, loadEngine } from "./sim.js";
import { Terrain } from "./terrain.js";

const $ = (id) => document.getElementById(id);
const parameters = new URLSearchParams(location.search);
const canvas = $("viewport");

const store = {
  read(key, fallback) {
    try {
      return localStorage.getItem(`air-dominion.${key}`) ?? fallback;
    } catch {
      return fallback; // private mode
    }
  },
  write(key, value) {
    try {
      localStorage.setItem(`air-dominion.${key}`, value);
    } catch {
      // Settings simply do not persist.
    }
  },
};

const progress = (value, text) => {
  $("progress").style.width = `${Math.round(value * 100)}%`;
  if (text) $("loading-text").textContent = text;
  return new Promise((resolve) => setTimeout(resolve, 0));
};

class App {
  async boot() {
    await progress(0.05, "Starting simulation core");
    const version = await loadEngine();
    $("version").textContent = `v${version}`;

    installHaze();
    const renderer = (this.renderer = new THREE.WebGLRenderer({ canvas, antialias: true, powerPreference: "high-performance", stencil: false }));
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 0.92;
    renderer.shadowMap.type = THREE.PCFShadowMap;
    renderer.autoClear = false;
    this.input = new Input(canvas, {
      camera: () => this.state === "flying" && this.switchCamera(),
      pause: () => this.togglePause(),
      mute: () => this.setSound(!this.audio.enabled),
      mouse: () => this.setMouse(!this.input.mouseFlight),
      orbit: (dx, dy) => {
        if (this.rig?.view !== "tactical") return;
        this.rig.orbit.yaw -= dx;
        this.rig.orbit.pitch = Math.max(-0.4, Math.min(1.3, this.rig.orbit.pitch + dy));
      },
    });
    document.body.classList.toggle("touch", this.input.touch);

    const requested = parameters.get("quality") ?? store.read("quality", "auto");
    this.detected = detectPreset(renderer.getContext(), this.input.touch);
    this.choice = requested === "auto" || PRESETS[requested] ? requested : "auto";
    this.preset = PRESETS[this.choice === "auto" ? this.detected : this.choice];

    await progress(0.15, "Painting the sky");
    const noise = noiseTexture(), puffs = puffTexture();
    this.puffs = puffs;
    const sky = new Sky(renderer, noise, this.preset.sky);
    const scene = (this.scene = new THREE.Scene());
    scene.fog = new THREE.FogExp2(0xffffff, 0.00001); // switches on the haze chunk
    scene.environment = sky.environment;
    scene.environmentIntensity = 0.62;
    scene.add(sky.dome);
    const sun = (this.sun = new THREE.DirectionalLight(SUN_COLOR, 3.4));
    sun.position.copy(SUN).multiplyScalar(60);
    Object.assign(sun.shadow.camera, { left: -15, right: 15, top: 15, bottom: -15, near: 10, far: 120 });
    sun.shadow.bias = -0.0006;
    sun.shadow.normalBias = 0.03;
    scene.add(sun, sun.target);

    await progress(0.3, "Raising the islands");
    this.terrain = new Terrain(noise, this.preset.terrain);
    scene.add(this.terrain.group);
    this.ocean = new Ocean({ sky, waves: waveNormals(), noiseMap: noise, heightMap: this.terrain.heightMap });
    scene.add(this.ocean.mesh);
    this.makeClouds();

    await progress(0.5, "Rolling out the aircraft");
    const models = await loadModels(true, (value) => progress(0.5 + value * 0.35));
    this.effects = new Effects(scene, puffs, noise, this.input.touch ? 900 : 2000);
    this.aircraft = new Aircraft(scene, models);
    this.cockpit = new Cockpit(models.cockpit, sky.environment, sun);
    this.camera = new THREE.PerspectiveCamera(58, 1, 1.6, 130000);
    this.rig = new CameraRig(this.camera);
    this.audio = new Audio();
    this.hud = new Hud($("hud"));
    this.scaler = new ResolutionScaler();
    this.time = 0;

    this.applyPreset();
    this.bindInterface();
    this.showMenu();
    await progress(0.9, "Building terrain");
    const start = new THREE.Vector3().fromArray(this.mission.jets, JET.x);
    while (this.terrain.update(start, 12) > 12) await progress(0.94);
    this.frameOnce(0.016);
    await progress(1);
    $("loading").classList.add("done");

    if (parameters.has("autostart")) this.play();
    let last = performance.now();
    renderer.setAnimationLoop((now) => {
      const dt = Math.min((now - last) / 1000, 0.25);
      last = now;
      if (dt > 0) this.frameOnce(dt);
    });
  }

  makeClouds() {
    if (this.clouds) {
      this.scene.remove(this.clouds.mesh);
      this.clouds.mesh.geometry.dispose();
      this.clouds.mesh.material.dispose();
    }
    this.clouds = new Clouds(this.puffs, this.preset.clouds, (x, z) => this.terrain.heightAt(x, z));
    this.scene.add(this.clouds.mesh);
  }

  applyPreset() {
    const { preset, renderer } = this;
    this.sun.castShadow = preset.shadows > 0;
    renderer.shadowMap.enabled = preset.shadows > 0;
    if (preset.shadows) {
      this.sun.shadow.mapSize.setScalar(Math.min(preset.shadows, renderer.capabilities.maxTextureSize));
      this.sun.shadow.map?.dispose();
      this.sun.shadow.map = null;
    }
    this.composer?.dispose();
    this.bloom?.dispose();
    this.composer = null;
    if (preset.bloom) {
      const target = new THREE.WebGLRenderTarget(4, 4, { type: THREE.HalfFloatType, samples: preset.samples });
      this.composer = new EffectComposer(renderer, target);
      this.composer.addPass(new RenderPass(this.scene, this.camera));
      this.cockpitPass = new RenderPass(this.cockpit.scene, this.cockpit.camera);
      this.cockpitPass.clear = false;
      this.cockpitPass.clearDepth = true;
      this.composer.addPass(this.cockpitPass);
      this.bloom = new UnrealBloomPass(new THREE.Vector2(256, 256), 0.42, 0.62, 1.05);
      this.composer.addPass(this.bloom);
      this.composer.addPass(new OutputPass());
    }
    this.scaler.scale = 1;
    this.scaler.reset();
    this.resize();
  }

  resize() {
    const width = innerWidth, height = innerHeight;
    const ratio = Math.min(devicePixelRatio || 1, this.preset.ratio) * this.scaler.scale;
    this.renderer.setPixelRatio(ratio);
    this.renderer.setSize(width, height, false);
    this.composer?.setPixelRatio(ratio);
    this.composer?.setSize(width, height);
    this.camera.aspect = width / height;
    this.camera.updateProjectionMatrix();
    this.hud.resize(width, height, Math.min(devicePixelRatio || 1, 2), this.input.touch);
  }

  // ---------------------------------------------------------------- flow

  setState(state) {
    this.state = state;
    document.body.dataset.state = state;
    this.input.active = state === "flying";
    if (state !== "flying") this.input.releaseAll();
  }

  startMission(options) {
    this.aircraft.clear(this.effects);
    this.effects.clear();
    this.mission?.dispose();
    this.mission = new Mission(options);
    this.rig.fresh = true;
    this.hud.feed.length = 0;
    this.ended = false;
  }

  showMenu() {
    this.startMission({ demo: true, difficulty: 0.6 });
    $("best").textContent = Number(store.read("best", "0")).toLocaleString("en");
    this.setState("menu");
  }

  play() {
    const difficulty = { rookie: 0.05, veteran: 0.45, ace: 0.95 }[store.read("difficulty", "rookie")] ?? 0.05;
    this.audio.unlock();
    this.startMission({ difficulty });
    this.input.throttle = 0.8;
    this.rig.view = ["chase", "cockpit", "tactical"].includes(parameters.get("view")) ? parameters.get("view") : "chase";
    this.setState("flying");
    canvas.focus({ preventScroll: true });
  }

  togglePause() {
    if (this.state === "flying" && !this.ended) this.setState("paused");
    else if (this.state === "paused") {
      this.mission.resume();
      this.setState("flying");
    }
  }

  finish() {
    const { hud } = this.mission;
    const score = Math.round(hud[HUD.score]), best = Number(store.read("best", "0"));
    if (score > best) store.write("best", String(score));
    $("result-score").textContent = score.toLocaleString("en");
    $("result-kills").textContent = String(hud[HUD.kills]);
    $("result-wave").textContent = String(hud[HUD.wave]);
    $("result-note").textContent = score > best && score > 0 ? "New personal best" : `Personal best ${best.toLocaleString("en")}`;
    this.setState("over");
  }

  switchCamera() {
    const view = this.rig.next();
    this.hud.announce(`${view.toUpperCase()} VIEW`, this.time);
  }

  setSound(enabled) {
    this.audio.setEnabled(enabled);
    store.write("sound", enabled ? "on" : "off");
    this.refresh();
  }

  setMouse(enabled) {
    this.input.mouseFlight = enabled;
    store.write("mouse", enabled ? "on" : "off");
    this.refresh();
    if (this.state === "flying") this.hud.announce(enabled ? "MOUSE FLIGHT ON" : "MOUSE FLIGHT OFF", this.time);
  }

  /** Mirrors the settings into every menu. */
  refresh() {
    const values = {
      quality: this.choice, difficulty: store.read("difficulty", "rookie"), sound: this.audio.enabled ? "on" : "off",
      invert: this.input.invert ? "on" : "off", mouse: this.input.mouseFlight ? "on" : "off", camera: this.rig.view,
    };
    for (const button of document.querySelectorAll("[data-setting]")) {
      button.setAttribute("aria-pressed", String(values[button.dataset.setting] === button.dataset.value));
    }
    document.querySelectorAll(".auto-label").forEach((node) => (node.textContent = `Auto (${PRESETS[this.detected].label})`));
  }

  bindInterface() {
    for (const slot of document.querySelectorAll(".settings")) slot.append($("settings-template").content.cloneNode(true));
    this.input.invert = store.read("invert", "off") === "on";
    this.input.mouseFlight = store.read("mouse", "off") === "on";
    this.audio.enabled = store.read("sound", "on") === "on";
    const apply = {
      quality: (value) => {
        this.choice = value;
        store.write("quality", value);
        const terrain = this.preset.terrain;
        this.preset = PRESETS[value === "auto" ? this.detected : value];
        this.applyPreset();
        this.makeClouds();
        if (terrain !== this.preset.terrain) this.terrain.setDetail(this.preset.terrain);
      },
      difficulty: (value) => store.write("difficulty", value),
      sound: (value) => this.setSound(value === "on"),
      invert: (value) => {
        this.input.invert = value === "on";
        store.write("invert", value);
      },
      mouse: (value) => this.setMouse(value === "on"),
      camera: (value) => {
        this.rig.view = value;
        this.rig.fresh = true;
      },
    };
    const actions = {
      play: () => this.play(), resume: () => this.togglePause(), menu: () => this.showMenu(),
      fullscreen: async () => {
        try {
          if (document.fullscreenElement) await document.exitFullscreen();
          else {
            await document.documentElement.requestFullscreen({ navigationUI: "hide" });
            // Keeps Ctrl+W from closing the tab while throttling down in a dive.
            await navigator.keyboard?.lock?.(["KeyW", "KeyS", "KeyT", "KeyR", "KeyF"]);
          }
        } catch {
          // Fullscreen is optional and not available on every phone.
        }
      },
    };
    document.addEventListener("click", (event) => {
      const button = event.target.closest?.("button");
      if (!button || button.classList.contains("pad-button")) return;
      this.audio.unlock();
      this.audio.beep(1200, 0.012, 0.04);
      const { setting, value, act } = button.dataset;
      if (setting) apply[setting](value);
      if (act) actions[act]();
      this.refresh();
    });
    addEventListener("keydown", (event) => {
      if (event.code === "Enter" && ["menu", "over"].includes(this.state) && document.activeElement?.tagName !== "BUTTON") this.play();
    });
    if (!document.documentElement.requestFullscreen) document.querySelectorAll("[data-act=fullscreen]").forEach((node) => node.remove());
    addEventListener("resize", () => this.resize());
    addEventListener("orientationchange", () => setTimeout(() => this.resize(), 250));
    document.addEventListener("visibilitychange", () => {
      if (document.hidden && this.state === "flying") this.togglePause();
    });
    addEventListener("beforeunload", (event) => {
      if (this.state === "flying" && !this.ended && !parameters.has("autostart")) event.preventDefault();
    });
    canvas.addEventListener("webglcontextlost", (event) => {
      event.preventDefault();
      if (this.state === "flying") this.togglePause();
    });
    this.refresh();
  }

  // --------------------------------------------------------------- frame

  frameOnce(dt) {
    const paused = this.state === "paused";
    if (!paused) {
      this.time += dt;
      this.mission.advance(dt, this.input.sample(dt));
      this.handleEvents();
    }
    const { mission, time, camera, rig } = this;
    const step = paused ? 0 : dt;
    const cockpit = !mission.demo && rig.view === "cockpit" && mission.hud[HUD.stage] !== 2;
    if (!paused) {
      this.effects.origin = this.aircraft.player?.root.position;
      this.aircraft.update(mission, this.effects, time, cockpit);
      this.effects.flares(mission.flares, time);
      if (mission.hud[HUD.stage] === 2) this.deathCamera(dt);
      else rig.update(mission, dt, time, (x, z) => this.terrain.heightAt(x, z));
      this.effects.update(step, time, camera, mission.tracers);
    }
    this.terrain.update(camera.position, 1);
    this.ocean.update(camera.position, time);
    this.clouds.update(camera.position, time * 9);
    this.sun.target.position.fromArray(mission.jets, JET.x);
    this.sun.position.copy(SUN).multiplyScalar(60).add(this.sun.target.position);
    if (cockpit) this.cockpit.update(mission, camera, time);
    this.draw(cockpit);
    this.hud.draw(mission, camera, rig.view, time);
    this.audio.update(mission.hud, rig.view, this.state === "flying");
    if (this.input.touch) this.touchLabels(mission.hud);
    if (mission.hud[HUD.stage] === 2 && !this.ended && !mission.demo && mission.hud[HUD.stageTime] > 2.6) {
      this.ended = true;
      this.finish();
    }
    if (!document.hidden && this.scaler.frame(dt)) this.resize();
  }

  draw(cockpit) {
    const { renderer } = this;
    if (this.composer) {
      this.cockpitPass.enabled = cockpit;
      this.composer.render();
      return;
    }
    renderer.setRenderTarget(null);
    renderer.clear();
    renderer.render(this.scene, this.camera);
    if (cockpit) {
      renderer.clearDepth();
      renderer.render(this.cockpit.scene, this.cockpit.camera);
    }
  }

  /** Slowly orbits the wreck after the player is shot down. */
  deathCamera(dt) {
    const wreck = new THREE.Vector3().fromArray(this.mission.jets, JET.x);
    const offset = this.camera.position.clone().sub(wreck);
    offset.applyAxisAngle(new THREE.Vector3(0, 1, 0), dt * 0.25).setLength(Math.min(offset.length() + dt * 14, 95));
    offset.y = Math.max(offset.y, 14);
    this.camera.position.copy(wreck).add(offset);
    this.camera.up.set(0, 1, 0);
    this.camera.lookAt(wreck);
    this.camera.updateMatrixWorld();
  }

  handleEvents() {
    const { mission, effects, hud, rig, time } = this;
    const list = mission.events;
    const player = (id) => id === 0;
    for (let i = 0; i < list.length; i += 10) {
      const event = { kind: list[i], x: list[i + 1], y: list[i + 2], z: list[i + 3], a: list[i + 4], b: list[i + 5], c: list[i + 6] };
      const position = new THREE.Vector3(event.x, event.y, event.z);
      const velocity = new THREE.Vector3().fromArray(list, i + 7);
      switch (event.kind) {
        case EVENT.hit:
          effects.hit(position, this.aircraft.jets.get(event.a)?.velocity ?? velocity);
          if (player(event.b)) hud.hit(time, false);
          if (player(event.a)) {
            hud.damage = time;
            rig.shake(event.c === 1 ? 1.2 : 0.4);
            if (event.c === 1 && !mission.demo) navigator.vibrate?.(120);
          }
          break;
        case EVENT.explosion: {
          effects.explosion(position, velocity, event.a);
          const near = position.distanceTo(this.camera.position);
          if (near < 500) rig.shake((1 - near / 500) * event.a);
          break;
        }
        case EVENT.impact:
          effects.impact(position, event.a === 1);
          break;
        case EVENT.decoyed:
          if (player(event.a)) hud.announce("MISSILE DECOYED", time, "#7fd0ff");
          break;
        case EVENT.kill: {
          const cause = ["GUN", "MISSILE", "CRASH"][event.c];
          if (player(event.a)) document.querySelector("#over h2").textContent = cause === "CRASH" ? "Crashed" : "Shot down";
          if (player(event.b) && !player(event.a)) hud.hit(time, true);
          const color = player(event.b) && !player(event.a) ? "#7dffb2" : player(event.a) ? "#ff5a48" : "#ffc34d";
          hud.kill(event.a === event.b ? `${callsign(event.a)}  ${cause}` : `${callsign(event.b)} ▸ ${callsign(event.a)}  ${cause}`, time, color);
          break;
        }
        case EVENT.wave:
          hud.announce(`WAVE ${event.a}`, time);
          break;
        default:
      }
      if (this.state === "flying") this.audio.handle(event, this.camera, player);
    }
  }

  touchLabels(hud) {
    const infrared = hud[HUD.weapon] === 0;
    const text = [
      Math.round(hud[HUD.ammo]), infrared ? hud[HUD.infrared] : hud[HUD.radar], hud[HUD.flares], infrared ? "9X IR" : "120 RDR",
      Math.round(hud[HUD.throttle] * 100), hud[HUD.lock],
    ];
    const key = text.join();
    if (key === this.labels) return;
    this.labels = key;
    $("count-gun").textContent = text[0];
    $("count-missile").textContent = text[1];
    $("count-flares").textContent = text[2];
    $("weapon-name").textContent = text[3];
    $("throttle-fill").style.height = `${text[4]}%`;
    $("throttle").classList.toggle("reheat", hud[HUD.throttle] > 0.85);
    $("throttle-text").textContent = hud[HUD.throttle] > 0.85 ? "A/B" : text[4];
    document.querySelector("[data-control=missile]").classList.toggle("ready", hud[HUD.lock] === 2);
  }
}

const app = new App();
if (parameters.has("debug")) window.airDominion = app;
app.boot().catch((error) => {
  console.error(error);
  $("loading").classList.add("failed");
  $("loading-text").textContent = /webgl/i.test(error.message)
    ? "This device could not start WebGL 2. Update the browser or turn on hardware acceleration."
    : `The game could not start: ${error.message}`;
});
