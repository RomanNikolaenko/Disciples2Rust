# leaves13.py -- OUT MAPLE.fbx MAPLE.png BROWN.fbx BROWN.png : drifts of fallen leaves out of two
# of the owner's leaves. Each leaf is seen from above once: what is seen is its picture, its
# outline (simplified) its shape. The leaves then fall one by one, each onto the ground or onto
# those that lie there already. LOOK=1 also saves each leaf's outline over its picture.
import bpy, sys, os, numpy as np
from mathutils import Matrix, Vector
from mathutils.geometry import delaunay_2d_cdt
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from light import mesh, written, srgb
OUT, *FILES = sys.argv[sys.argv.index('--')+1:]; arr = np.array; SEEN = 1024; CELL = 256
linear = lambda c: np.where(c <= .04045, c/12.92, ((np.clip(c, 0, None)+.055)/1.055)**2.4)

# ---- a leaf seen from above
def shot(path):
    bpy.context.scene.render.filepath = path; bpy.ops.render.render(write_still=True); im = bpy.data.images.load(path); p = np.empty(SEEN*SEEN*4, 'f4'); im.pixels.foreach_get(p); bpy.data.images.remove(im); os.remove(path); return p.reshape(SEEN, SEEN, 4).astype('f8')
def seen(fbx, png):                             # its colors (linear, its relief lightly painted in) and where it is; both leaves lie in the plane y = 0
    bpy.ops.wm.read_factory_settings(use_empty=True); bpy.ops.import_scene.fbx(filepath=fbx); o = next(o for o in bpy.context.scene.objects if o.type == 'MESH'); box = arr([o.matrix_world @ Vector(c) for c in o.bound_box]); lo, hi = box.min(0), box.max(0)
    mat = bpy.data.materials.new('m'); mat.use_nodes = True; tx = mat.node_tree.nodes.new('ShaderNodeTexImage'); tx.image = bpy.data.images.load(png); mat.node_tree.links.new(tx.outputs[0], mat.node_tree.nodes['Principled BSDF'].inputs[0]); mat.node_tree.nodes.active = tx; o.data.materials.clear(); o.data.materials.append(mat)
    s = bpy.context.scene; r = s.render; r.engine = 'BLENDER_WORKBENCH'; r.resolution_x = r.resolution_y = SEEN; r.film_transparent = True; r.image_settings.color_mode = 'RGBA'; s.view_settings.view_transform = 'Standard'; sh = s.display.shading
    cam = bpy.data.cameras.new('c'); cam.type = 'ORTHO'; cam.ortho_scale = float((hi-lo).max()*1.04); co = bpy.data.objects.new('c', cam); s.collection.objects.link(co); s.camera = co; co.matrix_world = Matrix.Translation(((lo[0]+hi[0])/2, lo[1]-5, (lo[2]+hi[2])/2)) @ Matrix.Rotation(np.pi/2, 4, 'X')
    sh.light, sh.color_type = 'FLAT', 'TEXTURE'; c = shot(f'{OUT}/_seen.png'); sh.light, sh.color_type, sh.single_color = 'STUDIO', 'SINGLE', (.5, .5, .5); lit = shot(f'{OUT}/_seen.png')[..., :3].mean(-1); on = c[..., 3] > .5
    relief = np.clip(lit/lit[on].mean(), .55, 1.5)**.8; return linear(c[..., :3])*relief[..., None], on

# ---- its outline
def grown(m, by):                               # a mask grown (by > 0) or shrunk by so many pixels
    m = m if by > 0 else ~m
    for k in range(abs(by)):
        n = m.copy(); n[1:] |= m[:-1]; n[:-1] |= m[1:]; n[:, 1:] |= m[:, :-1]; n[:, :-1] |= m[:, 1:]
        if k % 2: n[1:, 1:] |= m[:-1, :-1]; n[:-1, :-1] |= m[1:, 1:]; n[1:, :-1] |= m[:-1, 1:]; n[:-1, 1:] |= m[1:, :-1]
        m = n
    return m if by > 0 else ~m
def pieces(m):                                  # its connected parts, the largest first
    left = set(map(tuple, np.argwhere(m))); out = []
    while left:
        now = [left.pop()]; part = []
        while now:
            y, x = now.pop(); part.append((y, x))
            for q in ((y+1, x), (y-1, x), (y, x+1), (y, x-1), (y+1, x+1), (y-1, x-1), (y+1, x-1), (y-1, x+1)):
                if q in left: left.remove(q); now.append(q)
        out.append(part)
    return sorted(out, key=len, reverse=True)
def masked(part): m = np.zeros((SEEN, SEEN), bool); p = arr(part); m[p[:, 0], p[:, 1]] = True; return m
def border(m):                                  # round the mask, pixel by pixel (x, y)
    ways = [(0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1)]; y, x = np.argwhere(m)[0]; start = (y, x); d = 0; out = []
    while True:
        out.append((x, y))
        for k in range(8):
            e = (d+6+k) % 8; q = (y+ways[e][0], x+ways[e][1])
            if m[q]: y, x = q; d = e; break
        if (y, x) == start and len(out) > 2: return arr(out, float)
def simpler(P, want):                           # the corners that matter most: the farthest from the line between their neighbours, one by one
    a = int(np.argmax(((P-P.mean(0))**2).sum(1))); P = np.roll(P, -a, 0); n = len(P); keep = [0, int(np.argmax(((P-P[0])**2).sum(1))), n]; Q = np.concatenate([P, P[:1]])
    def worst(i, j):
        if j-i < 2: return (-1, i, i, j)
        d = Q[j]-Q[i]; v = Q[i+1:j]-Q[i]; t = np.clip((v@d)/max(d@d, 1e-9), 0, 1); e = ((v-t[:, None]*d)**2).sum(1); k = int(np.argmax(e)); return (e[k], i+1+k, i, j)
    parts = [worst(i, j) for i, j in zip(keep, keep[1:])]
    while len(keep)-1 < want: b = max(parts); parts.remove(b); parts += [worst(b[2], b[1]), worst(b[1], b[3])]; keep = sorted(keep+[b[1]])
    return Q[keep[:-1]]
def cut(m, corners, inside):                    # the blade in triangles: its corners, and places inside to bend it at
    P = simpler(border(m), corners); room = np.argwhere(grown(m, -int(SEEN*.055)))[:, ::-1].astype(float); have = P.copy(); more = []
    for _ in range(inside): d = ((room[::7, None]-have[None])**2).sum(-1).min(1); q = room[::7][int(np.argmax(d))]; more.append(q); have = np.concatenate([have, q[None]])
    n = len(P); V, _, F, *_ = delaunay_2d_cdt([Vector(p) for p in [*P, *more]], [(k, (k+1) % n) for k in range(n)], [], 1, 1e-4); V = arr(V); T = arr([f for f in F]); a, b, c = V[T[:, 0]], V[T[:, 1]], V[T[:, 2]]; back = (b-a)[:, 0]*(c-a)[:, 1]-(b-a)[:, 1]*(c-a)[:, 0] < 0; T[back] = T[back][:, ::-1]; return V, T, P

class Leaf: pass
def leaf(fbx, png, corners, inside):
    s = Leaf(); s.color, s.on = seen(fbx, png); whole = masked(pieces(s.on)[0]); thin = pieces(whole & ~grown(grown(whole, -11), 13))[0]; blade = masked(pieces(whole & ~masked(thin))[0]); stalk = arr(thin, float)[:, ::-1]
    edge = border(blade); foot = edge[np.argmin(((edge[:, None]-stalk[None, ::9])**2).sum(-1).min(1))]; away = np.sqrt(((stalk-foot)**2).sum(1)); far = np.linspace(0, away.max(), 5); line = arr([foot+(blade_mid(blade)-foot)*.05]+[stalk[(away > a) & (away <= b)].mean(0) for a, b in zip(far, far[1:])])
    y, x = np.nonzero(whole); s.lo, s.hi = arr([x.min(), y.min()], float), arr([x.max()+1, y.max()+1], float); s.mid = blade_mid(blade); q = edge-s.mid; s.long = np.ptp(q, 0).max(); s.stalk = (line-s.mid)/s.long; s.way = (s.mid-foot)/np.linalg.norm(s.mid-foot); s.cuts = []
    for c, i in zip(corners, inside): V, T, P = cut(blade, c, i); s.cuts.append(((V-s.mid)/s.long, T, (P-s.mid)/s.long))
    s.uv = lambda p: np.clip((arr(p)*s.long+s.mid-s.lo)/(s.hi-s.lo), .004, .996); s.wide = 9/s.long; return s
def blade_mid(m): return np.argwhere(m)[:, ::-1].mean(0)

# ---- the picture: every leaf in a few shades of its own, and dark earth
def cell(s, shade):                             # the leaf stretched over a cell, its colors carried on past its edge
    m = 5; gx = s.lo[0]+(np.arange(CELL)+.5-m)/(CELL-2*m)*(s.hi-s.lo)[0]; gy = s.lo[1]+(np.arange(CELL)+.5-m)/(CELL-2*m)*(s.hi-s.lo)[1]; r = 4; sub = (np.arange(r)+.5)/r-.5; c, w = np.zeros((CELL, CELL, 3)), np.zeros((CELL, CELL)); inner = grown(s.on, -3)
    for dy in sub:
        for dx in sub: x = (gx+dx*(gx[1]-gx[0])).astype(int).clip(0, SEEN-1); y = (gy+dy*(gy[1]-gy[0])).astype(int).clip(0, SEEN-1); on = inner[y][:, x]; c += s.color[y][:, x]*on[..., None]; w += on
    full = w > 0; c[full] /= w[full][:, None]
    while not full.all():
        n = np.zeros_like(c); k = np.zeros_like(w)
        for ax, sh in ((0, 1), (0, -1), (1, 1), (1, -1)): f = np.roll(full, sh, ax); n += np.roll(c, sh, ax)*f[..., None]; k += f
        new = ~full & (k > 0); c[new] = n[new]/k[new][:, None]; full |= new
    gray = c.mean(-1, keepdims=True); by, dull = shade; return (gray*dull+c*(1-dull))*arr(by)
SHADES = {'maple': [((.92, .92, .92), .05), ((.95, 1.55, .9), .08), ((.58, .42, .34), .10), ((.95, .82, .42), .35)], 'brown': [((1.05, 1.05, 1.05), 0), ((1.55, 1.35, 1.0), .05), ((.66, .64, .66), .05)]}
def atlas(leaves):
    A = np.zeros((CELL*2, CELL*4, 3)); A[:] = (.040, .027, .013)
    for row, (name, s) in enumerate(leaves.items()):
        for k, shade in enumerate(SHADES[name]): A[row*CELL:(row+1)*CELL, k*CELL:(k+1)*CELL] = cell(s, shade)
    im = bpy.data.images.new('leaves_color', CELL*4, CELL*2); rgba = np.ones((CELL*2, CELL*4, 4), 'f4'); rgba[..., :3] = srgb(np.clip(A, 0, 1)); im.pixels.foreach_set(rgba.ravel()); im.filepath_raw = f'{OUT}/leaves_color.png'; im.file_format = 'PNG'; im.save()
def place(row, k, uv): m = 5/CELL; return (arr([k, row])+m+uv*(1-2*m))/arr([4, 2])

# ---- the drift
STEP = .006; HALF = 200                         # the pile's height, by place
def smooth(H, r):                               # a sheet laid over it: nowhere under it, and no sharper than a leaf bends
    for ax in (0, 1): H = np.max([np.roll(H, k, ax) for k in range(-r, r+1)], 0)
    for ax in (0, 1): H = np.mean([np.roll(H, k, ax) for k in range(-r, r+1)], 0)
    return H
def drift(leaves, seed, many, spread, far):
    pile = np.zeros((HALF*2, HALF*2)); V, UV, T = [], [], []; many = int(many*(1, .75, .42)[far]); grow = (1, 1.12, 1.45)[far]
    def add(v, uv, t): b = len(V); V.extend(map(tuple, v)); UV.extend(map(tuple, uv)); T.extend(tuple(b+i for i in f) for f in t)
    for i in range(many):
        rng = np.random.default_rng([seed, i])  # so that it lies in the same place in the far models
        name = ['maple', 'brown'][int(rng.random() < .46)]; s = leaves[name]; P, F, edge = s.cuts[far]; row = list(leaves).index(name); k = rng.choice(len(SHADES[name]), p=[.42, .24, .18, .16] if name == 'maple' else [.45, .3, .25]); size = (rng.uniform(.115, .165) if name == 'maple' else rng.uniform(.115, .160))*grow
        a = rng.uniform(0, 2*np.pi); turn = arr([[np.cos(a), -np.sin(a)], [np.sin(a), np.cos(a)]]); flip = arr([rng.choice([-1, 1]), 1]); x = rng.normal(0, 1, 2).clip(-2.1, 2.1)*spread; flat = lambda p: x+(arr(p)*flip*size)@turn.T
        # how a dry leaf bends: arched or cupped, more across its middle vein than along it, and a little warped
        g = np.floor(x/STEP).astype(int)+HALF; ground = pile[g[0]-6:g[0]+7, g[1]-6:g[1]+7].max() <= 0; calm = .45 if ground else 1   # one on the bare ground lies flatter
        way = s.way; across = arr([-way[1], way[0]]); arch = rng.uniform(.06, .24)*rng.choice([-1, 1], p=[.6, .4]); fold = rng.uniform(.04, .32)*(1 if name == 'brown' else .4); warp = rng.uniform(0, 6.3, 2)
        bend = lambda p: calm*size*(arch*((arr(p)@way)**2)*1.2+fold*np.abs(arr(p)@across)**1.5*(1 if arch > 0 else -.5)+.022*np.sin(arr(p)@way*9+warp[0])*np.sin(arr(p)@across*8+warp[1]))
        low = bend(P).min(); lean = arr(rng.normal(0, .05, 2))*(not ground); w = int(size*.95/STEP)+7; box = (slice(g[0]-w, g[0]+w), slice(g[1]-w, g[1]+w)); under = smooth(pile[box], 2)
        rest = lambda q: under[tuple(np.clip(np.floor(q/STEP).astype(int)+HALF-(g-w), 0, 2*w-1).T)]; high = lambda p: rest(flat(p))+(.0012 if ground else .0022)+bend(p)-low+(flat(p)-x)@lean+size*.5*np.abs(lean).sum()*.5; Z = high(P); G = flat(P)
        if ground and far < 2: E = edge[::2]; c = E.mean(0); q = flat(c+(E-c)*1.045); n = len(q); dark = delaunay_2d_cdt([Vector(e) for e in q], [(j, (j+1) % n) for j in range(n)], [], 1, 1e-6); add([(*e, .0007) for e in dark[0]], [(.97, .97)]*len(dark[0]), upward(arr(dark[0]), arr(dark[2])))
        add(np.c_[G, Z], place(row, k, s.uv(P)), upward(G, F))
        if far == 0:                            # its stalk, a narrow strip rising a little
            L = s.stalk; d = np.gradient(L, axis=0); d /= np.linalg.norm(d, axis=1)[:, None]; n = np.c_[-d[:, 1], d[:, 0]]*s.wide; both = np.concatenate([L-n, L+n]); m = len(L); up = np.tile(np.linspace(0, 1, m)**2*size*rng.uniform(0, .12), 2); z = high(both); z = np.maximum(z, rest(flat(both))+.0015)+up; t = [f for j in range(m-1) for f in ((j, j+1, m+j+1), (j, m+j+1, m+j))]; add(np.c_[flat(both), z], place(row, k, s.uv(np.tile(L, (2, 1)))), upward(flat(both), arr(t)))
        for f in F:                             # it lies there now
            p, z = G[f], Z[f]; lo, hi = np.floor(p.min(0)/STEP).astype(int), np.ceil(p.max(0)/STEP).astype(int)+1; gx, gy = np.meshgrid(np.arange(lo[0], hi[0]), np.arange(lo[1], hi[1]), indexing='ij'); q = np.stack([gx, gy], -1)*STEP+STEP/2; e0, e1 = p[1]-p[0], p[2]-p[0]; A = e0[0]*e1[1]-e0[1]*e1[0]
            if abs(A) < 1e-10: continue
            r = q-p[0]; u = (r[..., 0]*e1[1]-r[..., 1]*e1[0])/A; v = (e0[0]*r[..., 1]-e0[1]*r[..., 0])/A; on = (u > -.15) & (v > -.15) & (u+v < 1.15); X, Y = gx[on]+HALF, gy[on]+HALF; np.maximum.at(pile, (X, Y), (z[0]+u*(z[1]-z[0])+v*(z[2]-z[0]))[on])
    print(seed, far, 'leaves', many, 'pile', round(pile.max(), 3)); return arr(V), arr(UV), arr(T)
def upward(p, t): t = arr(t); a, b, c = p[t[:, 0]], p[t[:, 1]], p[t[:, 2]]; back = (b-a)[:, 0]*(c-a)[:, 1]-(b-a)[:, 1]*(c-a)[:, 0] < 0; t[back] = t[back][:, ::-1]; return t

leaves = {'maple': leaf(FILES[0], FILES[1], (46, 24, 12), (7, 2, 0)), 'brown': leaf(FILES[2], FILES[3], (22, 12, 7), (4, 1, 0))}
bpy.ops.wm.read_factory_settings(use_empty=True); atlas(leaves)
if os.environ.get('LOOK'): np.savez(f'{OUT}/_look.npz', **{f'{n}_{k}': v for n, s in leaves.items() for k, v in (('color', s.color), ('on', s.on), ('outline', s.cuts[0][2]*s.long+s.mid), ('stalk', s.stalk*s.long+s.mid))})
im = bpy.data.images['leaves_color']
for name, seed, many, spread in (('leaves_1', 9, 62, (.27, .17)), ('leaves_2', 4, 20, (.36, .27))):
    for far, end in enumerate(('', '_far', '_farther')):
        V, UV, T = drift(leaves, seed, many, arr(spread), far); o = mesh(name+end, V, T); me = o.data; layer = me.uv_layers.new(name='UVMap'); loops = np.empty(len(me.loops), 'i4'); me.loops.foreach_get('vertex_index', loops); layer.data.foreach_set('uv', UV[loops].astype('f4').ravel()); written(o, OUT, name+end, im)
