# split.py -- model.fbx out.npz : the mesh as arrays, with the loose piece of each vertex
import bpy, sys, time, numpy as np
model, out = sys.argv[sys.argv.index('--')+1:]
t = time.time()
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.wm.fbx_import(filepath=model)
o = [x for x in bpy.context.scene.objects if x.type == 'MESH'][0]; me = o.data
nv = len(me.vertices); v = np.empty(nv*3, 'f4'); me.vertices.foreach_get('co', v); v = v.reshape(-1, 3)
M = np.array(o.matrix_world, 'f4'); v = v @ M[:3, :3].T + M[:3, 3]
nl = len(me.loops); lv = np.empty(nl, 'i4'); me.loops.foreach_get('vertex_index', lv)
uv = np.empty(nl*2, 'f4'); me.uv_layers[0].uv.foreach_get('vector', uv); uv = uv.reshape(-1, 2)
assert nl == 3*len(me.polygons), 'not all triangles'
tri = lv.reshape(-1, 3); print('read', nv, len(tri), round(time.time()-t), flush=True)
e = np.concatenate([tri[:, :2], tri[:, 1:]]); lab = np.arange(nv, dtype='i4')
while True:                                   # smallest label wins, with pointer jumping
    m = np.minimum(lab[e[:, 0]], lab[e[:, 1]]); new = lab.copy()
    np.minimum.at(new, lab[e[:, 0]], m); np.minimum.at(new, lab[e[:, 1]], m)
    while True:
        j = new[new]
        if (j == new).all(): break
        new = j
    if (new == lab).all(): break
    lab = new
_, lab = np.unique(lab, return_inverse=True); n = lab.max()+1
np.savez(out, v=v, tri=tri, uv=uv.reshape(-1, 3, 2).astype('f4'), lab=lab.astype('i4'))
c = np.bincount(lab); order = np.argsort(-c)
print('pieces', n, 'over 100 verts', (c > 100).sum(), 'over 1000', (c > 1000).sum(), round(time.time()-t))
for k in order[:12]:
    p = v[lab == k]; print(k, c[k], np.round(p.min(0), 2), np.round(p.max(0), 2))
