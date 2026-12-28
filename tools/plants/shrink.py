# shrink.py -- picture.png side out.png [picture side out ...]: pictures made smaller
import bpy, sys
a = sys.argv[sys.argv.index('--')+1:]
for src, side, out in zip(a[::3], a[1::3], a[2::3]):
    im = bpy.data.images.load(src); im.alpha_mode = 'CHANNEL_PACKED'; im.scale(int(side), int(side)); im.filepath_raw = out; im.file_format = 'PNG'; im.save()
