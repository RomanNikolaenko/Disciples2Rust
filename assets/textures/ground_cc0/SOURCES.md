# Ground textures (CC0)

Converted by `examples/import_ground_textures.rs` from Poly Haven texture sets
(2K EXR: diffuse, OpenGL normal, ambient occlusion, displacement), downloaded on
2026-11-19 from <https://polyhaven.com>. The game does not load them:
`examples/make_land_surfaces.rs` takes the grain of rock and soil from them.

License: **CC0** (public domain; see <https://polyhaven.com/license>). They may be
committed, changed and shipped freely; credit is appreciated, not required.

| Files | Source | Scanned area |
| --- | --- | --- |
| `dirt_floor_*` | <https://polyhaven.com/a/dirt_floor> | 2.1 × 2.1 m |
| `rocks_ground_02_*` | <https://polyhaven.com/a/rocks_ground_02> | 2 × 2 m |

Each surface is `<name>_color.webp` (sRGB albedo, occlusion multiplied in) and
`<name>_normal.webp` (OpenGL normal; alpha: displacement stretched over 0..1, used as a
height where surfaces blend), 1024 × 1024, lossless.
