# The battle's window

Cut out of the project owner's own mockups of the battle's and the hero's windows
(2026-12-29) by `examples/cut_battle_window.rs`. Where things lie on them is told in
`src/game/world/battle_frame.rs`.

| File | What it is |
| --- | --- |
| `frame` | the whole window, with openings for the field, the cards and the faces; put together anew, without the strips of wall beyond the posts; its foot is the project's own drawing (`tools/ui/gothic.py`, piece "foot"; CC0) |
| `sockets` | the two round places for a hero's potion and scroll beside the player's face; laid over `frame`, which has none, while the hero is shown there |
| `row_ours`, `row_theirs` | the frame of two cards beside each other |
| `row_wide_ours`, `row_wide_theirs` | the frame of a large creature's card |
| `empty` | a place nobody stands in |
