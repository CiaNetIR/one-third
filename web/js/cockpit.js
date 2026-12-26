// First-person cockpit: its own scene, drawn over the world with a near clip plane.
import * as THREE from "three";
import { HUD, JET } from "./sim.js";

const EYE = new THREE.Vector3(0, 1.12, -5.25);
const SIZE = 256;

export class Cockpit {
  constructor(model, environment, sunLight) {
    this.scene = new THREE.Scene();
    this.scene.environment = environment;
    this.scene.environmentIntensity = 1.9;
    this.root = new THREE.Group().add(model);
    this.scene.add(this.root);
    const sun = new THREE.DirectionalLight(sunLight.color, 3.4);
    sun.position.copy(sunLight.position).sub(sunLight.target.position);
    this.scene.add(sun, new THREE.HemisphereLight(0xbfd6ee, 0x3a4048, 1.4));
    this.camera = new THREE.PerspectiveCamera(60, 1, 0.03, 20);
    this.frame = 0;
    this.pages = [[-0.33, 0.24, 0.24, -0.58], [0, 0.27, 0.3, -0.6], [0.33, 0.24, 0.24, -0.58]].map(([x, w, h, z]) => {
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = SIZE;
      const texture = new THREE.CanvasTexture(canvas);
      texture.colorSpace = THREE.SRGBColorSpace;
      const page = new THREE.Mesh(new THREE.PlaneGeometry(w, h), new THREE.MeshBasicMaterial({ map: texture, toneMapped: false }));
      page.position.set(x, z, -0.645);
      page.rotation.x = THREE.MathUtils.degToRad(-14);
      this.root.add(page);
      return { g: canvas.getContext("2d"), texture };
    });
  }

  update(mission, camera, time) {
    const { hud, jets } = mission;
    const attitude = new THREE.Quaternion().fromArray(jets, JET.qx);
    this.root.quaternion.copy(attitude);
    const eye = EYE.clone().applyQuaternion(attitude).add(new THREE.Vector3().fromArray(jets, JET.x));
    this.camera.position.copy(camera.position).sub(eye);
    this.camera.quaternion.copy(camera.quaternion);
    this.camera.fov = camera.fov;
    this.camera.aspect = camera.aspect;
    this.camera.updateProjectionMatrix();
    if (this.frame++ % 6 === 0) {
      this.engine(this.pages[0], hud);
      this.attitude(this.pages[1], hud);
      this.stores(this.pages[2], hud, time);
      for (const page of this.pages) page.texture.needsUpdate = true;
    }
  }

  begin({ g }, title) {
    g.fillStyle = "#020805";
    g.fillRect(0, 0, SIZE, SIZE);
    g.font = "bold 17px monospace";
    g.textAlign = "left";
    g.fillStyle = "#4fd08a";
    g.fillText(title, 12, 24);
    g.strokeStyle = "#1f5a3c";
    g.lineWidth = 2;
    g.strokeRect(5, 5, SIZE - 10, SIZE - 10);
  }

  engine(page, hud) {
    const { g } = page;
    this.begin(page, "ENG");
    const rows = [["RPM", hud[HUD.spool], "#4fd08a"], ["A/B", hud[HUD.reheat], "#ffb545"], ["FUEL", hud[HUD.fuel], hud[HUD.fuel] < 0.15 ? "#ff5a48" : "#5fc4ff"], ["HULL", hud[HUD.health], hud[HUD.health] < 0.4 ? "#ff5a48" : "#4fd08a"]];
    rows.forEach(([name, value, color], i) => {
      const y = 58 + i * 50;
      g.fillStyle = "#4fd08a";
      g.fillText(name, 14, y);
      g.fillText(`${Math.round(value * 100)}`.padStart(3), 200, y);
      g.fillStyle = "#0d2519";
      g.fillRect(14, y + 9, 226, 12);
      g.fillStyle = color;
      g.fillRect(14, y + 9, 226 * Math.min(Math.max(value, 0), 1), 12);
    });
  }

  attitude(page, hud) {
    const { g } = page;
    g.save();
    g.beginPath();
    g.rect(0, 0, SIZE, SIZE);
    g.clip();
    g.translate(SIZE / 2, SIZE / 2);
    g.rotate(-THREE.MathUtils.degToRad(hud[HUD.roll]));
    const y = hud[HUD.pitch] * 3.4;
    g.fillStyle = "#1b5d96";
    g.fillRect(-400, -900 + y, 800, 900);
    g.fillStyle = "#5b3c1f";
    g.fillRect(-400, y, 800, 900);
    g.strokeStyle = "#ffffff";
    g.fillStyle = "#ffffff";
    g.lineWidth = 2;
    g.font = "13px monospace";
    g.textAlign = "center";
    for (let p = -80; p <= 80; p += 10) {
      const half = p === 0 ? 400 : 26;
      g.beginPath();
      g.moveTo(-half, y - p * 3.4);
      g.lineTo(half, y - p * 3.4);
      g.stroke();
      if (p) g.fillText(`${Math.abs(p)}`, 42, y - p * 3.4 + 4);
    }
    g.restore();
    g.strokeStyle = "#ffcf40";
    g.lineWidth = 5;
    g.beginPath();
    g.moveTo(58, 128);
    g.lineTo(104, 128);
    g.lineTo(128, 146);
    g.lineTo(152, 128);
    g.lineTo(198, 128);
    g.stroke();
  }

  stores(page, hud, time) {
    const { g } = page;
    this.begin(page, "SMS");
    const rows = [["GUN", hud[HUD.ammo]], ["AIM-9X", hud[HUD.infrared]], ["AIM-120", hud[HUD.radar]], ["FLARE", hud[HUD.flares]]];
    rows.forEach(([name, value], i) => {
      const chosen = i - 1 === hud[HUD.weapon];
      g.fillStyle = chosen ? "#ffb545" : "#4fd08a";
      g.fillText(`${chosen ? ">" : " "}${name}`, 14, 62 + i * 34);
      g.fillText(`${Math.round(value)}`.padStart(4), 190, 62 + i * 34);
    });
    const warning = hud[HUD.warning];
    g.fillStyle = warning === 3 && Math.sin(time * 14) > 0 ? "#ff4030" : warning >= 2 ? "#ffb545" : "#1f5a3c";
    g.fillRect(14, 196, 228, 40);
    g.fillStyle = "#02100a";
    g.fillText(["CLEAR", "SEARCH", "LOCK", "MISSILE"][warning], 88, 222);
  }
}
