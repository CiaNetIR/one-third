// Cumulus field made of lit, depth-sorted billboards.
import * as THREE from "three";
import { HAZE_GLSL, SUN_GLSL } from "./atmosphere.js";

const FIELD = 44000; // the field repeats around the camera

export class Clouds {
  constructor(puffs, count, heightAt) {
    let s = 77;
    const random = () => (s = (Math.imul(s, 1664525) + 1013904223) >>> 0) / 4294967296;
    this.sprites = [];
    while (this.sprites.length < count) {
      const x = random() * FIELD, z = random() * FIELD;
      const scale = 0.5 + random() ** 2 * 1.5;
      const base = 1350 + random() * 900;
      if (heightAt(x - FIELD / 2, z - FIELD / 2) > base - 500) continue;
      const lumps = Math.round(8 + 14 * scale);
      for (let i = 0; i < lumps && this.sprites.length < count; i++) {
        // A flat base with towers near the middle.
        const angle = random() * 6.283, reach = Math.sqrt(random());
        const lift = random() ** 1.6 * (1 - reach * 0.75);
        this.sprites.push({
          x: x + Math.cos(angle) * reach * 950 * scale,
          y: base + lift * 760 * scale,
          z: z + Math.sin(angle) * reach * 700 * scale,
          size: (300 + 330 * random()) * (0.75 + 0.35 * scale) * (1 - 0.35 * reach),
          tone: 0.35 + 0.65 * Math.min(lift * 1.7 + random() * 0.25, 1),
          tile: Math.floor(random() * 4), spin: random() * 6.283, distance: 0,
        });
      }
    }
    const geometry = new THREE.InstancedBufferGeometry();
    geometry.setAttribute("position", new THREE.BufferAttribute(new Float32Array([-1, -1, 0, 1, -1, 0, 1, 1, 0, -1, 1, 0]), 3));
    geometry.setIndex([0, 1, 2, 0, 2, 3]);
    this.a = new THREE.InstancedBufferAttribute(new Float32Array(count * 4), 4).setUsage(THREE.DynamicDrawUsage);
    this.b = new THREE.InstancedBufferAttribute(new Float32Array(count * 3), 3).setUsage(THREE.DynamicDrawUsage);
    geometry.setAttribute("place", this.a);
    geometry.setAttribute("look", this.b);
    geometry.instanceCount = count;
    this.mesh = new THREE.Mesh(
      geometry,
      new THREE.ShaderMaterial({
        uniforms: { puffs: { value: puffs } },
        vertexShader: /* glsl */ `
          attribute vec4 place;
          attribute vec3 look;
          varying vec2 vUv;
          varying vec2 vLocal;
          varying vec3 vRay;
          varying float vTone;
          varying vec3 vSun;
          ${SUN_GLSL}
          void main() {
            float c = cos(look.z), s = sin(look.z);
            vec2 turned = mat2(c, s, -s, c) * position.xy;
            vec4 mv = viewMatrix * vec4(place.xyz, 1.0);
            mv.xy += turned * place.w * vec2(1.15, 0.85);
            vRay = (vec4(mv.xyz, 0.0) * viewMatrix).xyz;
            vUv = (position.xy * 0.5 + 0.5 + vec2(mod(look.y, 2.0), floor(look.y / 2.0))) * 0.5;
            vLocal = turned;
            vTone = look.x;
            vSun = (viewMatrix * vec4(SUN_DIR, 0.0)).xyz;
            gl_Position = projectionMatrix * mv;
          }`,
        fragmentShader: /* glsl */ `
          varying vec2 vUv, vLocal;
          varying vec3 vRay, vSun;
          varying float vTone;
          uniform sampler2D puffs;
          ${HAZE_GLSL}
          void main() {
            vec4 puff = texture2D(puffs, vUv);
            float dist = length(vRay);
            float alpha = puff.a * smoothstep(60.0, 520.0, dist) * (1.0 - smoothstep(18000.0, 21500.0, dist));
            if (alpha < 0.004) discard;
            vec3 n = normalize(vec3(vLocal + (puff.r - 0.75) * 0.9, sqrt(max(1.0 - dot(vLocal, vLocal), 0.05))));
            float light = clamp(dot(n, vSun) * 0.55 + 0.45, 0.0, 1.0) * (0.45 + 0.55 * vTone);
            vec3 shade = vec3(0.235, 0.300, 0.400);
            vec3 lit = vec3(1.18, 1.10, 1.02);
            vec3 color = mix(shade, lit, light * light * (1.7 - 0.7 * light)) * (0.72 + 0.36 * puff.r);
            // Forward scattering lights up thin edges in front of the sun.
            float forward = pow(max(dot(vRay / dist, SUN_DIR), 0.0), 10.0);
            color += SUN_RGB * forward * (1.0 - puff.a) * 1.3;
            gl_FragColor = vec4(applyHaze(color, vRay), alpha * 0.92);
            #include <tonemapping_fragment>
            #include <colorspace_fragment>
          }`,
        transparent: true, depthWrite: false,
      }),
    );
    this.mesh.frustumCulled = false;
    this.mesh.renderOrder = 2;
    this.frame = 0;
  }

  update(camera, wind) {
    if (this.frame++ % 6) return;
    const wrap = (v, c) => c + ((((v - c + FIELD / 2) % FIELD) + FIELD) % FIELD) - FIELD / 2;
    for (const sprite of this.sprites) {
      sprite.wx = wrap(sprite.x + wind, camera.x);
      sprite.wz = wrap(sprite.z, camera.z);
      sprite.distance = (sprite.wx - camera.x) ** 2 + (sprite.y - camera.y) ** 2 + (sprite.wz - camera.z) ** 2;
    }
    this.sprites.sort((a, b) => b.distance - a.distance);
    this.sprites.forEach((sprite, i) => {
      this.a.array.set([sprite.wx, sprite.y, sprite.wz, sprite.size], i * 4);
      this.b.array.set([sprite.tone, sprite.tile, sprite.spin], i * 3);
    });
    this.a.needsUpdate = this.b.needsUpdate = true;
  }
}
