"""The game's title for the main menu: letters of old stone cut to a ridge, "REBORN" in
red under them, broken red rock and dark smoke behind, thorny twigs about them. A piece of
gothic.py's (see README.md). No font is used: every letter's outline is told here.

Letters are told in pixels of the owner's sketch (y down), two of the piece's to each."""

import math
import random

import numpy as np

import forge as f
import scroll

U = 0.01
SIZE = (760, 300)
# Where the piece's corner lies on the sketch, and how much larger it is.
CORNER = (12.0, 9.0)
GROWN = 2.0
# Texture (and relief) pixels to a reference pixel.
FINE = 2.5
SHAPE = (round(SIZE[1] * FINE), round(SIZE[0] * FINE))


# --- outlines -------------------------------------------------------------------------


def path(start, *parts, steps=14):
    """A closed outline: a part of 2 numbers is a straight line to there, of 6 a curve."""
    points = [start]
    for part in parts:
        if len(part) == 2:
            points.append(part)
            continue
        (x0, y0), (x1, y1, x2, y2, x3, y3) = points[-1], part
        for i in range(1, steps + 1):
            t = i / steps
            a, b, c, d = (1 - t) ** 3, 3 * t * (1 - t) ** 2, 3 * t * t * (1 - t), t ** 3
            points.append((a * x0 + b * x1 + c * x2 + d * x3, a * y0 + b * y1 + c * y2 + d * y3))
    return points


def stem(left, right, top, foot, over, under, deep=5.0, thin=0.9, waist=0.35):
    """An upright from `top` to `foot`, its serifs reaching from `over`[0] to `over`[1] and
    from `under`[0] to `under`[1], hollowed into it over `deep`."""
    (a, b), (c, d) = over, under
    middle = (top + foot) / 2
    return path(
        (a, top), ((a + b) / 2, top + 0.5), (b, top), (b - 0.3, top + thin),
        (right + (b - right) * 0.30, top + thin + 0.35, right, top + deep * 0.45, right, top + deep),
        (right - waist, middle - 4, right - waist, middle + 4, right, foot - deep),
        (right, foot - deep * 0.45, right + (d - right) * 0.30, foot - thin - 0.35, d - 0.3, foot - thin),
        (d, foot), ((c + d) / 2, foot - 0.4), (c, foot), (c + 0.3, foot - thin),
        (left - (left - c) * 0.30, foot - thin - 0.35, left, foot - deep * 0.45, left, foot - deep),
        (left + waist, middle + 4, left + waist, middle - 4, left, top + deep),
        (left, top + deep * 0.45, left - (left - a) * 0.30, top + thin + 0.35, a + 0.3, top + thin))


def thorns(left, right, y, out=2.0, high=1.9):
    """What sticks out of an upright's middle to both sides."""
    middle = (left + right) / 2
    return [(left - out, y - 0.5), (left, y - high), (middle, y), (right, y - high), (right + out, y + 0.4),
            (right, y + high), (middle, y), (left, y + high)]


def ellipse(x, y, rx, ry, lean=0.0, steps=120):
    points = []
    for i in range(steps):
        a = math.tau * i / steps
        px, py = rx * math.cos(a), ry * math.sin(a)
        points.append((x + px * math.cos(lean) - py * math.sin(lean), y + px * math.sin(lean) + py * math.cos(lean)))
    return points


def brush(knots, steps=12):
    """A stroke through `knots` (x, y, width)."""
    knots = np.array(knots, float)
    ends = np.vstack([2 * knots[0] - knots[1], knots, 2 * knots[-1] - knots[-2]])
    line = []
    for i in range(1, len(ends) - 2):
        p0, p1, p2, p3 = ends[i - 1:i + 3]
        for k in range(steps):
            t = k / steps
            line.append(0.5 * (2 * p1 + (p2 - p0) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t * t
                               + (3 * p1 - p0 - 3 * p2 + p3) * t ** 3))
    line = np.array(line + [ends[-2]])
    ahead = np.gradient(line[:, :2], axis=0)
    ahead /= np.linalg.norm(ahead, axis=1)[:, None]
    side = np.stack([-ahead[:, 1], ahead[:, 0]], 1) * line[:, 2:] / 2
    return [tuple(p) for p in np.vstack([line[:, :2] + side, (line[:, :2] - side)[::-1]])]


# A letter: what it is made of, and what is cut out of that before the rest is added.
# Small ones stand 42.6 high from (0, 0).


def letter_i():
    return [stem(3.6, 11.3, 0, 42.6, (0, 14.6), (-0.3, 14.9)), thorns(3.8, 11.1, 21.6, 0.9, 1.5)], [], []


def letter_s():
    spine = [(22.6, 3.4, 2.4), (18.4, 1.95, 3.0), (12.4, 1.75, 3.3), (6.9, 4.0, 4.9), (4.3, 9.0, 6.3), (6.6, 15.0, 7.5),
             (13.2, 20.6, 8.6), (19.8, 25.8, 8.2), (22.9, 32.0, 6.7), (20.6, 38.2, 4.9), (14.2, 41.3, 3.4), (7.8, 41.0, 3.2), (3.0, 38.4, 2.6)]
    head = path((24.7, -0.5), (24.4, 10.8), (23.2, 11.0), (22.6, 7.2, 20.6, 4.2, 17.0, 3.2), (17.4, 0.6), (20.6, 0.9, 23.2, 0.9, 24.7, -0.5))
    foot = path((0.5, 31.0), (1.7, 30.9), (2.6, 35.0, 5.0, 38.4, 9.4, 39.8), (8.8, 42.5), (5.4, 42.2, 2.2, 42.6, 0.4, 43.8))
    return [brush(spine), head, foot], [], []


def letter_c():
    ring, hollow = ellipse(20.6, 21.4, 20.6, 22.0), ellipse(23.5, 21.3, 16.0, 18.9, 0.04)
    mouth = [(28.6, -9), (60, -9), (60, 52), (28.6, 52)]
    head = path((34.2, -0.4), (33.6, 12.2), (32.3, 12.4), (31.2, 8.0, 28.4, 4.2, 23.6, 2.6), (24.2, -0.2), (27.6, 0.3, 31.6, 1.6, 34.2, -0.4))
    foot = path((34.4, 30.6), (33.0, 30.6), (31.0, 35.4, 28.0, 39.0, 23.0, 40.0), (23.4, 43.2), (28.0, 42.8, 31.6, 41.2, 34.0, 40.6))
    return [ring], [hollow, mouth], [head, foot]


def letter_p():
    bowl = path((7, 0), (17.6, 0), (25.4, 0, 29.4, 5.4, 29.4, 12.8), (29.4, 21.2, 23.6, 26.4, 15.4, 26.4), (13.4, 26.4, 11.8, 25.9, 10.6, 24.8), (7, 20))
    hollow = path((11.4, 3.7), (15.2, 3.4), (20.8, 3.4, 22.9, 7.4, 22.9, 13.0), (22.9, 19.4, 19.8, 23.1, 15.4, 23.1), (13.6, 23.1, 12.2, 22.5, 11.4, 21.6))
    return [bowl], [hollow], [stem(3.7, 11.4, 0, 42.6, (0, 13), (-0.3, 15.0)), thorns(3.9, 11.2, 21.6, 0.9, 1.5)]


def arm(x, end, foot):
    """The lower arm of an L or an E, from its upright at `x` to a tip over `end`."""
    return path((x - 3, foot - 9), (x, foot - 9), (x, foot - 5.4, x + 1.0, foot - 3.8, x + 3.4, foot - 3.7), (end - 8.6, foot - 3.8),
                (end - 4.2, foot - 4.2, end - 1.8, foot - 7.4, end, foot - 11.6), (end - 1.8, foot), (x - 3, foot))


def letter_l():
    return [stem(3.7, 11.3, 0, 42.6, (0, 15.0), (-0.3, 12)), arm(11.3, 28.8, 42.6)], [], []


def letter_e():
    over = path((8, 0), (26.8, 0), (26.6, 10.9), (25.2, 6.6, 22.8, 3.8, 18.0, 3.7), (14.4, 3.7), (12.0, 3.8, 11.0, 5.0, 11.0, 8.0), (8, 9))
    middle = path((8, 17.7), (17.6, 17.7), (20.6, 17.6, 22.4, 16.4, 23.6, 14.6), (23.6, 25.0), (22.4, 22.8, 20.6, 21.2, 17.6, 21.1), (8, 21.1))
    return [stem(3.6, 11.0, 0, 42.6, (0, 12), (-0.3, 12)), thorns(3.8, 10.8, 19.4, 0.9, 1.5), over, middle, arm(11.0, 28.9, 42.6)], [], []


def letter_r():
    bowl = path((7, 0), (18.0, 0), (26.6, 0, 31.0, 4.4, 31.0, 11.0), (31.0, 18.4, 25.0, 22.8, 16.4, 22.8), (7, 22.8))
    hollow = path((12.0, 3.7), (16.4, 3.4), (21.8, 3.4, 23.8, 6.4, 23.8, 11.2), (23.8, 16.4, 20.8, 19.4, 16.0, 19.4), (12.0, 19.4))
    leg = path((14.6, 20.4), (22.0, 20.2), (26.4, 27.2, 31.0, 34.6, 34.2, 38.2), (36.2, 40.4, 38.2, 41.4, 40.6, 41.8), (40.6, 43.0), (30.4, 43.0), (25.4, 37.0, 19.8, 28.2, 14.6, 20.4))
    return [bowl], [hollow], [stem(4.2, 12.0, 0, 42.6, (0, 13), (0, 17)), leg]


def letter_b():
    bowls = path((7, 0), (17.6, 0), (25.4, 0, 29.4, 3.8, 29.4, 9.8), (29.4, 14.6, 26.8, 18.0, 22.4, 19.4), (28.8, 20.6, 32.8, 24.6, 32.8, 30.4), (32.8, 38.0, 27.0, 42.6, 17.6, 42.6), (7, 42.6))
    upper = path((12.0, 3.6), (15.8, 3.3), (20.6, 3.3, 22.6, 6.0, 22.6, 10.4), (22.6, 15.0, 20.0, 17.8, 15.6, 17.8), (12.0, 17.8))
    lower = path((12.0, 21.4), (16.4, 21.4), (22.2, 21.4, 25.4, 24.8, 25.4, 30.4), (25.4, 36.2, 22.2, 39.3, 16.8, 39.3), (13.6, 39.3, 12.0, 38.2, 12.0, 35.6))
    return [bowls], [upper, lower], [stem(4.2, 12.0, 0, 42.6, (0, 12.4), (0, 12.4))]


def letter_o():
    return [ellipse(21.9, 21.3, 21.9, 22.1)], [ellipse(21.9, 21.3, 14.0, 19.2, 0.12)], []


def letter_n():
    slope = path((-0.6, 0), (9.8, 0), (36.0, 32.0), (36.0, 43.6), (33.4, 43.6), (7.0, 10.4), (5.6, 4.0, 3.0, 1.6, -0.6, 1.2))
    return [slope, stem(5.2, 8.6, 6, 42.6, (5.2, 8.6), (0.4, 14.0), 4.4, 1.2, 0), stem(32.6, 36.0, 0, 34, (27.4, 41.4), (32.6, 36.0), 4.4, 1.2, 0)], [], []


def capital():
    """The D the title begins with, where it stands on the sketch."""
    bowl = path((46, 47.8), (58.5, 47.8), (78.5, 47.9, 90.4, 58.4, 90.4, 75.8), (90.4, 94.4, 77.5, 106.1, 56.5, 106.1), (46, 106.1))
    hollow = path((52.7, 52.6), (57.5, 51.9), (71.6, 52.0, 80.2, 61.4, 80.2, 77.4), (80.2, 92.6, 71.6, 101.6, 59.0, 101.7), (55.0, 101.7, 52.7, 100.6, 52.7, 97.6))
    return [bowl], [hollow], [stem(43.6, 52.7, 47.8, 106.1, (36.8, 54), (34.4, 54), 7.6, 1.1), thorns(43.9, 52.4, 76.2, 2.4, 2.1),
                              [(36.8, 47.8), (36.2, 46.9), (41, 47.4), (46, 48.4), (42, 50.4)]]


def two():
    """The II after it."""
    solid = []
    for left, right, over, under in ((322.5, 333.8, (311.0, 340.4), (312.0, 340.2)), (346.6, 357.9, (341.6, 368.0), (341.8, 368.6))):
        solid.append(stem(left, right, 33.4, 115.4, over, under, 13.5, 2.0, 0.5))
        solid.append(thorns(left + 0.4, right - 0.4, 76.0, 2.0, 2.6))
    # Its outer corners are drawn out: barbs over it, a long spur at its foot.
    solid.append(path((310.0, 31.6), (314.6, 32.6, 319.0, 33.4, 324.0, 33.4), (322.0, 40.0), (317.6, 37.8, 313.6, 39.2, 310.8, 43.6), (312.6, 39.4, 312.8, 35.6, 310.0, 31.6)))
    solid.append(path((370.0, 31.2), (365.8, 32.8, 361.0, 33.4, 356.0, 33.4), (358.0, 39.6), (362.6, 38.6, 366.8, 36.8, 370.0, 31.2)))
    solid.append(path((308.2, 128.2), (309.6, 121.6, 311.4, 117.2, 310.4, 110.6), (314.6, 113.6, 319.4, 113.0, 323.0, 108.6), (333.0, 115.6), (322.4, 116.6, 313.0, 119.8, 308.2, 128.2)))
    solid.append(path((370.2, 116.2), (364.4, 113.6, 361.2, 111.4, 357.6, 107.4), (350.0, 115.4), (357.0, 116.0, 363.6, 115.2, 370.2, 116.2)))
    return solid, [], []


SMALL = 42.6
STONE = [(letter_i, 91.3), (letter_s, 108.6), (letter_c, 136.8), (letter_i, 173.1), (letter_p, 190.9), (letter_l, 220.0), (letter_e, 249.0), (letter_s, 281.2)]
RED = [(letter_r, 133.4), (letter_e, 160.3), (letter_b, 184.4), (letter_o, 208.6), (letter_r, 237.7), (letter_n, 264.6)]


def placed(parts, x=0.0, y=0.0, grown=1.0):
    return [[(x + px * grown, y + py * grown) for px, py in outline] for outline in parts]


def cover(outline, into, value):
    """Sets `into` to `value` inside `outline` (pixels of the sketch), row by row."""
    points = (np.array(outline) - CORNER) * GROWN * FINE
    x0, y0 = points.T
    x1, y1 = np.roll(x0, -1), np.roll(y0, -1)
    for row in range(max(int(y0.min()), 0), min(int(y0.max()) + 2, into.shape[0])):
        y = row + 0.5
        hit = (y0 <= y) != (y1 <= y)
        cross = np.sort(x0[hit] + (y - y0[hit]) * (x1[hit] - x0[hit]) / (y1[hit] - y0[hit]))
        for a, b in zip(cross[::2], cross[1::2]):
            into[row, max(round(a), 0):max(round(b), 0)] = value


def drawn(letters):
    """Where the letters are."""
    mask = np.zeros(SHAPE, bool)
    for solid, hollow, rest in letters:
        own = np.zeros(SHAPE, bool)
        for outline in solid:
            cover(outline, own, True)
        for outline in hollow:
            cover(outline, own, False)
        for outline in rest:
            cover(outline, own, True)
        mask |= own
    return mask


def depth(mask, most):
    """How far inside the mask's edge every pixel is, texture pixels, `most` at most."""
    rows = np.arange(SHAPE[0])[:, None]
    above = np.maximum.accumulate(np.where(mask, -9999, rows), 0)
    below = np.minimum.accumulate(np.where(mask, 99999, rows)[::-1], 0)[::-1]
    down = np.minimum(np.minimum(rows - above, below - rows), 9999).astype(np.float32) ** 2
    nearest = down.copy()
    for step in range(1, most + 1):
        nearest[:, step:] = np.minimum(nearest[:, step:], down[:, :-step] + step * step)
        nearest[:, :-step] = np.minimum(nearest[:, :-step], down[:, step:] + step * step)
    return np.sqrt(nearest)


# --- stone and smoke ------------------------------------------------------------------


def blur(values, wide):
    """Smoothed over `wide` reference pixels; nothing lies past the edges."""
    pad = int(wide * FINE * 3)
    grown = np.pad(values.astype(np.float64), pad)
    fy, fx = np.fft.fftfreq(grown.shape[0])[:, None], np.fft.rfftfreq(grown.shape[1])[None]
    keep = np.exp(-2.0 * (math.pi * wide * FINE) ** 2 * (fx * fx + fy * fy))
    return np.fft.irfft2(np.fft.rfft2(grown) * keep, s=grown.shape)[pad:-pad, pad:-pad]


def broken(rng, wide, seed_shift):
    """Stone broken into pieces about `wide` reference pixels across: how far a pixel is
    from a crack (0..), and two numbers of its piece's own."""
    y, x = np.mgrid[0:SHAPE[0], 0:SHAPE[1]] / (wide * FINE)
    x = x + 0.22 * seed_shift[0]
    y = y + 0.22 * seed_shift[1]
    h, w = int(y.max()) + 5, int(x.max()) + 5
    spots, own = rng.random((h, w, 2)), rng.random((h, w, 2))
    cy, cx = np.floor(y).astype(int) + 1, np.floor(x).astype(int) + 1
    first, second = np.full(SHAPE, 9.0), np.full(SHAPE, 9.0)
    what = np.zeros((*SHAPE, 2))
    for dy in (-1, 0, 1):
        for dx in (-1, 0, 1):
            iy, ix = np.clip(cy + dy, 0, h - 1), np.clip(cx + dx, 0, w - 1)
            away = np.hypot(iy - 1 + spots[iy, ix, 0] - y, ix - 1 + spots[iy, ix, 1] - x)
            nearer = away < first
            second = np.where(nearer, first, np.minimum(second, away))
            what = np.where(nearer[..., None], own[iy, ix], what)
            first = np.where(nearer, away, first)
    return second - first, what


def relief(mask, slope, seed, pitted):
    """The letters' height (reference pixels), how clear they are, and what their stone is
    like: near the ridge or the edge (0..1), pits (0..1)."""
    rng = np.random.default_rng(seed)
    inside = depth(mask, int(16 * FINE)) / FINE
    soft = blur(inside, 0.45)
    # A rim, then flat faces up to the ridge.
    height = slope * soft + 1.6 * scroll.step(0.0, 1.5, soft)
    grain = scroll.cloud(rng, SHAPE, 9, 9, 5, 0.7)
    holes = scroll.step(0.9, 2.1, scroll.cloud(rng, SHAPE, 3.4, 3.4, 3, 0.6)) * scroll.step(-0.6, 0.8, scroll.cloud(rng, SHAPE, 26, 26, 2))
    shift = (scroll.cloud(rng, SHAPE, 14, 14, 3), scroll.cloud(rng, SHAPE, 14, 14, 3))
    crack = 1 - scroll.step(0.0, 0.07, broken(rng, 34, shift)[0])
    crack *= scroll.step(0.1, 1.0, scroll.cloud(rng, SHAPE, 40, 40, 2))
    pits = np.clip(holes + 0.8 * crack, 0, 1) * pitted
    height = height + (0.24 * grain - 1.5 * pits) * scroll.step(0.3, 2.0, soft)
    # The ridge: where the depth stops growing.
    gy, gx = np.gradient(soft * FINE)
    ridge = (1 - scroll.step(0.35, 0.95, np.hypot(gx, gy))) * scroll.step(0.8, 2.4, soft)
    rim = np.exp(-((soft - 1.5) / 0.7) ** 2)
    alpha = np.clip(blur(mask, 0.22) * 1.6 - 0.3, 0, 1)
    return height, alpha, np.clip(blur(ridge, 0.4) * 1.25 + 0.55 * rim, 0, 1), pits, grain


def solid(name, height, color, alpha, z, rough=0.72, shine=0.35, glow=0.0):
    """The letters as a relief `height` high with their colors on it."""
    material, tree, shader = f._nodes(name)
    out = next(node for node in tree.nodes if node.type == "OUTPUT_MATERIAL")
    seen = tree.nodes.new("ShaderNodeTexImage")
    seen.image, seen.extension = scroll.picture(name, np.dstack([np.clip(color, 0, 1), alpha])), "CLIP"
    tree.links.new(seen.outputs["Color"], shader.inputs["Base Color"])
    shader.inputs["Roughness"].default_value = rough
    shader.inputs["Specular IOR Level"].default_value = shine
    if glow:
        tree.links.new(seen.outputs["Color"], shader.inputs["Emission Color"])
        shader.inputs["Emission Strength"].default_value = glow
    clear = tree.nodes.new("ShaderNodeBsdfTransparent")
    mix = tree.nodes.new("ShaderNodeMixShader")
    tree.links.new(seen.outputs["Alpha"], mix.inputs[0])
    tree.links.new(clear.outputs[0], mix.inputs[1])
    tree.links.new(shader.outputs[0], mix.inputs[2])
    tree.links.new(mix.outputs[0], out.inputs["Surface"])
    grid(name, height, alpha, z, material)


def grid(name, height, alpha, z, material):
    """A mesh with a corner at every pixel of `height`, only where something is seen."""
    import bpy

    h, w = SHAPE
    near = alpha > 0
    for _ in range(2):
        near[1:] |= near[:-1].copy()
        near[:-1] |= near[1:].copy()
        near[:, 1:] |= near[:, :-1].copy()
        near[:, :-1] |= near[:, 1:].copy()
    number = np.full(SHAPE, -1, np.int32)
    number[near] = np.arange(near.sum())
    rows, columns = np.nonzero(near)
    x = ((columns + 0.5) / FINE - SIZE[0] / 2) * U
    y = (SIZE[1] / 2 - (rows + 0.5) / FINE) * U
    corners = np.stack([x, y, z + height[near] * U], 1).astype(np.float32)
    square = np.stack([number[1:, :-1], number[1:, 1:], number[:-1, 1:], number[:-1, :-1]], -1).reshape(-1, 4)
    square = square[(square >= 0).all(1)]
    data = bpy.data.meshes.new(name)
    data.vertices.add(len(corners))
    data.vertices.foreach_set("co", corners.ravel())
    data.loops.add(square.size)
    data.loops.foreach_set("vertex_index", square.ravel())
    data.polygons.add(len(square))
    data.polygons.foreach_set("loop_start", np.arange(0, square.size, 4, dtype=np.int32))
    data.polygons.foreach_set("use_smooth", np.ones(len(square), bool))
    layer = data.uv_layers.new(name="uv")
    places = np.stack([(columns + 0.5) / w, 1 - (rows + 0.5) / h], 1)[square.ravel()]
    layer.data.foreach_set("uv", places.astype(np.float32).ravel())
    data.update(calc_edges=True)
    obj = bpy.data.objects.new(name, data)
    f._link(obj, material)


def veil(name, color, alpha, z, strength):
    """What only shines or darkens: a flat picture with nothing cast on it."""
    import bpy

    material = f.lamp(name, (1, 1, 1), strength)
    tree = material.node_tree
    out = next(node for node in tree.nodes if node.type == "OUTPUT_MATERIAL")
    light = next(node for node in tree.nodes if node.type == "EMISSION")
    seen = tree.nodes.new("ShaderNodeTexImage")
    seen.image, seen.extension = scroll.picture(name, np.dstack([color, np.clip(alpha, 0, 1)])), "CLIP"
    tree.links.new(seen.outputs["Color"], light.inputs["Color"])
    clear = tree.nodes.new("ShaderNodeBsdfTransparent")
    mix = tree.nodes.new("ShaderNodeMixShader")
    tree.links.new(seen.outputs["Alpha"], mix.inputs[0])
    tree.links.new(clear.outputs[0], mix.inputs[1])
    tree.links.new(light.outputs[0], mix.inputs[2])
    tree.links.new(mix.outputs[0], out.inputs["Surface"])
    x, y = SIZE[0] / 2 * U, SIZE[1] / 2 * U
    obj = f.mesh([(-x, -y, z), (x, -y, z), (x, y, z), (-x, y, z)], [(0, 1, 2, 3)], material, name=name)
    layer = obj.data.uv_layers.new(name="uv")
    for corner, uv in zip(layer.data, ((0, 0), (1, 0), (1, 1), (0, 1))):
        corner.uv = uv
    # It lights nothing and nothing's shadow falls through it.
    obj.visible_diffuse = obj.visible_glossy = obj.visible_shadow = False
    bpy.context.view_layer.update()


def behind(mask):
    """The smoke, the red rock and the red line: dark first."""
    rng = np.random.default_rng(11)
    y, x = (np.mgrid[0:SHAPE[0], 0:SHAPE[1]] + 0.5) / FINE / GROWN
    x, y = x + CORNER[0], y + CORNER[1]
    # Dark smoke about the letters, for them to be read over anything; none at the edges.
    puffs = scroll.cloud(rng, SHAPE, 90, 60, 5, 0.6)
    near = 1 - np.exp(-3.4 * blur(mask, 17))
    close = 1 - np.exp(-5.0 * blur(mask, 5))
    border = np.minimum(np.minimum(x - CORNER[0], CORNER[0] + SIZE[0] / GROWN - x), np.minimum(y - CORNER[1], CORNER[1] + SIZE[1] / GROWN - y))
    faded = scroll.step(0, 16, border)
    smoke = np.clip(near * (0.86 + 0.20 * puffs), 0, 0.88) * faded
    smoke = 1 - (1 - smoke) * (1 - 0.70 * close * faded)
    veil("smoke", np.full((*SHAPE, 3), 0.0035) * (1 + 0.5 * np.clip(puffs, -1, 1))[..., None], smoke, -0.40, 1.0)

    # A crest of broken rock over the middle, red as if lit from within, that sinks into
    # the smoke behind the letters.
    ragged = scroll.cloud(rng, SHAPE, 26, 26, 5, 0.62)
    skyline = 27.5 + 0.0032 * np.abs(x - 201) ** 1.92 + 5.0 * scroll.cloud(rng, (1, SHAPE[1]), 22, 1, 5, 0.62)
    over = y - skyline - 1.6 * ragged
    aside = np.exp(-((x - 201) / 58) ** 2)
    rock = scroll.step(-0.6, 1.6, over) * np.exp(-np.maximum(over - 12, 0) / 11) * aside ** 0.9
    rock += 0.30 * np.exp(-((x - 205) / 74) ** 2 - ((y - 94) / 30) ** 2) * scroll.step(-0.5, 1.6, ragged)
    shift = (scroll.cloud(rng, SHAPE, 15, 15, 4), scroll.cloud(rng, SHAPE, 15, 15, 4))
    crack, own = broken(rng, 11, shift)
    small, chip = broken(rng, 4.5, shift)
    # Every piece is lit on its own slant, brightest at the crest's middle.
    facet = 0.10 + 0.62 * own[..., 0] ** 2.2 + 0.28 * chip[..., 0] ** 2
    mist = scroll.step(-1.1, 1.5, scroll.cloud(rng, SHAPE, 34, 24, 4, 0.6))
    heart = np.exp(-((x - 201) / 40) ** 2 - ((y - 40) / 15) ** 2)
    lit = facet * scroll.step(-0.02, 0.26, crack) * (0.45 + 0.55 * scroll.step(0.0, 0.3, small)) * (0.25 + 0.75 * mist) * (0.55 + 0.75 * heart)
    red = np.array([0.0060, 0.0016, 0.0016]) + np.array([0.95, 0.0085, 0.0080]) * np.clip(lit, 0, 1.2)[..., None]
    veil("rock", red, np.clip(rock * (0.80 + 0.5 * lit), 0, 0.96) * faded, -0.36, 1.0)

    # The line over "REBORN", hot in its middle, and the two strokes beside the word.
    line = np.exp(-((y - 107.6 - 0.10 * ragged) / 0.42) ** 2) * np.exp(-((x - 205) / 62) ** 4)
    hot = np.exp(-((x - 208) / 30) ** 2)
    glow = 0.30 * np.exp(-((y - 107.6) / 3.0) ** 2) * hot
    for start, tip in ((104, 121.5), (308, 292.5)):
        t = (x - start) / (tip - start)
        line = np.maximum(line, np.exp(-((y - 122.4) / (0.34 + 0.5 * np.clip(t, 0, 1) ** 3)) ** 2) * scroll.step(0, 0.5, t) * (t < 1) * 0.9)
        hot = np.maximum(hot, 0.6 * np.exp(-((x - tip) / 7) ** 2 - ((y - 122.4) / 3) ** 2))
    ember = np.array([0.075, 0.032, 0.020]) * (1 - hot[..., None]) + np.array([0.95, 0.035, 0.018]) * hot[..., None]
    veil("line", ember, np.clip(line + glow, 0, 1), -0.30, 1.0)


def twigs(m):
    """Thorny twigs out of the smoke, mostly at the title's ends."""
    import bpy

    # (scroll.py's twigs are placed on its own piece.)
    dx, dy = (scroll.SIZE[0] - SIZE[0]) / 2, (scroll.SIZE[1] - SIZE[1]) / 2

    def twig(x, y, heading, long_, stout, bend, forks, stuff=None):
        px, py = (x - CORNER[0]) * GROWN + dx, (y - CORNER[1]) * GROWN + dy
        others = set(bpy.data.objects)
        while True:
            scroll.twig(px, py, heading, long_, stout, stuff or m.briar, random.Random(x * 1000 + y), bend, forks, -0.16)
            own = [obj for obj in bpy.data.objects if obj not in others]
            # Too long for the picture: a shorter one like it.
            if all(abs(at[0]) < (SIZE[0] / 2 - 4) * U and abs(at[1]) < (SIZE[1] / 2 - 4) * U for obj in own for at in obj.bound_box):
                return
            for obj in own:
                bpy.data.objects.remove(obj)
            long_ *= 0.93

    for x, y, heading, long_, stout, bend, forks in (
            (62, 50, 2.75, 104, 3.0, -0.5, 4), (54, 48, 2.05, 74, 2.4, 0.7, 3), (80, 56, 0.95, 108, 2.4, -0.5, 4),
            (46, 104, 3.75, 72, 2.6, -0.6, 3), (66, 106, 4.4, 74, 2.5, 0.8, 4), (82, 99, 5.35, 92, 2.2, 0.7, 3),
            (346, 34, 0.75, 70, 2.6, -0.7, 4), (333, 33, 2.35, 66, 2.4, 0.6, 3), (358, 76, 0.1, 44, 1.9, 0.5, 2),
            (356, 116, 5.6, 70, 2.6, 0.7, 4), (330, 117, 3.9, 74, 2.4, -0.6, 3), (300, 54, 0.9, 58, 1.9, 0.6, 3)):
        twig(x, y, heading, long_, stout, bend, forks)
    # Those that reach into the red are red themselves.
    for x, y, heading, long_, stout, bend, forks in (
            (179, 60, 2.55, 118, 2.0, 0.5, 5), (227, 60, 0.62, 118, 2.0, -0.5, 5), (194, 59, 1.95, 72, 1.6, 0.5, 3), (211, 59, 1.2, 72, 1.6, -0.5, 3)):
        twig(x, y, heading, long_, stout, bend, forks, m.singed)


def title(m, w, h):
    m.briar = f.matte("briar", (0.022, 0.009, 0.004), (0.120, 0.052, 0.024), scale=6.0, rough=0.6, bump=0.4)
    m.singed = f.matte("singed", (0.050, 0.008, 0.005), (0.220, 0.042, 0.020), scale=6.0, rough=0.6, bump=0.4)
    stone = drawn([capital(), two()] + [tuple(placed(part, x, 56.3) for part in draw()) for draw, x in STONE])
    # The i's dot is a small cut stone.
    star = drawn([([f.star(98.6, 46.6, 6.2, 2.0, 4, math.pi / 2)], [], [])])
    small = 17.3 / SMALL
    red = drawn([tuple(placed(part, x, 114.0, small) for part in draw()) for draw, x in RED])

    height, alpha, worn, pits, grain = relief(stone | star, 1.45, 5, 1.0)
    rng = np.random.default_rng(6)
    rust = scroll.step(-0.7, 1.5, scroll.cloud(rng, SHAPE, 20, 26, 5, 0.65))[..., None]
    face = np.array([0.34, 0.210, 0.118]) * (1 - rust) + np.array([0.165, 0.066, 0.028]) * rust
    face = face * (1 + 0.26 * grain[..., None])
    pale = np.array([0.86, 0.68, 0.46])
    share = np.clip(worn * (0.85 + 0.15 * grain), 0, 1)[..., None]
    color = face * (1 - share) + pale * share
    color = color * (1 - 0.82 * pits[..., None]) + np.array([0.035, 0.012, 0.006]) * 0.82 * pits[..., None]
    solid("stone", height, color, alpha, 0.0)

    height, alpha, worn, pits, grain = relief(red, 1.2, 8, 0.5)
    color = np.array([0.40, 0.005, 0.005]) * (1 + 0.24 * grain[..., None]) * (1 - 0.6 * pits[..., None])
    color = color + np.array([0.27, 0.022, 0.014]) * worn[..., None]
    solid("red", height, color, alpha, 0.0, 0.5, 0.4, 0.45)
    behind(stone | star | red)
    twigs(m)
