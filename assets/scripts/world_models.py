"""Airliner, spaceplane, space station and the landmarks of Tehran.

The builders use the toolkit of `generate_models.py`, which passes itself in as
`kit`. Modelling frame: +Y towards the nose, +X right, +Z up, in metres.
"""

import math

import brand
import numpy as np

TAU = math.tau


# --------------------------------------------------------------------------
# Painted skins, mapped by station and angle around the hull
# --------------------------------------------------------------------------


def skin_images(kit, name, colour, rough, metal, height):
    """Packs painted arrays (first row at the bottom) into material images."""
    gy = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) / 2
    gx = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) / 2
    normal = np.dstack([-gx, -gy, np.ones_like(gx)])
    normal /= np.linalg.norm(normal, axis=2, keepdims=True)
    return (
        kit.to_image(f"{name}_albedo", colour, True),
        kit.to_image(f"{name}_orm", np.dstack([np.ones_like(rough), rough, metal]), False),
        kit.to_image(f"{name}_normal", normal * 0.5 + 0.5, False),
    )


def wrap_uvs(ob, s0, length, centre):
    """UVs by station (u) and angle (v); v is 0 at the keel and 0.5 on top."""
    me = ob.data
    layer = (me.uv_layers.active or me.uv_layers.new(name="UVMap")).data
    for poly in me.polygons:
        angles = []
        for li in poly.loop_indices:
            x, y, z = me.vertices[me.loops[li].vertex_index].co
            angles.append(math.atan2(x, -(z - centre(9.8 - y))) / TAU)
        mean = max(angles, key=abs)
        for li, a in zip(poly.loop_indices, angles):
            y = me.vertices[me.loops[li].vertex_index].co[1]
            if a - mean > 0.5:
                a -= 1
            elif mean - a > 0.5:
                a += 1
            layer[li].uv = ((9.8 - y - s0) / length, a % 1.0 if len(set(angles)) == 1 else a)


def streaks(rng, h, w, along, across):
    """Soft directional noise for dirt, about -1..1."""
    f = np.fft.fft2(rng.normal(size=(h, w)))
    fy, fx = np.fft.fftfreq(h)[:, None] * h, np.fft.fftfreq(w)[None] * w
    out = np.real(np.fft.ifft2(f * np.exp(-((fx / along) ** 2) - (fy / across) ** 2)))
    return out / max(out.std(), 1e-9) / 2


# --------------------------------------------------------------------------
# Airliner
# --------------------------------------------------------------------------

SHIFT = -7.2  # the airliner's centre of mass is 17 m behind its nose
LINER = 37.4
LIVERY = (0.004, 0.070, 0.285)  # a deeper tone of the blue in the emblem


def liner_radius(s):
    nose = math.sqrt(max(1 - (1 - min(s / 5.6, 1)) ** 2.15, 0))
    tail = 1 if s < 25.5 else max(1 - ((s - 25.5) / 11.9) ** 1.75 * 0.90, 0.05)
    return 1.98 * nose * tail


def liner_centre(s):
    droop = -0.52 * (1 - min(s / 5.6, 1)) ** 2
    rise = 1.02 * max((s - 25.5) / 11.9, 0) ** 1.75
    return droop + rise


def paint_liner(kit):
    w, h = 4096, 1408
    ppm, rng = w / LINER, np.random.default_rng(21)
    s = (np.arange(w) + 0.5) / ppm
    v = (np.arange(h) + 0.5) / h
    up = -np.cos(v * TAU)  # -1 at the keel, 1 on top
    colour = np.ones((h, w, 3)) * np.array((0.86, 0.87, 0.88))
    belly = up[:, None] < -0.62
    colour = np.where(belly[..., None], np.array((0.50, 0.53, 0.56)), colour)
    # Blue sweep that climbs from the belly to the tail, edged in light blue.
    edge = -0.66 + 0.04 * s + 1.75 * np.clip((s - 24.5) / 10, 0, 1) ** 1.4
    sweep = np.clip((edge[None] - up[:, None]) * 60, 0, 1)[..., None] * (s > 5.0)[None, :, None]
    colour = colour + (np.array(LIVERY) - colour) * sweep
    line = np.exp(-(((edge[None] - up[:, None]) / 0.022) ** 2))[..., None] * (s > 5.0)[None, :, None]
    colour = colour + (np.array((0.10, 0.42, 0.78)) - colour) * line
    height, rough, metal = np.zeros((h, w)), np.full((h, w), 0.24), np.zeros((h, w))
    # Frames, lap joints and rivets.
    for k in np.arange(2.0, LINER, 1.07):
        c = int(k * ppm)
        height[:, c : c + 2] -= 1.1
        colour[:, c : c + 2] *= 0.86
    rows = [int(h * q) for q in (0.07, 0.16, 0.315, 0.43, 0.57, 0.685, 0.84, 0.93)]
    for r in rows:
        height[r : r + 2] -= 1.1
        colour[r : r + 2] *= 0.88
        height[r + 7 : r + 9, ::9] += 0.8
    # Cabin windows, doors and the flight deck on both sides.
    glass = np.array((0.015, 0.02, 0.028))

    def pane(s0, v0, half_s, half_v, lip=True):
        cols, rs = np.arange(w) / ppm - s0, (np.arange(h) / h - v0)
        d = (np.abs(cols[None]) / half_s) ** 4 + (np.abs(rs[:, None]) / half_v) ** 4
        if lip:
            ring = (d > 1) & (d < 2.4)
            colour[ring] = (0.62, 0.64, 0.66)
            height[ring] += 1.0
        colour[d <= 1], rough[d <= 1], height[d <= 1] = glass, 0.05, -1.5

    row = 0.5 - 0.5 * 0.455
    for side in (row, 1 - row):
        for k in range(48):
            at = 6.6 + 0.533 * k
            if not any(abs(at - gap) < 0.55 for gap in (5.4, 16.3, 17.4, 30.9)):
                pane(at, side, 0.125, 0.0135)
        for at, wide, tall in ((5.35, 0.42, 0.078), (16.3, 0.30, 0.046), (17.4, 0.30, 0.046), (31.0, 0.40, 0.074)):
            c0, c1 = int((at - wide) * ppm), int((at + wide) * ppm)
            centre = side + (0.012 if side < 0.5 else -0.012)
            r0, r1 = int((centre - tall) * h), int((centre + tall) * h)
            for band in (slice(r0, r0 + 3), slice(r1 - 3, r1)):
                height[band, c0:c1] -= 1.5
                colour[band, c0:c1] *= 0.55
            for band in (slice(c0, c0 + 3), slice(c1 - 3, c1)):
                height[r0:r1, band] -= 1.5
                colour[r0:r1, band] *= 0.55
    dirt = streaks(rng, h, w, 14, 160)
    colour *= (1 + 0.025 * dirt - 0.10 * np.clip(-up[:, None] - 0.3, 0, 1) * np.clip(dirt + 0.6, 0, 1.4))[..., None]
    rough += 0.05 * np.clip(dirt, -1, 1.5)
    return skin_images(kit, "liner", colour, np.clip(rough, 0.04, 1), metal, height)


def panel_images(kit, name, base, size, pitch, seed, rough=0.42, metal=0.0, spread=0.03):
    """Tiling metal skin with panel seams and rivets; one tile spans 12 m."""
    rng = np.random.default_rng(seed)
    colour = np.ones((size, size, 3)) * np.array(base)
    height, gloss = np.zeros((size, size)), np.full((size, size), rough)
    step = size // pitch
    for i in range(pitch):
        for j in range(pitch):
            block = (slice(i * step, (i + 1) * step), slice(j * step, (j + 1) * step))
            colour[block] *= 1 + spread * rng.normal()
            gloss[block] += 0.04 * rng.normal()
    for k in range(pitch):
        for cut in ((slice(None), slice(k * step, k * step + 2)), (slice(k * step, k * step + 2), slice(None))):
            height[cut] -= 1.4
            colour[cut] *= 0.62
        height[k * step + 8 : k * step + 10, ::12] += 0.9
        height[::12, k * step + 8 : k * step + 10] += 0.9
    dirt = streaks(rng, size, size, 9, 60)
    colour *= (1 + 0.04 * dirt)[..., None]
    return skin_images(kit, name, colour, np.clip(gloss + 0.05 * dirt, 0.05, 1), np.full((size, size), metal), height)


LINER_WING = [
    (1.55, -1.18, 11.3 + SHIFT, 18.5 + SHIFT, 0.15),
    (6.0, -0.72, 13.75 + SHIFT, 18.75 + SHIFT, 0.125),
    (11.5, -0.18, 16.7 + SHIFT, 20.05 + SHIFT, 0.112),
    (16.2, 0.28, 19.2 + SHIFT, 21.15 + SHIFT, 0.105),
]
LINER_STAB = [(0.35, 0.95, 31.4 + SHIFT, 35.1 + SHIFT, 0.10), (6.2, 1.50, 34.6 + SHIFT, 36.2 + SHIFT, 0.09)]


def build_airliner(kit):
    """Single-aisle twin jet, 37 m long."""
    b, pt = kit.Builder("airliner"), kit.pt
    livery = kit.material("livery", (0.9, 0.9, 0.9), 0, 0.3, images=paint_liner(kit))
    wing = kit.material("tile_wing", (0.6, 0.62, 0.64), 0.2, 0.4, images=panel_images(kit, "wing", (0.52, 0.55, 0.58), 1024, 6, 5, 0.36, 0.25))
    teal = kit.material("tile_teal", LIVERY, 0, 0.3, images=panel_images(kit, "teal", LIVERY, 1024, 6, 6, 0.28))
    white = kit.material("cowl", (0.86, 0.87, 0.88), 0, 0.24)
    chrome = kit.material("chrome", (0.72, 0.73, 0.75), 1.0, 0.14)
    dark = kit.material("dark", (0.02, 0.022, 0.025), 0.1, 0.7)
    fan = kit.material("metal", (0.20, 0.21, 0.23), 0.9, 0.34)
    exhaust = kit.material("petal_plain", (0.34, 0.30, 0.27), 1.0, 0.36)
    tyre = kit.material("tyre", (0.016, 0.016, 0.017), 0, 0.86)
    strut = kit.material("strut", (0.72, 0.73, 0.73), 0, 0.38)
    lamps = {n: kit.material(n, c, 0, 0.1, emission=e) for n, c, e in (
        ("nav_red", (0.6, 0.02, 0.02), (1.0, 0.03, 0.02)), ("nav_green", (0.02, 0.5, 0.1), (0.02, 1.0, 0.2)), ("lamp", (0.9, 0.92, 0.95), (1.0, 0.95, 0.85)))}

    n, rings = 72, []
    for s in np.concatenate([5.6 * np.linspace(0.0, 1, 34) ** 1.9, np.linspace(6.2, 25.5, 30), np.linspace(26.0, LINER, 34)]):
        r, z = max(liner_radius(s), 0.03), liner_centre(s)
        rings.append([pt(r * math.cos(TAU * k / n), s + SHIFT, z + r * math.sin(TAU * k / n)) for k in range(n)])
    hull = b.loft("hull", rings, livery, angle=50)
    wrap_uvs(hull, SHIFT, LINER, lambda s: liner_centre(s - SHIFT))
    # Belly fairing around the wing box.
    fair = []
    for t in np.linspace(0, 1, 22):
        q = math.sin(math.pi * min(max(t, 0.02), 0.98)) ** 0.45
        fair.append([pt(2.12 * q * math.cos(TAU * k / 40), 10.0 + 11.2 * t + SHIFT, -1.22 + 1.02 * q * math.sin(TAU * k / 40)) for k in range(40)])
    b.loft("fairing", fair, wing, angle=50)

    kit.flapped(b, "wing", LINER_WING, 2.4, 10.6, 0.76, wing, "flap", 7)
    kit.flapped(b, "stab", LINER_STAB, 0.8, 5.9, 0.70, wing, "elevator", 6)
    for side, lamp in ((1, "nav_green"), (-1, "nav_red")):
        tip = [(side * x, z, a + SHIFT, c + SHIFT, 0.09) for x, z, a, c in (
            (16.2, 0.28, 19.2, 21.15), (16.62, 0.42, 19.6, 21.3), (16.86, 0.85, 20.05, 21.5), (17.12, 2.55, 21.3, 22.1))]
        b.surface("winglet", tip, teal, spans=6)
        b.sphere("nav", pt(side * 16.45, 19.42 + SHIFT, 0.36), (0.07, 0.20, 0.06), lamps[lamp], 14, 8)
        b.sphere("landing", pt(side * 2.1, 11.72 + SHIFT, -1.12), (0.16, 0.10, 0.10), lamps["lamp"], 14, 8)
        for x, s0 in ((3.9, 16.6), (7.6, 17.2), (10.4, 18.0)):
            q = kit.interpolate(LINER_WING, x)
            pod = [[pt(side * x + 0.13 * k * math.cos(TAU * j / 14), s0 + SHIFT + 3.0 * t, q[1] - 0.26 + 0.17 * k * math.sin(TAU * j / 14))
                    for j in range(14)] for t, k in ((0, 0.1), (0.12, 0.7), (0.4, 1), (0.7, 0.9), (0.93, 0.4), (1, 0.08))]
            b.loft("track", pod, wing)
        # High-bypass engine with a real fan, core and pylon.
        x, z, s0 = side * 5.75, -2.02, 10.6 + SHIFT
        cowl = [(s0 + 0.10, 0.93), (s0 + 0.0, 0.98), (s0 + 0.03, 1.04), (s0 + 0.25, 1.12), (s0 + 0.9, 1.19), (s0 + 1.8, 1.19), (s0 + 2.7, 1.10), (s0 + 3.35, 0.97)]
        b.lathe("lip", cowl[:4], (x, z), chrome, 56)
        b.lathe("cowl", cowl[3:], (x, z), white, 56)
        b.lathe("band", [(s0 + 2.05, 1.188), (s0 + 2.07, 1.20), (s0 + 2.45, 1.158), (s0 + 2.47, 1.14)], (x, z), teal, 56)
        b.lathe("duct", [(s0 + 0.10, 0.93), (s0 + 0.45, 0.90), (s0 + 1.0, 0.91), (s0 + 1.02, 0.2)], (x, z), dark, 48)
        b.lathe("bypass", [(s0 + 3.35, 0.97), (s0 + 3.34, 0.94), (s0 + 2.4, 0.95), (s0 + 2.38, 0.4)], (x, z), dark, 48)
        b.lathe("core", [(s0 + 2.4, 0.66), (s0 + 3.4, 0.62), (s0 + 4.15, 0.45), (s0 + 4.16, 0.41), (s0 + 3.8, 0.40)], (x, z), exhaust, 40)
        b.lathe("plug", [(s0 + 3.7, 0.30), (s0 + 4.2, 0.24), (s0 + 4.75, 0.02)], (x, z), exhaust, 28, (True, True))
        b.lathe("spinner", [(s0 + 0.42, 0.01), (s0 + 0.5, 0.10), (s0 + 0.66, 0.20), (s0 + 0.86, 0.27)], (x, z), white, 28, (True, False))
        verts, faces = [], []
        for k in range(24):
            base = len(verts)
            for r, turn, sweep in ((0.24, 0.0, 0.30), (0.55, 0.10, 0.20), (0.90, 0.17, 0.09)):
                for e in (-1, 0, 1):
                    a = TAU * k / 24 + turn + e * 0.105 * (1.2 - 0.35 * r)
                    verts.append(pt(x + r * math.cos(a), s0 + 0.80 + e * sweep * 0.5, z + r * math.sin(a)))
            for i in range(2):
                for j in range(2):
                    q = base + i * 3 + j
                    faces.append((q, q + 1, q + 4, q + 3))
        b.mesh("fan", verts, faces, fan, 60)
        pylon = [(z + 1.0, s0 + 0.9, s0 + 4.6, 0.32), (-0.88, s0 + 2.4, s0 + 6.6, 0.26)]
        rings = [[pt(x + 0.5 * wide * math.sin(TAU * k / 20) * (1 if k else 1), a + (c - a) * (0.5 - 0.5 * math.cos(TAU * k / 20)), zz) for k in range(20)] for zz, a, c, wide in pylon]
        b.loft("pylon", rings, white)

    # Fin with its rudder; stations run upwards along z.
    fin = [(0.0, 1.55, 28.6 + SHIFT, 35.0 + SHIFT, 0.10), (0.0, 7.75, 33.6 + SHIFT, 36.5 + SHIFT, 0.09)]
    b.surface("fin", fin, teal, spans=8, chord=(0.0, 0.70))
    foot = [pt(0, fin[0][2] + 0.70 * (fin[0][3] - fin[0][2]), fin[0][1]), pt(0, fin[1][2] + 0.70 * (fin[1][3] - fin[1][2]), fin[1][1])]
    with b.group("rudder", foot[0], np.array(foot[1]) - np.array(foot[0])):
        b.surface("rudder", fin, teal, spans=8, chord=(0.706, 1.0))
    b.surface("dorsal", [(0.0, 1.55, 25.6 + SHIFT, 30.0 + SHIFT, 0.05), (0.0, 2.75, 29.3 + SHIFT, 30.2 + SHIFT, 0.05)], teal, spans=3)
    b.sphere("beacon", pt(0, 15.0 + SHIFT, 2.02), (0.09, 0.14, 0.08), lamps["nav_red"], 14, 8)
    b.lathe("apu", [(37.25 + SHIFT, 0.17), (37.62 + SHIFT, 0.15), (37.60 + SHIFT, 0.12), (37.3 + SHIFT, 0.11)], (0, liner_centre(37.3)), exhaust, 24)
    for s, z in ((8.5, 1.98), (20.5, 1.98), (12.4, -2.1)):
        b.box("antenna", pt(0, s + SHIFT, z + (0.14 if z > 0 else -0.10)), (0.03, 0.34, 0.30), white, bevel=0.008)

    # Landing gear; struts fold about their upper ends.
    def leg(name, x, s, pivot_z, ground, radius, pair, axis):
        with b.group(name, pt(x, s, pivot_z), axis):
            b.rod("cylinder", pt(x, s, pivot_z), pt(x, s, ground + radius + 0.75), 0.15, strut, 20)
            b.rod("piston", pt(x, s, ground + radius + 0.8), pt(x, s, ground + radius), 0.09, chrome, 18)
            b.rod("axle", pt(x - pair, s, ground + radius), pt(x + pair, s, ground + radius), 0.07, chrome, 14)
            b.rod("brace", pt(x, s - 0.95, pivot_z - 0.1), pt(x, s, ground + radius + 0.95), 0.06, strut, 12)
            b.rod("link", pt(x, s + 0.18, ground + radius + 0.75), pt(x, s + 0.34, ground + radius + 0.42), 0.035, strut, 10)
            b.rod("link", pt(x, s + 0.34, ground + radius + 0.42), pt(x, s + 0.1, ground + radius + 0.05), 0.035, strut, 10)
            # The door of the wheel well is bolted to the strut.
            for q in (-1, 1) if x == 0 else (math.copysign(1, x),):
                b.box("door", pt(x + q * (0.30 if x == 0 else 0.26), s, pivot_z - 0.55), (0.03, 0.8 if x == 0 else 1.0, 0.75 if x == 0 else 1.05), white, bevel=0.01)
            for q in (-1, 1):
                b.wheel(pt(x + q * pair, s, ground + radius), radius, 0.36 if radius > 0.5 else 0.22, tyre, strut)
    leg("gear_nose", 0.0, 5.5 + SHIFT, -1.55, -3.55, 0.38, 0.23, (1, 0, 0))
    leg("gear_main_R", 3.8, 18.2 + SHIFT, -1.25, -3.55, 0.57, 0.46, (0, 1, 0))
    leg("gear_main_L", -3.8, 18.2 + SHIFT, -1.25, -3.55, 0.57, 0.46, (0, -1, 0))
    # Flight deck: six panes in a dark frame that follow the nose.
    glass = kit.material("window", (0.010, 0.014, 0.020), 0.3, 0.05)
    frame = kit.material("frame", (0.035, 0.038, 0.042), 0.4, 0.45)

    def on_nose(s, a, lift):
        r = liner_radius(s) + lift
        return pt(r * math.sin(a), s + SHIFT, liner_centre(s) + r * math.cos(a))

    panes = (
        ((1.50, 0.035), (1.66, 0.76), (2.52, 0.60), (2.42, 0.035)),
        ((1.72, 0.83), (2.24, 1.22), (3.02, 0.98), (2.58, 0.66)),
        ((2.34, 1.27), (3.12, 1.32), (3.56, 1.08), (3.10, 1.03)),
    )
    for corners in panes:
        quad = np.array(corners)
        mid = quad.mean(axis=0)
        for side in (-1, 1):
            for grow, mat, lift in ((1.10, frame, 0.004), (0.94, glass, 0.012)):
                edge = mid + (quad - mid) * grow
                verts = []
                for i in range(9):
                    for j in range(9):
                        low = edge[0] + (edge[1] - edge[0]) * j / 8
                        high = edge[3] + (edge[2] - edge[3]) * j / 8
                        s, a = low + (high - low) * i / 8
                        verts.append(on_nose(s, side * a, lift))
                faces = [(i * 9 + j, i * 9 + j + 1, i * 9 + j + 10, i * 9 + j + 9) for i in range(8) for j in range(8)]
                sheet = b.mesh("windscreen", verts, faces, mat, 60)
                if sheet.data.polygons[30].normal.z < 0:
                    sheet.data.flip_normals()
        if corners is panes[0]:
            for side in (-1, 1):
                b.rod("wiper", on_nose(1.52, side * 0.10, 0.03), on_nose(2.05, side * 0.42, 0.03), 0.012, frame, 8)

    # The emblem of CiaNet: titles on the hull, a flag by the door, the logo
    # on the fin, the engines and the winglets.
    inks = brand.inks(kit)
    skin = brand.surface_of([hull])
    fins = brand.surface_of([p for p in b.parts if p.name.startswith(("fin", "rudder"))])
    cowls = brand.surface_of([p for p in b.parts if p.name.startswith("cowl")])
    tips = brand.surface_of([p for p in b.parts if p.name.startswith("winglet")])
    for side in (-1, 1):
        ahead = (0, side, 0)
        a = math.radians(36)
        up = (-side * math.sin(a), 0, math.cos(a))
        brand.title(b, inks, brand.onto(skin, pt(side * 1.98 * math.cos(a), 10.4 + SHIFT, 1.98 * math.sin(a)), ahead, up, 2.0), 1.42, lift=0.008, step=0.12)
        brand.banner(b, inks, brand.onto(skin, pt(side * 1.9, 4.2 + SHIFT, -0.42), ahead, (0, 0, 1), 2.0), 0.36, step=0.08)
        blue, white_ink = inks
        tail = brand.onto(fins, pt(0, 33.15 + SHIFT, 4.25), ahead, (0, 0, 1), 2.0)
        brand.decal(b, "logo", brand.moved(brand.MARK, 0, 0, 2.5), tail, white_ink, 0.008, 0.25)
        for engine in (-1, 1):
            cowling = brand.onto(cowls, pt(engine * 5.75, 12.0 + SHIFT, -1.95), ahead, (0, 0, 1), 1.5)
            brand.title(b, inks, cowling, 0.52, lift=0.006, step=0.1)
            tip = brand.onto(tips, pt(engine * 17.0, 21.35 + SHIFT, 1.55), ahead, (0, 0, 1), 0.6)
            brand.decal(b, "logo", brand.moved(brand.MARK, 0, 0, 0.55), tip, white_ink, 0.006, 0.2)
    return b


# --------------------------------------------------------------------------
# Spaceplane
# --------------------------------------------------------------------------

SHIP = 15.2
SHIP_SHIFT = 9.8 - 8.6


def ship_shape(s):
    """Half width, top and bottom of the hull at a station."""
    t = s / SHIP
    nose = max(1 - (1 - min(s / 5.2, 1)) ** 2.1, 0) ** 0.62
    width = nose * (1.05 + 1.05 * min(max((t - 0.12) / 0.55, 0), 1) ** 1.2)
    top = nose * (1.30 + 0.32 * min(max((t - 0.12) / 0.22, 0), 1)) * (1 - 0.16 * max(t - 0.7, 0) / 0.3)
    return width, top, -0.92 * nose ** 1.15


def paint_ship(kit):
    w, h = 4096, 2048
    ppm, rng = w / SHIP, np.random.default_rng(33)
    s, v = (np.arange(w) + 0.5) / ppm, (np.arange(h) + 0.5) / h
    up = -np.cos(v * TAU)
    colour = np.ones((h, w, 3)) * np.array((0.80, 0.81, 0.82))
    height, rough, metal = np.zeros((h, w)), np.full((h, w), 0.46), np.zeros((h, w))
    # Black heat-shield tiles below and around the nose, with a stepped edge.
    step, tile = 40, np.array((0.030, 0.031, 0.035))
    rows, cols = np.arange(h) // step, np.arange(w) // step
    shade = 1 + 0.32 * rng.normal(size=(h // step + 1, w // step + 1))
    edge = -0.10 + 0.95 * np.clip(1 - s / 2.6, 0, 1) - 0.12 * np.clip((s - 8) / 7, 0, 1)
    centre_up = -np.cos((rows * step + step / 2) / h * TAU)
    dark = centre_up[:, None] < edge[(cols * step).clip(0, w - 1)][None]
    colour = np.where(dark[..., None], tile * shade[rows][:, cols][..., None], colour)
    rough = np.where(dark, 0.55 + 0.08 * shade[rows][:, cols], rough)
    for cut in ((slice(None), slice(0, None, step)), (slice(0, None, step), slice(None))):
        height[cut] -= np.where(dark[cut], 3.0, 0.9)
        colour[cut] *= np.where(dark[cut], 0.45, 0.93)[..., None]
    # Payload-bay doors, hinge lines and radiator panels on the back.
    inside = lambda a, c0, c1: (a >= c0) & (a <= c1)
    for s0 in np.linspace(5.4, 11.6, 6):
        c = int(s0 * ppm)
        band = inside(v, 0.33, 0.67)
        height[band, c : c + 4] -= 2.4
        colour[band, c : c + 4] *= 0.5
    for q in (0.33, 0.498, 0.67):
        r = int(q * h)
        cut = (slice(r, r + 5), slice(int(5.4 * ppm), int(11.6 * ppm)))
        height[cut] -= 2.4
        colour[cut] *= 0.45
    stripe = np.exp(-(((up - 0.16) / 0.03) ** 2))[:, None] * inside(s, 3.4, 14.6)[None]
    colour += (np.array(LIVERY) - colour) * (stripe * ~dark)[..., None]
    gold = np.exp(-(((up - 0.235) / 0.010) ** 2))[:, None] * inside(s, 3.4, 14.6)[None]
    colour += (np.array((0.10, 0.42, 0.78)) - colour) * (gold * ~dark)[..., None]
    dirt = streaks(rng, h, w, 10, 220)
    colour *= (1 + 0.035 * dirt)[..., None]
    return skin_images(kit, "ship", colour, np.clip(rough + 0.05 * dirt, 0.05, 1), metal, height)


SHIP_WING = [
    (1.55, -0.62, 5.6 + SHIP_SHIFT, 14.6 + SHIP_SHIFT, 0.075),
    (3.2, -0.52, 9.0 + SHIP_SHIFT, 14.7 + SHIP_SHIFT, 0.075),
    (6.4, -0.10, 12.3 + SHIP_SHIFT, 15.0 + SHIP_SHIFT, 0.07),
]


def build_spacecraft(kit):
    """Reusable spaceplane with two vacuum-rated engines, 15 m long."""
    b, pt = kit.Builder("spacecraft"), kit.pt
    skin = kit.material("hull", (0.8, 0.8, 0.8), 0, 0.45, images=paint_ship(kit))
    white = kit.material("tile_white", (0.8, 0.81, 0.82), 0, 0.45, images=panel_images(kit, "white", (0.78, 0.79, 0.80), 1024, 10, 8, 0.46))
    black = kit.material("tile_black", (0.03, 0.03, 0.035), 0, 0.6, images=panel_images(kit, "black", (0.034, 0.035, 0.040), 1024, 28, 9, 0.58, 0.0, 0.22))
    glass = kit.material("window", (0.008, 0.011, 0.016), 0.4, 0.04)
    frame = kit.material("frame", (0.05, 0.055, 0.06), 0.3, 0.5)
    bell = kit.material("metal", (0.32, 0.28, 0.25), 1.0, 0.32)
    hot = kit.material("hot", (0.05, 0.035, 0.03), 0.6, 0.6)
    gold = kit.material("foil", (0.80, 0.52, 0.16), 1.0, 0.30)
    strut = kit.material("strut", (0.72, 0.73, 0.73), 0, 0.38)
    chrome = kit.material("chrome", (0.62, 0.63, 0.64), 1.0, 0.12)
    tyre = kit.material("tyre", (0.016, 0.016, 0.017), 0, 0.86)
    red = kit.material("nav_red", (0.6, 0.02, 0.02), 0, 0.1, emission=(1.0, 0.03, 0.02))
    green = kit.material("nav_green", (0.02, 0.5, 0.1), 0, 0.1, emission=(0.02, 1.0, 0.2))

    n, rings = 88, []
    for s in np.concatenate([5.2 * np.linspace(0.02, 1, 44) ** 1.9, np.linspace(5.4, SHIP, 60)]):
        wide, top, low = ship_shape(s)
        ring = []
        for k in range(n):
            a = TAU * k / n
            c, d = math.cos(a), math.sin(a)
            p = 2.35 if d > 0 else 3.4  # rounded back, flat belly
            q = (abs(c) ** p + abs(d) ** p) ** (-1 / p)
            ring.append(pt(wide * q * c, s + SHIP_SHIFT, (top if d > 0 else -low) * q * d))
        rings.append(ring)
    hull = b.loft("hull", rings, skin, angle=50)
    wrap_uvs(hull, SHIP_SHIFT, SHIP, lambda s: 0.0)
    # Flight-deck windows follow the curve of the nose.
    for k, (a0, a1) in enumerate(((0.06, 0.36), (0.42, 0.72), (0.78, 1.02))):
        for side in (-1, 1):
            for grow, mat, lift in ((1.0, frame, 0.012), (0.86, glass, 0.024)):
                verts = []
                mid = (a0 + a1) / 2
                for i in range(7):
                    for j in range(7):
                        a = mid + (a0 + (a1 - a0) * j / 6 - mid) * grow
                        s = 2.62 + 0.16 * k + (1.0 - 0.13 * k) * (0.5 + (i / 6 - 0.5) * grow)
                        wide, top, _ = ship_shape(s)
                        c, d = math.sin(a), math.cos(a)
                        q = (abs(c) ** 2.35 + abs(d) ** 2.35) ** (-1 / 2.35)
                        verts.append(pt(side * (wide * q * c + lift * c), s + SHIP_SHIFT, top * q * d + lift * d))
                faces = [(i * 7 + j, i * 7 + j + 1, i * 7 + j + 8, i * 7 + j + 7) for i in range(6) for j in range(6)]
                pane = b.mesh("window", verts, faces if side > 0 else [f[::-1] for f in faces], mat, 60)
                if pane.data.polygons[18].normal.z < 0:
                    pane.data.flip_normals()

    kit.flapped(b, "wing", SHIP_WING, 2.0, 5.9, 0.86, black, "flap", 7)
    for side, lamp in ((1, green), (-1, red)):
        fin = [(side * x, z, a + SHIP_SHIFT, c + SHIP_SHIFT, 0.075) for x, z, a, c in (
            (6.35, -0.10, 12.3, 15.0), (6.75, 0.10, 12.75, 15.1), (7.05, 0.65, 13.2, 15.3), (7.55, 2.45, 14.5, 15.9))]
        b.surface("winglet", fin, white, spans=6)
        b.sphere("nav", pt(side * 6.72, 12.72 + SHIP_SHIFT, 0.06), (0.05, 0.16, 0.05), lamp, 14, 8)
        # Manoeuvring pods with thruster blocks.
        pod = [[pt(side * 1.18 + 0.52 * k * math.cos(TAU * j / 28), 10.9 + 4.4 * t + SHIP_SHIFT, 1.02 + 0.44 * k * math.sin(TAU * j / 28)) for j in range(28)]
               for t, k in ((0, 0.05), (0.06, 0.42), (0.2, 0.78), (0.45, 1), (0.85, 1), (1, 0.88))]
        b.loft("pod", pod, white, angle=45)
        for q in range(4):
            c = pt(side * 1.62, 14.2 + 0.24 * q + SHIP_SHIFT, 1.18)
            b.rod("thruster", c, (c[0] + side * 0.10, c[1], c[2] + 0.03), 0.055, bell, 14, 1.35)
        for q in range(3):
            c = pt(side * 0.55, 1.45 + 0.22 * q + SHIP_SHIFT, 0.70 + 0.075 * q)
            b.rod("thruster", c, (c[0] + side * 0.05, c[1], c[2] + 0.05), 0.045, bell, 12, 1.25)
        x, s0, z = side * 0.95, SHIP + SHIP_SHIFT, 0.12
        b.lathe("shield", [(s0 - 0.12, 0.74), (s0 + 0.10, 0.70), (s0 + 0.16, 0.42)], (x, z), gold, 40)
        profile = [(s0 + 0.0, 0.20), (s0 + 0.22, 0.24), (s0 + 0.55, 0.45), (s0 + 0.95, 0.60), (s0 + 1.35, 0.68), (s0 + 1.37, 0.665)]
        b.lathe("bell", profile, (x, z), bell, 56)
        b.lathe("throat", [(s0 + 1.37, 0.665), (s0 + 0.95, 0.575), (s0 + 0.55, 0.42), (s0 + 0.2, 0.16), (s0 + 0.18, 0.01)], (x, z), hot, 56, (False, True))
        for q in range(9):
            t = q / 8
            r = float(np.interp(s0 + 0.25 + 1.05 * t, [p[0] for p in profile[:5]], [p[1] for p in profile[:5]]))
            b.lathe("band", [(s0 + 0.24 + 1.05 * t, r + 0.004), (s0 + 0.255 + 1.05 * t, r + 0.022), (s0 + 0.275 + 1.05 * t, r + 0.010)], (x, z), bell, 48)
        for q in range(6):
            a = TAU * q / 6 + 0.3
            p = pt(x + 0.55 * math.cos(a), s0 + 0.02, z + 0.55 * math.sin(a))
            b.rod("pipe", p, pt(x + 0.36 * math.cos(a + 0.5), s0 + 0.46, z + 0.36 * math.sin(a + 0.5)), 0.028, bell, 10)
    fin = [(0.0, 1.05, 11.4 + SHIP_SHIFT, 15.0 + SHIP_SHIFT, 0.085), (0.0, 3.95, 13.9 + SHIP_SHIFT, 15.7 + SHIP_SHIFT, 0.08)]
    b.surface("fin", fin, white, spans=7, chord=(0.0, 0.68))
    foot = [np.array(pt(0, q[2] + 0.68 * (q[3] - q[2]), q[1])) for q in fin]
    with b.group("rudder", foot[0], foot[1] - foot[0]):
        b.surface("rudder", fin, white, spans=7, chord=(0.686, 1.0))
    b.box("bodyflap", pt(0, SHIP + 0.45 + SHIP_SHIFT, -0.72), (2.9, 0.95, 0.12), black, bevel=0.03)
    # Docking ring behind the flight deck.
    top = ship_shape(4.55)[1]
    for r, z, mat in ((0.52, top + 0.02, frame), (0.44, top + 0.11, chrome), (0.33, top + 0.07, black)):
        ring = [[(r * k * math.cos(TAU * j / 36), 9.8 - 4.55 - SHIP_SHIFT + r * k * math.sin(TAU * j / 36), zz) for j in range(36)] for k, zz in ((1, z - 0.1), (1, z), (0.86, z + 0.02))]
        b.loft("port", ring, mat, (True, True), 40)

    def leg(name, x, s, pivot_z, radius, axis):
        ground = -2.9
        with b.group(name, pt(x, s, pivot_z), axis):
            b.rod("cylinder", pt(x, s, pivot_z), pt(x, s, ground + radius + 0.55), 0.10, strut, 18)
            b.rod("piston", pt(x, s, ground + radius + 0.6), pt(x, s, ground + radius), 0.06, chrome, 16)
            b.rod("brace", pt(x, s - 0.7, pivot_z), pt(x, s, ground + radius + 0.7), 0.045, strut, 12)
            b.wheel(pt(x, s, ground + radius), radius, 0.26, tyre, strut)
    leg("gear_nose", 0.0, 3.3 + SHIP_SHIFT, -0.75, 0.30, (1, 0, 0))
    leg("gear_main_R", 2.3, 9.7 + SHIP_SHIFT, -0.70, 0.40, (1, 0, 0))
    leg("gear_main_L", -2.3, 9.7 + SHIP_SHIFT, -0.70, 0.40, (1, 0, 0))

    # A black surround joins the windows into one visor.
    for side in (-1, 1):
        verts = []
        for i in range(15):
            for j in range(15):
                a = 0.012 + 1.13 * j / 14
                s = 2.50 + 0.30 * (j / 14) + (1.42 - 0.30 * (j / 14)) * i / 14
                wide, top, _ = ship_shape(s)
                c, d = math.sin(a), math.cos(a)
                q = (abs(c) ** 2.35 + abs(d) ** 2.35) ** (-1 / 2.35)
                verts.append(pt(side * (wide * q * c + 0.006 * c), s + SHIP_SHIFT, top * q * d + 0.006 * d))
        faces = [(i * 15 + j, i * 15 + j + 1, i * 15 + j + 16, i * 15 + j + 15) for i in range(14) for j in range(14)]
        visor = b.mesh("visor", verts, faces, frame, 60)
        if visor.data.polygons[90].normal.z < 0:
            visor.data.flip_normals()

    # The emblem of CiaNet on the flanks, the fin, the bay doors and the wings.
    inks = brand.inks(kit)
    skin = brand.surface_of([hull])
    tail = brand.surface_of([p for p in b.parts if p.name.startswith(("fin", "rudder"))])
    wings = brand.surface_of([p for p in b.parts if p.name.startswith("wing_") or p.name.startswith("wing")])
    for side in (-1, 1):
        ahead = (0, side, 0)
        a = math.radians(24)
        up = (-side * math.sin(a), 0, math.cos(a))
        brand.title(b, inks, brand.onto(skin, pt(side * 1.75, 7.7 + SHIP_SHIFT, 0.78), ahead, up, 2.5), 0.86, lift=0.006, step=0.1)
        brand.banner(b, inks, brand.onto(tail, pt(0, 14.05 + SHIP_SHIFT, 2.1), ahead, (0, 0, 1), 1.5), 0.40, step=0.1)
        brand.title(b, inks, brand.onto(wings, pt(side * 3.7, 12.6 + SHIP_SHIFT, -0.4), (1, 0, 0), (0, 1, 0), 1.0), 0.55, True, 0.006, 0.1)
    return b


# --------------------------------------------------------------------------
# Space station
# --------------------------------------------------------------------------


def solar_images(kit):
    size = 1024
    rng = np.random.default_rng(4)
    colour = np.ones((size, size, 3)) * np.array((0.012, 0.030, 0.105))
    height, rough = np.zeros((size, size)), np.full((size, size), 0.16)
    cells = 32
    step = size // cells
    shade = 1 + 0.25 * rng.normal(size=(cells, cells))
    colour *= np.repeat(np.repeat(shade, step, 0), step, 1)[..., None]
    for k in range(cells):
        colour[k * step : k * step + 2] = colour[:, k * step : k * step + 2] = (0.42, 0.40, 0.34)
        colour[k * step + step // 2] = (0.20, 0.22, 0.26)
        height[k * step : k * step + 2] -= 1.0
        height[:, k * step : k * step + 2] -= 1.0
    return skin_images(kit, "solar", colour, rough, np.full((size, size), 0.35), height)


def build_space_station(kit):
    """Orbital station about 96 m across; the docking port faces the nose side."""
    b = kit.Builder("space_station")
    hull = kit.material("tile_module", (0.7, 0.71, 0.72), 0.3, 0.45, images=panel_images(kit, "module", (0.66, 0.67, 0.69), 1024, 12, 14, 0.44, 0.30, 0.07))
    blanket = kit.material("tile_blanket", (0.8, 0.8, 0.8), 0, 0.7, images=panel_images(kit, "blanket", (0.74, 0.74, 0.72), 512, 8, 15, 0.7, 0.0, 0.05))
    solar = kit.material("tile_solar", (0.02, 0.04, 0.12), 0.3, 0.2, images=solar_images(kit))
    radiator = kit.material("radiator", (0.82, 0.83, 0.84), 0, 0.35)
    gold = kit.material("foil", (0.80, 0.52, 0.16), 1.0, 0.30)
    steel = kit.material("truss", (0.55, 0.56, 0.58), 0.7, 0.38)
    dark = kit.material("dark", (0.02, 0.022, 0.025), 0.1, 0.7)
    glass = kit.material("window", (0.02, 0.035, 0.05), 0.4, 0.04, emission=(0.10, 0.075, 0.04))
    lamps = {n: kit.material(n, c, 0, 0.2, emission=c) for n, c in (("lamp_white", (1.0, 0.95, 0.85)), ("nav_red", (1.0, 0.04, 0.02)), ("nav_green", (0.03, 1.0, 0.2)))}
    V = lambda *p: np.array(p, float)

    def module(name, p, axis, length, radius, material, ribs=7):
        """Pressurised cylinder with end cones, handrails and hoops."""
        axis, p = V(*axis), V(*p)
        side = np.cross(axis, (0, 0, 1) if abs(axis[2]) < 0.9 else (1, 0, 0))
        up = np.cross(side, axis)
        ring = lambda t, r, n=44: [tuple(p + axis * t + r * (side * math.cos(TAU * k / n) + up * math.sin(TAU * k / n))) for k in range(n)]
        h = length / 2
        b.loft(name, [ring(-h, radius * 0.55), ring(-h + 0.5, radius * 0.62), ring(-h + 0.95, radius), ring(h - 0.95, radius), ring(h - 0.5, radius * 0.62), ring(h, radius * 0.55)], material)
        for t in np.linspace(-h + 1.05, h - 1.05, ribs):
            b.loft("hoop", [ring(t - 0.07, radius), ring(t - 0.05, radius + 0.07), ring(t + 0.05, radius + 0.07), ring(t + 0.07, radius)], steel, (False, False))
        for a in (0.6, 2.2, 3.8, 5.4):
            d = side * math.cos(a) + up * math.sin(a)
            b.rod("rail", p + axis * (-h + 1.2) + d * (radius + 0.16), p + axis * (h - 1.2) + d * (radius + 0.16), 0.03, gold, 8)
            for t in np.linspace(-h + 1.4, h - 1.4, 5):
                b.rod("post", p + axis * t + d * radius, p + axis * t + d * (radius + 0.16), 0.025, steel, 6)
        for t, a in ((-0.22, 0.2), (0.18, 3.0), (0.3, 4.6)):
            d = side * math.cos(a) + up * math.sin(a)
            c = p + axis * t * length + d * (radius - 0.02)
            b.rod("frame", c, c + d * 0.10, 0.38, steel, 24)
            b.rod("pane", c, c + d * 0.12, 0.28, glass, 24)
        for sign in (-1, 1):
            c = p + axis * sign * h
            b.rod("collar", c - axis * sign * 0.1, c + axis * sign * 0.32, radius * 0.60, dark, 32)

    # Core along the flight direction, with nodes and laboratories.
    for k, (y, length, r, mat) in enumerate(((13.5, 8.6, 2.15, blanket), (3.6, 10.2, 2.25, hull), (-7.4, 10.8, 2.25, hull), (-18.6, 10.8, 2.1, blanket))):
        module(f"core{k}", (0, y, 0), (0, 1, 0), length, r, mat)
    module("lab_r", (8.6, 9.4, 0), (1, 0, 0), 11.0, 2.2, hull)
    module("lab_l", (-9.6, 9.4, 0), (1, 0, 0), 13.0, 2.2, blanket)
    module("node", (0, -13.2, -5.0), (0, 0, 1), 6.2, 1.9, hull, 4)
    module("lock", (0, 1.0, 5.6), (0, 0, 1), 5.4, 1.7, blanket, 4)
    # Cupola with seven windows below the forward laboratory.
    ring = lambda r, z, n=6: [(r * math.cos(TAU * k / n), 13.5 + r * math.sin(TAU * k / n), z) for k in range(n)]
    b.loft("cupola", [ring(1.5, -2.0), ring(1.5, -2.7), ring(0.95, -3.5)], steel, angle=10)
    for k in range(6):
        a = TAU * (k + 0.5) / 6
        c = V(1.13 * math.cos(a), 13.5 + 1.13 * math.sin(a), -3.08)
        d = V(math.cos(a) * 0.8, math.sin(a) * 0.8, -0.6)
        b.rod("pane", c, c + d * 0.05, 0.44, glass, 20)
    b.rod("pane", (0, 13.5, -3.45), (0, 13.5, -3.56), 0.75, glass, 24)
    # Docking port with guide petals and a target.
    for r, y0, y1, mat in ((1.35, 17.8, 18.8, steel), (1.05, 18.8, 19.25, dark)):
        b.rod("port", (0, y0, 0), (0, y1, 0), r, mat, 40)
    for k in range(3):
        a = TAU * k / 3 + 0.5
        b.box("petal", (0.95 * math.cos(a), 19.35, 0.95 * math.sin(a)), (0.5, 0.45, 0.10), gold, (0, -a + math.pi / 2, 0), 0.03)
    for k in range(4):
        a = TAU * k / 4 + 0.78
        b.sphere("beacon", (1.9 * math.cos(a), 17.7, 1.9 * math.sin(a)), (0.16, 0.16, 0.16), lamps["nav_green" if k % 2 else "lamp_white"], 14, 8)

    # Lattice girder across the station.
    z0, half = 9.4, 44.0
    b.rod("mast", (0, 1.0, 8.2), (0, 1.0, z0), 1.0, steel, 24)
    corners = [(1.0 + sy * 1.15, z0 + 1.2 + sz * 1.15) for sy, sz in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    for y, z in corners:
        b.rod("chord", (-half, y, z), (half, y, z), 0.11, steel, 10)
    bays = 44
    for k in range(bays + 1):
        x = -half + 2 * half * k / bays
        for i in range(4):
            (y0, za), (y1, zb) = corners[i], corners[(i + 1) % 4]
            b.rod("batten", (x, y0, za), (x, y1, zb), 0.06, steel, 6)
            if k < bays:
                x1 = x + 2 * half / bays
                b.rod("diagonal", (x, y0, za) if k % 2 else (x, y1, zb), (x1, y1, zb) if k % 2 else (x1, y0, za), 0.045, steel, 6)
    for k in range(12):
        x = -30 + 60 * k / 11
        if abs(x) > 3:
            b.box("unit", (x, 1.0, z0 + 1.2), (1.6, 1.5, 1.5), gold if k % 3 == 0 else blanket, bevel=0.06)
    # Eight solar wings on rotary joints.
    for sx in (-1, 1):
        for x in (21.0, 39.5):
            c = (sx * x, 1.0, z0 + 1.2)
            b.rod("joint", (c[0] - 0.9, c[1], c[2]), (c[0] + 0.9, c[1], c[2]), 1.75, steel, 32)
            for sy in (-1, 1):
                b.rod("boom", (c[0], c[1], c[2]), (c[0], c[1] + sy * 36.0, c[2]), 0.13, gold, 10)
                for lane in (-1, 1):
                    y = c[1] + sy * 20.0
                    b.box("array", (c[0] + lane * 2.65, y, c[2]), (4.7, 31.0, 0.06), solar)
                    b.box("edge", (c[0] + lane * 2.65, y - sy * 15.6, c[2]), (4.9, 0.28, 0.24), steel, bevel=0.03)
                    b.box("edge", (c[0] + lane * 2.65, y + sy * 15.6, c[2]), (4.9, 0.28, 0.24), steel, bevel=0.03)
                    for f in range(1, 8):
                        b.box("fold", (c[0] + lane * 2.65, y - 15.5 + 31.0 * f / 8, c[2]), (4.7, 0.05, 0.11), steel)
    # Radiators, folded like a concertina.
    for sx in (-1, 1):
        for k in range(7):
            b.box("radiator", (sx * 11.5, 4.2 + 2.0 * k, z0 - 0.3 + (0.25 if k % 2 else -0.25)), (6.6, 1.95, 0.09), radiator, (0.24 if k % 2 else -0.24, 0, 0), 0.02)
        b.rod("spine", (sx * 11.5, 2.0, z0), (sx * 11.5, 17.5, z0), 0.12, steel, 10)
        b.sphere("nav", (sx * 44.3, 1.0, z0 + 1.2), (0.3, 0.3, 0.3), lamps["nav_green" if sx > 0 else "nav_red"], 16, 10)
    # Dish antennas and a robot arm.
    for x, y, z, r in ((3.2, 1.0, 13.8, 1.5), (-13.8, 9.4, 4.4, 1.0)):
        dish = [[(x + q * math.cos(TAU * k / 32), y + q * math.sin(TAU * k / 32), z + 0.42 * (q / r) ** 2 * r + e) for k in range(32)]
                for q, e in ((0.05, 0), (r * 0.5, 0), (r, 0), (r, 0.05), (r * 0.5, 0.05), (0.05, 0.05))]
        b.loft("dish", dish, radiator, angle=30)
        b.rod("feed", (x, y, z), (x, y, z + r * 0.75), 0.04, steel, 8)
        b.rod("pole", (x, y, z), (x, y, z - 2.0), 0.09, steel, 10)
    arm = [V(4.0, -1.0, z0), V(9.5, -7.0, z0 + 4.0), V(6.0, -16.0, z0 + 1.0), V(4.4, -18.5, z0 - 2.6)]
    for p, q in zip(arm[:-1], arm[1:]):
        b.rod("arm", p, q, 0.19, blanket, 16)
        b.sphere("elbow", tuple(q), (0.32, 0.32, 0.32), steel, 16, 10)
    return b


# --------------------------------------------------------------------------
# Landmarks of Tehran
# --------------------------------------------------------------------------


def build_milad_tower(kit):
    """Milad Tower: octagonal shaft, twelve-storey head and mast, 435 m."""
    b = kit.Builder("milad_tower")
    concrete = kit.material("tile_concrete", (0.55, 0.54, 0.51), 0, 0.85, images=kit.tiled_images("milad", 1024, (0.52, 0.51, 0.48), 0.05, 0.5, 17, 4))
    white = kit.material("cladding", (0.74, 0.74, 0.72), 0.1, 0.42)
    glass = kit.material("tower_glass", (0.03, 0.06, 0.08), 0.75, 0.07)
    amber = kit.material("lamp_amber", (0.9, 0.55, 0.2), 0, 0.3, emission=(0.55, 0.32, 0.10))
    steel = kit.material("roof", (0.32, 0.34, 0.36), 0.6, 0.45)
    red = kit.material("paint_red", (0.55, 0.05, 0.03), 0, 0.5)
    lamp = kit.material("lamp_red", (1.0, 0.05, 0.03), 0, 0.3, emission=(1.0, 0.05, 0.03))
    ground = kit.material("tile_plaza", (0.45, 0.43, 0.40), 0, 0.85, images=kit.tiled_images("plaza", 512, (0.45, 0.43, 0.39), 0.04, 0.4, 18, 8))

    def ring(r, z, n=8, turn=0.0):
        return [(r * math.cos(TAU * (k + 0.5) / n + turn), r * math.sin(TAU * (k + 0.5) / n + turn), z) for k in range(n)]

    b.loft("plaza", [ring(88, -14, 64), ring(88, 0.3, 64), ring(84, 0.6, 64)], ground)
    b.loft("lobby", [ring(33, 0.5, 48), ring(33, 9, 48), ring(31, 10.2, 48), ring(20, 12.5, 48)], glass)
    for z in (3.4, 6.4, 9.4):
        b.loft("floor", [ring(33.0, z - 0.35, 48), ring(33.8, z - 0.3, 48), ring(33.8, z + 0.3, 48), ring(33.0, z + 0.35, 48)], white, (False, False))
    # Shaft: a slender octagon with a flared foot and four deep fins.
    shaft = [(16.5, 0), (14.6, 14), (13.4, 32), (12.3, 70), (11.2, 130), (10.4, 200), (10.0, 254)]
    b.loft("shaft", [ring(r, z) for r, z in shaft], concrete, angle=20)
    for k in range(4):
        a = TAU * k / 4
        c, s = math.cos(a), math.sin(a)
        rows = []
        for r, z in shaft:
            r0, r1, w = r * 0.8, r * 1.24 + max(0, 34 - z) * 0.11, 1.15
            rows.append([(c * q - s * e, s * q + c * e, z) for q, e in ((r0, -w), (r1, -w), (r1, w), (r0, w))])
        b.loft("fin", rows, concrete, angle=20)
        for z in range(24, 250, 9):
            r = float(np.interp(z, [q[1] for q in shaft], [q[0] for q in shaft]))
            d = a + TAU / 8
            b.box("slot", (r * 0.935 * math.cos(d), r * 0.935 * math.sin(d), z), (0.5, 2.2, 3.4), glass, (0, 0, d))
    # Head: a basket that widens floor by floor, a crown and the roof.
    head = [(10.4, 248), (15.0, 254), (21.5, 262), (26.8, 270), (29.6, 277), (30.2, 284), (29.3, 291), (26.6, 297), (21.0, 302), (13.5, 306)]
    b.loft("basket", [ring(r * 0.965, z, 64) for r, z in head], glass, angle=30)
    prof = lambda z: float(np.interp(z, [q[1] for q in head], [q[0] for q in head]))
    for k in range(13):
        z = 250 + 4.1 * k
        r = prof(z)
        b.loft("slab", [ring(r * 0.95, z - 0.55, 64), ring(r + 0.45, z - 0.5, 64), ring(r + 0.45, z + 0.5, 64), ring(r * 0.95, z + 0.55, 64)], white, (False, False))
        if k in (5, 6, 7, 9):
            b.loft("glow", [ring(r + 0.05, z + 0.6, 64), ring(r + 0.08, z + 1.1, 64)], amber, (False, False))
    for k in range(32):
        a = TAU * k / 32
        pts = [(prof(z) + 0.35, z) for z in np.linspace(252, 303, 14)]
        for (r0, z0), (r1, z1) in zip(pts[:-1], pts[1:]):
            b.rod("rib", (r0 * math.cos(a), r0 * math.sin(a), z0), (r1 * math.cos(a), r1 * math.sin(a), z1), 0.26, white, 6)
    b.loft("crown", [ring(13.5, 305.5, 32), ring(9.2, 309, 32), ring(8.4, 315, 32), ring(5.0, 317, 32)], concrete, angle=25)
    b.loft("collar", [ring(5.2, 316, 8), ring(4.4, 330, 8), ring(3.2, 332, 8)], steel, angle=20)
    # Lattice mast with red and white bands.
    z, w, band = 331.0, 2.9, 0
    while z < 421:
        z1, w1 = min(z + 7.5, 421.0), w * 0.90
        mat = red if band % 2 == 0 else white
        for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
            b.rod("leg", (sx * w, sy * w, z), (sx * w1, sy * w1, z1), 0.30, mat, 8)
        for (ax, ay), (bx, by) in (((-1, -1), (1, -1)), ((1, -1), (1, 1)), ((1, 1), (-1, 1)), ((-1, 1), (-1, -1))):
            b.rod("brace", (ax * w, ay * w, z), (bx * w1, by * w1, z1), 0.15, mat, 6)
            b.rod("brace", (bx * w, by * w, z), (ax * w1, ay * w1, z1), 0.15, mat, 6)
            b.rod("ring", (ax * w, ay * w, z), (bx * w, by * w, z), 0.17, mat, 6)
        b.rod("core", (0, 0, z), (0, 0, z1), w * 0.36, mat, 12)
        z, w, band = z1, w1, band + 1
    b.rod("spike", (0, 0, 420), (0, 0, 435), 0.5, white, 10, 0.3)
    for z in (331, 376, 421):
        for a in (0.8, 2.4, 3.9, 5.5):
            b.sphere("beacon", (3.4 * math.cos(a), 3.4 * math.sin(a), z), (0.55, 0.55, 0.55), lamp, 12, 8)
    return b


def build_azadi_tower(kit):
    """Azadi Tower: four sweeping legs under a tall neck, clad in marble."""
    b = kit.Builder("azadi_tower")
    marble = kit.material("tile_marble", (0.74, 0.72, 0.67), 0, 0.45, images=kit.tiled_images("marble", 1024, (0.72, 0.70, 0.65), 0.05, 0.35, 23, 16))
    inlay = kit.material("inlay", (0.02, 0.30, 0.38), 0.1, 0.35)
    dark = kit.material("shade", (0.30, 0.29, 0.27), 0, 0.8)
    ground = kit.material("tile_plaza", (0.5, 0.48, 0.44), 0, 0.85, images=kit.tiled_images("plaza", 512, (0.50, 0.47, 0.42), 0.04, 0.4, 24, 8))
    grass = kit.material("lawn", (0.075, 0.13, 0.03), 0, 0.95)
    H = 45.0
    half_x = lambda z: 10.4 + 21.6 * max(1 - z / 27.0, 0) ** 2.35 + 0.9 * max((z - 30) / 15, 0) ** 2
    half_y = lambda z: 7.6 + 13.6 * max(1 - z / 25.0, 0) ** 2.1 + 0.6 * max((z - 30) / 15, 0) ** 2
    # Openings: a wide vault through the long axis and lower ones at the sides.
    front = lambda z: 10.6 * max(1 - (z / 23.5) ** 2.1, 0) ** 0.62
    side = lambda z: 7.8 * max(1 - (z / 15.5) ** 2.0, 0) ** 0.6
    levels = np.concatenate([np.linspace(0, 23.5, 48), np.linspace(24.2, H, 30)])
    columns = 18

    def sheet(name, point, material, flip):
        """Grid of points[level][column], oriented outwards by `flip`."""
        verts = [point(z, k / columns) for z in levels for k in range(columns + 1)]
        m, faces = columns + 1, []
        for i in range(len(levels) - 1):
            for k in range(columns):
                q = (i * m + k, i * m + k + 1, (i + 1) * m + k + 1, (i + 1) * m + k)
                faces.append(q[::-1] if flip else q)
        ob = b.mesh(name, verts, faces, material, 30)
        return ob

    ripple = lambda t: 0.22 * abs(math.sin(math.pi * 5 * t)) ** 0.6
    for sx in (-1, 1):
        for sy in (-1, 1):
            # Faces towards the front, towards the side, and the reveals of the vaults.
            def facade(z, t, sx=sx, sy=sy):
                x0, x1 = front(z), half_x(z)
                return (sx * (x0 + (x1 - x0) * t), sy * (half_y(z) + ripple(t) * min(z / 6, 1)), z)

            def flank(z, t, sx=sx, sy=sy):
                y0, y1 = side(z), half_y(z)
                return (sx * (half_x(z) + ripple(t) * min(z / 6, 1)), sy * (y0 + (y1 - y0) * t), z)

            def vault(z, t, sx=sx, sy=sy):
                y0 = 0.0 if z > 15.5 else side(z) * 0.0
                return (sx * front(z), sy * (y0 + (half_y(z) - y0) * t), z)

            sheet("facade", facade, marble, sx * sy > 0)
            sheet("flank", flank, marble, sx * sy < 0)
            low = lambda f: (lambda z, t: f(min(z, 23.5), t))
            sheet("vault", low(vault), dark, sx * sy > 0)
            # Turquoise ribs fan out from the crown of the arch.
            for k in range(1, 6):
                path = []
                for z in np.linspace(1.5, 43.5, 26):
                    x0, x1 = front(z), half_x(z)
                    path.append((sx * (x0 + (x1 - x0) * k / 6), sy * (half_y(z) + 0.24), z))
                for p, q in zip(path[:-1], path[1:]):
                    b.rod("rib", p, q, 0.13, inlay if k % 2 else marble, 6)
    # Archivolt around the front openings.
    for sy in (-1, 1):
        path = [(-front(z), sy * (half_y(z) + 0.15), z) for z in np.linspace(0, 23.45, 26)]
        path += [(-x, y, z) for x, y, z in path[::-1][1:]]
        for p, q in zip(path[:-1], path[1:]):
            b.rod("arch", p, q, 0.34, marble, 8)
        for k in range(9):
            z = 26.5 + 1.75 * k
            b.box("lattice", (0, sy * (half_y(z) + 0.05), z), (5.2 - 0.3 * abs(k - 4), 0.5, 0.95), inlay if k % 2 else dark, bevel=0.05)
    b.box("roof", (0, 0, H + 0.1), (2 * half_x(H) + 0.7, 2 * half_y(H) + 0.7, 0.8), marble, bevel=0.15)
    for x in np.linspace(-half_x(H) + 1.2, half_x(H) - 1.2, 9):
        for sy in (-1, 1):
            b.box("merlon", (x, sy * (half_y(H) - 0.2), H + 1.2), (1.1, 0.8, 1.6), marble, bevel=0.08)
    ring = lambda r, z, n=72: [(r * 1.25 * math.cos(TAU * k / n), r * math.sin(TAU * k / n), z) for k in range(n)]
    b.loft("lawn", [ring(150, -9), ring(150, 0.12), ring(148, 0.25)], grass)
    b.loft("plaza", [ring(62, 0.2), ring(62, 0.42), ring(61, 0.5)], ground)
    for k in range(12):
        a = TAU * k / 12
        p = np.array((62 * 1.25 * math.cos(a), 62 * math.sin(a), 0.33))
        b.rod("path", p, p + np.array((86 * 1.25 * math.cos(a), 86 * math.sin(a), 0)), 1.6, ground, 6)
    return b


def models(kit):
    """Entries for the model table: builder, painted atlas, reduced levels."""
    entry = lambda build, *lods: (lambda: build(kit), False, lods)
    return {
        "airliner": entry(build_airliner, (0.22, 0.25), (0.03, 1.2)),
        "spacecraft": entry(build_spacecraft, (0.22, 0.15), (0.03, 0.9)),
        "space_station": entry(build_space_station, (0.30, 0.8), (0.10, 3.0)),
        "milad_tower": entry(build_milad_tower, (0.35, 2.0), (0.10, 7.0)),
        "azadi_tower": entry(build_azadi_tower, (0.35, 0.8), (0.12, 3.0)),
    }
