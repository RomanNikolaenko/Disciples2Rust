"""The guardian of the hero's window: a hooded knight of stone and iron leaning on its
sword. Built standing in the XY plane (y up), facing +z, its feet at the origin and its
hood about 5 units up."""

import math

import bpy
import forge as f


def _grid(rows, closed=True):
    n = len(rows[0])
    vertices = [v for row in rows for v in row]
    faces = []
    for r in range(len(rows) - 1):
        for i in range(n if closed else n - 1):
            j = (i + 1) % n
            faces.append((r * n + i, r * n + j, (r + 1) * n + j, (r + 1) * n + i))
    return vertices, faces


def _curve(stops, t):
    """Smooth through (t, value) stops."""
    for (t0, a), (t1, b) in zip(stops, stops[1:]):
        if t <= t1:
            s = (t - t0) / (t1 - t0)
            s = s * s * (3 - 2 * s)
            return a + (b - a) * s
    return stops[-1][1]


def robe(material):
    wide = [(0, 1.18), (0.18, 0.98), (0.55, 0.66), (0.72, 0.72), (0.9, 0.86), (1, 0.62)]
    deep = [(0, 0.80), (0.18, 0.66), (0.55, 0.44), (0.72, 0.50), (0.9, 0.46), (1, 0.36)]
    rows = []
    for step in range(121):
        t = step / 120
        w, d = _curve(wide, t), _curve(deep, t)
        amount = 0.15 * (1 - t) ** 0.9 + 0.012
        row = []
        for i in range(240):
            a = 2 * math.pi * i / 240
            drift = 0.5 * math.sin(3.0 * t + a)
            fold = 0.62 * math.sin(11 * a + drift) + 0.38 * math.sin(19 * a - 2.2 * t + 1.3)
            fold = math.copysign(abs(fold) ** 0.8, fold)
            k = 1 + amount * fold
            row.append((w * k * math.cos(a), 4.05 * t + 0.03 * math.sin(6 * a) * (1 - t), d * k * math.sin(a)))
        rows.append(row)
    return f.mesh(*_grid(rows), material, smooth=True, name="robe")


def hood(cloth, void, steel, eyes):
    cy, cz = 4.52, 0.10
    n, m = 320, 220
    vertices, faces, index = [], [], {}
    for r in range(m + 1):
        polar = math.pi * r / m
        for i in range(n):
            a = 2 * math.pi * i / n
            x = 0.50 * math.sin(polar) * math.cos(a)
            y = 0.62 * math.cos(polar)
            z = 0.52 * math.sin(polar) * math.sin(a)
            if y > 0:  # drawn to a point, a little to the back
                y *= 1.12
                x *= 1 - 0.32 * (y / 0.7) ** 1.6
            else:  # and falling onto the shoulders
                x *= 1 + 0.62 * (-y / 0.62) ** 1.5
                z *= 1 + 0.25 * (-y / 0.62) ** 1.5
            crease = 1 + 0.035 * math.sin(13 * a + 3 * y)
            index[(r, i)] = len(vertices)
            vertices.append((x * crease, cy + y, cz + z * crease))
    for r in range(m):
        for i in range(n):
            quad = [index[(r, i)], index[(r, (i + 1) % n)], index[(r + 1, (i + 1) % n)], index[(r + 1, i)]]
            mx = sum(vertices[q][0] for q in quad) / 4
            my = sum(vertices[q][1] for q in quad) / 4 - cy
            mz = sum(vertices[q][2] for q in quad) / 4 - cz
            high = 0.40 if my > -0.04 else 0.52
            if mz > 0 and (mx / 0.285) ** 2 + ((my + 0.04) / high) ** 2 < 1:
                continue
            faces.append(tuple(quad))
    shell = f.mesh(vertices, faces, cloth, smooth=True, name="hood")
    thick = shell.modifiers.new("thick", "SOLIDIFY")
    thick.thickness = 0.055
    thick.offset = 0
    # Nothing inside but a visor, and what looks out of its slit.
    f.mesh(*_ball(0, cy - 0.04, cz + 0.02, 0.37, 0.50, 0.30), void, smooth=True, name="void")
    face = [(0, -0.50), (0.17, -0.26), (0.225, 0.02), (0.20, 0.22), (0, 0.33),
            (-0.20, 0.22), (-0.225, 0.02), (-0.17, -0.26)]
    slit = [(-0.165, 0.055), (-0.03, 0.02), (-0.018, -0.30), (0.018, -0.30), (0.03, 0.02), (0.165, 0.055),
            (0.15, 0.10), (0, 0.07), (-0.15, 0.10)]
    move = lambda points: [(x, cy - 0.02 + y) for x, y in points]
    f.plate(move(face), [move(slit)], cz + 0.36, 0.05, 0.02, steel)
    f.blade(0, cy + 0.33, 0, cy - 0.02, 0.12, cz + 0.36, 0.05, steel, 0.5)
    for side in (-1, 1):
        f.mesh(*_ball(side * 0.085, cy + 0.055, cz + 0.30, 0.040, 0.016, 0.02), eyes, name="eye")


def _ball(x, y, z, rx, ry, rz, n=32, m=20):
    rows = []
    for r in range(m + 1):
        polar = math.pi * r / m
        rows.append([(x + rx * math.sin(polar) * math.cos(2 * math.pi * i / n), y + ry * math.cos(polar),
                      z + rz * math.sin(polar) * math.sin(2 * math.pi * i / n)) for i in range(n)])
    return _grid(rows)


def _tube(points, radii, material, name, sides=28, ridges=0.0):
    curve = bpy.data.curves.new(name, "CURVE")
    curve.dimensions = "3D"
    curve.bevel_depth = 1.0
    curve.bevel_resolution = 6
    curve.use_fill_caps = True
    spline = curve.splines.new("NURBS")
    spline.points.add(len(points) - 1)
    for point, at, radius in zip(spline.points, points, radii):
        point.co = (*at, 1)
        point.radius = radius
    spline.use_endpoint_u = True
    spline.order_u = 3
    spline.resolution_u = 12
    return f._link(bpy.data.objects.new(name, curve), material)


def arm(side, m):
    s = side
    shoulder, elbow, wrist, hand = (s * 0.80, 3.62, 0.12), (s * 1.02, 2.78, 0.42), (s * 0.36, 2.52, 0.80), (s * 0.09, 2.46, 0.88)
    _tube([shoulder, (s * 1.0, 3.2, 0.2), elbow], [0.27, 0.23, 0.19], m.iron, "upper arm")
    _tube([elbow, (s * 0.72, 2.62, 0.66), wrist], [0.19, 0.18, 0.125], m.steel, "forearm")
    f.mesh(*_ball(*elbow, 0.215, 0.20, 0.22), m.steel, smooth=True, name="elbow")
    f.blade(elbow[0], elbow[1], elbow[0] + s * 0.50, elbow[1] + 0.13, 0.20, elbow[2], 0.12, m.steel, 0.2)
    # The cuff, and fingers closed over the hilt.
    _tube([(s * 0.50, 2.56, 0.76), wrist, (s * 0.26, 2.50, 0.83)], [0.21, 0.165, 0.13], m.iron, "cuff")
    for finger in range(4):
        y = 2.60 - finger * 0.085 - (0.02 if side > 0 else 0.36) + (0.34 if side < 0 else 0)
        _tube([(s * 0.24, y, 0.84), (s * 0.13, y, 0.99), (-s * 0.06, y - 0.01, 0.985), (-s * 0.12, y - 0.01, 0.87)],
              [0.058, 0.056, 0.052, 0.044], m.steel, "finger")
    # Three plates over the shoulder, the upper one spiked.
    for layer in range(3):
        rows = []
        for r in range(13):
            polar = math.pi * 0.56 * r / 12
            rows.append([(s * (0.84 + 0.05 * layer) + (0.42 - 0.035 * layer) * math.sin(polar) * math.cos(a) * 1.05,
                          3.60 - 0.20 * layer + (0.40 - 0.02 * layer) * math.cos(polar) + 0.10 * math.cos(a) * -s * math.sin(polar),
                          0.12 + (0.46 - 0.03 * layer) * math.sin(polar) * math.sin(a))
                         for a in (2 * math.pi * i / 40 for i in range(40))])
        shell = f.mesh(*_grid(rows), m.iron if layer else m.steel, smooth=True, name="pauldron")
        thick = shell.modifiers.new("thick", "SOLIDIFY")
        thick.thickness = 0.035
        thick.offset = 1
    for x, y, tx, ty in ((0.86, 3.98, 0.98, 4.56), (1.10, 3.86, 1.42, 4.28), (1.22, 3.62, 1.66, 3.80)):
        f.blade(s * x, y, s * tx, ty, 0.17, 0.16, 0.10, m.steel, 0.12)


def sword(m):
    z = 0.93
    # The blade, a groove along it, down to the ground.
    f.mesh([(-0.155, 2.18, z), (0.155, 2.18, z), (0.120, 0.42, z), (0, 0.02, z), (-0.120, 0.42, z),
            (0, 2.18, z + 0.075), (0, 0.42, z + 0.065)],
           [(0, 5, 6, 4), (5, 1, 2, 6), (4, 6, 3), (6, 2, 3), (0, 4, 3, 2, 1)], m.silver, name="sword")
    f.rib([(0, 2.1), (0, 0.9)], z + 0.075, 0.035, m.iron)
    # The guard: two swept blades and a stone where they meet; the grip, the pommel.
    for s in (-1, 1):
        f.blade(s * 0.05, 2.22, s * 0.78, 2.04, 0.19, z, 0.10, m.steel, 0.2)
        f.blade(s * 0.30, 2.18, s * 0.44, 2.44, 0.10, z, 0.06, m.steel, 0.3)
    f.plate(f.star(0, 2.21, 0.20, 0.11, 4), [], z + 0.13, 0.12, 0.03, m.steel)
    f.gem(0, 2.21, 0.13, 0.17, z + 0.12, 0.07, m.stone)
    _tube([(0, 2.25, z), (0, 2.95, z)], [0.062, 0.055], m.cloth, "grip")
    f.plate(f.foil(0, 3.02, 0.155), [], z + 0.07, 0.14, 0.035, m.steel)
    f.gem(0, 3.02, 0.12, 0.12, z + 0.06, 0.06, m.stone, 8)


def build(m, eyes, void):
    robe(m.cape)
    hood(m.cape, void, m.steel, eyes)
    for side in (-1, 1):
        arm(side, m)
    # A gorget under the hood, a tabard with its cross, a belt.
    f.plate([(-0.46, 3.98), (-0.30, 3.62), (0, 3.42), (0.30, 3.62), (0.46, 3.98), (0, 3.86)], [], 0.60, 0.10, 0.03, m.steel)
    f.blade(0, 3.72, 0, 3.05, 0.42, 0.50, 0.10, m.iron, 0.3)
    sword(m)
