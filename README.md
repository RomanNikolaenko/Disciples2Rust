# Disciples2Rust

A turn-based fantasy strategy game with a 3D map, written in Rust (winit, wgpu). Its
factions, rules and art are its own; the decisions behind them are in
[docs/design.md](docs/design.md).

## Run

```
cargo run --release
```

The game looks for `assets/` next to its executable or in the working directory.

Items, spells, skills, units, buildings, the lands and the models that stand on them are in
`assets/data`, one file a type; the top of each file tells what its lines mean. The game
reads them as it starts, so a change needs a restart, not a build; a mistake in them is told
in the main menu.

A map is one file, `assets/maps/<name>/map.toml`: a letter a tile for the terrain and another
for the land. Change some letters of `lands` to give that piece another ground; the plants
and the stones follow.

## The map

| Input | What it does |
| --- | --- |
| Left click | select a hero; show the way to a tile, and on the same tile again, go |
| Double click on a hero | its squad and items |
| Left click while the hero walks | stop on the next tile |
| Right drag, WASD, arrows, screen edge | move the view |
| Middle drag; Q, E and R, F | turn the view; tilt it, from straight above to beside things |
| Home | the usual view again |
| Wheel | zoom |
| Tab or N, with Shift | next hero with something to do, previous one |
| F1-F4 | a hero by number |
| M | walk on along the way shown |
| G or Enter | done with this hero |
| Ctrl+Enter | end the turn |
| C, B, P | capital, spells, squad |
| Space (held) | walk twice as fast |
| + and - (or held) | animations faster and slower, in battles too |

In a battle:

| Input | What it does |
| --- | --- |
| Left click on a lit enemy, or on one of your own lit green | strike it, or help it |
| Right click on anyone | learn of it |
| Drag a potion or a scroll | use it on whom it is dropped |
| + and - (or held) | the battle goes faster and slower |

In a hero's window, the capital and the cities:

| Input | What it does |
| --- | --- |
| Drag a fighter | move it to another place |
| Right click on a fighter | learn of it |
| Double click on the hero beside a garrison | its own window, with its items |
| Click on the hero's name in its window | give it a name: Enter keeps it, Esc leaves it as it was |
| Drag an item | put it on, take it off, give a wounded fighter a potion, or lay it elsewhere in the bag |
| Double click on an item | put it on or take it off; a healing potion heals the hero |
| Wheel | scroll a long bag |

## The ground

A small tool recolors the green land's grass for the neutral and the autumn land:

```
cargo run --release --example make_land_surfaces -- assets/textures/ground_cc0 assets/textures/lands
```

Whatever stands or lies on the ground is a model of its own, most of them made in Blender: see [tools/plants](tools/plants/README.md).

The gothic frames of the hero's window and the mouse pointers are rendered in Blender too: see [tools/ui](tools/ui/README.md). The battle's window and the field battles are fought on are cut out of a mockup of it:

```
cargo run --release --example cut_battle_window -- MOCKUP HERO_MOCKUP FOOT OUT_DIR
```

## Credits

The handling of the map and the rules of battle follow [Gallean](https://gallean.org),
rewritten from C# in Rust: see [licenses/GALLEAN.md](licenses/GALLEAN.md). Sources of the models and textures are in
the `SOURCES.md` files beside them; the licences of the fonts, Inter and Alegreya, are in
`assets/fonts/`.
