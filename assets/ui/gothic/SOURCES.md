# The gothic interface

The project's own work (2026-12-29), modelled and rendered in Blender by the scripts in
`tools/ui`; CC0. No picture or model of anyone else's is in it. Only `signs` are cut out of
the project owner's own mockup of the hero's window, by `examples/cut_battle_window.rs`.

| File | What it is |
| --- | --- |
| `card`, `card_wide` | a fighter's frame; a large creature's |
| `portrait`, `gem` | the square frame of a portrait, and the stones set in it |
| `quill` | what stands beside a name that may be changed |
| `orders` | the medals of the battle's orders |
| `panel`, `crest` | a slate panel (its middle stretches), and the thorns over its edge |
| `hero`, `chamber` | the hero's window, and the room the hero stands in |
| `skills` | the hero's skills |
| `supplies` | the potions and scrolls: healing, cleansing, might, ward; fire, storm, binding |
| `worn` | what a hero wears: two swords, a hauberk and a plate, four amulets |
| `signs` | what goes to each round place a hero wears things in: a banner, a ring, a helmet, a sword, a cloak, a cuirass, trousers, boots, a hand, a glove |
| `nobody` | the portrait of a unit that has none |

`<name>_glow`: what of the piece lights up (white; linear).
