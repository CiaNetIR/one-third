"""Wave 3 of the hangar fleet: the remaining eighteen dedicated aircraft for AIR DOMINION.

F-5 Tiger II, F-4 Phantom II, B-1B Lancer, B-52 Stratofortress, B-21 Raider,
MiG-31 Foxhound, Su-27 Flanker, Su-30 Flanker-C, Su-33 Flanker-D,
Saab JAS 39 Gripen, Mirage 2000, Panavia Tornado, Chengdu J-10C,
Shenyang J-35, Mitsubishi F-2, North American X-15, NASA X-43A and
Boeing X-51A Waverider. Every aircraft is built from its own planform,
intakes, tails and nozzles, so the eighteen silhouettes differ.

The module is a drop-in companion of assets/scripts/fleet.py: same `kit`
(the generate_models module), same `models(kit)` interface, same frame.

Coordinates follow fleet.py: x to the right, s forward along the fuselage,
z up, in metres, centre of mass near s = 0. `_Turned` turns the aircraft by
180 degrees so its nose points like the player jet; after export (Y up) the
game frame is therefore

    game_x = -x_design,  game_y = z_design,  game_z = -(CG + s),  CG = 9.8

so the nose points along -Z and the design's right side ends up at -X, as in
the Wave 1 models. `Look` tables store the right nozzle / pylon as positive
|x| because the renderer mirrors them with `side * x`.

Mobile budget: fuselage rings use n = 16, tubes and nozzles n = 12..14,
wings n = 8 with 2..3 spans, and the landing gear uses light wheels instead
of the detailed 48-segment wheel of the player jet.
"""

import math

import brand
import fleet

TAU = math.tau
CG = 9.8

_materials = fleet._materials
_ring = fleet._ring
fuselage = fleet.fuselage
plate = fleet.plate
fin = fleet.fin
nav_lights = fleet.nav_lights
_Turned = fleet._Turned


def game(x, s, z):
    """Design coordinates -> game / exported glTF frame (see module doc)."""
    return (-x, z, -(CG + s))


# --------------------------------------------------------------------------
# Light helpers
# --------------------------------------------------------------------------


def tube(b, pt, name, x, z, profile, mat, n=14, scale_z=1.0):
    rings = []
    for s, r in profile:
        rings.append([pt(x + r * math.cos(TAU * k / n), s, z + r * scale_z * math.sin(TAU * k / n)) for k in range(n)])
    return b.loft(name, rings, mat, (True, True), 40)


def wing(b, pt, name, sections, mat, side=1.0, n=8, spans=2):
    """Aerofoil loft through (x, z, s_lead, s_trail, thickness), like
    fleet.wing / Builder.surface, but through the caller's `pt` so the
    180-degree turn of `_Turned` is applied (Builder.surface uses the
    unturned module-level pt, which mirrors Wave 1 wings nose-to-tail)."""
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


def duct(b, pt, name, cx, cz, stations, mat, n=12, sharp=6.0, sz=1.0, cap=(False, True)):
    """Intake duct / box body along s. stations: (s, half_width, half_height)."""
    rings = []
    for s, w, h in stations:
        rings.append([pt(cx + x, s, cz + sz * z) for x, _, z in _ring(0, 0, 0, w, h, h, n, sharp)])
    return b.loft(name, rings, mat, cap, 30)


def mouth(b, pt, cx, cz, s, w, h, mat, n=12, sharp=6.0):
    lip = [pt(cx + x, s, cz + z) for x, _, z in _ring(0, 0, 0, w, h, h, n, sharp)]
    return b.mesh("intake_mouth", lip, [tuple(range(n))], mat)


def nozzle_round(b, pt, mats, name, x, z, s_front, s_back, radius, glow=None, n=14, serrated=False):
    """Convergent nozzle; `s_back` is the exit plane (aft end)."""
    if serrated:
        rings = []
        for s, r in ((s_front, radius * 1.10), (s_back + 0.35, radius * 1.02), (s_back, radius * 0.97)):
            ring = []
            for k in range(20):
                rr = r * (1.0 if (k // 1) % 2 == 0 or s != s_back else 0.90)
                a = TAU * k / 20
                ring.append(pt(x + rr * math.cos(a), s, z + rr * math.sin(a)))
            rings.append(ring)
        b.loft(name, rings, mats["dark_metal"], (True, False), 20)
    else:
        tube(b, pt, name, x, z, [(s_front, radius * 1.08), (s_back + 0.3, radius * 1.0), (s_back, radius * 0.94)],
             mats["dark_metal"], n)
    tube(b, pt, name + "_core", x, z, [(s_back + 0.02, radius * 0.84), (s_back - 0.22, radius * 0.78)],
         glow or mats["intake"], n)


def light_wheel(b, centre, radius, width, tyre, hub, n=12):
    x, y, z = centre
    w = width / 2
    profile = [(-w, 0.55), (-w, 0.95), (-w * 0.6, 1.0), (w * 0.6, 1.0), (w, 0.95), (w, 0.55)]
    rings = [[(x + px, y + radius * pr * math.cos(TAU * k / n), z + radius * pr * math.sin(TAU * k / n)) for k in range(n)]
             for px, pr in profile]
    b.loft("tyre", rings, tyre, (True, True), 32)
    rings = [[(x + sx * w * 1.02, y + radius * 0.56 * math.cos(TAU * k / n), z + radius * 0.56 * math.sin(TAU * k / n))
              for k in range(n)] for sx in (-1, 1)]
    b.loft("hub", rings, hub, (True, True), 32)


def gear(b, pt, mats, nose_s, main_s, track, height, wheel_r=0.36, nose_track=0.0):
    with b.group("gear_nose", pt(nose_track, nose_s, -0.4), (1, 0, 0)):
        b.rod("gear_nose_leg", pt(nose_track, nose_s, -0.35), pt(nose_track, nose_s, -height + wheel_r), 0.07, mats["strut"], 6)
        light_wheel(b, pt(nose_track, nose_s, -height + wheel_r), wheel_r * 0.8, 0.18, mats["rubber"], mats["strut"])
    for side, tag in ((1.0, "R"), (-1.0, "L")):
        with b.group("gear_main_" + tag, pt(side * track, main_s, -0.4), (0, 1, 0)):
            b.rod("gear_main_leg", pt(side * track, main_s, -0.35), pt(side * track, main_s, -height + wheel_r), 0.09,
                  mats["strut"], 6)
            light_wheel(b, pt(side * track, main_s, -height + wheel_r), wheel_r, 0.26, mats["rubber"], mats["strut"])


def canopy(b, pt, mats, s_front, s_back, z, width, height, glass=None, steps=8):
    rings = []
    length = s_front - s_back
    for k in range(steps + 1):
        f = k / steps
        s = s_back + length * f
        r = math.sin(math.pi * min(1.0, 0.15 + 0.85 * f)) ** 0.6
        rings.append([pt(width * r * math.cos(math.pi * j / 8), s, z + height * r * math.sin(math.pi * j / 8)) for j in range(9)])
    return b.loft("canopy", rings, glass or mats["glass"], (True, True), 40)


def pylon(b, pt, mats, x, s, top, bottom, length=1.6, width=0.07):
    """Underwing pylon: a thin faired strut from the wing skin down to `bottom`."""
    outline_top = top
    rings = []
    for ss, k in ((s + length * 0.5, 0.25), (s + length * 0.3, 1.0), (s - length * 0.35, 1.0), (s - length * 0.5, 0.3)):
        rings.append([pt(x + dx * width * k, ss, zz) for dx, zz in ((-1, outline_top), (-1, bottom), (1, bottom), (1, outline_top))])
    return b.loft("pylon", rings, mats["grey_dark"], (True, True), 30)


def rail(b, pt, mats, x, s, z, length=2.2):
    """Wingtip missile rail: slim beam along the tip chord."""
    return b.box("rail", pt(x, s, z), (0.10, length, 0.12), mats["grey_dark"])


def ventral(b, pt, name, x, base_z, stations, mat, cant=0.0, side=1.0, thickness=0.04):
    """Ventral fin: stations (z_low, s_lead, s_trail) with z_low below base_z."""
    rings = []
    for z, lead, trail in stations:
        chord = trail - lead
        ring = []
        for k in range(8):
            f = k / 4 if k < 4 else (8 - k) / 4
            sgn = 1 if k < 4 else -1
            y = 5 * thickness * (0.2969 * math.sqrt(f) - 0.126 * f - 0.3516 * f * f + 0.2843 * f ** 3 - 0.1036 * f ** 4)
            dx = side * (base_z - z) * math.sin(cant) + sgn * y * chord
            ring.append(pt(x + dx, lead + f * chord, base_z - (base_z - z) * math.cos(cant)))
        rings.append(ring)
    return b.loft(name, rings, mat, (True, True), 32)


def logo_on_fins(b, kit, fins, size, white=True, step=0.6):
    """CiaNet mark on both sides of the fins, as fleet.logo_on_fins, but with a
    coarser decal step (0.6 m instead of 0.2 m) to stay in the mobile budget."""
    if not fins:
        return
    tree = brand.surface_of(fins)
    ink = fleet.mats_ink(kit, white)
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


def logo_on_body(b, kit, body, s, z_top, size):
    tree = brand.surface_of([body])
    place = brand.onto(tree, (0.0, kit.pt(0, s, 0)[1], z_top + 2.0), (1, 0, 0), (0, 1, 0), 3.0)
    brand.decal(b, "logo", brand.moved(brand.MARK, 0, 0, size), place, kit.material("logo_white_fleet", (0.85, 0.87, 0.9), 0.0, 0.4), 0.006, 0.25)


# --------------------------------------------------------------------------
# Hardpoints. Design coordinates (x, s, z) of the missile centre on the RIGHT
# side; the game mirrors them. Order: IR outer, IR inner, radar outer, radar
# inner (the order `stores()` reads from `Look::pylons`).

HARDPOINTS = {}
NOZZLES = {}


# --------------------------------------------------------------------------
# Wave 3 helpers
# --------------------------------------------------------------------------

META = {}


def stab(b, pt, name, side, sections, mat, n=6, spans=1):
    """Horizontal tail / canard / stabilator with dihedral or anhedral.
    sections: (x, z, s_lead, s_trail, thickness), x given as positive."""
    return wing(b, pt, name, sections, mat, side=side, n=n, spans=spans)


def box_nozzle(b, pt, mats, name, cx, cz, s_front, s_back, w, h, w_exit=None, h_exit=None):
    """Rectangular scramjet / rocket exit. s_back is the exit plane."""
    w_exit = w if w_exit is None else w_exit
    h_exit = h if h_exit is None else h_exit
    duct(b, pt, name, cx, cz, [(s_front, w, h), (s_back, w_exit, h_exit)], mats["dark_metal"], 8, 12.0, cap=(True, False))
    mouth(b, pt, cx, cz, s_back - 0.02, w_exit * 0.86, h_exit * 0.8, mats["intake"], 8, 12.0)


def spine_canopy(b, pt, mats, s_front, s_back, z, width, height, hump=0.0):
    return canopy(b, pt, mats, s_front, s_back, z, width, height)


def record(name, nozzles, hardpoints, tier, note):
    NOZZLES[name] = nozzles
    HARDPOINTS[name] = hardpoints
    META[name] = dict(tier=tier, note=note)


# --------------------------------------------------------------------------
# Fighters
# --------------------------------------------------------------------------


def build_f5(kit):
    """F-5E Tiger II: slim area-ruled fuselage, small thin trapezoidal wing
    with tiny LERX, small side intakes, twin close-set small nozzles, one fin."""
    name = "f5_tiger"
    b = kit.Builder(name)
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["grey"]
    fuselage(b, pt, "body", [
        (7.4, 0, -0.05, 0.02, 0.02, 0.02), (6.2, 0, -0.03, 0.26, 0.22, 0.20), (4.6, 0, 0.0, 0.46, 0.40, 0.34),
        (2.6, 0, 0.0, 0.52, 0.46, 0.40), (0.6, 0, 0.0, 0.50, 0.42, 0.40), (-1.6, 0, 0.0, 0.56, 0.42, 0.42),
        (-4.2, 0, 0.0, 0.62, 0.44, 0.42), (-6.4, 0, 0.0, 0.60, 0.42, 0.40),
    ], skin, n=16, sharp=2.2)
    canopy(b, pt, mats, 4.6, 2.2, 0.36, 0.40, 0.42)
    for side in (1.0, -1.0):
        plate(b, pt, "lerx", [(side * 0.42, 2.4), (side * 0.78, 0.9), (side * 0.8, -0.4), (side * 0.45, 0.2)], 0.02, 0.06, skin)
        duct(b, pt, "intake", side * 0.62, -0.08, [(1.6, 0.20, 0.26), (0.2, 0.24, 0.30), (-2.6, 0.24, 0.30)], skin, 10, 5.0)
        mouth(b, pt, side * 0.62, -0.08, 1.62, 0.15, 0.21, mats["intake"], 10, 5.0)
        # Thin, nearly unswept trapezoidal wing.
        wing(b, pt, "wing", [(side * 0.55, -0.08, 0.9, -2.4, 0.035), (side * 2.4, -0.06, 0.1, -2.45, 0.028),
                             (side * 4.05, -0.04, -0.75, -2.5, 0.018)], skin, spans=2)
        rail(b, pt, mats, side * 4.12, -1.6, -0.05, 1.8)
        for px, ps in ((1.7, -1.2), (2.8, -1.5)):
            pylon(b, pt, mats, side * px, ps, -0.10, -0.46, 1.3)
        stab(b, pt, "stab", side, [(0.55, -0.02, -4.9, -6.6, 0.03), (2.15, -0.10, -5.9, -6.75, 0.02)], skin)
        nozzle_round(b, pt, mats, "nozzle", side * 0.31, -0.02, -6.2, -7.0, 0.29, n=12)
    fins = [fin(b, pt, "fin", 0.0, 0.36, [(0.36, -3.9, -6.3), (2.55, -5.9, -6.6)], 0.035, skin)]
    logo_on_fins(b, kit, fins, 0.9)
    nav_lights(b, pt, mats, [(4.05, -0.75, -0.04), (-4.05, -0.75, -0.04)])
    gear(b, pt, mats, 4.4, -0.9, 1.25, 1.35, wheel_r=0.28)
    record(name, [(0.31, -7.0, -0.02, 0.29)],
           [(4.3, -1.6, -0.21), (4.3, -1.6, -0.21), (2.8, -1.5, -0.58), (1.7, -1.2, -0.58)],
           "small", "twin small nozzles")
    return b


def build_f4(kit):
    """F-4E Phantom II: broad nose, tandem canopy, boxy cheek intakes, outer
    wing panels with strong dihedral, anhedral (drooped) stabilators."""
    name = "f4_phantom"
    b = kit.Builder(name)
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["grey"]
    fuselage(b, pt, "body", [
        (9.6, 0, -0.25, 0.03, 0.03, 0.03), (8.2, 0, -0.22, 0.42, 0.34, 0.36), (6.4, 0, -0.10, 0.70, 0.56, 0.56),
        (4.2, 0, 0.0, 0.86, 0.70, 0.66), (1.5, 0, 0.0, 0.95, 0.72, 0.70), (-2.0, 0, 0.0, 1.00, 0.70, 0.70),
        (-5.5, 0, -0.05, 0.98, 0.62, 0.62), (-8.2, 0, -0.12, 0.86, 0.50, 0.46),
    ], skin, n=16, sharp=2.6)
    canopy(b, pt, mats, 6.6, 2.2, 0.58, 0.50, 0.52)
    for side in (1.0, -1.0):
        # Boxy cheek intake with a splitter plate gap.
        duct(b, pt, "intake", side * 1.12, -0.12, [(3.6, 0.34, 0.52), (1.4, 0.40, 0.58), (-3.0, 0.42, 0.56)], skin, 10, 10.0)
        mouth(b, pt, side * 1.12, -0.12, 3.62, 0.28, 0.46, mats["intake"], 10, 10.0)
        plate(b, pt, "splitter", [(side * 0.86, 3.9), (side * 0.98, 3.9), (side * 0.98, 1.6), (side * 0.86, 1.6)], -0.12, 0.9, skin)
        # Inner wing flat, outer panel turned up 12 degrees.
        wing(b, pt, "wing", [(side * 0.95, -0.05, 2.6, -4.2, 0.06), (side * 3.4, -0.02, -0.6, -4.3, 0.045),
                             (side * 5.85, 0.62, -3.3, -4.35, 0.025)], skin, spans=2)
        for px, ps in ((2.2, -1.8), (3.6, -2.4)):
            pylon(b, pt, mats, side * px, ps, -0.08, -0.50, 1.6)
        # Drooped stabilator: anhedral.
        stab(b, pt, "stab", side, [(0.8, -0.05, -6.4, -9.0, 0.04), (3.3, -0.95, -8.3, -9.6, 0.025)], skin)
        nozzle_round(b, pt, mats, "nozzle", side * 0.52, -0.30, -7.8, -9.2, 0.50)
    fins = [fin(b, pt, "fin", 0.0, 0.45, [(0.45, -5.6, -8.6), (3.35, -8.2, -9.3)], 0.045, skin)]
    logo_on_fins(b, kit, fins, 1.1)
    nav_lights(b, pt, mats, [(5.85, -3.3, 0.62), (-5.85, -3.3, 0.62)])
    gear(b, pt, mats, 6.0, -1.0, 2.6, 1.8)
    record(name, [(0.52, -9.2, -0.30, 0.50)],
           [(2.2, -1.8, -0.62), (3.6, -2.4, -0.62), (2.2, -1.8, -0.62), (3.6, -2.4, -0.62)],
           "twin", "twin nozzles, drooped tails")
    return b


def build_mig31(kit):
    """MiG-31 Foxhound: long slab-sided fuselage, huge rectangular side
    intakes, shoulder wing, twin widely spaced engines, canted twin tails."""
    name = "mig31_foxhound"
    b = kit.Builder(name)
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["blue_grey"]
    fuselage(b, pt, "body", [
        (12.2, 0, -0.10, 0.03, 0.03, 0.03), (10.4, 0, -0.06, 0.40, 0.32, 0.30), (8.2, 0, 0.0, 0.66, 0.52, 0.46),
        (5.6, 0, 0.05, 0.80, 0.62, 0.52), (2.0, 0, 0.05, 0.86, 0.62, 0.52), (-3.0, 0, 0.0, 0.86, 0.58, 0.50),
        (-8.0, 0, 0.0, 0.80, 0.52, 0.46),
    ], skin, n=16, sharp=3.2)
    plate(b, pt, "deck", [(-1.9, 4.0), (1.9, 4.0), (2.0, -8.6), (-2.0, -8.6)], 0.05, 0.55, skin)
    canopy(b, pt, mats, 8.0, 4.4, 0.58, 0.48, 0.46)
    for side in (1.0, -1.0):
        duct(b, pt, "intake", side * 1.35, -0.10, [(4.6, 0.52, 0.78), (2.0, 0.58, 0.84), (-3.0, 0.60, 0.80)], skin, 10, 14.0)
        mouth(b, pt, side * 1.35, -0.10, 4.62, 0.46, 0.70, mats["intake"], 10, 14.0)
        wing(b, pt, "wing", [(side * 1.9, 0.30, 1.6, -5.6, 0.05), (side * 4.4, 0.32, -1.6, -5.8, 0.04),
                             (side * 6.75, 0.34, -4.0, -6.0, 0.025)], skin, spans=2)
        for px, ps in ((3.2, -2.6), (4.8, -3.4)):
            pylon(b, pt, mats, side * px, ps, 0.28, -0.16, 1.8)
        tube(b, pt, "engine", side * 1.05, -0.05, [(-5.0, 0.78), (-8.8, 0.76)], skin, 14)
        nozzle_round(b, pt, mats, "nozzle", side * 1.05, -0.05, -8.6, -10.4, 0.70)
        stab(b, pt, "stab", side, [(1.8, 0.0, -6.6, -9.6, 0.04), (4.4, -0.05, -8.8, -10.2, 0.025)], skin)
    fins = []
    for side in (1.0, -1.0):
        fins.append(fin(b, pt, "fin", side * 1.55, 0.45, [(0.45, -5.4, -9.2), (3.05, -8.2, -9.8)], 0.045, skin, cant=0.14, side=side))
    logo_on_fins(b, kit, fins, 1.1)
    nav_lights(b, pt, mats, [(6.75, -4.0, 0.34), (-6.75, -4.0, 0.34)])
    gear(b, pt, mats, 6.4, -1.2, 1.7, 2.0)
    record(name, [(1.05, -10.4, -0.05, 0.70)],
           [(3.2, -2.6, -0.28), (4.8, -3.4, -0.28), (3.2, -2.6, -0.28), (4.8, -3.4, -0.28)],
           "twin", "twin large nozzles")
    return b


def _flanker(kit, name, seats, canards, sting_end, skin_key, note):
    """Shared Flanker airframe family, with per-variant canopy, canards and sting."""
    b = kit.Builder(name)
    mats = _materials(kit)
    pt = kit.pt
    skin = mats[skin_key]
    fuselage(b, pt, "body", [
        (11.0, 0, -0.24, 0.04, 0.04, 0.03), (9.6, 0, -0.18, 0.36, 0.28, 0.24), (7.8, 0, -0.06, 0.64, 0.50, 0.36),
        (5.6, 0, 0.04, 0.90, 0.60, 0.40), (3.0, 0, 0.05, 1.20, 0.56, 0.38), (0.0, 0, 0.0, 1.40, 0.50, 0.36),
        (-4.0, 0, 0.0, 1.40, 0.44, 0.34), (-7.0, 0, 0.0, 1.15, 0.36, 0.30),
    ], skin, n=16, sharp=3.0)
    plate(b, pt, "blend", [(-2.3, 3.6), (2.3, 3.6), (2.6, -7.6), (0.0, sting_end + 0.4), (-2.6, -7.6)], -0.02, 0.42, skin)
    if seats == 2:
        canopy(b, pt, mats, 8.0, 3.6, 0.50, 0.52, 0.62)
        # Raised spine behind the tandem cockpit.
        plate(b, pt, "spine", [(-0.42, 3.8), (0.42, 3.8), (0.5, 0.4), (-0.5, 0.4)], 0.62, 0.36, skin)
        # Second (rear) crew station: raised bubble behind the front canopy.
        canopy(b, pt, mats, 5.6, 3.3, 0.78, 0.46, 0.42)
    else:
        canopy(b, pt, mats, 7.7, 4.6, 0.52, 0.52, 0.56)
    for side in (1.0, -1.0):
        plate(b, pt, "lerx", [(side * 0.7, 6.6), (side * 1.8, 4.0), (side * 2.7, 1.4), (side * 2.7, -0.6), (side * 1.0, 0.8)], 0.04, 0.10, skin)
        if canards:
            stab(b, pt, "canard", side, [(1.0, 0.10, 5.2, 3.0, 0.035), (3.1, 0.16, 3.6, 2.4, 0.02)], skin)
        duct(b, pt, "intake", side * 1.25, -0.70, [(3.4, 0.50, 0.46), (0.6, 0.56, 0.52), (-3.4, 0.58, 0.52)], skin, 10, 9.0)
        mouth(b, pt, side * 1.25, -0.70, 3.42, 0.42, 0.38, mats["intake"], 10, 9.0)
        wing(b, pt, "wing", [(side * 2.6, -0.02, 1.4, -5.8, 0.055), (side * 5.0, 0.0, -1.8, -6.0, 0.04),
                             (side * 7.35, 0.02, -4.2, -6.2, 0.025)], skin, spans=2)
        rail(b, pt, mats, side * 7.45, -5.2, 0.0)
        for px, ps in ((3.8, -2.8), (5.3, -3.8)):
            pylon(b, pt, mats, side * px, ps, -0.05, -0.44, 1.6)
        tube(b, pt, "nacelle", side * 1.25, -0.32, [(-2.5, 0.72), (-7.4, 0.76), (-8.6, 0.68)], skin, 14)
        nozzle_round(b, pt, mats, "nozzle", side * 1.25, -0.32, -8.4, -9.7, 0.62)
        stab(b, pt, "stab", side, [(1.9, -0.05, -6.8, -9.4, 0.04), (4.7, -0.10, -8.8, -10.0, 0.025)], skin)
    tube(b, pt, "sting", 0.0, -0.05, [(-7.4, 0.36), (sting_end + 0.6, 0.16), (sting_end, 0.05)], skin, 10)
    if name == "su33_flanker":
        # Arrestor hook under the shortened sting.
        b.rod("hook", pt(0.0, sting_end + 1.2, -0.25), pt(0.0, sting_end - 0.2, -0.75), 0.06, mats["dark_metal"], 6)
    fins = []
    for side in (1.0, -1.0):
        fins.append(fin(b, pt, "fin", side * 1.80, 0.25, [(0.25, -4.6, -8.2), (3.35, -7.4, -8.8)], 0.05, skin, cant=0.03, side=side))
    logo_on_fins(b, kit, fins, 1.1)
    nav_lights(b, pt, mats, [(7.35, -4.2, 0.02), (-7.35, -4.2, 0.02)])
    gear(b, pt, mats, 6.6, -0.8, 2.1, 2.0)
    record(name, [(1.25, -9.7, -0.32, 0.62)],
           [(7.68, -5.2, -0.16), (7.68, -5.2, -0.16), (5.3, -3.8, -0.56), (3.8, -2.8, -0.56)],
           "twin", note)
    return b


def build_su27(kit):
    return _flanker(kit, "su27_flanker", 1, False, -11.0, "blue_grey", "twin nozzles, single seat, long sting")


def build_su30(kit):
    return _flanker(kit, "su30_flanker", 2, False, -11.0, "grey", "twin nozzles, tandem two-seat, long sting")


def build_su33(kit):
    return _flanker(kit, "su33_flanker", 1, True, -9.9, "blue_grey", "twin nozzles, canards, short sting, hook")


def build_gripen(kit):
    """JAS 39 Gripen: compact, cropped delta wing, large shoulder canards,
    small rectangular side intakes, single fin, single nozzle."""
    name = "gripen"
    b = kit.Builder(name)
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["grey"]
    fuselage(b, pt, "body", [
        (7.2, 0, -0.05, 0.02, 0.02, 0.02), (6.0, 0, -0.03, 0.30, 0.26, 0.24), (4.4, 0, 0.02, 0.52, 0.46, 0.40),
        (2.4, 0, 0.04, 0.66, 0.56, 0.48), (0.0, 0, 0.0, 0.74, 0.56, 0.50), (-3.0, 0, 0.0, 0.74, 0.52, 0.48),
        (-6.2, 0, 0.0, 0.62, 0.48, 0.44),
    ], skin, n=16, sharp=2.4)
    canopy(b, pt, mats, 5.2, 2.6, 0.46, 0.44, 0.46)
    for side in (1.0, -1.0):
        stab(b, pt, "canard", side, [(0.6, 0.42, 4.0, 2.2, 0.03), (2.05, 0.50, 2.9, 2.0, 0.02)], skin)
        duct(b, pt, "intake", side * 0.78, -0.02, [(3.3, 0.24, 0.30), (1.6, 0.28, 0.34), (-1.5, 0.30, 0.34)], skin, 10, 9.0)
        mouth(b, pt, side * 0.78, -0.02, 3.32, 0.19, 0.25, mats["intake"], 10, 9.0)
        wing(b, pt, "wing", [(side * 0.7, -0.02, 1.6, -5.2, 0.05), (side * 2.6, 0.0, -1.2, -5.3, 0.035),
                             (side * 4.2, 0.02, -3.4, -5.4, 0.02)], skin, spans=2)
        rail(b, pt, mats, side * 4.28, -4.4, 0.0, 1.8)
        for px, ps in ((1.8, -2.6), (3.0, -3.6)):
            pylon(b, pt, mats, side * px, ps, -0.06, -0.42, 1.4)
    nozzle_round(b, pt, mats, "nozzle", 0.0, 0.0, -5.8, -6.9, 0.48)
    fins = [fin(b, pt, "fin", 0.0, 0.45, [(0.45, -3.4, -6.2), (3.3, -5.8, -6.6)], 0.04, skin)]
    logo_on_fins(b, kit, fins, 1.0)
    nav_lights(b, pt, mats, [(4.2, -3.4, 0.02), (-4.2, -3.4, 0.02)])
    gear(b, pt, mats, 4.2, -1.0, 1.2, 1.6, wheel_r=0.30)
    record(name, [(0.0, -6.9, 0.0, 0.48)],
           [(4.46, -4.4, -0.16), (4.46, -4.4, -0.16), (3.0, -3.6, -0.54), (1.8, -2.6, -0.54)],
           "small", "single nozzle")
    return b


def build_mirage(kit):
    """Mirage 2000: pure tailless delta, one big swept fin, semicircular side
    intakes with half-cone centre bodies, single nozzle."""
    name = "mirage_2000"
    b = kit.Builder(name)
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["blue_grey"]
    fuselage(b, pt, "body", [
        (7.6, 0, -0.02, 0.02, 0.02, 0.02), (6.2, 0, 0.0, 0.32, 0.28, 0.26), (4.4, 0, 0.02, 0.56, 0.50, 0.44),
        (2.2, 0, 0.02, 0.70, 0.60, 0.52), (0.0, 0, 0.0, 0.76, 0.60, 0.54), (-3.0, 0, 0.0, 0.74, 0.56, 0.52),
        (-6.4, 0, 0.0, 0.66, 0.52, 0.48),
    ], skin, n=16, sharp=2.2)
    canopy(b, pt, mats, 5.4, 2.8, 0.50, 0.44, 0.44)
    for side in (1.0, -1.0):
        duct(b, pt, "intake", side * 0.86, -0.06, [(3.0, 0.26, 0.34), (1.2, 0.32, 0.40), (-2.0, 0.34, 0.40)], skin, 12, 3.0)
        mouth(b, pt, side * 0.86, -0.06, 3.02, 0.21, 0.29, mats["intake"], 12, 3.0)
        # Half-cone (souris) centre body on the fuselage side of the intake.
        tube(b, pt, "souris", side * 0.62, -0.06, [(3.7, 0.02), (2.7, 0.16), (2.2, 0.18)], skin, 8)
        wing(b, pt, "wing", [(side * 0.7, -0.06, 3.4, -6.2, 0.055), (side * 2.8, -0.04, -0.6, -6.3, 0.04),
                             (side * 4.55, -0.02, -4.6, -6.4, 0.02)], skin, spans=2)
        for px, ps in ((1.9, -2.6), (3.2, -4.0)):
            pylon(b, pt, mats, side * px, ps, -0.08, -0.46, 1.5)
    nozzle_round(b, pt, mats, "nozzle", 0.0, 0.0, -6.0, -6.9, 0.55)
    fins = [fin(b, pt, "fin", 0.0, 0.5, [(0.5, -2.6, -6.3), (3.55, -5.9, -6.7)], 0.04, skin)]
    logo_on_fins(b, kit, fins, 1.0)
    nav_lights(b, pt, mats, [(4.55, -4.6, -0.02), (-4.55, -4.6, -0.02)])
    gear(b, pt, mats, 4.4, -1.2, 1.6, 1.6, wheel_r=0.30)
    record(name, [(0.0, -6.9, 0.0, 0.55)],
           [(1.9, -2.6, -0.58), (3.2, -4.0, -0.58), (1.9, -2.6, -0.58), (3.2, -4.0, -0.58)],
           "small", "single nozzle")
    return b


def build_tornado(kit):
    """Panavia Tornado: swing wings drawn fully swept, broad flat rear
    fuselage, big swept fin, slab tailerons, rectangular side intakes."""
    name = "tornado"
    b = kit.Builder(name)
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["grey"]
    fuselage(b, pt, "body", [
        (8.6, 0, -0.10, 0.02, 0.02, 0.02), (7.2, 0, -0.06, 0.36, 0.30, 0.28), (5.4, 0, 0.0, 0.62, 0.54, 0.46),
        (3.2, 0, 0.02, 0.78, 0.66, 0.54), (0.5, 0, 0.0, 0.90, 0.64, 0.54), (-3.0, 0, 0.0, 1.05, 0.58, 0.50),
        (-6.4, 0, 0.0, 1.10, 0.52, 0.46),
    ], skin, n=16, sharp=3.0)
    canopy(b, pt, mats, 5.8, 2.4, 0.56, 0.48, 0.46)
    plate(b, pt, "glove", [(-1.6, 2.2), (1.6, 2.2), (2.4, -3.6), (-2.4, -3.6)], 0.18, 0.30, skin)
    for side in (1.0, -1.0):
        duct(b, pt, "intake", side * 1.05, -0.10, [(2.6, 0.36, 0.46), (0.8, 0.42, 0.52), (-2.6, 0.44, 0.50)], skin, 10, 10.0)
        mouth(b, pt, side * 1.05, -0.10, 2.62, 0.30, 0.40, mats["intake"], 10, 10.0)
        # Fully swept wing (about 67 degrees).
        wing(b, pt, "wing", [(side * 1.7, 0.16, 0.6, -4.4, 0.05), (side * 3.2, 0.14, -2.4, -5.4, 0.04),
                             (side * 4.35, 0.12, -4.6, -6.2, 0.025)], skin, spans=2)
        for px, ps in ((2.4, -3.2), (3.3, -4.4)):
            pylon(b, pt, mats, side * px, ps, 0.10, -0.30, 1.5)
        stab(b, pt, "stab", side, [(1.0, -0.02, -5.4, -7.8, 0.04), (3.6, -0.06, -7.4, -8.4, 0.025)], skin)
        nozzle_round(b, pt, mats, "nozzle", side * 0.55, -0.04, -6.4, -7.9, 0.48)
    fins = [fin(b, pt, "fin", 0.0, 0.45, [(0.45, -3.2, -7.2), (4.05, -6.8, -7.8)], 0.045, skin)]
    logo_on_fins(b, kit, fins, 1.1)
    nav_lights(b, pt, mats, [(4.35, -4.6, 0.12), (-4.35, -4.6, 0.12)])
    gear(b, pt, mats, 4.8, -0.8, 1.6, 1.7)
    record(name, [(0.55, -7.9, -0.04, 0.48)],
           [(2.4, -3.2, -0.42), (3.3, -4.4, -0.42), (2.4, -3.2, -0.42), (3.3, -4.4, -0.42)],
           "twin", "twin nozzles")
    return b


def build_j10(kit):
    """J-10C: chin intake with a rectangular lip under the nose, close-coupled
    canards, cropped delta wing, single large fin, single nozzle."""
    name = "j10c"
    b = kit.Builder(name)
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["grey"]
    fuselage(b, pt, "body", [
        (8.6, 0, 0.02, 0.02, 0.02, 0.02), (7.2, 0, 0.04, 0.34, 0.30, 0.26), (5.4, 0, 0.08, 0.58, 0.52, 0.40),
        (3.2, 0, 0.08, 0.72, 0.62, 0.46), (0.6, 0, 0.04, 0.80, 0.62, 0.50), (-3.0, 0, 0.0, 0.80, 0.56, 0.50),
        (-6.8, 0, 0.0, 0.68, 0.52, 0.46),
    ], skin, n=16, sharp=2.4)
    canopy(b, pt, mats, 6.2, 3.2, 0.58, 0.46, 0.50)
    # Chin intake slung under the forward fuselage.
    duct(b, pt, "chin_intake", 0.0, -0.62, [(4.6, 0.46, 0.34), (2.4, 0.52, 0.40), (-1.0, 0.50, 0.36)], skin, 10, 9.0)
    mouth(b, pt, 0.0, -0.62, 4.62, 0.40, 0.28, mats["intake"], 10, 9.0)
    for side in (1.0, -1.0):
        stab(b, pt, "canard", side, [(0.7, 0.30, 4.4, 2.4, 0.03), (2.6, 0.34, 2.8, 1.9, 0.02)], skin)
        wing(b, pt, "wing", [(side * 0.75, -0.04, 1.8, -6.0, 0.055), (side * 3.0, -0.02, -1.6, -6.2, 0.04),
                             (side * 4.9, 0.0, -4.6, -6.4, 0.02)], skin, spans=2)
        rail(b, pt, mats, side * 4.98, -5.5, 0.0, 1.8)
        for px, ps in ((2.0, -3.0), (3.4, -4.2)):
            pylon(b, pt, mats, side * px, ps, -0.06, -0.44, 1.5)
        ventral(b, pt, "ventral", side * 0.55, -0.40, [(-1.25, -5.4, -7.0), (-0.40, -4.8, -7.2)], skin, cant=0.35, side=side)
    nozzle_round(b, pt, mats, "nozzle", 0.0, 0.0, -6.4, -7.6, 0.55)
    fins = [fin(b, pt, "fin", 0.0, 0.5, [(0.5, -3.6, -6.8), (3.9, -6.4, -7.2)], 0.04, skin)]
    logo_on_fins(b, kit, fins, 1.0)
    nav_lights(b, pt, mats, [(4.9, -4.6, 0.0), (-4.9, -4.6, 0.0)])
    gear(b, pt, mats, 3.4, -1.0, 1.4, 1.8, wheel_r=0.32)
    record(name, [(0.0, -7.6, 0.0, 0.55)],
           [(5.16, -5.5, -0.16), (5.16, -5.5, -0.16), (3.4, -4.2, -0.56), (2.0, -3.0, -0.56)],
           "small", "single nozzle")
    return b


def build_j35(kit):
    """Shenyang J-35: stealth twin-engine fighter, chined nose, DSI side
    bumps, trapezoidal wing, twin outward-canted tails, twin round nozzles."""
    name = "j35"
    b = kit.Builder(name)
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["stealth"]
    fuselage(b, pt, "body", [
        (8.8, 0, -0.05, 0.03, 0.02, 0.02), (7.2, 0, -0.02, 0.42, 0.26, 0.20), (5.2, 0, 0.02, 0.86, 0.46, 0.32),
        (2.6, 0, 0.02, 1.15, 0.56, 0.38), (0.0, 0, 0.0, 1.30, 0.54, 0.40), (-3.5, 0, 0.0, 1.30, 0.48, 0.38),
        (-7.2, 0, 0.0, 1.10, 0.40, 0.32),
    ], skin, n=16, sharp=4.0)
    canopy(b, pt, mats, 6.2, 3.2, 0.46, 0.50, 0.50)
    for side in (1.0, -1.0):
        plate(b, pt, "chine", [(side * 0.4, 7.0), (side * 1.2, 4.4), (side * 1.55, 1.0), (side * 1.5, -6.8), (side * 0.9, -7.2)], 0.0, 0.08, skin)
        duct(b, pt, "intake", side * 1.15, -0.22, [(3.8, 0.36, 0.40), (1.6, 0.46, 0.46), (-2.0, 0.48, 0.44)], skin, 10, 6.0)
        mouth(b, pt, side * 1.15, -0.22, 3.82, 0.30, 0.34, mats["intake"], 10, 6.0)
        b.sphere("dsi_bump", pt(side * 0.84, 3.2, -0.20), (0.16, 0.55, 0.28), skin, 8, 5)
        wing(b, pt, "wing", [(side * 1.45, 0.0, 1.2, -5.6, 0.05), (side * 3.8, 0.02, -1.6, -5.9, 0.035),
                             (side * 5.75, 0.04, -3.9, -6.1, 0.02)], skin, spans=2)
        stab(b, pt, "stab", side, [(1.2, 0.0, -5.8, -8.0, 0.035), (3.5, 0.02, -7.4, -8.5, 0.02)], skin)
        nozzle_round(b, pt, mats, "nozzle", side * 0.62, -0.02, -6.8, -8.2, 0.50, serrated=True)
    fins = []
    for side in (1.0, -1.0):
        fins.append(fin(b, pt, "fin", side * 1.25, 0.30, [(0.30, -4.8, -7.6), (2.55, -7.0, -8.2)], 0.04, skin, cant=0.40, side=side))
    logo_on_fins(b, kit, fins, 0.9)
    nav_lights(b, pt, mats, [(5.75, -3.9, 0.04), (-5.75, -3.9, 0.04)])
    gear(b, pt, mats, 5.2, -0.8, 1.6, 1.7)
    record(name, [(0.62, -8.2, -0.02, 0.50)], [], "twin", "twin nozzles, internal bays")
    return b


def build_f2(kit):
    """Mitsubishi F-2A: F-16 lineage but a visibly larger cranked wing, wider
    nose, longer fuselage, single ventral intake and single nozzle."""
    name = "f2"
    b = kit.Builder(name)
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["blue_grey"]
    fuselage(b, pt, "body", [
        (7.9, 0, -0.02, 0.02, 0.02, 0.02), (6.6, 0, 0.0, 0.40, 0.32, 0.28), (5.0, 0, 0.04, 0.66, 0.52, 0.42),
        (3.0, 0, 0.04, 0.78, 0.60, 0.48), (0.4, 0, 0.0, 0.82, 0.58, 0.50), (-3.4, 0, 0.0, 0.80, 0.54, 0.48),
        (-7.0, 0, 0.0, 0.70, 0.50, 0.46),
    ], skin, n=16, sharp=2.3)
    canopy(b, pt, mats, 5.6, 2.6, 0.52, 0.48, 0.48)
    duct(b, pt, "intake", 0.0, -0.62, [(3.2, 0.50, 0.32), (1.0, 0.54, 0.36), (-2.0, 0.52, 0.34)], skin, 12, 4.0)
    mouth(b, pt, 0.0, -0.62, 3.22, 0.44, 0.27, mats["intake"], 12, 4.0)
    for side in (1.0, -1.0):
        plate(b, pt, "strake", [(side * 0.6, 3.4), (side * 1.1, 2.0), (side * 1.5, 0.2), (side * 0.7, 0.4)], 0.02, 0.08, skin)
        # Larger wing than the F-16, with a cranked leading edge.
        wing(b, pt, "wing", [(side * 0.8, -0.02, 2.2, -4.6, 0.05), (side * 3.2, 0.0, -0.4, -4.8, 0.035),
                             (side * 5.55, 0.02, -3.2, -5.0, 0.02)], skin, spans=2)
        rail(b, pt, mats, side * 5.63, -4.1, 0.0, 1.8)
        for px, ps in ((2.2, -2.2), (3.6, -3.0)):
            pylon(b, pt, mats, side * px, ps, -0.05, -0.42, 1.5)
        stab(b, pt, "stab", side, [(0.7, -0.02, -5.2, -7.2, 0.035), (2.9, -0.04, -6.6, -7.6, 0.02)], skin)
        ventral(b, pt, "ventral", side * 0.45, -0.42, [(-1.15, -5.6, -7.0), (-0.42, -5.0, -7.2)], skin, cant=0.25, side=side)
    nozzle_round(b, pt, mats, "nozzle", 0.0, 0.0, -6.6, -7.6, 0.55)
    fins = [fin(b, pt, "fin", 0.0, 0.45, [(0.45, -4.2, -7.0), (3.35, -6.6, -7.3)], 0.04, skin)]
    logo_on_fins(b, kit, fins, 1.0)
    nav_lights(b, pt, mats, [(5.55, -3.2, 0.02), (-5.55, -3.2, 0.02)])
    gear(b, pt, mats, 4.6, -1.0, 1.3, 1.7, wheel_r=0.32)
    record(name, [(0.0, -7.6, 0.0, 0.55)],
           [(5.81, -4.1, -0.16), (5.81, -4.1, -0.16), (3.6, -3.0, -0.54), (2.2, -2.2, -0.54)],
           "small", "single nozzle")
    return b


# --------------------------------------------------------------------------
# Bombers
# --------------------------------------------------------------------------


def build_b1b(kit):
    """B-1B Lancer: very long blended fuselage with nose strakes, swing wings
    drawn swept, two twin-engine nacelles under the wing roots (4 nozzles),
    cruciform tail."""
    name = "b1b_lancer"
    b = kit.Builder(name)
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["grey_dark"]
    fuselage(b, pt, "body", [
        (22.0, 0, 0.0, 0.03, 0.03, 0.03), (19.5, 0, 0.0, 0.55, 0.45, 0.40), (16.0, 0, 0.05, 1.05, 0.85, 0.75),
        (12.0, 0, 0.05, 1.35, 1.05, 0.95), (6.0, 0, 0.0, 1.55, 1.15, 1.05), (0.0, 0, 0.0, 1.70, 1.20, 1.10),
        (-8.0, 0, 0.0, 1.65, 1.15, 1.05), (-16.0, 0, 0.05, 1.30, 1.00, 0.85), (-21.0, 0, 0.15, 0.55, 0.55, 0.40),
    ], skin, n=16, sharp=2.6)
    canopy(b, pt, mats, 17.6, 13.6, 0.80, 0.95, 0.55)
    for side in (1.0, -1.0):
        # Small nose strakes ahead of the cockpit.
        plate(b, pt, "strake", [(side * 0.5, 19.6), (side * 1.5, 18.2), (side * 1.4, 17.4), (side * 0.6, 18.0)], -0.05, 0.08, skin)
        plate(b, pt, "glove", [(side * 1.4, 4.0), (side * 3.2, 1.0), (side * 3.4, -8.0), (side * 1.5, -9.0)], -0.2, 0.5, skin)
        wing(b, pt, "wing", [(side * 3.0, -0.15, 0.5, -9.5, 0.07), (side * 7.5, -0.10, -5.0, -11.0, 0.05),
                             (side * 12.0, -0.05, -9.6, -12.6, 0.03)], skin, spans=2)
        # Twin-engine nacelle under the fixed wing glove.
        duct(b, pt, "nacelle", side * 2.9, -1.55, [(-1.0, 1.45, 0.70), (-4.0, 1.55, 0.78), (-9.0, 1.45, 0.72)], skin, 12, 6.0)
        mouth(b, pt, side * 2.9, -1.55, -0.98, 1.30, 0.58, mats["intake"], 12, 6.0)
        for dx in (-0.70, 0.70):
            nozzle_round(b, pt, mats, "nozzle", side * 2.9 + dx, -1.55, -8.8, -10.4, 0.62)
    stab(b, pt, "stab", 1.0, [(-6.6, 0.35, -16.0, -20.4, 0.05), (0.0, 0.35, -13.6, -20.6, 0.06), (6.6, 0.35, -16.0, -20.4, 0.05)], skin, spans=1)
    fins = [fin(b, pt, "fin", 0.0, 1.0, [(1.0, -14.0, -20.6), (6.4, -18.6, -21.2)], 0.06, skin)]
    logo_on_fins(b, kit, fins, 1.6)
    nav_lights(b, pt, mats, [(12.0, -9.6, -0.05), (-12.0, -9.6, -0.05)])
    gear(b, pt, mats, 13.0, -3.0, 2.2, 3.0, wheel_r=0.55)
    record(name, [(2.9 - 0.70, -10.4, -1.55, 0.62), (2.9 + 0.70, -10.4, -1.55, 0.62)],
           [], "bomber", "4 nozzles in two twin nacelles; internal bomb bays")
    return b


def build_b52(kit):
    """B-52H Stratofortress: huge high-aspect swept wing, four twin-engine
    pods (8 engines), very tall vertical fin, slab fuselage."""
    name = "b52_stratofortress"
    b = kit.Builder(name)
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["grey"]
    fuselage(b, pt, "body", [
        (24.0, 0, -0.2, 0.05, 0.05, 0.05), (21.5, 0, -0.1, 1.10, 0.80, 0.90), (17.0, 0, 0.0, 1.85, 1.30, 1.60),
        (10.0, 0, 0.0, 1.95, 1.50, 1.80), (0.0, 0, 0.0, 1.95, 1.50, 1.80), (-10.0, 0, 0.1, 1.80, 1.40, 1.50),
        (-18.0, 0, 0.4, 1.20, 1.00, 0.90), (-23.5, 0, 0.8, 0.30, 0.30, 0.25),
    ], skin, n=16, sharp=4.0)
    canopy(b, pt, mats, 20.6, 17.6, 1.05, 1.10, 0.45)
    pods = []
    for side in (1.0, -1.0):
        wing(b, pt, "wing", [(side * 1.8, 1.35, 6.0, -6.5, 0.09), (side * 14.0, 1.05, -1.5, -8.0, 0.06),
                             (side * 28.2, 0.75, -9.5, -12.0, 0.03)], skin, spans=3)
        for px, s_lead in ((6.2, 1.6), (12.6, -2.4)):
            # Twin pod: wide flat nacelle holding two engines.
            duct(b, pt, "pod", side * px, -0.55 - (0.25 if px > 10 else 0.0),
                 [(s_lead + 3.6, 1.25, 0.62), (s_lead + 1.0, 1.35, 0.70), (s_lead - 3.4, 1.25, 0.64)], skin, 12, 5.0)
            mouth(b, pt, side * px, -0.55 - (0.25 if px > 10 else 0.0), s_lead + 3.62, 1.12, 0.52, mats["intake"], 12, 5.0)
            b.rod("pylon_pod", pt(side * px, s_lead + 0.6, 0.9), pt(side * px, s_lead + 0.2, -0.3), 0.12, skin, 6)
            for dx in (-0.62, 0.62):
                zz = -0.55 - (0.25 if px > 10 else 0.0)
                nozzle_round(b, pt, mats, "nozzle", side * px + dx, zz, s_lead - 3.2, s_lead - 4.4, 0.55, n=12)
                if side > 0:
                    pods.append((side * px + dx, s_lead - 4.4, zz, 0.55))
        stab(b, pt, "stab", side, [(1.2, 0.9, -17.0, -22.0, 0.05), (7.6, 1.0, -20.4, -23.0, 0.03)], skin)
    fins = [fin(b, pt, "fin", 0.0, 1.4, [(1.4, -15.5, -22.5), (8.6, -21.0, -23.4)], 0.06, skin)]
    logo_on_fins(b, kit, fins, 1.8)
    nav_lights(b, pt, mats, [(28.2, -9.5, 0.75), (-28.2, -9.5, 0.75)])
    gear(b, pt, mats, 12.0, -2.0, 1.4, 2.6, wheel_r=0.5)
    record(name, pods, [], "bomber", "8 engines in 4 twin pods; internal bomb bay")
    return b


def build_b21(kit):
    """B-21 Raider: stealth flying wing with a smooth blended centre body,
    cranked 'W' trailing edge and buried upper exhausts."""
    name = "b21_raider"
    b = kit.Builder(name)
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["stealth"]
    # Centre body, blended.
    fuselage(b, pt, "body", [
        (8.6, 0, 0.0, 0.05, 0.03, 0.03), (6.0, 0, 0.05, 1.6, 0.55, 0.45), (3.0, 0, 0.1, 3.2, 0.95, 0.70),
        (0.0, 0, 0.1, 3.8, 1.05, 0.75), (-3.0, 0, 0.05, 3.2, 0.80, 0.55), (-5.6, 0, 0.0, 1.6, 0.45, 0.30),
    ], skin, n=24, sharp=3.0)
    canopy(b, pt, mats, 5.6, 3.6, 0.62, 0.7, 0.28)
    # Low dorsal engine humps ahead of the buried exhausts.
    for side in (1.0, -1.0):
        b.sphere("hump", pt(side * 2.4, 0.6, 0.75), (1.1, 2.2, 0.35), skin, 10, 6)
    for side in (1.0, -1.0):
        # Leading edge straight swept; trailing edge cranked into a W.
        wing(b, pt, "wing", [(side * 2.6, 0.05, 4.6, -5.4, 0.07), (side * 8.5, 0.05, 0.9, -2.6, 0.055),
                             (side * 14.5, 0.05, -2.8, -6.2, 0.04), (side * 22.5, 0.05, -7.6, -8.6, 0.02)], skin, spans=6)
        # Buried exhaust trough on the upper rear surface.
        duct(b, pt, "exhaust", side * 2.6, 0.62, [(-1.2, 0.9, 0.16), (-3.6, 1.0, 0.14)], mats["dark_metal"], 8, 10.0)
        mouth(b, pt, side * 2.0, 0.30, 2.2, 0.7, 0.10, mats["intake"], 8, 10.0)
    nav_lights(b, pt, mats, [(22.5, -7.6, 0.05), (-22.5, -7.6, 0.05)])
    gear(b, pt, mats, 4.2, -0.6, 2.4, 1.8, wheel_r=0.45)
    record(name, [(2.6, -3.6, 0.62, 0.5)], [], "bomber", "two buried upper exhausts; internal bays")
    return b


# --------------------------------------------------------------------------
# Experimental
# --------------------------------------------------------------------------


def build_x15(kit):
    """X-15: black rocket plane, needle nose, long cylindrical fuselage with
    side tunnels, stubby trapezoidal wings, thick wedge tail, rear skids."""
    name = "x15"
    b = kit.Builder(name)
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["black"]
    fuselage(b, pt, "body", [
        (8.0, 0, 0.0, 0.02, 0.02, 0.02), (6.4, 0, 0.0, 0.30, 0.28, 0.28), (4.6, 0, 0.0, 0.62, 0.60, 0.58),
        (2.0, 0, 0.0, 0.72, 0.70, 0.68), (-3.0, 0, 0.0, 0.74, 0.72, 0.70), (-7.2, 0, 0.0, 0.74, 0.72, 0.70),
    ], skin, n=16, sharp=2.0)
    canopy(b, pt, mats, 4.6, 2.8, 0.55, 0.42, 0.22)
    for side in (1.0, -1.0):
        # Characteristic side fairing tunnels.
        duct(b, pt, "tunnel", side * 0.78, -0.05, [(3.6, 0.22, 0.30), (0.0, 0.26, 0.34), (-7.2, 0.26, 0.34)], skin, 8, 6.0)
        wing(b, pt, "wing", [(side * 0.95, -0.05, -2.2, -6.4, 0.04), (side * 3.4, -0.05, -4.6, -6.6, 0.025)], skin, spans=1)
        stab(b, pt, "stab", side, [(0.9, -0.05, -5.4, -7.3, 0.035), (2.7, -0.12, -6.6, -7.4, 0.02)], skin)
    # Thick wedge vertical tail and matching ventral.
    fins = [fin(b, pt, "fin", 0.0, 0.6, [(0.6, -4.6, -7.2), (2.6, -6.4, -7.3)], 0.16, skin)]
    ventral(b, pt, "ventral", 0.0, -0.6, [(-2.4, -5.4, -7.2), (-0.6, -4.8, -7.3)], skin, thickness=0.16)
    nozzle_round(b, pt, mats, "nozzle", 0.0, 0.0, -6.8, -7.5, 0.50, glow=mats["hot"])
    # Rear skids and nose wheel, grouped as gear so LOD2 drops them.
    with b.group("gear_nose", pt(0.0, 4.4, -0.4), (1, 0, 0)):
        b.rod("gear_nose_leg", pt(0.0, 4.4, -0.5), pt(0.0, 4.4, -1.25), 0.06, mats["strut"], 6)
        light_wheel(b, pt(0.0, 4.4, -1.25), 0.22, 0.16, mats["rubber"], mats["strut"])
    for side, tag in ((1.0, "R"), (-1.0, "L")):
        with b.group("gear_main_" + tag, pt(side * 0.9, -6.2, -0.5), (0, 1, 0)):
            b.rod("gear_main_leg", pt(side * 0.9, -5.6, -0.5), pt(side * 0.9, -6.4, -1.2), 0.06, mats["strut"], 6)
            b.box("gear_skid", pt(side * 0.9, -6.3, -1.25), (0.16, 1.3, 0.08), mats["dark_metal"])
    record(name, [(0.0, -7.5, 0.0, 0.50)], [], "experimental", "single rocket nozzle")
    return b


def build_x43(kit):
    """X-43A: small flat lifting-body wedge, sharp nose, scramjet on the
    belly, twin outward-canted tails. No landing gear."""
    name = "x43a"
    b = kit.Builder(name)
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["black"]
    fuselage(b, pt, "body", [
        (1.85, 0, 0.0, 0.02, 0.005, 0.005), (1.0, 0, 0.0, 0.34, 0.08, 0.10), (0.0, 0, 0.0, 0.62, 0.16, 0.16),
        (-1.0, 0, 0.0, 0.70, 0.18, 0.16), (-1.85, 0, 0.0, 0.66, 0.12, 0.10),
    ], skin, n=12, sharp=5.0)
    # Belly scramjet.
    duct(b, pt, "scramjet", 0.0, -0.24, [(0.6, 0.26, 0.10), (-0.6, 0.30, 0.12), (-1.6, 0.28, 0.10)], mats["dark_metal"], 8, 10.0)
    mouth(b, pt, 0.0, -0.24, 0.62, 0.22, 0.07, mats["intake"], 8, 10.0)
    box_nozzle(b, pt, mats, "nozzle", 0.0, -0.22, -1.55, -1.85, 0.30, 0.10, 0.34, 0.12)
    for side in (1.0, -1.0):
        wing(b, pt, "wing", [(side * 0.6, 0.0, -0.6, -1.7, 0.02), (side * 0.78, 0.0, -1.3, -1.8, 0.012)], skin, n=6, spans=1)
        fin(b, pt, "fin", side * 0.5, 0.10, [(0.10, -1.0, -1.8), (0.55, -1.55, -1.85)], 0.03, skin, cant=0.30, side=side)
    record(name, [(0.0, -1.85, -0.22, 0.17)], [], "experimental", "single rectangular scramjet exit")
    return b


def build_x51(kit):
    """X-51A Waverider: cruise missile body, spatula nose, ventral scramjet
    duct, cruciform tail fins. No landing gear."""
    name = "x51a_waverider"
    b = kit.Builder(name)
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["grey_dark"]
    fuselage(b, pt, "body", [
        (3.9, 0, -0.02, 0.30, 0.01, 0.01), (3.0, 0, 0.0, 0.36, 0.12, 0.10), (1.6, 0, 0.02, 0.38, 0.26, 0.22),
        (0.0, 0, 0.02, 0.38, 0.32, 0.28), (-2.0, 0, 0.0, 0.36, 0.32, 0.28), (-3.7, 0, 0.0, 0.32, 0.28, 0.22),
    ], skin, n=12, sharp=3.0)
    duct(b, pt, "scramjet", 0.0, -0.42, [(1.4, 0.24, 0.14), (0.0, 0.26, 0.16), (-2.6, 0.26, 0.15)], mats["dark_metal"], 8, 10.0)
    mouth(b, pt, 0.0, -0.42, 1.42, 0.20, 0.10, mats["intake"], 8, 10.0)
    box_nozzle(b, pt, mats, "nozzle", 0.0, -0.40, -2.6, -3.6, 0.26, 0.14, 0.30, 0.16)
    for side in (1.0, -1.0):
        wing(b, pt, "wing", [(side * 0.34, 0.0, -1.8, -3.4, 0.02), (side * 1.0, 0.0, -2.9, -3.6, 0.012)], skin, n=6, spans=1)
    fin(b, pt, "fin", 0.0, 0.26, [(0.26, -2.4, -3.6), (0.95, -3.2, -3.7)], 0.03, skin)
    ventral(b, pt, "ventral", 0.0, -0.24, [(-0.9, -2.6, -3.6), (-0.24, -2.2, -3.7)], skin)
    record(name, [(0.0, -3.6, -0.40, 0.15)], [], "experimental", "single rectangular scramjet exit")
    return b


NAMES = {
    "f5_tiger": build_f5,
    "f4_phantom": build_f4,
    "b1b_lancer": build_b1b,
    "b52_stratofortress": build_b52,
    "b21_raider": build_b21,
    "mig31_foxhound": build_mig31,
    "su27_flanker": build_su27,
    "su30_flanker": build_su30,
    "su33_flanker": build_su33,
    "gripen": build_gripen,
    "mirage_2000": build_mirage,
    "tornado": build_tornado,
    "j10c": build_j10,
    "j35": build_j35,
    "f2": build_f2,
    "x15": build_x15,
    "x43a": build_x43,
    "x51a_waverider": build_x51,
}


def models(kit):
    # Three levels: full, reduced, and a far silhouette without landing gear.
    return {name: ((lambda build=build: build(_Turned(kit))), False, ((0.32, 0.12), (0.09, 0.9))) for name, build in NAMES.items()}
