# lean.py -- light meshes out of skin.py's findings: ribbons that follow the real blades, a
# textured heart behind them, one atlas
import numpy as np
SX, SY = 10, 64                                  # a blade's strip in the atlas: texels across (one of padding a side), along
class Atlas:
    def __init__(s, w, h): s.w, s.h, s.a, s.x, s.y, s.row = w, h, np.zeros((h, w, 3)), 0, 0, 0; s.alpha = np.ones((h, w))
    def put(s, img, alpha=None):
        h, w = img.shape[:2]
        if s.x+w > s.w: s.x, s.y, s.row = 0, s.y+s.row, 0
        assert s.y+h <= s.h, 'atlas full'; s.a[s.y:s.y+h, s.x:s.x+w] = img
        if alpha is not None: s.alpha[s.y:s.y+h, s.x:s.x+w] = alpha
        at = (s.x, s.y); s.x += w; s.row = max(s.row, h); return at
class Mesh:
    def __init__(s): s.V, s.N, s.UV, s.T = [], [], [], []
    def add(s, V, N, UV, T): b = len(s.V); s.V += list(V); s.N += list(N); s.UV += list(UV); s.T += [tuple(b+i for i in t) for t in T]
def unit(a): return a/np.maximum(np.linalg.norm(a, axis=-1, keepdims=True), 1e-9)
class Blades:
    """each blade's own vertices, and the blade measured along them"""
    def __init__(s, r, light):
        s.r, s.light = r, light; b = r['blade']; s.order = np.argsort(b, kind='stable'); s.cut = np.searchsorted(b[s.order], np.arange(b.max()+2))
    def measure(s, i, deep, sigma=.02, extra=.0, minhalf=.002, maxhalf=1.0, cap=1.25, head=None):
        r = s.r; path, free = r['paths'][i].astype(int), int(r['free'][i]); lead = 0
        if head is not None:
            while lead < free and head[path[lead]]: lead += 1
        path, free, deep = path[lead:], free-lead, max(deep-lead, 0); ids = s.order[s.cut[i]:s.cut[i+1]]
        ids = ids[r['at'][ids] >= lead]
        if len(ids) < 12 or free < 4: return None
        line = r['P'][path].astype('f8'); arc = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(line, axis=0), axis=1))]); end = arc[min(int(deep), free-1)]+extra; end = min(end, arc[-1])
        if end < .03: return None
        q = r['v'][ids].astype('f8'); st = arc[r['at'][ids]-lead]; n = 24; u = np.linspace(0, end, n); c = np.stack([np.interp(u, arc, line[:, k]) for k in range(3)], 1); g = np.exp(-.5*((u[:, None]-u[None])/sigma)**2)
        def soft(x, w=None): m = g if w is None else g*w[None]; return m @ x/np.maximum(m.sum(1), 1e-9)[:, None]
        c = np.r_[c[:1], soft(c)[1:]]
        for _ in range(2):                       # move the line into the middle of what surrounds it
            k = np.clip(np.round(st/end*(n-1)).astype(int), 0, n-1); keep = st <= end*1.02; m = np.bincount(k[keep], minlength=n); mean = np.stack([np.bincount(k[keep], q[keep, a], n)/np.maximum(m, 1) for a in range(3)], 1); w = np.minimum(m, 8.)+1e-3; w[0] = 1e-3
            new = soft(np.where(m[:, None] > 0, mean, c), w); near = np.linalg.norm(new-c, axis=1) < .03; c = np.where(near[:, None], new, c)
        c[0] = line[0]; t = unit(np.gradient(c, axis=0)); keep = st <= end*1.02; k = k[keep]; off = q[keep]-c[k]; off -= (off*t[k]).sum(1, keepdims=True)*t[k]
        body = off[(k > 2)] if (k > 2).sum() > 10 else off; cov = np.einsum('ni,nj->nij', off, off); wid = np.linalg.eigh(body.T @ body)[1][:, 2]; sides = np.zeros((n, 3))
        for j in range(n):                       # which way it is flat, station by station
            w = g[j][k]; C = (cov*w[:, None, None]).sum(0); e = np.linalg.eigh(C)[1][:, 2]; e = e*np.sign(e @ wid+1e-9); sides[j] = e*.6+wid*.4
        sides -= (sides*t).sum(1, keepdims=True)*t; sides = unit(sides); lat = (off*sides[k]).sum(1); half = np.array([np.average(np.abs(lat), weights=g[j][k]+1e-9) for j in range(n)])*1.75; half = np.clip(half, minhalf, min(np.percentile(half, 40)*cap, maxhalf)); half = g @ half/g.sum(1)
        half *= np.interp(np.arange(n)/n, [0, .1, .3], [.1, .7, 1]); x = np.clip(((lat/np.maximum(half[k], 1e-4)+1)/2*(SX-2)).astype(int), 0, SX-3); y = np.clip((st[keep]/end*SY).astype(int), 0, SY-1); colr = r['col'][ids[keep]]/255.*s.light[ids[keep]][:, None]
        up = (r['nrm'][ids[keep]] @ np.array([0, 0, 1.])) ; w = .25+np.maximum(up, 0); acc = np.zeros((SY, SX-2, 3)); num = np.zeros((SY, SX-2)); np.add.at(acc, (y, x), colr*w[:, None]); np.add.at(num, (y, x), w)
        rowsum, rown = acc.sum(1), num.sum(1); have = np.nonzero(rown > 0)[0]; row = np.stack([np.interp(np.arange(SY), have, rowsum[have, a]/rown[have]) for a in range(3)], 1); ker = np.exp(-.5*((np.arange(SY)[:, None]-np.arange(SY)[None])/1.6)**2); row = ker @ row/ker.sum(1)[:, None]
        strip = np.where(num[..., None] > 0, acc/np.maximum(num, 1e-9)[..., None], row[:, None])*.7+row[:, None]*.3; strip = strip[:, np.r_[0, np.arange(SX-2), SX-3]]
        return dict(c=c, side=sides, half=half, strip=strip, length=end, t=t)
def ribbon(mesh, atlas, b, middle, tol=.007, most=6, grow=1.0, fewest=2, lift=1.5):
    n = len(b['c']); keep = [0, n-1]; c, side, half = b['c'], b['side'], b['half']*grow
    while len(keep) <= most:                     # stations where the blade bends or turns most
        worst, at = 0, None
        for a, z in zip(keep[:-1], keep[1:]):
            if z-a < 2: continue
            f = (np.arange(a, z+1)-a)[:, None]/(z-a); e = np.linalg.norm(c[a:z+1]-(c[a]*(1-f)+c[z]*f), axis=1)+.5*half[a:z+1]*np.linalg.norm(side[a:z+1]-unit(side[a]*(1-f)+side[z]*f), axis=1); j = e.argmax()
            if e[j] > worst: worst, at = e[j], a+j
        if at is None or (worst < tol and len(keep) > fewest): break
        keep = sorted(keep+[at])
    k = np.array(keep); s = side[k]; face = np.cross(s, b['t'][k])
    if face[:, 2].mean() < 0: s, face = -s, -face
    face = face*np.sign(face[:, 2:3]+1e-6); out = unit(np.append(c[0, :2]-middle[:2], 0)); nr = unit(face*.45+np.array([0, 0, lift])+out*.35); x0, y0 = atlas.put(b['strip']); u = k/(n-1); ty = (y0+.5+u*(SY-1))/atlas.h; V, N, UV, T = [c[0]], [nr[0]], [((x0+SX/2)/atlas.w, ty[0])], []
    for j in range(1, len(k)):
        for q in (-1, 1): V.append(c[k[j]]+s[j]*half[k[j]]*q); N.append(nr[j]); UV.append(((x0+SX/2+q*(SX/2-1.4))/atlas.w, ty[j]))
    T.append((0, 1, 2)); T += [t for j in range(1, len(k)-1) for i in (2*j-1,) for t in ((i, i+2, i+3), (i, i+3, i+1))]; mesh.add(V, N, UV, T); return len(T)
def heart(mesh, atlas, v, col, light, base, around=20, rings=7, share=62, dark=.8, w=384, h=160, squash=1.0, sink=.35, foot=.8, most=9., deep=.35, nrm=None, floor=0.):
    """a dome at the depth where the plant turns solid, wearing what is seen of it from outside"""
    q = (v-base)*np.array([1, 1, squash]); rad = np.linalg.norm(q, axis=1); az = np.arctan2(q[:, 1], q[:, 0]); el = np.arcsin(np.clip(q[:, 2]/np.maximum(rad, 1e-9), -1, 1)); el = np.clip(el, 0, np.pi/2)
    ring = np.linspace(0, np.pi/2, rings+1); R = np.zeros((rings+1, around))
    for i in range(rings+1):
        for j in range(around):
            a = -np.pi+j*2*np.pi/around; da = np.abs((az-a+np.pi) % (2*np.pi)-np.pi)*np.cos(ring[i]); m = (da < np.pi/around*1.6) & (np.abs(el-ring[i]) < .16) if i < rings else el > 1.35; x = rad[m]; R[i, j] = np.percentile(x, share) if len(x) > 20 else np.nan
    R = np.where(np.isnan(R), np.nanmedian(R, 1, keepdims=True), R); R = (R*2+np.roll(R, 1, 1)+np.roll(R, -1, 1))/4; R[rings] = R[rings].mean(); R[0] *= foot; R[1] *= (1+foot)/2; R = np.minimum(R, most)
    if nrm is not None:                          # the blades' own relief, painted in: lit from above and outside
        out = np.stack([np.cos(az), np.sin(az), np.zeros(len(az))], 1)*.62+np.array([0, 0, .78]); side = np.stack([-np.sin(az), np.cos(az), np.zeros(len(az))], 1); light = light*(.66+.4*np.clip((nrm*out).sum(1), 0, 1)+.1*(nrm*side).sum(1))
    X = ((az+np.pi)/(2*np.pi)*w).astype(int) % w; Y = np.clip((el/(np.pi/2)*h).astype(int), 0, h-1); fi, fj = el/(np.pi/2)*rings, (az+np.pi)/(2*np.pi)*around; i0, j0 = np.minimum(fi.astype(int), rings-1), fj.astype(int); a_, b_ = fi-i0, fj-j0; RR = np.concatenate([R, R[:, :1]], 1); j0 = np.minimum(j0, around-1)
    skin_ = (RR[i0, j0]*(1-b_)+RR[i0, j0+1]*b_)*(1-a_)+(RR[i0+1, j0]*(1-b_)+RR[i0+1, j0+1]*b_)*a_; in_ = (rad > skin_*.85) & (rad < skin_*1.25); X, Y, rad, col, light = X[in_], Y[in_], rad[in_], col[in_], light[in_]
    o = np.argsort(rad); img = np.zeros((h, w, 3)); shade = np.clip((rad/skin_[in_]-.85)/.4, 0, 1)*(1.1-deep)+deep; c = col/255.*(light*shade)[:, None]; img[Y[o], X[o]] = c[o]; full = np.zeros((h, w), bool); full[Y, X] = True
    if nrm is not None:                          # and what lies behind its neighbours is darker
        Z = np.zeros((h, w)); Z[Y[o], X[o]] = (rad/skin_[in_])[o]; m = full.astype('f8'); a, b = Z*m, m
        for _ in range(3): a, b = (sum(np.roll(a, s, x) for s in (-2, 0, 2) for x in (0, 1)), sum(np.roll(b, s, x) for s in (-2, 0, 2) for x in (0, 1)))
        img *= np.clip(1+(Z-a/np.maximum(b, 1e-9))*1.8, .68, 1.14)[..., None]*full[..., None]
    for _ in range(60):
        if full.all(): break
        acc = np.zeros_like(img); num = np.zeros((h, w))
        for dy, dx in ((1, 0), (-1, 0), (0, 1), (0, -1)): f = np.roll(full, (dy, dx), (0, 1)); acc += np.roll(img, (dy, dx), (0, 1))*f[..., None]; num += f
        new = ~full & (num > 0); img[new] = acc[new]/num[new][:, None]; full |= new
    if nrm is not None: img *= col.mean()/255.*.74/img.mean()
    if floor: img[~full] = img[full].mean(0); img = np.maximum(img, floor*img[full].mean(0))     # no black holes where nothing was seen
    img = img*(sink+(1-sink)*np.clip(np.arange(h)/h/.45, 0, 1))[:, None, None]; x0, y0 = atlas.put(np.clip(img*dark, 0, 1)); V, N, UV, T = [], [], [], []
    for i in range(rings+1):
        for j in range(around+1):
            a = -np.pi+j*2*np.pi/around; d = np.array([np.cos(a)*np.cos(ring[i]), np.sin(a)*np.cos(ring[i]), np.sin(ring[i])/squash]); V.append(base+d*R[i, j % around]); N.append(unit(d*.5+np.array([0, 0, 1.3]))); UV.append(((x0+.5+j/around*(w-1))/atlas.w, (y0+.5+i/rings*(h-1))/atlas.h))
    for i in range(rings):
        for j in range(around):
            a = i*(around+1)+j; b = a+around+1; T.append((a, a+1, b+1)) 
            if i < rings-1: T.append((a, b+1, b))
    mesh.add(V, N, UV, T); return len(T)
def save(bpy, mesh, atlas, out, name, origin):
    bare = (atlas.a.sum(2) == 0) & (atlas.alpha >= 1); atlas.a[bare] = atlas.a[~bare].mean(0)   # the picture made smaller mixes in what lies between
    V = np.array(mesh.V)-origin; T = np.array(mesh.T); T = T[np.argsort(-V[T][..., 2].mean(1), kind='stable')]   # the top first: seen from above it hides what comes after
    im = bpy.data.images.new(name+'_color', atlas.w, atlas.h, alpha=True); im.alpha_mode = 'CHANNEL_PACKED'; rgba = np.ones((atlas.h, atlas.w, 4), 'f4'); rgba[..., :3] = np.clip(atlas.a, 0, 1); rgba[..., 3] = atlas.alpha; im.pixels.foreach_set(rgba.ravel()); im.filepath_raw = f'{out}/{name}_color.png'; im.file_format = 'PNG'; im.save()
    me = bpy.data.meshes.new(name); me.from_pydata(V.tolist(), [], T.tolist()); l = me.uv_layers.new(); l.uv.foreach_set('vector', np.array(mesh.UV)[T.ravel()].ravel().astype('f4')); me.shade_smooth(); me.normals_split_custom_set_from_vertices([tuple(x) for x in mesh.N])
    mat = bpy.data.materials.new(name); mat.use_nodes = True; nt = mat.node_tree; tx = nt.nodes.new('ShaderNodeTexImage'); tx.image = im; nt.links.new(tx.outputs[0], nt.nodes['Principled BSDF'].inputs['Base Color']); me.materials.append(mat); ob = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(ob); ob.select_set(True); bpy.context.view_layer.objects.active = ob
    bpy.ops.export_scene.fbx(filepath=f'{out}/{name}.fbx', use_selection=True, object_types={'MESH'}, path_mode='STRIP', embed_textures=False, bake_anim=False, mesh_smooth_type='OFF'); print(name, 'triangles', len(T), 'vertices', len(V), 'size', np.round(np.ptp(V, 0), 2), flush=True)
def picture(x, y, depth, col, R, box, reach=1.0):
    """what is seen of points looking down `depth`: colors spread past their edge, how much is covered, the relief"""
    h, w = R; X = np.clip(((x-box[0])/(box[1]-box[0])*w).astype(int), 0, w-1); Y = np.clip(((y-box[2])/(box[3]-box[2])*h).astype(int), 0, h-1); o = np.argsort(depth); img, Z, full = np.zeros((h, w, 3)), np.zeros((h, w)), np.zeros((h, w), bool)
    img[Y[o], X[o]] = col[o]; Z[Y[o], X[o]] = depth[o]; full[Y, X] = True; roll = lambda a, s: np.roll(a, s, (0, 1)); four = ((1, 0), (-1, 0), (0, 1), (0, -1)); shut = np.pad(full, 6)
    for grow in (1, 0): m = [np.roll(shut, s, (0, 1)) for s in four]; shut = shut | m[0] | m[1] | m[2] | m[3] if grow else shut & m[0] & m[1] & m[2] & m[3]
    shut = shut[6:-6, 6:-6] | full; alpha = (shut*2.+sum(roll(shut, s) for s in four))/6
    for _ in range(max(h, w)):
        if full.all(): break
        acc, az, num = np.zeros_like(img), np.zeros((h, w)), np.zeros((h, w))
        for s in four: g = roll(full, s); acc += roll(img, s)*g[..., None]; az += roll(Z, s)*g; num += g
        new = ~full & (num > 0); img[new] = acc[new]/num[new][:, None]; Z[new] = az[new]/num[new]; full |= new
    for _ in range(3): Z = (Z*2+sum(roll(Z, s) for s in four))/6
    return img, alpha, Z
def daisy(mesh, atlas, m, f, q, col, nrm, R=160, around=16):
    """a flower head as it is: its relief as a mesh, its petals cut out by their own outline"""
    f = unit(f); ax = unit(np.cross([0, 0, 1.], f)); ay = np.cross(f, ax); p = q-m; x, y, h = p @ ax, p @ ay, p @ f; rad = np.hypot(x, y); face = nrm @ f; size = np.percentile(rad, 99.3)*1.03; ok = (rad < size) & (face > .02)
    img, alpha, Z = picture(x[ok], y[ok], h[ok], (col/255.*(.42+.6*np.clip(face, 0, 1)**1.4)[:, None])[ok], (R, R), (-size*1.04, size*1.04, -size*1.04, size*1.04)); x0, y0 = atlas.put(np.clip(img, 0, 1), alpha); V, N, UV, T = [], [], [], []; W = size*1.04; out = size/np.cos(np.pi/around)
    def put(u, w): i, j = [int(np.clip((s/W+1)/2*R, 0, R-1)) for s in (w, u)]; V.append(m+ax*u+ay*w+f*Z[i, j]); N.append(unit(f*.6+np.array([0, 0, .8]))); UV.append(((x0+np.clip((u/W+1)/2*R, .5, R-.5))/atlas.w, (y0+np.clip((w/W+1)/2*R, .5, R-.5))/atlas.h))
    put(0, 0)
    for g in (.3, .68): [put(g*size*np.cos(a), g*size*np.sin(a)) for a in np.arange(around//(2 if g < .5 else 1))*2*np.pi/(around//(2 if g < .5 else 1))]
    for a in np.arange(around)*2*np.pi/around: put(out*np.cos(a), out*np.sin(a))
    n = around//2; I = lambda i: 1+i % n; J = lambda i: 1+n+i % around; K = lambda i: 1+n+around+i % around
    for i in range(n): T += [(0, I(i), I(i+1)), (I(i), J(2*i), J(2*i+1)), (I(i), J(2*i+1), I(i+1)), (I(i+1), J(2*i+1), J(2*i+2))]
    for i in range(around): T += [(J(i), K(i), K(i+1)), (J(i), K(i+1), J(i+1))]
    mesh.add(V, N, UV, T); return len(T), size
def frond(mesh, atlas, p, col, nrm, stations=8, w=72, h=160, faces=2, dark=.68):
    """a seed head: two crossed surfaces bent along its own axis, each cut out by its own outline"""
    m = p.mean(0); ax = np.linalg.svd((p-m)[::max(1, len(p)//8000)], full_matrices=False)[2]; s = (p-m) @ ax[0]; lo, hi = np.percentile(s, [.2, 99.8]); u = np.clip((s-lo)/(hi-lo), 0, 1); g = np.linspace(0, 1, stations); line = []
    for x in g: k = np.exp(-.5*((u-x)/.07)**2); line.append((p*k[:, None]).sum(0)/k.sum())
    line = np.array(line); line += (line[[0]]-line[[1]])*.35*(1-g[:, None]*7).clip(0)+(line[[-1]]-line[[-2]])*.35*(g[:, None]*7-6).clip(0); t = unit(np.gradient(line, axis=0)); c = np.stack([np.interp(u, g, line[:, i]) for i in range(3)], 1); e1 = unit(ax[1]-t*(t @ ax[1])[:, None]); e2 = np.cross(t, e1); near = np.clip(np.round(u*(stations-1)).astype(int), 0, stations-1); off = p-c; a, b = (off*e1[near]).sum(1), (off*e2[near]).sum(1); total = 0
    for A, B_, ea, eb in ((a, b, e1, e2), (b, a, e2, e1))[:faces]:
        W = np.percentile(np.abs(A), 99)*1.05; d = np.percentile(np.abs(B_), 90)+1e-6; ww = max(12, int(w*min(1, W/(.25*(hi-lo)))))
        img, alpha, Z = picture(A, u, B_, col/255.*(np.clip(.8+.2*B_/d, .5, 1)*(dark+.5*np.clip(np.abs((nrm*eb[near]).sum(1))*.7+(nrm*t[near]).sum(1)*-.3+.1, 0, 1)))[:, None], (h, ww), (-W, W, 0, 1.0001)); x0, y0 = atlas.put(np.clip(img, 0, 1), alpha); V, N, UV, T = [], [], [], []
        for i in range(stations):
            for q in (-1, 0, 1): V.append(line[i]+ea[i]*W*q+eb[i]*(.35*d if q == 0 else 0)); N.append(unit(ea[i]*q*.4+np.array([0, 0, 1.]))); UV.append(((x0+ww/2+q*(ww/2-.5))/atlas.w, (y0+.5+g[i]*(h-1))/atlas.h))
        for i in range(stations-1):
            for q in (0, 1): j = i*3+q; T += [(j, j+1, j+4), (j, j+4, j+3)]
        mesh.add(V, N, UV, T); total += len(T)
    return total, hi-lo
def clusters(p, size, least):
    k = np.floor((p-p.min(0))/size).astype(int); u, inv = np.unique(k, axis=0, return_inverse=True); inv = inv.ravel(); where = {tuple(x): i for i, x in enumerate(u)}; lab = np.full(len(u), -1); n = 0
    for i in range(len(u)):
        if lab[i] >= 0: continue
        st = [i]; lab[i] = n
        while st:
            j = st.pop()
            for d in np.ndindex(3, 3, 3):
                m = where.get((u[j][0]+d[0]-1, u[j][1]+d[1]-1, u[j][2]+d[2]-1))
                if m is not None and lab[m] < 0: lab[m] = n; st.append(m)
        n += 1
    lab = lab[inv]; return [np.nonzero(lab == i)[0] for i in np.argsort(-np.bincount(lab)) if (lab == i).sum() >= least]

def pieces(p, nrm, k, rounds=25):
    """a heap of leaves, taken apart by where they are and which way they face"""
    f = np.where((nrm[:, 2] < 0)[:, None], -nrm, nrm); x = np.c_[p, f*.07]; c = [x[0]]
    for _ in range(k-1): d = np.min([((x-q)**2).sum(1) for q in c], 0); c.append(x[d.argmax()])
    c = np.array(c)
    for _ in range(rounds): w = np.array([((x-q)**2).sum(1) for q in c]).argmin(0); c = np.array([x[w == i].mean(0) if (w == i).any() else c[i] for i in range(k)])
    return [np.nonzero(w == i)[0] for i in range(k) if (w == i).sum() > 300]
