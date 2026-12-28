[... earlier output omitted: 1287 lines, 64707 characters dropped from the start ...]
    k.fill([(1.85, 15.35), (4.7, 18.0), (4.7, 18.26), (1.85, 15.65)], edge, 0.9, rough=0.62)
    fuselage_panels(k, 2.6, 17.4, (0.0, 0.42, 0.80, 1.16, 1.52, 1.84), 41)
    wing_panels(k, WING, (0.13, 0.36, 0.57, 0.80), 0.62, 43)
    wing_panels(k, STAB, (0.22, 0.60), 0.70, 47)
    side_panels(k, 2.6, 17.4, (-0.62, -0.30, 0.02, 0.34, 0.62), 53)
    tail_panels(k, TAIL, (0.14, 0.42, 0.70), 0.60, 59)
    # Saw-tooth access doors, as on stealth aircraft.
    k.hatch(0.06, 0.40, 7.55, 8.7, 3)
    k.hatch(0.50, 1.40, 9.5, 11.0, 4)
    k.hatch(0.50, 1.45, 11.9, 13.3, 4)
    k.hatch(0.30, 1.45, 14.0, 15.3, 4)
    # Fibre-glass tail tips, gun port and countermeasure dispensers.
    k.fill([(2.80, 14.4), (3.1, 14.4), (3.1, 17.3), (2.80, 17.3)], (0.30, 0.315, 0.33), 0.95, side=True, rough=0.5)
    k.fill([(1.2, 7.3), (1.32, 7.3), (1.36, 8.3), (1.16, 8.3)], (0.10, 0.10, 0.10), 0.85, both=False)
    k.path([(1.1, 7.2), (1.4, 7.2), (1.4, 8.9), (1.1, 8.9)], closed=True, both=False)
    for i in range(5):
        for j in range(6):
            x, s = 1.50 + 0.055 * i, 15.05 + 0.055 * j
            k.fill([(x, s), (x + 0.042, s), (x + 0.042, s + 0.042), (x, s + 0.042)], (0.17, 0.175, 0.18), 1.0, rough=0.7)
            k.path([(x, s), (x + 0.042, s), (x + 0.042, s + 0.042), (x, s + 0.042)], 0.003, closed=True)
    k.weather(70)
    k.soot(15.2, 18.9, 1.9)
    grey = (0.24, 0.255, 0.275)
    k.star(0.12, 11.6, 0.27, grey, side=True)
    for x, s in ((2.6, 12.55), (3.9, 12.75), (5.2, 13.0)):
        k.text("NO STEP", x, s, 0.055, grey, both=True)
    rng = np.random.default_rng(3)
    for _ in range(70):
        x, s = rng.uniform(0.15, 1.7), rng.uniform(7.6, 16.6)
        for line in range(rng.integers(1, 4)):
            w = rng.uniform(0.05, 0.13)
            k.fill([(x, s + line * 0.022), (x + w, s + line * 0.022), (x + w, s + line * 0.022 + 0.009), (x, s + line * 0.022 + 0.009)], grey, 0.75)
    # Walkway outlines and hoist points.
    k.path([(2.15, 9.6), (3.2, 10.6), (3.2, 12.9), (2.15, 13.2)], 0.008, closed=True, depth=0, shade=0.62)
    for x, s in ((0.95, 9.3), (0.95, 13.6), (2.4, 11.0), (5.3, 12.6)):
        k.ring(x, s, 0.045, grey)
    return k


def radome_details(b, length, width, top, bottom, z0, z1, mats):
    """Lightning diverter strips along the radome, and its attachment ring."""

    def at(s, angle, lift):
        r = max(ogive(length, 1.0, s), 0.012)
        z = z0 + (z1 - z0) * (s / length) ** 1.6
        c, d = math.cos(angle), math.sin(angle)
        n = np.array((c / width, 0, d / (top if d > 0 else bottom)))
        n /= np.linalg.norm(n)
        p = np.array(pt(width * r * c, s, z + (top if d > 0 else bottom) * r * d))
        return p + n * lift, n

    for k in range(8):
        angle = TAU * (k + 0.5) / 8
        stations = np.linspace(0.42, length - 0.06, 26)
        points, normals = zip(*(at(s, angle, 0.0005) for s in stations))
        sculpt_kit.ribbon(b, "diverter", points, normals, 0.011, mats["steel"], thickness=0.0035)
    ring = [at(length - 0.01, a, 0.0015)[0] for a in np.linspace(0, TAU, 97)[:-1]]
    b.loft("ring", [[tuple(p + np.array((0, d, 0))) for p in ring] for d in (-0.012, 0.012)], mats["steel"], (False, False))


def pylon(b, x, s, mats, skin, radius):
    """Pylon with a twin adapter and two LAU-128 class rail launchers."""
    rings = []
    for t in np.linspace(0, 1, 19):
        w = 0.062 * max(math.sin(math.pi * t**0.6), 0.03) ** 0.6
        low, high = -0.50, -0.05
        f = 0.55 * (1 - high / -0.5)
        rings.append([pt(x + sx * w, s + 0.35 + 2.3 * t + sweep, z) for sx, z, sweep in (
            (-1, high, -0.0), (-1, low, 0.22), (1, low, 0.22), (1, high, -0.0))])
    b.loft("pylon", rings, skin, angle=40)
    b.box("adapter", pt(x, s + 1.55, -0.535), (0.42, 1.15, 0.055), skin, bevel=0.018)
    for side in (-1, 1):
        cx = x + side * 0.18
        top, low = -0.555, -0.72 + radius + 0.022
        beam = []
        for ds, k in ((-0.05, 0.35), (0.05, 0.9), (0.25, 1.0), (2.45, 1.0), (2.60, 0.8), (2.68, 0.35)):
            mid, half = (top + low) / 2, (top - low) / 2 * k
            beam.append([pt(cx + sx * 0.036 * (0.6 + 0.4 * k), s + ds + 0.15, mid + sz * half) for sx, sz in (
                (-1, -0.55), (-0.55, -1), (0.55, -1), (1, -0.55), (1, 0.55), (0.55, 1), (-0.55, 1), (-1, 0.55))])
        b.loft("rail", beam, mats["launcher"], angle=30)
        for sx in (-1, 1):
            b.box("lip", pt(cx + sx * 0.026, s + 1.50, low - 0.010), (0.012, 2.2, 0.024), mats["launcher"], bevel=0.003)
        for ds in (0.45, 1.05, 1.75, 2.35):
            b.box("bolt", pt(cx, s + ds, (top + low) / 2), (0.080, 0.05, 0.03), mats["steel"], bevel=0.004)
        b.box("umbilical", pt(cx + side * 0.03, s + 0.95, low + 0.012), (0.03, 0.10, 0.028), mats["dark"], bevel=0.006)


def build_player():
    b = Builder("player_jet")
    mats = common_materials()
    skin = material("skin", (0.4, 0.4, 0.4), 0.4, 0.45, images=paint_player().images("player"))
    glass = material("glass", (0.055, 0.048, 0.034), 0.0, 0.02, alpha=0.16)
    # Openings: cockpit, nose bay, main bays; the last two are door panels.
    patches = fuselage(b, "body", nose_rows(2.4, 0.66, 0.44, 0.40, -0.13, -0.03) + [
        (3.2, 0.83, 0.53, 0.50, 0.0, 2.2, 2.6),
        (4.8, 1.02, 0.60, 0.62, 0.02, 2.2, 3.0),
        (6.4, 1.22, 0.72, 0.72, 0.02, 2.4, 4.0),
        (8.0, 1.70, 0.82, 0.80, 0.0, 2.6, 6.0),
        (10.5, 1.92, 0.84, 0.82, 0.0, 3.0, 7.0),
        (13.5, 1.92, 0.76, 0.74, 0.02, 3.4, 6.0),
        (15.6, 1.86, 0.62, 0.60, 0.05, 4.0, 5.0),
        (17.2, 1.76, 0.40, 0.38, 0.08, 4.5, 4.5),
    ], skin, [
        (3.65, 5.95, 64, 116),
        (2.80, 4.80, 252, 288),
        (10.08, 11.22, 281, 327),
        (10.08, 11.22, 213, 259),
        (10.08, 11.22, 281, 298),
        (10.08, 11.22, 242, 259),
    ], (2.4, mats["radome"]))
    radome_details(b, 2.4, 0.66, 0.44, 0.40, -0.13, -0.03, mats)
    for side in (1, -1):
        intake(b, f"intake{side}", side,
               (6.1, [(1.0, 0.36), (1.92, 0.18), (1.72, -0.80), (1.02, -0.74)]),
               (12.0, [(0.9, 0.36), (1.90, 0.2), (1.78, -0.74), (0.9, -0.74)]),
               skin, mats["dark"], 0.75, (10.08, 11.22))
        b.lathe(f"nacelle{side}", [(12.8, 0.55), (14.5, 0.78), (16.4, 0.8), (17.5, 0.74)], (side * 0.95, 0.06), skin, 36)
        with b.group(f"nozzle_{'R' if side > 0 else 'L'}", pt(side * 0.95, 17.5, 0.06), (1, 0, 0)):
            nozzle(b, f"nozzle{side}", side * 0.95, 0.06, 18.05, 0.66, mats["petal"], mats["hot"])
    flapped(b, "wing", WING, 2.05, 6.2, 0.80, skin, "flap")
    flapped(b, "tail", TAIL, 1.78, 2.88, 0.70, skin, "rudder")
    for side, tag in ((1, "R"), (-1, "L")):
        with b.group(f"stab_{tag}", pt(side * 1.8, 17.35, 0.02), (1, 0, 0)):
            b.surface("stab", [(side * x, *rest) for x, *rest in STAB], skin)
            b.rod("spindle", pt(side * 1.62, 17.35, 0.02), pt(side * 1.95, 17.35, 0.02), 0.10, mats["metal"], 20)
    mats["skin"] = skin
    landing_gear(b, mats, patches[1:4], patches[4:6])
    canopy(b, [
        (2.75, 0.04, 0.02, 0.40), (3.4, 0.36, 0.36, 0.44), (4.3, 0.52, 0.72, 0.46),
        (5.2, 0.54, 0.80, 0.47), (6.2, 0.44, 0.58, 0.55), (7.2, 0.08, 0.12, 0.72),
    ], glass, mats["rubber"])
    crew(b, 4.75, 0.56, mats, patches[0])
    for side in (1, -1):
        for x in (3.0, 4.7):
            s = 9.4 + (x - 3.0) * 0.8
            pylon(b, side * x, s, mats, skin, 0.0635 if x > 4 else 0.089)
    b.box("gun", pt(1.26, 7.75, 0.66), (0.16, 0.9, 0.12), mats["dark"], bevel=0.03)
    b.lathe("pitot", [(-0.62, 0.006), (-0.30, 0.0095), (-0.28, 0.014), (0.03, 0.020), (0.05, 0.032)], (0, -0.13), mats["steel"], 16, (True, False))
    # Antennas, air-data probes, formation lights and tail-tip fairings.
    for side in (1, -1):
        # Angle-of-attack vane and an L-shaped air-data probe behind the radome.
        b.rod("vanehub", pt(side * 0.655, 2.62, -0.10), pt(side * 0.705, 2.62, -0.11), 0.034, mats["steel"], 20)
        b.box("vane", pt(side * 0.72, 2.70, -0.112), (0.012, 0.15, 0.036), mats["dark"], (0, 0, 0), 0.004)
        b.rod("probe", pt(side * 0.60, 2.58, -0.27), pt(side * 0.72, 2.52, -0.31), 0.013, mats["steel"], 12)
        b.rod("probe", pt(side * 0.72, 2.52, -0.31), pt(side * 0.725, 2.26, -0.31), 0.011, mats["steel"], 12, 0.7)
        b.box("strip", pt(side * 0.985, 4.75, 0.06), (0.012, 0.75, 0.07), mats["formation"], (0, 0, side * -0.09), 0.004)
        b.sphere("navlight", pt(side * 6.80, 12.42, -0.07), (0.035, 0.12, 0.03), mats["nav_green" if side > 0 else "nav_red"], 12, 8)
        # Fairings over the flap, aileron, rudder and stabilator hinges.
        for x in (2.55, 3.75, 4.95, 5.9):
            q = interpolate(WING, x)
            hinge_s = q[2] + 0.80 * (q[3] - q[2])
            canoe(b, side * x, hinge_s - 0.62, hinge_s + 0.34, q[1] - 0.045, 0.115, 0.17, skin)
        canoe(b, side * 1.80, 15.0, 17.9, 0.02, 0.24, 0.27, skin)
        for f in (0.25, 0.75):
            q = interpolate(TAIL, 1.78 + 1.10 * f)
            hinge_s = q[2] + 0.70 * (q[3] - q[2])
            canoe(b, side * (q[0] + 0.035), hinge_s - 0.20, hinge_s + 0.13, q[1], 0.05, 0.075, skin)
        # Static wicks on the trailing edges.
        for x in (5.3, 5.8, 6.3):
            q = interpolate(WING, x)
            b.rod("wick", pt(side * x, q[3] - 0.01, q[1]), pt(side * x, q[3] + 0.13, q[1]), 0.004, mats["dark"], 6, 0.4)
        for x in (3.5, 4.1):
            q = interpolate(STAB, x)
            b.rod("wick", pt(side * x, q[3] - 0.01, q[1]), pt(side * x, q[3] + 0.12, q[1]), 0.004, mats["dark"], 6, 0.4)
    paint = mats["decal"]
    for side in (1, -1):
        # Reading direction: towards the nose on the right, aft on the left.
        lean = math.atan2(2.25, 1.13)
        up = Vector((side * math.cos(lean), 0, math.sin(lean)))
        q = interpolate([(1.62, 0.25, 12.4, 16.9, 0.045), (2.75, 2.5, 14.55, 17.05, 0.04)], 2.3)
        s = q[2] + 0.42 * (q[3] - q[2])
        out = Vector((side * math.sin(lean), 0, -math.cos(lean)))
        base = Vector(pt(side * q[0], s, q[1])) + out * (0.021 * (q[3] - q[2]) + 0.004)
        b.lettering("AD 001", base - up * 0.62, Vector((0, side, 0)), up, 0.24, paint)
    # The emblem of CiaNet: a flag on both faces of the fins, the name on the
    # nose and on the wings.
    inks = brand.inks(sys.modules[__name__])
    fins = brand.surface_of([p for p in b.parts if p.name.startswith(("tail", "rudder"))])
    for side in (1, -1):
        lean = math.atan2(2.25, 1.13)
        up = Vector((side * math.cos(lean), 0, math.sin(lean)))
        q = interpolate(TAIL, 2.28)
        middle = Vector(pt(side * q[0], q[2] + 0.37 * (q[3] - q[2]), q[1]))
        for way in (side, -side):
            brand.banner(b, inks, brand.onto(fins, middle, (0, way, 0), up, 0.5), 0.47)
    body = brand.surface_of([p for p in b.parts if p.name.startswith("body")])
    for side in (1, -1):
        brand.title(b, inks, brand.onto(body, pt(side * 0.6, 4.72, -0.26), (0, side, 0), (0, 0, 1), 2.0), 0.32, lift=0.007, step=0.06)
    wings = brand.surface_of([p for p in b.parts if p.name.startswith("wing")])
    for side in (1, -1):
        brand.title(b, inks, brand.onto(wings, pt(side * 3.95, 11.15, 0.1), (1, 0, 0), (0, 1, 0), 2.0), 0.62, lift=0.009, step=0.1)
    b.box("blade", pt(0, 8.4, 0.92), (0.025, 0.34, 0.2), skin, (0.35, 0, 0), 0.008)
    b.box("blade", pt(0, 7.6, -0.92), (0.025, 0.3, 0.18), skin, (-0.35, 0, 0), 0.008)
    return b


def paint_bandit():
    k = Skin(SKIN_SIZE, 21, [(0.47, 0.545, 0.60), (0.325, 0.39, 0.45), (0.205, 0.245, 0.29)], True)
    fuselage_panels(k, 1.9, 18.6, (0.0, 0.42, 0.78, 1.12, 1.45, 1.80), 81)
    wing_panels(k, BANDIT_WING, (0.12, 0.34, 0.56, 0.78), 0.70, 83)
    wing_panels(k, BANDIT_STAB, (0.25, 0.62), 0.70, 87)
    side_panels(k, 1.9, 18.6, (-0.70, -0.36, -0.02, 0.32, 0.60), 89)
    tail_panels(k, BANDIT_TAIL, (0.16, 0.46, 0.74), 0.60, 91)
    k.fill([(2.95, 15.0), (3.35, 15.0), (3.35, 18.9), (2.95, 18.9)], (0.50, 0.14, 0.11), 0.9, side=True)
    k.weather(210)
    k.soot(16.2, 20.4, 2.0)
    k.star(5.0, 13.3, 0.48, (0.52, 0.12, 0.09))
    k.star(2.0, 16.8, 0.36, (0.52, 0.12, 0.09), side=True)
    return k


def build_bandit():
    b = Builder("bandit_jet")
    mats = common_materials()
    skin = material("skin", (0.4, 0.4, 0.4), 0.3, 0.5, images=paint_bandit().images("bandit"))
    glass = material("glass", (0.045, 0.055, 0.060), 0.0, 0.02, alpha=0.18)
    patches = fuselage(b, "body", nose_rows(1.9, 0.53, 0.50, 0.47, -0.38, -0.17) + [
        (2.7, 0.64, 0.59, 0.57, -0.09, 2.8, 2.8),
        (4.2, 0.76, 0.68, 0.72, 0.05, 2.8, 2.8),
        (6.0, 0.88, 0.80, 0.70, 0.18, 2.6, 2.8),
        (8.2, 1.15, 0.86, 0.46, 0.25, 2.2, 3.0),
        (11.0, 1.35, 0.72, 0.34, 0.20, 2.2, 3.0),
        (14.5, 1.15, 0.50, 0.30, 0.12, 2.4, 3.0),
        (17.5, 0.62, 0.32, 0.28, 0.06, 2.6, 2.6),
        (20.6, 0.14, 0.13, 0.13, 0.02, 2.2, 2.2),
    ], skin, [(4.55, 6.75, 62, 118)], (1.9, mats["radome"]))
    radome_details(b, 1.9, 0.53, 0.50, 0.47, -0.38, -0.17, mats)
    for side in (1, -1):
        intake(b, f"intake{side}", side,
               (8.0, [(0.72, 0.02), (1.72, 0.02), (1.68, -0.98), (0.76, -0.98)]),
               (13.6, [(0.55, 0.45), (1.85, 0.45), (1.75, -0.66), (0.65, -0.66)]),
               skin, mats["dark"], 0.9)
        b.lathe(f"nacelle{side}", [(11.6, 0.4), (13.2, 0.68), (15.5, 0.76), (18.3, 0.70)], (side * 1.2, -0.1), skin, 36)
        nozzle(b, f"nozzle{side}", side * 1.2, -0.1, 18.9, 0.62, mats["petal"], mats["hot"])
    b.mirrored(b.surface, "wing", BANDIT_WING, skin)
    b.mirrored(b.surface, "tail", BANDIT_TAIL, skin)
    b.mirrored(b.surface, "stab", BANDIT_STAB, skin)
    canopy(b, [
        (3.5, 0.05, 0.02, 0.52), (4.2, 0.36, 0.36, 0.60), (5.0, 0.47, 0.60, 0.68),
        (5.8, 0.47, 0.62, 0.76), (6.8, 0.38, 0.42, 0.86), (7.8, 0.08, 0.1, 1.05),
    ], glass, mats["rubber"])
    crew(b, 5.45, 0.74, mats, patches[0])
    for side in (1, -1):
        for x in (3.3, 5.0):
            s = 11.0 + (x - 3.3) * 0.8
            b.box("pylon", pt(side * x, s + 1.4, -0.18), (0.11, 2.2, 0.44), skin, bevel=0.03)
            missile_mesh(b, "store", (side * x, -0.56), s - 0.3, 3.1, 0.085, mats["helmet"], mats["dark"], 14)
    b.lathe("pitot", [(-0.9, 0.008), (0.05, 0.022)], (0, -0.38), mats["metal"], 8, (True, False))
    return b


def missile_mesh(b, name, centre, s0, length, radius, body, tip, n=24,
                 fins=((0.42, 0.36, 2.4, 0.26), (0.86, 0.40, 2.5, 0.22))):
    """Ogive nose, body tube and two sets of cruciform fins."""
    cx, cz = centre
    ogive = [(s0 + 4.2 * radius * t, radius * math.sin(math.pi / 2 * t) ** 0.8) for t in (0.0, 0.08, 0.2, 0.4, 0.65)]
    b.lathe(f"{name}_seeker", ogive, centre, tip, n)
    b.lathe(f"{name}_tube", [
        ogive[-1], (s0 + 4.6 * radius, radius), (s0 + length * 0.36, radius), (s0 + length * 0.362, radius * 1.04),
        (s0 + length * 0.372, radius * 1.04), (s0 + length * 0.374, radius), (s0 + length, radius), (s0 + length, radius * 0.7),
        (s0 + length - 0.15, radius * 0.55),
    ], centre, body, n, (False, True), 30)
    for lead, chord, span, sweep in fins:
        for k in range(4):
            a = TAU * (k + 0.5) / 4
            dx, dz = math.cos(a), math.sin(a)
            tx, tz = -dz * 0.007, dx * 0.007
            s = s0 + length * lead
            r0, r1 = radius * 0.9, radius * (1 + span)
            rows = []
            for r, front, back in ((r0, s, s + chord), (r1, s + sweep, s + chord * 0.96)):
                x, z = cx + dx * r, cz + dz * r
                mid = (front + back) / 2
                rows += [pt(x, front, z), pt(x + tx, mid, z + tz), pt(x, back, z), pt(x - tx, mid, z - tz)]
            faces = [(0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7), (4, 5, 6, 7)]
            b.mesh(f"{name}_fin", rows, faces, body, 10)


def build_missile():
    """Short-range infrared missile: glass seeker, small canards, tail fins."""
    b = Builder("missile")
    grey = material("body", (0.52, 0.54, 0.55), 0.15, 0.45)
    dark = material("seeker", (0.02, 0.022, 0.03), 0.4, 0.06)
    steel = material("steel", (0.45, 0.44, 0.42), 0.95, 0.3)
    missile_mesh(b, "missile", (0, 0), CG - 1.5, 3.02, 0.0635, grey, dark, 32,
                 ((0.17, 0.16, 1.7, 0.10), (0.885, 0.30, 2.3, 0.12)))
    for name, colour, at in (("band_yellow", (0.62, 0.42, 0.05), -0.82), ("band_brown", (0.16, 0.08, 0.03), 0.2)):
        band = material(name, colour, 0.0, 0.5)
        b.lathe("band", [(CG + at, 0.0636), (CG + at, 0.0648), (CG + at + 0.07, 0.0648), (CG + at + 0.07, 0.0636)], (0, 0), band, 32)
    b.lathe("bell", [(CG + 1.40, 0.03), (CG + 1.52, 0.05), (CG + 1.525, 0.056)], (0, 0), steel, 24)
    for z in (0.066,):
        for s in (-0.6, 0.1, 0.95):
            b.box("hanger", pt(0, CG + s, z), (0.05, 0.12, 0.03), steel, bevel=0.005)
    return b


def build_missile_radar():
    """Medium-range radar missile: ogive radome, mid-body wings, tail fins."""
    b = Builder("missile_radar")
    grey = material("body", (0.58, 0.60, 0.61), 0.12, 0.42)
    radome = material("seeker", (0.60, 0.58, 0.52), 0.0, 0.3)
    steel = material("steel", (0.45, 0.44, 0.42), 0.95, 0.3)
    missile_mesh(b, "missile", (0, 0), CG - 1.83, 3.66, 0.089, grey, radome, 36,
                 ((0.47, 0.42, 2.0, 0.34), (0.875, 0.36, 2.55, 0.20)))
    for name, colour, at in (("band_yellow", (0.62, 0.42, 0.05), -0.75), ("band_brown", (0.16, 0.08, 0.03), 0.35)):
        band = material(name, colour, 0.0, 0.5)
        b.lathe("band", [(CG + at, 0.0891), (CG + at, 0.0905), (CG + at + 0.08, 0.0905), (CG + at + 0.08, 0.0891)], (0, 0), band, 36)
    b.lathe("bell", [(CG + 1.7, 0.045), (CG + 1.84, 0.07), (CG + 1.845, 0.076)], (0, 0), steel, 24)
    return b


def tiled_images(name, size, base, variation, bump, seed, seams=0):
    """Seamless tile: colour, roughness and normal for ground and buildings."""
    rng = np.random.default_rng(seed)
    spectrum = np.fft.fft2(rng.normal(size=(size, size)))
    f = np.hypot(np.fft.fftfreq(size)[:, None], np.fft.fftfreq(size)[None]) * size
    layer = lambda low, high: np.real(np.fft.ifft2(spectrum * np.exp(-((f / high) ** 2)) * (1 - np.exp(-((f / low) ** 2)))))
    unit = lambda a: a / max(a.std(), 1e-9)
    broad, fine = unit(layer(1.5, 9)), unit(layer(40, size / 3))
    height = fine * bump
    shade = 1 + variation * (0.6 * broad + 0.5 * fine)
    if seams:
        g = np.arange(size) % (size // seams)
        line = (np.minimum(g, size // seams - g) < size / 700)
        crack = line[:, None] | line[None]
        shade = np.where(crack, 0.55, shade)
        height = np.where(crack, -6 * bump, height)
    albedo = np.clip(np.array(base)[None, None] * shade[..., None], 0, 1)
    rough = np.clip(0.86 + 0.05 * broad, 0.3, 1)
    gy = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) / 2
    gx = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) / 2
    nrm = np.dstack([-gx, -gy, np.ones_like(gx)])
    nrm /= np.linalg.norm(nrm, axis=2, keepdims=True)
    orm = np.dstack([np.ones_like(rough), rough, np.zeros_like(rough)])
    return (to_image(f"{name}_albedo", albedo, True), to_image(f"{name}_orm", orm, False), to_image(f"{name}_normal", nrm * 0.5 + 0.5, False))


# Runway frame: origin at the runway centre on the surface, +Y north.
RUNWAY = (3000.0, 60.0)


PLACES = {
    "hangar": [(440 if k % 2 else 436, y + 30, 0.0) for k, y in enumerate((-330, -190, -50, 90, 230, 370))],
    "tower": [(300, 520, 0.0)],
    "terminal": [(330, 680, 0.0)],
    "tank": [(330 + 26 * (k % 2), -520 - 26 * (k // 2), 0.0) for k in range(4)],
    "truck": [(268, -300, 0.2), (272, -120, 1.4), (236, 60, 0.0), (285, 260, 2.0), (300, 455, 0.6), (318, -500, 1.6), (286, -308, 0.1)],
}


def building_materials():
    colours = {"white": (1.0, 0.92, 0.75), "red": (1.0, 0.05, 0.03)}
    return {
        "wall": material("wall", (0.46, 0.45, 0.42), 0, 0.85),
        "steel": material("roof", (0.30, 0.34, 0.33), 0.35, 0.5),
        "dark": material("dark", (0.03, 0.033, 0.036), 0.2, 0.6),
        "glass": material("tower_glass", (0.03, 0.07, 0.08), 0.7, 0.06),
        "red": material("paint_red", (0.55, 0.05, 0.03), 0, 0.6),
        "white": material("paint_white", (0.70, 0.70, 0.68), 0, 0.65),
        "olive": material("olive", (0.10, 0.115, 0.06), 0, 0.7),
        "concrete": material("concrete", (0.34, 0.335, 0.315), 0, 0.9),
        **{f"lamp_{k}": material(f"lamp_{k}", c, 0, 0.3, emission=c) for k, c in colours.items()},
    }


def build_hangar():
    """Arched hangar: corrugated shell, ribs, sliding doors, vents, interior."""
    b = Builder("hangar")
    m = building_materials()
    w, d, h = 46.0, 58.0, 14.5
    curve = lambda a, k=1.0: (w / 2 * math.cos(a) * k, h * max(math.sin(a), 0) ** 0.8 * k)
    n = 288
    arc = [curve(a, 1 + 0.0035 * math.cos(k * math.pi / 2)) for k, a in enumerate(np.linspace(0, math.pi, n + 1))]
    verts = [(x, y, z) for y in np.linspace(-d / 2, d / 2, 9) for x, z in arc]
    faces = [(j * (n + 1) + k, j * (n + 1) + k + 1, (j + 1) * (n + 1) + k + 1, (j + 1) * (n + 1) + k) for j in range(8) for k in range(n)]
    ob = b.mesh("shell", verts, faces, m["steel"], 80)
    if ob.data.polygons[n // 2].normal.z < 0:
        ob.data.flip_normals()
    inner = [curve(a, 0.985) for a in np.linspace(0, math.pi, 49)]
    ob = b.mesh("lining", [(x, y, z) for y in (-d / 2, d / 2) for x, z in inner], [(k, 49 + k, 50 + k, k + 1) for k in range(48)], m["wall"], 80)
    if ob.data.polygons[24].normal.z > 0:
        ob.data.flip_normals()
    for y in np.linspace(-d / 2, d / 2, 13):
        for r, size in ((1.010, 0.13), (0.965, 0.10)):
            ribs = [curve(a, r) for a in np.linspace(0, math.pi, 25)]
            for p, q in zip(ribs[:-1], ribs[1:]):
                b.rod("rib", (p[0], y, p[1]), (q[0], y, q[1]), size, m["steel"], 6)
    face = [curve(a, 0.99) for a in np.linspace(0, math.pi, 49)]
    y = -d / 2 + 0.3
    door = [(-w * 0.36, 0), (-w * 0.36, h * 0.62), (w * 0.36, h * 0.62), (w * 0.36, 0)]
    b.mesh("gable", [(x, y, z) for x, z in face + door], [tuple(range(53))], m["wall"], 10)
    b.mesh("gable", [(x, d / 2 - 0.3, z) for x, z in face], [tuple(range(49))], m["wall"], 10)
    for side in (-1, 1):
        for k in range(3):
            x, yy = side * (w * 0.355 - 1.5 - k * 0.9), y - 0.35 - 0.3 * k
            b.box("door", (x, yy, h * 0.305), (3.8, 0.22, h * 0.61), m["olive"], bevel=0.03)
            for i in range(6):
                b.box("stile", (x, yy - 0.14, 0.7 + i * 1.6), (3.7, 0.07, 0.12), m["steel"])
        b.box("office", (side * (w / 2 + 2.6), 4, 1.7), (5.0, 16, 3.4), m["wall"], bevel=0.08)
        b.box("officeroof", (side * (w / 2 + 2.6), 4, 3.5), (5.4, 16.4, 0.2), m["steel"], bevel=0.04)
        for k in range(5):
            b.box("window", (side * (w / 2 + 5.12), -2.4 + 3.1 * k, 1.9), (0.06, 1.7, 1.1), m["glass"])
        for yy in (-8, 14):
            b.box("vent", (side * 5.5, yy, h * 0.985), (1.3, 1.3, 1.2), m["steel"], bevel=0.1)
        b.rod("light", (side * w * 0.38, y - 0.2, h * 0.66), (side * w * 0.38, y - 1.0, h * 0.67), 0.05, m["dark"], 6)
        b.box("lamp", (side * w * 0.38, y - 1.1, h * 0.655), (0.7, 0.35, 0.12), m["lamp_white"])
    b.box("track", (0, y - 0.6, h * 0.625), (w * 0.86, 1.2, 0.25), m["steel"], bevel=0.04)
    b.box("floor", (0, 0, 0.06), (w * 0.95, d * 0.97, 0.06), m["concrete"])
    for k in range(4):
        b.box("ceiling", (0, -20 + 13 * k, h * 0.86), (8, 0.4, 0.15), m["lamp_white"])
    for x, yy, zz in ((-15, 18, 1.2), (-12.5, 18, 0.9), (14, 15, 1.4), (15, 4, 0.8)):
        b.box("crate", (x, yy, zz), (2.2, 2.2, 2 * zz), m["olive"], (0, 0, x), 0.06)
    return b


def build_tower():
    """Control tower with a glazed cab, gallery, antennas and offices."""
    b = Builder("tower")
    m = building_materials()
    wall, steel, glass = m["wall"], m["steel"], m["glass"]
    b.box("base", (0, 0, 3.5), (26, 18, 7), wall, bevel=0.2)
    b.box("parapet", (0, 0, 7.2), (26.4, 18.4, 0.5), steel, bevel=0.08)
    for side in (-1, 1):
        for z in (1.9, 4.9):
            for k in range(8):
                b.box("window", (-10.7 + 3.05 * k, side * 9.02, z), (2.1, 0.12, 1.4), glass)
                b.box("sill", (-10.7 + 3.05 * k, side * 9.08, z - 0.78), (2.3, 0.25, 0.1), steel)
    b.box("entry", (0, -9.6, 2.9), (4.2, 1.6, 0.2), steel, bevel=0.04)
    for x, y in ((-8, 4), (-5, 5), (8, 3)):
        b.box("cooler", (x, y, 8.1), (2.2, 1.6, 1.4), steel, bevel=0.08)
    octagon = lambda r, z, n=8: [(r * math.cos(TAU * (k + 0.5) / n), r * math.sin(TAU * (k + 0.5) / n), z) for k in range(n)]
    b.loft("shaft", [octagon(4.2, 6), octagon(3.6, 27), octagon(5.6, 29.5)], wall, angle=20)
    for z in range(10, 27, 4):
        b.box("slot", (0, -4.0 + 0.026 * (z - 6), z), (0.9, 0.3, 1.8), glass)
    b.loft("gallery", [octagon(7.6, 29.5), octagon(7.6, 30.1)], steel, angle=20)
    b.loft("cab", [octagon(5.4, 30.1), octagon(5.4, 31.1)], wall, angle=20)
    b.loft("glazing", [octagon(5.35, 31.1), octagon(6.5, 34.3)], glass, angle=20)
    b.loft("roof", [octagon(7.1, 34.3), octagon(7.1, 34.9), octagon(4.5, 35.6)], steel, angle=20)
    for a, c, d in zip(octagon(5.42, 31.1, 16), octagon(6.57, 34.3, 16), octagon(7.3, 30.1, 16)):
        b.rod("mullion", a, c, 0.07, m["dark"], 6)
        b.rod("rail", d, (d[0], d[1], 31.2), 0.04, steel, 6)
    for z in (30.65, 31.2):
        ring = octagon(7.3, z, 16)
        for a, c in zip(ring, ring[1:] + ring[:1]):
            b.rod("rail", a, c, 0.035, steel, 6)
    for x, y, top in ((0, 0, 43), (-3, 1.5, 39.5), (2.4, -2.6, 40.5), (-1.8, -3, 38.5)):
        b.rod("mast", (x, y, 35), (x, y, top), 0.07, steel, 8, 0.4)
    b.sphere("dome", (2.8, 1, 36.1), (1.1, 1.1, 1.1), m["white"], 28, 16)
    b.sphere("beacon", (0, 0, 43.1), (0.22, 0.22, 0.3), m["lamp_red"], 12, 8)
    return b


def build_tank():
    """Fuel storage tank with a stair, bands and pipework."""
    b = Builder("tank")
    m = building_materials()
    rings = [[(r * math.cos(TAU * i / 64), r * math.sin(TAU * i / 64), z) for i in range(64)] for r, z in ((9, 0), (9, 9.5), (8.6, 10), (0.4, 11.4))]
    b.loft("tank", rings, m["white"], angle=30)
    for z in (0.3, 3.3, 6.4, 9.4):
        b.loft("band", [[(r * math.cos(TAU * i / 64), r * math.sin(TAU * i / 64), zz) for i in range(64)] for r, zz in ((9.0, z - 0.1), (9.1, z - 0.1), (9.1, z + 0.1), (9.0, z + 0.1))], m["steel"], (False, False), 30)
    for k in range(34):
        a = 0.05 * k
        b.box("step", (9.6 * math.cos(a), 9.6 * math.sin(a), 0.29 * k + 0.2), (1.0, 0.45, 0.06), m["steel"], (0, 0, a))
        if k % 3 == 0:
            b.rod("post", (10 * math.cos(a), 10 * math.sin(a), 0.29 * k + 0.2), (10 * math.cos(a), 10 * math.sin(a), 0.29 * k + 1.3), 0.03, m["steel"], 6)
    b.rod("pipe", (-9, 0, 0.8), (-14, 0, 0.8), 0.22, m["steel"], 14)
    return b


def build_truck():
    """Airfield fuel truck."""
    b = Builder("truck")
    m = building_materials()
    olive, dark, glass, steel = m["olive"], m["dark"], m["glass"], m["steel"]
    n, body = 28, []
    for x, k in ((-3.4, 0.86), (-3.2, 1.0), (2.5, 1.0), (2.7, 0.86)):
        body.append([(x, 1.15 * k * math.cos(TAU * i / n), 1.95 + 0.95 * k * math.sin(TAU * i / n)) for i in range(n)])
    b.loft("barrel", body, olive, angle=30)
    b.box("frame", (0.6, 0, 0.82), (8.4, 0.9, 0.25), dark, bevel=0.03)
    b.box("cab", (4.2, 0, 1.75), (1.9, 2.3, 1.7), olive, bevel=0.14)
    b.box("roofcab", (4.05, 0, 2.62), (1.5, 2.1, 0.12), olive, bevel=0.05)
    b.box("windscreen", (5.0, 0, 2.10), (0.35, 2.0, 0.72), glass, (0, 0.18, 0), 0.03)
    for side in (-1, 1):
        b.box("sidewindow", (4.3, side * 1.13, 2.12), (1.1, 0.07, 0.62), glass, bevel=0.02)
        b.box("fender", (4.2, side * 1.05, 1.05), (1.5, 0.4, 0.12), olive, bevel=0.04)
        b.sphere("headlight", (5.18, side * 0.8, 1.15), (0.05, 0.14, 0.14), m["lamp_white"], 14, 8)
        b.box("mirror", (4.95, side * 1.38, 2.15), (0.06, 0.2, 0.36), dark, bevel=0.02)
        b.box("locker", (-0.4, side * 1.0, 1.05), (3.4, 0.35, 0.5), olive, bevel=0.03)
        for x in (-2.4, -1.15, 4.2):
            b.rod("tyre", (x, side * 0.82, 0.5), (x, side * 1.16, 0.5), 0.5, dark, 28)
            b.rod("hub", (x, side * 1.10, 0.5), (x, side * 1.18, 0.5), 0.24, steel, 16)
    b.box("bumper", (5.25, 0, 0.75), (0.18, 2.3, 0.28), steel, bevel=0.03)
    b.rod("reel", (-3.6, -0.4, 1.3), (-3.6, 0.4, 1.3), 0.35, dark, 18)
    for k in range(3):
        b.rod("hatch", (-2 + 1.8 * k, 0, 2.85), (-2 + 1.8 * k, 0, 3.02), 0.32, steel, 18)
    return b


def build_airbase():
    """Runway with markings and lights, taxiways, apron, tower and hangars."""
    b = Builder("airbase")
    asphalt = material("tile_asphalt", (0.09, 0.09, 0.095), 0, 0.9, images=tiled_images("asphalt", 1024, (0.088, 0.088, 0.092), 0.11, 0.30, 5))
    concrete = material("tile_concrete", (0.36, 0.35, 0.33), 0, 0.9, images=tiled_images("concrete", 512, (0.34, 0.335, 0.315), 0.03, 0.12, 6, 2))
    white = material("paint_white", (0.80, 0.80, 0.77), 0, 0.6)
    yellow = material("paint_yellow", (0.72, 0.50, 0.06), 0, 0.6)
    rubber = material("paint_rubber", (0.016, 0.016, 0.017), 0, 0.62, alpha=0.82)
    joint = material("paint_joint", (0.020, 0.020, 0.021), 0, 0.9, alpha=0.85)
    worn = material("paint_worn", (0.030, 0.030, 0.031), 0, 0.9, alpha=0.45)
    wall = material("wall", (0.46, 0.45, 0.42), 0, 0.85)
    steel = material("roof", (0.30, 0.34, 0.33), 0.35, 0.5)
    dark = material("dark", (0.03, 0.033, 0.036), 0.2, 0.6)
    glass = material("tower_glass", (0.03, 0.07, 0.08), 0.7, 0.06)
    red = material("paint_red", (0.55, 0.05, 0.03), 0, 0.6)
    olive = material("olive", (0.10, 0.115, 0.06), 0, 0.8)
    lamps = {name: material(f"lamp_{name}", colour, 0, 0.3, emission=colour) for name, colour in (
        ("white", (1.0, 0.92, 0.75)), ("green", (0.05, 1.0, 0.25)), ("red", (1.0, 0.05, 0.03)), ("blue", (0.05, 0.2, 1.0)))}
    length, width = RUNWAY

    def slab(x0, x1, y0, y1, z, mat, cells=1):
        rows, cols = max(int((y1 - y0) / 60) * cells, 1), max(int((x1 - x0) / 60) * cells, 1)
        verts = [(x0 + (x1 - x0) * i / cols, y0 + (y1 - y0) * j / rows, z) for j in range(rows + 1) for i in range(cols + 1)]
        faces = [(j * (cols + 1) + i, j * (cols + 1) + i + 1, (j + 1) * (cols + 1) + i + 1, (j + 1) * (cols + 1) + i) for j in range(rows) for i in range(cols)]
        return b.mesh("slab", verts, faces, mat)

    def paint(rects, z, mat):
        verts, faces = [], []
        for x0, x1, y0, y1 in rects:
            k = len(verts)
            verts += [(x0, y0, z), (x1, y0, z), (x1, y1, z), (x0, y1, z)]
            faces.append((k, k + 1, k + 2, k + 3))
        return b.mesh("paint", verts, faces, mat)

    slab(-width / 2 - 8, width / 2 + 8, -length / 2 - 60, length / 2 + 60, 0.03, asphalt)
    slab(182, 205, -1420, 1420, 0.03, asphalt)
    for y in (-1410, -480, 480, 1410):
        slab(width / 2 + 7, 183, y - 13, y + 13, 0.032, asphalt)
    slab(204, 470, -420, 420, 0.04, concrete)
    # Apron and car park of the terminal, and the road between them.
    slab(204, 303, 420, 800, 0.04, concrete)
    slab(357, 410, 560, 800, 0.04, asphalt)
    slab(303, 357, 772, 800, 0.04, concrete)
    slab(410, 418, 420, 800, 0.05, concrete)

    # Markings after the ICAO layout for a 60 m runway.
    marks = []
    for x in (-28.6, 28.6):
        marks.append((x - 0.45, x + 0.45, -length / 2, length / 2))
    marks += [(-0.45, 0.45, y, y + 30) for y in np.arange(-length / 2 + 130, length / 2 - 160, 50)]
    for end in (-1, 1):
        def rect(x0, x1, d0, d1):
            y0, y1 = sorted((end * (length / 2 - d0), end * (length / 2 - d1)))
            marks.append((x0, x1, y0, y1))
        for k in range(8):
            for side in (-1, 1):
                x = side * (3.0 + 3.3 * k)
                rect(x - 0.9, x + 0.9, 6, 36)
        for side in (-1, 1):
            rect(side * 13 - 4.5, side * 13 + 4.5, 400, 460)
            for d, bars in ((150, 3), (300, 2), (600, 2), (750, 1), (900, 1)):
                for k in range(bars):
                    x = side * (10.5 + 3.6 * k)
                    rect(x - 0.9, x + 0.9, d, d + 22.5)
    # Parking bays beside the terminal.
    marks += [(388, 393.5, y - 0.07, y + 0.07) for y in np.arange(590, 771, 2.8)]
    marks += [(393.4, 393.55, 590, 770), (366.9, 367.05, 565, 795)]
    # Stands for airliners at the air bridges.
    for y in (630, 680, 730):
        marks += [(232, 276, y - 6.62, y - 6.38), (232, 233, y - 9, y - 4)]
    paint(marks, 0.055, white)
    for end, number in ((-1, "36"), (1, "18")):
        b.lettering(number, (0, end * (length / 2 - 62), 0.056), (-end, 0, 0), (0, -end, 0), 26, white)
    lines = [(193.2, 193.8, -1415, 1415)] + [(30, 193, y - 0.3, y + 0.3) for y in (-1410, -480, 480, 1410)]
    lines += [(x - 0.2, x + 0.2, -380, 380) for x in (250, 330)] + [(250, 300, y - 0.15, y + 0.15) for y in range(-360, 361, 40)]
    paint(lines, 0.058, yellow)
    # Concrete/asphalt slab joints across the runway and along its lanes.
    joints = []
    for y in np.arange(-length / 2 + 7.5, length / 2, 7.5):
        joints.append((-width / 2 - 8, width / 2 + 8, y - 0.035, y + 0.035))
    for x in (-22.5, -15.0, -7.5, 7.5, 15.0, 22.5):
        joints.append((x - 0.03, x + 0.03, -length / 2 - 60, length / 2 + 60))
    for y in np.arange(-420, 421, 7.5):
        joints.append((204, 470, y - 0.035, y + 0.035))
    for x in np.arange(211.5, 470, 7.5):
        joints.append((x - 0.03, x + 0.03, -420, 420))
    paint(joints, 0.046, joint)
    # Tar snakes: sealed cracks wandering across the pavement.
    cracks = []
    crng = np.random.default_rng(5)
    for _ in range(90):
        x, y = crng.uniform(-width / 2 - 6, width / 2 + 6), crng.uniform(-length / 2 - 50, length / 2 + 50)
        heading = crng.uniform(0, TAU)
        for _ in range(int(crng.integers(4, 14))):
            heading += crng.normal(0, 0.5)
            nx, ny = x + 1.6 * math.cos(heading), y + 1.6 * math.sin(heading)
            cracks.append((min(x, nx) - 0.05, max(x, nx) + 0.05, min(y, ny) - 0.05, max(y, ny) + 0.05))
            x, y = nx, ny
    paint(cracks, 0.047, joint)

    # Tyre rubber in the touchdown zones, denser on the wheel tracks.
    rng = np.random.default_rng(11)
    skids = []
    for end in (-1, 1):
        for _ in range(420):
            y = end * (length / 2 - abs(rng.normal(420, 170)))
            x = rng.choice((-1, 1)) * rng.normal(2.6, 1.5)
            w, run = rng.uniform(0.10, 0.34), rng.uniform(12, 70)
            skids.append((x - w, x + w, y - run, y + run))
        # Continuous dark wheel tracks from the threshold to past the touchdown zone.
        for side in (-1, 1):
            for k in range(60):
                d0 = 20 + k * 14
                x = side * (2.6 + rng.normal(0, 0.35))
                w = rng.uniform(0.35, 0.75)
                y0, y1 = sorted((end * (length / 2 - d0), end * (length / 2 - d0 - 14.5)))
                skids.append((x - w, x + w, y0, y1))
    # Rubber streaks along the centre from take-off rolls and braking.
    for _ in range(160):
        y = rng.uniform(-length / 2 + 100, length / 2 - 100)
        x = rng.normal(0, 1.2)
        w, run = rng.uniform(0.08, 0.22), rng.uniform(8, 40)
        skids.append((x - w, x + w, y - run, y + run))
    paint(skids, 0.062, rubber)
    # Weathering: rubber and grime worn into the paint, shown as dark flecks on markings.
    flecks = []
    for end in (-1, 1):
        for _ in range(260):
            y = end * (length / 2 - abs(rng.normal(330, 220)))
            x = rng.choice((-1, 1)) * rng.normal(2.6, 1.6)
            flecks.append((x - rng.uniform(0.1, 0.5), x + rng.uniform(0.1, 0.5), y - rng.uniform(0.2, 1.2), y + rng.uniform(0.2, 1.2)))
    for _ in range(200):
        y = rng.uniform(-length / 2 + 130, length / 2 - 160)
        flecks.append((-rng.uniform(0.1, 0.45), rng.uniform(0.1, 0.45), y, y + rng.uniform(0.3, 1.5)))
    paint(flecks, 0.064, worn)

    # Lights: small housings with glowing caps.
    def lights(points, mat, size=0.16):
        verts, faces = [], []
        for x, y, z in points:
            k, r = len(verts), size
            verts += [(x - r, y - r, z), (x + r, y - r, z), (x + r, y + r, z), (x - r, y + r, z), (x, y, z + r * 1.6)]
            faces += [(k, k + 1, k + 4), (k + 1, k + 2, k + 4), (k + 2, k + 3, k + 4), (k + 3, k, k + 4)]
        b.mesh("lights", verts, faces, mat, 10)

    lights([(x, y, 0.12) for x in (-31.5, 31.5) for y in np.arange(-length / 2, length / 2 + 1, 60)], lamps["white"], 0.22)
    lights([(x, -length / 2 - 2, 0.1) for x in np.arange(-30, 31, 3)], lamps["green"], 0.22)
    lights([(x, length / 2 + 2, 0.1) for x in np.arange(-30, 31, 3)], lamps["red"], 0.22)
    lights([(x, y, 0.1) for x in (181, 206) for y in np.arange(-1400, 1401, 40) if x < 200 or abs(y) > 425], lamps["blue"], 0.14)
    bars = []
    for k in range(1, 13):
        y = -length / 2 - 60 - 30 * k
        for x in np.arange(-4, 4.1, 2) if k != 10 else np.arange(-15, 15.1, 2.5):
            bars.append((x, y, 0.9))
            b.rod("mast", (x, y, -1), (x, y, 0.9), 0.05, wall, 6)
    lights(bars, lamps["white"], 0.24)
    for k in range(4):
        x = -48 - 9 * k
        b.box("papi", (x, -length / 2 + 400, 0.45), (1.6, 0.9, 0.5), red, bevel=0.05)
        lights([(x - 0.4, -length / 2 + 399.4, 0.42), (x + 0.4, -length / 2 + 399.4, 0.42)], lamps["red" if k < 2 else "white"], 0.2)

    # Buildings and vehicles are models of their own: empties mark the places.
    for name, places in PLACES.items():
        for x, y, turn in places:
            ob = bpy.data.objects.new(f"place__{name}", None)
            ob.location, ob.rotation_euler, ob.parent = (x, y, 0), (0, 0, turn), b.root
            bpy.context.scene.collection.objects.link(ob)
    b.rod("pole", (-52, -1180, 0), (-52, -1180, 7), 0.08, white, 8)
    for k in range(5):
        r0, r1 = 0.55 - 0.07 * k, 0.55 - 0.07 * (k + 1)
        b.rod("sock", (-52 + 0.8 * k, -1180, 6.8 - 0.06 * k), (-52 + 0.8 * (k + 1), -1180, 6.74 - 0.06 * k), r0, red if k % 2 == 0 else white, 14, r1 / r0)
    return b


def build_cockpit():
    """First-person cockpit. The origin is the pilot's eye."""
    b = Builder("cockpit")
    dark = material("panel", (0.022, 0.024, 0.027), 0.15, 0.7)
    trim = material("trim", (0.06, 0.066, 0.07), 0.5, 0.42)
    leather = material("shroud", (0.012, 0.012, 0.013), 0.0, 0.88)
    glass = material("combiner", (0.10, 0.22, 0.16), 0.2, 0.03, alpha=0.10)
    screen = material("screen", (0.0, 0.01, 0.0), 0.0, 0.15)
    knob = material("knob", (0.16, 0.165, 0.17), 0.7, 0.35)
    # Glareshield: a curved hood swept across the panel.
    n = 24
    rows = []
    for y, z0, half, drop in ((0.62, -0.36, 0.50, 0.12), (0.74, -0.30, 0.58, 0.14), (1.0, -0.29, 0.62, 0.18), (1.3, -0.36, 0.52, 0.2)):
        rows.append([(half * u, y, z0 - drop * abs(u) ** 2.6) for u in np.linspace(-1, 1, n)])
    verts = [v for r in rows for v in r]
    faces = [(i * n + j, i * n + j + 1, (i + 1) * n + j + 1, (i + 1) * n + j) for i in range(3) for j in range(n - 1)]
    b.mesh("shroud", verts, faces, leather, 60)
    # Glareshield detail: stitched leather seams, fixing bolts, a row of
    # caution/warning annunciators and small switches along the near edge.
    stitch = material("stitch", (0.10, 0.085, 0.06), 0.0, 0.8)
    bolt = material("bolt", (0.30, 0.30, 0.31), 0.9, 0.32)
    lamp_off = material("annun_off", (0.05, 0.05, 0.05), 0.0, 0.4)
    annun = {
        "amber": material("annun_amber", (0.35, 0.20, 0.03), 0, 0.3, emission=(1.0, 0.55, 0.08)),
        "red": material("annun_red", (0.35, 0.03, 0.02), 0, 0.3, emission=(1.0, 0.06, 0.03)),
        "green": material("annun_green", (0.03, 0.30, 0.06), 0, 0.3, emission=(0.08, 1.0, 0.18)),
    }
    for side in (-1, 1):
        b.box("seam", (side * 0.30, 0.95, -0.262), (0.006, 0.62, 0.004), stitch)
        for i in range(9):
            b.sphere("bolt", (side * (0.47 - 0.0), 0.66 + i * 0.075, -0.30 + 0.0 * i), (0.007, 0.007, 0.005), bolt, 10, 6)
    labels = ["amber", "green", "amber", "red", "amber", "green", "amber", "red", "amber", "green", "amber", "amber"]
    for i, kind in enumerate(labels):
        x = -0.275 + 0.05 * i
        lit = i in (1, 3, 5, 8)
        b.box("annun", (x, 0.665, -0.318), (0.044, 0.030, 0.020), annun[kind] if lit else lamp_off, (math.radians(-35), 0, 0), 0.003)
    for side in (-1, 1):
        for i in range(3):
            b.rod("toggle", (side * (0.36 + 0.035 * i), 0.65, -0.33), (side * (0.36 + 0.035 * i), 0.635, -0.345), 0.004, bolt, 8)
            b.sphere("toggle_tip", (side * (0.36 + 0.035 * i), 0.633, -0.347), (0.006, 0.006, 0.006), knob, 8, 6)
    # Instrument panel with three displays.
    tilt = math.radians(-14)
    b.box("panel", (0, 0.712, -0.60), (1.04, 0.05, 0.50), dark, (tilt, 0, 0), 0.02)
    kit = common_materials()
    for x, w, h, z in ((-0.33, 0.24, 0.24, -0.58), (0, 0.27, 0.30, -0.60), (0.33, 0.24, 0.24, -0.58)):
        display(b, (x, 0.652, z), w, h, tilt, trim, kit["display"], (-0.33, 0, 0.33).index(x))
    # Head-up display: combiner glass on two posts above a projector.
    b.box("projector", (0, 0.82, -0.27), (0.24, 0.26, 0.08), trim, bevel=0.015)
    b.box("combiner", (0, 0.86, -0.045), (0.31, 0.006, 0.34), glass, (math.radians(-28), 0, 0))
    for side in (-1, 1):
        b.box("post", (side * 0.163, 0.86, -0.075), (0.010, 0.022, 0.30), trim, (math.radians(-28), 0, 0), 0.003)
        # Side consoles with rows of switches.
        b.box("console", (side * 0.50, 0.12, -0.66), (0.26, 1.15, 0.2), dark, bevel=0.02)
        for i in range(5):
            for j in range(3):
                b.box("switch", (side * 0.50 + (j - 1) * 0.06, 0.42 - i * 0.12, -0.55), (0.018, 0.018, 0.03), knob, bevel=0.004)
    # Throttle quadrant: slotted plate, two levers with finger lifts.
    b.box("quadrant", (-0.47, 0.30, -0.545), (0.17, 0.34, 0.03), trim, bevel=0.008)
    for x in (-0.505, -0.435):
        b.box("slot", (x, 0.30, -0.528), (0.014, 0.28, 0.004), leather)
        b.rod("lever", (x, 0.30, -0.54), (x, 0.33, -0.43), 0.009, knob, 10)
        b.box("grip", (x, 0.335, -0.41), (0.062, 0.075, 0.075), trim, (0.25, 0, 0), 0.018)
        b.sphere("thumb", (x, 0.300, -0.395), (0.010, 0.008, 0.010), knob, 10, 6)
    # Side stick with boot, trigger and hat switches.
    for k in range(5):
        b.rod("boot", (0.47, 0.30, -0.56 + 0.014 * k), (0.47, 0.30, -0.548 + 0.014 * k), 0.055 - 0.007 * k, leather, 20)
    b.rod("shaft", (0.47, 0.30, -0.52), (0.47, 0.305, -0.44), 0.016, trim, 14)
    b.box("stick", (0.47, 0.31, -0.38), (0.046, 0.056, 0.15), trim, (-0.16, 0, 0), 0.020)
    b.box("head", (0.468, 0.318, -0.305), (0.062, 0.064, 0.045), trim, (-0.16, 0, 0), 0.016)
    b.box("trigger", (0.47, 0.352, -0.345), (0.014, 0.016, 0.036), knob, (0.2, 0, 0), 0.004)
    for x, y, mat in ((0.452, 0.302, knob), (0.484, 0.302, material("pickle", (0.5, 0.03, 0.02), 0, 0.4))):
        b.rod("hat", (x, y, -0.285), (x, y - 0.004, -0.272), 0.009, mat, 12)
    # The pilot's own legs, gloves and boots.
    arms, legs, gloves, boots = sculpt_kit.limbs(((0.47, 0.31, -0.37), (-0.47, 0.335, -0.41)))
    sculpt_kit.sculpt(b, "sleeves", arms, kit["cloth"], VOXEL, 0.5)
    sculpt_kit.sculpt(b, "legs", legs, kit["cloth"], VOXEL, 0.5)
    sculpt_kit.sculpt(b, "boots", boots, kit["boot"], VOXEL, 0.4)
    for hand in gloves:
        sculpt_kit.sculpt(b, "glove", hand, kit["glove"], 0.0035, 0.6)
    # Up-front control panel with keypad, and standby gauges.
    b.box("ufc", (0, 0.655, -0.395), (0.23, 0.03, 0.095), trim, (tilt, 0, 0), 0.006)
    for i in range(6):
        for j in range(3):
            b.box("ufckey", (-0.085 + 0.034 * i, 0.637, -0.423 + 0.028 * j), (0.024, 0.008, 0.018), knob, (tilt, 0, 0), 0.003)
    bezel = material("gauge", (0.015, 0.015, 0.016), 0.2, 0.25)
    for x in (-0.19, 0.19):
        for z in (-0.79, -0.40):
            b.rod("gauge", (x, 0.69, z), (x, 0.655, z), 0.036, trim, 28)
            b.rod("dial", (x, 0.66, z), (x, 0.652, z), 0.030, bezel, 28)
    # Emergency handles, canopy frame bolts and a compass.
    stripe = material("handle", (0.55, 0.38, 0.03), 0, 0.5)
    b.rod("eject", (-0.10, 0.05, -0.62), (0.10, 0.05, -0.62), 0.012, stripe, 12)
    b.rod("jettison", (-0.50, 0.68, -0.42), (-0.42, 0.68, -0.42), 0.010, stripe, 10)
    b.sphere("compass", (0.12, 0.98, -0.255), (0.032, 0.032, 0.032), bezel, 20, 12)
    for side in (-1, 1):
        for i in range(6):
            b.box("breaker", (side * 0.385, 0.62 - 0.17 * i, -0.60), (0.012, 0.05, 0.03), knob, bevel=0.003)

    # Canopy bow and rails: tubes swept along curves.
    def tube(name, path, rx, rz, mat, k=10):
        path = [np.array(p, float) for p in path]
        rings = []
        for i, p in enumerate(path):
            d = path[min(i + 1, len(path) - 1)] - path[max(i - 1, 0)]
            d /= np.linalg.norm(d)
            side = np.cross(d, (0, 1, 0) if abs(d[1]) < 0.9 else (0, 0, 1))
            side /= np.linalg.norm(side)
            up = np.cross(side, d)
            rings.append([tuple(p + side * rx * math.cos(TAU * j / k) + up * rz * math.sin(TAU * j / k)) for j in range(k)])
        b.loft(name, rings, mat, angle=50)

    arch = [(0.70 * math.cos(a), 0.88 + 0.50 * math.sin(a), -0.52 + 1.12 * math.sin(a)) for a in np.linspace(0, math.pi, 40)]
    tube("bow", arch, 0.022, 0.034, trim)
    for side in (-1, 1):
        tube("rail", [(side * (0.66 + 0.08 * math.sin(t * 3)), 1.35 - 2.2 * t, -0.42) for t in np.linspace(0, 1, 16)], 0.035, 0.03, trim)
    for side in (-1, 1):
        b.sphere("mirror", (side * 0.30, 1.28, 0.44), (0.09, 0.02, 0.04), knob, 16, 8)
    return b


# --------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------


def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def glb_to_gltf(glb_path, gltf_path):
    """Rewrites a binary glTF as one JSON file with an embedded buffer."""
    with open(glb_path, "rb") as f:
        blob = f.read()
    length = struct.unpack_from("<I", blob, 12)[0]
    doc = json.loads(blob[20 : 20 + length])
    start = 20 + length
    size = struct.unpack_from("<I", blob, start)[0]
    data = blob[start + 8 : start + 8 + size]
    doc["buffers"][0]["uri"] = "data:application/octet-stream;base64," + base64.b64encode(data).decode()
    with open(gltf_path, "w", encoding="utf-8") as f:
        json.dump(doc, f, separators=(",", ":"))
        f.write("\n")


def tile_uvs(ob, size):
    """World-space planar mapping for tiled ground materials."""
    me = ob.data
    layer = (me.uv_layers.active or me.uv_layers.new(name="UVMap")).data
    for poly in me.polygons:
        n = [abs(q) for q in poly.normal]
        a, c = ((0, 1), (1, 2), (0, 2))[(n[2], n[0], n[1]).index(max(n))]
        for li in poly.loop_indices:
            co = me.vertices[me.loops[li].vertex_index].co
            layer[li].uv = (co[a] / size, co[c] / size)


def occlusion(b, rays=48, reach=3.0):
    """Bakes ambient occlusion into vertex colours with ray casts."""
    verts, faces = [], []
    for ob in b.parts:
        if ob.name.split("__")[0].startswith("gear") or "glass" in ob.name:
            continue
        base = len(verts)
        verts += [tuple(v.co) for v in ob.data.vertices]
        faces += [tuple(base + i for i in p.vertices) for p in ob.data.polygons]
    tree = BVHTree.FromPolygons(verts, faces)
    # Fibonacci directions on a cosine-weighted hemisphere.
    local = []
    for k in range(rays):
        r, a = math.sqrt((k + 0.5) / rays), 2.399963 * k
        local.append((r * math.cos(a), r * math.sin(a), math.sqrt(1 - r * r)))
    for ob in b.parts:
        me = ob.data
        shade = np.ones((len(me.vertices), 4), np.float32)
        for v in me.vertices:
            normal = v.normal
            side = normal.orthogonal().normalized()
            up = normal.cross(side)
            origin = v.co + normal * 0.012
            hits = 0.0
            for x, y, z in local:
                hit = tree.ray_cast(origin, side * x + up * y + normal * z, reach)
                if hit[0] is not None:
                    hits += 1 - hit[3] / reach
            shade[v.index, :3] = 1 - 0.85 * hits / rays
        layer = me.color_attributes.new("Color", "FLOAT_COLOR", "POINT")
        layer.data.foreach_set("color", shade.ravel())
        me.color_attributes.active_color = layer


def write(b, folder, quality=88):
    os.makedirs(folder, exist_ok=True)
    glb = os.path.join(bpy.app.tempdir, f"{b.name}.glb")
    bpy.ops.export_scene.gltf(filepath=glb, export_format="GLB", export_yup=True, export_apply=True, export_image_format="AUTO",
                              export_jpeg_quality=quality, export_animations=False, export_vertex_color="ACTIVE")
    target = os.path.join(folder, f"{b.name}.gltf")
    glb_to_gltf(glb, target)
    return os.path.getsize(target)


def reduced(b, ob, level, ratio, small):
    """Copy of a part for a level of detail; tiny or enclosed parts are dropped."""
    me = ob.data
    group = ob.name.split("__")[0]
    size = max(ob.dimensions)
    if "__logo_" in ob.name:
        # Fewer triangles would tear the lettering; far away nobody can read it.
        ratio, size = 1.0, 0.0 if level == 2 else size
    if size < small or (level == 2 and group.startswith("gear")):
        return None
    out = ob.copy()
    out.data = me.copy()
    bpy.context.scene.collection.objects.link(out)
    keep = max(ratio, 24 / max(len(me.polygons), 1))
    if keep < 1:
        out.modifiers.new("decimate", "DECIMATE").ratio = keep
        bpy.context.view_layer.update()
        lean = bpy.data.meshes.new_from_object(out.evaluated_get(bpy.context.evaluated_depsgraph_get()))
        out.modifiers.clear()
        lean.validate(clean_customdata=False)
        out.data = lean
    out.name = out.data.name = f"{ob.name}__lod{level}"
    return out


def petal_uvs(ob):
    """Unwrap nozzle petals by angle and station for the titanium texture."""
    me = ob.data
    slots = [i for i, m in enumerate(me.materials) if m and m.name.split(".")[0] == "petal"]
    if not slots:
        return
    layer = (me.uv_layers.active or me.uv_layers.new(name="UVMap")).data
    for poly in me.polygons:
        if poly.material_index not in slots:
            continue
        angles = []
        for li in poly.loop_indices:
            x, y, z = me.vertices[me.loops[li].vertex_index].co
            angles.append(math.atan2(z, x))
        mean = math.atan2(sum(math.sin(a) for a in angles), sum(math.cos(a) for a in angles))
        for li, a in zip(poly.loop_indices, angles):
            x, y, z = me.vertices[me.loops[li].vertex_index].co
            a = mean + (a - mean + math.pi) % (2 * math.pi) - math.pi
            layer[li].uv = (a / TAU * 3.0, (y - 17.0) / 2.2)


def export(b, uv, lods):
    if b.name.startswith("tree"):
        levels = {}
        for ob in b.parts:
            levels.setdefault(ob["lod"], []).append(ob)
        parts = []
        for level, obs in levels.items():
            b.parts = obs
            b.join()
            for ob in b.parts:
                if level:
                    ob.name = f"{ob.name}__lod{level}"
            parts += b.parts
        b.parts = parts
    else:
        b.join()
        for ob in b.parts:
            if uv and ob.name.endswith("__skin"):
                project_uvs(ob)
            elif "__tile_" in ob.name:
                tile_uvs(ob, 0.22 if "cloth" in ob.name else 0.45 if "flake" in ob.name else 12.0)
            petal_uvs(ob)
        if b.name != "airbase":
            occlusion(b, reach={"cockpit": 0.35, "hangar": 9, "tower": 6, "tank": 5, "space_station": 6, "milad_tower": 14, "azadi_tower": 12, "terminal": 9, "persepolis": 7, "mosque": 7, "bushehr_harbour": 6}.get(b.name, 2.5))
    for ob in b.parts:
        frame = b.groups.get(ob.name.split("__")[0])
        if frame:
            pivot, axis = frame
            pose = Matrix.Translation(pivot) @ Vector((1, 0, 0)).rotation_difference(axis).to_matrix().to_4x4()
            ob.data.transform(pose.inverted())
            ob.matrix_world = pose
    bpy.context.view_layer.update()
    count = lambda obs: sum(len(p.vertices) - 2 for ob in obs for p in ob.data.polygons)
    triangles = [count(b.parts)]
    for level, (ratio, small) in enumerate(lods, 1):
        copies = [c for c in (reduced(b, ob, level, ratio, small) for ob in b.parts) if c]
        triangles.append(count(copies))
    size = write(b, OUT)
    print(f"MODEL {b.name}: {triangles} triangles per level, {size} bytes")


def tree(kind):
    return lambda: tree_kit.build(Builder, kind)


# Builder, whether it uses the painted skin atlas, and the reduced levels as
# (kept share of the triangles, smallest part size in metres).
MODELS = {
    "player_jet": (build_player, True, ((0.16, 0.12), (0.022, 0.8))),
    "bandit_jet": (build_bandit, True, ((0.16, 0.12), (0.022, 0.8))),
    "missile": (build_missile, False, ((0.35, 0.05), (0.08, 0.2))),
    "missile_radar": (build_missile_radar, False, ((0.35, 0.05), (0.08, 0.2))),
    "cockpit": (build_cockpit, False, ()),
    "airbase": (build_airbase, False, ()),
    "hangar": (build_hangar, False, ((0.18, 0.5), (0.02, 2.0))),
    "tower": (build_tower, False, ((0.25, 0.4), (0.04, 2.0))),
    "tank": (build_tank, False, ((0.25, 0.5), (0.05, 2.0))),
    "truck": (build_truck, False, ((0.25, 0.3), (0.05, 0.8))),
    **{f"tree_{kind}": (tree(kind), False, ()) for kind in tree_kit.SPECIES},
    **world_models.models(sys.modules[__name__]),
    **landmarks.models(sys.modules[__name__]),
}


def main():
    wanted = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    for name, (build, uv, lods) in MODELS.items():
        if wanted and name not in wanted:
            continue
        reset()
        export(build(), uv, lods)


if __name__ == "__main__":
    try:
        main()
    except Exception:
        import traceback

        traceback.print_exc()
        sys.exit(1)
