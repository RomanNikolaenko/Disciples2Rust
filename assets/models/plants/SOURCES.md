# Plants

Four of the project owner's models, made with Meshy AI. License: CC0, as the owner states
(2026-12-28).

| Files | Made from | Triangles (far) |
| --- | --- | --- |
| `grass` | `Meshy_AI_Street_Mode_20260807_texture_fbx.zip` | 4992 (902) |
| `meadow` | `Meshy_AI_Daisy_Meadow_20261130_texture_fbx.zip` | 4990 (1100) |
| `tall` | `Meshy_AI_Realistic_Grass_Clump_2_3D_20261126_image-to-3d-texture_fbx.zip` | 4992 (1302) |
| `lavender` | `Meshy_AI_Lavender_20261130_texture_fbx.zip` | 5000 (1265) |

The originals have hundreds of thousands to millions of triangles. Each was rebuilt light:
its blades traced and made anew as bent ribbons wearing the original's own colors; the
daisies from one flower head of the original, turned and sized as each of the others; the
plumes and seed heads as bodies or bent surfaces cut out along the original's outline.
The lavender's petals and leaves are thick bodies: its own shape was simplified, and its
colors taken from the original's nearest points.

- `<name>.fbx`: the model, standing on the origin; `<name>_far.fbx`: a simpler one the
  game draws while the camera is far (`far` in assets/data/props.toml).
- Still simpler ones: `grass_mid` (2401 triangles, between `grass` and `grass_far`),
  `grass_farther` (270), `grass_farthest` (170), `meadow_farther` (431), `tall_farther`
  (380). Colors 1024x1024, 256x256, 128x128, 256x256, 256x256.
- `lavender` has colors of 512x512, `lavender_far` 256x256, and `lavender_farther` (424
  triangles) 128x128; none has cut-out outlines.
- `lawn` (720 triangles), `lawn_far` (300), `lawn_farther` (110): the same tuft as `grass`,
  light enough to cover a land; longer blades and no heart (a small one in the last), as
  tufts side by side hide each other's insides. Colors 512x512, 256x256, 128x128.
- `<name>_color.webp` (1024x1024), `<name>_far_color.webp` (512x512): their colors, the
  light between the blades painted in; alpha cuts the outlines.
