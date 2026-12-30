# How the plants were made light

Python for Blender 5.3 (`blender -b --factory-startup --python x.py -- args`); `skin.py`,
`lean.py`, `form.py`, `leaves4.py` and `light.py` are shared code. Run them with a work folder `D` that
may grow to a few gigabytes. The numbers in conv1/4/5/7 fit their own model only.

1. `split.py -- model.fbx D/m1.npz` (m4, m5): the original as arrays.
   `tex.py -- texture.png D/m1_tex.npy`: its base color, at 2048.
2. For the tall grass also `loose5.py D` (Blender's own python, -I): its loose pieces.
3. `conv1.py -- D OUT` (grass), `conv4.py` (daisies), `conv5.py` (tall grass): the model of
   about 5000 triangles with its color picture. With `FAR=1` in the environment: the simple
   one for the far camera; conv1 with `FAR=2`, `3`, `4`: the lawn's three; with `FAR=5`,
   `6`, `7`: `grass_mid`, `grass_farther` and `grass_farthest`. `FAR=1` with `LESS=430`
   (conv4) or `LESS=380` (conv5), so many triangles: `meadow_farther` and `tall_farther`.
   `shrink.py -- in.png side out.png ...` makes their pictures smaller (512; the lawn's 512,
   256, 128).
   The carpet (assets/models/carpet, `m6`): `conv6.py` with `FAR=0`, `1`, `2` makes its
   blades, `ground6.py D OUT` (Blender's own python) its bottom as a ground surface.
   The burning land's ground: `wall8.py -- model.fbx texture.png D` looks at the wall of lava
   rock straight on, `ground8.py D OUT` (Blender's own python) joins it into a repeating
   square, evens it out, roughens it and colors its lava. In the environment: `ROUGH`, `LAVA`,
   `CRACKS` and `RELIEF`, how much of each there is (see the top of the file); `LAND=dead`
   makes the dead land's ground instead.
   The lavender (`m7`) is made of thick smooth petals, not blades, so its own shape is
   simplified: `conv7.py -- D OUT lavender 0 512`, `lavender_far .04 256` and
   `lavender_farther .075 128`.
   The mossy rocks (assets/models/stones, `m9`): `rocks9.py -- D OUT` parts the four, makes
   each light and paints its three pictures. `bones10.py -- OUT` makes the bones
   (assets/models/bones) out of nothing but code. So do `stems11.py -- OUT [names]`, the dead and
   the burnt plants (assets/models/dead), the fallen branches (woods) and the claws (bones);
   without names it makes all of its models.
   The fallen leaves (woods): `leaves13.py -- OUT MAPLE.fbx MAPLE.png BROWN.fbx BROWN.png` cuts
   both leaves out along their outlines and lets them fall into drifts.
4. `cargo run --release --example import_ground_textures -- webp <png> <webp>`.

`orig.py` exports the original for the game's renderer, to compare; the test
`ground_to_pictures` (see src/game/world/scenery.rs) draws the map into pictures.
