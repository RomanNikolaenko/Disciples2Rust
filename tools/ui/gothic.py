"""Draws the interface's gothic pieces (assets/ui/gothic). Run from the repository root:

    blender -b --factory-startup --python tools/ui/gothic.py -- OUT [piece ...] [quick]

See README.md beside this file. Sizes are reference pixels of the 1920x1080 layout; `at`
turns a piece's own corner-based pixels (y down) into units."""

import math
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import forge as f  # noqa: E402
import guardian  # noqa: E402
import scroll  # noqa: E402
import title  # noqa: E402

U = 0.01


def placer(w, h):
    """Pixels from the piece's top left corner to units about its middle."""
    return lambda x, y: ((x - w / 2) * U, (h / 2 - y) * U)


def box(at, x, y, w, h, cut=0.0, grow=0.0):
    cx, cy = at(x + w / 2, y + h / 2)
    return f.rect(cx, cy, w * U + 2 * grow, h * U + 2 * grow, cut)


def thorn(m, at, x0, y0, x1, y1, width, z=0.05, high=0.07, belly=0.25, metal=None):
    f.blade(*at(x0, y0), *at(x1, y1), width * U, z, high, metal or m.steel, belly)


def boss(m, x, y, r, z, tips=4, turn=0.0):
    """A gold star with a dark stone in it."""
    f.plate(f.star(x, y, r, r * 0.55, tips, turn), [], z + 0.05, 0.12, 0.02, m.gold)
    f.gem(x, y, r * 0.86, r * 1.12, z + 0.04, 0.06, m.stone)


def mount(m, x, y, r, z):
    """The setting of a stone the game draws itself."""
    f.plate(f.star(x, y, r, r * 0.62, 4), [], z + 0.05, 0.12, 0.025, m.gold)
    f.plate(f.star(x, y, r * 0.66, r * 0.44, 4), [], z + 0.07, 0.10, 0.01, m.pit)


def line(m, points, z=0.05, width=0.022):
    """A thread of gold."""
    f.rib(points, z, width, m.gold, closed=True, round_=2)


# --- pieces ---------------------------------------------------------------------------


def card(m, w, h):
    """A fighter's frame: a window over a socket for its health."""
    W, H = w * U, h * U
    window = f.rect(0, 0.135, W - 0.12, H - 0.39, 0.02)
    socket = f.rect(0, -H / 2 + 0.165, W - 0.12, 0.23, 0.02)
    f.plate(f.rect(0, 0, W, H, 0.03), [window, socket], 0.0, 0.12, 0.028, m.iron)
    f.plate(f.rect(0, 0.135, W - 0.075, H - 0.345, 0.03), [f.rect(0, 0.135, W - 0.115, H - 0.385, 0.02)],
            0.03, 0.06, 0.010, m.silver, True)
    for sx in (-1, 1):
        for sy in (-1, 1):
            f.blade(sx * (W / 2 - 0.02), sy * (H / 2 - 0.02), sx * (W / 2 - 0.17), sy * (H / 2 - 0.17), 0.09, 0.04, 0.05, m.gold)


def gem(m, w, h):
    """A gold stone in its setting."""
    x, y = placer(w, h)(24, 24)
    color = (0.90, 0.30, 0.015)
    f.plate(f.star(x, y, 0.225, 0.15, 4), [], 0.05, 0.10, 0.02, m.gold)
    f.gem(x, y, 0.27, 0.35, 0.05, 0.09, f.crystal("gem", color, 0.35), 6)
    f.gem(x, y, 0.13, 0.17, 0.11, 0.03, f.crystal("heart", tuple(0.12 + c * 0.88 for c in color), 1.1), 4)


def portrait(m, w, h):
    """The square frame of a portrait, thorns wound round it."""
    out, clear, middle = 1.22, 1.04, 1.13
    f.plate(f.rect(0, 0, 2 * out, 2 * out, 0.05), [f.rect(0, 0, 2 * clear, 2 * clear, 0.02)], 0.06, 0.26, 0.06, m.iron)
    for half in (out - 0.015, clear + 0.025):
        line(m, f.rect(0, 0, 2 * half, 2 * half, 0.03), 0.10, 0.028)
    rng = random.Random(8)
    for quarter in range(4):
        a = math.tau * quarter / 4
        # `along` a side from its middle, `away` from the frame's.
        def p(along, away):
            return away * math.cos(a) - along * math.sin(a), away * math.sin(a) + along * math.cos(a)
        for i in range(11):
            t = -0.95 + 0.19 * i
            f.blade(*p(t, 1.06), *p(t, 1.17), 0.05, 0.075, 0.02, m.vine, 0.5)
        for i in range(8):
            t = -0.91 + 0.26 * i
            turn = 1 if i % 2 else -1
            f.tendril(*p(t, middle), a + 1.25 * turn, 0.80, 0.62 * turn, 0.060, m.vine, rng, 0.05, 1, 1.0)
        for t in (-0.56, 0.56):
            f.blade(*p(t, middle), *p(t, 1.36), 0.11, 0.10, 0.07, m.steel, 0.3)
        f.blade(*p(0, 1.09), *p(0, 1.46), 0.17, 0.11, 0.10, m.gold, 0.32)
        f.blade(*p(0, 1.09), *p(0, 0.95), 0.12, 0.11, 0.07, m.gold, 0.35)
        mount(m, *p(0, middle), 0.19, 0.15)
        # The corner after it.
        f.blade(*p(1.08, 1.08), *p(1.40, 1.40), 0.19, 0.11, 0.10, m.gold, 0.32)
        f.blade(*p(1.08, 1.08), *p(0.94, 0.94), 0.13, 0.11, 0.07, m.gold, 0.35)
        mount(m, *p(middle, middle), 0.21, 0.16)


def quill(m, w, h):
    """What a name is changed with."""
    # From the nib up along the shaft; `side` of it.
    def p(up, side=0.0):
        a = math.radians(52)
        x, y = -0.30 + up * math.cos(a), -0.38 + up * math.sin(a)
        return x - side * math.sin(a), y + side * math.cos(a)
    left = [(0.24, 0.0), (0.30, 0.09), (0.42, 0.135), (0.46, 0.09), (0.50, 0.15), (0.66, 0.15), (0.80, 0.11), (0.98, 0.0)]
    right = [(0.84, -0.07), (0.70, -0.10), (0.66, -0.05), (0.60, -0.11), (0.44, -0.10), (0.32, -0.06)]
    f.plate([p(*one) for one in left + right], [], 0.0, 0.08, 0.02, m.gold)
    f.blade(*p(0.0), *p(0.94), 0.05, 0.05, 0.04, m.steel, 0.2)


def corner(m, at, x, y, sx, sy):
    """A panel's corner: thorns crossing over a stone. `sx`, `sy` point into the panel."""
    cx, cy = at(x, y)
    f.plate(f.foil(cx + sx * 0.30, cy - sy * 0.30, 0.27, 4, math.pi / 4),
            [f.foil(cx + sx * 0.30, cy - sy * 0.30, 0.205, 4, math.pi / 4)], 0.10, 0.12, 0.018, m.steel)
    f.plate(f.foil(cx + sx * 0.30, cy - sy * 0.30, 0.205, 4, math.pi / 4), [], 0.03, 0.04, 0.005, m.pit)
    for dx, dy, long_ in ((sx, 0, 98), (0, sy, 98)):
        thorn(m, at, x + sx * 8 + dx * 26, y + sy * 8 + dy * 26, x + sx * 8 + dx * long_, y + sy * 8 + dy * long_, 17, 0.10, 0.07, 0.18)
    thorn(m, at, x + sx * 34, y + sy * 34, x + sx * 72, y + sy * 72, 17, 0.12, 0.08, 0.2)
    thorn(m, at, x + sx * 14, y + sy * 14, x - sx * 14, y - sy * 14, 20, 0.12, 0.09, 0.3)
    boss(m, cx + sx * 0.30, cy - sy * 0.30, 0.155, 0.10)


def border(m, at, x, y, w, h, fill, holes=()):
    """A panel's edge: iron outside, a bright line, iron within; its floor may have holes."""
    f.plate(box(at, x, y, w, h, 0.10), [box(at, x + 20, y + 20, w - 40, h - 40, 0.06)], 0.08, 0.22, 0.045, m.iron)
    f.plate(box(at, x + 8, y + 8, w - 16, h - 16, 0.08), [box(at, x + 10.5, y + 10.5, w - 21, h - 21, 0.07)],
            0.10, 0.06, 0.01, m.gold)
    f.rib(box(at, x + 21, y + 21, w - 42, h - 42, 0.06), 0.06, 0.05, m.steel, closed=True)
    f.plate(box(at, x + 18, y + 18, w - 36, h - 36, 0.05), holes, -0.06, 0.06, 0.005, fill)


def panel(m, w, h):
    at = placer(w, h)
    edge = 16
    border(m, at, edge, edge, w - 2 * edge, h - 2 * edge, m.slate)
    for x, sx in ((edge, 1), (w - edge, -1)):
        for y, sy in ((edge, 1), (h - edge, -1)):
            corner(m, at, x, y, sx, sy)


def crest(m, w, h):
    """Over the middle of a panel's edge."""
    at = placer(w, h)
    x, y = w / 2, h - 34
    cx, cy = at(x, y)
    for side in (-1, 1):
        thorn(m, at, x + side * 10, y, x + side * 118, y, 24, 0.10, 0.09, 0.15)
        thorn(m, at, x + side * 14, y - 3, x + side * 74, y - 26, 18, 0.08, 0.08, 0.22)
        thorn(m, at, x + side * 8, y - 6, x + side * 34, y - 46, 17, 0.09, 0.08, 0.25)
        thorn(m, at, x + side * 10, y + 4, x + side * 40, y + 24, 14, 0.08, 0.06, 0.25)
    thorn(m, at, x, y, x, y - 72, 24, 0.12, 0.11, 0.2)
    thorn(m, at, x, y, x, y + 32, 18, 0.10, 0.08, 0.25)
    f.plate(f.foil(cx, cy, 0.24), [f.foil(cx, cy, 0.18)], 0.18, 0.14, 0.02, m.steel)
    f.plate(f.foil(cx, cy, 0.20), [], 0.12, 0.1, 0.01, m.iron)
    boss(m, cx, cy, 0.17, 0.14)


# The orders, in the atlas's order: row by row, three a row. Pale signs in dark outlines,
# as on the owner's mockup.

def _grown(shape, by):
    """A polygon with its edges moved `by` outwards."""
    area = sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(shape, shape[1:] + shape[:1]))
    side = 1 if area > 0 else -1
    out = []
    for before, at, after in zip(shape[-1:] + shape[:-1], shape, shape[1:] + shape[:1]):
        ways = []
        for a, b in ((before, at), (at, after)):
            dx, dy = b[0] - a[0], b[1] - a[1]
            long_ = math.hypot(dx, dy) or 1.0
            ways.append((side * dy / long_, -side * dx / long_))
        nx, ny = ways[0][0] + ways[1][0], ways[0][1] + ways[1][1]
        # A sharp point goes no farther than twice the way.
        k = by / max(1.0 + ways[0][0] * ways[1][0] + ways[0][1] * ways[1][1], 0.5)
        out.append((at[0] + nx * k, at[1] + ny * k))
    return out


def _sign(m, x, y, z, *shapes):
    """Pale shapes, each in a dark outline, that light up; those of `shapes` that are
    `("dark", shape)` are cuts in them."""
    for shape in shapes:
        dark = shape[0] == "dark"
        shape = [(x + px, y + py) for px, py in (shape[1] if dark else shape)]
        if dark:
            f.plate(shape, [], z + 0.075, 0.03, 0.004, m.pit)
        else:
            f.plate(_grown(shape, 0.028), [], z + 0.03, 0.05, 0.010, m.pit)
            f.plate(shape, [], z + 0.06, 0.05, 0.012, m.ivory, glow=True)


def _defend(m, x, y, z):
    # A shield: its rim, its field parted by a cross.
    def shape(k):
        side = [(0.225, 0.215), (0.22, 0.02), (0.165, -0.14), (0.09, -0.235)]
        return [(k * px, k * py + 0.01) for px, py in
                [(0.0, -0.30)] + side[::-1] + [(0.11, 0.24), (0.0, 0.275), (-0.11, 0.24)]
                + [(-px, py) for px, py in side]]
    cross = [(-0.022, 0.20), (-0.022, 0.075), (-0.155, 0.075), (-0.155, 0.031), (-0.022, 0.031), (-0.022, -0.215),
             (0.022, -0.215), (0.022, 0.031), (0.155, 0.031), (0.155, 0.075), (0.022, 0.075), (0.022, 0.20)]
    _sign(m, x, y, z, shape(1.0), ("dark", shape(0.80)))
    f.plate([(x + px, y + py) for px, py in cross], [], z + 0.10, 0.05, 0.010, m.ivory, glow=True)


def _wait(m, x, y, z):
    glass = [(-0.13, 0.185), (0.13, 0.185), (0.11, 0.10), (0.025, 0.0), (0.11, -0.10), (0.13, -0.185),
             (-0.13, -0.185), (-0.11, -0.10), (-0.025, 0.0), (-0.11, 0.10)]
    caps = [[(-0.17, s * 0.245), (0.17, s * 0.245), (0.17, s * 0.20), (-0.17, s * 0.20)][::s] for s in (1, -1)]
    _sign(m, x, y, z, glass, *caps, ("dark", [(-0.075, -0.165), (0.075, -0.165), (0.0, -0.07)]),
          ("dark", [(-0.06, 0.085), (0.0, 0.02), (0.06, 0.085)]))


def _retreat(m, x, y, z):
    # A torn banner.
    pole = [(-0.185, 0.27), (-0.185, -0.28), (-0.145, -0.28), (-0.145, 0.27)]
    cloth = [(-0.125, 0.22), (-0.02, 0.165), (0.08, 0.205), (0.235, 0.17), (0.175, 0.06), (0.225, -0.08),
             (0.12, -0.03), (0.055, -0.115), (-0.02, -0.02), (-0.125, -0.06)]
    _sign(m, x, y, z, pole, cloth)


def _auto(m, x, y, z):
    # Two swords crossed.
    for turn in (-0.75, 0.75):
        c, s = math.cos(turn), math.sin(turn)

        def at(shape):
            return [(px * c - py * s, px * s + py * c) for px, py in shape]
        _sign(m, x, y, z + (0.05 if turn > 0 else 0.0),
              at([(-0.032, 0.24), (-0.032, -0.13), (0.032, -0.13), (0.032, 0.24), (0.0, 0.32)]),
              at([(-0.105, -0.13), (-0.105, -0.17), (0.105, -0.17), (0.105, -0.13)]),
              at([(-0.024, -0.17), (-0.024, -0.29), (0.024, -0.29), (0.024, -0.17)]))


def _manual(m, x, y, z):
    # A gauntlet.
    cuff = [(-0.12, -0.27), (0.11, -0.27), (0.135, -0.16), (-0.145, -0.16)]
    palm = [(-0.11, -0.125), (0.10, -0.125), (0.13, 0.04), (-0.13, 0.04)]
    thumb = [(0.15, -0.07), (0.24, 0.05), (0.215, 0.10), (0.15, 0.04)]
    fingers = [[(a, 0.075), (a + 0.05, 0.075), (a + 0.05, top), (a, top)]
               for a, top in ((-0.13, 0.20), (-0.062, 0.27), (0.006, 0.255), (0.074, 0.19))]
    _sign(m, x, y, z, cuff, palm, thumb, *fingers)


ORDERS = [_defend, _wait, _retreat, _auto, _manual]


def orders(m, w, h):
    at = placer(w, h)
    m.ivory = f.matte("ivory", (0.50, 0.50, 0.44), (0.86, 0.85, 0.78), scale=2.0, bump=0.2, fine=12.0)
    m.disc = f.matte("disc", (0.20, 0.20, 0.165), (0.47, 0.47, 0.41), scale=2.0, bump=0.3, fine=12.0)
    for index, icon in enumerate(ORDERS):
        x, y = at(50 + 100 * (index % 3), 50 + 100 * (index // 3))
        f.plate(f.circle(x, y, 0.485), [f.circle(x, y, 0.435)], 0.05, 0.16, 0.03, m.pit)
        f.plate(f.circle(x, y, 0.445), [], 0.0, 0.08, 0.02, m.disc)
        icon(m, x, y, 0.005)


# --- the foot of the battle's frame -----------------------------------------------------

# Where its stones are, and what the scrolls between them reach to at each side of the hub.
FOOT_STONES = (381.8, 468.3, 640.6, 1284.5, 1457.0, 1543.5)
FOOT_SCROLLS = ((270, 860), (1060, 1650))


def _amber(m, x, y, r):
    """A stone in a lozenge of iron."""
    def lozenge(r):
        return [(x + r, y), (x, y + r), (x - r, y), (x, y - r)]
    f.plate(lozenge(r * 1.08), [], 0.05, 0.10, 0.02, m.pit)
    f.plate(lozenge(r), [lozenge(r * 0.80)], 0.14, 0.12, 0.018, m.steel)
    f.plate(lozenge(r * 0.74), [lozenge(r * 0.60)], 0.11, 0.08, 0.012, m.iron)
    table = r * 0.20
    rim, top = lozenge(r * 0.60), lozenge(table)
    f.mesh([(*p, 0.07) for p in rim] + [(*p, 0.20) for p in top],
           [(i, (i + 1) % 4, 4 + (i + 1) % 4, 4 + i) for i in range(4)] + [(4, 5, 6, 7)], m.amber, name="amber")


def _scrolls(m, at, x0, x1, y, high, count, rng):
    """A thorny stem that waves from `x0` to `x1`, a shoot curled up in each of its bends."""
    step = (x1 - x0) / count
    stem = [(x0 + (x1 - x0) * i / 160, y + high * 0.62 * math.sin(math.pi * count * i / 160)) for i in range(161)]
    f.rib([at(*p) for p in stem], 0.03, 0.058, m.forged, round_=2)
    for bend in range(count):
        side = 1 if bend % 2 == 0 else -1
        # The shoot leaves the stem where it bends and goes on turning, ever tighter.
        r0 = high * 0.82
        cx, cy = x0 + step * (bend + 0.5), y + side * (high * 0.62 - r0)
        curl = []
        for i in range(64):
            t = i / 63
            r, a = r0 * (1 - 0.82 * t), math.tau * 1.55 * t
            curl.append((cx + r * math.sin(a), cy + side * r * math.cos(a)))
        f.rib([at(*p) for p in curl], 0.05, 0.050, m.forged, round_=2, taper=0.4)
        f.plate(f.circle(*at(*curl[-1]), 0.028, 16), [], 0.09, 0.06, 0.014, m.forged)
        # Thorns on the stem.
        for along in (0.22, 0.78):
            i = round((bend + along) / count * 160)
            (ax, ay), (bx, by) = stem[max(i - 1, 0)], stem[min(i + 1, 160)]
            nx, ny = (by - ay), -(bx - ax)
            long_ = math.hypot(nx, ny)
            reach = rng.uniform(6.0, 8.5) * (1 if along < 0.5 else -1) * side
            px, py = stem[i]
            thorn(m, at, px, py, px + nx / long_ * reach + 2.0, py + ny / long_ * reach, 4.4, 0.04, 0.04, metal=m.forged)


def foot(m, w, h):
    """The beam under the battle's window: a braid of thorns, scrolls between the stones,
    and a carved moulding (see examples/cut_battle_window.rs)."""
    at = placer(w, h)
    rng = random.Random(11)
    m.amber = f.crystal("amber", (0.95, 0.46, 0.08), 0.22)
    m.forged = f.metal("forged", (0.13, 0.13, 0.125), (0.27, 0.265, 0.25), (0.68, 0.66, 0.60), rough=(0.34, 0.55))
    m.carved = f.matte("carved", (0.10, 0.10, 0.09), (0.24, 0.235, 0.21), scale=3.0, bump=0.3, fine=14.0, crevice=0.10)
    f.plate(f.rect(0, 0, w * U + 0.4, h * U + 0.4), [], -0.16, 0.05, 0.01, m.wall)
    left, right = -10.0, w + 10.0

    def rail(y, width, z=0.06, material=None):
        f.rib([at(left, y), at(right, y)], z, width * U, material or m.iron)
    # The braid: two stems that cross, with thorns at their bends.
    period, reach = 46.0, 4.4
    for turn in (0, 1):
        steps = int(w / 2)
        stem = [(left + (right - left) * i / steps, 0.0) for i in range(steps + 1)]
        stem = [(x, 13.0 + (reach if turn else -reach) * math.sin(math.tau * x / period)) for x, _ in stem]
        f.rib([at(*p) for p in stem], 0.02 + 0.02 * turn, 0.052, m.forged, round_=2)
    for bend in range(int(w / period * 2) + 1):
        x = period / 2 * (bend + 0.5)
        for side in (-1, 1):
            lean = rng.uniform(3.0, 6.0)
            thorn(m, at, x - 1.5, 13.0 + side * reach, x + lean, 13.0 + side * (reach + rng.uniform(4.6, 6.2)), 4.6, 0.05, 0.04, metal=m.forged)
        f.gem(*at(x, 13.0), 0.052, 0.052, 0.0, 0.04, m.iron, 4)
    rail(24.5, 4.2)
    # The scrolls, from stone to stone.
    for (start, end), stones in zip(FOOT_SCROLLS, (FOOT_STONES[:3], FOOT_STONES[3:])):
        stops = [start, *stones, end]
        for x0, x1 in zip(stops, stops[1:]):
            count = max(2 * round((x1 - x0) / 88), 2)
            _scrolls(m, at, x0, x1, 41.5, 12.5, count, rng)
    for x in FOOT_STONES:
        _amber(m, *at(x, 44.3), 0.186)
    # The moulding.
    f.plate(box(at, left, 57, right - left, 30), [], 0.03, 0.10, 0.02, m.iron)
    f.plate(box(at, left, 62.5, right - left, 15.0), [], 0.045, 0.04, 0.005, m.pit)
    rail(60.0, 4.6, 0.07, m.steel)
    rail(79.5, 4.6, 0.07, m.steel)
    step = 40.0
    for i in range(int(w / step) + 1):
        x = step * i
        for side in (-1, 1):
            for rise in (-1, 1):
                thorn(m, at, x + side * 4, 70, x + side * 15, 70 + rise * 5.2, 5.6, 0.05, 0.035, 0.45, m.carved)
            thorn(m, at, x + side * 5, 70, x + side * 18.5, 70, 3.8, 0.055, 0.03, 0.5, m.carved)
        f.mesh([(*at(x + 5.5, 70), 0.05), (*at(x, 64.5), 0.05), (*at(x - 5.5, 70), 0.05), (*at(x, 75.5), 0.05),
                (*at(x, 70), 0.12)], [(0, 1, 4), (1, 2, 4), (2, 3, 4), (3, 0, 4)], m.carved, name="stud")


# --- potions and scrolls ----------------------------------------------------------------


def _dome(shape, z, high, material, steps=10):
    """A bulging piece of this outline (a convex one), round as blown glass."""
    n = len(shape)
    cx, cy = (sum(point[axis] for point in shape) / n for axis in (0, 1))
    vertices, faces = [], []
    for step in range(steps):
        k = math.cos(math.pi / 2 * step / steps)
        vertices += [(cx + (px - cx) * k, cy + (py - cy) * k, z + high * math.sqrt(1 - k * k)) for px, py in shape]
    vertices.append((cx, cy, z + high))
    for step in range(steps - 1):
        faces += [(step * n + i, step * n + (i + 1) % n, (step + 1) * n + (i + 1) % n, (step + 1) * n + i)
                  for i in range(n)]
    faces += [((steps - 1) * n + i, (steps - 1) * n + (i + 1) % n, steps * n) for i in range(n)]
    return f.mesh(vertices, faces, material, smooth=True, name="dome")


def _rounded(points, r, steps=6):
    """A convex outline (against the clock) with its corners rounded."""
    out = []
    for before, at, after in zip(points[-1:] + points[:-1], points, points[1:] + points[:1]):
        ends = []
        for other in (before, after):
            long_ = math.hypot(other[0] - at[0], other[1] - at[1])
            k = min(r / long_, 0.5)
            ends.append((at[0] + (other[0] - at[0]) * k, at[1] + (other[1] - at[1]) * k))
        for i in range(steps + 1):
            t = i / steps
            out.append(tuple((1 - t) ** 2 * ends[0][a] + 2 * t * (1 - t) * at[a] + t * t * ends[1][a] for a in (0, 1)))
    return out


def _potion(m, x, y, body, neck, color, shine):
    """A bottle: its glass, what is in it, its neck (from, to, half as wide) and cork."""
    def moved(shape):
        return [(x + px, y + py) for px, py in shape]
    foot, top, half = neck
    level = max(py for _, py in body) - 0.13
    cx, cy = (sum(point[axis] for point in body) / len(body) for axis in (0, 1))
    inner = [(cx + (px - cx) * 0.86, cy + (py - cy) * 0.86) for px, py in body]
    liquid = [(px, min(py, level)) for px, py in inner]
    f.plate(_grown(moved(body), 0.022), [], 0.02, 0.05, 0.01, m.pit)
    f.plate(moved([(-half - 0.02, foot), (half + 0.02, foot), (half + 0.02, top), (-half - 0.02, top)]), [], 0.02, 0.05,
            0.01, m.pit)
    _dome(moved(body), 0.0, 0.10, m.glass)
    f.plate(moved([(-half, foot), (half, foot), (half, top), (-half, top)]), [], 0.09, 0.08, 0.03, m.glass)
    _dome(moved(liquid), 0.04, 0.14, f.crystal("liquid", color, 0.35))
    f.plate(moved([(-half - 0.03, top - 0.045), (half + 0.03, top - 0.045), (half + 0.03, top), (-half - 0.03, top)]),
            [], 0.13, 0.08, 0.015, m.gold)
    f.plate(moved([(-half + 0.005, top), (half - 0.005, top), (half + 0.01, top + 0.085), (-half - 0.01, top + 0.085)]),
            [], 0.11, 0.08, 0.02, m.cork)
    # The light on its shoulder.
    sx, sy, long_, turn = shine
    c, s = math.cos(turn), math.sin(turn)
    f.plate(moved([(sx + px * c - py * s, sy + px * s + py * c) for px, py in
                   [(long_ * math.cos(a), 0.018 * math.sin(a)) for a in [math.tau * i / 16 for i in range(16)]]]),
            [], 0.215, 0.01, 0.003, f.lamp("shine", (1.0, 0.98, 0.92), 1.6))


def _healing(m, x, y):
    _potion(m, x, y, f.circle(0.0, -0.10, 0.265, 48), (0.12, 0.30, 0.065), (0.62, 0.012, 0.018), (-0.12, 0.02, 0.07, 0.8))


def _purifying(m, x, y):
    body = _rounded([(-0.15, -0.36), (0.15, -0.36), (0.15, 0.16), (-0.15, 0.16)], 0.10)
    _potion(m, x, y, body, (0.12, 0.30, 0.06), (0.03, 0.50, 0.36), (-0.08, -0.04, 0.12, 1.57))


def _might(m, x, y):
    body = _rounded([(-0.30, -0.36), (0.30, -0.36), (0.07, 0.18), (-0.07, 0.18)], 0.08)
    _potion(m, x, y, body, (0.12, 0.30, 0.06), (0.90, 0.33, 0.015), (-0.12, -0.12, 0.09, 1.17))


def _stoneskin(m, x, y):
    body = _rounded([(-0.17, -0.36), (0.17, -0.36), (0.27, -0.10), (0.15, 0.17), (-0.15, 0.17), (-0.27, -0.10)], 0.03)
    _potion(m, x, y, body, (0.12, 0.30, 0.065), (0.10, 0.20, 0.72), (-0.15, 0.00, 0.08, 1.1))


def _scroll(m, x, y, color, *signs):
    """A sheet between two rolls, with a burning sign on it."""
    def moved(shape):
        return [(x + px, y + py) for px, py in shape]
    sheet = [(-0.21, -0.27), (0.21, -0.27), (0.21, 0.27), (-0.21, 0.27)]
    f.plate(_grown(moved(sheet), 0.02), [], 0.0, 0.05, 0.01, m.pit)
    f.plate(moved(sheet), [], 0.03, 0.03, 0.008, m.sheet)
    for level in (-0.28, 0.28):
        f.plate(moved([(-0.30, level - 0.075), (0.30, level - 0.075), (0.30, level + 0.075), (-0.30, level + 0.075)]), [],
                0.0, 0.05, 0.01, m.pit)
        f.rib(moved([(-0.25, level), (0.25, level)]), 0.06, 0.115, m.sheet, round_=6)
        for side in (-1, 1):
            f.rib(moved([(side * 0.25, level), (side * 0.29, level)]), 0.06, 0.085, m.gold, round_=6)
    light = f.lamp("sign", color, 0.8)
    for sign in signs:
        hole = sign[1:] if isinstance(sign, list) and isinstance(sign[0], str) else None
        outer, holes = (hole[0], [moved(hole[1])]) if hole else (sign, [])
        f.plate(moved(outer), holes, 0.055, 0.02, 0.004, light)


def _scroll_of_fire(m, x, y):
    _scroll(m, x, y, (1.0, 0.16, 0.02),
            [(0.0, -0.17), (0.09, -0.13), (0.125, -0.03), (0.085, 0.07), (0.06, 0.01), (0.03, 0.18), (-0.05, 0.08),
             (-0.07, 0.0), (-0.095, 0.05), (-0.125, -0.05), (-0.09, -0.13)])


def _scroll_of_storm(m, x, y):
    _scroll(m, x, y, (0.05, 0.22, 1.0),
            [(0.04, 0.18), (-0.10, -0.02), (-0.01, -0.02), (-0.05, -0.18), (0.11, 0.045), (0.015, 0.045), (0.10, 0.18)])


def _scroll_of_binding(m, x, y):
    ring = ["ring", f.circle(0.0, 0.065, 0.095, 32), f.circle(0.0, 0.065, 0.057, 32)]
    other = ["ring", f.circle(0.0, -0.065, 0.095, 32), f.circle(0.0, -0.065, 0.057, 32)]
    _scroll(m, x, y, (0.42, 0.04, 0.85), ring, other)


# In the order of the game's effects.
SUPPLIES = [_healing, _purifying, _might, _stoneskin, _scroll_of_fire, _scroll_of_storm, _scroll_of_binding]


def supplies(m, w, h):
    at = placer(w, h)
    m.glass = f.crystal("glass", (0.05, 0.06, 0.065))
    m.cork = f.matte("cork", (0.10, 0.05, 0.02), (0.30, 0.17, 0.08), scale=5.0, bump=0.4)
    m.sheet = f.matte("sheet", (0.26, 0.19, 0.10), (0.52, 0.42, 0.27), scale=2.4, bump=0.25, fine=14.0)
    for index, draw in enumerate(SUPPLIES):
        draw(m, *at(50 + 100 * (index % 4), 50 + 100 * (index // 4)))


# --- what a hero wears ------------------------------------------------------------------


def _around(x, y, turn=0.0, k=1.0):
    """Points of a thing drawn round nought, turned and laid at (x, y)."""
    c, s = math.cos(turn), math.sin(turn)
    return lambda px, py: (x + k * (px * c - py * s), y + k * (px * s + py * c))


def _mirrored(half):
    """A whole outline from its right half, listed from the top down."""
    return [(px, py) for px, py in half] + [(-px, py) for px, py in reversed(half) if abs(px) > 1e-6]


def _shadow(m, shape):
    f.plate(_grown(shape, 0.028), [], 0.0, 0.05, 0.01, m.pit)


def _blade(m, x, y, metal, guard, half, shine=None):
    """A sword from the lower left to the upper right."""
    p = _around(x, y, -math.pi / 4)
    edge = [p(-half, -0.13), p(half, -0.13), p(half * 0.82, 0.32), p(0.0, 0.46), p(-half * 0.82, 0.32)]
    _shadow(m, edge)
    # Two slopes and the ridge between them.
    for side in (-1, 1):
        f.mesh([(*p(0, -0.13), 0.13), (*p(side * half, -0.13), 0.05), (*p(side * half * 0.82, 0.32), 0.05),
                (*p(0, 0.46), 0.05), (*p(0, 0.34), 0.13)],
               [(0, 1, 2, 4), (4, 2, 3)] if side > 0 else [(0, 4, 2, 1), (4, 3, 2)], metal)
    if shine:
        f.rib([p(0, -0.09), p(0, 0.33)], 0.135, 0.030, shine, round_=1, taper=0.6)
    for side in (-1, 1):
        f.blade(*p(0, -0.14), *p(side * 0.215, -0.10), 0.10, 0.08, 0.07, guard, 0.25)
    f.rib([p(0, -0.15), p(0, -0.35)], 0.10, 0.075, m.leather, round_=4)
    for i in range(4):
        level = -0.185 - 0.045 * i
        f.rib([p(-0.036, level - 0.008), p(0.036, level + 0.008)], 0.135, 0.014, guard, round_=1)
    f.plate(f.circle(*p(0, -0.385), 0.052, 28), [], 0.16, 0.10, 0.03, guard)


def _tempered_sword(m, x, y):
    _blade(m, x, y, m.bright, m.steel, 0.052)


def _dawnsteel_blade(m, x, y):
    _blade(m, x, y, m.dawn, m.gold, 0.066, f.lamp("dawn light", (1.0, 0.50, 0.10), 1.7))
    p = _around(x, y, -math.pi / 4)
    f.gem(*p(0, -0.13), 0.10, 0.10, 0.16, 0.06, f.crystal("dawn", (1.0, 0.36, 0.03), 0.7), 6)


TORSO = [(0.0, 0.215), (0.09, 0.30), (0.215, 0.285), (0.335, 0.17), (0.315, 0.045), (0.215, 0.055), (0.205, -0.17),
         (0.225, -0.31), (0.10, -0.345), (0.0, -0.355)]


def _riveted_hauberk(m, x, y):
    """A shirt of mail, a belt round it."""
    p = _around(x, y)
    shape = [p(px, py) for px, py in _mirrored(TORSO)]
    _shadow(m, shape)
    f.plate(shape, [], 0.06, 0.07, 0.03, m.iron)

    def inside(px, py):
        points = _mirrored(TORSO)
        found = False
        for (x0, y0), (x1, y1) in zip(points, points[1:] + points[:1]):
            if (y0 > py) != (y1 > py) and px < (x1 - x0) * (py - y0) / (y1 - y0) + x0:
                found = not found
        return found
    step = 0.047
    for row in range(-8, 8):
        for column_ in range(-8, 9):
            px, py = (column_ + 0.5 * (row % 2)) * step, row * step * 0.86
            if all(inside(px + dx, py + dy) for dx, dy in ((-0.022, 0), (0.022, 0), (0, 0.022), (0, -0.022))):
                f.rib(f.circle(*p(px, py), 0.0235, 12), 0.075, 0.0125, m.steel, closed=True, round_=1)
    f.rib([p(-0.095, 0.29), p(-0.05, 0.225), p(0.0, 0.20), p(0.05, 0.225), p(0.095, 0.29)], 0.10, 0.035, m.leather, round_=2)
    f.rib([p(-0.215, -0.115), p(0.0, -0.135), p(0.215, -0.115)], 0.10, 0.060, m.leather, round_=2)
    f.plate(f.rect(*p(0, -0.133), 0.085, 0.085, 0.015), [f.rect(*p(0, -0.133), 0.045, 0.045, 0.008)], 0.16, 0.05, 0.012, m.gold)


def _bastion_plate(m, x, y):
    """A breastplate: a keel down its middle, bands below, great shoulders."""
    p = _around(x, y)
    breast = [(0.0, 0.20), (0.10, 0.27), (0.20, 0.23), (0.215, 0.05), (0.165, -0.10), (0.0, -0.14)]
    whole = [(0.0, 0.215), (0.10, 0.30), (0.25, 0.30), (0.375, 0.16), (0.33, 0.02), (0.22, 0.02), (0.17, -0.10),
             (0.235, -0.33), (0.0, -0.375)]
    _shadow(m, [p(px, py) for px, py in _mirrored(whole)])
    f.plate([p(px, py) for px, py in _mirrored(breast)], [], 0.07, 0.07, 0.03, m.steel)
    for side in (-1, 1):
        # Its two halves slope to the keel.
        slope = [(0.0, 0.185), (0.095, 0.245), (0.185, 0.21), (0.195, 0.05), (0.15, -0.085), (0.0, -0.12)]
        corners = [(*p(side * px, py), 0.17 if px == 0.0 else 0.075) for px, py in slope]
        faces = [(0, 1, 2), (0, 2, 3), (0, 3, 5), (3, 4, 5)]
        f.mesh(corners, [face if side < 0 else face[::-1] for face in faces], m.bright)
        for i, (r, z) in enumerate(((0.135, 0.09), (0.105, 0.125), (0.07, 0.16))):
            f.plate(_grown([p(side * (0.265 + 0.012 * i) + r * 0.95 * math.cos(a), 0.165 + 0.012 * i + r * 0.80 * math.sin(a))
                            for a in [math.tau * j / 28 for j in range(28)]], 0.0), [], z, 0.06, 0.022, m.bright)
        f.rib([p(side * (0.265 + 0.128 * math.cos(a)), 0.165 + 0.108 * math.sin(a))
               for a in [math.tau * j / 40 for j in range(41)]], 0.095, 0.018, m.gold, round_=2)
    f.rib([p(0, 0.18), p(0, -0.115)], 0.170, 0.026, m.gold, round_=2)
    for i in range(3):
        top, wide = -0.125 - 0.075 * i, 0.165 + 0.028 * i
        band = [(0.0, top - 0.018), (wide, top + 0.012), (wide + 0.018, top - 0.066), (0.0, top - 0.098)]
        f.plate([p(px, py) for px, py in _mirrored(band)], [], 0.09 - 0.012 * i, 0.06, 0.02, m.bright)
        f.rib([p(-wide - 0.012, top - 0.052), p(0, top - 0.084), p(wide + 0.012, top - 0.052)], 0.10 - 0.012 * i, 0.012, m.gold, round_=1)
    f.rib([p(-0.105, 0.265), p(-0.055, 0.205), p(0, 0.18), p(0.055, 0.205), p(0.105, 0.265)], 0.11, 0.03, m.gold, round_=2)


def _chain(m, x, y, metal, foot, wide=0.24, links=15):
    """A chain hung round a neck, its two ends meeting at `foot`."""
    p = _around(x, y)
    for i in range(2 * links + 1):
        t = i / links - 1
        px, py = wide * math.sin(t * math.pi * 0.62) * (1.0 if abs(t) < 0.8 else 1.0), 0.40 - (0.40 - foot) * (1 - abs(t)) ** 1.35
        px = t * wide if abs(t) < 0.5 else math.copysign(wide * (0.5 + (abs(t) - 0.5) * 0.7), t)
        turned = i % 2
        f.plate(f.circle(*p(px, py), 0.026 if turned else 0.020, 14), [f.circle(*p(px, py), 0.012 if turned else 0.008, 10)],
                0.05 + 0.012 * turned, 0.03, 0.007, metal)


def _wayfarer_charm(m, x, y):
    """A compass rose of bronze on a cord."""
    p = _around(x, y)
    f.rib([p(-0.19, 0.42), p(-0.11, 0.24), p(-0.02, 0.115), p(0.02, 0.115), p(0.11, 0.24), p(0.19, 0.42)], 0.05, 0.032, m.leather, round_=3)
    middle = p(0, -0.115)
    _shadow(m, f.circle(*middle, 0.235, 48))
    f.plate(f.circle(*middle, 0.235, 56), [f.circle(*middle, 0.178, 48)], 0.10, 0.09, 0.028, m.gold)
    f.plate(f.circle(*middle, 0.185, 48), [], 0.045, 0.04, 0.008, m.slate)
    for i in range(8):
        a = math.pi / 4 * i
        long_, wide, metal = (0.215, 0.075, m.silver) if i % 2 == 0 else (0.125, 0.05, m.gold)
        f.blade(*middle, middle[0] + long_ * math.cos(a), middle[1] + long_ * math.sin(a), wide, 0.10 if i % 2 == 0 else 0.07, 0.05, metal, 0.22)
    f.gem(*middle, 0.095, 0.095, 0.16, 0.05, f.crystal("way", (0.05, 0.62, 0.22), 0.5), 8)
    f.plate(f.circle(*p(0, 0.125), 0.04, 20), [f.circle(*p(0, 0.125), 0.018, 14)], 0.11, 0.05, 0.012, m.gold)


def _quickening_locket(m, x, y):
    """A silver locket winged on both sides, a pale stone in it."""
    p = _around(x, y)
    _chain(m, x, y, m.silver, 0.13)
    outline = [(0.17 * math.cos(a), -0.115 + 0.225 * math.sin(a)) for a in [math.tau * i / 56 for i in range(56)]]
    for side in (-1, 1):
        for i, (long_, lean) in enumerate(((0.36, 0.62), (0.335, 0.30), (0.29, -0.02), (0.235, -0.34))):
            f.blade(*p(side * 0.05, -0.115), *p(side * long_ * math.cos(lean), -0.115 + long_ * math.sin(lean)), 0.085,
                    0.05 - 0.008 * i, 0.03, m.silver, 0.62)
    _shadow(m, [p(px, py) for px, py in outline])
    f.plate([p(px, py) for px, py in outline], [], 0.11, 0.08, 0.03, m.silver)
    f.rib([p(px * 0.80, (py + 0.115) * 0.80 - 0.115) for px, py in outline], 0.115, 0.018, m.gold, closed=True, round_=2)
    f.gem(*p(0, -0.115), 0.155, 0.225, 0.11, 0.075, f.crystal("wind", (0.10, 0.55, 0.95), 0.55), 8)
    f.plate(f.circle(*p(0, 0.13), 0.036, 20), [f.circle(*p(0, 0.13), 0.016, 14)], 0.11, 0.05, 0.012, m.silver)


def _seal_of_command(m, x, y):
    """A heavy gold seal on a red ribbon, a crown on it."""
    p = _around(x, y)
    for side in (-1, 1):
        ribbon = [(side * 0.03, 0.10), (side * 0.13, 0.42), (side * 0.27, 0.42), (side * 0.13, 0.06)]
        f.plate([p(px, py) for px, py in (ribbon if side < 0 else ribbon[::-1])], [], 0.045 + 0.01 * side, 0.025, 0.008, m.ribbon)
    middle = p(0, -0.115)
    lobes = [(middle[0] + r * math.cos(a), middle[1] + r * math.sin(a))
             for a, r in [(math.tau * i / 144, 0.232 + 0.013 * math.cos(16 * math.tau * i / 144)) for i in range(144)]]
    _shadow(m, lobes)
    f.plate(lobes, [], 0.10, 0.09, 0.03, m.gold)
    f.plate(f.circle(*middle, 0.180, 48), [], 0.102, 0.02, 0.006, m.wax)
    f.rib(f.circle(*middle, 0.180, 48), 0.105, 0.020, m.gold, closed=True, round_=2)
    crown = [(-0.115, -0.085), (0.115, -0.085), (0.14, 0.075), (0.065, 0.005), (0.0, 0.115), (-0.065, 0.005), (-0.14, 0.075)]
    f.plate([(middle[0] + px, middle[1] + py) for px, py in crown], [], 0.145, 0.05, 0.016, m.gold)
    for px, py in ((-0.14, 0.085), (0.0, 0.125), (0.14, 0.085)):
        f.plate(f.circle(middle[0] + px, middle[1] + py, 0.021, 16), [], 0.155, 0.05, 0.015, m.gold)


def _warding_stone(m, x, y):
    """A standing stone the size of a thumb, bound in iron, a rune burning in it."""
    p = _around(x, y)
    _chain(m, x, y, m.iron, 0.20)
    stone = [(0.0, 0.17), (0.105, 0.115), (0.165, -0.04), (0.145, -0.26), (0.055, -0.36), (-0.075, -0.345), (-0.155, -0.235),
             (-0.17, -0.02), (-0.095, 0.125)]
    outline = [p(px, py) for px, py in reversed(stone)]
    _shadow(m, outline)
    _dome(outline, 0.0, 0.15, m.rock, 7)
    light = f.lamp("rune", (0.12, 0.45, 1.0), 1.8)
    for points in ([(0.0, 0.03), (0.0, -0.25)], [(-0.075, -0.045), (0.0, 0.03), (0.075, -0.045)],
                   [(-0.07, -0.175), (0.0, -0.105), (0.07, -0.175)]):
        f.rib([p(px, py) for px, py in points], 0.150, 0.024, light, round_=2)
    f.rib([p(-0.115, 0.095), p(0.0, 0.125), p(0.115, 0.095)], 0.10, 0.05, m.iron, round_=3)
    f.plate(f.circle(*p(0, 0.195), 0.045, 20), [f.circle(*p(0, 0.195), 0.02, 14)], 0.09, 0.05, 0.012, m.iron)


# By `PICTURED` in src/game/world/bag.rs.
WORN = [_tempered_sword, _dawnsteel_blade, _riveted_hauberk, _bastion_plate, _wayfarer_charm, _quickening_locket,
        _seal_of_command, _warding_stone]


def worn(m, w, h):
    at = placer(w, h)
    m.bright = f.metal("bright steel", (0.20, 0.21, 0.24), (0.40, 0.41, 0.45), (0.90, 0.91, 0.96), rough=(0.20, 0.40), hammered=0.12)
    m.leather = f.matte("leather", (0.030, 0.014, 0.007), (0.105, 0.052, 0.024), scale=5.0, bump=0.4)
    m.dawn = f.metal("dawnsteel", (0.42, 0.34, 0.24), (0.72, 0.62, 0.46), (1.0, 0.92, 0.76), rough=(0.16, 0.34), hammered=0.08)
    m.ribbon = f.matte("ribbon", (0.12, 0.006, 0.008), (0.30, 0.016, 0.020), scale=3.0, bump=0.3)
    m.wax = f.matte("wax", (0.14, 0.006, 0.006), (0.27, 0.014, 0.012), scale=3.0, rough=0.45, bump=0.15)
    m.rock = f.matte("rock", (0.075, 0.080, 0.090), (0.21, 0.22, 0.24), scale=2.6, bump=0.7, fine=12.0)
    for index, draw in enumerate(WORN):
        draw(m, *at(50 + 100 * (index % 4), 50 + 100 * (index // 4)))


# --- the hero's window ------------------------------------------------------------------

HERO = (1400, 1040)
CARDS = (34, 322, 122, 172, 134, 3)  # the squad: left, top, a card's place, the next column
SHEET = (316, 146, 290, 640)  # the parchment
BAND = (300, 330, 322, 50)  # the skills' name across it
STAGE = (790, 40, 572, 794)  # where the hero stands: the chamber shows through
BAG = (62, 862, 74, 13, 2)  # the bag: left, top, a cell and its gap, how many
# The places for what a hero wears, round it. (The sign of what goes there is drawn by the
# game where nothing is worn: `ROUND` in src/game/world/bag.rs.)
PLACES = ((1001, 146), (1151, 146), (870, 232), (1282, 232), (858, 392),
          (1294, 392), (870, 556), (1282, 556), (938, 710), (1214, 710))
PLACE = 56


def cartouche(m, at, x, y, w, h, z=0.10):
    """A name's plate: pointed ends, iron and gold."""
    def shape(k):
        x0, x1, y0, y1, cut = x + k, x + w - k, y + k, y + h - k, (h - 2 * k) / 2
        return [at(x0 + cut * 0.6, y1), at(x1 - cut * 0.6, y1), at(x1, (y0 + y1) / 2), at(x1 - cut * 0.6, y0), at(x0 + cut * 0.6, y0), at(x0, (y0 + y1) / 2)]
    f.plate(shape(0), [shape(7)], z, 0.20, 0.035, m.iron)
    f.plate(shape(5), [], z - 0.09, 0.05, 0.005, m.slate)
    line(m, shape(7.5), z - 0.01, 0.024)
    for side in (-1, 1):
        cx, cy = at(x + w / 2 + side * (w / 2 - 6), y + h / 2)
        f.plate(f.star(cx, cy, 0.18, 0.075, 4), [], z + 0.06, 0.10, 0.02, m.gold)
        for up in (-1, 1):
            f.blade(cx - side * 0.10, cy + up * h * U * 0.40, cx + side * 0.22, cy + up * h * U * 0.62, 0.10, z, 0.06, m.gold, 0.3)


def place(m, at, x, y):
    """A round place for something worn."""
    cx, cy = at(x, y)
    R = PLACE * U
    f.plate(f.circle(cx, cy, R), [f.circle(cx, cy, R - 0.085)], 0.16, 0.20, 0.035, m.iron)
    for r in (R - 0.012, R - 0.078):
        line(m, f.circle(cx, cy, r), 0.17, 0.020)
    f.plate(f.circle(cx, cy, R - 0.05), [], 0.03, 0.05, 0.005, m.slate)
    for i in range(4):
        a = math.pi / 2 * i
        f.plate(f.star(cx + R * math.cos(a), cy + R * math.sin(a), 0.11, 0.05, 4), [], 0.24, 0.08, 0.015, m.gold)


def tracery(m, at, x, y, w, h):
    """The pillar between the pages: ribs that cross and part again, gold where they meet."""
    f.plate(box(at, x, y, w, h), [], -0.10, 0.05, 0.005, m.pit)
    middle, half = x + w / 2, w / 2 - 12
    for side in (-1, 1):
        f.plate(box(at, x if side < 0 else x + w - 14, y, 14, h), [], 0.10, 0.24, 0.05, m.iron)
        f.rib([at(middle + side * (w / 2 - 15), y), at(middle + side * (w / 2 - 15), y + h)], 0.07, 0.020, m.gold, round_=2)
    beats = 2.5
    for k, (wide, metal, thick) in enumerate(((0.92, m.steel, 0.085), (0.60, m.iron, 0.075), (0.30, m.vine, 0.05))):
        for side in (-1, 1):
            points = [at(middle + side * half * wide * math.sin(math.pi * beats * 2 * t + (0 if k != 1 else math.pi / 2)), y + h * t) for t in (i / 180 for i in range(181))]
            f.rib(points, 0.02 - 0.03 * k, thick, metal, round_=1)
    n = 5
    for i in range(n):
        cy = y + h * (i + 0.5) / n
        for side in (-1, 1):
            px, py = at(middle + side * half * 0.80, cy)
            f.plate(f.star(px, py, 0.12, 0.05, 4), [], 0.10, 0.08, 0.015, m.gold)
    for i in range(1, n):
        cy = y + h * i / n
        for size, metal, z in ((0.30, m.iron, 0.05), (0.21, m.gold, 0.10)):
            f.plate(f.star(*at(middle, cy), size, size * 0.62, 4), [], z, 0.10, 0.03, metal)
        f.gem(*at(middle, cy), 0.18, 0.24, 0.11, 0.07, m.stone, 4)
    rng = random.Random(4)
    for i in range(n):
        for side in (-1, 1):
            f.tendril(*at(middle + side * 8, y + h * (i + 0.5) / n), math.pi / 2 - side * 0.7, 0.8, side * 0.62, 0.05, m.vine, rng, 0.0, 1)


def hero(m, w, h):
    """The hero's window: its portrait's place and its squad's, a parchment of what it is
    and knows, the places for what it wears round where it stands, and its bag. Clear where
    the chamber shows through (see `chamber`)."""
    at, rng = placer(w, h), random.Random(12)
    sx, sy, sw, sh = STAGE
    mouth = box(at, sx, sy, sw, sh, 0.52)
    # The slab it is all cut in, and its edge.
    f.plate(box(at, 14, 14, w - 28, h - 28, 0.12), [mouth], -0.18, 0.06, 0.005, m.slate)
    f.plate(box(at, 8, 8, w - 16, h - 16, 0.14), [box(at, 26, 26, w - 52, h - 52, 0.08)], 0.12, 0.30, 0.06, m.iron)
    line(m, box(at, 13, 13, w - 26, h - 26, 0.13), 0.13, 0.028)
    line(m, box(at, 27, 27, w - 54, h - 54, 0.08), 0.06, 0.022)
    # Blind arches over the left page's floor.
    for i in range(9):
        cx, sill = at(60 + 66 * i, 836)
        for grow in (0.0, 0.08):
            f.rib(f.lancet(cx, sill + grow, 0.60 - 2 * grow, 1.5 - 2 * grow, 1.0), -0.17, 0.04, m.iron, closed=True)
    for i in range(12):
        x, y = at(284 + 30 * i, 46)
        f.rib(f.foil(x, y, 0.13), -0.17, 0.03, m.iron, closed=True)
    # The hero's name, reaching from behind its portrait.
    cartouche(m, at, 214, 72, 396, 62)
    # The squad's places.
    x0, y0, cw, ch, step, rows = CARDS
    for column_ in range(2):
        for row in range(rows):
            x, y = x0 + column_ * step, y0 + row * ch
            f.plate(box(at, x, y, cw, ch - 6), [box(at, x + 4, y + 4, cw - 8, ch - 14)], -0.04, 0.14, 0.025, m.iron)
            f.plate(box(at, x + 3, y + 3, cw - 6, ch - 12), [], -0.13, 0.04, 0.005, m.pit)
            cx, sill = at(x + cw / 2, y + ch - 14)
            for grow in (0.0, 0.12):
                f.rib(f.lancet(cx, sill + grow * 0.5, 1.02 - 2 * grow, 1.50 - 2 * grow, 1.0), -0.11, 0.035, m.iron, closed=True)
            f.rib([(cx, sill), (cx, sill + 0.86)], -0.11, 0.03, m.iron)
            f.rib(f.foil(cx, sill + 1.08, 0.16), -0.11, 0.03, m.iron, closed=True)
    # The parchment, scorched along its torn edge.
    x, y, pw, ph = SHEET
    cx, cy = at(x + pw / 2, y + ph / 2)
    f.plate(f.torn(cx, cy, pw * U, ph * U, random.Random(2), 0.055), [], -0.02, 0.03, 0.006, m.scorched)
    f.plate(f.torn(cx, cy + 0.02, pw * U - 0.09, ph * U - 0.12, random.Random(2), 0.055), [], 0.0, 0.03, 0.008, m.parchment)
    for i, y1 in enumerate((146, 786)):
        for x1 in (x + 18, x + pw - 18):
            f.plate(f.star(*at(x1, y1 + (12 if i == 0 else -30)), 0.10, 0.045, 4), [], 0.07, 0.08, 0.015, m.gold)
    cartouche(m, at, *BAND)
    # The pillar, and the stage's own edge.
    tracery(m, at, 624, 34, 152, 806)
    f.plate(box(at, sx - 16, sy - 12, sw + 30, sh + 24, 0.30), [mouth], 0.10, 0.30, 0.045, m.iron)
    line(m, box(at, sx - 9, sy - 6, sw + 17, sh + 12, 0.40), 0.11, 0.026)
    line(m, box(at, sx + 1.5, sy + 1.5, sw - 3, sh - 3, 0.51), 0.05, 0.022)
    for x, sx1 in ((sx + 14, 1), (sx + sw - 14, -1)):
        for y, sy1 in ((sy + 14, 1), (sy + sh - 14, -1)):
            boss(m, *at(x, y), 0.19, 0.10, 4, math.pi / 4)
            f.tendril(*at(x + sx1 * 8, y), -math.pi / 2 * sy1 + (0.9 if sx1 * sy1 > 0 else -0.9), 1.15, sx1 * sy1 * 0.62, 0.06, m.vine, rng, 0.10, 1)
            f.tendril(*at(x, y + sy1 * 8), (0 if sx1 > 0 else math.pi) + (-0.3 if sx1 * sy1 > 0 else 0.3), 1.15, -sx1 * sy1 * 0.62, 0.06, m.vine, rng, 0.10, 1)
    for x, y in PLACES:
        place(m, at, x, y)
    # The bag, and the corner of the ways on.
    f.plate(box(at, 26, 844, w - 52, 14, 0.03), [], 0.08, 0.24, 0.05, m.iron)
    f.rib([at(34, 851), at(w - 34, 851)], 0.09, 0.024, m.gold, round_=2)
    bx, by, step, columns, lines = BAG
    f.plate(box(at, bx - 12, by - 8, columns * step + 48, lines * step + 12, 0.05), [box(at, bx - 5, by - 1, columns * step + 34, lines * step - 2, 0.04)],
            0.03, 0.16, 0.03, m.iron)
    f.plate(box(at, bx - 10, by - 6, columns * step + 44, lines * step + 8, 0.05), [], -0.10, 0.04, 0.005, m.pit)
    line(m, box(at, bx - 5, by - 1, columns * step + 34, lines * step - 2, 0.04), 0.04, 0.018)
    for row in range(lines):
        for column_ in range(columns):
            slot(m, at, bx + column_ * step, by + row * step + 1, step - 5, 0.0)
    rail = bx + columns * step + 10
    f.rib([at(rail, by + 16), at(rail, by + lines * step - 18)], -0.02, 0.05, m.iron, round_=2)
    # (What slides on the rail is drawn by the game: `RAIL` in src/game/world/bag.rs.)
    for y, up in ((by + 14, -1), (by + lines * step - 16, 1)):
        thorn(m, at, rail, y - up * 4, rail, y + up * 14, 15, 0.0, 0.05, 0.3, m.gold)
    f.plate(box(at, 1086, 844, 14, 182), [], 0.08, 0.24, 0.05, m.iron)
    # What watches over it all.
    for x, y, sx1, sy1 in ((17, 17, 1, 1), (w - 17, 17, -1, 1), (17, h - 17, 1, -1), (w - 17, h - 17, -1, -1)):
        cx, cy = at(x + sx1 * 6, y + sy1 * 6)
        f.plate(f.star(cx, cy, 0.40, 0.17, 4), [], 0.20, 0.14, 0.03, m.gold)
        boss(m, cx, cy, 0.20, 0.22)
        for dx, dy in ((sx1, 0), (0, sy1)):
            thorn(m, at, x + dx * 26, y + dy * 26, x + dx * 124, y + dy * 124, 20, 0.16, 0.08, 0.12, m.gold)
    for x in (w / 2 - 60, ):
        boss(m, *at(700, 17), 0.24, 0.18)


def slot(m, at, x, y, size, z):
    """A place for a thing: a sunken square."""
    f.plate(box(at, x, y, size, size, 0.05), [box(at, x + 5, y + 5, size - 10, size - 10, 0.035)], z, 0.12, 0.018, m.iron)
    f.plate(box(at, x + 3, y + 3, size - 6, size - 6, 0.03), [], z - 0.09, 0.04, 0.005, m.slate)
    for sx in (0, 1):
        for sy in (0, 1):
            f.plate(f.star(*at(x + 6 + sx * (size - 12), y + 6 + sy * (size - 12)), 0.055, 0.025, 4), [], z + 0.02, 0.05, 0.01, m.gold)


# The chamber's camera, as in `src/game/world/hero_window.rs`: a unit is the hero's height,
# the pedestal's top the ground.
CHAMBER_EYE, CHAMBER_PITCH, CHAMBER_FOV = (0.0, -5.0, 1.0), 5.3, 24.0


def chamber(m, w, h):
    """Where the hero stands: a vault, a circle of runes alight on its wall, a pedestal."""
    rng = random.Random(6)
    v, mat = f.mathutils.Vector, f.mathutils.Matrix

    def solid(outline, low, high, material, bevel=0.012):
        """A block over an outline seen from above."""
        n = len(outline)
        obj = f.mesh([(x, y, low) for x, y in outline] + [(x, y, high) for x, y in outline],
                     [(i, (i + 1) % n, n + (i + 1) % n, n + i) for i in range(n)] + [tuple(range(n - 1, -1, -1)), tuple(range(n, 2 * n))], material)
        edge = obj.modifiers.new("edge", "BEVEL")
        edge.width, edge.segments = bevel, 2
        return obj

    def upright(obj, y):
        """Something flat stood up to face the viewer at depth `y`."""
        obj.matrix_world = mat.Translation((0, y, 0)) @ mat.Rotation(math.pi / 2, 4, "X") @ obj.matrix_basis.copy()

    floor = -0.62
    # The wall, course by course.
    z, row, high = floor, 0, 0.20
    while z < 1.75:
        x = -1.9 - (row % 2) * 0.17 - rng.random() * 0.08
        while x < 1.9:
            long_ = rng.uniform(0.28, 0.44)
            deep = 1.55 + rng.uniform(-0.012, 0.016)
            solid([(x + 0.006, deep), (x + long_ - 0.006, deep), (x + long_ - 0.006, deep + 0.2), (x + 0.006, deep + 0.2)], z + 0.006, z + high - 0.006, m.masonry)
            x += long_
        z, row = z + high, row + 1
    # Piers at the sides, a rib from each to the vault.
    for side in (-1, 1):
        for dx, thick, y in ((1.04, 0.13, 1.42), (0.90, 0.07, 1.46)):
            solid(f.circle(side * dx, y, thick, 12), floor, 1.02, m.masonry)
            solid(f.circle(side * dx, y, thick * 1.35, 12), 0.98, 1.08, m.masonry)
            solid(f.circle(side * dx, y, thick * 1.45, 12), floor, floor + 0.12, m.masonry)
        arch = [(side * (1.04 - 0.98 * t), 1.02 + 0.80 * math.sin(t * math.pi / 2)) for t in (i / 24 for i in range(25))]
        upright(f.rib(arch, 0, 0.16, m.masonry, round_=2), 1.42)
    # The floor.
    for i in range(-6, 7):
        for j in range(-3, 6):
            size = 0.36
            x, y = i * size + (j % 2) * size / 2, j * size
            solid([(x - size / 2 + 0.004, y - size / 2 + 0.004), (x + size / 2 - 0.004, y - size / 2 + 0.004), (x + size / 2 - 0.004, y + size / 2 - 0.004), (x - size / 2 + 0.004, y + size / 2 - 0.004)],
                  floor - 0.1, floor + rng.uniform(-0.006, 0.006), m.masonry)
    # The circle of runes.
    alight = f.lamp("runes", (1.0, 0.44, 0.10), 1.5)
    faint = f.lamp("faint", (1.0, 0.40, 0.08), 0.55)
    depth, cz = 1.50, 0.62
    for r, wide, material in ((0.70, 0.009, alight), (0.668, 0.005, faint), (0.545, 0.008, alight), (0.49, 0.004, faint), (0.27, 0.005, faint)):
        upright(f.rib([(x, y + cz) for x, y in f.circle(0, 0, r, 128)], 0, wide, material, closed=True, round_=2), depth)
    for turn in (0.0, math.pi / 4):
        upright(f.rib([(0.49 * math.cos(turn + math.pi / 2 * i), cz + 0.49 * math.sin(turn + math.pi / 2 * i)) for i in range(4)], 0, 0.006, faint, closed=True), depth)
    for i in range(36):
        a = math.tau * i / 36
        r, size = 0.606, 0.026
        # A sign of a few strokes, no two alike.
        marks = [(rng.uniform(-1, 1) * 0.7, rng.choice((-1, 0, 1))) for _ in range(rng.choice((3, 4)))]
        strokes = [[(0, -1), (0, 1)], marks]
        for stroke in strokes:
            points = [(r * math.cos(a) + size * (px * -math.sin(a) + py * math.cos(a)), cz + r * math.sin(a) + size * (px * math.cos(a) + py * math.sin(a))) for px, py in stroke]
            upright(f.rib(points, 0, 0.007, alight), depth)
    # The pedestal: eight sides, steps under and over, an arch in each side.
    turn = math.pi / 8
    for r, low, high in ((0.62, -0.05, 0.0), (0.57, -0.10, -0.05), (0.53, -0.44, -0.10), (0.60, -0.50, -0.44), (0.70, -0.56, -0.50), (0.80, floor, -0.56)):
        solid([(r * math.cos(turn + math.pi / 4 * i), r * math.sin(turn + math.pi / 4 * i)) for i in range(8)], low, high, m.masonry, 0.010)
    away = 0.53 * math.cos(math.pi / 8)
    for i in range(8):
        a = math.pi / 4 * i - math.pi / 2
        for dx in (-0.095, 0.095):
            obj = f.rib(f.lancet(dx, -0.41, 0.15, 0.27, 1.0, 8), 0, 0.018, m.iron, closed=True)
            obj.matrix_world = mat.Rotation(a + math.pi / 2, 4, "Z") @ mat.Translation((0, -away - 0.004, 0)) @ mat.Rotation(math.pi / 2, 4, "X")
        rim = [(0.625 * math.cos(turn + math.pi / 4 * (i + k)), 0.625 * math.sin(turn + math.pi / 4 * (i + k))) for k in (0, 1)]
        f.rib(rim, -0.025, 0.012, m.gold)
    # Light: cold from above, the circle's own, embers from the floor.
    scene = f.bpy.context.scene
    world = f.bpy.data.worlds.new("dusk")
    scene.world = world
    world.use_nodes = True
    back = next(n for n in world.node_tree.nodes if n.type == "BACKGROUND")
    back.inputs[0].default_value, back.inputs[1].default_value = (0.20, 0.23, 0.30, 1), 0.22
    f.lantern((-0.9, -1.6, 2.5), (0, 0.5, 0.1), 0.6, 55, (0.75, 0.85, 1.0))
    f.lantern((0, 1.25, 0.62), (0, 3, 0.62), 1.3, 14, (1.0, 0.55, 0.20))
    for side in (-1, 1):
        f.lantern((side * 1.25, 0.6, -0.45), (side * 0.7, 1.6, 0.2), 0.4, 14, (1.0, 0.22, 0.05))
        f.lantern((side * 0.95, -1.1, -0.35), (0, -0.2, -0.25), 0.3, 5, (1.0, 0.32, 0.09))
    data = f.bpy.data.cameras.new("eye")
    data.sensor_fit, data.angle = "VERTICAL", math.radians(CHAMBER_FOV)
    eye = f.bpy.data.objects.new("eye", data)
    eye.location, eye.rotation_euler = CHAMBER_EYE, (math.pi / 2 - math.radians(CHAMBER_PITCH), 0, 0)
    scene.collection.objects.link(eye)
    scene.camera = eye


# --- what a hero knows ------------------------------------------------------------------

def _sword(m, cx, cy, turn, z, k=1.0):
    def p(x, y):
        c, s = math.cos(turn), math.sin(turn)
        return cx + k * (x * c - y * s), cy + k * (x * s + y * c)
    f.blade(*p(0, -0.06), *p(0, 0.30), 0.085 * k, z, 0.03, m.iron, 0.12)
    f.blade(*p(0, -0.09), *p(0.13, -0.075), 0.045 * k, z, 0.03, m.iron, 0.3)
    f.blade(*p(0, -0.09), *p(-0.13, -0.075), 0.045 * k, z, 0.03, m.iron, 0.3)
    f.rib([p(0, -0.10), p(0, -0.22)], z, 0.04 * k, m.iron)
    f.plate(f.circle(*p(0, -0.245), 0.032 * k, 16), [], z + 0.02, 0.05, 0.01, m.iron)


def _heart(m, x, y, z):
    half = [(0.0, -0.24), (0.14, -0.10), (0.225, 0.05), (0.20, 0.17), (0.115, 0.205), (0.0, 0.13)]
    f.plate([(x + px, y + py) for px, py in half + [(-px, py) for px, py in reversed(half[1:-1])]], [], z + 0.03, 0.06, 0.02, m.vellum_ink)


def _shield(m, x, y, z):
    def shape(k):
        side = [(0.21, 0.20), (0.205, 0.02), (0.15, -0.14), (0, -0.28)]
        return [(x + k * px, y + k * py + 0.01) for px, py in
                [(-px, py) for px, py in side[:3]] + [(0, -0.28)] + side[2::-1] + [(0.0, 0.255)]]
    f.plate(shape(1.0), [shape(0.80)], z + 0.03, 0.05, 0.012, m.silver, True)
    f.blade(x, y + 0.17, x, y - 0.18, 0.09, z, 0.03, m.silver, 0.35, glow=True)
    for side in (-1, 1):
        f.blade(x, y + 0.055, x + side * 0.13, y + 0.055, 0.075, z, 0.03, m.silver, 0.3, glow=True)


def _fist(m, x, y, z):
    _sword(m, x, y, 0.0, z, 1.05)


def _wing(m, x, y, z):
    for i, (long_, lean) in enumerate(((0.44, 0.95), (0.40, 0.62), (0.32, 0.30), (0.22, -0.05))):
        f.blade(x - 0.18, y - 0.14, x - 0.18 + long_ * math.cos(lean), y - 0.14 + long_ * math.sin(lean), 0.10, z + 0.01 * i, 0.03, m.iron, 0.6)


def _compass(m, x, y, z):
    f.rib(f.circle(x, y, 0.20, 40), z, 0.03, m.iron, closed=True)
    f.plate(f.star(x, y, 0.27, 0.07, 4), [], z + 0.03, 0.05, 0.014, m.iron)


def _fire(m, x, y, z):
    flame = [(0.0, -0.18), (0.13, -0.12), (0.15, 0.02), (0.08, 0.10), (0.06, 0.02), (0.0, 0.27), (-0.07, 0.10), (-0.10, 0.03), (-0.15, 0.0), (-0.13, -0.12)]
    f.plate([(x + px, y + py) for px, py in flame], [], z + 0.03, 0.05, 0.014, m.iron)
    for side in (-1, 1):
        f.rib([(x - side * 0.19, y - 0.17), (x + side * 0.19, y - 0.25)], z, 0.04, m.iron)


def _book(m, x, y, z):
    for side in (-1, 1):
        page = [(0.0, -0.17), (side * 0.22, -0.12), (side * 0.22, 0.17), (0.0, 0.12)]
        f.plate([(x + px, y + py) for px, py in (page if side > 0 else page[::-1])], [], z + 0.03, 0.05, 0.012, m.iron)
        for i in range(3):
            f.rib([(x + side * 0.05, y + 0.06 - 0.07 * i), (x + side * 0.18, y + 0.09 - 0.07 * i)], z + 0.035, 0.014, m.bone)


def _purse(m, x, y, z):
    f.plate([(x + px, y + py) for px, py in [(-0.08, 0.10), (-0.18, -0.06), (-0.15, -0.21), (0.0, -0.25), (0.15, -0.21), (0.18, -0.06), (0.08, 0.10)]], [], z + 0.03, 0.06, 0.02, m.iron)
    f.plate([(x + px, y + py) for px, py in [(-0.06, 0.12), (0.06, 0.12), (0.12, 0.24), (0.0, 0.20), (-0.12, 0.24)]], [], z + 0.03, 0.05, 0.012, m.iron)
    f.plate(f.circle(x, y - 0.08, 0.06, 20), [], z + 0.05, 0.04, 0.01, m.bone)


# By `SKILL_ICONS` in hero_window.rs.
SKILLS = [_heart, _fist, _wing, _shield, _compass, _fire, _book, _purse]


def skills(m, w, h):
    at = placer(w, h)
    m.vellum_ink = m.iron
    for index, icon in enumerate(SKILLS):
        x, y = at(40 + 80 * (index % 4), 40 + 80 * (index // 4))
        f.plate(f.rect(x, y, 0.76, 0.76, 0.05), [f.rect(x, y, 0.66, 0.66, 0.03)], 0.06, 0.14, 0.03, m.iron)
        f.plate(f.rect(x, y, 0.70, 0.70), [], 0.0, 0.05, 0.005, m.bone)
        line(m, f.rect(x, y, 0.655, 0.655, 0.03), 0.045, 0.02)
        icon(m, x, y, 0.005)


def nobody(m, w, h):
    """The portrait of whoever has none yet."""
    m.cape = f.matte("cape", (0.010, 0.010, 0.014), (0.036, 0.036, 0.046), scale=2.2, bump=0.35)
    f.plate(f.rect(0, 4, 9, 9), [], -1.4, 0.05, 0.01, m.wall)
    guardian.build(m, m.eyes, m.void)


PIECES = {
    # what draws it: width, height, pixels for each reference pixel
    "card": (card, 128, 184, 2.5),
    "card_wide": (card, 268, 184, 2.5),
    "gem": (gem, 48, 48, 3.0),
    "portrait": (portrait, 300, 300, 2.0),
    "quill": (quill, 96, 96, 1.0),
    "orders": (orders, 300, 200, 2.5),
    "skills": (skills, 320, 160, 2.0),
    "supplies": (supplies, 400, 200, 2.0),
    "worn": (worn, 400, 200, 2.0),
    "foot": (foot, 1920, 84, 2.5),
    "hero": (hero, *HERO, 1.25),
    "chamber": (chamber, STAGE[2], STAGE[3], 1.25),
    "panel": (panel, 420, 420, 2.0),
    "crest": (crest, 260, 130, 2.0),
    "nobody": (nobody, 210, 240, 2.0),
    "scroll": (scroll.scroll, *scroll.SIZE, 1.25),
    "title": (title.title, *title.SIZE, 2.0),
}


def main():
    arguments = sys.argv[sys.argv.index("--") + 1:]
    out = f.folder(arguments[0])
    quick = "quick" in arguments
    wanted = [name for name in arguments[1:] if name != "quick"] or list(PIECES)
    for name in wanted:
        draw, w, h, scale = PIECES[name]
        m = f.clear()
        m.wall = f.matte("wall", (0.008, 0.008, 0.011), (0.030, 0.030, 0.038), scale=1.7, bump=0.7, fine=9.0)
        m.eyes = f.lamp("eyes", (0.25, 0.90, 1.0), 6.0)
        m.void = f.lamp("void", (0, 0, 0), 0.0)
        draw(m, w, h)
        view = scale * (0.5 if quick else 1.0)
        if name == "chamber":
            # It has a light and an eye of its own.
            f.frame(w, h, view)
        else:
            f.light(warm=0.4, far=True) if name == "foot" else f.light()
            f.camera(w, h, view, 0.0, 4.02 if name == "nobody" else 0.0)
        f.shoot(os.path.join(out, name + ".png"), 16 if quick else 72)
        if name in ("card", "card_wide", "orders"):
            f.shoot_mask(os.path.join(out, name + "_glow.png"))
        print("DREW", name)


main()
