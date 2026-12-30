"""Draws the mouse pointers (assets/ui/pointers). Run from the repository root:

    blender -b --factory-startup --python tools/ui/pointers.py -- OUT [pointer ...] [quick]

Each is a row of frames, SIZE x SIZE reference pixels at SCALE; the game shrinks them to
the screen and plays them (src/game/menus/pointer.rs, which knows the hot spots). What a
pointer stands for follows Gallean's; the pictures are our own. `frame` tells pictures of
one pointer apart, 0..1 round the loop."""

import math
import os
import random
import sys

import bpy
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import forge as f  # noqa: E402

SIZE = 64
SCALE = 2
U = 0.01


def at(x, y):
    """Reference pixels from the picture's top left corner, y down, to units."""
    return (x - SIZE / 2) * U, (SIZE / 2 - y) * U


class Limb:
    """A frame of its own: `o` its origin (px, y down), `turn` where it points (radians,
    0 right, a quarter up), `k` its size. Points are (aside, ahead) in px; `flip` swaps
    left and right."""

    def __init__(self, o, turn, k=1.0, flip=False):
        self.o, self.turn, self.k, self.flip = o, turn, k, flip

    def __call__(self, aside, ahead):
        aside, ahead = aside * self.k, ahead * self.k
        if self.flip:
            aside = -aside
        c, s = math.cos(self.turn), math.sin(self.turn)
        x, y = at(*self.o)
        return x + (ahead * c + aside * s) * U, y + (ahead * s - aside * c) * U


def pod(x0, y0, x1, y1, width, z, high, material, blunt=2.6, taper=0.0, steps=14, glow=False):
    """A rounded plate along a line, as a finger's: flat-ended for a big `blunt`, its far
    end thinner by `taper` (0..1)."""
    dx, dy = x1 - x0, y1 - y0
    long_ = math.hypot(dx, dy)
    ux, uy = dx / long_, dy / long_
    rings, vertices, faces = 7, [], []
    for i in range(steps + 1):
        t = -1 + 2 * i / steps
        r = max(1 - abs(t) ** blunt, 0.0) ** (1 / blunt)
        half = width / 2 * r * (1 - taper * (t + 1) / 2)
        px, py = x0 + dx * (t + 1) / 2, y0 + dy * (t + 1) / 2
        for j in range(rings):
            a = math.pi * j / (rings - 1)
            aside = half * math.cos(a)
            vertices.append((px - uy * aside, py + ux * aside, z + high * r * math.sin(a)))
    for i in range(steps):
        for j in range(rings - 1):
            a = i * rings + j
            faces.append((a, a + rings, a + rings + 1, a + 1))
    return f.mesh(vertices, faces, material, smooth=True, glow=glow, name="pod")


# --- the dagger ------------------------------------------------------------------------


def dagger(m, stone):
    """Its point is the hot spot, (2, 2)."""
    d = Limb((2, 2), math.radians(-45))
    f.blade(*d(0, 33), *d(0, 0), 10.5 * U, 0.10, 0.035, m.blade, 0.10)
    # Its guard: two thorns and a boss with the stone.
    for side in (-1, 1):
        f.blade(*d(0, 33.5), *d(side * 11.5, 29.5), 5.4 * U, 0.12, 0.05, m.gold, 0.35)
    f.plate([d(*p) for p in ((0, 27.5), (-5.2, 33.5), (0, 39.5), (5.2, 33.5))][::-1], [], 0.20, 0.10, 0.015, m.gold)
    pod(*d(0, 30.2), *d(0, 36.8), 4.6 * U, 0.195, 0.035, stone, 2.0)
    for i in range(4):
        v = 39.5 + i * 2.9
        pod(*d(0, v), *d(0, v + 3.3), (4.9 - 0.25 * i) * U, 0.10, 0.035, m.iron, 3.0)
    pod(*d(0, 50.2), *d(0, 57.4), 6.8 * U, 0.12, 0.05, m.gold, 2.0)


def arrow(m, frame):
    dagger(m, m.pale)


def heal(m, frame):
    dagger(m, m.blue(0.35 + 0.95 * (0.5 - 0.5 * math.cos(math.tau * frame))))


# --- the gauntlet ----------------------------------------------------------------------


def finger(m, g, base, turn, lengths, width, z=0.10, bend=0.0, metal=None, band=True):
    """A finger's plates from `base` (aside, ahead), pointing `turn` degrees towards the
    thumb, each next one turned by `bend` more."""
    metal = metal or m.bright
    (u, v), a = base, math.radians(turn)
    joints = []
    for i, long_ in enumerate(lengths):
        u1, v1 = u - long_ * math.sin(a), v + long_ * math.cos(a)
        last = i == len(lengths) - 1
        # Each plate reaches a little under the one before it.
        back = 0.0 if i == 0 else 0.9
        pod(*g(u + back * math.sin(a), v - back * math.cos(a)), *g(u1, v1), width * (1 - 0.09 * i) * g.k * U,
            z - 0.008 * i, 0.022 * g.k * width / 3.6, metal, 2.3 if last else 4.0, 0.35 if last else 0.05)
        joints.append((u1, v1, a))
        u, v, a = u1, v1, a + math.radians(bend)
    if band and len(lengths) > 1:
        u, v, a = joints[0]
        pod(*g(u + 0.9 * math.sin(a), v - 0.9 * math.cos(a)), *g(u - 0.9 * math.sin(a), v + 0.9 * math.cos(a)),
            width * 1.12 * g.k * U, z + 0.004, 0.028 * g.k, m.gold, 6.0)
    return u, v


def cuff(m, g, metal=None):
    metal = metal or m.bright
    shape = [(-5.6, -3.0), (-9.4, -15.5), (9.4, -15.5), (5.6, -3.0)]
    f.plate([g(*p) for p in shape] if not g.flip else [g(*p) for p in shape[::-1]], [], 0.09, 0.12, 0.02, metal)
    f.rib([g(-9.2, -15.2), g(0, -16.4), g(9.2, -15.2)], 0.09, 2.6 * g.k * U, m.gold, round_=2)
    f.rib([g(-5.9, -4.2), g(0, -5.0), g(5.9, -4.2)], 0.10, 1.9 * g.k * U, m.gold, round_=2)
    f.blade(*g(0, -14.0), *g(0, -5.5), 3.4 * g.k * U, 0.09, 0.02, metal, 0.35)


def back(m, g, metal=None):
    """The back of the hand: three lames, the nearer over the farther."""
    metal = metal or m.bright
    for i, (v0, v1, half) in enumerate(((7.0, 14.0, 7.3), (2.2, 9.4, 7.1), (-3.6, 4.4, 6.3))):
        shape = [(-half * 0.93, v0), (half * 0.93, v0), (half, v1 - 1.6), (half * 0.55, v1), (-half * 0.55, v1), (-half, v1 - 1.6)]
        f.plate([g(*p) for p in (shape if not g.flip else shape[::-1])], [], 0.105 + 0.012 * i, 0.08, 0.012, metal)
        if i:
            for side in (-1, 1):
                x, y = g(side * half * 0.66, v0 + 2.0)
                f.plate(f.circle(x, y, 0.75 * g.k * U, 12), [], 0.135 + 0.012 * i, 0.03, 0.006, m.gold)


def hand(m, g, bends, metal=None, thumb=(52, -16)):
    """A whole one: `bends` is each finger's own turn and bend, from the index on."""
    cuff(m, g, metal)
    lengths = ((6.4, 4.8, 4.0), (7.2, 5.4, 4.3), (6.6, 4.9, 4.1), (5.0, 3.8, 3.4))
    for (turn, bend), long_, u in zip(bends, lengths, (-5.4, -1.8, 1.8, 5.3)):
        finger(m, g, (u, 12.6 - abs(u) * 0.18), turn, long_, 3.9, bend=bend, metal=metal)
    finger(m, g, (-5.8, 2.6), thumb[0], (6.6, 5.4), 4.3, 0.115, thumb[1], metal)
    back(m, g, metal)


OPEN = ((15, -3), (4, -2), (-8, 1), (-21, 3))


def select(m, frame):
    hand(m, Limb((26, 26), math.radians(135), 1.03), OPEN)


def take(m, frame):
    """It closes on a stone."""
    grip = 0.5 - 0.5 * math.cos(math.tau * frame)
    g = Limb((27, 27), math.radians(135), 1.03)
    hand(m, g, [(turn + 5 * grip * s, bend + 8 * grip * s) for turn, bend, s in
                ((38, -30, -1), (14, -14, -1), (-14, 14, 1), (-38, 30, 1))], thumb=(66 - 8 * grip, -44 - 10 * grip))
    x, y = g(0.4, 23.0)
    f.gem(x, y, 8.0 * U, 8.0 * U, 0.02, 0.05, m.stone)


def folded(m, g, us, metal=None, z=0.13):
    """Fingers bent under: only their first plates and knuckles show."""
    for u in us:
        pod(*g(u, 10.4), *g(u, 17.4), 4.1 * g.k * U, z - 0.02, 0.045, metal or m.bright, 3.0)
        pod(*g(u, 15.2), *g(u, 17.0), 4.4 * g.k * U, z - 0.012, 0.045, m.gold, 5.0)


def tongue(m, points, width, z, material):
    """A flame along `points`, widest near its foot."""
    n = len(points) - 1
    left, right = [], []
    for i, (x, y) in enumerate(points):
        x0, y0 = points[max(i - 1, 0)]
        x1, y1 = points[min(i + 1, n)]
        long_ = math.hypot(x1 - x0, y1 - y0) or 1e-6
        t = i / n
        half = width / 2 * min(t / 0.28, 1.0) ** 0.6 * (1 - t) ** 0.8 / 0.78 + 0.0004
        nx, ny = -(y1 - y0) / long_ * half, (x1 - x0) / long_ * half
        left.append((x + nx, y + ny))
        right.append((x - nx, y - ny))
    f.plate(right + left[::-1], [], z, 0.01, 0.0, material, glow=True)


def fire(m, g, path, frame, rng, count, tall):
    """Tongues licking up along `path` (aside, ahead) from behind it, a few before it; each
    lives its own way through the loop."""
    for i in range(count):
        t = (i + 0.5) / count
        life = (frame + rng.random()) % 1.0
        k = min(int(t * (len(path) - 1)), len(path) - 2)
        s = t * (len(path) - 1) - k
        (u0, v0), (u1, v1) = path[k], path[k + 1]
        side = (-1) ** i * (1.9 + 1.0 * rng.random())
        u, v = u0 + (u1 - u0) * s + side, v0 + (v1 - v0) * s - 2.0 + 4.0 * life
        swell = math.sin(math.pi * life)
        long_ = tall * (0.7 + 0.5 * rng.random()) * (0.3 + 0.7 * swell)
        wave = rng.random()
        def point(j, thin):
            r = j / 10
            sway = 1.3 * r * math.sin(math.tau * (frame + wave + r * 0.7))
            return g(u + side * 0.55 * r + sway, v + long_ * thin * r)
        wide = (4.6 * (0.45 + 0.55 * swell)) * g.k * U
        before = i % 4 == 0
        z = 0.19 if before else 0.03
        tongue(m, [point(j, 1.0) for j in range(11)], wide * (0.55 if before else 1.0), z, m.fire)
        tongue(m, [point(j, 0.62) for j in range(11)], wide * (0.26 if before else 0.5), z + 0.004, m.spark)


def cast(m, frame):
    g = Limb((32, 32), math.radians(135), 1.0)
    cuff(m, g)
    finger(m, g, (-5.0, 11.8), 4, (8.2, 6.2, 5.4), 4.3)
    folded(m, g, (-1.2, 2.4, 5.6))
    finger(m, g, (-5.8, 1.6), 38, (6.0, 4.6), 4.3, 0.135, -62)
    back(m, g)
    fire(m, g, [(-5.4, -3.0), (-5.6, 8.0), (-5.4, 18.0), (-6.4, 26.0)], frame, random.Random(5), 14, 9.0)


def barred(m, frame):
    """A dark fist: nothing to strike or cast at here."""
    g = Limb((24, 25), math.radians(112), 1.12)
    cuff(m, g, m.dull)
    shape = [(-7.6, -2.6), (7.4, -2.6), (8.2, 6.0), (7.6, 13.0), (-7.6, 13.0), (-8.2, 6.0)]
    f.plate([g(*p) for p in shape], [], 0.09, 0.10, 0.02, m.dull)
    for u in (-5.9, -2.0, 1.9, 5.7):
        pod(*g(u, 3.2), *g(u, 12.0), 4.3 * g.k * U, 0.08, 0.06, m.dull, 3.4)
        pod(*g(u, 10.4), *g(u, 17.6), 4.5 * g.k * U, 0.10, 0.06, m.dull, 2.6)
        x, y = g(u, 13.4)
        f.plate(f.circle(x, y, 0.8 * g.k * U, 12), [], 0.175, 0.03, 0.006, m.gold)
    pod(*g(-8.2, 0.4), *g(-3.6, 5.4), 4.8 * g.k * U, 0.14, 0.05, m.dull, 3.0)
    pod(*g(-4.6, 4.8), *g(3.4, 5.6), 4.4 * g.k * U, 0.15, 0.05, m.dull, 2.6, 0.2)


# --- what goes beside the dagger ---------------------------------------------------------


def wall(m, x, y, w, h, z, teeth):
    """A piece of a wall, (x, y) its foot's left end (px), with `teeth` merlons."""
    step = w / (teeth * 2 - 1)
    shape = [at(x, y), at(x + w, y), at(x + w, y - h)]
    for i in range(teeth * 2 - 1, 0, -1):
        low = h - 1.9 if i % 2 == 0 else h
        left = x + step * (i - 1)
        shape.append(at(left + step, y - low))
        shape.append(at(left, y - low))
    f.plate(shape, [], z, 0.10, 0.008, m.chalk)


def spire(m, x, y, w, h, roof, z):
    f.plate([at(x - w / 2, y), at(x + w / 2, y), at(x + w / 2, y - h), at(x - w / 2, y - h)], [], z, 0.10, 0.008, m.chalk)
    f.plate([at(x - w * 0.72, y - h + 0.3), at(x + w * 0.72, y - h + 0.3), at(x, y - h - roof)], [], z + 0.02, 0.10, 0.008, m.roof)


def town(m, k, x, y, z=0.05):
    def spot(dx, dy):
        return x + dx * k, y - dy * k
    for dx, w, h, roof in ((-7.5, 4.0, 9, 6), (7.5, 4.0, 8, 6), (-3.2, 3.6, 13, 7), (3.6, 3.8, 12, 7), (0.2, 4.4, 16.5, 8)):
        spire(m, *spot(dx, 0), w * k, h * k, roof * k, z - 0.02 * abs(dx) / 7.5)
    wall(m, *spot(-10, 0), 20 * k, 6.4 * k, z + 0.06, 6)
    f.plate(f.lancet(at(*spot(0, 0))[0], at(*spot(0, 0))[1], 3.6 * k * U, 4.8 * k * U), [], z + 0.075, 0.03, 0.004, m.pit)


def view(m, frame):
    """A town under a magnifying glass, a glint going over the lens."""
    cx, cy, r = 45, 44, 13.5
    x, y = at(cx, cy)
    f.plate(f.circle(x, y, r * U), [], 0.0, 0.04, 0.0, m.lens)
    town(m, 0.92, cx, cy + 8.0)
    f.rib(f.circle(x, y, r * U), 0.22, 3.0 * U, m.gold, closed=True, round_=3)
    a = math.radians(-45)
    p = [(cx + d * math.cos(a), cy - d * math.sin(a)) for d in (r + 0.8, r + 4.2, r + 11.0)]
    f.rib([at(*p[0]), at(*p[1])], 0.20, 3.4 * U, m.gold, round_=3)
    pod(*at(*p[1]), *at(*p[2]), 5.2 * U, 0.18, 0.05, m.wood, 3.6)
    glint = math.radians(140 + 360 * frame)
    arc = [at(cx + (r - 3.4) * math.cos(glint + i * 0.09), cy - (r - 3.4) * math.sin(glint + i * 0.09)) for i in range(-4, 5)]
    f.rib(arc, 0.24, 1.5 * U, m.shine, round_=2)


def enter(m, frame):
    """A gatehouse whose bridge comes down and goes up again."""
    x, y = 45, 53
    wall(m, x - 17, y, 34, 11, 0.02, 8)
    for side in (-1, 1):
        wall(m, x + side * 13 - 4, y + 0.6, 8, 21, 0.06, 3)
        px, py = at(x + side * 13, y - 13.5)
        f.plate(f.lancet(px, py, 1.9 * U, 4.6 * U), [], 0.075, 0.03, 0.003, m.pit)
    wall(m, x - 8, y, 16, 18, 0.10, 4)
    gx, gy = at(x, y)
    f.plate(f.lancet(gx, gy, 10.4 * U, 13.4 * U), [], 0.12, 0.04, 0.006, m.pit)
    down = 0.5 - 0.5 * math.cos(math.tau * frame)
    # Up it closes the gate; down it lies before it, seen from above and before.
    top = y - 11.5 * math.cos(down * math.pi * 0.86)
    wide = 4.4 + 1.5 * down
    deck = [at(x - 4.6, y), at(x + 4.6, y), at(x + wide, top), at(x - wide, top)]
    f.plate(deck if top < y else deck[::-1], [], 0.17, 0.05, 0.006, m.wood)
    for u in (-0.36, 0.0, 0.36):
        f.rib([at(x + u * 9.2, y), at(x + u * 2 * wide, top)], 0.175, 0.7 * U, m.iron)
    for side in (-1, 1):
        f.rib([at(x + side * 4.7, y - 11), at(x + side * wide, top)], 0.20, 1.1 * U, m.gold, round_=1)


def visit(m, frame):
    """A purse, and coins falling into it."""
    x, y = 45, 60
    body = [(-4.2, 15.5), (-8.5, 12), (-12.2, 6.4), (-11.0, 1.6), (-6.0, -0.6), (0, -1.0),
            (6.0, -0.6), (11.0, 1.6), (12.2, 6.4), (8.5, 12), (4.2, 15.5)]
    swell = 0.5 * max(math.cos(math.tau * (frame * 2 % 1.0)), 0.0)
    rings, vertices, faces = 9, [], []
    for i in range(rings):
        k = math.cos(math.pi / 2 * i / rings)
        for px, py in body:
            x_, y_ = at(x + px * k, y - 7 - (py - 7 - (swell if py < 7 else 0)) * k)
            vertices.append((x_, y_, 0.02 + 0.13 * math.sin(math.pi / 2 * i / rings)))
    n = len(body)
    for i in range(rings - 1):
        for j in range(n):
            a, b = i * n + j, i * n + (j + 1) % n
            faces.append((a, a + n, b + n, b)[::-1])
    faces.append(tuple(range((rings - 1) * n, rings * n)))
    f.mesh(vertices, faces, m.leather, smooth=True, name="purse")
    # Its neck: a frill over the cord.
    for i in range(5):
        u = (i - 2) * 2.3
        pod(*at(x + u * 0.62, y - 14.6), *at(x + u * 1.25, y - 20.6), 3.4 * U, 0.11, 0.03, m.leather, 2.4)
    f.rib([at(x - 4.8, y - 15.2), at(x, y - 14.4), at(x + 4.8, y - 15.2)], 0.16, 2.0 * U, m.gold, round_=2)
    for i in range(2):
        fall = (frame + i / 2) % 1.0
        # (It falls faster and faster, and is gone in the purse's mouth.)
        height = 21.5 + 20.0 * (1 - fall * fall)
        lean = math.radians(35 + 200 * fall + 90 * i)
        wide = 3.4 * max(abs(math.cos(lean)), 0.28)
        shape = [at(x + 1.6 * (i - 0.5) * (1 - fall) * 3 + wide * math.cos(a), y - height + 3.4 * math.sin(a))
                 for a in (math.tau * n / 24 for n in range(24))]
        f.plate(shape, [], 0.09, 0.03, 0.008, m.coin)


# --- the others ----------------------------------------------------------------------------


def negotiate(m, frame):
    """A scroll with a short sword across it."""
    s = Limb((25, 27), math.radians(20))
    f.plate([s(*p) for p in ((-6.2, -19), (6.2, -19), (6.2, 19), (-6.2, 19))][::-1], [], 0.05, 0.05, 0.006, m.parchment)
    for side in (-1, 1):
        pod(*s(side * 5.6, -20.5), *s(side * 5.6, 20.5), 5.6 * U, 0.05, 0.05, m.parchment, 9.0)
        for end in (-1, 1):
            pod(*s(side * 5.6, end * 20.0), *s(side * 5.6, end * 23.4), 3.6 * U, 0.05, 0.04, m.gold, 3.0)
    pod(*s(-9.0, 0), *s(9.0, 0), 5.0 * U, 0.09, 0.03, m.cloth, 9.0)
    d = Limb((25, 3), math.radians(-90))
    f.blade(*d(0, 34), *d(0, 0), 7.4 * U, 0.17, 0.03, m.blade, 0.10)
    for side in (-1, 1):
        f.blade(*d(0, 34.5), *d(side * 9.5, 33.0), 4.6 * U, 0.19, 0.04, m.gold, 0.35)
    pod(*d(0, 35), *d(0, 44), 4.4 * U, 0.17, 0.04, m.iron, 4.0)
    pod(*d(0, 43), *d(0, 49), 6.2 * U, 0.17, 0.05, m.gold, 2.0)


def wait(m, frame):
    """An hourglass: its sand runs down, then it turns over."""
    runs = min(frame / 0.75, 1.0)
    over = max(frame - 0.75, 0.0) / 0.25
    over = over * over * (3 - 2 * over)
    g = Limb((24, 27), math.radians(90) + math.pi * over)
    glass = []
    for i in range(33):
        v = -15 + 30 * i / 32
        glass.append((2.0 + 8.2 * (1 - (1 - min(abs(v) / 13.0, 1.0)) ** 2.2) ** 1.4, v))
    outline = [(u, v) for u, v in glass] + [(-u, v) for u, v in reversed(glass)]
    f.plate([g(*p) for p in outline], [], 0.05, 0.05, 0.01, m.glass)

    def sand(low, high, inset=1.3):
        side = [(max(u - inset, 0.5), v) for u, v in glass if low <= v <= high]
        if len(side) > 1:
            f.plate([g(*p) for p in side + [(-u, v) for u, v in reversed(side)]], [], 0.085, 0.05, 0.01, m.sand)
    # What has run down lies below (`-15`), the rest over the neck.
    sand(-14.4, -14.0 + 9.0 * runs ** 0.7)
    sand(0.8, 10.0 * (1 - runs) ** 0.7)
    if 0.0 < runs < 1.0:
        f.rib([g(0, 2), g(0, -13)], 0.09, 1.2 * U, m.sand)
    for end in (-1, 1):
        pod(*g(-12.6, end * 17.0), *g(12.6, end * 17.0), 5.4 * U, 0.06, 0.07, m.gold, 6.0)
        pod(*g(-9.6, end * 20.0), *g(9.6, end * 20.0), 3.4 * U, 0.05, 0.05, m.gold, 6.0)
        f.rib([g(end * 11.0, -15.5), g(end * 11.0, 15.5)], 0.07, 2.6 * U, m.wood, round_=3)
    f.rib([g(-6.4, 11.5), g(-5.6, 7.0), g(-3.6, 3.4)], 0.11, 1.1 * U, m.shine, round_=2)


POINTERS = {
    "arrow": (arrow, 1),
    "select": (select, 1),
    "take": (take, 10),
    "cast": (cast, 12),
    "barred": (barred, 1),
    "heal": (heal, 12),
    "heal_barred": (arrow, 0),  # (the dagger as it is)
    "negotiate": (negotiate, 1),
    "wait": (wait, 24),
    # These go over the dagger.
    "view": (view, 16),
    "enter": (enter, 16),
    "visit": (visit, 12),
}


# What burns in some of them shines about itself.
HALOS = {"cast": (0.36, 0.16, 0.98), "heal": (0.16, 0.42, 1.0)}


def metals():
    m = f.clear()
    m.bright = f.metal("bright", (0.40, 0.41, 0.44), (0.66, 0.67, 0.71), (0.97, 0.97, 1.0), rough=(0.22, 0.38), hammered=0.05)
    m.blade = f.metal("blade", (0.66, 0.68, 0.72), (0.86, 0.88, 0.92), (1.0, 1.0, 1.0), rough=(0.30, 0.42), hammered=0.02)
    m.dull = f.metal("dull", (0.035, 0.035, 0.040), (0.095, 0.095, 0.105), (0.36, 0.36, 0.40), rough=(0.34, 0.5), hammered=0.1)
    m.gold = f.metal("ring", (0.20, 0.11, 0.035), (0.52, 0.31, 0.10), (0.98, 0.70, 0.32), rough=(0.24, 0.4), hammered=0.05)
    m.coin = f.metal("coin", (0.55, 0.55, 0.57), (0.75, 0.75, 0.78), (1.0, 1.0, 1.0), rough=(0.2, 0.3), hammered=0.02)
    m.pale = f.crystal("pale", (0.72, 0.68, 0.58), 0.10)
    m.blue = lambda strength: f.crystal("blue", (0.010, 0.10, 0.95), strength)
    m.stone = f.crystal("amber", (0.95, 0.20, 0.015), 0.35)
    m.chalk = f.matte("chalk", (0.42, 0.39, 0.34), (0.74, 0.70, 0.62), bump=0.2)
    m.roof = f.matte("roof", (0.055, 0.075, 0.13), (0.12, 0.16, 0.25), bump=0.2)
    m.wood = f.matte("wood", (0.075, 0.032, 0.012), (0.19, 0.085, 0.032), bump=0.3)
    m.leather = f.matte("leather", (0.17, 0.065, 0.020), (0.36, 0.155, 0.050), bump=0.15)
    m.parchment = f.matte("page", (0.52, 0.43, 0.28), (0.80, 0.70, 0.50), scale=2.0, bump=0.1)
    m.cloth = f.matte("ribbon", (0.20, 0.008, 0.012), (0.42, 0.020, 0.028), bump=0.1)
    m.sand = f.matte("sand", (0.62, 0.42, 0.16), (0.86, 0.64, 0.30), bump=0.1)
    m.glass = f.crystal("glass", (0.10, 0.14, 0.18))
    m.lens = f.matte("lens", (0.10, 0.17, 0.24), (0.16, 0.26, 0.35), bump=0.0)
    m.fire = f.lamp("fire", (0.26, 0.05, 1.0), 2.4)
    m.spark = f.lamp("spark", (0.66, 0.42, 1.0), 2.6)
    m.shine = f.lamp("shine", (0.9, 0.95, 1.0), 2.0)
    return m


# --- into one row --------------------------------------------------------------------------


def read(path):
    """Straight colours, 0..1, the upper row first."""
    image = bpy.data.images.load(path)
    image.colorspace_settings.name = "Non-Color"
    image.alpha_mode = "CHANNEL_PACKED"
    values = np.empty(image.size[0] * image.size[1] * 4, np.float32)
    image.pixels.foreach_get(values)
    values = values.reshape(image.size[1], image.size[0], 4)[::-1]
    bpy.data.images.remove(image)
    return values


def widened(share, r):
    """`share` grown by `r` pixels each way."""
    out = share.copy()
    reach = math.ceil(r)
    padded = np.pad(share, reach + 1)
    h, w = share.shape
    for dy in range(-reach, reach + 1):
        for dx in range(-reach, reach + 1):
            fade = np.clip(r + 0.5 - math.hypot(dx, dy), 0, 1)
            if fade > 0:
                y, x = reach + 1 + dy, reach + 1 + dx
                out = np.maximum(out, padded[y:y + h, x:x + w] * fade)
    return out


def blurred(share, r):
    reach = int(r * 3)
    kernel = np.exp(-0.5 * (np.arange(-reach, reach + 1) / r) ** 2)
    kernel /= kernel.sum()
    for axis in (0, 1):
        share = np.apply_along_axis(lambda line: np.convolve(line, kernel, "same"), axis, share)
    return share


def finished(picture, halo):
    """A dark edge all round, so that it shows on any ground, and `halo` (a colour) about
    what burns."""
    color, share = picture[..., :3], picture[..., 3]
    under = widened(share, 1.0 * SCALE) * 0.88
    rgb, a = np.array((0.035, 0.030, 0.035)) * under[..., None], under
    if halo:
        burns = np.clip((color[..., 2] - color[..., 1]) * 2.4 - 0.25, 0, 1) * share
        glow = np.clip(blurred(burns, 2.6 * SCALE) * 1.5, 0, 0.75)
        rgb = np.array(halo) * glow[..., None] + rgb * (1 - glow[..., None])
        a = glow + a * (1 - glow)
    rgb = color * share[..., None] + rgb * (1 - share[..., None])
    a = share + a * (1 - share)
    rgb = np.where(a[..., None] > 0, rgb / np.maximum(a[..., None], 1e-6), 0)
    return np.dstack((rgb, a))


def write(row, path):
    h, w, _ = row.shape
    image = bpy.data.images.new("row", w, h, alpha=True)
    image.colorspace_settings.name = "Non-Color"
    image.alpha_mode = "CHANNEL_PACKED"
    image.pixels.foreach_set((np.rint(np.clip(row, 0, 1) * 255) / 255).astype(np.float32)[::-1].ravel())
    image.update()
    image.file_format = "WEBP" if path.endswith("webp") else "PNG"
    image.save(filepath=path, quality=100)


def main():
    arguments = sys.argv[sys.argv.index("--") + 1:]
    out = f.folder(os.path.abspath(arguments[0]))
    quick = "quick" in arguments
    wanted = [name for name in arguments[1:] if name != "quick"] or list(POINTERS)
    for name in wanted:
        draw, frames = POINTERS[name]
        if not frames:
            continue
        shown = [0, frames // 3, 2 * frames // 3] if quick and frames > 3 else range(frames)
        row = []
        for index in shown:
            m = metals()
            draw(m, index / frames)
            f.light(sky=1.15)
            f.camera(SIZE, SIZE, SCALE)
            path = os.path.join(out, "_frame.png")
            f.shoot(path, 24 if quick else 64)
            row.append(finished(read(path), HALOS.get(name)))
            os.remove(path)
        write(np.hstack(row), os.path.join(out, name + (".png" if quick else ".webp")))
        print("DREW", name, len(row))


main()
