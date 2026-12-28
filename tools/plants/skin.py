# skin.py -- a dense plant mesh taken apart: which blade every vertex belongs to, how open
# to the sky it is, and how much of each blade shows from around
import numpy as np, heapq, time, os
def trace(D, name, vox, own, foot=None):                    # foot: which points blades grow from (the lowest, unless told)
    path = f'{D}/{name}_skin_{vox}_{own}.npz'
    if os.path.exists(path): return dict(np.load(path, allow_pickle=True))
    t = time.time(); z = np.load(f'{D}/{name}.npz'); v, tri, uv = z['v'].astype('f4'), z['tri'], z['uv']; tex = np.load(f'{D}/{name}_tex.npy'); S = tex.shape[0]
    corner = np.zeros((len(v), 2), 'f4'); corner[tri.reshape(-1)] = uv.reshape(-1, 2); px = np.clip((corner*S).astype(int), 0, S-1); col = tex[px[:, 1], px[:, 0]]
    fn = np.cross(v[tri[:, 1]]-v[tri[:, 0]], v[tri[:, 2]]-v[tri[:, 0]]); nrm = np.stack([sum(np.bincount(tri[:, k], fn[:, i], len(v)) for k in range(3)) for i in range(3)], 1); nrm /= np.maximum(np.linalg.norm(nrm, axis=1, keepdims=True), 1e-12)
    k = np.floor((v-v.min(0))/vox).astype('i8'); k = k[:, 0]+(k[:, 1] << 20)+(k[:, 2] << 40); _, cell = np.unique(k, return_inverse=True); n = cell.max()+1; cnt = np.bincount(cell)
    P = np.stack([np.bincount(cell, v[:, i])/cnt for i in range(3)], 1); e = np.concatenate([tri[:, :2], tri[:, 1:], tri[:, ::2]]); e = np.sort(cell[e], 1); e = e[e[:, 0] != e[:, 1]]; e = np.unique(e[:, 0]*n+e[:, 1]); e = np.stack([e//n, e % n], 1)
    both = np.concatenate([e, e[:, ::-1]]); both = both[np.argsort(both[:, 0], kind='stable')]; start = np.searchsorted(both[:, 0], np.arange(n+1)); nb = both[:, 1]; w = np.linalg.norm(P[both[:, 0]]-P[nb], axis=1)
    A, N, W = start.tolist(), nb.tolist(), w.tolist(); low = foot(P) if foot else P[:, 2] < P[:, 2].min()+.04*np.ptp(P[:, 2]); d = np.where(low, 0, np.inf).tolist(); pred = [-1]*n; q = [(0.0, int(i)) for i in np.nonzero(low)[0]]; heapq.heapify(q)
    while q:
        a, i = heapq.heappop(q)
        if a > d[i]: continue
        for k in range(A[i], A[i+1]):
            j = N[k]; b = a+W[k]
            if b < d[j]: d[j] = b; pred[j] = i; heapq.heappush(q, (b, j))
    d = np.array(d); fin = np.isfinite(d); far = np.full(n, -1.0); np.maximum.at(far, both[:, 0], np.where(fin[nb], d[nb], -1)); cand = np.nonzero(fin & (d > far) & (d > 0))[0]; cand = cand[np.argsort(-d[cand])]
    owner = np.full(n, -1); at = np.zeros(n, int); paths = []; free = []
    for c in cand.tolist():
        p = [c]; k = c
        while pred[k] >= 0 and owner[pred[k]] < 0: k = pred[k]; p.append(k)
        if pred[k] >= 0: end = pred[k]
        else: end = k
        if d[c]-d[end] < own: continue
        owner[p] = len(paths); at[p] = np.arange(len(p)); m = len(p); k = p[-1]
        while pred[k] >= 0: k = pred[k]; p.append(k)
        paths.append(np.array(p)); free.append(m)
    # the rest of the cells go with the path they hang on
    ptr = np.where((owner >= 0) | (np.array(pred) < 0), np.arange(n), np.array(pred))
    while True:
        nxt = ptr[ptr]
        if (nxt == ptr).all(): break
        ptr = nxt
    owner, at = owner[ptr], at[ptr]
    r = dict(v=v, col=col, nrm=nrm.astype('f4'), P=P.astype('f4'), d=d, blade=owner[cell].astype('i4'), at=at[cell].astype('i4'), paths=np.array(paths, dtype=object), free=np.array(free))
    np.savez(path, **r); print('traced', name, 'cells', n, 'blades', len(paths), round(time.time()-t), flush=True); return r
def openness(v, size=72, reach=.55, dense=1.0):
    """0..1 for every vertex: how much sky it sees through the plant around it"""
    lo, hi = v.min(0), v.max(0); step = (hi-lo).max()/size; dim = np.ceil((hi-lo)/step).astype(int)+1; k = np.clip(((v-lo)/step).astype(int), 0, dim-1); g = np.zeros(dim); np.add.at(g, tuple(k.T), 1); g = np.minimum(g/np.percentile(g[g > 0], 70), 1.5)
    way = [(np.cos(a)*np.sin(p), np.sin(a)*np.sin(p), np.cos(p)) for p, m in ((0, 1), (.6, 6), (1.15, 9)) for a in np.arange(m)*2*np.pi/m]; out = np.zeros(dim); pad = np.pad(g, 1); I = np.stack(np.meshgrid(*[np.arange(x) for x in dim], indexing='ij'), -1).reshape(-1, 3)
    for w in way:
        s = np.zeros(len(I))
        for j in range(2, int(reach*size), 2): q = np.clip(np.round(I+np.array(w)*j).astype(int)+1, 0, np.array(dim)+1); s += pad[tuple(q.T)]*2
        out += (np.exp(-s*.09*dense)*(.35+.65*w[2])).reshape(dim)
    return (out/sum(.35+.65*w[2] for w in way))[tuple(k.T)]
def shown(v, blade, at, views=10, side=620, pitch=(.45, .75)):
    """pixels each blade shows, and the farthest station down it that still shows, seen from around"""
    n = blade.max()+1; px = np.zeros(n); deep = np.zeros(n); c = (v.min(0)+v.max(0))/2; R = np.linalg.norm(np.ptp(v, 0))/2; seen = np.zeros(len(v), 'u1')
    for i in range(views):
        a = i*2*np.pi/views; p = pitch[i % len(pitch)]; f = np.array([np.cos(a)*np.cos(p), np.sin(a)*np.cos(p), np.sin(p)]); r = np.array([-np.sin(a), np.cos(a), 0]); u = np.cross(f, r); q = v-c
        x = ((q @ r/R+1)/2*side).astype(int); y = ((q @ u/R+1)/2*side).astype(int); o = np.argsort(q @ f); img = np.full(side*side, -1); img[y[o]*side+x[o]] = o; o = img[img >= 0]; seen[o] = np.minimum(seen[o]+1, 200)
        b = blade[o]; ok = b >= 0; px += np.bincount(b[ok], minlength=n); 
        order = np.lexsort((at[o][ok], b[ok])); bb, aa = b[ok][order], at[o][ok][order]; cut = np.searchsorted(bb, np.arange(n+1)); has = cut[1:] > cut[:-1]; idx = cut[:-1]+((cut[1:]-cut[:-1])*.93).astype(int); deep[has] = np.maximum(deep[has], aa[np.minimum(idx[has], len(aa)-1)])
    return px, deep, seen
class Surface:
    """the plant's whole surface, not its corners alone: many points on each triangle, colored from the texture"""
    def __init__(s, D, name): z = np.load(f'{D}/{name}.npz'); s.v, s.tri, s.uv, s.tex = z['v'].astype('f8'), z['tri'], z['uv'], np.load(f'{D}/{name}_tex.npy')
    def points(s, mask, nrm, step=.0011, whose=False):
        t = np.nonzero(mask[s.tri].all(1))[0]; T = s.tri[t]; a, b, c = (s.v[T[:, i]] for i in range(3)); long = np.maximum(np.linalg.norm(b-a, axis=1), np.maximum(np.linalg.norm(c-a, axis=1), np.linalg.norm(c-b, axis=1))); P, C, N, I = [], [], [], []; S = s.tex.shape[0]
        n = np.clip(np.ceil(long/step).astype(int), 1, 12)
        for k in np.unique(n):
            m = n == k; g = [(i/k, j/k) for i in range(k+1) for j in range(k+1-i)] if k > 1 else [(1/3, 1/3)]
            for x, y in g:
                w = (1-x-y, x, y); P.append(sum(q[m]*u for q, u in zip((a, b, c), w))); q = sum(s.uv[t[m], i]*u for i, u in enumerate(w)); p = np.clip((q*S).astype(int), 0, S-1); C.append(s.tex[p[:, 1], p[:, 0]]); N.append(sum(nrm[T[m, i]]*u for i, u in enumerate(w))); I.append(T[m, 0])
        return (np.concatenate(P), np.concatenate(C), np.concatenate(N))+((np.concatenate(I),) if whose else ())

def cached(path, make):
    """the slow answers, kept on disk between runs"""
    import os
    if not os.path.exists(path): np.savez(path, *make())
    z = np.load(path); return [z[k] for k in z.files]
def islands(tri, n):
    """which loose piece each corner belongs to"""
    lab = np.arange(n)
    while True:
        m = lab[tri].min(1); new = lab.copy()
        for a in range(3): np.minimum.at(new, lab[tri[:, a]], m)
        new = new[new]; new = new[new]; new = new[lab]
        if (new == lab).all(): return lab
        lab = new
