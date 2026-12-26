"""Builds the AIR DOMINION 3D models with Blender and exports them as glTF.

Run it headless from the repository root:

    blender --background --factory-startup --python assets/scripts/generate_models.py

Every mesh and texture is created here from code, so no third-party assets are
involved. The output is self-contained `.gltf` (JSON with embedded buffers),
which carries the same data as `.glb` but can be reviewed and stored as text.

Modelling frame: +Y towards the nose, +X right wing, +Z up. The exporter turns
this into the glTF frame, where the nose points along -Z. Fuselage stations
("s") are metres aft of the nose tip.
"""

import base64
import json
import math
import os
import struct
import sys

import bpy
import bmesh
import numpy as np

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
OUT = os.path.join(ROOT, "web", "assets", "models")
CG = 9.8  # station of the centre of mass
ATLAS = 20.0  # metres covered by one side of the texture atlas
TAU = math.tau


# --------------------------------------------------------------------------
# Geometry helpers
# --------------------------------------------------------------------------


def pt(x, s, z):
    return (x, CG - s, z)


def smooth_interp(xs, ys, x):
    """Monotone cubic (PCHIP) interpolation, which never overshoots."""
    xs, ys = np.asarray(xs, float), np.asarray(ys, float)
    h, d = np.diff(xs), np.diff(ys) / np.diff(xs)
    m = np.zeros_like(ys)
    m[0], m[-1] = d[0], d[-1]
    for i in range(1, len(xs) - 1):
        if d[i - 1] * d[i] > 0:
            w1, w2 = 2 * h[i] + h[i - 1], h[i] + 2 * h[i - 1]
            m[i] = (w1 + w2) / (w1 / d[i - 1] + w2 / d[i])
    i = np.clip(np.searchsorted(xs, x) - 1, 0, len(h) - 1)
    t = (x - xs[i]) / h[i]
    return (
        (2 * t**3 - 3 * t**2 + 1) * ys[i]
        + (t**3 - 2 * t**2 + t) * h[i] * m[i]
        + (-2 * t**3 + 3 * t**2) * ys[i + 1]
        + (t**3 - t**2) * h[i] * m[i + 1]
    )


class Builder:
    """Collects the parts of one model."""

    def __init__(self, name):
        self.name = name
        self.root = bpy.data.objects.new(name, None)
        bpy.context.scene.collection.objects.link(self.root)
        self.parts = []

    def mesh(self, name, verts, faces, material, angle=38, face_material=None, extra=()):
        me = bpy.data.meshes.new(name)
        me.from_pydata([tuple(map(float, v)) for v in verts], [], faces)
        me.materials.append(material)
        for m in extra:
            me.materials.append(m)
        if face_material:
            for index, slot in face_material.items():
                me.polygons[index].material_index = slot
        bm = bmesh.new()
        bm.from_mesh(me)
        bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
        bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-6)
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        bm.to_mesh(me)
        bm.free()
        ob = bpy.data.objects.new(name, me)
        bpy.context.scene.collection.objects.link(ob)
        ob.parent = self.root
        self.shade(ob, angle)
        self.parts.append(ob)
        return ob

    @staticmethod
    def shade(ob, angle):
        bpy.ops.object.select_all(action="DESELECT")
        ob.select_set(True)
        bpy.context.view_layer.objects.active = ob
        bpy.ops.object.shade_smooth_by_angle(angle=math.radians(angle))

    def loft(self, name, rings, material, cap=(True, True), angle=38):
        """Skins closed rings that all have the same number of points."""
        n = len(rings[0])
        verts = [v for ring in rings for v in ring]
        faces = []
        for i in range(len(rings) - 1):
            a, b = i * n, (i + 1) * n
            faces += [(a + j, a + (j + 1) % n, b + (j + 1) % n, b + j) for j in range(n)]
        if cap[0]:
            faces.append(tuple(range(n)))
        if cap[1]:
            faces.append(tuple(range((len(rings) - 1) * n, len(rings) * n)))
        return self.mesh(name, verts, faces, material, angle)

    def lathe(self, name, profile, centre, material, n=32, cap=(False, False), angle=38):
        """Revolves (station, radius) points around the fuselage axis."""
        cx, cz = centre
        rings = [
            [pt(cx + r * math.cos(TAU * k / n), s, cz + r * math.sin(TAU * k / n)) for k in range(n)]
            for s, r in profile
        ]
        return self.loft(name, rings, material, cap, angle)

    def box(self, name, centre, size, material, rotation=(0, 0, 0), bevel=0.0):
        bm = bmesh.new()
        bmesh.ops.create_cube(bm, size=1.0)
        bmesh.ops.scale(bm, vec=size, verts=bm.verts)
        if bevel:
            bmesh.ops.bevel(bm, geom=bm.edges[:], offset=bevel, segments=2, affect="EDGES", profile=0.5)
        me = bpy.data.meshes.new(name)
        bm.to_mesh(me)
        bm.free()
        me.materials.append(material)
        ob = bpy.data.objects.new(name, me)
        ob.location, ob.rotation_euler, ob.parent = centre, rotation, self.root
        bpy.context.scene.collection.objects.link(ob)
        self.shade(ob, 40)
        self.parts.append(ob)
        return ob

    def sphere(self, name, centre, size, material, u=20, v=12):
        bm = bmesh.new()
        bmesh.ops.create_uvsphere(bm, u_segments=u, v_segments=v, radius=1.0)
        bmesh.ops.scale(bm, vec=size, verts=bm.verts)
        me = bpy.data.meshes.new(name)
        bm.to_mesh(me)
        bm.free()
        me.materials.append(material)
        ob = bpy.data.objects.new(name, me)
        ob.location, ob.parent = centre, self.root
        bpy.context.scene.collection.objects.link(ob)
        self.shade(ob, 60)
        self.parts.append(ob)
        return ob

    def surface(self, name, sections, material, n=18, spans=6):
        """Lofts an aerofoil surface through (x, z, s_lead, s_trail, thickness)."""
        rows = []
        for a, b in zip(sections[:-1], sections[1:]):
            for k in range(spans):
                rows.append([p + (q - p) * k / spans for p, q in zip(a, b)])
        rows.append(list(sections[-1]))
        span = np.array([sections[-1][0] - sections[0][0], sections[-1][1] - sections[0][1]])
        span = span / np.linalg.norm(span)
        up = np.array([-span[1], span[0]])
        rings = []
        for x, z, lead, trail, thick in rows:
            ring = []
            for k in range(2 * n):
                side = 1 if k < n else -1
                f = k / n if k < n else (2 * n - k) / n
                c = 0.5 - 0.5 * math.cos(math.pi * f)
                y = 5 * thick * (0.2969 * math.sqrt(c) - 0.126 * c - 0.3516 * c**2 + 0.2843 * c**3 - 0.1036 * c**4)
                off = side * y * (trail - lead)
                ring.append(pt(x + up[0] * off, lead + c * (trail - lead), z + up[1] * off))
            rings.append(ring)
        return self.loft(name, rings, material, (True, True), 32)

    def mirrored(self, make, name, sections, material, **kw):
        """Builds the right-hand surface and its mirror image."""
        make(f"{name}_R", sections, material, **kw)
        make(f"{name}_L", [(-x, *rest) for x, *rest in sections], material, **kw)

    def join(self):
        """Joins parts that share a material, to keep draw calls low."""
        groups = {}
        for ob in self.parts:
            groups.setdefault(ob.data.materials[0].name, []).append(ob)
        for material, obs in groups.items():
            bpy.ops.object.select_all(action="DESELECT")
            for ob in obs:
                ob.select_set(True)
            bpy.context.view_layer.objects.active = obs[0]
            bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
            if len(obs) > 1:
                bpy.ops.object.join()
            obs[0].name = obs[0].data.name = f"{self.name}_{material}"
        self.parts = [obs[0] for obs in groups.values()]


def chine_ring(s, w, top, bottom, zc, p_top, p_bottom, n=48):
    """Fuselage section with a sharp chine where the halves meet."""
    ring = []
    for k in range(n):
        a = TAU * k / n
        c, up = math.cos(a), math.sin(a) >= 0
        height = 1 - abs(c) ** (p_top if up else p_bottom)
        ring.append(pt(w * c, s, zc + (top if up else -bottom) * height))
    return ring


def fuselage(b, name, table, material, count=64):
    """Lofts the body through rows of (s, w, top, bottom, zc, p_top, p_bottom)."""
    t = np.array(table)
    u = np.linspace(0, 1, count)
    s = t[0, 0] + (t[-1, 0] - t[0, 0]) * (0.35 * u**2 + 0.65 * u)
    cols = [smooth_interp(t[:, 0], t[:, k], s) for k in range(1, 7)]
    b.loft(name, [chine_ring(s[i], *(c[i] for c in cols)) for i in range(count)], material)


def rounded_quad(corners, s, slant, n=6, r=0.16):
    """Rounded section through four (x, z) corners; slant sweeps it along s."""
    ring = []
    c = np.array(corners, float)
    top, low = c[:, 1].max(), c[:, 1].min()
    for i in range(4):
        prev, here, nxt = c[i - 1], c[i], c[(i + 1) % 4]
        a = here + (prev - here) / np.linalg.norm(prev - here) * r
        d = here + (nxt - here) / np.linalg.norm(nxt - here) * r
        for k in range(n):
            t = k / (n - 1)
            p = (1 - t) ** 2 * a + 2 * t * (1 - t) * here + t**2 * d
            ring.append(pt(p[0], s + slant * (top - p[1]) / max(top - low, 1e-6), p[1]))
    return ring


def intake(b, name, side, front, back, skin, dark, slant):
    """Air intake: a tapering outer shell with a thin lip and a dark duct."""
    (s0, q0), (s1, q1) = front, back
    flip = lambda q: [(side * x, z) for x, z in q]
    lerp = lambda t: [(a[0] + (c[0] - a[0]) * t, a[1] + (c[1] - a[1]) * t) for a, c in zip(q0, q1)]
    rings = [rounded_quad(flip(lerp(t)), s0 + (s1 - s0) * t, slant * (1 - t)) for t in np.linspace(0, 1, 12)]
    b.loft(name, rings, skin, (False, True))
    mid = np.mean(np.array(q0), axis=0)
    shrink = lambda k: [tuple(mid + (np.array(p) - mid) * k) for p in q0]
    lip = [
        rounded_quad(flip(q0), s0, slant),
        rounded_quad(flip(shrink(0.95)), s0 - 0.03, slant),
        rounded_quad(flip(shrink(0.9)), s0 + 0.08, slant),
    ]
    b.loft(f"{name}_lip", lip, skin, (False, False), 60)
    duct = [rounded_quad(flip(shrink(0.9)), s0 + 0.08, slant)] + [
        rounded_quad(flip(shrink(0.88 - 0.1 * t)), s0 + 0.1 + 1.8 * t, slant * (1 - t)) for t in (0.0, 0.5, 1.0)
    ]
    b.loft(f"{name}_duct", duct, dark, (False, True))


def nozzle(b, name, x, z, s, radius, metal, hot, petals=18):
    """Convergent-divergent afterburner nozzle with separate petals."""
    b.lathe(f"{name}_collar", [(s - 0.75, radius * 1.13), (s - 0.1, radius * 1.13), (s - 0.08, radius * 1.04)], (x, z), metal)
    verts, faces = [], []
    for k in range(petals):
        a0, a1 = TAU * (k + 0.05) / petals, TAU * (k + 0.95) / petals
        base = len(verts)
        for st, r in ((s - 0.1, 1.07), (s + 0.35, 1.0), (s + 0.8, 0.82), (s + 0.8, 0.77), (s + 0.3, 0.9)):
            for a in (a0, (a0 + a1) / 2, a1):
                bulge = 1.02 if a not in (a0, a1) else 1.0
                rr = radius * r * bulge
                verts.append(pt(x + rr * math.cos(a), st, z + rr * math.sin(a)))
        for i in range(4):
            for j in range(2):
                q = base + i * 3 + j
                faces.append((q, q + 1, q + 4, q + 3))
    b.mesh(f"{name}_petals", verts, faces, metal, 30)
    b.lathe(f"{name}_throat", [(s + 0.7, radius * 0.79), (s + 0.25, radius * 0.86), (s - 0.6, radius * 0.7)], (x, z), hot, cap=(False, True))
    b.lathe(f"{name}_flameholder", [(s - 0.35, radius * 0.45), (s - 0.28, radius * 0.4), (s - 0.35, radius * 0.35)], (x, z), metal)


def canopy(b, table, glass, frame):
    t = np.array(table)
    s = np.linspace(t[0, 0], t[-1, 0], 30)
    w, h, z = (smooth_interp(t[:, 0], t[:, k], s) for k in (1, 2, 3))
    n = 28
    arch = lambda i, g: [
        pt(g * w[i] * math.cos(math.pi * k / n), s[i], z[i] + g * h[i] * math.sin(math.pi * k / n) ** 0.85) for k in range(n + 1)
    ]
    verts = [v for i in range(len(s)) for v in arch(i, 1.0)]
    m = n + 1
    faces = [(i * m + j, i * m + j + 1, (i + 1) * m + j + 1, (i + 1) * m + j) for i in range(len(s) - 1) for j in range(n)]
    b.mesh("canopy", verts, faces, glass, 60)
    # Sill rails and the rear bow.
    for side in (0, n):
        rail = []
        for i in range(len(s)):
            x, y, zz = arch(i, 1.0)[side]
            rail.append([(x + 0.035 * math.cos(TAU * k / 6), y, zz + 0.03 * math.sin(TAU * k / 6)) for k in range(6)])
        b.loft(f"sill{side}", rail, frame)
    i = int(len(s) * 0.66)
    bow = []
    for dy in (-0.04, 0.04):
        for g in (1.012, 0.97):
            bow.append([(x, y + dy, zz) for x, y, zz in arch(i, g)])
    v = [p for r in (bow[0], bow[2], bow[3], bow[1]) for p in r]
    f = [(r * m + j, r * m + j + 1, ((r + 1) % 4) * m + j + 1, ((r + 1) % 4) * m + j) for r in range(4) for j in range(n)]
    b.mesh("bow", v, f, frame)


def crew(b, s, z, mats):
    """Seat, pilot and instrument coaming, visible through the canopy."""
    dark, cloth, helmet, visor = mats["dark"], mats["cloth"], mats["helmet"], mats["visor"]
    b.box("tub", pt(0, s - 0.1, z - 0.03), (0.78, 2.3, 0.08), dark, bevel=0.02)
    b.box("seat", pt(0, s + 0.42, z + 0.3), (0.5, 0.2, 0.62), dark, (math.radians(-14), 0, 0), 0.04)
    b.box("headrest", pt(0, s + 0.5, z + 0.62), (0.3, 0.16, 0.2), dark, bevel=0.04)
    b.sphere("torso", pt(0, s + 0.16, z + 0.2), (0.25, 0.17, 0.27), cloth)
    for side in (-1, 1):
        b.sphere("shoulder", pt(side * 0.24, s + 0.12, z + 0.3), (0.1, 0.13, 0.11), cloth, 12, 8)
        b.sphere("arm", pt(side * 0.29, s - 0.12, z + 0.14), (0.07, 0.24, 0.07), cloth, 12, 8)
    b.sphere("helmet", pt(0, s + 0.12, z + 0.56), (0.15, 0.17, 0.16), helmet)
    b.sphere("visor", pt(0, s + 0.06, z + 0.555), (0.13, 0.14, 0.09), visor)
    b.box("mask", pt(0, s - 0.06, z + 0.47), (0.1, 0.1, 0.1), dark, bevel=0.03)
    b.box("coaming", pt(0, s - 0.85, z + 0.12), (0.66, 0.5, 0.2), dark, (math.radians(10), 0, 0), 0.05)
    b.box("hud", pt(0, s - 0.62, z + 0.33), (0.24, 0.02, 0.2), visor, (math.radians(-35), 0, 0))


# --------------------------------------------------------------------------
# Textures: top view on the left 70 % of the atlas, side view on the rest
# --------------------------------------------------------------------------


def value_noise(size, cells, rng):
    grid = rng.random((cells + 1, cells + 1))
    u = np.linspace(0, cells, size, endpoint=False)
    i = u.astype(int)
    f = u - i
    f = f * f * (3 - 2 * f)
    a = grid[np.ix_(i, i)] * (1 - f)[None] + grid[np.ix_(i, i + 1)] * f[None]
    c = grid[np.ix_(i + 1, i)] * (1 - f)[None] + grid[np.ix_(i + 1, i + 1)] * f[None]
    return a * (1 - f)[:, None] + c * f[:, None]


class Skin:
    """Paints matching albedo, roughness, metalness and height maps."""

    def __init__(self, size, seed, colours, splinter):
        self.size = size
        self.k = size / ATLAS
        rng = np.random.default_rng(seed)
        # Row = v (forward is up), column = u.
        noise = 0.65 * value_noise(size, 7, rng) + 0.35 * value_noise(size, 17, rng)
        if splinter:
            q = 48
            noise = np.kron(noise[:: size // q, :: size // q][:q, :q], np.ones((size // q + 1,) * 2))[:size, :size]
        t = np.clip((noise - 0.5) * (400 if splinter else 28) + 0.5, 0, 1)[..., None]
        self.albedo = np.array(colours[0]) * (1 - t) + np.array(colours[1]) * t
        if len(colours) > 2:
            t2 = np.clip((value_noise(size, 11, rng) - 0.66) * 200, 0, 1)[..., None]
            self.albedo = self.albedo * (1 - t2) + np.array(colours[2]) * t2
        wear = value_noise(size, 90, rng) * 0.5 + value_noise(size, 28, rng) * 0.5
        self.albedo *= (0.93 + 0.14 * wear)[..., None]
        self.rough = 0.44 + 0.16 * wear
        self.metal = np.full((size, size), 0.38)
        self.height = np.zeros((size, size))
        self.grid_v = (np.arange(size) + 0.5) / self.k  # metres from the tail edge
        self.grid_u = self.grid_v

    def uv(self, x, s, side=False):
        """Atlas metres (u, v) of a point; x is height for the side strip."""
        return (14.0 + x + 1.6 if side else x + 7.0), (CG - s) + 10.0

    def stroke(self, a, c, width, depth=1.0, shade=0.55, side=False):
        (u0, v0), (u1, v1) = self.uv(*a, side), self.uv(*c, side)
        pad = width * 2 + 0.03
        lo = lambda p, q: max(int((min(p, q) - pad) * self.k), 0)
        hi = lambda p, q: min(int((max(p, q) + pad) * self.k) + 1, self.size)
        rows, cols = slice(lo(v0, v1), hi(v0, v1)), slice(lo(u0, u1), hi(u0, u1))
        if rows.start >= rows.stop or cols.start >= cols.stop:
            return
        v, u = np.meshgrid(self.grid_v[rows], self.grid_u[cols], indexing="ij")
        dx, dy = u1 - u0, v1 - v0
        t = np.clip(((u - u0) * dx + (v - v0) * dy) / max(dx * dx + dy * dy, 1e-9), 0, 1)
        dist = np.hypot(u - u0 - t * dx, v - v0 - t * dy)
        m = np.clip((width - dist) * self.k + 0.5, 0, 1)
        self.albedo[rows, cols] *= (1 - m * (1 - shade))[..., None]
        self.rough[rows, cols] = np.maximum(self.rough[rows, cols], m * 0.75)
        self.height[rows, cols] = np.minimum(self.height[rows, cols], -m * depth)

    def path(self, points, width=0.009, closed=False, both=True, side=False, **kw):
        points = list(points) + ([points[0]] if closed else [])
        for a, c in zip(points[:-1], points[1:]):
            self.stroke(a, c, width, side=side, **kw)
            if both and not side:
                self.stroke((-a[0], a[1]), (-c[0], c[1]), width, **kw)

    def hatch(self, x0, x1, s0, s1, teeth=5, **kw):
        """Access panel with saw-tooth edges, as used on stealth aircraft."""
        xs = np.linspace(x0, x1, teeth * 2 + 1)
        d = 0.5 * (x1 - x0) / teeth
        front = [(x, s0 + (d if i % 2 else 0)) for i, x in enumerate(xs)]
        back = [(x, s1 - (d if i % 2 else 0)) for i, x in enumerate(xs)]
        self.path(front, **kw)
        self.path(back, **kw)
        self.path([front[0], back[0]], **kw)
        self.path([front[-1], back[-1]], **kw)

    def fill(self, polygon, colour, amount=1.0, both=True, side=False, metal=None, rough=None):
        for sign in ((1, -1) if both and not side else (1,)):
            poly = np.array([self.uv(sign * x, s, side) for x, s in polygon])
            lo, hi = poly.min(0), poly.max(0)
            rows = slice(max(int(lo[1] * self.k), 0), min(int(hi[1] * self.k) + 1, self.size))
            cols = slice(max(int(lo[0] * self.k), 0), min(int(hi[0] * self.k) + 1, self.size))
            v, u = np.meshgrid(self.grid_v[rows], self.grid_u[cols], indexing="ij")
            inside = np.zeros(u.shape, bool)
            for (x0, y0), (x1, y1) in zip(poly, np.roll(poly, -1, 0)):
                if y0 != y1:
                    inside ^= ((y0 > v) != (y1 > v)) & (u < (x1 - x0) * (v - y0) / (y1 - y0) + x0)
            m = inside * amount
            self.albedo[rows, cols] = self.albedo[rows, cols] * (1 - m[..., None]) + np.array(colour) * m[..., None]
            for field, value in ((self.metal, metal), (self.rough, rough)):
                if value is not None:
                    field[rows, cols] = field[rows, cols] * (1 - m) + value * m

    def rivets(self, a, c, spacing=0.12, side=False):
        n = int(math.dist(a, c) / spacing)
        for k in range(1, n):
            p = tuple(p0 + (p1 - p0) * k / n for p0, p1 in zip(a, c))
            for sign in ((1,) if side else (1, -1)):
                q = (sign * p[0], p[1])
                self.stroke(q, q, 0.006, depth=0.5, shade=0.8, side=side)

    def star(self, x, s, r, colour, both=True, side=False):
        pts = [
            (x + r * (1 if k % 2 == 0 else 0.4) * math.sin(math.pi * k / 5), s - r * (1 if k % 2 == 0 else 0.4) * math.cos(math.pi * k / 5))
            for k in range(10)
        ]
        self.fill(pts, colour, 0.8, both, side)

    def soot(self, s0, s1, half_width):
        """Heat staining that fades in towards the nozzles."""
        v = CG - self.grid_v + 10.0
        u = np.abs(self.grid_u - 7.0)
        m = np.clip((v - s0) / (s1 - s0), 0, 1)[:, None] * np.clip((half_width - u) * 2, 0, 1)[None] * 0.55
        self.albedo = self.albedo * (1 - m[..., None]) + np.array((0.1, 0.095, 0.09)) * m[..., None]

    def images(self, name):
        gy, gx = np.gradient(self.height)
        strength = 0.9
        nrm = np.dstack([-gx * strength, -gy * strength, np.ones_like(gx)])
        nrm /= np.linalg.norm(nrm, axis=2, keepdims=True)
        orm = np.dstack([np.ones_like(self.rough), self.rough, self.metal])
        half = lambda a: (a[::2, ::2] + a[1::2, ::2] + a[::2, 1::2] + a[1::2, 1::2]) / 4
        return (
            to_image(f"{name}_albedo", self.albedo, True),
            to_image(f"{name}_orm", half(orm), False),
            to_image(f"{name}_normal", half(nrm) * 0.5 + 0.5, False),
        )


def to_image(name, rgb, srgb):
    h, w, _ = rgb.shape
    im = bpy.data.images.new(name, w, h, alpha=False)
    if not srgb:
        im.colorspace_settings.name = "Non-Color"
    data = np.ones((h, w, 4), np.float32)
    data[..., :3] = np.clip(rgb, 0, 1)
    im.pixels.foreach_set(data.ravel())
    im.pack()
    return im


def material(name, colour, metallic, roughness, alpha=1.0, emission=None, images=None, coat=0.0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    m.use_backface_culling = alpha == 1.0 and name not in ("metal", "hot", "dark")
    nodes, links = m.node_tree.nodes, m.node_tree.links
    p = nodes["Principled BSDF"]
    p.inputs["Base Color"].default_value = (*colour, 1)
    p.inputs["Metallic"].default_value = metallic
    p.inputs["Roughness"].default_value = roughness
    if coat:
        p.inputs["Coat Weight"].default_value = coat
        p.inputs["Coat Roughness"].default_value = 0.25
    if alpha < 1:
        p.inputs["Alpha"].default_value = alpha
        m.surface_render_method = "BLENDED"
    if emission:
        p.inputs["Emission Color"].default_value = (*emission, 1)
        p.inputs["Emission Strength"].default_value = 1.0
    if images:
        tex = []
        for im in images:
            t = nodes.new("ShaderNodeTexImage")
            t.image = im
            tex.append(t)
        links.new(tex[0].outputs["Color"], p.inputs["Base Color"])
        sep = nodes.new("ShaderNodeSeparateColor")
        links.new(tex[1].outputs["Color"], sep.inputs["Color"])
        links.new(sep.outputs["Green"], p.inputs["Roughness"])
        links.new(sep.outputs["Blue"], p.inputs["Metallic"])
        nm = nodes.new("ShaderNodeNormalMap")
        links.new(tex[2].outputs["Color"], nm.inputs["Color"])
        links.new(nm.outputs["Normal"], p.inputs["Normal"])
    return m


def project_uvs(ob):
    """Top projection for flat areas, side projection for steep ones."""
    me = ob.data
    layer = (me.uv_layers.active or me.uv_layers.new(name="UVMap")).data
    for poly in me.polygons:
        steep = abs(poly.normal.x) > 0.8
        for li in poly.loop_indices:
            x, y, z = me.vertices[me.loops[li].vertex_index].co
            u = 14.0 + min(max(z + 1.6, 0.0), 5.98) if steep else min(x, 6.98) + 7.0
            layer[li].uv = (u / ATLAS, (y + 10.0) / ATLAS)


def common_materials():
    return {
        "dark": material("dark", (0.018, 0.02, 0.022), 0.1, 0.72),
        "metal": material("metal", (0.23, 0.215, 0.2), 0.95, 0.38),
        "hot": material("hot", (0.05, 0.035, 0.03), 0.6, 0.6),
        "cloth": material("cloth", (0.09, 0.105, 0.06), 0.0, 0.92),
        "helmet": material("helmet", (0.42, 0.43, 0.42), 0.1, 0.35),
        "visor": material("visor", (0.02, 0.03, 0.03), 0.6, 0.08),
        "rubber": material("frame", (0.05, 0.055, 0.06), 0.3, 0.5),
    }


# --------------------------------------------------------------------------
# Aircraft
# --------------------------------------------------------------------------


def paint_player():
    k = Skin(2048, 7, [(0.40, 0.43, 0.46), (0.285, 0.31, 0.34)], False)
    edge = (0.47, 0.49, 0.5)
    k.fill([(1.75, 7.45), (6.8, 12.0), (6.8, 12.25), (1.75, 7.8)], edge, 0.8)
    k.fill([(0, 0), (0.34, 1.0), (0, 1.25)], (0.23, 0.245, 0.26), 0.9)
    k.soot(14.2, 18.6, 1.9)
    # Wing: spars, ribs, leading-edge flap, flaperon and aileron.
    k.path([(1.9, 8.25), (6.6, 12.5)], 0.012)
    k.path([(1.9, 13.7), (4.3, 13.0), (6.75, 12.95)], 0.013)
    k.path([(4.3, 13.0), (4.3, 14.35)], 0.013)
    k.path([(2.05, 13.65), (2.05, 15.0)], 0.013)
    for x in (2.7, 3.5, 4.3, 5.1, 5.9):
        k.path([(x, 7.5 + (x - 1.9) * 0.92 + 0.75), (x, 13.5 - (x - 1.9) * 0.18)], 0.006, shade=0.72)
        k.rivets((x + 0.05, 7.5 + (x - 1.9) * 0.92 + 0.85), (x + 0.05, 13.4 - (x - 1.9) * 0.18))
    k.path([(1.9, 11.0), (6.2, 12.6)], 0.006, shade=0.72)
    # Fuselage frames, dorsal panels and weapon-bay doors.
    k.hatch(0.05, 0.72, 7.5, 8.9, 4)
    k.hatch(0.15, 1.45, 9.4, 11.2, 5)
    k.hatch(0.15, 1.5, 11.5, 13.4, 5)
    k.hatch(0.3, 1.5, 13.8, 15.6, 5)
    for s in (1.25, 2.3, 7.2, 9.15, 11.35, 13.6, 15.8, 17.0):
        k.path([(0, s), (1.85, s + 0.25)], 0.008, shade=0.65)
        k.path([(-1.6, s), (1.3, s)], 0.008, side=True, shade=0.65)
        k.rivets((0.1, s + 0.07), (1.8, s + 0.3))
    k.path([(0.0, 7.3), (0.0, 17.0)], 0.007, both=False)
    k.path([(1.78, 8.0), (1.78, 17.0)], 0.01)
    # Tails and stabilisers.
    k.path([(0.5, 15.9), (3.1, 16.65)], 0.013, side=True)
    k.path([(1.3, 13.3), (1.3, 16.9)], 0.007, side=True)
    k.path([(2.2, 14.2), (2.2, 17.0)], 0.007, side=True)
    k.path([(2.1, 16.0), (4.5, 18.4)], 0.008)
    k.fill([(2.75, 14.6), (3.0, 14.8), (3.0, 16.9), (2.75, 16.9)], (0.16, 0.18, 0.2), 0.9, side=True)
    k.star(4.6, 12.0, 0.42, (0.2, 0.22, 0.25))
    k.star(1.75, 15.0, 0.3, (0.2, 0.22, 0.25), side=True)
    # Gun port trough on the right shoulder.
    k.fill([(1.2, 7.3), (1.32, 7.3), (1.36, 8.3), (1.16, 8.3)], (0.08, 0.08, 0.08), 0.85, both=False)
    k.path([(1.1, 7.2), (1.4, 7.2), (1.4, 8.9), (1.1, 8.9)], closed=True, both=False)
    return k


def build_player():
    b = Builder("player_jet")
    mats = common_materials()
    skin = material("skin", (0.4, 0.4, 0.4), 0.4, 0.45, images=paint_player().images("player"))
    glass = material("glass", (0.19, 0.12, 0.035), 0.55, 0.04, alpha=0.52)
    fuselage(b, "body", [
        (0.0, 0.015, 0.012, 0.012, -0.12, 1.5, 1.5),
        (0.7, 0.26, 0.19, 0.17, -0.10, 1.9, 1.9),
        (1.8, 0.56, 0.38, 0.34, -0.05, 2.1, 2.2),
        (3.2, 0.82, 0.52, 0.50, 0.0, 2.2, 2.6),
        (4.8, 1.02, 0.60, 0.62, 0.02, 2.2, 3.0),
        (6.4, 1.22, 0.72, 0.72, 0.02, 2.4, 4.0),
        (8.0, 1.70, 0.82, 0.80, 0.0, 2.6, 6.0),
        (10.5, 1.92, 0.84, 0.82, 0.0, 3.0, 7.0),
        (13.5, 1.92, 0.76, 0.74, 0.02, 3.4, 6.0),
        (15.6, 1.86, 0.62, 0.60, 0.05, 4.0, 5.0),
        (17.2, 1.76, 0.40, 0.38, 0.08, 4.5, 4.5),
    ], skin)
    for side in (1, -1):
        intake(b, f"intake{side}", side,
               (6.1, [(1.0, 0.36), (1.92, 0.18), (1.72, -0.80), (1.02, -0.74)]),
               (12.0, [(0.9, 0.36), (1.90, 0.2), (1.78, -0.74), (0.9, -0.74)]),
               skin, mats["dark"], 0.75)
        b.lathe(f"nacelle{side}", [(12.8, 0.55), (14.5, 0.78), (16.4, 0.8), (17.5, 0.74)], (side * 0.95, 0.06), skin, 36)
        nozzle(b, f"nozzle{side}", side * 0.95, 0.06, 18.05, 0.66, mats["metal"], mats["hot"])
    b.mirrored(b.surface, "wing", [
        (0.95, 0.10, 5.2, 15.0, 0.020),
        (1.75, 0.10, 7.35, 15.1, 0.040),
        (4.2, 0.03, 9.58, 14.4, 0.042),
        (6.6, -0.06, 11.76, 13.72, 0.038),
        (6.82, -0.07, 12.25, 13.62, 0.018),
    ], skin)
    b.mirrored(b.surface, "tail", [
        (1.62, 0.25, 12.4, 16.9, 0.045),
        (2.75, 2.5, 14.55, 17.05, 0.04),
        (3.02, 3.05, 15.1, 17.1, 0.03),
    ], skin)
    b.mirrored(b.surface, "stab", [
        (1.62, 0.02, 15.2, 18.6, 0.035),
        (2.2, 0.02, 15.8, 19.2, 0.035),
        (4.55, 0.0, 18.05, 19.35, 0.03),
    ], skin)
    canopy(b, [
        (2.75, 0.04, 0.02, 0.40), (3.4, 0.36, 0.36, 0.44), (4.3, 0.52, 0.72, 0.46),
        (5.2, 0.54, 0.80, 0.47), (6.2, 0.44, 0.58, 0.55), (7.2, 0.08, 0.12, 0.72),
    ], glass, mats["rubber"])
    crew(b, 4.75, 0.56, mats)
    for side in (1, -1):
        for x in (3.0, 4.7):
            s = 9.4 + (x - 3.0) * 0.8
            b.box("pylon", pt(side * x, s + 1.5, -0.32), (0.11, 2.3, 0.42), skin, bevel=0.03)
            b.box("adapter", pt(side * x, s + 1.5, -0.55), (0.56, 1.5, 0.08), mats["rubber"], bevel=0.02)
    b.box("gun", pt(1.26, 7.75, 0.66), (0.16, 0.9, 0.12), mats["dark"], bevel=0.03)
    b.lathe("pitot", [(-0.55, 0.008), (0.05, 0.022)], (0, -0.12), mats["metal"], 8, (True, False))
    return b


def paint_bandit():
    k = Skin(2048, 21, [(0.42, 0.50, 0.56), (0.24, 0.31, 0.38), (0.13, 0.17, 0.22)], True)
    k.fill([(0, 0), (0.5, 1.7), (0, 1.7)], (0.33, 0.34, 0.34), 0.95)
    k.soot(15.0, 20.2, 2.0)
    k.path([(1.6, 9.2), (7.0, 13.4)], 0.013)
    k.path([(1.8, 14.7), (4.4, 14.3), (6.95, 14.6)], 0.013)
    k.path([(4.4, 14.3), (4.4, 15.7)], 0.013)
    for x in (2.6, 3.5, 4.4, 5.3, 6.2):
        k.path([(x, 9.5 + (x - 1.6) * 0.78), (x, 14.4)], 0.006, shade=0.7)
        k.rivets((x + 0.05, 9.6 + (x - 1.6) * 0.78), (x + 0.05, 14.3))
    for s in (1.7, 3.0, 7.6, 9.0, 10.8, 12.6, 14.4, 16.2, 17.8):
        k.path([(0, s), (2.0, s)], 0.009, shade=0.6)
        k.path([(-1.6, s), (1.2, s)], 0.009, side=True, shade=0.6)
        k.rivets((0.1, s + 0.06), (1.9, s + 0.06))
    k.path([(0.55, 8.0), (0.55, 17.5)], 0.007)
    k.path([(1.4, 8.6), (1.4, 18.0)], 0.007)
    k.path([(0.6, 17.2), (3.3, 18.0)], 0.013, side=True)
    k.fill([(2.95, 15.0), (3.35, 15.0), (3.35, 18.6), (2.95, 18.6)], (0.55, 0.12, 0.08), 0.9, side=True)
    k.star(5.0, 13.0, 0.48, (0.6, 0.1, 0.07))
    k.star(2.0, 16.4, 0.36, (0.6, 0.1, 0.07), side=True)
    return k


def build_bandit():
    b = Builder("bandit_jet")
    mats = common_materials()
    skin = material("skin", (0.4, 0.4, 0.4), 0.3, 0.5, images=paint_bandit().images("bandit"))
    glass = material("glass", (0.10, 0.13, 0.14), 0.45, 0.05, alpha=0.5)
    fuselage(b, "body", [
        (0.0, 0.02, 0.02, 0.02, -0.38, 2.0, 2.0),
        (1.0, 0.36, 0.33, 0.31, -0.28, 2.6, 2.6),
        (2.4, 0.60, 0.56, 0.54, -0.12, 2.8, 2.8),
        (4.2, 0.76, 0.68, 0.72, 0.05, 2.8, 2.8),
        (6.0, 0.88, 0.80, 0.70, 0.18, 2.6, 2.8),
        (8.2, 1.15, 0.86, 0.46, 0.25, 2.2, 3.0),
        (11.0, 1.35, 0.72, 0.34, 0.20, 2.2, 3.0),
        (14.5, 1.15, 0.50, 0.30, 0.12, 2.4, 3.0),
        (17.5, 0.62, 0.32, 0.28, 0.06, 2.6, 2.6),
        (20.6, 0.14, 0.13, 0.13, 0.02, 2.2, 2.2),
    ], skin)
    for side in (1, -1):
        intake(b, f"intake{side}", side,
               (8.0, [(0.72, 0.02), (1.72, 0.02), (1.68, -0.98), (0.76, -0.98)]),
               (13.6, [(0.55, 0.45), (1.85, 0.45), (1.75, -0.66), (0.65, -0.66)]),
               skin, mats["dark"], 0.9)
        b.lathe(f"nacelle{side}", [(11.6, 0.4), (13.2, 0.68), (15.5, 0.76), (18.3, 0.70)], (side * 1.2, -0.1), skin, 36)
        nozzle(b, f"nozzle{side}", side * 1.2, -0.1, 18.9, 0.62, mats["metal"], mats["hot"])
    b.mirrored(b.surface, "wing", [
        (0.55, 0.30, 4.9, 15.6, 0.014),
        (1.25, 0.26, 7.7, 15.7, 0.025),
        (1.9, 0.20, 9.1, 15.75, 0.042),
        (6.85, 0.02, 13.2, 15.6, 0.036),
        (7.05, 0.01, 13.6, 15.55, 0.018),
    ], skin)
    b.mirrored(b.surface, "tail", [
        (1.92, 0.15, 13.9, 18.3, 0.045),
        (2.25, 2.7, 16.4, 18.75, 0.04),
        (2.3, 3.2, 17.2, 18.85, 0.025),
    ], skin)
    b.mirrored(b.surface, "stab", [
        (1.75, -0.12, 16.0, 19.2, 0.04),
        (4.85, -0.16, 18.8, 20.4, 0.032),
    ], skin)
    canopy(b, [
        (3.5, 0.05, 0.02, 0.52), (4.2, 0.36, 0.36, 0.60), (5.0, 0.47, 0.60, 0.68),
        (5.8, 0.47, 0.62, 0.76), (6.8, 0.38, 0.42, 0.86), (7.8, 0.08, 0.1, 1.05),
    ], glass, mats["rubber"])
    crew(b, 5.45, 0.74, mats)
    for side in (1, -1):
        for x in (3.3, 5.0):
            s = 11.0 + (x - 3.3) * 0.8
            b.box("pylon", pt(side * x, s + 1.4, -0.18), (0.11, 2.2, 0.44), skin, bevel=0.03)
            missile_mesh(b, "store", (side * x, -0.56), s - 0.3, 3.1, 0.085, mats["helmet"], mats["dark"], 14)
    b.lathe("pitot", [(-0.9, 0.008), (0.05, 0.022)], (0, -0.38), mats["metal"], 8, (True, False))
    return b


def missile_mesh(b, name, centre, s0, length, radius, body, tip, n=24):
    """Ogive nose, body tube and two sets of cruciform fins."""
    cx, cz = centre
    ogive = [(s0 + 4.2 * radius * t, radius * math.sin(math.pi / 2 * t) ** 0.8) for t in (0.0, 0.08, 0.2, 0.4, 0.65)]
    b.lathe(f"{name}_seeker", ogive, centre, tip, n)
    b.lathe(f"{name}_tube", [
        ogive[-1], (s0 + 4.6 * radius, radius), (s0 + length * 0.36, radius), (s0 + length * 0.362, radius * 1.04),
        (s0 + length * 0.372, radius * 1.04), (s0 + length * 0.374, radius), (s0 + length, radius), (s0 + length, radius * 0.7),
        (s0 + length - 0.15, radius * 0.55),
    ], centre, body, n, (False, True), 30)
    for lead, chord, span, sweep in ((0.42, 0.36, 2.4, 0.26), (0.86, 0.40, 2.5, 0.22)):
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
    b = Builder("missile")
    white = material("body", (0.62, 0.63, 0.62), 0.25, 0.42)
    dark = material("seeker", (0.05, 0.05, 0.055), 0.5, 0.12)
    missile_mesh(b, "missile", (0, 0), CG - 1.6, 3.2, 0.09, white, dark)
    band = material("band", (0.62, 0.42, 0.05), 0.1, 0.5)
    b.lathe("band", [(CG - 0.55, 0.0905), (CG - 0.55, 0.092), (CG - 0.47, 0.092), (CG - 0.47, 0.0905)], (0, 0), band, 24)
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
    # Instrument panel with three displays.
    tilt = math.radians(-14)
    b.box("panel", (0, 0.70, -0.60), (1.04, 0.05, 0.50), dark, (tilt, 0, 0), 0.02)
    for x, w, h, z in ((-0.33, 0.24, 0.24, -0.58), (0, 0.27, 0.30, -0.60), (0.33, 0.24, 0.24, -0.58)):
        b.box("bezel", (x, 0.668, z), (w + 0.05, 0.03, h + 0.05), trim, (tilt, 0, 0), 0.012)
        ob = b.box("screen", (x, 0.650, z), (w, 0.004, h), screen, (tilt, 0, 0))
        ob["keep"] = x
        for k in range(6):
            for sx in (-1, 1):
                b.box("key", (x + sx * (w / 2 + 0.013), 0.65, z - h / 2 + h * (k + 0.5) / 6), (0.014, 0.012, 0.016), knob, (tilt, 0, 0), 0.003)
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
    b.box("throttle", (-0.47, 0.30, -0.47), (0.07, 0.11, 0.12), trim, (0.2, 0, 0), 0.02)
    b.box("stick", (0.47, 0.30, -0.45), (0.045, 0.055, 0.19), trim, (-0.12, 0, 0), 0.018)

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


def export(b, uv):
    b.join()
    if uv:
        for ob in b.parts:
            if ob.name.endswith("_skin"):
                project_uvs(ob)
    triangles = 0
    for ob in b.parts:
        ob.data.calc_loop_triangles()
        triangles += len(ob.data.loop_triangles)
    os.makedirs(OUT, exist_ok=True)
    glb = os.path.join(bpy.app.tempdir, f"{b.name}.glb")
    bpy.ops.export_scene.gltf(filepath=glb, export_format="GLB", export_yup=True, export_apply=True,
                              export_image_format="JPEG", export_jpeg_quality=84, export_animations=False)
    target = os.path.join(OUT, f"{b.name}.gltf")
    glb_to_gltf(glb, target)
    print(f"MODEL {b.name}: {triangles} triangles, {len(b.parts)} meshes, {os.path.getsize(target)} bytes")


def main():
    for build, uv in ((build_player, True), (build_bandit, True), (build_missile, False), (build_cockpit, False)):
        reset()
        export(build(), uv)


if __name__ == "__main__":
    try:
        main()
    except Exception:
        import traceback

        traceback.print_exc()
        sys.exit(1)
