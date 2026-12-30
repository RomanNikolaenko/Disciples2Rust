# Gallean

Parts of this game's world map, the rules of its battles and the way it updates itself follow [Gallean](https://gallean.org) (GalleanDev), licensed
under the Apache License 2.0 (see [APACHE-2.0.txt](APACHE-2.0.txt)). They were rewritten
from C# in Rust and changed on the way; none of Gallean's files or art are
included, and of its texts only the update window's are worded alike.

| Here | After Gallean's | Changed |
| --- | --- | --- |
| `src/engine/scene/glide.rs` | `WorldCamera` (the spring that moves the view and its times, and that it goes along with a walking squad) | rewritten for a 3D camera; lets go once the view is moved by hand |
| `src/game/world/path.rs` | `PathMapCalculator`, `WorldMovementCosts` | diagonal steps cut no corners; no interception |
| `src/game/world/turns.rs` | the rules that a step begins while any points are left and that an attack takes half of a turn's points (`WorldMovementCalculator`) | this game's points |
| `src/game/world/trail.rs` | the path overlay's look, and what its numbers count | drawn over a 3D relief |
| `src/game/world/minimap.rs` | the minimap's shape, marks and their order | turns with the camera, shows this game's lands |
| `src/game/world/screen.rs` | the map's hotkeys, stopping a walk, remembered goals | this game's rules and keys |
| `shaders/ground.wgsl` (`reach_paint`) | the light over what is within reach (`WorldReach.sksl`) | drawn on the 3D ground |
| `src/game/world/rune_circle.rs` | the circle under what is pointed at (`WorldCursorGeometry`, `RuneGeometry`, `Rune`) and its colors | drawn once into a picture that the ground is painted with; one lies under the selected hero too |
| `shaders/glow.wgsl` | the light about the selected squad and the one attacked (`WorldHighlight.sksl`) | about a 3D figure's silhouette |
| `src/game/menus/pointer.rs`, `src/game/world/screen.rs` (`Act`), `src/game/world/battle_view.rs` (`pointer`) | which mouse pointer shows when | this game's own pictures and places |
| `src/game/world/battle.rs`, `src/game/world/battle/fighter.rs` | the battle's rules (`BattleEngine`, its commands, attack resolvers and calculators) | squads of this game, supplies of its heroes; a unit may both strike and help; no summoning, transforming, level drain or critical blows |
| `src/game/world/battle/mind.rs` | `BattleAiPlanner`, `BattleAiEstimator`, `WorldAiEstimator` | scores for units that both strike and help, and for this game's supplies |
| `src/game/world/death.rs` | the order in which a unit dies (`BattleAnimationStateBuilder`, `BattleUnitState`: the blow's pose, the death effect over the body, the remains halfway through it) | models, light and a shader in place of its pictures; what leaves the body and the bones are this game's |
| `src/game/world/fighter_window.rs` | what its window of a unit tells, and the right button that opens it | this game's look, units and wards; a click closes it |
| `src/engine/ui/drag.rs`, `src/game/world/squad_moves.rs`, `src/game/world/squad_view.rs` | how units and items are dragged (`DragDropBehavior`, `StackTabViewModel`: how far the pointer goes first, the picture that follows it, the places that light up because a try of the move succeeds) and the double click on an item | this game's grids, items and look; the hint says why a drop is refused; no dismissing |
| `src/game/world/clash.rs`, `src/game/world/experience.rs` | what those who left a battle learn, the rounds after which a battle is called off | this game's levels |
| `src/game/update.rs`, `src/game/menus/update_prompt.rs` | when a newer version is offered, what the window says and shows, the package that waits as pending and is finished at the next start (`UpdateClient`, `UpdateInstaller`, `UpdatePromptViewModel`), the version in the main menu's corner | GitHub's own list of a release's packages, a checksum; a failure part-way puts the old files back; the game restarts if it finished an interrupted update; this game's look |
