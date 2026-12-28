"""Wave 2 of the hangar fleet: ten dedicated aircraft for AIR DOMINION.

F-15 Eagle, F-16 Fighting Falcon, F/A-18 Hornet, F-35 Lightning II,
A-10 Thunderbolt II, MiG-29 Fulcrum, Su-35 Flanker, Rafale, Eurofighter
Typhoon and J-20 Mighty Dragon. Every aircraft is built from its own
planform, intakes, tails and nozzles, so the ten silhouettes differ.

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
# --------------------------------------------------------------------------

HARDPOINTS = {}
NOZZLES = {}


def build_f15(kit):
    b = kit.Builder("f15_eagle")
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["grey"]
    fuselage(b, pt, "body", [
        (9.8, 0, 0.0, 0.04, 0.04, 0.04), (8.6, 0, 0.02, 0.36, 0.32, 0.28), (7.0, 0, 0.08, 0.62, 0.58, 0.42),
        (5.2, 0, 0.10, 0.74, 0.70, 0.46), (3.0, 0, 0.05, 0.80, 0.62, 0.50), (0.0, 0, 0.0, 0.84, 0.56, 0.52),
        (-4.0, 0, 0.0, 0.80, 0.52, 0.50), (-7.4, 0, 0.0, 0.66, 0.46, 0.44),
    ], skin, n=16, sharp=2.4)
    # Wide centre deck between the engines.
    plate(b, pt, "deck", [(-1.55, 3.4), (1.55, 3.4), (1.75, -7.6), (-1.75, -7.6)], 0.0, 0.62, skin)
    canopy(b, pt, mats, 6.9, 3.9, 0.62, 0.52, 0.62)
    for side in (1.0, -1.0):
        # Ramped box intakes on the fuselage sides.
        duct(b, pt, "intake", side * 1.22, -0.12, [(3.9, 0.46, 0.62), (1.6, 0.52, 0.70), (-3.6, 0.56, 0.70)], skin, 12, 9.0)
        mouth(b, pt, side * 1.22, -0.12, 3.92, 0.38, 0.54, mats["intake"], 12, 9.0)
        # Shoulder clipped-delta wing.
        wing(b, pt, "wing", [(side * 1.6, 0.22, 2.6, -4.3, 0.06), (side * 4.2, 0.26, -0.2, -4.5, 0.045),
                         (side * 6.55, 0.30, -2.7, -4.75, 0.03)], skin, spans=2)
        for px, ps, top in ((2.9, -1.6, 0.20), (4.3, -2.6, 0.23)):
            pylon(b, pt, mats, side * px, ps, top, top - 0.42)
        plate(b, pt, "stab", [(side * 1.5, -5.6), (side * 4.3, -7.6), (side * 4.2, -9.2), (side * 1.5, -8.6)], 0.02, 0.11, skin)
        tube(b, pt, "engine", side * 0.92, -0.02, [(-4.0, 0.70), (-7.6, 0.66)], skin, 14)
        nozzle_round(b, pt, mats, "nozzle", side * 0.92, -0.02, -7.5, -9.3, 0.58)
    fins = []
    for side in (1.0, -1.0):
        fins.append(fin(b, pt, "fin", side * 1.55, 0.35, [(0.35, -5.0, -8.4), (3.35, -7.3, -8.7)], 0.05, skin, cant=0.04, side=side))
    logo_on_fins(b, kit, fins, 1.2)
    nav_lights(b, pt, mats, [(6.55, -2.7, 0.30), (-6.55, -2.7, 0.30)])
    gear(b, pt, mats, 6.2, -0.6, 1.35, 1.9)
    NOZZLES["f15_eagle"] = [(0.92, -9.3, -0.02, 0.58)]
    HARDPOINTS["f15_eagle"] = [(4.3, -2.6, -0.31), (2.9, -1.6, -0.34), (4.3, -2.6, -0.31), (2.9, -1.6, -0.34)]
    return b


def build_f16(kit):
    b = kit.Builder("f16_falcon")
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["grey"]
    fuselage(b, pt, "body", [
        (7.6, 0, 0.0, 0.04, 0.04, 0.04), (6.6, 0, 0.0, 0.34, 0.30, 0.26), (5.2, 0, 0.05, 0.58, 0.52, 0.40),
        (3.4, 0, 0.05, 0.72, 0.58, 0.46), (1.0, 0, 0.0, 0.80, 0.52, 0.48), (-2.5, 0, 0.0, 0.78, 0.48, 0.46),
        (-5.6, 0, 0.0, 0.66, 0.42, 0.42),
    ], skin, n=16, sharp=2.3)
    canopy(b, pt, mats, 5.6, 2.6, 0.50, 0.50, 0.58)
    # Ventral chin intake.
    duct(b, pt, "chin_intake", 0.0, -0.62, [(4.6, 0.46, 0.34), (2.4, 0.52, 0.40), (-1.5, 0.50, 0.36)], skin, 14, 3.0)
    mouth(b, pt, 0.0, -0.62, 4.62, 0.38, 0.27, mats["intake"], 14, 3.0)
    for side in (1.0, -1.0):
        # Leading-edge strake blended into the wing.
        plate(b, pt, "strake", [(side * 0.55, 4.4), (side * 1.25, 1.2), (side * 1.25, -0.6), (side * 0.6, 0.4)], 0.02, 0.10, skin)
        wing(b, pt, "wing", [(side * 1.1, 0.0, 1.3, -3.6, 0.055), (side * 3.0, 0.02, -0.9, -3.75, 0.04),
                         (side * 4.75, 0.04, -2.9, -3.95, 0.025)], skin, spans=2)
        rail(b, pt, mats, side * 4.86, -3.45, 0.02)
        for px, ps in ((2.3, -1.9), (3.5, -2.5)):
            pylon(b, pt, mats, side * px, ps, -0.02, -0.40, 1.4)
        plate(b, pt, "stab", [(side * 0.7, -4.4), (side * 2.75, -6.0), (side * 2.65, -7.1), (side * 0.7, -6.6)], 0.0, 0.09, skin)
        ventral(b, pt, "ventral", side * 0.42, -0.42, [(-0.95, -5.0, -6.4), (-0.42, -4.4, -6.6)], skin, cant=0.45, side=side)
        nozzle_round(b, pt, mats, "nozzle", 0.0, 0.0, -5.4, -7.25, 0.56)
    fins = [fin(b, pt, "fin", 0.0, 0.35, [(0.35, -3.6, -6.4), (2.75, -5.9, -6.8)], 0.05, skin)]
    logo_on_fins(b, kit, fins, 1.0)
    nav_lights(b, pt, mats, [(4.75, -2.9, 0.04), (-4.75, -2.9, 0.04)])
    gear(b, pt, mats, 3.6, -0.8, 1.2, 1.7)
    NOZZLES["f16_falcon"] = [(0.0, -7.25, 0.0, 0.56)]
    # Wingtip rails carry the IR missiles; underwing pylons the radar missiles.
    HARDPOINTS["f16_falcon"] = [(5.09, -3.45, -0.14), (5.09, -3.45, -0.14), (3.5, -2.5, -0.52), (2.3, -1.9, -0.52)]
    return b


def build_fa18(kit):
    b = kit.Builder("fa18_hornet")
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["blue_grey"]
    fuselage(b, pt, "body", [
        (8.5, 0, 0.0, 0.04, 0.04, 0.04), (7.4, 0, 0.0, 0.32, 0.30, 0.26), (5.8, 0, 0.05, 0.58, 0.55, 0.40),
        (3.8, 0, 0.05, 0.72, 0.60, 0.46), (1.0, 0, 0.0, 0.80, 0.52, 0.48), (-3.0, 0, 0.0, 0.82, 0.48, 0.46),
        (-6.6, 0, 0.0, 0.74, 0.42, 0.40),
    ], skin, n=16, sharp=2.3)
    plate(b, pt, "deck", [(-1.2, 2.0), (1.2, 2.0), (1.35, -7.2), (-1.35, -7.2)], 0.0, 0.5, skin)
    canopy(b, pt, mats, 6.0, 3.2, 0.52, 0.48, 0.55)
    for side in (1.0, -1.0):
        # Long curved LEX running forward beside the cockpit.
        plate(b, pt, "lex", [(side * 0.55, 5.6), (side * 0.95, 4.2), (side * 1.55, 2.4), (side * 2.05, 0.6),
                             (side * 2.1, -1.2), (side * 0.7, -0.6)], 0.08, 0.12, skin)
        # D-shaped intake under the LEX.
        duct(b, pt, "intake", side * 1.12, -0.48, [(1.9, 0.40, 0.40), (0.2, 0.46, 0.46), (-3.2, 0.48, 0.46)], skin, 12, 4.0)
        mouth(b, pt, side * 1.12, -0.48, 1.92, 0.33, 0.33, mats["intake"], 12, 4.0)
        wing(b, pt, "wing", [(side * 2.0, 0.02, 0.4, -3.9, 0.05), (side * 4.0, 0.04, -1.2, -4.1, 0.04),
                         (side * 5.7, 0.06, -2.6, -4.3, 0.025)], skin, spans=2)
        rail(b, pt, mats, side * 5.8, -3.5, 0.04)
        for px, ps in ((3.0, -2.0), (4.2, -2.6)):
            pylon(b, pt, mats, side * px, ps, 0.0, -0.40, 1.4)
        plate(b, pt, "stab", [(side * 1.2, -5.6), (side * 3.3, -7.2), (side * 3.2, -8.4), (side * 1.2, -8.0)], -0.05, 0.09, skin)
        nozzle_round(b, pt, mats, "nozzle", side * 0.62, -0.02, -6.8, -8.5, 0.46)
    fins = []
    for side in (1.0, -1.0):
        fins.append(fin(b, pt, "fin", side * 0.95, 0.3, [(0.3, -3.6, -6.4), (2.9, -6.0, -7.2)], 0.05, skin, cant=0.35, side=side))
    logo_on_fins(b, kit, fins, 1.0)
    nav_lights(b, pt, mats, [(5.7, -2.6, 0.06), (-5.7, -2.6, 0.06)])
    gear(b, pt, mats, 5.4, -0.8, 1.55, 1.8)
    NOZZLES["fa18_hornet"] = [(0.62, -8.5, -0.02, 0.46)]
    HARDPOINTS["fa18_hornet"] = [(6.03, -3.5, -0.12), (6.03, -3.5, -0.12), (4.2, -2.6, -0.52), (3.0, -2.0, -0.52)]
    return b


def build_f35(kit):
    b = kit.Builder("f35_lightning")
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["stealth"]
    fuselage(b, pt, "body", [
        (7.8, 0, 0.0, 0.04, 0.03, 0.03), (6.6, 0, 0.0, 0.42, 0.30, 0.20), (5.0, 0, 0.05, 0.85, 0.55, 0.30),
        (3.2, 0, 0.05, 1.20, 0.62, 0.36), (1.0, 0, 0.0, 1.45, 0.55, 0.40), (-2.5, 0, 0.0, 1.50, 0.50, 0.40),
        (-5.5, 0, 0.0, 1.25, 0.42, 0.34), (-7.0, 0, 0.0, 0.80, 0.34, 0.28),
    ], skin, n=16, sharp=4.2)
    canopy(b, pt, mats, 5.4, 2.6, 0.52, 0.50, 0.52)
    for side in (1.0, -1.0):
        # Angular DSI intake with its bump.
        duct(b, pt, "intake", side * 1.12, -0.22, [(3.6, 0.40, 0.42), (1.6, 0.50, 0.48), (-1.5, 0.52, 0.46)], skin, 10, 8.0)
        mouth(b, pt, side * 1.12, -0.22, 3.62, 0.32, 0.34, mats["intake"], 10, 8.0)
        b.sphere("dsi_bump", pt(side * 0.78, 3.0, -0.2), (0.16, 0.55, 0.30), skin, 8, 5)
        wing(b, pt, "wing", [(side * 1.4, -0.02, 2.4, -4.2, 0.05), (side * 3.6, 0.0, -0.4, -4.4, 0.035),
                         (side * 5.35, 0.02, -2.6, -4.6, 0.02)], skin, spans=2)
        plate(b, pt, "stab", [(side * 1.1, -5.0), (side * 3.4, -6.6), (side * 3.2, -7.9), (side * 1.0, -7.5)], 0.0, 0.08, skin)
    nozzle_round(b, pt, mats, "nozzle", 0.0, -0.02, -6.4, -7.9, 0.56, serrated=True)
    fins = []
    for side in (1.0, -1.0):
        fins.append(fin(b, pt, "fin", side * 1.05, 0.3, [(0.3, -4.2, -7.0), (2.35, -6.2, -7.4)], 0.05, skin, cant=0.44, side=side))
    logo_on_fins(b, kit, fins, 0.9)
    nav_lights(b, pt, mats, [(5.35, -2.6, 0.02), (-5.35, -2.6, 0.02)])
    gear(b, pt, mats, 4.8, -0.6, 1.6, 1.7)
    NOZZLES["f35_lightning"] = [(0.0, -7.9, -0.02, 0.56)]
    # Weapons are carried in internal bays.
    HARDPOINTS["f35_lightning"] = []
    return b


def build_a10(kit):
    b = kit.Builder("a10_warthog")
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["grey_dark"]
    fuselage(b, pt, "body", [
        (8.2, 0, -0.1, 0.05, 0.05, 0.05), (7.2, 0, -0.05, 0.42, 0.36, 0.40), (5.8, 0, 0.05, 0.66, 0.62, 0.55),
        (4.0, 0, 0.05, 0.78, 0.70, 0.60), (1.0, 0, 0.0, 0.82, 0.62, 0.62), (-3.0, 0, 0.0, 0.78, 0.58, 0.58),
        (-6.5, 0, 0.05, 0.60, 0.50, 0.45), (-8.0, 0, 0.1, 0.30, 0.30, 0.25),
    ], skin, n=16, sharp=2.4)
    canopy(b, pt, mats, 6.0, 3.4, 0.62, 0.50, 0.55)
    # GAU-8 barrel under the nose, slightly to one side.
    tube(b, pt, "gun", -0.12, -0.55, [(8.7, 0.06), (7.0, 0.09)], mats["dark_metal"], 8)
    for side in (1.0, -1.0):
        # Straight low wing with drooped tip.
        wing(b, pt, "wing", [(side * 0.8, -0.55, 1.6, -2.4, 0.09), (side * 5.6, -0.55, 1.3, -2.2, 0.07),
                         (side * 8.3, -0.55, 1.1, -1.9, 0.05), (side * 8.75, -1.05, 1.0, -1.8, 0.04)], skin, spans=2)
        for px, ps in ((2.4, -0.4), (3.8, -0.4), (5.2, -0.4)):
            pylon(b, pt, mats, side * px, ps, -0.64, -1.02, 1.5)
        # High rear turbofan nacelle.
        tube(b, pt, "nacelle", side * 1.55, 0.95, [(-2.2, 0.72), (-3.0, 0.80), (-6.2, 0.78), (-6.8, 0.66)], skin, 14)
        mouth(b, pt, side * 1.55, 0.95, -2.18, 0.60, 0.60, mats["intake"], 14, 2.0)
        nozzle_round(b, pt, mats, "nozzle", side * 1.55, 0.95, -6.6, -7.3, 0.56)
        b.rod("pylon_engine", pt(side * 1.2, -4.4, 0.3), pt(side * 1.5, -4.4, 0.9), 0.16, skin, 6)
    # H-tail.
    plate(b, pt, "stab", [(-3.1, -6.6), (3.1, -6.6), (3.1, -8.3), (-3.1, -8.3)], 0.25, 0.12, skin)
    fins = []
    for side in (1.0, -1.0):
        fins.append(fin(b, pt, "fin", side * 3.0, 0.25, [(0.25, -6.4, -8.3), (2.45, -7.3, -8.4)], 0.05, skin, cant=0.0, side=side))
    logo_on_fins(b, kit, fins, 0.9)
    nav_lights(b, pt, mats, [(8.75, 1.0, -1.05), (-8.75, 1.0, -1.05)])
    gear(b, pt, mats, 5.6, -0.6, 2.6, 1.9, nose_track=-0.25)
    NOZZLES["a10_warthog"] = [(1.55, -7.3, 0.95, 0.56)]
    HARDPOINTS["a10_warthog"] = [(5.2, -0.4, -1.14), (3.8, -0.4, -1.14), (5.2, -0.4, -1.14), (2.4, -0.4, -1.14)]
    return b


def build_mig29(kit):
    b = kit.Builder("mig29_fulcrum")
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["grey"]
    fuselage(b, pt, "body", [
        (8.7, 0, -0.05, 0.04, 0.04, 0.03), (7.4, 0, 0.0, 0.34, 0.28, 0.24), (5.6, 0, 0.05, 0.62, 0.52, 0.36),
        (3.6, 0, 0.05, 0.95, 0.58, 0.36), (1.0, 0, 0.0, 1.20, 0.50, 0.36), (-2.5, 0, 0.0, 1.25, 0.44, 0.34),
        (-5.5, 0, 0.0, 1.05, 0.36, 0.30),
    ], skin, n=16, sharp=3.0)
    plate(b, pt, "blend", [(-1.9, 3.0), (1.9, 3.0), (2.2, -6.2), (0.0, -7.6), (-2.2, -6.2)], -0.02, 0.40, skin)
    canopy(b, pt, mats, 5.8, 3.0, 0.50, 0.48, 0.50)
    for side in (1.0, -1.0):
        plate(b, pt, "lerx", [(side * 0.6, 5.2), (side * 1.6, 3.0), (side * 2.3, 0.8), (side * 2.3, -0.8), (side * 0.9, 0.6)], 0.04, 0.10, skin)
        # Underslung wedge intake.
        duct(b, pt, "intake", side * 1.05, -0.62, [(2.6, 0.42, 0.40), (0.4, 0.48, 0.46), (-3.0, 0.50, 0.46)], skin, 10, 8.0)
        mouth(b, pt, side * 1.05, -0.62, 2.62, 0.35, 0.33, mats["intake"], 10, 8.0)
        wing(b, pt, "wing", [(side * 2.2, -0.02, 0.8, -4.6, 0.05), (side * 4.0, 0.0, -1.6, -4.8, 0.035),
                         (side * 5.65, 0.02, -3.4, -5.0, 0.022)], skin, spans=2)
        for px, ps in ((3.1, -2.4), (4.3, -3.2)):
            pylon(b, pt, mats, side * px, ps, -0.05, -0.42, 1.4)
        tube(b, pt, "nacelle", side * 1.15, -0.30, [(-2.5, 0.62), (-6.2, 0.66), (-7.2, 0.60)], skin, 14)
        nozzle_round(b, pt, mats, "nozzle", side * 1.15, -0.30, -7.0, -8.2, 0.54)
        plate(b, pt, "stab", [(side * 1.6, -5.6), (side * 3.7, -7.2), (side * 3.6, -8.4), (side * 1.5, -8.0)], -0.05, 0.09, skin)
    # Central tail stinger.
    tube(b, pt, "stinger", 0.0, -0.05, [(-6.0, 0.30), (-8.6, 0.10)], skin, 10)
    fins = []
    for side in (1.0, -1.0):
        fins.append(fin(b, pt, "fin", side * 1.55, 0.2, [(0.2, -3.8, -6.8), (2.55, -6.2, -7.4)], 0.05, skin, cant=0.12, side=side))
    logo_on_fins(b, kit, fins, 0.9)
    nav_lights(b, pt, mats, [(5.65, -3.4, 0.02), (-5.65, -3.4, 0.02)])
    gear(b, pt, mats, 5.4, -0.6, 1.55, 1.8)
    NOZZLES["mig29_fulcrum"] = [(1.15, -8.2, -0.30, 0.54)]
    HARDPOINTS["mig29_fulcrum"] = [(4.3, -3.2, -0.54), (3.1, -2.4, -0.54), (4.3, -3.2, -0.54), (3.1, -2.4, -0.54)]
    return b


def build_su35(kit):
    b = kit.Builder("su35_flanker")
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["blue_grey"]
    fuselage(b, pt, "body", [
        (11.0, 0, -0.22, 0.04, 0.04, 0.03), (9.6, 0, -0.16, 0.36, 0.28, 0.24), (7.8, 0, -0.05, 0.64, 0.50, 0.36),
        (5.6, 0, 0.05, 0.90, 0.62, 0.40), (3.0, 0, 0.05, 1.20, 0.58, 0.38), (0.0, 0, 0.0, 1.40, 0.50, 0.36),
        (-4.0, 0, 0.0, 1.40, 0.44, 0.34), (-7.0, 0, 0.0, 1.15, 0.36, 0.30),
    ], skin, n=16, sharp=3.0)
    plate(b, pt, "blend", [(-2.3, 3.6), (2.3, 3.6), (2.6, -7.6), (0.0, -9.6), (-2.6, -7.6)], -0.02, 0.42, skin)
    canopy(b, pt, mats, 7.6, 4.4, 0.52, 0.52, 0.55)
    for side in (1.0, -1.0):
        plate(b, pt, "lerx", [(side * 0.7, 6.6), (side * 1.8, 4.0), (side * 2.7, 1.4), (side * 2.7, -0.6), (side * 1.0, 0.8)], 0.04, 0.10, skin)
        duct(b, pt, "intake", side * 1.25, -0.70, [(3.4, 0.50, 0.46), (0.6, 0.56, 0.52), (-3.4, 0.58, 0.52)], skin, 10, 9.0)
        mouth(b, pt, side * 1.25, -0.70, 3.42, 0.42, 0.38, mats["intake"], 10, 9.0)
        wing(b, pt, "wing", [(side * 2.6, -0.02, 1.4, -5.8, 0.055), (side * 5.0, 0.0, -1.8, -6.0, 0.04),
                         (side * 7.1, 0.02, -4.0, -6.2, 0.025)], skin, spans=2)
        rail(b, pt, mats, side * 7.2, -5.1, 0.0)
        for px, ps in ((3.8, -2.8), (5.3, -3.8)):
            pylon(b, pt, mats, side * px, ps, -0.05, -0.44, 1.6)
        tube(b, pt, "nacelle", side * 1.35, -0.32, [(-2.5, 0.72), (-7.4, 0.76), (-8.6, 0.68)], skin, 14)
        nozzle_round(b, pt, mats, "nozzle", side * 1.35, -0.32, -8.4, -9.8, 0.62)
        plate(b, pt, "stab", [(side * 1.9, -6.8), (side * 4.6, -8.6), (side * 4.5, -10.0), (side * 1.8, -9.6)], -0.05, 0.10, skin)
    # Long central radar sting between the nozzles.
    tube(b, pt, "sting", 0.0, -0.05, [(-7.4, 0.36), (-10.4, 0.16), (-11.0, 0.05)], skin, 10)
    fins = []
    for side in (1.0, -1.0):
        fins.append(fin(b, pt, "fin", side * 1.85, 0.25, [(0.25, -4.6, -8.2), (3.25, -7.4, -8.8)], 0.05, skin, cant=0.05, side=side))
    logo_on_fins(b, kit, fins, 1.1)
    nav_lights(b, pt, mats, [(7.1, -4.0, 0.02), (-7.1, -4.0, 0.02)])
    gear(b, pt, mats, 6.6, -0.8, 2.1, 2.0)
    NOZZLES["su35_flanker"] = [(1.35, -9.8, -0.32, 0.62)]
    HARDPOINTS["su35_flanker"] = [(7.43, -5.1, -0.16), (7.43, -5.1, -0.16), (5.3, -3.8, -0.56), (3.8, -2.8, -0.56)]
    return b


def build_rafale(kit):
    b = kit.Builder("rafale")
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["grey"]
    fuselage(b, pt, "body", [
        (7.7, 0, -0.05, 0.04, 0.04, 0.03), (6.6, 0, 0.0, 0.32, 0.28, 0.24), (5.0, 0, 0.05, 0.56, 0.52, 0.36),
        (3.2, 0, 0.05, 0.74, 0.58, 0.42), (1.0, 0, 0.0, 0.86, 0.52, 0.44), (-2.5, 0, 0.0, 0.88, 0.46, 0.42),
        (-5.8, 0, 0.0, 0.76, 0.40, 0.38),
    ], skin, n=16, sharp=2.6)
    canopy(b, pt, mats, 5.6, 2.8, 0.50, 0.46, 0.52)
    for side in (1.0, -1.0):
        # Close-coupled canard just behind the cockpit.
        plate(b, pt, "canard", [(side * 0.7, 3.4), (side * 2.1, 2.2), (side * 2.0, 1.5), (side * 0.7, 1.9)], 0.42, 0.07, skin)
        # Semi-conformal oval intake under the canopy side.
        duct(b, pt, "intake", side * 0.92, -0.50, [(3.0, 0.34, 0.30), (1.2, 0.40, 0.34), (-1.6, 0.40, 0.34)], skin, 12, 2.4)
        mouth(b, pt, side * 0.92, -0.50, 3.02, 0.27, 0.24, mats["intake"], 12, 2.4)
        # Compound delta.
        wing(b, pt, "wing", [(side * 0.85, -0.02, 2.6, -5.4, 0.05), (side * 3.0, 0.0, -0.4, -5.5, 0.035),
                         (side * 5.4, 0.02, -3.4, -5.6, 0.02)], skin, spans=2)
        rail(b, pt, mats, side * 5.5, -4.5, 0.0)
        for px, ps in ((2.4, -2.4), (3.6, -3.2)):
            pylon(b, pt, mats, side * px, ps, -0.05, -0.42, 1.4)
        nozzle_round(b, pt, mats, "nozzle", side * 0.55, -0.02, -5.8, -7.4, 0.44)
    fins = [fin(b, pt, "fin", 0.0, 0.3, [(0.3, -3.4, -6.6), (3.3, -6.0, -7.0)], 0.05, skin)]
    logo_on_fins(b, kit, fins, 1.0)
    nav_lights(b, pt, mats, [(5.4, -3.4, 0.02), (-5.4, -3.4, 0.02)])
    gear(b, pt, mats, 4.6, -0.6, 1.4, 1.7)
    NOZZLES["rafale"] = [(0.55, -7.4, -0.02, 0.44)]
    HARDPOINTS["rafale"] = [(5.73, -4.5, -0.16), (5.73, -4.5, -0.16), (3.6, -3.2, -0.54), (2.4, -2.4, -0.54)]
    return b


def build_typhoon(kit):
    b = kit.Builder("typhoon")
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["grey"]
    fuselage(b, pt, "body", [
        (8.0, 0, 0.0, 0.04, 0.04, 0.03), (6.9, 0, 0.0, 0.34, 0.30, 0.26), (5.4, 0, 0.05, 0.58, 0.52, 0.40),
        (3.6, 0, 0.05, 0.74, 0.56, 0.44), (1.0, 0, 0.0, 0.84, 0.50, 0.46), (-3.0, 0, 0.0, 0.86, 0.46, 0.44),
        (-6.0, 0, 0.0, 0.76, 0.40, 0.38),
    ], skin, n=16, sharp=2.5)
    canopy(b, pt, mats, 5.8, 3.0, 0.50, 0.46, 0.52)
    # Rectangular ventral chin intake split into two ducts.
    duct(b, pt, "chin_intake", 0.0, -0.66, [(4.3, 0.78, 0.32), (2.2, 0.84, 0.36), (-1.2, 0.80, 0.34)], skin, 12, 10.0)
    mouth(b, pt, 0.0, -0.66, 4.32, 0.70, 0.25, mats["intake"], 12, 10.0)
    plate(b, pt, "splitter", [(-0.025, 4.34), (0.025, 4.34), (0.025, 2.6), (-0.025, 2.6)], -0.66, 0.50, skin)
    for side in (1.0, -1.0):
        # Forward nose canard.
        plate(b, pt, "canard", [(side * 0.55, 4.6), (side * 2.3, 3.9), (side * 2.2, 3.3), (side * 0.55, 3.5)], 0.05, 0.07, skin)
        # Straight-edged delta.
        wing(b, pt, "wing", [(side * 0.85, -0.02, 2.2, -5.6, 0.05), (side * 3.2, 0.0, -1.2, -5.7, 0.035),
                         (side * 5.45, 0.02, -4.4, -5.8, 0.02)], skin, spans=2)
        rail(b, pt, mats, side * 5.55, -5.1, 0.0)
        for px, ps in ((2.5, -2.6), (3.7, -3.4)):
            pylon(b, pt, mats, side * px, ps, -0.05, -0.42, 1.4)
        nozzle_round(b, pt, mats, "nozzle", side * 0.52, -0.02, -6.0, -7.6, 0.44)
    fins = [fin(b, pt, "fin", 0.0, 0.3, [(0.3, -3.2, -6.6), (3.4, -5.8, -6.9)], 0.05, skin)]
    logo_on_fins(b, kit, fins, 1.0)
    nav_lights(b, pt, mats, [(5.45, -4.4, 0.02), (-5.45, -4.4, 0.02)])
    gear(b, pt, mats, 3.2, -0.8, 1.6, 1.7)
    NOZZLES["typhoon"] = [(0.52, -7.6, -0.02, 0.44)]
    HARDPOINTS["typhoon"] = [(5.78, -5.1, -0.16), (5.78, -5.1, -0.16), (3.7, -3.4, -0.54), (2.5, -2.6, -0.54)]
    return b


def build_j20(kit):
    b = kit.Builder("j20_mighty_dragon")
    mats = _materials(kit)
    pt = kit.pt
    skin = mats["stealth"]
    fuselage(b, pt, "body", [
        (10.6, 0, 0.0, 0.04, 0.03, 0.03), (9.2, 0, 0.0, 0.40, 0.28, 0.18), (7.4, 0, 0.05, 0.80, 0.50, 0.28),
        (5.2, 0, 0.05, 1.15, 0.60, 0.34), (2.5, 0, 0.0, 1.40, 0.55, 0.38), (-1.0, 0, 0.0, 1.55, 0.50, 0.38),
        (-5.0, 0, 0.0, 1.50, 0.44, 0.34), (-8.0, 0, 0.0, 1.20, 0.36, 0.28),
    ], skin, n=16, sharp=4.2)
    canopy(b, pt, mats, 7.6, 4.4, 0.50, 0.50, 0.52, mats["gold_glass"])
    for side in (1.0, -1.0):
        plate(b, pt, "lerx", [(side * 0.7, 7.0), (side * 1.5, 5.2), (side * 1.9, 3.4), (side * 1.2, 3.6)], 0.06, 0.08, skin)
        # Close-coupled canard.
        plate(b, pt, "canard", [(side * 1.2, 4.6), (side * 3.6, 2.6), (side * 3.5, 1.6), (side * 1.3, 2.6)], 0.08, 0.08, skin)
        duct(b, pt, "intake", side * 1.25, -0.25, [(4.2, 0.42, 0.44), (2.0, 0.52, 0.50), (-1.5, 0.54, 0.48)], skin, 10, 8.0)
        mouth(b, pt, side * 1.25, -0.25, 4.22, 0.34, 0.36, mats["intake"], 10, 8.0)
        b.sphere("dsi_bump", pt(side * 0.86, 3.6, -0.22), (0.16, 0.6, 0.30), skin, 8, 5)
        wing(b, pt, "wing", [(side * 1.5, -0.02, 0.6, -6.6, 0.05), (side * 4.0, 0.0, -2.6, -6.8, 0.035),
                         (side * 6.4, 0.02, -5.4, -7.0, 0.02)], skin, spans=2)
        plate(b, pt, "stab", [(side * 1.4, -6.4), (side * 3.9, -8.2), (side * 3.7, -9.4), (side * 1.3, -8.8)], 0.0, 0.08, skin)
        nozzle_round(b, pt, mats, "nozzle", side * 0.72, -0.04, -8.0, -9.6, 0.52, serrated=True)
        ventral(b, pt, "ventral", side * 1.25, -0.34, [(-1.25, -7.2, -9.0), (-0.34, -6.2, -9.2)], skin, cant=0.40, side=side)
    fins = []
    for side in (1.0, -1.0):
        fins.append(fin(b, pt, "fin", side * 1.45, 0.28, [(0.28, -5.6, -8.6), (2.5, -7.8, -9.0)], 0.05, skin, cant=0.42, side=side))
    logo_on_fins(b, kit, fins, 1.0)
    nav_lights(b, pt, mats, [(6.4, -5.4, 0.02), (-6.4, -5.4, 0.02)])
    gear(b, pt, mats, 6.4, -1.0, 1.7, 1.9)
    NOZZLES["j20_mighty_dragon"] = [(0.72, -9.6, -0.04, 0.52)]
    HARDPOINTS["j20_mighty_dragon"] = []
    return b


NAMES = {
    "f15_eagle": build_f15,
    "f16_falcon": build_f16,
    "fa18_hornet": build_fa18,
    "f35_lightning": build_f35,
    "a10_warthog": build_a10,
    "mig29_fulcrum": build_mig29,
    "su35_flanker": build_su35,
    "rafale": build_rafale,
    "typhoon": build_typhoon,
    "j20_mighty_dragon": build_j20,
}


def models(kit):
    # Three levels like the player jet: full, reduced, and a far silhouette
    # without the landing gear (see reduced() in generate_models). LOD2 nodes
    # are named `<part>__lod2`, which render.rs `level_for` selects below 0.021.
    return {name: ((lambda build=build: build(_Turned(kit))), False, LODS.get(name, ((0.2, 0.1), (0.12, 0.9))))
            for name, build in NAMES.items()}


# (kept share of triangles, smallest part in metres) for LOD1 and LOD2.
LODS = {name: ((0.2, 0.1), (0.12, 0.9)) for name in NAMES}
