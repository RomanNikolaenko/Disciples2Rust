import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np; from skin import *; from lean import clusters
def leaves(v, c, size=.006, half=5, wide=.4, thin=.22):
    """the broad leaves: leaf-green cells lying in a flat patch, unlike a stem, which runs one way"""
    m = np.nonzero((c[:, 2] > .4*c[:, 1]) & (c[:, 1] > 1.3*c[:, 0]))[0]; k = np.floor((v[m]-v[m].min(0))/size).astype(int)+half+1; shape = k.max(0)+half+2; u, inv = np.unique(np.ravel_multi_index(k.T, shape), return_inverse=True); p = np.stack(np.unravel_index(u, shape), 1).astype('f8')
    def box(x):
        g = np.zeros(shape, 'f8'); g[tuple(p.astype(int).T)] = x
        for a in range(3):
            q = np.cumsum(g, a); g = np.zeros_like(q); s = [slice(None)]*3; hi, lo, to = s.copy(), s.copy(), s.copy(); hi[a] = slice(2*half+1, None); lo[a] = slice(None, -(2*half+1)); to[a] = slice(half+1, -half); g[tuple(to)] = q[tuple(hi)]-q[tuple(lo)]
        return g[tuple(p.astype(int).T)]
    n = np.maximum(box(np.ones(len(p))), 1); mean = np.stack([box(p[:, a])/n for a in range(3)], 1); C = np.zeros((len(p), 3, 3))
    for a in range(3):
        for b in range(a, 3): C[:, a, b] = C[:, b, a] = box(p[:, a]*p[:, b])/n-mean[:, a]*mean[:, b]
    l = np.linalg.eigvalsh(C); flat = (l[:, 1] > wide*l[:, 2]) & (l[:, 0] < thin*l[:, 2]) & (n > 45); i = m[flat[inv.ravel()]]; return [i[q] for q in clusters(v[i], .009, 500)]
if __name__ == '__main__':
    r = trace(sys.argv[1], 'm4', .006, .05); v, c = r['v'].astype('f8'), r['col']/255.
    for q in leaves(v, c)[:24]: p = v[q]-v[q].mean(0); u, s, vt = np.linalg.svd(p[::3], full_matrices=False); print(len(q), 'mid', np.round(v[q].mean(0), 2), 'axes', np.round(s/np.sqrt(len(p[::3]))*3.4, 3), 'facing', np.round(vt[2], 2), 'color', np.round(c[q].mean(0), 2))
