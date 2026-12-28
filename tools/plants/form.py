"""One-sided solid shapes (a flower head, a leaf): the relief seen from one side, a clean whole outline, few triangles."""
import numpy as np
from lean import unit
FOUR = ((1, 0), (-1, 0), (0, 1), (0, -1))
def shift(a, s): return np.roll(a, s, (0, 1))
def dilate(m, n):
    for k in range(n): q = m.copy(); [q.__ior__(shift(m, s)) for s in (FOUR if k % 2 else FOUR+((1, 1), (1, -1), (-1, 1), (-1, -1)))]; m = q
    return m
def erode(m, n): return ~dilate(~m, n)
def biggest(m):
    lab = np.where(m, np.arange(m.size).reshape(m.shape)+1, 0)
    while True:
        q = lab
        for s in FOUR: q = np.maximum(q, shift(q, s))
        q = np.where(m, q, 0)
        if (q == lab).all(): break
        lab = q
    n = np.bincount(lab.ravel()); n[0] = 0; return lab == n.argmax()
def spread(full, *maps, far=14):
    maps = [np.where(full if m.ndim == 2 else full[..., None], m, m[full].mean(0)) for m in maps]; full = full.copy()
    for _ in range(far):
        if full.all(): break
        num = sum(shift(full, s).astype('f8') for s in FOUR); new = ~full & (num > 0)
        for m in maps:
            acc = sum(shift(m, s)*(shift(full, s) if m.ndim == 2 else shift(full, s)[..., None]) for s in FOUR); m[new] = acc[new]/(num[new] if m.ndim == 2 else num[new][:, None])
        full |= new
    return maps
def blur(a, w, n):
    a = a*w
    for _ in range(n): a, w = (a*2+sum(shift(a, s) for s in FOUR))/6, (w*2+sum(shift(w, s) for s in FOUR))/6
    return a/np.maximum(w, 1e-9)
def form(bpy, mesh, atlas, o, ex, ey, ed, p, col, good, px, target, reach=None, tol=.012, near=8, soft=3, hollow=.02, lift=0., shade=(.55, 1.12), openit=1, closeit=3, gain=1.0, grid=2, pick=99):
    q = p-o; x, y, d = q @ ex, q @ ey, q @ ed; pad = 5; g = good & (np.ones(len(x), bool) if reach is None else np.hypot(x, y) < reach); x0, x1 = np.percentile(x[g], [.1, 99.9]); y0, y1 = np.percentile(y[g], [.1, 99.9]); w, h = int((x1-x0)/px)+2*pad+1, int((y1-y0)/px)+2*pad+1
    X, Y = np.floor((x-x0)/px).astype(int)+pad, np.floor((y-y0)/px).astype(int)+pad; inside = (X >= 1) & (X < w-1) & (Y >= 1) & (Y < h-1)
    def paint(m): i = np.nonzero(m & inside)[0]; i = i[np.argsort(d[i])]; Z = np.zeros((h, w)); C = np.zeros((h, w, 3)); F = np.zeros((h, w), bool); Z[Y[i], X[i]] = d[i]; C[Y[i], X[i]] = col[i]; F[Y[i], X[i]] = True; return Z, C, F
    Z, C, F = paint(g); Zf, = spread(F, Z); close = dilate(F, near); m = inside.copy(); m[inside] = (np.abs(d[inside]-Zf[Y[inside], X[inside]]) < tol) & close[Y[inside], X[inside]]
    if reach is not None: m &= np.hypot(x, y) < reach
    Z2, _, F2 = paint(m | g); sil = erode(dilate(F2, closeit), closeit); sil = biggest(dilate(erode(sil, openit), openit)) if openit else biggest(sil); have = F2 & sil; Z2 = np.where(have, Z2, 0); Zf, = spread(have, Z2); Zf = np.where(sil, blur(Zf, sil.astype('f8'), soft), Zf); C, = spread(F & sil, C); Zf, = spread(sil, Zf)
    s = sil.astype('f8'); wide = blur(Zf, s, 40); fine = blur(Zf, s, 6); ao = np.clip(1+(Zf-wide)/hollow*.35+(Zf-fine)/hollow*.8, *shade); dy, dx = np.gradient(blur(Zf, s, 2), px); n = unit(ed[None, None]-ex*dx[..., None]-ey*dy[..., None]+np.array([0, 0, lift])); img = np.clip(C*ao[..., None]*gain, 0, 1); img, = spread(sil, img)
    a = np.where(sil, 1., 0.); a = (a*4+sum(shift(a, k) for k in FOUR))/8; a = np.clip((a-.25)*2, 0, 1); ax, ay = atlas.put(img, a); shape = dilate(sil, 2); gy, gx = np.arange(0, h, grid), np.arange(0, w, grid); ok = shape[np.ix_(gy, gx)]; idx = -np.ones(ok.shape, int); idx[ok] = np.arange(ok.sum()); jj, ii = np.nonzero(ok); depth = Zf[gy[jj], gx[ii]]; V = np.stack([gx[ii]+.5, gy[jj]+.5, depth/px], 1)
    A, B_, D_, E = idx[:-1, :-1], idx[:-1, 1:], idx[1:, :-1], idx[1:, 1:]; T = [np.stack(k, -1)[(np.stack(k, -1) >= 0).all(-1)] for k in ((A, B_, E), (A, E, D_))]; T = np.concatenate(T); me = bpy.data.meshes.new('f'); me.from_pydata(V.tolist(), [], T.tolist()); ob = bpy.data.objects.new('f', me); bpy.context.scene.collection.objects.link(ob); mod = ob.modifiers.new('d', 'DECIMATE'); mod.ratio = min(1., target/len(T)); mod.use_collapse_triangulate = True
    ev = ob.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh(); V = np.array([k.co[:] for k in ev.vertices]); T = np.array([k.vertices[:] for k in ev.polygons]); bpy.data.objects.remove(ob); u, t = V[:, 0], V[:, 1]; ui, ti = np.clip(u.astype(int), 0, w-1), np.clip(t.astype(int), 0, h-1)
    pos = o+ex*((u-pad)*px+x0)[:, None]+ey*((t-pad)*px+y0)[:, None]+ed*(V[:, 2]*px)[:, None]; mesh.add(list(pos), list(n[ti, ui]), [((ax+np.clip(a_, .5, w-.5))/atlas.w, (ay+np.clip(b_, .5, h-.5))/atlas.h) for a_, b_ in zip(u, t)], [tuple(k) for k in T]); return len(T), (w, h)
class Flower:
    """one good flower head taken as the pattern: its picture, and each petal a small bent surface of its own"""
    def __init__(s, atlas, m, f, p, k, n, L, S=232):
        up = np.array([0, 0, 1.]); s.f = f = unit(f); ex = unit(np.cross(up, f)); ey = np.cross(f, ex); q = p-m; x, y, d = q @ ex, q @ ey, q @ f; c = k/255.; a, b = c.max(1), c.min(1); heart = (c[:, 0] > .5) & (c[:, 2] < .45*c[:, 0]) & (c[:, 1] < .82*c[:, 0]); good = (((b > .5) & (a-b < .2)) | heart) & (n @ f > .02) & (np.hypot(x, y) < L*1.12) & (d > -.045); s.W = W = L*1.1
        X, Y = [np.clip(((t/W+1)/2*S).astype(int), 0, S-1) for t in (x, y)]; i = np.nonzero(good)[0]; i = i[np.argsort(d[i])]; face = np.clip(n[i] @ f, 0, 1); C, Z, F = np.zeros((S, S, 3)), np.zeros((S, S)), np.zeros((S, S), bool); C[Y[i], X[i]] = c[i]*np.maximum(.56+.50*face**1.3, np.where(np.hypot(x[i], y[i]) < .36*L, .93, 0))[:, None]; Z[Y[i], X[i]] = d[i]; F[Y[i], X[i]] = True
        sil = biggest(erode(dilate(F, 1), 1)); yy, xx = np.mgrid[0:S, 0:S]; rad = np.hypot(xx-S/2+.5, yy-S/2+.5)/(S/2)*W/L; sil |= rad < .42; F &= sil; C, Z = spread(F, C, Z, far=26); mid = np.median(np.stack([C]+[shift(C, t) for t in FOUR]), 0); C = np.where((C.sum(-1) < .86*mid.sum(-1))[..., None], mid, C)
        far = np.clip(sil*1., 0, 1); al = np.clip(((far*4+sum(shift(far, t) for t in FOUR))/8-.25)*2, 0, 1); s.at = atlas.put(np.clip(C, 0, 1), al); s.S, s.atlas = S, atlas; Zs = blur(Z, sil*1.+1e-6, 4); B = 180; ang = np.arctan2(yy-S/2+.5, xx-S/2+.5); kk = ((ang+np.pi)/(2*np.pi)*B).astype(int) % B; prof = np.array([rad[(kk == j) & sil].max() for j in range(B)]); prof = (np.roll(prof, 1)+2*prof+np.roll(prof, -1))/4
        tips = [j for j in range(B) if prof[j] >= max(prof[(j+t) % B] for t in range(-5, 6))]; tips = [j for a_, j in enumerate(tips) if a_ == 0 or j-tips[a_-1] > 5]; s.petals = []; s.V, s.N, s.R, s.T = [], [], [], []; look = lambda r, a: Zs[int(np.clip((r*L/W*np.sin(a)+1)/2*S, 0, S-1)), int(np.clip((r*L/W*np.cos(a)+1)/2*S, 0, S-1))]/L
        for a_, j in enumerate(tips):
            nxt = tips[(a_+1) % len(tips)]+(B if a_+1 == len(tips) else 0); prv = tips[a_-1]-(B if a_ == 0 else 0); lo = prv+int(np.argmin([prof[t % B] for t in range(prv, j+1)])); hi = j+int(np.argmin([prof[t % B] for t in range(j, nxt+1)])); T = lambda t: (t+.5)/B*2*np.pi-np.pi; al_, am, ah = T(lo), T(j), T(hi); b0 = len(s.V)
            for r, sink in ((.20, .0), (.66, .045), (1.05, .075)):
                for a2, edge in ((al_, 1), (am, 0), (ah, -1)):
                    rr = r*(prof[j] if r > .5 else 1); z = look(min(rr, .9*prof[j]), am)-(sink if edge else 0)-(.02 if r > 1 else 0); s.V.append([rr*np.cos(a2), rr*np.sin(a2), z]); side = np.array([np.sin(am), -np.cos(am), 0])*edge; s.N.append(unit(np.array([0, 0, 1.])+side*.55+np.array([np.cos(am), np.sin(am), 0])*(.12+.3*(r > 1))))
            for u in (0, 3):
                for w in (0, 1): s.T += [(b0+u+w, b0+u+w+1, b0+u+w+4), (b0+u+w, b0+u+w+4, b0+u+w+3)]
        b0 = len(s.V); hr = .27; s.V.append([0, 0, look(0, 0)+.03]); s.N.append([0, 0, 1.])
        for t in range(8): a2 = t*np.pi/4; s.V.append([hr*np.cos(a2), hr*np.sin(a2), look(.3, a2)+.012]); s.N.append(unit(np.array([np.cos(a2)*.8, np.sin(a2)*.8, 1.])))
        s.T += [(b0, b0+1+t, b0+1+(t+1) % 8) for t in range(8)]; s.V, s.N = np.array(s.V), np.array(s.N); s.L = L; s.count = len(tips)
    def place(s, mesh, at, f, L, bend=0., roll=0., lift=.15, far=False):
        up = np.array([0, 0, 1.]); f = unit(np.asarray(f, float)); ex = unit(np.cross(up, f)); ey = np.cross(f, ex); c, d = np.cos(roll), np.sin(roll); E = np.stack([ex*c+ey*d, ey*c-ex*d, f]); V = s.V.copy(); r2 = (V[:, :2]**2).sum(1); V[:, 2] += bend*r2; N = s.N.copy(); N[:, :2] -= 2*bend*V[:, :2]; W = s.W/s.L; uv = [((s.at[0]+np.clip((a/W+1)/2*s.S, .5, s.S-.5))/s.atlas.w, (s.at[1]+np.clip((b/W+1)/2*s.S, .5, s.S-.5))/s.atlas.h) for a, b, _ in s.V]
        if far:                                  # one shallow cone wearing the same picture
            rim = 1.05; edge = float(np.median(V[np.hypot(V[:, 0], V[:, 1]) > .8][:, 2])); P = [np.array([0, 0, V[-9][2]])]+[np.array([rim*np.cos(k*np.pi/3.5), rim*np.sin(k*np.pi/3.5), edge]) for k in range(7)]; mesh.add([np.asarray(at)+(q*L) @ E for q in P], [unit(f+up*lift)]*8, [((s.at[0]+(q[0]/W+1)/2*s.S)/s.atlas.w, (s.at[1]+(q[1]/W+1)/2*s.S)/s.atlas.h) for q in P], [(0, 1+k, 1+(k+1) % 7) for k in range(7)]); return 7
        mesh.add(list(np.asarray(at)+(V*L) @ E), list(unit(N @ E+up*lift)), uv, s.T)
        if not hasattr(s, 'cup'): s.cup = s.atlas.put(np.ones((6, 6, 3))*np.array([.24, .42, .17]), np.ones((6, 6)))
        u = ((s.cup[0]+3)/s.atlas.w, (s.cup[1]+3)/s.atlas.h); low = V[np.hypot(V[:, 0], V[:, 1]) < .25][:, 2].min(); c = [np.array([0, 0, low-.12])]+[np.array([.23*np.cos(k*np.pi/3), .23*np.sin(k*np.pi/3), low-.035]) for k in range(6)]; mesh.add([np.asarray(at)+(k*L) @ E for k in c], [unit(-E[2]*.6+(k*np.array([1, 1, 0])) @ E+up*.5) for k in c], [u]*7, [(0, 1+(k+1) % 6, 1+k) for k in range(6)]); return len(s.T)+6   # the green cup that hides the heart from behind
def card(mesh, atlas, o, ex, ey, ed, p, col, n, px, cells, up=.45, lit=(.42, .72), closeit=2, thin=0, gain=1.0, order=3, clean=None, smooth=0, even=0):
    """a leaf or a plume lying near a plane: a smooth bent surface with its whole outline, every tooth of it, and its relief painted in"""
    q = p-o; x, y, d = q @ ex, q @ ey, q @ ed; x0, x1, y0, y1 = x.min(), x.max(), y.min(), y.max(); pad = 3+closeit+smooth//12; w, h = int((x1-x0)/px)+2*pad+1, int((y1-y0)/px)+2*pad+1; X, Y = ((x-x0)/px).astype(int)+pad, ((y-y0)/px).astype(int)+pad; i = np.argsort(d); C = np.zeros((h, w, 3)); F = np.zeros((h, w), bool); C[Y[i], X[i]] = col[i]*(lit[0]+lit[1]*np.clip(n[i] @ unit(ed+np.array([0, 0, .3])), 0, 1))[:, None]; F[Y[i], X[i]] = True; sil = erode(dilate(F, closeit), closeit) | F
    if clean is not None: i = i[clean[i]]; C[:] = 0; F[:] = False; C[Y[i], X[i]] = col[i]*(lit[0]+lit[1]*np.clip(n[i] @ unit(ed+np.array([0, 0, .3])), 0, 1))[:, None]; F[Y[i], X[i]] = True  # smudges give the shape, not the colour
    if smooth: sil = blur(sil*1., np.ones(sil.shape), smooth) > .5
    if thin: core = biggest(dilate(erode(sil, thin), thin+1)); sil = biggest(sil & dilate(core, 4*thin))
    else: sil = biggest(sil)
    yy, xx = np.nonzero(sil); a, b, c_, e = max(xx.min()-2, 0), min(xx.max()+3, w), max(yy.min()-2, 0), min(yy.max()+3, h); C, F, sil = C[c_:e, a:b], F[c_:e, a:b], sil[c_:e, a:b]; h, w = sil.shape; ox, oy = x0+(a-pad)*px, y0+(c_-pad)*px; C, = spread(F & sil, C, far=12 if clean is None else 60)
    if even: C = np.stack([blur(C[..., z], np.ones(sil.shape), even) for z in range(3)], -1)
    al = np.clip(((sil*4.+sum(shift(sil*1., t) for t in FOUR))/8-.25)*2, 0, 1); al[[0, -1]] = 0; al[:, [0, -1]] = 0; ax, ay = atlas.put(np.clip(C*gain, 0, 1), al)
    u, t = (x-ox)/px/w, (y-oy)/px/h; k = (u > 0) & (u < 1) & (t > 0) & (t < 1); k[k] = sil[np.clip((t[k]*h).astype(int), 0, h-1), np.clip((u[k]*w).astype(int), 0, w-1)]; terms = lambda u, t: np.stack([u**i*t**j for i in range(order+1) for j in range(3) if i+j <= order], -1); i = np.nonzero(k)[0][::max(1, k.sum()//20000)]; f = np.linalg.lstsq(terms(u[i], t[i]), d[i], rcond=None)[0]; depth = lambda u, t: np.clip(terms(u, t) @ f, np.percentile(d[k], 1), np.percentile(d[k], 99))
    nx, ny = cells; V, N, UV, T, idx = [], [], [], [], {}; s2 = dilate(sil, 1)
    def node(i, j):
        if (i, j) not in idx:
            a, b = i/nx, j/ny; z = float(depth(np.array(a), np.array(b))); da = float(depth(np.array(a+.02), np.array(b))-depth(np.array(a-.02), np.array(b)))/(.04*w*px); db = float(depth(np.array(a), np.array(b+.02))-depth(np.array(a), np.array(b-.02)))/(.04*h*px); idx[i, j] = len(V); V.append(o+ex*(ox+a*w*px)+ey*(oy+b*h*px)+ed*z); N.append(unit(unit(ed-ex*da-ey*db)+np.array([0, 0, up]))); UV.append(((ax+np.clip(a*w, .5, w-.5))/atlas.w, (ay+np.clip(b*h, .5, h-.5))/atlas.h))
        return idx[i, j]
    for i in range(nx):
        for j in range(ny):
            q = s2[int(j*h/ny):int(np.ceil((j+1)*h/ny)), int(i*w/nx):int(np.ceil((i+1)*w/nx))]
            if not q.any(): continue
            m, r = q.shape; g, l = np.mgrid[0:m, 0:r]; g, l = (g+.5)/m, (l+.5)/r; c = [node(i, j), node(i+1, j), node(i+1, j+1), node(i, j+1)]; low = q[l >= g].any(); high = q[l < g].any()
            if low: T.append((c[0], c[1], c[2]))
            if high: T.append((c[0], c[2], c[3]))
    mesh.add(V, N, UV, T); return len(T), (w, h)
SIX = [(s, x) for x in range(3) for s in (1, -1)]
def flood(seed, free):
    """everything of `free` that can be walked to from `seed`"""
    now = seed & free
    while True:
        q = now.copy()
        for s, x in SIX: q |= np.roll(q, s, x) & free
        if q.sum() == now.sum(): return now
        now = q
def solid(bpy, mesh, atlas, o, ex, ey, ed, p, col, n, target, vox=.005, close=3, thin=2, px=.0036, up=.3, gain=1.0, relief=.65, clean=None, inset=.6, rounds=36):
    """a thick bumpy thing (a grass plume) as one closed shape: its points filled up, smoothed and brought down to `target` triangles, its bumps painted in from four sides"""
    E = np.stack([ex, ey, ed]); q = (p-o) @ E.T; pad = close+3; base = q.min(0)-pad*vox; k = np.floor((q-base)/vox).astype(int); G = np.zeros(k.max(0)+pad+1, bool); G[tuple(k.T)] = True
    for _ in range(close): G = G | np.any([np.roll(G, s, x) for s, x in SIX], 0)
    for _ in range(close): G = G & np.all([np.roll(G, s, x) for s, x in SIX], 0)
    corner = np.zeros(G.shape, bool); corner[0, 0, 0] = True; G = ~flood(corner, ~G); best = None; H = G
    for _ in range(thin): H = H & np.all([np.roll(H, s, x) for s, x in SIX], 0)
    for _ in range(thin): H = H | np.any([np.roll(H, s, x) for s, x in SIX], 0)
    G = H if H.sum() > .4*G.sum() else G
    left = G.copy()
    while left.any():
        s = np.zeros(G.shape, bool); s[tuple(np.argwhere(left)[len(np.argwhere(left))//2])] = True; w = flood(s, left); left &= ~w
        if best is None or w.sum() > best.sum(): best = w
        if left.sum() < best.sum(): break
    G = best; quads = []
    for x in range(3):
        a, b = [(1, 2), (2, 0), (0, 1)][x]; ua, ub, ux = np.eye(3, dtype=int)[[a, b, x]]
        for s in (1, -1):
            c = np.argwhere(G & ~np.roll(G, -s, x)); c = c+ux*(s == 1); r = [c, c+ua, c+ua+ub, c+ub]; quads.append(np.stack(r if s == 1 else r[::-1], 1))
    quads = np.concatenate(quads); V, idx = np.unique(quads.reshape(-1, 3), axis=0, return_inverse=True); quads = idx.reshape(-1, 4); V = V.astype('f8'); e = np.concatenate([quads[:, [i, (i+1) % 4]] for i in range(4)]); deg = np.bincount(e.ravel(), minlength=len(V))
    for step in range(rounds):                       # smooth without letting it shrink
        acc = np.stack([np.bincount(e[:, 0], V[e[:, 1], a], len(V))+np.bincount(e[:, 1], V[e[:, 0], a], len(V)) for a in range(3)], 1); V = V+(acc/deg[:, None]-V)*(.55 if step % 2 == 0 else -.45)
    me = bpy.data.meshes.new('s'); tri = np.concatenate([quads[:, [0, 1, 2]], quads[:, [0, 2, 3]]]); me.from_pydata(V.tolist(), [], tri.tolist()); ob = bpy.data.objects.new('s', me); bpy.context.scene.collection.objects.link(ob); mod = ob.modifiers.new('d', 'DECIMATE'); mod.use_collapse_triangulate = True; ratio = target/len(tri)
    for _ in range(6):                           # the modifier stops early on a rough shape: ask again for fewer
        mod.ratio = min(1., ratio); bpy.context.view_layer.update(); ev = ob.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh(); W_ = np.array([a.co[:] for a in ev.vertices]); T = np.array([a.vertices[:] for a in ev.polygons])
        if len(T) <= target*1.08: break
        ratio *= max(.35, target/len(T))
    V = W_*vox+base; bpy.data.objects.remove(ob); print('  solid', len(tri), '->', len(T), flush=True)
    fn = np.cross(V[T[:, 1]]-V[T[:, 0]], V[T[:, 2]]-V[T[:, 0]]); N = np.zeros_like(V)
    for a in range(3): np.add.at(N, T[:, a], fn)
    N = unit(N); fn = unit(fn); V = V-N*inset*vox; sides = [(0, 1, 2, 1), (0, 1, 2, -1), (0, 2, 1, 1), (0, 2, 1, -1)]; pick = np.stack([fn[:, a]*s*(1.4 if a == 2 else 1) for _, _, a, s in sides], 1).argmax(1); nl = n @ E.T
    for side, (u, w, a, s) in enumerate(sides):
        t = T[pick == side]
        if not len(t): continue
        used, new = np.unique(t, return_inverse=True); lo = np.minimum(q[:, [u, w]].min(0), V[:, [u, w]].min(0))-2*px; W, H = np.ceil((np.maximum(q[:, [u, w]].max(0), V[:, [u, w]].max(0))+2*px-lo)/px).astype(int)
        face = nl[:, a]*s; i = np.nonzero((face > .05) & (True if clean is None else clean))[0]; i = i[np.argsort(q[i, a]*s)]; X, Y = np.floor((q[i][:, [u, w]]-lo)/px).astype(int).T; C, R, F = np.zeros((H, W, 3)), np.zeros((H, W)), np.zeros((H, W), bool); C[Y, X] = col[i]; R[Y, X] = face[i]; F[Y, X] = True; C, R = spread(F, C, R, far=30); C = C*(1-relief+relief*np.clip(R/np.maximum(blur(R, np.ones((H, W)), 30), .2), .25, 1.35))[..., None]*gain
        at = atlas.put(np.clip(C, 0, 1), np.ones((H, W))); uv = (V[used][:, [u, w]]-lo)/px; mesh.add(list(o+V[used] @ E), list(unit(N[used] @ E+np.array([0, 0, up]))), [((at[0]+np.clip(g, .5, W-.5))/atlas.w, (at[1]+np.clip(h, .5, H-.5))/atlas.h) for g, h in uv], [tuple(z) for z in new.reshape(-1, 3)])
    return len(T), tuple(G.shape)
def lens(mesh, atlas, o, ex, ey, ed, p, col, n, px, cells, clean, closeit=2, thin=2, relief=.45, gain=1.0, up=.35, soft=30):
    """a grass plume: a bulging front and a bulging back that meet at one toothed outline"""
    q = p-o; x, y, d = q @ ex, q @ ey, q @ ed; pad = 5+closeit; x0, y0 = x.min(), y.min(); w, h = int((x.max()-x0)/px)+2*pad+1, int((y.max()-y0)/px)+2*pad+1; X, Y = ((x-x0)/px).astype(int)+pad, ((y-y0)/px).astype(int)+pad; F = np.zeros((h, w), bool); F[Y, X] = True
    sil = erode(dilate(F, closeit), closeit) | F; core = biggest(dilate(erode(sil, thin), thin+1)); sil = biggest(sil & dilate(core, 4*thin)); yy, xx = np.nonzero(sil); a, b, c, e = xx.min()-3, xx.max()+4, yy.min()-3, yy.max()+4; sil = sil[c:e, a:b]; X, Y = X-a, Y-c; h, w = sil.shape; ox, oy = x0+(a-pad)*px, y0+(c-pad)*px; k = (X >= 0) & (X < w) & (Y >= 0) & (Y < h); k[k] = sil[Y[k], X[k]]; one = np.ones(sil.shape); Z, pics = [], []
    for s in (1, -1):
        i = np.nonzero(k & (n @ ed*s > .05))[0]; i = i[np.argsort(d[i]*s)]; D, R, G = np.zeros((h, w)), np.zeros((h, w)), np.zeros((h, w), bool); D[Y[i], X[i]] = d[i]; R[Y[i], X[i]] = n[i] @ ed*s; G[Y[i], X[i]] = True; D, R = spread(G, D, R, far=40); Z.append(blur(D, sil*1.+1e-4, soft))
        j = i[clean[i]]; C, G = np.zeros((h, w, 3)), np.zeros((h, w), bool); C[Y[j], X[j]] = col[j]; G[Y[j], X[j]] = True; C, = spread(G, C, far=40); C = np.stack([blur(C[..., z], one, 3) for z in range(3)], -1); pics.append(np.clip(C*(1-relief+relief*np.clip(R/np.maximum(blur(R, one, 24), .25), .3, 1.3))[..., None]*gain, 0, 1))
    mid = (Z[0]+Z[1])/2; rim = np.clip(blur(sil*1., one, 14)*2-1, 0, 1)**.5; al = np.clip(((sil*4.+sum(shift(sil*1., t) for t in FOUR))/8-.25)*2, 0, 1); near = dilate(sil, 1); nx, ny = cells; total = 0
    for s, z, img in ((1, Z[0], pics[0]), (-1, Z[1], pics[1])):
        z = blur(mid+(z-mid)*rim, one, 6); gy, gx = np.gradient(blur(z, one, 20), px); ax, ay = atlas.put(img, al); V, N, UV, T, idx = [], [], [], [], {}
        def node(i, j):
            if (i, j) not in idx: a, b = i/nx*w, j/ny*h; r, c = min(int(b), h-1), min(int(a), w-1); idx[i, j] = len(V); V.append(o+ex*(ox+a*px)+ey*(oy+b*px)+ed*z[r, c]); N.append(unit(unit(ed-ex*gx[r, c]-ey*gy[r, c])*s+np.array([0, 0, up]))); UV.append(((ax+np.clip(a, .5, w-.5))/atlas.w, (ay+np.clip(b, .5, h-.5))/atlas.h))
            return idx[i, j]
        for i in range(nx):
            for j in range(ny):
                q = near[int(j*h/ny):int(np.ceil((j+1)*h/ny)), int(i*w/nx):int(np.ceil((i+1)*w/nx))]
                if not q.any(): continue
                m, r = q.shape; g, l = np.mgrid[0:m, 0:r]; g, l = (g+.5)/m, (l+.5)/r; c = [node(i, j), node(i+1, j), node(i+1, j+1), node(i, j+1)]
                for t, some in (((c[0], c[1], c[2]), q[l >= g].any()), ((c[0], c[2], c[3]), q[l < g].any())):
                    if some: T.append(t if s == 1 else t[::-1])
        mesh.add(V, N, UV, T); total += len(T)
    return total, (w, h), round(float((Z[0]-Z[1])[sil].mean()), 3)
def tube(mesh, atlas, p, col, n, stations, sides, clean, px=.0027, relief=.6, gain=1.12, up=.25, fat=1.06):
    """a round bumpy body along its own bent middle line, its picture wrapped round it: whole from every side, no cut edge"""
    o = p.mean(0); ax = np.linalg.svd((p-o)[::max(1, len(p)//9000)], full_matrices=False)[2]; ex, ey = ax[0], ax[1]; ed = np.cross(ex, ey); q = (p-o) @ np.stack([ex, ey, ed]).T; a, b = np.percentile(q[:, 0], [.3, 99.7]); L = b-a; at = np.linspace(a, b, stations+2); step = at[1]-at[0]; S = []
    for x in at[1:-1]:
        k = np.abs(q[:, 0]-x) < step*.6; s = q[k] if k.sum() > 30 else q[np.argsort(np.abs(q[:, 0]-x))[:60]]; l, h = np.percentile(s[:, 1:], [2.5, 97.5], axis=0); S.append(np.r_[(l+h)/2, np.maximum((h-l)/2, .004)])
    S = np.array(S); end = [q[q[:, 0] < a+step*.35][:, 1:].mean(0), q[q[:, 0] > b-step*.35][:, 1:].mean(0)]; full = np.vstack([np.r_[end[0], .004, .004], S, np.r_[end[1], .004, .004]]); cut = lambda x: np.stack([np.interp(x, at, full[:, j]) for j in range(4)], -1)
    s = cut(q[:, 0]); y, z = (q[:, 1]-s[:, 0])/s[:, 2], (q[:, 2]-s[:, 1])/s[:, 3]; th = np.arctan2(z, y); around = 2*np.pi*np.sqrt((S[:, 2:]**2).mean()); W, H = int(L/px)+2, max(int(around/px), 10)
    out = np.stack([np.zeros(len(q)), np.cos(th)/s[:, 2], np.sin(th)/s[:, 3]], 1); out = unit(out); face = (n @ np.stack([ex, ey, ed]).T*out).sum(1); i = np.nonzero(face > 0)[0]; i = i[np.argsort((y**2+z**2)[i])]; X, Y = np.clip(((q[:, 0]-a)/L*W).astype(int), 0, W-1), ((th/(2*np.pi)+.5)*H).astype(int) % H
    R, G = np.zeros((H, W)), np.zeros((H, W), bool); R[Y[i], X[i]] = face[i]; G[Y[i], X[i]] = True; R, = spread(G, R, far=20); j = i[clean[i]]; C, G = np.zeros((H, W, 3)), np.zeros((H, W), bool); C[Y[j], X[j]] = col[j]; G[Y[j], X[j]] = True; C, = spread(G, C, far=40); one = np.ones((H, W)); C = np.stack([blur(C[..., k], one, 1) for k in range(3)], -1); img = np.clip(C*(1-relief+relief*np.clip(blur(R, one, 1)/np.maximum(blur(R, one, 24), .25), .3, 1.4))[..., None]*gain, 0, 1); img = np.concatenate([img, img[:2]]); u0, v0 = atlas.put(img, np.ones(img.shape[:2]))
    V, N, UV, T = [], [], [], []; uv = lambda x, t: ((u0+np.clip((x-a)/L*W, .5, W-.5))/atlas.w, (v0+np.clip(t*H, .5, H+1))/atlas.h); put = lambda x, y, z, m, t: (V.append(o+ex*x+ey*y+ed*z), N.append(unit(ex*m[0]+ey*m[1]+ed*m[2]+np.array([0, 0, up]))), UV.append(uv(x, t)))
    for r, x in enumerate(at[1:-1]):
        c = S[r]; g = (full[r+2, 2:]-full[r, 2:]).mean()/(2*step)
        for t in range(sides+1): f = t/sides; w = f*2*np.pi-np.pi; m = unit(np.array([0, np.cos(w)/c[2], np.sin(w)/c[3]])); put(x, c[0]+c[2]*fat*np.cos(w), c[1]+c[3]*fat*np.sin(w), m-np.array([g, 0, 0]), f)
    ring = sides+1; hand = 1
    for r in range(stations-1):
        for t in range(sides): i0 = r*ring+t; T += [(i0, i0+ring+1, i0+1), (i0, i0+ring, i0+ring+1)]
    for r, x, e, s_ in ((0, at[0], end[0], -1), (stations-1, at[-1], end[1], 1)):
        for t in range(sides): f = (t+.5)/sides; put(x, e[0], e[1], np.array([s_, 0, 0.]), f); i0 = r*ring+t; T.append((i0, i0+1, len(V)-1) if s_ == 1 else (i0+1, i0, len(V)-1))
    a_, b_, c_ = [np.array([V[t[k]] for t in T]) for k in range(3)]; out = np.array([N[t[0]] for t in T]); wrong = (np.cross(b_-a_, c_-a_)*out).sum(1) < 0; T = [t[::-1] if w else t for t, w in zip(T, wrong)]; mesh.add(V, N, UV, T); return len(T), (W, H)
def limbs(p, pale, vox=.005, thin=2, least=.02, most=4):
    """the thick body of a plume, and its loose side sprigs: two lists of point numbers"""
    k = np.floor((p-p.min(0))/vox).astype(int)+6; G = np.zeros(k.max(0)+7, bool); G[tuple(k.T)] = True; grow = lambda G: G | np.any([np.roll(G, s, x) for s, x in SIX], 0); trim = lambda G: G & np.all([np.roll(G, s, x) for s, x in SIX], 0)
    for _ in range(2): G = grow(G)
    for _ in range(2): G = trim(G)
    c = np.zeros(G.shape, bool); c[0, 0, 0] = True; G = ~flood(c, ~G); H = G
    def parts(M):
        M = M.copy(); r = []
        while M.any(): s = np.zeros(M.shape, bool); s[np.unravel_index(M.argmax(), M.shape)] = True; w = flood(s, M); M &= ~w; r.append(w)
        return sorted(r, key=lambda w: -w.sum())
    for _ in range(thin): H = trim(H)
    H = parts(H)[0]
    for _ in range(thin+1): H = grow(H)
    body = H[tuple(k.T)]; light = np.zeros(G.shape, bool); light[tuple(k[pale].T)] = True; rest = G & ~H & grow(light); rest = [w for w in parts(rest) if w.sum() > 60]; r = []; tail = False; mid = p[body].mean(0); way = np.linalg.svd((p[body]-mid)[::max(1, body.sum()//5000)], full_matrices=False)[2][0]; s = (p[body]-mid) @ way; lo_, hi_ = s.min(), s.max(); body = body.copy()
    for w in rest:
        i = np.nonzero(w[tuple(k.T)] & ~body & pale)[0]
        if len(i) < 400: continue
        s = (p[i]-mid) @ way; past = (np.percentile(s, 70) > hi_ and s.min() > hi_-.09) or (np.percentile(s, 30) < lo_ and s.max() < lo_+.09); near = np.linalg.norm(np.cross(p[i]-mid, way), axis=1).mean()
        if past and near < .09 and not tail: tail = True; body[i] = True; continue      # the tapering tip belongs to the body
        q = p[i]-p[i].mean(0); e = np.linalg.svd(q[::max(1, len(q)//3000)], full_matrices=False)[2]; z = np.ptp(q @ e.T, axis=0)
        if z[0] > least and z[1] > .012: r.append((z[0]*z[1], i))
    return np.nonzero(body)[0], [i for _, i in sorted(r, key=lambda a: -a[0])[:most]]
