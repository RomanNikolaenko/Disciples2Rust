# conv7.py -- D OUT NAME NEAR SIDE : the lavender made light (NEAR 0: 5000 triangles; .04, .075: the far ones). Its petals and leaves are thick smooth
# bodies, so (unlike grass) simplifying the shape itself keeps them; the colors come from the original's
# nearest points, each pair of triangles with its own cell of the picture.
import bpy, sys, os, time, numpy as np
from mathutils import kdtree
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from skin import openness
from lean import unit
D, OUT, NAME, NEAR, SIDE = sys.argv[sys.argv.index('--')+1:][:5]; NEAR, SIDE = float(NEAR), int(SIDE); t0 = time.time()
z = np.load(f'{D}/m7.npz'); v, tri, uv = z['v'].astype('f8'), z['tri'], z['uv']; tex = np.load(f'{D}/m7_tex.npy'); S = tex.shape[0]
v[:, :2] -= (v[:, :2].min(0)+v[:, :2].max(0))/2; low = v[:, 2] < v[:, 2].min()+.02; v[:, :2] -= v[low, :2].mean(0); v[:, 2] -= v[:, 2].min()
corner = np.zeros((len(v), 2), 'f4'); corner[tri.reshape(-1)] = uv.reshape(-1, 2); px = np.clip((corner*S).astype(int), 0, S-1); col = tex[px[:, 1], px[:, 0]]/255.
fn = np.cross(v[tri[:, 1]]-v[tri[:, 0]], v[tri[:, 2]]-v[tri[:, 0]]); nrm = np.stack([sum(np.bincount(tri[:, k], fn[:, i], len(v)) for k in range(3)) for i in range(3)], 1); nrm = unit(nrm)
sky = openness(v); print('sky', np.percentile(sky, [5, 25, 50, 75, 95]).round(2), round(time.time()-t0), flush=True)
def decimated(want):
    path = f'{D}/low_{want}.npz'
    if os.path.exists(path): q = np.load(path); return q['v'], q['t']
    bpy.ops.wm.read_factory_settings(use_empty=True); me = bpy.data.meshes.new('x'); me.vertices.add(len(v)); me.vertices.foreach_set('co', v.astype('f4').ravel()); n = len(tri); me.loops.add(n*3); me.loops.foreach_set('vertex_index', tri.ravel()); me.polygons.add(n); me.polygons.foreach_set('loop_start', np.arange(0, n*3, 3, dtype='i4')); me.update()
    o = bpy.data.objects.new('x', me); bpy.context.scene.collection.objects.link(o); m = o.modifiers.new('d', 'DECIMATE'); m.ratio = want/n; m.use_collapse_triangulate = True
    e = o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh(); e.calc_loop_triangles(); V = np.empty(len(e.vertices)*3, 'f4'); e.vertices.foreach_get('co', V); T = np.empty(len(e.loop_triangles)*3, 'i4'); e.loop_triangles.foreach_get('vertices', T); V, T = V.reshape(-1, 3), T.reshape(-1, 3); np.savez(path, v=V, t=T); print('decimated to', len(T), round(time.time()-t0), flush=True); return V, T
V, T = decimated(5000)
def welded(V, T, near):                         # simpler still, for the far camera: what is closer than `near` becomes one
    import bmesh; me = bpy.data.meshes.new('w'); me.from_pydata(V.tolist(), [], T.tolist()); bm = bmesh.new(); bm.from_mesh(me); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=near); bmesh.ops.triangulate(bm, faces=bm.faces); bm.verts.index_update()
    r = np.array([x.co for x in bm.verts]), np.array([[x.index for x in f.verts] for f in bm.faces]); bm.free(); return r
if NEAR: V, T = welded(V, T, NEAR)
V = V.astype('f8')
f = np.cross(V[T[:, 1]]-V[T[:, 0]], V[T[:, 2]]-V[T[:, 0]]); keep = (np.linalg.norm(f, axis=1) > 1e-9) & (V[T][:, :, 2].max(1) > .01); T = T[keep]
tree = kdtree.KDTree(len(v[::2]))
for i, p in enumerate(v[::2].tolist()): tree.insert(p, i)
tree.balance(); print('tree', round(time.time()-t0), flush=True)
near = lambda P: np.array([tree.find(p)[1] for p in P.tolist()])*2
# each corner's normal: the surface's own, averaged round it, never against its triangle
N = np.zeros_like(V); f = np.cross(V[T[:, 1]]-V[T[:, 0]], V[T[:, 2]]-V[T[:, 0]])
for k in range(3): np.add.at(N, T[:, k], f)
N = unit(unit(N)+.6*nrm[near(V)])
# the picture: triangles in pairs of like size, a square cell each
# cells of like color side by side, green apart from purple: smaller copies of the picture mix neighbours
tone = col[near(V[T].mean(1))]; green = tone[:, 1] > tone[:, 2]; order = np.lexsort((tone.sum(1), green)); T = T[order]; n = len(T); cells = (n+1)//2; per = int(np.ceil(np.sqrt(cells))); cell = SIDE//per; print('cell', cell, 'texels'); assert cell >= 5
img = np.zeros((SIDE, SIDE, 3)); full = np.zeros((SIDE, SIDE), bool); UV = np.zeros((n, 3, 2)); g = np.arange(cell)+.5; gx, gy = np.meshgrid(g, g); lo, hi = 1.0, cell-1.0; span = hi-lo
P, X, Y = [], [], []
for i in range(n):
    c = i//2; ox, oy = (c % per)*cell, (c//per)*cell; a, b, d = V[T[i]]
    if i % 2 == 0: corners = [(lo, lo), (hi-1.2, lo), (lo, hi-1.2)]; mine = gx+gy <= cell
    else: corners = [(hi, hi), (lo+1.2, hi), (hi, lo+1.2)]; mine = gx+gy > cell
    UV[i] = [((ox+x)/SIDE, (oy+y)/SIDE) for x, y in corners]; (x0, y0), (x1, _), (_, y2) = corners; s = np.clip((gx[mine]-x0)/(x1-x0), -.05, 1.05); t = np.clip((gy[mine]-y0)/(y2-y0), -.05, 1.05); over = np.maximum(s+t, 1); s, t = s/over, t/over
    P.append(a+(b-a)*s[:, None]+(d-a)*t[:, None]); X.append((ox+gx[mine]).astype(int)); Y.append((oy+gy[mine]).astype(int))
P, X, Y = np.concatenate(P), np.concatenate(X), np.concatenate(Y); print('texels', len(P), flush=True); at = near(P); print('nearest', round(time.time()-t0), flush=True)
# the light painted in: less where little sky is seen, and the petals' own fine relief
low_n = np.repeat(unit(f[order]), [np.count_nonzero(gx+gy <= cell) if i % 2 == 0 else np.count_nonzero(gx+gy > cell) for i in range(n)], axis=0)
relief = np.clip(1+.55*((nrm[at]-low_n) @ unit(np.array([.25, .2, 1.]))), .72, 1.2); shade = np.interp(sky[at], [.62, .9], [.72, 1.08])*relief*(.95 if NEAR else 1.)
img[Y, X] = np.clip(col[at]*shade[:, None], 0, 1); full[Y, X] = True; img[~full] = img[full].mean(0)
bpy.ops.wm.read_factory_settings(use_empty=True)
im = bpy.data.images.new(NAME+'_color', SIDE, SIDE); rgba = np.ones((SIDE, SIDE, 4), 'f4'); rgba[..., :3] = img; im.pixels.foreach_set(rgba.ravel()); im.filepath_raw = f'{OUT}/{NAME}_color.png'; im.file_format = 'PNG'; im.save()
top = np.argsort(-V[T][..., 2].mean(1), kind='stable'); T, UV = T[top], UV[top]
used = np.unique(T); new = np.full(len(V), -1); new[used] = np.arange(len(used)); V, N, T = V[used], N[used], new[T]
me = bpy.data.meshes.new(NAME); me.from_pydata(V.tolist(), [], T.tolist()); l = me.uv_layers.new(); l.uv.foreach_set('vector', UV.ravel().astype('f4')); me.shade_smooth(); me.normals_split_custom_set_from_vertices([tuple(x) for x in N])
mat = bpy.data.materials.new(NAME); mat.use_nodes = True; nt = mat.node_tree; tx = nt.nodes.new('ShaderNodeTexImage'); tx.image = im; nt.links.new(tx.outputs[0], nt.nodes['Principled BSDF'].inputs['Base Color']); me.materials.append(mat); o = bpy.data.objects.new(NAME, me); bpy.context.scene.collection.objects.link(o); o.select_set(True)
bpy.ops.export_scene.fbx(filepath=f'{OUT}/{NAME}.fbx', use_selection=True, object_types={'MESH'}, path_mode='STRIP', embed_textures=False, bake_anim=False, mesh_smooth_type='OFF'); path = f'{OUT}/{NAME}.fbx'; b = bytearray(open(path, 'rb').read())
import re                                       # the exporter writes the folder it worked in: only those bytes are blanked
for x in re.finditer(rb'S(....)(?=[A-Za-z]:[\\/])', bytes(b), re.S): k = int.from_bytes(x[1], 'little'); a = x.end(); assert k < 400 and all(32 <= c < 127 for c in b[a:a+k]); b[a:a+k] = (b'./'*k)[:k]
open(path, 'wb').write(b); print('private left', len(re.findall(rb'Users|AppData', bytes(b)))); print(NAME, 'triangles', len(me.polygons), 'vertices', len(V), 'size', np.ptp(V, 0).round(2), round(time.time()-t0), flush=True)
