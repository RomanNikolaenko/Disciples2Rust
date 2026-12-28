import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bpy, time, numpy as np; from skin import *; from lean import *
D, OUT = sys.argv[sys.argv.index('--')+1:][:2]; t = time.time(); FAR = bool(os.environ.get('FAR')); LESS = int(os.environ.get('LESS', 0)); r = trace(D, 'm5', .006, .04); v, c, nrm = r['v'].astype('f8'), r['col']/255., r['nrm']; z0 = v[:, 2].min()
C = np.array([[.02, .345], [.36, .235], [-.42, .165], [-.42, -.42], [.25, -.425]]); TALL = [1.3, .98, .95, .66, .56]; clump = np.linalg.norm(v[:, None, :2]-C[None], axis=2).argmin(1)
lab = np.load(f'{D}/m5_islands.npz')['arr_0']; _, inv, n = np.unique(lab, return_inverse=True, return_counts=True); order, cut = np.argsort(inv, kind='stable'), np.r_[0, np.cumsum(n)]; size = np.argsort(-n)
seeds = [order[cut[k]:cut[k+1]] for k in size[2:] if n[k] >= 300]; inseed = n[inv] < 20000; print('seed heads', len(seeds))
blade = np.where(inseed, -1, r['blade']); r['blade'] = blade; keepv = ~inseed; o = cached(f'{D}/m5_open.npz', lambda: (openness(v),))[0]; light = .42+.60*np.clip(o, 0, 1)**.9
px, deep = cached(f'{D}/m5_shown_{int(np.nonzero(inseed)[0].sum()) % 10**9}.npz', lambda: shown(v[keepv], blade[keepv], r['at'][keepv])[:2]); B = Blades(r, light); atlas = Atlas(1024, 1024); mesh = Mesh(); used = 0; print('ready', round(time.time()-t))
for k, (q, h) in enumerate(zip(C, TALL)): w = (clump == k) & (np.linalg.norm(v[:, :2]-q, axis=1) < .3); used += heart(mesh, atlas, v[w], r['col'][w], np.full(w.sum(), .92), np.array([q[0], q[1], z0]), *((7, 2) if FAR else (10, 6)), 44, 1.0, w=200, h=256, squash=.12/h, sink=.8, foot=.75, most=.15, deep=.7, nrm=nrm[w])
print('hearts', used); n0 = used
full = Surface(D, 'm5')
q = full.points(inseed, nrm, .0018, True); piece = inv[q[3]]; by = np.argsort(piece, kind='stable'); at = np.searchsorted(piece[by], np.arange(len(n)+1))
for m, k in enumerate(size[2:2+len(seeds)][:14 if LESS else 36 if FAR else 120]):
    g = by[at[k]:at[k+1]]
    if len(g) > 300: used += frond(mesh, atlas, q[0][g], q[1][g], q[2][g], stations=2 if FAR else 5 if m < 34 else 3, w=40, h=64, faces=1, dark=.62)[0]
print('seeds', used-n0, round(time.time()-t)); atlas.x, atlas.y, atlas.row = 0, atlas.y+atlas.row, 0; count = 0; P = r['P']
for i in np.argsort(-px):
    if used >= (LESS or 1300 if FAR else 4990): break
    if px[i] < 1: break
    b = B.measure(i, deep[i], extra=.06, cap=1.35, maxhalf=.012)
    if b is None: continue
    if atlas.y+SY > atlas.h: break
    q = C[clump[r['cells_near'][i]]] if 'cells_near' in r else C[np.linalg.norm(C-P[r['paths'][i][-1]][:2], axis=1).argmin()]
    used += ribbon(mesh, atlas, b, np.array([q[0], q[1], z0]), tol=.008, most=2 if FAR else 4 if count < 170 else 3 if count < 400 else 2, grow=2.9 if LESS else 1.8 if FAR else 1.05); count += 1
print('blades kept', count, 'triangles', used, round(time.time()-t)); bpy.ops.wm.read_factory_settings(use_empty=True); save(bpy, mesh, atlas, OUT, 'tall_farther' if LESS else 'tall_far' if FAR else 'tall', np.array([0, 0, z0]))
