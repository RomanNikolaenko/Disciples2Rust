# How the gothic interface was drawn

Python for Blender 5.3; the pictures are in `assets/ui/gothic`. Everything is modelled by
these scripts, nothing is taken from elsewhere: plates cut out of iron with arches and
foils in them, thorny vines, cut stones, parchment, the hero's chamber.

1. `blender -b --factory-startup --python tools/ui/gothic.py -- OUT [piece ...] [quick]`
   draws the pieces as PNG into `OUT`, and for those that light up a mask of what does
   (`<piece>_glow.png`). `quick`: small and rough, to judge a shape. The pieces and their
   sizes are listed at the end of the file (`PIECES`), in reference pixels of the
   1920x1080 layout.
2. `blender -b --factory-startup --python tools/ui/pack.py -- OUT [piece ...]` packs them
   into `assets/ui/gothic` as lossless WebP and checks that nothing changed; the chamber's open joints are filled
   with dark mortar on the way, for no window may be seen through. (`to=PLACE`:
   elsewhere, as for what `examples/cut_battle_window.rs` cuts out, into
   `assets/ui/battle` and `assets/battle`; its `signs` belong here.)

`blender -b --factory-startup --python tools/ui/pointers.py -- OUT [pointer ...] [quick]`
draws the mouse pointers and writes each as a row of frames, lossless WebP, for
`assets/ui/pointers`; how fast they play and where their tips are is told in
`src/game/menus/pointer.rs`.

`forge.py` holds the shapes, the metals, the light and the camera; `guardian.py` the
hooded knight that stands for a unit without a portrait; `scroll.py` the parchment, the rod
and the branches of the window that tells of a fighter (its full size takes some minutes); `title.py` the main menu's title, its letters told as
outlines.

Where things lie on a piece (the window a portrait shows through, a medal's seat) is told
again in `src/game/menus/gothic.rs`, `src/game/world/hero_window.rs`, `fighter_window.rs` and `bag.rs`, and the
chamber's camera in `src/game/world/arena.rs`: change both.

The windows as the game draws them, with fighters and items dragged about, can be put into
pictures without opening the game: see `screens_to_pictures` in `src/game/world/screen.rs`.
