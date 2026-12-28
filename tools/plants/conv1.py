import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bpy, time, numpy as np; from skin import *; from lean import *
D, OUT = sys.argv[sys.argv.index('--')+1:][:2]; t = time.time(); FAR = int(os.environ.get('FAR', 0)); TRI, RINGS, FULL, THREE, REST, GROW, NAME = [(4990, (20, 6), 220, 560, 2, 1.14, 'grass'), (902, (10, 3), 0, 0, 2, 2.0, 'grass_far'), (720, (8, 2), 0, 0, 2, 2.2, 'lawn'), (300, (8, 2), 0, 0, 2, 3.0, 'lawn_far'), (110, (6, 2), 0, 0, 1, 4.2, 'lawn_farther'), (2400, (14, 4), 60, 220, 2, 1.45, 'grass_mid'), (270, (8, 2), 0, 0, 1, 3.4, 'grass_farther'), (170, (6, 2), 0, 0, 1, 5.6, 'grass_farthest')][FAR]
r = trace(D, 'm1', .006, .05); v = r['v']; o = openness(v); light = .30+.66*np.clip(o, 0, 1)**.9
px, deep, seen = shown(v, r['blade'], r['at']); B = Blades(r, light); base = np.array([v[:, 0].mean(), v[:, 1].mean(), v[:, 2].min()]); atlas = Atlas(1024, 1024); mesh = Mesh()
used = heart(mesh, atlas, v, r['col'], .55+.35*light, base, *RINGS, 60, 1.0, w=1024, h=256, sink=.75, foot=.72); atlas.x, atlas.y, atlas.row = 0, 256, 0; count = 0
LAWN = FAR in (2, 3, 4)        # tufts side by side hide each other's insides: longer blades will do, the heart only from afar
if FAR in (2, 3): mesh, used = Mesh(), 0
if FAR == 4: mesh.V = [base+(np.array(p)-base)*.5 for p in mesh.V]
for i in np.argsort(-px):
    if used >= TRI: break
    b = B.measure(i, deep[i], extra=.17 if LAWN else .07, maxhalf=.0085)
    if b is None: continue
    used += ribbon(mesh, atlas, b, base, tol=.007, most=5 if count < FULL else 3 if count < THREE else REST, grow=GROW); count += 1
print('blades kept', count, 'triangles', used, round(time.time()-t)); bpy.ops.wm.read_factory_settings(use_empty=True); os.makedirs(OUT, exist_ok=True); save(bpy, mesh, atlas, OUT, NAME, base)
