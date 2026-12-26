// Explosions, smoke, tracers, flares and shell casings.
import * as THREE from "three";
import { HAZE_GLSL, SUN } from "./atmosphere.js";

const TRAIL_POINTS = 90;
const SMOKE = 0, FIRE = 1, GLOW = 2, WATER = 3;

const PARTICLE_VERTEX = /* glsl */ `
  attribute vec4 place;   // xyz, radius
  attribute vec4 tint;    // rgb, opacity
  attribute vec4 state;   // age 0..1, rotation, atlas tile, kind
  varying vec2 vUv, vLocal;
  varying vec4 vTint;
  varying vec3 vRay;
  varying float vAge, vKind;
  void main() {
    float c = cos(state.y), s = sin(state.y);
    vec4 mv = viewMatrix * vec4(place.xyz, 1.0);
    mv.xy += mat2(c, s, -s, c) * position.xy * place.w;
    // Pull glows towards the camera so nearby hulls do not cut them.
    if (state.w > 1.5 && state.w < 2.5) mv.xyz *= 1.0 - min(place.w * 0.4 / max(length(mv.xyz), 1.0), 0.2);
    vRay = (vec4(mv.xyz, 0.0) * viewMatrix).xyz;
    vUv = (position.xy * 0.5 + 0.5 + vec2(mod(state.z, 2.0), floor(state.z / 2.0))) * 0.5;
    vLocal = position.xy;
    vTint = tint;
    vAge = state.x;
    vKind = state.w;
    gl_Position = projectionMatrix * mv;
  }`;

const PARTICLE_FRAGMENT = /* glsl */ `
  varying vec2 vUv, vLocal;
  varying vec4 vTint;
  varying vec3 vRay;
  varying float vAge, vKind;
  uniform sampler2D puffs;
  ${HAZE_GLSL}
  void main() {
    vec4 puff = texture2D(puffs, vUv);
    vec3 color;
    float cover = 0.0;
    if (vKind > 1.5 && vKind < 2.5) {
      float r = length(vLocal);
      float core = max(1.0 - r, 0.0);
      color = vTint.rgb * vTint.a * (pow(core, 2.2) * 1.2 + pow(core, 9.0) * 4.0);
    } else if (vKind > 0.5 && vKind < 1.5) {
      // Fireball: white-hot, then orange, then soot.
      float heat = (1.0 - vAge) * (0.45 + 0.85 * puff.r) * smoothstep(0.0, 0.7, puff.a);
      vec3 flame = vec3(3.6, 1.5, 0.42) * pow(heat, 1.6) + vec3(2.2, 1.7, 1.1) * pow(heat, 6.0);
      cover = puff.a * vTint.a * (1.0 - vAge * vAge) * smoothstep(0.12, 0.55, vAge) * 0.9;
      vec3 soot = vec3(0.045, 0.04, 0.038) * (0.6 + puff.r);
      color = flame * puff.a * (1.0 - vAge) * vTint.a + soot * cover;
    } else {
      cover = puff.a * vTint.a * pow(1.0 - vAge, 1.3) * smoothstep(0.0, 0.05, vAge);
      float side = dot(normalize(vLocal + 0.001), vec2(0.45, 0.75)) * length(vLocal);
      color = vTint.rgb * (0.62 + 0.42 * side) * (0.6 + 0.5 * puff.r) * cover;
    }
    if (max(cover, max(color.r, color.g)) < 0.003) discard;
    vec3 seen = cover > 0.001 ? applyHaze(color / cover, vRay) * cover : color * exp(-length(vRay) / 26000.0);
    gl_FragColor = vec4(seen, cover);
    #include <tonemapping_fragment>
    #include <colorspace_fragment>
  }`;

const premultiplied = {
  transparent: true, depthWrite: false, blending: THREE.CustomBlending, blendEquation: THREE.AddEquation,
  blendSrc: THREE.OneFactor, blendDst: THREE.OneMinusSrcAlphaFactor,
};

function quad(attributes, count) {
  const geometry = new THREE.InstancedBufferGeometry();
  geometry.setAttribute("position", new THREE.BufferAttribute(new Float32Array([-1, -1, 0, 1, -1, 0, 1, 1, 0, -1, 1, 0]), 3));
  geometry.setIndex([0, 1, 2, 0, 2, 3]);
  const buffers = attributes.map(([name, size]) => {
    const attribute = new THREE.InstancedBufferAttribute(new Float32Array(count * size), size).setUsage(THREE.DynamicDrawUsage);
    geometry.setAttribute(name, attribute);
    return attribute;
  });
  geometry.instanceCount = 0;
  return [geometry, buffers];
}

class Trail {
  constructor(options) {
    Object.assign(this, options);
    this.points = [];
    this.open = true;
  }

  /** Extends the trail once the emitter has moved `spacing` metres. */
  add(position, time, spacing) {
    const last = this.points[this.points.length - 1];
    if (last && this.points.length > 1) {
      const before = this.points[this.points.length - 2];
      if (before.p.distanceTo(position) < spacing) {
        last.p.copy(position);
        last.t = time;
        return;
      }
    }
    this.points.push({ p: position.clone(), t: time });
    if (this.points.length > TRAIL_POINTS) this.points.shift();
  }
}

export class Effects {
  constructor(scene, puffs, noiseMap, capacity) {
    this.capacity = capacity;
    this.particles = [];
    this.glows = [];
    this.time = 0;

    const [geometry, buffers] = quad([["place", 4], ["tint", 4], ["state", 4]], capacity);
    this.geometry = geometry;
    [this.place, this.tint, this.state] = buffers;
    const cloud = new THREE.Mesh(geometry, new THREE.ShaderMaterial({
      uniforms: { puffs: { value: puffs } }, vertexShader: PARTICLE_VERTEX, fragmentShader: PARTICLE_FRAGMENT, ...premultiplied,
    }));
    cloud.frustumCulled = false;
    cloud.renderOrder = 4;
    scene.add(cloud);

    // Streaks: tracers and sparks, stretched along their velocity.
    this.sparks = [];
    const [streaks, [head, tail, hue]] = quad([["head", 3], ["tail", 3], ["hue", 4]], 700);
    this.streaks = { geometry: streaks, head, tail, hue };
    const lines = new THREE.Mesh(streaks, new THREE.ShaderMaterial({
      vertexShader: /* glsl */ `
        attribute vec3 head, tail;
        attribute vec4 hue;
        varying vec2 vLocal;
        varying vec4 vHue;
        void main() {
          vec4 a = viewMatrix * vec4(tail, 1.0), b = viewMatrix * vec4(head, 1.0);
          vec4 mid = mix(a, b, position.y * 0.5 + 0.5);
          // Direction as seen on screen, so rounds flying away still read as streaks.
          vec2 along = b.xy / max(-b.z, 0.5) - a.xy / max(-a.z, 0.5);
          along = length(along) > 1e-5 ? normalize(along) : vec2(0.0, 1.0);
          // Never thinner than about two pixels, so distant tracers stay visible.
          float width = max(hue.a, -mid.z * 0.0018);
          mid.xy += (vec2(along.y, -along.x) * position.x + along * position.y * 1.6) * width;
          vLocal = position.xy;
          vHue = hue;
          gl_Position = projectionMatrix * mid;
        }`,
      fragmentShader: /* glsl */ `
        varying vec2 vLocal;
        varying vec4 vHue;
        void main() {
          float across = 1.0 - abs(vLocal.x);
          float along = smoothstep(-1.0, 0.75, vLocal.y) * (1.0 - smoothstep(0.9, 1.0, vLocal.y));
          vec3 color = vHue.rgb * across * along + vec3(1.0) * pow(across, 4.0) * along * dot(vHue.rgb, vec3(0.2));
          gl_FragColor = vec4(color, 1.0);
          #include <tonemapping_fragment>
          #include <colorspace_fragment>
        }`,
      transparent: true, depthWrite: false, blending: THREE.AdditiveBlending, side: THREE.DoubleSide,
    }));
    lines.frustumCulled = false;
    lines.renderOrder = 5;
    scene.add(lines);

    // Ribbon trails share one mesh with a fixed slot each.
    this.trails = [];
    this.slots = 40;
    const vertices = this.slots * TRAIL_POINTS * 2;
    const ribbon = (this.ribbon = new THREE.BufferGeometry());
    const dynamic = (name, size) => {
      const attribute = new THREE.BufferAttribute(new Float32Array(vertices * size), size).setUsage(THREE.DynamicDrawUsage);
      ribbon.setAttribute(name, attribute);
      return attribute;
    };
    this.ribbonBuffers = { position: dynamic("position", 3), tint: dynamic("tint", 4), across: dynamic("across", 2) };
    this.ribbonIndex = new THREE.BufferAttribute(new Uint32Array(this.slots * (TRAIL_POINTS - 1) * 6), 1).setUsage(THREE.DynamicDrawUsage);
    ribbon.setIndex(this.ribbonIndex);
    const ribbons = new THREE.Mesh(ribbon, new THREE.ShaderMaterial({
      uniforms: { noiseMap: { value: noiseMap } },
      vertexShader: /* glsl */ `
        attribute vec4 tint;
        attribute vec2 across;
        varying vec4 vTint;
        varying vec2 vAcross;
        varying vec3 vRay;
        void main() {
          vTint = tint;
          vAcross = across;
          vRay = position - cameraPosition;
          gl_Position = projectionMatrix * viewMatrix * vec4(position, 1.0);
        }`,
      fragmentShader: /* glsl */ `
        varying vec4 vTint;
        varying vec2 vAcross;
        varying vec3 vRay;
        uniform sampler2D noiseMap;
        ${HAZE_GLSL}
        void main() {
          vec4 n = texture2D(noiseMap, vec2(vAcross.y / 90.0, vAcross.x * 0.16 + vAcross.y / 700.0));
          vec4 fine = texture2D(noiseMap, vec2(vAcross.y / 26.0, vAcross.x * 0.3));
          float edge = 1.0 - abs(vAcross.x) - (n.r - 0.45) * 0.8 - (fine.g - 0.5) * 0.35;
          float alpha = vTint.a * smoothstep(0.02, 0.55, edge) * smoothstep(6.0, 40.0, length(vRay));
          if (alpha < 0.004) discard;
          float volume = 0.66 + 0.30 * vAcross.x + 0.42 * (fine.g - 0.5) + 0.18 * edge;
          gl_FragColor = vec4(applyHaze(vTint.rgb * volume, vRay), alpha);
          #include <tonemapping_fragment>
          #include <colorspace_fragment>
        }`,
      transparent: true, depthWrite: false, side: THREE.DoubleSide,
    }));
    ribbons.frustumCulled = false;
    ribbons.renderOrder = 3;
    scene.add(ribbons);

    // Expanding shock fronts.
    this.rings = Array.from({ length: 6 }, () => {
      const ring = new THREE.Mesh(
        new THREE.PlaneGeometry(2, 2),
        new THREE.ShaderMaterial({
          uniforms: { age: { value: 1 } },
          vertexShader: "varying vec2 vLocal; void main() { vLocal = position.xy; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }",
          fragmentShader: /* glsl */ `
            varying vec2 vLocal;
            uniform float age;
            void main() {
              float r = length(vLocal);
              float band = smoothstep(0.72, 0.93, r) * (1.0 - smoothstep(0.93, 1.0, r));
              gl_FragColor = vec4(vec3(1.0, 0.86, 0.66) * band * pow(1.0 - age, 2.0) * 0.45, 1.0);
              #include <tonemapping_fragment>
              #include <colorspace_fragment>
            }`,
          blending: THREE.AdditiveBlending, transparent: true, depthWrite: false, side: THREE.DoubleSide,
        }),
      );
      ring.visible = false;
      ring.renderOrder = 5;
      scene.add(ring);
      return { mesh: ring, start: -10, size: 1 };
    });

    this.flash = new THREE.PointLight(0xffb070, 0, 900, 1.6);
    this.gunLight = new THREE.PointLight(0xffc890, 0, 60, 1.8);
    scene.add(this.flash, this.gunLight);

    this.casings = [];
    this.casingMesh = new THREE.InstancedMesh(
      new THREE.CylinderGeometry(0.018, 0.02, 0.16, 8),
      new THREE.MeshStandardMaterial({ color: 0xc79a45, metalness: 1, roughness: 0.28 }), 72,
    );
    this.casingMesh.count = 0;
    this.casingMesh.frustumCulled = false;
    scene.add(this.casingMesh);
    this.camera = new THREE.Vector3();
  }

  clear() {
    this.particles.length = this.sparks.length = this.casings.length = this.trails.length = 0;
  }

  spawn(kind, position, velocity, options) {
    // The oldest particle makes room when the pool is full.
    if (this.particles.length >= this.capacity - 160) this.particles.shift();
    this.particles.push({
      kind, p: position.clone(), v: velocity.clone(), born: this.time, life: options.life, from: options.from, to: options.to,
      color: options.color ?? [1, 1, 1], alpha: options.alpha ?? 1, drag: options.drag ?? 1.2, rise: options.rise ?? 0,
      spin: Math.random() * 6.28, turn: (Math.random() - 0.5) * 0.7, tile: Math.floor(Math.random() * 4),
    });
  }

  /** A glow for this frame only. */
  glow(position, size, color, power) {
    if (this.glows.length < 150) this.glows.push([position.x, position.y, position.z, size, ...color, power]);
  }

  trail(options) {
    if (this.trails.length >= this.slots) {
      const oldest = this.trails.findIndex((trail) => !trail.open);
      if (oldest < 0) return null;
      this.trails.splice(oldest, 1);
    }
    const trail = new Trail(options);
    this.trails.push(trail);
    return trail;
  }

  release(trail) {
    if (trail) trail.open = false;
  }

  spark(position, velocity, color, life, width = 0.06, stretch = 0.03) {
    if (this.sparks.length < 380) this.sparks.push({ p: position.clone(), v: velocity, color, born: this.time, life, width, stretch });
  }

  explosion(position, drift, size) {
    const near = this.camera.distanceTo(position) < 9000;
    const random = (k) => new THREE.Vector3().randomDirection().multiplyScalar(k * Math.cbrt(Math.random()));
    this.spawn(GLOW, position, drift, { life: 0.16, from: 34 * size, to: 60 * size, color: [1.0, 0.8, 0.5], alpha: 2.4 });
    this.spawn(GLOW, position, drift, { life: 0.9, from: 26 * size, to: 16 * size, color: [1.0, 0.42, 0.12], alpha: 0.9 });
    for (let i = 0; i < (near ? 20 : 8); i++) {
      const v = random(34 * size);
      this.spawn(FIRE, position.clone().addScaledVector(v, 0.05), v.add(drift), {
        life: 0.75 + Math.random() * 0.9, from: 2.2 * size, to: (6 + 6 * Math.random()) * size, drag: 1.5, rise: 5,
      });
    }
    for (let i = 0; i < (near ? 16 : 6); i++) {
      const v = random(20 * size);
      const tone = 0.07 + Math.random() * 0.13;
      this.spawn(SMOKE, position, v.addScaledVector(drift, 0.8), {
        life: 3 + Math.random() * 4, from: 3.5 * size, to: (12 + 12 * Math.random()) * size, color: [tone, tone * 0.95, tone * 0.9], alpha: 0.8, drag: 1.1, rise: 2.5,
      });
    }
    if (near) {
      for (let i = 0; i < 34 * Math.min(size, 1.6); i++) this.spark(position, random(190 * Math.sqrt(size)).add(drift), [2.6, 1.3, 0.45], 0.5 + Math.random() * 1.1, 0.10, 0.035);
      // Burning debris that trails smoke.
      for (let i = 0; i < Math.round(4 * size); i++) {
        const trail = this.trail({ width: 0.4, growth: 1.0, life: 2.6, alpha: 0.7, color: [0.12, 0.11, 0.10] });
        if (trail) (this.debris ??= []).push({ p: position.clone(), v: random(75).add(drift), trail, end: this.time + 1.2 + Math.random() * 1.6 });
      }
    }
    const ring = this.rings.reduce((a, b) => (a.start < b.start ? a : b));
    Object.assign(ring, { start: this.time, size: 85 * size, drift: drift.clone() });
    ring.mesh.position.copy(position);
    this.flash.position.copy(position);
    this.flash.intensity = 16000 * size;
  }

  hit(position, velocity) {
    for (let i = 0; i < 9; i++) {
      const v = new THREE.Vector3().randomDirection().multiplyScalar(30 + 50 * Math.random()).add(velocity);
      this.spark(position, v, [3.0, 1.7, 0.6], 0.16 + Math.random() * 0.3, 0.05, 0.03);
    }
    this.spawn(GLOW, position, velocity, { life: 0.09, from: 3.6, to: 2.2, color: [1, 0.8, 0.45], alpha: 1.8 });
    this.spawn(SMOKE, position, velocity.clone().multiplyScalar(0.85), { life: 0.7, from: 0.5, to: 3.2, color: [0.22, 0.21, 0.2], alpha: 0.6 });
  }

  impact(position, water) {
    const up = new THREE.Vector3(0, 1, 0);
    for (let i = 0; i < (water ? 6 : 4); i++) {
      const v = up.clone().multiplyScalar(water ? 9 + 13 * Math.random() : 4 + 7 * Math.random());
      v.x += (Math.random() - 0.5) * 5;
      v.z += (Math.random() - 0.5) * 5;
      this.spawn(water ? WATER : SMOKE, position, v, {
        life: 1.1 + Math.random() * 0.8, from: 0.7, to: 3.6, color: water ? [0.85, 0.9, 0.94] : [0.34, 0.29, 0.22], alpha: 0.75, drag: 1.7, rise: water ? -9 : 0,
      });
    }
  }

  fire(position, velocity, size) {
    if (Math.random() < 0.7) this.spawn(FIRE, position, velocity.clone().multiplyScalar(0.82), { life: 0.35 + Math.random() * 0.3, from: 0.8 * size, to: 2.8 * size, drag: 0.6 });
    this.glow(position, 7 * size, [1, 0.4, 0.1], 0.35);
  }

  vapour(jet, velocity, strength) {
    const p = new THREE.Vector3();
    for (const side of [-1, 1]) {
      if (Math.random() > 0.55) continue;
      jet.point([side * (1.6 + Math.random() * 2.6), 0.5, -0.5 + Math.random() * 3], p);
      this.spawn(SMOKE, p, velocity.clone().multiplyScalar(0.97), { life: 0.16, from: 0.9, to: 2.1, color: [1.0, 1.02, 1.05], alpha: 0.28 * Math.min(strength, 1), drag: 0.2 });
    }
  }

  muzzleLight(position) {
    this.gunLight.position.copy(position);
    this.gunLight.intensity = 70 * (0.5 + Math.random());
  }

  muzzle(position, attitude, velocity, own) {
    const forward = new THREE.Vector3(0, 0, -1).applyQuaternion(attitude);
    for (let i = 0; i < 3; i++) this.glow(position.clone().addScaledVector(forward, 0.4 + i * 0.75), (1.35 - i * 0.32) * (0.7 + Math.random() * 0.6), [1.5, 0.85, 0.35], 1.5);
    this.muzzleLight(position);
    this.spawn(SMOKE, position, velocity.clone().addScaledVector(forward, 18), { life: 0.5, from: 0.25, to: 1.5, color: [0.6, 0.6, 0.6], alpha: 0.28 });
    if (!own) return;
    // Spent cases leave through the belly.
    const down = new THREE.Vector3((Math.random() - 0.5) * 3, -9 - Math.random() * 4, 5).applyQuaternion(attitude);
    if (this.casings.length >= 72) this.casings.shift();
    this.casings.push({
      p: new THREE.Vector3(0.7, -0.85, -0.4).applyQuaternion(attitude).add(this.origin ?? position), v: down.add(velocity),
      axis: new THREE.Vector3().randomDirection(), spin: 20 + Math.random() * 25, born: this.time,
    });
  }

  flares(list, time) {
    this.flareTrails ??= new Map();
    const seen = new Set();
    const p = new THREE.Vector3();
    for (let i = 0; i < list.length; i += 5) {
      const id = list[i], age = list[i + 4];
      seen.add(id);
      p.fromArray(list, i + 1);
      const fade = Math.min(1, (4 - age) / 1.2) * (0.8 + 0.35 * Math.random());
      this.glow(p, 1.9, [2.2, 1.9, 1.5], 2.4 * fade);
      this.glow(p, 11, [1.0, 0.55, 0.25], 0.42 * fade);
      if (Math.random() < 0.6) this.spark(p, new THREE.Vector3().randomDirection().multiplyScalar(14).add(new THREE.Vector3(0, -8, 0)), [2.4, 1.6, 0.8], 0.3 + Math.random() * 0.5, 0.05, 0.05);
      if (!this.flareTrails.has(id)) this.flareTrails.set(id, this.trail({ width: 0.35, growth: 1.0, life: 3.6, alpha: 0.6, color: [0.88, 0.88, 0.9] }));
      this.flareTrails.get(id)?.add(p, time, 5);
    }
    for (const [id, trail] of this.flareTrails) {
      if (seen.has(id)) continue;
      this.release(trail);
      this.flareTrails.delete(id);
    }
  }

  /** Advances every effect and uploads the frame's instances. */
  update(dt, time, camera, tracers) {
    this.time = time;
    this.camera.copy(camera.position);
    this.updateParticles(dt);
    this.updateStreaks(dt, tracers);
    this.updateDebris(dt);
    this.updateTrails(camera);
    for (const ring of this.rings) {
      const age = (time - ring.start) / 0.7;
      ring.mesh.visible = age >= 0 && age < 1;
      if (!ring.mesh.visible) continue;
      ring.mesh.position.addScaledVector(ring.drift, dt);
      ring.mesh.quaternion.copy(camera.quaternion);
      ring.mesh.scale.setScalar(ring.size * (0.08 + 0.92 * Math.sqrt(age)));
      ring.mesh.material.uniforms.age.value = age;
    }
    this.flash.intensity *= Math.exp(-dt * 9);
    this.gunLight.intensity *= Math.exp(-dt * 40);

    const matrix = new THREE.Matrix4(), q = new THREE.Quaternion(), one = new THREE.Vector3(1, 1, 1);
    this.casings = this.casings.filter((casing) => time - casing.born < 1.6);
    this.casings.forEach((casing, i) => {
      casing.v.y -= 9.8 * dt;
      casing.v.multiplyScalar(1 - 0.35 * dt);
      casing.p.addScaledVector(casing.v, dt);
      this.casingMesh.setMatrixAt(i, matrix.compose(casing.p, q.setFromAxisAngle(casing.axis, casing.spin * (time - casing.born)), one));
    });
    this.casingMesh.count = this.casings.length;
    this.casingMesh.instanceMatrix.needsUpdate = true;
  }

  updateParticles(dt) {
    this.particles = this.particles.filter((particle) => this.time - particle.born < particle.life);
    const { array: place } = this.place, { array: tint } = this.tint, { array: state } = this.state;
    const eye = this.camera;
    for (const particle of this.particles) {
      particle.v.multiplyScalar(Math.exp(-particle.drag * dt));
      particle.v.y += particle.rise * dt;
      particle.p.addScaledVector(particle.v, dt);
      particle.distance = particle.p.distanceToSquared(eye);
    }
    this.particles.sort((a, b) => b.distance - a.distance);
    let n = 0;
    for (const particle of this.particles) {
      const age = Math.max((this.time - particle.born) / particle.life, 0);
      const size = particle.from + (particle.to - particle.from) * (1 - (1 - age) ** 2.2);
      const alpha = particle.kind === GLOW ? particle.alpha * (1 - age) ** 1.5 : particle.alpha;
      place.set([particle.p.x, particle.p.y, particle.p.z, size], n * 4);
      tint.set([...particle.color, alpha], n * 4);
      state.set([age, particle.spin + particle.turn * age * 3, particle.tile, particle.kind], n * 4);
      n++;
    }
    for (const glow of this.glows) {
      if (n >= this.capacity) break;
      place.set(glow.slice(0, 4), n * 4);
      tint.set(glow.slice(4, 8), n * 4);
      state.set([0, 0, 0, GLOW], n * 4);
      n++;
    }
    this.glows.length = 0;
    this.geometry.instanceCount = n;
    this.place.needsUpdate = this.tint.needsUpdate = this.state.needsUpdate = true;
  }

  updateStreaks(dt, tracers) {
    const { geometry, head, tail, hue } = this.streaks;
    let n = 0;
    const put = (x, y, z, vx, vy, vz, seconds, color, width) => {
      if (n >= 700) return;
      head.array.set([x, y, z], n * 3);
      tail.array.set([x - vx * seconds, y - vy * seconds, z - vz * seconds], n * 3);
      hue.array.set([...color, width], n * 4);
      n++;
    };
    for (let i = 0; i < tracers.length; i += 7) {
      const color = tracers[i + 6] ? [0.9, 3.4, 1.0] : [4.2, 1.7, 0.5];
      put(tracers[i], tracers[i + 1], tracers[i + 2], tracers[i + 3], tracers[i + 4], tracers[i + 5], 0.02, color, 0.13);
    }
    this.sparks = this.sparks.filter((spark) => this.time - spark.born < spark.life);
    for (const spark of this.sparks) {
      spark.v.multiplyScalar(Math.exp(-1.4 * dt));
      spark.v.y -= 9.8 * dt;
      spark.p.addScaledVector(spark.v, dt);
      const fade = 1 - (this.time - spark.born) / spark.life;
      put(spark.p.x, spark.p.y, spark.p.z, spark.v.x, spark.v.y, spark.v.z, spark.stretch, spark.color.map((c) => c * fade), spark.width);
    }
    geometry.instanceCount = n;
    head.needsUpdate = tail.needsUpdate = hue.needsUpdate = true;
  }

  updateDebris(dt) {
    if (!this.debris) return;
    this.debris = this.debris.filter((piece) => {
      piece.v.multiplyScalar(Math.exp(-0.5 * dt));
      piece.v.y -= 9.8 * dt;
      piece.p.addScaledVector(piece.v, dt);
      piece.trail.add(piece.p, this.time, 3);
      this.glow(piece.p, 1.5, [1.4, 0.6, 0.2], 0.9);
      if (this.time < piece.end) return true;
      this.release(piece.trail);
      return false;
    });
  }

  updateTrails(camera) {
    this.trails = this.trails.filter((trail) => {
      while (trail.points.length && this.time - trail.points[0].t > trail.life) trail.points.shift();
      return trail.open || trail.points.length > 1;
    });
    const { position, tint, across } = this.ribbonBuffers;
    const index = this.ribbonIndex.array;
    const along = new THREE.Vector3(), view = new THREE.Vector3(), side = new THREE.Vector3();
    const up = new THREE.Vector3(0, 1, 0).applyQuaternion(camera.quaternion);
    let v = 0, e = 0;
    for (const trail of this.trails) {
      const { points } = trail;
      if (points.length < 2) continue;
      let length = 0;
      for (let i = 0; i < points.length; i++) {
        const here = points[i];
        const a = points[Math.max(i - 1, 0)].p, b = points[Math.min(i + 1, points.length - 1)].p;
        along.subVectors(b, a);
        view.subVectors(here.p, camera.position);
        side.crossVectors(along, view);
        if (side.lengthSq() < 1e-6) side.set(1, 0, 0);
        side.normalize();
        // Keep the lit side of the ribbon facing the sun.
        const lit = side.dot(up) * Math.sign(SUN.y) >= 0 ? 1 : -1;
        const age = Math.min((this.time - here.t) / trail.life, 1);
        const width = trail.width + trail.growth * Math.sqrt(age * trail.life);
        if (i > 0) length += here.p.distanceTo(points[i - 1].p);
        const taper = Math.min(i / 3, 1) * (1 - age) ** 1.2;
        for (const s of [1, -1]) {
          const w = s * width;
          position.array.set([here.p.x + side.x * w, here.p.y + side.y * w, here.p.z + side.z * w], v * 3);
          tint.array.set([...trail.color, trail.alpha * taper], v * 4);
          across.array.set([s * lit, here.t * 170], v * 2);
          v++;
        }
        if (i > 0) {
          index.set([v - 4, v - 3, v - 2, v - 2, v - 3, v - 1], e);
          e += 6;
        }
      }
    }
    this.ribbon.setDrawRange(0, e);
    position.needsUpdate = tint.needsUpdate = across.needsUpdate = this.ribbonIndex.needsUpdate = true;
  }
}
