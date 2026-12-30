# wall8.py -- model.fbx texture.png D : the lava wall (a panel in x and z) seen straight on from
# its rocky side, as D/front.npz: height H, linear color C, normal N and how many points fell
# on each pixel m; 800 pixels a unit. ground8.py makes the ground of it.
import bpy, sys, numpy as np
fbx, texture, D = sys.argv[sys.argv.index('--')+1:][:3]; R = 800
bpy.ops.wm.read_factory_settings(use_empty=True); bpy.ops.import_scene.fbx(filepath=fbx); o = [o for o in bpy.data.objects if o.type == 'MESH'][0]; m = o.data; M = np.array(o.matrix_world); m.calc_loop_triangles(); T = len(m.loop_triangles)
v = np.empty(len(m.vertices)*3, 'f4'); m.vertices.foreach_get('co', v); v = (v.reshape(-1, 3) @ M[:3, :3].T+M[:3, 3]).astype('f4'); tri, loop = np.empty(T*3, 'i4'), np.empty(T*3, 'i4'); m.loop_triangles.foreach_get('vertices', tri); m.loop_triangles.foreach_get('loops', loop)
uv = np.empty(len(m.loops)*2, 'f4'); m.uv_layers[0].data.foreach_get('uv', uv); uv = uv.reshape(-1, 2)[loop].reshape(-1, 3, 2); tri = tri.reshape(-1, 3)
i = bpy.data.images.load(texture); i.colorspace_settings.name = 'Non-Color'; w, h = i.size; tex = np.empty(w*h*i.channels, 'f4'); i.pixels.foreach_get(tex); tex = (tex.reshape(h, w, i.channels)[..., :3]*255+.5).astype('u1')
W, H = int(1.363*R)+2, int(1.902*R)+2; a, b, c = (v[tri[:, k]] for k in range(3)); fn = np.cross(b-a, c-a); fn /= np.maximum(np.linalg.norm(fn, axis=1), 1e-12)[:, None]; ok = fn[:, 1] < -.02; a, b, c, fn, uv = a[ok], b[ok], c[ok], fn[ok], uv[ok]
spots = np.array([[1, 1, 1], [4, 1, 1], [1, 4, 1], [1, 1, 4], [2, 2, .5], [.5, 2, 2], [2, .5, 2]], 'f4'); spots /= spots.sum(1, keepdims=True)      # where on each triangle it is looked at
high = np.full(W*H, -9., 'f4'); seen = []
for s in spots:
    p = a*s[0]+b*s[1]+c*s[2]; k = np.clip(((p[:, 2]+.951)*R).astype(int), 0, H-1)*W+np.clip(((p[:, 0]+.6815)*R).astype(int), 0, W-1); np.maximum.at(high, k, -p[:, 1]); seen.append((k, -p[:, 1]))
sums = np.zeros((W*H, 7))
for s, (k, up) in zip(spots, seen):
    top = up > high[k]-.004; k = k[top]; q = np.clip((uv[top]*s[None, :, None]).sum(1), 0, .99999); color = (tex[(q[:, 1]*h).astype(int), (q[:, 0]*w).astype(int)]/255.)**2.2
    for j in range(3): sums[:, j] += np.bincount(k, color[:, j], W*H); sums[:, 3+j] += np.bincount(k, fn[top][:, j], W*H)
    sums[:, 6] += np.bincount(k, minlength=W*H)
n = sums[:, 6]; sums[:, :6] /= np.maximum(n, 1)[:, None]; high[n == 0] = np.nan; np.savez(f'{D}/front.npz', H=high.reshape(H, W), C=sums[:, :3].reshape(H, W, 3), N=sums[:, 3:6].reshape(H, W, 3), m=n.reshape(H, W)); print('seen', W, H, 'empty', (n == 0).mean())
