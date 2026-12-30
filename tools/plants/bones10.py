# bones10.py -- OUT : what lies about the dead land, made here from round shapes melted together: a skull, a thigh bone, half-buried ribs.
import bpy, bmesh, sys, os, numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from light import mesh, lighter, normals, hollows, unwrapped, texels, picture, written, unit
import openvdb
OUT = sys.argv[sys.argv.index('--')+1]; VOXEL = .0085; rng = np.random.default_rng(3); arr = np.array
def grid(lo, hi): return np.stack(np.meshgrid(*[np.arange(a, b, VOXEL, dtype='f4') for a, b in zip(lo, hi)], indexing='ij'), 3)
def ball(P, c, r): r = arr(r, 'f4'); q = (P-arr(c, 'f4'))/r; k = np.sqrt((q*q).sum(3)); return (k-1)*r.min()*.6+(k-1)*r.mean()*.4
def stick(P, a, b, ra, rb): a, b = arr(a, 'f4'), arr(b, 'f4'); d = b-a; t = np.clip(((P-a) @ d)/(d @ d), 0, 1); return np.sqrt(((P-a-t[..., None]*d)**2).sum(3))-(ra+(rb-ra)*t)
def melt(a, b, k): h = np.clip(.5+.5*(b-a)/k, 0, 1); return b+(a-b)*h-k*h*(1-h)
def cut(a, b, k): return -melt(-a, b, k)
def rough(P, size, by):                         # waves of many directions: gentle dents
    s = 0
    for _ in range(9): d = unit(rng.standard_normal((1, 3)))[0]; s = s+np.sin((P @ d.astype('f4'))*(2*np.pi/size)*rng.uniform(.7, 1.5)+rng.uniform(0, 6.3))
    return s/3*by

def skull():                                    # looks along -y
    P = grid((-.5, -.62, -.56), (.5, .62, .56)); m = lambda x: (x, -x)
    d = melt(ball(P, (0, .10, .09), (.335, .40, .335)), ball(P, (0, -.17, .05), (.275, .26, .275)), .12)
    d = melt(d, ball(P, (0, -.24, -.17), (.20, .19, .23)), .08); d = melt(d, ball(P, (0, -.27, -.36), (.155, .165, .11)), .05); d = melt(d, stick(P, (-.16, -.385, .045), (.16, -.385, .045), .046, .046), .06)
    for x in m(1): d = melt(d, stick(P, (.15*x, -.36, -.20), (.285*x, -.17, -.17), .055, .045), .05); d = melt(d, stick(P, (.285*x, -.17, -.17), (.30*x, .06, -.13), .036, .034), .03); d = cut(d, ball(P, (.40*x, -.12, -.03), (.10, .20, .17)), .07)
    for x in m(1): d = cut(d, ball(P, (.126*x, -.43, -.085), (.100, .24, .094)), .022)
    for x in m(.026): d = cut(d, ball(P, (x, -.47, -.245), (.038, .17, .072)), .015)
    d = cut(d, ball(P, (0, -.10, -.50), (.12, .20, .13)), .04); d = cut(d, ball(P, (.24, .02, .36), (.075, .10, .10)), .02)      # hollow below; a blow it once took
    for i in range(12):
        if i in (3, 10): continue                   # two have gone
        a = (i-5.5)/5.5*1.18; x, y = np.sin(a)*.138, -.27-np.cos(a)*.145; d = melt(d, stick(P, (x, y, -.41), (x*.97, y+.004, -.475), .0235, .018), .008)
    return P, d+rough(P, .16, .004), (-.5, -.62, -.56)
def bone():
    P = grid((-.68, -.2, -.16), (.68, .2, .2)); at = [(-.52, 0, 0), (-.25, .012, .022), (0, .018, .03), (.25, .012, .022), (.50, 0, 0)]; r = [.062, .044, .040, .045, .066]; d = 9
    for i in range(4): d = melt(d, stick(P, at[i], at[i+1], r[i], r[i+1]), .02) if i else stick(P, at[0], at[1], r[0], r[1])
    d = melt(d, ball(P, (.56, .062, 0), (.085, .068, .075)), .035); d = melt(d, ball(P, (.56, -.062, 0), (.085, .068, .075)), .035); d = melt(d, stick(P, (-.52, 0, 0), (-.56, .085, .01), .05, .045), .03); d = melt(d, ball(P, (-.575, .115, .012), (.068,)*3), .02); d = melt(d, ball(P, (-.575, -.05, 0), (.062, .055, .062)), .035)
    return P, d+rough(P, .13, .003), (-.68, -.2, -.16)
def ribs():                                     # on its back, the spine in the ground
    P = grid((-.52, -.62, -.14), (.52, .62, .66)); d = None
    for i in range(10): y = -.52+i*.115; b = melt(ball(P, (0, y, .012), (.068, .046, .056)), stick(P, (0, y, .03), (0, y+.03, .095), .022, .012), .02); d = b if d is None else np.minimum(d, b)
    d = melt(d, stick(P, (0, -.55, 0), (0, .53, 0), .036, .034), .02)
    ends = {(-1, 0): .8, (1, 0): .95, (-1, 1): 1, (1, 1): .62, (-1, 2): .9, (1, 2): 1, (-1, 3): .38, (1, 3): .97, (-1, 4): .85, (1, 4): .55}      # how much of each is left
    for (s, i), left in ends.items():
        y = -.42+i*.19; wide = (.30, .37, .40, .38, .31)[i]; high = (.40, .50, .54, .50, .40)[i]; t = np.linspace(0, left, 11)*2.35; pts = np.stack([s*np.sin(t)*wide*(1+.12*np.sin(t)), y+.05*t+.012*np.sin(t*3+i), .02+(1-np.cos(t))*high*.60], 1)
        for k in range(10): d = melt(d, stick(P, pts[k], pts[k+1], .031-.0010*k, .030-.0010*k), .012)
    return P, d+rough(P, .2, .003), (-.52, -.62, -.14)

BONE, STAIN = arr([.36, .305, .205]), arr([.085, .060, .034])
for name, make, near, far, side, ground, tilt in (('skull', skull, 1100, 240, 256, .14, (-.52, .20)), ('bone', bone, 420, 90, 128, .30, (0, 0)), ('ribs', ribs, 1500, 420, 256, .05, (0, 0))):
    bpy.ops.wm.read_factory_settings(use_empty=True); P, d, lo = make(); g = openvdb.FloatGrid(1.0); g.copyFromArray(np.clip(d, -.05, .05).astype('f4')); g.background = .05; pts, tris, quads = g.convertToPolygons(isovalue=0, adaptivity=0)
    V = pts.astype('f8')*VOXEL+arr(lo); T = np.concatenate([tris, quads[:, [0, 1, 2]], quads[:, [0, 2, 3]]]).astype('i8')[:, ::-1]; f = V[T]; T = T if np.einsum('ij,ij->', f[:, 0], np.cross(f[:, 1], f[:, 2])) > 0 else T[:, ::-1]
    a, b = tilt; V = V @ arr([[1, 0, 0], [0, np.cos(a), -np.sin(a)], [0, np.sin(a), np.cos(a)]]).T @ arr([[np.cos(b), 0, np.sin(b)], [0, 1, 0], [-np.sin(b), 0, np.cos(b)]]).T; V[:, 2] -= V[:, 2].min()+ground*np.ptp(V[:, 2]); N = normals(V, T); h = hollows(V, T, N, {4: .4, 25: .4, 90: .4}); print(name, 'heavy', len(T), flush=True)
    o = lighter(mesh('high', V, T), near*1.1); bm = bmesh.new(); bm.from_mesh(o.data); bmesh.ops.bisect_plane(bm, geom=bm.verts[:]+bm.edges[:]+bm.faces[:], plane_co=(0, 0, -.035), plane_no=(0, 0, -1), clear_outer=True); bmesh.ops.triangulate(bm, faces=bm.faces[:]); bm.to_mesh(o.data); bm.free(); unwrapped(o, .015)
    X, Y, H, B, at, Q = texels(o, V, T, side); deep = (h[T[H]]*B).sum(1); HN = unit((N[T[H]]*B[..., None]).sum(1)); blotch = np.clip(.5+rough(at[None, None], .35, .55)[0, 0]+rough(at[None, None], .09, .22)[0, 0], 0, 1)
    dirt = np.clip(.16+.42*np.clip(deep, 0, 1.6)+.30*blotch+.9*np.clip(1-at[:, 2]/.09, 0, 1)-.25*np.clip(HN[:, 2], 0, 1), 0, .95)[:, None]; c = (BONE*(1-dirt)+STAIN*dirt)*np.clip(1-.30*deep, .16, 1.25)[:, None]*np.clip(1+.5*((HN-Q) @ unit(arr([.15, .1, 1.]))), .7, 1.25)[:, None]
    if name == 'skull': c = c*np.clip((deep < 1.0)+.55, .55, 1)[:, None]
    im = picture(OUT, name+'_color', side, X, Y, c); less = lighter(o, far); written(o, OUT, name, im); written(less, OUT, name+'_far', im)
