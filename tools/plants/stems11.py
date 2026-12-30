# stems11.py -- OUT [names] : what is left of plants on the dead and the burning land (bare broken
# stalks, flowers hung dry, gnarled little trees), what lies about in the woods (fallen
# branches) and claws of bone. All made here out of bent tubes; no other model or picture
# goes into them. Each has a near model and one or two for the far camera.
import bpy, sys, os, numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from light import mesh, picture, written, unit
args = sys.argv[sys.argv.index('--')+1:]; OUT, ONLY = args[0], args[1:]; arr = np.array; SIDE = 512; FINE = SIDE/256

# The picture: strips from the foot (below) to the tip (above), so that everything can darken
# towards the earth. A trunk's bark goes round it: its strip's middle is the side that looks up.
STRIPS = {'bark': (0, 96), 'stem0': (100, 22), 'stem1': (126, 22), 'stem2': (152, 22), 'stem3': (178, 22), 'head': (204, 22), 'wood': (230, 22)}

KNOBS = np.random.default_rng(1)
class Shape:
    def __init__(s): s.V, s.T, s.UV = [], [], []
    def add(s, V, UV, T): b = len(s.V); s.V += [tuple(v) for v in V]; s.UV += [tuple(u) for u in UV]; s.T += [tuple(b+i for i in t) for t in T]
def at(strip, across, along):                   # a place of the picture: across 0..1, along 0..1
    x, w = STRIPS[strip]; return ((x+1.5+across*(w-3))/256, .015+.97*np.clip(along, 0, 1))
def frames(P):                                  # along each place of the path, and the side and the up across it
    d = np.gradient(P, axis=0); d = unit(d); up = arr([0, 0, 1.]) if abs(d[0, 2]) < .8 else arr([0, 1., 0]); out = []
    for t in d: side = unit(np.cross(t, up)[None])[0]; up = np.cross(side, t); out.append((side, up))
    return d, out
def tube(s, P, r, sides, strip, end='tip', span=(0, 1), twist=0):
    # a bent tube of radii `r` along `P`; its end closes in a tip, or is snapped off into splinters
    P = arr(P, float); n = len(P); r = np.broadcast_to(r, n); d, F = frames(P); long = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(P, axis=0), axis=1))]); long = span[0]+(span[1]-span[0])*long/max(long[-1], 1e-9); V, UV, T = [], [], []; knobs = 1+KNOBS.normal(0, .11 if strip == 'bark' and sides > 4 else 0, (n, sides))
    for i in range(n):
        for k in range(sides+1):                # the seam (below) has both ends of the strip
            a = 2*np.pi*k/sides-np.pi/2+twist*i/n; off = F[i][0]*np.cos(a)+F[i][1]*np.sin(a); more = 0
            if end == 'snapped' and i == n-1: more = [0, 1.7, .5, 2.4, .9, 1.4][k % sides % 6]*r[i]
            V.append(P[i]+off*r[i]*knobs[i, k % sides]+d[i]*more); UV.append(at(strip, k/sides, long[i]))
    w = sides+1
    for i in range(n-1):
        for k in range(sides): a, b = i*w+k, i*w+k+1; T += [(a, b+w, b), (a, a+w, b+w)]
    top = (n-1)*w; c = len(V)
    if end == 'tip': V.append(P[-1]+d[-1]*r[-1]*2.5); UV.append(at(strip, .5, 1))
    else: V.append(P[-1]-d[-1]*r[-1]*.4); UV.append(at('wood', .5, .2)); V += [V[top+k] for k in range(sides+1)]; UV += [at('wood', k/sides, .9) for k in range(sides+1)]
    ring = top if end == 'tip' else c+1; T += [(ring+k+1, ring+k, c) for k in range(sides)]; s.add(V, UV, T)
def ribbon(s, P, r, strip, look, span=(0, 1)):     # a flat strip, seen from both sides
    P = arr(P, float); d = unit(np.gradient(P, axis=0)); side = unit(np.cross(d, arr(look, float)[None])+1e-6); r = np.broadcast_to(r, len(P))[:, None]; V, UV, T = [], [], []; n = len(P); long = np.linspace(*span, n)
    for i in range(n): V += [P[i]-side[i]*r[i], P[i]+side[i]*r[i]]; UV += [at(strip, .1, long[i]), at(strip, .9, long[i])]
    for i in range(n-1): a = 2*i; T += [(a, a+1, a+3), (a, a+3, a+2)]
    s.add(V, UV, T); s.add(V, UV, [t[::-1] for t in T])
def strand(s, P, r, sides, strip, end, far, span=(0, 1), twist=0):     # for the far camera: fewer rings, fewer sides, and no thinner than can be seen
    if far: i = np.unique(np.linspace(0, len(P)-1, max(len(P)//(1+far), 2)).round().astype(int)); P, r = arr(P)[i], np.maximum(np.broadcast_to(r, len(P))[i], .006*far); sides = min(sides, 6-far) if sides > 4 else 3
    tube(s, P, r, sides, strip, end if not far else 'tip', span, twist)
def bent(rng, foot, way, length, lean, droop, n=7, wobble=.03):     # a stem from `foot`, leaning `way`, its tip drooping
    t = np.linspace(0, 1, n); out = arr([np.cos(way), np.sin(way)]); a = lean+droop*t**2; step = length/(n-1); P = [arr([*foot, 0.])]; w = rng.uniform(-1, 1, (n, 2))*wobble*length
    for i in range(1, n): b = (a[i]+a[i-1])/2; P.append(P[-1]+step*arr([*(out*np.sin(b)), np.cos(b)]))
    P = arr(P); P[1:, :2] += w[1:]*t[1:, None]; return P
def snapped(rng, P, where, by):                 # broken over at `where`: the rest hangs down from there
    k = max(int(where*(len(P)-1)), 1); a, b = P[:k+1].copy(), P[k:].copy(); way = rng.uniform(0, 6.3); n = arr([np.cos(way), np.sin(way), 0]); q = b-b[0]; b = b[0]+q @ (np.eye(3)*np.cos(by)+np.sin(by)*arr([[0, -n[2], n[1]], [n[2], 0, -n[0]], [-n[1], n[0], 0]])+(1-np.cos(by))*np.outer(n, n)); b[:, 2] = np.maximum(b[:, 2], .012); return a, b

def stalks(s, seed, far, burnt):                # a tuft of grass that has died: a few hard stems, most of them broken
    rng = np.random.default_rng(seed); many = 11 if burnt else 15
    for i in range(many):
        foot = rng.normal(0, .075, 2); way = np.arctan2(*foot[::-1])+rng.normal(0, .7); L = rng.uniform(.13, .34) if burnt else rng.uniform(.26, .62); P = bent(rng, foot, way, L, rng.uniform(.05, .45), rng.uniform(.0, .5) if burnt else rng.uniform(.1, 1.1)); r = np.linspace(.0125, .0085 if burnt else .0045, len(P))*rng.uniform(.8, 1.3); strip = f'stem{rng.integers(4)}'; hung = rng.random() < (.25 if burnt else .5); where, by = rng.uniform(.35, .75), rng.uniform(1.5, 2.5)
        if far > 1 and i % 2: continue
        if not hung: strand(s, P, r, 3, strip, 'snapped' if burnt or i % 3 == 0 else 'tip', far); continue
        a, b = snapped(rng, P, where, by); k = len(a); strand(s, a, r[:k], 3, strip, 'snapped', far, (0, where)); strand(s, b, r[k-1:]*.9, 3, strip, 'tip', far, (where, 1))
    if far > 1: return
    for i in range(12 if not burnt else 9):     # stubble
        foot = rng.normal(0, .10, 2); way = rng.uniform(0, 6.3); P = bent(rng, foot, way, rng.uniform(.05, .15), rng.uniform(.1, .8), .3, 3); ribbon(s, P, np.linspace(.010, .004, 3), f'stem{rng.integers(4)}', (np.cos(way), np.sin(way), 0), (0, .5))
def flowers(s, seed, far, burnt):               # flowers that hung their heads and dried up, or burnt down to the stem
    rng = np.random.default_rng(seed)
    for i in range(6 if burnt else 7):
        foot = rng.normal(0, .085, 2); way = np.arctan2(*foot[::-1])+rng.normal(0, .5); L = rng.uniform(.22, .40) if burnt else rng.uniform(.42, .74); P = bent(rng, foot, way, L, rng.uniform(.05, .3), rng.uniform(.5, 1.2) if burnt else rng.uniform(1.7, 2.8), 8, .015); r = np.linspace(.0125, .0075, 8); strip = f'stem{rng.integers(4)}'; bare = rng.random() < (.55 if burnt else .2); strand(s, P, r, 3, strip, 'snapped' if bare else 'tip', far)
        leaf = [(rng.uniform(.25, .7), rng.uniform(0, 6.3), rng.uniform(.09, .17)) for _ in range(0 if burnt else 2)]
        if not far:
            for k, w, l in leaf:                # a leaf shrivelled up along its stem
                p = P[int(k*7)]; t = np.linspace(0, 1, 4)[:, None]; o = arr([np.cos(w), np.sin(w), 0]); Q = p+o*l*.55*np.sin(t*1.6)+arr([0, 0, 1])*l*(.35*np.sin(t*2.4)-1.0*t**2); ribbon(s, Q, arr([.004, .015, .012, .002]), 'head', (o[1], -o[0], .6), (.1, .9))
        if bare: continue
        d = unit((P[-1]-P[-2])[None])[0]; h = P[-1]+d*.012; big = rng.uniform(.026, .036)*(.8 if burnt else 1)*(1.25 if far else 1); a = unit(np.cross(d, [.3, .9, .2])[None])[0]; b = np.cross(d, a); n = 4 if far else 6
        ring = [h+(a*np.cos(x)+b*np.sin(x))*big+d*big*.25 for x in np.linspace(0, 2*np.pi, n+1)]; V = [P[-1]-d*big*.4, h+d*big*.9]+ring; s.add(V, [at('head', .5, 0), at('head', .5, .25)]+[at('head', k/n, .12) for k in range(n+1)], [(0, 3+k, 2+k) for k in range(n)]+[(1, 2+k, 3+k) for k in range(n)])
        if burnt: continue
        for k in range(4 if far else 9):        # what is left of the petals, hanging shrunk
            x = k*2*np.pi/(4 if far else 9)+rng.normal(0, .25); o = a*np.cos(x)+b*np.sin(x); l = rng.uniform(.04, .075); t = np.linspace(0, 1, 3)[:, None]; Q = h+o*big*.85+o*l*.4*t*(1-.8*t)+arr([0, 0, -1])*l*t; ribbon(s, Q, arr([.007, .008, .002])*(1.5 if far else 1), 'head', o+d*.3, (.45, 1))
def bough(s, rng, P0, d, L, r, depth, far, burnt, low, high):       # one limb of a dead tree, and those that grow out of it
    n = {3: 9, 2: 7, 1: 5, 0: 4}[depth]; P = [P0]; d = unit(d[None])[0]; bend = rng.normal(0, {3: .24, 2: .30, 1: .34, 0: .3}[depth], (n, 3))
    for i in range(n-1): d = unit((d+bend[i]+arr([0, 0, .06 if depth < 3 else .16]))[None])[0]; P.append(P[-1]+d*L/(n-1))
    P = arr(P); P[:, 2] = np.maximum(P[:, 2], .02); R = np.linspace(r, r*(.62 if depth > 1 else .32), n); broken = burnt or (depth == 1 and rng.random() < .35) or (depth > 1 and rng.random() < .3); sides = {3: 7, 2: 5, 1: 4, 0: 3}[depth]
    strand(s, P, R, sides, 'bark', 'snapped' if broken else 'tip', far, (low, high), 1.6 if depth > 1 else 0); kids = {3: 4, 2: 3, 1: 2, 0: 0}[depth]
    if burnt: kids = {3: 3, 2: 2, 1: 0, 0: 0}[depth]
    if far > 1 and depth <= 1: return
    turn = rng.uniform(0, 6.3)
    for k in range(kids):
        i = min(int(n*(.42+.55*(k+rng.random())/kids)), n-1); t = unit((P[min(i+1, n-1)]-P[i-1])[None])[0]; turn += 2.4+rng.normal(0, .4); a = unit(np.cross(t, [.2, .3, 1.])[None])[0]; b = np.cross(t, a); o = t*rng.uniform(.35, .8)+(a*np.cos(turn)+b*np.sin(turn))*.9; bough(s, rng, P[i]-t*R[i]*.3, o, L*rng.uniform(.48, .74), R[i]*rng.uniform(.5, .7), depth-1, far, burnt, high*.5+low*.5, min(high+.15, 1))
def tree(s, seed, far, burnt):                  # a gnarled little tree, dead
    rng = np.random.default_rng(seed); r = .062 if burnt else .055; bough(s, rng, arr([0, 0, -.03]), arr([rng.normal(0, .22), rng.normal(0, .22), 1]), .42 if burnt else .52, r, 3, far, burnt, .12, .55)
    for k in range(5):                          # its roots, crawling into the earth
        a = k*2*np.pi/5+rng.normal(0, .3); L = rng.uniform(.14, .27); t = np.linspace(0, 1, 5); o = arr([np.cos(a), np.sin(a)]); side = arr([-o[1], o[0]])*rng.normal(0, .05); P = np.stack([o[0]*(r*.3+L*t)+side[0]*np.sin(3*t), o[1]*(r*.3+L*t)+side[1]*np.sin(3*t), .042*(1-t)**2+.010*np.sin(t*5+k)*t-.022*t], 1); strand(s, P, np.linspace(r*.58, .010, 5), 5, 'bark', 'tip', far, (.55, .15))
def stump(s, seed, far, burnt):                 # the foot of a trunk snapped off by wind or fire
    rng = np.random.default_rng(seed); r = .085; P = arr([[0, 0, -.03], [.005, .004, .05], [.016, .008, .12], [.02, .02, .20], [.03, .022, .27 if burnt else .31]]); R = arr([1.28, 1.05, .92, .86, .82])*r
    tube(s, P, R, 6 if far else 9, 'bark', 'snapped', (.1, .8))
    for k in range(6):
        a = k*2*np.pi/6+rng.normal(0, .22); L = rng.uniform(.13, .30); t = np.linspace(0, 1, 5); o = arr([np.cos(a), np.sin(a)]); w = rng.normal(0, .06); P = np.stack([o[0]*(r*.4+L*t)-o[1]*w*np.sin(3*t), o[1]*(r*.4+L*t)+o[0]*w*np.sin(3*t), .060*(1-t)**2+.010*np.sin(t*5+k)*t-.024*t], 1); strand(s, P, np.linspace(r*.52, .010, 5), 5, 'bark', 'tip', far, (.55, .15))
def branch(s, seed, far, burnt):                # a branch that has fallen and lies on the ground, pressed into it
    rng = np.random.default_rng(seed); n = 13; t = np.linspace(0, 1, n); R = np.linspace(.056, .020, n); P = np.stack([-.62+1.2*t, .10*np.sin(t*3.1+seed)+.05*np.sin(t*7+seed*2), R*.62+.012*np.sin(t*9+seed)], 1); strand(s, P, R, 7, 'bark', 'snapped', far, (.1, .8))
    for k in range(5):
        i = 3+int(k*2.0); way = (1 if (k+seed) % 2 else -1); L = rng.uniform(.26, .52)*(1-.3*t[i]); m = 6; u = np.linspace(0, 1, m); turn = rng.uniform(.5, .95); d = arr([np.cos(turn), way*np.sin(turn)]); w = rng.normal(0, .05); Q = np.stack([P[i, 0]+d[0]*L*u-d[1]*w*np.sin(3*u), P[i, 1]+d[1]*L*u+d[0]*w*np.sin(3*u), P[i, 2]+(rng.uniform(-.02, .10))*np.sin(u*2.4)-.03*u], 1); Q[:, 2] = np.maximum(Q[:, 2], .012); q = np.linspace(R[i]*.62, .007, m); strand(s, Q, q, 5, 'bark', 'snapped' if rng.random() < .5 else 'tip', far, (.35, 1))
        if far > 1: continue
        for j in range(2):
            e = 2+j*2; v = d+arr([-d[1], d[0]])*rng.uniform(.5, 1.0)*(1 if j else -1); v = v/np.linalg.norm(v); l = rng.uniform(.10, .20); u2 = np.linspace(0, 1, 4); G = np.stack([Q[e, 0]+v[0]*l*u2, Q[e, 1]+v[1]*l*u2, np.maximum(Q[e, 2]+rng.uniform(-.02, .07)*np.sin(u2*2.2), .008)], 1); strand(s, G, np.linspace(q[e]*.6, .004, 4), 3, 'bark', 'tip', far, (.6, 1))
def claws(s, seed, far, burnt):                 # a great hand of bone reaching out of the earth
    rng = np.random.default_rng(seed)
    for k in range(6):
        f = k/5; a = -1.25+2.5*f; foot = arr([np.sin(a)*.34, np.cos(a)*.20-.12]); H = (.40+.34*np.sin(f*np.pi))*rng.uniform(.78, 1.12); t = np.linspace(0, 1, 9); lean = -foot*1.15; P = np.stack([foot[0]*(1+.25*np.sin(t*2.2))+lean[0]*t**2.3*.8, foot[1]*(1+.25*np.sin(t*2.2))+(lean[1]-.10)*t**2.3*.9, -.04+H*np.sin(t*1.75)], 1); R = np.interp(t, [0, .12, .5, 1], [.058, .046, .036, .006]); broken = k in (1, 4)
        if broken: P, R = P[:6], R[:6]
        strand(s, P, R, 8, 'bark', 'snapped' if broken else 'tip', far, (0, .7 if broken else 1))

# ---- the pictures
gy, gx = np.mgrid[0:SIDE, 0:SIDE].astype(float)/FINE; paint_rng = np.random.default_rng(5)
def noise(sx, sy, seed, wrap=None):             # smooth noise, sx by sy pixels a cell; `wrap`: across which width it meets itself
    r = np.random.default_rng(seed); w = max(int(round((wrap or 256)/sx)), 2); g = r.random((int(256/sy)+3, w)); u, v = gx*w/(wrap or 256), gy/sy; i, j = np.floor(u).astype(int), np.floor(v).astype(int); f, h = u-i, v-j; f, h = f*f*(3-2*f), h*h*(3-2*h); at_ = lambda a, b: g[b % g.shape[0], a % w]; return (at_(i, j)*(1-f)+at_(i+1, j)*f)*(1-h)+(at_(i, j+1)*(1-f)+at_(i+1, j+1)*f)*h
def many(sx, sy, seed, wrap=None): return sum(noise(max(sx/2**k, .8), max(sy/2**k, .8), seed+k*17, wrap)*.5**k for k in range(5))/1.94
step = lambda a, b, x: np.clip((x-a)/(b-a), 0, 1)**2*(3-2*np.clip((x-a)/(b-a), 0, 1)); mix = lambda a, b, t: a*(1-t[..., None])+b*t[..., None]; C = lambda *c: np.broadcast_to(arr(c, float), (SIDE, SIDE, 3))
def bark(pale, dark, moss=None, crack=1.0):
    # long plates with black furrows between them, their edges lit; rough across
    bent_ = many(30, 50, 71, 96); u = np.abs(many(7, 58, 3, 96)*2-1+.25*(bent_-.5)); furrow = step(.16, .02, u)*crack; edge = step(.05, .16, u)*step(.36, .16, u); fine, broad = many(2.6, 17, 40, 96), many(34, 46, 80, 96); cross = step(.60, .74, many(12, 4, 90, 96))
    c = mix(C(*dark), C(*pale), np.clip(.05+.75*step(.25, .75, fine)+.55*(broad-.35)+.35*edge, 0, 1)); c = c*(1-.88*furrow)[..., None]*(1-.35*cross*(1-edge))[..., None]
    if moss: up = 1-np.abs(gx/96-.5)*2; m = step(.50, .62, many(13, 20, 120, 96)*.80+up*.30-.06)*(.75+.25*step(.35, .6, fine)); c = mix(c, C(*moss)*(.30+1.35*many(3, 4, 160, 96))[..., None], np.clip(m, 0, 1)*(1-.45*furrow))
    return c*(.45+.55*step(0, .16, gy/256))[..., None]
def strips(c, colors, foot, tip):               # the stems, each strip with a color of its own
    long = gy/256
    for k, col in enumerate(colors): x, w = STRIPS[f'stem{k}']; on = (gx >= x-2) & (gx < x+w+2); f = many(3, 70, 200+k*9); round_ = 1-.35*np.abs((gx-x)/w-.5)*2; d = mix(C(*foot), C(*col), step(.0, .45, long+.25*(f-.5))); d = mix(d, C(*tip), step(.7, 1.05, long+.3*(f-.5))); d = d*(.62+.75*f)[..., None]*round_[..., None]; c[on] = d[on]
    return c
def rest(c, head, heart, wood):
    x, w = STRIPS['head']; on = (gx >= x-2) & (gx < x+w+2); f = many(3, 14, 300); h = mix(C(*heart), C(*head), step(.28, .42, gy/256)); c[on] = (h*(.55+.9*f)[..., None])[on]; x, w = STRIPS['wood']; on = gx >= x-2; f = many(2.5, 60, 330); c[on] = (C(*wood)*(.55+.9*f)[..., None])[on]; return c
def dead():     # gone gray, darker in the earth
    c = bark((.400, .358, .292), (.105, .088, .070)); c = strips(c, [(.36, .30, .21), (.26, .225, .175), (.31, .28, .23), (.185, .155, .12)], (.050, .040, .030), (.40, .35, .265)); return rest(c, (.135, .100, .066), (.028, .021, .016), (.30, .245, .17))
def burnt():    # charred through; a little ash on it and a last ember here and there
    c = bark((.075, .069, .066), (.013, .012, .012)); edge = np.abs(many(10, 9, 410, 96)*2-1); c = c*(.30+.70*step(.02, .14, edge))[..., None]; c = mix(c, C(.20, .19, .18), step(.60, .75, many(20, 30, 440, 96))*step(.05, .2, edge)*.45)
    hot = step(.045, .008, edge)*step(.60, .72, many(24, 34, 500, 96)); c = mix(c, C(.62, .085, .010), hot*.8)
    c = strips(c, [(.030, .027, .026), (.045, .040, .038), (.024, .021, .020), (.060, .054, .050)], (.012, .011, .011), (.13, .122, .115))
    for k in (1, 3): x, w = STRIPS[f'stem{k}']; on = (gx >= x-2) & (gx < x+w+2); e = step(.93, .975, gy/256+.05*(noise(4, 6, 520+k)-.5))[..., None]; c[on] = (c*(1-e)+C(.80, .14, .016)*e)[on]
    return rest(c, (.030, .026, .025), (.020, .017, .016), (.050, .042, .038))
def mossy(): return rest(strips(bark((.150, .112, .072), (.040, .029, .019), (.050, .098, .012)), [(.1, .1, .1)]*4, (.05,)*3, (.1,)*3), (.1,)*3, (.1,)*3, (.30, .215, .125))
def autumn(): return rest(strips(bark((.170, .118, .072), (.044, .030, .020), (.165, .098, .022)), [(.1, .1, .1)]*4, (.05,)*3, (.1,)*3), (.1,)*3, (.1,)*3, (.33, .225, .125))
def bone():
    long = gy/256; f, g = many(7, 60, 600, 96), many(26, 40, 640, 96); c = mix(C(.085, .060, .034), C(.40, .345, .235), np.clip(step(.02, .42, long+.30*(g-.5))*.85+.35*(f-.35), 0, 1)); c = c*(1-.55*step(.36, .28, f))[..., None]; return rest(c, (.1,)*3, (.1,)*3, (.17, .115, .062))

#       name: how it is made, seed, burnt, its picture's painter, other looks of it, models
MODELS = {
    'dead_stalks_1': (stalks, 3, False, 'dead', {}, 3), 'dead_stalks_2': (stalks, 8, False, 'dead', {}, 3), 'dead_flowers': (flowers, 5, False, 'dead', {}, 3),
    'dead_tree_1': (tree, 4, False, 'dead', {}, 3), 'dead_tree_2': (tree, 11, False, 'dead', {}, 3), 'dead_stump': (stump, 2, False, 'dead', {}, 2),
    'burnt_stalks_1': (stalks, 21, True, 'burnt', {}, 3), 'burnt_stalks_2': (stalks, 26, True, 'burnt', {}, 3), 'burnt_flowers': (flowers, 23, True, 'burnt', {}, 3),
    'burnt_tree_1': (tree, 31, True, 'burnt', {}, 3), 'burnt_tree_2': (tree, 37, True, 'burnt', {}, 3), 'burnt_stump': (stump, 6, True, 'burnt', {}, 2),
    'branch_1': (branch, 1, False, 'mossy', {'autumn': autumn, 'dead': dead, 'burnt': burnt}, 3), 'branch_2': (branch, 6, False, 'mossy', {'autumn': autumn, 'dead': dead, 'burnt': burnt}, 3),
    'claws': (claws, 7, False, 'bone', {}, 3)}
SUFFIX = ('', '_far', '_farther'); done = set()
for name, (make, seed, isburnt, look, looks, models) in MODELS.items():
    if ONLY and name not in ONLY: continue
    bpy.ops.wm.read_factory_settings(use_empty=True); whole = np.ones((SIDE, SIDE), bool); Y, X = np.nonzero(whole)
    file = {'mossy': 'branch', 'dead': 'dead', 'burnt': 'burnt', 'bone': 'claws'}[look]+'_color'
    for f, to in [(globals()[look], file)]+[(f, f'branch_{l}_color') for l, f in looks.items()]:
        if to not in done: done.add(to); picture(OUT, to, SIDE, X, Y, f()[Y, X])
    im = bpy.data.images.load(f'{OUT}/{file}.png'); im.name = file
    for far in range(models):
        s = Shape(); make(s, seed, far, isburnt); V, T, UV = arr(s.V), arr(s.T), arr(s.UV); o = mesh(name+SUFFIX[far], V, T); me = o.data; layer = me.uv_layers.new(name='UVMap'); loops = np.empty(len(me.loops), 'i4'); me.loops.foreach_get('vertex_index', loops); layer.data.foreach_set('uv', UV[loops].astype('f4').ravel()); written(o, OUT, name+SUFFIX[far], im)
