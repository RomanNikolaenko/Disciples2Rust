# ground8.py -- D OUT : the lava wall (front.npz, see wall8.py) laid down as a tileable surface.
# The wall is a panel, not a square: its top is joined to its bottom, and the width it lacks
# is made up by a strip of its own mirrored self. The joints run where both sides agree best,
# so rocks and veins stay whole. Then the smooth rock is roughened and the lava colored by
# its heat.
import sys, os, zlib, struct, numpy as np
D, OUT = sys.argv[1:3]
PX = 1024; SIDE = 1350; LAP = 130; TILES = 4.0        # the picture; pixels of the wall one repeat takes; their overlap; tiles it covers
R = 800                                               # pixels of front.npz a unit of the model
ROUGH = float(os.environ.get('ROUGH', 1.0))           # how rough the rock is made
LAVA = float(os.environ.get('LAVA', .42))             # the share of the land whose cracks still hold lava; in the rest it has gone cold
CRACKS = float(os.environ.get('CRACKS', .45))         # how deep and wide the cracks between the rocks stay
DEAD = os.environ.get('LAND') == 'dead'               # the dead land's ground instead: the same wall the other way round, without lava, ash gray
RELIEF = float(os.environ.get('RELIEF', .42))         # how much of the wall's own ups and downs is kept: a ground is more even than a wall

KEPT = f'{D}/m8_square.npy'                             # the wall joined into a square: delete it to join anew
step = lambda lo, hi, x: (lambda t: t*t*(3-2*t))(np.clip((x-lo)/(hi-lo), 0, 1))

def square():
    z = np.load(f'{D}/front.npz'); cut = (slice(18, 18+SIDE+LAP), slice(22, 22+1046)); full = z['m'][cut] > 0
    H, C, N = z['H'][cut].astype('f8'), z['C'][cut].copy(), z['N'][cut].copy(); H[~full] = 0
    N = np.stack([N[..., 0], N[..., 2], -N[..., 1]], 2)   # as seen: right, up, towards the eye
    while not full.all():                                 # what nothing fell on takes its neighbours'
        near = lambda a: sum(np.roll(a, d, (0, 1)) for d in ((0, 1), (0, -1), (1, 0), (-1, 0)))
        k = near(full.astype('f8')); new = ~full & (k > 0)
        for a in (H, C, N): s = near(np.where(full if a.ndim == 2 else full[..., None], a, 0)); a[new] = (s[new].T/k[new]).T
        full = full | new
    H = np.maximum(H, np.quantile(H, .012))               # the few holes right through it
    wall = np.concatenate([H[..., None], C, N], 2)        # height; color; normal
    key = lambda a: np.stack([a[..., 0]/.045, step(.03, .4, a[..., 1])*2.2], 2)          # what must agree at a joint

    def seam(cost, ring):                                 # the cheapest way down through `cost`, one column a row; a ring ends where it began
        n, w = cost.shape; starts = np.arange(w) if ring else np.zeros(1, int)
        best = np.where(np.arange(w)[None] == starts[:, None], cost[0], np.inf) if ring else cost[:1].copy(); back = np.zeros((n, len(starts), w), 'i1')
        for y in range(1, n):
            p = np.pad(best, ((0, 0), (1, 1)), constant_values=np.inf); three = np.stack([p[:, :-2]+.02, p[:, 1:-1], p[:, 2:]+.02]); m = three.argmin(0); back[y] = m-1; best = np.take_along_axis(three, m[None], 0)[0]+cost[y]
        s = int(np.diag(best).argmin()) if ring else 0; x = s if ring else int(best[0].argmin()); total = best[s, x]; path = np.zeros(n, int)
        for y in range(n-1, -1, -1): path[y] = x; x += int(back[y, s, x])
        return path, total
    def join(a, b, ring):                                 # two strips over each other, `a` left of the joint and `b` right of it
        path, _ = seam(np.abs(key(a)-key(b)).sum(2)+.03, ring); x = np.arange(a.shape[1])[None]-path[:, None]
        t, soft = np.clip(x/5+.5, 0, 1)[..., None], step(-16, 16, x)[..., None]; out = a*(1-t)+b*t; out[..., :1] = a[..., :1]*(1-soft)+b[..., :1]*soft; return out

    turn = lambda a: a.transpose(1, 0, 2)
    tall = wall[:SIDE].copy(); tall[:LAP] = turn(join(turn(wall[SIDE:SIDE+LAP]), turn(wall[:LAP]), False))                    # its top runs on into its bottom
    W = tall.shape[1]; lack = SIDE-W+2*LAP
    def other(kind):
        a = tall
        if kind & 1: a = a[:, ::-1].copy(); a[..., 4] *= -1
        if kind & 2: a = a[::-1].copy(); a[..., 5] *= -1
        return a
    small = lambda a: key(a)[::9, ::9]; left, right = small(tall[:, :LAP]), small(tall[:, W-LAP:]); found = []
    for kind in (1, 2, 3):                                # which part of itself fits in best, and how far up or down
        b = key(other(kind));
        for x in range(0, W-lack, 22):
            l, r = b[::9, x:x+LAP:9], b[::9, x+lack-LAP:x+lack:9]
            for y in range(0, len(l), 2):
                if kind == 1 and min(y, len(l)-y)*9 < 200: continue           # its mirror image right beside it would show
                found.append((np.abs(np.roll(l, y, 0)-right).sum(2).min(1).mean()+np.abs(np.roll(r, y, 0)-left).sum(2).min(1).mean(), kind, x, y*9))
    found.sort(); trials = []
    for _, kind, x, y in found[:8]:
        b = np.roll(other(kind), y, 0)[:, x:x+lack]; c = sum(seam(np.abs(key(p)-key(q)).sum(2)+.03, True)[1] for p, q in ((tall[:, W-LAP:], b[:, :LAP]), (b[:, lack-LAP:], tall[:, :LAP]))); trials.append((c, kind, x, y))
    _, kind, x, y = min(trials); print('strip', kind, x, y, 'joint costs', round(min(trials)[0]/SIDE/2, 3)); b = np.roll(other(kind), y, 0)[:, x:x+lack]
    A = np.concatenate([join(b[:, lack-LAP:], tall[:, :LAP], True), tall[:, LAP:W-LAP], join(tall[:, W-LAP:], b[:, :LAP], True), b[:, LAP:lack-LAP]], 1); assert A.shape[:2] == (SIDE, SIDE)
    np.save(KEPT, A.astype('f4'))
if not os.path.exists(KEPT): square()
A = np.load(KEPT).astype('f8')

def smaller(a):                                       # to PX, wrapping around
    f = np.fft.fftshift(np.fft.fft2(a, axes=(0, 1)), (0, 1)); c, h = SIDE//2, PX//2; f = f[c-h:c+h, c-h:c+h]; q = np.arange(-h, h)/h; g = np.exp(-1.2*(q[:, None]**2+q[None]**2)); return np.real(np.fft.ifft2(np.fft.ifftshift(f*g[..., None], (0, 1)), axes=(0, 1)))*(PX/SIDE)**2
A = smaller(A); H, C, N = A[..., 0], np.clip(A[..., 1:4], 0, 1), A[..., 4:]
if DEAD: H, C, N = (a.swapaxes(0, 1).copy() for a in (H, C, N)); N[..., :2] = N[..., 1::-1].copy()
fr = np.fft.fftfreq(PX); fr2 = fr[:, None]**2+fr[None]**2
def blur(a, s): return np.real(np.fft.ifft2((np.fft.fft2(a, axes=(0, 1)).T*np.exp(-2*(np.pi*s)**2*fr2).T).T, axes=(0, 1)))
rng = np.random.default_rng(9 if DEAD else 8)
def noise(s, wide=2.2): a = blur(rng.standard_normal((PX, PX)), s); a = a-blur(a, s*wide); return a/a.std()       # specks about `s` pixels wide, wrapping around

# Lava: where the wall's picture is orange, less the finest spatter and the cold stretches.
alive = noise(75); alive = step(-.35, .35, alive-np.quantile(alive, 1-LAVA)); hot = step(.07, .40, C[..., 0]); hot *= step(.14, .30, blur(hot, 4.5)); vein = hot.copy(); hot *= step(.25, .75, alive*(.55+.6*blur(hot, 8)/.6)); hot *= step(.13, .27, blur(hot, 8));
if DEAD: hot = np.zeros_like(hot); vein = hot; stir = 1+hot
heat = np.clip(blur(hot, 5)*1.25, 0, 1)*hot; stir = np.clip(C[..., 0]/np.maximum(blur(C[..., 0]*hot, 3)/np.maximum(blur(hot, 3), .02), .02), .6, 1.4)
ramp = np.array([[.20, .008, .0], [.56, .045, .002], [.90, .150, .008], [1.0, .34, .040]]); at = np.clip(heat*2.9, 0, 2.999); i = at.astype(int); f = (at-i)[..., None]; lava = (ramp[i]*(1-f)+ramp[i+1]*f)*np.where(hot > .3, stir, 1)[..., None]
near = np.clip(blur(hot, 13)*1.7, 0, 1)*(1-hot)        # rock lit by the lava beside it

# Cracks: filled up to a little under the rocks beside them, deepest where the lava is, all but shut elsewhere.
unit = SIDE/R/PX; grad = lambda h: np.stack([np.roll(h, -1, 1)-np.roll(h, 1, 1), np.roll(h, -1, 0)-np.roll(h, 1, 0)], 2)/2
H = H*RELIEF
def spread(a, far, most):                             # the most (or least) within `far` pixels
    for k in range(far): a = most.reduce([a]+[np.roll(a, d, (0, 1)) for d in (((0, 1), (0, -1), (1, 0), (-1, 0))+(((1, 1), (1, -1), (-1, 1), (-1, -1)) if k % 2 else ()))])
    return a
shut = blur(spread(spread(H, 26, np.maximum), 26, np.minimum), 3.5); shut = np.maximum(shut, H); below = (shut-H)/unit; keep = (2.5+13*alive+14*np.clip(blur(hot, 6)*2, 0, 1))*CRACKS
filled = shut-keep*(1-np.exp(-below/keep))*unit; patched = step(1, 9, (filled-H)/unit)[..., None]
sunk = np.maximum(blur(hot, 2.2), blur(vein, 1.6)*np.clip(blur(hot, 12)*3, 0, 1)); sunk = step(.08, .62, sunk); H = filled-9*unit*sunk        # the lava lies in the rock, not on it; its crack runs on a little past it
patched = np.maximum(patched, step(.02, .3, blur(sunk, 1.5))[..., None])

# Rock: crumbs, pits and chipped edges on what the model left smooth.
pits = noise(2.0)*(noise(24)*.5+.6).clip(0, 1.6); pits = -np.maximum(pits-1.0, 0)*1.3; crumbs = noise(1.0)*.45+noise(2.0)*.8+noise(4.5)*1.3; chips = -np.abs(noise(9.0))*2.6-np.abs(noise(19.0))*4.0+noise(16.0)*2.0
rough = (crumbs+pits*2.2+chips)*ROUGH*(1-hot); rough = blur(rough, .5)                                         # pixels
low = H-blur(H, 150)*.55; pool = blur(hot, 10); level = blur(low*hot, 10)/np.maximum(pool, .01); wet = step(.25, .8, blur(hot, 3.0))   # lava lies level in its cracks
body = low+blur(rough, 2.0)*unit*.9; body = blur(body+(np.minimum(level, body+3*unit)-body)*wet, 2.2); a, b = np.quantile(body, [.008, .998]); depth = (b-a)/unit/PX*TILES
N[..., 2] = np.maximum(N[..., 2], .30); slope = np.clip(-N[..., :2]/N[..., 2:]*RELIEF*(1-patched)+grad(blur(H, .8))/unit*patched, -1.5, 1.5)*.75+np.clip(grad(rough), -1.1, 1.1)*.62
nor = np.concatenate([-slope, np.ones((PX, PX, 1))], 2); nor /= np.linalg.norm(nor, axis=2, keepdims=True)
cavity = np.clip(1+(low-blur(low, 5))/unit*.10+(low-blur(low, 18))/unit*.040+(low-blur(low, 50))/unit*.012, .10, 1.9)*np.clip(1+(rough-blur(rough, 5))*.13, .45, 1.6)
tone = np.clip(1+noise(60)*.16+noise(9)*.10, .5, 1.6); warm = np.clip(.5+noise(34)*.3, 0, 1)[..., None]
scorch = 1-.62*np.clip(blur(sunk, 3.0)*1.5, 0, 1)*(1-hot)
rock = (np.array([.030, .029, .031])*(1-warm)+np.array([.037, .029, .024])*warm)*(cavity*tone*scorch)[..., None]
if DEAD:                                              # ash gray rock and dried mud, pale dust on its even places, a little mold
    dust = step(-.2, 1.2, noise(40)+noise(12)*.45-np.abs(slope).sum(2)*1.1)[..., None]*.55; mold = step(.9, 2.0, noise(28)+noise(6)*.5)[..., None]*.55; mud = np.clip(.5+noise(52)*.45, 0, 1)[..., None]
    rock = np.array([.060, .053, .047])*(1-mud)+np.array([.060, .049, .039])*mud; rock = rock*(1-dust)+np.array([.108, .099, .088])*dust; rock = (rock*(1-mold)+np.array([.050, .058, .034])*mold)*(np.clip(cavity, .22, 1.6)**.9*tone)[..., None]
col = (rock+np.array([.085, .011, .001])*near[..., None])*(1-hot[..., None])+lava*hot[..., None]; shine = np.maximum(hot, near*.32)

srgb = lambda x: np.where(x <= .0031308, x*12.92, 1.055*np.maximum(x, 1e-9)**(1/2.4)-.055); byte = lambda x: (np.clip(x, 0, 1)*255+.5).astype('u1')
color = np.concatenate([byte(srgb(np.clip(col, 0, 1))), byte(shine)[..., None]], 2); normal = np.concatenate([byte(nor[..., :2]*.5+.5), np.zeros((PX, PX, 1), 'u1'), byte((body-a)/(b-a))[..., None]], 2)
def png(path, a):
    f = lambda k, d: struct.pack('>I', len(d))+k+d+struct.pack('>I', zlib.crc32(k+d)); open(path, 'wb').write(b'\x89PNG\r\n\x1a\n'+f(b'IHDR', struct.pack('>IIBBBBB', a.shape[1], a.shape[0], 8, 6 if a.shape[2] == 4 else 2, 0, 0, 0))+f(b'IDAT', zlib.compress(b''.join(b'\0'+r.tobytes() for r in a), 6))+f(b'IEND', b''))
NAME = 'undead' if DEAD else 'lava'; png(f'{OUT}/{NAME}_color.png', color[::-1]); png(f'{OUT}/{NAME}_normal.png', normal[::-1])
look = np.concatenate([color[::-1, :, :3], np.repeat(normal[::-1, :, 3:], 3, 2)], 1); png(f'{OUT}/{NAME}_look.png', np.concatenate([look[PX//2:], look[:PX//2]])); print('size', TILES, 'depth', round(depth, 3), 'rock mean linear', rock.mean((0, 1)).round(4), 'lava share', (hot > .5).mean().round(3), 'slope', np.abs(slope).mean().round(3))
