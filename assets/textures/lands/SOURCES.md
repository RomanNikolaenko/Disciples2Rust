# Land surfaces

The lands' ground: color, with where lava glows in its alpha; normal and height.

`carpet_*.webp`, the green land's grass, is "Emerald Carpet" by Dodo on Meshy (CC0) seen
from above: see `assets/models/carpet/SOURCES.md`.

`autumn_color.webp` and `neutral_color.webp`, the autumn and the neutral land's grass, are that
same picture with its greens turned to russet, orange and gold, and to dull olive and hay (by
`examples/make_land_surfaces.rs`); they lie over `carpet_normal.webp`.

`lava_*.webp`, the burning land, is "Dark Volcanic Wall Lava Rock", made with Meshy AI (CC0, as
the project owner's other Meshy models): the wall's rocky side laid flat and joined into a
repeating square, its rock roughened and its lava colored by heat, by
`tools/plants/wall8.py` and `ground8.py`. `undead_*.webp`, the dead land, is the same wall the
other way round, without lava, ash gray (`ground8.py` with `LAND=dead`).

`snow_*.webp`, the snow land, is a scan of real snow: ambientCG Snow010A (CC0,
<https://ambientcg.com/view?id=Snow010A>), as Meshy's free texture library ships it
("clean-fresh-snow-pbr-2k"), converted by `examples/import_ground_textures.rs`.

`grain_fine.webp`, the grain of soil and stone, sharpens the lands seen from close by.
`examples/make_land_surfaces.rs` makes it from the CC0 scans in `assets/textures/ground_cc0`.
No picture of another game is used.

To make the autumn and neutral grass and the grain again:

```
cargo run --release --example make_land_surfaces -- assets/textures/ground_cc0 assets/textures/lands
```
