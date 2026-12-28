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
import contextlib
import json
import math
import os
import struct
import sys

import bpy
import bmesh
import numpy as np
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import brand  # noqa: E402
import fleet  # noqa: E402
import fleet_wave2  # noqa: E402
import fleet_wave3  # noqa: E402
import cars  # noqa: E402
import landmarks  # noqa: E402
import sculpt as sculpt_kit  # noqa: E402
import trees as tree_kit  # noqa: E402
import world_models  # noqa: E402

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
# Models of the desktop client. The web client keeps its own lighter ones.
OUT = os.path.join(ROOT, "assets", "models")
CG = 9.8  # station of the centre of mass
SKIN_SIZE = 4096
VOXEL = 0.0075  # resolution of the sculpted pilot
# Tessellation of the two fighters that are drawn most: stations and ring
# points of the body, pilot voxel, canopy grid, aerofoil points and spans.
P_COUNT, P_RING, P_VOXEL = 90, 64, 0.013
P_FOIL, P_SPANS, P_CANOPY, P_LOGO = 14, 5, (36, 32), 2.5
B_COUNT, B_RING, B_VOXEL = 90, 64, 0.013
B_FOIL, B_SPANS, B_CANOPY = 14, 5, (36, 32)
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
        self.groups = {}

    @contextlib.contextmanager
    def group(self, name, pivot, axis):
        """Parts built inside move together: they turn about `axis` at `pivot`.

        The exported node keeps the pivot as its origin and the axis as its
        local +X, so a client only adds a rotation about X.
        """
        before = len(self.parts)
        yield
        self.groups[name] = (Vector(pivot), Vector(axis).normalized())
        for ob in self.parts[before:]:
            ob["group"] = name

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

    def lettering(self, text, centre, right, up, size, material):
        """Flat lettering as geometry, so that it is never mirrored."""
        curve = bpy.data.curves.new("text", "FONT")
        curve.body, curve.size, curve.resolution_u = text, size, 3
        curve.align_x, curve.align_y = "CENTER", "CENTER"
        ob = bpy.data.objects.new("text", curve)
        bpy.context.scene.collection.objects.link(ob)
        bpy.context.view_layer.update()
        me = bpy.data.meshes.new_from_object(ob)
        bpy.data.objects.remove(ob)
        right, up = Vector(right).normalized(), Vector(up).normalized()
        frame = Matrix((right, up, right.cross(up))).transposed().to_4x4()
        me.transform(Matrix.Translation(centre) @ frame)
        me.materials.clear()
        me.materials.append(material)
        out = bpy.data.objects.new("lettering", me)
        bpy.context.scene.collection.objects.link(out)
        out.parent = self.root
        self.parts.append(out)
        return out

    def rod(self, name, p, q, radius, material, n=14, taper=1.0):
        """Round bar between two points."""
        p, q = np.asarray(p, float), np.asarray(q, float)
        d = (q - p) / np.linalg.norm(q - p)
        side = np.cross(d, (0, 0, 1) if abs(d[2]) < 0.9 else (1, 0, 0))
        side /= np.linalg.norm(side)
        up = np.cross(side, d)
        rings = [
            [tuple(c + r * (side * math.cos(TAU * k / n) + up * math.sin(TAU * k / n))) for k in range(n)]
            for c, r in ((p, radius), (q, radius * taper))
        ]
        return self.loft(name, rings, material, angle=40)

    def wheel(self, centre, radius, width, tyre, hub):
        """Tyre with tread grooves and a bolted hub; the axle runs along x."""
        x, y, z = centre
        n = 48
        w = width / 2
        side = [(-w * 0.55, 0.62), (-w * 0.92, 0.68), (-w, 0.82), (-w * 0.88, 0.95)]
        tread = []
        for u in (-0.62, -0.2, 0.2, 0.62):
            tread += [(w * (u - 0.07), 0.995), (w * (u - 0.05), 0.965), (w * (u + 0.05), 0.965), (w * (u + 0.07), 0.995)]
        profile = side + tread + [(-px, pr) for px, pr in reversed(side)]
        rings = [
            [(x + px, y + radius * pr * math.cos(TAU * k / n), z + radius * pr * math.sin(TAU * k / n)) for k in range(n)]
            for px, pr in profile
        ]
        self.loft("tyre", rings, tyre, (True, True), 32)
        for s in (-1, 1):
            dish = [(s * w * 0.62, 0.60), (s * w * 0.75, 0.55), (s * w * 0.5, 0.44), (s * w * 0.55, 0.2), (s * w * 0.95, 0.16)]
            rings = [
                [(x + px, y + radius * pr * math.cos(TAU * k / 32), z + radius * pr * math.sin(TAU * k / 32)) for k in range(32)]
                for px, pr in dish
            ]
            self.loft("hub", rings, hub, (False, True), 25)
            for k in range(8):
                a = TAU * k / 8
                c = (x + s * w * 0.56, y + radius * 0.32 * math.cos(a), z + radius * 0.32 * math.sin(a))
                self.rod("bolt", c, (c[0] + s * 0.02, c[1], c[2]), 0.014, hub, 6)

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

    def surface(self, name, sections, material, n=22, spans=8, chord=(0.0, 1.0)):
        """Lofts an aerofoil surface through (x, z, s_lead, s_trail, thickness).

        `chord` keeps only a part of the section, to cut out control surfaces.
        """
        c0, c1 = chord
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
                c = c0 + (c1 - c0) * (0.5 - 0.5 * math.cos(math.pi * f))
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
            groups.setdefault((ob.get("group", self.name), ob.data.materials[0].name), []).append(ob)
        for (group, material), obs in groups.items():
            bpy.ops.object.select_all(action="DESELECT")
            for ob in obs:
                ob.select_set(True)
            bpy.context.view_layer.objects.active = obs[0]
            bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
            if len(obs) > 1:
                bpy.ops.object.join()
            obs[0].name = obs[0].data.name = f"{group}__{material}"
        self.parts = [obs[0] for obs in groups.values()]


def chine_ring(s, w, top, bottom, zc, p_top, p_bottom, sharp=1.0, n=128):
    """Fuselage section: an ellipse that sharpens into a chine."""
    ring = []
    for k in range(n):
        a = TAU * k / n
        c, up = math.cos(a), math.sin(a) >= 0
        chine = 1 - abs(c) ** (p_top if up else p_bottom)
        height = abs(math.sin(a)) * (1 - sharp) + chine * sharp
        ring.append(pt(w * c, s, zc + (top if up else -bottom) * height))
    return ring


def ogive(length, radius, s):
    """Radius of a tangent ogive, `s` metres behind its tip."""
    rho = (radius**2 + length**2) / (2 * radius)
    return math.sqrt(max(rho**2 - (length - s) ** 2, 0)) + radius - rho


def nose_rows(length, width, top, bottom, z0, z1):
    """Table rows of a tangent-ogive nose with an elliptic section."""
    rows = []
    for s in (0.0, 0.015, 0.05, 0.11, 0.2, 0.33, 0.5, 0.75, 1.0, 1.35, 1.7, 2.05, length):
        r = max(ogive(length, 1.0, s), 0.012)
        rows.append((s, width * r, top * r, bottom * r, z0 + (z1 - z0) * (s / length) ** 1.6, 2.2, 2.4))
    return rows


def fuselage(b, name, table, material, holes=(), radome=None, sharpen=(2.4, 4.4), count=170, n=128):
    """Lofts the body through rows of (s, w, top, bottom, zc, p_top, p_bottom).

    `holes` are openings (s0, s1, angle0, angle1) in degrees; the matching
    grids of skin points are returned, so that wells and doors fit exactly.
    `radome` is (station, material) for the part ahead of a frame.
    """
    t = np.array(table)
    u = np.linspace(0, 1, count)
    s = t[0, 0] + (t[-1, 0] - t[0, 0]) * (0.45 * u**2 + 0.55 * u)
    # Move the nearest frames onto the hole and radome edges.
    for edge in [q for h in holes for q in h[:2]] + ([radome[0]] if radome else []):
        s[np.argmin(abs(s - edge))] = edge
    cols = [smooth_interp(t[:, 0], t[:, k], s) for k in range(1, 7)]
    ease = np.clip((s - sharpen[0]) / (sharpen[1] - sharpen[0]), 0, 1)
    ease = ease * ease * (3 - 2 * ease)
    grid = np.array([chine_ring(s[i], *(c[i] for c in cols), ease[i], n) for i in range(count)])
    patches, skip = [], set()
    for s0, s1, a0, a1 in holes:
        i0, i1 = (int(np.argmin(abs(s - q))) for q in (s0, s1))
        k0, k1 = round(a0 / 360 * n), round(a1 / 360 * n)
        skip |= {(i, k % n) for i in range(i0, i1) for k in range(k0, k1)}
        patches.append(grid[i0 : i1 + 1][:, [k % n for k in range(k0, k1 + 1)]])
    split = int(np.argmin(abs(s - radome[0]))) if radome else 0
    for lo, hi, mat in ((0, split, radome and radome[1]), (split, count - 1, material)):
        if hi <= lo:
            continue
        rows = grid[lo : hi + 1]
        faces = [((i - lo) * n + k, (i - lo) * n + (k + 1) % n, (i - lo + 1) * n + (k + 1) % n, (i - lo + 1) * n + k)
                 for i in range(lo, hi) for k in range(n) if (i, k) not in skip]
        if lo == 0:
            faces.append(tuple(range(n)))
        if hi == count - 1:
            faces.append(tuple(range(len(rows) * n - n, len(rows) * n)))
        b.mesh(name if mat is material else "radome", rows.reshape(-1, 3), faces, mat, 40)
    return patches


def rim(patch):
    """Boundary loop of a grid of points."""
    p = [tuple(map(float, q)) for q in np.concatenate([patch[0, :-1], patch[:-1, -1], patch[-1, :0:-1], patch[:0:-1, 0]])]
    return p


def well(b, name, patch, z, material, inset=0.012):
    """Walls and floor of a bay behind an opening in the skin."""
    loop = rim(patch)
    centre = np.mean(np.array(loop), axis=0)
    pull = lambda p, d: tuple(p[k] + (d * math.copysign(1, centre[k] - p[k]) if abs(centre[k] - p[k]) > d else 0) for k in (0, 1))
    n = len(loop)
    verts = loop + [(*pull(p, inset), p[2] + math.copysign(0.02, z - p[2])) for p in loop] + [(*pull(p, inset), z) for p in loop]
    faces = [(i * n + j, i * n + (j + 1) % n, (i + 1) * n + (j + 1) % n, (i + 1) * n + j) for i in range(2) for j in range(n)]
    faces.append(tuple(range(2 * n, 3 * n)))
    ob = b.mesh(name, verts, faces, material, 30)
    # The visible side is the inside.
    ob.data.flip_normals()
    return ob


def door(b, name, patch, material, lining, gap=0.006, thickness=0.022):
    """Panel that closes a skin patch, with ribs on its inner face."""
    p = np.array(patch, float)
    centre = p.reshape(-1, 3).mean(0)
    span = np.maximum(np.ptp(p.reshape(-1, 3), axis=0), 1e-6)
    p[..., :2] = centre[:2] + (p[..., :2] - centre[:2]) * (1 - 2 * gap / span[:2])
    rows, cols = p.shape[:2]
    inner = p + np.array((0, 0, thickness if centre[2] < 0 else -thickness))
    verts = np.concatenate([p.reshape(-1, 3), inner.reshape(-1, 3)])
    at = lambda i, j, side=0: side * rows * cols + i * cols + j
    faces = []
    for i in range(rows - 1):
        for j in range(cols - 1):
            for side in (0, 1):
                faces.append((at(i, j, side), at(i, j + 1, side), at(i + 1, j + 1, side), at(i + 1, j, side)))
    for i in range(rows - 1):
        for j in (0, cols - 1):
            faces.append((at(i, j), at(i + 1, j), at(i + 1, j, 1), at(i, j, 1)))
    for j in range(cols - 1):
        for i in (0, rows - 1):
            faces.append((at(i, j), at(i, j + 1), at(i, j + 1, 1), at(i, j, 1)))
    b.mesh(name, verts, faces, material, 35)
    up = (0, 0, 0.012 if centre[2] < 0 else -0.012)
    for i in np.linspace(1, rows - 2, 4).astype(int):
        b.rod("doorrib", inner[i, 0] * 0.96 + inner[i, -1] * 0.04 + up, inner[i, -1] * 0.96 + inner[i, 0] * 0.04 + up, 0.012, lining, 8)
    for j in (0.2, 0.8):
        k = int(j * (cols - 1))
        b.rod("doorrib", inner[1, k] + up, inner[-2, k] + up, 0.010, lining, 8)


def canoe(b, x, s0, s1, z, width, height, material, n=20):
    """Streamlined fairing over a hinge or actuator."""
    rings = []
    for t in np.linspace(0, 1, 15):
        r = max(math.sin(math.pi * t**0.72) ** 0.75, 0.02)
        rings.append([pt(x + width / 2 * r * math.cos(TAU * k / n), s0 + (s1 - s0) * t, z + height / 2 * r * math.sin(TAU * k / n)) for k in range(n)])
    b.loft("fairing", rings, material, angle=50)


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


def intake(b, name, side, front, back, skin, dark, slant, opening=None):
    """Air intake: a tapering outer shell with a thin lip and a dark duct."""
    (s0, q0), (s1, q1) = front, back
    flip = lambda q: [(side * x, z) for x, z in q]
    lerp = lambda t: [(a[0] + (c[0] - a[0]) * t, a[1] + (c[1] - a[1]) * t) for a, c in zip(q0, q1)]
    rings = [rounded_quad(flip(lerp(t)), s0 + (s1 - s0) * t, slant * (1 - t)) for t in np.linspace(0, 1, 45)]
    shell = b.loft(name, rings, skin, (False, True))
    if opening:
        # The main gear well continues through the bottom of the shell.
        bm = bmesh.new()
        bm.from_mesh(shell.data)
        inside = []
        for f in bm.faces:
            c = f.calc_center_median()
            if opening[0] < CG - c.y < opening[1] and f.normal.z < -0.8 and c.z < -0.5:
                inside.append(f)
        bmesh.ops.delete(bm, geom=inside, context="FACES")
        bm.to_mesh(shell.data)
        bm.free()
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


def nozzle(b, name, x, z, s, radius, metal, hot, petals=24):
    """Convergent-divergent afterburner nozzle with articulated petals.

    Outer turkey feathers overlap thin seals, an inner ring forms the throat
    and the duct ends in a flame holder with radial gutters.
    """
    b.lathe(f"{name}_collar", [(s - 0.75, radius * 1.13), (s - 0.42, radius * 1.15), (s - 0.40, radius * 1.17), (s - 0.34, radius * 1.17),
                               (s - 0.32, radius * 1.15), (s - 0.1, radius * 1.13), (s - 0.08, radius * 1.04)], (x, z), metal, 64)
    verts, faces = [], []

    def ring(count, half, profile, bulge, phase=0.0):
        for k in range(count):
            mid = TAU * (k + 0.5 + phase) / count
            base, m = len(verts), 5
            for st, r in profile:
                for j in range(m):
                    u = j / (m - 1) * 2 - 1
                    a = mid + u * half * TAU / count
                    rr = radius * r * (1 + bulge * (1 - u * u))
                    verts.append(pt(x + rr * math.cos(a), st, z + rr * math.sin(a)))
            for i in range(len(profile) - 1):
                for j in range(m - 1):
                    q = base + i * m + j
                    faces.append((q, q + 1, q + m + 1, q + m))

    outer = ((s - 0.1, 1.08), (s + 0.12, 1.06), (s + 0.36, 0.99), (s + 0.62, 0.90), (s + 0.82, 0.82), (s + 0.835, 0.795), (s + 0.80, 0.78))
    ring(petals, 0.44, outer, 0.022)
    ring(petals, 0.16, tuple((st, r * 0.985) for st, r in outer[:5]), 0.0, 0.5)
    b.mesh(f"{name}_petals", verts, faces, metal, 28)
    verts, faces = [], []
    ring(petals, 0.46, ((s + 0.80, 0.775), (s + 0.55, 0.80), (s + 0.28, 0.74), (s + 0.05, 0.70), (s - 0.2, 0.78)), -0.02)
    b.mesh(f"{name}_inner", verts, faces, hot, 28)
    for k in range(petals // 2):
        a = TAU * (k + 0.5) / (petals // 2)
        c, d = math.cos(a), math.sin(a)
        rr = radius * 1.145
        b.rod(f"{name}_link", pt(x + rr * c, s - 0.3, z + rr * d), pt(x + rr * 0.955 * c, s + 0.2, z + rr * 0.955 * d), 0.012, metal, 6)
    b.lathe(f"{name}_duct", [(s + 0.3, radius * 0.80), (s - 0.2, radius * 0.80), (s - 0.9, radius * 0.74)], (x, z), hot, 48, cap=(False, True))
    for rr in (0.22, 0.42, 0.60):
        b.lathe(f"{name}_gutter", [(s - 0.62, radius * (rr + 0.035)), (s - 0.54, radius * rr), (s - 0.62, radius * (rr - 0.035))], (x, z), metal, 40)
    for k in range(8):
        c, d = math.cos(TAU * k / 8), math.sin(TAU * k / 8)
        b.rod(f"{name}_spoke", pt(x + 0.1 * radius * c, s - 0.6, z + 0.1 * radius * d), pt(x + 0.72 * radius * c, s - 0.6, z + 0.72 * radius * d), 0.014, metal, 6)
    b.sphere(f"{name}_cone", pt(x, s - 0.72, z), (radius * 0.18, 0.3, radius * 0.18), metal)


def interpolate(sections, x):
    """Section of a surface at one span station."""
    xs = [q[0] for q in sections]
    return tuple(float(np.interp(x, xs, [q[k] for q in sections])) for k in range(5))


def hinge(sections, x0, x1, c):
    """Hinge line at a chord fraction: its root point and direction."""
    ends = []
    for x in (x0, x1):
        q = interpolate(sections, x)
        ends.append(np.array(pt(q[0], q[2] + c * (q[3] - q[2]), q[1])))
    return tuple(ends[0]), tuple(ends[1] - ends[0])


def flapped(b, name, sections, x0, x1, c, material, moving, spans=8, n=22):
    """Surface with a separate trailing-edge flap between two span stations."""
    inner = [q for q in sections if q[0] < x0 - 1e-6] + [interpolate(sections, x0)]
    middle = [interpolate(sections, x0)] + [q for q in sections if x0 < q[0] < x1] + [interpolate(sections, x1)]
    outer = [interpolate(sections, x1)] + [q for q in sections if q[0] > x1 + 1e-6]
    pivot, axis = hinge(sections, x0, x1, c)
    for side, tag in ((1, "R"), (-1, "L")):
        flip = lambda part: [(side * q[0], *q[1:]) for q in part]
        if len(inner) > 1:
            b.surface(f"{name}_in", flip(inner), material, spans=spans, n=n)
        b.surface(f"{name}_mid", flip(middle), material, spans=spans, n=n, chord=(0.0, c - 0.004))
        if len(outer) > 1:
            b.surface(f"{name}_out", flip(outer), material, spans=spans, n=n)
        # The axis always points right (or up), so equal angles mean the same.
        direction = np.array((side * axis[0], axis[1], axis[2]))
        if abs(direction[0]) > abs(direction[2]) and direction[0] < 0:
            direction = -direction
        with b.group(f"{moving}_{tag}", (side * pivot[0], *pivot[1:]), direction):
            b.surface(moving, flip([(q[0] + d, *q[1:]) for q, d in zip(middle, [0.012] + [0] * (len(middle) - 2) + [-0.012])]),
                      material, n=n, spans=spans, chord=(c + 0.004, 1.0))


def landing_gear(b, mats, bays, mains):
    """Tricycle gear in the down position, with doors in the closed position.

    `bays` are the skin patches cut for the nose and for the main wells.
    """
    chrome, white, tyre, dark = mats["chrome"], mats["strut"], mats["tyre"], mats["dark"]
    lamp, skin = mats["lamp"], mats["skin"]
    yellow = mats["yellow"]
    # Nose leg: oleo, torque links, drag brace, steering jack and lights.
    s, axle = 4.5, -2.25
    with b.group("gear_nose", pt(0, s, -0.45), (1, 0, 0)):
        b.rod("leg", pt(0, s, -0.30), pt(0, s, -1.45), 0.072, white, 24)
        for z in (-0.72, -1.02, -1.38):
            b.rod("collar", pt(0, s, z), pt(0, s, z - 0.07), 0.090, white, 24)
        b.rod("oleo", pt(0, s, -1.45), pt(0, s, -2.02), 0.046, chrome, 24)
        for side in (-1, 1):
            b.box("fork", pt(side * 0.15, s, -2.1), (0.035, 0.09, 0.34), white, bevel=0.01)
            b.rod("jack", pt(side * 0.13, s + 0.05, -1.2), pt(side * 0.13, s - 0.16, -1.2), 0.028, chrome, 12)
            b.rod("lampcase", pt(side * 0.15, s - 0.02, -1.02), pt(side * 0.15, s - 0.14, -1.02), 0.055, white, 20, 1.35)
            b.rod("lens", pt(side * 0.15, s - 0.14, -1.02), pt(side * 0.15, s - 0.152, -1.02), 0.066, lamp, 20)
            b.rod("trunnion", pt(side * 0.02, s, -0.42), pt(side * 0.27, s, -0.42), 0.040, white, 16)
        b.box("crown", pt(0, s, -1.96), (0.34, 0.1, 0.07), white, bevel=0.015)
        b.rod("axle", pt(-0.19, s, axle), pt(0.19, s, axle), 0.035, chrome, 14)
        for sx in (-0.035, 0.035):
            b.rod("link", pt(sx, s + 0.08, -1.4), pt(sx, s + 0.27, -1.68), 0.018, white, 10)
            b.rod("link", pt(sx, s + 0.27, -1.68), pt(sx, s + 0.05, -1.95), 0.018, white, 10)
        b.rod("pin", pt(-0.06, s + 0.27, -1.68), pt(0.06, s + 0.27, -1.68), 0.020, chrome, 10)
        # Folding drag brace and the retraction actuator.
        b.rod("brace", pt(0.09, s - 0.06, -1.1), pt(0.09, s - 1.0, -0.38), 0.030, white, 12)
        b.rod("brace", pt(-0.09, s - 0.06, -1.1), pt(-0.09, s - 1.0, -0.38), 0.030, white, 12)
        b.rod("cylinder", pt(0, s - 1.05, -0.34), pt(0, s - 0.52, -0.62), 0.040, white, 16)
        b.rod("piston", pt(0, s - 0.52, -0.62), pt(0, s - 0.08, -0.86), 0.021, chrome, 14)
        for sx, r in ((0.082, 0.010), (-0.080, 0.008), (0.060, 0.006)):
            b.rod("hose", pt(sx, s + 0.045, -0.5), pt(sx * 0.9, s + 0.04, -1.9), r, dark, 8)
        b.box("towbar", pt(0, s - 0.10, -1.93), (0.10, 0.12, 0.035), yellow, bevel=0.008)
        b.wheel(pt(0, s, axle), 0.30, 0.22, tyre, mats["hub"])
    s, axle = 10.65, -2.13
    for side, tag in ((1, "R"), (-1, "L")):
        x0, x1 = side * 1.45, side * 1.62
        with b.group(f"gear_main_{tag}", pt(x0, s, -0.45), (0, side, 0)):
            b.rod("leg", pt(x0, s, -0.30), pt(x0 + side * 0.09, s, -1.35), 0.098, white, 26)
            for z in (-0.80, -1.28):
                f = (-0.30 - z) / 1.05 * 0.09
                b.rod("collar", pt(x0 + side * f, s, z), pt(x0 + side * (f + 0.01), s, z - 0.11), 0.122, white, 26)
            b.rod("trunnion", pt(x0, s - 0.34, -0.42), pt(x0, s + 0.34, -0.42), 0.055, white, 18)
            b.rod("oleo", pt(x0 + side * 0.09, s, -1.35), pt(x1, s, axle), 0.062, chrome, 26)
            b.rod("axle", pt(x1 - side * 0.09, s, axle), pt(side * 1.95, s, axle), 0.055, chrome, 16)
            b.rod("brace", pt(x0 - side * 0.02, s + 0.02, -1.12), pt(side * 0.62, s, -0.46), 0.038, white, 14)
            b.rod("brace", pt(x0 + side * 0.03, s - 0.05, -1.15), pt(x0, s - 0.52, -0.46), 0.032, white, 14)
            b.rod("cylinder", pt(side * 0.52, s + 0.22, -0.36), pt(side * 0.98, s + 0.12, -0.60), 0.048, white, 16)
            b.rod("piston", pt(side * 0.98, s + 0.12, -0.60), pt(x0 - side * 0.02, s + 0.05, -0.86), 0.025, chrome, 14)
            for ds in (0.30,):
                for off in (-0.04, 0.04):
                    b.rod("link", pt(x0 + side * 0.08, s + 0.1 + off, -1.3), pt(x0 + side * 0.12, s + ds + off, -1.6), 0.021, white, 10)
                    b.rod("link", pt(x0 + side * 0.12, s + ds + off, -1.6), pt(x1, s + 0.07 + off, -2.0), 0.021, white, 10)
            for off, r in ((0.05, 0.012), (0.075, 0.009), (-0.06, 0.007)):
                b.rod("hose", pt(x0 + side * 0.105, s + off, -0.5), pt(x1 + side * 0.05, s + off, -2.05), r, dark, 8)
            b.rod("disc", pt(side * 1.70, s, axle), pt(side * 1.76, s, axle), 0.23, mats["metal"], 32)
            for k in range(6):
                a = TAU * k / 6
                b.box("caliper", pt(side * 1.69, s + 0.17 * math.cos(a), axle + 0.17 * math.sin(a)), (0.05, 0.07, 0.07), dark, (a, 0, 0), 0.01)
            b.wheel(pt(side * 1.87, s, axle), 0.42, 0.28, tyre, mats["hub"])
            # The outer door rides on the leg and closes the outboard half.
            b.box("legdoor", pt(x0 + side * 0.355, s, -0.72), (0.026, 1.06, 0.74), skin, (0, side * -0.05, 0), 0.008)
            for ds in (-0.3, 0.3):
                b.rod("doorlink", pt(x0 + side * 0.05, s + ds * 0.3, -0.85), pt(x0 + side * 0.345, s + ds, -0.85), 0.016, white, 10)
    # Bays with frames, pipes and wiring.
    with b.group("gear_bay", pt(0, 9.8, 0), (1, 0, 0)):
        for index, patch in enumerate(bays):
            top = -0.10 if index == 0 else -0.24
            well(b, "well", patch, top, mats["bay"])
            q = patch.reshape(-1, 3)
            (x0, y0, _), (x1, y1, _) = q.min(0), q.max(0)
            for y in np.linspace(y0, y1, 6)[1:-1]:
                b.box("frame", ((x0 + x1) / 2, y, top - 0.035), (x1 - x0 - 0.03, 0.035, 0.07), mats["bay"], bevel=0.004)
                for x in (x0 + 0.03, x1 - 0.03):
                    b.box("rib", (x, y, (top + q[:, 2].max()) / 2), (0.05, 0.03, abs(q[:, 2].max() - top) * 0.9), mats["bay"], bevel=0.004)
            for f, r, mat in ((0.22, 0.016, chrome), (0.30, 0.011, yellow), (0.72, 0.014, dark), (0.80, 0.009, chrome)):
                x = x0 + (x1 - x0) * f
                b.rod("pipe", (x, y0 + 0.02, top - 0.085), (x, y1 - 0.02, top - 0.085), r, mat, 10)
    nose = bays[0]
    middle = nose.shape[1] // 2
    # Patches run with the section angle: from the left side to the right.
    for half, side, tag in ((nose[:, middle:], 1, "R"), (nose[:, : middle + 1], -1, "L")):
        edge = half[:, -1 if side > 0 else 0].mean(0)
        with b.group(f"gear_door_nose_{tag}", (edge[0], edge[1], edge[2] + 0.01), (0, -side, 0)):
            door(b, "door", half, skin, mats["bay"])
            b.rod("arm", (edge[0] - side * 0.13, edge[1] - 0.3, edge[2] + 0.02), (edge[0] - side * 0.04, edge[1] - 0.3, edge[2] + 0.17), 0.013, chrome, 10)
    for patch, side, tag in ((mains[0], 1, "R"), (mains[1], -1, "L")):
        edge = patch[:, 0 if side > 0 else -1].mean(0)
        with b.group(f"gear_door_main_{tag}", (edge[0], edge[1], edge[2] + 0.01), (0, side, 0)):
            door(b, "door", patch, skin, mats["bay"])
            for ds in (-0.35, 0.35):
                b.rod("arm", (edge[0] + side * 0.24, edge[1] + ds, edge[2] + 0.03), (edge[0] + side * 0.05, edge[1] + ds, edge[2] + 0.22), 0.018, chrome, 10)


def canopy(b, table, glass, frame, steps=52, n=48):
    t = np.array(table)
    s = np.linspace(t[0, 0], t[-1, 0], steps)
    w, h, z = (smooth_interp(t[:, 0], t[:, k], s) for k in (1, 2, 3))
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


def crew(b, s, z, mats, hole, voxel=VOXEL):
    """Cockpit tub, ejection seat, pilot, displays and head-up display.

    The origin of everything inside is the centre of the pilot's helmet.
    """
    o = Vector(pt(0, s + 0.10, z + 0.50))
    at = lambda x, y, dz: (o.x + x, o.y + y, o.z + dz)
    dark, trim = mats["dark"], mats["rubber"]
    well(b, "tub", hole, o.z - 1.12, mats["tub"])
    sculpt_kit.ejection_seat(b, o, mats)
    sculpt_kit.pilot(b, o, mats, voxel)
    for side in (-1, 1):
        b.box("console", at(side * 0.355, 0.24, -0.80), (0.13, 0.86, 0.32), dark, bevel=0.015)
        for i in range(7):
            for j in range(2):
                b.box("switch", at(side * (0.33 + 0.05 * j), 0.62 - 0.075 * i, -0.632), (0.016, 0.020, 0.022), mats["steel"] if (i + j) % 3 else mats["yellow"], bevel=0.003)
        b.rod("grip", at(side * 0.345, 0.36, -0.64), at(side * 0.345, 0.36, -0.495), 0.024, dark, 16)
    # Instrument panel with three displays under a hooded glareshield.
    tilt = math.radians(-16)
    b.box("dash", at(0, 0.70, -0.42), (0.74, 0.05, 0.42), dark, (tilt, 0, 0), 0.015)
    glow = mats["display"]
    for index, (x, w) in enumerate(((-0.235, 0.20), (0, 0.22), (0.235, 0.20))):
        display(b, at(x, 0.655, -0.40), w, w, tilt, mats["vest_dark"], glow, index)
    n, rows = 20, []
    for y, dz, half, drop in ((0.60, -0.215, 0.36, 0.10), (0.66, -0.195, 0.375, 0.11), (0.82, -0.205, 0.37, 0.12), (1.02, -0.27, 0.30, 0.12)):
        rows.append([at(half * u, y, dz - drop * abs(u) ** 2.6) for u in np.linspace(-1, 1, n)])
    verts = [v for r in rows for v in r] + [(x, y, q - 0.018) for r in rows for x, y, q in r]
    faces = []
    for layer in (0, 4 * n):
        faces += [(layer + i * n + j, layer + i * n + j + 1, layer + (i + 1) * n + j + 1, layer + (i + 1) * n + j) for i in range(3) for j in range(n - 1)]
    faces += [(j, j + 1, 4 * n + j + 1, 4 * n + j) for j in range(n - 1)]
    b.mesh("glareshield", verts, faces, mats["black"], 60)
    # Head-up display: projector, frame and combiner glass.
    b.box("projector", at(0, 0.74, -0.165), (0.17, 0.20, 0.07), dark, bevel=0.012)
    lean = math.radians(-32)
    b.box("combiner", at(0, 0.70, -0.045), (0.185, 0.005, 0.175), mats["combiner"], (lean, 0, 0))
    for side in (-1, 1):
        b.box("frame", at(side * 0.097, 0.70, -0.055), (0.009, 0.014, 0.195), trim, (lean, 0, 0), 0.002)
    b.box("frame", at(0, 0.654, 0.030), (0.20, 0.012, 0.008), trim, (lean, 0, 0), 0.002)


def display(b, centre, w, h, tilt, bezel, glow, page):
    """Recessed screen with a bezel, keys and one page of the display atlas."""
    c, d = math.cos(tilt), math.sin(tilt)
    # Local axes: right, up along the tilted face, and towards the pilot.
    up, out = np.array((0, -d, c)), np.array((0, -c, -d))
    centre = np.array(centre, float)
    place = lambda x, y, lift: centre + np.array((x, 0, 0)) + up * y + out * lift
    for x, y, sx, sy in ((0, h / 2 + 0.014, w + 0.056, 0.028), (0, -h / 2 - 0.014, w + 0.056, 0.028), (w / 2 + 0.014, 0, 0.028, h), (-w / 2 - 0.014, 0, 0.028, h)):
        b.box("bezel", place(x, y, 0.004), (sx, 0.022, sy), bezel, (tilt, 0, 0), 0.004)
    for k in range(5):
        for x, y in ((w / 2 + 0.014, h * (k - 2) / 5), (-w / 2 - 0.014, h * (k - 2) / 5), (w * (k - 2) / 5, h / 2 + 0.014), (w * (k - 2) / 5, -h / 2 - 0.014)):
            b.box("key", place(x, y, 0.017), (0.014, 0.007, 0.010), bezel, (tilt, 0, 0), 0.002)
    verts = [place(x * w / 2, y * h / 2, 0.0) for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    ob = b.mesh("screen", verts, [(0, 1, 2, 3)], glow)
    if ob.data.polygons[0].normal.y > 0:
        ob.data.flip_normals()
    layer = ob.data.uv_layers.new(name="UVMap").data
    for loop in ob.data.loops:
        co = np.array(ob.data.vertices[loop.vertex_index].co) - centre
        layer[loop.index].uv = ((page + 0.5 + co[0] / w) / 3, 0.5 + float(co @ up) / h)


def tactical_pages(size=512):
    """Three display pages side by side: engine, attitude radar and stores."""
    from PIL import Image, ImageDraw, ImageFont

    im = Image.new("RGB", (size * 3, size), (1, 5, 6))
    g = ImageDraw.Draw(im)
    path = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf"
    font = lambda px: ImageFont.truetype(path, px) if os.path.exists(path) else ImageFont.load_default(px)
    green, cyan, amber, red, white = (70, 235, 120), (70, 200, 245), (250, 180, 60), (250, 70, 55), (215, 230, 230)
    # Left: engines and fuel.
    g.text((24, 16), "ENG", green, font(34))
    for k, (label, value) in enumerate((("N2 %", 96), ("EGT", 82), ("NOZ", 64))):
        for side in (0, 1):
            cx, cy = 140 + 230 * side, 128 + 122 * k
            g.arc((cx - 50, cy - 50, cx + 50, cy + 50), 140, 400, (40, 90, 70), 7)
            g.arc((cx - 50, cy - 50, cx + 50, cy + 50), 140, 140 + 2.6 * value, amber if k == 1 else green, 7)
            g.text((cx, cy), str(value), white, font(30), anchor="mm")
        g.text((255, 128 + 122 * k), label, cyan, font(22), anchor="mm")
    g.text((255, 484), "FUEL 11.2", green, font(28), anchor="mm")
    # Centre: tactical situation with range rings, own ship and tracks.
    x0 = size
    for r in (90, 170, 245):
        g.ellipse((x0 + 256 - r, 300 - r, x0 + 256 + r, 300 + r), outline=(30, 110, 100), width=3)
    for a in range(0, 360, 30):
        c, d = math.cos(math.radians(a)), math.sin(math.radians(a))
        g.line((x0 + 256 + 235 * c, 300 + 235 * d, x0 + 256 + 250 * c, 300 + 250 * d), fill=(60, 190, 160), width=3)
    g.polygon([(x0 + 256, 300), (x0 + 120, 40), (x0 + 392, 40)], outline=(40, 140, 170))
    g.polygon([(x0 + 256, 282), (x0 + 270, 318), (x0 + 242, 318)], fill=cyan)
    for x, y, colour in ((200, 150, red), (300, 110, red), (345, 205, amber), (150, 380, green)):
        g.polygon([(x0 + x, y - 15), (x0 + x + 14, y + 11), (x0 + x - 14, y + 11)], outline=colour, width=4)
        g.line((x0 + x, y - 15, x0 + x + 8, y - 40), fill=colour, width=3)
    g.text((x0 + 20, 14), "TSD 40NM", cyan, font(30))
    g.text((x0 + 380, 470), "HDG 004", green, font(26))
    # Right: stores with the aircraft outline.
    x0 = 2 * size
    g.text((x0 + 24, 16), "SMS  A/A", green, font(34))
    g.polygon([(x0 + 256, 80), (x0 + 285, 200), (x0 + 440, 300), (x0 + 440, 335), (x0 + 295, 320), (x0 + 300, 390), (x0 + 212, 390), (x0 + 217, 320), (x0 + 72, 335), (x0 + 72, 300), (x0 + 227, 200)], outline=(70, 170, 130), width=4)
    for k, x in enumerate((96, 126, 160, 190, 322, 352, 386, 416)):
        g.line((x0 + x, 270, x0 + x, 350), fill=amber if k in (3, 4) else green, width=9)
    for k, (label, value, colour) in enumerate((("AIM-9X", "4", green), ("AIM-120", "4", amber), ("GUN", "900", green))):
        g.text((x0 + 60, 408 + 32 * k), label, colour, font(28))
        g.text((x0 + 450, 408 + 32 * k), value, colour, font(28), anchor="ra")
    return to_image("displays", np.asarray(im, float)[::-1] / 255, True)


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
        # Row = v (forward is up), column = u. Two soft-edged paint tones, or
        # a hard-edged splinter scheme of polygons.
        if splinter:
            m = size // 2
            sites = rng.random((150, 2)) * m
            tint = rng.integers(0, len(colours), 150)
            axis = np.arange(m, dtype=np.float32)
            best, owner = np.full((m, m), np.inf, np.float32), np.zeros((m, m), np.int16)
            for i, (y, x) in enumerate(sites):
                d = np.abs(axis - y)[:, None] * 0.75 + np.abs(axis - x)[None] + 0.35 * np.abs((axis - y)[:, None] + (axis - x)[None])
                near = d < best
                best[near], owner[near] = d[near], i
            pick = np.kron(tint[owner], np.ones((2, 2), int))
            self.albedo = np.array(colours)[pick]
        else:
            noise = 0.7 * value_noise(size, 5, rng) + 0.3 * value_noise(size, 11, rng)
            t = np.clip((noise - 0.5) * 9 + 0.5, 0, 1)[..., None]
            self.albedo = np.array(colours[0]) * (1 - t) + np.array(colours[1]) * t
        self.rough = np.full((size, size), 0.56)
        self.metal = np.full((size, size), 0.10)
        self.height = np.zeros((size, size))
        self.grid_v = (np.arange(size) + 0.5) / self.k  # metres from the tail edge
        self.grid_u = self.grid_v

    def uv(self, x, s, side=False):
        """Atlas metres (u, v) of a point; x is height for the side strip."""
        return (14.0 + x + 1.6 if side else x + 7.0), (CG - s) + 10.0

    def stroke(self, a, c, width, depth=1.0, shade=0.52, side=False):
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
        self.albedo[rows, cols] *= (1 - m * (1 - shade * 0.62))[..., None]
        self.rough[rows, cols] = np.maximum(self.rough[rows, cols], m * 0.82)
        self.height[rows, cols] = np.minimum(self.height[rows, cols], -m * depth * min(width / 0.0045, 1.6) * 1.6)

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

    def rivets(self, a, c, spacing=0.042, side=False):
        """Row of flush fasteners, about one pixel each."""
        n = max(int(math.dist(a, c) / spacing), 2)
        t = (np.arange(1, n) / n)[:, None]
        points = np.array(a) + (np.array(c) - np.array(a)) * t
        for sign in ((1,) if side else (1, -1)):
            u, v = self.uv(sign * points[:, 0], points[:, 1], side)
            i, j = (v * self.k).astype(int), (u * self.k).astype(int)
            keep = (i >= 0) & (j >= 0) & (i < self.size) & (j < self.size)
            i, j = i[keep], j[keep]
            self.albedo[i, j] *= 0.66
            self.height[i, j] = np.minimum(self.height[i, j], -0.55)

    def star(self, x, s, r, colour, both=True, side=False):
        pts = [
            (x + r * (1 if k % 2 == 0 else 0.4) * math.sin(math.pi * k / 5), s - r * (1 if k % 2 == 0 else 0.4) * math.cos(math.pi * k / 5))
            for k in range(10)
        ]
        self.fill(pts, colour, 0.8, both, side)

    def soot(self, s0, s1, half_width):
        """Heat staining that deepens towards the nozzles."""
        v = CG - self.grid_v + 10.0
        u = np.abs(self.grid_u - 7.0)
        rng = np.random.default_rng(int(s0 * 100))
        m = np.clip((v - s0) / (s1 - s0), 0, 1)[:, None] ** 1.6 * np.clip((half_width - u) * 1.6, 0, 1)[None]
        m = m * (0.55 + 0.4 * value_noise(self.size, 60, rng)) * 0.75
        self.albedo = self.albedo * (1 - m[..., None]) + np.array((0.15, 0.135, 0.125)) * m[..., None]
        self.rough = np.clip(self.rough + 0.15 * m, 0, 0.9)

    def door(self, x, s, w, d, side=False):
        """Service door with its own fasteners."""
        self.path([(x, s), (x + w, s), (x + w, s + d), (x, s + d)], 0.0035, closed=True, side=side)
        for a, c in (((x, s + 0.02), (x + w, s + 0.02)), ((x, s + d - 0.02), (x + w, s + d - 0.02))):
            self.rivets(a, c, 0.035, side)

    def ring(self, x, s, r, colour):
        for a in np.linspace(0, TAU, 14)[:-1]:
            p, q = ((x + r * math.sin(t), s + r * math.cos(t)) for t in (a, a + TAU / 13))
            self.path([p, q], 0.006, depth=0, shade=0.6)

    def panels(self):
        """Labels the areas enclosed by seams, at a quarter of the resolution."""
        n = self.size // 4
        seam = (self.height < -0.45).reshape(n, 4, n, 4).any(axis=(1, 3))
        parent = []

        def find(i):
            while parent[i] != i:
                parent[i] = parent[parent[i]]
                i = parent[i]
            return i

        label = np.zeros((n, n), int)
        above = []
        for row in range(n):
            open_ = np.concatenate([[0], (~seam[row]).astype(np.int8), [0]])
            step = np.diff(open_)
            runs = []
            for a, c in zip(np.flatnonzero(step == 1), np.flatnonzero(step == -1)):
                me = len(parent)
                parent.append(me)
                for a0, c0, other in above:
                    if a0 < c and a < c0:
                        parent[find(other)] = find(me)
                label[row, a:c] = me
                runs.append((a, c, me))
            above = runs
        roots = np.array([find(i) for i in range(len(parent))])
        return np.where(seam, -1, roots[label])

    def weather(self, seed):
        """Tone per panel, grime along seams, fluid streaks and worn edges."""
        rng = np.random.default_rng(seed)
        n = self.size
        label = self.panels()
        tone = np.clip(rng.normal(0, 0.048, label.max() + 2), -0.11, 0.11)
        fresh = rng.random(len(tone))
        tone[fresh < 0.05] += 0.075
        tone[fresh > 0.95] -= 0.085
        gloss = np.clip(rng.normal(0, 0.085, len(tone)), -0.19, 0.19)
        sheen = rng.random(len(tone)) * 0.16
        tone[-1] = gloss[-1] = 0
        grow = lambda table: np.kron(table[label], np.ones((4, 4)))
        self.albedo *= (1 + grow(tone))[..., None]
        self.rough += grow(gloss)
        self.metal += grow(sheen)
        # Dirt gathers in a narrow band beside the seams, unevenly.
        dirt = np.clip(-self.height, 0, 1)
        for axis in (0, 1):
            for width in (7, 11):
                total = np.cumsum(dirt, axis=axis)
                dirt = (np.roll(total, -width, axis) - np.roll(total, width, axis)) / (2 * width)
        patchy = np.clip(value_noise(n, 23, rng) * 1.7 - 0.35, 0, 1)
        dirt = np.clip(dirt * 1.5, 0, 0.6) * (0.15 + 0.5 * patchy)
        self.albedo *= (1 - dirt)[..., None] * (1 - dirt[..., None] * np.array((0.0, 0.04, 0.10)))
        self.rough += dirt * 0.35
        # Fluid and dust streaks trail aft from a few seams only.
        rows, cols = np.nonzero(self.height[::8, ::8] < -0.5)
        for i in rng.choice(len(rows), min(900, len(rows)), replace=False):
            v, u = rows[i] * 8, cols[i] * 8
            length, width = int(rng.uniform(0.12, 0.75) * self.k), rng.uniform(0.7, 2.6)
            v0, u0, u1 = max(v - length, 0), max(u - 8, 0), min(u + 9, n)
            fade = np.linspace(0, 1, v - v0)[:, None] ** 1.5 if v > v0 else None
            if fade is None:
                continue
            m = fade * np.exp(-(((np.arange(u0, u1) - u) / width) ** 2))[None] * rng.uniform(0.05, 0.20)
            self.albedo[v0:v, u0:u1] *= (1 - m)[..., None]
            self.rough[v0:v, u0:u1] += m * 0.4
        # Bare metal shows only on small chips along seams.
        chips = (value_noise(n, 700, rng) * value_noise(n, 60, rng) > 0.70) & (self.height < -0.3)
        self.albedo[chips], self.metal[chips], self.rough[chips] = (0.56, 0.57, 0.58), 0.85, 0.35
        # Broad fading and fine paint texture stay barely visible.
        self.albedo *= (0.985 + 0.03 * value_noise(n, 9, rng))[..., None]
        self.rough = np.clip(self.rough + 0.035 * (value_noise(n, 330, rng) - 0.5), 0.3, 0.85)

    def text(self, string, x, s, height, colour, side=False, both=False, amount=0.85):
        """Stencil lettering, drawn with the font that Blender ships."""
        glyph = stencil(string, max(int(height * self.k), 8))
        for sign in ((1, -1) if both else (1,)):
            u, v = self.uv(sign * x, s, side)
            row, col = int(v * self.k) - glyph.shape[0] // 2, int(u * self.k) - glyph.shape[1] // 2
            if row < 0 or col < 0 or row + glyph.shape[0] > self.size or col + glyph.shape[1] > self.size:
                continue
            area = (slice(row, row + glyph.shape[0]), slice(col, col + glyph.shape[1]))
            m = glyph[..., None] * amount
            self.albedo[area] = self.albedo[area] * (1 - m) + np.array(colour) * m

    def images(self, name):
        gy, gx = np.gradient(self.height)
        strength = 1.7
        nrm = np.dstack([-gx * strength, -gy * strength, np.ones_like(gx)])
        nrm /= np.linalg.norm(nrm, axis=2, keepdims=True)
        orm = np.dstack([np.ones_like(self.rough), self.rough, self.metal])
        half = lambda a: (a[::2, ::2] + a[1::2, ::2] + a[::2, 1::2] + a[1::2, 1::2]) / 4
        return (
            to_image(f"{name}_albedo", self.albedo, True),
            to_image(f"{name}_orm", half(orm), False),
            to_image(f"{name}_normal", nrm * 0.5 + 0.5, False),
        )


def stencil(string, height):
    """Rasterises text into a coverage array whose first row is the bottom."""
    from PIL import Image, ImageDraw, ImageFont

    font = None
    for path in ("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", "/usr/share/blender/datafiles/fonts/DejaVuSans.ttf"):
        if os.path.exists(path):
            font = ImageFont.truetype(path, int(height * 1.35))
            break
    font = font or ImageFont.load_default(int(height * 1.35))
    box = font.getbbox(string)
    im = Image.new("L", (box[2] - box[0] + 2, box[3] - box[1] + 2))
    ImageDraw.Draw(im).text((1 - box[0], 1 - box[1]), string, 255, font=font)
    return np.asarray(im, float)[::-1] / 255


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


def material(name, colour, metallic, roughness, alpha=1.0, emission=None, images=None, coat=0.0, glow=None):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    m.use_backface_culling = alpha == 1.0 and name not in ("metal", "hot", "dark", "petal", "black", "tub", "bay", "visor", "combiner")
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
    if glow:
        page = nodes.new("ShaderNodeTexImage")
        page.image = glow
        links.new(page.outputs["Color"], p.inputs["Emission Color"])
        p.inputs["Emission Strength"].default_value = 1.6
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
        "petal": material("petal", (0.40, 0.385, 0.37), 1.0, 0.30, images=petal_images()),
        "chrome": material("chrome", (0.62, 0.63, 0.64), 1.0, 0.12),
        "strut": material("strut", (0.72, 0.73, 0.73), 0.0, 0.38),
        "tyre": material("tyre", (0.016, 0.016, 0.017), 0.0, 0.86),
        "formation": material("formation", (0.55, 0.62, 0.35), 0.0, 0.5, emission=(0.10, 0.14, 0.05)),
        "nav_red": material("nav_red", (0.6, 0.02, 0.02), 0.0, 0.1, emission=(1.0, 0.03, 0.02)),
        "nav_green": material("nav_green", (0.02, 0.5, 0.1), 0.0, 0.1, emission=(0.02, 1.0, 0.2)),
        "decal": material("decal", (0.13, 0.145, 0.165), 0.0, 0.7),
        "hub": material("hub", (0.55, 0.56, 0.56), 0.35, 0.42),
        "lamp": material("lamp", (0.9, 0.92, 0.95), 0.0, 0.1, emission=(1.0, 0.95, 0.85)),
        "hot": material("hot", (0.05, 0.035, 0.03), 0.6, 0.6),
        "cloth": material("tile_cloth", (0.09, 0.105, 0.06), 0.0, 0.92, images=tiled_images("cloth", 256, (0.33, 0.36, 0.26), 0.05, 0.5, 9)),
        "helmet": material("helmet", (0.30, 0.315, 0.325), 0.0, 0.42),
        "visor": material("visor", (0.004, 0.005, 0.007), 0.35, 0.03),
        "glove": material("glove", (0.055, 0.062, 0.040), 0.0, 0.78),
        "boot": material("boot", (0.014, 0.013, 0.012), 0.0, 0.5),
        "vest": material("vest", (0.075, 0.080, 0.050), 0.0, 0.85),
        "vest_dark": material("vest_dark", (0.030, 0.033, 0.034), 0.1, 0.55),
        "webbing": material("webbing", (0.20, 0.175, 0.11), 0.0, 0.8),
        "steel": material("steel", (0.50, 0.50, 0.49), 0.95, 0.28),
        "skin_tone": material("skin_tone", (0.42, 0.23, 0.15), 0.0, 0.55),
        "patch_edge": material("patch_edge", (0.60, 0.50, 0.16), 0.0, 0.8),
        "patch_a": material("patch_a", (0.03, 0.08, 0.28), 0.0, 0.8),
        "patch_b": material("patch_b", (0.35, 0.03, 0.03), 0.0, 0.8),
        "yellow": material("yellow", (0.70, 0.44, 0.02), 0.0, 0.5),
        "black": material("black", (0.010, 0.010, 0.011), 0.0, 0.85),
        "bay": material("bay", (0.66, 0.67, 0.65), 0.0, 0.5),
        "tub": material("tub", (0.045, 0.050, 0.054), 0.0, 0.7),
        "combiner": material("combiner_glass", (0.10, 0.22, 0.16), 0.2, 0.03, alpha=0.12),
        "display": material("display", (0.0, 0.0, 0.0), 0.0, 0.2, glow=tactical_pages()),
        "launcher": material("launcher", (0.36, 0.375, 0.385), 0.35, 0.45),
        "radome": material("radome", (0.095, 0.100, 0.107), 0.0, 0.58),
        "rubber": material("frame", (0.05, 0.055, 0.06), 0.3, 0.5),
    }


# --------------------------------------------------------------------------
# Aircraft
# --------------------------------------------------------------------------


# Lifting surfaces as (x, z, s_lead, s_trail, thickness) stations; the skin
# painter follows the same numbers, so ribs and spars line up with the shape.
WING = [
    (0.95, 0.10, 5.2, 15.0, 0.020),
    (1.75, 0.10, 7.35, 15.1, 0.040),
    (4.2, 0.03, 9.58, 14.4, 0.042),
    (6.6, -0.06, 11.76, 13.72, 0.038),
    (6.82, -0.07, 12.25, 13.62, 0.018),
]
TAIL = [
    (1.62, 0.25, 12.4, 16.9, 0.045),
    (2.75, 2.5, 14.55, 17.05, 0.04),
    (3.02, 3.05, 15.1, 17.1, 0.03),
]
STAB = [
    (1.80, 0.02, 15.4, 18.8, 0.035),
    (2.2, 0.02, 15.8, 19.2, 0.035),
    (4.55, 0.0, 18.05, 19.35, 0.03),
]
BANDIT_WING = [
    (0.55, 0.30, 4.9, 15.6, 0.014),
    (1.25, 0.26, 7.7, 15.7, 0.025),
    (1.9, 0.20, 9.1, 15.75, 0.042),
    (6.85, 0.02, 13.2, 15.6, 0.036),
    (7.05, 0.01, 13.6, 15.55, 0.018),
]
BANDIT_TAIL = [
    (1.92, 0.15, 13.9, 18.3, 0.045),
    (2.25, 2.7, 16.4, 18.75, 0.04),
    (2.3, 3.2, 17.2, 18.85, 0.025),
]
BANDIT_STAB = [
    (1.75, -0.12, 16.0, 19.2, 0.04),
    (4.85, -0.16, 18.8, 20.4, 0.032),
]


def petal_images(size=512):
    """Titanium nozzle petals: overlapping feather seams, machining marks and
    blue-violet-straw heat tint bands from the afterburner."""
    rng = np.random.default_rng(91)
    v, u = np.meshgrid(np.linspace(0, 1, size), np.linspace(0, 1, size), indexing="ij")
    feather = np.abs(((u * 24.0) % 1.0) - 0.5) * 2.0
    seam = np.clip((0.10 - feather) / 0.10, 0, 1) * 0.0 + np.clip(1 - feather / 0.08, 0, 1)
    brushed = value_noise(size, 200, rng) * 0.5 + value_noise(size, 40, rng) * 0.5
    heat = np.clip((v - 0.35) / 0.65, 0, 1)
    band = 0.5 + 0.5 * np.sin(v * 9.0 + brushed * 2.0)
    base = np.array((0.50, 0.485, 0.47))[None, None] * (0.92 + 0.16 * brushed)[..., None]
    tint = np.stack([0.55 + 0.35 * band, 0.50 + 0.10 * np.sin(v * 9.0 + 2.0), 0.75 - 0.25 * band], -1)
    albedo = base * (1 - 0.55 * heat[..., None]) + base * tint * 0.55 * heat[..., None]
    albedo *= (1 - 0.45 * seam)[..., None]
    rough = np.clip(0.30 + 0.10 * brushed + 0.12 * heat + 0.15 * seam, 0.15, 0.8)
    metal = np.full_like(rough, 0.97)
    height = -seam * 0.8 + (brushed - 0.5) * 0.08
    gy, gx = np.gradient(height)
    nrm = np.dstack([-gx * 3.0, -gy * 3.0, np.ones_like(gx)])
    nrm /= np.linalg.norm(nrm, axis=2, keepdims=True)
    return (to_image("petal_albedo", albedo, True), to_image("petal_orm", np.dstack([np.ones_like(rough), rough, metal]), False),
            to_image("petal_normal", nrm * 0.5 + 0.5, False))


def brickwork(k, s0, s1, lines, seed, side, spread):
    """Frames across the body with stringer seams staggered between them."""
    rng = np.random.default_rng(seed)
    s, bay = s0, 0
    while s < s1:
        length = rng.uniform(0.75, 1.35)
        k.path([(lines[0], s), (lines[-1] + spread, s)], 0.0045, side=side)
        k.rivets((lines[0], s + 0.035), (lines[-1] + spread, s + 0.035), side=side)
        for j, x in enumerate(lines):
            if j in (0, len(lines) - 1) or rng.random() < 0.72:
                k.path([(x, s), (x, min(s + length, s1))], 0.0038, side=side)
                k.rivets((x + 0.03, s), (x + 0.03, min(s + length, s1)), side=side)
        # Small service doors inside some bays.
        for x0, x1 in zip(lines[:-1], lines[1:]):
            if rng.random() < 0.34 and length > 0.8:
                w, d = (x1 - x0) * rng.uniform(0.35, 0.6), rng.uniform(0.16, 0.34)
                x, y = x0 + (x1 - x0 - w) * rng.uniform(0.3, 0.7), s + rng.uniform(0.15, length - d - 0.15)
                k.door(x, y, w, d, side)
        s += length
        bay += 1


def fuselage_panels(k, s0, s1, lines, seed):
    brickwork(k, s0, s1, lines, seed, False, 0.0)


def side_panels(k, s0, s1, lines, seed):
    brickwork(k, s0, s1, lines, seed, True, 0.25)


def grid_panels(k, table, chords, pitch, seed, side):
    rng = np.random.default_rng(seed)
    column = 1 if side else 0
    lo, hi = table[0][column], table[-1][column]
    if not side:
        lo = max(lo, 1.84)
    at = lambda c, y: (y, float(np.interp(y, [q[column] for q in table], [q[2] + c * (q[3] - q[2]) for q in table])))
    ys = np.linspace(lo, hi, 14)
    for c in chords:
        # Hinge lines are wider than ordinary seams.
        wide = 0.0085 if c == chords[-1] else 0.0045
        k.path([at(c, y) for y in ys], wide, side=side)
        if c != chords[-1]:
            pts = [at(c + 0.012, y) for y in ys]
            for p, q in zip(pts[:-1], pts[1:]):
                k.rivets(p, q, side=side)
    for c0, c1 in zip((0.0, *chords), (*chords, 1.0)):
        y = lo + pitch * rng.uniform(0.4, 1.0)
        while y < hi - 0.12:
            k.path([at(c0, y), at(c1, y)], 0.004, side=side)
            p, q = at(c0, y), at(c1, y)
            k.rivets((p[0] + 0.03, p[1]), (q[0] + 0.03, q[1]), side=side)
            if rng.random() < 0.3 and c1 - c0 > 0.15:
                m = at((c0 + c1) / 2, y + 0.12)
                k.door(m[0], m[1] - 0.12, 0.16, 0.22, side)
            y += pitch * rng.uniform(0.75, 1.35)


def wing_panels(k, table, chords, pitch, seed):
    grid_panels(k, table, chords, pitch, seed, False)


def tail_panels(k, table, chords, pitch, seed):
    grid_panels(k, table, chords, pitch, seed, True)


def paint_player():
    k = Skin(SKIN_SIZE, 7, [(0.475, 0.495, 0.515), (0.395, 0.415, 0.44)], False)
    # Edge treatment on leading and trailing edges, and the antenna panels.
    edge = (0.43, 0.445, 0.455)
    k.fill([(1.75, 7.30), (6.9, 11.95), (6.9, 12.16), (1.75, 7.62)], edge, 0.9, rough=0.62)
    k.fill([(1.9, 15.2), (1.9, 14.88), (6.9, 13.38), (6.9, 13.7)], edge, 0.9, rough=0.62)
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
    ], (2.4, mats["radome"]), count=P_COUNT, n=P_RING)
    radome_details(b, 2.4, 0.66, 0.44, 0.40, -0.13, -0.03, mats)
    for side in (1, -1):
        intake(b, f"intake{side}", side,
               (6.1, [(1.0, 0.36), (1.92, 0.18), (1.72, -0.80), (1.02, -0.74)]),
               (12.0, [(0.9, 0.36), (1.90, 0.2), (1.78, -0.74), (0.9, -0.74)]),
               skin, mats["dark"], 0.75, (10.08, 11.22))
        b.lathe(f"nacelle{side}", [(12.8, 0.55), (14.5, 0.78), (16.4, 0.8), (17.5, 0.74)], (side * 0.95, 0.06), skin, 36)
        with b.group(f"nozzle_{'R' if side > 0 else 'L'}", pt(side * 0.95, 17.5, 0.06), (1, 0, 0)):
            nozzle(b, f"nozzle{side}", side * 0.95, 0.06, 18.05, 0.66, mats["petal"], mats["hot"])
    flapped(b, "wing", WING, 2.05, 6.2, 0.80, skin, "flap", spans=P_SPANS, n=P_FOIL)
    flapped(b, "tail", TAIL, 1.78, 2.88, 0.70, skin, "rudder", spans=P_SPANS, n=P_FOIL)
    for side, tag in ((1, "R"), (-1, "L")):
        with b.group(f"stab_{tag}", pt(side * 1.8, 17.35, 0.02), (1, 0, 0)):
            b.surface("stab", [(side * x, *rest) for x, *rest in STAB], skin, n=P_FOIL, spans=P_SPANS)
            b.rod("spindle", pt(side * 1.62, 17.35, 0.02), pt(side * 1.95, 17.35, 0.02), 0.10, mats["metal"], 20)
    mats["skin"] = skin
    landing_gear(b, mats, patches[1:4], patches[4:6])
    canopy(b, [
        (2.75, 0.04, 0.02, 0.40), (3.4, 0.36, 0.36, 0.44), (4.3, 0.52, 0.72, 0.46),
        (5.2, 0.54, 0.80, 0.47), (6.2, 0.44, 0.58, 0.55), (7.2, 0.08, 0.12, 0.72),
    ], glass, mats["rubber"], steps=P_CANOPY[0], n=P_CANOPY[1])
    crew(b, 4.75, 0.56, mats, patches[0], P_VOXEL)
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
            brand.banner(b, inks, brand.onto(fins, middle, (0, way, 0), up, 0.5), 0.47, step=0.07 * P_LOGO)
    body = brand.surface_of([p for p in b.parts if p.name.startswith("body")])
    for side in (1, -1):
        brand.title(b, inks, brand.onto(body, pt(side * 0.6, 4.72, -0.26), (0, side, 0), (0, 0, 1), 2.0), 0.32, lift=0.007, step=0.06 * P_LOGO)
    wings = brand.surface_of([p for p in b.parts if p.name.startswith("wing")])
    for side in (1, -1):
        brand.title(b, inks, brand.onto(wings, pt(side * 3.95, 11.15, 0.1), (1, 0, 0), (0, 1, 0), 2.0), 0.62, lift=0.009, step=0.1 * P_LOGO)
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
    ], skin, [(4.55, 6.75, 62, 118)], (1.9, mats["radome"]), count=B_COUNT, n=B_RING)
    radome_details(b, 1.9, 0.53, 0.50, 0.47, -0.38, -0.17, mats)
    for side in (1, -1):
        intake(b, f"intake{side}", side,
               (8.0, [(0.72, 0.02), (1.72, 0.02), (1.68, -0.98), (0.76, -0.98)]),
               (13.6, [(0.55, 0.45), (1.85, 0.45), (1.75, -0.66), (0.65, -0.66)]),
               skin, mats["dark"], 0.9)
        b.lathe(f"nacelle{side}", [(11.6, 0.4), (13.2, 0.68), (15.5, 0.76), (18.3, 0.70)], (side * 1.2, -0.1), skin, 36)
        nozzle(b, f"nozzle{side}", side * 1.2, -0.1, 18.9, 0.62, mats["petal"], mats["hot"])
    b.mirrored(b.surface, "wing", BANDIT_WING, skin, n=B_FOIL, spans=B_SPANS)
    b.mirrored(b.surface, "tail", BANDIT_TAIL, skin, n=B_FOIL, spans=B_SPANS)
    b.mirrored(b.surface, "stab", BANDIT_STAB, skin, n=B_FOIL, spans=B_SPANS)
    canopy(b, [
        (3.5, 0.05, 0.02, 0.52), (4.2, 0.36, 0.36, 0.60), (5.0, 0.47, 0.60, 0.68),
        (5.8, 0.47, 0.62, 0.76), (6.8, 0.38, 0.42, 0.86), (7.8, 0.08, 0.1, 1.05),
    ], glass, mats["rubber"], steps=B_CANOPY[0], n=B_CANOPY[1])
    crew(b, 5.45, 0.74, mats, patches[0], B_VOXEL)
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
    if b.name in LEAN_LOD0:
        lean_lod0(b, LEAN_LOD0[b.name])
        bpy.context.view_layer.update()
    count = lambda obs: sum(len(p.vertices) - 2 for ob in obs for p in ob.data.polygons)
    triangles = [count(b.parts)]
    for level, (ratio, small) in enumerate(lods, 1):
        copies = [c for c in (reduced(b, ob, level, ratio, small) for ob in b.parts) if c]
        triangles.append(count(copies))
    size = write(b, OUT)
    print(f"MODEL {b.name}: {triangles} triangles per level, {size} bytes")


# Share of triangles kept in LOD0 of the two fighters, and the parts that keep
# every triangle: nozzles (exact exit), pylons and rail launchers (exact weapon
# stations) and the logo lettering.
LEAN_LOD0 = {"player_jet": 0.17, "bandit_jet": 0.16}
LEAN_KEEP = ("nozzle", "launcher", "logo_", "petal", "hot")


def lean_lod0(b, ratio):
    """Collapses LOD0 of a fighter for phones, leaving the attachment parts whole."""
    for ob in b.parts:
        if any(tag in ob.name for tag in LEAN_KEEP) or len(ob.data.polygons) < 48:
            continue
        ob.modifiers.new("decimate", "DECIMATE").ratio = ratio
        bpy.context.view_layer.update()
        lean = bpy.data.meshes.new_from_object(ob.evaluated_get(bpy.context.evaluated_depsgraph_get()))
        ob.modifiers.clear()
        lean.validate(clean_customdata=False)
        ob.data = lean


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
    **fleet.models(sys.modules[__name__]),
    **fleet_wave2.models(sys.modules[__name__]),
    **fleet_wave3.models(sys.modules[__name__]),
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
