// Reflective ocean with animated waves, sun glitter, shallows and foam.
import * as THREE from "three";
import { HAZE_GLSL, SKY_LOOKUP } from "./atmosphere.js";
import { MAP_SIZE } from "./terrain.js";

export class Ocean {
  constructor({ sky, waves, noiseMap, heightMap }) {
    this.uniforms = {
      skyMap: { value: sky.map }, waves: { value: waves }, noiseMap: { value: noiseMap }, heightMap: { value: heightMap }, time: { value: 0 },
    };
    const geometry = new THREE.RingGeometry(0.0001, 1, 64, 24).rotateX(-Math.PI / 2);
    // Rings grow quadratically, so nearby water keeps depth precision.
    const p = geometry.attributes.position;
    for (let i = 0; i < p.count; i++) {
      const r = Math.hypot(p.getX(i), p.getZ(i));
      p.setXYZ(i, p.getX(i) * r * 110000, 0, p.getZ(i) * r * 110000);
    }
    this.mesh = new THREE.Mesh(
      geometry,
      new THREE.ShaderMaterial({
        uniforms: this.uniforms,
        vertexShader: /* glsl */ `
          varying vec3 vWorld;
          void main() {
            vec4 w = modelMatrix * vec4(position, 1.0);
            vWorld = w.xyz;
            gl_Position = projectionMatrix * viewMatrix * w;
          }`,
        fragmentShader: /* glsl */ `
          varying vec3 vWorld;
          uniform sampler2D waves, noiseMap, heightMap;
          uniform float time;
          ${SKY_LOOKUP}
          ${HAZE_GLSL}
          vec2 slope(vec2 uv) { return texture2D(waves, uv).xy * 2.0 - 1.0; }
          void main() {
            vec3 ray = vWorld - cameraPosition;
            float dist = length(ray);
            vec3 V = -ray / dist;
            vec2 p = vWorld.xz;
            vec4 swell = texture2D(noiseMap, p / 9000.0 + time * 0.0004);
            // Several drifting scales hide the tiling; fine ones fade with distance.
            vec2 s = slope(p / 610.0 + time * vec2(0.006, 0.003)) * 0.55;
            s += slope(p.yx / 1730.0 - time * vec2(0.002, 0.0035)) * 0.45;
            s += slope(p / 143.0 + time * vec2(-0.018, 0.022)) * 0.75 * exp(-dist / 9000.0);
            s += slope(p.yx / 31.0 + time * vec2(0.05, 0.034)) * 0.65 * exp(-dist / 1800.0);
            s *= 0.30 + 0.35 * swell.r;
            vec3 N = normalize(vec3(s.x, 1.0, s.y));
            float facing = max(dot(N, V), 0.02);
            float fresnel = 0.02 + 0.98 * pow(1.0 - facing, 5.0) * 0.82;
            vec3 R = reflect(-V, N);
            R.y = abs(R.y) + 0.03;
            vec3 sky = skyRadiance(normalize(R));

            vec2 mapUv = p / ${MAP_SIZE.toFixed(1)} + 0.5;
            float inside = step(0.0, mapUv.x) * step(mapUv.x, 1.0) * step(0.0, mapUv.y) * step(mapUv.y, 1.0);
            float depth = mix(90.0, max(-texture2D(heightMap, mapUv).r, 0.0), inside);
            float cloudShade = 1.0 - 0.30 * smoothstep(0.50, 0.64, texture2D(noiseMap, p / 21000.0 + 0.3).r);
            vec3 deep = mix(vec3(0.004, 0.026, 0.050), vec3(0.006, 0.042, 0.062), swell.g);
            vec3 shallow = vec3(0.030, 0.215, 0.215);
            vec3 body = mix(deep, shallow, exp(-depth / 11.0) * 0.9) * (0.75 + 0.6 * max(SUN_DIR.y, 0.0)) * cloudShade;
            // Light scattered through the crests.
            body += vec3(0.004, 0.032, 0.030) * max(s.x + s.y, 0.0) * 1.6;

            // Sun path: a GGX lobe that widens with distance as waves average out.
            vec3 H = normalize(V + SUN_DIR);
            float a = mix(0.045, 0.17, 1.0 - exp(-dist / 7000.0));
            float nh = max(dot(N, H), 0.0);
            float d = nh * nh * (a * a - 1.0) + 1.0;
            float lobe = a * a / (3.14159 * d * d);
            float glint = lobe * (0.02 + 0.98 * pow(1.0 - max(dot(V, H), 0.0), 5.0)) / max(4.0 * facing, 0.25);
            vec3 color = mix(body, sky, fresnel) + SUN_RGB * min(glint, 9.0) * 2.4 * cloudShade;

            float foamNoise = texture2D(noiseMap, p / 60.0 + time * 0.01).g * 0.6 + texture2D(noiseMap, p / 17.0 - time * 0.02).b * 0.4;
            float surf = (1.0 - smoothstep(0.0, 3.2 + 1.6 * sin(time * 0.5 + swell.r * 40.0), depth)) * inside;
            float caps = smoothstep(0.66, 0.80, foamNoise + s.x * 0.5) * exp(-dist / 5000.0) * 0.35;
            color = mix(color, vec3(0.80, 0.84, 0.86), clamp(surf * smoothstep(0.30, 0.62, foamNoise) + caps, 0.0, 0.85));
            gl_FragColor = vec4(applyHaze(color, ray), 1.0);
            #include <tonemapping_fragment>
            #include <colorspace_fragment>
          }`,
      }),
    );
    this.mesh.frustumCulled = false;
    this.mesh.renderOrder = 1;
  }

  update(camera, time) {
    // Snap to a coarse grid so the vertices do not swim.
    this.mesh.position.set(Math.round(camera.x / 50) * 50, 0, Math.round(camera.z / 50) * 50);
    this.uniforms.time.value = time;
  }
}
