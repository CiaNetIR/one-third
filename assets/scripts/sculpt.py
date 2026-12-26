"""Signed-distance sculpting for organic shapes, and the fighter pilot.

Shapes are smooth unions of capsules, ellipsoids and rounded boxes that are
meshed with surface nets. Coordinates: +X right, +Y forward, +Z up, metres.
"""

import math

import bpy
import numpy as np

TAU = math.tau


def capsule(a, b, ra, rb=None):
    a, b = np.array(a, float), np.array(b, float)
    rb = ra if rb is None else rb

    def sd(p):
        d = b - a
        t = np.clip(((p - a) @ d) / max(d @ d, 1e-12), 0, 1)
        return np.linalg.norm(p - a - t[..., None] * d, axis=-1) - (ra + (rb - ra) * t)

    return sd, np.minimum(a, b) - max(ra, rb), np.maximum(a, b) + max(ra, rb)


def ellipsoid(centre, radii):
    c, r = np.array(centre, float), np.array(radii, float)

    def sd(p):
        k0 = np.linalg.norm((p - c) / r, axis=-1)
        k1 = np.linalg.norm((p - c) / (r * r), axis=-1)
        return k0 * (k0 - 1) / np.maximum(k1, 1e-9)

    return sd, c - r, c + r


def block(centre, half, radius=0.01, tilt=0.0):
    """Rounded box, tilted about the X axis."""
    c, h = np.array(centre, float), np.array(half, float)
    cs, sn = math.cos(tilt), math.sin(tilt)
    turn = np.array(((1, 0, 0), (0, cs, -sn), (0, sn, cs)))

    def sd(p):
        q = np.abs((p - c) @ turn) - h + radius
        return np.linalg.norm(np.maximum(q, 0), axis=-1) + np.minimum(q.max(-1), 0) - radius

    reach = float(np.linalg.norm(h))
    return sd, c - reach, c + reach


class Shape:
    """Smooth union of parts, with optional cuts and surface folds."""

    def __init__(self, blend=0.02):
        self.blend = blend
        self.parts, self.cuts, self.keeps = [], [], []
        self.folds = 0.0

    def add(self, *parts):
        self.parts += parts
        return self

    def distance(self, p):
        p = np.asarray(p, float)
        d = None
        for sd, _, _ in self.parts:
            e = sd(p)
            if d is None:
                d = e
            else:
                h = np.clip(0.5 + 0.5 * (d - e) / self.blend, 0, 1)
                d = d * (1 - h) + e * h - self.blend * h * (1 - h)
        for sd, _, _ in self.cuts:
            d = np.maximum(d, -sd(p))
        for sd, _, _ in self.keeps:
            d = np.maximum(d, sd(p))
        if self.folds:
            x, y, z = p[..., 0], p[..., 1], p[..., 2]
            warp = np.sin(x * 31 + 1.7 * np.sin(z * 23 + y * 11)) * 0.6 + 0.5 * np.sin(y * 37 + 2.0 * np.sin(x * 19))
            d = d + self.folds * (np.sin(z * 118 + 3.0 * warp) * 0.55 + np.sin((x + y) * 83 + z * 41 + 2.0 * warp) * 0.45)
        return d

    def normal(self, p):
        e = 1e-3
        n = np.array([float(self.distance(np.array(p) + d) - self.distance(np.array(p) - d)) for d in np.eye(3) * e])
        return n / max(np.linalg.norm(n), 1e-9)

    def march(self, start, direction, offset=0.0, reach=0.7):
        """First point along a ray that is `offset` above the surface."""
        p, d = np.array(start, float), np.array(direction, float)
        travelled = 0.0
        while travelled < reach:
            gap = float(self.distance(p)) - offset
            if gap < 5e-4:
                break
            step = max(gap * 0.7, 4e-4)
            p = p + d * step
            travelled += step
        return p

    def mesh(self, voxel):
        """Surface nets: one vertex in each cell that the surface crosses."""
        boxes = self.keeps or self.parts
        lo = np.min([q[1] for q in boxes], 0) - 3 * voxel
        hi = np.max([q[2] for q in boxes], 0) + 3 * voxel
        n = np.ceil((hi - lo) / voxel).astype(int) + 1
        axes = [lo[k] + voxel * np.arange(n[k]) for k in range(3)]
        f = np.empty(n)
        for i in range(0, n[0], 24):
            grid = np.stack(np.meshgrid(axes[0][i : i + 24], axes[1], axes[2], indexing="ij"), -1)
            f[i : i + 24] = self.distance(grid)
        corners = [(i, j, k) for i in (0, 1) for j in (0, 1) for k in (0, 1)]
        cell = tuple(m - 1 for m in n)
        total, hits = np.zeros((*cell, 3)), np.zeros(cell)
        pick = lambda c: f[c[0] : c[0] + cell[0], c[1] : c[1] + cell[1], c[2] : c[2] + cell[2]]
        for a in corners:
            for axis in range(3):
                if a[axis]:
                    continue
                c = list(a)
                c[axis] = 1
                fa, fb = pick(a), pick(c)
                cross = (fa < 0) != (fb < 0)
                t = np.where(cross, fa / np.where(cross, fa - fb, 1), 0)
                for k in range(3):
                    total[..., k] += np.where(cross, a[k] + (t if k == axis else 0), 0)
                hits += cross
        used = hits > 0
        index = np.full(cell, -1)
        index[used] = np.arange(used.sum())
        verts = lo + (np.argwhere(used) + total[used] / hits[used][:, None]) * voxel
        faces = []
        for axis in range(3):
            u, v = (axis + 1) % 3, (axis + 2) % 3
            step = np.eye(3, dtype=int)
            low = [slice(1, m - 1) for m in n]
            low[axis] = slice(0, n[axis] - 1)
            nxt = list(low)
            nxt[axis] = slice(1, n[axis])
            fa, fb = f[tuple(low)], f[tuple(nxt)]
            for flip, crossing in ((False, (fa < 0) & (fb >= 0)), (True, (fa >= 0) & (fb < 0))):
                at = np.argwhere(crossing) + np.array([0 if k == axis else 1 for k in range(3)])
                quad = [at, at - step[u], at - step[u] - step[v], at - step[v]]
                ids = np.stack([index[tuple(q.T)] for q in quad], 1)
                faces.append(ids[:, ::-1] if flip else ids)
        return verts, np.concatenate(faces)


def sculpt(b, name, shape, material, voxel, keep=1.0, origin=(0, 0, 0)):
    """Adds a sculpted shape to a model, optionally decimated."""
    verts, faces = shape.mesh(voxel)
    me = bpy.data.meshes.new(name)
    me.from_pydata((verts + np.array(origin)).tolist(), [], faces.tolist())
    me.materials.append(material)
    ob = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(ob)
    if keep < 1:
        ob.modifiers.new("decimate", "DECIMATE").ratio = keep
        bpy.context.view_layer.update()
        reduced = bpy.data.meshes.new_from_object(ob.evaluated_get(bpy.context.evaluated_depsgraph_get()))
        ob.modifiers.clear()
        ob.data = reduced
    ob.parent = b.root
    b.shade(ob, 75)
    b.parts.append(ob)
    return ob


def ribbon(b, name, points, normals, width, material, origin=(0, 0, 0), thickness=0.004):
    """Webbing strap along points on a surface."""
    points, normals = np.array(points, float), np.array(normals, float)
    rings = []
    for i, p in enumerate(points):
        d = points[min(i + 1, len(points) - 1)] - points[max(i - 1, 0)]
        side = np.cross(d, normals[i])
        side /= max(np.linalg.norm(side), 1e-9)
        up = normals[i] * thickness
        rings.append([tuple(np.array(origin) + p + side * x * width / 2 + up * z) for x, z in ((-1, 0), (1, 0), (0.94, 1), (-0.94, 1))])
    return b.loft(name, rings, material, angle=25)


def hose(b, name, path, radius, material, origin=(0, 0, 0), ridge=0.0, steps=60, n=12):
    """Tube along a smooth curve through control points, optionally corrugated."""
    path = np.array(path, float)
    knots = np.linspace(0, 1, len(path))
    dense = np.linspace(0, 1, steps)
    # Catmull-Rom through the control points.
    pad = np.vstack([2 * path[0] - path[1], path, 2 * path[-1] - path[-2]])
    points = []
    for t in dense:
        i = min(int(np.searchsorted(knots, t, "right")) - 1, len(path) - 2)
        f = (t - knots[i]) / (knots[i + 1] - knots[i])
        p0, p1, p2, p3 = pad[i : i + 4]
        points.append(0.5 * (2 * p1 + (p2 - p0) * f + (2 * p0 - 5 * p1 + 4 * p2 - p3) * f**2 + (3 * p1 - p0 - 3 * p2 + p3) * f**3))
    points = np.array(points)
    rings = []
    for i, p in enumerate(points):
        d = points[min(i + 1, steps - 1)] - points[max(i - 1, 0)]
        d /= np.linalg.norm(d)
        side = np.cross(d, (0, 0, 1) if abs(d[2]) < 0.9 else (1, 0, 0))
        side /= np.linalg.norm(side)
        up = np.cross(side, d)
        r = radius + (ridge if i % 2 else 0)
        rings.append([tuple(np.array(origin) + p + r * (side * math.cos(TAU * k / n) + up * math.sin(TAU * k / n))) for k in range(n)])
    return b.loft(name, rings, material, angle=60)


def glove(grip, side):
    """Hand closed around an upright grip; `side` is +1 for the right hand."""
    g = np.array(grip, float)
    shape = Shape(0.008)
    at = lambda angle, r, z: g + (side * r * math.cos(angle), r * math.sin(angle), z)
    # Palm behind and outboard of the grip; the fingers wrap over the front.
    shape.add(capsule(at(-0.9, 0.046, 0.034), at(-0.9, 0.050, -0.036), 0.024, 0.026))
    shape.add(capsule(at(-0.2, 0.046, 0.032), at(-0.2, 0.048, -0.034), 0.018, 0.018))
    for k in range(4):
        z = 0.036 - 0.023 * k
        bend = [at(a, 0.040, z - 0.004 * j) for j, a in enumerate((-0.2, 0.7, 1.6, 2.5))]
        for p, q in zip(bend[:-1], bend[1:]):
            shape.add(capsule(p, q, 0.0118, 0.0108))
    thumb = [at(-1.2, 0.050, 0.030), at(-2.2, 0.042, 0.048), at(-3.0, 0.036, 0.052)]
    for p, q in zip(thumb[:-1], thumb[1:]):
        shape.add(capsule(p, q, 0.0145, 0.012))
    wrist = at(-1.05, 0.105, -0.028)
    shape.add(capsule(at(-0.95, 0.05, 0.0), wrist, 0.030, 0.031))
    return shape, wrist


def limbs(grips, fold=0.0022):
    """Arms, legs and boots of a seated pilot; returns suit, gloves and boots."""
    arms, legs, gloves, boots = Shape(0.03), Shape(0.03), [], Shape(0.02)
    for side, grip in ((1, grips[0]), (-1, grips[1])):
        hand, wrist = glove(grip, side)
        gloves.append(hand)
        shoulder, elbow = np.array((side * 0.195, -0.075, -0.285)), np.array((side * 0.305, 0.0, -0.545))
        cuff = wrist + (elbow - wrist) * 0.05
        arms.add(capsule(shoulder, elbow, 0.068, 0.054), capsule(elbow, cuff, 0.054, 0.040))
        knee, ankle = np.array((side * 0.165, 0.47, -0.645)), np.array((side * 0.15, 0.80, -0.98))
        legs.add(capsule((side * 0.10, -0.01, -0.79), knee, 0.098, 0.074), capsule(knee, ankle, 0.073, 0.052))
        boots.add(capsule(ankle, ankle + (0, 0.02, -0.07), 0.056, 0.050), capsule(ankle + (0, -0.02, -0.085), ankle + (0, 0.17, -0.055), 0.042, 0.038))
    arms.folds = legs.folds = fold
    return arms, legs, gloves, boots


def pilot(b, origin, mats, voxel=0.0075, grips=((0.345, 0.36, -0.55), (-0.345, 0.36, -0.55))):
    """Seated fighter pilot; the origin is the centre of the helmet."""
    v = voxel
    o = tuple(origin)
    suit = Shape(0.05).add(
        ellipsoid((0, -0.075, -0.40), (0.178, 0.122, 0.205)),
        ellipsoid((0, -0.045, -0.62), (0.160, 0.125, 0.17)),
        ellipsoid((0, -0.03, -0.78), (0.180, 0.145, 0.11)),
        capsule((-0.14, -0.08, -0.275), (0.14, -0.08, -0.275), 0.072),
        capsule((0, -0.055, -0.10), (0, -0.075, -0.24), 0.058, 0.068),
    )
    torso = Shape(0.045)
    torso.parts = list(suit.parts)
    arms, legs, gloves, boots = limbs(grips)
    suit.add(*arms.parts, *legs.parts)
    suit.folds = 0.0021
    sculpt(b, "suit", suit, mats["cloth"], v, 0.45, o)
    collar = Shape(0.01).add(capsule((-0.035, -0.055, -0.175), (0.035, -0.055, -0.175), 0.069))
    sculpt(b, "collar", collar, mats["cloth"], v, 0.5, o)
    for hand in gloves:
        sculpt(b, "glove", hand, mats["glove"], v * 0.55, 0.45, o)
    sculpt(b, "boots", boots, mats["boot"], v, 0.4, o)
    # Survival vest: the inflated torso kept inside a chest box.
    vest = Shape(0.045)
    vest.parts = [
        ellipsoid((0, -0.075, -0.40), (0.193, 0.139, 0.219)),
        ellipsoid((0, -0.045, -0.62), (0.174, 0.140, 0.18)),
        capsule((-0.12, -0.08, -0.285), (0.12, -0.08, -0.285), 0.079),
    ]
    vest.keeps = [block((0, -0.05, -0.435), (0.172, 0.24, 0.165), 0.03)]
    sculpt(b, "vest", vest, mats["vest"], v, 0.45, o)
    front = lambda x, z, lift=0.0: vest.march((x, 0.35, z), (0, -1, 0), lift)
    pouches = Shape(0.004)
    for x, z, w, h in ((0.095, -0.50, 0.042, 0.050), (-0.095, -0.50, 0.042, 0.050), (0.105, -0.385, 0.036, 0.034), (-0.105, -0.385, 0.036, 0.040)):
        p = front(x, z)
        pouches.add(block((x, p[1] + 0.008, z), (w, 0.022, h), 0.010))
        pouches.add(block((x, p[1] + 0.014, z + h * 0.72), (w * 1.03, 0.022, h * 0.30), 0.007))
    sculpt(b, "pouches", pouches, mats["vest"], v * 0.6, 0.35, o)
    # Parachute harness.
    def strap(path, width=0.044, lift=0.006):
        points = [front(x, z, lift) for x, z in path]
        normals = [vest.normal(p) for p in points]
        ribbon(b, "strap", points, normals, width, mats["webbing"], o)
        return points

    for side in (-1, 1):
        zs = np.linspace(-0.225, -0.60, 22)
        strap([(side * (0.105 - 0.035 * math.sin((z + 0.225) / -0.375 * math.pi)), z) for z in zs])
        clip = front(side * 0.085, -0.292, 0.012)
        b.box("koch", np.array(o) + clip, (0.050, 0.014, 0.034), mats["steel"], (0.5, 0, 0), 0.004)
        strap([(side * x, -0.615 - 0.10 * x) for x in np.linspace(0.02, 0.165, 10)], 0.045)
    strap([(x, -0.445) for x in np.linspace(-0.13, 0.13, 14)], 0.036, 0.009)
    buckle = front(0, -0.445, 0.014)
    b.box("buckle", np.array(o) + buckle, (0.058, 0.012, 0.044), mats["steel"], (0.1, 0, 0), 0.004)
    lap = front(0, -0.62, 0.012)
    b.rod("release", np.array(o) + lap, np.array(o) + lap + (0, 0.022, 0), 0.030, mats["steel"], 20)
    # Shoulder patches: disc, border and a simple device.
    for side in (-1, 1):
        n = np.array((side * 0.94, 0.20, 0.27))
        n /= np.linalg.norm(n)
        c = suit.march(np.array((side * 0.235, -0.05, -0.375)) + n * 0.3, -n, 0.001)
        for r, h, mat in ((0.042, 0.004, "patch_edge"), (0.036, 0.0052, "patch_a" if side > 0 else "patch_b"), (0.015, 0.0062, "patch_edge")):
            b.rod("patch", np.array(o) + c - n * 0.004, np.array(o) + c + n * h, r, mats[mat], 28)
    helmet(b, o, mats, v * 0.62)
    return suit


def helmet(b, o, mats, v):
    """HGU-55 style shell with a helmet-mounted display and an oxygen mask."""
    dome = ellipsoid((0, -0.012, 0.008), (0.120, 0.145, 0.136))
    shell = Shape(0.028).add(
        dome,
        ellipsoid((0.098, -0.012, -0.045), (0.034, 0.062, 0.070)),
        ellipsoid((-0.098, -0.012, -0.045), (0.034, 0.062, 0.070)),
        ellipsoid((0, -0.075, -0.07), (0.080, 0.062, 0.055)),
    )
    # Face opening below the visor.
    shell.cuts = [ellipsoid((0, 0.155, -0.075), (0.072, 0.125, 0.080))]
    sculpt(b, "helmet", shell, mats["helmet"], v, 0.5, o)
    face = Shape(0.02).add(ellipsoid((0, 0.018, -0.045), (0.074, 0.088, 0.095)))
    sculpt(b, "face", face, mats["skin_tone"], v * 1.4, 0.5, o)
    # Smoked visor: a thin shell in front of the helmet, notched at the nose.
    visor = Shape(0.01).add(ellipsoid((0, -0.004, 0.010), (0.1265, 0.1545, 0.139)))
    visor.keeps = [block((0, 0.115, 0.012), (0.120, 0.098, 0.062), 0.045)]
    visor.cuts = [ellipsoid((0, 0.17, -0.072), (0.034, 0.08, 0.040))]
    sculpt(b, "visor", visor, mats["visor"], v * 0.8, 0.6, o)
    # Display module above the visor, with its cable, and the visor track.
    housing = Shape(0.022).add(
        block((0, 0.058, 0.113), (0.066, 0.056, 0.026), 0.020, -0.42),
        block((0, 0.112, 0.082), (0.030, 0.024, 0.018), 0.012, -0.8),
    )
    sculpt(b, "housing", housing, mats["vest_dark"], v, 0.5, o)
    b.rod("lens", np.array(o) + (0.0, 0.128, 0.078), np.array(o) + (0.0, 0.139, 0.069), 0.011, mats["visor"], 18)
    hose(b, "cable", [(0.05, 0.03, 0.125), (0.085, -0.05, 0.105), (0.095, -0.12, 0.03), (0.09, -0.15, -0.09), (0.10, -0.12, -0.23)], 0.006, mats["rubber"], o, steps=26, n=8)
    for side in (-1, 1):
        b.rod("pivot", np.array(o) + (side * 0.118, 0.018, 0.012), np.array(o) + (side * 0.133, 0.018, 0.012), 0.016, mats["steel"], 18)
        b.box("bayonet", np.array(o) + (side * 0.107, 0.066, -0.062), (0.014, 0.034, 0.020), mats["steel"], (0, 0, side * 0.55), 0.004)
    # Oxygen mask: hard shell, valves, straps and corrugated hose.
    mask = Shape(0.022).add(
        ellipsoid((0, 0.106, -0.070), (0.043, 0.050, 0.050)),
        ellipsoid((0, 0.112, -0.040), (0.026, 0.036, 0.034)),
        capsule((0, 0.128, -0.092), (0, 0.142, -0.108), 0.027, 0.023),
        ellipsoid((0, 0.075, -0.085), (0.056, 0.045, 0.045)),
    )
    sculpt(b, "mask", mask, mats["rubber"], v * 0.8, 0.5, o)
    b.rod("valve", np.array(o) + (0, 0.150, -0.072), np.array(o) + (0, 0.163, -0.075), 0.017, mats["vest_dark"], 20)
    for side in (-1, 1):
        b.rod("port", np.array(o) + (side * 0.040, 0.118, -0.076), np.array(o) + (side * 0.052, 0.122, -0.077), 0.013, mats["vest_dark"], 18)
        for z0, z1 in ((-0.052, -0.055), (-0.088, -0.068)):
            path = [(side * x, y, z) for x, y, z in ((0.046, 0.110, z0), (0.076, 0.096, (z0 + z1) / 2), (0.104, 0.070, z1))]
            ribbon(b, "maskstrap", path, [(side * 0.7, 0.7, 0)] * 3, 0.014, mats["webbing"], o, 0.003)
    hose(b, "hose", [(0, 0.140, -0.108), (0.012, 0.155, -0.165), (0.040, 0.125, -0.25), (0.052, 0.098, -0.34), (0.070, 0.118, -0.43), (0.135, 0.115, -0.53), (0.21, 0.04, -0.62)],
         0.0165, mats["rubber"], o, 0.0032, 110, 14)


def ejection_seat(b, origin, mats):
    """ACES II style seat around the pilot; same origin as the pilot."""
    o = np.array(origin, float)
    dark, cloth, steel, rail = mats["dark"], mats["vest_dark"], mats["steel"], mats["rubber"]
    tilt = math.radians(9)
    box = lambda name, c, size, mat, r=0.0, bevel=0.012: b.box(name, o + np.array(c), size, mat, (r, 0, 0), bevel)
    box("back", (0, -0.235, -0.47), (0.42, 0.075, 0.74), dark, tilt, 0.02)
    box("cushion", (0, -0.190, -0.46), (0.33, 0.045, 0.56), cloth, tilt, 0.022)
    box("pan", (0, 0.06, -0.93), (0.46, 0.50, 0.12), dark, 0.06, 0.02)
    box("seatpad", (0, 0.07, -0.872), (0.37, 0.44, 0.05), cloth, 0.06, 0.022)
    for side in (-1, 1):
        box("bolster", (side * 0.215, 0.05, -0.83), (0.045, 0.50, 0.20), dark, 0.06, 0.018)
        box("bolster", (side * 0.198, -0.195, -0.52), (0.040, 0.13, 0.42), dark, tilt, 0.016)
        b.rod("rail", o + (side * 0.15, -0.30, -1.0), o + (side * 0.15, -0.205, 0.10), 0.017, steel, 12)
        box("wing", (side * 0.155, -0.175, 0.035), (0.032, 0.10, 0.20), dark, 0.0, 0.012)
        # Ejection handles beside the thighs, striped yellow and black.
        loop = [(side * 0.235, 0.21, -0.755), (side * 0.235, 0.235, -0.70), (side * 0.235, 0.275, -0.68), (side * 0.235, 0.315, -0.70), (side * 0.235, 0.325, -0.755)]
        stripes(b, loop, 0.0125, mats, o)
    box("headbox", (0, -0.225, 0.030), (0.30, 0.125, 0.235), dark, 0.0, 0.024)
    box("pad", (0, -0.158, 0.020), (0.21, 0.035, 0.155), cloth, 0.0, 0.016)
    box("cap", (0, -0.225, 0.152), (0.22, 0.10, 0.03), steel, 0.0, 0.010)
    for side in (-1, 1):
        b.rod("pitot", o + (side * 0.125, -0.22, 0.13), o + (side * 0.135, -0.18, 0.185), 0.009, steel, 10)
        box("placard", (side * 0.09, -0.1605, 0.125), (0.055, 0.004, 0.026), mats["yellow"], 0.0, 0.0)
        # Inertia-reel straps from the headrest over the shoulders.
        path = [(side * 0.075, -0.165, -0.085), (side * 0.088, -0.150, -0.150), (side * 0.100, -0.115, -0.196), (side * 0.105, -0.065, -0.203)]
        ribbon(b, "reel", path, [(0, 0.8, 0.6), (0, 0.6, 0.8), (0, 0.3, 1), (0, 0.1, 1)], 0.044, mats["webbing"], o)
    # Centre pull handle at the front of the seat pan.
    ring = [(0.062 * math.sin(a), 0.325 + 0.012 * math.cos(a), -0.80 - 0.062 * math.cos(a)) for a in np.linspace(-2.7, 2.7, 15)]
    stripes(b, ring, 0.013, mats, o)


def stripes(b, path, radius, mats, o):
    """Bar in alternating yellow and black."""
    path = np.array(path, float)
    dense = np.concatenate([np.linspace(p, q, 5)[:-1] for p, q in zip(path[:-1], path[1:])] + [path[-1:]])
    for k in range(0, len(dense) - 1, 2):
        part = dense[k : k + 3]
        for p, q in zip(part[:-1], part[1:]):
            d = (q - p) * 0.08
            b.rod("handle", o + p - d, o + q + d, radius, mats["yellow" if k // 2 % 2 == 0 else "black"], 12)
