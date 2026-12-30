# rocks9.py -- D OUT [ROCK...] : the four mossy rocks (D/m9.npz, D/m9_tex.npy), each a model of its own: about 1300 triangles, and 260 for the far camera
# wearing the same picture. Three pictures of each: its green moss, the moss dried up, and the bare rock.
import bpy, bmesh, sys, os, numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from light import mesh, lighter, normals, hollows, unwrapped, texels, picture, written, unit
D, OUT, *ONLY = sys.argv[sys.argv.index('--')+1:]; SIDE, NEAR, FAR = 512, 1300, 260
BURIED = .16                                    # the share of its height that lies in the ground
MOSS = np.array([.50, .90, 1.7])                # the moss's own yellowish green made that of the green land's grass
DRY, BARE = np.array([.158, .128, .060]), np.array([.125, .118, .106])      # what the moss becomes (linear), as bright as it is on the whole
z = np.load(f'{D}/m9.npz'); v, tri, uv = z['v'].astype('f8'), z['tri'], z['uv'].reshape(-1, 3, 2); tex = np.load(f'{D}/m9_tex.npy')/255.; TS = tex.shape[0]
step = lambda lo, hi, x: (lambda t: t*t*(3-2*t))(np.clip((x-lo)/(hi-lo), 0, 1)); lin = lambda c: np.where(c <= .04045, c/12.92, ((c+.055)/1.055)**2.4)
# The rocks: by where they lie. The two that touch are parted by a plane, less a little on both sides of it, where scraps of each hang on the other.
mid = v[tri].mean(1)[:, :2]; east = (mid-[.42, -.15]) @ [.42, .906]; k = np.round(v/1e-4).astype('i8')+20000; _, weld = np.unique(k[:, 0]+(k[:, 1] << 20)+(k[:, 2] << 40), return_inverse=True)
lab = np.arange(weld.max()+1); e = np.concatenate([weld[tri[:, :2]], weld[tri[:, 1:]]])
while True:
    low = np.minimum(lab[e[:, 0]], lab[e[:, 1]]); new = lab.copy(); np.minimum.at(new, e[:, 0], low); np.minimum.at(new, e[:, 1], low); new = new[new]
    if (new == lab).all(): break
    lab = new
piece = lab[weld[tri[:, 0]]]; ids, count = np.unique(piece, return_counts=True); ids = ids[np.argsort(-count)]
ROCKS = {'1': piece == ids[0], '2': (piece == ids[1]) & (east > .03), '3': (piece == ids[1]) & (east < -.045), '4': piece == ids[2]}

def whole(bm):                                  # only its largest piece: parting the two that touch leaves scraps
    left, pieces = set(bm.verts), []
    while left:
        near = [left.pop()]; one = set(near)
        while near:
            for e in near.pop().link_edges:
                for x in e.verts:
                    if x in left: left.discard(x); one.add(x); near.append(x)
        pieces.append(one)
    pieces.sort(key=len); bmesh.ops.delete(bm, geom=[x for p in pieces[:-1] for x in p], context='VERTS')

for key, mine in ROCKS.items():
    if ONLY and key not in ONLY: continue
    bpy.ops.wm.read_factory_settings(use_empty=True); T, UV = tri[mine], uv[mine]; used, T = np.unique(weld[T], return_inverse=True); T = T.reshape(-1, 3); first = np.zeros(weld.max()+1, 'i8'); first[weld] = np.arange(len(weld)); V = v[first[used]].copy()
    good = (T[:, 0] != T[:, 1]) & (T[:, 1] != T[:, 2]) & (T[:, 0] != T[:, 2]); T, UV = T[good], UV[good]; ground = V[:, 2].min()+BURIED*np.ptp(V[:, 2]); V -= [*((V.min(0)+V.max(0))/2)[:2], ground]
    N = normals(V, T); print('rock', key, 'triangles', len(T), 'size', np.ptp(V, 0).round(3), flush=True)
    hollow = hollows(V, T, N, {6: .30, 30: .35, 120: .35})
    # the light shape, cut off a little under the ground
    o = lighter(mesh('high', V, T), NEAR*1.12); bm = bmesh.new(); bm.from_mesh(o.data); whole(bm); bmesh.ops.holes_fill(bm, edges=[x for x in bm.edges if x.is_boundary], sides=0); bmesh.ops.bisect_plane(bm, geom=bm.verts[:]+bm.edges[:]+bm.faces[:], plane_co=(0, 0, -.05), plane_no=(0, 0, -1), clear_outer=True); bmesh.ops.triangulate(bm, faces=bm.faces[:]); bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:]); bm.to_mesh(o.data); bm.free()
    unwrapped(o); X, Y, H, B, at, Q = texels(o, V, T, SIDE)          # its pictures: each texel from the nearest place of the original
    place = np.clip((UV[H]*B[..., None]).sum(1)*TS-.5, 0, TS-1.01); ij = place.astype(int); f = place-ij; g = lambda dx, dy: lin(tex[ij[:, 1]+dy, ij[:, 0]+dx]); C = (g(0, 0)*(1-f[:, :1])+g(1, 0)*f[:, :1])*(1-f[:, 1:])+(g(0, 1)*(1-f[:, :1])+g(1, 1)*f[:, :1])*f[:, 1:]
    HN = unit((N[T[H]]*B[..., None]).sum(1)); shade = np.clip(1-.27*(hollow[T[H]]*B).sum(1), .30, 1.5)*np.interp(HN[:, 2], [-.3, .35, .95], [.50, .82, 1.16])*np.clip(1+.6*((HN-Q) @ unit(np.array([.15, .1, 1.]))), .65, 1.3)*np.interp(at[:, 2], [-.03, .10], [.62, 1.])
    moss = step(.08, .34, (C[:, 1]-np.maximum(C[:, 0], C[:, 2]))/np.maximum(C[:, 1], 1e-4)); light = C @ [.2126, .7152, .0722]; of_moss = max(float((light*moss).sum()/moss.sum()), 1e-4); print('  moss', round(float(moss.mean()), 2), 'its light', round(of_moss, 4), 'stone', C[moss < .05].mean(0).round(3) if (moss < .05).any() else '-', flush=True)
    # stone here and there is as pale as chalk: evened out; and what is left on it of the moss's green goes with the moss
    stone = C*np.clip((.11/np.maximum(light, 1e-3))**.35, .55, 1.6)[:, None]; gray = (stone @ [.2126, .7152, .0722])[:, None]; grain = np.clip(light/of_moss, .15, 3)**.8; moss = moss[:, None]; grain = grain[:, None]
    looks = {'': stone*(1-moss)+C*MOSS*moss, '_dry': (stone*.35+gray*[1.12, .98, .74]*.65)*(1-moss)+DRY*grain*moss, '_bare': (stone*.12+gray*[1.03, 1., .93]*.88)*(1-moss)+BARE*grain*moss}
    pictures = {look: picture(OUT, f'rock_{key}{look}_color', SIDE, X, Y, c*shade[:, None]) for look, c in looks.items()}
    far = lighter(o, FAR); written(o, OUT, f'rock_{key}', pictures['']); written(far, OUT, f'rock_{key}_far', pictures[''])
