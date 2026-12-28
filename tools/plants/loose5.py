import sys, os, time; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np; from skin import *
D = sys.argv[1]; t = time.time(); z = np.load(f'{D}/m5.npz'); v = z['v']; tri = z['tri']; r = trace(D, 'm5', .006, .04); lab = cached(f'{D}/m5_islands.npz', lambda: (islands(tri, len(v)),))[0]; u, inv, n = np.unique(lab, return_inverse=True, return_counts=True); print('pieces', len(u), round(time.time()-t)); o = np.argsort(-n); c = r['col']/255.; b = r['blade']; order = np.argsort(inv, kind='stable'); cut = np.r_[0, np.cumsum(n)]
print('no blade', (b < 0).mean())
for k in o[:46]: i = order[cut[k]:cut[k+1]]; print(n[k], 'mid', np.round(v[i].mean(0), 2), 'size', np.round(np.ptp(v[i], 0), 2), 'color', np.round(c[i].mean(0), 2), 'unreached', round(float((b[i] < 0).mean()), 2))
print('sizes', n[o][46:200:10], 'high pale unreached', ((b < 0) & (v[:, 2] > -.2)).sum())
