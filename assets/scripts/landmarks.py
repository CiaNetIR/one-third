"""Airport terminal, Persepolis, a mosque for the cities and the old port of Bushehr.

Modelling frame: +X east, +Y north, +Z up, in metres. The terminal stands in
the frame of an airfield instead: +Y runs along the runway and the apron lies
towards -X.
"""

import math

import brand
import numpy as np
from mathutils import Vector

TAU = math.tau


def boxes(b, name, items, material):
    """One mesh from many plain boxes, as (centre, size) or (centre, size, turn)."""
    verts, faces = [], []
    for item in items:
        (x, y, z), (w, d, h), turn = item[0], item[1], item[2] if len(item) > 2 else 0.0
        c, s, k = math.cos(turn), math.sin(turn), len(verts)
        for sz in (-0.5, 0.5):
            for sx, sy in ((-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)):
                px, py = sx * w, sy * d
                verts.append((x + px * c - py * s, y + px * s + py * c, z + sz * h))
        faces += [(k + 3, k + 2, k + 1, k), (k + 4, k + 5, k + 6, k + 7)]
        faces += [(k + i, k + (i + 1) % 4, k + 4 + (i + 1) % 4, k + 4 + i) for i in range(4)]
    return b.mesh(name, verts, faces, material, 25)


def lathed(b, name, x, y, profile, material, n=24, cap=(False, True), wave=0.0, angle=38):
    """Revolves (radius, height) points about an upright axis; waves are flutes."""
    rings = [
        [
            (x + r * (1 - (wave if k % 2 else 0)) * math.cos(TAU * k / n), y + r * (1 - (wave if k % 2 else 0)) * math.sin(TAU * k / n), z)
            for k in range(n)
        ]
        for r, z in profile
    ]
    return b.loft(name, rings, material, cap, angle)


def arch(half, spring, top, n=10):
    """Pointed Persian arch from the left foot over the tip to the right foot."""
    left = []
    for i in range(n + 1):
        t = i / n
        left.append((-half * (1 - t ** 1.9) if t < 1 else 0.0, spring + (top - spring) * math.sin(t * math.pi / 2) ** 0.9))
    return [(-half, 0.0), *left, *[(-x, z) for x, z in reversed(left[:-1])], (half, 0.0)]


def pattern_images(kit, name, base, inks, seed, size=512, cells=24):
    """Glazed tiles: stars and bands in a few colours."""
    rng = np.random.default_rng(seed)
    v, u = np.mgrid[0:size, 0:size] / size * cells
    fu, fv = u % 1 - 0.5, v % 1 - 0.5
    star = np.maximum(np.abs(fu) + np.abs(fv), np.maximum(np.abs(fu), np.abs(fv)) * 1.42)
    albedo = np.ones((size, size, 3)) * np.array(base)
    albedo[star < 0.40] = inks[0]
    albedo[star < 0.26] = inks[1]
    albedo[star < 0.12] = inks[2]
    joint = (np.abs(fu) > 0.47) | (np.abs(fv) > 0.47)
    albedo[joint] *= 0.55
    tone = rng.normal(1, 0.10, (cells, cells))[(v.astype(int) % cells), (u.astype(int) % cells)]
    albedo = np.clip(albedo * tone[..., None], 0, 1)
    rough = np.where(joint, 0.8, 0.22)
    normal = np.dstack([np.full((size, size), 0.5)] * 2 + [np.ones((size, size))])
    return (
        kit.to_image(f"{name}_albedo", albedo, True),
        kit.to_image(f"{name}_orm", np.dstack([np.ones_like(rough), rough, np.zeros_like(rough)]), False),
        kit.to_image(f"{name}_normal", normal, False),
    )


def ashlar_images(kit, name, base, seed, size=1024, rows=10, bump=1.0):
    """Coursed blocks of cut stone with worn faces; one tile spans 12 m."""
    rng = np.random.default_rng(seed)
    y, x = np.mgrid[0:size, 0:size]
    row = y * rows // size
    shift = rng.random(rows)[row] * size
    columns = rows * 2 // 3
    cell = ((x + shift) % size) * columns // size
    tone = rng.normal(1, 0.085, (rows, columns))[row, cell.astype(int)]
    broad = kit.value_noise(size, 6, rng) * 0.6 + kit.value_noise(size, 48, rng) * 0.4
    fine = rng.normal(size=(size, size))
    dy = np.minimum(y % (size / rows), size / rows - y % (size / rows))
    dx = ((x + shift) % (size / columns))
    dx = np.minimum(dx, size / columns - dx)
    joint = np.minimum(dx, dy) < size / 420
    broad = (broad - broad.mean()) / max(broad.std(), 1e-6)
    shade = tone * (1 + 0.10 * broad + 0.035 * fine)
    shade = np.where(joint, shade * 0.50, shade)
    warm = np.array((1.0, 0.985, 0.955)) ** np.clip(broad, -2, 2)[..., None]
    albedo = np.clip(np.array(base)[None, None] * shade[..., None] * warm, 0, 1)
    height = np.where(joint, -4.5, 0.9 * broad + 0.35 * fine) * bump
    gy, gx = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) / 2, (np.roll(height, -1, 1) - np.roll(height, 1, 1)) / 2
    normal = np.dstack([-gx, -gy, np.full_like(gx, 1.6)])
    normal /= np.linalg.norm(normal, axis=2, keepdims=True)
    rough = np.clip(0.82 + 0.05 * broad, 0.4, 1)
    return (
        kit.to_image(f"{name}_albedo", albedo, True),
        kit.to_image(f"{name}_orm", np.dstack([np.ones_like(rough), rough, np.zeros_like(rough)]), False),
        kit.to_image(f"{name}_normal", normal * 0.5 + 0.5, False),
    )


# --------------------------------------------------------------------------
# Terminal
# --------------------------------------------------------------------------


def glazing_images(kit, size=1024):
    """Curtain wall: panes, mullions and lit floors behind; 12 m per tile."""
    rng = np.random.default_rng(12)
    y, x = np.mgrid[0:size, 0:size] / size * 12
    pane = rng.normal(1, 0.18, (4, 8))[(y // 3).astype(int) % 4, (x // 1.5).astype(int) % 8]
    albedo = np.ones((size, size, 3)) * np.array((0.055, 0.115, 0.145)) * pane[..., None]
    floor = np.exp(-(((y % 6 - 4.9) / 0.28) ** 2))
    albedo += floor[..., None] * np.array((0.42, 0.34, 0.22)) * (0.6 + 0.4 * pane[..., None])
    bar = (x % 1.5 < 0.07) | (y % 3 < 0.09)
    slab = y % 6 < 0.5
    albedo[slab] = (0.16, 0.17, 0.18)
    albedo[bar] = (0.45, 0.47, 0.49)
    rough = np.where(bar, 0.35, np.where(slab, 0.5, 0.05))
    metal = np.where(bar, 0.8, np.where(slab, 0.1, 0.45))
    height = np.where(bar, 5.0, 0.0) + 0.0 * y
    gy, gx = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) / 2, (np.roll(height, -1, 1) - np.roll(height, 1, 1)) / 2
    normal = np.dstack([-gx, -gy, np.full_like(gx, 3.0)])
    normal /= np.linalg.norm(normal, axis=2, keepdims=True)
    return (
        kit.to_image("glazing_albedo", albedo, True),
        kit.to_image("glazing_orm", np.dstack([np.ones_like(rough), rough, metal]), False),
        kit.to_image("glazing_normal", normal * 0.5 + 0.5, False),
    )


def build_terminal(kit):
    """Passenger terminal, 176 m long, with a waved roof and three air bridges."""
    b, make = kit.Builder("terminal"), kit.material
    glass = make("tile_glazing", (0.05, 0.08, 0.10), 0.4, 0.1, images=glazing_images(kit))
    stone = make("tile_cladding", (0.52, 0.49, 0.44), 0, 0.8, images=ashlar_images(kit, "cladding", (0.66, 0.62, 0.55), 3, 512, 8, 0.4))
    roof = make("roof", (0.62, 0.64, 0.66), 0.55, 0.34)
    white = make("wall", (0.72, 0.73, 0.73), 0, 0.5)
    steel = make("steel", (0.42, 0.44, 0.46), 0.9, 0.35)
    dark = make("dark", (0.030, 0.033, 0.036), 0.2, 0.6)
    rubber = make("rubber", (0.02, 0.02, 0.022), 0, 0.85)
    timber = make("timber", (0.30, 0.17, 0.08), 0, 0.55)
    lit = make("lit", (0.9, 0.82, 0.65), 0, 0.4, emission=(1.0, 0.86, 0.62))
    yellow = make("yellow", (0.72, 0.46, 0.03), 0, 0.5)
    long, deep = 88.0, 26.0

    def crown(x, y):
        """Height of the roof: waves along the front, rising to the road."""
        return 14.2 + 1.7 * math.cos(y / long * math.pi * 4) + 2.6 * max((x + deep) / (2 * deep), 0.0) ** 1.5

    # Halls of glass between stone ends, with a set-back ground floor.
    boxes(b, "plinth", [((0, 0, 0.15), (2 * deep + 2, 2 * long + 2, 0.5))], stone)
    ys = np.linspace(-long + 7, long - 7, 65)
    for x, flip in ((-deep + 1.5, True), (deep - 1.5, False)):
        verts, faces = [], []
        for y in ys:
            verts += [(x, y, 0.3), (x, y, crown(x, y) - 0.25)]
        for k in range(len(ys) - 1):
            f = (2 * k, 2 * k + 2, 2 * k + 3, 2 * k + 1)
            faces.append(f[::-1] if flip else f)
        wall = b.mesh("glazing", verts, faces, glass)
        if (wall.data.polygons[0].normal.x > 0) == flip:
            wall.data.flip_normals()
    for side in (-1, 1):
        rows = []
        for y in (side * (long - 7), side * long):
            rows.append([(-deep, y, 0.0), (deep, y, 0.0), (deep, y, crown(deep, y) - 0.3), (0, y, crown(0, y) - 0.3), (-deep, y, crown(-deep, y) - 0.3)])
        b.loft("end", rows, stone, angle=20)
        boxes(b, "slit", [((x, side * (long + 0.02), 7.2), (1.0, 0.12, 9.0)) for x in np.linspace(-19, 19, 8)], dark)
    # The roof is a thin waved sheet with ribs and a deep overhang.
    xs, wide = np.linspace(-deep - 5.5, deep + 7.5, 24), np.linspace(-long - 3, long + 3, 97)
    for lift, name in ((0.55, "roof"), (0.0, "soffit")):
        verts = [(x, y, crown(x, y) + lift * min(1, 0.25 + (1 - abs(2 * i / 23 - 1)) * 3)) for i, x in enumerate(xs) for y in wide]
        faces = [(i * 97 + j, (i + 1) * 97 + j, (i + 1) * 97 + j + 1, i * 97 + j + 1) for i in range(23) for j in range(96)]
        sheet = b.mesh(name, verts, faces, roof if lift else timber, 60)
        if (sheet.data.polygons[0].normal.z > 0) != bool(lift):
            sheet.data.flip_normals()
    for y in wide[::8]:
        b.loft("rib", [[(x, y - 0.10, crown(x, y) + 0.5), (x, y + 0.10, crown(x, y) + 0.5), (x, y + 0.10, crown(x, y) + 0.80), (x, y - 0.10, crown(x, y) + 0.80)] for x in xs[1:-1:2]], white)
    # Slanted columns carry it on both sides.
    for y in np.linspace(-long + 11, long - 11, 14):
        for x, lean in ((-deep - 1.2, -2.6), (deep + 1.8, 3.4)):
            b.rod("column", (x, y, 0.2), (x + lean, y, crown(x + lean, y) + 0.05), 0.30, white, 16, 0.72)
            b.rod("strut", (x + lean * 0.45, y, 7.0), (x + lean, y + 3.2, crown(x + lean, y + 3.2)), 0.13, white, 10)
    boxes(b, "cooler", [((x, y, crown(x, y) + 1.4), (5.0, 3.0, 1.9)) for x in (-9, 6) for y in (-52, -30, 26, 54)], steel)
    boxes(b, "fan", [((x + dx, y, crown(x, y) + 2.42), (1.7, 1.7, 0.16)) for x in (-9, 6) for y in (-52, -30, 26, 54) for dx in (-1.2, 1.2)], dark)

    # Road side: canopy, doors, kerb and benches.
    b.box("canopy", (deep + 5.2, 0, 5.1), (10.5, 118, 0.35), white, bevel=0.1)
    boxes(b, "light", [((deep + 5.2, y, 4.9), (0.25, 5.0, 0.06)) for y in np.linspace(-52, 52, 14)], lit)
    for y in np.linspace(-54, 54, 13):
        b.rod("post", (deep + 9.4, y, 0), (deep + 9.4, y, 5.0), 0.16, steel, 12)
    boxes(b, "kerb", [((deep + 5.6, 0, 0.10), (11.0, 150, 0.22))], stone)
    doors = np.linspace(-45, 45, 7)
    boxes(b, "portal", [((deep - 1.2, y, 2.0), (1.1, 6.4, 3.8)) for y in doors], steel)
    boxes(b, "door", [((deep - 0.62, y + d, 1.75), (0.10, 1.35, 2.9)) for y in doors for d in (-2.2, -0.75, 0.75, 2.2)], dark)
    boxes(b, "sill", [((deep - 0.60, y, 3.42), (0.14, 5.8, 0.36)) for y in doors], lit)
    boxes(b, "bench", [((deep + 3.4, y + 7.5, 0.62), (0.6, 2.6, 0.10)) for y in doors[:-1]], timber)
    boxes(b, "bench", [((deep + 3.4, y + 7.5 + d, 0.38), (0.5, 0.10, 0.46)) for y in doors[:-1] for d in (-1.1, 1.1)], steel)

    # Air side: bridges with a rotunda, a tunnel and a docking hood.
    for y in (-50.0, 0.0, 50.0):
        x0 = -deep - 6.0
        boxes(b, "link", [((-deep - 2.0, y, 5.6), (7.5, 3.0, 2.9))], white)
        lathed(b, "rotunda", x0 - 1.5, y, [(2.5, 3.9), (2.6, 4.0), (2.6, 7.1), (2.2, 7.4)], white, 32, (True, True))
        lathed(b, "pier", x0 - 1.5, y, [(0.9, 0), (0.75, 0.6), (0.75, 4.0)], steel, 20)
        far = (x0 - 22.0, y - 6.5)
        turn = math.atan2(far[1] - y, far[0] - x0 + 1.5)
        for t0, t1, w, h in ((0.05, 0.60, 2.7, 2.7), (0.50, 1.0, 3.1, 3.0)):
            p, q = ((x0 - 1.5 + (far[0] - x0 + 1.5) * t, y + (far[1] - y) * t) for t in (t0, t1))
            mid, span = ((p[0] + q[0]) / 2, (p[1] + q[1]) / 2), math.dist(p, q)
            boxes(b, "tunnel", [((*mid, 5.45), (span, w, h), turn)], white)
            boxes(b, "pane", [((*mid, 5.8), (span - 0.6, w + 0.05, 1.1), turn)], dark)
            boxes(b, "keel", [((*mid, 5.45 - h / 2 - 0.14), (span, w * 0.8, 0.28), turn)], steel)
        boxes(b, "hood", [((far[0], far[1], 5.5), (3.4, 3.8, 3.3), turn)], steel)
        boxes(b, "hood", [((far[0] - 1.7, far[1] - 0.45, 5.4), (0.8, 3.5, 3.0), turn)], rubber)
        leg = (x0 - 1.5 + (far[0] - x0 + 1.5) * 0.80, y + (far[1] - y) * 0.80)
        for d in (-1.7, 1.7):
            foot = (leg[0] - math.sin(turn) * d, leg[1] + math.cos(turn) * d)
            b.rod("leg", (*foot, 0.7), (*foot, 5.2), 0.20, yellow, 14)
            b.wheel((foot[0], foot[1], 0.55), 0.55, 0.42, rubber, steel)
        boxes(b, "axle", [((*leg, 0.75), (0.5, 3.8, 0.35), turn)], yellow)
    # Name of the house over the doors and towards the apron.
    inks = brand.inks(kit)
    for x, side in ((deep + 10.55, 1), (-deep - 1.0, -1)):
        if side > 0:
            boxes(b, "sign", [((x - 0.35, 0, 6.8), (0.5, 15.5, 3.4))], white)
            place = lambda u, v, x=x: (Vector((x - 0.08, u, 6.8 + v)), Vector((1, 0, 0)))
            brand.title(b, inks, place, 2.6, False, 0.03, 2.0)
        else:
            place = lambda u, v, x=x: (Vector((x + 2.44, -u, 10.6 + v)), Vector((-1, 0, 0)))
            brand.title(b, inks, place, 2.6, True, 0.05, 2.0)
    return b


# --------------------------------------------------------------------------
# Persepolis
# --------------------------------------------------------------------------

DECK = 12.0  # height of the terrace, as in iran.rs


def build_persepolis(kit):
    """The terrace of Persepolis with its gate, halls, palaces and stairs."""
    b, make = kit.Builder("persepolis"), kit.material
    wall = make("tile_ashlar", (0.36, 0.33, 0.29), 0, 0.85, images=ashlar_images(kit, "ashlar", (0.345, 0.315, 0.265), 5))
    stone = make("tile_marble", (0.42, 0.40, 0.36), 0, 0.7, images=ashlar_images(kit, "marble", (0.42, 0.395, 0.345), 6, 512, 4, 0.7))
    column = make("column", (0.45, 0.415, 0.35), 0, 0.72)
    carved = make("carved", (0.27, 0.255, 0.225), 0, 0.62)
    dust = make("tile_dust", (0.42, 0.36, 0.27), 0, 0.95, images=kit.tiled_images("dust", 512, (0.40, 0.335, 0.245), 0.10, 0.30, 9))
    rng = np.random.default_rng(515)

    # Terrace: a wall of great blocks, stepped a little as the original is.
    outline = [(-105, -150), (62, -150), (62, -138), (105, -138), (105, 150), (-20, 150), (-20, 138), (-78, 138), (-78, 112), (-105, 112)]
    rows = [[(x * k, y * k, z) for x, y in outline] for z, k in ((-14, 1.0), (DECK - 0.6, 0.992), (DECK - 0.6, 0.998), (DECK, 0.998))]
    b.loft("terrace", rows, wall, (False, False), 20)
    b.mesh("deck", [(x * 0.998, y * 0.998, DECK) for x, y in outline], [tuple(range(len(outline)))], dust)
    boxes(b, "parapet", [((-104.3, y, DECK + 0.45), (0.9, 2.2, 0.9)) for y in np.arange(-148, 60, 4.4)], stone)

    # Double stairs of the west front: two flights that part and meet again.
    # They run along the wall, seven metres wide.
    flights = []
    count = 55
    for side in (-1, 1):
        for k in range(count):
            z = (k + 1) * DECK / 2 / count
            flights.append(((-105 - 10.6, 84 + side * (4.0 + 0.40 * k + 0.2), z / 2 - 1.0), (7.0, 0.40, z + 2.0)))
            z = DECK / 2 + z
            flights.append(((-105 - 3.6, 84 + side * (4.0 + 0.40 * (count - k) - 0.2), z / 2 - 1.0), (7.0, 0.40, z + 2.0)))
        flights.append(((-105 - 7.1, 84 + side * (4.0 + 0.40 * count + 3.4), DECK / 4 - 1.0), (14.0, 6.8, DECK / 2 + 2.0)))
    flights.append(((-105 - 3.6, 84, DECK / 2 - 1.0), (7.0, 8.0, DECK + 2.0)))
    boxes(b, "stairs", flights, stone)

    def pillar(x, y, height, whole=True, radius=0.95):
        """Fluted column on a bell; the broken ones end in a ragged drum."""
        z = DECK
        lathed(b, "base", x, y, [(radius * 1.75, z), (radius * 1.75, z + 0.35), (radius * 1.62, z + 0.45), (radius * 1.50, z + 1.0), (radius * 1.12, z + 1.55), (radius * 1.22, z + 1.65), (radius * 1.22, z + 1.95), (radius * 1.02, z + 2.05)], column, 28, (False, True))
        if height < 2.2:
            return
        steps = max(int(height / 2.6), 2)
        shaft = [(radius * (1.0 - 0.17 * (t / 19.0)), z + 2.05 + t) for t in np.linspace(0, height - 2.05, steps)]
        lathed(b, "shaft", x, y, shaft, column, 32, (False, True), 0.075, 20)
        if not whole:
            b.sphere("break", (x + 0.15, y, z + height), (radius * 0.78, radius * 0.70, 0.45), column, 10, 6)
            return
        top = z + height
        lathed(b, "bell", x, y, [(radius * 0.83, top), (radius * 1.10, top + 0.25), (radius * 1.02, top + 0.9), (radius * 0.86, top + 1.05), (radius * 0.86, top + 1.5)], column, 24)
        boxes(b, "volute", [((x, y, top + 2.35), (1.35, 1.35, 1.9))], column)
        for sx, sy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            for dz in (1.75, 2.95):
                p = Vector((x + sx * 0.74, y + sy * 0.74, top + dz))
                axis = Vector((sy, sx, 0)) * 0.62
                b.rod("volute", tuple(p - axis), tuple(p + axis), 0.30, column, 14)
        # Capital: two bulls, back to back.
        boxes(b, "back", [((x, y, top + 3.75), (3.1, 1.05, 0.95))], column)
        for side in (-1, 1):
            b.sphere("chest", (x + side * 1.55, y, top + 3.75), (0.72, 0.58, 0.80), column, 14, 10)
            b.sphere("neck", (x + side * 1.90, y, top + 4.45), (0.46, 0.40, 0.72), column, 12, 8)
            b.sphere("head", (x + side * 2.30, y, top + 4.85), (0.62, 0.30, 0.32), column, 12, 8)
            for w in (-1, 1):
                b.rod("horn", (x + side * 1.98, y + w * 0.22, top + 5.05), (x + side * 2.15, y + w * 0.46, top + 5.55), 0.09, column, 8, 0.3)
                b.rod("foreleg", (x + side * 1.75, y + w * 0.36, top + 3.35), (x + side * 2.15, y + w * 0.34, top + 3.05), 0.17, column, 8)

    def doorway(x, y, wide, tall, thick, turn=0.0, depth=2.2):
        """Stone door frame with the Egyptian cornice of the palaces."""
        c, s = math.cos(turn), math.sin(turn)
        at = lambda dx, z: (x + dx * c, y + dx * s, DECK + z)
        half = wide / 2 + thick / 2
        items = [(at(-half, tall / 2), (thick, depth, tall), turn), (at(half, tall / 2), (thick, depth, tall), turn), (at(0, tall + 0.6), (wide + 2 * thick, depth, 1.2), turn)]
        items += [(at(0, tall + 1.35), (wide + 2 * thick + 0.35, depth + 0.35, 0.3), turn), (at(0, tall + 1.7), (wide + 2 * thick + 0.8, depth + 0.8, 0.45), turn)]
        boxes(b, "doorway", items, stone)

    # Apadana: 6 by 6 columns in the hall and three porches of 12.
    ax, ay = -46.0, 26.0
    places = [(ax + (i - 2.5) * 8.65, ay + (j - 2.5) * 8.65) for i in range(6) for j in range(6)]
    porches = [(ax - 38.0 - 8.65 * r, ay + (j - 2.5) * 8.65) for r in range(2) for j in range(6)]
    porches += [(ax + 38.0 + 8.65 * r, ay + (j - 2.5) * 8.65) for r in range(2) for j in range(6)]
    porches += [(ax + (i - 2.5) * 8.65, ay + 38.0 + 8.65 * r) for r in range(2) for i in range(6)]
    # The floor of the hall lies higher than the court.
    boxes(b, "podium", [((ax, ay, DECK + 0.25), (62, 62, 0.5))], stone)
    whole = {(0, 1), (0, 4), (1, 2), (2, 0), (3, 5), (4, 3), (5, 1)}
    for k, (x, y) in enumerate(places):
        if (k // 6, k % 6) in whole:
            pillar(x, y, 17.2)
        else:
            pillar(x, y, float(rng.choice((0.0, 0.0, 3.2, 5.5, 8.0))), False)
    for k, (x, y) in enumerate(porches):
        if k in (1, 2, 4, 8, 13, 14, 16, 17, 21, 25, 28, 29):
            pillar(x, y, 17.2)
        else:
            pillar(x, y, float(rng.choice((0.0, 2.8, 4.6))), False)
    for sx in (-1, 1):
        for sy in (-1, 1):
            boxes(b, "tower", [((ax + sx * 37, ay + sy * 35, DECK + 1.6), (12, 9, 3.2)), ((ax + sx * 37, ay + sy * 35, DECK + 4.0), (8, 6, 2.6))], wall)

    # Eastern stairs of the Apadana with rows of guards and gift bearers.
    front = ax + 55.0
    boxes(b, "frieze", [((front, ay, DECK + 1.45), (2.6, 62, 2.9))], stone)
    steps = [((front + 2.7, ay + side * (5 + 0.45 * k), DECK + (14 - k) * 0.10), (2.8, 0.45, (14 - k) * 0.20)) for side in (-1, 1) for k in range(14)]
    boxes(b, "stairs", steps, stone)
    guard = [(-0.20, 0.0), (0.22, 0.0), (0.20, 0.10), (0.13, 0.12), (0.17, 0.62), (0.20, 1.02), (0.30, 0.95), (0.33, 1.02), (0.22, 1.18), (0.13, 1.26), (0.14, 1.38), (0.13, 1.55), (-0.11, 1.55), (-0.12, 1.38), (-0.08, 1.26), (-0.19, 1.16), (-0.18, 0.62), (-0.15, 0.12)]
    verts, faces = [], []
    for y in np.arange(-29.5, 29.6, 0.92):
        if abs(y) < 3.2:
            continue
        for level in (0.12, 1.55) if abs(y) > 13 else (1.55,):
            k = len(verts)
            flip = -1 if y > 0 else 1
            for out in (0.0, 0.14):
                verts += [(front + 1.31 + out, ay + y + flip * u, DECK + level + 0.82 * v) for u, v in guard]
            n = len(guard)
            faces.append(tuple(range(k + n, k + 2 * n)))
            faces += [(k + i, k + (i + 1) % n, k + n + (i + 1) % n, k + n + i) for i in range(n)]
            spear = len(verts)
            u = flip * 0.36
            verts += [(front + 1.32 + o, ay + y + u + d, DECK + level + z) for o in (0, 0.10) for d, z in ((-0.03, 0.0), (0.03, 0.0), (0.03, 1.38), (-0.03, 1.38))]
            faces += [(spear + 4, spear + 5, spear + 6, spear + 7), (spear, spear + 4, spear + 7, spear + 3), (spear + 1, spear + 2, spear + 6, spear + 5)]
    b.mesh("reliefs", verts, faces, carved, 20)

    # Gate of All Nations: winged bulls with human heads guard two doors.
    gx, gy = -52.0, 96.0

    def guardian(x, y, way, side):
        """Bull that strides out of a pier; the eastern pair has wings and crowns."""
        look = way
        boxes(b, "pier", [((x, y, DECK + 5.4), (6.4, 2.3, 10.8)), ((x, y, DECK + 11.1), (7.0, 2.9, 0.6))], wall)
        f = x + look * 3.2
        inner = y - side * 0.35
        b.sphere("body", (f - look * 1.2, inner, DECK + 4.6), (2.5, 1.25, 1.55), carved, 22, 14)
        b.sphere("chest", (f + look * 0.7, inner, DECK + 4.9), (1.05, 1.12, 1.55), carved, 20, 12)
        for dx, dy in ((1.05, -0.45), (0.55, 0.50), (-1.6, -0.45), (-2.4, 0.45)):
            foot = (f + look * dx, inner + dy, DECK)
            b.rod("limb", (foot[0], foot[1], DECK + 4.2), (foot[0], foot[1], DECK + 0.5), 0.42, carved, 14, 0.72)
            b.sphere("hoof", (foot[0] + look * 0.12, foot[1], DECK + 0.28), (0.42, 0.34, 0.30), carved, 12, 8)
        b.sphere("neck", (f + look * 1.0, inner, DECK + 6.4), (0.80, 0.85, 1.25), carved, 16, 10)
        if way > 0:
            b.sphere("head", (f + look * 1.35, inner, DECK + 7.7), (0.72, 0.62, 0.85), carved, 16, 12)
            b.sphere("beard", (f + look * 1.75, inner, DECK + 6.7), (0.40, 0.45, 0.85), carved, 14, 10)
            lathed(b, "crown", f + look * 1.25, inner, [(0.68, DECK + 8.2), (0.72, DECK + 9.3), (0.80, DECK + 9.45), (0.80, DECK + 9.65)], carved, 20)
        else:
            b.sphere("head", (f + look * 1.55, inner, DECK + 7.5), (0.95, 0.58, 0.68), carved, 16, 10)
            for w in (-1, 1):
                b.rod("horn", (f + look * 1.2, inner + w * 0.45, DECK + 8.0), (f + look * 1.5, inner + w * 0.85, DECK + 8.9), 0.14, carved, 8, 0.3)
        feathers = []
        for k in range(11):
            t = k / 10
            feathers.append(((f - look * (0.6 + 2.6 * t), y - side * 1.22, DECK + 6.0 + 2.6 * t ** 0.7 - 0.6 * t), (0.52, 0.22, 2.6 - 0.9 * t), look * 0.0))
        boxes(b, "wing", feathers, carved)

    for way, x in ((-1, gx - 12.5), (1, gx + 12.5)):
        for side in (-1, 1):
            # Each pair looks outwards: bulls to the west, crowned men to the east.
            guardian(x, gy + side * 3.2, way, side)
    for k, (dx, dy) in enumerate(((-5, -5), (5, -5), (-5, 5), (5, 5))):
        pillar(gx + dx, gy + dy, 14.6 if k != 1 else 5.0, k != 1)
    boxes(b, "bench", [((gx, gy + s * 12.2, DECK + 0.35), (22, 1.0, 0.7)) for s in (-1, 1)], stone)
    boxes(b, "remains", [((gx + dx, gy + s * 13.2, DECK + h / 2), (w, 1.6, h)) for s in (-1, 1) for dx, w, h in ((-7, 9, 2.4), (2, 7, 1.5), (8, 4, 3.0))], wall)

    # Hall of a hundred columns: bases in ten rows, doors and niches around.
    hx, hy = 48.0, 20.0
    boxes(b, "floor", [((hx, hy, DECK + 0.12), (70, 70, 0.24))], stone)
    for i in range(10):
        for j in range(10):
            x, y = hx + (i - 4.5) * 6.2, hy + (j - 4.5) * 6.2
            if (i, j) in ((2, 7), (7, 3)):
                pillar(x, y, 11.5, True, 0.55)
            else:
                lathed(b, "base", x, y, [(0.95, DECK + 0.24), (0.95, DECK + 0.5), (0.72, DECK + 1.1), (0.62, DECK + 1.25), (0.58, DECK + float(rng.uniform(1.3, 2.6)))], column, 14)
    for k in (-1, 1):
        for d in (-14.0, 14.0):
            doorway(hx + d, hy + k * 35.0, 2.6, 7.2, 1.5)
            doorway(hx + k * 35.0, hy + d, 2.6, 7.2, 1.5, math.pi / 2)
        for d in (-28.0, -21.0, -7.0, 0.0, 7.0, 21.0, 28.0):
            doorway(hx + d, hy + k * 35.0, 1.8, 2.6, 0.7, 0.0, 1.6)
            doorway(hx + k * 35.0, hy + d, 1.8, 2.6, 0.7, math.pi / 2, 1.6)

    # Tachara, the palace of Darius, on its own podium.
    tx, ty = -62.0, -48.0
    boxes(b, "podium", [((tx, ty, DECK + 1.2), (32, 42, 2.4)), ((tx, ty, DECK + 2.5), (33, 43, 0.25))], stone)
    steps = [((tx + side * (3 + 0.45 * k), ty - 23.0, DECK + (12 - k) * 0.10), (0.45, 3.6, (12 - k) * 0.20)) for side in (-1, 1) for k in range(12)]
    boxes(b, "stairs", steps, stone)
    keep, deck = len(b.parts), 2.6
    for d in (-9.0, -3.0, 3.0, 9.0):
        doorway(tx + d, ty + 9.0, 2.0, 5.4, 1.1, 0.0, 1.8)
        doorway(tx + d, ty - 9.0, 2.0, 5.4, 1.1, 0.0, 1.8)
    for d in (-5.0, 0.0, 5.0):
        for side in (-1, 1):
            doorway(tx + side * 12.0, ty + d, 1.8, 4.6, 1.0, math.pi / 2, 1.8)
    for i in range(4):
        for j in range(3):
            pillar(tx + (i - 1.5) * 5.0, ty + (j - 1) * 5.0, 0.0, False, 0.5)
    for ob in b.parts[keep:]:
        ob.location.z += deck

    # Hadish, the palace of Xerxes, and the treasury: foundations and doors.
    sx, sy = -48.0, -112.0
    boxes(b, "podium", [((sx, sy, DECK + 1.0), (58, 40, 2.0))], stone)
    keep = len(b.parts)
    for i in range(6):
        for j in range(6):
            pillar(sx + (i - 2.5) * 5.6, sy + (j - 2.5) * 5.6, float(rng.choice((0.0, 0.0, 2.4))), False, 0.52)
    for d in (-12.0, 0.0, 12.0):
        doorway(sx + d, sy + 18.2, 2.0, 5.2, 1.1)
        doorway(sx + d, sy - 18.2, 2.0, 5.2, 1.1)
    for ob in b.parts[keep:]:
        ob.location.z += 2.0
    for i in range(12):
        for j in range(8):
            lathed(b, "base", 26 + i * 5.6, -122 + j * 6.4, [(0.75, DECK), (0.75, DECK + 0.4), (0.5, DECK + 0.7)], column, 10)
    low = [((26 + 30.8, y, DECK + 0.6), (72, 1.6, 1.2)) for y in (-129, -100, -71)] + [((x, -100, DECK + 0.6), (1.6, 58, 1.2)) for x in (20, 57, 93)]
    low += [((4, y, DECK + 0.8), (2.2, 34, 1.6)) for y in (-60, 78)] + [((40, 78, DECK + 0.9), (52, 2.2, 1.8)), ((-8, -38, DECK + 0.7), (30, 2.0, 1.4))]
    boxes(b, "mudbrick", low, dust)
    # Fallen drums and blocks.
    for _ in range(46):
        x, y, a = rng.uniform(-96, 96), rng.uniform(-60, 72), rng.uniform(0, TAU)
        r = rng.uniform(0.45, 0.9)
        half = Vector((math.cos(a), math.sin(a), 0)) * rng.uniform(0.6, 1.4)
        c = Vector((x, y, DECK + r * 0.9))
        b.rod("drum", tuple(c - half), tuple(c + half), r, column, 14)
    boxes(b, "blocks", [((rng.uniform(-98, 98), rng.uniform(-140, 130), DECK + 0.45), (rng.uniform(0.8, 2.4), rng.uniform(0.7, 1.6), rng.uniform(0.7, 1.4)), rng.uniform(0, 3)) for _ in range(70)], wall)
    return b


# --------------------------------------------------------------------------
# Mosque
# --------------------------------------------------------------------------


def build_mosque(kit):
    """Friday mosque: a turquoise dome, two minarets and a court with arcades."""
    b, make = kit.Builder("mosque"), kit.material
    brick = make("tile_brick", (0.45, 0.33, 0.21), 0, 0.85, images=ashlar_images(kit, "brick", (0.45, 0.335, 0.215), 14, 512, 40, 0.5))
    tiles = make("tile_glaze", (0.02, 0.25, 0.35), 0, 0.25, images=pattern_images(kit, "glaze", (0.012, 0.060, 0.260), ((0.015, 0.33, 0.40), (0.72, 0.68, 0.52), (0.55, 0.36, 0.05)), 2))
    dome = make("tile_dome", (0.02, 0.38, 0.42), 0, 0.2, images=pattern_images(kit, "dome", (0.018, 0.33, 0.38), ((0.022, 0.40, 0.45), (0.012, 0.085, 0.30), (0.70, 0.66, 0.50)), 3))
    shade = make("shade", (0.055, 0.045, 0.036), 0, 0.9)
    gold = make("gold", (0.85, 0.56, 0.16), 1.0, 0.22)
    pave = make("tile_pave", (0.50, 0.46, 0.40), 0, 0.8, images=kit.tiled_images("pave", 512, (0.46, 0.42, 0.35), 0.05, 0.12, 15, 12))
    water = make("water", (0.02, 0.07, 0.09), 0.3, 0.05)
    boxes(b, "ground", [((0, 0, -2.6), (62, 62, 5.6))], pave)

    def portal(x, y, half, tall, turn, thick=5.0, frame=2.2, ink=tiles):
        """Tall iwan: a glazed frame around a pointed arch with a dark recess."""
        c, s = math.cos(turn), math.sin(turn)
        at = lambda u, d, z: (x + u * c - d * s, y + u * s + d * c, 0.2 + z)
        edge = arch(half, tall * 0.55, tall * 0.86)
        outer = [(-half - frame, 0.0), (-half - frame, tall), (half + frame, tall), (half + frame, 0.0)]
        n, m = len(edge), len(outer)
        ring = outer + edge[::-1]
        for d in (0.0, thick):
            b.mesh("frame", [at(u, d, z) for u, z in ring], [tuple(range(n + m))], ink)
        rows = [[at(u, d, z) for u, z in edge] for d in (0.0, thick * 0.92)]
        verts = rows[0] + rows[1]
        b.mesh("vault", verts, [(i, i + 1, n + i + 1, n + i) for i in range(n - 1)], brick)
        b.mesh("recess", rows[1], [tuple(range(n))], shade)
        for u in (-half - frame, half + frame):
            b.mesh("cheek", [at(u, 0, 0), at(u, thick, 0), at(u, thick, tall), at(u, 0, tall)], [(0, 1, 2, 3)], brick)
        b.mesh("cap", [at(u, d, tall) for u, d in ((-half - frame, 0), (half + frame, 0), (half + frame, thick), (-half - frame, thick))], [(0, 1, 2, 3)], brick)

    # Prayer hall with its dome on a drum.
    boxes(b, "hall", [((0, 17, 5.6), (34, 22, 11.0))], brick)
    boxes(b, "cornice", [((0, 17, 11.4), (34.8, 22.8, 0.7))], tiles)
    lathed(b, "drum", 0, 18, [(8.6, 11.0), (8.6, 13.0), (8.2, 13.2), (8.2, 16.4), (8.5, 16.6), (8.5, 17.2)], tiles, 48)
    for k in range(16):
        a = TAU * k / 16
        boxes(b, "window", [((8.22 * math.cos(a), 18 + 8.22 * math.sin(a), 14.7), (0.25, 1.1, 2.2), a)], shade)
    bulb = [(8.3, 17.2), (8.75, 18.4), (8.9, 19.8), (8.7, 21.4), (8.0, 23.2), (6.7, 25.0), (5.0, 26.7), (3.1, 28.1), (1.4, 29.2), (0.25, 30.0)]
    lathed(b, "dome", 0, 18, bulb, dome, 56, angle=60)
    lathed(b, "finial", 0, 18, [(0.25, 29.9), (0.45, 30.4), (0.12, 30.8), (0.35, 31.3), (0.08, 31.7), (0.05, 33.2)], gold, 14)
    portal(0, 0.5, 5.2, 17.0, 0.0, 6.0)
    # Minarets beside the great iwan.
    for side in (-1, 1):
        x, y = side * 9.2, 3.2
        lathed(b, "minaret", x, y, [(1.9, 0), (1.9, 17), (1.75, 17.2), (1.60, 29.0)], brick, 28)
        for z in (18.5, 21.5, 24.5):
            r = 1.75 - 0.15 * (z - 17) / 12
            lathed(b, "band", x, y, [(r + 0.02, z), (r + 0.07, z + 0.1), (r + 0.04, z + 1.5), (r, z + 1.6)], tiles, 28, (False, False))
        lathed(b, "gallery", x, y, [(1.6, 28.6), (2.5, 30.0), (2.6, 30.1), (2.6, 31.1), (2.45, 31.1), (2.45, 30.3), (1.3, 30.3)], tiles, 28)
        lathed(b, "lantern", x, y, [(1.25, 30.3), (1.2, 34.0), (1.45, 34.2)], brick, 20)
        lathed(b, "cap", x, y, [(1.35, 34.2), (1.5, 35.0), (1.25, 36.2), (0.6, 37.3), (0.08, 38.0)], dome, 24, angle=60)
        lathed(b, "finial", x, y, [(0.08, 37.9), (0.2, 38.3), (0.04, 38.7), (0.04, 39.4)], gold, 10)
    # Arcades around the court.
    for x, y, turn, count in ((-26, -14, -math.pi / 2, 5), (26, -14, math.pi / 2, 5), (0, -27, math.pi, 7)):
        c, s = math.cos(turn), math.sin(turn)
        for k in range(count):
            if turn == math.pi and k == count // 2:
                continue
            u = (k - (count - 1) / 2) * 5.6
            portal(x + u * c, y + u * s, 2.0, 6.0, turn, 4.0, 0.8, brick)
        boxes(b, "frieze", [((x - 2.0 * s, y + 2.0 * c, 6.45), (count * 5.6, 4.4, 0.55), turn)], tiles)
    portal(0, -27.5, 3.6, 11.0, math.pi, 4.4, 1.6)
    lathed(b, "pool", 0, -12, [(4.6, 0.2), (4.6, 0.75), (4.1, 0.75), (4.1, 0.55)], pave, 8, (False, False))
    lathed(b, "water", 0, -12, [(4.15, 0.55), (4.1, 0.56)], water, 8)
    return b


# --------------------------------------------------------------------------
# Old port of Bushehr
# --------------------------------------------------------------------------


def build_bushehr_harbour(kit):
    """Quay with wooden launches, old merchant houses and palms; sea at -X.

    The origin lies on the edge of the quay at sea level.
    """
    b, make = kit.Builder("bushehr_harbour"), kit.material
    quay = make("tile_quay", (0.42, 0.40, 0.36), 0, 0.85, images=ashlar_images(kit, "quay", (0.40, 0.37, 0.31), 21, 512, 8, 0.6))
    plaster = make("tile_coral", (0.62, 0.55, 0.43), 0, 0.9, images=kit.tiled_images("coral", 512, (0.60, 0.52, 0.40), 0.07, 0.35, 22))
    pale = make("pale", (0.74, 0.70, 0.62), 0, 0.85)
    blue = make("shutter_blue", (0.03, 0.20, 0.36), 0, 0.5)
    green = make("shutter_green", (0.05, 0.22, 0.15), 0, 0.5)
    timber = make("timber", (0.21, 0.115, 0.055), 0, 0.6)
    plank = make("tile_plank", (0.30, 0.17, 0.08), 0, 0.55, images=ashlar_images(kit, "plank", (0.27, 0.15, 0.070), 23, 512, 48, 0.5))
    white = make("white", (0.76, 0.77, 0.76), 0, 0.45)
    dark = make("dark", (0.03, 0.032, 0.035), 0.1, 0.7)
    trunk = make("trunk", (0.19, 0.135, 0.085), 0, 0.9)
    leaf = make("metal", (0.045, 0.095, 0.022), 0, 0.6)
    red = make("red", (0.45, 0.04, 0.03), 0, 0.5)
    lit = make("lit", (0.9, 0.8, 0.6), 0, 0.4, emission=(1.0, 0.80, 0.50))
    rng = np.random.default_rng(77)
    top = 2.4
    boxes(b, "quay", [((45, 0, top / 2 - 6), (90, 260, top + 12)), ((-32, 96, top / 2 - 7), (64, 11, top + 14))], quay)
    boxes(b, "edge", [((0.6, 0, top + 0.2), (1.2, 180, 0.4)), ((-32, 101, top + 0.2), (64, 0.8, 0.4))], pale)
    for y in np.arange(-120, 86, 9.0):
        lathed(b, "bollard", 2.6, y, [(0.30, top), (0.24, top + 0.5), (0.40, top + 0.6), (0.40, top + 0.75)], dark, 12)
        b.rod("fender", (-0.35, y + 4, 0.1), (-0.35, y + 4, top - 0.2), 0.32, dark, 12)
    # Lighthouse at the end of the mole.
    lathed(b, "light", -58, 96, [(2.6, top), (2.4, top + 1), (1.7, top + 12), (2.3, top + 12.4), (2.3, top + 13.2)], white, 28)
    for z in (3.4, 7.4):
        r = 2.42 - 0.064 * z
        lathed(b, "band", -58, 96, [(r + 0.03, top + z), (r - 0.09, top + z + 2)], red, 28, (False, False))
    lathed(b, "lamp", -58, 96, [(1.2, top + 13.2), (1.2, top + 15.2)], lit, 18)
    lathed(b, "hat", -58, 96, [(1.6, top + 15.2), (1.0, top + 16.2), (0.1, top + 16.9)], red, 18)

    def launch(x, y, turn, size, trim):
        """Wooden lenj with a high stern, a wheelhouse and a leaning mast."""
        keep, c, s = len(b.parts), math.cos(turn), math.sin(turn)
        rings = []
        for t in np.linspace(0, 1, 26):
            u = (t - 0.5) * 24
            beam = 3.3 * max(1 - abs(2 * t - 0.92) ** 2.6, 0.02) ** 0.62 if t > 0.46 else 3.3 * (0.72 + 0.28 * (t / 0.46) ** 0.8)
            sheer = 2.1 + 2.6 * max(t - 0.55, 0) ** 2 * 5 + 1.5 * max(0.35 - t, 0) ** 1.4 * 6
            keel = -1.5 + 3.4 * max(t - 0.8, 0) ** 1.6 * 9
            ring = []
            for k in range(13):
                v = k / 12
                ring.append((u, -beam * (1 - (1 - v) ** 2.6) ** 0.55 if v else 0.0, keel + (sheer - keel) * v))
            other = [(px, -py, pz) for px, py, pz in ring[-1:0:-1]]
            rings.append(ring + other)
        b.loft("hull", rings, plank, (True, True), 40)
        for t0 in (0.98, 0.86):
            for side in (-1, 1):
                line = []
                for ring in rings[1:-1]:
                    p = ring[int(12 * t0)] if side < 0 else ring[-int(12 * t0)]
                    line.append((p[0], p[1] * 1.012, p[2]))
                for p, q in zip(line[:-1:2], line[2::2]):
                    b.rod("rail", p, q, 0.10, trim, 6)
        b.box("house", (-7.4, 0, 4.7), (5.2, 4.0, 2.5), white, bevel=0.08)
        b.box("roof", (-7.4, 0, 6.05), (6.2, 4.8, 0.2), trim, bevel=0.05)
        boxes(b, "pane", [((-4.78, dy, 5.05), (0.06, 1.0, 0.9)) for dy in (-1.2, 0, 1.2)] + [((-8.6 + 1.6 * k, dy, 5.05), (1.0, 0.06, 0.8)) for k in range(3) for dy in (-2.02, 2.02)], dark)
        b.rod("mast", (1.5, 0, 1.0), (3.4, 0, 11.5), 0.17, timber, 10, 0.6)
        b.rod("yard", (-4.5, 0, 6.8), (7.5, 0, 12.5), 0.11, timber, 8, 0.6)
        for q in ((11.0, 0, 5.2), (-7.4, 1.8, 6.1), (-7.4, -1.8, 6.1)):
            b.rod("stay", (3.35, 0, 11.3), q, 0.025, dark, 5)
        boxes(b, "cargo", [((0.5 + 1.7 * k, dy, 2.35), (1.4, 1.5, 1.2)) for k in range(4) for dy in (-0.9, 0.9)], timber)
        for ob in b.parts[keep:]:
            ob.rotation_euler.z += turn
            px, py, pz = (v * size for v in ob.location)
            ob.scale = (size, size, size)
            ob.location = (x + px * c - py * s, y + px * s + py * c, pz)

    for x, y, turn, size, trim in ((-5.0, -66, math.pi / 2, 1.0, blue), (-5.4, -34, -math.pi / 2, 1.15, green), (-5.0, 2, math.pi / 2, 0.9, red), (-5.3, 34, math.pi / 2, 1.05, blue), (-34, 86, 0.0, 1.0, green), (-46, 34, 0.7, 1.1, blue)):
        launch(x, y, turn, size, trim)

    def house(x, y, wide, deep, floors, trim, tower):
        """Merchant house of coral stone with shutters, a balcony and a wind tower."""
        tall = floors * 4.6
        boxes(b, "house", [((x, y, top + tall / 2 - 0.5), (deep, wide, tall + 1.0))], plaster)
        boxes(b, "cornice", [((x, y, top + tall + 0.15), (deep + 0.5, wide + 0.5, 0.35))] + [((x, y, top + 4.6 * k), (deep + 0.25, wide + 0.25, 0.22)) for k in range(1, floors)], pale)
        boxes(b, "parapet", [((x + d * (deep / 2 - 0.2), y, top + tall + 0.9), (0.3, wide, 1.2)) for d in (-1, 1)] + [((x, y + d * (wide / 2 - 0.2), top + tall + 0.9), (deep, 0.3, 1.2)) for d in (-1, 1)], plaster)
        panes, blinds, frames = [], [], []
        bays = max(int(wide / 2.9), 2)
        for level in range(floors):
            for k in range(bays):
                yy = y + (k - (bays - 1) / 2) * wide / bays
                z = top + level * 4.6 + 2.2
                for d in (-1, 1):
                    face = x + d * deep / 2
                    panes.append(((face, yy, z), (0.10, 1.25, 2.9)))
                    frames.append(((face, yy, z + 1.62), (0.30, 1.75, 0.22)))
                    blinds += [((face + d * 0.09, yy + e * 0.92, z), (0.08, 0.62, 2.8)) for e in (-1, 1)]
            for k in range(max(int(deep / 3.4), 2)):
                n = max(int(deep / 3.4), 2)
                xx = x + (k - (n - 1) / 2) * deep / n
                for d in (-1, 1):
                    panes.append(((xx, y + d * wide / 2, top + level * 4.6 + 2.2), (1.15, 0.10, 2.8)))
                    blinds += [((xx + e * 0.88, y + d * (wide / 2 + 0.09), top + level * 4.6 + 2.2), (0.60, 0.08, 2.7)) for e in (-1, 1)]
        boxes(b, "pane", panes, dark)
        boxes(b, "shutter", blinds, trim)
        boxes(b, "lintel", frames, pale)
        # Shenashir: the wooden balcony with louvres over the street.
        span = wide * 0.62
        front = x - deep / 2 - 0.85
        boxes(b, "balcony", [((front, y, top + 4.7), (1.7, span, 0.22)), ((front, y, top + 8.3), (1.9, span + 0.3, 0.18))], timber)
        posts = np.linspace(-span / 2 + 0.1, span / 2 - 0.1, max(int(span / 1.5), 3))
        boxes(b, "balcony", [((front - 0.75, y + p, top + 6.5), (0.12, 0.12, 3.6)) for p in posts] + [((front - 0.75, y, top + z), (0.07, span, 0.09)) for z in (5.1, 5.45, 5.8, 7.9)], trim)
        for p in posts[::2]:
            b.rod("bracket", (x - deep / 2, y + p, top + 3.5), (front - 0.5, y + p, top + 4.6), 0.08, timber, 6)
        if tower:
            tx, ty = x + deep * 0.22, y + wide * 0.25
            boxes(b, "windtower", [((tx, ty, top + tall + 3.2), (3.2, 3.2, 6.4)), ((tx, ty, top + tall + 6.5), (3.7, 3.7, 0.3))], plaster)
            boxes(b, "slot", [((tx + d * 1.62, ty + e, top + tall + 4.6), (0.10, 0.42, 2.8)) for d in (-1, 1) for e in (-1.0, -0.33, 0.33, 1.0)] + [((tx + e, ty + d * 1.62, top + tall + 4.6), (0.42, 0.10, 2.8)) for d in (-1, 1) for e in (-1.0, -0.33, 0.33, 1.0)], dark)

    for x, y, wide, deep, floors, trim, tower in (
        (30, -98, 22, 17, 2, blue, True), (30, -68, 26, 18, 3, green, False), (30, -36, 20, 17, 2, blue, True), (30, -8, 24, 18, 3, blue, False),
        (30, 24, 24, 17, 2, green, True), (30, 56, 26, 18, 3, blue, True), (30, 92, 24, 17, 2, green, False),
        (66, -84, 24, 18, 2, green, False), (66, -48, 26, 18, 2, blue, True), (66, -12, 24, 18, 3, green, True), (66, 26, 26, 18, 2, blue, False), (66, 66, 28, 18, 2, blue, True),
    ):
        house(x, y, wide, deep, floors, trim, tower)

    def palm(x, y, tall):
        lean = rng.uniform(-0.06, 0.06, 2) * tall
        spine = [(x + lean[0] * t * t, y + lean[1] * t * t, top + tall * t) for t in np.linspace(0, 1, 7)]
        rings = [[(p[0] + r * math.cos(TAU * k / 9), p[1] + r * math.sin(TAU * k / 9), p[2]) for k in range(9)] for p, r in zip(spine, (0.36, 0.27, 0.25, 0.24, 0.23, 0.24, 0.30))]
        b.loft("trunk", rings, trunk, angle=30)
        head, verts, faces = spine[-1], [], []
        for k in range(17):
            a, rise = TAU * k / 17 + rng.uniform(-0.1, 0.1), rng.uniform(0.15, 1.15)
            size = rng.uniform(3.0, 3.9)
            c, s = math.cos(a), math.sin(a)
            base = len(verts)
            for i in range(7):
                t = i / 6
                out = size * (t - 0.18 * t * t * rise)
                z = head[2] + size * (rise * t - (0.55 + 0.55 * rise) * t * t)
                half = 0.42 * math.sin(math.pi * min(t * 0.92 + 0.08, 1)) ** 0.7
                for e, drop in ((-1, 0.22), (0, 0.0), (1, 0.22)):
                    verts.append((head[0] + out * c - e * half * s, head[1] + out * s + e * half * c, z - drop * half * 1.8))
            for i in range(6):
                for j in range(2):
                    q = base + i * 3 + j
                    faces.append((q, q + 1, q + 4, q + 3))
        b.mesh("fronds", verts, faces, leaf, 60)

    for y in np.arange(-112, 112, 14.0):
        palm(13.5 + rng.uniform(-0.6, 0.6), y, rng.uniform(7, 10.5))
    for y in (-100, -30, 6, 46, 84):
        palm(48.5, y, rng.uniform(6, 9))
    for y in np.arange(-105, 112, 28.0):
        b.rod("lamppost", (9, y, top), (9, y, top + 6.2), 0.08, dark, 8)
        boxes(b, "lantern", [((9, y, top + 6.5), (0.5, 0.5, 0.6))], lit)
    # Crates and drums that wait for the launches.
    boxes(b, "crates", [((rng.uniform(4, 9), y + rng.uniform(-3, 3), top + 0.6), (1.2, 1.2, 1.2), rng.uniform(0, 1.5)) for y in (-72, -70, -31, -29, 5, 7, 36) for _ in range(3)], timber)
    for y in (-60, -24, 14):
        for k in range(5):
            lathed(b, "drum", 5.2 + 0.7 * (k % 3), y + 0.7 * (k // 3), [(0.30, top), (0.30, top + 0.9)], blue if k % 2 else red, 12)
    return b


def models(kit):
    """Entries for the model table: builder, painted atlas, reduced levels."""
    entry = lambda build, *lods: (lambda: build(kit), False, lods)
    return {
        "terminal": entry(build_terminal, (0.35, 1.5), (0.10, 5.0)),
        "persepolis": entry(build_persepolis, (0.30, 1.2), (0.06, 6.0)),
        "mosque": entry(build_mosque, (0.35, 1.0), (0.08, 4.0)),
        "bushehr_harbour": entry(build_bushehr_harbour, (0.35, 1.0), (0.08, 5.0)),
    }
