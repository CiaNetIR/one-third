// Loads the glTF models and keeps one visual per simulated aircraft and missile.
import * as THREE from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import { JET } from "./sim.js";

// Positions in the model frame: +X right, +Y up, -Z forward.
const SHAPE = {
  player: {
    nozzles: [[-0.95, 0.06, 9.0], [0.95, 0.06, 9.0]], nozzleRadius: 0.52, tips: [[-6.8, -0.07, 3.1], [6.8, -0.07, 3.1]],
    muzzle: [1.26, 0.55, -2.6],
    stores: [[-4.88, -0.72, 2.4], [4.88, -0.72, 2.4], [-4.52, -0.72, 2.4], [4.52, -0.72, 2.4], [-3.18, -0.72, 1.0], [3.18, -0.72, 1.0], [-2.82, -0.72, 1.0], [2.82, -0.72, 1.0]],
  },
  bandit: {
    nozzles: [[-1.2, -0.1, 9.85], [1.2, -0.1, 9.85]], nozzleRadius: 0.48, tips: [[-7.0, 0.01, 4.8], [7.0, 0.01, 4.8]],
    muzzle: [1.1, 0.4, -3.5], stores: [],
  },
};

function flameMaterial(uniforms) {
  return new THREE.ShaderMaterial({
    uniforms,
    vertexShader: /* glsl */ `
      uniform float power, time;
      varying float vAlong;
      varying float vEdge;
      void main() {
        vAlong = uv.y;
        float r = mix(1.0, 0.24, pow(uv.y, 0.8)) * (1.0 + 0.10 * sin(uv.y * 44.0) * (1.0 - uv.y));
        float flicker = 1.0 + 0.05 * sin(time * 71.0) + 0.04 * sin(time * 113.0);
        vec3 p = vec3(position.xy * r, position.z * (0.35 + 0.65 * power) * flicker);
        vec4 mv = modelViewMatrix * vec4(p, 1.0);
        vec3 n = normalize(normalMatrix * vec3(position.xy, 0.12));
        vEdge = abs(dot(n, normalize(-mv.xyz)));
        gl_Position = projectionMatrix * mv;
      }`,
    fragmentShader: /* glsl */ `
      uniform float power, time;
      varying float vAlong;
      varying float vEdge;
      void main() {
        float diamonds = 0.45 + 0.95 * pow(0.5 + 0.5 * cos(vAlong * 44.0), 3.0) * (1.0 - vAlong);
        vec3 hot = mix(vec3(0.75, 0.85, 1.5), vec3(1.6, 0.72, 0.26), smoothstep(0.0, 0.42, vAlong));
        vec3 color = mix(hot, vec3(1.0, 0.24, 0.06), smoothstep(0.35, 1.0, vAlong));
        float body = pow(vEdge, 1.7) * pow(1.0 - vAlong, 1.4) * diamonds;
        gl_FragColor = vec4(color * body * power * 2.6, 1.0);
        #include <tonemapping_fragment>
        #include <colorspace_fragment>
      }`,
    blending: THREE.AdditiveBlending, transparent: true, depthWrite: false, side: THREE.DoubleSide,
  });
}

function flameGeometry(radius, length) {
  // An open tube along +Z with uv.y running from the nozzle to the tip.
  const geometry = new THREE.CylinderGeometry(radius, radius, length, 20, 28, true);
  geometry.rotateX(-Math.PI / 2).translate(0, 0, length / 2);
  const p = geometry.attributes.position, uv = geometry.attributes.uv;
  for (let i = 0; i < p.count; i++) uv.setY(i, p.getZ(i) / length);
  return geometry;
}

function prepare(scene, shadows) {
  scene.traverse((node) => {
    if (!node.isMesh) return;
    const { material } = node;
    const glass = material.transparent;
    node.castShadow = shadows && !glass;
    node.receiveShadow = shadows && !glass;
    if (glass) {
      material.depthWrite = false;
      material.side = THREE.DoubleSide;
      material.envMapIntensity = 1.7;
      node.renderOrder = 6;
    }
    for (const map of [material.map, material.normalMap, material.roughnessMap]) if (map) map.anisotropy = 8;
    if (material.normalMap) material.normalScale.set(0.55, 0.55);
  });
  return scene;
}

export async function loadModels(shadows, onProgress) {
  const loader = new GLTFLoader();
  const names = ["player_jet", "bandit_jet", "missile", "cockpit"];
  let done = 0;
  const loaded = await Promise.all(
    names.map(async (name) => {
      const gltf = await loader.loadAsync(`assets/models/${name}.gltf`);
      onProgress(++done / names.length);
      return prepare(gltf.scene, shadows);
    }),
  );
  return { player: loaded[0], bandit: loaded[1], missile: loaded[2], cockpit: loaded[3] };
}

class JetVisual {
  constructor(models, kind) {
    this.shape = SHAPE[kind];
    this.root = new THREE.Group();
    this.root.add(models[kind].clone());
    this.uniforms = { power: { value: 0 }, time: { value: 0 } };
    const outer = flameMaterial(this.uniforms);
    const long = flameGeometry(this.shape.nozzleRadius, 8.5), core = flameGeometry(this.shape.nozzleRadius * 0.6, 4.2);
    this.flames = this.shape.nozzles.flatMap(([x, y, z]) =>
      [long, core].map((geometry) => {
        const flame = new THREE.Mesh(geometry, outer);
        flame.position.set(x, y, z);
        flame.renderOrder = 5;
        this.root.add(flame);
        return flame;
      }),
    );
    this.stores = this.shape.stores.map(([x, y, z]) => {
      const store = models.missile.clone();
      store.position.set(x, y, z);
      this.root.add(store);
      return store;
    });
    this.trails = null;
    this.smoke = null;
  }

  /** World position of a point in the model frame. */
  point(offset, target) {
    return target.set(...offset).applyQuaternion(this.root.quaternion).add(this.root.position);
  }

  dispose() {
    this.root.removeFromParent();
    for (const flame of this.flames) flame.geometry.dispose();
    this.flames[0].material.dispose();
  }
}

export class Aircraft {
  constructor(scene, models) {
    this.scene = scene;
    this.models = models;
    this.jets = new Map();
    this.missiles = new Map();
  }

  get player() {
    return this.jets.get(0);
  }

  clear(effects) {
    for (const [, jet] of this.jets) {
      jet.trails?.forEach((trail) => effects.release(trail));
      if (jet.smoke) effects.release(jet.smoke);
      jet.dispose();
    }
    for (const [, missile] of this.missiles) {
      effects.release(missile.trail);
      missile.root.removeFromParent();
    }
    this.jets.clear();
    this.missiles.clear();
  }

  update(mission, effects, time, hidePlayer) {
    const { jets, missiles, hud } = mission;
    const seen = new Set();
    const point = new THREE.Vector3(), velocity = new THREE.Vector3();
    for (let i = 0; i < jets.length; i += JET.stride) {
      const id = jets[i];
      if (jets[i + JET.status] === 2) continue;
      seen.add(id);
      let jet = this.jets.get(id);
      if (!jet) {
        jet = new JetVisual(this.models, jets[i + JET.hostile] ? "bandit" : "player");
        this.jets.set(id, jet);
        this.scene.add(jet.root);
      }
      jet.root.position.fromArray(jets, i + JET.x);
      jet.root.quaternion.fromArray(jets, i + JET.qx);
      velocity.fromArray(jets, i + JET.vx);
      jet.velocity = velocity.clone();
      jet.root.visible = !(hidePlayer && id === 0);
      const reheat = jets[i + JET.reheat], spool = jets[i + JET.spool];
      jet.uniforms.power.value = reheat;
      jet.uniforms.time.value = time + id;
      for (const flame of jet.flames) flame.visible = reheat > 0.02;

      if (jet.root.visible) {
        for (const nozzle of jet.shape.nozzles) {
          jet.point([nozzle[0], nozzle[1], nozzle[2] - 0.5], point);
          effects.glow(point, 0.9 + 0.35 * reheat, [1.6, 0.55, 0.18], 0.10 + 0.25 * spool + 0.9 * reheat);
          if (reheat > 0.02) effects.glow(point, 4.2, [1.0, 0.42, 0.14], 0.22 * reheat);
        }
      }

      // Wing-tip vortices appear when the wing works hard.
      const g = Math.abs(jets[i + JET.g]), pulling = g > 4 || jets[i + JET.aoa] > 0.24;
      if (pulling && jet.root.visible) {
        jet.trails ??= jet.shape.tips.map(() => effects.trail({ width: 0.10, growth: 0.30, life: 1.7, alpha: 0.42, color: [0.95, 0.97, 1.0] }));
        jet.trails.forEach((trail, k) => trail?.add(jet.point(jet.shape.tips[k], point), time, 5));
        if (g > 6) effects.vapour(jet, velocity, (g - 6) / 3);
      } else if (jet.trails) {
        jet.trails.forEach((trail) => effects.release(trail));
        jet.trails = null;
      }

      const health = jets[i + JET.health], falling = jets[i + JET.status] === 1;
      if (falling || health < 0.45) {
        jet.smoke ??= effects.trail({ width: 0.9, growth: 1.9, life: 5, alpha: falling ? 0.9 : 0.55, color: [0.06, 0.055, 0.05] });
        jet.smoke?.add(jet.point([0.4, 0.3, 7], point), time, 9);
        if (falling || health < 0.22) effects.fire(jet.point([0.4, 0.4, 5], point), velocity, falling ? 1.8 : 1.0);
      } else if (jet.smoke) {
        effects.release(jet.smoke);
        jet.smoke = null;
      }

      if (id === 0) {
        const infrared = hud[15], radar = hud[16];
        jet.stores.forEach((store, k) => (store.visible = k < 4 ? k < infrared : k - 4 < radar));
      }
      if (jets[i + JET.firing] && jet.root.visible) effects.muzzle(jet.point(jet.shape.muzzle, point), jet.root.quaternion, velocity, id === 0);
      else if (jets[i + JET.firing] && id === 0) effects.muzzleLight(jet.point(jet.shape.muzzle, point));
    }
    for (const [id, jet] of this.jets) {
      if (seen.has(id)) continue;
      jet.trails?.forEach((trail) => effects.release(trail));
      if (jet.smoke) effects.release(jet.smoke);
      jet.dispose();
      this.jets.delete(id);
    }

    seen.clear();
    const forward = new THREE.Vector3(0, 0, -1);
    for (let i = 0; i < missiles.length; i += 10) {
      const id = missiles[i];
      seen.add(id);
      let missile = this.missiles.get(id);
      if (!missile) {
        missile = {
          root: this.models.missile.clone(),
          trail: effects.trail({ width: 0.42, growth: 1.25, life: 7.5, alpha: 0.85, color: [0.93, 0.93, 0.95] }),
        };
        this.missiles.set(id, missile);
        this.scene.add(missile.root);
      }
      missile.root.position.fromArray(missiles, i + 1);
      velocity.fromArray(missiles, i + 4);
      missile.root.quaternion.setFromUnitVectors(forward, point.copy(velocity).normalize());
      if (missiles[i + 7]) {
        point.copy(velocity).normalize().multiplyScalar(-2.1).add(missile.root.position);
        missile.trail?.add(point, time, 11);
        effects.glow(point, 1.5, [1.9, 1.2, 0.6], 1.3);
        effects.glow(point, 7, [1.0, 0.45, 0.15], 0.30);
      }
    }
    for (const [id, missile] of this.missiles) {
      if (seen.has(id)) continue;
      effects.release(missile.trail);
      missile.root.removeFromParent();
      this.missiles.delete(id);
    }
  }
}
