import bpy, sys, numpy as np
a = sys.argv[sys.argv.index('--')+1:]
for src, out in zip(a[::2], a[1::2]):
    im = bpy.data.images.load(src); im.scale(2048, 2048)
    p = np.empty(2048*2048*4, 'f4'); im.pixels.foreach_get(p)
    np.save(out, (p.reshape(2048, 2048, 4)[..., :3]*255+.5).astype('u1'))   # row 0 is v = 0
