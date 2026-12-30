"""What the gothic interface is forged of: outlines, plates, blades, gems and their
materials, the light, and the rendering of a piece with its glow mask.

One Blender unit is 100 reference pixels of the 1920x1080 layout. Pieces lie in the XY
plane and are seen straight from above, so x runs right and y runs up; helpers that take
reference pixels say so.
"""

import math
import os

import bpy
import mathutils

GLOW = "glow"  # objects that light up: white in the mask


# --- outlines: lists of (x, y), counter-clockwise ------------------------------------


def rect(cx, cy, w, h, cut=0.0):
    """A rectangle with its corners cut by `cut`."""
    x, y, c = w / 2, h / 2, cut
    if c <= 0:
        points = [(-x, -y), (x, -y), (x, y), (-x, y)]
    else:
        points = [(-x + c, -y), (x - c, -y), (x, -y + c), (x, y - c),
                  (x - c, y), (-x + c, y), (-x, y - c), (-x, -y + c)]
    return [(cx + px, cy + py) for px, py in points]


def lancet(cx, bottom, w, h, rise=1.0, steps=18):
    """A window with a pointed arch: `w` wide, `h` high; the arch is `rise` times as high
    as an equilateral one."""
    half = w / 2
    # Two arcs about points on the springing line, radius r, meeting over the middle.
    top = half * math.sqrt(3) * rise
    r = (half * half + top * top) / (2 * half)
    spring = bottom + h - top
    points = [(cx - half, bottom), (cx + half, bottom)]
    end = math.atan2(top, r - half)
    for i in range(steps + 1):
        a = end * i / steps
        points.append((cx + half - r + r * math.cos(a), spring + r * math.sin(a)))
    for i in range(steps - 1, -1, -1):
        a = end * i / steps
        points.append((cx - half + r - r * math.cos(a), spring + r * math.sin(a)))
    return points


def foil(cx, cy, r, leaves=4, turn=0.0, deep=0.5, steps=16):
    """A quatrefoil (or any number of leaves) that fits a circle of radius `r`."""
    lobe = r * (1 - deep * 0.5) * math.sin(math.pi / leaves) / (1 + math.sin(math.pi / leaves)) * 1.32
    away = r - lobe
    points = []
    for leaf in range(leaves):
        middle = turn + 2 * math.pi * leaf / leaves
        ox, oy = cx + away * math.cos(middle), cy + away * math.sin(middle)
        # Where two neighbouring lobes meet.
        half = math.pi / leaves
        near = away * math.cos(half)
        off = math.sqrt(max(lobe * lobe - (away * math.sin(half)) ** 2, 0.0))
        meet = near + off if near + off < r else near
        sweep = math.atan2(meet * math.sin(half), meet * math.cos(half) - away)
        for i in range(steps):
            a = middle - sweep + 2 * sweep * i / steps
            points.append((ox + lobe * math.cos(a), oy + lobe * math.sin(a)))
    return points


def circle(cx, cy, r, steps=72):
    return [(cx + r * math.cos(2 * math.pi * i / steps), cy + r * math.sin(2 * math.pi * i / steps))
            for i in range(steps)]


def star(cx, cy, r, inner, tips=8, turn=0.0):
    points = []
    for i in range(tips * 2):
        a = turn + math.pi * i / tips
        d = r if i % 2 == 0 else inner
        points.append((cx + d * math.cos(a), cy + d * math.sin(a)))
    return points


# --- solids ---------------------------------------------------------------------------


def _link(obj, material, glow=False):
    bpy.context.scene.collection.objects.link(obj)
    obj.data.materials.append(material)
    obj[GLOW] = glow
    return obj


def plate(outer, holes, z, thick, bevel, material, glow=False):
    """A flat piece with cut-outs, its upper face at `z`, its edges bevelled."""
    curve = bpy.data.curves.new("plate", "CURVE")
    curve.dimensions = "2D"
    curve.fill_mode = "BOTH"
    for outline in [outer] + list(holes):
        spline = curve.splines.new("POLY")
        spline.points.add(len(outline) - 1)
        for point, (x, y) in zip(spline.points, outline):
            point.co = (x, y, 0, 1)
        spline.use_cyclic_u = True
    bevel = min(bevel, thick / 2)
    curve.extrude = max(thick / 2 - bevel, 0.0)
    curve.bevel_depth = bevel
    curve.bevel_resolution = 1
    curve.offset = -bevel  # the bevel stays within the outline
    obj = bpy.data.objects.new("plate", curve)
    obj.location.z = z - thick / 2
    return _link(obj, material, glow)


def rib(points, z, width, material, closed=False, round_=0, glow=False, taper=0.0):
    """A ridge along a line: diamond in section, or round; thinner by `taper` (0..1) at its
    end."""
    curve = bpy.data.curves.new("rib", "CURVE")
    curve.dimensions = "3D"
    curve.bevel_depth = width / 2
    curve.bevel_resolution = round_
    curve.use_fill_caps = True
    spline = curve.splines.new("POLY")
    spline.points.add(len(points) - 1)
    for i, (point, (x, y)) in enumerate(zip(spline.points, points)):
        point.co = (x, y, 0, 1)
        point.radius = 1.0 - taper * i / max(len(points) - 1, 1)
    spline.use_cyclic_u = closed
    obj = bpy.data.objects.new("rib", curve)
    obj.location.z = z
    return _link(obj, material, glow)


def mesh(vertices, faces, material, smooth=False, glow=False, name="mesh"):
    data = bpy.data.meshes.new(name)
    data.from_pydata(vertices, [], faces)
    data.update()
    if smooth:
        data.polygons.foreach_set("use_smooth", [True] * len(data.polygons))
    return _link(bpy.data.objects.new(name, data), material, glow)


def blade(x0, y0, x1, y1, width, z, high, material, belly=0.3, glow=False):
    """A spearhead from (x0, y0) to its tip (x1, y1), with a ridge along it; the widest
    place is `belly` of the way."""
    dx, dy = x1 - x0, y1 - y0
    long_ = math.hypot(dx, dy)
    ux, uy = dx / long_, dy / long_
    bx, by = x0 + dx * belly, y0 + dy * belly
    half = width / 2
    vertices = [
        (x0, y0, z), (bx - uy * half, by + ux * half, z), (x1, y1, z),
        (bx + uy * half, by - ux * half, z), (bx, by, z + high),
        (x0, y0, z - 0.2), (bx - uy * half, by + ux * half, z - 0.2), (x1, y1, z - 0.2),
        (bx + uy * half, by - ux * half, z - 0.2),
    ]
    faces = [(1, 0, 4), (2, 1, 4), (3, 2, 4), (0, 3, 4),
             (0, 1, 6, 5), (1, 2, 7, 6), (2, 3, 8, 7), (3, 0, 5, 8)]
    return mesh(vertices, faces, material, glow=glow, name="blade")


def torn(cx, cy, w, h, rng, ragged=0.05, step=0.045):
    """A sheet's outline, its edges torn: `ragged` deep at most, worst at its foot."""
    corners = [(-w / 2, -h / 2), (w / 2, -h / 2), (w / 2, h / 2), (-w / 2, h / 2)]
    points, seed = [], rng.uniform(0, 90)
    for side in range(4):
        (x0, y0), (x1, y1) = corners[side], corners[(side + 1) % 4]
        n = max(int(math.hypot(x1 - x0, y1 - y0) / step), 2)
        nx, ny = (y1 - y0), -(x1 - x0)
        long_ = math.hypot(nx, ny)
        for i in range(n):
            x, y = x0 + (x1 - x0) * i / n, y0 + (y1 - y0) * i / n
            deep = ragged * (2.6 if side == 0 else 1.0)
            tear = mathutils.noise.fractal(mathutils.Vector((x * 3.1 + seed, y * 3.1, seed)), 0.8, 2.1, 5)
            inward = deep * (0.55 + 0.9 * tear + 0.12 * rng.random())
            points.append((cx + x - nx / long_ * inward, cy + y - ny / long_ * inward))
    return points


def tendril(x, y, heading, long_, curl, width, material, rng, z=0.04, kids=2, thorny=1.0, tip=0.45):
    """A thorny shoot from (x, y) that winds tighter as it goes (`curl` turns in all, to the
    left if positive), with `kids` smaller ones off it."""
    steps = max(int(long_ / 0.022), 16)
    points, a = [(x, y)], heading
    shoots = sorted(rng.uniform(0.18, 0.62) for _ in range(kids))
    for i in range(steps):
        t = i / steps
        a += math.tau * curl * (0.25 + 2.25 * t * t) / steps
        px, py = points[-1]
        points.append((px + math.cos(a) * long_ / steps, py + math.sin(a) * long_ / steps))
        if shoots and t >= shoots[0]:
            shoots.pop(0)
            side = -1 if curl > 0 else 1
            tendril(*points[-1], a + side * rng.uniform(0.35, 0.8), long_ * rng.uniform(0.38, 0.6), -curl * rng.uniform(0.8, 1.15),
                    width * (1 - 0.5 * t) * 0.8, material, rng, z - 0.02, max(kids - 1, 0), thorny, tip)
    rib(points, z, width, material, round_=2, taper=1 - tip)
    # Thorns, now on one side, now on the other.
    gap, i, side = 0.10 / max(thorny, 1e-3), rng.randrange(3, 7), 1
    while i < steps - 2:
        t = i / steps
        (x0, y0), (x1, y1) = points[i], points[i + 1]
        b = math.atan2(y1 - y0, x1 - x0) + side * rng.uniform(0.9, 1.25)
        reach = width * (1 - 0.5 * t) * rng.uniform(1.7, 2.7)
        blade(x0, y0, x0 + reach * math.cos(b), y0 + reach * math.sin(b), width * 0.75, z, width * 0.35, material, 0.12)
        i += max(int(gap * rng.uniform(0.7, 1.4) / (long_ / steps)), 1)
        side = -side
    return points


def gem(cx, cy, w, h, z, high, material, sides=6):
    """A cut stone: a table, a crown of facets. It lights up."""
    def ring(scale, level):
        return [(cx + w / 2 * scale * math.cos(2 * math.pi * (i + 0.5) / sides),
                 cy + h / 2 * scale * math.sin(2 * math.pi * (i + 0.5) / sides), level)
                for i in range(sides)]
    vertices = ring(1.0, z) + ring(0.52, z + high)
    faces = [(i, (i + 1) % sides, sides + (i + 1) % sides, sides + i) for i in range(sides)]
    faces.append(tuple(range(sides, 2 * sides)))
    return mesh(vertices, faces, material, glow=True, name="gem")


# --- materials ------------------------------------------------------------------------


def _nodes(name):
    material = bpy.data.materials.new(name)
    material.use_nodes = True
    tree = material.node_tree
    shader = next(node for node in tree.nodes if node.type == "BSDF_PRINCIPLED")
    return material, tree, shader


def _noise(tree, scale, detail=6.0, rough=0.6, stretch=None):
    coords = tree.nodes.new("ShaderNodeNewGeometry")
    source = coords.outputs["Position"]
    if stretch:
        mapping = tree.nodes.new("ShaderNodeVectorMath")
        mapping.operation = "MULTIPLY"
        mapping.inputs[1].default_value = stretch
        tree.links.new(source, mapping.inputs[0])
        source = mapping.outputs[0]
    noise = tree.nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = scale
    noise.inputs["Detail"].default_value = detail
    noise.inputs["Roughness"].default_value = rough
    tree.links.new(source, noise.inputs["Vector"])
    return noise.outputs["Fac"] if "Fac" in noise.outputs else noise.outputs[0]


def _ramp(tree, value, stops):
    ramp = tree.nodes.new("ShaderNodeValToRGB")
    while len(ramp.color_ramp.elements) < len(stops):
        ramp.color_ramp.elements.new(0.5)
    for element, (at, color) in zip(ramp.color_ramp.elements, stops):
        element.position = at
        element.color = (*color, 1.0) if len(color) == 3 else color
    tree.links.new(value, ramp.inputs["Fac"])
    return ramp.outputs["Color"]


def _mix(tree, factor, a, b, how="MIX"):
    node = tree.nodes.new("ShaderNodeMix")
    node.data_type = "RGBA"
    node.blend_type = how
    for socket, value in ((node.inputs[0], factor), (node.inputs[6], a), (node.inputs[7], b)):
        if isinstance(value, (int, float)):
            socket.default_value = value
        elif isinstance(value, tuple):
            socket.default_value = (*value, 1.0)
        else:
            tree.links.new(value, socket)
    return node.outputs[2]


def _wear(tree, radius):
    """1 along sharp edges, 0 on flats."""
    bevel = tree.nodes.new("ShaderNodeBevel")
    bevel.samples = 4
    bevel.inputs["Radius"].default_value = radius
    geometry = tree.nodes.new("ShaderNodeNewGeometry")
    dot = tree.nodes.new("ShaderNodeVectorMath")
    dot.operation = "DOT_PRODUCT"
    tree.links.new(bevel.outputs[0], dot.inputs[0])
    tree.links.new(geometry.outputs["True Normal"], dot.inputs[1])
    return _ramp(tree, dot.outputs["Value"], [(0.80, (1, 1, 1)), (0.985, (0, 0, 0))])


def _dirt(tree, distance):
    """0 in crevices, 1 in the open."""
    dirt = tree.nodes.new("ShaderNodeAmbientOcclusion")
    dirt.samples = 4
    dirt.inputs["Distance"].default_value = distance
    return _ramp(tree, dirt.outputs["AO"], [(0.25, (0.12, 0.12, 0.12)), (0.85, (1, 1, 1))])


def _bump(tree, shader, height, strength, distance=0.02):
    bump = tree.nodes.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = strength
    bump.inputs["Distance"].default_value = distance
    tree.links.new(height, bump.inputs["Height"])
    tree.links.new(bump.outputs["Normal"], shader.inputs["Normal"])


def metal(name, dark, light, edge, rough=(0.38, 0.62), wear=0.03, hammered=0.25):
    """Old worked metal: mottled, its edges rubbed bright, dirt in its crevices."""
    material, tree, shader = _nodes(name)
    mottle = _ramp(tree, _noise(tree, 3.2), [(0.35, dark), (0.72, light)])
    rubbed = _mix(tree, _noise(tree, 14.0), (0, 0, 0), _wear(tree, wear), "MIX")
    color = _mix(tree, rubbed, mottle, edge)
    color = _mix(tree, 1.0, color, _dirt(tree, 0.18), "MULTIPLY")
    tree.links.new(color, shader.inputs["Base Color"])
    shader.inputs["Metallic"].default_value = 1.0
    grain = _ramp(tree, _noise(tree, 9.0), [(0.3, (rough[0],) * 3), (0.75, (rough[1],) * 3)])
    tree.links.new(grain, shader.inputs["Roughness"])
    _bump(tree, shader, _noise(tree, 17.0, 5.0), hammered)
    return material


def matte(name, dark, light, scale=4.0, rough=0.85, bump=0.5, fine=22.0, crevice=0.35):
    """Stone, vellum, cloth."""
    material, tree, shader = _nodes(name)
    color = _ramp(tree, _noise(tree, scale, 9.0, 0.65), [(0.32, dark), (0.7, light)])
    color = _mix(tree, 1.0, color, _dirt(tree, crevice), "MULTIPLY")
    tree.links.new(color, shader.inputs["Base Color"])
    shader.inputs["Roughness"].default_value = rough
    _bump(tree, shader, _noise(tree, fine, 8.0, 0.7), bump)
    return material


def crystal(name, color, glow=0.0):
    material, tree, shader = _nodes(name)
    shader.inputs["Base Color"].default_value = (*color, 1.0)
    shader.inputs["Roughness"].default_value = 0.12
    shader.inputs["Metallic"].default_value = 0.55
    shader.inputs["Coat Weight"].default_value = 0.6
    if glow > 0:
        shader.inputs["Emission Color"].default_value = (*color, 1.0)
        shader.inputs["Emission Strength"].default_value = glow
    return material


def lamp(name, color, strength):
    material = bpy.data.materials.new(name)
    material.use_nodes = True
    tree = material.node_tree
    tree.nodes.clear()
    light = tree.nodes.new("ShaderNodeEmission")
    light.inputs["Color"].default_value = (*color, 1.0)
    light.inputs["Strength"].default_value = strength
    out = tree.nodes.new("ShaderNodeOutputMaterial")
    tree.links.new(light.outputs[0], out.inputs["Surface"])
    return material


class Metals:
    """The interface's own few materials."""

    def __init__(self):
        self.iron = metal("iron", (0.020, 0.021, 0.026), (0.075, 0.077, 0.090), (0.42, 0.43, 0.47))
        self.steel = metal("steel", (0.10, 0.105, 0.12), (0.24, 0.245, 0.27), (0.72, 0.73, 0.78),
                           rough=(0.26, 0.48))
        self.silver = metal("silver", (0.30, 0.30, 0.32), (0.52, 0.52, 0.55), (0.92, 0.92, 0.95),
                            rough=(0.2, 0.4), hammered=0.12)
        self.pit = matte("pit", (0.0035, 0.0035, 0.0045), (0.012, 0.012, 0.015))
        self.slate = matte("slate", (0.010, 0.010, 0.013), (0.034, 0.034, 0.042), scale=2.4)
        self.vellum = matte("vellum", (0.026, 0.021, 0.019), (0.060, 0.049, 0.043), scale=1.6,
                            bump=0.25)
        self.cloth = matte("cloth", (0.030, 0.003, 0.005), (0.085, 0.007, 0.012), scale=3.0)
        self.stone = crystal("crystal", (0.70, 0.20, 0.015), 0.25)
        self.gold = metal("gold", (0.085, 0.046, 0.016), (0.30, 0.175, 0.062), (0.86, 0.58, 0.25),
                          rough=(0.28, 0.50), wear=0.035)
        self.vine = metal("vine", (0.022, 0.021, 0.022), (0.082, 0.078, 0.076), (0.42, 0.37, 0.30), wear=0.02)
        self.bone = matte("bone", (0.24, 0.195, 0.140), (0.56, 0.485, 0.375), scale=2.6, bump=0.35, fine=16.0, crevice=0.22)
        self.parchment = matte("parchment", (0.27, 0.205, 0.130), (0.50, 0.405, 0.275), scale=1.5, bump=0.22, fine=11.0, crevice=0.20)
        self.scorched = matte("scorched", (0.030, 0.019, 0.010), (0.085, 0.055, 0.030), scale=5.0)
        self.masonry = matte("masonry", (0.016, 0.016, 0.018), (0.060, 0.060, 0.066), scale=2.8, bump=0.8, fine=9.0)
        self.ink = matte("ink", (0.010, 0.008, 0.007), (0.026, 0.021, 0.017), scale=6.0)


# --- light and rendering --------------------------------------------------------------


def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.use_denoising = True
    scene.cycles.max_bounces = 5
    scene.cycles.caustics_reflective = False
    scene.cycles.caustics_refractive = False
    scene.render.film_transparent = True
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA"
    return Metals()


def light(key=1.0, warm=1.0, sky=1.0, far=False):
    """Cold daylight from the upper left, embers from below, a dim vault all round. `far`:
    the lights are so far off that a long piece is lit alike from end to end."""
    scene = bpy.context.scene
    world = bpy.data.worlds.new("vault")
    scene.world = world
    world.use_nodes = True
    tree = world.node_tree
    coords = tree.nodes.new("ShaderNodeTexCoord")
    split = tree.nodes.new("ShaderNodeSeparateXYZ")
    tree.links.new(coords.outputs["Generated"], split.inputs[0])
    # Metal shows what it mirrors: a bright vault past a piece's upper edges, embers past
    # its lower ones, half light straight on.
    turned = tree.nodes.new("ShaderNodeMapRange")
    turned.inputs["From Min"].default_value = -1.0
    tree.links.new(split.outputs["Y"], turned.inputs["Value"])
    color = _ramp(tree, turned.outputs[0],
                  [(0.05, (0.10, 0.035, 0.015)), (0.32, (0.05, 0.045, 0.05)), (0.5, (0.17, 0.18, 0.215)),
                   (0.72, (0.62, 0.68, 0.80)), (0.95, (0.16, 0.18, 0.22))])
    background = next(node for node in tree.nodes if node.type == "BACKGROUND")
    tree.links.new(color, background.inputs["Color"])
    background.inputs["Strength"].default_value = 0.9 * sky

    def area(at, size, power, color):
        data = bpy.data.lights.new("area", "SUN" if far else "AREA")
        away = math.hypot(*at)
        if far:
            data.angle = size / away
            data.energy = power / (math.pi * away * away)
        else:
            data.size = size
            data.energy = power
        data.color = color
        lamp_ = bpy.data.objects.new("area", data)
        lamp_.location = at
        direction = -lamp_.location
        lamp_.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()
        scene.collection.objects.link(lamp_)

    area((-9, 12, 11), 5, 2600 * key, (0.80, 0.88, 1.0))
    area((11, 6, 8), 4, 700 * key, (0.72, 0.80, 1.0))
    area((3, -13, 5), 6, 650 * warm, (1.0, 0.45, 0.22))


def lantern(at, aim, size, power, color, shine=True):
    """A small light of a piece's own, hidden from the eye; without `shine` no metal
    mirrors it."""
    data = bpy.data.lights.new("lantern", "AREA")
    data.size, data.energy, data.color = size, power, color
    obj = bpy.data.objects.new("lantern", data)
    obj.location = at
    obj.rotation_euler = (mathutils.Vector(aim) - mathutils.Vector(at)).to_track_quat("-Z", "Y").to_euler()
    obj.visible_camera = False
    obj.visible_glossy = shine
    bpy.context.scene.collection.objects.link(obj)


def camera(w, h, scale, cx=0.0, cy=0.0):
    """Sees `w` x `h` reference pixels about (cx, cy) units, `scale` pixels for each."""
    scene = bpy.context.scene
    data = bpy.data.cameras.new("camera")
    data.type = "ORTHO"
    data.ortho_scale = max(w, h) / 100.0
    data.clip_end = 200
    eye = bpy.data.objects.new("camera", data)
    eye.location = (cx, cy, 40)
    scene.collection.objects.link(eye)
    scene.camera = eye
    frame(w, h, scale)


def frame(w, h, scale):
    """The picture is `w` x `h` reference pixels, `scale` pixels for each."""
    scene = bpy.context.scene
    scene.render.resolution_x = round(w * scale)
    scene.render.resolution_y = round(h * scale)
    scene.render.resolution_percentage = 100


def shoot(path, samples=96, look="AgX - Medium High Contrast", exposure=0.0):
    scene = bpy.context.scene
    scene.cycles.samples = samples
    scene.view_settings.view_transform = "AgX"
    scene.view_settings.look = look
    scene.view_settings.exposure = exposure
    scene.render.filepath = path
    bpy.ops.render.render(write_still=True)


def shoot_mask(path):
    """What lights up, white on black, hidden where something lies over it."""
    scene = bpy.context.scene
    white, black = lamp("white", (1, 1, 1), 1.0), lamp("black", (0, 0, 0), 0.0)
    kept = []
    for obj in scene.objects:
        if obj.type in {"MESH", "CURVE"}:
            kept.append((obj, list(obj.data.materials)))
            for slot in range(len(obj.data.materials)):
                obj.data.materials[slot] = white if obj.get(GLOW) else black
        elif obj.type == "LIGHT":
            obj.hide_render = True
    scene.cycles.samples = 24
    scene.cycles.use_denoising = False
    scene.view_settings.view_transform = "Raw"
    scene.view_settings.look = "None"
    scene.view_settings.exposure = 0.0
    scene.render.film_transparent = False
    world, scene.world = scene.world, None
    scene.render.filepath = path
    bpy.ops.render.render(write_still=True)
    scene.world = world
    scene.render.film_transparent = True
    scene.cycles.use_denoising = True
    for obj, materials in kept:
        for slot, material in enumerate(materials):
            obj.data.materials[slot] = material


def folder(*parts):
    path = os.path.join(*parts)
    os.makedirs(path, exist_ok=True)
    return path
