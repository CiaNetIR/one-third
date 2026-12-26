"""Three cars that can be driven: a Peugeot 206, a Peugeot Pars and a sports saloon.

Modelling frame: +Y ahead, +X right, +Z up, in metres. The origin lies on the
ground in the middle of the wheelbase. A body is one smooth skin through
stations along the car; glass, lamps, gaps and badges are cut to shape and laid
on it. The client turns the groups "wheel_*" and shows the groups "on_*" while
their lamps are lit.
"""

import base64
import math
import os

import brand
import numpy as np
from mathutils import Vector

TAU = math.tau
FONT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "crates", "desktop-app", "src", "fonts", "Vazirmatn-Medium-subset.b64")


def curve(table):
    """Monotone cubic through (station, value) pairs, from the front backwards."""
    table = sorted(table)
    xs, ys = np.array([p[0] for p in table]), np.array([p[1] for p in table])
    h, d = np.diff(xs), np.diff(ys) / np.diff(xs)
    m = np.zeros(len(xs))
    m[0], m[-1] = d[0], d[-1]
    for i in range(1, len(xs) - 1):
        if d[i - 1] * d[i] > 0:
            a, c = 2 * h[i] + h[i - 1], h[i] + 2 * h[i - 1]
            m[i] = (a + c) / (a / d[i - 1] + c / d[i])

    def at(x):
        x = min(max(x, xs[0]), xs[-1])
        i = min(max(int(np.searchsorted(xs, x)) - 1, 0), len(h) - 1)
        t = (x - xs[i]) / h[i]
        return float(
            (1 + 2 * t) * (1 - t) ** 2 * ys[i] + t * (1 - t) ** 2 * h[i] * m[i]
            + t * t * (3 - 2 * t) * ys[i + 1] + t * t * (t - 1) * h[i] * m[i + 1]
        )

    return at


def spline(points, steps):
    """Quadratic B-spline that starts and ends in the first and last point."""
    out = []
    n = len(points)
    for i in range(1, n - 1):
        a = points[0] if i == 1 else tuple((p + q) / 2 for p, q in zip(points[i - 1], points[i]))
        c = points[-1] if i == n - 2 else tuple((p + q) / 2 for p, q in zip(points[i], points[i + 1]))
        for k in range(steps):
            t = k / steps
            out.append(tuple((1 - t) ** 2 * p + 2 * t * (1 - t) * q + t * t * r for p, q, r in zip(a, points[i], c)))
    out.append(points[-1])
    return out


class Shape:
    """Outline curves of one body."""

    def __init__(self, top, width, belt, roof, floor):
        self.top, self.width, self.belt_line = curve(top), curve(width), curve(belt)
        self.roof, self.floor = curve(roof), curve(floor)
        self.front, self.back = max(p[0] for p in top), min(p[0] for p in top)

    def belt(self, y):
        return min(self.belt_line(y), self.top(y) - 0.05)

    def section(self, y):
        """Half of the outline at a station, from the keel to the roof."""
        w, top, low, belt = self.width(y), self.top(y), self.floor(y), self.belt(y)
        belt = max(belt, low + 0.55 * (top - low))
        tall = min(max((top - belt) / 0.45, 0), 1)
        roof = (1 - tall) * 0.86 * w + tall * self.roof(y)
        side = belt - low
        points = [
            (0, low), (0.55 * w, low), (0.90 * w, low), (0.975 * w, low + 0.10 * side), (0.995 * w, low + 0.30 * side),
            (1.002 * w, low + 0.52 * side), (1.012 * w, low + 0.74 * side), (1.008 * w, low + 0.785 * side), (0.978 * w, low + 0.80 * side), (0.976 * w, low + 0.93 * side),
            (0.945 * w, belt + 0.01), (0.945 * w + (roof - 0.945 * w) * 0.5, belt + (top - belt) * 0.52),
            (roof * 1.01, top - 0.16 * (top - belt) - 0.012), (roof * 0.86, top - 0.004), (roof * 0.45, top + 0.004), (0, top + 0.004),
        ]
        return spline(points, 4)


def flakes(kit, name, colour, seed):
    """Metallic paint: fine glittering flakes under a clear coat."""
    size = 256
    rng = np.random.default_rng(seed)
    glint = rng.random((size, size)) ** 6
    albedo = np.array(colour)[None, None] * (0.90 + 0.55 * glint)[..., None]
    rough = np.clip(0.22 + 0.05 * rng.normal(size=(size, size)), 0.12, 0.4)
    metal = np.clip(0.35 + 0.5 * glint, 0, 1)
    tilt = 0.5 + 0.018 * rng.normal(size=(size, size, 2))
    normal = np.dstack([tilt, np.ones((size, size))])
    images = (
        kit.to_image(f"{name}_albedo", np.clip(albedo, 0, 1), True),
        kit.to_image(f"{name}_orm", np.dstack([np.ones_like(rough), rough, metal]), False),
        kit.to_image(f"{name}_normal", normal, False),
    )
    return kit.material(f"tile_flake_{name}", colour, 0.4, 0.22, images=images)


class Car:
    """Body, trim and wheels of one car."""

    def __init__(self, kit, name, shape, axle, tyre, colour, seed):
        self.kit, self.b, self.shape = kit, kit.Builder(name), shape
        self.axle, self.radius = axle, tyre[0]
        make = kit.material
        self.paint = flakes(kit, name, colour, seed)
        self.black = make("trim", (0.020, 0.021, 0.023), 0, 0.55)
        self.seal = make("seal", (0.010, 0.010, 0.011), 0, 0.42)
        self.gap = make("gap", (0.006, 0.006, 0.007), 0, 0.9)
        self.glass = make("window", (0.012, 0.016, 0.019), 0.35, 0.035)
        self.chrome = make("chrome", (0.78, 0.79, 0.80), 1.0, 0.09)
        self.silver = make("alloy", (0.55, 0.56, 0.58), 1.0, 0.26)
        self.lens = make("lens", (0.62, 0.66, 0.70), 0.75, 0.05)
        self.red = make("tail_red", (0.40, 0.006, 0.008), 0.15, 0.08)
        self.amber = make("tail_amber", (0.70, 0.20, 0.01), 0.1, 0.1)
        self.white = make("plate_white", (0.80, 0.81, 0.80), 0, 0.35)
        self.blue = make("plate_blue", (0.01, 0.05, 0.38), 0, 0.35)
        self.rubber = make("tyre", (0.014, 0.014, 0.015), 0, 0.86)
        self.disc = make("steel", (0.36, 0.36, 0.37), 1.0, 0.34)
        self.shine = make("shine", (1, 1, 1), 0, 0.2, emission=(1.0, 0.94, 0.82))
        self.stop = make("stop", (1, 0.05, 0.03), 0, 0.2, emission=(1.0, 0.035, 0.02))
        self.body(tyre)

    def body(self, tyre):
        import bpy

        b, shape = self.b, self.shape
        middle = np.linspace(-1, 1, 125)
        # Stations crowd at both ends, where the bumpers curve.
        bent = np.sign(middle) * (1 - (1 - np.abs(middle)) ** 1.35)
        half = (shape.front - shape.back) / 2
        rings = []
        for y in (shape.front + shape.back) / 2 - half * bent:
            right = shape.section(float(y))
            left = [(-x, z) for x, z in right[-2:0:-1]]
            rings.append([(x, float(y), z) for x, z in right + left])
        shell = b.loft("shell", rings, self.paint, angle=42)
        # Wheel arches are cut out of the body.
        reach = self.radius + 0.062
        cutters = []
        for y in (self.axle, -self.axle):
            for side in (-1, 1):
                ring = lambda x: [(side * x, y + reach * math.cos(TAU * k / 56), self.radius + reach * math.sin(TAU * k / 56)) for k in range(56)]
                cutters.append(b.loft("arch", [ring(0.50), ring(1.3)], self.paint))
        shell.data.materials.append(self.gap)
        for cutter in cutters:
            cutter.data.materials.append(self.gap)
            for p in cutter.data.polygons:
                p.material_index = 1
            mod = shell.modifiers.new("cut", "BOOLEAN")
            mod.operation, mod.solver, mod.object = "DIFFERENCE", "EXACT", cutter
        bpy.context.view_layer.update()
        done = bpy.data.meshes.new_from_object(shell.evaluated_get(bpy.context.evaluated_depsgraph_get()))
        for ob in [shell, *cutters]:
            b.parts.remove(ob)
            bpy.data.objects.remove(ob)
        points = [tuple(v.co) for v in done.vertices]
        kinds = {"body": [], "arches": [], "floor": []}
        for p in done.polygons:
            low = max(points[i][2] for i in p.vertices) < shape.floor(p.center.y) + 0.055
            kind = "arches" if p.material_index == 1 else "floor" if low else "body"
            kinds[kind].append(tuple(p.vertices))
        made = {}
        for kind, material in (("body", self.paint), ("arches", self.gap), ("floor", self.black)):
            used = sorted({i for f in kinds[kind] for i in f})
            index = {v: i for i, v in enumerate(used)}
            made[kind] = b.mesh(kind, [points[i] for i in used], [tuple(index[i] for i in f) for f in kinds[kind]], material, 42)
        self.fix(made["body"], lambda c: Vector((c.x, 0, c.z - 0.6)))
        self.fix(made["floor"], lambda c: Vector((0, 0, -1)))
        self.tree = brand.surface_of([made["body"], made["floor"]])
        # A thin lip runs around every arch.
        for y in (self.axle, -self.axle):
            for side in (-1, 1):
                for k in range(26):
                    a0, a1 = (math.pi * (-0.08 + 1.16 * (k + q) / 26) for q in (0, 1))
                    p, q = ((y + (reach + 0.004) * math.cos(a), self.radius + (reach + 0.004) * math.sin(a)) for a in (a0, a1))
                    ends = [self.at("side", side * v, z, side) for v, z in (p, q)]
                    if min(p[1], q[1]) > self.shape.floor(y) + 0.02:
                        b.rod("lip", ends[0][0], ends[1][0], 0.009, self.paint, 6)

    @staticmethod
    def fix(ob, outward):
        """Turns a sheet over if its faces look inwards."""
        score = sum((p.normal.dot(outward(p.center).normalized()) * p.area for p in ob.data.polygons), 0.0)
        if score < 0:
            ob.data.flip_normals()

    def view(self, name, side=1):
        """Projection of flat coordinates onto the body from one direction."""
        right, up = {
            "front": ((-1, 0, 0), (0, 0, 1)), "rear": ((1, 0, 0), (0, 0, 1)),
            "side": ((0, side, 0), (0, 0, 1)), "top": ((1, 0, 0), (0, 1, 0)),
        }[name]
        return brand.onto(self.tree, (0, 0, 0), right, up, 5.0)

    def at(self, name, x, y, side=1):
        return self.view(name, side)(x, y)

    def lay(self, name, polygons, material, lift=0.003, side=1, step=0.05):
        """Lays shapes on the body; the front view takes x to the left."""
        return brand.decal(self.b, "trim", polygons, self.view(name, side), material, lift, step)

    def both(self, name, polygon, material, lift=0.003, step=0.05):
        for s in (-1, 1):
            self.lay(name, [[(s * x, z) for x, z in polygon]], material, lift, step=step)

    def sides(self, polygons, material, lift=0.003, step=0.05):
        """Shapes in (station, height) on both flanks."""
        for s in (-1, 1):
            self.lay("side", [[(s * y, z) for y, z in p] for p in polygons], material, lift, s, step)

    def seam(self, points, name="side", width=0.007):
        """Gap between two panels, on both sides."""
        pieces = brand.line(points, width)
        for piece in pieces:
            if name == "side":
                self.sides([piece], self.gap, 0.0015, 0.08)
            else:
                self.both(name, piece, self.gap, 0.0015, 0.08)

    def windows(self, ranges, rail=0.095):
        """Side windows between the belt and the roof, one per range."""
        shape = self.shape
        for front, back in ranges:
            ys = np.linspace(front, back, 22)
            pairs = [(y, shape.belt(y) + 0.028, shape.top(y) - rail) for y in map(float, ys)]
            pairs = [p for p in pairs if p[2] > p[1] + 0.02]
            pane = [(y, low) for y, low, _ in pairs] + [(y, high) for y, _, high in reversed(pairs)]
            self.sides([brand.grown(pane, 0.016)], self.seal, 0.002)
            self.sides([pane], self.glass, 0.005)

    def screen(self, name, low, high, foot, head, rounding=0.03):
        """Windscreen or rear window as (half width, height) corners."""
        pane = [(-foot, low), (-foot * 0.5, low - 0.012), (0, low - 0.018), (foot * 0.5, low - 0.012), (foot, low),
                (head, high), (head * 0.5, high + 0.012), (0, high + 0.016), (-head * 0.5, high + 0.012), (-head, high)]
        pane = brand.smoothed(pane, 2, 0.16)
        self.lay(name, [brand.grown(pane, 0.020)], self.seal, 0.002)
        self.lay(name, [pane], self.glass, 0.005)

    def text(self, string, name, x, z, size, material, lift=0.007):
        """Raised lettering on the front or the rear."""
        point, normal = self.at(name, x, z)
        right = Vector((1, 0, 0)) if name == "rear" else Vector((-1, 0, 0))
        up = normal.cross(right).normalized()
        self.b.lettering(string, point + normal * lift, right, up, size, material)

    def lamp(self, name, polygon, reflectors, lit):
        """Headlight or tail light: dark housing, bright optics, lit parts."""
        self.both(name, brand.grown(polygon, 0.012), self.seal, 0.002, 0.03)
        self.both(name, polygon, self.lens if name == "front" else self.red, 0.005, 0.03)
        for x, z, r in reflectors:
            ring = [(x + r * math.cos(TAU * k / 28), z + r * math.sin(TAU * k / 28)) for k in range(28)]
            inner = [(x + r * 0.78 * math.cos(TAU * k / 28), z + r * 0.78 * math.sin(TAU * k / 28)) for k in range(28)]
            self.both(name, ring, self.black, 0.008, 0.04)
            self.both(name, inner, self.chrome, 0.011, 0.04)
        group, material = ("on_lamp", self.shine) if name == "front" else ("on_brake", self.stop)
        with self.b.group(group, (0, 0, 0), (1, 0, 0)):
            for shape in lit:
                self.both(name, shape, material, 0.014, 0.04)

    def reverse(self, polygon):
        self.both("rear", polygon, self.white, 0.008, 0.04)
        with self.b.group("on_reverse", (0, 0, 0), (1, 0, 0)):
            self.both("rear", polygon, self.shine, 0.012, 0.04)

    def plate(self, name, z, wide=0.52):
        """Iranian number plate: white with a blue band at its left edge."""
        point, normal = self.at(name, 0, z)
        ahead = 1 if name == "front" else -1
        y = max(point.y * ahead, max(self.at(name, s * wide * 0.4, z + d)[0].y * ahead for s in (-1, 1) for d in (-0.04, 0.04))) * ahead + 0.012 * ahead
        b = self.b
        b.box("plate", (0, y, z), (wide + 0.02, 0.012, 0.125), self.black, bevel=0.003)
        b.box("plate", (0, y + 0.005 * ahead, z), (wide, 0.010, 0.108), self.white, bevel=0.002)
        right = Vector((-ahead, 0, 0))
        face = lambda x: Vector((0, y + 0.0118 * ahead, z)) + right * x
        b.box("plate", face(-wide / 2 + 0.025), (0.045, 0.003, 0.104), self.blue)
        up = Vector((0, 0, 1))
        for string, x, size in PLATE:
            persian(b, string, face(x * wide / 0.52) + Vector((0, 0.0012 * ahead, 0)), right, up, size, self.gap)
        b.box("plate", face(0.145 * wide / 0.52), (0.004, 0.002, 0.10), self.gap)

    def wheel(self, group, x, y, width, rim, style):
        """Tyre, rim with spokes, brake disc and hub; the axle runs along x."""
        b, side, r0 = self.b, 1 if x > 0 else -1, self.radius
        w = width / 2

        def ring(px, r, n=44):
            return [(x + side * px, y + r * math.cos(TAU * k / n), r0 + r * math.sin(TAU * k / n)) for k in range(n)]

        with b.group(group, (x, y, r0), (1, 0, 0)):
            wall = [(-w * 0.80, rim), (-w * 0.98, rim + 0.25 * (r0 - rim)), (-w, rim + 0.55 * (r0 - rim)), (-w * 0.90, r0 - 0.010)]
            tread = []
            for u in (-0.55, -0.18, 0.18, 0.55):
                tread += [(w * (u - 0.07), r0), (w * (u - 0.05), r0 - 0.008), (w * (u + 0.05), r0 - 0.008), (w * (u + 0.07), r0)]
            b.loft("tyre", [ring(px, r) for px, r in wall + tread + [(-p, r) for p, r in reversed(wall)]], self.rubber, (False, False), 34)
            barrel = [(-w * 0.80, rim + 0.004), (-w * 0.78, rim - 0.014), (w * 0.45, rim - 0.022), (w * 0.72, rim - 0.012), (w * 0.84, rim + 0.002), (w * 0.80, rim + 0.010)]
            b.loft("barrel", [ring(px, r) for px, r in barrel], self.silver, (False, False), 30)
            b.loft("back", [ring(-w * 0.45, rim - 0.018), ring(-w * 0.44, 0.02)], self.gap, (False, True), 30)
            b.loft("disc", [ring(-w * 0.10, rim * 0.72), ring(-w * 0.10 + 0.012, rim * 0.72), ring(-w * 0.10 + 0.012, rim * 0.35)], self.disc, (False, False), 20)
            spokes, twin, broad, dish = style
            for k in range(spokes):
                for lean in ((-1, 1) if twin else (0,)):
                    a = TAU * k / spokes + lean * twin
                    rows = []
                    for t in np.linspace(0, 1, 6):
                        r = 0.035 + (rim - 0.045) * t
                        turn = a - lean * twin * 0.55 * (1 - t)
                        out = w * (0.62 - dish * math.sin(math.pi * min(t * 0.9 + 0.1, 1)) + 0.14 * t)
                        half = broad * (1.15 - 0.45 * math.sin(math.pi * t) + 0.10 * t)
                        c, s = math.cos(turn), math.sin(turn)
                        rows.append([
                            (x + side * px, y + r * c - q * s, r0 + r * s + q * c)
                            for px, q in ((out - 0.028, -half), (out - 0.006, -half), (out + 0.004, -half * 0.55), (out + 0.004, half * 0.55), (out - 0.006, half), (out - 0.028, half))
                        ])
                    b.loft("spoke", rows, self.silver, angle=28)
            hub = [(w * 0.30, 0.062), (w * 0.62, 0.060), (w * 0.70, 0.050), (w * 0.72, 0.030)]
            b.loft("hub", [ring(px, r, 28) for px, r in hub], self.silver, (True, True), 25)
            b.loft("cap", [ring(w * 0.70, 0.029, 24), ring(w * 0.76, 0.027, 24)], self.black, (False, True), 25)
            for k in range(5):
                a = TAU * (k + 0.5) / 5
                c = (x + side * w * 0.60, y + 0.048 * math.cos(a), r0 + 0.048 * math.sin(a))
                b.rod("bolt", c, (c[0] + side * 0.012, c[1], c[2]), 0.0075, self.chrome, 6)

    def wheels(self, tyre, rim, style):
        width = tyre[1]
        for end, y in (("f", self.axle), ("r", -self.axle)):
            for side, tag in ((1, "r"), (-1, "l")):
                x = side * (self.shape.width(y) - width / 2 - 0.018)
                self.wheel(f"wheel_{end}{tag}", x, y, width, rim, style)

    def mirrors(self, y, z, material=None):
        for side in (-1, 1):
            point, _ = self.at("side", side * y, z, side)
            x = point.x + side * 0.115
            self.b.rod("stalk", tuple(point - Vector((side * 0.02, 0, 0))), (x, y - 0.01, z + 0.03), 0.018, self.black, 10, 0.8)
            rows = []
            for t, k in ((0, 0.30), (0.12, 0.70), (0.4, 0.96), (0.8, 1.0), (1.0, 0.95)):
                rows.append([(x + 0.098 * k * math.copysign(abs(math.cos(a)) ** 0.7, math.cos(a)), y + 0.055 - 0.115 * t, z + 0.055 + 0.064 * k * math.copysign(abs(math.sin(a)) ** 0.7, math.sin(a)))
                             for a in (TAU * j / 28 for j in range(28))])
            self.b.loft("mirror", rows, material or self.paint, angle=50)
            back = [(px * 0.9 + x * 0.1, y - 0.0615, pz * 0.9 + (z + 0.055) * 0.1) for px, _, pz in rows[-1]]
            self.b.mesh("mirrorglass", back, [tuple(range(28))[::1]], self.chrome)

    def handles(self, places):
        for y, z in places:
            for side in (-1, 1):
                p, n = self.at("side", side * y, z, side)
                self.lay("side", [brand.moved([brand.rounded(0.17, 0.05, 0.02)], side * y, z, 1)[0]], self.gap, 0.002, side)
                self.b.box("handle", tuple(p + n * 0.016), (0.022, 0.155, 0.026), self.paint, (0, 0, math.atan2(n.y, n.x) if side > 0 else math.atan2(-n.y, -n.x)), 0.008)

    def wipers(self, z, spread):
        for x0, x1 in ((0.10, 0.10 + spread), (-0.52, -0.52 + spread)):
            p, n = self.at("front", x0, z)
            q, m = self.at("front", x1, z + 0.035)
            self.b.rod("wiper", tuple(p + n * 0.016), tuple(q + m * 0.016), 0.007, self.black, 6)

    def exhaust(self, places, radius):
        for x, z in places:
            y = self.at("rear", x, z)[0].y
            ring = lambda dy, r: [(x + r * math.cos(TAU * k / 28), y + dy, z + r * math.sin(TAU * k / 28)) for k in range(28)]
            self.b.loft("tip", [ring(0.06, radius), ring(-0.035, radius), ring(-0.037, radius * 0.86), ring(0.03, radius * 0.84)], self.chrome, (False, False), 30)
            self.b.loft("tip", [ring(0.0, radius * 0.86), ring(0.001, radius * 0.1)], self.gap, (False, True), 30)


# Text, place and size of the characters on a number plate.
PLATE = (("۲۴", -0.135, 0.092), ("ب", -0.055, 0.088), ("۶۱۸", 0.055, 0.092), ("۴۹", 0.205, 0.070))


def persian(b, string, centre, right, up, size, material):
    """Lettering in the typeface of the game, which has Persian figures."""
    import bpy

    path = os.path.join(bpy.app.tempdir, "figures.ttf")
    if not os.path.exists(path):
        with open(FONT, "rb") as source, open(path, "wb") as target:
            target.write(base64.b64decode(source.read()))
    data = bpy.data.curves.new("text", "FONT")
    data.font = bpy.data.fonts.load(path, check_existing=True)
    data.body, data.size, data.resolution_u = string, size, 2
    data.align_x, data.align_y = "CENTER", "CENTER"
    ob = bpy.data.objects.new("text", data)
    bpy.context.scene.collection.objects.link(ob)
    bpy.context.view_layer.update()
    me = bpy.data.meshes.new_from_object(ob)
    bpy.data.objects.remove(ob)
    verts = [Vector(centre) + right * v.co.x + up * v.co.y for v in me.vertices]
    out = right.cross(up)
    sheet = b.mesh("figures", verts, [tuple(p.vertices) for p in me.polygons], material)
    if sheet.data.polygons and sum(p.normal.dot(out) * p.area for p in sheet.data.polygons) < 0:
        sheet.data.flip_normals()


# The lion that stands on its hind legs, inside a square of size one.
LION = [
    (0.02, 0.50), (0.14, 0.47), (0.22, 0.38), (0.33, 0.36), (0.28, 0.28), (0.17, 0.25), (0.17, 0.17), (0.30, 0.20), (0.41, 0.28), (0.46, 0.20),
    (0.34, 0.09), (0.20, 0.05), (0.19, -0.04), (0.33, -0.05), (0.42, 0.03), (0.47, -0.06), (0.35, -0.17), (0.19, -0.16), (0.14, -0.24),
    (0.24, -0.33), (0.21, -0.43), (0.30, -0.50), (0.09, -0.50), (0.08, -0.36), (0.00, -0.29), (-0.10, -0.37), (-0.12, -0.50), (-0.31, -0.50),
    (-0.24, -0.42), (-0.24, -0.29), (-0.20, -0.17), (-0.31, -0.09), (-0.38, 0.05), (-0.34, 0.19), (-0.42, 0.30), (-0.33, 0.31), (-0.27, 0.19),
    (-0.29, 0.06), (-0.22, -0.02), (-0.18, 0.12), (-0.20, 0.27), (-0.13, 0.42),
]


def lion_badge(car, name, z, size):
    """Shield with the lion in chrome, on the nose or the tail."""
    place = car.view(name)
    shield = [(-0.62, 0.66), (0.62, 0.66), (0.62, -0.18), (0.40, -0.52), (0.0, -0.76), (-0.40, -0.52), (-0.62, -0.18)]
    shield = brand.smoothed(shield, 1, 0.12)
    for scale, material, lift in ((1.12, car.chrome, 0.007), (1.0, car.blue, 0.010)):
        brand.decal(car.b, "badge", brand.moved([shield], 0, z, size * scale), place, material, lift, 0.05)
    brand.decal(car.b, "badge", brand.moved([LION], 0, z, size), place, car.chrome, 0.013, 0.05)


def roundel(car, name, z, size):
    """Round badge in blue and white quarters."""
    place = car.view(name)
    disc = lambda r: [(r * math.cos(TAU * k / 40), r * math.sin(TAU * k / 40)) for k in range(40)]
    for r, material, lift in ((0.52, car.chrome, 0.006), (0.49, car.seal, 0.008), (0.33, car.chrome, 0.010), (0.31, car.white, 0.012)):
        brand.decal(car.b, "badge", brand.moved([disc(r)], 0, z, size), place, material, lift, 0.05)
    for k in (0, 2):
        quarter = [(0, 0)] + [(0.31 * math.cos(math.pi / 2 * (k + i / 8)), 0.31 * math.sin(math.pi / 2 * (k + i / 8))) for i in range(9)]
        brand.decal(car.b, "badge", brand.moved([quarter], 0, z, size), place, car.blue, 0.014, 0.05)


def build_206(kit):
    """Peugeot 206, five doors, 3.84 m long."""
    shape = Shape(
        top=[(1.92, 0.50), (1.905, 0.60), (1.87, 0.67), (1.78, 0.725), (1.55, 0.80), (1.25, 0.875), (0.98, 0.935), (0.66, 1.125), (0.32, 1.315), (0.08, 1.385), (-0.30, 1.425),
             (-0.75, 1.420), (-1.15, 1.370), (-1.40, 1.300), (-1.60, 1.110), (-1.76, 0.945), (-1.84, 0.86), (-1.89, 0.70), (-1.92, 0.50)],
        width=[(1.92, 0.44), (1.90, 0.58), (1.84, 0.68), (1.70, 0.755), (1.45, 0.805), (1.22, 0.825), (0.70, 0.815), (0.0, 0.822), (-0.80, 0.822), (-1.22, 0.830), (-1.55, 0.785), (-1.78, 0.70), (-1.88, 0.61), (-1.92, 0.46)],
        belt=[(1.92, 0.60), (0.98, 0.875), (0.30, 0.900), (-0.60, 0.935), (-1.30, 0.985), (-1.92, 0.90)],
        roof=[(1.92, 0.50), (0.5, 0.56), (-0.2, 0.575), (-1.0, 0.560), (-1.4, 0.54), (-1.92, 0.55)],
        floor=[(1.92, 0.34), (1.89, 0.27), (1.80, 0.215), (1.40, 0.19), (0, 0.18), (-1.40, 0.20), (-1.80, 0.24), (-1.89, 0.30), (-1.92, 0.36)],
    )
    tyre = (0.29, 0.185)
    car = Car(kit, "car_206", shape, 1.22, tyre, (0.36, 0.010, 0.014), 1)
    car.wheels(tyre, 0.195, (8, 0, 0.024, 0.10))
    car.screen("front", 0.965, 1.300, 0.635, 0.475)
    car.screen("rear", 1.000, 1.285, 0.560, 0.455)
    car.windows([(0.80, 0.02), (-0.06, -0.72), (-0.77, -1.20)])
    # Almond headlights that sweep back along the wings.
    eye = brand.smoothed([(0.335, 0.605), (0.50, 0.575), (0.690, 0.610), (0.745, 0.730), (0.700, 0.765), (0.560, 0.735), (0.40, 0.670)], 2)
    car.lamp("front", eye, [(0.525, 0.650, 0.052), (0.640, 0.680, 0.044)],
             [[(x + 0.043 * math.cos(TAU * k / 20), z + 0.043 * math.sin(TAU * k / 20)) for k in range(20)] for x, z in ((0.525, 0.650), (0.640, 0.680))])
    # The wide mouth, fog lights and black strips of the bumpers.
    mouth = brand.smoothed([(-0.47, 0.395), (-0.30, 0.310), (0.30, 0.310), (0.47, 0.395), (0.36, 0.455), (-0.36, 0.455)], 2)
    car.lay("front", [mouth], car.black, 0.003)
    for z in (0.350, 0.385, 0.420):
        car.lay("front", [[(-0.36, z - 0.005), (0.36, z - 0.005), (0.36, z + 0.005), (-0.36, z + 0.005)]], car.gap, 0.006)
    car.both("front", brand.moved([brand.rounded(0.12, 0.075, 0.035)], 0.565, 0.375, 1)[0], car.black, 0.003, 0.03)
    car.both("front", brand.moved([brand.rounded(0.085, 0.052, 0.025)], 0.565, 0.375, 1)[0], car.lens, 0.006, 0.03)
    slot = brand.smoothed([(-0.27, 0.600), (0.27, 0.600), (0.23, 0.632), (-0.23, 0.632)], 1)
    car.lay("front", [slot], car.black, 0.003)
    car.both("front", [(0.315, 0.475), (0.70, 0.500), (0.70, 0.535), (0.315, 0.510)], car.black, 0.003)
    lion_badge(car, "front", 0.688, 0.075)
    car.plate("front", 0.515)
    # Tail: tall lamps in the corners, the lion and the name on the hatch.
    tail = brand.smoothed([(0.535, 0.735), (0.665, 0.730), (0.735, 0.800), (0.700, 0.985), (0.655, 1.000), (0.600, 0.900)], 2)
    car.lamp("rear", tail, [], [brand.smoothed([(0.590, 0.835), (0.690, 0.835), (0.672, 0.955), (0.650, 0.965)], 1)])
    car.both("rear", [(0.590, 0.785), (0.700, 0.790), (0.712, 0.815), (0.590, 0.810)], car.amber, 0.008, 0.03)
    car.reverse([(0.565, 0.747), (0.665, 0.742), (0.685, 0.765), (0.580, 0.768)])
    car.lay("rear", [[(-0.62, 0.475), (0.62, 0.475), (0.62, 0.520), (-0.62, 0.520)]], car.black, 0.003)
    car.plate("rear", 0.690)
    lion_badge(car, "rear", 0.870, 0.080)
    car.text("206", "rear", 0.40, 0.830, 0.080, car.chrome)
    car.text("PEUGEOT", "rear", -0.36, 0.830, 0.050, car.chrome)
    # Panel gaps: bonnet, doors, hatch and fuel flap.
    car.seam([(0.28, 1.83), (0.52, 1.68), (0.655, 1.35), (0.675, 0.99)], "top")
    car.seam([(0.86, 0.90), (0.88, 0.60), (0.82, 0.27), (-0.02, 0.265), (-0.035, 0.60), (-0.02, 0.92)])
    car.seam([(-0.02, 0.265), (-0.70, 0.27), (-0.86, 0.44), (-0.90, 0.68), (-0.84, 0.94)])
    car.seam([(0.505, 0.560), (0.520, 0.735)], "rear")
    car.sides([[(0.80, 0.475), (-0.82, 0.475), (-0.82, 0.520), (0.80, 0.520)]], car.black, 0.006)
    car.sides(brand.moved([brand.rounded(0.15, 0.14, 0.03)], -1.42, 0.86, 1), car.gap, 0.0012)
    car.sides(brand.moved([brand.rounded(0.138, 0.128, 0.026)], -1.42, 0.86, 1), car.paint, 0.0035)
    car.handles([(0.12, 0.775), (-0.72, 0.800)])
    car.mirrors(0.70, 0.895)
    car.wipers(0.975, 0.46)
    car.exhaust([(-0.42, 0.275)], 0.030)
    top = shape.top(-0.95)
    car.b.rod("aerial", (0, -0.95, top), (0, -1.28, top + 0.30), 0.0035, car.black, 6)
    return car.b


def build_pars(kit):
    """Peugeot Pars, the saloon that Iran built from the 405, 4.5 m long."""
    shape = Shape(
        top=[(2.25, 0.50), (2.238, 0.60), (2.21, 0.675), (2.14, 0.720), (1.90, 0.775), (1.50, 0.850), (1.08, 0.920), (0.72, 1.115), (0.36, 1.310), (0.12, 1.375), (-0.25, 1.405),
             (-0.70, 1.400), (-1.00, 1.345), (-1.30, 1.180), (-1.56, 1.020), (-1.72, 0.985), (-2.02, 0.970), (-2.15, 0.940), (-2.21, 0.80), (-2.24, 0.62), (-2.25, 0.50)],
        width=[(2.25, 0.52), (2.235, 0.65), (2.18, 0.735), (2.00, 0.800), (1.70, 0.840), (1.335, 0.856), (0.60, 0.850), (-0.50, 0.852), (-1.335, 0.856), (-1.75, 0.825), (-2.05, 0.775), (-2.20, 0.70), (-2.25, 0.56)],
        belt=[(2.25, 0.62), (1.08, 0.870), (0.30, 0.885), (-0.80, 0.915), (-1.56, 0.955), (-2.25, 0.90)],
        roof=[(2.25, 0.60), (0.5, 0.57), (-0.2, 0.585), (-0.9, 0.575), (-1.5, 0.60), (-2.25, 0.62)],
        floor=[(2.25, 0.34), (2.22, 0.26), (2.10, 0.215), (1.60, 0.195), (0, 0.185), (-1.60, 0.205), (-2.10, 0.245), (-2.22, 0.30), (-2.25, 0.36)],
    )
    tyre = (0.30, 0.195)
    car = Car(kit, "car_pars", shape, 1.335, tyre, (0.60, 0.61, 0.62), 2)
    car.wheels(tyre, 0.200, (5, 0, 0.040, 0.06))
    car.screen("front", 0.955, 1.290, 0.660, 0.490)
    car.screen("rear", 1.035, 1.305, 0.625, 0.480)
    car.windows([(0.88, 0.05), (-0.03, -0.80), (-0.85, -1.36)])
    # Wide headlights on both sides of a grille with a chrome frame.
    eye = brand.smoothed([(0.315, 0.590), (0.545, 0.580), (0.715, 0.600), (0.762, 0.665), (0.745, 0.712), (0.560, 0.705), (0.350, 0.690)], 2, 0.16)
    car.lamp("front", eye, [(0.430, 0.640, 0.046), (0.575, 0.645, 0.050)],
             [[(x + 0.042 * math.cos(TAU * k / 20), z + 0.040 * math.sin(TAU * k / 20)) for k in range(20)] for x, z in ((0.430, 0.640), (0.575, 0.645))])
    car.both("front", [(0.655, 0.615), (0.725, 0.630), (0.742, 0.690), (0.665, 0.690)], car.amber, 0.009, 0.03)
    grille = brand.smoothed([(-0.285, 0.690), (-0.240, 0.575), (0.240, 0.575), (0.285, 0.690)], 2, 0.12)
    car.lay("front", [brand.grown(grille, 0.016)], car.chrome, 0.004)
    car.lay("front", [grille], car.gap, 0.007)
    for z in (0.597, 0.620, 0.643, 0.666):
        half = 0.235 + 0.4 * (z - 0.575)
        car.lay("front", [[(-half, z - 0.0055), (half, z - 0.0055), (half, z + 0.0055), (-half, z + 0.0055)]], car.chrome, 0.010)
    lion_badge(car, "front", 0.636, 0.088)
    car.lay("front", [[(-0.66, 0.485), (0.66, 0.485), (0.66, 0.540), (-0.66, 0.540)]], car.black, 0.004)
    vent = brand.smoothed([(-0.40, 0.300), (0.40, 0.300), (0.43, 0.385), (-0.43, 0.385)], 2, 0.15)
    car.lay("front", [vent], car.black, 0.004)
    for z in (0.322, 0.343, 0.364):
        car.lay("front", [[(-0.38, z - 0.004), (0.38, z - 0.004), (0.38, z + 0.004), (-0.38, z + 0.004)]], car.gap, 0.007)
    car.both("front", brand.moved([brand.rounded(0.13, 0.070, 0.02)], 0.545, 0.345, 1)[0], car.black, 0.004, 0.03)
    car.both("front", brand.moved([brand.rounded(0.10, 0.050, 0.015)], 0.545, 0.345, 1)[0], car.lens, 0.007, 0.03)
    car.plate("front", 0.440)
    # A red band joins the lamps at the back.
    tail = brand.smoothed([(0.340, 0.735), (0.660, 0.735), (0.722, 0.760), (0.728, 0.870), (0.690, 0.895), (0.340, 0.890)], 1, 0.12)
    car.lamp("rear", tail, [], [[(0.375, 0.820), (0.690, 0.820), (0.695, 0.872), (0.375, 0.870)]])
    car.both("rear", [(0.520, 0.755), (0.700, 0.765), (0.705, 0.800), (0.520, 0.797)], car.amber, 0.008, 0.04)
    car.reverse([(0.370, 0.755), (0.495, 0.755), (0.495, 0.797), (0.370, 0.797)])
    car.lay("rear", [[(-0.325, 0.838), (0.325, 0.838), (0.325, 0.888), (-0.325, 0.888)]], car.red, 0.004)
    car.plate("rear", 0.775)
    lion_badge(car, "rear", 0.922, 0.050)
    car.text("PARS", "rear", 0.50, 0.920, 0.050, car.chrome)
    car.text("PEUGEOT", "rear", -0.48, 0.920, 0.042, car.chrome)
    car.lay("rear", [[(-0.66, 0.485), (0.66, 0.485), (0.66, 0.545), (-0.66, 0.545)]], car.black, 0.004)
    car.seam([(0.30, 2.17), (0.55, 2.10), (0.690, 1.70), (0.715, 1.12)], "top")
    car.seam([(0.665, -1.58), (0.660, -1.95), (0.60, -2.12)], "top")
    car.seam([(0.96, 0.89), (0.97, 0.60), (0.92, 0.275), (0.015, 0.27), (0.005, 0.60), (0.015, 0.90)])
    car.seam([(0.015, 0.27), (-0.78, 0.275), (-0.95, 0.46), (-0.99, 0.70), (-0.91, 0.93)])
    car.sides([[(0.90, 0.480), (-0.90, 0.480), (-0.90, 0.540), (0.90, 0.540)]], car.black, 0.006)
    car.sides([[(0.90, 0.533), (-0.90, 0.533), (-0.90, 0.541), (0.90, 0.541)]], car.chrome, 0.009)
    car.sides(brand.moved([brand.rounded(0.16, 0.15, 0.03)], -1.62, 0.80, 1), car.gap, 0.0012)
    car.sides(brand.moved([brand.rounded(0.148, 0.138, 0.026)], -1.62, 0.80, 1), car.paint, 0.0035)
    car.handles([(0.14, 0.775), (-0.79, 0.795)])
    car.mirrors(0.80, 0.890)
    car.wipers(0.965, 0.48)
    car.exhaust([(-0.50, 0.275)], 0.030)
    return car.b


def build_sport(kit):
    """Sports saloon in the manner of a Bavarian M car, 4.8 m long."""
    shape = Shape(
        top=[(2.40, 0.46), (2.388, 0.58), (2.36, 0.68), (2.28, 0.745), (2.05, 0.805), (1.60, 0.880), (1.02, 0.950), (0.62, 1.120), (0.18, 1.300), (-0.10, 1.365), (-0.50, 1.385),
             (-0.92, 1.350), (-1.30, 1.225), (-1.75, 1.065), (-1.92, 1.040), (-2.14, 1.045), (-2.27, 1.050), (-2.32, 0.99), (-2.365, 0.80), (-2.39, 0.62), (-2.40, 0.50)],
        width=[(2.40, 0.54), (2.385, 0.69), (2.33, 0.785), (2.15, 0.870), (1.85, 0.920), (1.43, 0.945), (1.05, 0.915), (0.40, 0.898), (-0.55, 0.900), (-1.00, 0.922), (-1.43, 0.955), (-1.85, 0.930), (-2.15, 0.865), (-2.34, 0.775), (-2.40, 0.60)],
        belt=[(2.40, 0.62), (1.02, 0.900), (0.20, 0.915), (-0.90, 0.955), (-1.75, 1.000), (-2.40, 0.96)],
        roof=[(2.40, 0.62), (0.5, 0.58), (-0.4, 0.590), (-1.1, 0.575), (-1.75, 0.62), (-2.40, 0.66)],
        floor=[(2.40, 0.22), (2.37, 0.165), (2.20, 0.145), (1.60, 0.145), (0, 0.150), (-1.60, 0.165), (-2.15, 0.215), (-2.36, 0.27), (-2.40, 0.33)],
    )
    tyre = (0.35, 0.265)
    car = Car(kit, "car_sport", shape, 1.43, tyre, (0.008, 0.050, 0.200), 3)
    car.wheels(tyre, 0.262, (5, 0.17, 0.017, 0.16))
    for side in (-1, 1):
        for y in (1.43, -1.43):
            x = side * (shape.width(y) - tyre[1] / 2 - 0.018)
            car.b.box("caliper", (x + side * 0.004, y + 0.150, tyre[0] + 0.03), (0.075, 0.075, 0.18), car.red, bevel=0.014)
    car.screen("front", 0.985, 1.285, 0.690, 0.500)
    car.screen("rear", 1.095, 1.300, 0.625, 0.480)
    car.windows([(0.82, -0.12), (-0.19, -1.30)], 0.090)
    # Slim headlights with rings of light, and the tall double grille.
    eye = brand.smoothed([(0.400, 0.645), (0.560, 0.610), (0.770, 0.640), (0.838, 0.735), (0.760, 0.745), (0.580, 0.712), (0.420, 0.700)], 2, 0.16)
    car.lamp("front", eye, [(0.575, 0.662, 0.036), (0.690, 0.682, 0.036)],
             [[(0.420, 0.652), (0.560, 0.622), (0.765, 0.652), (0.765, 0.664), (0.560, 0.635), (0.425, 0.664)]]
             + [[(x + 0.030 * math.cos(TAU * k / 18), z + 0.030 * math.sin(TAU * k / 18)) for k in range(18)] for x, z in ((0.575, 0.662), (0.690, 0.682))])
    kidney = brand.smoothed([(0.022, 0.690), (0.020, 0.455), (0.095, 0.415), (0.215, 0.440), (0.275, 0.560), (0.255, 0.680), (0.140, 0.705)], 2, 0.18)
    car.both("front", brand.grown(kidney, 0.014), car.seal, 0.004)
    car.both("front", kidney, car.gap, 0.007)
    for x in np.linspace(0.055, 0.235, 6):
        car.both("front", [(x - 0.006, 0.445), (x + 0.006, 0.445), (x + 0.008, 0.690), (x - 0.004, 0.690)], car.black, 0.012)
    scoop = brand.smoothed([(0.400, 0.230), (0.700, 0.250), (0.760, 0.420), (0.690, 0.470), (0.450, 0.360)], 2, 0.16)
    car.both("front", scoop, car.black, 0.004)
    car.lay("front", [brand.smoothed([(-0.35, 0.235), (0.35, 0.235), (0.31, 0.360), (-0.31, 0.360)], 2, 0.12)], car.black, 0.004)
    for z in (0.270, 0.300, 0.330):
        car.lay("front", [[(-0.30, z - 0.004), (0.30, z - 0.004), (0.30, z + 0.004), (-0.30, z + 0.004)]], car.gap, 0.007)
    car.b.box("splitter", (0, 2.335, 0.152), (1.28, 0.17, 0.020), car.black, bevel=0.007)
    roundel(car, "front", 0.742, 0.088)
    car.plate("front", 0.395)
    # L-shaped tail lamps, a lip on the boot, a diffuser and four pipes.
    tail = brand.smoothed([(0.440, 0.815), (0.700, 0.790), (0.790, 0.800), (0.812, 0.900), (0.770, 0.930), (0.455, 0.900)], 2, 0.14)
    car.lamp("rear", tail, [], [[(0.475, 0.838), (0.690, 0.818), (0.772, 0.826), (0.786, 0.890), (0.765, 0.893), (0.752, 0.848), (0.690, 0.843), (0.475, 0.862)]])
    car.reverse([(0.480, 0.872), (0.600, 0.876), (0.600, 0.893), (0.480, 0.889)])
    lip = [[(x, -2.20 - 0.075 * t + 0.10 * (abs(x) / 0.74) ** 3, 1.046 + 0.034 * t + h) for t, h in ((0, 0), (1, 0), (1.05, 0.010), (0.9, 0.013), (0, 0.004))] for x in np.linspace(-0.74, 0.74, 25)]
    car.b.loft("spoiler", lip, car.black, angle=40)
    diffuser = brand.smoothed([(-0.60, 0.300), (0.60, 0.300), (0.66, 0.445), (-0.66, 0.445)], 2, 0.12)
    car.lay("rear", [diffuser], car.black, 0.004)
    for x in (-0.24, -0.08, 0.08, 0.24):
        car.b.box("fin", (x, -2.37, 0.315), (0.010, 0.12, 0.11), car.black, bevel=0.003)
    car.exhaust([(0.42, 0.350), (0.53, 0.350), (-0.42, 0.350), (-0.53, 0.350)], 0.047)
    roundel(car, "rear", 0.975, 0.080)
    car.plate("rear", 0.690)
    car.text("GT", "rear", 0.50, 0.970, 0.062, car.chrome)
    # Three slanted stripes, as racing cars from Munich wear them.
    for k, stripe in enumerate((car.lens, car.blue, car.red)):
        x = 0.585 + 0.020 * k
        car.lay("rear", [[(x, 0.950), (x + 0.014, 0.950), (x + 0.024, 0.990), (x + 0.010, 0.990)]], stripe, 0.008)
    car.seam([(0.36, 2.26), (0.62, 2.12), (0.735, 1.60), (0.745, 1.05)], "top")
    car.seam([(0.22, 2.20), (0.30, 1.60), (0.36, 1.08)], "top", 0.010)
    car.seam([(0.700, -1.80), (0.690, -2.18)], "top")
    car.seam([(0.94, 0.92), (0.955, 0.60), (0.90, 0.245), (-0.16, 0.245), (-0.200, 0.60), (-0.165, 0.94)])
    car.sides([[(1.02, 0.560), (0.965, 0.560), (0.965, 0.690), (1.045, 0.690)]], car.black, 0.004, 0.03)
    car.sides([[(1.00, 0.175), (-0.98, 0.185), (-0.98, 0.225), (1.00, 0.215)]], car.black, 0.006)
    car.handles([(-0.04, 0.800)])
    car.mirrors(0.70, 0.920, car.black)
    car.wipers(0.995, 0.50)
    fin = [[(0.022 * k * math.cos(a), -1.02 - 0.16 * t, shape.top(-1.02 - 0.16 * t) + h + 0.012 * k * math.sin(a)) for a in (TAU * j / 12 for j in range(12))] for t, h, k in ((0, 0, 0.6), (0.4, 0.022, 0.9), (1, 0.052, 0.35))]
    car.b.loft("sharkfin", fin, car.black, angle=50)
    return car.b


def models(kit):
    """Entries for the model table: builder, painted atlas, reduced levels."""
    entry = lambda build: (lambda: build(kit), False, ((0.25, 0.06), (0.05, 0.45)))
    return {"car_206": entry(build_206), "car_pars": entry(build_pars), "car_sport": entry(build_sport)}
