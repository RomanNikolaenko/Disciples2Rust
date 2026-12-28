# Land surfaces

The lands' ground: color, with where lava glows in its alpha; normal and height.

`carpet_*.webp`, the green land's grass, is "Emerald Carpet" by Dodo on Meshy (CC0) seen
from above: see `assets/models/carpet/SOURCES.md`.

The others are made by this project's own generator, `examples/make_land_surfaces.rs`. Its fine grain comes from the CC0 scans in
`assets/textures/ground_cc0`; everything else is drawn by code. No picture of another game
is used.

`blades_fine.webp` and `grain_fine.webp` sharpen the lands seen from close by (blades of
grass, and the grain of soil and stone); the same generator makes them.

To make them again:

```
cargo run --release --example make_land_surfaces -- assets/textures/ground_cc0 assets/textures/lands
```

Name lands after the folders (`dwarf elf`…) to make only those. It prints each land's `size` and `depth` for the map's `scenery.toml`.
