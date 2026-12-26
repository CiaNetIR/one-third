// Graphics presets and automatic resolution scaling.

export const PRESETS = {
  low: { label: "Low", ratio: 1, bloom: false, samples: 0, shadows: 0, clouds: 260, particles: 500, terrain: 0, sky: 1024 },
  medium: { label: "Medium", ratio: 1.25, bloom: true, samples: 0, shadows: 1024, clouds: 520, particles: 900, terrain: 1, sky: 2048 },
  high: { label: "High", ratio: 1.5, bloom: true, samples: 4, shadows: 2048, clouds: 950, particles: 1400, terrain: 2, sky: 2048 },
  ultra: { label: "Ultra", ratio: 2, bloom: true, samples: 4, shadows: 4096, clouds: 1500, particles: 2000, terrain: 2, sky: 4096 },
};

/** Picks a preset from the device: software renderers and phones start low. */
export function detectPreset(gl, touch) {
  const info = gl.getExtension("WEBGL_debug_renderer_info");
  const name = info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : "";
  if (/swiftshader|llvmpipe|software|basic render/i.test(name)) return "low";
  const cores = navigator.hardwareConcurrency ?? 4, memory = navigator.deviceMemory ?? 4;
  if (touch) return cores >= 6 && memory >= 4 ? "medium" : "low";
  if (/intel|mali|adreno/i.test(name) && !/arc/i.test(name)) return "medium";
  return cores >= 6 ? "high" : "medium";
}

/** Lowers the render resolution when frames are slow and restores it later. */
export class ResolutionScaler {
  constructor() {
    this.scale = 1;
    this.reset();
  }

  reset() {
    this.sum = 0;
    this.count = 0;
  }

  /** Returns true when the scale changed. */
  frame(dt) {
    if (dt > 0.5) return false; // a stall, not a slow frame
    this.sum += dt;
    if (++this.count < 45) return false;
    const average = this.sum / this.count;
    this.reset();
    const before = this.scale;
    if (average > 1 / 42) this.scale = Math.max(0.55, this.scale * 0.88);
    else if (average < 1 / 57) this.scale = Math.min(1, this.scale * 1.05);
    return Math.abs(this.scale - before) > 0.01;
  }
}
