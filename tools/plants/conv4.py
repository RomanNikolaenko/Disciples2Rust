import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bpy, time, numpy as np; from skin import *; from lean import *; from leaves4 import leaves; from form import card, tube, limbs, Flower
D, OUT = sys.argv[sys.argv.index('--')+1:][:2]; t = time.time(); FAR = bool(os.environ.get('FAR')); LESS = int(os.environ.get('LESS', 0)); r = trace(D, 'm4', .006, .05); v, c, nrm = r['v'].astype('f8'), r['col']/255., r['nrm']; hi, lo = c.max(1), c.min(1)
orange = (c[:, 0] > .5) & (c[:, 2] < .45*c[:, 0]) & (c[:, 1] < .86*c[:, 0]) & (c[:, 1] > .25*c[:, 0]); white = (lo > .42) & (hi-lo < .25); petal = white | orange
M = np.array([[-.208, .042, -.034], [-.13, -.037, -.361], [-.385, .068, -.196], [.234, -.033, -.545], [-.006, -.117, -.565], [-.279, -.046, -.563], [-.161, .039, -.143]]); F = []
for m in M: d = np.linalg.norm(v-m, axis=1); f = nrm[orange & (d < .035)].mean(0); F.append(f/np.linalg.norm(f))
F = np.array(F); far = []; REACH = [.088, .108, .1, .112, .105, .09, .11]
for m, f, reach in zip(M, F, REACH): h = (v-m) @ f+.015; rad = np.linalg.norm(v-m-((v-m) @ f)[:, None]*f, axis=1); far.append(np.where((rad < reach) & (np.abs(h) < .075), rad**2+(1.6*h)**2, 9.))
far = np.array(far); near = far.argmin(0); inhead = far.min(0) < 9; notgreen = ~((c[:, 1] > 1.06*c[:, 0]) & (c[:, 1] > 1.12*c[:, 2])); heads = petal & inhead; heads |= inhead & notgreen & (lo > .3); stray = np.zeros(len(v), bool); scrap = petal & (v[:, 2] < -.6) & ~heads
pale = (lo > .27) & (hi-lo < .17) & (v[:, 2] > -.5) & (v[:, 0] > .12) & ~heads; seeds = [np.nonzero(pale)[0][g] for g in clusters(v[pale], .014, 6000)]; seeds = [g for g in seeds if np.ptp(v[g], 0).max() > .08 and np.percentile(np.linalg.norm(v[g]-v[g].mean(0), axis=1), 50) > .02]; inseed = np.zeros(len(v), bool)
def grown(g, by=.03):                           # the whole plume: what lies right beside its pale part
    k = np.floor(v/.006).astype(int); a, b = v[g].min(0)-.03, v[g].max(0)+.03; i = np.nonzero(((v > a) & (v < b)).all(1) & ~heads)[0]; o = np.floor(a/.006).astype(int)-4; G = np.zeros(np.floor(b/.006).astype(int)-o+6, bool); G[tuple((k[g]-o).T)] = True
    for _ in range(int(by/.006+.5)): G = G | np.any([np.roll(G, s, x) for x in range(3) for s in (1, -1)], 0)
    return i[G[tuple((k[i]-o).T)] & (hi[i]-lo[i] < .25)]
plumes = [grown(g) for g in seeds]; inplume = np.zeros(len(v), bool)
for g in plumes: inplume[g] = True
for g in seeds: inseed[g] = True; print('seed head', len(g), np.round(v[g].mean(0), 2), np.round(np.ptp(v[g], 0), 2))
side = petal & ~heads & (np.abs(v-np.array([.073, .048, -.537])) < np.array([.07, .085, .12])).all(1); print('side daisy', side.sum()); broad = []
for g in leaves(v, c):
    if v[g].mean(0)[2] > -.4 or len(g) < 650 or c[g, 0].mean() > .375 or (v[g].mean(0)[0] > .1 and v[g].mean(0)[2] > -.6): continue
    broad += [g[q] for q in pieces(v[g], nrm[g], len(g)//1500)] if len(g) > 4000 else [g]
inleaf = np.zeros(len(v), bool)
for g in broad: inleaf[g] = True
inleaf &= ~(heads | side); drop = heads | scrap | stray | inseed | side | inleaf; r['blade'] = np.where(drop, -1, r['blade']); P = r['P']; cellhead = np.zeros(len(P), bool)
for m, f in zip(M, F): h = (P-m) @ f; cellhead |= (np.linalg.norm(P-m-h[:, None]*f, axis=1) < .11) & (np.abs(h+.01) < .05)
keepv = ~drop; o = cached(f'{D}/m4_open.npz', lambda: (openness(v),))[0]; light = .38+.58*np.clip(o, 0, 1)**.9; px, deep = cached(f'{D}/m4_shown_{int(np.nonzero(drop)[0].sum()) % 10**9}.npz', lambda: shown(v[keepv], r['blade'][keepv], r['at'][keepv])[:2]); B = Blades(r, light); z0 = v[:, 2].min(); base = np.array([0, 0, z0]); atlas = Atlas(1024, 1024); mesh = Mesh(); used = 0
cc = full_points = lambda m: full.points(m); up = np.array([0, 0, 1.])
def petalish(k): k = k/255.; a, b = k.max(1), k.min(1); return ((b > .5) & (a-b < .2)) | ((k[:, 0] > .5) & (k[:, 2] < .45*k[:, 0]) & (k[:, 1] < .82*k[:, 0]) & (k[:, 1] > .3*k[:, 0]))
regions = []
for i, (m, f, reach) in enumerate(zip(M, F, REACH)): h = (v-m) @ f; rad = np.linalg.norm(v-m-h[:, None]*f, axis=1); regions.append((rad < reach*1.12) & (np.abs(h+.012) < .075) & ((near == i) | ~heads))
broad = [g for g in broad if len(g) >= 900 and np.linalg.norm(v[g].mean(0)-[-.06, .11, -.49]) > .05]; near_any = regions[1] | inleaf | np.any([((v > v[g].min(0)-.05) & (v < v[g].max(0)+.05)).all(1) for g in seeds], 0); print('regions', near_any.sum(), round(time.time()-t))
class Cloud:
    p, k, n, who = cached(f'{D}/m4_cloud_{int(np.nonzero(near_any)[0].sum()) % 10**9}.npz', lambda: Surface(D, 'm4').points(near_any, nrm, .0012, True))
    def points(s, w): i = np.nonzero(w[s.who])[0]; return s.p[i], s.k[i], s.n[i], s.who[i]
full = Cloud(); print('cloud', len(full.p), round(time.time()-t))
flowers = []
for i, L in ((1, .1),): q = full.points(regions[i]); flowers.append(Flower(atlas, M[i], F[i], *q[:3], L)); print('pattern', i, 'petals', flowers[-1].count, 'triangles', len(flowers[-1].T))
SIZE = [.074, .1, .089, .104, .094, .078, .086]; BEND = [-.3, 0, -.22, -.06, -.2, 0, -.05]; OF = [0]*7; ROLL = [.9, 0, 1.3, 2.3, 3.4, 4.5, 5.4]
for m, f, L, b, k, a in zip(M, F, SIZE, BEND, OF, ROLL): used += flowers[k].place(mesh, m, f, L, b, a, far=FAR)
w = side & orange; used += flowers[0].place(mesh, v[w].mean(0), [.80, .42, .42], .088, -.12, 1.7, far=FAR); print('daisies', used)
def flat(g, px, cells, good=None, **o):
    mine = np.zeros(len(v), bool); mine[g] = True; q = full.points(mine); p, k, n = q[0], q[1]/255., q[2]; m = p.mean(0); ax = np.linalg.svd((p-m)[::max(1, len(p)//9000)], full_matrices=False)[2]; side = np.array([.5, -.5, .7]); ed = ax[2]*(1 if ax[2] @ side >= 0 else -1)
    if good is not None: o['clean'] = good(k)
    ey = unit(np.cross(ed, ax[0])); a, s = card(mesh, atlas, m, ax[0], ey, ed, p, k, n, px, cells, **o)
    return a, s
for g, (st, sd), cells in zip(plumes, ((3, 4),)*4 if FAR else ((10, 6), (8, 6), (8, 6), (6, 6)), ((4, 2), (4, 2), (3, 2), (3, 1)) if FAR else ((9, 4), (7, 4), (7, 3), (6, 3))):
    mine = np.zeros(len(v), bool); mine[g] = True; q = full.points(mine); p, k, n = q[0], q[1]/255., q[2]; pale_ = lambda k: (k.min(1) > .27) & (np.ptp(k, 1) < .17); ok_ = pale_(k); body, _ = limbs(p, ok_); z, s = tube(mesh, atlas, p[body], k[body], n[body], st, sd, ok_[body], fat=.74)
    y, e = flat(g, .0021, cells, good=pale_, closeit=1, thin=2, lit=(.72, .42), gain=1.22, even=1); used += z+y; print('plume', z, s, 'outline', y, e)
for g in broad: n, s = flat(g, .004, (1, 1) if FAR else (3, 2), good=lambda k: (k[:, 1] > 1.25*k[:, 0]) & (k[:, 1] > 1.55*k[:, 2]), up=.8, lit=(.6, .5), closeit=10, gain=1.05, order=2, smooth=70, even=24); used += n; print('leaf', n, s, np.round(v[g].mean(0), 2))
print('leaves', len(broad), used, round(time.time()-t))
tufts = np.array([[-.15, -.27], [-.26, .27], [.17, .04]]); which = np.linalg.norm(v[:, None, :2]-tufts[None], axis=2).argmin(1); green = keepv & (c[:, 1] > c[:, 0]*.98) & (v[:, 2] < -.5)
for i, q in enumerate(tufts): tufts[i] = np.median(v[keepv & (v[:, 2] < -.84) & (v[:, 2] > -.92) & (np.linalg.norm(v[:, :2]-q, axis=1) < .16), :2], 0)
print('tufts', np.round(tufts, 2))
for i, q in enumerate(tufts): w = green & (which == i) & (np.linalg.norm(v[:, :2]-q, axis=1) < .36); used += heart(mesh, atlas, v[w], r['col'][w], .62+.38*light[w], np.array([q[0], q[1], z0]), *((7, 2) if FAR else (10, 3)), 34, .9, w=336, h=80, sink=.85, foot=.45, most=.125, floor=.8)
print('hearts done', used, 'atlas row', atlas.y, round(time.time()-t)); count = 0; atlas.x, atlas.y, atlas.row = 0, atlas.y+atlas.row, 0; mid = np.array([0, 0, z0])
col_of = np.zeros((len(r['paths']), 3)); num = np.maximum(np.bincount(r['blade'][keepv & (r['blade'] >= 0)], minlength=len(col_of)), 1); ok = keepv & (r['blade'] >= 0)
for a in range(3): col_of[:, a] = np.bincount(r['blade'][ok], c[ok, a], len(col_of))/num
share = np.bincount(r['blade'][ok], inplume[ok]*1., len(col_of))/num
for i in np.argsort(-px):
    if used >= (LESS or 1100 if FAR else 4990): break
    if px[i] < 1: break
    leaf = col_of[i][2] > .5*col_of[i][1] and col_of[i][1] > 1.35*col_of[i][0]; tall = P[r['paths'][i][0]][2] > -.45
    if px[i] > 0 and share[i] > .5: continue
    way = P[r['paths'][i]]; h = np.einsum('ijk,jk->ij', way[:, None]-M[None], F); off = np.linalg.norm(way[:, None]-M[None]-h[..., None]*F[None], axis=2)
    if ((off < .42*np.array(SIZE)) & (h > -.01) & (h < .06)).any(): continue    # nothing may lie across a flower's heart
    b = B.measure(i, deep[i], extra=.05, cap=2.0 if leaf else 1.5 if tall else 1.2, maxhalf=.03 if leaf else .022 if tall else .008, head=cellhead)
    if b is None or ((b['strip'].min(2) > .3) & (np.ptp(b['strip'], 2) < .16)).mean() > .25 or ((b['strip'][..., 0] > .33) & (b['strip'][..., 1] < .86*b['strip'][..., 0])).mean() > .03: continue
    if atlas.y+2*SY > atlas.h: print('atlas full'); break
    used += ribbon(mesh, atlas, b, mid, tol=.007, most=2 if FAR else (6 if tall else 4) if count < 160 else 3 if count < 500 else 2, grow=(1.5 if tall or leaf else 2.1)*(1.5 if LESS else 1) if FAR else 1.0 if tall or leaf else 1.3); count += 1
print('blades kept', count, 'triangles', used, round(time.time()-t)); bpy.ops.wm.read_factory_settings(use_empty=True); save(bpy, mesh, atlas, OUT, 'meadow_farther' if LESS else 'meadow_far' if FAR else 'meadow', base)
