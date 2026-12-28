# ground6.py -- D out.npz : what is seen of the carpet's thick bottom from above, as a tileable surface
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__))); import numpy as np; from skin import cached
D, OUT = sys.argv[1:3]; PX = 1024; UNITS = 1.36; TILES = 1.7        # units of the model that make a tile; tiles one repeat covers
CAP = .055                                                           # what stands higher is a blade of its own
def layers():
    z = np.load(f'{D}/m6.npz'); v, tri, uv, tex = z['v'], z['tri'], z['uv'], np.load(f'{D}/m6_tex.npy'); S = tex.shape[0]; n = int(1.32*PX/(TILES*UNITS))
    a, b, c = v[tri[:, 0]], v[tri[:, 1]], v[tri[:, 2]]; p = (a+b+c)/3; ok = (p[:, 2] < CAP) & (p[:, 2] > -.1) & (np.abs(p[:, 0]) < .66) & (np.abs(p[:, 1]) < .66); p, nn = p[ok], np.cross(b[ok]-a[ok], c[ok]-a[ok]); w = np.linalg.norm(nn, axis=1); nn /= np.maximum(w, 1e-12)[:, None]
    q = np.clip((uv[ok].mean(1)*S).astype(int), 0, S-1); c = (tex[q[:, 1], q[:, 0]]/255.)**2.2; up = nn[:, 2] > -.1; p, nn, c = p[up], nn[up], c[up]; k = np.clip(((p[:, 1]/1.32+.5)*n).astype(int), 0, n-1)*n+np.clip(((p[:, 0]/1.32+.5)*n).astype(int), 0, n-1)
    H = np.full(n*n, -9.); np.maximum.at(H, k, p[:, 2]); top = p[:, 2] > H[k]-.006; k, c, nn = k[top], c[top], nn[top]; m = np.bincount(k, minlength=n*n); f = lambda x: np.stack([np.bincount(k, x[:, i], n*n) for i in range(3)], 1).reshape(n, n, 3)/np.maximum(m, 1).reshape(n, n, 1)
    return H.reshape(n, n), f(c), f(nn), m.reshape(n, n)
H, C, N, m = cached(f'{D}/m6_top.npz', layers); print('patch', H.shape, 'empty', (m == 0).mean())
def blur(a, s):                                  # wraps around
    f = np.fft.fft2(a, axes=(0, 1)); k = np.exp(-2*(np.pi*s)**2*(np.fft.fftfreq(a.shape[0])[:, None]**2+np.fft.fftfreq(a.shape[1])[None]**2)); return np.real(np.fft.ifft2(f*(k if a.ndim == 2 else k[..., None]), axes=(0, 1)))
full = m > 0; n = len(H); H[~full] = np.nan
while not full.all():                            # the few pixels nothing fell on take their neighbours'
    for a in (H, C, N):
        x = np.where(full if a.ndim == 2 else full[..., None], np.nan_to_num(a), 0); s = sum(np.roll(x, d, (0, 1)) for d in ((0, 1), (0, -1), (1, 0), (-1, 0))); k = sum(np.roll(full, d, (0, 1)) for d in ((0, 1), (0, -1), (1, 0), (-1, 0))); new = ~full & (k > 0); a[new] = (s[new].T/k[new]).T
    full = full | (sum(np.roll(full, d, (0, 1)) for d in ((0, 1), (0, -1), (1, 0), (-1, 0))) > 0)
pad = lambda a: np.pad(a, [(n//2, n//2)]*2+[(0, 0)]*(a.ndim-2), mode='reflect'); cut = lambda a: a[n//2:n//2+n, n//2:n//2+n]; soft = lambda a, s: cut(blur(pad(a), s))
lum = C @ [.2126, .7152, .0722]; even = soft(lum, 26); C = C*((lum.mean()/even)**.85)[..., None]     # its pale and dark areas would show as a pattern over the land
hue = soft(C, 26); C = C*(C.mean((0, 1))/hue)**.8
low = H-soft(H, 60)*.8; low -= low.mean(); shade = np.clip(1+(H-soft(H, 5))*14+(H-soft(H, 14))*5, .30, 1.35)
rng = np.random.default_rng(4); G = 4; best = np.full((PX, PX), -9.); col, nor, hei, sha = np.zeros((PX, PX, 3)), np.zeros((PX, PX, 3)), np.zeros((PX, PX)), np.zeros((PX, PX)); Y, X = np.mgrid[:PX, :PX].astype('f4')
for i in range(G*G*2):                           # pieces of it, turned each its own way; where two meet the higher grass wins
    cx, cy = ((np.array([i % G, i//G % G])+.5*(i >= G*G)+rng.random(2)*.35)*PX/G); a = rng.random()*2*np.pi; ca, sa = np.cos(a), np.sin(a); dx = (X-cx+PX/2) % PX-PX/2; dy = (Y-cy+PX/2) % PX-PX/2
    u, w = ca*dx+sa*dy, -sa*dx+ca*dy; jx, jy = rng.integers(-90, 91, 2); r = np.hypot(u, w)/(n/2-92); ix, iy = np.clip(np.round(u+n/2+jx).astype(int), 0, n-1), np.clip(np.round(w+n/2+jy).astype(int), 0, n-1)
    score = np.where(r < 1, (1-r)*1.0+low[iy, ix]*7+rng.random()*.1, -9); t = score > best; best[t] = score[t]; iy, ix = iy[t], ix[t]; col[t] = C[iy, ix]; hei[t] = low[iy, ix]; sha[t] = shade[iy, ix]; q = N[iy, ix]; nor[t] = np.stack([ca*q[:, 0]-sa*q[:, 1], sa*q[:, 0]+ca*q[:, 1], q[:, 2]], 1)
assert best.min() > -9, 'holes'; col *= sha[..., None]; nor[..., 2] = np.maximum(nor[..., 2], .25); nor = blur(nor, .6); nor[..., :2] *= .8; nor /= np.linalg.norm(nor, axis=2, keepdims=True); body = blur(hei, 4.); a, b = np.quantile(body, [.002, .998]); depth = (b-a)/UNITS
srgb = lambda x: np.where(x <= .0031308, x*12.92, 1.055*np.maximum(x, 1e-9)**(1/2.4)-.055); byte = lambda x: (np.clip(x, 0, 1)*255+.5).astype('u1'); color = np.concatenate([byte(srgb(col)), np.zeros((PX, PX, 1), 'u1')], 2); normal = np.concatenate([byte(nor[..., :2]*.5+.5), np.full((PX, PX, 1), 255, 'u1'), byte((body-a)/(b-a))[..., None]], 2)
import zlib, struct
def png(path, a):
    f = lambda k, d: struct.pack('>I', len(d))+k+d+struct.pack('>I', zlib.crc32(k+d)); open(path, 'wb').write(b'\x89PNG\r\n\x1a\n'+f(b'IHDR', struct.pack('>IIBBBBB', a.shape[1], a.shape[0], 8, 6 if a.shape[2] == 4 else 2, 0, 0, 0))+f(b'IDAT', zlib.compress(b''.join(b'\0'+r.tobytes() for r in a), 6))+f(b'IEND', b''))
png(OUT+'/carpet_color.png', color[::-1]); png(OUT+'/carpet_normal.png', normal[::-1]); png(OUT+'/carpet_look.png', np.concatenate([color[::-1, :, :3], normal[::-1, :, :3]], 1)); print('size', TILES, 'depth', round(depth, 3), 'mean linear', col.mean((0, 1)).round(3))
