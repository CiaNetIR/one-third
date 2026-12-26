// Chase, cockpit and tactical cameras, plus the cinematic menu camera.
import * as THREE from "three";
import { HUD, JET } from "./sim.js";

export const VIEWS = ["chase", "cockpit", "tactical"];

const damp = (rate, dt) => 1 - Math.exp(-rate * dt);

export class CameraRig {
  constructor(camera) {
    this.camera = camera;
    this.view = "chase";
    this.attitude = new THREE.Quaternion();
    this.kick = 0; // shake energy
    this.pull = 0; // smoothed g
    this.orbit = { yaw: 0.6, pitch: 0.35, distance: 60 };
    this.fresh = true;
    this.shot = 0;
  }

  next() {
    this.view = VIEWS[(VIEWS.indexOf(this.view) + 1) % VIEWS.length];
    this.fresh = true;
    return this.view;
  }

  shake(amount) {
    this.kick = Math.min(this.kick + amount, 1.4);
  }

  update(mission, dt, time, heightAt) {
    const { jets, hud } = mission;
    const { camera } = this;
    const position = new THREE.Vector3().fromArray(jets, JET.x);
    const attitude = new THREE.Quaternion().fromArray(jets, JET.qx);
    const velocity = new THREE.Vector3().fromArray(jets, JET.vx);
    const portrait = camera.aspect < 1;
    this.pull += (hud[HUD.g] - this.pull) * damp(4, dt);
    this.kick *= Math.exp(-3.4 * dt);
    let fov = portrait ? 76 : 58;

    if (mission.demo) this.cinematic(position, attitude, velocity, jets, time);
    else if (this.view === "cockpit") {
      // Gravity pushes the pilot's head down and back.
      const head = new THREE.Vector3(0, 1.12 - 0.006 * (this.pull - 1), -5.25);
      camera.position.copy(head.applyQuaternion(attitude).add(position));
      camera.quaternion.copy(attitude);
      camera.rotateX(-0.13); // eyes slightly down, so the displays stay in view
      fov = portrait ? 84 : 74;
    } else if (this.view === "tactical") {
      const target = this.targetPosition(jets, hud[HUD.target]);
      const { yaw, pitch, distance } = this.orbit;
      const offset = new THREE.Vector3(Math.sin(yaw) * Math.cos(pitch), Math.sin(pitch), Math.cos(yaw) * Math.cos(pitch));
      if (target && !this.dragged) {
        // Keep the player in front with the target behind it.
        const away = position.clone().sub(target).normalize();
        offset.lerp(away.add(new THREE.Vector3(0, 0.28, 0)), 0.9).normalize();
      }
      this.offset ??= offset.clone();
      if (this.fresh) this.offset.copy(offset);
      this.offset.lerp(offset, damp(2.5, dt)).normalize();
      camera.position.copy(position).addScaledVector(this.offset, distance * (portrait ? 1.35 : 1));
      camera.up.set(0, 1, 0);
      camera.lookAt(position);
      fov = portrait ? 68 : 52;
    } else {
      if (this.fresh) this.attitude.copy(attitude);
      // The camera follows with a lag, so turns show the top of the aircraft.
      this.attitude.slerp(attitude, damp(5.2, dt));
      const boost = hud[HUD.reheat];
      const back = (portrait ? 29 : 21.5) + 1.8 * boost + Math.max(this.pull - 1, 0) * 0.22;
      const offset = new THREE.Vector3(0, portrait ? 6.2 : 4.9, back).applyQuaternion(this.attitude);
      camera.position.copy(position).add(offset);
      camera.quaternion.copy(this.attitude);
      camera.rotateX(-0.045);
      fov += Math.min(Math.max(hud[HUD.speed] - 250, 0) / 55, 12) + 3.5 * boost - Math.min(Math.max(this.pull - 2, 0), 7) * 0.5;
    }

    const buffet = Math.max(Math.abs(hud[HUD.g]) - 5.5, 0) * 0.02 + Math.max(hud[HUD.aoa] - 20, 0) * 0.012 + (hud[HUD.firing] ? 0.05 : 0);
    const shake = mission.demo ? 0 : (this.kick * this.kick + buffet) * (this.view === "cockpit" ? 0.013 : 0.007);
    if (shake > 0) {
      camera.rotateX(shake * Math.sin(time * 71) * Math.cos(time * 37));
      camera.rotateY(shake * Math.sin(time * 59 + 1));
      camera.rotateZ(shake * Math.sin(time * 47 + 2));
    }
    const floor = Math.max(heightAt(camera.position.x, camera.position.z), 0) + 4;
    if (camera.position.y < floor) camera.position.y = floor;
    camera.fov += (fov - camera.fov) * (this.fresh ? 1 : damp(4, dt));
    camera.updateProjectionMatrix();
    camera.updateMatrixWorld();
    this.fresh = false;
  }

  targetPosition(jets, id) {
    for (let i = 0; i < jets.length; i += JET.stride) if (jets[i] === id && id > 0) return new THREE.Vector3().fromArray(jets, i + JET.x);
    return null;
  }

  cinematic(position, attitude, velocity, jets, time) {
    const shot = Math.floor(time / 9);
    const phase = (time % 9) / 9;
    const forward = velocity.clone().normalize();
    const side = new THREE.Vector3().crossVectors(forward, new THREE.Vector3(0, 1, 0)).normalize();
    const { camera } = this;
    const styles = [
      () => position.clone().addScaledVector(forward, 24 - 18 * phase).addScaledVector(side, 17).add(new THREE.Vector3(0, 5, 0)),
      () => position.clone().addScaledVector(forward, -26).addScaledVector(side, -9 + 18 * phase).add(new THREE.Vector3(0, 7, 0)),
      () => position.clone().addScaledVector(forward, -8 + 14 * phase).addScaledVector(side, -21).add(new THREE.Vector3(0, -2, 0)),
    ];
    camera.position.copy(styles[shot % styles.length]());
    camera.up.set(0, 1, 0);
    camera.lookAt(position);
  }
}
