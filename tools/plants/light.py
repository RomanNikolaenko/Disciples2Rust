# light.py : what the makers of light solid things share (rocks9.py, bones10.py): a heavy shape simplified, laid out flat, and painted from the heavy one.
import bpy, re, time, numpy as np
from mathutils.bvhtree import BVHTree
from lean import unit
t0 = time.time()
srgb = lambda c: np.where(c <= .0031308, c*12.92, 1.055*np.clip(c, 1e-9, 1)**(1/2.4)-.055)

def mesh(name, V, T):
    me = bpy.data.meshes.new(name); me.vertices.add(len(V)); me.vertices.foreach_set('co', V.astype('f4').ravel()); n = len(T); me.loops.add(n*3); me.loops.foreach_set('vertex_index', T.astype('i4').ravel()); me.polygons.add(n); me.polygons.foreach_set('loop_start', np.arange(0, n*3, 3, dtype='i4')); me.update(); me.validate()
    o = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(o); return o
def lighter(o, want):                           # a copy of about `want` triangles
    m = o.modifiers.new('d', 'DECIMATE'); m.ratio = min(want/max(len(o.data.polygons), 1), 1); m.use_collapse_triangulate = True; me = bpy.data.meshes.new_from_object(o.evaluated_get(bpy.context.evaluated_depsgraph_get())); o.modifiers.remove(m); r = bpy.data.objects.new(o.name+'_l', me); bpy.context.scene.collection.objects.link(r); return r
def arrays(me):
    me.calc_loop_triangles(); V = np.empty(len(me.vertices)*3, 'f4'); me.vertices.foreach_get('co', V); T = np.empty(len(me.loop_triangles)*3, 'i4'); me.loop_triangles.foreach_get('vertices', T); return V.reshape(-1, 3).astype('f8'), T.reshape(-1, 3)
def normals(V, T):
    f = np.cross(V[T[:, 1]]-V[T[:, 0]], V[T[:, 2]]-V[T[:, 0]]); return unit(np.stack([sum(np.bincount(T[:, k], f[:, i], len(V)) for k in range(3)) for i in range(3)], 1))
def hollows(V, T, N, reach):                    # how hollow each place is, near and far round it (steps along the edges: weight): the light shape has no such detail, so it is painted in
    E = np.concatenate([T[:, [0, 1]], T[:, [1, 2]], T[:, [2, 0]]]); deg = np.maximum(np.bincount(E[:, 0], minlength=len(V)), 1)[:, None]; mean = V.copy(); total = 0
    for turn in range(1, max(reach)+1):
        mean = np.stack([np.bincount(E[:, 0], mean[E[:, 1], i], len(V)) for i in range(3)], 1)/deg
        if turn in reach: d = ((mean-V)*N).sum(1); total = total+np.clip(d/np.abs(d).std(), -2.5, 2.5)*reach[turn]
    return total
def unwrapped(o, margin=.012):
    for x in bpy.context.scene.objects: x.select_set(x == o)
    bpy.context.view_layer.objects.active = o; o.data.uv_layers.new(name='UVMap'); bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.uv.smart_project(angle_limit=1.15, island_margin=margin, area_weight=.3); bpy.ops.object.mode_set(mode='OBJECT')
def texels(o, V, T, SIDE):                      # of the light shape's picture: x, y; the nearest triangle of the heavy one, the shares of its corners, the place; the light one's normal
    LV, LT = arrays(o.data); LN = normals(LV, LT); loops = np.empty(len(o.data.loop_triangles)*3, 'i4'); o.data.loop_triangles.foreach_get('loops', loops); LU = np.empty(len(o.data.loops)*2, 'f4'); o.data.uv_layers[0].data.foreach_get('uv', LU); LU = LU.reshape(-1, 2)[loops].reshape(-1, 3, 2)*SIDE; X, Y, P, Q = [], [], [], []
    for t, q in zip(LT, LU):
        (x0, y0), (x1, y1) = np.maximum(np.floor(q.min(0)).astype(int)-2, 0), np.minimum(np.ceil(q.max(0)).astype(int)+3, SIDE); gx, gy = np.meshgrid(np.arange(x0, x1), np.arange(y0, y1)); a, b, c = q; A = (b-a)[0]*(c-a)[1]-(b-a)[1]*(c-a)[0]
        if abs(A) < 1e-9: continue
        dx, dy = gx+.5-a[0], gy+.5-a[1]; s = (dx*(c-a)[1]-dy*(c-a)[0])/A; w = ((b-a)[0]*dy-(b-a)[1]*dx)/A; pad = 1.6*max(np.abs(b-a).max(), np.abs(c-a).max())/abs(A); on = (s > -pad) & (w > -pad) & (1-s-w > -pad); s, w = s[on], w[on]
        X.append(gx[on]); Y.append(gy[on]); P.append(LV[t[0]]*(1-s-w)[:, None]+LV[t[1]]*s[:, None]+LV[t[2]]*w[:, None]); Q.append(np.concatenate([np.minimum(np.minimum(s, w), 1-s-w)[:, None], unit(LN[t[0]]*(1-s-w)[:, None]+LN[t[1]]*s[:, None]+LN[t[2]]*w[:, None])], 1))
    X, Y, P, Q = map(np.concatenate, (X, Y, P, Q)); k = np.argsort(Q[:, 0], kind='stable'); X, Y, P, Q = X[k], Y[k], P[k], Q[k]; _, last = np.unique((Y*SIDE+X)[::-1], return_index=True); last = len(X)-1-last; X, Y, P, Q = X[last], Y[last], P[last], Q[last, 1:]
    bvh = BVHTree.FromPolygons(V.tolist(), T.tolist()); hit = [bvh.find_nearest(p) for p in P.tolist()]; H, at = np.array([h[2] for h in hit]), np.array([h[0][:] for h in hit]); a, b, c = V[T[H, 0]], V[T[H, 1]], V[T[H, 2]]
    e0, e1, e2 = b-a, c-a, at-a; dot = lambda p, q: (p*q).sum(1); den = np.maximum(dot(e0, e0)*dot(e1, e1)-dot(e0, e1)**2, 1e-18); s = np.clip((dot(e1, e1)*dot(e2, e0)-dot(e0, e1)*dot(e2, e1))/den, 0, 1); w = np.clip((dot(e0, e0)*dot(e2, e1)-dot(e0, e1)*dot(e2, e0))/den, 0, 1-s)
    return X, Y, H, np.stack([1-s-w, s, w], 1), at, Q
def picture(path, name, SIDE, X, Y, c):         # c: linear; what lies between the pieces takes their colors, so smaller copies of it stay clean
    img = np.zeros((SIDE, SIDE, 3)); full = np.zeros((SIDE, SIDE), bool); img[Y, X] = srgb(np.clip(c, 0, 1)); full[Y, X] = True; mean = img[full].mean(0)
    for _ in range(6):
        for ax, sh in ((0, 1), (0, -1), (1, 1), (1, -1)): z = np.roll(full, sh, ax) & ~full; img[z] = np.roll(img, sh, ax)[z]; full |= z
    img[~full] = mean; im = bpy.data.images.new(name, SIDE, SIDE); rgba = np.ones((SIDE, SIDE, 4), 'f4'); rgba[..., :3] = img; im.pixels.foreach_set(rgba.ravel()); im.filepath_raw = f'{path}/{name}.png'; im.file_format = 'PNG'; im.save(); return im
def written(o, path, name, image):
    me = o.data; me.materials.clear(); mat = bpy.data.materials.new(name); mat.use_nodes = True; nt = mat.node_tree; tx = nt.nodes.new('ShaderNodeTexImage'); tx.image = image; nt.links.new(tx.outputs[0], nt.nodes['Principled BSDF'].inputs['Base Color']); me.materials.append(mat); me.shade_smooth(); o.name = me.name = name
    for x in bpy.context.scene.objects: x.select_set(x == o)
    f = f'{path}/{name}.fbx'; bpy.ops.export_scene.fbx(filepath=f, use_selection=True, object_types={'MESH'}, path_mode='STRIP', embed_textures=False, bake_anim=False, mesh_smooth_type='OFF'); b = bytearray(open(f, 'rb').read())
    for x in re.finditer(rb'S(....)(?=[A-Za-z]:[\\/])', bytes(b), re.S): n = int.from_bytes(x[1], 'little'); a = x.end(); assert n < 400 and all(32 <= c < 127 for c in b[a:a+n]); b[a:a+n] = (b'./'*n)[:n]      # the exporter writes the folder it worked in
    open(f, 'wb').write(b); print(name, 'triangles', len(me.polygons), 'size', [round(x, 3) for x in o.dimensions], 'private left', len(re.findall(rb'Users|AppData', bytes(b))), round(time.time()-t0), flush=True)
