# Gallean

Parts of this game's world map follow [Gallean](https://gallean.org) (GalleanDev), licensed
under the Apache License 2.0 (see [APACHE-2.0.txt](APACHE-2.0.txt)). They were rewritten
from C# in Rust and changed on the way; none of Gallean's files, art or texts are
included.

| Here | After Gallean's | Changed |
| --- | --- | --- |
| `src/engine/scene/glide.rs` | `WorldCamera` (the spring that moves the view and its times) | rewritten for a 3D camera |
| `src/game/world/path.rs` | `PathMapCalculator`, `WorldMovementCosts` | diagonal steps cost more than straight ones and cut no corners; no interception |
| `src/game/world/turns.rs` | the rule that a step begins while any points are left | this game's points |
| `src/game/world/trail.rs` | the path overlay's look | drawn over a 3D relief |
| `src/game/world/minimap.rs` | the minimap's shape, marks and their order | turns with the camera, shows this game's lands |
| `src/game/world/screen.rs` | the map's hotkeys, stopping a walk, remembered goals | this game's rules and keys |
| `shaders/ground.wgsl` (`reach_paint`) | the light over what is within reach | drawn on the ground by the shader |
