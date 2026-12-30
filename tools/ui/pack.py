"""Packs drawn pieces into the game's lossless WebP. Run from the repository root:

    blender -b --factory-startup --python tools/ui/pack.py -- DIR [piece ...] [to=PLACE]

takes DIR/*.png (what gothic.py drew) into assets/ui/gothic (or PLACE, for what
examples/cut_battle_window.rs cut out) and checks each reads back the same. The chamber's
joints, open where nothing was behind the bricks, are filled with dark mortar first: no
window may be seen through."""

import os
import sys

import bpy
import numpy as np


def pixels(path):
    image = bpy.data.images.load(path)
    image.colorspace_settings.name = "Non-Color"
    image.alpha_mode = "CHANNEL_PACKED"
    values = np.empty(image.size[0] * image.size[1] * 4, np.float32)
    image.pixels.foreach_get(values)
    return image, np.rint(values.reshape(-1, 4) * 255).astype(int)


# What must be solid all over, and what fills it where it is not.
SOLID = {"chamber": (13, 11, 11)}


def fill(image, values, mortar):
    share = values[:, 3:] / 255
    values[:, :3] = np.rint(values[:, :3] * share + np.array(mortar) * (1 - share))
    values[:, 3] = 255
    image.pixels.foreach_set((values / 255).astype(np.float32).ravel())
    image.update()


arguments = sys.argv[sys.argv.index("--") + 1:]
source = arguments[0]
wanted = [name for name in arguments[1:] if not name.startswith("to=")]
place = next((name[3:] for name in arguments if name.startswith("to=")), "assets/ui/gothic")
target = os.path.abspath(place)
os.makedirs(target, exist_ok=True)
for file in sorted(os.listdir(source)):
    name, kind = os.path.splitext(file)
    if kind != ".png" or name.startswith("_") or (wanted and name.removesuffix("_glow") not in wanted):
        continue
    image, before = pixels(os.path.join(os.path.abspath(source), file))
    if name in SOLID:
        fill(image, before, SOLID[name])
    path = os.path.join(target, name + ".webp")
    image.file_format = "WEBP"
    image.save(filepath=path, quality=100)
    _, after = pixels(path)
    # Colour under a wholly clear pixel is never seen and may be dropped.
    seen = before[:, 3] > 0
    same = np.array_equal(before[seen], after[seen]) and np.array_equal(before[:, 3], after[:, 3])
    print("PACKED", name, os.path.getsize(path) // 1024, "KB", "same" if same else "DIFFERS")
