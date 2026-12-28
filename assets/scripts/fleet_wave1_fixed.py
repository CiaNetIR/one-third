"""Wave 1 of the hangar fleet: six dedicated aircraft for AIR DOMINION.

Each aircraft is built from its own planform, so the six silhouettes differ:
F-14 (swing wings, twin tails), F-22 (diamond wings, canted tails, flat
nozzles), Su-57 (wide blended body, spaced engines), B-2 (flying wing),
SR-71 (chines, big nacelles with spikes, inward-canted tails) and the
fictional X-99 Phantom (forward-swept waverider with plasma nozzles).

Coordinates follow generate_models: x to the right, s forward along the
fuselage, z up, in metres. The centre of mass is near s = 0.

Fixed / mobile edition (team copy, drop-in for assets/scripts/fleet.py):
- `wing()` lofts through the caller's `pt`, so the 180-degree `_Turned`
  rotation is applied to the wings too. `Builder.surface` used the unturned
  module-level `pt`, which mirrored the F-14, F-22, Su-57 and SR-71 wings
  nose-to-tail and left the wingtip nav lights away from the tips.
- Mobile tessellation (fuselage n = 16, tubes/nozzles n = 12..16, wings
  n = 8 with 2 spans, light wheels, coarser logo decals).
- Three levels of detail: LOD0, LOD1 and a far LOD2 without landing gear.
"""

import math

import brand

TAU = math.tau


def _materials(kit):
    m = kit.material
    return {
        "grey": m("fleet_grey", (0.36, 0.39, 0.42), 0.25, 0.48),
        "grey_dark": m("fleet_grey_dark", (0.20, 0.22, 0.25), 0.30, 0.50),
        "stealth": m("fleet_stealth", (0.17, 0.18, 0.20), 0.15, 0.62),
        "blue_grey": m("fleet_blue_grey", (0.30, 0.36, 0.42), 0.20, 0.52),
        "black": m("fleet_black", (0.012, 0.012, 0.014), 0.25, 0.42),
        "carbon": m("fleet_carbon", (0.035, 0.038, 0.045), 0.55, 0.30),
        "titanium": m("fleet_titanium", (0.30, 0.29, 0.28), 0.85, 0.38),
        "metal": m("fleet_metal", (0.45, 0.45, 0.46), 0.95, 0.30),
        "dark_metal": m("fleet_dark_metal", (0.10, 0.10, 0.11), 0.90, 0.35),
        "intake": m("fleet_intake", (0.02, 0.02, 0.022), 0.2, 0.8),
        "glass": m("fleet_glass", (0.05, 0.09, 0.12), 0.6, 0.05, alpha=0.55),
        "gold_glass": m("fleet_gold_glass", (0.35, 0.25, 0.08), 0.8, 0.08, alpha=0.7),
        "rubber": m("fleet_rubber", (0.015, 0.015, 0.016), 0.0, 0.9),
        "strut": m("fleet_strut", (0.55, 0.56, 0.58), 0.8, 0.35),
        "red": m("fleet_nav_red", (0.8, 0.02, 0.02), 0.0, 0.3, emission=(1.0, 0.05, 0.03)),
        "green": m("fleet_nav_green", (0.02, 0.8, 0.1), 0.0, 0.3, emission=(0.05, 1.0, 0.1)),
        "plasma": m("fleet_plasma", (0.1, 0.6, 0.9), 0.0, 0.2, emission=(0.15, 0.75, 1.0)),
        "hot": m("fleet_hot", (0.25, 0.12, 0.06), 0.8, 0.4, emission=(1.0, 0.35, 0.08)),
        "white": m("logo_white_fleet", (0.85, 0.87, 0.9), 0.0, 0.4),
        "blue": m("logo_blue_fleet", (0.05, 0.25, 0.75), 0.0, 0.35),
    }


def _ring(x, s, z, w, top, bottom, n=28, sharp=2.0):
    pts = []
    for k in range(n):
        a = TAU * k / n
        c, sn = math.cos(a), math.sin(a)
        px = math.copysign(abs(c) ** (2.0 / sharp), c) * w
        pz = math.copysign(abs(sn) ** (2.0 / sharp), sn) * (top if sn >= 0 else bottom)
        pts.append((x + px, s, z + pz))
    return pts


def fuselage(b, pt, name, stations, mat, n=16, sharp=2.0):
    """stations: (s, x_centre, z_centre, half_width, top, bottom)."""
    rings = [[pt(x, s, z) for x, s, z in _ring(xc, s, zc, w, t, bo, n, sharp)] for s, xc, zc, w, t, bo in stations]
    return b.loft(name, rings, mat, (True, True), 40)


def tube(b, pt, name, x, z, profile, mat, n=14, scale_z=1.0):
    """Round body along s: profile of (s, radius)."""
    rings = []
    for s, r in profile:
        rings.append([pt(x + r * math.cos(TAU * k / n), s, z + r * scale_z * math.sin(TAU * k / n)) for k in range(n)])
    return b.loft(name, rings, mat, (True, True), 40)


def plate(b, pt, name, outline, z, thickness, mat):
    """Flat plate from an outline of (x, s) points."""
    n = len(outline)
    top = [pt(x, s, z + thickness * 0.5) for x, s in outline]
    bot = [pt(x, s, z - thickness * 0.5) for x, s in outline]
    faces = [tuple(range(n)), tuple(range(2 * n - 1, n - 1, -1))]
    for k in range(n):
        j = (k + 1) % n
        faces.append((k, j, n + j, n + k))
    return b.mesh(name, top + bot, faces, mat, 30)


def fin(b, pt, name, x, base_z, stations, thickness, mat, cant=0.0, side=1.0):
    """Vertical surface. stations: (z, s_lead, s_trail). cant in radians outward."""
    rings = []
    for z, lead, trail in stations:
        chord = trail - lead
        ring = []
        for k in range(16):
            f = k / 8 if k < 8 else (16 - k) / 8
            sgn = 1 if k < 8 else -1
            y = 5 * thickness * (0.2969 * math.sqrt(f) - 0.126 * f - 0.3516 * f * f + 0.2843 * f ** 3 - 0.1036 * f ** 4)
            dx = side * (z - base_z) * math.sin(cant) + sgn * y * chord
            ring.append(pt(x + dx, lead + f * chord, base_z + (z - base_z) * math.cos(cant)))
        rings.append(ring)
    return b.loft(name, rings, mat, (True, True), 32)


def wing(b, pt, name, sections, mat, side=1.0, n=8, spans=2):
    """Aerofoil loft through (x, z, s_lead, s_trail, thickness), like
    Builder.surface, but through the caller's `pt` so the 180-degree turn of
    `_Turned` is applied (Builder.surface uses the unturned module-level pt,
    which mirrors the wings nose-to-tail)."""
    sections = [(side * x, z, lead, trail, t) for x, z, lead, trail, t in sections]
    rows = []
    for a, c in zip(sections[:-1], sections[1:]):
        for k in range(spans):
            rows.append([p + (q - p) * k / spans for p, q in zip(a, c)])
    rows.append(list(sections[-1]))
    sx = sections[-1][0] - sections[0][0]
    sz = sections[-1][1] - sections[0][1]
    ln = math.hypot(sx, sz)
    ux, uz = sz / ln, -sx / ln  # perpendicular pointing roughly upward
    if uz < 0:
        ux, uz = -ux, -uz
    rings = []
    for x, z, lead, trail, thick in rows:
        ring = []
        for k in range(2 * n):
            sd = 1 if k < n else -1
            f = k / n if k < n else (2 * n - k) / n
            c = 0.5 - 0.5 * math.cos(math.pi * f)
            y = 5 * thick * (0.2969 * math.sqrt(c) - 0.126 * c - 0.3516 * c * c + 0.2843 * c ** 3 - 0.1036 * c ** 4)
            off = sd * y * (trail - lead)
            ring.append(pt(x + ux * off, lead + c * (trail - lead), z + uz * off))
        rings.append(ring)
    return b.loft(name, rings, mat, (True, True), 32)


def nozzle_round(b, pt, mats, name, x, z, s_front, s_back, radius, glow=None):
    # Convergent-divergent nozzle: throat, then divergence to the exit plane.
    # `s_back` stays the exit plane, so the nozzle anchor does not move.
    tube(b, pt, name, x, z, [(s_front, radius * 1.08), (s_back + 0.3, radius * 1.0), (s_back, radius * 0.94)],
         mats["dark_metal"], 14)
    tube(b, pt, name + "_core", x, z, [(s_back + 0.02, radius * 0.84), (s_back - 0.22, radius * 0.78)],
         glow or mats["intake"], 14)


def light_wheel(b, centre, radius, width, tyre, hub, n=12):
    """Same tyre and rim outline as Builder.wheel, with 12 segments and no bolts."""
    x, y, z = centre
    w = width / 2
    profile = [(-w, 0.55), (-w, 0.95), (-w * 0.6, 1.0), (w * 0.6, 1.0), (w, 0.95), (w, 0.55)]
    rings = [[(x + px, y + radius * pr * math.cos(TAU * k / n), z + radius * pr * math.sin(TAU * k / n)) for k in range(n)]
             for px, pr in profile]
    b.loft("tyre", rings, tyre, (True, True), 32)
    rings = [[(x + sx * w * 1.02, y + radius * 0.56 * math.cos(TAU * k / n), z + radius * 0.56 * math.sin(TAU * k / n))
              for k in range(n)] for sx in (-1, 1)]
    b.loft("hub", rings, hub, (True, True), 32)


def gear(b, pt, mats, nose_s, main_s, track, height, wheel_r=0.36):
    with b.group("gear_nose", pt(0.0, nose_s, -0.4), (1, 0, 0)):
        b.rod("gear_nose_leg", pt(0.0, nose_s, -0.35), pt(0.0, nose_s, -height + wheel_r), 0.07, mats["strut"], 6)
        light_wheel(b, pt(0.0, nose_s, -height + wheel_r), wheel_r * 0.8, 0.18, mats["rubber"], mats["strut"])
    for side, tag in ((1.0, "R"), (-1.0, "L")):
        with b.group("gear_main_" + tag, pt(side * track, main_s, -0.4), (0, 1, 0)):
            b.rod("gear_main_leg", pt(side * track, main_s, -0.35), pt(side * track, main_s, -height + wheel_r), 0.09,
                  mats["strut"], 6)
            light_wheel(b, pt(side * track, main_s, -height + wheel_r), wheel_r, 0.26, mats["rubber"], mats["strut"])


def canopy(b, pt, mats, s_front, s_back, z, width, height, glass=None):
    rings = []
    length = s_front - s_back
    steps = 8
    for k in range(steps + 1):
        f = k / steps
        s = s_back + length * f
        r = math.sin(math.pi * min(1.0, 0.15 + 0.85 * f)) ** 0.6
        rings.append([pt(width * r * math.cos(math.pi * j / 8), s, z + height * r * math.sin(math.pi * j / 8)) for j in range(9)])
    return b.loft("canopy", rings, glass or mats["glass"], (True, True), 40)


def logo_on_fins(b, kit, fins, size, white=True, step=0.6):
    if not fins:
        return
    tree = brand.surface_of(fins)
    ink = mats_ink(kit, white)
    for ob in fins:
        xs = [v.co.x for v in ob.data.vertices]
        ys = [v.co.y for v in ob.data.vertices]
        zs = [v.co.z for v in ob.data.vertices]
        cx = (min(xs) + max(xs)) / 2
        cy = (min(ys) + max(ys)) / 2
        cz = min(zs) + 0.55 * (max(zs) - min(zs))
        side = 1.0 if cx >= 0 else -1.0
        place = brand.onto(tree, (cx + side * 0.3, cy, cz), (0, -side, 0), (0, 0, 1), 1.0)
        brand.decal(b, "logo", brand.moved(brand.MARK, 0, 0, size), place, ink, 0.006, step)


def mats_ink(kit, white):
    blue, white_ink = brand.inks(kit)
    return white_ink if white else blue


def nav_lights(b, pt, mats, tips):
    for x, s, z in tips:
        b.sphere("nav", pt(x, s, z), (0.09, 0.09, 0.09), mats["green"] if x > 0 else mats["red"], 8, 6)


# --------------------------------------------------------------------------
# Aircraft
# --------------------------------------------------------------------------


def build_f14(kit):
    b = kit.Builder("f14_tomcat")
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["grey"]
    fuselage(b, pt, "body", [
        (9.6, 0, 0.0, 0.05, 0.05, 0.05), (8.6, 0, 0.0, 0.32, 0.30, 0.28), (7.0, 0, 0.05, 0.62, 0.55, 0.45),
        (5.4, 0, 0.1, 0.78, 0.72, 0.50), (3.0, 0, 0.1, 0.95, 0.62, 0.50), (0.0, 0, 0.05, 1.05, 0.55, 0.50),
        (-3.0, 0, 0.0, 1.05, 0.55, 0.50), (-6.0, 0, 0.0, 0.95, 0.50, 0.45), (-8.6, 0, 0.0, 0.80, 0.42, 0.40),
    ], skin, sharp=2.4)
    # Flat pancake between the engines.
    plate(b, pt, "pancake", [(-1.2, 2.0), (1.2, 2.0), (1.5, -8.4), (-1.5, -8.4)], 0.0, 0.42, skin)
    canopy(b, pt, mats, 6.6, 3.4, 0.55, 0.55, 0.62)
    for side in (1.0, -1.0):
        # Wide box intakes, separated from the body.
        rings = []
        for s, w, h in ((3.6, 0.55, 0.62), (1.0, 0.62, 0.70), (-4.5, 0.66, 0.72)):
            rings.append([pt(side * 1.55 + x, s, -0.05 + z) for x, _, z in _ring(0, 0, 0, w, h, h, 16, 6.0)])
        b.loft("intake", rings, skin, (False, True), 30)
        lip = [pt(side * 1.55 + x, 3.62, -0.05 + z) for x, _, z in _ring(0, 0, 0, 0.46, 0.52, 0.52, 16, 6.0)]
        b.mesh("intake_mouth", lip, [tuple(range(16))], mats["intake"])
        # Swing wing in the spread position, with glove.
        glove = [(side * 1.0, 0.1, 3.4, -1.2, 0.07), (side * 3.0, 0.1, 2.2, -1.6, 0.06)]
        wing(b, pt, "glove", glove, skin)
        wing(b, pt, "wing", [(side * 2.8, 0.1, 2.0, -1.8, 0.05), (side * 9.6, 0.15, -1.3, -3.6, 0.03)], skin)
        plate(b, pt, "stab", [(side * 1.0, -6.2), (side * 4.6, -8.4), (side * 4.4, -9.6), (side * 1.0, -8.8)], 0.0, 0.12, skin)
        nozzle_round(b, pt, mats, "nozzle", side * 1.05, 0.0, -8.2, -9.7, 0.55)
    fins = []
    for side in (1.0, -1.0):
        fins.append(fin(b, pt, "fin", side * 1.05, 0.4, [(0.4, -5.6, -8.6), (3.3, -7.6, -8.9)], 0.05, skin, cant=0.10, side=side))
    logo_on_fins(b, kit, fins, 1.3)
    nav_lights(b, pt, mats, [(9.6, -1.3, 0.15), (-9.6, -1.3, 0.15)])
    gear(b, pt, mats, 5.6, -1.0, 2.6, 1.9)
    return b


def build_f22(kit):
    b = kit.Builder("f22_raptor")
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["stealth"]
    fuselage(b, pt, "body", [
        (9.5, 0, 0.0, 0.04, 0.04, 0.03), (8.0, 0, 0.0, 0.45, 0.32, 0.22), (6.2, 0, 0.05, 0.85, 0.55, 0.32),
        (4.0, 0, 0.05, 1.35, 0.62, 0.36), (1.0, 0, 0.0, 1.75, 0.55, 0.38), (-2.5, 0, 0.0, 1.85, 0.52, 0.38),
        (-5.5, 0, 0.0, 1.70, 0.45, 0.34), (-7.6, 0, 0.0, 1.45, 0.36, 0.28),
    ], skin, sharp=4.0)
    canopy(b, pt, mats, 6.4, 3.2, 0.5, 0.52, 0.55, mats["gold_glass"])
    for side in (1.0, -1.0):
        # Diamond wing: swept leading edge, forward-swept trailing edge.
        wing(b, pt, "wing", [(side * 1.6, -0.05, 3.6, -4.6, 0.05), (side * 6.8, 0.0, -2.4, -4.9, 0.025)], skin)
        # Caret intake beside the nose.
        rings = []
        for s, w, h in ((4.6, 0.42, 0.40), (2.0, 0.55, 0.45)):
            rings.append([pt(side * 1.25 + x, s, -0.25 + z) for x, _, z in _ring(0, 0, 0, w, h, h, 12, 8.0)])
        b.loft("intake", rings, skin, (False, True), 20)
        # Horizontal tail.
        plate(b, pt, "stab", [(side * 1.3, -5.4), (side * 4.3, -7.6), (side * 4.1, -8.9), (side * 1.2, -7.9)], 0.0, 0.10, skin)
        # 2D rectangular nozzle.
        rings = []
        for s, w, h in ((-6.6, 0.62, 0.42), (-8.3, 0.66, 0.30)):
            rings.append([pt(side * 0.85 + x, s, z) for x, _, z in _ring(0, 0, 0, w, h, h, 12, 10.0)])
        b.loft("nozzle", rings, mats["dark_metal"], (False, False), 20)
        box = [pt(side * 0.85 + x, -8.28, z) for x, _, z in _ring(0, 0, 0, 0.56, 0.22, 0.22, 12, 10.0)]
        b.mesh("nozzle_core", box, [tuple(range(12))], mats["intake"])
    fins = []
    for side in (1.0, -1.0):
        fins.append(fin(b, pt, "fin", side * 1.45, 0.35, [(0.35, -4.3, -7.3), (2.9, -6.5, -7.6)], 0.05, skin, cant=0.48, side=side))
    logo_on_fins(b, kit, fins, 1.1)
    nav_lights(b, pt, mats, [(6.8, -2.4, 0.0), (-6.8, -2.4, 0.0)])
    gear(b, pt, mats, 5.4, -0.8, 1.6, 1.8)
    return b


def build_su57(kit):
    b = kit.Builder("su57_felon")
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["blue_grey"]
    fuselage(b, pt, "body", [
        (10.0, 0, -0.05, 0.04, 0.04, 0.04), (8.4, 0, 0.0, 0.42, 0.30, 0.25), (6.4, 0, 0.05, 0.80, 0.55, 0.35),
        (4.0, 0, 0.05, 1.30, 0.60, 0.36), (1.0, 0, 0.0, 1.55, 0.50, 0.36), (-3.0, 0, 0.0, 1.50, 0.45, 0.36),
        (-6.0, 0, 0.0, 1.20, 0.40, 0.34),
    ], skin, sharp=3.2)
    # Wide blended centre section between the engines.
    plate(b, pt, "blend", [(-2.6, 3.2), (2.6, 3.2), (3.0, -6.8), (0.0, -8.2), (-3.0, -6.8)], -0.05, 0.5, skin)
    canopy(b, pt, mats, 6.8, 3.6, 0.5, 0.55, 0.58)
    for side in (1.0, -1.0):
        wing(b, pt, "wing", [(side * 2.4, -0.05, 2.2, -5.6, 0.05), (side * 7.0, 0.0, -2.6, -6.2, 0.025)], skin)
        # Leading-edge root extension.
        plate(b, pt, "lerx", [(side * 0.8, 5.6), (side * 2.5, 2.4), (side * 2.4, 0.6), (side * 0.9, 1.4)], 0.05, 0.12, skin)
        tube(b, pt, "nacelle", side * 1.35, -0.25, [(3.2, 0.62), (-5.8, 0.70), (-7.4, 0.62)], skin, 20)
        rings = [[pt(side * 1.35 + x, 3.25, -0.25 + z) for x, _, z in _ring(0, 0, 0, 0.52, 0.46, 0.46, 12, 8.0)]]
        b.mesh("intake_mouth", rings[0], [tuple(range(12))], mats["intake"])
        nozzle_round(b, pt, mats, "nozzle", side * 1.35, -0.25, -7.2, -8.3, 0.58)
        plate(b, pt, "stab", [(side * 1.8, -6.0), (side * 4.4, -7.8), (side * 4.2, -9.0), (side * 1.6, -8.4)], 0.0, 0.10, skin)
    fins = []
    for side in (1.0, -1.0):
        fins.append(fin(b, pt, "fin", side * 1.9, 0.3, [(0.3, -4.4, -7.0), (2.3, -6.4, -7.3)], 0.05, skin, cant=0.45, side=side))
    logo_on_fins(b, kit, fins, 0.9)
    nav_lights(b, pt, mats, [(7.0, -2.6, 0.0), (-7.0, -2.6, 0.0)])
    gear(b, pt, mats, 5.8, -0.6, 1.9, 1.9)
    return b


def build_b2(kit):
    b = kit.Builder("b2_spirit")
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["grey_dark"]
    # Flying wing planform, right half then mirrored: sawtooth trailing edge.
    outline = [
        (0.0, 10.4), (6.0, 6.2), (13.0, 1.3), (20.0, -3.6), (26.2, -7.9),
        (24.6, -8.6), (22.0, -6.9), (19.5, -8.2), (16.0, -6.4), (12.5, -7.9),
        (9.0, -6.2), (5.0, -8.6), (2.2, -10.4), (0.0, -9.6),
    ]
    full = outline + [(-x, s) for x, s in reversed(outline[1:-1])]
    plate(b, pt, "wing", full, 0.0, 0.55, skin)
    # Raised centre body.
    fuselage(b, pt, "body", [
        (10.2, 0, 0.1, 0.2, 0.1, 0.1), (7.0, 0, 0.2, 2.4, 0.9, 0.5), (3.0, 0, 0.3, 3.6, 1.35, 0.7),
        (-1.0, 0, 0.3, 3.8, 1.4, 0.75), (-5.0, 0, 0.2, 3.0, 1.0, 0.6), (-9.4, 0, 0.1, 1.2, 0.35, 0.25),
    ], skin, n=36, sharp=3.0)
    canopy(b, pt, mats, 6.6, 4.2, 1.0, 0.9, 0.45)
    for side in (1.0, -1.0):
        # Flush dorsal intakes.
        rings = []
        for s, w, h in ((3.4, 1.1, 0.35), (1.2, 1.2, 0.45)):
            rings.append([pt(side * 4.2 + x, s, 1.05 + z) for x, _, z in _ring(0, 0, 0, w, h, h * 0.4, 14, 6.0)])
        b.loft("intake", rings, skin, (True, True), 30)
        mouth = [pt(side * 4.2 + x, 3.42, 1.1 + z) for x, _, z in _ring(0, 0, 0, 0.95, 0.26, 0.1, 14, 6.0)]
        b.mesh("intake_mouth", mouth, [tuple(range(14))], mats["intake"])
        # Exhaust slots on top of the rear deck.
        plate(b, pt, "exhaust", [(side * 2.2, -5.6), (side * 4.6, -5.6), (side * 4.4, -7.2), (side * 2.4, -7.2)], 0.62, 0.08, mats["dark_metal"])
    # CiaNet emblem on the upper centre body.
    tree = brand.surface_of([p for p in b.parts if p.name == "body"])
    place = brand.onto(tree, (0.0, pt(0, -1.5, 0)[1], 3.0), (1, 0, 0), (0, 1, 0), 3.0)
    brand.decal(b, "logo", brand.moved(brand.MARK, 0, 0, 1.8), place, mats["white"], 0.006, 0.45)
    nav_lights(b, pt, mats, [(26.2, -7.9, 0.0), (-26.2, -7.9, 0.0)])
    gear(b, pt, mats, 6.0, -1.0, 6.2, 2.6, 0.5)
    return b


def build_sr71(kit):
    b = kit.Builder("sr71_blackbird")
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["black"]
    fuselage(b, pt, "body", [
        (16.2, 0, 0.0, 0.03, 0.03, 0.03), (13.0, 0, 0.0, 0.45, 0.32, 0.28), (9.0, 0, 0.0, 0.75, 0.55, 0.42),
        (6.0, 0, 0.0, 0.85, 0.70, 0.48), (2.0, 0, 0.0, 0.85, 0.62, 0.50), (-4.0, 0, 0.0, 0.85, 0.60, 0.50),
        (-10.0, 0, 0.0, 0.80, 0.55, 0.45), (-15.0, 0, 0.0, 0.55, 0.40, 0.35),
    ], skin, sharp=2.2)
    # Chines along the nose and body.
    for side in (1.0, -1.0):
        plate(b, pt, "chine", [(side * 0.3, 15.4), (side * 0.95, 8.0), (side * 1.7, 1.0), (side * 1.7, -3.0), (side * 0.6, -3.0), (side * 0.5, 8.0)], 0.0, 0.10, skin)
    canopy(b, pt, mats, 8.6, 6.4, 0.5, 0.48, 0.42)
    for side in (1.0, -1.0):
        # Delta wing outboard of the nacelle.
        wing(b, pt, "wing", [(side * 3.0, -0.1, -3.0, -12.6, 0.05), (side * 8.4, -0.05, -10.0, -13.2, 0.025)], skin)
        # Big nacelle with spike cone.
        tube(b, pt, "nacelle", side * 3.0, -0.1, [(1.2, 0.95), (-2.0, 1.15), (-9.0, 1.15), (-12.8, 0.95), (-13.8, 0.75)], skin, 24)
        tube(b, pt, "spike", side * 3.0, -0.1, [(4.4, 0.02), (2.6, 0.45), (1.2, 0.78)], mats["dark_metal"], 24)
        nozzle_round(b, pt, mats, "nozzle", side * 3.0, -0.1, -13.6, -14.8, 0.72)
    fins = []
    for side in (1.0, -1.0):
        fins.append(fin(b, pt, "fin", side * 3.0, 0.9, [(0.9, -9.6, -13.2), (3.2, -12.0, -13.6)], 0.05, skin, cant=-0.26, side=side))
    logo_on_fins(b, kit, fins, 1.0)
    nav_lights(b, pt, mats, [(8.4, -10.0, -0.05), (-8.4, -10.0, -0.05)])
    gear(b, pt, mats, 8.0, -3.0, 2.6, 2.1, 0.42)
    return b


def build_x99(kit):
    b = kit.Builder("x99_phantom")
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["carbon"]
    fuselage(b, pt, "body", [
        (11.0, 0, -0.1, 0.02, 0.02, 0.02), (8.5, 0, -0.05, 0.55, 0.22, 0.16), (5.5, 0, 0.0, 1.15, 0.42, 0.26),
        (2.0, 0, 0.0, 1.70, 0.55, 0.30), (-2.0, 0, 0.0, 1.90, 0.55, 0.30), (-6.0, 0, 0.0, 1.80, 0.48, 0.28),
        (-8.6, 0, 0.0, 1.60, 0.40, 0.24),
    ], skin, sharp=5.0)
    canopy(b, pt, mats, 6.2, 3.0, 0.4, 0.55, 0.42, mats["gold_glass"])
    for side in (1.0, -1.0):
        # Forward-swept blended wing with a sharp chine from the nose.
        plate(b, pt, "wing", [
            (side * 1.2, 6.0), (side * 3.2, 1.2), (side * 7.6, -3.2), (side * 7.2, -4.6),
            (side * 4.0, -4.0), (side * 2.2, -7.6), (side * 1.4, -7.8),
        ], -0.05, 0.22, skin)
        # Plasma leading-edge strip.
        plate(b, pt, "edge", [(side * 3.2, 1.2), (side * 7.6, -3.2), (side * 7.45, -3.45), (side * 3.1, 0.95)], 0.08, 0.04, mats["plasma"])
        # Underslung scramjet with glowing plasma nozzle.
        rings = []
        for s, w, h in ((1.5, 0.55, 0.32), (-6.0, 0.70, 0.36), (-8.8, 0.78, 0.30)):
            rings.append([pt(side * 1.05 + x, s, -0.55 + z) for x, _, z in _ring(0, 0, 0, w, h, h, 12, 8.0)])
        b.loft("scramjet", rings, mats["titanium"], (True, False), 20)
        mouth = [pt(side * 1.05 + x, -8.78, -0.55 + z) for x, _, z in _ring(0, 0, 0, 0.66, 0.22, 0.22, 12, 8.0)]
        b.mesh("plasma_nozzle", mouth, [tuple(range(12))], mats["plasma"])
        # Canard.
        plate(b, pt, "canard", [(side * 0.9, 5.4), (side * 2.8, 3.6), (side * 2.6, 2.9), (side * 0.9, 3.6)], 0.05, 0.08, skin)
    fins = []
    for side in (1.0, -1.0):
        fins.append(fin(b, pt, "fin", side * 1.6, 0.35, [(0.35, -5.2, -8.2), (2.6, -7.6, -8.6)], 0.04, skin, cant=0.62, side=side))
    logo_on_fins(b, kit, fins, 1.0)
    nav_lights(b, pt, mats, [(7.6, -3.2, -0.05), (-7.6, -3.2, -0.05)])
    gear(b, pt, mats, 5.6, -1.2, 1.8, 1.7)
    return b


NAMES = {
    "f14_tomcat": build_f14,
    "f22_raptor": build_f22,
    "su57_felon": build_su57,
    "b2_spirit": build_b2,
    "sr71_blackbird": build_sr71,
    "x99_phantom": build_x99,
}


class _Turned:
    """Turns the aircraft by 180 degrees so its nose points like the player jet."""

    def __init__(self, kit):
        self._kit = kit

    def __getattr__(self, name):
        return getattr(self._kit, name)

    def pt(self, x, s, z):
        return self._kit.pt(-x, -s, z)


def models(kit):
    # Three levels like the player jet: full, reduced, and a far silhouette
    # without the landing gear (see reduced() in generate_models).
    return {name: ((lambda build=build: build(_Turned(kit))), False, LODS.get(name, ((0.5, 0.12), (0.12, 0.9))))
            for name, build in NAMES.items()}


# (kept share of triangles, smallest part in metres) for LOD1 and LOD2.
LODS = {
    "f14_tomcat": ((0.5, 0.12), (0.12, 0.9)),
    "f22_raptor": ((0.5, 0.12), (0.12, 0.9)),
    "su57_felon": ((0.5, 0.12), (0.12, 0.9)),
    "b2_spirit": ((0.5, 0.12), (0.12, 0.9)),
    "sr71_blackbird": ((0.5, 0.12), (0.12, 0.9)),
    "x99_phantom": ((0.5, 0.12), (0.12, 0.9)),
}
