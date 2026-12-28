# Disciples2Rust

A turn-based fantasy strategy game with a 3D map, written in Rust (winit, wgpu). Its
factions, rules and art are its own; the decisions behind them are in
[docs/design.md](docs/design.md).

## Run

```
cargo run --release
```

The game looks for `assets/` next to its executable or in the working directory.

## The map

| Input | What it does |
| --- | --- |
| Left click | select a hero; show the way to a tile, and on the same tile again, go |
| Left click while the hero walks | stop on the next tile |
| Right drag, WASD, arrows, screen edge | move the view |
| Middle drag, Q, E | turn the view |
| Wheel | zoom |
| Tab or N, with Shift | next hero with something to do, previous one |
| F1-F4 | a hero by number |
| M | walk on along the way shown |
| G or Enter | done with this hero |
| Ctrl+Enter | end the turn |
| C, B, P | capital, spells, squad |
| Space (held) | walk twice as fast |

## The ground

The six lands' surfaces are made by the project's own generator, which also prints the
numbers the map's `scenery.toml` needs:

```
cargo run --release --example make_land_surfaces -- assets/textures/ground_cc0 assets/textures/lands
```

## Credits

The handling of the map follows [Gallean](https://gallean.org), rewritten from C# in Rust:
see [licenses/GALLEAN.md](licenses/GALLEAN.md). Sources of the models and textures are in
the `SOURCES.md` files beside them; the Inter font's licence is in `assets/fonts/`.
