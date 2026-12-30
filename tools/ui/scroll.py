"""The scroll that tells of a fighter: worn parchment on a wooden rod, thorny vines down its
sides, and a frame of twisted branches for the portrait, clear where that shows through.
A piece of gothic.py's (see README.md); sizes are its reference pixels, y down."""

import math
import random

import bpy
import mathutils
import numpy as np

import forge as f

U = 0.01
SIZE = (1120, 980)
# The sheet (its left, top, right and foot), and where the portrait shows (left, top, width,
# height): src/game/world/fighter_window.rs says the latter again.
SHEET = (62, 50, 1058, 950)
FACE = (180, 200, 300, 372)
# How far the sheet is cut out past that, under the frame.
UNDER = 9
# Texture pixels to a reference pixel.
FINE = 1.5


def at(x, y, z=0.0):
    return ((x - SIZE[0] / 2) * U, (SIZE[1] / 2 - y) * U, z)


# --- the sheet ------------------------------------------------------------------------


def cloud(rng, shape, across, down, octaves=4, rough=0.55):
    """Smooth noise about 0, its spots `across` x `down` reference pixels."""
    h, w = shape
    fy = np.fft.fftfreq(h)[:, None]
    fx = np.fft.rfftfreq(w)[None, :]
    total = np.zeros(shape)
    for octave in range(octaves):
        k = 2.0 ** octave
        sx, sy = across * FINE / k, down * FINE / k
        keep = np.exp(-2.0 * ((fx * sx) ** 2 + (fy * sy) ** 2) * math.pi)
        spots = np.fft.irfft2(np.fft.rfft2(rng.standard_normal(shape)) * keep, s=shape)
        total += spots / max(spots.std(), 1e-9) * rough ** octave
    return total / total.std()


def step(low, high, value):
    t = np.clip((value - low) / (high - low), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def picture(name, values):
    """A picture of linear `values` (rows from the top, 1 or 4 channels) for a material."""
    h, w = values.shape[:2]
    if values.ndim == 2:
        values = np.dstack([values, values, values, np.ones_like(values)])
    image = bpy.data.images.new(name, w, h, alpha=True, float_buffer=True)
    image.colorspace_settings.name = "Non-Color"
    image.alpha_mode = "CHANNEL_PACKED"
    image.pixels.foreach_set(values[::-1].astype(np.float32).ravel())
    image.update()
    return image


def worn():
    """The sheet's color with its alpha, and its height."""
    rng = np.random.default_rng(39)
    shape = (round(SIZE[1] * FINE), round(SIZE[0] * FINE))
    y, x = (np.mgrid[0:shape[0], 0:shape[1]] + 0.5) / FINE
    left, top, right, foot = SHEET
    # How far inside the torn edge a pixel is: most is torn off at the foot. (The edge wanders
    # along itself, and only a little across: no bits of the sheet may float beside it.)
    tear = cloud(rng, shape, 46, 46, 6, 0.62)
    along = cloud(rng, (1, shape[1]), 52, 1, 6, 0.66)
    down = [cloud(rng, (1, shape[0]), 46, 1, 6, 0.62).T for _ in range(2)]
    side = np.minimum(x - left - 6 * down[0], right - x - 6 * down[1]) - 12 - 1.8 * tear
    below = foot - y - 26 - 15 * along - 2.6 * tear
    # A few deep tears.
    for middle, wide, deep in ((236, 17, 58), (431, 12, 40), (604, 20, 66), (842, 14, 48)):
        lean = middle + (foot - y) * 0.16 + 3 * tear
        below = np.minimum(below, np.abs(x - lean) * deep / wide - (deep - (foot - y)) - 22)
    for middle, deep, edge in ((388, 30, left), (706, 24, left), (300, 26, right), (612, 34, right)):
        inward = np.abs(x - edge)
        side = np.minimum(side, np.abs(y - middle - 0.2 * inward) * deep / 9 - (deep - inward) - 8)
    inside = np.minimum(np.minimum(side, below), y - top)

    # Warm vellum: large stains, streaks where it was rolled, fibres both ways, specks.
    base = np.array([0.60, 0.410, 0.180])
    tan = np.array([0.36, 0.205, 0.072])
    brown = np.array([0.135, 0.066, 0.022])
    burnt = np.array([0.026, 0.014, 0.008])
    stain = 0.5 + 0.20 * cloud(rng, shape, 260, 230, 5) + 0.17 * cloud(rng, shape, 22, 340, 3)
    share = step(0.20, 1.10, stain)[..., None]
    color = base * (1 - 0.80 * share) + tan * 0.80 * share
    drops = step(1.55, 2.6, cloud(rng, shape, 90, 80, 5, 0.6))[..., None]
    color = color * (1 - 0.55 * drops) + brown * 0.55 * drops
    fibre = 0.55 * cloud(rng, shape, 1.3, 34, 2) + 0.45 * cloud(rng, shape, 40, 1.3, 2)
    color = color * (1 + 0.060 * fibre + 0.045 * cloud(rng, shape, 3, 3, 2))[..., None]
    specks = step(3.0, 3.7, cloud(rng, shape, 3.2, 3.2, 1))[..., None]
    color = color * (1 - 0.55 * specks)
    # Browner towards the edges, burnt along them.
    ragged = inside + 14 * cloud(rng, shape, 60, 60, 5)
    for tint, reach, most in ((tan, 130, 0.70), (brown, 52, 0.74)):
        near = most * (1 - step(0, reach, ragged))[..., None]
        color = color * (1 - near) + tint * near
    near = 0.92 * (1 - step(1, 11, inside + 2.5 * tear))[..., None]
    color = color * (1 - near) + burnt * near

    # The portrait's place is cut out of it, as far as under the frame.
    fx, fy, fw, fh = FACE
    within = np.minimum(np.minimum(x - fx, fx + fw - x), np.minimum(y - fy, fy + fh - y)) + UNDER
    alpha = np.clip(inside * FINE + 0.5, 0, 1) * (1 - np.clip(within * FINE + 0.5, 0, 1))
    rolls = np.sin((y - top) / 118 * math.tau + 0.7 * cloud(rng, shape, 500, 160, 2)) * np.exp(-(y - top) / 700)
    height = 0.5 + 0.012 * fibre + 0.045 * cloud(rng, shape, 34, 34, 4) + 0.10 * rolls + 0.06 * cloud(rng, shape, 240, 240, 2)
    edge = 0.75 * (1 - step(0, 26, inside))
    # What the frame casts over the portrait: dark, thinner farther in.
    shade = 0.80 * np.exp(-np.maximum(within - UNDER - 4, 0) / 13.0) * (within > -4)
    return (picture("sheet", np.dstack([np.clip(color, 0, 1), alpha])), picture("sheet height", height + 0.05 * edge),
            picture("face shade", np.dstack([np.zeros((*shape, 3)), shade])))


def flat(name, image, z, height=None):
    """A square as large as the piece showing `image`: vellum, or without a `height` a
    plain color."""
    material, tree, shader = f._nodes(name)
    out = next(node for node in tree.nodes if node.type == "OUTPUT_MATERIAL")
    seen = tree.nodes.new("ShaderNodeTexImage")
    seen.image, seen.extension = image, "CLIP"
    if height is None:
        shader = tree.nodes.new("ShaderNodeEmission")
        shader.inputs["Strength"].default_value = 0.0
    else:
        tree.links.new(seen.outputs["Color"], shader.inputs["Base Color"])
        shader.inputs["Roughness"].default_value = 0.9
        shader.inputs["Specular IOR Level"].default_value = 0.2
        raised = tree.nodes.new("ShaderNodeTexImage")
        raised.image, raised.extension = height, "EXTEND"
        f._bump(tree, shader, raised.outputs["Color"], 0.9, 0.16)
    clear = tree.nodes.new("ShaderNodeBsdfTransparent")
    mix = tree.nodes.new("ShaderNodeMixShader")
    tree.links.new(seen.outputs["Alpha"], mix.inputs[0])
    tree.links.new(clear.outputs[0], mix.inputs[1])
    tree.links.new(shader.outputs[0], mix.inputs[2])
    tree.links.new(mix.outputs[0], out.inputs["Surface"])
    w, h = SIZE
    obj = f.mesh([at(0, h, z), at(w, h, z), at(w, 0, z), at(0, 0, z)], [(0, 1, 2, 3)], material, name=name)
    layer = obj.data.uv_layers.new(name="uv")
    for corner, uv in zip(layer.data, ((0, 0), (1, 0), (1, 1), (0, 1))):
        corner.uv = uv
    return obj


# --- wood -----------------------------------------------------------------------------


def limb(points, radii, material, seed=0.0, bark=0.22, sides=20):
    """A rough round branch along `points` (units), its radius at each in `radii`."""
    vertices, faces = [], []
    count = len(points)
    points = [mathutils.Vector(point) for point in points]
    along = 0.0
    for i, (point, radius) in enumerate(zip(points, radii)):
        ahead = (points[min(i + 1, count - 1)] - points[max(i - 1, 0)]).normalized()
        if i:
            along += (point - points[i - 1]).length
        side = ahead.cross(mathutils.Vector((0, 0, 1)))
        side = side.normalized() if side.length > 1e-6 else mathutils.Vector((1, 0, 0))
        up = side.cross(ahead)
        # Knots here and there.
        knot = mathutils.noise.noise(mathutils.Vector((seed * 3.7, 0.0, along * 3.1)))
        for s in range(sides):
            a = math.tau * s / sides
            # Furrows run along it.
            place = mathutils.Vector((math.cos(a) * 2.6, math.sin(a) * 2.6, along * 1.7 + seed * 7.3))
            rough = mathutils.noise.fractal(place, 0.8, 2.0, 4) + 0.9 * max(knot, -0.3)
            r = radius * (1 + bark * rough)
            vertices.append(tuple(point + (side * math.cos(a) + up * math.sin(a)) * r))
    for i in range(count - 1):
        for s in range(sides):
            t = (s + 1) % sides
            faces.append((i * sides + s, i * sides + t, (i + 1) * sides + t, (i + 1) * sides + s))
    faces.append(tuple(range(sides - 1, -1, -1)))
    faces.append(tuple(range((count - 1) * sides, count * sides)))
    return f.mesh(vertices, faces, material, smooth=True, name="limb")


def twig(x, y, heading, long_, radius, material, rng, bend=0.0, forks=2, z=0.12):
    """A bare twig from (`x`, `y`) px: `heading` in turns' radians (0: right, up positive),
    `long_` px, ending in a point, smaller ones off it."""
    steps = max(int(long_ / 5), 6)
    points, radii, a = [at(x, y, z)], [radius * U], heading
    px, py = x, y
    splits = sorted(rng.uniform(0.30, 0.72) for _ in range(forks))
    turn = rng.choice((-1, 1))
    for i in range(1, steps + 1):
        t = i / steps
        a += bend / steps + rng.uniform(-0.10, 0.10)
        px += math.cos(a) * long_ / steps
        py -= math.sin(a) * long_ / steps
        points.append(at(px, py, z + 0.05 * math.sin(t * 5 + x)))
        radii.append(max(radius * (1 - 0.92 * t ** 1.25), 0.45) * U)
        if splits and t >= splits[0]:
            splits.pop(0)
            twig(px, py, a + turn * rng.uniform(0.55, 0.95), long_ * (1 - t) * rng.uniform(0.75, 1.1), radius * (1 - 0.75 * t),
                 material, rng, -turn * rng.uniform(0.1, 0.7), max(forks - 2, 0), z)
            turn = -turn
    limb(points, radii, material, rng.uniform(0, 50), 0.16, 9)


def twisted(x0, y0, x1, y1, radius, material, turns, z=0.22, swell=1.0, strands=3, sag=0.0):
    """Roots wound round each other from (`x0`, `y0`) to (`x1`, `y1`) px, thicker by `swell`
    at both ends, its middle `sag` px off the straight."""
    long_ = math.hypot(x1 - x0, y1 - y0)
    ux, uy = (x1 - x0) / long_, (y1 - y0) / long_
    steps = int(long_ / 4)
    for strand in range(strands):
        points, radii = [], []
        stout = (1.18, 0.86, 0.70)[strand]
        for i in range(steps + 1):
            t = i / steps
            end = abs(2 * t - 1) ** 5
            wide = radius * (0.50 + 0.36 * swell * end)
            a = math.tau * (turns * t + strand / strands) + 0.9 * math.sin(7 * t + 2 * strand)
            off = wide * 1.02 * math.cos(a) + sag * math.sin(math.pi * t) + 2.5 * math.sin(t * 11 + strand)
            points.append(at(x0 + ux * long_ * t - uy * off, y0 + uy * long_ * t + ux * off, z + wide * U * 0.9 * math.sin(a)))
            closing = min(t, 1 - t) * steps
            radii.append(stout * wide * (0.92 + 0.10 * math.sin(t * 23 + 2 * strand)) * min(0.45 + closing * 0.14, 1.0) * U)
        limb(points, radii, material, strand * 3.1 + x0 + y0)


def vine(x, y0, y1, side, material, rng):
    """Two thorny stems wound about each other from `y0` down to `y1`, shoots curling off
    them to both sides."""
    steps = int((y1 - y0) / 4)
    for strand in (0, 1):
        points = []
        for i in range(steps + 1):
            t = i / steps
            sway = 7.5 * math.sin(math.pi * (t * 13 + strand)) + 6 * math.sin(t * 17 + 2.2 * side)
            points.append(at(x + sway, y0 + (y1 - y0) * t)[:2])
        f.rib(points, 0.05 + 0.02 * strand, 0.050 - 0.008 * strand, material, round_=2)
        for i in range(4, steps - 4, 6):
            (ax, ay), (bx, by) = points[i], points[i + 1]
            a = math.atan2(by - ay, bx - ax) + rng.choice((-1, 1)) * rng.uniform(0.9, 1.3)
            reach = rng.uniform(0.07, 0.13)
            f.blade(ax, ay, ax + reach * math.cos(a), ay + reach * math.sin(a), 0.045, 0.05, 0.03, material, 0.12)
    for i in range(14):
        t = (i + 0.5) / 14
        way = 1 if i % 2 else -1
        px, py = at(x + 4 * way, y0 + (y1 - y0) * t)[:2]
        heading = (0 if way > 0 else math.pi) + way * rng.uniform(0.5, 0.95)
        f.tendril(px, py, heading, rng.uniform(0.62, 0.86), way * rng.uniform(0.62, 0.86), 0.036, material, rng, 0.05, 1, 1.0, 0.5)


def rod(m):
    """What the sheet hangs from: a turned staff, thongs through the sheet's upper edge."""
    y, left, right = 47, 14, 1106
    points, radii = [], []
    for i in range(281):
        t = i / 280
        x = left + (right - left) * t
        r = 19 + 1.5 * math.sin(t * 31) + 1.2 * math.sin(t * 77 + 1)
        away = min(x - left, right - x)
        for middle, wide, more in ((14, 16, 10), (40, 7, 6), (58, 5, 4)):
            r += more * math.exp(-((away - middle) / wide) ** 2)
        r *= min(1.0, math.sqrt(max(away, 0) / 7) * 0.75 + 0.25)
        points.append(at(x, y + 1.6 * math.sin(t * 9), 0.24))
        radii.append(r * U)
    limb(points, radii, m.bark, 4.0, 0.13, 22)
    rng = random.Random(4)
    for i in range(7):
        x = 150 + 137 * i + rng.uniform(-16, 16)
        for turn in range(3):
            lean = x + 8 * turn + rng.uniform(-2, 2)
            # Over the rod from behind it, down to a hole in the sheet.
            loop = [at(lean + 3 * math.sin(a * 2), y - 25 * math.cos(a) + (9 if a > 2 else 0), 0.24 + 0.27 * math.sin(a)) for a in np.linspace(-0.2, 3.3, 22)]
            limb(loop, [2.9 * U] * len(loop), m.thong, i + turn, 0.12, 8)
        end = [at(x + 8 + 3 * math.sin(k * 0.8 + i), y + 24 + 4.2 * k, 0.05) for k in range(rng.randint(7, 11))]
        limb(end, [(2.6 - 0.12 * k) * U for k in range(len(end))], m.thong, i, 0.12, 8)


def frame(m):
    """The portrait's frame: roots wound into beams, gnarled posts between them, twigs over
    it and roots under it."""
    rng = random.Random(21)
    x, y, w, h = FACE
    middle = x + w / 2
    # Twigs behind it all: like antlers over it, claws at its sides, roots at its foot.
    for way in (-1, 1):
        up = (lambda a: a) if way > 0 else (lambda a: math.pi - a)
        twig(middle + way * 22, y - 18, up(0.90), 142, 7.6, m.bark, rng, way * 0.20, 4)
        twig(middle + way * 96, y - 20, up(1.0), 104, 6.2, m.bark, rng, -way * 0.80, 3)
        twig(middle + way * 150, y - 18, up(1.15), 76, 4.8, m.bark, rng, way * 0.5, 2)
        edge = middle + way * (w / 2 + 8)
        for i in range(6):
            down = y + 40 + 56 * i + rng.uniform(-8, 8)
            twig(edge, down, up(rng.uniform(0.25, 0.65)), rng.uniform(46, 66), 4.8, m.bark, rng, way * rng.uniform(0.7, 1.3), 1, 0.10)
        for i in range(4):
            twig(middle + way * (22 + 44 * i), y + h + 20, up(-rng.uniform(0.65, 1.15)), rng.uniform(58, 84), 5.4, m.bark, rng, way * rng.uniform(0.4, 1.0), 1, 0.10)
    for way in (-1, 1):
        edge = middle + way * (w / 2 + 6)
        twisted(edge, y - 14, edge, y + h + 14, 14, m.bark, 1.4, 0.18, 0.3, 2, way * 2.0)
        # A thin shoot climbs the post.
        climb = [at(edge + 17 * math.cos(t * 0.33), y + h - 4 - (h - 8) * t / 90, 0.20 + 0.20 * math.sin(t * 0.33)) for t in range(91)]
        limb(climb, [(3.4 - 0.016 * t) * U for t in range(91)], m.bark, way, 0.15, 8)
    for down, sag in ((y - 15, -5), (y + h + 15, 5)):
        twisted(x - 46, down, x + w + 46, down, 18, m.bark, 1.7, 0.30, 1.0, 3, sag)
        for way in (-1, 1):
            # The beam's end, sawn off long ago.
            end = middle + way * (w / 2 + 40)
            limb([at(end + way * k * 3.2, down + 0.6 * k, 0.32) for k in range(8)],
                 [(21 + 3.5 * math.sin(k * 0.9) - (5 if k == 7 else 0)) * U for k in range(8)], m.bark, down + way, 0.20, 16)


def scroll(m, w, h):
    m.bark = f.matte("bark", (0.018, 0.0075, 0.003), (0.170, 0.078, 0.030), scale=6.5, rough=0.62, bump=1.0, fine=13.0, crevice=0.20)
    m.thong = f.matte("thong", (0.055, 0.025, 0.010), (0.190, 0.098, 0.042), scale=7.0, bump=0.5)
    m.briar = f.matte("briar", (0.012, 0.008, 0.006), (0.052, 0.034, 0.023), scale=6.0, rough=0.6, bump=0.4)
    sheet, height, shade = worn()
    flat("sheet", sheet, 0.0, height)
    flat("shade", shade, 0.01)
    rng = random.Random(9)
    vine(103, 104, 896, 1, m.briar, rng)
    vine(1017, 104, 896, -1, m.briar, rng)
    frame(m)
    rod(m)
