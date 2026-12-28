import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bpy, time, numpy as np; from skin import *; from lean import *
D, OUT = sys.argv[sys.argv.index('--')+1:][:2]; t = time.time(); FAR = int(os.environ.get('FAR', 0)); TRI, MOST, GROW, NAME = [(4990, 5, 1.25, 'carpet'), (1300, 3, 1.7, 'carpet_far'), (260, 2, 2.3, 'carpet_farther')][FAR]
r = trace(D, 'm6', .006, .05, lambda P: (np.abs(P[:, 0]) < .66) & (np.abs(P[:, 1]) < .68) & (P[:, 2] < -.02)); v = r['v']; light = .74+.26*np.clip((v[:, 2]+.03)/.12, 0, 1)
px, deep, seen = shown(v, r['blade'], r['at'], pitch=(.6, 1.1)); B = Blades(r, light); base = np.array([0, 0, -.03]); atlas = Atlas(1024, 1024 if FAR == 0 else 512); mesh = Mesh(); used = count = 0
tip = np.array([r['P'][int(p[0])] for p in r['paths']]); root = np.array([r['P'][int(p[min(int(f), len(p)-1)])] for p, f in zip(r['paths'], r['free'])]); lift = tip[:, 2]-root[:, 2]     # what rises counts for more than what lies in the thick of it
worth = px*np.clip(.35+lift/.08, .1, 2)*(np.abs(root[:, 0]) < .72)*(np.abs(root[:, 1]) < .74)
for i in np.argsort(-worth):
    if used >= TRI or worth[i] <= 0: break
    b = B.measure(i, deep[i], extra=.05, maxhalf=.013)
    if b is None or b['c'][:, 2].max() < .0: continue
    n = len(b['c']); b['c'][:, 2] -= .05*np.clip((np.arange(n)/(n-1)-.75)/.25, 0, 1)**1.5+np.maximum(b['c'][-1, 2]-base[2], 0)*np.linspace(0, 1, n)**2; b['half'] = b['half']*np.interp(np.arange(n)/(n-1), [0, .7, 1], [1, 1, .55])   # its foot goes down into the thick of it
    used += ribbon(mesh, atlas, b, base, tol=.006, most=MOST, grow=GROW); count += 1
print('blades kept', count, 'of', len(px), 'triangles', used, round(time.time()-t)); bpy.ops.wm.read_factory_settings(use_empty=True); os.makedirs(OUT, exist_ok=True); save(bpy, mesh, atlas, OUT, NAME, base)
