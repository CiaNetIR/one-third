"""Procedural trees: leaf textures, branching geometry and baked impostors."""

import math
import os

import bpy
import numpy as np
from mathutils import Matrix, Vector

TAU = math.tau
SPECIES = ("pine", "oak", "shrub")
VIEWS = 8  # impostor angles
CELL = 256  # impostor cell size in pixels


def sprig(kind, size=512):
    """Alpha-masked texture of one twig, returned as an RGBA array."""
    from PIL import Image, ImageDraw

    rng = np.random.default_rng({"pine": 1, "oak": 2, "shrub": 3}[kind])
    im = Image.new("RGBA", (size * 2, size * 2), (0, 0, 0, 0))
    g = ImageDraw.Draw(im)
    k = size * 2
    if kind == "pine":
        stems = [((0.5, 1.0), (0.5, 0.06))] + [((0.5, 0.92 - 0.075 * i), (0.5 + s * (0.40 - 0.030 * i), 0.70 - 0.075 * i)) for i in range(9) for s in (-1, 1)]
        for a, c in stems:
            g.line((a[0] * k, a[1] * k, c[0] * k, c[1] * k), fill=(82, 62, 42, 255), width=9)
            for t in np.linspace(0.05, 1, 42):
                x, y = a[0] + (c[0] - a[0]) * t, a[1] + (c[1] - a[1]) * t
                for side in (-1, 1):
                    heading = math.atan2(c[1] - a[1], c[0] - a[0]) + side * rng.uniform(0.5, 0.95)
                    r = rng.uniform(0.045, 0.075)
                    tone = rng.uniform(0.75, 1.2)
                    g.line((x * k, y * k, (x + r * math.cos(heading)) * k, (y + r * math.sin(heading)) * k),
                           fill=(int(58 * tone), int(88 * tone), int(44 * tone), 255), width=6)
    else:
        count, scale = (150, 0.055) if kind == "oak" else (190, 0.042)
        for _ in range(14):
            a = rng.uniform(-1.2, 1.2) - math.pi / 2
            g.line((k / 2, k, k * (0.5 + 0.42 * math.cos(a)), k * (0.75 + 0.6 * math.sin(a))), fill=(78, 64, 46, 255), width=8)
        for _ in range(count):
            r, a = 0.44 * math.sqrt(rng.random()), rng.uniform(0, TAU)
            x, y, turn = 0.5 + r * math.cos(a), 0.5 + r * math.sin(a), rng.uniform(0, TAU)
            tone = rng.uniform(0.62, 1.25)
            leaf = []
            for t in np.linspace(0, TAU, 13)[:-1]:
                u, v = scale * math.cos(t), scale * 0.52 * math.sin(t) * (1.15 - 0.3 * math.cos(t))
                leaf.append(((x + u * math.cos(turn) - v * math.sin(turn)) * k, (y + u * math.sin(turn) + v * math.cos(turn)) * k))
            colour = (int(86 * tone), int(108 * tone), int(48 * tone), 255) if kind == "oak" else (int(98 * tone), int(108 * tone), int(62 * tone), 255)
            g.polygon(leaf, fill=colour)
            g.line((*leaf[0], *leaf[6]), fill=(int(110 * tone), int(128 * tone), int(70 * tone), 255), width=3)
    im = im.resize((size, size), Image.LANCZOS)
    data = np.asarray(im, float) / 255
    # Bleed colour under the transparent pixels, so mip levels stay green.
    solid = data[..., 3] > 0.5
    data[~solid, :3] = data[solid, :3].mean(0)
    return data[::-1]


def rgba_image(name, data, srgb=True):
    h, w, _ = data.shape
    im = bpy.data.images.new(name, w, h, alpha=True)
    if not srgb:
        im.colorspace_settings.name = "Non-Color"
    im.pixels.foreach_set(np.clip(data, 0, 1).astype(np.float32).ravel())
    im.pack()
    return im


def leaf_material(name, image, normal=None):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    m.use_backface_culling = False
    nodes, links = m.node_tree.nodes, m.node_tree.links
    p = nodes["Principled BSDF"]
    p.inputs["Roughness"].default_value = 0.75
    t = nodes.new("ShaderNodeTexImage")
    t.image = image
    links.new(t.outputs["Color"], p.inputs["Base Color"])
    clip = nodes.new("ShaderNodeMath")
    clip.operation = "GREATER_THAN"
    clip.inputs[1].default_value = 0.45
    links.new(t.outputs["Alpha"], clip.inputs[0])
    links.new(clip.outputs[0], p.inputs["Alpha"])
    if normal:
        n = nodes.new("ShaderNodeTexImage")
        n.image = normal
        nm = nodes.new("ShaderNodeNormalMap")
        links.new(n.outputs["Color"], nm.inputs["Color"])
        links.new(nm.outputs["Normal"], p.inputs["Normal"])
    return m


class Foliage:
    """Collects leaf cards with normals that point out of the crown."""

    def __init__(self, centre, radii):
        self.centre, self.radii = np.array(centre, float), np.array(radii, float)
        self.verts, self.faces, self.uvs, self.normals, self.shade = [], [], [], [], []

    def card(self, base, along, across, length, width):
        base, along, across = (np.array(q, float) for q in (base, along, across))
        along, across = along / np.linalg.norm(along), across / np.linalg.norm(across)
        k = len(self.verts)
        for u, v in ((-0.5, 0), (0.5, 0), (0.5, 1), (-0.5, 1)):
            p = base + across * u * width + along * v * length
            q = (p - self.centre) / self.radii
            n = q + np.array((0, 0, 0.35))
            self.verts.append(p)
            self.normals.append(n / max(np.linalg.norm(n), 1e-6))
            self.uvs.append((u + 0.5, v))
            # Leaves deep inside the crown and near its base get less sky.
            self.shade.append(float(np.clip(0.30 + 0.62 * np.linalg.norm(q) + 0.16 * q[2], 0.25, 1)))
        self.faces.append((k, k + 1, k + 2, k + 3))

    def build(self, b, name, material):
        me = bpy.data.meshes.new(name)
        me.from_pydata([tuple(p) for p in self.verts], [], self.faces)
        me.materials.append(material)
        layer = me.uv_layers.new(name="UVMap").data
        for loop in me.loops:
            layer[loop.index].uv = self.uvs[loop.vertex_index]
        for poly in me.polygons:
            poly.use_smooth = True
        me.normals_split_custom_set_from_vertices([tuple(n) for n in self.normals])
        colour = me.color_attributes.new("Color", "FLOAT_COLOR", "POINT")
        colour.data.foreach_set("color", np.repeat(np.array(self.shade)[:, None], 4, 1).astype(np.float32).ravel())
        ob = bpy.data.objects.new(name, me)
        bpy.context.scene.collection.objects.link(ob)
        ob.parent = b.root
        b.parts.append(ob)
        return ob


def limb(b, points, radii, material, n):
    rings = []
    for i, p in enumerate(points):
        d = np.array(points[min(i + 1, len(points) - 1)]) - np.array(points[max(i - 1, 0)])
        d = d / np.linalg.norm(d)
        side = np.cross(d, (0, 1, 0) if abs(d[1]) < 0.9 else (1, 0, 0))
        side /= np.linalg.norm(side)
        up = np.cross(side, d)
        rings.append([tuple(np.array(p) + radii[i] * (side * math.cos(TAU * k / n) + up * math.sin(TAU * k / n))) for k in range(n)])
    return b.loft("wood", rings, material, angle=70)


def grow(b, kind, detail, bark, leaves):
    """One tree at a level of detail: 0 is full, 1 has fewer, larger cards."""
    rng = np.random.default_rng({"pine": 31, "oak": 37, "shrub": 41}[kind])
    sides = 10 if detail == 0 else 5
    if kind == "pine":
        height = 13.0
        crown = Foliage((0, 0, 6.0), (3.0, 3.0, 7.0))
        bend = [(0.25 * math.sin(z * 0.3), 0.18 * math.sin(z * 0.23 + 1), z) for z in np.linspace(-0.4, height, 9)]
        limb(b, bend, [0.24 * (1 - 0.93 * i / 8) for i in range(9)], bark, sides)
        whorls = 24 if detail == 0 else 11
        for w in range(whorls):
            t = (w + 0.5) / whorls
            z = 1.9 + (height - 2.1) * t
            reach = 2.9 * (1 - t) ** 0.8 + 0.25
            count = (7 if detail == 0 else 4) if t < 0.85 else 4
            for k in range(count):
                a = TAU * (k + rng.uniform(-0.3, 0.3)) / count + w * 2.4
                droop = -0.30 + 0.75 * t
                out = np.array((math.cos(a), math.sin(a), droop))
                root = np.array((0.25 * math.sin(z * 0.3), 0.18 * math.sin(z * 0.23 + 1), z))
                r = reach * rng.uniform(0.8, 1.15)
                across = np.array((-math.sin(a), math.cos(a), rng.uniform(-0.25, 0.25)))
                if detail == 0:
                    limb(b, [root, root + out * r * 0.8], [0.035, 0.008], bark, 4)
                    for f in (0.12, 0.42):
                        crown.card(root + out * r * f, out, across, r * (1 - f) * 0.98, r * 0.62)
                    crown.card(root + out * r * 0.15, out, across + (0, 0, 1.3), r * 0.85, r * 0.40)
                    for side in (-1, 1):
                        crown.card(root + out * r * 0.35, out + across * side * 0.8, across + out * -0.6 * side, r * 0.55, r * 0.45)
                else:
                    crown.card(root + out * 0.1, out, across, r, r * 1.05)
                    crown.card(root + out * 0.1, out, across + (0, 0, 1.6), r * 0.95, r * 0.6)
        return crown.build(b, "needles", leaves)
    big = kind == "oak"
    centre, radii = ((0, 0, 6.2), (4.2, 4.2, 3.2)) if big else ((0, 0, 0.75), (1.15, 1.15, 0.85))
    crown = Foliage(centre, radii)
    if big:
        limb(b, [(0, 0, -0.4), (0.1, 0.05, 1.3), (0.05, 0.12, 3.0), (0, 0, 4.6)], [0.42, 0.30, 0.25, 0.18], bark, sides)
    count = {(True, 0): 420, (True, 1): 72, (False, 0): 120, (False, 1): 26}[(big, detail)]
    size = {(True, 0): 1.45, (True, 1): 3.1, (False, 0): 0.70, (False, 1): 1.25}[(big, detail)]
    for k in range(count):
        z = 1 - 2 * (k + 0.5) / count
        a = 2.399963 * k
        r = rng.uniform(0.55, 1.0) ** 0.5
        lump = 0.86 + 0.16 * math.sin(3 * a + 5 * z) + 0.1 * math.sin(7 * z + a)
        q = np.array((math.sqrt(1 - z * z) * math.cos(a), math.sqrt(1 - z * z) * math.sin(a), z)) * r * lump
        p = np.array(centre) + q * np.array(radii)
        if not big:
            p[2] = max(p[2], 0.05)
        along = q + rng.normal(0, 0.45, 3) + (0, 0, 0.25)
        across = np.cross(along, rng.normal(0, 1, 3))
        crown.card(p - along / np.linalg.norm(along) * size * 0.45, along, across, size, size)
    if big:
        for k in range(9 if detail == 0 else 5):
            a = TAU * k / (9 if detail == 0 else 5) + rng.uniform(-0.2, 0.2)
            e = np.array((2.9 * math.cos(a), 2.9 * math.sin(a), rng.uniform(5.2, 7.6)))
            m = np.array((1.1 * math.cos(a), 1.1 * math.sin(a), 4.4))
            limb(b, [(0, 0, rng.uniform(2.3, 3.8)), tuple(m), tuple(e)], [0.13, 0.085, 0.02], bark, 6 if detail == 0 else 4)
    return crown.build(b, "leaves", leaves)


def bake(objects, height, width):
    """Renders the views of a tree: colour with alpha, and view-space normals."""
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 12
    scene.cycles.use_denoising = False
    scene.cycles.transparent_max_bounces = 64
    scene.render.film_transparent = True
    scene.render.resolution_x = scene.render.resolution_y = CELL
    scene.view_settings.view_transform = "Raw"
    camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
    camera.data.type = "ORTHO"
    camera.data.ortho_scale = max(height, width)
    camera.location, camera.rotation_euler = (0, -60, max(height, width) / 2), (math.pi / 2, 0, 0)
    scene.collection.objects.link(camera)
    scene.camera = camera
    materials = {m for ob in objects for m in ob.data.materials}
    strips = []
    for channel in ("colour", "normal"):
        for m in materials:
            nodes, links = m.node_tree.nodes, m.node_tree.links
            p = nodes["Principled BSDF"]
            emit = nodes.get("bake") or nodes.new("ShaderNodeEmission")
            emit.name = "bake"
            for link in list(emit.inputs["Color"].links):
                links.remove(link)
            if channel == "colour":
                if p.inputs["Base Color"].links:
                    links.new(p.inputs["Base Color"].links[0].from_socket, emit.inputs["Color"])
                else:
                    emit.inputs["Color"].default_value = p.inputs["Base Color"].default_value
            else:
                geo = nodes.new("ShaderNodeNewGeometry")
                scale = nodes.new("ShaderNodeVectorMath")
                scale.operation = "MULTIPLY_ADD"
                scale.inputs[1].default_value = scale.inputs[2].default_value = (0.5, 0.5, 0.5)
                links.new(geo.outputs["Normal"], scale.inputs[0])
                links.new(scale.outputs[0], emit.inputs["Color"])
            mix, clear = nodes.new("ShaderNodeMixShader"), nodes.new("ShaderNodeBsdfTransparent")
            if p.inputs["Alpha"].links:
                links.new(p.inputs["Alpha"].links[0].from_socket, mix.inputs[0])
            else:
                mix.inputs[0].default_value = 1
            links.new(clear.outputs[0], mix.inputs[1])
            links.new(emit.outputs[0], mix.inputs[2])
            links.new(mix.outputs[0], nodes["Material Output"].inputs["Surface"])
        cells = []
        for view in range(VIEWS):
            for ob in objects:
                ob.rotation_euler = (0, 0, -TAU * view / VIEWS)
            path = os.path.join(bpy.app.tempdir, "view.exr")
            scene.render.image_settings.file_format = "OPEN_EXR"
            scene.render.image_settings.color_mode = "RGBA"
            scene.render.filepath = path
            bpy.ops.render.render(write_still=True)
            im = bpy.data.images.load(path)
            data = np.array(im.pixels[:], float).reshape(CELL, CELL, 4)
            bpy.data.images.remove(im)
            cells.append(data)
        strips.append(np.concatenate(cells, axis=1))
    for ob in objects:
        ob.rotation_euler = (0, 0, 0)
    colour, normal = strips
    alpha = np.clip(colour[..., 3:], 0, 1)
    rgb = colour[..., :3] / np.maximum(alpha, 1e-3)
    n = normal[..., :3] / np.maximum(normal[..., 3:], 1e-3) * 2 - 1
    flat = np.stack([n[..., 0], n[..., 2], -n[..., 1]], -1)
    flat /= np.maximum(np.linalg.norm(flat, axis=-1, keepdims=True), 1e-6)
    empty = alpha[..., 0] < 0.05
    solid = alpha[..., 0] > 0.6
    rgb[empty] = rgb[solid].mean(0)
    flat[empty] = (0, 0, 1)
    srgb = np.where(rgb <= 0.0031308, rgb * 12.92, 1.055 * np.maximum(rgb, 1e-6) ** (1 / 2.4) - 0.055)
    return np.concatenate([srgb, alpha], -1), flat * 0.5 + 0.5


def build(make, kind, bark_colour=(0.10, 0.075, 0.055)):
    """Builds one species with its three levels of detail."""
    b = make(f"tree_{kind}")
    bark = bpy.data.materials.new("bark")
    bark.use_nodes = True
    p = bark.node_tree.nodes["Principled BSDF"]
    p.inputs["Base Color"].default_value = (*bark_colour, 1)
    p.inputs["Roughness"].default_value = 0.92
    leaves = leaf_material("leaf", rgba_image(f"{kind}_sprig", sprig(kind)))
    levels = []
    for detail in (0, 1):
        before = len(b.parts)
        grow(b, kind, detail, bark, leaves)
        levels.append(b.parts[before:])
        for ob in b.parts[before:]:
            ob["lod"] = detail
    corners = np.array([v.co for ob in levels[0] for v in ob.data.vertices])
    height, width = corners[:, 2].max(), 2 * np.hypot(corners[:, 0], corners[:, 1]).max()
    extent = float(max(height, width))
    for ob in levels[1]:
        ob.hide_render = True
    colour, normal = bake(levels[0], height, width)
    for ob in levels[1]:
        ob.hide_render = False
    # Restore the lit material for export.
    for m in (bark, leaves):
        nodes = m.node_tree.nodes
        m.node_tree.links.new(nodes["Principled BSDF"].outputs[0], nodes["Material Output"].inputs["Surface"])
    card = leaf_material("impostor", rgba_image(f"{kind}_views", colour), None)
    normal_image = rgba_image(f"{kind}_view_normals", np.concatenate([normal, np.ones((*normal.shape[:2], 1))], -1), False)
    nodes, links = card.node_tree.nodes, card.node_tree.links
    t, nm = nodes.new("ShaderNodeTexImage"), nodes.new("ShaderNodeNormalMap")
    t.image = normal_image
    links.new(t.outputs["Color"], nm.inputs["Color"])
    links.new(nm.outputs["Normal"], nodes["Principled BSDF"].inputs["Normal"])
    me = bpy.data.meshes.new("impostor")
    w = extent / 2
    me.from_pydata([(-w, 0, 0), (w, 0, 0), (w, 0, extent), (-w, 0, extent)], [], [(0, 1, 2, 3)])
    me.materials.append(card)
    layer = me.uv_layers.new(name="UVMap").data
    for loop, uv in zip(me.loops, ((0, 0), (1, 0), (1, 1), (0, 1))):
        layer[loop.index].uv = uv
    ob = bpy.data.objects.new("impostor", me)
    bpy.context.scene.collection.objects.link(ob)
    ob.parent = b.root
    ob["lod"] = 2
    b.parts.append(ob)
    return b
